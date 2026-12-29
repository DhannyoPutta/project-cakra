//! Changes what the project file says about steps: new ones, wires, names, settings. Only
//! what changes is written again, so comments and the way somebody writes stay.
//!
//! Each change is tried on the text that is there now, and the project is read with it before
//! anything is written. If that has more mistakes than before, the user hears why, and nothing
//! is different. What a user can only repair in the code of a step is said for that step alone,
//! so it is no reason to refuse.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike, Value};

use super::{Place, draft, manifest_of, place};
use crate::allow::{ALLOW, GPU, NETWORK};
use crate::approval::{is_unseen, visible};
use crate::branch::is_code;
use crate::choice::Answer;
use crate::command::{OUTPUT, Setting, Type, escaped, is_valid_name};
use crate::files;
use crate::history;
use crate::knobs::{At, Finder, Knob, Takes, Words};
use crate::manifest::{self, FILE, Input, Node};
use crate::project::{self, Kind};
use crate::proposal::side::with_ends_of;
use crate::scout::Scout;
use crate::shown::code_file;
use crate::store::Store;

/// Where the code of new steps goes.
const CODE: &str = "nodes";

const NODES: &str = "nodes";
const INPUTS: &str = "inputs";
const AFTER: &str = "after";
const GIVES: &str = "gives";
const SETTINGS: &str = "settings";
const RUN: &str = "run";

/// One thing that somebody did on the board.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    AddStep {
        name: String,
        kind: NewKind,
        from: Option<From>,
    },
    AddData {
        name: String,
        data: String,
    },
    /// Into this input, or into a new one.
    Connect {
        step: String,
        from: From,
        #[serde(default)]
        input: Option<String>,
    },
    /// Without an input, the step only waits for the other one.
    Disconnect {
        step: String,
        input: Option<String>,
        from: From,
    },
    /// Another name for an input, or another source.
    Input {
        step: String,
        input: String,
        name: String,
        from: From,
    },
    Rename {
        step: String,
        name: String,
    },
    /// Its code stays where it is.
    Delete {
        step: String,
    },
    /// A result, by its name until now, or a new one.
    Give {
        step: String,
        result: Option<String>,
        name: String,
        kind: String,
    },
    GiveNot {
        step: String,
        result: String,
    },
    /// The same for a setting. `value` is as [`as_typed`] writes it, or plain text.
    Set {
        step: String,
        setting: Option<String>,
        name: String,
        /// Nothing if only the name is new.
        value: Option<String>,
    },
    Unset {
        step: String,
        setting: String,
    },
    /// Another value for something that the step takes, as [`knobs`] finds it. Nothing for what
    /// its code says.
    Turn {
        step: String,
        name: String,
        value: Option<String>,
    },
    May {
        step: String,
        what: Right,
        is_on: bool,
    },
    /// Where the data is.
    Locate {
        step: String,
        data: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewKind {
    Sql,
    Python,
    Program,
}

/// What can be allowed with one click. Paths and `everything` have to be written by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Right {
    Network,
    Gpu,
}

/// Where a wire begins.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct From {
    pub step: String,
    /// Not needed if the step has only one. Of a choice, the answer.
    #[serde(default)]
    pub result: Option<String>,
}

/// What the project file said, and what it says now.
#[derive(Debug, PartialEq, Eq)]
pub struct Changed {
    pub before: String,
    pub after: String,
}

/// Does it, or says why not. Then nothing is different.
pub fn change(folder: &Path, change: &Change) -> Result<Changed, String> {
    write_with(folder, Some(change), |edit| edit.apply(change))
}

/// A step out of what somebody tried.
pub(crate) struct Tried<'a> {
    pub name: &'a str,
    pub ending: &'a str,
    pub text: String,
    /// What the project file says about it, besides where its code is.
    pub what: Vec<(&'a str, Value)>,
}

/// Adds it with its code in a new file, as [`change`] does.
pub(crate) fn add_tried(folder: &Path, tried: Tried<'_>) -> Result<(), String> {
    write_with(folder, None, |edit| {
        let Tried {
            name,
            ending,
            text,
            what,
        } = tried;
        edit.check_new(name)?;
        // What is in a file already is other code.
        let is_new = |file: &String| {
            // Before anything looks at it, as in `NewCode::make`, which then says why not.
            crate::far::is_link(folder, Path::new(file))
                || matches!(is_there(&folder.join(file)), Ok(false))
        };
        let file = edit.free_file(name, ending, is_new);
        let code = [("code", Value::from(&file[..]))].into_iter();
        let what: Vec<_> = code.chain(what).collect();
        edit.code = Some(NewCode { name: file, text });
        edit.add(name, &what)
    })
    .map(drop)
}

fn write_with(
    folder: &Path,
    change: Option<&Change>,
    work: impl FnOnce(&mut Edit) -> Result<(), String>,
) -> Result<Changed, String> {
    let old = manifest_of(folder)?;
    let file = old.parse::<DocumentMut>();
    let file = file.map_err(|_| format!("{FILE} cannot be read as it is now. Correct it first"))?;
    let nodes = manifest::parse(&old).0.nodes;
    let mut edit = Edit {
        folder: folder.to_owned(),
        file,
        nodes,
        code: None,
    };
    work(&mut edit)?;
    let new = with_ends_of(&old, edit.file.to_string());
    let code = edit.code.take();
    let made = code.map(|code| code.make(folder)).transpose()?;
    let written = check(folder, change, &edit.nodes, &old, &new).and_then(|()| {
        if let Some(Change::Delete { .. }) = change {
            // Its comments go too, and nobody can press Ctrl-Z here.
            let kept = history::keep_text(&Store::new(folder), FILE, &old);
            kept.map_err(|error| format!("Could not keep what was deleted: {error}"))?;
        }
        write(folder, &old, &new)
    });
    if written.is_err()
        && let Some(made) = made
    {
        made.take_back();
    }
    written.map(|()| Changed {
        before: old,
        after: new,
    })
}

