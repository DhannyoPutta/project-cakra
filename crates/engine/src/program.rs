//! Starts a program, waits for it, and stops it with everything it started.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use process_wrap::std::{ChildWrapper, CommandWrap};

use crate::budget::Budget;
use crate::counter::Counter;
use crate::few;
use crate::hide::Secrets;
use crate::measure::SoFar;
use crate::minder::Group;
use crate::moved;
use crate::progress::{Eyes, Watch};
use crate::run::Failure;
use crate::together;
use crate::usage::{Family, Gauge, SEES_MEMORY, Usage};
use crate::uv_proxy;

/// The environment variables a command gets. Passwords and tokens that happen
/// to be set stay out, and a result cannot quietly depend on anything else.
const ENVIRONMENT: &[&str] = &[
    // To find programs, and for programs to find their own files.
    SEARCHED,
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    "TMPDIR",
    LIBRARIES,
    "DYLD_LIBRARY_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "CONDA_PREFIX",
    "VIRTUAL_ENV",
    "JAVA_HOME",
    // To reach the network from inside a company. A proxy address can hold a
    // password, but without it no step could download anything there. See `PROXY`.
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSL_CERT_DIR",
    "SSL_CERT_FILE",
    // Windows programs expect these.
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "TEMP",
    "TMP",
    "USERNAME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "PSMODULEPATH",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
];

/// Those of them that are of no use without the network. All but the last two can hold
/// a password.
const PROXY: &[&str] = &[
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "http_proxy",
    "https_proxy",
    "NO_PROXY",
    "no_proxy",
];

/// Folders with programs.
pub(crate) const SEARCHED: &str = "PATH";
/// Folders that Linux searches for the libraries of a program.
const LIBRARIES: &str = "LD_LIBRARY_PATH";

/// How many folders to look at the same time.
const LOOKS: usize = 8;

/// How often to look whether the program has finished or has to stop.
const PAUSE: Duration = Duration::from_millis(5);

/// How much of the end of a log to look at, and how many lines to show.
const LOG_BYTES: u64 = 8 * 1024;
const LOG_LINES: usize = 8;

pub struct Program<'a> {
    pub path: &'a Path,
    pub arguments: &'a [OsString],
    /// Where it starts.
    pub folder: &'a Path,
    /// Added to `ENVIRONMENT`.
    pub environment: &'a [(&'a str, OsString)],
    /// Whether it can reach the network, so that it needs `PROXY`.
    pub has_network: bool,
    pub stdin: Option<&'a Path>,
    /// Where to keep what it prints. Otherwise that goes to the log too.
    pub stdout: Option<&'a Path>,
    /// What is in the same folder counts as written by the program. While it runs, and
    /// if we are killed then until the user clears the project, this has everything that
    /// it printed, also a password. `clean` changes that.
    pub log: &'a Path,
    /// What the program adds to this folder counts too.
    pub cache: Option<&'a Path>,
    /// Where to say how far it is.
    pub watched: Option<Watched<'a>>,
    /// Where to note what it used, also if it fails or is stopped.
    pub usage: Option<&'a OnceLock<Usage>>,
    /// Turns what it worked so far into a weight, for who counts that.
    pub so_far: Option<SoFar>,
}

pub struct Watched<'a> {
    pub watch: &'a Watch,
    /// The files it reads, apart from `stdin`.
    pub inputs: &'a [PathBuf],
    /// Whether it is uv, which gets the packages for a step.
    pub is_uv: bool,
}

/// Finds a program by name on this computer, or by path in the project.
pub fn find(folder: &Path, name: &str) -> Result<PathBuf, String> {
    if name.contains('/') {
        // Complete, because it starts in another folder than ours.
        return std::path::absolute(folder.join(name)).map_err(|error| error.to_string());
    }
    which::which(name)
        .map_err(|_| format!("the program `{name}` is not installed on this computer"))
}

/// Finds a program that will work outside the sandbox. It never comes from the
/// project, not even if the user has the project's own programs switched on.
pub(crate) fn find_outside(project: &Path, name: &str) -> Option<PathBuf> {
    // The user's own one counts first.
    find_in(name, folders_outside(project, SEARCHED), project)
        .or_else(|| find_beside(project, our_folder()?, name))
}

