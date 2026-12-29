//! `cakrawala proposal`: what an agent wants to change, what that does, and whether the
//! user takes it. Price, results and code come from us, and the reason from the agent. The
//! agent also chose the code and the names of columns, so all of that is made safe to show
//! before it gets here.

use std::collections::BTreeSet;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cakrawala_engine::approval::{Approved, Want, visible};
use cakrawala_engine::branch::Branch;
use cakrawala_engine::changes::name_of_file;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::past::back::RUN;
use cakrawala_engine::preflight::{self as weighing, Unknown};
use cakrawala_engine::project::{Project, command, quoted};
use cakrawala_engine::proposal::compare::{Compared, Counts, Lines, Nearly, Table};
use cakrawala_engine::proposal::pages::is_page;
use cakrawala_engine::proposal::refusal::LONGEST;
use cakrawala_engine::proposal::{
    self, Against, End, Interrupted, Merged, NotCompared, Price, Proposal, Refused, Results, Since,
};
use cakrawala_engine::store::Store;
use console::{Alignment, measure_text_width, pad_str, truncate_str};

use crate::preflight::{before_a_run, grade_of};
use crate::show::{To, count, number, plain, size, when};
use crate::{approve, ask, diff, engine, own_program, progress, show, use_logins, wallet};

const TO: To = To::Errors;

