//! Says what a run would do, and why, without running anything.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::allow::ALLOW;
use crate::approval::visible;
use crate::choice::{self, Answer, Said};
use crate::command::Command;
use crate::ledger::{Ledger, Outcome, Run};
use crate::project::{Input, Kind, Node, Project, Reuse};
use crate::recipe::{self, Data, Recipe, Recipes, Unknown, is_remote};
use crate::store::{Saved, Store};

/// Where a step stands.
#[derive(Debug, Clone)]
pub enum Standing {
    /// It is data.
    Data,
    /// It has no result of its own, because these steps take it along.
    Inside(Vec<String>),
    /// When its result was made, if the ledger knows, and its answer, if it is
    /// a choice.
    UpToDate(Option<Run>, Option<Answer>),
    WouldRun(Why),
    /// The same, but only if these choices give these answers.
    IfSaid(Vec<Said>, Why),
    /// This answer leads to other steps. With the run that gave it.
    LeftOut(Said, Option<Run>),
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
    /// It asks a database, and `reuse` does not say that an old answer will do.
    Asks,
    /// The answer of its database is older than `reuse` allows.
    TooOld(Option<Run>),
    Failed(Run),
    Stopped(Run),
    /// It went over a limit.
    Over(Run),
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
        open_inputs: BTreeSet::new(),
        answers: BTreeMap::new(),
        left_out: BTreeMap::new(),
        conditions: BTreeMap::new(),
        ways: BTreeMap::new(),
    };
    let nodes = project.nodes.iter();
    nodes
        .map(|node| Ok((node.name.clone(), look.at(node)?)))
        .collect()
}

/// Two inputs with two sources each give four ways. More than this only costs
/// time, because all of them say nearly the same.
const MOST_WAYS: usize = 16;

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
    /// The inputs that are not known yet, as the name of the node and its own.
    open_inputs: BTreeSet<(String, String)>,
    /// What the choices said that do not have to run, and in which run.
    answers: BTreeMap<String, (Answer, Option<Run>)>,
    /// Because of which answer.
    left_out: BTreeMap<String, Said>,
    /// The answers that a node still waits for. It runs only if they come.
    conditions: BTreeMap<String, Vec<Said>>,
    /// Each node with the sources that `recipes` is about.
    ways: BTreeMap<String, Node>,
}

/// What the choices mean for a node.
enum Way {
    LeftOut(Said),
    /// It can run in one of these ways, which differ in where an input comes
    /// from.
    Open(Vec<Node>),
    /// Two sources of one input run for certain.
    Twice(String),
}

