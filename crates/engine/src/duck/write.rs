//! Writes out a table as text, for a file or to paste it somewhere else. Every value is as it
//! is in the table: nothing is cut, rounded or changed. Only a few rows are in memory at once.

use std::path::PathBuf;
use std::thread::available_parallelism;

use duckdb::arrow::array::{Array, AsArray};
use serde::{Deserialize, Serialize};

use super::peek::sifted;
use super::sift::Sift;
use super::worker::{columns, name, open_only, quote};
use crate::computer;
use crate::run::{Failure, Source};

/// So many bytes go out at once. The last row of a part can make it longer.
const PART: usize = 64 * 1024;

/// No piece is longer, also if one row is. Whoever waits for them counts them and not their length.
const LONGEST_PART: usize = 1024 * 1024;

/// So many threads read at most.
const THREADS: usize = 4;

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
    write_all(wanted, part).map_err(plainly)
}

/// DuckDB calls both the memory and its temporary files memory, and gives advice that nobody can
/// follow here.
fn plainly(failure: Failure) -> Failure {
    let message = failure.message.to_lowercase();
    if !message.starts_with("out of memory error") {
        return failure;
    }
    Failure::new(match message.contains("max_temp_directory_size") {
        true => "there is not enough free room on the disk to sort this table",
        false => "this table needs more memory than there is for it",
    })
}

fn write_all(wanted: &Writing, part: &mut dyn FnMut(String)) -> Result<Written, Failure> {
    let (rows, bytes) = wanted.most.unwrap_or((usize::MAX, usize::MAX));
    let mut settings = String::new();
    if wanted.sift.sort.is_none() {
        // DuckDB would keep all that it read as long as there is room, and nothing reads it twice.
        // Each thread needs some for every column, so only a few of them share it. More would not
        // be faster, because the text is written by one.
        settings += "SET memory_limit = '2GB';";
        let threads = match wanted.sift.is_empty() && wanted.most.is_some() {
            // Others would read on while the first rows are there already.
            true => 1,
            false => available_parallelism().map_or(1, |all| all.get().min(THREADS)),
        };
        settings += &format!("SET threads = {threads};");
    }
    if let Some(spill) = &wanted.spill {
        if let Some(room) = spill.parent().and_then(computer::to_spare) {
            settings += &format!("SET max_temp_directory_size = '{room} B';");
        }
        let spill = quote(&spill.to_string_lossy());
        settings += &format!("SET temp_directory = {spill};");
    }
    let (duckdb, from) = open_only(&wanted.source, &settings)?;
    let from = format!("FROM {from}");
    let all = columns(&duckdb, &from)?;
    let values: Vec<String> = all
        .iter()
        .map(|(column, _)| format!("CAST({} AS VARCHAR)", name(column)))
        .collect();
    let limit = match wanted.most {
        // One more says whether there are more. Without a sort, the rows come one after another, and
        // this would only make DuckDB collect all of them first.
        Some((rows, _)) if wanted.sift.sort.is_some() => format!(" LIMIT {}", rows + 1),
        _ => String::new(),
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
                pass_on(std::mem::take(&mut text), part);
            }
        }
    }
    if !text.is_empty() {
        pass_on(text, part);
    }
    Ok(written)
}

fn pass_on(mut text: String, part: &mut dyn FnMut(String)) {
    while text.len() > LONGEST_PART {
        let rest = text.split_off(text.floor_char_boundary(LONGEST_PART));
        part(std::mem::replace(&mut text, rest));
    }
    part(text);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Only so many pieces wait on their way, and this says how much that is.
    #[test]
    fn a_row_with_a_very_long_text_goes_on_in_pieces() {
        let text = format!("a{}", "é".repeat(LONGEST_PART));
        let mut all = Vec::new();
        pass_on(text.clone(), &mut |piece| all.push(piece));
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|piece| piece.len() <= LONGEST_PART));
        assert_eq!(all.concat(), text);
        pass_on("short".to_owned(), &mut |piece| all = vec![piece]);
        assert_eq!(all, ["short"]);
    }

    #[test]
    fn what_does_not_fit_is_said_plainly() {
        for (said, plain) in [
            (
                "Out of Memory Error: failed to offload data block of size 256.0 KiB.\n\
                 This limit was set by the 'max_temp_directory_size' setting.",
                "there is not enough free room on the disk to sort this table",
            ),
            (
                "Out of Memory Error: could not allocate block of size 256.0 KiB",
                "this table needs more memory than there is for it",
            ),
            ("there is no column 'x'", "there is no column 'x'"),
        ] {
            assert_eq!(plainly(Failure::new(said)).message, plain);
        }
    }
}
