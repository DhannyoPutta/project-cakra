//! What a story names. The board reads the same text in `page/src/story/read.ts`, and
//! `tests/stories.json` has the cases that both have to read alike.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::command::is_valid_name;
use crate::views;

/// The text with another name for a step, in values and in cards.
pub fn renamed(text: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let bare = line.trim();
        if let Some(fence) = Fence::opens(bare) {
            out.push_str(line);
            let mut inside = String::new();
            let mut end = None;
            for line in lines.by_ref() {
                if fence.is_closed_by(line.trim()) {
                    end = Some(line);
                    break;
                }
                inside.push_str(line);
            }
            let card = (fence.about == "card").then(|| views::rename_card(&inside, old, new));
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
                if line.trim().ends_with("$$") {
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
            about: about.trim(),
        })
    }

    fn is_closed_by(&self, line: &str) -> bool {
        line.starts_with(self.marks) && line.trim_start_matches(&self.marks[..1]).is_empty()
    }
}

/// Every `{step}` and `{step.result}` of a line, and where its name is. None of those in code,
/// in equations or in addresses.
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
            '$' if rest[1..].starts_with(char::is_whitespace) => 1,
            '$' => {
                let marks = if rest.starts_with("$$") { "$$" } else { "$" };
                once(marks.to_owned(), &|| equation(rest)).unwrap_or(1)
            }
            ']' if rest.starts_with("](") => {
                let end = once(")".to_owned(), &|| rest.find(')'));
                end.map_or(1, |end| end + 1)
            }
            '{' => {
                let end = once("}".to_owned(), &|| rest.find('}'));
                let name = end.map(|end| &rest[1..end]);
                match name.filter(|name| is_name(name)) {
                    Some(name) => {
                        found.push((at + 1..at + 1 + name.len(), name));
                        name.len() + 2
                    }
                    None => 1,
                }
            }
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
        let is_free = !before.is_empty() && !before.ends_with(char::is_whitespace);
        let is_own = !before.ends_with('\\');
        let is_money = inside[at + 1..].starts_with(|c: char| c.is_ascii_digit());
        is_free && is_own && !is_money
    };
    let (end, _) = inside.match_indices('$').find(ends)?;
    Some(end + 2)
}

fn is_name(text: &str) -> bool {
    match text.split_once('.') {
        Some((step, result)) => is_valid_name(step) && is_valid_name(result),
        None => is_valid_name(text),
    }
}
