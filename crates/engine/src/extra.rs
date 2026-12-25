//! Takes from the wallet what a step does beyond its price, while it does it: programs,
//! queries whose weight is open, and queries that were weighed wrong. When the wallet gives
//! no more, the whole run ends.
//!
//! Between two looks, a step goes on. What it does then is paid from what the run has set
//! aside, see `Wallet::hold`.
//!
//! Known limits: if a look takes longer than `BLIND`, a step can do more than that, for
//! example a program that starts thousands of others or a computer with a very busy disk. A
//! small wallet sets less aside. And macOS cannot give a program fewer processors.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::few::{self, Few};
use crate::minder;
use crate::paid::bytes;
use crate::preflight;
use crate::run::Counts;
use crate::wallet::{Held, Left, Owed, Refused, Room, RunId, Settled, Wallet};

/// How long a step can work before a look at it ends it: until the look, until the wallet
/// has answered, and until the step is gone. With programs on a busy computer, 90 to 200 ms
/// were measured.
const BLIND: Duration = Duration::from_millis(250);

/// The same for DuckDB, which is one process and quick to look at. Has the time to clear its
/// memory in it, too.
const BLIND_FOR_DUCKDB: Duration = Duration::from_millis(40);

/// How often a query looks whether it can start.
const TURN: Duration = Duration::from_millis(2);

/// How small a piece may be, as a part of what is set aside. Each has to wait for the disk.
const PIECES: u64 = 8;

/// What a step can do before we can end it. `per_gb` is how long a processor needs for 1 GB.
/// Queries with a known weight need less, because they pay on the way only for what is beyond.
pub(crate) fn room(per_gb: Duration, is_known: bool) -> Room {
    let blind = match is_known {
        true => BLIND_FOR_DUCKDB,
        false => BLIND,
    };
    Room {
        one: bytes(preflight::work(blind, per_gb)),
        processors: few::all(),
        is_known,
    }
}

pub(crate) struct Extra<'a> {
    pub wallet: &'a Wallet,
    pub run: &'a RunId,
    /// Ends the whole run. Returns the reason if nobody was faster.
    pub end: &'a (dyn Fn(Refused) -> Option<Refused> + Sync),
    /// What the price has in it for each step, with loading.
    pub known: BTreeMap<String, f64>,
    /// How long this computer needs for 1 GB. If nobody knows, nothing is counted either.
    pub per_gb: Option<Duration>,
    pub taken: Mutex<Beyond>,
    /// Only one pays at a time.
    pub paying: Mutex<()>,
    /// Tells the thread in `pay_all` that there is something to pay.
    pub wake: Mutex<Option<Sender<()>>>,
}

#[derive(Default)]
pub(crate) struct Beyond {
    /// How much more each step did than was known. Also has the last piece, for which
    /// too little was left.
    pub steps: BTreeMap<String, u64>,
    /// All data that the wallet gave for that, and what it gave for nothing.
    pub paid: u64,
    given: u64,
    /// What queries with a known weight did in all of that.
    known: u64,
    /// What is left of the price for steps that begin. All of them together never get more than
    /// the wallet took, although their weights can add up to more.
    credit: f64,
    /// What each step got of that when it began.
    drawn: BTreeMap<String, f64>,
    /// What closing every DuckDB that runs now will take, see `Worked::closing`.
    closing: Owed,
    /// What the wallet is asked for right now, and what they did since then.
    paying: Owed,
    owed: Owed,
    /// The step that did the last of it.
    last: String,
    /// The same for what we did for a program ourselves, such as writing out its tables.
    pub beside: BTreeMap<String, u64>,
    /// What was left in the wallet when we asked it the last time.
    left: Left,
    /// The groups of the programs that run now.
    groups: BTreeSet<u32>,
    /// How many programs run now, or are about to start.
    programs: usize,
    /// How many DuckDBs run queries now.
    duckdbs: usize,
    /// What is set aside, the processors that this pays for, and whether it is only enough for
    /// queries with a known weight.
    held: Option<(Held, Few, bool)>,
    /// The step that ended the run.
    pub refused: Option<(String, Refused)>,
}

impl Beyond {
    /// `left` is what is there besides that, and `price` what the wallet took for the steps.
    pub fn new(held: Option<(Held, bool)>, left: Left, price: f64) -> Self {
        Self {
            credit: price,
            held: held.map(|(held, is_known)| (held, Few::next(held.processors), is_known)),
            left,
            ..Self::default()
        }
    }

    fn draw(&mut self, weight: f64) -> f64 {
        let weight = weight.min(self.credit).max(0.0);
        self.credit -= weight;
        weight
    }

    pub fn held(&self) -> Held {
        self.held.map_or(Held::default(), |(held, ..)| held)
    }

