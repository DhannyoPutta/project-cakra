//! Any text: a log, a story, code. Lines are found by where they begin in the file, so that the
//! middle of a very long one is there as fast as its start. How many there are and what repeats
//! needs all of it, and is asked for by itself.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Is, Look, No, Reader, Shape, is_text};

pub(super) const READER: Reader = Reader {
    kind: "lines",
    words: "text",
    shape: Shape::Lines,
    is: |thing| match is_text(thing) && thing.bytes > 0 {
        true => Is::Sure("all of its start is text"),
        false => Is::No,
    },
    about: |_| Ok(json!({})),
    read,
};

/// So much is read at once to find lines.
const WINDOW: u64 = 256 * 1024;

/// No window has more lines.
const MOST_LINES: usize = 1000;

/// So much of a line is sent, in bytes. Some files have only one, and it is all of the file.
const LONGEST: usize = 2000;

#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
enum Ask {
    /// The lines from the one in which this byte is.
    From { from: u64, most: usize },
    /// Those that end before this byte.
    Before { before: u64, most: usize },
    /// The first line with these words that begins at this byte or later, or the last one that ends
    /// before it. Large and small letters are the same.
    Find {
        words: String,
        from: u64,
        #[serde(default)]
        back: bool,
    },
    /// About all of it.
    Sum,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct Line {
    /// Where it begins.
    at: u64,
    text: String,
    is_cut: bool,
}

fn read(look: &Look<'_>) -> Result<Value, No> {
    match look.asked()? {
        Ask::From { from, most } => {
            let from = start_of(look, from.min(look.thing.bytes))?;
            let (lines, to) = lines_from(look, from, most.min(MOST_LINES))?;
            Ok(json!({ "lines": lines, "from": from, "to": to, "all": look.thing.bytes }))
        }
        Ask::Before { before, most } => {
            let before = before.min(look.thing.bytes);
            let (lines, from) = lines_before(look, before, most.min(MOST_LINES))?;
            Ok(json!({ "lines": lines, "from": from, "to": before, "all": look.thing.bytes }))
        }
        Ask::Find { words, from, back } => find(look, &words.to_lowercase(), from, back),
        Ask::Sum => {
            let sum = look.kept("lines", Sum::size, || {
                look.may_read(look.thing.bytes)?;
                Sum::of(look)
            })?;
            Ok(json!(*sum))
        }
    }
}

/// Where the line with this byte begins. In a very long one, the byte itself.
fn start_of(look: &Look<'_>, at: u64) -> Result<u64, No> {
    let from = at.saturating_sub(WINDOW);
    let before = look.thing.part(from, at - from)?;
    let end = before.iter().rposition(|byte| *byte == b'\n');
    Ok(match end {
        Some(end) => from + end as u64 + 1,
        None if from == 0 => 0,
        None => at,
    })
}

/// The lines from there on, and where the next one begins.
fn lines_from(look: &Look<'_>, from: u64, most: usize) -> Result<(Vec<Line>, u64), No> {
    let mut lines = Vec::new();
    let mut at = from;
    while lines.len() < most && at < look.thing.bytes {
        let part = look.thing.part(at, WINDOW)?;
        if part.is_empty() {
            break;
        }
        let is_last = at + part.len() as u64 >= look.thing.bytes;
        let mut start = 0;
        while lines.len() < most && start < part.len() {
            let end = part[start..].iter().position(|byte| *byte == b'\n');
            let end = match end {
                Some(end) => start + end,
                None if is_last || start == 0 => part.len(),
                // The rest of it comes with the next part.
                None => break,
            };
            lines.push(line(at + start as u64, &part[start..end]));
            start = end + 1;
        }
        let next = at + (start.min(part.len())) as u64;
        // A line longer than the window ends after it, and what follows is not shown as another.
        at = match start > part.len() && !is_last {
            true => end_of_line(look, next)?,
            false => next,
        };
    }
    Ok((lines, at))
}

/// Where the line after the one with this byte begins.
fn end_of_line(look: &Look<'_>, from: u64) -> Result<u64, No> {
    let mut at = from;
    look.each(from, &mut |piece| {
        let end = piece.iter().position(|byte| *byte == b'\n');
        at += end.map_or(piece.len(), |end| end + 1) as u64;
        Ok(end.is_none())
    })?;
    Ok(at)
}

/// The lines that end there, and where the first of them begins.
fn lines_before(look: &Look<'_>, before: u64, most: usize) -> Result<(Vec<Line>, u64), No> {
    let mut lines: Vec<Line> = Vec::new();
    let mut to = before;
    while lines.len() < most && to > 0 {
        let from = to.saturating_sub(WINDOW);
        let part = look.thing.part(from, to - from)?;
        let mut end = part.len();
        while lines.len() < most && end > 0 {
            // Without the end of the line itself.
            let stop = end - usize::from(part[end - 1] == b'\n');
            let start = part[..stop].iter().rposition(|byte| *byte == b'\n');
            let start = match start {
                Some(start) => start + 1,
                None if from == 0 || end == part.len() => 0,
                None => break,
            };
            lines.push(line(from + start as u64, &part[start..stop]));
            end = start;
        }
        to = from + end as u64;
    }
    lines.reverse();
    Ok((lines, to))
}

fn line(at: u64, bytes: &[u8]) -> Line {
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    let is_cut = bytes.len() > LONGEST;
    let mut text = String::from_utf8_lossy(&bytes[..bytes.len().min(LONGEST)]).into_owned();
    if is_cut && text.ends_with('\u{fffd}') {
        text.pop();
    }
    Line { at, text, is_cut }
}

/// The line, or nothing if there is none. It goes through as much as it needs to.
fn find(look: &Look<'_>, words: &str, from: u64, back: bool) -> Result<Value, No> {
    if words.is_empty() {
        return Ok(json!({ "at": null }));
    }
    let all = look.thing.bytes;
    let from = from.min(all);
    look.may_read(if back { from } else { all - from })?;
    let is_inside = !back && from > 0 && look.thing.part(from - 1, 1)? != b"\n";
    let from = match is_inside {
        true => end_of_line(look, from)?,
        false => from,
    };
    let mut found = None;
    // Up to so many lines are looked at together.
    let mut at = from;
    while found.is_none() {
        look.go_on()?;
        let (lines, next) = match back {
            true => lines_before(look, at, MOST_LINES)?,
            false => lines_from(look, at, MOST_LINES)?,
        };
        let has = |line: &&Line| line.text.to_lowercase().contains(words);
        found = match back {
            true => lines.iter().rfind(has).map(|line| line.at),
            false => lines.iter().find(has).map(|line| line.at),
        };
        if next == at || lines.is_empty() {
            break;
        }
        at = next;
    }
    Ok(json!({ "at": found }))
}

/// How bad a line of a log is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Error,
    Warning,
    Info,
    Debug,
}

