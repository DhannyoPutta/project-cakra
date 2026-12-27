//! What the terminal and the board both say about earlier runs: what changed from one to the
//! next, how the values moved, and how two of them differ.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use cakrawala_engine::approval::{visible, visible_line};
use cakrawala_engine::duck::Duck;
use cakrawala_engine::history::{self, LAYOUT, Opened, Version};
use cakrawala_engine::ledger::{How, Ledger, Outcome, Past, PastStep};
use cakrawala_engine::past::{self, Before, Difference, Listed, Results};
use cakrawala_engine::project::Project;
use cakrawala_engine::proposal::compare::Compared;
use cakrawala_engine::recipe::Data;
use cakrawala_engine::status::{self, Standing};
use cakrawala_engine::store::Store;
use console::strip_ansi_codes;

use crate::ask::{self, Is, Piece};
use crate::board::parts::{Glances, glance_at, is_known};
use crate::proposal::listed;
use crate::show::{count, plain, seconds};
use crate::use_logins;

/// How many changes and values one line names.
const MOST: usize = 4;

/// The longest setting that is shown, in characters.
const LONGEST: usize = 40;

/// How many runs are listed at once.
pub const AT_ONCE: usize = 20;

/// What a step gave in a run, in short.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// The step, or its result if it gives several.
    pub name: String,
    /// In the run before, if it was something else.
    pub before: Option<String>,
    pub now: String,
}

/// One run in the list.
pub struct Row {
    pub past: Past,
    /// Whether the project is still the same.
    pub is_now: bool,
    pub changes: Vec<Vec<Piece>>,
    /// The steps that went wrong.
    pub bad: Vec<String>,
    /// Nothing if there was no time to read them.
    pub values: Option<Vec<Moved>>,
}

pub struct List {
    pub rows: Vec<Row>,
    /// Whether there are older ones.
    pub has_more: bool,
}

/// What it takes to read results.
#[derive(Clone, Copy)]
pub struct Reads<'a> {
    pub store: &'a Store,
    pub engine: &'a Duck,
    pub known: &'a Mutex<Glances>,
    pub stop: &'a AtomicBool,
    /// Whether the user allowed this project.
    pub is_trusted: bool,
    /// How long reading values may take together.
    pub most: Duration,
}

/// The runs from before the one with this number on, the newest first. `now` is nothing if
/// the project has mistakes.
pub fn list(
    now: Option<&Project>,
    before: Option<i64>,
    ledger: &Ledger,
    reads: Reads<'_>,
) -> Result<List, String> {
    let (listed, has_more) = past::list(reads.store, ledger, before, AT_ONCE)?;
    let now = now.and_then(|project| history::now(project).ok()?.hash().ok());
    let until = Instant::now() + reads.most;
    let mut is_first = true;
    let rows = listed.into_iter().map(|run| {
        let is_now = now.as_ref() == Some(&run.past.project) && is_first;
        is_first &= !is_now;
        Row {
            is_now,
            changes: changes(&run),
            bad: bad(&run.steps),
            values: values(&run, reads, until),
            past: run.past,
        }
    });
    let rows = rows.collect();
    Ok(List { rows, has_more })
}

fn name(text: &str) -> Piece {
    Piece::new(visible(text), Is::Name)
}

fn changes(run: &Listed) -> Vec<Vec<Piece>> {
    if let Some(back) = run.past.before {
        let text = format!("What you had before you brought back run {back}");
        return vec![vec![Piece::plain(text)]];
    }
    let found = match &run.before {
        Before::Run(_, found) => found,
        Before::Nothing => return vec![vec![Piece::plain("First run")]],
        Before::Cleared => {
            let text = "The run before this one is not in the history any more";
            return vec![vec![Piece::new(text, Is::Soft)]];
        }
    };
    let mut changes: Vec<Vec<Piece>> = found.iter().take(MOST).map(in_words).collect();
    let more = found.len().saturating_sub(MOST);
    if more > 0 {
        changes.push(vec![Piece::plain(format!("and {more} more"))]);
    }
    if run.past.given {
        changes.push(vec![Piece::plain("with other data from "), name("--in")]);
    }
    if changes.is_empty() {
        changes.push(vec![Piece::new("Nothing changed", Is::Soft)]);
    }
    changes
}

