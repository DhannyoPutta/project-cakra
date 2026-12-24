//! Asks the user once before a project may reach outside its folder (D10).

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::binding;
use crate::database::Login;
use crate::permission::{Asked, News, Permission, data_outside, permissions};
use crate::project::{Kind, Project};
use crate::recipe::is_remote;
use crate::store::if_exists;

/// How the lines about permissions begin. After the first comes one as JSON, which
/// has no line breaks.
const ALLOWED: &str = "allow ";
const WITH_SANDBOX: &str = "with a sandbox";
const WITHOUT_SANDBOX: &str = "without a sandbox";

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
    /// Whether any of it is a program, which can do everything the user can.
    pub runs_programs: bool,
    /// As whom it asks databases.
    pub users: BTreeSet<String>,
    /// The hidden files that it reads, such as `.env`. The command line does not show
    /// them yet, so they are no reason to ask by themselves, and a yes to this
    /// question does not cover them.
    pub hidden: Vec<Asked>,
}

/// One thing a project wants to do.
#[derive(Debug, PartialEq, Eq)]
pub struct Want {
    pub node: String,
    pub is_database: bool,
    pub what: String,
    /// The program and its arguments, or nothing.
    pub arguments: Vec<String>,
    /// The settings that appear in the arguments.
    pub settings: Vec<(String, String)>,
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
    /// question. Fails if that would leave something out, because a data folder
    /// cannot be listed.
    pub fn check(&self, project: &Project) -> io::Result<Result<Approved, Question>> {
        let known = self.known(project)?;
        let is_new = |login: &Login| !known.iter().flatten().any(|it| *it == login.identity());
        let gets_data = !project.given.is_empty();
        let mut question = question(project, gets_data, known.is_some(), &is_new)?;
        if known.is_some() {
            // Only a database can still be asked about.
            question.wants.retain(|want| want.is_database);
            question.runs_programs = false;
        }
        Ok(match question.wants.is_empty() {
            true => Ok(Approved::without_asking(&self.home)),
            false => Err(question),
        })
    }

    /// The question without any answer from before. `None` if there is nothing
    /// to ask. Data that the user may give later counts too.
    pub fn question(&self, project: &Project) -> io::Result<Option<Question>> {
        let question = question(project, true, false, &|_| true)?;
        Ok((!question.wants.is_empty()).then_some(question))
    }

    pub fn is_approved(&self, project: &Project) -> io::Result<bool> {
        let Some(known) = self.known(project)? else {
            return Ok(false);
        };
        let mut logins = project.used_logins();
        Ok(logins.all(|(_, login)| known.contains(&login.identity())))
    }

    /// The databases that the project may ask, if the user has said yes to it.
    fn known(&self, project: &Project) -> io::Result<Option<BTreeSet<String>>> {
        let code = binding::code(&project.folder)?;
        let Some(known) = self.read(&project.folder)? else {
            return Ok(None);
        };
        let mut lines = known.lines();
        let is_same = code.is_some_and(|code| lines.next() == Some(&code));
        Ok(is_same.then(|| lines.map(str::to_owned).collect()))
    }

    /// The code of the project that was approved in this place.
    pub(crate) fn code(&self, project_folder: &Path) -> io::Result<Option<String>> {
        let known = self.read(project_folder)?;
        Ok(known.and_then(|known| known.lines().next().map(str::to_owned)))
    }

    fn read(&self, project_folder: &Path) -> io::Result<Option<String>> {
        if_exists(fs::read_to_string(self.place(project_folder)?))
    }

    /// What the project asks for with `allow`, the hidden files it reads, and every
    /// place outside of the project where its data is, if the user has not seen that
    /// yet. `check` does not look at it. A yes from before Cakrawala had a sandbox
    /// covers none of it.
    pub fn news(&self, project: &Project, has_sandbox: bool) -> io::Result<News> {
        let known = self.known(project)?.unwrap_or_default();
        let allowed: Vec<Asked> = known
            .iter()
            .filter_map(|line| serde_json::from_str(line.strip_prefix(ALLOWED)?).ok())
            .collect();
        let mut permissions = permissions(project)?;
        permissions.retain(|asked| !allowed.iter().any(|known| known.covers(asked)));
        let mut kinds = project.nodes.iter().map(|node| &node.kind);
        Ok(News {
            permissions,
            sandbox_is_gone: !has_sandbox
                && known.contains(WITH_SANDBOX)
                && kinds.any(|kind| matches!(kind, Kind::Command(_))),
        })
    }

    /// Remembers that the user said yes to a `Question`. Of what is in `news`, that
    /// shows only the data, and only the first time.
    pub fn allow(&self, project: &Project) -> io::Result<Approved> {
        let is_kept = |line: &String| {
            line.starts_with(ALLOWED) || [WITH_SANDBOX, WITHOUT_SANDBOX].contains(&&line[..])
        };
        let kept = match self.known(project)? {
            Some(known) => known.into_iter().filter(is_kept).collect(),
            None => {
                let mut shown = permissions(project)?;
                shown.retain(|asked| matches!(asked.permission, Permission::Data { .. }));
                lines(&shown)?
            }
        };
        self.remember(project, kept)
    }

