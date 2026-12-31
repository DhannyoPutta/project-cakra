//! Keeps what the project was when steps ran, so that the user can look at an earlier run
//! later, and bring its files back.
//!
//! - `.cakrawala/history/files/HASH` is a text of the project, each one only once.
//! - `.cakrawala/history/projects/HASH.json` says which texts belong together:
//!   `{"format": 1, "files": {"nodes/a.sql": "HASH"}, "left_out": ["model.bin"]}`. The ledger
//!   says for each run which one it was.
//!
//! These are the project file, the code that it names, where the user put the cards, the
//! colours of the wires, and the views and stories. Never data, nothing hidden such as `.env`, and nothing outside the project. What the project
//! names and is not here is in `left_out`.
//!
//! A version of one file that the user decided against, because it was changed in two places,
//! is a project with only that file. No run names it.
//!
//! `past` says how two of them differ, and brings one back.
//!
//! Whoever reads this has to compare the hashes, because a project can come with this folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use crate::approval::visible;
use crate::branch::{Branch, is_code};
use crate::files;
use crate::manifest::FILE;
use crate::problem::Problem;
use crate::project::{Kind, Node, Project};
use crate::proposal::side;
use crate::recipe::is_remote;
use crate::scout::{self, Scout};
use crate::store::{ROOT, Store, if_exists};
use crate::stories;
use crate::views::{self, charts};
use crate::wires;

/// Where the user put the cards of the board, one file for each, and which colours the wires have.
pub const LAYOUT: &str = "layout";

pub(crate) const FOLDER: &str = "history";
pub(crate) const FILES: &str = "history/files";
pub(crate) const PROJECTS: &str = "history/projects";

/// Nobody writes a larger one by hand.
const LARGEST: u64 = 4_000_000;

/// More than this together, or in one folder, is no code either.
const MOST_BYTES: u64 = 64_000_000;
const MOST_FILES: usize = 2000;

/// The longest list of files, in bytes.
const LONGEST_LIST: u64 = 8_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    format: u32,
    files: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    left_out: BTreeSet<String>,
}

/// What the project was in an earlier run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    kept: Kept,
}

impl Version {
    /// Nothing if it is not there any more, or not what its name says.
    pub fn read(store: &Store, hash: &str) -> io::Result<Option<Self>> {
        let name = format!("{hash}.json");
        let Some(text) = checked(store, PROJECTS, &name, hash, LONGEST_LIST)? else {
            return Ok(None);
        };
        let kept: Option<Kept> = serde_json::from_slice(&text).ok();
        let kept = kept.filter(|kept| kept.format == 1);
        // A project can come with this folder, and these names become files.
        let kept = kept.filter(|kept| kept.files.keys().all(|name| is_name(name)));
        Ok(kept.map(|kept| Self { kept }))
    }

    /// Whether there seems to be one. Much faster than `read`.
    pub fn is_there(store: &Store, hash: &str) -> bool {
        path_in(store, PROJECTS, &format!("{hash}.json"), hash)
            .is_some_and(|path| fs::symlink_metadata(path).is_ok_and(|found| found.is_file()))
    }

    /// Its files, each with a hash of what is in it.
    pub fn files(&self) -> &BTreeMap<String, String> {
        &self.kept.files
    }

    /// What the project named and is not in the history.
    pub fn left_out(&self) -> &BTreeSet<String> {
        &self.kept.left_out
    }

    /// What was in one of its files.
    pub fn text(&self, store: &Store, file: &str) -> Result<Vec<u8>, String> {
        let shown = visible(file);
        let hash = self.kept.files.get(file);
        let hash = hash.ok_or_else(|| format!("`{shown}` was not there at that time"))?;
        let text = checked(store, FILES, hash, hash, LARGEST);
        let text = text.map_err(|error| format!("could not read `{shown}`: {error}"))?;
        text.ok_or_else(|| format!("the text of `{shown}` is not in the history any more"))
    }