/// The same for what is never about a project.
pub(crate) fn find_anywhere(name: &str) -> Option<PathBuf> {
    let beside = || Some(our_folder()?.join(file_of(name))).filter(|path| path.is_file());
    which::which(name).ok().or_else(beside)
}

/// A download of Cakrawala has `uv` next to our own program.
fn find_beside(project: &Path, ours: &Path, name: &str) -> Option<PathBuf> {
    let path = ours.join(file_of(name));
    (path.is_file() && !is_inside(project, &path)).then_some(path)
}

fn file_of(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Where our program really is, also if it was started through a link.
fn our_folder() -> Option<&'static Path> {
    static OURS: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || {
        let program = std::env::current_exe().ok()?;
        // Windows would give a kind of path that not every program understands.
        let program = if cfg!(windows) {
            program
        } else {
            program.canonicalize().ok()?
        };
        Some(program.parent()?.to_owned())
    };
    OURS.get_or_init(find).as_deref()
}

/// An empty list is not one with the current folder in it.
fn find_in(name: &str, folders: Option<OsString>, project: &Path) -> Option<PathBuf> {
    let folders = folders.filter(|folders| !folders.is_empty())?;
    which::which_in(name, Some(folders), project).ok()
}

/// The user's list of folders in this variable, without those that are in the project
/// or lead there. One that is not complete starts wherever a program does, so that is
/// left out too.
pub(crate) fn folders_outside(project: &Path, variable: &'static str) -> Option<OsString> {
    // Inside WSL, looking at the folders of Windows takes a quarter of a second, and
    // a run needs this many times. No step can change the answer.
    static KNOWN: Mutex<BTreeMap<(PathBuf, &str), Option<OsString>>> = Mutex::new(BTreeMap::new());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let folders = known.entry((project.to_owned(), variable));
    folders
        .or_insert_with(|| look_outside(project, variable))
        .clone()
}

fn look_outside(project: &Path, variable: &str) -> Option<OsString> {
    let value = std::env::var_os(variable)?;
    let mut folders: Vec<PathBuf> = std::env::split_paths(&value).collect();
    folders.retain(|folder| folder.is_absolute());
    // Each look at a folder of Windows waits for Windows.
    let inside = together::map(&folders, LOOKS, |folder| is_inside(project, folder));
    let outside = folders.iter().zip(inside).filter(|(_, inside)| !inside);
    std::env::join_paths(outside.map(|(folder, _)| folder)).ok()
}

/// Whether something is in the project, by its name or in truth.
fn is_inside(project: &Path, path: &Path) -> bool {
    // On some disks, small and capital letters are the same.
    let small = |path: PathBuf| PathBuf::from(path.to_string_lossy().to_lowercase());
    // One that is not there yet will be in the folder around it. `None` if nobody knows where
    // it leads.
    let real = |path: &Path| {
        for there in path.ancestors() {
            let rest = path.strip_prefix(there).ok()?;
            let mut parts = rest.components();
            if !parts.all(|part| matches!(part, Component::Normal(_))) {
                return None;
            }
            if let Ok(there) = there.canonicalize() {
                return Some(there.join(rest));
            }
        }
        Some(path.to_owned())
    };
    // Then it could be in the project.
    let Some(led) = real(path) else {
        return true;
    };
    let project = small(real(project).unwrap_or_else(|| project.to_owned()));
    [path.to_owned(), led]
        .into_iter()
        .any(|path| small(path).starts_with(&project))
}

