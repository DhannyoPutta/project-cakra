//! What this computer has, and what every step has to leave of it. A step that takes
//! all of the memory or fills the disk harms everything else on the computer.

use std::path::Path;

use crate::limits::{Limit, Limits, SetBy};

/// How many percent of the memory one step may take.
const MEMORY: u64 = 80;
/// The bytes of the disk that stay free.
const ROOM: u64 = 5_000_000_000;

/// The limits that hold if the user set none. They do not count for a project that
/// sets higher ones, because it can come from a stranger.
pub fn limits(folder: &Path) -> Limits {
    limits_of(memory(), room(folder))
}

fn limits_of(memory: Option<u64>, room: Option<u64>) -> Limits {
    let limit = |most| Limit {
        most,
        set_by: SetBy::Computer,
    };
    Limits {
        memory: memory.map(|bytes| limit(bytes / 100 * MEMORY)),
        // On a disk that is almost full already, small steps can still run.
        room: room.map(|bytes| limit(ROOM.min(bytes / 2))),
        ..Limits::default()
    }
}

/// What can be written there until only what runs leave free is left.
pub(crate) fn to_spare(place: &Path) -> Option<u64> {
    room(place).map(|room| room - ROOM.min(room / 2))
}

/// The bytes that the user can still write to the disk with this file or folder.
#[cfg(unix)]
pub(crate) fn room(place: &Path) -> Option<u64> {
    let found = nix::sys::statvfs::statvfs(place).ok()?;
    #[allow(clippy::useless_conversion, reason = "macOS has smaller numbers")]
    let blocks = u64::from(found.blocks_available());
    #[allow(clippy::useless_conversion, reason = "macOS has smaller numbers")]
    let size = u64::from(found.fragment_size());
    blocks.checked_mul(size)
}

#[cfg(windows)]
#[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
pub(crate) fn room(place: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;

    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    // Windows takes only folders.
    let folder = if place.is_dir() {
        place
    } else {
        place.parent()?
    };
    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut bytes = 0;
    // SAFETY: the name ends with a zero, and Windows writes one number, which lives
    // longer than the call. The other two are not wanted.
    let went_well =
        unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &raw mut bytes, null_mut(), null_mut()) };
    (went_well != 0).then_some(bytes)
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn room(_: &Path) -> Option<u64> {
    None
}

/// All memory of the computer in bytes, whoever uses it now.
#[cfg(target_os = "linux")]
fn memory() -> Option<u64> {
    let all = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = all
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?;
    let kilobytes: u64 = line.trim().strip_suffix(" kB")?.trim().parse().ok()?;
    kilobytes.checked_mul(1024)
}

#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "Rust has no way to ask macOS for this")]
fn memory() -> Option<u64> {
    use nix::libc;
    let mut bytes = 0_u64;
    let mut size = size_of::<u64>();
    // SAFETY: the name ends with a zero, and macOS writes no more than `size` bytes into
    // `bytes`. Nothing is set.
    let result = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            (&raw mut bytes).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (result == 0 && size == size_of::<u64>()).then_some(bytes)
}

#[cfg(windows)]
#[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
fn memory() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut found = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: the length says how much Windows may write, and `found` lives longer than
    // the call.
    let went_well = unsafe { GlobalMemoryStatusEx(&raw mut found) };
    (went_well != 0).then_some(found.ullTotalPhys)
}

/// Without this, nobody can say how much a program uses either.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn memory() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_says_what_it_has() {
        let limits = limits(&std::env::temp_dir());
        let memory = limits.memory.expect("a limit");
        assert!((100_000_000..100_000_000_000_000).contains(&memory.most));
        let room = limits.room.expect("a limit");
        assert!(room.most <= ROOM && room.set_by == SetBy::Computer);
        assert_eq!((limits.time, limits.disk), (None, None));
    }

    #[test]
    fn a_disk_that_is_almost_full_can_still_be_used() {
        let room = |bytes| limits_of(None, Some(bytes)).room.expect("a limit").most;
        assert_eq!(room(500_000_000_000), 5_000_000_000);
        assert_eq!(room(4_000_000_000), 2_000_000_000);
        assert_eq!(room(0), 0);
    }
}
