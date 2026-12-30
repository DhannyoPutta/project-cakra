//! Charts that stand on the canvas, beside the step whose result they draw. Each is a file in
//! `charts/` with exactly what a card of a view can have:
//!
//! ```toml
//! title = "Minutes per visit"
//! show = { part = "histogram", from = "visits", of = "minutes" }
//! ```
//!
//! To everything that reads views, such a file is one with a single card. Where the chart stands
//! is no part of it, as with the steps.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use super::change::{name_of, new_file, sentence};
use super::{ELSEWHERE, ENDING, Results, Shows, View, card, files_in, name_in, names, read};
use crate::command::is_valid_name;
use crate::edit::draft;
use crate::proposal::side::with_ends_of;
use crate::store::{if_exists, refuse_link};

pub const FOLDER: &str = "charts";
/// More of them on one canvas would help nobody.
const MOST: usize = 100;

const BEFORE: &str = "chart-";

const GONE: &str = "This chart is not there any more";
const CHANGED: &str = "Somebody changed this chart in the meantime. Look at it again first";

/// One thing that somebody did on the canvas. `version` is the one that they saw.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Add {
        shows: Shows,
    },
    Set {
        chart: String,
        version: String,
        shows: Shows,
    },
    Delete {
        chart: String,
        version: String,
    },
}

/// All charts of a project, by name. Without `results`, nobody checks what they name.
pub fn all(project: &Path, results: Option<&Results>) -> Vec<View> {
    let folder = project.join(FOLDER);
    match if_exists(refuse_link(&folder)) {
        Ok(Some(())) => {}
        Ok(None) => return Vec::new(),
        Err(_) => return vec![broken(FOLDER, None, ELSEWHERE)],
    }
    let charts = names(&folder, MOST).map(|name| match read(project, FOLDER, &name) {
        // It also names the file with its place.
        _ if !is_valid_name(&name) => {
            let message = "a chart has a name with small letters, digits and `_`";
            broken(&name, None, message)
        }
        Ok(text) => one(&name, &text, results),
        Err(message) => broken(&name, None, message),
    });
    charts.collect()
}

fn broken(name: &str, line: Option<usize>, message: impl Into<String>) -> View {
    View {
        folder: FOLDER,
        ..View::broken(name, line, message)
    }
}

fn one(name: &str, text: &str, results: Option<&Results>) -> View {
    if let Some(at) = text.lines().position(|line| line.starts_with("<<<<<<<")) {
        let message = "two versions of this file were not merged yet";
        return broken(name, Some(at + 1), message);
    }
    View {
        version: super::version_of(text),
        mistake: None,
        cards: vec![card(text, results)],
        ..broken(name, None, "")
    }
}

/// The file of a chart, from the folder of the project on.
pub fn file_of(chart: &str) -> String {
    format!("{FOLDER}/{chart}{ENDING}")
}

/// What the card of a chart is called among all cards of the canvas. No step can have a `-` in
/// its name.
pub fn card_of(chart: &str) -> String {
    format!("{BEFORE}{chart}")
}

/// The chart that a card stands for, if it is one.
pub fn of_card(card: &str) -> Option<&str> {
    let chart = card.strip_prefix(BEFORE)?;
    is_valid_name(chart).then_some(chart)
}

/// The names of all charts that can have a place.
pub fn placed(project: &Path) -> Vec<String> {
    let files = files(project).into_iter();
    let names = files.filter_map(|file| name_of_file(&file).map(str::to_owned));
    names.filter(|name| is_valid_name(name)).collect()
}

/// The steps whose results the charts draw. They need a result of their own for that.
pub(crate) fn drawn(project: &Path) -> BTreeSet<String> {
    let views = all(project, None).into_iter();
    let cards = views.flat_map(|view| view.cards);
    let names = cards.flat_map(|card| {
        let steps = card.shows.results().into_iter();
        let steps = steps.map(|name| name.split('.').next().unwrap_or(name).to_owned());
        steps.collect::<Vec<_>>()
    });
    names.collect()
}

pub(crate) fn files(project: &Path) -> Vec<String> {
    files_in(project, FOLDER, MOST)
}

