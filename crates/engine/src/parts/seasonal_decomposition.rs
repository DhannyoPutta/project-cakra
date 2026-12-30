//! A row of numbers over time, split in three: where it goes, what comes back, and what is left.
//!
//! It is the classical way, the same as `seasonal_decompose` of statsmodels: the trend is the
//! average of a whole period around each place, with half of both ends if the period is even. What
//! comes back is the average of the rest at each place of a period, less the average of all of
//! these, so that it adds up to nothing.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Colour, Figure, Kind, Line, Mark, Said, Series, Val};
use super::reading::{Reading, plain};
use super::rows::{DAY, Rows, Scale, TAKE_IF_MANY, Wanted, described, number_of, rows};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::duck::table::too_large;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "seasonal_decomposition",
    title: "Seasonal decomposition",
    group: Group::Time,
    about: "Numbers over time, split in three: the trend, what comes back in each period, and what \
            is left. All have one scale, so their sizes compare. Take it to see whether something \
            grows apart from its usual weeks or years, and which days are unusual. The trend is the \
            average of a whole period around each place.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column with the days, times or numbers, evenly apart and none missing",
        ),
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::needed(
            "period",
            Takes::Whole {
                from: 2,
                to: 10_000,
            },
            "after how many rows it begins again: 7 for days that repeat each week, 12 for months \
             that repeat each year",
        ),
        TAKE_IF_MANY,
    ],
    example: r#"show = { part = "seasonal_decomposition", from = "daily", across = "day", of = "cups", period = 7 }"#,
    looks: &[&[
        "colours", "names", "across", "format", "grid", "height", "thick", "opacity",
    ]],
    clash: NO_CLASH,
    count,
};

/// More of them would need a lot of memory.
const MOST: u64 = 1_000_000;
/// Of a longer row, the lowest, the highest and the most unusual place of each part are shown.
const PARTS: usize = 300;
/// So many times as far as the middle half goes, something is unusual.
const FAR: f64 = 3.0;

