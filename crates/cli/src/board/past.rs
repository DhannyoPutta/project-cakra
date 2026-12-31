//! The earlier runs of a project for the page: the list, one of them as the project was then,
//! two of them next to each other, and bringing one back.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use axum::http::StatusCode;
use cakrawala_engine::approval::{visible, visible_line};
use cakrawala_engine::history::Version;
use cakrawala_engine::ledger::{How, Ledger, Past, PastStep};
use cakrawala_engine::limits::Limits;
use cakrawala_engine::lines::{self, Line};
use cakrawala_engine::past::back::{Back, Present};
use cakrawala_engine::past::room::{self, Room};
use cakrawala_engine::past::{self, Gave, Missing, Other, Results};
use cakrawala_engine::project::{self, Kind, Project};
use cakrawala_engine::proposal::compare::Comparing;
use cakrawala_engine::recipe::is_remote;
use cakrawala_engine::store::Store;
use cakrawala_engine::stories;
use cakrawala_engine::views::{self, charts};
use cakrawala_engine::wires as all_wires;
use serde::Deserialize;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::calls::No;
use super::places;
use super::proposals;
use super::question::pieces;
use super::session::{Session, conflict, lock};
use super::state::{self, Seen, shows};
use super::{compared, parts, wires};
use crate::history::facts::{self, Changed, Old, Reads, Texts};
use crate::show::{plain, seconds, size};
use crate::{ask, progress};

/// How long reading values may take before the page gets a list without some of them.
const PATIENCE: Duration = Duration::from_millis(1000);

/// How many earlier runs stay open.
const MOST_OPEN: usize = 4;

/// How many lines to show around a change.
const AROUND: usize = 2;

/// The most lines of one file that are shown, and of all files together.
const MOST_LINES: usize = 2000;
pub const MOST_LINES_OF_ALL: usize = 10_000;

/// An earlier run, as the page looks at it.
pub struct Looked {
    past: Past,
    version: Version,
    pub seen: Arc<Seen>,
    /// The steps that had a result, see `past::Gave`.
    keys: BTreeMap<String, String>,
    folder: TempDir,
    /// How often somebody had looked at the project by then. After another look, the run can
    /// have ended, a result can be gone, and the data can be another one.
    looks: u64,
}

impl Looked {
    /// The folder with the project as it was.
    pub fn project(&self) -> PathBuf {
        self.folder.path().join("project")
    }
}

/// Those that the page looked at last, the newest first.
pub type Open = Mutex<VecDeque<Arc<Looked>>>;

fn trouble(message: impl Into<String>) -> No {
    conflict("trouble", plain(&message.into()))
}

fn unreadable(error: impl std::fmt::Display) -> No {
    trouble(format!("could not read the history: {error}"))
}

fn ledger(store: &Store) -> Result<Ledger, No> {
    Ledger::open(store).map_err(unreadable)
}

fn at(time: SystemTime) -> u64 {
    let since = time.duration_since(SystemTime::UNIX_EPOCH);
    since.map(|since| since.as_secs()).unwrap_or_default()
}

/// Nothing of the history is shown before the yes: the ledger and the results can be from
/// anybody. While the project has mistakes, only files are, so that an older version can come
/// back.
fn trusted(session: &Session) -> Result<Arc<Seen>, No> {
    let seen = session
        .seen()
        .filter(|seen| seen.is_trusted || seen.project.is_none());
    seen.ok_or_else(|| conflict("asks_first", "Allow this project first."))
}

fn about(past: &Past) -> Value {
    json!({
        "id": past.id,
        "at": at(past.started),
        "took": past.took.map(seconds),
        "grade": past.grade.map(|grade| grade.to_string()),
        "has_star": past.has_star,
        "is_kept": past.before.is_some(),
    })
}

