//! `cakrawala history`: the earlier runs of a project, how one differs from now or from
//! another one, and bringing it back.

pub mod facts;

use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cakrawala_engine::approval::visible;
use cakrawala_engine::clear::InUse;
use cakrawala_engine::ledger::{Ledger, Past};
use cakrawala_engine::limits::Limits;
use cakrawala_engine::past::back::{Back, Present};
use cakrawala_engine::past::room::{self, Room};
use cakrawala_engine::past::{self, Gave, Missing, Other, Results};
use cakrawala_engine::project::{self, Project, command};
use cakrawala_engine::proposal::compare::Comparing;
use cakrawala_engine::recipe::Data;
use cakrawala_engine::store::Store;
use cakrawala_engine::wires;

use self::facts::{Changed, List, Moved, Old, Reads, Row, Texts};
use crate::ask::Piece;
use crate::board::parts::Glances;
use crate::board::state::Seen;
use crate::preflight::coloured;
use crate::proposal::{Sides, compared_in_words, lines, listed};
use crate::show::{self, To, count, plain, seconds, size, when};
use crate::{ask, diff, engine, progress, use_logins, wallet};

/// Like the other screens that say how results differ. `main` turns the colours off if nobody
/// sees them.
const TO: To = To::Errors;

#[derive(clap::Args)]
pub struct Options {
    /// The number of a run. Without it, all are listed
    run: Option<String>,
    /// The folder that contains cakrawala.toml
    #[arg(default_value = ".")]
    folder: PathBuf,
    /// Compare it with this run instead of the project as it is now
    #[arg(long, value_name = "RUN", requires = "run")]
    with: Option<i64>,
    /// Write the files of the project as they were in that run
    #[arg(long, requires = "run", conflicts_with = "with")]
    back: bool,
    /// Keep the results of that run for good
    #[arg(long, requires = "run", conflicts_with_all = ["with", "back"])]
    star: bool,
    /// Do not keep them for good any more
    #[arg(long, requires = "run", conflicts_with_all = ["with", "back", "star"])]
    unstar: bool,
    /// List the runs from before this one
    #[arg(long, value_name = "RUN")]
    before: Option<i64>,
    /// How much space results of earlier runs may take, such as 20GB, or none. Above that,
    /// those go first that are quick to make again
    #[arg(long, value_name = "SIZE")]
    limit: Option<String>,
}

pub fn main(options: Options) -> bool {
    if !std::io::stdout().is_terminal() {
        console::set_colors_enabled_stderr(false);
        show::never_break_lines();
    }
    let done = history(options);
    if let Err(message) = &done {
        eprintln!("{}", plain(message));
    }
    done.is_ok_and(|done| done)
}

fn history(options: Options) -> Result<bool, String> {
    let (run, folder) = what(options.run, options.folder);
    if show::no_project(&folder) {
        return Ok(false);
    }
    let folder = &folder;
    if let Some(limit) = &options.limit {
        return set_limit(folder, limit).map(|()| true);
    }
    let Some(run) = run else {
        println!("{}", all(folder, options.before)?);
        return Ok(true);
    };
    let run = number(&run)?;
    if options.star || options.unstar {
        println!("{}", star(folder, run, options.star)?);
    } else if options.back {
        println!("{}", bring_back(folder, run)?);
    } else {
        println!("{}", one(folder, run, options.with)?);
    }
    Ok(true)
}

/// One word can also be the folder, as in the other commands.
fn what(run: Option<String>, folder: PathBuf) -> (Option<String>, PathBuf) {
    match run {
        Some(run) if run.parse::<i64>().is_err() && Path::new(&run).is_dir() => (None, run.into()),
        run => (run, folder),
    }
}

fn number(run: &str) -> Result<i64, String> {
    run.parse()
        .map_err(|_| format!("`{}` is not the number of a run", visible(run)))
}

fn unreadable(error: impl std::fmt::Display) -> String {
    format!("could not read the history: {error}")
}

fn open(folder: &Path) -> Result<(Store, Ledger), String> {
    let store = Store::new(folder);
    let ledger = Ledger::open(&store).map_err(unreadable)?;
    Ok((store, ledger))
}

