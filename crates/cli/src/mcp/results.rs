//! What `run`, `get_run` and `read_rows` answer: how a run goes, how it ended, and the
//! first rows of what came out.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cakrawala_engine::agent::{
    Agent, Asking, Ending, NoRows, NoRun, Rows, Run, RunNow, StepNow, StepState,
};
use cakrawala_engine::choice::Said;
use cakrawala_engine::complexity::Starting;
use cakrawala_engine::flow::{End, NotRun};
use cakrawala_engine::limits::{Over, SetBy, time_in_words};
use cakrawala_engine::paid::{Dearest, Heaviest, Mostly};
use cakrawala_engine::progress::Progress;
use cakrawala_engine::wallet::Refused;
use console::strip_ansi_codes;
use serde_json::{Number, Value};

use super::answer::{Json, LONGEST, Map, cell, said, text};
use super::tools::{
    Answered, Arguments, MOST_WAIT, NOTE, ask_user, is_data, left_text, needs, no_name, no_wallet,
    one_problem, open, own_project, problem, problems, rows_are_off, without_values,
};
use crate::show::{self, number, seconds, size};

/// How long to wait for the end after asking for it.
const PATIENCE: Duration = Duration::from_secs(10);

/// How many characters all printed lines of an answer have together.
const PRINTED: usize = 4000;

/// Room for everything around the rows of an answer.
const AROUND: usize = 300;

/// No column gets shorter than this. If they still do not fit, there are fewer.
const SHORTEST: usize = 40;

/// Starts a run. It pays for itself, so its question does not end with this call.
pub(super) fn run(agent: &Arc<Agent>, gave_up: &AtomicBool, mut arguments: Arguments) -> Answered {
    let asking = agent.ask(Arc::default());
    let asking = asking.map_err(|refused| no_wallet(agent, &refused).parts)?;
    let branch = arguments.needed("branch")?;
    let steps = arguments.names("steps")?;
    let wait = arguments.wait(MOST_WAIT)?;
    arguments.end("run")?;
    let until = Instant::now() + wait;
    let branch = open(&asking, &branch)?;
    let run = asking.run(branch, steps);
    let run = run.map_err(|why| no_run(agent, &why))?;
    run.wait(until, gave_up);
    if gave_up.load(Ordering::Relaxed) {
        // Nobody heard its name, so nobody could stop it later.
        run.stop();
    }
    show(agent, &run)
}

/// Costs nothing, because it only says what this server knows already.
pub(super) fn get_run(
    agent: &Arc<Agent>,
    gave_up: &AtomicBool,
    mut arguments: Arguments,
) -> Answered {
    let name = arguments.needed("run")?;
    let wait = arguments.wait(0)?;
    let stop = arguments.is_set("stop")?;
    arguments.end("get_run")?;
    let Some(run) = agent.run_named(&name) else {
        // As every other tool, before it says anything.
        agent
            .left()
            .map_err(|refused| no_wallet(agent, &refused).parts)?;
        let runs: Vec<Json> = agent.runs().iter().map(said).collect();
        let todo = match runs.is_empty() {
            true => "run a branch first. Runs of an earlier server are not known here",
            false => "use a name from `runs`",
        };
        return Err(problem(format!("there is no run `{name}`"), todo).with_list("runs", runs));
    };
    let wait = match stop {
        true => {
            run.stop();
            wait.max(PATIENCE)
        }
        false => wait,
    };
    run.wait(Instant::now() + wait, gave_up);
    show(agent, &run)
}

