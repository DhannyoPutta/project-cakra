//! One look at the project, and what of it goes to the page as JSON. The words come from
//! the files of the commands, so that the board says the same as the terminal.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime};

use cakrawala_engine::Problem;
use cakrawala_engine::approval::{Question, Way, visible};
use cakrawala_engine::choice::Answer;
use cakrawala_engine::command::Type;
use cakrawala_engine::complexity::Work;
use cakrawala_engine::duck::Duck;
use cakrawala_engine::edit;
use cakrawala_engine::flow::{End, Event};
use cakrawala_engine::knobs::{Finder, Knob, Takes};
use cakrawala_engine::ledger::{How, Ledger, PastStep, Run};
use cakrawala_engine::preflight::{Preflight, Unknown};
use cakrawala_engine::progress::Progress;
use cakrawala_engine::project::{self, Kind, Node, Project};
use cakrawala_engine::recipe::Recipes;
use cakrawala_engine::shown;
use cakrawala_engine::status::{Standing, Why};
use cakrawala_engine::store::{SavedResult, Store};
use console::strip_ansi_codes;
use serde_json::{Value, json};

use super::{light, mistake, question};
use crate::ask::{self, Asks};
use crate::heavy::{self, Heavy};
use crate::history::facts;
use crate::preflight::{self, Compared};
use crate::show::{self, plain, seconds, size};
use crate::{guess, progress, run, status, use_logins};

const BROKEN: &str = "Something went wrong in Cakrawala. This is a bug on our side. \
    The terminal says more.";

/// One look at the project.
pub struct Seen {
    /// The part of the state that only another look changes.
    pub shape: Value,
    /// Nothing if it has mistakes.
    pub project: Option<Project>,
    /// Nothing before the yes of the user.
    pub standings: Option<Vec<(String, Standing)>>,
    /// What each step gave, as far as it still fits.
    pub results: BTreeMap<String, BTreeMap<String, SavedResult>>,
    /// For the others, what they gave in an earlier run.
    pub older: BTreeMap<String, BTreeMap<String, SavedResult>>,
    /// The steps that may run without a click.
    pub light: BTreeSet<String>,
    pub question: Option<Question>,
    /// Whether it asks for nothing that the user has not allowed.
    pub is_trusted: bool,
    /// Data that is different now than it was in the run that is shown.
    pub changed_data: BTreeSet<String>,
}

impl Seen {
    fn empty() -> Self {
        Self {
            shape: Value::Null,
            project: None,
            standings: None,
            results: BTreeMap::new(),
            older: BTreeMap::new(),
            light: BTreeSet::new(),
            question: None,
            is_trusted: false,
            changed_data: BTreeSet::new(),
        }
    }

    /// Instead of a look that ended in a mistake of ours.
    pub fn broken(folder: &Path, is_trusted: bool) -> Self {
        Self {
            shape: without_steps(folder, &[], Some(BROKEN)),
            is_trusted,
            ..Self::empty()
        }
    }

    pub fn is_broken(&self) -> bool {
        self.shape["trouble"] == BROKEN
    }

    /// Whether data may be shown. What is in the question leads out of the project or is
    /// hidden. If nobody could find out what there is to ask, nothing is shown.
    pub fn may_show(&self, data: &str) -> bool {
        if self.changed_data.contains(data) {
            return false;
        }
        match &self.question {
            Some(question) => {
                let mut wants = question.wants.iter();
                !wants.any(|want| want.node == data && want.kind != Way::Program)
            }
            None => self.is_trusted,
        }
    }

