//! How a second `cakrawala board` gives its project to the board that is open already. It
//! leaves a small file in the user's own folder, and the board there takes it. So nothing new
//! listens on the network, and nobody has to know the key.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::door::secret;
use super::places::replace;

/// Held by the board that takes the others in.
const LOCK: &str = "board.lock";
const FOLDER: &str = "board-opens";
const ASKED: &str = "asked";
const SAID: &str = "said";

const PAUSE: Duration = Duration::from_millis(200);

/// Opening starts DuckDB, which can take a while on a busy computer.
const PATIENCE: Duration = Duration::from_secs(30);

/// No path is longer than that.
const LONGEST: u64 = 64 * 1024;

#[derive(Debug, Serialize, Deserialize)]
struct Asked {
    folder: PathBuf,
    /// Whether the browser may be started for it.
    #[serde(default = "yes")]
    opens: bool,
}

/// An earlier version does not say it.
fn yes() -> bool {
    true
}

/// How a project was opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Said {
    /// In a program that shows the board itself.
    App,
    /// In the page that is open.
    Tab,
    /// No page was open, so the browser was started.
    Browser,
    /// Nobody sees it yet.
    Unseen,
    Problem(String),
}

/// Kept until the program ends.
pub struct Mailbox {
    folder: PathBuf,
    _lock: File,
}

impl Mailbox {
    /// Nothing if another board has it.
    pub fn take(home: &Path) -> io::Result<Option<Self>> {
        fs::create_dir_all(home)?;
        let mut options = File::options();
        options.create(true).truncate(false).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let lock = options.open(home.join(LOCK))?;
        // It can be from before. Whoever may open it can hold it too.
        #[cfg(unix)]
        lock.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let folder = home.join(FOLDER);
        own_folder(&folder)?;
        // What is still there was for a board that has ended. Whoever asked just now sees that
        // it is gone, and asks again.
        for file in fs::read_dir(&folder)?.flatten() {
            let _ = fs::remove_file(file.path());
        }
        Ok(Some(Self {
            folder,
            _lock: lock,
        }))
    }

    /// Answers those who ask, until `is_over`.
    pub fn serve(&self, is_over: impl Fn() -> bool, open: impl Fn(&Path, bool) -> Said) {
        while !is_over() {
            for (file, asked) in self.asked() {
                let said = open(&asked.folder, asked.opens);
                if is_over() {
                    // Whoever asks sees that this one is gone, and starts its own.
                    return;
                }
                let text = serde_json::to_string(&said).unwrap_or_default();
                // If that fails, the other one stops waiting after a while.
                let _ = replace(&self.folder, &file.with_extension(SAID), &text);
                let _ = fs::remove_file(&file);
            }
            thread::sleep(PAUSE);
        }
    }

    fn asked(&self) -> Vec<(PathBuf, Asked)> {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let files = files.map(|file| file.path());
        let asked = files.filter(|file| file.extension().is_some_and(|ending| ending == ASKED));
        let read = asked.filter_map(|file| match read::<Asked>(&file)? {
            Some(asked) if asked.folder.is_absolute() => Some((file, asked)),
            _ => {
                let _ = fs::remove_file(&file);
                None
            }
        });
        read.collect()
    }
}

/// Nothing if it is not there. Nothing inside if it is no answer of ours.
fn read<T: serde::de::DeserializeOwned>(file: &Path) -> Option<Option<T>> {
    let found = fs::symlink_metadata(file).ok()?;
    if !found.is_file() || found.len() > LONGEST {
        return Some(None);
    }
    let text = fs::read_to_string(file).ok()?;
    Some(serde_json::from_str(&text).ok())
}

fn own_folder(folder: &Path) -> io::Result<()> {
    let mut all = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        all.mode(0o700);
    }
    all.recursive(true).create(folder)
}