    /// The project as it was then, with the data of today, in a folder of its own. It is only
    /// for looking: some of its files can be empty, see `left_out`.
    pub fn open(&self, store: &Store, project_folder: &Path) -> Result<Opened, String> {
        let problem = |error: io::Error| format!("could not put it together: {error}");
        let folder = tempfile::tempdir().map_err(problem)?;
        let to = folder.path().join("project");
        let write = |name: &str, text: &[u8]| {
            let path = to.join(name);
            fs::create_dir_all(path.parent().unwrap_or(&to))?;
            // On some systems two names can be the same file.
            fs::File::create_new(path)?.write_all(text)
        };
        for name in self.kept.files.keys() {
            write(name, &self.text(store, name)?).map_err(problem)?;
        }
        for name in &self.kept.left_out {
            let is_folder = name.ends_with('/');
            let name = name.trim_end_matches('/');
            // Without it, nobody could look at the rest.
            if is_name(name) {
                let _ = match is_folder {
                    true => fs::create_dir_all(to.join(name)),
                    false => write(name, b""),
                };
            }
        }
        let copy = Branch::copy_at(&to, project_folder).map_err(problem)?;
        Ok(Opened {
            project: copy.load_as_it_is(Scout::without_data()),
            folder,
        })
    }
}

/// A project from the history.
pub struct Opened {
    pub project: Result<Project, Vec<Problem>>,
    /// Its files go away with this.
    pub folder: TempDir,
}

/// Whether a file of a project can have this name, as `keep` writes it.
fn is_name(name: &str) -> bool {
    let parts = files::inside(name).unwrap_or_default();
    !parts.is_empty() && parts.join("/") == name && !parts[0].eq_ignore_ascii_case(ROOT)
}

/// Where something of the history is. Nothing if the hash is none, or if a link is in the
/// way, because nothing of ours is behind it.
fn path_in(store: &Store, folder: &str, name: &str, hash: &str) -> Option<PathBuf> {
    blake3::Hash::from_hex(hash).ok()?;
    let mut place = store.root().to_owned();
    for part in folder.split('/') {
        place.push(part);
        let found = fs::symlink_metadata(&place).ok()?;
        if !found.is_dir() {
            return None;
        }
    }
    Some(place.join(name))
}

/// Reads something whose name is its hash.
fn checked(
    store: &Store,
    folder: &str,
    name: &str,
    hash: &str,
    most: u64,
) -> io::Result<Option<Vec<u8>>> {
    let Some(path) = path_in(store, folder, name, hash) else {
        return Ok(None);
    };
    let found = if_exists(fs::symlink_metadata(&path))?;
    if !found.is_some_and(|found| found.is_file() && found.len() <= most) {
        return Ok(None);
    }
    let text = fs::read(path)?;
    Ok((blake3::hash(&text).to_string() == hash).then_some(text))
}

struct Reader<'a> {
    project: &'a Project,
    /// Where the data nodes lead.
    data: Vec<PathBuf>,
    texts: BTreeMap<String, Vec<u8>>,
    left_out: BTreeSet<String>,
    bytes: u64,
}

/// The files of a project with what is in them, and what is not looked at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Texts {
    pub files: BTreeMap<String, Vec<u8>>,
    pub left_out: BTreeSet<String>,
}

impl Texts {
    /// Each file with a hash of what is in it.
    pub fn hashes(&self) -> BTreeMap<String, String> {
        let files = self.files.iter();
        let hashes = files.map(|(name, text)| (name.clone(), blake3::hash(text).to_string()));
        hashes.collect()
    }

    /// Under which name `keep` keeps this.
    pub fn hash(&self) -> io::Result<String> {
        Ok(list(self.hashes(), self.left_out.clone())?.0)
    }