/// An error if the agent has something to repair.
fn show(agent: &Agent, run: &Run) -> Answered {
    let now = run.now();
    let state = state(&now);
    let map = Map::new()
        .with("run", said(&run.name))
        .with("branch", said(&run.branch))
        .with("state", said(state));
    let left = match agent.left() {
        Ok(left) => left_text(left),
        // The user took the wallet away, so nothing about the project is said any more.
        Err(refused) => return Err(map.and(no_wallet(agent, &refused).parts)),
    };
    if let Some(Ending::Refused(why)) = &now.ended {
        let map = map.and(no_run(agent, why));
        return match why {
            NoRun::Stopped => Ok(map),
            _ => Err(map),
        };
    }
    let mut map = map.with("took", said(seconds(now.took)));
    let mut todo = None;
    match &now.ended {
        Some(Ending::Ran {
            price,
            ended_by,
            ended_at,
            at_python,
            ..
        }) => {
            map = map.with("price", said(size(*price as f64)));
            if let Some(refused) = ended_by {
                map = map.with("why", said(why_ended(refused, ended_at.as_deref())));
                todo = Some(match (refused, at_python) {
                    (Refused::DataUsedUp, true) => LOADED,
                    _ => "stop and tell the user, because only the user can fill the wallet",
                });
            }
        }
        _ => map = map.with("next", said("get_run with `wait`")),
    }
    let mut steps: Vec<&StepNow> = now.steps.iter().collect();
    // If the answer has to be cut, these have to stay.
    steps.sort_by_key(|step| match &step.state {
        StepState::Ended(End::Failed(..) | End::Over(..) | End::NotRun(_), _) => 0,
        StepState::Running(..) => 1,
        StepState::Ended(End::Stopped, _) => 2,
        _ => 3,
    });
    let mut room = PRINTED;
    let steps: Vec<Json> = steps
        .iter()
        .map(|step| about(step, &mut room).into())
        .collect();
    let map = map
        .with("steps", steps)
        .with("left", left)
        .with_some("do", todo.map(said));
    match state == "failed" || todo.is_some() {
        true => Err(map),
        false => Ok(map),
    }
}

/// Nobody can tell whether it was that or the work of the step.
const LOADED: &str = "stop and tell the user, because only the user can fill the wallet. \
    Starting Python and loading packages costs data too, with `for_each` for each file again. So \
    a query, fewer starts or fewer packages can need less";

/// Such as `2 GB of the price, to start Python and load any packages`, as `loading`. What
/// it says is also true for a step without packages.
pub(super) fn loading(starting: Starting, of: &str) -> Option<Json> {
    let times = match starting.times {
        0 | 1 => String::new(),
        times => format!(" {} times", number(times as f64)),
    };
    let bytes = size(starting.loading);
    (starting.loading > 0.0).then(|| {
        said(format!(
            "{bytes} {of}, to start Python{times} and load any packages"
        ))
    })
}

/// The same as `reading`, unless it is so little that nobody would miss it in the sum.
pub(super) fn reading(starting: Starting, of: &str) -> Option<Json> {
    const LITTLE: f64 = 0.01;
    let bytes = size(starting.reading);
    (starting.reading > starting.loading * LITTLE)
        .then(|| said(format!("{bytes} {of}, to read tables into Python")))
}

/// Adds the step that costs the most to a price, if `heaviest` names another one.
pub(super) fn with_dearest(
    price: String,
    heaviest: Option<&Heaviest>,
    dearest: Option<&Dearest>,
) -> String {
    match (heaviest, dearest) {
        (Some(heaviest), Some(dearest)) if heaviest.step != dearest.step => {
            let most = size(dearest.price as f64);
            format!("{price}, {most} of it for {}", dearest.step)
        }
        _ => price,
    }
}

/// What helps if a step costs more than there is.
pub(super) fn cheaper(step: &Dearest) -> String {
    let name = &step.step;
    match step.mostly() {
        Some(Mostly::Loads) => {
            format!("load fewer packages in {name} if it loads any, or do {name} in a query")
        }
        Some(Mostly::LoadsAgain) => format!(
            "start Python once for all files of {name}, without `for_each`, or do {name} in a query"
        ),
        Some(Mostly::Reads) => {
            format!("give {name} fewer rows or columns, or do {name} in a query")
        }
        None => format!("make {name} lighter"),
    }
}

