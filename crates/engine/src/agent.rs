//! What an agent may do in one project: look, start a branch, write files there and
//! have it weighed. A server for agents uses this, and not the wallet or the
//! approvals, because nothing here can fill a wallet, close one, or say yes for the
//! user. What needs the user is said instead.
//!
//! Every use takes time from the wallet, so asking again and again comes to an end.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::approval::{Approvals, Approved, visible};
use crate::branch::Branch;
use crate::complexity::{self, Load};
use crate::database::logins::Logins;
use crate::duck::{Duck, Shape, Weighed};
use crate::files;
use crate::guard::Guard;
use crate::ledger::{Computer, Ledger, Outcome};
use crate::minder;
use crate::permission::{Asked, Permission, permissions};
use crate::preflight::{self, Before, Lessons, Now, Preflight};
use crate::problem::{Problem, line_at};
use crate::programs::Programs;
use crate::project::{self, Kind, Node, Project};
use crate::python::FOR_PYTHON;
use crate::recipe::{self, Data, is_remote};
use crate::run::{Engine, Failure, Job, Source, Step};
use crate::status::{self, Standing};
use crate::store::Store;
use crate::wallet::{Refused, RunId, Standing as WalletStanding, Wallet, Work};

/// How much time to take at once. It is taken before it is used, so even the
/// shortest question costs this much.
const SLICE: Duration = Duration::from_millis(250);

/// What the user sees in the list of runs of the wallet. One line for each server,
/// because one for each question would push the real runs out of it.
const WORK: Work<'static> = Work {
    branch: "",
    steps: "looking and weighing",
    on_sample: false,
};

/// Someone who works in one project, but is not the user.
pub struct Agent {
    home: PathBuf,
    folder: PathBuf,
    wallet: Wallet,
    approvals: Approvals,
    programs: Programs,
    logins: Logins,
    engine: Duck,
    guard: Guard,
    learns: bool,
    /// The line in the wallet that all questions are paid under.
    run: Mutex<Option<RunId>>,
}

/// One question that is paid for as long as this exists. Everything that looks at a
/// project goes through it, so nothing is free.
pub struct Asking {
    agent: Arc<Agent>,
    stop: Arc<AtomicBool>,
    ended: Arc<Mutex<Option<Refused>>>,
    /// Dropping the first ends the second.
    meter: Option<(Sender<()>, JoinHandle<()>)>,
}

/// What is left in the wallet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Left {
    pub data: u64,
    pub time: Duration,
}

/// Something that only the user can allow.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Need {
    pub why: String,
    /// The command for that, without `cakrawala`.
    pub command: String,
}

/// Why there is no branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoBranch {
    NeedsUser(Need),
    Because(String),
}

/// What weighing a project or a branch found out.
pub struct Found<'a> {
    pub preflight: Preflight<'a>,
    /// What a run would do now. Nothing if nobody may look that up yet.
    pub standings: Option<Vec<(String, Standing)>>,
    /// The tables that each SQL step reads and gives.
    pub tables: BTreeMap<String, Weighed>,
    /// SQL that does not work, by the name of the step.
    pub mistakes: BTreeMap<String, Problem>,
    pub needs: Vec<Need>,
}

/// How far a project may be looked at.
struct Access {
    approved: Option<Approved>,
    web: bool,
    /// Whether to read all data and compare it with earlier runs.
    compare: bool,
    needs: Vec<Need>,
}

impl Agent {
    /// `home` is the folder of the user where the approvals are, and `program` is our
    /// own, which DuckDB and the sandbox run in.
    pub fn new(home: &Path, folder: &Path, program: PathBuf) -> io::Result<Self> {
        minder::use_program(program.clone());
        Ok(Self {
            home: home.to_owned(),
            folder: folder.to_owned(),
            wallet: Wallet::new(home, folder)?,
            approvals: Approvals::new(home),
            programs: Programs::new(home),
            logins: Logins::new(home),
            engine: Duck::new(program.clone()),
            guard: Guard::new(program),
            learns: false,
            run: Mutex::new(None),
        })
    }

