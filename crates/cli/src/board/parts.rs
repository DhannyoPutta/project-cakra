//! Reads one part of a step for the board: rows, text, a file, the code, what it printed and
//! why it would run. Never more at once than a screen can use, however large it is.

use std::any::Any;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::http::StatusCode;
use cakrawala_engine::approval::{is_unseen, visible};
use cakrawala_engine::command::Type;
use cakrawala_engine::complexity::Grade;
use cakrawala_engine::duck::{
    Drawing, Drawn, Duck, Form, Listing, Showing, Sift, Spreading, Start, Wanted, Writing,
};
use cakrawala_engine::edit;
use cakrawala_engine::history::LAYOUT;
use cakrawala_engine::images::{self, Place};
use cakrawala_engine::parts::{self as library, Figure, Show, look};
use cakrawala_engine::project::{Kind, Node, Project, quoted};
use cakrawala_engine::run::{Failure, JobInput, Source, Step, Why};
use cakrawala_engine::shown;
use cakrawala_engine::store::{Draft, SavedResult, Store};
use cakrawala_engine::views::Way;
use console::strip_ansi_codes;
use serde::Deserialize;
use serde_json::{Value, json};

use super::calls::No;
use super::session::{Session, conflict, lock};
use super::state::{Seen, shows};
use crate::show::{harmless, plain};
use crate::{preflight, status};

/// Why nobody can change code of an earlier run.
const THEN: &str = "This is the code of an earlier run";

/// Why the rows of a data node are not shown in one.
const OTHER_DATA: &str = "The history keeps no data, and this data may have changed since that run";

/// How many rows come at once.
const ROWS: usize = 100;
const MOST_ROWS: usize = 1000;

/// The longest value in a table, in characters.
const LONGEST_VALUE: usize = 200;

/// So many different values of a column are a list to choose from.
const MOST_VALUES: usize = 50;

/// How much of a table is copied: so many rows, and no more than so many bytes. All of it goes
/// through the memory of the program that asks, of the system and of the one that it is pasted in.
const MOST_COPIED: usize = 100_000;
const LONGEST_COPY: usize = 8 * 1024 * 1024;

/// The longest text, in bytes. Of what a step printed, the end comes, because the reason
/// for a failure is there.
const LONGEST_TEXT: u64 = 256 * 1024;

/// The longest value on a card.
const ON_A_CARD: usize = 60;

/// What the project file says about a step, also while it has mistakes.
pub fn section(session: &Session, step: &str) -> Result<Value, No> {
    let section = edit::section(&session.folder, step).map_err(trouble)?;
    let text = shown_code(&section.text);
    Ok(json!({ "file": section.file, "line": section.line, "text": text }))
}

/// The endings of files that are mostly data.
const DATA: &[&str] = &[
    "csv", "tsv", "parquet", "json", "jsonl", "ndjson", "xlsx", "xls", "txt", "xml", "db",
    "sqlite", "duckdb",
];

/// So many are offered, out of so many looked at. Any other can be typed.
const MOST_FILES: usize = 200;
const MOST_LOOKED_AT: usize = 5_000;

/// The files of the project that can be data, from its folder on. Only names are read, and no
/// link is followed.
pub fn data_files(project: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = VecDeque::from([(project.to_owned(), String::new())]);
    let mut looked_at = 0;
    while let Some((folder, start)) = open.pop_front() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            looked_at += 1;
            if looked_at > MOST_LOOKED_AT {
                break;
            }
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
                continue;
            };
            if name.starts_with('.') || name == LAYOUT || name == "node_modules" {
                continue;
            }
            let ending = name
                .rsplit_once('.')
                .map(|(_, ending)| ending.to_lowercase());
            let path = format!("{start}{name}");
            if kind.is_dir() {
                open.push_back((entry.path(), path + "/"));
            } else if kind.is_file()
                && ending.is_some_and(|ending| DATA.contains(&&ending[..]))
                // It could not be written as it looks.
                && visible(&path) == path
            {
                found.push(path);
            }
        }
    }
    found.sort_by_key(|path| (path.matches('/').count(), path.clone()));
    found.truncate(MOST_FILES);
    found
}

pub fn no_step(step: &str) -> No {
    let message = format!("there is no step `{}`", visible(step));
    No(StatusCode::NOT_FOUND, "no_step", message)
}

pub fn no_result(message: impl Into<String>) -> No {
    No(StatusCode::NOT_FOUND, "no_result", message.into())
}

pub(super) fn trouble(message: impl Into<String>) -> No {
    conflict("trouble", plain(&message.into()))
}

/// The word for a failure that says nothing about what was asked.
pub const NO_ENGINE: &str = "no_engine";

