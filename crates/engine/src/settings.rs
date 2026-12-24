//! What a user chose for all projects on this computer. It is in the user's own folder,
//! so that no project can change it.

use std::fs;
use std::io;
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

use toml_edit::{Document, Item};

use crate::complexity::Grade;
use crate::database;
use crate::limits::{Limits, SetBy};
use crate::problem::line_at;

pub const FILE: &str = "settings.toml";

const GRADES: [Grade; 4] = [Grade::Light, Grade::Medium, Grade::Heavy, Grade::Extreme];

/// For `ask_from`, if nothing should ever be asked.
const NEVER: &str = "never";

/// For a limit that should not be there.
const NONE: &str = "none";

/// The file or one run says these.
const LIMITS: [&str; 3] = ["time", "memory", "disk"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Steps this heavy need a yes before they start. Without it, none do.
    pub ask_from: Option<Grade>,
    time: Option<Duration>,
    memory: Option<u64>,
    /// Whether the user decided about the memory, also if it was for no limit.
    says_memory: bool,
    disk: Option<u64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ask_from: Some(Grade::Extreme),
            time: None,
            memory: None,
            says_memory: false,
            disk: None,
        }
    }
}

impl Settings {
    /// `home` is the user's own folder. Without the file, everything is as usual.
    pub fn read(home: &Path) -> Result<Self, String> {
        let file = home.join(FILE);
        let shown = file.display();
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("could not read {shown}: {error}")),
        };
        parse(&text).map_err(|(place, message)| {
            let line = place.map(|place| format!(":{}", line_at(&text, place.start)));
            format!("{shown}{}: {message}", line.unwrap_or_default())
        })
    }

    /// The limits for each step. Those of the computer hold where the user said nothing.
    pub fn limits(&self, computer: Limits) -> Limits {
        let own = Limits::new(SetBy::User, self.time, self.memory, self.disk);
        own.stricter(Limits {
            memory: computer.memory.filter(|_| !self.says_memory),
            ..computer
        })
    }

    /// Changes one limit for this run, such as `time=10min` or `memory=none`.
    pub fn set_limit(&mut self, text: &str) -> Result<(), String> {
        let (name, limit) = text.split_once('=').unwrap_or((text, ""));
        if !LIMITS.contains(&name) || limit.is_empty() {
            return Err(
                "must be `time`, `memory` or `disk` and how much, such as `time=10min`, `memory=4GB` or `disk=none`"
                    .to_owned(),
            );
        }
        if limit == NONE {
            return self.set(name, limit);
        }
        // In a terminal, nobody wants to write a space.
        let end = limit.find(|c: char| !c.is_ascii_digit() && c != '.');
        let (number, unit) = limit.split_at(end.unwrap_or(limit.len()));
        self.set(name, &format!("{number} {}", unit.trim_start()))
            .map_err(|message| format!("`{name}` {message}"))
    }

    /// Nobody is asked about steps up to this grade in this run.
    pub fn allow(&mut self, grade: Grade) {
        let more = GRADES.into_iter().find(|other| *other > grade);
        self.ask_from = self.ask_from.and_then(|from| Some(from.max(more?)));
    }

    /// The error is the end of a sentence that starts with the name.
    fn set(&mut self, name: &str, text: &str) -> Result<(), String> {
        let size = || match text {
            NONE => Ok(None),
            _ => database::limits::size(text).map(Some),
        };
        match name {
            "time" if text == NONE => self.time = None,
            "time" => self.time = Some(database::limits::time(text)?),
            "memory" => {
                self.memory = size()?;
                self.says_memory = true;
            }
            _ => self.disk = size()?,
        }
        Ok(())
    }
}

/// Reads the word for a grade.
pub fn grade(text: &str) -> Option<Grade> {
    GRADES.into_iter().find(|grade| grade.to_string() == text)
}

/// Where a mistake is, and what is wrong there.
type Mistake = (Option<Range<usize>>, String);

