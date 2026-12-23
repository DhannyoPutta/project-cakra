//! What `uv` gets to see of a project. It works outside the sandbox, and it runs
//! programs and build code that it finds in a project's folder. So it gets a copy
//! of only the files it needs, after a look at what they ask for.

use std::fs;
use std::path::Path;

use tempfile::TempDir;
use toml_edit::{Array, DocumentMut, InlineTable, Item, TableLike, value};

use crate::approval::visible;
use crate::python::{LOCK_FILE, PROJECT_FILE, same_group};
use crate::store::if_exists;

const SETTINGS_FILE: &str = "uv.toml";
const VERSION_FILES: [&str; 2] = [".python-version", ".python-versions"];

/// Only the project's own code can say what these are.
const NEEDS_CODE: [&str; 2] = ["dependencies", "optional-dependencies"];
/// Settings that bring programs, or notes about programs, from somewhere else.
const REFUSED: [&str; 6] = [
    "cache-dir",
    "extra-build-dependencies",
    "extra-build-variables",
    "python-downloads-json-url",
    "python-install-mirror",
    "pypy-install-mirror",
];
/// This one makes uv ask a program called `keyring` for the user's passwords.
const KEYRING: &str = "keyring-provider";
/// Lists in `[tool.uv]` that name packages.
const MORE_PACKAGES: [&str; 4] = [
    "dev-dependencies",
    "override-dependencies",
    "constraint-dependencies",
    "build-constraint-dependencies",
];

/// The build program that uv finds in the copy. There is none with this name, so
/// uv stops where it would run code of the project.
pub(crate) const NO_BUILD_PROGRAM: &str = "cakrawala_builds_nothing";

/// Copies the files for uv into a new folder, or says what is wrong with them.
pub(crate) fn copy(project: &Path) -> Result<TempDir, String> {
    let to = tempfile::tempdir().map_err(|error| error.to_string())?;
    let problem = |name: &str, error| format!("could not read `{name}`: {error}");
    let read = |name: &str| {
        let from = project.join(name);
        // Anything without a file makes uv say so in its own words.
        match from.is_file() {
            true => if_exists(fs::read_to_string(from)).map_err(|error| problem(name, error)),
            false => Ok(None),
        }
    };
    let write = |name: &str, text: &str| {
        fs::write(to.path().join(name), text).map_err(|error| problem(name, error))
    };

    let mut own_name = None;
    if let Some(text) = read(PROJECT_FILE)? {
        let mut file = parse(PROJECT_FILE, &text)?;
        check_project(&file)?;
        let name = file.get("project").and_then(|project| project.get("name"));
        own_name = name.and_then(Item::as_str).map(str::to_owned);
        build_nothing(&mut file)?;
        write(PROJECT_FILE, &file.to_string())?;
    }
    if let Some(text) = read(LOCK_FILE)? {
        check_lock(&text, own_name.as_deref())?;
        write(LOCK_FILE, &text)?;
    }
    if let Some(text) = read(SETTINGS_FILE)? {
        check_settings(&text)?;
        write(SETTINGS_FILE, &text)?;
    }
    for name in VERSION_FILES {
        if let Some(text) = read(name)? {
            check_version(&text, name)?;
            write(name, &text)?;
        }
    }
    Ok(to)
}

/// Takes away how the project itself is built. uv would do that to find out what
/// the project needs, also with `--no-build`, if the two files do not fit.
fn build_nothing(file: &mut DocumentMut) -> Result<(), String> {
    let wrong = || format!("`tool.uv` in `{PROJECT_FILE}` is not a table");
    // Without a word about it, the table decides whether this is a package.
    if !file.contains_key("build-system") {
        let empty = || Item::Value(InlineTable::new().into());
        let tool = file.entry("tool").or_insert_with(empty);
        let tool = tool.as_table_like_mut().ok_or_else(wrong)?;
        let uv = tool.entry("uv").or_insert_with(empty);
        let uv = uv.as_table_like_mut().ok_or_else(wrong)?;
        uv.entry("package").or_insert(value(false));
    }
    let mut build = InlineTable::new();
    build.insert("requires", Array::new().into());
    build.insert("build-backend", NO_BUILD_PROGRAM.into());
    file.insert("build-system", value(build));
    Ok(())
}

/// uv may understand a file that we do not, so that is a mistake too.
fn parse(name: &str, text: &str) -> Result<DocumentMut, String> {
    text.parse()
        .map_err(|error| format!("`{name}` has a mistake: {error}"))
}

