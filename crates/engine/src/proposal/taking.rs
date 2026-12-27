//! Finds out whether the computer went off while the user took a proposal.
//!
//! Each time has a note of its own in `taking/PLACE/` in the user's own folder, from before
//! the first file changes until after the last. A note that is still there says which files are new
//! already. Taking something else changes nothing about that, so it stays until the user
//! has put its files in order.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::BEFORE;
use crate::approval::visible;
use crate::binding;
use crate::changes::name_of_file;
use crate::files::Content;
use crate::moved;
use crate::scout::Scout;
use crate::store::{self, Store, create_private, if_exists};

const TAKING: &str = "taking";

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Note {
    /// Of the branch.
    name: String,
    /// The folder in `before`.
    before: String,
    files: BTreeMap<String, States>,
}

/// What a file can be as long as it is as before, and after that. There are several if
/// other proposals were taken since. Nothing stands for no file.
#[derive(Debug, Serialize, Deserialize)]
struct States(Vec<Option<Content>>, Vec<Content>);

/// How a file is going to change.
pub(super) struct Planned {
    pub path: String,
    /// Nothing if it is new.
    pub before: Option<Content>,
    pub now: Content,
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
pub fn interrupted(home: &Path, project_folder: &Path) -> io::Result<Vec<Interrupted>> {
    let store = Store::new(project_folder);
    let folder = folder_of(home, project_folder)?;
    if places(&folder)?.is_empty() {
        return Ok(Vec::new());
    }
    // Whoever takes something right now has not come to the end yet.
    let Some(_in_use) = store.in_use()? else {
        return Ok(Vec::new());
    };
    let mut all = Vec::new();
    for place in places(&folder)? {
        let half = match Note::read(&place) {
            Some(note) => note.look(project_folder, &store)?,
            None => None,
        };
        match half {
            Some(found) => all.push(found),
            None => store::remove(&place)?,
        }
    }
    all.sort_by(|one, other| (&one.name, &one.before).cmp(&(&other.name, &other.before)));
    Ok(all)
}

/// Where the notes about a project are, in the user's own folder. A project that comes with
/// notes of its own can say nothing with them.
fn folder_of(home: &Path, project_folder: &Path) -> io::Result<PathBuf> {
    Ok(home.join(TAKING).join(binding::place(project_folder)?))
}

/// The notes about a project.
pub(super) fn notes(home: &Path, project_folder: &Path) -> io::Result<Vec<PathBuf>> {
    places(&folder_of(home, project_folder)?)
}

/// The place of every note.
fn places(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let Some(found) = if_exists(fs::read_dir(folder))? else {
        return Ok(Vec::new());
    };
    let places = found.map(|entry| entry.map(|entry| entry.path()));
    let mut places = places.collect::<io::Result<Vec<_>>>()?;
    places.sort();
    Ok(places)
}

/// The notes of this branch are over, because there is nothing left to take.
pub(super) fn forget(home: &Path, project_folder: &Path, name: &str) -> io::Result<()> {
    let folder = folder_of(home, project_folder)?;
    if places(&folder)?.is_empty() {
        return Ok(());
    }
    // One that is being taken right now still needs its note.
    let Some(_alone) = Store::new(project_folder).alone()? else {
        return Ok(());
    };
    for place in places(&folder)? {
        if Note::read(&place).is_some_and(|note| note.name == name) {
            store::remove(&place)?;
        }
    }
    Ok(())
}

impl Note {
    /// Nothing if it is damaged.
    fn read(place: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(place).ok()?).ok()
    }

    /// Says what is about to change, and returns where. Others that are still open know
    /// after this that their files can change too, so nobody takes that for the user.
    /// Needs the store alone.
    pub fn leave(
        home: &Path,
        project_folder: &Path,
        name: &str,
        before: &Path,
        files: &[Planned],
    ) -> io::Result<PathBuf> {
        let folder = folder_of(home, project_folder)?;
        create_private(&home.join(TAKING))?;
        create_private(&folder)?;
        for place in places(&folder)? {
            let Some(mut note) = Self::read(&place) else {
                continue;
            };
            if note.heed(name, files) {
                note.save(&place)?;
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
        note.save(&place)?;
        Ok(place)
    }

    /// The old one or the new one is there at any moment.
    fn save(&self, place: &Path) -> io::Result<()> {
        let mut new = NamedTempFile::new_in(place.parent().unwrap_or(place))?;
        serde_json::to_writer(&mut new, self)?;
        new.as_file().sync_all()?;
        moved::put(new.into_temp_path(), place)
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

    /// Nothing if it is in order, or the user went on.
    fn look(&self, project_folder: &Path, store: &Store) -> io::Result<Option<Interrupted>> {
        let mut half = Interrupted {
            before: std::path::absolute(store.root().join(BEFORE).join(&self.before))?,
            name: self.name.clone(),
            changed: Vec::new(),
            same: Vec::new(),
            new: Vec::new(),
        };
        for (file, States(before, now)) in &self.files {
            let shown = name_of_file(&visible(file));
            match read_inside(project_folder, file) {
                Ok(Some(found)) if now.contains(&found) => {
                    if before.contains(&None) {
                        half.new.push(shown.clone());
                    }
                    half.changed.push(shown);
                }
                Ok(found) if before.contains(&found) => half.same.push(shown),
                _ => return Ok(None),
            }
        }
        let is_half = !half.changed.is_empty() && !half.same.is_empty();
        Ok(is_half.then_some(half))
    }
}

/// A file in the project, or nothing if there is none. Nothing outside is read.
fn read_inside(folder: &Path, file: &str) -> io::Result<Option<Content>> {
    let path = folder.join(file);
    let Some(found) = if_exists(fs::metadata(&path))? else {
        return Ok(None);
    };
    if !found.is_file() || !Scout::default().outside(&path, folder)?.is_empty() {
        return Err(io::Error::other("this is no file of the project"));
    }
    Content::read(&path, &mut |_| Ok(())).map(Some)
}
