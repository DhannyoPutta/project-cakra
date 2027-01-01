//! How much memory a program uses right now, and what it used by the time it
//! ended. Only looks. For limits, what cannot be seen counts as nothing: it may
//! just have ended. In a `Usage` it is missing.
//!
//! Every system has its own way to say what a program and all that it started
//! use, so each has a `Family` here.

use std::process::Child;
use std::time::{Duration, Instant};

use crate::turn::Clock;

use family::memory_of;
pub(crate) use family::{Family, worked_by};

/// What the system needs to close a DuckDB that has done nothing, and to clear 1 GB of its
/// memory. 3 to 10 ms and 0.15 s were measured.
const CLOSING: Duration = Duration::from_millis(8);
const CLEARING: f64 = 0.15;

/// How long it will take the processors to close this DuckDB of ours, about.
pub(crate) fn closing(child: &Child) -> Duration {
    let memory = memory_of(child).unwrap_or(0) as f64 / 1e9;
    CLOSING + Duration::from_secs_f64(memory * CLEARING)
}

/// What one process of ours worked until it was gone, with clearing its memory. Waits for that,
/// but not on macOS. Has to be asked before somebody asks how it ended.
pub(crate) fn worked_in_all(child: &mut Child) -> Option<Duration> {
    #[cfg(target_os = "linux")]
    {
        use nix::sys::wait::{Id, WaitPidFlag, waitid};
        let id = Id::Pid(nix::unistd::Pid::from_raw(child.id().cast_signed()));
        waitid(id, WaitPidFlag::WEXITED | WaitPidFlag::WNOWAIT).ok()?;
    }
    // Windows still knows it after that.
    #[cfg(windows)]
    child.wait().ok()?;
    worked_by(child)
}

/// Whether one process of ours has ended. Leaves it as it is, so what it worked can still be
/// asked.
pub(crate) fn has_ended(child: &mut Child) -> bool {
    #[cfg(target_os = "linux")]
    {
        use nix::sys::wait::{Id, WaitPidFlag, WaitStatus, waitid};
        let id = Id::Pid(nix::unistd::Pid::from_raw(child.id().cast_signed()));
        let how = WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT;
        // An error means that somebody has asked how it ended.
        waitid(id, how) != Ok(WaitStatus::StillAlive)
    }
    #[cfg(target_os = "macos")]
    {
        family::has_ended(child.id()).unwrap_or(true)
    }
    // Windows still knows what it worked after that.
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        !matches!(child.try_wait(), Ok(None))
    }
}

/// How often to look. Between two looks, a step can go further than its limit.
pub(crate) const LOOK_AT_DISK: Duration = Duration::from_millis(250);
pub(crate) const LOOK_AT_MEMORY: Duration = Duration::from_millis(50);
/// For someone who pays for it from a wallet. A look at a program can take longer than that.
pub(crate) const LOOK_AT_WORK: Duration = Duration::from_millis(10);

#[cfg(not(target_os = "linux"))]
impl Family {
    /// Here, looking takes no time.
    pub fn worked_lately(&self) -> Option<Duration> {
        self.worked(None)
    }

    /// Here, `worked` misses nothing that anybody could know.
    #[expect(clippy::unused_self, reason = "Linux needs it")]
    pub fn worked_at_least(&self) -> Option<Duration> {
        None
    }

    /// What is in the group or the job is ended anyway, and nothing else is known here.
    #[expect(clippy::unused_self, reason = "Linux needs it")]
    pub fn end_rest(&self) {}
}

/// Whether this system tells how much memory a program has. See the last `Family`.
pub(crate) const SEES_MEMORY: bool = cfg!(any(target_os = "linux", target_os = "macos", windows));

/// What a program and everything it started used. `None` where nobody could tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Usage {
    pub took: Duration,
    /// Added up over all processes, also those that ended before.
    pub processor: Option<Duration>,
    /// The most that was seen at one time.
    pub memory: Option<u64>,
    /// How long it was ready to work, but others had the processors. Added up like
    /// `processor`. Only Linux tells it.
    pub queued: Option<Duration>,
    /// How long all processors worked in the meantime, for any program, on average.
    pub busy: Option<Duration>,
}

/// When to look for the first time. A shorter program is over before looking
/// could tell much.
const FIRST_LOOK: Duration = Duration::from_millis(100);

