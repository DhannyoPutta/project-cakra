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
    From {
        from: u64,
        most: usize,
        #[serde(default)]
        only: Only,
    },
    /// Those that end before this byte.
    Before {
        before: u64,
        most: usize,
        #[serde(default)]
        only: Only,
    },
    /// The first line with these words that begins at this byte or later, or the last one that ends
    /// before it. Large and small letters are the same.
    Find {
        #[serde(default)]
        words: String,
        from: u64,
        #[serde(default)]
        back: bool,
        #[serde(default)]
        only: Only,
    },
    /// About all of it.
    Sum,
}

/// Which lines somebody wants to see. All of them if it says nothing.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Only {
    level: Option<Level>,
    /// The text of one of the kinds that repeat.
    kind: Option<String>,
    words: String,
}

impl Only {
    fn is_all(&self) -> bool {
        self.level.is_none() && self.kind.is_none() && self.words.is_empty()
    }

    fn has(&self, line: &[u8]) -> bool {
        if self.is_all() {
            return true;
        }
        let start = cut(line);
        self.level
            .is_none_or(|level| level_of(start) == Some(level))
            && has_words(line, &self.words)
            && self
                .kind
                .as_ref()
                .is_none_or(|kind| kind_of(start) == *kind)
    }
}

/// Large and small letters are the same.
pub(super) fn has_words(line: &[u8], words: &str) -> bool {
    if words.is_empty() {
        return true;
    }
    match words.is_ascii() {
        true => line
            .windows(words.len())
            .any(|part| part.eq_ignore_ascii_case(words.as_bytes())),
        false => String::from_utf8_lossy(line)
            .to_lowercase()
            .contains(&words.to_lowercase()),
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct Line {
    /// Where it begins.
    at: u64,
    text: String,
    is_cut: bool,
    level: Option<Level>,
    /// What it is without its numbers, to find the others like it.
    kind: String,
    /// Which one it is, from 1 on. Only known once all lines are counted.
    number: Option<u64>,
}

fn read(look: &Look<'_>) -> Result<Value, No> {
    let all = look.thing.bytes;
    match look.asked()? {
        Ask::From { from, most, only } => {
            let from = start_of(look, from.min(all))?;
            if !only.is_all() {
                look.may_read(all - from)?;
            }
            let mut found = lines_from(look, from, most.min(MOST_LINES), &|line| only.has(line))?;
            if let Some(first) = number_of(look, from)? {
                for (line, past) in found.lines.iter_mut().zip(&found.past) {
                    line.number = Some(first + past);
                }
            }
            Ok(json!({ "lines": found.lines, "from": from, "to": found.end, "all": all }))
        }
        Ask::Before { before, most, only } => {
            let before = before.min(all);
            if !only.is_all() {
                look.may_read(before)?;
            }
            let mut found =
                lines_before(look, before, most.min(MOST_LINES), &|line| only.has(line))?;
            if let Some(next) = number_of(look, before)? {
                for (line, past) in found.lines.iter_mut().zip(&found.past) {
                    line.number = next.checked_sub(*past + 1);
                }
            }
            Ok(json!({ "lines": found.lines, "from": found.end, "to": before, "all": all }))
        }
        Ask::Find {
            words,
            from,
            back,
            only,
        } => find(look, words, from, back, only),
        Ask::Sum => {
            let sum = look.kept("lines", Sum::size, || {
                look.may_read(all)?;
                Sum::of(look)
            })?;
            Ok(json!(*sum))
        }
    }
}

/// The number of the line that begins there, if all of them were counted before.
fn number_of(look: &Look<'_>, at: u64) -> Result<Option<u64>, No> {
    let Some(sum) = look.known::<Sum>("lines") else {
        return Ok(None);
    };
    let mark = sum.marks.partition_point(|mark| mark.at <= at);
    let Some(mark) = mark.checked_sub(1).map(|mark| sum.marks[mark]) else {
        return Ok(None);
    };
    let mut number = mark.lines + 1;
    let mut left = at - mark.at;
    look.each(mark.at, &mut |piece| {
        let here = left.min(piece.len() as u64) as usize;
        number += piece[..here].iter().filter(|byte| **byte == b'\n').count() as u64;
        left -= here as u64;
        Ok(left > 0)
    })?;
    // At the very end there is no line, but the one before it ended there.
    let is_open = at == look.thing.bytes && at > 0 && look.thing.part(at - 1, 1)? != b"\n";
    Ok(Some(number + u64::from(is_open)))
}

/// To find where one line begins or ends, so much is read without asking. A file of any size can
/// have only one line.
const LONG_LINE: u64 = 16 * 1024 * 1024;

/// Where the line with this byte begins.
fn start_of(look: &Look<'_>, at: u64) -> Result<u64, No> {
    let mut to = at;
    while to > 0 {
        look.go_on()?;
        if at - to >= LONG_LINE {
            look.may_read(to)?;
        }
        let from = to.saturating_sub(WINDOW);
        let before = look.thing.part(from, to - from)?;
        if let Some(end) = before.iter().rposition(|byte| *byte == b'\n') {
            return Ok(from + end as u64 + 1);
        }
        to = from;
    }
    Ok(0)
}

/// Whether a line is one of those that somebody wants.
type Has<'a> = &'a dyn Fn(&[u8]) -> bool;

/// Some lines, and where the search for them ended.
struct Found {
    lines: Vec<Line>,
    /// How many lines were passed before each of them.
    past: Vec<u64>,
    end: u64,
}

/// The lines from there on. It ends where the next one begins.
fn lines_from(look: &Look<'_>, from: u64, most: usize, has: Has<'_>) -> Result<Found, No> {
    let (mut lines, mut past, mut passed) = (Vec::new(), Vec::new(), 0);
    let mut at = from;
    while lines.len() < most && at < look.thing.bytes {
        look.go_on()?;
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
            if has(&part[start..end]) {
                lines.push(line(at + start as u64, &part[start..end]));
                past.push(passed);
            }
            passed += 1;
            start = end + 1;
        }
        let next = at + (start.min(part.len())) as u64;
        // A line longer than the window ends after it, and what follows is not shown as another.
        at = match start > part.len() && !is_last {
            true => end_of_line(look, next)?,
            false => next,
        };
    }
    Ok(Found {
        lines,
        past,
        end: at,
    })
}

/// Where the line after the one with this byte begins.
fn end_of_line(look: &Look<'_>, from: u64) -> Result<u64, No> {
    let mut at = from;
    look.each(from, &mut |piece| {
        let end = piece.iter().position(|byte| *byte == b'\n');
        at += end.map_or(piece.len(), |end| end + 1) as u64;
        if end.is_none() && at - from >= LONG_LINE {
            look.may_read(look.thing.bytes.saturating_sub(at))?;
        }
        Ok(end.is_none())
    })?;
    Ok(at)
}

/// The lines that end there. It ends where the first of them begins.
fn lines_before(look: &Look<'_>, before: u64, most: usize, has: Has<'_>) -> Result<Found, No> {
    let (mut lines, mut past, mut passed) = (Vec::new(), Vec::new(), 0);
    let mut to = before;
    'parts: while lines.len() < most && to > 0 {
        look.go_on()?;
        let from = to.saturating_sub(WINDOW);
        let part = look.thing.part(from, to - from)?;
        let mut end = part.len();
        while lines.len() < most && end > 0 {
            // Without the end of the line itself.
            let stop = end - usize::from(part[end - 1] == b'\n');
            let start = part[..stop].iter().rposition(|byte| *byte == b'\n');
            let start = match start {
                Some(start) => start + 1,
                None if from == 0 => 0,
                None if end == part.len() => {
                    // It is longer than the window, and what counts of it is its start.
                    let begin = start_of(look, from)?;
                    let head = look.thing.part(begin, WINDOW)?;
                    if has(&head) {
                        lines.push(line(begin, &head));
                        past.push(passed);
                    }
                    passed += 1;
                    to = begin;
                    continue 'parts;
                }
                None => break,
            };
            if has(&part[start..stop]) {
                lines.push(line(from + start as u64, &part[start..stop]));
                past.push(passed);
            }
            passed += 1;
            end = start;
        }
        to = from + end as u64;
    }
    lines.reverse();
    past.reverse();
    Ok(Found {
        lines,
        past,
        end: to,
    })
}

