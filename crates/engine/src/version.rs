//! What exactly a program step runs: its arguments, settings, packages and
//! permissions, and every file that it names. Two steps with the same version are the
//! same program.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use serde_json::json;
use toml_edit::{DocumentMut, Item, TableLike};

use crate::approval::{visible, visible_line};
use crate::arguments::{is_far, may_not_look};
use crate::command::Command;
use crate::files::{self, Heard, Heed, Tree};
use crate::project::FAR;
use crate::python::{FOR_PYTHON, LOCK_FILE};
use crate::recipe::{self, Recipe};
use crate::store::ROOT;
use crate::uv_files;
use crate::uv_places::without_user;

/// The most text to show of all files of a step together, in bytes. Nobody reads
/// more, and `uses` can name a folder with anything in it.
const MOST_SHOWN: u64 = 256 * 1024;

/// How much of a file is copied before anyone hears of it, in bytes.
const PIECE: u64 = 16 * 1024 * 1024;

/// Where packages come from if nobody says otherwise.
const USUAL: &[&str] = &["https://pypi.org/", "https://files.pythonhosted.org/"];

/// A file that a program is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The path in the project, or a complete one.
    pub name: String,
    /// Tells two files apart whose text is not shown.
    pub hash: String,
    pub text: Text,
}

/// As in `approval::visible_line`, so it can go to a terminal in pieces that fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Lines(Vec<String>),
    /// It counts all the same, and so does the next one.
    TooLong,
    NotText,
}

