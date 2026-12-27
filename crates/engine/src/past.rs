//! Earlier runs of a project: what every step had at the end of each, and what changed from
//! one to the next.

pub mod back;
pub mod room;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::atomic::AtomicBool;

use serde_json::Value as Json;

use crate::choice::{Answer, Said};
use crate::complexity::{Amount, Grade};
use crate::flow::{End, Plan, Report};
use crate::history::{LAYOUT, Version};
use crate::ledger::{How, Ledger, Past, PastStep};
use crate::manifest::{FILE, Kind};
use crate::preflight;
use crate::project::{Node, Project};
use crate::proposal::compare::{Compared, Comparing};
use crate::proposal::results::has_order;
use crate::proposal::side;
use crate::recipe::{self, Data, Key, Recipes};
use crate::run::{Context, Engine, Failure};
use crate::store::{Saved, SavedResult, Store};
use crate::together;

/// How every step of the project stands after a run, also those that the run was not about.
pub(crate) fn steps(
    plan: &Plan<'_>,
    context: &Context<'_>,
    ledger: &Ledger,
    report: &Report,
) -> rusqlite::Result<Vec<PastStep>> {
    // With the answers that are known by now.
    let all = recipe::recipes(context.project, context.data, context.store).unwrap_or_default();
    let nodes = context.project.nodes.iter();
    let steps = nodes.map(|node| {
        let recipe = report.recipes.get(&node.name);
        let known = Known {
            project: context.project,
            store: context.store,
            ledger,
            recipe: recipe.or_else(|| all.get(&node.name)),
            runs: plan.runs(node),
            end: report.ends.get(&node.name),
        };
        known.step(node)
    });
    steps.collect()
}

/// The same for a project of which nothing ran. Without `data`, nobody knows whether the last
/// result of a step still fits.
fn steps_now(
    project: &Project,
    data: Option<&Data>,
    store: &Store,
    ledger: &Ledger,
) -> rusqlite::Result<Vec<PastStep>> {
    let all = data.and_then(|data| recipe::recipes(project, data, store).ok());
    let all: Recipes = all.unwrap_or_default();
    let nodes = project.nodes.iter();
    let steps = nodes.map(|node| {
        let is_inside = data.is_some_and(|data| !data.runs_inside(&node.name).is_empty());
        let known = Known {
            project,
            store,
            ledger,
            recipe: all.get(&node.name),
            runs: !matches!(node.kind, Kind::Data(_)) && !is_inside,
            end: None,
        };
        known.step(node)
    });
    steps.collect()
}

struct Known<'a> {
    project: &'a Project,
    store: &'a Store,
    ledger: &'a Ledger,
    recipe: Option<&'a Result<recipe::Recipe, recipe::Unknown>>,
    /// Whether the step runs by itself.
    runs: bool,
    /// Nothing if the run was not about it.
    end: Option<&'a End>,
}

impl Known<'_> {
    fn step(&self, node: &Node) -> rusqlite::Result<PastStep> {
        let name = &node.name;
        let recipe = self.recipe.and_then(|recipe| recipe.as_ref().ok());
        let found = |key: String, how, more: String| PastStep {
            node: name.clone(),
            key,
            how,
            more,
            ran: None,
        };
        let own = recipe.map(|recipe| recipe.key().to_string());
        let with = |how, more| found(own.clone().unwrap_or_default(), how, more);
        if !self.runs {
            return Ok(with(How::Read, String::new()));
        }
        let nothing = String::new();
        Ok(match self.end {
            Some(End::Done(_)) => with(How::Done, nothing),
            Some(End::Unchanged | End::Kept(_)) => with(How::Same, nothing),
            Some(End::Failed(..)) => with(How::Failed, nothing),
            Some(End::Stopped) => with(How::Stopped, nothing),
            Some(End::Over(..)) => with(How::Over, nothing),
            Some(End::Skipped(cause)) => with(How::Skipped, cause.clone()),
            Some(End::LeftOut(said)) => {
                with(How::LeftOut, format!("{} {}", said.choice, said.answer))
            }
            Some(End::NotRun(_)) => with(How::NotRun, nothing),
            // The run was not about this one.
            None => {
                let gives = &self.project.outputs[name];
                let fits = recipe.is_some_and(|recipe| {
                    let saved = self.store.get_as(&recipe.key(), gives);
                    saved.is_ok_and(|saved| saved.is_some())
                });
                match (fits, self.ledger.last_recipe(name)?) {
                    (true, _) => with(How::Same, nothing),
                    (false, Some(last)) => found(last.key().to_string(), How::Earlier, nothing),
                    (false, None) => with(How::Never, nothing),
                }
            }
        })
    }
}

