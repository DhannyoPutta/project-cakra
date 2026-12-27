//! Stories: a text for a step, for whoever wants to explain things. Each is a file in
//! `stories/` with ordinary Markdown, such as `stories/forecast.md`. Three things in it are
//! ours: `{forecast.busiest}` is the newest value of a result, a block of code called `card`
//! holds a card like one in a view, and `$...$` and `$$...$$` are equations.
//!
//! No step ever runs because of a story, and what is in one is never read as HTML. Pictures
//! are in `stories/pictures/`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use crate::approval::visible;
use crate::command::is_valid_name;
use crate::edit::{self, CodeText, NotWritten, Place};
use crate::files::is_device;
use crate::history;
use crate::manifest;
use crate::store::{Store, if_exists, refuse_link};

mod names;

pub const FOLDER: &str = "stories";
const ENDING: &str = ".md";
const PICTURES: &str = "pictures";

/// The longest story, in bytes. Nobody writes more by hand.
const LONGEST: u64 = 256 * 1024;

/// The largest picture, in bytes.
pub const LARGEST_PICTURE: usize = 20 * 1024 * 1024;

/// So many characters of each story are next to the cards.
const BEGINNING: usize = 1_000;

/// More stories than anybody writes, and what all of them together can have in bytes. A project
/// from somebody else can bring any number, and they are read again after each change.
const MOST: usize = 1_000;
const LONGEST_TOGETHER: u64 = 16 * 1024 * 1024;

/// How a story begins.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Beginning {
    pub text: String,
    /// Another one as soon as anything in the file is different.
    pub version: String,
    /// Why nothing of it can be shown.
    pub trouble: Option<String>,
}

/// The story of a step. One that nobody wrote yet is empty and has no version.
pub fn read(project: &Path, step: &str) -> Result<CodeText, String> {
    check_step(project, step)?;
    read_file(project, step)
}

/// Writes the story of a step and gives its version. Without a text, there is no file. The
/// rest is like `edit::write_code`.
pub fn write(
    project: &Path,
    step: &str,
    text: &str,
    before: &str,
    other: Option<&str>,
) -> Result<String, NotWritten> {
    check_step(project, step)?;
    let now = read_file(project, step)?;
    let place = place(project, step);
    let is_empty = text.trim().is_empty();
    if !now.version.is_empty() && !is_empty {
        return edit::write(project, &place, text, before, other);
    }
    if now.version != before && !(is_empty && now.version.is_empty()) {
        return Err(NotWritten::Changed(now));
    }
    if let Some(problem) = place.problem_with(text) {
        return Err(NotWritten::Trouble(format!("This text {problem}")));
    }
    if let Some(other) = other.filter(|other| *other != text) {
        let kept = history::keep_text(&Store::new(project), &place.name, other);
        kept.map_err(|error| format!("Could not keep the other version: {error}"))?;
    }
    let trouble = |error| format!("Could not write `{}`: {error}", place.name);
    if is_empty {
        if_exists(fs::remove_file(&place.real)).map_err(trouble)?;
        // Only if it is empty.
        let _ = fs::remove_dir(project.join(FOLDER));
        return Ok(String::new());
    }
    make_folder(&project.join(FOLDER)).map_err(trouble)?;
    match File::create_new(&place.real) {
        Ok(mut file) => file.write_all(text.as_bytes()).map_err(trouble)?,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            return Err(NotWritten::Changed(read_file(project, step)?));
        }
        Err(error) => return Err(trouble(error).into()),
    }
    Ok(edit::version_of(text.as_bytes()))
}

/// How the story of each step begins. Also of those that are no steps any more, because the
/// project can have mistakes at the moment.
pub fn beginnings(project: &Path) -> BTreeMap<String, Beginning> {
    let mut left = LONGEST_TOGETHER;
    let begin = |step: String| {
        let place = place(project, &step).real;
        let length = fs::symlink_metadata(place).map_or(0, |found| found.len());
        let story = match length <= left {
            true => read_file(project, &step),
            false => Err(format!(
                "All stories together can have at most {} MB",
                LONGEST_TOGETHER / 1024 / 1024
            )),
        };
        let beginning = match story {
            Ok(story) => Beginning {
                text: story.text.chars().take(BEGINNING).collect(),
                version: story.version,
                trouble: None,
            },
            Err(message) => Beginning {
                trouble: Some(message),
                ..Beginning::default()
            },
        };
        left -= length.min(left).min(LONGEST);
        (step, beginning)
    };
    steps(project).into_iter().map(begin).collect()
}