    pub(crate) fn keep(self, store: &Store) -> io::Result<String> {
        let mut files = BTreeMap::new();
        for (name, text) in self.files {
            let hash = blake3::hash(&text).to_string();
            store.keep(FILES, &hash, &text)?;
            files.insert(name, hash);
        }
        keep_list(store, files, self.left_out)
    }
}

/// Keeps the project as it is now, and returns under which name.
pub(crate) fn keep(project: &Project, store: &Store) -> io::Result<String> {
    now(project)?.keep(store)
}

/// All that the history keeps of a project, as it is now.
pub fn now(project: &Project) -> io::Result<Texts> {
    let data = project.nodes.iter().filter_map(|node| match &node.kind {
        Kind::Data(location) if !is_remote(location) => {
            project.data_folder.join(location).canonicalize().ok()
        }
        _ => None,
    });
    let mut reader = Reader {
        project,
        data: data.collect(),
        texts: BTreeMap::new(),
        left_out: BTreeSet::new(),
        bytes: 0,
    };
    reader.add(FILE, true)?;
    for node in &project.nodes {
        for name in side::names(&project.folder, node) {
            reader.add(&name, is_code_of(node, &name))?;
        }
    }
    reader.add_places()?;
    let views = views::files(&project.folder).into_iter();
    let pages = views.chain(charts::files(&project.folder));
    for name in pages.chain(stories::files(&project.folder)) {
        let path = project.folder.join(&name);
        // They only explain a run, so one that nobody can read does not count against it.
        if reader.add_file(name.clone(), &path, true).is_err() {
            reader.left_out.insert(name);
        }
    }

    Ok(Texts {
        files: reader.texts,
        left_out: reader.left_out,
    })
}

/// Whether a path of the project leads to something hidden or out of it, also through a link
/// and also if nothing is there. If nobody can say, it counts as such.
pub fn leads_away(folder: &Path, name: &str) -> bool {
    let is_outside = || {
        let inside = folder.canonicalize()?;
        let real = scout::place(&inside.join(name))?;
        let is_hidden = Scout::default().is_hidden_place(folder, name)?;
        Ok::<_, io::Error>(is_hidden || !real.starts_with(&inside))
    };
    is_outside().unwrap_or(true)
}

/// The names under which `now` looks for code, whether it is there or not.
pub(crate) fn names(project: &Project) -> BTreeSet<String> {
    let nodes = project.nodes.iter();
    let names = nodes.flat_map(|node| side::names(&project.folder, node));
    // As `Reader::add` writes them, and not as the project file does, such as `./a.sql`.
    let names = names.filter_map(|name| Some(files::inside(&name).ok()?.join("/")));
    names.collect()
}

/// Keeps one text of a file that somebody decided against. No run belongs to it.
pub(crate) fn keep_text(store: &Store, name: &str, text: &str) -> io::Result<()> {
    let hash = blake3::hash(text.as_bytes()).to_string();
    store.keep(FILES, &hash, text.as_bytes())?;
    let files = BTreeMap::from([(name.to_owned(), hash)]);
    keep_list(store, files, BTreeSet::new()).map(|_| ())
}

fn keep_list(
    store: &Store,
    files: BTreeMap<String, String>,
    left_out: BTreeSet<String>,
) -> io::Result<String> {
    let (hash, kept) = list(files, left_out)?;
    // The last, so that all it names is there.
    store.keep(PROJECTS, &format!("{hash}.json"), &kept)?;
    Ok(hash)
}

/// A version as it is written down, and its name.
fn list(
    files: BTreeMap<String, String>,
    left_out: BTreeSet<String>,
) -> io::Result<(String, Vec<u8>)> {
    let kept = Kept {
        format: 1,
        files,
        left_out,
    };
    let kept = serde_json::to_vec(&kept)?;
    Ok((blake3::hash(&kept).to_string(), kept))
}

