//! Estimates several steps at the same time. A step waits only for the files
//! and the steps that it reads, so a slow one does not hold up the others.

use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use duckdb::Connection;

use super::look::{self, File, Files, Known, Learned, Table};
use super::weigh;
use super::{TOO_LONG, Weighed};
use crate::run::{Failure, Source, Step};

/// Enough for a plan as deep as DuckDB makes it.
const STACK_BYTES: usize = 64 * 1024 * 1024;

/// How many steps to estimate at the same time. At least two, so that a slow
/// one does not hold up the others.
const THREADS: (usize, usize) = (2, 8);

/// How long DuckDB may plan one step. It calculates a number such as the one
/// after `LIMIT` while it does that, and nothing can interrupt it.
const PATIENCE: Duration = Duration::from_secs(10);

/// How long everything else for one step may take. That is counted before it is done, so
/// this only ends what went wrong, and never something slow on a busy computer.
const LONGEST: Duration = Duration::from_secs(120);

/// Gets the answer for each step, with its position.
pub(super) type Tell<'a> = &'a (dyn Fn(usize, Result<Weighed, Failure>) + Sync);
pub(super) type Begin<'a> = &'a (dyn Fn(usize) + Sync);

/// Answers for each step, in any order. They come in run order, and an input
/// can be the result of an earlier one, which is then an estimate too.
///
/// With `one_by_one`, the first step without an answer is the one that ended
/// this process.
///
/// `begin` gets the position of each step when a thread starts with it.
pub(super) fn weigh(steps: &[Step], one_by_one: bool, begin: Begin<'_>, tell: Tell<'_>) {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let threads = match one_by_one {
        true => 1,
        false => cores.clamp(THREADS.0, THREADS.1).min(steps.len()),
    };
    match start(steps, threads) {
        Ok((duckdbs, files)) => {
            let crew = Crew::new(steps, one_by_one, files.here, begin, tell);
            crew.work(duckdbs, files.on_web);
        }
        Err(failure) => {
            for step in 0..steps.len() {
                tell(step, Err(failure.clone()));
            }
        }
    }
}

/// What one thread works with: a DuckDB that makes plans and cannot reach any
/// file, and one that looks at the files.
type DuckDbs = (Connection, Connection);

fn start(steps: &[Step], threads: usize) -> Result<(Vec<DuckDbs>, Files), Failure> {
    let (files, lookers) = Files::open(steps, threads)?;
    let planners = weigh::planners(threads)?;
    Ok((planners.into_iter().zip(lookers).collect(), files))
}

enum Task {
    File(String, Box<File>),
    Step(usize, Vec<Known>),
}

/// Where an input comes from.
enum Need {
    File(String),
    /// Several, if one of them will take the place of the others.
    Steps(Vec<usize>),
}

struct State {
    /// The files on this computer that nobody has looked at yet.
    files: BTreeMap<String, File>,
    looked_at: HashMap<String, Known>,
    is_started: Vec<bool>,
    /// What comes out of each step that has its answer.
    results: Vec<Option<Known>>,
    /// The steps that a thread works on. Those that already have an answer took too long.
    running: BTreeMap<usize, Since>,
}

/// Since when a thread works on a step, and since when it waits for a plan, if it does.
#[derive(Clone, Copy)]
struct Since {
    start: Instant,
    plan: Option<Instant>,
}

impl Since {
    fn is_too_long(self) -> bool {
        let is_over = |since: Instant, most| since.elapsed() > most;
        self.plan.is_some_and(|since| is_over(since, PATIENCE)) || is_over(self.start, LONGEST)
    }
}

struct Crew<'a> {
    steps: &'a [Step],
    one_by_one: bool,
    needs: Vec<Vec<Need>>,
    state: Mutex<State>,
    changed: Condvar,
    learned: Learned,
    begin: Begin<'a>,
    tell: Tell<'a>,
}

impl<'a> Crew<'a> {
    fn new(
        steps: &'a [Step],
        one_by_one: bool,
        files: BTreeMap<String, File>,
        begin: Begin<'a>,
        tell: Tell<'a>,
    ) -> Self {
        let need = |step: usize, source: &Source| match source {
            Source::Step(name) => {
                let earlier = 0..step;
                Need::Steps(earlier.filter(|step| steps[*step].name == *name).collect())
            }
            file => Need::File(look::name_of(file)),
        };
        let needs = steps.iter().enumerate().map(|(place, step)| {
            let inputs = step.inputs.iter();
            inputs.map(|input| need(place, &input.source)).collect()
        });
        Self {
            steps,
            one_by_one,
            needs: needs.collect(),
            state: Mutex::new(State {
                files,
                looked_at: HashMap::new(),
                is_started: vec![false; steps.len()],
                results: vec![None; steps.len()],
                running: BTreeMap::new(),
            }),
            changed: Condvar::new(),
            learned: Learned::default(),
            begin,
            tell,
        }
    }

