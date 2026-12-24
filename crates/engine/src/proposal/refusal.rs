//! What the user said no to for good. The proposal itself is gone then. This stays until
//! the agent proposes something else or begins the branch again, so that it hears about it
//! and does not come back with the same.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::side::Side;
use crate::binding;
use crate::branch::check_name;
use crate::moved;
use crate::store::{create_private, if_exists};

/// Raise this when the file looks different. Older ones are gone then.
const VERSION: u32 = 1;

/// In the user's own folder: `refused/PLACE/NAME.json`.
const REFUSED: &str = "refused";

/// The most that the user can say about it, in characters.
pub const LONGEST: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Refusal {
    version: u32,
    /// The code of the project. Another one can sit in the same place later.
    code: Option<String>,
    /// The words of the user, if there are any.
    pub why: Option<String>,
    /// What was refused.
    there: Side,
}

fn file(home: &Path, project_folder: &Path, name: &str) -> io::Result<PathBuf> {
    check_name(name).map_err(io::Error::other)?;
    let folder = home.join(REFUSED).join(binding::place(project_folder)?);
    Ok(folder.join(format!("{name}.json")))
}

impl Refusal {
    pub(super) fn new(project_folder: &Path, why: Option<String>, there: Side) -> io::Result<Self> {
        Ok(Self {
            version: VERSION,
            code: binding::code(project_folder)?,
            why,
            there,
        })
    }

    pub(super) fn save(&self, home: &Path, project_folder: &Path, name: &str) -> io::Result<()> {
        let file = file(home, project_folder, name)?;
        let folder = file.parent().unwrap_or(home);
        create_private(folder)?;
        let mut draft = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&mut draft, self)?;
        moved::put(draft.into_temp_path(), &file)
    }

    /// The last one of a branch with this name.
    pub(crate) fn of(home: &Path, project_folder: &Path, name: &str) -> io::Result<Option<Self>> {
        let Some(text) = if_exists(fs::read(file(home, project_folder, name)?))? else {
            return Ok(None);
        };
        let code = binding::code(project_folder)?;
        let found: Option<Self> = serde_json::from_slice(&text).ok();
        Ok(found.filter(|found| found.version == VERSION && found.code == code))
    }

    pub(crate) fn is_about(&self, there: &Side) -> bool {
        self.there == *there
    }

    pub(crate) fn forget(home: &Path, project_folder: &Path, name: &str) -> io::Result<()> {
        if_exists(fs::remove_file(file(home, project_folder, name)?)).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_one_is_saved_while_somebody_reads_the_last() {
        let (home, project) = (tempfile::tempdir(), tempfile::tempdir());
        let (home, project) = (home.expect("folder"), project.expect("folder"));
        let save = |why: &str| {
            let refusal = Refusal::new(project.path(), Some(why.to_owned()), Side::default());
            let refusal = refusal.expect("a refusal");
            refusal.save(home.path(), project.path(), "a")
        };
        save("one").expect("first");
        let place = file(home.path(), project.path(), "a").expect("a place");
        let _open = fs::File::open(place).expect("open");
        save("two").expect("second");
        let found = Refusal::of(home.path(), project.path(), "a").expect("readable");
        assert_eq!(found.expect("one").why.as_deref(), Some("two"));
    }
}
