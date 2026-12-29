//! Loads a project folder and checks that its parts agree with each other.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::approval::visible;
use crate::choice::Conditions;
use crate::command::{Command, OUTPUT, Python, TABLE_FORMATS, Type};
use crate::database::logins::{Logins, Missing};
use crate::database::{self, Brand, Login};
use crate::far;
use crate::files;
use crate::graph;
use crate::manifest::{self, FILE};
use crate::merge::{self, Merged, Repeats};
use crate::problem::{Problem, line_at};
use crate::python::{FOR_PYTHON, LOCK_FILE, PROJECT_FILE, same_group};
use crate::recipe;
use crate::remote;
use crate::scout::Scout;
use crate::similar::similar;
use crate::sql;
use crate::store::{self, ROOT};
use crate::views::charts;

pub use crate::manifest::{After, Input, Kind, Node, Remote, Reuse};

/// Python's reserved words that are also valid node names.
const PYTHON_WORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];

const REMOTE_SCHEMES: &[&str] = &["http", "https", "s3"];

/// The results of each node, by node name and then by result name.
pub(crate) type Outputs = BTreeMap<String, BTreeMap<String, Type>>;

/// A project with no known problems.
#[derive(Debug, Clone)]
pub struct Project {
    /// Where its steps are, and where they run.
    pub folder: PathBuf,
    /// Where its data is. Only a branch has the two in different places, and the
    /// locations of its data nodes are then complete paths.
    pub data_folder: PathBuf,
    pub name: String,
    /// In run order: every node comes after its inputs.
    pub nodes: Vec<Node>,
    /// The number of nodes on the longest chain.
    pub depth: usize,
    /// The code of each SQL node, by node name.
    pub code: BTreeMap<String, Code>,
    /// The databases it needs, by the name it calls them.
    pub connections: BTreeMap<String, Brand>,
    /// How to reach them. Comes from the user and not from the project.
    logins: BTreeMap<String, Result<Login, Missing>>,
    /// The SQL of each step that runs in one of them, by node name.
    pub remote_code: BTreeMap<String, RemoteCode>,
    pub duckdb_version: String,
    /// What each node gives.
    pub outputs: Outputs,
    /// Advice. The project runs without following it.
    pub warnings: Vec<Problem>,
    /// The data nodes whose data the user chose for this run.
    pub given: BTreeSet<String>,
    /// Those of them whose data arrived through a pipe, so it is with our files.
    pub(crate) piped: BTreeSet<String>,
    merged: Merged,
    /// The SQL steps that the project file does not tell to save their result.
    unsaved_steps: BTreeSet<String>,
    /// Which answers each node needs to run.
    pub(crate) conditions: Conditions,
    /// How to look around for the question that this was loaded for.
    pub(crate) scout: Scout,
    /// Code that is in no file, by the path that its step names.
    pub(crate) unsaved: BTreeMap<String, Unsaved>,
}

/// Code that somebody only tries.
#[derive(Debug, Clone, Default)]
pub(crate) struct Unsaved {
    pub text: String,
    /// The line of what the user typed that each of its lines was. For Python only.
    pub lines: Vec<Option<usize>>,
    /// That, for its mistakes. For Python only.
    pub typed: String,
}

impl Project {
    /// The files and folders with data that are not there, as the project file names them.
    pub fn missing_data(&self) -> Vec<&str> {
        let locations = self.nodes.iter().filter_map(|node| match &node.kind {
            Kind::Data(location) if !recipe::is_remote(location) => Some(&location[..]),
            _ => None,
        });
        let is_missing = |location: &&str| !self.data_folder.join(location).exists();
        let missing: BTreeSet<&str> = locations.filter(is_missing).collect();
        missing.into_iter().collect()
    }

    /// The complete paths of the same.
    pub(crate) fn places_of_missing_data(&self) -> BTreeSet<PathBuf> {
        let missing = self.missing_data().into_iter();
        let places = missing.map(|location| self.data_folder.join(location));
        places
            .map(|place| std::path::absolute(&place).unwrap_or(place))
            .collect()
    }

    /// Whether its steps are a copy of those of another project.
    pub(crate) fn is_branch(&self) -> bool {
        self.folder != self.data_folder
    }

    /// The steps whose query takes this one along, as far as that is clear
    /// without looking at the data. For a run, ask `Data::runs_inside`.
    pub fn runs_inside(&self, node: &str) -> &[String] {
        self.merged.get(node).map_or(&[], Vec::as_slice)
    }

    /// How often the steps that take others along repeat them, by the name of the other.
    pub(crate) fn repeats(&self) -> BTreeMap<String, Vec<(String, Repeats)>> {
        merge::repeats(&self.nodes, &self.code, &self.merged)
    }

    /// Whether the charts of the canvas are now about other steps, so that some have to run by
    /// themselves or need not any more. Then the project has to be loaded again.
    pub fn is_older_than_charts(&self) -> bool {
        let drawn = charts::drawn(&self.folder);
        let mut nodes = self.nodes.clone();
        for node in &mut nodes {
            if self.unsaved_steps.contains(&node.name) {
                set_save(node, drawn.contains(&node.name));
            }
        }
        merge::merged(&nodes, &self.code, |_| false) != self.merged
    }

    /// Makes a step run by itself, so that its result can be handed out.
    pub fn keep(&mut self, node: &str) {
        for found in self.nodes.iter_mut().filter(|found| found.name == node) {
            set_save(found, true);
        }
        self.merged = merge::merged(&self.nodes, &self.code, |_| false);
    }

    /// Leaves out every node that these do not need. What stays runs as if there was nothing
    /// else.
    pub(crate) fn only(&mut self, targets: &[String]) {
        let needed = self.needed(targets).into_iter().map(str::to_owned);
        let needed: BTreeSet<String> = needed.collect();
        self.nodes.retain(|node| needed.contains(&node.name));
        self.merged = merge::merged(&self.nodes, &self.code, |_| false);
    }

    /// Looks up the user's logins for the databases that this project needs.
    pub fn use_logins(&mut self, logins: &Logins) {
        let find = |(name, brand): (&String, &Brand)| {
            let found = logins
                .get(name)
                .and_then(|login| match login.brand == *brand {
                    true => Ok(login),
                    false => Err(Missing::Broken(format!(
                        "your `{name}` is {}, but this project needs {brand}. Give it another name in {FILE}, such as `{name}_{}`",
                        login.brand,
                        brand.word()
                    ))),
                });
            (name.clone(), found)
        };
        self.logins = self.connections.iter().map(find).collect();
    }

    /// The same, from a project that has looked them up already.
    pub(crate) fn use_logins_of(&mut self, other: &Self) {
        self.logins.clone_from(&other.logins);
    }

