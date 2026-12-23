//! What the steps of a project ask for with `allow`, and where its data is, in the
//! form that the user says yes to, and which of it an earlier yes covers.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::allow::{self, Allow};
use crate::approval::visible;
use crate::files;
use crate::project::{Kind, Project};
use crate::recipe::is_remote;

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
}

/// What the user has not agreed to yet.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct News {
    pub permissions: Vec<Asked>,
    /// Whether the user said yes to programs in a sandbox, and now there is none.
    pub sandbox_is_gone: bool,
}

/// Everything that the project asks for, in the order of the project file. Fails if
/// a data folder cannot be listed.
pub fn permissions(project: &Project) -> io::Result<Vec<Asked>> {
    let mut all = Vec::new();
    for node in &project.nodes {
        let found = match &node.kind {
            Kind::Command(command) => allowed(&command.allow),
            // What the user gave for this run needs no question.
            Kind::Data(written) if !project.given.contains(&node.name) => {
                let data = |real| Permission::Data {
                    written: written.clone(),
                    real,
                };
                data_outside(project, written)?
                    .into_iter()
                    .map(data)
                    .collect()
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
    // It could be listed later, and then the user would not have seen it all.
    files::outside(&path, &project.data_folder).map_err(|error| {
        let shown = visible(location);
        let message = format!("cannot tell where everything in `{shown}` leads: {error}");
        io::Error::new(error.kind(), message)
    })
}

impl Asked {
    /// Whether a yes to this one is also a yes to the other.
    pub(crate) fn covers(&self, other: &Self) -> bool {
        let is_covered = match (&self.permission, &other.permission) {
            (Permission::Everything, _) => true,
            (Permission::Read { real: outer, .. }, Permission::Read { real: inner, .. })
            | (Permission::Data { real: outer, .. }, Permission::Data { real: inner, .. }) => {
                inner.starts_with(outer)
            }
            (one, other) => one == other,
        };
        self.step == other.step && is_covered
    }
}
