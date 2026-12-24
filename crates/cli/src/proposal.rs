//! `cakrawala proposal`: what an agent wants to change, what that does, and whether the
//! user takes it. Price, results and code come from us. Only the last line is from the
//! agent.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use cakrawala_engine::branch::Branch;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::preflight::{self as weighing, Unknown};
use cakrawala_engine::project::{Project, command};
use cakrawala_engine::proposal::compare::{Compared, Counts, Table};
use cakrawala_engine::proposal::{End, Merged, NotCompared, Price, Proposal, Refused, Results};
use cakrawala_engine::store::Store;
use console::{Alignment, measure_text_width, pad_str};

use crate::preflight::{before_a_run, grade_of};
use crate::show::{To, count, number, plain, size, when};
use crate::{approve, ask, engine, own_program, progress, wallet};

const TO: To = To::Errors;

fn find(own: &Project, name: &str) -> Result<Option<Proposal>, String> {
    Proposal::open(&ask::home()?, &own.folder, name).map_err(unreadable)
}

fn unreadable(error: std::io::Error) -> String {
    format!("could not read the proposals: {error}")
}

/// Every proposal in one line.
pub fn all(folder: &Path, own: &Project) -> Result<String, String> {
    let project = plain(&own.name);
    let all = Proposal::all(&ask::home()?, &own.folder).map_err(unreadable)?;
    let Some(first) = all.first() else {
        return Ok(format!("{project}: no agent has proposed anything"));
    };
    let to = To::Output;
    let rows = all.iter().map(|proposal| {
        let (before, now) = proposal.prices();
        let steps = match proposal.steps(own) {
            Ok(steps) if steps.is_empty() => "taken".to_owned(),
            Ok(steps) => format!("{} changed", count(steps.len(), "step")),
            Err(_) => to.yellow("does not fit any more").to_string(),
        };
        let results = in_short(proposal.results(), to);
        vec![
            proposal.name.clone(),
            when(proposal.made()),
            format!(
                "{} → {}",
                grade_of(before, false, to),
                grade_of(now, false, to)
            ),
            match results.is_empty() {
                true => steps,
                false => format!("{steps}, {results}"),
            },
        ]
    });
    let rows: Vec<Vec<String>> = rows.collect();
    let next = command(&format!("proposal {}", first.name), folder);
    Ok(format!(
        "{project}\n\n{}\nLook at one: {next}",
        lines(&rows, 2)
    ))
}

/// What came out of comparing, for the end of a line.
fn in_short(results: &Results, to: To) -> String {
    let compared = results
        .ends
        .iter()
        .filter_map(|end| end.found.as_ref().ok());
    let compared: Vec<&Compared> = compared.collect();
    let is_other = |found: &&&Compared| !matches!(found, Compared::Same(_));
    match (&compared[..], compared.iter().filter(is_other).count()) {
        ([], _) if results.ends.is_empty() => String::new(),
        ([], _) => to.yellow("results not compared").to_string(),
        (_, 0) => "same results".to_owned(),
        ([Compared::Table(table)], _) if differing(table.rows) > 0 => format!(
            "{} of {} rows differ",
            whole(differing(table.rows)),
            whole(table.rows.now.max(table.rows.before))
        ),
        (all, others) => format!("{others} of {} differ", count(all.len(), "result")),
    }
}

/// Rows that are not the same, each of them once.
fn differing(rows: Counts) -> u64 {
    rows.changed + rows.gone() + rows.added()
}

pub fn show(folder: &Path, own: &Project, name: &str) -> Result<String, String> {
    let Some(proposal) = find(own, name)? else {
        let all = command("proposal", folder);
        return Err(format!(
            "there is no proposal `{}`. All of them: {all}",
            plain(&name)
        ));
    };
    let steps = proposal.steps(own).map_err(|why| cannot(&why, &proposal))?;
    if steps.is_empty() {
        return Ok(format!("{name} is taken already"));
    }
    let whole = proposal.with(own, &steps);
    let mut text = format!("{}: {}\n\n", plain(&own.name), TO.bold(name));
    let (before, now) = proposal.prices();
    text += &prices(before, now, "with this");
    text += &format!("\n{}", of_steps(&proposal, own, &steps));
    text += &of_results(proposal.results());
    text += &since(&proposal, own)?;
    if let Ok((merged, _)) = &whole {
        text += &approve::of_changes(&merged.changes(), "");
        text += &allows(own, merged)?;
    }
    text += &format!("\n  The agent says: \"{}\"\n", proposal.why());
    eprint!("{text}");

    let whole = match whole {
        Ok((merged, _)) => Some(merged),
        Err(why) => {
            eprintln!("\n{}", cannot(&why, &proposal));
            None
        }
    };
    if wallet::is_from_an_agent() {
        return Err("\nAn agent started this, and only you can take a proposal".to_owned());
    }
    if !ask::can_answer() {
        return Err("\nNothing was changed. To take it, run this in a terminal".to_owned());
    }
    let is_one = steps.len() == 1;
    let answers = match (&whole, is_one) {
        (Some(_), true) => "[y/N]",
        (Some(_), false) => "[y/N/some]",
        (None, true) => return Err("Nothing was changed".to_owned()),
        (None, false) => "[N/some]",
    };
    eprint!("\nTake it? {answers} ");
    match (&ask::answer()[..], whole) {
        ("y" | "yes", Some(merged)) => take(own, proposal, &merged, name, true),
        ("some" | "s", _) if !is_one => some(folder, own, proposal, &steps),
        _ => Ok("Nothing was changed".to_owned()),
    }
}