/// Whether the project has more mistakes with the new text than with the old one.
fn check(
    folder: &Path,
    change: Option<&Change>,
    nodes: &[Node],
    old: &str,
    new: &str,
) -> Result<(), String> {
    let now = project::problems_with(folder, new);
    if now.is_empty() {
        return Ok(());
    }
    let before = project::problems_with(folder, old);
    if now.len() <= before.len() {
        return Ok(());
    }
    let is_new = |problem: &&crate::Problem| {
        let mut before = before.iter();
        !before.any(|old| (&old.file, &old.message) == (&problem.file, &problem.message))
    };
    let problem = now.iter().find(is_new).unwrap_or(&now[0]);
    let taken = match change {
        Some(Change::Disconnect {
            step,
            input: Some(input),
            ..
        }) => Some((step, input, "Take it out of the code first.".to_owned())),
        Some(Change::Input {
            step, input, name, ..
        }) => Some((step, input, format!("Write `{name}` in the code first."))),
        _ => None,
    };
    if let Some((step, input, what)) = taken {
        let node = nodes.iter().find(|node| node.name == *step);
        let code = node.and_then(|node| code_file(&node.kind));
        if code == Some(&problem.file[..]) {
            let file = visible(&problem.file);
            return Err(format!("{file} still reads `{input}`. {what}"));
        }
    }
    Err(match problem.file == FILE {
        true => problem.message.clone(),
        false => format!("{}: {}", visible(&problem.file), problem.message),
    })
}

fn write(folder: &Path, old: &str, new: &str) -> Result<(), String> {
    if old == new {
        return Ok(());
    }
    let path = folder.join(FILE);
    let trouble = |error: io::Error| format!("Could not write {FILE}: {error}");
    let draft = draft(&path, new).map_err(trouble)?;
    // Loading took its time.
    if manifest_of(folder)? != old {
        return Err(format!("{FILE} was changed just now. Try it again"));
    }
    draft.persist(&path).map_err(|error| trouble(error.error))?;
    Ok(())
}

/// The code of a new step.
struct NewCode {
    name: String,
    text: String,
}

/// What was made for it, so that it can go again.
struct Made {
    file: Option<PathBuf>,
    folder: Option<PathBuf>,
}

impl Made {
    fn take_back(self) {
        // What stays is only a file that nobody uses.
        let _ = self.file.map(fs::remove_file);
        let _ = self.folder.map(fs::remove_dir);
    }
}

impl NewCode {
    /// What is there already is the code, for example of a step that was deleted.
    fn make(self, folder: &Path) -> Result<Made, String> {
        let Self { name, text } = self;
        let trouble = |error: io::Error| format!("Could not write `{name}`: {error}");
        files::inside(&name)?;
        // Before anything looks at it. Windows would tell another computer who the user is.
        if crate::far::is_link(folder, Path::new(&name)) {
            return Err(format!("`{name}` {}", crate::far::LINK));
        }
        if is_there(&folder.join(&name)).map_err(trouble)? {
            let Place { .. } = place(folder, name)?;
            return Ok(Made {
                file: None,
                folder: None,
            });
        }
        let around = folder.join(CODE);
        let mut made = Made {
            file: None,
            folder: None,
        };
        if is_there(&around).map_err(trouble)? {
            let real = around.canonicalize().map_err(trouble)?;
            let inside = folder.canonicalize().map_err(trouble)?;
            if real != inside.join(CODE) {
                return Err(format!(
                    "`{CODE}` is a link, so no new code can be put there"
                ));
            }
        } else {
            fs::create_dir(&around).map_err(trouble)?;
            made.folder = Some(around);
        }
        let path = folder.join(&name);
        let written = File::create_new(&path).and_then(|mut file| {
            made.file = Some(path);
            file.write_all(text.as_bytes())
        });
        match written {
            Ok(()) => Ok(made),
            Err(error) => {
                made.take_back();
                Err(trouble(error))
            }
        }
    }
}