/// Whether it is the code of the step itself, whatever its name ends with.
fn is_code_of(node: &Node, name: &str) -> bool {
    match &node.kind {
        Kind::Data(_) => false,
        Kind::Sql { path, .. } => path == name,
        Kind::Remote(remote) => remote.path == name,
        Kind::Command(command) => {
            let python = command.python.as_ref();
            python.is_some_and(|python| files::with_slashes(&python.code) == name)
        }
    }
}

impl Reader<'_> {
    /// Adds a file or a folder that the project names.
    fn add(&mut self, name: &str, is_code_for_sure: bool) -> io::Result<()> {
        let Ok(parts) = files::inside(name) else {
            self.left_out.insert(name.to_owned());
            return Ok(());
        };
        let name = parts.join("/");
        let path = self.project.folder.join(&name);
        // The step itself says what is wrong if it is not there.
        let Some(leads_away) = if_exists(self.leads_away(&name, &path))? else {
            return Ok(());
        };
        if leads_away {
            self.left_out.insert(name);
            return Ok(());
        }
        let entries = files::entries(&path)?;
        if entries.len() > MOST_FILES {
            self.left_out.insert(name + "/");
            return Ok(());
        }
        for (file, path) in entries {
            if file.is_empty() {
                self.add_file(name.clone(), &path, is_code_for_sure)?;
            } else if !file.ends_with('/') {
                self.add_file(format!("{name}/{file}"), &path, false)?;
            }
        }
        Ok(())
    }

    fn add_file(&mut self, name: String, path: &Path, is_code_for_sure: bool) -> io::Result<()> {
        if self.texts.contains_key(&name) {
            return Ok(());
        }
        let is_kept =
            (is_code_for_sure || self.seems_code(&name, path)?) && !self.leads_away(&name, path)?;
        let size = fs::metadata(path)?.len();
        if !is_kept || size > LARGEST || self.bytes + size > MOST_BYTES {
            self.left_out.insert(name);
            return Ok(());
        }
        let text = fs::read(path)?;
        self.bytes += size;
        self.texts.insert(name, text);
        Ok(())
    }

    /// By its name, also of what is behind a link. What a data node names is none.
    fn seems_code(&self, name: &str, path: &Path) -> io::Result<bool> {
        let real = path.canonicalize()?;
        let is_real_code = real
            .to_str()
            .is_some_and(|real| is_code(&files::with_slashes(real)));
        let is_data = self.data.iter().any(|data| real.starts_with(data));
        Ok(is_code(name) && is_real_code && !is_data)
    }

    /// Whether this is hidden or outside the project, also through a link. Says nothing about
    /// what is in a folder.
    fn leads_away(&self, name: &str, path: &Path) -> io::Result<bool> {
        let folder = &self.project.folder;
        let is_outside = !path.canonicalize()?.starts_with(folder.canonicalize()?);
        Ok(is_outside || self.project.scout.is_hidden_place(folder, name)?)
    }

    fn add_places(&mut self) -> io::Result<()> {
        let folder = self.project.folder.join(LAYOUT);
        let is_folder = |found: fs::Metadata| found.is_dir();
        if !if_exists(fs::symlink_metadata(&folder))?.is_some_and(is_folder) {
            return Ok(());
        }
        let nodes = self.project.nodes.iter().map(|node| node.name.clone());
        let charts = charts::placed(&self.project.folder).into_iter();
        let cards = nodes.chain(charts.map(|name| charts::card_of(&name)));
        // A name that Windows keeps for devices gets a `-`.
        let cards =
            cards.flat_map(|card| ["", "-"].map(|end| format!("{LAYOUT}/{card}{end}.toml")));
        let wires = wires::all(self.project).into_iter();
        for name in cards.chain(wires.filter_map(|wire| wire.file())) {
            let path = self.project.folder.join(&name);
            let is_file = |found: fs::Metadata| found.is_file();
            if if_exists(fs::symlink_metadata(&path))?.is_some_and(is_file) {
                self.add_file(name, &path, true)?;
            }
        }
        Ok(())
    }
}
