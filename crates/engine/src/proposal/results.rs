//! Which results of a proposal are compared with those of the project, and what came out.
//!
//! Only the results at the end are, because the user wants those: the end of the project,
//! and of the branch. An agent could otherwise hide one by reading it in a new step. The
//! steps before them are listed if they give something else, with the columns that came and
//! went.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::compare::{Compared, Comparing, short};
use super::side::Side;
use crate::approval::visible;
use crate::choice::Said;
use crate::database::query;
use crate::feeds;
use crate::project::{Kind, Node, Project, Reuse};
use crate::recipe::{Answers, Recipes};
use crate::run::{Failure, Why};
use crate::store::{Saved, Store};
use crate::together;

/// The columns of a table with their types.
pub(crate) type Columns = Vec<(String, String)>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Results {
    /// The steps at the end that this can change.
    pub ends: Vec<End>,
    /// The other steps that have other columns.
    pub columns: Vec<OtherColumns>,
    /// The other steps of both that can give something else. Nobody compared them.
    pub between: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct End {
    pub step: String,
    /// Which result, if the step gives several.
    pub output: Option<String>,
    pub found: Result<Compared, NotCompared>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherColumns {
    pub step: String,
    /// Ready to be shown.
    pub gone: Vec<String>,
    pub new: Vec<String>,
}

/// Why two results were not compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotCompared {
    /// Only the branch has this step.
    New,
    /// The same, and it did not run as it is now, so nobody knows whether it works.
    NewAndNotRun,
    /// The same, and this answer leaves it out.
    NewAndSkipped(Said),
    /// Only the project has it.
    Gone,
    /// It is a data file in the branch, and those are not compared.
    Data,
    /// The project has no result that fits its files now.
    NoResult,
    /// The step did not run in the branch.
    NotRun,
    /// This step before it gives something else in every run.
    Varies(String),
    /// The user changed this step after the branch began, and the branch does not have
    /// that.
    YouChanged(String),
    Failed(String),
    /// Another answer leads to it now, if that is why.
    RunsNow(Option<Said>),
    /// This answer no longer leads to it.
    SkippedNow(Said),
    /// It is skipped in both.
    Skipped(Said),
}

/// A project or a branch with what is known about its results.
pub(crate) struct Known<'a> {
    pub project: &'a Project,
    pub store: &'a Store,
    pub recipes: &'a Recipes,
    /// What the choices said, and the steps that they leave out.
    pub answers: &'a Answers,
    pub left_out: &'a BTreeMap<String, Said>,
    pub side: &'a Side,
    /// By the name of the step.
    pub columns: BTreeMap<String, Columns>,
}

impl Results {
    /// Without what only comes from steps that are not `open` any more. `own` and `there`
    /// are the project as it is now and the branch.
    pub(super) fn of_open(&self, own: &Project, there: &Project, open: &[String]) -> Self {
        let is_open = |step: &String| {
            [own, there].into_iter().any(|project| {
                let node = feeds::find(project, step);
                let before = node.map(|node| feeds::before(project, node));
                before.is_some_and(|before| open.iter().any(|open| before.contains(&open[..])))
            }) || open.contains(step)
        };
        let mut results = self.clone();
        results.ends.retain(|end| is_open(&end.step));
        results.columns.retain(|other| is_open(&other.step));
        results.between.retain(is_open);
        results
    }
}

impl Known<'_> {
    fn key(&self, step: &str) -> Option<String> {
        let recipe = self.recipes.get(step)?.as_ref().ok()?;
        Some(recipe.key().to_string())
    }

    /// Whether no other step takes the result of this one.
    fn ends_with(&self, step: &str) -> bool {
        let inputs = self.project.nodes.iter().flat_map(|node| &node.inputs);
        !inputs.into_iter().any(|input| input.node == step)
    }

    /// What it gave as it is now, if it ran.
    fn saved(&self, step: &str) -> Result<Option<Saved>, Failure> {
        let Some(Ok(recipe)) = self.recipes.get(step) else {
            return Ok(None);
        };
        let gives = &self.project.outputs[step];
        let saved = self.store.get_as(&recipe.key(), gives);
        saved.map_err(|error| Failure::new(format!("could not use the saved results: {error}")))
    }

    fn steps(&self) -> impl Iterator<Item = &Node> {
        self.project.nodes.iter().filter(is_step)
    }
}

