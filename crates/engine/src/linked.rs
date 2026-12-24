//! Knows which names of the user's files are ours. A step can make its result by giving a
//! file a second name, as `ln` does. That is no change of the file, but it does change the
//! time that programs cannot set.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::files::{self, Belongs, FileId, Look, Seen};
use crate::store::RESULTS;

pub(crate) struct Linked {
    drafts: PathBuf,
}

impl Linked {
    /// `drafts` is the folder with all drafts of the project.
    pub fn new(drafts: PathBuf) -> Self {
        Self { drafts }
    }

    /// How a file or folder looks now. Where only names in our drafts are new since
    /// `before`, it looks as it did then.
    ///
    /// Known limit: for a file that is the result of a step at the same time, the time
    /// that programs cannot set says nothing. So a step that swaps its input, puts it
    /// back with its old time and then links its result to it is not noticed.
    pub fn look(&self, path: &Path, belongs: Belongs, before: &Look) -> io::Result<Look> {
        let mut look = files::look(path, belongs)?;
        let mut names = None;
        for (name, now) in &mut look.0 {
            let Some(before) = before.0.get(name).filter(|before| *before != now) else {
                continue;
            };
            let Some(id) = now.id() else {
                continue;
            };
            let names = names.get_or_insert_with(|| self.names());
            let ours = names.get(&id).copied().unwrap_or(0);
            if before.has_only_more_names(now, ours) {
                *now = *before;
            }
        }
        Ok(look)
    }

    /// Replaces every file in a result that has another name by a copy. The other name
    /// may be a file of the user, and must not change with ours.
    pub fn separate(&self, result: &Path) -> io::Result<()> {
        for (path, _) in with_more_names(result) {
            let folder = path.parent().ok_or(io::ErrorKind::NotFound)?;
            let copy = NamedTempFile::new_in(folder)?;
            io::copy(&mut File::open(&path)?, &mut copy.as_file())?;
            copy.persist(path)?;
        }
        Ok(())
    }

    /// How many names each file has in the results of all drafts. A file with only one
    /// name is left out.
    fn names(&self) -> HashMap<FileId, u64> {
        let mut names = HashMap::new();
        for draft in fs::read_dir(&self.drafts).into_iter().flatten().flatten() {
            for (_, id) in with_more_names(&draft.path().join(RESULTS)) {
                *names.entry(id).or_insert(0) += 1;
            }
        }
        names
    }
}

/// The files in a folder that have another name too, however deep, or the file itself.
/// What cannot be read is left out, because steps can still be at work there. Windows
/// does not tell about names.
fn with_more_names(place: &Path) -> Vec<(PathBuf, FileId)> {
    let mut found = Vec::new();
    let mut waiting = vec![place.to_owned()];
    while let Some(path) = waiting.pop() {
        // Never through a link.
        let Ok(what) = fs::symlink_metadata(&path) else {
            continue;
        };
        if what.is_dir() {
            let entries = fs::read_dir(&path).into_iter().flatten().flatten();
            waiting.extend(entries.map(|entry| entry.path()));
        } else if what.is_file()
            && let Ok(seen) = Seen::new(&what, Belongs::ToUser)
            && let Some(id) = seen.id().filter(|_| seen.names() > 1)
        {
            found.push((path, id));
        }
    }
    found
}
