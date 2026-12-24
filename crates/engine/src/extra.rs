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
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::few::{self, Few};
use crate::minder;
use crate::paid::bytes;
use crate::preflight;
use crate::run::Counts;
use crate::wallet::{Held, Refused, Room, RunId, Wallet};

/// How long a step can work before a look at it ends it: until the look, until the wallet
/// has answered, and until the step is gone. With programs on a busy computer, 90 to 200 ms
/// were measured.
const BLIND: Duration = Duration::from_millis(250);

/// The same for DuckDB, which is one process and quick to look at. On all processors.
const ONE_LOOK: Duration = Duration::from_millis(25);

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
    /// The same for what we did for a program ourselves, such as writing out its tables.
    pub beside: BTreeMap<String, u64>,
    /// What was left in the wallet when we asked it the last time.
    left: u64,
    /// A step that will soon do more than anyone knew, so that something has to be set
    /// aside. The thread in `pay_all` asks for it, and only once.
    wants: Option<String>,
    /// The groups of the programs that run now.
    groups: BTreeSet<u32>,
    /// How many programs run now, or are about to start.
    programs: usize,
    has_asked: bool,
    /// What is set aside, and the processors that this pays for.
    held: Option<(Held, Few)>,
    /// The step that ended the run.
    pub refused: Option<(String, Refused)>,
}

impl Beyond {
    /// `left` is what is there besides that.
    pub fn new(held: Option<Held>, left: u64) -> Self {
        Self {
            held: held.map(with_few),
            left,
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

    /// The query did this much more beyond its price.
    pub fn owes_more(&self, step: &str, more: f64) {
        self.take(step, |taken| add(&mut taken.steps, step, bytes(more)));
    }

    /// We did this much more for the step, before or after its program.
    pub fn owes_beside(&self, step: &str, more: f64) {
        self.take(step, |taken| add(&mut taken.beside, step, bytes(more)));
    }

    /// Sets something aside before a step starts that can do more than anyone knows, if that
    /// is not done yet. If there is no room for that, the run ends. Says whether it goes on.
    pub fn hold(&self, step: &str) -> bool {
        let Some(room) = self.room else {
            return true;
        };
        let mut taken = self.lock();
        if taken.held.is_some() || taken.refused.is_some() {
            return taken.refused.is_none();
        }
        match self.wallet.hold(self.run, room) {
            Ok((held, left)) => {
                taken.held = Some(with_few(held));
                taken.left = left;
                true
            }
            Err(refused) => {
                self.end_for(&mut taken, step, refused);
                false
            }
        }
    }

    /// The same for a query that runs already and will soon do more than anyone knew. Does
    /// not wait for the answer, and goes on without it: see `must_fit`.
    pub fn hold_soon(&self, step: &str) {
        let mut taken = self.lock();
        if self.room.is_none() || taken.held.is_some() || taken.has_asked {
            return;
        }
        taken.has_asked = true;
        taken.wants = Some(step.to_owned());
        drop(taken);
        self.wake();
    }

    fn hold_now(&self) {
        let step = self.lock().wants.take();
        let (Some(room), Some(step)) = (self.room, step) else {
            return;
        };
        let answer = self.wallet.hold(self.run, room);
        let mut taken = self.lock();
        match answer {
            Ok((held, left)) => {
                match &mut taken.held {
                    // Someone else was faster. All of it comes back at the end.
                    Some((before, _)) => before.data = before.data.saturating_add(held.data),
                    none => *none = Some(with_few(held)),
                }
                taken.left = left;
            }
            // Then it has to stay within that.
            Err(Refused::NoRoom { left, .. }) => taken.left = left,
            Err(refused) => self.end_for(&mut taken, &step, refused),
        }
    }

    /// Ends the run if less than this is left, with what is set aside. For what a query did
    /// beyond its price that is not owed yet.
    pub fn must_fit(&self, step: &str, more: f64) {
        let mut taken = self.lock();
        let all = taken.owed.saturating_add(taken.paying);
        let most = taken.left.saturating_add(taken.held());
        if all.saturating_add(bytes(more)) > most {
            self.end_for(&mut taken, step, Refused::DataUsedUp);
        }
    }

    /// What a query on all processors can do in this time.
    fn all_in(&self, time: Duration) -> f64 {
        let part = time.as_secs_f64() / BLIND.as_secs_f64();
        let all = |room: Room| room.one as f64 * room.processors as f64;
        self.room.map_or(0.0, all) * part
    }

    /// What it can do until a look at it ends it.
    pub fn in_one_look(&self) -> f64 {
        self.all_in(ONE_LOOK)
    }

    /// What it can do until something is set aside.
    pub fn until_held(&self) -> f64 {
        self.all_in(4 * ONE_LOOK)
    }

    /// Pays whenever there is something to pay, until `Closes`. On a thread of its own,
    /// because the disk can be busy, and whoever looks at a step cannot wait for that.
    pub fn pay_all(&self, wake: Receiver<()>) {
        for () in wake {
            self.hold_now();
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
                taken.left = left;
            }
            Err(refused) => {
                taken.owed = taken.owed.saturating_add(owed);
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
    fn take(&self, step: &str, note: impl FnOnce(&mut Beyond) -> u64) {
        let mut taken = self.lock();
        let more = note(&mut taken);
        // After a refusal, the end of the run takes the rest.
        if more == 0 || taken.refused.is_some() {
            return;
        }
        step.clone_into(&mut taken.last);
        taken.owed = taken.owed.saturating_add(more);
        if taken.owed.saturating_add(taken.paying) > taken.left {
            return self.end_for(&mut taken, step, Refused::DataUsedUp);
        }
        let is_paying = taken.paying > 0;
        if taken.owed >= taken.held() / PIECES && !is_paying {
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
    fn did(&self, step: &str, weight: f64) {
        let known = self.known.get(step).copied().unwrap_or(0.0);
        let all = bytes((weight - known).max(0.0));
        self.take(step, |taken| {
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
        let room = self.room?;
        self.hold(step);
        match self.lock().held {
            Some((held, _)) if held.processors >= room.processors => None,
            Some((_, few)) => Some(few),
            None => Some(Few::next(1)),
        }
    }
}
