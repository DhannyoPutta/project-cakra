//! Where the programs are that the user installed for themselves, such as in
//! `~/.local/bin`. Steps may read these. What the system has is allowed anyway.
//!
//! Only the environment of the user decides this, and never a project.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::approval::visible;
use crate::reach::{Trail, route};

/// The folders next to `bin` that programs need.
const LIBRARIES: &[&str] = &["lib", "lib64", "libexec"];

/// The parts of a virtual environment.
const ENVIRONMENT: &[&str] = &[
    "bin",
    "lib",
    "lib64",
    "pyvenv.cfg",
    // The templates, kernels and settings of Jupyter. Not all of `share`, because
    // people can have a folder with that name of their own around here.
    "share/jupyter",
    "etc/jupyter",
];

/// Each names one folder or file with things that programs need.
const PLACES: &[&str] = &["JAVA_HOME", "SSL_CERT_DIR", "SSL_CERT_FILE"];

#[derive(Debug, Clone, Default)]
pub(crate) struct Installed {
    pub trail: Trail,
    /// Where `pip install --user` puts packages.
    pub python_packages: Option<PathBuf>,
    /// Without links. The user can have a virtual environment in here switched on,
    /// but whatever is in it can have come with the project.
    project: PathBuf,
}

impl Installed {
    pub fn find(project: &Path) -> Self {
        let mut found = Self {
            project: project.canonicalize().unwrap_or_default(),
            ..Self::default()
        };
        let list = |name| std::env::var_os(name).unwrap_or_default();
        for folder in std::env::split_paths(&list("PATH")) {
            if folder.is_absolute() && !is_on_windows(&folder) {
                found.add_programs(&folder);
            }
        }
        for folder in std::env::split_paths(&list("LD_LIBRARY_PATH")) {
            found.add(&folder);
        }
        for name in PLACES {
            found.add(Path::new(&list(name)));
        }
        let own = home().map(|home| home.join(".local"));
        if let Some(own) = own.filter(|own| own.join("lib").is_dir()) {
            found.add(&own.join("lib"));
            found.python_packages = Some(own);
        }
        found
    }

    /// Everything that the program at this path needs, if the user has it.
    pub fn add_program(&mut self, path: &Path) -> Result<(), String> {
        let shown = || visible(&path.to_string_lossy());
        let (real, ways) =
            route(path).map_err(|error| format!("`{}` cannot be found: {error}", shown()))?;
        if self.leaves_project(&real, &ways) && !is_python(&real) {
            return Err(format!(
                "the program `{}` of this project is a link to `{}`, which is outside the project",
                shown(),
                visible(&real.to_string_lossy())
            ));
        }
        self.add_known(path);
        Ok(())
    }

    /// The same for a program that the project has no say in.
    pub fn add_known(&mut self, path: &Path) {
        let real = self.trail.follow(path).ok();
        if let Some(folder) = real.as_deref().and_then(Path::parent) {
            self.add_libraries(folder);
        }
    }

    /// A folder with programs. If its name does not say that it is for nothing else,
    /// only the programs count.
    fn add_programs(&mut self, folder: &Path) {
        let Some(real) = self.place(folder) else {
            return;
        };
        if real.file_name() == Some(OsStr::new("bin")) {
            self.add(folder);
            self.add_libraries(&real);
            return;
        }
        let is_program = |path: &PathBuf| {
            path.metadata()
                .is_ok_and(|found| found.is_file() && is_executable(&found))
        };
        for path in visible_in(folder).into_iter().filter(is_program) {
            self.add_part(&real, &path);
        }
    }

    fn add_libraries(&mut self, programs: &Path) {
        if programs.file_name() != Some(OsStr::new("bin")) {
            return;
        }
        let Some(around) = programs.parent() else {
            return;
        };
        if around.join("conda-meta").is_dir() {
            // Its hidden files can have passwords in them.
            if self.place(around).is_some() {
                for path in visible_in(around) {
                    self.add_part(around, &path);
                }
            }
        } else if around.join("pyvenv.cfg").is_file() {
            // People make these in the middle of their work.
            for name in ENVIRONMENT {
                self.add_part(around, &around.join(name));
            }
            // The Python that it was made with.
            let python = around.join("bin/python");
            if python.canonicalize().is_ok_and(|real| is_python(&real)) {
                self.add_known(&python);
            }
        } else if Some(around) != home().as_deref() {
            for name in LIBRARIES {
                self.add(&around.join(name));
            }
        }
    }

    /// Adds something in a folder, unless it is a link to somewhere else.
    fn add_part(&mut self, folder: &Path, path: &Path) {
        if path
            .canonicalize()
            .is_ok_and(|real| real.starts_with(folder))
        {
            self.add(path);
        }
    }

    fn add(&mut self, path: &Path) {
        if self.place(path).is_some() {
            // It was there just now.
            let _ = self.trail.follow(path);
        }
    }

    /// Where it really is, if it is there and steps may read all of it.
    fn place(&self, path: &Path) -> Option<PathBuf> {
        if !path.is_absolute() {
            return None;
        }
        let (real, ways) = route(path).ok()?;
        // Everything of the user, or of the project, would be too much.
        let is_around = |folder: &Path| folder.starts_with(&real);
        let is_too_much = is_around(&self.project) || home().is_some_and(|home| is_around(&home));
        (!is_too_much && !self.leaves_project(&real, &ways)).then_some(real)
    }

    /// Whether the way leads through the project and out of it again. Then the
    /// project decides where it ends.
    fn leaves_project(&self, real: &Path, ways: &[PathBuf]) -> bool {
        let mut inside = ways.iter().filter(|way| way.starts_with(&self.project));
        !real.starts_with(&self.project) && inside.next().is_some()
    }
}

/// Whether this is the program of a real Python, with its library next to it. A
/// virtual environment has only a link to one.
fn is_python(real: &Path) -> bool {
    let starts_well = |name: Option<&OsStr>| {
        name.is_some_and(|name| name.to_string_lossy().starts_with("python"))
    };
    let folder = real.parent().filter(|folder| folder.ends_with("bin"));
    let library = folder
        .and_then(Path::parent)
        .map(|around| around.join("lib"));
    let library = library.and_then(|library| std::fs::read_dir(library).ok());
    let mut library = library.into_iter().flatten().flatten();
    starts_well(real.file_name())
        && library.any(|entry| starts_well(Some(&entry.file_name())) && entry.path().is_dir())
}

/// What is in a folder, without what is hidden.
fn visible_in(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let is_hidden = |name: &OsStr| name.to_string_lossy().starts_with('.');
    let entries = entries.filter(|entry| !is_hidden(&entry.file_name()));
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    paths.sort();
    paths
}

#[cfg(unix)]
fn is_executable(found: &std::fs::Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&found.permissions()) & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    true
}

fn home() -> Option<PathBuf> {
    std::env::home_dir()?.canonicalize().ok()
}

/// Inside WSL, the programs of Windows are in the list too. They cannot run in a
/// sandbox, and only looking at them takes long.
fn is_on_windows(folder: &Path) -> bool {
    let mut parts = folder.components().skip(1);
    let is_disk = |part: &OsStr| part.len() == 1;
    parts.next().is_some_and(|part| part.as_os_str() == "mnt")
        && parts.next().is_some_and(|part| is_disk(part.as_os_str()))
        && std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .is_ok_and(|name| name.to_lowercase().contains("microsoft"))
}
