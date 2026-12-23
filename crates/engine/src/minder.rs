//! Ends the programs of steps when Cakrawala itself is gone, for example after
//! a crash. A small process of our own waits for that. On Windows the system
//! does this for us.

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::{Mutex, MutexGuard};

/// There can be only one, because every program that is started needs it.
static MINDER: Mutex<Minder> = Mutex::new(Minder {
    program: None,
    child: None,
});

struct Minder {
    program: Option<PathBuf>,
    /// Started together with the first program.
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

/// A process group that has to end when we do. It is forgotten when this is
/// dropped.
pub(crate) struct Minded(u32);

pub(crate) fn mind(group: u32) -> Minded {
    if cfg!(unix) {
        tell('+', group);
    }
    Minded(group)
}

impl Drop for Minded {
    fn drop(&mut self) {
        if cfg!(unix) {
            tell('-', self.0);
        }
    }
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
    command.spawn()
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
    #[cfg(unix)]
    for group in groups {
        let group = nix::unistd::Pid::from_raw(group);
        let _ = nix::sys::signal::killpg(group, nix::sys::signal::Signal::SIGKILL);
    }
    ExitCode::SUCCESS
}