    /// The login for a connection, or what the user has to do first.
    pub fn login(&self, connection: &str) -> Result<&Login, String> {
        let command = command(&format!("connect {connection}"), &self.folder);
        match self.logins.get(connection) {
            Some(Ok(login)) => Ok(login),
            Some(Err(Missing::NoVariable(name))) => Err(format!("{name} is not set")),
            Some(Err(Missing::Broken(reason))) => Err(reason.clone()),
            Some(Err(Missing::NotSetUp)) | None => Err(format!(
                "the database `{connection}` is not set up on this computer; type `{command}`"
            )),
        }
    }

    /// Each connection that a step uses, if there is a login for it.
    pub fn used_logins(&self) -> impl Iterator<Item = (&str, &Login)> {
        let known = self.logins.iter();
        let known = known.filter_map(|(name, login)| Some((&name[..], login.as_ref().ok()?)));
        known.filter(|(name, _)| !self.steps_of(name).is_empty())
    }

    /// The databases whose steps cannot run yet, with those steps and why. Only
    /// for the steps that `targets` need. Without targets, for all.
    pub fn missing_logins(&self, targets: &[String]) -> Vec<(&str, Brand, Vec<&str>, &Missing)> {
        let needed = self.needed(targets);
        let missing = self.logins.iter().filter_map(|(name, login)| {
            let mut steps = self.steps_of(name);
            steps.retain(|step| needed.contains(step));
            let missing = login.as_ref().err().filter(|_| !steps.is_empty())?;
            Some((&name[..], self.connections[name], steps, missing))
        });
        missing.collect()
    }

    /// These nodes and all that come before them. Without targets, every node.
    pub fn needed(&self, targets: &[String]) -> BTreeSet<&str> {
        let is_target = |node: &Node| targets.is_empty() || targets.contains(&node.name);
        let mut needed = BTreeSet::new();
        // Inputs come before the nodes that read them.
        for node in self.nodes.iter().rev() {
            if is_target(node) || needed.contains(&node.name[..]) {
                needed.insert(&node.name[..]);
                needed.extend(node.inputs.iter().map(|input| &input.node[..]));
                needed.extend(node.after.iter().map(|after| &after.node[..]));
            }
        }
        needed
    }

    fn steps_of(&self, connection: &str) -> Vec<&str> {
        let is_there = |node: &&Node| matches!(&node.kind, Kind::Remote(remote) if remote.connection == connection);
        let steps = self.nodes.iter().filter(is_there);
        steps.map(|node| &node.name[..]).collect()
    }

    /// Which result an input carries, and its type.
    pub fn source(&self, input: &Input) -> (&str, &Type) {
        source(&self.outputs, input).expect("`load` has checked every input")
    }

    /// The path or address behind an input, if that is a data node.
    pub fn data_location(&self, input: &Input) -> Option<&str> {
        let node = self.nodes.iter().find(|node| node.name == input.node)?;
        match &node.kind {
            Kind::Data(location) => Some(location),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// The file as it was checked, with every line ending as `\n`. Run this and
    /// not the file, which may have changed since.
    pub text: String,
    /// What can make the result differ between two runs, such as `random()`.
    /// The result must then be saved and shared, not worked out twice.
    pub varies: Vec<String>,
    /// How often it reads each of its inputs.
    pub(crate) reads: BTreeMap<String, usize>,
    /// Whether its inputs cannot run inside it.
    pub(crate) needs_saved: bool,
    /// Whether it puts rows in order.
    pub(crate) has_order: bool,
    /// The inputs whose order can be the one of its result.
    pub(crate) passes_order: BTreeSet<String>,
    pub(crate) star: Option<sql::Star>,
}

/// The SQL of a step that runs in a database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCode {
    /// The file as it was checked, with every line ending as `\n`.
    pub text: String,
    pub read: database::Text,
}

/// A command to type, for the same project as now.
pub fn command(words: &str, folder: &Path) -> String {
    if folder == Path::new(".") {
        return format!("cakrawala {words}");
    }
    let folder = quoted(&folder.display().to_string());
    format!("cakrawala {words} {folder}")
}

/// One argument the way a shell takes it.
pub fn quoted(text: &str) -> String {
    let is_simple = |c: char| c.is_alphanumeric() || "_-./\\:~=".contains(c);
    match text.chars().all(is_simple) {
        true => text.to_owned(),
        false if cfg!(windows) => format!("\"{text}\""),
        false => format!("'{}'", text.replace('\'', r"'\''")),
    }
}

/// Other data for this run, by the name of the data node.
pub type Replaced = BTreeMap<String, Given>;

/// Data that comes from the user and not from the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Given {
    /// A file or folder that the user named.
    File(PathBuf),
    /// Where Cakrawala keeps what arrives through a pipe.
    Pipe(PathBuf),
}

impl Given {
    fn path(&self) -> &Path {
        match self {
            Self::File(path) | Self::Pipe(path) => path,
        }
    }
}

/// Returns the project, or every problem found in it.
pub fn load(folder: &Path) -> Result<Project, Vec<Problem>> {
    load_with(folder, &Replaced::new())
}

/// The same, but data files can be missing: see `Project::missing_data`. It is only for
/// looking at what the project file and the code say.
pub fn load_without_data(folder: &Path) -> Result<Project, Vec<Problem>> {
    let scout = Scout::without_data();
    load_from(folder, None, &Replaced::new(), Brand::read, scout)
}

/// The same, but with other data in the place of some data nodes.
pub fn load_with(folder: &Path, replaced: &Replaced) -> Result<Project, Vec<Problem>> {
    load_reading(folder, replaced, Brand::read)
}

/// The same, with something else than `Brand::read` for the SQL of databases.
/// Only for tests.
#[doc(hidden)]
pub fn load_reading(
    folder: &Path,
    replaced: &Replaced,
    reader: remote::Reader,
) -> Result<Project, Vec<Problem>> {
    load_from(folder, None, replaced, reader, Scout::default())
}

/// The same for an agent.
pub(crate) fn load_for(folder: &Path, scout: Scout) -> Result<Project, Vec<Problem>> {
    load_from(folder, None, &Replaced::new(), Brand::read, scout)
}

/// Only SQL can run inside other steps, so everything else keeps its result anyway.
fn set_save(node: &mut Node, to: bool) {
    if let Kind::Sql { save, .. } | Kind::Remote(Remote { save, .. }) = &mut node.kind {
        *save = to;
    }
}

/// Loads a branch: the steps from `folder`, and the data from the project.
pub(crate) fn load_branch(
    folder: &Path,
    project: &Path,
    scout: Scout,
) -> Result<Project, Vec<Problem>> {
    load_from(folder, Some(project), &Replaced::new(), Brand::read, scout)
}

