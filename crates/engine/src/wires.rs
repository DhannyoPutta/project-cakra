//! The wires on the canvas, and the file for each that has something of its own.
//!
//! An input alone does not say which wire is meant: after a choice it can have one from each
//! way, a step can wait for several others, and a chart can draw several results. So the name of
//! the file has both ends in it, `layout/wire-TO-INPUT-FROM-RESULT.toml`. No name in it can have
//! a `-`. What a wire does not have stays empty, or is left out at the end.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::command::is_valid_name;
use crate::history::LAYOUT;
use crate::project::Project;
use crate::views::{View, charts};

/// No place of a card begins like this.
const BEFORE: &str = "wire-";
const ENDING: &str = ".toml";

/// Most disks take no longer name, in bytes.
const LONGEST: usize = 240;

/// A wire as the state of the board says it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    pub from: String,
    /// Nothing if the other step is only waited for.
    #[serde(default)]
    pub result: Option<String>,
    /// The name of a card.
    pub to: String,
    /// Nothing if nobody reads a result, and for a chart.
    #[serde(default)]
    pub input: Option<String>,
    /// Which answer of a choice it is about.
    #[serde(default)]
    pub answer: Option<String>,
}

impl Wire {
    /// Where it begins, as the project file says it: `daily.output` or `daily`.
    pub fn start(&self) -> String {
        match self.result.as_ref().or(self.answer.as_ref()) {
            Some(end) => format!("{}.{end}", self.from),
            None => self.from.clone(),
        }
    }

    /// Whether it begins or ends at this card.
    pub fn is_at(&self, card: &str) -> bool {
        self.from == card || self.to == card
    }

    /// Its file, from the folder of the project on. Nothing if a name is none, because it could be
    /// a path, or if all of them are too long.
    pub fn file(&self) -> Option<String> {
        let is_chart = charts::of_card(&self.to).is_some();
        let fits = match (&self.input, &self.result, &self.answer) {
            (Some(_), Some(_), None) => !is_chart,
            (None, Some(_), None) => is_chart,
            (None, None, _) => !is_chart,
            _ => false,
        };
        let end = self.result.as_ref().or(self.answer.as_ref());
        let names = [Some(&self.from), self.input.as_ref(), end];
        let is_named = (is_chart || is_valid_name(&self.to))
            && names.into_iter().flatten().all(|name| is_valid_name(name));
        let input = self.input.as_deref().unwrap_or_default();
        let end = end.map_or_else(String::new, |end| format!("-{end}"));
        let name = format!("{BEFORE}{}-{input}-{}{end}{ENDING}", self.to, self.from);
        (fits && is_named && name.len() <= LONGEST).then(|| format!("{LAYOUT}/{name}"))
    }

    /// The wire that such a file is about.
    pub fn of_file(file: &str) -> Option<Self> {
        let name = file.strip_prefix(LAYOUT)?.strip_prefix('/')?;
        let name = name.strip_prefix(BEFORE)?.strip_suffix(ENDING)?;
        let parts: Vec<&str> = name.split('-').collect();
        let some = |text: &str| Some(text.to_owned());
        let wire = match parts[..] {
            [_, chart, "", from, result] => Self {
                from: from.to_owned(),
                result: some(result),
                to: charts::card_of(chart),
                input: None,
                answer: None,
            },
            [to, "", from] => Self::waiting(from, to, None),
            [to, "", from, answer] => Self::waiting(from, to, some(answer)),
            [to, input, from, result] => Self {
                from: from.to_owned(),
                result: some(result),
                to: to.to_owned(),
                input: some(input),
                answer: None,
            },
            _ => return None,
        };
        // Also what only looks like one.
        (wire.file().as_deref() == Some(file)).then_some(wire)
    }

    fn waiting(from: &str, to: &str, answer: Option<String>) -> Self {
        Self {
            from: from.to_owned(),
            result: None,
            to: to.to_owned(),
            input: None,
            answer,
        }
    }

    /// The same wire after a step got another name.
    pub fn renamed(mut self, old: &str, new: &str) -> Self {
        for name in [&mut self.from, &mut self.to] {
            if name == old {
                new.clone_into(name);
            }
        }
        self
    }
}

/// Whether this is the file of a wire and not of a card.
pub fn is_file(file: &str) -> bool {
    Wire::of_file(file).is_some()
}

/// Those between steps: from a result to an input, or from the answer of a choice to a step.
pub fn of_steps(project: &Project) -> Vec<Wire> {
    let mut wires = Vec::new();
    for node in &project.nodes {
        wires.extend(node.inputs.iter().map(|input| Wire {
            from: input.node.clone(),
            result: Some(project.source(input).0.to_owned()),
            to: node.name.clone(),
            input: Some(input.name.clone()),
            answer: None,
        }));
        wires.extend(node.after.iter().map(|after| {
            let answer = after.answer.map(|answer| answer.to_string());
            Wire::waiting(&after.node, &node.name, answer)
        }));
    }
    wires
}