    pub fn new(folder: &Path, engine: &Duck, stop: &AtomicBool) -> Self {
        let mut seen = Self::empty();
        let mut project = match project::load(folder) {
            Ok(project) => project,
            Err(problems) => {
                seen.shape = without_steps(folder, &problems, None);
                return seen;
            }
        };
        use_logins(&mut project);
        let mut trouble = seen.ask(&project);
        let is_open = !seen.is_trusted;
        let approved = ask::approval(&project, false).ok();
        let store = Store::new(folder);
        // Nothing may be deleted while it is looked at. Before the yes nothing is, and then
        // nothing is written into the project either.
        let _in_use = (!is_open).then(|| store.in_use());
        let compared = approved.as_ref().filter(|_| !is_open).and_then(|approved| {
            let compared = preflight::compared(&project, approved, &store, engine, stop);
            compared.map_err(|message| trouble = Some(message)).ok()
        });
        let shape = match &compared {
            Some(Compared {
                found,
                standings,
                recipes,
                ..
            }) => {
                seen.find_results(&project, &store, recipes, standings);
                shape(&project, found, Some(standings), &seen)
            }
            None => {
                // The same rules as for `preflight`.
                let web = preflight::asks_nobody(&project).unwrap_or(false);
                let approved = approved.as_ref();
                let found = preflight::without_comparing(&project, approved, web, engine, stop);
                shape(&project, &found, None, &seen)
            }
        };
        if let Some(Compared {
            found, standings, ..
        }) = &compared
        {
            let light = light::steps(&project, found, standings).into_iter();
            seen.light = light.map(str::to_owned).collect();
        }
        seen.standings = compared.map(|compared| compared.standings);
        seen.shape = shape;
        seen.shape["trouble"] = json!(trouble.map(|message| plain(&message)));
        seen.project = Some(project);
        seen
    }

    /// Only what the cards of views show, without how heavy anything is. `needs_steps` says
    /// whether one of them shows what a step gave, because finding that reads all data.
    pub fn for_views(
        project: Project,
        needs_steps: bool,
        engine: &Duck,
        stop: &AtomicBool,
    ) -> Result<Self, String> {
        let mut seen = Self::empty();
        if let Some(trouble) = seen.ask(&project) {
            return Err(trouble);
        }
        let store = Store::new(&project.folder);
        // Before the yes, what is in the folder of results can be from anybody.
        if needs_steps && seen.is_trusted && store.has_results() {
            let _in_use = store.in_use();
            let approved = ask::approval(&project, false)?;
            let known = preflight::known(&project, &approved, &store, engine, stop)?;
            seen.find_results(&project, &store, &known.recipes, &known.standings);
            seen.standings = Some(known.standings);
        }
        seen.project = Some(project);
        Ok(seen)
    }

    /// Finds out what there is to ask the user, or why nobody knows.
    fn ask(&mut self, project: &Project) -> Option<String> {
        match ask::asks(project) {
            Ok(Asks::This(question)) => self.question = Some(question),
            Ok(Asks::Nothing | Asks::Approved) => self.is_trusted = true,
            Err(message) => return Some(message),
        }
        None
    }

    fn find_results(
        &mut self,
        project: &Project,
        store: &Store,
        recipes: &Recipes,
        standings: &[(String, Standing)],
    ) {
        for (step, _) in standings {
            if let Ok(Some(saved)) = shown::saved(project, store, recipes, step) {
                self.results.insert(step.clone(), saved.results);
            }
        }
        self.older = older(project, store, standings, &self.results);
    }

    /// By the name of the step.
    pub fn all_results(&self) -> impl Iterator<Item = (&String, &BTreeMap<String, SavedResult>)> {
        self.results.iter().chain(&self.older)
    }

    /// The names of all cards. None if the project has mistakes.
    pub fn cards(&self) -> impl Iterator<Item = &str> {
        let nodes = self.project.iter().flat_map(|project| &project.nodes);
        nodes.map(|node| &node.name[..])
    }
}