/// What the project file calls the project, for a list of projects that nobody has opened yet.
/// Nothing if it cannot be read, or if it is not a plain file of a normal size inside the
/// project: a list is no reason to follow a stranger's link.
pub fn name(folder: &Path) -> Option<String> {
    const LONGEST: u64 = 1024 * 1024;
    if is_link_outside(folder, FILE, &Scout::default()) {
        return None;
    }
    let file = folder.join(FILE);
    // Before it is opened, because to open a pipe can take for ever.
    let found = std::fs::metadata(&file).ok()?;
    if !found.is_file() || found.len() > LONGEST {
        return None;
    }
    let text = std::fs::read_to_string(&file).ok()?;
    let file = text.parse::<toml_edit::DocumentMut>().ok()?;
    let name = file.get("project")?.get("name")?.as_str()?;
    Some(name.to_owned())
}

/// `project` is where the data is, if that is another folder.
fn load_from(
    folder: &Path,
    project: Option<&Path>,
    replaced: &Replaced,
    reader: remote::Reader,
    scout: Scout,
) -> Result<Project, Vec<Problem>> {
    if is_link_outside(folder, FILE, &scout) {
        let message = format!("this {LINK_OUTSIDE}");
        return Err(vec![Problem::new(FILE, None, message)]);
    }
    let text = std::fs::read_to_string(folder.join(FILE)).map_err(|error| {
        let folder = folder.display();
        vec![Problem::new(
            FILE,
            None,
            format!("could not read it in `{folder}`: {error}"),
        )]
    })?;
    let unsaved = BTreeMap::new();
    load_text(
        &text, folder, project, replaced, reader, scout, unsaved, false,
    )
}

/// The project with one more step at the end, whose code is only here. Its folder stays as it
/// is. `add` changes the text of the project file.
pub(crate) fn load_with_unsaved(
    folder: &Path,
    add: impl FnOnce(&str) -> Option<String>,
    path: &str,
    code: Unsaved,
) -> Result<Project, Vec<Problem>> {
    let read = |error: std::io::Error| vec![Problem::new(FILE, None, error.to_string())];
    let text = std::fs::read_to_string(folder.join(FILE)).map_err(read)?;
    let text =
        add(&text).ok_or_else(|| vec![Problem::new(FILE, None, "it cannot be read".to_owned())])?;
    let unsaved = BTreeMap::from([(path.to_owned(), code)]);
    let (nothing, scout) = (Replaced::new(), Scout::default());
    load_text(
        &text,
        folder,
        None,
        &nothing,
        Brand::read,
        scout,
        unsaved,
        false,
    )
}

/// What would be wrong with the project if this was in its project file. Nothing is written.
/// A mistake never hides one in a wire.
pub(crate) fn problems_with(folder: &Path, text: &str) -> Vec<Problem> {
    let scout = Scout::default();
    let loaded = load_text(
        text,
        folder,
        None,
        &Replaced::new(),
        Brand::read,
        scout,
        BTreeMap::new(),
        true,
    );
    loaded.err().unwrap_or_default()
}

#[expect(
    clippy::too_many_arguments,
    reason = "each says something else about the same load"
)]
fn load_text(
    text: &str,
    folder: &Path,
    project: Option<&Path>,
    replaced: &Replaced,
    reader: remote::Reader,
    scout: Scout,
    unsaved: BTreeMap<String, Unsaved>,
    wants_all: bool,
) -> Result<Project, Vec<Problem>> {
    let data_folder = project.unwrap_or(folder);
    let (mut manifest, mut problems) = manifest::parse(text);
    if problems.is_empty() {
        replace(&mut manifest.nodes, replaced, &mut problems);
    }
    // Before anything looks at them.
    let far = far_links(folder, data_folder, &manifest.nodes, replaced);
    if !far.is_empty() {
        return Err(far);
    }
    let (parser, duckdb_version) = sql::Parser::new()
        .and_then(|parser| parser.duckdb_version().map(|version| (parser, version)))
        .map_err(|error| {
            vec![Problem::new(
                FILE,
                None,
                format!("could not start DuckDB: {error}"),
            )]
        })?;

    check_names(&manifest.nodes, &parser, &mut problems);
    let mut code = BTreeMap::new();
    let mut remote_code = BTreeMap::new();
    let mut outputs = Outputs::new();
    // Nobody can tell whether these are files or folders.
    let mut missing = BTreeSet::new();
    let mut pythons: Vec<(&str, &Python)> = Vec::new();
    let stopped = |error: std::io::Error| vec![Problem::new(FILE, None, error.to_string())];
    for node in &manifest.nodes {
        // Each of them can need a look through a whole folder.
        scout.go_on().map_err(stopped)?;
        if project.is_some()
            && let Some(message) = refused_name(folder, node)
        {
            problems.push(Problem::new(FILE, node.line, message));
            continue;
        }
        let single = |kind| BTreeMap::from([(OUTPUT.to_owned(), kind)]);
        let (gives, path) = match &node.kind {
            Kind::Data(location) => {
                let given = replaced.get(&node.name);
                if scout.lets_data_miss() && !data_folder.join(location).exists() {
                    missing.insert(node.name.clone());
                }
                let kind = check_data(data_folder, node, location, given, &scout, &mut problems);
                (single(kind), None)
            }
            Kind::Command(command) => {
                check_command_files(folder, node, command, &mut problems);
                if let Some(python) = &command.python {
                    if !unsaved.contains_key(&python.code) {
                        check_code_file(folder, node, &python.code, &scout, &mut problems);
                    }
                    pythons.push((&node.name[..], python));
                }
                (command.outputs(), None)
            }
            Kind::Remote(remote) => {
                let path = &remote.path;
                // Without a brand, the connection has a mistake of its own.
                if let Some(text) = check_code_file(folder, node, path, &scout, &mut problems)
                    && let Some(brand) = manifest.connections.get(&remote.connection)
                    && let Some(checked) =
                        remote::check_sql(node, path, *brand, text, reader, &mut problems)
                {
                    remote_code.insert(node.name.clone(), checked);
                }
                let kind = match remote.choice {
                    true => Type::Choice,
                    false => Type::Table,
                };
                (single(kind), None)
            }
            Kind::Sql { path, choice, .. } => (
                single(match choice {
                    true => Type::Choice,
                    false => Type::Table,
                }),
                Some(path),
            ),
        };
        outputs.insert(node.name.clone(), gives);
        let Some(path) = path else {
            continue;
        };
        let text = match unsaved.get(path) {
            Some(code) => Some(code.text.clone()),
            None => check_code_file(folder, node, path, &scout, &mut problems),
        };
        let Some(text) = text else {
            continue;
        };
        if let Some(checked) = check_sql(node, path, text, &parser, &mut problems) {
            code.insert(node.name.clone(), checked);
        }
    }

    scout.go_on().map_err(stopped)?;
    check_packages(folder, &pythons, &scout, &mut problems);
    if project.is_some() {
        complete(&mut manifest.nodes, data_folder, &mut problems);
    }
    // A broken node would only cause misleading follow-up errors here. Whoever compares two
    // texts needs them, because each counts in both.
    if problems.is_empty() || wants_all {
        check_wires(&manifest.nodes, &outputs, &missing, &mut problems);
    }
    if !problems.is_empty() {
        problems.sort();
        return Err(problems);
    }
    let (mut nodes, depth) = in_run_order(manifest.nodes).map_err(|problem| vec![problem])?;
    let conditions = Conditions::new(&nodes);
    let mut problems = conditions.problems(&nodes);
    problems.extend(remote::check_repeats(&nodes, &remote_code, &conditions));
    if problems.is_empty() {
        problems.extend(remote::check_names(&nodes, &remote_code));
    }
    if !problems.is_empty() {
        problems.sort();
        return Err(problems);
    }
    let mut warnings = warnings(&nodes, &code, &outputs);
    let is_choice = |node: &str| outputs[node].get(OUTPUT) == Some(&Type::Choice);
    warnings.extend(remote::warnings(&nodes, &remote_code, is_choice));
    warnings.extend(manifest.warnings);
    let is_unsaved = |node: &&Node| {
        matches!(
            node.kind,
            Kind::Sql { save: false, .. } | Kind::Remote(Remote { save: false, .. })
        )
    };
    let unsaved_steps = nodes.iter().filter(is_unsaved);
    let unsaved_steps = unsaved_steps.map(|node| node.name.clone()).collect();
    // Inside another step, one has no result that a chart could show.
    let drawn = charts::drawn(folder);
    for node in nodes.iter_mut().filter(|node| drawn.contains(&node.name)) {
        set_save(node, true);
    }
    Ok(Project {
        folder: folder.to_owned(),
        data_folder: data_folder.to_owned(),
        name: manifest.name,
        warnings,
        merged: merge::merged(&nodes, &code, |_| false),
        unsaved_steps,
        nodes,
        depth,
        code,
        connections: manifest.connections,
        logins: BTreeMap::new(),
        remote_code,
        duckdb_version,
        outputs,
        given: replaced.keys().cloned().collect(),
        piped: replaced
            .iter()
            .filter(|(_, given)| matches!(given, Given::Pipe(_)))
            .map(|(node, _)| node.clone())
            .collect(),
        conditions,
        scout,
        unsaved,
    })
}

