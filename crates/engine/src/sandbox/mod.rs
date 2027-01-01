//! What a program may do, and how to start it so that it cannot do more.
//!
//! Cakrawala starts itself again. That small process locks itself in and then
//! turns into the program. Linux passes the lock on to everything the program
//! starts, and nobody inside can take it off. Only Linux has this so far, from
//! version 6.2 on.
//!
//! There are three walls. The first two are always there, or the program does not
//! start: a list of files (Landlock) and a list of refused requests, above all for
//! connections (seccomp). The third is a view of the computer in which other files
//! do not exist. Some systems do not allow that one.
//!
//! What stays open, even with all three:
//! - A program sees the names, arguments and number of open files of all running
//!   programs. A password typed as an argument is visible.
//! - It can make the user's other programs slower, and choose their processor cores.
//! - It can use all memory, fill the disk and start any number of programs.
//! - It reads the system's own folders, such as `/etc` and `/opt`.
//! - With `network` it also reaches programs on this computer, and can send away
//!   everything it may read.
//! - What it writes is not to be trusted.
//!
//! What only the third wall closes:
//! - The existence, size, rights and dates of the user's other files, and the notes
//!   on them (extended attributes). A program can see all of these, and change the
//!   rights and dates, but not read the files. That includes programs of the user in
//!   the system's folders, such as a conda in `/opt`.
//! - Memory that the user's other programs share in `/dev/shm`.
//!
//! Before Linux 6.12, a program can also stop the user's other programs, with or
//! without the third wall. `Walls::signals` says so.
//!
//! Unix sockets connect programs on one computer, and Docker listens on one, which
//! is as good as being root. Python's `forkserver` and PyTorch's loader need them.
//! They are allowed only with the third wall, and only if no socket of another
//! program is in an allowed folder at the start. One that appears there later, or
//! that belongs to a container, is not noticed. Neither is one whose folder got
//! another name since, because Linux only knows the old one. While any program has a
//! socket whose name does not start with `/`, they stay closed.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
#[cfg(target_os = "linux")]
use std::{fmt::Display, io};

use crate::starting;

#[cfg(target_os = "linux")]
mod calls;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod view;

/// What one program may do. Cakrawala decides this, never the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    Only(Allowed),
    /// No locks at all.
    Everything,
}

/// Everything that is not in here is refused, so an empty one allows nothing but
/// the installed programs of the system. Paths have to be complete and without
/// links in them, and must exist.
///
/// A path for less inside a folder for more would be worth nothing, so that is
/// refused: `read` and `list` inside `write`, and all three inside `temporary`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allowed {
    /// Files and folders. Programs in them can also be started.
    pub read: Vec<PathBuf>,
    /// Links and folders on the way to something else in here, by which a program
    /// knows it. They allow nothing by themselves.
    pub ways: Vec<PathBuf>,
    /// Folders in which only the names of files can be seen.
    pub list: Vec<PathBuf>,
    /// Folders for results. Reading them is allowed too, but not putting a link
    /// there, because somebody outside could follow it.
    pub write: Vec<PathBuf>,
    /// Folders for temporary files, also links and programs. Nobody outside may
    /// trust what is in them. Moving something to another folder fails like
    /// between two disks, so most programs copy it.
    ///
    /// In a view of its own, a program also finds the first one as `/tmp`, unless
    /// something else in there is allowed.
    pub temporary: Vec<PathBuf>,
    /// The internet and everything else that the computer can reach, also other
    /// programs on this computer.
    pub network: bool,
    /// The graphics card.
    pub gpu: bool,
    /// The most bytes in `/dev/shm`, in a view of its own. Linux allows no more than
    /// half of the memory of the computer anyway.
    pub shared_memory: Option<u64>,
}

impl Allowed {
    /// Every path, with the word for it.
    fn paths(&self) -> impl Iterator<Item = (&'static str, &PathBuf)> {
        let all = [
            ("--read", &self.read),
            ("--way", &self.ways),
            ("--list", &self.list),
            ("--write", &self.write),
            ("--temporary", &self.temporary),
        ];
        all.into_iter()
            .flat_map(|(word, paths)| paths.iter().map(move |path| (word, path)))
    }
}

/// What works on this computer besides the limits on files and connections,
/// which always work if there is a sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walls {
    /// Whether a program cannot stop the user's other programs either. Needs
    /// Linux 6.12.
    pub signals: bool,
    /// Whether a program can get its own view of the computer, in which other
    /// files do not exist, or why not.
    pub view: Result<(), String>,
}

/// Why there are no walls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// This computer has no sandbox.
    NotHere(String),
    /// Something went wrong while finding out. That says nothing about the
    /// computer, so nobody should go on without a sandbox because of it.
    Unclear(String),
}

