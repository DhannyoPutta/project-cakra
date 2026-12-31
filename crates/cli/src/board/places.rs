//! Where the user put cards. All other cards follow the wires, and only the page knows how.
//!
//! Each card that was moved by hand has a small file of its own, `layout/NAME.toml`. It says
//! how far the card is from a neighbour, in squares of the grid:
//!
//! ```toml
//! after = "forecast"
//! by = [4, -3]
//! ```
//!
//! A chart has one too, `layout/chart-NAME.toml`. The files of the wires begin with `wire-`
//! (`wires.rs`).
//!
//! One file for each, because Git then sees a conflict only if two people moved the same
//! card. None of this decides whether a step runs.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use cakrawala_engine::approval::visible;
use cakrawala_engine::command::is_valid_name;
use cakrawala_engine::views::charts;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, Item};

pub use cakrawala_engine::history::LAYOUT as FOLDER;

/// Many times what such a file needs.
const LONGEST: u64 = 4096;

/// So many squares away is still a place that one can find again.
const FARTHEST: f64 = 100_000.0;

/// How far a card is from its neighbour: across from edge to edge, and down from top to
/// top. Without a neighbour, it is how far it is from where it would be by itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// It is to the right of this one.
    #[serde(default)]
    after: Option<String>,
    /// It is to the left of this one.
    #[serde(default)]
    before: Option<String>,
    by: (f64, f64),
}

/// The places by the name of the card, and what is wrong with the files of others.
#[derive(Debug, Default)]
pub struct Places {
    pub known: BTreeMap<String, Place>,
    pub problems: Vec<(String, String)>,
}

impl Place {
    fn read(text: &str) -> Result<Self, String> {
        if text.lines().any(|line| line.starts_with("<<<<<<<")) {
            return Err("two versions of this place were not merged yet".to_owned());
        }
        let file: DocumentMut = text
            .parse()
            .map_err(|_| "this is not written as TOML".to_owned())?;
        let name = |key: &str| match file.get(key) {
            None => Ok(None),
            Some(item) => match item.as_str() {
                Some(name) => Ok(Some(name.to_owned())),
                None => Err(format!("`{key}` must be the name of a step, in quotes")),
            },
        };
        for (key, _) in file.iter() {
            if !["after", "before", "by"].contains(&key) {
                return Err(format!("unknown setting `{}`", visible(key)));
            }
        }
        let number = |item: &toml_edit::Value| {
            #[allow(clippy::cast_precision_loss, reason = "what is so far away is refused")]
            let whole = item.as_integer().map(|number| number as f64);
            whole.or_else(|| item.as_float())
        };
        let by = file.get("by").and_then(Item::as_array).and_then(|both| {
            let both: Vec<f64> = both.iter().filter_map(number).collect();
            <[f64; 2]>::try_from(both).ok()
        });
        let [across, down] = by.ok_or("`by` must be two numbers, such as `by = [4, -3]`")?;
        let place = Self {
            after: name("after")?,
            before: name("before")?,
            by: (across, down),
        };
        place.check()?;
        Ok(place)
    }

    fn check(&self) -> Result<(), String> {
        let (across, down) = self.by;
        let names = [&self.after, &self.before];
        if names.iter().all(|name| name.is_some()) {
            Err("a card is `after` or `before` another one, not both".to_owned())
        } else if !names.into_iter().flatten().all(|name| is_valid_name(name)) {
            Err("this cannot be the name of a step".to_owned())
        } else if ![across, down].iter().all(|by| by.abs() <= FARTHEST) {
            // Also what is no number at all.
            Err("this is too far away".to_owned())
        } else {
            Ok(())
        }
    }

    fn text(&self) -> String {
        let neighbour = |key: &str, name: &Option<String>| {
            let name = name.as_ref();
            name.map_or_else(String::new, |name| format!("{key} = \"{name}\"\n"))
        };
        let (across, down) = self.by;
        neighbour("after", &self.after)
            + &neighbour("before", &self.before)
            + &format!("by = [{across}, {down}]\n")
    }
}

/// Whether a card can have this name: that of a step, or of a chart.
fn is_card(name: &str) -> bool {
    is_valid_name(name) || charts::of_card(name).is_some()
}

/// The name of the file for a card.
fn file_of(card: &str) -> String {
    let is_numbered = |start: &str| {
        let rest = card.strip_prefix(start);
        rest.is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
    };
    // Windows keeps these names for devices. No step can have a `-` in its name, and a chart
    // never has one at the end.
    let is_device =
        ["con", "prn", "aux", "nul"].contains(&card) || is_numbered("com") || is_numbered("lpt");
    match is_device {
        true => format!("{card}-.toml"),
        false => format!("{card}.toml"),
    }
}

