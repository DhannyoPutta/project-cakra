//! New projects, for an app: an empty one, one around data of the user, or a copy of an example.
//!
//! Like the settings, this comes on the input of the core and not as a call. Only the program
//! that started it can write there, so whoever gets hold of the address of the board still
//! cannot name a folder.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cakrawala_engine::{inside, project, things};
use serde::Deserialize;
use serde_json::{Value, json};

use super::tabs::Tabs;

/// Where new projects go if the user says nothing else, in the home folder.
const AROUND: &str = "Cakrawala";
const FILE: &str = "cakrawala.toml";
/// The folder for data in a project.
const DATA: &str = "data";

/// So long a name may be. It is also the name of a folder.
const LONGEST: usize = 80;

/// So much is copied before it looks again whether somebody still wants it.
const PIECE: u64 = 16 * 1024 * 1024;

/// What the user hears who did not want it any more. The app knows that already and says nothing.
const CANCELLED: &str = "It was cancelled";

/// Whether somebody still wants a project that is on its way: the user can cancel it, and the app can end.
#[derive(Debug, Clone, Default)]
pub struct Stop {
    pub is_cancelled: Arc<AtomicBool>,
    pub is_over: Arc<AtomicBool>,
}

impl Stop {
    fn check(&self) -> Result<(), String> {
        let is = |flag: &AtomicBool| flag.load(Ordering::SeqCst);
        match is(&self.is_cancelled) || is(&self.is_over) {
            true => Err(CANCELLED.to_owned()),
            false => Ok(()),
        }
    }
}

/// What was made for a project so far. Unless it is finished, all of that goes away again, and nothing
/// else: to copy much takes a while, and somebody can put a file of their own there meanwhile.
struct Fresh<'a> {
    stop: &'a Stop,
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
    is_finished: bool,
}

impl Fresh<'_> {
    /// Also those around it.
    fn folder(&mut self, path: &Path) -> Result<(), String> {
        let missing = |path: &&Path| !path.as_os_str().is_empty() && !path.is_dir();
        let missing: Vec<_> = path.ancestors().take_while(missing).collect();
        for path in missing.into_iter().rev() {
            fs::create_dir(path).map_err(|error| could_not("make", path, &error))?;
            self.folders.push(path.to_owned());
        }
        Ok(())
    }

    /// A new file, or none if there is one of this name.
    fn file(&mut self, path: &Path) -> Result<Option<File>, String> {
        self.folder(path.parent().unwrap_or(path))?;
        match File::options().write(true).create_new(true).open(path) {
            Ok(file) => {
                self.files.push(path.to_owned());
                Ok(Some(file))
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(None),
            Err(error) => Err(could_not("write", path, &error)),
        }
    }

    fn write(&mut self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let taken = || format!("{} is there already", path.display());
        let mut file = self.file(path)?.ok_or_else(taken)?;
        file.write_all(bytes)
            .map_err(|error| could_not("write", path, &error))
    }

    /// Gives whether it is there now, and not if something else has its name. On some disks, `a` and `A`
    /// are the same name.
    fn copy(&mut self, from: &Path, to: &Path) -> Result<bool, String> {
        let problem = |error: io::Error| could_not("copy", from, &error);
        let mut source = File::open(from).map_err(problem)?;
        let Some(mut target) = self.file(to)? else {
            return Ok(false);
        };
        loop {
            self.stop.check()?;
            let piece = io::copy(&mut Read::by_ref(&mut source).take(PIECE), &mut target);
            if piece.map_err(problem)? == 0 {
                return Ok(true);
            }
        }
    }
}

