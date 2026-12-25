//! The question about steps that are very heavy. It comes before anything starts, and
//! only if such a step has to run now.

use std::collections::BTreeSet;

use cakrawala_engine::complexity::Grade;
use cakrawala_engine::flow::{NotRun, Plan};
use cakrawala_engine::preflight::{Now, Preflight};
use cakrawala_engine::project::Project;

use crate::guess;
use crate::preflight::{coloured, grade_of_rest};
use crate::show::{To, size};

const TO: To = To::Errors;

/// A step that needs a yes before it starts.
pub struct Heavy {
    pub step: String,
    pub grade: Grade,
    /// In bytes, with the steps that run inside it.
    pub weight: f64,
    /// Whether that is only a guess from Python code, and the lines that make it so heavy.
    pub is_guess: bool,
    because: Option<guess::Heavy>,
    /// The steps that cannot run without it.
    needed_by: Vec<String>,
}

/// The steps of this run from that grade on, and how heavy the others are together.
/// Nothing for those if there are none. A step that nobody can judge is not among them.
pub fn find(
    project: &Project,
    found: &Preflight<'_>,
    now: &Now<'_>,
    plan: &Plan<'_>,
    from: Grade,
) -> (Vec<Heavy>, Option<String>) {
    let runs: Vec<&str> = plan
        .steps()
        .filter(|step| now.runs.contains(step))
        .collect();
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
        let needs = |other: &&&str| plan.needs(other, step);
        heavy.push(Heavy {
            step: (*step).to_owned(),
            grade,
            weight: load.amount().weight(),
            is_guess: load.known.iter().any(|(_, work)| work.is_guess()),
            because: found.heavy.get(step).cloned(),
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

/// What to read before the answer.
pub fn question(heavy: &[Heavy], rest: Option<&str>) -> String {
    let mut text = String::new();
    for Heavy {
        step,
        grade,
        weight,
        is_guess,
        because,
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
            "{} is {}: {} to go through{}.{needed_by}\n",
            TO.bold(step),
            coloured(*grade, TO),
            roughly(*weight, *is_guess),
            if *is_guess { GUESSED } else { "" }
        );
        if let Some(because) = because.as_ref().filter(|_| *is_guess)
            && let Some(place) = because.places.first()
        {
            let at = TO.grey(guess::at(place));
            text += &format!("  {at}  {}.\n", guess::cause(because));
        }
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

/// What comes after a weight that nobody measured.
const GUESSED: &str = ", a guess from its code";

fn roughly(weight: f64, is_guess: bool) -> String {
    let about = if is_guess { "~" } else { "" };
    format!("{about}{}", size(weight))
}

/// How to run a step that did not start because nobody said yes. `command` allows it.
pub fn how_to_allow(step: &str, weight: f64, is_guess: bool, command: &str) -> String {
    format!(
        "{}: {} to go through{}, so it only runs if you allow it.\nTo allow it: {}\n",
        TO.yellow(step),
        roughly(weight, is_guess),
        if is_guess { GUESSED } else { "" },
        TO.yellow(command)
    )
}
