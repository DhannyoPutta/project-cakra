//! Hashes files and whole folders.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::command::Type;

/// Programs write these while they read a folder. They are not its content.
const NOT_CONTENT: &[&str] = &["__pycache__", ".cakrawala"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Belongs {
    /// Part of the project. A link to a file counts as that file.
    ToUser,
    /// A result. It has to stand on its own, so links are refused.
    ToStore,
}

struct Entry {
    /// Relative, with `/` on every system. A folder ends in `/`.
    name: String,
    path: PathBuf,
    bytes: u64,
    modified: SystemTime,
}

/// A hash of the content. It depends on the names inside a folder, but not on
/// the name of the file or folder itself.
pub fn hash(path: &Path, belongs: Belongs) -> io::Result<String> {
    if !fs::metadata(path)
        .map_err(|error| named(path, error))?
        .is_dir()
    {
        return hash_file(path);
    }
    let mut hasher = blake3::Hasher::new();
    for entry in list(path, belongs)? {
        hasher.update(&(entry.name.len() as u64).to_le_bytes());
        hasher.update(entry.name.as_bytes());
        if !entry.name.ends_with('/') {
            hasher.update(hash_file(&entry.path)?.as_bytes());
        }
    }
    Ok(hasher.finalize().to_string())
}

/// Reads the file piece by piece, so its size does not matter for memory.
fn hash_file(path: &Path) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    File::open(path)
        .and_then(|file| hasher.update_reader(file).map(|_| ()))
        .map_err(|error| named(path, error))?;
    Ok(hasher.finalize().to_string())
}

/// The size of a result, or an error if it is not what `kind` says.
pub fn size(path: &Path, kind: &Type) -> io::Result<u64> {
    let found = fs::symlink_metadata(path)?;
    let wrong = |what: &str| {
        let expected = kind.describe();
        Err(io::Error::other(format!("it is {what} and not {expected}")))
    };
    if found.is_symlink() {
        return wrong("a link");
    }
    match (kind, found.is_dir()) {
        (Type::Folder, true) => {
            let entries = list(path, Belongs::ToStore)?;
            Ok(entries.iter().map(|entry| entry.bytes).sum())
        }
        (Type::Folder, false) => wrong("a file"),
        (_, true) => wrong("a folder"),
        (_, false) if !found.is_file() => wrong("something special"),
        (_, false) => Ok(found.len()),
    }
}

/// Names, sizes and times: enough to notice that a program changed a result, and
/// much faster than hashing it.
#[derive(PartialEq, Eq)]
pub struct Look(Vec<(String, u64, SystemTime)>);

pub fn look(result: &Path) -> io::Result<Look> {
    let found = fs::symlink_metadata(result)?;
    if !found.is_dir() {
        return Ok(Look(vec![(String::new(), found.len(), found.modified()?)]));
    }
    let entries = list(result, Belongs::ToStore)?.into_iter();
    let look = entries.map(|entry| (entry.name, entry.bytes, entry.modified));
    Ok(Look(look.collect()))
}

/// Makes sure a result is on the disk and not only in memory, and that a later
/// step cannot change it by accident.
pub fn settle(path: &Path) -> io::Result<()> {
    if fs::metadata(path)?.is_dir() {
        for entry in list(path, Belongs::ToStore)? {
            if !entry.name.ends_with('/') {
                settle_file(&entry.path)?;
            }
        }
        return Ok(());
    }
    settle_file(path)
}

fn settle_file(path: &Path) -> io::Result<()> {
    let found = fs::metadata(path)?;
    // The other name may be a file of the user, and must not change with ours.
    // Rust cannot see this on Windows.
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&found) > 1 {
        let folder = path.parent().ok_or(io::ErrorKind::NotFound)?;
        let copy = tempfile::NamedTempFile::new_in(folder)?;
        io::copy(&mut File::open(path)?, &mut copy.as_file())?;
        copy.persist(path)?;
        return settle_file(path);
    }
    let mut permissions = found.permissions();
    // A program may have done this already, and then Windows cannot sync it.
    if !permissions.readonly() {
        fs::OpenOptions::new().write(true).open(path)?.sync_all()?;
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

/// Everything in a folder, sorted by name.
fn list(folder: &Path, belongs: Belongs) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    let mut waiting = vec![(String::new(), folder.to_owned())];
    while let Some((prefix, folder)) = waiting.pop() {
        for file in fs::read_dir(&folder).map_err(|error| named(&folder, error))? {
            let path = file?.path();
            let refuse = |reason: &str| {
                let shown = path.display();
                Err(io::Error::other(format!("`{shown}` {reason}")))
            };
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                return refuse("has a name that is not valid text");
            };
            if belongs == Belongs::ToUser && NOT_CONTENT.contains(&name) {
                continue;
            }
            let mut found = fs::symlink_metadata(&path).map_err(|error| named(&path, error))?;
            if found.is_symlink() {
                if belongs == Belongs::ToStore {
                    return refuse("is a link, and a result has to contain the file itself");
                }
                found = fs::metadata(&path).map_err(|error| named(&path, error))?;
                if found.is_dir() {
                    return refuse("is a link to a folder, which is not supported");
                }
            }
            if found.is_dir() {
                let name = format!("{prefix}{name}/");
                waiting.push((name.clone(), path.clone()));
                entries.push(Entry {
                    name,
                    path,
                    bytes: 0,
                    modified: SystemTime::UNIX_EPOCH,
                });
            } else if found.is_file() {
                entries.push(Entry {
                    name: format!("{prefix}{name}"),
                    bytes: found.len(),
                    modified: found.modified()?,
                    path,
                });
            } else {
                return refuse("is not a normal file");
            }
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

fn named(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("folder");
        for (path, content) in files {
            let path = folder.path().join(path);
            fs::create_dir_all(path.parent().expect("parent")).expect("create");
            fs::write(path, content).expect("write");
        }
        folder
    }

    fn hash_of(files: &[(&str, &str)]) -> String {
        hash(folder(files).path(), Belongs::ToUser).expect("hash")
    }

    #[test]
    fn a_folder_hash_notices_every_change_but_not_the_order() {
        let base = hash_of(&[("a", "1"), ("b/c", "2")]);
        assert_eq!(base, hash_of(&[("b/c", "2"), ("a", "1")]));
        for other in [
            &[("a", "1"), ("b/c", "3")][..],
            &[("a", "1"), ("b/d", "2")],
            &[("a", "1"), ("bc", "2")],
            &[("a", "1")],
            &[("a", "1"), ("b/c", "2"), ("e", "")],
        ] {
            assert_ne!(base, hash_of(other), "{other:?}");
        }
    }

    #[test]
    fn python_leftovers_are_not_content() {
        let clean = hash_of(&[("a.py", "1")]);
        assert_eq!(clean, hash_of(&[("a.py", "1"), ("__pycache__/a.pyc", "x")]));
    }

    #[cfg(unix)]
    #[test]
    fn links_count_as_their_file_and_are_refused_in_results() {
        let outside = folder(&[("real", "1")]);
        let linked = folder(&[]);
        let link = linked.path().join("a");
        std::os::unix::fs::symlink(outside.path().join("real"), &link).expect("link");
        assert_eq!(
            hash(linked.path(), Belongs::ToUser).expect("hash"),
            hash_of(&[("a", "1")])
        );
        assert!(size(linked.path(), &Type::Folder).is_err());
        assert!(size(&link, &Type::File(String::new())).is_err());
    }
}