/// So much of a line counts for what it is, and is sent.
fn cut(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    &line[..line.len().min(LONGEST)]
}

fn line(at: u64, bytes: &[u8]) -> Line {
    let whole = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    let bytes = cut(bytes);
    let is_cut = bytes.len() < whole.len();
    let mut text = String::from_utf8_lossy(bytes).into_owned();
    if is_cut && text.ends_with('\u{fffd}') {
        text.pop();
    }
    Line {
        at,
        text,
        is_cut,
        level: level_of(bytes),
        kind: kind_of(bytes),
        number: None,
    }
}

/// The line, or nothing if there is none. It goes through as much as it needs to.
fn find(look: &Look<'_>, words: String, from: u64, back: bool, only: Only) -> Result<Value, No> {
    let all = look.thing.bytes;
    let from = from.min(all);
    if words.is_empty() && only.is_all() {
        return Ok(json!({ "at": null }));
    }
    look.may_read(if back { from } else { all - from })?;
    // What shows has to have its words, and what somebody looks for too.
    let both = |line: &[u8]| only.has(line) && has_words(line, &words);
    let found = match back {
        true => lines_before(look, from, 1, &both)?,
        false => {
            let is_inside = from > 0 && look.thing.part(from - 1, 1)? != b"\n";
            let from = match is_inside {
                true => end_of_line(look, from)?,
                false => from,
            };
            lines_from(look, from, 1, &both)?
        }
    };
    Ok(json!({ "at": found.lines.first().map(|line| line.at) }))
}