/// The answer that left out a step, from what `steps` noted about it.
pub fn said(more: &str) -> Option<Said> {
    let (choice, answer) = more.rsplit_once(' ')?;
    Some(Said {
        choice: choice.to_owned(),
        answer: Answer::parse(answer)?,
    })
}

/// Of the heaviest step that ran. What was measured counts more than what was expected.
pub(crate) fn grade(
    ran: &BTreeSet<&str>,
    expected: &BTreeMap<&str, Grade>,
    report: &Report,
) -> Option<Grade> {
    let grades = ran.iter().filter_map(|step| {
        let is_done = matches!(report.ends.get(*step), Some(End::Done(_)));
        let measured = report.measured.get(*step).filter(|_| is_done);
        let measured = measured.map(|measured| {
            let amount = Amount {
                extra: preflight::weight(measured, true),
                ..Amount::default()
            };
            amount.grade()
        });
        measured.or_else(|| expected.get(step).copied())
    });
    grades.max()
}

/// What a step had at the end of a run, if that is still there. `gives` has the kinds of
/// results that it gives, if they are known: somebody can have put another one in the place.
pub fn saved(
    store: &Store,
    step: &PastStep,
    project: Option<&Project>,
) -> io::Result<Option<Saved>> {
    let Some(key) = Key::parse(&step.key).filter(|_| step.how.has_result()) else {
        return Ok(None);
    };
    match project {
        None => store.get(&key),
        Some(project) => match project.outputs.get(&step.node) {
            Some(gives) => store.get_as(&key, gives),
            None => Ok(None),
        },
    }
}

/// The data nodes of an old project whose data is the same today. `may_look` says at which
/// places somebody may look.
pub fn same_data(
    project: &Project,
    steps: &[PastStep],
    store: &Store,
    engine: &dyn Engine,
    may_look: &dyn Fn(&str) -> bool,
    stop: &AtomicBool,
) -> BTreeSet<String> {
    let nodes = project.nodes.iter().filter(|node| {
        let Kind::Data(location) = &node.kind else {
            return false;
        };
        let step = steps.iter().find(|step| step.node == node.name);
        step.is_some_and(|step| {
            let is_same = || {
                let folder = &project.data_folder;
                let found = recipe::data_file(folder, location, store, engine, stop, &mut |_| ());
                found.is_ok_and(|found| found.recipe.key().to_string() == step.key)
            };
            !recipe::is_remote(location) && may_look(location) && is_same()
        })
    });
    nodes.map(|node| node.name.clone()).collect()
}

/// Something that changed between two versions of a project, in short.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Difference {
    /// The text of a file that is in both.
    File(String),
    NewFile(String),
    /// The file can still be there. No step names it any more.
    GoneFile(String),
    NewStep(String),
    GoneStep(String),
    /// A setting of a step, as it is written.
    Setting {
        step: String,
        name: String,
        before: Option<String>,
        now: Option<String>,
    },
    /// Something else about a step, such as its `inputs`.
    Part {
        step: String,
        name: String,
    },
    /// A part of the project file that is about no step.
    Project(String),
    /// What a data node gave, whoever changed that.
    Data(String),
}

