//! Changes a project for the board: the code of a step, and what the project file says.
//!
//! Everything here also works while the project has mistakes, because it is how one gets
//! rid of them. Other editors can change the same files. So each change says which text it
//! is about, and nothing is ever overwritten that nobody has seen.

mod steps;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::approval::{is_unseen, visible};
use crate::branch::is_code;
use crate::files;
use crate::history;
use crate::manifest::{self, FILE};
use crate::project::{Kind, Node};
use crate::recipe;
use crate::scout::Scout;
use crate::shown::code_file;
use crate::store::Store;

pub use steps::{Change, Changed, From as WireStart, NewKind, Right, as_typed, change};
pub(crate) use steps::{Tried, add_tried};

/// The longest code, in bytes. Nobody writes more by hand.
const LONGEST: u64 = 4 * 1024 * 1024;

/// The code of a step, as an editor shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeText {
    /// Where it is, from the folder of the project.
    pub file: String,
    /// With every line ending as `\n`.
    pub text: String,
    /// Another one as soon as anything in the file is different.
    pub version: String,
}

#[derive(Debug)]
pub enum NotWritten {
    /// The file is not what it was when somebody began to change it. This is what it is now.
    Changed(CodeText),
    Trouble(String),
}

impl From<String> for NotWritten {
    fn from(message: String) -> Self {
        Self::Trouble(message)
    }
}

/// A file of the project that may be changed here.
pub(crate) struct Place {
    /// As the project calls it.
    pub name: String,
    /// Where it really is, which is inside the project too.
    pub real: PathBuf,
    /// In bytes.
    pub longest: u64,
    /// What may not be in it, besides ends of lines and tabs.
    pub is_odd: fn(char) -> bool,
}

/// The code of a step, or why it cannot be changed here.
pub fn read_code(folder: &Path, step: &str) -> Result<CodeText, String> {
    Ok(read(&place_of(folder, step)?)?.0)
}

/// Writes new code for a step, and gives its version. `before` is the version that was
/// changed. `other` is a text that somebody decided against, which is kept in the history.
pub fn write_code(
    folder: &Path,
    step: &str,
    text: &str,
    before: &str,
    other: Option<&str>,
) -> Result<String, NotWritten> {
    let place = place_of(folder, step)?;
    write(folder, &place, text, before, other)
}

/// The same for any file that is there.
pub(crate) fn write(
    folder: &Path,
    place: &Place,
    text: &str,
    before: &str,
    other: Option<&str>,
) -> Result<String, NotWritten> {
    let (now, is_windows) = read(place)?;
    if let Some(problem) = place.problem_with(text) {
        return Err(NotWritten::Trouble(format!("This text {problem}")));
    }
    let is_same = now.text == text;
    if now.version != before && !is_same {
        return Err(NotWritten::Changed(now));
    }
    if let Some(other) = other.filter(|other| *other != text) {
        let kept = history::keep_text(&Store::new(folder), &place.name, other);
        kept.map_err(|error| format!("Could not keep the other version: {error}"))?;
    }
    if is_same {
        return Ok(now.version);
    }
    let text = match is_windows {
        true => text.replace('\n', "\r\n"),
        false => text.to_owned(),
    };
    let trouble = |error| format!("Could not write `{}`: {error}", visible(&place.name));
    let draft = draft(&place.real, &text).map_err(trouble)?;
    // The disk can have taken its time.
    let (newest, _) = read(place)?;
    if newest.version != now.version {
        return Err(NotWritten::Changed(newest));
    }
    draft
        .persist(&place.real)
        .map_err(|error| trouble(error.error))?;
    Ok(version_of(text.as_bytes()))
}

/// What the project file says about a step, with the comments in front of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub file: &'static str,
    /// Where it begins, counted from 1.
    pub line: usize,
    pub text: String,
}

pub fn section(folder: &Path, step: &str) -> Result<Section, String> {
    let text = manifest_of(folder)?;
    let nodes = manifest::parse(&text).0.nodes;
    let node = nodes.iter().find(|node| node.name == step);
    let node = node.ok_or_else(|| format!("There is no step `{}`", visible(step)))?;
    let lines: Vec<&str> = text.lines().collect();
    let is_comment = |line: &&str| line.trim_start().starts_with('#');
    let start = node.line.saturating_sub(1).min(lines.len());
    let above = lines[..start].iter().rev().copied();
    let first = start - above.take_while(is_comment).count();
    // A table inside of this one belongs to it.
    let inner = format!("[nodes.{step}.");
    let is_next = |(at, line): (usize, &&str)| {
        let line = line.trim_start();
        let is_table = line.starts_with('[') && !line.starts_with(&inner);
        is_table || nodes.iter().any(|other| other.line == at + 1)
    };
    let mut rest = lines.iter().enumerate().skip(start + 1);
    let next = rest.position(is_next).map(|far| start + 1 + far);
    let mut end = next.unwrap_or(lines.len());
    // What is in front of the next one is about that one.
    while next.is_some() && end > start + 1 && is_comment(&lines[end - 1]) {
        end -= 1;
    }
    Ok(Section {
        file: FILE,
        line: first + 1,
        text: lines[first..end].join("\n").trim_end().to_owned(),
    })
}

