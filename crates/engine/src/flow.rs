//! Runs a whole project: every step as soon as what it needs is there, several
//! at the same time. When one fails, the branches that do not need it go on.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::again::over_again;
use crate::budget::Budget;
use crate::choice::{self, Answer, Said, State, Turn};
use crate::command::Command;
use crate::complexity::Grade;
use crate::gate::Gate;
use crate::history;
use crate::ledger::{self, Ledger, MadeOf, Measurement, NewPast, NewRun, Outcome};
use crate::limits::Over;
use crate::manifest::FILE;
use crate::paid;
use crate::past;
use crate::preflight::{Now, Preflight};
use crate::problem::Problem;
use crate::progress::{Progress, Watch};
use crate::project::{Kind, Node, Project};
use crate::recipe::{self, Data, Recipes};
use crate::run::{self, Broken, Context, Files, Run, Used, Why, recipe_of};
use crate::store::Saved;

/// The most steps at the same time, so that each still gets 5% of the memory.
pub(crate) const MOST: usize = 16;

/// How often to report that time has passed.
const TICK: Duration = Duration::from_millis(80);

/// How a step ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// Its saved result still fits.
    Unchanged,
    /// The same for a step that asks a database, which was not asked again. When the
    /// answer came, if that is known.
    Kept(Option<SystemTime>),
    Done(Duration),
    Failed(Duration, Problem),
    /// This other step failed, and it is needed, maybe through others.
    Skipped(String),
    /// This answer leads to other steps. Not a failure.
    LeftOut(Said),
    /// The user stopped the whole run.
    Stopped,
    /// We stopped it, because it went over a limit.
    Over(Duration, Box<Went>),
    /// It has to run and did not start.
    NotRun(NotRun),
}

/// How a step went over a limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Went {
    pub over: Over,
    pub problem: Problem,
    /// What is kept of a step that runs once for each file.
    pub files: Option<Files>,
}

/// Why a step did not start, although everything that it needs is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotRun {
    /// The user was asked about a step this heavy, and said no.
    SaidNo(Grade),
    /// Nobody was there to say yes.
    NobodyHere(Grade),
    /// Only when its inputs were there, this turned out, with its weight in bytes. The
    /// user was asked before.
    FoundOut(Grade, u64),
    /// It went over a limit when it started before. Nothing changed since, so it would
    /// again.
    OverAgain {
        /// That limit, and when it was.
        then: (Over, SystemTime),
        /// The one that is in the way now.
        now: Over,
    },
}

impl End {
    /// Whether nothing went wrong and its result, if it should have one, is there.
    pub fn is_good(&self) -> bool {
        matches!(
            self,
            Self::Done(_) | Self::Unchanged | Self::Kept(_) | Self::LeftOut(_)
        )
    }
}

#[derive(Debug)]
pub enum Event<'a> {
    Started(&'a str),
    /// How far a running step is. Also comes just before the end of one that
    /// runs once for each file.
    Moved(&'a str, &'a Progress),
    /// With the answer, if it is a choice.
    Ended(&'a str, &'a End, Option<Answer>),
    /// Nothing happened for a moment.
    Tick,
}

/// What came out of a run.
#[derive(Debug, Default)]
pub struct Report {
    pub ends: BTreeMap<String, End>,
    /// What the choices said that ran or did not have to.
    pub answers: BTreeMap<String, Answer>,
    /// What each step was made of. Its result is saved under the key of that.
    pub recipes: Recipes,
    /// What each program used, also if it failed. Only if the ledger measures.
    pub measured: BTreeMap<String, Vec<Measurement>>,
    /// What the project was, as `history` keeps it. Only if a step ran.
    pub project: Option<String>,
    /// The number of this run in the ledger, under the same condition.
    pub past: Option<i64>,
    /// Why that could not be kept.
    pub not_kept: Option<String>,
    /// Why the ledger is not complete, if it is not.
    pub not_recorded: Option<String>,
}

/// The part of a project that has to run.
pub struct Plan<'a> {
    /// Every node that matters, in run order, also data and merged steps.
    nodes: Vec<&'a Node>,
    /// The nodes that have to be ready before each one.
    needs: BTreeMap<&'a str, BTreeSet<&'a str>>,
    /// The same, but with everything further back.
    all_needs: BTreeMap<&'a str, BTreeSet<&'a str>>,
    project: &'a Project,
    data: &'a Data,
    /// The steps that may not start in this run.
    held: BTreeMap<String, NotRun>,
    /// The user is asked from this grade on, and these queries are weighed only when
    /// their inputs are there.
    late: Option<(Grade, BTreeSet<String>)>,
    /// How heavy each step is, as far as that is known.
    grades: BTreeMap<&'a str, Grade>,
}