/// Looking may take this part of the time, on a thread that only waits. Nobody
/// asked for it, so it costs less than the looks for a limit.
const PART: u32 = 20;

/// Follows one program until it ends, to fill in a `Usage`.
pub(crate) struct Gauge<'a> {
    family: &'a Family,
    program: u32,
    started: Instant,
    next: Option<Instant>,
    has_looked: bool,
    memory: Option<u64>,
    clock: Clock,
    /// What the program itself worked, once it has ended.
    own: Option<Option<Duration>>,
}

impl<'a> Gauge<'a> {
    /// Only what `is_wanted` is looked for on the way.
    pub fn new(family: &'a Family, program: u32, is_wanted: bool) -> Self {
        let started = Instant::now();
        Self {
            family,
            program,
            started,
            next: is_wanted.then(|| started + FIRST_LOOK),
            has_looked: false,
            memory: None,
            clock: Clock::start(),
            own: None,
        }
    }

    /// Whether to ask the program now how it ended. The system forgets what it
    /// used as soon as somebody does, so this has to come first.
    pub fn may_ask(&mut self) -> bool {
        if self.own.is_none() {
            self.own = self.family.ended(self.program);
        }
        self.own.is_some() || !Family::FORGETS
    }

    /// Does nothing if the last look was not long ago.
    pub fn look(&mut self) {
        let start = Instant::now();
        if self.next.is_none_or(|next| start < next) {
            return;
        }
        self.has_looked = true;
        self.memory = self.family.most_memory(self.memory);
        self.next = Some(start + LOOK_AT_MEMORY.max(start.elapsed() * PART));
    }

    /// After the program has ended by itself, and before what it left behind is
    /// ended too.
    pub fn at_the_end(&self) -> Usage {
        let took = self.started.elapsed();
        let known = match self.own {
            // It had no time to leave much behind, and finding that takes a while.
            Some(own) if !self.has_looked => own,
            Some(own) => own.map(|own| {
                let others = self.family.worked(Some(self.program));
                own + others.unwrap_or_default()
            }),
            None => self.family.worked(None),
        };
        Usage {
            took,
            processor: known.max(self.family.worked_at_least()),
            memory: match Family::FORGETS {
                true => self.memory,
                false => self.family.most_memory(self.memory),
            },
            // A quick program is over before anybody could care.
            queued: self.has_looked.then(|| self.family.queued()).flatten(),
            busy: self.clock.busy(),
        }
    }

    /// While it still runs, before we end it.
    pub fn so_far(&self) -> Usage {
        Usage {
            took: self.started.elapsed(),
            processor: self.family.worked(None),
            memory: self.family.most_memory(self.memory),
            queued: self.family.queued(),
            busy: self.clock.busy(),
        }
    }
}

#[cfg(target_os = "linux")]
mod family {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::fs;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;
    use std::process::Child;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use nix::libc;

    use nix::sys::signal::{Signal, kill};
    use nix::time::clock_getcpuclockid;
    use nix::unistd::{Pid, SysconfVar, sysconf};
    use process_wrap::std::ChildWrapper;

    use super::LOOK_AT_WORK;
    use crate::counter::Counter;
    use crate::disk::taken;
    use crate::minder::{self, Group};

    /// A program and everything it started. That is what is in its groups, and
    /// what those processes started, even if it left the group.
    pub struct Family {
        groups: Vec<u32>,
        /// What those worked whose parent is gone, by number and start. Nobody
        /// else remembers it when they end.
        orphans: RefCell<BTreeMap<(u32, u64), u64>>,
        /// How long each worked itself, as far as we saw it, by number and start. A program
        /// can make the system forget that for what it started.
        seen: RefCell<BTreeMap<(u32, u64), u64>>,
        /// Misses nothing, where there is one.
        counter: Option<Counter>,
        /// How long each thread waited for its turn so far, in nanoseconds, by the number
        /// and start of its process and its own number. Nobody remembers that either.
        turns: RefCell<BTreeMap<(u32, u64, u32), u64>>,
    }

    #[derive(Clone, Copy)]
    struct Process {
        id: u32,
        parent: u32,
        group: u32,
        /// With all of its children that have ended.
        worked: u64,
        /// Without them.
        own: u64,
        started: u64,
    }

