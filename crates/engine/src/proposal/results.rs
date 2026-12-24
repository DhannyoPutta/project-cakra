//! Which results of a proposal are compared with those of the project, and what came out.
//!
//! Only the results at the end of the project are, because the user wants those. For the
//! steps before them, it says which columns came and went.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::compare::{Compared, Comparing};
use super::side::Side;
use crate::approval::visible;
use crate::feeds;
use crate::project::{Kind, Node, Project, Reuse};
use crate::recipe::Recipes;
use crate::run::{Failure, Why};
use crate::store::Store;

/// The columns of a table with their types.
pub(crate) type Columns = Vec<(String, String)>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Results {
    /// The steps at the end that this can change.
    pub ends: Vec<End>,
    /// The other steps that give other columns.
    pub columns: Vec<OtherColumns>,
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
    /// As in `approval::visible`.
    pub gone: Vec<String>,
    pub new: Vec<String>,
}

/// Why two results were not compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotCompared {
    /// Only the branch has this step.
    New,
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
}

/// A project or a branch with what is known about its results.
pub(crate) struct Known<'a> {
    pub project: &'a Project,
    pub store: &'a Store,
    pub recipes: &'a Recipes,
    pub side: &'a Side,
    /// By the name of the step.
    pub columns: BTreeMap<String, Columns>,
}

impl Known<'_> {
    fn key(&self, step: &str) -> Option<String> {
        let recipe = self.recipes.get(step)?.as_ref().ok()?;
        Some(recipe.key().to_string())
    }
}

/// Compares what is there. Nothing runs for it.
pub(crate) fn find(
    own: &Known<'_>,
    there: &Known<'_>,
    base: &Side,
    comparing: &Comparing<'_>,
) -> Result<Results, Failure> {
    let mut results = Results::default();
    let changed = there.side.changed(base);
    let nodes = there.project.nodes.iter();
    for node in nodes.filter(|node| !matches!(node.kind, Kind::Data(_))) {
        if is_end(there.project, &node.name) {
            results.ends.extend(end(own, there, base, node, comparing)?);
        } else if changed.contains(&node.name) {
            results.columns.extend(columns(own, there, &node.name));
        }
    }
    Ok(results)
}

/// Whether no other step takes its result.
fn is_end(project: &Project, step: &str) -> bool {
    let inputs = project.nodes.iter().flat_map(|node| &node.inputs);
    !inputs.into_iter().any(|input| input.node == step)
}

fn end(
    own: &Known<'_>,
    there: &Known<'_>,
    base: &Side,
    node: &Node,
    comparing: &Comparing<'_>,
) -> Result<Vec<End>, Failure> {
    let step = &node.name;
    let one = |found| {
        Ok(vec![End {
            step: step.clone(),
            output: None,
            found: Err(found),
        }])
    };
    let Some(before) = feeds::find(own.project, step) else {
        return one(NotCompared::New);
    };
    let keys = (own.key(step), there.key(step));
    if keys.0.is_some() && keys.0 == keys.1 {
        // Nothing before it changed either.
        return Ok(Vec::new());
    }
    let mut steps: BTreeSet<&str> = feeds::before(there.project, node);
    steps.extend(feeds::before(own.project, before));
    steps.insert(step);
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

    let saved = |known: &Known<'_>| {
        let Some(Ok(recipe)) = known.recipes.get(step) else {
            return Ok(None);
        };
        let saved = known
            .store
            .get_as(&recipe.key(), &known.project.outputs[step]);
        saved.map_err(|error| Failure::new(format!("could not use the saved results: {error}")))
    };
    let Some(before) = saved(own)? else {
        return one(NotCompared::NoResult);
    };
    let Some(now) = saved(there)? else {
        return one(NotCompared::NotRun);
    };
    let is_one = now.results.len() == 1 && before.results.len() == 1;
    let mut ends = Vec::new();
    for (output, now) in &now.results {
        let found = match before.results.get(output) {
            None => Err(NotCompared::New),
            Some(before) => match comparing.compare(before, now) {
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

fn columns(own: &Known<'_>, there: &Known<'_>, step: &str) -> Option<OtherColumns> {
    let (before, now) = (own.columns.get(step)?, there.columns.get(step)?);
    let only_in = |one: &Columns, other: &Columns| {
        let names = one.iter().map(|(name, _)| name);
        let names = names.filter(|name| other.iter().all(|(known, _)| known != *name));
        names.map(|name| visible(name)).collect::<Vec<_>>()
    };
    let (gone, new) = (only_in(before, now), only_in(now, before));
    let step = step.to_owned();
    (!gone.is_empty() || !new.is_empty()).then_some(OtherColumns { step, gone, new })
}
