//! Limits in words, such as `10 minutes` and `100 GB`: those of a login, and
//! those of a step in the project file.

use std::time::Duration;

use crate::span;

/// From large to small. A kB is 1000 bytes, as everywhere in Cakrawala.
const SIZES: [(&str, u64); 7] = [
    ("EB", 1_000_000_000_000_000_000),
    ("PB", 1_000_000_000_000_000),
    ("TB", 1_000_000_000_000),
    ("GB", 1_000_000_000),
    ("MB", 1_000_000),
    ("kB", 1000),
    ("B", 1),
];

const TIMES: [(&str, u64); 4] = [
    ("day", 24 * 3600),
    ("hour", 3600),
    ("minute", 60),
    ("second", 1),
];

const NOTHING: &str = "must be more than 0";

/// Reads a time such as `10 minutes`. The error is the end of a sentence that
/// starts with the name of the limit. Zero is refused here and in `size`,
/// because databases take it for no limit.
pub fn time(text: &str) -> Result<Duration, String> {
    let time = span::parse(text)?;
    match time.is_zero() {
        true => Err(NOTHING.to_owned()),
        false => Ok(time),
    }
}

/// Reads a size such as `100 GB` or `1.5 TB`.
pub fn size(text: &str) -> Result<u64, String> {
    let wrong = || "must be a number and a unit, such as `500 MB`, `100 GB` or `1.5 TB`".to_owned();
    let text = text.trim();
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.');
    let (number, unit) = text.split_at(end.unwrap_or(text.len()));
    let unit = unit.trim_start();
    let known = |(name, _): &&(&str, u64)| name.eq_ignore_ascii_case(unit);
    let (_, bytes) = SIZES.iter().find(known).ok_or_else(wrong)?;
    // Whole numbers, because a fraction would come out a little different.
    let (whole, part) = number.split_once('.').unwrap_or((number, "0"));
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !is_number(whole) || !is_number(part) || part.len() > 18 {
        return Err(wrong());
    }
    let digits: u128 = part.parse().map_err(|_| wrong())?;
    let part = digits * u128::from(*bytes) / 10_u128.pow(part.len() as u32);
    let whole = whole.parse::<u128>().ok();
    let total = whole
        .and_then(|whole| whole.checked_mul(u128::from(*bytes)))
        .and_then(|whole| whole.checked_add(part))
        .and_then(|total| u64::try_from(total).ok());
    match total {
        Some(0) => Err(NOTHING.to_owned()),
        Some(total) => Ok(total),
        None => Err("is too large, 18 EB is the most".to_owned()),
    }
}

/// So that `size` reads exactly the same again.
pub fn size_in_words(bytes: u64) -> String {
    let (unit, one) = largest(&SIZES, bytes);
    format!("{} {unit}", bytes / one)
}

/// So that `time` reads exactly the same again. Parts of a second are
/// left out.
pub fn time_in_words(time: Duration) -> String {
    let seconds = time.as_secs().max(1);
    let (unit, one) = largest(&TIMES, seconds);
    let number = seconds / one;
    let plural = if number == 1 { "" } else { "s" };
    format!("{number} {unit}{plural}")
}

/// The largest unit that gives a whole number.
fn largest(units: &[(&'static str, u64)], amount: u64) -> (&'static str, u64) {
    let whole = |(_, one): &&(&str, u64)| amount >= *one && amount.is_multiple_of(*one);
    units.iter().find(whole).copied().unwrap_or(("B", 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_a_number_and_a_unit() {
        for (text, bytes) in [
            ("1 B", 1),
            ("100 GB", 100_000_000_000),
            ("1.5 TB", 1_500_000_000_000),
            ("0.1 kB", 100),
            ("100gb", 100_000_000_000),
            (" 2  EB ", 2_000_000_000_000_000_000),
        ] {
            assert_eq!(size(text), Ok(bytes), "{text}");
        }
    }

    #[test]
    fn other_sizes_are_refused() {
        for (text, expected) in [
            ("", "a number and a unit"),
            ("100", "a number and a unit"),
            ("GB", "a number and a unit"),
            ("100 GiB", "a number and a unit"),
            ("1.2.3 GB", "a number and a unit"),
            (". GB", "a number and a unit"),
            ("-1 GB", "a number and a unit"),
            ("1,5 GB", "a number and a unit"),
            ("0 GB", "more than 0"),
            ("0.1 B", "more than 0"),
            ("19 EB", "too large"),
            ("99999999999999999999999999999999999999999 B", "too large"),
        ] {
            let error = size(text).expect_err(text);
            assert!(error.contains(expected), "{text}: {error}");
        }
    }

    #[test]
    fn what_is_written_reads_the_same_again() {
        for (bytes, words) in [
            (1, "1 B"),
            (1001, "1001 B"),
            (100_000_000_000, "100 GB"),
            (1_500_000_000_000, "1500 GB"),
            (u64::MAX, "18446744073709551615 B"),
        ] {
            assert_eq!(size_in_words(bytes), words);
            assert_eq!(size(words), Ok(bytes));
        }
        for (seconds, words) in [
            (1, "1 second"),
            (90, "90 seconds"),
            (600, "10 minutes"),
            (3600, "1 hour"),
            (172_800, "2 days"),
        ] {
            let length = Duration::from_secs(seconds);
            assert_eq!(time_in_words(length), words);
            assert_eq!(time(words), Ok(length));
        }
        assert_eq!(time("0 days"), Err(NOTHING.to_owned()));
    }
}
