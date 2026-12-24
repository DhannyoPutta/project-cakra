//! The question a project has to ask before its first run.

use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use cakrawala_engine::approval::{Approvals, Approved, Question, Want, quoted, visible};
use cakrawala_engine::database::logins::Logins;
use cakrawala_engine::ledger::Computer;
use cakrawala_engine::project::{Project, command};
use cakrawala_engine::settings::Settings;

use crate::preflight;
use crate::show::To;

/// The user's own folder for Cakrawala, outside of every project.
pub fn home() -> Result<PathBuf, String> {
    let from = |name: &str| std::env::var_os(name).map(PathBuf::from);
    if let Some(chosen) = from("CAKRAWALA_HOME") {
        // Otherwise a project could bring its own approval.
        return match chosen.is_absolute() {
            true => Ok(chosen),
            false => Err("CAKRAWALA_HOME has to be a complete path".to_owned()),
        };
    }
    let own = std::env::home_dir();
    let base = if cfg!(windows) {
        from("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        own.map(|home| home.join("Library/Application Support"))
    } else {
        let chosen = from("XDG_DATA_HOME").filter(|path| path.is_absolute());
        chosen.or(own.map(|home| home.join(".local/share")))
    };
    base.filter(|path| path.is_absolute())
        .map(|base| base.join("cakrawala"))
        .ok_or_else(|| "could not find your own folder; set CAKRAWALA_HOME to one".to_owned())
}

pub fn approvals() -> Result<Approvals, String> {
    Ok(Approvals::new(&home()?))
}

/// What the user chose for all projects.
pub fn settings() -> Result<Settings, String> {
    Settings::read(&home()?)
}

pub fn logins() -> Result<Logins, String> {
    Ok(Logins::new(&home()?))
}

/// `None` if the user's own folder cannot be used. Then nothing is measured.
pub fn computer() -> Option<Computer> {
    Computer::this(&home().ok()?).ok()
}

fn problem(error: &io::Error) -> String {
    format!("could not look up whether this project is approved: {error}")
}

/// Returns the approval of a project, and asks for it if necessary. With
/// `answer` false, nobody is there to answer.
pub fn approval(project: &Project, answer: bool) -> Result<Approved, String> {
    let approvals = approvals()?;
    let question = match approvals.check(project).map_err(|error| problem(&error))? {
        Ok(approved) => return Ok(approved),
        Err(question) => question,
    };
    answer_to(project, &approvals, &question, answer)
}

/// The same for looking at a project without running it. One web file alone is
/// not asked about before a run, but here nobody expects the internet to be used.
pub fn approval_to_look(project: &Project) -> Result<Approved, String> {
    let approvals = approvals()?;
    if preflight::asks_nobody(project)? {
        return approval(project, true);
    }
    match approvals
        .question(project)
        .map_err(|error| problem(&error))?
    {
        Some(question) => answer_to(project, &approvals, &question, true),
        None => approval(project, true),
    }
}

fn answer_to(
    project: &Project,
    approvals: &Approvals,
    question: &Question,
    answer: bool,
) -> Result<Approved, String> {
    let folder = &project.folder;
    if !answer || !can_answer() {
        return Err(format!(
            "{} needs your approval first: run `{}` in a terminal",
            visible(&project.name),
            command("approve", folder)
        ));
    }
    match ask(project, question) {
        true => approvals
            .allow(project)
            .map_err(|error| format!("could not save your answer: {error}")),
        false => Err("Nothing was run.".to_owned()),
    }
}

/// `cakrawala approve`.
pub fn approve(folder: &Path, project: &Project) -> Result<String, String> {
    let name = visible(&project.name);
    let approvals = approvals()?;
    let question = approvals.question(project);
    let Some(question) = question.map_err(|error| problem(&error))? else {
        return Ok(format!("{name} does nothing that needs your approval"));
    };
    if approvals
        .is_approved(project)
        .map_err(|error| problem(&error))?
    {
        return Ok(format!("{name} is approved already"));
    }
    if !can_answer() {
        return Err(format!(
            "`{}` has to run in a terminal, because only you can answer it",
            command("approve", folder)
        ));
    }
    if !ask(project, &question) {
        return Err(format!("{name} is not approved"));
    }
    approvals
        .allow(project)
        .map_err(|error| format!("could not save your answer: {error}"))?;
    Ok(format!("{name} is approved"))
}

pub fn can_answer() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

fn ask(project: &Project, question: &Question) -> bool {
    eprint!("{}\n\nAllow it? [y/N] ", text(&project.name, question));
    yes()
}

/// Reads one answer. Everything but a clear yes is a no.
pub fn yes() -> bool {
    let mut answer = String::new();
    let read = io::stdin().read_line(&mut answer);
    let is_yes = matches!(&answer.trim().to_lowercase()[..], "y" | "yes");
    eprintln!();
    read.is_ok() && is_yes
}

/// Where a question to a database goes is not in the project, so it stands out.
fn what(want: &Want) -> String {
    let what = visible(&want.what);
    let place = what.split_once(" at ").filter(|_| want.is_database);
    match place.and_then(|(start, rest)| Some((start, rest.rsplit_once(", as ")?))) {
        Some((start, (server, user))) => {
            let (server, user) = (To::Errors.yellow(server), To::Errors.yellow(user));
            format!("{start} at {server}, as {user}")
        }
        None => what,
    }
}

fn text(name: &str, question: &Question) -> String {
    let mut text = format!("{} wants to do this on your computer:\n", visible(name));
    let names = question.wants.iter().map(|want| want.node.len());
    let width = names.max().unwrap_or(0);
    for want in &question.wants {
        text += &format!("\n  {:<width$}  {}", want.node, what(want));
        if !want.arguments.is_empty() {
            let arguments: Vec<String> = want.arguments.iter().map(|text| quoted(text)).collect();
            text += &format!("\n  {:<width$}  {}", "", arguments.join(" "));
        }
        for (setting, value) in &want.settings {
            let value = quoted(value);
            text += &format!("\n  {:<width$}  {{{setting}}} is {value}", "");
        }
    }
    text.push('\n');
    if question.runs_programs {
        text += "\nIt runs as you, so it can read and change all your files and use the internet.";
    }
    for user in question.users.iter().map(|user| visible(user)) {
        text += &format!("\nIt can read everything that {user} can read there.");
    }
    let others = question.wants.iter().any(|want| !want.is_database);
    text += match (question.users.is_empty(), others) {
        (true, _) => {
            "\nYou are asked once. Later changes in this project are not asked about again."
        }
        (false, false) => "\nYou are asked again if the server or the user changes.",
        (false, true) => {
            "\nYou are asked once, and again if the server or the user of a database changes."
        }
    };
    text
}

#[cfg(test)]
mod tests {
    use cakrawala_engine::project;

    use super::*;

    #[test]
    fn the_question_shows_each_argument_and_setting() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/stores");
        let project = project::load(&folder).expect("valid");
        let question = Approvals::new(Path::new("nowhere")).question(&project);
        let question = question.expect("readable").expect("a question");
        assert_eq!(
            text(&project.name, &question),
            "stores wants to do this on your computer:\n\
             \n\
             \x20 clean  run a program, once for each file in data/sales/\n\
             \x20        `python3` `nodes/clean.py` `{sales}` `{least}` `{rows}` `{report}`\n\
             \x20        {least} is `25000`\n\
             \n\
             It runs as you, so it can read and change all your files and use the internet.\n\
             You are asked once. Later changes in this project are not asked about again."
        );
    }
}
