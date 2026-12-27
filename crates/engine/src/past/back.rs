//! Brings the project of an earlier run back: writes its files again. What the user has now
//! is kept first, as a version of its own, so there is always a way back.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::steps_now;
use crate::approval::visible;
use crate::history::{self, LAYOUT, Texts, Version};
use crate::ledger::{Ledger, NewPast, Past};
use crate::manifest::FILE;
use crate::project::Project;
use crate::proposal::writing::{Edit, Edits};
use crate::recipe::Data;
use crate::scout::Scout;
use crate::store::{Store, if_exists};
use crate::views;

/// How the folder with the files from before begins. No branch can have a name with a capital
/// letter.
pub const RUN: &str = "Run-";

/// What would be written.
pub struct Back {
    past: Past,
    edits: Vec<Edit>,
    /// Files that are there now and were not in that run. They stay.
    pub stays: BTreeSet<String>,
    /// What cannot come back, because the history has no text of it.
    pub missing: BTreeSet<String>,
}

/// What the project is now.
#[derive(Clone, Copy)]
pub struct Present<'a> {
    pub folder: &'a Path,
    /// Nothing if it has mistakes.
    pub project: Option<&'a Project>,
    /// Nothing if nobody may look at it.
    pub data: Option<&'a Data>,
}

impl Back {
    /// `old` is the opened project of `version`.
    pub fn new(
        past: &Past,
        version: &Version,
        old: &Project,
        now: Present<'_>,
        store: &Store,
    ) -> Result<Self, String> {
        let named = history::names(old);
        let scout = Scout::default();
        let mut edits = Vec::new();
        let mut missing = version.left_out().clone();
        // The project file is the last, so that nothing names a file that is not there yet.
        let files = version.files().keys().filter(|name| *name != FILE);
        for name in files.chain([&FILE.to_owned()]) {
            let shown = visible(name);
            // A project can come with a history that somebody made up.
            let is_ours = name == FILE
                || is_in(name, LAYOUT)
                || is_in(name, views::FOLDER)
                || named
                    .iter()
                    .any(|named| named == name || is_in(name, named));
            let is_hidden = name.split('/').any(|part| part.starts_with('.'))
                || scout.is_hidden_place(now.folder, name).unwrap_or(true);
            if !is_ours || is_hidden {
                missing.insert(name.clone());
                continue;
            }
            let path = now.folder.join(name);
            let before = if_exists(fs::read(&path));
            let before = before.map_err(|error| format!("could not read `{shown}`: {error}"))?;
            let text = version.text(store, name)?;
            if before.as_ref() != Some(&text) {
                edits.push(Edit {
                    path: name.clone(),
                    before,
                    now: text,
                    could_start: None,
                    starts: None,
                });
            }
        }
        let present = now.project.and_then(|project| history::now(project).ok());
        let present = present.map(|texts| texts.files).unwrap_or_default();
        let stays = present.into_keys();
        let stays = stays.filter(|name| !version.files().contains_key(name));
        Ok(Self {
            past: past.clone(),
            edits,
            stays: stays.filter(|name| !is_in(name, LAYOUT)).collect(),
            missing,
        })
    }

    /// The files that would get another text, and those that are not there now.
    pub fn files(&self) -> (Vec<&str>, Vec<&str>) {
        let (changed, new): (Vec<_>, Vec<_>) =
            self.edits.iter().partition(|edit| edit.before.is_some());
        (
            changed.into_iter().map(|edit| &edit.path[..]).collect(),
            new.into_iter().map(|edit| &edit.path[..]).collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }

    /// Says which question this answers: it is another one as soon as a file is different.
    pub fn id(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        for edit in &self.edits {
            let before = edit.before.as_deref().unwrap_or_default();
            for part in [edit.path.as_bytes(), before, &edit.now] {
                hasher.update(&(part.len() as u64).to_le_bytes());
                hasher.update(part);
            }
            hasher.update(&[u8::from(edit.before.is_some())]);
        }
        hasher.finalize().to_string()
    }

    /// Writes the files. Returns where the versions from before are. All of them are written,
    /// or none.
    pub fn write(
        &self,
        home: &Path,
        now: Present<'_>,
        store: &Store,
        ledger: &mut Ledger,
    ) -> Result<PathBuf, String> {
        let edits = Edits {
            home,
            folder: now.folder,
            all: &self.edits,
            again: "Look at that run again",
        };
        let alone = edits.alone(store)?;
        let kept = self.keep(now, store, ledger);
        kept.map_err(|why| {
            format!(
                "nothing was changed, because the project as it is now could not be kept: {why}"
            )
        })?;
        edits.write(&format!("{RUN}{}", self.past.id), store, &alone, |_| ())
    }

    /// Puts the project as it is now into the list of runs, unless it is there already.
    fn keep(&self, now: Present<'_>, store: &Store, ledger: &mut Ledger) -> Result<(), String> {
        let texts = match now.project {
            Some(project) => history::now(project).map_err(|error| error.to_string())?,
            // With mistakes, nobody knows what belongs to it. So at least what changes.
            None => {
                let changed = self.edits.iter();
                let changed =
                    changed.filter_map(|edit| Some((edit.path.clone(), edit.before.clone()?)));
                let mut files: BTreeMap<String, Vec<u8>> = changed.collect();
                let text = if_exists(fs::read(now.folder.join(FILE)));
                if let Some(text) = text.map_err(|error| error.to_string())? {
                    files.insert(FILE.to_owned(), text);
                }
                Texts {
                    files,
                    left_out: BTreeSet::new(),
                }
            }
        };
        let version = texts
            .keep(store)
            .map_err(|error: io::Error| error.to_string())?;
        let problem = |error: rusqlite::Error| error.to_string();
        let last = ledger.pasts(None, 1).map_err(problem)?.pop();
        if last.is_some_and(|last| last.project == version) {
            return Ok(());
        }
        let steps = now
            .project
            .map(|project| steps_now(project, now.data, store, ledger));
        let steps = steps.transpose().map_err(problem)?.unwrap_or_default();
        let new = NewPast {
            project: &version,
            started: SystemTime::now(),
            given: false,
            before: Some(self.past.id),
        };
        let id = ledger.begin_past(&new).map_err(problem)?;
        ledger
            .end_past(id, Duration::ZERO, None, &steps)
            .map_err(problem)
    }
}

/// Whether a file is in this folder of the project.
fn is_in(file: &str, folder: &str) -> bool {
    file.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}
