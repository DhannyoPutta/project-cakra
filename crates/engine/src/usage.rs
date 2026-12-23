//! How much of the disk something uses right now. Only looks, and what cannot be
//! seen counts as nothing: it may just have been deleted.

use std::fs;
use std::path::Path;
use std::time::Duration;

/// How often to look at the disk. Between two looks, more can be written.
pub(crate) const LOOK_AT_DISK: Duration = Duration::from_millis(250);

/// The bytes of a file, or of everything in a folder. Follows no links.
pub(crate) fn on_disk(path: &Path) -> u64 {
    let Ok(found) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !found.is_dir() {
        return found.len();
    }
    let entries = fs::read_dir(path).into_iter().flatten().flatten();
    entries.map(|entry| on_disk(&entry.path())).sum()
}
