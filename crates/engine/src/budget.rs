//! What one step may still use. Every program and every job of a step asks here
//! whether it may go on, so that together they stay under one limit.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::disk::Scale;
use crate::limits::{Limit, Limits, Over};
use crate::run::{Failure, Why};
use crate::usage::{Family, LOOK_AT_DISK, LOOK_AT_MEMORY};

pub(crate) struct Budget<'a> {
    /// Whether the user stopped the whole run.
    stop: &'a AtomicBool,
    limits: Limits,
    started: OnceLock<Instant>,
    /// The first limit that something in the step went over. Then all of it
    /// ends for this reason.
    over: OnceLock<Over>,
    /// The bytes that each running program needs, and whether that is exact.
    memory: Mutex<BTreeMap<usize, (u64, bool)>>,
    /// The bytes of each file or folder that was written. What is saved in the
    /// meantime or deleted still counts.
    disk: Mutex<BTreeMap<PathBuf, u64>>,
    programs: AtomicUsize,
}

impl<'a> Budget<'a> {
    pub fn new(stop: &'a AtomicBool, limits: Limits) -> Self {
        Self {
            stop,
            limits,
            started: OnceLock::new(),
            over: OnceLock::new(),
            memory: Mutex::default(),
            disk: Mutex::default(),
            programs: AtomicUsize::new(0),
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
            self.is_over(Over::Time(limit));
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
        let written: u64 = lock(&self.disk).values().sum();
        let disk = |limit: Limit<u64>| Limit {
            most: limit.most.saturating_sub(written),
            ..limit
        };
        Ok(Limits {
            time: self.limits.time.map(time),
            memory: self.limits.memory,
            disk: self.limits.disk.map(disk),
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
        self.is_over(known.unwrap_or(over))
    }

    /// Counts a file or folder as it is now.
    pub fn wrote(&self, place: &Path) -> Result<(), Failure> {
        self.wrote_with(place, &mut Scale::default(), || 0)
    }

    /// The same, with more bytes that cannot be found there.
    fn wrote_with(
        &self,
        place: &Path,
        scale: &mut Scale,
        more: impl FnOnce() -> u64,
    ) -> Result<(), Failure> {
        let Some(limit) = self.limits.disk else {
            return Ok(());
        };
        let bytes = scale.weigh(place)? + more();
        let mut disk = lock(&self.disk);
        disk.retain(|other, _| !other.starts_with(place));
        disk.insert(place.to_owned(), bytes);
        match disk.values().sum::<u64>() > limit.most {
            true => Err(self.is_over(Over::Disk(limit))),
            false => Ok(()),
        }
    }

    /// For one program of the step.
    pub fn meter<'b>(&'b self, family: &'b Family, folder: Option<&'b Path>) -> Meter<'b> {
        let now = Instant::now();
        Meter {
            budget: self,
            number: self.programs.fetch_add(1, Ordering::Relaxed),
            family,
            folder,
            scale: Scale::default(),
            next_memory: now,
            next_disk: now + LOOK_AT_DISK,
        }
    }

    fn is_over(&self, over: Over) -> Failure {
        Failure::over(*self.over.get_or_init(|| over))
    }

    fn time_left(&self, limit: Limit<Duration>) -> Duration {
        let used = self.started.get().map(Instant::elapsed);
        limit.most.saturating_sub(used.unwrap_or_default())
    }
}

/// Looks from time to time at what one program and everything it started use.
/// When this is dropped, their memory no longer counts.
pub(crate) struct Meter<'a> {
    budget: &'a Budget<'a>,
    number: usize,
    family: &'a Family,
    folder: Option<&'a Path>,
    scale: Scale,
    next_memory: Instant,
    next_disk: Instant,
}

/// Looking may take this part of the time. With many processes or files it
/// takes longer, and then happens less often.
const PART: u32 = 5;

impl Meter<'_> {
    /// Does nothing if the last look was just now.
    pub fn look(&mut self) -> Result<(), Failure> {
        let started = Instant::now();
        if self.budget.limits.memory.is_some() && started >= self.next_memory {
            self.look_at_memory()?;
            self.next_memory = after(started, LOOK_AT_MEMORY);
        }
        let started = Instant::now();
        if self.budget.limits.disk.is_some() && started >= self.next_disk {
            self.look_at_disk()?;
            self.next_disk = after(started, LOOK_AT_DISK);
        }
        Ok(())
    }

    /// After the program has ended, and before what it left behind is ended too.
    pub fn last_look_at_memory(&self) -> Result<(), Failure> {
        // On Windows the most that it ever had is still known.
        self.look_at_memory()
    }

    /// When nothing of it runs any more, so no file without a name is left.
    pub fn last_look_at_disk(&mut self) -> Result<(), Failure> {
        let Some(place) = self.folder else {
            return Ok(());
        };
        self.budget.wrote_with(place, &mut self.scale, || 0)
    }

    fn look_at_disk(&mut self) -> Result<(), Failure> {
        let Some(place) = self.folder else {
            return Ok(());
        };
        let nameless = || self.family.nameless(place);
        self.budget.wrote_with(place, &mut self.scale, nameless)
    }

    fn look_at_memory(&self) -> Result<(), Failure> {
        let Some(limit) = self.budget.limits.memory else {
            return Ok(());
        };
        let count = |bytes, is_exact| {
            let mut memory = lock(&self.budget.memory);
            memory.insert(self.number, (bytes, is_exact));
            let is_over = memory.values().map(|(bytes, _)| bytes).sum::<u64>() > limit.most;
            // The others look again soon, and then they are exact too.
            (is_over, memory.values().all(|(_, is_exact)| *is_exact))
        };
        let (is_over, _) = count(self.family.memory(), Family::IS_EXACT);
        if is_over && count(self.family.memory_exactly(), true) == (true, true) {
            return Err(self.budget.is_over(Over::Memory(limit)));
        }
        Ok(())
    }
}

impl Drop for Meter<'_> {
    fn drop(&mut self) {
        lock(&self.budget.memory).remove(&self.number);
    }
}

fn after(started: Instant, pause: Duration) -> Instant {
    started + pause.max(started.elapsed() * PART)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