/// The names of the files with their hashes, and the text of the project file.
pub type Side<'a> = (&'a BTreeMap<String, String>, &'a str);

/// What is different between two versions, without where the cards are.
pub fn differences(before: Side<'_>, now: Side<'_>) -> Vec<Difference> {
    let mut found = in_project_file(before.1, now.1);
    let is_shown = |name: &&String| *name != FILE && !name.starts_with(&format!("{LAYOUT}/"));
    let names: BTreeSet<&String> = before
        .0
        .keys()
        .chain(now.0.keys())
        .filter(is_shown)
        .collect();
    for name in names {
        let change = match (before.0.get(name), now.0.get(name)) {
            (Some(before), Some(now)) if before == now => continue,
            (Some(_), Some(_)) => Difference::File,
            (None, _) => Difference::NewFile,
            (_, None) => Difference::GoneFile,
        };
        found.push(change(name.clone()));
    }
    found
}

fn in_project_file(before: &str, now: &str) -> Vec<Difference> {
    const NODES: &str = "nodes";
    const SETTINGS: &str = "settings";
    let (Ok(before), Ok(now)) = (side::parse(before), side::parse(now)) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let parts = before.iter().chain(now.iter()).map(|(part, _)| part);
    let parts: BTreeSet<&str> = parts.filter(|part| *part != NODES).collect();
    for part in parts {
        if side::plain_table(&before, part) != side::plain_table(&now, part) {
            found.push(Difference::Project(part.to_owned()));
        }
    }
    let empty = serde_json::Map::new();
    let table = |value: Option<&Json>| match value {
        Some(Json::Object(table)) => table.clone(),
        _ => empty.clone(),
    };
    let (before, now) = [&before, &now]
        .map(|side| side::plain_table(side, NODES))
        .into();
    let steps: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    for step in steps {
        let step = step.clone();
        let (Some(before), Some(now)) = (before.get(&step), now.get(&step)) else {
            found.push(match now.get(&step) {
                Some(_) => Difference::NewStep(step),
                None => Difference::GoneStep(step),
            });
            continue;
        };
        let (before, now) = (table(Some(before)), table(Some(now)));
        let names: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
        for name in names {
            let (before, now) = (before.get(name), now.get(name));
            if before == now {
                continue;
            }
            if name != SETTINGS {
                let (step, name) = (step.clone(), name.clone());
                found.push(Difference::Part { step, name });
                continue;
            }
            let (before, now) = (table(before), table(now));
            let names: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
            for name in names {
                let (before, now) = (before.get(name), now.get(name));
                if before != now {
                    let text = |value: Option<&Json>| value.map(as_written);
                    found.push(Difference::Setting {
                        step: step.clone(),
                        name: name.clone(),
                        before: text(before),
                        now: text(now),
                    });
                }
            }
        }
    }
    found
}

/// A value from `side::plain_table` for people to read.
fn as_written(value: &Json) -> String {
    match value {
        Json::String(text) => text.clone(),
        value => inside(value),
    }
}

fn inside(value: &Json) -> String {
    match value {
        Json::Array(values) => {
            let values: Vec<_> = values.iter().map(inside).collect();
            format!("[{}]", values.join(", "))
        }
        Json::Object(entries) => match entries.get("") {
            // A number, which stands there as it is written.
            Some(Json::String(number)) if entries.len() == 1 => number.clone(),
            _ if entries.is_empty() => "{}".to_owned(),
            _ => {
                let entries = entries.iter();
                let entries = entries.map(|(name, value)| format!("{name} = {}", inside(value)));
                format!("{{ {} }}", entries.collect::<Vec<_>>().join(", "))
            }
        },
        value => value.to_string(),
    }
}

/// A run in the list, with what changed since the one before it.
#[derive(Debug, Clone)]
pub struct Listed {
    pub past: Past,
    pub steps: Vec<PastStep>,
    pub before: Before,
}