impl Walls {
    /// Builds them once to find out, which takes a few milliseconds. `helper` is
    /// the same as for `Sandbox::new`.
    pub fn look(helper: &Path) -> Result<Self, Missing> {
        if !cfg!(target_os = "linux") {
            return Err(Missing::NotHere(ONLY_LINUX.to_owned()));
        }
        let mut why = String::new();
        for signals in [true, false] {
            let mut walls = Self {
                signals,
                view: Ok(()),
            };
            walls.view = walls.attempt(helper)?;
            if walls.view.is_ok() {
                return Ok(walls);
            }
            match walls.attempt(helper)? {
                Ok(()) => return Ok(walls),
                Err(error) => why = error,
            }
        }
        Err(Missing::NotHere(why))
    }

    /// Whether the helper can build exactly these, or why not.
    fn attempt(&self, helper: &Path) -> Result<Result<(), String>, Missing> {
        let mut words = vec!["sandbox".into(), "--".into()];
        words.extend(Order::words(&Allowed::default(), self));
        words.push("--try".into());
        let mut command = Command::new(helper);
        command.args(words);
        let done = starting::output(&mut command).map_err(|error| {
            Missing::Unclear(format!("could not start `{}`: {error}", helper.display()))
        })?;
        if done.status.success() && done.stdout.starts_with(BUILT.as_bytes()) {
            return Ok(Ok(()));
        }
        let message = String::from_utf8_lossy(&done.stderr);
        let message = message.trim();
        let known = message.strip_prefix(NOT_STARTED);
        match known.filter(|_| done.stdout.starts_with(CANNOT_BUILD.as_bytes())) {
            Some(message) => Ok(Err(message.to_owned())),
            None => {
                let message = format!("the sandbox ended with {}: {message}", done.status);
                Err(Missing::Unclear(message))
            }
        }
    }
}

/// Whether every program may read this anyway.
pub(crate) fn is_system(path: &Path) -> bool {
    SYSTEM.iter().any(|system| path.starts_with(system))
}

/// The system's own programs, libraries and settings, which every program needs
/// to start at all. What is missing is skipped.
const SYSTEM: &[&str] = &[
    "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/opt", "/etc",
];

/// Starts programs behind these walls.
#[derive(Debug, Clone)]
pub struct Sandbox {
    helper: PathBuf,
    walls: Walls,
}

impl Sandbox {
    /// `helper sandbox -- WORDS` must call `main` with the words. A wall that is
    /// promised here but cannot be built keeps programs from starting.
    pub fn new(helper: PathBuf, walls: Walls) -> Self {
        Self { helper, walls }
    }

    /// The program to start instead of this one, and its arguments. It keeps the
    /// number of its process, its folder, its environment, and its input and
    /// outputs, but no other open files.
    ///
    /// The environment also counts for the helper before it is locked in, so
    /// nothing in it may come from a project.
    pub fn start(
        &self,
        access: &Access,
        program: &Path,
        arguments: &[OsString],
    ) -> (PathBuf, Vec<OsString>) {
        let Access::Only(allowed) = access else {
            return (program.to_owned(), arguments.to_vec());
        };
        let mut words = vec!["sandbox".into(), "--".into()];
        words.extend(Order::words(allowed, &self.walls));
        words.extend(["--".into(), program.into()]);
        words.extend_from_slice(arguments);
        (self.helper.clone(), words)
    }
}

const ONLY_LINUX: &str = "only Linux has a sandbox so far";
const NOT_STARTED: &str = "not started: ";
/// What the helper prints when it only had to try.
const BUILT: &str = "built";
/// The same if this computer does not have such a wall. Without this word, something
/// else went wrong.
const CANNOT_BUILD: &str = "cannot build";

/// Why the helper did not start a program.
#[derive(Debug)]
struct Refusal {
    why: String,
    /// Whether this Linux does not know or permit what was needed. Trying again will
    /// not help then.
    is_for_good: bool,
}

impl Refusal {
    #[cfg(target_os = "linux")]
    fn new(what: impl Display, error: &io::Error) -> Self {
        Self {
            why: format!("{what}: {error}"),
            is_for_good: linux::is_unknown(error),
        }
    }

    /// Puts something in front of the reason.
    #[cfg(target_os = "linux")]
    fn about(self, what: &str) -> Self {
        Self {
            why: format!("{what}: {}", self.why),
            ..self
        }
    }
}

impl From<String> for Refusal {
    fn from(why: String) -> Self {
        Self {
            why,
            is_for_good: false,
        }
    }
}

/// What the helper is told.
#[derive(Debug, Default, PartialEq, Eq)]
struct Order {
    allowed: Allowed,
    signals: bool,
    view: bool,
    /// With its arguments. Without it, the helper only tries to lock itself in.
    program: Option<Vec<OsString>>,
}