fn state(now: &RunNow) -> &'static str {
    let has = |is: fn(&End) -> bool| {
        let mut steps = now.steps.iter();
        steps.any(|step| matches!(&step.state, StepState::Ended(end, _) if is(end)))
    };
    match &now.ended {
        None if now.steps.is_empty() => "looking at the data",
        None => "running",
        Some(Ending::Refused(NoRun::Stopped)) => "stopped",
        Some(Ending::Refused(_)) => "refused",
        Some(Ending::Ran { .. }) if has(is_bad) => "failed",
        Some(Ending::Ran { .. }) if has(|end| *end == End::Stopped) => "stopped",
        Some(Ending::Ran { .. }) => "done",
    }
}

/// Whether the agent has something to change before it runs this again.
fn is_bad(end: &End) -> bool {
    matches!(end, End::Failed(..) | End::Over(..) | End::NotRun(_))
}

fn why_ended(refused: &Refused, at: Option<&str>) -> String {
    match refused {
        Refused::NoTime => "the time in the wallet is used up".to_owned(),
        Refused::DataUsedUp => format!(
            "the data in the wallet ran low while {} ran",
            at.unwrap_or("a step")
        ),
        Refused::NoData { needs, left } => format!(
            "too little data was left for {}: it needs {}, and {} were there",
            at.unwrap_or("a step"),
            size(*needs as f64),
            size(*left as f64)
        ),
        Refused::NoRoom { left, .. } => format!(
            "too little data was left for {}: nobody could weigh it, and {} were there",
            at.unwrap_or("a step"),
            size(*left as f64)
        ),
        _ => "the wallet could not be used any more".to_owned(),
    }
}

/// See `agent/hidden.rs` in the engine.
const SILENT: &str = "what it says itself, because it reads a hidden file of the user";

fn about(step: &StepNow, room: &mut usize) -> Map {
    let map = Map::new().with("name", said(&step.name));
    let silent = step.is_silent.then(|| said(SILENT));
    let map = match &step.state {
        StepState::Waiting => return map.with("state", said("waiting")),
        StepState::Running(since, progress) => {
            return map
                .with("state", said("running"))
                .with("took", said(seconds(since.elapsed())))
                .with_some("progress", how_far(progress))
                .with_some("last_line", progress.printed.as_deref().map(printed))
                .with_some("not_shown", silent);
        }
        StepState::Ended(end, answer) => {
            let map = map.with("state", said(word(end)));
            let map = match end {
                End::Done(took) => map.with("took", said(seconds(*took))),
                End::Failed(took, problem) => {
                    let map = map.with("took", said(seconds(*took)));
                    let todo = match (&step.advice, problem.line) {
                        (Some(advice), _) => said(advice),
                        (None, Some(_)) => said("repair this place, then run again"),
                        (None, None) => said("repair this step, then run again"),
                    };
                    map.and(one_problem(problem)).with("do", todo)
                }
                End::Skipped(cause) => map.with("why", said(format!("it needs {cause}"))),
                End::LeftOut(Said { choice, answer }) => {
                    map.with("why", said(format!("{choice} said {answer}")))
                }
                End::Unchanged | End::Kept(_) | End::Stopped => map,
                End::Over(took, went) => {
                    let why = format!("{}, so it was stopped", how_over(went.over));
                    let kept = went.files.as_ref();
                    let kept =
                        kept.map(|files| said(format!("{} of {} files", files.done, files.all)));
                    map.with("took", said(seconds(*took)))
                        .with("why", said(why))
                        .with_some("kept", kept)
                        .with("do", said(under_limit(&step.name, went.over)))
                }
                End::NotRun(why) => map.and(why_not(&step.name, why)),
            };
            let has_run = !matches!(end, End::Unchanged | End::Skipped(_) | End::LeftOut(_));
            map.with_some("said", answer.map(|answer| said(answer.to_string())))
                .with_some("not_shown", silent.filter(|_| has_run))
        }
    };
    let mut lines = Vec::new();
    // The last lines say the most.
    for line in step.printed.iter().rev() {
        let line = printed(line);
        let Some(rest) = room.checked_sub(line.length() + 1) else {
            break;
        };
        *room = rest;
        lines.push(line);
    }
    lines.reverse();
    map.with_list("printed", lines)
}