const HOUR: f64 = DAY / 24.0;
const MINUTE: f64 = HOUR / 60.0;
const SECOND: f64 = 1000.0;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(
        reading,
        Wanted {
            across: Some("across"),
            of: Some("of"),
            scale: Scale::TimeAndNumbers,
            ..Wanted::NONE
        },
    )?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let table = visible(&reading.table().called);
    let across = visible(&reading.column("across")?.name);
    if matches!(rows.across.kind, Kind::Words { .. }) {
        return Err(Failure::new(format!(
            "`{across}` in `{table}` has no days, times or numbers"
        )));
    }
    let take = reading.show.text("take");
    if take.is_none() {
        rows.refuse_twice(reading, "across")?;
    }
    let period = reading.whole("period").unwrap_or(2) as usize;
    let (places, values) = values(reading, &rows, take.unwrap_or("sum"))?;
    let every = every(&places, &rows.across.kind).map_err(|why| {
        Failure::new(match why {
            Uneven::Missing(at) => format!(
                "`{across}` in `{table}` has no row for {at}, and each one is needed for this. Add \
                 a step that puts it in, such as with 0"
            ),
            Uneven::Apart(one, other) => format!(
                "`{across}` in `{table}` is not evenly apart, such as from {one} to {other}. Add a \
                 step that makes it so, such as with one row for each day"
            ),
        })
    })?;
    if places.len() < 2 * period {
        return Err(Failure::new(format!(
            "`{table}` has {} places from left to right, and a `period` of {period} needs at \
             least {}, so that something can come back",
            places.len(),
            2 * period
        )));
    }

    let three = split(&values, period);
    let all = [&three.trend, &three.season, &three.left];
    if !all.into_iter().flatten().all(|one| one.is_finite()) {
        return Ok(Figure::nothing("The numbers are too large to split them."));
    }
    let far = unusual(&three.left, &values);
    let half = period / 2;
    let shown = shown(&values, &three.left);
    let what = described(Some(&reading.column("of")?.name), take);
    let mut left_out = rows.left_out();
    if shown.len() < places.len() {
        left_out.push(format!(
            "{} of {} shown",
            shown.len(),
            super::reading::counted(places.len() as u64, "place", "places")
        ));
    }
    // It is the average of a whole period, and there is none around these.
    left_out.push(format!("no trend for the first and the last {half}"));
    // Those at the ends have only what was measured and what comes back.
    let inside = |i: usize, all: &[f64]| i.checked_sub(half).and_then(|i| all.get(i)).copied();
    let line = |series: usize, of: &dyn Fn(usize) -> Option<f64>| {
        let points = shown.iter().map(|&i| (places[i], of(i)));
        Mark::Line(Line {
            series,
            points: points.collect(),
            ..Line::default()
        })
    };
    let bars = |series: usize, wants_far: bool| {
        let own = shown.iter().filter_map(|&i| {
            let left = inside(i, &three.left)?;
            (far(left) == wants_far).then_some((places[i], Some(left)))
        });
        Mark::Bars {
            series,
            points: own.collect(),
            rows: Vec::new(),
        }
    };
    let mut marks = vec![
        line(0, &|i| Some(values[i])),
        line(1, &|i| inside(i, &three.trend)),
        line(2, &|i| Some(three.season[i % period])),
        bars(3, false),
    ];
    if three.left.iter().any(|left| far(*left)) {
        marks.push(bars(4, true));
    }
    let mut highest = 0;
    for (i, one) in three.season.iter().enumerate() {
        if *one > three.season[highest] {
            highest = i;
        }
    }
    let when = every.place(places[highest], period);
    let when = when.map_or_else(
        || "Highest each time".to_owned(),
        |at| format!("Highest {at}"),
    );
    let ends = (three.trend[0], three.trend[three.trend.len() - 1]);
    Ok(Figure {
        about: format!("{what}, split in three, all at one scale"),
        left_out,
        now: vec![
            Said {
                name: "Trend".to_owned(),
                value: Val::Range {
                    from: ends.0,
                    to: ends.1,
                },
            },
            Said::number(&when, three.season[highest]),
        ],
        body: Body::Chart(Chart {
            is_below: true,
            marks,
            ..Chart::new(
                rows.across,
                Axis::number(None, None),
                vec![
                    Series::new(what, Colour::Grey),
                    Series::new("Trend", Colour::Blue),
                    Series::new(every.again(period), Colour::Blue),
                    Series::new("What is left", Colour::Grey),
                    Series::new("Unusual", Colour::Orange),
                ],
            )
        }),
    })
}

/// All numbers from left to right. None may be missing.
fn values(reading: &Reading<'_>, rows: &Rows, take: &str) -> Result<(Vec<f64>, Vec<f64>), Failure> {
    let sql = format!(
        "SELECT p, {} FROM ({}) GROUP BY p ORDER BY p",
        number_of(take),
        rows.placed()
    );
    if reading.count(&sql)? > MOST {
        return Err(too_large(&reading.table().called));
    }
    let all: Vec<(f64, Option<f64>)> = reading.all(&sql, |row| Ok((row.get(0)?, row.get(1)?)))?;
    let (places, values): (Vec<f64>, Vec<Option<f64>>) = all.into_iter().unzip();
    if let Some(i) = values.iter().position(Option::is_none) {
        return Err(Failure::new(format!(
            "`{}` in `{}` is empty at {}, and each one is needed for this. Add a step that fills \
             it, such as with 0",
            visible(&reading.column("of")?.name),
            visible(&reading.table().called),
            words_of(places[i], &rows.across.kind)
        )));
    }
    Ok((places, values.into_iter().flatten().collect()))
}

struct Three {
    /// Both begin half a period after the first number.
    trend: Vec<f64>,
    left: Vec<f64>,
    /// For each place of a period.
    season: Vec<f64>,
}

