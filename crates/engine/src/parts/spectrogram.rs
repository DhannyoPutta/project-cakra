//! Which pitches are in a sound or another signal, and when.

use std::f64::consts::PI;

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Kind, Mark, Said};
use super::finding::Field;
use super::reading::{Reading, counted, plain};
use super::rows::{Rows, Scale, Wanted, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::duck::table::{Column, too_large};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "spectrogram",
    title: "Spectrogram",
    group: Group::Time,
    about: "Which pitches are in a sound or another signal, and when: time from left to right, \
            pitch from low to high, and a stronger colour is louder. It takes the signal itself, \
            one row for each measurement, all the same time apart. The highest pitch it can show \
            is half as many as there are measurements in a second. In a table with days it finds \
            what comes back every few days.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column with the time. If it is called `second` or `ms`, or has times, pitches are \
             in hertz",
        ),
        Setting::needed("of", Takes::Numbers, "the column with what was measured"),
    ],
    example: r#"show = { part = "spectrogram", from = "sound", across = "second", of = "level" }"#,
    looks: &[&["names", "across", "format", "legend", "height"]],
    clash: NO_CLASH,
    count,
};

/// More of them would need a lot of memory.
const MOST: u64 = 5_000_000;
const LEAST: usize = 32;
/// The page has no room for more.
const MOST_COLUMNS: usize = 240;
const MOST_ROWS: usize = 129;
/// So many measurements at most are looked at together. More would find pitches that are closer to
/// each other, but not when they were there.
const LONGEST: usize = 2048;
/// Between these many decibels, one still sees something of the quiet ones.
const DECIBELS: (f64, f64) = (20.0, 80.0);

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let wanted = Wanted {
        across: Some("across"),
        of: Some("of"),
        scale: Scale::TimeAndNumbers,
        ..Wanted::NONE
    };
    let mut own = parts(reading, wanted)?;
    if matches!(own.place.1.kind, Kind::Time { is_day: false }) {
        own.place.0 = fine(reading.column("across")?);
    }
    let rows = Rows::new(reading, own)?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let table = visible(&reading.table().called);
    let across = &reading.column("across")?.name;
    let of = &reading.column("of")?.name;
    let unit = Unit::of(across, &rows.across.kind).ok_or_else(|| {
        Failure::new(format!(
            "`{}` in `{table}` has no times or numbers",
            visible(across)
        ))
    })?;
    let sql = format!("SELECT p, n FROM ({}) ORDER BY p", rows.placed());
    if reading.count(&sql)? > MOST {
        return Err(too_large(&reading.table().called));
    }
    let all: Vec<(f64, Option<f64>)> = reading.all(&sql, |row| Ok((row.get(0)?, row.get(1)?)))?;
    let (places, levels): (Vec<f64>, Vec<Option<f64>>) = all.into_iter().unzip();
    if let Some(i) = levels.iter().position(Option::is_none) {
        return Err(Failure::new(format!(
            "`{}` in `{table}` is empty at {}, and each one is needed for this. Add a step that \
             fills it, such as with 0",
            visible(of),
            words_of(places[i], &rows.across.kind)
        )));
    }
    let levels: Vec<f64> = levels.into_iter().flatten().collect();
    if levels.len() < LEAST {
        return Err(Failure::new(format!(
            "`{table}` has {}, and this needs at least {LEAST}",
            counted(levels.len() as u64, "row", "rows")
        )));
    }
    let step = step(&places).map_err(|(one, other)| {
        let is_twice = one == other;
        let [one, other] = [one, other].map(|place| words_of(place, &rows.across.kind));
        let how = match one == other {
            _ if is_twice => format!("has {one} twice"),
            // Less than a minute from each other.
            true => format!("is not evenly apart, such as at {one}"),
            false => format!("is not evenly apart, such as from {one} to {other}"),
        };
        Failure::new(format!(
            "`{}` in `{table}` {how}, and this needs the same time between all rows. Add a step \
             that makes it so",
            visible(across)
        ))
    })?;
    let Some(found) = pitches(&levels) else {
        return Ok(Figure::nothing(format!(
            "`{}` is always the same, so there is no pitch in it.",
            visible(of)
        )));
    };

    let apart = 1.0 / (step * unit.seconds * found.together as f64);
    let from = places[0] + (found.begin - found.apart / 2.0) * step;
    let wide = found.apart * step;
    // The best places to say something about are not at the very ends.
    let mut now = Vec::new();
    for at in [found.columns.len() / 3, found.columns.len() * 11 / 12] {
        let pitch = rounded(found.loudest(at) as f64 * apart, apart);
        let time = rounded(from + (at as f64 + 0.5) * wide, 10.0 * wide);
        let name = if now.is_empty() {
            "Loudest pitch"
        } else {
            "and"
        };
        now.push(Said::number(name, pitch));
        now.push(Said {
            name: "at".to_owned(),
            value: rows.across.at(time),
        });
    }
    let (quieter, high, quietest) = found.quieter();
    Ok(Figure {
        about: format!("how loud each pitch of {of} is, in {}", unit.name),
        left_out: rows.left_out(),
        now,
        body: Body::Chart(Chart {
            marks: vec![Mark::Field(Field {
                from,
                wide,
                columns: found.columns.len(),
                low: -apart / 2.0,
                high: high as f64 * apart,
                rows: quieter.len() / found.columns.len(),
                quieter,
                quietest,
                unit: unit.name.clone(),
            })],
            ..Chart::new(
                rows.across,
                Axis::number(Some(0.0), Some((found.together / 2) as f64 * apart)),
                Vec::new(),
            )
        }),
    })
}

