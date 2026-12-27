//! Keeps what the project was when steps ran, so that the user can look at an earlier run
//! later, and bring its files back.
//!
//! - `.cakrawala/history/files/HASH` is a text of the project, each one only once.
//! - `.cakrawala/history/projects/HASH.json` says which texts belong together:
//!   `{"format": 1, "files": {"nodes/a.sql": "HASH"}, "left_out": ["model.bin"]}`. The ledger
//!   says for each run which one it was.
//!
//! These are the project file, the code that it names, where the user put the cards, and
//! the views. Never data, nothing hidden such as `.env`, and nothing outside the project. What the project
//! names and is not here is in `left_out`.
//!
//! A version of one file that the user decided against, because it was changed in two places,
//! is a project with only that file. No run names it.
//!
//! Whoever reads this has to compare the hashes, because a project can come with this folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::branch::is_code;
use crate::files;
use crate::manifest::FILE;
use crate::project::{Kind, Node, Project};
use crate::proposal::side;
use crate::recipe::is_remote;
use crate::store::{Store, if_exists};
use crate::views;

/// Where the user put the cards of the board, one file for each.
pub const LAYOUT: &str = "layout";

pub(crate) const FOLDER: &str = "history";
pub(crate) const FILES: &str = "history/files";
pub(crate) const PROJECTS: &str = "history/projects";

/// Nobody writes a larger one by hand.
const LARGEST: u64 = 4_000_000;

/// More than this together, or in one folder, is no code either.
const MOST_BYTES: u64 = 64_000_000;
const MOST_FILES: usize = 2000;

#[derive(Serialize)]
struct Kept {
    format: u32,
    files: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    left_out: BTreeSet<String>,
}

struct Reader<'a> {
    project: &'a Project,
    /// Where the data nodes lead.
    data: Vec<PathBuf>,
    texts: BTreeMap<String, Vec<u8>>,
    left_out: BTreeSet<String>,
    bytes: u64,
}

/// Keeps the project as it is now, and returns under which name.
pub(crate) fn keep(project: &Project, store: &Store) -> io::Result<String> {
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
    for name in views::files(&project.folder) {
        let path = project.folder.join(&name);
        reader.add_file(name, &path, true)?;
    }

    let mut files = BTreeMap::new();
    for (name, text) in reader.texts {
        let hash = blake3::hash(&text).to_string();
        store.keep(FILES, &hash, &text)?;
        files.insert(name, hash);
    }
    keep_list(store, files, reader.left_out)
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
    let kept = Kept {
        format: 1,
        files,
        left_out,
    };
    let kept = serde_json::to_vec(&kept)?;
    let hash = blake3::hash(&kept).to_string();
    // The last, so that all it names is there.
    store.keep(PROJECTS, &format!("{hash}.json"), &kept)?;
    Ok(hash)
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
        self.bytes += size;
        self.texts.insert(name, fs::read(path)?);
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
        for node in &self.project.nodes {
            // A name that Windows keeps for devices gets a `-`.
            for name in [
                format!("{}.toml", node.name),
                format!("{}-.toml", node.name),
            ] {
                let path = folder.join(&name);
                let is_file = |found: fs::Metadata| found.is_file();
                if if_exists(fs::symlink_metadata(&path))?.is_some_and(is_file) {
                    self.add_file(format!("{LAYOUT}/{name}"), &path, true)?;
                }
            }
        }
        Ok(())
    }
}
