//! The question a project has to ask before its first run.

use std::collections::BTreeSet;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use cakrawala_engine::approval::{Approvals, Approved, Question, Want, Way, quoted, visible};
use cakrawala_engine::database::logins::Logins;
use cakrawala_engine::guard::Guard;
use cakrawala_engine::ledger::Computer;
use cakrawala_engine::permission::Permission;
use cakrawala_engine::project::{Kind, Node, Project, command};
use cakrawala_engine::settings::Settings;
use console::measure_text_width;

use crate::own_program;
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

/// Whether programs of a project only get what they ask for. Only looked up if it has any.
fn has_sandbox(project: &Project) -> Result<bool, String> {
    let is_program = |node: &Node| matches!(node.kind, Kind::Command(_));
    if !project.nodes.iter().any(is_program) {
        return Ok(true);
    }
    Guard::new(own_program()?).has_sandbox()
}

/// Whether the user said yes to all that a project does.
pub fn is_approved(project: &Project) -> Result<bool, String> {
    let is_approved = approvals()?.is_approved(project, has_sandbox(project)?);
    is_approved.map_err(|error| problem(&error))
}

/// Returns the approval of a project, and asks for it if necessary. With
/// `answer` false, nobody is there to answer.
pub fn approval(project: &Project, answer: bool) -> Result<Approved, String> {
    let checked = approvals()?.check(project, has_sandbox(project)?);
    match checked.map_err(|error| problem(&error))? {
        Ok(approved) => Ok(approved),
        Err(question) => answer_to(project, &question, answer),
    }
}

/// The same for looking at a project without running it. One web file alone is
/// not asked about before a run, but here nobody expects the internet to be used.
pub fn approval_to_look(project: &Project) -> Result<Approved, String> {
    if preflight::asks_nobody(project)? {
        return approval(project, true);
    }
    let question = approvals()?.question(project, has_sandbox(project)?);
    match question.map_err(|error| problem(&error))? {
        Some(question) => answer_to(project, &question, true),
        None => approval(project, true),
    }
}

fn answer_to(project: &Project, question: &Question, answer: bool) -> Result<Approved, String> {
    let folder = &project.folder;
    if !answer || !can_answer() {
        return Err(format!(
            "{} needs your approval first: run `{}` in a terminal",
            visible(&project.name),
            command("approve", folder)
        ));
    }
    match ask(&text(&project.name, question)) {
        true => allow(question),
        false => Err("Nothing was run.".to_owned()),
    }
}

/// Whether there is something to ask about a project.
pub enum Asks {
    /// It does nothing that needs a yes.
    Nothing,
    /// The user said yes to all of it.
    Approved,
    /// All that it wants to do, also what the user said yes to before.
    This(Question),
}

pub fn asks(project: &Project) -> Result<Asks, String> {
    let question = approvals()?.question(project, has_sandbox(project)?);
    Ok(match question.map_err(|error| problem(&error))? {
        None => Asks::Nothing,
        Some(_) if is_approved(project)? => Asks::Approved,
        Some(question) => Asks::This(question),
    })
}

/// Remembers a yes to all that is in the question.
pub fn allow(question: &Question) -> Result<Approved, String> {
    approvals()?
        .allow(question)
        .map_err(|error| format!("could not save your answer: {error}"))
}

/// `cakrawala approve`.
pub fn approve(folder: &Path, project: &Project) -> Result<String, String> {
    let name = visible(&project.name);
    let question = match asks(project)? {
        Asks::Nothing => return Ok(format!("{name} does nothing that needs your approval")),
        Asks::Approved => return Ok(format!("{name} is approved already")),
        Asks::This(question) => question,
    };
    if !can_answer() {
        return Err(format!(
            "`{}` has to run in a terminal, because only you can answer it",
            command("approve", folder)
        ));
    }
    if !ask(&text(&project.name, &question)) {
        return Err(format!("{name} is not approved"));
    }
    allow(&question)?;
    Ok(format!("{name} is approved"))
}

pub fn can_answer() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

/// Shows what a yes is about, and waits for the answer.
pub fn ask(question: &str) -> bool {
    eprint!("{question}\n\nAllow it? [y/N] ");
    yes()
}

/// Reads one answer. Everything but a clear yes is a no.
pub fn yes() -> bool {
    matches!(&answer()[..], "y" | "yes")
}