fn split(values: &[f64], period: usize) -> Three {
    let half = period / 2;
    let is_even = period.is_multiple_of(2);
    let inner = |first: usize| match is_even {
        true => values[first + 1..first + period].iter().sum::<f64>(),
        false => values[first..first + period].iter().sum(),
    };
    let mut sum = 0.0;
    let trend = (0..values.len() - 2 * half).map(|first| {
        // Going on from the one before is quick, and now and then all is added up again, so that
        // small mistakes do not grow.
        sum = match first % period {
            0 => inner(first),
            _ if is_even => sum - values[first] + values[first + period - 1],
            _ => sum - values[first - 1] + values[first + period - 1],
        };
        let ends = match is_even {
            true => f64::midpoint(values[first], values[first + period]),
            false => 0.0,
        };
        (sum + ends) / period as f64
    });
    let trend: Vec<f64> = trend.collect();
    let mut season = vec![(0.0, 0_u32); period];
    for (i, trend) in trend.iter().enumerate() {
        let (sum, count) = &mut season[(i + half) % period];
        *sum += values[i + half] - trend;
        *count += 1;
    }
    let mut season: Vec<f64> = season
        .into_iter()
        .map(|(sum, count)| sum / f64::from(count))
        .collect();
    let middle = season.iter().sum::<f64>() / period as f64;
    // What only comes from the last digits of a fraction is nothing.
    let size = values.iter().fold(0.0_f64, |size, one| size.max(one.abs())) * 1e-14 * period as f64;
    let clean = |one: f64| if one.abs() <= size { 0.0 } else { one };
    season
        .iter_mut()
        .for_each(|one| *one = clean(*one - middle));
    let left = trend.iter().enumerate();
    let left = left.map(|(i, trend)| clean(values[i + half] - trend - season[(i + half) % period]));
    Three {
        left: left.collect(),
        trend,
        season,
    }
}

/// What is so far from the others that it stands out, as in a box plot.
fn unusual(left: &[f64], values: &[f64]) -> impl Fn(f64) -> bool + use<> {
    let mut sorted = left.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = |share: f64| {
        let place = share * (sorted.len() - 1) as f64;
        let (low, high) = (
            sorted[place.floor() as usize],
            sorted[place.ceil() as usize],
        );
        low + (high - low) * place.fract()
    };
    let (first, last) = (at(0.25), at(0.75));
    // Where the numbers do exactly the same each time, only the last digits differ.
    let size = values.iter().fold(0.0_f64, |size, one| size.max(one.abs())) * 1e-9;
    let far = FAR * (last - first);
    move |one| one.abs() > size && (one < first - far || one > last + far)
}

fn shown(values: &[f64], left: &[f64]) -> Vec<usize> {
    if values.len() <= 3 * PARTS {
        return (0..values.len()).collect();
    }
    let half = (values.len() - left.len()) / 2;
    let far = |i: usize| i.checked_sub(half).and_then(|i| left.get(i));
    let far = |i: usize| far(i).map_or(0.0, |left| left.abs());
    let mut shown = vec![0, values.len() - 1];
    for part in 0..PARTS {
        let own = values.len() * part / PARTS..values.len() * (part + 1) / PARTS;
        let most = |of: &dyn Fn(usize) -> f64| {
            own.clone()
                .max_by(|one, other| of(*one).total_cmp(&of(*other)))
        };
        shown.extend(most(&|i| values[i]));
        shown.extend(most(&|i| -values[i]));
        shown.extend(most(&far));
    }
    shown.sort_unstable();
    shown.dedup();
    shown
}

/// How far it is from one place to the next.
enum Every {
    Months(i64),
    /// In milliseconds, or in the unit of the numbers.
    Step(f64, bool),
}

enum Uneven {
    Missing(String),
    /// One place and the next one.
    Apart(String, String),
}