/// Why the engine gave no answer.
pub(super) fn failed(failure: Failure) -> No {
    let word = match failure.why {
        Why::Engine => NO_ENGINE,
        _ => "trouble",
    };
    conflict(word, plain(&failure.message))
}

/// What of the project somebody looks at, and what reads it.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub folder: &'a Path,
    pub engine: &'a Duck,
    /// Ends what is read.
    pub stop: &'a AtomicBool,
    pub of: Of<'a>,
}

#[derive(Clone, Copy)]
pub enum Of<'a> {
    /// How it is now, also after the last look.
    Now(&'a Session),
    /// How it was in an earlier run.
    Past(&'a Arc<Seen>),
    /// One look, for whoever has no board.
    Look(&'a Arc<Seen>),
}

impl<'a> Scene<'a> {
    pub fn new(session: &'a Session, past: Option<&'a Arc<Seen>>) -> Self {
        Self {
            folder: &session.folder,
            engine: &session.engine,
            stop: &session.is_over,
            of: past.map_or(Of::Now(session), Of::Past),
        }
    }

    pub fn seen(&self) -> Option<Arc<Seen>> {
        match self.of {
            Of::Now(session) => session.seen(),
            Of::Past(seen) | Of::Look(seen) => Some(Arc::clone(seen)),
        }
    }

    pub fn results(&self, step: &str) -> BTreeMap<String, SavedResult> {
        let seen = match self.of {
            Of::Now(session) => return session.results(step),
            Of::Past(seen) | Of::Look(seen) => seen,
        };
        let results = seen.results.get(step).or_else(|| seen.older.get(step));
        results.cloned().unwrap_or_default()
    }

    fn is_past(&self) -> bool {
        matches!(self.of, Of::Past(_))
    }

    /// The step as it was seen last.
    fn find(&self, step: &str) -> Result<Arc<Seen>, No> {
        let seen = self.seen().filter(|seen| node(seen, step).is_some());
        seen.ok_or_else(|| no_step(step))
    }
}

/// The same for what only the project of now has.
fn find(session: &Session, step: &str) -> Result<Arc<Seen>, No> {
    Scene::new(session, None).find(step)
}

fn node<'a>(seen: &'a Seen, step: &str) -> Option<(&'a Project, &'a Node)> {
    let project = seen.project.as_ref()?;
    let node = project.nodes.iter().find(|node| node.name == step)?;
    Some((project, node))
}

/// The result with this name, or the only one of its kind.
fn result(
    scene: Scene<'_>,
    step: &str,
    name: Option<&str>,
    fits: impl Fn(&Type) -> bool,
) -> Result<SavedResult, No> {
    let seen = scene.find(step)?;
    let gives = node(&seen, step).map(|(project, node)| &project.outputs[&node.name]);
    let gives = gives.into_iter().flatten();
    let mut names = gives.filter(|(own, kind)| match name {
        Some(name) => *own == name,
        None => fits(kind),
    });
    let which = match (names.next(), names.next()) {
        (Some((only, _)), None) => only,
        (None, _) => return Err(no_result("this step has no such result")),
        (Some(_), Some(_)) => {
            let message = "this step has several results; name one".to_owned();
            return Err(No(StatusCode::BAD_REQUEST, "which_one", message));
        }
    };
    let found = scene.results(step).remove(which);
    found.ok_or_else(|| no_result("this step has no result yet"))
}

pub fn rows(
    scene: Scene<'_>,
    step: &str,
    name: Option<&str>,
    from: usize,
    most: Option<usize>,
) -> Result<Value, No> {
    let store = Store::new(scene.folder);
    // Nothing may be deleted while it is read. Data is not ours.
    let _in_use = (!scene.results(step).is_empty()).then(|| store.in_use());
    let table = table_of(scene, step, name)?;
    let page = (from, most);
    rows_of(scene.engine, table, page, Sift::default(), scene.stop)
}

/// Which rows of a table somebody wants to see, and in which order.
#[derive(Deserialize)]
pub struct Sifting {
    result: Option<String>,
    #[serde(default)]
    from: usize,
    most: Option<usize>,
    /// The number of an earlier run.
    pub past: Option<i64>,
    sift: Sift,
    /// Whether the user knows how much there is to read. If not, and it is a lot, this only
    /// says so.
    #[serde(default)]
    knows: bool,
}

pub fn sifted(
    scene: Scene<'_>,
    step: &str,
    wanted: Sifting,
    stop: &AtomicBool,
) -> Result<Value, No> {
    let store = Store::new(scene.folder);
    let _in_use = (!scene.results(step).is_empty()).then(|| store.in_use());
    let table = table_of(scene, step, wanted.result.as_deref())?;
    if !wanted.knows
        && let Some(asks) = asks_before(scene.engine, &table, stop)
    {
        return Ok(json!({ "asks": asks }));
    }
    let page = (wanted.from, wanted.most);
    rows_of(scene.engine, table, page, wanted.sift, stop)
}

/// A column whose values somebody wants to choose from.
#[derive(Deserialize)]
pub struct Column {
    result: Option<String>,
    column: String,
    pub past: Option<i64>,
    #[serde(default)]
    knows: bool,
}

pub fn values(
    scene: Scene<'_>,
    step: &str,
    wanted: Column,
    stop: &AtomicBool,
) -> Result<Value, No> {
    let store = Store::new(scene.folder);
    let _in_use = (!scene.results(step).is_empty()).then(|| store.in_use());
    let table = table_of(scene, step, wanted.result.as_deref())?;
    if !wanted.knows
        && let Some(asks) = asks_before(scene.engine, &table, stop)
    {
        return Ok(json!({ "asks": asks }));
    }
    let listing = Listing {
        source: table,
        column: wanted.column,
        most: MOST_VALUES,
        characters: LONGEST_VALUE,
    };
    let listed = scene.engine.list(listing, stop);
    let listed = listed.map_err(failed)?;
    Ok(json!({ "values": listed }))
}

/// The table whose columns somebody wants to know.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfTable {
    result: Option<String>,
    pub past: Option<i64>,
    #[serde(default)]
    knows: bool,
}

