//! How things look in the terminal.

use std::fmt::Display;
use std::fs::File;
use std::io::{self, BufRead, BufReader, IsTerminal, Read, Write};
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

    /// What matters most.
    pub fn bold<T>(self, text: T) -> StyledObject<T> {
        self.style().bold().apply_to(text)
    }

    /// A rectangular label. Without colours, it gets brackets.
    pub fn tag(self, text: &str) -> String {
        let coloured = match self {
            Self::Output => console::colors_enabled(),
            Self::Errors => console::colors_enabled_stderr(),
        };
        if !coloured {
            return format!("[{text}]");
        }
        let style = self.style().color256(255).on_color256(237);
        style.apply_to(format!(" {text} ")).to_string()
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

/// A number for people, such as `30,000` or `6 billion`.
pub fn number(number: f64) -> String {
    let words = [(1e12, "trillion"), (1e9, "billion"), (1e6, "million")];
    if number >= 999.5e12 {
        return format!("{number:.0e}").replace('e', " × 10^");
    }
    for (unit, word) in words {
        // Rounded, so that this never says 1000 million.
        if number >= unit * 0.9995 {
            return format!("{} {word}", short(number / unit));
        }
    }
    let digits = format!("{number:.0}");
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// With one digit after the point, if that says anything.
pub fn short(number: f64) -> String {
    let short = format!("{number:.1}");
    match short.strip_suffix(".0") {
        Some(whole) => whole.to_owned(),
        None if number < 9.95 => short,
        None => format!("{number:.0}"),
    }
}

pub fn size(bytes: u64) -> String {
    let mut number = bytes as f64;
    let mut unit = "B";
    for larger in ["kB", "MB", "GB", "TB", "PB", "EB"] {
        // Rounded, so that this never says 1000 kB.
        if number < 999.5 {
            break;
        }
        number /= 1000.0;
        unit = larger;
    }
    format!("{} {unit}", short(number))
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

/// What a program printed, or a result. Only its colours reach the terminal.
pub fn harmless(text: &str) -> String {
    let mut shown = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(length) = colour(rest) {
            shown.push_str(&rest[..length]);
            rest = &rest[length..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
        match c {
            // The end of a line on Windows, or the next state of a progress bar.
            '\r' if rest.starts_with('\n') => {}
            '\r' => shown.push('\n'),
            c if c.is_control() && !matches!(c, '\n' | '\t') => shown.extend(c.escape_unicode()),
            c => shown.push(c),
        }
    }
    shown
}

/// The length of the colour code at the start of `text`, such as `ESC[31m`.
fn colour(text: &str) -> Option<usize> {
    let inside = text.strip_prefix("\u{1b}[")?;
    let end = inside.find(|c: char| !c.is_ascii_digit() && c != ';')?;
    inside[end..].starts_with('m').then_some(end + 3)
}

/// Prints a text file. A terminal would obey what is in it, so there only the
/// harmless parts arrive. Returns false if it is not text.
pub fn print(file: &mut File) -> io::Result<bool> {
    let mut output = io::stdout().lock();
    if !output.is_terminal() {
        io::copy(file, &mut output)?;
        output.flush()?;
        return Ok(true);
    }
    let mut start = Vec::new();
    (&mut *file).take(8192).read_to_end(&mut start)?;
    // A character that is cut off at the end is fine.
    let is_text = |start: &[u8]| {
        std::str::from_utf8(start).map_or_else(|error| error.error_len().is_none(), |_| true)
    };
    if start.contains(&0) || !is_text(&start) {
        return Ok(false);
    }
    let mut all = BufReader::new(start.chain(file));
    let mut line = Vec::new();
    let mut coloured = false;
    while all.read_until(b'\n', &mut line)? > 0 {
        let text = harmless(&String::from_utf8_lossy(&line));
        coloured |= text.contains('\u{1b}');
        output.write_all(text.as_bytes())?;
        line.clear();
    }
    if coloured {
        // A colour that was never switched off would go on.
        output.write_all(b"\x1b[0m")?;
    }
    output.flush()?;
    Ok(true)
}

/// A result that is one line of text, as it goes to standard output. A terminal
/// gets only the harmless parts.
pub fn value(text: &str) -> String {
    value_for(text, io::stdout().is_terminal())
}

fn value_for(text: &str, is_terminal: bool) -> String {
    if !is_terminal {
        return text.to_owned();
    }
    let shown = harmless(text);
    match shown.contains('\u{1b}') {
        true => shown + "\u{1b}[0m",
        false => shown,
    }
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
    fn printed_text_keeps_its_colours_and_nothing_else() {
        for (text, expected) in [
            ("a\tb\n", "a\tb\n"),
            ("caf\u{e9}\r\n", "caf\u{e9}\n"),
            ("\u{1b}[31mred\u{1b}[0m", "\u{1b}[31mred\u{1b}[0m"),
            ("1%\r2%", "1%\n2%"),
            ("\u{1b}[2J", "\\u{1b}[2J"),
            ("\u{1b}]52;c;eA==\u{7}", "\\u{1b}]52;c;eA==\\u{7}"),
            ("\u{1b}", "\\u{1b}"),
        ] {
            assert_eq!(harmless(text), expected, "{text:?}");
        }
    }

    #[test]
    fn a_value_is_harmless_in_a_terminal_and_exact_in_a_pipe() {
        for (text, shown) in [
            ("hi", "hi"),
            ("\u{1b}[31mred", "\u{1b}[31mred\u{1b}[0m"),
            ("\u{1b}]0;title\u{7}", "\\u{1b}]0;title\\u{7}"),
        ] {
            assert_eq!(value_for(text, true), shown);
            assert_eq!(value_for(text, false), text);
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
    fn large_numbers_are_words() {
        for (value, expected) in [
            (0.0, "0"),
            (999.0, "999"),
            (30_000.0, "30,000"),
            (999_400.0, "999,400"),
            (999_999.0, "1 million"),
            (1_234_567.0, "1.2 million"),
            (48e9, "48 billion"),
            (3e13, "30 trillion"),
            (2e17, "2 × 10^17"),
        ] {
            assert_eq!(number(value), expected);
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
