//! What one step may still use. Every program and every job of a step asks here
//! whether it may go on, so that together they stay under one limit.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::limits::{Limit, Limits, Over};
use crate::run::{Failure, Why};

pub(crate) struct Budget<'a> {
    /// Whether the user stopped the whole run.
    stop: &'a AtomicBool,
    limits: Limits,
    started: OnceLock<Instant>,
    /// The first limit that something in the step went over. Then all of it
    /// ends for this reason.
    over: OnceLock<Over>,
}

impl<'a> Budget<'a> {
    pub fn new(stop: &'a AtomicBool, limits: Limits) -> Self {
        Self {
            stop,
            limits,
            started: OnceLock::new(),
            over: OnceLock::new(),
        }
    }

    pub fn without_limits(stop: &'a AtomicBool) -> Self {
        Self::new(stop, Limits::default())
    }

    /// Starts the clock. Without this, the time does not count.
    pub fn start(&self) {
        self.started.get_or_init(Instant::now);
    }

    /// Why the step has to end now, if it has to.
    pub fn check(&self) -> Result<(), Failure> {
        if let Some(limit) = self.limits.time
            && self.time_left(limit).is_zero()
        {
            self.over.get_or_init(|| Over::Time(limit));
        }
        if let Some(over) = self.over.get() {
            return Err(Failure::over(*over));
        }
        match self.stop.load(Ordering::Relaxed) {
            true => Err(Failure::stopped()),
            false => Ok(()),
        }
    }

    /// The limits for the next job of the engine.
    pub fn left(&self) -> Result<Limits, Failure> {
        self.check()?;
        let time = |limit| Limit {
            most: self.time_left(limit),
            ..limit
        };
        Ok(Limits {
            time: self.limits.time.map(time),
            ..self.limits
        })
    }

    /// The engine knows only what was left for its job. People want to hear the
    /// limit that they know.
    pub fn explain(&self, failure: Failure) -> Failure {
        let Why::Over(over) = failure.why else {
            return failure;
        };
        let known = match over {
            Over::Time(_) => self.limits.time.map(Over::Time),
            Over::Memory(_) => self.limits.memory.map(Over::Memory),
            Over::Disk(_) => self.limits.disk.map(Over::Disk),
        };
        Failure::over(*self.over.get_or_init(|| known.unwrap_or(over)))
    }

    fn time_left(&self, limit: Limit<Duration>) -> Duration {
        let used = self.started.get().map(Instant::elapsed);
        limit.most.saturating_sub(used.unwrap_or_default())
    }
}
