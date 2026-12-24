//! What `uv` gets to see of a project. It works outside the sandbox, and it runs
//! programs and build code that it finds in a project's folder. So it gets a copy
//! of only the files it needs, after a look at what they ask for.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use tempfile::TempDir;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, TableLike, TomlError, Value, value};

use crate::approval::visible;
use crate::problem::line_at;
use crate::python::{LOCK_FILE, PROJECT_FILE, same_group};
use crate::sha256;
use crate::store::if_exists;
use crate::uv_places::{Places, unusual_server, without_secrets};

const SETTINGS_FILE: &str = "uv.toml";
const VERSION_FILES: [&str; 2] = [".python-version", ".python-versions"];

/// Only the project's own code can say what these are.
const NEEDS_CODE: [&str; 2] = ["dependencies", "optional-dependencies"];
/// The settings that uv gets from a project. None of them can bring a program, a proxy
/// or a server for Python itself, or make a check weaker. uv gets new settings all the
/// time, so any other one is refused by its name.
const KEPT: [&str; 39] = [
    // Where packages come from. The lock must have a hash of each file from there.
    "index",
    "index-url",
    "extra-index-url",
    "find-links",
    "no-index",
    "index-strategy",
    // Checked by itself: only an index can be named there.
    SOURCES,
    "no-sources",
    "no-sources-package",
    // Which packages and versions. The names in here are checked for addresses.
    "dev-dependencies",
    "dependency-groups",
    "default-groups",
    "constraint-dependencies",
    "override-dependencies",
    "exclude-dependencies",
    "dependency-metadata",
    // This is only about versions. Nothing is built, whatever it says.
    "build-constraint-dependencies",
    "conflicts",
    "environments",
    "required-environments",
    "minimum-libc-version",
    "resolution",
    "prerelease",
    "prerelease-package",
    "fork-strategy",
    "exclude-newer",
    "exclude-newer-package",
    // What we say on the command line wins: nothing is built.
    "no-build",
    "no-build-package",
    "no-binary",
    "no-binary-package",
    "package",
    "managed",
    // Which version of uv, and whether it may download Python. It knows the address
    // and the hash of each one by itself.
    "required-version",
    "python-preference",
    "python-downloads",
    "offline",
    // Trusts what this computer trusts, which a company may need, and nobody else.
    "system-certs",
    "native-tls",
];
/// These change nothing in what we use uv for, or only how fast it is. uv does not get
/// to see them, so whatever they bring stays out.
const LEFT_OUT: [&str; 24] = [
    "add-bounds",
    // It has the address of a service. Whether to ask one is up to the user.
    "audit",
    "build-backend",
    // It reads variables and files, and asks `git`.
    "cache-keys",
    "check-url",
    "compile-bytecode",
    "concurrent-builds",
    "concurrent-downloads",
    "concurrent-installs",
    "config-settings",
    "config-settings-package",
    // The sandbox would not let a step follow the links that it can make.
    "link-mode",
    "no-build-isolation",
    "no-build-isolation-package",
    "no-cache",
    // Only for `uv pip`, as is `torch-backend`, which looks for a graphics card.
    "pip",
    "publish-url",
    "reinstall",
    "reinstall-package",
    "require-build-hashes",
    "torch-backend",
    "trusted-publishing",
    "upgrade",
    "upgrade-package",
];
/// This one makes uv ask a program called `keyring` for the user's passwords, unless
/// it says `disabled`.
const KEYRING: &str = "keyring-provider";
/// In an index. It makes uv believe an old list of versions, for years if it says so,
/// and that would count for every other project too.
const KEEP_FOR: &str = "cache-control";
/// Settings with addresses that are not those of a package.
const NOT_PACKAGES: [&str; 5] = [
    "index",
    "index-url",
    "extra-index-url",
    "find-links",
    SOURCES,
];
/// Those of them that are an address, or a list of some.
const ADDRESSES: [&str; 3] = ["index-url", "extra-index-url", "find-links"];
/// What uv writes at the top of a lock, and for each package in there. It understands
/// `package` by a second name too, and what stands there would not be looked at.
const IN_LOCK: [&str; 10] = [
    "version",
    "revision",
    "requires-python",
    "resolution-markers",
    "supported-markers",
    "required-markers",
    "conflicts",
    "options",
    "manifest",
    "package",
];
const IN_PACKAGE: [&str; 12] = [
    "name",
    "version",
    "source",
    "metadata",
    "sdist",
    "wheels",
    "resolution-markers",
    "dependencies",
    "optional-dependencies",
    "default-groups",
    "dev-dependencies",
    "group-requires-python",
];
/// The kinds of hash that nobody can make a second file for.
const STRONG: [&str; 4] = ["sha256", "sha384", "sha512", "blake2b"];
/// Where single packages come from.
const SOURCES: &str = "sources";