    /// Remembers that the user said yes, and saw everything the project asks for
    /// with `allow`, and whether there is a sandbox.
    pub fn allow_with(&self, project: &Project, has_sandbox: bool) -> io::Result<Approved> {
        let mut lines = lines(&permissions(project)?)?;
        lines.push(match has_sandbox {
            true => WITH_SANDBOX.to_owned(),
            false => WITHOUT_SANDBOX.to_owned(),
        });
        self.remember(project, lines)
    }

    fn remember(&self, project: &Project, more: Vec<String>) -> io::Result<Approved> {
        let code = binding::settle(&self.home, &project.folder)?;
        let place = self.place(&project.folder)?;
        fs::create_dir_all(place.parent().unwrap_or(&self.home))?;
        // The code comes first, then each database, and then the permissions.
        let databases = project.used_logins().map(|(_, login)| login.identity());
        let lines: Vec<String> = [code].into_iter().chain(databases).chain(more).collect();
        fs::write(place, lines.join("\n"))?;
        Ok(Approved::without_asking(&self.home))
    }

    fn place(&self, project_folder: &Path) -> io::Result<PathBuf> {
        let name = binding::place(project_folder)?;
        Ok(self.home.join("approved").join(name))
    }
}

fn lines(permissions: &[Asked]) -> io::Result<Vec<String>> {
    let line = |asked| Ok(format!("{ALLOWED}{}", serde_json::to_string(asked)?));
    permissions.iter().map(line).collect()
}

/// `is_known` is for a project that the user has agreed to. Nobody asks again where
/// its data is, or what is hidden.
fn question(
    project: &Project,
    gets_data: bool,
    is_known: bool,
    is_asked: &dyn Fn(&Login) -> bool,
) -> io::Result<Question> {
    let mut question = Question {
        wants: Vec::new(),
        runs_programs: false,
        users: BTreeSet::new(),
        hidden: Vec::new(),
    };
    if !is_known {
        question.hidden = permissions(project)?;
        let is_hidden = |asked: &Asked| matches!(asked.permission, Permission::Hidden { .. });
        question.hidden.retain(is_hidden);
    }
    let mut local = gets_data;
    let mut remote = Vec::new();
    for node in &project.nodes {
        let mut want = |what: String, arguments: Vec<String>, settings| {
            question.wants.push(Want {
                node: node.name.clone(),
                is_database: matches!(node.kind, Kind::Remote(_)),
                what,
                arguments,
                settings,
            });
        };
        match &node.kind {
            Kind::Sql { .. } => {}
            Kind::Remote(remote) => {
                local = true;
                // Without a login, it cannot ask anyone.
                if let Ok(login) = project.login(&remote.connection)
                    && is_asked(login)
                {
                    let (brand, server, user) = (login.brand, login.server(), &login.user);
                    want(
                        format!("ask {brand} at {server}, as {user}"),
                        Vec::new(),
                        Vec::new(),
                    );
                    question.users.insert(user.clone());
                }
            }
            Kind::Data(location) if is_remote(location) => remote.push((node, location)),
            // The user chose it.
            Kind::Data(_) if project.given.contains(&node.name) => {}
            Kind::Data(location) => {
                local = true;
                let places = match is_known {
                    true => Vec::new(),
                    false => data_outside(project, location)?,
                };
                for real in places {
                    want(
                        format!("read {}, which is outside the project", real.display()),
                        Vec::new(),
                        Vec::new(),
                    );
                }
            }
            Kind::Command(command) => {
                let mut what = match &command.python {
                    Some(python) => format!("run {}", python.code),
                    None => "run a program".to_owned(),
                };
                if let Some(input) = &command.for_each {
                    let sources = node.inputs.iter().filter(|found| found.name == *input);
                    let folders: Vec<&str> = sources
                        .map(|input| project.data_location(input).unwrap_or(&input.node))
                        .collect();
                    what += &format!(", once for each file in {}", folders.join(" or "));
                }
                if command.python.is_some() {
                    what += ", with packages from the internet";
                }
                let settings = command.settings.iter();
                let settings = settings.filter(|_| command.python.is_none());
                want(
                    what,
                    command.run.clone(),
                    settings
                        .map(|(name, value)| (name.clone(), value.text.clone()))
                        .collect(),
                );
                question.runs_programs = true;
            }
        }
    }
    // Two addresses on the web count too. One of them can lead to a server that
    // only this computer can reach, and DuckDB follows redirects.
    let others = match (local, remote.len()) {
        (true, _) => "files from this computer",
        (false, 2..) => "other data from the web",
        _ => return Ok(question),
    };
    for (node, location) in remote {
        question.wants.push(Want {
            node: node.name.clone(),
            is_database: false,
            what: format!(
                "read {location} together with {others}; that server could find out what is in there"
            ),
            arguments: Vec::new(),
            settings: Vec::new(),
        });
    }
    Ok(question)
}

/// Text from a project as it really is. Characters that a terminal would obey
/// or not show are written out, so a command cannot look like another one.
pub fn visible(text: &str) -> String {
    let mut shown = String::new();
    for c in text.chars() {
        match c {
            '\'' | '"' | '\\' => shown.push(c),
            // Unlike a space, these can hide the rest of a line.
            c if c.is_whitespace() && c != ' ' => shown.extend(c.escape_unicode()),
            c if is_accent(c) => shown.push(c),
            c => shown.extend(c.escape_debug()),
        }
    }
    shown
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
            ("a` `b", r"`a\` \`b`"),
        ] {
            assert_eq!(quoted(argument), expected);
        }
    }
}