    /// Also counts what earlier runs say about programs, as `Payer::with_lessons`.
    #[must_use]
    pub fn with_lessons(mut self) -> Self {
        self.learns = true;
        self
    }

    /// The folder of the project.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Starts a question, if the wallet pays for it. When it does not any more, `stop`
    /// is set, as if the one who asked had given up.
    pub fn ask(self: &Arc<Self>, stop: Arc<AtomicBool>) -> Result<Asking, Refused> {
        let (run, given) = self.pay_first()?;
        let ended = Arc::new(Mutex::new(None));
        let (asking, is_over) = mpsc::channel();
        let meter = {
            let (agent, stop, ended) = (Arc::clone(self), Arc::clone(&stop), Arc::clone(&ended));
            thread::spawn(move || {
                let mut given = given;
                while is_over.recv_timeout(given) == Err(RecvTimeoutError::Timeout) {
                    match agent.wallet.take_time(&run, SLICE) {
                        Ok(more) => given = more,
                        Err(refused) => {
                            *lock(&ended) = Some(refused);
                            stop.store(true, Ordering::Relaxed);
                            return;
                        }
                    }
                }
            })
        };
        Ok(Asking {
            agent: Arc::clone(self),
            stop,
            ended,
            meter: Some((asking, meter)),
        })
    }

    fn pay_first(&self) -> Result<(RunId, Duration), Refused> {
        let mut run = lock(&self.run);
        if let Some(known) = &*run {
            match self.wallet.take_time(known, SLICE) {
                // The user closed that wallet, and may have opened another one.
                Err(Refused::Closed | Refused::UnknownRun) => {
                    let _ = self.wallet.finish(known, Outcome::Done, "", None);
                    *run = None;
                }
                given => return Ok((known.clone(), given?)),
            }
        }
        // Without this, each refused question would be a line of its own.
        let left = self.left()?;
        if left.time.is_zero() {
            return Err(Refused::NoTime);
        }
        let new = self.wallet.take(&WORK, 0)?;
        *run = Some(new.clone());
        let given = self.wallet.take_time(&new, SLICE)?;
        Ok((new, given))
    }

    /// Notes in the wallet that nobody asks any more. Another question starts again.
    pub fn leave(&self) {
        if let Some(run) = lock(&self.run).take() {
            let _ = self.wallet.finish(&run, Outcome::Done, "", None);
        }
    }

    fn left(&self) -> Result<Left, Refused> {
        let state = self.wallet.state()?;
        match state.standing {
            WalletStanding::Open => Ok(Left {
                data: state.limits.data.saturating_sub(state.data_used),
                time: state.limits.time.saturating_sub(state.time_used),
            }),
            WalletStanding::Closed => Err(Refused::Closed),
            WalletStanding::Ended => Err(Refused::Ended),
        }
    }

    fn need(&self, why: impl Into<String>, words: &str) -> Need {
        Need {
            why: why.into(),
            command: project::command(words, &self.folder),
        }
    }

    /// What its data reaches and the user has not agreed to. A yes to the project does
    /// not cover hidden files, because the question does not show them.
    fn unseen(&self, project: &Project) -> io::Result<Vec<Asked>> {
        // Whether there is a sandbox says nothing about data.
        let news = self.approvals.news(project, true)?;
        Ok(only_data(project, news.permissions))
    }