    /// Linux tells every program that this many are a second.
    const TICKS: u64 = 100;

    impl Family {
        /// Whether `memory` is as good as `memory_exactly`.
        pub const IS_EXACT: bool = false;

        /// Whether what a program used is gone once it was asked how it ended.
        pub const FORGETS: bool = true;

        pub fn new(group: &Group, _: &dyn ChildWrapper, counter: Option<Counter>) -> Self {
            Self {
                groups: group.numbers(),
                orphans: RefCell::default(),
                seen: RefCell::default(),
                counter,
                turns: RefCell::default(),
            }
        }

        /// What a program worked that has ended, with its children that it waited
        /// for. The other `None` is for one that still runs.
        #[expect(unsafe_code, reason = "Rust has no way to ask without forgetting")]
        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn ended(&self, program: u32) -> Option<Option<Duration>> {
            // SAFETY: both are only numbers, for which 0 is fine.
            let (mut info, mut used): (libc::siginfo_t, libc::rusage) =
                unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
            // SAFETY: Linux fills in both, and they live longer than the call.
            // `WNOWAIT` leaves the program as it is, so Rust can still ask.
            let result = unsafe {
                libc::syscall(
                    libc::SYS_waitid,
                    libc::P_PID,
                    program,
                    &raw mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                    &raw mut used,
                )
            };
            if result != 0 {
                return Some(None);
            }
            // SAFETY: for a program that has ended, Linux fills in this part.
            // Otherwise it is still 0.
            let found = unsafe { info.si_pid() };
            let time = |time: libc::timeval| {
                let seconds = u64::try_from(time.tv_sec).ok()?;
                let micros = u64::try_from(time.tv_usec).ok()?;
                Some(Duration::from_secs(seconds) + Duration::from_micros(micros))
            };
            (found != 0).then(|| Some(time(used.ru_utime)? + time(used.ru_stime)?))
        }

        /// What all of it worked so far, except this one. In steps of 10 ms for
        /// each process.
        pub fn worked(&self, except: Option<u32>) -> Option<Duration> {
            let members = self.members();
            let known = self.worked_of(&members, except);
            match except {
                Some(_) => known,
                None => known.max(self.worked_at_least()),
            }
        }

        /// What all of it worked, also what the system keeps for nobody else. Something can
        /// be missing here too, so the larger number counts.
        pub fn worked_at_least(&self) -> Option<Duration> {
            self.seen()
                .max(self.counter.as_ref().and_then(Counter::worked))
        }

        /// The sum of what each process worked itself, as far as we saw it.
        fn seen(&self) -> Option<Duration> {
            let seen = self.seen.borrow();
            let ticks: u64 = seen.values().sum();
            (!seen.is_empty()).then(|| Duration::from_millis(ticks * 1000 / TICKS))
        }

        fn worked_of(&self, members: &[Process], except: Option<u32>) -> Option<Duration> {
            if members.is_empty() {
                return None;
            }
            let own = members.iter();
            let own = own.map(|process| ((process.id, process.started), process.own));
            self.seen.borrow_mut().extend(own);
            let is_there = |id: u32, started: u64| {
                let mut members = members.iter();
                members.any(|process| (process.id, process.started) == (id, started))
            };
            let orphans = self.orphans.borrow();
            let gone = orphans
                .iter()
                .filter(|((id, started), _)| Some(*id) != except && !is_there(*id, *started));
            let rest = members.iter().filter(|process| Some(process.id) != except);
            let ticks = rest.map(|process| process.worked).sum::<u64>()
                + gone.map(|(_, worked)| worked).sum::<u64>();
            Some(Duration::from_millis(ticks * 1000 / TICKS))
        }

        /// The same for all of it, as it was a moment ago.
        pub fn worked_lately(&self) -> Option<Duration> {
            let known = self.worked_of(&self.members_of(&Everything::lately()), None);
            known.max(self.worked_at_least())
        }

        /// How long all of it waited for a turn on a processor. What came and went
        /// between two looks is missing.
        pub fn queued(&self) -> Option<Duration> {
            self.note_turns(&self.members());
            let turns = self.turns.borrow();
            let all = turns
                .values()
                .fold(0, |all: u64, one| all.saturating_add(*one));
            (!turns.is_empty()).then(|| Duration::from_nanos(all))
        }

