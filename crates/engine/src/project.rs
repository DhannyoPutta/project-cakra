//! Loads a project folder and checks that its parts agree with each other.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::graph;
use crate::manifest::{self, FILE};
use crate::problem::{Problem, line_at};
use crate::sql;

pub use crate::manifest::{Input, Kind, Node};

/// Python's reserved words that are also valid node names.
const PYTHON_WORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];

const REMOTE_SCHEMES: &[&str] = &["http", "https", "s3"];
const DATA_EXTENSIONS: &[&str] = &["csv", "parquet"];

/// A project with no known problems.
#[derive(Debug)]
pub struct Project {
    pub folder: PathBuf,
    pub name: String,
    /// In run order: every node comes after its inputs.
    pub nodes: Vec<Node>,
    /// The number of nodes on the longest chain.
    pub depth: usize,
}

/// Returns the project, or every problem found in it.
pub fn load(folder: &Path) -> Result<Project, Vec<Problem>> {
    let text = std::fs::read_to_string(folder.join(FILE)).map_err(|error| {
        let folder = folder.display();
        vec![Problem::new(
            FILE,
            None,
            format!("could not read it in `{folder}`: {error}"),
        )]
    })?;
    let (manifest, mut problems) = manifest::parse(&text);
    let parser = sql::Parser::new().map_err(|error| {
        vec![Problem::new(
            FILE,
            None,
            format!("could not start DuckDB: {error}"),
        )]
    })?;

    check_names(&manifest.nodes, &parser, &mut problems);
    for node in &manifest.nodes {
        match &node.kind {
            Kind::Data(location) => check_data(folder, node, location, &mut problems),
            Kind::Python(path) => {
                check_code_file(folder, node, path, &mut problems);
            }
            Kind::Sql(path) => {
                if let Some(sql) = check_code_file(folder, node, path, &mut problems) {
                    check_sql(node, path, &sql, &parser, &mut problems);
                }
            }
        }
    }

    // A broken node would only cause misleading follow-up errors here.
    if problems.is_empty() {
        check_inputs_exist(&manifest.nodes, &mut problems);
    }
    if !problems.is_empty() {
        problems.sort();
        return Err(problems);
    }
    in_run_order(folder, manifest.name, manifest.nodes).map_err(|problem| vec![problem])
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
}

fn check_data(folder: &Path, node: &Node, location: &str, problems: &mut Vec<Problem>) {
    let name = &node.name;
    let mut report = |message: String| problems.push(Problem::new(FILE, node.line, message));

    if location.contains(['*', '?', '[']) && !location.contains("://") {
        return report(format!(
            "node `{name}`: file patterns are not supported yet"
        ));
    }
    let path = match location.split_once("://") {
        Some((scheme, rest)) if REMOTE_SCHEMES.contains(&scheme) => {
            rest.split(['?', '#']).next().unwrap_or(rest)
        }
        Some((scheme, _)) => {
            return report(format!(
                "node `{name}`: `{scheme}://` addresses are not supported"
            ));
        }
        None if location.contains('\\') => {
            return report(format!(
                "node `{name}`: write `{location}` with `/` instead of `\\`"
            ));
        }
        None if !folder.join(location).is_file() => {
            return report(format!("node `{name}`: there is no file `{location}`"));
        }
        None => location,
    };
    let extension = path.rsplit_once('.').map_or("", |(_, extension)| extension);
    if !DATA_EXTENSIONS.contains(&extension.to_lowercase().as_str()) {
        report(format!(
            "node `{name}`: `{location}` must be a `.csv` or `.parquet` file"
        ));
    }
}

/// Code has to live inside the project, so that a copy of the folder still works.
fn check_code_file(
    folder: &Path,
    node: &Node,
    path: &str,
    problems: &mut Vec<Problem>,
) -> Option<String> {
    let name = &node.name;
    let outside = path.starts_with('/')
        || path.contains(['\\', ':'])
        || path.split('/').any(|part| part == "..");
    let message = if outside {
        format!("node `{name}`: `{path}` must be a path inside the project, written with `/`")
    } else {
        match std::fs::read_to_string(folder.join(path)) {
            Ok(code) => return Some(code),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                format!("node `{name}`: there is no file `{path}`")
            }
            Err(error) => format!("node `{name}`: could not read `{path}`: {error}"),
        }
    };
    problems.push(Problem::new(FILE, node.line, message));
    None
}

/// The inputs in the manifest and the tables in the SQL must be the same set.
fn check_sql(
    node: &Node,
    path: &str,
    code: &str,
    parser: &sql::Parser,
    problems: &mut Vec<Problem>,
) {
    let line = |offset: Option<usize>| offset.map(|offset| line_at(code, offset));
    let reads = match parser.reads(code) {
        Ok(reads) => reads,
        Err(error) => {
            problems.push(Problem::new(path, line(error.offset), error.message));
            return;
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

    let declared: HashSet<&str> = node
        .inputs
        .iter()
        .map(|input| input.name.as_str())
        .collect();
    let mut used = HashSet::new();
    for table in &reads.tables {
        if used.insert(table.name.as_str()) && !declared.contains(table.name.as_str()) {
            problems.push(Problem::new(
                path,
                line(table.offset),
                format!(
                    "reads `{}`, which is not in the inputs of node `{}` ({FILE}:{})",
                    table.name, node.name, node.line
                ),
            ));
        }
    }
    for input in &node.inputs {
        if !used.contains(input.name.as_str()) {
            problems.push(Problem::new(
                FILE,
                input.line,
                format!(
                    "node `{}` lists the input `{}`, but {path} never reads it",
                    node.name, input.name
                ),
            ));
        }
    }
}

fn check_inputs_exist(nodes: &[Node], problems: &mut Vec<Problem>) {
    let names: HashSet<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
    for node in nodes {
        for input in &node.inputs {
            if !names.contains(input.name.as_str()) {
                problems.push(Problem::new(
                    FILE,
                    input.line,
                    format!(
                        "node `{}` needs `{}`, but no node has that name",
                        node.name, input.name
                    ),
                ));
            }
        }
    }
}

fn in_run_order(folder: &Path, name: String, nodes: Vec<Node>) -> Result<Project, Problem> {
    let edges: graph::Edges<'_> = nodes
        .iter()
        .map(|node| {
            let inputs = node
                .inputs
                .iter()
                .map(|input| input.name.as_str())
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
    Ok(Project {
        folder: folder.to_owned(),
        name,
        nodes,
        depth,
    })
}
