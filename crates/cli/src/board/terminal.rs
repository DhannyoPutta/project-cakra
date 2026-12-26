//! The terminal of a project: a shell of the user, started in the folder of the project. It
//! can do everything that the user can, so it is only there with `cakrawala board --terminal`.
//!
//! A shell belongs to the project and not to a page. It goes on when no page looks, and each
//! page first gets what it said last.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;

use axum::http::StatusCode;
use serde::Deserialize;
use tokio::sync::watch;

use super::calls::No;
use super::session::{conflict, lock};
use crate::show::plain;
#[cfg(unix)]
use unix as system;
#[cfg(windows)]
use windows as system;

/// So much of what a shell said is kept for a page that comes later, in bytes.
const KEPT: usize = 512 * 1024;

/// How much a page gets at once.
const PIECE: usize = 64 * 1024;

/// How many times someone can type before the shell has read any of it.
const WAITING: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    columns: u16,
    rows: u16,
}

impl Size {
    /// A program can ask for memory for each place on the screen.
    fn checked(self) -> Result<Self, No> {
        let is_good = (1..=1000).contains(&self.columns) && (1..=1000).contains(&self.rows);
        let odd = || {
            let message = "a terminal cannot have this size".to_owned();
            No(StatusCode::BAD_REQUEST, "bad_question", message)
        };
        is_good.then_some(self).ok_or_else(odd)
    }
}

pub struct Terminal {
    /// Nothing if the board was started without terminals.
    folder: Option<PathBuf>,
    now: Mutex<Now>,
    /// Says that a shell said something, or that there is a new one.
    news: watch::Sender<()>,
}

#[derive(Default)]
struct Now {
    shell: Option<Arc<Shell>>,
    /// How many there ever were.
    count: u32,
    /// Then none starts any more.
    is_over: bool,
}

struct Shell {
    number: u32,
    said: Mutex<Said>,
    keys: SyncSender<Vec<u8>>,
    screen: system::Screen,
}

/// The end of what a shell said.
#[derive(Default)]
struct Said {
    bytes: VecDeque<u8>,
    /// How many there ever were.
    count: u64,
    is_over: bool,
}

impl Said {
    fn add(&mut self, bytes: &[u8], kept: usize) {
        self.count += bytes.len() as u64;
        self.bytes.extend(bytes);
        if self.bytes.len() <= kept {
            return;
        }
        // From the start of a line, so it does not begin inside of a colour or a letter.
        let over = self.bytes.len() - kept;
        let rest = self.bytes.iter().skip(over);
        let line = rest.take(kept / 2).position(|byte| *byte == b'\n');
        self.bytes.drain(..over + line.map_or(0, |line| line + 1));
    }

    /// What was said after the first `from` bytes. If that is not there any more, everything
    /// that is there, and then the second one is true.
    fn after(&self, from: Option<u64>, most: usize) -> (Vec<u8>, bool) {
        let first = self.count - self.bytes.len() as u64;
        let from = from.filter(|from| (first..=self.count).contains(from));
        let skipped = usize::try_from(from.unwrap_or(first) - first).unwrap_or_default();
        let bytes = self.bytes.iter().skip(skipped).take(most);
        (bytes.copied().collect(), from.is_none())
    }
}

/// How far a page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Place {
    pub shell: u32,
    pub from: u64,
}

/// What a page has not heard yet.
#[derive(Debug, PartialEq, Eq)]
pub struct Heard {
    /// Where it is after this.
    pub place: Place,
    pub bytes: Vec<u8>,
    /// Whether it has to forget what it shows.
    pub is_start: bool,
    /// Whether the shell has ended and this was the last of it.
    pub is_over: bool,
}