    /// For the project itself, the rules are those of the user's own `preflight`. The
    /// error is about data that an agent may not see.
    fn access(&self, project: &Project) -> Result<Access, String> {
        let problem = |error: io::Error| error.to_string();
        for Asked { step, permission } in &self.unseen(project).map_err(problem)? {
            refuse_hidden(step, permission)?;
        }
        let approve = |why| self.need(why, "approve");
        let nothing = |why| Access {
            approved: None,
            web: false,
            compare: false,
            needs: vec![approve(why)],
        };
        let approved = match self.approvals.check(project).map_err(problem)? {
            Ok(approved) => approved,
            Err(_) => return Ok(nothing("the user has not approved this project yet")),
        };
        // One web file alone is not asked about before a run of the user.
        if uses_web(project) && !self.approvals.is_approved(project).map_err(problem)? {
            return Ok(nothing("the project reads data from the web"));
        }
        Ok(Access {
            approved: Some(approved),
            web: true,
            compare: true,
            needs: Vec::new(),
        })
    }

    /// A branch may reach what the approved project does, and nothing else outside.
    /// The error is about data that nobody can allow.
    fn access_of_branch(
        &self,
        own: &Project,
        branch: &Branch,
        project: &Project,
    ) -> Result<Access, String> {
        let problem = |error: io::Error| error.to_string();
        let mut access = self.access(own)?;
        let known = match access.approved {
            Some(_) => permissions_of_data(own).map_err(problem)?,
            None => Vec::new(),
        };
        // The node does not matter: another name for the same data is the same data.
        let is_known = |new: &Permission| {
            known.iter().any(|known| match (&known.permission, new) {
                (Permission::Data { real: outer, .. }, Permission::Data { real, .. })
                | (Permission::Hidden { real: outer, .. }, Permission::Hidden { real, .. }) => {
                    real.starts_with(outer)
                }
                _ => false,
            })
        };
        let words = format!("approve --branch {}", branch_name(branch));
        let mut news = Vec::new();
        for Asked { step, permission } in permissions_of_data(project).map_err(problem)? {
            if is_known(&permission) {
                continue;
            }
            refuse_hidden(&step, &permission)?;
            news.push(format!("{step} reads a file outside the project"));
        }
        let addresses = |project: &'_ Project| -> BTreeSet<String> {
            let nodes = project.nodes.iter();
            nodes.filter_map(address).map(str::to_owned).collect()
        };
        let own_addresses = addresses(own);
        for node in &project.nodes {
            if address(node).is_some_and(|address| !own_addresses.contains(address)) {
                news.push(format!("{} reads a new address on the web", node.name));
            }
        }
        let logins = |project: &Project| -> BTreeSet<String> {
            let logins = project.used_logins();
            logins.map(|(_, login)| login.identity()).collect()
        };
        if !logins(project).is_subset(&logins(own)) {
            news.push("it asks a database that the project does not ask".to_owned());
        }
        if !news.is_empty() {
            access.approved = None;
            access.web = false;
            access.compare = false;
        }
        // `uv` looks for packages where these files say, which can be anywhere. The user
        // was only asked about the groups that a step of the project uses.
        let groups = |project: &Project| -> BTreeSet<Option<String>> {
            let nodes = project.nodes.iter();
            let groups = nodes.filter_map(|node| match &node.kind {
                Kind::Command(command) => Some(command.python.as_ref()?.packages.clone()),
                _ => None,
            });
            groups.collect()
        };
        let groups_here = groups(project);
        let read = |folder: &Path, name: &str| fs::read(folder.join(name)).ok();
        let has_changed = |name: &&str| read(&own.folder, name) != read(&project.folder, name);
        if !groups_here.is_empty()
            && (!groups_here.is_subset(&groups(own)) || FOR_PYTHON.iter().any(has_changed))
        {
            access.compare = false;
            news.push("the packages for Python are not those of the project".to_owned());
        }
        // Without a yes to the project, everything outside looks new.
        if access.needs.is_empty() {
            let news = news.into_iter().map(|why| self.need(why, &words));
            access.needs.extend(news);
        }
        Ok(access)
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        if let Some((asking, meter)) = self.meter.take() {
            drop(asking);
            let _ = meter.join();
        }
    }
}

impl Asking {
    /// Why the wallet ended this, if it did. An answer is not complete then.
    pub fn ended(&self) -> Option<Refused> {
        lock(&self.ended).clone()
    }