/// What came before a run.
#[derive(Debug, Clone)]
pub enum Before {
    /// It is the first one.
    Nothing,
    /// The history does not have the one before it any more.
    Cleared,
    /// The steps of the one before it, and what changed since then.
    Run(Vec<PastStep>, Vec<Difference>),
}

/// Whether there ever was a run, also if nobody can look at it any more.
pub fn has_run(ledger: &Ledger) -> rusqlite::Result<bool> {
    Ok(!ledger.pasts(None, 1)?.is_empty())
}

/// How many runs somebody can still look at.
pub fn count(store: &Store, ledger: &Ledger) -> rusqlite::Result<usize> {
    let all = ledger.count_pasts()?.into_iter();
    let there = all.filter(|(project, _)| Version::is_there(store, project));
    Ok(there.map(|(_, count)| count).sum())
}

/// The runs that somebody can still look at, the newest first, from before the one with this
/// number on. Says also whether there are more.
pub fn list(
    store: &Store,
    ledger: &Ledger,
    before: Option<i64>,
    most: usize,
) -> Result<(Vec<Listed>, bool), String> {
    let problem = |error: rusqlite::Error| format!("the runs could not be read: {error}");
    let mut found: Vec<Past> = Vec::new();
    let mut from = before;
    // One more, to compare the last of them with.
    while found.len() <= most {
        let next = ledger.pasts(from, most + 1).map_err(problem)?;
        let Some(last) = next.last() else {
            break;
        };
        from = Some(last.id);
        found.extend(
            next.into_iter()
                .filter(|past| Version::is_there(store, &past.project)),
        );
    }
    let has_more = found.len() > most;
    found.truncate(most + 1);
    let mut known: BTreeMap<String, Option<(Version, String)>> = BTreeMap::new();
    for past in &found {
        known.entry(past.project.clone()).or_insert_with(|| {
            let version = Version::read(store, &past.project).ok()??;
            let text = version.text(store, FILE).ok()?;
            Some((version, String::from_utf8_lossy(&text).into_owned()))
        });
    }
    let mut sides = Vec::new();
    for past in found {
        if let Some(Some((version, text))) = known.get(&past.project) {
            let steps = ledger.past_steps(past.id).map_err(problem)?;
            sides.push((past, steps, version, text));
        }
    }
    let mut listed = Vec::new();
    for (at, (past, steps, version, text)) in sides.iter().enumerate().take(most) {
        let before = match sides.get(at + 1) {
            Some((_, old, before, before_text)) => {
                let before = (before.files(), &before_text[..]);
                let mut found = differences(before, (version.files(), text));
                found.extend(new_data(old, steps, text));
                Before::Run(old.clone(), found)
            }
            None => match ledger.pasts(Some(past.id), 1).map_err(problem)?.is_empty() {
                true => Before::Nothing,
                false => Before::Cleared,
            },
        };
        listed.push(Listed {
            past: past.clone(),
            steps: steps.clone(),
            before,
        });
    }
    Ok((listed, has_more))
}

/// The data nodes that gave something else, although their step is the same.
fn new_data(before: &[PastStep], now: &[PastStep], project_file: &str) -> Vec<Difference> {
    let nodes = side::parse(project_file).map(|file| side::plain_table(&file, "nodes"));
    let nodes = nodes.unwrap_or_default();
    let is_data = |step: &&PastStep| {
        nodes
            .get(&step.node)
            .is_some_and(|node| node["data"] != Json::Null)
    };
    let changed = now.iter().filter(is_data).filter(|step| {
        let old = before.iter().find(|old| old.node == step.node);
        old.is_some_and(|old| !old.key.is_empty() && !step.key.is_empty() && old.key != step.key)
    });
    changed
        .map(|step| Difference::Data(step.node.clone()))
        .collect()
}

