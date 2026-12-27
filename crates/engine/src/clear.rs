//! Finds and deletes what a project saved but does not use any more.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::branch;
use crate::cache::Caches;
use crate::for_each;
use crate::history;
use crate::ledger::Ledger;
use crate::project::{Kind, Project};
use crate::proposal::BEFORE;
use crate::recipe::{self, Data};
use crate::store::{Store, remove};

/// Things of one kind, and how many bytes they take.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pile {
    pub paths: BTreeSet<PathBuf>,
    pub bytes: u64,
}

impl Pile {
    fn add(&mut self, path: PathBuf) -> io::Result<()> {
        self.bytes += size(&path)?;
        self.paths.insert(path);
        Ok(())
    }
}

/// How many things of one kind stay, and how many bytes they take.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stock {
    pub number: usize,
    pub bytes: u64,
}

impl Stock {
    /// The files in this folder, however deep. An agent can change them meanwhile, and a
    /// folder can be closed, so what cannot be read is left out. Never follows a link.
    fn of(path: &Path) -> Self {
        let mut all = Self::default();
        let Ok(found) = fs::symlink_metadata(path) else {
            return all;
        };
        if !found.is_dir() {
            return Self {
                number: 1,
                bytes: found.len(),
            };
        }
        for entry in fs::read_dir(path).into_iter().flatten().flatten() {
            all.add(Self::of(&entry.path()));
        }
        all
    }

    fn add(&mut self, other: Self) {
        self.number += other.number;
        self.bytes += other.bytes;
    }
}

/// What nobody deletes here, but takes space too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Kept {
    /// Those that steps use.
    pub packages: Stock,
    pub branches: Stock,
    /// The files that proposals changed, as the user had them.
    pub before: Stock,
    /// The versions of the project that earlier runs belong to, with all their texts.
    pub history: Stock,
    /// The results of runs that the user gave a star, if no step uses them now.
    pub stars: Stock,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leftovers {
    pub results: Pile,
    /// How many earlier runs had one of these results.
    pub pasts: usize,
    pub packages: Pile,
    /// What runs left behind that did not end by themselves.
    pub drafts: Pile,
    /// What steps kept for the next time, in the user's own folder.
    pub caches: Pile,
    /// The same of steps that the project still has. Only if the user asked for that.
    pub used_caches: Pile,
    /// The versions of the project that earlier runs belong to. Only if the user asked for
    /// that.
    pub versions: Pile,
    /// The texts of these.
    pub texts: Pile,
    pub kept: Kept,
    /// Small files that say where the results are, and the like.
    records: Pile,
}

/// What the steps of the project use now.
#[derive(Debug, Default)]
pub struct InUse {
    /// The keys of their results.
    pub(crate) keys: BTreeSet<String>,
    /// The ids of their packages.
    packages: BTreeSet<String>,
}

impl InUse {
    pub fn look(
        project: &Project,
        data: &Data,
        store: &Store,
        ledger: &Ledger,
    ) -> io::Result<Self> {
        let steps = project
            .nodes
            .iter()
            .filter(|node| !matches!(node.kind, Kind::Data(_)));
        let mut keys = BTreeSet::new();
        let mut packages = BTreeSet::new();
        for step in steps {
            ledger
                .still_used(&step.name, &mut keys, &mut packages)
                .map_err(io::Error::other)?;
        }
        // What a run would use now. The ledger only knows what was used, and
        // it can be lost.
        let sources = project.nodes.iter().flat_map(|node| {
            let sources = node.sources().into_values();
            sources.map(|sources| sources.len())
        });
        // An answer can change back, so what comes after the other branch is
        // still in use too.
        for pick in 0..sources.max().unwrap_or(0).max(1) {
            let recipes = recipe::recipes_with(project, data, store, Some(pick))?;
            for node in &project.nodes {
                let Some(Ok(recipe)) = recipes.get(&node.name) else {
                    continue;
                };
                keys.insert(recipe.key().to_string());
                if let Kind::Command(command) = &node.kind {
                    let items = for_each::keys(project, data, store, node, command, recipe);
                    keys.extend(items.iter().map(ToString::to_string));
                    if let Some(python) = &command.python
                        && let Ok(found) = data.packages(&python.packages)
                    {
                        packages.insert(found.id());
                    }
                }
            }
        }
        Ok(Self { keys, packages })
    }
}