/// The files of all stories, from the folder of the project on. Never anything behind a link.
pub(crate) fn files(project: &Path) -> Vec<String> {
    let places = steps(project).into_iter().map(|step| place(project, &step));
    let plain = places.filter(|place| is_file(&place.real).unwrap_or(false));
    plain.map(|place| place.name).collect()
}

/// The step that a story is about, by its file from the folder of the project on.
pub(crate) fn step_of(file: &str) -> Option<&str> {
    let name = file.strip_prefix(FOLDER)?.strip_prefix('/')?;
    step_in(name)
}

/// Whether a step can get a new name together with its story. Of a step that is gone, the story
/// can still be there, and would then stand in the place of this one.
pub fn may_rename(project: &Path, old: &str, new: &str) -> Result<(), String> {
    if !is_valid_name(old) || !is_valid_name(new) || old == new {
        return Ok(());
    }
    let is_there = |step: &str| fs::symlink_metadata(place(project, step).real).is_ok();
    match is_there(old) && is_there(new) {
        true => Err(format!(
            "`{}` is there already, from an earlier step. Choose another name, or move that file \
             away first",
            place(project, new).name
        )),
        false => Ok(()),
    }
}

/// Gives the story of a step its new name, and lets all others name the new one. One that
/// cannot be written holds up no other.
pub fn rename(project: &Path, old: &str, new: &str) -> Result<(), String> {
    // A project from somebody else can have any name in it.
    if !is_valid_name(old) || !is_valid_name(new) {
        return Err(format!(
            "No story goes from `{}` to `{}`",
            visible(old),
            visible(new)
        ));
    }
    let (from, to) = (place(project, old), place(project, new));
    check_folder(&project.join(FOLDER))?;
    let is_there =
        |place: &Place| if_exists(fs::symlink_metadata(&place.real)).map(|found| found.is_some());
    let trouble = |error: io::Error| format!("Could not rename `{}`: {error}", from.name);
    let mut answer = Ok(());
    if is_there(&from).map_err(trouble)? {
        answer = match is_there(&to).map_err(trouble)? {
            true => Err(format!(
                "`{}` is there already, so `{}` keeps its name",
                to.name, from.name
            )),
            false => fs::rename(&from.real, &to.real).map_err(trouble),
        };
    }
    for step in steps(project) {
        // What cannot be read says so on the board.
        let Ok(story) = read_file(project, &step) else {
            continue;
        };
        let text = names::renamed(&story.text, old, new);
        if text == story.text {
            continue;
        }
        let place = place(project, &step);
        let written = edit::write(project, &place, &text, &story.version, None);
        answer = answer.and(written.map(drop).map_err(|why| match why {
            NotWritten::Trouble(message) => message,
            NotWritten::Changed(_) => format!("`{}` was changed in the meantime", place.name),
        }));
    }
    answer
}

/// Saves a picture for the story of a step, and gives where it is from the folder of the
/// stories on.
pub fn save_picture(project: &Path, step: &str, bytes: &[u8]) -> Result<String, String> {
    check_step(project, step)?;
    let kind = kind_of(bytes).ok_or("A picture can be a PNG, JPEG, GIF or WebP file")?;
    let trouble = |error| format!("Could not save the picture: {error}");
    if bytes.len() > LARGEST_PICTURE {
        let most = LARGEST_PICTURE / 1024 / 1024;
        return Err(format!("A picture can have at most {most} MB"));
    }
    let folder = project.join(FOLDER);
    make_folder(&folder).map_err(trouble)?;
    let folder = folder.join(PICTURES);
    make_folder(&folder).map_err(trouble)?;
    for number in 1.. {
        // No name that Windows keeps ends with a number after a `-`.
        let name = format!("{step}-{number}.{kind}");
        let is_taken = ["png", "jpg", "gif", "webp"]
            .map(|kind| folder.join(format!("{step}-{number}.{kind}")))
            .iter()
            .any(|path| fs::symlink_metadata(path).is_ok());
        if is_taken {
            continue;
        }
        match File::create_new(folder.join(&name)) {
            Ok(mut file) => {
                file.write_all(bytes).map_err(trouble)?;
                return Ok(format!("{PICTURES}/{name}"));
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(trouble(error)),
        }
    }
    unreachable!("the numbers do not end")
}

/// Where a picture of a story is, and what it is by what is in it. `name` can come from anyone.
pub fn picture(project: &Path, name: &str) -> Result<(PathBuf, &'static str), String> {
    let gone = || format!("There is no picture `{}`", visible(name));
    let is_fine = |c: char| !matches!(c, '/' | '\\' | ':') && !c.is_control();
    let is_plain = !name.is_empty() && !name.starts_with('.') && name.chars().all(is_fine);
    if !is_plain || is_device(name) {
        return Err(gone());
    }
    let folder = project.join(FOLDER);
    for folder in [&folder, &folder.join(PICTURES)] {
        refuse_link(folder).map_err(|_| gone())?;
    }
    let path = folder.join(PICTURES).join(name);
    if !is_file(&path).map_err(|_| gone())? {
        return Err(gone());
    }
    let length = fs::symlink_metadata(&path).map_or(0, |found| found.len());
    if length > LARGEST_PICTURE as u64 {
        let most = LARGEST_PICTURE / 1024 / 1024;
        return Err(format!("`{}` has more than {most} MB", visible(name)));
    }
    let mut start = Vec::new();
    let file = File::open(&path).map_err(|_| gone())?;
    file.take(16).read_to_end(&mut start).map_err(|_| gone())?;
    let kind = kind_of(&start);
    let kind =
        kind.ok_or_else(|| format!("`{}` is no PNG, JPEG, GIF or WebP file", visible(name)))?;
    Ok((path, kind))
}

/// By how it begins, because a name can say anything. SVG is not here: it can hold a program.
fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        _ => None,
    }
}