/// Finds the file with the code of a step, from the project file alone.
fn place_of(folder: &Path, step: &str) -> Result<Place, String> {
    let nodes = manifest::parse(&manifest_of(folder)?).0.nodes;
    let node = nodes.into_iter().find(|node| node.name == step);
    let node = node.ok_or_else(|| format!("There is no step `{}`", visible(step)))?;
    let name = match code_file(&node.kind) {
        Some(file) => file.to_owned(),
        None => script_of(folder, &node)?,
    };
    place(folder, name)
}

/// The one file of the project that a program is started with.
fn script_of(folder: &Path, node: &Node) -> Result<String, String> {
    let Kind::Command(command) = &node.kind else {
        return Err("This is data and has no code".to_owned());
    };
    let named = recipe::words(command).map(|word| files::with_slashes(&word));
    let mut scripts: Vec<String> = named
        .filter(|name| is_code(name) && files::inside(name).is_ok() && name != FILE)
        // Windows asks the other computer as soon as anyone looks.
        .filter(|name| !crate::far::is_link(folder, Path::new(name)))
        .filter(|name| folder.join(name).is_file())
        .collect();
    scripts.dedup();
    match (scripts.pop(), scripts.is_empty()) {
        (Some(only), true) => Ok(only),
        (None, _) => Err("This program has no file of its own in the project".to_owned()),
        (Some(_), false) => {
            Err("This program has several files, so change them in another editor".to_owned())
        }
    }
}

/// Where a file of the project really is, if it may be shown and changed.
fn place(folder: &Path, name: String) -> Result<Place, String> {
    let shown = visible(&name);
    let trouble = |error: io::Error| format!("Could not read `{shown}`: {error}");
    let outside = || format!("`{shown}` is outside the project, so it cannot be changed here");
    let parts = files::inside(&name).map_err(|_| outside())?;
    let path = folder.join(parts.join("/"));
    let scout = Scout::default();
    // Before anything looks at it: on Windows, a look at a link can already tell another
    // computer who the user is.
    if crate::far::is_link(folder, Path::new(&name)) {
        return Err(outside());
    }
    let real = path.canonicalize().map_err(trouble)?;
    let inside = folder.canonicalize().map_err(trouble)?;
    if !real.starts_with(&inside) {
        return Err(outside());
    }
    let is_secret = scout.is_hidden_place(folder, &name).map_err(trouble)?;
    if is_secret || real == inside.join(FILE) || !real.is_file() {
        return Err(format!("`{shown}` cannot be changed here"));
    }
    Ok(Place {
        name,
        real,
        longest: LONGEST,
        is_odd: is_unseen,
    })
}

/// What is in it, and whether its lines end as on Windows.
pub(crate) fn read(place: &Place) -> Result<(CodeText, bool), String> {
    let shown = visible(&place.name);
    let trouble = |error: io::Error| format!("Could not read `{shown}`: {error}");
    let mut bytes = Vec::new();
    let file = File::open(&place.real).map_err(trouble)?;
    file.take(place.longest + 1)
        .read_to_end(&mut bytes)
        .map_err(trouble)?;
    let version = version_of(&bytes);
    let elsewhere =
        |problem: &str| format!("`{shown}` {problem}, so it can only be changed in another editor");
    let text = String::from_utf8(bytes).map_err(|_| elsewhere("is no text"))?;
    let ends = text.matches("\r\n").count();
    let is_windows = ends > 0;
    if is_windows && ends < text.matches('\n').count() {
        return Err(elsewhere("has two kinds of line ends"));
    }
    let text = text.replace("\r\n", "\n");
    if let Some(problem) = place.problem_with(&text) {
        return Err(elsewhere(&problem));
    }
    let file = place.name.clone();
    Ok((
        CodeText {
            file,
            text,
            version,
        },
        is_windows,
    ))
}

impl Place {
    /// Why a text would not be shown in an editor as it is.
    pub(crate) fn problem_with(&self, text: &str) -> Option<String> {
        if text.len() as u64 > self.longest {
            return Some("is too long".to_owned());
        }
        let is_odd = |c: char| c != '\n' && c != '\t' && (self.is_odd)(c);
        let place = text.find(is_odd)?;
        let line = text[..place].matches('\n').count() + 1;
        Some(format!(
            "has a character in line {line} that nobody can see"
        ))
    }
}

pub(crate) fn version_of(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_string()
}

pub(crate) fn manifest_of(folder: &Path) -> Result<String, String> {
    let is_far = crate::far::is_link(folder, Path::new(FILE));
    let inside =
        || Some(folder.join(FILE).canonicalize().ok()? == folder.canonicalize().ok()?.join(FILE));
    if is_far || inside() != Some(true) {
        return Err(format!("There is no plain file {FILE} in this folder"));
    }
    fs::read_to_string(folder.join(FILE)).map_err(|error| format!("Could not read {FILE}: {error}"))
}

/// The new text next to the old one, so that nobody ever sees half of it. A script stays a
/// program.
pub(crate) fn draft(path: &Path, text: &str) -> io::Result<NamedTempFile> {
    let permissions = fs::metadata(path)?.permissions();
    if permissions.readonly() {
        // Another file in its place would go around that.
        return Err(io::Error::other("it is read-only"));
    }
    let mut draft = NamedTempFile::new_in(path.parent().unwrap_or(path))?;
    draft.write_all(text.as_bytes())?;
    draft.as_file().sync_all()?;
    fs::set_permissions(draft.path(), permissions)?;
    Ok(draft)
}
