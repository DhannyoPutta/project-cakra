//! What the queries of a paid run pay after its start. Nobody knew the weight of some
//! when the run was paid, because an input was not there yet. Each of those is weighed
//! when its inputs are there, and pays before it starts. What a query with an open
//! weight does beyond it is counted while it runs, see `extra.rs`. The same is so for one
//! that does far more than it weighs, see `ROUGH`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::complexity::{Amount, Work};
use crate::extra::Extra;
use crate::paid::{ByTime, Price, bytes};
use crate::preflight::{self, Unknown};
use crate::project::Project;
use crate::run::{Counts, Engine, Failure, Job, Step};
use crate::wallet::{Refused, RunId, Wallet};

/// Weights are rough. 33 ordinary queries on 12 processors took one to six times as long as
/// their weight says, and one 23 times. So a query keeps its price up to this many times its
/// weight. What goes further was weighed wrong, for example a join in which every row has
/// the same key, and pays from there on.
const ROUGH: f64 = 6.0;
/// How long DuckDB works before it begins with a query, for example to find out how a text
/// file is written. This much is free too, on a busy computer.
const TO_BEGIN: Duration = Duration::from_millis(250);

/// Stands between a paid run and its engine. A run without a wallet has none.
pub(crate) struct Toll<'a> {
    pub project: &'a Project,
    pub engine: &'a dyn Engine,
    pub wallet: &'a Wallet,
    pub run: &'a RunId,
    /// The queries to weigh again, with what is known of their weight already.
    pub late: BTreeMap<String, f64>,
    /// Ends the whole run. Returns the reason if nobody was faster.
    pub end: &'a (dyn Fn(Refused) -> Option<Refused> + Sync),
    pub paid: Mutex<Taken>,
    pub extra: &'a Extra<'a>,
    /// The queries whose weight was open before the run.
    pub open: BTreeSet<String>,
    /// How long this computer needs for 1 GB.
    pub per_gb: Option<Duration>,
}

/// What the queries paid when they started.
#[derive(Default)]
pub(crate) struct Taken {
    /// Their own names, and those of the steps that run inside them.
    steps: BTreeMap<String, Weighed>,
    pub price: Price,
    /// The query that ended the run, because too little was left for it.
    pub refused: Option<(String, Refused)>,
}

/// What is known about a query, or about several together.
#[derive(Clone, Copy, Default)]
struct Weighed {
    weight: f64,
    is_open: bool,
}

/// What the jobs of one DuckDB did, in bytes like `Amount::weight`.
#[derive(Default)]
struct Did {
    all: f64,
    /// While one with an open weight ran.
    open: f64,
    /// Beyond what was paid before.
    owed: f64,
}