    pub fn left(&self) -> Result<Left, Refused> {
        self.agent.left()
    }

    /// The project of the user.
    pub fn project(&self) -> Result<Project, Vec<Problem>> {
        let mut project = project::load(&self.agent.folder)?;
        project.use_logins(&self.agent.logins);
        Ok(project)
    }

    pub fn branches(&self) -> io::Result<Vec<String>> {
        Branch::names(&self.agent.folder)
    }

    pub fn branch(&self, name: &str) -> Result<Branch, String> {
        Branch::open(&self.agent.folder, name)
    }

    pub fn load(&self, branch: &Branch) -> Result<Project, Vec<Problem>> {
        let mut project = branch.load()?;
        project.use_logins(&self.agent.logins);
        Ok(project)
    }

    /// Reads all data, so that what is up to date in the project is that in the
    /// branch too.
    pub fn start_branch(&self, project: &Project, name: &str) -> Result<Branch, NoBranch> {
        let mut access = self.agent.access(project).map_err(NoBranch::Because)?;
        let approved = match (access.approved, access.needs.pop()) {
            (Some(approved), None) => approved,
            (_, need) => {
                let other = || self.agent.need("the project is not approved", "approve");
                return Err(NoBranch::NeedsUser(need.unwrap_or_else(other)));
            }
        };
        let store = Store::new(&project.folder);
        let _in_use = in_use(&store).map_err(NoBranch::Because)?;
        let data = Data::look(project, &store, &self.agent.engine, &approved, &self.stop);
        if self.stop.load(Ordering::Relaxed) {
            return Err(NoBranch::Because("it was stopped".to_owned()));
        }
        Branch::create(project, &data, &store, name).map_err(NoBranch::Because)
    }

