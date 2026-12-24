//! A folder for each step in which its programs keep what they do not want to make
//! again, such as a list of the fonts. It is only for steps in the sandbox. The
//! others find the user's own.
//!
//! What is in there can be code, so nothing that others wrote may get in:
//!
//! - It is in the user's own folder, because a project could come with anything.
//! - Each step has its own, and gets a new one with every change of what it may do.
//!   Otherwise a step that may do nothing could leave something for one that may.
//! - A branch has none. An agent could leave something there before the user agrees
//!   to a program.
//!
//! Programs of one step can run at the same time, and not all of them expect others in
//! their cache. So a step has several, by number, and each program takes the first that
//! nobody has.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use crate::allow::Allow;
use crate::binding;
use crate::project::{Kind, Project};
use crate::store::{create_private, held, if_exists};

/// In the folder of a project: where that is.
const PROJECT: &str = "project";

/// One that a program has for itself, as long as this exists.
pub(crate) struct Cache {
    pub folder: PathBuf,
    _alone: File,
}

pub struct Caches {
    folder: PathBuf,
    /// Another project that later sits in the same place has another code.
    code: String,
}

impl Caches {
    /// Those of a project, in the folder `home` of the user. The project gets a code if
    /// it has none.
    pub(crate) fn of(home: &Path, project_folder: &Path) -> io::Result<Self> {
        let code = match binding::code(project_folder)? {
            Some(code) => code,
            None => binding::settle(home, project_folder)?,
        };
        let caches = Self::with(home, project_folder, code)?;
        create_private(&caches.folder)?;
        // So that they can be found when the project is gone.
        let place = std::path::absolute(project_folder)?;
        fs::write(
            caches.folder.join(PROJECT),
            place.as_os_str().as_encoded_bytes(),
        )?;
        Ok(caches)
    }

    /// Those for a few runs, in a folder that is deleted after them.
    pub(crate) fn for_now(folder: PathBuf) -> io::Result<Self> {
        create_private(&folder)?;
        let code = String::new();
        Ok(Self { folder, code })
    }

    fn with(home: &Path, project_folder: &Path, code: String) -> io::Result<Self> {
        let folder = home.join("cache").join(binding::place(project_folder)?);
        Ok(Self { folder, code })
    }

    /// One for a program of this step.
    pub(crate) fn step(&self, name: &str, allow: &Allow) -> io::Result<Cache> {
        let all = self.path(name, allow);
        create_private(&all)?;
        for number in 0.. {
            let alone = File::create(all.join(format!("{number}.lock")))?;
            if held(alone.try_lock())? {
                let folder = all.join(number.to_string());
                create_private(&folder)?;
                return Ok(Cache {
                    folder,
                    _alone: alone,
                });
            }
        }
        unreachable!("there is always another number")
    }

    fn path(&self, name: &str, allow: &Allow) -> PathBuf {
        let known_by = serde_json::json!([
            self.code,
            name,
            allow.network,
            allow.gpu,
            allow.everything,
            allow.paths,
        ]);
        let name = blake3::hash(known_by.to_string().as_bytes());
        self.folder.join(name.to_string())
    }

    /// Those of the steps of the project as they are now, whether they have one or not.
    fn of_steps(&self, project: &Project) -> BTreeSet<PathBuf> {
        let nodes = project.nodes.iter();
        let used = nodes.filter_map(|node| match &node.kind {
            Kind::Command(command) => Some(self.path(&node.name, &command.allow)),
            _ => None,
        });
        used.collect()
    }

    /// Those that the steps of the project go on with in their next run.
    pub(crate) fn used(home: &Path, project: &Project) -> io::Result<BTreeSet<PathBuf>> {
        let code = binding::code(&project.folder)?.unwrap_or_default();
        let mut used = Self::with(home, &project.folder, code)?.of_steps(project);
        used.retain(|path| path.is_dir());
        Ok(used)
    }

    /// Those that no step of the project uses any more, and those of projects that are
    /// gone.
    pub(crate) fn unused(home: &Path, project: &Project) -> io::Result<BTreeSet<PathBuf>> {
        let code = binding::code(&project.folder)?.unwrap_or_default();
        let own = Self::with(home, &project.folder, code)?;
        let used = own.of_steps(project);
        let mut found = BTreeSet::new();
        for entry in if_exists(fs::read_dir(&own.folder))?.into_iter().flatten() {
            let path = entry?.path();
            if !used.contains(&path) && !path.ends_with(PROJECT) {
                found.insert(path);
            }
        }
        let all = own.folder.parent().unwrap_or(&own.folder);
        for entry in if_exists(fs::read_dir(all))?.into_iter().flatten() {
            let path = entry?.path();
            let place = if_exists(fs::read_to_string(path.join(PROJECT)));
            // One with an odd name is left alone.
            let Ok(Some(place)) = place else {
                continue;
            };
            if path != own.folder && !Path::new(&place).exists() {
                found.insert(path);
            }
        }
        Ok(found)
    }
}
