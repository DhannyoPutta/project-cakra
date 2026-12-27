//! Asks the user once before a project may reach outside its folder (D10).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::binding;
use crate::command::Command;
use crate::permission::{Asked, Permission, permissions};
use crate::project::{Kind, Project};
use crate::python::FOR_PYTHON;
use crate::recipe::is_remote;
use crate::store::if_exists;
use crate::uv_files;

/// How the lines about permissions begin. After it comes one as JSON, which has no line
/// breaks.
const ALLOWED: &str = "allow ";
/// The same for a program that may run without a sandbox.
const RUNS: &str = "run ";

/// Proof that the user allowed a project to do what it wants. Looking at the
/// data of a project needs it, because even that opens files outside the project
/// and asks other computers.
#[derive(Debug)]
pub struct Approved {
    /// Cakrawala's own folder of the user, where the packages of Python steps are kept.
    pub(crate) home: PathBuf,
}

impl Approved {
    /// For callers that know the project themselves, such as tests. `home` is what
    /// `Approvals` gets too.
    pub fn without_asking(home: &Path) -> Self {
        let home = home.to_owned();
        Self { home }
    }
}

/// Everything the user has to agree to.
#[derive(Debug)]
pub struct Question {
    pub wants: Vec<Want>,
    /// As whom it asks databases.
    pub users: BTreeSet<String>,
    /// Whether programs only get what they ask for. Otherwise each of them can do
    /// everything the user can.
    pub has_sandbox: bool,
    /// The line about each program, by its step.
    programs: BTreeMap<String, String>,
    /// The folder.
    project: PathBuf,
    /// Whether it is about lines that somebody tries, and not about the project.
    is_try: bool,
}

/// One thing a project wants to do.
#[derive(Debug, PartialEq, Eq)]
pub struct Want {
    pub node: String,
    pub kind: Way,
    pub what: String,
    /// How often a program runs, if that is more than once.
    pub each: Option<String>,
    /// The program and its arguments, or nothing.
    pub arguments: Vec<String>,
    /// The settings that appear in the arguments.
    pub settings: Vec<(String, String)>,
    /// What a yes to it is about, besides that a program runs.
    pub asks: Vec<Permission>,
}

/// In which way something reaches outside of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Program,
    Database,
    /// A file outside of the project, or a hidden one.
    File,
    Web,
    /// A server for the packages of Python steps. In a branch, also that they are not those
    /// of the project.
    Packages,
}

impl Want {
    fn asked(&self) -> impl Iterator<Item = Asked> {
        let permissions = self.asks.iter().cloned();
        permissions.map(|permission| Asked {
            step: self.node.clone(),
            permission,
        })
    }
}

impl Question {
    /// Another one as soon as anything in the question is different, so that a yes counts
    /// only for what was shown.
    pub fn id(&self) -> String {
        blake3::hash(format!("{self:?}").as_bytes()).to_string()
    }

    pub fn runs_programs(&self) -> bool {
        self.wants.iter().any(|want| want.kind == Way::Program)
    }
}

/// What the user allowed so far. It is kept outside the projects, so that a
/// project cannot approve itself.
pub struct Approvals {
    home: PathBuf,
}

