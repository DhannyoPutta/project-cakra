//! Works out what a node's result depends on, so a saved result is reused only
//! while all of it is unchanged.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::project::{Kind, Node, Project};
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
    pub reason: &'static str,
}

/// What each node's result depends on, where that is known.
pub fn recipes(
    project: &Project,
    store: &Store,
) -> io::Result<BTreeMap<String, Result<Recipe, Unknown>>> {
    let mut recipes = BTreeMap::new();
    // Inputs come before the nodes that read them.
    for node in &project.nodes {
        let unknown = |reason| {
            Err(Unknown {
                node: node.name.clone(),
                reason,
            })
        };
        let recipe = match &node.kind {
            Kind::Data(location) if location.contains("://") => {
                unknown("remote files are not checked for changes yet")
            }
            Kind::Data(location) => Ok(local_file(&project.folder.join(location))?),
            Kind::Python(_) => unknown("Python environments are not tracked yet"),
            Kind::Sql(_) => sql(project, node, &recipes, store)?,
        };
        recipes.insert(node.name.clone(), recipe);
    }
    Ok(recipes)
}

fn local_file(path: &Path) -> io::Result<Recipe> {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    Ok(Recipe::new([
        ("kind", "data".to_owned()),
        ("format", extension.to_lowercase()),
        ("content", hash_file(path)?),
    ]))
}

fn sql(
    project: &Project,
    node: &Node,
    known: &BTreeMap<String, Result<Recipe, Unknown>>,
    store: &Store,
) -> io::Result<Result<Recipe, Unknown>> {
    let code = blake3::hash(project.code[&node.name].text.as_bytes());
    let mut recipe = Recipe::new([
        ("kind", "sql".to_owned()),
        ("duckdb", project.duckdb_version.clone()),
        ("code", code.to_string()),
    ]);
    for input in &node.inputs {
        let key = match &known[&input.name] {
            Ok(recipe) => recipe.key(),
            Err(unknown) => return Ok(Err(unknown.clone())),
        };
        let mut value = key.to_string();
        let code = project.code.get(&input.name);
        if code.is_some_and(|code| !code.varies.is_empty()) {
            // The key does not settle what this input contains, so name its result too.
            let Some(saved) = store.get(&key)? else {
                return Ok(Err(Unknown {
                    node: input.name.clone(),
                    reason: "it can differ between runs and has no saved result yet",
                }));
            };
            value = format!("{value} {}", saved.result);
        }
        recipe.add(&format!("input {}", input.name), value);
    }
    Ok(Ok(recipe))
}

/// Reads the file piece by piece, so its size does not matter for memory.
pub(crate) fn hash_file(path: &Path) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    let named =
        |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", path.display()));
    hasher
        .update_reader(File::open(path).map_err(named)?)
        .map_err(named)?;
    Ok(hasher.finalize().to_string())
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