/// A link counts, wherever it leads.
fn is_there(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Stands above the first lines of a new Python step.
const HOW_TO_SET: &str = "\
# To try other values without changing the code, give `run` a parameter for each, such as
# `days: int = 7`. You can then change them on the card of this step.
";

struct Edit {
    folder: PathBuf,
    file: DocumentMut,
    /// As they were before.
    nodes: Vec<Node>,
    code: Option<NewCode>,
}

impl Edit {
    fn apply(&mut self, change: &Change) -> Result<(), String> {
        match change {
            Change::AddStep { name, kind, from } => self.add_step(name, *kind, from.as_ref()),
            Change::AddData { name, data } => {
                self.check_new(name)?;
                self.add(name, &[("data", data.trim().into())])
            }
            Change::Connect { step, from, input } => self.connect(step, from, input.as_deref()),
            Change::Disconnect { step, input, from } => {
                self.disconnect(step, input.as_deref(), from)
            }
            Change::Input {
                step,
                input,
                name,
                from,
            } => self.set_input(step, input, name, from),
            Change::Rename { step, name } => self.rename(step, name),
            Change::Delete { step } => self.delete(step),
            Change::Give {
                step,
                result,
                name,
                kind,
            } => self.give(step, result.as_deref(), name, kind),
            Change::GiveNot { step, result } => self.give_not(step, result),
            Change::Set {
                step,
                setting,
                name,
                value,
            } => self.set(step, setting.as_deref(), name, value.as_deref()),
            Change::Unset { step, setting } => {
                self.node(step)?;
                let settings = self.table(step)?.get_mut(SETTINGS);
                let settings = settings.and_then(Item::as_table_like_mut);
                let gone = settings.and_then(|settings| settings.remove(setting));
                gone.ok_or_else(|| format!("`{step}` has no setting `{}`", visible(setting)))?;
                self.tidy(step, SETTINGS)?;
                self.unmention(step, setting)
            }
            Change::Turn { step, name, value } => self.turn(step, name, value.as_deref()),
            Change::May { step, what, is_on } => self.may(step, *what, *is_on),
            Change::Locate { step, data } => {
                let table = self.table(step)?;
                let old = table.get_mut("data").and_then(Item::as_value_mut);
                let old = old.ok_or_else(|| format!("`{step}` is no data"))?;
                put(old, data.trim().into());
                Ok(())
            }
        }
    }

    fn node(&self, step: &str) -> Result<&Node, String> {
        let node = self.nodes.iter().find(|node| node.name == step);
        node.ok_or_else(|| format!("There is no step `{}`", visible(step)))
    }

    fn all(&mut self) -> Result<&mut dyn TableLike, String> {
        let nodes = self.file.get_mut(NODES);
        let nodes = nodes.and_then(Item::as_table_like_mut);
        nodes.ok_or_else(|| format!("`{NODES}` in {FILE} is not a table"))
    }

    fn table(&mut self, step: &str) -> Result<&mut dyn TableLike, String> {
        let table = self.all()?.get_mut(step);
        let table = table.and_then(Item::as_table_like_mut);
        table.ok_or_else(|| format!("There is no step `{}`", visible(step)))
    }

    /// A name that nobody has. What a language reserves is found when the project is read.
    fn check_new(&mut self, name: &str) -> Result<(), String> {
        check_name(name)?;
        let nodes = self.file.get(NODES).and_then(Item::as_table_like);
        match nodes.is_some_and(|nodes| nodes.contains_key(name)) {
            true => Err(format!("There is a step `{name}` already")),
            false => Ok(()),
        }
    }

    /// At the end of the file.
    fn add(&mut self, name: &str, what: &[(&str, Value)]) -> Result<(), String> {
        if self.file.get(NODES).is_none() {
            let mut nodes = Table::new();
            nodes.set_implicit(true);
            self.file.insert(NODES, Item::Table(nodes));
        }
        let is_inline = self.file.get(NODES).is_some_and(Item::is_value);
        let mut table = Table::new();
        for (key, value) in what {
            table.insert(key, Item::Value(value.clone()));
        }
        let item = match is_inline {
            true => Item::Value(Value::InlineTable(table.into_inline_table())),
            false => {
                table.decor_mut().set_prefix("\n");
                Item::Table(table)
            }
        };
        self.all()?.insert(name, item);
        if let Some(nodes) = self.file.get_mut(NODES).and_then(Item::as_inline_table_mut) {
            nodes.fmt();
        }
        Ok(())
    }

    /// A file for the code of a new step, that no other step names. One that had this name
    /// before can still use its file.
    fn free_file(&self, name: &str, ending: &str, fits: impl Fn(&String) -> bool) -> String {
        let named: BTreeSet<String> = self.nodes.iter().flat_map(project::named_by).collect();
        let files = [String::new()]
            .into_iter()
            .chain((2..).map(|number| format!("_{number}")))
            .map(|more| format!("{CODE}/{name}{more}.{ending}"));
        let is_free = |file: &String| !named.iter().any(|named| files::is_same(named, file));
        let mut free = files.filter(|file| is_free(file) && fits(file));
        free.next().unwrap_or_default()
    }

    fn add_step(&mut self, name: &str, kind: NewKind, from: Option<&From>) -> Result<(), String> {
        self.check_new(name)?;
        let from = from.map(|from| self.source(from)).transpose()?;
        let input = from.as_ref().and_then(|from| from.input.as_ref());
        let input = input.map(|(name, kind)| (&name[..], kind));
        let ending = match kind {
            NewKind::Sql => "sql",
            NewKind::Python => "py",
            NewKind::Program if cfg!(windows) => "ps1",
            NewKind::Program => "sh",
        };
        let file = self.free_file(name, ending, |_| true);
        let mut what: Vec<(&str, Value)> = Vec::new();
        let text = match kind {
            NewKind::Sql => {
                what.push(("code", (&file[..]).into()));
                match input {
                    Some((input, _)) => format!("SELECT * FROM {input}\n"),
                    None => "SELECT 1 AS n\n".to_owned(),
                }
            }
            NewKind::Python => {
                what.push(("code", (&file[..]).into()));
                let code = match input {
                    Some((input, kind)) if kind.is_table() || *kind == Type::Value => {
                        format!("def run({input}):\n    return {input}\n")
                    }
                    Some((input, _)) => format!("def run({input}):\n    return {input}.name\n"),
                    None => "def run():\n    return \"hello\"\n".to_owned(),
                };
                format!("{HOW_TO_SET}{code}")
            }
            NewKind::Program => {
                let start: &[&str] = match cfg!(windows) {
                    true => &[
                        "powershell",
                        "-NoProfile",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-File",
                    ],
                    false => &["bash"],
                };
                let mut run: Array = start.iter().copied().collect();
                run.push(&file[..]);
                if let Some((input, _)) = input {
                    run.push(format!("{{{input}}}"));
                }
                what.push((RUN, run.into()));
                match (input, cfg!(windows)) {
                    (None, true) => "Write-Output 'hello'\n".to_owned(),
                    (None, false) => "echo hello\n".to_owned(),
                    (Some((input, _)), true) => format!(
                        "# The first word after the script is `{input}`.\nWrite-Output $args[0]\n"
                    ),
                    (Some((input, _)), false) => {
                        format!("# $1 is `{input}`.\necho \"$1\"\n")
                    }
                }
            }
        };
        if let Some(from) = &from {
            let list: Array = [&from.text[..]].into_iter().collect();
            let key = if input.is_some() { INPUTS } else { AFTER };
            what.push((key, list.into()));
        }
        match kind {
            NewKind::Sql => {}
            NewKind::Python if input.is_some_and(|(_, kind)| kind.is_table()) => {}
            NewKind::Python => what.push((GIVES, "value".into())),
            NewKind::Program => what.push((GIVES, "txt".into())),
        }
        self.code = Some(NewCode { name: file, text });
        self.add(name, &what)
    }

    /// What to write for the start of a wire.
    fn source(&self, from: &From) -> Result<Source, String> {
        let node = self.node(&from.step)?;
        let gives = match &node.kind {
            Kind::Command(command) => command.outputs(),
            Kind::Data(location) => {
                let kind = Type::File(crate::recipe::format_of(location));
                [(OUTPUT.to_owned(), kind)].into()
            }
            Kind::Sql { choice, .. } => single(*choice),
            Kind::Remote(remote) => single(remote.choice),
        };
        let step = &from.step;
        if gives.get(OUTPUT) == Some(&Type::Choice) {
            let answer = from.result.as_deref().and_then(Answer::parse);
            let text = match answer {
                Some(answer) => format!("{step}.{answer}"),
                None => {
                    return Err(format!(
                        "`{step}` is a choice, so pull the wire from its yes or its no"
                    ));
                }
            };
            return Ok(Source { text, input: None });
        }
        let is_only = gives.len() == 1;
        let result = match &from.result {
            Some(result) => gives.get_key_value(result),
            None if is_only => gives.iter().next(),
            None => return Err(format!("`{step}` gives several results, so say which one")),
        };
        let (result, kind) =
            result.ok_or_else(|| format!("`{step}` does not give that any more"))?;
        let (text, name) = match is_only {
            true => (step.clone(), step),
            false => (format!("{step}.{result}"), result),
        };
        Ok(Source {
            text,
            input: Some((name.clone(), kind.clone())),
        })
    }

    /// Whether a wire from `from` to `step` would lead back to where it begins.
    fn check_circle(&self, step: &str, from: &str) -> Result<(), String> {
        let mut known = BTreeSet::from([from]);
        let mut open = vec![from];
        while let Some(name) = open.pop() {
            if name == step {
                return Err(match from == step {
                    true => "A step cannot use its own result".to_owned(),
                    false => format!(
                        "That would lead in a circle, because `{from}` needs `{step}` already"
                    ),
                });
            }
            if let Some(node) = self.nodes.iter().find(|node| node.name == name) {
                let inputs = node.inputs.iter().map(|input| &input.node[..]);
                let all = inputs.chain(node.after.iter().map(|after| &after.node[..]));
                open.extend(all.filter(|name| known.insert(name)));
            }
        }
        Ok(())
    }

    fn connect(&mut self, step: &str, from: &From, input: Option<&str>) -> Result<(), String> {
        let source = self.source(from)?;
        self.check_circle(step, &from.step)?;
        if let Kind::Data(_) = self.node(step)?.kind {
            return Err(format!("`{step}` is data, so nothing can lead into it"));
        }
        let Some((name, _)) = source.input else {
            let table = self.table(step)?;
            if table.get(AFTER).is_none() {
                table.insert(AFTER, Item::Value(Array::new().into()));
            }
            let list = table.get_mut(AFTER).and_then(Item::as_array_mut);
            let list = list.ok_or_else(|| format!("`{AFTER}` of `{step}` is not a list"))?;
            if !list.iter().any(|one| one.as_str() == Some(&source.text)) {
                push(list, &source.text);
            }
            return Ok(());
        };
        if let Some(input) = input {
            return self.set_input(step, input, input, from);
        }
        let node = self.node(step)?;
        let mut taken: Vec<&str> = node.inputs.iter().map(|input| &input.name[..]).collect();
        let command = match &node.kind {
            Kind::Command(command) => Some(command),
            _ => None,
        };
        let others = command.into_iter();
        taken.extend(others.flat_map(|command| {
            let names = command.settings.keys().chain(command.gives.keys());
            names.map(String::as_str)
        }));
        let is_free = |name: &String| !taken.contains(&&name[..]);
        let mut names = [name.clone()]
            .into_iter()
            .chain((2..).map(|number| format!("{name}_{number}")));
        let free = names.find(is_free).unwrap_or_default();
        // A script finds it behind the others.
        let has_script = is_script(&node.kind);

        let table = self.table(step)?;
        if table.get(INPUTS).is_none() {
            table.insert(INPUTS, Item::Value(Array::new().into()));
        }
        if free != name {
            name_all(step, table)?;
        }
        match table.get_mut(INPUTS) {
            Some(Item::Value(Value::Array(list))) => push(list, &source.text),
            Some(inputs) => {
                let inputs = inputs.as_table_like_mut();
                let inputs = inputs.ok_or_else(|| odd(INPUTS, step))?;
                inputs.insert(&free, Item::Value(source.text.into()));
                format_inline(table.get_mut(INPUTS));
            }
            None => {}
        }
        if has_script && let Some(run) = table.get_mut(RUN).and_then(Item::as_array_mut) {
            push(run, &format!("{{{free}}}"));
        }
        Ok(())
    }

    fn disconnect(&mut self, step: &str, input: Option<&str>, from: &From) -> Result<(), String> {
        let gone = || "This wire is not there any more".to_owned();
        let Some(name) = input else {
            let has = |after: &&manifest::After| {
                let answer = after.answer.map(|answer| answer.to_string());
                after.node == from.step && answer == from.result
            };
            let node = self.node(step)?;
            node.after.iter().find(has).ok_or_else(gone)?;
            let text = match &from.result {
                Some(answer) => format!("{}.{answer}", from.step),
                None => from.step.clone(),
            };
            let list = self
                .table(step)?
                .get_mut(AFTER)
                .and_then(Item::as_array_mut);
            take(list.ok_or_else(gone)?, &text);
            return self.tidy(step, AFTER);
        };
        let node = self.node(step)?;
        let from_there = |input: &&Input| {
            let is_same = |result: &String| match &from.result {
                Some(wanted) => wanted == result,
                None => true,
            };
            input.name == name
                && input.node == from.step
                && input.output.as_ref().is_none_or(is_same)
        };
        let found = node.inputs.iter().find(from_there).ok_or_else(gone)?;
        let text = text_of(found);
        let is_last = node.sources()[name].len() == 1;
        match self.table(step)?.get_mut(INPUTS) {
            Some(Item::Value(Value::Array(list))) => take(list, &text),
            Some(inputs) => {
                let inputs = inputs.as_table_like_mut().ok_or_else(gone)?;
                if is_last {
                    inputs.remove(name);
                } else if let Some(list) = inputs.get_mut(name).and_then(Item::as_array_mut) {
                    take(list, &text);
                }
            }
            None => return Err(gone()),
        }
        self.tidy(step, INPUTS)?;
        match is_last {
            true => self.unmention(step, name),
            false => Ok(()),
        }
    }

    fn set_input(
        &mut self,
        step: &str,
        input: &str,
        name: &str,
        from: &From,
    ) -> Result<(), String> {
        check_name(name)?;
        let source = self.source(from)?;
        self.check_circle(step, &from.step)?;
        let Some((usual, _)) = source.input else {
            return Err(format!(
                "`{}` is a choice, and no step can read its answer",
                from.step
            ));
        };
        let node = self.node(step)?;
        let Some(place) = node.inputs.iter().position(|found| found.name == input) else {
            return Err(format!("`{step}` has no input `{}`", visible(input)));
        };
        if name != input && node.inputs.iter().any(|found| found.name == name) {
            return Err(format!("`{step}` has an input `{name}` already"));
        }
        let table = self.table(step)?;
        if usual != name {
            name_all(step, table)?;
        }
        match table.get_mut(INPUTS) {
            Some(Item::Value(Value::Array(list))) => {
                let old = list.get_mut(place).ok_or_else(|| odd(INPUTS, step))?;
                put(old, source.text.into());
            }
            Some(inputs) => {
                let inputs = inputs.as_table_like_mut();
                let inputs = inputs.ok_or_else(|| odd(INPUTS, step))?;
                rename_key(inputs, input, name);
                let old = inputs.get_mut(name).and_then(Item::as_value_mut);
                put(old.ok_or_else(|| odd(INPUTS, step))?, source.text.into());
                format_inline(table.get_mut(INPUTS));
            }
            None => {}
        }
        self.mention(step, input, name)
    }

    fn rename(&mut self, step: &str, name: &str) -> Result<(), String> {
        self.node(step)?;
        if step == name {
            return Ok(());
        }
        self.check_new(name)?;
        rename_key(self.all()?, step, name);
        if let Some(nodes) = self.file.get_mut(NODES) {
            format_inline(Some(nodes));
        }
        let new = |text: &str| match text.split_once('.') {
            None if text == step => Some(name.to_owned()),
            Some((node, result)) if node == step => Some(format!("{name}.{result}")),
            _ => None,
        };
        self.point_to(new)
    }

    /// Changes the start of wires, wherever `new` gives something for it. Every input keeps
    /// its name.
    fn point_to(&mut self, new: impl Fn(&str) -> Option<String>) -> Result<(), String> {
        for node in self.nodes.clone() {
            let texts = node.inputs.iter().map(|input| (input, text_of(input)));
            let changed: Vec<(&Input, String)> = texts
                .filter_map(|(input, text)| Some((input, new(&text)?)))
                .collect();
            let waits = node.after.iter().any(|after| {
                let answer = after
                    .answer
                    .map(|answer| format!("{}.{answer}", after.node));
                new(&answer.unwrap_or_else(|| after.node.clone())).is_some()
            });
            if changed.is_empty() && !waits {
                continue;
            }
            // It can be the one with the new name.
            let own = new(&node.name).unwrap_or_else(|| node.name.clone());
            let Ok(table) = self.table(&own) else {
                continue;
            };
            let has_other_name = |(input, text): &(&Input, String)| {
                input.name != text.rsplit('.').next().unwrap_or_default()
            };
            if changed.iter().any(has_other_name) {
                name_all(&own, table)?;
            }
            for key in [INPUTS, AFTER] {
                if let Some(item) = table.get_mut(key) {
                    replace_texts(item, &new);
                }
            }
        }
        Ok(())
    }

    fn delete(&mut self, step: &str) -> Result<(), String> {
        self.node(step)?;
        let uses = |node: &&Node| {
            let inputs = node.inputs.iter().map(|input| &input.node);
            let mut all = inputs.chain(node.after.iter().map(|after| &after.node));
            all.any(|from| from == step)
        };
        let users = self.nodes.iter().filter(uses);
        let users: Vec<String> = users.map(|node| format!("`{}`", node.name)).collect();
        let (last, others) = match users.split_last() {
            Some(users) => users,
            None => {
                self.all()?.remove(step);
                return Ok(());
            }
        };
        let (wire, uses) = match others.is_empty() {
            true => ("that wire", "uses"),
            false => ("those wires", "use"),
        };
        let users = match others.is_empty() {
            true => last.clone(),
            false => format!("{} and {last}", others.join(", ")),
        };
        Err(format!(
            "{users} still {uses} `{step}`. Remove {wire} first."
        ))
    }

    fn give(
        &mut self,
        step: &str,
        result: Option<&str>,
        name: &str,
        kind: &str,
    ) -> Result<(), String> {
        check_name(name)?;
        let has_script = is_script(&self.node(step)?.kind);
        let (gives, is_sql) = match &self.node(step)?.kind {
            // One that says nothing about it gives a table.
            Kind::Command(command) => (command.outputs(), false),
            Kind::Sql { .. } | Kind::Remote(_) => (single(false), true),
            Kind::Data(_) => return Err(format!("`{step}` is data")),
        };
        if let Some(result) = result
            && !gives.contains_key(result)
        {
            return Err(format!("`{step}` has no result `{}`", visible(result)));
        }
        if result != Some(name) && gives.contains_key(name) {
            return Err(format!("`{step}` has a result `{name}` already"));
        }
        if is_sql {
            if result != Some(OUTPUT) || name != OUTPUT {
                return Err("SQL gives one result, and it has no name of its own".to_owned());
            }
            let table = self.table(step)?;
            match kind {
                "table" => drop(table.remove(GIVES)),
                _ => drop(table.insert(GIVES, Item::Value(kind.into()))),
            }
            return Ok(());
        }
        let table = self.table(step)?;
        let is_single = name == OUTPUT && gives.keys().all(|other| Some(&other[..]) == result);
        let is_text = table.get(GIVES).is_none_or(Item::is_str);
        if is_single && is_text {
            match table.get_mut(GIVES).and_then(Item::as_value_mut) {
                Some(old) => put(old, kind.into()),
                None => drop(table.insert(GIVES, Item::Value(kind.into()))),
            }
            return Ok(());
        }
        let only = gives.keys().next().filter(|_| gives.len() == 1).cloned();
        if is_text {
            let mut named = InlineTable::new();
            for (name, kind) in gives {
                named.insert(name, String::from(kind).into());
            }
            table.insert(GIVES, Item::Value(named.into()));
        }
        let named = table.get_mut(GIVES).and_then(Item::as_table_like_mut);
        let named = named.ok_or_else(|| odd(GIVES, step))?;
        if let Some(result) = result {
            rename_key(named, result, name);
        }
        match named.get_mut(name).and_then(Item::as_value_mut) {
            Some(old) => put(old, kind.into()),
            None => drop(named.insert(name, Item::Value(kind.into()))),
        }
        format_inline(table.get_mut(GIVES));
        let Some(result) = result else {
            // A script is told where to write it. What it prints stays the other one.
            if has_script && let Some(run) = table.get_mut(RUN).and_then(Item::as_array_mut) {
                push(run, &format!("{{{name}}}"));
            }
            // Whoever read the only one has to say now which one that is.
            return match only {
                Some(only) => {
                    self.point_to(|text| (text == step).then(|| format!("{step}.{only}")))
                }
                None => Ok(()),
            };
        };
        if result == name {
            return Ok(());
        }
        self.mention(step, result, name)?;
        let old = format!("{step}.{result}");
        self.point_to(|text| (text == old).then(|| format!("{step}.{name}")))
    }

    fn give_not(&mut self, step: &str, result: &str) -> Result<(), String> {
        let named = self.table(step)?.get_mut(GIVES);
        let named = named.and_then(Item::as_table_like_mut);
        let gone = named.and_then(|named| named.remove(result));
        gone.ok_or_else(|| format!("`{step}` has to give something"))?;
        format_inline(self.table(step)?.get_mut(GIVES));
        self.unmention(step, result)
    }

    fn set(
        &mut self,
        step: &str,
        setting: Option<&str>,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), String> {
        check_name(name)?;
        let Kind::Command(command) = &self.node(step)?.kind else {
            return Err("Only Python steps and programs have settings".to_owned());
        };
        if setting != Some(name) && command.settings.contains_key(name) {
            return Err(format!("`{step}` has a setting `{name}` already"));
        }
        let is_script = is_script(&self.node(step)?.kind);
        let value = value.map(read_value);
        let table = self.table(step)?;
        if table.get(SETTINGS).is_none() {
            table.insert(SETTINGS, Item::Value(InlineTable::new().into()));
        }
        let settings = table.get_mut(SETTINGS).and_then(Item::as_table_like_mut);
        let settings = settings.ok_or_else(|| odd(SETTINGS, step))?;
        match setting {
            Some(setting) => {
                if !settings.contains_key(setting) {
                    return Err(format!("`{step}` has no setting `{}`", visible(setting)));
                }
                rename_key(settings, setting, name);
                let old = settings.get_mut(name).and_then(Item::as_value_mut);
                let old = old.ok_or_else(|| odd(SETTINGS, step))?;
                if let Some(value) = value {
                    put(old, value);
                }
            }
            None => {
                let value = value.ok_or_else(|| format!("`{name}` needs a value"))?;
                settings.insert(name, Item::Value(value));
            }
        }
        format_inline(table.get_mut(SETTINGS));
        match setting {
            Some(setting) => self.mention(step, setting, name),
            None => {
                let run = self.table(step)?.get_mut(RUN).and_then(Item::as_array_mut);
                if let Some(run) = run.filter(|_| is_script) {
                    push(run, &format!("{{{name}}}"));
                }
                Ok(())
            }
        }
    }

    fn turn(&mut self, step: &str, name: &str, value: Option<&str>) -> Result<(), String> {
        let node = self.node(step)?;
        let knobs = Finder::default().find(&self.folder, &Scout::default(), node);
        let mut knobs = knobs.into_iter();
        let knob = knobs.find(|knob| knob.name == name);
        let knob = knob.ok_or_else(|| format!("`{step}` has no setting `{}`", visible(name)))?;
        let value = knob.fitting(value)?;
        match knob.at.clone() {
            At::Setting { kinds } => match value {
                Some(value) => {
                    let value = value_for(&knob, &kinds, &value);
                    let table = self.table(step)?;
                    if table.get(SETTINGS).is_none() {
                        table.insert(SETTINGS, Item::Value(InlineTable::new().into()));
                    }
                    let settings = table.get_mut(SETTINGS).and_then(Item::as_table_like_mut);
                    let settings = settings.ok_or_else(|| odd(SETTINGS, step))?;
                    match settings.get_mut(name).and_then(Item::as_value_mut) {
                        Some(old) => put(old, value),
                        None => drop(settings.insert(name, Item::Value(value))),
                    }
                    format_inline(table.get_mut(SETTINGS));
                    Ok(())
                }
                None => {
                    let settings = self.table(step)?.get_mut(SETTINGS);
                    if let Some(settings) = settings.and_then(Item::as_table_like_mut) {
                        settings.remove(name);
                        self.tidy(step, SETTINGS)?;
                    }
                    Ok(())
                }
            },
            At::Words { words, is_script } => {
                let run = self.table(step)?.get_mut(RUN).and_then(Item::as_array_mut);
                write_option(
                    run.ok_or_else(|| odd(RUN, step))?,
                    name,
                    words,
                    is_script,
                    value.as_deref(),
                );
                Ok(())
            }
        }
    }

    fn may(&mut self, step: &str, what: Right, is_on: bool) -> Result<(), String> {
        let word = match what {
            Right::Network => NETWORK,
            Right::Gpu => GPU,
        };
        let table = self.table(step)?;
        if table.get(ALLOW).is_none() {
            table.insert(ALLOW, Item::Value(Array::new().into()));
        }
        let list = table.get_mut(ALLOW).and_then(Item::as_array_mut);
        let list = list.ok_or_else(|| odd(ALLOW, step))?;
        take(list, word);
        if is_on {
            push(list, word);
        }
        self.tidy(step, ALLOW)
    }

    /// Takes away what is empty now.
    fn tidy(&mut self, step: &str, key: &str) -> Result<(), String> {
        let table = self.table(step)?;
        let is_empty = table.get(key).is_some_and(|item| {
            let list = item.as_array().map(Array::is_empty);
            list.or_else(|| Some(item.as_table_like()?.is_empty())) == Some(true)
        });
        match is_empty {
            true => drop(table.remove(key)),
            false => format_inline(table.get_mut(key)),
        }
        Ok(())
    }

    /// The words that start a program call it by its new name.
    fn mention(&mut self, step: &str, old: &str, new: &str) -> Result<(), String> {
        let run = self.table(step)?.get_mut(RUN).and_then(Item::as_array_mut);
        for word in run.into_iter().flat_map(Array::iter_mut) {
            if let Some(text) = word.as_str().map(|text| mentioning(text, old, new)) {
                put(word, text.into());
            }
        }
        Ok(())
    }

    /// Words that are only about it go. Others are a reason to refuse, which is found later.
    fn unmention(&mut self, step: &str, name: &str) -> Result<(), String> {
        let run = self.table(step)?.get_mut(RUN).and_then(Item::as_array_mut);
        if let Some(run) = run {
            let whole = format!("{{{name}}}");
            let start = format!("{{{name}.");
            let is_about = |word: &Value| {
                let word = word.as_str().unwrap_or_default();
                word == whole || word.starts_with(&start) && word.find('}') == Some(word.len() - 1)
            };
            let places: Vec<usize> = (0..run.len())
                .filter(|place| run.get(*place).is_some_and(is_about))
                .collect();
            for place in places.into_iter().rev() {
                remove_at(run, place);
            }
        }
        Ok(())
    }
}

struct Source {
    text: String,
    /// The usual name of an input for it, and what it brings. Nothing if a step only waits.
    input: Option<(String, Type)>,
}

/// Whether it starts a script of the project, which gets everything as words.
fn is_script(kind: &Kind) -> bool {
    match kind {
        Kind::Command(command) => {
            command.python.is_none() && command.run.iter().any(|word| is_code(word))
        }
        _ => false,
    }
}

fn single(is_choice: bool) -> BTreeMap<String, Type> {
    let kind = match is_choice {
        true => Type::Choice,
        false => Type::Table,
    };
    [(OUTPUT.to_owned(), kind)].into()
}

fn check_name(name: &str) -> Result<(), String> {
    if !is_valid_name(name) {
        return Err(
            "A name has only lowercase letters, digits and `_`, and starts with a letter"
                .to_owned(),
        );
    }
    match files::is_device(name) {
        true => Err(format!("Windows keeps the name `{name}` for itself")),
        false => Ok(()),
    }
}

fn odd(key: &str, step: &str) -> String {
    format!("`{key}` of `{step}` is written in a way that the board cannot change. Use {FILE}")
}

fn text_of(input: &Input) -> String {
    match &input.output {
        Some(output) => format!("{}.{output}", input.node),
        None => input.node.clone(),
    }
}

/// `["a", "b.c"]` becomes `{ a = "a", c = "b.c" }`, so that an input can have any name.
fn name_all(step: &str, table: &mut dyn TableLike) -> Result<(), String> {
    let Some(inputs) = table.get_mut(INPUTS) else {
        return Ok(());
    };
    let Some(list) = inputs.as_array() else {
        return Ok(());
    };
    // There is no place for them on one line.
    if list.to_string().contains('#') {
        return Err(format!(
            "The inputs of `{step}` have comments, which would be lost. Change them in {FILE}"
        ));
    }
    let mut named = InlineTable::new();
    for text in list.iter().filter_map(Value::as_str) {
        let name = text.rsplit('.').next().unwrap_or(text);
        named.insert(name, text.into());
    }
    *inputs = Item::Value(named.into());
    Ok(())
}

/// The same place, with the same around it.
fn put(old: &mut Value, mut new: Value) {
    *new.decor_mut() = old.decor().clone();
    *old = new;
}

/// What is written behind an entry on its own line, and the rest.
fn split_line(text: &str) -> (&str, &str) {
    text.split_at(text.find('\n').unwrap_or(text.len()))
}

fn prefix_of(value: &Value) -> String {
    let prefix = value.decor().prefix().and_then(|prefix| prefix.as_str());
    prefix.unwrap_or_default().to_owned()
}

/// Behind the others, and written like the last one of them.
fn push(list: &mut Array, text: &str) {
    let last = list.len().checked_sub(1);
    let prefix = last.and_then(|last| list.get(last)).map(prefix_of);
    let prefix = prefix.unwrap_or_default();
    let mut new = Value::from(text);
    // Comments in front of the last one are about that one.
    let Some(line) = prefix.rfind('\n').map(|start| &prefix[start..]) else {
        return list.push(new);
    };
    // What stands behind the last one: after its comma, or without one.
    let mut end = list.trailing().as_str().unwrap_or_default().to_owned();
    if let Some(last) = last.and_then(|last| list.get_mut(last)) {
        let suffix = last.decor().suffix().and_then(|suffix| suffix.as_str());
        end = suffix.unwrap_or_default().to_owned() + &end;
        last.decor_mut().set_suffix("");
    }
    let (comment, rest) = split_line(&end);
    new.decor_mut().set_prefix(format!("{comment}{line}"));
    list.push_formatted(new);
    list.set_trailing(rest);
    list.set_trailing_comma(true);
}

fn take(list: &mut Array, text: &str) {
    let place = list.iter().position(|one| one.as_str() == Some(text));
    if let Some(place) = place {
        remove_at(list, place);
    }
}

/// Its comment goes along, and the one of the entry before it stays.
fn remove_at(list: &mut Array, place: usize) {
    let own = prefix_of(&list.remove(place));
    let (before, _) = split_line(&own);
    let without = |behind: &str| match split_line(behind) {
        (_, "") => None,
        (_, rest) => Some(format!("{before}{rest}")),
    };
    match list.get_mut(place) {
        Some(next) => {
            let is_first = place == 0;
            let prefix = without(&prefix_of(next)).or_else(|| is_first.then(|| own.clone()));
            if let Some(prefix) = prefix {
                next.decor_mut().set_prefix(prefix);
            }
        }
        None => {
            if let Some(end) = without(list.trailing().as_str().unwrap_or_default()) {
                list.set_trailing(end);
            }
        }
    }
}

/// A new name at the same place.
fn rename_key(table: &mut dyn TableLike, old: &str, new: &str) {
    if old == new {
        return;
    }
    let names: Vec<String> = table.iter().map(|(name, _)| name.to_owned()).collect();
    let start = names.iter().position(|name| name == old);
    // The ones after it go to the end again, one by one.
    for name in names.into_iter().skip(start.unwrap_or(usize::MAX)) {
        let key = table.get_key_value(&name).map(|(key, _)| key.clone());
        let (Some(key), Some(item)) = (key, table.remove(&name)) else {
            continue;
        };
        let name = if name == old { new } else { &name };
        table.insert(name, item);
        if let Some(mut now) = table.key_mut(name) {
            *now.leaf_decor_mut() = key.leaf_decor().clone();
        }
    }
}

/// On one line there is one way to write it, whatever was there before.
fn format_inline(item: Option<&mut Item>) {
    if let Some(table) = item.and_then(Item::as_inline_table_mut)
        && !table.to_string().contains('#')
    {
        table.fmt();
    }
}

fn replace_texts(item: &mut Item, new: &impl Fn(&str) -> Option<String>) {
    if let Some(value) = item.as_value_mut() {
        return replace_text(value, new);
    }
    if let Some(table) = item.as_table_like_mut() {
        for (_, item) in table.iter_mut() {
            replace_texts(item, new);
        }
    }
}

fn replace_text(value: &mut Value, new: &impl Fn(&str) -> Option<String>) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(|value| replace_text(value, new)),
        Value::InlineTable(table) => {
            for (_, value) in table.iter_mut() {
                replace_text(value, new);
            }
        }
        _ => {
            if let Some(new) = value.as_str().and_then(new) {
                put(value, new.into());
            }
        }
    }
}