fn parse(text: &str) -> Result<Settings, Mistake> {
    let mut settings = Settings::default();
    let document =
        Document::parse(text).map_err(|error| (error.span(), error.message().trim().to_owned()))?;
    let unknown = |key: &str, known: &str| format!("there is no setting `{key}`, only {known}");
    for (key, item) in document.as_table() {
        let mistake = |message: String| (item.span(), message);
        match key {
            "ask_from" => {
                let word = item.as_str().unwrap_or_default();
                settings.ask_from = match word {
                    NEVER => None,
                    word => Some(grade(word).ok_or_else(|| {
                        mistake(
                            "`ask_from` must be \"light\", \"medium\", \"heavy\", \"extreme\" or \"never\""
                                .to_owned(),
                        )
                    })?),
                };
            }
            "limits" => {
                let limits = item.as_table_like().ok_or_else(|| {
                    mistake(
                        "`limits` must look like { time = \"2 h\", memory = \"4 GB\" }".to_owned(),
                    )
                })?;
                for (name, item) in limits.iter() {
                    let mistake = |message: String| (item.span(), message);
                    if !LIMITS.contains(&name) {
                        return Err(mistake(unknown(name, "`time`, `memory` and `disk`")));
                    }
                    let text = Item::as_str(item).ok_or_else(|| {
                        mistake(format!(
                            "`{name}` must be a text in quotes, such as \"2 h\" or \"4 GB\""
                        ))
                    })?;
                    settings
                        .set(name, text)
                        .map_err(|message| mistake(format!("`{name}` {message}")))?;
                }
            }
            _ => return Err(mistake(unknown(key, "`ask_from` and `limits`"))),
        }
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Limit;

    fn read(text: &str) -> Result<Settings, String> {
        let folder = tempfile::tempdir().expect("folder");
        fs::write(folder.path().join(FILE), text).expect("write");
        let read = Settings::read(folder.path());
        read.map_err(|message| message.split_once(FILE).expect("its name").1.to_owned())
    }

    #[test]
    fn a_file_says_what_holds_everywhere() {
        let folder = tempfile::tempdir().expect("folder");
        assert_eq!(Settings::read(folder.path()), Ok(Settings::default()));
        assert_eq!(read("# nothing\n"), Ok(Settings::default()));
        let none = "limits = { time = \"none\", memory = \"none\", disk = \"none\" }";
        let expected = Settings {
            says_memory: true,
            ..Settings::default()
        };
        assert_eq!(read(none), Ok(expected));
        let settings = read("ask_from = \"heavy\"\nlimits = { time = \"2 h\", disk = \"5 GB\" }\n");
        let settings = settings.expect("settings");
        assert_eq!(settings.ask_from, Some(Grade::Heavy));
        let limits = Limits::new(
            SetBy::User,
            Some(Duration::from_secs(7200)),
            None,
            Some(5_000_000_000),
        );
        assert_eq!(settings.limits(Limits::default()), limits);
        assert_eq!(
            read("ask_from = \"never\"").expect("settings").ask_from,
            None
        );
    }

    /// But a project does not make them larger.
    #[test]
    fn what_the_user_says_about_memory_wins_over_the_computer() {
        let limit = |most, set_by| Some(Limit { most, set_by });
        let computer = Limits {
            memory: limit(8_000_000_000, SetBy::Computer),
            room: limit(5_000_000_000, SetBy::Computer),
            ..Limits::default()
        };
        for (text, expected) in [
            ("", computer.memory),
            ("limits = { time = \"1 h\" }", computer.memory),
            (
                "limits = { memory = \"9 GB\" }",
                limit(9_000_000_000, SetBy::User),
            ),
        ] {
            let limits = read(text).expect("settings").limits(computer);
            assert_eq!((limits.memory, limits.room), (expected, computer.room));
        }
        let mut settings = Settings::default();
        settings.set_limit("memory=none").expect("a limit");
        assert_eq!(settings.limits(computer).memory, None);
        let project = Limits::new(SetBy::Project, None, Some(9_000_000_000), None);
        let limits = project.stricter(Settings::default().limits(computer));
        assert_eq!(limits.memory, computer.memory);
    }

    /// Nothing runs with a mistake in there, because a limit could be missing.
    #[test]
    fn a_mistake_is_told_with_its_line() {
        for (text, expected) in [
            ("\nask_from = \"huge\"", ":2: `ask_from` must be"),
            ("ask_from = 1", ":1: `ask_from` must be"),
            ("ask = \"heavy\"", ":1: there is no setting `ask`"),
            ("limits = \"2 h\"", ":1: `limits` must look like"),
            (
                "[limits]\nspace = \"1 GB\"",
                ":2: there is no setting `space`",
            ),
            ("[limits]\ntime = 5", ":2: `time` must be a text"),
            (
                "[limits]\ntime = \"5\"",
                ":2: `time` must be a whole number",
            ),
            (
                "[limits]\nmemory = \"0 GB\"",
                ":2: `memory` must be more than 0",
            ),
            ("a = = 1", ":1: "),
        ] {
            let message = read(text).expect_err(text);
            assert!(message.starts_with(expected), "{text}: {message}");
        }
    }

    #[test]
    fn one_run_can_have_other_limits() {
        let mut settings =
            read("limits = { time = \"1 h\", memory = \"4 GB\" }").expect("settings");
        for text in ["time=10min", "memory=none", "disk=1.5GB"] {
            settings.set_limit(text).expect(text);
        }
        let time = Some(Duration::from_secs(600));
        let limits = Limits::new(SetBy::User, time, None, Some(1_500_000_000));
        assert_eq!(settings.limits(Limits::default()), limits);
        for (text, expected) in [
            ("time", "must be `time`"),
            ("time=", "must be `time`"),
            ("read=1GB", "must be `time`"),
            ("time=10", "`time` must be a whole number"),
            ("time=0s", "`time` must be more than 0"),
            ("memory=4", "`memory` must be a number and a unit"),
        ] {
            let message = settings.set_limit(text).expect_err(text);
            assert!(message.starts_with(expected), "{text}: {message}");
        }
    }

    #[test]
    fn a_yes_is_for_everything_up_to_a_grade() {
        for (from, allowed, expected) in [
            (Some(Grade::Extreme), Grade::Extreme, None),
            (Some(Grade::Extreme), Grade::Heavy, Some(Grade::Extreme)),
            (Some(Grade::Medium), Grade::Medium, Some(Grade::Heavy)),
            (None, Grade::Light, None),
        ] {
            let mut settings = Settings {
                ask_from: from,
                ..Settings::default()
            };
            settings.allow(allowed);
            assert_eq!(settings.ask_from, expected);
        }
    }
}
