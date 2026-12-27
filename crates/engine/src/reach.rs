//! What one step may open inside its sandbox: its inputs, its code, what it `uses`
//! and what it asks for with `allow`. Nothing here takes the word of the project
//! for where a path leads.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::allow::{self, ALLOW};
use crate::approval::visible;
use crate::command::Command;
use crate::files::{self, Belongs};
use crate::installed::Installed;
use crate::project::in_ours;
use crate::recipe;
use crate::sandbox::{Access, Allowed, Sandbox, is_system};
use crate::store::{self, ROOT};
use crate::undeclared::{self, Advice};

/// Tells a program where to keep what it does not want to make again.
const CACHE: &str = "XDG_CACHE_HOME";
/// More links than this in one path are a circle.
const MOST_LINKS: usize = 40;

/// Real files and folders, and the links and folders on the way there.
#[derive(Debug, Clone, Default)]
pub(crate) struct Trail {
    pub real: Vec<PathBuf>,
    pub ways: Vec<PathBuf>,
}

impl Trail {
    /// Adds what is at a complete path, and returns where it really is.
    pub fn follow(&mut self, path: &Path) -> io::Result<PathBuf> {
        let real = self.walk(path)?;
        if !is_system(&real) && !self.real.contains(&real) {
            self.real.push(real.clone());
        }
        Ok(real)
    }

    /// The same, but adds only the way there.
    fn walk(&mut self, path: &Path) -> io::Result<PathBuf> {
        let (real, ways) = route(path)?;
        for way in ways {
            if !self.ways.contains(&way) && !is_system(&way) && way.parent().is_some() {
                self.ways.push(way);
            }
        }
        Ok(real)
    }
}

/// Where a complete path really leads, and every link and folder on the way there.
pub(crate) fn route(path: &Path) -> io::Result<(PathBuf, Vec<PathBuf>)> {
    let mut ways = Vec::new();
    let mut at = PathBuf::new();
    let mut rest = parts(path);
    let mut count = 0;
    while let Some(part) = rest.pop() {
        match Path::new(&part).components().next() {
            Some(Component::ParentDir) => {
                // `a/../b` needs an `a`.
                ways.push(at.clone());
                at.pop();
                continue;
            }
            Some(Component::CurDir) | None => continue,
            // The start of a complete path begins again.
            Some(_) => at.push(&part),
        }
        if !fs::symlink_metadata(&at)?.is_symlink() {
            continue;
        }
        count += 1;
        if count > MOST_LINKS {
            return Err(io::Error::other("its links lead in a circle"));
        }
        ways.push(at.clone());
        rest.extend(parts(&fs::read_link(&at)?));
        at.pop();
    }
    Ok((at, ways))
}

/// The last one first.
fn parts(path: &Path) -> Vec<OsString> {
    let parts = path.components().rev();
    parts.map(|part| part.as_os_str().to_owned()).collect()
}

#[derive(Clone)]
pub(crate) struct Reach {
    sandbox: Sandbox,
    /// Without links.
    project: PathBuf,
    /// Where the data is, which only a branch has somewhere else.
    data_folder: PathBuf,
    files: Installed,
    /// Folders in which it sees the names of files.
    list: Vec<PathBuf>,
    /// What `allow` names, without links.
    allowed: Vec<PathBuf>,
    command: Command,
}

impl Reach {
    /// Everything but the program and the inputs. With `is_unsaved`, the code of the step is
    /// in no file of the project, and comes later with [`Self::code`].
    pub fn new(
        sandbox: Sandbox,
        project: &Path,
        data_folder: &Path,
        command: &Command,
        installed: &Installed,
        is_unsaved: bool,
    ) -> Result<Self, String> {
        let real = project.canonicalize();
        let mut reach = Self {
            sandbox,
            project: real.map_err(|error| format!("the project cannot be found: {error}"))?,
            data_folder: data_folder.to_owned(),
            files: installed.clone(),
            list: Vec::new(),
            allowed: Vec::new(),
            command: command.clone(),
        };
        for path in &command.allow.paths {
            let real = reach.files.trail.follow(&allow::place(path)?);
            let real = real.map_err(|error| {
                format!("`{}` in `{ALLOW}` cannot be found: {error}", visible(path))
            })?;
            reach.allowed.push(real);
        }
        let python = command.python.as_ref();
        let unsaved = python.filter(|_| is_unsaved).map(|python| &python.code);
        for path in recipe::named_files(project, command) {
            if unsaved != Some(&path) {
                reach.own(&path)?;
            }
        }
        if let Some(python) = python.filter(|_| !is_unsaved) {
            // Python looks for its files in the list of names.
            let real = reach.real(&reach.project.join(&python.code), &python.code)?;
            reach.list.extend(real.parent().map(Path::to_owned));
        }
        Ok(reach)
    }

