//! Runs nodes. Knows nothing about DuckDB: anything that implements `Engine`
//! can do the work.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};

use crate::command::{Command, OUTPUT, Part, Type, parts, table_format};
use crate::files::{self, Look};
use crate::manifest::FILE;
use crate::problem::{Problem, line_at};
use crate::program::{self, Program};
use crate::project::{Input, Kind, Node, Project};
use crate::recipe::{self, Data, Recipe};
use crate::store::{Draft, Saved, SavedResult, Store};

/// Something that can run SQL.
pub trait Engine {
    /// Runs the job and leaves its result in `job.output`. Setting `stop` to
    /// true ends it early.
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure>;

    /// A text that changes when the remote file does, or `None` if its server
    /// does not say.
    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Result<Option<String>, Failure>;
}

/// One piece of SQL and everything it may touch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub sql: String,
    pub inputs: Vec<JobInput>,
    /// Where the result goes.
    pub output: PathBuf,
    pub format: Format,
    /// A folder for data that does not fit in memory.
    pub spill: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    /// A DuckDB file with one table, `result`. It keeps every type exactly.
    DuckDb,
    /// With the column names in the first line.
    Csv,
    Parquet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobInput {
    /// The table name the SQL uses.
    pub name: String,
    pub source: Source,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Source {
    /// A path or address.
    Csv(String),
    Parquet(String),
    /// The output of an earlier job.
    Saved(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub message: String,
    /// The byte in the SQL that caused it, if known.
    pub offset: Option<usize>,
}

impl Failure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            offset: None,
        }
    }
}

/// Runs one node and saves its results under `recipe`. The results of its
/// inputs must be saved already. `data` and `recipe` are from before the run.
pub fn node(
    project: &Project,
    node: &Node,
    data: &Data,
    recipe: &Recipe,
    store: &Store,
    engine: &dyn Engine,
    stop: &AtomicBool,
) -> Result<Saved, Problem> {
    let run = Run {
        project,
        node,
        data,
        recipe,
        store,
        engine,
        stop,
    };
    let problem =
        |message: String| Problem::new(FILE, node.line, format!("node `{}`: {message}", node.name));
    let draft = store
        .draft()
        .map_err(|error| problem(format!("could not write to `.cakrawala`: {error}")))?;
    match &node.kind {
        Kind::Sql(path) => run.sql(path, &draft)?,
        Kind::Command(command) => run.command(command, &draft).map_err(problem)?,
        Kind::Data(_) => return Err(problem("data does not need to run".to_owned())),
        Kind::Python(_) => {
            return Err(problem("Python nodes cannot run yet".to_owned()));
        }
    }
    run.nothing_changed().map_err(problem)?;
    store
        .save(recipe, draft, &project.outputs[&node.name])
        .map_err(|error| problem(format!("could not save the result: {error}")))
}

/// Everything about one run of one node.
struct Run<'a> {
    project: &'a Project,
    node: &'a Node,
    data: &'a Data,
    recipe: &'a Recipe,
    store: &'a Store,
    engine: &'a dyn Engine,
    stop: &'a AtomicBool,
}

