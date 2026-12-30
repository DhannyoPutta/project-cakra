//! How things look in the terminal.

use std::fmt::Display;
use std::fs::File;
use std::io::{self, BufRead, BufReader, IsTerminal, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::Problem;
use cakrawala_engine::approval::visible;
use cakrawala_engine::progress::{Count, Of};
use cakrawala_engine::project::quoted;
use console::{Style, StyledObject, Term};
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

    /// Something is happening, or would. As a grade: medium.
    pub fn blue<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(75).apply_to(text)
    }

    /// As a grade: heavy.
    pub fn orange<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(173).apply_to(text)
    }

    /// Something went wrong. As a grade: extreme.
    pub fn red<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(203).apply_to(text)
    }

    /// It is done, or there is nothing to do. As a grade: light.
    pub fn green<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(114).apply_to(text)
    }

    /// Notice this: what nobody knows yet, and what did not happen.
    pub fn yellow<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(221).apply_to(text)
    }

    /// The program in a line that starts one.
    pub fn teal<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(73).bold().apply_to(text)
    }

    /// An option in such a line.
    pub fn purple<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(140).apply_to(text)
    }

    pub fn bold<T>(self, text: T) -> StyledObject<T> {
        self.style().bold().apply_to(text)
    }

    /// How many characters fit in a line.
    pub fn width(self) -> usize {
        if IS_ENDLESS.load(Ordering::Relaxed) {
            return usize::MAX;
        }
        let term = match self {
            Self::Output => Term::stdout(),
            Self::Errors => Term::stderr(),
        };
        // Some terminals say that they have no width at all.
        let width = term.size_checked().map(|(_, columns)| usize::from(columns));
        width.filter(|width| *width > 0).unwrap_or(100)
    }

    pub fn has_colours(self) -> bool {
        match self {
            Self::Output => console::colors_enabled(),
            Self::Errors => console::colors_enabled_stderr(),
        }
    }

    /// A rectangular label. Without colours, it gets brackets.
    pub fn tag(self, text: &str, colour: fn(Self, String) -> StyledObject<String>) -> String {
        match self.has_colours() {
            true => colour(self, format!(" {text} "))
                .on_color256(237)
                .to_string(),
            false => format!("[{text}]"),
        }
    }

    /// A bar that is full up to this part, from 0 to 1. Without colours, the rest
    /// of it is thin.
    pub fn bar(self, part: f64, colour: fn(Self, String) -> StyledObject<String>) -> String {
        let halves = (part.clamp(0.0, 1.0) * (BAR * 2) as f64).round() as usize;
        let full = "━".repeat(halves / 2) + if halves % 2 == 1 { "╸" } else { "" };
        let empty = if self.has_colours() { "━" } else { "─" };
        let empty = empty.repeat(BAR - halves.div_ceil(2));
        let empty = self.style().color256(239).apply_to(empty);
        format!("{}{empty}", colour(self, full))
    }

    /// Less important than the rest.
    pub fn grey<T>(self, text: T) -> StyledObject<T> {
        self.style().color256(245).apply_to(text)
    }
}

/// How wide a bar is.
const BAR: usize = 24;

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
    whole(number)
}

