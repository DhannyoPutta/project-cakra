//! Puts nodes in an order where every node comes after its inputs.

use std::collections::{BTreeMap, BTreeSet};

/// Each node name with the names it reads. Every input must be a key too.
pub type Edges<'a> = BTreeMap<&'a str, Vec<&'a str>>;

/// Names in run order, or one cycle that makes an order impossible.
///
/// Ties are broken by name, so the same graph gives the same order everywhere.
pub fn order<'a>(edges: &Edges<'a>) -> Result<Vec<&'a str>, Vec<&'a str>> {
    let mut waiting: BTreeMap<&str, usize> = edges
        .iter()
        .map(|(name, inputs)| (*name, inputs.len()))
        .collect();
    let mut readers: BTreeMap<&str, Vec<&'a str>> = BTreeMap::new();
    for (name, inputs) in edges {
        for input in inputs {
            readers.entry(input).or_default().push(name);
        }
    }

    let mut ready: BTreeSet<&'a str> = edges
        .iter()
        .filter(|(_, inputs)| inputs.is_empty())
        .map(|(name, _)| *name)
        .collect();
    let mut done = Vec::with_capacity(edges.len());
    while let Some(name) = ready.pop_first() {
        waiting.remove(name);
        done.push(name);
        for reader in readers.get(name).into_iter().flatten() {
            if let Some(count) = waiting.get_mut(reader) {
                *count -= 1;
                if *count == 0 {
                    ready.insert(reader);
                }
            }
        }
    }
    if waiting.is_empty() {
        Ok(done)
    } else {
        Err(find_cycle(edges, &waiting))
    }
}

/// Every node still waiting has an input that is also waiting, so following
/// those inputs must come back to a node already seen.
fn find_cycle<'a>(edges: &Edges<'a>, waiting: &BTreeMap<&str, usize>) -> Vec<&'a str> {
    let mut path: Vec<&'a str> = Vec::new();
    let mut next = edges
        .keys()
        .copied()
        .find(|name| waiting.contains_key(name));
    while let Some(name) = next {
        if let Some(start) = path.iter().position(|seen| *seen == name) {
            path.drain(..start);
            break;
        }
        path.push(name);
        next = edges[name]
            .iter()
            .copied()
            .find(|input| waiting.contains_key(input));
    }
    path.reverse();
    path
}

/// The number of nodes on the longest chain. `order` must come from `order()`.
pub fn depth(edges: &Edges<'_>, order: &[&str]) -> usize {
    let mut depths: BTreeMap<&str, usize> = BTreeMap::new();
    for name in order {
        let above = edges[name]
            .iter()
            .map(|input| depths[input])
            .max()
            .unwrap_or(0);
        depths.insert(name, above + 1);
    }
    depths.into_values().max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_come_first_and_ties_go_by_name() {
        let edges = Edges::from([
            ("a_last", vec!["left", "right"]),
            ("left", vec!["source"]),
            ("right", vec!["source"]),
            ("source", vec![]),
        ]);
        let order = order(&edges).expect("no cycle");
        assert_eq!(order, ["source", "left", "right", "a_last"]);
        assert_eq!(depth(&edges, &order), 3);
    }

    #[test]
    fn a_cycle_is_reported_without_the_nodes_after_it() {
        let edges = Edges::from([
            ("after", vec!["b"]),
            ("a", vec!["c", "source"]),
            ("b", vec!["a"]),
            ("c", vec!["b"]),
            ("source", vec![]),
        ]);
        let mut cycle = order(&edges).expect_err("there is a cycle");
        cycle.sort_unstable();
        assert_eq!(cycle, ["a", "b", "c"]);
    }

    #[test]
    fn an_empty_graph_is_fine() {
        assert_eq!(order(&Edges::new()), Ok(vec![]));
        assert_eq!(depth(&Edges::new(), &[]), 0);
    }
}
