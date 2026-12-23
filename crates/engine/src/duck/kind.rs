//! The names of types, such as `INTEGER` or `STRUCT(a VARCHAR, b DATE[])`.
//!
//! They come from the files that a project brings, and some become part of our
//! own SQL. A DuckDB file can give a type any name, also one that ends our
//! statement and starts another.

use duckdb::Connection;

use super::guess::tree;
use crate::run::Failure;

/// Refuses every column whose type is not simply a type.
pub(super) fn check<'a>(
    duckdb: &Connection,
    columns: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<(), Failure> {
    let columns: Vec<(&str, &str)> = columns.collect();
    let wrong = |name: &str| {
        Failure::new(format!(
            "the column `{name}` has a type that cannot be used here"
        ))
    };
    if let Some((name, _)) = columns.iter().find(|(_, kind)| !is_closed(kind)) {
        return Err(wrong(name));
    }
    // All at once is much quicker. After the check above, none of them can reach
    // into the next one.
    let is_type = |some: &[(&str, &str)]| {
        let casts = some.iter().map(|(_, kind)| format!("(NULL::{kind})"));
        let sql = format!("SELECT {}", casts.collect::<Vec<_>>().join(", "));
        let tree = tree(duckdb, &sql).unwrap_or_default();
        let found = tree.pointer("/statements/0/node/select_list");
        found.and_then(|found| found.as_array()).is_some_and(|all| {
            let mut all = all.iter();
            all.len() == some.len()
                && all.all(|one| one["class"] == "CAST" && one["child"]["class"] == "CONSTANT")
        })
    };
    if columns.is_empty() || is_type(&columns) {
        return Ok(());
    }
    let one = columns
        .iter()
        .find(|column| !is_type(std::slice::from_ref(column)));
    Err(wrong(one.map_or("", |(name, _)| *name)))
}

/// Whether a text has only words, numbers and names in quotation marks, and each
/// bracket closes again. So no comment, no second statement and no comma that is
/// not inside of brackets.
fn is_closed(kind: &str) -> bool {
    let mut open = Vec::new();
    let mut quote = None;
    for next in kind.chars() {
        match (quote, next) {
            // Two of them in a name close it and open it again.
            (Some(mark), _) => {
                if mark == next {
                    quote = None;
                }
            }
            (None, '\'' | '"') => quote = Some(next),
            (None, '(' | '[') => open.push(next),
            (None, ')') if open.pop() == Some('(') => {}
            (None, ']') if open.pop() == Some('[') => {}
            (None, ',') if !open.is_empty() => {}
            (None, ' ' | '_') => {}
            (None, _) if next.is_ascii_alphanumeric() => {}
            _ => return false,
        }
    }
    quote.is_none() && open.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_types_are_types() {
        let duckdb = super::super::worker::open().expect("open");
        let is_ok = |kind: &str| check(&duckdb, [("x", kind)].into_iter()).is_ok();
        // As DuckDB writes them.
        for cast in [
            "1",
            "1.5::DECIMAL(18, 3)",
            "now()",
            "[[1]]::INTEGER[2][]",
            "MAP {'a': [DATE '2026-01-01']}",
            "{'a b': 1, 'Ünï\"c)': 'x', 'select': NULL::HUGEINT, '--': 1}",
            "'a''),(--'::ENUM('a''),(--', ';')",
            "union_value(\"a;\" := 1)",
            "'x'::BLOB",
            "'{}'::JSON",
            "INTERVAL 1 DAY",
            "uuid()",
            "TIME '10:00'",
            "'101'::BIT",
        ] {
            let sql = format!("SELECT column_type FROM (DESCRIBE SELECT {cast} AS x)");
            let kind: String = duckdb.query_row(&sql, [], |row| row.get(0)).expect(cast);
            assert!(is_ok(&kind), "{kind}");
        }
        for kind in [
            "INTEGER); COPY (SELECT 1) TO 'x'; --",
            "INTEGER, 1",
            "INTEGER --",
            "INTEGER /*",
            "INTEGER) AS (SELECT 1",
            "INTEGER AS y",
            "INTEGER DEFAULT 1",
            "INTEGER IN (SELECT 1)",
            "INTEGER 'a",
            "INTEGER]",
            "INTEGER FROM t",
            "",
        ] {
            assert!(!is_ok(kind), "{kind}");
        }
    }
}
