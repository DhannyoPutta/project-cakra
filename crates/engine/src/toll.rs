//! What the queries of a paid run pay after its start. Nobody knew the weight of some
//! when the run was paid, because an input was not there yet. Each of those is weighed
//! when its inputs are there, and pays before it starts. What a query with an open
//! weight does beyond it is counted while it runs, see `extra.rs`.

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
    /// How long this computer needs for 1 GB, if anything is open.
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

    /// Runs jobs that have paid. If the weight of one is open, it pays on the way for
    /// what it does beyond that. One DuckDB does not tell which of its jobs worked, so
    /// those that run at the same time as an open one count with it.
    fn go(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        let known: Vec<Weighed> = jobs.iter().map(|job| self.known(job)).collect();
        let per_gb = self.per_gb.filter(|_| known.iter().any(|one| one.is_open));
        let Some(per_gb) = per_gb else {
            return match jobs {
                [job] => done(0, self.engine.run(job, stop)),
                jobs => self.engine.run_together(jobs, stop, done),
            };
        };
        let paid: f64 = known.iter().map(|one| one.weight).sum();
        let so_far = Mutex::new(0.0);
        let worked = |running: &[usize], more: Duration| {
            let open = running.iter().find(|job| known[**job].is_open);
            let Some(step) = open.and_then(|job| jobs[*job].step.as_ref()) else {
                return;
            };
            let mut so_far = so_far.lock().unwrap_or_else(PoisonError::into_inner);
            let before = f64::max(*so_far - paid, 0.0);
            *so_far += preflight::work(more, per_gb);
            let now = f64::max(*so_far - paid, 0.0);
            drop(so_far);
            self.extra.owes_more(step, now - before);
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