/// In small letters. Nothing if it cannot be read.
pub fn answer() -> String {
    let mut answer = String::new();
    let read = io::stdin().read_line(&mut answer);
    eprintln!();
    match read {
        Ok(_) => answer.trim().to_lowercase(),
        Err(_) => String::new(),
    }
}

/// The server and user in the words about a database.
fn visible_user(want: &Want) -> Option<(&str, &str)> {
    let place = want.what.split_once(" at ");
    let (_, place) = place.filter(|_| want.kind == Way::Database)?;
    place.rsplit_once(", as ")
}

/// Where a question to a database goes is not in the project, so it stands out. So does
/// the name of a hidden file, and a server for packages.
fn what(want: &Want) -> String {
    let to = To::Errors;
    if let Some((server, user)) = visible_user(want) {
        let start = want.what.split(" at ").next().unwrap_or_default();
        let (server, user) = (visible(server), visible(user));
        return format!(
            "{} at {}, as {}",
            visible(start),
            to.yellow(server),
            to.yellow(user)
        );
    }
    match &want.asks[..] {
        [Permission::Hidden { written, .. }] if want.kind == Way::File => {
            format!("read {}", to.yellow(visible(written)))
        }
        [Permission::PackagesFrom { server }] => {
            format!("get Python packages from {}", to.yellow(visible(server)))
        }
        _ => visible(&want.what),
    }
}

/// What to read before the answer.
pub fn text(name: &str, question: &Question) -> String {
    let mut text = format!("{} wants to do this on your computer:\n", visible(name));
    text += &wants(&question.wants, question.has_sandbox, false);
    if let Some(lines) = its_own(question) {
        text.push('\n');
        for line in lines {
            text += &format!("\n  {}", To::Errors.grey(line));
        }
    }
    text.push_str("\n\n");
    // Without a sandbox, a changed program is asked about again.
    if question.runs_programs() && question.has_sandbox {
        text += "A yes counts from now on, also when this code changes.\n";
    }
    text += "You are asked again if it wants something new.";
    if question.runs_programs() && !question.has_sandbox {
        text += &no_sandbox();
    }
    text
}

/// What "sees only its own files" means, if some line says that. A program that is no Python
/// step can also read each file of the project that its arguments name.
fn its_own(question: &Question) -> Option<[&'static str; 2]> {
    let is_own = |want: &&Want| want.kind == Way::Program && want.asks.is_empty();
    let mut own = question.wants.iter().filter(is_own).peekable();
    if !question.has_sandbox || own.peek().is_none() {
        return None;
    }
    let files = match own.all(|want| want.arguments.is_empty()) {
        true => {
            "Its own files: the inputs, code and results of the step, and what it names in `uses`."
        }
        false => {
            "Its own files: the inputs, code and results of the step, and what it names in `run` or `uses`."
        }
    };
    Some([files, "Not your other files, and not the network."])
}

/// Each of them in a line that begins with a line break.
pub fn wants(wants: &[Want], has_sandbox: bool, is_bold: bool) -> String {
    let to = To::Errors;
    let names = wants.iter().map(|want| want.node.len());
    let names = names.max().unwrap_or(0);
    let more: Vec<String> = wants.iter().map(|want| more(want, has_sandbox)).collect();
    // Only what has something next to it has to be as wide as the others.
    let whats = wants.iter().zip(&more).filter(|(_, more)| !more.is_empty());
    let whats = whats.map(|(want, _)| measure_text_width(&what(want)));
    let whats = whats.max().unwrap_or(0);
    let mut text = String::new();
    for (want, more) in wants.iter().zip(&more) {
        let mut what = what(want);
        if !more.is_empty() {
            let missing = whats.saturating_sub(measure_text_width(&what));
            what += &" ".repeat(missing + 2);
        }
        let name = format!("{:<names$}", want.node);
        let name = match is_bold {
            true => to.bold(name).to_string(),
            false => name,
        };
        text += &format!("\n  {name}  {what}{more}");
        if !want.arguments.is_empty() {
            let arguments: Vec<String> = want.arguments.iter().map(|text| quoted(text)).collect();
            text += &format!("\n  {:<names$}  {}", "", arguments.join(" "));
        }
        for (setting, value) in &want.settings {
            let value = quoted(value);
            text += &format!("\n  {:<names$}  {{{setting}}} is {value}", "");
        }
    }
    let users = wants
        .iter()
        .filter_map(|want| Some(visible(visible_user(want)?.1)));
    let users: BTreeSet<String> = users.collect();
    if !users.is_empty() {
        text.push('\n');
    }
    for user in users {
        let user = to.yellow(user);
        text += &format!("\nIt can read everything that {user} can read there.");
    }
    text
}

