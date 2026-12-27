//! What a story names. The board reads the same text in `page/src/story/read.ts`, and
//! `tests/stories.json` has the cases that both have to read alike.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::command::is_valid_name;
use crate::views;

/// What JavaScript takes for a space, because the page reads the same text.
fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

/// The text with another name for a step, in values and in cards.
pub fn renamed(text: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let bare = line.trim_matches(is_space);
        if let Some(fence) = Fence::opens(bare) {
            out.push_str(line);
            let mut inside = String::new();
            let mut end = None;
            for line in lines.by_ref() {
                if fence.is_closed_by(line.trim_matches(is_space)) {
                    end = Some(line);
                    break;
                }
                inside.push_str(line);
            }
            // Without an end, it is only code.
            let is_card = fence.about == "card" && end.is_some();
            let card = is_card.then(|| views::rename_card(&inside, old, new));
            out.push_str(&card.flatten().unwrap_or(inside));
            out.push_str(end.unwrap_or_default());
            continue;
        }
        if let Some(rest) = bare.strip_prefix("$$")
            && !rest.contains("$$")
        {
            out.push_str(line);
            for line in lines.by_ref() {
                out.push_str(line);
                if line.trim_matches(is_space).ends_with("$$") {
                    break;
                }
            }
            continue;
        }
        let mut done = 0;
        for (place, name) in values(line) {
            if name.split('.').next() == Some(old) {
                out.push_str(&line[done..place.start]);
                out.push_str(new);
                done = place.start + old.len();
            }
        }
        out.push_str(&line[done..]);
    }
    out
}

/// The line in front of a block of code.
struct Fence<'a> {
    marks: &'a str,
    about: &'a str,
}

impl<'a> Fence<'a> {
    fn opens(line: &'a str) -> Option<Self> {
        let mark = line.chars().next().filter(|c| "`~".contains(*c))?;
        let about = line.trim_start_matches(mark);
        let marks = &line[..line.len() - about.len()];
        // Three marks can also be around a word in a line.
        let is_one = marks.len() >= 3 && !(mark == '`' && about.contains('`'));
        is_one.then(|| Self {
            marks,
            about: about.trim_matches(is_space),
        })
    }

    fn is_closed_by(&self, line: &str) -> bool {
        line.starts_with(self.marks) && line.trim_start_matches(&self.marks[..1]).is_empty()
    }
}

/// Every `{step}` and `{step.result}` of a line, and where its name is. None of those in code,
/// in equations, in addresses or in what a picture is called.
fn values(line: &str) -> Vec<(Range<usize>, &str)> {
    let mut found = Vec::new();
    // What has no end further on, so that nobody looks for it again and again.
    let mut endless = BTreeSet::new();
    let mut once = |what: String, find: &dyn Fn() -> Option<usize>| {
        if endless.contains(&what) {
            return None;
        }
        let end = find();
        if end.is_none() {
            endless.insert(what);
        }
        end
    };
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        let rest = &line[at..];
        let length = match c {
            '\\' => {
                let next = rest[1..].chars().next();
                1 + usize::from(next.is_some_and(|next| next.is_ascii_punctuation()))
            }
            '`' => {
                let marks = rest.len() - rest.trim_start_matches('`').len();
                let end = once("`".repeat(marks), &|| code_until(&rest[marks..], marks));
                marks + end.unwrap_or(0)
            }
            // A space behind it says nothing about the next one.
            '$' if rest[1..].starts_with(is_space) => 1,
            '$' => {
                let marks = if rest.starts_with("$$") { "$$" } else { "$" };
                once(marks.to_owned(), &|| equation(rest)).unwrap_or(1)
            }
            ']' if rest.starts_with("](") => {
                let end = once(")".to_owned(), &|| rest.find(')'));
                end.map_or(1, |end| end + 1)
            }
            '!' if rest.starts_with("![") => picture(rest).unwrap_or(1),
            'h' if !line[..at].ends_with(is_word) => address(rest).unwrap_or(1),
            '{' => match value(rest) {
                Some(name) => {
                    found.push((at + 1..at + 1 + name.len(), name));
                    name.len() + 2
                }
                None => 1,
            },
            c => c.len_utf8(),
        };
        at += length;
    }
    found
}

/// How far it is to the end of code that began with so many marks.
fn code_until(text: &str, marks: usize) -> Option<usize> {
    let mut at = 0;
    loop {
        at += text[at..].find('`')?;
        let run = text[at..].len() - text[at..].trim_start_matches('`').len();
        at += run;
        if run == marks {
            return Some(at);
        }
    }
}

/// How long the equation is that begins here. The rules for one `$` are those of Pandoc, so
/// that amounts of money are none.
fn equation(text: &str) -> Option<usize> {
    if let Some(rest) = text.strip_prefix("$$") {
        return rest.find("$$").map(|end| end + 4);
    }
    let inside = &text[1..];
    let ends = |(at, _): &(usize, &str)| {
        let before = &inside[..*at];
        let is_free = !before.is_empty() && !before.ends_with(is_space);
        let is_own = !before.ends_with('\\');
        let is_money = inside[at + 1..].starts_with(|c: char| c.is_ascii_digit());
        is_free && is_own && !is_money
    };
    let (end, _) = inside.match_indices('$').find(ends)?;
    Some(end + 2)
}

/// The name in the braces that begin here. Looks no further than a name can be.
fn value(text: &str) -> Option<&str> {
    let inside = &text[1..];
    let is_own = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_.".contains(c);
    let end = inside.find(|c| !is_own(c))?;
    let name = &inside[..end];
    (inside[end..].starts_with('}') && is_name(name)).then_some(name)
}

/// How long the picture is that begins here: `![words](address)`.
fn picture(text: &str) -> Option<usize> {
    let mut at = 2;
    loop {
        match text[at..].chars().next()? {
            ']' => break,
            '[' => return None,
            '\\' => at += 1 + text[at + 1..].chars().next()?.len_utf8(),
            c => at += c.len_utf8(),
        }
    }
    let inside = text[at..].strip_prefix("](")?;
    let address = inside.trim_start_matches(is_space);
    let end = address.find(|c| is_space(c) || "()".contains(c))?;
    let rest = address[end..].trim_start_matches(is_space);
    rest.starts_with(')').then(|| text.len() - rest.len() + 1)
}

/// How long the web address is that begins here, without the end of a sentence.
fn address(text: &str) -> Option<usize> {
    let start = ["https://", "http://"]
        .iter()
        .find(|start| text.starts_with(**start))?;
    let is_end = |c: char| is_space(c) || "<>()[]{}\"'`".contains(c);
    let rest = &text[start.len()..];
    let own = &rest[..rest.find(is_end).unwrap_or(rest.len())];
    let whole = &text[..start.len() + own.len()];
    let bare = whole.trim_end_matches(|c| ".,:;!?*_".contains(c));
    (!own.is_empty()).then_some(bare.len())
}

/// What JavaScript means by a letter of a word.
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_name(text: &str) -> bool {
    match text.split_once('.') {
        Some((step, result)) => is_valid_name(step) && is_valid_name(result),
        None => is_valid_name(text),
    }
}