/// The runs from before this one on. `is_whole` says whether there was time for all values.
pub fn list(session: &Session, before: Option<i64>) -> Result<Value, No> {
    let seen = trusted(session)?;
    let store = Store::new(&session.folder);
    let ledger = ledger(&store)?;
    let _in_use = store.in_use();
    let reads = Reads {
        store: &store,
        engine: &session.engine,
        known: &session.glances,
        stop: &session.is_over,
        is_trusted: seen.is_trusted,
        most: PATIENCE,
    };
    let found = facts::list(seen.project.as_ref(), before, &ledger, reads).map_err(trouble)?;
    let was_cleared =
        before.is_none() && found.rows.is_empty() && past::has_run(&ledger).map_err(unreadable)?;
    let is_whole = found.rows.iter().all(|row| row.values.is_some());
    let rows = found.rows.iter().map(|row| {
        let mut run = about(&row.past);
        run["is_now"] = row.is_now.into();
        run["changes"] = row.changes.iter().map(|change| pieces(change)).collect();
        run["bad"] = json!(row.bad);
        let values = row.values.iter().flatten();
        let values = values
            .map(|value| json!({ "name": value.name, "before": value.before, "now": value.now }));
        run["values"] = values.collect();
        run
    });
    Ok(json!({
        "runs": rows.collect::<Vec<_>>(),
        "has_more": found.has_more,
        "count": past::count(&store, &ledger).map_err(unreadable)?,
        "was_cleared": was_cleared,
        "is_whole": is_whole,
        "room": room(&store, &ledger),
    }))
}

