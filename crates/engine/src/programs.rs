//! In a branch, a yes of the user covers one version of a program, and not whatever it
//! becomes later. Here is which programs need one, the question about them, where the
//! yes is kept, and the proof that a run needs. In the project itself, D10 holds.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use crate::approval::visible;
use crate::binding;
use crate::budget::Budget;
use crate::changes::{Change as Edit, changes};
use crate::command::Command;
use crate::feeds::{self, Steps};
use crate::guard::Guard;
use crate::permission::{Asked, Permission, permissions};
use crate::project::{self, Kind, Node, Project};
use crate::recipe::{Data, Recipes};
use crate::run::Failure;
use crate::store::{Draft, if_exists};
use crate::version::{self, Version};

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
    /// The same as `allow`, and the hidden files that it reads.
    pub asks: Vec<Permission>,
    /// Every file that it names.
    pub files: Vec<Shown>,
    /// Whether the project has the very same program, so that only the data it gets, what
    /// it gives or what it waits for is different.
    pub only_data: bool,
    /// What it gets, if it has anything in `allow` or there is no sandbox. That counts for
    /// the yes too, because such a program can take it out of the project.
    pub inputs: Vec<Wire>,
    /// The input that is a folder, if it runs once for each visible file in there.
    /// Otherwise it gets the whole folder. This and what it gives count in the same way.
    pub for_each: Option<String>,
    pub is_other_for_each: bool,
    /// The name and type of each result.
    pub gives: Vec<(String, String)>,
    pub is_other_gives: bool,
    /// What it waits for, and what it does not wait for any more. That counts in the same
    /// way, because it can stop the program before anything gets out.
    pub after: Vec<Wait>,
    /// What about the program itself is not as in the project. Everything if that has none.
    pub changes: Vec<Edit>,
    /// The nodes that decide what it gets or whether it runs, and that are not as in the
    /// project.
    pub feeds: Vec<Feed>,
}

/// An input of such a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wire {
    pub name: String,
    /// The node it comes from, as `node` or `node.result`.
    pub from: String,
    /// Whether the step in the project does not have this one.
    pub is_other: bool,
}

/// Something that such a program waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    /// As `node`, or `node.yes` if it needs that answer.
    pub on: String,
    /// Nothing if the step in the project waits for it too.
    pub change: Option<Change>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    /// Only the step in the project waits for it.
    Removed,
}

/// A node somewhere before such a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feed {
    pub node: String,
    pub difference: Difference,
    /// What about it is different.
    pub changes: Vec<Edit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difference {
    /// The project has no node with this name.
    New,
    /// Its code, its location or what it is connected to.
    Changed,
    /// The project has the same one, but there it does not decide this, or only whether the
    /// step runs and not what it gets.
    NotBefore,
}

/// A project or branch whose programs may run. A run takes nothing else, so nobody can
/// forget to look. It can be used like the project itself.
#[derive(Debug)]
pub struct Checked<'a> {
    project: &'a Project,
    /// What each program of a branch has to be. Nothing for the project itself.
    held: Option<BTreeMap<&'a str, Held>>,
}

/// What a program was when it was checked.
#[derive(Debug, Default)]
struct Held {
    /// Or why nobody can tell. Then only this one does not start, because a yes is about
    /// none that is like that.
    version: Option<Result<Version, String>>,
    /// Whether nobody was asked about it, because there is a sandbox.
    needs_sandbox: bool,
    /// The programs before it that the yes is about too.
    before: Vec<String>,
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

    /// The version that a step has to be. Nothing for the project itself.
    pub(crate) fn version(&self, step: &str) -> Result<Option<&Version>, String> {
        let version = self.held(step)?.and_then(|held| held.version.as_ref());
        version
            .map(Result::as_ref)
            .transpose()
            .map_err(Clone::clone)
    }

    /// Whether nobody was asked about a step, because there is a sandbox.
    pub(crate) fn needs_sandbox(&self, step: &str) -> Result<bool, String> {
        Ok(self.held(step)?.is_some_and(|held| held.needs_sandbox))
    }

    /// Whether the programs before a step were what the yes for it is about. Each of
    /// them starts from a checked copy, but one that is up to date did not start: its
    /// result can come from another version of its files. The recipe says what this run
    /// took. SQL and the locations of data are in the project, which nothing changes
    /// while this exists.
    pub(crate) fn got_what_was_checked(
        &self,
        step: &str,
        recipes: &Recipes,
        data: &Data,
    ) -> Result<(), String> {
        let before = self.held(step)?.map(|held| &held.before[..]);
        for name in before.unwrap_or_default() {
            // One that an answer left out gave nothing.
            if !recipes.contains_key(name) {
                continue;
            }
            if self.not_in_the_recipe(name, recipes, data)?.is_some() {
                return Err(format!(
                    "`{name}`, which decides what this program gets, changed after it was checked, so this was not started; start the run again"
                ));
            }
        }
        Ok(())
    }

