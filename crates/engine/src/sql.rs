//! Finds out what a SQL node reads, using DuckDB's own parser. Nothing is run.

use std::collections::HashSet;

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

/// Enough for the deepest expression DuckDB accepts by default.
const STACK_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reads {
    pub tables: Vec<Place>,
    pub unsafe_functions: Vec<Place>,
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
}

impl Parser {
    pub fn new() -> Result<Self, duckdb::Error> {
        Ok(Self {
            connection: Connection::open_in_memory()?,
        })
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
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, || read_syntax_tree(&json))
                .map_err(|error| SqlError::new(error.to_string()))?
                .join()
                .unwrap_or_else(|_| Err(SqlError::new("this SQL is too complex to check")))
        })
    }
}

fn read_syntax_tree(json: &str) -> Result<Reads, SqlError> {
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
    collect(&tree["statements"][0], &[], &mut reads);
    Ok(reads)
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

    let offset = object
        .get("query_location")
        .and_then(Value::as_u64)
        .and_then(|offset| usize::try_from(offset).ok());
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
                .to_lowercase();
            if !local.contains(&name) {
                reads.tables.push(Place { name, offset });
            }
        }
        Some("TABLE_FUNCTION") => {
            let name = value["function"]["function_name"]
                .as_str()
                .unwrap_or_default();
            if !SAFE_FUNCTIONS.contains(&name.to_lowercase().as_str()) {
                reads.unsafe_functions.push(Place {
                    name: name.to_owned(),
                    offset,
                });
            }
        }
        _ => {}
    }

    // Each `WITH` query sees the ones before it, and itself only if recursive.
    let mut visible = local.to_vec();
    for entry in value["cte_map"]["map"].as_array().into_iter().flatten() {
        let name = entry["key"].as_str().unwrap_or_default().to_lowercase();
        let recursive = entry["value"]["query_node"]["type"] == "RECURSIVE_CTE_NODE";
        if recursive {
            visible.push(name.clone());
        }
        collect(&entry["value"], &visible, reads);
        if !recursive {
            visible.push(name);
        }
    }
    for (key, child) in object {
        if key != "cte_map" {
            collect(child, &visible, reads);
        }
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