fn check_project(file: &DocumentMut) -> Result<(), String> {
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
        let is_git = |source: &dyn TableLike| {
            let url = source.get("url").and_then(Item::as_str);
            source.contains_key("git") || url.is_some_and(is_repository)
        };
        let any = |is: &dyn Fn(&dyn TableLike) -> bool| {
            let list = source.as_array().into_iter().flatten();
            let mut list = list.filter_map(|source| source.as_inline_table());
            let mut tables = source.as_array_of_tables().into_iter().flatten();
            source.as_table_like().is_some_and(is)
                || list.any(|source| is(source))
                || tables.any(|source| is(source))
        };
        if any(&is_git) {
            return Err(from_git(name, PROJECT_FILE));
        }
        if any(&is_local) {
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
    for package in lists.flat_map(texts) {
        if address(package).is_some_and(is_repository) {
            return Err(from_git(package, PROJECT_FILE));
        }
        if is_local(package) {
            return Err(local(package, PROJECT_FILE));
        }
    }
    Ok(())
}

/// uv asks each folder in here what it needs, before it compares the two files.
/// `own_name` is the name of the project.
fn check_lock(text: &str, own_name: Option<&str>) -> Result<(), String> {
    let file = parse(LOCK_FILE, text)?;
    let packages = file.get("package").and_then(Item::as_array_of_tables);
    if packages.is_none() && file.contains_key("package") {
        return Err(format!("`{LOCK_FILE}` was not written by uv"));
    }
    for package in packages.into_iter().flatten() {
        let source = package.get("source").and_then(Item::as_table_like);
        let places = || source.into_iter().flat_map(TableLike::iter);
        let name = package.get("name").and_then(Item::as_str);
        let is_project = own_name
            .zip(name)
            .is_some_and(|(own, name)| same_group(own, name));
        let shown = name.unwrap_or("a package");
        let is_git = |(kind, place): (&str, &Item)| {
            kind == "git" || kind == "url" && place.as_str().is_some_and(is_repository)
        };
        if places().any(is_git) {
            return Err(from_git(shown, LOCK_FILE));
        }
        // The project itself is `.`.
        let is_other = |(kind, place): (&str, &Item)| {
            let is_own = is_project && place.as_str() == Some(".");
            !matches!(kind, "registry" | "url") && !is_own
        };
        if places().any(is_other) {
            return Err(local(shown, LOCK_FILE));
        }
    }
    Ok(())
}

fn check_settings(text: &str) -> Result<(), String> {
    check_keys(parse(SETTINGS_FILE, text)?.as_table(), SETTINGS_FILE)
}

fn check_keys(settings: &dyn TableLike, file: &str) -> Result<(), String> {
    let keyring = settings.get(KEYRING);
    let keyring = keyring.filter(|provider| provider.as_str() != Some("disabled"));
    let mut refused = REFUSED.iter().filter(|name| settings.contains_key(name));
    match keyring.map(|_| &KEYRING).or_else(|| refused.next()) {
        Some(name) => Err(format!(
            "`{name}` in `{file}` is not allowed, because it could bring a program that runs outside the sandbox: put it in your own settings of uv instead"
        )),
        None => Ok(()),
    }
}

/// uv starts a program that is named there.
fn check_version(text: &str, file: &str) -> Result<(), String> {
    let is_version = |line: &&str| {
        let mut letters = line.chars();
        letters.all(|c| c.is_ascii_alphanumeric() || " .,+-_@<>=!~*".contains(c))
    };
    let mut lines = text.lines().map(str::trim);
    match lines.find(|line| !line.starts_with('#') && !is_version(line)) {
        Some(line) => Err(format!(
            "`{}` in `{file}` is not a version of Python, such as `3.12`",
            visible(line)
        )),
        None => Ok(()),
    }
}

/// The texts in a list, also in tables in it. Those name other groups, or say when
/// uv takes another version.
fn texts(list: Option<&Item>) -> impl Iterator<Item = &str> {
    let list = list.and_then(Item::as_array).into_iter().flatten();
    list.flat_map(|entry| {
        let table = entry.as_inline_table().into_iter();
        let inside = table.flat_map(|table| table.iter().map(|(_, value)| value));
        inside.chain([entry]).filter_map(|text| text.as_str())
    })
}

/// Where a package such as `tool @ https://example.com/tool.whl` comes from.
fn address(package: &str) -> Option<&str> {
    let (name, from) = package.split_once('@')?;
    // Behind a `;` comes only where it is needed.
    (!name.contains(';')).then(|| from.trim())
}

/// Whether that is on this computer.
fn is_local(package: &str) -> bool {
    let known = ["https://", "http://"];
    address(package).is_some_and(|from| !known.iter().any(|start| from.starts_with(start)))
}

/// Whether uv gets it with `git`. The end of the name is enough for that.
fn is_repository(address: &str) -> bool {
    // uv does not see these either.
    let address: String = address.chars().filter(|c| !c.is_control()).collect();
    let address = address.to_lowercase();
    let end = address.find(['?', '#', ';', ' ']).unwrap_or(address.len());
    let path = address[..end].trim_end_matches(['/', '\\']);
    address.starts_with("git+") || path.ends_with(".git")
}

fn from_git(package: &str, file: &str) -> String {
    format!(
        "`{}` in `{file}` comes from `git`, which is not supported: uv would start that program outside the sandbox, with your own settings and keys. Use a released version, or the address of a `.whl` file",
        visible(package)
    )
}

fn local(package: &str, file: &str) -> String {
    format!(
        "`{}` in `{file}` comes from a folder or file on this computer, which is not supported yet: uv would run its code outside the sandbox, and a change in it would go unnoticed",
        visible(package)
    )
}
