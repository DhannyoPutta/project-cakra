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

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::allow::Allow;
use crate::binding;
use crate::project::{Kind, Project};
use crate::store::{create_private, if_exists};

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
        Self::with(home, project_folder, code)
    }

    fn with(home: &Path, project_folder: &Path, code: String) -> io::Result<Self> {
        let folder = home.join("cache").join(binding::place(project_folder)?);
        Ok(Self { folder, code })
    }

    /// The folder of one step, which exists afterwards.
    pub(crate) fn step(&self, name: &str, allow: &Allow) -> io::Result<PathBuf> {
        let folder = self.path(name, allow);
        create_private(&folder)?;
        Ok(folder)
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

    /// Those that no step of the project uses any more.
    pub(crate) fn unused(home: &Path, project: &Project) -> io::Result<BTreeSet<PathBuf>> {
        let code = binding::code(&project.folder)?.unwrap_or_default();
        let own = Self::with(home, &project.folder, code)?;
        let used = project.nodes.iter().filter_map(|node| match &node.kind {
            Kind::Command(command) => Some(own.path(&node.name, &command.allow)),
            _ => None,
        });
        let used: BTreeSet<PathBuf> = used.collect();
        let mut found = BTreeSet::new();
        for entry in if_exists(fs::read_dir(&own.folder))?.into_iter().flatten() {
            let path = entry?.path();
            if !used.contains(&path) {
                found.insert(path);
            }
        }
        Ok(found)
    }
}