impl Approvals {
    /// `home` is a folder that belongs to the user.
    pub fn new(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
        }
    }

    /// Whether the project may run. If the user was not asked yet, returns the
    /// question, and later only what is new in it. Fails if that would leave something
    /// out, because a data folder cannot be listed.
    pub fn check(
        &self,
        project: &Project,
        has_sandbox: bool,
    ) -> io::Result<Result<Approved, Question>> {
        let gets_data = !project.given.is_empty();
        let question = self.open(project, gets_data, has_sandbox)?;
        Ok(match question.wants.is_empty() {
            true => Ok(Approved::without_asking(&self.home)),
            false => Err(question),
        })
    }

    /// The question without any answer from before. `None` if there is nothing
    /// to ask. Data that the user may give later counts too. Of lines that somebody tries, it
    /// has only what is new, because the rest is about the project and not about them.
    pub fn question(&self, project: &Project, has_sandbox: bool) -> io::Result<Option<Question>> {
        let question = match project.unsaved.is_empty() {
            true => question(project, true, has_sandbox)?,
            false => self.open(project, true, has_sandbox)?,
        };
        Ok((!question.wants.is_empty()).then_some(question))
    }

    /// Whether the user said yes to all that is in `question`.
    pub fn is_approved(&self, project: &Project, has_sandbox: bool) -> io::Result<bool> {
        // Whoever never said yes to the project did not say it to a web address either.
        Ok(self.known_of(project)?.is_some()
            && self.open(project, true, has_sandbox)?.wants.is_empty())
    }

    /// The same for what the project in `folder` was once, which is a copy somewhere else.
    /// If the user said yes to all of it for that folder, its data can be looked at. Nothing
    /// of a copy may run.
    pub fn of_copy(
        &self,
        copy: &Project,
        folder: &Path,
        has_sandbox: bool,
    ) -> io::Result<Option<Approved>> {
        let known = self.known(folder)?;
        let question = question(copy, true, has_sandbox)?;
        let is_approved = question.wants.is_empty()
            || known.is_some() && Self::without(question, known, has_sandbox).wants.is_empty();
        Ok(is_approved.then(|| Approved::without_asking(&self.home)))
    }

    /// The question without what the user said yes to.
    fn open(&self, project: &Project, gets_data: bool, has_sandbox: bool) -> io::Result<Question> {
        let question = question(project, gets_data, has_sandbox)?;
        let known = self.known_of(project)?;
        Ok(Self::without(question, known, has_sandbox))
    }

    fn without(
        mut question: Question,
        known: Option<BTreeSet<String>>,
        has_sandbox: bool,
    ) -> Question {
        let Some(known) = known else {
            return question;
        };
        // Without a sandbox, each program can do everything the user can. So the user has to
        // know each, and a yes to the same ones in a sandbox is none.
        let is_unknown = |want: &Want| {
            let program = question.programs.get(&want.node);
            !has_sandbox && program.is_some_and(|line| !known.contains(line))
        };
        let allowed = allowed(&known);
        question.wants.retain(|want| {
            let mut asked = want.asked();
            is_unknown(want) || asked.any(|asked| !allowed.iter().any(|known| known.covers(&asked)))
        });
        question
    }

    /// What a branch reaches and the user said yes to neither for its project, which has
    /// to be approved, nor for the branch in `folder`. Without its programs, because
    /// `Programs` asks about each version of those. `branch` can be a copy of it, which
    /// is somewhere else.
    pub fn news_of_branch(
        &self,
        own: &Project,
        folder: &Path,
        branch: &Project,
    ) -> io::Result<Vec<Want>> {
        let mut allowed = allowed(&self.known(folder)?.unwrap_or_default());
        // Whether there is a sandbox says nothing about these.
        let known = question(own, true, true)?.wants.into_iter();
        // What a program may read is no yes to data, which shows its rows to an agent.
        for want in known.filter(|want| want.kind != Way::Program) {
            allowed.extend(want.asked());
        }
        let mut news = question(branch, true, true)?.wants;
        news.extend(other_packages(own, branch)?);
        news.retain(|want| {
            let is_known = |asked: Asked| {
                let mut allowed = allowed.iter();
                allowed.any(|known| known.permission.covers_in_a_branch(&asked.permission))
            };
            want.kind != Way::Program && !want.asked().all(is_known)
        });
        Ok(news)
    }

    /// Remembers that the user said yes to these for a branch. It can have changed since
    /// they were shown, so nothing else counts.
    pub fn allow_in_branch(&self, branch: &Project, shown: &[Want]) -> io::Result<()> {
        let place = self.place(&branch.folder)?;
        let _alone = binding::alone(&place)?;
        let mut lines = self.known(&branch.folder)?.unwrap_or_default();
        for asked in shown.iter().flat_map(Want::asked) {
            lines.insert(line(&asked)?);
        }
        self.remember(&place, &branch.folder, lines)
    }

    /// What the user said yes to that counts for this. A yes to lines that somebody tries is
    /// none to the project, or it could come later with a step that looks the same.
    fn known_of(&self, project: &Project) -> io::Result<Option<BTreeSet<String>>> {
        let own = self.known(&project.folder)?;
        if project.unsaved.is_empty() {
            return Ok(own);
        }
        let tried = self.known_in(&self.place_of_tries(&project.folder)?, &project.folder)?;
        Ok(match (own, tried) {
            (Some(own), Some(tried)) => Some(own.into_iter().chain(tried).collect()),
            (own, tried) => own.or(tried),
        })
    }

    /// What the user said yes to, if it was to this project.
    fn known(&self, project_folder: &Path) -> io::Result<Option<BTreeSet<String>>> {
        self.known_in(&self.place(project_folder)?, project_folder)
    }

    fn known_in(
        &self,
        place: &Path,
        project_folder: &Path,
    ) -> io::Result<Option<BTreeSet<String>>> {
        let code = binding::code(project_folder)?;
        let Some(known) = if_exists(fs::read_to_string(place))? else {
            return Ok(None);
        };
        let mut lines = known.lines();
        let is_same = code.is_some_and(|code| lines.next() == Some(&code));
        Ok(is_same.then(|| lines.map(str::to_owned).collect()))
    }

    /// The places outside a project or branch whose data the user said yes to.
    pub(crate) fn places(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        let allowed = allowed(&self.known(folder)?.unwrap_or_default()).into_iter();
        let places = allowed.filter_map(|asked| match asked.permission {
            Permission::Data { real, .. } => Some(real),
            _ => None,
        });
        Ok(places.collect())
    }

    /// The code of the project that was approved in this place.
    pub(crate) fn code(&self, project_folder: &Path) -> io::Result<Option<String>> {
        first_line(&self.place(project_folder)?)
    }

    /// The same for lines that somebody tried there.
    pub(crate) fn code_of_tries(&self, project_folder: &Path) -> io::Result<Option<String>> {
        first_line(&self.place_of_tries(project_folder)?)
    }

    /// Remembers that the user said yes to all of this, and to nothing that it does not
    /// show. An earlier yes still counts.
    pub fn allow(&self, question: &Question) -> io::Result<Approved> {
        let place = match question.is_try {
            true => self.place_of_tries(&question.project)?,
            false => self.place(&question.project)?,
        };
        let _alone = binding::alone(&place)?;
        let known = self.known_in(&place, &question.project)?;
        let mut lines = known.unwrap_or_default();
        for want in &question.wants {
            for asked in want.asked() {
                lines.insert(line(&asked)?);
            }
            // In a sandbox, nobody was asked about what it may do without one.
            if !question.has_sandbox {
                lines.extend(question.programs.get(&want.node).cloned());
            }
        }
        self.remember(&place, &question.project, lines)?;
        Ok(Approved::without_asking(&self.home))
    }

    /// Only for who holds `binding::alone`.
    fn remember(
        &self,
        place: &Path,
        project_folder: &Path,
        lines: BTreeSet<String>,
    ) -> io::Result<()> {
        let code = binding::settle(&self.home, project_folder)?;
        let lines: Vec<String> = [code].into_iter().chain(lines).collect();
        fs::write(place, lines.join("\n"))
    }

    /// The file with the answers for a project. It is there after the first yes.
    pub fn place(&self, project_folder: &Path) -> io::Result<PathBuf> {
        let name = binding::place(project_folder)?;
        Ok(self.home.join("approved").join(name))
    }

    /// The same for lines that somebody tries.
    fn place_of_tries(&self, project_folder: &Path) -> io::Result<PathBuf> {
        let name = binding::place(project_folder)?;
        Ok(self.home.join("tried").join(name))
    }
}

