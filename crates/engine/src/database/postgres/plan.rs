//! Reads the plan of PostgreSQL to find out how much a query would read.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::database::Amount;

/// What a row takes on disk besides its values.
const ROW_OVERHEAD: f64 = 28.0;

/// PostgreSQL reads tables in pieces of this size, unless it was built in
/// another way.
const PAGE: f64 = 8192.0;

/// Steps of a plan that read nothing that is stored.
const NOT_STORED: &[&str] = &["CTE Scan", "Subquery Scan", "Values Scan", "WorkTable Scan"];

/// Steps that stop reading as soon as a `LIMIT` above them has enough.
const CAN_STOP: &[&str] = &["Append", "Index Only Scan", "Index Scan", "Seq Scan"];

/// Functions that make rows without reading a table.
const MAKES_ROWS: &[&str] = &["generate_series", "unnest"];

/// The schema and the name of a table.
pub(super) type Table = (String, String);

/// One place in the plan where rows are read.
#[derive(Debug, Clone, PartialEq)]
struct Scan {
    /// `None` for rows that a function makes.
    table: Option<Table>,
    /// How many rows are read each time. `None` for the whole table.
    rows: Option<f64>,
    /// How many rows come out, and how wide they are.
    out: (f64, f64),
    runs: Runs,
    /// Which part is needed, because of a `LIMIT`.
    part: f64,
}

/// How often a step of the plan runs.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Runs {
    times: f64,
    /// Once for each row that another scan reads, which is this one in the list.
    /// `times` comes on top.
    each: Option<usize>,
    /// Whether rows that were read once are remembered.
    remembers: bool,
}

/// What the server knows about a table.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Size {
    /// When someone last counted, and how many pages it had then. Below 0 if
    /// nobody did.
    pub rows: f64,
    pub pages: f64,
    pub bytes: f64,
    /// Long values are in a place of their own, which is only read for the
    /// columns that need it. This is its size, and those that could be there.
    pub long_bytes: f64,
    pub long_columns: Vec<String>,
}

/// The rows that match the condition of an index, by its name and the
/// condition.
pub(super) type Matches = BTreeMap<(String, String), f64>;

/// The places where a query reads.
#[derive(Debug, PartialEq)]
pub(super) struct Reads {
    scans: Vec<Scan>,
    /// Everything in the plan that can name a column that is needed.
    words: String,
}

impl Reads {
    /// `None` if the plan has something that could read an unknown amount.
    pub fn new(plan: &Value, matches: &Matches) -> Option<Self> {
        let top = top(plan)?;
        let mut scans = Vec::new();
        let once = Runs {
            times: 1.0,
            each: None,
            remembers: false,
        };
        add(top, once, 1.0, matches, &mut scans)?;
        // For example a function of the user, which can read anything.
        if scans.is_empty() {
            return None;
        }
        let mut words = top.get("Output").map(Value::to_string).unwrap_or_default();
        collect_words(top, &mut words);
        Some(Self { scans, words })
    }

    pub fn tables(&self) -> BTreeSet<&Table> {
        let tables = self.scans.iter().filter_map(|scan| scan.table.as_ref());
        tables.collect()
    }

    /// Adds everything up. `None` if the size of a table is not known.
    pub fn amount(&self, sizes: &BTreeMap<Table, Size>) -> Option<Amount> {
        // How many rows each scan reads in all of its runs.
        let mut read: Vec<f64> = Vec::new();
        let mut bytes = 0.0;
        for scan in &self.scans {
            let size = match &scan.table {
                Some(table) => Some(sizes.get(table)?),
                None => None,
            };
            let all = size.map_or(f64::INFINITY, |size| size.rows(scan.out));
            let rows = scan.rows.unwrap_or(all) * scan.part;
            let each = scan.runs.each.map_or(1.0, |index| read[index]);
            let mut rows = rows * scan.runs.times * each;
            if scan.runs.remembers {
                rows = rows.min(all);
            }
            let width = size.map_or(scan.out.1, |size| size.width(all, &self.words));
            bytes += rows * width;
            read.push(rows);
        }
        Some(Amount {
            rows: read.iter().sum(),
            bytes: Some(bytes),
        })
    }
}