    /// A file or folder of the project. A link can lead out of it, and the user was
    /// not asked about that.
    fn own(&mut self, path: &str) -> Result<(), String> {
        let place = self.project.join(path);
        let mut real = vec![self.real(&place, path)?];
        for link in links(&place, path)? {
            real.push(self.real(&link, path)?);
        }
        let is_known = |real: &PathBuf| {
            let mut known = self.allowed.iter().chain([&self.project]);
            known.any(|known| real.starts_with(known))
        };
        for real in &real {
            let is_ours = store::is_ours(&self.project, real);
            if is_ours.map_err(|error| format!("could not read `{}`: {error}", visible(path)))? {
                return Err(format!(
                    "`{}` leads into `{ROOT}`, where Cakrawala keeps what it saved; use an input instead",
                    visible(path)
                ));
            }
        }
        match real.iter().find(|real| !is_known(real)) {
            None => Ok(()),
            Some(real) => {
                let (path, real) = (visible(path), visible(&real.to_string_lossy()));
                Err(format!(
                    "`{path}` leads to `{real}`, which is outside the project; if the step may read that, it needs `{ALLOW} = [\"{real}\"]`"
                ))
            }
        }
    }

    fn real(&mut self, place: &Path, name: &str) -> Result<PathBuf, String> {
        let real = self.files.trail.follow(place);
        real.map_err(|error| format!("`{}` cannot be found: {error}", visible(name)))
    }

    /// The program to start, found by its name or by a path in the project file.
    pub fn program(&mut self, path: &Path) -> Result<(), String> {
        if self.command.python.is_some() {
            // This one is what uv found, or it would have been installed again.
            self.files.add_known(path);
            return Ok(());
        }
        let is_installed = !self
            .command
            .run
            .first()
            .is_some_and(|name| name.contains('/'));
        match is_installed {
            true => self.files.add_program(path)?,
            false => {
                self.real(path, &path.to_string_lossy())?;
            }
        }
        Ok(())
    }

    /// The folder with the packages of a Python step.
    pub fn packages(&mut self, folder: &Path) -> Result<(), String> {
        self.real(folder, "the packages").map(|_| ())
    }

    /// The code of a step, where Cakrawala wrote it for this run.
    pub fn code(&mut self, file: &Path) -> Result<(), String> {
        let real = self.real(file, "the code")?;
        // Python looks for it in the list of names.
        self.list.extend(real.parent().map(Path::to_owned));
        Ok(())
    }

    /// An input or another file that Cakrawala hands to the step. The user has
    /// agreed to data that is somewhere else. Only what Cakrawala saved may be in
    /// `ROOT`: data there would have the results and temporary files of others.
    pub fn input(&mut self, path: &Path, belongs: Belongs) -> Result<(), String> {
        let name = path.to_string_lossy();
        for place in [path.to_owned()].into_iter().chain(links(path, &name)?) {
            let real = self.real(&place, &name)?;
            if belongs == Belongs::ToUser {
                let is_ours = store::is_ours(&self.data_folder, &real);
                if is_ours.map_err(|error| format!("could not read `{name}`: {error}"))? {
                    return Err(in_ours(&name));
                }
            }
        }
        Ok(())
    }

    /// The program to start instead of this one, its arguments and what to add to
    /// its environment. It writes only into these folders, which exist, and as much as
    /// `memory` into the one that is only in memory. `cache` stays for the next time.
    pub fn start(
        &self,
        program: &Path,
        arguments: &[OsString],
        results: &Path,
        home: &Path,
        cache: Option<&Path>,
        memory: Option<u64>,
    ) -> Result<Start, String> {
        let problem = |error| format!("could not prepare the sandbox: {error}");
        let mut trail = self.files.trail.clone();
        let results = trail.walk(results).map_err(problem)?;
        let home = trail.walk(home).map_err(problem)?;
        let cache = cache.map(|cache| trail.walk(cache)).transpose();
        let cache = cache.map_err(problem)?;
        let access = Access::Only(Allowed {
            read: trail.real,
            ways: trail.ways,
            list: self.list.clone(),
            write: vec![results],
            temporary: [home.clone()].into_iter().chain(cache.clone()).collect(),
            network: self.command.allow.network,
            gpu: self.command.allow.gpu,
            shared_memory: memory,
        });
        let (program, arguments) = self.sandbox.start(&access, program, arguments);
        let mut environment: Vec<(&str, OsString)> = [
            ("HOME", ""),
            ("TMPDIR", ""),
            ("TMP", ""),
            ("TEMP", ""),
            (CACHE, ".cache"),
            ("XDG_CONFIG_HOME", ".config"),
            ("XDG_DATA_HOME", ".local/share"),
        ]
        .into_iter()
        .map(|(name, inside)| match inside {
            "" => (name, home.clone().into()),
            inside => (name, home.join(inside).into()),
        })
        .collect();
        if let Some(cache) = cache {
            environment.retain(|(name, _)| *name != CACHE);
            environment.push((CACHE, cache.into()));
        }
        if let Some(own) = &self.files.python_packages {
            environment.push(("PYTHONUSERBASE", own.into()));
        }
        Ok(Start {
            program,
            arguments,
            environment,
        })
    }

    /// What to add to the project file, if the step failed because it opened one of
    /// the project's files without saying so.
    pub fn advice(&self, printed: &str) -> Option<Advice> {
        let may_read = |path: &Path| {
            self.files
                .trail
                .real
                .iter()
                .any(|real| path.starts_with(real))
        };
        undeclared::advice(&self.project, &self.command, &may_read, printed)
    }
}

pub(crate) struct Start {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(&'static str, OsString)>,
}

fn links(folder: &Path, name: &str) -> Result<Vec<PathBuf>, String> {
    files::links(folder).map_err(|error| format!("could not read `{}`: {error}", visible(name)))
}