/// The state of the project as it was in an earlier run. `seen` has what that gave.
pub fn shape_of_past(project: &Project, steps: &[PastStep], seen: &Seen) -> Value {
    let mut shape = shape(project, &Preflight::without_steps(project), None, seen);
    shape["overall"] = Value::Null;
    let cards = shape["steps"].as_array_mut();
    for (card, node) in cards.into_iter().flatten().zip(&project.nodes) {
        let step = steps.iter().find(|step| step.node == node.name);
        card["standing"] = match step {
            Some(step) => standing_then(node, step),
            None => plainly("unknown", "", ""),
        };
        if card["standing"]["is"] == "inside" {
            let reads = |other: &&Node| other.inputs.iter().any(|input| input.node == node.name);
            let readers = project.nodes.iter().filter(reads);
            let readers: Vec<String> = readers.map(|other| visible(&other.name)).collect();
            let readers = readers.join(", ");
            card["standing"]["more"] = format!("runs inside {readers}").into();
            card["standing"]["brief"] = format!("inside {readers}").into();
        }
        if step.is_some_and(|step| step.how == How::Earlier) {
            card["old"] = "changed".into();
        }
        // As the project file says it. Here it is a complete place, because the files of an
        // earlier run are somewhere else.
        if let Kind::Data(location) = &node.kind
            && let Ok(inside) = Path::new(location).strip_prefix(&project.data_folder)
        {
            let parts = inside.iter().map(|part| part.to_string_lossy());
            card["file"] = visible(&parts.collect::<Vec<_>>().join("/")).into();
        }
    }
    shape
}

fn standing_then(node: &Node, step: &PastStep) -> Value {
    let is = match step.how {
        How::Read if matches!(node.kind, Kind::Data(_)) => "data",
        How::Read => "inside",
        How::Done | How::Same => "up_to_date",
        How::Earlier | How::Never => "would_run",
        How::Failed | How::Over => "failed",
        How::Stopped => "stopped",
        How::Skipped | How::LeftOut => "skipped",
        How::NotRun => "not_run",
    };
    let (word, more) = match step.how {
        How::Read => ("", String::new()),
        _ => facts::in_a_word(step),
    };
    let mut shown = plainly(is, word, &more);
    shown["message"] = json!(facts::why_failed(step));
    if let Some((took, ..)) = &step.ran {
        shown["seconds"] = json!(took.as_secs_f64());
    }
    shown
}

/// What the steps gave earlier that have no result now. Nothing if that cannot be read,
/// because nobody has to know it.
fn older(
    project: &Project,
    store: &Store,
    standings: &[(String, Standing)],
    results: &BTreeMap<String, BTreeMap<String, SavedResult>>,
) -> BTreeMap<String, BTreeMap<String, SavedResult>> {
    let without = standings
        .iter()
        .filter(|(step, standing)| !results.contains_key(step) && why_old(standing).is_some());
    let mut without = without.peekable();
    if without.peek().is_none() {
        return BTreeMap::new();
    }
    let Ok(ledger) = Ledger::open(store) else {
        return BTreeMap::new();
    };
    let earlier = without.filter_map(|(step, _)| {
        let saved = shown::earlier(project, store, &ledger, step).ok()??;
        Some((step.clone(), saved.results))
    });
    earlier.collect()
}

/// Why an earlier result of a step is not the one that it would give now. For the page.
fn why_old(standing: &Standing) -> Option<&'static str> {
    match standing {
        Standing::Data | Standing::Inside(_) | Standing::UpToDate(..) | Standing::LeftOut(..) => {
            None
        }
        // It runs again although nothing about it is different.
        Standing::WouldRun(Why::EveryTime | Why::Asks | Why::TooOld(_)) => Some("earlier"),
        Standing::WouldRun(_) | Standing::Cannot(_) => Some("changed"),
        Standing::MayRun(..) | Standing::IfSaid(..) => Some("maybe"),
    }
}

fn mistakes(problems: &[Problem]) -> Vec<Value> {
    let mistake = |problem: &Problem| {
        json!({
            "file": visible(&problem.file),
            "line": problem.line,
            "message": plain(&problem.message),
        })
    };
    problems.iter().map(mistake).collect()
}

fn shape(
    project: &Project,
    found: &Preflight<'_>,
    standings: Option<&Vec<(String, Standing)>>,
    seen: &Seen,
) -> Value {
    let question = seen.question.as_ref();
    let question = question.map(|asked| question::shape(project, asked));
    let mut finder = Finder::default();
    let steps = project.nodes.iter().map(|node| {
        let knobs = finder.of(project, node);
        let standing = standings.into_iter().flatten();
        let standing = standing.filter(|(name, _)| *name == node.name);
        let standing = standing.map(|(_, standing)| standing).next();
        step(project, node, found, standing, seen, &knobs)
    });
    json!({
        "name": visible(&project.name),
        "folder": visible(&project.folder.to_string_lossy()),
        "mistakes": null,
        "warnings": mistakes(&project.warnings),
        "question": question,
        "overall": overall(project, found, standings),
        "order": project.nodes.iter().map(|node| &node.name).collect::<Vec<_>>(),
        "steps": steps.collect::<Vec<_>>(),
        "wires": wires(project),
    })
}

