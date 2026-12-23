//! Works out what a node's result depends on, so a saved result is reused only
//! while all of it is unchanged.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::command::{Command, OUTPUT};
use crate::files::{self, Belongs};
use crate::program;
use crate::project::{Input, Kind, Node, Project};
use crate::run::Engine;
use crate::store::Store;

/// Raise this when the same parts start to mean something else, for example
/// when SQL runs with different settings. Every node then runs again.
const VERSION: &str = "1";

/// Everything a result depends on, by name. Kept with the result, so two
/// recipes can be compared to say what changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe(BTreeMap<String, String>);

/// The name a result is saved under: a hash of its recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key(String);

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Recipe {
    fn new<const N: usize>(parts: [(&str, String); N]) -> Self {
        let mut recipe = Self(BTreeMap::new());
        recipe.add("recipe", VERSION.to_owned());
        for (name, value) in parts {
            recipe.add(name, value);
        }
        recipe
    }

    fn add(&mut self, name: &str, value: String) {
        self.0.insert(name.to_owned(), value);
    }

    pub fn parts(&self) -> &BTreeMap<String, String> {
        &self.0
    }

    /// The key of the step that made one input, if this recipe has it.
    pub fn input_key(&self, name: &str) -> Option<Key> {
        let value = self.0.get(&format!("input {name}"))?;
        let key = value
            .split_once(['.', ' '])
            .map_or(&value[..], |(key, _)| key);
        Some(Key(key.to_owned()))
    }

    /// Whether this is a remote file whose changes cannot be seen.
    pub fn is_unversioned(&self) -> bool {
        self.0.contains_key("unversioned")
    }

    pub fn key(&self) -> Key {
        let mut hasher = blake3::Hasher::new();
        for text in self.0.iter().flat_map(|(name, value)| [name, value]) {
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
pub struct Data(BTreeMap<String, Result<Recipe, String>>);

impl Data {
    /// Reads every local data file, and asks the servers of remote ones whether
    /// they changed.
    pub fn look(project: &Project, engine: &dyn Engine, stop: &AtomicBool) -> Self {
        let look = |node: &Node| match &node.kind {
            Kind::Data(location) => Some((
                node.name.clone(),
                data_file(&project.folder, location, engine, stop),
            )),
            _ => None,
        };
        Self(project.nodes.iter().filter_map(look).collect())
    }

    /// The recipe of a data node, or why its data cannot be read.
    pub(crate) fn recipe(&self, node: &str) -> Result<&Recipe, String> {
        match self.0.get(node) {
            Some(recipe) => recipe.as_ref().map_err(Clone::clone),
            None => Err(format!("`{node}` was added after the run started")),
        }
    }
}

/// What each node's result depends on, where that is known.
pub fn recipes(
    project: &Project,
    data: &Data,
    store: &Store,
) -> io::Result<BTreeMap<String, Result<Recipe, Unknown>>> {
    let mut recipes = BTreeMap::new();
    // Inputs come before the nodes that read them.
    for node in &project.nodes {
        let unknown = |reason| Unknown {
            node: node.name.clone(),
            reason,
        };
        let recipe = match &node.kind {
            Kind::Data(_) => data.recipe(&node.name).cloned().map_err(unknown),
            Kind::Python(_) => Err(unknown(
                "Python environments are not tracked yet".to_owned(),
            )),
            Kind::Sql(_) => {
                let code = blake3::hash(project.code[&node.name].text.as_bytes());
                let recipe = Recipe::new([
                    ("kind", "sql".to_owned()),
                    ("duckdb", project.duckdb_version.clone()),
                    ("code", code.to_string()),
                ]);
                with_inputs(recipe, project, node, &recipes, store)?
            }
            Kind::Command(command) => match self::command(&project.folder, command) {
                Ok(recipe) => with_inputs(recipe, project, node, &recipes, store)?,
                Err(reason) => Err(unknown(reason)),
            },
        };
        recipes.insert(node.name.clone(), recipe);
    }
    Ok(recipes)
}

pub(crate) fn is_remote(location: &str) -> bool {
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
    engine: &dyn Engine,
    stop: &AtomicBool,
) -> Result<Recipe, String> {
    let path = folder.join(location);
    if !is_remote(location) {
        let format = if path.is_dir() {
            "folder".to_owned()
        } else {
            format_of(location)
        };
        let content = files::hash(&path, Belongs::ToUser).map_err(|error| error.to_string())?;
        return Ok(Recipe::new([
            ("kind", "data".to_owned()),
            ("format", format),
            ("content", content),
        ]));
    }
    let mut recipe = Recipe::new([("kind", "data".to_owned()), ("format", format_of(location))]);
    // Two servers may use the same version tag, so the address matters too.
    recipe.add("address", location.to_owned());
    match engine.remote_version(location, stop) {
        Ok(Some(version)) => recipe.add("version", version),
        // A new value each time, so the file is read again on every run.
        Ok(None) => recipe.add("unversioned", format!("{:?}", SystemTime::now())),
        Err(failure) => return Err(failure.message),
    }
    Ok(recipe)
}

fn command(folder: &Path, command: &Command) -> Result<Recipe, String> {
    let program = program::find(folder, &command.run[0])?;
    let program = files::hash(&program, Belongs::ToUser).map_err(|error| error.to_string())?;
    let mut recipe = Recipe::new([
        ("kind", "command".to_owned()),
        ("program", program),
        ("run", serde_json::json!(command.run).to_string()),
    ]);
    for (name, value) in &command.settings {
        recipe.add(&format!("setting {name}"), value.clone());
    }
    for (name, kind) in &command.gives {
        recipe.add(&format!("gives {name}"), kind.clone().into());
    }
    for (path, hash) in command_files(folder, command)? {
        recipe.add(&format!("file {path}"), hash);
    }
    Ok(recipe)
}

/// The project files a command reads, and a hash of each: everything in `uses`,
/// and every argument that is the path of a file, also after a `=`.
pub(crate) fn command_files(
    folder: &Path,
    command: &Command,
) -> Result<BTreeMap<String, String>, String> {
    let named = command.with_settings().flat_map(|argument| {
        let value = argument.split_once('=').map(|(_, value)| value.to_owned());
        [Some(argument), value].into_iter().flatten()
    });
    let named = named.filter(|path| Path::new(path).is_relative() && folder.join(path).is_file());
    named
        .chain(command.uses.iter().cloned())
        .map(|path| {
            let hash = files::hash(&folder.join(&path), Belongs::ToUser);
            Ok((path, hash.map_err(|error| error.to_string())?))
        })
        .collect()
}

/// Adds what each input contains.
fn with_inputs(
    mut recipe: Recipe,
    project: &Project,
    node: &Node,
    known: &BTreeMap<String, Result<Recipe, Unknown>>,
    store: &Store,
) -> io::Result<Result<Recipe, Unknown>> {
    for input in &node.inputs {
        let key = match &known[&input.node] {
            Ok(recipe) => recipe.key(),
            Err(unknown) => return Ok(Err(unknown.clone())),
        };
        let mut value = key.to_string();
        let (output, kind) = project.source(input);
        if output != OUTPUT {
            value = format!("{value}.{output}");
        }
        if can_differ(project, input) {
            // The key does not settle what this input contains, so name its result too.
            let saved = store.get(&key)?;
            let Some(result) = saved.as_ref().and_then(|saved| saved.results.get(output)) else {
                return Ok(Err(Unknown {
                    node: input.node.clone(),
                    reason: "it can differ between runs and has no saved result yet".to_owned(),
                }));
            };
            value = format!("{value} {}", result.hash);
        }
        recipe.add(&format!("input {}", input.name), value);
        if matches!(&node.kind, Kind::Command(command) if command.converts(&input.name, kind)) {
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
/// for a command, and many write the time into their results.
fn can_differ(project: &Project, input: &Input) -> bool {
    let varies = |code: &crate::project::Code| !code.varies.is_empty();
    project.code.get(&input.node).is_some_and(varies)
        || project
            .nodes
            .iter()
            .any(|node| node.name == input.node && matches!(node.kind, Kind::Command(_)))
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