impl Leftovers {
    /// Looks for them. Nothing may run in the meantime.
    pub fn find(
        project: &Project,
        data: &Data,
        store: &Store,
        ledger: &Ledger,
    ) -> io::Result<Self> {
        let InUse { keys, mut packages } = InUse::look(project, data, store, ledger)?;
        packages.extend(store.packages_of_branches()?);
        let looks = project.nodes.iter().filter_map(|node| match &node.kind {
            Kind::Data(location) => Some(store.look_path(&project.data_folder.join(location))),
            _ => None,
        });
        let looks: BTreeSet<PathBuf> = looks.collect();

        let stars = ledger.keys_with_star().map_err(io::Error::other)?;
        let mut found = Self::default();
        let mut results = BTreeSet::new();
        let mut starred = BTreeSet::new();
        let mut old = BTreeSet::new();
        for path in store.everything("keys")? {
            let key = path.file_stem().and_then(|key| key.to_str());
            match key {
                Some(key) if keys.contains(key) => results.extend(store.results_of(&path)),
                Some(key) if stars.contains(key) => starred.extend(store.results_of(&path)),
                key => {
                    old.extend(key.map(str::to_owned));
                    found.records.add(path)?;
                }
            }
        }
        found.pasts = ledger.pasts_with(&old).map_err(io::Error::other)?;
        // A branch says itself what it uses, so nothing in it has to be looked at.
        let mut of_branches = BTreeSet::new();
        for path in store.keys_of_branches()? {
            of_branches.extend(store.results_of(&path));
        }
        for path in store.everything("results")? {
            if results.contains(&path) {
                continue;
            }
            if of_branches.contains(&path) {
                found.kept.branches.bytes += Stock::of(&path).bytes;
            } else if starred.contains(&path) {
                let bytes = Stock::of(&path).bytes;
                found.kept.stars.add(Stock { number: 1, bytes });
            } else {
                found.results.add(path)?;
            }
        }
        for path in store.everything("python")? {
            let id = path.file_stem().and_then(|id| id.to_str());
            if id.is_some_and(|id| packages.contains(id)) {
                // Next to each set is a lock for it.
                found.kept.packages.number += usize::from(path.is_dir());
                found.kept.packages.bytes += size_of_all(&path)?;
                continue;
            }
            match path.extension() {
                Some(_) => found.records.add(path)?,
                None => found.packages.add(path)?,
            }
        }
        for own in branch::all_own(store.root())? {
            let folder = own.parent().unwrap_or(&own);
            found.kept.branches.number += 1;
            found.kept.branches.bytes += Stock::of(folder).bytes;
        }
        // The user can have moved it away and left a link.
        for path in store.everything(BEFORE).unwrap_or_default() {
            found.kept.before.add(Stock::of(&path));
        }
        found.kept.history = Stock {
            number: Self::versions(store).len(),
            bytes: Stock::of(&store.root().join(history::FOLDER)).bytes,
        };
        for path in store.everything("drafts")? {
            found.drafts.add(path)?;
        }
        for path in store.everything("looks")? {
            if !looks.contains(&path) {
                found.records.add(path)?;
            }
        }
        Ok(found)
    }

    /// Adds the caches, which are in this folder of the user.
    pub fn with_caches(mut self, home: &Path, project: &Project) -> io::Result<Self> {
        for path in Caches::unused(home, project)? {
            self.caches.add(path)?;
        }
        Ok(self)
    }

    /// Adds the caches that steps still use. They fill them again when they run.
    pub fn with_used_caches(mut self, home: &Path, project: &Project) -> io::Result<Self> {
        for path in Caches::used(home, project)? {
            // Each step in the sandbox gets one, and most keep nothing in it.
            if size(&path)? > 0 || is_closed(&path) {
                self.used_caches.add(path)?;
            }
        }
        Ok(self)
    }

