//! Finds and installs the packages of Python steps, with the program `uv`.
//!
//! A project lists its packages in `pyproject.toml`, and `uv.lock` has the exact
//! versions. Neither is ever changed here. uv works outside the sandbox, so it
//! must not run anything of the project or of a package.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::budget::Budget;
use crate::netrc::Netrc;
use crate::program::{self, Program, Watched};
use crate::progress::Watch;
use crate::project::Project;
use crate::run::Failure;
use crate::uv_files;
use crate::uv_proxy;

/// Runs inside the packages of a step and calls the user's function.
pub(crate) const RUNNER: &str = include_str!("step.py");

pub(crate) const PROJECT_FILE: &str = "pyproject.toml";
pub(crate) const LOCK_FILE: &str = "uv.lock";
/// Files that `uv` looks for by itself.
pub(crate) const FOR_PYTHON: &[&str] = &[
    PROJECT_FILE,
    LOCK_FILE,
    "uv.toml",
    ".python-version",
    ".python-versions",
];

/// The oldest Python that understands `RUNNER`.
const OLDEST: (u32, u32) = (3, 10);

/// Where uv finds programs, and where it keeps each Python, for people who moved them.
/// It starts what is in there. A project can only add a Python that uv knows by its
/// address and hash. Its other settings can hold passwords, so they stay out.
const UV_FOLDERS: &[&str] = &[program::SEARCHED, "UV_PYTHON_INSTALL_DIR"];
/// Where uv keeps what it downloaded. A project says in its lock where a file comes
/// from, and uv believes it: later it would give that file to everybody who asks for
/// a package with this name. So the user's own uv never gets to see ours.
const CACHE: &str = "UV_CACHE_DIR";
/// The others are for a slow network. uv names the first of them in its own message.
const UV_ENVIRONMENT: &[&str] = &[
    "UV_LINK_MODE",
    "UV_HTTP_TIMEOUT",
    "UV_HTTP_CONNECT_TIMEOUT",
    "UV_HTTP_RETRIES",
    "UV_CONCURRENT_DOWNLOADS",
];
/// `git` may use no way at all to another place, whoever asks it to. No project gets
/// as far as that, but uv follows addresses inside packages too.
const NO_GIT: (&str, &str) = ("GIT_ALLOW_PROTOCOL", "none");

/// In a folder with packages, once everything is there.
const COMPLETE: &str = "cakrawala-complete";

/// Makes two runs of the same step as equal as Python allows.
pub(crate) const STEP_ENVIRONMENT: &[(&str, &str)] = &[
    // Otherwise the order inside a `set` is different each time.
    ("PYTHONHASHSEED", "0"),
    ("PYTHONUTF8", "1"),
    // Charts go to files. Without this, matplotlib can try to open a window.
    ("MPLBACKEND", "Agg"),
];

/// The packages a step gets, before they are installed.
#[derive(Debug, Clone)]
pub(crate) struct Packages {
    /// Changes with every version, but not with packages of other groups.
    pub hash: String,
    /// The version of Python itself, such as `3.12.3`.
    pub version: String,
    /// Cakrawala's own folder of the user.
    pub home: PathBuf,
    python: PathBuf,
    /// The files that say all this, as `ForUv::hashes`.
    pub files: BTreeMap<String, String>,
}

