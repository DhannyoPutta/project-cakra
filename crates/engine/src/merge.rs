//! Decides which SQL steps run inside the query of a later step, so that a
//! filter in the later one reduces what the first one reads. Also says how often
//! their work is repeated by that.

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

/// How often the work of a merged step is done in the query of a step that takes it along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Repeats {
    /// How often DuckDB goes through its data.
    pub copies: f64,
    /// How often DuckDB plans it, and looks into its files for that. See `repeats`.
    pub plans: f64,
}

impl Repeats {
    /// DuckDB plans the query of a step by itself once for each view of ours, one around
    /// its input and one around its SQL, and once to save its result.
    pub const ALONE: Self = Self {
        copies: 1.0,
        plans: 3.0,
    };
}

/// For each merged step, the steps that take it along and how often each of them repeats it.
///
/// Every step has two views, and making a view plans everything below it again. So a step
/// inside another is planned for its own two views, for the one that the other step reads it
/// with, and then as often as the other step itself.
pub(crate) fn repeats(
    nodes: &[Node],
    code: &BTreeMap<String, Code>,
    merged: &Merged,
) -> BTreeMap<String, Vec<(String, Repeats)>> {
    let mut inside: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (step, ends) in merged {
        for end in ends {
            inside.entry(end).or_default().insert(step);
        }
    }
    let places: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(place, node)| (&node.name[..], place))
        .collect();
    let mut all: BTreeMap<String, Vec<(String, Repeats)>> = BTreeMap::new();
    for (end, steps) in inside {
        let place = |name: &str| places.get(name).copied();
        // The last step comes first, so all readers of a step are known before it.
        let mut order: BTreeSet<usize> = steps.iter().filter_map(|name| place(name)).collect();
        order.extend(place(end));
        // How often each is there, and how often its SQL is planned.
        let mut known: HashMap<&str, (f64, f64)> = HashMap::from([(end, (1.0, 1.0))]);
        for place in order.into_iter().rev() {
            let node = &nodes[place];
            let Some((copies, plans)) = known.get(&node.name[..]).copied() else {
                continue;
            };
            // Once for the view around its SQL.
            let plans = plans + 1.0;
            if node.name != end {
                let repeats = Repeats {
                    copies,
                    plans: plans + 1.0,
                };
                let found = all.entry(node.name.clone()).or_default();
                found.push((end.to_owned(), repeats));
            }
            let reads = code.get(&node.name).map(|code| &code.reads);
            for input in &node.inputs {
                if !steps.contains(&input.node[..]) {
                    continue;
                }
                let times = reads.and_then(|reads| reads.get(&input.name));
                let times = times.copied().unwrap_or(1) as f64;
                let one = known.entry(&input.node).or_default();
                one.0 += times * copies;
                one.1 += 1.0 + times * plans;
            }
        }
    }
    all
}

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
                let inputs = reader.inputs.iter();
                let mut inputs = inputs.filter(|input| input.node == node.name);
                code.get(&reader.name).is_some_and(|code| {
                    // Or it would be taken along by nobody, and never run.
                    !code.needs_saved && inputs.all(|input| code.reads.contains_key(&input.name))
                }) && !reader.has_several_sources()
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