fn set_limit(folder: &Path, limit: &str) -> Result<(), String> {
    let (store, ledger) = open(folder)?;
    room::set_limit(&store, limit).map_err(|why| format!("`--limit {}` {why}", visible(limit)))?;
    println!("{}", room(&store, &ledger));
    let too_much = room::limit(&store)
        .zip(Room::look(&store, &ledger).ok())
        .is_some_and(|(most, room)| room.bytes > most);
    if too_much {
        println!("The next run deletes what is too much, first what is quick to make again.");
    }
    Ok(())
}

/// Such as `Results of earlier runs take 2 MB of 5 GB`.
fn room(store: &Store, ledger: &Ledger) -> String {
    let Ok(room) = Room::look(store, ledger) else {
        return String::new();
    };
    let of = match room::limit(store) {
        Some(most) => format!(" of {}", size(most as f64)),
        None => ", without a limit".to_owned(),
    };
    let stars = match room.stars {
        0 => String::new(),
        stars => format!(", {} of it for runs with a star", size(stars as f64)),
    };
    format!(
        "Results of earlier runs take {}{of}{stars}",
        size(room.bytes as f64)
    )
}

/// Deletes results of earlier runs if they take too much space, and says so. The work is
/// done by then, so what does not go is no failure.
pub fn make_room(store: &Store, in_use: &InUse) -> Option<String> {
    let ledger = Ledger::open(store).ok()?;
    let room::Freed {
        results,
        bytes,
        most,
    } = room::make(store, &ledger, in_use).ok()??;
    Some(format!(
        "Results of earlier runs took more than {}, so {} went that can be made again ({})",
        size(most as f64),
        count(results, "old result"),
        size(bytes as f64)
    ))
}

/// What the steps use right after a run, if that has to be known because old results take too
/// much space.
pub fn in_use(project: &Project, data: &Data, store: &Store, ledger: &Ledger) -> Option<InUse> {
    let is_tight = room::is_tight(store);
    is_tight.then(|| InUse::look(project, data, store, ledger).ok())?
}

/// The project as it is now. Nothing if it has mistakes.
fn present(folder: &Path) -> Option<Project> {
    let mut project = project::load_without_data(folder).ok()?;
    use_logins(&mut project);
    Some(project)
}

/// Whether this is the newest run and it goes on. Nobody knows that about the one of an agent.
fn goes_on(past: &Past, store: &Store, ledger: &Ledger) -> bool {
    let is_open = past.took.is_none() && past.before.is_none();
    let newest = || ledger.pasts(None, 1).ok()?.pop().map(|past| past.id);
    is_open && newest() == Some(past.id) && store.is_running()
}

fn all(folder: &Path, before: Option<i64>) -> Result<String, String> {
    let (store, ledger) = open(folder)?;
    let now = present(folder);
    // Without a yes, only the files are compared.
    let is_trusted = now.as_ref().is_some_and(ask::is_trusted);
    let engine = engine()?;
    let known = Mutex::<Glances>::default();
    let reads = Reads {
        store: &store,
        engine: &engine,
        known: &known,
        stop: &AtomicBool::new(false),
        is_trusted,
        most: Duration::from_secs(3),
    };
    let List { rows, has_more } = facts::list(now.as_ref(), before, &ledger, reads)?;
    let Some(last) = rows.last() else {
        return Ok(match before {
            Some(_) => "There are no runs before that one".to_owned(),
            None if past::has_run(&ledger).map_err(unreadable)? => {
                "The history was cleared, and nothing has run since".to_owned()
            }
            None => "This project has not run yet".to_owned(),
        });
    };
    let mut text = String::new();
    let mut day = String::new();
    let widest = rows.iter().map(|row| row.past.id.to_string().len()).max();
    let widest = widest.unwrap_or(1);
    for row in &rows {
        let at = when(row.past.started);
        let (its_day, time) = at.rsplit_once(' ').unwrap_or(("", &at));
        if day != its_day {
            its_day.clone_into(&mut day);
            let mut letters = its_day.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            let title: String = first.chain(letters).collect();
            text += &format!("\n{}\n", TO.bold(title));
        }
        let is_running = goes_on(&row.past, &store, &ledger);
        text += &line(row, widest, time, is_running);
    }
    if has_more {
        let older = command(&format!("history --before {}", last.past.id), folder);
        text += &format!("\nOlder ones: {older}\n");
    }
    let look = command("history NUMBER", folder);
    text += &format!("\n{}\nLook at one: {look}", room(&store, &ledger));
    Ok(text.trim_start_matches('\n').to_owned())
}