impl Program<'_> {
    /// Runs it to the end, or until `budget` says that it has to stop.
    ///
    /// Nothing goes through a pipe, only through files. A program that leaves
    /// something running in the background could otherwise keep us waiting.
    pub fn run(&self, budget: &Budget<'_>) -> Result<(), Failure> {
        if !SEES_MEMORY && budget.memory().is_some() {
            return Err(Failure::new(
                "this system does not tell how much memory a program uses, so a limit for `memory` cannot hold here",
            ));
        }
        let could_not = |error: io::Error| format!("could not start it: {error}");
        let places = self.log.parent().into_iter().chain(self.cache);
        if let Some(cache) = self.cache {
            budget.has_already(cache)?;
        }
        let _place = budget.place()?;
        let mut group = Group::new().map_err(could_not)?;
        let open = |path| File::open(path).map(|file| (path, file));
        let stdin = self.stdin.map(open).transpose().map_err(could_not)?;
        let mut eyes = self.eyes(stdin.as_ref());
        let counter = Counter::start();
        let mut child = self.start(&group, stdin, budget).map_err(could_not)?;
        let program = child.id();
        group.started(program);
        let family = Family::new(&group, &*child, counter);
        let groups = group.numbers();
        budget.runs(&groups, true);
        let mut meter = budget.meter(&family, places.collect(), self.so_far.as_ref());
        let mut gauge = Gauge::new(&family, program, self.usage.is_some());
        let ended = wait(&mut *child, budget, &mut gauge, &mut || {
            if let Some(eyes) = &mut eyes {
                eyes.look(program);
            }
            meter.look()
        });
        // Measuring looks through all processes, and it would go on in the meantime.
        if !matches!(ended, Ok(Ok(_))) {
            family.freeze();
        }
        // Before the system can use the numbers again.
        budget.runs(&groups, false);
        if let Some(place) = self.usage {
            let _ = place.set(match &ended {
                Ok(Err(_)) => gauge.so_far(),
                _ => gauge.at_the_end(),
            });
        }
        // Also if we lost track of it, because it is frozen.
        if !matches!(ended, Ok(Ok(_))) {
            family.end();
        }
        // It can have been quicker than the looks before.
        let ended = ended.map(|ended| {
            let status = ended?;
            meter.last_look_at_memory().map(|()| status)
        });
        // What is still running now was left behind by the program. On Windows
        // this ends all of it, elsewhere the group does.
        if cfg!(windows) {
            let _ = child.start_kill();
        }
        group.end();
        // Nobody pays for it any more.
        if budget.is_paid() {
            family.end_rest();
        }
        let _ = child.wait();
        group.wait_until_gone();
        // Nothing can write any more, so this is what would be saved.
        let ended = ended.map(|ended| {
            let status = ended?;
            meter.last_look_at_disk().map(|()| status)
        });
        drop(meter);
        match ended.map_err(|error| format!("lost track of it: {error}"))? {
            Err(failure) => Err(failure),
            Ok(status) if status.success() => Ok(()),
            Ok(status) => {
                let lines = last_lines(self.log, &secrets()).unwrap_or_default();
                Err(Failure::new(format!("it failed ({status}){lines}")))
            }
        }
    }

    fn eyes(&self, stdin: Option<&(&Path, File)>) -> Option<Eyes<'_>> {
        let watched = self.watched.as_ref()?;
        // Without it, only the position in this file is not known.
        let stdin = stdin.and_then(|(path, file)| Some((*path, file.try_clone().ok()?)));
        Some(Eyes::new(
            watched.watch,
            watched.is_uv,
            self.log,
            watched.inputs,
            stdin,
        ))
    }

    fn start(
        &self,
        group: &Group,
        stdin: Option<(&Path, File)>,
        budget: &Budget<'_>,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        let few = budget.few();
        let log = File::create(self.log)?;
        let stdin = stdin.map_or_else(Stdio::null, |(_, file)| file.into());
        let stdout = match self.stdout {
            Some(path) => File::create(path)?,
            None => log.try_clone()?,
        };
        let environment = ENVIRONMENT
            .iter()
            .filter(|name| self.has_network || !PROXY.contains(name))
            .filter_map(|name| Some((name, passed_on(name)?)));
        let mut command = CommandWrap::with_new(self.path, |command| {
            command
                .args(self.arguments)
                .current_dir(self.folder)
                .env_clear()
                .envs(environment)
                .envs(self.environment.iter().map(|(name, value)| (name, value)))
                .stdin(stdin)
                .stdout(stdout)
                .stderr(log);
            if few.is_some() {
                command.env(few::LIMITED, "1");
            }
            if budget.is_paid() {
                keep_orphans(command);
            }
            group.add(command);
        });
        #[cfg(windows)]
        command
            // Also ends everything when we crash. The job has to come after it,
            // because `wait` expects the program itself right inside.
            .wrap(process_wrap::std::KillOnDrop)
            .wrap(process_wrap::std::JobObject)
            .wrap(process_wrap::std::CreationFlags(crate::minder::NEW_GROUP));
        few::start(few, || command.spawn(), |child| child.try_inner_child())
    }
}

