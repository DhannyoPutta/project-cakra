//! How much disk the files of a step take right now. Only looks, and follows no
//! links.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::approval::visible;

/// A folder can be about to get its rights, or on Windows to disappear.
const MOMENT: Duration = Duration::from_millis(50);

/// Looks at the same file or folder again and again.
#[derive(Default)]
pub(crate) struct Scale {
    /// The bytes in each folder and everything below it, when it was last read.
    folders: BTreeMap<PathBuf, u64>,
}

/// One look.
struct Look<'a> {
    before: &'a BTreeMap<PathBuf, u64>,
    now: BTreeMap<PathBuf, u64>,
    /// Files with several names that were counted already. They are there once.
    counted: BTreeSet<(u64, u64)>,
}

impl Scale {
    /// The bytes that it takes. What is gone takes none, and a folder that cannot
    /// be read counts as it was before. Without a before, nobody could tell how
    /// large it gets, so that is an error.
    pub fn weigh(&mut self, place: &Path) -> Result<u64, String> {
        let mut look = Look {
            before: &self.folders,
            now: BTreeMap::new(),
            counted: BTreeSet::new(),
        };
        let bytes = look.at(place)?;
        self.folders = look.now;
        Ok(bytes)
    }
}

impl Look<'_> {
    fn at(&mut self, path: &Path) -> Result<u64, String> {
        match fs::symlink_metadata(path) {
            Ok(found) if !found.is_dir() => Ok(self.file(&found)),
            // Finds out what is wrong, if anything is.
            _ => self.folder(path),
        }
    }

    fn file(&mut self, file: &fs::Metadata) -> u64 {
        let is_new = second_name(file).is_none_or(|name| self.counted.insert(name));
        if is_new { taken(file) } else { 0 }
    }

    fn folder(&mut self, folder: &Path) -> Result<u64, String> {
        for is_last in [false, true] {
            let error = match self.inside(folder)? {
                Ok(bytes) => {
                    self.now.insert(folder.to_owned(), bytes);
                    return Ok(bytes);
                }
                Err(error) if is_gone(&error) => return Ok(0),
                Err(error) => error,
            };
            if let Some(bytes) = self.as_before(folder) {
                return Ok(bytes);
            }
            if is_last {
                let folder = folder.to_string_lossy();
                return Err(format!(
                    "nobody can tell how much it writes to disk, because the folder `{}` cannot be read: {error}",
                    visible(&folder)
                ));
            }
            thread::sleep(MOMENT);
        }
        Ok(0)
    }

    /// The inner error is about this folder, and the outer one about another one
    /// in it.
    fn inside(&mut self, folder: &Path) -> Result<io::Result<u64>, String> {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => return Ok(Err(error)),
        };
        let mut bytes = 0;
        for entry in entries {
            let path = match entry {
                Ok(entry) => entry.path(),
                Err(error) => return Ok(Err(error)),
            };
            bytes += match fs::symlink_metadata(&path) {
                Ok(found) if found.is_dir() => self.folder(&path)?,
                Ok(found) => self.file(&found),
                // On Windows, a file can refuse this by itself while it is deleted.
                Err(error) if is_gone(&error) || cfg!(windows) => 0,
                // A folder can show its names and nothing more.
                Err(error) => return Ok(Err(error)),
            };
        }
        Ok(Ok(bytes))
    }

    fn as_before(&mut self, folder: &Path) -> Option<u64> {
        let bytes = *self.before.get(folder)?;
        let inside = self.before.range(folder.to_owned()..);
        let inside = inside.take_while(|(path, _)| path.starts_with(folder));
        self.now
            .extend(inside.map(|(path, bytes)| (path.clone(), *bytes)));
        Some(bytes)
    }
}

/// A file can also have taken the place of the folder.
fn is_gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// What a file with several names is known by.
#[cfg(unix)]
fn second_name(file: &fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (file.nlink() > 1).then(|| (file.dev(), file.ino()))
}

/// Rust does not say on Windows, so there each name counts.
#[cfg(not(unix))]
fn second_name(_: &fs::Metadata) -> Option<(u64, u64)> {
    None
}

/// A file can claim to be much larger than what is in it.
#[cfg(unix)]
pub(crate) fn taken(file: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    // Always in units of 512 bytes, whatever the disk uses.
    file.blocks() * 512
}

#[cfg(not(unix))]
pub(crate) fn taken(file: &fs::Metadata) -> u64 {
    file.len()
}
