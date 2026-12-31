//! The terminal of a project: a shell of the user, started in the folder of the project. It
//! can do everything that the user can, so it is only there with `cakrawala board --terminal`,
//! or if the user switched it on in an app.
//!
//! A shell belongs to the project and not to a page. It goes on when no page looks, and each
//! page first gets what it said last.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::collections::VecDeque;
use std::ffi::OsString;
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

/// A size for the shell with this number.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewSize {
    shell: u32,
    columns: u16,
    rows: u16,
}

pub struct Terminal {
    folder: PathBuf,
    now: Mutex<Now>,
    /// Says that a shell said something, or that there is a new one.
    news: watch::Sender<()>,
}

#[derive(Default)]
struct Now {
    /// Whether the user wants one. Without that, no call does anything.
    is_on: bool,
    shell: Option<Arc<Shell>>,
    /// How many there ever were.
    count: u32,
    /// Then none starts any more.
    is_over: bool,
    /// How many pages listen.
    pages: u32,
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
    /// How many of them were told to a page as new, or are too old for that. Programs ask the
    /// terminal things, and a page answers what is new. The shell would take a second or a
    /// late answer for something typed.
    told: u64,
    /// Whether a page ever listened. The one that started the shell comes a moment later.
    was_heard: bool,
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
    /// that is there.
    fn after(&mut self, from: Option<u64>, most: usize) -> Piece {
        self.was_heard = true;
        let first = self.count - self.bytes.len() as u64;
        let place = from.filter(|from| (first..=self.count).contains(from));
        let from = place.unwrap_or(first);
        let is_past = from < self.told;
        // Nothing is half old and half new.
        let most = match is_past {
            true => usize::try_from(self.told - from).map_or(most, |old| old.min(most)),
            false => most,
        };
        let skipped = usize::try_from(from - first).unwrap_or_default();
        let bytes: Vec<u8> = self
            .bytes
            .iter()
            .skip(skipped)
            .take(most)
            .copied()
            .collect();
        self.told = self.told.max(from + bytes.len() as u64);
        Piece {
            from,
            bytes,
            is_start: place.is_none(),
            is_past,
        }
    }