impl<'a> Plan<'a> {
    /// The steps that `targets` need, with themselves. Without targets, all.
    pub fn new(project: &'a Project, data: &'a Data, targets: &[String]) -> Self {
        let mut needs = BTreeMap::new();
        let mut all_needs: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for node in &project.nodes {
            let inputs = node.inputs.iter().map(|input| &input.node[..]);
            let after = node.after.iter().map(|after| &after.node[..]);
            let own: BTreeSet<&str> = inputs.chain(after).collect();
            let mut all = own.clone();
            for need in &own {
                all.extend(&all_needs[need]);
            }
            needs.insert(&node.name[..], own);
            all_needs.insert(&node.name[..], all);
        }
        let needed = project.needed(targets);
        let is_wanted = |node: &&Node| needed.contains(&node.name[..]);
        Self {
            nodes: project.nodes.iter().filter(is_wanted).collect(),
            needs,
            all_needs,
            project,
            data,
            held: BTreeMap::new(),
            late: None,
            grades: BTreeMap::new(),
        }
    }

    /// Tells how heavy the steps are, for the history.
    pub fn knows(&mut self, found: &Preflight<'a>) {
        let known = found.steps.iter();
        let known = known.filter_map(|(step, work)| Some((*step, work.as_ref().ok()?)));
        self.grades = known
            .map(|(step, work)| (step, work.amount().grade()))
            .collect();
    }

    /// The user is asked about steps from this grade on. That happens before the run, so
    /// what turns out to be so heavy later does not start. Unless it is `agreed`.
    pub fn asks_from(
        &mut self,
        from: Grade,
        found: &Preflight<'_>,
        now: &Now<'_>,
        agreed: &dyn Fn(&str) -> bool,
    ) {
        let late = paid::late(self.project, found, now).into_keys();
        self.late = Some((from, late.filter(|step| !agreed(step)).collect()));
    }

    /// Whether a step cannot run without the other one, maybe through others.
    pub fn needs(&self, step: &str, other: &str) -> bool {
        self.all_needs[step].contains(other)
    }

    /// A step that does not start in this run. If its result is there, it counts as
    /// always.
    pub fn hold(&mut self, step: &str, why: NotRun) {
        self.held.insert(step.to_owned(), why);
    }

    /// The steps that run by themselves, in run order.
    pub fn steps(&self) -> impl Iterator<Item = &'a str> {
        self.nodes
            .iter()
            .filter(|node| self.runs(node))
            .map(|node| &node.name[..])
    }

    /// Whether a node matters for this run.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.nodes.iter().any(|node| node.name == name)
    }

    /// What a step waits for, as names of other steps that run.
    pub fn waits_for(&self, step: &str) -> Vec<&'a str> {
        let mut found = Vec::new();
        for need in &self.needs[step] {
            if self.is_step(need) {
                found.push(*need);
            } else {
                found.extend(self.waits_for(need));
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Whether the result of only one of these is needed, whichever runs.
    pub fn needs_one_of(&self, step: &str, needs: &[&str]) -> bool {
        let node = self.nodes.iter().find(|node| node.name == step);
        let sources = node.map(|node| node.sources()).unwrap_or_default();
        let mut sources = sources.values().filter(|sources| sources.len() > 1);
        sources.any(|sources| needs.iter().all(|need| sources.contains(need)))
    }

    fn is_step(&self, name: &str) -> bool {
        self.steps().any(|step| step == name)
    }

    pub(crate) fn runs(&self, node: &Node) -> bool {
        !matches!(node.kind, Kind::Data(_)) && self.data.runs_inside(&node.name).is_empty()
    }

    /// Whether data from `--in` ends up in this node.
    fn uses_given(&self, node: &str) -> bool {
        let given = &self.project.given;
        given.contains(node)
            || self.all_needs[node]
                .iter()
                .any(|need| given.contains(*need))
    }

    /// How many steps can run at the same time as this one, with itself.
    fn sharing(&self, step: &str, ended: &BTreeMap<String, End>, most: usize) -> usize {
        let others = self.steps().filter(|other| {
            *other != step
                && !ended.contains_key(*other)
                && !self.all_needs[*other].contains(step)
                && !self.all_needs[step].contains(*other)
                && !self.project.conditions.exclude(step, other)
        });
        (others.count() + 1).min(most)
    }
}

/// Steps that run in one process of the engine, because they read the same
/// remote files. Nearly always there is only one.
struct Group<'a> {
    members: Vec<Member<'a>>,
    remote_files: BTreeSet<String>,
    /// For how many steps it counts. A step may join when there is no place for
    /// another one, and the group then does not get more memory.
    places: usize,
}

