//! Counts the rows and columns of a table that a program gets or gives, without
//! reading a large file whole. What cannot be counted is `None`. The files can
//! come from anyone, so nothing in them is trusted.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// A CSV file has to be read whole for this, so only small ones are.
const MOST_CSV: u64 = 8_000_000;

/// The end of a Parquet file describes it. This is much more than anyone needs.
const MOST_END: u64 = 16 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tally {
    pub rows: u64,
    pub columns: u64,
}

pub(crate) fn tally(path: &Path) -> Option<Tally> {
    // Opening something special, such as a pipe, could wait forever.
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    match path.extension()?.to_str()? {
        "parquet" => parquet(path),
        "csv" => csv(path),
        _ => None,
    }
}

/// The first line has the names. A line can end inside quotes without ending
/// the row.
fn csv(path: &Path) -> Option<Tally> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > MOST_CSV {
        return None;
    }
    let mut file = BufReader::new(file.take(MOST_CSV));
    let (mut rows, mut columns) = (0_u64, 1_u64);
    let (mut is_quoted, mut is_empty) = (false, true);
    loop {
        let bytes = file.fill_buf().ok()?;
        if bytes.is_empty() {
            break;
        }
        for byte in bytes {
            match byte {
                b'"' => is_quoted = !is_quoted,
                b'\n' if !is_quoted => {
                    rows += u64::from(!is_empty);
                    is_empty = true;
                    continue;
                }
                b',' if !is_quoted && rows == 0 => columns += 1,
                b'\r' => continue,
                _ => {}
            }
            is_empty = false;
        }
        let length = bytes.len();
        file.consume(length);
    }
    rows += u64::from(!is_empty);
    Some(Tally {
        rows: rows.checked_sub(1)?,
        columns,
    })
}

fn parquet(path: &Path) -> Option<Tally> {
    let end = end_of(path).ok()??;
    let mut reader = Compact(&end);
    let (mut field, mut columns) = (0, None);
    // The fields come in the order of their numbers.
    while let Some(kind) = reader.field(&mut field)? {
        match (field, kind) {
            (2, LIST) => columns = Some(reader.columns()?),
            (3, INTEGER) => {
                let rows = u64::try_from(reader.integer()?).ok()?;
                let columns = columns?;
                return Some(Tally { rows, columns });
            }
            _ => reader.skip(kind, 0)?,
        }
    }
    None
}

/// The part of a Parquet file that describes the rest.
fn end_of(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let Some(last) = length.checked_sub(8) else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(last))?;
    let mut tail = [0; 8];
    file.read_exact(&mut tail)?;
    let [a, b, c, d, mark @ ..] = tail;
    let size = u64::from(u32::from_le_bytes([a, b, c, d]));
    let Some(start) = last.checked_sub(size) else {
        return Ok(None);
    };
    if &mark != b"PAR1" || size > MOST_END {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(start))?;
    let mut end = Vec::new();
    file.take(size).read_to_end(&mut end)?;
    Ok(Some(end))
}

/// Reads Thrift's compact format, in which Parquet describes itself: every value
/// comes after its field number and its kind.
struct Compact<'a>(&'a [u8]);

const INTEGER: u8 = 6;
const LIST: u8 = 9;
const STRUCT: u8 = 12;

/// Structures inside structures. Parquet needs four.
const DEEPEST: usize = 16;

