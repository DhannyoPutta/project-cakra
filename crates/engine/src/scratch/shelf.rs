//! Keeps what somebody tries between two days: one file for each, in `.cakrawala/scratch`. That
//! is only on this computer, and no part of the project.

use std::io;

use super::Language;
use crate::store::{Store, if_exists, refuse_link, remove};

const FOLDER: &str = "scratch";

/// The longest of them, in bytes.
pub const LONGEST: usize = 256 * 1024;

/// One of them. The smaller its number, the longer it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub id: u32,
    pub language: Language,
    pub text: String,
}

fn name(id: u32, language: Language) -> String {
    format!("{id}.{}", language.ending())
}

/// All that are there. A project can come with anything in this folder, so what is no small
/// file with such a name does not count.
pub fn all(store: &Store) -> Vec<Kept> {
    if refuse_link(store.root()).is_err() {
        return Vec::new();
    }
    let files = store.everything(FOLDER).unwrap_or_default();
    let names = files.iter().filter_map(|file| file.file_name()?.to_str());
    let kept = names.filter_map(|name| {
        let (id, ending) = name.split_once('.')?;
        let id: u32 = id.parse().ok()?;
        let language = [Language::Sql, Language::Python]
            .into_iter()
            .find(|language| language.ending() == ending)?;
        (self::name(id, language) == name).then_some(())?;
        let most = LONGEST as u64 + 1;
        let text = store.read_small(&format!("{FOLDER}/{name}"), most).ok()??;
        Some(Kept { id, language, text })
    });
    let mut kept: Vec<Kept> = kept.collect();
    kept.sort_by_key(|one| one.id);
    // The same number in both languages, if someone put it there.
    kept.dedup_by_key(|one| one.id);
    kept
}

/// Writes one, in place of what had its number.
pub fn keep(store: &Store, one: &Kept) -> io::Result<()> {
    if one.text.len() > LONGEST {
        return Err(io::Error::other("it is too long"));
    }
    store.keep(FOLDER, &name(one.id, one.language), one.text.as_bytes())?;
    let other = match one.language {
        Language::Sql => Language::Python,
        Language::Python => Language::Sql,
    };
    forget_one(store, one.id, other)
}

pub fn forget(store: &Store, id: u32) -> io::Result<()> {
    forget_one(store, id, Language::Sql)?;
    forget_one(store, id, Language::Python)
}

fn forget_one(store: &Store, id: u32, language: Language) -> io::Result<()> {
    let folder = store.root().join(FOLDER);
    // They could lead anywhere.
    for folder in [store.root(), &folder] {
        if if_exists(refuse_link(folder))?.is_none() {
            return Ok(());
        }
    }
    remove(&folder.join(name(id, language)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(id: u32, language: Language, text: &str) -> Kept {
        let text = text.to_owned();
        Kept { id, language, text }
    }

    #[test]
    fn what_is_kept_is_there_the_next_time() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        assert_eq!(all(&store), []);
        assert!(!store.root().exists(), "looking makes nothing");
        let (first, second) = (
            one(2, Language::Sql, "FROM a"),
            one(10, Language::Python, "a"),
        );
        for one in [&second, &first] {
            keep(&store, one).expect("kept");
        }
        assert_eq!(all(&store), [first, second.clone()]);
        // In the other language, it is still the same one.
        let first = one(2, Language::Python, "b");
        keep(&store, &first).expect("kept");
        assert_eq!(all(&store), [first, second.clone()]);
        forget(&store, 2).expect("gone");
        forget(&store, 3).expect("was never there");
        assert_eq!(all(&store), [second]);
        let long = one(4, Language::Sql, &" ".repeat(LONGEST + 1));
        assert!(keep(&store, &long).is_err());
    }

    #[test]
    fn a_project_can_come_with_anything_there() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        keep(&store, &one(1, Language::Sql, "FROM a")).expect("kept");
        let shelf = store.root().join(FOLDER);
        for name in ["02.sql", "3.txt", "x.sql", "4", "-5.sql"] {
            std::fs::write(shelf.join(name), "FROM b").expect("write");
        }
        std::fs::create_dir(shelf.join("6.sql")).expect("a folder");
        std::fs::write(shelf.join("7.sql"), " ".repeat(LONGEST + 1)).expect("write");
        assert_eq!(all(&store).len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_read_or_deleted_through_a_link() {
        let folder = tempfile::tempdir().expect("folder");
        let outside = tempfile::tempdir().expect("folder");
        std::fs::write(outside.path().join("1.sql"), "a secret").expect("write");
        let store = Store::new(folder.path());
        keep(&store, &one(2, Language::Sql, "FROM a")).expect("kept");
        let shelf = store.root().join(FOLDER);
        std::os::unix::fs::symlink(outside.path().join("1.sql"), shelf.join("1.sql"))
            .expect("link");
        assert_eq!(all(&store).len(), 1);
        std::fs::remove_dir_all(&shelf).expect("gone");
        std::os::unix::fs::symlink(outside.path(), &shelf).expect("link");
        assert_eq!(all(&store), []);
        assert!(forget(&store, 1).is_err());
        assert!(keep(&store, &one(1, Language::Sql, "")).is_err());
        assert!(outside.path().join("1.sql").exists());
        // The folder around it can be one too.
        std::fs::remove_dir_all(store.root()).expect("gone");
        std::fs::create_dir(outside.path().join(FOLDER)).expect("a folder");
        let own = outside.path().join(FOLDER).join("1.sql");
        std::fs::write(&own, "a secret").expect("write");
        std::os::unix::fs::symlink(outside.path(), store.root()).expect("link");
        assert_eq!(all(&store), []);
        assert!(forget(&store, 1).is_err());
        assert!(own.exists());
    }
}