impl Group<'_> {
    /// Like the one of a member, but for all of them together.
    fn sharing(&self) -> usize {
        let most = self.members.iter().map(|member| member.sharing).max();
        most.unwrap_or(1).div_ceil(self.places)
    }
}

struct Member<'a> {
    node: &'a Node,
    /// The node as it runs this time.
    now: Box<Node>,
    sharing: usize,
    watch: Arc<Watch>,
}

/// What a thread sends back.
struct Finished<'a> {
    node: &'a Node,
    /// The position of its group, in the order in which they started.
    group: usize,
    started: SystemTime,
    took: Duration,
    result: Result<Saved, Broken>,
    used: Used,
}

/// Runs what is not up to date. `tell` hears about everything on the way.
pub fn run(
    context: &Context<'_>,
    plan: &Plan<'_>,
    ledger: &mut Ledger,
    mut tell: impl FnMut(Event<'_>),
) -> Report {
    let gate = plan.late.as_ref().map(|(from, late)| Gate {
        engine: context.engine,
        late,
        repeats: plan.project.repeats(),
        from: *from,
    });
    let context = &Context {
        engine: gate.as_ref().map_or(context.engine, |gate| gate),
        ..*context
    };
    // More would only make each of them slower. Two always fit, because many
    // steps wait for a disk or the network.
    let most = thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(2, MOST);
    let mut report = Report::default();
    let mut waiting = plan.nodes.clone();
    // How many steps of each group are still running, and its places.
    let mut running: Vec<(usize, usize)> = Vec::new();
    let mut watches: BTreeMap<&str, Arc<Watch>> = BTreeMap::new();
    // Looked up when the first step starts, because a run that has nothing to do
    // does not need it.
    let mut per_gb: Option<Option<Duration>> = None;
    let clock = Instant::now();
    let began = SystemTime::now();
    let mut started: BTreeSet<&str> = BTreeSet::new();
    let (send, receive) = mpsc::channel();
    thread::scope(|scope| {
        loop {
            let busy = running.iter().filter(|(left, _)| *left > 0);
            let mut free = most.saturating_sub(busy.map(|(_, places)| places).sum());
            let mut groups: Vec<Group<'_>> = Vec::new();
            // In run order, so whatever this settles counts for the next one.
            let mut index = 0;
            while let Some(node) = waiting.get(index).copied() {
                let stopping = context.stop.load(Ordering::Relaxed);
                let Some(next) = decide(context, plan, node, &mut report, ledger, stopping) else {
                    index += 1;
                    continue;
                };
                let end = match next {
                    Next::Start(now) => {
                        let watch = Arc::new(Watch::default());
                        let member = Member {
                            node,
                            sharing: plan.sharing(&node.name, &report.ends, most),
                            now,
                            watch: Arc::clone(&watch),
                        };
                        let limits = context.limits_of(&member.now).of_query();
                        // Only a whole process has a limit for memory or disk.
                        let files = match limits.memory.is_some() || limits.disk.is_some() {
                            true => BTreeSet::new(),
                            false => run::remote_files(context.project, context.data, &member.now),
                        };
                        if !join(&mut groups, member, files, &mut free) {
                            index += 1;
                            continue;
                        }
                        watches.insert(&node.name, watch);
                        started.insert(&node.name);
                        tell(Event::Started(&node.name));
                        None
                    }
                    Next::Ready => None,
                    Next::End(end) => Some(end),
                };
                waiting.remove(index);
                if let Some(end) = end {
                    if matches!(end, End::Unchanged | End::Kept(_)) && !plan.uses_given(&node.name)
                    {
                        let kept = ledger.use_recipe(&node.name, &report.recipes);
                        note(&mut report, kept);
                    }
                    if plan.runs(node) {
                        let answer = report.answers.get(&node.name).copied();
                        tell(Event::Ended(&node.name, &end, answer));
                    }
                    report.ends.insert(node.name.clone(), end);
                }
            }
            if !groups.is_empty() && per_gb.is_none() {
                per_gb = Some(speed(plan, ledger));
                // A branch goes away, and then nobody can look at its runs.
                if !plan.project.is_branch() {
                    match history::keep(plan.project, context.store) {
                        Ok(project) => {
                            let new = NewPast {
                                project: &project,
                                started: began,
                                given: !plan.project.given.is_empty(),
                                before: None,
                            };
                            let past = ledger.begin_past(&new);
                            report.past = past.as_ref().ok().copied();
                            note(&mut report, past.map(|_| ()));
                            report.project = Some(project);
                        }
                        Err(error) => report.not_kept = Some(error.to_string()),
                    }
                }
            }
            let per_gb = per_gb.flatten();
            for group in groups {
                let place = running.len();
                running.push((group.members.len(), group.places));
                let recipes = report.recipes.clone();
                let send = send.clone();
                let context = *context;
                scope.spawn(move || work(&context, &group, place, &recipes, per_gb, &send));
            }
            if running.iter().all(|(left, _)| *left == 0) {
                break;
            }
            match receive.recv_timeout(TICK) {
                Ok(finished) => {
                    running[finished.group].0 -= 1;
                    let node = finished.node;
                    if let Some(watch) = watches.remove(&node.name[..]) {
                        let progress = watch.now();
                        if progress.files.is_some() {
                            tell(Event::Moved(&node.name, &progress));
                        }
                    }
                    let end = record(plan, finished, ledger, &mut report);
                    let answer = report.answers.get(&node.name).copied();
                    tell(Event::Ended(&node.name, &end, answer));
                    report.ends.insert(node.name.clone(), end);
                }
                Err(RecvTimeoutError::Timeout) => {
                    for (step, watch) in &watches {
                        tell(Event::Moved(step, &watch.now()));
                    }
                    tell(Event::Tick);
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    if let Some(past) = report.past {
        let steps = past::steps(plan, context, ledger, &report);
        let grade = past::grade(&started, &plan.grades, &report);
        let ended = steps.and_then(|steps| ledger.end_past(past, clock.elapsed(), grade, &steps));
        note(&mut report, ended);
    }
    report
}

/// How long this computer needs for 1 GB, if there is a program to measure. The
/// first time this takes a moment, so nothing may run yet.
fn speed(plan: &Plan<'_>, ledger: &Ledger) -> Option<Duration> {
    let mut nodes = plan.nodes.iter();
    let is_wanted = nodes.any(|node| matches!(node.kind, Kind::Command(_)));
    ledger.computer().filter(|_| is_wanted)?.per_gb().ok()
}

/// What happens to a node whose turn it could be.
enum Next {
    /// The node, with only those sources of its inputs that ran.
    Start(Box<Node>),
    /// There is nothing to run: it is data, or part of another step.
    Ready,
    End(End),
}

/// Returns nothing if the node has to wait. Works out its recipe if not.
fn decide(
    context: &Context<'_>,
    plan: &Plan<'_>,
    node: &Node,
    report: &mut Report,
    ledger: &Ledger,
    stopping: bool,
) -> Option<Next> {
    let runs = plan.runs(node);
    let needs = &plan.needs[&node.name[..]];
    let is_stopped = |need: &&str| report.ends.get(*need) == Some(&End::Stopped);
    if needs.iter().any(is_stopped) {
        return Some(Next::End(End::Stopped));
    }
    let state = |need: &str| match report.ends.get(need) {
        Some(End::Unchanged | End::Kept(_) | End::Done(_)) => State::There,
        Some(End::LeftOut(said)) => State::LeftOut(said.clone()),
        Some(_) => State::Broken,
        // Data and merged steps have no end of their own, only a recipe.
        None if report.recipes.contains_key(need) && !plan.is_step(need) => State::There,
        None => State::Open,
    };
    let answer = |choice: &str| report.answers.get(choice).copied();
    let turn = choice::turn(context.project, node, state, answer);
    let (now, twice) = match turn {
        Turn::Wait => return None,
        Turn::LeftOut(said) => return Some(Next::End(End::LeftOut(said))),
        Turn::Broken(need) => {
            let cause = match report.ends.get(need) {
                Some(End::Skipped(cause)) => cause,
                _ => need,
            };
            return Some(Next::End(End::Skipped(cause.to_owned())));
        }
        Turn::Go(node) => (node, None),
        Turn::Twice(message) => (Box::new(node.clone()), Some(message)),
    };
    if stopping {
        return Some(Next::End(End::Stopped));
    }
    let failed = |message: String| {
        let message = format!("node `{}`: {message}", node.name);
        let problem = Problem::new(FILE, node.line, message);
        Some(Next::End(End::Failed(Duration::ZERO, problem)))
    };
    if let Some(message) = twice {
        return failed(message);
    }
    let store_error = |error| failed(format!("could not use the saved results: {error}"));
    // One that has to wait for a free place was here before.
    if !report.recipes.contains_key(&node.name) {
        let known = &report.recipes;
        match recipe::of_node(
            context.project,
            &now,
            context.data,
            context.store,
            known,
            &|_| false,
        ) {
            Ok(recipe) => report.recipes.insert(node.name.clone(), recipe),
            Err(error) => return store_error(error),
        };
    }
    if !runs {
        return Some(Next::Ready);
    }
    let recipe = match recipe_of(&report.recipes, &node.name) {
        Ok(recipe) => recipe,
        Err(message) => return failed(message),
    };
    let start = |now: Box<Node>| {
        let held = plan.held.get(&node.name).copied();
        let held = held.or_else(|| over_again(context.limits, &now, &recipe.key(), ledger));
        Some(match held {
            Some(why) => Next::End(End::NotRun(why)),
            None => Next::Start(now),
        })
    };
    if matches!(node.kind, Kind::Command(Command { reuse: false, .. })) {
        return start(now);
    }
    let gives = &context.project.outputs[&node.name];
    match context.store.get_as(&recipe.key(), gives) {
        Ok(Some(saved)) if !is_fresh(node, &saved) => start(now),
        Ok(Some(saved)) => match choice::answer(&saved) {
            Ok(answer) => {
                let answer = answer.map(|answer| (node.name.clone(), answer));
                report.answers.extend(answer);
                Some(Next::End(match node.kind {
                    Kind::Remote(_) => End::Kept(saved.made),
                    _ => End::Unchanged,
                }))
            }
            Err(message) => failed(message),
        },
        Ok(None) => start(now),
        Err(error) => store_error(error),
    }
}

/// Whether a saved result is not too old. Only what comes from a database is
/// ever that.
fn is_fresh(node: &Node, saved: &Saved) -> bool {
    match &node.kind {
        Kind::Remote(remote) => remote.reuse.allows(saved.made),
        _ => true,
    }
}

/// Adds a step to the groups that start now. Returns false if it has to wait,
/// because it would need a new group and there is no `free` place.
fn join<'a>(
    groups: &mut Vec<Group<'a>>,
    member: Member<'a>,
    remote_files: BTreeSet<String>,
    free: &mut usize,
) -> bool {
    let shares = |group: &mut Group<'_>| !group.remote_files.is_disjoint(&remote_files);
    // It can also be what connects several of them.
    let mut found = groups
        .extract_if(.., shares)
        .collect::<Vec<_>>()
        .into_iter();
    let mut group = match found.next() {
        Some(group) => group,
        None if *free == 0 => return false,
        None => Group {
            members: Vec::new(),
            remote_files: BTreeSet::new(),
            places: 0,
        },
    };
    for other in found {
        group.members.extend(other.members);
        group.remote_files.extend(other.remote_files);
        group.places += other.places;
    }
    if *free > 0 {
        *free -= 1;
        group.places += 1;
    }
    group.members.push(member);
    group.remote_files.extend(remote_files);
    groups.push(group);
    true
}

/// On a thread of its own. Sends one answer for every member.
fn work<'a>(
    context: &Context<'_>,
    group: &Group<'a>,
    place: usize,
    recipes: &Recipes,
    per_gb: Option<Duration>,
    send: &Sender<Finished<'a>>,
) {
    let started = SystemTime::now();
    let clock = Instant::now();
    let finish = |member: &Member<'a>, result, used| {
        let _ = send.send(Finished {
            node: member.node,
            group: place,
            started,
            took: clock.elapsed(),
            result,
            used,
        });
    };
    let members = &group.members;
    if let [member] = &members[..] {
        let used = Used {
            watch: Arc::clone(&member.watch),
            per_gb,
            ..Used::default()
        };
        let result = guarded(member.node, || {
            run::node(context, &member.now, recipes, member.sharing, &used)
        });
        return finish(member, result, used);
    }
    let left: Vec<AtomicBool> = members.iter().map(|_| AtomicBool::new(true)).collect();
    let once = |index: usize, result| {
        if left[index].swap(false, Ordering::Relaxed) {
            finish(&members[index], result, Used::default());
        }
    };
    let all = || work_together(context, group, recipes, &once);
    let _ = catch_unwind(AssertUnwindSafe(all));
    // Only after a mistake of ours is anything left.
    for (index, member) in members.iter().enumerate() {
        once(index, Err(our_mistake(member.node).into()));
    }
}

/// Runs SQL steps in one process of the engine. Each is saved as soon as it
/// ends, while the others go on.
fn work_together(
    context: &Context<'_>,
    group: &Group<'_>,
    recipes: &Recipes,
    finish: &(dyn Fn(usize, Result<Saved, Broken>) + Sync),
) {
    let used = Used::default();
    let members = &group.members;
    let budget = |member: &Member<'_>| context.budget_of(&member.now, None);
    let budgets: Vec<Budget<'_>> = members.iter().map(budget).collect();
    // The folder of a step is gone when it ends, so none of them can hold what
    // does not fit in memory.
    let shared = context.store.draft();
    let spill = shared.as_ref().map(|shared| shared.file("spill"));
    let mut jobs = Vec::new();
    let mut queries = Vec::new();
    for (index, member) in members.iter().enumerate() {
        let prepare = || {
            let (node, budget) = (&member.now, &budgets[index]);
            let run = Run::new(context, node, recipes, group.sharing(), &used, budget)?;
            let mut query = run.query()?;
            query.job.spill = spill.clone().map_err(|error| {
                run.problem(format!("could not write to `.cakrawala`: {error}"))
            })?;
            Ok::<_, Broken>((run, query))
        };
        match prepare() {
            Ok((run, query)) => {
                jobs.push(query.job.clone());
                queries.push(Some((index, run, query)));
            }
            Err(broken) => finish(index, Err(broken)),
        }
    }
    thread::scope(|scope| {
        let engine = context.engine;
        engine.run_together(&jobs, context.stop, &mut |job, result| {
            let Some((index, run, query)) = queries[job].take() else {
                return;
            };
            // Saving can take a while, and another one may end in that time.
            scope.spawn(move || {
                let save = || run.save_query(query, result);
                finish(index, guarded(members[index].node, save));
            });
        });
    });
}

/// Without this, everyone would wait for a thread that is gone.
fn guarded(node: &Node, work: impl FnOnce() -> Result<Saved, Broken>) -> Result<Saved, Broken> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(our_mistake(node).into()))
}

fn our_mistake(node: &Node) -> Problem {
    let message = format!("node `{}`: Cakrawala itself made a mistake here", node.name);
    Problem::new(FILE, node.line, message)
}

fn record(
    plan: &Plan<'_>,
    finished: Finished<'_>,
    ledger: &mut Ledger,
    report: &mut Report,
) -> End {
    let name = &finished.node.name;
    let took = finished.took;
    let answered = finished.result.and_then(|saved| {
        choice::answer(&saved).map_err(|message| {
            let message = format!("node `{name}`: {message}");
            Broken::from(Problem::new(FILE, finished.node.line, message))
        })
    });
    let (end, outcome, message) = match answered {
        Ok(answer) => {
            let answer = answer.map(|answer| (name.clone(), answer));
            report.answers.extend(answer);
            (End::Done(took), Outcome::Done, String::new())
        }
        Err(Broken {
            why: Why::Stopped, ..
        }) => (End::Stopped, Outcome::Stopped, String::new()),
        Err(Broken {
            why: Why::Over(over),
            problem,
        }) => {
            let message = problem.to_string();
            let files = finished.used.files.get().copied();
            let went = Went {
                over,
                problem,
                files,
            };
            (
                End::Over(took, Box::new(went)),
                Outcome::Over(over),
                message,
            )
        }
        Err(Broken {
            why: Why::TooHeavy(grade, weight),
            ..
        }) => return End::NotRun(NotRun::FoundOut(grade, weight)),
        Err(Broken { problem, .. }) => {
            let message = problem.to_string();
            (End::Failed(took, problem), Outcome::Failed, message)
        }
    };
    let recipe = report
        .recipes
        .get(name)
        .and_then(|recipe| recipe.as_ref().ok());
    let key = recipe.map(|recipe| recipe.key().to_string());
    let used = finished.used;
    let packages = used.packages.into_inner().unwrap_or_default();
    let items = used.items.into_inner().unwrap_or_default();
    let made_of = recipe.map(MadeOf::new);
    let new = NewRun {
        node: name,
        run: ledger::Run {
            key: key.unwrap_or_default(),
            started: finished.started,
            took,
            outcome,
            message,
        },
        packages: packages.as_deref(),
        given: plan.uses_given(name),
        items: &items,
        project: report.project.as_deref(),
        past: report.past,
    };
    let measured = used.measured.into_inner().unwrap_or_default();
    let added = match (made_of, ledger.computer().cloned()) {
        (Some(made_of), Some(computer)) if !measured.is_empty() => {
            let added = ledger.add_measured(&new, &made_of, &computer, &measured);
            // Losing the run too would be worse.
            added.or_else(|_| ledger.add(&new))
        }
        _ => ledger.add(&new),
    };
    note(report, added);
    if !measured.is_empty() {
        report.measured.insert(name.clone(), measured);
    }
    if outcome == Outcome::Done && !plan.uses_given(name) {
        let kept = ledger.use_recipe(name, &report.recipes);
        note(report, kept);
    }
    end
}

fn note(report: &mut Report, written: rusqlite::Result<()>) {
    if let Err(error) = written {
        report.not_recorded.get_or_insert(error.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Limits;

    /// The groups for these steps, each as its members and how many shares of
    /// the memory it gets. A step reads the files after its `:`.
    fn groups(steps: &[&str], most: usize) -> (Vec<(String, usize)>, Vec<String>) {
        let nodes: Vec<Node> = steps
            .iter()
            .map(|step| Node {
                name: step.split(':').next().expect("a name").to_owned(),
                line: 1,
                inputs: Vec::new(),
                after: Vec::new(),
                limits: Limits::default(),
                kind: Kind::Data(String::new()),
            })
            .collect();
        let (mut groups, mut waiting, mut free) = (Vec::new(), Vec::new(), most);
        for (node, step) in nodes.iter().zip(steps) {
            let member = Member {
                node,
                now: Box::new(node.clone()),
                sharing: most.min(steps.len()),
                watch: Arc::default(),
            };
            let files = step.split(':').nth(1).unwrap_or_default();
            let files = files.split_whitespace().map(str::to_owned).collect();
            if !join(&mut groups, member, files, &mut free) {
                waiting.push(node.name.clone());
            }
        }
        // Everything that runs at the same time fits in what DuckDB takes alone.
        let total: f64 = groups
            .iter()
            .map(|group| 1.0 / group.sharing() as f64)
            .sum();
        assert!(total <= 1.0, "{total}");
        let members = |group: &Group<'_>| {
            let names = group.members.iter().map(|member| &member.node.name[..]);
            (names.collect::<Vec<_>>().join(" "), group.places)
        };
        (groups.iter().map(members).collect(), waiting)
    }

    fn all(found: &[(&str, usize)]) -> Vec<(String, usize)> {
        let owned = |(names, places): &(&str, usize)| ((*names).to_owned(), *places);
        found.iter().map(owned).collect()
    }

    #[test]
    fn steps_with_the_same_remote_file_share_a_process() {
        let (found, waiting) = groups(&["a:x", "b", "c:x y", "d:z"], 8);
        assert_eq!(found, all(&[("b", 1), ("a c", 2), ("d", 1)]));
        assert!(waiting.is_empty());
        // The last one connects the others.
        let (found, _) = groups(&["a:x", "b:y", "c:x y"], 8);
        assert_eq!(found, all(&[("a b c", 3)]));
    }

    #[test]
    fn a_full_group_takes_more_steps_but_not_more_memory() {
        let (found, waiting) = groups(&["a:x", "b", "c:x", "d", "e:x"], 2);
        assert_eq!(found, all(&[("b", 1), ("a c e", 1)]));
        assert_eq!(waiting, ["d"]);
    }
}
