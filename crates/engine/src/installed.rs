//! Where the programs are that the user installed for themselves, such as in
//! `~/.local/bin`. Steps may read these. What the system has is allowed anyway.
//!
//! Only the environment of the user decides this, and never a project.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::reach::Trail;

/// The folders next to `bin` that programs need.
const LIBRARIES: &[&str] = &["lib", "lib64", "libexec"];

/// Each names one folder or file with things that programs need.
const PLACES: &[&str] = &["JAVA_HOME", "SSL_CERT_DIR", "SSL_CERT_FILE"];

#[derive(Debug, Clone, Default)]
pub(crate) struct Installed {
    pub trail: Trail,
    /// Where `pip install --user` puts packages.
    pub python_packages: Option<PathBuf>,
}

impl Installed {
    /// The user can have a virtual environment of this project switched on. The
    /// project may have put a link there since.
    pub fn find(project: &Path) -> Self {
        let project = project.canonicalize().unwrap_or_default();
        let is_caught = |folder: &Path| {
            let place = folder
                .parent()
                .and_then(|parent| parent.canonicalize().ok());
            let is_inside = |path: &Path| path.starts_with(&project);
            (is_inside(folder) || place.is_some_and(|place| is_inside(&place)))
                && !folder.canonicalize().is_ok_and(|real| is_inside(&real))
        };
        let mut found = Self::default();
        let list = |name| std::env::var_os(name).unwrap_or_default();
        for folder in std::env::split_paths(&list("PATH")) {
            if folder.is_absolute() && !is_on_windows(&folder) && !is_caught(&folder) {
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
    pub fn add_program(&mut self, path: &Path) {
        let real = self.trail.follow(path).ok();
        if let Some(folder) = real.as_deref().and_then(Path::parent) {
            self.add_libraries(folder);
        }
    }

    /// A folder with programs.
    fn add_programs(&mut self, folder: &Path) {
        if let Some(real) = self.add(folder) {
            self.add_libraries(&real);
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
            self.add(around);
        } else if around.join("pyvenv.cfg").is_file() {
            self.add(around);
            // The Python that it was made with.
            let python = around.join("bin/python");
            let is_python = |real: PathBuf| {
                let name = real.file_name().unwrap_or_default().to_string_lossy();
                !real.starts_with(around) && name.starts_with("python")
            };
            if python.canonicalize().is_ok_and(is_python) {
                self.add_program(&python);
            }
        } else if Some(around) != home().as_deref() {
            for name in LIBRARIES {
                self.add(&around.join(name));
            }
        }
    }

    /// Returns where it really is, if it is there and may be read.
    fn add(&mut self, path: &Path) -> Option<PathBuf> {
        if !path.is_absolute() {
            return None;
        }
        let real = path.canonicalize().ok()?;
        // One with the whole home folder in it would give everything away.
        match home() {
            Some(home) if home.starts_with(&real) => None,
            _ => self.trail.follow(path).ok(),
        }
    }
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