/// With a comma after every three digits.
fn whole(number: f64) -> String {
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

/// How much of something is left: never more than there is, and exact enough to see that
/// something small was taken.
pub fn left(bytes: u64) -> String {
    let (unit, name) = unit_of(bytes as f64);
    // Rounding up makes 999.9 MB one GB.
    let (unit, name) = match (bytes as f64) < unit {
        true => unit_of(bytes as f64 * 0.999),
        false => (unit, name),
    };
    let count = bytes as f64 / unit;
    let digits = match count {
        _ if unit == 1.0 => 0,
        ..10.0 => 2,
        ..100.0 => 1,
        _ => 0,
    };
    let places = 10_f64.powi(digits);
    let count = (count * places).floor() / places;
    format!("{count} {name}")
}

pub fn size(bytes: f64) -> String {
    let (unit, name) = unit_of(bytes);
    let count = bytes / unit;
    match count < 999.5 {
        true => format!("{} {name}", short(count)),
        false => format!("{} {name}", number(count)),
    }
}

/// How much something needs: never less than it does, or whoever fills a wallet up to that is
/// refused again.
pub fn needed(bytes: u64) -> String {
    let (unit, _) = unit_of(bytes as f64);
    let count = bytes as f64 / unit;
    // As many digits as `short` shows.
    let places = if count < 9.95 { 10.0 } else { 1.0 };
    size((count * places - 1e-9).ceil().max(0.0) / places * unit)
}

/// The unit to write so many bytes in.
fn unit_of(bytes: f64) -> (f64, &'static str) {
    let (mut unit, mut name) = (1.0, "B");
    for larger in ["kB", "MB", "GB", "TB", "PB", "EB"] {
        // Rounded, so that this never says 1000 kB.
        if bytes / unit < 999.5 {
            break;
        }
        unit *= 1000.0;
        name = larger;
    }
    (unit, name)
}

/// Such as ` 19 of 48 GB`, with a bar, the speed and the time that is left.
pub fn progress(count: &Count, to: To) -> String {
    let (done, rest) = counted(count);
    let bar = to.bar(count.done / count.total, To::blue);
    let line = format!("{done:<13}  {bar}  {rest}");
    line.trim_end().to_owned()
}

/// The same without the bar: how much is done, and the speed and the time that is left.
pub fn counted(count: &Count) -> (String, String) {
    let done = match count.of {
        Of::Things => {
            let is_whole = count.done.fract() == 0.0 && count.total.fract() == 0.0;
            match is_whole || count.total >= 99.5 {
                true => amounts(whole(count.done.floor()), &whole(count.total)),
                false => amounts(down(count.done, 1), &short(count.total)),
            }
        }
        Of::Bytes => {
            let (unit, name) = unit_of(count.total);
            let total = short(count.total / unit);
            // The same number of digits all the time, so that nothing moves.
            let digits = usize::from(count.total / unit < 9.95);
            amounts(down(count.done / unit, digits), &total) + " " + name
        }
        Of::Percent => format!("{:>3}%", down(count.done, 0)),
    };
    let speed = count.per_second.and_then(|speed| match count.of {
        Of::Things => Some(times(speed)),
        Of::Bytes => Some(format!("{} per second", size(speed))),
        Of::Percent => None,
    });
    let left = count
        .left
        .map(|left| match left.as_secs_f64().ceil() as u64 {
            0 | 1 => "almost done".to_owned(),
            left => format!("{} left", whole_seconds(left)),
        });
    let rest: Vec<String> = speed.into_iter().chain(left).collect();
    (done, rest.join(", "))
}

/// Rounded down, because `48 of 48` has to mean all of it.
fn down(number: f64, digits: usize) -> String {
    let scale = 10_f64.powi(digits as i32);
    // Otherwise 0.3 becomes 0.2, because it is a tiny bit less than that.
    format!("{:.digits$}", (number * scale + 1e-6).floor() / scale)
}

/// The first number gets as much room as the second one, so that nothing moves.
fn amounts(done: String, total: &str) -> String {
    let width = total.len().max(3);
    format!("{done:>width$} of {total}")
}

/// How often something happens, as a number that is not below 1 if possible.
fn times(per_second: f64) -> String {
    let (speed, unit) = match per_second {
        speed if speed >= 0.95 => (speed, "second"),
        speed if speed * 60.0 >= 0.95 => (speed * 60.0, "minute"),
        speed => (speed * 3600.0, "hour"),
    };
    let speed = match speed < 999.5 {
        true => short(speed),
        false => number(speed),
    };
    format!("{speed} per {unit}")
}

fn whole_seconds(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min {} s", seconds / 60, seconds % 60),
        _ => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

/// One character that turns while something works.
pub fn dots(since: Instant) -> char {
    const DOTS: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
    DOTS[(since.elapsed().as_millis() / 80 % 10) as usize]
}

/// Such as `today 14:02`.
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
    } else if now
        .date()
        .tomorrow()
        .is_ok_and(|tomorrow| then.date() == tomorrow)
    {
        "tomorrow".to_owned()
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

/// Whoever copies code out of a file wants its lines whole.
static IS_ENDLESS: AtomicBool = AtomicBool::new(false);

/// From here on, lines are as long as they are.
pub fn never_break_lines() {
    IS_ENDLESS.store(true, Ordering::Relaxed);
}

/// Prints a text that can be long. Whoever reads it through a pipe can stop at any time.
pub fn say(text: &str) {
    let _ = writeln!(io::stdout(), "{text}");
}

/// For the board, which goes on also if nobody can read this any more. `eprintln!` would panic
/// in the middle of a change.
pub fn warn(text: &str) {
    let _ = writeln!(io::stderr(), "{text}");
}

/// Whether there is a file for one. It can still be wrong or not readable.
pub fn has_project(folder: &Path) -> bool {
    let file = folder.join("cakrawala.toml");
    let is_gone = |error: io::Error| {
        use io::ErrorKind::{NotADirectory, NotFound};
        matches!(error.kind(), NotFound | NotADirectory)
    };
    !std::fs::symlink_metadata(file).is_err_and(is_gone)
}

/// Says it if a folder has no project, and what to do then.
pub fn no_project(folder: &Path) -> bool {
    if has_project(folder) {
        return false;
    }
    if folder == Path::new(".") {
        let words = std::env::args_os().skip(1);
        let words = words.map(|word| quoted(&word.to_string_lossy()));
        let words: Vec<String> = words.filter(|word| word != ".").collect();
        eprintln!(
            "There is no project here, because there is no cakrawala.toml.\n\
             Go to the folder of your project, or name it: cakrawala {} FOLDER",
            visible(&words.join(" "))
        );
    } else {
        eprintln!(
            "There is no project in {}, because there is no cakrawala.toml.\n\
             Look whether the path is right.",
            visible(&folder.display().to_string())
        );
    }
    true
}

/// What is wrong, and then what was probably meant.
pub fn suggesting(wrong: &impl Display, suggestion: Option<String>) -> String {
    let wrong = plain(wrong);
    match suggestion {
        Some(suggestion) => format!("{wrong} {}", To::Errors.yellow(plain(&suggestion))),
        None => wrong,
    }
}

pub fn problems(problems: &[Problem]) {
    for problem in problems {
        let without = Problem {
            meant: None,
            ..problem.clone()
        };
        eprintln!("{}", suggesting(&without, problem.suggestion()));
    }
    eprintln!("\n{}", count(problems.len(), "problem"));
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn progress_is_a_bar_with_words() {
        let line = |of, done, total, per_second, left: Option<f64>| {
            let count = Count {
                done,
                total,
                of,
                per_second,
                left: left.map(Duration::from_secs_f64),
            };
            let line = progress(&count, To::Errors);
            console::strip_ansi_codes(&line).into_owned()
        };
        // The part that is still empty has another colour only.
        let bar = "━".repeat(BAR);
        for (shown, expected) in [
            (
                line(Of::Things, 37.0, 200.0, Some(4.0), Some(40.2)),
                format!(" 37 of 200     {bar}  4 per second, 41 s left"),
            ),
            (
                line(Of::Things, 2.0, 5.0, Some(0.05), Some(60.0)),
                format!("  2 of 5       {bar}  3 per minute, 1 min 0 s left"),
            ),
            (
                line(Of::Things, 1.0, 9000.0, Some(0.001), None),
                format!("    1 of 9,000  {bar}  3.6 per hour"),
            ),
            (
                line(Of::Bytes, 19e9, 48e9, Some(3.2e9), Some(9.0)),
                format!(" 19 of 48 GB   {bar}  3.2 GB per second, 9 s left"),
            ),
            (
                line(Of::Bytes, 1e9, 4e9, None, None),
                format!("1.0 of 4 GB    {bar}"),
            ),
            (
                line(Of::Bytes, 47.6e9, 48e9, None, None),
                format!(" 47 of 48 GB   {bar}"),
            ),
            (
                line(Of::Things, 1.3, 1.4, None, None),
                format!("1.3 of 1.4     {bar}"),
            ),
            (
                line(Of::Things, 1_999_999.0, 2e6, None, None),
                format!("1,999,999 of 2,000,000  {bar}"),
            ),
            (
                line(Of::Percent, 99.9, 100.0, Some(1.0), Some(0.1)),
                format!(" 99%           {bar}  almost done"),
            ),
        ] {
            let shown = shown.replace(['╸', '─'], "━");
            assert_eq!(shown, expected);
        }
    }

    #[test]
    fn a_bar_is_always_as_wide() {
        for part in [-1.0, 0.0, 0.01, 0.49, 0.5, 0.99, 1.0, 2.0, f64::NAN] {
            let bar = To::Errors.bar(part, To::blue);
            assert_eq!(console::measure_text_width(&bar), BAR, "{part}");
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
            assert_eq!(size(bytes as f64), expected);
        }
        // An estimate can be larger than any disk.
        assert_eq!(size(4e19), "40 EB");
        assert_eq!(size(4e24), "4 million EB");
    }

    #[test]
    fn what_is_needed_is_never_rounded_down() {
        for (bytes, expected) in [
            (0, "0 B"),
            (999, "999 B"),
            (1_035_000_000, "1.1 GB"),
            (1_100_000_000, "1.1 GB"),
            (9_910_000_000, "10 GB"),
            (12_100_000, "13 MB"),
            (999_100_000, "1 GB"),
        ] {
            assert_eq!(needed(bytes), expected);
        }
    }

    #[test]
    fn what_is_left_is_rounded_down() {
        for (bytes, expected) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1 kB"),
            (19_999_999_999, "19.9 GB"),
            (20_000_000_000, "20 GB"),
            (5_259_000_000, "5.25 GB"),
            (999_999_999, "999 MB"),
            (123_900_000, "123 MB"),
        ] {
            assert_eq!(left(bytes), expected);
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