fn line(row: &Row, widest: usize, time: &str, is_running: bool) -> String {
    let star = match row.past.has_star {
        true => TO.yellow("★").to_string(),
        false => " ".to_owned(),
    };
    let colour = |pieces: &Vec<Piece>| pieces.iter().map(Piece::in_colour).collect::<String>();
    let changes: Vec<String> = row.changes.iter().map(colour).collect();
    let bad = row.bad.iter().map(|bad| TO.red(bad).to_string());
    let mut end = Vec::new();
    match is_running {
        true => end.push(TO.blue("running").to_string()),
        false => end.extend(cost(&row.past)),
    }
    if row.is_now {
        end.push(TO.grey("as it is now").to_string());
    }
    let first: Vec<String> = [changes.join(", ")].into_iter().chain(bad).collect();
    let mut text = format!(
        "  {:>widest$}  {time} {star} {}",
        row.past.id,
        first.join(", ")
    );
    if !end.is_empty() {
        text += &format!("  {}", end.join(", "));
    }
    text.push('\n');
    let values: Vec<String> = row.values.iter().flatten().map(value).collect();
    if !values.is_empty() {
        text += &format!("  {:widest$}          {}\n", "", values.join(", "));
    }
    text
}

fn value(moved: &Moved) -> String {
    let name = TO.grey(format!("{}:", moved.name));
    match &moved.before {
        Some(before) => format!("{name} {before} → {}", TO.yellow(&moved.now)),
        None => format!("{name} {}", moved.now),
    }
}

/// Such as `4 s, light`.
fn cost(past: &Past) -> Option<String> {
    if past.before.is_some() {
        return None;
    }
    let Some(took) = past.took else {
        return Some(TO.yellow("broke off").to_string());
    };
    let took = TO.grey(seconds(took));
    Some(match past.grade {
        Some(grade) => format!("{took}, {}", coloured(grade, TO)),
        None => took.to_string(),
    })
}

fn star(folder: &Path, run: i64, has_star: bool) -> Result<String, String> {
    let (_, mut ledger) = open(folder)?;
    let is_there = ledger.star(run, has_star).map_err(unreadable)?;
    if !is_there {
        return Err(format!("there is no run {run}"));
    }
    Ok(match has_star {
        true => format!("Run {run} has a star, so its results are kept for good"),
        false => format!("Run {run} has no star any more"),
    })
}

/// One of the two that are compared.
struct Side<'a> {
    name: String,
    texts: Texts,
    /// Nothing if it has mistakes.
    project: Option<&'a Project>,
    results: Results,
    /// See `Gave`.
    keys: BTreeMap<String, String>,
    /// Whether the user allowed to look at its results.
    is_shown: bool,
}

impl<'a> Side<'a> {
    /// `is_trusted` is whether the user said yes to the project as it is now. While that has
    /// mistakes, an earlier yes to the same counts.
    fn new(old: &'a Old, folder: &Path, store: &Store, is_trusted: bool) -> Result<Self, String> {
        let is_allowed = |project| {
            let approved = ask::of_copy(project, folder);
            approved.is_ok_and(|approved| approved.is_some())
        };
        let is_shown = is_trusted || old.project().is_some_and(is_allowed);
        let (results, keys) = match is_shown {
            true => (old.results(store), past::keys(&old.steps)),
            false => Default::default(),
        };
        Ok(Self {
            name: format!("run {}", old.past.id),
            texts: old.texts(store)?,
            project: old.project(),
            results,
            keys,
            is_shown,
        })
    }

