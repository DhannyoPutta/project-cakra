//! Cuts the first rows out of a CSV file as text, so that a program gets them written as
//! in the whole file: with the same separator, quotes, line ends and encoding.

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use crate::files::Heed;

/// What can be between two values.
const SEPARATORS: &[u8] = b",;\t|";

/// No value in quotes is longer, in bytes. Then a quote was none, and nobody can tell
/// where a row ends. DuckDB reads no longer lines either.
const LONGEST: usize = 2_000_000;

/// How files begin that are not text: with gzip and with zstd.
const PACKED: [&[u8]; 2] = [&[0x1f, 0x8b], &[0x28, 0xb5, 0x2f, 0xfd]];

/// Some programs write this at the start of a text in UTF-8.
const MARK: &[u8] = &[0xef, 0xbb, 0xbf];

/// Writes the line with the names and so many rows after it to `to`. Empty lines do not
/// count. False if this is no text that it can cut, such as a compressed file or UTF-16.
/// Then there is nothing useful in `to`.
///
/// Known limits: a file without names gives one row more, and only `"` counts as a quote.
pub(crate) fn cut(from: &Path, to: &Path, rows: u64, heed: Heed<'_>) -> io::Result<bool> {
    let mut from = BufReader::with_capacity(1 << 16, File::open(from)?);
    let mut to = BufWriter::new(File::create(to)?);
    let start = from.fill_buf()?;
    if PACKED.iter().any(|packed| start.starts_with(packed)) {
        return Ok(false);
    }
    let mark = if start.starts_with(MARK) {
        MARK.len()
    } else {
        0
    };
    let mut reader = Reader::new(&start[mark..]);
    to.write_all(&start[..mark])?;
    from.consume(mark);
    loop {
        let bytes = from.fill_buf()?;
        if bytes.is_empty() {
            break;
        }
        heed(bytes.len())?;
        for (at, byte) in bytes.iter().enumerate() {
            if *byte == 0 || reader.quoted > LONGEST {
                return Ok(false);
            }
            let rest = match reader.next(*byte) {
                End::Before => at,
                End::After => at + 1,
                End::None => continue,
            };
            if reader.records > rows {
                to.write_all(&bytes[..rest])?;
                to.flush()?;
                return Ok(true);
            }
        }
        to.write_all(bytes)?;
        let length = bytes.len();
        from.consume(length);
    }
    to.flush()?;
    Ok(true)
}

/// Whether a record ended at a byte.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    None,
    Before,
    After,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum In {
    /// Only here, a quote begins a value in quotes.
    Start,
    Plain,
    Quotes,
    /// Right after a quote in quotes. It is the end, or the first of two that mean one.
    Quote,
}

struct Reader {
    separators: Vec<u8>,
    place: In,
    /// Whether the byte before was a `\r` outside of quotes. Some old files have no `\n`.
    after_return: bool,
    /// Whether nothing of this record was there yet.
    is_empty: bool,
    /// So many bytes are in the quotes so far.
    quoted: usize,
    /// How many have ended.
    records: u64,
}

impl Reader {
    /// `start` has at least the first line, or a lot of it.
    fn new(start: &[u8]) -> Self {
        let mut reader = Self {
            separators: Vec::new(),
            place: In::Start,
            after_return: false,
            is_empty: true,
            quoted: 0,
            records: 0,
        };
        let mut is_quoted = false;
        let line = start.iter().take_while(|byte| {
            is_quoted ^= **byte == b'"';
            is_quoted || !b"\r\n".contains(byte)
        });
        let line: Vec<u8> = line.copied().collect();
        let count = |separator: &u8| {
            let mut is_quoted = false;
            let found = line.iter().filter(|byte| {
                is_quoted ^= **byte == b'"';
                !is_quoted && *byte == separator
            });
            found.count()
        };
        // The one that is there most often. Of two, nobody can tell.
        let most = SEPARATORS.iter().map(count).max().unwrap_or(0);
        let separators = SEPARATORS.iter().filter(|it| most > 0 && count(it) == most);
        reader.separators = separators.copied().collect();
        reader
    }

