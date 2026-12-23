//! What the steps of a project ask for with `allow`, in the form that the user says
//! yes to, and which of it an earlier yes covers.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::allow;
use crate::project::{Kind, Project};

/// Something that one step may do and others may not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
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
}

/// What the user has not agreed to yet.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct News {
    pub permissions: Vec<Asked>,
    /// Whether the user said yes to programs in a sandbox, and now there is none.
    pub sandbox_is_gone: bool,
}

/// Everything that the steps ask for, in the order of the project file.
pub fn permissions(project: &Project) -> Vec<Asked> {
    let mut all = Vec::new();
    for node in &project.nodes {
        let Kind::Command(command) = &node.kind else {
            continue;
        };
        let allow = &command.allow;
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
        let found = words.map(|(_, permission)| permission).chain(paths);
        all.extend(found.map(|permission| Asked {
            step: node.name.clone(),
            permission,
        }));
    }
    all
}

impl Asked {
    /// Whether a yes to this one is also a yes to the other.
    pub(crate) fn covers(&self, other: &Self) -> bool {
        let is_covered = match (&self.permission, &other.permission) {
            (Permission::Everything, _) => true,
            (Permission::Read { real: outer, .. }, Permission::Read { real: inner, .. }) => {
                inner.starts_with(outer)
            }
            (one, other) => one == other,
        };
        self.step == other.step && is_covered
    }
}