/// The files and folders on this computer that a project names, as far as its project file
/// can be read. They do not have to be there, and nothing in them is looked at.
pub fn files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = [FILE, PROJECT_FILE, LOCK_FILE]
        .map(|name| folder.join(name))
        .into();
    if is_link_outside(folder, FILE, &Scout::default()) {
        return files;
    }
    let Ok(text) = std::fs::read_to_string(folder.join(FILE)) else {
        return files;
    };
    let nodes = manifest::parse(&text).0.nodes;
    files.extend(
        nodes
            .iter()
            .flat_map(named_by)
            .map(|path| folder.join(path)),
    );
    files.sort();
    files.dedup();
    files
}

/// The files and folders on this computer that a node names.
pub(crate) fn named_by(node: &Node) -> Vec<String> {
    let mut named: Vec<String> = Vec::new();
    match &node.kind {
        Kind::Data(location) => named.push(location.clone()),
        Kind::Sql { path, .. } => named.push(path.clone()),
        Kind::Remote(remote) => named.push(remote.path.clone()),
        Kind::Command(command) => {
            named.extend(command.python.iter().map(|python| python.code.clone()));
            named.extend(command.uses.iter().cloned());
            // Nobody can tell which words are files. The others are just never there.
            let words = recipe::words(command).map(|word| files::with_slashes(&word));
            named.extend(words.filter(|word| files::inside(word).is_ok()));
        }
    }
    // Windows would ask the other computer.
    named.retain(|path| !recipe::is_remote(path) && !is_on_another_computer(path));
    named
}

/// Each file that is a link to another computer. The folder with our results counts too, and
/// what we would read in there without a question.
fn far_links(
    folder: &Path,
    data_folder: &Path,
    nodes: &[Node],
    replaced: &Replaced,
) -> Vec<Problem> {
    let own = FOR_PYTHON.iter().chain([&ROOT]);
    let own = own.map(|name| (folder, None, (*name).to_owned()));
    // What the user names with `--in` is not the project's.
    let nodes = nodes
        .iter()
        .filter(|node| !replaced.contains_key(&node.name));
    let named = nodes.flat_map(|node| {
        let folder = match node.kind {
            Kind::Data(_) => data_folder,
            _ => folder,
        };
        named_by(node)
            .into_iter()
            .map(move |path| (folder, Some(node.line), path))
    });
    let mut problems: Vec<Problem> = own
        .chain(named)
        .filter(|(folder, _, path)| far::is_link(folder, Path::new(path)))
        .map(|(_, line, path)| Problem::new(FILE, line, format!("`{path}` {}", far::LINK)))
        .collect();
    // Only then can anyone look into the folder.
    if cfg!(windows) && problems.is_empty() {
        // A branch has one of its own.
        let of_the_branch = (folder != data_folder).then_some(folder);
        for around in [Some(data_folder), of_the_branch].into_iter().flatten() {
            problems.extend(far::links_in(&around.join(ROOT)).into_iter().map(|link| {
                let name = link.strip_prefix(around).unwrap_or(&link);
                let name = name.display().to_string().replace('\\', "/");
                let why = "is a link, but Cakrawala keeps its own files there. Delete the link";
                Problem::new(FILE, None, format!("`{name}` {why}"))
            }));
        }
    }
    problems
}

/// What the project file says about one data node. Works even if the data is
/// not there.
pub fn location(folder: &Path, node: &str) -> Option<String> {
    if is_link_outside(folder, FILE, &Scout::default()) {
        return None;
    }
    let text = std::fs::read_to_string(folder.join(FILE)).ok()?;
    let mut nodes = manifest::parse(&text).0.nodes.into_iter();
    match nodes.find(|found| found.name == node)?.kind {
        Kind::Data(location) => Some(location),
        _ => None,
    }
}

/// The end of a sentence about such a path.
pub(crate) const FAR: &str = "is on another computer, which is not supported";

/// Windows contacts another computer as soon as anyone looks at such a path. It
/// takes `\` for `/` too.
pub fn is_on_another_computer(location: &str) -> bool {
    location.replace('\\', "/").starts_with("//")
}

