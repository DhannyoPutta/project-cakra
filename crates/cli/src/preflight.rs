//! `cakrawala preflight`, and the grade at the start of a run.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use cakrawala_engine::approval::Approved;
use cakrawala_engine::complexity::{self, Amount, Axis, Basis, Grade, Load, Open, Work};
use cakrawala_engine::duck::Duck;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::preflight::{self, Before, Now, Preflight, Unknown};
use cakrawala_engine::project::{Kind, Node, Project};
use cakrawala_engine::recipe::{self, Data};
use cakrawala_engine::status;
use cakrawala_engine::store::Store;
use console::StyledObject;

use crate::show::{self, To, count, number, plain, short, size};
use crate::{ask, engine, progress};

const TO: To = To::Output;

/// The weight line goes from 1 kB to 1 PB, with this many places for each step
/// of ten times more.
const PLACES: usize = 4;
const DECADES: usize = 12;
const START: f64 = 1e3;

/// More names than this say less than how many there are.
const MOST_NAMES: usize = 3;

pub fn preflight(folder: &Path, project: &Project, all: bool) -> Result<String, String> {
    let engine = engine()?;
    let never = AtomicBool::new(false);
    let store = Store::new(&project.folder);
    let problem = |error| format!("could not use the saved results: {error}");
    let approved = ask::approval(project, false).ok();
    // Comparing with earlier runs reads all data, which can take long. Before
    // the first run it would say nothing. Not knowing about an approval is no
    // reason to say nothing at all.
    let may_use_web = asks_nobody(project).unwrap_or(false);
    let is_useful = store.has_results() && may_use_web;
    let Some(known) = approved.as_ref().filter(|_| is_useful) else {
        let found = preflight::look(
            project,
            approved.as_ref(),
            may_use_web,
            None,
            &engine,
            &never,
        );
        return Ok(text(folder, project, &found, None, all));
    };
    let data = progress::look(project, &store, &engine, known, &never, None);
    let recipes = recipe::recipes(project, &data, &store).map_err(problem)?;
    let before = Before {
        recipes: &recipes,
        store: &store,
    };
    let found = preflight::look(project, Some(known), true, Some(before), &engine, &never);
    let ledger = Ledger::open(&store).map_err(problem)?;
    let standings = status::all(project, &data, &store, &ledger).map_err(problem)?;
    let now = Now::new(&standings);
    Ok(text(folder, project, &found, Some(&now), all))
}

/// Whether comparing with earlier runs stays on this computer, or the user has
/// said yes to this project. One web file alone is not asked about before a run,
/// but here nobody expects the internet to be used.
fn asks_nobody(project: &Project) -> Result<bool, String> {
    let is_web = |node: &Node| matches!(&node.kind, Kind::Data(at) if at.contains("://"));
    if !project.nodes.iter().any(is_web) {
        return Ok(true);
    }
    let approved = ask::approvals()?.is_approved(project);
    approved.map_err(|error| format!("could not look up whether this project is approved: {error}"))
}

/// What comes after the name of the project in the first line of a run.
pub fn on_one_line(
    project: &Project,
    approved: &Approved,
    data: &Data,
    store: &Store,
    engine: &Duck,
    stop: &AtomicBool,
) -> String {
    // A run must not fail because of this.
    let Ok(recipes) = recipe::recipes(project, data, store) else {
        return String::new();
    };
    let before = Before {
        recipes: &recipes,
        store,
    };
    let found = preflight::look(project, Some(approved), true, Some(before), engine, stop);
    match found.steps.is_empty() {
        true => String::new(),
        false => format!("  {}", headline(&found.load(), To::Errors)),
    }
}

/// Such as **Heavy** `O(n²)`.
fn headline(load: &Load<'_>, to: To) -> String {
    let overall = load.overall();
    let growth = match load.growth() {
        Some(growth) => growth.to_string(),
        None => "growth unknown".to_owned(),
    };
    let mut grade = grade(overall);
    if let Some(first) = grade.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let grade = coloured(to, overall.grade, grade).bold();
    format!("{grade} {}", to.tag(&growth))
}

/// Blue is usual, orange is a lot and red is far too much.
fn coloured<T>(to: To, grade: Grade, text: T) -> StyledObject<T> {
    match grade {
        Grade::Light | Grade::Medium => to.blue(text),
        Grade::Heavy => to.orange(text),
        Grade::Extreme => to.red(text),
    }
}