/// What the levels are called in logs.
const LEVELS: &[(&str, Level)] = &[
    ("ERROR", Level::Error),
    ("FATAL", Level::Error),
    ("CRITICAL", Level::Error),
    ("PANIC", Level::Error),
    ("WARN", Level::Warning),
    ("WARNING", Level::Warning),
    ("INFO", Level::Info),
    ("NOTICE", Level::Info),
    ("DEBUG", Level::Debug),
    ("TRACE", Level::Debug),
];

/// A level stands near the start of a line, and it is a word of its own in large letters, or in
/// small ones after `level=` or in brackets. Otherwise a sentence about an error would be one.
fn level_of(line: &[u8]) -> Option<Level> {
    let start = &line[..line.len().min(160)];
    let mut before = None;
    for word in start.split_inclusive(|byte| !byte.is_ascii_alphabetic()) {
        let (letters, end) = match word.split_last() {
            Some((end, letters)) if !end.is_ascii_alphabetic() => (letters, Some(*end)),
            _ => (word, None),
        };
        let is_marked = matches!(before, Some(b'[' | b'=' | b'"' | b'<')) || end == Some(b':');
        let level = LEVELS.iter().find(|(name, _)| match is_marked {
            true => name.as_bytes().eq_ignore_ascii_case(letters),
            false => name.as_bytes() == letters,
        });
        if let Some((_, level)) = level {
            return Some(*level);
        }
        before = end;
    }
    None
}

/// The strip below has so many places.
const PLACES: usize = 240;

/// So many kinds of lines are told apart. After that, a new one only counts as another line.
const MOST_KINDS: usize = 20_000;

/// So many of them are shown.
const MOST_SHOWN: usize = 100;

