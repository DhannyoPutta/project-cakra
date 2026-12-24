//! Shows what is different between two texts, line by line.

use cakrawala_engine::lines::{Line, compare};
use console::measure_text_width;

use crate::show::To;

/// How many lines to show around a change.
const AROUND: usize = 2;

/// Each line of the result begins with two spaces, and has no line break at its end. A line
/// that is too long for the terminal goes on in the next one, under its start. If the
/// terminal did that, a text could begin where only our own words do.
pub fn show(before: &[String], now: &[String], to: To) -> Vec<String> {
    show_in(to.width(), before, now, to)
}

fn show_in(width: usize, before: &[String], now: &[String], to: To) -> Vec<String> {
    let lines = compare(before, now);
    let is_change = |line: &Line<'_>| !matches!(line, Line::Same(_));
    let mut shown = Vec::new();
    let mut is_left_out = false;
    for (at, line) in lines.iter().enumerate() {
        let near = at.saturating_sub(AROUND)..lines.len().min(at + AROUND + 1);
        if !lines[near].iter().any(is_change) {
            is_left_out = true;
            continue;
        }
        if is_left_out && !shown.is_empty() {
            shown.push(to.grey("  …").to_string());
        }
        is_left_out = false;
        let (Line::Same(text) | Line::Gone(text) | Line::New(text)) = line;
        for (at, piece) in broken(text, width.saturating_sub(4))
            .into_iter()
            .enumerate()
        {
            let mark = |mark| if at == 0 { mark } else { ' ' };
            shown.push(match line {
                Line::Same(_) => format!("    {piece}"),
                Line::Gone(_) => format!("  {}", to.red(format!("{} {piece}", mark('-')))),
                Line::New(_) => format!("  {}", to.green(format!("{} {piece}", mark('+')))),
            });
        }
    }
    shown
}

/// Single lines with their marks, `+` for each that is new, in at most this many characters.
pub fn marked(lines: &[(bool, String)], width: usize, to: To) -> Vec<String> {
    let mut shown = Vec::new();
    for (is_new, text) in lines {
        let (mark, paint): (_, fn(To, String) -> _) = match is_new {
            true => ('+', |to: To, text: String| to.green(text).to_string()),
            false => ('-', |to: To, text: String| to.red(text).to_string()),
        };
        let pieces = broken(text, width.saturating_sub(2))
            .into_iter()
            .enumerate();
        shown.extend(pieces.map(|(at, piece)| {
            let mark = if at == 0 { mark } else { ' ' };
            paint(to, format!("{mark} {piece}"))
        }));
    }
    shown
}

/// The text in pieces that are at most this wide. Some characters take two places, and
/// accents take none.
fn broken(text: &str, most: usize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let (mut start, mut width) = (0, 0);
    for (at, c) in text.char_indices() {
        let more = measure_text_width(c.encode_utf8(&mut [0; 4]));
        if width + more > most && at > start {
            pieces.push(&text[start..at]);
            (start, width) = (at, 0);
        }
        width += more;
    }
    pieces.push(&text[start..]);
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn shown(before: &str, now: &str) -> String {
        show(&lines(before), &lines(now), To::Errors).join("\n")
    }

    #[test]
    fn it_shows_each_change_with_what_is_around_it() {
        assert_eq!(shown("a b c", "a b c"), "");
        assert_eq!(shown("a b c", "a x c"), "    a\n  - b\n  + x\n    c");
        assert_eq!(
            shown("1 2 3 4 5 6 7 8 9", "1 2 3 4 5 6 7 8 9 10"),
            "    8\n    9\n  + 10"
        );
        assert_eq!(
            shown("a 1 2 3 4 5 6 b", "x 1 2 3 4 5 6"),
            "  - a\n  + x\n    1\n    2\n  …\n    5\n    6\n  - b"
        );
    }

    #[test]
    fn a_long_line_goes_on_under_its_start() {
        let show = |before: &str, now: &str| {
            let one = |text: &str| [text.to_owned()];
            show_in(9, &one(before), &one(now), To::Errors).join("\n")
        };
        assert_eq!(
            show("12345", "123456 89ab"),
            "  - 12345\n  + 12345\n    6 89a\n    b"
        );
        // Chinese characters are twice as wide, and an accent stays with its letter.
        assert_eq!(
            show("\u{5b57}\u{5b57}\u{5b57}", "abcde\u{301}f"),
            "  - \u{5b57}\u{5b57}\n    \u{5b57}\n  + abcde\u{301}\n    f"
        );
    }
}