/// How one result of a step differs between two runs.
#[derive(Debug, Clone)]
pub struct Other {
    pub step: String,
    /// Which result, if the step gives several.
    pub output: Option<String>,
    pub found: Result<Compared, Missing>,
}

/// Why two results cannot be compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// Only the older one has the step.
    Gone,
    /// Only the newer one has it.
    New,
    /// There is no result in the first, or in the second.
    Before,
    Now,
    /// Both gave something else, and neither is kept any more.
    Both,
    Failed(String),
}

/// What the steps of a project gave, by their names.
pub type Results = BTreeMap<String, BTreeMap<String, SavedResult>>;

/// What a project gave.
#[derive(Clone, Copy)]
pub struct Gave<'a> {
    pub project: &'a Project,
    pub results: &'a Results,
    /// The steps that had a result at the time, each with its key. Not all of them are in
    /// `results`, because old ones go.
    pub keys: &'a BTreeMap<String, String>,
}

/// The keys for `Gave`, from what the ledger knows of a run.
pub fn keys(steps: &[PastStep]) -> BTreeMap<String, String> {
    let steps = steps.iter().filter(|step| step.how.has_result());
    steps
        .map(|step| (step.node.clone(), step.key.clone()))
        .collect()
}

/// What two projects gave. Steps that gave the same are left out.
pub fn compare(
    before: Gave<'_>,
    now: Gave<'_>,
    comparing: &Comparing<'_>,
) -> Result<Vec<Other>, Failure> {
    let steps = |project: &Project| {
        let nodes = project.nodes.iter();
        let nodes = nodes.filter(|node| !matches!(node.kind, Kind::Data(_)));
        nodes.map(|node| node.name.clone()).collect::<Vec<_>>()
    };
    let (old, new) = (steps(before.project), steps(now.project));
    let gone = old.iter().filter(|step| !new.contains(step));
    let all: Vec<&String> = new.iter().chain(gone).collect();
    let threads = together::threads().min(all.len());
    let found = together::map(&all, threads, |step| {
        let one = |why| {
            let step = (*step).clone();
            Ok(vec![Other {
                step,
                output: None,
                found: Err(why),
            }])
        };
        let is_in = |steps: &[String]| steps.contains(step);
        let (had, has) = match (before.results.get(*step), now.results.get(*step)) {
            _ if !is_in(&new) => return one(Missing::Gone),
            _ if !is_in(&old) => return one(Missing::New),
            // It runs inside another one, or it never ran, or both had the same.
            (None, None) if before.keys.get(*step) == now.keys.get(*step) => {
                return Ok(Vec::new());
            }
            (None, None) => return one(Missing::Both),
            (None, _) => return one(Missing::Before),
            (_, None) => return one(Missing::Now),
            (Some(had), Some(has)) => (had, has),
        };
        let has_order = has_order(before.project, step) || has_order(now.project, step);
        let names: BTreeSet<&String> = had.keys().chain(has.keys()).collect();
        let is_one = names.len() == 1;
        let mut others = Vec::new();
        for name in names {
            let found = match (had.get(name), has.get(name)) {
                (Some(had), Some(has)) if had.hash == has.hash => continue,
                (Some(had), Some(has)) => match comparing.compare(had, has, has_order, threads) {
                    Ok(Compared::Same(_)) => continue,
                    Ok(found) => Ok(found),
                    Err(failure) if failure.why == crate::run::Why::Stopped => {
                        return Err(failure);
                    }
                    Err(failure) => Err(Missing::Failed(failure.message)),
                },
                (None, _) => Err(Missing::New),
                (_, None) => Err(Missing::Gone),
            };
            others.push(Other {
                step: (*step).clone(),
                output: (!is_one).then(|| name.clone()),
                found,
            });
        }
        Ok(others)
    });
    let found = found.into_iter().collect::<Result<Vec<_>, _>>()?;
    Ok(found.into_iter().flatten().collect())
}
