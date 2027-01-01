//! Ends the programs of steps when Cakrawala itself is gone, for example after
//! a crash. A small process of our own waits for that. On Windows the system
//! does this for us.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use crate::starting;

/// How long to wait for processes that were ended. One can hang in the system, for
/// example on a network disk, or have nobody who asks how it ended.
const PATIENCE: Duration = Duration::from_secs(1);

/// There can be only one, because every program that is started needs it.
static MINDER: Mutex<Minder> = Mutex::new(Minder {
    program: None,
    child: None,
});

struct Minder {
    program: Option<PathBuf>,
    /// Started together with the first group.
    child: Option<Child>,
}

/// Turns this on. `program minder` must call `main`.
pub fn use_program(program: PathBuf) {
    lock().program = Some(program);
}

fn lock() -> MutexGuard<'static, Minder> {
    MINDER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A process group for one program and everything it starts. All of it ends when
/// this is dropped, and also when Cakrawala is gone. Windows has something of its
/// own for that, so there it does nothing.
///
/// The group exists before the program does. The other way around, nobody would
/// end a program that starts just before we are gone.
pub(crate) struct Group {
    /// A shell that waits and does nothing, because a group needs a member. It
    /// ends by itself when we are gone. Then no program can join any more.
    holder: Option<Child>,
    /// Some programs, such as `timeout`, leave for a group of their own. Its
    /// number is always the one of the program.
    program: Option<u32>,
    /// The numbers of both, once they were ended.
    ended: Vec<u32>,
}

impl Group {
    pub fn new() -> io::Result<Self> {
        if !cfg!(unix) {
            return Ok(Self {
                holder: None,
                program: None,
                ended: Vec::new(),
            });
        }
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "read -r line"])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        alone(&mut command);
        let holder = starting::one(|| command.spawn())
            .map_err(|error| io::Error::new(error.kind(), format!("/bin/sh: {error}")))?;
        tell('+', holder.id());
        Ok(Self {
            holder: Some(holder),
            program: None,
            ended: Vec::new(),
        })
    }

    /// Makes a program start inside the group.
    pub fn add(&self, command: &mut Command) {
        #[cfg(unix)]
        if let Some(holder) = &self.holder {
            let group = holder.id().cast_signed();
            std::os::unix::process::CommandExt::process_group(command, group);
        }
        #[cfg(not(unix))]
        let _ = command;
    }

    /// The numbers of the groups that the program can be in. None on Windows.
    pub fn numbers(&self) -> Vec<u32> {
        let holder = self.holder.as_ref().map(Child::id);
        holder.into_iter().chain(self.program).collect()
    }

    /// Has to come right after the start of the program.
    pub fn started(&mut self, program: u32) {
        if self.holder.is_some() {
            tell('+', program);
            self.program = Some(program);
        }
    }
}

impl Group {
    /// Ends all of it. The program itself must be asked how it ended before
    /// `wait_until_gone`.
    pub fn end(&mut self) {
        let Some(mut holder) = self.holder.take() else {
            return;
        };
        self.ended
            .extend([holder.id()].into_iter().chain(self.program));
        for group in &self.ended {
            end(group.cast_signed());
            // Before `wait`, because the system can use the number again after
            // it.
            tell('-', *group);
        }
        let _ = holder.wait();
    }

    /// After `end`, a process can still finish what it is just writing.
    pub fn wait_until_gone(&self) {
        let deadline = Instant::now() + PATIENCE;
        for group in &self.ended {
            while is_there(group.cast_signed()) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.end();
    }
}

/// Whether a group has any processes. Only asks.
fn is_there(group: i32) -> bool {
    #[cfg(unix)]
    {
        nix::sys::signal::killpg(nix::unistd::Pid::from_raw(group), None).is_ok()
    }
    #[cfg(not(unix))]
    {
        let _ = group;
        false
    }
}

fn end(group: i32) {
    tell_all(group, true);
}

/// Nothing in this group goes on after that, until it is ended.
pub(crate) fn freeze(group: u32) {
    tell_all(group.cast_signed(), false);
}

fn tell_all(group: i32, ends: bool) {
    #[cfg(unix)]
    {
        use nix::sys::signal::{Signal, killpg};
        let signal = match ends {
            true => Signal::SIGKILL,
            false => Signal::SIGSTOP,
        };
        let _ = killpg(nix::unistd::Pid::from_raw(group), signal);
    }
    #[cfg(not(unix))]
    let _ = (group, ends);
}

/// Without a minder everything still works, so nothing here is an error.
fn tell(sign: char, group: u32) {
    let mut minder = lock();
    if minder.child.is_none()
        && let Some(program) = &minder.program
    {
        minder.child = start(program).ok();
    }
    let input = minder.child.as_mut().and_then(|child| child.stdin.as_mut());
    if let Some(input) = input {
        let _ = input.write_all(format!("{sign}{group}\n").as_bytes());
    }
}

fn start(program: &PathBuf) -> io::Result<Child> {
    let mut command = Command::new(program);
    command
        .arg("minder")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    alone(&mut command);
    starting::one(|| command.spawn())
}

/// Keeps Ctrl-C in the terminal away from a process. We stop it ourselves.
pub(crate) fn alone(command: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, NEW_GROUP);
    #[cfg(not(any(unix, windows)))]
    let _ = command;
}

/// `CREATE_NEW_PROCESS_GROUP`
#[cfg(windows)]
pub(crate) const NEW_GROUP: u32 = 0x200;

/// The minder's side. Its input closes when Cakrawala ends, however that was.
pub fn main() -> ExitCode {
    let mut groups = Vec::new();
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let Some((sign, group)) = line.split_at_checked(1) else {
            continue;
        };
        let Ok(group) = group.parse::<i32>() else {
            continue;
        };
        groups.retain(|found| *found != group);
        // 0 and 1 have a special meaning.
        if sign == "+" && group > 1 {
            groups.push(group);
        }
    }
    groups.into_iter().for_each(end);
    ExitCode::SUCCESS
}