fn replace(nodes: &mut [Node], replaced: &Replaced, problems: &mut Vec<Problem>) {
    for (name, path) in replaced {
        let mut data = nodes.iter_mut().filter_map(|node| match &mut node.kind {
            Kind::Data(location) => Some((&node.name, location)),
            _ => None,
        });
        let changed = match data.find(|(node, _)| *node == name) {
            None => {
                let data = nodes
                    .iter()
                    .filter(|node| matches!(node.kind, Kind::Data(_)));
                let names: Vec<String> = data.map(|node| format!("`{}`", node.name)).collect();
                Err(match &names[..] {
                    [] => "this project has no data nodes".to_owned(),
                    names => format!("there is no such data node; there is {}", names.join(", ")),
                })
            }
            Some((_, location)) => as_location(path.path()).map(|path| *location = path),
        };
        if let Err(message) = changed {
            problems.push(Problem::new(&format!("--in {name}"), None, message));
        }
    }
}

/// A path as it would be written in the project file. It is complete, because
/// it does not start in the project folder.
fn as_location(path: &Path) -> Result<String, String> {
    let shown = path.display();
    let full = std::path::absolute(path).map_err(|error| format!("`{shown}`: {error}"))?;
    if !full.exists() {
        return Err(format!("there is no file or folder `{shown}`"));
    }
    as_text(&full)
}

fn as_text(path: &Path) -> Result<String, String> {
    let text = path
        .to_str()
        .ok_or_else(|| format!("the name of `{}` is not valid text", path.display()))?;
    Ok(match cfg!(windows) {
        true => text.replace('\\', "/"),
        false => text.to_owned(),
    })
}

/// Makes the locations of local data complete, because they do not start in the
/// folder with the steps.
fn complete(nodes: &mut [Node], data_folder: &Path, problems: &mut Vec<Problem>) {
    for node in nodes {
        let Kind::Data(location) = &mut node.kind else {
            continue;
        };
        match complete_location(data_folder, location) {
            Ok(full) => *location = full,
            Err(message) => problems.push(Problem::new(FILE, node.line, message)),
        }
    }
}

/// Where the data of a data node is, whichever folder the steps are in.
pub fn complete_location(data_folder: &Path, location: &str) -> Result<String, String> {
    if recipe::is_remote(location) {
        return Ok(location.to_owned());
    }
    let full = std::path::absolute(data_folder.join(location));
    as_text(&full.map_err(|error| error.to_string())?)
}

/// What is wrong with the names of the files that a step of a branch reads.
fn refused_name(folder: &Path, node: &Node) -> Option<String> {
    let names = match &node.kind {
        Kind::Data(_) => Vec::new(),
        Kind::Sql { path, .. } => vec![path.clone()],
        Kind::Remote(remote) => vec![remote.path.clone()],
        Kind::Command(command) => {
            let program = command.run.first();
            let program = program.filter(|name| name.contains(['/', '\\']));
            let named = recipe::named_files(folder, command);
            let named = named.map(|name| files::with_slashes(&name));
            named.chain(program.cloned()).collect()
        }
    };
    let mut wrong = names
        .into_iter()
        .filter_map(|name| files::inside(&name).err());
    wrong
        .next()
        .map(|reason| format!("node `{}`: {reason}", node.name))
}

fn check_names(nodes: &[Node], parser: &sql::Parser, problems: &mut Vec<Problem>) {
    let reserved = parser.reserved_words().unwrap_or_default();
    for node in nodes {
        let language = if reserved.contains(&node.name) {
            "SQL"
        } else if PYTHON_WORDS.contains(&node.name.as_str()) {
            "Python"
        } else {
            continue;
        };
        problems.push(Problem::new(
            FILE,
            node.line,
            format!(
                "`{}` cannot be a node name: {language} reserves the word",
                node.name
            ),
        ));
    }
    for node in nodes {
        let Kind::Command(Command {
            python: Some(_),
            settings,
            gives,
            ..
        }) = &node.kind
        else {
            continue;
        };
        let sources = node.sources();
        let inputs = sources.keys().copied();
        let others = settings.keys().chain(gives.keys());
        for name in inputs.chain(others.map(String::as_str)) {
            // The names of nodes are checked above.
            let is_node = nodes.iter().any(|node| node.name == *name);
            if PYTHON_WORDS.contains(&name) && !is_node {
                problems.push(Problem::new(
                    FILE,
                    node.line,
                    format!(
                        "node `{}` cannot use the name `{name}`: Python reserves the word",
                        node.name
                    ),
                ));
            }
        }
    }
    // An input can have a name of its own, and SQL uses that as a table.
    for node in nodes
        .iter()
        .filter(|node| matches!(node.kind, Kind::Sql { .. } | Kind::Remote(_)))
    {
        let mut reported = HashSet::new();
        for input in &node.inputs {
            if input.name != input.node
                && reserved.contains(&input.name)
                && reported.insert(&input.name)
            {
                problems.push(Problem::new(
                    FILE,
                    input.line,
                    format!(
                        "`{}` cannot be an input of a SQL node: SQL reserves the word",
                        input.name
                    ),
                ));
            }
        }
    }
}

/// Returns what the data is, as far as that is clear.
fn check_data(
    folder: &Path,
    node: &Node,
    location: &str,
    given: Option<&Given>,
    scout: &Scout,
    problems: &mut Vec<Problem>,
) -> Type {
    let is_given = given.is_some();
    let is_piped = matches!(given, Some(Given::Pipe(_)));
    let name = &node.name;
    let kind = Type::File(recipe::format_of(location));
    let mut report = |message: String| {
        let message = format!("node `{name}`: {message}");
        problems.push(Problem::new(FILE, node.line, message));
    };

    if let Some((scheme, _)) = location.split_once("://") {
        if !REMOTE_SCHEMES.contains(&scheme) {
            report(format!("`{scheme}://` addresses are not supported"));
        } else if !kind.is_table() {
            report(format!(
                "`{location}` must be a `.csv` or `.parquet` file; download anything else with a `run` step"
            ));
        }
        return kind;
    }
    if !is_given && is_on_another_computer(location) {
        report(format!("`{location}` {FAR}"));
        return kind;
    }
    let path = folder.join(location);
    if !is_given && location.contains(['*', '?', '[']) {
        report("file patterns are not supported yet; use the whole folder".to_owned());
    } else if !is_given && location.contains('\\') {
        report(format!("write `{location}` with `/` instead of `\\`"));
    } else if !scout.may_look(&path, folder).unwrap_or(false)
        || scout.lets_data_miss() && !path.exists()
    {
        // The user is asked first, also if nothing is there. Everything but a table can
        // be a folder.
        return match kind.is_table() {
            true => kind,
            false => Type::Folder,
        };
    } else if path.is_dir() {
        // Its own results would then count as changed data.
        let contains_project = match (path.canonicalize(), folder.canonicalize()) {
            (Ok(path), Ok(project)) => project.starts_with(path),
            _ => false,
        };
        if contains_project {
            report(format!("`{location}` contains the project itself"));
        } else if leads_to_ours(folder, &path, scout) {
            report(in_ours(location));
        }
        return Type::Folder;
    } else if !path.is_file() {
        report(format!("there is no file or folder `{location}`"));
    } else if !is_piped && leads_to_ours(folder, &path, scout) {
        report(in_ours(location));
    }
    kind
}

