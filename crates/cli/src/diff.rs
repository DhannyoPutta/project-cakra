//! Shows what is different between two texts, line by line.

use console::measure_text_width;

use crate::show::To;

/// How many lines to show around a change.
const AROUND: usize = 2;

/// Above this, looking for the shortest way takes too long. Then all that is between the
/// first and the last change counts as changed.
const MOST: usize = 4_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line<'a> {
    Same(&'a str),
    Gone(&'a str),
    New(&'a str),
}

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

fn compare<'a>(before: &'a [String], now: &'a [String]) -> Vec<Line<'a>> {
    let both = before.iter().zip(now);
    let start = both.take_while(|(one, other)| one == other).count();
    let (before_rest, now_rest) = (&before[start..], &now[start..]);
    let both = before_rest.iter().rev().zip(now_rest.iter().rev());
    let end = both.take_while(|(one, other)| one == other).count();
    let (old, new) = (
        &before_rest[..before_rest.len() - end],
        &now_rest[..now_rest.len() - end],
    );
    let same = |lines: &'a [String]| lines.iter().map(|line| Line::Same(line));
    let mut lines: Vec<Line<'_>> = same(&before[..start]).collect();
    lines.extend(middle(old, new));
    lines.extend(same(&before_rest[before_rest.len() - end..]));
    lines
}

/// The longest list of lines that is in both stays, and the rest is gone or new.
fn middle<'a>(old: &'a [String], new: &'a [String]) -> Vec<Line<'a>> {
    let gone = |lines: &'a [String]| lines.iter().map(|line| Line::Gone(line));
    let added = |lines: &'a [String]| lines.iter().map(|line| Line::New(line));
    if old.len().saturating_mul(new.len()) > MOST {
        return gone(old).chain(added(new)).collect();
    }
    // How many lines the rest of both has in common, from each pair of places on.
    let width = new.len() + 1;
    let mut common = vec![0_u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i * width + j] = if old[i] == new[j] {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut lines = Vec::new();
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            lines.push(Line::Same(&old[i]));
            (i, j) = (i + 1, j + 1);
        } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
            lines.push(Line::Gone(&old[i]));
            i += 1;
        } else {
            lines.push(Line::New(&new[j]));
            j += 1;
        }
    }
    lines.extend(gone(&old[i..]));
    lines.extend(added(&new[j..]));
    lines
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

    /// Whatever it does to be quick, nothing may be missing.
    #[test]
    fn both_texts_can_be_made_from_it() {
        for (before, now) in [
            ("a b c d e f", "b x d f g"),
            ("a a a b", "a b b a a"),
            ("a", "b"),
            ("a b a b a b", "b a b a"),
        ] {
            let (before, now) = (lines(before), lines(now));
            let found = compare(&before, &now);
            let of = |other: fn(&Line<'_>) -> bool| {
                let kept = found.iter().filter(|line| !other(line));
                let texts = kept.map(|line| match line {
                    Line::Same(text) | Line::Gone(text) | Line::New(text) => (*text).to_owned(),
                });
                texts.collect::<Vec<_>>()
            };
            assert_eq!(of(|line| matches!(line, Line::New(_))), before);
            assert_eq!(of(|line| matches!(line, Line::Gone(_))), now);
        }
        let long = |word: &str| (0..3000).map(|n| format!("{word}{n}")).collect::<Vec<_>>();
        assert_eq!(compare(&long("a"), &long("b")).len(), 6000);
    }
}
