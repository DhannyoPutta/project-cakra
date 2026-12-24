//! `cakrawala try`: how heavy a program would be, from runs on a piece of its data.

use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use cakrawala_engine::command::Type;
use cakrawala_engine::computer;
use cakrawala_engine::guard::Guard;
use cakrawala_engine::limits::{Over, SetBy};
use cakrawala_engine::programs::Checked;
use cakrawala_engine::project::{Project, command};
use cakrawala_engine::recipe;
use cakrawala_engine::run::Context;
use cakrawala_engine::store::Store;
use cakrawala_engine::trial::{Doubt, Refused, Trial, Try};
use console::Term;

use crate::preflight::{coloured, tag};
use crate::show::{self, To, number, plain, seconds};
use crate::{ask, engine, own_program, progress};

const TO: To = To::Output;

/// How often the line about the run that is going on changes.
const TICK: Duration = Duration::from_millis(80);

pub fn attempt(folder: &Path, project: &Project, step: &str) -> Result<(), String> {
    let store = Store::new(folder);
    let unusable = |error| format!("could not use `.cakrawala`: {error}");
    // Until the end. Nothing may be deleted while it is needed.
    let in_use = store.in_use().map_err(unusable)?;
    let Some(in_use) = in_use else {
        return Err("this project is being changed right now; try again in a moment".to_owned());
    };
    let tried = attempt_with(folder, project, step, &store);
    let _ = store.sweep(in_use);
    tried
}

fn attempt_with(folder: &Path, project: &Project, step: &str, store: &Store) -> Result<(), String> {
    let unusable = |error| format!("could not use `.cakrawala`: {error}");
    let settings = ask::settings()?;
    let approved = ask::approval(project, true)?;
    let engine = engine()?;
    // Gone at the end, also after a stop.
    let scratch = store.draft().map_err(unusable)?;
    let guard = Guard::new(own_program()?).with_caches_for_now(scratch.file("cache"));
    let per_gb = ask::computer().and_then(|computer| computer.per_gb().ok());
    let per_gb = per_gb.ok_or("could not measure how fast this computer is")?;
    static STOP: AtomicBool = AtomicBool::new(false);
    ctrlc::set_handler(|| {
        // The second time, whoever pressed it does not want to wait.
        if STOP.swap(true, Ordering::Relaxed) {
            std::process::exit(130);
        }
    })
    .map_err(|error| format!("could not listen for Ctrl-C: {error}"))?;

    let data = progress::look(project, store, &engine, &approved, &STOP, None);
    let recipes = recipe::recipes(project, &data, store).map_err(unusable)?;
    let checked = Checked::of_project(project)?;
    let context = Context {
        project: &checked,
        data: &data,
        store,
        engine: &engine,
        stop: &STOP,
        limits: settings.limits(computer::limits(folder)),
        guard: &guard,
    };
    let trial = Trial::new(context, step, &recipes, per_gb);
    let trial = trial.map_err(|why| refusal(why, step, folder))?;
    let is_read = print(&format!(
        "{}: {} on a piece of {}. No result is kept.\n",
        plain(&project.name),
        TO.bold(step),
        TO.bold(&trial.input)
    ))?;
    if !is_read {
        return Ok(());
    }
    let mut over_a_limit = false;
    let mut printed = Ok(true);
    let found = watched(|show| {
        trial.run(&mut |rows| show(Some(rows)), &mut |one| {
            show(None);
            over_a_limit |= one.stopped.is_some_and(is_a_real_one);
            printed = print(&line(one));
            // Nobody would see what the next run shows.
            if printed != Ok(true) {
                STOP.store(true, Ordering::Relaxed);
            }
        })
    });
    if !printed? {
        return Ok(());
    }
    let found = found.map_err(|problem| match STOP.load(Ordering::Relaxed) {
        true => "stopped".to_owned(),
        false => format!("\n{problem}"),
    })?;

    let at_least = match found.at_least {
        Some(_) => format!("{} ", TO.yellow("at least")),
        None => String::new(),
    };
    let mut text = format!(
        "\n  All {} rows: {at_least}{} {}  {}",
        number(trial.rows as f64),
        coloured(found.amount.grade(), TO),
        tag(found.growth, TO),
        TO.yellow("learned from this try")
    );
    let why = match found.at_least {
        None => "",
        Some(Doubt::Waited) => "It mostly waited, for example for a website, and that is no work.",
        Some(Doubt::Busy) => {
            "This computer was too busy to tell whether it also waited for something, such as a website."
        }
        Some(Doubt::Unseen) => {
            "It did nothing for most of the time, and this system does not say whether it waited for its turn."
        }
        Some(Doubt::TooSlow) => "Too few of these runs came to an end in time to say more.",
        Some(Doubt::Stopped) => {
            "One of these runs was stopped, so nobody knows how much more it would be."
        }
        Some(Doubt::Alike) => "It worked about as long each time, so nobody can say more.",
    };
    let limit = "A run on all rows would probably go over that limit too.";
    let limit = if over_a_limit { limit } else { "" };
    for words in [why, limit].iter().filter(|words| !words.is_empty()) {
        text += &format!("\n  {}", TO.grey(words));
    }
    print(&text).map(|_| ())
}

