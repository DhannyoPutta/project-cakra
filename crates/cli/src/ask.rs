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

/// For looking at the data of what the project in this folder was once. Nothing if the user has
/// not said yes to all that it did.
pub fn of_copy(copy: &Project, folder: &Path) -> Result<Option<Approved>, String> {
    let approved = approvals()?.of_copy(copy, folder, has_sandbox(copy)?);
    approved.map_err(|error| problem(&error))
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

/// Whether there is nothing left to ask, so that its data and results can be shown.
pub fn is_trusted(project: &Project) -> bool {
    matches!(asks(project), Ok(Asks::Nothing | Asks::Approved))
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

/// What a part of a question is. Its colour says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Is {
    Plain,
    /// The program that is started.
    Command,
    /// How that should work.
    Option,
    /// What to notice before saying yes.
    Notice,
    Soft,
    /// Of a file, a step or a setting.
    Name,
}

/// A part of a question. Its text can be shown as it is.
#[derive(Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub is: Is,
}

impl Piece {
    pub fn new(text: impl Into<String>, is: Is) -> Self {
        let text = text.into();
        Self { text, is }
    }

    pub fn plain(text: impl Into<String>) -> Self {
        Self::new(text, Is::Plain)
    }

    pub fn in_colour(&self) -> String {
        let (to, text) = (To::Errors, &self.text);
        match self.is {
            Is::Plain => text.clone(),
            Is::Command => to.teal(text).to_string(),
            Is::Option => to.purple(text).to_string(),
            Is::Notice => to.yellow(text).to_string(),
            Is::Soft => to.grey(text).to_string(),
            Is::Name => to.bold(text).to_string(),
        }
    }
}

/// What each word is in a line that starts a program.
pub fn words(arguments: &[String]) -> Vec<Is> {
    let mut has_ended = false;
    let word = |(place, word): (usize, &String)| {
        // A number can begin like an option.
        let after = word.strip_prefix('-').and_then(|rest| rest.chars().next());
        let is_option = after.is_some_and(|c| !c.is_ascii_digit() && c != '.');
        match place {
            0 => Is::Command,
            _ if is_option && !has_ended => {
                // Behind this one, there are no more options.
                has_ended = word == "--";
                Is::Option
            }
            _ => Is::Plain,
        }
    };
    arguments.iter().enumerate().map(word).collect()
}

/// Where a question to a database goes is not in the project, so it stands out. So does
/// the name of a hidden file, and a server for packages.
pub fn what(want: &Want) -> Vec<Piece> {
    let notice = |text: &str| Piece::new(visible(text), Is::Notice);
    if let Some((server, user)) = visible_user(want) {
        let start = want.what.split(" at ").next().unwrap_or_default();
        return vec![
            Piece::plain(format!("{} at ", visible(start))),
            notice(server),
            Piece::plain(", as "),
            notice(user),
        ];
    }
    match &want.asks[..] {
        [Permission::Hidden { written, .. }] if want.kind == Way::File => {
            vec![Piece::plain("read "), notice(written)]
        }
        [Permission::PackagesFrom { server }] => {
            vec![Piece::plain("get Python packages from "), notice(server)]
        }
        _ => vec![Piece::plain(visible(&want.what))],
    }
}

/// The same for the terminal, where the line of a program is below it.
fn what_in_colour(want: &Want) -> String {
    let what: String = what(want).iter().map(Piece::in_colour).collect();
    match &want.each {
        Some(each) => format!("{what}, {}", visible(each)),
        None => what,
    }
}

/// What to read before the answer.
pub fn text(name: &str, question: &Question) -> String {
    let mut text = format!("{} wants to do this on your computer:\n", visible(name));
    text += &wants(&question.wants, question.has_sandbox, false);
    text += &legend(&question.wants);
    let is_own = |want: &Want| want.asks.is_empty();
    if let Some(lines) = its_own(question, is_own) {
        text.push('\n');
        for line in lines {
            text += &format!("\n  {}", To::Errors.grey(line));
        }
    }
    text.push_str("\n\n");
    // Without a sandbox, a changed program is asked about again.
    if question.runs_programs() && question.has_sandbox {
        text += &format!("{COUNTS}\n");
    }
    text += AGAIN;
    if question.runs_programs() && !question.has_sandbox {
        text += &no_sandbox();
    }
    text
}

pub const COUNTS: &str = "A yes counts from now on, also when this code changes.";
pub const AGAIN: &str = "You are asked again if it wants something new.";

/// What the colours in the lines of programs mean, if there are any.
fn legend(wants: &[Want]) -> String {
    let to = To::Errors;
    if !to.has_colours() || wants.iter().all(|want| want.arguments.is_empty()) {
        return String::new();
    }
    let words = LEGEND.map(|(word, is, means)| {
        let word = Piece::new(word, is).in_colour();
        format!("{word} {}", to.grey(means))
    });
    format!("\n\n  {}", words.join("   "))
}

