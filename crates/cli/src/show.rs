//! How things look in the terminal.

use std::fmt::Display;
use std::path::Path;
use std::time::{Duration, SystemTime};

use cakrawala_engine::Problem;
use cakrawala_engine::approval::visible;
use console::{Style, StyledObject};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// Where a text goes. Each decides by itself whether it can show colours.
#[derive(Clone, Copy)]
pub enum To {
    Output,
    Errors,
}

impl To {
    fn style(self) -> Style {
        match self {
            Self::Output => Style::new().for_stdout(),
            Self::Errors => Style::new().for_stderr(),
        }
    }

    /// Something is happening, or would.
    pub fn blue<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(75).apply_to(text)
    }

    /// Something went wrong.
    pub fn orange<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(173).apply_to(text)
    }

    /// Less important than the rest.
    pub fn grey<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(245).apply_to(text)
    }
}

pub fn count(number: usize, thing: &str) -> String {
    let plural = if number == 1 { "" } else { "s" };
    format!("{number} {thing}{plural}")
}

pub fn seconds(took: Duration) -> String {
    let whole = took.as_secs();
    match whole {
        // Rounded first, so that this never says 60.0 s.
        _ if took < Duration::from_millis(59_950) => format!("{:.1} s", took.as_secs_f64()),
        0..3600 => format!("{} min {} s", whole.max(60) / 60, whole.max(60) % 60),
        _ => format!("{} h {} min", whole / 3600, whole % 3600 / 60),
    }
}

pub fn size(bytes: u64) -> String {
    let mut number = bytes as f64;
    let mut unit = "B";
    for larger in ["kB", "MB", "GB", "TB"] {
        // Rounded, so that this never says 1000 kB.
        if number < 999.5 {
            break;
        }
        number /= 1000.0;
        unit = larger;
    }
    let short = format!("{number:.1}");
    match short.strip_suffix(".0") {
        Some(whole) => format!("{whole} {unit}"),
        None if number < 9.95 => format!("{short} {unit}"),
        None => format!("{number:.0} {unit}"),
    }
}

/// A moment that has passed, such as `today 14:02`.
pub fn when(moment: SystemTime) -> String {
    let zone = TimeZone::system();
    let at = |time: SystemTime| {
        Timestamp::try_from(time).map(|time| time.to_zoned_datetime(zone.clone()))
    };
    match (at(moment), at(SystemTime::now())) {
        (Ok(then), Ok(now)) => relative(&then, &now),
        _ => "at an unknown time".to_owned(),
    }
}

fn relative(then: &ZonedDateTime, now: &ZonedDateTime) -> String {
    let day = if then.date() == now.date() {
        "today".to_owned()
    } else if now
        .date()
        .yesterday()
        .is_ok_and(|yesterday| then.date() == yesterday)
    {
        "yesterday".to_owned()
    } else if then.year() == now.year() {
        then.strftime("%-d %B").to_string()
    } else {
        then.strftime("%-d %B %Y").to_string()
    };
    format!("{day} {}", then.strftime("%H:%M"))
}

/// Text that may contain something from a project, line by line.
pub fn plain(text: &impl Display) -> String {
    let text = text.to_string();
    let lines: Vec<String> = text.lines().map(visible).collect();
    lines.join("\n")
}

pub fn problems(problems: &[Problem]) {
    for problem in problems {
        eprintln!("{}", plain(problem));
    }
    eprintln!("\n{}", count(problems.len(), "problem"));
}

/// A command to type, for the same project as now.
pub fn command(words: &str, folder: &Path) -> String {
    if folder == Path::new(".") {
        return format!("cakrawala {words}");
    }
    let folder = folder.display().to_string();
    let is_simple = |c: char| c.is_alphanumeric() || "_-./\\:~".contains(c);
    let folder = match folder.chars().all(is_simple) {
        true => folder,
        false if cfg!(windows) => format!("\"{folder}\""),
        false => format!("'{}'", folder.replace('\'', r"'\''")),
    };
    format!("cakrawala {words} {folder}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_command_can_be_typed_as_shown() {
        for (folder, expected) in [
            (".", "cakrawala log x"),
            ("../a-b/c_1.2", "cakrawala log x ../a-b/c_1.2"),
            ("My Project", "cakrawala log x 'My Project'"),
            ("it's", r"cakrawala log x 'it'\''s'"),
            ("$HOME", "cakrawala log x '$HOME'"),
        ] {
            assert_eq!(command("log x", Path::new(folder)), expected);
        }
    }

    #[test]
    fn sizes_have_two_or_three_digits() {
        for (bytes, expected) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1 kB"),
            (1249, "1.2 kB"),
            (15_400, "15 kB"),
            (999_700, "1 MB"),
            (310_000_000, "310 MB"),
            (1_200_000_000, "1.2 GB"),
        ] {
            assert_eq!(size(bytes), expected);
        }
    }

    #[test]
    fn moments_are_named_after_their_day() {
        let at = |text: &str| -> ZonedDateTime {
            format!("{text}[Asia/Jakarta]").parse().expect("time")
        };
        let now = at("2026-12-23T00:30");
        for (then, expected) in [
            ("2026-12-23T00:05", "today 00:05"),
            ("2026-12-22T23:59", "yesterday 23:59"),
            ("2026-03-04T14:02", "4 March 14:02"),
            ("2025-12-23T14:02", "23 December 2025 14:02"),
        ] {
            assert_eq!(relative(&at(then), &now), expected);
        }
    }

    #[test]
    fn times_are_short() {
        for (millis, expected) in [
            (0, "0.0 s"),
            (240, "0.2 s"),
            (59_940, "59.9 s"),
            (59_990, "1 min 0 s"),
            (61_000, "1 min 1 s"),
            (3_600_000, "1 h 0 min"),
            (9_000_000, "2 h 30 min"),
        ] {
            assert_eq!(seconds(Duration::from_millis(millis)), expected);
        }
    }
}