/// What all columns of a table are like.
pub fn spread(
    scene: Scene<'_>,
    step: &str,
    wanted: OfTable,
    stop: &AtomicBool,
) -> Result<Value, No> {
    let store = Store::new(scene.folder);
    let _in_use = (!scene.results(step).is_empty()).then(|| store.in_use());
    let source = table_of(scene, step, wanted.result.as_deref())?;
    if !wanted.knows
        && let Some(asks) = asks_before(scene.engine, &source, stop)
    {
        return Ok(json!({ "asks": asks }));
    }
    let spread = scene.engine.spread(Spreading { source }, stop);
    Ok(json!(spread.map_err(failed)?))
}

/// A table that somebody wants as text, with its order and filters.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Taking {
    result: Option<String>,
    /// The number of an earlier run.
    pub past: Option<i64>,
    sift: Sift,
    #[serde(default)]
    knows: bool,
}

/// What comes of a table that is written out.
pub enum Piece {
    Text(String),
    /// It is a lot to read, and nobody said yes yet.
    Asks(Value),
}

/// The start of a table with tabs, to paste it somewhere else.
pub fn copied(
    scene: Scene<'_>,
    step: &str,
    wanted: Taking,
    stop: &AtomicBool,
) -> Result<Value, No> {
    let (mut text, mut asks) = (String::new(), None);
    let most = Some((MOST_COPIED, LONGEST_COPY));
    let form = (Form::Tabs, most);
    let mut tell = |piece| match piece {
        Piece::Text(more) => text += &more,
        Piece::Asks(value) => asks = Some(value),
    };
    let written = taken(scene, step, wanted, form, stop, &mut tell)?;
    Ok(match asks {
        Some(asks) => json!({ "asks": asks }),
        None => json!({ "text": text, "rows": written.0, "has_more": written.1 }),
    })
}

/// All rows of a table as a file of text, piece by piece.
pub fn csv(
    scene: Scene<'_>,
    step: &str,
    wanted: Taking,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(Piece),
) -> Result<(), No> {
    taken(scene, step, wanted, (Form::Csv, None), stop, tell).map(|_| ())
}

/// Gives how many rows there were, and whether there are more.
fn taken(
    scene: Scene<'_>,
    step: &str,
    wanted: Taking,
    (form, most): (Form, Option<(usize, usize)>),
    stop: &AtomicBool,
    tell: &mut dyn FnMut(Piece),
) -> Result<(u64, bool), No> {
    let store = Store::new(scene.folder);
    let _in_use = (!scene.results(step).is_empty()).then(|| store.in_use());
    let source = table_of(scene, step, wanted.result.as_deref())?;
    // The start of a table is there at once.
    let is_all = most.is_none() || !wanted.sift.is_empty();
    if is_all
        && !wanted.knows
        && let Some(asks) = asks_before(scene.engine, &source, stop)
    {
        tell(Piece::Asks(asks));
        return Ok((0, false));
    }
    // Sorting can need more than the memory. It is deleted at the end, whatever happens, and not
    // before, because the store is in use. Most tables fit without it, so it can be missing.
    let is_sorted = wanted.sift.sort.is_some();
    let _in_use = is_sorted.then(|| store.in_use());
    let draft = is_sorted.then(|| store.draft().ok()).flatten();
    let writing = Writing {
        source,
        sift: wanted.sift,
        form,
        most,
        spill: draft.as_ref().map(Draft::spill),
    };
    let mut part = |text| tell(Piece::Text(text));
    let written = scene.engine.write(writing, stop, &mut part);
    let written = written.map_err(failed)?;
    Ok((written.rows, written.has_more))
}