/// One change, such as `days` from 7 to 9 in `forecast`.
fn in_words(change: &Difference) -> Vec<Piece> {
    let of_file = |file: &str| name(file);
    let value = |text: &str| Piece::plain(short(&visible(text)));
    match change {
        Difference::File(file) => vec![of_file(file), Piece::plain(" changed")],
        Difference::NewFile(file) => vec![of_file(file), Piece::plain(" is new")],
        Difference::GoneFile(file) => vec![of_file(file), Piece::plain(" is gone")],
        Difference::NewStep(step) => vec![Piece::plain("new step "), name(step)],
        Difference::GoneStep(step) => {
            vec![
                Piece::plain("step "),
                name(step),
                Piece::plain(" is deleted"),
            ]
        }
        Difference::Setting {
            step,
            name: setting,
            before,
            now,
        } => {
            let mut pieces = vec![name(setting)];
            match (before, now) {
                (Some(before), Some(now)) => pieces.extend([
                    Piece::plain(" from "),
                    value(before),
                    Piece::plain(" to "),
                    value(now),
                ]),
                (None, Some(now)) => pieces.extend([Piece::plain(" is now "), value(now)]),
                _ => pieces.push(Piece::plain(" is removed")),
            }
            pieces.extend([Piece::plain(" in "), name(step)]);
            pieces
        }
        Difference::Part { step, name: part } => vec![
            name(part),
            Piece::plain(" of "),
            name(step),
            Piece::plain(" changed"),
        ],
        Difference::Project(part) => vec![name(part), Piece::plain(" of the project changed")],
        Difference::Data(node) => vec![
            Piece::plain("the data of "),
            name(node),
            Piece::plain(" changed"),
        ],
    }
}

