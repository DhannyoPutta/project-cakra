//! A shell on Linux and macOS.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cakrawala_engine::starting;
use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use pty_process::blocking::{Command, Pty, open};

use super::{Size, searched};
use crate::board::session::lock;

/// How long programs may tidy up before they are ended without asking.
const PATIENCE: Duration = Duration::from_secs(1);
const PAUSE: Duration = Duration::from_millis(20);

/// A terminal without a window.
pub struct Screen {
    pty: Arc<Pty>,
    shell: Mutex<Option<std::process::Child>>,
    /// Its number is the one of its session too, and all that it starts is in that.
    session: i32,
    /// Then the number can belong to another program, so nothing is told to it any more.
    has_ended: Mutex<bool>,
}

pub struct End(Arc<Pty>);

impl Read for End {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(bytes)
    }
}

impl Write for End {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self.0).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

pub fn start(folder: &Path, size: Size) -> io::Result<(Screen, End, End)> {
    starting::one(|| start_one(folder, size))
}

fn start_one(folder: &Path, size: Size) -> io::Result<(Screen, End, End)> {
    let (pty, inside) = open().map_err(io::Error::other)?;
    let of = |size: Size| pty_process::Size::new(size.rows, size.columns);
    pty.resize(of(size)).map_err(io::Error::other)?;
    let mut command = Command::new(own_shell())
        .current_dir(folder)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor");
    // They are about the terminal that the board was started in.
    for other in ["COLUMNS", "LINES", "TERM_PROGRAM", "TERM_PROGRAM_VERSION"] {
        command = command.env_remove(other);
    }
    if let Some(folders) = searched() {
        command = command.env("PATH", folders);
    }
    // As the terminals of macOS do it, because much is only set up there for such a shell.
    if cfg!(target_os = "macos") {
        command = command.arg("-l");
    }
    let shell = command.spawn(inside).map_err(io::Error::other)?;
    let pty = Arc::new(pty);
    let ends = (End(Arc::clone(&pty)), End(Arc::clone(&pty)));
    let screen = Screen {
        pty,
        session: shell.id().try_into().map_err(io::Error::other)?,
        shell: Mutex::new(Some(shell)),
        has_ended: Mutex::default(),
    };
    Ok((screen, ends.0, ends.1))
}

/// The one that the user chose for all terminals.
fn own_shell() -> PathBuf {
    let own = std::env::var_os("SHELL").map(PathBuf::from);
    let own = own.filter(|shell| shell.is_absolute() && shell.is_file());
    own.unwrap_or_else(|| "/bin/sh".into())
}

impl Screen {
    pub fn resize(&self, size: Size) -> io::Result<()> {
        let size = pty_process::Size::new(size.rows, size.columns);
        self.pty.resize(size).map_err(io::Error::other)
    }

    /// Until the shell itself has ended.
    pub fn wait(&self) {
        // Its number stays taken until then, so it cannot belong to another program.
        while let Some(shell) = &mut *lock(&self.shell)
            && matches!(shell.try_wait(), Ok(None))
        {
            thread::sleep(PAUSE);
        }
    }

    /// Whether something that was started in it still runs, and not only the shell itself.
    pub fn is_busy(&self) -> bool {
        // Until all of it has ended, the number belongs to this one.
        let has_ended = lock(&self.has_ended);
        !*has_ended && members(self.session).iter().any(|id| *id != self.session)
    }

    /// Ends all that was started in it. What was started with `setsid` is on its own, as in
    /// every terminal.
    pub fn end(&self) {
        let mut has_ended = lock(&self.has_ended);
        if !*has_ended {
            self.end_all();
            *has_ended = true;
        }
    }

    fn end_all(&self) {
        let tell = |signal| {
            for program in members(self.session) {
                let _ = kill(Pid::from_raw(program), signal);
            }
        };
        tell(Signal::SIGHUP);
        // One that was paused has to hear it.
        tell(Signal::SIGCONT);
        let since = Instant::now();
        while since.elapsed() < PATIENCE {
            if members(self.session).is_empty() {
                return;
            }
            thread::sleep(PAUSE);
        }
        tell(Signal::SIGKILL);
    }
}

/// What it said before its end. A program on its own can still hold the terminal, so not for
/// ever.
pub fn until_read(read: JoinHandle<()>) {
    let since = Instant::now();
    while !read.is_finished() && since.elapsed() < PATIENCE {
        thread::sleep(PAUSE);
    }
}

/// All programs of a session that have not ended.
#[cfg(target_os = "linux")]
fn members(session: i32) -> Vec<i32> {
    let programs = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let is_in = |id: &i32| {
        let stat = std::fs::read_to_string(format!("/proc/{id}/stat")).unwrap_or_default();
        // The name comes first, in brackets, and can have anything in it.
        let rest = stat.rsplit_once(") ").map_or("", |(_, rest)| rest);
        let mut fields = rest.split(' ');
        let has_ended = fields.next() == Some("Z");
        !has_ended && fields.nth(2).and_then(|id| id.parse().ok()) == Some(session)
    };
    let ids = programs.filter_map(|program| program.file_name().to_str()?.parse().ok());
    ids.filter(is_in).collect()
}

/// All programs of a session.
#[cfg(not(target_os = "linux"))]
fn members(session: i32) -> Vec<i32> {
    let mut all = std::process::Command::new("/bin/ps");
    let said = starting::output(all.args(["-axo", "pid="]));
    let said = said.map(|said| said.stdout).unwrap_or_default();
    let said = String::from_utf8_lossy(&said);
    let ids = said.lines().filter_map(|line| line.trim().parse().ok());
    let session = Pid::from_raw(session);
    let is_in = |id: &i32| nix::unistd::getsid(Some(Pid::from_raw(*id))) == Ok(session);
    ids.filter(is_in).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The system gives the number of a session to another one after its end.
    #[test]
    fn a_shell_that_has_ended_is_left_alone() {
        let folder = std::env::temp_dir();
        let size = Size {
            columns: 80,
            rows: 24,
        };
        // On macOS a shell can only end when somebody has read what it said.
        let shell = || {
            let (screen, mut output, keys) = start(&folder, size).expect("a shell");
            thread::spawn(move || io::copy(&mut output, &mut io::sink()));
            (screen, keys)
        };
        let (mut first, mut keys) = shell();
        let (other, _other_keys) = shell();
        keys.write_all(b"exit\r").expect("write");
        first.wait();
        first.end();
        first.session = other.session;
        first.end();
        assert!(!members(other.session).is_empty());
        other.end();
        assert!(members(other.session).is_empty());
    }
}