fn first_line(file: &Path) -> io::Result<Option<String>> {
    let text = if_exists(fs::read_to_string(file))?;
    Ok(text.and_then(|text| text.lines().next().map(str::to_owned)))
}

fn line(asked: &Asked) -> io::Result<String> {
    Ok(format!("{ALLOWED}{}", serde_json::to_string(asked)?))
}

/// What counts as the same program: the arguments as written, with the settings in them, or
/// the file of a Python step. Not what is in the files, because one yes covers later changes of those (D10).
fn line_of_program(step: &str, command: &Command) -> String {
    let mut program = match &command.python {
        Some(python) => json!({ "step": step, "code": python.code }),
        None => json!({ "step": step, "run": command.run }),
    };
    let mentions: BTreeSet<&str> = command.mentions().map(|mention| mention.name).collect();
    let settings = command.settings.iter();
    let settings = settings.filter(|(name, _)| mentions.contains(&name[..]));
    let settings: BTreeMap<_, _> = settings.map(|(name, it)| (name, &it.text)).collect();
    // A yes from before to a program without any still counts.
    if !settings.is_empty() {
        program["settings"] = json!(settings);
    }
    format!("{RUNS}{program}")
}

/// What the user said yes to, from the lines about it.
fn allowed(known: &BTreeSet<String>) -> Vec<Asked> {
    known
        .iter()
        .filter_map(|line| serde_json::from_str(line.strip_prefix(ALLOWED)?).ok())
        .collect()
}