impl Compact<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            number |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(number);
            }
        }
        None
    }

    /// Positive and negative numbers take turns: 0, -1, 1, -2.
    fn integer(&mut self) -> Option<i64> {
        let number = self.number()?;
        Some((number >> 1).cast_signed() ^ -(number & 1).cast_signed())
    }

    /// The kind of the next field, and puts its number into `field`. The inner
    /// `None` is the end of the structure.
    fn field(&mut self, field: &mut i64) -> Option<Option<u8>> {
        let head = self.byte()?;
        if head == 0 {
            return Some(None);
        }
        *field = match head >> 4 {
            0 => self.integer()?,
            more => field.checked_add(more.into())?,
        };
        Some(Some(head & 0x0f))
    }

    /// The number of items in a list, and their kind.
    fn list(&mut self) -> Option<(u64, u8)> {
        let head = self.byte()?;
        let count = match head >> 4 {
            15 => self.number()?,
            few => few.into(),
        };
        Some((count, head & 0x0f))
    }

    /// The first item of the schema stands for the whole table, and says how many
    /// columns it has.
    fn columns(&mut self) -> Option<u64> {
        const CHILDREN: i64 = 5;
        let (count, kind) = self.list()?;
        if count == 0 || kind != STRUCT {
            return None;
        }
        let (mut field, mut columns) = (0, None);
        while let Some(kind) = self.field(&mut field)? {
            match (field, kind) {
                (CHILDREN, 5) => columns = Some(u64::try_from(self.integer()?).ok()?),
                _ => self.skip(kind, 1)?,
            }
        }
        for _ in 1..count {
            self.skip(STRUCT, 1)?;
        }
        columns
    }

    fn skip(&mut self, kind: u8, depth: usize) -> Option<()> {
        if depth > DEEPEST {
            return None;
        }
        match kind {
            // True or false, which the kind says already.
            1 | 2 => {}
            3 => drop(self.byte()?),
            4..=6 => drop(self.number()?),
            7 => self.pass(8)?,
            8 => {
                let length = self.number()?;
                self.pass(length)?;
            }
            LIST | 10 => {
                let (count, kind) = self.list()?;
                for _ in 0..count {
                    // Inside a list these take a byte.
                    match kind {
                        1 | 2 => self.pass(1)?,
                        kind => self.skip(kind, depth + 1)?,
                    }
                }
            }
            STRUCT => {
                let mut field = 0;
                while let Some(kind) = self.field(&mut field)? {
                    self.skip(kind, depth + 1)?;
                }
            }
            // Parquet has no maps here, and there are no other kinds.
            _ => return None,
        }
        Some(())
    }

    fn pass(&mut self, bytes: u64) -> Option<()> {
        self.0 = self.0.get(usize::try_from(bytes).ok()?..)?;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn counted(name: &str, content: &[u8]) -> Option<(u64, u64)> {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join(name);
        fs::write(&path, content).expect("write");
        tally(&path).map(|tally| (tally.rows, tally.columns))
    }

    #[test]
    fn rows_of_a_csv_file_are_counted_as_people_do() {
        for (text, expected) in [
            ("a,b\n1,2\n3,4\n", Some((2, 2))),
            ("a,b\r\n1,2\r\n3,4", Some((2, 2))),
            ("a\n", Some((0, 1))),
            ("\"a,x\",b\n\"one\ntwo\",\"3\"\"\n\"\n\n", Some((1, 2))),
            ("", None),
        ] {
            assert_eq!(counted("t.csv", text.as_bytes()), expected, "{text}");
        }
        let large = "a\n".repeat(5_000_000);
        assert_eq!(counted("t.csv", large.as_bytes()), None);
    }

    fn example() -> Vec<u8> {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("t.parquet");
        let duckdb = duckdb::Connection::open_in_memory().expect("open");
        let write = format!(
            "COPY (SELECT i AS a, 'x' AS b, [i, 2] AS c, {{'d': i, 'e': 1}} AS f \
             FROM range(300000) _(i)) TO '{}'",
            path.display()
        );
        duckdb.execute_batch(&write).expect("write");
        fs::read(path).expect("read")
    }

    #[test]
    fn a_parquet_file_says_it_itself() {
        assert_eq!(counted("t.parquet", &example()), Some((300_000, 4)));
    }

    /// No answer or a wrong one, but no crash and no endless work.
    #[test]
    fn a_damaged_parquet_file_does_no_harm() {
        let good = example();
        let end = good.len() - 700;
        for place in end..good.len() {
            for value in [0, 0x19, 0x7f, 0x9c, 0xfc, 0xff] {
                let mut bad = good[end - 100..].to_vec();
                bad[place - end + 100] = value;
                counted("t.parquet", &bad);
            }
        }
        let mut large = vec![0x19, 0xf9];
        large.extend([0xff; 8]);
        large.extend([0x01, 0x19].repeat(200));
        let size = u32::try_from(large.len()).expect("small").to_le_bytes();
        large.extend(size);
        large.extend(b"PAR1");
        assert_eq!(counted("t.parquet", &large), None);
        assert_eq!(counted("t.parquet", b"PAR1"), None);
        assert_eq!(counted("t.parquet", b"\xff\xff\xff\xffPAR1"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_is_not_opened() {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("t.csv");
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.expect("start").success());
        assert_eq!(tally(&path), None);
    }
}