    pub fn settled(&self) -> Settled {
        Settled {
            held: self.held(),
            known: self.known,
            given: self.given,
        }
    }
}

/// The place of one DuckDB, until it is dropped.
pub(crate) struct Place<'a>(&'a Mutex<Beyond>);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut taken = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        taken.duckdbs = taken.duckdbs.saturating_sub(1);
    }
}

impl Extra<'_> {
    fn lock(&self) -> MutexGuard<'_, Beyond> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The wallet took this much more for steps that begin later.
    pub fn adds(&self, price: u64) {
        self.lock().credit += price as f64;
    }

    /// What is paid already for something of this weight.
    pub fn draw(&self, weight: f64) -> f64 {
        self.lock().draw(weight)
    }

    /// The same for a step, which gets it only once.
    pub fn draw_once(&self, step: &str, weight: f64) -> f64 {
        let mut taken = self.lock();
        if taken.drawn.contains_key(step) {
            return 0.0;
        }
        let drawn = taken.draw(weight);
        taken.drawn.insert(step.to_owned(), drawn);
        drawn
    }

    /// Closing the DuckDBs of queries will take this much, and no longer what it was `before`.
    /// Only what no price pays for.
    pub fn closes(&self, is_known: bool, before: u64, now: u64) {
        let closing = &mut self.lock().closing;
        let closing = match is_known {
            true => &mut closing.known,
            false => &mut closing.data,
        };
        *closing = closing.saturating_sub(before).saturating_add(now);
    }

    /// The query did this much more beyond its price.
    pub fn owes_more(&self, step: &str, more: f64, is_known: bool) {
        self.take(step, is_known, |taken| {
            add(&mut taken.steps, step, bytes(more))
        });
    }

    /// We did this much more for the step, before or after its program.
    pub fn owes_beside(&self, step: &str, more: f64, is_known: bool) {
        self.take(step, is_known, |taken| {
            add(&mut taken.beside, step, bytes(more))
        });
    }

    /// Sets something aside before a step starts, if that is not done yet. If there is no room
    /// for that, the run ends. Says whether it goes on.
    fn hold(&self, step: &str, is_known: bool) -> bool {
        let Some(per_gb) = self.per_gb else {
            return true;
        };
        let mut taken = self.lock();
        let is_enough = taken
            .held
            .is_some_and(|(_, _, only_known)| is_known || !only_known);
        if is_enough || taken.refused.is_some() {
            return taken.refused.is_none();
        }
        match self.wallet.hold(self.run, room(per_gb, is_known)) {
            Ok((held, left)) => {
                let before = taken.held();
                let all = Held {
                    data: held.data.saturating_add(before.data),
                    given: held.given.saturating_add(before.given),
                    ..held
                };
                taken.held = Some((all, Few::next(held.processors), is_known));
                taken.left = left;
                true
            }
            Err(refused) => {
                self.end_for(&mut taken, step, refused);
                false
            }
        }
    }

    /// The processors for a query, where `None` are all, or nothing if the run ends here.
    pub fn few_for_query(&self, step: &str, is_known: bool) -> Option<Option<Few>> {
        self.hold(step, is_known).then(|| self.few_now())
    }

    fn few_now(&self) -> Option<Few> {
        self.per_gb?;
        match self.lock().held {
            Some((held, ..)) if held.processors >= few::all() => None,
            Some((_, few, _)) => Some(few),
            None => Some(Few::next(1)),
        }
    }

    /// Waits until one more DuckDB can start, or until the run ends. More than there are
    /// processors for them do not get more done, and starting and closing each takes work.
    pub fn wait_for_place(&self, stop: &AtomicBool) -> Option<Place<'_>> {
        while !stop.load(Ordering::Relaxed) {
            let mut taken = self.lock();
            let most = taken.held.map_or(few::all(), |(held, ..)| held.processors);
            if taken.duckdbs < most {
                taken.duckdbs += 1;
                return Some(Place(&self.taken));
            }
            drop(taken);
            std::thread::sleep(TURN);
        }
        None
    }

    /// Pays whenever there is something to pay, until `Closes`. On a thread of its own,
    /// because the disk can be busy, and whoever looks at a step cannot wait for that.
    pub fn pay_all(&self, wake: Receiver<()>) {
        for () in wake {
            self.settle();
        }
    }

    /// Nothing runs any more. The end of the run takes what is still owed.
    fn close(&self) {
        self.wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }

    fn wake(&self) {
        let wake = self.wake.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(wake) = &*wake {
            let _ = wake.send(());
        }
    }

    /// Pays what is owed now, so that the wallet says what is left in truth.
    pub fn settle(&self) {
        let _alone = self.paying.lock().unwrap_or_else(PoisonError::into_inner);
        let (owed, step) = {
            let mut taken = self.lock();
            if taken.owed.all() == 0 || taken.refused.is_some() {
                return;
            }
            taken.paying = std::mem::take(&mut taken.owed);
            (taken.paying, taken.last.clone())
        };
        let answer = self.wallet.settle(self.run, owed);
        let mut taken = self.lock();
        taken.paying = Owed::default();
        match answer {
            Ok((left, given)) => {
                taken.paid = taken.paid.saturating_add(owed.all() - given);
                taken.given = taken.given.saturating_add(given);
                taken.left = left;
            }
            Err(refused) => {
                taken.owed.add(owed);
                self.end_for(&mut taken, &step, used_up(refused));
            }
        }
    }

    fn end_for(&self, taken: &mut Beyond, step: &str, refused: Refused) {
        if taken.refused.is_none() {
            // Each has a thread that sees this too, but with many of them that takes a while.
            taken.groups.iter().copied().for_each(minder::freeze);
            let refused = (self.end)(refused);
            taken.refused = refused.map(|refused| (step.to_owned(), refused));
        }
    }

    /// `note` writes down what the step did, and says how much of that is new. Never waits
    /// for the disk, because the step goes on in the meantime.
    fn take(&self, step: &str, is_known: bool, note: impl FnOnce(&mut Beyond) -> u64) {
        let mut taken = self.lock();
        let more = note(&mut taken);
        let more = match is_known {
            true => Owed {
                data: 0,
                known: more,
            },
            false => Owed {
                data: more,
                known: 0,
            },
        };
        taken.known = taken.known.saturating_add(more.known);
        // After a refusal, the end of the run takes the rest.
        if taken.refused.is_some() || (more.all() == 0 && taken.closing.all() == 0) {
            return;
        }
        if more.all() > 0 {
            step.clone_into(&mut taken.last);
        }
        taken.owed.add(more);
        let mut all = taken.owed;
        all.add(taken.paying);
        all.add(taken.closing);
        if !all.fits(taken.left) {
            return self.end_for(&mut taken, step, Refused::DataUsedUp);
        }
        let is_paying = taken.paying.all() > 0;
        let held = taken.held();
        if taken.owed.all() >= (held.data + held.given) / PIECES && !is_paying {
            drop(taken);
            self.wake();
        }
    }
}

