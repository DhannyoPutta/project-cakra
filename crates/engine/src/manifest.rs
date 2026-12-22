//! Reads `cakrawala.toml`: which nodes exist and how they connect.
//!
//! This module looks only at the manifest text. Checks that need other files
//! or the whole graph are in `project`.

use std::ops::Range;

use toml_edit::{Document, Item, TableLike};

use crate::problem::{Problem, line_at};

pub const FILE: &str = "cakrawala.toml";
const FORMAT: i64 = 1;

pub struct Manifest {
    pub name: String,
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub kind: Kind,
    pub inputs: Vec<Input>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A file or URL that is read as it is.
    Data(String),
    Sql(String),
    Python(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub name: String,
    pub line: usize,
}

/// Returns whatever could be understood, plus every problem found on the way.
pub fn parse(text: &str) -> (Manifest, Vec<Problem>) {
    let mut reader = Reader {
        text,
        problems: Vec::new(),
    };
    let manifest = reader.manifest();
    (manifest, reader.problems)
}

struct Reader<'a> {
    text: &'a str,
    problems: Vec<Problem>,
}

impl Reader<'_> {
    fn manifest(&mut self) -> Manifest {
        let mut manifest = Manifest {
            name: String::new(),
            nodes: Vec::new(),
        };
        let document = match Document::parse(self.text) {
            Ok(document) => document,
            Err(error) => {
                self.report(error.span(), error.message().trim().to_owned());
                return manifest;
            }
        };
        let root = document.as_table();
        self.unknown_keys(root, &["project", "nodes"], "at the top level");

        match root.get("project").map(|item| (item, item.as_table_like())) {
            Some((_, Some(project))) => manifest.name = self.project(project),
            Some((item, None)) => self.report(item.span(), "`project` must be a table"),
            None => self.report(None, "missing a `[project]` table"),
        }
        match root.get("nodes").map(|item| (item, item.as_table_like())) {
            Some((_, Some(nodes))) => {
                for (name, item) in nodes.iter() {
                    manifest.nodes.extend(self.node(nodes, name, item));
                }
            }
            Some((item, None)) => self.report(item.span(), "`nodes` must be a table"),
            None => {}
        }
        manifest
    }

    fn project(&mut self, project: &dyn TableLike) -> String {
        self.unknown_keys(project, &["name", "format"], "in `[project]`");
        match project.get("format") {
            Some(item) if item.as_integer() == Some(FORMAT) => {}
            Some(item) => self.report(
                item.span(),
                format!("this version of Cakrawala reads `format = {FORMAT}` only"),
            ),
            None => self.report(None, format!("`[project]` needs `format = {FORMAT}`")),
        }
        match project.get("name") {
            Some(item) => self.text(item, "`name`").unwrap_or_default(),
            None => {
                self.report(None, "`[project]` needs a `name`");
                String::new()
            }
        }
    }

    fn node(&mut self, nodes: &dyn TableLike, name: &str, item: &Item) -> Option<Node> {
        let span = nodes.get_key_value(name).and_then(|(key, _)| key.span());
        let line = self.line(span.clone());
        if !is_valid_name(name) {
            self.report(
                span.clone(),
                format!(
                    "`{name}` cannot be a node name: use lowercase letters, digits and `_`, starting with a letter"
                ),
            );
        }
        let Some(table) = item.as_table_like() else {
            self.report(span, format!("node `{name}` must be a table"));
            return None;
        };
        self.unknown_keys(
            table,
            &["data", "code", "inputs"],
            &format!("in node `{name}`"),
        );

        let inputs = table
            .get("inputs")
            .map(|item| self.inputs(name, item))
            .unwrap_or_default();
        let kind = match (table.get("data"), table.get("code")) {
            (Some(data), None) => {
                if let Some(first) = inputs.first() {
                    self.problems.push(Problem::new(
                        FILE,
                        first.line,
                        format!("node `{name}` is data, so it cannot have inputs"),
                    ));
                }
                Kind::Data(self.text(data, "`data`")?)
            }
            (None, Some(code)) => {
                let path = self.text(code, "`code`")?;
                match path.rsplit_once('.').map(|(_, extension)| extension) {
                    Some("sql") => Kind::Sql(path),
                    Some("py") => Kind::Python(path),
                    _ => {
                        self.report(code.span(), format!("`{path}` must end in `.sql` or `.py`"));
                        return None;
                    }
                }
            }
            (Some(_), Some(_)) => {
                self.report(
                    span,
                    format!("node `{name}` has both `data` and `code`: keep one"),
                );
                return None;
            }
            (None, None) => {
                self.report(span, format!("node `{name}` needs `data` or `code`"));
                return None;
            }
        };
        Some(Node {
            name: name.to_owned(),
            kind,
            inputs,
            line,
        })
    }

    fn inputs(&mut self, node: &str, item: &Item) -> Vec<Input> {
        let Some(array) = item.as_array() else {
            self.report(
                item.span(),
                format!("`inputs` of node `{node}` must be a list, like `[\"trips\"]`"),
            );
            return Vec::new();
        };
        let mut inputs: Vec<Input> = Vec::new();
        for value in array {
            let line = self.line(value.span());
            match value.as_str() {
                Some(name) if inputs.iter().any(|input| input.name == name) => self.report(
                    value.span(),
                    format!("node `{node}` lists the input `{name}` twice"),
                ),
                Some(name) => inputs.push(Input {
                    name: name.to_owned(),
                    line,
                }),
                None => self.report(
                    value.span(),
                    format!("inputs of node `{node}` must be node names in quotes"),
                ),
            }
        }
        inputs
    }

    fn text(&mut self, item: &Item, what: &str) -> Option<String> {
        match item.as_str() {
            Some(text) if !text.trim().is_empty() => Some(text.to_owned()),
            Some(_) => {
                self.report(item.span(), format!("{what} is empty"));
                None
            }
            None => {
                self.report(item.span(), format!("{what} must be text in quotes"));
                None
            }
        }
    }

    fn unknown_keys(&mut self, table: &dyn TableLike, known: &[&str], place: &str) {
        for (key, _) in table.iter() {
            if !known.contains(&key) {
                let span = table.get_key_value(key).and_then(|(key, _)| key.span());
                self.report(
                    span,
                    format!("unknown setting `{key}` {place}; expected {}", list(known)),
                );
            }
        }
    }

    fn line(&self, span: Option<Range<usize>>) -> usize {
        line_at(self.text, span.map_or(0, |span| span.start))
    }

    fn report(&mut self, span: Option<Range<usize>>, message: impl Into<String>) {
        let line = span.map(|span| line_at(self.text, span.start));
        self.problems.push(Problem::new(FILE, line, message));
    }
}

/// Node names become table names in SQL and variable names in Python.
fn is_valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn list(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}