/// Only its colours are left out. Everything else that is not text can be seen.
fn printed(line: &str) -> Json {
    text(&strip_ansi_codes(line))
}

fn word(end: &End) -> &'static str {
    match end {
        End::Unchanged => "up to date",
        End::Kept(_) => "keeps the answer of its database",
        End::Done(_) => "done",
        End::Failed(..) => "failed",
        End::Skipped(_) => "skipped",
        End::LeftOut(_) => "left out",
        End::Stopped => "stopped",
        End::Over(..) => "over a limit",
        End::NotRun(_) => "not run",
    }
}

/// Why a step did not start, and what helps.
pub(super) fn why_not(step: &str, why: &NotRun) -> Map {
    let (why, todo) = match why {
        NotRun::OverAgain {
            then: (then, _),
            now,
        } => (
            format!(
                "{} the last time, and nothing changed since",
                how_over(*then)
            ),
            under_limit(step, *now),
        ),
        // The wallet is a yes already, so nothing asks about the grade here.
        NotRun::SaidNo(grade) | NotRun::NobodyHere(grade) | NotRun::FoundOut(grade, _) => (
            format!("it is {grade}, and the user has to say yes to that"),
            format!("make {step} lighter"),
        ),
    };
    Map::new().with("why", said(why)).with("do", said(todo))
}

/// The start of a sentence about a step that went over a limit.
fn how_over(over: Over) -> String {
    let whose = match over.set_by() {
        SetBy::User => "the user's limit",
        SetBy::Computer => "the limit of this computer",
        SetBy::Project => "the limit in cakrawala.toml",
    };
    match over {
        Over::Time(limit) => format!(
            "it ran longer than {whose} of {}",
            time_in_words(limit.most)
        ),
        Over::Memory(limit) => format!(
            "it needed more memory than {whose} of {}",
            size(limit.most as f64)
        ),
        Over::Disk(limit) => format!(
            "it wrote more to disk than {whose} of {}",
            size(limit.most as f64)
        ),
        Over::Room(limit) => format!("less than {} of the disk was free", size(limit.most as f64)),
    }
}

/// What an agent can do about it itself, and what only the user can.
fn under_limit(step: &str, over: Over) -> String {
    match (over, over.set_by()) {
        (Over::Room(_), _) => {
            format!("make {step} write less, or ask the user to make room on the disk")
        }
        (_, SetBy::Project) => format!(
            "make {step} lighter, or change its `limits` in cakrawala.toml. Those of the user count too"
        ),
        _ => format!(
            "make {step} lighter. Only if that cannot be done, ask the user for a higher limit: `limits` in settings.toml"
        ),
    }
}

fn how_far(progress: &Progress) -> Option<Json> {
    if let Some(count) = &progress.count {
        let shown = show::progress(count, show::To::Errors);
        return Some(text(strip_ansi_codes(&shown).trim()));
    }
    let bytes = progress.read?;
    Some(said(format!("read all {}", size(bytes as f64))))
}

/// Why something has to be left in the wallet that is no price.
pub(super) fn no_room(step: &str, is_known: bool) -> String {
    let why = match is_known {
        true => format!("{step} pays for what it really does, which can be more than its price"),
        false => format!("nobody can be sure how much {step} needs"),
    };
    format!("{why}, so this much has to be left when it starts")
}

/// What an agent can do about that.
pub(super) fn for_room(is_known: bool) -> &'static str {
    match is_known {
        true => "run fewer `steps`. Only the user can fill the wallet",
        false => NO_ROOM,
    }
}

const NO_ROOM: &str = "do it in a query whose weight `preflight` knows, or run fewer `steps`. A program \
    always needs this room. Only the user can fill the wallet";

