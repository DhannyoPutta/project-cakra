//! Keeps results in `.cakrawala`, inside the project folder.
//!
//! `results/` holds the files and folders, each named by a hash of its content.
//! A step can have several.
//! `keys/` says which file belongs to which recipe. Only this part ever
//! changes, and always in one step, so a crash cannot leave half a result.
//! DuckDB writes different bytes each time, even for the same rows, so running
//! a node twice gives two files.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::{NamedTempFile, TempDir};

use crate::command::Type;
use crate::files::{self, Belongs};
use crate::recipe::{Key, Recipe};

pub struct Store {
    root: PathBuf,
}

/// A place to build a result. It is deleted unless it is saved.
pub struct Draft {
    folder: TempDir,
}

impl Draft {
    /// Where to write one of the results. It does not exist yet.
    pub fn result(&self, name: &str, kind: &Type) -> PathBuf {
        self.file(&kind.file_name(&format!("out-{name}")))
    }

    /// A place for anything else that is needed only during the run.
    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// A folder for temporary data. It does not exist yet.
    pub fn spill(&self) -> PathBuf {
        self.folder.path().join("spill")
    }
}

/// What a step gave, by the name of each result.
#[derive(Debug)]
pub struct Saved {
    pub results: BTreeMap<String, SavedResult>,
    pub recipe: Recipe,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedResult {
    pub path: PathBuf,
    pub kind: Type,
    /// A hash of the content.
    pub hash: String,
}

/// What a file in `keys/` contains.
#[derive(Serialize, Deserialize)]
struct Entry {
    results: BTreeMap<String, EntryResult>,
    recipe: Recipe,
}

#[derive(Serialize, Deserialize)]
struct EntryResult {
    hash: String,
    kind: Type,
    bytes: u64,
}

impl Store {
    /// Nothing is written until the first draft.
    pub fn new(project_folder: &Path) -> Self {
        Self {
            root: project_folder.join(".cakrawala"),
        }
    }

    /// The saved results for this key. If one is missing or has the wrong size,
    /// none of them count. Checking the content too would read all of it.
    pub fn get(&self, key: &Key) -> io::Result<Option<Saved>> {
        let Some(text) = if_exists(fs::read(self.key_path(key)))? else {
            return Ok(None);
        };
        let Ok(entry) = serde_json::from_slice::<Entry>(&text) else {
            return Ok(None);
        };
        let is_whole = |result: &EntryResult| {
            // Anything but a hash could name a file outside the store.
            blake3::Hash::from_hex(&result.hash).is_ok()
                && files::size(&self.result_path(&result.hash, &result.kind), &result.kind)
                    .is_ok_and(|bytes| bytes == result.bytes)
        };
        if entry.recipe.key() != *key || !entry.results.values().all(is_whole) {
            return Ok(None);
        }
        Ok(Some(self.saved(entry)))
    }

    fn saved(&self, entry: Entry) -> Saved {
        let result = |result: EntryResult| SavedResult {
            path: self.result_path(&result.hash, &result.kind),
            kind: result.kind,
            hash: result.hash,
        };
        Saved {
            results: entry
                .results
                .into_iter()
                .map(|(name, found)| (name, result(found)))
                .collect(),
            recipe: entry.recipe,
        }
    }

