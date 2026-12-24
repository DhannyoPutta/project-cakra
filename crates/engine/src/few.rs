//! Lets what we start work on only a few processors. Between two looks at a step it goes
//! on, and what it can do in that time grows with every processor. So a step that nobody
//! could weigh gets only as many as its wallet can pay for, see `Wallet::hold`.
//!
//! Known limits: macOS has nothing like this. On Linux a program can take the others back,
//! unless it is in the sandbox. On Windows only the first 64 processors are known.

use std::io;
use std::num::NonZeroUsize;
use std::process::Child;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// These, in the order of the system, starting again after the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Few {
    first: usize,
    count: usize,
}

/// How many processors there are for us.
pub(crate) fn all() -> usize {
    thread::available_parallelism().map_or(1, NonZeroUsize::get)
}

impl Few {
    /// Others than the last time, so that two runs do not wait for each other.
    pub(crate) fn next(count: usize) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let first = NEXT.fetch_add(count, Ordering::Relaxed);
        Self { first, count }
    }

    /// The places that these have among so many.
    fn places(self, all: usize) -> impl Iterator<Item = usize> {
        let count = self.count.clamp(1, all.max(1));
        (0..count).map(move |place| (self.first % all.max(1) + place) % all.max(1))
    }
}

/// Starts something that gets only these processors, with everything that it starts itself.
/// `None` are all.
pub(crate) fn start<C>(
    few: Option<Few>,
    start: impl FnOnce() -> io::Result<C>,
    child: impl FnOnce(&C) -> Option<&Child>,
) -> io::Result<C> {
    let Some(few) = few else {
        return start();
    };
    let before = system::before(few);
    let started = start();
    system::after(before);
    let started = started?;
    if let Some(child) = child(&started) {
        system::limit(few, child);
    }
    Ok(started)
}

/// Whether we have fewer than there are, because of `start` or something like it.
#[cfg(target_os = "linux")]
pub(crate) fn is_limited() -> bool {
    use nix::sched::sched_getaffinity;
    use nix::unistd::{Pid, SysconfVar, sysconf};
    let Ok(ours) = sched_getaffinity(Pid::from_raw(0)) else {
        return false;
    };
    let is_ours = |place: &usize| ours.is_set(*place).unwrap_or(false);
    let ours = (0..nix::sched::CpuSet::count()).filter(is_ours).count();
    let all = sysconf(SysconfVar::_NPROCESSORS_ONLN).ok().flatten();
    all.is_some_and(|all| usize::try_from(all).is_ok_and(|all| ours < all))
}

/// Linux passes it on from the thread that starts something.
#[cfg(target_os = "linux")]
mod system {
    use std::process::Child;

    use nix::sched::{CpuSet, sched_getaffinity, sched_setaffinity};
    use nix::unistd::Pid;

    use super::Few;

    /// What this thread had before, if that was changed.
    pub fn before(few: Few) -> Option<CpuSet> {
        let us = Pid::from_raw(0);
        let ours = sched_getaffinity(us).ok()?;
        let is_ours = |place: &usize| ours.is_set(*place).unwrap_or(false);
        let all: Vec<usize> = (0..CpuSet::count()).filter(is_ours).collect();
        let mut wanted = CpuSet::new();
        for place in few.places(all.len()) {
            wanted.set(*all.get(place)?).ok()?;
        }
        sched_setaffinity(us, &wanted).ok()?;
        Some(ours)
    }

    pub fn after(before: Option<CpuSet>) {
        if let Some(before) = before {
            let _ = sched_setaffinity(Pid::from_raw(0), &before);
        }
    }

    pub fn limit(_: Few, _: &Child) {}
}

/// Windows is told about the program right after its start.
#[cfg(windows)]
mod system {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::System::Threading::{GetProcessAffinityMask, SetProcessAffinityMask};

    use super::Few;

    pub fn before(_: Few) {}

    pub fn after((): ()) {}

    #[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
    pub fn limit(few: Few, child: &Child) {
        let (mut ours, mut system) = (0, 0);
        let handle = child.as_raw_handle();
        // SAFETY: the process stays open during both calls, and Windows fills in the two
        // numbers, which live longer than the first one.
        unsafe {
            if GetProcessAffinityMask(handle, &raw mut ours, &raw mut system) == 0 {
                return;
            }
            let is_ours = |place: &usize| ours >> place & 1 == 1;
            let bits = usize::BITS as usize;
            let all: Vec<usize> = (0..bits).filter(is_ours).collect();
            let wanted = few.places(all.len()).filter_map(|place| all.get(place));
            let wanted = wanted.fold(0, |mask, place| mask | 1 << place);
            if wanted != 0 {
                SetProcessAffinityMask(handle, wanted);
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod system {
    use std::process::Child;

    use super::Few;

    pub fn before(_: Few) {}

    pub fn after((): ()) {}

    pub fn limit(_: Few, _: &Child) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_are_never_more_than_there_are_and_never_none() {
        let places = |first, count, all| Few { first, count }.places(all).collect::<Vec<_>>();
        assert_eq!(places(0, 2, 4), [0, 1]);
        assert_eq!(places(7, 2, 4), [3, 0]);
        assert_eq!(places(1, 9, 3), [1, 2, 0]);
        assert_eq!(places(5, 0, 4), [1]);
    }

    /// Also what it starts itself. This thread keeps all of them.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_we_start_gets_only_a_few() {
        use std::process::{Command, Stdio};
        let count = |few| {
            let mut command = Command::new("sh");
            command.args(["-c", "sh -c nproc"]).stdout(Stdio::piped());
            let child = start(few, || command.spawn(), |child| Some(child)).expect("started");
            let said = child.wait_with_output().expect("ended").stdout;
            String::from_utf8_lossy(&said).trim().parse::<usize>()
        };
        assert_eq!(count(Some(Few::next(1))), Ok(1));
        assert_eq!(count(None), Ok(all()));
    }
}
