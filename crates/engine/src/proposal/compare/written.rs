//! Whether two CSV files are written in another way, and not only because some of their
//! rows are different.
//!
//! The files can be larger than the memory, so of each line only a hash is kept, and only of
//! so many. If the answer is not sure, it is no.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many different lines are counted at the same time. They take less than 20 MB.
const MOST_LINES: usize = 250_000;
/// How much of a file is read at once, in bytes.
const PIECE: usize = 64 * 1024;

type Hash = [u8; 16];

/// Whether more lines are different than these rows of each explain. Where a line is does
/// not count. Nothing comes back if it was stopped.
pub(super) fn is_other(
    before: &Path,
    now: &Path,
    rows: [u64; 2],
    stop: &AtomicBool,
) -> io::Result<Option<bool>> {
    is_other_with(before, now, rows, stop, MOST_LINES)
}

fn is_other_with(
    before: &Path,
    now: &Path,
    rows: [u64; 2],
    stop: &AtomicBool,
    most: usize,
) -> io::Result<Option<bool>> {
    let (mut before, mut now) = (Lines::open(before, stop)?, Lines::open(now, stop)?);
    let mut more = More::new(most);
    loop {
        let (one, other) = (before.next()?, now.next()?);
        if one.is_none() && other.is_none() {
            break;
        }
        if one != other {
            one.inspect(|line| more.count(*line, 1));
            other.inspect(|line| more.count(*line, -1));
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(None);
    }
    // If a quote has no end, nobody knows where the lines after it end.
    let is_sure = !before.is_quoted && !now.is_quoted;
    let is_other = more.only(1) > rows[0] || more.only(-1) > rows[1];
    Ok(Some(is_sure && is_other))
}

/// How many more of each line the first file has. Where both go on in the same way, nothing
/// is in here.
struct More {
    of: HashMap<Hash, i64>,
    most: usize,
    /// Only lines whose hash has zeros in these places are counted. If there are too many,
    /// one more place comes in, and about half of them go. All that is left is still true.
    mask: u64,
}

impl More {
    fn new(most: usize) -> Self {
        Self {
            of: HashMap::new(),
            most,
            mask: 0,
        }
    }

    fn count(&mut self, line: Hash, by: i64) {
        let is_counted = |line: &Hash, mask: u64| {
            let start = line
                .first_chunk()
                .map_or(0, |start| u64::from_le_bytes(*start));
            start & mask == 0
        };
        if !is_counted(&line, self.mask) {
            return;
        }
        let number = self.of.entry(line).or_default();
        *number += by;
        if *number == 0 {
            self.of.remove(&line);
        }
        while self.of.len() > self.most {
            self.mask = self.mask << 1 | 1;
            self.of.retain(|line, _| is_counted(line, self.mask));
        }
    }

    /// How many lines are only in the first file, or with -1 only in the second one. There
    /// can be more, but never less.
    fn only(&self, sign: i64) -> u64 {
        let of = self.of.values();
        of.map(|number| (number * sign).max(0) as u64).sum()
    }
}

/// The lines of a CSV file, each as a hash. A text in quotes can go on in the next one.
struct Lines<'a> {
    file: BufReader<File>,
    stop: &'a AtomicBool,
    /// Whether this place is inside of quotes.
    is_quoted: bool,
}

impl<'a> Lines<'a> {
    fn open(path: &Path, stop: &'a AtomicBool) -> io::Result<Self> {
        Ok(Self {
            file: BufReader::with_capacity(PIECE, File::open(path)?),
            stop,
            is_quoted: false,
        })
    }

    /// Whether the last one has an end does not matter. When someone stops it, there are
    /// no more.
    fn next(&mut self) -> io::Result<Option<Hash>> {
        let mut hasher = blake3::Hasher::new();
        let mut is_there = false;
        // A quote only begins something at the start of a value, or right after the end of
        // another one: two of them are one that belongs to the text.
        let mut can_begin = true;
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let piece = self.file.fill_buf()?;
            if piece.is_empty() {
                break;
            }
            is_there = true;
            let end = piece.iter().position(|byte| {
                match byte {
                    b'\n' if !self.is_quoted => return true,
                    b'"' if self.is_quoted => (self.is_quoted, can_begin) = (false, true),
                    b'"' if can_begin => self.is_quoted = true,
                    b',' | b';' | b'\t' | b'|' => can_begin = true,
                    b' ' => {}
                    _ => can_begin = false,
                }
                false
            });
            hasher.update(&piece[..end.unwrap_or(piece.len())]);
            let length = end.map_or(piece.len(), |end| end + 1);
            self.file.consume(length);
            if end.is_some() {
                break;
            }
        }
        let hash = hasher.finalize();
        Ok(is_there.then(|| *hash.as_bytes().first_chunk().expect("it has 32 bytes")))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn found(before: &str, now: &str, rows: [u64; 2], most: usize) -> bool {
        let folder = tempfile::tempdir().expect("folder");
        let [before, now] = [("before", before), ("now", now)].map(|(name, text)| {
            let path = folder.path().join(name);
            fs::write(&path, text).expect("write");
            path
        });
        let stop = AtomicBool::new(false);
        let found = is_other_with(&before, &now, rows, &stop, most).expect("read");
        found.expect("nobody stopped it")
    }

    #[test]
    fn with_too_many_lines_it_is_only_said_if_it_is_sure() {
        let file = |day: &str| -> String {
            (0..5000)
                .map(|n| format!("2026{day}01{day}02,{n}\n"))
                .collect()
        };
        let (before, now) = (file("-"), file("/"));
        for most in [100, 10_000] {
            assert!(found(&before, &now, [1, 1], most));
            assert!(!found(&before, &now, [5000, 5000], most));
            assert!(!found(&before, &before, [0, 0], most));
            let turned: String = before
                .lines()
                .rev()
                .map(|line| format!("{line}\n"))
                .collect();
            assert!(!found(&before, &turned, [0, 0], most));
        }
        // Really so, but nobody can know it from the few that are left.
        assert!(found(&before, &now, [4999, 4999], 10_000));
        assert!(!found(&before, &now, [4999, 4999], 100));
    }

    #[test]
    fn it_ends_when_someone_stops_it() {
        let file = tempfile::NamedTempFile::new().expect("a file");
        fs::write(file.path(), "a\n1\n").expect("write");
        let path = file.path();
        let found = is_other(path, path, [0, 0], &AtomicBool::new(true));
        assert_eq!(found.expect("read"), None);
    }

    #[test]
    fn a_quote_holds_lines_together_only_if_it_has_an_end() {
        let all = 1000;
        assert!(!found(
            "a\n1,\"x\ny\"\n2,z\n",
            "a\n1,\"x\nw\"\n2,z",
            [1, 1],
            all
        ));
        assert!(!found(
            "a\n1,\"x\"\"\ny\"\n",
            "a\n1,\"x\"\"\nw\"\n",
            [1, 1],
            all
        ));
        assert!(found("a\n1,x\ny,2\n", "a\n1,v\nw,2\n", [1, 1], all));
        // Nobody knows what this file means.
        assert!(!found(
            "a\n1,\"x\n2,y\n3,y\n",
            "a\n1,x\n2,y\n3,y\n",
            [1, 1],
            all
        ));
    }
}
