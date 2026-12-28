//! What a step that runs a command takes and gives, and how its arguments name
//! those things.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::allow::Allow;

/// The name of a result when a step gives only one and does not name it.
pub const OUTPUT: &str = "output";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The program and its arguments, as written. Empty for a Python step.
    pub run: Vec<String>,
    /// The file, if this is a Python step. It gets everything by name.
    pub python: Option<Python>,
    /// Values typed into the project file, by name.
    pub settings: BTreeMap<String, Setting>,
    /// What one run gives.
    pub gives: BTreeMap<String, Type>,
    /// Their names in the order of the project file, for whoever shows them.
    pub order: Vec<String>,
    /// The input that is a folder, if the step runs once for each file in it.
    pub for_each: Option<String>,
    /// How many files to work on at the same time then, if the user chose.
    pub at_once: Option<usize>,
    /// Files and folders in the project that it reads without naming them.
    pub uses: Vec<String>,
    /// What it may do on top of that.
    pub allow: Allow,
    /// False for a step that has to run every time, such as a download.
    pub reuse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Python {
    /// A file with a function called `run`.
    pub code: String,
    /// The group in `pyproject.toml` with the extra packages it needs.
    pub packages: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    /// As typed, because `1e-5` and `0.00001` differ to some programs.
    pub text: String,
    /// `text`, `integer`, `float` or `boolean`. Only Python can tell them apart.
    pub kind: &'static str,
}

impl Command {
    /// What to call it in messages.
    pub fn name(&self) -> &str {
        match &self.python {
            Some(python) => &python.code,
            None => &self.run[0],
        }
    }

    /// What the next steps get. The results of many runs are put together.
    pub fn outputs(&self) -> BTreeMap<String, Type> {
        let together = |kind: &Type| match kind {
            _ if self.for_each.is_none() => kind.clone(),
            Type::Folder => Type::Folder,
            Type::Value => Type::Table,
            kind if kind.is_table() => Type::Table,
            _ => Type::Folder,
        };
        let gives = self.gives.iter();
        gives
            .map(|(name, kind)| (name.clone(), together(kind)))
            .collect()
    }

    /// Every `{name}` in the arguments.
    pub fn mentions(&self) -> impl Iterator<Item = Mention<'_>> {
        self.run
            .iter()
            .flat_map(|argument| parts(argument))
            .filter_map(|part| match part {
                Part::Mention(mention) => Some(mention),
                Part::Text(_) => None,
            })
    }

    pub fn is_mentioned(&self, name: &str) -> bool {
        self.python.is_some() || self.mentions().any(|mention| mention.name == name)
    }

    /// The formats in which this input is needed. `None` is the usual one.
    pub fn formats(&self, input: &str) -> Vec<Option<&str>> {
        if self.python.is_some() {
            // CSV has no types, and Python would guess them again.
            return vec![Some("parquet")];
        }
        let mentions = self.mentions().filter(|mention| mention.name == input);
        let formats: Vec<_> = mentions.map(|mention| mention.format).collect();
        match formats[..] {
            [] => vec![None],
            _ => formats,
        }
    }

    /// The arguments with the settings filled in, and the rest as written.
    pub fn with_settings(&self) -> impl Iterator<Item = String> {
        self.run.iter().map(|argument| {
            let mut filled = String::new();
            for part in parts(argument) {
                match part {
                    Part::Text(text) => filled.push_str(text),
                    Part::Mention(Mention { name, .. }) => match self.settings.get(name) {
                        Some(value) => filled.push_str(&value.text),
                        None => filled.push_str(&format!("{{{name}}}")),
                    },
                }
            }
            filled
        })
    }

    /// Whether DuckDB has to write this input out in another format first.
    pub fn converts(&self, input: &str, kind: &Type) -> bool {
        let is_other = |format: Option<&str>| *kind != Type::File(table_format(format).to_owned());
        kind.is_table() && self.formats(input).into_iter().any(is_other)
    }
}

/// Files with these endings are tables.
pub const TABLE_FORMATS: &[&str] = &["csv", "parquet"];

/// The format in which a program gets a table.
pub fn table_format(asked: Option<&str>) -> &str {
    asked.unwrap_or("csv")
}

/// Endings that come after the real one, as in `a.csv.gz`.
const COMPRESSED: &[&str] = &["gz", "bz2", "xz", "zst"];

