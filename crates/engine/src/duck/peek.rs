//! Reads some rows of a table, each value as a short text. An agent gets the first ones, so
//! the rest of the table is not read, and that is no work that a wallet has to pay data for.

use duckdb::Connection;
use serde::{Deserialize, Serialize};

use super::sift::Sift;
use super::worker::{columns, name, open_only, quote};
use crate::run::{Failure, Source};

/// Counting the rows of a text file reads all of it, so larger ones are not counted.
const QUICK_TO_COUNT: u64 = 16 * 1024 * 1024;

/// More columns than anybody reads, and few enough that a file cannot make this slow.
pub(super) const MOST_COLUMNS: usize = 100;

/// So many bytes of text come at once, however many rows somebody wants.
const MOST_BYTES: usize = 128 * 1024 * 1024;

/// Nothing stands for a value that is not there.
type Row = Vec<Option<String>>;

/// What to read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wanted {
    pub source: Source,
    /// Without any, the first ones.
    pub columns: Vec<String>,
    /// How many rows come before the first one.
    pub skip: usize,
    pub rows: usize,
    /// Whether to count the rows of a small text file too.
    pub counts: bool,
    /// How many characters of each value. One more comes, if there are more.
    pub characters: usize,
    /// With anything in it, all of the table is read.
    #[serde(default)]
    pub sift: Sift,
}

/// The start of a table, or a later part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Start {
    /// The name and the type of each column.
    pub columns: Vec<(String, String)>,
    /// How many columns nobody asked for and that are not here.
    pub more_columns: usize,
    pub rows: Vec<Row>,
    /// Of the whole table, if it says so itself.
    pub all_rows: Option<u64>,
    /// How many of them fit the filters. Only the first page counts them.
    #[serde(default)]
    pub fits: Option<u64>,
    /// Whether there are more rows than these.
    pub has_more: bool,
}

pub(super) fn peek(wanted: &Wanted) -> Result<Start, Failure> {
    // One thread, because others would read on while the first rows are there already. To sort
    // or filter, all of them are needed.
    let threads = match wanted.sift.is_empty() {
        true => "SET threads = 1;",
        false => "",
    };
    let (duckdb, from) = open_only(&wanted.source, threads)?;
    let from = format!("FROM {from}");
    let all = columns(&duckdb, &from)?;
    let picked = pick(&all, &wanted.columns)?;
    let values: Vec<String> = picked
        .iter()
        .map(|(column, _)| {
            let most = wanted.characters + 1;
            format!("left(CAST({} AS VARCHAR), {most})", name(column))
        })
        .collect();
    let sifted = sifted(&duckdb, &wanted.sift, &all, &from)?;
    let sql = format!(
        "SELECT {} {} LIMIT {} OFFSET {}",
        values.join(", "),
        sifted.rows,
        wanted.rows + 1,
        wanted.skip
    );
    let mut statement = duckdb.prepare(&sql)?;
    let rows = statement.query_map([], |row| (0..picked.len()).map(|at| row.get(at)).collect())?;
    let (rows, has_more) = up_to(rows, wanted.rows, MOST_BYTES)?;
    let is_counted = match &wanted.source {
        // Both write down how many there are, and others have to be read.
        Source::Saved(_) | Source::Parquet(_) => true,
        Source::Csv(path) if wanted.counts => {
            std::fs::metadata(path).is_ok_and(|file| file.len() <= QUICK_TO_COUNT)
        }
        _ => false,
    };
    let (all_rows, fits) = match (wanted.sift.is_empty(), is_counted) {
        (true, true) => {
            let count = format!("SELECT count(*) {from}");
            (Some(duckdb.query_row(&count, [], |row| row.get(0))?), None)
        }
        (false, _) if wanted.skip == 0 => {
            let fits = sifted
                .condition
                .map(|fits| format!(" FILTER (WHERE {fits})"));
            let count = format!(
                "SELECT count(*), count(*){} {from}",
                fits.unwrap_or_default()
            );
            duckdb.query_row(&count, [], |row| Ok((row.get(0)?, row.get(1)?)))?
        }
        _ => (None, None),
    };
    let more_columns = match wanted.columns.is_empty() {
        true => all.len() - picked.len(),
        false => 0,
    };
    Ok(Start {
        columns: picked,
        more_columns,
        rows,
        all_rows,
        fits,
        has_more,
    })
}

/// The first rows, and whether there are more. All of them are in the memory at once.
fn up_to<E>(
    all: impl Iterator<Item = Result<Row, E>>,
    most: usize,
    most_bytes: usize,
) -> Result<(Vec<Row>, bool), E> {
    let (mut rows, mut bytes) = (Vec::new(), 0);
    for row in all {
        let row = row?;
        if rows.len() >= most || bytes > most_bytes {
            return Ok((rows, true));
        }
        bytes += row.iter().flatten().map(String::len).sum::<usize>();
        rows.push(row);
    }
    Ok((rows, false))
}

pub(super) struct Sifted {
    /// Where the rows come from, and in which order.
    pub rows: String,
    condition: Option<String>,
}

pub(super) fn sifted(
    duckdb: &Connection,
    sift: &Sift,
    all: &[(String, String)],
    from: &str,
) -> Result<Sifted, Failure> {
    let condition = sift.condition(duckdb, all)?;
    let mut row = "the row".to_owned();
    while all
        .iter()
        .any(|(column, _)| column.eq_ignore_ascii_case(&row))
    {
        row.push('_');
    }
    let row = name(&row);
    let fits = condition.as_ref().map(|fits| format!(" WHERE {fits}"));
    let fits = fits.unwrap_or_default();
    let rows = match sift.order(all, &row)? {
        Some(order) => {
            format!("FROM (SELECT *, row_number() OVER () AS {row} {from}){fits} {order}")
        }
        None => format!("{from}{fits}"),
    };
    Ok(Sifted { rows, condition })
}

/// The columns with these names. As in SQL, capital letters do not matter.
fn pick(all: &[(String, String)], wanted: &[String]) -> Result<Vec<(String, String)>, Failure> {
    if wanted.is_empty() {
        return Ok(all.iter().take(MOST_COLUMNS).cloned().collect());
    }
    if wanted.len() > MOST_COLUMNS {
        return Err(Failure::new(format!(
            "only {MOST_COLUMNS} columns can be read at once"
        )));
    }
    let find = |wanted: &String| find(all, wanted).cloned();
    wanted.iter().map(find).collect()
}

pub(super) fn find<'a>(
    all: &'a [(String, String)],
    wanted: &str,
) -> Result<&'a (String, String), Failure> {
    let exact = all.iter().find(|(column, _)| column == wanted);
    let similar = || {
        let mut all = all.iter();
        all.find(|(column, _)| column.to_lowercase() == wanted.to_lowercase())
    };
    let found = exact.or_else(similar);
    found.ok_or_else(|| Failure::new(format!("there is no column {}", quote(wanted))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_end_it_before_the_last_row() {
        let rows = || (0..100).map(|_| Ok::<_, Failure>(vec![Some("a".repeat(10)), None]));
        let many = |most, bytes| {
            let (rows, has_more) = up_to(rows(), most, bytes).expect("rows");
            (rows.len(), has_more)
        };
        assert_eq!(many(100, 1000), (100, false));
        assert_eq!(many(20, 1000), (20, true));
        assert_eq!(many(100, 95), (10, true));
    }
}
