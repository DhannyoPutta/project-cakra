//! Writes out a table as text, for a file or to paste it somewhere else. Every value is as it
//! is in the table: nothing is cut, rounded or changed. Only a few rows are in memory at once.

use std::path::PathBuf;

use duckdb::arrow::array::{Array, AsArray};
use serde::{Deserialize, Serialize};

use super::peek::sifted;
use super::sift::Sift;
use super::worker::{columns, name, open_only, quote};
use crate::run::{Failure, Source};

/// So many bytes go out at once. The last row of a part can make it longer.
const PART: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Form {
    /// For a file. An empty text has quotes, and a value that is not there has none.
    Csv,
    /// With tabs, as spreadsheets paste it.
    Tabs,
}

/// What to write, and how.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Writing {
    pub source: Source,
    pub sift: Sift,
    pub form: Form,
    /// At most so many rows, and so many bytes of whole rows. Nothing means all of them.
    pub most: Option<(usize, usize)>,
    /// Where DuckDB puts what does not fit in memory while it sorts.
    pub spill: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub rows: u64,
    /// Whether there are more rows than these.
    pub has_more: bool,
}

pub(super) fn write(wanted: &Writing, part: &mut dyn FnMut(String)) -> Result<Written, Failure> {
    let (rows, bytes) = wanted.most.unwrap_or((usize::MAX, usize::MAX));
    let mut settings = String::new();
    if wanted.sift.is_empty() && wanted.most.is_some() {
        // Others would read on while the first rows are there already.
        settings += "SET threads = 1;";
    }
    if let Some(spill) = &wanted.spill {
        let spill = quote(&spill.to_string_lossy());
        settings += &format!("SET temp_directory = {spill};");
    }
    if wanted.sift.sort.is_none() {
        // DuckDB would keep all that it read as long as there is room, and nothing reads it twice.
        settings += "SET memory_limit = '1GB';";
    }
    let (duckdb, from) = open_only(&wanted.source, &settings)?;
    let from = format!("FROM {from}");
    let all = columns(&duckdb, &from)?;
    let values: Vec<String> = all
        .iter()
        .map(|(column, _)| format!("CAST({} AS VARCHAR)", name(column)))
        .collect();
    let limit = match wanted.most {
        // One more says whether there are more.
        Some((rows, _)) => format!(" LIMIT {}", rows + 1),
        None => String::new(),
    };
    let sifted = sifted(&duckdb, &wanted.sift, &all, &from)?;
    let sql = format!("SELECT {} {}{limit}", values.join(", "), sifted.rows);

    let mut text = String::new();
    let names = all.iter().map(|(name, _)| Some(&name[..]));
    wanted.form.add(&mut text, names);
    let mut written = Written {
        rows: 0,
        has_more: false,
    };
    let mut sent = 0;
    let mut statement = duckdb.prepare(&sql)?;
    'all: for batch in statement.stream_arrow([])? {
        let batch = batch?;
        let columns: Vec<_> = batch
            .columns()
            .iter()
            .map(|column| column.as_string_opt::<i32>())
            .collect::<Option<_>>()
            .ok_or_else(|| Failure::new("DuckDB gave something else than text"))?;
        for row in 0..batch.num_rows() {
            if written.rows >= rows as u64 {
                written.has_more = true;
                break 'all;
            }
            let end = text.len();
            let cells = columns
                .iter()
                .map(|column| column.is_valid(row).then(|| column.value(row)));
            wanted.form.add(&mut text, cells);
            if sent + text.len() > bytes {
                if written.rows == 0 {
                    return Err(Failure::new("one row of this table is too long for that"));
                }
                text.truncate(end);
                written.has_more = true;
                break 'all;
            }
            written.rows += 1;
            if text.len() >= PART {
                sent += text.len();
                part(std::mem::take(&mut text));
            }
        }
    }
    if !text.is_empty() {
        part(text);
    }
    Ok(written)
}

impl Form {
    /// Adds one row.
    fn add<'a>(self, text: &mut String, cells: impl ExactSizeIterator<Item = Option<&'a str>>) {
        let is_alone = cells.len() == 1;
        for (at, cell) in cells.enumerate() {
            if at > 0 {
                text.push(match self {
                    Self::Csv => ',',
                    Self::Tabs => '\t',
                });
            }
            let needs_quotes = match (self, cell) {
                // An empty line would be no row.
                (Self::Csv, None) => is_alone,
                (Self::Csv, Some(cell)) => {
                    cell.is_empty()
                        || cell.starts_with(' ')
                        || cell.ends_with(' ')
                        || cell.contains([',', '"', '\n', '\r'])
                }
                (Self::Tabs, None) => false,
                (Self::Tabs, Some(cell)) => {
                    cell.starts_with('"') || cell.contains(['\t', '\n', '\r'])
                }
            };
            let cell = cell.unwrap_or_default();
            if needs_quotes {
                text.push('"');
                text.push_str(&cell.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(cell);
            }
        }
        text.push('\n');
    }
}