/// The file with the place of a card, from the folder of the project on. Nothing for a name that no
/// card can have, because it could be a path.
pub fn name_of(card: &str) -> Option<String> {
    is_card(card).then(|| format!("{FOLDER}/{}", file_of(card)))
}

/// Whether something is there. A link could lead anywhere, so it is no file and no folder.
fn is_there(path: &Path, is_right: fn(&fs::Metadata) -> bool, what: &str) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(found) if is_right(&found) => Ok(true),
        Ok(_) => Err(io::Error::other(format!("this is not a {what}"))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// The folder with the places, if it is there.
pub fn folder_in(project: &Path) -> io::Result<Option<PathBuf>> {
    let folder = project.join(FOLDER);
    Ok(is_there(&folder, fs::Metadata::is_dir, "folder")?.then_some(folder))
}

pub fn make_folder(project: &Path) -> io::Result<PathBuf> {
    let folder = project.join(FOLDER);
    fs::create_dir(&folder).map(|()| folder)
}

/// What is in one of the files there, or nothing if it is not there.
pub fn small_text(path: &Path) -> Result<Option<String>, String> {
    let text = |error: io::Error| error.to_string();
    if !is_there(path, fs::Metadata::is_file, "file").map_err(text)? {
        return Ok(None);
    }
    if fs::metadata(path).map_err(text)?.len() > LONGEST {
        return Err("this is too long for such a file".to_owned());
    }
    fs::read_to_string(path).map(Some).map_err(text)
}

/// Reads the places of these cards. Files of cards that are not there now stay as they are:
/// the card can come back, for example with another branch in Git.
pub fn read<'a>(project: &Path, cards: impl Iterator<Item = &'a str>) -> Places {
    let mut places = Places::default();
    let folder = match folder_in(project) {
        Ok(Some(folder)) => folder,
        Ok(None) => return places,
        Err(error) => {
            places.problems.push((FOLDER.to_owned(), error.to_string()));
            return places;
        }
    };
    for card in cards.filter(|card| is_card(card)) {
        let name = file_of(card);
        let read = small_text(&folder.join(&name));
        match read.and_then(|text| text.map(|text| Place::read(&text)).transpose()) {
            Ok(Some(place)) => drop(places.known.insert(card.to_owned(), place)),
            Ok(None) => {}
            Err(problem) => {
                let problem = format!(
                    "{problem}, so the card stands where it would by itself; move it to write this anew"
                );
                places.problems.push((format!("{FOLDER}/{name}"), problem));
            }
        }
    }
    places
}

/// Writes new places, and deletes the files of cards that follow the wires again.
pub fn write(project: &Path, changes: &BTreeMap<String, Option<Place>>) -> Result<(), String> {
    // The project file can have any name in it, and this one becomes the name of a file.
    if !changes.keys().all(|card| is_card(card)) {
        return Err("this cannot be the name of a step".to_owned());
    }
    for place in changes.values().flatten() {
        place.check()?;
    }
    let problem = |error: io::Error| format!("could not write in `{FOLDER}`: {error}");
    let folder = match folder_in(project).map_err(problem)? {
        Some(folder) => folder,
        None if changes.values().all(Option::is_none) => return Ok(()),
        None => make_folder(project).map_err(problem)?,
    };
    for (card, place) in changes {
        let path = folder.join(file_of(card));
        match place {
            Some(place) => replace(&folder, &path, &place.text()),
            None => match fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        }
        .map_err(problem)?;
    }
    // Only if it is empty.
    let _ = fs::remove_dir(&folder);
    Ok(())
}

/// Lets the place of a card go along when its step gets another name, or go when the step does.
/// Those that stand next to it are told. `cards` are all others.
pub fn rename<'a>(
    project: &Path,
    old: &'a str,
    new: Option<&str>,
    cards: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    let mut known = read(project, cards.chain([old])).known;
    let mut changes = BTreeMap::from([(old.to_owned(), None)]);
    let own = known.remove(old);
    if let Some(new) = new {
        let is_old = |name: &&mut String| **name == *old;
        for (card, mut place) in known {
            let names = [&mut place.after, &mut place.before].into_iter().flatten();
            let mut names = names.filter(is_old).peekable();
            if names.peek().is_some() {
                names.for_each(|name| new.clone_into(name));
                changes.insert(card, Some(place));
            }
        }
        // Without one of its own, it must not get the one of an earlier step.
        changes.insert(new.to_owned(), own);
    }
    write(project, &changes)
}

/// The text of one place with the new name of its neighbour, if that is the one next to it.
pub fn renamed(text: &str, old: &str, new: &str) -> Option<String> {
    let mut place = Place::read(text).ok()?;
    let names = [&mut place.after, &mut place.before].into_iter().flatten();
    let name = names.into_iter().find(|name| **name == *old)?;
    new.clone_into(name);
    Some(place.text())
}

