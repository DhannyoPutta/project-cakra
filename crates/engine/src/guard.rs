//! What holds the programs of a run back. Found out once, when the first program
//! starts, so a run without programs does not wait for it.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::allow::Allow;
use crate::cache::{Cache, Caches};
use crate::installed::Installed;
use crate::project::Project;
use crate::sandbox::{Missing, Sandbox, Walls};

pub struct Guard {
    /// Our own program, which has to call `sandbox::main`.
    helper: PathBuf,
    found: OnceLock<Result<Walls, Missing>>,
    installed: OnceLock<Installed>,
    /// The folder of the user in which steps keep their caches.
    home: Option<PathBuf>,
    caches: OnceLock<Option<Caches>>,
}

impl Guard {
    pub fn new(helper: PathBuf) -> Self {
        Self {
            helper,
            found: OnceLock::new(),
            installed: OnceLock::new(),
            home: None,
            caches: OnceLock::new(),
        }
    }

    /// Lets each step of the project keep a cache, in this folder of the user.
    pub fn with_caches(mut self, home: &Path) -> Self {
        self.home = Some(home.to_owned());
        self
    }

    /// Lets them keep one only as long as this folder is there. It must be new and ours. For
    /// runs on a piece of the data, because a step can keep something about its data.
    pub fn with_caches_for_now(mut self, folder: PathBuf) -> Self {
        self.home = None;
        self.caches = OnceLock::from(Caches::for_now(folder).ok());
        self
    }

    /// Which walls there are. Without any, programs can do everything the user can,
    /// and the user has to be told: `Missing::NotHere` says why. After
    /// `Missing::Unclear`, no program starts.
    pub fn walls(&self) -> &Result<Walls, Missing> {
        self.found.get_or_init(|| Walls::look(&self.helper))
    }

    /// The same, but only if a program needed to know.
    pub fn found(&self) -> Option<&Result<Walls, Missing>> {
        self.found.get()
    }

    /// The same for a question to the user, who should not get one that is not true.
    pub fn has_sandbox(&self) -> Result<bool, String> {
        Ok(self.sandbox()?.is_some())
    }

    /// `None` if this computer has none.
    pub(crate) fn sandbox(&self) -> Result<Option<Sandbox>, String> {
        match self.walls() {
            Ok(walls) => Ok(Some(Sandbox::new(self.helper.clone(), walls.clone()))),
            Err(Missing::NotHere(_)) => Ok(None),
            Err(Missing::Unclear(why)) => Err(format!(
                "could not find out whether this computer has a sandbox, so nothing was started: {why}"
            )),
        }
    }

    /// The programs of the user. A run is always about one project.
    pub(crate) fn installed(&self, project: &Path) -> &Installed {
        self.installed.get_or_init(|| Installed::find(project))
    }

    /// The cache for a program of a step. Without one, it works too, only slower.
    pub(crate) fn cache(&self, project: &Project, step: &str, allow: &Allow) -> Option<Cache> {
        if project.is_branch() {
            return None;
        }
        let caches = self
            .caches
            .get_or_init(|| Caches::of(self.home.as_ref()?, &project.folder).ok());
        caches.as_ref()?.step(step, allow).ok()
    }
}