pub fn find(own: &Project, name: &str) -> Result<Option<Proposal>, String> {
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

/// Those that were taken only in part, because the computer went off.
pub fn halves(folder: &Path) -> Result<Vec<Interrupted>, String> {
    proposal::interrupted(&ask::home()?, folder).map_err(unreadable)
}

/// Says which ones were taken only in part, and returns them. Everything else can go on.
pub fn interrupted(folder: &Path) -> Vec<Interrupted> {
    let all = halves(folder).unwrap_or_else(|why| {
        eprintln!("{why}\n");
        Vec::new()
    });
    for half in &all {
        say_half(half);
    }
    all
}

/// What `half` left changed, and how to undo that.
pub struct Left {
    /// Every file that is as in the proposal, for people.
    pub files: Vec<String>,
    /// Those of them to delete, because they were not there before.
    pub new: Vec<String>,
    /// Where the versions of the others are, and the command that brings them back.
    pub before: Option<(PathBuf, Option<String>)>,
}

pub fn left(folder: &Path, own: &Project, half: &Interrupted) -> Left {
    let (new, old): (Vec<&String>, Vec<&String>) = half
        .changed
        .iter()
        .partition(|name| half.new.contains(name));
    let around = std::path::absolute(&own.folder).unwrap_or_default();
    let place = half.before.strip_prefix(around);
    let place = place.unwrap_or(&half.before);
    let copy = copy_back(folder, own, place, &old, false);
    Left {
        files: half.changed.clone(),
        new: new.into_iter().cloned().collect(),
        before: (!old.is_empty()).then(|| (place.to_owned(), copy)),
    }
}

/// The files that are left, and a line that says how to undo that. In it, `them` are the
/// versions from before.
fn undo_left(left: &Left, them: &str) -> (String, String) {
    let named = |files: &[String]| {
        let files: Vec<&str> = files.iter().map(|name| &name[..]).collect();
        listed(&files)
    };
    let delete = format!("delete {}", named(&left.new));
    let how = match (&left.before, left.new.is_empty()) {
        (None, _) => format!("To undo that, {delete}"),
        (Some((_, Some(copy))), true) => format!("To get {them}: {}", To::Output.yellow(copy)),
        (Some((_, Some(copy))), false) => {
            let copy = To::Output.yellow(copy);
            format!("To get {them}, {delete} and run: {copy}")
        }
        (Some((place, None)), true) => {
            format!("To get {them}, copy what is in {}", plain(&place.display()))
        }
        (Some((place, None)), false) => {
            let place = plain(&place.display());
            format!("To get {them}, {delete} and copy what is in {place}")
        }
    };
    (named(&left.files), how)
}

fn say_half(half: &Interrupted) {
    let named = |files: &[String]| {
        let files: Vec<&str> = files.iter().map(|name| &name[..]).collect();
        listed(&files)
    };
    let delete = match half.new.is_empty() {
        true => String::new(),
        false => format!(", and delete {}", named(&half.new)),
    };
    // An earlier run that came back is written in the same way.
    let (what, again) = match half.name.strip_prefix(RUN) {
        Some(run) => (format!("Bringing back run {run}"), "Bring it back"),
        None => (format!("Taking {}", half.name), "Take it"),
    };
    eprintln!(
        "{} {what} did not get to its end: {} changed, but not {}.\n  \
         {again} again, or copy your versions from before back: {}{delete}\n",
        TO.yellow("!"),
        named(&half.changed),
        named(&half.same),
        plain(&half.before.display())
    );
}

/// Every proposal in one line.
pub fn all(folder: &Path, own: &Project) -> Result<String, String> {
    let project = plain(&own.name);
    let (all, damaged) = Proposal::all(&ask::home()?, own).map_err(unreadable)?;
    if all.is_empty() && damaged.is_empty() {
        return Ok(format!("{project}: no proposal is waiting for you"));
    }
    let to = To::Output;
    let rows = all.iter().map(|proposal| {
        let (before, now) = proposal.prices();
        let (steps, results) = match proposal.against(own) {
            Ok(against) if against.steps().is_empty() => ("taken".to_owned(), String::new()),
            Ok(against) => (
                format!("{} changed", kinds(&against.steps())),
                in_short(&against.results(), to),
            ),
            Err(_) => (
                to.yellow("does not fit any more").to_string(),
                in_short(proposal.results(), to),
            ),
        };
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
    let missing = own.missing_data();
    if !missing.is_empty() && !all.is_empty() {
        let are = if missing.len() == 1 { "is" } else { "are" };
        let missing: Vec<String> = missing.iter().map(|file| visible(file)).collect();
        let missing: Vec<&str> = missing.iter().map(|file| &file[..]).collect();
        let none = match all.len() {
            1 => "it cannot be taken",
            _ => "none of them can be taken",
        };
        text += &format!(
            "\n{} {} {are} missing, so {none} now.",
            to.yellow("!"),
            listed(&missing)
        );
    } else if let Some(first) = all.first() {
        let next = command(&format!("proposal {}", first.name), folder);
        text += &format!("\nLook at one: {next}");
    }
    Ok(text.trim_end().to_owned())
}

/// How many steps, views, charts and stories these are, such as `2 steps and 1 view`.
fn kinds(names: &[String]) -> String {
    let of = |folder: &str| names.iter().filter(|name| name.starts_with(folder)).count();
    let (stories, charts) = (of("stories/"), of("charts/"));
    let pages = names.iter().filter(|name| is_page(name)).count();
    let story = if stories == 1 { "story" } else { "stories" };
    let all = [
        (names.len() - pages, "step"),
        (pages - stories - charts, "view"),
        (charts, "chart"),
    ];
    let all = all.iter().filter(|(many, _)| *many > 0);
    let mut all: Vec<String> = all.map(|(many, thing)| count(*many, thing)).collect();
    if stories > 0 {
        all.push(format!("{stories} {story}"));
    }
    listed(&all.iter().map(|one| &one[..]).collect::<Vec<_>>())
}

/// What came out of comparing, for the end of a line. It never sounds as if more was
/// compared than was.
fn in_short(results: &Results, to: To) -> String {
    let untried = |end: &&End| matches!(end.found, Err(NotCompared::NewAndNotRun));
    let untried = results.ends.iter().filter(untried).count();
    let mut parts = vec![of_compared(results, to)];
    if untried > 0 {
        let steps = count(untried, "new step");
        parts.push(to.yellow(format!("{steps} without a result")).to_string());
    }
    parts.retain(|part| !part.is_empty());
    parts.join(", ")
}

/// The same without the new steps that did not run.
fn of_compared(results: &Results, to: To) -> String {
    use NotCompared::{NewAndNotRun, NewAndSkipped, Skipped};
    // Nobody could compare one that is skipped.
    let is_there =
        |end: &&End| !matches!(end.found, Err(Skipped(_) | NewAndSkipped(_) | NewAndNotRun));
    let ends: Vec<&End> = results.ends.iter().filter(is_there).collect();
    let is_new = |end: &&&End| matches!(end.found, Err(NotCompared::New));
    let turns = |end: &&&End| {
        use NotCompared::{RunsNow, SkippedNow};
        matches!(end.found, Err(RunsNow(_) | SkippedNow(_)))
    };
    let turned = ends.iter().filter(turns).count();
    let known = ends.iter().filter(|end| !is_new(end)).count() - turned;
    let compared = ends.iter().filter_map(|end| end.found.as_ref().ok());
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
        [] if ends.is_empty() => return String::new(),
        all if turned > 0 => {
            let (others, all) = (others + turned, all.len() + turned);
            let differ = if others == 1 { "differs" } else { "differ" };
            format!("{others} of {} {differ}", count(all, "result"))
        }
        [] if known == 0 => return count(ends.len(), "new result"),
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
            let up_to = if table.may_be_close > 0 { "up to " } else { "" };
            format!("{up_to}{} of {} rows differ", whole(differ), whole(most))
        }
        [Compared::Lines(lines)] => {
            let (differ, most) = differing_lines(lines);
            format!("{} of {} lines differ", whole(differ), whole(most))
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

/// How many lines are different, and of how many.
fn differing_lines(lines: &Lines) -> (u64, u64) {
    let counts = lines.counts;
    // One that changed is gone once and added once.
    let differ = counts.gone().max(counts.added());
    (differ, counts.now.max(counts.before))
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
    half: &[Interrupted],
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
    if !ask::can_answer() {
        let refuse = refusing(folder, name);
        return Err(format!(
            "Nothing was changed. To refuse it, run this in a terminal: {refuse}"
        ));
    }
    let has_reason = why.is_some();
    let was_taken = proposal.was_taken_in_part();
    let (taken, partly) = match proposal.against(own) {
        Ok(against) => {
            let since = against.since();
            (since.taken, since.partly)
        }
        Err(_) => Default::default(),
    };
    // Of a step that is there as a whole, the user hears by its name.
    let half = half
        .iter()
        .filter(|half| half.name == name && (taken.is_empty() || !partly.is_empty()));
    let half: Vec<String> = half
        .map(|half| {
            let (are, them) = match half.changed.len() {
                1 => ("is still the one", "it back"),
                _ => ("are still those", "them back"),
            };
            let (files, how) = undo_left(&left(folder, own, half), them);
            format!(" {files} {are} from {name}, because taking it did not get to its end.\n{how}")
        })
        .collect();
    let is_done = proposal
        .refuse(own, why)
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
    let done = match &taken[..] {
        // The user went on with it, or put it back.
        [] if !half.is_empty() => format!("What is left of {name} is refused."),
        [] if was_taken => {
            format!("What is left of {name} is refused. Nothing in your project changed.")
        }
        [] => format!("{name} is refused, and your project is as it was."),
        taken => {
            let stay = if taken.len() == 1 { "stays" } else { "stay" };
            let steps: Vec<&str> = taken.iter().map(|step| &step[..]).collect();
            let steps = listed(&steps);
            format!(
                "What is left of {name} is refused. {steps}, which you took, {stay} in your project."
            )
        }
    };
    Ok(format!("{done}{}\n{hears}", half.concat()))
}

fn no_such(folder: &Path, name: &str) -> String {
    let all = command("proposal", folder);
    format!(
        "there is no proposal `{}`. All of them: {all}",
        plain(&name)
    )
}

fn refusing(folder: &Path, name: &str) -> String {
    format!("{} --refuse", command(&format!("proposal {name}"), folder))
}

/// The user said no, perhaps only for now.
fn stays(folder: &Path, name: &str) -> String {
    let refuse = refusing(folder, name);
    format!(
        "\nNothing changed. The proposal stays here until you decide.\nTo refuse it for good: {}",
        To::Output.yellow(refuse)
    )
}

/// `half` are those that were taken only in part.
pub fn show(
    folder: &Path,
    own: &Project,
    name: &str,
    half: &[Interrupted],
) -> Result<String, String> {
    let half: Vec<&Interrupted> = half.iter().filter(|half| half.name == name).collect();
    // Somebody else can read the screen, such as a file or another program.
    let is_seen = std::io::stdout().is_terminal();
    if !is_seen {
        console::set_colors_enabled_stderr(false);
        show::never_break_lines();
    }
    let proposal = find(own, name)?.ok_or_else(|| no_such(folder, name))?;
    let against = proposal.against(own).map_err(|why| not_now(&why))?;
    let steps = against.steps();
    if steps.is_empty() {
        proposal.nothing_is_left(own).map_err(unreadable)?;
        return Ok(format!("{name} is taken already"));
    }
    let whole = against.with(&steps);
    // Without all of them, some can often still be taken.
    let (free, reasons) = match &whole {
        Ok(_) => (steps.clone(), Vec::new()),
        Err(why) => free(&against, &steps, why),
    };
    let part = match &whole {
        Ok((merged, _)) => Some(merged),
        Err(_) => None,
    };
    let rest = match part {
        None if !free.is_empty() => against.with(&free).ok(),
        _ => None,
    };
    let part = part.or(rest.as_ref().map(|(merged, _)| merged));
    let mut since = against.since();
    if half.is_empty() {
        since.by_user.append(&mut since.partly);
    }
    let made = TO.grey(format!("proposed {}", when(proposal.made())));
    let mut text = format!("{}: {}  {made}\n\n", plain(&own.name), TO.bold(name));
    let (before, now) = proposal.prices();
    text += &prices(before, now, "with this");
    text += &format!("\n{}", of_steps(&proposal, &against, &steps));
    let needs = |end: &End| needs_others(end, &against.causes(&end.step, &steps), &free);
    text += &of_results(&against.results(), &needs);
    text += &of_since(&since);
    if !reasons.is_empty() {
        text += &blocked(&reasons, &free, part.is_some());
    }
    let mut shown = None;
    if let Some(merged) = part {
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

    let is_agent = wallet::is_from_an_agent();
    if is_agent || !ask::can_answer() || !is_seen {
        let command = command(&format!("proposal {name}"), folder);
        let end = match is_agent {
            true => "An agent started this, and only you can take a proposal".to_owned(),
            _ if !free.is_empty() => {
                format!("Nothing was changed. To take it, run this in a terminal: {command}")
            }
            _ => "Nothing was changed".to_owned(),
        };
        return Ok(format!("{text}\n{end}"));
    }
    eprint!("{text}");
    let is_one = steps.len() == 1;
    let answers = match &whole {
        Ok(_) if is_one => "[y/N]",
        Ok(_) => "[y/N/some]",
        _ if !free.is_empty() => "[N/some]",
        _ => return Err("\nNothing was changed".to_owned()),
    };
    eprint!("\nTake it? {answers} ");
    match (&ask::answer()[..], whole) {
        ("y" | "yes", Ok((merged, _))) => take(folder, own, proposal, &merged, name, true, &half),
        ("some" | "s", _) if !is_one => some(
            folder,
            own,
            proposal,
            [&steps, &free],
            shown.as_deref(),
            &half,
        ),
        _ => Ok(stays(folder, name)),
    }
}

/// The steps that can be taken alone, with what they need, and why the others cannot. `why`
/// is the reason why not all can be taken together.
pub fn free(against: &Against<'_>, steps: &[String], why: &Refused) -> (Vec<String>, Vec<Refused>) {
    let alone = steps.iter().map(|step| {
        let done = against.with(std::slice::from_ref(step));
        (step, done.err())
    });
    let alone: Vec<(&String, Option<Refused>)> = alone.collect();
    let without = |is_against: fn(&Refused) -> bool| {
        let (mut free, mut reasons) = (Vec::new(), Vec::new());
        for (step, why) in &alone {
            match why {
                Some(why) if is_against(why) && reasons.contains(why) => {}
                Some(why) if is_against(why) => reasons.push(why.clone()),
                _ => free.push((*step).clone()),
            }
        }
        (free, reasons)
    };
    // Some steps only work together. So first all of those that the user has nothing else
    // in the place of.
    let is_of_user =
        |why: &Refused| matches!(why, Refused::YouChanged(..) | Refused::FileExists(..));
    let (free, reasons) = without(is_of_user);
    if !reasons.is_empty() && !free.is_empty() && against.with(&free).is_ok() {
        return (free, reasons);
    }
    let (free, mut reasons) = without(|_| true);
    if reasons.is_empty() {
        reasons.push(why.clone());
    }
    (free, reasons)
}

/// The lines below a result that somebody only gets with steps that cannot be taken.
/// `causes` are the changed steps that it comes from, and `free` those that can be.
fn needs_others(end: &End, causes: &[&str], free: &[String]) -> Vec<String> {
    let another = match &end.found {
        Ok(Compared::Same(_) | Compared::Nearly(_)) => Some("can be another one"),
        Ok(_) => Some("will be another one"),
        Err(NotCompared::RunsNow(_) | NotCompared::SkippedNow(_)) => None,
        Err(_) => return Vec::new(),
    };
    let end = &end.step[..];
    let is_free = |step: &&str| free.iter().any(|free| free == step);
    let (can, cannot): (Vec<&str>, Vec<&str>) = causes.iter().copied().partition(is_free);
    // Why a step itself cannot be taken stands below all results.
    if cannot.is_empty() || cannot == [end] && can.is_empty() {
        return Vec::new();
    }
    let itself = format!("{end} itself");
    let cannot: Vec<&str> = cannot
        .into_iter()
        .map(|step| if step == end { &itself[..] } else { step })
        .collect();
    let also = if can.is_empty() { "" } else { " also" };
    let mut lines = vec![format!(
        "{} That{also} comes from {}, which cannot be taken.",
        TO.yellow("!"),
        listed(&cannot)
    )];
    if let Some(another) = another.filter(|_| !can.is_empty()) {
        let can = listed(&can);
        lines.push(format!("  With {can} alone, the result {another}."));
    }
    lines
}

/// Why some steps cannot be taken, what helps, and which ones still can. `together` says
/// whether that is so for all of `free` at once.
fn blocked(reasons: &[Refused], free: &[String], together: bool) -> String {
    let mut text = String::new();
    let is_own = |why: &&Refused| matches!(why, Refused::YouChanged(..));
    // The advice for these is the same, so it comes once.
    let (own, others): (Vec<_>, Vec<_>) = reasons.iter().partition(is_own);
    let mut add = |lines: &str| {
        for (number, line) in lines.lines().enumerate() {
            let start = match number {
                0 => format!("\n  {} ", TO.yellow("!")),
                _ => "    ".to_owned(),
            };
            text += &format!("{start}{line}\n");
        }
    };
    let what: Vec<String> = own.iter().map(|why| because(why)).collect();
    if !what.is_empty() {
        add(&format!("{}\n{AGAIN}", what.join("\n")));
    }
    others.iter().for_each(|why| add(&cannot(why)));
    let free: Vec<&str> = free.iter().map(|step| &step[..]).collect();
    if !free.is_empty() {
        let only = if together {
            ""
        } else {
            ", but not all at once"
        };
        text += &format!("    You can still take {}{only}.\n", listed(&free));
    }
    text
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
            name_of_file(&plain(file))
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

/// Lets the user pick steps, and shows what those alone would do. `steps` are all, and
/// `free` those to offer: who names another one hears why not. `shown` has the changes
/// that are on the screen already. The project can be another one since then.
fn some(
    folder: &Path,
    own: &Project,
    proposal: Proposal,
    [steps, free]: [&[String]; 2],
    shown: Option<&str>,
    half: &[&Interrupted],
) -> Result<String, String> {
    let which = match steps.iter().any(|name| is_page(name)) {
        true => "Which of them",
        false => "Which steps",
    };
    eprintln!("\n{which}? Write their names with a space between them.");
    eprintln!("You can pick: {}", free.join(", "));
    let picked = loop {
        eprint!("Take: ");
        let answer = ask::answer();
        let names = answer.split([' ', ',']).filter(|name| !name.is_empty());
        let picked: Vec<String> = names.map(str::to_owned).collect();
        if picked.is_empty() {
            return Ok("Nothing was changed".to_owned());
        }
        match picked.iter().find(|name| !steps.contains(name)) {
            Some(other) => {
                let other = plain(other);
                let step = if is_page(&other) { "" } else { "step " };
                eprintln!("\nThere is no {step}{other} in this proposal.");
            }
            None => break picked,
        }
    };
    let against = proposal.against(own).map_err(|why| not_now(&why))?;
    let (merged, along) = against.with(&picked).map_err(|why| not_now(&why))?;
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
    // Both from the same moment, or the difference would not be that of the proposal.
    let (before, now, mistakes) = match is_all && !against.since().is_any() {
        true => {
            let (before, now) = proposal.prices();
            (before.clone(), now.clone(), Vec::new())
        }
        false => {
            let (now, mistakes) = weigh(folder, own, &merged, &proposal.name)?;
            (weigh_own(folder, own)?, now, mistakes)
        }
    };
    if let Some((step, mistake)) = mistakes.first() {
        return Err(format!(
            "{names} cannot be taken{}, because {step} does not work then:\n    {}\nNothing was changed",
            if is_all { "" } else { " alone" },
            indented(mistake)
        ));
    }
    text += &prices(&before, &now, &format!("with {names}"));
    if !is_all {
        text += "\n  The results above are for all of it. This part was not compared.\n";
    }
    let changes = of_changes(own, &proposal, &merged)?;
    if shown != Some(&changes[..]) {
        text += &changes;
    }
    eprint!("{text}\nTake {names}? [y/N] ");
    match ask::yes() {
        true => take(folder, own, proposal, &merged, &names, is_all, half),
        false => Ok(stays(folder, &proposal.name)),
    }
}

/// What was written when a proposal was taken.
pub struct Taken {
    /// Every file that changed, for people.
    pub files: Vec<String>,
    /// Those of them that were not there before.
    pub new: Vec<String>,
    /// How many of them were.
    pub old: usize,
    /// Where the versions from before are, and the command that brings them back.
    pub before: Option<(PathBuf, Option<String>)>,
    /// Whether the agent has proposed something else in the meantime.
    pub is_other: bool,
}

/// Writes the files. `is_all` says whether nothing is left of the proposal after that.
pub fn write(
    folder: &Path,
    own: &Project,
    proposal: Proposal,
    merged: &Merged,
    is_all: bool,
) -> Result<Taken, String> {
    let (files, before) = merged.take(own, &proposal.name)?;
    // If it cannot be deleted, it only says that it is taken.
    let is_other = proposal.settle(own, merged, is_all).unwrap_or(false);
    let (old, new): (Vec<&String>, Vec<&String>) =
        files.iter().partition(|name| before.join(name).exists());
    let with_rights = merged
        .changes()
        .iter()
        .any(|change| change.starts.is_some());
    let place = before.strip_prefix(&own.folder).ok();
    let place = place.filter(|_| !old.is_empty()).map(|place| {
        let copy = copy_back(folder, own, place, &old, with_rights);
        (place.to_owned(), copy)
    });
    let named = |name: &String| name_of_file(&plain(name));
    Ok(Taken {
        old: old.len(),
        new: new.into_iter().map(named).collect(),
        files: files.iter().map(named).collect(),
        before: place,
        is_other,
    })
}

fn take(
    folder: &Path,
    own: &Project,
    proposal: Proposal,
    merged: &Merged,
    what: &str,
    is_all: bool,
    half: &[&Interrupted],
) -> Result<String, String> {
    let again = command(&format!("proposal {}", proposal.name), folder);
    let taken = write(folder, own, proposal, merged, is_all)?;
    let more = match taken.is_other {
        true => format!(
            "\n{} The agent has proposed something else in the meantime: {again}",
            TO.yellow("!")
        ),
        false => String::new(),
    };
    let new: Vec<&str> = taken.new.iter().map(|name| &name[..]).collect();
    // The command is the last thing in its line, so that all after the `:` can be copied.
    let delete = match new.is_empty() {
        true => String::new(),
        false => format!(", delete {} and", listed(&new)),
    };
    let kept = match &taken.before {
        Some((place, copy)) => {
            let (is, them) = match taken.old {
                1 => ("version from before is", "it"),
                _ => ("versions from before are", "them"),
            };
            let place = plain(&place.display());
            let back = match copy {
                Some(copy) => {
                    let run = if new.is_empty() { "" } else { " run" };
                    format!("{delete}{run}: {}", To::Output.yellow(copy))
                }
                None if new.is_empty() => ", copy what is in there".to_owned(),
                None => format!("{delete} copy what is in there"),
            };
            format!("\nYour {is} in {place}/\nTo get {them} back{back}")
        }
        None if !new.is_empty() => format!("\nTo undo this, delete {}", listed(&new)),
        None => String::new(),
    };
    // What came before that is in another folder.
    let earlier = half.iter().map(|half| {
        let (files, how) = undo_left(&left(folder, own, half), "that back too");
        format!("\n{files} changed already when taking it did not get to its end.\n{how}")
    });
    let earlier: String = earlier.collect();
    let files: Vec<&str> = taken.files.iter().map(|name| &name[..]).collect();
    let is = if what.contains(" and ") { "are" } else { "is" };
    Ok(format!(
        "{} {is} {}: {} changed{kept}{earlier}{more}",
        what,
        TO.green("taken"),
        listed(&files),
    ))
}

/// The command that brings the versions from before back. `place` has them and nothing else,
/// and is a path in the project like `files`. Without `with_rights`, what can be started as a
/// program stays as it is. Nothing if a shell could take it for something else.
fn copy_back(
    folder: &Path,
    own: &Project,
    place: &Path,
    files: &[&String],
    with_rights: bool,
) -> Option<String> {
    let there = |file: &&String| own.folder.join(file);
    let is_read_only = |file: &&String| {
        let found = std::fs::metadata(there(file));
        found.is_ok_and(|found| found.permissions().readonly())
    };
    let is_forced = files.iter().any(is_read_only);
    let mut also = if with_rights { " -p" } else { "" }.to_owned();
    if is_forced {
        also += " -f";
    }
    let path = |path: &Path| {
        let path = match folder == Path::new(".") {
            true => path.to_owned(),
            false => folder.join(path),
        };
        let path = path.display().to_string();
        quoted(&match cfg!(windows) {
            true => path.replace('/', "\\"),
            false => path,
        })
    };
    // An agent can have picked the name, and a shell could run a part of an odd one.
    let is_plain = |file: &&String| {
        let mut letters = file.chars();
        !file.starts_with('-') && letters.all(|c| c.is_alphanumeric() || "_-./".contains(c))
    };
    // `cp -r` puts no folder in the place of a link to one.
    let is_linked = |file: &&String| {
        let around = Path::new(file).ancestors().skip(1);
        around.into_iter().any(|part| {
            let part = own.folder.join(part);
            part != own.folder.join("") && part.is_symlink()
        })
    };
    let is_each = files.len() == 1 || !cfg!(windows) && files.iter().any(is_linked);
    let command = match cfg!(windows) {
        windows if is_each && files.iter().all(is_plain) => {
            let program = match windows {
                true if is_forced => "xcopy /Y /R".to_owned(),
                true => "copy".to_owned(),
                false => format!("cp{also}"),
            };
            let each = files.iter().map(|file| {
                let file = Path::new(file);
                format!("{program} {} {}", path(&place.join(file)), path(file))
            });
            each.collect::<Vec<_>>().join(" && ")
        }
        true => format!(
            "xcopy /E /Y{} {} {}",
            if is_forced { " /R" } else { "" },
            path(place),
            quoted(&folder.display().to_string())
        ),
        false => format!(
            "cp -r{also} {} {}",
            path(&place.join(".")),
            quoted(&folder.display().to_string())
        ),
    };
    let places = [folder, place].map(|place| place.display().to_string());
    let can_be_typed = |place: &String| can_be_typed(place, cfg!(windows));
    places.iter().all(can_be_typed).then_some(command)
}

/// Whether a shell takes this in quotes as it is, also when somebody pastes it.
fn can_be_typed(text: &str, is_windows: bool) -> bool {
    // PowerShell ends a text at each of these quotes, and it and the older one put something
    // else in the place of the others.
    let is_odd = |c: char| c.is_control() || is_windows && "$`%\"“”„".contains(c);
    !text.chars().any(is_odd)
}

/// How heavy the project would be with some of the steps, and the steps that would not
/// work any more.
pub fn weigh(
    folder: &Path,
    own: &Project,
    merged: &Merged,
    name: &str,
) -> Result<(Price, Vec<(String, String)>), String> {
    // It knows most of the steps, and what the user said yes to. If the agent has none any
    // more, the project has to do.
    let branch = Branch::open(folder, name).ok();
    let place = branch.as_ref().map_or(folder, |branch| branch.folder());
    let news = ask::approvals()?
        .news_of_branch(own, place, &merged.project)
        .map_err(|error| format!("could not find out what is new: {error}"))?;
    let store = branch
        .as_ref()
        .map_or_else(|| Store::new(folder), Branch::store);
    let approved = match news.is_empty() {
        true => ask::approval_to_look(own).ok(),
        false => None,
    };
    weigh_in(&merged.project, &store, approved)
}

/// The price of the project as it is now.
pub fn weigh_own(folder: &Path, own: &Project) -> Result<Price, String> {
    let approved = ask::approval_to_look(own).ok();
    weigh_in(own, &Store::new(folder), approved).map(|(price, _)| price)
}

/// Without `approved`, nothing is asked that needs a yes.
fn weigh_in(
    project: &Project,
    store: &Store,
    approved: Option<Approved>,
) -> Result<(Price, Vec<(String, String)>), String> {
    let stop = AtomicBool::new(false);
    let unusable = |error: std::io::Error| format!("could not use the saved results: {error}");
    let engine = engine()?;
    let _in_use = store.in_use().map_err(unusable)?;
    let found = match approved {
        Some(approved) => {
            let mut ledger = Ledger::open(store).map_err(unusable)?;
            if let Some(computer) = ask::computer() {
                ledger = ledger.on(computer);
            }
            let data = progress::look(project, store, &engine, &approved, &stop, None);
            before_a_run(project, &approved, &data, store, &ledger, &engine, &stop)
                .map_err(unusable)?
        }
        None => weighing::look(project, None, false, None, &engine, &stop),
    };
    let broken = found.steps.iter().filter_map(|(step, work)| match work {
        Err(Unknown::Broken(why)) => Some(((*step).to_owned(), why.clone())),
        _ => None,
    });
    let broken = broken.collect();
    Ok((Price::of(&found), broken))
}

const AGAIN: &str =
    "Your version stays. To get both changes, ask the agent to start again from it.";

/// If that is the end of it.
fn not_now(why: &Refused) -> String {
    format!("{} Nothing was changed.", cannot(why))
}

/// Why something cannot be taken, and what helps.
pub fn cannot(why: &Refused) -> String {
    let because = because(why);
    match why {
        Refused::YouChanged(..) => format!("{because}\n{AGAIN}"),
        Refused::FileExists(..) => {
            format!("{because}\nMove yours away, or ask the agent for another name.")
        }
        Refused::Mistakes(_) => {
            format!("{because}\nAsk the agent to start again from your version.")
        }
        Refused::Because(_) => because,
    }
}

pub fn because(why: &Refused) -> String {
    match why {
        Refused::YouChanged(step, file) => {
            let what = match file == "cakrawala.toml" {
                true => format!("{step} in cakrawala.toml"),
                false => file.clone(),
            };
            let step = if step == file { "it" } else { step };
            format!("You and the agent both changed {what}, so {step} cannot be taken.")
        }
        Refused::FileExists(step, file) if step == file => {
            format!("{file} cannot be taken, because you have a file with that name.")
        }
        Refused::FileExists(step, file) => format!(
            "{step} cannot be taken: it makes {file}, and you have a file with that name that no step uses."
        ),
        Refused::Mistakes(problems) => {
            let problems = problems
                .iter()
                .map(|problem| format!("  {}", plain(problem)));
            let problems: Vec<String> = problems.collect();
            format!(
                "This does not fit your project as it is now:\n{}",
                problems.join("\n")
            )
        }
        Refused::Because(why) => format!("{}.", plain(why)),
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
fn of_steps(proposal: &Proposal, against: &Against<'_>, changed: &[String]) -> String {
    let (before, now) = proposal.prices();
    let weight = |price: &Price, step: &str| {
        price.steps.get(step).map(|weight| match weight {
            None => "not known yet".to_owned(),
            Some((weight, true)) => size(*weight),
            Some((weight, false)) => format!("at least {}", size(*weight)),
        })
    };
    let results = against.results();
    let columns = |step: &str| {
        let other = results.columns.iter().find(|it| it.step == step);
        other
            .map(|other| of_columns(&other.gone, &other.new))
            .unwrap_or_default()
    };
    let ends = results.ends.iter().map(|end| &end.step);
    let same = ends.filter(|step| !changed.contains(step));
    let mut seen = BTreeSet::new();
    let steps = changed.iter().chain(same).filter(|step| seen.insert(*step));
    let rows = steps.map(|step| {
        let is_own = against.is_there(step);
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

/// `needs` gives more lines for the result of a step.
fn of_results(results: &Results, needs: &dyn Fn(&End) -> Vec<String>) -> String {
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
        let (line, mut below) = one(end, TO.width().saturating_sub(width + 4));
        below.extend(needs(end));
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

/// What to say about one result, and the lines below that, which have room for so many
/// characters.
fn one(end: &End, room: usize) -> (String, Vec<String>) {
    let yellow = |text: String| TO.yellow(text).to_string();
    let compared = match &end.found {
        Ok(compared) => compared,
        Err(why @ NotCompared::Skipped(_)) => {
            return (
                TO.grey(not_compared(&end.step, why)).to_string(),
                Vec::new(),
            );
        }
        Err(why) => return (yellow(not_compared(&end.step, why)), Vec::new()),
    };
    compared_in_words(compared, room, YOURS)
}

/// How one result differs, and the lines below that.
pub fn compared_in_words(
    compared: &Compared,
    room: usize,
    sides: Sides<'_>,
) -> (String, Vec<String>) {
    let yellow = |text: String| TO.yellow(text).to_string();
    match compared {
        Compared::Same(rows) => (same(*rows, false), Vec::new()),
        Compared::Table(table) => of_table(table, room, sides),
        Compared::Nearly(found) => (nearly(found), Vec::new()),
        Compared::Values(before, now) => (format!("{before} → {}", TO.yellow(now)), Vec::new()),
        Compared::Lines(lines) => of_lines(lines, room),
        Compared::Files { counts, unseen } => {
            let unseen = unseen.iter().map(|unseen| {
                let hidden = if unseen.is_hidden { "hidden " } else { "" };
                let what = if unseen.is_folder { "folder" } else { "file" };
                yellow(format!("the {hidden}{what} {} differs", unseen.name))
            });
            (counted(*counts, "file", sides), unseen.collect())
        }
        Compared::Other => (yellow("not the same".to_owned()), Vec::new()),
        Compared::OtherKind => (yellow("another kind of result".to_owned()), Vec::new()),
    }
}

fn of_lines(lines: &Lines, room: usize) -> (String, Vec<String>) {
    let (differ, most) = differing_lines(lines);
    let verb = if differ == 1 { "differs" } else { "differ" };
    let of = count(usize::try_from(most).unwrap_or(usize::MAX), "line");
    let mut below = diff::marked(&lines.some, room, TO);
    let gone_and_new = lines.counts.gone() + lines.counts.added();
    let more = gone_and_new.saturating_sub(lines.some.len() as u64);
    if more > 0 {
        below.push(TO.grey(format!("and {} more", whole(more))).to_string());
    }
    if let Some(spaces) = only_spaces(lines) {
        below.push(TO.yellow(spaces).to_string());
    }
    let text = TO.yellow(format!("{} of {of} {verb}", whole(differ)));
    (text.to_string(), below)
}

/// What to say about lines that look the same and are not.
pub fn only_spaces(lines: &Lines) -> Option<String> {
    match lines.only_spaces {
        0 => None,
        1 => Some("1 line differs only in the spaces at its end".to_owned()),
        some => Some(format!(
            "{} lines differ only in the spaces at their end",
            whole(some)
        )),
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

pub fn not_compared(end: &str, why: &NotCompared) -> String {
    let named = |step: &str| {
        if step == end {
            "it".to_owned()
        } else {
            step.to_owned()
        }
    };
    match why {
        NotCompared::New => "new, so there is nothing to compare".to_owned(),
        NotCompared::NewAndNotRun => {
            "new, and it has no result, so nobody knows whether it works".to_owned()
        }
        NotCompared::NewAndSkipped(said) => format!(
            "new, and it is skipped, because {} says {}",
            said.choice, said.answer
        ),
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
        NotCompared::RunsNow(Some(said)) => {
            format!("would run, because {} says {}", said.choice, said.answer)
        }
        NotCompared::RunsNow(None) => "would run, and a choice skips it now".to_owned(),
        NotCompared::SkippedNow(said) => {
            format!(
                "would be skipped, because {} says {}",
                said.choice, said.answer
            )
        }
        NotCompared::Skipped(said) => {
            format!("is skipped, because {} says {}", said.choice, said.answer)
        }
    }
}

/// Such as `265 rows, of which 3 differ`.
/// How to call the two sides of a comparison, behind what only one of them has.
#[derive(Clone, Copy)]
pub struct Sides<'a> {
    pub before: &'a str,
    pub now: &'a str,
}

const YOURS: Sides<'_> = Sides {
    before: "only in yours",
    now: "only in the proposal",
};

fn counted(counts: Counts, thing: &str, sides: Sides<'_>) -> String {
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
            TO.yellow(format!("{} {}", whole(added), sides.now))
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
        let text_ = format!("{} {}", whole(gone), sides.before);
        text += &format!(", and {}", TO.yellow(text_));
    }
    text
}

fn of_table(table: &Table, room: usize, sides: Sides<'_>) -> (String, Vec<String>) {
    let mut below = Vec::new();
    if table.may_be_close > 0 {
        let most = whole(table.may_be_close);
        let text = format!("of which up to {most} may differ only in the last digits");
        below.push(TO.yellow(text).to_string());
    }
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
    if table.is_order_unknown {
        let unknown = TO.yellow("the order of the rows was not compared");
        below.push(unknown.to_string());
    }
    if table.examples.is_empty() {
        return (counted(table.rows, "row", sides), below);
    }
    // Whatever is wider than the terminal would go on at the start of a line, where only our
    // own words are.
    let mut rows = Vec::new();
    for most in [usize::MAX, 40, 30, 20, 15, 10] {
        rows = in_rows(table, most, sides);
        if width_of(&rows).iter().map(|width| width + 2).sum::<usize>() <= room.saturating_add(2) {
            break;
        }
    }
    let shown = table.examples.len() as u64;
    let more = differing(table.rows).saturating_sub(shown);
    let cut = lines(&rows, 0);
    let cut = cut.lines().map(|line| truncate_str(line, room, "…"));
    below.extend(cut.map(|line| line.into_owned()));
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
    (counted(table.rows, "row", sides), below)
}

/// The examples of a table below the names of their columns. Texts have at most this many
/// characters.
fn in_rows(table: &Table, most: usize, sides: Sides<'_>) -> Vec<Vec<String>> {
    let (of_key, of_columns) = table.are_numbers.split_at(table.key.len());
    let names = table.key.iter().chain(&table.columns);
    let mut rows = vec![names.map(|name| short(name, most, 0)).collect::<Vec<_>>()];
    for example in &table.examples {
        let key = example.key.iter().zip(of_key);
        let mut row: Vec<String> = key
            .map(|(text, is_number)| value(text, *is_number, most, 0))
            .collect();
        let alone = |values: &[Option<String>]| {
            let values = values.iter().zip(of_columns);
            let values = values.map(|(text, is_number)| value(text, *is_number, most, 0));
            values.collect::<Vec<_>>()
        };
        let place = match (&example.before, &example.now) {
            (Some(before), Some(now)) => {
                let cells = before.iter().zip(now).zip(of_columns);
                row.extend(cells.map(|((before, now), is_number)| {
                    if before == now {
                        return value(now, *is_number, most, 0);
                    }
                    let start = start_of_other(before, now, most);
                    let before = value(before, *is_number, most, start);
                    let now = value(now, *is_number, most, start);
                    format!("{before} → {}", TO.yellow(now))
                }));
                String::new()
            }
            (Some(before), None) => {
                row.extend(alone(before));
                TO.grey(sides.before).to_string()
            }
            (_, now) => {
                row.extend(alone(now.as_deref().unwrap_or_default()));
                TO.grey(sides.now).to_string()
            }
        };
        row.push(place);
        rows.push(row);
    }
    rows
}

/// From which character on two texts have to be shown, so that one can see how they differ.
fn start_of_other(before: &Option<String>, now: &Option<String>, most: usize) -> usize {
    let (Some(before), Some(now)) = (before, now) else {
        return 0;
    };
    let same = before.chars().zip(now.chars());
    let same = same.take_while(|(one, other)| one == other).count();
    match same.saturating_add(3) < most {
        true => 0,
        false => same.saturating_sub(3),
    }
}

/// At most so many characters of a text, from this one on.
fn short(text: &str, most: usize, start: usize) -> String {
    if start == 0 {
        return truncate_str(text, most, "…").into_owned();
    }
    let rest: String = text.chars().skip(start).collect();
    truncate_str(&format!("…{rest}"), most, "…").into_owned()
}

/// Large numbers get commas. A text such as a postcode does not, and a year neither.
fn value(value: &Option<String>, is_number: bool, most: usize, start: usize) -> String {
    let Some(text) = value else {
        return TO.grey("nothing").to_string();
    };
    if !is_number {
        return short(text, most, start);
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

/// What a project would do on this computer that it does not do now.
pub struct News {
    /// Cakrawala asks about these before anything of it happens.
    pub wants: Vec<Want>,
    /// Programs with other code that nobody is asked about, because the user knows the program.
    pub other_code: Vec<String>,
    pub has_sandbox: bool,
}

pub fn news(own: &Project, merged: &Merged) -> Result<News, String> {
    let unclear = |error: std::io::Error| format!("could not find out what is new: {error}");
    let has_sandbox = cakrawala_engine::guard::Guard::new(own_program()?).has_sandbox()?;
    let approvals = ask::approvals()?;
    // Without them, nobody would hear that it asks another database.
    let mut there = merged.project.clone();
    use_logins(&mut there);
    let before = approvals.question(own, has_sandbox).map_err(unclear)?;
    let now = approvals.question(&there, has_sandbox).map_err(unclear)?;
    let before = before.map(|question| question.wants).unwrap_or_default();
    let mut wants = now.map(|question| question.wants).unwrap_or_default();
    wants.retain(|want| !before.contains(want));
    let mut other_code = merged.other_code(own);
    other_code.retain(|step| !wants.iter().any(|want| want.node == *step));
    Ok(News {
        wants,
        other_code,
        has_sandbox,
    })
}

fn allows(own: &Project, merged: &Merged) -> Result<String, String> {
    let News {
        wants,
        other_code,
        has_sandbox,
    } = news(own, merged)?;
    let mark = TO.yellow("!");
    let mut text = String::new();
    if !other_code.is_empty() {
        let steps: Vec<&str> = other_code.iter().map(|step| &step[..]).collect();
        let runs = if steps.len() == 1 { "runs" } else { "run" };
        text += &format!(
            "\n  {mark} The code of {} is different, and {runs} without another question.\n",
            listed(&steps)
        );
    }
    if !wants.is_empty() {
        text += &format!("\n  {mark} With this, your project would do this on your computer:\n");
        text += &ask::wants(&wants, has_sandbox, false);
    }
    if !text.is_empty() && !has_sandbox {
        text += &ask::no_sandbox();
    }
    if !wants.is_empty() || !text.is_empty() && !has_sandbox {
        text.push('\n');
    }
    Ok(text)
}

/// Such as `a, b and c`.
pub fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Each row in a line, with its cells under those of the others.
pub fn lines(rows: &[Vec<String>], indent: usize) -> String {
    let widths = width_of(rows);
    let mut text = String::new();
    for row in rows {
        let cells = row.iter().zip(&widths);
        let cells = cells.map(|(cell, width)| pad_str(cell, *width, Alignment::Left, None));
        let line = cells.collect::<Vec<_>>().join("  ");
        text += &format!("{:indent$}{}\n", "", line.trim_end());
    }
    text
}

/// How many characters each column needs.
fn width_of(rows: &[Vec<String>]) -> Vec<usize> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let of_column = |column: usize| {
        let cells = rows.iter().filter_map(|row| row.get(column));
        cells.map(|cell| measure_text_width(cell)).max()
    };
    (0..columns).map(|at| of_column(at).unwrap_or(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::can_be_typed;

    #[test]
    fn a_command_is_only_offered_if_every_shell_takes_it_as_it_is() {
        for plain in ["/home/sari/my work", "C:\\Users\\Sari\\it's fine (2)"] {
            assert!(
                can_be_typed(plain, true) && can_be_typed(plain, false),
                "{plain}"
            );
        }
        for odd in ["C:\\$(calc)", "C:\\`calc`", "C:\\%TEMP%", "C:\\a” ; calc"] {
            assert!(!can_be_typed(odd, true), "{odd}");
            assert!(can_be_typed(odd, false), "{odd}");
        }
        assert!(!can_be_typed("/home/sari/a\nb", false));
    }
}