fn question(project: &Project, gets_data: bool, has_sandbox: bool) -> io::Result<Question> {
    let mut question = Question {
        wants: Vec::new(),
        users: BTreeSet::new(),
        has_sandbox,
        programs: BTreeMap::new(),
        project: project.folder.clone(),
        is_try: !project.unsaved.is_empty(),
    };
    let permissions = permissions(project)?;
    // A file that the user gives counts too, but not one that could come later if there is
    // nothing else that it could be next to.
    let mut local = !project.given.is_empty();
    let mut remote = Vec::new();
    for node in &project.nodes {
        let asks = permissions.iter().filter(|asked| asked.step == node.name);
        let asks = asks.map(|asked| asked.permission.clone());
        let new = |kind, what: String| Want {
            node: node.name.clone(),
            kind,
            what,
            each: None,
            arguments: Vec::new(),
            settings: Vec::new(),
            asks: Vec::new(),
        };
        match &node.kind {
            Kind::Sql { .. } => {}
            Kind::Remote(remote) => {
                local = true;
                // Without a login, it cannot ask anyone.
                if let Ok(login) = project.login(&remote.connection) {
                    let (brand, server, user) = (login.brand, login.server(), &login.user);
                    let what = format!("ask {brand} at {server}, as {user}");
                    let login = login.identity();
                    question.wants.push(Want {
                        asks: vec![Permission::Database { login }],
                        ..new(Way::Database, what)
                    });
                    question.users.insert(user.clone());
                }
            }
            Kind::Data(location) if is_remote(location) => remote.push((node, location)),
            // The user chose it.
            Kind::Data(_) if project.given.contains(&node.name) => {}
            Kind::Data(_) => {
                local = true;
                for permission in asks {
                    let what = match &permission {
                        Permission::Data { real, .. } => {
                            format!("read {}, which is outside the project", real.display())
                        }
                        Permission::Hidden { written, .. } => format!("read {written}"),
                        _ => continue,
                    };
                    let mut want = new(Way::File, what);
                    want.asks.push(permission);
                    question.wants.push(want);
                }
            }
            Kind::Command(command) => {
                // It gets files of the project, and can read more of them than it says.
                local = true;
                let what = match &command.python {
                    Some(python) => format!("run {}", python.code),
                    None => "run a program".to_owned(),
                };
                let each = command.for_each.as_ref().map(|input| {
                    let sources = node.inputs.iter().filter(|found| found.name == *input);
                    let folders: Vec<&str> = sources
                        .map(|input| project.data_location(input).unwrap_or(&input.node))
                        .collect();
                    format!("once for each file in {}", folders.join(" or "))
                });
                let settings = command.settings.iter();
                let settings = settings.filter(|_| command.python.is_none());
                let line = line_of_program(&node.name, command);
                question.programs.insert(node.name.clone(), line);
                question.wants.push(Want {
                    each,
                    arguments: command.run.clone(),
                    settings: settings
                        .map(|(name, value)| (name.clone(), value.text.clone()))
                        .collect(),
                    asks: asks.collect(),
                    ..new(Way::Program, what)
                });
            }
        }
    }
    question.wants.extend(package_servers(project));
    // Two addresses on the web count too. One of them can lead to a server that
    // only this computer can reach, and DuckDB follows redirects.
    let is_local = local || (gets_data && remote.len() > 1);
    let how = match (is_local, remote.len()) {
        (true, _) => "together with files from this computer",
        (false, 2..) => "together with other data from the web",
        (false, _) if gets_data => "from the web",
        _ => return Ok(question),
    };
    let risk = match is_local || remote.len() > 1 {
        true => "; that server could find out what is in there",
        false => "",
    };
    for (node, location) in remote {
        let address = location.clone();
        question.wants.push(Want {
            node: node.name.clone(),
            kind: Way::Web,
            what: format!("read {location} {how}{risk}"),
            each: None,
            arguments: Vec::new(),
            settings: Vec::new(),
            asks: vec![match is_local {
                true => Permission::Web { address },
                false => Permission::OnlyWeb { address },
            }],
        });
    }
    Ok(question)
}

