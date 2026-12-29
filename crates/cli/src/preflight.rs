//! `cakrawala preflight`, and the grade at the start of a run.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, UNIX_EPOCH};

use cakrawala_engine::approval::Approved;
use cakrawala_engine::complexity::{
    self, Amount, Axis, Basis, Grade, Growth, Learned, Load, Open, Work,
};
use cakrawala_engine::duck::Duck;
use cakrawala_engine::flow::{End, Report};
use cakrawala_engine::guess::Untold;
use cakrawala_engine::ledger::{Ledger, Outcome};
use cakrawala_engine::preflight::{self, Before, Lessons, Now, Preflight, TooMuch, Unknown, What};
use cakrawala_engine::project::{Kind, Node, Project, command};
use cakrawala_engine::proposal::Price;
use cakrawala_engine::recipe::{self, Data, Recipes};
use cakrawala_engine::status::{self, Standing};
use cakrawala_engine::store::Store;
use console::StyledObject;

use crate::show::{To, count, number, plain, seconds, short, size};
use crate::{ask, engine, guess, progress};

const TO: To = To::Output;

/// The weight line goes from 1 kB to 1 PB, with this many places for each step
/// of ten times more.
const PLACES: usize = 4;
const DECADES: usize = 12;
const START: f64 = 1e3;

/// More names than this say less than how many there are.
const MOST_NAMES: usize = 3;

/// Names of steps that are longer than this together get no column.
const WIDE: usize = 30;

/// So many steps get a bar. The others share a line.
const MOST_BARS: usize = 5;

pub fn preflight(folder: &Path, project: &Project, all: bool) -> Result<String, String> {
    let engine = engine()?;
    let never = AtomicBool::new(false);
    let store = Store::new(&project.folder);
    let approved = ask::approval(project, false).ok();
    // Comparing with earlier runs reads all data, which can take long. Before
    // the first run it would say nothing. Not knowing about an approval is no
    // reason to say nothing at all.
    let may_use_web = asks_nobody(project).unwrap_or(false);
    let is_useful = store.has_results() && may_use_web;
    let Some(known) = approved.as_ref().filter(|_| is_useful) else {
        let found = without_comparing(project, approved.as_ref(), may_use_web, &engine, &never);
        return Ok(text(folder, project, &found, None, all));
    };
    let compared = compared(project, known, &store, &engine, &never)?;
    let now = IfRunNow {
        now: Now::new(&compared.standings),
        load: compared.found.load_now(&compared.standings),
        last_time: compared.last_time.clone(),
    };
    Ok(text(folder, project, &compared.found, Some(&now), all))
}

/// How heavy everything is, without a look at earlier runs. That needs no approval, and
/// then stays inside the project folder.
pub fn without_comparing<'a>(
    project: &'a Project,
    approved: Option<&Approved>,
    may_use_web: bool,
    engine: &Duck,
    stop: &AtomicBool,
) -> Preflight<'a> {
    preflight::look(project, approved, may_use_web, None, engine, stop).with_guesses()
}

/// What a comparison with earlier runs says.
pub struct Compared<'a> {
    /// With guesses.
    pub found: Preflight<'a>,
    pub standings: Vec<(String, Standing)>,
    pub recipes: Recipes,
    /// How long the steps that would run took, if all of them ran before.
    last_time: Option<String>,
}

/// Where each step stands, and what that depends on.
pub struct Known {
    data: Data,
    pub recipes: Recipes,
    ledger: Ledger,
    pub standings: Vec<(String, Standing)>,
}

/// Reads all data, but does not find out how heavy anything is.
pub fn known(
    project: &Project,
    approved: &Approved,
    store: &Store,
    engine: &Duck,
    stop: &AtomicBool,
) -> Result<Known, String> {
    let problem = |error| format!("could not use the saved results: {error}");
    let data = progress::look(project, store, engine, approved, stop, None);
    let recipes = recipe::recipes(project, &data, store).map_err(problem)?;
    let ledger = Ledger::open(store).map_err(problem)?;
    let standings = status::all(project, &data, store, &ledger).map_err(problem)?;
    Ok(Known {
        data,
        recipes,
        ledger,
        standings,
    })
}

/// How heavy everything is and where it stands. Reads all data.
pub fn compared<'a>(
    project: &'a Project,
    approved: &Approved,
    store: &Store,
    engine: &Duck,
    stop: &AtomicBool,
) -> Result<Compared<'a>, String> {
    let Known {
        data,
        recipes,
        mut ledger,
        standings,
    } = known(project, approved, store, engine, stop)?;
    if let Some(computer) = ask::computer() {
        ledger = ledger.on(computer);
    }
    let before = Before {
        recipes: &recipes,
        store,
        lessons: Some(Lessons {
            ledger: &ledger,
            data: &data,
        }),
    };
    let found = preflight::look(project, Some(approved), true, Some(before), engine, stop);
    let found = found.with_guesses();
    Ok(Compared {
        last_time: last_time(&Now::new(&standings), &standings, &ledger),
        found,
        standings,
        recipes,
    })
}

/// What a run would do now, for the last line of the screen.
struct IfRunNow<'a> {
    now: Now<'a>,
    load: Load<'a>,
    /// How long its steps took when they last ran, if all of them did.
    last_time: Option<String>,
}

/// Such as "Last time, a took 4.5 s". Nothing if one of the steps never ran or did not get
/// to its end, because then nobody measured how long that takes.
fn last_time(
    now: &Now<'_>,
    standings: &[(String, status::Standing)],
    ledger: &Ledger,
) -> Option<String> {
    let runs = standings
        .iter()
        .filter(|(name, _)| now.runs.contains(&name[..]));
    // The time of a step inside others is in theirs.
    let own = runs.filter(|(_, standing)| !matches!(standing, status::Standing::Inside(_)));
    let own: Vec<&str> = own.map(|(name, _)| &name[..]).collect();
    let mut runs = Vec::new();
    for step in &own {
        let run = ledger.last_run(step).ok()??;
        if run.outcome != Outcome::Done {
            return None;
        }
        // A ledger can come with a project, and say anything.
        let began = run.started.duration_since(UNIX_EPOCH).unwrap_or_default();
        runs.push((began, began.saturating_add(run.took)));
    }
    let all = busy(runs);
    let who = match own.len() {
        0 => return None,
        2.. if own.len() == now.runs.len() => format!("these {} steps", own.len()),
        _ => who(&own, now.runs.len()),
    };
    Some(format!("Last time, {who} took {}", seconds(all)))
}