impl Drop for Fresh<'_> {
    fn drop(&mut self) {
        if self.is_finished {
            return;
        }
        for file in &self.files {
            let _ = fs::remove_file(file);
        }
        // One that is not empty stays.
        for folder in self.folders.iter().rev() {
            let _ = fs::remove_dir(folder);
        }
    }
}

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
    let name = match (&named, &data) {
        (Some(name), _) => name.trim().to_owned(),
        (None, Some(data)) => {
            let own = name_of(data, data.is_dir());
            let own = own.replace(char::is_control, " ");
            own.trim().chars().take(LONGEST).collect()
        }
        (None, None) => String::new(),
    };
    let folder = free_folder(&name, around)?;
    Ok(json!({ "name": name, "folder": exact(&folder)? }))
}

/// Makes it and opens it as a tab.
pub fn new(New { name, folder, data }: New, tabs: &Tabs, stop: &Stop) -> Result<Value, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("The project needs a name".to_owned());
    }
    if name.chars().count() > LONGEST || name.chars().any(char::is_control) {
        return Err(format!(
            "The name can have up to {LONGEST} letters in one line"
        ));
    }
    let (step, left_out) = made(&folder, stop, |fresh| {
        fill(name, &folder, data.as_deref(), fresh)
    })?;
    opened(&folder, name, step, left_out, tabs)
}

/// Copies an example and opens the copy.
pub fn example(
    Example { name, folder }: Example,
    tabs: &Tabs,
    stop: &Stop,
) -> Result<Value, String> {
    let (name, files) = EXAMPLES
        .iter()
        .find(|(known, _)| *known == name)
        .ok_or("There is no such example")?;
    let folder = folder.map_or_else(|| free_folder(name, None), Ok)?;
    made(&folder, stop, |fresh| {
        let mut files = files.iter();
        files.try_for_each(|(file, bytes)| fresh.write(&folder.join(file), bytes))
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
        "at": at, "name": name, "folder": exact(folder)?, "step": step, "left_out": left_out,
    }))
}

