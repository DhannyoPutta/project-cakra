//! Works out what a node's result depends on, so a saved result is reused only
//! while all of it is unchanged.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::alias;
use crate::allow::ALLOW;
use crate::approval::Approved;
use crate::arguments;
use crate::choice::{self, Answer, Said, State, Turn};
use crate::command::{Command, Type};
use crate::files::{self, Belongs, Heed, Look, Tree};
use crate::merge::{self, Merged};
use crate::program;
use crate::progress::{Count, Reading};
use crate::project::{Kind, Node, Project};
use crate::python::{self, Packages};
use crate::run::{Engine, Failure};
use crate::store::Store;

/// Raise this when the same parts start to mean something else, for example
/// when SQL runs with different settings. Every node then runs again.
const VERSION: &str = "2";

/// The DuckDB that makes one table out of the results of `for_each`. A single
/// run has nothing to do with it.
pub(crate) const JOINED_BY: &str = "joined by duckdb";

/// Everything a result depends on, by name. Kept with the result, so two
/// recipes can be compared to say what changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    parts: BTreeMap<String, String>,
    /// The key of the step that made each saved input. It is not part of our own
    /// key: when that step runs again and gives the same, nothing changes here.
    made_by: BTreeMap<String, String>,
    /// The node that each input came from, which can change without a change in
    /// our own key.
    #[serde(default)]
    from: BTreeMap<String, String>,
}