/// Where a time stands, in milliseconds as everywhere, but with the parts of one. In a sound, there
/// are many measurements in each.
fn fine(column: &Column) -> String {
    let (sql, (_, is_there)) = (column.sql(), column.place());
    let place = match column.kind == "TIMESTAMP_NS" {
        true => format!("epoch_ns({sql}) / 1e6"),
        false => format!("epoch_us({sql}) / 1e3"),
    };
    format!("CASE WHEN {is_there} THEN {place} END")
}

/// What pitches are counted in.
struct Unit {
    name: String,
    /// How many seconds one step on the axis is, or 1 if nobody knows.
    seconds: f64,
}

impl Unit {
    fn of(across: &str, kind: &Kind) -> Option<Self> {
        let hertz = |seconds: f64| {
            Some(Self {
                name: "hertz".to_owned(),
                seconds,
            })
        };
        match kind {
            Kind::Words { .. } => None,
            Kind::Time { is_day: false } => hertz(0.001),
            Kind::Time { is_day: true } => Some(Self {
                name: "times for each day".to_owned(),
                seconds: 1.0 / super::rows::DAY,
            }),
            Kind::Number { .. } => {
                let name = across.to_lowercase();
                let last = name.rsplit(|one: char| !one.is_alphanumeric()).next();
                match last.unwrap_or("") {
                    "s" | "sec" | "secs" | "second" | "seconds" => hertz(1.0),
                    "ms" | "millisecond" | "milliseconds" => hertz(0.001),
                    _ => Some(Self {
                        name: format!("times for each 1 {across}"),
                        seconds: 1.0,
                    }),
                }
            }
        }
    }
}

/// How far it is from one row to the next, or two that are too near or too far from each other.
fn step(places: &[f64]) -> Result<f64, (f64, f64)> {
    let first = places[0];
    let last = places[places.len() - 1];
    let step = (last - first) / (places.len() - 1) as f64;
    let is_far = |i: usize| (places[i] - (first + i as f64 * step)).abs() > 0.3 * step;
    for (i, both) in places.windows(2).enumerate() {
        let gap = (both[1] - both[0]) / step;
        // The last digits of a time are often cut off.
        if !(0.5..=1.5).contains(&gap) || (is_far(i) && !(0.95..=1.05).contains(&gap)) {
            return Err((both[0], both[1]));
        }
    }
    Ok(step)
}

/// How strong each pitch is in short parts of a signal, one after the other.
struct Pitches {
    /// How many measurements each part has.
    together: usize,
    /// Where the middle of the first column is, and how far it is to the next one, in measurements.
    begin: f64,
    apart: f64,
    columns: Vec<Vec<f64>>,
}