/// For how long at least one of these was running, each from when to when.
fn busy(mut runs: Vec<(Duration, Duration)>) -> Duration {
    runs.sort_unstable();
    let (mut all, mut until) = (Duration::ZERO, Duration::ZERO);
    for (began, ended) in runs {
        // Only what comes after those before it.
        all = all.saturating_add(ended.saturating_sub(began.max(until)));
        until = until.max(ended);
    }
    all
}

/// Whether comparing with earlier runs stays on this computer, or the user has
/// said yes to this project. One web file alone is not asked about before a run,
/// but here nobody expects the internet to be used.
pub fn asks_nobody(project: &Project) -> Result<bool, String> {
    let is_web = |node: &Node| matches!(&node.kind, Kind::Data(at) if at.contains("://"));
    if !project.nodes.iter().any(is_web) {
        return Ok(true);
    }
    ask::is_approved(project)
}

/// How heavy everything is, just before a run. Without what the code of Python steps
/// says, see `with_guesses`.
pub fn before_a_run<'a>(
    project: &'a Project,
    approved: &Approved,
    data: &Data,
    store: &Store,
    ledger: &Ledger,
    engine: &Duck,
    stop: &AtomicBool,
) -> io::Result<Preflight<'a>> {
    let recipes = recipe::recipes(project, data, store)?;
    let before = Before {
        recipes: &recipes,
        store,
        lessons: Some(Lessons { ledger, data }),
    };
    let (approved, before) = (Some(approved), Some(before));
    Ok(preflight::look(
        project, approved, true, before, engine, stop,
    ))
}

/// The steps that were guessed and turned out to have another grade, a line for each.
pub fn surprises(project: &Project, guessed: &Preflight<'_>, report: &Report) -> String {
    let to = To::Errors;
    let mut text = String::new();
    for (step, work) in &guessed.steps {
        let Some(work) = work.as_ref().ok().filter(|work| work.is_guess()) else {
            continue;
        };
        let (Some(End::Done(..)), Some(measured)) =
            (report.ends.get(*step), report.measured.get(*step))
        else {
            continue;
        };
        let mut nodes = project.nodes.iter();
        let is_each = nodes.any(|node| {
            let runs = matches!(&node.kind, Kind::Command(command) if command.for_each.is_some());
            node.name == *step && runs
        });
        let was = work.amount();
        let is = Amount {
            extra: preflight::weight(measured, true),
            ..Amount::default()
        };
        // Files that were done before are not in what was measured.
        if was.grade() == is.grade() || is_each && is.grade() < was.grade() {
            continue;
        }
        text += &format!(
            "  {} {step}  The guess was {}, ~{}. It was {}, {}. From now on the measured weight counts.\n",
            to.yellow("!"),
            colour_of(was.grade())(to, was.grade().to_string()),
            size(was.weight()),
            colour_of(is.grade())(to, is.grade().to_string()),
            size(is.weight())
        );
    }
    match text.is_empty() {
        true => text,
        false => text + "\n",
    }
}

/// What comes after the name of the project in the first line of a run.
pub fn on_one_line(found: &Preflight<'_>) -> String {
    match found.steps.is_empty() {
        true => String::new(),
        false => format!("  {}", headline(&found.load(), To::Errors)),
    }
}

/// Such as **Heavy** `O(n²)`.
fn headline(load: &Load<'_>, to: To) -> String {
    if says_nothing(load) {
        return to.yellow(NOT_KNOWN).bold().to_string();
    }
    format!("{} {}", big(load.overall(), to), tag(load.growth(), to))
}

/// Such as **Heavy**, for the start of a line.
fn big(overall: Axis, to: To) -> String {
    let (at_least, first) = match overall.complete {
        true => (String::new(), true),
        false => (format!("{} ", to.yellow("At least")), false),
    };
    let mut grade = overall.grade.to_string();
    if first && let Some(first) = grade.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let grade = colour_of(overall.grade)(to, grade).bold();
    format!("{at_least}{grade}")
}

/// The same without colours, such as `At least light`, for the board.
pub fn headline_words(load: &Load<'_>) -> String {
    if says_nothing(load) {
        return NOT_KNOWN.to_owned();
    }
    let words = grade(load.overall());
    let (first, rest) = words.split_at(1);
    first.to_uppercase() + rest
}

const NOT_KNOWN: &str = "Not known yet";

/// The same for a proposal, with or without its growth.
pub fn grade_of(price: &Price, has_growth: bool, to: To) -> String {
    let (grade, complete) = (price.grade, price.complete);
    let is_known = |step: &Option<(f64, bool)>| step.is_some();
    if !complete && grade == Grade::Light && !price.steps.values().any(is_known) {
        return to.yellow(NOT_KNOWN).bold().to_string();
    }
    let grade = big(Axis { grade, complete }, to);
    match has_growth {
        true => format!("{grade} {}", tag(price.growth, to)),
        false => grade,
    }
}

/// The same without colours, such as `at least heavy, O(n²), 131 GB`.
pub fn price(price: &Price) -> String {
    let (grade, complete) = (price.grade, price.complete);
    let growth = price.growth.map(|growth| format!("{growth}, "));
    let grade = self::grade(Axis { grade, complete });
    format!(
        "{grade}, {}{}",
        growth.unwrap_or_default(),
        size(price.weight)
    )
}

/// Whether nobody knows anything about these steps that would make a grade.
pub fn says_nothing(load: &Load<'_>) -> bool {
    load.known.is_empty() && load.unknown > 0 && load.overall().grade == Grade::Light
}

/// Such as **light**, for the middle of a sentence.
pub fn grade_of_rest(load: &Load<'_>, to: To) -> String {
    match (says_nothing(load), load.overall()) {
        (true, _) => to.yellow("not known yet".to_owned()).bold().to_string(),
        (false, axis) => colour_of(axis.grade)(to, grade(axis)).bold().to_string(),
    }
}