impl Terminal {
    /// `folder` is where its shell starts. Nothing if there may be none.
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            now: Mutex::default(),
            news: watch::Sender::new(()),
        }
    }

    /// Starts a shell, if none is there, and says whether it did. If there is one, it only gets
    /// this size.
    pub fn open(self: &Arc<Self>, size: Size) -> Result<bool, No> {
        let size = size.checked()?;
        let folder = self.folder.as_ref().ok_or_else(off)?;
        let mut now = lock(&self.now);
        if now.is_over {
            return Err(conflict("over", "the board is about to end"));
        }
        if let Some(shell) = now.shell.as_ref().filter(|shell| shell.is_alive()) {
            return shell.resize(size).map(|()| false);
        }
        let started = system::start(folder, size);
        let (screen, output, input) = started.map_err(|error| {
            let message = format!("could not start your shell: {error}");
            conflict("trouble", plain(&message))
        })?;
        now.count += 1;
        let (keys, typed) = sync_channel::<Vec<u8>>(WAITING);
        let shell = Arc::new(Shell {
            number: now.count,
            said: Mutex::default(),
            keys,
            screen,
        });
        now.shell = Some(Arc::clone(&shell));
        drop(now);
        // A program that does not read makes this one wait, and nobody else.
        thread::spawn(move || {
            let mut input = input;
            for keys in typed {
                if input.write_all(&keys).is_err() {
                    break;
                }
            }
        });
        let terminal = Arc::clone(self);
        let reader = Arc::clone(&shell);
        let read = thread::spawn(move || terminal.read(&reader, output));
        let terminal = Arc::clone(self);
        thread::spawn(move || {
            shell.screen.wait();
            // What it started ends with it (D38), also programs with a window of their own.
            shell.screen.end();
            system::until_read(read);
            lock(&shell.said).is_over = true;
            terminal.news.send_replace(());
        });
        self.news.send_replace(());
        Ok(true)
    }

    fn read(&self, shell: &Shell, mut output: impl Read) {
        let mut piece = vec![0; PIECE];
        loop {
            match output.read(&mut piece) {
                Ok(0) => return,
                Ok(length) => lock(&shell.said).add(&piece[..length], KEPT),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                // On Linux, the end is an error.
                Err(_) => return,
            }
            self.news.send_replace(());
        }
    }

    /// What someone typed.
    pub fn type_in(&self, text: &str) -> Result<(), No> {
        let shell = self.shell()?;
        shell
            .keys
            .try_send(text.as_bytes().to_vec())
            .map_err(|error| match error {
                TrySendError::Full(_) => conflict(
                    "busy",
                    "The program in the terminal does not read what you type.",
                ),
                TrySendError::Disconnected(_) => ended(),
            })
    }

    pub fn resize(&self, size: Size) -> Result<(), No> {
        self.shell()?.resize(size.checked()?)
    }

    /// The one that is there and has not ended.
    fn shell(&self) -> Result<Arc<Shell>, No> {
        if self.folder.is_none() {
            return Err(off());
        }
        let shell = lock(&self.now).shell.clone();
        shell.filter(|shell| shell.is_alive()).ok_or_else(ended)
    }

    pub fn listen(&self) -> Result<watch::Receiver<()>, No> {
        match self.folder {
            Some(_) => Ok(self.news.subscribe()),
            None => Err(off()),
        }
    }

    /// What a page that is at `place` has not heard yet, if there is something.
    pub fn after(&self, place: Option<Place>, knows_end: bool) -> Option<Heard> {
        let shell = lock(&self.now).shell.clone()?;
        let place = place.filter(|place| place.shell == shell.number);
        let said = lock(&shell.said);
        let (bytes, is_start) = said.after(place.map(|place| place.from), PIECE);
        let first = said.count - said.bytes.len() as u64;
        let from = match place {
            Some(place) if !is_start => place.from,
            _ => first,
        };
        let from = from + bytes.len() as u64;
        let is_over = said.is_over && from == said.count;
        let is_news = is_start || !bytes.is_empty() || is_over && !knows_end;
        is_news.then_some(Heard {
            place: Place {
                shell: shell.number,
                from,
            },
            bytes,
            is_start,
            is_over,
        })
    }

    /// Makes sure that no shell is there and none can start, unless there is one.
    pub fn end_if_idle(&self) -> bool {
        let mut now = lock(&self.now);
        let is_idle = now.shell.as_ref().is_none_or(|shell| !shell.is_alive());
        now.is_over |= is_idle;
        is_idle
    }

    /// Ends the shell with everything that it started.
    pub fn end(&self) {
        let shell = {
            let mut now = lock(&self.now);
            now.is_over = true;
            now.shell.clone()
        };
        if let Some(shell) = shell {
            shell.screen.end();
        }
    }
}

impl Shell {
    fn is_alive(&self) -> bool {
        !lock(&self.said).is_over
    }

    fn resize(&self, size: Size) -> Result<(), No> {
        self.screen
            .resize(size)
            .map_err(|error| conflict("trouble", plain(&error.to_string())))
    }
}

fn off() -> No {
    let message = "The terminal is switched off. Start the board with `cakrawala board --terminal` to have it.";
    conflict("off", message)
}

fn ended() -> No {
    conflict("ended", "The shell has ended.")
}

/// Folders with programs, and last the one with this program, so that `cakrawala` can be
/// typed also if it is not installed.
fn searched() -> Option<std::ffi::OsString> {
    let own = std::env::current_exe().ok()?;
    let before = std::env::var_os("PATH").unwrap_or_default();
    let own: &Path = own.parent()?;
    std::env::join_paths(std::env::split_paths(&before).chain([own.to_owned()])).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_end_is_kept_and_it_begins_with_a_line() {
        let mut said = Said::default();
        for number in 0..100 {
            said.add(format!("line {number}\n").as_bytes(), 40);
        }
        let (bytes, is_start) = said.after(None, 1000);
        assert_eq!(
            String::from_utf8(bytes).expect("text"),
            "line 95\nline 96\nline 97\nline 98\nline 99\n"
        );
        assert!(is_start);
        // One very long line has no better place.
        said.add(&[b'x'; 100], 40);
        assert_eq!(said.bytes.len(), 40);
    }

    #[test]
    fn a_page_goes_on_where_it_was_or_starts_again() {
        let mut said = Said::default();
        said.add(b"one\ntwo\n", 100);
        assert_eq!(said.after(Some(4), 100), (b"two\n".to_vec(), false));
        assert_eq!(said.after(Some(4), 2), (b"tw".to_vec(), false));
        assert_eq!(said.after(Some(8), 100), (Vec::new(), false));
        // More than there ever was, or not there any more.
        assert_eq!(said.after(Some(9), 100), (b"one\ntwo\n".to_vec(), true));
        said.add(b"three\n", 8);
        assert_eq!(said.after(Some(4), 100), (b"three\n".to_vec(), true));
    }

    #[test]
    fn without_the_switch_there_is_no_terminal() {
        let terminal = Arc::new(Terminal::new(None));
        let size = Size {
            columns: 80,
            rows: 24,
        };
        for no in [
            terminal.open(size).map(drop),
            terminal.type_in("x"),
            terminal.resize(size),
            terminal.listen().map(drop),
        ] {
            assert_eq!(no.expect_err("a no").1, "off");
        }
        assert!(terminal.after(None, false).is_none());
    }

    #[test]
    fn odd_sizes_are_refused() {
        for (columns, rows) in [(0, 1), (1, 0), (1001, 1), (1, u16::MAX)] {
            assert!(Size { columns, rows }.checked().is_err());
        }
    }
}
