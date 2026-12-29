//! Which share still is there after some time, also if nobody knows yet how it ends for some.
//!
//! This is the curve of Kaplan and Meier. Its band is the usual one of Greenwood, like
//! `scipy.stats.ecdf(...).sf.confidence_interval(0.95, method="linear")`.

use super::bar_chart::series_of;
use super::figure::{Axis, Body, Chart, Figure, Line, Mark, Percent, Said, Series, Val};
use super::reading::{Reading, counted, plain};
use super::rows::{Parts, Rows, Wanted, parts};
use super::student::NORMAL;
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "kaplan_meier_curve",
    title: "Kaplan-Meier curve",
    group: Group::Certainty,
    about: "Which share is still there as time goes on, from 100% down in steps (a survival curve). \
            Take it for how long guests stay, machines run or patients live. Rows where it has not \
            happened yet count for as long as they were watched, so nobody has to leave them out. \
            The band is where the true share is, 95 times of 100.",
    settings: &[
        FROM,
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with how long each row was watched, such as in months",
        ),
        Setting::needed(
            "happened",
            Takes::Column,
            "the column that says whether it happened then, with true and false, yes and no, or 1 \
             and 0. No means that it had not happened yet when somebody looked last",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one line each",
        ),
    ],
    example: r#"show = { part = "kaplan_meier_curve", from = "guests", of = "months", happened = "left", by = "card" }"#,
    looks: &[look::AXES, look::LINES, &["order"]],
    clash: NO_CLASH,
    count,
};

/// More steps are closer to each other than two pixels.
const MOST: usize = 500;

const NOTHING: &str = "There is nothing to draw yet, because no row says how long it was watched \
                       and whether it happened.";

const YES: &str = "('true', 'yes', '1')";
const NO: &str = "('false', 'no', '0')";