fn add(all: &mut BTreeMap<String, u64>, step: &str, more: u64) -> u64 {
    let before = all.entry(step.to_owned()).or_default();
    *before = before.saturating_add(more);
    more
}

/// Closes it when this is dropped.
pub(crate) struct Closes<'a>(pub &'a Extra<'a>);

impl Drop for Closes<'_> {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// The step is running already.
fn used_up(refused: Refused) -> Refused {
    match refused {
        Refused::NoData { .. } | Refused::NoRoom { .. } => Refused::DataUsedUp,
        other => other,
    }
}

impl Counts for Extra<'_> {
    fn did(&self, step: &str, paid: f64) {
        let known = self.known.get(step).copied().unwrap_or(0.0);
        self.take(step, false, |taken| {
            let drawn = match taken.drawn.get(step) {
                Some(drawn) => *drawn,
                None => {
                    let drawn = taken.draw(known);
                    taken.drawn.insert(step.to_owned(), drawn);
                    drawn
                }
            };
            let all = bytes((paid - drawn).max(0.0));
            let before = taken.steps.get(step).copied().unwrap_or(0);
            add(&mut taken.steps, step, all.saturating_sub(before))
        });
    }

    fn runs(&self, groups: &[u32], is_running: bool) {
        let mut taken = self.lock();
        for group in groups {
            match is_running {
                true => taken.groups.insert(*group),
                false => taken.groups.remove(group),
            };
        }
        // It started a moment too late.
        if is_running && taken.refused.is_some() {
            groups.iter().copied().for_each(minder::freeze);
        }
    }

    /// More programs than processors do not get more done when they compute, but each has to
    /// be looked at all the time, and with too many of them that comes too late.
    fn takes_place(&self) -> bool {
        let mut taken = self.lock();
        let is_free = taken.programs < few::all();
        taken.programs += usize::from(is_free);
        is_free
    }

    fn gives_place_back(&self) {
        let mut taken = self.lock();
        taken.programs = taken.programs.saturating_sub(1);
    }

    /// Without room for that, the run ends here.
    fn few(&self, step: &str) -> Option<Few> {
        self.hold(step, false);
        self.few_now()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The price is the worse of all bytes and all values, so it can be less than the weights
    /// of the steps together.
    #[test]
    fn steps_never_get_more_than_was_paid() {
        let mut taken = Beyond::new(None, Left::default(), 13.0);
        assert_eq!(
            [10.0, 10.0, 10.0].map(|weight| taken.draw(weight)),
            [10.0, 3.0, 0.0]
        );
    }
}
