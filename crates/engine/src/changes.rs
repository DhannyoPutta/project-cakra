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
/// or the packages that Python steps get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub name: String,
    /// Nothing if only the branch has it.
    pub before: Option<Text>,
    /// Nothing if only the project has it.
    pub now: Option<Text>,
}

pub(crate) fn changes(here: &Steps<'_>, own: &Steps<'_>, node: &str) -> Vec<Change> {
    let (now, before) = (pieces(here, node), pieces(own, node));
    let mut names: Vec<&str> = Vec::new();
    for piece in now.iter().chain(&before) {
        if !names.contains(&&piece.name[..]) {
            names.push(&piece.name);
        }
    }
    let find = |pieces: &[Shown], name: &str| pieces.iter().find(|it| it.name == name).cloned();
    let mut changes = Vec::new();
    for name in names {
        let (now, before) = (find(&now, name), find(&before, name));
        if now != before {
            changes.push(Change {
                name: name.to_owned(),
                before: before.map(|piece| piece.text),
                now: now.map(|piece| piece.text),
            });
        }
    }
    changes
}

/// What is different in the files that say which packages Python steps get.
pub fn of_packages(own: &Project, branch: &Project) -> io::Result<Vec<Change>> {
    let mut changes = Vec::new();
    for name in FOR_PYTHON {
        let read = |project: &Project| -> io::Result<Option<Text>> {
            let text = if_exists(fs::read(project.folder.join(name)))?;
            Ok(text.map(|text| match String::from_utf8(text) {
                Ok(text) => Text::Lines(text.lines().map(visible).collect()),
                Err(_) => Text::NotText,
            }))
        };
        let (before, now) = (read(own)?, read(branch)?);
        if before != now {
            let name = (*name).to_owned();
            changes.push(Change { name, before, now });
        }
    }
    Ok(changes)
}

/// Everything that `Steps::describe` counts about a node.
fn pieces(steps: &Steps<'_>, name: &str) -> Vec<Shown> {
    let Some(node) = feeds::find(steps.project, name) else {
        return Vec::new();
    };
    let of_lines = |name: String, lines: Vec<String>| Shown {
        name,
        hash: String::new(),
        text: Text::Lines(lines),
    };
    let mut pieces = vec![of_lines(format!("{FILE}, {name}"), setup(steps, node))];
    let sql = match &node.kind {
        Kind::Sql { path, .. } => Some((path, &steps.project.code[name].text)),
        Kind::Remote(remote) => Some((&remote.path, &steps.project.remote_code[name].text)),
        Kind::Data(_) | Kind::Command(_) => None,
    };
    if let Some((path, text)) = sql {
        let lines = text.lines().map(visible).collect();
        pieces.push(of_lines(visible(path), lines));
    }
    if let Some((files, packages)) = steps.seen.get(name) {
        pieces.extend(files.iter().cloned());
        if !packages.is_empty() {
            pieces.push(of_lines(LOCK_FILE.to_owned(), packages.clone()));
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