        fn note_turns(&self, members: &[Process]) {
            let mut turns = self.turns.borrow_mut();
            for process in members {
                let threads = fs::read_dir(format!("/proc/{}/task", process.id));
                for thread in threads.into_iter().flatten().flatten() {
                    let number = || thread.file_name().to_str()?.parse().ok();
                    if let (Some(number), Some(waited)) = (number(), turn(&thread.path())) {
                        turns.insert((process.id, process.started, number), waited);
                    }
                }
            }
        }

        /// The larger one of `before` and now. Also remembers who has no parent, and how
        /// long each waited for its turn.
        pub fn most_memory(&self, before: Option<u64>) -> Option<u64> {
            // Many programs that run at the same time ask for this again and again.
            let members = self.members_of(&Everything::lately());
            self.note_turns(&members);
            let ids: BTreeSet<u32> = members.iter().map(|process| process.id).collect();
            for process in &members {
                let is_ours = self.groups.contains(&process.id);
                if !is_ours && !ids.contains(&process.parent) {
                    let place = (process.id, process.started);
                    self.orphans.borrow_mut().insert(place, process.worked);
                }
            }
            let used: Vec<u64> = ids.iter().copied().filter_map(quickly).collect();
            let quick = 1024 * used.iter().sum::<u64>();
            // One is the holder of the group, and shares nothing.
            let now = match used.len() > 2 && Some(quick) > before {
                true => exactly(&ids),
                false => quick,
            };
            before.max((!used.is_empty()).then_some(now))
        }

        /// Counts memory that processes share for each of them, so it can be too
        /// high.
        pub fn memory(&self) -> u64 {
            1024 * self.ids().into_iter().filter_map(quickly).sum::<u64>()
        }

        /// Divides what processes share between them. Takes much longer.
        pub fn memory_exactly(&self) -> u64 {
            exactly(&self.ids())
        }

        /// The bytes of open files without a name on the same disk as this folder.
        /// Nobody finds them by looking into folders, and they take space until
        /// they are closed. Programs that hide from others are not seen.
        pub fn nameless(&self, beside: &Path) -> u64 {
            let Ok(disk) = fs::metadata(beside).map(|folder| folder.dev()) else {
                return 0;
            };
            // Several programs can have the same file open.
            let mut files = BTreeMap::new();
            for id in self.ids() {
                let open = fs::read_dir(format!("/proc/{id}/fd")).into_iter();
                for file in open.flatten().flatten() {
                    // This is the file itself, not the link in this folder.
                    let Ok(file) = fs::metadata(file.path()) else {
                        continue;
                    };
                    if file.is_file() && file.nlink() == 0 && file.dev() == disk {
                        files.insert(file.ino(), taken(&file));
                    }
                }
            }
            files.values().sum()
        }

        /// Nothing of it goes on after this, until it is ended.
        pub fn freeze(&self) {
            // Without looking for them first, so most stop at once.
            self.groups.iter().copied().for_each(minder::freeze);
            for process in self.members_of(&Everything::lately()) {
                let _ = kill(Pid::from_raw(process.id.cast_signed()), Signal::SIGSTOP);
            }
        }

        /// Ends all of it at once. Ending the groups would miss who left them.
        pub fn end(&self) {
            for id in self.ids() {
                let _ = kill(Pid::from_raw(id.cast_signed()), Signal::SIGKILL);
            }
        }

        /// Ends what we saw and what still runs after the program, also if it left the group.
        pub fn end_rest(&self) {
            for (id, started) in self.seen.borrow().keys() {
                if process(*id).is_some_and(|process| process.started == *started) {
                    let _ = kill(Pid::from_raw(id.cast_signed()), Signal::SIGKILL);
                }
            }
        }

        fn ids(&self) -> BTreeSet<u32> {
            let members = self.members().into_iter();
            members.map(|process| process.id).collect()
        }

        fn members(&self) -> Vec<Process> {
            self.members_of(&Everything::now())
        }

        fn members_of(&self, all: &Everything) -> Vec<Process> {
            let groups = self.groups.iter();
            let mut found: Vec<Process> = groups.flat_map(|group| all.in_group(*group)).collect();
            let mut ids: BTreeSet<u32> = found.iter().map(|process| process.id).collect();
            let mut next = 0;
            while let Some(parent) = found.get(next).map(|process| process.id) {
                found.extend(all.started_by(parent).filter(|child| ids.insert(child.id)));
                next += 1;
            }
            found
        }
    }