/// One from each result that a chart draws. `daily` and `daily.output` can be the same.
fn of_chart(project: &Project, chart: &View) -> Vec<Wire> {
    let card = chart.cards.first().filter(|card| card.mistake.is_none());
    let Some(card) = card.filter(|_| chart.mistake.is_none()) else {
        return Vec::new();
    };
    let names = card.shows.results().into_iter();
    let starts = names.filter_map(|name| {
        let (from, result) = match name.split_once('.') {
            Some((from, result)) => (from, Some(result)),
            None => (name, None),
        };
        let gives = project.outputs.get(from)?;
        let result = match result {
            Some(result) => gives.get_key_value(result)?.0,
            None => gives.keys().next().filter(|_| gives.len() == 1)?,
        };
        Some((from, result))
    });
    let starts: BTreeSet<(&str, &String)> = starts.collect();
    let wires = starts.into_iter().map(|(from, result)| Wire {
        from: from.to_owned(),
        result: Some(result.clone()),
        to: charts::card_of(&chart.name),
        input: None,
        answer: None,
    });
    wires.collect()
}

/// All of them.
pub fn all(project: &Project) -> Vec<Wire> {
    let charts = charts::all(&project.folder, Some(&project.outputs));
    let of_charts = charts.iter().flat_map(|chart| of_chart(project, chart));
    of_steps(project).into_iter().chain(of_charts).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(from: &str, to: &str) -> Wire {
        let (from, result) = from.split_once('.').expect("a result");
        let (to, input) = to.split_once('.').expect("an input");
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        Wire {
            from: from.to_owned(),
            result: some(result),
            to: to.to_owned(),
            input: some(input),
            answer: None,
        }
    }

    fn answer(from: &str, to: &str, answer: Option<&str>) -> Wire {
        Wire::waiting(from, to, answer.map(str::to_owned))
    }

    #[test]
    fn each_wire_has_a_file_of_its_own() {
        let files = [
            (
                wire("daily.output", "forecast.days"),
                "layout/wire-forecast-days-daily-output.toml",
            ),
            (
                wire("daily.sums", "chart-rows."),
                "layout/wire-chart-rows--daily-sums.toml",
            ),
            (
                answer("is_big", "forecast", Some("yes")),
                "layout/wire-forecast--is_big-yes.toml",
            ),
            (
                answer("backup", "forecast", None),
                "layout/wire-forecast--backup.toml",
            ),
            // A step can have the name of what charts begin with.
            (
                wire("a.output", "chart.rows"),
                "layout/wire-chart-rows-a-output.toml",
            ),
            (
                answer("rows", "chart", Some("no")),
                "layout/wire-chart--rows-no.toml",
            ),
            // Windows keeps such a name for a device, but only if it stands alone.
            (
                wire("aux.nul", "con.prn"),
                "layout/wire-con-prn-aux-nul.toml",
            ),
        ];
        for (wire, file) in files {
            assert_eq!(wire.file().as_deref(), Some(file));
            assert_eq!(Wire::of_file(file), Some(wire), "{file}");
        }
    }

    #[test]
    fn no_file_leads_out_of_its_folder() {
        for odd in [
            wire("../a.output", "b.a"),
            wire("a.../x", "b.a"),
            wire("a.output", "../b.a"),
            wire("a.output", "b.x/y"),
            wire("a.output", "B.a"),
            wire("a.output", "chart-../b."),
            wire("a.output", "chart-b.a"),
            wire("a.output", "b."),
            wire("a.", "b.a"),
            wire("a.output", &format!("{}.a", "b".repeat(300))),
            Wire {
                answer: Some("yes".to_owned()),
                ..wire("a.output", "b.a")
            },
        ] {
            assert_eq!(odd.file(), None, "{odd:?}");
        }
        for file in [
            "layout/a.toml",
            "layout/chart-a.toml",
            "layout/wire-a.toml",
            "layout/wire-a-b.toml",
            "layout/wire-a-b-c.toml",
            "layout/wire-A-b-c-d.toml",
            "layout/wire-a-b-c-d-e-f.toml",
            "layout/wire-other-b--c-d.toml",
            "layout/wire-a--b-.toml",
            "layout/wire-a-..-c-d.toml",
            "layout/wire-a-b-c-d.md",
            "charts/wire-a-b-c-d.toml",
        ] {
            assert_eq!(Wire::of_file(file), None, "{file}");
        }
    }

    #[test]
    fn a_wire_says_where_it_begins() {
        assert_eq!(wire("daily.sums", "x.y").start(), "daily.sums");
        assert_eq!(answer("is_big", "x", Some("yes")).start(), "is_big.yes");
        assert_eq!(answer("backup", "x", None).start(), "backup");
        let renamed = wire("a.output", "b.a").renamed("a", "c").renamed("b", "d");
        assert_eq!(renamed, wire("c.output", "d.a"));
    }
}
