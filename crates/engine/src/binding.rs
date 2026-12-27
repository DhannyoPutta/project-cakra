//! Ties what the user decided about a project to that one project (D10).
//!
//! The decision is in the user's own folder, under a name made of the place of the
//! project. It starts with a random code that is also in `.cakrawala`. Another
//! project that later sits in the same place does not have that code.

use std::collections::hash_map::RandomState;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::approval::Approvals;
use crate::programs::Programs;
use crate::store::Store;
use crate::wallet;

/// The name of the file in `.cakrawala` with the code.
const CODE: &str = "id";

/// The name for everything about the project in this folder.
pub(crate) fn place(project_folder: &Path) -> io::Result<String> {
    let folder = project_folder.canonicalize()?;
    Ok(blake3::hash(folder.as_os_str().as_encoded_bytes()).to_string())
}

/// Whoever reads and then writes this file of the user has to hold this until the end.
/// Otherwise one of two answers at the same moment would write over the other.
pub(crate) fn alone(place: &Path) -> io::Result<File> {
    if let Some(folder) = place.parent() {
        fs::create_dir_all(folder)?;
    }
    let alone = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(place.with_extension("lock"))?;
    alone.lock()?;
    Ok(alone)
}

/// The code that the project has now. It can have come with the project, so it
/// says nothing by itself.
pub(crate) fn code(project_folder: &Path) -> io::Result<Option<String>> {
    let code = Store::new(project_folder).read_small(CODE, 1024)?;
    Ok(code.filter(|code| !code.is_empty()))
}

/// The file with that code.
pub(crate) fn file(project_folder: &Path) -> PathBuf {
    Store::new(project_folder).root().join(CODE)
}

/// The code for a new decision about the project. If an earlier one still counts,
/// that is the same, so both go on. Otherwise the project gets a new code.
pub(crate) fn settle(home: &Path, project_folder: &Path) -> io::Result<String> {
    settle_with(home, project_folder, || wallet::code(home, project_folder))
}

/// The same for one that asks for the code in the wallet in its own way.
pub(crate) fn settle_with(
    home: &Path,
    project_folder: &Path,
    in_wallet: impl FnOnce() -> io::Result<Option<String>>,
) -> io::Result<String> {
    if let Some(code) = code(project_folder)? {
        let is_same = |known: Option<String>| known.as_ref() == Some(&code);
        // The approval first. If it knows the code, a wallet that nobody can read
        // is no reason to stop.
        let approvals = Approvals::new(home);
        if is_same(approvals.code(project_folder)?)
            || is_same(approvals.code_of_tries(project_folder)?)
            || is_same(Programs::new(home).code(project_folder)?)
            || is_same(in_wallet()?)
        {
            return Ok(code);
        }
    }
    let code = random();
    Store::new(project_folder).write_small(CODE, &code)?;
    Ok(code)
}

/// It only has to differ from every other one. A project was finished before we
/// made it, so it cannot know it.
pub(crate) fn random() -> String {
    let mut hasher = blake3::Hasher::new();
    for _ in 0..4 {
        let random = RandomState::new().build_hasher().finish();
        hasher.update(&random.to_le_bytes());
    }
    hasher.update(format!("{:?} {}", SystemTime::now(), std::process::id()).as_bytes());
    hasher.finalize().to_string()
}