/// Also if only a link in a folder does. What cannot be read is a mistake of
/// another kind, which the step reports.
fn leads_to_ours(project: &Path, path: &Path, scout: &Scout) -> bool {
    let links = scout.links(path).unwrap_or_default();
    let links = links.iter().take_while(|_| scout.go_on().is_ok());
    let mut all = links.map(PathBuf::as_path).chain([path]);
    all.any(|path| store::is_ours(project, path).unwrap_or(false))
}

/// What is wrong with such data.
pub(crate) fn in_ours(location: &str) -> String {
    let shown = visible(location);
    format!(
        "`{shown}` leads into `{ROOT}`, where Cakrawala keeps what it saved: use the step that made it as an input"
    )
}

fn check_command_files(folder: &Path, node: &Node, command: &Command, problems: &mut Vec<Problem>) {
    let name = &node.name;
    // Without a `/` it is a program that is installed on the computer.
    let program = command.run.first();
    let program = program.filter(|program| program.contains(['/', '\\']));
    for path in program.into_iter().chain(&command.uses) {
        let message = if is_outside(path) {
            format!("node `{name}`: `{path}` must be a path inside the project, written with `/`")
        } else if path.split('/').all(|part| part.is_empty() || part == ".") {
            format!("node `{name}`: `uses` cannot be the whole project")
        } else if !folder.join(path).exists() {
            format!("node `{name}`: there is no file or folder `{path}`")
        } else {
            continue;
        };
        problems.push(Problem::new(FILE, node.line, message));
    }
}

fn is_outside(path: &str) -> bool {
    path.starts_with('/') || path.contains(['\\', ':']) || path.split('/').any(|part| part == "..")
}

const LINK_OUTSIDE: &str =
    "is a link to a file outside the project; copy the file into the project";

/// The files that say what a project does are read before the user has agreed to
/// anything, so they have to be in the project.
fn is_link_outside(folder: &Path, path: &str, scout: &Scout) -> bool {
    if far::is_link(folder, Path::new(path)) {
        return true;
    }
    let places = scout.outside(&folder.join(path), folder);
    places.is_ok_and(|places| !places.is_empty())
}

/// Code has to live inside the project, so that a copy of the folder still works.
fn check_code_file(
    folder: &Path,
    node: &Node,
    path: &str,
    scout: &Scout,
    problems: &mut Vec<Problem>,
) -> Option<String> {
    let name = &node.name;
    let message = if is_outside(path) {
        format!("node `{name}`: `{path}` must be a path inside the project, written with `/`")
    } else if is_link_outside(folder, path, scout) {
        format!("node `{name}`: `{path}` {LINK_OUTSIDE}")
    } else {
        match std::fs::read_to_string(folder.join(path)) {
            Ok(code) => return Some(code.replace("\r\n", "\n")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                format!("node `{name}`: there is no file `{path}`")
            }
            Err(error) => format!("node `{name}`: could not read `{path}`: {error}"),
        }
    };
    problems.push(Problem::new(FILE, node.line, message));
    None
}

/// Such as "`chart` and `forecast`", or the first ones and how many more there are.
fn steps_in_words(steps: &[(&str, &Python)]) -> String {
    const MOST: usize = 3;
    let mut names: Vec<String> = steps.iter().map(|(name, _)| format!("`{name}`")).collect();
    names.sort();
    match names.len().saturating_sub(MOST) {
        0 => {}
        more => {
            names.truncate(MOST);
            let end = if more == 1 { "" } else { "s" };
            names.push(format!("{more} more step{end}"));
        }
    }
    let last = names.pop().unwrap_or_default();
    match names.is_empty() {
        true => last,
        false => format!("{} and {last}", names.join(", ")),
    }
}

/// What is in a file. Nothing if it does not exist, and otherwise why it cannot be read.
fn text_of(path: &Path) -> Result<Option<String>, String> {
    let found = match std::fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        found => found.map_err(|error| error.to_string())?,
    };
    // Opening something else could wait for ever.
    if !found.is_file() {
        return Err("it is not a file".to_owned());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Some(text)),
        Err(_) => Err("it is not UTF-8 text".to_owned()),
    }
}

/// What lists the packages, or nothing if it is not there. Also before the user agreed to
/// anything.
pub(crate) fn listed_packages(folder: &Path) -> Result<String, String> {
    if is_link_outside(folder, PROJECT_FILE, &Scout::default()) {
        return Err(format!("`{PROJECT_FILE}` {LINK_OUTSIDE}"));
    }
    let text = text_of(&folder.join(PROJECT_FILE));
    let text = text.map_err(|why| format!("`{PROJECT_FILE}` cannot be read: {why}"))?;
    Ok(text.unwrap_or_default())
}

/// Whether the packages of the Python steps are written down. A file that is missing is
/// one problem, however many steps need it.
fn check_packages(
    folder: &Path,
    pythons: &[(&str, &Python)],
    scout: &Scout,
    problems: &mut Vec<Problem>,
) {
    let mut report = |file: &str, message: String| {
        problems.push(Problem::new(file, None, message));
    };
    if pythons.is_empty() {
        return;
    }
    if is_link_outside(folder, PROJECT_FILE, scout) {
        report(PROJECT_FILE, format!("this {LINK_OUTSIDE}"));
        return;
    }
    let missing = |what: &str, run: &str| {
        let steps = steps_in_words(pythons);
        format!("is missing. It {what} for {steps}: run {run}")
    };
    let text = match text_of(&folder.join(PROJECT_FILE)) {
        Ok(Some(text)) => text,
        Ok(None) => {
            let run = "`uv init --bare` and then for example `uv add polars`";
            report(PROJECT_FILE, missing("lists the packages", run));
            return;
        }
        Err(why) => {
            report(PROJECT_FILE, format!("cannot be read: {why}"));
            return;
        }
    };
    match text_of(&folder.join(LOCK_FILE)) {
        Ok(Some(_)) => {}
        Ok(None) => {
            let message = missing("has the exact package versions", "`uv lock`");
            report(LOCK_FILE, message);
        }
        Err(why) => report(LOCK_FILE, format!("cannot be read: {why}")),
    }
    let found = text.parse::<toml_edit::DocumentMut>();
    for (name, python) in pythons {
        let Some(group) = &python.packages else {
            continue;
        };
        // A file with mistakes in it is reported by uv.
        let known = found.as_ref().map_or(true, |found| {
            let groups = found.get("dependency-groups");
            let groups = groups.and_then(|groups| groups.as_table_like());
            groups.is_some_and(|groups| groups.iter().any(|(name, _)| same_group(name, group)))
        });
        if !known {
            report(
                PROJECT_FILE,
                format!(
                    "node `{name}` asks for the packages `{group}`, but `[dependency-groups]` has no `{group}`"
                ),
            );
        }
    }
}