fn short(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn bad(steps: &[PastStep]) -> Vec<String> {
    let steps = steps.iter();
    let steps = steps.filter(|step| matches!(step.how, How::Failed | How::Over | How::Stopped));
    let words = steps.map(|step| {
        let word = in_a_word(step).0;
        format!("{} {word}", visible(&step.node))
    });
    words.collect()
}

/// How a step stood at the end of a run: a word, and more about it.
pub fn in_a_word(step: &PastStep) -> (&'static str, String) {
    let took = step.ran.as_ref().map(|(took, ..)| seconds(*took));
    let took = took.unwrap_or_default();
    let nothing = String::new;
    match step.how {
        How::Read => ("data", nothing()),
        How::Done => ("done", took),
        How::Same => ("unchanged", nothing()),
        How::Earlier => ("not run", "has an older result".to_owned()),
        How::Never => ("not run", "had no result yet".to_owned()),
        How::Failed => ("failed", format!("after {took}")),
        How::Stopped => ("stopped", format!("after {took}")),
        How::Over => ("stopped", format!("after {took}, at a limit")),
        How::Skipped => ("skipped", format!("needs {}", visible(&step.more))),
        How::LeftOut => {
            let said = past::said(&step.more);
            let more = said.map(|said| format!("{} said {}", visible(&said.choice), said.answer));
            ("skipped", more.unwrap_or_default())
        }
        How::NotRun => ("not run", nothing()),
    }
}

/// Why a step failed. Nothing if it did not.
pub fn why_failed(step: &PastStep) -> Option<String> {
    let (_, outcome, message) = step.ran.as_ref()?;
    let is_bad = *outcome != Outcome::Done && !message.is_empty();
    is_bad.then(|| strip_ansi_codes(&plain(message)).into_owned())
}

/// What the results of a run were, those first that moved. Tables only say how many rows they
/// have if that changed.
fn values(run: &Listed, reads: Reads<'_>, until: Instant) -> Option<Vec<Moved>> {
    if !reads.is_trusted || run.past.before.is_some() {
        return Some(Vec::new());
    }
    let before = match &run.before {
        Before::Run(steps, _) => Some(&steps[..]),
        Before::Nothing | Before::Cleared => None,
    };
    let mut moved = Vec::new();
    let mut same = Vec::new();
    for step in &run.steps {
        let old = before.into_iter().flatten();
        let old = old.clone().find(|old| old.node == step.node);
        let had = match old {
            Some(old) if old.key != step.key => glances(old, reads, until)?,
            _ => BTreeMap::new(),
        };
        let has = glances(step, reads, until)?;
        let is_one = has.len() == 1;
        for (result, (text, is_value)) in has {
            // A result that has a name of its own says more than its step.
            let name = visible(if is_one { &step.node } else { &result });
            let before = had.get(&result).map(|(text, _)| text);
            let before = before.filter(|before| **before != text).cloned();
            let is_moved = before.is_some();
            let one = Moved {
                name,
                before,
                now: text,
            };
            match (is_moved, is_value) {
                (true, _) => moved.push(one),
                (false, true) => same.push(one),
                (false, false) => {}
            }
        }
    }
    moved.extend(same);
    moved.truncate(MOST);
    Some(moved)
}

/// Each result in short, and whether it is a single value. Nothing if there is no time left.
fn glances(
    step: &PastStep,
    reads: Reads<'_>,
    until: Instant,
) -> Option<BTreeMap<String, (String, bool)>> {
    let mut found = BTreeMap::new();
    let Ok(Some(saved)) = past::saved(reads.store, step, None) else {
        return Some(found);
    };
    for (name, result) in &saved.results {
        if !is_known(name, result, reads.known) && Instant::now() > until {
            return None;
        }
        let glance = glance_at(name, result, reads.engine, reads.known, reads.stop);
        let Some(glance) = glance else {
            continue;
        };
        let text = match (glance["look"]["value"].as_str(), glance["rows"].as_u64()) {
            // For the terminal too, and a value can have any sign in it.
            (Some(value), _) => (visible(value), true),
            (None, Some(1)) => ("1 row".to_owned(), false),
            (None, Some(rows)) => (format!("{rows} rows"), false),
            (None, None) => continue,
        };
        found.insert(name.clone(), text);
    }
    Some(found)
}

/// An earlier run with its project.
pub struct Old {
    pub past: Past,
    pub steps: Vec<PastStep>,
    pub version: Version,
    pub opened: Opened,
}

impl Old {
    pub fn open(folder: &Path, store: &Store, ledger: &Ledger, id: i64) -> Result<Self, String> {
        let problem = |error: &dyn std::fmt::Display| format!("could not read run {id}: {error}");
        let past = ledger.past(id).map_err(|error| problem(&error))?;
        let past = past.ok_or_else(|| format!("there is no run {id}"))?;
        let version = Version::read(store, &past.project).map_err(|error| problem(&error))?;
        let version = version.ok_or_else(|| {
            format!("what the project was in run {id} is not in the history any more")
        })?;
        let steps = ledger.past_steps(id).map_err(|error| problem(&error))?;
        let mut opened = version.open(store, folder)?;
        if let Ok(project) = &mut opened.project {
            // Otherwise nobody would hear that it wants a database.
            use_logins(project);
        }
        Ok(Self {
            past,
            steps,
            version,
            opened,
        })
    }

    /// Nothing if it had mistakes. Then nothing ran, but the user brought back another one.
    pub fn project(&self) -> Option<&Project> {
        self.opened.project.as_ref().ok()
    }

    /// Its steps as they ran, and not by their names.
    pub fn in_order(&self) -> impl Iterator<Item = &PastStep> {
        let nodes = self
            .project()
            .into_iter()
            .flat_map(|project| &project.nodes);
        let known = nodes.filter_map(|node| self.steps.iter().find(|step| step.node == node.name));
        let others = self.steps.iter().filter(|_| self.project().is_none());
        known.chain(others)
    }

    /// What of it is still there.
    pub fn results(&self, store: &Store) -> Results {
        let Some(project) = self.project() else {
            return Results::new();
        };
        let steps = self.steps.iter().filter_map(|step| {
            let saved = past::saved(store, step, Some(project)).ok()??;
            Some((step.node.clone(), saved.results))
        });
        steps.collect()
    }

    /// Every file that people write themselves, with its text.
    pub fn texts(&self, store: &Store) -> Result<Texts, String> {
        let files = self.version.files().keys().filter(|file| is_shown(file));
        let text = |file: &String| Ok((file.clone(), self.version.text(store, file)?));
        files.map(text).collect()
    }
}

pub type Texts = BTreeMap<String, Vec<u8>>;

/// The same of the project as it is now. While it has mistakes, only those that `like` has.
pub fn texts_now(folder: &Path, now: Option<&Project>, like: &Texts) -> Texts {
    if let Some(texts) = now.and_then(|project| history::now(project).ok()) {
        let files = texts.files.into_iter();
        return files.filter(|(file, _)| is_shown(file)).collect();
    }
    // Somebody can have made up the names, and nobody was asked about what is behind them.
    let files = like
        .keys()
        .filter(|file| !history::leads_away(folder, file));
    let files = files.filter_map(|file| Some((file.clone(), fs::read(folder.join(file)).ok()?)));
    files.collect()
}

/// Where the cards are is no text that somebody wrote.
pub fn is_shown(file: &str) -> bool {
    !file.starts_with(&format!("{LAYOUT}/"))
}

/// A file that is different in two runs. Nothing on the side where it is not.
pub struct Changed {
    pub file: String,
    pub before: Option<Vec<u8>>,
    pub now: Option<Vec<u8>>,
}

pub fn changed(mut before: Texts, mut now: Texts) -> Vec<Changed> {
    let files: BTreeSet<String> = before.keys().chain(now.keys()).cloned().collect();
    let files = files.into_iter().map(|file| Changed {
        before: before.remove(&file),
        now: now.remove(&file),
        file,
    });
    files.filter(|file| file.before != file.now).collect()
}

/// The lines of a file. Nothing if it is not text.
pub fn lines(text: Option<&[u8]>) -> Option<Vec<String>> {
    let text = std::str::from_utf8(text.unwrap_or_default()).ok()?;
    let lines = text
        .lines()
        .map(|line| visible_line(&line.replace('\t', "    ")));
    Some(lines.collect())
}

/// Two tables with a single value each.
pub fn two_values(compared: &Compared) -> Option<(String, String)> {
    let Compared::Table(table) = compared else {
        return None;
    };
    let is_single = table.rows.before == 1
        && table.rows.now == 1
        && table.key.is_empty()
        && table.columns.len() == 1
        && table.columns_gone.is_empty()
        && table.columns_new.is_empty()
        && table.others.is_empty();
    if !is_single {
        return None;
    }
    let one = |values: &Option<Vec<Option<String>>>| {
        let value = values.as_ref()?.first()?;
        Some(value.clone().unwrap_or_else(|| "NULL".to_owned()))
    };
    let before = table
        .examples
        .iter()
        .find_map(|example| one(&example.before))?;
    let now = table
        .examples
        .iter()
        .find_map(|example| one(&example.now))?;
    Some((before, now))
}

/// What a run would do after an old version came back.
pub enum Fits {
    /// So many results are still there, and these steps would run.
    Known(usize, Vec<String>),
    /// The user has not allowed what it does.
    Asks,
    Unknown,
}

/// `folder` is that of the project, whose data `old` has.
pub fn fits(old: &Project, folder: &Path, store: &Store, engine: &Duck) -> Fits {
    let approved = match ask::of_copy(old, folder) {
        Ok(Some(approved)) => approved,
        Ok(None) => return Fits::Asks,
        Err(_) => return Fits::Unknown,
    };
    let data = Data::look(old, store, engine, &approved, &AtomicBool::new(false));
    let standings = Ledger::open(store).ok();
    let standings = standings.and_then(|ledger| status::all(old, &data, store, &ledger).ok());
    let Some(standings) = standings else {
        return Fits::Unknown;
    };
    let is_there = |standing: &Standing| matches!(standing, Standing::UpToDate(..));
    let there = standings.iter().filter(|(_, standing)| is_there(standing));
    let there = there.count();
    let runs = standings.into_iter().filter(|(_, standing)| {
        matches!(
            standing,
            Standing::WouldRun(_)
                | Standing::MayRun(..)
                | Standing::IfSaid(..)
                | Standing::Cannot(_)
        )
    });
    Fits::Known(there, runs.map(|(step, _)| step).collect())
}

impl Fits {
    pub fn in_words(&self) -> String {
        match self {
            Self::Known(0, _) => "No saved result fits any more, so all steps run again".to_owned(),
            Self::Known(there, runs) => {
                let verb = if *there == 1 { "fits" } else { "fit" };
                let fits = format!("{} {verb} again", count(*there, "saved result"));
                let steps: Vec<&str> = runs.iter().map(|step| &step[..]).collect();
                match steps.len() {
                    0 => format!("{fits}, so nothing has to run"),
                    1 => format!("{fits}. Only {} would run", steps[0]),
                    _ => format!("{fits}. These steps would run: {}", listed(&steps)),
                }
            }
            Self::Asks => {
                "It does things that you have not allowed, so it asks before it runs".to_owned()
            }
            Self::Unknown => "Whether its results still fit could not be found out".to_owned(),
        }
    }
}