/// The build program that uv finds in the copy. There is none with this name, so
/// uv stops where it would run code of the project.
pub(crate) const NO_BUILD_PROGRAM: &str = "cakrawala_builds_nothing";

/// The files for uv in a folder of their own.
pub(crate) struct ForUv {
    pub folder: TempDir,
    /// A hash of each file as it was in the project, by name. Also of the packages in
    /// there that the lock has no hash of, by `package_name`.
    pub hashes: BTreeMap<String, String>,
}

/// Copies the files for uv into a new folder, or says what is wrong with them. `around`
/// is where folders with packages are: a branch has only the files in `project`.
pub(crate) fn copy(project: &Path, around: &Path) -> Result<ForUv, String> {
    let mut places = Places::new(around)?;
    let to = tempfile::tempdir().map_err(|error| error.to_string())?;
    let problem = |name: &str, error| format!("could not read `{name}`: {error}");
    let mut hashes = BTreeMap::new();
    let mut read = |name: &str| {
        let from = project.join(name);
        // Anything without a file makes uv say so in its own words.
        let text = match from.is_file() {
            true => if_exists(fs::read_to_string(from)).map_err(|error| problem(name, error))?,
            false => None,
        };
        if let Some(text) = &text {
            let hash = blake3::hash(text.as_bytes()).to_string();
            hashes.insert(name.to_owned(), hash);
        }
        Ok::<_, String>(text)
    };
    let write = |name: &str, text: &str| {
        fs::write(to.path().join(name), text).map_err(|error| problem(name, error))
    };

    // It was there before. Without it, nothing keeps uv in the copy.
    let text = read(PROJECT_FILE)?.ok_or_else(|| format!("`{PROJECT_FILE}` is gone"))?;
    let mut file = parse(PROJECT_FILE, &text)?;
    check_project(&file)?;
    if let Some(settings) = settings(&mut file)? {
        choose_settings(settings, PROJECT_FILE, &mut places)?;
    }
    let name = file.get("project").and_then(|project| project.get("name"));
    let own_name = name.and_then(Item::as_str).map(str::to_owned);
    build_nothing(&mut file)?;
    end_here(&mut file)?;
    write(PROJECT_FILE, &file.to_string())?;

    let mut added = BTreeMap::new();
    if let Some(text) = read(LOCK_FILE)? {
        let mut file = parse(LOCK_FILE, &text)?;
        added = add_hashes(&mut file, &places)?;
        check_lock(&file, own_name.as_deref(), &places)?;
        each_text(file.as_item_mut(), "", &mut |name, text| match name {
            "registry" => places.settle(text, LOCK_FILE),
            _ => Ok(()),
        })?;
        write(LOCK_FILE, &file.to_string())?;
    }
    if let Some(text) = read(SETTINGS_FILE)? {
        let mut file = parse(SETTINGS_FILE, &text)?;
        choose_settings(file.as_table_mut(), SETTINGS_FILE, &mut places)?;
        // Also if nothing is left: with this file, uv ignores those in the other one.
        write(SETTINGS_FILE, &file.to_string())?;
    }
    for name in VERSION_FILES {
        if let Some(text) = read(name)? {
            check_version(&text, name)?;
            write(name, &text)?;
        }
    }
    hashes.extend(added);
    Ok(ForUv { folder: to, hashes })
}

