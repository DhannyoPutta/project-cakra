//! A branch: a copy of the steps of a project, to try things in. Its data is read
//! where it is, and its results are saved together with those of the project.
//!
//! This file knows how the folder of a branch looks, and nothing else does:
//!
//! - `.cakrawala/branches/NAME/` has the copy, with the same paths as in the
//!   project
//! - `.cakrawala/` inside of that has the keys, logs and ledger of the branch, the
//!   names of the Python packages it uses, `branch.json` with the version of all
//!   this, `base.json` with a number of its own and what the project was when the branch
//!   began, or what it was then with everything that the user took since,
//!   `writing.lock`, so that nobody writes files while the branch runs, and
//!   `running.lock`, so that an agent runs it only once at a time

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::approval::visible;
use crate::binding;
use crate::files::{self, Belongs};
use crate::for_each;
use crate::ledger::Ledger;
use crate::manifest::FILE;
use crate::moved;
use crate::problem::Problem;
use crate::project::{self, Kind, Project, Reuse};
use crate::proposal::pages;
use crate::proposal::side::{self, Side};
use crate::python::FOR_PYTHON;
use crate::recipe::{self, Data};
use crate::scout::Scout;
use crate::store::{self, ROOT, Store, held, if_exists, refuse_link};
use crate::stories;

/// Raise this when the folder of a branch looks different.
const VERSION: u32 = 4;

const BRANCHES: &str = "branches";
const MARK: &str = "branch.json";
const BASE: &str = "base.json";

/// Held together by all runs, or alone by one that writes.
const WRITING: &str = "writing.lock";

/// Held alone by the one run of an agent.
const RUNNING: &str = "running.lock";

/// How long to wait for others that write, before it counts as a run.
const PATIENCE: Duration = Duration::from_secs(1);

/// The largest text for `write` and `read`, in bytes. As much as a question about a program
/// can show.
const LONGEST_TEXT: usize = 256 * 1024;

/// The user was told that an agent sees this many rows at a time. A file that is no code
/// can be data, because a step can name one in `uses`.
const LINES_OF_DATA: usize = 20;

/// The endings of code. Everything else counts as data.
const CODE: &[&str] = &[
    "sql", "py", "toml", "sh", "ps1", "r", "jl", "js", "ts", "rb", "pl",
];

/// Windows does not like long paths, and the steps come after the name.
const LONGEST_NAME: usize = 40;

/// What `MARK` contains.
#[derive(Serialize, Deserialize)]
struct Mark {
    version: u32,
}

/// What `BASE` contains.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Start {
    /// Another one for each branch, also for a later one with the same name.
    pub id: String,
    /// The project when the branch began, with what the user took of it since.
    pub side: Side,
}

#[derive(Debug)]
pub struct Branch {
    /// Both are complete paths.
    folder: PathBuf,
    project: PathBuf,
}

/// What is in a file of a branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    /// All of it.
    Code(String),
    /// The first lines of what can be data, and whether there are more.
    Start(Vec<String>, bool),
}

/// As long as this exists, no agent starts another run of the branch, and nobody writes
/// its files.
#[derive(Debug)]
pub struct Held {
    _alone: File,
    _still: File,
}

/// Whether this folder is in a branch. What an agent wrote there is no project of the
/// user, so a yes to it has to come from `cakrawala approve --branch`.
pub fn is_inside_one(folder: &Path) -> io::Result<bool> {
    let folder = folder.canonicalize()?;
    let mut places = folder.ancestors();
    Ok(places.any(|place| place.ends_with(Path::new(ROOT).join(BRANCHES))))
}