/// How heavy it is to read all of a table and sort it, unless that is light.
pub(super) fn asks_before(engine: &Duck, table: &Source, stop: &AtomicBool) -> Option<Value> {
    let input = JobInput {
        name: "t".to_owned(),
        source: table.clone(),
    };
    let step = Step {
        name: "all".to_owned(),
        sql: "SELECT * FROM t ORDER BY 1".to_owned(),
        inputs: vec![input],
        is_saved: false,
    };
    let weighed = engine.weigh_and_describe(&[step], stop).remove(0);
    match weighed {
        Ok(weighed) if weighed.work.amount().grade() == Grade::Light => None,
        Ok(weighed) => Some(json!({
            "words": preflight::grade_of_work(&weighed.work),
            "grade": weighed.work.amount().grade().to_string(),
            "work": preflight::go_through(&weighed.work),
        })),
        Err(_) => Some(json!({ "words": "unknown", "grade": null, "work": null })),
    }
}

pub fn table_of(scene: Scene<'_>, step: &str, name: Option<&str>) -> Result<Source, No> {
    let (at, inside) = (shown::table_at, shown::table_in);
    place_of(scene, step, name, Type::is_table, at, inside)
}

fn images_of(scene: Scene<'_>, step: &str, name: Option<&str>) -> Result<Place, No> {
    let (at, inside) = (shown::files_at, shown::images_in);
    place_of(scene, step, name, images::fits, at, inside)
}

/// Finds data with `at`, if one may look at it, and what a step gave with `inside`.
pub(super) fn place_of<T>(
    scene: Scene<'_>,
    step: &str,
    name: Option<&str>,
    fits: impl Fn(&Type) -> bool,
    at: impl Fn(&Project, &str) -> Result<T, String>,
    inside: impl Fn(&SavedResult) -> Result<T, String>,
) -> Result<T, No> {
    let seen = scene.find(step)?;
    match node(&seen, step) {
        Some((project, node)) if let Kind::Data(location) = &node.kind => {
            if !seen.may_show(step) {
                return Err(match scene.is_past() {
                    true => no_result(OTHER_DATA),
                    false => asks_first(),
                });
            }
            at(project, location).map_err(no_result)
        }
        _ => inside(&result(scene, step, name, fits)?).map_err(no_result),
    }
}

/// Which layer of a chart to read from a table.
#[derive(Deserialize)]
pub struct Layer {
    pub result: Option<String>,
    pub way: Way,
    pub across: String,
    pub column: String,
    /// The upper one of a band.
    pub upper: Option<String>,
    /// The number of an earlier run.
    pub past: Option<i64>,
}

pub fn drawn(scene: Scene<'_>, step: &str, layer: Layer) -> Result<Drawn, No> {
    let Layer {
        result,
        way,
        across,
        column,
        upper,
        past: _,
    } = layer;
    if (way == Way::Band) != upper.is_some() {
        let message = "only a band has two columns".to_owned();
        return Err(No(StatusCode::BAD_REQUEST, "bad_question", message));
    }
    let store = Store::new(scene.folder);
    let _in_use = (!scene.results(step).is_empty()).then(|| store.in_use());
    let drawing = Drawing {
        source: table_of(scene, step, result.as_deref())?,
        called: match result {
            Some(result) => format!("{step}.{result}"),
            None => step.to_owned(),
        },
        way,
        across,
        columns: [Some(column), upper].into_iter().flatten().collect(),
    };
    let drawn = scene.engine.draw(drawing, scene.stop);
    drawn.map_err(failed)
}

/// A ready-made part (`crates/engine/src/parts.rs`) with its settings.
#[derive(Deserialize)]
pub struct Part {
    pub show: Show,
    /// The number of an earlier run.
    pub past: Option<i64>,
}

/// All ready-made parts with their settings, for the form that makes a card.
pub fn list() -> Value {
    let all = library::ALL.iter().map(|part| {
        json!({
            "name": part.name,
            "title": part.title,
            "group": part.group.title(),
            "about": part.about,
            "settings": part.settings,
        })
    });
    all.collect()
}

/// One point of it, by its two numbers.
#[derive(Deserialize)]
pub struct Point {
    show: Show,
    at: (f64, f64),
    /// The number of an earlier run.
    pub past: Option<i64>,
}

pub fn figure(scene: Scene<'_>, show: Show, stop: &AtomicBool) -> Result<Figure, No> {
    of_part(scene, show, |duck, showing| duck.show(showing, stop))
}

