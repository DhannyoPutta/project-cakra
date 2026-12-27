//! What a step can be given besides its data, so that somebody can try other values without
//! touching the code: the parameters of `run`, the options of a script with `argparse`, and
//! the options in a command line. All of it is only read, and nothing runs for it.
//!
//! What a program names up front is meant to be changed. A number somewhere inside the code
//! is not, so nothing here looks for one.

mod options;
mod python;

use std::collections::HashMap;
use std::path::Path;

use crate::command::{Command, Part, Setting, is_valid_name, parts};
use crate::guess::MOST_TOGETHER;
use crate::project::{Kind, Node, Project};
use crate::scout::Scout;
use crate::shown;

/// Nobody finds anything among more of them.
const MOST: usize = 100;

/// One value that a step takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Knob {
    /// As the code or the command line calls it, such as `days` or `--days`.
    pub name: String,
    pub takes: Takes,
    /// What the step gets now, as plain text. Nothing if only the code knows it, or if it
    /// gets nothing.
    pub value: Option<String>,
    /// The same if the project file says nothing about it.
    pub usual: Option<String>,
    /// Whether the project file says something about it.
    pub is_set: bool,
    /// Whether the step also works if the project file says nothing.
    pub can_go_back: bool,
    /// Whether this is a setting that the code says nothing about, so that only the project
    /// file has its name.
    pub is_extra: bool,
    pub(crate) at: At,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Takes {
    Whole,
    Number,
    /// `true` or `false`.
    Switch,
    Text,
    OneOf(Vec<String>),
}

/// Where the project file has it, or would have it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum At {
    /// In `settings`. For each text of a choice, `kinds` has the kind of the value. For a
    /// setting that the code does not name, it has the kind that is there now.
    Setting { kinds: Vec<&'static str> },
    /// In the command line. `is_script` is whether `argparse` reads it.
    Words { words: Words, is_script: bool },
}

/// An option in a command line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Words {
    /// The word at this place is its value.
    Next(usize),
    /// The word at this place is the option, `=` and its value.
    Whole(usize),
    /// It is not there yet.
    New,
    /// Something that is there or not. The word for on, and the one for off if there is one.
    /// If one of them is there, where.
    Flag {
        on: String,
        off: Option<String>,
        is_at: Option<usize>,
    },
}

/// What the code says about one, before anybody looks into the project file.
#[derive(Debug, Clone, PartialEq)]
struct Declared {
    name: String,
    takes: Takes,
    /// The kind of each text of a choice, or nothing.
    kinds: Vec<&'static str>,
    usual: Option<String>,
    can_go_back: bool,
}

/// All that a step takes, in the order of the code.
pub fn of(project: &Project, node: &Node) -> Vec<Knob> {
    Finder::default().of(project, node)
}

/// The same for several steps. Each file is read once, and together not more than anybody
/// writes by hand.
#[derive(Default)]
pub struct Finder {
    parameters: HashMap<String, Vec<Declared>>,
    scripts: HashMap<String, Option<python::Script>>,
    /// The bytes of all that was read.
    read: usize,
}

impl Finder {
    pub fn of(&mut self, project: &Project, node: &Node) -> Vec<Knob> {
        self.find(&project.folder, &project.scout, node)
    }

    pub(crate) fn find(&mut self, folder: &Path, scout: &Scout, node: &Node) -> Vec<Knob> {
        let Kind::Command(command) = &node.kind else {
            return Vec::new();
        };
        let mut knobs = match &command.python {
            Some(code) => of_function(node, command, self.parameters(folder, scout, &code.code)),
            None => options::find(command, |name| self.script(folder, scout, name)),
        };
        knobs.truncate(MOST);
        knobs
    }

    fn text(&mut self, folder: &Path, scout: &Scout, path: &str) -> Option<String> {
        if self.read > MOST_TOGETHER {
            return None;
        }
        let text = shown::text(folder, scout, path)?;
        self.read += text.len();
        Some(text)
    }

    fn parameters(&mut self, folder: &Path, scout: &Scout, path: &str) -> Vec<Declared> {
        if let Some(known) = self.parameters.get(path) {
            return known.clone();
        }
        let text = self.text(folder, scout, path);
        let found = text.and_then(python::parameters).unwrap_or_default();
        self.parameters.insert(path.to_owned(), found.clone());
        found
    }

    fn script(&mut self, folder: &Path, scout: &Scout, path: &str) -> Option<python::Script> {
        if let Some(known) = self.scripts.get(path) {
            return known.clone();
        }
        let found = self.text(folder, scout, path).and_then(python::options);
        self.scripts.insert(path.to_owned(), found.clone());
        found
    }
}