impl Branch {
    /// Copies the files that the project names. `data` and `store` are those of the
    /// project, which needs its logins already. What is up to date there is up to
    /// date in the branch.
    pub fn create(
        project: &Project,
        data: &Data,
        store: &Store,
        name: &str,
    ) -> Result<Self, String> {
        check_name(name)?;
        if project.is_branch() {
            return Err("a branch cannot have branches of its own".to_owned());
        }
        let problem = |error: io::Error| format!("could not make the branch `{name}`: {error}");
        let _in_use = store
            .in_use()
            .map_err(problem)?
            .ok_or("this project is being changed right now; try again in a moment")?;
        let branch = Self::at(&project.folder, name).map_err(problem)?;
        if if_exists(fs::symlink_metadata(&branch.folder))
            .map_err(problem)?
            .is_some()
        {
            return Err(format!("there is a branch `{name}` already"));
        }

        // It appears complete or not at all.
        let draft = store.draft().map_err(problem)?;
        let new = Self {
            folder: draft.file("branch"),
            project: branch.project.clone(),
        };
        new.take_files_of(project)?;
        new.fill(project, data)
            .map_err(|reason| format!("could not make the branch `{name}`: {reason}"))?;
        let branches = branch.project.join(ROOT).join(BRANCHES);
        fs::create_dir_all(&branches)
            .and_then(|()| refuse_link(&branches))
            .and_then(|()| moved::rename(&new.folder, &branch.folder))
            .map_err(problem)?;
        Ok(branch)
    }

    /// Finds a branch by its name.
    pub fn open(project_folder: &Path, name: &str) -> Result<Self, String> {
        check_name(name)?;
        let problem = |error: io::Error| format!("could not open the branch `{name}`: {error}");
        let branch = Self::at(project_folder, name).map_err(problem)?;
        let root = branch.project.join(ROOT);
        for folder in [root.clone(), root.join(BRANCHES), branch.folder.clone()] {
            if if_exists(refuse_link(&folder)).map_err(problem)?.is_none() {
                return Err(format!("there is no branch `{name}`"));
            }
        }
        refuse_link(&branch.own()).map_err(problem)?;
        let mark = branch.own().join(MARK);
        refuse_link(&mark).map_err(problem)?;
        let mark = fs::read(mark).map_err(problem)?;
        match serde_json::from_slice(&mark) {
            Ok(Mark { version: VERSION }) => Ok(branch),
            _ => Err(format!(
                "the branch `{name}` was made by another version of Cakrawala; delete it and start a new one"
            )),
        }
    }

    /// The names of all branches of a project, sorted.
    pub fn names(project_folder: &Path) -> io::Result<Vec<String>> {
        let own = all_own(&std::path::absolute(project_folder)?.join(ROOT))?;
        let name = |own: &PathBuf| Some(own.parent()?.file_name()?.to_str()?.to_owned());
        let mut names: Vec<String> = own.iter().filter_map(name).collect();
        names.retain(|name| check_name(name).is_ok());
        names.sort();
        Ok(names)
    }

    /// Deletes a branch with everything that was changed in it, also one of another
    /// version. Its results stay where they are, until someone clears the project.
    pub fn delete(project_folder: &Path, name: &str) -> Result<(), String> {
        check_name(name)?;
        let problem = |error: io::Error| format!("could not delete the branch `{name}`: {error}");
        let branch = Self::at(project_folder, name).map_err(problem)?;
        let root = branch.project.join(ROOT);
        // Not through a link: what is behind it is no branch.
        for folder in [&root, &root.join(BRANCHES), &branch.folder] {
            if if_exists(refuse_link(folder)).map_err(problem)?.is_none() {
                return Err(format!("there is no branch `{name}`"));
            }
        }
        let store = Store::new(&branch.project);
        let _alone = store.alone().map_err(problem)?.ok_or_else(|| {
            format!("could not delete the branch `{name}`, because this project is running or being changed right now; try again after that")
        })?;
        // It goes away completely or not at all: the folder is moved first.
        let draft = store.draft().map_err(problem)?;
        let old = draft.file("branch");
        moved::rename(&branch.folder, &old).map_err(problem)?;
        // It is gone from here on. What cannot be deleted now, for example because it is
        // open on Windows, stays in `drafts` until someone clears the project.
        let _ = store::remove(&old);
        Ok(())
    }

    /// The same for a copy that is somewhere else and has no part of ours. It can only be
    /// loaded.
    pub(crate) fn copy_at(folder: &Path, project_folder: &Path) -> io::Result<Self> {
        Ok(Self {
            folder: folder.to_owned(),
            project: std::path::absolute(project_folder)?,
        })
    }

    /// From what the branch goes on.
    pub(crate) fn base(&self) -> Result<Start, String> {
        let path = self.own().join(BASE);
        let text = refuse_link(&path).and_then(|()| fs::read(path));
        text.and_then(|text| Ok(serde_json::from_slice(&text)?))
            .map_err(|error| format!("could not read from what the branch began: {error}"))
    }