/// The same fields for a project that nobody can show.
fn without_steps(folder: &Path, problems: &[Problem], trouble: Option<&str>) -> Value {
    json!({
        "name": null,
        "folder": visible(&folder.to_string_lossy()),
        "mistakes": (!problems.is_empty()).then(|| mistakes(problems)),
        "warnings": [],
        "trouble": trouble,
        "question": null,
        "overall": null,
        "order": null,
        "steps": null,
        "wires": null,
    })
}

/// Each line on the board: from a result to an input, or from the answer of a choice to a
/// step.
fn wires(project: &Project) -> Vec<Value> {
    let mut wires = Vec::new();
    for node in &project.nodes {
        for input in &node.inputs {
            let (result, _) = project.source(input);
            wires.push(json!({
                "from": input.node, "result": result, "to": node.name, "input": input.name,
                "answer": null,
            }));
        }
        for after in &node.after {
            let answer = after.answer.map(|answer| answer.to_string());
            wires.push(json!({
                "from": after.node, "result": null, "to": node.name, "input": null,
                "answer": answer,
            }));
        }
    }
    wires
}

fn overall(
    project: &Project,
    found: &Preflight<'_>,
    standings: Option<&Vec<(String, Standing)>>,
) -> Value {
    let load = found.load();
    let axis = load.overall();
    let says_nothing = preflight::says_nothing(&load);
    let unknown = found.steps.iter().filter(|(_, work)| work.is_err());
    let unknown: Vec<&str> = unknown.map(|(name, _)| *name).collect();
    let would_run = match standings {
        Some(standings) => {
            let would_run = standings.iter().filter(|(_, standing)| {
                matches!(
                    standing,
                    Standing::WouldRun(_) | Standing::IfSaid(..) | Standing::MayRun(..)
                )
            });
            would_run.count()
        }
        None => {
            let alone = |(name, _): &&(&str, _)| project.runs_inside(name).is_empty();
            found.steps.iter().filter(alone).count()
        }
    };
    let heaviest = load.heaviest().map(|(step, work)| {
        json!({
            "step": step,
            "work": preflight::go_through(work),
            "mostly": preflight::mostly(work),
        })
    });
    let fastest = preflight::fastest(&load).map(|(step, more)| {
        let growth = load.fastest().and_then(|(_, work)| work.growth());
        json!({
            "step": step,
            "growth": growth.map(|growth| growth.to_string()),
            "more": more,
        })
    });
    json!({
        "words": preflight::headline_words(&load),
        "grade": (!says_nothing).then(|| axis.grade.to_string()),
        "at_least": !axis.complete,
        "growth": load.growth().map(|growth| growth.to_string()),
        "heaviest": heaviest,
        "fastest": fastest,
        "unknown": unknown,
        "steps": found.steps.len(),
        "would_run": would_run,
    })
}