fn of_function(node: &Node, command: &Command, declared: Vec<Declared>) -> Vec<Knob> {
    let is_wired = |name: &str| {
        let mut inputs = node.inputs.iter();
        inputs.any(|input| input.name == name) || command.gives.contains_key(name)
    };
    let mut left = command.settings.clone();
    // The project file cannot have a setting with another kind of name.
    let is_ours = |one: &Declared| is_valid_name(&one.name) && !is_wired(&one.name);
    let declared = declared.into_iter().filter(is_ours);
    let mut knobs: Vec<Knob> = declared
        .map(|one| {
            let set = left.remove(&one.name).map(|setting| setting.text);
            Knob {
                is_set: set.is_some(),
                value: set.or_else(|| one.usual.clone()),
                name: one.name,
                takes: one.takes,
                usual: one.usual,
                can_go_back: one.can_go_back,
                is_extra: false,
                at: At::Setting { kinds: one.kinds },
            }
        })
        .collect();
    knobs.extend(
        left.iter()
            .map(|(name, setting)| typed(name, setting, None)),
    );
    knobs
}

/// A setting in the project file. `declared` is the option that gets it, if that is known.
fn typed(name: &str, setting: &Setting, declared: Option<&Declared>) -> Knob {
    let takes = declared.map(|one| one.takes.clone());
    Knob {
        name: name.to_owned(),
        takes: takes.unwrap_or(match setting.kind {
            "integer" | "float" => Takes::Number,
            "boolean" => Takes::Switch,
            _ => Takes::Text,
        }),
        value: Some(setting.text.clone()),
        usual: None,
        is_set: true,
        // The code asks for it, or the command line names it.
        can_go_back: false,
        is_extra: declared.is_none(),
        at: At::Setting {
            kinds: match declared {
                Some(_) => Vec::new(),
                None => vec![setting.kind],
            },
        },
    }
}

/// The text of a word in a command line, if it has no result and no setting in it.
fn plain(word: &str) -> Option<String> {
    let mut text = String::new();
    for part in parts(word) {
        match part {
            Part::Text(part) => text.push_str(part),
            Part::Mention(_) => return None,
        }
    }
    Some(text)
}

impl Knob {
    /// The value as it should be written, or why it does not fit. Nothing if the project file
    /// does not have to say anything.
    pub(crate) fn fitting(&self, value: Option<&str>) -> Result<Option<String>, String> {
        let name = &self.name;
        let needed = || format!("`{name}` needs a value, because the code gives it none");
        let Some(value) = value else {
            return match self.can_go_back {
                true => Ok(None),
                false => Err(needed()),
            };
        };
        let example = |usual: &str| {
            let value = self.usual.as_deref().or(self.value.as_deref());
            value
                .filter(|value| !value.is_empty())
                .unwrap_or(usual)
                .to_owned()
        };
        let trimmed = value.trim();
        let number = || {
            trimmed
                .parse::<f64>()
                .ok()
                .filter(|number| number.is_finite())
        };
        let is_in_line = matches!(self.at, At::Words { .. });
        let is_open = matches!(
            self.at,
            At::Words {
                words: Words::Whole(_),
                is_script: false
            }
        );
        let value = match &self.takes {
            Takes::Whole => match trimmed.parse::<i64>() {
                Ok(number) => number.to_string(),
                Err(_) => {
                    return Err(format!(
                        "`{name}` is a whole number, such as {}",
                        example("7")
                    ));
                }
            },
            Takes::Number => match number() {
                // As typed, because somebody may want to see `0.50`.
                Some(_) if is_in_line || is_plain_number(trimmed) => trimmed.to_owned(),
                Some(number) => format!("{number:?}"),
                // Nobody knows what the program takes. It is still found after that.
                None if is_open && !trimmed.is_empty() => trimmed.to_owned(),
                None => return Err(format!("`{name}` is a number, such as {}", example("0.5"))),
            },
            Takes::Switch if matches!(trimmed, "true" | "false") => trimmed.to_owned(),
            Takes::Switch => return Err(format!("`{name}` is on or off")),
            Takes::OneOf(all) if all.iter().any(|one| one == value) => value.to_owned(),
            Takes::OneOf(all) => return Err(format!("`{name}` is one of: {}", all.join(", "))),
            Takes::Text => value.to_owned(),
        };
        let is_usual = self.usual.as_ref().is_some_and(|usual| match &self.takes {
            Takes::Whole | Takes::Number => usual.parse::<f64>().ok() == value.parse().ok(),
            _ => *usual == value,
        });
        Ok((!is_usual || !self.can_go_back).then_some(value))
    }
}

/// Whether the project file can have it like that, which needs a number on both sides of a
/// point.
fn is_plain_number(text: &str) -> bool {
    use toml_edit::Value;
    matches!(text.parse(), Ok(Value::Integer(_) | Value::Float(_)))
}