    /// Lets the branch go on from what the user took: these steps, as they are in `there`.
    /// Does nothing if they are from a branch with another `id` and the same name.
    pub(crate) fn begin_again(
        &self,
        id: &str,
        there: &Side,
        taken: &BTreeSet<String>,
    ) -> Result<(), String> {
        let mut base = self.base()?;
        if base.id != id {
            return Ok(());
        }
        base.side = base.side.with(there, taken);
        let text = |error: io::Error| error.to_string();
        let mut file = tempfile::NamedTempFile::new_in(self.own()).map_err(text)?;
        let base = serde_json::to_vec(&base).map_err(io::Error::from);
        base.and_then(|base| file.write_all(&base)).map_err(text)?;
        moved::put(file.into_temp_path(), &self.own().join(BASE)).map_err(text)
    }

    fn at(project_folder: &Path, name: &str) -> io::Result<Self> {
        let project = std::path::absolute(project_folder)?;
        Ok(Self {
            folder: project.join(ROOT).join(BRANCHES).join(name),
            project,
        })
    }

    /// Where the copy is. Its files can be changed there.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn own(&self) -> PathBuf {
        self.folder.join(ROOT)
    }

    /// For everything that needs a store. Clearing waits for `Store::in_use` of a
    /// branch as it does for the one of the project.
    pub fn store(&self) -> Store {
        Store::with_own(&self.project, self.own())
    }

    /// Loads the steps as they are in the branch now. It needs `use_logins`, as every
    /// project does.
    pub fn load(&self) -> Result<Project, Vec<Problem>> {
        self.load_for(Scout::default())
    }

    /// The same for an agent.
    pub(crate) fn load_for(&self, scout: Scout) -> Result<Project, Vec<Problem>> {
        let mut project = self.load_as_it_is(scout)?;
        for node in &mut project.nodes {
            // The saved result is the one that the user has. Asking or running
            // again would compare the steps on something else.
            match &mut node.kind {
                Kind::Command(command) => command.reuse = true,
                Kind::Remote(remote) => remote.reuse = Reuse::Always,
                Kind::Data(_) | Kind::Sql { .. } => {}
            }
        }
        Ok(project)
    }

    /// With everything that the project file says about running again.
    pub(crate) fn load_as_it_is(&self, scout: Scout) -> Result<Project, Vec<Problem>> {
        let mut problems = Vec::new();
        self.find_links(&self.folder, "", &mut problems);
        if !problems.is_empty() {
            problems.sort();
            return Err(problems);
        }
        project::load_branch(&self.folder, &self.project, scout)
    }

    /// Where a file of the branch is, or will be. The path is as in a project file.
    pub fn path(&self, path: &str) -> Result<PathBuf, String> {
        let parts = files::inside(path)?;
        let refused = || format!("`{path}` is not a file of the branch");
        // An empty part or a dot is harmless, but nobody needs two names for a file.
        if parts.join("/") != path || parts[0].eq_ignore_ascii_case(ROOT) {
            return Err(refused());
        }
        let real = |path: &Path| path.canonicalize().map_err(|_| refused());
        let (folder, own) = (real(&self.folder)?, real(&self.own())?);
        let mut full = self.folder.clone();
        for part in parts {
            full.push(part);
            // Windows can have a second, shorter name for a folder.
            if let Ok(found) = fs::symlink_metadata(&full) {
                let real = real(&full)?;
                if found.is_symlink() || !real.starts_with(&folder) || real.starts_with(&own) {
                    return Err(refused());
                }
            }
        }
        Ok(full)
    }

    /// The names of its files, as in a project file, sorted. Without hidden files, links
    /// and everything else that nobody should get through a branch.
    pub fn files(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        let mut waiting = vec![(String::new(), self.folder.clone())];
        while let Some((prefix, folder)) = waiting.pop() {
            for entry in fs::read_dir(folder)? {
                let entry = entry?;
                let name = entry.file_name();
                let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
                    continue;
                };
                let name = format!("{prefix}{name}");
                // This does not follow a link.
                let found = entry.file_type()?;
                if found.is_dir() {
                    waiting.push((format!("{name}/"), entry.path()));
                } else if found.is_file() {
                    names.push(name);
                }
            }
        }
        names.sort();
        Ok(names)
    }

    /// What is in one of `files`. Only code comes as a whole.
    pub fn read(&self, path: &str) -> Result<Text, String> {
        let shown = visible(path);
        let problem = |error: io::Error| format!("could not read `{shown}`: {error}");
        if !self
            .files()
            .map_err(problem)?
            .iter()
            .any(|name| name == path)
        {
            return Err(format!("`{shown}` is not a file of the branch"));
        }
        let mut text = Vec::new();
        // One more, to see whether there is more.
        let most = LONGEST_TEXT as u64 + 1;
        File::open(self.path(path)?)
            .and_then(|file| file.take(most).read_to_end(&mut text))
            .map_err(problem)?;
        // A link can have come in the meantime.
        self.path(path)?;
        let is_cut = text.len() > LONGEST_TEXT;
        let not_text = |_| format!("`{shown}` is not a text");
        // Nobody can change a story who only knows how it begins.
        let is_text = is_code(path) || stories::step_of(path).is_some();
        if !is_text {
            // It can be cut in the middle of a letter.
            let whole = match std::str::from_utf8(&text) {
                Err(error) if is_cut && error.error_len().is_none() => error.valid_up_to(),
                _ => text.len(),
            };
            text.truncate(whole);
            let text = String::from_utf8(text).map_err(not_text)?;
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            let mut lines = text.lines().map(str::to_owned);
            let start = lines.by_ref().take(LINES_OF_DATA).collect();
            return Ok(Text::Start(start, is_cut || lines.next().is_some()));
        }
        if is_cut {
            return Err(format!(
                "`{shown}` is too long: only files up to {} KB can be read",
                LONGEST_TEXT / 1024
            ));
        }
        String::from_utf8(text).map(Text::Code).map_err(not_text)
    }

    /// Makes sure that `write` changes nothing until the file is dropped. Every run
    /// of the branch needs it. `None` if something is being written right now.
    pub fn keep_still(&self) -> io::Result<Option<File>> {
        let file = self.lock_file(WRITING)?;
        Self::soon(|| held(file.try_lock_shared())).map(|held| held.then_some(file))
    }

    /// Lets one run of an agent begin. Others would only do the same work once more, and
    /// pay for it once more.
    pub fn start_run(&self) -> Result<Held, String> {
        let problem = |error: io::Error| format!("could not lock the branch: {error}");
        let alone = self.lock_file(RUNNING).map_err(problem)?;
        if !held(alone.try_lock()).map_err(problem)? {
            return Err("this branch is running already".to_owned());
        }
        let still = self.keep_still().map_err(problem)?;
        let still = still.ok_or("a file of this branch is being written right now")?;
        Ok(Held {
            _alone: alone,
            _still: still,
        })
    }

    /// Writes a file of the branch, for someone who should not get anywhere else. A
    /// file that is there already is the old one or the new one, and never half of it.
    pub fn write(&self, path: &str, text: &str) -> Result<(), String> {
        let shown = visible(path);
        let problem = |error: io::Error| format!("could not write `{shown}`: {error}");
        if files::is_hidden(Path::new(path)) {
            return Err(format!(
                "`{shown}` is hidden, because a part of its name begins with a dot"
            ));
        }
        if text.len() > LONGEST_TEXT {
            return Err(format!(
                "the text for `{shown}` is too long: a file can have {} KB",
                LONGEST_TEXT / 1024
            ));
        }
        let store = self.store();
        let _in_use = store
            .in_use()
            .map_err(problem)?
            .ok_or("this project is being changed right now; try again in a moment")?;
        let alone = self.lock_file(WRITING).map_err(problem)?;
        if !Self::soon(|| held(alone.try_lock())).map_err(problem)? {
            return Err("this branch is running, so its files cannot change now".to_owned());
        }

        let to = self.path(path)?;
        let before = if_exists(fs::symlink_metadata(&to)).map_err(problem)?;
        if before.as_ref().is_some_and(|before| !before.is_file()) {
            return Err(format!("`{shown}` is not a file"));
        }
        let folder = to.parent().unwrap_or(&self.folder);
        fs::create_dir_all(folder).map_err(problem)?;
        let draft = store.draft().map_err(problem)?;
        let new = draft.file("written");
        let mut file = File::create_new(&new).map_err(problem)?;
        file.write_all(text.as_bytes())
            .and_then(|()| match &before {
                Some(before) => file.set_permissions(before.permissions()),
                None => Ok(()),
            })
            .and_then(|()| file.sync_all())
            .map_err(problem)?;
        drop(file);
        // Once more, now that its folders are there. Someone could have put a link in
        // the way.
        let to = self.path(path)?;
        moved::rename(&new, &to).map_err(problem)
    }

    fn lock_file(&self, name: &str) -> io::Result<File> {
        let own = self.own();
        refuse_link(&own)?;
        let path = own.join(name);
        if_exists(refuse_link(&path))?;
        File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
    }

    /// Whether it works within a moment. Writing takes no longer than that.
    fn soon(mut works: impl FnMut() -> io::Result<bool>) -> io::Result<bool> {
        let until = Instant::now() + PATIENCE;
        loop {
            if works()? {
                return Ok(true);
            }
            if Instant::now() > until {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// If a step failed because a file is only in the project, says which one. The
    /// message is the one of the step.
    pub fn undeclared(&self, message: &str) -> Option<String> {
        let is_part = |c: char| c.is_alphanumeric() || "_-./".contains(c);
        let words = message.split(|c| !is_part(c));
        let words = words.map(|word| word.trim_end_matches('.'));
        // Python names a module and not its file.
        let modules = words.clone().map(|word| word.replace('.', "/") + ".py");
        let mut names = words.map(str::to_owned).chain(modules);
        let is_missed = |name: &String| {
            let is_file = |folder: &Path| folder.join(name).is_file();
            files::inside(name).is_ok_and(|parts| parts[0] != ROOT)
                && !files::is_hidden(Path::new(name))
                && is_file(&self.project)
                && !is_file(&self.folder)
        };
        let name = names.find(is_missed)?;
        Some(format!(
            "`{name}` is in the project but not in the branch, because no step names it: add it to `uses` of the step that reads it"
        ))
    }

    /// Copies every file that the project or branch names, with its views and stories.
    pub(crate) fn take_files_of(&self, project: &Project) -> Result<(), String> {
        let mut names = BTreeSet::from([FILE.to_owned()]);
        for node in &project.nodes {
            names.extend(side::names(&project.folder, node));
        }
        for name in &names {
            let could_not = |reason: String| format!("`{name}` cannot be in a branch: {reason}");
            let parts = files::inside(name).map_err(could_not)?;
            if parts[0].eq_ignore_ascii_case(ROOT) {
                return Err(could_not("that folder belongs to Cakrawala".to_owned()));
            }
            let from = project.folder.join(name);
            let outside = project.scout.outside(&from, &project.folder);
            if !outside
                .map_err(|error| could_not(error.to_string()))?
                .is_empty()
            {
                return Err(could_not(
                    "it is a link to a file outside the project".to_owned(),
                ));
            }
            let to = self.folder.join(parts.join("/"));
            files::copy(&from, &to, Belongs::ToUser, &mut |_| project.scout.go_on())
                .map_err(|error| could_not(error.to_string()))?;
        }
        pages::copy(project, &self.folder);
        Ok(())
    }

    /// Makes the part of ours, and notes there what is up to date.
    fn fill(&self, from: &Project, data: &Data) -> Result<(), String> {
        let text = |error: io::Error| error.to_string();
        fs::create_dir_all(self.own()).map_err(text)?;
        let mark = serde_json::to_vec(&Mark { version: VERSION });
        mark.map_err(io::Error::from)
            .and_then(|mark| fs::write(self.own().join(MARK), mark))
            .map_err(text)?;

        let mut project = self.load_for(from.scout.clone()).map_err(|problems| {
            let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
            problems.join("\n")
        })?;
        let base = Start {
            id: binding::random(),
            side: Side::read(&project)?,
        };
        let base = serde_json::to_vec(&base).map_err(io::Error::from);
        base.and_then(|base| fs::write(self.own().join(BASE), base))
            .map_err(text)?;
        // Without them, nobody knows the keys of what came from a database.
        project.use_logins_of(from);
        let store = self.store();
        let mut ledger = Ledger::open(&store).map_err(text)?;
        // Finding a result of the project makes it one of the branch too.
        let recipes = recipe::recipes(&project, data, &store).map_err(text)?;
        for node in &project.nodes {
            if let Kind::Command(command) = &node.kind
                && let Some(python) = &command.python
                && let Ok(packages) = data.packages(&python.packages)
            {
                store.note_packages(&packages.id()).map_err(text)?;
            }
            let Some(Ok(recipe)) = recipes.get(&node.name) else {
                continue;
            };
            if let Kind::Command(command) = &node.kind {
                for key in for_each::keys(&project, data, &store, node, command, recipe) {
                    store.get(&key).map_err(text)?;
                }
            }
            if store.get(&recipe.key()).map_err(text)?.is_some() {
                // Without it, the branch only knows less about what changed.
                let _ = ledger.use_recipe(&node.name, &recipes);
            }
        }
        Ok(())
    }

    /// Reports every link. A program or an editor would follow it out of the branch.
    fn find_links(&self, folder: &Path, prefix: &str, problems: &mut Vec<Problem>) {
        let mut report = |name: &str, message: &str| {
            problems.push(Problem::new(name, None, message.to_owned()));
        };
        let Ok(entries) = fs::read_dir(folder) else {
            return report(prefix, "this folder of the branch cannot be read");
        };
        let mut folders = Vec::new();
        for entry in entries.flatten() {
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            match entry.file_type() {
                Ok(found) if found.is_symlink() => {
                    report(&name, "this is a link, and a branch cannot have any");
                }
                Ok(found) if found.is_dir() && name != ROOT => folders.push((name, entry.path())),
                Ok(_) => {}
                Err(_) => report(&name, "this file of the branch cannot be read"),
            }
        }
        for (name, folder) in folders {
            self.find_links(&folder, &format!("{name}/"), problems);
        }
    }
}

/// The parts of ours in every branch. `root` is the `.cakrawala` of the project.
/// What is only a link is no branch.
pub(crate) fn all_own(root: &Path) -> io::Result<Vec<PathBuf>> {
    let branches = root.join(BRANCHES);
    if if_exists(refuse_link(&branches))?.is_none() {
        return Ok(Vec::new());
    }
    let is_folder = |path: &Path| fs::symlink_metadata(path).is_ok_and(|found| found.is_dir());
    let mut all = Vec::new();
    for entry in fs::read_dir(branches)? {
        let folder = entry?.path();
        let own = folder.join(ROOT);
        if is_folder(&folder) && is_folder(&own) {
            all.push(own);
        }
    }
    Ok(all)
}

/// Whether a file is code or a file of the project, and no data. By its name only, because
/// what is inside can look like anything.
pub fn is_code(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);
    FOR_PYTHON.contains(&name)
        || ending.is_some_and(|ending| CODE.iter().any(|code| ending.eq_ignore_ascii_case(code)))
}

/// Small letters only, because `Faster` and `faster` are one folder on some
/// systems.
pub(crate) fn check_name(name: &str) -> Result<(), String> {
    let is_simple = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
    let starts_well = name.starts_with(|c: char| c.is_ascii_alphanumeric());
    if !starts_well || !name.chars().all(is_simple) || name.len() > LONGEST_NAME {
        return Err(format!(
            "the name of a branch can have small letters, digits, `-` and `_`, and at most {LONGEST_NAME} of them"
        ));
    }
    if files::is_device(name) {
        return Err(format!("`{name}` is a name that Windows keeps for itself"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The agent can look at the branch at that moment.
    #[test]
    fn a_branch_goes_on_while_somebody_reads_from_what_it_began() {
        let folder = tempfile::tempdir().expect("folder");
        let branch = Branch::at(folder.path(), "a").expect("a place");
        fs::create_dir_all(branch.own()).expect("create");
        let base = Start {
            id: "x".to_owned(),
            side: Side::default(),
        };
        let path = branch.own().join(BASE);
        fs::write(&path, serde_json::to_vec(&base).expect("text")).expect("write");
        let _open = File::open(path).expect("open");
        let begun = branch.begin_again("x", &Side::default(), &BTreeSet::new());
        assert_eq!(begun, Ok(()));
    }
}