/// Asks the other board to open this. Nothing if nobody heard it, because that one has ended
/// or has only just begun.
pub fn ask(home: &Path, project: &Path, opens: bool) -> Result<Option<Said>, String> {
    let problem = |error: io::Error| format!("could not reach the board that is open: {error}");
    let folder = home.join(FOLDER);
    own_folder(&folder).map_err(problem)?;
    let asked = folder.join(format!("{}.{ASKED}", &secret()?[..16]));
    let said = asked.with_extension(SAID);
    let project = std::path::absolute(project).map_err(problem)?;
    let text = serde_json::to_string(&Asked {
        folder: project,
        opens,
    });
    let text = text.map_err(|error| problem(error.into()))?;
    replace(&folder, &asked, &text).map_err(problem)?;
    let since = Instant::now();
    loop {
        // Looked at first, because it goes away after the answer is there.
        let is_asked = asked.exists();
        if let Some(answer) = read(&said) {
            let _ = fs::remove_file(&said);
            let odd = || {
                "the board that is open gave an answer that this version does not know. Close it and try again".to_owned()
            };
            return answer.map(Some).ok_or_else(odd);
        }
        if !is_asked {
            return Ok(None);
        }
        let is_gone = File::open(home.join(LOCK)).is_ok_and(|lock| lock.try_lock().is_ok());
        if is_gone || since.elapsed() > PATIENCE {
            let _ = fs::remove_file(&asked);
            if is_gone {
                return Ok(None);
            }
            return Err(
                "the Cakrawala that is open does not answer. Close it and try again".to_owned(),
            );
        }
        thread::sleep(PAUSE / 2);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    #[test]
    fn only_one_board_takes_the_others_in() {
        let home = tempfile::tempdir().expect("folder");
        let first = Mailbox::take(home.path()).expect("take").expect("free");
        assert!(Mailbox::take(home.path()).expect("take").is_none());
        drop(first);
        assert!(Mailbox::take(home.path()).expect("take").is_some());
    }

    #[test]
    fn who_asks_gets_the_answer_and_nothing_is_left() {
        let home = tempfile::tempdir().expect("folder");
        let mailbox = Mailbox::take(home.path()).expect("take").expect("free");
        let folder = home.path().join(FOLDER);
        fs::write(folder.join("odd.asked"), "?").expect("write");
        fs::write(folder.join("near.asked"), r#"{"folder":"near"}"#).expect("write");
        let is_over = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                mailbox.serve(
                    || is_over.load(Ordering::SeqCst),
                    |folder, opens| match folder.ends_with("good") && opens {
                        true => Said::Tab,
                        false => Said::Problem("no".to_owned()),
                    },
                );
            });
            let good = ask(home.path(), &home.path().join("good"), true);
            let bad = ask(home.path(), &home.path().join("bad"), true);
            let silent = ask(home.path(), &home.path().join("good"), false);
            is_over.store(true, Ordering::SeqCst);
            assert_eq!(good, Ok(Some(Said::Tab)));
            for no in [bad, silent] {
                assert_eq!(no, Ok(Some(Said::Problem("no".to_owned()))));
            }
        });
        let left = fs::read_dir(&folder).expect("read").count();
        assert_eq!(left, 0);
    }

    #[test]
    fn nobody_waits_for_a_board_that_has_ended() {
        let home = tempfile::tempdir().expect("folder");
        drop(Mailbox::take(home.path()).expect("take"));
        assert_eq!(ask(home.path(), home.path(), true), Ok(None));
    }

    /// Whoever can open the lock can hold it, and then no board takes others in.
    #[cfg(unix)]
    #[test]
    fn only_the_user_can_touch_the_lock() {
        use std::os::unix::fs::PermissionsExt;

        let home = tempfile::tempdir().expect("folder");
        let mode = || {
            let found = fs::metadata(home.path().join(LOCK)).expect("there");
            found.permissions().mode() & 0o777
        };
        drop(Mailbox::take(home.path()).expect("take"));
        assert_eq!(mode(), 0o600);
        // One from before.
        let open = fs::Permissions::from_mode(0o644);
        fs::set_permissions(home.path().join(LOCK), open).expect("change");
        drop(Mailbox::take(home.path()).expect("take"));
        assert_eq!(mode(), 0o600);
    }

    /// Two boards that start at the same time: one asks, while the other still clears away
    /// what was there before.
    #[test]
    fn who_was_not_heard_asks_again_at_once() {
        let home = tempfile::tempdir().expect("folder");
        let mailbox = Mailbox::take(home.path()).expect("take").expect("free");
        let folder = home.path().join(FOLDER);
        thread::scope(|scope| {
            let asks = scope.spawn(|| ask(home.path(), home.path(), true));
            let since = Instant::now();
            loop {
                let mut files = fs::read_dir(&folder).expect("read").flatten();
                let asked = files.find(|file| file.path().extension() == Some(ASKED.as_ref()));
                if let Some(file) = asked {
                    fs::remove_file(file.path()).expect("remove");
                    break;
                }
                assert!(since.elapsed() < PATIENCE, "nobody asked");
                thread::yield_now();
            }
            assert_eq!(asks.join().expect("no panic"), Ok(None));
            assert!(since.elapsed() < PATIENCE / 2);
        });
        drop(mailbox);
    }
}
