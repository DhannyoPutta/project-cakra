//! Keeps results in `.cakrawala`, inside the project folder.
//!
//! `results/` holds the files and folders, each named by a hash of its content.
//! A step can have several.
//! `keys/` says which file belongs to which recipe. Only this part ever
//! changes, and always in one step, so a crash cannot leave half a result.
//! DuckDB writes different bytes each time, even for the same rows, so running
//! a node twice gives two files.
//!
//! A branch shares the results, but has keys, logs and a ledger of its own. What
//! it does can therefore not change what the project says about itself.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tempfile::{NamedTempFile, TempDir};

use crate::branch;
use crate::command::Type;
use crate::files::{self, Belongs, Look, Tree};
use crate::linked::Linked;
use crate::moved;
use crate::recipe::{Key, Recipe};

/// Held together by everybody who runs steps of the project.
const RUNNING: &str = "running.lock";

/// How long to wait until nobody looks at the results any more.
const PATIENCE: Duration = Duration::from_secs(5);

/// The folder of ours in a project.
pub(crate) const ROOT: &str = ".cakrawala";

/// The folder in a draft that holds nothing but results, so that a step can be
/// allowed to write there and nowhere else.
pub(crate) const RESULTS: &str = "results";

pub struct Store {
    root: PathBuf,
    /// Where the keys, the logs and the ledger are. The same as `root`, except in
    /// a branch.
    own: PathBuf,
    /// Whether a new result came in the place of an older one.
    has_replaced: AtomicBool,
    linked: Arc<Linked>,
}

/// A folder that goes away with everything in it, also with what a program closed.
struct Scratch(TempDir);

impl Drop for Scratch {
    fn drop(&mut self) {
        // What is left can still be found with `clear`.
        let _ = remove(self.0.path());
    }
}

/// A place to build a result. It is deleted unless it is saved.
pub struct Draft {
    folder: Scratch,
    /// Results put together from saved ones. Their content is known already.
    collected: BTreeMap<String, Tree>,
    /// What says whether a result is the same as before, where that is not the
    /// hash of its content.
    identities: BTreeMap<String, String>,
    /// Only in a branch: copies of saved results, for programs to read, and of the
    /// files of a program that has to be a certain version. They are
    /// not in `folder`, because they do not count as written by the step.
    copies: Option<Scratch>,
    linked: Arc<Linked>,
}

impl Drop for Draft {
    fn drop(&mut self) {
        // Without this, a file of the user could only look changed. Its folder goes away
        // right after.
        let _ = self.linked.let_go(&self.file(RESULTS));
    }
}

impl Draft {
    pub(crate) fn folder(&self) -> &Path {
        self.folder.0.path()
    }

    /// Where to write one of the results. It does not exist yet.
    pub fn result(&self, name: &str, kind: &Type) -> PathBuf {
        self.file(RESULTS)
            .join(kind.file_name(&format!("out-{name}")))
    }

    /// Makes a result, which is a folder, out of saved results. Each comes with
    /// its name in the folder. Nothing is copied or read again.
    pub fn collect(&mut self, name: &str, parts: &[(String, &SavedResult)]) -> io::Result<()> {
        let folder = self.result(name, &Type::Folder);
        fs::create_dir_all(&folder)?;
        let mut tree = BTreeMap::new();
        for (place, part) in parts {
            files::link(&part.path, &folder.join(place))?;
            // The folders on the way are part of the content too.
            for (end, _) in place.match_indices('/') {
                tree.insert(place[..=end].to_owned(), String::new());
            }
            match &part.files {
                None => {
                    tree.insert(place.clone(), part.hash.clone());
                }
                Some(files) => {
                    tree.insert(format!("{place}/"), String::new());
                    let files = files.0.iter();
                    tree.extend(
                        files.map(|(name, hash)| (format!("{place}/{name}"), hash.clone())),
                    );
                }
            }
        }
        let tree = Tree(tree.into_iter().collect());
        self.collected.insert(name.to_owned(), tree);
        Ok(())
    }

    /// DuckDB writes different bytes each time, so for a table made out of
    /// saved results, what it was made of says whether it is the same.
    pub fn identify(&mut self, name: &str, made_of: &impl Serialize) -> io::Result<()> {
        let identity = blake3::hash(&serde_json::to_vec(made_of)?);
        self.identities
            .insert(name.to_owned(), identity.to_string());
        Ok(())
    }

    /// A place for anything else that is needed only during the run.
    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.0.path().join(name)
    }

    /// Where a table is written out for a program that cannot read ours.
    pub fn converted(&self, input: &str, ending: &str) -> PathBuf {
        self.file(&format!("in-{input}.{ending}"))
    }

    /// Where a program finds a saved result. A program can change what it reads,
    /// and in a branch that must not reach the results of the project. So it gets
    /// a copy there.
    pub(crate) fn hand_out(&self, input: &str, saved: &Path) -> io::Result<PathBuf> {
        let copy = self.copy_of(input, saved);
        if copy != saved && !copy.exists() {
            files::copy(saved, &copy, Belongs::ToStore, &mut |_| Ok(()))?;
        }
        Ok(copy)
    }

    /// The same, but the saved result itself if nobody made a copy.
    pub(crate) fn handed_out(&self, input: &str, saved: &Path) -> PathBuf {
        match self.copy_of(input, saved) {
            copy if copy.exists() => copy,
            _ => saved.to_owned(),
        }
    }

    fn copy_of(&self, input: &str, saved: &Path) -> PathBuf {
        match (&self.copies, saved.file_name()) {
            (Some(copies), Some(name)) => copies.0.path().join(input).join(name),
            _ => saved.to_owned(),
        }
    }

    /// Where a program of a branch gets a copy of its files. `None` in the project.
    pub(crate) fn for_program(&self) -> Option<PathBuf> {
        // No input has a name like this.
        Some(self.copies.as_ref()?.0.path().join("-program"))
    }

    /// A folder for temporary data. It does not exist yet.
    pub fn spill(&self) -> PathBuf {
        self.folder.0.path().join("spill")
    }
}