/// The same as `scipy.signal.spectrogram` with a Hann window and without the average of each part.
/// Of a long signal, several parts beside each other are one column with their average. Nothing if
/// there is no pitch at all.
fn pitches(levels: &[f64]) -> Option<Pitches> {
    let count = levels.len();
    let two = |most: usize| 1_usize << most.max(1).ilog2();
    let together = two(count / 180)
        .max(two(count / 8).clamp(LEAST / 2, 256))
        .min(LONGEST);
    let step = (count - together).div_ceil(MOST_COLUMNS - 1);
    let step = step.clamp(1, together / 2);
    let parts = (count - together) / step + 1;
    let each = parts.div_ceil(MOST_COLUMNS);
    // The square of a very large number is too large, and only how they compare matters.
    let size = levels.iter().fold(0.0_f64, |size, one| size.max(one.abs()));
    if size == 0.0 {
        return None;
    }
    let window: Vec<f64> = (0..together)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / together as f64).cos())
        .collect();
    let turns: Vec<(f64, f64)> = (0..together / 2)
        .map(|i| (-2.0 * PI * i as f64 / together as f64).sin_cos())
        .map(|(sin, cos)| (cos, sin))
        .collect();
    let columns = (0..parts).step_by(each).map(|first| {
        let own = first..(first + each).min(parts);
        let many = own.len() as f64;
        let mut column = vec![0.0; together / 2 + 1];
        for part in own {
            let levels = &levels[part * step..part * step + together];
            let average = levels.iter().map(|one| one / size).sum::<f64>() / together as f64;
            let numbers = levels.iter().zip(&window);
            let mut numbers: Vec<(f64, f64)> = numbers
                .map(|(level, window)| ((level / size - average) * window, 0.0))
                .collect();
            transform(&mut numbers, &turns);
            for (i, sum) in column.iter_mut().enumerate() {
                let (real, other) = numbers[i];
                // Each pitch is there twice, but not the lowest and the highest one.
                let twice = if i == 0 || i == together / 2 {
                    1.0
                } else {
                    2.0
                };
                *sum += twice * (real * real + other * other) / many;
            }
        }
        column
    });
    let columns: Vec<Vec<f64>> = columns.collect();
    // What only comes from the last digits is no pitch.
    let is_there = columns.iter().flatten().any(|power| *power > 1e-24);
    is_there.then_some(Pitches {
        together,
        begin: (together + (each - 1) * step) as f64 / 2.0,
        apart: (each * step) as f64,
        columns,
    })
}

impl Pitches {
    fn loudest(&self, column: usize) -> usize {
        let all = self.columns[column].iter().enumerate();
        all.max_by(|one, other| one.1.total_cmp(other.1))
            .map_or(0, |(i, _)| i)
    }

    /// How many decibels each cell is under the loudest one, how many pitches each row has, and
    /// from where on all have the weakest colour. Of several pitches in a row the loudest one
    /// counts, so that a thin line stays.
    fn quieter(&self) -> (Vec<u8>, usize, u8) {
        let each = self.columns[0].len().div_ceil(MOST_ROWS);
        let cells = self.columns.iter().flat_map(|column| column.chunks(each));
        let cells: Vec<f64> = cells
            .map(|own| own.iter().copied().fold(0.0, f64::max))
            .collect();
        let most = cells.iter().copied().fold(0.0, f64::max);
        let mut quieter: Vec<f64> = cells
            .iter()
            .map(|power| (10.0 * (most / power).log10()).min(255.0))
            .collect();
        let mut sorted = quieter.clone();
        sorted.sort_by(f64::total_cmp);
        let half = sorted[sorted.len() / 2];
        let quietest = half.clamp(DECIBELS.0, DECIBELS.1).ceil();
        for one in &mut quieter {
            *one = one.min(quietest).round();
        }
        let quieter = quieter.into_iter().map(|one| one as u8).collect();
        (quieter, each, quietest as u8)
    }
}