/// Fills a folder that is not there yet or is empty. If that does not work, everything is as
/// it was.
fn made<T>(
    folder: &Path,
    stop: &Stop,
    fill: impl FnOnce(&mut Fresh) -> Result<T, String>,
) -> Result<T, String> {
    if !folder.is_absolute() {
        return Err("The folder has to be a complete path".to_owned());
    }
    match fs::read_dir(folder) {
        Ok(mut entries) => {
            if entries.next().is_some() {
                let folder = folder.display();
                return Err(format!(
                    "{folder} has something in it already. Choose another folder"
                ));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(could_not("use", folder, &error)),
    }
    let mut fresh = Fresh {
        stop,
        files: Vec::new(),
        folders: Vec::new(),
        is_finished: false,
    };
    fresh.folder(folder)?;
    let made = fill(&mut fresh)?;
    fresh.is_finished = true;
    Ok(made)
}

/// Gives the step that is the data, and how many files of a folder stayed away.
fn fill(
    name: &str,
    folder: &Path,
    data: Option<&Path>,
    fresh: &mut Fresh,
) -> Result<(Option<String>, u64), String> {
    let copied = match data {
        Some(data) => Some((copy(data, folder, fresh)?, step_of(data))),
        None => None,
    };
    let quoted = |text: &str| toml_edit::Value::from(text).to_string();
    let text = |step: Option<&str>| {
        let mut text = format!("[project]\nname = {}\nformat = 1\n", quoted(name));
        if let (Some(step), Some(((path, _), _))) = (step, &copied) {
            text += &format!("\n[nodes.{step}]\ndata = {}\n", quoted(path));
        }
        text
    };
    // The file of the project comes last, so a copy that was cut off is no project.
    fresh.stop.check()?;
    let toml = folder.join(FILE);
    let step = copied.as_ref().map(|(_, step)| step.clone());
    fresh.write(&toml, text(step.as_deref()).as_bytes())?;
    let left_out = copied.as_ref().map_or(0, |((_, left_out), _)| *left_out);
    if project::load(folder).is_ok() {
        return Ok((step, left_out));
    }
    // SQL and Python keep some words for themselves.
    let step = step.map(|step| format!("{step}_{DATA}"));
    fs::write(&toml, text(step.as_deref())).map_err(|error| could_not("write", &toml, &error))?;
    match project::load(folder) {
        Ok(_) => Ok((step, left_out)),
        Err(problems) => Err(problems
            .first()
            .map(ToString::to_string)
            .unwrap_or_default()),
    }
}

/// Copies it into the project. Gives its path there, and how many files stayed away.
fn copy(data: &Path, folder: &Path, fresh: &mut Fresh) -> Result<(String, u64), String> {
    let problem = |error: io::Error| could_not("read", data, &error);
    let found = fs::metadata(data).map_err(problem)?;
    let name = data.file_name().unwrap_or(data.as_os_str());
    let name = name.to_string_lossy();
    // Some names do not work on every system or in the file of a project, and this one should.
    let is_odd = |c: char| "*?[]<>|\"\u{fffd}".contains(c);
    let ending = data.extension().filter(|_| found.is_file());
    let name = match (inside(&name), ending) {
        (Ok(_), _) if !name.contains(is_odd) => name.into_owned(),
        (_, Some(ending)) => {
            let ending = folder_of(&ending.to_string_lossy());
            format!("{}.{ending}", folder_of(&name_of(data, false)))
        }
        (_, None) => folder_of(&name),
    };
    let to = folder.join(DATA).join(&name);
    if found.is_file() {
        return match fresh.copy(data, &to)? {
            true => Ok((format!("{DATA}/{name}"), 0)),
            false => Err(format!("{} is there already", to.display())),
        };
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
    let mut left_out = things.left_out;
    for name in &things.names {
        if !fresh.copy(&data.join(name), &to.join(name))? {
            left_out += 1;
        }
    }
    Ok((format!("{DATA}/{name}/"), left_out))
}

/// Without its ending. A folder has none: `2027.01 trip` is all of its name.
fn name_of(data: &Path, is_folder: bool) -> String {
    let name = match is_folder {
        true => data.file_name(),
        false => data.file_stem(),
    };
    name.unwrap_or_default().to_string_lossy().into_owned()
}

/// Such as `sales_2027`. How a step can be called is for the project file to check.
fn step_of(data: &Path) -> String {
    let stem = name_of(data, data.is_dir());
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

/// As it is, because it comes back to say where a project goes.
fn exact(path: &Path) -> Result<&str, String> {
    let unread = || {
        let path = path.display();
        format!("{path} has a name that cannot be read here. Choose another folder")
    };
    path.to_str().ok_or_else(unread)
}

fn could_not(what: &str, path: &Path, error: &io::Error) -> String {
    format!("Could not {what} {}: {error}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Much can happen in a folder while data is copied into it.
    #[test]
    fn only_what_it_made_goes_away_again() {
        let around = tempfile::tempdir().expect("folder");
        let folder = around.path().join("new/project");
        let stop = Stop::default();
        let wrong = made(&folder, &stop, |fresh| {
            fresh.write(&folder.join("data/ours.csv"), b"a\n1\n")?;
            fs::write(folder.join("data/of the user.txt"), "keep").expect("write");
            assert!(fresh.write(&folder.join("data/ours.csv"), b"").is_err());
            Err::<(), _>("the disk is full".to_owned())
        });
        assert_eq!(wrong, Err("the disk is full".to_owned()));
        let left = fs::read_dir(folder.join("data")).expect("it stays");
        let left: Vec<_> = left
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(left, ["of the user.txt"]);

        // An empty folder of the user stays, and nothing of ours.
        let own = around.path().join("own");
        fs::create_dir(&own).expect("create");
        let wrong = made(&own, &stop, |fresh| {
            fresh.write(&own.join("data/a.csv"), b"a\n")?;
            stop.is_cancelled.store(true, Ordering::SeqCst);
            fresh.copy(&own.join("data/a.csv"), &own.join("data/b.csv"))
        });
        assert_eq!(wrong, Err(CANCELLED.to_owned()));
        assert_eq!(fs::read_dir(&own).expect("it stays").count(), 0);
    }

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