impl Order {
    fn words(allowed: &Allowed, walls: &Walls) -> Vec<OsString> {
        let mut words = Vec::new();
        for (word, path) in allowed.paths() {
            words.extend([word.into(), path.into()]);
        }
        for (word, is_set) in [
            ("--network", allowed.network),
            ("--gpu", allowed.gpu),
            ("--signals", walls.signals),
            ("--view", walls.view.is_ok()),
        ] {
            if is_set {
                words.push(word.into());
            }
        }
        if let Some(bytes) = allowed.shared_memory {
            words.extend(["--shared-memory".into(), bytes.to_string().into()]);
        }
        words
    }

    /// Refuses everything it does not know. The word after `--read` is always a
    /// path, whatever it looks like.
    fn parse(words: Vec<OsString>) -> Result<Self, String> {
        let mut order = Self::default();
        let mut words = words.into_iter();
        while let Some(word) = words.next() {
            let mut path = || words.next().map(PathBuf::from).ok_or("a path is missing");
            match word.to_str() {
                Some("--read") => order.allowed.read.push(path()?),
                Some("--way") => order.allowed.ways.push(path()?),
                Some("--list") => order.allowed.list.push(path()?),
                Some("--write") => order.allowed.write.push(path()?),
                Some("--temporary") => order.allowed.temporary.push(path()?),
                Some("--network") => order.allowed.network = true,
                Some("--gpu") => order.allowed.gpu = true,
                Some("--shared-memory") => {
                    let bytes = words.next().and_then(|bytes| bytes.to_str()?.parse().ok());
                    order.allowed.shared_memory = Some(bytes.ok_or("a size is missing")?);
                }
                Some("--signals") => order.signals = true,
                Some("--view") => order.view = true,
                Some("--try") if words.len() == 0 => return Ok(order),
                Some("--") if words.len() > 0 => {
                    order.program = Some(words.collect());
                    return Ok(order);
                }
                _ => return Err(format!("`{}` is not known", word.display())),
            }
        }
        Err("there is no program to start".to_owned())
    }
}

/// The helper's side. It ends here only if there is no program, or if that was
/// not started.
pub fn main(words: Vec<OsString>) -> ExitCode {
    let mut only_tries = false;
    let done = Order::parse(words)
        .map_err(Refusal::from)
        .and_then(|order| {
            only_tries = order.program.is_none();
            let has_tmp = lock(&order)?;
            let program = order.program.as_deref();
            program.map_or(Ok(()), |program| Ok(become_program(program, has_tmp)?))
        });
    match done {
        Ok(()) => {
            println!("{BUILT}");
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            // Otherwise this would get into what the program prints.
            if only_tries && refusal.is_for_good {
                println!("{CANNOT_BUILD}");
            }
            eprintln!("{NOT_STARTED}{}", refusal.why);
            // What shells say about a program that cannot be started.
            ExitCode::from(126)
        }
    }
}

#[cfg(target_os = "linux")]
use linux::{become_program, lock};

#[cfg(not(target_os = "linux"))]
fn lock(_: &Order) -> Result<bool, Refusal> {
    Err(Refusal {
        why: ONLY_LINUX.to_owned(),
        is_for_good: true,
    })
}

#[cfg(not(target_os = "linux"))]
fn become_program(_: &[OsString], _: bool) -> Result<(), String> {
    Err(ONLY_LINUX.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_understands_what_it_is_told_and_nothing_else() {
        let allowed = Allowed {
            read: vec!["/a".into(), "--network".into()],
            ways: vec!["/c".into()],
            list: vec!["/b".into()],
            write: vec!["--".into()],
            temporary: vec!["/d e".into()],
            network: false,
            gpu: true,
            shared_memory: Some(5),
        };
        let walls = Walls {
            signals: true,
            view: Err("not here".to_owned()),
        };
        let mut words = Order::words(&allowed, &walls);
        words.extend(["--", "program", "--network"].map(Into::into));
        let order = Order {
            allowed,
            signals: true,
            view: false,
            program: Some(vec!["program".into(), "--network".into()]),
        };
        assert_eq!(Order::parse(words), Ok(order));

        for words in [
            &[][..],
            &["--"],
            &["--read"],
            &["--read", "/a"],
            &["--read", "--"],
            &["--everything", "--", "program"],
            &["--shared-memory", "--", "program"],
            &["program"],
            &["--try", "--", "program"],
        ] {
            let words = words.iter().map(Into::into).collect();
            assert!(Order::parse(words).is_err());
        }
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn there_is_no_sandbox_here() {
        let walls = Walls::look(Path::new("not started"));
        assert_eq!(walls, Err(Missing::NotHere(ONLY_LINUX.to_owned())));
        assert_eq!(main(vec!["--try".into()]), ExitCode::from(126));
    }
}