/// The servers that the files of this project name, besides the usual ones. A file that
/// cannot be read names none, because `copy` refuses it before anybody is asked.
pub(crate) fn servers(project: &Path) -> BTreeSet<String> {
    let read = |name: &str| -> Option<DocumentMut> {
        let text = fs::read_to_string(project.join(name)).ok()?;
        text.parse().ok()
    };
    let (file, own, lock) = (read(PROJECT_FILE), read(SETTINGS_FILE), read(LOCK_FILE));
    let uv = file.as_ref().and_then(|file| file.get("tool")?.get("uv"));
    let settings = uv.into_iter().chain(own.as_ref().map(|own| own.as_item()));
    let settings = settings.flat_map(|settings| {
        let names = ADDRESSES.iter().chain(&["index"]);
        names.flat_map(|name| texts(settings.get(name)))
    });
    let locked = texts(lock.as_ref().map(|lock| lock.as_item()));
    settings.chain(locked).filter_map(unusual_server).collect()
}

/// Takes away how the project itself is built. uv would do that to find out what
/// the project needs, also with `--no-build`, if the two files do not fit.
fn build_nothing(file: &mut DocumentMut) -> Result<(), String> {
    // Without a word about it, the table decides whether this is a package.
    if !file.contains_key("build-system") {
        let uv = uv_table(file)?;
        uv.entry("package").or_insert(value(false));
    }
    let mut build = InlineTable::new();
    build.insert("requires", Array::new().into());
    build.insert("build-backend", NO_BUILD_PROGRAM.into());
    file.insert("build-system", value(build));
    Ok(())
}

/// Makes this the whole project. Otherwise uv would go on in the folders above, where the
/// copy is next to files of others, and take settings, members and a lock from there.
fn end_here(file: &mut DocumentMut) -> Result<(), String> {
    uv_table(file)?.insert("workspace", value(InlineTable::new()));
    Ok(())
}

/// The same as `settings`, and makes them if there are none.
fn uv_table(file: &mut DocumentMut) -> Result<&mut dyn TableLike, String> {
    let empty = || Item::Value(InlineTable::new().into());
    let tool = file.entry("tool").or_insert_with(empty);
    let tool = tool.as_table_like_mut().ok_or_else(no_table)?;
    let uv = tool.entry("uv").or_insert_with(empty);
    uv.as_table_like_mut().ok_or_else(no_table)
}

/// The settings of uv in the project file.
fn settings(file: &mut DocumentMut) -> Result<Option<&mut dyn TableLike>, String> {
    let uv = file.get_mut("tool").and_then(|tool| tool.get_mut("uv"));
    uv.map(|uv| uv.as_table_like_mut().ok_or_else(no_table))
        .transpose()
}

fn no_table() -> String {
    format!("`tool.uv` in `{PROJECT_FILE}` is not a table")
}

