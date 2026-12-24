//! What decides the data that a step gets: every node before it, and how they are
//! connected. Only the content of data files is left out, because that is the user's own
//! and changes all the time.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::project::{self, Kind, Node, Project};
use crate::version::Version;

/// A project with the versions of its programs, as far as someone read them.
pub(crate) struct Steps<'a> {
    pub project: &'a Project,
    pub versions: BTreeMap<&'a str, Version>,
}

/// The nodes that decide what a step gets.
pub(crate) struct Before<'a> {
    pub nodes: BTreeSet<&'a str>,
    /// Whether answers count, because an input comes from whichever node ran.
    answers: bool,
}

pub(crate) fn before<'a>(project: &'a Project, node: &'a Node) -> Before<'a> {
    let nodes = reach(project, node, false);
    let found = nodes.iter().filter_map(|name| find(project, name));
    // Otherwise an answer decides only whether anything arrives, and not what.
    let answers = found.chain([node]).any(Node::has_several_sources);
    Before {
        nodes: match answers {
            true => reach(project, node, true),
            false => nodes,
        },
        answers,
    }
}

fn reach<'a>(project: &'a Project, node: &'a Node, answers: bool) -> BTreeSet<&'a str> {
    let mut found = BTreeSet::new();
    let mut waiting = vec![node];
    while let Some(next) = waiting.pop() {
        let inputs = next.inputs.iter().map(|input| &input.node[..]);
        // Its own answers decide whether it runs.
        let after = next
            .after
            .iter()
            .filter(|after| answers && after.answer.is_some() && next.name != node.name);
        for name in inputs.chain(after.map(|after| &after.node[..])) {
            if found.insert(name) {
                waiting.extend(find(project, name));
            }
        }
    }
    found
}

pub(crate) fn find<'a>(project: &'a Project, name: &str) -> Option<&'a Node> {
    project.nodes.iter().find(|node| node.name == name)
}

/// Each input with the node and result it comes from.
pub(crate) fn wires(node: &Node) -> BTreeSet<(&str, String)> {
    let from = |node: &str, output: &Option<String>| match output {
        Some(output) => format!("{node}.{output}"),
        None => node.to_owned(),
    };
    let inputs = node.inputs.iter();
    inputs
        .map(|input| (&input.name[..], from(&input.node, &input.output)))
        .collect()
}

impl Steps<'_> {
    /// Those of all programs.
    pub fn ids(&self) -> impl Iterator<Item = String> {
        self.project.nodes.iter().filter_map(|node| self.id(node))
    }

    /// What a yes for this program is about. If it has anything in `allow`, it can take
    /// its data out of the project, so that has to be the same too. `None` if part of it
    /// could not be read.
    pub fn id(&self, node: &Node) -> Option<String> {
        let version = self.versions.get(&node.name[..])?;
        if !may_do_more(node) {
            return Some(version.id.clone());
        }
        let before = before(self.project, node);
        let mut feeds = BTreeMap::new();
        for name in &before.nodes {
            feeds.insert(*name, self.describe(name, &before)?);
        }
        let all = json!({ "program": version.id, "inputs": wires(node), "feeds": feeds });
        Some(blake3::hash(all.to_string().as_bytes()).to_string())
    }

    /// Everything about one node that can change what comes out of it, without the nodes
    /// before it. The SQL is the text that was read when the project was loaded. A run
    /// uses that same text and never the file, so nobody has to look again later.
    pub fn describe(&self, name: &str, before: &Before<'_>) -> Option<Value> {
        let node = find(self.project, name)?;
        let own = match &node.kind {
            // As in a branch, where it is always complete.
            Kind::Data(location) => {
                let folder = &self.project.data_folder;
                json!({ "data": project::complete_location(folder, location).ok()? })
            }
            Kind::Sql { choice, .. } => {
                json!({ "sql": self.project.code[name].text, "choice": choice })
            }
            Kind::Remote(remote) => json!({
                "database": remote.connection,
                "brand": self.project.connections.get(&remote.connection)?.word(),
                "sql": self.project.remote_code[name].text,
                "choice": remote.choice,
            }),
            Kind::Command(command) => json!({
                "program": self.versions.get(name)?.id,
                "gives": command.gives,
                "for each": command.for_each,
            }),
        };
        let after = node.after.iter().filter(|_| before.answers);
        let after: BTreeSet<_> = after
            .filter_map(|after| Some((&after.node, after.answer?.to_string())))
            .collect();
        Some(json!({ "is": own, "inputs": wires(node), "after": after }))
    }
}

/// Whether a program has anything in `allow`.
pub(crate) fn may_do_more(node: &Node) -> bool {
    matches!(&node.kind, Kind::Command(command) if !command.allow.words().is_empty())
}
