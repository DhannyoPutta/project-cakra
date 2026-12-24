//! Finds out whether the computer went off while the user took a proposal.
//!
//! Each time has a note of its own in `.cakrawala/taking/`, from before the first file
//! changes until after the last. A note that is still there says which files are new
//! already. Taking something else changes nothing about that, so it stays until the user
//! has put its files in order.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::BEFORE;
use crate::approval::visible;
use crate::binding;
use crate::branch::check_name;
use crate::changes::name_of_file;
use crate::files::{self, Belongs};
use crate::scout::Scout;
use crate::store::{self, Draft, ROOT, Store, if_exists};

const TAKING: &str = "taking";
/// The most of a note to read, in bytes.
const LONGEST: u64 = 16 * 1024 * 1024;
/// How many notes count. A project can come with any number of them.
const MOST: usize = 100;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Note {
    /// Of the branch.
    name: String,
    /// The folder in `before`.
    before: String,
    files: BTreeMap<String, States>,
}

/// The hashes that a file has as long as it is as before, and those that it has after
/// that. There are several if other proposals were taken since. Nothing stands for no
/// file.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct States(Vec<Option<String>>, Vec<String>);

/// How a file is going to change.
pub(super) struct Planned {
    pub path: String,
    /// A hash, or nothing if it is new.
    pub before: Option<String>,
    pub now: String,
}

/// A proposal that was taken only in part, because the program could not go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interrupted {
    pub name: String,
    /// The files that are as in the proposal, and those that are as before.
    pub changed: Vec<String>,
    pub same: Vec<String>,
    /// Those of `changed` that did not exist before.
    pub new: Vec<String>,
    /// Where the versions from before are.
    pub before: PathBuf,
}

/// Those that were interrupted, unless the user has put one in order since or went on with
/// the files. After that, the note about it is gone.
pub fn interrupted(project_folder: &Path) -> io::Result<Vec<Interrupted>> {
    let store = Store::new(project_folder);
    if notes(&store)?.is_empty() {
        return Ok(Vec::new());
    }
    // Whoever takes something right now has not come to the end yet.
    let Some(_in_use) = store.in_use()? else {
        return Ok(Vec::new());
    };
    let mut all = Vec::new();
    for (place, note) in notes(&store)? {
        match note.look(project_folder, &store)? {
            Some(found) => all.push(found),
            None => store::remove(&place)?,
        }
    }
    all.sort_by(|one, other| (&one.name, &one.before).cmp(&(&other.name, &other.before)));
    Ok(all)
}

/// Every note that can be one of ours, with its place. The project may have come with
/// others, and nobody has said yes to anything.
fn notes(store: &Store) -> io::Result<Vec<(PathBuf, Note)>> {
    let folder = store.root().join(TAKING);
    let found = if_exists(fs::symlink_metadata(&folder))?;
    if !found.is_some_and(|found| found.is_dir()) {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(&folder)? {
        names.extend(entry?.file_name().into_string().ok());
    }
    names.sort();
    names.truncate(MOST);
    let mut notes = Vec::new();
    for name in names {
        let text = store.read_small(&format!("{TAKING}/{name}"), LONGEST)?;
        let note = serde_json::from_str::<Note>(&text.unwrap_or_default()).ok();
        let note = note.filter(Note::can_be_ours);
        notes.extend(note.map(|note| (folder.join(&name), note)));
    }
    Ok(notes)
}

impl Note {
    /// Says what is about to change, and returns where. Others that are still open know
    /// after this that their files can change too, so nobody takes that for the user.
    /// Needs the store alone.
    pub fn leave(
        store: &Store,
        draft: &Draft,
        name: &str,
        before: &Path,
        files: &[Planned],
    ) -> io::Result<PathBuf> {
        let folder = store.root().join(TAKING);
        let found = if_exists(fs::symlink_metadata(&folder))?;
        if !found.is_some_and(|found| found.is_dir()) {
            store::remove(&folder)?;
            fs::create_dir(&folder)?;
        }
        for (place, mut note) in notes(store)? {
            if note.heed(name, files) {
                note.save(draft, &place)?;
            }
        }
        let states = |file: &Planned| States(vec![file.before.clone()], vec![file.now.clone()]);
        let files = files.iter().map(|file| (file.path.clone(), states(file)));
        let before = before.file_name().unwrap_or_default().to_string_lossy();
        let note = Self {
            name: name.to_owned(),
            before: before.into_owned(),
            files: files.collect(),
        };
        let place = folder.join(binding::random());
        note.save(draft, &place)?;
        Ok(place)
    }

    /// The old one or the new one is there at any moment.
    fn save(&self, draft: &Draft, place: &Path) -> io::Result<()> {
        let new = draft.file("note");
        super::write_new(&new, &serde_json::to_vec(self)?)?;
        fs::rename(new, place)
    }

    /// Takes these changes along. Returns whether anything is different now.
    fn heed(&mut self, name: &str, files: &[Planned]) -> bool {
        let mut is_other = false;
        for file in files {
            let Some(States(before, now)) = self.files.get_mut(&file.path) else {
                continue;
            };
            let is_changed = file.before.as_ref().is_some_and(|it| now.contains(it));
            let is_known = is_changed || before.contains(&file.before);
            let new = Some(file.now.clone());
            if !is_known || now.contains(&file.now) || before.contains(&new) {
                continue;
            }
            // The same branch puts its own files in order.
            match is_changed || name == self.name {
                true => now.push(file.now.clone()),
                false => before.push(new),
            }
            is_other = true;
        }
        is_other
    }

    fn can_be_ours(&self) -> bool {
        let is_inside = |file: &String| {
            files::inside(file).is_ok_and(|parts| !parts[0].eq_ignore_ascii_case(ROOT))
        };
        check_name(&self.name).is_ok()
            && !self.before.starts_with('.')
            && !self.before.contains(['/', '\\'])
            && self.files.keys().all(is_inside)
    }

    /// Nothing if it is in order, or the user went on.
    fn look(&self, project_folder: &Path, store: &Store) -> io::Result<Option<Interrupted>> {
        let mut found = Interrupted {
            before: std::path::absolute(store.root().join(BEFORE).join(&self.before))?,
            name: self.name.clone(),
            changed: Vec::new(),
            same: Vec::new(),
            new: Vec::new(),
        };
        for (file, States(before, now)) in &self.files {
            let shown = name_of_file(&visible(file));
            match hash_inside(project_folder, file) {
                Ok(Some(hash)) if now.contains(&hash) => {
                    if before.contains(&None) {
                        found.new.push(shown.clone());
                    }
                    found.changed.push(shown);
                }
                Ok(hash) if before.contains(&hash) => found.same.push(shown),
                _ => return Ok(None),
            }
        }
        let is_half = !found.changed.is_empty() && !found.same.is_empty();
        Ok(is_half.then_some(found))
    }
}

/// Of a file in the project, or nothing if there is none. Nothing outside is read.
fn hash_inside(folder: &Path, file: &str) -> io::Result<Option<String>> {
    let path = folder.join(file);
    let Some(found) = if_exists(fs::metadata(&path))? else {
        return Ok(None);
    };
    if !found.is_file() || !Scout::default().outside(&path, folder)?.is_empty() {
        return Err(io::Error::other("this is no file of the project"));
    }
    files::hash(&path, Belongs::ToUser).map(Some)
}
