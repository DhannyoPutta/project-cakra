//! `cakrawala approve --branch`: what an agent may not decide itself.

use std::path::Path;

use cakrawala_engine::approval::{Want, Way, visible};
use cakrawala_engine::branch::Branch;
use cakrawala_engine::changes::{self, Change};
use cakrawala_engine::guard::Guard;
use cakrawala_engine::permission::Permission;
use cakrawala_engine::programs::{Difference, Program, Programs, Text};
use cakrawala_engine::project::{Project, command};

use crate::ask;
use crate::diff;
use crate::own_program;
use crate::show::To;

const TO: To = To::Errors;

pub fn branch(folder: &Path, own: &Project, name: &str) -> Result<String, String> {
    let project = visible(&own.name);
    let words = format!("approve --branch {name}");
    let branch = Branch::open(&own.folder, name)?;
    if ask::approvals()?
        .question(own, true)
        .map_err(|error| error.to_string())?
        .is_some()
        && !ask::is_approved(own)?
    {
        return Err(format!(
            "{project} itself needs your approval first: run `{}`",
            command("approve", folder)
        ));
    }
    // What you say yes to is what you read: until then, nobody changes the branch.
    let still = branch
        .keep_still()
        .map_err(|error| format!("could not hold the branch still: {error}"))?;
    let _still = still.ok_or("a file of this branch is being written right now; try again")?;
    let mut project_there = branch.load().map_err(|problems| {
        let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
        format!("the branch has mistakes:\n{}", visible_lines(&lines))
    })?;
    project_there.use_logins(&ask::logins()?);

    let approvals = ask::approvals()?;
    let unclear = |error: std::io::Error| format!("could not find out what is new: {error}");
    let news = approvals
        .news_of_branch(own, branch.folder(), &project_there)
        .map_err(unclear)?;
    let programs = Programs::new(&ask::home()?);
    let guard = Guard::new(own_program()?);
    let question = programs
        .check(&project_there, &guard)
        .map_err(unclear)?
        .err();
    let new_programs = question.iter().flat_map(|question| &question.programs);
    let new_programs: Vec<&Program> = new_programs.collect();
    if news.is_empty() && new_programs.is_empty() {
        return Ok(format!(
            "the branch {name} does nothing that needs your approval"
        ));
    }
    if !ask::can_answer() {
        return Err(format!(
            "`{}` has to run in a terminal, because only you can answer it",
            command(&words, folder)
        ));
    }

    let mut text = format!(
        "In the branch {}, {project} wants to do this on your computer:\n",
        TO.bold(name)
    );
    for program in &new_programs {
        text += &of_program(program, branch.folder());
    }
    if !news.is_empty() {
        text += &ask::wants(&news, true, false);
        text.push('\n');
        if news.iter().any(|want| want.kind == Way::Packages) {
            let changes = changes::of_packages(own, &project_there).map_err(unclear)?;
            text += &of_changes(&changes, "", branch.folder());
        }
    }
    text += "\nYou are asked again when it changes.";
    let is_free =
        |program: &&Program| !program.in_sandbox && !program.asks.contains(&Permission::Everything);
    if new_programs.iter().any(is_free) {
        text += &ask::no_sandbox();
    }
    if !ask::ask(&text) {
        return Err(format!("the branch {name} is not approved"));
    }
    let unsaved = |error| format!("could not save your answer: {error}");
    if !news.is_empty() {
        approvals
            .allow_in_branch(&project_there, &news)
            .map_err(unsaved)?;
    }
    if let Some(question) = &question {
        programs.allow(question).map_err(unsaved)?;
    }
    Ok(format!("the branch {name} is approved"))
}

fn visible_lines(lines: &[String]) -> String {
    let lines = lines.iter().map(|line| format!("  {}", visible(line)));
    lines.collect::<Vec<_>>().join("\n")
}