fn room(store: &Store, ledger: &Ledger) -> Value {
    let room = Room::look(store, ledger).unwrap_or_default();
    let limit = room::limit(store);
    json!({
        "taken": size(room.bytes as f64),
        "stars": (room.stars > 0).then(|| size(room.stars as f64)),
        "limit": limit.map(|limit| size(limit as f64)),
        "is_over": limit.is_some_and(|limit| room.bytes > limit),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewLimit {
    limit: String,
}

pub fn set_limit(session: &Session, new: &NewLimit) -> Result<Value, No> {
    trusted(session)?;
    let store = Store::new(&session.folder);
    room::set_limit(&store, &new.limit).map_err(|why| {
        let limit = visible(&new.limit);
        No(
            StatusCode::BAD_REQUEST,
            "bad_limit",
            format!("“{limit}” {why}"),
        )
    })?;
    Ok(room(&store, &ledger(&store)?))
}

pub fn star(session: &Session, id: i64, has_star: bool) -> Result<Value, No> {
    trusted(session)?;
    let store = Store::new(&session.folder);
    match ledger(&store)?.star(id, has_star).map_err(unreadable)? {
        true => Ok(json!({ "has_star": has_star })),
        false => Err(no_run(id)),
    }
}

fn no_run(id: i64) -> No {
    let message = format!("there is no run {id}");
    No(StatusCode::NOT_FOUND, "no_run", message)
}

/// An earlier run that is open, or opens it.
pub fn open(session: &Session, id: i64) -> Result<Arc<Looked>, No> {
    let now = trusted(session)?;
    let known = {
        let open = lock(&session.pasts);
        let looks = session.looks();
        let mut open = open.iter();
        open.find(|looked| looked.past.id == id && looked.looks == looks)
            .cloned()
    };
    match known {
        Some(known) => Ok(known),
        None => look(session, &now, id),
    }
}

/// Looks at an earlier run again, because its results can be gone since.
fn look(session: &Session, now: &Seen, id: i64) -> Result<Arc<Looked>, No> {
    // Before everything else, so that nothing newer counts as seen.
    let looks = session.looks();
    let store = Store::new(&session.folder);
    let ledger = ledger(&store)?;
    if ledger.past(id).map_err(unreadable)?.is_none() {
        return Err(no_run(id));
    }
    let old = Old::open(&session.folder, &store, &ledger, id).map_err(trouble)?;
    let _in_use = store.in_use();
    // While the project has mistakes, nobody knows what it asks for. Then what the user said
    // yes to before counts, or the results stay hidden.
    let is_allowed = |project: &Project| {
        let approved = ask::of_copy(project, &session.folder);
        approved.is_ok_and(|approved| approved.is_some())
    };
    let is_trusted = now.is_trusted || old.project().is_some_and(is_allowed);
    let mut all = match is_trusted {
        true => old.results(&store),
        false => Results::new(),
    };
    let is_older = |step: &str| {
        let mut steps = old.steps.iter();
        steps.any(|own| own.node == step && own.how == How::Earlier)
    };
    let older = all.keys().filter(|step| is_older(step)).cloned();
    let older: BTreeSet<String> = older.collect();
    let older: Results = older
        .into_iter()
        .filter_map(|step| all.remove_entry(&step))
        .collect();
    let changed_data = old
        .project()
        .map(|project| changed_data(session, project, &old.steps, now, &store));
    let Old {
        past,
        steps,
        version,
        opened,
    } = old;
    let keys = match is_trusted {
        true => past::keys(&steps),
        false => BTreeMap::new(),
    };
    let project = opened.project.map_err(|_| {
        trouble(format!(
            "the project had mistakes in run {id}, so there is nothing to show"
        ))
    })?;
    let mut seen = Seen {
        shape: Value::Null,
        project: None,
        standings: None,
        results: all,
        older,
        light: BTreeSet::new(),
        question: None,
        is_trusted,
        changed_data: changed_data.unwrap_or_default(),
    };
    seen.shape = state::shape_of_past(&project, &steps, &seen);
    // The real folder, and not where this copy is.
    seen.shape["folder"] = visible(&session.folder.to_string_lossy()).into();
    seen.project = Some(project);
    let looked = Arc::new(Looked {
        past,
        version,
        seen: Arc::new(seen),
        keys,
        folder: opened.folder,
        looks,
    });
    let mut open = lock(&session.pasts);
    open.retain(|other| other.past.id != id);
    open.push_front(Arc::clone(&looked));
    open.truncate(MOST_OPEN);
    Ok(looked)
}

/// The data that cannot be shown as it was. A run keeps no data, so only the same one counts.
fn changed_data(
    session: &Session,
    old: &Project,
    steps: &[PastStep],
    now: &Seen,
    store: &Store,
) -> BTreeSet<String> {
    // Only what the user allowed for the project of now, at the same place.
    let may_look = |location: &str| {
        let nodes = now.project.iter().flat_map(|project| &project.nodes);
        let mut same = nodes.filter(|node| match &node.kind {
            Kind::Data(own) => {
                let full = project::complete_location(&session.folder, own);
                !is_remote(own) && full.is_ok_and(|full| full == location)
            }
            _ => false,
        });
        same.any(|node| now.may_show(&node.name))
    };
    let same = past::same_data(
        old,
        steps,
        store,
        &session.engine,
        &may_look,
        &session.is_over,
    );
    let data = old.nodes.iter();
    let data = data.filter(|node| matches!(node.kind, Kind::Data(_)));
    let names = data.map(|node| node.name.clone());
    names.filter(|name| !same.contains(name)).collect()
}

/// The same fields as the state of the project now, and `past` says which run it is.
pub fn state(session: &Session, id: i64) -> Result<Value, No> {
    let now = trusted(session)?;
    let looked = look(session, &now, id)?;
    let seen = &looked.seen;
    parts::glance_at_all(seen, &session.engine, &session.glances, &session.is_over);
    let glances = parts::known_glances(seen, &lock(&session.glances));
    let mut state = seen.shape.clone();
    for step in state["steps"].as_array_mut().into_iter().flatten() {
        let name = step["name"].as_str().unwrap_or_default().to_owned();
        if let Some(Value::Object(glance)) = glances.get(&name) {
            for (field, value) in glance {
                step[field] = value.clone();
            }
        }
    }
    let folder = looked.project();
    let outputs = seen.project.as_ref().map(|project| &project.outputs);
    let charts: Vec<_> = charts::placed(&folder)
        .iter()
        .map(|name| charts::card_of(name))
        .collect();
    let cards = seen.cards().chain(charts.iter().map(|card| &card[..]));
    let places = places::read(&folder, cards);
    let wires = seen.project.as_ref().map(all_wires::all);
    let colours = wires::read(&folder, wires.unwrap_or_default());
    for (field, value) in [
        ("past", about(&looked.past)),
        ("trouble", Value::Null),
        ("run", Value::Null),
        ("is_running_elsewhere", false.into()),
        ("last_run", Value::Null),
        ("asks", Value::Null),
        ("looks", 0.into()),
        ("tries", json!([])),
        ("places", json!(places.known)),
        ("wire_colours", json!(colours.known)),
        ("placed", 0.into()),
        ("open_cards", json!(session.cards_open())),
        ("proposals", proposals::none()),
        ("views", json!(views::all(&folder, outputs))),
        ("charts", json!(charts::all(&folder, outputs))),
        ("stories", json!(stories::beginnings(&folder))),
        (
            "light",
            json!({ "is_on": false, "next": [], "trouble": null, "hint": null }),
        ),
    ] {
        state[field] = value;
    }
    Ok(state)
}

/// One of the two that are compared.
struct Side {
    texts: Texts,
    seen: Arc<Seen>,
    keys: BTreeMap<String, String>,
    is_past: bool,
}

impl Side {
    fn past(session: &Session, store: &Store, id: i64) -> Result<Self, No> {
        let looked = open(session, id)?;
        let files = looked.version.files().keys();
        let files = files.filter(|file| facts::is_shown(file));
        let texts = files.map(|file| {
            let text = looked.version.text(store, file).map_err(trouble)?;
            Ok((file.clone(), text))
        });
        Ok(Self {
            texts: texts.collect::<Result<_, No>>()?,
            seen: Arc::clone(&looked.seen),
            keys: looked.keys.clone(),
            is_past: true,
        })
    }

    fn gave<'a>(&'a self, results: &'a Results) -> Option<Gave<'a>> {
        Some(Gave {
            project: self.seen.project.as_ref()?,
            results,
            keys: &self.keys,
        })
    }

    fn results(&self, session: &Session) -> Results {
        let steps = self.seen.project.iter().flat_map(|project| &project.nodes);
        let steps = steps.map(|node| {
            let past = self.is_past.then_some(&self.seen);
            let results = parts::Scene::new(session, past).results(&node.name);
            (node.name.clone(), results)
        });
        steps.filter(|(_, results)| !results.is_empty()).collect()
    }
}

/// What is different between two runs, or between one and the project now.
pub fn compare(session: &Session, one: i64, other: Option<i64>) -> Result<Value, No> {
    let now = trusted(session)?;
    let store = Store::new(&session.folder);
    let before = Side::past(session, &store, one)?;
    let after = match other {
        Some(other) => Side::past(session, &store, other)?,
        None => Side {
            texts: facts::texts_now(&session.folder, now.project.as_ref(), &before.texts),
            seen: Arc::clone(&now),
            keys: BTreeMap::new(),
            is_past: false,
        },
    };
    let _in_use = store.in_use();
    let sides = [before.results(session), after.results(session)];
    let others = before.gave(&sides[0]).zip(after.gave(&sides[1]));
    let others = others.map(|(had, has)| {
        let limits = Limits::default();
        let comparing = Comparing::new(&store, &session.engine, limits, &session.is_over);
        past::compare(had, has, &comparing)
    });
    let others = others
        .transpose()
        .map_err(|failure| trouble(failure.message))?;
    let values = values(session, &before.seen, &sides);
    let is_value = |other: &Other| {
        let output = other.output.as_deref();
        values.iter().any(|value| {
            value["step"] == other.step[..]
                && (output.is_none() || value["result"].as_str() == output)
        })
    };
    let kinds = |other: &Other| {
        let project = after.seen.project.as_ref()?;
        let outputs = project.outputs.get(&other.step)?;
        let kind = match &other.output {
            Some(output) => outputs.get(output)?,
            None => outputs.values().next()?,
        };
        Some(shows(kind))
    };
    let shown = others.iter().flatten().filter(|other| !is_value(other));
    let shown = shown.map(|other| {
        let mut one = match &other.found {
            Ok(found) => compared::shape(found),
            Err(why) => json!({ "is": missing(why), "words": why_missing(why), "notes": [] }),
        };
        one["step"] = other.step.clone().into();
        one["result"] = json!(other.output);
        one["shows"] = json!(kinds(other));
        one
    });
    let shown: Vec<Value> = shown.collect();
    let files = facts::changed(before.texts, after.texts);
    Ok(json!({
        "files": in_lines(&files),
        "values": values,
        "results": shown,
        "has_mistakes": others.is_none(),
    }))
}

fn missing(why: &Missing) -> &'static str {
    match why {
        Missing::Gone => "gone",
        Missing::New => "new",
        Missing::Before => "nothing_before",
        Missing::Now | Missing::Both => "nothing_now",
        Missing::Failed(_) => "failed",
    }
}

fn why_missing(why: &Missing) -> String {
    match why {
        Missing::Gone => "This step is not there any more".to_owned(),
        Missing::New => "This step is new".to_owned(),
        Missing::Before => "The first one has no result".to_owned(),
        Missing::Now => "The second one has no result".to_owned(),
        Missing::Both => "Neither has a result any more".to_owned(),
        Missing::Failed(why) => format!("This could not be compared: {}", plain(why)),
    }
}

/// The single values of both, also those that are the same.
fn values(session: &Session, before: &Seen, sides: &[Results; 2]) -> Vec<Value> {
    let glance = |results: &Results, step: &str, name: &str| {
        let result = results.get(step)?.get(name)?;
        let (known, stop) = (&session.glances, &session.is_over);
        let glance = parts::glance_at(name, result, &session.engine, known, stop)?;
        glance["look"]["value"].as_str().map(str::to_owned)
    };
    let steps = before.project.iter().flat_map(|project| &project.nodes);
    let mut values = Vec::new();
    for node in steps {
        let results = sides[0].get(&node.name).into_iter().flatten();
        for (result, _) in results {
            let [had, has] = [0, 1].map(|side| glance(&sides[side], &node.name, result));
            if let (Some(had), Some(has)) = (had, has) {
                values.push(json!({
                    "step": node.name, "result": result, "before": had, "now": has,
                    "is_same": had == has,
                }));
            }
        }
    }
    values
}

/// The files with their changed lines and a few around them.
fn in_lines(files: &[Changed]) -> Vec<Value> {
    let mut left = MOST_LINES_OF_ALL;
    let files = files.iter().map(|file| {
        let only = match (&file.before, &file.now) {
            (Some(_), None) => Some("before"),
            (None, Some(_)) => Some("now"),
            _ => None,
        };
        let sides = [&file.before, &file.now].map(|text| facts::lines(text.as_deref()));
        let lines = match &sides {
            [Some(before), Some(now)] => Some(changed_lines(before, now, &mut left).0),
            _ => None,
        };
        json!({ "file": visible(&file.file), "only": only, "lines": lines })
    });
    files.collect()
}

/// `is` is `cut` where lines are left out that are the same. If the file is too long, the last
/// one is `more`, and also gives how many lines differ that nobody sees. `left` is how many
/// can be shown of all files.
pub fn changed_lines(before: &[String], now: &[String], left: &mut usize) -> (Vec<Value>, usize) {
    let lines = lines::compare(before, now);
    let is_change = |line: &Line<'_>| !matches!(line, Line::Same(_));
    let mut shown: Vec<Value> = Vec::new();
    let mut room = MOST_LINES.min(*left);
    *left -= room;
    let mut unseen = 0;
    for (at, line) in lines.iter().enumerate() {
        let near = at.saturating_sub(AROUND)..lines.len().min(at + AROUND + 1);
        let is_near = lines[near].iter().any(is_change);
        if room == 0 {
            unseen += usize::from(is_change(line));
            continue;
        }
        if !is_near {
            if shown.last().is_none_or(|last| last["is"] != "cut") {
                shown.push(json!({ "is": "cut", "text": "" }));
            }
            continue;
        }
        room -= 1;
        let (is, text) = match line {
            Line::Same(text) => ("same", text),
            Line::Gone(text) => ("gone", text),
            Line::New(text) => ("new", text),
        };
        shown.push(json!({ "is": is, "text": visible_line(text) }));
    }
    *left += room;
    if unseen > 0 {
        let are = if unseen == 1 { "is" } else { "are" };
        let text = format!(
            "{} {are} different",
            crate::show::count(unseen, "more line")
        );
        shown.push(json!({ "is": "more", "text": text }));
    }
    (shown, unseen)
}

/// What bringing a run back would do. `id` says which question it is.
pub fn question(session: &Session, id: i64) -> Result<Value, No> {
    let now = trusted(session)?;
    let looked = open(session, id)?;
    let store = Store::new(&session.folder);
    let back = plan(session, &now, &looked, &store)?;
    let (changed, new) = back.files();
    let is_card = |file: &&&str| file.starts_with(&format!("{}/", places::FOLDER));
    let of_board = changed.iter().chain(&new).filter(is_card);
    let (wires, cards): (Vec<&&str>, Vec<_>) = of_board.partition(|file| all_wires::is_file(file));
    let named = |files: &[&str]| {
        let files = files.iter().filter(|file| !is_card(file));
        files.map(|file| visible(file)).collect::<Vec<_>>()
    };
    let all = |files: &BTreeSet<String>| files.iter().map(|file| visible(file)).collect::<Vec<_>>();
    let project = looked.seen.project.as_ref();
    let fits = project
        .map(|project| facts::fits(project, &session.folder, &store, &session.engine).in_words());
    Ok(json!({
        "id": back.id(),
        "run": about(&looked.past),
        "changed": named(&changed),
        "new": named(&new),
        "cards": cards.len(),
        "wires": wires.len(),
        "stays": all(&back.stays),
        "missing": all(&back.missing),
        "fits": fits,
        "is_empty": back.is_empty(),
    }))
}

fn plan(session: &Session, now: &Seen, looked: &Looked, store: &Store) -> Result<Back, No> {
    let project = looked.seen.project.as_ref();
    let project = project.ok_or_else(|| no_run(looked.past.id))?;
    let present = Present {
        folder: &session.folder,
        project: now.project.as_ref(),
        data: None,
    };
    Back::new(&looked.past, &looked.version, project, present, store).map_err(trouble)
}

/// Writes the files if this is the question that the user saw. Gives the number of the
/// version that was there before, if that is a new one in the list.
pub fn bring_back(session: &Session, id: i64, asked: &str) -> Result<Value, No> {
    let looked = open(session, id)?;
    let store = Store::new(&session.folder);
    let kept = session.alone(|| {
        // What is on the disk now, and not when somebody looked last.
        let now = Seen::new(&session.folder, &session.engine, &session.is_over);
        let back = plan(session, &now, &looked, &store)?;
        if back.id() != asked {
            let message = "The project has changed since. Look at the question again.";
            return Err(conflict("changed", message));
        }
        let project = now
            .project
            .as_ref()
            .filter(|project| ask::is_trusted(project));
        let data = project.and_then(|project| {
            let approved = ask::approval(project, false).ok()?;
            let (engine, stop) = (&session.engine, &session.is_over);
            Some(progress::look(
                project, &store, engine, &approved, stop, None,
            ))
        });
        let present = Present {
            folder: &session.folder,
            project: now.project.as_ref(),
            data: data.as_ref(),
        };
        let mut ledger = ledger(&store)?;
        let home = ask::home().map_err(trouble)?;
        back.write(&home, present, &store, &mut ledger)
            .map_err(trouble)?;
        let last = ledger.pasts(None, 1).map_err(unreadable)?.pop();
        Ok(last
            .filter(|last| last.before == Some(id))
            .map(|last| last.id))
    })?;
    session.look();
    Ok(json!({ "kept": kept }))
}

/// For the parts of a step: how it was in this run, or how it is now.
pub fn scene<T>(
    session: &Session,
    past: Option<i64>,
    read: impl FnOnce(parts::Scene<'_>) -> Result<T, No>,
) -> Result<T, No> {
    let looked = past.map(|id| open(session, id)).transpose()?;
    let past = looked.as_ref().map(|looked| &looked.seen);
    read(parts::Scene::new(session, past))
}
