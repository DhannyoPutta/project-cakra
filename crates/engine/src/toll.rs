//! What the queries of a paid run pay after its start. Nobody knew the weight of some
//! when the run was paid, because an input was not there yet. Each of those is weighed
//! when its inputs are there, and pays before it starts. What a query with an open
//! weight does beyond it is counted while it runs, see `extra.rs`. The same is so for one
//! that does far more than it weighs, see `Sure`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::complexity::{Amount, Work};
use crate::extra::Extra;
use crate::paid::{ByTime, Price, bytes};
use crate::preflight::{self, Unknown};
use crate::project::Project;
use crate::run::{Counting, Counts, Engine, Failure, Job, Step};
use crate::wallet::{Refused, RunId, Wallet};

/// Weights are rough. Of 33 ordinary queries on 12 processors, nearly all took up to six
/// times as long as their weight says. So queries keep their price up to this many times
/// their weight, all of a run together. What goes further was weighed wrong, for example a
/// join in which every row has the same key, and pays from there on.
const ROUGH: f64 = 6.0;
/// What DuckDB does before it begins with a query, for example to find out how a text file
/// is written. In bytes that would take as long, because it also takes longer on a slow
/// computer. This much is free too, once for the run and then for each query. With other
/// programs on all processors, small queries needed up to 700e6 beyond their weight.
const FREE: (f64, f64) = (800e6, 200e6);

/// How much is never taken, for a run and for each query. Small queries need up to this much
/// on a busy computer, mostly to start.
const START: (f64, f64) = (200e6, 200e6);
// Otherwise a run would pay on the way for what is never taken.
const _: () = assert!(START.0 <= FREE.0 && START.1 <= FREE.1);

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
    /// How long this computer needs for 1 GB, if that is known.
    pub per_gb: Option<Duration>,
    pub sure: Mutex<Sure>,
    /// What we do ourselves for a program that is in its price, see `Work::beside`.
    /// Each is taken out by the first job for it, because it is all of them together.
    pub beside: Mutex<BTreeMap<String, f64>>,
}

/// The queries of a run of which the whole weight was known, all together.
#[derive(Default)]
pub(crate) struct Sure {
    count: f64,
    paid: f64,
    /// What they did, in bytes like `Amount::weight`.
    did: f64,
    /// What they paid beyond their price.
    owed: f64,
}

impl Sure {
    /// What they did beyond their price that is not owed. That is no reason to end a run,
    /// but it is taken at the end, as far as there is something left. Otherwise many small
    /// runs could do any amount of work for nothing.
    pub fn rest(&self) -> f64 {
        let most = START.0 + START.1 * self.count + ROUGH * self.paid;
        (self.did - self.owed - most).max(0.0)
    }

    /// How much they may do for their price.
    fn most(&self) -> f64 {
        FREE.0 + FREE.1 * self.count + ROUGH * self.paid
    }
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
        if let (None, Some(step)) = (&job.step, &job.helps) {
            let mut beside = self.beside.lock().unwrap_or_else(PoisonError::into_inner);
            return Weighed {
                weight: beside.remove(step).unwrap_or(0.0),
                is_open: self.open.contains(step),
            };
        }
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
        let name = |job: usize| {
            let Job { step, helps, .. } = &jobs[job];
            step.as_ref().or(helps.as_ref()).map_or("", String::as_str)
        };
        let owes = |job: usize, more: f64| match jobs[job].step {
            Some(_) => self.extra.owes_more(name(job), more),
            None => self.extra.owes_beside(name(job), more),
        };
        let open = known.iter().position(|one| one.is_open);
        // It can also have been up to date when the run was paid.
        if let Some(open) = open
            && !self.extra.hold(name(open))
        {
            return (0..jobs.len()).for_each(|job| done(job, Err(Failure::stopped())));
        }
        let paid: f64 = known.iter().map(|one| one.weight).sum();
        let sure = known.iter().filter(|one| !one.is_open);
        {
            let mut all = self.sure();
            all.count += jobs.len() as f64;
            all.paid += sure.map(|one| one.weight).sum::<f64>();
        }
        let did = Mutex::new(0.0);
        let worked = |running: &[usize], more: Duration| {
            let more = preflight::work(more, per_gb);
            if let Some(open) = running.iter().find(|job| known[**job].is_open) {
                let mut did = did.lock().unwrap_or_else(PoisonError::into_inner);
                let before = f64::max(*did - paid, 0.0);
                *did += more;
                let more = f64::max(*did - paid, 0.0) - before;
                drop(did);
                owes(*open, more);
            } else if let Some(one) = running.first() {
                let more = self.sure_did(name(*one), more);
                if more > 0.0 {
                    owes(*one, more);
                }
            }
        };
        let few = open.and_then(|open| self.extra.few(name(open)));
        let counting = Counting {
            few,
            worked: &worked,
        };
        self.engine.run_and_count(jobs, stop, &counting, done);
    }

    fn sure(&self) -> MutexGuard<'_, Sure> {
        self.sure.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns what it owes for that. A run pays from what is set aside a little later than
    /// from `most` on, because without that it has to end there, and goes on until it does.
    fn sure_did(&self, step: &str, more: f64) -> f64 {
        let mut sure = self.sure();
        sure.did += more;
        let most = sure.most();
        let beyond = sure.did - most;
        let look = self.extra.in_one_look();
        let owed = sure.owed.max(beyond - look);
        let more = owed - sure.owed;
        sure.owed = owed;
        let is_near = sure.did > f64::max(most / 2.0, most - self.extra.until_held());
        drop(sure);
        if is_near {
            self.extra.hold_soon(step);
        }
        if beyond > 0.0 {
            self.extra.must_fit(step, more + beyond.min(look));
        }
        more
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
        self.extra.settle();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// As much as 12 small ones did at most when 12 programs and the disk were busy.
    #[test]
    fn ordinary_queries_pay_their_price_on_a_busy_computer() {
        let mut all = Sure {
            count: 12.0,
            paid: 26e6,
            did: 12.0 * 200e6,
            owed: 0.0,
        };
        assert_eq!(bytes(all.rest()), 0);
        all.did *= 2.0;
        assert!(all.rest() > 1e9);
    }
}
