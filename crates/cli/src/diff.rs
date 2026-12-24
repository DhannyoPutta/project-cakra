//! Shows what is different between two texts, line by line.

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

/// Each line of the result begins with two spaces, and has no line break at its end.
pub fn show(before: &[String], now: &[String], to: To) -> Vec<String> {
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
        shown.push(match line {
            Line::Same(text) => format!("    {text}"),
            Line::Gone(text) => format!("  {}", to.red(format!("- {text}"))),
            Line::New(text) => format!("  {}", to.green(format!("+ {text}"))),
        });
    }
    shown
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