/// uv asks these outside the sandbox, and the project says which, so they can be anybody's
/// or a program on this computer. What it installs from there is no step either.
fn package_servers(project: &Project) -> Vec<Want> {
    let is_python =
        |kind: &Kind| matches!(kind, Kind::Command(command) if command.python.is_some());
    if !project.nodes.iter().any(|node| is_python(&node.kind)) {
        return Vec::new();
    }
    let servers = uv_files::servers(&project.folder).into_iter();
    let want = |server| Want {
        what: format!("get Python packages from {server}"),
        asks: vec![Permission::PackagesFrom { server }],
        ..packages()
    };
    servers.map(want).collect()
}

/// For what is about the packages of all Python steps.
fn packages() -> Want {
    Want {
        node: "packages".to_owned(),
        kind: Way::Packages,
        what: String::new(),
        each: None,
        arguments: Vec::new(),
        settings: Vec::new(),
        asks: Vec::new(),
    }
}

/// uv looks for packages where these files say, which can be anywhere. So other ones than
/// in the project need a yes, and also groups that no step of the project uses.
fn other_packages(own: &Project, branch: &Project) -> io::Result<Option<Want>> {
    let groups = |project: &Project| -> BTreeSet<Option<String>> {
        let nodes = project.nodes.iter();
        let groups = nodes.filter_map(|node| match &node.kind {
            Kind::Command(command) => Some(command.python.as_ref()?.packages.clone()),
            _ => None,
        });
        groups.collect()
    };
    let used = groups(branch);
    let mut version = blake3::Hasher::new();
    let mut is_other = !used.is_subset(&groups(own));
    for name in FOR_PYTHON {
        let read = |project: &Project| if_exists(fs::read(project.folder.join(name)));
        let here = read(branch)?;
        is_other |= here != read(own)?;
        let length = here.as_ref().map(|text| text.len() as u64);
        version.update(format!("{name} {length:?} ").as_bytes());
        version.update(&here.unwrap_or_default());
    }
    if used.is_empty() || !is_other {
        return Ok(None);
    }
    version.update(format!("{used:?}").as_bytes());
    Ok(Some(Want {
        what: "get other Python packages from the internet".to_owned(),
        asks: vec![Permission::Packages {
            version: version.finalize().to_string(),
        }],
        ..packages()
    }))
}

/// As many are in the code of careful people, at the start of a line. With more, the rest
/// of a text could begin on a line of its own and look like one of ours.
const MOST_SPACES: usize = 32;

/// Text from a project as it really is. Characters that a terminal would obey
/// or not show are written out, so a command cannot look like another one. A text that
/// has `\u{` itself gets a second backslash there.
pub fn visible(text: &str) -> String {
    with_spaces(text, MOST_SPACES)
}

/// The same for a line of a file, with all of its spaces. Whoever shows it has to break it
/// before the terminal does.
pub fn visible_line(text: &str) -> String {
    with_spaces(text, usize::MAX)
}

fn with_spaces(text: &str, most: usize) -> String {
    let mut shown = String::new();
    // How many backslashes are right before this character.
    let mut slashes = 0;
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let mut spaces = usize::from(c == ' ');
        while c == ' ' && rest.next_if_eq(&' ').is_some() {
            spaces += 1;
        }
        let is_written_out = match c {
            ' ' => spaces > most,
            c => is_unseen(c),
        };
        if is_written_out || (c == 'u' && rest.peek() == Some(&'{')) {
            shown.extend(std::iter::repeat_n('\\', slashes));
        }
        match (is_written_out, c) {
            // Like the others, so that no text can pass for it.
            (true, ' ') => shown += &format!("\\u{{{spaces} spaces}}"),
            (true, _) => shown.extend(c.escape_unicode()),
            (false, ' ') => shown.extend(std::iter::repeat_n(' ', spaces)),
            (false, _) => shown.push(c),
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
    }
    shown
}