fn check_step(project: &Path, step: &str) -> Result<(), String> {
    let nodes = manifest::parse(&edit::manifest_of(project)?).0.nodes;
    // One with a wrong name is a mistake of the project, and could lead anywhere.
    match is_valid_name(step) && nodes.iter().any(|node| node.name == step) {
        true => Ok(()),
        false => Err(format!("There is no step `{}`", visible(step))),
    }
}

fn place(project: &Path, step: &str) -> Place {
    // Windows keeps some names for devices. No step can have a `-` in its name.
    let mark = if is_device(step) { "-" } else { "" };
    let name = format!("{step}{mark}{ENDING}");
    Place {
        real: project.join(FOLDER).join(&name),
        name: format!("{FOLDER}/{name}"),
        longest: LONGEST,
        // Unlike code, a text for people can have characters that nobody sees: they are in
        // many emoji and languages.
        is_odd: char::is_control,
    }
}

/// Every step for which there is something that could be a story.
fn steps(project: &Path) -> Vec<String> {
    let folder = project.join(FOLDER);
    if !matches!(if_exists(refuse_link(&folder)), Ok(Some(()))) {
        return Vec::new();
    }
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let names = entries.filter_map(|entry| entry.file_name().into_string().ok());
    let names = names.filter_map(|name| step_in(&name).map(str::to_owned));
    let mut steps: Vec<String> = names.collect();
    steps.sort();
    steps.truncate(MOST);
    steps
}

/// The step in the name of a file, if it is one that `place` gives.
fn step_in(name: &str) -> Option<&str> {
    let name = name.strip_suffix(ENDING)?;
    let step = name.strip_suffix('-').unwrap_or(name);
    let is_right = is_valid_name(step) && is_device(step) == name.ends_with('-');
    is_right.then_some(step)
}

/// `step` has a valid name, whether it is there or not.
fn read_file(project: &Path, step: &str) -> Result<CodeText, String> {
    let place = place(project, step);
    let trouble = |error: io::Error| format!("Could not read `{}`: {error}", place.name);
    check_folder(&project.join(FOLDER))?;
    // Asked before it is opened. Something else than a file could never end.
    match if_exists(is_file(&place.real)).map_err(trouble)? {
        Some(true) => {
            let mut story = edit::read(&place)?.0;
            // Some programs on Windows begin a file with this mark. It is no part of the text.
            if story.text.starts_with('\u{feff}') {
                story.text.remove(0);
            }
            Ok(story)
        }
        Some(false) => Err(format!("`{}` is no plain file", place.name)),
        None => Ok(CodeText {
            file: place.name,
            text: String::new(),
            version: String::new(),
        }),
    }
}

/// A link could lead anywhere.
fn check_folder(folder: &Path) -> Result<(), String> {
    if_exists(refuse_link(folder))
        .map(drop)
        .map_err(|error| error.to_string())
}

fn make_folder(folder: &Path) -> io::Result<()> {
    match if_exists(refuse_link(folder))? {
        Some(()) => Ok(()),
        None => fs::create_dir(folder),
    }
}

fn is_file(path: &Path) -> io::Result<bool> {
    fs::symlink_metadata(path).map(|found| found.is_file())
}
