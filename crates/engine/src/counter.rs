//! Asks Linux to count how long a program works, with everything that it starts, also what
//! the program itself keeps nothing of. No other way tells that for processes that are over
//! before anybody could look.
//!
//! Nothing else may start on the same thread while there is a counter, also no thread, or it
//! would count as work of the program.
//!
//! Known limits: only Linux has this, and only if `/proc/sys/kernel/perf_event_paranoid` is 2
//! or less. Containers often refuse it. It does not count a program whose file can be started
//! but not read, or that runs as another user. For all of those, looking at the processes has
//! to do, see `usage`. In the sandbox, a program cannot make itself such a file.

pub(crate) use system::Counter;

/// Whether this computer lets us count.
pub fn is_allowed() -> bool {
    Counter::start().is_some()
}

#[cfg(target_os = "linux")]
mod system {
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::FromRawFd;
    use std::time::Duration;

    use nix::libc;
    use nix::time::{ClockId, clock_gettime};

    /// `struct perf_event_attr`, as long as its first version with all that we need.
    #[repr(C)]
    #[derive(Default)]
    struct Wanted {
        kind: u32,
        size: u32,
        what: u64,
        period: u64,
        sample: u64,
        read: u64,
        flags: u64,
        rest: [u64; 2],
    }

    /// Counted by the system itself, and not by the processor.
    const SOFTWARE: u32 = 1;
    /// How long something worked, in nanoseconds.
    const TASK_CLOCK: u64 = 1;
    /// Also what this thread starts from now on, and what that starts.
    const INHERIT: u64 = 1 << 1;
    /// Without these, a user may not ask. This clock runs on in them all the same.
    const WITHOUT_SYSTEM: u64 = 1 << 5 | 1 << 6;

    /// `PERF_FLAG_FD_CLOEXEC`
    const CLOSED_FOR_PROGRAMS: libc::c_ulong = 1 << 3;

    /// Everything that this thread starts from now on. Only this thread can ask it.
    pub struct Counter {
        file: File,
        /// How long the thread itself had worked before.
        before: Duration,
    }

    impl Counter {
        /// Nothing if this computer does not let us.
        #[expect(unsafe_code, reason = "Rust has no way to ask Linux for this")]
        pub fn start() -> Option<Self> {
            let wanted = Wanted {
                kind: SOFTWARE,
                size: u32::try_from(size_of::<Wanted>()).ok()?,
                what: TASK_CLOCK,
                flags: INHERIT | WITHOUT_SYSTEM,
                ..Wanted::default()
            };
            let before = own()?;
            let (this_thread, any_processor, no_group) = (0, -1, -1);
            // SAFETY: `wanted` lives longer than the call, and says how long it is.
            let file = unsafe {
                libc::syscall(
                    libc::SYS_perf_event_open,
                    &raw const wanted,
                    this_thread,
                    any_processor,
                    no_group,
                    CLOSED_FOR_PROGRAMS,
                )
            };
            let file = i32::try_from(file).ok().filter(|file| *file >= 0)?;
            // SAFETY: Linux has just opened it for us, and nobody else has it.
            let file = unsafe { File::from_raw_fd(file) };
            Some(Self { file, before })
        }

        /// How long all of it worked so far, without this thread.
        pub fn worked(&self) -> Option<Duration> {
            let mut nanos = [0; 8];
            (&self.file).read_exact(&mut nanos).ok()?;
            let all = Duration::from_nanos(u64::from_ne_bytes(nanos));
            Some(all.saturating_sub(own()?.saturating_sub(self.before)))
        }
    }

    fn own() -> Option<Duration> {
        clock_gettime(ClockId::CLOCK_THREAD_CPUTIME_ID)
            .ok()
            .map(Duration::from)
    }
}

#[cfg(not(target_os = "linux"))]
mod system {
    /// Other systems have nothing like this.
    pub struct Counter;

    impl Counter {
        pub fn start() -> Option<Self> {
            None
        }
    }
}