/// What this program started and left alone belongs to it again. Otherwise nobody hears how
/// long such a process worked, unless we saw it, and each can be over quickly.
fn keep_orphans(command: &mut std::process::Command) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // Without this, it runs all the same.
        let keep = || {
            let _ = nix::sys::prctl::set_child_subreaper(true);
            Ok(())
        };
        #[expect(
            unsafe_code,
            reason = "Rust has no other way to do this before it starts"
        )]
        // SAFETY: this only asks Linux for something. It takes no lock and no memory.
        unsafe {
            command.pre_exec(keep);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = command;
}

/// The passwords that programs get from us. Usually there are none.
pub(crate) fn secrets() -> Secrets {
    let names = PROXY.iter().chain(uv_proxy::FOR_ALL);
    let values = names.filter_map(|name| passed_on(name));
    Secrets::in_addresses(values.map(OsString::into_encoded_bytes))
}

/// What a program said, without those passwords.
pub(crate) fn without_passwords(text: &str) -> String {
    secrets().hide(text)
}

/// Takes them out of a log, before it is kept. The program has ended.
pub(crate) fn clean(log: &Path) -> io::Result<()> {
    let secrets = secrets();
    if secrets.is_empty() {
        return Ok(());
    }
    let folder = log.parent().ok_or(io::ErrorKind::NotFound)?;
    let clean = tempfile::NamedTempFile::new_in(folder)?;
    let mut to = BufWriter::new(&clean);
    secrets.copy(&mut File::open(log)?, &mut to)?;
    to.flush()?;
    drop(to);
    moved::put(clean.into_temp_path(), log)
}

/// The user's own value of a variable, if it has one.
fn passed_on(name: &str) -> Option<OsString> {
    let value = std::env::var_os(name)?;
    if name != LIBRARIES {
        return Some(value);
    }
    // Any other entry starts in the project, which could come with a library. That
    // would even get into our own program, before the sandbox is there.
    let folders = std::env::split_paths(&value).filter(|folder| folder.is_absolute());
    let folders = std::env::join_paths(folders).ok()?;
    (!folders.is_empty()).then_some(folders)
}

/// How the program itself ended, or why it has to.
fn wait(
    child: &mut dyn ChildWrapper,
    budget: &Budget<'_>,
    gauge: &mut Gauge<'_>,
    look: &mut dyn FnMut() -> Result<(), Failure>,
) -> io::Result<Result<ExitStatus, Failure>> {
    loop {
        // The inner one is the program without the others it started.
        if gauge.may_ask()
            && let Some(status) = child.inner_mut().try_wait()?
        {
            return Ok(Ok(status));
        }
        gauge.look();
        let look = |()| look().and_then(|()| budget.check());
        if let Err(failure) = budget.check().and_then(look) {
            return Ok(Err(failure));
        }
        thread::sleep(PAUSE);
    }
}

/// The end of what a program printed.
pub fn last_words(log: &Path) -> io::Result<String> {
    Ok(String::from_utf8_lossy(&end_of(log)?.0).into_owned())
}