    pub fn draft(&self) -> io::Result<Draft> {
        create_private(&self.root)?;
        for folder in ["drafts", "keys", "results"] {
            let folder = self.root.join(folder);
            fs::create_dir_all(&folder)?;
            refuse_link(&folder)?;
        }
        // Keeps the folder out of the user's repository. `create_new` leaves
        // whatever is already there alone, even a link to another file.
        match fs::File::create_new(self.root.join(".gitignore")) {
            Ok(mut file) => file.write_all(b"*\n")?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        // A complete path, because an engine may work in another folder.
        let drafts = std::path::absolute(self.root.join("drafts"))?;
        Ok(Draft {
            folder: TempDir::new_in(drafts)?,
        })
    }

    /// Saves a finished draft, replacing any earlier results of this recipe.
    pub fn save(
        &self,
        recipe: &Recipe,
        draft: Draft,
        gives: &BTreeMap<String, Type>,
    ) -> io::Result<Saved> {
        let mut results = BTreeMap::new();
        for (name, kind) in gives {
            let draft_path = draft.result(name, kind);
            let bytes = files::size(&draft_path, kind)?;
            files::settle(&draft_path)?;
            let hash = files::hash(&draft_path, Belongs::ToStore)?;
            let path = self.result_path(&hash, kind);
            // Leave an intact copy alone: it may be open in another program,
            // and Windows refuses to replace an open file.
            if if_exists(files::hash(&path, Belongs::ToStore))?.as_ref() != Some(&hash) {
                remove(&path)?;
                fs::rename(&draft_path, &path)?;
            }
            let kind = kind.clone();
            results.insert(name.clone(), EntryResult { hash, kind, bytes });
        }

        let entry = Entry {
            results,
            recipe: recipe.clone(),
        };
        let key_draft = NamedTempFile::new_in(self.root.join("drafts"))?.into_temp_path();
        fs::write(&key_draft, serde_json::to_vec_pretty(&entry)?)?;
        fs::OpenOptions::new()
            .write(true)
            .open(&key_draft)?
            .sync_all()?;
        key_draft.persist(self.key_path(&recipe.key()))?;
        Ok(self.saved(entry))
    }

    /// Deletes a result that is no longer what its hash says.
    pub fn discard(&self, result: &SavedResult) -> io::Result<()> {
        remove(&result.path)
    }

    fn key_path(&self, key: &Key) -> PathBuf {
        self.root.join("keys").join(format!("{key}.json"))
    }

    /// The ending stays, because many programs go by it.
    fn result_path(&self, hash: &str, kind: &Type) -> PathBuf {
        self.root.join("results").join(kind.file_name(hash))
    }
}

/// Results can come from files that only this user may read, so nobody else may
/// look inside. On Windows the folder follows the rules of the project folder.
fn create_private(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)?;
    refuse_link(folder)?;
    // The project may have come with this folder already in it.
    #[cfg(unix)]
    fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

/// A project from someone else could contain a link here, and then our files
/// would land outside the project.
fn refuse_link(folder: &Path) -> io::Result<()> {
    if fs::symlink_metadata(folder)?.is_symlink() {
        return Err(io::Error::other(format!(
            "{} is a link to another place. Delete it, and a real folder is made instead",
            folder.display()
        )));
    }
    Ok(())
}

/// Deletes a damaged result, if there is one.
fn remove(path: &Path) -> io::Result<()> {
    let Some(found) = if_exists(fs::symlink_metadata(path))? else {
        return Ok(());
    };
    if found.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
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

    fn gives() -> BTreeMap<String, Type> {
        BTreeMap::from([("output".to_owned(), Type::Table)])
    }

    fn save(store: &Store, code: &str, content: &str) -> SavedResult {
        let draft = store.draft().expect("draft");
        fs::write(draft.result("output", &Type::Table), content).expect("write");
        let saved = store.save(&recipe(code), draft, &gives()).expect("save");
        saved.results["output"].clone()
    }

    fn files(store: &Store, folder: &str) -> usize {
        fs::read_dir(store.root.join(folder))
            .expect("folder")
            .count()
    }

    fn content(store: &Store, code: &str) -> Option<String> {
        let saved = store.get(&recipe(code).key()).expect("get")?;
        Some(fs::read_to_string(&saved.results["output"].path).expect("read"))
    }

    #[test]
    fn looking_for_a_result_creates_nothing() {
        let folder = tempfile::tempdir().expect("folder");
        assert_eq!(content(&Store::new(folder.path()), "a"), None);
        assert!(!folder.path().join(".cakrawala").exists());
    }

    #[cfg(unix)]
    #[test]
    fn other_users_cannot_look_inside() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        save(&store, "a", "one");
        let mode = fs::metadata(&store.root)
            .expect("folder")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn a_shipped_folder_cannot_redirect_writes() {
        use std::os::unix::fs::symlink;
        for link in ["", "drafts", "keys", "results"] {
            let folder = tempfile::tempdir().expect("folder");
            let outside = tempfile::tempdir().expect("folder");
            let store = Store::new(folder.path());
            if !link.is_empty() {
                fs::create_dir(&store.root).expect("create");
            }
            // Joining "" adds a slash, which would follow the link.
            let from = if link.is_empty() {
                store.root.clone()
            } else {
                store.root.join(link)
            };
            symlink(outside.path(), from).expect("link");
            assert!(store.draft().is_err(), "{link:?} is a link");
            let written = fs::read_dir(outside.path()).expect("folder").count();
            assert_eq!(written, 0, "{link:?} is a link");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_shipped_gitignore_cannot_overwrite_another_file() {
        let folder = tempfile::tempdir().expect("folder");
        let precious = folder.path().join("precious");
        fs::write(&precious, "keep me").expect("write");
        let store = Store::new(folder.path());
        fs::create_dir(&store.root).expect("create");
        std::os::unix::fs::symlink(&precious, store.root.join(".gitignore")).expect("link");
        save(&store, "a", "one");
        assert_eq!(fs::read_to_string(&precious).expect("read"), "keep me");
    }

    #[cfg(unix)]
    #[test]
    fn a_shipped_folder_is_made_private() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        fs::create_dir(&store.root).expect("create");
        fs::set_permissions(&store.root, fs::Permissions::from_mode(0o755)).expect("open up");
        save(&store, "a", "one");
        let mode = fs::metadata(&store.root)
            .expect("folder")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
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
        let result = EntryResult {
            hash: "../../secret".to_owned(),
            kind: Type::Table,
            bytes: 3,
        };
        let entry = Entry {
            results: BTreeMap::from([("output".to_owned(), result)]),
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
        let damage = |text: &str| {
            // Results are read-only, so this takes some force.
            fs::remove_file(&saved.path).expect("delete");
            fs::write(&saved.path, text).expect("damage");
        };
        damage("ha");
        assert_eq!(content(&store, "a"), None);
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));

        // Damage that does not show in the size.
        damage("wXole");
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));

        fs::write(store.key_path(&key), "{").expect("damage");
        assert_eq!(content(&store, "a"), None);
        fs::remove_file(&saved.path).expect("delete");
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));
    }
}