pub fn coloured(grade: Grade, to: To) -> StyledObject<String> {
    colour_of(grade)(to, grade.to_string()).bold()
}

type Colour = fn(To, String) -> StyledObject<String>;

/// The same everywhere, so that a colour alone says how heavy something is.
fn colour_of(grade: Grade) -> Colour {
    match grade {
        Grade::Light => To::green,
        Grade::Medium => To::blue,
        Grade::Heavy => To::orange,
        Grade::Extreme => To::red,
    }
}

/// As if it were a grade, because fast growth makes light work heavy.
fn colour_of_growth(growth: Option<Growth>) -> Colour {
    match growth {
        None => To::yellow,
        Some(Growth { power: 0 | 1, log }) => match log {
            true => To::blue,
            false => To::green,
        },
        Some(Growth { power: 2, .. }) => To::orange,
        Some(_) => To::red,
    }
}

pub fn tag(growth: Option<Growth>, to: To) -> String {
    let text = growth.map_or("growth unknown".to_owned(), |growth| growth.to_string());
    to.tag(&text, colour_of_growth(growth))
}

pub fn grade(axis: Axis) -> String {
    match axis.complete {
        true => axis.grade.to_string(),
        false => format!("at least {}", axis.grade),
    }
}

/// What a kind of work is called.
pub fn what(kind: complexity::Kind) -> &'static str {
    use complexity::Kind;
    match kind {
        Kind::Through | Kind::TextFile | Kind::Open | Kind::Begin => "reading",
        Kind::Pairs => "comparing rows",
        Kind::Sort => "sorting",
        Kind::Match => "matching rows",
        Kind::Compute => "functions",
        Kind::Save | Kind::Shrink => "saving",
        Kind::Learned => "learned",
        Kind::Loops => "loops",
        Kind::Group => "grouping",
        Kind::Fit => "training",
        Kind::Draw => "drawing",
        Kind::Wait => "waiting",
    }
}

/// Such as "73%". What is there but rounds to nothing is "<1%".
pub fn percent(share: f64) -> String {
    match share * 100.0 {
        some if some > 0.0 && some < 0.5 => "<1%".to_owned(),
        some => format!("{some:.0}%"),
    }
}

/// How much data there is, by its size or its values, whichever says more about
/// the work.
fn amount(amount: Amount) -> String {
    match amount.is_about_values() {
        true => format!("{} values", number(amount.values)),
        false => size(amount.bytes),
    }
}

fn text(
    folder: &Path,
    project: &Project,
    found: &Preflight<'_>,
    now: Option<&IfRunNow<'_>>,
    all: bool,
) -> String {
    let name = plain(&project.name);
    if found.steps.is_empty() {
        return format!("{name}\n\n  This project has no steps to run");
    }
    let load = found.load();
    let start = format!("{name}\n\n  {}\n\n", headline(&load, TO));
    let runs = |step: &str| now.is_none_or(|left| left.now.runs.contains(step));
    let bad = would_not_start(folder, found, &runs);
    let start = match bad.is_empty() {
        true => start,
        false => format!("{start}{bad}\n"),
    };
    if all {
        return format!(
            "{start}{}\n{}",
            table(project, found, &load),
            axes(found, &load)
        );
    }
    let mut text = start;
    if !load.known.is_empty() {
        text += &format!("{}\n\n", weight_line(&load));
    }
    let parts = [
        unknown(found),
        where_the_work_is(&load),
        now.and_then(|left| if_run_now(found, left))
            .unwrap_or_default(),
    ];
    for part in parts.iter().filter(|part| !part.is_empty()) {
        text += &format!("{part}\n");
    }
    let more = format!("Every step: {}", command("preflight --all", folder));
    format!("{text}{}", TO.grey(more))
}

/// A scale with a mark for each step. The heaviest is named.
fn weight_line(load: &Load<'_>) -> String {
    let width = PLACES * DECADES;
    let place = |bytes: f64| {
        let place = (bytes.max(START) / START).log10() * PLACES as f64;
        // Not rounded up, because a grade begins exactly at its mark.
        ((place + 1e-6) as usize).min(width - 1)
    };
    let limits = [Grade::Medium, Grade::Heavy, Grade::Extreme].map(|grade| {
        // The first place with that grade.
        let mut places = 0..width;
        let first = places.find(|place| {
            let bytes = START * 10_f64.powf(*place as f64 / PLACES as f64);
            // Not exact, because of the root.
            let amount = Amount {
                bytes: bytes * 1.001,
                ..Amount::default()
            };
            amount.grade() >= grade
        });
        (first.unwrap_or(width), grade)
    });

    let grade_at = |position: usize| {
        let reached = limits.iter().rev().find(|(place, _)| *place <= position);
        reached.map_or(Grade::Light, |(_, grade)| *grade)
    };
    let mut words = String::new();
    let ends = limits.iter().map(|(place, _)| *place).chain([width]);
    let starts = [0]
        .into_iter()
        .chain(limits.iter().map(|(place, _)| *place));
    for (start, end) in starts.zip(ends) {
        let grade = grade_at(start);
        let word = match end == width {
            true => grade.to_string(),
            false => format!("{:<1$}", grade.to_string(), end - start),
        };
        words += &colour_of(grade)(TO, word).to_string();
    }
    let places = |is_guess: bool| {
        let known = load.known.iter();
        let known = known.filter(|(_, work)| work.is_guess() == is_guess);
        let places = known.map(|(_, work)| place(work.amount().weight()));
        places.collect::<BTreeSet<usize>>()
    };
    let (marks, guesses) = (places(false), places(true));
    let mut line = String::new();
    for position in 0..width {
        let colour = colour_of(grade_at(position));
        line += &match marks.contains(&position) {
            true => colour(TO, "●".to_owned()).bold(),
            false if guesses.contains(&position) => colour(TO, HOLLOW.to_owned()).bold(),
            false if limits.iter().any(|(place, _)| *place == position) => {
                colour(TO, "┼".to_owned()).dim()
            }
            false => colour(TO, "─".to_owned()).dim(),
        }
        .to_string();
    }
    let mut text = format!("  {words}\n  {line}");
    if let Some((name, work)) = load.heaviest() {
        let top = place(work.amount().weight());
        let so_far = match load.data().complete {
            true => "",
            false => ", so far",
        };
        let name = colour_of(grade_at(top))(TO, format!("▲ {name}")).bold();
        text += &format!("\n  {:top$}{name}{so_far}", "");
    }
    text
}