#[derive(Debug, Serialize)]
struct Sum {
    lines: u64,
    /// How many have each level, and how many have none.
    levels: Levels,
    /// The file cut into parts of the same size.
    places: Vec<Levels>,
    /// Lines that are the same except for their numbers, the most frequent ones first.
    kinds: Vec<Repeated>,
    /// Whether there are more kinds than were counted.
    has_more_kinds: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
struct Levels {
    error: u64,
    warning: u64,
    info: u64,
    debug: u64,
    none: u64,
}

impl Levels {
    fn add(&mut self, level: Option<Level>) {
        *match level {
            Some(Level::Error) => &mut self.error,
            Some(Level::Warning) => &mut self.warning,
            Some(Level::Info) => &mut self.info,
            Some(Level::Debug) => &mut self.debug,
            None => &mut self.none,
        } += 1;
    }
}

#[derive(Debug, Serialize)]
struct Repeated {
    /// With `#` for each number.
    text: String,
    count: u64,
    /// Where the first one begins.
    first: u64,
}

impl Sum {
    fn size(&self) -> usize {
        size_of::<Self>()
            + self.places.len() * size_of::<Levels>()
            + self
                .kinds
                .iter()
                .map(|one| one.text.len() + 40)
                .sum::<usize>()
    }

    fn of(look: &Look<'_>) -> Result<Self, No> {
        let mut counting = Counting {
            all: look.thing.bytes.max(1),
            places: vec![Levels::default(); PLACES],
            ..Counting::default()
        };
        // The start of a line whose end is in the next piece. Nobody needs more of a long one.
        let mut open: Vec<u8> = Vec::new();
        let (mut at, mut begun) = (0, 0);
        look.each(0, &mut |piece| {
            let mut rest = piece;
            while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
                match open.is_empty() {
                    true => counting.add(begun, &rest[..end]),
                    false => {
                        keep(&mut open, &rest[..end]);
                        counting.add(begun, &open);
                        open.clear();
                    }
                }
                at += end as u64 + 1;
                begun = at;
                rest = &rest[end + 1..];
            }
            keep(&mut open, rest);
            at += rest.len() as u64;
            Ok(true)
        })?;
        if at > begun {
            counting.add(begun, &open);
        }
        Ok(counting.done())
    }
}

fn keep(open: &mut Vec<u8>, more: &[u8]) {
    let room = LONGEST.saturating_sub(open.len());
    open.extend(&more[..more.len().min(room)]);
}

#[derive(Default)]
struct Counting {
    all: u64,
    lines: u64,
    levels: Levels,
    places: Vec<Levels>,
    kinds: HashMap<Vec<u8>, (u64, u64)>,
    has_more_kinds: bool,
    /// The last line without its numbers, to need no new memory for each.
    kind: Vec<u8>,
}

impl Counting {
    fn add(&mut self, at: u64, line: &[u8]) {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let line = &line[..line.len().min(LONGEST)];
        self.lines += 1;
        let level = level_of(line);
        self.levels.add(level);
        let place = (u128::from(at) * PLACES as u128 / u128::from(self.all)) as usize;
        self.places[place.min(PLACES - 1)].add(level);
        self.kind.clear();
        without_numbers(line, &mut self.kind);
        if self.kind.iter().all(u8::is_ascii_whitespace) {
            return;
        }
        let is_full = self.kinds.len() >= MOST_KINDS;
        match self.kinds.get_mut(&self.kind) {
            Some((count, _)) => *count += 1,
            None if is_full => self.has_more_kinds = true,
            None => _ = self.kinds.insert(self.kind.clone(), (1, at)),
        }
    }

    fn done(self) -> Sum {
        let kinds = self.kinds.into_iter().filter(|(_, (count, _))| *count > 1);
        let mut kinds: Vec<Repeated> = kinds
            .map(|(text, (count, first))| Repeated {
                text: String::from_utf8_lossy(&text).trim().to_owned(),
                count,
                first,
            })
            .collect();
        kinds.sort_unstable_by_key(|one| (std::cmp::Reverse(one.count), one.first));
        kinds.truncate(MOST_SHOWN);
        Sum {
            lines: self.lines,
            levels: self.levels,
            places: self.places,
            kinds,
            has_more_kinds: self.has_more_kinds,
        }
    }
}