    /// The project now, with what fits to it, or what it gave last.
    fn now(folder: &Path, seen: &'a Seen, like: &Texts) -> Self {
        let results = seen.all_results();
        let results = results.map(|(step, results)| (step.clone(), results.clone()));
        Self {
            name: "now".to_owned(),
            texts: facts::texts_now(folder, seen.project.as_ref(), like),
            project: seen.project.as_ref(),
            results: results.collect(),
            keys: BTreeMap::new(),
            is_shown: seen.is_trusted,
        }
    }

    fn gave(&self) -> Option<Gave<'_>> {
        Some(Gave {
            project: self.project?,
            results: &self.results,
            keys: &self.keys,
        })
    }
}

fn one(folder: &Path, run: i64, with: Option<i64>) -> Result<String, String> {
    let (store, ledger) = open(folder)?;
    let old = Old::open(folder, &store, &ledger, run)?;
    let is_trusted = match &present(folder) {
        // Results are of the data, and the project can be from somebody else.
        Some(project) => ask::approval_to_look(project).map(|_| true)?,
        None => false,
    };
    if goes_on(&old.past, &store, &ledger) {
        let more = "It is still running, so only the steps that ended are here.";
        return Ok(format!("{}\n{}", about(&old), TO.yellow(more)));
    }
    let engine = engine()?;
    let stop = AtomicBool::new(false);
    let with_other = with.map(|other| Old::open(folder, &store, &ledger, other));
    let with_other = with_other.transpose()?;
    let seen = match with {
        Some(_) => None,
        None => Some(Seen::new(folder, &engine, &stop)),
    };
    // Nothing may be deleted while it is read.
    let _in_use = store.in_use().map_err(unreadable)?;
    let side = |old| Side::new(old, folder, &store, is_trusted);
    let mine = side(&old)?;
    let sides = match (&with_other, &seen) {
        // The older one first.
        (Some(other), _) if other.past.id < run => [side(other)?, mine],
        (Some(other), _) => [mine, side(other)?],
        (None, Some(seen)) => {
            let now = Side::now(folder, seen, &mine.texts);
            [mine, now]
        }
        (None, None) => return Ok(about(&old)),
    };
    let comparing = Comparing::new(&store, &engine, Limits::default(), &stop);
    let mut text = about(&old);
    text += &between(sides, &comparing)?;
    if with.is_none() {
        let back = command(&format!("history {run} --back"), folder);
        text += &format!("\nTo bring it back: {back}");
    }
    Ok(text.trim_end().to_owned())
}

/// When a run was, and how each step stood at its end.
fn about(old: &Old) -> String {
    let past = &old.past;
    let title = TO.bold(format!("Run {}", past.id));
    let mut text = format!("{title}  {}", TO.grey(when(past.started)));
    if past.has_star {
        text += &format!(" {}", TO.yellow("★"));
    }
    text += &cost(past)
        .map(|cost| format!(", {cost}"))
        .unwrap_or_default();
    if let Some(back) = past.before {
        text += &format!("\nWhat you had before you brought back run {back}");
    }
    text += "\n\n";
    let rows = old.in_order().map(|step| {
        let (word, more) = facts::in_a_word(step);
        let word = match word {
            "done" => TO.green(word).to_string(),
            "failed" | "stopped" => TO.red(word).to_string(),
            word => TO.grey(word).to_string(),
        };
        vec![visible(&step.node), word, more]
    });
    text += &lines(&rows.collect::<Vec<_>>(), 2);
    for step in &old.steps {
        if let Some(why) = facts::why_failed(step) {
            text += &format!("\n{}: {why}\n", TO.red(visible(&step.node)));
        }
    }
    text
}