fn is_step(node: &&Node) -> bool {
    !matches!(node.kind, Kind::Data(_))
}

/// Compares what is there. Nothing runs for it.
pub(crate) fn find(
    own: &Known<'_>,
    there: &Known<'_>,
    base: &Side,
    comparing: &Comparing<'_>,
) -> Result<Results, Failure> {
    let mut results = Results::default();
    // Those to compare, and before which of the `ends` they come.
    let mut open = Vec::new();
    for node in there.steps() {
        let step = &node.name;
        let before = feeds::find(own.project, step).filter(is_step);
        let is_end = there.ends_with(step) || before.is_some() && own.ends_with(step);
        match before {
            None if is_end => results.ends.push(without(step, new(there, step)?)),
            Some(before)
                if can_differ(own, there, node, before)
                    || is_end && turns(own, there, step).is_some() =>
            {
                match is_end {
                    true => open.push((results.ends.len(), [before, node])),
                    false => {
                        results.between.push(step.clone());
                        results.columns.extend(columns(own, there, step));
                    }
                }
            }
            _ => {}
        }
    }
    for node in own.steps() {
        let step = &node.name;
        let why = match feeds::find(there.project, step) {
            None => NotCompared::Gone,
            Some(node) if !is_step(&node) => NotCompared::Data,
            Some(_) => continue,
        };
        let is_data = why == NotCompared::Data;
        if own.ends_with(step) || is_data && there.ends_with(step) {
            results.ends.push(without(step, why));
        } else if is_data {
            results.between.push(step.clone());
        }
    }
    let threads = together::threads().min(open.len());
    let found = together::map(&open, threads, |(_, nodes)| {
        end(own, there, base, *nodes, comparing, threads)
    });
    // From the back, so that the places before it stay right.
    for ((place, _), found) in open.iter().zip(found).rev() {
        results.ends.splice(place..place, found?);
    }
    Ok(results)
}

fn without(step: &str, why: NotCompared) -> End {
    End {
        step: step.to_owned(),
        output: None,
        found: Err(why),
    }
}

/// What to say about a step that only the branch has.
fn new(there: &Known<'_>, step: &str) -> Result<NotCompared, Failure> {
    if let Some(said) = there.left_out.get(step) {
        return Ok(NotCompared::NewAndSkipped(said.clone()));
    }
    Ok(match there.saved(step)? {
        Some(_) => NotCompared::New,
        None => NotCompared::NewAndNotRun,
    })
}

/// This step and all that something of it comes from, in both.
fn both<'a>(
    own: &'a Known<'_>,
    there: &'a Known<'_>,
    now: &'a Node,
    before: &'a Node,
) -> BTreeSet<&'a str> {
    let mut steps = feeds::before(there.project, now);
    steps.extend(feeds::before(own.project, before));
    steps.insert(&now.name);
    steps
}

fn can_differ(own: &Known<'_>, there: &Known<'_>, now: &Node, before: &Node) -> bool {
    let changed = there.side.changed(own.side);
    let mut steps = both(own, there, now, before).into_iter();
    // The key of a step whose inputs did not run yet is not known.
    let keys = (own.key(&now.name), there.key(&now.name));
    steps.any(|step| changed.contains(step)) && (keys.0.is_none() || keys.0 != keys.1)
}

/// Whether a choice skips this step in one of them and not in the other.
fn turns(own: &Known<'_>, there: &Known<'_>, step: &str) -> Option<NotCompared> {
    match (own.left_out.get(step), there.left_out.get(step)) {
        (Some(before), None) => {
            // It can also be that it no longer waits for this choice.
            let answer = there.answers.get(&before.choice);
            let other = answer.filter(|answer| **answer != before.answer);
            Some(NotCompared::RunsNow(other.map(|answer| Said {
                choice: before.choice.clone(),
                answer: *answer,
            })))
        }
        (None, Some(now)) => Some(NotCompared::SkippedNow(now.clone())),
        _ => None,
    }
}