/// Every table in the SQL must be an input. The other way round, there is only a warning.
fn check_sql(
    node: &Node,
    path: &str,
    code: String,
    parser: &sql::Parser,
    problems: &mut Vec<Problem>,
) -> Option<Code> {
    let line = |offset: Option<usize>| offset.map(|offset| line_at(&code, offset));
    let reads = match parser.reads(&code) {
        Ok(reads) => reads,
        Err(error) => {
            problems.push(Problem::new(path, line(error.offset), error.message));
            return None;
        }
    };
    for function in &reads.unsafe_functions {
        problems.push(Problem::new(
            path,
            line(function.offset),
            format!(
                "`{}` can read data that the graph does not show: add a `data` node and use it as an input",
                function.name
            ),
        ));
    }

    for way in &reads.refused {
        let instead = match &way.name[..] {
            "SHOW" => "use `DESCRIBE` for the columns of a table",
            _ => "its answer differs between computers",
        };
        let message = format!("`{}` cannot be used in a node: {instead}", way.name);
        problems.push(Problem::new(path, line(way.offset), message));
    }

    let declared: HashSet<&str> = node
        .inputs
        .iter()
        .map(|input| input.name.as_str())
        .collect();
    let mut used = BTreeMap::new();
    let mut unknown = Vec::new();
    for table in &reads.tables {
        let times = used.entry(table.name.clone()).or_insert(0);
        *times += 1;
        if *times == 1 && !declared.contains(table.name.as_str()) {
            unknown.push(table);
        }
    }
    for table in unknown {
        let unread = declared.iter().filter(|name| !used.contains_key(**name));
        let meant = similar(&table.name, unread.copied());
        let message = match meant {
            Some(_) => format!(
                "reads `{}`, which is not an input of `{}`.",
                table.name, node.name
            ),
            None => format!(
                "reads `{}`, which is not in the inputs of node `{}` ({FILE}:{})",
                table.name, node.name, node.line
            ),
        };
        problems.push(Problem {
            meant: meant.map(str::to_owned),
            ..Problem::new(path, line(table.offset), message)
        });
    }
    Some(Code {
        varies: reads.varies.into_iter().map(|place| place.name).collect(),
        reads: used,
        needs_saved: reads.needs_saved,
        has_order: reads.has_order,
        passes_order: reads.passes_order,
        star: reads.star,
        text: code,
    })
}

/// What runs, but probably not as somebody meant it.
///
/// An input that the SQL never reads can be forgotten, or somebody has just connected it.
///
/// Nobody can see which columns a Python function uses. So a step that hands it
/// every column of a data file makes DuckDB read and save all of them.
fn warnings(nodes: &[Node], code: &BTreeMap<String, Code>, outputs: &Outputs) -> Vec<Problem> {
    let mut has_every_column = HashSet::new();
    let mut warnings = Vec::new();
    for node in nodes {
        let path = match &node.kind {
            Kind::Data(_) => {
                if outputs[&node.name].values().any(Type::is_table) {
                    has_every_column.insert(&node.name);
                }
                continue;
            }
            Kind::Sql { path, .. } => path,
            Kind::Command(_) | Kind::Remote(_) => continue,
        };
        let code = &code[&node.name];
        // One with several sources is there once for each.
        let mut unread: Vec<&Input> = node.inputs.iter().collect();
        unread.retain(|input| !code.reads.contains_key(&input.name));
        unread.dedup_by_key(|input| &input.name);
        warnings.extend(unread.into_iter().map(|input| {
            let (name, input, line) = (&node.name, &input.name, input.line);
            let message =
                format!("warning: `{name}` gets `{input}`, but {path} does not use it yet");
            Problem::new(FILE, line, message)
        }));
        let Some(star) = &code.star else { continue };
        let hands_on = |input: &Input| {
            star.tables.contains(&input.name) && has_every_column.contains(&input.node)
        };
        if !node.inputs.iter().any(hands_on) {
            continue;
        }
        has_every_column.insert(&node.name);

        let reads_it = |reader: &&Node| {
            matches!(&reader.kind, Kind::Command(command) if command.python.is_some())
                && reader.inputs.iter().any(|input| input.node == node.name)
        };
        let readers: Vec<String> = nodes
            .iter()
            .filter(reads_it)
            .map(|reader| format!("`{}`", reader.name))
            .collect();
        let readers = match &readers[..] {
            [] => continue,
            [one] => format!("step {one}"),
            many => format!("steps {}", many.join(" and ")),
        };
        warnings.push(Problem::new(
            path,
            star.offset.map(|offset| line_at(&code.text, offset)),
            format!(
                "warning: `SELECT *` gives every column to the Python {readers};\nname the ones it uses, and the rest is left out"
            ),
        ));
    }
    warnings
}

/// Every wire needs a node at its other end, and a result of the right type.
fn check_wires(
    nodes: &[Node],
    outputs: &Outputs,
    missing: &BTreeSet<String>,
    problems: &mut Vec<Problem>,
) {
    for node in nodes {
        for after in &node.after {
            let what = match outputs.get(&after.node) {
                None => "no node has that name",
                Some(gives)
                    if after.answer.is_some() && gives.get(OUTPUT) != Some(&Type::Choice) =>
                {
                    "that is not a choice; one has `gives = \"choice\"`"
                }
                Some(_) => continue,
            };
            let answer = after
                .answer
                .map_or(String::new(), |answer| format!(".{answer}"));
            problems.push(Problem::new(
                FILE,
                after.line,
                format!(
                    "node `{}` waits for `{}{answer}`, but {what}",
                    node.name, after.node
                ),
            ));
        }
        for input in &node.inputs {
            let is_missing = |input: &Input| missing.contains(&input.node);
            let checked = source(outputs, input).and_then(|(_, kind)| match is_missing(input) {
                true => Ok(()),
                false => check_type(nodes, node, input, kind),
            });
            if let Err(message) = checked {
                let is_table =
                    matches!(node.kind, Kind::Remote(_)) && !outputs.contains_key(&input.node);
                let hint = match is_table {
                    true => "; tables of the database do not have to be listed",
                    false => "",
                };
                let message = format!("node `{}` {message}{hint}", node.name);
                problems.push(Problem::new(FILE, input.line, message));
                continue;
            }
            // Whoever reads it has to know what to expect.
            let kind = |input| source(outputs, input).map(|(_, kind)| kind);
            let first = node.inputs.iter().find(|first| first.name == input.name);
            if let (Some(Ok(first_kind)), Ok(own_kind)) = (first.map(kind), kind(input))
                && first_kind != own_kind
                && !node.inputs.iter().any(is_missing)
                && !(first_kind.is_table() && own_kind.is_table())
            {
                problems.push(Problem::new(
                    FILE,
                    input.line,
                    format!(
                        "input `{}` of node `{}` can be {} or {}: every source has to give the same",
                        input.name,
                        node.name,
                        first_kind.describe(),
                        own_kind.describe()
                    ),
                ));
            }
        }
    }
}