/// A bar for each of the heaviest steps, and the step that grows fastest if that
/// is another.
fn where_the_work_is(load: &Load<'_>) -> String {
    let is_complete = load.data().complete;
    let Some((heaviest, work)) = load.heaviest() else {
        return String::new();
    };
    // One of an unknown number of steps would have a bar that is always full.
    if !is_complete && load.known.len() == 1 {
        return by_what(work).map_or(String::new(), |by| {
            format!("  {}  {by}\n\n{}", TO.bold(heaviest), legend(&[work], true))
        });
    }
    let mut steps = load.known.clone();
    steps.sort_by(|(_, one), (_, other)| {
        let weights = (one.amount().weight(), other.amount().weight());
        weights.1.total_cmp(&weights.0)
    });
    let rest = steps.split_off(steps.len().min(MOST_BARS));
    let rest_name = format!("{} more", rest.len());
    let names = steps.iter().map(|(name, _)| name.chars().count());
    let width = names.chain((!rest.is_empty()).then_some(rest_name.len()));
    let width = width.max().unwrap_or(0);

    let title = match is_complete {
        true => "where the work is",
        false => "where the work is, as far as known",
    };
    let mut text = format!("  {}\n", TO.grey(title));
    for (name, work) in &steps {
        let share = load.share(work);
        let bar = TO.bar(share, colour_of(work.amount().grade()));
        let space = " ".repeat(width - name.chars().count());
        let name = match *name == heaviest {
            true => TO.bold(name).to_string(),
            false => (*name).to_owned(),
        };
        if let Some(by) = by_what(work) {
            text += &format!("  {name}{space}  {bar}  {:>4}  {by}\n", percent(share));
            continue;
        }
        let shares = work.shares();
        let shares = shares.iter().enumerate().filter(|(place, (_, share))| {
            // The largest always, and one more if it says something.
            *place == 0 || (*place == 1 && *share >= 0.1)
        });
        let shares = shares.map(|(place, (kind, share))| {
            let share = percent(*share);
            match place {
                0 => format!("{} {}", TO.bold(what(*kind)), TO.grey(share)),
                _ => TO.grey(format!("{} {share}", what(*kind))).to_string(),
            }
        });
        let shares: Vec<String> = shares.collect();
        let shares = shares.join(&TO.grey(", ").to_string());
        let line = format!("  {name}{space}  {bar}  {:>4}  {shares}", percent(share));
        text += &format!("{}\n", line.trim_end());
    }
    if !rest.is_empty() {
        let share: f64 = rest.iter().map(|(_, work)| load.share(work)).sum();
        let bar = TO.bar(share, To::grey);
        text += &format!("  {rest_name:<width$}  {bar}  {:>4}\n", percent(share));
    }
    let shown: Vec<&Work> = steps.iter().map(|(_, work)| &**work).collect();
    let legend = legend(&shown, true);
    if !legend.is_empty() {
        text += &format!("\n{legend}");
    }
    if let Some((fastest, more)) = fastest(load) {
        text += &format!("\n  {} {fastest}.", TO.yellow("Grows fastest:"));
        if let Some(more) = more {
            text += &format!(" {more}");
        }
        text.push('\n');
    }
    text
}

/// The step that grows fastest, if that is not the heaviest one, and when it overtakes that.
pub fn fastest<'a>(load: &Load<'a>) -> Option<(&'a str, Option<String>)> {
    // Without the growth of all of them, nobody knows which one that is.
    if !load.data().complete || load.growth().is_none() {
        return None;
    }
    let (heaviest, work) = load.heaviest()?;
    let (fastest, other) = load.fastest()?;
    if other.growth() <= work.growth() {
        return None;
    }
    let overtakes = other.overtakes(work).map(|times| {
        let times = match times < 1.05 {
            true => "slightly".to_owned(),
            false if times < 1000.0 => format!("{} times", short(times)),
            false => format!("{} times", number(times)),
        };
        format!("It overtakes {heaviest} when the data is {times} larger.")
    });
    Some((fastest, overtakes))
}

/// How much work a step was in its last run, such as `700 MB learned`, or what its Python
/// code says, such as `~10 MB guess`. Nothing if its SQL tells.
fn by_what(work: &Work) -> Option<String> {
    let by = match (work.learned, work.is_guess()) {
        (Some(_), _) => "learned",
        (None, true) => "guess",
        (None, false) => return None,
    };
    let amount = go_through(work);
    Some(format!("{} {}", TO.bold(amount), TO.yellow(by)))
}

/// With a sign if it was not measured, and the plan of a query does not say it either.
pub fn go_through(work: &Work) -> String {
    let is_rough = work.is_guess() || work.learned == Some(Learned::Scaled);
    let about = if is_rough { "~" } else { "" };
    format!("{about}{}", size(work.amount().weight()))
}

/// The mark of a guess on the line of weights.
const HOLLOW: &str = "○";

/// What it means that a step says `guess` or `learned`. The line of weights has a mark for
/// the first one.
fn legend(shown: &[&Work], has_marks: bool) -> String {
    let mut text = String::new();
    if shown.iter().any(|work| work.is_guess()) {
        let mark = match has_marks {
            true => format!("{} ", TO.grey(HOLLOW)),
            false => String::new(),
        };
        text += &format!(
            "  {mark}{}{}\n",
            TO.yellow("guess"),
            TO.grey(
                ": read from its Python code. The first run replaces it with what was measured."
            )
        );
    }
    let learned = shown.iter().filter(|work| work.learned.is_some());
    let mut learned = learned.peekable();
    if learned.peek().is_some() {
        let more = match learned.all(|work| work.by_code.is_some()) {
            true => " Its growth is read from its code.",
            false => "",
        };
        text += &format!(
            "  {}{}\n",
            TO.yellow("learned"),
            TO.grey(format!(
                ": measured when it last ran on this computer.{more}"
            ))
        );
    }
    text
}

/// With a sign if it was not counted.
fn rows(work: &Work) -> String {
    let sign = match work.basis {
        Basis::Counted => "",
        _ => "~",
    };
    format!("{sign}{}", number(work.rows))
}

