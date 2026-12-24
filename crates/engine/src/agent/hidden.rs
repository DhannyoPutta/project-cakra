//! What an agent does not get because it is hidden: a part of its name begins with a dot,
//! as in `.env`. The user can say yes to that for their own runs, but an agent sends what
//! it sees to its company, and such files often have passwords.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use super::permissions_of_data;
use crate::approval::visible;
use crate::files;
use crate::permission::{Permission, hidden_readers, permissions};
use crate::project::{Kind, Project};

/// Refuses hidden data, wherever it is. The steps of a branch can also not have hidden
/// code, because their code is shown.
pub(super) fn refuse(project: &Project) -> Result<(), String> {
    let refused = |step: &str, path: &str| {
        Err(format!(
            "`{step}` reads `{}`, which is hidden, because a part of its name begins with a dot",
            visible(path)
        ))
    };
    let asked = permissions_of_data(project).map_err(|error| error.to_string())?;
    for asked in &asked {
        if let Permission::Hidden { written, .. } = &asked.permission {
            return refused(&asked.step, written);
        }
    }
    for node in project.nodes.iter().filter(|_| project.is_branch()) {
        if let Some(path) = code(&node.kind).filter(|path| files::is_hidden(Path::new(path))) {
            return refused(&node.name, path);
        }
    }
    Ok(())
}

/// The steps that read something hidden. The user said yes to that for the program, and it
/// runs for an agent only as the user knows it. What it prints and why it failed stay with
/// the user, because programs put there whatever they have.
///
/// Its rows are shown all the same, and those of the steps after it. Otherwise a project
/// that gets its data with a key from `.env` would be closed to agents. To change that,
/// `Asking::rows` has to refuse these steps and all that come after them.
pub(super) fn readers(project: &Project) -> io::Result<BTreeSet<String>> {
    Ok(hidden_readers(&permissions(project)?))
}

/// The file with the code of a step, unless it is a program that is not Python.
pub(super) fn code(kind: &Kind) -> Option<&str> {
    match kind {
        Kind::Sql { path, .. } => Some(path),
        Kind::Remote(remote) => Some(&remote.path),
        Kind::Command(command) => command.python.as_ref().map(|python| &python.code[..]),
        Kind::Data(_) => None,
    }
}