fn grade(axis: Axis) -> String {
    match axis.complete {
        true => axis.grade.to_string(),
        false => format!("at least {}", axis.grade),
    }
}

/// What most of the work of a step is.
fn mostly(work: &Work) -> Option<&'static str> {
    Some(match work.mostly()? {
        complexity::Kind::Through | complexity::Kind::TextFile => "reading",
        complexity::Kind::Pairs => "comparing rows",
        complexity::Kind::Sort => "sorting",
        complexity::Kind::Match => "matching rows",
        complexity::Kind::Compute => "functions",
        complexity::Kind::Save => "saving",
    })
}

/// How much data there is, by its size or its values, whichever says more about
/// the work.
fn amount(amount: Amount) -> String {
    match amount.is_about_values() {
        true => format!("{} values", number(amount.values)),
        false => size(amount.bytes as u64),
    }
}

fn text(
    folder: &Path,
    project: &Project,
    found: &Preflight<'_>,
    now: Option<&Now<'_>>,
    all: bool,
) -> String {
    let name = plain(&project.name);
    if found.steps.is_empty() {
        return format!("{name}\n\n  This project has no steps to run");
    }
    let load = found.load();
    let start = format!("{name}\n\n  {}\n\n", headline(&load, TO));
    if all {
        return format!("{start}{}\n{}", table(found, &load), axes(found, &load));
    }
    let mut text = start;
    if !load.known.is_empty() {
        text += &format!("{}\n\n", weight_line(&load));
    }
    text += &unknown(found);
    text += &heaviest(&load);
    if let Some(now) = now.and_then(|now| if_run_now(found, now)) {
        text += &format!("\n{now}");
    }
    let more = show::command("preflight --all", folder);
    text + &format!("\nEvery step: {more}")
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

    let mut words = "light".to_owned();
    for (place, grade) in limits {
        words = format!("{words:<place$}{grade}");
    }
    let marks = load.known.iter();
    let marks: BTreeSet<usize> = marks
        .map(|(_, work)| place(work.amount().weight()))
        .collect();
    let heaviest = load.heaviest();
    let top = heaviest.map(|(_, work)| place(work.amount().weight()));
    let mark = |position: usize| match marks.contains(&position) {
        true => '●',
        false if limits.iter().any(|(place, _)| *place == position) => '┼',
        false => '─',
    };
    // The first place that is extreme.
    let too_much = limits[2].0;
    let mut line = String::new();
    let mut between = String::new();
    for position in 0..width {
        let mark = mark(position);
        if mark != '●' {
            between.push(mark);
            continue;
        }
        line += &TO.grey(std::mem::take(&mut between)).to_string();
        line += &match top == Some(position) {
            _ if position >= too_much => TO.red(mark).to_string(),
            true => TO.orange(mark).to_string(),
            false => TO.blue(mark).to_string(),
        };
    }
    line += &TO.grey(between).to_string();
    let mut text = format!("  {}\n  {line}", TO.grey(words));
    if let Some(((name, _), top)) = heaviest.zip(top) {
        text += &format!("\n  {:top$}{}", "", name_of_heaviest(name, load));
    }
    text
}

fn name_of_heaviest<'a>(name: &'a str, load: &Load<'_>) -> StyledObject<&'a str> {
    let grade = load.heaviest().map(|(_, work)| work.amount().grade());
    match grade {
        Some(Grade::Extreme) => TO.red(name),
        _ => TO.orange(name),
    }
}