/// What travels along a wire.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Type {
    /// The result of a SQL step, kept as a DuckDB file.
    Table,
    Folder,
    /// One line of text. `{name}` becomes the text itself, not a path to it.
    Value,
    /// The word `yes` or `no`. It travels along no wire, but decides which steps
    /// run.
    Choice,
    /// A file with this ending, without the first dot. Empty if it has none.
    File(String),
}

impl Type {
    pub fn is_table(&self) -> bool {
        match self {
            Self::Table => true,
            Self::File(ending) => TABLE_FORMATS.contains(&&ending[..]),
            Self::Folder | Self::Value | Self::Choice => false,
        }
    }

    /// `name` with the ending that programs expect.
    pub fn file_name(&self, name: &str) -> String {
        match self {
            Self::Table | Self::Folder => name.to_owned(),
            Self::Value | Self::Choice => format!("{name}.txt"),
            Self::File(ending) if ending.is_empty() => name.to_owned(),
            Self::File(ending) => format!("{name}.{ending}"),
        }
    }

    /// The name for a result made from the file `name`: the same, but with this
    /// ending. `a.jpg` gives `a.png`, and `b.fastq.gz` gives `b.bam`.
    pub fn renamed(&self, name: &str) -> String {
        let own = self.file_name("");
        if !own.is_empty() && name.ends_with(&own) {
            return name.to_owned();
        }
        let strip = |name: &str| {
            let start = name.rfind('/').map_or(0, |slash| slash + 1);
            match name[start..].rfind('.') {
                Some(dot) if dot > 0 => (
                    name[..start + dot].to_owned(),
                    name[start + dot + 1..].to_owned(),
                ),
                _ => (name.to_owned(), String::new()),
            }
        };
        let (mut stem, ending) = strip(name);
        if COMPRESSED.contains(&&ending[..]) {
            stem = strip(&stem).0;
        }
        self.file_name(&stem)
    }

    /// For messages, such as "a folder".
    pub fn describe(&self) -> String {
        match self {
            Self::Table => "a table".to_owned(),
            Self::Folder => "a folder".to_owned(),
            Self::Value => "a value".to_owned(),
            Self::Choice => "a choice".to_owned(),
            Self::File(ending) if ending.is_empty() => "a file".to_owned(),
            Self::File(ending) => format!("a `{ending}` file"),
        }
    }
}

impl From<Type> for String {
    fn from(kind: Type) -> Self {
        match kind {
            Type::Table => "table".to_owned(),
            Type::Folder => "folder".to_owned(),
            Type::Value => "value".to_owned(),
            Type::Choice => "choice".to_owned(),
            Type::File(ending) => ending,
        }
    }
}

impl TryFrom<String> for Type {
    type Error = String;

    /// An ending becomes part of a path, so nothing else may get through.
    fn try_from(text: String) -> Result<Self, String> {
        match &text[..] {
            "table" => Ok(Self::Table),
            "folder" => Ok(Self::Folder),
            "value" => Ok(Self::Value),
            "choice" => Ok(Self::Choice),
            "" => Ok(Self::File(text)),
            _ if text.split('.').all(is_ending) => Ok(Self::File(text)),
            _ => Err(format!(
                "`{text}` is not a type: use `folder`, `value`, `choice`, or a file ending in lowercase, such as `csv` or `fastq.gz`"
            )),
        }
    }
}

fn is_ending(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// Names become table names in SQL and variable names in Python.
pub fn is_valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A piece of an argument.
#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Text(&'a str),
    Mention(Mention<'a>),
}

/// `{name}`, or `{name.parquet}` to ask for a table in that format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mention<'a> {
    pub name: &'a str,
    pub format: Option<&'a str>,
}

/// Splits an argument into plain text and mentions. Braces around anything but
/// a name stay as they are, so `awk '{print $1}'` and JSON need no care.
pub fn parts(argument: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let mut text_start = 0;
    let mut position = 0;
    while let Some(found) = argument[position..].find('{') {
        let start = position + found;
        // `{{name}}` stands for the text `{name}`.
        if let Some((_, length)) = mention(&argument[start + 1..])
            && argument[start + 1 + length..].starts_with('}')
        {
            parts.push(Part::Text(&argument[text_start..start]));
            parts.push(Part::Text(&argument[start + 1..start + 1 + length]));
            position = start + length + 2;
            text_start = position;
        } else if let Some((mention, length)) = mention(&argument[start..]) {
            parts.push(Part::Text(&argument[text_start..start]));
            parts.push(Part::Mention(mention));
            position = start + length;
            text_start = position;
        } else {
            position = start + 1;
        }
    }
    parts.push(Part::Text(&argument[text_start..]));
    parts.retain(|part| *part != Part::Text(""));
    parts
}

