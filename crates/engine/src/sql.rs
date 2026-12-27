//! Finds out what a SQL node reads, using DuckDB's own parser. Nothing is run.

use std::collections::{BTreeSet, HashMap, HashSet};

use duckdb::Connection;
use serde::Deserialize;
use serde_json::Value;

/// Table functions that make rows out of their arguments. Any other could read
/// data that the graph does not know about.
const SAFE_FUNCTIONS: &[&str] = &[
    "generate_series",
    "json_each",
    "json_tree",
    "range",
    "repeat",
    "unnest",
];

/// Functions that read the clock or the computer's settings. DuckDB marks these
/// the same way as harmless ones like `date_trunc`, so they are listed here.
const CLOCK_FUNCTIONS: &[&str] = &[
    "ago",
    "current_date",
    "current_localtime",
    "current_localtimestamp",
    "current_setting",
    "get_current_time",
    "get_current_timestamp",
    "now",
    "pg_conf_load_time",
    "pg_postmaster_start_time",
    "today",
    "transaction_timestamp",
    "txid_current",
];

/// The clock can also be read without brackets, which looks like a column.
const CLOCK_WORDS: &[&str] = &[
    "current_date",
    "current_time",
    "current_timestamp",
    "localtime",
    "localtimestamp",
];

/// Functions whose answer depends on the order rows arrive in, which changes
/// between runs because DuckDB works on several parts at once. With an
/// `ORDER BY` of their own they are repeatable.
const ORDER_FUNCTIONS: &[&str] = &[
    "any_value",
    "approx_quantile",
    "approx_top_k",
    "arbitrary",
    "arg_max",
    "arg_max_null",
    "arg_max_nulls_last",
    "arg_min",
    "arg_min_null",
    "arg_min_nulls_last",
    "argmax",
    "argmin",
    "array_agg",
    "first",
    "first_value",
    "group_concat",
    "json_group_array",
    "json_group_object",
    "json_group_structure",
    "lag",
    "last",
    "last_value",
    "lead",
    "list",
    "listagg",
    "max_by",
    "min_by",
    "mode",
    "nth_value",
    "ntile",
    "reservoir_quantile",
    "row_number",
    "string_agg",
    "variant_group_array",
];

/// The kinds of query that only read. Newer ones are refused until someone has
/// looked at them.
const READING_QUERIES: &[&str] = &["RECURSIVE_CTE_NODE", "SELECT_NODE", "SET_OPERATION_NODE"];

/// Enough for the deepest expression DuckDB accepts by default.
const STACK_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reads {
    pub tables: Vec<Place>,
    /// Where those of them begin that get another name there, as in `daily AS d`.
    pub renamed: BTreeSet<usize>,
    pub unsafe_functions: Vec<Place>,
    /// Ways to look around in DuckDB itself: `current_setting` or `SHOW`.
    pub refused: Vec<Place>,
    /// What can make the result differ between two runs on the same data. Two
    /// causes do not show in the SQL and are missed: the last digits of a sum
    /// of floating-point numbers, and ties inside an `ORDER BY`.
    pub varies: Vec<Place>,
    /// Whether the tables have to be saved results. A recursive query can read
    /// them again in every round, and a sample with a fixed seed picks other
    /// rows when they arrive in another way.
    pub needs_saved: bool,
    /// Whether it puts rows in order, also only for a part of its work. An `ORDER BY` in a
    /// function does not count.
    pub has_order: bool,
    /// The tables whose rows can come out in the order in which they are. Those that are
    /// put into groups first cannot.
    pub passes_order: BTreeSet<String>,
    /// The `*` that hands on every column of some tables, if there is one.
    pub star: Option<Star>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Star {
    pub tables: Vec<String>,
    pub offset: Option<usize>,
}

/// A name in the SQL text and the byte where it appears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub offset: Option<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SqlError {
    pub message: String,
    pub offset: Option<usize>,
}

impl SqlError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            offset: None,
        }
    }
}

pub struct Parser {
    connection: Connection,
    /// Functions that DuckDB itself says change on every call.
    volatile: HashSet<String>,
}

impl Parser {
    pub fn new() -> Result<Self, duckdb::Error> {
        let connection = Connection::open_in_memory()?;
        let volatile = connection
            .prepare("SELECT function_name FROM duckdb_functions() WHERE stability = 'VOLATILE'")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(Self {
            connection,
            volatile,
        })
    }

    /// Part of every key, since another version may give other results.
    pub fn duckdb_version(&self) -> Result<String, duckdb::Error> {
        self.connection
            .query_row("SELECT version()", [], |row| row.get(0))
    }

