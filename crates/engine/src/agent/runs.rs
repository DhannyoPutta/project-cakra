//! The runs that an agent started. Each has a thread of its own that holds the branch
//! still, pays from the wallet and remembers how it went, so that others can look at it,
//! wait for it and stop it.

use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::rows::only_the_kind;
use super::{Agent, Asking, Need, branch_name, hidden, in_use, lock};
use crate::branch::Branch;
use crate::choice::Answer;
use crate::flow::{End, Event, Plan};
use crate::ledger::Ledger;
use crate::paid::{Dearest, Heaviest, Paid, Payer, Refusal};
use crate::problem::Problem;
use crate::progress::Progress;
use crate::project::{Kind, Project};
use crate::recipe::Data;
use crate::run::Context;
use crate::store::Store;
use crate::wallet::Refused;

/// How many runs at the same time. Each one can fill the whole computer, and more would
/// only make all of them slower.
const MOST: usize = 2;

/// How many to remember after their end.
const REMEMBERED: usize = 50;

/// How long to wait for the end of all runs before we leave. What still works then ends
/// with us.
const PATIENCE: Duration = Duration::from_secs(10);

/// How often to look whether the one who waits has given up.
const PAUSE: Duration = Duration::from_millis(50);

/// How much of a log to keep in mind: the last lines, because the reason is there.
const LINES: usize = 20;
const END_OF_LOG: u64 = 16 * 1024;

#[derive(Default)]
pub(super) struct Runs {
    all: Mutex<Known>,
}

#[derive(Default)]
struct Known {
    runs: VecDeque<Arc<Run>>,
    started: usize,
    /// We are about to leave, so nothing may start any more.
    is_over: bool,
}

/// One run, from the first look at the data on.
pub struct Run {
    /// Such as `r1`. Only this server knows it.
    pub name: String,
    pub branch: String,
    began: Instant,
    stop: Arc<AtomicBool>,
    now: Mutex<Now>,
    changed: Condvar,
}

/// How far a run is.
#[derive(Debug, Clone, Default)]
pub struct Now {
    /// In run order. Empty until it is paid.
    pub steps: Vec<StepNow>,
    /// Nothing while it goes on.
    pub ended: Option<Ending>,
    /// Until its end, or until now.
    pub took: Duration,
}

#[derive(Debug, Clone)]
pub struct StepNow {
    pub name: String,
    pub state: StepState,
    /// The last lines that a program printed. Without our passwords.
    pub printed: Vec<String>,
    /// What to change in the project file, if that is why it failed.
    pub advice: Option<String>,
    /// It reads something hidden, so nothing that it says itself is here.
    pub is_silent: bool,
}

#[derive(Debug, Clone)]
pub enum StepState {
    Waiting,
    Running(Instant, Progress),
    Ended(End, Option<Answer>),
}

#[derive(Debug, Clone)]
pub enum Ending {
    /// Nothing ran, and no data was taken from the wallet.
    Refused(NoRun),
    Ran {
        /// All the data that it took from the wallet.
        price: u64,
        /// Why the wallet ended it, if it did, and at which query.
        ended_by: Option<Refused>,
        ended_at: Option<String>,
        /// Whether that is a Python step, which also pays for loading its packages.
        at_python: bool,
        /// Whether someone asked for the end.
        was_stopped: bool,
    },
}

/// Why a run did not start.
#[derive(Debug, Clone)]
pub enum NoRun {
    NeedsUser(Vec<Need>),
    TooMuch {
        needs: u64,
        left: u64,
        heaviest: Option<Heaviest>,
        dearest: Option<Dearest>,
    },
    /// See `Refusal::NoRoom`.
    NoRoom {
        needs: u64,
        left: u64,
        step: String,
        is_known: bool,
    },
    /// The wallet gives nothing.
    Unpaid(Refused),
    Mistakes(Vec<Problem>),
    /// There is no such step in this branch, but these are there.
    NoStep(String, Vec<String>),
    Stopped,
    Because(String),
}

impl From<Refusal> for NoRun {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::TooMuch {
                needs,
                left,
                heaviest,
                dearest,
            } => Self::TooMuch {
                needs,
                left,
                heaviest,
                dearest,
            },
            Refusal::NoRoom {
                needs,
                left,
                step,
                is_known,
            } => Self::NoRoom {
                needs,
                left,
                step,
                is_known,
            },
            Refusal::Wallet(refused) => Self::Unpaid(refused),
            Refusal::Stopped => Self::Stopped,
            Refusal::Unclear(reason) => Self::Because(reason),
        }
    }
}