fn step(
    project: &Project,
    node: &Node,
    found: &Preflight<'_>,
    standing: Option<&Standing>,
    seen: &Seen,
    knobs: &[Knob],
) -> Value {
    let name = &node.name[..];
    let inputs = node.inputs.iter().map(|input| {
        let (result, kind) = project.source(input);
        json!({ "name": input.name, "from": input.node, "result": result, "type": word(kind) })
    });
    let is_there = |all: &BTreeMap<String, BTreeMap<String, SavedResult>>, result: &str| {
        let results = all.get(name);
        results.is_some_and(|results| results.contains_key(result))
    };
    let order = match &node.kind {
        Kind::Command(command) => &command.order[..],
        _ => &[],
    };
    let mut gives: Vec<_> = project.outputs[name].iter().collect();
    gives.sort_by_key(|(result, _)| order.iter().position(|name| name == *result));
    let gives = gives.into_iter().map(|(result, kind)| {
        json!({
            "name": result,
            "type": word(kind),
            "shows": shows(kind),
            "is_there": matches!(node.kind, Kind::Data(_)) || is_there(&seen.results, result),
            "is_old": is_there(&seen.older, result),
        })
    });
    let file = match &node.kind {
        Kind::Data(location) => Some(&location[..]),
        kind => shown::code_file(kind),
    };
    let kind = match &node.kind {
        Kind::Data(_) => "data",
        _ => preflight::runs_in(node),
    };
    let mut step = json!({
        "name": name,
        "kind": kind,
        "file": file.map(visible),
        "inputs": inputs.collect::<Vec<_>>(),
        "results": gives.collect::<Vec<_>>(),
        "setup": setup(node, knobs),
        "old": standing.filter(|_| seen.older.contains_key(name)).and_then(why_old),
        "rows": null,
        "looks": [],
        "weight": null,
        "growth": null,
        "unknown": null,
        "mistake": null,
        "slow": null,
        "trouble": null,
        "standing": standing.map_or_else(
            || without_standing(node, seen.question.is_some()),
            |standing| self::standing(project, name, standing),
        ),
    });
    let work = found.steps.iter().find(|(found, _)| *found == name);
    if let Some((_, work)) = work {
        weigh(&mut step, name, work, found);
        if let (Kind::Sql { .. }, Err(Unknown::Broken(message))) = (&node.kind, work)
            && let Some(short) = mistake::short(message)
        {
            step["mistake"] = json!({ "short": plain(&short), "message": plain(message) });
        }
    }
    step
}

/// What the page can change about a step, besides what leads into it and out of it. Nothing
/// for what this kind of step does not have.
fn setup(node: &Node, knobs: &[Knob]) -> Value {
    let command = match &node.kind {
        Kind::Command(command) => Some(command),
        _ => None,
    };
    let settings = command.map(|command| {
        let settings = command.settings.iter();
        let settings = settings
            .map(|(name, setting)| json!({ "name": name, "value": edit::as_typed(setting) }));
        settings.collect::<Vec<_>>()
    });
    let may = command.map(|command| {
        let allow = &command.allow;
        json!({
            "network": allow.network,
            "gpu": allow.gpu,
            // These are only in the project file.
            "everything": allow.everything,
            "paths": allow.paths.iter().map(|path| visible(path)).collect::<Vec<_>>(),
        })
    });
    let knobs: Vec<Value> = knobs.iter().map(knob).collect();
    json!({ "settings": settings, "may": may, "knobs": knobs })
}

fn knob(knob: &Knob) -> Value {
    let (takes, options) = match &knob.takes {
        Takes::Whole => ("whole", None),
        Takes::Number => ("number", None),
        Takes::Switch => ("switch", None),
        Takes::Text => ("text", None),
        Takes::OneOf(all) => ("one_of", Some(all)),
    };
    json!({
        "name": knob.name,
        "takes": takes,
        "options": options,
        "value": knob.value,
        "usual": knob.usual,
        "is_set": knob.is_set,
        "can_go_back": knob.can_go_back,
        "is_extra": knob.is_extra,
    })
}

