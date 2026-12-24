//! What one step may still use. Every program and every job of a step asks here
//! whether it may go on, so that together they stay under one limit.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::computer;
use crate::disk::Scale;
use crate::few::Few;
use crate::ledger::Measurement;
use crate::limits::{Limit, Limits, Over};
use crate::measure::SoFar;
use crate::preflight;
use crate::run::{Counts, Failure, Why};
use crate::usage::{Family, LOOK_AT_DISK, LOOK_AT_MEMORY, LOOK_AT_WORK};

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
    /// How much was in a folder before, which does not count.
    before: Mutex<BTreeMap<PathBuf, u64>>,
    programs: AtomicUsize,
    /// Where the step writes, and when to look at how full that disk is.
    place: Option<(&'a Path, Mutex<Instant>)>,
    account: Option<Account<'a>>,
}

/// What the programs of a step did, for someone who pays for it.
pub(crate) struct Account<'a> {
    counts: &'a dyn Counts,
    step: String,
    is_python: bool,
    done: Mutex<Done>,
}

#[derive(Default)]
struct Done {
    /// Of those that ended.
    ended: f64,
    /// Of each that runs.
    running: BTreeMap<usize, f64>,
}

impl<'a> Account<'a> {
    pub fn new(counts: &'a dyn Counts, step: &str, is_python: bool) -> Self {
        Self {
            counts,
            step: step.to_owned(),
            is_python,
            done: Mutex::default(),
        }
    }

    fn change(&self, change: impl FnOnce(&mut Done)) {
        let all = {
            let mut done = lock(&self.done);
            change(&mut done);
            done.ended + done.running.values().sum::<f64>()
        };
        self.counts.did(&self.step, all);
    }
}

