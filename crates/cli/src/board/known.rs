//! The projects that the user opened on the board before, for the list behind the +. It is
//! kept in the user's own folder, in `boards.json`, where no project can change it.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::DocumentMut;

use super::places::replace;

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

/// Those that are still there.
pub fn all(home: &Path) -> Result<Vec<Known>, String> {
    let known = read(home)?.folders.into_iter().filter_map(|folder| {
        let text = fs::read_to_string(folder.join("cakrawala.toml")).ok()?;
        let named = text.parse::<DocumentMut>().ok();
        let named =
            named.and_then(|file| Some(file.get("project")?.get("name")?.as_str()?.to_owned()));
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
            name: named.unwrap_or_else(|| own().into_owned()),
            folder,
        })
    });
    Ok(known.collect())
}

/// Puts this one first.
pub fn remember(home: &Path, folder: &Path) -> Result<(), String> {
    // What cannot be read is only a list, and starts again.
    let mut saved = read(home).unwrap_or_default();
    saved.folders.retain(|known| known != folder);
    saved.folders.insert(0, folder.to_owned());
    saved.folders.truncate(MOST);
    let text = serde_json::to_string(&saved).map_err(|error| error.to_string())?;
    fs::create_dir_all(home)
        .and_then(|()| replace(home, &home.join(FILE), &text))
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
            remember(&home, folder).expect("remember");
        }
        fs::remove_dir_all(&c).expect("remove");
        let known = all(&home).expect("a list");
        let names: Vec<_> = known.iter().map(|known| &known.name[..]).collect();
        assert_eq!(names, ["Sales", "b"]);
        assert_ne!(known[0].id, known[1].id);
        assert!(!known[0].id.contains('/'));

        fs::write(home.join(FILE), "?").expect("write");
        assert!(all(&home).is_err());
        remember(&home, &b).expect("it starts again");
        assert_eq!(all(&home).expect("a list").len(), 1);
    }

    #[test]
    fn the_list_does_not_grow_for_ever() {
        let home = tempfile::tempdir().expect("folder");
        for number in 0..MOST + 5 {
            remember(home.path(), &home.path().join(number.to_string())).expect("remember");
        }
        assert_eq!(read(home.path()).expect("a list").folders.len(), MOST);
    }
}
