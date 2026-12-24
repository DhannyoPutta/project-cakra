//! What is different between a node of a branch and the one of its project, in lines for
//! people. Whoever says yes to a program reads this.

use std::collections::BTreeSet;
use std::fs;
use std::io;

use crate::approval::visible;
use crate::command::Command;
use crate::feeds::{self, Steps};
use crate::manifest::FILE;
use crate::project::{Kind, Node, Project};
use crate::python::{FOR_PYTHON, LOCK_FILE};
use crate::store::if_exists;
use crate::version::{Shown, Text};

/// Something about a node that is not the same in the project: how it is set up, a file,
/// or the packages that Python steps get. Both can have the same lines, if only the end of
/// the last one is different.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// For people. The name of a file is in quotes if it has a space.
    pub name: String,
    /// Nothing if only the branch has it.
    pub before: Option<Text>,
    /// Nothing if only the project has it.
    pub now: Option<Text>,
    /// Whether the two have other line ends and nothing else. Then the lines are without
    /// them.
    pub only_ends: bool,
    /// Whether it can be started as a program now, if that is new.
    pub starts: Option<bool>,
    /// Whether nothing else is different.
    pub only_starts: bool,
}

/// What a piece of a node is. A file can have any name, also the one that another piece
/// has on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Setup,
    File,
    Packages,
}

type Piece = (What, Shown);

pub(crate) fn changes(here: &Steps<'_>, own: &Steps<'_>, node: &str) -> Vec<Change> {
    let (now, before) = (pieces(here, node), pieces(own, node));
    let is_same = |one: &Piece, other: &Piece| one.0 == other.0 && one.1.name == other.1.name;
    let find = |pieces: &[Piece], piece: &Piece| {
        let found = pieces.iter().find(|other| is_same(piece, other));
        found.map(|(_, shown)| shown.clone())
    };
    let mut all: Vec<&Piece> = Vec::new();
    for piece in now.iter().chain(&before) {
        if !all.iter().any(|other| is_same(piece, other)) {
            all.push(piece);
        }
    }
    let mut changes = Vec::new();
    for piece in all {
        let (now, before) = (find(&now, piece), find(&before, piece));
        if now != before {
            let name = &piece.1.name;
            changes.push(Change {
                name: match piece.0 {
                    What::File => name_of_file(name),
                    What::Setup | What::Packages => name.clone(),
                },
                before: before.map(|piece| piece.text),
                now: now.map(|piece| piece.text),
                only_ends: false,
                starts: None,
                only_starts: false,
            });
        }
    }
    changes
}

/// The name of a file as people see it. Our own names and remarks have a space in them, so
/// a name with one is in quotes and cannot pass for ours.
pub(crate) fn name_of_file(name: &str) -> String {
    match name.contains([' ', '"']) {
        true => format!("\"{}\"", name.replace('"', "\\\"")),
        false => name.to_owned(),
    }
}

/// What is different in the files that say which packages Python steps get.
pub fn of_packages(own: &Project, branch: &Project) -> io::Result<Vec<Change>> {
    let mut changes = Vec::new();
    for name in FOR_PYTHON {
        let read = |project: &Project| if_exists(fs::read(project.folder.join(name)));
        let text = |bytes: Vec<u8>| match String::from_utf8(bytes) {
            Ok(text) => Text::of(&text),
            Err(_) => Text::NotText,
        };
        let (before, now) = (read(own)?, read(branch)?);
        if before != now {
            changes.push(Change {
                name: (*name).to_owned(),
                before: before.map(text),
                now: now.map(text),
                only_ends: false,
                starts: None,
                only_starts: false,
            });
        }
    }
    Ok(changes)
}