/// Why nothing ran, and what helps.
fn no_run(agent: &Agent, why: &NoRun) -> Map {
    let refused = |what: &str| Map::new().with("refused", said(what));
    match why {
        NoRun::NeedsUser(all) => match &all[..] {
            [only] => refused("needs the user")
                .with("why", said(&only.why))
                .with("do", ask_user(only)),
            all => refused("needs the user").with_list("needs_user", needs(all)),
        },
        NoRun::TooMuch {
            needs,
            left,
            heaviest,
            dearest,
        } => {
            let (heaviest, dearest) = (heaviest.as_ref(), dearest.as_ref());
            let todo = dearest.map_or("make it lighter".to_owned(), cheaper);
            let about = heaviest.map(|heaviest| {
                let growth = heaviest.growth.map(|growth| format!(", {growth}"));
                let weight = size(heaviest.weight as f64);
                let growth = growth.unwrap_or_default();
                said(format!("{}, {weight}{growth}", heaviest.step))
            });
            let needs = with_dearest(size(*needs as f64), heaviest, dearest);
            let starting = dearest.map(|step| (step.starting, format!("for {}", step.step)));
            let starting = starting.as_ref();
            refused("over the wallet")
                .with("needs", said(needs))
                .with_some("loading", starting.and_then(|(it, of)| loading(*it, of)))
                .with_some("reading", starting.and_then(|(it, of)| reading(*it, of)))
                .with("left", said(size(*left as f64)))
                .with_some("heaviest", about)
                .with(
                    "do",
                    said(format!(
                        "{todo}, or run fewer `steps`. Only the user can fill the wallet"
                    )),
                )
        }
        NoRun::NoRoom {
            needs,
            left,
            step,
            is_known,
        } => refused("over the wallet")
            .with("needs", said(size(*needs as f64)))
            .with("left", said(size(*left as f64)))
            .with("why", said(no_room(step, *is_known)))
            .with("do", said(for_room(*is_known))),
        NoRun::Unpaid(refused) => no_wallet(agent, refused).parts,
        NoRun::Mistakes(all) => problems(all),
        NoRun::NoStep(name, steps) => no_name(name, steps.iter().map(|step| &step[..])),
        NoRun::Stopped => Map::new().with("why", said("it was stopped before anything ran")),
        NoRun::Because(reason) => problem(
            reason,
            "wait with get_run if something runs, or tell the user if you cannot change it",
        ),
    }
}

pub(super) fn read_rows(_: &Arc<Agent>, asking: &Asking, mut arguments: Arguments) -> Answered {
    let wanted = arguments.needed("step")?;
    let branch = arguments.text("branch")?;
    let columns = arguments.names("columns")?;
    arguments.end("read_rows")?;
    let (name, output) = match wanted.split_once('.') {
        Some((name, output)) => (name, Some(output)),
        None => (&wanted[..], None),
    };
    let mut own = own_project(asking)?;
    let mut copy = None;
    if let Some(name) = &branch {
        let branch = open(asking, name)?;
        let project = asking.load(&branch).map_err(|all| problems(&all))?;
        copy = Some((branch, project));
    }
    let project = copy.as_mut().map_or(&mut own, |(_, project)| project);
    if project
        .nodes
        .iter()
        .any(|node| node.name == name && !is_data(node))
    {
        // As in a run of this step, which then has a result of its own.
        project.keep(name);
    }
    let of = copy.as_ref().map(|(branch, project)| (branch, project));
    let found = asking.rows(&own, of, name, output, &columns);
    found.map(|rows| table(&rows)).map_err(|why| {
        let project = of.map_or(&own, |(_, project)| project);
        no_rows(
            why,
            &wanted,
            branch.is_some(),
            project.nodes.iter().map(|node| &node.name[..]),
        )
    })
}

