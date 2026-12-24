//! What a project consists of, as far as a branch can change it, and how the changes of
//! some steps get from the branch into the project.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use crate::files::{self, Belongs};
use crate::manifest::FILE;
use crate::project::{Kind, Node, Project};
use crate::python::FOR_PYTHON;
use crate::recipe;

/// The parts of the project file that steps are made of.
const NODES: &str = "nodes";
const CONNECTIONS: &str = "connections";

/// A project at one moment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Side {
    /// What the project file says about each node, without comments and the order.
    nodes: BTreeMap<String, Json>,
    connections: BTreeMap<String, Json>,
    /// A hash of each file that a node names, also of those in folders.
    files: BTreeMap<String, String>,
    /// The files of each node, and its connection.
    parts: BTreeMap<String, Parts>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Parts {
    files: BTreeSet<String>,
    connection: Option<String>,
}

/// The files that a node names, as paths in the project. A folder is one of them.
pub(crate) fn names(folder: &Path, node: &Node) -> BTreeSet<String> {
    match &node.kind {
        Kind::Data(_) => BTreeSet::new(),
        Kind::Sql { path, .. } => BTreeSet::from([path.clone()]),
        Kind::Remote(remote) => BTreeSet::from([remote.path.clone()]),
        Kind::Command(command) => {
            let named = recipe::named_files(folder, command);
            let mut names: BTreeSet<String> =
                named.map(|name| files::with_slashes(&name)).collect();
            if command.python.is_some() {
                let there = FOR_PYTHON.iter().filter(|name| folder.join(name).exists());
                names.extend(there.map(|name| (*name).to_owned()));
            }
            names
        }
    }
}

impl Side {
    pub fn read(project: &Project) -> Result<Self, String> {
        let folder = &project.folder;
        let text = read(&folder.join(FILE), FILE)?;
        let document = parse(&text)?;
        let mut side = Self {
            nodes: plain_table(&document, NODES),
            connections: plain_table(&document, CONNECTIONS),
            ..Self::default()
        };
        // Several steps can use the same folder.
        let mut known: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for node in &project.nodes {
            let mut parts = Parts::default();
            if let Kind::Remote(remote) = &node.kind {
                parts.connection = Some(remote.connection.clone());
            }
            for name in names(folder, node) {
                let name = files::inside(&name)?.join("/");
                if !known.contains_key(&name) {
                    let found = hashes(folder, &name)
                        .map_err(|error| format!("could not read `{name}`: {error}"))?;
                    known.insert(name.clone(), found);
                }
                for (file, hash) in &known[&name] {
                    parts.files.insert(file.clone());
                    side.files.insert(file.clone(), hash.clone());
                }
            }
            side.parts.insert(node.name.clone(), parts);
        }
        Ok(side)
    }

    /// The nodes that are not as in `base`, also those that only one of them has.
    pub fn changed(&self, base: &Self) -> BTreeSet<String> {
        let names = self.nodes.keys().chain(base.nodes.keys());
        let names: BTreeSet<&String> = names.collect();
        let is_changed = |name: &&&String| {
            let is_other = |one: &Self, other: &Self| {
                let Some(parts) = one.parts.get(**name) else {
                    return false;
                };
                let mut files = parts.files.iter();
                files.any(|file| one.files.get(file) != other.files.get(file))
                    || parts.connection.as_ref().is_some_and(|connection| {
                        one.connections.get(connection) != other.connections.get(connection)
                    })
            };
            self.nodes.get(**name) != base.nodes.get(**name)
                || is_other(self, base)
                || is_other(base, self)
        };
        names
            .iter()
            .filter(is_changed)
            .map(|name| (*name).clone())
            .collect()
    }

    pub fn connections_of(&self, nodes: &BTreeSet<String>) -> BTreeSet<String> {
        let parts = nodes.iter().filter_map(|node| self.parts.get(node));
        parts.filter_map(|parts| parts.connection.clone()).collect()
    }

    pub fn has(&self, node: &str) -> bool {
        self.nodes.contains_key(node)
    }