/// uv may understand a file that we do not, so that is a mistake too.
fn parse(name: &str, text: &str) -> Result<DocumentMut, String> {
    text.parse().map_err(|error: TomlError| {
        // The error itself shows the line, which can have a password.
        let line = error.span().map_or(1, |span| line_at(text, span.start));
        let message = error.message().trim();
        format!("`{name}` has a mistake in line {line}: {message}")
    })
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
    if let Some(name) = texts(dynamic).iter().find(|name| NEEDS_CODE.contains(name)) {
        return Err(format!(
            "`dynamic` in `{PROJECT_FILE}` has `{name}`, so uv would run code of the project outside the sandbox to find out what it needs: list the packages in `{name}` instead"
        ));
    }
    if uv.is_some_and(|uv| uv.contains_key("workspace")) {
        return Err(format!(
            "`tool.uv.workspace` in `{PROJECT_FILE}` is not supported: it brings other folders along, whose code uv would run outside the sandbox"
        ));
    }
    let groups = [
        table(&["project", "optional-dependencies"]),
        table(&["dependency-groups"]),
    ];
    let groups = groups.into_iter().flatten().flat_map(TableLike::iter);
    let own = project.and_then(|project| project.get("dependencies"));
    let lists = groups.map(|(_, list)| Some(list)).chain([own]);
    lists
        .flat_map(texts)
        .try_for_each(|package| check_package(package, PROJECT_FILE))
}

/// A package can come from an index of the project, and from nowhere else.
fn check_sources(sources: &Item, file: &str) -> Result<(), String> {
    let sources = sources.as_table_like().into_iter();
    for (name, source) in sources.flat_map(TableLike::iter) {
        let keys = keys(source);
        let is_local = |key: &&str| ["path", "workspace", "editable"].contains(key);
        if keys.iter().any(is_local) {
            return Err(local(name, file));
        }
        // The others say when it counts.
        let is_known = |key: &&str| ["index", "marker", "extra", "group"].contains(key);
        if !keys.iter().all(is_known) {
            return Err(with_address(name, file));
        }
    }
    Ok(())
}

/// A table, or all tables in a list.
fn tables(item: &Item) -> Vec<&dyn TableLike> {
    fn like(table: &impl TableLike) -> &dyn TableLike {
        table
    }
    match item {
        Item::Table(table) => vec![like(table)],
        Item::Value(Value::InlineTable(table)) => vec![like(table)],
        Item::ArrayOfTables(list) => list.iter().map(like).collect(),
        Item::Value(Value::Array(list)) => {
            let list = list.iter().filter_map(Value::as_inline_table);
            list.map(like).collect()
        }
        _ => Vec::new(),
    }
}

/// The same, to change them.
fn tables_mut(item: &mut Item) -> Vec<&mut dyn TableLike> {
    fn like(table: &mut impl TableLike) -> &mut dyn TableLike {
        table
    }
    match item {
        Item::Table(table) => vec![like(table)],
        Item::Value(Value::InlineTable(table)) => vec![like(table)],
        Item::ArrayOfTables(list) => list.iter_mut().map(like).collect(),
        Item::Value(Value::Array(list)) => {
            let list = list.iter_mut().filter_map(Value::as_inline_table_mut);
            list.map(like).collect()
        }
        _ => Vec::new(),
    }
}

/// The keys of a table, or of all tables in a list.
fn keys(source: &Item) -> Vec<&str> {
    let one = source.as_table_like().into_iter().flat_map(TableLike::iter);
    let list = source.as_array().into_iter().flatten();
    let list = list.filter_map(Value::as_inline_table);
    let list = list.flat_map(|table| table.iter().map(|(key, _)| key));
    let tables = source.as_array_of_tables().into_iter().flatten();
    let tables = tables.flat_map(|table| table.iter().map(|(key, _)| key));
    one.map(|(key, _)| key).chain(list).chain(tables).collect()
}

/// Only a name and versions are fine. uv looks into a package with an address before
/// it knows whether the lock fits. It fills the user's variables into the address, and
/// follows other addresses in the package, also with `git`.
fn check_package(package: &str, file: &str) -> Result<(), String> {
    let known = ["https://", "http://", "git+", "ssh://"];
    match address(package) {
        None => Ok(()),
        Some(from) if known.iter().any(|start| from.starts_with(start)) => {
            Err(with_address(package, file))
        }
        Some(_) => Err(local(package, file)),
    }
}

