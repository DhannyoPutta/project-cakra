//! What a user chose for all projects on this computer. It is in the user's own folder,
//! so that no project can change it.

use std::fs;
use std::io;
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

use toml_edit::{Document, DocumentMut, Item, Value};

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
    /// Whether an app that shows the board has a terminal. A page in a browser never looks here.
    pub terminal: bool,
}

/// What somebody chose in an app. What is missing stays as it is, and `Some(None)` is as usual.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub ask_from: Option<String>,
    pub time: Option<Option<String>>,
    pub memory: Option<Option<String>>,
    pub disk: Option<Option<String>>,
    pub terminal: Option<bool>,
}

/// What the file says, in its own words. Nothing for a limit is as usual.
#[derive(Debug, PartialEq, Eq)]
pub struct Words {
    pub ask_from: String,
    pub time: Option<String>,
    pub memory: Option<String>,
    pub disk: Option<String>,
    pub terminal: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ask_from: Some(Grade::Extreme),
            time: None,
            memory: None,
            says_memory: false,
            disk: None,
            terminal: false,
        }
    }
}

impl Settings {
    /// `home` is the user's own folder. Without the file, everything is as usual.
    pub fn read(home: &Path) -> Result<Self, String> {
        check(home, &text_of(home)?)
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

/// The text of the file, or nothing if there is none.
pub fn text_of(home: &Path) -> Result<String, String> {
    let file = home.join(FILE);
    match fs::read_to_string(&file) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("could not read {}: {error}", file.display())),
    }
}

/// Reads the text of the file in `home`. A mistake is told with its place.
fn check(home: &Path, text: &str) -> Result<Settings, String> {
    parse(text).map_err(|(place, message)| {
        let shown = home.join(FILE);
        let line = place.map(|place| format!(":{}", line_at(text, place.start)));
        format!("{}{}: {message}", shown.display(), line.unwrap_or_default())
    })
}

/// What the text of the file says. A text with a mistake is refused.
pub fn words(home: &Path, text: &str) -> Result<Words, String> {
    let settings = check(home, text)?;
    let document: DocumentMut = text.parse().unwrap_or_default();
    let limits = document.get("limits").and_then(Item::as_table_like);
    let limit = |name| Some(limits?.get(name)?.as_str()?.to_owned());
    Ok(Words {
        ask_from: settings
            .ask_from
            .map_or_else(|| NEVER.to_owned(), |grade| grade.to_string()),
        time: limit("time"),
        memory: limit("memory"),
        disk: limit("disk"),
        terminal: settings.terminal,
    })
}

/// The text of the file after a change. Everything else in it stays, also what the user noted
/// beside it. A text with a mistake is not touched.
pub fn changed(home: &Path, text: &str, change: &Change) -> Result<String, String> {
    check(home, text)?;
    let mut text = text.to_owned();
    let limits = [
        ("time", &change.time),
        ("memory", &change.memory),
        ("disk", &change.disk),
    ];
    for (name, limit) in limits {
        if *limit == Some(None) {
            text = without(&text, name);
        }
    }
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| error.message().to_owned())?;
    if let Some(word) = &change.ask_from {
        put(document.as_table_mut(), "ask_from", word.as_str().into());
    }
    if let Some(is_on) = change.terminal {
        put(document.as_table_mut(), "terminal", is_on.into());
    }
    for (name, limit) in limits {
        let Some(Some(limit)) = limit else { continue };
        if document.get("limits").is_none() {
            document["limits"] = Item::Value(Value::InlineTable(toml_edit::InlineTable::new()));
        }
        if let Some(all) = document.get_mut("limits").and_then(Item::as_table_like_mut) {
            put(all, name, limit.as_str().into());
        }
    }
    let new = document.to_string();
    // A wrong word would stop every run until somebody repairs the file.
    parse(&new).map_err(|(_, message)| message)?;
    Ok(new)
}

/// The text without this limit. What the user wrote above and beside it stays, which it would
/// not if the entry itself were removed.
fn without(text: &str, limit: &str) -> String {
    let Ok(document) = Document::parse(text) else {
        return text.to_owned();
    };
    let limits = document.get("limits");
    let entry = limits.and_then(|limits| limits.get(limit));
    let (Some(limits), Some(entry)) = (limits, entry) else {
        return text.to_owned();
    };
    // Without a line of its own there are no notes beside it, only others that stay.
    let item = match limits.as_inline_table() {
        Some(all) if all.len() > 1 => {
            let mut document = document.into_mut();
            if let Some(all) = document["limits"].as_inline_table_mut() {
                all.remove(limit);
            }
            return document.to_string();
        }
        Some(_) => limits,
        None => entry,
    };
    let Some(place) = item.span() else {
        return text.to_owned();
    };
    let start = text[..place.start].rfind('\n').map_or(0, |end| end + 1);
    let rest = text[place.end..].trim_start_matches([' ', '\t']);
    let rest = match rest.starts_with('#') {
        true => rest,
        false => rest.trim_start_matches('\r').trim_start_matches('\n'),
    };
    format!("{}{rest}", &text[..start])
}

