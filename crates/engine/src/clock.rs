//! A clock that only goes forward, and that Python has too. The time of day can jump: WSL
//! sets it back by up to a second every half a minute.

use std::time::Duration;

/// What `time.perf_counter()` says in any Python of this computer at the same moment. It
/// begins somewhere, so only the time between two moments means something.
#[cfg(unix)]
pub(crate) fn now() -> Option<Duration> {
    use nix::time::{ClockId, clock_gettime};
    #[cfg(target_os = "macos")]
    let clock = ClockId::from_raw(nix::libc::CLOCK_UPTIME_RAW);
    #[cfg(not(target_os = "macos"))]
    let clock = ClockId::CLOCK_MONOTONIC;
    clock_gettime(clock).ok().map(Duration::from)
}

#[cfg(windows)]
#[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
pub(crate) fn now() -> Option<Duration> {
    use windows_sys::Win32::System::Performance::{
        QueryPerformanceCounter, QueryPerformanceFrequency,
    };
    let (mut ticks, mut per_second) = (0, 0);
    // SAFETY: Windows fills in each, and they live longer than the calls.
    let went_well = unsafe {
        QueryPerformanceCounter(&mut ticks) != 0 && QueryPerformanceFrequency(&mut per_second) != 0
    };
    let (ticks, per_second) = (u64::try_from(ticks).ok()?, u64::try_from(per_second).ok()?);
    if !went_well || per_second == 0 {
        return None;
    }
    let rest = u128::from(ticks % per_second) * 1_000_000_000 / u128::from(per_second);
    Some(Duration::from_secs(ticks / per_second) + Duration::from_nanos(u64::try_from(rest).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_forward_as_fast_as_time() {
        // Around the other two, because a busy computer can stop between any of them.
        let since = std::time::Instant::now();
        let before = now().expect("a clock");
        std::thread::sleep(Duration::from_millis(50));
        let passed = now().expect("a clock").checked_sub(before);
        let (passed, most) = (passed.expect("forward"), since.elapsed());
        // The clock of Windows and that of its sleep are not quite the same.
        assert!(passed >= Duration::from_millis(45), "{passed:?}");
        assert!(passed <= most, "{passed:?} {most:?}");
    }
}
