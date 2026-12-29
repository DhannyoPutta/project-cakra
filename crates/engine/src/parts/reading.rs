//! What a part has at hand to count: its tables, its settings and DuckDB.

use std::collections::BTreeMap;

use duckdb::Connection;

use super::figure::Val;
use super::{Given, Show, Takes, find};
use crate::duck::table::{Column, MOST_ROWS, Table, too_large};
use crate::run::Failure;

pub(crate) struct Reading<'a> {
    pub duckdb: &'a Connection,
    /// By the setting that names each.
    pub tables: BTreeMap<&'static str, Table>,
    /// No part has more than one.
    pub images: Option<Listing>,
    pub show: &'a Show,
}

/// Which images a result has.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Listing {
    /// What the user calls the result.
    pub called: String,
    /// Nothing if the result is an image itself.
    pub names: Option<Vec<String>>,
}

impl Reading<'_> {
    /// The table that most parts have only one of.
    pub fn table(&self) -> &Table {
        self.tables.values().next().expect("a part has a table")
    }

    /// The second one, which `with` names.
    pub fn other(&self) -> &Table {
        self.tables
            .values()
            .next_back()
            .expect("a part has a table")
    }

    /// What a query reads from. Larger ones than a chart can be made of are refused first.
    pub fn from(&self) -> &str {
        &self.table().from
    }

    /// The column that a setting names. It is needed, so it is there.
    pub fn column(&self, setting: &str) -> Result<&Column, Failure> {
        self.table()
            .column(self.show.text(setting).unwrap_or_default())
    }

    /// The same for one with numbers, as DuckDB reads it.
    pub fn numbers(&self, setting: &str) -> Result<String, Failure> {
        self.table()
            .numbers(self.show.text(setting).unwrap_or_default())
    }

    /// Whether somebody gave this setting.
    pub fn has(&self, setting: &str) -> bool {
        self.show.settings.contains_key(setting)
    }

    pub fn is_on(&self, setting: &str) -> bool {
        self.show.settings.get(setting) == Some(&Given::Yes(true))
    }

    pub fn number(&self, setting: &str) -> Option<f64> {
        match self.show.settings.get(setting) {
            Some(Given::Number(number)) => Some(*number),
            _ => None,
        }
    }

    pub fn whole(&self, setting: &str) -> Option<u64> {
        match self.show.settings.get(setting) {
            Some(Given::Number(number)) => Some(*number as u64),
            _ => None,
        }
    }

    /// The word that somebody chose, or the first one.
    pub fn word(&self, setting: &str) -> &str {
        let first = || {
            let setting = find(&self.show.part)?.setting(setting)?;
            match setting.takes {
                Takes::OneOf { words } => words.first().copied(),
                _ => None,
            }
        };
        self.show.text(setting).or_else(first).unwrap_or_default()
    }

    pub fn one<T>(
        &self,
        sql: &str,
        read: impl FnOnce(&duckdb::Row<'_>) -> duckdb::Result<T>,
    ) -> Result<T, Failure> {
        Ok(self.duckdb.query_row(sql, [], read)?)
    }

    pub fn all<T>(
        &self,
        sql: &str,
        read: impl FnMut(&duckdb::Row<'_>) -> duckdb::Result<T>,
    ) -> Result<Vec<T>, Failure> {
        let mut statement = self.duckdb.prepare(sql)?;
        let rows = statement.query_map([], read)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Reads row after row without keeping them.
    pub fn each(
        &self,
        sql: &str,
        mut read: impl FnMut(&duckdb::Row<'_>) -> duckdb::Result<()>,
    ) -> Result<(), Failure> {
        let mut statement = self.duckdb.prepare(sql)?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            read(row)?;
        }
        Ok(())
    }

    /// Refuses a table with too many rows. Those with a known number were refused before.
    /// How many rows a query gives.
    pub fn count(&self, sql: &str) -> Result<u64, Failure> {
        self.one(&format!("SELECT count(*) FROM ({sql})"), |row| row.get(0))
    }

    pub fn refuse_large(&self, rows: u64) -> Result<(), Failure> {
        match rows > MOST_ROWS {
            true => Err(too_large(&self.table().called)),
            false => Ok(()),
        }
    }
}

/// How much of `before` a change is, in percent. Nobody can say how many percent more than nothing
/// something is, and against nearly nothing it can be more than a number can be.
pub(super) fn share_of(change: f64, before: f64) -> Option<Val> {
    let percent = (change / before * 100.0).abs();
    (before > 0.0 && percent.is_finite()).then_some(Val::Percent { percent })
}

/// `1,200 rows`
pub(super) fn counted(count: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        with_commas(count),
        if count == 1 { one } else { many }
    )
}

fn with_commas(count: u64) -> String {
    let digits = count.to_string();
    let mut all = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            all.push(',');
        }
        all.push(digit);
    }
    all
}

/// `a, b and c`
pub(super) fn listed(names: &[String]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// A number in a sentence of ours, with as few digits as it needs.
pub(super) fn plain(number: f64) -> String {
    let rounded: f64 = format!("{number:.6e}").parse().unwrap_or(number);
    rounded.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_have_commas() {
        assert_eq!(counted(1, "row", "rows"), "1 row");
        assert_eq!(counted(0, "row", "rows"), "0 rows");
        assert_eq!(counted(1_234_567, "row", "rows"), "1,234,567 rows");
        assert_eq!(counted(100_000, "row", "rows"), "100,000 rows");
        assert_eq!(plain(0.1 + 0.2), "0.3");
        assert_eq!(plain(10.0), "10");
    }
}