    /// Words SQL reserves, so they cannot be node names.
    pub fn reserved_words(&self) -> Result<HashSet<String>, duckdb::Error> {
        self.connection
            .prepare(
                "SELECT keyword_name FROM duckdb_keywords() WHERE keyword_category = 'reserved'",
            )?
            .query_map([], |row| row.get(0))?
            .collect()
    }

    pub fn reads(&self, sql: &str) -> Result<Reads, SqlError> {
        let json: String = self
            .connection
            .query_row(
                "SELECT json_serialize_sql(?::VARCHAR)::VARCHAR",
                [sql],
                |row| row.get(0),
            )
            .map_err(|error| SqlError::new(error.to_string()))?;
        let volatile = &self.volatile;
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, || read_syntax_tree(&json, volatile))
                .map_err(|error| SqlError::new(error.to_string()))?
                .join()
                .unwrap_or_else(|_| Err(SqlError::new("this SQL is too complex to check")))
        })
    }
}

fn read_syntax_tree(json: &str, volatile: &HashSet<String>) -> Result<Reads, SqlError> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    deserializer.disable_recursion_limit();
    let tree = Value::deserialize(&mut deserializer).map_err(|e| SqlError::new(e.to_string()))?;

    if tree["error"].as_bool() == Some(true) {
        if tree["error_type"] == "not implemented" {
            return Err(SqlError::new(
                "a SQL node must be a single SELECT; a PIVOT also needs its values listed with `IN (...)`",
            ));
        }
        return Err(SqlError {
            message: tree["error_message"]
                .as_str()
                .unwrap_or("invalid SQL")
                .to_owned(),
            offset: tree["position"].as_str().and_then(|p| p.parse().ok()),
        });
    }
    let count = tree["statements"].as_array().map_or(0, Vec::len);
    if count != 1 {
        return Err(SqlError::new(format!(
            "a SQL node must be a single SELECT, but this file has {count} statements"
        )));
    }
    let mut reads = Reads::default();
    if writes(&tree["statements"][0]) {
        return Err(SqlError::new(
            "a SQL node can only read: use a `run` step to write",
        ));
    }
    collect(&tree["statements"][0], &[], &mut reads);
    find_varying(&tree["statements"][0], volatile, &mut reads.varies);
    let query = &tree["statements"][0]["node"];
    reads.star = star(query, &HashMap::new());
    reads.passes_order = passes_order(query, &HashMap::new());
    Ok(reads)
}

/// Whether there is an `INSERT`, a `COPY` or something like it inside a `WITH`.
fn writes(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(writes),
        Value::Object(object) => {
            let is_other_query = object
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.ends_with("_NODE") && !READING_QUERIES.contains(&kind));
            is_other_query || object.values().any(writes)
        }
        _ => false,
    }
}

