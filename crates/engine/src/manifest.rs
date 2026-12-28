//! Reads `cakrawala.toml`: which nodes exist and how they connect.
//!
//! This module looks only at the manifest text. Checks that need other files
//! or the whole graph are in `project`.

use std::collections::BTreeMap;
use std::ops::Range;
use std::time::{Duration, SystemTime};

use toml_edit::{Document, Item, TableLike, Value};

use crate::allow::{ALLOW, Allow};
use crate::approval::visible;
use crate::choice::Answer;
use crate::command::{Command, OUTPUT, Part, Python, Setting, Type, is_valid_name, parts};
use crate::database::{self, Brand};
use crate::limits::{Limits, SetBy};
use crate::problem::{Problem, line_at};
use crate::span;

pub const FILE: &str = "cakrawala.toml";
const FORMAT: i64 = 1;

pub struct Manifest {
    pub name: String,
    /// The databases it needs, by the name it calls them.
    pub connections: BTreeMap<String, Brand>,
    pub nodes: Vec<Node>,
    /// Advice. The project runs without following it.
    pub warnings: Vec<Problem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub kind: Kind,
    pub inputs: Vec<Input>,
    /// Steps to wait for without using their results.
    pub after: Vec<After>,
    /// Never a part of the key of a result.
    pub limits: Limits,
    pub line: usize,
}

impl Node {
    /// The nodes that each input can come from. An input with several gets the
    /// result of the one that ran, and is in `inputs` once for each.
    pub fn sources(&self) -> BTreeMap<&str, Vec<&str>> {
        let mut sources: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for input in &self.inputs {
            sources.entry(&input.name).or_default().push(&input.node);
        }
        sources
    }

    /// The same node with one source for each input: the one at this position,
    /// or the last.
    pub(crate) fn with_sources(&self, position: usize) -> Self {
        let sources = self.sources();
        let picked = |input: &&Input| {
            let all = &sources[&input.name[..]];
            all.get(position.min(all.len() - 1)) == Some(&&input.node[..])
        };
        Self {
            inputs: self.inputs.iter().filter(picked).cloned().collect(),
            ..self.clone()
        }
    }

    pub(crate) fn has_several_sources(&self) -> bool {
        self.sources().len() < self.inputs.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A file or URL that is read as it is.
    Data(String),
    Sql {
        path: String,
        /// Whether to keep the result even if later SQL could take it along.
        save: bool,
        /// Whether its result is a yes or no.
        choice: bool,
    },
    Command(Command),
    /// SQL that runs in a database of the user.
    Remote(Remote),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub path: String,
    /// The name of the connection.
    pub connection: String,
    /// Whether its result is a yes or no.
    pub choice: bool,
    pub reuse: Reuse,
    /// Whether it runs by itself, even if only steps of the database read it.
    /// Never in a project file.
    pub save: bool,
}

/// How far a clock may be set back without a reason to doubt it.
const CORRECTED: Duration = Duration::from_secs(60);

impl Reuse {
    /// Until when a result that was saved then is good, if that ends.
    pub fn until(self, made: SystemTime) -> Option<SystemTime> {
        match self {
            Self::For(time) => made.checked_add(time),
            _ => None,
        }
    }

    /// Whether a result that was saved then is still good.
    pub(crate) fn allows(self, made: Option<SystemTime>) -> bool {
        match self {
            Self::Never => false,
            Self::Always => true,
            // One from the future came with a wrong clock. But clocks are corrected, and
            // then the last answer can be a little ahead.
            Self::For(time) => made.is_some_and(|made| match made.elapsed() {
                Ok(age) => age < time,
                Err(ahead) => ahead.duration() < CORRECTED,
            }),
        }
    }
}

/// How long the result of a database stays good. Its data can change without a
/// sign that we could see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reuse {
    /// Every run asks again.
    Never,
    For(Duration),
    /// Until the SQL or the server changes.
    Always,
}

/// A wire that ends at this node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// What this node calls it.
    pub name: String,
    /// The node it comes from.
    pub node: String,
    /// Which result of that node. It can be left out if there is only one.
    pub output: Option<String>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct After {
    pub node: String,
    /// The answer that this step needs, if the other one is a choice.
    pub answer: Option<Answer>,
    pub line: usize,
}