/// What `group` contains, together with the packages that every step gets. The files
/// about them are in `from`, which is the folder of the steps or a copy of it. `home` is
/// Cakrawala's own folder of the user.
pub(crate) fn packages(
    project: &Project,
    from: &Path,
    group: Option<&str>,
    home: &Path,
    stop: &AtomicBool,
) -> Result<Packages, Failure> {
    let copy = uv_files::copy(from, &project.data_folder)?;
    let folder = copy.folder.path();
    // `locked` refuses a lock file that no longer fits `pyproject.toml`.
    let mut export =
        words("export --quiet --locked --no-default-groups --no-emit-project --no-header");
    export.extend(words("--no-annotate --no-build"));
    export.extend(in_group(group));
    let list = uv(project, folder, home, &export, &[], None, stop).map_err(|failure| {
        failure.told(|message| does_not_fit(message).unwrap_or_else(|| message.to_owned()))
    })?;
    if let Some(line) = list.lines().find(|line| is_local(line)) {
        return Err(Failure::new(format!(
            "the package `{}` comes from a folder on this computer, which is not supported yet: a change in it would go unnoticed",
            line.trim()
        )));
    }

    // Without `system`, a `.venv` that happens to be there would be used.
    let find = |more: &str| {
        let arguments = words(&format!("python find --system {more}"));
        // `--quiet` would leave out the answer.
        let answer = uv(project, folder, home, &arguments, &[], None, stop)?;
        match answer.trim() {
            "" => Err(Failure::new("`uv` did not say which Python it uses")),
            answer => Ok(answer.to_owned()),
        }
    };
    let version = find("--show-version")?;
    let numbers: Vec<u32> = version
        .split('.')
        .map_while(|part| part.parse().ok())
        .collect();
    if let [major, minor, ..] = numbers[..]
        && (major, minor) < OLDEST
    {
        return Err(Failure::new(format!(
            "Python {version} is too old: write `requires-python = \">={}.{}\"` in `{PROJECT_FILE}`",
            OLDEST.0, OLDEST.1
        )));
    }
    Ok(Packages {
        hash: blake3::hash(list.as_bytes()).to_string(),
        python: find("")?.into(),
        home: home.to_owned(),
        version,
        files: copy.hashes,
    })
}

impl Packages {
    /// A name for the folder with exactly these packages.
    pub fn id(&self) -> String {
        let python = self.python.to_string_lossy();
        blake3::hash(format!("{}\n{python}\n{}", self.hash, self.version).as_bytes()).to_string()
    }

    /// Installs them in `to`, or checks that they are there, and returns the
    /// Python program inside. `from` is as in `packages`, and `watch` hears of it if they
    /// are not there yet.
    pub(crate) fn install(
        &self,
        project: &Project,
        from: &Path,
        group: Option<&str>,
        to: &Path,
        watch: &Watch,
        stop: &AtomicBool,
    ) -> Result<PathBuf, Failure> {
        let program = to.join(match cfg!(windows) {
            true => "Scripts/python.exe",
            false => "bin/python",
        });
        // Another step can be getting them already, and then this one waits for that.
        let _getting = (!self.are_in(to, &program)).then(|| watch.gets_packages());

        // Without the lock, a folder that another step is still filling would
        // look like one that was left half done.
        let _lock = lock(&to.with_extension("lock"), stop)?;
        if self.are_in(to, &program) {
            return Ok(program);
        }
        // Always from the start: uv runs the Python that it finds there, and that
        // runs code of the packages.
        if to.exists() {
            fs::remove_dir_all(to)
                .map_err(|error| format!("could not clear half installed packages: {error}"))?;
        }
        let mut sync = words("sync --locked --no-default-groups --no-install-project");
        // Compiling them starts Python too.
        sync.extend(words("--no-build --no-compile-bytecode --python"));
        sync.push(self.python.clone().into());
        sync.extend(in_group(group));
        let place = std::path::absolute(to).map_err(|error| error.to_string())?;
        let place = [("UV_PROJECT_ENVIRONMENT", place.into())];
        let copy = uv_files::copy(from, &project.data_folder)?;
        uv(
            project,
            copy.folder.path(),
            &self.home,
            &sync,
            &place,
            Some(watch),
            stop,
        )
        .map_err(|failure| {
            failure.told(|message| needs_building(message).unwrap_or_else(|| message.to_owned()))
        })?;
        fs::write(to.join(COMPLETE), "")
            .map_err(|error| format!("could not write to `.cakrawala`: {error}"))?;
        Ok(program)
    }