/// How bad a line of a log is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    /// To find the number of any line without counting from the start.
    #[serde(skip)]
    marks: Vec<Mark>,
}

/// So many lines are before the one that begins there.
#[derive(Debug, Clone, Copy)]
struct Mark {
    at: u64,
    lines: u64,
}

/// There is a mark after each of these many bytes.
const MARK: u64 = 256 * 1024;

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
            + self.marks.len() * size_of::<Mark>()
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
    marks: Vec<Mark>,
    /// The last line without its numbers, to need no new memory for each.
    kind: Vec<u8>,
}

impl Counting {
    fn add(&mut self, at: u64, line: &[u8]) {
        let line = cut(line);
        if self.marks.last().is_none_or(|last| at - last.at >= MARK) {
            self.marks.push(Mark {
                at,
                lines: self.lines,
            });
        }
        self.lines += 1;
        let level = level_of(line);
        self.levels.add(level);
        let place = (u128::from(at) * PLACES as u128 / u128::from(self.all)) as usize;
        self.places[place.min(PLACES - 1)].add(level);
        self.kind.clear();
        without_numbers(line, &mut self.kind);
        if self.kind.is_empty() {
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
                text: kind_words(&text),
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
            marks: self.marks,
        }
    }
}

fn kind_of(line: &[u8]) -> String {
    let mut kind = Vec::new();
    without_numbers(line, &mut kind);
    kind_words(&kind)
}

fn kind_words(kind: &[u8]) -> String {
    String::from_utf8_lossy(kind).into_owned()
}

