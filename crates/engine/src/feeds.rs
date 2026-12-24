//! What decides the data that a step gets, and whether it runs: every node before it, and
//! how they are connected. Only the content of data files is left out, because that is
//! the user's own and changes all the time.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::project::{self, Kind, Node, Project};
use crate::version::{Shown, Version};

/// A project with the versions of its programs, as far as someone read them.
pub(crate) struct Steps<'a> {
    pub project: &'a Project,
    pub versions: BTreeMap<&'a str, Version>,
    /// The files and packages of the same programs, as they are shown.
    pub seen: BTreeMap<&'a str, (Vec<Shown>, Vec<String>)>,
    pub has_sandbox: bool,
    /// The programs that read something hidden.
    pub hidden: BTreeSet<String>,
}

/// The nodes that decide what a step gets, and whether it runs at all: the check that
/// stops an upload is a part of what the user agreed to. So everything that it waits for
/// counts, and also what the steps before it wait for.
pub(crate) fn before<'a>(project: &'a Project, node: &'a Node) -> BTreeSet<&'a str> {
    reach(project, node, true)
}

/// Only those whose data can get to it.
pub(crate) fn data_before<'a>(project: &'a Project, node: &'a Node) -> BTreeSet<&'a str> {
    reach(project, node, false)
}

fn reach<'a>(project: &'a Project, node: &'a Node, waits: bool) -> BTreeSet<&'a str> {
    let mut found = BTreeSet::new();
    let mut waiting = vec![node];
    while let Some(next) = waiting.pop() {
        let inputs = next.inputs.iter().map(|input| &input.node[..]);
        let after = next.after.iter().filter(|_| waits);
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

/// Everything that a step waits for, as `node` or `node.yes`.
pub(crate) fn waits(node: &Node) -> BTreeSet<String> {
    let after = node.after.iter().map(|after| match after.answer {
        Some(answer) => format!("{}.{answer}", after.node),
        None => after.node.clone(),
    });
    after.collect()
}

impl Steps<'_> {
    /// Those of all programs.
    pub fn ids(&self) -> impl Iterator<Item = String> {
        self.project.nodes.iter().filter_map(|node| self.id(node))
    }

    /// Whether a yes for this program is also about what it gets. If it has anything in
    /// `allow`, or there is no sandbox, it can take that out of the project. If it reads
    /// something hidden, whoever chooses what it gets could make it tell more than it should.
    pub fn counts_inputs(&self, node: &Node) -> bool {
        may_do_more(node, self.has_sandbox) || self.hidden.contains(&node.name)
    }

    /// What a yes for this program is about. If its inputs count, everything that decides
    /// what it gets has to be the same too, and what can stop it. `None` if part of it
    /// could not be read.
    pub fn id(&self, node: &Node) -> Option<String> {
        let version = self.versions.get(&node.name[..])?;
        let command = match &node.kind {
            Kind::Command(command) if self.counts_inputs(node) => command,
            _ => return Some(version.id.clone()),
        };
        let mut feeds = BTreeMap::new();
        for name in before(self.project, node) {
            feeds.insert(name, self.describe(name)?);
        }
        let all = json!({
            "program": version.id,
            "gives": command.gives,
            "for each": command.for_each,
            "inputs": wires(node),
            "after": waits(node),
            "feeds": feeds,
        });
        Some(blake3::hash(all.to_string().as_bytes()).to_string())
    }

    /// Everything about one node that can change what comes out of it, without the nodes
    /// before it. The SQL is the text that was read when the project was loaded. A run
    /// uses that same text and never the file, so nobody has to look again later.
    pub fn describe(&self, name: &str) -> Option<Value> {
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
        Some(json!({ "is": own, "inputs": wires(node), "after": waits(node) }))
    }
}

/// Whether a program could take out what it gets. Without a sandbox, each of them could.
pub(crate) fn may_do_more(node: &Node, has_sandbox: bool) -> bool {
    matches!(&node.kind, Kind::Command(command) if !has_sandbox || !command.allow.words().is_empty())
}