/// Of one program among those that run at the same time.
pub(crate) struct Place<'a>(Option<&'a dyn Counts>);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        if let Some(counts) = self.0 {
            counts.gives_place_back();
        }
    }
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
            before: Mutex::default(),
            programs: AtomicUsize::new(0),
            place: None,
            account: None,
        }
    }

    /// Without this, nobody hears what the programs do.
    pub fn counted_by(self, account: Option<Account<'a>>) -> Self {
        Self { account, ..self }
    }

    /// How many processors a program of the step may have. `None` are all.
    pub fn few(&self) -> Option<Few> {
        let account = self.account.as_ref()?;
        account.counts.few(&account.step)
    }

    /// Waits until one more program may start. If someone pays for them, only so many of them
    /// run at the same time in all steps together.
    pub fn place(&self) -> Result<Place<'_>, Failure> {
        let counts = self.account.as_ref().map(|account| account.counts);
        while let Some(counts) = counts
            && !counts.takes_place()
        {
            self.check()?;
            thread::sleep(LOOK_AT_WORK);
        }
        let place = Place(counts);
        // Often it is free because the run has just ended.
        self.goes_on()?;
        Ok(place)
    }

    /// Whether someone pays for what the programs of the step do.
    pub fn is_paid(&self) -> bool {
        self.account.is_some()
    }

    /// See `Counts::runs`.
    pub fn runs(&self, groups: &[u32], is_running: bool) {
        if let Some(account) = &self.account {
            account.counts.runs(groups, is_running);
        }
    }

    /// Counts a program that has ended, as it was measured then.
    pub fn has_done(&self, measured: &Measurement) {
        if let Some(account) = &self.account {
            let weight = preflight::weight(std::slice::from_ref(measured), account.is_python);
            account.change(|done| done.ended += weight);
        }
    }

    /// Without this, nobody looks at how full the disk is.
    pub fn writes_to(mut self, place: &'a Path) -> Self {
        self.place = Some((place, Mutex::new(Instant::now())));
        self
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
        if let Some(limit) = self.time_is_over() {
            self.is_over(Over::Time(limit));
        }
        if let Some(limit) = self.disk_is_full() {
            self.is_over(Over::Room(limit));
        }
        self.goes_on()
    }

    /// The same, but the time does not end it.
    fn goes_on(&self) -> Result<(), Failure> {
        if let Some(over) = self.over.get() {
            return Err(Failure::over(*over));
        }
        match self.stop.load(Ordering::Relaxed) {
            true => Err(Failure::stopped()),
            false => Ok(()),
        }
    }

    /// Only looks. Nothing in the step ends because of this.
    fn has_to_end(&self) -> bool {
        self.time_is_over().is_some() || self.goes_on().is_err()
    }

    /// The limit, if so.
    fn time_is_over(&self) -> Option<Limit<Duration>> {
        let limit = self.limits.time?;
        self.time_left(limit).is_zero().then_some(limit)
    }

    /// The limit, if so. Looks only from time to time.
    fn disk_is_full(&self) -> Option<Limit<u64>> {
        let limit = self.limits.room?;
        let (place, next) = self.place.as_ref()?;
        let mut next = lock(next);
        let now = Instant::now();
        if now < *next {
            return None;
        }
        *next = now + LOOK_AT_DISK;
        (computer::room(place)? < limit.most).then_some(limit)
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
            disk: self.limits.disk.map(disk),
            ..self.limits.of_query()
        })
    }

    /// The most bytes of memory for everything in the step together, if somebody chose it.
    pub fn memory(&self) -> Option<u64> {
        self.limits.of_query().memory.map(|limit| limit.most)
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
            Over::Room(_) => self.limits.room.map(Over::Room),
        };
        self.is_over(known.unwrap_or(over))
    }

    /// Counts a file or folder as it is now.
    pub fn wrote(&self, place: &Path) -> Result<(), Failure> {
        self.wrote_with(place, 0, &mut Scale::default(), &mut || Ok(true))
    }

    /// From now on, only what is added to this folder counts. Every program of a step says
    /// this, and what one of them added is nothing that was there before the step.
    pub fn has_already(&self, folder: &Path) -> Result<(), Failure> {
        if self.limits.disk.is_none() || lock(&self.before).contains_key(folder) {
            return Ok(());
        }
        let bytes = Scale::default().weigh(folder, &mut |_| self.check())?;
        lock(&self.before).entry(folder.to_owned()).or_insert(bytes);
        Ok(())
    }

    /// The same, with more bytes that cannot be found there. A large folder takes
    /// a while, so `go_on` is asked all the time. If it says no, nothing is
    /// counted.
    fn wrote_with(
        &self,
        place: &Path,
        more: u64,
        scale: &mut Scale,
        go_on: &mut dyn FnMut() -> Result<bool, Failure>,
    ) -> Result<(), Failure> {
        let Some(limit) = self.limits.disk else {
            return Ok(());
        };
        let is_other = |other: &Path| !other.starts_with(place);
        let others = lock(&self.disk)
            .iter()
            .filter_map(|(other, bytes)| is_other(other).then_some(bytes))
            .sum::<u64>();
        let before = lock(&self.before).get(place).copied().unwrap_or(0);
        let mut has_ended = false;
        let found = scale.weigh(place, &mut |so_far: u64| {
            if others + more + so_far.saturating_sub(before) > limit.most {
                return Err(self.is_over(Over::Disk(limit)));
            }
            has_ended = !go_on()?;
            // Nobody hears this one.
            if has_ended {
                Err(Failure::stopped())
            } else {
                Ok(())
            }
        });
        if has_ended {
            return Ok(());
        }
        let bytes = found?.saturating_sub(before) + more;
        let mut disk = lock(&self.disk);
        disk.retain(|other, _| is_other(other));
        disk.insert(place.to_owned(), bytes);
        match disk.values().sum::<u64>() > limit.most {
            true => Err(self.is_over(Over::Disk(limit))),
            false => Ok(()),
        }
    }

    /// For work that only knows how to stop. `act` gets what tells it to, also when the
    /// step goes over a limit. It writes into `folder`.
    pub fn watch<T>(
        &self,
        folder: &Path,
        act: impl FnOnce(&AtomicBool) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let (stop, has_ended) = (AtomicBool::new(false), AtomicBool::new(false));
        let result = thread::scope(|scope| {
            scope.spawn(|| {
                while !has_ended.load(Ordering::Relaxed) {
                    if self.check().and_then(|()| self.wrote(folder)).is_err() {
                        stop.store(true, Ordering::Relaxed);
                        return;
                    }
                    thread::sleep(LOOK_AT_MEMORY);
                }
            });
            // Also after a mistake of ours, or the thread would look on for ever.
            let _end = SetAtTheEnd(&has_ended);
            act(&stop)
        });
        // The reason that we have is better than that it was stopped.
        match self.over.get() {
            Some(over) => Err(Failure::over(*over)),
            None => result,
        }
    }

    /// For one program of the step, which writes into these folders.
    pub fn meter<'b>(
        &'b self,
        family: &'b Family,
        folders: Vec<&'b Path>,
        so_far: Option<&'b SoFar<'b>>,
    ) -> Meter<'b> {
        let now = Instant::now();
        Meter {
            budget: self,
            number: self.programs.fetch_add(1, Ordering::Relaxed),
            family,
            folders: folders
                .into_iter()
                .map(|folder| (folder, Scale::default()))
                .collect(),
            so_far,
            next_count: now + LOOK_AT_WORK,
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
    folders: Vec<(&'a Path, Scale)>,
    so_far: Option<&'a SoFar<'a>>,
    next_count: Instant,
    next_memory: Instant,
    next_disk: Instant,
}

/// Looking may take this part of the time. With many processes or files it
/// takes longer, and then happens less often.
const PART: u32 = 5;

impl Meter<'_> {
    /// Does nothing if the last look was just now.
    pub fn look(&mut self) -> Result<(), Failure> {
        self.look_at_memory_in_time()?;
        self.count_in_time();
        let started = Instant::now();
        if self.budget.limits.disk.is_some() && started >= self.next_disk {
            self.look_at_disk()?;
            self.next_disk = after(started, LOOK_AT_DISK);
        }
        Ok(())
    }

    /// If the wallet has nothing left, this stops the whole run.
    fn count_in_time(&mut self) {
        let started = Instant::now();
        let (Some(account), Some(so_far)) = (&self.budget.account, self.so_far) else {
            return;
        };
        if started < self.next_count {
            return;
        }
        let weight = so_far.weight(self.family.worked_lately());
        // Longer looks may take half of the time, because what the program does until the
        // next one has to be in the wallet.
        let pause = LOOK_AT_WORK.max(started.elapsed());
        account.change(|done| {
            done.running.insert(self.number, weight);
        });
        // Paying can take a while on a busy disk. That is no reason to look less often.
        self.next_count = Instant::now() + pause;
    }

    fn look_at_memory_in_time(&mut self) -> Result<(), Failure> {
        let started = Instant::now();
        if self.budget.limits.memory.is_some() && started >= self.next_memory {
            self.look_at_memory()?;
            self.next_memory = after(started, LOOK_AT_MEMORY);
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
        let budget = self.budget;
        // The program was in time, however long this takes. Only the user can end it.
        let go_on = &mut || match budget.stop.load(Ordering::Relaxed) {
            true => Err(Failure::stopped()),
            false => Ok(true),
        };
        for (place, scale) in &mut self.folders {
            budget.wrote_with(place, 0, scale, go_on)?;
        }
        Ok(())
    }

    fn look_at_disk(&mut self) -> Result<(), Failure> {
        let budget = self.budget;
        let mut folders = std::mem::take(&mut self.folders);
        let looked = (folders.iter_mut().enumerate()).try_for_each(|(at, (place, scale))| {
            // Mostly both are on the same disk, and then they are the same files.
            let nameless = if at == 0 {
                self.family.nameless(place)
            } else {
                0
            };
            budget.wrote_with(place, nameless, scale, &mut || {
                self.look_at_memory_in_time()?;
                self.count_in_time();
                // Whether the program has ended by itself in the meantime is not known
                // here, so this is no reason yet.
                Ok(!budget.has_to_end())
            })
        });
        self.folders = folders;
        looked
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
        if let Some(account) = &self.budget.account {
            // It is counted again when it was measured.
            lock(&account.done).running.remove(&self.number);
        }
    }
}

struct SetAtTheEnd<'a>(&'a AtomicBool);

