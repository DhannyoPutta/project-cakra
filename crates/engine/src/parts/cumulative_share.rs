//! How many rows are at most a number.

use std::collections::BTreeMap;

use super::bars::{NOTHING, series_of};
use super::curves::{self, Own};
use super::figure::{Axis, Body, Chart, Figure, Line, Mark, Percent, Said, Series};
use super::reading::Reading;
use super::rows::{Wanted, rows};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "cumulative_share",
    title: "Share up to a number",
    group: Group::Spread,
    about: "How many percent of the rows are at most each number, as a line from 0% to 100%. Take \
            it for questions such as how long 9 of 10 people wait at most.",
    settings: &[
        FROM,
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one line each",
        ),
        Setting::free(
            "share",
            Takes::Whole { from: 1, to: 99 },
            "a share in percent to mark: with 90, the chart says within which number 9 of 10 rows \
             are",
        ),
    ],
    example: r#"show = { part = "cumulative_share", from = "visits", of = "minutes", share = 90 }"#,
    looks: &[look::AXES, look::LINES, &["order"]],
    clash: NO_CLASH,
    count,
};

/// More places are closer to each other than two pixels.
const MOST: usize = 500;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(
        reading,
        Wanted {
            by: reading.has("by").then_some("by"),
            of: Some("of"),
            ..Wanted::NONE
        },
    )?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    let numbers = format!(
        "SELECT CAST(s AS INTEGER) AS k, n FROM ({}) WHERE n IS NOT NULL",
        rows.placed()
    );
    let (whole, all) = curves::groups(reading, &numbers, 1.0)?;
    let share = reading.whole("share");
    let within = all
        .iter()
        .map(|own| within(reading, &numbers, own, share.unwrap_or(50)));
    let within = within.collect::<Result<Vec<f64>, Failure>>()?;
    let (mut from, mut to) = curves::ends(&whole);
    if share.is_some() {
        from = within.iter().copied().fold(from, f64::min);
        to = within.iter().copied().fold(to, f64::max);
    }
    let steps = steps(reading, &numbers, (from, to))?;
    let names = series_of(&rows, of);
    let mut left_out = rows.left_out();
    left_out.extend(curves::beyond(reading, &numbers, (from, to))?);
    let mut marks: Vec<Mark> = all
        .iter()
        .map(|own| {
            let mut so_far = 0;
            let mut line = Line {
                series: own.group,
                is_steps: true,
                ..Line::default()
            };
            for (at, rows) in &steps {
                so_far += rows.get(&own.group).copied().unwrap_or_default();
                // Rows before the chart begins are counted too.
                if *at < from {
                    continue;
                }
                let share = so_far as f64 / own.rows as f64 * 100.0;
                line.points.push((*at, Some(share)));
                let said = Said::share("Rows up to here", so_far, own.rows, "all");
                line.said.push(vec![said]);
            }
            Mark::Line(line)
        })
        .collect();
    let words = part_of(share.unwrap_or(50));
    let has_groups = reading.has("by");
    if let Some(share) = share {
        marks.extend(all.iter().zip(&within).map(|(own, at)| Mark::Corner {
            series: own.group,
            at: *at,
            up: share as f64,
            // Several of them would cover each other. The line below the chart has them all.
            name: if has_groups {
                String::new()
            } else {
                words.clone()
            },
        }));
    }
    let now = match has_groups {
        true => {
            let each = all.iter().zip(&within);
            let each = each.map(|(own, at)| Said::number(&names[own.group], *at));
            [Said::words("", &words)].into_iter().chain(each).collect()
        }
        false => vec![Said::number(&words, within[0])],
    };
    let by = match has_groups {
        true => format!(" by {}", reading.column("by")?.name),
        false => String::new(),
    };
    Ok(Figure {
        about: format!(
            "{of}{by}, share of {} up to each number",
            super::reading::counted(rows.all - rows.empty, "row", "rows")
        ),
        left_out,
        body: Body::Chart(Chart {
            percent: Some(Percent::Up),
            marks,
            ..Chart::new(
                Axis::number(None, None).named(of),
                Axis::number(Some(0.0), Some(100.0)),
                Series::all(&names),
            )
        }),
        now,
    })
}