/// The steps of which it is clear already that a run would not start or not finish
/// them.
fn would_not_start(folder: &Path, found: &Preflight<'_>, runs: &dyn Fn(&str) -> bool) -> String {
    let sign = TO.red("✗");
    let mut text = String::new();
    for (step, too_much) in found.too_much.iter().filter(|(step, _)| runs(step)) {
        let TooMuch {
            connection,
            bytes,
            limit,
        } = too_much;
        text += &format!(
            "  {sign} {step} would not start: it reads about {}, and your limit for {connection} is {}.\n    Change the limit: {}\n",
            TO.bold(size(*bytes)),
            size(*limit as f64),
            TO.yellow(plain(&command(&format!("connect {connection}"), folder)))
        );
    }
    // Several steps can have the same mistake, for example in their data.
    let mut mistakes: Vec<(&str, Vec<&str>)> = Vec::new();
    for (step, work) in &found.steps {
        let Err(Unknown::Broken(message)) = work else {
            continue;
        };
        match mistakes.iter_mut().find(|(known, _)| known == message) {
            Some((_, steps)) => steps.push(step),
            None => mistakes.push((message, vec![step])),
        }
    }
    for (message, steps) in mistakes {
        let message = plain(&message).replace('\n', "\n    ");
        text += &format!("  {sign} {}  {message}\n", steps.join(", "));
    }
    text
}

/// Which steps grow faster than their data, and which nobody can judge yet, and why.
fn unknown(found: &Preflight<'_>) -> String {
    let mut reasons: BTreeMap<&Unknown, Vec<&str>> = BTreeMap::new();
    for (name, work) in &found.steps {
        if let Err(reason) = work
            && !matches!(reason, Unknown::Broken(_))
        {
            reasons.entry(reason).or_default().push(name);
        }
    }
    let heavy = found.heavy.iter().filter(|(name, _)| {
        let mut steps = found.steps.iter();
        steps.any(|(step, work)| {
            let is_told = matches!(work, Ok(_) | Err(Unknown::Unseen(_)));
            step == *name && is_told
        })
    });
    let heavy: Vec<(String, String)> = heavy
        .map(|(name, heavy)| {
            let cause = format!("{}:", guess::cause(heavy));
            ((*name).to_owned(), with_lines(cause, &heavy.places, TO))
        })
        .collect();
    let warnings = heavy.len();
    let mut lines = heavy;
    for (reason, names) in reasons {
        let why = why_unknown(reason, names.len() == 1);
        let why = match reason {
            Unknown::Untold(untold) if untold.why.is_mistake() => mistake(untold, TO),
            Unknown::Untold(untold) => with_lines(why, untold.place.as_slice(), TO),
            Unknown::Changed(_, grade) => {
                let word = grade.to_string();
                let start = why.strip_suffix(&format!(" {word}.")).unwrap_or(&why);
                let grade = colour_of(*grade)(TO, word);
                format!("{} {grade}{}", TO.grey(start), TO.grey("."))
            }
            _ => why,
        };
        lines.push((names.join(", "), why));
    }
    for reason in [
        Open::Rounds,
        Open::Lists,
        Open::Inside,
        Open::Database,
        Open::Larger,
        Open::Uneven,
        Open::Unseen,
        Open::Waited,
        Open::Limit,
    ] {
        let known = found.steps.iter().filter(|(_, work)| {
            let work = work.as_ref();
            work.is_ok_and(|work| work.open == Some(reason))
        });
        let names: Vec<&str> = known.map(|(name, _)| *name).collect();
        let why = why_open(reason);
        if !names.is_empty() {
            lines.push((names.join(", "), why.to_owned()));
        }
    }
    // A long list of names does not push all the reasons to the right.
    let widths = lines.iter().map(|(names, _)| names.chars().count());
    let width = widths.filter(|width| *width <= WIDE).max().unwrap_or(0);
    let line = |(place, (names, why)): (usize, (String, String))| {
        // Lines of code stand below the reason.
        let space = " ".repeat(width.max(names.chars().count()) + 6);
        let (first, rest) = why.split_once('\n').unwrap_or((&why, ""));
        let rest = rest.lines().map(|line| format!("\n{space}{line}"));
        let (first, rest) = (first.to_owned(), rest.collect::<String>());
        let sign = if place < warnings { "!" } else { "?" };
        let has_colours = console::strip_ansi_codes(&why) != why;
        let why = first;
        // One that has colours already stays as it is.
        let why = match has_colours {
            true => why,
            false => TO.grey(why).to_string(),
        };
        format!("  {} {names:<width$}  {why}{rest}\n", TO.yellow(sign))
    };
    lines.into_iter().enumerate().map(line).collect()
}

/// Why nobody can judge one step, or several of them. If that is about a line of code, the
/// text ends in a colon.
pub fn why_unknown(reason: &Unknown, one: bool) -> String {
    let pick = |single: &str, many: &str| if one { single } else { many }.to_owned();
    match reason {
        Unknown::Python => pick(
            "It is Python, and its code does not tell.",
            "They are Python, and their code does not tell.",
        ),
        Unknown::Untold(untold) if untold.why.is_mistake() => {
            let suggestion = untold.why.suggestion();
            let suggestion = suggestion.map(|suggestion| format!(" {suggestion}"));
            guess::why(untold) + &suggestion.unwrap_or_default()
        }
        Unknown::Untold(untold) => {
            let start = pick("Its code does not tell.", "Their code does not tell.");
            let end = if untold.place.is_some() { ":" } else { "." };
            format!("{start} {}{end}", guess::why(untold))
        }
        Unknown::Unseen(_) => pick(
            "How much data it gets is not known yet.",
            "How much data they get is not known yet.",
        ),
        Unknown::Program => pick(
            "It runs a program, which does not tell.",
            "They run programs, which do not tell.",
        ),
        Unknown::Changed(what, grade) => {
            let what = match what {
                What::Code => "code",
                What::Settings => "settings",
                What::Packages => "packages",
                What::Several => "code, settings or packages",
            };
            let (start, end) = (pick("Its", "Their"), pick("it was", "they were"));
            let last = pick("its", "their");
            format!("{start} {what} changed since {last} last run, when {end} {grade}.")
        }
        Unknown::Web => pick(
            "It reads data from the web, which is not looked up yet.",
            "They read data from the web, which is not looked up yet.",
        ),
        Unknown::Outside => pick(
            "It reads a file outside the project, which needs your approval first.",
            "They read files outside the project, which needs your approval first.",
        ),
        Unknown::Database => pick(
            "It asks a database, which needs your approval first.",
            "They ask a database, which needs your approval first.",
        ),
        Unknown::Silent => pick(
            "Its database does not say how much there is to read.",
            "Their database does not say how much there is to read.",
        ),
        Unknown::Input => pick(
            "It needs a result that is not there yet.",
            "They need results that are not there yet.",
        ),
        Unknown::Broken(message) => plain(message),
    }
}

