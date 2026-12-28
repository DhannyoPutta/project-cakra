//! Two numbers of each row against each other.

use super::bars::{NOTHING, series_of};
use super::figure::{
    Answers, Axis, Body, Chart, Colour, Figure, Kind, Line, Mark, Said, Series, Val,
};
use super::reading::{Reading, counted};
use super::rows::{DAY, Rows, Scale, Wanted, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::duck::draw::Across;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "points",
    title: "Points",
    group: Group::Relation,
    about: "One point for each row, by two of its numbers. Take it to see whether one number goes \
            with another, with a straight line through them if you like.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column that goes from left to right",
        ),
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with the numbers that go up",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one colour each",
        ),
        Setting::free(
            "name",
            Takes::Column,
            "the column that says what each point is",
        ),
        Setting::free(
            "trend",
            Takes::Yes,
            "whether to draw the straight line that fits best (least squares)",
        ),
    ],
    example: r#"show = { part = "points", from = "daily", across = "temperature", of = "cups", trend = true }"#,
    looks: &[look::AXES, look::POINTS],
    clash: NO_CLASH,
    count,
};

/// Of more, some are picked, and the card says so.
const MOST: u64 = 20_000;

/// A straight line through the points of one group.
struct Trend {
    group: usize,
    slope: f64,
    from: (f64, f64),
    to: (f64, f64),
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let wanted = Wanted {
        across: Some("across"),
        by: reading.has("by").then_some("by"),
        of: Some("of"),
        scale: Scale::TimeAndNumbers,
        ..Wanted::NONE
    };
    let mut parts = parts(reading, wanted)?;
    if reading.has("name") {
        let name = reading.column("name")?;
        parts.name = match name.across() {
            Across::Day => format!("strftime({}, '%-d %B %Y')", name.sql()),
            _ => format!("left({}, 100)", name.words()),
        };
    }
    let rows = Rows::new(reading, parts)?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    let across = &reading.column("across")?.name;
    let names = series_of(&rows, of);
    let mut series = Series::all(&names);
    let mut marks = dots(reading, &rows, names.len())?;
    let mut left_out = rows.left_out();
    let all = rows.all - rows.empty;
    if all > MOST {
        let shown = counted(MOST, "", "").trim_end().to_owned();
        left_out.push(format!(
            "{shown} of {} shown",
            counted(all, "point", "points")
        ));
    }
    let mut now = Vec::new();
    let is_words = matches!(rows.across.kind, Kind::Words { .. });
    if reading.is_on("trend") && is_words {
        left_out.push(format!(
            "no trend, because `{}` has no numbers or dates",
            visible(across)
        ));
    }
    if reading.is_on("trend") && !is_words {
        let trends = trends(reading, &rows)?;
        if trends.is_empty() {
            left_out.push("no trend, because all points are at one place".to_owned());
        }
        let (unit, each) = match rows.across.kind {
            Kind::Time { .. } => (DAY, "each day".to_owned()),
            _ => (1.0, format!("each 1 more {across}")),
        };
        for trend in &trends {
            // The only one has a colour of its own, and each of several that of its points.
            let own = match rows.groups.is_empty() {
                true => {
                    series.push(Series {
                        name: "Trend".to_owned(),
                        colour: Colour::Orange,
                    });
                    series.len() - 1
                }
                false => trend.group,
            };
            marks.push(Mark::Line(Line {
                series: own,
                points: vec![
                    (trend.from.0, Some(trend.from.1)),
                    (trend.to.0, Some(trend.to.1)),
                ],
                is_guide: true,
                ..Line::default()
            }));
            let group = rows.groups.get(trend.group);
            let name = match group {
                Some(group) => format!("{group}, {of} for {each}"),
                None => format!("{of} for {each}"),
            };
            now.push(Said {
                name,
                value: Val::Number(trend.slope * unit),
            });
        }
    }
    Ok(Figure {
        about: format!("{of} by {across}, {}", counted(all, "point", "points")),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks,
            ..Chart::new(
                Axis {
                    name: Some(across.clone()),
                    ..rows.across
                },
                Axis::number(None, None),
                series,
            )
        }),
        now,
    })
}

fn dots(reading: &Reading<'_>, rows: &Rows, groups: usize) -> Result<Vec<Mark>, Failure> {
    let has_names = reading.has("name");
    let sql = format!("SELECT * FROM ({}) WHERE n IS NOT NULL", rows.placed());
    let sql = match rows.all - rows.empty > MOST {
        true => format!("FROM ({sql}) USING SAMPLE reservoir({MOST} ROWS) REPEATABLE (1)"),
        false => sql,
    };
    let all = reading.all(
        &format!("SELECT s, p, n, coalesce(w, '') FROM ({sql}) ORDER BY p, n"),
        |row| {
            Ok((
                row.get::<_, usize>(0)?,
                (row.get::<_, f64>(1)?, row.get::<_, f64>(2)?),
                row.get::<_, String>(3)?,
            ))
        },
    )?;
    let mut each = vec![(Vec::new(), Vec::new()); groups];
    for (group, point, name) in all {
        each[group].0.push(point);
        if has_names {
            each[group].1.push(name);
        }
    }
    let marks = each.into_iter().enumerate();
    Ok(marks
        .map(|(series, (points, names))| Mark::Dots {
            series,
            points,
            names,
        })
        .collect())
}

