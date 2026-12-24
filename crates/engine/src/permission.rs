//! What the steps of a project ask for with `allow`, the hidden files they get, and
//! where the data is, in the form that the user says yes to, and which of it an
//! earlier yes covers.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::allow::{self, Allow};
use crate::approval::visible;
use crate::files;
use crate::project::{Kind, Project};
use crate::recipe::{is_remote, named_files};

/// Something that one step may do and others may not, or that a data node reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// The name of the step or of the data node.
    pub step: String,
    pub permission: Permission,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Permission {
    /// The internet, and everything else that this computer can reach.
    Network,
    /// The graphics card.
    Gpu,
    /// Files outside the project.
    Read {
        /// As in the project file, such as `~/genomes`.
        written: String,
        /// Where that leads now. It counts for what the user has agreed to, because
        /// a link can lead somewhere else later.
        real: PathBuf,
    },
    /// To run without a sandbox.
    Everything,
    /// Data outside the project, or that a link in a data folder leads to.
    Data {
        /// What the data node names, as in the project file.
        written: String,
        /// Where the file or folder really is.
        real: PathBuf,
    },
    /// A file or folder of the project whose name begins with a dot, such as `.env`.
    /// Those often have passwords. It is data, or a step reads it: because of `uses`,
    /// because an argument names it, or as its code.
    Hidden {
        /// The path as in the project file, also if that names only a folder around it.
        written: String,
        /// Where it really is, because a link can have a harmless name.
        real: PathBuf,
    },
}

/// What the user has not agreed to yet.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct News {
    pub permissions: Vec<Asked>,
    /// Whether the user said yes to programs in a sandbox, and now there is none.
    pub sandbox_is_gone: bool,
}

/// Everything that the project asks for, in the order of the project file. Fails if
/// a folder cannot be listed.
pub fn permissions(project: &Project) -> io::Result<Vec<Asked>> {
    let mut all = Vec::new();
    for node in &project.nodes {
        let found = match &node.kind {
            Kind::Command(command) => {
                let mut found = allowed(&command.allow);
                for path in named_files(&project.folder, command) {
                    for hidden in hidden_file(project, &path)? {
                        // An argument can be in `uses` too.
                        if !found.contains(&hidden) {
                            found.push(hidden);
                        }
                    }
                }
                found
            }
            // What the user gave for this run needs no question.
            Kind::Data(written) if !project.given.contains(&node.name) => {
                let data = |real| Permission::Data {
                    written: written.clone(),
                    real,
                };
                let outside = data_outside(project, written)?.into_iter().map(data);
                outside.chain(hidden_data(project, written)?).collect()
            }
            _ => Vec::new(),
        };
        all.extend(found.into_iter().map(|permission| Asked {
            step: node.name.clone(),
            permission,
        }));
    }
    Ok(all)
}

/// What is hidden in a file or folder that a step names.
fn hidden_file(project: &Project, path: &str) -> io::Result<Vec<Permission>> {
    let mut found = hidden(&project.folder, path)?;
    // A branch has a copy of what a link leads to, and only the project has the link.
    let is_copy = project.folder != project.data_folder;
    if is_copy && project.data_folder.join(path).exists() {
        let name = |found: &Permission| match found {
            Permission::Hidden { written, .. } => Some(written.clone()),
            _ => None,
        };
        let known: Vec<_> = found.iter().map(name).collect();
        let mut more = hidden(&project.data_folder, path)?;
        more.retain(|more| !known.contains(&name(more)));
        found.extend(more);
    }
    Ok(found)
}

/// The same for data in the project. What is outside is shown as that already.
fn hidden_data(project: &Project, location: &str) -> io::Result<Vec<Permission>> {
    if is_remote(location) {
        return Ok(Vec::new());
    }
    let inside = project.data_folder.canonicalize()?;
    let mut found = hidden(&project.data_folder, location)?;
    found.retain(|found| match found {
        Permission::Hidden { real, .. } => real.starts_with(&inside),
        _ => false,
    });
    Ok(found)
}

fn hidden(folder: &Path, path: &str) -> io::Result<Vec<Permission>> {
    let found = files::hidden(folder, path).map_err(|error| cannot_tell(path, &error))?;
    let permission = |(written, real)| Permission::Hidden { written, real };
    Ok(found.into_iter().map(permission).collect())
}

/// It could be listed later, and then the user would not have seen it all.
fn cannot_tell(path: &str, error: &io::Error) -> io::Error {
    let shown = visible(path);
    let message = format!("cannot tell where everything in `{shown}` leads: {error}");
    io::Error::new(error.kind(), message)
}

fn allowed(allow: &Allow) -> Vec<Permission> {
    let words = [
        (allow.everything, Permission::Everything),
        (allow.network, Permission::Network),
        (allow.gpu, Permission::Gpu),
    ];
    let words = words.into_iter().filter(|(is_there, _)| *is_there);
    let paths = allow.paths.iter().map(|written| {
        let place = allow::place(written).unwrap_or_else(|_| written.into());
        Permission::Read {
            written: written.clone(),
            // Without a real place, no step can read it either.
            real: place.canonicalize().unwrap_or(place),
        }
    });
    words
        .map(|(_, permission)| permission)
        .chain(paths)
        .collect()
}

/// Every place outside the project that a data node leads to.
pub(crate) fn data_outside(project: &Project, location: &str) -> io::Result<Vec<PathBuf>> {
    if is_remote(location) {
        return Ok(Vec::new());
    }
    let path = project.data_folder.join(location);
    files::outside(&path, &project.data_folder).map_err(|error| cannot_tell(location, &error))
}

impl Asked {
    /// Whether a yes to this one is also a yes to the other.
    pub(crate) fn covers(&self, other: &Self) -> bool {
        let is_covered = match (&self.permission, &other.permission) {
            (Permission::Everything, _) => true,
            (Permission::Read { real: outer, .. }, Permission::Read { real: inner, .. })
            | (Permission::Data { real: outer, .. }, Permission::Data { real: inner, .. })
            | (Permission::Hidden { real: outer, .. }, Permission::Hidden { real: inner, .. }) => {
                inner.starts_with(outer)
            }
            (one, other) => one == other,
        };
        self.step == other.step && is_covered
    }
}