/// The packages of a lock that have no hash because they are in a folder, as uv writes
/// them. They get the one that the file has now, so uv makes sure that it installs just
/// that. Returns these hashes too.
fn add_hashes(lock: &mut DocumentMut, places: &Places) -> Result<BTreeMap<String, String>, String> {
    let mut hashes = BTreeMap::new();
    let packages = lock.get_mut("package").into_iter().flat_map(tables_mut);
    for package in packages {
        let source = package.get("source").and_then(Item::as_table_like);
        let index = source.and_then(|source| source.get("registry")?.as_str());
        let Some(index) = index.map(str::to_owned) else {
            continue;
        };
        for name in ["sdist", "wheels"] {
            for file in package.get_mut(name).into_iter().flat_map(tables_mut) {
                // One that is there stays, right or wrong. uv would take the address.
                if file.contains_key("hash") || file.contains_key("url") {
                    continue;
                }
                let Some(place) = file.get("path").and_then(Item::as_str) else {
                    continue;
                };
                // Any other place is refused later.
                let Some(path) = places.package_file(&index, place) else {
                    continue;
                };
                let name = package_name(&index, place);
                let hash = sha256::of_file(&path)
                    .map_err(|error| format!("could not read `{}`: {error}", visible(&name)))?;
                file.insert("hash", value(format!("sha256:{hash}")));
                hashes.insert(name, hash);
            }
        }
    }
    Ok(hashes)
}

/// Where a package is, from what the lock says about its index and about itself.
pub(crate) fn package_name(index: &str, place: &str) -> String {
    format!("{index}/{place}")
}

/// uv asks each folder in here what it needs, before it compares the two files.
/// `own_name` is the name of the project.
fn check_lock(file: &DocumentMut, own_name: Option<&str>, places: &Places) -> Result<(), String> {
    check_keys(file.as_table(), &IN_LOCK)?;
    let packages = file.get("package").and_then(Item::as_array_of_tables);
    if packages.is_none() && file.contains_key("package") {
        return Err(format!("`{LOCK_FILE}` was not written by uv"));
    }
    for package in packages.into_iter().flatten() {
        check_keys(package, &IN_PACKAGE)?;
        let source = package.get("source").and_then(Item::as_table_like);
        let sources = || source.into_iter().flat_map(TableLike::iter);
        let name = package.get("name").and_then(Item::as_str);
        let is_project = own_name
            .zip(name)
            .is_some_and(|(own, name)| same_group(own, name));
        let shown = name.unwrap_or("a package");
        if sources().any(|(kind, _)| matches!(kind, "git" | "url")) {
            return Err(with_address(shown, LOCK_FILE));
        }
        // The project itself is `.`.
        let is_other = |(kind, place): (&str, &Item)| {
            let is_own = is_project && place.as_str() == Some(".");
            kind != "registry" && !is_own
        };
        if sources().any(is_other) {
            return Err(local(shown, LOCK_FILE));
        }
        let index = sources().find_map(|(_, index)| index.as_str());
        for name in ["sdist", "wheels"] {
            let files = package.get(name).into_iter().flat_map(tables);
            for place in files.flat_map(|file| [file.get("url"), file.get("path")]) {
                if let Some(place) = place.and_then(Item::as_str) {
                    places.package(index.unwrap_or_default(), place, LOCK_FILE)?;
                }
            }
        }
        for wheel in package.get("wheels").into_iter().flat_map(tables) {
            check_hash(wheel, shown)?;
        }
    }
    Ok(())
}