/// `#` for each number, also one with letters in it such as `a3f9`.
fn without_numbers(line: &[u8], kind: &mut Vec<u8>) {
    const LONGEST_KIND: usize = 200;
    for word in line.split_inclusive(|byte| !byte.is_ascii_alphanumeric()) {
        let (letters, end) = match word.split_last() {
            Some((end, letters)) if !end.is_ascii_alphanumeric() => (letters, Some(*end)),
            _ => (word, None),
        };
        match letters.iter().any(u8::is_ascii_digit) {
            true => kind.push(b'#'),
            false => kind.extend(letters),
        }
        kind.extend(end);
        if kind.len() > LONGEST_KIND {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{ask, seen};
    use super::*;

    const LOG: &[u8] = b"04:22:01 INFO start\n04:22:02 WARN slow 12 ms\r\n\n04:22:03 ERROR no \
        table\n04:22:09 WARN slow 340 ms\nlast";

    fn texts(got: &Value) -> Vec<&str> {
        let lines = got["lines"].as_array().expect("lines").iter();
        lines
            .map(|line| line["text"].as_str().expect("text"))
            .collect()
    }

    #[test]
    fn text_is_read_from_any_place() {
        assert_eq!(seen("a.log", LOG)["shape"], "lines");
        let got = ask("a", LOG, json!({ "is": "from", "from": 0, "most": 2 })).expect("lines");
        assert_eq!(
            texts(&got),
            ["04:22:01 INFO start", "04:22:02 WARN slow 12 ms"]
        );
        let to = got["to"].as_u64().expect("a place");
        let next = json!({ "is": "from", "from": to, "most": 2 });
        let next = ask("a", LOG, next).expect("lines");
        assert_eq!(texts(&next), ["", "04:22:03 ERROR no table"]);
        // In the middle of a line, all of it comes.
        let inside = ask("a", LOG, json!({ "is": "from", "from": 5, "most": 1 })).expect("lines");
        assert_eq!(texts(&inside), ["04:22:01 INFO start"]);
        let far = json!({ "is": "from", "from": 9999, "most": 9 });
        assert_eq!(texts(&ask("a", LOG, far).expect("the end")), ["last"]);
    }

    #[test]
    fn text_is_read_backwards() {
        let all = LOG.len() as u64;
        let got = json!({ "is": "before", "before": all, "most": 2 });
        let got = ask("a", LOG, got).expect("lines");
        assert_eq!(texts(&got), ["04:22:09 WARN slow 340 ms", "last"]);
        let first = json!({ "is": "before", "before": got["from"], "most": 99 });
        let first = ask("a", LOG, first).expect("lines");
        assert_eq!(texts(&first).len(), 4);
        assert_eq!(first["from"], 0);
    }

    #[test]
    fn very_long_lines_are_cut_and_the_next_one_is_right() {
        let mut long = vec![b'x'; WINDOW as usize * 2 + 5];
        long.extend(b"\nend\n");
        let got = json!({ "is": "from", "from": 0, "most": 9 });
        let got = ask("a", &long, got).expect("lines");
        let lines = got["lines"].as_array().expect("lines");
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(
            (&lines[0]["is_cut"], &lines[1]["text"]),
            (&json!(true), &json!("end"))
        );
        assert_eq!(lines[0]["text"].as_str().expect("text").len(), LONGEST);
        let sum = ask("a", &long, json!({ "is": "sum" })).expect("all of it");
        assert_eq!(sum["lines"], 2);
    }

    #[test]
    fn the_next_line_with_some_words_is_found() {
        let find = |words: &str, from: u64, back: bool| {
            let ask = json!({ "is": "find", "words": words, "from": from, "back": back });
            super::super::testing::ask("a", LOG, ask).expect("an answer")["at"].clone()
        };
        let first = find("Warn", 0, false).as_u64().expect("a line");
        assert_eq!(first, 20);
        let second = find("warn", first + 1, false).as_u64().expect("a line");
        assert!(LOG[second as usize..].starts_with(b"04:22:09"), "{second}");
        assert_eq!(find("warn", second, true), first);
        assert_eq!(find("warn", first, true), Value::Null);
        assert_eq!(find("start", 60, true), 0);
        assert_eq!(find("gone", 0, false), Value::Null);
        assert_eq!(find("", 0, false), Value::Null);
    }

    #[test]
    fn all_of_it_is_counted() {
        let sum = ask("a", LOG, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(sum["lines"], 6);
        let levels = json!({ "error": 1, "warning": 2, "info": 1, "debug": 0, "none": 2 });
        assert_eq!(sum["levels"], levels);
        assert_eq!(sum["places"].as_array().expect("places").len(), PLACES);
        let kinds = json!([{ "text": "#:#:# WARN slow # ms", "count": 2, "first": 20 }]);
        assert_eq!(sum["kinds"], kinds);
    }

    #[test]
    fn a_level_is_a_word_of_its_own() {
        for (line, level) in [
            ("2026-01-01 ERROR x", Some(Level::Error)),
            ("[warn] x", Some(Level::Warning)),
            ("level=info msg=\"error\"", Some(Level::Info)),
            ("Error: no file", Some(Level::Error)),
            ("there was an error in it", None),
            ("INFORMATION", None),
            ("", None),
        ] {
            assert_eq!(level_of(line.as_bytes()), level, "{line}");
        }
    }
}
