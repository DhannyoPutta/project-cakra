//! `cakrawala proposal`: what an agent wants to change, what that does, and whether the
//! user takes it. Price, results and code come from us, and the reason from the agent. The
//! agent also chose the code and the names of columns, so all of that is made safe to show
//! before it gets here.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cakrawala_engine::branch::Branch;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::preflight::{self as weighing, Unknown};
use cakrawala_engine::project::{Project, command};
use cakrawala_engine::proposal::compare::{Compared, Counts, Nearly, Table};
use cakrawala_engine::proposal::refusal::LONGEST;
use cakrawala_engine::proposal::{
    self, Against, End, Merged, NotCompared, Price, Proposal, Refused, Results, Since,
};
use cakrawala_engine::store::Store;
use console::{Alignment, measure_text_width, pad_str};

use crate::preflight::{before_a_run, grade_of};
use crate::show::{To, count, number, plain, size, when};
use crate::{approve, ask, engine, own_program, progress, wallet};

const TO: To = To::Errors;

fn find(own: &Project, name: &str) -> Result<Option<Proposal>, String> {
    Proposal::open(&ask::home()?, &own.folder, name).map_err(unreadable)
}

/// One word can also be the folder, as in the other commands.
pub fn what(name: Option<String>, folder: PathBuf) -> (Option<String>, PathBuf) {
    let has_project = |folder: &Path| folder.join("cakrawala.toml").is_file();
    let is_folder = |name: &str| {
        let is_path = name.contains(['/', '\\', '.']);
        has_project(Path::new(name)) && (is_path || !has_project(&folder))
    };
    match name {
        Some(name) if is_folder(&name) => (None, name.into()),
        name => (name, folder),
    }
}

/// What follows `--refuse` can also be the folder, because the reason can be left out.
pub fn reason(
    refuse: Option<Option<String>>,
    folder: PathBuf,
) -> (Option<Option<String>>, PathBuf) {
    match refuse {
        Some(Some(word))
            if folder == Path::new(".") && Path::new(&word).join("cakrawala.toml").is_file() =>
        {
            (Some(None), word.into())
        }
        refuse => (refuse, folder),
    }
}

fn unreadable(error: std::io::Error) -> String {
    format!("could not read the proposals: {error}")
}

/// Says it if the last one was taken only in part, because the computer went off. Returns
/// whether that is so. Everything else can go on.
pub fn interrupted(folder: &Path) -> bool {
    let half = match proposal::interrupted(folder) {
        Ok(Some(half)) => half,
        Ok(None) => return false,
        Err(error) => {
            eprintln!("{}\n", unreadable(error));
            return false;
        }
    };
    let named = |files: &[String]| {
        let files: Vec<&str> = files.iter().map(|name| &name[..]).collect();
        listed(&files)
    };
    let delete = match half.new.is_empty() {
        true => String::new(),
        false => format!(", and delete {}", named(&half.new)),
    };
    eprintln!(
        "{} Taking {} did not get to its end: {} changed, but not {}.\n  \
         Take it again, or copy your versions from before back: {}{delete}\n",
        TO.yellow("!"),
        half.name,
        named(&half.changed),
        named(&half.same),
        plain(&half.before.display())
    );
    true
}