impl Text {
    /// A `\r` at the end of a line stays, because some programs trip over it. Whether the
    /// last line has an end is not in here.
    pub(crate) fn of(text: &str) -> Self {
        Self::Lines(text.split_terminator('\n').map(visible_line).collect())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Version {
    /// Different when anything is.
    pub id: String,
    /// The files and folders in the project that it names.
    names: BTreeSet<String>,
    /// A hash of each file, also of those in the folders.
    hashes: BTreeMap<String, String>,
    /// A hash of each file and folder by its name in the arguments or in `uses`, as in
    /// the recipe of a result.
    sums: BTreeMap<String, String>,
    /// What uv gets, as `ForUv::hashes`. Nothing if this is no Python step.
    for_uv: BTreeMap<String, String>,
}

/// A version together with what the user has to see of it. Both come from the same
/// bytes, so nobody can be shown something else than what counts.
pub(crate) struct Found {
    pub version: Version,
    pub files: Vec<Shown>,
    pub packages: Vec<String>,
}

/// Reads all of it from `folder`. `project` is the project around that, or the same.
pub(crate) fn read(
    folder: &Path,
    project: &Path,
    command: &Command,
    heed: Heed<'_>,
) -> Result<Found, String> {
    let mut written = BTreeMap::new();
    for name in recipe::named_files(folder, command) {
        let path = files::inside(&files::with_slashes(&name))?.join("/");
        written.insert(name, path);
    }
    let mut names: BTreeSet<String> = written.values().cloned().collect();
    let mut for_uv = BTreeMap::new();
    if command.python.is_some() {
        // What uv will not get is no question for the user. What the files say about
        // packages could also be somewhere that nobody shows.
        for_uv = uv_files::copy(folder, project)?.hashes;
        let there = FOR_PYTHON.iter().filter(|name| folder.join(name).is_file());
        names.extend(there.map(|name| (*name).to_owned()));
    }
    let mut found = Reading {
        hashes: BTreeMap::new(),
        files: Vec::new(),
        packages: Vec::new(),
        room: MOST_SHOWN,
        for_uv,
    };
    for name in &names {
        let is_lock = command.python.is_some() && name == LOCK_FILE;
        found.add(name, &folder.join(name), is_lock, heed)?;
    }
    for path in complete_paths(folder, project, command)? {
        found.add(&path, Path::new(&path), false, heed)?;
    }

    let sums = written.into_iter();
    let sums = sums.map(|(name, path)| (name, found.sum(&path))).collect();
    let settings = command.settings.iter();
    let settings: BTreeMap<_, _> = settings
        .map(|(name, value)| (name, (value.kind, &value.text)))
        .collect();
    let python = command.python.as_ref();
    let all = json!({
        "run": command.run,
        "python": python.map(|python| (&python.code, &python.packages)),
        "settings": settings,
        "allow": command.allow.words(),
        "files": found.hashes,
        "for uv": found.for_uv,
    });
    Ok(Found {
        version: Version {
            id: blake3::hash(all.to_string().as_bytes()).to_string(),
            names,
            hashes: found.hashes,
            sums,
            for_uv: found.for_uv,
        },
        files: found.files,
        packages: found.packages,
    })
}

/// The files outside the project that the arguments name. A program runs from a copy of
/// its files, so no argument may lead back to where they can still change.
fn complete_paths(
    folder: &Path,
    project: &Path,
    command: &Command,
) -> Result<BTreeSet<String>, String> {
    let problem = |error| format!("the project cannot be found: {error}");
    let project = project.canonicalize().map_err(problem)?;
    let here = folder.canonicalize().map_err(problem)?;
    let mut paths = BTreeSet::new();
    for path in recipe::words(command) {
        if is_far(path.as_ref()) {
            return Err(format!("`{}` {FAR}", visible(&path)));
        }
        if may_not_look(path.as_ref()) {
            continue;
        }
        let is_complete = Path::new(&path).is_absolute();
        let Ok(real) = folder.join(&path).canonicalize() else {
            continue;
        };
        if real.starts_with(&project) && (is_complete || !real.starts_with(&here)) {
            return Err(format!(
                "`{}` leads into the project: write it as a path from the folder of the project file",
                visible(&path)
            ));
        }
        if is_complete && real.is_file() {
            paths.insert(path);
        }
    }
    Ok(paths)
}

struct Reading {
    hashes: BTreeMap<String, String>,
    files: Vec<Shown>,
    packages: Vec<String>,
    /// How many bytes can still be shown.
    room: u64,
    for_uv: BTreeMap<String, String>,
}

impl Reading {
    /// The same as `files::hash` of this file or folder.
    fn sum(&self, path: &str) -> String {
        if let Some(hash) = self.hashes.get(path) {
            return hash.clone();
        }
        let start = format!("{path}/");
        let inside = self.hashes.iter().filter_map(|(name, hash)| {
            // The folder itself is there too, if it is in another one that counts.
            let name = name.strip_prefix(&start).filter(|name| !name.is_empty())?;
            Some((name.to_owned(), hash.clone()))
        });
        Tree(inside.collect()).hash()
    }

    fn add(
        &mut self,
        name: &str,
        place: &Path,
        is_lock: bool,
        heed: Heed<'_>,
    ) -> Result<(), String> {
        let problem = |error: io::Error| format!("could not read `{}`: {error}", visible(name));
        for (inner, path) in files::entries(place).map_err(problem)? {
            let name = match &inner[..] {
                "" => name.to_owned(),
                inner => format!("{name}/{inner}"),
            };
            // `uses` can name the same file as an argument.
            if self.hashes.contains_key(&name) {
                continue;
            }
            if name.ends_with('/') {
                self.hashes.insert(name, String::new());
                continue;
            }
            if is_lock {
                let bytes = fs::read(&path).map_err(problem)?;
                self.packages = packages(&bytes, &self.for_uv)?;
                let hash = blake3::hash(&bytes).to_string();
                self.hashes.insert(name, hash);
                continue;
            }
            let (hash, text) = self.look(&path, heed).map_err(problem)?;
            self.files.push(Shown {
                name: visible(&name),
                hash: hash.clone(),
                text,
            });
            self.hashes.insert(name, hash);
        }
        Ok(())
    }

    fn look(&mut self, path: &Path, heed: Heed<'_>) -> io::Result<(String, Text)> {
        let mut file = File::open(path)?;
        let mut start = Vec::new();
        (&mut file).take(self.room + 1).read_to_end(&mut start)?;
        // Also for a file without content, because there can be many.
        heed(start.len())?;
        let mut hasher = blake3::Hasher::new();
        hasher.update(&start);
        let length = start.len() as u64;
        let text = if length > self.room {
            hasher.update_reader(Heard(file, heed))?;
            Text::TooLong
        } else {
            match String::from_utf8(start) {
                Ok(text) => {
                    self.room -= length;
                    Text::of(&text)
                }
                Err(_) => Text::NotText,
            }
        };
        Ok((hasher.finalize().to_string(), text))
    }
}

impl Version {
    /// Copies what it names in a branch to a new folder. That can be a lot, so `heed`
    /// can end it.
    pub fn copy(&self, from: &Path, to: &Path, heed: Heed<'_>) -> io::Result<()> {
        fs::create_dir_all(to)?;
        let inside = from.canonicalize()?;
        let own = inside.join(ROOT);
        for name in &self.names {
            for (inner, path) in files::entries(&from.join(name))? {
                let to = to.join(name);
                let to = if inner.is_empty() {
                    to
                } else {
                    to.join(&inner)
                };
                if inner.ends_with('/') {
                    fs::create_dir_all(to)?;
                    continue;
                }
                if let Some(folder) = to.parent() {
                    fs::create_dir_all(folder)?;
                }
                // A branch with a link does not load, but one can come later. The sandbox
                // cannot see in the copy that a file was somewhere else.
                let real = path.canonicalize()?;
                let is_link = fs::symlink_metadata(&path)?.is_symlink();
                if is_link || !real.starts_with(&inside) || real.starts_with(&own) {
                    let shown = visible(&path.to_string_lossy());
                    return Err(io::Error::other(format!(
                        "there is a link on the way to `{shown}`, and a branch cannot have any"
                    )));
                }
                // `uses` can name a file and also the folder around it.
                if !to.exists() {
                    copy_file(&real, &to, heed)?;
                }
            }
        }
        Ok(())
    }

    /// The first file that is new, gone or different in the other one.
    pub fn first_change<'a>(&'a self, other: &'a Self) -> Option<&'a str> {
        first_difference(&self.hashes, &other.hashes)
            .or_else(|| first_difference(&self.for_uv, &other.for_uv))
    }

    /// The first file or folder that a step with this recipe was made of in another
    /// version. `packages` has the hashes of those that say which packages a Python step
    /// gets.
    pub fn first_other<'a>(
        &'a self,
        recipe: &'a Recipe,
        packages: Option<&'a BTreeMap<String, String>>,
    ) -> Option<&'a str> {
        let parts = recipe.parts().iter();
        let files: BTreeMap<&str, &String> = parts
            .filter_map(|(name, hash)| Some((name.strip_prefix("file ")?, hash)))
            .collect();
        let mut names = self
            .sums
            .keys()
            .map(String::as_str)
            .chain(files.keys().copied());
        let other = names.find(|name| self.sums.get(*name) != files.get(name).copied());
        other.or_else(|| first_difference(&self.for_uv, packages?))
    }