/// Whether nobody can see this character, or it changes how others are read. A space can be
/// seen by what is around it.
pub fn is_unseen(c: char) -> bool {
    match c {
        ' ' | '\'' | '"' | '\\' => false,
        // Unlike a space, these can hide the rest of a line.
        c if c.is_whitespace() => true,
        // Rust takes these for signs that people can see, but nothing is there.
        '\u{2800}' | '\u{1d159}' => true,
        c if is_accent(c) => false,
        c => c.escape_debug().len() > 1,
    }
}

/// Accents and vowel signs, which many languages write as characters of their
/// own. Rust would write them out, like the invisible ones.
fn is_accent(c: char) -> bool {
    let invisible = [
        '\u{34f}'..='\u{34f}',
        '\u{600}'..='\u{605}',
        '\u{61c}'..='\u{61c}',
        '\u{6dd}'..='\u{6dd}',
        '\u{70f}'..='\u{70f}',
        '\u{890}'..='\u{891}',
        '\u{8e2}'..='\u{8e2}',
        '\u{115f}'..='\u{1160}',
        '\u{17b4}'..='\u{17b5}',
    ];
    ('\u{300}'..='\u{17d3}').contains(&c) && !invisible.iter().any(|range| range.contains(&c))
}

/// An argument between backticks. One inside the text cannot end it early.
pub fn quoted(argument: &str) -> String {
    format!("`{}`", visible(argument).replace('`', "\\`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_cannot_disguise_a_command() {
        for (argument, expected) in [
            ("a b", "`a b`"),
            (r"C:\a\b", r"`C:\a\b`"),
            ("caf\u{e9}", "`caf\u{e9}`"),
            (
                "cafe\u{301} \u{0e17}\u{0e35}\u{0e48}",
                "`cafe\u{301} \u{0e17}\u{0e35}\u{0e48}`",
            ),
            ("a\u{1b}[2K\rb", r"`a\u{1b}[2K\u{d}b`"),
            ("rm\u{202e}gpj", r"`rm\u{202e}gpj`"),
            ("a\u{200b}b", r"`a\u{200b}b`"),
            ("a\nb", r"`a\u{a}b`"),
            // An empty Braille sign, a note without a head, and Korean letters without a sound.
            ("a\u{2800}b", r"`a\u{2800}b`"),
            ("a\u{1d159}b", r"`a\u{1d159}b`"),
            ("a\u{3164}\u{ffa0}b", r"`a\u{3164}\u{ffa0}b`"),
            ("a\u{2801}b", "`a\u{2801}b`"),
            // Enough of them push the rest to a line that looks like one of ours.
            (&format!("a{}b", " ".repeat(300)), "`a\\u{300 spaces}b`"),
            (
                &format!("{}b", " ".repeat(32)),
                &format!("`{}b`", " ".repeat(32)),
            ),
            ("a` `b", r"`a\` \`b`"),
        ] {
            assert_eq!(quoted(argument), expected);
        }
        let line = format!("{}b\0", " ".repeat(300));
        assert_eq!(visible_line(&line), line.replace('\0', r"\u{0}"));
    }

    /// Otherwise one could be changed into the other, and nobody would see it.
    #[test]
    fn two_texts_never_look_the_same() {
        let many = " ".repeat(33);
        let parts = [
            &many[..],
            " ",
            "33 spaces",
            "u{33 spaces}",
            "\\",
            "u{a0}",
            "\u{a0}",
            "u",
            "{a0}",
            "\0",
            "0",
            "\r",
            "r",
        ];
        let mut seen = std::collections::BTreeMap::new();
        for number in 0..parts.len().pow(4) {
            let mut text = String::new();
            let mut rest = number;
            for _ in 0..4 {
                text += parts[rest % parts.len()];
                rest /= parts.len();
            }
            if let Some(other) = seen.insert(visible(&text), text.clone()) {
                assert_eq!(other, text, "{}", visible(&text));
            }
        }
        assert_eq!(visible(r"C:\users \d+ \\"), r"C:\users \d+ \\");
    }
}
