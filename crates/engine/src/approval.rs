//! Asks the user once before a project may reach outside its folder (D10).

use std::collections::BTreeSet;
use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::database::Login;
use crate::files;
use crate::project::{Kind, Project};
use crate::recipe::is_remote;
use crate::store::Store;

/// Proof that the user allowed a project to do what it wants. Looking at the
/// data of a project needs it, because even that can run code: `uv` builds
/// packages, and those can come with the project.
#[derive(Debug)]
pub struct Approved(());

impl Approved {
    /// For callers that know the project themselves, such as tests.
    pub fn without_asking() -> Self {
        Self(())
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
    folder: PathBuf,
}

/// The name of the file in `.cakrawala` with a random code. Another project that
/// later sits in the same place does not have that code.
const CODE: &str = "id";

impl Approvals {
    /// `home` is a folder that belongs to the user.
    pub fn new(home: &Path) -> Self {
        Self {
            folder: home.join("approved"),
        }
    }

    /// Whether the project may run. If the user was not asked yet, returns the
    /// question.
    pub fn check(&self, project: &Project) -> io::Result<Result<Approved, Question>> {
        let known = self.known(project)?;
        let is_new = |login: &Login| !known.iter().flatten().any(|it| *it == login.identity());
        let mut question = question(project, !project.given.is_empty(), &is_new);
        if known.is_some() {
            // Only a database can still be asked about.
            question.wants.retain(|want| want.is_database);
            question.runs_programs = false;
        }
        Ok(match question.wants.is_empty() {
            true => Ok(Approved(())),
            false => Err(question),
        })
    }

    /// The question without any answer from before. `None` if there is nothing
    /// to ask. Data that the user may give later counts too.
    pub fn question(&self, project: &Project) -> Option<Question> {
        let question = question(project, true, &|_| true);
        (!question.wants.is_empty()).then_some(question)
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
        let code = Store::new(&project.folder).read_small(CODE)?;
        let known = match fs::read_to_string(self.place(project)?) {
            Ok(known) => known,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut lines = known.lines();
        let is_same = code.is_some_and(|code| !code.is_empty() && lines.next() == Some(&code));
        Ok(is_same.then(|| lines.map(str::to_owned).collect()))
    }

    /// Remembers that the user said yes.
    pub fn allow(&self, project: &Project) -> io::Result<Approved> {
        let code = new_code();
        Store::new(&project.folder).write_small(CODE, &code)?;
        fs::create_dir_all(&self.folder)?;
        // The code comes first, and then each database.
        let databases = project.used_logins().map(|(_, login)| login.identity());
        let lines: Vec<String> = [code].into_iter().chain(databases).collect();
        fs::write(self.place(project)?, lines.join("\n"))?;
        Ok(Approved(()))
    }

    fn place(&self, project: &Project) -> io::Result<PathBuf> {
        let folder = project.folder.canonicalize()?;
        let name = blake3::hash(folder.as_os_str().as_encoded_bytes());
        Ok(self.folder.join(name.to_string()))
    }
}

/// It only has to differ from every other code. The project was finished before
/// we made it, so it cannot know it.
fn new_code() -> String {
    let mut hasher = blake3::Hasher::new();
    for _ in 0..4 {
        let random = RandomState::new().build_hasher().finish();
        hasher.update(&random.to_le_bytes());
    }
    hasher.update(format!("{:?} {}", SystemTime::now(), std::process::id()).as_bytes());
    hasher.finalize().to_string()
}

fn question(project: &Project, gets_data: bool, is_asked: &dyn Fn(&Login) -> bool) -> Question {
    let mut question = Question {
        wants: Vec::new(),
        runs_programs: false,
        users: BTreeSet::new(),
    };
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
                let path = project.data_folder.join(location);
                // What cannot be listed here cannot be read later either.
                if let Ok(Some(real)) = files::outside(&path, &project.data_folder) {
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
        _ => return question,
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
    question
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
