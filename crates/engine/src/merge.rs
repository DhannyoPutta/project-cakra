//! Decides which SQL steps run inside the query of a later step, so that a
//! filter in the later one reduces what the first one reads.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::project::{Code, Kind, Node};

/// How often the work of one step may be repeated before its result is saved
/// after all. Without a limit it doubles with every step that reads the one
/// before it twice.
pub(crate) const MOST_COPIES: usize = 10;

/// How many steps can be inside each other. DuckDB refuses SQL that is nested
/// too deeply, and each step may have subqueries of its own.
pub(crate) const MOST_NESTED: usize = 20;

/// The steps that run inside others, and the ones they end up in.
pub(crate) type Merged = BTreeMap<String, Vec<String>>;

/// What happens to one merged step.
struct Place {
    /// How often its work is done.
    copies: usize,
    /// How many steps it is inside of, at most.
    nested: usize,
    /// The positions of the steps that do run.
    inside: BTreeSet<usize>,
}

/// Decides what to merge. Expects the nodes in run order. Data for which
/// `may_change` is true can be different each time it is read.
pub(crate) fn merged(
    nodes: &[Node],
    code: &BTreeMap<String, Code>,
    may_change: impl Fn(&str) -> bool,
) -> Merged {
    let mut readers: HashMap<&str, Vec<&Node>> = HashMap::new();
    let mut waited_for = BTreeSet::new();
    for node in nodes {
        // A node with two inputs from the same step appears twice.
        for input in &node.inputs {
            readers.entry(&input.node).or_default().push(node);
        }
        waited_for.extend(node.after.iter().map(|after| &after.node));
    }

    // The last step comes first, because a step depends on what happens to its
    // readers.
    let mut merged: BTreeMap<&str, Place> = BTreeMap::new();
    for node in nodes.iter().rev() {
        let Some(readers) = readers.get(&node.name[..]) else {
            continue;
        };
        if let Kind::Remote(remote) = &node.kind {
            // The database cannot save anything, so whoever reads it there takes
            // it along anyway. Only others need its result.
            let is_free = !remote.save
                && node.after.is_empty()
                && !waited_for.contains(&node.name)
                && readers.iter().all(|reader| {
                    matches!(reader.kind, Kind::Remote(_)) && !reader.has_several_sources()
                });
            if is_free {
                let ends = |reader: &&Node| match merged.get(&reader.name[..]) {
                    Some(outer) => outer.inside.clone(),
                    None => nodes
                        .iter()
                        .position(|node| node.name == reader.name)
                        .into_iter()
                        .collect(),
                };
                let inside = readers.iter().flat_map(ends).collect();
                let place = Place {
                    copies: 1,
                    nested: 1,
                    inside,
                };
                merged.insert(&node.name, place);
            }
            continue;
        }
        let is_free = matches!(node.kind, Kind::Sql { save: false, .. })
            && code[&node.name].varies.is_empty()
            // Whoever waits for a step needs it to have an end of its own.
            && node.after.is_empty()
            // Only a run finds out which of them it reads.
            && !node.has_several_sources()
            && !waited_for.contains(&node.name)
            // Inside another step, nobody could tell how far this one is.
            && node.limits.is_empty()
            && readers.iter().all(|reader| {
                code.get(&reader.name).is_some_and(|code| !code.needs_saved)
                    && !reader.has_several_sources()
            });
        if !is_free {
            continue;
        }
        let mut place = Place {
            copies: 0,
            nested: 1,
            inside: BTreeSet::new(),
        };
        for (index, reader) in nodes.iter().enumerate() {
            let inputs = reader.inputs.iter().filter(|input| input.node == node.name);
            let times = inputs
                .map(|input| code[&reader.name].reads[&input.name])
                .fold(0, usize::saturating_add);
            if times == 0 {
                continue;
            }
            match merged.get(&reader.name[..]) {
                Some(outer) => {
                    let copies = times.saturating_mul(outer.copies);
                    place.copies = place.copies.saturating_add(copies);
                    place.nested = place.nested.max(outer.nested + 1);
                    place.inside.extend(&outer.inside);
                }
                None => {
                    place.copies = place.copies.saturating_add(times);
                    place.inside.insert(index);
                }
            }
        }
        // Every reader has to see the same.
        let most_copies = match node.inputs.iter().any(|input| may_change(&input.node)) {
            true => 1,
            false => MOST_COPIES,
        };
        if place.copies <= most_copies && place.nested <= MOST_NESTED {
            merged.insert(&node.name, place);
        }
    }
    let name = |index: usize| nodes[index].name.clone();
    merged
        .into_iter()
        .map(|(step, place)| {
            (
                step.to_owned(),
                place.inside.into_iter().map(name).collect(),
            )
        })
        .collect()
}