/// What changed in the project after everything here was worked out.
fn since(proposal: &Proposal, own: &Project) -> Result<String, String> {
    let since = proposal.since(own).map_err(|why| cannot(&why, proposal))?;
    let named = |steps: &[String]| {
        let steps: Vec<&str> = steps.iter().map(|step| &step[..]).collect();
        listed(&steps)
    };
    let mut text = String::new();
    if !since.taken.is_empty() {
        let taken = named(&since.taken);
        text += &format!("\n  You took {taken} already. \"now\" is from before that.\n");
    }
    if !since.by_user.is_empty() {
        let changed = named(&since.by_user);
        text += &format!(
            "\n  {} You changed {changed} since. Everything above is from before that.\n",
            TO.yellow("!")
        );
    }
    Ok(text)
}

/// Lets the user pick steps, and shows what those alone would do.
fn some(
    folder: &Path,
    own: &Project,
    proposal: Proposal,
    steps: &[String],
) -> Result<String, String> {
    eprint!("Which steps? ");
    let answer = ask::answer();
    let picked: Vec<String> = answer
        .split([' ', ','])
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    if picked.is_empty() {
        return Ok("Nothing was changed".to_owned());
    }
    if let Some(other) = picked.iter().find(|name| !steps.contains(name)) {
        return Err(format!(
            "`{}` is not a step of this proposal: {}. Nothing was changed",
            plain(other),
            steps.join(", ")
        ));
    }
    let (merged, along) = proposal
        .with(own, &picked)
        .map_err(|why| cannot(&why, &proposal))?;
    let taken = steps
        .iter()
        .filter(|step| picked.contains(step) || along.iter().any(|(_, needed)| needed == *step));
    let taken: Vec<&str> = taken.map(|step| &step[..]).collect();
    let mut text = String::new();
    for (step, needed) in &along {
        text += &format!("{step} needs {} too\n", TO.yellow(needed));
    }
    if !along.is_empty() {
        text.push('\n');
    }
    let names = listed(&taken);
    let is_all = taken.len() == steps.len();
    let (before, _) = proposal.prices();
    let (now, mistakes) = match is_all {
        true => (proposal.prices().1.clone(), Vec::new()),
        false => weigh(folder, own, &merged, &proposal.name)?,
    };
    if let Some((step, mistake)) = mistakes.first() {
        return Err(format!(
            "{names} cannot be taken alone, because {step} does not work then:\n  {}\nNothing was changed",
            plain(mistake)
        ));
    }
    text += &prices(before, &now, &format!("with {names}"));
    if !is_all {
        text += "\n  The results above are for all of it. This part was not compared.\n";
        text += &approve::of_changes(&merged.changes(), "");
        text += &allows(own, &merged)?;
    }
    eprint!("{text}\nTake {names}? [y/N] ");
    match ask::yes() {
        true => take(own, proposal, &merged, &names, is_all),
        false => Ok("Nothing was changed".to_owned()),
    }
}

fn take(
    own: &Project,
    proposal: Proposal,
    merged: &Merged,
    what: &str,
    is_all: bool,
) -> Result<String, String> {
    let (files, before) = merged.take(own, &proposal.name)?;
    if is_all {
        // If it stays, it only says that it is taken.
        let _ = proposal.delete();
    }
    let files: Vec<String> = files.iter().map(plain).collect();
    let files: Vec<&str> = files.iter().map(|name| &name[..]).collect();
    let is = if what.contains(" and ") { "are" } else { "is" };
    let place = before.strip_prefix(&own.folder).ok().map(Path::to_owned);
    Ok(format!(
        "{} {is} {}: {} changed\nYour version from before is in {}/",
        what,
        TO.green("taken"),
        listed(&files),
        place.unwrap_or(before).display()
    ))
}