    /// Weighs the project of the user. Compares with earlier runs only if there are
    /// any, because that reads all data.
    pub fn weigh<'a>(&self, own: &'a Project) -> Result<Found<'a>, String> {
        let mut access = self.agent.access(own)?;
        let store = Store::new(&own.folder);
        access.compare &= store.has_results();
        self.weigh_with(own, &store, access)
    }

    /// Weighs a branch of it, with what a run would do now.
    pub fn weigh_branch<'a>(
        &self,
        own: &Project,
        branch: &Branch,
        project: &'a Project,
    ) -> Result<Found<'a>, String> {
        let access = self.agent.access_of_branch(own, branch, project)?;
        let has_access = access.approved.is_some();
        let mut found = self.weigh_with(project, &branch.store(), access)?;
        if has_access {
            let checked = self.agent.programs.check(project, &self.agent.guard);
            if let Err(question) = checked.map_err(|error| error.to_string())? {
                let words = format!("approve --branch {}", branch_name(branch));
                let needs = question.programs.iter().map(|program| {
                    let what = match (program.is_new, program.only_data) {
                        (true, _) => "is a new program",
                        (false, true) => "is a program that gets other data now",
                        (false, false) => "is a program that changed",
                    };
                    let why = format!("{} {what}", program.step);
                    self.agent.need(why, &words)
                });
                found.needs.extend(needs);
            }
        }
        Ok(found)
    }

    fn weigh_with<'a>(
        &self,
        project: &'a Project,
        store: &Store,
        access: Access,
    ) -> Result<Found<'a>, String> {
        let Access {
            approved,
            web,
            compare,
            needs,
        } = access;
        let agent = &*self.agent;
        let engine = Recorder {
            duck: &agent.engine,
            seen: Mutex::new(Vec::new()),
        };
        let problem = |error: io::Error| format!("could not use the saved results: {error}");
        let (preflight, standings) = match &approved {
            Some(approved) if compare => {
                let _in_use = in_use(store)?;
                let data = Data::look(project, store, &agent.engine, approved, &self.stop);
                let recipes = recipe::recipes(project, &data, store).map_err(problem)?;
                let mut ledger = Ledger::open(store).map_err(problem)?;
                if let Ok(computer) = Computer::this(&agent.home) {
                    ledger = ledger.on(computer);
                }
                let lessons = Lessons {
                    ledger: &ledger,
                    data: &data,
                };
                let before = Before {
                    recipes: &recipes,
                    store,
                    lessons: agent.learns.then_some(lessons),
                };
                let approved = Some(approved);
                let found =
                    preflight::look(project, approved, web, Some(before), &engine, &self.stop);
                let standings = status::all(project, &data, store, &ledger).map_err(problem)?;
                (found, Some(standings))
            }
            approved => {
                let approved = approved.as_ref();
                let found = preflight::look(project, approved, web, None, &engine, &self.stop);
                (found, None)
            }
        };
        let seen = engine.seen.into_inner();
        let (tables, mistakes) = sort(project, seen.unwrap_or_else(PoisonError::into_inner));
        Ok(Found {
            preflight,
            standings,
            tables,
            mistakes,
            needs,
        })
    }

    /// The steps that name a file as their code, in `uses` or in an argument.
    pub fn used_by(&self, project: &Project, path: &str) -> Vec<String> {
        let names = |node: &&Node| match &node.kind {
            Kind::Sql { path: code, .. } => code == path,
            Kind::Remote(remote) => remote.path == path,
            Kind::Command(command) => {
                let mut named = recipe::named_files(&project.folder, command);
                named.any(|name| {
                    let name = files::with_slashes(&name);
                    let around = path.strip_prefix(name.trim_end_matches('/'));
                    around.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                })
            }
            Kind::Data(_) => false,
        };
        let nodes = project.nodes.iter().filter(names);
        nodes.map(|node| node.name.clone()).collect()
    }

    /// The code of a step, if it has any in the project.
    pub fn code(&self, project: &Project, node: &Node) -> Option<String> {
        match &node.kind {
            Kind::Sql { .. } => Some(project.code.get(&node.name)?.text.clone()),
            Kind::Remote(_) => Some(project.remote_code.get(&node.name)?.text.clone()),
            Kind::Command(command) => {
                let path = &command.python.as_ref()?.code;
                let full = project.folder.join(path);
                // Nobody asked the user whether an agent may see what is out there.
                let hidden = files::hidden(&project.folder, path).ok()?;
                let outside = files::outside(&full, &project.folder).ok()?;
                match hidden.is_empty() && outside.is_empty() {
                    true => fs::read_to_string(full).ok(),
                    false => None,
                }
            }
            Kind::Data(_) => None,
        }
    }
}

impl Found<'_> {
    /// The steps that a run of `targets` needs and that would run now. Without
    /// targets, of all. Nothing if nobody may look that up yet.
    pub fn standings_for(
        &self,
        project: &Project,
        targets: &[String],
    ) -> Option<Vec<(String, Standing)>> {
        let needed = project.needed(targets);
        let mut standings = self.standings.clone()?;
        standings.retain(|(name, _)| needed.contains(&name[..]));
        Some(standings)
    }

    /// The columns of a node, if any SQL reads or gives them.
    pub fn table_of(&self, project: &Project, name: &str) -> Option<&Shape> {
        if let Some(weighed) = self.tables.get(name) {
            return Some(&weighed.gives);
        }
        project.nodes.iter().find_map(|node| {
            let input = node.inputs.iter().find(|input| input.node == name)?;
            let inputs = &self.tables.get(&node.name)?.inputs;
            let found = inputs.iter().find(|(known, _)| *known == input.name)?;
            Some(&found.1)
        })
    }
}

/// What a run takes from the wallet, in bytes. The same number as `paid.rs` takes.
pub fn price(load: &Load<'_>) -> u64 {
    crate::paid::bytes(load.amount().weight())
}

/// Passes everything on, and keeps what weighing found out besides the weight.
struct Recorder<'a> {
    duck: &'a Duck,
    seen: Mutex<Vec<Seen>>,
}

type Seen = (Step, Result<Weighed, Failure>);

