//! New projects, for an app: an empty one, one around data of the user, or a copy of an example.
//!
//! Like the settings, this comes on the input of the core and not as a call. Only the program
//! that started it can write there, so whoever gets hold of the address of the board still
//! cannot name a folder.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use cakrawala_engine::{inside, project, things};
use serde::Deserialize;
use serde_json::{Value, json};

use super::tabs::Tabs;
use crate::show::plain;

/// Where new projects go if the user says nothing else, in the home folder.
const AROUND: &str = "Cakrawala";
const FILE: &str = "cakrawala.toml";
/// The folder for data in a project.
const DATA: &str = "data";

/// So long a name may be. It is also the name of a folder.
const LONGEST: usize = 80;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// Without one, it is called as its data.
    name: Option<String>,
    data: Option<PathBuf>,
    /// The folder that it goes into. Without one, that is `Cakrawala` in the home folder.
    around: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct New {
    name: String,
    folder: PathBuf,
    /// A file, or a folder with files. It is copied.
    data: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    name: String,
    folder: Option<PathBuf>,
}

/// The files of an example, as they are in `examples`.
macro_rules! example {
    ($name:literal: $($file:literal),+) => {
        ($name, &[$(($file, include_bytes!(concat!("../../../../examples/", $name, "/", $file)))),+])
    };
}

type Files = &'static [(&'static str, &'static [u8])];

/// Those that run on a computer with nothing but Cakrawala.
const EXAMPLES: &[(&str, Files)] = &[
    example!("cafe": "cakrawala.toml", "data/sales.csv", "nodes/chart.py", "nodes/daily.sql",
        "nodes/forecast.py", "nodes/shopping.sql", "pyproject.toml", "uv.lock"),
    example!("restock": "cakrawala.toml", "data/stock.csv", "nodes/all_good.py",
        "nodes/low_stock.sql", "nodes/message.py", "nodes/order_list.py", "pyproject.toml",
        "uv.lock"),
    example!("taxi": "cakrawala.toml", "data/trips.csv", "data/zones.csv", "nodes/by_zone.sql",
        "nodes/long_trips.sql"),
];

/// What a new project would be called and where it would be. Makes nothing.
pub fn place(Place { name, data, around }: Place) -> Result<Value, String> {
    let named = name.filter(|name| !name.trim().is_empty());
    let of_data = || Some(data?.file_stem()?.to_string_lossy().into_owned());
    let name = named.or_else(of_data).unwrap_or_default();
    let folder = free_folder(&name, around)?;
    Ok(json!({ "name": name.trim(), "folder": shown(&folder) }))
}

/// Makes it and opens it as a tab.
pub fn new(New { name, folder, data }: New, tabs: &Tabs) -> Result<Value, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("The project needs a name".to_owned());
    }
    if name.chars().count() > LONGEST || name.chars().any(char::is_control) {
        return Err(format!(
            "The name can have up to {LONGEST} letters in one line"
        ));
    }
    let (step, left_out) = made(&folder, || fill(name, &folder, data.as_deref()))?;
    opened(&folder, name, step, left_out, tabs)
}

/// Copies an example and opens the copy.
pub fn example(Example { name, folder }: Example, tabs: &Tabs) -> Result<Value, String> {
    let (name, files) = EXAMPLES
        .iter()
        .find(|(known, _)| *known == name)
        .ok_or("There is no such example")?;
    let folder = folder.map_or_else(|| free_folder(name, None), Ok)?;
    made(&folder, || {
        for (file, bytes) in *files {
            let path = folder.join(file);
            let written = path.parent().map_or(Ok(()), fs::create_dir_all);
            written
                .and_then(|()| fs::write(&path, bytes))
                .map_err(|error| could_not("write", &path, &error))?;
        }
        Ok(())
    })?;
    opened(&folder, name, None, 0, tabs)
}

fn opened(
    folder: &Path,
    name: &str,
    step: Option<String>,
    left_out: u64,
    tabs: &Tabs,
) -> Result<Value, String> {
    let at = tabs.open(folder)?;
    Ok(json!({
        "at": at, "name": name, "folder": shown(folder), "step": step, "left_out": left_out,
    }))
}

/// Fills a folder that is not there yet or is empty. If that does not work, everything is as
/// it was.
fn made<T>(folder: &Path, fill: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    if !folder.is_absolute() {
        return Err("The folder has to be a complete path".to_owned());
    }
    let was_there = match fs::read_dir(folder) {
        Ok(mut entries) => match entries.next() {
            None => true,
            Some(_) => {
                let folder = folder.display();
                return Err(format!(
                    "{folder} has something in it already. Choose another folder"
                ));
            }
        },
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => return Err(could_not("use", folder, &error)),
    };
    if !was_there {
        let around = folder.parent().map_or(Ok(()), fs::create_dir_all);
        // Not one that somebody else makes at this moment: what is in it goes away below.
        around
            .and_then(|()| fs::create_dir(folder))
            .map_err(|error| could_not("make", folder, &error))?;
    }
    fill().inspect_err(|_| {
        // All of this was made just now.
        let _ = match was_there {
            true => fs::read_dir(folder).map(|entries| {
                for path in entries.flatten().map(|entry| entry.path()) {
                    let _ = fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path));
                }
            }),
            false => fs::remove_dir_all(folder),
        };
    })
}