/// `#` for each number, also one with letters in it such as `a3f9`. How far a line stands to the
/// right does not matter.
fn without_numbers(line: &[u8], kind: &mut Vec<u8>) {
    const LONGEST_KIND: usize = 200;
    for word in line
        .trim_ascii()
        .split_inclusive(|byte| !byte.is_ascii_alphanumeric())
    {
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
    kind.truncate(kind.trim_ascii_end().len());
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
    fn only_some_lines_show_if_somebody_wants_that() {
        let only = |only: Value| {
            let got = json!({ "is": "from", "from": 0, "most": 9, "only": only });
            let on = ask("a", LOG, got).expect("lines");
            let got = json!({ "is": "before", "before": LOG.len(), "most": 9, "only": only });
            let back = ask("a", LOG, got).expect("lines");
            assert_eq!(texts(&on), texts(&back));
            assert_eq!((&on["to"], &back["from"]), (&json!(LOG.len()), &json!(0)));
            texts(&on)
                .iter()
                .map(|line| line[6..8].to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(only(json!({ "level": "warning" })), ["02", "09"]);
        assert_eq!(
            only(json!({ "kind": "#:#:# WARN slow # ms" })),
            ["02", "09"]
        );
        assert_eq!(only(json!({ "level": "warning", "words": "340" })), ["09"]);
        assert_eq!(only(json!({ "words": "START" })), ["01"]);
        let find = json!({ "is": "find", "from": 21, "only": { "level": "warning" } });
        let at = ask("a", LOG, find).expect("a place")["at"]
            .as_u64()
            .expect("one");
        assert!(LOG[at as usize..].starts_with(b"04:22:09"));
    }

    #[test]
    fn once_all_is_counted_each_line_has_its_number() {
        let folder = crate::things::tests::folder(&[("a", b"")]);
        let text: String = (1..=90_000).map(|i| format!("line {i}\n")).collect();
        std::fs::write(folder.path().join("a"), &text).expect("write");
        let place = crate::things::Place::Folder(folder.path().to_owned());
        let thing = crate::things::Thing::open(&place, Some("a"), "all").expect("a file");
        let stop = std::sync::atomic::AtomicBool::new(false);
        let ask = |ask| super::super::read(&thing, None, ask, false, &stop).expect("lines");
        let middle = text.find("line 70000\n").expect("it");
        let from = json!({ "is": "from", "from": middle, "most": 3 });
        assert_eq!(ask(from.clone())["lines"][0]["number"], Value::Null);
        ask(json!({ "is": "sum" }));
        for wanted in [
            from,
            json!({ "is": "from", "from": middle, "most": 2, "only": { "words": "500" } }),
            json!({ "is": "before", "before": middle, "most": 2 }),
            json!({ "is": "before", "before": text.len(), "most": 2 }),
            json!({ "is": "before", "before": text.len(), "most": 2, "only": { "words": "123" } }),
        ] {
            let got = ask(wanted);
            let lines = got["lines"].as_array().expect("lines");
            assert!(lines.len() >= 2);
            for line in lines {
                assert_eq!(line["text"], format!("line {}", line["number"]), "{line}");
            }
        }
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

    /// One line is longer than what is read at once.
    #[test]
    fn a_very_long_line_is_one_also_backwards() {
        let long = "x".repeat(600_000);
        let file = format!("first\nsecond\n{long}\nlast\n");
        for is_counted in [false, true] {
            let folder = crate::things::tests::folder(&[("a", file.as_bytes())]);
            let place = crate::things::Place::Folder(folder.path().to_owned());
            let thing = crate::things::Thing::open(&place, Some("a"), "all").expect("a file");
            let stop = std::sync::atomic::AtomicBool::new(false);
            let read = |ask| super::super::read(&thing, None, ask, false, &stop).expect("lines");
            if is_counted {
                read(json!({ "is": "sum" }));
            }
            let got = read(json!({ "is": "before", "before": file.len(), "most": 9 }));
            let lines = got["lines"].as_array().expect("lines");
            let places: Vec<_> = lines.iter().map(|line| &line["at"]).collect();
            assert_eq!(places, [0, 6, 13, 600_014]);
            assert_eq!(lines[2]["is_cut"], true);
            if is_counted {
                let numbers: Vec<_> = lines.iter().map(|line| &line["number"]).collect();
                assert_eq!(numbers, [1, 2, 3, 4]);
            }
            let find = json!({ "is": "find", "words": "xx", "from": 600_014, "back": true });
            assert_eq!(read(find)["at"], 13);
        }
    }

    #[test]
    fn a_word_far_into_a_line_is_found() {
        let file = format!("one\n{} needle\n", "y".repeat(3000));
        let find = json!({ "is": "find", "words": "Needle", "from": 0 });
        assert_eq!(ask("a", file.as_bytes(), find).expect("a place")["at"], 4);
    }

    #[test]
    fn lines_that_differ_in_their_indentation_are_of_one_kind() {
        let sum = ask("a", b"}\n  }\n\t}\n", json!({ "is": "sum" })).expect("a sum");
        assert_eq!(sum["kinds"].as_array().expect("kinds").len(), 1);
        assert_eq!(sum["kinds"][0]["count"], 3);
        let only = json!({ "is": "from", "from": 0, "most": 9, "only": { "kind": "}" } });
        let got = ask("a", b"}\n  }\n\t}\n", only).expect("lines");
        assert_eq!(got["lines"].as_array().expect("lines").len(), 3);
    }

    /// A file with holes needs no room on the disk.
    #[test]
    fn a_line_as_long_as_a_huge_file_asks_first() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = std::fs::File::create(folder.path().join("a")).expect("a file");
        file.set_len(20_000_000_000).expect("room");
        let place = crate::things::Place::Folder(folder.path().to_owned());
        let thing = crate::things::Thing::open(&place, Some("a"), "all").expect("a file");
        let stop = std::sync::atomic::AtomicBool::new(false);
        for ask in [
            json!({ "is": "from", "from": 0, "most": 1 }),
            json!({ "is": "before", "before": 20_000_000_000_u64, "most": 1 }),
        ] {
            let got = super::super::read(&thing, Some("lines"), ask, false, &stop);
            assert!(matches!(got, Err(No::Heavy(_))), "{got:?}");
        }
    }
}