    /// The files of these nodes that are not as in `base`.
    pub fn files_to_take<'a>(
        &'a self,
        base: &Self,
        nodes: &'a BTreeSet<String>,
    ) -> BTreeSet<&'a String> {
        let parts = nodes.iter().filter_map(|node| self.parts.get(node));
        let files = parts.flat_map(|parts| &parts.files);
        files
            .filter(|file| self.files.get(*file) != base.files.get(*file))
            .collect()
    }

    /// Which other changed nodes have to come along, each with one that needs it. A file
    /// or a connection that two of them use can only change for both.
    pub fn needs(
        &self,
        base: &Self,
        project: &Project,
        taken: &BTreeSet<String>,
    ) -> Vec<(String, String)> {
        let changed = self.changed(base);
        let mut found: Vec<(String, String)> = Vec::new();
        for node in taken {
            let mut add = |other: &String| {
                let is_new = !taken.contains(other) && found.iter().all(|(_, it)| it != other);
                if is_new && changed.contains(other) {
                    found.push((node.clone(), other.clone()));
                }
            };
            let only = BTreeSet::from([node.clone()]);
            let files = self.files_to_take(base, &only);
            let connection = self
                .parts
                .get(node)
                .and_then(|parts| parts.connection.as_ref());
            let connection = connection
                .filter(|name| self.connections.get(*name) != base.connections.get(*name));
            for (other, parts) in &self.parts {
                let shares = parts.files.iter().any(|file| files.contains(file))
                    || connection.is_some() && parts.connection.as_ref() == connection;
                if shares {
                    add(other);
                }
            }
            let there = project.nodes.iter().find(|found| &found.name == node);
            match there {
                // Its inputs may be new too.
                Some(there) => {
                    let inputs = there.inputs.iter().map(|input| &input.node);
                    let before = inputs.chain(there.after.iter().map(|after| &after.node));
                    before.filter(|name| !base.has(name)).for_each(&mut add);
                }
                // Those that used it have to stop doing so first.
                None => {
                    let users = base
                        .nodes
                        .iter()
                        .filter(|(_, about)| names_node(about, node));
                    users.for_each(|(name, _)| add(name));
                }
            }
        }
        found
    }

    /// A file of these nodes that the user changed too, or the entry of a node. `own` is
    /// the project now, and its folder says what else is there.
    pub fn conflict(
        &self,
        base: &Self,
        own: &Self,
        folder: &Path,
        taken: &BTreeSet<String>,
    ) -> io::Result<Option<(String, String)>> {
        for node in taken {
            let (then, now) = (base.nodes.get(node), own.nodes.get(node));
            if now != then && now != self.nodes.get(node) {
                return Ok(Some((node.clone(), FILE.to_owned())));
            }
            let connection = self
                .parts
                .get(node)
                .and_then(|parts| parts.connection.as_ref());
            if let Some(name) = connection {
                let (then, now) = (base.connections.get(name), own.connections.get(name));
                if now != then && now != self.connections.get(name) {
                    return Ok(Some((node.clone(), FILE.to_owned())));
                }
            }
            for file in self.files_to_take(base, &BTreeSet::from([node.clone()])) {
                let path = folder.join(file);
                let now = match fs::symlink_metadata(&path) {
                    Ok(_) => Some(files::hash(&path, Belongs::ToUser)?),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                    Err(error) => return Err(error),
                };
                if now.as_ref() != base.files.get(file) && now.as_ref() != self.files.get(file) {
                    return Ok(Some((node.clone(), file.clone())));
                }
            }
        }
        Ok(None)
    }
}

/// The project file `own` with what `from` says about these nodes. Everything else in it
/// stays as it is, with its comments.
pub(crate) fn put_together(
    own: &str,
    from: &str,
    connections: &BTreeSet<String>,
    nodes: &BTreeSet<String>,
) -> Result<String, String> {
    let (mut own, from) = (parse(own)?, parse(from)?);
    let mut expected: BTreeMap<&str, BTreeMap<String, Json>> = BTreeMap::new();
    for (part, names) in [(CONNECTIONS, connections), (NODES, nodes)] {
        if names.is_empty() {
            continue;
        }
        let mut wanted = plain_table(&own, part);
        if own.get(part).is_none() {
            let mut table = Table::new();
            table.set_implicit(true);
            own.insert(part, Item::Table(table));
        }
        let to = own.get_mut(part).and_then(Item::as_table_like_mut);
        let to = to.ok_or_else(|| format!("`{part}` in {FILE} is no table"))?;
        for name in names {
            let new = from.get(part).and_then(Item::as_table_like);
            match new.and_then(|table| table.get(name)) {
                Some(new) => {
                    wanted.insert(name.clone(), plain(new));
                    set(to, name, new.clone());
                }
                None => {
                    wanted.remove(name);
                    to.remove(name);
                }
            }
        }
        expected.insert(part, wanted);
    }
    // Two ways of writing a table can be mixed badly, so what came out is read again.
    let text = own.to_string();
    let again = parse(&text)?;
    match expected
        .iter()
        .all(|(part, wanted)| plain_table(&again, part) == *wanted)
    {
        true => Ok(text),
        false => Err(format!(
            "{FILE} is written in a way that the changes cannot be put into"
        )),
    }
}