/// Gives the step that is the data, and how many files of a folder stayed away.
fn fill(name: &str, folder: &Path, data: Option<&Path>) -> Result<(Option<String>, u64), String> {
    let toml = folder.join(FILE);
    // The file of the project comes last, so a copy that was cut off is no project.
    let write = |node: Option<(&str, &str)>| {
        let quoted = |text: &str| toml_edit::Value::from(text).to_string();
        let mut text = format!("[project]\nname = {}\nformat = 1\n", quoted(name));
        if let Some((node, path)) = node {
            text += &format!("\n[nodes.{node}]\ndata = {}\n", quoted(path));
        }
        fs::write(&toml, text).map_err(|error| could_not("write", &toml, &error))?;
        let first = |problems: Vec<_>| problems.first().map(ToString::to_string);
        project::load(folder).map_err(|problems| first(problems).unwrap_or_default())
    };
    let Some(data) = data else {
        write(None)?;
        return Ok((None, 0));
    };
    let (path, left_out) = copy(data, folder)?;
    let step = step_of(data);
    let other = format!("{step}_{DATA}");
    // SQL and Python keep some words for themselves.
    match write(Some((&step, &path))) {
        Ok(_) => Ok((Some(step), left_out)),
        Err(_) => write(Some((&other, &path))).map(|_| (Some(other), left_out)),
    }
}

/// Copies it into the project. Gives its path there, and how many files stayed away.
fn copy(data: &Path, folder: &Path) -> Result<(String, u64), String> {
    let problem = |error: io::Error| could_not("read", data, &error);
    let found = fs::metadata(data).map_err(problem)?;
    let name = data.file_name().unwrap_or(data.as_os_str());
    let name = name.to_string_lossy();
    // Some names do not work on every system, and the project should.
    let name = match inside(&name) {
        Ok(_) if !name.contains('\u{fffd}') => name.into_owned(),
        _ => match data.extension().and_then(|ending| ending.to_str()) {
            Some(ending) => format!("{}.{}", folder_of(&name), folder_of(ending)),
            None => folder_of(&name),
        },
    };
    let to = folder.join(DATA).join(&name);
    let put = |from: &Path, to: &Path| {
        let around = to.parent().map_or(Ok(()), fs::create_dir_all);
        around
            .and_then(|()| fs::copy(from, to))
            .map_err(|error| could_not("copy", from, &error))
    };
    if found.is_file() {
        put(data, &to)?;
        return Ok((format!("{DATA}/{name}"), 0));
    }
    if !found.is_dir() {
        return Err(format!("{} is no file and no folder", data.display()));
    }
    let real = |path: &Path| path.canonicalize().map_err(problem);
    if real(folder)?.starts_with(real(data)?) {
        return Err("The project cannot be inside of the folder with its data".to_owned());
    }
    let things = things::list(data).map_err(problem)?;
    if things.names.is_empty() {
        return Err(format!("There are no files in {}", data.display()));
    }
    for name in &things.names {
        put(&data.join(name), &to.join(name))?;
    }
    Ok((format!("{DATA}/{name}/"), things.left_out))
}

/// Such as `sales_2027`. How a step can be called is for the project file to check.
fn step_of(data: &Path) -> String {
    let stem = data.file_stem().unwrap_or_default().to_string_lossy();
    let mut step = String::new();
    for c in stem.chars() {
        match c.is_ascii_alphanumeric() {
            true => step.push(c.to_ascii_lowercase()),
            false if step.is_empty() || step.ends_with('_') => {}
            false => step.push('_'),
        }
    }
    step.truncate(40);
    let step = step.trim_end_matches('_');
    match step.chars().next() {
        None => DATA.to_owned(),
        Some(first) if first.is_ascii_digit() => format!("{DATA}_{step}"),
        Some(_) => step.to_owned(),
    }
}

/// A folder that is not there yet.
fn free_folder(name: &str, around: Option<PathBuf>) -> Result<PathBuf, String> {
    let usual = || Some(std::env::home_dir()?.join(AROUND));
    let around = around.or_else(usual).filter(|around| around.is_absolute());
    let around = around.ok_or("Could not find your home folder. Choose a folder yourself")?;
    let own = folder_of(name);
    let names = (1..1000).map(|number| match number {
        1 => own.clone(),
        number => format!("{own}-{number}"),
    });
    let is_free = |path: &PathBuf| {
        fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound)
    };
    let free = names.map(|name| around.join(name)).find(is_free);
    free.ok_or_else(|| format!("Choose a folder yourself: {own} is there many times"))
}

/// A name for a folder that works on every system.
fn folder_of(name: &str) -> String {
    let mut own = String::new();
    for c in name.trim().chars().take(LONGEST) {
        match c.is_alphanumeric() || c == '_' || c == '.' {
            true => own.push(c),
            false if own.ends_with('-') => {}
            false => own.push('-'),
        }
    }
    let own = own.trim_matches(['-', '.']);
    match own {
        "" => "project".to_owned(),
        own if inside(own).is_err() => format!("project-{own}"),
        own => own.to_owned(),
    }
}

fn shown(path: &Path) -> String {
    plain(&path.display().to_string())
}

fn could_not(what: &str, path: &Path, error: &io::Error) -> String {
    format!("Could not {what} {}: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_work_on_every_system() {
        for (name, folder) in [
            ("Sales 2027", "Sales-2027"),
            ("  a / b \\ c: d ", "a-b-c-d"),
            ("../..", "project"),
            ("", "project"),
            ("CON", "project-CON"),
            (".hidden.", "hidden"),
            ("Café 東京", "Café-東京"),
        ] {
            assert_eq!(folder_of(name), folder, "{name}");
        }
        for (file, step) in [
            ("Sales 2027.csv", "sales_2027"),
            ("2027-01.csv", "data_2027_01"),
            ("東京.csv", "data"),
            ("--a--b--.tar.gz", "a_b_tar"),
        ] {
            assert_eq!(step_of(Path::new(file)), step, "{file}");
        }
    }
}
