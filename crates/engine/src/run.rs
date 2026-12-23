//! Runs nodes. Knows nothing about DuckDB: anything that implements `Engine`
//! can do the work.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};

use crate::manifest::FILE;
use crate::problem::{Problem, line_at};
use crate::project::{Kind, Node, Project};
use crate::recipe::{self, Data, Recipe};
use crate::store::{Saved, Store};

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
    /// Where the result goes. It is a DuckDB file with one table, `result`,
    /// because Parquet turns the sum of whole numbers into a rounded one.
    pub output: PathBuf,
    /// A folder for data that does not fit in memory.
    pub spill: PathBuf,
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

/// Runs one SQL node and saves its result under `recipe`. The results of its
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
    let problem =
        |message: String| Problem::new(FILE, node.line, format!("node `{}`: {message}", node.name));
    let Kind::Sql(path) = &node.kind else {
        return Err(problem("only SQL nodes can run so far".to_owned()));
    };
    let code = &project.code[&node.name].text;
    let inputs = inputs(project, node, recipe, store).map_err(problem)?;

    let draft = store
        .draft()
        .map_err(|error| problem(format!("could not write to `.cakrawala`: {error}")))?;
    let job = Job {
        sql: code.clone(),
        inputs,
        output: draft.result(),
        spill: draft.spill(),
    };
    engine.run(&job, stop).map_err(|failure| {
        let line = failure.offset.map(|offset| line_at(code, offset));
        Problem::new(path, line, failure.message)
    })?;

    data_is_unchanged(project, node, data, engine, stop).map_err(problem)?;
    store
        .save(recipe, draft)
        .map_err(|error| problem(format!("could not save the result: {error}")))
}

fn inputs(
    project: &Project,
    node: &Node,
    recipe: &Recipe,
    store: &Store,
) -> Result<Vec<JobInput>, String> {
    let mut inputs = Vec::new();
    for input in &node.inputs {
        let name = &input.name;
        let source = match data_location(project, name) {
            Some(location) => data_source(&project.folder, location)
                .map_err(|error| format!("could not find `{location}`: {error}"))?,
            None => {
                let saved = recipe
                    .input_key(name)
                    .map(|key| store.get(&key))
                    .transpose()
                    .map_err(|error| format!("could not read the result of `{name}`: {error}"))?
                    .flatten()
                    .ok_or_else(|| format!("its input `{name}` has no saved result"))?;
                Source::Saved(saved.path)
            }
        };
        inputs.push(JobInput {
            name: name.clone(),
            source,
        });
    }
    Ok(inputs)
}

fn data_location<'a>(project: &'a Project, name: &str) -> Option<&'a str> {
    let node = project.nodes.iter().find(|node| node.name == name)?;
    match &node.kind {
        Kind::Data(location) => Some(location),
        _ => None,
    }
}

fn data_source(folder: &Path, location: &str) -> std::io::Result<Source> {
    let full = if recipe::is_remote(location) {
        location.to_owned()
    } else {
        // The engine works in another folder, so the path has to be complete.
        std::path::absolute(folder.join(location))?
            .to_string_lossy()
            .into_owned()
    };
    Ok(match recipe::format_of(location).as_str() {
        "csv" => Source::Csv(full),
        _ => Source::Parquet(full),
    })
}

/// A file that changed while it was being read may be half old and half new.
fn data_is_unchanged(
    project: &Project,
    node: &Node,
    data: &Data,
    engine: &dyn Engine,
    stop: &AtomicBool,
) -> Result<(), String> {
    for input in &node.inputs {
        let name = &input.name;
        let Some(location) = data_location(project, name) else {
            continue;
        };
        let before = data.recipe(name)?;
        if before.is_unversioned() {
            continue;
        }
        if recipe::data_file(&project.folder, location, engine, stop)? != *before {
            return Err(format!(
                "the data of `{name}` changed during the run, so the result was not saved"
            ));
        }
    }
    Ok(())
}