/// What stands beside the old value stays.
fn put(table: &mut dyn toml_edit::TableLike, name: &str, mut value: Value) {
    if let Some(old) = table.get(name).and_then(Item::as_value) {
        *value.decor_mut() = old.decor().clone();
    }
    match table.get_mut(name) {
        Some(item) => *item = Item::Value(value),
        None => {
            table.insert(name, Item::Value(value));
        }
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
            "terminal" => {
                settings.terminal = item
                    .as_bool()
                    .ok_or_else(|| mistake("`terminal` must be true or false".to_owned()))?;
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
            _ => return Err(mistake(unknown(key, "`ask_from`, `limits` and `terminal`"))),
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
            ("terminal = \"yes\"", ":1: `terminal` must be true or false"),
            ("a = = 1", ":1: "),
        ] {
            let message = read(text).expect_err(text);
            assert!(message.starts_with(expected), "{text}: {message}");
        }
    }

    fn change(text: &str, change: &Change) -> Result<String, String> {
        changed(Path::new("home"), text, change)
    }

    fn limit(text: &str) -> Option<Option<String>> {
        Some(Some(text.to_owned()))
    }

    /// An app changes the same file that the user writes by hand.
    #[test]
    fn a_change_keeps_everything_else_in_the_file() {
        let more = Change {
            ask_from: Some("heavy".to_owned()),
            time: limit("2 h"),
            terminal: Some(true),
            ..Change::default()
        };
        assert_eq!(
            change("", &more).expect("a text"),
            "ask_from = \"heavy\"\nterminal = true\nlimits = { time = \"2 h\" }\n"
        );
        let own = "# mine\nask_from = \"light\" # careful\n\n[limits]\n# at night\ntime = \"1 h\"\ndisk = \"5 GB\"\n";
        assert_eq!(change(own, &Change::default()).as_deref(), Ok(own));
        assert_eq!(
            change(own, &more).expect("a text"),
            "# mine\nask_from = \"heavy\" # careful\nterminal = true\n\n[limits]\n# at night\ntime = \"2 h\"\ndisk = \"5 GB\"\n"
        );
        let less = Change {
            time: Some(None),
            disk: Some(None),
            ..Change::default()
        };
        let text = "ask_from = \"light\"\nlimits = { time = \"1 h\", disk = \"5 GB\" }\n";
        assert_eq!(change(text, &less).as_deref(), Ok("ask_from = \"light\"\n"));
        assert_eq!(change("", &less).as_deref(), Ok(""));
    }

    /// The file is the user's, and only the app would know why a remark is gone.
    #[test]
    fn a_limit_that_goes_away_leaves_the_notes_around_it() {
        let time = Change {
            time: Some(None),
            ..Change::default()
        };
        for (text, expected) in [
            (
                "# mine\n[limits]\n# at night\ntime = \"2 h\" # because of taxi\ndisk = \"5 GB\"\n",
                "# mine\n[limits]\n# at night\n# because of taxi\ndisk = \"5 GB\"\n",
            ),
            (
                "# mine\n[limits] # all\n# at night\n  time = \"2 h\"\n",
                "# mine\n[limits] # all\n# at night\n",
            ),
            (
                "# mine\nlimits = { time = \"2 h\" } # few\nterminal = true\n",
                "# mine\n# few\nterminal = true\n",
            ),
            (
                "limits = { time = \"2 h\", disk = \"5 GB\" } # few\n",
                "limits = { disk = \"5 GB\" } # few\n",
            ),
            (
                "# one\nlimits.time = \"2 h\" # two\nlimits.disk = \"5 GB\"",
                "# one\n# two\nlimits.disk = \"5 GB\"\n",
            ),
            ("[limits]\r\ntime = '2 h'\r\n", "[limits]\n"),
        ] {
            let new = change(text, &time).expect(text);
            assert_eq!(new, expected);
            let again = Change {
                time: limit("3 h"),
                ..Change::default()
            };
            let again = change(&new, &again).expect(&new);
            assert!(again.contains("3 h"), "{again}");
            assert_eq!(again.matches('#').count(), text.matches('#').count());
        }
    }

    #[test]
    fn a_wrong_change_and_a_file_with_a_mistake_are_refused() {
        let time = |text: &str| Change {
            time: limit(text),
            ..Change::default()
        };
        for text in ["", "0 h", "2", "2 h\" }\nterminal = true #"] {
            let message = change("", &time(text)).expect_err(text);
            assert!(message.starts_with("`time` "), "{text}: {message}");
        }
        let ask = Change {
            ask_from: Some("sometimes".to_owned()),
            ..Change::default()
        };
        assert!(change("", &ask).is_err());
        let message = change("ask = 1", &time("2 h")).expect_err("a mistake");
        assert!(message.contains(":1: there is no setting"), "{message}");
    }

    #[test]
    fn the_file_is_told_in_its_own_words() {
        let words = |text| words(Path::new("home"), text);
        let usual = Words {
            ask_from: "extreme".to_owned(),
            time: None,
            memory: None,
            disk: None,
            terminal: false,
        };
        assert_eq!(words(""), Ok(usual));
        let own =
            "ask_from = \"never\"\nterminal = true\n[limits]\ntime = \"90 min\"\nmemory = \"none\"";
        let expected = Words {
            ask_from: "never".to_owned(),
            time: Some("90 min".to_owned()),
            memory: Some("none".to_owned()),
            disk: None,
            terminal: true,
        };
        assert_eq!(words(own), Ok(expected));
        assert!(words("limits = 1").is_err());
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
