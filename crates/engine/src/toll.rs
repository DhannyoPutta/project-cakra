//! Queries whose weight nobody knew when a run was paid, because an input was not
//! there yet. Each is weighed when its inputs are there, and pays before it starts.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::complexity::{Amount, Work};
use crate::paid::{ByTime, Price, bytes};
use crate::preflight::{self, Unknown};
use crate::project::Project;
use crate::run::{Engine, Failure, Job, Step};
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
}

/// What the queries paid when they started.
#[derive(Default)]
pub(crate) struct Taken {
    /// Their own names, and those of the steps that run inside them.
    steps: BTreeSet<String>,
    pub price: Price,
    /// The query that ended the run, because too little was left for it.
    pub refused: Option<(String, Refused)>,
}

impl Toll<'_> {
    /// Several can start at the same time, so each looks here again.
    fn owes(&self, taken: &Taken, step: &str) -> Option<f64> {
        let known = self.late.get(step)?;
        (!taken.steps.contains(step)).then_some(*known)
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
        let lock = || self.paid.lock().unwrap_or_else(PoisonError::into_inner);
        let is_paid = {
            let taken = lock();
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

        let mut taken = lock();
        let (mut amount, mut known) = (Amount::default(), 0.0);
        let (mut names, mut by_time) = (Vec::new(), Vec::new());
        for (step, work) in steps.into_iter().zip(weighed) {
            let Some(before) = self.owes(&taken, &step.name) else {
                continue;
            };
            let why = match work {
                Ok(work) => {
                    let work = match step.name == *query {
                        true => work,
                        false => work.without_saving(),
                    };
                    amount = [amount, work.amount()].into_iter().sum();
                    known += before;
                    work.open.map(ByTime::AtLeast)
                }
                Err(failure) => {
                    let message = preflight::placed(self.project, &step.name, failure);
                    Some(ByTime::Unknown(Unknown::Broken(message)))
                }
            };
            by_time.extend(why.map(|why| (step.name.clone(), why)));
            names.push(step.name);
        }
        let data = bytes((amount.weight() - known).max(0.0));
        if data > 0
            && let Err(refused) = self.wallet.take_more(self.run, data)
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
        self.engine.run(job, stop)
    }

    fn run_together(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        // One that cannot pay ends the run, so the others do not start either.
        match jobs.iter().try_for_each(|job| self.pay(job, stop)) {
            Ok(()) => self.engine.run_together(jobs, stop, done),
            Err(stopped) => (0..jobs.len()).for_each(|job| done(job, Err(stopped.clone()))),
        }
    }

    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Result<Option<String>, Failure> {
        self.engine.remote_version(address, stop)
    }

    fn weigh(&self, steps: &[Step], stop: &AtomicBool) -> Vec<Result<Work, Failure>> {
        self.engine.weigh(steps, stop)
    }
}