/// `--days={days}` with another name. `{{days}}` is plain text.
fn mentioning(word: &str, old: &str, new: &str) -> String {
    let start = format!("{{{old}");
    let mut done = String::new();
    let mut rest = word;
    while let Some(place) = rest.find(&start) {
        let (before, after) = rest.split_at(place);
        let after = &after[start.len()..];
        done.push_str(before);
        done.push('{');
        let is_plain = done.ends_with("{{");
        let is_whole = after.starts_with(['}', '.']);
        done.push_str(if is_whole && !is_plain { new } else { old });
        rest = after;
    }
    done + rest
}

/// `7`, `0.50`, `true` and `"text"` as in the project file. Everything else is text.
/// A setting as somebody types it, so that it stays the same if it is written again: the text
/// `7` needs quotes, or it would be a number. What nobody can see is written out.
pub fn as_typed(setting: &Setting) -> String {
    let text = &setting.text;
    let is_same = || matches!(read_value(text), Value::String(read) if read.value() == text);
    if setting.kind != "text" || (!text.contains(is_unseen) && is_same()) {
        return text.clone();
    }
    let mut typed = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => typed.extend(['\\', c]),
            c if is_unseen(c) => typed += &format!("\\U{:08X}", u32::from(c)),
            c => typed.push(c),
        }
    }
    typed + "\""
}