pub fn row(scene: Scene<'_>, wanted: Point, stop: &AtomicBool) -> Result<Value, No> {
    let ask = |duck: &Duck, showing| duck.row_of(showing, wanted.at, stop);
    of_part(scene, wanted.show, ask).map(|row| json!(row))
}

/// Finds the tables and images of a part, and asks something about it while nothing may delete them.
fn of_part<T>(
    scene: Scene<'_>,
    show: Show,
    ask: impl FnOnce(&Duck, Showing) -> Result<T, Failure>,
) -> Result<T, No> {
    if let Err(message) = show.check() {
        return Err(No(StatusCode::BAD_REQUEST, "bad_question", plain(&message)));
    }
    let store = Store::new(scene.folder);
    let steps = || show.results().map(|(_, name)| step_of(name));
    let _in_use = steps()
        .any(|(step, _)| !scene.results(step).is_empty())
        .then(|| store.in_use());
    let (mut tables, mut images) = (Vec::new(), Vec::new());
    for (_, name) in show.tables() {
        let (step, result) = step_of(name);
        tables.push((name.to_owned(), table_of(scene, step, result)?));
    }
    for (_, name) in show.images() {
        let (step, result) = step_of(name);
        images.push((name.to_owned(), images_of(scene, step, result)?));
    }
    let wanted = Showing {
        show,
        tables,
        images,
    };
    ask(scene.engine, wanted).map_err(failed)
}

/// A step, or one of its results, such as `forecast.cups`.
pub fn step_of(name: &str) -> (&str, Option<&str>) {
    match name.split_once('.') {
        Some((step, result)) => (step, Some(result)),
        None => (name, None),
    }
}

/// Some rows of a table. Nothing may delete it meanwhile.
pub fn rows_of(
    engine: &Duck,
    source: Source,
    (from, most): (usize, Option<usize>),
    sift: Sift,
    stop: &AtomicBool,
) -> Result<Value, No> {
    let wanted = Wanted {
        source,
        columns: Vec::new(),
        skip: from,
        rows: most.unwrap_or(ROWS).clamp(1, MOST_ROWS),
        counts: true,
        characters: LONGEST_VALUE,
        sift,
    };
    let start = engine.peek(wanted, stop);
    let start = start.map_err(failed)?;
    let columns = start.columns.iter();
    let columns = columns.map(|(name, kind)| json!({ "name": name, "type": kind }));
    let rows = start.rows.into_iter().map(|row| {
        let cells = row.into_iter();
        let cells = cells.map(|cell| cell.map(|cell| cut(&cell, LONGEST_VALUE)));
        cells.collect::<Vec<_>>()
    });
    Ok(json!({
        "columns": columns.collect::<Vec<_>>(),
        "more_columns": start.more_columns,
        "from": from,
        "rows": rows.collect::<Vec<_>>(),
        "has_more": start.has_more,
        "all_rows": start.all_rows,
        "fits": start.fits,
    }))
}

/// The first characters, with a sign if there are more.
fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// One end of a file as text. Also says whether there is more.
fn read_part(file: &mut File, is_end: bool) -> io::Result<Option<(String, bool)>> {
    let length = file.metadata()?.len();
    if is_end {
        file.seek(SeekFrom::Start(length.saturating_sub(LONGEST_TEXT)))?;
    }
    let mut bytes = Vec::new();
    file.take(LONGEST_TEXT).read_to_end(&mut bytes)?;
    if bytes.contains(&0) {
        return Ok(None);
    }
    // A character can be cut in two at the end.
    let text = String::from_utf8_lossy(&bytes);
    Ok(Some((shown_text(&text), length > LONGEST_TEXT)))
}

/// Without colours and without what a terminal would obey.
pub fn shown_text(text: &str) -> String {
    strip_ansi_codes(&harmless(text)).into_owned()
}

/// Also with anything that nobody can see written out. Code is read here before the yes, so
/// it has to be what it looks like.
fn shown_code(text: &str) -> String {
    let mut shown = String::new();
    for c in shown_text(text).chars() {
        match c {
            '\n' | '\t' => shown.push(c),
            c if is_unseen(c) => shown.extend(c.escape_unicode()),
            c => shown.push(c),
        }
    }
    shown
}

pub fn text(scene: Scene<'_>, step: &str, name: Option<&str>) -> Result<Value, No> {
    let result = result(scene, step, name, |kind| shows(kind) == "text")?;
    if result.kind == Type::Folder {
        return Err(no_result("this result is a folder"));
    }
    let read = File::open(&result.path).and_then(|mut file| read_part(&mut file, false));
    let read = read.map_err(|error| trouble(error.to_string()))?;
    let Some((mut text, has_more)) = read else {
        let message = "this result is not text".to_owned();
        return Err(No(StatusCode::UNSUPPORTED_MEDIA_TYPE, "not_text", message));
    };
    if matches!(result.kind, Type::Value | Type::Choice) {
        text.truncate(text.trim_end().len());
    }
    Ok(json!({ "text": text, "has_more": has_more }))
}