impl Run<'_> {
    fn sql(&self, path: &str, draft: &Draft) -> Result<(), Problem> {
        let code = &self.project.code[&self.node.name].text;
        let input = |input: &Input| {
            Ok(JobInput {
                name: input.name.clone(),
                source: self.table(input)?,
            })
        };
        let inputs: Result<_, String> = self.node.inputs.iter().map(input).collect();
        let job = Job {
            sql: code.clone(),
            inputs: inputs.map_err(|message| {
                let message = format!("node `{}`: {message}", self.node.name);
                Problem::new(FILE, self.node.line, message)
            })?,
            output: draft.result(OUTPUT, &Type::Table),
            format: Format::DuckDb,
            spill: draft.file("spill"),
        };
        self.engine.run(&job, self.stop).map_err(|failure| {
            let line = failure.offset.map(|offset| line_at(code, offset));
            Problem::new(path, line, failure.message)
        })
    }

    fn command(&self, command: &Command, draft: &Draft) -> Result<(), String> {
        let name = &command.run[0];
        let path = program::find(&self.project.folder, name)?;
        // What each `{name}` in the arguments stands for.
        let mut texts: BTreeMap<(&str, Option<&str>), OsString> = BTreeMap::new();
        for (setting, value) in &command.settings {
            texts.insert((setting, None), value.into());
        }
        for (output, kind) in &command.gives {
            let path = draft.result(output, kind);
            if *kind == Type::Folder {
                std::fs::create_dir(&path)
                    .map_err(|error| format!("could not make a folder: {error}"))?;
            }
            texts.insert((output, None), path.into());
        }
        let mut stdin = None;
        for input in &self.node.inputs {
            if !command.is_mentioned(&input.name) {
                stdin = Some(self.file(input, None, draft)?);
            }
            for mention in command.mentions().filter(|found| found.name == input.name) {
                let mut text = self.file(input, mention.format, draft)?.into_os_string();
                if *self.project.source(input).1 == Type::Value {
                    text = read_value(Path::new(&text))?.into();
                }
                texts.insert((mention.name, mention.format), text);
            }
        }
        let fill = |argument: &String| {
            let mut filled = OsString::new();
            for part in parts(argument) {
                match part {
                    Part::Text(text) => filled.push(text),
                    Part::Mention(mention) => {
                        filled.push(&texts[&(mention.name, mention.format)]);
                    }
                }
            }
            filled
        };
        let arguments: Vec<OsString> = command.run[1..].iter().map(fill).collect();
        let printed = command
            .gives
            .iter()
            .find(|(output, _)| !command.is_mentioned(output))
            .map(|(output, kind)| draft.result(output, kind));
        let before = self.saved_inputs()?;
        let ended = Program {
            path: &path,
            arguments: &arguments,
            folder: &self.project.folder,
            stdin: stdin.as_deref(),
            stdout: printed.as_deref(),
            log: &draft.file("log"),
        }
        .run(self.stop)
        .map_err(|message| match &message[..] {
            "stopped" => message,
            _ => format!("`{name}`: {message}"),
        });
        // Also after a failure, because the damage is done either way.
        let damaged = self.discard_changed(before)?;
        ended?;
        if let Some(input) = damaged {
            return Err(format!(
                "`{name}` changed its input `{input}`, so the result was not saved; let it work on a copy"
            ));
        }

        for (output, kind) in &command.gives {
            let path = draft.result(output, kind);
            let checked = match files::size(&path, kind) {
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    Err(format!("`{name}` ended without writing `{{{output}}}`"))
                }
                Err(error) => Err(format!("the result `{output}` cannot be used: {error}")),
                Ok(_) if *kind == Type::Value => read_value(&path).map(|_| ()),
                Ok(_) => Ok(()),
            };
            checked?;
        }
        Ok(())
    }

    /// The saved results this step reads, and how they look now.
    fn saved_inputs(&self) -> Result<Vec<(&str, SavedResult, Look)>, String> {
        let is_saved = |input: &&Input| self.project.data_location(input).is_none();
        let inputs = self.node.inputs.iter().filter(is_saved);
        inputs
            .map(|input| {
                let saved = self.saved(input)?;
                let look = files::look(&saved.path)
                    .map_err(|error| format!("could not read `{}`: {error}", input.name))?;
                Ok((&input.name[..], saved, look))
            })
            .collect()
    }

    /// Deletes the results that do not look the same any more, so that the
    /// steps that made them run again. Returns the name of one, if any.
    fn discard_changed<'n>(
        &self,
        before: Vec<(&'n str, SavedResult, Look)>,
    ) -> Result<Option<&'n str>, String> {
        let mut changed = None;
        for (name, saved, look) in before {
            if files::look(&saved.path).is_ok_and(|now| now == look) {
                continue;
            }
            self.store
                .discard(&saved)
                .map_err(|error| format!("could not delete the damaged `{name}`: {error}"))?;
            changed = Some(name);
        }
        Ok(changed)
    }

    /// An input as something SQL can read.
    fn table(&self, input: &Input) -> Result<Source, String> {
        let (path, format) = match self.project.data_location(input) {
            Some(location) if recipe::is_remote(location) => {
                (location.to_owned(), recipe::format_of(location))
            }
            Some(location) => {
                let path = self.local(location)?.to_string_lossy().into_owned();
                (path, recipe::format_of(location))
            }
            None => {
                let saved = self.saved(input)?;
                match saved.kind {
                    Type::File(ending) => (saved.path.to_string_lossy().into_owned(), ending),
                    _ => return Ok(Source::Saved(saved.path)),
                }
            }
        };
        Ok(match &format[..] {
            "csv" => Source::Csv(path),
            _ => Source::Parquet(path),
        })
    }

    /// An input as a file or folder that a program can open. A table is written
    /// out as CSV, unless the step asks for another format.
    fn file(&self, input: &Input, format: Option<&str>, draft: &Draft) -> Result<PathBuf, String> {
        let kind = self.project.source(input).1;
        let ending = table_format(format);
        if kind.is_table() && *kind != Type::File(ending.to_owned()) {
            let output = draft.file(&format!("in-{}.{ending}", input.name));
            let job = Job {
                sql: format!("FROM \"{}\"", input.name),
                inputs: vec![JobInput {
                    name: input.name.clone(),
                    source: self.table(input)?,
                }],
                output: output.clone(),
                format: match ending {
                    "csv" => Format::Csv,
                    _ => Format::Parquet,
                },
                spill: draft.file("spill"),
            };
            return match self.engine.run(&job, self.stop) {
                Ok(()) => Ok(output),
                Err(failure) if failure.message == "stopped" => Err(failure.message),
                Err(failure) => Err(format!(
                    "could not write `{}` as `{ending}`: {}",
                    input.name, failure.message
                )),
            };
        }
        match self.project.data_location(input) {
            Some(location) => self.local(location),
            None => Ok(self.saved(input)?.path),
        }
    }

    /// Programs work in other folders, so the path has to be complete.
    fn local(&self, location: &str) -> Result<PathBuf, String> {
        let path = self.project.folder.join(location.trim_end_matches('/'));
        std::path::absolute(path).map_err(|error| format!("could not find `{location}`: {error}"))
    }

    fn saved(&self, input: &Input) -> Result<SavedResult, String> {
        let name = &input.name;
        let saved = self
            .recipe
            .input_key(name)
            .map(|key| self.store.get(&key))
            .transpose()
            .map_err(|error| format!("could not read the result of `{name}`: {error}"))?
            .flatten();
        let output = self.project.source(input).0;
        let mut result = saved
            .and_then(|mut saved| saved.results.remove(output))
            .ok_or_else(|| format!("its input `{name}` has no saved result"))?;
        result.path = std::path::absolute(&result.path).map_err(|error| error.to_string())?;
        Ok(result)
    }

    /// A file that changed while it was being read may be half old and half new.
    fn nothing_changed(&self) -> Result<(), String> {
        let folder = &self.project.folder;
        for input in &self.node.inputs {
            let Some(location) = self.project.data_location(input) else {
                continue;
            };
            let before = self.data.recipe(&input.node)?;
            if before.is_unversioned() {
                continue;
            }
            if recipe::data_file(folder, location, self.engine, self.stop)? != *before {
                return Err(format!(
                    "the data of `{}` changed during the run, so the result was not saved",
                    input.node
                ));
            }
        }
        if let Kind::Command(command) = &self.node.kind {
            for (path, hash) in recipe::command_files(folder, command)? {
                if self.recipe.parts().get(&format!("file {path}")) != Some(&hash) {
                    return Err(format!(
                        "`{path}` changed during the run, so the result was not saved; a step can write only to its own results"
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The text of a value, without the line end that most programs print.
fn read_value(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("could not read a value: {error}"))?;
    let text = String::from_utf8(bytes).map_err(|_| "a value has to be text".to_owned())?;
    let value = text.trim_end_matches(['\r', '\n']);
    if value.contains(['\r', '\n', '\0']) || value.is_empty() {
        return Err("a value has to be one line of text".to_owned());
    }
    Ok(value.to_owned())
}
