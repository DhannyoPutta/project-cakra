//! Takes from the wallet what a step does beyond its price, while it does it. Only for
//! steps of which nobody knew all of that before: programs, and queries whose weight is
//! open. When the wallet has nothing left, the whole run ends.
//!
//! Known limit: between two looks, a step goes on. So it can use as much more than is
//! left as the computer does in that time. That is about 50 ms, and longer while the disk
//! is so busy that writing to the wallet takes a while.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use crate::paid::bytes;
use crate::run::Counts;
use crate::wallet::{Refused, RunId, Wallet};

pub(crate) struct Extra<'a> {
    pub wallet: &'a Wallet,
    pub run: &'a RunId,
    /// Ends the whole run. Returns the reason if nobody was faster.
    pub end: &'a (dyn Fn(Refused) -> Option<Refused> + Sync),
    /// The weight of each step that the price has in it.
    pub known: BTreeMap<String, f64>,
    pub taken: Mutex<Beyond>,
}

#[derive(Default)]
pub(crate) struct Beyond {
    /// How much more each step did than was known. Also has the last piece, for which
    /// too little was left.
    pub steps: BTreeMap<String, u64>,
    /// All that the wallet gave for that.
    pub paid: u64,
    /// The step that ended the run.
    pub refused: Option<(String, Refused)>,
}

impl Extra<'_> {
    /// The step did this much more beyond its price.
    pub fn owes_more(&self, step: &str, more: f64) {
        self.take(step, |before| before.saturating_add(bytes(more)));
    }

    /// `all` gets how much the step did beyond its price until now, and says how much
    /// it is in truth.
    fn take(&self, step: &str, all: impl FnOnce(u64) -> u64) {
        let mut taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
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
        let refused = match self.wallet.take_more(self.run, more) {
            Ok(()) => {
                taken.paid = taken.paid.saturating_add(more);
                return;
            }
            Err(Refused::NoData { .. }) => Refused::DataUsedUp,
            Err(other) => other,
        };
        let refused = (self.end)(refused);
        taken.refused = refused.map(|refused| (step.to_owned(), refused));
    }
}

impl Counts for Extra<'_> {
    fn did(&self, step: &str, weight: f64) {
        let known = self.known.get(step).copied().unwrap_or(0.0);
        self.take(step, |_| bytes((weight - known).max(0.0)));
    }
}