/// Why the weight of a step is only a part of what it can be.
pub fn why_open(reason: Open) -> &'static str {
    match reason {
        Open::Rounds => "Nobody knows how many rounds a recursive query takes.",
        Open::Database => "The database says what it reads, but not how much work that is.",
        Open::Lists => "Nobody knows how many rows come out of its lists or functions.",
        Open::Inside => "Nobody knows how much its functions do for a single row.",
        Open::Larger => "It gets more than 3 times as much data as in its last run.",
        Open::Uneven => {
            "It has several inputs, and nobody knows how much each grew since its last run."
        }
        Open::Unseen => "How much data it gets this time is not known yet.",
        Open::Waited => {
            "Most of the time in its last run it did nothing, and its work does not show that."
        }
        Open::Limit => "It went over a limit in its last run, so it needs more than that.",
    }
}

/// A reason, and below it the lines of code that it is about.
fn with_lines(reason: String, places: &[guess::Place], to: To) -> String {
    let lines = guess::lines(places).into_iter();
    let lines = lines.map(|(at, code)| format!("\n{}{code}", to.grey(at)));
    format!("{reason}{}", lines.collect::<String>())
}

/// What is probably wrong with a Python step, and the line that says so.
fn mistake(untold: &Untold, to: To) -> String {
    let mut why = guess::why(untold);
    if let Some(suggestion) = untold.why.suggestion() {
        why += &format!(" {}", to.yellow(plain(&suggestion)));
    }
    with_lines(why, untold.place.as_slice(), to)
}

/// All of those, for below the list of `check`. Nothing if there are none.
pub fn mistakes(project: &Project) -> String {
    let to = To::Errors;
    // Several steps can use the same file.
    let mut found: Vec<(Vec<&str>, Untold)> = Vec::new();
    for (step, untold) in preflight::mistakes(project) {
        match found.iter_mut().find(|(_, known)| *known == untold) {
            Some((steps, _)) => steps.push(step),
            None => found.push((vec![step], untold)),
        }
    }
    let found = found.into_iter().map(|(steps, untold)| {
        let why = mistake(&untold, to);
        (steps.join(", "), why)
    });
    let found: Vec<(String, String)> = found.collect();
    let widths = found.iter().map(|(steps, _)| steps.chars().count());
    let width = widths.filter(|width| *width <= WIDE).max().unwrap_or(0);
    let line = |(steps, why): (String, String)| {
        let space = " ".repeat(width.max(steps.chars().count()) + 4);
        let why = why.replace('\n', &format!("\n{space}"));
        format!("{} {steps:<width$}  {why}\n", to.yellow("!"))
    };
    found.into_iter().map(line).collect()
}

/// Such as "a, b and c", or how many if that is shorter.
fn who(names: &[&str], all: usize) -> String {
    match names {
        [one] => (*one).to_owned(),
        [most @ .., last] if names.len() <= MOST_NAMES => {
            format!("{} and {last}", most.join(", "))
        }
        many => format!("{} of {all} steps", many.len()),
    }
}

/// Nothing if everything would run, because the grade says that already.
fn if_run_now(found: &Preflight<'_>, left: &IfRunNow<'_>) -> Option<String> {
    let now = &left.now;
    let all = found.steps.len();
    let names = found.steps.iter().map(|(name, _)| *name);
    let (runs, rest): (Vec<&str>, Vec<&str>) = names.partition(|name| now.runs.contains(name));
    let (skipped, done): (Vec<&str>, Vec<&str>) =
        rest.iter().partition(|name| now.skipped.contains(*name));
    let are = |names: &[&str]| if names.len() == 1 { "is" } else { "are" };
    let mut parts = match &runs[..] {
        _ if rest.is_empty() => return None,
        [] => vec![TO.green("nothing to do").to_string()],
        runs => {
            let has = if runs.len() == 1 { "has" } else { "have" };
            let grade = grade_of_rest(&left.load, TO);
            vec![format!("{grade}  only {} {has} to run", who(runs, all))]
        }
    };
    let check = TO.green("✓");
    if done.len() == all {
        parts.push(format!("{check} every step is up to date"));
    } else if !done.is_empty() {
        parts.push(format!(
            "{check} {} {} up to date",
            who(&done, all),
            are(&done)
        ));
    }
    if !skipped.is_empty() {
        parts.push(format!("{} {} skipped", who(&skipped, all), are(&skipped)));
    }
    let mut text = format!("  {}  {}\n", TO.grey("now"), parts.join(", "));
    if let Some(last_time) = &left.last_time {
        text += &format!("       {}\n", TO.grey(last_time));
    }
    Some(text)
}

