//! The question about steps that are very heavy. It comes before anything starts, and
//! only if such a step has to run now.

use std::collections::BTreeSet;
use std::path::Path;

use cakrawala_engine::complexity::Grade;
use cakrawala_engine::flow::{NotRun, Plan};
use cakrawala_engine::preflight::{Now, Preflight};
use cakrawala_engine::project::{Project, command};
use cakrawala_engine::status::Standing;

use crate::preflight::{coloured, grade_of_rest};
use crate::show::{To, size};

const TO: To = To::Errors;

/// A step that needs a yes before it starts.
pub struct Heavy {
    step: String,
    pub grade: Grade,
    /// In bytes, with the steps that run inside it.
    weight: f64,
    /// The steps that cannot run without it.
    needed_by: Vec<String>,
}

/// The steps of this run from that grade on, and how heavy the others are together.
/// Nothing for those if there are none. A step that nobody can judge is not among them.
pub fn find(
    project: &Project,
    found: &Preflight<'_>,
    standings: &[(String, Standing)],
    plan: &Plan<'_>,
    from: Grade,
) -> (Vec<Heavy>, Option<String>) {
    let now = Now::new(standings).runs;
    let runs: Vec<&str> = plan.steps().filter(|step| now.contains(step)).collect();
    let is_part = |node: &str, step: &str| {
        let mut steps = project.runs_inside(node).iter();
        node == step || steps.any(|other| other == step)
    };
    let mut heavy = Vec::new();
    for step in &runs {
        let load = found.load_of(&|node| is_part(node, step));
        let grade = load.data().grade;
        if grade < from || load.known.is_empty() {
            continue;
        }
        let needs = |other: &&&str| needs(plan, other, step);
        heavy.push(Heavy {
            step: (*step).to_owned(),
            grade,
            weight: load.amount().weight(),
            needed_by: runs
                .iter()
                .filter(needs)
                .map(|step| (*step).to_owned())
                .collect(),
        });
    }
    let is_heavy = |step: &str| heavy.iter().any(|heavy| heavy.step == step);
    let others: BTreeSet<&str> = runs.into_iter().filter(|step| !is_heavy(step)).collect();
    let rest = (!others.is_empty()).then(|| {
        let load = found.load_of(&|node| others.iter().any(|step| is_part(node, step)));
        grade_of_rest(&load, TO)
    });
    (heavy, rest)
}

fn needs(plan: &Plan<'_>, step: &str, other: &str) -> bool {
    let mut before = plan.waits_for(step).into_iter();
    before.any(|before| before == other || needs(plan, before, other))
}

/// What to read before the answer.
pub fn question(heavy: &[Heavy], rest: Option<&str>) -> String {
    let mut text = String::new();
    for Heavy {
        step,
        grade,
        weight,
        needed_by,
    } in heavy
    {
        let needed_by = match &needed_by[..] {
            [] => String::new(),
            [one] => format!(" {one} needs it."),
            [one, other] => format!(" {one} and {other} need it."),
            more => format!(" {} other steps need it.", more.len()),
        };
        text += &format!(
            "{} is {}: {} to go through.{needed_by}\n",
            TO.bold(step),
            coloured(*grade, TO),
            size(*weight)
        );
    }
    if let Some(rest) = rest {
        text += &format!("Everything else that has to run is {rest}.\n");
    }
    let what = match heavy {
        [one] => &one.step,
        _ => "them",
    };
    let too = if rest.is_some() { " too" } else { "" };
    format!("{text}\nRun {what}{too}? [y/N] ")
}

/// Tells the plan to leave them out.
pub fn hold(plan: &mut Plan<'_>, heavy: &[Heavy], why: fn(Grade) -> NotRun) {
    for Heavy { step, grade, .. } in heavy {
        plan.hold(step, why(*grade));
    }
}

/// How to run a step in a script, where nobody can answer.
pub fn how_to_allow(heavy: &[Heavy], step: &str, folder: &Path) -> Option<String> {
    let found = heavy.iter().find(|heavy| heavy.step == step)?;
    let command = command(&format!("run --allow {}", found.grade), folder);
    Some(format!(
        "{}: {} to go through, so it only runs if you allow it.\nTo allow it: {}\n",
        TO.yellow(step),
        size(found.weight),
        TO.yellow(command)
    ))
}