    /// All processes of this computer.
    struct Everything {
        /// When this was true.
        at: Instant,
        by_group: HashMap<u32, Vec<Process>>,
        by_parent: HashMap<u32, Vec<Process>>,
    }

    impl Everything {
        fn now() -> Self {
            let entries = fs::read_dir("/proc").into_iter().flatten().flatten();
            let number = entries.filter_map(|entry| entry.file_name().to_str()?.parse().ok());
            let (mut by_group, mut by_parent) = (HashMap::new(), HashMap::new());
            for one in number.filter_map(process) {
                let group: &mut Vec<Process> = by_group.entry(one.group).or_default();
                group.push(one);
                let parent: &mut Vec<Process> = by_parent.entry(one.parent).or_default();
                parent.push(one);
            }
            Self {
                at: Instant::now(),
                by_group,
                by_parent,
            }
        }

        /// As it was a moment ago. Many programs can run at the same time, and each has
        /// somebody who looks at it. All of them share one list, because reading it takes
        /// long, and longer still on a busy computer.
        fn lately() -> Arc<Self> {
            static LAST: Mutex<Option<Arc<Everything>>> = Mutex::new(None);
            let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
            match &*last {
                Some(all) if all.at.elapsed() < LOOK_AT_WORK => all.clone(),
                _ => last.insert(Arc::new(Self::now())).clone(),
            }
        }

        fn in_group(&self, group: u32) -> impl Iterator<Item = Process> {
            self.by_group.get(&group).into_iter().flatten().copied()
        }

        fn started_by(&self, parent: u32) -> impl Iterator<Item = Process> {
            self.by_parent.get(&parent).into_iter().flatten().copied()
        }
    }

    /// The second number: the first is the time that it worked. Not every Linux has this.
    fn turn(thread: &Path) -> Option<u64> {
        let text = fs::read_to_string(thread.join("schedstat")).ok()?;
        text.split_whitespace().nth(1)?.parse().ok()
    }

    /// What one process of ours worked so far. Also answers for one that has ended, until
    /// somebody asks how.
    pub fn worked_by(child: &Child) -> Option<Duration> {
        let id = Pid::from_raw(child.id().cast_signed());
        let exactly = clock_getcpuclockid(id).and_then(|clock| clock.now());
        exactly.map(Duration::from).ok().or_else(|| {
            // In steps of 10 ms.
            let ticks = process(child.id())?.worked;
            Some(Duration::from_millis(ticks * 1000 / TICKS))
        })
    }

    /// The memory of one process of ours, quickly, and without files that it only reads.
    pub fn memory_of(child: &Child) -> Option<u64> {
        let page = sysconf(SysconfVar::PAGE_SIZE).ok()??;
        let text = fs::read_to_string(format!("/proc/{}/statm", child.id())).ok()?;
        let mut pages = text
            .split_whitespace()
            .skip(1)
            .map(|word| word.parse().ok());
        let (all, of_files): (u64, u64) = (pages.next()??, pages.next()??);
        let own = all.saturating_sub(of_files);
        own.checked_mul(u64::try_from(page).ok()?)
    }

    fn process(id: u32) -> Option<Process> {
        let text = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        // The name of a program can contain anything, also brackets.
        let (_, rest) = text.rsplit_once(')')?;
        let words: Vec<&str> = rest.split_whitespace().collect();
        let number = |place: usize| words.get(place)?.parse::<u64>().ok();
        let id_at = |place| u32::try_from(number(place)?).ok();
        Some(Process {
            id,
            parent: id_at(1)?,
            group: id_at(2)?,
            // Its own time and that of its children, each with the part that the
            // system worked for them.
            worked: number(11)? + number(12)? + number(13)? + number(14)?,
            own: number(11)? + number(12)?,
            started: number(19)?,
        })
    }

    fn exactly(ids: &BTreeSet<u32>) -> u64 {
        let used = |id: &u32| {
            let names = ["Pss_Anon:", "Pss_Shmem:", "SwapPss:"];
            kilobytes(&format!("/proc/{id}/smaps_rollup"), names).or_else(|| quickly(*id))
        };
        1024 * ids.iter().filter_map(used).sum::<u64>()
    }

