//! What an agent may see of the data itself: the first rows of a table. If the user
//! turned that off, this also takes values out of what our own answers say.

use std::path::PathBuf;

use super::{Access, Asking, Need, in_use};
use crate::branch::Branch;
use crate::command::Type;
use crate::duck::{Start, Wanted};
use crate::project::{Kind, Project};
use crate::recipe::{self, Data, format_of, is_remote};
use crate::run::{Source, recipe_of};
use crate::store::Store;

/// The user agreed to this many.
const MOST: usize = 20;

/// The longest value, in characters.
const LONGEST: usize = 200;

pub type Rows = Start;

/// Why there are no rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoRows {
    /// The user does not want an agent to see any.
    Off,
    NeedsUser(Vec<Need>),
    /// There is no node with this name.
    NoNode,
    /// It has several tables, and these are their names.
    WhichOne(Vec<String>),
    /// The step did not run yet with the files as they are.
    NoResult,
    Because(String),
}

/// What DuckDB says about SQL without having read any data.
const ABOUT_SQL: [&str; 3] = ["binder error", "parser error", "catalog error"];

const OFF: &str = "The rest is not shown, because the user turned rows off";

impl super::Agent {
    /// The message about a step, without what could be a value from the data if the user
    /// does not want those to be seen. Errors like to say which value was wrong.
    pub(super) fn without_values(&self, project: &Project, step: &str, message: &str) -> String {
        if self.rows {
            return message.to_owned();
        }
        let mut nodes = project.nodes.iter();
        let is_remote = nodes.any(|node| node.name == step && matches!(node.kind, Kind::Remote(_)));
        match is_remote {
            // Every kind of database has its own way to say what was wrong.
            true => format!("its database did not do it. {OFF}"),
            false => match only_the_kind(message) {
                (kind, true) => kind,
                (kind, false) => format!("{kind}. {OFF}"),
            },
        }
    }
}

/// What we say about a mistake ourselves, and whether that is everything.
pub(super) fn only_the_kind(message: &str) -> (String, bool) {
    let lower = message.to_ascii_lowercase();
    if ABOUT_SQL.iter().any(|start| lower.starts_with(start)) {
        return (message.to_owned(), true);
    }
    // DuckDB says what kind of error it is before anything else, also behind words of
    // ours.
    let what = " error:";
    if let Some(at) = lower.find(what) {
        return (message[..at + what.len() - 1].to_owned(), false);
    }
    let first = message.lines().next().unwrap_or_default();
    // Words of ours in front of what a program printed or gave.
    if let Some((before, _)) = first.split_once(", and this gave ") {
        return (before.to_owned(), false);
    }
    // A program can end with any number that it read.
    if let Some(at) = first.find("it failed (") {
        return (first[..at + "it failed".len()].to_owned(), false);
    }
    (first.to_owned(), first.len() == message.len())
}

impl Asking {
    /// The first rows of a data node or of a finished result. Only takes time from the
    /// wallet, because it reads no more than that, and nothing runs for it.
    pub fn rows(
        &self,
        own: &Project,
        branch: Option<(&Branch, &Project)>,
        node: &str,
        output: Option<&str>,
        columns: &[String],
    ) -> Result<Rows, NoRows> {
        let agent = &*self.agent;
        if !agent.rows {
            return Err(NoRows::Off);
        }
        let (project, store) = match branch {
            Some((branch, project)) => (project, branch.store()),
            None => (own, Store::new(&own.folder)),
        };
        let found = project.nodes.iter().find(|found| found.name == node);
        let found = found.ok_or(NoRows::NoNode)?;
        let access = match branch {
            Some((branch, project)) => agent.access_of_branch(own, branch, project),
            None => agent.access(own),
        };
        let access = access.map_err(NoRows::Because)?;
        if access.approved.is_none() {
            return Err(NoRows::NeedsUser(access.needs));
        }
        // Nothing may be deleted while it is read.
        let _in_use = in_use(&store).map_err(NoRows::Because)?;
        let source = match &found.kind {
            Kind::Data(_) if output.is_some() => return Err(NoRows::NoNode),
            Kind::Data(location) => data(project, location)?,
            _ => {
                let (path, kind) = self.result(project, &store, &access, node, output)?;
                match kind {
                    Type::File(ending) => table(&path, &ending)?,
                    _ => Source::Saved(path),
                }
            }
        };
        let wanted = Wanted {
            source,
            columns: columns.to_vec(),
            rows: MOST,
            characters: LONGEST,
        };
        let start = agent.engine.peek(wanted, &self.stop);
        start.map_err(|failure| NoRows::Because(failure.message))
    }