const LEGEND: [(&str, Is, &str); 3] = [
    ("command", Is::Command, "what is started"),
    ("--option", Is::Option, "how it should work"),
    ("parameter", Is::Plain, "what it works with"),
];

/// What "sees only its own files" means, if some line says that, which `is_own` decides. A
/// program that is no Python step can also read each file of the project that its arguments
/// name.
pub fn its_own(question: &Question, is_own: fn(&Want) -> bool) -> Option<[&'static str; 2]> {
    let is_own = |want: &&Want| want.kind == Way::Program && is_own(want);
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
    let whats = whats.map(|(want, _)| measure_text_width(&what_in_colour(want)));
    let whats = whats.max().unwrap_or(0);
    let mut text = String::new();
    for (want, more) in wants.iter().zip(&more) {
        let mut what = what_in_colour(want);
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
            let words = words(&want.arguments).into_iter().zip(&want.arguments);
            let arguments = words.map(|(is, text)| Piece::new(quoted(text), is).in_colour());
            let arguments: Vec<String> = arguments.collect();
            text += &format!("\n  {:<names$}  {}", "", arguments.join(" "));
        }
        for (setting, value) in &want.settings {
            let value = quoted(value);
            text += &format!("\n  {:<names$}  {{{setting}}} is {value}", "");
        }
    }
    let users = users(wants);
    if !users.is_empty() {
        text.push('\n');
    }
    for user in users {
        text.push('\n');
        text.extend(can_read(user).iter().map(Piece::in_colour));
    }
    text
}

/// As whom it asks databases.
pub fn users(wants: &[Want]) -> BTreeSet<String> {
    let users = wants.iter().filter_map(visible_user);
    users.map(|(_, user)| visible(user)).collect()
}

pub fn can_read(user: String) -> [Piece; 3] {
    [
        Piece::plain("It can read everything that "),
        Piece::new(user, Is::Notice),
        Piece::plain(" can read there."),
    ]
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

pub const OWN: &str = "sees only its own files";
pub const HIDDEN: &str = "a hidden file, which can hold passwords";

/// What a program may do: such as `use`, and what it uses.
pub fn deeds(asks: &[Permission]) -> Vec<(&'static str, String)> {
    let mut deeds = Vec::new();
    for asked in asks {
        deeds.push(match asked {
            Permission::Network => ("use", "the network, also other programs here".to_owned()),
            Permission::Gpu => ("use", "the graphics card".to_owned()),
            Permission::Read { written, .. } => match asked.leads_to() {
                Some(place) => (
                    "read",
                    format!("{}, which is {}", visible(written), visible(&place)),
                ),
                None => ("read", visible(written)),
            },
            Permission::Everything => ("do", "everything you can, without the sandbox".to_owned()),
            Permission::Hidden { written, .. } => {
                ("read", format!("{}, {HIDDEN}", visible(written)))
            }
            // No program asks for these.
            Permission::Data { .. }
            | Permission::Web { .. }
            | Permission::OnlyWeb { .. }
            | Permission::Database { .. }
            | Permission::Packages { .. }
            | Permission::PackagesFrom { .. } => continue,
        });
    }
    deeds
}

/// The same for someone who decides about it.
fn may(asks: &[Permission], has_sandbox: bool) -> String {
    let words = deeds(asks).into_iter();
    let words: Vec<String> = words.map(|(verb, what)| format!("{verb} {what}")).collect();
    match &words[..] {
        // Without a sandbox that is not true.
        [] if !has_sandbox => String::new(),
        [] => To::Errors.grey(OWN).to_string(),
        [one] => To::Errors.yellow(format!("and {one}")).to_string(),
        all => To::Errors.yellow(all.join(", ")).to_string(),
    }
}

/// Goes right before the question.
pub fn no_sandbox() -> String {
    let [start, rest] = without_sandbox();
    let mark = To::Errors.yellow("!");
    format!("\n\n{mark} {}{}", start.in_colour(), rest.in_colour())
}

pub fn without_sandbox() -> [Piece; 2] {
    [
        Piece::new("This computer has no sandbox.", Is::Notice),
        Piece::plain(" These programs can do everything you can."),
    ]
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
    fn each_word_of_a_command_is_known_for_what_it_is() {
        use Is::{Command, Option, Plain};
        let words = |line: &str| {
            let line: Vec<String> = line.split(' ').map(str::to_owned).collect();
            super::words(&line)
        };
        assert_eq!(
            words("curl --silent https://a.example -o {out}"),
            [Command, Option, Plain, Option, Plain]
        );
        // Numbers, and the short name for what comes in.
        assert_eq!(
            words("-x --size=2 -5 -.5 - -9"),
            [Command, Option, Plain, Plain, Plain, Plain]
        );
        assert_eq!(
            words("rm -f -- -name --"),
            [Command, Option, Option, Plain, Plain]
        );
        assert!(super::words(&[]).is_empty());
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