    /// Without files that a program only reads through its memory. The system
    /// takes that back when it needs it.
    fn quickly(id: u32) -> Option<u64> {
        let names = ["RssAnon:", "RssShmem:", "VmSwap:"];
        kilobytes(&format!("/proc/{id}/status"), names)
    }

    /// The sum of these lines, or nothing if one is missing.
    fn kilobytes(file: &str, names: [&str; 3]) -> Option<u64> {
        let text = fs::read_to_string(file).ok()?;
        let line = |line: &str| {
            let (name, rest) = line.split_once(char::is_whitespace)?;
            let number = rest.split_whitespace().next()?;
            names.contains(&name).then(|| number.parse::<u64>().ok())?
        };
        let found: Vec<u64> = text.lines().filter_map(line).collect();
        (found.len() == names.len()).then(|| found.iter().sum())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Zero would mean that it did nothing.
        #[test]
        fn what_nobody_can_tell_is_missing_and_not_zero() {
            let nobody = Family {
                groups: Vec::new(),
                orphans: RefCell::default(),
                seen: RefCell::default(),
                counter: None,
                turns: RefCell::default(),
            };
            assert_eq!(nobody.worked(None), None);
            assert_eq!(nobody.most_memory(None), None);
            // Not started by us.
            assert_eq!(nobody.ended(1), Some(None));
        }
    }
}

/// Nobody could try this one yet. A program that leaves its group is not seen.
#[cfg(target_os = "macos")]
mod family {
    use std::path::Path;
    use std::process::Child;
    use std::time::Duration;

    use nix::libc;
    use process_wrap::std::ChildWrapper;

    use crate::counter::Counter;
    use crate::minder::Group;

    /// More processes than this in one group are not counted.
    const MOST: usize = 4096;

    /// A program and everything in its groups.
    pub struct Family {
        groups: Vec<u32>,
    }

    impl Family {
        pub const IS_EXACT: bool = true;
        pub const FORGETS: bool = true;

        pub fn new(group: &Group, _: &dyn ChildWrapper, _: Option<Counter>) -> Self {
            Self {
                groups: group.numbers(),
            }
        }

        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn ended(&self, program: u32) -> Option<Option<Duration>> {
            match has_ended(program) {
                Some(true) => Some(worked(program.cast_signed())),
                Some(false) => None,
                None => Some(None),
            }
        }

        /// What all of it worked so far, except this one. What the system does not
        /// tell makes the whole unknown only if it tells nothing at all.
        pub fn worked(&self, except: Option<u32>) -> Option<Duration> {
            let except = except.map(u32::cast_signed);
            let members = self.members().into_iter();
            let times = members.filter(|id| Some(*id) != except).filter_map(worked);
            times.reduce(|one, other| one + other)
        }

        pub fn most_memory(&self, before: Option<u64>) -> Option<u64> {
            let members = self.members().into_iter();
            let now = members
                .filter_map(footprint)
                .reduce(|one, other| one + other);
            before.max(now)
        }

        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn queued(&self) -> Option<Duration> {
            None
        }

        /// The program can have a group of its own, or be in the first one.
        fn members(&self) -> Vec<libc::pid_t> {
            let all = self.groups.iter().flat_map(|group| members(*group));
            all.collect()
        }

        pub fn memory(&self) -> u64 {
            self.members().into_iter().filter_map(footprint).sum()
        }

        /// The system counts shared memory only once by itself.
        pub fn memory_exactly(&self) -> u64 {
            self.memory()
        }

        /// macOS has these files too, but tells it only in a way that is not used
        /// here.
        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn nameless(&self, _: &Path) -> u64 {
            0
        }

        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn end(&self) {}

        /// Looking takes no time here, so it can go on for that long.
        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn freeze(&self) {}
    }

    #[expect(unsafe_code, reason = "Rust has no way to ask macOS for this")]
    fn members(group: u32) -> Vec<libc::pid_t> {
        let mut found: Vec<libc::pid_t> = vec![0; MOST];
        let size = MOST * size_of::<libc::pid_t>();
        // SAFETY: `found` has room for `size` bytes, and macOS writes no more.
        let count = unsafe {
            libc::proc_listpgrppids(
                group.cast_signed(),
                found.as_mut_ptr().cast(),
                size as libc::c_int,
            )
        };
        found.truncate(usize::try_from(count).unwrap_or(0));
        found.retain(|id| *id > 0);
        found
    }

