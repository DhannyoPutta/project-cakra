//! What a project consists of, as far as a branch can change it, and how the changes of
//! some steps get from the branch into the project.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use toml_edit::{Decor, DocumentMut, Item, Table, TableLike, Value};

use super::pages::{self, is_page};
use crate::approval::visible;
use crate::files::{self, Belongs, Content};
use crate::manifest::FILE;
use crate::project::{Kind, Node, Project};
use crate::python::FOR_PYTHON;
use crate::recipe;
use crate::store::if_exists;

/// The parts of the project file that steps are made of.
const NODES: &str = "nodes";
const CONNECTIONS: &str = "connections";

/// A project at one moment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Side {
    /// What the project file says about each node, without comments and the order.
    nodes: BTreeMap<String, Json>,
    connections: BTreeMap<String, Json>,
    /// The comments in and above each node and connection, by its part of the file and its
    /// name.
    #[serde(default)]
    comments: BTreeMap<String, String>,
    /// Each file that a node names, also those in folders.
    files: BTreeMap<String, Content>,
    /// The files of each node, and its connection. A view and a story are here too, with their
    /// own file as the name.
    parts: BTreeMap<String, Parts>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Parts {
    files: BTreeSet<String>,
    connection: Option<String>,
}

/// What the nodes that change bring into a project, as far as a person can see it: what
/// the project file says about them and their connections, the comments there, and their
/// files.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Brought {
    /// Nothing for one that goes.
    nodes: BTreeMap<String, Option<Json>>,
    connections: BTreeMap<String, Json>,
    comments: BTreeMap<String, String>,
    files: BTreeMap<String, Content>,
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
    /// Ends when nobody pays for the project any more.
    pub fn read(project: &Project) -> Result<Self, String> {
        let folder = &project.folder;
        let text = read(&folder.join(FILE), FILE)?;
        let document = parse(&text)?;
        let mut side = Self {
            nodes: plain_table(&document, NODES),
            connections: plain_table(&document, CONNECTIONS),
            comments: comments(&document),
            ..Self::default()
        };
        // Several steps can use the same folder.
        let mut known: BTreeMap<String, Vec<(String, Content)>> = BTreeMap::new();
        for node in &project.nodes {
            let mut parts = Parts::default();
            if let Kind::Remote(remote) = &node.kind {
                parts.connection = Some(remote.connection.clone());
            }
            for name in names(folder, node) {
                let name = files::inside(&name)?.join("/");
                if !known.contains_key(&name) {
                    let found = contents(project, &name)
                        .map_err(|error| format!("could not read `{name}`: {error}"))?;
                    known.insert(name.clone(), found);
                }
                for (file, content) in &known[&name] {
                    parts.files.insert(file.clone());
                    side.files.insert(file.clone(), content.clone());
                }
            }
            side.parts.insert(node.name.clone(), parts);
        }
        for page in pages::of(project) {
            // No step needs it, so one that cannot be read is only left out.
            let Ok(found) = contents(project, &page) else {
                continue;
            };
            // Nobody starts a text.
            let found = found.into_iter();
            side.files
                .extend(found.map(|(file, content)| (file, content.without_starts())));
            let parts = Parts {
                files: BTreeSet::from([page.clone()]),
                connection: None,
            };
            side.parts.insert(page, parts);
        }
        Ok(side)
    }

    /// Whether this folder has the same files. It also finds out if its steps have mistakes,
    /// so that `read` has no project to look at.
    pub fn is_in(&self, folder: &Path) -> bool {
        let text = read(&folder.join(FILE), FILE);
        let is_same = text.and_then(|text| parse(&text)).is_ok_and(|document| {
            plain_table(&document, NODES) == self.nodes
                && plain_table(&document, CONNECTIONS) == self.connections
        });
        let mut files = self.files.iter();
        is_same
            && files.all(|(file, content)| {
                let found = Content::read(&folder.join(file), &mut |_| Ok(()));
                found.is_ok_and(|found| found == *content)
            })
    }

    /// The views and stories.
    pub fn pages(&self) -> impl Iterator<Item = &String> {
        self.parts.keys().filter(|name| is_page(name))
    }

    /// Whether this is what was saved as `saved`. An older one has no views and stories.
    pub fn fits(mut self, saved: &Self) -> bool {
        if saved.pages().next().is_none() {
            let pages: Vec<String> = self.pages().cloned().collect();
            pages.iter().for_each(|page| drop(self.parts.remove(page)));
            self.files.retain(|file, _| saved.files.contains_key(file));
        }
        self == *saved
    }

    /// The nodes that are not as in `base`, also those that only one of them has, and the views
    /// and stories. Of these, one that only `base` has counts for nothing: nobody proposes to
    /// delete it, and the user keeps it.
    pub fn changed(&self, base: &Self) -> BTreeSet<String> {
        let names = self.nodes.keys().chain(base.nodes.keys());
        let names = names.chain(self.pages());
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

    /// What the nodes bring that are not as in `base`.
    pub fn brings(&self, base: &Self) -> Brought {
        fn some<T: Clone>(
            from: &BTreeMap<String, T>,
            names: impl Iterator<Item = String>,
        ) -> BTreeMap<String, T> {
            let found = names.filter_map(|name| Some((name.clone(), from.get(&name)?.clone())));
            found.collect()
        }
        let changed = self.changed(base);
        let connections = self.connections_of(&changed);
        let parts = changed.iter().filter_map(|node| self.parts.get(node));
        let files = parts.flat_map(|parts| parts.files.iter().cloned());
        let entries = changed.iter().map(|node| entry(NODES, node));
        let entries = entries.chain(connections.iter().map(|name| entry(CONNECTIONS, name)));
        let nodes = changed.iter();
        let nodes = nodes.map(|node| (node.clone(), self.nodes.get(node).cloned()));
        Brought {
            nodes: nodes.collect(),
            connections: some(&self.connections, connections.iter().cloned()),
            comments: some(&self.comments, entries),
            files: some(&self.files, files),
        }
    }

    /// Whether each part of a node is as in one of the two.
    pub fn is_a_mix_of(&self, sides: [&Self; 2], node: &str) -> bool {
        let is_known =
            |of: &dyn Fn(&Self) -> Option<String>| sides.iter().any(|side| of(side) == of(self));
        let is_known_file = |file: &String| {
            let mut sides = sides.iter();
            sides.any(|side| side.files.get(file) == self.files.get(file))
        };
        let sides = sides.iter().copied().chain([self]);
        let parts = sides.filter_map(|side| side.parts.get(node));
        let (mut files, mut connections) = (BTreeSet::new(), BTreeSet::new());
        for parts in parts {
            files.extend(&parts.files);
            connections.extend(&parts.connection);
        }
        let text = |json: Option<&Json>| json.map(Json::to_string);
        is_known(&|side| text(side.nodes.get(node)))
            && files.iter().all(|file| is_known_file(file))
            && connections
                .iter()
                .all(|name| is_known(&|side| text(side.connections.get(*name))))
    }

    pub fn connections_of(&self, nodes: &BTreeSet<String>) -> BTreeSet<String> {
        let parts = nodes.iter().filter_map(|node| self.parts.get(node));
        parts.filter_map(|parts| parts.connection.clone()).collect()
    }

    /// Whether it has this step, view or story.
    pub fn has(&self, node: &str) -> bool {
        self.nodes.contains_key(node) || is_page(node) && self.parts.contains_key(node)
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

    /// Whether a file can be started as a program, if anybody knows that.
    pub fn starts(&self, file: &str) -> Option<bool> {
        self.files.get(file)?.starts()
    }

    /// The files of the user in the folders that these nodes use, if this one does not have
    /// them. `there` is the project of this one, and `own` the folder of the user.
    pub fn stay(
        &self,
        there: &Project,
        own: &Path,
        taken: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>, String> {
        let mut stay = BTreeSet::new();
        for node in there.nodes.iter().filter(|it| taken.contains(&it.name)) {
            for name in names(&there.folder, node) {
                let name = files::inside(&name)?.join("/");
                if !own.join(&name).is_dir() {
                    continue;
                }
                let entries = files::entries(&own.join(&name));
                let entries = entries
                    .map_err(|error| format!("could not read `{}`: {error}", visible(&name)))?;
                let entries = entries.into_iter().filter(|(file, _)| !file.ends_with('/'));
                let entries = entries.map(|(file, _)| format!("{name}/{file}"));
                let known = &self.parts.get(&node.name).ok_or("the step is gone")?.files;
                stay.extend(entries.filter(|file| !known.contains(file)));
            }
        }
        Ok(stay)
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

    /// What the user did that these nodes would overwrite. `own` is `project` now, and its
    /// folder says what else is there.
    pub fn conflict(
        &self,
        base: &Self,
        own: &Self,
        project: &Project,
        taken: &BTreeSet<String>,
    ) -> io::Result<Option<Conflict>> {
        let changed = |step: &str, file: &str| {
            let (step, file) = (step.to_owned(), file.to_owned());
            Ok(Some(Conflict::Changed { step, file }))
        };
        for node in taken {
            let (then, now) = (base.nodes.get(node), own.nodes.get(node));
            if now != then && now != self.nodes.get(node) {
                return changed(node, FILE);
            }
            let connection = self
                .parts
                .get(node)
                .and_then(|parts| parts.connection.as_ref());
            if let Some(name) = connection {
                let (then, now) = (base.connections.get(name), own.connections.get(name));
                if now != then && now != self.connections.get(name) {
                    return changed(node, FILE);
                }
            }
            for file in self.files_to_take(base, &BTreeSet::from([node.clone()])) {
                let path = project.folder.join(file);
                refuse_secret(project, file)?;
                if let Some(file) = in_the_way(&project.folder, file) {
                    let step = node.clone();
                    return Ok(Some(Conflict::Unused { step, file }));
                }
                let mut heed = |_| project.scout.go_on();
                let now = match if_exists(fs::symlink_metadata(&path))? {
                    None => None,
                    Some(_) if path.is_file() => Some(Content::read(&path, &mut heed)?),
                    // A folder, or a link to nothing. No file is like that, and what is in
                    // a folder can be hidden.
                    Some(_) => Some(Content::no_file()),
                };
                if now.as_ref() == base.files.get(file) || now.as_ref() == self.files.get(file) {
                    continue;
                }
                let is_used = base.files.contains_key(file) || own.files.contains_key(file);
                return match is_used {
                    true => changed(node, file),
                    false => Ok(Some(Conflict::Unused {
                        step: node.clone(),
                        file: file.clone(),
                    })),
                };
            }
        }
        Ok(None)
    }

    /// The same project after it got these nodes from `there`.
    pub fn with(&self, there: &Self, taken: &BTreeSet<String>) -> Self {
        let mut side = self.clone();
        fn put<T: Clone>(to: &mut BTreeMap<String, T>, from: &BTreeMap<String, T>, name: &str) {
            match from.get(name) {
                Some(value) => to.insert(name.to_owned(), value.clone()),
                None => to.remove(name),
            };
        }
        for node in taken {
            put(&mut side.nodes, &there.nodes, node);
            put(&mut side.parts, &there.parts, node);
            let entry = entry(NODES, node);
            put(&mut side.comments, &there.comments, &entry);
            let Some(parts) = there.parts.get(node) else {
                continue;
            };
            for file in &parts.files {
                put(&mut side.files, &there.files, file);
            }
            if let Some(name) = &parts.connection {
                put(&mut side.connections, &there.connections, name);
            }
        }
        side
    }

    /// Forgets the files that only `there` has for these nodes, unless something in `now`
    /// uses them. `own` is from before the nodes came.
    pub fn forget_new(&mut self, there: &Self, own: &Self, now: &Self, nodes: &BTreeSet<String>) {
        let parts = nodes.iter().filter_map(|node| there.parts.get(node));
        for file in parts.flat_map(|parts| &parts.files) {
            if !own.files.contains_key(file) && !now.files.contains_key(file) {
                self.files.remove(file);
            }
        }
    }

    /// The nodes that use one of these files and are not among `taken`, each with the file.
    pub fn others_with(
        &self,
        files: &BTreeSet<&str>,
        taken: &BTreeSet<String>,
    ) -> Vec<(String, String)> {
        let others = self.parts.iter().filter(|(node, _)| !taken.contains(*node));
        let others = others.filter_map(|(node, parts)| {
            let file = parts.files.iter().find(|file| files.contains(&file[..]))?;
            Some((node.clone(), file.clone()))
        });
        others.collect()
    }
}

/// The part of the path of a file that should be a folder, and is something else.
fn in_the_way(folder: &Path, file: &str) -> Option<String> {
    let ends = file.match_indices('/').map(|(end, _)| &file[..end]);
    let is_other = |part: &&str| {
        let found = fs::metadata(folder.join(part));
        found.is_ok_and(|found| !found.is_dir())
    };
    ends.into_iter().find(is_other).map(str::to_owned)
}

/// Something of the user that a step of an agent would overwrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conflict {
    /// The user changed this file after the branch began.
    Changed { step: String, file: String },
    /// The step is about to make this file, and there is one already. No step of the
    /// project uses it.
    Unused { step: String, file: String },
}

/// The project file `own` with what `from` says about these nodes. Everything else in it
/// stays as it is, with its comments and its kind of line ends. Of the nodes, the comments
/// that the user changed after `base` stay.
pub(crate) fn put_together(
    own_text: &str,
    from: &str,
    base: &Side,
    connections: &BTreeSet<String>,
    nodes: &BTreeSet<String>,
) -> Result<String, String> {
    let (mut own, from) = (parse(own_text)?, parse(from)?);
    let comments = comments(&own);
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
                    let entry = entry(part, name);
                    let is_own = comments.get(&entry) != base.comments.get(&entry);
                    match to.get_mut(name).filter(|_| is_own) {
                        Some(old) => blend(old, new),
                        None => set(to, name, new.clone()),
                    }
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
        true => Ok(with_ends_of(own_text, text)),
        false => Err(format!(
            "{FILE} is written in a way that the changes cannot be put into"
        )),
    }
}

/// `text` with the line ends of `own`, and with the mark that some editors put at the
/// start. What was parsed has none of both.
pub(crate) fn with_ends_of(own: &str, text: String) -> String {
    const MARK: char = '\u{feff}';
    let mut text = text.replace("\r\n", "\n");
    let windows = own.matches("\r\n").count();
    if windows * 2 > own.matches('\n').count() {
        text = text.replace('\n', "\r\n");
    }
    if own.starts_with(MARK) && !text.starts_with(MARK) {
        text.insert(0, MARK);
    }
    text
}

/// Gives an entry what `new` says, and keeps its own comments. What is the same in both
/// stays as it is written.
fn blend(old: &mut Item, new: &Item) {
    if plain(old) == plain(new) {
        return;
    }
    if let (Some(old), Some(new)) = (old.as_table_mut(), new.as_table()) {
        let names: Vec<String> = old.iter().map(|(name, _)| name.to_owned()).collect();
        for name in names.iter().filter(|name| !new.contains_key(name)) {
            old.remove(name);
        }
        for (name, new) in new.iter() {
            match old.get_mut(name) {
                Some(old) => blend(old, new),
                None => set(old, name, new.clone()),
            }
        }
        return;
    }
    let mut new = new.clone();
    if let (Some(old), Some(new)) = (old.as_value(), new.as_value_mut()) {
        *new.decor_mut() = old.decor().clone();
    }
    *old = new;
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

/// An agent chooses the names of its files and what is in them. If those were compared with
/// a file of the user that it may not see, it could guess until they are the same. Only
/// where `file` leads counts, and not whether anything is there, because nobody should
/// learn that either.
fn refuse_secret(project: &Project, file: &str) -> io::Result<()> {
    let scout = &project.scout;
    if !scout.is_for_agent() {
        return Ok(());
    }
    let refused = |why: &str| {
        let shown = visible(file);
        Err(io::Error::other(format!(
            "`{shown}` {why}, so choose another name"
        )))
    };
    if !scout.may_look(&project.folder.join(file), &project.folder)? {
        return refused("would be outside the project, because a link in the project leads there");
    }
    if scout.is_hidden_place(&project.folder, file)? {
        return refused("leads to something hidden in the project");
    }
    Ok(())
}

fn contents(project: &Project, name: &str) -> io::Result<Vec<(String, Content)>> {
    let path = project.folder.join(name);
    // Below `/mnt/c`, Linux says that every file can be started, also this one.
    let file = fs::metadata(project.folder.join(FILE)).ok();
    let is_known = file.and_then(|file| files::starts(&file)) != Some(true);
    let content = |hash: String, path: &Path| {
        let content = Content::with(hash, path)?;
        Ok::<_, io::Error>(match is_known {
            true => content,
            false => content.without_starts(),
        })
    };
    let (hash, tree) = files::read_with(&path, Belongs::ToUser, &mut |_| project.scout.go_on())?;
    let Some(tree) = tree else {
        return Ok(vec![(name.to_owned(), content(hash, &path)?)]);
    };
    let files = tree.0.into_iter().filter(|(file, _)| !file.ends_with('/'));
    let files = files.map(|(file, hash)| {
        let content = content(hash, &path.join(&file))?;
        Ok((format!("{name}/{file}"), content))
    });
    files.collect()
}

fn read(path: &Path, name: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("could not read `{name}`: {error}"))
}

/// The message repeats nothing of the file, because that could be a password.
pub(crate) fn parse(text: &str) -> Result<DocumentMut, String> {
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

/// How a node or connection is called in `Side::comments`.
fn entry(part: &str, name: &str) -> String {
    format!("{part}.{name}")
}

/// The comments of every node and connection. Those above its name are among them.
fn comments(document: &DocumentMut) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for part in [NODES, CONNECTIONS] {
        let table = document.get(part).and_then(Item::as_table_like);
        for (name, item) in table.into_iter().flat_map(|table| table.iter()) {
            let mut found = Vec::new();
            if let Some(key) = table.and_then(|table| table.key(name)) {
                add_comments(&mut found, key.leaf_decor());
            }
            comments_of(item, &mut found);
            if !found.is_empty() {
                all.insert(entry(part, name), found.join("\n"));
            }
        }
    }
    all
}

fn add_comments(found: &mut Vec<String>, decor: &Decor) {
    let texts = [decor.prefix(), decor.suffix()].into_iter().flatten();
    for text in texts.filter_map(|text| text.as_str()) {
        let lines = text.lines().map(str::trim);
        let lines = lines.filter(|line| line.starts_with('#'));
        found.extend(lines.map(str::to_owned));
    }
}

fn comments_of(item: &Item, found: &mut Vec<String>) {
    match item {
        Item::None => {}
        Item::Value(value) => comments_of_value(value, found),
        Item::Table(table) => {
            add_comments(found, table.decor());
            for (name, item) in table.iter() {
                if let Some(key) = table.key(name) {
                    add_comments(found, key.leaf_decor());
                }
                comments_of(item, found);
            }
        }
        Item::ArrayOfTables(tables) => {
            for table in tables.iter() {
                comments_of(&Item::Table(table.clone()), found);
            }
        }
    }
}

fn comments_of_value(value: &Value, found: &mut Vec<String>) {
    add_comments(found, value.decor());
    if let Value::Array(values) = value {
        values
            .iter()
            .for_each(|value| comments_of_value(value, found));
        let end = values.trailing().as_str().unwrap_or_default();
        add_comments(found, &Decor::new(end, ""));
    }
}

pub(crate) fn plain_table(document: &DocumentMut, part: &str) -> BTreeMap<String, Json> {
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

    /// The project when the branch began.
    fn base() -> Side {
        Side {
            comments: comments(&parse(OWN).expect("valid")),
            ..Side::default()
        }
    }

    fn take(own: &str, from: &str, nodes: &[&str]) -> String {
        put_together(own, from, &base(), &BTreeSet::new(), &set_of(nodes)).expect("fits")
    }

    /// Proposals from before views and stories were a part of them are not damaged because of it.
    #[test]
    fn an_older_side_without_views_is_still_the_same() {
        let folder = tempfile::tempdir().expect("folder");
        std::fs::create_dir(folder.path().join("views")).expect("a folder");
        let text = OWN.split("[nodes.near.limits]").next().expect("a start");
        for (file, text) in [
            ("cakrawala.toml", text),
            ("trips.csv", "a\n1\n"),
            ("near.sql", "SELECT a FROM trips\n"),
            ("views/week.toml", "title = \"Week\"\n"),
        ] {
            std::fs::write(folder.path().join(file), text).expect("write");
        }
        let project = crate::project::load(folder.path()).expect("valid");
        let read = || Side::read(&project).expect("readable");
        assert_eq!(read().pages().collect::<Vec<_>>(), ["views/week.toml"]);
        let mut older = read();
        older.parts.remove("views/week.toml");
        older.files.remove("views/week.toml");
        assert!(read().fits(&older) && read().fits(&read()));
        // One that knows of some was made with all of them.
        let parts = Parts::default();
        older.parts.insert("views/other.toml".to_owned(), parts);
        assert!(!read().fits(&older));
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
                if let Ok(text) =
                    put_together(own, &from, &base(), &BTreeSet::new(), &set_of(&["a"]))
                {
                    let nodes = |text: &str| plain_table(&parse(text).expect("valid"), NODES);
                    assert_eq!(nodes(&text)["a"], nodes(&from)["a"], "{text}");
                    assert_eq!(nodes(&text)["b"], nodes(own)["b"], "{text}");
                }
            }
        }
        assert!(take(table, &table.replace("new", "newer"), &["a"]).contains("x = 1.50"));
    }

    /// Only those from after the branch began. The others say what the old step did.
    #[test]
    fn a_comment_that_the_user_wrote_later_stays() {
        let from = OWN
            .replace("# Slow!", "# Quick now")
            .replace("\"1h\"", "\"1min\"")
            .replace("\"near.sql\"", "\"new.sql\"\nsave = true");
        assert_eq!(take(OWN, &from, &["near"]), from);
        for (mine, with) in [
            ("# Slow!\n", "# Slow!\n# Ask Budi before changing it\n"),
            ("\"near.sql\"\n", "\"near.sql\" # as in the report\n"),
            ("time = \"1h\"\n", "# the nights are long\ntime = \"1h\"\n"),
        ] {
            let own = OWN.replace(mine, with);
            let both = take(&own, &from, &["near"]);
            let comment = with.rsplit_once('#').map(|(_, it)| it.lines().next());
            let comment = comment.flatten().expect("a comment");
            assert!(both.contains(comment), "{both}");
            assert!(!both.contains("# Quick now"), "{both}");
            let nodes = |text: &str| plain_table(&parse(text).expect("valid"), NODES);
            assert_eq!(nodes(&both), nodes(&from), "{both}");
        }
    }

    #[test]
    fn line_ends_stay_as_they_are() {
        let from = OWN.replace("near.sql", "new.sql");
        let windows = |text: &str| text.replace('\n', "\r\n");
        assert_eq!(take(&windows(OWN), &from, &["near"]), windows(&from));
        assert_eq!(take(OWN, &windows(&from), &["near"]), from);
        let marked = |text: &str| format!("\u{feff}{}", windows(text));
        assert_eq!(take(&marked(OWN), &from, &["near"]), marked(&from));
    }

    #[test]
    fn a_connection_comes_along() {
        let from = "[connections.shop]\ntype = \"postgres\"\n[nodes.a]\ncode = \"a.sql\"\nconnection = \"shop\"\n";
        let text =
            put_together(OWN, from, &base(), &set_of(&["shop"]), &set_of(&["a"])).expect("fits");
        assert!(
            text.contains("[connections.shop]\ntype = \"postgres\"\n"),
            "{text}"
        );
        assert!(text.contains("[nodes.a]\n"), "{text}");
    }
}