    fn next(&mut self, byte: u8) -> End {
        let mut end = End::None;
        if self.after_return && byte != b'\n' {
            end = self.end(End::Before);
        }
        self.after_return = false;
        let is_line_end = byte == b'\n' || byte == b'\r';
        let is_separator = self.separators.contains(&byte);
        self.place = match (self.place, byte) {
            (In::Quote, b'"') => In::Quotes,
            // A quote before anything else is a part of the value, as in `"5" long"`.
            (In::Quote, _) if !is_line_end && !is_separator => In::Quotes,
            (In::Quotes, b'"') => In::Quote,
            (In::Quotes, _) => In::Quotes,
            (In::Start, b'"') => In::Quotes,
            _ if is_line_end || is_separator => In::Start,
            _ => In::Plain,
        };
        if matches!(self.place, In::Quotes | In::Quote) {
            self.quoted += 1;
            self.is_empty = false;
            return end;
        }
        self.quoted = 0;
        match byte {
            b'\r' => self.after_return = true,
            b'\n' => end = self.end(End::After),
            _ => self.is_empty = false,
        }
        end
    }

    fn end(&mut self, end: End) -> End {
        if std::mem::replace(&mut self.is_empty, true) {
            return End::None;
        }
        self.records += 1;
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `None` if it cannot be cut.
    fn first(rows: u64, text: &[u8]) -> Option<Vec<u8>> {
        let folder = tempfile::tempdir().expect("folder");
        let (from, to) = (folder.path().join("a"), folder.path().join("b"));
        std::fs::write(&from, text).expect("write");
        let is_cut = cut(&from, &to, rows, &mut |_| Ok(())).expect("readable");
        is_cut.then(|| std::fs::read(&to).expect("read"))
    }

    #[test]
    fn a_piece_ends_between_two_rows_and_is_not_changed() {
        // What the piece is, and what comes after it.
        for (piece, rest) in [
            ("a;b\n1;1,50\n2;x\n", "3;y\n"),
            ("a,b\r\n1,2\r\n3,4\r\n", "5,6\r\n"),
            ("a,b\r1,2\r3,4\r", "5,6\r"),
            ("a,b\n1,\"x\ny\"\n2,\"\"\n", "3,z\n"),
            ("a,b\n1,\"x \"\"\ny\"\"\"\n2,z\n", "3,z\n"),
            ("\"a;\nb\"|c\n1|\"x\ny\"\n2|3\n", "4|5\n"),
            ("\u{feff}\"a\nb\"\n1\n2\n", "3\n"),
            // Empty lines are no rows.
            ("a,b\n\n1,2\n\r\n3,4\n", "\n5,6\n"),
            // These quotes are only signs.
            ("a,b\n5\" long,1\n6\" long,2\n", "7\" long,3\n"),
            ("a;b\nsaid \"x,1\nsaid ,\"y;2\n", "z;3\n"),
            ("a\nJ\u{fc}rgen\n\u{5b57}\n", "x\n"),
        ] {
            let text = format!("{piece}{rest}");
            let found = first(2, text.as_bytes()).expect("text");
            assert_eq!(String::from_utf8_lossy(&found), piece);
        }
        // Not in UTF-8, and fewer rows than wanted.
        assert_eq!(first(1, b"a\n\xe9\nx").as_deref(), Some(&b"a\n\xe9\n"[..]));
        assert_eq!(first(9, b"a\n\xe9\nx").as_deref(), Some(&b"a\n\xe9\nx"[..]));
        assert_eq!(first(9, b"").as_deref(), Some(&b""[..]));
        // Longer than what is read at once.
        let long = format!("a,b\n{}", "1,\"x\ny\"\n".repeat(50_000));
        let expected = "a,b\n".len() + 40_000 * "1,\"x\ny\"\n".len();
        let found = first(40_000, long.as_bytes()).expect("text");
        assert!(found == long.as_bytes()[..expected]);
    }

    #[test]
    fn what_is_no_text_is_not_cut() {
        let wide: Vec<u8> = "a\n1\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for bytes in [&[0x1f, 0x8b, 8][..], &[0x28, 0xb5, 0x2f, 0xfd], &wide] {
            assert_eq!(first(1, bytes), None);
        }
        // A quote that never ends.
        let endless = format!("a,b\n1,\"{}", "x\n".repeat(LONGEST));
        assert_eq!(first(1, endless.as_bytes()), None);
    }
}