fn end(
    own: &Known<'_>,
    there: &Known<'_>,
    base: &Side,
    [before, node]: [&Node; 2],
    comparing: &Comparing<'_>,
    sharing: usize,
) -> Result<Vec<End>, Failure> {
    let step = &node.name;
    let one = |found| Ok(vec![without(step, found)]);
    let steps = both(own, there, node, before);
    let by_user = own.side.changed(base);
    let by_agent = own.side.changed(there.side);
    let mine = steps
        .iter()
        .find(|step| by_user.contains(**step) && by_agent.contains(**step));
    if let Some(mine) = mine {
        return one(NotCompared::YouChanged((*mine).to_owned()));
    }
    let varies = steps.iter().find(|step| {
        let differs = own.key(step) != there.key(step);
        differs && (varies(own.project, step) || varies(there.project, step))
    });
    if let Some(varies) = varies {
        return one(NotCompared::Varies((*varies).to_owned()));
    }
    if let Some(turns) = turns(own, there, step) {
        return one(turns);
    }
    if let Some(said) = there.left_out.get(step) {
        return one(NotCompared::Skipped(said.clone()));
    }

    let Some(before) = own.saved(step)? else {
        return one(NotCompared::NoResult);
    };
    let Some(now) = there.saved(step)? else {
        return one(NotCompared::NotRun);
    };
    let has_order = has_order(own.project, step) || has_order(there.project, step);
    let is_one = now.results.len() == 1 && before.results.len() == 1;
    let outputs: BTreeSet<&String> = now.results.keys().chain(before.results.keys()).collect();
    let mut ends = Vec::new();
    for output in outputs {
        let found = match (before.results.get(output), now.results.get(output)) {
            (None, _) => Err(NotCompared::New),
            (_, None) => Err(NotCompared::Gone),
            (Some(before), Some(now)) => match comparing.compare(before, now, has_order, sharing) {
                Ok(found) => Ok(found),
                Err(failure) if failure.why == Why::Stopped => return Err(failure),
                Err(failure) => Err(NotCompared::Failed(visible(&failure.message))),
            },
        };
        ends.push(End {
            step: step.clone(),
            output: (!is_one).then(|| output.clone()),
            found,
        });
    }
    Ok(ends)
}

/// Whether the project says that a step gives something else each time, or its SQL does.
fn varies(project: &Project, step: &str) -> bool {
    let by_code = |code: &crate::project::Code| !code.varies.is_empty();
    let Some(node) = feeds::find(project, step) else {
        return false;
    };
    match &node.kind {
        Kind::Command(command) => !command.reuse,
        Kind::Remote(remote) => remote.reuse == Reuse::Never,
        Kind::Sql { .. } => project.code.get(step).is_some_and(by_code),
        Kind::Data(_) => false,
    }
}

/// Whether the order of the rows counts for a step: it asks for one, or gets it from a step
/// before it. Of a program nobody knows that.
pub(crate) fn has_order(project: &Project, step: &str) -> bool {
    let mut open = vec![step];
    let mut seen = BTreeSet::new();
    while let Some(step) = open.pop() {
        // There can be many ways to the same one.
        let Some(node) = feeds::find(project, step).filter(|_| seen.insert(step)) else {
            continue;
        };
        let has_order = match &node.kind {
            Kind::Sql { .. } => project.code.get(step).is_some_and(|code| {
                let inputs = node.inputs.iter();
                let inputs = inputs.filter(|input| code.passes_order.contains(&input.name));
                open.extend(inputs.map(|input| &input.node[..]));
                code.has_order
            }),
            Kind::Remote(_) => query::has_order(project, node),
            Kind::Command(_) => true,
            Kind::Data(_) => false,
        };
        if has_order {
            return true;
        }
    }
    false
}

fn columns(own: &Known<'_>, there: &Known<'_>, step: &str) -> Option<OtherColumns> {
    let (before, now) = (own.columns.get(step)?, there.columns.get(step)?);
    let only_in = |one: &Columns, other: &Columns| {
        let names = one.iter().map(|(name, _)| name);
        let names = names.filter(|name| other.iter().all(|(known, _)| known != *name));
        names.map(|name| short(name)).collect::<Vec<_>>()
    };
    let (gone, new) = (only_in(before, now), only_in(now, before));
    let step = step.to_owned();
    (!gone.is_empty() || !new.is_empty()).then_some(OtherColumns { step, gone, new })
}