/// What stands out next to a want.
fn more(want: &Want, has_sandbox: bool) -> String {
    match want.kind {
        Way::Program => may(&want.asks, has_sandbox),
        Way::File => {
            let is_hidden = |asked: &Permission| matches!(asked, Permission::Hidden { .. });
            match want.asks.iter().any(is_hidden) {
                true => To::Errors.yellow(HIDDEN).to_string(),
                false => String::new(),
            }
        }
        Way::Database | Way::Web | Way::Packages => String::new(),
    }
}

const HIDDEN: &str = "a hidden file, which can hold passwords";

/// What a program may do, for someone who decides about it.
pub fn may(asks: &[Permission], has_sandbox: bool) -> String {
    let mut words = Vec::new();
    for asked in asks {
        words.push(match asked {
            Permission::Network => "use the network, also other programs here".to_owned(),
            Permission::Gpu => "use the graphics card".to_owned(),
            Permission::Read { written, .. } => match asked.leads_to() {
                Some(place) => format!("read {}, which is {}", visible(written), visible(&place)),
                None => format!("read {}", visible(written)),
            },
            Permission::Everything => "do everything you can, without the sandbox".to_owned(),
            Permission::Hidden { written, .. } => format!("read {}, {HIDDEN}", visible(written)),
            // No program asks for these.
            Permission::Data { .. }
            | Permission::Web { .. }
            | Permission::OnlyWeb { .. }
            | Permission::Database { .. }
            | Permission::Packages { .. }
            | Permission::PackagesFrom { .. } => continue,
        });
    }
    match &words[..] {
        // Without a sandbox that is not true.
        [] if !has_sandbox => String::new(),
        [] => To::Errors.grey("sees only its own files").to_string(),
        [one] => To::Errors.yellow(format!("and {one}")).to_string(),
        all => To::Errors.yellow(all.join(", ")).to_string(),
    }
}

/// Goes right before the question.
pub fn no_sandbox() -> String {
    let (mark, start) = (
        To::Errors.yellow("!"),
        To::Errors.yellow("This computer has no sandbox."),
    );
    format!("\n\n{mark} {start} These programs can do everything you can.")
}

#[cfg(test)]
mod tests {
    use cakrawala_engine::project;

    use super::*;

    /// The question of one of the examples.
    fn asked(example: &str, has_sandbox: bool) -> String {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let project = project::load(&examples.join(example)).expect("valid");
        let question = Approvals::new(Path::new("nowhere")).question(&project, has_sandbox);
        let question = question.expect("readable").expect("a question");
        text(&project.name, &question)
    }

    #[test]
    fn the_question_says_what_the_files_of_a_step_are_and_how_long_a_yes_counts() {
        assert_eq!(
            asked("cafe", true),
            "cafe wants to do this on your computer:\n\
             \n\
             \x20 forecast  run nodes/forecast.py  sees only its own files\n\
             \x20 chart     run nodes/chart.py     sees only its own files\n\
             \n\
             \x20 Its own files: the inputs, code and results of the step, and what it names in `uses`.\n\
             \x20 Not your other files, and not the network.\n\
             \n\
             A yes counts from now on, also when this code changes.\n\
             You are asked again if it wants something new."
        );
        // Without a sandbox, neither is true.
        assert_eq!(
            asked("cafe", false),
            "cafe wants to do this on your computer:\n\
             \n\
             \x20 forecast  run nodes/forecast.py\n\
             \x20 chart     run nodes/chart.py\n\
             \n\
             You are asked again if it wants something new.\n\
             \n\
             ! This computer has no sandbox. These programs can do everything you can."
        );
    }

    #[test]
    fn the_question_shows_each_argument_and_setting() {
        assert_eq!(
            asked("stores", true),
            "stores wants to do this on your computer:\n\
             \n\
             \x20 clean  run a program, once for each file in data/sales/  sees only its own files\n\
             \x20        `python3` `nodes/clean.py` `{sales}` `{least}` `{rows}` `{report}`\n\
             \x20        {least} is `25000`\n\
             \n\
             \x20 Its own files: the inputs, code and results of the step, and what it names in `run` or `uses`.\n\
             \x20 Not your other files, and not the network.\n\
             \n\
             A yes counts from now on, also when this code changes.\n\
             You are asked again if it wants something new."
        );
    }
}