    /// Whether this is one of the files, or in one of the folders.
    pub fn names(&self, path: &Path) -> bool {
        self.names.iter().any(|name| path.starts_with(name))
    }
}

/// The first name that has another hash in one of them, or none.
fn first_difference<'a>(
    here: &'a BTreeMap<String, String>,
    there: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    let mut names = here.keys().chain(there.keys());
    let is_other = |name: &&String| here.get(*name) != there.get(*name);
    names.find(is_other).map(String::as_str)
}

/// Copies a file piece by piece, with its permissions: a script can be a program.
fn copy_file(from: &Path, to: &Path, heed: Heed<'_>) -> io::Result<()> {
    heed(0)?;
    let (mut from, mut to) = (File::open(from)?, File::create_new(to)?);
    loop {
        match io::copy(&mut (&mut from).take(PIECE), &mut to)? {
            0 => break,
            copied => heed(usize::try_from(copied).unwrap_or(usize::MAX))?,
        }
    }
    to.set_permissions(from.metadata()?.permissions())
}

/// The packages in a lock file, and where they come from if that is not the usual
/// place. Fails if one of them could change without a change in the file, unless its
/// hash is in `known`, by `uv_files::package_name`.
fn packages(lock: &[u8], known: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let problem = |reason: &str| format!("`{LOCK_FILE}` cannot be read: {reason}");
    let text = std::str::from_utf8(lock).map_err(|error| problem(&error.to_string()))?;
    let lock: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| problem(error.message()))?;
    let mut all = Vec::new();
    let packages = lock.get("package").and_then(Item::as_array_of_tables);
    for package in packages.into_iter().flatten() {
        let text = |name: &str| package.get(name).and_then(Item::as_str);
        let name = text("name").unwrap_or("a package without a name");
        let source = package.get("source").and_then(Item::as_table_like);
        let source = source.into_iter().flat_map(TableLike::iter);
        let mut places: Vec<String> = Vec::new();
        for (kind, place) in source {
            // That is the project itself, which is not installed.
            if kind != "virtual" && kind != "editable" {
                places.extend(place.as_str().map(str::to_owned));
            }
        }
        for file in ["sdist", "wheels"].iter().filter_map(|it| package.get(it)) {
            for file in tables(file) {
                let text = |name: &str| file.get(name).and_then(Item::as_str);
                // The index comes first in the list.
                let key = places.first().zip(text("path"));
                let key = key.map(|(index, path)| uv_files::package_name(index, path));
                let is_known = key.is_some_and(|key| known.contains_key(&key));
                if text("hash").is_none() && !is_known {
                    return Err(format!(
                        "the package `{}` has no hash in `{LOCK_FILE}`, so nobody could tell whether it changed",
                        visible(name)
                    ));
                }
                places.extend(text("url").or(text("path")).map(str::to_owned));
            }
        }
        if places.is_empty() {
            continue;
        }
        let is_other = |place: &&String| !USUAL.iter().any(|usual| place.starts_with(usual));
        let others: BTreeSet<String> = places
            .iter()
            .filter(is_other)
            .map(|it| server(&without_user(it)).to_owned())
            .collect();
        let mut line = format!("{name} {}", text("version").unwrap_or_default());
        if !others.is_empty() {
            let others: Vec<String> = others.into_iter().collect();
            line += &format!(" from {}", others.join(" and "));
        }
        all.push(visible(&line));
    }
    Ok(all)
}