    /// Returns when every step has its answer. Ends this process instead if a
    /// thread is still busy with a step that takes too long.
    fn work(&self, duckdbs: Vec<DuckDbs>, on_web: Vec<(String, Source)>) {
        thread::scope(|scope| {
            let mut threads = 0;
            for (planner, looker) in duckdbs {
                let work = move || or_end(|| self.take_tasks(&planner, &looker));
                let thread = thread::Builder::new().stack_size(STACK_BYTES);
                threads += usize::from(thread.spawn_scoped(scope, work).is_ok());
            }
            scope.spawn(move || {
                or_end(|| look::look_on_web(on_web, &|name, table| self.looked_at(name, table)));
            });
            self.watch(threads);
        });
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take_tasks(&self, planner: &Connection, looker: &Connection) {
        while let Some(task) = self.next() {
            match task {
                Task::File(name, file) => self.looked_at(name, file.look(looker)),
                Task::Step(place, inputs) => {
                    let step = &self.steps[place];
                    let plans = |is_planning: bool| {
                        if let Some(since) = self.state().running.get_mut(&place) {
                            since.plan = is_planning.then(Instant::now);
                        }
                    };
                    let learned = &self.learned;
                    let found = weigh::one(planner, looker, step, place, inputs, learned, &plans);
                    self.answer(&mut self.state(), place, found);
                    self.changed.notify_all();
                }
            }
        }
    }

    /// Waits until there is something to do. `None` when all steps have started.
    fn next(&self) -> Option<Task> {
        let mut state = self.state();
        while state.is_started.contains(&false) {
            if let Some(task) = self.pick(&mut state) {
                return Some(task);
            }
            let waited = self.changed.wait(state);
            state = waited.unwrap_or_else(PoisonError::into_inner);
        }
        None
    }

    /// The first step that has all it reads, or a file that one needs.
    fn pick(&self, state: &mut State) -> Option<Task> {
        for (step, needs) in self.needs.iter().enumerate() {
            if state.is_started[step] {
                continue;
            }
            let mut inputs = Vec::new();
            for need in needs {
                if let Need::File(name) = need
                    && let Some((name, file)) = state.files.remove_entry(name)
                {
                    return Some(Task::File(name, Box::new(file)));
                }
                inputs.extend(state.get(need));
            }
            if inputs.len() == needs.len() {
                state.is_started[step] = true;
                let since = Since {
                    start: Instant::now(),
                    plan: None,
                };
                state.running.insert(step, since);
                (self.begin)(step);
                return Some(Task::Step(step, inputs));
            }
            if self.one_by_one {
                return None;
            }
        }
        None
    }

    fn looked_at(&self, name: String, table: Result<Table, Failure>) {
        let table = table.map(Arc::new);
        self.state().looked_at.insert(name, table);
        self.changed.notify_all();
    }

    fn answer(&self, state: &mut State, step: usize, found: Result<(Weighed, Table), Failure>) {
        state.running.remove(&step);
        // It can have been given up already.
        if state.results[step].is_none() {
            let (weighed, table) = match found {
                Ok((weighed, table)) => (Ok(weighed), Ok(Arc::new(table))),
                Err(failure) => (Err(failure.clone()), Err(failure)),
            };
            state.results[step] = Some(table);
            (self.tell)(step, weighed);
        }
    }

    /// Gives up steps that take too long, until every step has its answer.
    fn watch(&self, threads: usize) {
        let mut state = self.state();
        while state.results.iter().any(Option::is_none) {
            let waited = self.changed.wait_timeout(state, Duration::from_millis(100));
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
            let running = state.running.clone();
            for (step, since) in &running {
                if state.results[*step].is_none() && since.is_too_long() {
                    self.answer(&mut state, *step, Err(Failure::new(TOO_LONG)));
                    // Its thread is still busy with it.
                    state.running.insert(*step, *since);
                    self.changed.notify_all();
                }
            }
            if state.given_up() >= threads {
                break;
            }
        }
        if state.given_up() > 0 {
            // The engine asks again for the steps without an answer.
            end();
        }
    }
}

impl State {
    fn get(&self, need: &Need) -> Option<Known> {
        let steps = match need {
            Need::File(name) => return self.looked_at.get(name).cloned(),
            Need::Steps(steps) => steps,
        };
        let results = steps.iter().map(|step| self.results[*step].as_ref());
        let results = results.collect::<Option<Vec<_>>>()?;
        // Whoever reads one of several has to expect the largest.
        let size = |table: &Known| table.as_ref().map_or(0.0, |table| table.rows);
        let largest = results.into_iter().reduce(
            |one, other| {
                if size(one) < size(other) { other } else { one }
            },
        );
        let unknown = || Err(Failure::new("one of its inputs is not known"));
        Some(largest.cloned().unwrap_or_else(unknown))
    }

    /// How many threads are busy with a step that already has its answer.
    fn given_up(&self) -> usize {
        let running = self.running.keys();
        running
            .filter(|step| self.results[**step].is_some())
            .count()
    }
}

/// Without this thread the others could wait forever.
fn or_end(work: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(work)).is_err() {
        end();
    }
}

fn end() {
    look::delete_folders();
    process::exit(1);
}