/// A text as an argument, so that `parts` gives it back and takes nothing in it for a mention.
pub(crate) fn escaped(text: &str) -> String {
    let mut argument = String::new();
    let mut left = text;
    while let Some(start) = left.find('{') {
        let length = mention(&left[start..]).map(|(_, length)| length);
        let end = start + length.unwrap_or(1);
        argument += &left[..start];
        match length {
            Some(_) => argument += &format!("{{{}}}", &left[start..end]),
            None => argument.push('{'),
        }
        left = &left[end..];
    }
    argument + left
}

/// The mention at the start of `text`, and its length with the braces.
fn mention(text: &str) -> Option<(Mention<'_>, usize)> {
    let inside = text.strip_prefix('{')?;
    let end = inside.find('}')?;
    let (name, format) = match inside[..end].split_once('.') {
        Some((name, format)) => (name, Some(format)),
        None => (&inside[..end], None),
    };
    let valid = is_valid_name(name) && format.is_none_or(is_ending);
    valid.then_some((Mention { name, format }, end + 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mentions as `<name>` or `<name:format>`, the rest as it is.
    fn show(argument: &str) -> String {
        let show = |part: Part<'_>| match part {
            Part::Text(text) => text.to_owned(),
            Part::Mention(Mention { name, format: None }) => format!("<{name}>"),
            Part::Mention(Mention {
                name,
                format: Some(format),
            }) => format!("<{name}:{format}>"),
        };
        parts(argument).into_iter().map(show).collect()
    }

    #[test]
    fn a_text_with_braces_stays_as_it_is() {
        let all = [
            "x",
            "",
            "{",
            "{a}",
            "{{a}}",
            "{{{a}}}",
            "{a.csv}{b}",
            "{print $1}",
            "{{",
            "}{a}{",
            "é{a}é",
        ];
        for text in all {
            let argument = escaped(text);
            let parts = parts(&argument).into_iter().map(|part| match part {
                Part::Text(text) => text.to_owned(),
                Part::Mention(mention) => panic!("{mention:?} in {argument}"),
            });
            assert_eq!(parts.collect::<String>(), text, "{argument}");
        }
    }

    #[test]
    fn only_names_in_braces_are_mentions() {
        for (argument, expected) in [
            ("{reads}", "<reads>"),
            ("--in={reads}.gz", "--in=<reads>.gz"),
            ("{a}{b_2}", "<a><b_2>"),
            ("{large.parquet}", "<large:parquet>"),
            ("{{print}}", "{print}"),
            ("{{{print}}}", "{{print}}"),
            ("x{{a}}y{b}", "x{a}y<b>"),
            ("{print $1}", "{print $1}"),
            (r#"{"a":{"b":1}}"#, r#"{"a":{"b":1}}"#),
            ("{}", "{}"),
            ("{A}", "{A}"),
            ("{a", "{a"),
            ("é{a}é", "é<a>é"),
        ] {
            assert_eq!(show(argument), expected, "{argument}");
        }
    }

    #[test]
    fn a_result_keeps_the_name_of_its_file() {
        for (ending, name, expected) in [
            ("png", "cats/a.b.jpg", "cats/a.b.png"),
            ("bam", "s1.fastq.gz", "s1.bam"),
            ("fastq.gz", "s1.fastq.gz", "s1.fastq.gz"),
            ("txt", "v1.2/README", "v1.2/README.txt"),
            ("folder", "a.zip", "a"),
        ] {
            let kind = Type::try_from(ending.to_owned()).expect("valid");
            assert_eq!(kind.renamed(name), expected);
        }
    }

    #[test]
    fn a_type_cannot_smuggle_in_a_path() {
        for text in ["../x", "a/b", "a\\b", ".gz", "gz.", "a..b", "CSV", "a b"] {
            assert!(Type::try_from(text.to_owned()).is_err(), "{text}");
        }
        let kind = Type::try_from("fastq.gz".to_owned()).expect("valid");
        assert_eq!(kind.file_name("reads"), "reads.fastq.gz");
    }
}
