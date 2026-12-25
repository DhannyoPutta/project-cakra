//! What the queries of a paid run pay after its start. Nobody knew the weight of some
//! when the run was paid, because an input was not there yet. Each of those is weighed
//! when its inputs are there, and pays before it starts. What a query with an open
//! weight does beyond it is counted while it runs, see `extra.rs`. The same is so for all
//! others, because weights are rough and can be wrong, see `Sure`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::complexity::{Amount, Work};
use crate::extra::Extra;
use crate::paid::{ByTime, Price, bytes};
use crate::preflight::{self, Unknown};
use crate::project::Project;
use crate::run::{Counting, Counts, Engine, Failure, Job, Step, Worked};
use crate::wallet::{Refused, RunId, Wallet};

/// Stands between a paid run and its engine. A run without a wallet has none.
pub(crate) struct Toll<'a> {
    pub project: &'a Project,
    pub engine: &'a dyn Engine,
    pub wallet: &'a Wallet,
    pub run: &'a RunId,
    /// The queries to weigh again, with what is known of their weight already.
    pub late: BTreeMap<String, f64>,
    /// The steps that run, with those inside them.
    pub runs: &'a BTreeSet<String>,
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

/// The queries of a run of which the whole weight was known, all together. One that needs less
/// than its price pays for another in this way.
#[derive(Default)]
pub(crate) struct Sure {
    paid: f64,
    /// What they did, in bytes like `Amount::weight`.
    did: f64,
    /// What they paid beyond their price.
    owed: f64,
    /// What closing their DuckDBs will take.
    closing: f64,
}

/// Does something at the end, also after a mistake of ours.
struct Finally<F: Fn()>(F);

impl<F: Fn()> Drop for Finally<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

impl Sure {
    /// Returns what they owe for that.
    fn did(&mut self, more: f64) -> f64 {
        self.did += more;
        let owed = self.owed.max(self.did - self.paid);
        let more = owed - self.owed;
        self.owed = owed;
        more
    }

    /// How much of the closing is not paid already.
    fn closing(&self) -> u64 {
        let paid = self.paid + self.owed - self.did;
        bytes((self.closing - paid).max(0.0))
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
    /// What was paid for a job when it starts, with the steps inside it. Those can be inside
    /// others too, and were paid only once.
    fn known(&self, job: &Job) -> Weighed {
        let inside = job.steps.iter().map(|step| &step.name);
        let mut all = Weighed::default();
        if let (None, Some(step)) = (&job.step, &job.helps) {
            let mut beside = self.beside.lock().unwrap_or_else(PoisonError::into_inner);
            let weight = beside.remove(step).unwrap_or(0.0);
            return Weighed {
                weight: self.extra.draw(weight),
                is_open: self.open.contains(step),
            };
        }
        for step in inside.chain(&job.step) {
            let before = || Weighed {
                weight: self.extra.known.get(step).copied().unwrap_or(0.0),
                is_open: self.open.contains(step),
            };
            let one = self.lock().steps.get(step).copied();
            let one = one.unwrap_or_else(before);
            all.weight += self.extra.draw_once(step, one.weight);
            all.is_open |= one.is_open;
        }
        all
    }

    /// Runs jobs that have paid. If the weight of one is open or wrong, it pays on the way
    /// for what it does beyond that. One DuckDB does not tell which of its jobs worked, so
    /// those that start together with an open one count with it.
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
        let owes = |job: usize, more: f64| {
            let is_known = !known[job].is_open;
            match jobs[job].step {
                Some(_) => self.extra.owes_more(name(job), more, is_known),
                None => self.extra.owes_beside(name(job), more, is_known),
            }
        };
        let open = known.iter().position(|one| one.is_open);
        let few = self
            .extra
            .few_for_query(name(open.unwrap_or(0)), open.is_none());
        let place = few.and_then(|few| Some((few, self.extra.wait_for_place(stop)?)));
        let Some((few, _place)) = place else {
            return (0..jobs.len()).for_each(|job| done(job, Err(Failure::stopped())));
        };
        let paid: f64 = known.iter().map(|one| one.weight).sum();
        let of_these = Mutex::new(Sure::default());
        let all = match open {
            Some(_) => &of_these,
            None => &self.sure,
        };
        let lock = || all.lock().unwrap_or_else(PoisonError::into_inner);
        lock().paid += paid;
        // A job that starts again does so in another DuckDB.
        let closing = Mutex::new(0.0);
        let look = |worked: Worked| {
            let mut closing = closing.lock().unwrap_or_else(PoisonError::into_inner);
            let mut all = lock();
            let before = all.closing();
            let more = all.did(preflight::work(worked.more, per_gb));
            let now = preflight::work(worked.closing, per_gb);
            all.closing += now - *closing;
            *closing = now;
            self.extra.closes(open.is_none(), before, all.closing());
            more
        };
        let _closed = Finally(|| {
            look(Worked::default());
        });
        let worked = |running: &[usize], worked: Worked| {
            let more = look(worked);
            let mut open = running.iter().filter(|job| known[**job].is_open);
            if let Some(job) = open.next().or(running.first()) {
                owes(*job, more);
            }
        };
        let counting = Counting {
            few,
            worked: &worked,
        };
        self.engine.run_and_count(jobs, stop, &counting, done);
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
            is_saved: true,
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
        let repeats = self.project.repeats();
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
                    // It pays once, for all that take it along.
                    let work = match repeats.get(&step.name) {
                        Some(ends) if step.name != *query => {
                            let counts = |end: &str| end == query || self.runs.contains(end);
                            preflight::repeated(&work, ends, &counts)
                        }
                        _ => work,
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
        self.extra.adds(data);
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

    #[test]
    fn queries_owe_what_they_did_beyond_their_price_and_only_once() {
        let mut all = Sure {
            paid: 100.0,
            ..Sure::default()
        };
        let owed = [60.0, 60.0, 30.0].map(|more| all.did(more));
        assert_eq!(owed, [0.0, 20.0, 30.0]);
        // Another one that needs less than its price.
        all.paid += 40.0;
        assert_eq!(all.did(10.0), 0.0);
    }

    #[test]
    fn closing_is_set_aside_as_far_as_the_price_does_not_pay_for_it() {
        let mut all = Sure {
            paid: 100.0,
            closing: 30.0,
            ..Sure::default()
        };
        let closing = [60.0, 20.0, 50.0].map(|more| {
            all.did(more);
            all.closing()
        });
        assert_eq!(closing, [0, 10, 30]);
    }
}
