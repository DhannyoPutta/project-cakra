//! What an agent does not get because it is hidden: a part of its name begins with a dot,
//! as in `.env`. The user can say yes to that for their own runs, but an agent sends what
//! it sees to its company, and such files often have passwords.

use super::permissions_of_data;
use crate::approval::visible;
use crate::permission::Permission;
use crate::project::{Kind, Project};

/// Refuses hidden data, wherever it is.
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
    Ok(())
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
