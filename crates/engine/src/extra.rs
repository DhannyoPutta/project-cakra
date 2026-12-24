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

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::few::{self, Few};
use crate::paid::bytes;
use crate::preflight;
use crate::run::Counts;
use crate::wallet::{Held, Refused, Room, RunId, Wallet};

/// How long a step can work before a look at it ends it: until the look, until the wallet
/// has answered, and until the step is gone. With programs on a busy computer, 90 to 200 ms
/// were measured.
const BLIND: Duration = Duration::from_millis(250);

/// How small a piece may be, as a part of what is set aside. Each has to wait for the disk.
const PIECES: u64 = 8;

/// What a step can do before we can end it. `per_gb` is how long a processor needs for 1 GB.
pub(crate) fn room(per_gb: Duration) -> Room {
    Room {
        one: bytes(preflight::work(BLIND, per_gb)),
        processors: few::all(),
    }
}

pub(crate) struct Extra<'a> {
    pub wallet: &'a Wallet,
    pub run: &'a RunId,
    /// Ends the whole run. Returns the reason if nobody was faster.
    pub end: &'a (dyn Fn(Refused) -> Option<Refused> + Sync),
    /// The weight of each step that the price has in it.
    pub known: BTreeMap<String, f64>,
    /// Nothing if nobody knows how fast this computer is. Then nothing is counted either.
    pub room: Option<Room>,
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
    /// All that the wallet gave for that.
    pub paid: u64,
    /// What the wallet is asked for right now, and what they did since then.
    paying: u64,
    owed: u64,
    /// The step that did the last of it.
    last: String,
    /// What was left in the wallet after we paid the last time.
    left: Option<u64>,
    /// What is set aside, and the processors that this pays for.
    held: Option<(Held, Few)>,
    /// The step that ended the run.
    pub refused: Option<(String, Refused)>,
}

impl Beyond {
    pub fn holding(held: Option<Held>) -> Self {
        Self {
            held: held.map(with_few),
            ..Self::default()
        }
    }

    /// In bytes.
    pub fn held(&self) -> u64 {
        self.held.map_or(0, |(held, _)| held.data)
    }
}

fn with_few(held: Held) -> (Held, Few) {
    (held, Few::next(held.processors))
}

impl Extra<'_> {
    fn lock(&self) -> MutexGuard<'_, Beyond> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The step did this much more beyond its price.
    pub fn owes_more(&self, step: &str, more: f64) {
        self.take(step, |before| before.saturating_add(bytes(more)));
    }

    /// Sets something aside before a step starts that nobody could weigh, if that is not
    /// done yet. If there is no room for that, the run ends. Says whether it goes on.
    pub fn hold(&self, step: &str) -> bool {
        self.hold_in(&mut self.lock(), step, |refused| refused)
    }

    /// The same for a step that runs already and does more than anyone knew.
    pub fn hold_late(&self, step: &str) -> bool {
        self.hold_in(&mut self.lock(), step, used_up)
    }

    fn hold_in(
        &self,
        taken: &mut Beyond,
        step: &str,
        why: impl FnOnce(Refused) -> Refused,
    ) -> bool {
        let Some(room) = self.room.filter(|_| taken.held.is_none()) else {
            return true;
        };
        if taken.refused.is_some() {
            return false;
        }
        match self.wallet.hold(self.run, room) {
            Ok(held) => {
                taken.held = Some(with_few(held));
                true
            }
            Err(refused) => {
                self.end_for(taken, step, why(refused));
                false
            }
        }
    }

    /// What a query on all processors can do before a look at it. A quarter of `BLIND`,
    /// because looking at one process takes nearly no time.
    pub fn at_once(&self) -> f64 {
        let all = |room: Room| room.one as f64 * room.processors as f64;
        self.room.map_or(0.0, all) / 4.0
    }

    /// Pays whenever there is something to pay, until `Closes`. On a thread of its own,
    /// because the disk can be busy, and whoever looks at a step cannot wait for that.
    pub fn pay_all(&self, wake: Receiver<()>) {
        wake.into_iter().for_each(|()| self.settle());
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
            if taken.owed == 0 || taken.refused.is_some() {
                return;
            }
            taken.paying = std::mem::take(&mut taken.owed);
            (taken.paying, taken.last.clone())
        };
        let answer = self.wallet.take_on_the_way(self.run, owed);
        let mut taken = self.lock();
        taken.paying = 0;
        match answer {
            Ok(left) => {
                taken.paid = taken.paid.saturating_add(owed);
                taken.left = Some(left);
            }
            Err(refused) => {
                taken.owed = taken.owed.saturating_add(owed);
                self.end_for(&mut taken, &step, used_up(refused));
            }
        }
    }

    fn end_for(&self, taken: &mut Beyond, step: &str, refused: Refused) {
        if taken.refused.is_none() {
            let refused = (self.end)(refused);
            taken.refused = refused.map(|refused| (step.to_owned(), refused));
        }
    }

    /// `all` gets how much the step did beyond its price until now, and says how much
    /// it is in truth.
    fn take(&self, step: &str, all: impl FnOnce(u64) -> u64) {
        let mut taken = self.lock();
        let before = taken.steps.get(step).copied().unwrap_or(0);
        let more = all(before).saturating_sub(before);
        if more == 0 {
            return;
        }
        taken
            .steps
            .insert(step.to_owned(), before.saturating_add(more));
        // After that, the end of the run takes the rest.
        if taken.refused.is_some() {
            return;
        }
        step.clone_into(&mut taken.last);
        taken.owed = taken.owed.saturating_add(more);
        if !self.hold_in(&mut taken, step, used_up) {
            return;
        }
        let owed = taken.owed.saturating_add(taken.paying);
        // It was that much when we paid the last time.
        if taken.left.is_some_and(|left| owed > left) {
            return self.end_for(&mut taken, step, Refused::DataUsedUp);
        }
        let is_paying = taken.paying > 0;
        if taken.owed >= taken.held() / PIECES && !is_paying {
            drop(taken);
            self.wake();
        }
    }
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
    fn did(&self, step: &str, weight: f64) {
        let known = self.known.get(step).copied().unwrap_or(0.0);
        self.take(step, |_| bytes((weight - known).max(0.0)));
    }

    /// Without anything set aside, it is a program whose weight is known. It gets one,
    /// because it can do more this time.
    fn few(&self) -> Option<Few> {
        let room = self.room?;
        match self.lock().held {
            Some((held, _)) if held.processors >= room.processors => None,
            Some((_, few)) => Some(few),
            None => Some(Few::next(1)),
        }
    }
}