/// Everything that `Steps::describe` counts about a node.
fn pieces(steps: &Steps<'_>, name: &str) -> Vec<Piece> {
    let Some(node) = feeds::find(steps.project, name) else {
        return Vec::new();
    };
    let of_lines = |name: String, lines: Vec<String>| Shown {
        name,
        hash: String::new(),
        text: Text::Lines(lines),
    };
    let setup = of_lines(format!("{FILE}, {name}"), setup(steps, node));
    let mut pieces = vec![(What::Setup, setup)];
    let sql = match &node.kind {
        Kind::Sql { path, .. } => Some((path, &steps.project.code[name].text)),
        Kind::Remote(remote) => Some((&remote.path, &steps.project.remote_code[name].text)),
        Kind::Data(_) | Kind::Command(_) => None,
    };
    if let Some((path, text)) = sql {
        let shown = Shown {
            name: visible(path),
            // Two texts can differ where no line does.
            hash: blake3::hash(text.as_bytes()).to_string(),
            text: Text::of(text),
        };
        pieces.push((What::File, shown));
    }
    if let Some((files, packages)) = steps.seen.get(name) {
        pieces.extend(files.iter().map(|file| (What::File, file.clone())));
        if !packages.is_empty() {
            let packages = of_lines(LOCK_FILE.to_owned(), packages.clone());
            pieces.push((What::Packages, packages));
        }
    }
    pieces
}

/// What the project file says about a node, one thing in each line. Written out from what
/// was understood, so that no way of writing it can hide anything.
fn setup(steps: &Steps<'_>, node: &Node) -> Vec<String> {
    let mut lines = Vec::new();
    let mut add = |name: &str, value: String| lines.push(format!("{name} = {value}"));
    match &node.kind {
        Kind::Data(location) => add("data", text(location)),
        Kind::Sql { path, choice, .. } => {
            add("code", text(path));
            if *choice {
                add("gives", text("choice"));
            }
        }
        Kind::Remote(remote) => {
            add("code", text(&remote.path));
            add("connection", text(&remote.connection));
            if let Some(brand) = steps.project.connections.get(&remote.connection) {
                add("type", text(brand.word()));
            }
            if remote.choice {
                add("gives", text("choice"));
            }
        }
        Kind::Command(command) => of_program(command, &mut add),
    }
    let wires = feeds::wires(node);
    if !wires.is_empty() {
        let wires = wires.iter();
        let wires = wires.map(|(name, from)| format!("{name} = {}", text(from)));
        add(
            "inputs",
            format!("{{ {} }}", wires.collect::<Vec<_>>().join(", ")),
        );
    }
    let waits = feeds::waits(node);
    if !waits.is_empty() {
        add("after", list(waits.iter()));
    }
    lines
}

fn of_program(command: &Command, add: &mut dyn FnMut(&str, String)) {
    match &command.python {
        Some(python) => {
            add("code", text(&python.code));
            if let Some(group) = &python.packages {
                add("packages", text(group));
            }
        }
        None => add("run", list(command.run.iter())),
    }
    for (name, value) in &command.settings {
        let value = match value.kind {
            "text" => text(&value.text),
            _ => visible(&value.text),
        };
        add(&format!("settings.{name}"), value);
    }
    if !command.uses.is_empty() {
        add("uses", list(command.uses.iter()));
    }
    let allow = command.allow.words();
    if !allow.is_empty() {
        add("allow", list(allow.into_iter()));
    }
    if let Some(input) = &command.for_each {
        add("for_each", text(input));
    }
    let gives: BTreeSet<(&String, String)> = command
        .gives
        .iter()
        .map(|(name, kind)| (name, kind.clone().into()))
        .collect();
    for (name, kind) in gives {
        add(&format!("gives.{name}"), text(&kind));
    }
}

fn text(value: &str) -> String {
    format!("\"{}\"", visible(value).replace('"', "\\\""))
}

fn list(values: impl Iterator<Item = impl AsRef<str>>) -> String {
    let values: Vec<String> = values.map(|value| text(value.as_ref())).collect();
    format!("[{}]", values.join(", "))
}
