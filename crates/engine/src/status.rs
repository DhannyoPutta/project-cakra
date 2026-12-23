//! Says what a run would do, and why, without running anything.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::approval::visible;
use crate::command::Command;
use crate::ledger::{Ledger, Outcome, Run};
use crate::project::{Kind, Node, Project};
use crate::recipe::{self, Data, Recipe, Recipes, is_remote};
use crate::store::Store;

/// Where a step stands.
#[derive(Debug, Clone)]
pub enum Standing {
    /// It is data.
    Data,
    /// It has no result of its own, because these steps take it along.
    Inside(Vec<String>),
    /// When its result was made, if the ledger knows.
    UpToDate(Option<Run>),
    WouldRun(Why),
    /// Only if the result of one of these steps changes.
    MayRun(Vec<String>, Comparison),
    /// Something it needs cannot be read.
    Cannot(String),
}

#[derive(Debug, Clone)]
pub enum Why {
    NeverFinished,
    /// It has `reuse = false`.
    EveryTime,
    Failed(Run),
    Stopped(Run),
    Changed(Comparison),
    ResultGone,
}

/// What a step works with now, next to what it worked with the last time.
#[derive(Debug, Clone, Default)]
pub struct Comparison {
    pub changed: Vec<Change>,
    /// The names of what stayed the same.
    pub same: Vec<String>,
    pub last_run: Option<Run>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub what: String,
    /// Such as "was 7, is now 14".
    pub how: String,
    /// Where it comes from, if that is another step.
    pub because: Vec<Change>,
}

/// Looks at every node, in run order.
pub fn all(
    project: &Project,
    data: &Data,
    store: &Store,
    ledger: &Ledger,
) -> io::Result<Vec<(String, Standing)>> {
    let mut look = Look {
        project,
        data,
        store,
        ledger,
        recipes: Recipes::new(),
        open: BTreeMap::new(),
    };
    let nodes = project.nodes.iter();
    nodes
        .map(|node| Ok((node.name.clone(), look.at(node)?)))
        .collect()
}

struct Look<'a> {
    project: &'a Project,
    data: &'a Data,
    store: &'a Store,
    ledger: &'a Ledger,
    /// As far as they are known without running.
    recipes: Recipes,
    /// The nodes whose results are not known yet, and the steps that have to
    /// run to know them.
    open: BTreeMap<String, BTreeSet<String>>,
}

