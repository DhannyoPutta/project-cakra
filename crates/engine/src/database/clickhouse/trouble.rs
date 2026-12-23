//! Turns an error of ClickHouse into a short sentence, and finds the place in
//! the SQL of the step.

use std::time::Duration;

use crate::database::Limits;
use crate::run::Failure;

const LONGEST: usize = 500;

/// Which part of what was sent is the SQL of the step.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub start: usize,
    pub length: usize,
}

/// `code` is the number of the error, such as 62 for a mistake in the SQL.
pub(super) fn explain(
    code: u32,
    text: &str,
    name: &str,
    user: &str,
    limits: &Limits,
    place: Option<Place>,
) -> Failure {
    let limit = |what: &str, word: &str, value: String| {
        Failure::new(format!(
            "this query {what} than your limit of {value} (`{word}` in the limits of this login). \
             ClickHouse stopped it"
        ))
    };
    let said = tidy(text);
    match code {
        159 | 160 => limit("took longer", "time", time(limits.time)),
        307 => limit("read more", "read", size(limits.read)),
        396 => limit("gave back more", "result", size(limits.result)),
        // Which of the two is wrong is not said, on purpose.
        192..=194 | 516 => Failure::new(format!(
            "{name} did not let `{user}` in: the user name or the password is wrong"
        )),
        81 => Failure::new(format!("{name} has no database with this name: {said}")),
        164 if said.contains("Cannot modify") => Failure::new(format!(
            "the login `{user}` cannot be used: {name} fixed its settings with `readonly`, so \
             Cakrawala cannot set your limits. Ask the administrator for a login that may only \
             read because of its rights (`GRANT SELECT`), or to allow these settings with \
             `CHANGEABLE_IN_READONLY`. ClickHouse says: {said}"
        )),
        164 => Failure::new(
            "a step can only read, and only inside its own database. Something in this SQL \
             writes, or reaches another place, such as `url()` or `file()`",
        ),
        452 => Failure::new(format!(
            "{name} does not allow the limits of this login, so choose lower ones. ClickHouse \
             says: {said}"
        )),
        62 => mistake(text, place),
        _ => Failure::new(format!("ClickHouse says: {said}")),
    }
}

/// The text begins like `Syntax error: failed at position 33 (JSON) (line 2,
/// col 17): `. The position counts bytes from 1 and includes what is around the
/// step.
fn mistake(text: &str, place: Option<Place>) -> Failure {
    const START: &str = "failed at position ";
    let found = text.find(START).and_then(|at| {
        let rest = &text[at + START.len()..];
        let (position, rest) = rest.split_once(" (")?;
        let (word, _) = rest.split_once(") (line ")?;
        Some((position.parse::<usize>().ok()?, word))
    });
    let (Some((position, word)), Some(place)) = (found, place) else {
        return Failure::new(format!("ClickHouse says: {}", tidy(text)));
    };
    let offset = position.saturating_sub(1).checked_sub(place.start);
    let is_over = word == "end of query" || offset.is_some_and(|offset| offset >= place.length);
    let mut failure = Failure::new(match is_over {
        true => "ClickHouse cannot read this SQL: it ends too early".to_owned(),
        false => format!("ClickHouse cannot read this SQL from `{}` on", short(word)),
    });
    failure.offset = offset.map(|offset| offset.min(place.length));
    failure
}

/// Leaves out what does not help: numbers, names of errors and versions, the
/// list of calls inside ClickHouse, and the whole query again.
fn tidy(text: &str) -> String {
    let mut text = text.trim();
    if let Some((_, rest)) = text.split_once("Exception: ") {
        text = rest;
    }
    for end in [" (version ", "Stack trace", "Expected one of:"] {
        text = text.split(end).next().unwrap_or(text);
    }
    text = text.trim_end();
    // Such as ` (UNKNOWN_TABLE)`.
    if let Some((rest, name)) = text.rsplit_once(" (")
        && let Some(name) = name.strip_suffix(')')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
    {
        text = rest;
    }
    let mut hint = "";
    for start in [
        " in scope ",
        " In scope ",
        ": While ",
        ": while executing",
        ": While executing",
    ] {
        if let Some((before, after)) = text.split_once(start) {
            if let Some(at) = after.find("Maybe you meant") {
                hint = &after[at..];
            }
            text = before;
        }
    }
    let text = text.trim_end_matches([' ', '.', ':', ',']);
    let hint = hint.trim_end_matches([' ', '.', '?']);
    let whole = match hint {
        "" => text.to_owned(),
        hint => format!("{text}. {hint}"),
    };
    short(&whole)
}

/// One line that cannot do anything to a terminal.
fn short(text: &str) -> String {
    let mut line: String = text
        .chars()
        .map(|letter| match letter.is_control() {
            true => ' ',
            false => letter,
        })
        .take(LONGEST)
        .collect();
    if text.chars().nth(LONGEST).is_some() {
        line.push_str(" ...");
    }
    line
}