/// The smallest number that so many percent of the rows are not above.
fn within(reading: &Reading<'_>, numbers: &str, own: &Own, percent: u64) -> Result<f64, Failure> {
    // Whole numbers, because 0.9 * 10 can be a little more than 9. From the middle of a row,
    // DuckDB surely takes this one.
    let wanted = (percent * own.rows).div_ceil(100);
    let share = (wanted as f64 - 0.5) / own.rows as f64;
    reading.one(
        &format!(
            "SELECT quantile_disc(n, {share:?}) FROM ({numbers}) WHERE k = {}",
            own.group
        ),
        |row| row.get(0),
    )
}

/// `9 of 10 within`
fn part_of(percent: u64) -> String {
    let (mut one, mut other) = (percent, 100);
    while other > 0 {
        (one, other) = (other, one % other);
    }
    match (percent / one, 100 / one) {
        (1, 2) => "Half within".to_owned(),
        (part, all) => format!("{part} of {all} within"),
    }
}

/// Where the lines go up, and by how many rows of each group. All lines have the same places, so
/// that each of them has a value wherever the pointer is.
type Steps = Vec<(f64, BTreeMap<usize, u64>)>;

fn steps(reading: &Reading<'_>, numbers: &str, (from, to): (f64, f64)) -> Result<Steps, Failure> {
    let shown = format!("SELECT * FROM ({numbers}) WHERE n <= {to:?}::DOUBLE");
    let different: usize = reading.one(
        &format!("SELECT count(*) FROM (SELECT DISTINCT n FROM ({shown}) WHERE n >= {from:?}::DOUBLE LIMIT {MOST} + 1)"),
        |row| row.get(0),
    )?;
    // Of many places, the last one of each short part of the way. There, every line is exact.
    let part = match different > MOST {
        true => format!(
            "CASE WHEN n < {from:?}::DOUBLE THEN -1 ELSE least(floor(
                 (n / 2 - {from:?}::DOUBLE / 2) / ({to:?}::DOUBLE / 2 - {from:?}::DOUBLE / 2) * {MOST}
             ), {MOST} - 1) END"
        ),
        false => format!("CASE WHEN n < {from:?}::DOUBLE THEN NULL ELSE n END"),
    };
    let all = reading.all(
        &format!(
            "SELECT k, count(*), max(max(n)) OVER (PARTITION BY part) AS x
             FROM (SELECT k, n, {part} AS part FROM ({shown})) GROUP BY k, part ORDER BY x"
        ),
        |row| {
            Ok((
                row.get::<_, usize>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, f64>(2)?,
            ))
        },
    )?;
    let mut steps: Steps = Vec::new();
    for (group, rows, at) in all {
        match steps.last_mut() {
            Some((last, own)) if *last == at => *own.entry(group).or_default() += rows,
            _ => steps.push((at, BTreeMap::from([(group, rows)]))),
        }
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::part_of;
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Line, Mark, Said};

    fn lines(figure: &Figure) -> Vec<&Line> {
        let marks = chart(figure).marks.iter();
        marks
            .filter_map(|mark| match mark {
                Mark::Line(line) => Some(line),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn it_is_the_same_as_in_scipy() {
        let (sql, says) = expected("cumulative_share");
        let got = figure(&sql, "cumulative_share, of = \"minutes\", share = 90").expect("a line");
        let line = lines(&got)[0];
        let places: Vec<f64> = line.points.iter().map(|(at, _)| *at).collect();
        assert_eq!(places, numbers(&says["places"]));
        for ((_, one), other) in line.points.iter().zip(numbers(&says["shares"])) {
            assert!(close(one.expect("a share") / 100.0, other));
        }
        assert_eq!(got.now[0].name, "9 of 10 within");
        for (share, within) in numbers(&says["percents"])
            .into_iter()
            .zip(numbers(&says["within"]))
        {
            let show = format!("cumulative_share, of = \"minutes\", share = {share}");
            let got = figure(&sql, &show).expect("a line");
            assert_eq!(
                got.now[0].value,
                crate::parts::Val::Number(within),
                "{share}"
            );
            let Some(Mark::Corner { at, up, .. }) = chart(&got).marks.last() else {
                panic!("no corner")
            };
            assert_eq!((*at, *up), (within, share));
        }
    }

    #[test]
    fn of_many_numbers_each_shown_place_is_exact() {
        let sql = "SELECT 'g' || i % 2 AS g, i AS n FROM range(100000) AS r(i)";
        let got = figure(sql, "cumulative_share, of = \"n\", by = \"g\"").expect("lines");
        for (group, line) in lines(&got).into_iter().enumerate() {
            assert_eq!(line.points.len(), 500);
            assert_eq!(line.points.last(), Some(&(99_999.0, Some(100.0))));
            for (at, share) in &line.points {
                let there = ((*at as usize + 2 - group) / 2) as f64;
                assert!(close(share.expect("a share"), there / 500.0), "{at}");
            }
        }
    }

    #[test]
    fn groups_have_a_share_at_every_place() {
        let sql = "FROM (VALUES ('a', 1), ('b', 2), ('a', 3), ('b', 3), ('b', NULL)) AS t(g, n)";
        let got =
            figure(sql, "cumulative_share, of = \"n\", by = \"g\", share = 50").expect("lines");
        let points: Vec<_> = lines(&got).iter().map(|line| line.points.clone()).collect();
        assert_eq!(
            points[0],
            [(1.0, Some(50.0)), (2.0, Some(50.0)), (3.0, Some(100.0))]
        );
        assert_eq!(
            points[1],
            [(1.0, Some(0.0)), (2.0, Some(50.0)), (3.0, Some(100.0))]
        );
        assert_eq!(
            lines(&got)[0].said[0],
            [Said::share("Rows up to here", 1, 2, "all")]
        );
        let now = [
            Said::words("", "Half within"),
            Said::number("a", 1.0),
            Said::number("b", 2.0),
        ];
        assert_eq!(got.now, now);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        assert_eq!(got.about, "n by g, share of 4 rows up to each number");
    }

    #[test]
    fn a_far_tail_still_counts() {
        let sql =
            "SELECT CASE WHEN i < 2 THEN 1000000 WHEN i < 4 THEN -1000000 ELSE i % 10 END AS n
                   FROM range(1000) AS r(i)";
        let got = figure(sql, "cumulative_share, of = \"n\"").expect("a line");
        let line = lines(&got)[0];
        assert_eq!(line.points.len(), 10);
        // Two are below and two above what is shown.
        assert!(close(line.points[9].1.expect("a share"), 99.8));
        assert!(line.points[0].1.expect("a share") > 0.2);
        assert_eq!(
            got.left_out,
            ["2 rows below 0 not shown", "2 rows above 9 not shown"]
        );
    }

    #[test]
    fn a_share_is_said_in_words() {
        for (percent, words) in [
            (90, "9 of 10 within"),
            (50, "Half within"),
            (75, "3 of 4 within"),
            (99, "99 of 100 within"),
            (25, "1 of 4 within"),
        ] {
            assert_eq!(part_of(percent), words);
        }
        let one =
            figure("SELECT -7 AS n", "cumulative_share, of = \"n\", share = 99").expect("one");
        assert_eq!(lines(&one)[0].points, [(-7.0, Some(100.0))]);
        assert_eq!(one.now[0], Said::number("99 of 100 within", -7.0));
        for none in ["SELECT 1 AS n WHERE false", "SELECT NULL::INTEGER AS n"] {
            let got = figure(none, "cumulative_share, of = \"n\"").expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        let why = figure("SELECT 1 AS n", "cumulative_share, of = \"n\", share = 100");
        assert!(why.expect_err("100").contains("whole number from 1 to 99"));
    }
}