fn every(places: &[f64], kind: &Kind) -> Result<Every, Uneven> {
    let is_time = matches!(kind, Kind::Time { .. });
    let gaps: Vec<f64> = places.windows(2).map(|both| both[1] - both[0]).collect();
    let mut sorted = gaps.clone();
    sorted.sort_by(f64::total_cmp);
    let Some(usual) = sorted.get(sorted.len() / 2).copied() else {
        return Ok(Every::Step(1.0, false));
    };
    // The last digits of fractions such as 0.1 are not exact.
    let size = places.iter().fold(0.0_f64, |size, one| size.max(one.abs()));
    let is_near = |one: f64, other: f64| (one - other).abs() <= 1e-6 * usual + 1e-14 * size;
    let Some(i) = gaps.iter().position(|gap| !is_near(*gap, usual)) else {
        return Ok(Every::Step(usual, is_time));
    };
    if is_time
        && sorted[0] >= 28.0 * DAY
        && let Some(months) = months(places)
    {
        let gaps = months.windows(2).map(|both| both[1] - both[0]);
        let gaps: Vec<i64> = gaps.collect();
        let least = gaps.iter().copied().min().unwrap_or(1);
        return match gaps.iter().position(|gap| *gap != least) {
            None => Ok(Every::Months(least)),
            Some(i) => {
                let (_, _, day) = date(places[i]);
                let next = months[i] + least;
                let (year, month) = (next.div_euclid(12), next.rem_euclid(12));
                // The last day of a month is in each month another one.
                let days = days_before(next + 1) - days_before(next);
                let day = if is_last(places[i]) {
                    days
                } else {
                    day.min(days)
                };
                Err(Uneven::Missing(format!(
                    "{day} {} {year}",
                    MONTHS[month as usize]
                )))
            }
        };
    }
    let times = gaps[i] / usual;
    Err(match times > 1.5 && (times - times.round()).abs() < 1e-3 {
        true => Uneven::Missing(words_of(places[i] + usual, kind)),
        false => Uneven::Apart(words_of(places[i], kind), words_of(places[i + 1], kind)),
    })
}

impl Every {
    /// Of what a whole period is, if that has a name: `week`.
    fn whole(&self, period: usize) -> Option<&'static str> {
        let period = period as f64;
        let of = |all: &[(f64, &'static str)], size: f64| {
            all.iter()
                .find(|(own, _)| *own == size)
                .map(|(_, name)| *name)
        };
        match self {
            Self::Months(step) => of(&[(12.0, "year")], *step as f64 * period),
            Self::Step(_, false) => None,
            Self::Step(step, true) => of(
                &[
                    (7.0 * DAY, "week"),
                    (DAY, "day"),
                    (HOUR, "hour"),
                    (MINUTE, "minute"),
                ],
                step * period,
            ),
        }
    }

    /// What comes back is called so: `Each week again`.
    fn again(&self, period: usize) -> String {
        if let Some(whole) = self.whole(period) {
            return format!("Each {whole} again");
        }
        let unit = match self {
            Self::Months(1) => "months",
            Self::Months(3) => "quarters",
            Self::Months(12) => "years",
            Self::Step(step, true) if *step == 7.0 * DAY => "weeks",
            Self::Step(step, true) if *step == DAY => "days",
            Self::Step(step, true) if *step == HOUR => "hours",
            Self::Step(step, true) if *step == MINUTE => "minutes",
            Self::Step(step, true) if *step == SECOND => "seconds",
            _ => "rows",
        };
        format!("Every {period} {unit} again")
    }

    /// Where in a period this is, if that has a name: `on Saturday`.
    fn place(&self, time: f64, period: usize) -> Option<String> {
        match (self, self.whole(period)?) {
            (Self::Months(_), "year") => {
                let (_, month, _) = date(time);
                Some(format!("in {}", MONTHS[month as usize]))
            }
            (Self::Step(step, _), "week") if *step == DAY => {
                // The first day of 1970 was a Thursday.
                let day = ((time / DAY).floor() as i64 + 3).rem_euclid(7);
                Some(format!("on {}", DAYS[day as usize]))
            }
            (Self::Step(..), "day") => Some(format!("at {}", clock(time))),
            _ => None,
        }
    }
}