/// Such as `100 GB`.
pub(super) fn size(bytes: u64) -> String {
    let units = [
        ("TB", 1_000_000_000_000),
        ("GB", 1_000_000_000),
        ("MB", 1_000_000),
        ("kB", 1000),
    ];
    match units.into_iter().find(|(_, unit)| bytes >= *unit) {
        Some((name, unit)) => {
            let tenths = u128::from(bytes) * 10 / u128::from(unit);
            match (tenths / 10, tenths % 10) {
                (whole, 0) => format!("{whole} {name}"),
                (whole, tenth) => format!("{whole}.{tenth} {name}"),
            }
        }
        None => format!("{bytes} bytes"),
    }
}

/// Such as `10 minutes`.
pub(super) fn time(time: Duration) -> String {
    let count = |number: u64, unit: &str| match number {
        1 => format!("1 {unit}"),
        _ => format!("{number} {unit}s"),
    };
    match time.as_secs() {
        0 => format!("{} milliseconds", time.as_millis()),
        seconds if seconds.is_multiple_of(3600) => count(seconds / 3600, "hour"),
        seconds if seconds.is_multiple_of(60) => count(seconds / 60, "minute"),
        seconds => count(seconds, "second"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(code: u32, text: &str) -> Failure {
        let place = Place {
            start: 16,
            length: 20,
        };
        explain(
            code,
            text,
            "db.example.com",
            "sari",
            &Limits::default(),
            Some(place),
        )
    }

    // The texts are real ones of ClickHouse 26.8.
    #[test]
    fn errors_become_short() {
        let texts = [
            (
                47,
                "Code: 47. DB::Exception: Unknown expression identifier `amont` in scope SELECT amont FROM orders. Maybe you meant: ['amount']. (UNKNOWN_IDENTIFIER) (version 26.8.73.10 (official build))",
                "ClickHouse says: Unknown expression identifier `amont`. Maybe you meant: ['amount']",
            ),
            (
                60,
                "Code: 60. DB::Exception: Unknown table expression identifier 'ordrs' in scope SELECT * FROM ordrs. Maybe you meant shop.orders?. (UNKNOWN_TABLE) (version 26.8.73.10 (official build))",
                "ClickHouse says: Unknown table expression identifier 'ordrs'. Maybe you meant shop.orders",
            ),
            (
                395,
                "Code: 395. DB::Exception: Value passed to 'throwIf' function is non-zero: while executing 'FUNCTION throwIf(equals(__table2.number, 100000_UInt32) :: 0) -> throwIf(equals(__table2.number, 100000_UInt32)) UInt8 : 1'. (FUNCTION_THROW_IF_VALUE_IS_NON_ZERO) (version 26.8.73.10 (official build))",
                "ClickHouse says: Value passed to 'throwIf' function is non-zero",
            ),
            (
                307,
                "Code: 307. DB::Exception: Limit for rows or bytes to read exceeded, max bytes: 976.56 KiB, current bytes: 5.49 MiB: While executing MergeTreeSelect(pool: ReadPool, algorithm: Thread). (TOO_MANY_BYTES) (version 26.8.73.10 (official build))",
                "this query read more than your limit of 100 GB (`read` in the limits of this login). ClickHouse stopped it",
            ),
        ];
        for (code, text, expected) in texts {
            assert_eq!(say(code, text).message, expected);
        }
    }

    #[test]
    fn a_mistake_has_its_place_in_the_step() {
        let text = |position: usize, word: &str| {
            format!(
                "Code: 62. DB::Exception: Syntax error: failed at position {position} ({word}) (line 2, col 17): JSON\n). Expected one of: token, FROM. (SYNTAX_ERROR) (version 26.8.73.10 (official build))"
            )
        };
        let found = say(62, &text(33, "JSON"));
        assert_eq!(found.offset, Some(16));
        assert_eq!(
            found.message,
            "ClickHouse cannot read this SQL from `JSON` on"
        );
        // The bracket after the step.
        let found = say(62, &text(38, ")"));
        assert_eq!(found.offset, Some(20));
        assert!(found.message.contains("ends too early"));
        // Before the step, which cannot be shown.
        assert_eq!(say(62, &text(3, "x")).offset, None);
    }

    #[test]
    fn an_error_cannot_do_anything_to_the_terminal() {
        let text = format!(
            "Code: 1. DB::Exception: a\u{1b}[31mb\r\n{}",
            "x".repeat(2000)
        );
        let found = say(1, &text).message;
        assert!(!found.contains(char::is_control));
        assert!(found.len() < 600);
    }

    #[test]
    fn limits_look_like_the_user_wrote_them() {
        assert_eq!(size(100_000_000_000), "100 GB");
        assert_eq!(size(1_500_000), "1.5 MB");
        assert_eq!(size(12), "12 bytes");
        assert_eq!(time(Duration::from_secs(600)), "10 minutes");
        assert_eq!(time(Duration::from_secs(90)), "90 seconds");
    }
}