fn source<'a>(outputs: &'a Outputs, input: &Input) -> Result<(&'a str, &'a Type), String> {
    let node = &input.node;
    let gives = outputs
        .get(node)
        .ok_or_else(|| format!("needs `{node}`, but no node has that name"))?;
    if gives.get(OUTPUT) == Some(&Type::Choice) {
        return Err(format!(
            "cannot read `{node}`, because that is a choice: write `after = [\"{node}.yes\"]` or `after = [\"{node}.no\"]`"
        ));
    }
    let choices = || {
        let choices: Vec<String> = gives
            .keys()
            .map(|output| format!("`{node}.{output}`"))
            .collect();
        choices.join(" or ")
    };
    let found = match &input.output {
        Some(output) => gives.get_key_value(output).ok_or_else(|| {
            format!(
                "needs `{node}.{output}`, which does not exist: write {}",
                choices()
            )
        }),
        None if gives.len() > 1 => Err(format!(
            "needs one result of `{node}`, which gives several: write {}",
            choices()
        )),
        None => gives
            .iter()
            .next()
            .ok_or_else(|| format!("needs `{node}`, which gives nothing")),
    };
    found.map(|(output, kind)| (&output[..], kind))
}

fn check_type(nodes: &[Node], node: &Node, input: &Input, kind: &Type) -> Result<(), String> {
    let name = &input.name;
    let what = kind.describe();
    match &node.kind {
        Kind::Data(_) => Ok(()),
        Kind::Remote(remote) => {
            let from = nodes.iter().find(|from| from.name == input.node);
            from.map_or(Ok(()), |from| remote::check_input(remote, from))
        }
        Kind::Sql { .. } if kind.is_table() => Ok(()),
        Kind::Sql { .. } => Err(format!("reads `{name}` as a table, but it is {what}")),
        Kind::Command(command) => {
            let is_remote = nodes.iter().any(|source| {
                source.name == input.node
                    && matches!(&source.kind, Kind::Data(location) if recipe::is_remote(location))
            });
            // DuckDB fetches tables for Python, because it writes them out anyway.
            if is_remote && !(command.python.is_some() && kind.is_table()) {
                return Err(format!(
                    "cannot read the web address of `{name}`; download it with a `run` step first"
                ));
            }
            if command.for_each.as_ref() == Some(name) {
                if *kind != Type::Folder {
                    return Err(format!(
                        "runs for each file in `{name}`, so that must be a folder, but it is {what}"
                    ));
                }
            } else if *kind == Type::Folder && !command.is_mentioned(name) {
                return Err(format!(
                    "takes the folder `{name}`, so `run` must mention `{{{name}}}`"
                ));
            }
            let asked = command.mentions().filter(|mention| mention.name == name);
            for format in asked.filter_map(|mention| mention.format) {
                if !kind.is_table() {
                    return Err(format!(
                        "asks for `{{{name}.{format}}}`, but `{name}` is {what} and not a table"
                    ));
                }
                if !TABLE_FORMATS.contains(&format) {
                    return Err(format!(
                        "asks for `{{{name}.{format}}}`: a table can be `csv` or `parquet`"
                    ));
                }
            }
            Ok(())
        }
    }
}

/// The nodes sorted so that inputs come first, and the length of the longest chain.
fn in_run_order(nodes: Vec<Node>) -> Result<(Vec<Node>, usize), Problem> {
    let edges: graph::Edges<'_> = nodes
        .iter()
        .map(|node| {
            let inputs = node
                .inputs
                .iter()
                .map(|input| input.node.as_str())
                .chain(node.after.iter().map(|after| after.node.as_str()))
                .collect();
            (node.name.as_str(), inputs)
        })
        .collect();
    let order = graph::order(&edges).map_err(|cycle| {
        let first = cycle.first().copied().unwrap_or_default();
        let line = nodes
            .iter()
            .find(|node| node.name == first)
            .map(|node| node.line);
        let path = [cycle.join(" -> "), first.to_owned()].join(" -> ");
        Problem::new(
            FILE,
            line,
            format!("these nodes wait for each other: {path}"),
        )
    })?;
    let depth = graph::depth(&edges, &order);
    let positions: HashMap<String, usize> = order
        .iter()
        .enumerate()
        .map(|(i, name)| ((*name).to_owned(), i))
        .collect();

    let mut nodes = nodes;
    nodes.sort_by_key(|node| positions.get(&node.name).copied());
    Ok((nodes, depth))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_a_project_are_known_also_with_mistakes() {
        let folder = tempfile::tempdir().expect("folder");
        let text = "[project]\nname = \"p\"\nformat = 1\n\
            [nodes.a]\ndata = \"data/a.csv\"\n\
            [nodes.web]\ndata = \"https://example.com/b.csv\"\n\
            [nodes.far]\ndata = \"//server/c.csv\"\n\
            [nodes.q]\ncode = \"nodes/q.sql\"\ninputs = [\"nobody\"]\n\
            [nodes.p]\ncode = \"nodes/p.py\"\nuses = [\"lib\"]\ngives = \"value\"\n\
            [nodes.s]\nrun = [\"bash\", \"s.sh\", \"../x\", \"{a}\"]\ninputs = [\"a\"]\ngives = \"csv\"\n";
        std::fs::write(folder.path().join(FILE), text).expect("write");
        assert!(load(folder.path()).is_err());
        let files = files(folder.path());
        let names = files.iter().map(|file| {
            let name = file.strip_prefix(folder.path()).expect("inside");
            name.to_str().expect("text").replace('\\', "/")
        });
        let names: Vec<String> = names.filter(|name| !name.contains('{')).collect();
        let known = [
            "bash",
            FILE,
            "data/a.csv",
            "lib",
            "nodes/p.py",
            "nodes/q.sql",
            PROJECT_FILE,
            "s.sh",
            LOCK_FILE,
        ];
        assert_eq!(names, known);
    }

    #[test]
    fn a_command_can_be_typed_as_shown() {
        for (folder, expected) in [
            (".", "cakrawala log x"),
            ("../a-b/c_1.2", "cakrawala log x ../a-b/c_1.2"),
            ("My Project", "cakrawala log x 'My Project'"),
            ("it's", r"cakrawala log x 'it'\''s'"),
            ("$HOME", "cakrawala log x '$HOME'"),
        ] {
            assert_eq!(command("log x", Path::new(folder)), expected);
        }
    }
}