/// What belongs in the user's own folder and not in a project (D24).
const PRIVATE: &[&str] = &[
    "address",
    "database",
    "host",
    "limits",
    "password",
    "password_env",
    "port",
    "server",
    "token",
    "url",
    "user",
    "username",
];

/// The words for limits in the project file. The owner has not settled on them,
/// so they are written only here.
const LIMITS: &str = "limits";
const TIME: &str = "time";
const MEMORY: &str = "memory";
const DISK: &str = "disk";

/// Settings that only make sense together with `run` or a Python file.
const COMMAND_ONLY: &[&str] = &[
    "for_each", "at_once", "settings", "gives", "uses", ALLOW, "reuse", "packages",
];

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
            connections: BTreeMap::new(),
            nodes: Vec::new(),
            warnings: Vec::new(),
        };
        let document = match Document::parse(self.text) {
            Ok(document) => document,
            Err(error) => {
                self.report(error.span(), error.message().trim().to_owned());
                return manifest;
            }
        };
        let root = document.as_table();
        self.unknown_keys(
            root,
            &["project", "connections", "nodes"],
            "at the top level",
        );

        match root.get("project").map(|item| (item, item.as_table_like())) {
            Some((_, Some(project))) => manifest.name = self.project(project),
            Some((item, None)) => self.report(item.span(), "`project` must be a table"),
            None => self.report(None, "missing a `[project]` table"),
        }
        let connections = root.get("connections");
        if let Some(item) = connections {
            manifest.connections = self.connections(item);
        }
        match root.get("nodes").map(|item| (item, item.as_table_like())) {
            Some((_, Some(nodes))) => {
                for (name, item) in nodes.iter() {
                    manifest
                        .nodes
                        .extend(self.node(nodes, name, item, connections));
                }
            }
            Some((item, None)) => self.report(item.span(), "`nodes` must be a table"),
            None => {}
        }
        if let Some(connections) = connections.and_then(Item::as_table_like) {
            manifest.warnings = self.unused(connections, &manifest);
        }
        manifest
    }

    /// No message here repeats what is written in the file, because it could be
    /// a password.
    fn connections(&mut self, item: &Item) -> BTreeMap<String, Brand> {
        let mut brands = BTreeMap::new();
        let Some(connections) = item.as_table_like() else {
            self.report(
                item.span(),
                "`connections` must be written like `[connections.shop]`, with a name for each database",
            );
            return brands;
        };
        for (name, item) in connections.iter() {
            let key = connections.get_key_value(name).map(|(key, _)| key);
            let span = key.and_then(|key| key.span());
            if !is_valid_name(name) {
                self.report(
                    span,
                    "this cannot be the name of a connection: use lowercase letters, digits and `_`, starting with a letter",
                );
                continue;
            }
            let Some(connection) = item.as_table_like() else {
                self.report(
                    span,
                    format!(
                        "connection `{name}` must be written as `[connections.{name}]` with a `type` below it"
                    ),
                );
                continue;
            };
            if let Some(brand) = self.connection(name, connection, span) {
                brands.insert(name.to_owned(), brand);
            }
        }
        brands
    }

    fn connection(
        &mut self,
        name: &str,
        connection: &dyn TableLike,
        span: Option<Range<usize>>,
    ) -> Option<Brand> {
        for (key, _) in connection.iter().filter(|(key, _)| *key != "type") {
            let span = connection
                .get_key_value(key)
                .and_then(|(key, _)| key.span());
            let message = if PRIVATE.contains(&key.to_lowercase().as_str()) {
                format!(
                    "`{key}` of connection `{name}` does not belong in a project: take it out, and run `cakrawala connect {name}` to keep it in your own folder"
                )
            } else if is_valid_name(key) {
                format!("unknown setting `{key}` in connection `{name}`; expected `type`")
            } else {
                format!("unknown setting in connection `{name}`; expected `type`")
            };
            self.report(span, message);
        }
        let Some(kind) = connection.get("type") else {
            self.report(
                span,
                format!(
                    "connection `{name}` needs a `type`: {}",
                    list(&Brand::ALL.map(Brand::word))
                ),
            );
            return None;
        };
        let brand = kind.as_str().and_then(Brand::from_word);
        if brand.is_none() {
            self.report(
                kind.span(),
                format!(
                    "`type` of connection `{name}` must be {}, in quotes",
                    list(&Brand::ALL.map(Brand::word))
                ),
            );
        }
        brand
    }

    /// Connections that no step uses.
    fn unused(&self, connections: &dyn TableLike, manifest: &Manifest) -> Vec<Problem> {
        let is_used = |name: &str| {
            manifest
                .nodes
                .iter()
                .any(|node| matches!(&node.kind, Kind::Remote(remote) if remote.connection == name))
        };
        let names = manifest.connections.keys().filter(|name| !is_used(name));
        names
            .map(|name| {
                let key = connections.get_key_value(name).map(|(key, _)| key);
                Problem::new(
                    FILE,
                    self.line(key.and_then(|key| key.span())),
                    format!(
                        "warning: no step uses the connection `{name}`;\na SQL step runs there with `connection = \"{name}\"`"
                    ),
                )
            })
            .collect()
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

    fn node(
        &mut self,
        nodes: &dyn TableLike,
        name: &str,
        item: &Item,
        connections: Option<&Item>,
    ) -> Option<Node> {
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
            &[
                "data",
                "code",
                "run",
                "inputs",
                "for_each",
                "at_once",
                "settings",
                "gives",
                "uses",
                ALLOW,
                "after",
                "reuse",
                "packages",
                "save",
                "connection",
                LIMITS,
            ],
            &format!("in node `{name}`"),
        );

        let inputs = table
            .get("inputs")
            .map(|item| self.inputs(name, item))
            .unwrap_or_default();
        let after = table
            .get("after")
            .map(|item| self.after(name, item))
            .unwrap_or_default();
        let code = table.get("code").and_then(Item::as_str);
        let is_python = code.is_some_and(|path| path.ends_with(".py"));
        let is_sql = code.is_some_and(|path| path.ends_with(".sql"));
        let is_remote = is_sql && table.contains_key("connection");
        if !table.contains_key("run") && !is_python {
            let own = |setting: &str| match setting {
                "gives" => is_sql,
                "reuse" => is_remote,
                _ => false,
            };
            for setting in COMMAND_ONLY.iter().filter(|setting| !own(setting)) {
                if let Some((key, _)) = table.get_key_value(setting) {
                    let needs = match *setting {
                        "reuse" => "`run`, a Python file, or SQL with a `connection`",
                        _ => "`run` or a Python file",
                    };
                    self.report(
                        key.span(),
                        format!("node `{name}` has `{setting}`, which needs {needs}"),
                    );
                }
            }
        }
        if let Some((key, _)) = table.get_key_value("save") {
            let message = if !is_sql {
                Some("has `save`, which only SQL files can use")
            } else if is_remote {
                Some(
                    "cannot have `save` together with `connection`: Cakrawala only reads from a database, so it cannot keep a result there for the next steps",
                )
            } else {
                None
            };
            if let Some(message) = message {
                self.report(key.span(), format!("node `{name}` {message}"));
            }
        }
        if let Some((key, _)) = table.get_key_value("connection") {
            let what = match code {
                _ if table.contains_key("data") => Some("is data that this computer reads"),
                _ if table.contains_key("run") => Some("is a program on this computer"),
                _ if is_python => Some("is Python, which runs on this computer"),
                _ => None,
            };
            if let Some(what) = what {
                self.report(
                    key.span(),
                    format!(
                        "node `{name}` {what}, so it cannot have a `connection`: let a SQL step with `connection` get the data, and use that step as an input"
                    ),
                );
            }
        }
        let limits = self.limits(name, table, is_remote);
        let kind = match (table.get("data"), table.get("code"), table.get("run")) {
            (Some(data), None, None) => {
                let first = inputs.first().map(|input| (input.line, "inputs"));
                let after = after.first().map(|after| (after.line, "`after`"));
                if let Some((line, what)) = first.or(after) {
                    self.problems.push(Problem::new(
                        FILE,
                        line,
                        format!("node `{name}` is data, so it cannot have {what}"),
                    ));
                }
                Kind::Data(self.text(data, "`data`")?)
            }
            (None, Some(code), None) => {
                let path = self.text(code, "`code`")?;
                match path.rsplit_once('.').map(|(_, extension)| extension) {
                    Some("sql") if is_remote => Kind::Remote(Remote {
                        path,
                        connection: self.used_connection(name, table, connections)?,
                        choice: self.is_choice(name, table.get("gives")),
                        reuse: self.reuse(name, table.get("reuse")),
                        save: false,
                    }),
                    Some("sql") => Kind::Sql {
                        path,
                        save: self.yes_or_no(table, "save", false),
                        choice: self.is_choice(name, table.get("gives")),
                    },
                    Some("py") => {
                        let packages = table.get("packages");
                        let python = Python {
                            code: path,
                            packages: packages.and_then(|item| self.text(item, "`packages`")),
                        };
                        Kind::Command(self.command(name, table, code, Some(python), &inputs)?)
                    }
                    _ => {
                        self.report(
                            code.span(),
                            format!(
                                "`{path}` must end in `.sql` or `.py`; start other programs with `run`"
                            ),
                        );
                        return None;
                    }
                }
            }
            (None, None, Some(run)) => {
                if let Some((key, _)) = table.get_key_value("packages") {
                    self.report(
                        key.span(),
                        format!("node `{name}` has `packages`, which only Python files can use"),
                    );
                }
                Kind::Command(self.command(name, table, run, None, &inputs)?)
            }
            (None, None, None) => {
                self.report(span, format!("node `{name}` needs `data`, `code` or `run`"));
                return None;
            }
            _ => {
                self.report(
                    span,
                    format!("node `{name}` needs only one of `data`, `code` and `run`"),
                );
                return None;
            }
        };
        Some(Node {
            name: name.to_owned(),
            kind,
            inputs,
            after,
            limits,
            line,
        })
    }

    fn limits(&mut self, node: &str, table: &dyn TableLike, is_remote: bool) -> Limits {
        let Some((key, item)) = table.get_key_value(LIMITS) else {
            return Limits::default();
        };
        if table.contains_key("data") {
            self.report(
                key.span(),
                format!("node `{node}` is data, so it cannot have `{LIMITS}`"),
            );
            return Limits::default();
        }
        if is_remote {
            // The name can be anything here, also an address with a password.
            let name = table.get("connection").and_then(Item::as_str);
            let name = name.filter(|name| is_valid_name(name)).unwrap_or("NAME");
            self.report(
                key.span(),
                format!(
                    "node `{node}` runs in a database, so the limits of your login hold for it and it cannot have `{LIMITS}`: `cakrawala connect {name}` changes those"
                ),
            );
            return Limits::default();
        }
        let Some(limits) = item.as_table_like() else {
            self.report(
                item.span(),
                format!(
                    "`{LIMITS}` of node `{node}` must be written like `{{ {TIME} = \"5 min\", {MEMORY} = \"2 GB\", {DISK} = \"10 GB\" }}`"
                ),
            );
            return Limits::default();
        };
        let place = format!("in `{LIMITS}` of node `{node}`");
        self.unknown_keys(limits, &[TIME, MEMORY, DISK], &place);
        Limits::new(
            SetBy::Project,
            self.limit(limits, TIME, &place, database::limits::time),
            self.limit(limits, MEMORY, &place, database::limits::size),
            self.limit(limits, DISK, &place, database::limits::size),
        )
    }

    /// One of them. `read` gives the end of a sentence if it cannot be read.
    fn limit<T>(
        &mut self,
        limits: &dyn TableLike,
        name: &str,
        place: &str,
        read: fn(&str) -> Result<T, String>,
    ) -> Option<T> {
        let item = limits.get(name)?;
        let what = format!("`{name}` {place}");
        let text = self.text(item, &what)?;
        match read(&text) {
            Ok(limit) => Some(limit),
            Err(message) => {
                self.report(item.span(), format!("{what} {message}"));
                None
            }
        }
    }

    /// The connection of a step. An unknown name is reported and still returned.
    fn used_connection(
        &mut self,
        node: &str,
        table: &dyn TableLike,
        connections: Option<&Item>,
    ) -> Option<String> {
        let item = table.get("connection")?;
        let name = self.text(item, "`connection`")?;
        // It could be an address with a password in it, so it is not repeated.
        if !is_valid_name(&name) {
            self.report(
                item.span(),
                format!(
                    "`connection` of node `{node}` must be the name of an entry such as `[connections.shop]`"
                ),
            );
            return None;
        }
        let connections = connections.and_then(Item::as_table_like);
        if !connections.is_some_and(|all| all.contains_key(&name)) {
            self.report(
                item.span(),
                format!(
                    "node `{node}` needs the connection `{name}`, which this file does not have: add `[connections.{name}]`, and below it `type = \"clickhouse\"` or `type = \"postgres\"`"
                ),
            );
        }
        Some(name)
    }

    /// The `reuse` of a step in a database.
    fn reuse(&mut self, node: &str, item: Option<&Item>) -> Reuse {
        let Some(item) = item else {
            return Reuse::Never;
        };
        let wrong = match (item.as_bool(), item.as_str()) {
            (Some(true), _) => return Reuse::Always,
            (Some(false), _) => return Reuse::Never,
            (None, Some(text)) => match span::parse(text) {
                Ok(time) if time.is_zero() => "is no time at all: write `false`".to_owned(),
                Ok(time) => return Reuse::For(time),
                Err(message) => message,
            },
            (None, None) => "must be `true`, `false` or a time such as `\"1 day\"`".to_owned(),
        };
        self.report(item.span(), format!("`reuse` of node `{node}` {wrong}"));
        Reuse::Never
    }

    /// The `gives` of a SQL step, which is a table otherwise.
    fn is_choice(&mut self, node: &str, gives: Option<&Item>) -> bool {
        let Some(item) = gives else { return false };
        let is_choice = item.as_str() == Some("choice");
        if !is_choice {
            self.report(
                item.span(),
                format!(
                    "`gives` of node `{node}` can only be `\"choice\"`, because SQL gives a table otherwise"
                ),
            );
        }
        is_choice
    }

    fn command(
        &mut self,
        node: &str,
        table: &dyn TableLike,
        run: &Item,
        python: Option<Python>,
        inputs: &[Input],
    ) -> Option<Command> {
        let gives = match (&python, table.get("gives")) {
            (Some(_), None) => {
                BTreeMap::from([(OUTPUT.to_owned(), Type::File("parquet".to_owned()))])
            }
            (_, gives) => self.gives(node, gives, run),
        };
        let named = table.get("gives").and_then(Item::as_table_like);
        let order = named.map(|named| named.iter().map(|(name, _)| name.to_owned()).collect());
        let command = Command {
            order: order.unwrap_or_default(),
            run: match python {
                Some(_) => Vec::new(),
                None => self.texts(run, "run", node, r#"["python3", "clean.py"]"#),
            },
            python,
            settings: self.settings(node, table.get("settings")),
            gives,
            for_each: table.get("for_each").and_then(|item| {
                let name = self.text(item, "`for_each`")?;
                if !inputs.iter().any(|input| input.name == name) {
                    self.report(
                        item.span(),
                        format!("`for_each` of node `{node}` must be one of its inputs, but `{name}` is not"),
                    );
                    return None;
                }
                Some(name)
            }),
            at_once: self.at_once(node, table),
            uses: table
                .get("uses")
                .map(|item| self.texts(item, "uses", node, r#"["lib/"]"#))
                .unwrap_or_default(),
            allow: self.allow(node, table),
            reuse: match table.get("reuse").filter(|item| item.is_str()) {
                Some(item) => {
                    self.report(
                        item.span(),
                        format!(
                            "`reuse` of node `{node}` must be `true` or `false`; a time works only for SQL with a `connection`"
                        ),
                    );
                    true
                }
                None => self.yes_or_no(table, "reuse", true),
            },
        };
        if command.python.is_none() && command.run.is_empty() || command.gives.is_empty() {
            // Reported already, unless the list itself is empty.
            if run.as_array().is_some_and(|array| array.is_empty()) {
                self.report(run.span(), format!("`run` of node `{node}` is empty"));
            }
            return None;
        }
        if command.for_each.is_some() && command.gives.values().any(|kind| *kind == Type::Choice) {
            self.report(
                run.span(),
                format!("node `{node}` runs once for each file, so it cannot give one yes or no"),
            );
        }
        self.check_ports(node, &command, run, inputs);
        Some(command)
    }

    fn allow(&mut self, node: &str, table: &dyn TableLike) -> Allow {
        let mut allow = Allow::default();
        let Some(item) = table.get(ALLOW) else {
            return allow;
        };
        let words = self.texts(item, ALLOW, node, r#"["network"]"#);
        for (index, word) in words.iter().enumerate() {
            if let Err(message) = allow.add(word) {
                let place = item.as_array().and_then(|array| array.get(index));
                let word = visible(word);
                self.report(
                    place.and_then(Value::span).or(item.span()),
                    format!("`{word}` in `{ALLOW}` of node `{node}` {message}"),
                );
            }
        }
        allow
    }

    fn at_once(&mut self, node: &str, table: &dyn TableLike) -> Option<usize> {
        let (key, item) = table.get_key_value("at_once")?;
        if !table.contains_key("for_each") {
            self.report(
                key.span(),
                format!("node `{node}` has `at_once`, which needs `for_each`"),
            );
            return None;
        }
        let number = item
            .as_integer()
            .and_then(|number| usize::try_from(number).ok());
        let number = number.filter(|number| *number > 0);
        if number.is_none() {
            self.report(
                item.span(),
                format!("`at_once` of node `{node}` must be a whole number, 1 or more"),
            );
        }
        number
    }

    /// Every input, setting and result needs its own name, and a place to go.
    fn check_ports(&mut self, node: &str, command: &Command, run: &Item, inputs: &[Input]) {
        let mut inputs: Vec<&str> = inputs.iter().map(|input| &input.name[..]).collect();
        // One with several sources is there once for each.
        inputs.dedup();
        let settings: Vec<&str> = command.settings.keys().map(|name| &name[..]).collect();
        let gives: Vec<&str> = command.gives.keys().map(|name| &name[..]).collect();
        let all = [&inputs[..], &settings, &gives].concat();
        for (index, name) in all.iter().enumerate() {
            if all[..index].contains(name) {
                self.report(
                    run.span(),
                    format!(
                        "node `{node}` uses the name `{name}` twice: inputs, settings and results share their names"
                    ),
                );
            }
        }

        for (index, argument) in run.as_array().into_iter().flatten().enumerate() {
            for part in parts(argument.as_str().unwrap_or_default()) {
                let Part::Mention(mention) = part else {
                    continue;
                };
                let name = mention.name;
                if index == 0 {
                    self.report(
                        argument.span(),
                        format!("node `{node}`: the program cannot be `{{{name}}}`"),
                    );
                } else if !all.contains(&name) {
                    self.report(
                        argument.span(),
                        format!(
                            "node `{node}` has no input, setting or result called `{name}`; for the plain text write `{{{{{name}}}}}`"
                        ),
                    );
                } else if mention.format.is_some() && !inputs.contains(&name) {
                    self.report(
                        argument.span(),
                        format!(
                            "node `{node}`: write `{{{name}}}`, because only inputs have formats"
                        ),
                    );
                }
            }
        }

        let unused = |names: &[&str]| -> Vec<String> {
            let unused = names.iter().filter(|name| !command.is_mentioned(name));
            unused.map(|name| (*name).to_owned()).collect()
        };
        for name in unused(&settings) {
            self.report(
                run.span(),
                format!("node `{node}` never uses the setting `{name}`"),
            );
        }
        for (names, channel) in [
            (unused(&inputs), "arrive on standard input"),
            (unused(&gives), "be what the program prints"),
        ] {
            if names.len() > 1 {
                self.report(
                    run.span(),
                    format!(
                        "`run` of node `{node}` does not mention `{{{}}}`, and only one can {channel}",
                        names.join("}` and `{")
                    ),
                );
            }
        }
        for name in unused(&gives) {
            if command.gives[&name] == Type::Folder {
                self.report(
                    run.span(),
                    format!("node `{node}` gives a folder, so `run` must mention `{{{name}}}`"),
                );
            }
        }
    }

    fn settings(&mut self, node: &str, item: Option<&Item>) -> BTreeMap<String, Setting> {
        let mut settings = BTreeMap::new();
        for (name, value) in self.named(node, "settings", item, "{ quality = 20 }") {
            let (kind, text) = match value.as_value() {
                Some(Value::String(text)) => ("text", text.value().clone()),
                Some(Value::Integer(number)) => ("integer", number.value().to_string()),
                Some(Value::Boolean(yes)) => ("boolean", yes.value().to_string()),
                Some(Value::Float(number)) => {
                    let typed = number.span().and_then(|span| self.text.get(span));
                    let text = typed.map(|text| text.replace('_', ""));
                    let text = text.unwrap_or_else(|| number.value().to_string());
                    ("float", text)
                }
                _ => {
                    self.report(
                        value.span(),
                        format!("setting `{name}` of node `{node}` must be text, a number, `true` or `false`"),
                    );
                    continue;
                }
            };
            settings.insert(name, Setting { text, kind });
        }
        settings
    }

    fn gives(&mut self, node: &str, item: Option<&Item>, run: &Item) -> BTreeMap<String, Type> {
        let Some(item) = item else {
            self.report(
                run.span(),
                format!("node `{node}` needs `gives`, the type of its result, such as `csv`"),
            );
            return BTreeMap::new();
        };
        let named = if item.is_str() {
            vec![(OUTPUT.to_owned(), item)]
        } else {
            self.named(
                node,
                "gives",
                Some(item),
                r#"{ table = "csv", plot = "png" }"#,
            )
        };
        if item.as_table_like().is_some_and(TableLike::is_empty) {
            self.report(item.span(), format!("`gives` of node `{node}` is empty"));
        }
        let mut gives = BTreeMap::new();
        let is_only = named.len() == 1;
        for (name, item) in named {
            let Some(text) = self.text(item, "a type in `gives`") else {
                continue;
            };
            match Type::try_from(text) {
                Ok(Type::Table) => self.report(
                    item.span(),
                    "a program writes a table as `csv` or `parquet`: use one of those",
                ),
                Ok(Type::Choice) if name != OUTPUT || !is_only => self.report(
                    item.span(),
                    format!(
                        "a choice is the only result of a step: write `gives = \"choice\"` in node `{node}`"
                    ),
                ),
                Ok(kind) => {
                    gives.insert(name, kind);
                }
                Err(message) => self.report(item.span(), message),
            }
        }
        gives
    }

    /// The entries of a table such as `{ quality = 20 }`.
    fn named<'i>(
        &mut self,
        node: &str,
        setting: &str,
        item: Option<&'i Item>,
        example: &str,
    ) -> Vec<(String, &'i Item)> {
        let Some(item) = item else {
            return Vec::new();
        };
        let Some(table) = item.as_table_like() else {
            self.report(
                item.span(),
                format!("`{setting}` of node `{node}` must be written like `{example}`"),
            );
            return Vec::new();
        };
        let mut entries = Vec::new();
        for (name, value) in table.iter() {
            if is_valid_name(name) {
                entries.push((name.to_owned(), value));
            } else {
                let span = table.get_key_value(name).and_then(|(key, _)| key.span());
                self.report(
                    span,
                    format!(
                        "`{name}` cannot be a name in `{setting}`: use lowercase letters, digits and `_`, starting with a letter"
                    ),
                );
            }
        }
        entries
    }

    /// `["trips"]` keeps the names of the nodes. `{ rows = "trips" }` renames.
    fn inputs(&mut self, node: &str, item: &Item) -> Vec<Input> {
        let mut inputs: Vec<Input> = Vec::new();
        if item.as_table_like().is_some() {
            for (name, from) in self.named(node, "inputs", Some(item), r#"{ rows = "trips" }"#) {
                for (from, line) in self.sources(node, &name, from) {
                    let (node, output) = split_source(&from);
                    inputs.push(Input {
                        name: name.clone(),
                        node,
                        output,
                        line,
                    });
                }
            }
            return inputs;
        }
        let Some(array) = item.as_array() else {
            self.report(
                item.span(),
                format!(
                    "`inputs` of node `{node}` must be a list like `[\"trips\"]`, or names like `{{ rows = \"trips\" }}`"
                ),
            );
            return inputs;
        };
        for value in array {
            let line = self.line(value.span());
            let Some(from) = value.as_str() else {
                self.report(
                    value.span(),
                    format!("inputs of node `{node}` must be node names in quotes"),
                );
                continue;
            };
            let (from, output) = split_source(from);
            let name = output.as_ref().unwrap_or(&from).clone();
            if inputs.iter().any(|input| input.name == name) {
                self.report(
                    value.span(),
                    format!("node `{node}` lists the input `{name}` twice"),
                );
            } else {
                inputs.push(Input {
                    name,
                    node: from,
                    output,
                    line,
                });
            }
        }
        inputs
    }

    /// What one input can come from, and the line of each: `"trips"`, or
    /// `["march", "april"]` for the one that ran.
    fn sources(&mut self, node: &str, input: &str, item: &Item) -> Vec<(String, usize)> {
        let what = format!("input `{input}`");
        let Some(array) = item.as_array() else {
            let line = self.line(item.span());
            let from = self.text(item, &what);
            return from.into_iter().map(|from| (from, line)).collect();
        };
        let mut sources: Vec<(String, usize)> = Vec::new();
        for value in array {
            match value.as_str() {
                Some(from) if sources.iter().any(|(other, _)| other == from) => self.report(
                    value.span(),
                    format!("{what} of node `{node}` lists `{from}` twice"),
                ),
                Some(from) => sources.push((from.to_owned(), self.line(value.span()))),
                None => self.report(
                    value.span(),
                    format!("the sources of {what} of node `{node}` must be node names in quotes"),
                ),
            }
        }
        if array.is_empty() {
            self.report(item.span(), format!("{what} of node `{node}` is empty"));
        }
        sources
    }

    fn after(&mut self, node: &str, item: &Item) -> Vec<After> {
        let names = self.texts(item, "after", node, r#"["backup"]"#);
        let mut all = Vec::new();
        // The lists only differ in length if a problem was reported.
        for (name, value) in names.iter().zip(item.as_array().into_iter().flatten()) {
            let (from, word) = split_source(name);
            let answer = word.as_deref().and_then(Answer::parse);
            if word.is_some() && answer.is_none() {
                self.report(
                    value.span(),
                    format!(
                        "node `{node}` waits for `{name}`: write `{from}`, or `{from}.yes` or `{from}.no` for one answer"
                    ),
                );
                continue;
            }
            all.push(After {
                node: from,
                answer,
                line: self.line(value.span()),
            });
        }
        all
    }

    fn yes_or_no(&mut self, table: &dyn TableLike, setting: &str, usual: bool) -> bool {
        let Some(item) = table.get(setting) else {
            return usual;
        };
        item.as_bool().unwrap_or_else(|| {
            self.report(
                item.span(),
                format!("`{setting}` must be `true` or `false`"),
            );
            usual
        })
    }

    fn texts(&mut self, item: &Item, setting: &str, node: &str, example: &str) -> Vec<String> {
        let texts: Option<Vec<String>> = item
            .as_array()
            .map(|array| array.iter().map(|value| value.as_str().map(str::to_owned)))
            .and_then(Iterator::collect);
        texts.unwrap_or_else(|| {
            self.report(
                item.span(),
                format!("`{setting}` of node `{node}` must be a list of texts, like `{example}`"),
            );
            Vec::new()
        })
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

/// `trim.clean` is the result `clean` of the node `trim`.
fn split_source(text: &str) -> (String, Option<String>) {
    match text.split_once('.') {
        Some((node, output)) => (node.to_owned(), Some(output.to_owned())),
        None => (text.to_owned(), None),
    }
}

fn list(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_good_until_it_is_too_old() {
        let ago = |seconds| SystemTime::now().checked_sub(Duration::from_secs(seconds));
        let day = Reuse::For(Duration::from_secs(86_400));
        assert!(day.allows(ago(80_000)));
        assert!(!day.allows(ago(90_000)));
        // Nobody knows when, or it has not been that late yet.
        assert!(!day.allows(None));
        let later = SystemTime::now().checked_add(Duration::from_secs(1_000));
        assert!(!day.allows(later));
        // Clocks are set back a little all the time.
        let soon = SystemTime::now().checked_add(Duration::from_secs(5));
        assert!(day.allows(soon));
        assert!(!Reuse::Never.allows(ago(0)));
        assert!(Reuse::Always.allows(None));
    }
}
