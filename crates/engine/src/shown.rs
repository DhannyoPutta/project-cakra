//! Where to find what a screen or an agent shows of a project: the rows of a data file or
//! of a saved result, and the code of a step. Whether somebody may see it is decided
//! elsewhere.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::command::Type;
use crate::export;
use crate::far;
use crate::images::{self, Place};
use crate::ledger::Ledger;
use crate::project::{Kind, Node, Project};
use crate::recipe::{Recipes, format_of, is_remote};
use crate::run::{Source, recipe_of};
use crate::scout::Scout;
use crate::store::{Saved, SavedResult, Store};

/// The longest code, in bytes. Nobody writes more by hand.
const LONGEST_CODE: u64 = 4 * 1024 * 1024;

/// What a step gave, if that still fits to the files as they were for `recipes`.
pub fn saved(
    project: &Project,
    store: &Store,
    recipes: &Recipes,
    step: &str,
) -> io::Result<Option<Saved>> {
    let (Ok(recipe), Some(gives)) = (recipe_of(recipes, step), project.outputs.get(step)) else {
        return Ok(None);
    };
    store.get_as(&recipe.key(), gives)
}

/// What a step gave when it last ran to its end, as far as that is still there and the step
/// still gives the same kinds of results. Its files can be different by now.
pub fn earlier(
    project: &Project,
    store: &Store,
    ledger: &Ledger,
    step: &str,
) -> io::Result<Option<Saved>> {
    let recipe = ledger.last_recipe(step).map_err(io::Error::other)?;
    match (recipe, project.outputs.get(step)) {
        (Some(recipe), Some(gives)) => store.get_as(&recipe.key(), gives),
        _ => Ok(None),
    }
}

/// How the engine reads a saved result, if it is a table.
pub fn table_in(result: &SavedResult) -> Result<Source, String> {
    match result.kind.is_table() {
        true => export::source(result).map_err(|error| error.to_string()),
        false => Err(format!("this result is {}", result.kind.describe())),
    }
}

/// How the engine reads the data at this place, if it is a table on this computer.
pub fn table_at(project: &Project, location: &str) -> Result<Source, String> {
    if is_remote(location) {
        // Some servers only send the whole file, and nobody would have paid for that.
        return Err("this data is on the web, so only a run reads it".to_owned());
    }
    let path = std::path::absolute(project.data_folder.join(location));
    let path = path.map_err(|error| error.to_string())?;
    let text = || path.to_string_lossy().into_owned();
    match (path.is_file(), &format_of(location)[..]) {
        (false, _) => Err("this data is no table".to_owned()),
        (true, "csv") => Ok(Source::Csv(text())),
        (true, "parquet") => Ok(Source::Parquet(text())),
        (true, _) => Err("this is no table".to_owned()),
    }
}

/// Where the images of a saved result are, if it can have some.
pub fn images_in(result: &SavedResult) -> Result<Place, String> {
    match (&result.kind, images::fits(&result.kind)) {
        (Type::Folder, _) => Ok(Place::Folder(result.path.clone())),
        (_, true) => Ok(Place::Alone(result.path.clone())),
        (kind, false) => Err(format!("this result is {}", kind.describe())),
    }
}

/// Where the files of a saved result are, if it is some.
pub fn files_in(result: &SavedResult) -> Result<Place, String> {
    match &result.kind {
        Type::Folder => Ok(Place::Folder(result.path.clone())),
        Type::File(_) => Ok(Place::Alone(result.path.clone())),
        kind => Err(format!("this result is {}", kind.describe())),
    }
}

/// Where the files of the data at this place are, if they are on this computer.
pub fn files_at(project: &Project, location: &str) -> Result<Place, String> {
    if is_remote(location) {
        return Err("this data is on the web, so only a run reads it".to_owned());
    }
    let path = std::path::absolute(project.data_folder.join(location));
    let path = path.map_err(|error| error.to_string())?;
    match (path.is_dir(), path.is_file()) {
        (true, _) => Ok(Place::Folder(path)),
        (_, true) => Ok(Place::Alone(path)),
        _ => Err("this data is not there".to_owned()),
    }
}

/// The file with the code of a step, unless it is a program that is not Python.
pub fn code_file(kind: &Kind) -> Option<&str> {
    match kind {
        Kind::Sql { path, .. } => Some(path),
        Kind::Remote(remote) => Some(&remote.path),
        Kind::Command(command) => command.python.as_ref().map(|python| &python.code[..]),
        Kind::Data(_) => None,
    }
}

/// The code of a step. Nothing if it has none in the project, or if it is hidden.
pub fn code(project: &Project, node: &Node) -> Option<String> {
    let path = code_file(&node.kind)?;
    let full = in_project(&project.folder, &project.scout, path)?;
    match &node.kind {
        Kind::Sql { .. } => Some(project.code.get(&node.name)?.text.clone()),
        Kind::Remote(_) => Some(project.remote_code.get(&node.name)?.text.clone()),
        _ => read(&full).ok().flatten(),
    }
}

/// Any file of a project as text. Nothing if it is hidden, outside, too long or no text.
pub(crate) fn text(folder: &Path, scout: &Scout, path: &str) -> Option<String> {
    read(&in_project(folder, scout, path)?).ok().flatten()
}

/// Where it is. Nobody asked the user about what is out there.
fn in_project(folder: &Path, scout: &Scout, path: &str) -> Option<PathBuf> {
    if far::is_link(folder, Path::new(path)) {
        return None;
    }
    let full = folder.join(path);
    let hidden = scout.hidden(folder, path).ok()?;
    let outside = scout.outside(&full, folder).ok()?;
    (hidden.is_empty() && outside.is_empty()).then_some(full)
}

/// Nothing if it is too long, or something else than a file, which could never end.
fn read(path: &Path) -> io::Result<Option<String>> {
    let found = path.metadata()?;
    if !found.is_file() || found.len() > LONGEST_CODE {
        return Ok(None);
    }
    let mut text = String::new();
    File::open(path)?
        .take(LONGEST_CODE)
        .read_to_string(&mut text)?;
    Ok(Some(text))
}
