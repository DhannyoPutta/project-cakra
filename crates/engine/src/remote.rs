//! Checks the steps that run in a database. Steps next to each other in the
//! same one become a single query, and nothing can be saved in between.

use std::collections::{BTreeMap, HashSet};

use crate::choice::Conditions;
use crate::database::{Brand, Text};
use crate::manifest::{FILE, Kind, Node, Remote};
use crate::merge::{MOST_COPIES, MOST_NESTED};
use crate::problem::{Problem, line_at};
use crate::project::RemoteCode;
use crate::run::Failure;

/// `SELECT * FROM user` gives the name of the login in PostgreSQL, even if there
/// is a table or step called `user`. Other reserved words are refused by the
/// database itself.
const POSTGRES_VALUES: &[&str] = &[
    "current_catalog",
    "current_date",
    "current_role",
    "current_schema",
    "current_time",
    "current_timestamp",
    "current_user",
    "localtime",
    "localtimestamp",
    "session_user",
    "system_user",
    "user",
];

/// Reads the SQL of a step without running it, as `Brand::read` does.
pub type Reader = fn(Brand, &str) -> Result<Text, Failure>;

/// Reads the SQL of one step. DuckDB never sees it, because every database has
/// its own SQL. `text` has only `\n` as line endings.
pub(crate) fn check_sql(
    node: &Node,
    path: &str,
    brand: Brand,
    text: String,
    reader: Reader,
    problems: &mut Vec<Problem>,
) -> Option<RemoteCode> {
    let read = match reader(brand, &text) {
        Ok(read) => read,
        Err(error) => {
            let line = error.offset.map(|offset| line_at(&text, offset));
            problems.push(Problem::new(path, line, error.message));
            return None;
        }
    };
    let mut reported = HashSet::new();
    for input in &node.inputs {
        // One with several sources is there once for each.
        if !reported.insert(&input.name) {
            continue;
        }
        if brand == Brand::Postgres && POSTGRES_VALUES.contains(&&input.name[..]) {
            problems.push(Problem::new(
                FILE,
                input.line,
                format!(
                    "node `{}` cannot call an input `{name}`, because that word is a value of its own in PostgreSQL: use another name, such as `inputs = {{ rows = \"{}\" }}`",
                    node.name,
                    input.node,
                    name = input.name,
                ),
            ));
            continue;
        }
        if read.names.contains_key(&input.name) {
            continue;
        }
        let mut names = read.names.keys();
        let other = names.find(|name| name.eq_ignore_ascii_case(&input.name));
        let hint = other.map_or(String::new(), |other| {
            format!("; it has `{other}`, which is another name because of its capital letters")
        });
        problems.push(Problem::new(
            FILE,
            input.line,
            format!(
                "node `{}` lists the input `{}`, but {path} never reads it{hint}",
                node.name, input.name
            ),
        ));
    }
    Some(RemoteCode { text, read })
}

/// Whether a step can read this node, which would otherwise upload data.
pub(crate) fn check_input(reader: &Remote, from: &Node) -> Result<(), String> {
    let (name, connection) = (&from.name, &reader.connection);
    let place = match &from.kind {
        Kind::Remote(remote) if remote.connection == *connection => return Ok(()),
        Kind::Remote(remote) => format!(" from the database `{}`", remote.connection),
        _ => String::new(),
    };
    Err(format!(
        "cannot read `{name}`{place}, because that would upload it to the database `{connection}`: join them in a step without `connection`, which runs on this computer and can read both"
    ))
}

/// How a step ends up in the queries that the database gets.
struct Place {
    /// How often its work is done in one run.
    copies: usize,
    /// How often that is in each query, by the step that sends it.
    in_query: BTreeMap<String, usize>,
    /// How many steps it is inside of, at most.
    nested: usize,
}

impl Place {
    fn most(&self) -> usize {
        self.in_query.values().copied().max().unwrap_or(0)
    }
}

/// Finds steps that the database would have to repeat in a way that is wrong or
/// too much. Expects the nodes in run order.
pub(crate) fn check_repeats(
    nodes: &[Node],
    code: &BTreeMap<String, RemoteCode>,
    conditions: &Conditions,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    // The last step comes first, because a step is repeated with its readers.
    let mut places: BTreeMap<&str, Place> = BTreeMap::new();
    for node in nodes.iter().rev() {
        let (Kind::Remote(remote), Some(own)) = (&node.kind, code.get(&node.name)) else {
            continue;
        };
        let mut uses: Vec<(&str, usize)> = Vec::new();
        let mut nested = 0;
        let mut in_query: BTreeMap<String, usize> = BTreeMap::new();
        // One message is enough for all steps that come before it.
        let mut is_reported = false;
        let mut is_read_here = false;
        for reader in nodes {
            let inputs = reader.inputs.iter().filter(|input| input.node == node.name);
            let inputs: Vec<&str> = inputs.map(|input| &input.name[..]).collect();
            if inputs.is_empty() {
                continue;
            }
            let Some(code) = code.get(&reader.name) else {
                is_read_here = true;
                continue;
            };
            let outer = &places[&reader.name[..]];
            let times = inputs.iter().map(|input| code.read.names[*input]);
            let times = times.fold(0, usize::saturating_add);
            uses.push((&reader.name, times.saturating_mul(outer.copies)));
            nested = nested.max(outer.nested + 1);
            for (query, copies) in &outer.in_query {
                let own = in_query.entry(query.clone()).or_default();
                *own = own.saturating_add(times.saturating_mul(*copies));
            }
            is_reported |= outer.most() > MOST_COPIES || outer.nested > MOST_NESTED;
        }
        // All steps on this computer read the same saved result.
        if is_read_here || uses.is_empty() {
            uses.push((&node.name, 1));
            in_query.insert(node.name.clone(), 1);
        }
        let place = Place {
            copies: most_together(&uses, conditions),
            in_query,
            nested,
        };
        let (copies, most) = (place.copies, place.most());
        places.insert(&node.name, place);

        let (name, connection) = (&node.name, &remote.connection);
        let mut report = |message: String| {
            problems.push(Problem::new(FILE, node.line, message));
        };
        if let Some(function) = own.read.varies.first().filter(|_| copies > 1) {
            report(format!(
                "`{function}` in node `{name}` can give something else each time, but the database `{connection}` would work it out more than once, because nothing can be saved there: read `{name}` only once, or only in steps without `connection`"
            ));
        }
        if is_reported {
            continue;
        }
        if most > MOST_COPIES {
            report(format!(
                "the database `{connection}` would do the work of node `{name}` more than {MOST_COPIES} times in one query, because nothing can be saved there: read it fewer times, or do the later steps without `connection`"
            ));
        } else if nested > MOST_NESTED {
            report(format!(
                "node `{name}` is inside more than {MOST_NESTED} other steps, and the database `{connection}` gets all of them as one query: do some of the later steps without `connection`"
            ));
        }
    }
    problems
}

