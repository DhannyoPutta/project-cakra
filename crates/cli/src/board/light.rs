//! Light SQL runs by itself, so that its result is there as soon as someone saved it. Here is
//! which steps that are, and where the user turned it off.
//!
//! Everything else waits for a click: Python, programs, databases, the web, and all that is
//! heavier or that nobody can judge.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use cakrawala_engine::complexity::Grade;
use cakrawala_engine::preflight::Preflight;
use cakrawala_engine::project::{Kind, Node, Project, is_on_another_computer};
use cakrawala_engine::recipe::is_remote;
use cakrawala_engine::status::{Standing, Why};
use toml_edit::DocumentMut;

use super::places::replace;
use crate::ask;

/// The steps that may run now without a click. What they need is up to date, or is among them.
pub fn steps<'a>(
    project: &'a Project,
    found: &Preflight<'_>,
    standings: &'a [(String, Standing)],
) -> BTreeSet<&'a str> {
    let standing_of: BTreeMap<&str, &Standing> = standings
        .iter()
        .map(|(name, standing)| (&name[..], standing))
        .collect();
    let is_part_of = |node: &str, step: &str| match standing_of.get(node) {
        Some(Standing::Inside(steps)) => steps.iter().any(|other| other == step),
        _ => false,
    };
    // What a later step can count on.
    let mut ready: BTreeSet<&str> = BTreeSet::new();
    let mut light = BTreeSet::new();
    for node in &project.nodes {
        let name = &node.name[..];
        let Some(standing) = standing_of.get(name) else {
            continue;
        };
        let is_ready = match standing {
            Standing::Data => is_here(node),
            Standing::UpToDate(..) | Standing::LeftOut(..) => true,
            Standing::Cannot(_) => false,
            Standing::Inside(_) => is_sql(node) && has_all(node, &ready),
            Standing::WouldRun(why) | Standing::IfSaid(_, why) if !is_new(why) => false,
            Standing::WouldRun(_) | Standing::IfSaid(..) | Standing::MayRun(..) => {
                let nodes = project.nodes.iter();
                let mut parts = nodes.filter(|part| is_part_of(&part.name, name));
                let is_light = is_sql(node)
                    && has_all(node, &ready)
                    && parts.all(|part| ready.contains(&part.name[..]))
                    && is_known_light(found, &|part| part == name || is_part_of(part, name));
                if is_light {
                    light.insert(name);
                }
                is_light
            }
        };
        if is_ready {
            ready.insert(name);
        }
    }
    light
}

/// In DuckDB. SQL for a database of the user is another kind.
fn is_sql(node: &Node) -> bool {
    matches!(node.kind, Kind::Sql { .. })
}

fn is_here(node: &Node) -> bool {
    match &node.kind {
        Kind::Data(location) => !is_remote(location) && !is_on_another_computer(location),
        _ => false,
    }
}

fn has_all(node: &Node, ready: &BTreeSet<&str>) -> bool {
    let inputs = node.inputs.iter().map(|input| &input.node[..]);
    let mut needs = inputs.chain(node.after.iter().map(|after| &after.node[..]));
    needs.all(|need| ready.contains(need))
}

/// Whether it is worth a try. What failed or was stopped would only do so again.
fn is_new(why: &Why) -> bool {
    matches!(why, Why::NeverFinished | Why::Changed(_) | Why::ResultGone)
}

/// No guess, and nothing that could still be much more.
fn is_known_light(found: &Preflight<'_>, counts: &dyn Fn(&str) -> bool) -> bool {
    let load = found.load_of(counts);
    let data = load.data();
    let is_guess = load.known.iter().any(|(_, work)| work.is_guess());
    data.complete && data.grade == Grade::Light && !load.known.is_empty() && !is_guess
}

const KEY: &str = "light_sql";

/// Whether light SQL runs by itself in one project. The user says that, so it is kept in the
/// user's own folder, where no project can change it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Switch {
    pub is_on: bool,
    /// Why it could not be read. Then it is off.
    pub trouble: Option<String>,
}

impl Switch {
    pub fn read(project: &Path) -> Self {
        match file_of(project).and_then(|file| read(&file)) {
            Ok(is_on) => Self {
                is_on,
                trouble: None,
            },
            Err(trouble) => Self {
                is_on: false,
                trouble: Some(trouble),
            },
        }
    }

    pub fn write(project: &Path, is_on: bool) -> Result<Self, String> {
        write(&file_of(project)?, is_on)?;
        Ok(Self {
            is_on,
            trouble: None,
        })
    }
}

/// `board/NAME.toml`, with the same name as the file of the approvals.
fn file_of(project: &Path) -> Result<PathBuf, String> {
    let place = ask::approvals()?.place(project);
    let place = place.map_err(|error| format!("could not find the project folder: {error}"))?;
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    Ok(ask::home()?.join("board").join(format!("{name}.toml")))
}

/// It is on until the user says otherwise.
fn read(file: &Path) -> Result<bool, String> {
    let problem = |why: String| format!("could not read {}: {why}", file.display());
    let text = match fs::read_to_string(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(true),
        read => read.map_err(|error| problem(error.to_string()))?,
    };
    let found: Option<DocumentMut> = text.parse().ok();
    let is_on = found.and_then(|found| found.get(KEY)?.as_bool());
    is_on.ok_or_else(|| problem(format!("it has to say `{KEY} = true` or `{KEY} = false`")))
}

fn write(file: &Path, is_on: bool) -> Result<(), String> {
    let folder = file.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)
        .and_then(|()| replace(folder, file, &format!("{KEY} = {is_on}\n")))
        .map_err(|error| format!("could not write {}: {error}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_on_until_the_user_says_otherwise_and_off_if_nobody_can_read_it() {
        let home = tempfile::tempdir().expect("folder");
        let file = home.path().join("board/p.toml");
        assert_eq!(read(&file), Ok(true));
        for is_on in [false, true] {
            write(&file, is_on).expect("written");
            assert_eq!(read(&file), Ok(is_on));
        }
        for text in ["", "light_sql = 1", "light_sql", "other = true"] {
            fs::write(&file, text).expect("write");
            let trouble = read(&file).expect_err(text);
            assert!(trouble.contains("p.toml"), "{trouble}");
        }
    }
}