/// How heavy a step is, or why nobody knows.
pub fn weigh(step: &mut Value, name: &str, work: &Result<Work, Unknown>, found: &Preflight<'_>) {
    let load = found.load();
    let place =
        |place: &guess::Place| json!({ "at": guess::at(place), "code": visible(&place.code) });
    step["growth"] = json!(preflight::growth(work).map(|growth| growth.to_string()));
    step["weight"] = match work {
        Err(_) => Value::Null,
        Ok(work) => json!({
            "words": preflight::grade_of_work(work),
            "grade": work.amount().grade().to_string(),
            "bytes": work.amount().weight(),
            "work": preflight::go_through(work),
            "mostly": preflight::mostly(work),
            "part": load.share(work),
            "by": match (work.learned, work.is_guess()) {
                (Some(_), _) => "learned",
                (None, true) => "guess",
                (None, false) => "plan",
            },
        }),
    };
    step["unknown"] = match work {
        Err(reason) => {
            let at = match reason {
                Unknown::Untold(untold) => untold.place.as_ref().map(place),
                _ => None,
            };
            // What a run answers by itself is nothing to worry about.
            let until = match reason {
                Unknown::Input | Unknown::Unseen(_) => Some("inputs"),
                Unknown::Changed(..) => Some("run"),
                _ => None,
            };
            json!({ "why": preflight::why_unknown(reason, true), "place": at, "until": until })
        }
        Ok(Work {
            open: Some(reason), ..
        }) => json!({ "why": preflight::why_open(*reason), "place": null, "until": null }),
        Ok(_) => Value::Null,
    };
    let is_told = matches!(work, Ok(_) | Err(Unknown::Unseen(_)));
    let slow = found.heavy.get(name).filter(|_| is_told);
    step["slow"] = json!(slow.map(|slow| {
        let places = slow.places.iter().map(place);
        json!({ "why": guess::cause(slow), "places": places.collect::<Vec<_>>() })
    }));
    step["trouble"] = json!(found.too_much.get(name).map(|too_much| {
        format!(
            "it would not start: it reads about {}, and your limit for {} is {}",
            size(too_much.bytes),
            too_much.connection,
            size(too_much.limit as f64)
        )
    }));
}

/// Such as `table`, `value` or the ending of a file.
fn word(kind: &Type) -> String {
    match kind {
        Type::File(ending) if ending.is_empty() => "file".to_owned(),
        kind => kind.clone().into(),
    }
}

/// Which call shows a result.
pub fn shows(kind: &Type) -> &'static str {
    match kind {
        kind if kind.is_table() => "rows",
        Type::Value | Type::Choice => "text",
        Type::Folder => "nothing",
        Type::File(ending) => match &ending[..] {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "picture",
            "html" | "htm" => "page",
            "txt" | "md" | "json" | "log" | "xml" | "yaml" | "toml" | "tsv" => "text",
            _ => "file",
        },
        Type::Table => "rows",
    }
}

/// Before the yes, or if something went wrong. Then `trouble` says what.
fn without_standing(node: &Node, is_asked: bool) -> Value {
    match (&node.kind, is_asked) {
        (Kind::Data(_), _) => plainly("data", "", ""),
        (_, true) => plainly("asks_first", "", ""),
        (_, false) => plainly("unknown", "", ""),
    }
}

/// `is` is for the page, and the other two are for the user, as in the terminal.
fn plainly(is: &str, word: &str, more: &str) -> Value {
    json!({ "is": is, "word": word, "more": more })
}

fn standing(project: &Project, name: &str, standing: &Standing) -> Value {
    let is = match standing {
        Standing::Data => "data",
        Standing::Inside(_) => "inside",
        Standing::UpToDate(..) => "up_to_date",
        Standing::WouldRun(Why::Failed(_) | Why::Over(_)) => "failed",
        Standing::WouldRun(_) => "would_run",
        Standing::IfSaid(..) | Standing::MayRun(..) => "may_run",
        Standing::LeftOut(..) => "skipped",
        Standing::Cannot(_) => "cannot_run",
    };
    let (word, more) = status::words(project, name, standing);
    let mut shown = plainly(is, word, &more);
    shown["brief"] = json!(status::brief(standing));
    let run = match standing {
        Standing::UpToDate(run, _) => run.as_ref(),
        Standing::WouldRun(Why::Failed(run) | Why::Over(run)) => {
            shown["message"] = json!(plain(&run.message));
            Some(run)
        }
        _ => None,
    };
    if let Some(Run { started, took, .. }) = run {
        let since = started.duration_since(SystemTime::UNIX_EPOCH);
        shown["ran_at"] = json!(since.map(|since| since.as_secs()).unwrap_or_default());
        shown["seconds"] = json!(took.as_secs_f64());
    }
    shown
}

/// How far a step of the run is.
pub enum Live {
    /// For these steps.
    Waiting(Vec<String>),
    Running(Instant, Box<Progress>),
    Ended(Value),
}