/// The name of a chart, by its file from the folder of the project on.
pub(crate) fn name_of_file(file: &str) -> Option<&str> {
    name_in(FOLDER, file)
}

/// Does it, or says why nothing is different. Gives the name of the chart.
pub fn change(
    project: &Path,
    change: &Change,
    results: Option<&Results>,
) -> Result<String, String> {
    match change {
        Change::Add { shows } => add(project, shows, results),
        Change::Set {
            chart,
            version,
            shows,
        } => {
            let old = open(project, chart, version)?;
            let new = super::write_card(&old, shows, results)?;
            write(project, chart, &old, &new)?;
            Ok(chart.clone())
        }
        Change::Delete { chart, version } => {
            open(project, chart, version)?;
            let trouble = |error| format!("Could not delete it: {error}");
            fs::remove_file(path_of(project, chart)).map_err(trouble)?;
            // Only if it is empty.
            let _ = fs::remove_dir(project.join(FOLDER));
            Ok(chart.clone())
        }
    }
}

/// Lets charts go along when a step gets another name. One that has a mistake stays as it is,
/// and one that cannot be written holds up no other.
pub fn rename(project: &Path, old: &str, new: &str) -> Result<(), String> {
    let mut trouble = Ok(());
    for name in placed(project) {
        let Ok(text) = read(project, FOLDER, &name) else {
            continue;
        };
        if let Some(renamed) = super::rename_card(&text, old, new) {
            trouble = trouble.and(write(project, &name, &text, &renamed));
        }
    }
    trouble
}

/// The text of one chart with the new name of a step, if it draws that step.
pub fn renamed(text: &str, old: &str, new: &str) -> Option<String> {
    let renamed = super::rename_card(text, old, new)?;
    Some(with_ends_of(text, renamed))
}

fn path_of(project: &Path, chart: &str) -> std::path::PathBuf {
    project.join(FOLDER).join(format!("{chart}{ENDING}"))
}

/// The text of a chart that is there. The name came from the page, so it is only used if it is
/// one of those that were listed.
fn open(project: &Path, chart: &str, version: &str) -> Result<String, String> {
    if !placed(project).iter().any(|one| one == chart) {
        return Err(GONE.to_owned());
    }
    let text = read(project, FOLDER, chart)?;
    match version == super::version_of(&text) {
        true => Ok(text),
        false => Err(CHANGED.to_owned()),
    }
}

/// Says no if there are as many as the canvas shows. One more would hide another one.
pub fn has_room(project: &Path) -> Result<(), String> {
    match names(&project.join(FOLDER), MOST).count() >= MOST {
        true => Err(format!(
            "A project can have {MOST} charts on the canvas. Delete one first"
        )),
        false => Ok(()),
    }
}

fn add(project: &Path, shows: &Shows, results: Option<&Results>) -> Result<String, String> {
    let text = super::write_card("", shows, results)?;
    let folder = project.join(FOLDER);
    let trouble = |error| format!("Could not write in `{FOLDER}`: {error}");
    if if_exists(refuse_link(&folder)).map_err(trouble)?.is_none() {
        fs::create_dir(&folder).map_err(trouble)?;
    }
    has_room(project)?;
    let part = shows.show.as_ref().map(|show| &show.part[..]);
    let title = shows.title.as_deref().or(part).unwrap_or_default();
    let name = name_of(title, "chart");
    let name = match is_valid_name(&name) {
        true => name,
        // Such as one that begins with a year.
        false => format!("chart_{name}"),
    };
    new_file(&folder, &name, &text).map_err(trouble)
}

fn write(project: &Path, chart: &str, old: &str, new: &str) -> Result<(), String> {
    let path = path_of(project, chart);
    let trouble = |error| {
        let message = format!("could not write `{FOLDER}/{chart}{ENDING}`: {error}");
        sentence(&message)
    };
    let draft = draft(&path, &with_ends_of(old, new.to_owned())).map_err(trouble)?;
    // The disk can have taken its time.
    if read(project, FOLDER, chart)? != old {
        return Err(CHANGED.to_owned());
    }
    draft.persist(&path).map_err(|error| trouble(error.error))?;
    Ok(())
}