/// How a chart looks, as a step says it. It is only data, and the page gets nothing that is not
/// in the list of what can be set.
pub fn look(scene: Scene<'_>, step: &str, name: Option<&str>) -> Result<Value, No> {
    let is_json = |kind: &Type| matches!(kind, Type::File(ending) if ending == "json");
    let result = result(scene, step, name, is_json)?;
    if !is_json(&result.kind) {
        return Err(no_result("this result is no JSON"));
    }
    let mut text = String::new();
    let read = File::open(&result.path)
        .and_then(|file| file.take(look::LONGEST + 1).read_to_string(&mut text));
    read.map_err(|error| trouble(error.to_string()))?;
    let own = |why: String| trouble(format!("`{}` {why}", visible(step)));
    if text.len() as u64 > look::LONGEST {
        return Err(own("is too long to say how a chart looks".to_owned()));
    }
    look::read(&text).map(Value::Object).map_err(own)
}

/// A result as a file.
pub struct Found {
    pub path: PathBuf,
    pub kind: Type,
    /// What has to live until the file is open, because its end deletes the file.
    pub keep: Option<Arc<dyn Any + Send + Sync>>,
}

pub fn file(scene: Scene<'_>, step: &str, name: Option<&str>) -> Result<Found, No> {
    let is_file = |kind: &Type| matches!(shows(kind), "picture" | "page" | "file");
    let SavedResult { path, kind, .. } = result(scene, step, name, is_file)?;
    // A table of ours is no file that others can read.
    match kind {
        Type::Folder | Type::Table => Err(no_result("this result is no file")),
        kind => Ok(Found {
            path,
            kind,
            keep: None,
        }),
    }
}

/// One image of a result. Only one of our list of images gets out, whatever `name` says, and only
/// if it is an image by what is in it.
pub fn image(
    scene: Scene<'_>,
    step: &str,
    result: Option<&str>,
    name: Option<&str>,
) -> Result<Found, No> {
    let found = match (images_of(scene, step, result)?, name) {
        (Place::Folder(folder), Some(name)) => images::find(&folder, name),
        (Place::Alone(path), None) => images::only(&path, step),
        (Place::Folder(_), None) => Err("this result has several images; name one".to_owned()),
        (Place::Alone(_), Some(_)) => Err("this result is only one image".to_owned()),
    };
    let (path, kind) = found.map_err(no_result)?;
    Ok(Found {
        path,
        kind: Type::File(kind.to_owned()),
        keep: None,
    })
}

/// Why nothing is known about earlier runs.
fn not_compared(seen: &Seen) -> No {
    if seen.question.is_some() {
        return asks_first();
    }
    trouble("the earlier results could not be read".to_owned())
}

fn asks_first() -> No {
    conflict("asks_first", "Allow this project first.")
}

/// The code of a step, with its `version` if it can be changed here, or `why` not. `run` is how
/// a program is started. A project with mistakes has it too, or nobody could correct them.
pub fn code(scene: Scene<'_>, step: &str) -> Result<Value, No> {
    let seen = scene.seen();
    let node = seen.as_ref().and_then(|seen| node(seen, step));
    if let Some((_, node)) = node
        && let Kind::Data(_) = node.kind
    {
        return Err(no_result("this is data and has no code"));
    }
    let run = node.and_then(|(_, node)| match &node.kind {
        Kind::Command(command) if command.python.is_none() => {
            let words: Vec<String> = command.run.iter().map(|word| quoted(word)).collect();
            Some(shown_code(&words.join(" ")))
        }
        _ => None,
    });
    let own = match scene.is_past() {
        true => Err(THEN.to_owned()),
        false => edit::read_code(scene.folder, step),
    };
    let why = match own {
        Ok(edit::CodeText {
            file,
            text,
            version,
        }) => {
            return Ok(json!({
                "run": run, "file": visible(&file), "text": text, "version": version, "why": null,
            }));
        }
        Err(why) => why,
    };
    let (project, node) = node.ok_or_else(|| no_step(step))?;
    let text = match run {
        Some(_) => None,
        None => Some(shown::code(project, node).ok_or_else(|| {
            no_result(
                "its code is not shown, because it is hidden, outside the project or not text",
            )
        })?),
    };
    let text = text.map(|text| shown_code(&text));
    let file = shown::code_file(&node.kind).map(visible);
    Ok(json!({ "run": run, "file": file, "text": text, "version": null, "why": plain(&why) }))
}

