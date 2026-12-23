//! What `uv` gets to see of a project. It works outside the sandbox, and it runs
//! programs and build code that it finds in a project's folder. So it gets a copy
//! of only the files it needs, after a look at what they ask for.

use std::fs;
use std::path::Path;

use tempfile::TempDir;
use toml_edit::{DocumentMut, Item, TableLike};

use crate::approval::visible;
use crate::python::{LOCK_FILE, PROJECT_FILE};
use crate::store::if_exists;

const SETTINGS_FILE: &str = "uv.toml";
const VERSION_FILES: [&str; 2] = [".python-version", ".python-versions"];

/// Only the project's own code can say what these are.
const NEEDS_CODE: [&str; 2] = ["dependencies", "optional-dependencies"];
/// Settings that bring programs, or notes about programs, from somewhere else.
const REFUSED: [&str; 4] = [
    "cache-dir",
    "python-downloads-json-url",
    "python-install-mirror",
    "pypy-install-mirror",
];
/// Lists in `[tool.uv]` that name packages.
const MORE_PACKAGES: [&str; 4] = [
    "dev-dependencies",
    "override-dependencies",
    "constraint-dependencies",
    "build-constraint-dependencies",
];

/// Copies the files for uv into a new folder, or says what is wrong with them.
pub(crate) fn copy(project: &Path) -> Result<TempDir, String> {
    let to = tempfile::tempdir().map_err(|error| error.to_string())?;
    for (name, check) in [
        (PROJECT_FILE, check_project as fn(&str) -> _),
        (LOCK_FILE, check_lock),
        (SETTINGS_FILE, check_settings),
        (VERSION_FILES[0], |text| check_version(text, 0)),
        (VERSION_FILES[1], |text| check_version(text, 1)),
    ] {
        let problem = |error| format!("could not read `{name}`: {error}");
        // Anything without a file makes uv say so in its own words.
        let from = project.join(name);
        if !from.is_file() {
            continue;
        }
        let Some(text) = if_exists(fs::read_to_string(from)).map_err(problem)? else {
            continue;
        };
        check(&text)?;
        fs::write(to.path().join(name), text).map_err(problem)?;
    }
    Ok(to)
}

/// uv may understand a file that we do not, so that is a mistake too.
fn parse(name: &str, text: &str) -> Result<DocumentMut, String> {
    text.parse()
        .map_err(|error| format!("`{name}` has a mistake: {error}"))
}

fn check_project(text: &str) -> Result<(), String> {
    let file = parse(PROJECT_FILE, text)?;
    let table = |path: &[&str]| {
        let mut item = Some(file.as_item());
        for name in path {
            item = item.and_then(|item| item.get(name));
        }
        item.and_then(Item::as_table_like)
    };
    let (project, uv) = (table(&["project"]), table(&["tool", "uv"]));
    let dynamic = project.and_then(|project| project.get("dynamic"));
    if let Some(name) = texts(dynamic).find(|name| NEEDS_CODE.contains(name)) {
        return Err(format!(
            "`dynamic` in `{PROJECT_FILE}` has `{name}`, so uv would run code of the project outside the sandbox to find out what it needs: list the packages in `{name}` instead"
        ));
    }
    if uv.is_some_and(|uv| uv.contains_key("workspace")) {
        return Err(format!(
            "`tool.uv.workspace` in `{PROJECT_FILE}` is not supported: it brings other folders along, whose code uv would run outside the sandbox"
        ));
    }
    if let Some(uv) = uv {
        check_keys(uv, PROJECT_FILE)?;
    }
    let sources = table(&["tool", "uv", "sources"]).into_iter();
    for (name, source) in sources.flat_map(TableLike::iter) {
        let is_local = |source: &dyn TableLike| {
            let mut keys = source.iter().map(|(key, _)| key);
            keys.any(|key| matches!(key, "path" | "workspace" | "editable"))
        };
        let one = source.as_table_like().is_some_and(is_local);
        let list = source.as_array().into_iter().flatten();
        let mut list = list.filter_map(|source| source.as_inline_table());
        let mut tables = source.as_array_of_tables().into_iter().flatten();
        if one || list.any(|source| is_local(source)) || tables.any(|source| is_local(source)) {
            return Err(local(name, PROJECT_FILE));
        }
    }
    let groups = [
        table(&["project", "optional-dependencies"]),
        table(&["dependency-groups"]),
    ];
    let groups = groups.into_iter().flatten().flat_map(TableLike::iter);
    let own = project.and_then(|project| project.get("dependencies"));
    let more = MORE_PACKAGES.map(|name| uv.and_then(|uv| uv.get(name)));
    let lists = groups.map(|(_, list)| Some(list)).chain([own]).chain(more);
    match lists.flat_map(texts).find(|package| is_local(package)) {
        Some(package) => Err(local(package, PROJECT_FILE)),
        None => Ok(()),
    }
}