    /// What the system's own Activity Monitor calls memory.
    fn footprint(id: libc::pid_t) -> Option<u64> {
        Some(ask(id)?.ri_phys_footprint)
    }

    /// What one process worked, with its children that it waited for.
    fn worked(id: libc::pid_t) -> Option<Duration> {
        let found = ask(id)?;
        let parts = [
            found.ri_user_time,
            found.ri_system_time,
            found.ri_child_user_time,
            found.ri_child_system_time,
        ];
        let (times, by) = unit()?;
        let nanos = parts.into_iter().map(u128::from).sum::<u128>() * times / by;
        Some(Duration::from_nanos(u64::try_from(nanos).ok()?))
    }

    /// The times are in a unit that differs between processors. These two numbers make
    /// nanoseconds of it: times the first, by the second.
    #[expect(unsafe_code, reason = "Rust has no way to ask macOS for this")]
    #[expect(deprecated, reason = "the new place would be another dependency")]
    fn unit() -> Option<(u128, u128)> {
        let mut unit = libc::mach_timebase_info { numer: 0, denom: 0 };
        // SAFETY: macOS fills in `unit`, which lives longer than the call.
        let result = unsafe { libc::mach_timebase_info(&raw mut unit) };
        (result == 0 && unit.denom != 0).then(|| (unit.numer.into(), unit.denom.into()))
    }

    /// `None` if somebody has already asked how it ended.
    #[expect(unsafe_code, reason = "Rust has no way to ask without forgetting")]
    pub fn has_ended(program: u32) -> Option<bool> {
        // SAFETY: it is only numbers, for which 0 is fine.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let how = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        // SAFETY: macOS fills in `info`, which lives longer than the call.
        // `WNOWAIT` leaves the program as it is, so Rust can still ask.
        let result = unsafe { libc::waitid(libc::P_PID, program, &raw mut info, how) };
        (result == 0).then_some(info.si_pid != 0)
    }

    /// What one process of ours worked so far.
    pub fn worked_by(child: &Child) -> Option<Duration> {
        worked(child.id().cast_signed())
    }

    pub fn memory_of(child: &Child) -> Option<u64> {
        footprint(child.id().cast_signed())
    }

    /// Also answers for one that has ended, until somebody asks how it ended.
    #[expect(unsafe_code, reason = "Rust has no way to ask macOS for this")]
    fn ask(id: libc::pid_t) -> Option<libc::rusage_info_v1> {
        // SAFETY: it is only numbers, for which 0 is fine.
        let mut found: libc::rusage_info_v1 = unsafe { std::mem::zeroed() };
        // SAFETY: `found` is what macOS fills in for `RUSAGE_INFO_V1`.
        let result =
            unsafe { libc::proc_pid_rusage(id, libc::RUSAGE_INFO_V1, (&raw mut found).cast()) };
        (result == 0).then_some(found)
    }
}

#[cfg(windows)]
mod family {
    use std::any::Any;
    use std::os::windows::io::{AsHandle, AsRawHandle};
    use std::path::Path;
    use std::process::Child;
    use std::time::Duration;