const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn words_of(place: f64, kind: &Kind) -> String {
    match kind {
        Kind::Time { is_day } => time_in_words(place, *is_day),
        _ => plain(place),
    }
}

/// `25 January 2026`, and with the clock if it is not only about days.
pub(super) fn time_in_words(time: f64, is_day: bool) -> String {
    let (year, month, day) = date(time);
    let day = format!("{day} {} {year}", MONTHS[month as usize]);
    match is_day {
        true => day,
        false => format!("{day}, {}", clock(time)),
    }
}

/// `13:00`, and `13:00:07` or `13:00:07.250` if it is not a whole minute.
fn clock(time: f64) -> String {
    let all = time.rem_euclid(DAY) as u32;
    let (seconds, rest) = (all / 1000, all % 1000);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let minutes = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    match (seconds, rest) {
        (0, 0) => minutes,
        (_, 0) => format!("{minutes}:{seconds:02}"),
        _ => format!("{minutes}:{seconds:02}.{rest:03}"),
    }
}

/// The year, the month from 0 and the day from 1 of a time in milliseconds since 1970.
fn date(time: f64) -> (i64, i64, i64) {
    let day = (time / DAY).floor() as i64;
    // A guess that is never more than one month away.
    let mut month = (day as f64 / 30.436_875).floor() as i64 + 1970 * 12;
    while days_before(month) > day {
        month -= 1;
    }
    while days_before(month + 1) <= day {
        month += 1;
    }
    (
        month.div_euclid(12),
        month.rem_euclid(12),
        day - days_before(month) + 1,
    )
}

/// How many days there are from 1970 to the beginning of a month, which is counted from the year 0.
fn days_before(month: i64) -> i64 {
    const BEFORE: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let (year, month) = (month.div_euclid(12), month.rem_euclid(12));
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = year - 1;
    let leaps = last.div_euclid(4) - last.div_euclid(100) + last.div_euclid(400);
    let own = BEFORE[month as usize] + i64::from(is_leap && month > 1);
    365 * last + leaps + own - 719_162
}

fn is_last(time: f64) -> bool {
    let (year, month, day) = date(time);
    let next = year * 12 + month + 1;
    day == days_before(next) - days_before(next - 1)
}