/// Nobody ever sees half of the text.
pub fn replace(folder: &Path, path: &Path, text: &str) -> io::Result<()> {
    #[cfg(unix)]
    let draft = {
        use std::os::unix::fs::PermissionsExt;
        // The system takes away what the user wants no one else to do.
        let all = fs::Permissions::from_mode(0o666);
        tempfile::Builder::new()
            .permissions(all)
            .tempfile_in(folder)?
    };
    #[cfg(not(unix))]
    let draft = NamedTempFile::new_in(folder)?;
    put(draft, path, text)
}

/// The same, but no other user of the computer can read it.
pub fn replace_privately(folder: &Path, path: &Path, text: &str) -> io::Result<()> {
    put(NamedTempFile::new_in(folder)?, path, text)
}

fn put(mut draft: NamedTempFile, path: &Path, text: &str) -> io::Result<()> {
    draft.write_all(text.as_bytes())?;
    draft.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(text: &str) -> Place {
        Place::read(text).expect(text)
    }

    #[test]
    fn a_place_is_the_same_after_writing_and_reading() {
        for text in [
            "after = \"forecast\"\nby = [4, -3]\n",
            "before = \"daily\"\nby = [4, 0]\n",
            "by = [0.25, 1.5]\n",
        ] {
            assert_eq!(place(text).text(), text);
        }
    }

    #[test]
    fn a_place_goes_along_with_a_new_name() {
        let project = tempfile::tempdir().expect("folder");
        let folder = project.path().join(FOLDER);
        fs::create_dir(&folder).expect("folder");
        let put = |name: &str, text: &str| fs::write(folder.join(name), text).expect("write");
        let text = |name: &str| fs::read_to_string(folder.join(name)).ok();
        put("a.toml", "after = \"z\"\nby = [4, 0]\n");
        put("b.toml", "after = \"a\"\nby = [4, 1]\n");
        put("c.toml", "before = \"b\"\nby = [4, 2]\n");
        put("new.toml", "by = [9, 9]\n");

        rename(project.path(), "a", Some("aux"), ["b", "c"].into_iter()).expect("renamed");
        assert_eq!(text("a.toml"), None);
        let own = text("aux-.toml").expect("there");
        assert_eq!(own, "after = \"z\"\nby = [4, 0]\n");
        assert_eq!(
            text("b.toml").expect("there"),
            "after = \"aux\"\nby = [4, 1]\n"
        );
        assert_eq!(
            text("c.toml").expect("there"),
            "before = \"b\"\nby = [4, 2]\n"
        );

        let outside = project.path().join("outside.toml");
        fs::write(&outside, "").expect("write");
        rename(project.path(), "../outside", None, ["b"].into_iter()).expect_err("no name");
        rename(project.path(), "../outside", Some("x"), ["b"].into_iter()).expect_err("no name");
        assert!(outside.exists());

        // It had none, so it gets none.
        rename(project.path(), "d", Some("new"), ["b", "c"].into_iter()).expect("renamed");
        assert_eq!(text("new.toml"), None);
        rename(project.path(), "c", None, ["b"].into_iter()).expect("gone");
        assert_eq!(text("c.toml"), None);
        assert!(text("b.toml").is_some());
    }

    #[test]
    fn what_is_no_place_is_said() {
        for (text, problem) in [
            ("<<<<<<< a\nby = [1, 2]\n=======\n", "not merged"),
            ("by = [1, 2", "TOML"),
            ("by = [1]", "two numbers"),
            ("by = [1, \"2\"]", "two numbers"),
            ("after = \"a\"", "two numbers"),
            ("by = [nan, 1]", "too far"),
            ("by = [inf, 1]", "too far"),
            ("by = [1, 1e9]", "too far"),
            ("after = 1\nby = [1, 2]", "in quotes"),
            ("after = \"../x\"\nby = [1, 2]", "name of a step"),
            ("after = \"a\"\nbefore = \"b\"\nby = [1, 2]", "not both"),
            ("colour = \"red\"\nby = [1, 2]", "unknown setting `colour`"),
        ] {
            let said = Place::read(text).expect_err(text);
            assert!(said.contains(problem), "{text}: {said}");
        }
    }

    #[test]
    fn files_have_names_that_windows_takes() {
        for (card, file) in [
            ("chart", "chart.toml"),
            ("aux", "aux-.toml"),
            ("com1", "com1-.toml"),
            ("com", "com.toml"),
            ("com10", "com10.toml"),
        ] {
            assert_eq!(file_of(card), file);
        }
    }
}