    /// Whether everything is there, with the right Python. The folder can have come
    /// with the project, so nothing in it is started to find out.
    fn are_in(&self, to: &Path, program: &Path) -> bool {
        let is_right = match (program.canonicalize(), self.python.canonicalize()) {
            // Windows has a small program there, and not a link.
            (Ok(there), Ok(python)) => cfg!(windows) || there == python,
            _ => false,
        };
        is_right && to.join("pyvenv.cfg").is_file() && to.join(COMPLETE).is_file()
    }
}

/// Waits until no other step or Cakrawala has this file locked.
fn lock(path: &Path, stop: &AtomicBool) -> Result<File, Failure> {
    let problem = |error| format!("could not lock `{}`: {error}", path.display());
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(problem)?;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if stop.load(Ordering::Relaxed) => {
                return Err(Failure::stopped());
            }
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(20)),
            Err(TryLockError::Error(error)) => return Err(problem(error).into()),
        }
    }
}

/// Whether two names mean the same group: `My-Charts` is also `my_charts`.
pub(crate) fn same_group(a: &str, b: &str) -> bool {
    let words = |name: &str| -> Vec<String> {
        let words = name.split(['-', '_', '.']).filter(|word| !word.is_empty());
        words.map(str::to_lowercase).collect()
    };
    words(a) == words(b)
}

/// What to say if uv wanted to build the project itself. It only wants that if the
/// lock file is not enough.
fn does_not_fit(message: &str) -> Option<String> {
    // Other packages from a folder were refused before.
    let signs = [
        uv_files::NO_BUILD_PROGRAM,
        " @ file://",
        " @ editable+",
        " @ virtual+",
        " @ directory+",
    ];
    signs.iter().any(|sign| message.contains(sign)).then(|| {
        format!("`{LOCK_FILE}` does not fit `{PROJECT_FILE}`: run `uv lock`, and then try again")
    })
}

/// What to say if uv refused to build a package, from its own message:
/// "Distribution `thing==1.0 @ registry+https://...` can't be installed because it
/// is marked as `--no-build` but has no binary distribution".
fn needs_building(message: &str) -> Option<String> {
    let (_, rest) = message.split_once("Distribution `")?;
    let (package, why) = rest.split_once('`')?;
    if !why.contains("`--no-build`") {
        return None;
    }
    let package = package.split(" @ ").next()?;
    let package = match package.split_once("==") {
        Some((name, version)) => format!("`{name}` {version}"),
        None => format!("`{package}`"),
    };
    Some(format!(
        "the package {package} has no ready-made file for this computer. Building it would run its code outside the sandbox, so Cakrawala does not do that: use another version or package"
    ))
}

/// Runs uv in this folder and returns what it prints. Nothing of the project may
/// take part, because uv works outside the sandbox.
fn uv(
    project: &Project,
    folder: &Path,
    home: &Path,
    arguments: &[OsString],
    environment: &[(&str, OsString)],
    watch: Option<&Watch>,
    stop: &AtomicBool,
) -> Result<String, Failure> {
    // A branch is a folder in the project. What is around it is the project's too.
    let project = &project.data_folder;
    let path = program::find_outside(project, "uv").ok_or_else(|| {
        let why = match program::find(project, "uv") {
            Ok(_) => "which is only in this project, and what comes with a project cannot run outside the sandbox: install it for yourself,",
            Err(_) => "which is not installed on this computer:",
        };
        format!("Python steps need the program `uv`, {why} see https://docs.astral.sh/uv")
    })?;
    let output = tempfile::tempdir().map_err(|error| error.to_string())?;
    let printed = output.path().join("printed");
    let mut all = words("--no-progress");
    all.extend_from_slice(arguments);
    let mut environment = environment.to_vec();
    environment.push((NO_GIT.0, NO_GIT.1.into()));
    environment.push((CACHE, cache(project, home).into()));
    let netrc = Netrc::look()?;
    environment.extend(netrc.variable()?);
    environment.extend(uv_proxy::variables(|name| std::env::var_os(name)));
    environment.extend(
        UV_FOLDERS
            .iter()
            .filter_map(|name| Some((*name, program::folders_outside(project, name)?)))
            .filter(|(_, folders)| !folders.is_empty()),
    );
    environment.extend(
        UV_ENVIRONMENT
            .iter()
            .filter_map(|name| Some((*name, std::env::var_os(name)?)))
            // The sandbox would not let a step follow the links.
            .filter(|(_, value)| value != "symlink"),
    );
    Program {
        path: &path,
        arguments: &all,
        folder,
        environment: &environment,
        has_network: true,
        stdin: None,
        stdout: Some(&printed),
        log: &output.path().join("log"),
        cache: None,
        watched: watch.map(|watch| Watched {
            watch,
            inputs: &[],
            is_uv: true,
        }),
        usage: None,
        so_far: None,
    }
    .run(&Budget::without_limits(stop))
    .map_err(|failure| {
        failure.told(|message| {
            let message = &without_steps(message);
            let message = match uv_proxy::led_away(message) {
                Some(message) => message,
                None => netrc.explain(program::without_passwords(message)),
            };
            format!("`uv` could not prepare the Python packages: {message}")
        })
    })?;
    let printed = fs::read_to_string(&printed);
    Ok(printed.map_err(|error| format!("could not read what uv printed: {error}"))?)
}

