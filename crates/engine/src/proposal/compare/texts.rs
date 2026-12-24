//! What is different between two files that are text, such as a report.

use std::collections::BTreeMap;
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
    let only_spaces = only_spaces(&all);
    Ok(Compared::Lines(Lines {
        counts,
        some,
        only_spaces,
    }))
}

/// How many that are gone came back with more or fewer spaces at their end.
fn only_spaces(lines: &[Line<'_>]) -> u64 {
    let mut gone: BTreeMap<&str, u64> = BTreeMap::new();
    for line in lines {
        if let Line::Gone(text) = line {
            *gone.entry(text.trim_end_matches(' ')).or_default() += 1;
        }
    }
    let mut found = 0;
    for line in lines {
        if let Line::New(text) = line
            && let Some(left) = gone.get_mut(text.trim_end_matches(' '))
            && *left > 0
        {
            *left -= 1;
            found += 1;
        }
    }
    found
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

/// The first lines of some that follow each other and are all different. If as many are gone
/// as came, each new one stands below the one in its place.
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
    // Each begins shortly before the place where it is no longer like the one on the other
    // side that is most alike. Otherwise two different ones could look the same.
    let shown = |is_new: bool, text: &str| {
        let others = if is_new { &gone } else { &new };
        let same = others.iter().map(|other| {
            let both = text.chars().zip(other.chars());
            both.take_while(|(one, other)| one == other).count()
        });
        let same = same.max().unwrap_or(0);
        let start = match same + LEAD > LONGEST {
            true => same - LEAD,
            false => 0,
        };
        (is_new, short(text, start))
    };
    let all: Vec<(bool, &str)> = if gone.len() == new.len() {
        let pairs = gone.iter().zip(&new);
        pairs
            .flat_map(|(gone, new)| [(false, *gone), (true, *new)])
            .collect()
    } else {
        let gone = gone.iter().map(|text| (false, *text));
        gone.chain(new.iter().map(|text| (true, *text))).collect()
    };
    let first = all.into_iter().take(MOST);
    first.map(|(is_new, text)| shown(is_new, text)).collect()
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
    fn long_lines_look_different_wherever_they_stand() {
        let long = "y".repeat(300);
        let from = "y".repeat(LEAD);
        // More new ones than before, and one of them comes first.
        let before = format!("{long}1\nq\n");
        let (_, some) = shown(&before, &format!("{long}2\nr\ns\n"));
        let one = [format!("-…{from}1"), format!("+…{from}2")];
        assert_eq!(some, [&one[0], "-q", &one[1], "+r", "+s"]);
        let (_, some) = shown(&before, &format!("r\n{long}2\n"));
        assert_eq!(some, [&one[0], "+r", "-q", &one[1]]);
    }

    #[test]
    fn spaces_at_the_end_of_a_line_are_counted() {
        let ends = |before: &str, now: &str| match found(before.as_bytes(), now.as_bytes()) {
            Compared::Lines(lines) => lines.only_spaces,
            other => panic!("{other:?}"),
        };
        assert_eq!(ends("a\nb\n", "a  \nb\n"), 1);
        assert_eq!(ends("a \nb\nb\n", "x\na\nb \nb \n"), 3);
        assert_eq!(ends("a\nb\n", "a\nc \n"), 0);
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
