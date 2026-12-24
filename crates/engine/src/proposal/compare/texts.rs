//! What is different between two files that are text, such as a report.

use std::fs;
use std::io;
use std::path::Path;

use super::{Compared, Counts, LEAD, Lines};
use crate::approval::visible_line;
use crate::lines::{Line, compare as compare_lines};

/// Larger ones are only the same or not.
const LARGEST: u64 = 1024 * 1024;
/// How many lines are shown.
const MOST: usize = 10;
/// The most of one line to show, in characters.
const LONGEST: usize = 200;

pub(super) fn compare(before: &Path, now: &Path) -> io::Result<Compared> {
    let (Some(before), Some(now)) = (lines(before)?, lines(now)?) else {
        return Ok(Compared::Other);
    };
    let all = compare_lines(&before, &now);
    let same = all.iter().filter(|line| matches!(line, Line::Same(_)));
    let same = same.count() as u64;
    let counts = Counts {
        before: before.len() as u64,
        now: now.len() as u64,
        same,
        changed: 0,
    };
    // Something else is different then, such as the end of the last line.
    if counts.gone() == 0 && counts.added() == 0 {
        return Ok(Compared::Other);
    }
    let mut some = Vec::new();
    for piece in all.chunk_by(|one, other| is_same(one) == is_same(other)) {
        if some.len() >= MOST {
            break;
        }
        if !piece.first().is_some_and(is_same) {
            some.extend(in_turn(piece));
        }
    }
    some.truncate(MOST);
    Ok(Compared::Lines(Lines { counts, some }))
}

/// Nothing if it is no text, or too large.
fn lines(path: &Path) -> io::Result<Option<Vec<String>>> {
    if fs::metadata(path)?.len() > LARGEST {
        return Ok(None);
    }
    let text = String::from_utf8(fs::read(path)?).ok();
    let text = text.filter(|text| !text.contains('\0'));
    Ok(text.map(|text| text.split_terminator('\n').map(str::to_owned).collect()))
}

fn is_same(line: &Line<'_>) -> bool {
    matches!(line, Line::Same(_))
}

/// Lines that follow each other and are all different. If as many are gone as came, each
/// new one stands below the one in its place.
fn in_turn(lines: &[Line<'_>]) -> Vec<(bool, String)> {
    let texts = |is_new: bool| -> Vec<&str> {
        let texts = lines.iter().filter_map(|line| match line {
            Line::New(text) if is_new => Some(*text),
            Line::Gone(text) if !is_new => Some(*text),
            _ => None,
        });
        texts.collect()
    };
    let (gone, new) = (texts(false), texts(true));
    if gone.len() != new.len() {
        let gone = gone.into_iter().map(|text| (false, short(text, 0)));
        return gone
            .chain(new.into_iter().map(|text| (true, short(text, 0))))
            .collect();
    }
    let pairs = gone.into_iter().zip(new);
    let pairs = pairs.flat_map(|(gone, new)| {
        let both = gone.chars().zip(new.chars());
        let same = both.take_while(|(one, other)| one == other).count();
        // Otherwise two different ones could look the same.
        let start = match same + LEAD > LONGEST {
            true => same - LEAD,
            false => 0,
        };
        [(false, short(gone, start)), (true, short(new, start))]
    });
    pairs.collect()
}

/// The characters from `start` on, as many as are shown.
fn short(text: &str, start: usize) -> String {
    let mut rest = text.chars().skip(start);
    let some: String = rest.by_ref().take(LONGEST).collect();
    let before = if start > 0 { "…" } else { "" };
    let after = if rest.next().is_some() { "…" } else { "" };
    format!("{before}{}{after}", visible_line(&some))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(before: &[u8], now: &[u8]) -> Compared {
        let folder = tempfile::tempdir().expect("folder");
        let paths = [("before", before), ("now", now)].map(|(name, bytes)| {
            let path = folder.path().join(name);
            fs::write(&path, bytes).expect("write");
            path
        });
        compare(&paths[0], &paths[1]).expect("readable")
    }

    fn shown(before: &str, now: &str) -> (Counts, Vec<String>) {
        let Compared::Lines(lines) = found(before.as_bytes(), now.as_bytes()) else {
            panic!("no lines");
        };
        let mark = |is_new| if is_new { "+" } else { "-" };
        let some = lines.some.iter();
        let some = some.map(|(is_new, text)| format!("{}{text}", mark(*is_new)));
        (lines.counts, some.collect())
    }

    #[test]
    fn a_line_that_changed_stands_below_the_one_before() {
        let (counts, some) = shown("a\nb\nc\nd\n", "a\nx\ny\nd\n");
        assert_eq!((counts.before, counts.now, counts.same), (4, 4, 2));
        assert_eq!(some, ["-b", "+x", "-c", "+y"]);
        let (_, some) = shown("a\nb\n", "a\nx\ny\nz\n");
        assert_eq!(some, ["-b", "+x", "+y", "+z"]);
    }

    #[test]
    fn only_the_first_lines_are_kept_and_the_place_where_long_ones_differ() {
        let many = |word: &str| -> String { (0..30).map(|n| format!("{word}{n}\n")).collect() };
        let (counts, some) = shown(&many("a"), &many("b"));
        assert_eq!((counts.gone(), some.len()), (30, MOST));
        let long = "x".repeat(5000);
        let (_, some) = shown(&format!("{long}1"), &format!("{long}2"));
        assert_eq!(some[0], format!("-…{}1", "x".repeat(LEAD)));
        assert_eq!(some[1], format!("+…{}2", "x".repeat(LEAD)));
    }

    #[test]
    fn nothing_in_a_text_can_steer_the_terminal() {
        let (_, some) = shown("a", "\u{1b}[2Jb\r");
        assert!(!some.concat().contains(char::is_control), "{some:?}");
    }

    #[test]
    fn what_is_no_text_or_has_no_other_line_is_only_not_the_same() {
        assert_eq!(found(b"a\n", b"a"), Compared::Other);
        assert_eq!(found(b"a\n", b"\xff\n"), Compared::Other);
        assert_eq!(found(b"a\n", b"a\0b\n"), Compared::Other);
    }
}