/// Without what uv says about its work before something goes wrong.
fn without_steps(message: &str) -> String {
    const STEPS: &[&str] = &[
        "Using CPython ",
        "Creating virtual environment ",
        "Resolved ",
        "Downloading ",
        "Downloaded ",
        "Prepared ",
        "Installed ",
        "+ ",
    ];
    let is_step = |line: &&str| STEPS.iter().any(|step| line.trim_start().starts_with(step));
    let lines: Vec<&str> = message.split('\n').filter(|line| !is_step(line)).collect();
    lines.join("\n")
}

/// The folder for what uv downloads, on the disk that the user chose for that.
fn cache(project: &Path, home: &Path) -> PathBuf {
    match program::folders_outside(project, CACHE) {
        Some(chosen) if !chosen.is_empty() => PathBuf::from(chosen).join("cakrawala"),
        _ => home.join("uv"),
    }
}

fn words(text: &str) -> Vec<OsString> {
    text.split_whitespace().map(Into::into).collect()
}

fn in_group(group: Option<&str>) -> Vec<OsString> {
    group.map_or_else(Vec::new, |group| vec!["--group".into(), group.into()])
}

/// Whether a line of uv's list names a folder or file and not a fixed version.
fn is_local(line: &str) -> bool {
    let is_package = !line.starts_with([' ', '#']) && !line.trim().is_empty();
    let from = line.split_once(" @ ").map(|(_, from)| from);
    let is_fixed = match from {
        Some(from) => from.starts_with("git+") || from.starts_with("http"),
        None => line.contains("=="),
    };
    is_package && !is_fixed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_is_not_hidden_behind_the_work_before_it() {
        let said = "it failed (exit status: 1)\n  Resolved 14 packages in 3ms\n  Downloading polars (49.7MiB)\n  error: Failed to fetch: `https://example.com/polars.whl`\n  Caused by: no space left";
        assert_eq!(
            without_steps(said),
            "it failed (exit status: 1)\n  error: Failed to fetch: `https://example.com/polars.whl`\n  Caused by: no space left"
        );
    }

    #[test]
    fn packages_without_a_fixed_version_are_recognised() {
        for line in [
            "polars==2.2.0 \\",
            "    --hash=sha256:89",
            "colorama==0.4.6 ; sys_platform == 'win32' \\",
            "tool @ git+https://example.com/tool@0a1b",
            "tool @ https://example.com/tool.whl \\",
            "",
        ] {
            assert!(!is_local(line), "{line}");
        }
        for line in ["-e ./lib", "./lib", "tool @ file:///home/me/tool.whl"] {
            assert!(is_local(line), "{line}");
        }
    }
}
