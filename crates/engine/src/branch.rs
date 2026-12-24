//! A branch: a copy of the steps of a project, to try things in. Its data is read
//! where it is, and its results are saved together with those of the project.
//!
//! This file knows how the folder of a branch looks, and nothing else does:
//!
//! - `.cakrawala/branches/NAME/` has the copy, with the same paths as in the
//!   project
//! - `.cakrawala/` inside of that has the keys, logs and ledger of the branch, the
//!   names of the Python packages it uses, and `branch.json` with the version of
//!   all this

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::files::{self, Belongs};
use crate::for_each;
use crate::ledger::Ledger;
use crate::manifest::FILE;
use crate::problem::Problem;
use crate::project::{self, Kind, Project, Reuse};
use crate::python::{LOCK_FILE, PROJECT_FILE};
use crate::recipe::{self, Data};
use crate::store::{self, ROOT, Store, if_exists, refuse_link};

/// Raise this when the folder of a branch looks different.
const VERSION: u32 = 1;

const BRANCHES: &str = "branches";
const MARK: &str = "branch.json";

/// Windows does not like long paths, and the steps come after the name.
const LONGEST_NAME: usize = 40;

/// Files that `uv` looks for by itself.
const FOR_PYTHON: &[&str] = &[
    PROJECT_FILE,
    LOCK_FILE,
    "uv.toml",
    ".python-version",
    ".python-versions",
];

/// What `MARK` contains.
#[derive(Serialize, Deserialize)]
struct Mark {
    version: u32,
}

#[derive(Debug)]
pub struct Branch {
    /// Both are complete paths.
    folder: PathBuf,
    project: PathBuf,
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
        if project.folder != project.data_folder {
            return Err("a branch cannot have branches of its own".to_owned());
        }
        let problem = |error: io::Error| format!("could not make the branch `{name}`: {error}");
        let _in_use = store
            .in_use()
            .map_err(problem)?
            .ok_or("this project is being cleared right now; try again in a moment")?;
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
        new.copy(project)?;
        new.fill(project, data)
            .map_err(|reason| format!("could not make the branch `{name}`: {reason}"))?;
        let branches = branch.project.join(ROOT).join(BRANCHES);
        fs::create_dir_all(&branches)
            .and_then(|()| refuse_link(&branches))
            .and_then(|()| fs::rename(&new.folder, &branch.folder))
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
            format!("could not delete the branch `{name}`, because this project is running or being cleared right now; try again after that")
        })?;
        // It goes away completely or not at all: the folder is moved first.
        let draft = store.draft().map_err(problem)?;
        let old = draft.file("branch");
        fs::rename(&branch.folder, &old).map_err(problem)?;
        // It is gone from here on. What cannot be deleted now, for example because it is
        // open on Windows, stays in `drafts` until someone clears the project.
        let _ = store::remove(&old);
        Ok(())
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
        let mut problems = Vec::new();
        self.find_links(&self.folder, "", &mut problems);
        if !problems.is_empty() {
            problems.sort();
            return Err(problems);
        }
        let mut project = project::load_branch(&self.folder, &self.project)?;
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

    /// Copies every file that the project names.
    fn copy(&self, project: &Project) -> Result<(), String> {
        let mut names = BTreeSet::from([FILE.to_owned()]);
        for node in &project.nodes {
            match &node.kind {
                Kind::Data(_) => {}
                Kind::Sql { path, .. } => {
                    names.insert(path.clone());
                }
                Kind::Remote(remote) => {
                    names.insert(remote.path.clone());
                }
                Kind::Command(command) => {
                    let named = recipe::named_files(&self.project, command);
                    names.extend(named.map(|name| files::with_slashes(&name)));
                    if command.python.is_some() {
                        let there = FOR_PYTHON
                            .iter()
                            .filter(|name| self.project.join(name).exists());
                        names.extend(there.map(|name| (*name).to_owned()));
                    }
                }
            }
        }
        for name in &names {
            let could_not = |reason: String| format!("`{name}` cannot be in a branch: {reason}");
            let parts = files::inside(name).map_err(could_not)?;
            if parts[0].eq_ignore_ascii_case(ROOT) {
                return Err(could_not("that folder belongs to Cakrawala".to_owned()));
            }
            let from = self.project.join(name);
            let outside = files::outside(&from, &self.project);
            if !outside
                .map_err(|error| could_not(error.to_string()))?
                .is_empty()
            {
                return Err(could_not(
                    "it is a link to a file outside the project".to_owned(),
                ));
            }
            let to = self.folder.join(parts.join("/"));
            files::copy(&from, &to, Belongs::ToUser)
                .map_err(|error| could_not(error.to_string()))?;
        }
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

        let mut project = self.load().map_err(|problems| {
            let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
            problems.join("\n")
        })?;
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

/// Small letters only, because `Faster` and `faster` are one folder on some
/// systems.
fn check_name(name: &str) -> Result<(), String> {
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