/// Without a hash, uv takes whatever the index sends for this version, and no recipe
/// would say that it was something else. Only ready-made files are ever installed.
fn check_hash(wheel: &dyn TableLike, package: &str) -> Result<(), String> {
    let text = |name: &str| wheel.get(name).and_then(Item::as_str);
    // Two different files can have the same `md5`.
    let is_strong = |hash: &str| {
        let hash = hash.split_once(':');
        hash.is_some_and(|(kind, hash)| {
            STRONG.contains(&kind)
                && hash.len() >= 64
                && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
    };
    if text("hash").is_some_and(is_strong) {
        return Ok(());
    }
    let place = text("url").or(text("path")).unwrap_or("a file");
    let place = without_secrets(place);
    let name = place.rsplit('/').next().unwrap_or(&place);
    Err(format!(
        "`{}` in `{LOCK_FILE}` has no `sha256` hash for `{}`, so nobody would notice if its content changed: run `uv lock` with an index that gives hashes, or put the file in a folder of the project, where it needs none",
        visible(package),
        name
    ))
}

fn check_keys(table: &Table, known: &[&str]) -> Result<(), String> {
    match table.iter().find(|(key, _)| !known.contains(key)) {
        Some((key, _)) => Err(format!(
            "`{}` in `{LOCK_FILE}` is not known, so nobody could check what uv would do with it: write the file again with `uv lock`, and if that does not help, with another version of uv",
            visible(key)
        )),
        None => Ok(()),
    }
}

/// Refuses what is not known to be harmless, and takes out what uv does not need.
fn choose_settings(
    settings: &mut dyn TableLike,
    file: &str,
    places: &mut Places,
) -> Result<(), String> {
    for (name, setting) in settings.iter() {
        let is_off = name == KEYRING && setting.as_str() == Some("disabled");
        if !is_off && !KEPT.contains(&name) && !LEFT_OUT.contains(&name) {
            return Err(format!(
                "`{}` in `{file}` is not allowed, because it could bring a program, a server or a weaker check from somebody else: take it out, or put it in your own settings of uv instead",
                visible(name)
            ));
        }
        if name == SOURCES {
            check_sources(setting, file)?;
        }
        if KEPT.contains(&name) && !NOT_PACKAGES.contains(&name) {
            for package in texts(Some(setting)) {
                check_package(package, file)?;
            }
        }
    }
    for name in LEFT_OUT {
        settings.remove(name);
    }
    for name in ADDRESSES {
        if let Some(list) = settings.get_mut(name) {
            each_text(list, name, &mut |_, text| places.settle(text, file))?;
        }
    }
    for index in settings.get_mut("index").into_iter().flat_map(tables_mut) {
        index.remove(KEEP_FOR);
        if let Some(address) = index.get_mut("url") {
            each_text(address, "url", &mut |_, text| places.settle(text, file))?;
        }
    }
    Ok(())
}

/// uv starts a program that is named there, and downloads some other kinds of Python
/// without a hash. Those also hide behind the name of a system, as in
/// `cpython-3.13.2-emscripten-wasm32-musl`.
fn check_version(text: &str, file: &str) -> Result<(), String> {
    let is_version = |line: &str| {
        let line = line.to_ascii_lowercase();
        let mut names = ["cpython", "python", "cp"].into_iter();
        let version = names
            .find_map(|name| line.strip_prefix(name))
            .map_or(&line[..], |rest| {
                rest.strip_prefix(['@', '-']).unwrap_or(rest)
            });
        let is_known = |c: char| c.is_ascii_alphanumeric() || " .,+<>=!~*".contains(c);
        let starts_well = |c: char| c.is_ascii_digit() || "<>=!~".contains(c);
        version.starts_with(starts_well) && version.chars().all(is_known)
    };
    let lines = text.lines().map(str::trim);
    let mut lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    match lines.find(|line| !is_version(line)) {
        Some(line) => Err(format!(
            "`{}` in `{file}` is not a version of Python, such as `3.12`; other kinds, such as PyPy, are not supported",
            without_secrets(line)
        )),
        None => Ok(()),
    }
}

/// Every text in here, however deep: a package can be in a list in a table in a list.
fn texts(item: Option<&Item>) -> Vec<&str> {
    fn inside(value: &Value) -> Vec<&str> {
        match value {
            Value::String(text) => vec![text.value()],
            Value::Array(list) => list.iter().flat_map(inside).collect(),
            Value::InlineTable(table) => {
                let values = table.iter().map(|(_, value)| value);
                values.flat_map(inside).collect()
            }
            _ => Vec::new(),
        }
    }
    fn in_table(table: &Table) -> Vec<&str> {
        let items = table.iter().map(|(_, item)| Some(item));
        items.flat_map(texts).collect()
    }
    match item {
        Some(Item::Value(value)) => inside(value),
        Some(Item::Table(table)) => in_table(table),
        Some(Item::ArrayOfTables(tables)) => tables.iter().flat_map(in_table).collect(),
        Some(Item::None) | None => Vec::new(),
    }
}

/// Calls `change` with every text in here, however deep, and the name it stands behind.
fn each_text(
    item: &mut Item,
    name: &str,
    change: &mut dyn FnMut(&str, &mut Value) -> Result<(), String>,
) -> Result<(), String> {
    fn inside(
        value: &mut Value,
        name: &str,
        change: &mut dyn FnMut(&str, &mut Value) -> Result<(), String>,
    ) -> Result<(), String> {
        match value {
            Value::String(_) => change(name, value),
            Value::Array(list) => {
                let mut list = list.iter_mut();
                list.try_for_each(|value| inside(value, name, change))
            }
            Value::InlineTable(table) => {
                let mut table = table.iter_mut();
                table.try_for_each(|(name, value)| inside(value, &name, change))
            }
            _ => Ok(()),
        }
    }
    match item {
        Item::Value(value) => inside(value, name, change),
        Item::Table(table) => {
            let mut table = table.iter_mut();
            table.try_for_each(|(name, item)| each_text(item, &name, change))
        }
        Item::ArrayOfTables(tables) => {
            let mut items = tables.iter_mut().flat_map(Table::iter_mut);
            items.try_for_each(|(name, item)| each_text(item, &name, change))
        }
        Item::None => Ok(()),
    }
}

/// Where a package such as `tool @ https://example.com/tool.whl` comes from.
fn address(package: &str) -> Option<&str> {
    let (name, from) = package.split_once('@')?;
    // Behind a `;` comes only where it is needed.
    (!name.contains(';')).then(|| from.trim())
}

fn with_address(package: &str, file: &str) -> String {
    format!(
        "`{}` in `{file}` has an address of its own, and only packages from an index such as PyPI are supported: for an address, uv could start `git` outside the sandbox, with your own settings and keys. Name a released version instead, such as `thing==1.0`",
        without_secrets(package)
    )
}

fn local(package: &str, file: &str) -> String {
    format!(
        "`{}` in `{file}` comes from a folder or file on this computer, which is not supported yet: uv would run its code outside the sandbox, and a change in it would go unnoticed",
        without_secrets(package)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_versions_of_the_usual_python_are_accepted() {
        for version in [
            "",
            "# a note",
            "3",
            "3.12",
            " 3.12.3 ",
            "312",
            "3.13t",
            "3.13+freethreaded",
            "3.14.0rc1",
            ">=3.10, <3.14",
            "==3.12.*",
            "~=3.12",
            "python3.12",
            "cpython@3.12",
            "cpython-3.12",
            "CPython3.12",
            "cp312",
        ] {
            assert_eq!(check_version(version, ".python-version"), Ok(()));
        }
        for version in [
            "pyodide",
            "pypy",
            "pypy3.10",
            "pp310",
            "graalpy@24",
            "any",
            "python",
            "my-environment",
            "/usr/bin/python3",
            "3.12/python",
            // All of these are Pyodide.
            "cpython-3.13.2-emscripten-wasm32-musl",
            "3.13-emscripten",
            "emscripten",
            "3.12\npyodide",
        ] {
            let problem = check_version(version, ".python-version").expect_err(version);
            assert!(problem.contains("is not a version of Python"), "{problem}");
        }
    }

    /// No version of uv may find something there that nobody looked at.
    #[test]
    fn sources_name_only_an_index_in_both_files() {
        let folder = tempfile::tempdir().expect("folder");
        let place = |file: &str| folder.path().join(file);
        for (source, expected) in [
            ("{ index = \"own\", marker = \"extra == 'a'\" }", None),
            ("{ url = \"http://127.0.0.1:1/x.whl\" }", Some("address")),
            ("{ git = \"http://127.0.0.1:1/x\" }", Some("address")),
            ("[{ index = \"own\" }, { new = \"x\" }]", Some("address")),
            ("{ path = \"x\" }", Some("folder or file")),
            ("[{ workspace = true }]", Some("folder or file")),
        ] {
            for (file, table) in [
                (PROJECT_FILE, "tool.uv.sources"),
                (SETTINGS_FILE, "sources"),
            ] {
                fs::write(place(PROJECT_FILE), "[project]\nname = \"p\"\n").expect("write");
                let _ = fs::remove_file(place(SETTINGS_FILE));
                fs::write(place(file), format!("[{table}]\nthing = {source}\n")).expect("write");
                let problem = copy(folder.path(), folder.path()).err();
                let Some(expected) = expected else {
                    assert_eq!(problem, None, "{file} {source}");
                    continue;
                };
                let problem = problem.expect(source);
                assert!(
                    problem.contains(&format!("`thing` in `{file}`")),
                    "{problem}"
                );
                assert!(problem.contains(expected), "{problem}");
            }
        }
    }

    #[test]
    fn uv_does_not_get_to_see_what_it_does_not_need() {
        let folder = tempfile::tempdir().expect("folder");
        let settings: String = LEFT_OUT.map(|name| format!("{name} = [\"x\"]\n")).concat();
        let settings = format!("{settings}offline = true\n");
        let project = format!("[project]\nname = \"p\"\n[tool.uv]\n{settings}");
        fs::write(folder.path().join(PROJECT_FILE), project).expect("write");
        fs::write(folder.path().join(SETTINGS_FILE), settings).expect("write");
        let copy = copy(folder.path(), folder.path()).expect("allowed");
        for file in [PROJECT_FILE, SETTINGS_FILE] {
            let text = fs::read_to_string(copy.folder.path().join(file)).expect("read");
            assert!(text.contains("offline"), "{text}");
            let is_there = |name: &&&str| text.contains(&format!("{name} = [\"x"));
            let left = LEFT_OUT.iter().find(is_there);
            assert_eq!(left, None, "{text}");
        }
    }

    #[test]
    fn an_index_cannot_say_how_long_its_list_is_kept() {
        let folder = tempfile::tempdir().expect("folder");
        let place = |file: &str| folder.path().join(file);
        let keep = "cache-control = { api = \"max-age=365000000\" }";
        let index = format!("url = \"https://a.example\"\n{keep}\n");
        let inline = format!("[{{ url = \"https://a.example\", {keep} }}]");
        let first = "[[index]]\nurl = \"https://b.example\"\n";
        for (project, settings) in [
            (format!("[[tool.uv.index]]\n{index}"), String::new()),
            (format!("[tool.uv]\nindex = {inline}\n"), String::new()),
            (String::new(), format!("{first}[[index]]\n{index}")),
            (String::new(), format!("index = {inline}\n")),
        ] {
            let project = format!("[project]\nname = \"p\"\n{project}");
            fs::write(place(PROJECT_FILE), project).expect("write");
            fs::write(place(SETTINGS_FILE), settings).expect("write");
            let copy = copy(folder.path(), folder.path()).expect("allowed");
            let text = [PROJECT_FILE, SETTINGS_FILE]
                .map(|file| fs::read_to_string(copy.folder.path().join(file)).expect("read"))
                .concat();
            assert!(text.contains("https://a.example"), "{text}");
            assert!(!text.contains("max-age"), "{text}");
        }
    }
}