/// Of all rows, also of those that are not drawn.
fn trends(reading: &Reading<'_>, rows: &Rows) -> Result<Vec<Trend>, Failure> {
    let sql = format!(
        "SELECT s, regr_slope(n, p), avg(p), avg(n), min(p), max(p)
         FROM ({}) WHERE n IS NOT NULL GROUP BY s ORDER BY s",
        rows.placed()
    );
    let all = reading.all(&sql, |row| {
        let number = |i| row.get::<_, Option<f64>>(i);
        Ok((
            row.get(0)?,
            number(1)?,
            number(2)?,
            number(3)?,
            number(4)?,
            number(5)?,
        ))
    })?;
    let trends = all
        .into_iter()
        .filter_map(|(group, slope, x, y, low, high)| {
            let (slope, x, y, low, high) = (slope?, x?, y?, low?, high?);
            // From the middle, because a day is far from 1970.
            let at = |place: f64| (place, y + slope * (place - x));
            let (from, to) = (at(low), at(high));
            let is_there =
                slope.is_finite() && from.1.is_finite() && to.1.is_finite() && low < high;
            is_there.then_some(Trend {
                group,
                slope,
                from,
                to,
            })
        });
    Ok(trends.collect())
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, why_nothing};
    use crate::parts::{Figure, Line, Mark, Val};

    fn dots(figure: &Figure, i: usize) -> (&[(f64, f64)], &[String]) {
        match &chart(figure).marks[i] {
            Mark::Dots { points, names, .. } => (points, names),
            other => panic!("{other:?}"),
        }
    }

    fn trend(figure: &Figure) -> &Line {
        match chart(figure).marks.last() {
            Some(Mark::Line(line)) => line,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_trend_is_the_same_as_in_scipy() {
        let (sql, says) = expected("trend");
        let got = figure(&sql, "points, across = \"x\", of = \"y\", trend = true").expect("points");
        let says = |name: &str| says[name].as_f64().expect(name);
        assert_eq!(got.now[0].name, "y for each 1 more x");
        let Val::Number(slope) = got.now[0].value else {
            panic!("no number")
        };
        assert!(close(slope, says("slope")));
        for (x, y) in &trend(&got).points {
            assert!(close(
                y.expect("a number"),
                says("intercept") + says("slope") * x
            ));
        }
        assert!(trend(&got).is_guide);
    }

    #[test]
    fn each_point_has_its_name_and_its_group() {
        let sql = "FROM (VALUES (1, 2, 'a', 'Mon'), (2, 3, 'b', 'Tue'), (3, NULL, 'a', 'Wed'),
                   (4, 5, 'a', NULL)) AS t(x, y, g, d)";
        let show = "points, across = \"x\", of = \"y\", by = \"g\", name = \"d\"";
        let got = figure(sql, show).expect("points");
        assert_eq!(
            dots(&got, 0),
            (
                &[(1.0, 2.0), (4.0, 5.0)][..],
                &["Mon".to_owned(), String::new()][..]
            )
        );
        assert_eq!(dots(&got, 1).0, [(2.0, 3.0)]);
        let days = "SELECT 1 AS x, 2 AS y, DATE '2026-01-05' AS d";
        let got = figure(days, "points, across = \"x\", of = \"y\", name = \"d\"").expect("points");
        assert_eq!(dots(&got, 0).1, ["5 January 2026"]);
        let got = figure(sql, show).expect("points");
        assert_eq!(got.about, "y by x, 3 points");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn of_very_many_the_same_ones_come_each_time() {
        let sql = "SELECT i AS x, i * 2 AS y FROM range(25000) AS r(i)";
        let show = "points, across = \"x\", of = \"y\", trend = true";
        let got = figure(sql, show).expect("points");
        assert_eq!(dots(&got, 0).0.len(), 20_000);
        assert_eq!(got.left_out, ["20,000 of 25,000 points shown"]);
        assert_eq!(got.now[0].value, Val::Number(2.0));
        assert_eq!(figure(sql, show).expect("again"), got);
    }

    #[test]
    fn a_trend_over_days_is_for_each_day() {
        let sql = "SELECT DATE '2026-01-01' + i::INTEGER AS d, i * 3 AS y FROM range(9) AS r(i)";
        let got = figure(sql, "points, across = \"d\", of = \"y\", trend = true").expect("points");
        assert_eq!(got.now[0].name, "y for each day");
        let Val::Number(slope) = got.now[0].value else {
            panic!("no number")
        };
        assert!(close(slope, 3.0), "{slope}");
    }

    #[test]
    fn a_trend_needs_two_places() {
        let show = "points, across = \"x\", of = \"y\", trend = true";
        for one in [
            "SELECT 1 AS x, 2 AS y",
            "SELECT 1 AS x, i AS y FROM range(3) AS r(i)",
        ] {
            let got = figure(one, show).expect("points");
            assert_eq!(
                got.left_out,
                ["no trend, because all points are at one place"]
            );
        }
        let none = figure("SELECT 1 AS x, 2 AS y WHERE false", show).expect("nothing");
        assert!(why_nothing(&none).starts_with("There is nothing"));
    }

    #[test]
    fn a_trend_over_words_is_said_to_be_missing() {
        let sql = "FROM (VALUES ('a', 2), ('b', 3)) AS t(x, y)";
        let got = figure(sql, "points, across = \"x\", of = \"y\", trend = true").expect("points");
        assert_eq!(
            got.left_out,
            ["no trend, because `x` has no numbers or dates"]
        );
        assert!(got.now.is_empty());
    }

    /// The page needs them in this order, and takes longer to make it.
    #[test]
    fn points_come_from_left_to_right() {
        let sql = "SELECT (i * 7919) % 101 AS x, i AS y FROM range(100) AS r(i)";
        let got = figure(sql, "points, across = \"x\", of = \"y\"").expect("points");
        assert!(dots(&got, 0).0.is_sorted());
    }
}