fn table(project: &Project, found: &Preflight<'_>, load: &Load<'_>) -> String {
    let place = |name: &str| {
        let mut nodes = project.nodes.iter();
        nodes.find(|node| node.name == name).map_or("-", runs_in)
    };
    const HEAD: [&str; 10] = [
        "step",
        "in",
        "weight",
        "rows",
        "columns",
        "data",
        "work",
        "mostly",
        "twice the data",
        "growth",
    ];
    let row = |(name, work): &(&str, Result<Work, Unknown>)| {
        let none = || "-".to_owned();
        let Ok(work) = work else {
            let mut cells = std::array::from_fn(|_| none());
            cells[0] = (*name).to_owned();
            cells[1] = place(name).to_owned();
            cells[2] = "not known".to_owned();
            if let Some(goes_in) = found.goes_in.get(name) {
                cells[5] = format!("~{}", amount(goes_in.amount()));
            }
            cells[9] = match work {
                Err(Unknown::Unseen(growth)) => growth.to_string(),
                _ => "unknown".to_owned(),
            };
            return cells;
        };
        let doubled = work
            .when_doubled()
            .map_or_else(none, |times| match &short(times)[..] {
                _ if work.by_code.is_some() => format!("~{times:.1} times the work"),
                "1" => "the same work".to_owned(),
                times => format!("{times} times the work"),
            });
        let growth = work.growth().map(|growth| growth.to_string());
        [
            (*name).to_owned(),
            place(name).to_owned(),
            grade_of_work(work),
            match (work.learned.is_some() || work.is_guess(), work.columns) {
                // It gets no table, or the table is not there yet.
                (true, 0) => "-".to_owned(),
                _ => rows(work),
            },
            // A database does not say it.
            match work.columns {
                0 => "-".to_owned(),
                columns => columns.to_string(),
            },
            match work.is_guess() {
                true => format!("~{}", amount(work.amount())),
                false => amount(work.amount()),
            },
            go_through(work),
            mostly(work).map_or_else(none, str::to_owned),
            doubled,
            growth.unwrap_or_else(|| "unknown".to_owned()),
        ]
    };
    let rows: Vec<[String; 10]> = found.steps.iter().map(row).collect();
    let width = |column: usize| {
        let cells = rows.iter().map(|row| row[column].chars().count());
        cells.max().unwrap_or(0).max(HEAD[column].len())
    };
    let widths: Vec<usize> = (0..HEAD.len()).map(width).collect();
    let heaviest = load.heaviest().map(|(name, _)| name);

    let head = HEAD.iter().zip(&widths);
    let head = head.map(|(cell, width)| format!("{cell:<width$}"));
    let head = head.collect::<Vec<_>>().join("  ");
    let mut text = format!("    {}\n", TO.grey(head.trim_end()));
    for (row, (name, work)) in rows.iter().zip(&found.steps) {
        let growth = growth(work);
        let work = work.as_ref().ok();
        let weight: Colour = match work {
            Some(work) => colour_of(work.amount().grade()),
            None => To::yellow,
        };
        let is_heaviest = heaviest == Some(name);
        text += &match is_heaviest {
            true => format!("  {} ", weight(TO, "▲".to_owned()).bold()),
            false => "    ".to_owned(),
        };
        for (column, cell) in row.iter().enumerate() {
            let space = " ".repeat(widths[column] - cell.chars().count() + 2);
            let own = || cell.to_owned();
            text += &match column {
                0 if is_heaviest => weight(TO, own()).bold().to_string(),
                2 => weight(TO, own()).to_string(),
                3 if let Some(rows) = cell.strip_prefix('~') => format!("{}{rows}", TO.yellow("~")),
                6 => TO.bold(cell).to_string(),
                8 if growth.is_some() => colour_of_growth(growth)(TO, own()).to_string(),
                9 => TO.tag(cell, colour_of_growth(growth)),
                _ => own(),
            };
            if column + 1 < row.len() {
                text += &space;
            }
        }
        // They stand below each other, however long the growth before them is.
        let space = " ".repeat(widths[9] - row[9].chars().count() + 2);
        match work {
            Some(work) if work.learned.is_some() => {
                text += &format!("{space}{}", TO.grey("learned"));
            }
            Some(work) if work.is_guess() => text += &format!("{space}{}", TO.yellow("guess")),
            _ => {}
        }
        text.push('\n');
    }
    let known = found
        .steps
        .iter()
        .filter_map(|(_, work)| work.as_ref().ok())
        // Those have a sign of their own.
        .filter(|work| !work.is_guess());
    if !load.known.is_empty() {
        let work = "work: takes about as long as reading this much data.";
        text += &format!("\n  {}\n", TO.grey(work));
    }
    let estimate = match known.map(|work| work.basis).max() {
        Some(Basis::Sampled) => "is an estimate.",
        Some(Basis::Guessed) => {
            "is an estimate. It can be far off for a result that is not there yet."
        }
        _ => "",
    };
    if !estimate.is_empty() {
        text += &format!("  {} {}\n", TO.yellow("~"), TO.grey(estimate));
    }
    let learned = load.known.iter().filter_map(|(_, work)| work.learned);
    let learned: Vec<Learned> = learned.collect();
    let shown: Vec<&Work> = load.known.iter().map(|(_, work)| &**work).collect();
    text += &legend(&shown, false);
    if learned.contains(&Learned::Scaled) {
        let scaled =
            "before its work: scaled along with its data, which is not as in its last run.";
        text += &format!("  {} {}\n", TO.yellow("~"), TO.grey(scaled));
    }
    let unknown = unknown(found);
    if !unknown.is_empty() {
        text += &format!("\n{unknown}");
    }
    text
}

/// Such as "at least heavy".
pub fn grade_of_work(work: &Work) -> String {
    grade(Axis {
        grade: work.amount().grade(),
        complete: work.learned.is_none() || work.open.is_none(),
    })
}

/// What most of the work of a step is.
pub fn mostly(work: &Work) -> Option<&'static str> {
    match (work.learned, work.shares().first()) {
        (Some(_), _) => Some(what(complexity::Kind::Learned)),
        (None, Some((kind, _))) => Some(what(*kind)),
        (None, None) => None,
    }
}

/// The growth of a step. It can be known without its weight.
pub fn growth(work: &Result<Work, Unknown>) -> Option<Growth> {
    match work {
        Err(Unknown::Unseen(growth)) => Some(*growth),
        work => work.as_ref().ok().and_then(Work::growth),
    }
}

/// What runs a step, for the column `in`.
pub fn runs_in(node: &Node) -> &'static str {
    match &node.kind {
        Kind::Data(_) => "-",
        Kind::Sql { .. } => "sql",
        Kind::Remote(_) => "database",
        Kind::Command(command) if command.python.is_some() => "python",
        Kind::Command(_) => "program",
    }
}

