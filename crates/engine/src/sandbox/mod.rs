//! What a program may do, and how to start it so that it cannot do more.
//!
//! Cakrawala starts itself again. That small process locks itself in and then
//! turns into the program. Linux passes the lock on to everything the program
//! starts, and nobody inside can take it off. Only Linux has this so far.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allowed {
    /// Files and folders. Programs in them can also be started.
    pub read: Vec<PathBuf>,
    /// Folders in which only the names of files can be seen.
    pub list: Vec<PathBuf>,
    /// Folders for results. Reading them is allowed too, but not putting a link
    /// there, because somebody outside could follow it.
    pub write: Vec<PathBuf>,
    /// Folders for temporary files. Nobody outside may trust what is in them.
    pub temporary: Vec<PathBuf>,
    /// The internet and everything else that the computer can reach, also other
    /// programs on this computer.
    pub network: bool,
    /// The graphics card.
    pub gpu: bool,
}

impl Allowed {
    /// Every path, with the word for it.
    fn paths(&self) -> impl Iterator<Item = (&'static str, &PathBuf)> {
        let all = [
            ("--read", &self.read),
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

    /// The program to start instead of this one, and its arguments.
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

/// What the helper is told.
#[derive(Debug, Default, PartialEq, Eq)]
struct Order {
    allowed: Allowed,
    signals: bool,
    view: bool,
    /// With its arguments.
    program: Vec<OsString>,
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
                Some("--list") => order.allowed.list.push(path()?),
                Some("--write") => order.allowed.write.push(path()?),
                Some("--temporary") => order.allowed.temporary.push(path()?),
                Some("--network") => order.allowed.network = true,
                Some("--gpu") => order.allowed.gpu = true,
                Some("--signals") => order.signals = true,
                Some("--view") => order.view = true,
                Some("--") => {
                    order.program = words.collect();
                    return Ok(order);
                }
                _ => return Err(format!("`{}` is not known", word.display())),
            }
        }
        Err("there is no program to start".to_owned())
    }
}

/// The helper's side. Only comes back if the program was not started.
pub fn main(words: Vec<OsString>) -> ExitCode {
    let Err(message) = Order::parse(words).and_then(|order| become_program(&order));
    eprintln!("not started: {message}");
    // What shells say about a program that cannot be started.
    ExitCode::from(126)
}

#[cfg(target_os = "linux")]
use linux::become_program;

#[cfg(not(target_os = "linux"))]
fn become_program(_: &Order) -> Result<std::convert::Infallible, String> {
    Err("only Linux has a sandbox so far".to_owned())
}