/// Also says whether anything came before it.
fn end_of(log: &Path) -> io::Result<(Vec<u8>, bool)> {
    let mut file = File::open(log)?;
    let start = file.metadata()?.len().saturating_sub(LOG_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok((bytes, start > 0))
}

/// The same for an error message, without the passwords that the program got from us.
fn last_lines(log: &Path, secrets: &Secrets) -> io::Result<String> {
    let (bytes, is_cut) = end_of(log)?;
    // The first word can be the rest of a password, which nobody would recognise.
    let start = match bytes.iter().position(u8::is_ascii_whitespace) {
        _ if !is_cut => 0,
        Some(end) => end,
        None if secrets.is_empty() => 0,
        None => bytes.len(),
    };
    let text = secrets.hide_bytes(&bytes[start..]);
    let lines: Vec<String> = String::from_utf8_lossy(&text)
        .lines()
        .map(|line| line.chars().filter(|c| !c.is_control()).collect::<String>())
        // Such a character could be inside a password, which is whole only now.
        .map(|line| secrets.hide(&line))
        .filter(|line| !line.trim().is_empty())
        .collect();
    let shown = &lines[lines.len().saturating_sub(LOG_LINES)..];
    Ok(shown.iter().map(|line| format!("\n  {line}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_folder_to_search_is_not_the_project() {
        let folder = tempfile::tempdir().expect("folder");
        let tool = folder
            .path()
            .join(if cfg!(windows) { "tool.exe" } else { "tool" });
        std::fs::write(&tool, "").expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let rights = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&tool, rights).expect("set");
        }
        let there = Some(folder.path().as_os_str().to_owned());
        assert!(find_in("tool", there, folder.path()).is_some());
        assert_eq!(find_in("tool", Some(OsString::new()), folder.path()), None);
    }

    #[test]
    fn what_came_with_us_counts_unless_the_project_has_it() {
        let folder = tempfile::tempdir().expect("folder");
        let (ours, project) = (folder.path().join("ours"), folder.path().join("project"));
        let theirs = project.join("bin");
        let name = format!("uv{}", std::env::consts::EXE_SUFFIX);
        for place in [&ours, &theirs] {
            std::fs::create_dir_all(place).expect("create");
        }
        assert_eq!(find_beside(&project, &ours, "uv"), None);
        for place in [&ours, &theirs] {
            std::fs::write(place.join(&name), "").expect("write");
        }
        assert_eq!(find_beside(&project, &ours, "uv"), Some(ours.join(&name)));
        // Somebody unpacked us into the project, or the project came with all of this.
        assert_eq!(find_beside(&project, &theirs, "uv"), None);
        // A folder is not a program.
        std::fs::remove_file(ours.join(&name)).expect("remove");
        std::fs::create_dir(ours.join(&name)).expect("create");
        assert_eq!(find_beside(&project, &ours, "uv"), None);
    }

    #[test]
    fn a_folder_that_is_not_there_yet_can_be_in_the_project() {
        let folder = tempfile::tempdir().expect("folder");
        let around = folder.path().join("around");
        std::fs::create_dir_all(around.join("other")).expect("create");
        std::fs::create_dir(around.join("project")).expect("create");
        let check = |around: &Path, from: &Path| {
            let project = around.join("project");
            let is_inside = |path: &str| is_inside(&project, &from.join(path));
            for path in ["project/new/bin", "other/../project/new", "new/../project"] {
                assert!(is_inside(path), "{path} from {}", from.display());
            }
            for path in ["other", "other/new/bin", "new"] {
                assert!(!is_inside(path), "{path} from {}", from.display());
            }
        };
        check(&around, &around);
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            // On macOS, everything in `/var` is behind a link like this.
            let link = folder.path().join("link");
            symlink(&around, &link).expect("link");
            for (project, path) in [(&link, &link), (&link, &around), (&around, &link)] {
                check(project, path);
            }
            symlink(around.join("project"), around.join("way")).expect("link");
            assert!(is_inside(
                &around.join("project"),
                &around.join("way/new/bin")
            ));
        }
    }

    /// Its password could not be found any more.
    #[test]
    fn half_an_address_is_not_shown() {
        let folder = tempfile::tempdir().expect("folder");
        let log = folder.path().join("log");
        let end = "\nit failed\n";
        let rest = "x".repeat(LOG_BYTES as usize - "decoy@proxy ".len() - end.len());
        let text = format!("http://sari:decoy@proxy {rest}{end}");
        std::fs::write(&log, &text).expect("write");
        let secrets = Secrets::in_addresses([b"http://sari:decoy@proxy".to_vec()]);
        assert_eq!(
            last_lines(&log, &secrets).expect("read"),
            format!("\n   {rest}\n  it failed")
        );
        // All of it is there.
        std::fs::write(&log, "one word\n").expect("write");
        assert_eq!(last_lines(&log, &secrets).expect("read"), "\n  one word");
        // There is no other word. Without a password, that does no harm.
        let rest = "x".repeat(LOG_BYTES as usize - "decoy@proxy".len());
        std::fs::write(&log, format!("http://sari:decoy@proxy{rest}")).expect("write");
        assert_eq!(last_lines(&log, &secrets).expect("read"), "");
        let none = Secrets::in_addresses([]);
        assert!(last_lines(&log, &none).expect("read").ends_with(&rest));
    }
}
