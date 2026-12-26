//! Finds the names in a query that say one thing in one place and another thing elsewhere, as
//! `a` in `SELECT a % 10 AS a FROM (SELECT DISTINCT a FROM t)`. The plan of DuckDB shows only
//! the name, so nobody can tell there which of them it means.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use super::guess::{is_same, parts};

/// The columns of each table that a query can read, in small letters.
pub(super) type Columns = HashMap<String, HashSet<String>>;

/// One `SELECT` of a query.
struct Select<'a> {
    tree: &'a Value,
    from: Vec<Source<'a>>,
    /// Other rows can come out than go in, or DuckDB cannot move a filter through it.
    changes_rows: bool,
}

/// What a `SELECT` reads.
struct Source<'a> {
    name: String,
    of: Of<'a>,
}

enum Of<'a> {
    Table(&'a HashSet<String>),
    /// Several for a `UNION`.
    Selects(Vec<usize>),
    /// Such as a function that gives a table.
    Unknown,
}

/// What a name means that a `SELECT` reads or gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Meaning {
    Expression,
    Column,
}

/// The names that are not clear, in small letters.
pub(super) fn unclear(tree: &Value, columns: &Columns) -> HashSet<String> {
    let mut query = Query {
        columns,
        selects: Vec::new(),
    };
    let nodes = tree["statements"].as_array().into_iter().flatten();
    for node in nodes {
        query.read(&node["node"], &HashMap::new());
    }
    let mut given: BTreeMap<String, Vec<(usize, &Value)>> = BTreeMap::new();
    for (place, select) in query.selects.iter().enumerate() {
        for (name, tree) in items(select.tree).filter_map(given_name) {
            given.entry(name).or_default().push((place, tree));
        }
    }
    let is_unclear = |name: &str, given: &[(usize, &Value)]| {
        let mut known = HashMap::new();
        let first = given[0].1;
        let is_other = given.iter().any(|(_, tree)| !is_same(first, tree));
        // The same again for what the first one gave is something else.
        let is_again = given.len() > 1 && {
            let mut is_used = false;
            columns_in(first, &mut |parts| is_used |= is_named(parts, name));
            is_used
        };
        is_other || is_again || query.is_column_too(name, &mut known)
    };
    let names = given.iter().filter(|(name, given)| is_unclear(name, given));
    let mut all: HashSet<String> = names.map(|(name, _)| name.clone()).collect();
    let is_there = |name: &String| {
        given.contains_key(name) || columns.values().any(|columns| columns.contains(name))
    };
    all.extend(renamed(tree, columns).into_iter().filter(is_there));
    all
}

/// The names that columns get in another way than with `AS`: from a list such as in
/// `WITH t(a, b) AS …`, from `REPLACE` and `RENAME`, and from an expression with `COLUMNS`.
fn renamed(tree: &Value, columns: &Columns) -> HashSet<String> {
    let mut all = HashSet::new();
    each_object(tree, &mut |one| {
        let list = |name: &str| one[name].as_array().into_iter().flatten();
        let names = list("aliases").chain(list("column_name_alias"));
        let names = names.chain(list("replace_list").map(|it| &it["key"]));
        let names = names.chain(list("rename_list").map(|it| &it["value"]));
        all.extend(names.filter_map(Value::as_str).map(str::to_lowercase));
        for item in items(one).filter(|item| item["class"] != "STAR") {
            each_object(item, &mut |part| {
                if part["class"] == "STAR" && part["columns"] == true {
                    all.extend(columns.values().flatten().cloned());
                }
            });
        }
    });
    all
}

struct Query<'a> {
    columns: &'a Columns,
    /// Each comes after those that it reads.
    selects: Vec<Select<'a>>,
}

type Known = HashMap<usize, Option<Meaning>>;

