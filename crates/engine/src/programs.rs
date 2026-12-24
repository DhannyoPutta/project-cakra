//! In a branch, a yes of the user covers one version of a program, and not whatever it
//! becomes later. Here is which programs need one, the question about them, where the
//! yes is kept, and the proof that a run needs. In the project itself, D10 holds.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use crate::approval::visible;
use crate::binding;
use crate::guard::Guard;
use crate::project::{self, Kind, Project};
use crate::store::{Draft, if_exists};
use crate::version::{self, Found, Version};

pub use crate::version::{Shown, Text};

/// The programs that the user said yes to, one version at a time. It is kept outside
/// the projects, next to the approvals.
pub struct Programs {
    home: PathBuf,
}

/// The programs that need a yes before anything in the branch can run.
#[derive(Debug)]
pub struct Question {
    pub programs: Vec<Program>,
    project: PathBuf,
    versions: BTreeSet<String>,
}

/// One of them. Every text is as in `approval::visible`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub step: String,
    /// Whether the project has no step with this name. Otherwise it is changed.
    pub is_new: bool,
    /// The program and its arguments, or only the file of a Python step.
    pub arguments: Vec<String>,
    pub settings: Vec<(String, String)>,
    pub is_python: bool,
    /// Otherwise it can do everything the user can.
    pub in_sandbox: bool,
    /// Everything in the lock file, also what other steps get.
    pub packages: Vec<String>,
    pub allow: Vec<String>,
    /// Every file that it names.
    pub files: Vec<Shown>,
}

/// A project or branch whose programs may run. A run takes nothing else, so nobody can
/// forget to look. It can be used like the project itself.
#[derive(Debug)]
pub struct Checked<'a> {
    project: &'a Project,
    /// What each program of a branch has to be. Nothing for the project itself.
    held: Option<BTreeMap<&'a str, Held>>,
}

/// What keeps a program from doing something that nobody agreed to.
#[derive(Debug)]
enum Held {
    BySandbox,
    /// It is still this one.
    ByVersion(Version),
}

impl<'a> Checked<'a> {
    /// For a project that is no branch. One yes covers all of its programs (D10).
    pub fn of_project(project: &'a Project) -> Result<Self, String> {
        match project.is_branch() {
            true => Err("the programs of a branch need a check first".to_owned()),
            false => Ok(Self {
                project,
                held: None,
            }),
        }
    }

    fn held(&self, step: &str) -> Result<Option<&Held>, String> {
        let Some(held) = &self.held else {
            return Ok(None);
        };
        let held = held.get(step);
        held.map(Some)
            .ok_or_else(|| "nobody checked this program, so it was not started".to_owned())
    }

    /// The version that a step has to be, if one was checked.
    pub(crate) fn version(&self, step: &str) -> Result<Option<&Version>, String> {
        Ok(match self.held(step)? {
            Some(Held::ByVersion(version)) => Some(version),
            _ => None,
        })
    }

    /// Whether nobody was asked about a step, because there is a sandbox.
    pub(crate) fn needs_sandbox(&self, step: &str) -> Result<bool, String> {
        Ok(matches!(self.held(step)?, Some(Held::BySandbox)))
    }

    /// The folder in which a step starts. A program that has to be a certain version
    /// gets a copy of its files, which is checked. So it does not matter what happens
    /// to the others afterwards.
    pub(crate) fn folder(&self, step: &str, draft: &Draft) -> Result<PathBuf, String> {
        let from = &self.project.folder;
        let Some(version) = self.version(step)? else {
            return Ok(from.clone());
        };
        let node = self.project.nodes.iter().find(|node| node.name == step);
        let Some(Kind::Command(command)) = node.map(|node| &node.kind) else {
            return Err("it is not a program".to_owned());
        };
        let to = draft.for_program().ok_or("a branch needs its own store")?;
        let copied = version.copy(from, &to);
        copied
            .map_err(|error| format!("could not copy its files, so it was not started: {error}"))?;
        let now = version::read(&to, &self.project.data_folder, command)?.version;
        match now.id == version.id {
            true => Ok(to),
            false => Err(format!(
                "`{}` changed after this program was checked, so it was not started; start the run again",
                visible(version.first_change(&now).unwrap_or(step))
            )),
        }
    }
}

impl Deref for Checked<'_> {
    type Target = Project;

    fn deref(&self) -> &Project {
        self.project
    }
}