impl NoRun {
    /// Whoever looks at something that stopped halfway finds mistakes that are none. The
    /// wallet can end the question in the same way as the one who asked.
    fn unless_stopped(self, stop: &AtomicBool, ended: &Mutex<Option<Refused>>) -> Self {
        let is_doubtful = matches!(
            self,
            Self::Stopped | Self::Because(_) | Self::Mistakes(_) | Self::NeedsUser(_)
        );
        match is_doubtful && stop.load(Ordering::Relaxed) {
            true => lock(ended).clone().map_or(Self::Stopped, Self::Unpaid),
            false => self,
        }
    }
}

impl Runs {
    pub fn find(&self, name: &str) -> Option<Arc<Run>> {
        let known = lock(&self.all);
        known.runs.iter().find(|run| run.name == name).cloned()
    }

    /// Their names, the newest first.
    pub fn names(&self) -> Vec<String> {
        let known = lock(&self.all);
        known
            .runs
            .iter()
            .rev()
            .map(|run| run.name.clone())
            .collect()
    }

    fn add(&self, branch: &str, stop: Arc<AtomicBool>) -> Result<Arc<Run>, String> {
        let mut known = lock(&self.all);
        if known.is_over {
            return Err("this server is about to end".to_owned());
        }
        let going = known.runs.iter().filter(|run| !run.has_ended());
        let going: Vec<&str> = going.map(|run| &run.name[..]).collect();
        if going.len() >= MOST {
            return Err(format!(
                "{} are running already, and there are no more places",
                going.join(" and ")
            ));
        }
        known.started += 1;
        let run = Arc::new(Run {
            name: format!("r{}", known.started),
            branch: branch.to_owned(),
            began: Instant::now(),
            stop,
            now: Mutex::default(),
            changed: Condvar::new(),
        });
        if known.runs.len() >= REMEMBERED
            && let Some(oldest) = known.runs.iter().position(|run| run.has_ended())
        {
            known.runs.remove(oldest);
        }
        known.runs.push_back(Arc::clone(&run));
        Ok(run)
    }

    /// Ends all of them, and lets no other one start.
    pub fn end(&self) {
        let runs = {
            let mut known = lock(&self.all);
            known.is_over = true;
            known.runs.clone()
        };
        for run in &runs {
            run.stop();
        }
        let until = Instant::now() + PATIENCE;
        for run in &runs {
            run.wait(until, &AtomicBool::new(false));
        }
    }
}

impl Run {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn now(&self) -> Now {
        let mut now = lock(&self.now).clone();
        if now.ended.is_none() {
            now.took = self.began.elapsed();
        }
        now
    }

    fn has_ended(&self) -> bool {
        lock(&self.now).ended.is_some()
    }

