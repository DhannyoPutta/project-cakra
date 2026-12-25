//! Queries whose weight nobody knew when the user was asked, because an input was not
//! there yet. Each is weighed when its inputs are there, and does not start if the user
//! would have been asked about it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

use crate::complexity::{Amount, Grade, Work};
use crate::merge::Repeats;
use crate::preflight;
use crate::run::{Engine, Failure, Job, Step};

/// Stands between a run and its engine.
pub(crate) struct Gate<'a> {
    pub engine: &'a dyn Engine,
    pub late: &'a BTreeSet<String>,
    /// How often queries repeat the steps inside them.
    pub repeats: BTreeMap<String, Vec<(String, Repeats)>>,
    /// The user is asked from this grade on.
    pub from: Grade,
}

impl Gate<'_> {
    fn check(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        let Some(query) = &job.step else {
            return Ok(());
        };
        let mut steps = job.steps.clone();
        steps.push(Step {
            name: query.clone(),
            sql: job.sql.clone(),
            inputs: job.inputs.clone(),
            is_saved: true,
        });
        if !steps.iter().any(|step| self.late.contains(&step.name)) {
            return Ok(());
        }
        let weighed = self.engine.weigh(&steps, stop);
        // A mistake appears again when it runs, with more about it.
        let each = steps.iter().zip(weighed).filter_map(|(step, work)| {
            let work = work.ok()?;
            let ends = self.repeats.get(&step.name);
            let ends = ends.filter(|ends| ends.iter().any(|(end, _)| end == query));
            Some(match ends {
                Some(ends) => preflight::repeated(&work, ends, &|end| end == query).amount(),
                None => work.amount(),
            })
        });
        let amount: Amount = each.sum();
        match amount.grade() >= self.from {
            true => Err(Failure::too_heavy(amount)),
            false => Ok(()),
        }
    }
}

impl Engine for Gate<'_> {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        self.check(job, stop)?;
        self.engine.run(job, stop)
    }

    fn run_together(
        &self,
        jobs: &[Job],
        stop: &AtomicBool,
        done: &mut dyn FnMut(usize, Result<(), Failure>),
    ) {
        let (mut start, mut places) = (Vec::new(), Vec::new());
        for (place, job) in jobs.iter().enumerate() {
            match self.check(job, stop) {
                Ok(()) => {
                    start.push(job.clone());
                    places.push(place);
                }
                Err(failure) => done(place, Err(failure)),
            }
        }
        if !start.is_empty() {
            let done = &mut |job: usize, result| done(places[job], result);
            self.engine.run_together(&start, stop, done);
        }
    }

    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Result<Option<String>, Failure> {
        self.engine.remote_version(address, stop)
    }

    fn weigh(&self, steps: &[Step], stop: &AtomicBool) -> Vec<Result<Work, Failure>> {
        self.engine.weigh(steps, stop)
    }
}