/// `text` is nothing if there is nothing to read, and `instead` says why.
pub fn log(session: &Session, step: &str) -> Result<Value, No> {
    let seen = find(session, step)?;
    let (project, _) = node(&seen, step).ok_or_else(|| no_step(step))?;
    // What is in the folder of results then can be from anybody.
    if seen.standings.is_none() {
        return Err(not_compared(&seen));
    }
    let last = status::last(&session.folder, project, step).map_err(no_result)?;
    let Some(last) = last else {
        let instead = "It has not run yet";
        return Ok(json!({ "when": null, "text": null, "has_more": false, "instead": instead }));
    };
    let read = last
        .log
        .map(|mut log| read_part(&mut log, true))
        .transpose();
    let read = read.map_err(|error| trouble(error.to_string()))?;
    let (text, has_more, instead) = match read {
        Some(Some((text, has_more))) => (Some(text), has_more, None),
        Some(None) => (None, false, Some("What it printed is not text".to_owned())),
        None => (None, false, Some(last.instead)),
    };
    Ok(json!({ "when": last.when, "text": text, "has_more": has_more, "instead": instead }))
}

pub fn why(session: &Session, step: &str) -> Result<Value, No> {
    let seen = find(session, step)?;
    let (project, _) = node(&seen, step).ok_or_else(|| no_step(step))?;
    let standings = seen.standings.as_ref();
    let standings = standings.ok_or_else(|| not_compared(&seen))?;
    let standing = standings.iter().find(|(name, _)| name == step);
    let standing = standing.map(|(_, standing)| standing.clone());
    let standing = standing.ok_or_else(|| no_step(step))?;
    Ok(json!({ "text": status::because(project, step, standing) }))
}

/// What a card shows of files that were looked at before. A result never changes, so its
/// place says which one it is. Data has its size and time too.
pub type Glances = HashMap<String, Value>;

/// Which file it is.
fn id_of_data(source: &Source) -> Option<String> {
    let (Source::Csv(path) | Source::Parquet(path)) = source else {
        return None;
    };
    let file = std::fs::metadata(path).ok()?;
    let changed = file.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    Some(format!("{path} {} {changed:?}", file.len()))
}

/// The data nodes that may be looked at.
fn data(seen: &Seen) -> impl Iterator<Item = (&str, Source)> {
    let nodes = seen.project.iter();
    let nodes = nodes.flat_map(|project| project.nodes.iter().map(move |node| (project, node)));
    nodes.filter_map(|(project, node)| {
        let Kind::Data(location) = &node.kind else {
            return None;
        };
        if !seen.may_show(&node.name) {
            return None;
        }
        let source = shown::table_at(project, location).ok()?;
        Some((&node.name[..], source))
    })
}

/// Those of all steps, as far as they are known already.
pub fn known_glances(seen: &Seen, known: &Glances) -> HashMap<String, Value> {
    let of_data = data(seen).filter_map(|(name, source)| {
        let glance = known.get(&id_of_data(&source)?)?;
        Some((name.to_owned(), together([glance])))
    });
    let of_steps = seen.all_results().filter_map(|(name, results)| {
        let glances = results.iter();
        let glances = glances.filter(|(_, result)| has_glance(&result.kind));
        let glances = glances.map(|(name, result)| known.get(&id(name, result)));
        let glances = glances.collect::<Option<Vec<_>>>()?;
        Some((name.clone(), together(glances)))
    });
    of_data.chain(of_steps).collect()
}

/// Two results with the same content share a file.
fn id(name: &str, result: &SavedResult) -> String {
    format!("{name} {}", result.path.to_string_lossy())
}

fn has_glance(kind: &Type) -> bool {
    matches!(shows(kind), "rows" | "picture") || matches!(kind, Type::Value | Type::Choice)
}

/// Looks at what is not known yet. Returns whether there was anything. What could not be read
/// stays unknown, so the next look tries again.
pub fn glance_at_all(
    seen: &Seen,
    engine: &Duck,
    known: &Mutex<Glances>,
    stop: &AtomicBool,
) -> bool {
    let mut is_new = false;
    for (_, source) in data(seen) {
        let Some(id) = id_of_data(&source) else {
            continue;
        };
        // Not held while DuckDB works.
        let is_known = lock(known).contains_key(&id);
        if !is_known && let Some(glance) = table("output", source, engine, stop) {
            lock(known).insert(id, glance);
            is_new = true;
        }
    }
    for (_, results) in seen.all_results() {
        let mut shown = results
            .iter()
            .filter(|(_, result)| has_glance(&result.kind));
        if !shown.all(|(name, result)| lock(known).contains_key(&id(name, result))) {
            glance(results, engine, known, stop);
            is_new = true;
        }
    }
    is_new
}