/// One group at one time.
struct Place {
    group: usize,
    at: f64,
    /// In percent.
    share: f64,
    /// Where the true share is. If nobody is left, there is no way to say.
    band: Option<(f64, f64)>,
    /// How many are watched at least until then.
    watched: u64,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(reading)?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    let happened = &reading.column("happened")?.name;
    let own = format!(
        "SELECT CAST(s AS INTEGER) AS k, n, p FROM ({})
         WHERE p IS NOT NULL AND s IS NOT NULL AND n IS NOT NULL",
        rows.sql
    );
    let groups = reading.all(
        &format!("SELECT k, count(*), min(n), max(n) FROM ({own}) GROUP BY k ORDER BY k"),
        |row| {
            Ok((
                row.get::<_, usize>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, f64>(2)?,
                row.get::<_, f64>(3)?,
            ))
        },
    )?;
    if groups.iter().any(|(_, _, least, _)| *least < 0.0) {
        return Err(Failure::new(format!(
            "`{}` has numbers below 0, and nobody is watched for less than no time",
            visible(of)
        )));
    }
    let places = places(reading, &own)?;
    let names = series_of(&rows, "Share");
    let mut marks = Vec::new();
    let mut now = Vec::new();
    // Where all groups are still watched, so that their shares compare.
    let end = groups.iter().map(|(.., last)| *last);
    let end = end.fold(f64::INFINITY, f64::min);
    now.push(Said::number(of, end));
    for (group, all, ..) in &groups {
        let own: Vec<&Place> = places.iter().filter(|one| one.group == *group).collect();
        marks.push(Mark::Line(Line {
            series: *group,
            points: own.iter().map(|one| (one.at, Some(one.share))).collect(),
            rows: own.iter().map(|one| one.watched).collect(),
            said: own.iter().map(|one| said(one, *all)).collect(),
            is_steps: true,
            is_falling: true,
            ..Line::default()
        }));
        let band = |one: &&Place| {
            (
                one.at,
                one.band.map(|(from, _)| from),
                one.band.map(|(_, to)| to),
            )
        };
        marks.push(Mark::Area {
            series: *group,
            points: own.iter().map(band).collect(),
            is_steps: true,
            is_guide: true,
        });
        if let Some(last) = own.iter().rfind(|one| one.at <= end) {
            now.push(Said {
                name: names[*group].clone(),
                value: percent(last.share),
            });
        }
    }
    let by = match reading.has("by") {
        true => format!(" by {}", reading.column("by")?.name),
        false => String::new(),
    };
    Ok(Figure {
        about: format!(
            "share where {happened} has not happened yet{by}, the band holds the true share 95 \
             times of 100"
        ),
        left_out: rows.left_out(),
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

/// The place of each row is 1 if it happened and 0 if not.
fn rows(reading: &Reading<'_>) -> Result<Rows, Failure> {
    let happened = reading.column("happened")?;
    let word = format!("lower(trim({}))", happened.words());
    let other: Vec<String> = reading.all(
        &format!(
            "SELECT {} FROM {} WHERE {word} NOT IN {YES} AND {word} NOT IN {NO} LIMIT 1",
            happened.words(),
            reading.from()
        ),
        |row| row.get(0),
    )?;
    if let Some(other) = other.first() {
        let other: String = other.chars().take(40).collect();
        return Err(Failure::new(format!(
            "`{}` in `{}` must say true or false, yes or no, or 1 or 0, and one row has `{}`",
            visible(&happened.name),
            visible(&reading.table().called),
            visible(&other)
        )));
    }
    let wanted = Wanted {
        by: reading.has("by").then_some("by"),
        of: Some("of"),
        ..Wanted::NONE
    };
    let mut parts: Parts = parts(reading, wanted)?;
    parts.place.0 = format!("({word} IN {YES})::INTEGER");
    Rows::new(reading, parts)
}

/// Every group at every step of any of them, for as long as it was watched. So the pointer can
/// compare them everywhere.
fn places(reading: &Reading<'_>, own: &str) -> Result<Vec<Place>, Failure> {
    let (different, last): (usize, f64) = reading.one(
        &format!(
            "SELECT (SELECT count(*) FROM (SELECT DISTINCT n FROM ({own}) WHERE p = 1 LIMIT {MOST} + 1)),
                    (SELECT max(n) FROM ({own}))"
        ),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    // Of many steps, the last one of each short part of the way. There, every line is exact.
    let part = match different > MOST {
        true => format!("least(floor(n / {last:?}::DOUBLE * {MOST}), {MOST} - 1)"),
        false => "n".to_owned(),
    };
    let sql = format!(
        "WITH own AS ({own}),
              times AS (SELECT k, n AS t, count(*)::DOUBLE AS c, sum(p)::DOUBLE AS d FROM own GROUP BY k, n),
              watched AS (SELECT k, t, d, sum(c) OVER (PARTITION BY k ORDER BY t DESC) AS r FROM times),
              steps AS (
                  SELECT k, t, product((r - d) / r) OVER so_far AS share,
                         sum(CASE WHEN r > d THEN d / (r * (r - d)) END) OVER so_far AS error
                  FROM watched WHERE d > 0 WINDOW so_far AS (PARTITION BY k ORDER BY t)
              ),
              ends AS (SELECT k, max(t) AS last FROM times GROUP BY k),
              places AS (
                  SELECT 0::DOUBLE AS x UNION SELECT last FROM ends
                  UNION SELECT max(n) FROM own WHERE p = 1 GROUP BY {part}
              ),
              each AS (SELECT k, x FROM ends JOIN places ON x <= last)
         SELECT each.k, each.x, coalesce(steps.share, 1), coalesce(steps.error, 0), watched.r
         FROM each ASOF LEFT JOIN steps ON each.k = steps.k AND each.x >= steps.t
                   ASOF JOIN watched ON each.k = watched.k AND each.x <= watched.t
         ORDER BY each.k, each.x"
    );
    reading.all(&sql, |row| {
        let (share, error): (f64, f64) = (row.get(2)?, row.get(3)?);
        let far = NORMAL * share * error.sqrt();
        let watched: f64 = row.get(4)?;
        let band = (
            (share - far).max(0.0) * 100.0,
            (share + far).min(1.0) * 100.0,
        );
        Ok(Place {
            group: row.get(0)?,
            at: row.get(1)?,
            share: share * 100.0,
            band: (share > 0.0).then_some(band),
            watched: watched as u64,
        })
    })
}

fn percent(percent: f64) -> Val {
    Val::Percent { percent }
}

fn said(one: &Place, all: u64) -> Vec<Said> {
    let mut said = vec![Said {
        name: "Share".to_owned(),
        value: percent(one.share),
    }];
    if let Some((from, to)) = one.band {
        let words = |percent: f64| plain((percent * 10.0).round() / 10.0);
        let range = format!("{}% to {}%", words(from), words(to));
        said.push(Said::words(super::error_bar_plot::LIKELY, &range));
    }
    let watched = counted(one.watched, "", "");
    let all = counted(all, "", "");
    let watched = format!("{} of {} still watched", watched.trim(), all.trim());
    said.push(Said::words("Rows", &watched));
    said
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use crate::parts::testing::{chart, close, expected, figure, line, why_nothing};
    use crate::parts::{Figure, Mark, Said, Val};

    const SHOW: &str = "kaplan_meier_curve, of = \"n\", happened = \"e\"";

    fn band(figure: &Figure, i: usize) -> &[(f64, Option<f64>, Option<f64>)] {
        match &chart(figure).marks[i] {
            Mark::Area { points, .. } => points,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_says_the_same_as_scipy() {
        let (sql, says) = expected("kaplan_meier_curve");
        let show = "kaplan_meier_curve, of = \"months\", happened = \"left\", by = \"card\"";
        let got = figure(&sql, show).expect("lines");
        for (i, series) in chart(&got).series.iter().enumerate() {
            let says = says["groups"][&series.name].as_array().expect("a group");
            let points = &line(&got, 2 * i).points;
            assert!(points.len() > 15);
            for ((at, share), (_, low, high)) in points.iter().zip(band(&got, 2 * i + 1)) {
                let row = says.iter().rfind(|row| row[0].as_f64() <= Some(*at));
                // Before the first step, all are there.
                let row = row.map_or([Some(1.0); 3], |row| {
                    [1, 2, 3].map(|i| Value::as_f64(&row[i]))
                });
                for (ours, theirs) in [*share, *low, *high].into_iter().zip(row) {
                    let is_same = match (ours, theirs) {
                        (Some(ours), Some(theirs)) => close(ours, theirs * 100.0),
                        (ours, theirs) => ours == theirs,
                    };
                    assert!(is_same, "{} at {at}: {ours:?} {theirs:?}", series.name);
                }
            }
        }
    }

    #[test]
    fn who_is_not_done_yet_still_counts() {
        // One of four leaves after 1, one was only watched for 2, one of the two others leaves after 3.
        let sql =
            "FROM (VALUES (1, 'yes'), (2, 'no'), (3, 'Yes'), (4, 'no'), (9, NULL)) AS t(n, e)";
        let got = figure(sql, SHOW).expect("a line");
        let own = line(&got, 0);
        assert_eq!(
            own.points,
            [
                (0.0, Some(100.0)),
                (1.0, Some(75.0)),
                (3.0, Some(37.5)),
                (4.0, Some(37.5))
            ]
        );
        assert_eq!(own.rows, [4, 4, 2, 1]);
        assert!(own.is_steps && own.is_falling);
        assert_eq!(
            own.said[1],
            [
                Said {
                    name: "Share".to_owned(),
                    value: Val::Percent { percent: 75.0 }
                },
                Said::words("Likely from", "32.6% to 100%"),
                Said::words("Rows", "4 of 4 still watched"),
            ]
        );
        assert_eq!(got.now[0], Said::number("n", 4.0));
        assert_eq!(got.now[1].value, Val::Percent { percent: 37.5 });
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn groups_compare_where_both_are_watched() {
        let sql = "FROM (VALUES (1, true, 'a'), (6, false, 'a'), (2, true, 'b'), (3, false, 'b')) AS t(n, e, g)";
        let got = figure(sql, &format!("{SHOW}, by = \"g\"")).expect("lines");
        let places = |i| {
            line(&got, i)
                .points
                .iter()
                .map(|(at, _)| *at)
                .collect::<Vec<_>>()
        };
        assert_eq!(places(0), [0.0, 1.0, 2.0, 3.0, 6.0]);
        assert_eq!(places(2), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(got.now[0], Said::number("n", 3.0));
        assert_eq!(got.now.len(), 3);
    }

    #[test]
    fn the_end_has_no_band_and_no_event_no_step() {
        let all = figure("SELECT i AS n, 1 AS e FROM range(3) AS r(i)", SHOW).expect("a line");
        // The first one left at once.
        assert!(close(
            line(&all, 0).points[0].1.expect("a share"),
            200.0 / 3.0
        ));
        assert_eq!(line(&all, 0).points[2], (2.0, Some(0.0)));
        assert_eq!(band(&all, 1)[2], (2.0, None, None));
        assert_eq!(line(&all, 0).said[2].len(), 2);
        let none = figure("SELECT 5 AS n, false AS e", SHOW).expect("a line");
        assert_eq!(
            line(&none, 0).points,
            [(0.0, Some(100.0)), (5.0, Some(100.0))]
        );
        assert_eq!(band(&none, 1)[1], (5.0, Some(100.0), Some(100.0)));
    }

    #[test]
    fn many_steps_become_fewer_and_stay_exact() {
        let sql = "SELECT i + 1 AS n, i % 2 = 0 AS e FROM range(20000) AS r(i)";
        let got = figure(sql, SHOW).expect("a line");
        let points = &line(&got, 0).points;
        assert!((400..=502).contains(&points.len()), "{}", points.len());
        // After a time, each step is 1 - 1 / those that are still there.
        let mut share = 100.0;
        let mut own = points.iter().peekable();
        for i in 0..20000_u32 {
            if i % 2 == 0 {
                share *= 1.0 - 1.0 / f64::from(20000 - i);
            }
            while let Some((at, drawn)) = own.next_if(|(at, _)| *at == f64::from(i + 1)) {
                assert!(close(drawn.expect("a share"), share), "{at}");
            }
            own.next_if(|(at, _)| *at == 0.0);
        }
        assert_eq!(own.next(), None);
    }

    #[test]
    fn odd_rows_say_what_is_wrong() {
        for (sql, says) in [
            ("SELECT -1 AS n, 1 AS e", "`n` has numbers below 0"),
            (
                "SELECT 1 AS n, 'maybe' AS e",
                "yes or no, or 1 or 0, and one row has `maybe`",
            ),
            ("SELECT 1 AS n, 2 AS e", "one row has `2`"),
            ("SELECT 'x' AS n, 1 AS e", "`n` in `t` has no numbers"),
        ] {
            let why = figure(sql, SHOW).expect_err(says);
            assert!(why.contains(says), "{why}");
        }
        for sql in [
            "SELECT 1 AS n, 1 AS e WHERE false",
            "SELECT NULL::DOUBLE AS n, 1 AS e",
        ] {
            assert!(
                why_nothing(&figure(sql, SHOW).expect("nothing")).starts_with("There is nothing")
            );
        }
        let long = "SELECT i AS n, 1 AS e, i || repeat('w', 3000) AS g FROM range(9) AS r(i)";
        let long = figure(long, &format!("{SHOW}, by = \"g\"")).expect("lines");
        assert_eq!(chart(&long).series.len(), 5);
    }
}