impl Engine for Recorder<'_> {
    fn run(&self, _: &Job, _: &AtomicBool) -> Result<(), Failure> {
        Err(Failure::new("weighing runs nothing"))
    }

    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Result<Option<String>, Failure> {
        self.duck.remote_version(address, stop)
    }

    fn weigh(&self, steps: &[Step], stop: &AtomicBool) -> Vec<Result<complexity::Work, Failure>> {
        let found = self.duck.weigh_and_describe(steps, stop);
        let works = found.iter().cloned();
        let works = works.map(|found| found.map(|weighed| weighed.work));
        let works = works.collect();
        lock(&self.seen).extend(steps.iter().cloned().zip(found));
        works
    }
}

/// The tables and the mistakes of the SQL steps. Of several ways to run a step, the
/// first one says what it reads.
fn sort(
    project: &Project,
    seen: Vec<Seen>,
) -> (BTreeMap<String, Weighed>, BTreeMap<String, Problem>) {
    let mut tables = BTreeMap::new();
    let mut mistakes = BTreeMap::new();
    let mut broken = BTreeSet::new();
    for (step, found) in seen {
        let Some(code) = project.code.get(&step.name) else {
            continue;
        };
        match found {
            Ok(weighed) => {
                tables.entry(step.name).or_insert(weighed);
            }
            Err(failure) => {
                // It only cannot work because of an earlier one.
                let is_first = !step.inputs.iter().any(
                    |input| matches!(&input.source, Source::Step(name) if broken.contains(name)),
                );
                broken.insert(step.name.clone());
                // Without a place, DuckDB still names the kind of mistake. Anything
                // else is no mistake of the one who wrote the SQL.
                let is_mistake =
                    failure.offset.is_some() || failure.message.to_lowercase().contains(" error: ");
                let path = project.nodes.iter().find_map(|node| match &node.kind {
                    Kind::Sql { path, .. } if node.name == step.name => Some(path),
                    _ => None,
                });
                if let Some(path) = path.filter(|_| is_first && is_mistake) {
                    let line = failure.offset.map(|offset| line_at(&code.text, offset));
                    let problem = Problem::new(path, line, failure.message);
                    mistakes.entry(step.name).or_insert(problem);
                }
            }
        }
    }
    (tables, mistakes)
}

/// What its data nodes reach that is outside or hidden.
fn permissions_of_data(project: &Project) -> io::Result<Vec<Asked>> {
    Ok(only_data(project, permissions(project)?))
}

fn only_data(project: &Project, mut all: Vec<Asked>) -> Vec<Asked> {
    let is_data = |name: &str| {
        let node = project.nodes.iter().find(|node| node.name == name);
        node.is_some_and(|node| matches!(node.kind, Kind::Data(_)))
    };
    all.retain(|asked| is_data(&asked.step));
    all
}

fn refuse_hidden(step: &str, permission: &Permission) -> Result<(), String> {
    match permission {
        Permission::Hidden { written, .. } => Err(format!(
            "`{step}` reads `{}`, which is hidden, because a part of its name begins with a dot",
            visible(written)
        )),
        _ => Ok(()),
    }
}

fn address(node: &Node) -> Option<&str> {
    match &node.kind {
        Kind::Data(location) if is_remote(location) => Some(location),
        _ => None,
    }
}

fn uses_web(project: &Project) -> bool {
    project.nodes.iter().any(|node| address(node).is_some())
}

/// Its name is checked, so it can be in a command.
fn branch_name(branch: &Branch) -> String {
    let name = branch.folder().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn in_use(store: &Store) -> Result<fs::File, String> {
    let held = store.in_use().map_err(|error| error.to_string())?;
    held.ok_or_else(|| "this project is being cleared right now; try again in a moment".to_owned())
}

/// Someone who panicked left nothing half done here.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The steps that run, if these are the standings.
pub fn runs(standings: &[(String, Standing)]) -> BTreeSet<&str> {
    Now::new(standings).runs
}