/// Walks the syntax tree. `local` holds the `WITH` names visible at this point.
fn collect(value: &Value, local: &[String], reads: &mut Reads) {
    let object = match value {
        Value::Array(items) => {
            items.iter().for_each(|item| collect(item, local, reads));
            return;
        }
        Value::Object(object) => object,
        _ => return,
    };

    let offset = offset_of(value);
    match object.get("type").and_then(Value::as_str) {
        Some("BASE_TABLE") => {
            let part = |key: &str| object.get(key).and_then(Value::as_str).unwrap_or_default();
            let parts = [
                part("catalog_name"),
                part("schema_name"),
                part("table_name"),
            ];
            let name = parts
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(".")
                .to_ascii_lowercase();
            // `WITH "a.b" AS ...` does not define `a.b`, which can be a table of
            // another step.
            let is_qualified = parts[..2].iter().any(|part| !part.is_empty());
            if is_qualified || !local.contains(&name) {
                reads
                    .renamed
                    .extend(offset.filter(|_| !part("alias").is_empty()));
                reads.tables.push(Place { name, offset });
            }
        }
        Some("TABLE_FUNCTION") => {
            let name = value["function"]["function_name"]
                .as_str()
                .unwrap_or_default();
            if !SAFE_FUNCTIONS.contains(&name.to_ascii_lowercase().as_str()) {
                reads.unsafe_functions.push(Place {
                    name: name.to_owned(),
                    offset,
                });
            }
        }
        // `DESCRIBE` and `SUMMARIZE` look the same, but with a query inside.
        Some("SHOW_REF") if value["query"].is_null() => reads.refused.push(Place {
            name: "SHOW".to_owned(),
            offset,
        }),
        // It tells where the project is on this computer. The server of a remote
        // file could find that out from which parts of the file are read.
        Some("FUNCTION") => {
            let name = value["function_name"].as_str().unwrap_or_default();
            if name.eq_ignore_ascii_case("current_setting") {
                reads.refused.push(Place {
                    name: "current_setting".to_owned(),
                    offset,
                });
            }
        }
        _ => {}
    }

    reads.needs_saved |= object.get("sample").is_some_and(Value::is_object);
    let mut modifiers = value["modifiers"].as_array().into_iter().flatten();
    reads.has_order |= modifiers.any(|modifier| modifier["type"] == "ORDER_MODIFIER");

    // Each `WITH` query sees the ones before it.
    let mut visible = local.to_vec();
    for entry in value["cte_map"]["map"].as_array().into_iter().flatten() {
        let name = entry["key"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let query = &entry["value"]["query_node"];
        if query["type"] == "RECURSIVE_CTE_NODE" {
            reads.needs_saved = true;
            // The first half is what it starts with, and cannot see itself.
            collect(&query["left"], &visible, reads);
            visible.push(name);
            for (key, child) in query.as_object().into_iter().flatten() {
                if key != "left" {
                    collect(child, &visible, reads);
                }
            }
        } else {
            collect(&entry["value"], &visible, reads);
            visible.push(name);
        }
    }
    for (key, child) in object {
        if key != "cte_map" {
            collect(child, &visible, reads);
        }
    }
}

/// Finds the tables of which this query gives every column. `with` holds the
/// same for each `WITH` name visible here.
fn star(query: &Value, with: &HashMap<String, Vec<String>>) -> Option<Star> {
    let mut with = with.clone();
    for entry in query["cte_map"]["map"].as_array().into_iter().flatten() {
        let name = entry["key"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let found = star(&entry["value"]["query_node"], &with);
        with.insert(name, found.map_or_else(Vec::new, |star| star.tables));
    }
    let mut tables = Vec::new();
    let mut offset = None;
    if query["type"] == "SET_OPERATION_NODE" {
        for child in query["children"].as_array().into_iter().flatten() {
            if let Some(found) = star(child, &with) {
                tables.extend(found.tables);
                offset = offset.or(found.offset);
            }
        }
    } else if query["type"] == "SELECT_NODE" {
        let mut sources = Vec::new();
        find_sources(&query["from_table"], &with, &mut sources);
        let is_given = |value: &Value| match value {
            Value::Array(items) => !items.is_empty(),
            other => !other.is_null(),
        };
        for item in query["select_list"].as_array().into_iter().flatten() {
            // Someone who leaves columns out has thought about them.
            if item["class"] != "STAR"
                || ["exclude_list", "qualified_exclude_list", "expr"]
                    .iter()
                    .any(|key| is_given(&item[*key]))
            {
                continue;
            }
            let of = item["relation_name"].as_str().unwrap_or_default();
            let found = sources
                .iter()
                .filter(|(name, _)| of.is_empty() || *name == of.to_ascii_lowercase())
                .flat_map(|(_, tables)| tables.clone());
            let before = tables.len();
            tables.extend(found);
            if tables.len() > before {
                // `FROM trips` alone has a `*` that is not written down.
                let place = offset_of(item).or_else(|| offset_of(&query["from_table"]));
                offset = offset.or(place);
            }
        }
    }
    (!tables.is_empty()).then_some(Star { tables, offset })
}

/// See `Reads::passes_order`. `with` has the same for the `WITH` names visible here.
fn passes_order(query: &Value, with: &HashMap<String, BTreeSet<String>>) -> BTreeSet<String> {
    let mut with = with.clone();
    for entry in query["cte_map"]["map"].as_array().into_iter().flatten() {
        let name = entry["key"].as_str().unwrap_or_default();
        let found = passes_order(&entry["value"]["query_node"], &with);
        with.insert(name.to_ascii_lowercase(), found);
    }
    let list = |key: &str| query[key].as_array().into_iter().flatten();
    if list("modifiers").any(|modifier| modifier["type"] == "DISTINCT_MODIFIER") {
        return BTreeSet::new();
    }
    match query["type"].as_str() {
        Some("SELECT_NODE") => {
            let has_groups = list("group_sets").next().is_some()
                || query["aggregate_handling"] == "FORCE_AGGREGATES";
            match has_groups {
                true => BTreeSet::new(),
                false => passed_on(&query["from_table"], &with),
            }
        }
        // Without `ALL`, equal rows become one, and that is as with groups.
        Some("SET_OPERATION_NODE")
            if query["setop_type"] == "UNION" && query["setop_all"] == true =>
        {
            let children = list("children").chain([&query["left"], &query["right"]]);
            children
                .flat_map(|child| passes_order(child, &with))
                .collect()
        }
        // It begins with its first part, and reads its own rows in the second one. With a key,
        // a later row takes the place of an earlier one.
        Some("RECURSIVE_CTE_NODE")
            if query["union_all"] == true && list("key_targets").next().is_none() =>
        {
            let mut found = passes_order(&query["left"], &with);
            let name = query["cte_name"].as_str().unwrap_or_default();
            with.insert(name.to_ascii_lowercase(), found.clone());
            found.extend(passes_order(&query["right"], &with));
            found
        }
        _ => BTreeSet::new(),
    }
}

/// The same for what a `FROM` reads.
fn passed_on(from: &Value, with: &HashMap<String, BTreeSet<String>>) -> BTreeSet<String> {
    match from["type"].as_str() {
        Some("BASE_TABLE") => {
            let table = from["table_name"].as_str().unwrap_or_default();
            let table = table.to_ascii_lowercase();
            let known = with.get(&table).cloned();
            known.unwrap_or_else(|| BTreeSet::from([table]))
        }
        Some("SUBQUERY") => passes_order(&from["subquery"]["node"], with),
        Some("JOIN") => {
            let mut found = passed_on(&from["left"], with);
            // These only look whether the other one has the row.
            if from["join_type"] != "SEMI" && from["join_type"] != "ANTI" {
                found.extend(passed_on(&from["right"], with));
            }
            found
        }
        // The other way around it makes groups.
        Some("PIVOT")
            if from["unpivot_names"]
                .as_array()
                .is_some_and(|it| !it.is_empty()) =>
        {
            passed_on(&from["source"], with)
        }
        _ => BTreeSet::new(),
    }
}

/// What a `FROM` reads: the name of each part, and the tables of which it has
/// every column.
fn find_sources(
    from: &Value,
    with: &HashMap<String, Vec<String>>,
    found: &mut Vec<(String, Vec<String>)>,
) {
    let text = |key: &str| from[key].as_str().unwrap_or_default().to_ascii_lowercase();
    let named = |other: String| match text("alias") {
        alias if alias.is_empty() => other,
        alias => alias,
    };
    match from["type"].as_str() {
        Some("BASE_TABLE") => {
            let table = text("table_name");
            let tables = with.get(&table).cloned();
            let tables = tables.unwrap_or_else(|| vec![table.clone()]);
            found.push((named(table), tables));
        }
        Some("SUBQUERY") => {
            let inner = star(&from["subquery"]["node"], with);
            found.push((
                named(String::new()),
                inner.map_or_else(Vec::new, |star| star.tables),
            ));
        }
        Some("JOIN") => {
            find_sources(&from["left"], with, found);
            // These joins only filter the left side.
            if from["join_type"] != "SEMI" && from["join_type"] != "ANTI" {
                find_sources(&from["right"], with, found);
            }
        }
        _ => {}
    }
}

fn offset_of(value: &Value) -> Option<usize> {
    let offset = value["query_location"].as_u64()?;
    // DuckDB's way to say that there is none.
    (offset != u64::MAX).then(|| usize::try_from(offset).ok())?
}

fn is_ordered(function: &Value) -> bool {
    [
        &function["order_bys"]["orders"],
        &function["orders"],
        &function["arg_orders"],
    ]
    .iter()
    .any(|orders| orders.as_array().is_some_and(|orders| !orders.is_empty()))
}

fn find_varying(value: &Value, volatile: &HashSet<String>, found: &mut Vec<Place>) {
    let object = match value {
        Value::Array(items) => {
            for item in items {
                find_varying(item, volatile, found);
            }
            return;
        }
        Value::Object(object) => object,
        _ => return,
    };
    let mut report = |name: String| {
        found.push(Place {
            name,
            offset: offset_of(value),
        });
    };

    if let Some(name) = object.get("function_name").and_then(Value::as_str) {
        let name = name.to_ascii_lowercase();
        // `age` compares with today when it is given one date.
        let one_age = name == "age" && value["arguments"].as_array().map_or(0, Vec::len) == 1;
        if one_age || volatile.contains(&name) || CLOCK_FUNCTIONS.contains(&name.as_str()) {
            report(format!("{name}()"));
        } else if ORDER_FUNCTIONS.contains(&name.as_str()) && !is_ordered(value) {
            report(format!("{name}() without an order"));
        } else if ["start", "end"].iter().any(|side| {
            let bound = value[*side].as_str().unwrap_or_default();
            bound.ends_with("_ROWS")
        }) && !is_ordered(value)
        {
            report(format!("{name}() over `ROWS` without an order"));
        }
    }
    if let Some([column]) = value["column_names"].as_array().map(Vec::as_slice) {
        let column = column.as_str().unwrap_or_default().to_ascii_lowercase();
        if CLOCK_WORDS.contains(&column.as_str()) {
            report(column);
        }
    }
    if value["ref_type"] == "POSITIONAL" {
        report("POSITIONAL JOIN".to_owned());
    }
    // Its quartiles are estimates.
    if value["show_type"] == "SUMMARY" {
        report("SUMMARIZE".to_owned());
    }
    let modifiers = value["modifiers"].as_array().map_or(&[][..], Vec::as_slice);
    let modifier = |kind: &str| modifiers.iter().find(|modifier| modifier["type"] == kind);
    // Sorting first does not settle which of several equal rows makes the cut.
    if modifier("LIMIT_MODIFIER").is_some() || modifier("LIMIT_PERCENT_MODIFIER").is_some() {
        report("LIMIT".to_owned());
    }
    let distinct_on = modifier("DISTINCT_MODIFIER")
        .and_then(|distinct| distinct["distinct_on_targets"].as_array())
        .is_some_and(|targets| !targets.is_empty());
    if distinct_on && modifier("ORDER_MODIFIER").is_none() {
        report("DISTINCT ON without an order".to_owned());
    }
    // DuckDB's `system` sampling differs between runs even with a fixed seed.
    if let Some(sample) = object.get("sample").filter(|sample| sample.is_object())
        && (sample["repeatable"] != true || sample["method"] == "System")
    {
        report("a random sample".to_owned());
    }
    for child in object.values() {
        find_varying(child, volatile, found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables(sql: &str) -> Vec<String> {
        let reads = Parser::new()
            .expect("parser")
            .reads(sql)
            .expect("valid SQL");
        let mut names: Vec<String> = reads.tables.into_iter().map(|table| table.name).collect();
        names.sort();
        names.dedup();
        names
    }

    #[test]
    fn finds_tables_in_joins_and_subqueries() {
        let sql = "SELECT * FROM Trips t JOIN zones USING (id) WHERE x IN (SELECT id FROM other)";
        assert_eq!(tables(sql), ["other", "trips", "zones"]);
    }

    #[test]
    fn with_names_are_not_inputs() {
        assert_eq!(
            tables("WITH a AS (SELECT * FROM trips), b AS (FROM a) FROM b"),
            ["trips"]
        );
    }

    #[test]
    fn a_with_name_can_hide_the_input_it_reads() {
        assert_eq!(
            tables("WITH trips AS (SELECT * FROM trips) SELECT * FROM trips"),
            ["trips"]
        );
    }

    #[test]
    fn a_with_name_with_a_dot_does_not_hide_another_table() {
        for table in [r#""input 0"."result""#, r#""input 0".main."result""#] {
            let name = table.replace('"', "");
            let sql = format!(r#"WITH "{name}" AS (SELECT 1) SELECT * FROM {table}"#);
            assert_eq!(tables(&sql), [name]);
        }
        assert!(tables(r#"WITH "a.b" AS (SELECT 1) FROM "a.b""#).is_empty());
    }

    #[test]
    fn a_recursive_query_starts_without_its_own_name() {
        let sql = "WITH RECURSIVE far AS (SELECT a FROM far UNION ALL SELECT a FROM far) FROM far";
        assert_eq!(tables(sql), ["far"]);
        let nested = "WITH RECURSIVE far AS (
                (WITH x AS (FROM far) SELECT a FROM x) UNION ALL SELECT a FROM far
            ) FROM far";
        assert_eq!(tables(nested), ["far"]);
    }

    /// The first one is not a K but a sign for a unit, and DuckDB knows that.
    #[test]
    fn names_are_compared_like_duckdb_does() {
        assert_eq!(
            tables("WITH \"\u{212a}\" AS (SELECT 1) SELECT * FROM \"k\""),
            ["k"]
        );
        assert!(tables("WITH K AS (SELECT 1) FROM k").is_empty());
    }

    #[test]
    fn looking_around_in_duckdb_is_refused() {
        let parser = Parser::new().expect("parser");
        let refused = |sql: &str| parser.reads(sql).expect("valid SQL").refused.len();
        for sql in [
            "SELECT current_setting('temp_directory')",
            "SELECT * FROM t WHERE a = pg_catalog.Current_Setting('temp_directory')",
            "FROM (SHOW ALL TABLES)",
            "FROM (SHOW DATABASES)",
            "FROM (SHOW t)",
            "SHOW t",
        ] {
            assert_eq!(refused(sql), 1, "{sql}");
        }
        for sql in ["FROM (DESCRIBE t)", "FROM (SUMMARIZE t)", "DESCRIBE FROM t"] {
            assert_eq!(refused(sql), 0, "{sql}");
            assert_eq!(tables(sql), ["t"]);
        }
    }

    #[test]
    fn a_with_name_is_visible_only_inside_its_query() {
        let sql = "SELECT * FROM (WITH a AS (SELECT 1) SELECT * FROM a) x JOIN a ON true";
        assert_eq!(tables(sql), ["a"]);
    }

    #[test]
    fn a_recursive_query_does_not_read_itself() {
        let sql =
            "WITH RECURSIVE r AS (SELECT 1 AS n UNION ALL SELECT n + 1 FROM r WHERE n < 3) FROM r";
        assert_eq!(tables(sql), Vec::<String>::new());
    }

    #[test]
    fn functions_that_read_files_are_reported() {
        let parser = Parser::new().expect("parser");
        let reads = parser
            .reads("SELECT * FROM range(3), read_csv('x.csv')")
            .expect("valid SQL");
        let names: Vec<&str> = reads
            .unsafe_functions
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["read_csv"]);
    }

    #[test]
    fn a_star_that_hands_on_every_column_is_found() {
        let parser = Parser::new().expect("parser");
        let star = |sql: &str| {
            let star = parser.reads(sql).expect("valid SQL").star;
            star.map(|star| (star.tables.join(" "), star.offset))
        };
        for (sql, tables, at) in [
            ("SELECT * FROM t", "t", "*"),
            ("FROM T", "t", "T"),
            ("SELECT a, * FROM t JOIN u USING (id)", "t u", "*"),
            ("SELECT x.*, u.a FROM t X JOIN u USING (id)", "t", "x.*"),
            ("SELECT * REPLACE (1 AS a) FROM t", "t", "*"),
            ("SELECT * FROM t SEMI JOIN u USING (id)", "t", "*"),
            ("SELECT a FROM u UNION SELECT * FROM t", "t", "*"),
            ("SELECT * FROM (SELECT DISTINCT * FROM t)", "t", "*"),
            (
                "WITH c AS (FROM t), d AS (FROM c) SELECT * FROM d",
                "t",
                "*",
            ),
        ] {
            assert_eq!(star(sql), Some((tables.to_owned(), sql.find(at))), "{sql}");
        }
        for sql in [
            "SELECT a, b FROM t",
            "SELECT count(*) FROM t",
            "SELECT * EXCLUDE (a) FROM t",
            "SELECT * EXCLUDE (t.a) FROM t",
            "SELECT COLUMNS('a.*') FROM t",
            "SELECT min(COLUMNS(*)) FROM t",
            "SELECT u.* FROM t, (SELECT a FROM t) u",
            "WITH c AS (SELECT a FROM t) SELECT * FROM c",
            "WITH t AS (SELECT a FROM t) SELECT * FROM t",
            "SELECT a FROM t WHERE EXISTS (SELECT * FROM u)",
            "SELECT * FROM range(3)",
            "SELECT * FROM t PIVOT (sum(a) FOR b IN (1, 2))",
        ] {
            assert_eq!(star(sql), None, "{sql}");
        }
    }

    fn varies(sql: &str) -> Vec<String> {
        let reads = Parser::new()
            .expect("parser")
            .reads(sql)
            .expect("valid SQL");
        reads.varies.into_iter().map(|place| place.name).collect()
    }

    #[test]
    fn random_and_clock_values_are_noticed() {
        for (sql, expected) in [
            ("SELECT Random()", "random()"),
            ("SELECT main.uuid()", "uuid()"),
            ("SELECT now()", "now()"),
            ("SELECT current_date", "current_date"),
            ("SELECT CURRENT_TIMESTAMP", "current_timestamp"),
            ("SELECT age(d) FROM t", "age()"),
            ("SELECT sum(random()) OVER () FROM t", "random()"),
            ("SELECT list_transform([1], lambda x: random())", "random()"),
            (
                "WITH a AS (SELECT now() AS t) SELECT * FROM (FROM a)",
                "now()",
            ),
            ("SELECT * FROM t USING SAMPLE 10", "a random sample"),
            (
                "SELECT * FROM t TABLESAMPLE system(10%) REPEATABLE (1)",
                "a random sample",
            ),
        ] {
            assert_eq!(varies(sql), [expected], "{sql}");
        }
    }

    #[test]
    fn answers_that_depend_on_row_order_are_noticed() {
        for (sql, expected) in [
            ("SELECT any_value(a) FROM t", "any_value() without an order"),
            ("SELECT list(a) FROM t", "list() without an order"),
            (
                "SELECT row_number() OVER (PARTITION BY a) FROM t",
                "row_number() without an order",
            ),
            (
                "SELECT DISTINCT ON (a) b FROM t",
                "DISTINCT ON without an order",
            ),
            (
                "SELECT sum(a) OVER (ROWS UNBOUNDED PRECEDING) FROM t",
                "sum() over `ROWS` without an order",
            ),
            (
                "SELECT sum(a) OVER w FROM t WINDOW w AS (ROWS BETWEEN 1 PRECEDING AND 1 FOLLOWING)",
                "sum() over `ROWS` without an order",
            ),
            ("SELECT * FROM t POSITIONAL JOIN u", "POSITIONAL JOIN"),
            ("SUMMARIZE t", "SUMMARIZE"),
            ("SELECT * FROM (SUMMARIZE t)", "SUMMARIZE"),
            ("SELECT a FROM t LIMIT 5", "LIMIT"),
            ("SELECT a FROM t ORDER BY a LIMIT 5", "LIMIT"),
            ("SELECT a FROM t LIMIT 5%", "LIMIT"),
            ("SELECT a FROM t OFFSET 5", "LIMIT"),
            ("SELECT * FROM (SELECT 1 UNION SELECT 2 LIMIT 1)", "LIMIT"),
        ] {
            assert_eq!(varies(sql), [expected], "{sql}");
        }
    }

    #[test]
    fn repeatable_sql_is_left_alone() {
        for sql in [
            "SELECT date_trunc('month', d), age(d, e), d + INTERVAL 1 DAY FROM t",
            "SELECT 'random()' AS now FROM t -- now()",
            "SELECT * FROM t TABLESAMPLE reservoir(10) REPEATABLE (42)",
            "SELECT * FROM t TABLESAMPLE bernoulli(10%) REPEATABLE (42)",
            "SELECT list(a ORDER BY b), first(a) OVER (ORDER BY b), sum(a) OVER () FROM t",
            "SELECT DISTINCT ON (a) b FROM t ORDER BY a, b",
            "SELECT DISTINCT a FROM t",
            "SELECT sum(a) OVER (ORDER BY b ROWS 2 PRECEDING) FROM t",
            "SELECT sum(a) OVER (RANGE UNBOUNDED PRECEDING) FROM t",
            "DESCRIBE t",
        ] {
            assert_eq!(varies(sql), Vec::<String>::new(), "{sql}");
        }
    }

    /// If this fails after a DuckDB upgrade, decide whether the new function
    /// reads the clock. If it does, add it to `CLOCK_FUNCTIONS`.
    #[test]
    fn every_function_tied_to_one_query_has_been_looked_at() {
        const HARMLESS: &str = "+ - age century current_database current_schema current_schemas \
            date_diff date_part date_sub date_trunc datediff datepart datesub datetrunc day dayname \
            dayofmonth dayofweek dayofyear decade era generate_series getvariable hour in_search_path \
            isodow isoyear julian last_day make_timestamptz microsecond millennium millisecond minute \
            month monthname quarter range second strftime time_bucket timezone timezone_hour \
            timezone_minute week weekday weekofyear year yearweek";
        let parser = Parser::new().expect("parser");
        let names: Vec<String> = parser
            .connection
            .prepare(
                "SELECT DISTINCT function_name FROM duckdb_functions()
                 WHERE stability = 'CONSISTENT_WITHIN_QUERY' ORDER BY 1",
            )
            .expect("query")
            .query_map([], |row| row.get(0))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("names");
        let harmless: HashSet<&str> = HARMLESS.split_whitespace().collect();
        let new: Vec<&String> = names
            .iter()
            .filter(|name| !harmless.contains(name.as_str()))
            .filter(|name| !CLOCK_FUNCTIONS.contains(&name.as_str()))
            .collect();
        assert!(new.is_empty(), "{new:?}");
    }

    /// DuckDB does not classify its built-in macros, so look inside each one.
    #[test]
    fn built_in_macros_that_vary_are_known_by_name() {
        let parser = Parser::new().expect("parser");
        let macros: Vec<(String, String)> = parser
            .connection
            .prepare(
                "SELECT DISTINCT function_name, macro_definition FROM duckdb_functions()
                 WHERE function_type = 'macro' AND macro_definition IS NOT NULL",
            )
            .expect("query")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("macros");
        assert!(macros.len() > 50, "only {} macros", macros.len());
        let varies = |sql: String| !parser.reads(&sql).expect("valid SQL").varies.is_empty();
        let missed: Vec<&String> = macros
            .iter()
            .filter(|(_, definition)| varies(format!("SELECT {definition}")))
            .map(|(name, _)| name)
            // These wait or stop the query. Their answer is always the same.
            .filter(|name| !["assert_true", "pg_sleep"].contains(&name.as_str()))
            .filter(|name| !varies(format!("SELECT {name}(a)")))
            .collect();
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[test]
    fn offsets_are_bytes_even_after_accents() {
        let sql = "SELECT 'é日本'\nFROM trips";
        let reads = Parser::new()
            .expect("parser")
            .reads(sql)
            .expect("valid SQL");
        assert_eq!(reads.tables[0].offset, sql.find("trips"));
    }

    #[test]
    fn rejects_anything_but_one_select() {
        let parser = Parser::new().expect("parser");
        for sql in [
            "CREATE TABLE x AS SELECT 1",
            "SELECT 1; SELECT 2",
            "",
            "-- only a comment",
        ] {
            let error = parser.reads(sql).expect_err(sql);
            assert!(
                error.message.contains("single SELECT"),
                "{sql:?}: {}",
                error.message
            );
        }
    }

    #[test]
    fn sql_that_writes_is_refused() {
        let parser = Parser::new().expect("parser");
        for sql in [
            "WITH w AS (COPY (SELECT 9 AS x) TO 'a.csv') SELECT 1 AS n FROM t",
            "WITH w AS (INSERT INTO t VALUES (1) RETURNING *) FROM w",
            "WITH w AS (DELETE FROM t RETURNING *) FROM w",
            "WITH w AS (UPDATE t SET a = 1 RETURNING *) FROM w",
            "FROM (WITH w AS (COPY t TO 'a.csv') SELECT 1)",
        ] {
            let error = parser.reads(sql).expect_err(sql);
            assert_eq!(
                error.message, "a SQL node can only read: use a `run` step to write",
                "{sql}"
            );
        }
        for sql in [
            "WITH RECURSIVE r AS (SELECT 1 AS n UNION ALL SELECT n + 1 FROM r WHERE n < 3) FROM r",
            "WITH a AS MATERIALIZED (VALUES (1)) FROM a UNION (FROM t EXCEPT FROM u)",
            "SELECT (SELECT max(n) FROM t) + 1 WHERE 1 IN (FROM u)",
            "FROM t PIVOT (sum(a) FOR b IN (1, 2))",
            "FROM t UNPIVOT (a FOR b IN (c, d))",
            "SUMMARIZE t",
            "DESCRIBE t",
        ] {
            parser.reads(sql).expect(sql);
        }
    }

    #[test]
    fn groups_pass_on_no_order() {
        let parser = Parser::new().expect("parser");
        for (sql, expected) in [
            ("SELECT a FROM T WHERE a > 1 LIMIT 5", &["t"][..]),
            ("SELECT a, sum(a) OVER () FROM t", &["t"]),
            (
                "SELECT * FROM t JOIN (SELECT a FROM u) USING (a)",
                &["t", "u"],
            ),
            ("SELECT * FROM t SEMI JOIN u USING (a)", &["t"]),
            ("SELECT * FROM t WHERE a IN (SELECT a FROM u)", &["t"]),
            ("FROM t UNION ALL FROM u", &["t", "u"]),
            ("FROM t UNPIVOT (a FOR b IN (c, d))", &["t"]),
            ("WITH x AS (FROM t), t AS (FROM x) FROM t", &["t"]),
            (
                "WITH x AS (SELECT a FROM t GROUP BY a) FROM x JOIN u USING (a)",
                &["u"],
            ),
            (
                "WITH RECURSIVE r AS (SELECT a FROM t UNION ALL SELECT a + 1 FROM r, u WHERE a < 9) FROM r",
                &["t", "u"],
            ),
            (
                "WITH RECURSIVE t2 AS (FROM t), r AS (FROM t2 UNION ALL FROM r) SELECT * FROM r",
                &["t"],
            ),
            // Without `ALL`, equal rows become one.
            (
                "WITH RECURSIVE r AS (SELECT a FROM t UNION SELECT a + 1 FROM r) FROM r",
                &[],
            ),
            (
                "WITH RECURSIVE r(a) USING KEY (a) AS (FROM t UNION ALL SELECT a + 1 FROM r) FROM r",
                &[],
            ),
            (
                "WITH RECURSIVE r AS (SELECT a FROM t UNION ALL SELECT a + 1 FROM r) SELECT DISTINCT a FROM r",
                &[],
            ),
            ("SELECT a FROM t GROUP BY a", &[]),
            ("SELECT a, count(*) FROM t GROUP BY ALL", &[]),
            ("SELECT DISTINCT a FROM t", &[]),
            ("FROM t UNION FROM u", &[]),
            ("FROM t EXCEPT ALL FROM u", &[]),
            ("FROM t PIVOT (sum(a) FOR b IN (1, 2))", &[]),
        ] {
            let found = parser.reads(sql).expect(sql).passes_order;
            assert_eq!(found.iter().collect::<Vec<_>>(), expected, "{sql}");
        }
    }

    #[test]
    fn very_deep_sql_does_not_crash() {
        let nested = |depth| {
            format!(
                "SELECT {}1{} FROM trips",
                "(1 + ".repeat(depth),
                ")".repeat(depth)
            )
        };
        assert_eq!(tables(&nested(400)), ["trips"]);

        let parser = Parser::new().expect("parser");
        let error = parser.reads(&nested(5000)).expect_err("too deep");
        assert!(error.message.contains("depth"), "{}", error.message);
    }
}