/// What a step gave, by the name of each result.
#[derive(Debug)]
pub struct Saved {
    pub results: BTreeMap<String, SavedResult>,
    pub recipe: Recipe,
    /// When it was saved. Older versions did not write it down.
    pub made: Option<SystemTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedResult {
    pub path: PathBuf,
    pub kind: Type,
    /// A hash of the content.
    pub hash: String,
    /// The same for two results that mean the same, even if their bytes differ.
    pub identity: String,
    /// What is in it, if it is a folder.
    pub files: Option<Tree>,
}

/// What a file in `keys/` contains.
#[derive(Serialize, Deserialize)]
struct Entry {
    results: BTreeMap<String, EntryResult>,
    recipe: Recipe,
    /// Seconds since 1970.
    #[serde(default)]
    made: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct EntryResult {
    hash: String,
    kind: Type,
    bytes: u64,
    /// The times and sizes of its files when its content was last checked.
    #[serde(default)]
    stamp: String,
    #[serde(default)]
    identity: Option<String>,
    /// The content of a folder.
    #[serde(default)]
    files: Option<Tree>,
}

/// What a file in `looks/` contains.
#[derive(Serialize, Deserialize)]
struct Known {
    print: String,
    content: String,
    files: Option<Tree>,
}

pub(crate) fn held(locked: Result<(), TryLockError>) -> io::Result<bool> {
    match locked {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

impl Store {
    /// Nothing is written until the first draft.
    pub fn new(project_folder: &Path) -> Self {
        let root = project_folder.join(ROOT);
        Self::with_own(project_folder, root)
    }

    /// The store of a branch, which keeps its own part in `own`. That has to be on
    /// the same disk.
    pub(crate) fn with_own(project_folder: &Path, own: PathBuf) -> Self {
        let root = project_folder.join(ROOT);
        Self {
            linked: Arc::new(Linked::new(root.join("drafts"))),
            root,
            own,
            has_replaced: AtomicBool::new(false),
        }
    }

    /// For the store of a branch: that of its project.
    pub(crate) fn of_project(&self) -> Option<Self> {
        let folder = self.root.parent().filter(|_| self.own != self.root)?;
        Some(Self::new(folder))
    }

    /// Whether anything was saved here before.
    pub fn has_results(&self) -> bool {
        let keys = fs::read_dir(self.own.join("keys"));
        keys.is_ok_and(|mut keys| keys.next().is_some())
    }

    /// What changes on the disk with each run and with each result that is deleted.
    pub fn records(&self) -> [PathBuf; 2] {
        [self.own.join(crate::ledger::FILE), self.own.join("keys")]
    }

    /// The saved results for this key. If one is missing or damaged, none of
    /// them count.
    pub fn get(&self, key: &Key) -> io::Result<Option<Saved>> {
        Ok(self.entry(key)?.map(|entry| self.saved(entry)))
    }

    fn entry(&self, key: &Key) -> io::Result<Option<Entry>> {
        let entry = self.entry_in(&self.own, key)?;
        if entry.is_some() || self.own == self.root {
            return Ok(entry);
        }
        let entry = self.entry_in(&self.root, key)?;
        if let Some(entry) = &entry {
            // From here on, the branch has it, whatever the project does. If this
            // cannot be written, the branch looks here again.
            let _ = self.write(&self.own, entry);
        }
        Ok(entry)
    }

    /// Looks in the keys of the project or in those of the branch.
    fn entry_in(&self, place: &Path, key: &Key) -> io::Result<Option<Entry>> {
        let Some(text) = if_exists(fs::read(key_path(place, key)))? else {
            return Ok(None);
        };
        let Ok(mut entry) = serde_json::from_slice::<Entry>(&text) else {
            return Ok(None);
        };
        if entry.recipe.key() != *key {
            return Ok(None);
        }
        let mut moved = false;
        for result in entry.results.values_mut() {
            // Anything but a hash could name a file outside the store.
            if blake3::Hash::from_hex(&result.hash).is_err() {
                return Ok(None);
            }
            let path = self.result_path(&result.hash, &result.kind);
            if !files::size(&path, &result.kind).is_ok_and(|bytes| bytes == result.bytes) {
                return Ok(None);
            }
            let listed = result.files.as_ref().map(Tree::hash);
            if (result.kind == Type::Folder) != listed.is_some()
                || listed.is_some_and(|hash| hash != result.hash)
            {
                return Ok(None);
            }
            // Reading everything each time would be slow, so that only happens
            // when a time is different, for example in a copy of the project.
            let stamp = files::look(&path, Belongs::ToStore)?.stamp();
            if result.stamp != stamp {
                if files::hash(&path, Belongs::ToStore)? != result.hash {
                    return Ok(None);
                }
                result.stamp = stamp;
                moved = true;
            }
        }
        // A branch leaves the keys of the project alone. The project may have
        // written a newer answer there since we read this one.
        if moved && place == self.own {
            // Only saves time later, so it does not matter if it cannot be written.
            let _ = self.write(place, &entry);
        }
        Ok(Some(entry))
    }

    /// The same, but only if a step that gives this could have made them. A
    /// project can come with results that somebody changed.
    pub(crate) fn get_as(
        &self,
        key: &Key,
        gives: &BTreeMap<String, Type>,
    ) -> io::Result<Option<Saved>> {
        let fits = |saved: &Saved| {
            let kinds = saved
                .results
                .iter()
                .map(|(name, result)| (name, &result.kind));
            kinds.eq(gives.iter())
        };
        Ok(self.get(key)?.filter(fits))
    }

    /// Whether there is a note of a result for this key. Much faster than `get`, because it
    /// does not look at the result, which can be damaged.
    pub(crate) fn may_have(&self, key: &Key) -> bool {
        let places = [&self.own, &self.root];
        places
            .into_iter()
            .any(|place| key_path(place, key).symlink_metadata().is_ok())
    }

    fn saved(&self, entry: Entry) -> Saved {
        let result = |result: EntryResult| SavedResult {
            path: self.result_path(&result.hash, &result.kind),
            kind: result.kind,
            identity: result.identity.unwrap_or_else(|| result.hash.clone()),
            hash: result.hash,
            files: result.files,
        };
        Saved {
            results: entry
                .results
                .into_iter()
                .map(|(name, found)| (name, result(found)))
                .collect(),
            recipe: entry.recipe,
            made: entry
                .made
                .and_then(|made| UNIX_EPOCH.checked_add(Duration::from_secs(made))),
        }
    }

    /// On the disk that everything is written to.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Where the Python packages with this id are, or go. Several steps can use
    /// the same ones, so there is also a file to lock, with the ending `lock`.
    pub fn packages(&self, id: &str) -> io::Result<PathBuf> {
        let folder = std::path::absolute(self.root.join("python"))?;
        create_private(&self.root)?;
        make_folder(&folder)?;
        let packages = folder.join(id);
        for path in [&packages, &packages.with_extension("lock")] {
            if_exists(refuse_link(path))?;
        }
        self.note_packages(id)?;
        Ok(packages)
    }

    /// Writes down that the branch uses these packages, so that clearing the
    /// project keeps them. An empty file with the name is enough. The project
    /// itself has its ledger for this.
    pub(crate) fn note_packages(&self, id: &str) -> io::Result<()> {
        if self.own == self.root {
            return Ok(());
        }
        let folder = self.own.join("python");
        refuse_link(&self.own)?;
        make_folder(&folder)?;
        match File::create_new(folder.join(id)) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
            _ => Ok(()),
        }
    }

    /// Reads a short text of our own. A project can come with anything in its
    /// place, so everything but a small file counts as nothing.
    pub(crate) fn read_small(&self, name: &str, most: u64) -> io::Result<Option<String>> {
        let path = self.root.join(name);
        let found = if_exists(fs::symlink_metadata(&path))?;
        match found.is_some_and(|found| found.is_file() && found.len() < most) {
            true => Ok(fs::read_to_string(path).ok()),
            false => Ok(None),
        }
    }

    pub(crate) fn write_small(&self, name: &str, text: &str) -> io::Result<()> {
        self.prepare()?;
        let path = self.root.join(name);
        remove(&path)?;
        let mut file = fs::File::create_new(path)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    }

    /// Keeps a text that has its name from its content, for the whole project. The same one
    /// can be there already, or something else that a project came with.
    pub(crate) fn keep(&self, folder: &str, name: &str, text: &[u8]) -> io::Result<()> {
        self.prepare()?;
        let mut place = self.root.clone();
        for part in folder.split('/') {
            place.push(part);
            make_folder(&place)?;
        }
        let path = place.join(name);
        let is_file = |found: fs::Metadata| found.is_file() && found.len() == text.len() as u64;
        if if_exists(fs::symlink_metadata(&path))?.is_some_and(is_file) && fs::read(&path)? == text
        {
            return Ok(());
        }
        // Never half of it under its name, also when two programs keep the same.
        let new = place.join(format!("{name}.{}.new", std::process::id()));
        remove(&new)?;
        let mut file = File::create_new(&new)?;
        file.write_all(text)?;
        file.sync_all()?;
        drop(file);
        remove(&path)?;
        fs::rename(new, path)
    }

    /// The path of a file of our own that is changed in place.
    pub(crate) fn own_file(&self, name: &str) -> io::Result<PathBuf> {
        self.prepare()?;
        let path = self.own.join(name);
        if_exists(refuse_link(&path))?;
        Ok(path)
    }

    /// Makes a new folder of our own that stays. If there is one, another number is added
    /// to its name.
    pub(crate) fn own_folder(&self, name: &str) -> io::Result<PathBuf> {
        self.prepare()?;
        let path = self.root.join(name);
        if let Some(around) = path.parent() {
            make_folder(around)?;
        }
        for number in 1.. {
            let path = match number {
                1 => path.clone(),
                _ => self.root.join(format!("{name}-{number}")),
            };
            match fs::create_dir(&path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                made => return made.map(|()| path),
            }
        }
        unreachable!("there is always another number")
    }

    /// Says that a run is going on, until the file is dropped. `None` if the
    /// project is being cleared.
    pub fn in_use(&self) -> io::Result<Option<File>> {
        let file = self.lock_file("lock")?;
        held(file.try_lock_shared()).map(|held| held.then_some(file))
    }

    /// Makes sure that nothing else uses the store. `None` if something does.
    pub fn alone(&self) -> io::Result<Option<File>> {
        let file = self.lock_file("lock")?;
        held(file.try_lock()).map(|held| held.then_some(file))
    }

    /// The same, but waits a little for whoever only looks at the results, such as the board.
    /// Steps that run can take hours, so nobody waits for them.
    pub fn alone_soon(&self) -> io::Result<Option<File>> {
        let until = Instant::now() + PATIENCE;
        loop {
            let alone = self.alone()?;
            if alone.is_some() || self.is_running() || Instant::now() > until {
                return Ok(alone);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Says that steps of the project run, until the file is dropped. `in_use` does not say
    /// that, because whoever only looks at the project holds it too.
    pub fn runs(&self) -> io::Result<File> {
        let file = self.lock_file(RUNNING)?;
        // Whoever asks holds it alone, but only for a moment.
        file.lock_shared()?;
        Ok(file)
    }

    /// Whether steps of the project run now, in any program. Makes nothing.
    pub fn is_running(&self) -> bool {
        let path = self.root.join(RUNNING);
        let is_file = |found: fs::Metadata| found.is_file();
        let is_there = fs::symlink_metadata(&self.root).is_ok_and(|found| found.is_dir())
            && fs::symlink_metadata(&path).is_ok_and(is_file);
        let Some(file) = is_there.then(|| File::open(path).ok()).flatten() else {
            return false;
        };
        // Another one can ask at the same moment.
        for _ in 0..3 {
            if held(file.try_lock()).unwrap_or(true) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    /// Held while a result moves into place, because steps that run at the same
    /// time can give the same content, also in different programs. Waits for the
    /// others.
    fn placing(&self) -> io::Result<File> {
        let file = self.lock_file("placing.lock")?;
        file.lock()?;
        Ok(file)
    }

    /// One for the project and all its branches, because they share results.
    fn lock_file(&self, name: &str) -> io::Result<File> {
        self.prepare()?;
        let path = self.root.join(name);
        if_exists(refuse_link(&path))?;
        File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
    }

    /// What is in one of our folders, with complete paths.
    pub(crate) fn everything(&self, folder: &str) -> io::Result<Vec<PathBuf>> {
        let folder = self.root.join(folder);
        if if_exists(refuse_link(&folder))?.is_none() {
            return Ok(Vec::new());
        }
        let entries = fs::read_dir(folder)?;
        entries.map(|entry| Ok(entry?.path())).collect()
    }

    /// The files in `keys/` of every branch.
    pub(crate) fn keys_of_branches(&self) -> io::Result<Vec<PathBuf>> {
        self.in_branches("keys")
    }

    /// The ids of the packages that a branch uses.
    pub(crate) fn packages_of_branches(&self) -> io::Result<BTreeSet<String>> {
        let noted = self.in_branches("python")?;
        let ids = noted.iter().filter_map(|note| note.file_name()?.to_str());
        Ok(ids.map(str::to_owned).collect())
    }

    /// What is in this folder of every branch.
    fn in_branches(&self, folder: &str) -> io::Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for own in branch::all_own(&self.root)? {
            let folder = own.join(folder);
            if if_exists(refuse_link(&folder))?.is_some() {
                for entry in fs::read_dir(folder)? {
                    found.push(entry?.path());
                }
            }
        }
        Ok(found)
    }

    /// The paths of the results that a file in `keys/` names. Somebody can have made it up, and
    /// anything but a hash could name a file outside the store.
    pub(crate) fn results_of(&self, key: &Path) -> Vec<PathBuf> {
        let entry = fs::read(key).ok();
        let entry = entry.and_then(|text| serde_json::from_slice::<Entry>(&text).ok());
        let results = entry.map(|entry| entry.results).unwrap_or_default();
        let is_hash = |result: &&EntryResult| blake3::Hash::from_hex(&result.hash).is_ok();
        let results = results.values().filter(is_hash);
        let path = |result: &EntryResult| self.result_path(&result.hash, &result.kind);
        results.map(path).collect()
    }

    /// What a file or folder of the user contained when it was last read, if it
    /// still looks like `print`.
    pub(crate) fn known_content(&self, path: &Path, print: &str) -> Option<(String, Option<Tree>)> {
        let text = fs::read(self.look_path(path)).ok()?;
        let known: Known = serde_json::from_slice(&text).ok()?;
        let is_whole = known
            .files
            .as_ref()
            .is_none_or(|tree| tree.hash() == known.content);
        (known.print == print && is_whole).then_some((known.content, known.files))
    }

    pub(crate) fn remember_content(
        &self,
        path: &Path,
        print: String,
        content: String,
        files: Option<Tree>,
    ) -> io::Result<()> {
        self.prepare()?;
        let known = Known {
            print,
            content,
            files,
        };
        let draft = NamedTempFile::new_in(self.root.join("drafts"))?;
        serde_json::to_writer(io::BufWriter::new(&draft), &known)?;
        moved::put(draft.into_temp_path(), &self.look_path(path))
    }

    pub(crate) fn look_path(&self, path: &Path) -> PathBuf {
        // Complete, so that it does not matter from where someone looks.
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let name = blake3::hash(path.as_os_str().as_encoded_bytes());
        self.root.join("looks").join(format!("{name}.json"))
    }

    /// Where everything the last run of a step printed is.
    fn log(&self, node: &str) -> PathBuf {
        self.own.join("logs").join(format!("{node}.log"))
    }

    /// Opens it, if there is one. A project can come with anything in its place.
    pub fn open_log(&self, node: &str) -> io::Result<Option<File>> {
        if_exists(refuse_link(&self.own.join("logs")))?;
        let path = self.log(node);
        let found = if_exists(fs::symlink_metadata(&path))?;
        match found.is_some_and(|found| found.is_file() && found.len() > 0) {
            true => File::open(path).map(Some),
            false => Ok(None),
        }
    }

    pub(crate) fn forget_log(&self, node: &str) -> io::Result<()> {
        remove(&self.log(node))
    }

    /// Keeps a finished log.
    pub(crate) fn keep_log(&self, node: &str, log: &Path) -> io::Result<()> {
        fs::rename(log, self.log(node))
    }

    pub fn draft(&self) -> io::Result<Draft> {
        self.prepare()?;
        // A complete path, because an engine may work in another folder.
        let drafts = std::path::absolute(self.root.join("drafts"))?;
        let copies = (self.own != self.root).then(|| TempDir::new_in(&drafts));
        let folder = TempDir::new_in(drafts)?;
        fs::create_dir(folder.path().join(RESULTS))?;
        Ok(Draft {
            copies: copies.transpose()?.map(Scratch),
            folder: Scratch(folder),
            collected: BTreeMap::new(),
            identities: BTreeMap::new(),
            linked: Arc::clone(&self.linked),
        })
    }

    /// How a file or folder looks now, without what steps and this store changed by
    /// linking to it since `before`.
    pub(crate) fn look_again(
        &self,
        path: &Path,
        belongs: Belongs,
        before: &Look,
    ) -> io::Result<Look> {
        self.linked.look(path, belongs, before)
    }

    /// Makes our folders.
    fn prepare(&self) -> io::Result<()> {
        create_private(&self.root)?;
        for folder in ["drafts", "keys", "logs", "looks", "results"] {
            make_folder(&self.root.join(folder))?;
        }
        if self.own != self.root {
            for folder in ["", "keys", "logs"] {
                // Joining "" would add a slash, which follows a link.
                let folder = match folder {
                    "" => self.own.clone(),
                    folder => self.own.join(folder),
                };
                make_folder(&folder)?;
            }
        }
        // Keeps the folder out of the user's repository. `create_new` leaves
        // whatever is already there alone, even a link to another file.
        match fs::File::create_new(self.root.join(".gitignore")) {
            Ok(mut file) => file.write_all(b"*\n")?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        Ok(())
    }

    /// Saves a finished draft, replacing any earlier results of this recipe. One
    /// that means the same stays, so that it is there only once.
    pub fn save(
        &self,
        recipe: &Recipe,
        draft: Draft,
        gives: &BTreeMap<String, Type>,
    ) -> io::Result<Saved> {
        let mut before = match draft.identities.is_empty() {
            true => BTreeMap::new(),
            false => self
                .entry(&recipe.key())?
                .map_or_else(BTreeMap::new, |old| old.results),
        };
        let mut results = BTreeMap::new();
        for (name, kind) in gives {
            let identity = draft.identities.get(name);
            let is_same = |old: &EntryResult| {
                identity.is_some() && old.identity.as_ref() == identity && old.kind == *kind
            };
            if let Some(old) = before.remove(name) {
                if is_same(&old) {
                    results.insert(name.clone(), old);
                    continue;
                }
                self.has_replaced.store(true, Ordering::Relaxed);
            }
            let draft_path = draft.result(name, kind);
            let bytes = files::size(&draft_path, kind)?;
            let (hash, files) = match draft.collected.get(name) {
                Some(tree) => (tree.hash(), Some(tree.clone())),
                None => {
                    self.linked.separate(&draft_path)?;
                    files::settle(&draft_path)?;
                    files::read(&draft_path, Belongs::ToStore)?
                }
            };
            let path = self.result_path(&hash, kind);
            let placing = self.placing()?;
            // Leave an intact copy alone: it may be open in another program,
            // and Windows refuses to replace an open file.
            if !files::hash(&path, Belongs::ToStore).is_ok_and(|found| found == hash) {
                remove(&path)?;
                moved::rename(&draft_path, &path)?;
            }
            let stamp = files::look(&path, Belongs::ToStore)?.stamp();
            drop(placing);
            let result = EntryResult {
                hash,
                kind: kind.clone(),
                bytes,
                stamp,
                identity: identity.cloned(),
                files,
            };
            results.insert(name.clone(), result);
        }

        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let entry = Entry {
            results,
            recipe: recipe.clone(),
            made: now.ok().map(|now| now.as_secs()),
        };
        self.write(&self.own, &entry)?;
        Ok(self.saved(entry))
    }

    /// Writes it to the keys of the project or to those of the branch.
    fn write(&self, place: &Path, entry: &Entry) -> io::Result<()> {
        // Also reached without a draft, which is where links are refused otherwise.
        for folder in [
            &self.root,
            &self.root.join("drafts"),
            place,
            &place.join("keys"),
        ] {
            refuse_link(folder)?;
        }
        let key_draft = NamedTempFile::new_in(self.root.join("drafts"))?.into_temp_path();
        fs::write(&key_draft, serde_json::to_vec_pretty(entry)?)?;
        fs::OpenOptions::new()
            .write(true)
            .open(&key_draft)?
            .sync_all()?;
        moved::put(key_draft, &key_path(place, &entry.recipe.key()))
    }

    /// Deletes the older answers of databases that this run has replaced, because
    /// nothing refers to them any more. `in_use` is what says that this run goes
    /// on. If another one does, everything stays until later.
    pub fn sweep(&self, in_use: File) -> io::Result<()> {
        drop(in_use);
        if !self.has_replaced.load(Ordering::Relaxed) {
            return Ok(());
        }
        let Some(_alone) = self.alone()? else {
            return Ok(());
        };
        let mut known = BTreeSet::new();
        let own = self.everything("keys")?;
        for key in own.into_iter().chain(self.keys_of_branches()?) {
            known.extend(self.results_of(&key));
        }
        for path in self.everything("results")? {
            if !known.contains(&path) {
                // Another program can have it open.
                let _ = remove(&path);
            }
        }
        Ok(())
    }

    /// Deletes a result that is no longer what its hash says.
    pub fn discard(&self, result: &SavedResult) -> io::Result<()> {
        remove(&result.path)
    }

    /// The ending stays, because many programs go by it.
    fn result_path(&self, hash: &str, kind: &Type) -> PathBuf {
        self.root.join("results").join(kind.file_name(hash))
    }
}

fn key_path(place: &Path, key: &Key) -> PathBuf {
    place.join("keys").join(format!("{key}.json"))
}

/// Results can come from files that only this user may read, so nobody else may
/// look inside. On Windows the folder follows the rules of the project folder.
pub(crate) fn create_private(folder: &Path) -> io::Result<()> {
    if_exists(refuse_link(folder))?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)?;
    refuse_link(folder)?;
    // The project may have come with this folder already in it.
    #[cfg(unix)]
    fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

/// Whether this leads into the folder of ours in a project, or to a folder around
/// it. Data there could change while steps run, and has the results of all of them.
pub(crate) fn is_ours(project: &Path, path: &Path) -> io::Result<bool> {
    let path = path.canonicalize()?;
    let Some(ours) = if_exists(project.join(ROOT).canonicalize())? else {
        return Ok(false);
    };
    let is_in = |inner: &Path, outer: &Path| -> io::Result<bool> {
        for folder in inner.ancestors() {
            if is_same(folder, outer)? {
                return Ok(true);
            }
        }
        Ok(false)
    };
    Ok(is_in(&path, &ours)? || is_in(&ours, &path)?)
}

/// By what it is and not by its name: on a disk of Windows, `.CAKRAWALA` is the same
/// folder, and Linux does not say so.
fn is_same(one: &Path, other: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let (one, other) = (fs::metadata(one)?, fs::metadata(other)?);
        Ok((one.dev(), one.ino()) == (other.dev(), other.ino()))
    }
    // The real path has the letters as they are on the disk.
    #[cfg(not(unix))]
    Ok(one == other)
}

/// A project from someone else could contain a link here, and then our files
/// would land outside the project.
pub(crate) fn refuse_link(folder: &Path) -> io::Result<()> {
    if fs::symlink_metadata(folder)?.is_symlink() {
        return Err(io::Error::other(format!(
            "{} is a link to another place. Delete it, and a real folder is made instead",
            folder.display()
        )));
    }
    Ok(())
}

/// Makes one of our folders, if it is not there. Looks for a link first, because making it
/// would already ask what is behind the link.
fn make_folder(folder: &Path) -> io::Result<()> {
    if if_exists(refuse_link(folder))?.is_none() {
        fs::create_dir_all(folder)?;
    }
    Ok(())
}

/// Deletes one of our files or folders, if it is there.
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    let Some(found) = if_exists(fs::symlink_metadata(path))? else {
        return Ok(());
    };
    if !found.is_dir() {
        return fs::remove_file(path);
    }
    fs::remove_dir_all(path).or_else(|error| {
        if error.kind() != io::ErrorKind::PermissionDenied {
            return Err(error);
        }
        open_up(path)?;
        fs::remove_dir_all(path)
    })
}

/// Some programs take away the right to write in their folders, or even to look
/// into them. Then nothing in there can be deleted.
fn open_up(folder: &Path) -> io::Result<()> {
    // Not through a link, which can lead to a folder of the user.
    let Ok(found) = fs::symlink_metadata(folder) else {
        return Ok(());
    };
    if !found.is_dir() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = found.permissions().mode() | 0o700;
        fs::set_permissions(folder, fs::Permissions::from_mode(mode))?;
    }
    for entry in fs::read_dir(folder)? {
        open_up(&entry?.path())?;
    }
    Ok(())
}

pub(crate) fn if_exists<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(code: &str) -> Recipe {
        serde_json::from_value(serde_json::json!({ "parts": { "code": code }, "made_by": {} }))
            .expect("recipe")
    }

    fn gives() -> BTreeMap<String, Type> {
        BTreeMap::from([("output".to_owned(), Type::Table)])
    }

    fn save(store: &Store, code: &str, content: &str) -> SavedResult {
        let draft = store.draft().expect("draft");
        fs::write(draft.result("output", &Type::Table), content).expect("write");
        let saved = store.save(&recipe(code), draft, &gives()).expect("save");
        saved.results["output"].clone()
    }

    fn files(store: &Store, folder: &str) -> usize {
        fs::read_dir(store.root.join(folder))
            .expect("folder")
            .count()
    }

    fn content(store: &Store, code: &str) -> Option<String> {
        let saved = store.get(&recipe(code).key()).expect("get")?;
        Some(fs::read_to_string(&saved.results["output"].path).expect("read"))
    }

    #[test]
    fn looking_for_a_result_creates_nothing() {
        let folder = tempfile::tempdir().expect("folder");
        assert_eq!(content(&Store::new(folder.path()), "a"), None);
        assert!(!folder.path().join(".cakrawala").exists());
    }

    #[test]
    fn a_run_is_seen_while_it_goes_on() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        assert!(!store.is_running());
        assert!(!store.root.exists());
        let one = store.runs().expect("lock");
        let two = store.runs().expect("lock");
        // As in another program.
        let other = Store::new(folder.path());
        assert!(other.is_running());
        drop(one);
        assert!(other.is_running());
        drop(two);
        assert!(!other.is_running());
        let _looks = other.in_use().expect("lock");
        assert!(!store.is_running());
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_that_is_a_link_is_not_followed() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        drop(store.runs().expect("lock"));
        let lock = store.root.join(RUNNING);
        let other = folder.path().join("other");
        fs::rename(&lock, &other).expect("move");
        let held = File::open(&other).expect("open");
        held.lock().expect("lock");
        std::os::unix::fs::symlink(&other, &lock).expect("link");
        assert!(!store.is_running());
        assert!(store.runs().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn other_users_cannot_look_inside() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        save(&store, "a", "one");
        let mode = fs::metadata(&store.root)
            .expect("folder")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn a_shipped_folder_cannot_redirect_writes() {
        use std::os::unix::fs::symlink;
        for link in ["", "drafts", "keys", "results"] {
            let folder = tempfile::tempdir().expect("folder");
            let outside = tempfile::tempdir().expect("folder");
            let store = Store::new(folder.path());
            if !link.is_empty() {
                fs::create_dir(&store.root).expect("create");
            }
            // Joining "" adds a slash, which would follow the link.
            let from = if link.is_empty() {
                store.root.clone()
            } else {
                store.root.join(link)
            };
            symlink(outside.path(), from).expect("link");
            assert!(store.draft().is_err(), "{link:?} is a link");
            let written = fs::read_dir(outside.path()).expect("folder").count();
            assert_eq!(written, 0, "{link:?} is a link");
        }
    }

    /// uv would change or empty whatever is behind the link.
    #[cfg(unix)]
    #[test]
    fn shipped_packages_cannot_be_a_link() {
        for link in ["python", "python/a", "python/a.lock"] {
            let folder = tempfile::tempdir().expect("folder");
            let outside = tempfile::tempdir().expect("folder");
            let store = Store::new(folder.path());
            let from = store.root.join(link);
            fs::create_dir_all(from.parent().expect("parent")).expect("create");
            std::os::unix::fs::symlink(outside.path(), from).expect("link");
            assert!(store.packages("a").is_err(), "{link:?} is a link");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_shipped_gitignore_cannot_overwrite_another_file() {
        let folder = tempfile::tempdir().expect("folder");
        let precious = folder.path().join("precious");
        fs::write(&precious, "keep me").expect("write");
        let store = Store::new(folder.path());
        fs::create_dir(&store.root).expect("create");
        std::os::unix::fs::symlink(&precious, store.root.join(".gitignore")).expect("link");
        save(&store, "a", "one");
        assert_eq!(fs::read_to_string(&precious).expect("read"), "keep me");
    }

    #[cfg(unix)]
    #[test]
    fn a_shipped_folder_is_made_private() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        fs::create_dir(&store.root).expect("create");
        fs::set_permissions(&store.root, fs::Permissions::from_mode(0o755)).expect("open up");
        save(&store, "a", "one");
        let mode = fs::metadata(&store.root)
            .expect("folder")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn a_new_result_replaces_the_old_one() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        save(&store, "a", "one");
        save(&store, "a", "two");
        let reopened = Store::new(folder.path());
        assert_eq!(content(&reopened, "a").as_deref(), Some("two"));
    }

    #[test]
    fn equal_results_are_kept_once() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        save(&store, "a", "same");
        save(&store, "b", "same");
        assert_eq!((files(&store, "results"), files(&store, "keys")), (1, 2));
        assert_eq!(files(&store, "drafts"), 0);
    }

    /// Steps with the same code and data have the same key.
    #[test]
    fn steps_that_are_the_same_can_save_at_once() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..25 {
                        save(&store, "a", "one");
                    }
                });
            }
        });
        assert_eq!(content(&store, "a").as_deref(), Some("one"));
    }

    #[test]
    fn what_is_known_about_a_file_can_change_while_somebody_reads_it() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let path = folder.path().join("a.csv");
        let remember = |print: &str| {
            store.remember_content(&path, print.to_owned(), "content".to_owned(), None)
        };
        remember("one").expect("first");
        let _open = File::open(store.look_path(&path)).expect("open");
        remember("two").expect("second");
        assert!(store.known_content(&path, "two").is_some());
    }

    #[test]
    fn sweeping_keeps_what_a_branch_uses() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let own = store.root.join("branches/x/.cakrawala");
        let branch = Store::with_own(folder.path(), own);
        save(&store, "a", "one");
        save(&store, "b", "two");
        branch.prepare().expect("folders");
        assert_eq!(content(&branch, "a").as_deref(), Some("one"));
        for (code, now) in [("a", "three"), ("b", "four")] {
            let mut draft = store.draft().expect("draft");
            fs::write(draft.result("output", &Type::Table), now).expect("write");
            draft.identify("output", &now).expect("identify");
            store.save(&recipe(code), draft, &gives()).expect("save");
        }
        let in_use = store.in_use().expect("lock").expect("free");
        store.sweep(in_use).expect("sweep");
        assert_eq!(files(&store, "results"), 3, "all but `two`");
        assert_eq!(content(&branch, "a").as_deref(), Some("one"));
        assert_eq!(content(&store, "a").as_deref(), Some("three"));
    }

    #[test]
    fn an_unsaved_draft_disappears() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        drop(store.draft().expect("draft"));
        assert_eq!(files(&store, "drafts"), 0);
    }

    #[test]
    fn an_entry_cannot_point_outside_the_store() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        save(&store, "a", "inside");
        fs::write(folder.path().join("secret"), "abc").expect("write");
        let result = EntryResult {
            hash: "../../secret".to_owned(),
            kind: Type::Table,
            bytes: 3,
            stamp: String::new(),
            identity: None,
            files: None,
        };
        let entry = Entry {
            results: BTreeMap::from([("output".to_owned(), result)]),
            recipe: recipe("a"),
            made: None,
        };
        let text = serde_json::to_vec(&entry).expect("json");
        fs::write(key_path(&store.root, &recipe("a").key()), text).expect("write");
        assert_eq!(content(&store, "a"), None);
    }

    /// The project may have written a newer answer in the meantime, and an older
    /// one must not come back.
    #[test]
    fn reading_in_a_branch_writes_nothing_in_the_keys_of_the_project() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let branch = Store::with_own(folder.path(), store.root.join("branches/x/.cakrawala"));
        branch.prepare().expect("folders");
        let saved = save(&store, "a", "whole");
        // With another time, the note about it is no longer right.
        change(&saved.path, "whole");
        let key = key_path(&store.root, &recipe("a").key());
        let before = fs::read(&key).expect("read");
        assert_eq!(content(&branch, "a").as_deref(), Some("whole"));
        assert_eq!(fs::read(&key).expect("read"), before);
        // The branch has noted it for itself.
        let own = key_path(&branch.own, &recipe("a").key());
        assert_ne!(fs::read(own).expect("read"), before);
    }

    /// Each has a store of its own, as two programs have.
    #[test]
    fn a_project_and_a_branch_can_save_the_same_at_once() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let branch = Store::with_own(folder.path(), store.root.join("branches/x/.cakrawala"));
        branch.prepare().expect("folders");
        let gives = BTreeMap::from([("output".to_owned(), Type::Folder)]);
        let both = std::sync::Barrier::new(2);
        let work = |store: &Store| {
            let mut problems = Vec::new();
            for round in 0..300 {
                let draft = store.draft().expect("draft");
                let result = draft.result("output", &Type::Folder);
                fs::create_dir(&result).expect("create");
                fs::write(result.join("x"), round.to_string()).expect("write");
                both.wait();
                let saved = store.save(&recipe(&round.to_string()), draft, &gives);
                both.wait();
                match saved {
                    Ok(saved) if saved.results["output"].path.join("x").is_file() => {}
                    Ok(_) => problems.push(format!("{round}: it is gone")),
                    Err(error) => problems.push(format!("{round}: {error}")),
                }
            }
            problems
        };
        let (one, two) = std::thread::scope(|scope| {
            let one = scope.spawn(|| work(&store));
            let two = scope.spawn(|| work(&branch));
            (one.join().expect("one"), two.join().expect("two"))
        });
        assert_eq!([one, two].concat(), [""; 0]);
    }

    /// Copying a project changes the times of its files.
    #[test]
    fn a_result_with_another_time_counts_if_its_content_is_right() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let saved = save(&store, "a", "whole");
        fs::remove_file(&saved.path).expect("delete");
        fs::write(&saved.path, "whole").expect("write");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));
    }

    #[test]
    fn a_collected_folder_has_the_same_hash_as_one_made_by_hand() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let one = save(&store, "a", "1");
        let gives = BTreeMap::from([("output".to_owned(), Type::Folder)]);

        let draft = store.draft().expect("draft");
        let inner = draft.result("output", &Type::Folder);
        fs::create_dir(&inner).expect("create");
        fs::write(inner.join("x"), "2").expect("write");
        let two = store.save(&recipe("b"), draft, &gives).expect("save");

        let mut draft = store.draft().expect("draft");
        let parts = [
            ("sub/a.txt".to_owned(), &one),
            ("two".to_owned(), &two.results["output"]),
        ];
        draft.collect("output", &parts).expect("collect");
        let saved = store.save(&recipe("c"), draft, &gives).expect("save");
        let result = &saved.results["output"];
        assert_eq!(
            files::hash(&result.path, Belongs::ToStore).expect("hash"),
            result.hash
        );
        assert_eq!(
            fs::read_to_string(result.path.join("two/x")).expect("read"),
            "2"
        );
    }

    /// Changes a file on purpose, at another time than it was made.
    fn change(path: &Path, text: &str) {
        fs::remove_file(path).expect("delete");
        fs::write(path, text).expect("write");
        touch(path);
    }

    fn touch(path: &Path) {
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(9);
        let file = fs::OpenOptions::new().append(true).open(path);
        file.and_then(|file| file.set_modified(later))
            .expect("set the time");
    }

    /// Saves a folder with the result of `a` in it.
    fn collect(store: &Store) -> SavedResult {
        let one = save(store, "a", "1");
        let mut draft = store.draft().expect("draft");
        let parts = [("one.txt".to_owned(), &one)];
        draft.collect("output", &parts).expect("collect");
        let gives = BTreeMap::from([("output".to_owned(), Type::Folder)]);
        let saved = store.save(&recipe("all"), draft, &gives).expect("save");
        saved.results["output"].clone()
    }

    #[test]
    fn a_damaged_folder_counts_as_missing_and_can_be_repaired() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let inside = collect(&store).path.join("one.txt");
        let found = |code: &str| store.get(&recipe(code).key()).expect("get").is_some();
        assert!(found("all"));
        change(&inside, "X");
        assert!(!found("all"), "same size, other content");
        collect(&store);
        assert_eq!(fs::read_to_string(&inside).expect("read"), "1");
        assert!(found("all"));
    }

    /// The files in a collected folder are the saved results themselves.
    #[test]
    fn a_change_in_a_collected_folder_shows_in_its_parts() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let inside = collect(&store).path.join("one.txt");
        let mut permissions = fs::metadata(&inside).expect("file").permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&inside, permissions).expect("make writable");
        fs::write(&inside, "X").expect("write in place");
        touch(&inside);
        for code in ["a", "all"] {
            let found = store.get(&recipe(code).key()).expect("get");
            assert!(found.is_none(), "{code}");
        }
    }

    /// Many ways to copy a project leave out empty folders.
    #[test]
    fn a_result_can_be_read_where_nothing_can_be_written() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        change(&save(&store, "a", "whole").path, "whole");
        fs::remove_dir(store.root.join("drafts")).expect("delete");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));
    }

    #[cfg(unix)]
    #[test]
    fn looking_for_a_result_does_not_write_through_a_link() {
        let folder = tempfile::tempdir().expect("folder");
        let outside = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        change(&save(&store, "a", "whole").path, "whole");
        fs::rename(store.root.join("keys"), outside.path().join("keys")).expect("move");
        std::os::unix::fs::symlink(outside.path().join("keys"), store.root.join("keys"))
            .expect("link");
        let entry = key_path(&store.root, &recipe("a").key());
        let before = fs::read(&entry).expect("read");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));
        assert_eq!(fs::read(&entry).expect("read"), before);
    }

    #[test]
    fn a_damaged_result_counts_as_missing_and_can_be_repaired() {
        let folder = tempfile::tempdir().expect("folder");
        let store = Store::new(folder.path());
        let key = recipe("a").key();

        let saved = save(&store, "a", "whole");
        let damage = |text: &str| {
            // Results are read-only, so this takes some force.
            change(&saved.path, text);
        };
        damage("ha");
        assert_eq!(content(&store, "a"), None);
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));

        // Damage that does not show in the size.
        damage("wXole");
        assert_eq!(content(&store, "a"), None);
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));

        fs::write(key_path(&store.root, &key), "{").expect("damage");
        assert_eq!(content(&store, "a"), None);
        fs::remove_file(&saved.path).expect("delete");
        save(&store, "a", "whole");
        assert_eq!(content(&store, "a").as_deref(), Some("whole"));
    }
}