impl Live {
    pub fn hear(&mut self, event: &Event<'_>) {
        match (event, &mut *self) {
            (Event::Started(_), _) => *self = Self::Running(Instant::now(), Box::default()),
            (Event::Moved(_, progress), Self::Running(_, before)) => {
                (**before).clone_from(progress);
            }
            (Event::Ended(name, end, answer), _) => *self = Self::Ended(ended(name, end, *answer)),
            _ => {}
        }
    }

    /// Nobody waits for a step that is done.
    pub fn hear_of_another(&mut self, event: &Event<'_>) {
        if let (Event::Ended(name, end, _), Self::Waiting(steps)) = (event, self)
            && end.is_good()
        {
            steps.retain(|step| step != name);
        }
    }

    pub fn standing(&self) -> Value {
        match self {
            Self::Waiting(steps) => plainly("waiting", "waiting", &steps.join(", ")),
            Self::Running(since, progress) => {
                let word = match progress.gets_packages {
                    true => "getting Python packages",
                    false => "running",
                };
                let more = match progress.gets_packages {
                    true => progress::downloads(progress),
                    false => progress::says(progress).filter(|_| progress.count.is_none()),
                };
                let mut shown = plainly("running", word, &more.unwrap_or_default());
                shown["seconds"] = json!(since.elapsed().as_secs_f64());
                shown["progress"] = json!(progress.count.as_ref().map(|count| {
                    let (done, rest) = show::counted(count);
                    let part = count.done / count.total;
                    json!({ "part": part, "done": done.trim(), "more": rest })
                }));
                shown
            }
            Self::Ended(ended) => ended.clone(),
        }
    }
}

fn ended(step: &str, end: &End, answer: Option<Answer>) -> Value {
    if let Some(bad) = ended_badly(step, end) {
        return bad;
    }
    let said = answer.map(|answer| format!("said {answer}"));
    let (is, word, more) = match end {
        End::Done(took) => ("up_to_date", "done", Some(seconds(*took))),
        End::Unchanged => ("up_to_date", "unchanged", None),
        End::Kept(_) => ("up_to_date", "kept", None),
        End::LeftOut(said) => (
            "skipped",
            "skipped",
            Some(format!("{} said {}", said.choice, said.answer)),
        ),
        // The others are bad, or this one, which another look explains.
        _ => ("stopped", "stopped", None),
    };
    let more: Vec<String> = said.into_iter().chain(more).collect();
    plainly(is, word, &more.join(", "))
}

/// How a step ended, if something went wrong with it or with another one that it needs.
pub fn ended_badly(step: &str, end: &End) -> Option<Value> {
    let failed = |word, took, problem| {
        let mut shown = plainly("failed", word, &format!("after {}", seconds(took)));
        shown["message"] = json!(run::message(step, problem));
        shown["seconds"] = json!(took.as_secs_f64());
        shown
    };
    match end {
        End::Failed(took, problem) => Some(failed("failed", *took, problem)),
        End::Over(took, went) => Some(failed("stopped", *took, &went.problem)),
        End::Skipped(cause) => Some(plainly("skipped", "skipped", &format!("needs {cause}"))),
        End::NotRun(why) => Some(plainly("not_run", "not run", &progress::not_run(why))),
        End::Done(_) | End::Unchanged | End::Kept(_) | End::LeftOut(_) | End::Stopped => None,
    }
}

/// The question about heavy steps. Its id is made of all that it says, so an old answer
/// does not count for another question.
pub fn asks(step: Option<&str>, steps: &[Heavy], rest: Option<&str>) -> Value {
    let text = heavy::about(steps, rest);
    let text = strip_ansi_codes(&text).into_owned();
    let names: Vec<&str> = steps.iter().map(|heavy| &heavy.step[..]).collect();
    let mut asks = json!({
        "step": step,
        "steps": names,
        "text": text.trim_end(),
        "has_rest": rest.is_some(),
    });
    asks["id"] = json!(blake3::hash(asks.to_string().as_bytes()).to_string());
    asks
}