/// How heavy the project would be with some of the steps, and the steps that would not
/// work any more.
fn weigh(
    folder: &Path,
    own: &Project,
    merged: &Merged,
    name: &str,
) -> Result<(Price, Vec<(String, String)>), String> {
    let project = &merged.project;
    let stop = AtomicBool::new(false);
    let unusable = |error: std::io::Error| format!("could not use the saved results: {error}");
    let engine = engine()?;
    let news = ask::approvals()?
        .news_of_branch(own, project)
        .map_err(|error| format!("could not find out what is new: {error}"))?;
    // It knows most of the steps. If the agent has none any more, the project has to do.
    let store = Branch::open(folder, name).map_or_else(|_| Store::new(folder), |it| it.store());
    let _in_use = store.in_use().map_err(unusable)?;
    let found = match (news.is_empty(), ask::approval_to_look(own)) {
        (true, Ok(approved)) => {
            let mut ledger = Ledger::open(&store).map_err(unusable)?;
            if let Some(computer) = ask::computer() {
                ledger = ledger.on(computer);
            }
            let data = progress::look(project, &store, &engine, &approved, &stop, None);
            before_a_run(project, &approved, &data, &store, &ledger, &engine, &stop)
                .map_err(unusable)?
        }
        _ => weighing::look(project, None, false, None, &engine, &stop),
    };
    let broken = found.steps.iter().filter_map(|(step, work)| match work {
        Err(Unknown::Broken(why)) => Some(((*step).to_owned(), why.clone())),
        _ => None,
    });
    let broken = broken.collect();
    Ok((Price::of(&found), broken))
}

/// Why nothing can be taken, and what helps.
fn cannot(why: &Refused, proposal: &Proposal) -> String {
    let again = "Ask the agent to start again from your version. Nothing was changed.";
    match why {
        Refused::YouChanged(step, file) => {
            let what = match file == "cakrawala.toml" {
                true => format!("{step} in cakrawala.toml"),
                false => file.clone(),
            };
            format!(
                "{step} cannot be taken: you changed {what} after {} began\n{again}",
                proposal.name
            )
        }
        Refused::Mistakes(problems) => {
            let problems = problems
                .iter()
                .map(|problem| format!("  {}", plain(problem)));
            let problems: Vec<String> = problems.collect();
            format!(
                "This does not fit your project as it is now:\n{}\n{again}",
                problems.join("\n")
            )
        }
        Refused::Because(why) => format!("{}. Nothing was changed.", plain(why)),
    }
}

fn prices(before: &Price, now: &Price, title: &str) -> String {
    let through = |price: &Price| match price.complete {
        true => size(price.weight),
        false if price.weight == 0.0 => "not known yet".to_owned(),
        false => format!("at least {}", size(price.weight)),
    };
    let lighter = match now.weight < before.weight && now.complete {
        true => TO.green(through(now)).to_string(),
        false => through(now),
    };
    let rows = [
        vec![String::new(), "now".to_owned(), title.to_owned()],
        vec![
            "grade".to_owned(),
            grade_of(before, true, TO),
            grade_of(now, true, TO),
        ],
        vec!["go through".to_owned(), through(before), lighter],
    ];
    lines(&rows, 2)
}

/// The steps that change, and those that get something else because of that.
fn of_steps(proposal: &Proposal, own: &Project, changed: &[String]) -> String {
    let (before, now) = proposal.prices();
    let weight = |price: &Price, step: &str| {
        price.steps.get(step).map(|weight| match weight {
            None => "not known yet".to_owned(),
            Some((weight, true)) => size(*weight),
            Some((weight, false)) => format!("at least {}", size(*weight)),
        })
    };
    let columns = |step: &str| {
        let other = proposal.results().columns.iter().find(|it| it.step == step);
        other
            .map(|other| of_columns(&other.gone, &other.new))
            .unwrap_or_default()
    };
    let ends = proposal.results().ends.iter().map(|end| &end.step);
    let same = ends.filter(|step| !changed.contains(step));
    let mut seen = BTreeSet::new();
    let steps = changed.iter().chain(same).filter(|step| seen.insert(*step));
    let rows = steps.map(|step| {
        let is_own = own.nodes.iter().any(|node| &node.name == step);
        let (before, now) = (weight(before, step), weight(now, step));
        let word = match (changed.contains(step), is_own, &now) {
            (false, ..) => "same code".to_owned(),
            (true, false, _) => TO.yellow("new").to_string(),
            (true, true, None) => TO.yellow("gone").to_string(),
            (true, true, _) => "changed".to_owned(),
        };
        let weights = match (before, now) {
            (Some(before), Some(now)) if before == now => now,
            (Some(before), Some(now)) => format!("{before} → {now}"),
            (before, now) => now.or(before).unwrap_or_default(),
        };
        vec![step.clone(), word, weights, columns(step)]
    });
    lines(&rows.collect::<Vec<_>>(), 2)
}