/// What is different between the two: the files first, and then what the steps gave.
fn between([before, now]: [Side<'_>; 2], comparing: &Comparing<'_>) -> Result<String, String> {
    let names = format!("{} → {}", before.name, now.name);
    let only = [&before.name, &now.name].map(|name| match &name[..] {
        "now" => "only now".to_owned(),
        name => format!("only in {name}"),
    });
    let sides = Sides {
        before: &only[0],
        now: &only[1],
    };
    let is_shown = before.is_shown && now.is_shown;
    let has_mistakes = now.project.is_none();
    let others = match before.gave().zip(now.gave()).filter(|_| is_shown) {
        Some((one, other)) => {
            let found = past::compare(one, other, comparing);
            found.map_err(|failure| failure.message)?
        }
        None => Vec::new(),
    };
    let changed = facts::changed(before.texts, now.texts);
    if changed.is_empty() && others.is_empty() && (is_shown || has_mistakes) {
        return Ok(format!("\n{names}: nothing is different\n"));
    }
    let mut text = format!("\n{}\n", TO.bold(&names));
    for file in &changed {
        text += &format!("\n{}", of_file(file, sides));
    }
    if has_mistakes {
        let mistakes = "The project has mistakes now, so its results are not compared";
        text += &format!("\n{}\n", TO.yellow(mistakes));
    } else if !is_shown {
        let not = "The results are not compared, because nobody has allowed this project yet";
        text += &format!("\n{}\n", TO.yellow(not));
    }
    let name = |other: &Other| match &other.output {
        Some(output) => visible(&format!("{}.{output}", other.step)),
        None => visible(&other.step),
    };
    let width = others.iter().map(|other| name(other).len()).max();
    let width = width.unwrap_or(0);
    if !others.is_empty() {
        text += "\nResults:\n";
    }
    for other in &others {
        let room = TO.width().saturating_sub(width + 4);
        let (line, below) = match &other.found {
            Ok(compared) => match facts::two_values(compared) {
                Some((before, now)) => (format!("{before} → {}", TO.yellow(now)), Vec::new()),
                None => compared_in_words(compared, room, sides),
            },
            Err(why) => (TO.grey(missing(why, sides)).to_string(), Vec::new()),
        };
        text += &format!("  {:<width$}  {line}\n", name(other));
        for line in below {
            text += &format!("  {:<width$}  {line}\n", "");
        }
    }
    Ok(text)
}

/// Why two results were not compared.
pub fn missing(why: &Missing, sides: Sides<'_>) -> String {
    match why {
        Missing::Gone => sides.before.to_owned(),
        Missing::New => sides.now.to_owned(),
        Missing::Before => format!("has a result {}", sides.now),
        Missing::Now => format!("has a result {}", sides.before),
        Missing::Both => "there is no result of either any more".to_owned(),
        Missing::Failed(why) => format!("could not be compared: {}", plain(why)),
    }
}

fn of_file(file: &Changed, sides: Sides<'_>) -> String {
    let name = TO.bold(visible(&file.file));
    let only = match (&file.before, &file.now) {
        (None, Some(text)) => Some((sides.now, text)),
        (Some(text), None) => Some((sides.before, text)),
        _ => None,
    };
    if let Some((only, text)) = only {
        let lines = facts::lines(Some(text)).map(|lines| lines.len());
        let lines = lines.map(|lines| format!(", {}", count(lines, "line")));
        let more = format!("{only}{}", lines.unwrap_or_default());
        return format!("{name}  {}\n", TO.yellow(more));
    }
    let texts = [&file.before, &file.now];
    let [Some(before), Some(now)] = texts.map(|text| facts::lines(text.as_deref())) else {
        return format!("{name}  is different, and not text\n");
    };
    let shown = diff::show(&before, &now, TO);
    let shown = match shown.is_empty() {
        true => "  only the ends of lines are different".to_owned(),
        false => shown.join("\n"),
    };
    format!("{name}\n{shown}\n")
}

fn bring_back(folder: &Path, run: i64) -> Result<String, String> {
    let (store, mut ledger) = open(folder)?;
    let old = Old::open(folder, &store, &ledger, run)?;
    let project = old
        .project()
        .ok_or_else(|| format!("run {run} was a project with mistakes"))?;
    let home = ask::home()?;
    let now = present(folder);
    let engine = engine()?;
    let plan = |now: Option<&Project>| {
        // What it gave is only known, and only kept, when it is about to change.
        let present = Present {
            folder,
            project: now,
            data: None,
        };
        Back::new(&old.past, &old.version, project, present, &store)
    };
    let back = plan(now.as_ref())?;
    if back.is_empty() {
        return Ok(format!(
            "The project is the same as in run {run}, so there is nothing to bring back"
        ));
    }
    let texts = old.texts(&store)?;
    let (changes, new) = back.files();
    let is_written =
        |file: &Changed| changes.contains(&&file.file[..]) || new.contains(&&file.file[..]);
    let at = when(old.past.started);
    let mut text = format!("Bring back the project of {at} (run {run})?\n");
    for file in facts::changed(facts::texts_now(folder, now.as_ref(), &texts), texts) {
        if is_written(&file) {
            text += &format!("\n{}", in_place(&file));
        }
    }
    text += &format!("\n{}", around(&back));
    text += &format!(
        "{}\n",
        facts::fits(project, folder, &store, &engine).in_words()
    );
    let is_agent = wallet::is_from_an_agent();
    if is_agent || !ask::can_answer() || !std::io::stdout().is_terminal() {
        let again = command(&format!("history {run} --back"), folder);
        return Ok(match is_agent {
            true => format!("{text}\nAn agent started this, and only you can bring a run back"),
            false => {
                format!("{text}\nNothing was changed. To do it, run this in a terminal: {again}")
            }
        });
    }
    println!("{text}");
    eprint!("Bring it back? [y/N] ");
    if !ask::yes() {
        return Ok("Nothing was changed".to_owned());
    }
    // The question can have been open for a while. What nobody has seen is not changed.
    let asked = back.id();
    let now = present(folder);
    let back = plan(now.as_ref())?;
    if back.id() != asked {
        let again = command(&format!("history {run} --back"), folder);
        return Err(format!(
            "nothing was changed, because the project has changed since. Look at it again: {again}"
        ));
    }
    let data = now.as_ref().filter(|project| ask::is_trusted(project));
    let data = data.and_then(|project| {
        let approved = ask::approval(project, false).ok()?;
        let stop = AtomicBool::new(false);
        Some(progress::look(
            project, &store, &engine, &approved, &stop, None,
        ))
    });
    let present = Present {
        folder,
        project: now.as_ref(),
        data: data.as_ref(),
    };
    back.write(&home, present, &store, &mut ledger)?;
    let kept = ledger.pasts(None, 1).map_err(unreadable)?.pop();
    let undo = kept.filter(|kept| kept.before.is_some()).map(|kept| {
        let undo = command(&format!("history {} --back", kept.id), folder);
        format!("\nTo undo this: {undo}")
    });
    Ok(format!(
        "{} is as it was in run {run}{}",
        visible(&project.name),
        undo.unwrap_or_default()
    ))
}

/// The same as `of_file`, for what would be written.
fn in_place(file: &Changed) -> String {
    match &file.before {
        Some(_) => of_file(
            file,
            Sides {
                before: "",
                now: "",
            },
        ),
        None => format!("{}  comes back\n", TO.bold(visible(&file.file))),
    }
}

/// What else to know before the answer.
fn around(back: &Back) -> String {
    let named = |names: &std::collections::BTreeSet<String>| {
        let names: Vec<String> = names.iter().map(|name| visible(name)).collect();
        listed(&names.iter().map(|name| &name[..]).collect::<Vec<_>>())
    };
    let mut text = String::new();
    let cards = back.files();
    let cards = [cards.0, cards.1].concat();
    let of_board = cards.iter().filter(|file| file.starts_with("layout/"));
    let (wires, cards): (Vec<&&str>, Vec<_>) = of_board.partition(|file| wires::is_file(file));
    if !cards.is_empty() {
        text += &format!(
            "{} on the board goes back to its place\n",
            count(cards.len(), "card")
        );
    }
    if !wires.is_empty() {
        text += &format!(
            "{} on the board {}\n",
            count(wires.len(), "wire"),
            match wires.len() {
                1 => "gets back the colour that it had",
                _ => "get back the colours that they had",
            }
        );
    }
    if !back.missing.is_empty() {
        let not = TO.yellow("Not in the history, so they stay as they are:");
        text += &format!("{not} {}\n", named(&back.missing));
    }
    if !back.stays.is_empty() {
        text += &format!("Newer files that stay: {}\n", named(&back.stays));
    }
    text + "What you have now is kept in the history\n"
}