    /// Whether a step is saved under what it really is. Its recipe was made at another
    /// moment than its copy, and its files can have been something else then.
    pub(crate) fn is_as_in_the_recipe(
        &self,
        step: &str,
        recipes: &Recipes,
        data: &Data,
    ) -> Result<(), String> {
        if self.held.is_none() {
            return Ok(());
        }
        match self.not_in_the_recipe(step, recipes, data)? {
            None => Ok(()),
            Some(name) => Err(changed(name)),
        }
    }

    /// The first file of a program that its recipe has in another version, or the program
    /// itself if there is nothing to compare.
    fn not_in_the_recipe<'b>(
        &'b self,
        name: &'b str,
        recipes: &'b Recipes,
        data: &'b Data,
    ) -> Result<Option<&'b str>, String> {
        let node = feeds::find(self.project, name);
        let python = node.and_then(|node| match &node.kind {
            Kind::Command(command) => command.python.as_ref(),
            _ => None,
        });
        let packages = python.map(|python| data.packages(&python.packages));
        let packages = packages.transpose()?.map(|packages| &packages.files);
        let recipe = recipes.get(name).and_then(|recipe| recipe.as_ref().ok());
        Ok(match self.version(name)?.zip(recipe) {
            Some((version, recipe)) => version.first_other(recipe, packages),
            None => Some(name),
        })
    }

    /// The folder in which a step starts. In a branch, that is a checked copy of its files,
    /// so it does not matter what happens to the others afterwards. That includes programs
    /// that nobody is asked about: what they give is saved, and a step with `allow` can get
    /// it later. The copy has nothing that the recipe does not count.
    /// Copying can take long, so whatever ends the step ends that too.
    pub(crate) fn folder(
        &self,
        step: &str,
        draft: &Draft,
        budget: &Budget<'_>,
    ) -> Result<PathBuf, Failure> {
        let from = &self.project.folder;
        let Some(version) = self.version(step)? else {
            return Ok(from.clone());
        };
        let node = feeds::find(self.project, step);
        let Some(Kind::Command(command)) = node.map(|node| &node.kind) else {
            return Err(Failure::new("it is not a program"));
        };
        let to = draft.for_program();
        let to = to.ok_or_else(|| Failure::new("a branch needs its own store"))?;
        let heed = &mut |_| budget.check().map_err(|why| io::Error::other(why.message));
        let copied = version.copy(from, &to, heed);
        let copied = copied
            .map_err(|error| format!("could not copy its files, so it was not started: {error}"));
        let now =
            copied.and_then(|()| version::read(&to, &self.project.data_folder, command, heed));
        // Otherwise that would look like a mistake in a file.
        budget.check()?;
        let now = now?.version;
        match now.id == version.id {
            true => Ok(to),
            false => Err(changed(version.first_change(&now).unwrap_or(step)).into()),
        }
    }
}