fn of_columns(gone: &[String], new: &[String]) -> String {
    let named = |names: &[String]| {
        let word = if names.len() == 1 {
            "column"
        } else {
            "columns"
        };
        let names: Vec<&str> = names.iter().map(|name| &name[..]).collect();
        format!("the {word} {}", listed(&names))
    };
    let mut parts = Vec::new();
    if !gone.is_empty() {
        let text = format!("no longer gives {}", named(gone));
        parts.push(TO.yellow(text).to_string());
    }
    if !new.is_empty() {
        parts.push(format!("also gives {}", named(new)));
    }
    parts.join(", ")
}

fn of_results(results: &Results) -> String {
    if results.ends.is_empty() {
        return String::new();
    }
    let was_compared = results.ends.iter().any(|end| end.found.is_ok());
    let mut text = match was_compared {
        true => "\n  Results, compared on all data:\n".to_owned(),
        false => "\n  Results:\n".to_owned(),
    };
    let name = |end: &End| match &end.output {
        Some(output) => format!("{}.{output}", end.step),
        None => end.step.clone(),
    };
    let width = results
        .ends
        .iter()
        .map(|end| name(end).len())
        .max()
        .unwrap_or(0);
    for end in &results.ends {
        let (line, below) = one(end);
        text += &format!("\n  {:<width$}  {line}\n", name(end));
        for line in below {
            text += &format!("  {:<width$}  {line}\n", "");
        }
    }
    text
}

/// What to say about one result, and the lines below that.
fn one(end: &End) -> (String, Vec<String>) {
    let yellow = |text: String| TO.yellow(text).to_string();
    let compared = match &end.found {
        Ok(compared) => compared,
        Err(why) => return (yellow(not_compared(&end.step, why)), Vec::new()),
    };
    match compared {
        Compared::Same(Some(rows)) => {
            let rows = rows_of(*rows);
            (format!("{rows}, {}", TO.green("all the same")), Vec::new())
        }
        Compared::Same(None) => (TO.green("the same").to_string(), Vec::new()),
        Compared::Table(table) => of_table(table),
        Compared::Files(files) => (counted(*files, "file"), Vec::new()),
        Compared::Other => (yellow("not the same".to_owned()), Vec::new()),
        Compared::OtherKind => (yellow("another kind of result".to_owned()), Vec::new()),
    }
}

fn not_compared(end: &str, why: &NotCompared) -> String {
    let named = |step: &str| {
        if step == end {
            "it".to_owned()
        } else {
            step.to_owned()
        }
    };
    match why {
        NotCompared::New => "new, so there is nothing to compare".to_owned(),
        NotCompared::NoResult => {
            "cannot be compared, because it did not run in your project yet".to_owned()
        }
        NotCompared::NotRun => "cannot be compared, because the agent did not run it".to_owned(),
        NotCompared::Varies(step) => {
            format!(
                "cannot be compared, because {} differs on every run",
                named(step)
            )
        }
        NotCompared::YouChanged(step) => {
            format!(
                "cannot be compared, because you changed {} after the agent began",
                named(step)
            )
        }
        NotCompared::Failed(why) => format!("could not be compared: {why}"),
    }
}

/// Such as `265 rows, of which 3 differ`.
fn counted(counts: Counts, thing: &str) -> String {
    let mut parts = Vec::new();
    if counts.changed > 0 {
        let differ = if counts.changed == 1 {
            "differs"
        } else {
            "differ"
        };
        parts.push(
            TO.yellow(format!("{} {differ}", whole(counts.changed)))
                .to_string(),
        );
    }
    let (gone, added) = (counts.gone(), counts.added());
    if added > 0 {
        parts.push(
            TO.yellow(format!("{} only with this", whole(added)))
                .to_string(),
        );
    }
    let all = format!(
        "{} {thing}{}",
        whole(counts.now),
        if counts.now == 1 { "" } else { "s" }
    );
    let mut text = match &parts[..] {
        [] if gone == 0 => format!("{all}, {}", TO.green("all the same")),
        [] => all,
        parts => format!("{all}, of which {}", parts.join(" and ")),
    };
    if gone > 0 {
        let text_ = format!("{} only now", whole(gone));
        text += &format!(", and {}", TO.yellow(text_));
    }
    text
}