/// How much work there is, and what goes through all steps together. That is not the size
/// of the files, because each step counts what it gets.
fn about_the_work(load: &Load<'_>) -> String {
    let total = load.amount();
    let has_guess = load.known.iter().any(|(_, work)| work.is_guess());
    let about = if has_guess { "~" } else { "" };
    let go = match total.is_about_values() {
        true => "go",
        false => "goes",
    };
    let steps = match load.known.len() + load.unknown {
        1 => "the step",
        _ => "the steps",
    };
    let unknown = match load.unknown {
        0 => String::new(),
        1 => ", and 1 step is not known".to_owned(),
        many => format!(", and {many} steps are not known"),
    };
    format!(
        "like reading {about}{}. {about}{} {go} through {steps}{unknown}",
        size(total.weight()),
        amount(total)
    )
}

/// The four parts of the grade. The overall grade is the worst of them.
fn axes(found: &Preflight<'_>, load: &Load<'_>) -> String {
    let all = found.steps.len();
    let nothing = says_nothing(load);
    let data = match nothing {
        true => count(load.unknown, "step"),
        false => about_the_work(load),
    };
    // Nobody sees what a program does by itself.
    let known = match found.has_programs() {
        true => ", as far as known",
        false => "",
    };
    let external = match load.external {
        0 => format!("no web files or outside services{known}"),
        some => format!("{}{known}", count(some, "web file or database")),
    };
    let chain = format!(
        "{}, the longest chain is {}",
        count(all, "step"),
        load.chain
    );
    let money = format!("nothing that costs money{known}");
    let axes = [
        ("work", load.data(), data),
        ("structure", load.structure(), chain),
        ("external", load.external(), external),
        ("money", load.money(), money),
    ];
    let worst = load.overall().grade;
    let cell = |name: &str, axis: Axis| match nothing && name == "work" {
        true => "not known".to_owned(),
        false => grade(axis),
    };
    let width = axes.iter().map(|(name, axis, _)| cell(name, *axis).len());
    let width = width.max().unwrap_or(0);
    let lines = axes.into_iter().map(|(name, axis, why)| {
        let plain = cell(name, axis);
        let space = " ".repeat(width - plain.len());
        if nothing && name == "work" {
            let name = TO.grey(format!("{name:<9}"));
            return format!("  {name}  {}{space}  {why}", TO.yellow(plain));
        }
        let text = colour_of(axis.grade)(TO, axis.grade.to_string());
        let at_least = match axis.complete {
            true => String::new(),
            false => format!("{} ", TO.yellow("at least")),
        };
        let name = format!("{name:<9}");
        let (name, text) = match axis.grade == worst && worst > Grade::Light {
            true => (TO.bold(name).to_string(), text.bold()),
            false => (TO.grey(name).to_string(), text),
        };
        format!("  {name}  {at_least}{text}{space}  {why}")
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use cakrawala_engine::complexity::Part;

    use super::*;

    #[test]
    fn a_mark_reaches_a_grade_only_when_the_step_does() {
        for (bytes, expected) in [
            (0.0, 0),
            (0.999e9, 23),
            (1e9, 24),
            (0.999e11, 31),
            (1e11, 32),
            (0.999e13, 39),
            (1e13, 40),
            (1e30, 47),
        ] {
            let part = Part {
                kind: Default::default(),
                amount: Amount {
                    bytes,
                    ..Amount::default()
                },
                growth: Default::default(),
                rows: 1.0,
            };
            let work = Work {
                parts: vec![part],
                ..Work::default()
            };
            let load = Load {
                known: vec![("a", Cow::Borrowed(&work))],
                ..Load::default()
            };
            let text = weight_line(&load);
            let line = text.lines().nth(1).expect("the line");
            let place = line.chars().position(|c| c == '●').expect("a mark") - 2;
            assert_eq!(place, expected, "{bytes}");
        }
    }

    #[test]
    fn many_steps_share_a_line() {
        let work = |bytes: f64| Work {
            parts: vec![Part {
                kind: Default::default(),
                amount: Amount {
                    bytes,
                    ..Amount::default()
                },
                growth: Default::default(),
                rows: 1.0,
            }],
            ..Work::default()
        };
        let works: Vec<Work> = (1..=8).map(|n| work(f64::from(n) * 1e3)).collect();
        let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let load = Load {
            known: names
                .into_iter()
                .zip(works.iter().map(Cow::Borrowed))
                .collect(),
            ..Load::default()
        };
        let text = where_the_work_is(&load);
        let first = |line: &str| line.trim().split("  ").next().map(str::to_owned);
        let lines: Vec<String> = text.lines().filter_map(first).collect();
        let expected = ["where the work is", "h", "g", "f", "e", "d", "3 more"];
        assert_eq!(lines, expected, "{text}");
        assert!(text.trim_end().ends_with("17%"), "{text}");
    }

    #[test]
    fn the_line_about_the_work_says_what_each_number_is() {
        let work = |bytes, values, extra, is_guess: bool| Work {
            parts: vec![Part {
                kind: Default::default(),
                amount: Amount {
                    bytes,
                    values,
                    extra,
                },
                growth: Default::default(),
                rows: 1.0,
            }],
            by_code: is_guess.then(Growth::default),
            ..Work::default()
        };
        let sizes = work(2.7e3, 0.0, 58e6, false);
        let values = work(1e3, 2e9, 0.0, false);
        let guess = work(2.7e3, 0.0, 58e6, true);
        for (work, known, unknown, expected) in [
            (
                &sizes,
                1,
                3,
                "like reading 58 MB. 2.7 kB goes through the steps, and 3 steps are not known",
            ),
            (
                &sizes,
                1,
                1,
                "like reading 58 MB. 2.7 kB goes through the steps, and 1 step is not known",
            ),
            (
                &sizes,
                1,
                0,
                "like reading 58 MB. 2.7 kB goes through the step",
            ),
            (
                &sizes,
                2,
                0,
                "like reading 116 MB. 5.4 kB goes through the steps",
            ),
            (
                &values,
                2,
                0,
                "like reading 40 GB. 4 billion values go through the steps",
            ),
            (
                &guess,
                2,
                0,
                "like reading ~116 MB. ~5.4 kB goes through the steps",
            ),
        ] {
            let load = Load {
                known: vec![("a", Cow::Borrowed(work)); known],
                unknown,
                ..Load::default()
            };
            assert_eq!(about_the_work(&load), expected);
        }
    }
}