impl Look<'_> {
    fn at(&mut self, node: &Node) -> io::Result<Standing> {
        let ways = match self.way(node) {
            Way::Open(ways) => ways,
            Way::Twice(reason) => {
                let unknown = Unknown {
                    node: node.name.clone(),
                    reason: reason.clone(),
                };
                self.recipes.insert(node.name.clone(), Err(unknown));
                return Ok(Standing::Cannot(reason));
            }
            Way::LeftOut(said) => {
                let run = self.answers.get(&said.choice);
                let run = run.and_then(|(_, run)| run.clone());
                self.left_out.insert(node.name.clone(), said.clone());
                return Ok(match self.data.runs_inside(&node.name) {
                    [] => Standing::LeftOut(said, run),
                    steps => Standing::Inside(steps.to_vec()),
                });
            }
        };
        // Of several, the one that is most like the last run says what else
        // changed. It cannot run only if no way works.
        let rank = |standing: &Standing| match standing {
            Standing::Cannot(_) => 2,
            Standing::WouldRun(Why::Changed(_)) => 1,
            _ => 0,
        };
        let mut best = 0;
        let mut standing = self.one_way(node, &ways[0])?;
        let mut last = 0;
        while rank(&standing) > 0 && last + 1 < ways.len() {
            last += 1;
            let next = self.one_way(node, &ways[last])?;
            if rank(&next) < rank(&standing) {
                (best, standing) = (last, next);
            }
        }
        if best != last {
            // What was noted about the node has to be about the same way.
            standing = self.one_way(node, &ways[best])?;
        }
        let conditions = self.conditions.get(&node.name).cloned();
        Ok(match (standing, conditions) {
            (Standing::WouldRun(why), Some(said)) => Standing::IfSaid(said, why),
            (standing, _) => standing,
        })
    }

    /// Follows the answers that are known, and notes those that are not.
    fn way(&mut self, node: &Node) -> Way {
        let mut conditions: Vec<Said> = Vec::new();
        let mut add = |more: &[Said]| {
            for said in more {
                if !conditions.contains(said) {
                    conditions.push(said.clone());
                }
            }
        };
        let conditions_of =
            |name: &String| self.conditions.get(name).map_or(&[][..], Vec::as_slice);
        for after in &node.after {
            let Some(wanted) = after.answer else { continue };
            if let Some(said) = self.left_out.get(&after.node) {
                return Way::LeftOut(said.clone());
            }
            let said = |answer| Said {
                choice: after.node.clone(),
                answer,
            };
            add(conditions_of(&after.node));
            match self.answers.get(&after.node) {
                Some((answer, _)) if *answer == wanted => {}
                Some((answer, _)) => return Way::LeftOut(said(*answer)),
                None => add(&[said(wanted)]),
            }
        }

        let mut ways: Vec<Vec<Input>> = vec![Vec::new()];
        for name in node.sources().keys() {
            let sources = node.inputs.iter().filter(|input| input.name == *name);
            let (left_out, ran): (Vec<&Input>, Vec<&Input>) =
                sources.partition(|input| self.left_out.contains_key(&input.node));
            match (&ran[..], &left_out[..]) {
                ([], [first, ..]) => return Way::LeftOut(self.left_out[&first.node].clone()),
                ([only], _) => add(conditions_of(&only.node)),
                (several, _) => {
                    let mut certain = several
                        .iter()
                        .filter(|input| conditions_of(&input.node).is_empty());
                    if let (Some(first), Some(second)) = (certain.next(), certain.next()) {
                        let message = choice::twice(name, &first.node, &second.node);
                        return Way::Twice(message);
                    }
                    // What all of them need, this node needs too.
                    let mut shared = conditions_of(&several[0].node).to_vec();
                    shared.retain(|said| {
                        let mut all = several.iter();
                        all.all(|input| conditions_of(&input.node).contains(said))
                    });
                    add(&shared);
                    self.open_inputs
                        .insert((node.name.clone(), (*name).to_owned()));
                }
            }
            ways = ways
                .into_iter()
                .flat_map(|way| {
                    ran.iter().map(move |input| {
                        let mut way = way.clone();
                        way.push((*input).clone());
                        way
                    })
                })
                .take(MOST_WAYS)
                .collect();
        }
        if !conditions.is_empty() {
            self.conditions.insert(node.name.clone(), conditions);
        }
        let ways = ways.into_iter().map(|inputs| Node {
            inputs,
            ..node.clone()
        });
        Way::Open(ways.collect())
    }

    /// The same for one way in which the node can run. `all` has every source.
    fn one_way(&mut self, all: &Node, node: &Node) -> io::Result<Standing> {
        let mut causes = BTreeSet::new();
        for input in &node.inputs {
            let own = (node.name.clone(), input.name.clone());
            if self.open_inputs.contains(&own) {
                let sources = all.inputs.iter().filter(|other| other.name == input.name);
                let sources = sources.map(|input| input.node.clone());
                causes.extend(sources.filter(|source| !self.left_out.contains_key(source)));
            } else if let Some(own_causes) = self.open.get(&input.node)
                // It takes the SQL along and not the result.
                && !matches!(node.kind, Kind::Remote(_))
            {
                causes.extend(own_causes.iter().cloned());
                self.open_inputs.insert(own);
            }
        }
        let open: Vec<&String> = self
            .open_inputs
            .iter()
            .filter(|(owner, _)| *owner == node.name)
            .map(|(_, input)| input)
            .collect();
        let is_open = |name: &str| open.iter().any(|open| *open == name);
        let (project, data, store) = (self.project, self.data, self.store);
        let recipe = recipe::of_node(project, node, data, store, &self.recipes, &is_open)?;
        self.recipes.insert(node.name.clone(), recipe.clone());
        self.ways.insert(node.name.clone(), node.clone());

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
        let settled = matches!(standing, Standing::UpToDate(..));
        if let Standing::UpToDate(run, Some(answer)) = &standing {
            let answer = (*answer, run.clone());
            self.answers.insert(node.name.clone(), answer);
        }
        // The key of plain SQL says what comes out, even before it runs.
        if !settled && (recipe::can_differ(project, &node.name) || !causes.is_empty()) {
            let own = BTreeSet::from([node.name.clone()]);
            self.open.insert(node.name.clone(), own);
        } else {
            self.open.remove(&node.name);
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
        let mut too_old = None;
        if let Kind::Remote(remote) = &node.kind {
            if remote.reuse == Reuse::Never {
                return Ok(Standing::WouldRun(Why::Asks));
            }
            let saved = self
                .store
                .get_as(&recipe.key(), &self.project.outputs[name]);
            let is_old = |saved: &Saved| !remote.reuse.allows(saved.made);
            if saved.is_ok_and(|saved| saved.as_ref().is_some_and(is_old)) {
                too_old = Some(self.ledger.made(name, &key)?);
            }
        }
        if let Some(made) = too_old {
            return Ok(Standing::WouldRun(Why::TooOld(made)));
        }
        if causes.is_empty() {
            if let Ok(Some(saved)) = self
                .store
                .get_as(&recipe.key(), &self.project.outputs[name])
                && let Ok(answer) = choice::answer(&saved)
            {
                let made = self.ledger.made(name, &key)?;
                return Ok(Standing::UpToDate(made, answer));
            }
            if let Some(last) = self.ledger.last_run(name)?.filter(|last| last.key == key) {
                match last.outcome {
                    Outcome::Failed => return Ok(Standing::WouldRun(Why::Failed(last))),
                    Outcome::Stopped => return Ok(Standing::WouldRun(Why::Stopped(last))),
                    Outcome::Over(_) => return Ok(Standing::WouldRun(Why::Over(last))),
                    Outcome::Done => {}
                }
            }
        }
        let Some(before) = self.ledger.last_recipe(name)? else {
            return Ok(Standing::WouldRun(Why::NeverFinished));
        };
        let mut comparison = self.compare(node, &before, recipe, &mut BTreeSet::new())?;
        comparison.last_run = self.ledger.made(name, &before.key().to_string())?;
        Ok(if !comparison.changed.is_empty() {
            Standing::WouldRun(Why::Changed(comparison))
        } else if causes.is_empty() {
            Standing::WouldRun(Why::ResultGone)
        } else {
            Standing::MayRun(causes.iter().cloned().collect(), comparison)
        })
    }

    /// `told` are the inputs that were explained already, each with its key from before.
    fn compare(
        &self,
        node: &Node,
        before: &Recipe,
        now: &Recipe,
        told: &mut BTreeSet<(String, String)>,
    ) -> rusqlite::Result<Comparison> {
        let is_python = matches!(&node.kind, Kind::Command(command) if command.python.is_some());
        let mut comparison = Comparison::default();
        let mut same = Vec::new();
        let (old, new) = (before.parts(), now.parts());
        let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        for part in names {
            if let Some(input) = part.strip_prefix("input ")
                && self
                    .open_inputs
                    .contains(&(node.name.clone(), input.to_owned()))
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
                match (before.source(input), now.source(input)) {
                    (Some(old), Some(new)) if old != new => {
                        change.how = format!("comes from {} now", visible(new));
                    }
                    _ => self.explain(node, input, old, &mut change, told)?,
                }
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
    /// something before it. Many ways can lead to the same one, so it is explained only once.
    fn explain(
        &self,
        node: &Node,
        input: &str,
        old: &str,
        change: &mut Change,
        told: &mut BTreeSet<(String, String)>,
    ) -> rusqlite::Result<()> {
        let Some(input) = node.inputs.iter().find(|found| found.name == input) else {
            return Ok(());
        };
        let Some(source) = self.ways.get(&input.node) else {
            return Ok(());
        };
        let Some(Ok(now)) = self.recipes.get(&source.name) else {
            return Ok(());
        };
        match &source.kind {
            Kind::Data(location) if is_remote(location) && now.is_unversioned() => {
                "may have changed, its server does not say".clone_into(&mut change.how);
            }
            Kind::Remote(_) if !matches!(node.kind, Kind::Remote(_)) => {}
            Kind::Sql { .. } if recipe::can_differ(self.project, &source.name) => {}
            Kind::Sql { .. } | Kind::Remote(_) => {
                let is_new = told.insert((source.name.clone(), old.to_owned()));
                if is_new && let Some(before) = self.ledger.recipe(old)? {
                    change.because = self.compare(source, &before, now, told)?.changed;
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
        Kind::Remote(remote) => (None, &remote.path[..]),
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
        (_, ALLOW) => quiet(format!("`{ALLOW}`"), false),
        (_, "for each") => quiet("`for_each`".to_owned(), true),
        (_, "program") => {
            let program = command.map_or("", |command| command.name());
            named(format!("the program `{}`", visible(program)), 5, false)
        }
        (_, "database") => named("the server, database and user".to_owned(), 5, false),
        (_, "packages") => named("the packages".to_owned(), 4, false),
        (_, "python") => versioned("Python", 5),
        (_, "duckdb" | recipe::JOINED_BY) => versioned("DuckDB", 6),
        (_, "kind") => quiet("what kind of step it is".to_owned(), true),
        _ => None,
    }
}