/// What fits this one, as a value of the right kind.
fn value_for(knob: &Knob, kinds: &[&str], value: &str) -> Value {
    let is_text = match &knob.takes {
        Takes::OneOf(all) => {
            let at = all.iter().position(|one| one == value);
            // Without a word about it, the text in the project file stays one.
            at.and_then(|at| kinds.get(at))
                .is_none_or(|kind| *kind == "text")
        }
        takes => *takes == Takes::Text,
    };
    if is_text {
        return value.into();
    }
    match read_value(value) {
        // The code asked for one with a point. If it says nothing, the one that is there may
        // have to stay whole.
        Value::Integer(whole) if knob.takes == Takes::Number && kinds != ["integer"] => {
            (*whole.value() as f64).into()
        }
        value => value,
    }
}

/// Changes an option in a command line, or takes it out.
fn write_option(run: &mut Array, name: &str, words: Words, is_script: bool, value: Option<&str>) {
    let whole = |value: &str| format!("{name}={}", escaped(value));
    let set = |run: &mut Array, at: usize, text: String| {
        if let Some(old) = run.get_mut(at) {
            put(old, text.into());
        }
    };
    let is_negative = |text: &str| text.starts_with('-');
    let was_negative = |at: usize| run.get(at).and_then(Value::as_str).is_some_and(is_negative);
    // It would look like another option. A short name of an unknown program would take the `=`
    // for a part of the value, and one that has such a value already can do it.
    let joins = |at: usize| (is_script || name.starts_with("--")) && !was_negative(at);
    match (words, value) {
        (Words::Next(at), Some(value)) if is_negative(value) && joins(at) => {
            set(run, at - 1, whole(value));
            remove_at(run, at);
        }
        (Words::Next(at), Some(value)) => set(run, at, escaped(value)),
        (Words::Next(at), None) => {
            remove_at(run, at);
            remove_at(run, at - 1);
        }
        (Words::Whole(at), Some(value)) => {
            let word = run.get(at).and_then(Value::as_str).unwrap_or_default();
            // It can have a shorter name there.
            let own = word.split_once('=').map_or(name, |(own, _)| own).to_owned();
            set(run, at, format!("{own}={}", escaped(value)));
        }
        (Words::Whole(at), None) => remove_at(run, at),
        (Words::New, Some(value)) if value.starts_with('-') => push(run, &whole(value)),
        (Words::New, Some(value)) => {
            push(run, name);
            push(run, &escaped(value));
        }
        (Words::New, None) => {}
        (Words::Flag { on, off, is_at }, value) => {
            let word = match value {
                Some("true") => Some(on),
                Some(_) => off,
                None => None,
            };
            match (word, is_at) {
                (Some(word), Some(at)) => set(run, at, word),
                (Some(word), None) => push(run, &word),
                (None, Some(at)) => remove_at(run, at),
                (None, None) => {}
            }
        }
    }
}

fn read_value(text: &str) -> Value {
    let text = text.trim();
    match text.parse::<Value>() {
        Ok(
            value @ (Value::String(_) | Value::Integer(_) | Value::Float(_) | Value::Boolean(_)),
        ) => value,
        _ => text.into(),
    }
}