    /// Adds what the project was in earlier runs. Nobody can look back at them then. Those of
    /// runs with a star stay.
    pub fn with_history(mut self, store: &Store, ledger: &Ledger) -> io::Result<Self> {
        self.kept.history = Stock::default();
        let stars = ledger.versions_with_star().map_err(io::Error::other)?;
        let mut needed = BTreeSet::new();
        for path in Self::versions(store) {
            let hash = path.file_stem().and_then(|hash| hash.to_str());
            let hash = hash.filter(|hash| stars.contains(*hash));
            let version = match hash {
                Some(hash) => history::Version::read(store, hash)?,
                None => None,
            };
            let Some(version) = version else {
                self.versions.add(path)?;
                continue;
            };
            self.kept.history.add(Stock {
                number: 1,
                bytes: Stock::of(&path).bytes,
            });
            needed.extend(version.files().values().cloned());
        }
        for path in Self::of_history(store, history::FILES) {
            let name = path.file_name().and_then(|name| name.to_str());
            match name.is_some_and(|name| needed.contains(name)) {
                true => self.kept.history.bytes += Stock::of(&path).bytes,
                false => self.texts.add(path)?,
            }
        }
        Ok(self)
    }

    fn versions(store: &Store) -> Vec<PathBuf> {
        Self::of_history(store, history::PROJECTS)
    }

    /// Nothing if a link is in the way, because nothing of ours is behind it.
    fn of_history(store: &Store, folder: &str) -> Vec<PathBuf> {
        let is_folder = |path: &str| {
            let found = fs::symlink_metadata(store.root().join(path));
            found.is_ok_and(|found| found.is_dir())
        };
        match is_folder(history::FOLDER) {
            true => store.everything(folder).unwrap_or_default(),
            false => Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.is_all_used()
            && self.used_caches.paths.is_empty()
            && self.versions.paths.is_empty()
            && self.texts.paths.is_empty()
    }

    /// Whether everything here is still used.
    pub fn is_all_used(&self) -> bool {
        let piles = [&self.results, &self.packages, &self.drafts, &self.caches];
        piles.iter().all(|pile| pile.paths.is_empty())
    }

    /// Deletes what is also in `agreed`, which is what the user saw.
    pub fn delete(&self, agreed: &Self) -> io::Result<()> {
        // A run can have ended while the user read, and its version needs some of the same
        // texts.
        let has_new = !self.versions.paths.is_subset(&agreed.versions.paths);
        let none = Pile::default();
        let texts = if has_new { &none } else { &self.texts };
        // The records first. Without one, nobody looks for its result.
        for (pile, agreed) in [
            (&self.records, &agreed.records),
            (&self.results, &agreed.results),
            (&self.packages, &agreed.packages),
            (&self.drafts, &agreed.drafts),
            (&self.caches, &agreed.caches),
            (&self.used_caches, &agreed.used_caches),
            // Before the texts, so that none is left without them.
            (&self.versions, &agreed.versions),
            (texts, &agreed.texts),
        ] {
            for path in pile.paths.intersection(&agreed.paths) {
                remove(path)?;
            }
        }
        Ok(())
    }
}

/// Whether a program closed this folder or one in it, so that nobody can say how large it
/// is.
fn is_closed(path: &Path) -> bool {
    if !fs::symlink_metadata(path).is_ok_and(|found| found.is_dir()) {
        return false;
    }
    match fs::read_dir(path) {
        Ok(entries) => entries.flatten().any(|entry| is_closed(&entry.path())),
        Err(error) => error.kind() == io::ErrorKind::PermissionDenied,
    }
}

/// How much space deleting this gives back. Never follows a link.
pub(crate) fn size(path: &Path) -> io::Result<u64> {
    count(path, false)
}

/// The same, with the files that `uv` keeps in its own folder too.
fn size_of_all(path: &Path) -> io::Result<u64> {
    count(path, true)
}

fn count(path: &Path, shared: bool) -> io::Result<u64> {
    let found = fs::symlink_metadata(path)?;
    if found.is_dir() {
        let bytes = fs::read_dir(path).and_then(|mut entries| {
            entries.try_fold(0, |bytes, entry| Ok(bytes + count(&entry?.path(), shared)?))
        });
        return match bytes {
            // A program closed it. It can be deleted anyway.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Ok(0),
            bytes => bytes,
        };
    }
    // `uv` keeps the same files in its own folder, under a second name.
    #[cfg(unix)]
    if !shared && std::os::unix::fs::MetadataExt::nlink(&found) > 1 {
        return Ok(0);
    }
    Ok(found.len())
}