impl<'a> Query<'a> {
    /// Gives the places of the `SELECT`s whose rows a query gives.
    fn read(&mut self, node: &'a Value, with: &HashMap<String, Vec<usize>>) -> Vec<usize> {
        let mut with = with.clone();
        for one in node["cte_map"]["map"].as_array().into_iter().flatten() {
            let name = one["key"].as_str().unwrap_or_default().to_lowercase();
            let rows = self.read(&one["value"]["query_node"], &with);
            with.insert(name, rows);
        }
        if node["type"] != "SELECT_NODE" {
            let children = node["children"].as_array().into_iter().flatten();
            let children = children.chain([&node["left"], &node["right"]]);
            let children = children.filter(|child| child.is_object());
            let all: Vec<usize> = children.flat_map(|child| self.read(child, &with)).collect();
            if node["setop_all"] != true {
                all.iter()
                    .for_each(|place| self.selects[*place].changes_rows = true);
            }
            return all;
        }
        let mut from = Vec::new();
        self.sources(&node["from_table"], &with, &mut from);
        let object = node.as_object().into_iter().flatten();
        for (name, part) in object {
            if name != "from_table" && name != "cte_map" {
                self.inside(part, &with);
            }
        }
        let is_filled = |name: &str| node[name].as_array().is_some_and(|all| !all.is_empty());
        let mut has_window = false;
        each_object(&node["select_list"], &mut |one| {
            has_window |= one["class"] == "WINDOW";
        });
        let changes_rows = has_window
            || is_filled("group_expressions")
            || is_filled("modifiers")
            || !node["qualify"].is_null()
            || !node["sample"].is_null()
            || node["aggregate_handling"] != "STANDARD_HANDLING";
        self.selects.push(Select {
            tree: node,
            from,
            changes_rows,
        });
        vec![self.selects.len() - 1]
    }

    fn sources(
        &mut self,
        from: &'a Value,
        with: &HashMap<String, Vec<usize>>,
        all: &mut Vec<Source<'a>>,
    ) {
        let name = |key: &str| from[key].as_str().unwrap_or_default().to_lowercase();
        let of = match from["type"].as_str().unwrap_or_default() {
            "EMPTY" | "EMPTY_FROM" => return,
            "JOIN" => {
                self.sources(&from["left"], with, all);
                self.sources(&from["right"], with, all);
                self.inside(&from["condition"], with);
                return;
            }
            "SUBQUERY" => Of::Selects(self.read(&from["subquery"]["node"], with)),
            "BASE_TABLE" => {
                let table = name("table_name");
                match (with.get(&table), self.columns.get(&table)) {
                    (Some(places), _) => Of::Selects(places.clone()),
                    (None, Some(columns)) => Of::Table(columns),
                    (None, None) => Of::Unknown,
                }
            }
            _ => Of::Unknown,
        };
        let has_new_names = from["column_name_alias"]
            .as_array()
            .is_some_and(|names| !names.is_empty());
        let label = match name("alias") {
            alias if alias.is_empty() => name("table_name"),
            alias => alias,
        };
        all.push(Source {
            name: label,
            of: if has_new_names { Of::Unknown } else { of },
        });
    }

    /// The queries inside of an expression.
    fn inside(&mut self, tree: &'a Value, with: &HashMap<String, Vec<usize>>) {
        match tree {
            Value::Array(items) => items.iter().for_each(|item| self.inside(item, with)),
            Value::Object(_) if tree["class"] == "SUBQUERY" => {
                self.read(&tree["subquery"]["node"], with);
                self.inside(&tree["child"], with);
            }
            Value::Object(object) => object.values().for_each(|part| self.inside(part, with)),
            _ => {}
        }
    }

    /// Whether a name that was given to an expression is also there as a column, where that
    /// makes a difference.
    fn is_column_too(&self, name: &str, known: &mut Known) -> bool {
        let mut readers = vec![0; self.selects.len()];
        for source in self.selects.iter().flat_map(|select| &select.from) {
            if let Of::Selects(places) = &source.of {
                places.iter().for_each(|place| readers[*place] += 1);
            }
        }
        self.selects.iter().enumerate().any(|(place, select)| {
            let tree = select.tree;
            // Whoever reads it says what it means there.
            let is_last = readers[place] == 0 || select.changes_rows;
            if is_last && self.gives(place, name, true, known) == Some(Meaning::Column) {
                return true;
            }
            let mut is_used = false;
            let mut look = |parts: &[&str], through: usize| {
                is_used |= is_named(parts, name) && {
                    let sources = select.from.iter().filter(|source| fits(source, parts));
                    let mut many = sources.filter(|source| match &source.of {
                        Of::Selects(places) => places
                            .iter()
                            .any(|it| !is_all(self.selects[*it].tree) && readers[*it] >= through),
                        _ => false,
                    });
                    many.any(|source| self.source(source, name, known) == Some(Meaning::Column))
                };
            };
            // DuckDB moves a filter to where the rows come from, if nobody else needs them.
            columns_in(&tree["where_clause"], &mut |parts| look(parts, 2));
            conditions(&tree["from_table"], &mut |parts| look(parts, 1));
            is_used
                || ["group_expressions", "modifiers"].iter().any(|part| {
                    let mut is_column = false;
                    columns_in(&tree[*part], &mut |parts| {
                        // To order the rows changes nothing.
                        is_column |= is_named(parts, name)
                            && (*part != "modifiers" || !is_only_order(&tree[*part]))
                            && self.reads(place, parts, known) == Some(Meaning::Column);
                    });
                    is_column
                })
        })
    }