fn of_table(table: &Table) -> (String, Vec<String>) {
    let mut below = Vec::new();
    let columns = of_columns(&table.columns_gone, &table.columns_new);
    if !columns.is_empty() {
        below.push(columns);
    }
    for (name, before, now) in &table.types {
        below.push(format!("{name}: {before} → {}", TO.yellow(now)));
    }
    if table.examples.is_empty() {
        return (counted(table.rows, "row"), below);
    }
    let mut rows = vec![
        table
            .key
            .iter()
            .chain(&table.columns)
            .cloned()
            .collect::<Vec<_>>(),
    ];
    for example in &table.examples {
        let mut row: Vec<String> = example.key.iter().map(value).collect();
        let place = match (&example.before, &example.now) {
            (Some(before), Some(now)) => {
                let cells = before
                    .iter()
                    .zip(now)
                    .map(|(before, now)| match before == now {
                        true => value(now),
                        false => format!("{} → {}", value(before), TO.yellow(value(now))),
                    });
                row.extend(cells);
                String::new()
            }
            (Some(before), None) => {
                row.extend(before.iter().map(value));
                TO.grey("only now").to_string()
            }
            (_, now) => {
                row.extend(now.iter().flatten().map(value));
                TO.grey("only with this").to_string()
            }
        };
        row.push(place);
        rows.push(row);
    }
    let shown = table.examples.len() as u64;
    let more = differing(table.rows).saturating_sub(shown);
    below.extend(lines(&rows, 0).lines().map(str::to_owned));
    if more > 0 {
        below.push(TO.grey(format!("and {} more", whole(more))).to_string());
    }
    (counted(table.rows, "row"), below)
}

/// Large whole numbers get commas. Years and codes do not.
fn value(value: &Option<String>) -> String {
    let Some(text) = value else {
        return TO.grey("nothing").to_string();
    };
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", &text[..]),
    };
    let (start, rest) = digits.split_once('.').unwrap_or((digits, ""));
    let is_number = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    let is_long = (5..=15).contains(&start.len()) && !start.starts_with('0');
    if !is_long || !is_number(start) || !is_number(rest) {
        return text.clone();
    }
    let point = if rest.is_empty() { "" } else { "." };
    let start = start.parse().map_or_else(|_| start.to_owned(), whole);
    format!("{sign}{start}{point}{rest}")
}

fn whole(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn rows_of(rows: u64) -> String {
    match rows {
        1 => "1 row".to_owned(),
        rows => format!("{} rows", number(rows as f64)),
    }
}

/// What the project would do on this computer that it does not do now.
fn allows(own: &Project, merged: &Merged) -> Result<String, String> {
    let unclear = |error: std::io::Error| format!("could not find out what is new: {error}");
    let has_sandbox = cakrawala_engine::guard::Guard::new(own_program()?).has_sandbox()?;
    let approvals = ask::approvals()?;
    let before = approvals.question(own, has_sandbox).map_err(unclear)?;
    let now = approvals
        .question(&merged.project, has_sandbox)
        .map_err(unclear)?;
    let before = before.map(|question| question.wants).unwrap_or_default();
    let mut news = now.map(|question| question.wants).unwrap_or_default();
    news.retain(|want| !before.contains(want));
    if news.is_empty() {
        return Ok(String::new());
    }
    let mut text = format!(
        "\n  {} With this, your project would do this on your computer:\n",
        TO.yellow("!")
    );
    text += &ask::wants(&news, has_sandbox, false);
    if !has_sandbox {
        text += &ask::no_sandbox();
    }
    text.push('\n');
    Ok(text)
}

/// Such as `a, b and c`.
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Each row in a line, with its cells under those of the others.
fn lines(rows: &[Vec<String>], indent: usize) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            let cells = rows.iter().filter_map(|row| row.get(column));
            cells
                .map(|cell| measure_text_width(cell))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut text = String::new();
    for row in rows {
        let cells = row.iter().zip(&widths);
        let cells = cells.map(|(cell, width)| pad_str(cell, *width, Alignment::Left, None));
        let line = cells.collect::<Vec<_>>().join("  ");
        text += &format!("{:indent$}{}\n", "", line.trim_end());
    }
    text
}