/// The name a result is saved under: a hash of its recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// One that was written down. Nothing if it is no hash, because it becomes the name of a
    /// file.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        blake3::Hash::from_hex(text).ok()?;
        Some(Self(text.to_owned()))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Recipe {
    fn new<const N: usize>(parts: [(&str, String); N]) -> Self {
        let mut recipe = Self {
            parts: BTreeMap::new(),
            made_by: BTreeMap::new(),
            from: BTreeMap::new(),
        };
        recipe.add("recipe", VERSION.to_owned());
        for (name, value) in parts {
            recipe.add(name, value);
        }
        recipe
    }

    fn add(&mut self, name: &str, value: String) {
        self.parts.insert(name.to_owned(), value);
    }

    pub fn parts(&self) -> &BTreeMap<String, String> {
        &self.parts
    }

    /// The key of the step that made one input, if it was saved.
    pub fn input_key(&self, name: &str) -> Option<Key> {
        self.made_by.get(name).cloned().map(Key)
    }

    /// The node that an input came from.
    pub(crate) fn source(&self, input: &str) -> Option<&String> {
        self.from.get(input)
    }

    /// The recipe for one file of the folder `input`, in a step that runs once
    /// for each. The other files do not matter to it.
    pub(crate) fn for_file(&self, input: &str, file: &str, hash: &str) -> Self {
        let mut recipe = self.clone();
        recipe.add(&format!("input {input}"), hash.to_owned());
        recipe.add(&format!("name {input}"), file.to_owned());
        recipe.parts.remove(JOINED_BY);
        recipe
    }

    /// Whether this is a remote file whose changes cannot be seen.
    pub fn is_unversioned(&self) -> bool {
        self.parts.contains_key("unversioned")
    }

    pub fn key(&self) -> Key {
        let mut hasher = blake3::Hasher::new();
        for text in self.parts.iter().flat_map(|(name, value)| [name, value]) {
            // The length keeps "ab" + "c" apart from "a" + "bc".
            hasher.update(&(text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
        }
        Key(hasher.finalize().to_string())
    }
}

/// Why a node has no recipe yet. It has to run, and its result cannot be reused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown {
    /// The node that causes it: this one, or one it depends on.
    pub node: String,
    pub reason: String,
}

/// What the data files contain. Look once at the start of a run and use it for
/// every node, so that all of them agree on which data they are about.
pub struct Data {
    data: BTreeMap<String, Result<Found, String>>,
    /// By the name of the group in `pyproject.toml`.
    packages: BTreeMap<Option<String>, Result<Packages, String>>,
    merged: Merged,
}

/// One data file or folder.
pub(crate) struct Found {
    pub recipe: Recipe,
    /// How it looked just before it was read. Remote files have none.
    pub look: Option<Look>,
    /// The content, if it is a folder.
    pub files: Option<Tree>,
}

impl Data {
    /// Reads every local data file, and asks the servers of remote ones whether
    /// they changed.
    pub fn look(
        project: &Project,
        store: &Store,
        engine: &dyn Engine,
        approved: &Approved,
        stop: &AtomicBool,
    ) -> Self {
        Self::look_and_tell(project, store, engine, approved, stop, &mut |_, _| {})
    }

    /// The same, and says again and again how far it is with a local file or
    /// folder that takes a while. The text is its location.
    pub fn look_and_tell(
        project: &Project,
        store: &Store,
        engine: &dyn Engine,
        approved: &Approved,
        stop: &AtomicBool,
        tell: &mut dyn FnMut(&str, &Count),
    ) -> Self {
        let look = |node: &Node| match &node.kind {
            Kind::Data(location) => {
                let folder = &project.folder;
                let mut tell = |count: &Count| tell(location, count);
                let found = data_file(folder, location, store, engine, stop, &mut tell);
                Some((node.name.clone(), found.map_err(|failure| failure.message)))
            }
            _ => None,
        };
        let mut packages = BTreeMap::new();
        for node in &project.nodes {
            if let Kind::Command(Command {
                python: Some(python),
                ..
            }) = &node.kind
            {
                let group = &python.packages;
                packages.entry(group.clone()).or_insert_with(|| {
                    let (from, home) = (&project.folder, &approved.home);
                    let found = python::packages(project, from, group.as_deref(), home, stop);
                    found.map_err(|failure| failure.message)
                });
            }
        }
        let data: BTreeMap<_, _> = project.nodes.iter().filter_map(look).collect();
        let may_change = |node: &str| {
            let found: Option<&Result<Found, String>> = data.get(node);
            found.is_some_and(|found| {
                let found = found.as_ref();
                found.is_ok_and(|found| found.recipe.is_unversioned())
            })
        };
        Self {
            merged: merge::merged(&project.nodes, &project.code, may_change),
            data,
            packages,
        }
    }

    /// The steps whose query takes this one along. Such a step does not run by
    /// itself and has no saved result. Empty for all others.
    pub fn runs_inside(&self, node: &str) -> &[String] {
        self.merged.get(node).map_or(&[], Vec::as_slice)
    }

    /// The recipe of a data node, or why its data cannot be read.
    pub(crate) fn recipe(&self, node: &str) -> Result<&Recipe, String> {
        Ok(&self.found(node)?.recipe)
    }

    pub(crate) fn found(&self, node: &str) -> Result<&Found, String> {
        match self.data.get(node) {
            Some(found) => found.as_ref().map_err(Clone::clone),
            None => Err(format!("`{node}` was added after the run started")),
        }
    }

    /// The packages of a Python step.
    pub(crate) fn packages(&self, group: &Option<String>) -> Result<&Packages, String> {
        match self.packages.get(group) {
            Some(packages) => packages.as_ref().map_err(Clone::clone),
            None => Err("this step was added after the run started".to_owned()),
        }
    }
}

/// The recipe of each node, or why it has none yet.
pub type Recipes = BTreeMap<String, Result<Recipe, Unknown>>;

/// What each node's result depends on, where that is known. That includes the
/// steps that the saved answers leave out, because an answer can change back.
pub fn recipes(project: &Project, data: &Data, store: &Store) -> io::Result<Recipes> {
    recipes_with(project, data, store, None)
}

/// The same, but if there is a `pick`, every input with several sources comes
/// from the one at this position, whatever the answers are.
pub(crate) fn recipes_with(
    project: &Project,
    data: &Data,
    store: &Store,
    pick: Option<usize>,
) -> io::Result<Recipes> {
    Ok(with_choices(project, data, store, pick)?.0)
}

/// The saved answers, by the name of the choice.
pub(crate) type Answers = BTreeMap<String, Answer>;

/// Also returns those answers, and the steps that they leave out.
pub(crate) fn with_choices(
    project: &Project,
    data: &Data,
    store: &Store,
    pick: Option<usize>,
) -> io::Result<(Recipes, Answers, BTreeMap<String, Said>)> {
    let mut recipes = Recipes::new();
    let mut answers = BTreeMap::new();
    let mut left_out: BTreeMap<String, Said> = BTreeMap::new();
    // Inputs come before the nodes that read them.
    for node in &project.nodes {
        let state = |need: &str| match left_out.get(need) {
            Some(said) => State::LeftOut(said.clone()),
            None => State::There,
        };
        let turn = choice::turn(project, node, state, |choice| answers.get(choice).copied());
        let node = match turn {
            _ if pick.is_some() => Box::new(node.with_sources(pick.unwrap_or_default())),
            Turn::Go(node) => node,
            turn => {
                if let Turn::LeftOut(said) = turn {
                    left_out.insert(node.name.clone(), said);
                }
                if node.has_several_sources() {
                    let unknown = Unknown {
                        node: node.name.clone(),
                        reason: "nobody knows yet which of its sources will run".to_owned(),
                    };
                    recipes.insert(node.name.clone(), Err(unknown));
                    continue;
                }
                Box::new(node.clone())
            }
        };
        let recipe = of_node(project, &node, data, store, &recipes, &|_| false)?;
        if let Ok(recipe) = &recipe
            && let Some(saved) = store.get_as(&recipe.key(), &project.outputs[&node.name])?
            && let Ok(Some(answer)) = choice::answer(&saved)
        {
            answers.insert(node.name.clone(), answer);
        }
        recipes.insert(node.name.clone(), recipe);
    }
    Ok((recipes, answers, left_out))
}

/// The recipe of one node. `known` has those of its inputs. An input for which
/// `is_open` is true has no result yet, and is left out.
pub(crate) fn of_node(
    project: &Project,
    node: &Node,
    data: &Data,
    store: &Store,
    known: &Recipes,
    is_open: &dyn Fn(&str) -> bool,
) -> io::Result<Result<Recipe, Unknown>> {
    let unknown = |reason| Unknown {
        node: node.name.clone(),
        reason,
    };
    match &node.kind {
        Kind::Data(_) => Ok(data.recipe(&node.name).cloned().map_err(unknown)),
        Kind::Sql { choice, .. } => {
            let code = blake3::hash(project.code[&node.name].text.as_bytes());
            let mut recipe = Recipe::new([
                ("kind", "sql".to_owned()),
                ("duckdb", project.duckdb_version.clone()),
                ("code", code.to_string()),
            ]);
            if *choice {
                recipe.add("gives output", Type::Choice.into());
            }
            with_inputs(recipe, project, node, known, store, is_open)
        }
        Kind::Remote(remote) => {
            let login = match project.login(&remote.connection) {
                Ok(login) => login,
                Err(reason) => return Ok(Err(unknown(reason))),
            };
            let code = blake3::hash(project.remote_code[&node.name].text.as_bytes());
            let mut recipe = Recipe::new([
                ("kind", "sql in a database".to_owned()),
                ("database", login.identity()),
                ("code", code.to_string()),
            ]);
            if remote.choice {
                recipe.add("gives output", Type::Choice.into());
            }
            with_inputs(recipe, project, node, known, store, is_open)
        }
        Kind::Command(command) => match self::command(project, command, data) {
            Ok(mut recipe) => {
                let joins = |kind: &Type| *kind == Type::Table;
                if command.for_each.is_some() && command.outputs().values().any(joins) {
                    recipe.add(JOINED_BY, project.duckdb_version.clone());
                }
                with_inputs(recipe, project, node, known, store, is_open)
            }
            Err(reason) => Ok(Err(unknown(reason))),
        },
    }
}

/// The recipe of a step without its data, also if that is not there yet. Only good
/// for `MadeOf`.
pub(crate) fn without_data(
    project: &Project,
    node: &Node,
    data: &Data,
    store: &Store,
) -> io::Result<Result<Recipe, Unknown>> {
    let inputs = node.inputs.iter();
    let known = inputs.map(|input| (input.node.clone(), Ok(Recipe::new([]))));
    of_node(project, node, data, store, &known.collect(), &|_| true)
}

pub fn is_remote(location: &str) -> bool {
    location.contains("://")
}

/// What the file is, from the end of its name, such as `csv`.
pub(crate) fn format_of(location: &str) -> String {
    let path = if is_remote(location) {
        location.split(['?', '#']).next().unwrap_or(location)
    } else {
        location
    };
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    extension.to_lowercase()
}

pub(crate) fn data_file(
    folder: &Path,
    location: &str,
    store: &Store,
    engine: &dyn Engine,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(&Count),
) -> Result<Found, Failure> {
    let path = folder.join(location);
    if !is_remote(location) {
        let format = if path.is_dir() {
            "folder".to_owned()
        } else {
            format_of(location)
        };
        let mut is_stopped = false;
        let mut read = || {
            let look = files::look(&path, Belongs::ToUser)?;
            let mut reading = Reading::new(look.bytes(), tell);
            let mut heed = |bytes| {
                reading.add(bytes);
                is_stopped = stop.load(Ordering::Relaxed);
                match is_stopped {
                    true => Err(io::Error::other("stopped")),
                    false => Ok(()),
                }
            };
            Ok((look, content(&path, store, &mut heed)?))
        };
        let found = read();
        if is_stopped {
            return Err(Failure::stopped());
        }
        let (look, (content, files)) = found.map_err(|error: io::Error| error.to_string())?;
        return Ok(Found {
            recipe: Recipe::new([
                ("kind", "data".to_owned()),
                ("format", format),
                ("content", content),
            ]),
            look: Some(look),
            files,
        });
    }
    let mut recipe = Recipe::new([("kind", "data".to_owned()), ("format", format_of(location))]);
    // Two servers may use the same version tag, so the address matters too.
    recipe.add("address", location.to_owned());
    match engine.remote_version(location, stop) {
        Ok(Some(version)) => recipe.add("version", version),
        // A new value each time, so the file is read again on every run.
        Ok(None) => recipe.add("unversioned", format!("{:?}", SystemTime::now())),
        Err(failure) => return Err(failure),
    }
    Ok(Found {
        recipe,
        look: None,
        files: None,
    })
}

/// How long a file has to be left alone before its times can be trusted. Two
/// changes shortly after each other can get the same time.
const SETTLED: Duration = Duration::from_secs(3);

/// The content of a file or folder of the user. Reading everything takes long
/// for large data, so that only happens after a change.
fn content(path: &Path, store: &Store, heed: Heed<'_>) -> io::Result<(String, Option<Tree>)> {
    // Rust cannot ask Windows when a file really changed, only for the time that
    // every program can set. That is not certain enough to skip reading.
    if cfg!(windows) {
        return files::read_with(path, Belongs::ToUser, heed);
    }
    let start = SystemTime::now();
    let (print, newest) = files::print(path)?;
    if let Some(known) = store.known_content(path, &print) {
        return Ok(known);
    }
    let (content, files) = files::read_with(path, Belongs::ToUser, heed)?;
    if start.duration_since(newest).is_ok_and(|age| age > SETTLED) {
        // Only saves time later, so it does not matter if it cannot be written.
        let _ = store.remember_content(path, print, content.clone(), files.clone());
    }
    Ok((content, files))
}

fn command(project: &Project, command: &Command, data: &Data) -> Result<Recipe, String> {
    let folder = &project.folder;
    let heed = &mut |_| project.scout.go_on();
    let mut recipe = match &command.python {
        None => {
            let program = program::find(folder, &command.run[0])?;
            let program = alias::real_file(&program);
            let (program, _) = files::read_with(&program, Belongs::ToUser, heed)
                .map_err(|error| error.to_string())?;
            Recipe::new([
                ("kind", "command".to_owned()),
                ("program", program),
                ("run", serde_json::json!(command.run).to_string()),
            ])
        }
        Some(step) => {
            let packages = data.packages(&step.packages)?;
            Recipe::new([
                ("kind", "python".to_owned()),
                ("code", step.code.clone()),
                ("packages", packages.hash.clone()),
                ("python", packages.version.clone()),
                (
                    "runner",
                    blake3::hash(python::RUNNER.as_bytes()).to_string(),
                ),
            ])
        }
    };
    for (name, value) in &command.settings {
        let text = match command.python {
            // `80` and `"80"` are different things there.
            Some(_) => format!("{} {}", value.kind, value.text),
            None => value.text.clone(),
        };
        recipe.add(&format!("setting {name}"), text);
    }
    for (name, kind) in &command.gives {
        recipe.add(&format!("gives {name}"), kind.clone().into());
    }
    if let Some(input) = &command.for_each {
        recipe.add("for each", input.clone());
    }
    let unsaved = command.python.as_ref();
    let unsaved = unsaved.and_then(|python| project.unsaved.get_key_value(&python.code));
    let files = match unsaved {
        Some((path, code)) => {
            let hash = blake3::hash(code.text.as_bytes()).to_string();
            BTreeMap::from([(path.clone(), hash)])
        }
        None => command_files(folder, command, heed)?,
    };
    for (path, hash) in files {
        recipe.add(&format!("file {path}"), hash);
    }
    // Many programs do without what they cannot have, for example without the
    // graphics card, and then give something else.
    let allow = command.allow.words();
    if !allow.is_empty() {
        recipe.add(ALLOW, serde_json::json!(allow).to_string());
    }
    Ok(recipe)
}

/// The project files a command reads, and a hash of each: its Python file,
/// everything in `uses`,
/// and every argument that is the path of a file, also after a `=`.
pub(crate) fn command_files(
    folder: &Path,
    command: &Command,
    heed: Heed<'_>,
) -> Result<BTreeMap<String, String>, String> {
    named_files(folder, command)
        .map(|path| {
            let read = files::read_with(&folder.join(&path), Belongs::ToUser, heed);
            let (hash, _) = read.map_err(|error| error.to_string())?;
            Ok((path, hash))
        })
        .collect()
}

/// The same without the hashes. A path can come twice.
pub(crate) fn named_files(folder: &Path, command: &Command) -> impl Iterator<Item = String> {
    let named = words(command);
    let named =
        named.filter(move |path| Path::new(path).is_relative() && folder.join(path).is_file());
    named
        .chain(command.python.iter().map(|python| python.code.clone()))
        .chain(command.uses.iter().cloned())
}

/// Everything in the arguments that can be a path: each of them, and what is after a `=`,
/// but not in an address of the web.
pub(crate) fn words(command: &Command) -> impl Iterator<Item = String> {
    command.with_settings().flat_map(|argument| {
        let at = argument.find('=').map(|at| at + 1);
        let at = at.filter(|at| arguments::can_be_path(&argument, *at));
        let value = at.map(|at| argument[at..].to_owned());
        [Some(argument), value].into_iter().flatten()
    })
}

/// Adds what each input contains.
fn with_inputs(
    mut recipe: Recipe,
    project: &Project,
    node: &Node,
    known: &Recipes,
    store: &Store,
    is_open: &dyn Fn(&str) -> bool,
) -> io::Result<Result<Recipe, Unknown>> {
    for input in &node.inputs {
        let key = match &known[&input.node] {
            Ok(recipe) => recipe.key(),
            Err(unknown) => return Ok(Err(unknown.clone())),
        };
        let (output, kind) = project.source(input);
        recipe.from.insert(input.name.clone(), input.node.clone());
        let mut value = key.to_string();
        if project.data_location(input).is_none() {
            recipe.made_by.insert(input.name.clone(), key.to_string());
        }
        let is_open = is_open(&input.name);
        // A step in a database takes the SQL of its inputs along, not their results.
        let takes_result = !matches!(node.kind, Kind::Remote(_));
        if takes_result && can_differ(project, &input.node) && !is_open {
            // The key does not settle what this input contains, but its result does.
            let saved = store.get(&key)?;
            let Some(result) = saved.as_ref().and_then(|saved| saved.results.get(output)) else {
                return Ok(Err(Unknown {
                    node: input.node.clone(),
                    reason: "it can differ between runs and has no saved result yet".to_owned(),
                }));
            };
            // A value and a `txt` file can hold the same, but reach a program in
            // different ways.
            value = format!("{}: {}", String::from(kind.clone()), result.identity);
        }
        if !is_open {
            recipe.add(&format!("input {}", input.name), value);
        }
        let is_remote = project.data_location(input).is_some_and(is_remote);
        if matches!(&node.kind, Kind::Command(command) if is_remote || command.converts(&input.name, kind))
        {
            recipe.add("duckdb", project.duckdb_version.clone());
        }
        if let (Kind::Command(_), Some(location)) = (&node.kind, project.data_location(input)) {
            // A program sees the name of the file, and may use it.
            let name = location.trim_end_matches('/').rsplit('/').next();
            recipe.add(
                &format!("name {}", input.name),
                name.unwrap_or_default().to_owned(),
            );
        }
    }
    Ok(Ok(recipe))
}

/// Whether running the same step again can give something else. Nobody can tell
/// for a command, and many write the time into their results. The data in a
/// database can change at any time.
pub(crate) fn can_differ(project: &Project, step: &str) -> bool {
    let varies = |code: &crate::project::Code| !code.varies.is_empty();
    project.code.get(step).is_some_and(varies)
        || project.nodes.iter().any(|node| {
            node.name == step && matches!(node.kind, Kind::Command(_) | Kind::Remote(_))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_text_between_parts_changes_the_key() {
        let key = |name: &str, value: &str| Recipe::new([(name, value.to_owned())]).key();
        assert_ne!(key("ab", "c"), key("a", "bc"));
    }
}