    /// Until it has ended, but not longer than `until`, and only while somebody wants to
    /// know.
    pub fn wait(&self, until: Instant, gave_up: &AtomicBool) {
        let mut now = lock(&self.now);
        while now.ended.is_none() && !gave_up.load(Ordering::Relaxed) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            let waited = self.changed.wait_timeout(now, left.min(PAUSE));
            now = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    fn end(&self, ending: Ending) {
        let mut now = lock(&self.now);
        now.took = self.began.elapsed();
        now.ended = Some(ending);
        drop(now);
        self.changed.notify_all();
    }

    fn plan(&self, steps: Vec<&str>, hidden: &BTreeSet<String>) {
        let steps = steps.into_iter().map(|name| StepNow {
            name: name.to_owned(),
            state: StepState::Waiting,
            printed: Vec::new(),
            advice: None,
            is_silent: hidden.contains(name),
        });
        lock(&self.now).steps = steps.collect();
    }

    /// One that never started still has the log of an earlier run.
    fn is_running(&self, step: &str) -> bool {
        let now = lock(&self.now);
        let mut steps = now.steps.iter();
        steps.any(|known| known.name == step && matches!(known.state, StepState::Running(..)))
    }

    fn hear(&self, event: Event<'_>, work: &Work<'_>) {
        // Reading a log takes a moment, so nobody waits for that.
        let printed = match event {
            Event::Ended(
                name,
                End::Done(_) | End::Failed(..) | End::Stopped | End::Over(..),
                _,
            ) if work.is_heard(name) && self.is_running(name) && work.is_program(name) => {
                last_lines(&work.store, name).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        let mut now = lock(&self.now);
        let mut set = |name: &str, change: &mut dyn FnMut(&mut StepNow)| {
            if let Some(step) = now.steps.iter_mut().find(|step| step.name == name) {
                change(step);
            }
        };
        match event {
            Event::Started(name) => set(name, &mut |step| {
                step.state = StepState::Running(Instant::now(), Progress::default());
            }),
            Event::Moved(name, progress) => set(name, &mut |step| {
                if let StepState::Running(_, before) = &mut step.state {
                    before.clone_from(progress);
                    if !work.is_heard(name) {
                        before.forget_words();
                    }
                }
            }),
            Event::Ended(name, end, answer) => set(name, &mut |step| {
                let mut end = end.clone();
                if let End::Failed(_, problem) = &mut end {
                    step.advice = work.branch.undeclared(&problem.message);
                    problem.message = match step.is_silent {
                        true => only_the_kind(&problem.message).0,
                        false => work
                            .agent
                            .without_values(work.project, name, &problem.message),
                    };
                }
                step.state = StepState::Ended(end, answer);
                step.printed.clone_from(&printed);
            }),
            Event::Tick => {}
        }
    }
}

/// What the thread of a run needs until its end.
struct Work<'a> {
    agent: &'a Agent,
    branch: &'a Branch,
    store: Store,
    project: &'a Project,
    targets: &'a [String],
    /// The steps that read something hidden.
    hidden: BTreeSet<String>,
}

impl Asking {
    pub fn run_named(&self, name: &str) -> Option<Arc<Run>> {
        self.agent.runs.find(name)
    }

    /// Starts a run of `targets` in a branch, or of all its steps. This question goes on
    /// until the run pays for itself, so that looking at the data is not free either.
    pub fn run(self, branch: Branch, targets: Vec<String>) -> Result<Arc<Run>, NoRun> {
        let still = branch.start_run().map_err(NoRun::Because)?;
        // From here on, its files are those that will run.
        let mut project = self.load(&branch).map_err(|mistakes| {
            NoRun::Mistakes(mistakes).unless_stopped(&self.stop, &self.ended)
        })?;
        for target in &targets {
            let mut steps = project.nodes.iter();
            let is_step =
                steps.any(|node| node.name == *target && !matches!(node.kind, Kind::Data(_)));
            if !is_step {
                let steps = project.nodes.iter();
                let steps = steps.filter(|node| !matches!(node.kind, Kind::Data(_)));
                let steps = steps.map(|node| node.name.clone()).collect();
                return Err(NoRun::NoStep(target.clone(), steps));
            }
            project.keep(target);
        }
        let store = branch.store();
        let in_use = in_use(&store).map_err(NoRun::Because)?;
        let run = self
            .agent
            .runs
            .add(&branch_name(&branch), Arc::clone(&self.stop))
            .map_err(NoRun::Because)?;
        let its_run = Arc::clone(&run);
        let ended = Arc::clone(&self.ended);
        let agent = Arc::clone(&self.agent);
        thread::spawn(move || {
            let mut work = Work {
                agent: &agent,
                branch: &branch,
                store,
                project: &project,
                targets: &targets,
                hidden: BTreeSet::new(),
            };
            let run = its_run;
            let ending = catch_unwind(AssertUnwindSafe(|| work.go(self, &run)));
            let ending = ending.unwrap_or_else(|_| {
                let reason = "Cakrawala itself made a mistake here".to_owned();
                Err(NoRun::Because(reason))
            });
            let ending = ending.map_err(|why| why.unless_stopped(&run.stop, &ended));
            // Before anyone hears about the end, because then the files can change.
            let _ = work.store.sweep(in_use);
            drop(still);
            run.end(ending.unwrap_or_else(Ending::Refused));
        });
        Ok(run)
    }
}

impl Work<'_> {
    fn is_program(&self, step: &str) -> bool {
        let mut nodes = self.project.nodes.iter();
        nodes.any(|node| node.name == step && matches!(node.kind, Kind::Command(_)))
    }

    /// Whether an agent may know what a step says itself.
    fn is_heard(&self, step: &str) -> bool {
        self.agent.rows && !self.hidden.contains(step)
    }

    fn go(&mut self, asking: Asking, run: &Run) -> Result<Ending, NoRun> {
        let agent = self.agent;
        let unclear = |error: io::Error| NoRun::Because(error.to_string());
        let ended = Arc::clone(&asking.ended);
        let own = asking.project().map_err(|_| {
            NoRun::Because("the project itself has a mistake, and not the branch".to_owned())
        })?;
        let access = agent.access_of_branch(&own, self.branch, self.project);
        let access = access.map_err(NoRun::Because)?;
        let mut needs = access.needs;
        for (name, brand, ..) in self.project.missing_logins(self.targets) {
            let why = format!("the database {name} ({brand}) is not set up on this computer");
            needs.push(agent.need(why, &format!("connect {name}")));
        }
        let programs = &agent.programs;
        let checked = programs.check_for(self.project, &agent.guard, self.targets);
        let checked = match checked.map_err(unclear)? {
            Ok(checked) => Some(checked),
            Err(question) => {
                needs.extend(agent.needs_of(&question, self.branch));
                None
            }
        };
        self.hidden = hidden::readers(self.project).map_err(unclear)?;
        // Read for each run, so that a change of the user counts at once.
        let limits = agent.limits(&own.folder);
        let limits = limits.map_err(|need| needs.push(need)).ok();
        let (Some(approved), Some(checked), Some(limits), []) =
            (access.approved, checked, limits, &needs[..])
        else {
            return Err(NoRun::NeedsUser(needs));
        };

        let stop = &*run.stop;
        let data = Data::look(self.project, &self.store, &agent.engine, &approved, stop);
        if stop.load(Ordering::Relaxed) {
            return Err(NoRun::Stopped);
        }
        let plan = Plan::new(self.project, &data, self.targets);
        let mut ledger = Ledger::open(&self.store).map_err(unclear)?;
        let context = Context {
            project: &checked,
            data: &data,
            store: &self.store,
            engine: &agent.engine,
            stop,
            limits,
            guard: &agent.guard,
        };
        // The price is that of `weigh_branch`, which learns from earlier runs too.
        let payer = Payer::new(&agent.wallet, &run.branch)?.with_lessons();
        let mut asking = Some(asking);
        let paid = payer.run(&context, &approved, &plan, &mut ledger, |event| {
            if asking.take().is_some() {
                // The run is paid now, so the question does not have to be.
                run.plan(plan.steps().collect(), &self.hidden);
            }
            run.hear(event, self);
        });
        drop(asking);
        let Paid {
            used,
            ended_by,
            ended_at,
            ..
        } = paid?;
        let mut nodes = self.project.nodes.iter();
        let at_python = nodes.any(|node| {
            let is_python =
                matches!(&node.kind, Kind::Command(command) if command.python.is_some());
            is_python && ended_at.as_ref() == Some(&node.name)
        });
        let was_stopped = ended_by.is_none() && stop.load(Ordering::Relaxed);
        let ended_by = ended_by.or_else(|| lock(&ended).clone().filter(|_| was_stopped));
        Ok(Ending::Ran {
            price: used,
            was_stopped: was_stopped && ended_by.is_none(),
            ended_by,
            ended_at,
            at_python,
        })
    }
}

/// The end of what a step printed. It was cleaned of passwords before it was kept.
fn last_lines(store: &Store, step: &str) -> io::Result<Vec<String>> {
    let Some(mut log) = store.open_log(step)? else {
        return Ok(Vec::new());
    };
    let is_whole = !skip_to_end(&mut log)?;
    let mut end = Vec::new();
    log.take(END_OF_LOG).read_to_end(&mut end)?;
    let text = String::from_utf8_lossy(&end);
    // A progress bar goes back to the start of its line again and again.
    let mut lines: Vec<&str> = text.split(['\n', '\r']).collect();
    if !is_whole {
        // Half a line could also be half of something that should not be seen.
        lines.remove(0);
    }
    lines.retain(|line| !line.trim().is_empty());
    let first = lines.len().saturating_sub(LINES);
    Ok(lines[first..]
        .iter()
        .map(|line| (*line).to_owned())
        .collect())
}

/// Returns whether anything was left out.
fn skip_to_end(log: &mut File) -> io::Result<bool> {
    let start = log.metadata()?.len().saturating_sub(END_OF_LOG);
    log.seek(SeekFrom::Start(start))?;
    Ok(start > 0)
}