impl Look<'_> {
    fn at(&mut self, node: &Node) -> io::Result<Standing> {
        // The inputs that are not known yet.
        let mut open = BTreeMap::new();
        for input in &node.inputs {
            if let Some(causes) = self.open.get(&input.node) {
                open.insert(&input.name[..], causes.clone());
            }
        }
        let causes: BTreeSet<String> = open.values().flatten().cloned().collect();
        let is_open = |name: &str| open.contains_key(name);
        let (project, data, store) = (self.project, self.data, self.store);
        let recipe = recipe::of_node(project, node, data, store, &self.recipes, &is_open)?;
        self.recipes.insert(node.name.clone(), recipe.clone());

        let inside = data.runs_inside(&node.name);
        if matches!(node.kind, Kind::Data(_)) || !inside.is_empty() {
            if !causes.is_empty() {
                self.open.insert(node.name.clone(), causes);
            }
            return Ok(match inside {
                [] => Standing::Data,
                steps => Standing::Inside(steps.to_vec()),
            });
        }
        let recipe = match recipe {
            Ok(recipe) => recipe,
            Err(unknown) => {
                let message = format!("`{}`: {}", unknown.node, unknown.reason);
                return Ok(Standing::Cannot(message));
            }
        };
        let standing = self
            .standing(node, &recipe, &causes)
            .map_err(io::Error::other)?;
        let settled = matches!(standing, Standing::UpToDate(_));
        // The key of plain SQL says what comes out, even before it runs.
        if !settled && (recipe::can_differ(project, &node.name) || !causes.is_empty()) {
            let own = BTreeSet::from([node.name.clone()]);
            self.open.insert(node.name.clone(), own);
        }
        Ok(standing)
    }

    fn standing(
        &self,
        node: &Node,
        recipe: &Recipe,
        causes: &BTreeSet<String>,
    ) -> rusqlite::Result<Standing> {
        let name = &node.name;
        let key = recipe.key().to_string();
        if matches!(node.kind, Kind::Command(Command { reuse: false, .. })) {
            return Ok(Standing::WouldRun(Why::EveryTime));
        }
        if causes.is_empty() {
            let saved = self.store.get(&recipe.key());
            if saved.is_ok_and(|saved| saved.is_some()) {
                return Ok(Standing::UpToDate(self.ledger.made(name, &key)?));
            }
            if let Some(last) = self.ledger.last_run(name)?.filter(|last| last.key == key) {
                match last.outcome {
                    Outcome::Failed => return Ok(Standing::WouldRun(Why::Failed(last))),
                    Outcome::Stopped => return Ok(Standing::WouldRun(Why::Stopped(last))),
                    Outcome::Done => {}
                }
            }
        }
        let Some(before) = self.ledger.last_recipe(name)? else {
            return Ok(Standing::WouldRun(Why::NeverFinished));
        };
        let mut comparison = self.compare(node, &before, recipe)?;
        comparison.last_run = self.ledger.made(name, &before.key().to_string())?;
        Ok(if !comparison.changed.is_empty() {
            Standing::WouldRun(Why::Changed(comparison))
        } else if causes.is_empty() {
            Standing::WouldRun(Why::ResultGone)
        } else {
            Standing::MayRun(causes.iter().cloned().collect(), comparison)
        })
    }

    fn compare(&self, node: &Node, before: &Recipe, now: &Recipe) -> rusqlite::Result<Comparison> {
        let is_python = matches!(&node.kind, Kind::Command(command) if command.python.is_some());
        let mut comparison = Comparison::default();
        let mut same = Vec::new();
        let (old, new) = (before.parts(), now.parts());
        let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        for part in names {
            if let Some(input) = part.strip_prefix("input ")
                && let Some(input) = node.inputs.iter().find(|found| found.name == input)
                && self.open.contains_key(&input.node)
            {
                continue;
            }
            let (old, new) = (old.get(part), new.get(part));
            let Some(named) = name_of(node, part, new.or(old)) else {
                // Not something that a user could have changed.
                if old != new {
                    push(
                        &mut comparison.changed,
                        change("Cakrawala itself", "is a newer version"),
                    );
                }
                continue;
            };
            if old == new {
                if !same.contains(&(named.rank, named.same.clone())) {
                    same.push((named.rank, named.same));
                }
                continue;
            }
            let mut change = Change {
                how: how(
                    old,
                    new,
                    named.is_shown,
                    is_python && part.starts_with("setting "),
                ),
                what: named.what,
                because: Vec::new(),
            };
            if let (Some(input), Some(old), Some(_)) = (part.strip_prefix("input "), old, new) {
                self.explain(node, input, old, &mut change)?;
            }
            push(&mut comparison.changed, change);
        }
        same.sort();
        comparison.same = same
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| !name.is_empty())
            .collect();
        Ok(comparison)
    }

    /// Looks further back, if the input is SQL. Its code can have changed, or
    /// something before it.
    fn explain(
        &self,
        node: &Node,
        input: &str,
        old: &str,
        change: &mut Change,
    ) -> rusqlite::Result<()> {
        let Some(input) = node.inputs.iter().find(|found| found.name == input) else {
            return Ok(());
        };
        let Some(source) = self.project.nodes.iter().find(|n| n.name == input.node) else {
            return Ok(());
        };
        let Some(Ok(now)) = self.recipes.get(&source.name) else {
            return Ok(());
        };
        match &source.kind {
            Kind::Data(location) if is_remote(location) && now.is_unversioned() => {
                "may have changed, its server does not say".clone_into(&mut change.how);
            }
            Kind::Sql { .. } if !recipe::can_differ(self.project, &source.name) => {
                if let Some(before) = self.ledger.recipe(old)? {
                    change.because = self.compare(source, &before, now)?.changed;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn change(what: &str, how: &str) -> Change {
    Change {
        what: what.to_owned(),
        how: how.to_owned(),
        because: Vec::new(),
    }
}

/// Several parts of a recipe can mean the same to the user.
fn push(changes: &mut Vec<Change>, change: Change) {
    if !changes.contains(&change) {
        changes.push(change);
    }
}

fn how<'a>(
    old: Option<&'a String>,
    new: Option<&'a String>,
    is_shown: bool,
    is_python: bool,
) -> String {
    match (old, new) {
        (None, _) => "is new".to_owned(),
        (_, None) => "is gone".to_owned(),
        (Some(old), Some(new)) if is_shown => {
            // Only settings of Python steps say what kind of value they are.
            let without_kind = |text: &'a String| match text.split_once(' ') {
                Some((kind, value)) if is_python && KINDS.contains(&kind) => value,
                _ => text,
            };
            let (old_value, new_value) = (without_kind(old), without_kind(new));
            match old_value == new_value {
                // Such as `80` and `"80"` in Python.
                true => format!("was {}, is now {}", visible(old), visible(new)),
                false => format!("was {}, is now {}", visible(old_value), visible(new_value)),
            }
        }
        _ => "changed".to_owned(),
    }
}

/// See `Setting::kind`.
const KINDS: &[&str] = &["text", "integer", "float", "boolean"];

/// What the user calls a part of a recipe.
struct Named {
    what: String,
    /// The name in the list of what stayed the same. Empty to leave it out.
    same: String,
    /// The order in that list.
    rank: u8,
    /// Whether its value means something to the user.
    is_shown: bool,
}

fn name_of(node: &Node, part: &str, value: Option<&String>) -> Option<Named> {
    let value = value.map(|value| visible(value)).unwrap_or_default();
    // DuckDB calls itself `v2.0.1`.
    let value = value.trim_start_matches('v');
    let named = |what: String, rank, is_shown| {
        Some(Named {
            same: what.clone(),
            what,
            rank,
            is_shown,
        })
    };
    let versioned = |what: &str, rank| {
        Some(Named {
            what: what.to_owned(),
            same: format!("{what} {value}"),
            rank,
            is_shown: true,
        })
    };
    // Boring as long as it stays the same.
    let quiet = |what: String, is_shown| {
        Some(Named {
            what,
            same: String::new(),
            rank: 0,
            is_shown,
        })
    };
    let (command, path) = match &node.kind {
        Kind::Command(command) => (Some(command), ""),
        Kind::Sql { path, .. } => (None, &path[..]),
        Kind::Data(_) => (None, ""),
    };
    match (part.split_once(' '), part) {
        (Some(("input", name)), _) => named(format!("input `{}`", visible(name)), 1, false),
        (Some(("setting", name)), _) => named(format!("setting `{}`", visible(name)), 2, true),
        (Some(("file", path)), _) => named(visible(path), 3, false),
        (Some(("gives", name)), _) => quiet(format!("result `{}`", visible(name)), true),
        (Some(("name", name)), _) => quiet(format!("the file name of `{}`", visible(name)), true),
        (_, "code") if path.is_empty() => quiet("the Python file".to_owned(), true),
        (_, "code") => named(visible(path), 3, false),
        (_, "run") => quiet("`run`".to_owned(), false),
        (_, "for each") => quiet("`for_each`".to_owned(), true),
        (_, "program") => {
            let program = command.map_or("", |command| command.name());
            named(format!("the program `{}`", visible(program)), 5, false)
        }
        (_, "packages") => named("the packages".to_owned(), 4, false),
        (_, "python") => versioned("Python", 5),
        (_, "duckdb" | recipe::JOINED_BY) => versioned("DuckDB", 6),
        (_, "kind") => quiet("what kind of step it is".to_owned(), true),
        _ => None,
    }
}