/// Every proposal in one line.
pub fn all(folder: &Path, own: &Project) -> Result<String, String> {
    let project = plain(&own.name);
    let (all, damaged) = Proposal::all(&ask::home()?, &own.folder).map_err(unreadable)?;
    if all.is_empty() && damaged.is_empty() {
        return Ok(format!("{project}: no agent has proposed anything"));
    }
    let to = To::Output;
    let rows = all.iter().map(|proposal| {
        let (before, now) = proposal.prices();
        let steps = match proposal.against(own).map(|against| against.steps()) {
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
    let damaged = damaged.into_iter().map(|name| {
        let what = to.yellow("damaged").to_string();
        let what = format!("{what}; ask the agent to propose it again");
        vec![name, String::new(), String::new(), what]
    });
    let rows: Vec<Vec<String>> = rows.chain(damaged).collect();
    let mut text = format!("{project}\n\n{}", lines(&rows, 2));
    if let Some(first) = all.first() {
        let next = command(&format!("proposal {}", first.name), folder);
        text += &format!("\nLook at one: {next}");
    }
    Ok(text.trim_end().to_owned())
}

/// What came out of comparing, for the end of a line. It never sounds as if more was
/// compared than was.
fn in_short(results: &Results, to: To) -> String {
    let is_new = |end: &&End| matches!(end.found, Err(NotCompared::New));
    let known = results.ends.iter().filter(|end| !is_new(end)).count();
    let compared = results.ends.iter();
    let compared = compared.filter_map(|end| end.found.as_ref().ok());
    let compared: Vec<&Compared> = compared.collect();
    let is_other = |found: &&&Compared| match found {
        Compared::Same(_) => false,
        Compared::Nearly(found) => found.written,
        _ => true,
    };
    let has = |what: fn(&Nearly) -> bool| {
        let mut all = compared.iter();
        all.any(|found| matches!(found, Compared::Nearly(found) if what(found)))
    };
    let mut but = String::new();
    if has(|found| found.last_digits) {
        but += &format!(" {LAST_DIGITS}");
    }
    if has(|found| found.order) {
        but += ", in another order";
    }
    let missing = known - compared.len();
    let others = compared.iter().filter(is_other).count();
    let text = match &compared[..] {
        [] if results.ends.is_empty() => return String::new(),
        [] if known == 0 => return count(results.ends.len(), "new result"),
        [] => return to.yellow("results not compared").to_string(),
        all if others == 0 && missing > 0 => {
            let are = format!("{} of {} compared", all.len(), count(known, "result"));
            return to.yellow(format!("{are}, the same{but}")).to_string();
        }
        _ if others == 0 => format!("same results{but}"),
        [Compared::Table(table)] if differing(table.rows) > 0 => {
            let (rows, most) = (table.rows, table.rows.now.max(table.rows.before));
            let differ = match table.key.is_empty() {
                // A changed row is gone once and added once.
                true => rows.gone().max(rows.added()),
                false => differing(rows).min(most),
            };
            format!("{} of {} rows differ", whole(differ), whole(most))
        }
        all => format!(
            "{others} of {} {}",
            count(all.len(), "result"),
            if others == 1 { "differs" } else { "differ" }
        ),
    };
    match missing {
        0 => text,
        _ => {
            let missing = to.yellow(format!("{missing} not compared"));
            format!("{text}, {missing}")
        }
    }
}

/// Rows that are not the same, each of them once.
fn differing(rows: Counts) -> u64 {
    rows.changed + rows.gone() + rows.added()
}

/// When a proposal is to be refused, and nobody says which one.
pub fn which(folder: &Path) -> String {
    let all = command("proposal", folder);
    format!("say which one to refuse: cakrawala proposal NAME --refuse. All of them: {all}")
}

/// Deletes a proposal. The agent can read `why`.
pub fn refuse(
    folder: &Path,
    own: &Project,
    name: &str,
    why: Option<String>,
) -> Result<String, String> {
    if wallet::is_from_an_agent() {
        return Err("An agent started this, and only you can refuse a proposal".to_owned());
    }
    let why = why.map(|why| why.trim().to_owned());
    let why = why.filter(|why| !why.is_empty());
    if why
        .as_ref()
        .is_some_and(|why| why.chars().count() > LONGEST)
    {
        return Err(format!(
            "the reason can have at most {LONGEST} characters. Nothing was changed"
        ));
    }
    let proposal = find(own, name)?.ok_or_else(|| no_such(folder, name))?;
    let has_reason = why.is_some();
    let is_done = proposal
        .refuse(&ask::home()?, own, why)
        .map_err(|error| format!("could not delete the proposal: {error}"))?;
    if !is_done {
        let next = command(&format!("proposal {name}"), folder);
        return Err(format!(
            "the agent has just proposed something else as {name}, so nothing was refused. \
             Look at that first: {next}"
        ));
    }
    let hears = match has_reason {
        true => "The agent reads your reason when it looks again.",
        false => "The agent hears that when it looks again.",
    };
    Ok(format!(
        "{name} is refused, and your project is as it was.\n{hears}"
    ))
}

fn no_such(folder: &Path, name: &str) -> String {
    let all = command("proposal", folder);
    format!(
        "there is no proposal `{}`. All of them: {all}",
        plain(&name)
    )
}

/// The user said no, perhaps only for now.
fn stays(folder: &Path, name: &str) -> String {
    let refuse = format!("{} --refuse", command(&format!("proposal {name}"), folder));
    format!(
        "\nNothing changed. The proposal stays here until you decide.\nTo refuse it for good: {}",
        To::Output.yellow(refuse)
    )
}

/// `is_half` is what `interrupted` said.
pub fn show(folder: &Path, own: &Project, name: &str, is_half: bool) -> Result<String, String> {
    let proposal = find(own, name)?.ok_or_else(|| no_such(folder, name))?;
    let against = proposal
        .against(own)
        .map_err(|why| cannot(&why, &proposal))?;
    let steps = against.steps();
    if steps.is_empty() {
        return Ok(format!("{name} is taken already"));
    }
    let whole = against.with(&steps);
    let mut since = against.since();
    if !is_half {
        since.by_user.append(&mut since.partly);
    }
    let made = TO.grey(format!("proposed {}", when(proposal.made())));
    let mut text = format!("{}: {}  {made}\n\n", plain(&own.name), TO.bold(name));
    let (before, now) = proposal.prices();
    text += &prices(before, now, "with this");
    text += &format!("\n{}", of_steps(&proposal, &against, own, &steps));
    text += &of_results(proposal.results());
    text += &of_since(&since);
    let mut shown = None;
    if let Ok((merged, _)) = &whole {
        let changes = of_changes(own, &proposal, merged)?;
        text += &changes;
        shown = Some(changes);
        // Nobody has seen yet how it fits to what the user did since.
        if !since.by_user.is_empty() {
            let (_, mistakes) = weigh(folder, own, merged, name)?;
            for (step, mistake) in mistakes {
                let fails = TO.yellow(format!("{step} would not work"));
                text += &format!("\n  ! With your own changes, {fails}:\n    ");
                text += &format!("{}\n", indented(&mistake));
            }
        }
    }
    text += &format!("\n{}", words_of_agent(&proposal.why(), width()));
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
        ("y" | "yes", Some(merged)) => take(folder, own, proposal, &merged, name, true),
        ("some" | "s", _) if !is_one => some(folder, own, proposal, &steps, shown.as_deref()),
        _ => Ok(stays(folder, name)),
    }
}

/// All that would be different in the project: its files, and what it may do.
fn of_changes(own: &Project, proposal: &Proposal, merged: &Merged) -> Result<String, String> {
    let mut text = approve::of_changes(&merged.changes(), "", &proposal.files());
    text += &of_others(merged);
    text += &of_those_that_stay(&merged.stay);
    text += &allows(own, merged)?;
    Ok(text)
}

/// The lines of a mistake below each other.
fn indented(text: &str) -> String {
    let lines: Vec<String> = text.lines().map(|line| plain(&line)).collect();
    lines.join("\n    ")
}

/// How wide a line can be.
fn width() -> usize {
    let (_, columns) = console::Term::stderr().size();
    usize::from(columns).clamp(40, 80)
}

/// In one line, or with a mark before each. A long text could otherwise fill up its line so
/// that the rest looks like a line of ours.
fn words_of_agent(why: &str, width: usize) -> String {
    let line = format!("  The agent says: \"{why}\"");
    if measure_text_width(&line) < width {
        return format!("{line}\n");
    }
    let room = width - 6;
    let mut lines = vec![String::new()];
    for word in why.split(' ') {
        let line = lines.last_mut().expect("one");
        let space = if line.is_empty() { "" } else { " " };
        if measure_text_width(line) + space.len() + measure_text_width(word) <= room {
            line.push_str(space);
            line.push_str(word);
            continue;
        }
        // Nobody has to put a space anywhere.
        let mut line = String::new();
        if lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        for c in word.chars() {
            line.push(c);
            if measure_text_width(&line) > room {
                line.pop();
                lines.push(std::mem::replace(&mut line, c.to_string()));
            }
        }
        lines.push(line);
    }
    let lines = lines.iter().map(|line| format!("  │ {line}\n"));
    format!("  The agent says:\n{}", lines.collect::<String>())
}

/// What changed in the project after everything here was worked out.
fn of_since(since: &Since) -> String {
    let named = |steps: &[String]| {
        let steps: Vec<&str> = steps.iter().map(|step| &step[..]).collect();
        listed(&steps)
    };
    let mut text = String::new();
    if !since.taken.is_empty() {
        let taken = named(&since.taken);
        text += &format!("\n  You took {taken} already. \"now\" is from before that.\n");
    }
    if !since.taken_older.is_empty() {
        let taken = named(&since.taken_older);
        text +=
            &format!("\n  You took an earlier version of {taken}. \"now\" is from before that.\n");
    }
    let mark = TO.yellow("!");
    if !since.by_user.is_empty() {
        let changed = named(&since.by_user);
        text += &format!(
            "\n  {mark} You changed {changed} since. Everything above is from before that.\n"
        );
    }
    if !since.data.is_empty() {
        let changed = named(&since.data);
        text += &format!(
            "\n  {mark} The data of {changed} changed since. Everything above is about the old data.\n"
        );
    }
    text
}

/// The steps of the user that get another file, although the agent did not touch them.
fn of_others(merged: &Merged) -> String {
    let others = merged.others.iter().map(|(step, file)| {
        let step = TO.yellow(step);
        format!(
            "\n  ! Your step {step} uses {} too, so this changes it.\n",
            plain(file)
        )
    });
    others.collect()
}

/// Files that the results were worked out without.
fn of_those_that_stay(files: &[String]) -> String {
    if files.is_empty() {
        return String::new();
    }
    let (are, stay) = match files.len() {
        1 => ("is", "stays"),
        _ => ("are", "stay"),
    };
    let more = format!("{} more", files.len().saturating_sub(MOST_FILES));
    let mut named: Vec<&str> = files.iter().map(|name| &name[..]).collect();
    if named.len() > MOST_FILES {
        named.truncate(MOST_FILES);
        named.push(&more);
    }
    let files = listed(&named);
    format!(
        "\n  {} {files} {are} not in the proposal, but {stay} in your project, so results can be different.\n",
        TO.yellow("!")
    )
}

/// How many files of one kind are named.
const MOST_FILES: usize = 4;

/// Lets the user pick steps, and shows what those alone would do. `shown` has the changes
/// that are on the screen already. The project can be another one since then.
fn some(
    folder: &Path,
    own: &Project,
    proposal: Proposal,
    steps: &[String],
    shown: Option<&str>,
) -> Result<String, String> {
    eprint!("Which steps? Of {}: ", steps.join(" "));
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
    let against = proposal
        .against(own)
        .map_err(|why| cannot(&why, &proposal))?;
    let (merged, along) = against
        .with(&picked)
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
    let since = against.since();
    let (now, mistakes) = match is_all {
        true if since.by_user.is_empty() && since.partly.is_empty() => {
            (proposal.prices().1.clone(), Vec::new())
        }
        _ => weigh(folder, own, &merged, &proposal.name)?,
    };
    if let Some((step, mistake)) = mistakes.first() {
        return Err(format!(
            "{names} cannot be taken{}, because {step} does not work then:\n    {}\nNothing was changed",
            if is_all { "" } else { " alone" },
            indented(mistake)
        ));
    }
    text += &prices(before, &now, &format!("with {names}"));
    if !is_all {
        text += "\n  The results above are for all of it. This part was not compared.\n";
    }
    let changes = of_changes(own, &proposal, &merged)?;
    if shown != Some(&changes[..]) {
        text += &changes;
    }
    eprint!("{text}\nTake {names}? [y/N] ");
    match ask::yes() {
        true => take(folder, own, proposal, &merged, &names, is_all),
        false => Ok(stays(folder, &proposal.name)),
    }
}

fn take(
    folder: &Path,
    own: &Project,
    proposal: Proposal,
    merged: &Merged,
    what: &str,
    is_all: bool,
) -> Result<String, String> {
    let (files, before) = merged.take(own, &proposal.name)?;
    let again = command(&format!("proposal {}", proposal.name), folder);
    // If it cannot be deleted, it only says that it is taken.
    let more = match proposal.settle(own, merged, is_all) {
        Ok(true) => format!(
            "\n{} The agent has proposed something else in the meantime: {again}",
            TO.yellow("!")
        ),
        _ => String::new(),
    };
    let files: Vec<String> = files.iter().map(plain).collect();
    let files: Vec<&str> = files.iter().map(|name| &name[..]).collect();
    let is = if what.contains(" and ") { "are" } else { "is" };
    let place = before.strip_prefix(&own.folder).ok().map(Path::to_owned);
    Ok(format!(
        "{} {is} {}: {} changed\nYour version from before is in {}/{more}",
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
    // It knows most of the steps, and what the user said yes to. If the agent has none any
    // more, the project has to do.
    let branch = Branch::open(folder, name).ok();
    let place = branch.as_ref().map_or(folder, |branch| branch.folder());
    let news = ask::approvals()?
        .news_of_branch(own, place, project)
        .map_err(|error| format!("could not find out what is new: {error}"))?;
    let store = branch
        .as_ref()
        .map_or_else(|| Store::new(folder), Branch::store);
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
        Refused::FileExists(step, file) => format!(
            "{step} cannot be taken: it makes {file}, and you have a file with that name that no step uses\n\
             Move yours away, or ask the agent for another name. Nothing was changed."
        ),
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
fn of_steps(
    proposal: &Proposal,
    against: &Against<'_>,
    own: &Project,
    changed: &[String],
) -> String {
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
        let word = match (changed.contains(step), is_own, against.keeps(step)) {
            (false, ..) => "same code".to_owned(),
            (true, false, _) => TO.yellow("new").to_string(),
            (true, true, false) => TO.yellow("gone").to_string(),
            (true, true, true) => "changed".to_owned(),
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
        return of_between(&results.between);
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
    text + &of_between(&results.between)
}

/// Nobody should take "all the same" for these too.
fn of_between(steps: &[String]) -> String {
    if steps.is_empty() {
        return String::new();
    }
    let steps: Vec<&str> = steps.iter().map(|step| &step[..]).collect();
    let them = if steps.len() == 1 { "it" } else { "them" };
    let not = TO.yellow("Not compared");
    let steps = listed(&steps);
    format!("\n  {not}, because other steps go on from {them}: {steps}\n")
}

/// What to say about one result, and the lines below that.
fn one(end: &End) -> (String, Vec<String>) {
    let yellow = |text: String| TO.yellow(text).to_string();
    let compared = match &end.found {
        Ok(compared) => compared,
        Err(why) => return (yellow(not_compared(&end.step, why)), Vec::new()),
    };
    match compared {
        Compared::Same(rows) => (same(*rows, false), Vec::new()),
        Compared::Table(table) => of_table(table),
        Compared::Nearly(found) => (nearly(found), Vec::new()),
        Compared::Values(before, now) => (format!("{before} → {}", TO.yellow(now)), Vec::new()),
        Compared::Files { counts, unseen } => {
            let unseen = unseen.iter().map(|unseen| {
                let hidden = if unseen.is_hidden { "hidden " } else { "" };
                let what = if unseen.is_folder { "folder" } else { "file" };
                yellow(format!("the {hidden}{what} {} differs", unseen.name))
            });
            (counted(*counts, "file"), unseen.collect())
        }
        Compared::Other => (yellow("not the same".to_owned()), Vec::new()),
        Compared::OtherKind => (yellow("another kind of result".to_owned()), Vec::new()),
    }
}

/// Such as `199 rows, the same except for the last digits`.
fn nearly(found: &Nearly) -> String {
    let mut text = same(found.rows, found.last_digits);
    if found.order {
        text += &format!(", {}", TO.yellow("in another order"));
    }
    if found.written {
        let but = TO.yellow("the file is written in another way");
        text += &format!(", but {but}");
    }
    text
}

fn same(rows: Option<u64>, last_digits: bool) -> String {
    let same = match (last_digits, rows) {
        (true, _) => format!("{} {}", TO.green("the same"), TO.yellow(LAST_DIGITS)),
        (false, None) => TO.green("the same").to_string(),
        (false, Some(_)) => TO.green("all the same").to_string(),
    };
    match rows {
        Some(rows) => format!("{}, {same}", rows_of(rows)),
        None => same,
    }
}

const LAST_DIGITS: &str = "except for the last digits";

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
        NotCompared::Gone => "gone with this".to_owned(),
        NotCompared::Data => "is a data file now, so it was not compared".to_owned(),
        NotCompared::NoResult => {
            "cannot be compared, because it did not run in your project as that is now".to_owned()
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
            TO.yellow(format!("{} only in the proposal", whole(added)))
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
        let text_ = format!("{} only in yours", whole(gone));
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
    if table.is_moved {
        let moved = TO.yellow("the columns are in another order");
        below.push(moved.to_string());
    }
    if table.is_written {
        let written = TO.yellow("the file is written in another way too");
        below.push(written.to_string());
    }
    let is_all = table.columns_gone.is_empty() && table.columns_new.is_empty();
    if differing(table.rows) == 0 {
        let rows = rows_of(table.rows.now);
        let mut text = match is_all {
            true => same(Some(table.rows.now), table.last_digits),
            false => {
                let same = TO.green("the same in the columns that both have");
                format!("{rows}, {same}")
            }
        };
        if !is_all && table.last_digits {
            text += &format!(" {}", TO.yellow(LAST_DIGITS));
        }
        if table.is_reordered {
            text += &format!(", {}", TO.yellow("in another order"));
        }
        return (text, below);
    }
    if table.is_reordered {
        let moved = TO.yellow("the rows that both have are in another order");
        below.push(moved.to_string());
    }
    if table.examples.is_empty() {
        return (counted(table.rows, "row"), below);
    }
    let (of_key, of_columns) = table.are_numbers.split_at(table.key.len());
    let mut rows = vec![
        table
            .key
            .iter()
            .chain(&table.columns)
            .cloned()
            .collect::<Vec<_>>(),
    ];
    for example in &table.examples {
        let values = |values: &[Option<String>], are_numbers: &[bool]| {
            let values = values.iter().zip(are_numbers);
            let values = values.map(|(text, is_number)| value(text, *is_number));
            values.collect::<Vec<_>>()
        };
        let mut row = values(&example.key, of_key);
        let place = match (&example.before, &example.now) {
            (Some(before), Some(now)) => {
                let (before, now) = (values(before, of_columns), values(now, of_columns));
                let cells = before.into_iter().zip(now);
                row.extend(cells.map(|(before, now)| match before == now {
                    true => now,
                    false => format!("{before} → {}", TO.yellow(now)),
                }));
                String::new()
            }
            (Some(before), None) => {
                row.extend(values(before, of_columns));
                TO.grey("only in yours").to_string()
            }
            (_, now) => {
                row.extend(values(now.as_deref().unwrap_or_default(), of_columns));
                TO.grey("only in the proposal").to_string()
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
    if !table.others.is_empty() {
        let others = table.others.iter().map(|(name, count)| {
            let rows = if *count == 1 { "row" } else { "rows" };
            format!("{name} in {} {rows}", whole(*count))
        });
        let mut others = others.collect::<Vec<_>>().join(", ");
        if table.more_others > 0 {
            others += &format!(" and {} more", whole(table.more_others));
        }
        below.push(TO.yellow(format!("also differ: {others}")).to_string());
    }
    if table.last_digits {
        let text = "some of the other rows are the same except for the last digits";
        below.push(TO.yellow(text).to_string());
    }
    (counted(table.rows, "row"), below)
}

/// Large numbers get commas. A text such as a postcode does not, and a year neither.
fn value(value: &Option<String>, is_number: bool) -> String {
    let Some(text) = value else {
        return TO.grey("nothing").to_string();
    };
    if !is_number {
        return text.clone();
    }
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", &text[..]),
    };
    let (start, rest) = digits.split_once('.').unwrap_or((digits, ""));
    let is_whole = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    let is_long = (5..=15).contains(&start.len()) && !start.starts_with('0');
    if !is_long || !is_whole(start) || !is_whole(rest) {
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