/// Whether somebody still reads it. The next program in the pipe can have seen enough,
/// such as `head`.
fn print(text: &str) -> Result<bool, String> {
    match writeln!(io::stdout(), "{text}") {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(false),
        Err(error) => Err(format!("could not print: {error}")),
    }
}

/// Not the one that only ends a try, because a run does not have it.
fn is_a_real_one(over: Over) -> bool {
    !matches!(over, Over::Time(limit) if limit.set_by == SetBy::Computer)
}

/// Such as `  16,000 rows   9.9 s`.
fn line(one: &Try) -> String {
    let took = match one.stopped {
        None => TO.bold(seconds(one.took)).to_string(),
        Some(over) => {
            let why = match is_a_real_one(over) {
                true => format!(": {over}"),
                false => String::new(),
            };
            format!("{} after {}{why}", TO.red("stopped"), seconds(one.took))
        }
    };
    format!("  {}   {took}", rows(one.rows))
}

fn rows(rows: u64) -> String {
    let word = if rows == 1 { "row " } else { "rows" };
    format!("{:>7} {word}", number(rows as f64))
}

/// Shows how long the run that is going on takes. `act` gets what to call with its rows
/// when one begins, and with nothing when it has ended.
fn watched<T>(act: impl FnOnce(&dyn Fn(Option<u64>)) -> T) -> T {
    let term = Term::stderr();
    if !term.features().is_attended() {
        return act(&|_| {});
    }
    let now: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
    let has_ended = AtomicBool::new(false);
    thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            while !has_ended.load(Ordering::Relaxed) {
                thread::sleep(TICK);
                let now = now.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some((many, since)) = *now {
                    let dots = To::Errors.blue(show::dots(since));
                    let took = since.elapsed().as_secs();
                    let _ = term.write_str(&format!("\r  {}   {dots} {took} s\x1b[K", rows(many)));
                }
            }
        });
        let show = |rows: Option<u64>| {
            let mut now = now.lock().unwrap_or_else(PoisonError::into_inner);
            *now = rows.map(|rows| (rows, Instant::now()));
            let _ = term.write_str("\r\x1b[K");
        };
        let result = {
            // Also after a mistake of ours, or the thread would look on for ever.
            let _end = SetAtTheEnd(&has_ended);
            act(&show)
        };
        let _ = watcher.join();
        show(None);
        result
    })
}

struct SetAtTheEnd<'a>(&'a AtomicBool);

impl Drop for SetAtTheEnd<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn what(kind: &Type) -> String {
    match kind {
        Type::Table => "a table".to_owned(),
        Type::File(ending) => format!("a {ending} file"),
        Type::Folder => "a folder".to_owned(),
        Type::Value => "a single value".to_owned(),
        Type::Choice => "yes or no".to_owned(),
    }
}

fn refusal(why: Refused, step: &str, folder: &Path) -> String {
    let start = format!("{} cannot be tried on a piece", TO_ERRORS.bold(step));
    let command = |words: &str| TO_ERRORS.yellow(command(words, folder)).to_string();
    let first_run = "The first run will show how heavy it is.";
    match why {
        Refused::NoStep => format!("there is no node `{step}`"),
        Refused::NoProgram => format!(
            "{step} is not a program, so nothing has to run to know how heavy it is: {}",
            command("preflight --all")
        ),
        Refused::ForEach(input) => format!(
            "{step} runs once for each file of {input}, and what is done is kept. So try it with a short time: {}",
            command("run --limit time=1min")
        ),
        Refused::NoTable(None) => format!("{start}: it has no input.\n{first_run}"),
        Refused::NoTable(Some((input, kind))) => {
            format!(
                "{start}: {input} is {}, and only tables can be cut.\n{first_run}",
                what(&kind)
            )
        }
        Refused::NotReady(before) => format!(
            "{step} needs {before}, which has no result yet. This runs only what that needs: {}",
            command(&format!("run --out {before}"))
        ),
        Refused::Empty(input) => format!("{start}: {input} has no rows"),
        Refused::Other(message) => message,
    }
}

const TO_ERRORS: To = To::Errors;
