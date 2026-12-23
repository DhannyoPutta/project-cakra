//! Lengths of time as people write them, such as `10 minutes`, `5 min` or
//! `1 day`.

use std::time::Duration;

const UNITS: &[(&str, u64)] = &[
    ("second", 1),
    ("minute", 60),
    ("hour", 60 * 60),
    ("day", 24 * 60 * 60),
    ("week", 7 * 24 * 60 * 60),
];

/// These are never written with an `s` for several.
const SHORT: &[(&str, u64)] = &[("s", 1), ("min", 60), ("h", 60 * 60)];

/// Reads a whole number and a unit. The error is the end of a sentence that
/// starts with the name of the setting.
pub fn parse(text: &str) -> Result<Duration, String> {
    let wrong =
        || "must be a whole number of seconds, minutes, hours, days or weeks, such as `1 day`";
    let (number, unit) = text.trim().split_once(' ').ok_or_else(wrong)?;
    // `parse` would also take `+1`.
    if !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(wrong().to_owned());
    }
    let unit = unit.trim_start();
    let long = unit.strip_suffix('s').unwrap_or(unit);
    let is_it = |(name, _): &&(&str, u64)| *name == long;
    let mut short = SHORT.iter().filter(|(name, _)| *name == unit);
    let found = short.next().or_else(|| UNITS.iter().find(is_it));
    let (_, seconds) = found.ok_or_else(wrong)?;
    // Only a number that is too large is left.
    let seconds = number
        .parse::<u64>()
        .ok()
        .and_then(|number| number.checked_mul(*seconds))
        .ok_or("is too long")?;
    Ok(Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_a_number_and_a_unit() {
        for (text, seconds) in [
            ("1 second", 1),
            ("90 seconds", 90),
            ("10 minutes", 600),
            ("1 hour", 3600),
            ("1 day", 86400),
            ("1 days", 86400),
            (" 2  weeks ", 1_209_600),
            ("0 days", 0),
            ("1 s", 1),
            ("5 min", 300),
            ("2 h", 7200),
        ] {
            assert_eq!(parse(text), Ok(Duration::from_secs(seconds)), "{text}");
        }
    }

    #[test]
    fn anything_else_is_a_mistake() {
        for text in [
            "",
            " ",
            "1",
            "day",
            "1day",
            "one day",
            "1.5 hours",
            "-1 day",
            "+1 day",
            "1 month",
            "1 dayss",
            "1 ss",
            "1s",
            "5 m",
            "5 mins",
            "2 hs",
            " days",
        ] {
            let message = parse(text).expect_err(text);
            assert!(message.contains("such as `1 day`"), "{text}: {message}");
        }
        for text in [
            "18446744073709551615 weeks",
            "99999999999999999999999 seconds",
        ] {
            assert_eq!(parse(text), Err("is too long".to_owned()), "{text}");
        }
    }
}
