//! Opens the tables of a chart, so that only they can be read, and finds their columns.

use duckdb::Connection;

use super::draw::Across;
use super::worker::{Sources, check_saved, columns, open};
use crate::approval::visible;
use crate::run::{Failure, Source};
use crate::similar::{did_you_mean, similar};

/// All rows are read, so larger tables need a step that makes them smaller.
pub(crate) const MOST_ROWS: u64 = 50_000_000;
/// The same for text files, in bytes, because these are slower to read.
const LONGEST_FILE: u64 = 256 * 1024 * 1024;
/// The longest word below a chart, in characters.
const LONGEST_WORD: usize = 100;
/// The longest name of a group. Nobody reads more, but two may only differ later.
const LONGEST_NAME: usize = 1000;

/// A table that can be read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Table {
    /// What the user calls it.
    pub called: String,
    /// What stands behind `FROM`.
    pub from: String,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Column {
    pub name: String,
    pub kind: String,
}

/// Opens each of them, by what the user calls it. Nothing else can be read then.
pub(super) fn tables(all: &[(String, Source)]) -> Result<(Connection, Vec<Table>), Failure> {
    for (called, source) in all {
        if let Source::Csv(path) = source
            && std::fs::metadata(path).is_ok_and(|file| file.len() > LONGEST_FILE)
        {
            return Err(too_large(called));
        }
    }
    let duckdb = open()?;
    let mut sources = Sources {
        duckdb: &duckdb,
        allowed: Vec::new(),
        folders: Vec::new(),
        saved: std::collections::BTreeMap::new(),
    };
    let from: Result<Vec<_>, _> = all.iter().map(|(_, source)| sources.from(source)).collect();
    let from = from?;
    // One thread, so that the same table always gives the same picture.
    duckdb.execute_batch(&format!(
        "SET threads = 1;
         SET allowed_paths = [{}];
         SET enable_external_access = false;
         SET lock_configuration = true;",
        sources.allowed.join(", ")
    ))?;
    for database in sources.saved.values() {
        check_saved(&duckdb, database)?;
    }
    let open = all.iter().zip(from).map(|((called, source), from)| {
        // Both write down how many rows they have, so this reads nothing. It comes first,
        // because what follows reads all of them, also the ones that have no place in the chart.
        if matches!(source, Source::Saved(_) | Source::Parquet(_)) {
            let count = format!("SELECT count(*) FROM {from}");
            let rows: u64 = duckdb.query_row(&count, [], |row| row.get(0))?;
            if rows > MOST_ROWS {
                return Err(too_large(called));
            }
        }
        let columns = columns(&duckdb, &format!("FROM {from}"))?.into_iter();
        let columns = columns.map(|(name, kind)| Column { name, kind });
        Ok(Table {
            called: called.clone(),
            from,
            columns: columns.collect(),
        })
    });
    let open = open.collect::<Result<Vec<_>, Failure>>()?;
    Ok((duckdb, open))
}

impl Table {
    /// As in SQL, capital letters do not matter.
    pub fn column(&self, wanted: &str) -> Result<&Column, Failure> {
        let exact = self.columns.iter().find(|column| column.name == wanted);
        let alike = || {
            let wanted = wanted.to_lowercase();
            let mut all = self.columns.iter();
            all.find(|column| column.name.to_lowercase() == wanted)
        };
        if let Some(column) = exact.or_else(alike) {
            return Ok(column);
        }
        let meant = similar(wanted, self.columns.iter().map(|column| &column.name[..]));
        let meant = meant.map(|column| format!(". {}", did_you_mean(&visible(column))));
        Err(Failure::new(format!(
            "`{}` has no column `{}`{}",
            visible(&self.called),
            visible(wanted),
            meant.unwrap_or_default()
        )))
    }

    /// One with numbers. What is no number, such as the result of 0/0, is empty in it.
    pub fn numbers(&self, wanted: &str) -> Result<String, Failure> {
        let column = self.column(wanted)?;
        if !is_number(&column.kind) {
            return Err(Failure::new(format!(
                "`{}` in `{}` has no numbers",
                visible(&column.name),
                visible(&self.called)
            )));
        }
        let number = format!("CAST({} AS DOUBLE)", column.sql());
        Ok(format!("CASE WHEN isfinite({number}) THEN {number} END"))
    }
}

impl Column {
    pub fn sql(&self) -> String {
        super::worker::name(&self.name)
    }

    /// Its values as names. The same number is the same name, also if one table says 1 and
    /// another one 1.0.
    pub fn words(&self) -> String {
        let column = self.sql();
        let words = format!("left(CAST({column} AS VARCHAR), {LONGEST_NAME})");
        // Above this, a number with a point cannot hold every whole one. A decimal always can.
        let is_exact = match self.kind.as_str() {
            "FLOAT" | "DOUBLE" => format!("abs({column}) < 9007199254740992 AND "),
            kind if kind.starts_with("DECIMAL(") => String::new(),
            _ => return words,
        };
        format!(
            "CASE WHEN {is_exact}{column} = floor({column}) \
             THEN CAST(CAST({column} AS HUGEINT) AS VARCHAR) ELSE {words} END"
        )
    }

    /// What it is from left to right.
    pub fn across(&self) -> Across {
        match &self.kind[..] {
            "DATE" => Across::Day,
            kind if kind.starts_with("TIMESTAMP") => Across::Time,
            kind if is_number(kind) => Across::Number,
            _ => Across::Word,
        }
    }

    /// Where a value stands from left to right, as a number or a word, and whether it stands
    /// anywhere at all.
    pub fn place(&self) -> (String, String) {
        let column = self.sql();
        match self.across() {
            Across::Day | Across::Time => (
                // Without a time zone, a day is the same day everywhere. DuckDB cannot make
                // milliseconds of nanoseconds.
                match self.kind == "TIMESTAMP_NS" {
                    true => format!("CAST(epoch_ms(CAST({column} AS TIMESTAMP)) AS DOUBLE)"),
                    false => format!("CAST(epoch_ms({column}) AS DOUBLE)"),
                },
                format!("{column} IS NOT NULL AND isfinite({column})"),
            ),
            Across::Number => (
                format!("CAST({column} AS DOUBLE)"),
                format!("isfinite(CAST({column} AS DOUBLE))"),
            ),
            Across::Word => (
                format!("left(CAST({column} AS VARCHAR), {LONGEST_WORD})"),
                format!("{column} IS NOT NULL"),
            ),
        }
    }
}

pub(crate) fn is_number(kind: &str) -> bool {
    let whole = kind.strip_prefix('U').unwrap_or(kind);
    let is_whole = ["TINYINT", "SMALLINT", "INTEGER", "BIGINT", "HUGEINT"].contains(&whole);
    let is_decimal = kind.starts_with("DECIMAL(") && kind.ends_with(')');
    is_whole || is_decimal || matches!(kind, "FLOAT" | "DOUBLE")
}

pub(crate) fn too_large(called: &str) -> Failure {
    Failure::new(format!(
        "`{}` is too large to draw. Add a step that makes it smaller, and draw what that gives",
        visible(called)
    ))
}
