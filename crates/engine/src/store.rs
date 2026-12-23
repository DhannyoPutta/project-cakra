//! Keeps results in `.cakrawala`, inside the project folder.
//!
//! `results/` holds the files, each named by a hash of its content.
//! `keys/` says which file belongs to which recipe. Only this part ever
//! changes, and always in one step, so a crash cannot leave half a result.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::TempPath;

use crate::recipe::{Key, Recipe, hash_file};

pub struct Store {
    root: PathBuf,
}

#[derive(Debug)]
pub struct Saved {
    pub path: PathBuf,
    /// A hash of the file's content.
    pub result: String,
    pub recipe: Recipe,
}

/// What a file in `keys/` contains.
#[derive(Serialize, Deserialize)]
struct Entry {
    result: String,
    bytes: u64,
    recipe: Recipe,
}

impl Store {
    /// Nothing is written until the first draft.
    pub fn new(project_folder: &Path) -> Self {
        Self {
            root: project_folder.join(".cakrawala"),
        }
    }

    /// The saved result for this key. A missing file or one of the wrong size
    /// counts as no result. Checking the content too would read all of it.
    pub fn get(&self, key: &Key) -> io::Result<Option<Saved>> {
        let Some(text) = if_exists(fs::read(self.key_path(key)))? else {
            return Ok(None);
        };
        let Ok(entry) = serde_json::from_slice::<Entry>(&text) else {
            return Ok(None);
        };
        // Anything but a hash could name a file outside the store.
        if blake3::Hash::from_hex(&entry.result).is_err() {
            return Ok(None);
        }
        let path = self.result_path(&entry.result);
        let size = if_exists(fs::metadata(&path))?.map(|file| file.len());
        if size != Some(entry.bytes) || entry.recipe.key() != *key {
            return Ok(None);
        }
        Ok(Some(Saved {
            path,
            result: entry.result,
            recipe: entry.recipe,
        }))
    }

    /// An empty file to write a result into. It is deleted unless it is saved.
    pub fn draft(&self) -> io::Result<TempPath> {
        for folder in ["drafts", "keys", "results"] {
            fs::create_dir_all(self.root.join(folder))?;
        }
        // Keeps the folder out of the user's repository.
        fs::write(self.root.join(".gitignore"), "*\n")?;
        let file = tempfile::NamedTempFile::new_in(self.root.join("drafts"))?;
        Ok(file.into_temp_path())
    }

    /// Saves a finished draft, replacing any earlier result of this recipe.
    pub fn save(&self, recipe: &Recipe, draft: TempPath) -> io::Result<Saved> {
        let bytes = sync(&draft)?;
        let result = hash_file(&draft)?;
        let path = self.result_path(&result);
        // Leave an intact copy alone: it may be open in another program, and
        // Windows refuses to replace an open file.
        if if_exists(hash_file(&path))?.as_ref() != Some(&result) {
            draft.persist(&path)?;
        }

        let entry = Entry {
            result,
            bytes,
            recipe: recipe.clone(),
        };
        let key_draft = self.draft()?;
        fs::write(&key_draft, serde_json::to_vec_pretty(&entry)?)?;
        sync(&key_draft)?;
        key_draft.persist(self.key_path(&recipe.key()))?;
        Ok(Saved {
            path,
            result: entry.result,
            recipe: entry.recipe,
        })
    }

    fn key_path(&self, key: &Key) -> PathBuf {
        self.root.join("keys").join(format!("{key}.json"))
    }

    fn result_path(&self, result: &str) -> PathBuf {
        self.root.join("results").join(result)
    }
}

/// Makes sure the file is on the disk and not only in memory. Returns its size.
fn sync(path: &Path) -> io::Result<u64> {
    let file = fs::OpenOptions::new().write(true).open(path)?;
    file.sync_all()?;
    Ok(file.metadata()?.len())
}

fn if_exists<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(code: &str) -> Recipe {
        serde_json::from_value(serde_json::json!({ "code": code })).expect("recipe")
    }

    fn save(store: &Store, code: &str, content: &str) -> Saved {
        let draft = store.draft().expect("draft");
        fs::write(&draft, content).expect("write");
        store.save(&recipe(code), draft).expect("save")
    }

    fn files(store: &Store, folder: &str) -> usize {
        fs::read_dir(store.root.join(folder))
            .expect("folder")
            .count()
    }

    fn content(store: &Store, code: &str) -> Option<String> {
        let saved = store.get(&recipe(code).key()).expect("get")?;
        Some(fs::read_to_string(saved.path).expect("read"))
    }

    #[test]
    fn looking_for_a_result_creates_nothing() {
        let folder = tempfile::tempdir().expect("folder");
        assert_eq!(content(&Store::new(folder.path()), "a"), None);
        assert!(!folder.path().join(".cakrawala").exists());
    }

    #[test]
    fn a_new_result_replaces_the_old_one() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        save(&store, "a", "one");
        save(&store, "a", "two");
        let reopened = Store::new(folder.path());
        assert_eq!(content(&reopened, "a").as_deref(), Some("two"));
    }

    #[test]
    fn equal_results_are_kept_once() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        save(&store, "a", "same");
        save(&store, "b", "same");
        assert_eq!((files(&store, "results"), files(&store, "keys")), (1, 2));
        assert_eq!(files(&store, "drafts"), 0);
    }

    #[test]
    fn an_unsaved_draft_disappears() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        drop(store.draft().expect("draft"));
        assert_eq!(files(&store, "drafts"), 0);
    }

    #[test]
    fn an_entry_cannot_point_outside_the_store() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        save(&store, "a", "inside");
        fs::write(folder.path().join("secret"), "abc").expect("write");
        let entry = Entry {
            result: "../../secret".to_owned(),
            bytes: 3,
            recipe: recipe("a"),
        };
        let text = serde_json::to_vec(&entry).expect("json");
        fs::write(store.key_path(&recipe("a").key()), text).expect("write");
        assert_eq!(content(&store, "a"), None);
    }

    #[test]
    fn a_damaged_result_counts_as_missing_and_can_be_repaired() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let key = recipe("a").key();

        let saved = save(&store, "a", "whole");
        fs::write(&saved.path, "ha").expect("damage");
        assert_eq!(content(&store, "a"), None);
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));

        fs::write(&saved.path, "wXole").expect("damage without changing the size");
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));

        fs::write(store.key_path(&key), "{").expect("damage");
        assert_eq!(content(&store, "a"), None);
        fs::remove_file(&saved.path).expect("delete");
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));
    }
}