impl Programs {
    /// `home` is the folder of the user where the approvals are too.
    pub fn new(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
        }
    }

    /// Whether the programs of a branch may run, or else the question about all that
    /// need a yes. The other questions of a project are not in there: `Approvals` has
    /// those, and they hold for a branch too.
    pub fn check<'a>(
        &self,
        project: &'a Project,
        guard: &Guard,
    ) -> io::Result<Result<Checked<'a>, Question>> {
        if let Ok(checked) = Checked::of_project(project) {
            return Ok(Ok(checked));
        }
        let known = self.known(&project.data_folder)?;
        let mut held = BTreeMap::new();
        let mut asked = Vec::new();
        for node in &project.nodes {
            let Kind::Command(command) = &node.kind else {
                continue;
            };
            let in_sandbox =
                !command.allow.everything && guard.sandbox().map_err(io::Error::other)?.is_some();
            if in_sandbox && command.allow.words().is_empty() {
                held.insert(&node.name[..], Held::BySandbox);
                continue;
            }
            let found = version::read(&project.folder, &project.data_folder, command);
            let Found {
                version,
                files,
                packages,
            } = found
                .map_err(|reason| io::Error::other(format!("node `{}`: {reason}", node.name)))?;
            if !known.contains(&version.id) {
                let settings = command.settings.iter();
                let python = command.python.as_ref();
                let run = python.map_or(&command.run[..], |python| {
                    std::slice::from_ref(&python.code)
                });
                let program = Program {
                    step: node.name.clone(),
                    is_new: true,
                    arguments: run.iter().map(|text| visible(text)).collect(),
                    settings: settings
                        .map(|(name, value)| (name.clone(), visible(&value.text)))
                        .collect(),
                    is_python: python.is_some(),
                    in_sandbox,
                    packages,
                    allow: command.allow.words().into_iter().map(visible).collect(),
                    files,
                };
                asked.push((program, version.id.clone()));
            }
            held.insert(&node.name, Held::ByVersion(version));
        }
        if !asked.is_empty() {
            let own = own_programs(&project.data_folder)?;
            asked.retain(|(_, version)| !own.versions.contains(version));
            for (program, _) in &mut asked {
                program.is_new = !own.steps.contains(&program.step);
            }
        }
        if asked.is_empty() {
            let held = Some(held);
            return Ok(Ok(Checked { project, held }));
        }
        let (programs, versions) = asked.into_iter().unzip();
        Ok(Err(Question {
            programs,
            project: project.data_folder.clone(),
            versions,
        }))
    }

    /// Remembers that the user said yes to all of this. Only for a command that the
    /// user typed and answered, and never for anything that runs a branch. After that,
    /// `check` again: a program can have changed while the user was reading.
    pub fn allow(&self, question: &Question) -> io::Result<()> {
        let code = binding::settle(&self.home, &question.project)?;
        let mut versions = self.known(&question.project)?;
        versions.extend(question.versions.iter().cloned());
        let place = self.place(&question.project)?;
        fs::create_dir_all(place.parent().unwrap_or(&self.home))?;
        let lines: Vec<String> = [code].into_iter().chain(versions).collect();
        fs::write(place, lines.join("\n"))
    }

    /// The versions with a yes. Nothing if they are about another project that was in
    /// this place before.
    fn known(&self, project_folder: &Path) -> io::Result<BTreeSet<String>> {
        let code = binding::code(project_folder)?;
        let text = self.read(project_folder)?.unwrap_or_default();
        let mut lines = text.lines();
        let is_same = code.is_some_and(|code| lines.next() == Some(&code));
        Ok(match is_same {
            true => lines.map(str::to_owned).collect(),
            false => BTreeSet::new(),
        })
    }

    /// The code of the project that they are about.
    pub(crate) fn code(&self, project_folder: &Path) -> io::Result<Option<String>> {
        let text = self.read(project_folder)?;
        Ok(text.and_then(|text| text.lines().next().map(str::to_owned)))
    }

    fn read(&self, project_folder: &Path) -> io::Result<Option<String>> {
        if_exists(fs::read_to_string(self.place(project_folder)?))
    }

    /// The code of the project is in the first line, and a version in each other one.
    fn place(&self, project_folder: &Path) -> io::Result<PathBuf> {
        let name = binding::place(project_folder)?;
        Ok(self.home.join("programs").join(name))
    }
}

/// What the project itself has.
struct Own {
    steps: BTreeSet<String>,
    versions: BTreeSet<String>,
}

fn own_programs(folder: &Path) -> io::Result<Own> {
    let project = project::load(folder).map_err(|problems| {
        let first = problems.first().map(ToString::to_string);
        let first = first.unwrap_or_default();
        io::Error::other(format!(
            "the project has a mistake, so nobody can tell which programs are new in the branch: {first}"
        ))
    })?;
    let mut own = Own {
        steps: BTreeSet::new(),
        versions: BTreeSet::new(),
    };
    for node in &project.nodes {
        own.steps.insert(node.name.clone());
        if let Kind::Command(command) = &node.kind
            // A step that a branch could not have is none of the same.
            && let Ok(found) = version::read(folder, folder, command)
        {
            own.versions.insert(found.version.id);
        }
    }
    Ok(own)
}
