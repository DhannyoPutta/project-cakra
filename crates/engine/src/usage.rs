//! How much memory and disk something uses right now. Only looks, and what cannot
//! be seen counts as nothing: it may just have ended or been deleted.
//!
//! Every system has its own way to say what a program and all that it started
//! use, so each has a `Family` here.

use std::fs;
use std::path::Path;
use std::time::Duration;

pub(crate) use family::Family;

/// How often to look. Between two looks, a step can go further than its limit.
pub(crate) const LOOK_AT_DISK: Duration = Duration::from_millis(250);
pub(crate) const LOOK_AT_MEMORY: Duration = Duration::from_millis(50);

/// The bytes that a file, or everything in a folder, takes. Follows no links.
pub(crate) fn on_disk(path: &Path) -> u64 {
    let Ok(found) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !found.is_dir() {
        return taken(&found);
    }
    let entries = fs::read_dir(path).into_iter().flatten().flatten();
    entries.map(|entry| on_disk(&entry.path())).sum()
}

/// A file can claim to be much larger than what is in it.
#[cfg(unix)]
fn taken(file: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    // Always in units of 512 bytes, whatever the disk uses.
    file.blocks() * 512
}

#[cfg(not(unix))]
fn taken(file: &fs::Metadata) -> u64 {
    file.len()
}

#[cfg(target_os = "linux")]
mod family {
    use std::collections::BTreeSet;
    use std::fs;

    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    use process_wrap::std::ChildWrapper;

    use crate::minder::Group;

    /// A program and everything it started. That is what is in its groups, and
    /// what those processes started, even if it left the group.
    pub struct Family {
        groups: Vec<u32>,
    }

    struct Process {
        id: u32,
        parent: u32,
        group: u32,
    }

    impl Family {
        /// Whether `memory` is as good as `memory_exactly`.
        pub const IS_EXACT: bool = false;

        pub fn new(group: &Group, _: &dyn ChildWrapper) -> Self {
            Self {
                groups: group.numbers(),
            }
        }

        /// Counts memory that processes share for each of them, so it can be too
        /// high.
        pub fn memory(&self) -> u64 {
            1024 * self.members().into_iter().filter_map(quickly).sum::<u64>()
        }

        /// Divides what processes share between them. Takes much longer.
        pub fn memory_exactly(&self) -> u64 {
            let used = |id| {
                let names = ["Pss_Anon:", "Pss_Shmem:", "SwapPss:"];
                kilobytes(&format!("/proc/{id}/smaps_rollup"), names).or_else(|| quickly(id))
            };
            1024 * self.members().into_iter().filter_map(used).sum::<u64>()
        }

        /// Ends all of it at once. Ending the groups would miss who left them.
        pub fn end(&self) {
            for id in self.members() {
                let _ = kill(Pid::from_raw(id.cast_signed()), Signal::SIGKILL);
            }
        }

        fn members(&self) -> BTreeSet<u32> {
            let entries = fs::read_dir("/proc").into_iter().flatten().flatten();
            let mut others: Vec<Process> = entries
                .filter_map(|entry| process(entry.file_name().to_str()?.parse().ok()?))
                .collect();
            let mut found = BTreeSet::new();
            loop {
                let is_member = |process: &mut Process| {
                    self.groups.contains(&process.group) || found.contains(&process.parent)
                };
                let more: Vec<Process> = others.extract_if(.., is_member).collect();
                if more.is_empty() {
                    break;
                }
                found.extend(more.into_iter().map(|process| process.id));
            }
            found
        }
    }

    fn process(id: u32) -> Option<Process> {
        let text = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        // The name of a program can contain anything, also brackets.
        let (_, rest) = text.rsplit_once(')')?;
        let mut words = rest.split_whitespace().skip(1);
        let mut number = || words.next()?.parse().ok();
        Some(Process {
            id,
            parent: number()?,
            group: number()?,
        })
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
}

/// Nobody could try this one yet. A program that leaves its group is not seen.
#[cfg(target_os = "macos")]
mod family {
    use nix::libc;
    use process_wrap::std::ChildWrapper;

    use crate::minder::Group;

    /// More processes than this in one group are not counted.
    const MOST: usize = 4096;

    /// A program and everything in its groups.
    pub struct Family {
        groups: Vec<u32>,
    }

    impl Family {
        pub const IS_EXACT: bool = true;

        pub fn new(group: &Group, _: &dyn ChildWrapper) -> Self {
            Self {
                groups: group.numbers(),
            }
        }

        pub fn memory(&self) -> u64 {
            let members = self.groups.iter().flat_map(|group| members(*group));
            members.filter_map(footprint).sum()
        }

        /// The system counts shared memory only once by itself.
        pub fn memory_exactly(&self) -> u64 {
            self.memory()
        }

        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn end(&self) {}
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
    #[expect(unsafe_code, reason = "Rust has no way to ask macOS for this")]
    fn footprint(id: libc::pid_t) -> Option<u64> {
        // SAFETY: it is only numbers, for which 0 is fine.
        let mut found: libc::rusage_info_v0 = unsafe { std::mem::zeroed() };
        // SAFETY: `found` is what macOS fills in for `RUSAGE_INFO_V0`.
        let result =
            unsafe { libc::proc_pid_rusage(id, libc::RUSAGE_INFO_V0, (&raw mut found).cast()) };
        (result == 0).then_some(found.ri_phys_footprint)
    }
}

#[cfg(windows)]
mod family {
    use std::any::Any;
    use std::os::windows::io::{AsHandle, AsRawHandle};

    use process_wrap::std::{ChildWrapper, JobObjectChild, JobObjectHandle};
    use windows_sys::Win32::System::JobObjects::{
        JOBOBJECT_BASIC_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        QueryInformationJobObject,
    };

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

        pub fn new(_: &Group, child: &dyn ChildWrapper) -> Self {
            let child = (child as &dyn Any).downcast_ref::<JobObjectChild>();
            Self {
                job: child.map(|child| child.job_handle().clone()),
            }
        }

        /// The most that it had at any time, so nothing is missed between two
        /// looks. Windows is not told to refuse more: a program could hide that,
        /// and say that all is well.
        #[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
        pub fn memory(&self) -> u64 {
            let Some(job) = &self.job else {
                return 0;
            };
            let mut found = Extended::default();
            // SAFETY: the job stays open during the call, and Windows writes no
            // more than the size it is given into `found`.
            let went_well = unsafe {
                QueryInformationJobObject(
                    job.as_handle().as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw mut found).cast(),
                    size_of::<Extended>() as u32,
                    std::ptr::null_mut(),
                )
            };
            match went_well {
                0 => 0,
                _ => found.peak_job_memory as u64,
            }
        }

        pub fn memory_exactly(&self) -> u64 {
            self.memory()
        }

        /// The job ends all of it.
        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub fn end(&self) {}
    }
}

/// Nothing is known about other systems.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod family {
    use process_wrap::std::ChildWrapper;

    use crate::minder::Group;

    pub struct Family;

    impl Family {
        pub const IS_EXACT: bool = true;

        pub fn new(_: &Group, _: &dyn ChildWrapper) -> Self {
            Self
        }

        pub fn memory(&self) -> u64 {
            0
        }

        pub fn memory_exactly(&self) -> u64 {
            0
        }

        pub fn end(&self) {}
    }
}