impl Toll<'_> {
    /// What was paid for a job when it starts, with the steps inside it.
    fn known(&self, job: &Job) -> Weighed {
        let taken = self.lock();
        let inside = job.steps.iter().map(|step| &step.name);
        let mut all = Weighed::default();
        for step in inside.chain(&job.step) {
            let before = || Weighed {
                weight: self.extra.known.get(step).copied().unwrap_or(0.0),
                is_open: self.open.contains(step),
            };
            let one = taken.steps.get(step).copied().unwrap_or_else(before);
            all.weight += one.weight;
            all.is_open |= one.is_open;
        }
        all
    }

    /// Runs jobs that have paid. If the weight of one is open or wrong, it pays on the way
    /// for what it does beyond that. One DuckDB does not tell which of its jobs worked, so
    /// those that run at the same time as an open one count with it.
    fn go(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        let known: Vec<Weighed> = jobs.iter().map(|job| self.known(job)).collect();
        let Some(per_gb) = self.per_gb else {
            return match jobs {
                [job] => done(0, self.engine.run(job, stop)),
                jobs => self.engine.run_together(jobs, stop, done),
            };
        };
        let paid: f64 = known.iter().map(|one| one.weight).sum();
        let most = ROUGH * paid + preflight::work(TO_BEGIN, per_gb);
        let so_far = Mutex::new(Did::default());
        let worked = |running: &[usize], more: Duration| {
            let more = preflight::work(more, per_gb);
            let open = running.iter().find(|job| known[**job].is_open);
            let mut so_far = so_far.lock().unwrap_or_else(PoisonError::into_inner);
            so_far.all += more;
            if open.is_some() {
                so_far.open += more;
            }
            let owed = f64::max(so_far.open - paid, so_far.all - most);
            let owed = owed.max(so_far.owed);
            let more = owed - so_far.owed;
            so_far.owed = owed;
            drop(so_far);
            let step = open.or(running.first());
            if let Some(step) = step.and_then(|job| jobs[*job].step.as_ref()) {
                self.extra.owes_more(step, more);
            }
        };
        self.engine.run_and_count(jobs, stop, &worked, done);
    }

    fn lock(&self) -> MutexGuard<'_, Taken> {
        self.paid.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Several can start at the same time, so each looks here again.
    fn owes(&self, taken: &Taken, step: &str) -> Option<f64> {
        let known = self.late.get(step)?;
        (!taken.steps.contains_key(step)).then_some(*known)
    }

    fn pay(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        let Some(query) = &job.step else {
            return Ok(());
        };
        let mut steps = job.steps.clone();
        steps.push(Step {
            name: query.clone(),
            sql: job.sql.clone(),
            inputs: job.inputs.clone(),
        });
        let is_paid = {
            let taken = self.lock();
            let mut steps = steps.iter();
            steps.all(|step| self.owes(&taken, &step.name).is_none())
        };
        if is_paid {
            return Ok(());
        }
        let weighed = self.engine.weigh(&steps, stop);
        // What was weighed after that says nothing.
        if stop.load(Ordering::Relaxed) {
            return Err(Failure::stopped());
        }

        let mut taken = self.lock();
        let (mut amount, mut known) = (Amount::default(), 0.0);
        let (mut names, mut by_time) = (Vec::new(), Vec::new());
        for (step, work) in steps.into_iter().zip(weighed) {
            let Some(before) = self.owes(&taken, &step.name) else {
                continue;
            };
            let mut weighed = Weighed::default();
            let why = match work {
                Ok(work) => {
                    let work = match step.name == *query {
                        true => work,
                        false => work.without_saving(),
                    };
                    weighed.weight = work.amount().weight();
                    amount = [amount, work.amount()].into_iter().sum();
                    known += before;
                    work.open.map(ByTime::AtLeast)
                }
                Err(failure) => {
                    let message = preflight::placed(self.project, &step.name, failure);
                    Some(ByTime::Unknown(Unknown::Broken(message)))
                }
            };
            weighed.is_open = why.is_some();
            by_time.extend(why.map(|why| (step.name.clone(), why)));
            names.push((step.name, weighed));
        }
        let data = bytes((amount.weight() - known).max(0.0));
        let keep = match by_time.is_empty() {
            true => 0,
            false => self.extra.keep,
        };
        self.extra.settle();
        if (data > 0 || keep > 0)
            && let Err(refused) = self.wallet.take_more_and_keep(self.run, data, keep)
        {
            if let Some(refused) = (self.end)(refused) {
                taken.refused = Some((query.clone(), refused));
            }
            return Err(Failure::stopped());
        }
        taken.steps.extend(names);
        taken.price.data = taken.price.data.saturating_add(data);
        taken.price.by_time.extend(by_time);
        Ok(())
    }
}

impl Engine for Toll<'_> {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        self.pay(job, stop)?;
        let mut result = Err(Failure::stopped());
        self.go(std::slice::from_ref(job), stop, &mut |_, ended| {
            result = ended;
        });
        result
    }

    fn run_together(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        // One that cannot pay ends the run, so the others do not start either.
        match jobs.iter().try_for_each(|job| self.pay(job, stop)) {
            Ok(()) => self.go(jobs, stop, done),
            Err(stopped) => (0..jobs.len()).for_each(|job| done(job, Err(stopped.clone()))),
        }
    }

    fn counts(&self) -> Option<&dyn Counts> {
        Some(self.extra)
    }

    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Result<Option<String>, Failure> {
        self.engine.remote_version(address, stop)
    }

    fn weigh(&self, steps: &[Step], stop: &AtomicBool) -> Vec<Result<Work, Failure>> {
        self.engine.weigh(steps, stop)
    }
}
