//! Tells a program that waited for something, such as a website, from one that waited for
//! its turn on the processor. By the clock both look the same, and only the second is no
//! news about the program: it says that the computer was busy with something else.

use std::time::{Duration, Instant};

use crate::usage::Usage;

/// A shorter run says nothing about waiting.
const SHORT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Waited {
    /// It worked for at least half of the time, or would have if it had been its turn.
    Little,
    /// Most of the time, although a processor was free.
    ForSomething,
    /// The computer was so busy that it could have been either.
    Busy,
    /// This system does not say how busy it was.
    Unseen,
}

/// `worked` is the part of the work that counts.
pub(crate) fn waited(usage: &Usage, worked: Duration) -> Waited {
    let took = usage.took;
    let still = took.saturating_sub(worked);
    let is_most = |part: Duration| part > took / 2;
    if took <= SHORT || !is_most(still) {
        return Waited::Little;
    }
    // Comes first, because the program may be allowed on only a few of the processors.
    if let Some(queued) = usage.queued
        && !is_most(still.saturating_sub(queued))
    {
        return Waited::Little;
    }
    // While all processors work, a program can have to wait for its turn. That was never
    // for longer than they worked on average.
    match usage.busy {
        Some(busy) if is_most(still.saturating_sub(busy)) => Waited::ForSomething,
        Some(_) => Waited::Busy,
        None => Waited::Unseen,
    }
}

/// How long it would have taken if it had always been its turn, at the least. What the
/// ledger keeps, so that a busy computer does not look like a website later.
pub(crate) fn without_turns(usage: &Usage) -> Duration {
    // How busy the computer was is not enough: real waiting would be gone too.
    let turns = usage.queued.unwrap_or_default();
    let worked = usage.processor.unwrap_or_default().min(usage.took);
    usage.took.saturating_sub(turns).max(worked)
}

/// How much all processors worked since a moment, for any program.
pub(crate) struct Clock {
    began: Instant,
    start: Option<Times>,
}

/// Since the computer started, of all processors together, in any unit.
#[derive(Clone, Copy)]
struct Times {
    idle: u64,
    all: u64,
}

impl Clock {
    pub fn start() -> Self {
        Self {
            began: Instant::now(),
            start: times(),
        }
    }

    /// The time that each processor worked, on average. `None` if the system does not say.
    pub fn busy(&self) -> Option<Duration> {
        let (start, now) = (self.start?, times()?);
        let all = now.all.checked_sub(start.all).filter(|all| *all > 0)?;
        let idle = now.idle.saturating_sub(start.idle).min(all);
        let part = (all - idle) as f64 / all as f64;
        Some(self.began.elapsed().mul_f64(part))
    }
}

#[cfg(target_os = "linux")]
fn times() -> Option<Times> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    parse(text.lines().next()?)
}

/// Such as `cpu  80 0 20 900 5 0 1 0 0 0`.
#[cfg(target_os = "linux")]
fn parse(line: &str) -> Option<Times> {
    let numbers = line.strip_prefix("cpu ")?.split_whitespace();
    // The last two are in the first two already.
    let numbers = numbers.take(8).map(|number| number.parse::<u64>().ok());
    let numbers = numbers.collect::<Option<Vec<_>>>()?;
    // Waiting for a disk leaves a processor free too.
    let idle = numbers.get(3)? + numbers.get(4)?;
    Some(Times {
        idle,
        all: numbers.iter().sum(),
    })
}

#[cfg(windows)]
#[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
fn times() -> Option<Times> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let mut times = [FILETIME::default(); 3];
    let [idle, system, user] = &mut times;
    // SAFETY: Windows fills in all three, and they live longer than the call.
    let went_well = unsafe { GetSystemTimes(idle, system, user) };
    let [idle, system, user] =
        times.map(|time| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime));
    // The time of the system has the idle time in it.
    (went_well != 0).then(|| Times {
        idle,
        all: system.saturating_add(user),
    })
}

/// Known limit: macOS could say it too, but nobody could try that yet.
#[cfg(not(any(target_os = "linux", windows)))]
fn times() -> Option<Times> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    #[test]
    fn only_a_free_processor_shows_that_it_waited_for_something() {
        use Waited::{Busy, ForSomething, Little, Unseen};
        // It took 10 s. Then what it worked, how long it was in the queue for a processor,
        // and how long those were busy.
        for (worked, queued, busy, expected) in [
            (9.0, Some(0.0), Some(1.0), Little),
            (5.0, None, None, Little),
            // A download on a quiet computer, and on one that does something else too.
            (0.5, Some(0.0), Some(0.2), ForSomething),
            (0.5, None, Some(4.0), ForSomething),
            // It only computes, and 60 others do too.
            (2.0, Some(7.8), Some(10.0), Little),
            // Only one processor is allowed, and the others have nothing to do.
            (2.0, Some(7.8), Some(1.0), Little),
            // The first one again, where nobody sees the queue.
            (2.0, None, Some(10.0), Busy),
            // A download on such a computer.
            (0.5, Some(1.0), Some(10.0), Busy),
            (0.5, None, None, Unseen),
            (2.0, Some(7.8), None, Little),
        ] {
            let usage = Usage {
                took: seconds(10.0),
                queued: queued.map(seconds),
                busy: busy.map(seconds),
                ..Usage::default()
            };
            let found = waited(&usage, seconds(worked));
            assert_eq!(found, expected, "{worked} {queued:?} {busy:?}");
        }
        let short = Usage {
            took: seconds(0.9),
            busy: Some(Duration::ZERO),
            ..Usage::default()
        };
        assert_eq!(waited(&short, Duration::ZERO), Little);
    }

    #[test]
    fn the_ledger_does_not_take_a_busy_computer_for_a_website() {
        for (worked, queued, busy, expected) in [
            // It only computes, and 60 others do too.
            (2.0, Some(7.5), Some(10.0), 2.5),
            // Nobody sees the queue, so all of it could be a download.
            (2.0, None, Some(10.0), 10.0),
            // A download, and a system that says nothing.
            (0.5, Some(0.5), Some(5.0), 9.5),
            (0.5, None, None, 10.0),
            // With many threads, both can be more than the time by the clock.
            (30.0, Some(40.0), Some(10.0), 10.0),
        ] {
            let usage = Usage {
                took: seconds(10.0),
                processor: Some(seconds(worked)),
                queued: queued.map(seconds),
                busy: busy.map(seconds),
                ..Usage::default()
            };
            let found = without_turns(&usage);
            assert_eq!(found, seconds(expected), "{worked} {queued:?} {busy:?}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn what_linux_says_is_understood() {
        let found = parse("cpu  80 0 20 900 50 0 1 0 7 7").expect("numbers");
        assert_eq!((found.idle, found.all), (950, 1051));
        assert!(parse("cpu0 1 2 3 4 5 6 7 8").is_none() && parse("cpu  x").is_none());
        let clock = Clock::start();
        std::thread::sleep(Duration::from_millis(100));
        assert!(clock.busy().expect("it says so") <= clock.began.elapsed());
    }
}
