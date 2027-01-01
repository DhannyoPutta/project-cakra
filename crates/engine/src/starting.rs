//! Starts other programs, on macOS only one at a time.
//!
//! A program gets everything from us that is not marked as ours alone. Linux makes a pipe and
//! marks it in one step. macOS needs two, and a program that another thread starts between them
//! gets the pipe too. Then the pipe stays open for as long as that program lives, and whoever
//! waits for its end waits too long.

use std::io;
use std::process::{Child, Command, Output, Stdio};

/// Everything here that starts a program has to do it in this, with making its pipes.
pub fn one<T>(start: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "macos")]
    let _turn = {
        use std::sync::{Mutex, PoisonError};
        static TURN: Mutex<()> = Mutex::new(());
        TURN.lock().unwrap_or_else(PoisonError::into_inner)
    };
    start()
}

/// Waits for a program that reads nothing, and returns what it wrote.
pub fn output(command: &mut Command) -> io::Result<Output> {
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    one(|| command.spawn()).and_then(Child::wait_with_output)
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    /// On macOS, this is about what happens by chance, so it tries often. But one program may have
    /// only 256 files open there, and a pipe counts as one.
    #[test]
    fn a_program_does_not_get_what_belongs_to_another_one() {
        let busy = AtomicUsize::new(4);
        let slowest = thread::scope(|scope| {
            let others: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        let start = |_| {
                            let mut command = Command::new("/bin/sleep");
                            command.arg("20").stdin(Stdio::piped());
                            command.stdout(Stdio::null()).stderr(Stdio::null());
                            one(|| command.spawn())
                        };
                        let all: Vec<_> = (0..30).map(start).collect();
                        busy.fetch_sub(1, Ordering::Relaxed);
                        all
                    })
                })
                .collect();
            let short: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        let goes_on = |_: &usize| busy.load(Ordering::Relaxed) > 0;
                        let times = (0..).take_while(goes_on).map(|_| {
                            let began = Instant::now();
                            let said = output(Command::new("/bin/echo").arg("yes"));
                            assert_eq!(said.expect("start").stdout, b"yes\n");
                            began.elapsed()
                        });
                        times.max().unwrap_or_default()
                    })
                })
                .collect();
            let times = short.into_iter().map(|one| one.join().expect("no panic"));
            let slowest = times.max().unwrap_or_default();
            for other in others.into_iter().flat_map(|all| all.join().expect("all")) {
                let mut other = other.expect("start");
                let _ = other.kill();
                let _ = other.wait();
            }
            slowest
        });
        assert!(slowest < Duration::from_secs(10), "{slowest:?}");
    }
}
