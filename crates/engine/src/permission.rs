//! What the steps of a project ask for with `allow`, the hidden files they get, and
//! where the data is, in the form that the user says yes to, and which of it an
//! earlier yes covers.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::allow::{self, Allow};
use crate::approval::visible;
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
    /// Data from the web, next to something of the user that its server could find out
    /// about.
    Web { address: String },
    /// The same, next to nothing or to other data from the web.
    OnlyWeb { address: String },
    /// To ask a database with a login of the user.
    Database {
        /// The server and the user, see `Login::identity`.
        login: String,
    },
    /// Packages for the Python steps of a branch that its project does not have.
    Packages {
        /// Different when anything about them is.
        version: String,
    },
    /// To let `uv` ask a server for the packages of the Python steps. PyPI needs no yes.
    PackagesFrom {
        /// Such as `https://pypi.example`, without a login.
        server: String,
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

/// Everything that single nodes ask for, in the order of the project file. Without the
/// web and databases. Fails if a folder cannot be listed.
pub fn permissions(project: &Project) -> io::Result<Vec<Asked>> {
    let mut all = Vec::new();
    for node in &project.nodes {
        let found = match &node.kind {
            Kind::Command(command) => {
                let mut found = allowed(&command.allow);
                // Code that is in no file of the project is not hidden in one.
                let files = named_files(&project.folder, command);
                for path in files.filter(|path| !project.unsaved.contains_key(path)) {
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

/// The names of those that get something hidden.
pub(crate) fn hidden_readers(all: &[Asked]) -> BTreeSet<String> {
    let is_hidden = |asked: &&Asked| matches!(asked.permission, Permission::Hidden { .. });
    let hidden = all.iter().filter(is_hidden);
    hidden.map(|asked| asked.step.clone()).collect()
}

/// What is hidden in a file or folder that a step names.
fn hidden_file(project: &Project, path: &str) -> io::Result<Vec<Permission>> {
    let mut found = hidden(project, &project.folder, path)?;
    // A branch has a copy of what a link leads to, and only the project has the link.
    if project.is_branch() && project.data_folder.join(path).exists() {
        let name = |found: &Permission| match found {
            Permission::Hidden { written, .. } => Some(written.clone()),
            _ => None,
        };
        let known: Vec<_> = found.iter().map(name).collect();
        let mut more = hidden(project, &project.data_folder, path)?;
        more.retain(|more| !known.contains(&name(more)));
        found.extend(more);
    }
    Ok(found)
}

/// The same for data in the project. To the user, what is outside is shown as that
/// already. An agent is not asked, so for it that counts too.
fn hidden_data(project: &Project, location: &str) -> io::Result<Vec<Permission>> {
    if is_remote(location) {
        return Ok(Vec::new());
    }
    let inside = project.data_folder.canonicalize()?;
    let mut found = hidden(project, &project.data_folder, location)?;
    found.retain(|found| match found {
        Permission::Hidden { real, .. } => {
            project.scout.is_for_agent() || real.starts_with(&inside)
        }
        _ => false,
    });
    Ok(found)
}

fn hidden(project: &Project, folder: &Path, path: &str) -> io::Result<Vec<Permission>> {
    let found = project
        .scout
        .hidden(folder, path)
        .map_err(|error| cannot_tell(path, &error))?;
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
fn data_outside(project: &Project, location: &str) -> io::Result<Vec<PathBuf>> {
    if is_remote(location) {
        return Ok(Vec::new());
    }
    let path = project.data_folder.join(location);
    project
        .scout
        .outside(&path, &project.data_folder)
        .map_err(|error| cannot_tell(location, &error))
}

impl Asked {
    /// Whether a yes to this one is also a yes to the other.
    pub(crate) fn covers(&self, other: &Self) -> bool {
        match (&self.permission, &other.permission) {
            // Another file there tells nobody else anything.
            (Permission::Web { address: one }, Permission::Web { address: other })
            | (
                Permission::Web { address: one } | Permission::OnlyWeb { address: one },
                Permission::OnlyWeb { address: other },
            ) => server(one) == server(other),
            (Permission::Database { login: one }, Permission::Database { login: other }) => {
                one == other
            }
            (one, permission) => self.step == other.step && one.covers(permission),
        }
    }
}

impl Permission {
    /// Where a path of `allow` really is, if that is not the place it names.
    pub fn leads_to(&self) -> Option<String> {
        let Self::Read { written, real } = self else {
            return None;
        };
        let real = real.to_string_lossy();
        // Windows writes a place that it has looked up like this.
        let real = real.strip_prefix(r"\\?\").unwrap_or(&real);
        let named = allow::place(written).ok();
        let is_same = named.is_some_and(|named| match cfg!(windows) {
            true => {
                let named = named.to_string_lossy().to_lowercase();
                Path::new(&named) == Path::new(&real.to_lowercase())
            }
            false => named == Path::new(real),
        });
        (!is_same).then(|| real.to_owned())
    }

    fn covers(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Everything, _) => true,
            (Self::Read { real: outer, .. }, Self::Read { real: inner, .. })
            | (Self::Data { real: outer, .. }, Self::Data { real: inner, .. })
            | (Self::Hidden { real: outer, .. }, Self::Hidden { real: inner, .. }) => {
                inner.starts_with(outer)
            }
            (Self::Web { address: one }, Self::OnlyWeb { address: other }) => one == other,
            (one, other) => one == other,
        }
    }

    /// The same for a branch. Another name for the same data is the same data. But an
    /// address has to be the very same, because whoever writes one can put something in it
    /// that the server should not know.
    pub(crate) fn covers_in_a_branch(&self, other: &Self) -> bool {
        // This belongs to one program.
        *self != Self::Everything && self.covers(other)
    }
}

/// The part of an address that says which computer answers.
fn server(address: &str) -> &str {
    let start = address.find("://").map_or(0, |at| at + 3);
    let end = address[start..].find(['/', '?', '#']);
    end.map_or(address, |end| &address[..start + end])
}