/// The fast Fourier transform: how much of each pitch is in these numbers. Their count is a power
/// of two, and `turns` are the steps around a circle.
fn transform(numbers: &mut [(f64, f64)], turns: &[(f64, f64)]) {
    let count = numbers.len();
    let digits = count.ilog2();
    for i in 0..count {
        let other = i.reverse_bits() >> (usize::BITS - digits);
        if i < other {
            numbers.swap(i, other);
        }
    }
    let mut half = 1;
    while half < count {
        for block in numbers.chunks_mut(2 * half) {
            let (one, other) = block.split_at_mut(half);
            for (i, (a, b)) in one.iter_mut().zip(other).enumerate() {
                let (cos, sin) = turns[i * (count / 2 / half)];
                let turned = (b.0 * cos - b.1 * sin, b.0 * sin + b.1 * cos);
                *b = (a.0 - turned.0, a.1 - turned.1);
                *a = (a.0 + turned.0, a.1 + turned.1);
            }
        }
        half *= 2;
    }
}

/// Without digits that say nothing where one step is this wide.
fn rounded(value: f64, step: f64) -> f64 {
    let digits = (1.0 - step.log10().floor()).clamp(0.0, 15.0) as i32;
    let times = 10.0_f64.powi(digits);
    let rounded = (value * times).round() / times;
    if rounded.is_finite() { rounded } else { value }
}