/// In the place where the old one is.
fn set(to: &mut dyn TableLike, name: &str, mut new: Item) {
    let place = to
        .get(name)
        .and_then(Item::as_table)
        .and_then(Table::position);
    if let Item::Table(table) = &mut new {
        forget_places(table);
        table.set_position(place);
    }
    match to.get_mut(name) {
        // Its name keeps what is written around it.
        Some(old) => *old = new,
        None => {
            to.insert(name, new);
        }
    }
}

/// They are those of another file.
fn forget_places(table: &mut Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(table) => forget_places(table),
            Item::ArrayOfTables(tables) => tables.iter_mut().for_each(forget_places),
            _ => {}
        }
    }
}

fn hashes(folder: &Path, name: &str) -> io::Result<Vec<(String, String)>> {
    let (hash, tree) = files::read(&folder.join(name), Belongs::ToUser)?;
    let Some(tree) = tree else {
        return Ok(vec![(name.to_owned(), hash)]);
    };
    let files = tree.0.into_iter().filter(|(file, _)| !file.ends_with('/'));
    Ok(files
        .map(|(file, hash)| (format!("{name}/{file}"), hash))
        .collect())
}

fn read(path: &Path, name: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("could not read `{name}`: {error}"))
}

/// The message repeats nothing of the file, because that could be a password.
fn parse(text: &str) -> Result<DocumentMut, String> {
    text.parse().map_err(|_| format!("{FILE} is no valid TOML"))
}

/// Whether an entry mentions a node as an input or waits for it.
fn names_node(about: &Json, node: &str) -> bool {
    let is_it = |text: &str| text.split('.').next() == Some(node);
    fn any(value: &Json, is_it: &dyn Fn(&str) -> bool) -> bool {
        match value {
            Json::String(text) => is_it(text),
            Json::Array(values) => values.iter().any(|value| any(value, is_it)),
            Json::Object(values) => values.values().any(|value| any(value, is_it)),
            _ => false,
        }
    }
    let wires = ["inputs", "after"].into_iter();
    wires
        .filter_map(|key| about.get(key))
        .any(|value| any(value, &is_it))
}

fn plain_table(document: &DocumentMut, part: &str) -> BTreeMap<String, Json> {
    let table = document.get(part).and_then(Item::as_table_like);
    let entries = table.into_iter().flat_map(|table| table.iter());
    entries
        .map(|(name, item)| (name.to_owned(), plain(item)))
        .collect()
}

/// The same for two ways of writing the same thing.
fn plain(item: &Item) -> Json {
    match item {
        Item::None => Json::Null,
        Item::Value(value) => plain_value(value),
        Item::Table(table) => plain_entries(table),
        Item::ArrayOfTables(tables) => tables.iter().map(|table| plain_entries(table)).collect(),
    }
}

fn plain_entries(table: &dyn TableLike) -> Json {
    let entries = table.iter();
    let entries = entries.map(|(name, item)| (name.to_owned(), plain(item)));
    Json::Object(entries.collect())
}

