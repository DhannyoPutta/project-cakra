//! Which cards show their settings, for each project. That is how one person likes to look at
//! it, so it is kept in the user's own folder, in `cards.json`, and not in the project.
//!
//! Losing it only costs a few clicks, so what cannot be read counts as nothing.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::places::replace_privately;

const FILE: &str = "cards.json";

/// So many projects are remembered.
const MOST: usize = 100;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    /// The newest first.
    projects: Vec<Project>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Project {
    folder: PathBuf,
    /// The names of the steps.
    open: BTreeSet<String>,
}

fn saved(home: &Path) -> Saved {
    let text = fs::read_to_string(home.join(FILE)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// The same folder without `..` and links.
fn real(folder: &Path) -> PathBuf {
    folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf())
}

/// `home` is the user's own folder.
pub fn read(home: &Path, folder: &Path) -> BTreeSet<String> {
    let folder = real(folder);
    let mut projects = saved(home).projects.into_iter();
    let found = projects.find(|project| project.folder == folder);
    found.map(|project| project.open).unwrap_or_default()
}

pub fn write(home: &Path, folder: &Path, open: &BTreeSet<String>) -> Result<(), String> {
    let folder = real(folder);
    let mut saved = saved(home);
    saved.projects.retain(|project| project.folder != folder);
    if !open.is_empty() {
        let open = open.clone();
        saved.projects.insert(0, Project { folder, open });
        saved.projects.truncate(MOST);
    }
    let text = serde_json::to_string(&saved).map_err(|error| error.to_string())?;
    fs::create_dir_all(home)
        .and_then(|()| replace_privately(home, &home.join(FILE), &text))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_project_has_its_own_and_only_the_newest_are_kept() {
        let place = tempfile::tempdir().expect("folder");
        let home = place.path().join("home");
        let project = |i: usize| place.path().join(format!("p{i}"));
        let open = |names: &[&str]| names.iter().map(|&name| name.to_owned()).collect();
        assert!(read(&home, &project(0)).is_empty());
        for i in 0..=MOST {
            write(&home, &project(i), &open(&["a", "b"])).expect("write");
        }
        assert!(read(&home, &project(0)).is_empty());
        assert_eq!(read(&home, &project(1)), open(&["a", "b"]));
        write(&home, &project(1), &open(&["b"])).expect("write");
        assert_eq!(read(&home, &project(1)), open(&["b"]));
        write(&home, &project(1), &open(&[])).expect("write");
        assert!(read(&home, &project(1)).is_empty());
        assert_eq!(read(&home, &project(2)), open(&["a", "b"]));

        // A file that nobody can read is no reason to stop, and it is a good one again.
        fs::write(home.join(FILE), "{ \"projects\": 3").expect("write");
        assert!(read(&home, &project(2)).is_empty());
        write(&home, &project(2), &open(&["c"])).expect("write");
        assert_eq!(read(&home, &project(2)), open(&["c"]));
    }
}