fn of_program(program: &Program, folder: &Path) -> String {
    let step = &program.step;
    let what = match program.is_python {
        true => format!("run {}", program.arguments.join(" ")),
        false => "run a program".to_owned(),
    };
    let own = |is_shown: bool| {
        if is_shown {
            &program.arguments[..]
        } else {
            &[]
        }
    };
    let want = Want {
        node: step.clone(),
        kind: Way::Program,
        what,
        each: None,
        arguments: own(!program.is_python).to_vec(),
        settings: match program.is_python {
            true => Vec::new(),
            false => program.settings.clone(),
        },
        asks: program.asks.clone(),
    };
    let mut text = ask::wants(&[want], program.in_sandbox, true);
    let gets_other_data = !program.feeds.is_empty() || program.inputs.iter().any(|it| it.is_other);
    let state = match (program.is_new, program.only_data) {
        (true, _) => format!("{} in this branch", TO.yellow("new")),
        (false, false) => format!("{} in this branch", TO.yellow("changed")),
        (false, true) if gets_other_data => {
            let data = TO.yellow("other data");
            format!("the same program, but it would get {data}:")
        }
        (false, true) => format!(
            "the same program, but it is connected {}:",
            TO.yellow("in another way")
        ),
    };
    text += &format!("\n  {:width$}  {state}\n", "", width = step.len());
    text += &of_changes(&program.changes, "", folder);
    for feed in &program.feeds {
        let why = match feed.difference {
            Difference::NotBefore => {
                format!("as in the project, but there {step} does not need it")
            }
            Difference::New | Difference::Changed => format!("which {step} needs"),
        };
        if feed.changes.is_empty() {
            text += &format!("\n  {}  {}\n", feed.node, TO.grey(&why));
        }
        text += &of_changes(&feed.changes, &why, folder);
    }
    text
}

/// Each file with its changes. `why` goes next to the name.
/// `folder` has the files as they would be, for those that cannot be shown.
pub fn of_changes(changes: &[Change], why: &str, folder: &Path) -> String {
    let mut text = String::new();
    for change in changes {
        let Change {
            name, before, now, ..
        } = change;
        text += &format!("\n  {name}");
        if !why.is_empty() {
            text += &format!("  {}", TO.grey(why));
        }
        text.push('\n');
        if let Some(starts) = change.starts {
            let starts = if starts { NOW_STARTS } else { NO_LONGER_STARTS };
            text += &format!("  {}\n", TO.yellow(starts));
        }
        if change.only_starts {
            continue;
        }
        let lines = |text: &Option<Text>| match text {
            Some(Text::Lines(lines)) => Some(lines.clone()),
            None => Some(Vec::new()),
            Some(Text::TooLong | Text::NotText) => None,
        };
        let cannot_show = |why: &str| {
            let place = folder.join(name.trim_matches('"'));
            let text = format!(
                "This file {why}, so look at it yourself before you say yes: {}",
                visible(&place.to_string_lossy())
            );
            format!("  {}", TO.yellow(text))
        };
        let shown = match (lines(before), lines(now), now) {
            (Some(old), Some(new), _) if old == new => vec![match (before, now) {
                (None, _) => format!("  {}", TO.green("+ an empty file")),
                (_, None) => format!("  {}", TO.red("- an empty file")),
                _ if change.only_ends => format!("  {}", TO.yellow(ONLY_ENDS)),
                _ => format!("  {}", TO.yellow(NO_LINE)),
            }],
            (Some(before), Some(now), _) => diff::show(&before, &now, TO),
            (_, _, None) => vec![format!("  {}", TO.red("- the whole file"))],
            (_, _, Some(Text::NotText)) => vec![cannot_show("is no text")],
            (_, _, Some(Text::TooLong)) => vec![cannot_show("is too long to show")],
            // Then it is the one before that cannot be shown.
            (_, Some(now), _) => {
                let text = "The one before cannot be shown. This is all of the new one:";
                let mut lines = vec![format!("  {}", TO.yellow(text))];
                lines.extend(diff::show(&[], &now, TO));
                lines
            }
            (_, None, Some(_)) => vec![cannot_show("cannot be shown")],
        };
        for line in shown {
            text += &format!("{line}\n");
        }
    }
    text
}

pub const NOW_STARTS: &str = "It can be started as a program now.";
pub const NO_LONGER_STARTS: &str = "It can no longer be started as a program.";
pub const ONLY_ENDS: &str = "Only the line ends of this file are different.";
pub const NO_LINE: &str =
    "Something in this file is different that no line shows, such as the end of its last line.";