fn plain_value(value: &Value) -> Json {
    match value {
        Value::String(text) => json!(text.value()),
        Value::Boolean(value) => json!(value.value()),
        Value::Array(values) => values.iter().map(plain_value).collect(),
        Value::InlineTable(table) => plain_entries(table),
        // As written, because `1e-5` and `0.00001` differ to some programs.
        Value::Integer(_) | Value::Float(_) | Value::Datetime(_) => {
            let mut bare = value.clone();
            bare.decor_mut().clear();
            json!({ "": bare.to_string() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "# The taxi project\n[project]\nname = \"taxi\"\nformat = 1\n\n\
        # All trips of 2025\n[nodes.trips]\ndata = \"trips.csv\" # from the city\n\n\
        # Slow!\n[nodes.near]\ncode = \"near.sql\"\ninputs = [\"trips\"]\n\n\
        [nodes.near.limits]\ntime = \"1h\"\n\n\
        # The last one\n[nodes.zones]\ncode = \"zones.sql\"\ninputs = [\"near\"]\n";

    fn set_of(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn take(own: &str, from: &str, nodes: &[&str]) -> String {
        put_together(own, from, &BTreeSet::new(), &set_of(nodes)).expect("fits")
    }

    #[test]
    fn a_step_goes_to_the_place_where_it_was() {
        let from = "[project]\nname = \"other\"\nformat = 1\n\
            [nodes.zones]\ncode = \"new.sql\"\ninputs = [\"grid\"]\n\
            [nodes.grid]\ncode = \"grid.sql\"\ninputs = [\"near\"]\n\
            # Quick now\n[nodes.near]\ncode = \"near.sql\"\ninputs = [\"trips\"]\nsave = true\n\
            [nodes.trips]\ndata = \"other.csv\"\n";
        let near = take(OWN, from, &["near"]);
        let expected = OWN.replace("# Slow!", "# Quick now").replace(
            "\"trips\"]\n\n[nodes.near.limits]\ntime = \"1h\"\n",
            "\"trips\"]\nsave = true\n",
        );
        assert_eq!(
            near.replace("\n\n# Quick", "\n# Quick"),
            expected.replace("\n\n# Quick", "\n# Quick")
        );

        let all = take(OWN, from, &["near", "grid", "zones"]);
        for kept in [
            "# The taxi project\n",
            "name = \"taxi\"",
            "# from the city",
            "trips.csv",
        ] {
            assert!(all.contains(kept), "{all}");
        }
        assert!(!all.contains("limits"), "{all}");
        let place = |text: &str| all.find(text).unwrap_or_else(|| panic!("{text} in {all}"));
        assert!(place("[nodes.trips]") < place("[nodes.near]"));
        assert!(place("[nodes.near]") < place("[nodes.zones]"));
        assert!(place("[nodes.zones]") < place("[nodes.grid]"));
    }

    #[test]
    fn a_step_can_go_and_every_way_of_writing_works() {
        let gone = take(OWN, "[nodes]\n", &["zones"]);
        assert!(
            !gone.contains("zones") && gone.contains("[nodes.near.limits]"),
            "{gone}"
        );
        let inline = "nodes = { a = { code = \"a.sql\" }, b = { code = \"b.sql\" } }\n";
        let dotted = "[nodes]\na.code = \"a.sql\"\nb.code = \"b.sql\"\n";
        let table =
            "[nodes.a]\ncode = \"new.sql\"\nsettings = { x = 1.50 }\n[nodes.b]\ncode = \"b.sql\"\n";
        for own in [inline, dotted, table] {
            for from in [inline, dotted, table] {
                let from = from.replace("a.sql", "other.sql");
                // Either it fits or it says that it does not, and never something else.
                if let Ok(text) = put_together(own, &from, &BTreeSet::new(), &set_of(&["a"])) {
                    let nodes = |text: &str| plain_table(&parse(text).expect("valid"), NODES);
                    assert_eq!(nodes(&text)["a"], nodes(&from)["a"], "{text}");
                    assert_eq!(nodes(&text)["b"], nodes(own)["b"], "{text}");
                }
            }
        }
        assert!(take(table, &table.replace("new", "newer"), &["a"]).contains("x = 1.50"));
    }

    #[test]
    fn a_connection_comes_along() {
        let from = "[connections.shop]\ntype = \"postgres\"\n[nodes.a]\ncode = \"a.sql\"\nconnection = \"shop\"\n";
        let text = put_together(OWN, from, &set_of(&["shop"]), &set_of(&["a"])).expect("fits");
        assert!(
            text.contains("[connections.shop]\ntype = \"postgres\"\n"),
            "{text}"
        );
        assert!(text.contains("[nodes.a]\n"), "{text}");
    }
}