/// Which month each of them is in, if all are on the same day of a month, or on its last one.
fn months(places: &[f64]) -> Option<Vec<i64>> {
    let dates: Vec<(i64, i64, i64)> = places.iter().map(|time| date(*time)).collect();
    let is_same = |of: &dyn Fn(usize) -> f64| (1..places.len()).all(|i| of(i) == of(0));
    let is_even = is_same(&|i| dates[i].2 as f64) || places.iter().all(|time| is_last(*time));
    let is_even = is_even && is_same(&|i| places[i].rem_euclid(DAY));
    is_even.then(|| {
        let months = dates.iter().map(|(year, month, _)| year * 12 + month);
        months.collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{chart, close, expected, figure, line, why_nothing};
    use serde_json::Value;

    const SHOW: &str = "seasonal_decomposition, across = \"x\", of = \"n\"";

    fn bars(figure: &Figure) -> Vec<(f64, f64)> {
        let marks = chart(figure).marks.iter().flat_map(|mark| match mark {
            Mark::Bars { points, .. } => &points[..],
            _ => &[],
        });
        let bars = marks.filter_map(|(at, value)| Some((*at, (*value)?)));
        let mut bars: Vec<_> = bars.collect();
        bars.sort_by(|one, other| one.0.total_cmp(&other.0));
        bars
    }

    /// Days from 5 January 2026 on, a Monday, without those that a condition leaves out.
    fn days(count: u32, number: &str, only: &str) -> String {
        format!(
            "SELECT DATE '2026-01-05' + i::INTEGER AS x, {number} AS n FROM range({count}) AS r(i)
             WHERE {only}"
        )
    }

    #[test]
    fn a_missing_row_is_called_by_a_time_that_is_right() {
        let every = |sql: &str| {
            figure(
                sql,
                "seasonal_decomposition, across = \"at\", of = \"n\", period = 2",
            )
            .expect_err("a gap")
        };
        let seconds = "SELECT TIMESTAMP '2026-01-25 13:00:00' + to_seconds(i) AS at, i AS n FROM range(20) AS r(i) WHERE i <> 7";
        let why = every(seconds);
        assert!(why.contains("25 January 2026, 13:00:07"), "{why}");
        let uneven = "SELECT TIMESTAMP '2026-01-25 13:00:00' + to_milliseconds(i * 100 + CASE WHEN i > 7 THEN 30 ELSE 0 END) AS at, i AS n FROM range(20) AS r(i)";
        let why = every(uneven);
        assert!(
            why.contains("13:00:00.700 to 25 January 2026, 13:00:00.830"),
            "{why}"
        );
        let months = "SELECT unnest([DATE '2026-01-30', DATE '2026-03-30', DATE '2026-04-30', DATE '2026-05-30', DATE '2026-06-30']) AS at, 1 AS n";
        let why = every(months);
        assert!(why.contains("28 February 2026"), "{why}");
    }

    #[test]
    fn it_is_the_same_as_in_statsmodels() {
        for period in [7, 12] {
            let (sql, says) = expected(&format!("seasonal_decomposition_{period}"));
            let got = figure(&sql, &format!("{SHOW}, period = {period}")).expect("three parts");
            for (i, name) in [(1, "trend"), (2, "season")] {
                let all = says[name].as_array().expect("numbers");
                assert_eq!(line(&got, i).points.len(), all.len());
                for ((_, ours), theirs) in line(&got, i).points.iter().zip(all) {
                    match (ours, theirs.as_f64()) {
                        (Some(ours), Some(theirs)) => assert!(close(*ours, theirs), "{name}"),
                        (ours, theirs) => assert_eq!(*ours, theirs, "{name}"),
                    }
                }
            }
            let left = says["left"].as_array().expect("numbers").iter();
            let left: Vec<f64> = left.filter_map(Value::as_f64).collect();
            assert_eq!(bars(&got).len(), left.len());
            for ((_, ours), theirs) in bars(&got).iter().zip(left) {
                assert!((ours - theirs).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_week_is_called_a_week_and_its_best_day_is_said() {
        // One more each day, more on Saturdays, a little up and down, and one Wednesday far below.
        let number = "i + i * 37 % 11 + CASE WHEN i % 7 = 5 THEN 30 ELSE 0 END
                      - CASE WHEN i = 30 THEN 90 ELSE 0 END";
        let got = figure(&days(70, number, "true"), &format!("{SHOW}, period = 7")).expect("parts");
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(
            names,
            ["n", "Trend", "Each week again", "What is left", "Unusual"]
        );
        assert!(chart(&got).is_below);
        assert_eq!(got.about, "n, split in three, all at one scale");
        assert_eq!(got.left_out, ["no trend for the first and the last 3"]);
        assert_eq!(got.now[0].name, "Trend");
        assert_eq!(got.now[1].name, "Highest on Saturday");
        let Mark::Bars { series, points, .. } = &chart(&got).marks[4] else {
            panic!("nothing unusual")
        };
        assert_eq!((*series, points.len()), (4, 1));
        assert_eq!(points[0].0, (20458.0 + 30.0) * DAY);
        // Without it, nothing stands out, and what is left is exactly nothing.
        let even = figure(&days(70, "i * 0.1", "true"), &format!("{SHOW}, period = 7"));
        assert!(
            bars(&even.expect("parts"))
                .iter()
                .all(|(_, left)| *left == 0.0)
        );
        let even = figure(&days(70, "i % 7", "true"), &format!("{SHOW}, period = 7"));
        assert_eq!(chart(&even.expect("parts")).marks.len(), 4);
    }

    #[test]
    fn a_missing_day_is_named() {
        let show = format!("{SHOW}, period = 7");
        let why = figure(&days(30, "i", "i <> 20"), &show).expect_err("a gap");
        assert_eq!(
            why,
            "`x` in `t` has no row for 25 January 2026, and each one is needed for this. Add a \
             step that puts it in, such as with 0"
        );
        let why = figure(&days(30, "CASE WHEN i <> 20 THEN i END", "true"), &show);
        assert!(
            why.expect_err("empty")
                .starts_with("`n` in `t` is empty at 25 January 2026")
        );
        let why = figure("SELECT i * i AS x, i AS n FROM range(30) AS r(i)", &show);
        assert!(why.expect_err("uneven").contains("not evenly apart"));
        let why = figure("SELECT 'a' || i AS x, i AS n FROM range(30) AS r(i)", &show);
        assert_eq!(
            why.expect_err("words"),
            "`x` in `t` has no days, times or numbers"
        );
    }

    #[test]
    fn months_and_hours_are_evenly_apart_too() {
        let months = "SELECT (DATE '2020-01-01' + to_months(i::INTEGER))::DATE AS x, i % 12 AS n
                      FROM range(36) AS r(i)";
        let show = format!("{SHOW}, period = 12");
        let got = figure(months, &show).expect("months");
        assert_eq!(chart(&got).series[2].name, "Each year again");
        assert_eq!(got.now[1].name, "Highest in December");
        let ends = months.replace("::DATE AS x", "::DATE - 1 AS x");
        assert!(figure(&ends, &show).is_ok());
        let why = figure(&format!("{months} WHERE i <> 14"), &show).expect_err("a gap");
        assert!(why.contains("no row for 1 March 2021"), "{why}");
        let hours = "SELECT TIMESTAMP '2026-01-01 00:00' + to_hours(i) AS x, i % 24 AS n
                     FROM range(72) AS r(i)";
        let got = figure(hours, &format!("{SHOW}, period = 24")).expect("hours");
        assert_eq!(chart(&got).series[2].name, "Each day again");
        assert_eq!(got.now[1].name, "Highest at 23:00");
        let got = figure(hours, &format!("{SHOW}, period = 12")).expect("half days");
        assert_eq!(chart(&got).series[2].name, "Every 12 hours again");
    }

    #[test]
    fn it_needs_two_whole_periods() {
        let why = figure(&days(13, "i", "true"), &format!("{SHOW}, period = 7"));
        assert_eq!(
            why.expect_err("too short"),
            "`t` has 13 places from left to right, and a `period` of 7 needs at least 14, so that \
             something can come back"
        );
        let one = figure("SELECT 1 AS x, 2 AS n", &format!("{SHOW}, period = 2"));
        assert!(one.is_err());
        for none in [
            "SELECT 1 AS x, 1 AS n WHERE false",
            "SELECT 1 AS x, NULL::INTEGER AS n",
        ] {
            let got = figure(none, &format!("{SHOW}, period = 7")).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        let twice = format!(
            "{} UNION ALL {}",
            days(20, "i", "true"),
            days(20, "i", "true")
        );
        let show = format!("{SHOW}, period = 7");
        assert!(
            figure(&twice, &show)
                .expect_err("twice")
                .contains("Say with `take`")
        );
        assert!(figure(&twice, &format!("{show}, take = \"sum\"")).is_ok());
    }

    #[test]
    fn of_many_places_the_far_ones_stay() {
        let sql = "SELECT i AS x, i % 10 + CASE WHEN i = 77777 THEN 1000 ELSE 0 END AS n
                   FROM range(100000) AS r(i)";
        let got = figure(sql, &format!("{SHOW}, period = 10")).expect("parts");
        let shown = line(&got, 0).points.len();
        assert!(shown <= 902, "{shown}");
        assert!(line(&got, 0).points.contains(&(77777.0, Some(1007.0))));
        assert!(
            got.left_out
                .contains(&format!("{shown} of 100,000 places shown"))
        );
        assert!(
            figure(
                "SELECT i AS x, 1e308 * (-1) ** i AS n FROM range(20) AS r(i)",
                &format!("{SHOW}, period = 2")
            )
            .is_ok()
        );
    }
}