    /// So nobody can answer in time.
    fn nobody_listens(&mut self) {
        if self.was_heard {
            self.told = self.count;
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Piece {
    from: u64,
    bytes: Vec<u8>,
    is_start: bool,
    is_past: bool,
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
    /// Whether it was told to a page before, or is old. Then nobody answers what programs ask
    /// in it.
    pub is_past: bool,
    /// Whether the shell has ended and this was the last of it.
    pub is_over: bool,
}

impl Terminal {
    /// `folder` is where its shell starts.
    pub fn new(folder: PathBuf, is_on: bool) -> Self {
        let now = Now {
            is_on,
            ..Now::default()
        };
        Self {
            folder,
            now: Mutex::new(now),
            news: watch::Sender::new(()),
        }
    }

    /// Switches it on, or off with everything that runs in it.
    pub fn switch(&self, is_on: bool) {
        let shell = {
            let mut now = lock(&self.now);
            now.is_on = is_on;
            // It can need a moment to end, and must not be there any more if somebody switches
            // the terminal on again meanwhile.
            now.shell.take_if(|_| !is_on)
        };
        if let Some(shell) = shell {
            shell.screen.end();
        }
    }

    fn is_on(&self) -> bool {
        lock(&self.now).is_on
    }

    /// Starts a shell, if none is there, and says which one is there now and whether it is new.
    /// If there is one, it only gets this size.
    pub fn open(self: &Arc<Self>, size: Size) -> Result<(u32, bool), No> {
        let size = size.checked()?;
        let mut now = lock(&self.now);
        if !now.is_on {
            return Err(off());
        }
        if now.is_over {
            return Err(conflict("over", "the board is about to end"));
        }
        if let Some(shell) = now.shell.as_ref().filter(|shell| shell.is_alive()) {
            return shell.resize(size).map(|()| (shell.number, false));
        }
        let started = system::start(&self.folder, size);
        let (screen, output, input) = started.map_err(|error| {
            let message = format!("could not start your shell: {error}");
            conflict("trouble", plain(&message))
        })?;
        now.count += 1;
        let number = now.count;
        let (keys, typed) = sync_channel::<Vec<u8>>(WAITING);
        let shell = Arc::new(Shell {
            number,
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
        Ok((number, true))
    }

    fn read(&self, shell: &Shell, mut output: impl Read) {
        let mut piece = vec![0; PIECE];
        loop {
            match output.read(&mut piece) {
                Ok(0) => return,
                Ok(length) => {
                    let has_page = lock(&self.now).pages > 0;
                    let mut said = lock(&shell.said);
                    said.add(&piece[..length], KEPT);
                    if !has_page {
                        said.nobody_listens();
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                // On Linux, the end is an error.
                Err(_) => return,
            }
            self.news.send_replace(());
        }
    }

    /// What someone typed for the shell with this number.
    pub fn type_in(&self, number: u32, text: &str) -> Result<(), No> {
        let shell = self.shell(number)?;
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

    pub fn resize(&self, size: NewSize) -> Result<(), No> {
        let NewSize {
            shell,
            columns,
            rows,
        } = size;
        self.shell(shell)?.resize(Size { columns, rows }.checked()?)
    }

    /// The one with this number, if it has not ended. Another page can have started a new one,
    /// and what was typed for the old one could mean something else there.
    fn shell(&self, number: u32) -> Result<Arc<Shell>, No> {
        if !self.is_on() {
            return Err(off());
        }
        let shell = lock(&self.now).shell.clone();
        let shell = shell.filter(|shell| shell.is_alive()).ok_or_else(ended)?;
        match shell.number == number {
            true => Ok(shell),
            false => Err(conflict(
                "another",
                "A new shell was started here in the meantime, so this was not typed.",
            )),
        }
    }

    /// For a page that is at `place`.
    pub fn listen(self: &Arc<Self>, place: Option<Place>) -> Result<Page, No> {
        if !self.is_on() {
            return Err(off());
        }
        lock(&self.now).pages += 1;
        Ok(Page {
            terminal: Arc::clone(self),
            news: self.news.subscribe(),
            place,
            knows_end: false,
        })
    }

    /// What a page that is at `place` has not heard yet, if there is something.
    fn after(&self, place: Option<Place>, knows_end: bool) -> Option<Heard> {
        let shell = lock(&self.now).shell.clone()?;
        let place = place.filter(|place| place.shell == shell.number);
        let mut said = lock(&shell.said);
        let Piece {
            from,
            bytes,
            is_start,
            is_past,
        } = said.after(place.map(|place| place.from), PIECE);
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
            is_past,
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

    /// Whether a program runs in it that would end with the core. The shell itself is none.
    pub fn is_busy(&self) -> bool {
        // Not with the lock, because looking takes a moment.
        let shell = lock(&self.now).shell.clone();
        shell.is_some_and(|shell| shell.is_alive() && shell.screen.is_busy())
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

/// Someone who listens.
pub struct Page {
    terminal: Arc<Terminal>,
    news: watch::Receiver<()>,
    place: Option<Place>,
    knows_end: bool,
}

impl Page {
    /// Waits for something that it has not heard yet.
    pub async fn next(&mut self) -> Option<Heard> {
        loop {
            // From here on, more of it is noticed.
            self.news.borrow_and_update();
            if let Some(heard) = self.terminal.after(self.place, self.knows_end) {
                self.place = Some(heard.place);
                self.knows_end = heard.is_over;
                return Some(heard);
            }
            self.news.changed().await.ok()?;
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let mut now = lock(&self.terminal.now);
        now.pages -= 1;
        if now.pages == 0
            && let Some(shell) = &now.shell
        {
            lock(&shell.said).nobody_listens();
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
    let message = "The terminal is switched off. Switch it on in the settings of the app, or start the board with `cakrawala board --terminal`.";
    conflict("off", message)
}

fn ended() -> No {
    conflict("ended", "The shell has ended.")
}

/// Folders with programs, and last the one with this program, so that `cakrawala` can be
/// typed also if it is not installed.
fn searched() -> Option<OsString> {
    let own = std::env::current_exe().ok()?;
    with(std::env::var_os("PATH"), own.parent()?)
}

fn with(before: Option<OsString>, own: &Path) -> Option<OsString> {
    // An empty text would mean the folder where the shell is, so that of the project.
    let before = before.filter(|before| !before.is_empty());
    let before = before.iter().flat_map(std::env::split_paths);
    std::env::join_paths(before.chain([own.to_owned()])).ok()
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
        let piece = said.after(None, 1000);
        assert_eq!(
            String::from_utf8(piece.bytes).expect("text"),
            "line 95\nline 96\nline 97\nline 98\nline 99\n"
        );
        assert!(piece.is_start);
        // One very long line has no better place.
        said.add(&[b'x'; 100], 40);
        assert_eq!(said.bytes.len(), 40);
    }

    #[test]
    fn a_page_goes_on_where_it_was_or_starts_again() {
        let mut said = Said::default();
        said.add(b"one\ntwo\n", 100);
        let after = |said: &mut Said, from, most| {
            let piece = said.after(Some(from), most);
            (piece.bytes, piece.is_start)
        };
        assert_eq!(after(&mut said, 4, 100), (b"two\n".to_vec(), false));
        assert_eq!(after(&mut said, 4, 2), (b"tw".to_vec(), false));
        assert_eq!(after(&mut said, 8, 100), (Vec::new(), false));
        // More than there ever was, or not there any more.
        assert_eq!(after(&mut said, 9, 100), (b"one\ntwo\n".to_vec(), true));
        said.add(b"three\n", 8);
        assert_eq!(after(&mut said, 4, 100), (b"three\n".to_vec(), true));
    }

    #[test]
    fn each_byte_is_new_once() {
        let mut said = Said::default();
        let after = |said: &mut Said, from| {
            let piece = said.after(from, 4);
            (piece.from, piece.bytes, piece.is_past)
        };
        said.add(b"abcdef", 100);
        // The page that started it is not there yet.
        said.nobody_listens();
        assert_eq!(after(&mut said, None), (0, b"abcd".to_vec(), false));
        // Another page.
        assert_eq!(after(&mut said, None), (0, b"abcd".to_vec(), true));
        assert_eq!(after(&mut said, Some(3)), (3, b"d".to_vec(), true));
        assert_eq!(after(&mut said, Some(4)), (4, b"ef".to_vec(), false));
        assert_eq!(after(&mut said, Some(4)), (4, b"ef".to_vec(), true));
        said.add(b"gh", 100);
        said.nobody_listens();
        assert_eq!(after(&mut said, Some(6)), (6, b"gh".to_vec(), true));
    }

    #[test]
    fn without_a_path_the_project_is_not_searched() {
        let own = Path::new("own");
        for before in [None, Some(OsString::new())] {
            assert_eq!(with(before, own), Some("own".into()));
        }
        let both = std::env::join_paths(["first", "own"]).expect("a path");
        assert_eq!(with(Some("first".into()), own), Some(both));
    }

    #[test]
    fn without_the_switch_there_is_no_terminal() {
        let terminal = Arc::new(Terminal::new(PathBuf::new(), false));
        let size = Size {
            columns: 80,
            rows: 24,
        };
        for no in [
            terminal.open(size).map(drop),
            terminal.type_in(1, "x"),
            terminal.resize(NewSize {
                shell: 1,
                columns: 80,
                rows: 24,
            }),
            terminal.listen(None).map(drop),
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