    /// What a name means in the result of a `SELECT`. With `is_own`, only if it does not come
    /// from an expression there.
    fn gives(&self, place: usize, name: &str, is_own: bool, known: &mut Known) -> Option<Meaning> {
        if !is_own && let Some(known) = known.get(&place) {
            return *known;
        }
        let tree = self.selects[place].tree;
        let mut found = None;
        for item in items(tree) {
            let meaning = match item["class"].as_str().unwrap_or_default() {
                _ if given_name(item).is_some_and(|(given, _)| given == name) => {
                    Some(Meaning::Expression)
                }
                "COLUMN_REF" if is_named(&parts(item), name) => {
                    self.reads(place, &parts(item), known)
                }
                "STAR" => {
                    let table = item["relation_name"].as_str();
                    let wanted: Vec<&str> = table.into_iter().chain([name]).collect();
                    self.reads(place, &wanted, known)
                }
                _ => None,
            };
            found = found.max(meaning);
        }
        if !is_own {
            known.insert(place, found);
        }
        found
    }

    /// What a name means that a `SELECT` reads.
    fn reads(&self, place: usize, parts: &[&str], known: &mut Known) -> Option<Meaning> {
        let name = parts.last()?.to_lowercase();
        let sources = self.selects[place].from.iter();
        let sources = sources.filter(|source| fits(source, parts));
        sources
            .filter_map(|source| self.source(source, &name, known))
            .max()
    }

    fn source(&self, source: &Source<'_>, name: &str, known: &mut Known) -> Option<Meaning> {
        match &source.of {
            Of::Table(columns) => columns.contains(name).then_some(Meaning::Column),
            Of::Selects(places) => places
                .iter()
                .filter_map(|place| self.gives(*place, name, false, known))
                .max(),
            Of::Unknown => Some(Meaning::Column),
        }
    }
}

/// Whether a reference such as `t.a` can mean this source.
fn fits(source: &Source<'_>, parts: &[&str]) -> bool {
    match parts {
        [.., table, _] => source.name.eq_ignore_ascii_case(table),
        _ => true,
    }
}

fn is_named(parts: &[&str], name: &str) -> bool {
    parts.last().is_some_and(|last| last.to_lowercase() == name)
}

fn items(select: &Value) -> impl Iterator<Item = &Value> {
    select["select_list"].as_array().into_iter().flatten()
}

/// The name that an item gives to something else than a column of the same name.
fn given_name(item: &Value) -> Option<(String, &Value)> {
    let name = item["alias"].as_str().filter(|name| !name.is_empty())?;
    let name = name.to_lowercase();
    let is_same = item["class"] == "COLUMN_REF" && is_named(&parts(item), &name);
    (!is_same).then_some((name, item))
}

/// `SELECT * FROM t`. DuckDB leaves it out of the plan.
fn is_all(select: &Value) -> bool {
    let mut all = items(select);
    let is_star = all.next().is_some_and(|first| {
        first["class"] == "STAR" && first["replace_list"].as_array().is_none_or(Vec::is_empty)
    });
    is_star && all.next().is_none() && select["from_table"]["type"] == "BASE_TABLE"
}

fn is_only_order(modifiers: &Value) -> bool {
    let mut all = modifiers.as_array().into_iter().flatten();
    all.all(|one| one["type"] == "ORDER_MODIFIER")
}

/// The columns in the conditions of all joins.
fn conditions(from: &Value, tell: &mut dyn FnMut(&[&str])) {
    if from["type"] == "JOIN" {
        conditions(&from["left"], tell);
        conditions(&from["right"], tell);
        columns_in(&from["condition"], tell);
        let using = from["using_columns"].as_array().into_iter().flatten();
        using
            .filter_map(Value::as_str)
            .for_each(|name| tell(&[name]));
    }
}

/// The columns in an expression, but not in the queries inside of it.
fn columns_in(tree: &Value, tell: &mut dyn FnMut(&[&str])) {
    match tree {
        Value::Array(items) => items.iter().for_each(|item| columns_in(item, tell)),
        Value::Object(_) if tree["class"] == "COLUMN_REF" => tell(&parts(tree)),
        Value::Object(object) => {
            let rest = object.iter().filter(|(name, _)| *name != "subquery");
            rest.for_each(|(_, part)| columns_in(part, tell));
        }
        _ => {}
    }
}

fn each_object(tree: &Value, tell: &mut dyn FnMut(&Value)) {
    match tree {
        Value::Array(items) => items.iter().for_each(|item| each_object(item, tell)),
        Value::Object(object) => {
            tell(tree);
            object.values().for_each(|part| each_object(part, tell));
        }
        _ => {}
    }
}