impl Drop for SetAtTheEnd<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// When to look again.
pub(crate) fn after(started: Instant, pause: Duration) -> Instant {
    started + pause.max(started.elapsed() * PART)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::SetBy;

    fn folder(files: usize) -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("folder");
        for file in 0..files {
            std::fs::write(folder.path().join(file.to_string()), [1; 8192]).expect("write");
        }
        folder
    }

    /// Nobody would look at the time and at Ctrl-C while it takes long.
    #[test]
    fn a_look_at_many_files_can_be_ended() {
        let folder = folder(100);
        let stop = AtomicBool::new(false);
        let limit = |bytes| Limits::new(SetBy::User, None, None, Some(bytes));
        let look = |budget: &Budget<'_>, most: usize| {
            let mut asked = 0;
            let looked = budget.wrote_with(folder.path(), 0, &mut Scale::default(), &mut || {
                asked += 1;
                Ok(asked < most)
            });
            (looked, asked)
        };
        let budget = Budget::new(&stop, limit(1_000_000));
        assert_eq!(look(&budget, 5), (Ok(()), 5));
        let left = || budget.left().expect("a limit").disk.expect("a limit").most;
        assert_eq!(left(), 1_000_000, "what is only half known does not count");
        assert_eq!(look(&budget, usize::MAX), (Ok(()), 100));
        assert!(left() < 200_000);
        // Also ends when it knows enough.
        let budget = Budget::new(&stop, limit(50_000));
        let (looked, asked) = look(&budget, usize::MAX);
        assert!(looked.is_err() && asked < 10, "{asked}");
    }
}