fn changed(name: &str) -> String {
    format!(
        "`{}` changed after this program was checked, so it was not started; start the run again",
        visible(name)
    )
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
        self.check_for(project, guard, &[])
    }

    /// The same for a run of `targets` and what they need. Every other program of the
    /// project counts as one that nobody checked, so it cannot start.
    pub fn check_for<'a>(
        &self,
        project: &'a Project,
        guard: &Guard,
        targets: &[String],
    ) -> io::Result<Result<Checked<'a>, Question>> {
        if let Ok(checked) = Checked::of_project(project) {
            return Ok(Ok(checked));
        }
        // What such a file has could be in a result or in a log, where an agent sees it.
        let mut asks: BTreeMap<String, Vec<Permission>> = BTreeMap::new();
        for Asked { step, permission } in permissions(project)? {
            asks.entry(step).or_default().push(permission);
        }
        let reads_hidden = |step: &str| {
            let mut asks = asks.get(step).into_iter().flatten();
            asks.any(|permission| matches!(permission, Permission::Hidden { .. }))
        };
        // Has everything before a target too, so whatever feeds a program is in there.
        let needed = project.needed(targets);
        let nodes = || {
            let nodes = project.nodes.iter();
            nodes.filter(|node| needed.contains(&node.name[..]))
        };
        let known = self.known(&project.data_folder)?;
        let is_program = |name: &&str| {
            let node = feeds::find(project, name);
            node.is_some_and(|node| matches!(node.kind, Kind::Command(_)))
        };
        // Nobody has to find out for a branch without programs.
        let has_sandbox =
            !needed.iter().any(is_program) || guard.sandbox().map_err(io::Error::other)?.is_some();
        let mut held: BTreeMap<&str, Held> = BTreeMap::new();
        let mut needs_yes = BTreeSet::new();
        let mut in_sandbox = BTreeSet::new();
        // Those that a yes is about. Without their version, there is no question.
        let mut counts = BTreeSet::new();
        for node in nodes() {
            let Kind::Command(command) = &node.kind else {
                continue;
            };
            let name = &node.name[..];
            let is_held = !command.allow.everything && has_sandbox;
            let mut new = Held::default();
            if is_held {
                in_sandbox.insert(name);
            }
            if feeds::may_do_more(node, has_sandbox) {
                let before = feeds::before(project, node);
                let before: Vec<&str> = before.into_iter().filter(is_program).collect();
                new.before = before.iter().map(|name| (*name).to_owned()).collect();
                counts.extend(before);
            } else {
                new.needs_sandbox = is_held && !reads_hidden(name);
            }
            if !new.needs_sandbox {
                needs_yes.insert(name);
                counts.insert(name);
            }
            held.insert(name, new);
        }

        let mut here = Steps {
            project,
            versions: BTreeMap::new(),
            seen: BTreeMap::new(),
            has_sandbox,
        };
        for node in nodes() {
            let name = &node.name[..];
            let Kind::Command(command) = &node.kind else {
                continue;
            };
            match version::read(&project.folder, &project.data_folder, command, &mut |_| {
                project.scout.go_on()
            }) {
                Ok(found) => {
                    here.versions.insert(name, found.version);
                    here.seen.insert(name, (found.files, found.packages));
                }
                Err(reason) if counts.contains(name) => {
                    return Err(io::Error::other(format!("node `{name}`: {reason}")));
                }
                Err(reason) => held.entry(name).or_default().version = Some(Err(reason)),
            }
        }
        project.scout.go_on()?;
        let mut asked = Vec::new();
        for name in needs_yes {
            let node = feeds::find(project, name);
            let id = node.and_then(|node| Some((node, here.id(node)?)));
            let (node, id) = id.ok_or_else(|| {
                io::Error::other(format!("node `{name}`: could not tell what it is made of"))
            })?;
            if !known.contains(&id) {
                asked.push((node, id));
            }
        }
        if !asked.is_empty() {
            let own = load_own(project)?;
            let own = own_steps(&own, has_sandbox);
            project.scout.go_on()?;
            let ids: BTreeSet<String> = own.ids().collect();
            asked.retain(|(_, id)| !ids.contains(id));
            let programs = asked.iter().filter_map(|(node, _)| {
                let Kind::Command(command) = &node.kind else {
                    return None;
                };
                let (files, packages) = here.seen.get(&node.name[..])?.clone();
                let mut program = Program::new(node, command, files, packages);
                program.in_sandbox = in_sandbox.contains(&node.name[..]);
                program.asks = asks.remove(&node.name).unwrap_or_default();
                program.compare(node, command, &here, &own);
                Some(program)
            });
            let programs: Vec<Program> = programs.collect();
            if !programs.is_empty() {
                return Ok(Err(Question {
                    programs,
                    project: project.data_folder.clone(),
                    versions: asked.into_iter().map(|(_, id)| id).collect(),
                }));
            }
        }
        for (name, version) in here.versions {
            held.entry(name).or_default().version = Some(Ok(version));
        }
        let held = Some(held);
        Ok(Ok(Checked { project, held }))
    }

    /// Remembers that the user said yes to all of this. Only for a command that the
    /// user typed and answered, and never for anything that runs a branch. After that,
    /// `check` again: a program can have changed while the user was reading.
    pub fn allow(&self, question: &Question) -> io::Result<()> {
        let place = self.place(&question.project)?;
        fs::create_dir_all(place.parent().unwrap_or(&self.home))?;
        // Otherwise one of two answers at the same moment would write over the other.
        // Held until the end.
        let alone = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(place.with_extension("lock"))?;
        alone.lock()?;
        let code = binding::settle(&self.home, &question.project)?;
        let mut versions = self.known(&question.project)?;
        versions.extend(question.versions.iter().cloned());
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

impl Program {
    fn new(node: &Node, command: &Command, files: Vec<Shown>, packages: Vec<String>) -> Self {
        let python = command.python.as_ref();
        let run = python.map_or(&command.run[..], |python| {
            std::slice::from_ref(&python.code)
        });
        let settings = command.settings.iter();
        let gives = command.gives.iter();
        Self {
            step: node.name.clone(),
            is_new: true,
            arguments: run.iter().map(|text| visible(text)).collect(),
            settings: settings
                .map(|(name, value)| (name.clone(), visible(&value.text)))
                .collect(),
            is_python: python.is_some(),
            in_sandbox: false,
            asks: Vec::new(),
            packages,
            allow: command.allow.words().into_iter().map(visible).collect(),
            files,
            only_data: false,
            inputs: Vec::new(),
            for_each: command.for_each.clone(),
            is_other_for_each: false,
            gives: gives
                .map(|(name, kind)| (name.clone(), kind.clone().into()))
                .collect(),
            is_other_gives: false,
            after: Vec::new(),
            changes: Vec::new(),
            feeds: Vec::new(),
        }
    }

    /// Says what is not as in the project.
    fn compare(&mut self, node: &Node, command: &Command, here: &Steps<'_>, own: &Steps<'_>) {
        let own_node = feeds::find(own.project, &node.name);
        self.is_new = own_node.is_none();
        let id = |steps: &Steps<'_>| {
            let version = steps.versions.get(&node.name[..]);
            version.map(|version| version.id.clone())
        };
        self.only_data = id(own).is_some() && id(here) == id(own);
        self.changes = changes(here, own, &node.name);
        if !feeds::may_do_more(node, here.has_sandbox) {
            return;
        }
        let own_command = own_node.and_then(|node| match &node.kind {
            Kind::Command(command) => Some(command),
            _ => None,
        });
        self.is_other_for_each = own_command.is_none_or(|own| own.for_each != command.for_each);
        self.is_other_gives = own_command.is_none_or(|own| own.gives != command.gives);
        let own_wires = own_node.map(feeds::wires).unwrap_or_default();
        let wires = feeds::wires(node).into_iter();
        self.inputs = wires
            .map(|wire| Wire {
                is_other: !own_wires.contains(&wire),
                name: wire.0.to_owned(),
                from: wire.1,
            })
            .collect();
        let own_waits = own_node.map(feeds::waits).unwrap_or_default();
        let waits = feeds::waits(node);
        self.after = waits
            .union(&own_waits)
            .map(|on| Wait {
                on: on.clone(),
                change: match (waits.contains(on), own_waits.contains(on)) {
                    (true, true) => None,
                    (true, false) => Some(Change::Added),
                    (false, _) => Some(Change::Removed),
                },
            })
            .collect();
        let before = feeds::before(here.project, node);
        let gives = feeds::data_before(here.project, node);
        let own_before = own_node.map(|node| {
            let project = own.project;
            (
                feeds::before(project, node),
                feeds::data_before(project, node),
            )
        });
        for name in &before {
            let is_there = feeds::find(own.project, name).is_some();
            let is_same = here.describe(name) == own.describe(name);
            // One that only stops it in the project may not give it data here.
            let is_before = |(all, data): &(BTreeSet<&str>, BTreeSet<&str>)| {
                all.contains(name) && (data.contains(name) || !gives.contains(name))
            };
            let difference = match (is_there, is_same) {
                (false, _) => Difference::New,
                (true, false) => Difference::Changed,
                (true, true) if own_before.as_ref().is_none_or(is_before) => continue,
                (true, true) => Difference::NotBefore,
            };
            self.feeds.push(Feed {
                node: (*name).to_owned(),
                difference,
                changes: changes(here, own, name),
            });
        }
    }
}

fn load_own(branch: &Project) -> io::Result<Project> {
    project::load_for(&branch.data_folder, branch.scout.clone()).map_err(|problems| {
        let first = problems.first().map(ToString::to_string);
        let first = first.unwrap_or_default();
        io::Error::other(format!(
            "the project has a mistake, so nobody can tell what is new in the branch: {first}"
        ))
    })
}

fn own_steps(project: &Project, has_sandbox: bool) -> Steps<'_> {
    let folder = &project.folder;
    let mut steps = Steps {
        project,
        versions: BTreeMap::new(),
        seen: BTreeMap::new(),
        has_sandbox,
    };
    for node in &project.nodes {
        let Kind::Command(command) = &node.kind else {
            continue;
        };
        // A step that a branch could not have is none of the same.
        if let Ok(found) = version::read(folder, folder, command, &mut |_| project.scout.go_on()) {
            steps.versions.insert(&node.name, found.version);
            steps.seen.insert(&node.name, (found.files, found.packages));
        }
    }
    steps
}