fn words_of(place: f64, kind: &Kind) -> String {
    match kind {
        Kind::Time { is_day } => super::seasonal_decomposition::time_in_words(place, *is_day),
        _ => plain(place),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};

    const SHOW: &str = "spectrogram, across = \"second\", of = \"level\"";

    fn field(figure: &Figure) -> &Field {
        match &chart(figure).marks[0] {
            Mark::Field(field) => field,
            other => panic!("{other:?}"),
        }
    }

    /// A tone of so many hertz, with so many measurements in a second.
    fn tone(hertz: f64, rate: u32, count: u32) -> String {
        format!(
            "SELECT i / {rate} AS second, sin(2 * pi() * {hertz} * i / {rate}) AS level
             FROM range({count}) AS r(i)"
        )
    }

    #[test]
    fn it_is_as_loud_as_in_scipy() {
        let (sql, says) = expected("spectrogram");
        let got = figure(&sql, SHOW).expect("a signal");
        let field = field(&got);
        let (pitch, middle) = (numbers(&says["pitch"]), numbers(&says["middle"]));
        assert_eq!((field.rows, field.columns), (pitch.len(), middle.len()));
        assert!(close(field.from + field.wide / 2.0, middle[0]));
        assert!(close(field.wide, middle[1] - middle[0]));
        assert!(close(field.low + field.high / 2.0, pitch[0]));
        assert!(close(field.high, pitch[1]));
        for (row, theirs) in says["quieter"].as_array().expect("rows").iter().enumerate() {
            for (column, theirs) in numbers(theirs).iter().enumerate() {
                let ours = f64::from(field.quieter[20 * column * field.rows + row]);
                let theirs = theirs.min(f64::from(field.quietest));
                assert!(
                    (ours - theirs).abs() <= 0.501,
                    "{row} {column}: {ours} {theirs}"
                );
            }
        }
    }

    #[test]
    fn a_tone_is_found_where_it_is() {
        let got = figure(&tone(500.0, 4000, 48_000), SHOW).expect("a tone");
        assert_eq!(field(&got).unit, "hertz");
        assert_eq!(got.now[0], Said::number("Loudest pitch", 500.0));
        assert_eq!(got.about, "how loud each pitch of level is, in hertz");
        assert!(field(&got).columns <= 240 && field(&got).rows <= 129);
        // Of a long signal, a tone keeps its place too.
        let long = figure(&tone(1000.0, 8000, 1_000_000), SHOW).expect("a long tone");
        assert!(field(&long).columns <= 240 && field(&long).rows <= 129);
        assert_eq!(long.now[0], Said::number("Loudest pitch", 1000.0));
        // Without a unit that one knows, it is said in the words of the project.
        let day = tone(0.25, 1, 400).replace("second", "day");
        let day = figure(&day, "spectrogram, across = \"day\", of = \"level\"").expect("days");
        assert_eq!(field(&day).unit, "times for each 1 day");
        assert_eq!(day.now[0], Said::number("Loudest pitch", 0.25));
        // Real times are in seconds, however they are stored.
        let times = "SELECT TIMESTAMP '2026-01-01' + to_milliseconds(i * 10) AS second,
                     sin(2 * pi() * 12.5 * i / 100) AS level FROM range(2000) AS r(i)";
        let times = figure(times, SHOW).expect("times");
        assert_eq!(times.now[0], Said::number("Loudest pitch", 12.5));
        let large = tone(500.0, 4000, 4000).replace("sin(", "1e308 * sin(");
        assert_eq!(
            figure(&large, SHOW).expect("large").now[0],
            Said::number("Loudest pitch", 500.0)
        );
    }

    #[test]
    fn a_gap_is_named() {
        let gap = format!("{} WHERE i <> 100", tone(5.0, 100, 1000));
        assert_eq!(
            figure(&gap, SHOW).expect_err("a gap"),
            "`second` in `t` is not evenly apart, such as from 0.99 to 1.01, and this needs the \
             same time between all rows. Add a step that makes it so"
        );
        let twice = format!("{0} UNION ALL {0}", tone(5.0, 100, 1000));
        assert!(
            figure(&twice, SHOW)
                .expect_err("twice")
                .contains("has 0 twice")
        );
        let empty = tone(5.0, 100, 1000).replace(
            "SELECT",
            "SELECT * REPLACE (CASE WHEN second <> 2 THEN level END AS level) FROM (SELECT",
        ) + ")";
        assert_eq!(
            figure(&empty, SHOW).expect_err("empty"),
            "`level` in `t` is empty at 2, and each one is needed for this. Add a step that fills \
             it, such as with 0"
        );
        let words = figure(
            "SELECT 'a' || i AS second, i AS level FROM range(99) AS r(i)",
            SHOW,
        );
        assert_eq!(
            words.expect_err("words"),
            "`second` in `t` has no times or numbers"
        );
        // Times that were rounded are evenly apart too.
        let rounded = tone(5.0, 44_100, 5000).replace("i / 44100 AS", "round(i / 44100, 6) AS");
        assert!(figure(&rounded, SHOW).is_ok());
    }

    #[test]
    fn without_a_signal_there_is_nothing_to_see() {
        let none = figure("SELECT 1 AS second, NULL::DOUBLE AS level", SHOW).expect("nothing");
        assert_eq!(why_nothing(&none), NOTHING);
        let short = figure(&tone(5.0, 100, 20), SHOW);
        assert_eq!(
            short.expect_err("short"),
            "`t` has 20 rows, and this needs at least 32"
        );
        let quiet = "SELECT i AS second, 3 AS level FROM range(99) AS r(i)";
        let quiet = figure(quiet, SHOW).expect("nothing");
        assert_eq!(
            why_nothing(&quiet),
            "`level` is always the same, so there is no pitch in it."
        );
    }

    #[test]
    fn times_can_be_shorter_than_a_millisecond_apart() {
        for (time, rate) in [
            ("TIMESTAMP '2026-01-01' + to_microseconds(i * 125)", 8000.0),
            (
                "(TIMESTAMP '2026-01-01' + to_microseconds(i * 125))::TIMESTAMPTZ",
                8000.0,
            ),
            (
                "make_timestamp_ns(1767225600000000000 + i * 31250)",
                32_000.0,
            ),
        ] {
            let sql = format!(
                "SELECT {time} AS second, sin(2 * pi() * 1000 * i / {rate}) AS level
                 FROM range(4000) AS r(i)"
            );
            let got = figure(&sql, SHOW).expect(time);
            assert_eq!(field(&got).unit, "hertz");
            assert_eq!(got.now[0], Said::number("Loudest pitch", 1000.0), "{time}");
        }
        // Two times that differ, though both are in the same minute.
        let gap = "SELECT TIMESTAMP '2026-01-01' + to_microseconds(i * 125) AS second, i AS level
                   FROM range(4000) AS r(i) WHERE i <> 100";
        let why = figure(gap, SHOW).expect_err("a gap");
        assert!(
            why.starts_with(
                "`second` in `t` is not evenly apart, such as at 1 January 2026, 00:00:00.012, and"
            ),
            "{why}"
        );
    }
}