/// uv asks each folder in here what it needs, before it compares the two files.
fn check_lock(text: &str) -> Result<(), String> {
    let file = parse(LOCK_FILE, text)?;
    let packages = file.get("package").and_then(Item::as_array_of_tables);
    if packages.is_none() && file.contains_key("package") {
        return Err(format!("`{LOCK_FILE}` was not written by uv"));
    }
    for package in packages.into_iter().flatten() {
        let source = package.get("source").and_then(Item::as_table_like);
        let mut places = source.into_iter().flat_map(TableLike::iter);
        // The project itself is `.`.
        let is_other = |(kind, place): (&str, &Item)| {
            !matches!(kind, "registry" | "git" | "url") && place.as_str() != Some(".")
        };
        if places.any(is_other) {
            let name = package.get("name").and_then(Item::as_str);
            return Err(local(name.unwrap_or("a package"), LOCK_FILE));
        }
    }
    Ok(())
}

fn check_settings(text: &str) -> Result<(), String> {
    check_keys(parse(SETTINGS_FILE, text)?.as_table(), SETTINGS_FILE)
}

fn check_keys(settings: &dyn TableLike, file: &str) -> Result<(), String> {
    match REFUSED.iter().find(|name| settings.contains_key(name)) {
        Some(name) => Err(format!(
            "`{name}` in `{file}` is not allowed, because it could bring a program that runs outside the sandbox: put it in your own settings of uv instead"
        )),
        None => Ok(()),
    }
}

/// uv starts a program that is named there.
fn check_version(text: &str, file: usize) -> Result<(), String> {
    let is_version = |line: &&str| {
        let mut letters = line.chars();
        letters.all(|c| c.is_ascii_alphanumeric() || " .,+-_@<>=!~*".contains(c))
    };
    let mut lines = text.lines().map(str::trim);
    match lines.find(|line| !line.starts_with('#') && !is_version(line)) {
        Some(line) => Err(format!(
            "`{}` in `{}` is not a version of Python, such as `3.12`",
            visible(line),
            VERSION_FILES[file]
        )),
        None => Ok(()),
    }
}

/// The texts in a list. Groups also have tables in them, which name other groups.
fn texts(list: Option<&Item>) -> impl Iterator<Item = &str> {
    let list = list.and_then(Item::as_array).into_iter().flatten();
    list.filter_map(|text| text.as_str())
}

/// Whether a package such as `tool @ file:///home/me/tool` is on this computer.
fn is_local(package: &str) -> bool {
    let from = package.split_once('@');
    // Behind a `;` comes only where it is needed.
    let from = from.filter(|(name, _)| !name.contains(';'));
    from.is_some_and(|(_, from)| {
        let known = ["https://", "http://", "git+"];
        !known.iter().any(|start| from.trim().starts_with(start))
    })
}

fn local(package: &str, file: &str) -> String {
    format!(
        "`{}` in `{file}` comes from a folder or file on this computer, which is not supported yet: uv would run its code outside the sandbox, and a change in it would go unnoticed",
        visible(package)
    )
}
