//! The projects that the user opened on the board before, for the list behind the +. It is
//! kept in the user's own folder, in `boards.json`, where no project can change it.

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use cakrawala_engine::project;
use serde::{Deserialize, Serialize};

use super::places::replace_privately;

const FILE: &str = "boards.json";

/// So many are remembered. Nobody reads a longer list.
const MOST: usize = 30;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    /// The newest first.
    folders: Vec<PathBuf>,
}

pub struct Known {
    /// What the page says instead of the folder.
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
    /// The same without `..` and links, to compare it.
    pub real: PathBuf,
}

fn read(home: &Path) -> Result<Saved, String> {
    let file = home.join(FILE);
    let problem = |error: String| format!("could not read {}: {error}", file.display());
    match fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| problem(error.to_string())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Saved::default()),
        Err(error) => Err(problem(error.to_string())),
    }
}

/// Those that are still there, each only once.
pub fn all(home: &Path) -> Result<Vec<Known>, String> {
    let mut before = HashSet::new();
    let known = read(home)?.folders.into_iter().filter_map(|folder| {
        // Looks at a link itself, and not at what is behind it.
        fs::symlink_metadata(folder.join("cakrawala.toml")).ok()?;
        let real = folder.canonicalize().ok()?;
        if !before.insert(real.clone()) {
            return None;
        }
        let own = || {
            folder
                .file_name()
                .unwrap_or(folder.as_os_str())
                .to_string_lossy()
        };
        Some(Known {
            id: blake3::hash(folder.as_os_str().as_encoded_bytes())
                .to_hex()
                .to_string(),
            name: project::name(&folder).unwrap_or_else(|| own().into_owned()),
            folder,
            real,
        })
    });
    Ok(known.collect())
}

/// Puts this one first. `real` is the same without `..` and links.
pub fn remember(home: &Path, folder: &Path, real: &Path) -> Result<(), String> {
    // What cannot be read is only a list, and starts again.
    let mut saved = read(home).unwrap_or_default();
    let is_it =
        |known: &PathBuf| known == folder || known.canonicalize().is_ok_and(|known| known == real);
    saved.folders.retain(|known| !is_it(known));
    saved.folders.insert(0, folder.to_owned());
    saved.folders.truncate(MOST);
    let text = serde_json::to_string(&saved).map_err(|error| error.to_string())?;
    fs::create_dir_all(home)
        .and_then(|()| replace_privately(home, &home.join(FILE), &text))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(place: &Path, name: &str, text: &str) -> PathBuf {
        let folder = place.join(name);
        fs::create_dir_all(&folder).expect("create");
        fs::write(folder.join("cakrawala.toml"), text).expect("write");
        folder
    }

    #[test]
    fn the_newest_is_first_and_what_is_gone_is_left_out() {
        let place = tempfile::tempdir().expect("folder");
        let home = place.path().join("home");
        assert!(all(&home).expect("none").is_empty());
        let a = project(place.path(), "a", "[project]\nname = \"Sales\"\n");
        let b = project(place.path(), "b", "[project");
        let c = project(place.path(), "c", "");
        for folder in [&a, &b, &c, &a] {
            remember(&home, folder, folder).expect("remember");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let found = fs::metadata(home.join(FILE)).expect("there");
            assert_eq!(found.permissions().mode() & 0o777, 0o600);
        }
        fs::remove_dir_all(&c).expect("remove");
        let known = all(&home).expect("a list");
        let names: Vec<_> = known.iter().map(|known| &known.name[..]).collect();
        assert_eq!(names, ["Sales", "b"]);
        assert_ne!(known[0].id, known[1].id);
        assert!(!known[0].id.contains('/'));

        fs::write(home.join(FILE), "?").expect("write");
        assert!(all(&home).is_err());
        remember(&home, &b, &b).expect("it starts again");
        assert_eq!(all(&home).expect("a list").len(), 1);
    }

    #[test]
    fn the_list_does_not_grow_for_ever() {
        let home = tempfile::tempdir().expect("folder");
        for number in 0..MOST + 5 {
            let folder = home.path().join(number.to_string());
            remember(home.path(), &folder, &folder).expect("remember");
        }
        assert_eq!(read(home.path()).expect("a list").folders.len(), MOST);
    }
}