    /// The saved result of a step, if it still fits.
    fn result(
        &self,
        project: &Project,
        store: &Store,
        access: &Access,
        node: &str,
        output: Option<&str>,
    ) -> Result<(PathBuf, Type), NoRows> {
        let gives = &project.outputs[node];
        let mut tables = gives.iter().filter(|(_, kind)| kind.is_table());
        let output = match (output, tables.next(), tables.next()) {
            (Some(output), ..) => output.to_owned(),
            (None, Some((only, _)), None) => only.clone(),
            (None, None, _) => return Err(NoRows::Because("its result is no table".to_owned())),
            (None, Some(_), Some(_)) => {
                let tables = gives.iter().filter(|(_, kind)| kind.is_table());
                return Err(NoRows::WhichOne(
                    tables.map(|(name, _)| name.clone()).collect(),
                ));
            }
        };
        match gives.get(&output) {
            None => return Err(NoRows::WhichOne(gives.keys().cloned().collect())),
            Some(kind) if !kind.is_table() => {
                return Err(NoRows::Because(format!(
                    "this result is {}",
                    kind.describe()
                )));
            }
            Some(_) => {}
        }
        let approved = match &access.approved {
            Some(approved) if access.compare => approved,
            _ => return Err(NoRows::NeedsUser(access.needs.clone())),
        };
        let problem = |error: std::io::Error| NoRows::Because(error.to_string());
        let data = Data::look(project, store, &self.agent.engine, approved, &self.stop);
        let recipes = recipe::recipes(project, &data, store).map_err(problem)?;
        let recipe = recipe_of(&recipes, node).map_err(|_| NoRows::NoResult)?;
        let saved = store.get_as(&recipe.key(), gives).map_err(problem)?;
        let result = saved.and_then(|mut saved| saved.results.remove(&output));
        let result = result.ok_or(NoRows::NoResult)?;
        let path = std::path::absolute(&result.path).map_err(problem)?;
        Ok((path, result.kind))
    }
}

fn data(project: &Project, location: &str) -> Result<Source, NoRows> {
    if is_remote(location) {
        // Some servers only send the whole file, and nobody would have paid for that.
        return Err(NoRows::Because(
            "this data is on the web, so only a run reads it".to_owned(),
        ));
    }
    let path = std::path::absolute(project.data_folder.join(location));
    let path = path.map_err(|error| NoRows::Because(error.to_string()))?;
    match path.is_file() {
        true => table(&path, &format_of(location)),
        false => Err(NoRows::Because("this data is no table".to_owned())),
    }
}

fn table(path: &std::path::Path, format: &str) -> Result<Source, NoRows> {
    let path = path.to_string_lossy().into_owned();
    match format {
        "csv" => Ok(Source::Csv(path)),
        "parquet" => Ok(Source::Parquet(path)),
        _ => Err(NoRows::Because("this is no table".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_without_values_still_says_what_kind_it_is() {
        for (message, expected) in [
            (
                "Conversion error: Could not convert string 'hunter2' to INT32",
                "Conversion error",
            ),
            (
                "could not write `a` as `csv`: Invalid Input Error: hunter2",
                "could not write `a` as `csv`: Invalid Input Error",
            ),
            (
                "`bash`: it failed (exit status: 3)\n  hunter2",
                "`bash`: it failed",
            ),
            (
                "a choice has to answer `yes` or `no`, and this gave `hunter2`",
                "a choice has to answer `yes` or `no`",
            ),
        ] {
            assert_eq!(only_the_kind(message), (expected.to_owned(), false));
        }
        for message in [
            "Binder error: there is no column `fair`",
            "`bash` ended without writing `{output}`",
        ] {
            assert_eq!(only_the_kind(message), (message.to_owned(), true));
        }
    }
}