/// Finds names that ClickHouse would mix up. It looks a name up where a step is
/// read, and not where the step was written. If one step reads the table
/// `orders`, and a later one also has something called `orders`, the first gets
/// that instead of its table, without an error. Expects that no step repeats
/// too often.
pub(crate) fn check_names(nodes: &[Node], code: &BTreeMap<String, RemoteCode>) -> Vec<Problem> {
    let mut problems = Vec::new();
    for reader in nodes.iter().filter(|node| code.contains_key(&node.name)) {
        look_inside(nodes, code, reader, &BTreeMap::new(), &mut problems);
    }
    problems.sort();
    problems.dedup();
    problems
}

/// `outside` has the names that steps further outside have made, each with the
/// step that did.
fn look_inside<'a>(
    nodes: &'a [Node],
    code: &'a BTreeMap<String, RemoteCode>,
    reader: &'a Node,
    outside: &BTreeMap<&'a str, &'a str>,
    problems: &mut Vec<Problem>,
) {
    let made = code[&reader.name].read.made.iter();
    let made = made.map(|name| (&name[..], &reader.name[..]));
    for input in &reader.inputs {
        let Some(node) = nodes.iter().find(|node| node.name == input.node) else {
            continue;
        };
        let (Kind::Remote(remote), Some(own)) = (&node.kind, code.get(&node.name)) else {
            continue;
        };
        // Inside of a name itself, ClickHouse does not use that name.
        let others = reader
            .inputs
            .iter()
            .filter(|other| other.name != input.name);
        let mut names = outside.clone();
        names.extend(others.map(|other| (&other.name[..], &reader.name[..])));
        names.extend(made.clone());
        for table in &own.read.tables {
            let is_own = own.read.made.contains(table)
                || node.inputs.iter().any(|input| input.name == *table);
            let Some(later) = names.get(&table[..]).filter(|_| !is_own) else {
                continue;
            };
            problems.push(Problem::new(
                &remote.path,
                None,
                format!(
                    "`{table}` is a table in the database here, but the later step `{later}` uses the same name for something else, and ClickHouse would mix them up: write the table with its database in front, such as `shop.{table}`, or use another name in `{later}`"
                ),
            ));
        }
        look_inside(nodes, code, node, &names, problems);
    }
}

/// How often the work is done in one run, given the steps that need it and how
/// often each does. Of two branches of a choice, only one runs.
fn most_together(uses: &[(&str, usize)], conditions: &Conditions) -> usize {
    let with = |first: &(&str, usize)| {
        let mut together = vec![first.0];
        let mut copies = first.1;
        for (step, times) in uses {
            let can_run = |other: &&str| *other != *step && !conditions.exclude(step, other);
            if together.iter().all(can_run) {
                together.push(step);
                copies = copies.saturating_add(*times);
            }
        }
        copies
    };
    uses.iter().map(with).max().unwrap_or(0)
}

/// Names in the SQL that are steps as well. Only advice, because the database
/// can have a table or column with the same name.
pub(crate) fn warnings(
    nodes: &[Node],
    code: &BTreeMap<String, RemoteCode>,
    is_choice: impl Fn(&str) -> bool,
) -> Vec<Problem> {
    let mut warnings = Vec::new();
    for node in nodes {
        let (Kind::Remote(remote), Some(own)) = (&node.kind, code.get(&node.name)) else {
            continue;
        };
        let is_input = |name: &str| node.inputs.iter().any(|input| input.name == name);
        for other in nodes {
            let name = &other.name;
            // A step is often called like the table that it reads.
            let is_own = *name == node.name;
            if is_own || !own.read.names.contains_key(name) || is_input(name) || is_choice(name) {
                continue;
            }
            let advice = match check_input(remote, other) {
                Ok(()) => format!("add it to `inputs` of node `{}`", node.name),
                Err(_) => format!(
                    "read it in a step without `connection`, because `{}` cannot see it",
                    remote.connection
                ),
            };
            warnings.push(Problem::new(
                &remote.path,
                None,
                format!(
                    "warning: `{name}` means something in the database here, but a step has that name too;\nif you mean the step, {advice}"
                ),
            ));
        }
    }
    warnings
}