    use process_wrap::std::{ChildWrapper, JobObjectChild, JobObjectHandle};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::JobObjects::{
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_LIMIT_INFORMATION,
        JOBOBJECTINFOCLASS, JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
        QueryInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetProcessTimes;

    use crate::counter::Counter;
    use crate::minder::Group;

    /// A program and everything it started. Windows has them in a job.
    pub struct Family {
        job: Option<JobObjectHandle>,
    }

    /// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`
    #[repr(C)]
    #[derive(Default)]
    struct Extended {
        basic: JOBOBJECT_BASIC_LIMIT_INFORMATION,
        io: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }

    impl Family {
        pub const IS_EXACT: bool = true;
        pub const FORGETS: bool = false;

        pub fn new(_: &Group, child: &dyn ChildWrapper, _: Option<Counter>) -> Self {
            let child = (child as &dyn Any).downcast_ref::<JobObjectChild>();
            Self {
                job: child.map(|child| child.job_handle().clone()),
            }
        }

        /// The most that it had at any time, so nothing is missed between two
        /// looks. Windows is not told to refuse more: a program could hide that,
        /// and say that all is well.
        pub fn memory(&self) -> u64 {
            self.most_memory(None).unwrap_or(0)
        }

        pub fn most_memory(&self, _: Option<u64>) -> Option<u64> {
            let found: Extended = self.ask(JobObjectExtendedLimitInformation)?;
            Some(found.peak_job_memory as u64)
        }

        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn queued(&self) -> Option<Duration> {
            None
        }

        /// A job remembers everything until the end.
        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn ended(&self, _: u32) -> Option<Option<Duration>> {
            None
        }

        /// What all of it worked so far, also those that have ended.
        pub fn worked(&self, _: Option<u32>) -> Option<Duration> {
            let found: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION =
                self.ask(JobObjectBasicAccountingInformation)?;
            let time = found.TotalUserTime.checked_add(found.TotalKernelTime)?;
            // In units of 100 ns.
            let nanos = u64::try_from(time).ok()?.checked_mul(100)?;
            Some(Duration::from_nanos(nanos))
        }

        /// `T` has to be what Windows fills in for this class.
        #[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
        fn ask<T: Default>(&self, class: JOBOBJECTINFOCLASS) -> Option<T> {
            let job = self.job.as_ref()?;
            let mut found = T::default();
            // SAFETY: the job stays open during the call, and Windows writes no
            // more than the size it is given into `found`.
            let went_well = unsafe {
                QueryInformationJobObject(
                    job.as_handle().as_raw_handle(),
                    class,
                    (&raw mut found).cast(),
                    size_of::<T>() as u32,
                    std::ptr::null_mut(),
                )
            };
            (went_well != 0).then_some(found)
        }

        pub fn memory_exactly(&self) -> u64 {
            self.memory()
        }

        /// Every file on Windows has a name until it is closed.
        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn nameless(&self, _: &Path) -> u64 {
            0
        }

        /// The job ends all of it.
        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn end(&self) {}

        /// Looking takes no time here, so it can go on for that long.
        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn freeze(&self) {}
    }

    /// What one process of ours worked so far. It has no job, so Windows is asked about
    /// the process itself. Nobody could try this one yet.
    #[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
    pub fn worked_by(child: &Child) -> Option<Duration> {
        let mut times = [FILETIME::default(); 4];
        let [began, ended, system, user] = &mut times;
        // SAFETY: the process stays open during the call, and Windows fills in the four
        // times, which live longer than it.
        let went_well = unsafe {
            GetProcessTimes(
                child.as_raw_handle(),
                &raw mut *began,
                &raw mut *ended,
                &raw mut *system,
                &raw mut *user,
            )
        };
        // In units of 100 ns.
        let units =
            |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        let all = units(times[2]).checked_add(units(times[3]))?;
        (went_well != 0).then_some(Duration::from_nanos(all.checked_mul(100)?))
    }

    /// Not known here.
    pub fn memory_of(_: &Child) -> Option<u64> {
        None
    }
}

/// Nothing is known about other systems, so a limit for memory is refused there.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod family {
    use std::path::Path;
    use std::process::Child;
    use std::time::Duration;

    use process_wrap::std::ChildWrapper;

    use crate::counter::Counter;
    use crate::minder::Group;

    pub struct Family;

    impl Family {
        pub const IS_EXACT: bool = true;
        pub const FORGETS: bool = false;

        pub fn new(_: &Group, _: &dyn ChildWrapper, _: Option<Counter>) -> Self {
            Self
        }

        pub fn ended(&self, _: u32) -> Option<Option<Duration>> {
            None
        }

        pub fn worked(&self, _: Option<u32>) -> Option<Duration> {
            None
        }

        pub fn most_memory(&self, _: Option<u64>) -> Option<u64> {
            None
        }

        pub fn queued(&self) -> Option<Duration> {
            None
        }

        pub fn memory(&self) -> u64 {
            0
        }

        pub fn memory_exactly(&self) -> u64 {
            0
        }

        pub fn nameless(&self, _: &Path) -> u64 {
            0
        }

        pub fn end(&self) {}

        /// Looking takes no time here, so it can go on for that long.
        pub fn freeze(&self) {}
    }

    pub fn worked_by(_: &Child) -> Option<Duration> {
        None
    }

    pub fn memory_of(_: &Child) -> Option<u64> {
        None
    }
}