/// One table, or each in a list.
fn tables(item: &Item) -> Vec<Item> {
    let list = item.as_array().into_iter().flatten();
    let list = list.map(|value| Item::Value(value.clone()));
    let more = item.as_array_of_tables().into_iter().flatten();
    let more = more.map(|table| Item::Table(table.clone()));
    let one = item.is_table_like().then(|| item.clone());
    one.into_iter().chain(list).chain(more).collect()
}

/// The server in an address, or the whole text if it is none.
fn server(address: &str) -> &str {
    let rest = address.split_once("://").map(|(_, rest)| rest);
    rest.map_or(address, |rest| rest.split('/').next().unwrap_or(rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copying_a_large_file_can_be_ended() {
        let folder = tempfile::tempdir().expect("folder");
        let (from, to) = (folder.path().join("a"), folder.path().join("b"));
        // Nothing but its size is on the disk.
        let large = File::create(&from).expect("create");
        large.set_len(4 * PIECE).expect("a size");
        let mut heard = 0;
        let ended = copy_file(&from, &to, &mut |bytes| {
            heard += bytes as u64;
            match heard < 2 * PIECE {
                true => Ok(()),
                false => Err(io::Error::other("stopped")),
            }
        });
        assert!(ended.is_err());
        assert_eq!(fs::metadata(to).expect("a file").len(), 2 * PIECE);
    }

    #[test]
    fn a_copy_is_the_same_and_can_run_too() {
        let folder = tempfile::tempdir().expect("folder");
        let (from, to) = (folder.path().join("a"), folder.path().join("b"));
        fs::write(&from, "#!/bin/sh\n").expect("write");
        #[cfg(unix)]
        {
            let mode = std::os::unix::fs::PermissionsExt::from_mode(0o550);
            fs::set_permissions(&from, mode).expect("allow");
        }
        copy_file(&from, &to, &mut |_| Ok(())).expect("copied");
        assert_eq!(fs::read(&to).expect("read"), b"#!/bin/sh\n");
        let mode = |path| fs::metadata(path).expect("a file").permissions();
        assert_eq!(mode(&to), mode(&from));
    }

    #[test]
    fn a_server_is_shown_without_a_password() {
        let lock = "[[package]]\nname = \"thing\"\nversion = \"1\"\n\
                    source = { registry = \"https://sari:decoy@one.example/simple\" }\n";
        let shown = packages(lock.as_bytes(), &BTreeMap::new()).expect("valid");
        assert_eq!(shown, ["thing 1 from one.example"]);
    }
}