/// The heaviest step, and the one that grows fastest if that is another.
fn heaviest(load: &Load<'_>) -> String {
    let Some((name, work)) = load.heaviest() else {
        return String::new();
    };
    if !load.data().complete {
        let word = if work.rows == 1.0 { "row" } else { "rows" };
        let columns = count(work.columns, "column");
        let table = format!("{} {word} and {columns}", rows(work));
        return format!(
            "  Heaviest so far: {}, {table}.\n",
            name_of_heaviest(name, load)
        );
    }
    let share = format!("{:.0}%", load.share(work) * 100.0);
    let mut text = format!(
        "  Heaviest: {}, {share} of the work{}.\n",
        name_of_heaviest(name, load),
        mostly(work).map_or(String::new(), |most| format!(", mostly {}", TO.blue(most)))
    );
    if let Some((fastest, other)) = load.fastest()
        && other.growth() > work.growth()
    {
        text += &format!("  Grows fastest: {fastest}.");
        if let Some(times) = other.overtakes(work) {
            let times = match times < 1.05 {
                true => "slightly".to_owned(),
                false if times < 1000.0 => format!("{} times", short(times)),
                false => format!("{} times", number(times)),
            };
            text += &format!(" It overtakes {name} when the data is {times} larger.");
        }
        text.push('\n');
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

/// Which steps nobody can judge yet, and why.
fn unknown(found: &Preflight<'_>) -> String {
    let mut reasons: BTreeMap<&Unknown, Vec<&str>> = BTreeMap::new();
    for (name, work) in &found.steps {
        if let Err(reason) = work {
            reasons.entry(reason).or_default().push(name);
        }
    }
    let open = |reason: Open| {
        let known = found.steps.iter().filter(|(_, work)| {
            let work = work.as_ref();
            work.is_ok_and(|work| work.open == Some(reason))
        });
        let names: Vec<&str> = known.map(|(name, _)| *name).collect();
        let why = match reason {
            Open::Rounds => "how many rounds a recursive query takes",
            Open::Lists => "how many rows come out of its lists or functions",
        };
        match names.is_empty() {
            true => String::new(),
            false => format!("  Not known for {}: {why}.\n", names.join(", ")),
        }
    };
    let line = |(reason, names): (&Unknown, Vec<&str>)| {
        let one = names.len() == 1;
        let pick = |single: &str, many: &str| if one { single } else { many }.to_owned();
        let why = match reason {
            Unknown::Python => pick(
                "It is Python, and its code does not tell.",
                "They are Python, and their code does not tell.",
            ),
            Unknown::Program => pick(
                "It runs a program, which does not tell.",
                "They run programs, which do not tell.",
            ),
            Unknown::Web => pick(
                "It reads data from the web, which is not looked up yet.",
                "They read data from the web, which is not looked up yet.",
            ),
            Unknown::Outside => pick(
                "It reads a file outside the project, which needs your approval first.",
                "They read files outside the project, which needs your approval first.",
            ),
            Unknown::Input => pick(
                "It needs a result that is not there yet.",
                "They need results that are not there yet.",
            ),
            Unknown::Broken(message) => plain(message).replace('\n', "\n  "),
        };
        format!("  Not known yet: {}. {why}\n", names.join(", "))
    };
    let unknown: String = reasons.into_iter().map(line).collect();
    unknown + &open(Open::Rounds) + &open(Open::Lists)
}

/// Such as "a, b and c are", or how many if that is shorter.
fn who(names: &[&str], all: usize) -> String {
    match names {
        [one] => format!("{one} is"),
        [most @ .., last] if names.len() <= MOST_NAMES => {
            format!("{} and {last} are", most.join(", "))
        }
        many => format!("{} of {all} steps are", many.len()),
    }
}

/// Nothing if everything would run, because the grade says that already.
fn if_run_now(found: &Preflight<'_>, now: &Now<'_>) -> Option<String> {
    let all = found.steps.len();
    let steps = found.steps.iter().map(|(name, _)| *name);
    let rest = steps.filter(|name| !now.runs.contains(name));
    let (skipped, done): (Vec<&str>, Vec<&str>) = rest.partition(|name| now.skipped.contains(name));
    let mut text = match now.runs.is_empty() {
        _ if done.len() + skipped.len() == 0 => return None,
        true => TO.green("nothing to do.").to_string(),
        false => {
            let left = found.load_of(&|step| now.runs.contains(step)).overall();
            let text = grade(left);
            let text = match left.grade < found.load().overall().grade {
                true => TO.green(text),
                false => coloured(TO, left.grade, text),
            };
            format!("{}.", text.bold())
        }
    };
    if done.len() == all {
        text += " Every step is up to date.";
    } else if !done.is_empty() {
        text += &format!(" {} up to date.", who(&done, all));
    }
    if !skipped.is_empty() {
        text += &format!(" {} skipped.", who(&skipped, all));
    }
    Some(format!("  If you run it now: {text}\n"))
}

fn table(found: &Preflight<'_>, load: &Load<'_>) -> String {
    const HEAD: [&str; 9] = [
        "step",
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
            cells[1] = "not known".to_owned();
            cells[8] = "unknown".to_owned();
            return cells;
        };
        let doubled = work
            .when_doubled()
            .map_or_else(none, |times| match &short(times)[..] {
                "1" => "the same work".to_owned(),
                times => format!("{times} times the work"),
            });
        let growth = work.growth().map(|growth| growth.to_string());
        [
            (*name).to_owned(),
            work.amount().grade().to_string(),
            rows(work),
            work.columns.to_string(),
            amount(work.amount()),
            size(work.amount().weight() as u64),
            mostly(work).map_or_else(none, str::to_owned),
            doubled,
            growth.unwrap_or_else(|| "unknown".to_owned()),
        ]
    };
    let rows: Vec<[String; 9]> = found.steps.iter().map(row).collect();
    let width = |column: usize| {
        let cells = rows.iter().map(|row| row[column].chars().count());
        cells.max().unwrap_or(0).max(HEAD[column].len())
    };
    let widths: Vec<usize> = (0..HEAD.len()).map(width).collect();
    let heaviest = load.heaviest().map(|(name, _)| name);

    let head: Vec<String> = HEAD
        .iter()
        .zip(&widths)
        .map(|(cell, width)| format!("{cell:<width$}"))
        .collect();
    let mut text = format!("  {}\n", TO.grey(head.join("  ").trim_end()));
    for (row, (_, work)) in rows.iter().zip(&found.steps) {
        let grade = work.as_ref().ok().map(|work| work.amount().grade());
        text.push_str("  ");
        for (column, cell) in row.iter().enumerate() {
            let space = " ".repeat(widths[column] - cell.chars().count() + 2);
            text += &match column {
                0 if heaviest == Some(cell) => {
                    format!("{}{space}", name_of_heaviest(cell, load))
                }
                1 if let Some(grade) = grade => format!("{}{space}", coloured(TO, grade, cell)),
                8 => TO.tag(cell),
                _ => format!("{cell}{space}"),
            };
        }
        text.push('\n');
    }
    let known = found
        .steps
        .iter()
        .filter_map(|(_, work)| work.as_ref().ok());
    if !load.known.is_empty() {
        text += "\n  work: takes about as long as reading this much data.\n";
    }
    text += match known.map(|work| work.basis).max() {
        Some(Basis::Sampled) => "  ~ is an estimate.\n",
        Some(Basis::Guessed) => {
            "  ~ is an estimate. It can be far off for a result that is not there yet.\n"
        }
        _ => "",
    };
    let unknown = unknown(found);
    if !unknown.is_empty() {
        text += &format!("\n{unknown}");
    }
    text
}

/// The four parts of the grade. The overall grade is the worst of them.
fn axes(found: &Preflight<'_>, load: &Load<'_>) -> String {
    let all = found.steps.len();
    let total = load.amount();
    let mut data = format!(
        "{}, for {}{}",
        size(total.weight() as u64),
        amount(total),
        if total.is_about_values() {
            ""
        } else {
            " of data"
        }
    );
    if load.unknown > 0 {
        data = format!("{data}, and {} not known", count(load.unknown, "step"));
    }
    // Nobody sees what a program does by itself.
    let known = match found.has_programs() {
        true => ", as far as known",
        false => "",
    };
    let external = match load.external {
        0 => format!("no web files or outside services{known}"),
        some => format!("{}{known}", count(some, "web file")),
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
    let width = axes.iter().map(|(_, axis, _)| grade(*axis).len()).max();
    let width = width.unwrap_or(0);
    let lines = axes.into_iter().map(|(name, axis, why)| {
        let text = format!("{:<width$}", grade(axis));
        let text = match axis.grade == worst && worst > Grade::Light {
            true => coloured(TO, axis.grade, text).bold().to_string(),
            false => text,
        };
        format!("  {name:<9}  {text}  {why}")
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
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
                known: vec![("a", &work)],
                ..Load::default()
            };
            let text = weight_line(&load);
            let line = text.lines().nth(1).expect("the line");
            let place = line.chars().position(|c| c == '●').expect("a mark") - 2;
            assert_eq!(place, expected, "{bytes}");
        }
    }
}