fn top(plan: &Value) -> Option<&Value> {
    plan.get(0)?.get("Plan")
}

fn text<'a>(node: &'a Value, key: &str) -> &'a str {
    node.get(key).and_then(Value::as_str).unwrap_or("")
}

fn number(node: &Value, key: &str) -> Option<f64> {
    node.get(key).and_then(Value::as_f64)
}

fn children(node: &Value) -> &[Value] {
    node.get("Plans")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Whether the plan alone does not say how much an index finds, because another
/// condition comes after it.
fn is_unclear(node: &Value) -> bool {
    let uses_index = matches!(text(node, "Node Type"), "Index Scan" | "Index Only Scan");
    uses_index && node.get("Index Cond").is_some() && node.get("Filter").is_some()
}

/// Whether `Matches` are needed to read this plan.
pub(super) fn needs_matches(plan: &Value) -> bool {
    fn any(node: &Value) -> bool {
        is_unclear(node) || children(node).iter().any(any)
    }
    top(plan).is_some_and(any)
}

/// What the indexes find, from a plan that may not use them directly. Such a
/// plan has this as a step of its own.
pub(super) fn matches(plan: &Value) -> Matches {
    fn add(node: &Value, found: &mut Matches) {
        if text(node, "Node Type") == "Bitmap Index Scan" {
            let rows = number(node, "Plan Rows");
            found.extend(rows.map(|rows| (index(node), rows)));
        }
        for child in children(node) {
            add(child, found);
        }
    }
    let mut found = Matches::new();
    if let Some(top) = top(plan) {
        add(top, &mut found);
    }
    found
}

fn index(node: &Value) -> (String, String) {
    let part = |key| text(node, key).to_owned();
    (part("Index Name"), part("Index Cond"))
}

fn add(
    node: &Value,
    runs: Runs,
    part: f64,
    matches: &Matches,
    found: &mut Vec<Scan>,
) -> Option<()> {
    let kind = text(node, "Node Type");
    let out = (number(node, "Plan Rows")?, number(node, "Plan Width")?);
    let table = text(node, "Relation Name");
    let table = (!table.is_empty()).then(|| (text(node, "Schema").to_owned(), table.to_owned()));
    let rows = match kind {
        "Seq Scan" | "Sample Scan" => None,
        // The rows that match are in the step below, before other conditions.
        "Bitmap Heap Scan" => Some(children(node).iter().map(combined).sum()),
        "Index Scan" | "Index Only Scan" if is_unclear(node) => Some(*matches.get(&index(node))?),
        // Goes through the whole index and looks at every row.
        "Index Scan" | "Index Only Scan" if node.get("Filter").is_some() => None,
        "Index Scan" | "Index Only Scan" | "Tid Scan" | "Tid Range Scan" => Some(out.0),
        "Function Scan" if MAKES_ROWS.contains(&text(node, "Function Name")) => Some(out.0),
        // The step above has counted it.
        "Bitmap Index Scan" => None,
        // Rounds without a known end.
        "Recursive Union" => return None,
        // Another server, a function, or an extension.
        _ if kind.ends_with("Scan") && !NOT_STORED.contains(&kind) => return None,
        _ => None,
    };
    let own = (table.is_some() || kind == "Function Scan").then_some(found.len());
    if own.is_some() {
        found.push(Scan {
            table,
            rows,
            out,
            runs,
            part,
        });
    }

    let below = |relation: &str| {
        let child = children(node)
            .iter()
            .find(|child| text(child, "Parent Relationship") == relation);
        child.and_then(|child| number(child, "Plan Rows"))
    };
    for child in children(node) {
        let more = |times: f64| Runs {
            times: runs.times * times.max(1.0),
            ..runs
        };
        let runs = match text(child, "Parent Relationship") {
            "Inner" if kind == "Nested Loop" && text(child, "Node Type") != "Materialize" => {
                more(below("Outer")?)
            }
            "SubPlan" => match (how(node, child), own) {
                (Inside::Once, _) => runs,
                (Inside::EachResult, _) => more(out.0),
                (Inside::EachRow, Some(own)) => Runs {
                    times: 1.0,
                    each: Some(own),
                    remembers: false,
                },
                (Inside::EachRow, None) => more(below("Outer").unwrap_or(out.0)),
            },
            _ if kind == "Memoize" => Runs {
                remembers: true,
                ..runs
            },
            _ => runs,
        };
        let part = match kind {
            "Limit" if CAN_STOP.contains(&text(child, "Node Type")) => limited(node, child)?,
            "Append" if CAN_STOP.contains(&text(child, "Node Type")) => part,
            _ => 1.0,
        };
        add(child, runs, part, matches, found)?;
    }
    Some(())
}

/// Which part of a step is needed until the `LIMIT` above it has enough. The
/// costs say it, also with an `OFFSET`.
fn limited(limit: &Value, child: &Value) -> Option<f64> {
    let start = number(child, "Startup Cost")?;
    let all = number(child, "Total Cost")? - start;
    let needed = number(limit, "Total Cost")? - start;
    Some(match all > 0.0 {
        true => (needed / all).clamp(0.0, 1.0),
        false => 1.0,
    })
}

/// The rows that indexes find together.
fn combined(node: &Value) -> f64 {
    let below = children(node).iter().map(combined);
    match text(node, "Node Type") {
        "BitmapOr" => below.sum(),
        // Each one makes the result smaller.
        "BitmapAnd" => below.fold(f64::INFINITY, f64::min),
        _ => number(node, "Plan Rows").unwrap_or(0.0),
    }
}

/// When a query inside another one runs.
enum Inside {
    Once,
    /// For each row that is looked at.
    EachRow,
    /// Only for each row that comes out.
    EachResult,
}

fn how(parent: &Value, child: &Value) -> Inside {
    let name = text(child, "Subplan Name");
    let contains = |key: &str, words: &str| {
        let value = parent.get(key).map(Value::to_string);
        value.is_some_and(|value| value.contains(words))
    };
    let hashed = format!("hashed {name}");
    let conditions = ["Filter", "Join Filter", "One-Time Filter"];
    let everywhere = conditions.iter().chain(&["Output"]);
    if everywhere.clone().any(|key| contains(key, &hashed)) {
        Inside::Once
    } else if conditions.iter().any(|key| contains(key, name)) {
        Inside::EachRow
    } else {
        Inside::EachResult
    }
}

/// Everything except what comes out of a scan, because that often has columns
/// that nobody needs.
fn collect_words(node: &Value, words: &mut String) {
    let is_scan = node.get("Relation Name").is_some();
    for (key, value) in node.as_object().into_iter().flatten() {
        let is_name = matches!(
            &key[..],
            "Relation Name" | "Alias" | "Schema" | "Index Name"
        );
        if key != "Plans" && !is_name && !(is_scan && key == "Output") {
            words.push(' ');
            words.push_str(&value.to_string());
        }
    }
    for child in children(node) {
        collect_words(child, words);
    }
}

fn has_word(words: &str, word: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    words.match_indices(word).any(|(at, _)| {
        let before = words[..at].chars().next_back();
        let after = words[at + word.len()..].chars().next();
        !before.is_some_and(is_part) && !after.is_some_and(is_part)
    })
}

impl Size {
    /// How many rows the table has now, if it grew evenly since someone counted.
    fn rows(&self, (least, width): (f64, f64)) -> f64 {
        if self.bytes == 0.0 {
            return 0.0;
        }
        let rows = match self.rows > 0.0 && self.pages > 0.0 {
            true => self.rows / self.pages * (self.bytes / PAGE),
            false => self.bytes / (width + ROW_OVERHEAD),
        };
        // The plan can only take rows away.
        rows.max(least)
    }

    /// How many bytes one of `rows` rows has.
    fn width(&self, rows: f64, words: &str) -> f64 {
        let is_long = |column: &String| has_word(words, column);
        let long = match self.long_columns.iter().any(is_long) {
            true => self.long_bytes,
            false => 0.0,
        };
        (self.bytes + long) / rows.max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn table(name: &str) -> Table {
        ("public".to_owned(), name.to_owned())
    }

    /// `big` has a million rows of 100 bytes, `small` a thousand of 100 bytes.
    fn sizes() -> BTreeMap<Table, Size> {
        let size = |rows: f64| Size {
            rows,
            pages: rows * 100.0 / PAGE,
            bytes: rows * 100.0,
            long_bytes: rows * 9_900.0,
            long_columns: vec!["photo".to_owned()],
        };
        BTreeMap::from([(table("big"), size(1e6)), (table("small"), size(1e3))])
    }

    fn scan(kind: &str, name: &str, rows: f64) -> Value {
        json!({
            "Node Type": kind, "Relation Name": name, "Schema": "public",
            "Plan Rows": rows, "Plan Width": 8, "Startup Cost": 10.0, "Total Cost": 110.0,
        })
    }

    fn step(kind: &str, rows: f64, children: Vec<(&str, Value)>) -> Value {
        let children: Vec<_> = children
            .into_iter()
            .map(|(relation, mut child)| {
                child["Parent Relationship"] = relation.into();
                child
            })
            .collect();
        json!({
            "Node Type": kind, "Plan Rows": rows, "Plan Width": 8, "Plans": children,
            "Startup Cost": 10.0, "Total Cost": 110.0,
        })
    }

    fn read_with(plan: Value, matches: &Matches) -> Option<(f64, f64)> {
        let reads = Reads::new(&json!([{ "Plan": plan }]), matches)?;
        let amount = reads.amount(&sizes())?;
        Some((amount.rows.round(), amount.bytes?.round()))
    }

    fn read(plan: Value) -> Option<(f64, f64)> {
        read_with(plan, &Matches::new())
    }

    #[test]
    fn a_whole_table_counts_however_little_comes_out() {
        let table = scan("Seq Scan", "big", 10.0);
        let plan = step("Aggregate", 1.0, vec![("Outer", table)]);
        assert_eq!(read(plan), Some((1e6, 1e8)));
    }

    #[test]
    fn an_index_reads_only_its_rows() {
        let index = |rows: f64| scan("Index Scan", "big", rows);
        assert_eq!(read(index(50.0)), Some((50.0, 5_000.0)));
        let mut plan = scan("Bitmap Heap Scan", "big", 5.0);
        let below = |rows: f64| json!({ "Node Type": "Bitmap Index Scan", "Plan Rows": rows, "Plan Width": 0 });
        let both = vec![("Member", below(300.0)), ("Member", below(200.0))];
        plan["Plans"] = json!([step("BitmapOr", 0.0, both)]);
        assert_eq!(read(plan), Some((500.0, 50_000.0)));
    }

    #[test]
    fn an_index_counts_the_rows_that_a_condition_throws_away() {
        let mut plan = scan("Index Scan", "big", 1.0);
        plan["Filter"] = "(status = 'paid')".into();
        // Without a condition of its own, it goes through everything.
        assert_eq!(read(plan.clone()), Some((1e6, 1e8)));
        plan["Index Name"] = "by_day".into();
        plan["Index Cond"] = "(day > 5)".into();
        assert_eq!(read(plan.clone()), None);
        assert!(needs_matches(&json!([{ "Plan": plan.clone() }])));
        let other = json!([{ "Plan": step("Bitmap Heap Scan", 1.0, vec![("Outer", json!({
            "Node Type": "Bitmap Index Scan", "Plan Rows": 700.0, "Index Name": "by_day",
            "Index Cond": "(day > 5)",
        }))]) }]);
        assert!(!needs_matches(&other));
        assert_eq!(read_with(plan, &matches(&other)), Some((700.0, 70_000.0)));
    }

    #[test]
    fn a_loop_reads_again_for_each_row() {
        let inner = || scan("Index Scan", "small", 2.0);
        let outer = || scan("Seq Scan", "big", 1e6);
        let read_both = |inner: Value| {
            let both = vec![("Outer", outer()), ("Inner", inner)];
            read(step("Nested Loop", 2e6, both))
        };
        assert_eq!(read_both(inner()), Some((3e6, 3e8)));
        // Rows that are kept are read once.
        let kept = step("Materialize", 2.0, vec![("Outer", inner())]);
        assert_eq!(read_both(kept), Some((1_000_002.0, 100_000_200.0)));
        // Here every row of the small table is read at most once.
        let remembered = step("Memoize", 2.0, vec![("Outer", inner())]);
        assert_eq!(read_both(remembered), Some((1_001_000.0, 100_100_000.0)));
    }

    #[test]
    fn a_query_inside_runs_for_each_row_unless_it_is_hashed() {
        let mut inside = scan("Index Scan", "big", 1.0);
        inside["Subplan Name"] = "SubPlan 1".into();
        inside["Parent Relationship"] = "SubPlan".into();
        let mut plan = scan("Seq Scan", "small", 10.0);
        plan["Plans"] = json!([inside]);
        plan["Output"] = json!(["id", "(SubPlan 1)"]);
        assert_eq!(read(plan.clone()), Some((1_010.0, 101_000.0)));
        // A condition is checked for the rows that do not come out too.
        plan["Filter"] = "((SubPlan 1) = 5)".into();
        assert_eq!(read(plan.clone()), Some((2_000.0, 200_000.0)));
        plan["Filter"] = "(NOT (hashed SubPlan 1))".into();
        assert_eq!(read(plan), Some((1_001.0, 100_100.0)));
    }

    #[test]
    fn a_limit_stops_a_scan_but_not_a_sort() {
        let big = || scan("Seq Scan", "big", 1e6);
        let limit = |child: Value| {
            let mut plan = step("Limit", 10.0, vec![("Outer", child)]);
            // A tenth of the way from 10 to 110.
            plan["Total Cost"] = 20.0.into();
            read(plan)
        };
        assert_eq!(limit(big()), Some((1e5, 1e7)));
        assert_eq!(
            limit(step("Sort", 1e6, vec![("Outer", big())])),
            Some((1e6, 1e8))
        );
    }

    #[test]
    fn long_values_count_only_if_they_are_needed() {
        let mut table = scan("Seq Scan", "small", 1e3);
        table["Output"] = json!(["id", "photo"]);
        assert_eq!(read(table.clone()), Some((1e3, 1e7)));
        // PostgreSQL often hands on every column, although nobody needs them.
        let mut plan = step("Aggregate", 1.0, vec![("Outer", table)]);
        plan["Output"] = json!(["count(*)", "max(photo_id)"]);
        assert_eq!(read(plan.clone()), Some((1e3, 1e5)));
        plan["Output"] = json!(["max(length(small.photo))"]);
        assert_eq!(read(plan), Some((1e3, 1e7)));
    }

    #[test]
    fn what_could_read_anything_is_not_known() {
        assert_eq!(read(scan("Foreign Scan", "far", 1.0)), None);
        assert_eq!(read(scan("Custom Scan", "far", 1.0)), None);
        assert_eq!(read(step("Result", 1.0, vec![])), None);
        let mut function = step("Function Scan", 1e3, vec![]);
        function["Function Name"] = "all_orders".into();
        assert_eq!(read(function.clone()), None);
        function["Function Name"] = "generate_series".into();
        assert_eq!(read(function), Some((1e3, 8e3)));
        let table = scan("Seq Scan", "big", 1.0);
        let rounds = step("Recursive Union", 1.0, vec![("Outer", table)]);
        assert_eq!(read(rounds), None);
        // A table that is gone by now.
        assert_eq!(read(scan("Seq Scan", "gone", 1.0)), None);
        assert_eq!(Reads::new(&json!({}), &Matches::new()), None);
    }

    #[test]
    fn a_table_that_nobody_counted_is_guessed_by_its_size() {
        let size = |rows: f64, pages: f64, bytes: f64| Size {
            rows,
            pages,
            bytes,
            long_bytes: 0.0,
            long_columns: Vec::new(),
        };
        assert_eq!(size(-1.0, 0.0, 128_000.0).rows((10.0, 100.0)), 1_000.0);
        // It doubled since someone counted.
        assert_eq!(size(500.0, 1.0, 2.0 * PAGE).rows((10.0, 100.0)), 1_000.0);
        assert_eq!(size(-1.0, 0.0, 0.0).rows((2_550.0, 100.0)), 0.0);
    }
}