/// What a card shows of a step: the number of rows, a single value, or that there is a
/// picture.
pub fn glance(
    results: &BTreeMap<String, SavedResult>,
    engine: &Duck,
    known: &Mutex<Glances>,
    stop: &AtomicBool,
) -> Value {
    let mut glances = Vec::new();
    for (name, result) in results
        .iter()
        .filter(|(_, result)| has_glance(&result.kind))
    {
        glances.extend(glance_at(name, result, engine, known, stop));
    }
    together(&glances)
}

/// The same for one result: `rows`, and `look` with a `value`. Nothing if it could not be
/// read.
pub fn glance_at(
    name: &str,
    result: &SavedResult,
    engine: &Duck,
    known: &Mutex<Glances>,
    stop: &AtomicBool,
) -> Option<Value> {
    if !has_glance(&result.kind) {
        return None;
    }
    let id = id(name, result);
    let before = lock(known).get(&id).cloned();
    before.or_else(|| {
        let glance = look_at(name, result, engine, stop)?;
        lock(known).insert(id, glance.clone());
        Some(glance)
    })
}

/// Whether nobody has to wait for that.
pub fn is_known(name: &str, result: &SavedResult, known: &Mutex<Glances>) -> bool {
    !has_glance(&result.kind) || lock(known).contains_key(&id(name, result))
}

fn together<'a>(glances: impl IntoIterator<Item = &'a Value>) -> Value {
    let mut rows = Value::Null;
    let mut looks = Vec::new();
    for glance in glances {
        if rows.is_null() {
            rows = glance["rows"].clone();
        }
        looks.extend(glance.get("look").cloned());
    }
    json!({ "rows": rows, "looks": looks })
}

/// Nothing if it could not be read.
fn look_at(name: &str, result: &SavedResult, engine: &Duck, stop: &AtomicBool) -> Option<Value> {
    Some(match &result.kind {
        Type::Value | Type::Choice => {
            let text = File::open(&result.path).and_then(|file| {
                let mut text = Vec::new();
                file.take(1024).read_to_end(&mut text).map(|_| text)
            });
            let text = String::from_utf8_lossy(&text.ok()?).into_owned();
            let value = cut(shown_text(&text).trim_end(), ON_A_CARD);
            json!({ "look": { "result": name, "value": value } })
        }
        Type::File(ending) if shows(&result.kind) == "picture" => {
            json!({ "look": { "result": name, "picture": ending } })
        }
        _ => return table(name, shown::table_in(result).ok()?, engine, stop),
    })
}

/// A table with one row and one column is a single value. Nothing if it could not be read.
pub fn table(name: &str, source: Source, engine: &Duck, stop: &AtomicBool) -> Option<Value> {
    let wanted = Wanted {
        source,
        columns: Vec::new(),
        skip: 0,
        rows: 1,
        counts: true,
        characters: ON_A_CARD,
        sift: Sift::default(),
    };
    let Start {
        columns,
        rows,
        all_rows,
        ..
    } = engine.peek(wanted, stop).ok()?;
    Some(
        match (all_rows, &columns[..], rows.first().map(Vec::as_slice)) {
            (Some(1), [(_, kind)], Some([value])) => json!({
                "rows": 1,
                "look": {
                    "result": name,
                    "value": value.as_ref().map(|value| cut(value, ON_A_CARD)),
                    "type": kind,
                },
            }),
            _ => json!({ "rows": all_rows }),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Some signs that nobody sees belong to what one does see, such as a family in an emoji.
    #[test]
    fn a_result_keeps_its_signs_and_only_code_has_them_written_out() {
        let text = "\u{1b}[31m1\u{a0}000\u{1b}[0m \u{1f468}\u{200d}\u{1f469}\n";
        assert_eq!(shown_text(text), "1\u{a0}000 \u{1f468}\u{200d}\u{1f469}\n");
        let code = shown_code(text);
        assert_eq!(code, "1\\u{a0}000 \u{1f468}\\u{200d}\u{1f469}\n");
    }

    /// DuckDB can fail for a moment, for example when a heavy step needs all the memory.
    #[test]
    fn a_card_that_could_not_be_filled_is_tried_again() {
        let folder = tempfile::tempdir().expect("folder");
        let project = "[project]\nname = \"p\"\nformat = 1\n[nodes.a]\ndata = \"a.csv\"\n";
        std::fs::write(folder.path().join("cakrawala.toml"), project).expect("write");
        std::fs::write(folder.path().join("a.csv"), "n\n1\n2\n").expect("write");
        // There is no such program, so nothing can be read.
        let engine = Duck::new(folder.path().join("nothing"));
        let stop = AtomicBool::new(false);
        let seen = Seen::new(folder.path(), &engine, &stop);
        assert_eq!(data(&seen).count(), 1);
        let known = Mutex::default();
        assert!(!glance_at_all(&seen, &engine, &known, &stop));
        assert!(lock(&known).is_empty());
    }
}