fn no_rows<'a>(
    why: NoRows,
    name: &str,
    in_branch: bool,
    nodes: impl Iterator<Item = &'a str>,
) -> Map {
    match why {
        NoRows::Off => rows_are_off(),
        NoRows::NeedsUser(all) => Map::new()
            .with("refused", said("needs the user"))
            .with_list("needs_user", needs(&all)),
        NoRows::NoNode => no_name(name, nodes),
        NoRows::WhichOne(outputs) => {
            let step = name.split('.').next().unwrap_or(name);
            let names = outputs.iter().map(|output| format!("{step}.{output}"));
            let names: Vec<String> = names.collect();
            problem(
                format!("`{name}` is not one table"),
                format!("use one of these as `step`: {}", names.join(", ")),
            )
        }
        NoRows::NoResult => problem(
            format!("`{name}` has no result yet for the files as they are now"),
            match in_branch {
                true => "run it first, with its name in `steps`",
                false => "start_branch and run it there, or read the data that it uses",
            },
        ),
        NoRows::Because(reason) => problem(
            reason,
            "use a data node or a step that gives a table, and look at it for its columns",
        ),
    }
}

/// As many columns and rows as fit. An answer that is cut somewhere else could leave a
/// value without its column.
fn table(found: &Rows) -> Map {
    let mut shown = found.columns.len();
    let mut longest = 200;
    let (names, rows) = loop {
        let names = found.columns[..shown].iter();
        let names = names.map(|(name, _)| cell(name, longest));
        let names = Json::List(names.collect());
        let rows = found.rows.iter().map(|row| {
            let cells = found.columns.iter().zip(row).take(shown);
            let cells = cells.map(|((_, kind), value)| as_json(kind, value.as_deref(), longest));
            Json::List(cells.collect())
        });
        let rows: Vec<Json> = rows.collect();
        let largest = rows.iter().map(Json::length).max().unwrap_or(0);
        if names.length() + largest + AROUND <= LONGEST || shown == 1 {
            break (names, rows);
        }
        match longest / 2 >= SHORTEST {
            true => longest /= 2,
            false => shown = (shown * 3 / 4).max(1),
        }
    };
    let mut room = LONGEST - AROUND - names.length();
    let mut fitting = Vec::new();
    for row in rows {
        let Some(rest) = room.checked_sub(row.length() + 1) else {
            break;
        };
        room = rest;
        fitting.push(row);
    }
    let count = fitting.len();
    let left_out = found.all_rows.map(|all| {
        let all = usize::try_from(all).unwrap_or(usize::MAX);
        all.saturating_sub(count)
    });
    let has_more = found.has_more || count < found.rows.len();
    let more = match left_out {
        Some(0) => None,
        Some(more) => Some(Json::from(more)),
        // Counting them would mean reading everything.
        None => has_more.then_some(Json::from(true)),
    };
    let more_columns = found.more_columns + found.columns.len() - shown;
    Map::new()
        .with("note", said(NOTE))
        .with("columns", names)
        .with_some("more_columns", (more_columns > 0).then_some(more_columns))
        .with("rows", fitting)
        .with_some("more", more)
}

/// Numbers and yes or no as such, if nothing gets lost on the way. Everything else as a
/// text.
fn as_json(kind: &str, value: Option<&str>, longest: usize) -> Json {
    /// The largest whole number that every reader of JSON keeps exactly.
    const EXACT: i64 = 1 << 53;
    let Some(value) = value else {
        return Json::Value(Value::Null);
    };
    let whole = || {
        let number: i64 = value.parse().ok()?;
        (-EXACT..=EXACT).contains(&number).then(|| number.into())
    };
    let number = match without_values(kind) {
        "BOOLEAN" => return Json::Bool(value == "true"),
        "TINYINT" | "SMALLINT" | "INTEGER" | "BIGINT" | "HUGEINT" | "UTINYINT" | "USMALLINT"
        | "UINTEGER" | "UBIGINT" | "UHUGEINT" => whole(),
        "DOUBLE" => value.parse().ok().and_then(Number::from_f64),
        _ => None,
    };
    number.map_or_else(
        || cell(value, longest),
        |number| Json::Value(Value::Number(number)),
    )
}
