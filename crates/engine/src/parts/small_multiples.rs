//! A small line chart for each group, so that many of them can be compared.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Colour, Figure, Line, Mark, Series};
use super::line_chart::ends;
use super::reading::Reading;
use super::rows::{
    Parts, Rows, Scale, TAKE_IF_MANY, Wanted, described, largest, names, number_of, parts, position,
};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::duck::draw::in_parts;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "small_multiples",
    title: "Small multiples",
    group: Group::Time,
    about: "A small line chart for each group, all with the same axes, and the newest value beside \
            its name. Take it when more than four or five lines would cover each other.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column that goes from left to right, mostly days",
        ),
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::needed(
            "by",
            Takes::Column,
            "the column with the groups, one chart each. Of more than 12, those with the most rows \
             are shown",
        ),
        TAKE_IF_MANY,
    ],
    example: r#"show = { part = "small_multiples", from = "daily", across = "day", of = "cups", by = "shop" }"#,
    looks: &[look::SPLIT],
    clash: NO_CLASH,
    count,
};

const MOST_CHARTS: usize = 12;
/// Of a longer line, four values of each part come. A small chart is about 100 pixels wide.
const PARTS: u64 = 100;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let by = reading.column("by")?;
    let all = names(reading, by)?;
    let shown = largest(reading, by, &all, MOST_CHARTS)?;
    let wanted = Wanted {
        across: Some("across"),
        of: Some("of"),
        scale: Scale::TimeAndNumbers,
        ..Wanted::NONE
    };
    // A group that is not shown is no row without a value.
    let (is_shown, group) = (position(by, &shown), by.words());
    let place = format!("CASE WHEN {group} IS NOT NULL THEN coalesce({is_shown}, -1) END");
    let rows = Rows::new(
        reading,
        Parts {
            group: (place, shown.clone()),
            ..parts(reading, wanted)?
        },
    )?;
    let own = format!("SELECT * FROM ({}) WHERE s >= 0", rows.placed());
    let rows = Rows { sql: own, ..rows };
    let Some(ends) = ends(reading, &rows)? else {
        return Ok(Figure::nothing(NOTHING));
    };
    let take = reading.show.text("take");
    if take.is_none() {
        rows.refuse_twice(reading, "across")?;
    }
    let lines = lines(reading, &rows, take.unwrap_or("sum"), ends, shown.len())?;
    let marks = lines.into_iter().enumerate().map(|(series, line)| {
        let (points, counts): (Vec<_>, Vec<u64>) = line.into_iter().unzip();
        // Of a sum nobody asks from how many rows it is, but of an average.
        let has_counts = take.is_some_and(|take| take != "sum");
        Mark::Line(Line {
            series,
            points,
            rows: if has_counts { counts } else { Vec::new() },
            ..Line::default()
        })
    });
    let marks = marks.collect();
    let mut left_out = rows.left_out();
    if all.len() > shown.len() {
        left_out.push(super::rows::groups_not_shown(all.len(), shown.len()));
    }
    let what = described(Some(&reading.column("of")?.name), take);
    // A colour for each would say nothing that the names do not say.
    let series = shown.iter().map(|name| Series::new(name, Colour::Blue));
    Ok(Figure {
        about: format!("{what} by {}", by.name),
        left_out,
        body: Body::Chart(Chart {
            is_split: true,
            marks,
            ..Chart::new(
                rows.across,
                Axis::number(None, None).named(&what),
                series.collect(),
            )
        }),
        now: Vec::new(),
    })
}

/// A point with how many rows it is made of.
type Point = ((f64, Option<f64>), u64);

/// The points of each group. If one has too many, every line has only what makes a difference.
fn lines(
    reading: &Reading<'_>,
    rows: &Rows,
    take: &str,
    ends: (f64, f64),
    groups: usize,
) -> Result<Vec<Vec<Point>>, Failure> {
    let own = format!(
        "SELECT p AS x, s, {} AS n0, count(n) AS c FROM ({}) GROUP BY p, s",
        number_of(take),
        rows.placed()
    );
    let most: u64 = reading.one(
        &format!("SELECT max(many) FROM (SELECT count(*) AS many FROM ({own}) GROUP BY s)"),
        |row| row.get(0),
    )?;
    let sql = match most > 4 * PARTS {
        // The first, the last, the lowest and the highest of each part. A part without a number
        // is a gap.
        true => format!(
            "{}, shape AS (
                 SELECT s, unnest([
                     {{'x': min(x), 'n': arg_min(n0, x), 'c': arg_min(c, x)}},
                     {{'x': arg_min(x, n0), 'n': min(n0), 'c': arg_min(c, n0)}},
                     {{'x': arg_max(x, n0), 'n': max(n0), 'c': arg_max(c, n0)}},
                     {{'x': max(x), 'n': arg_max(n0, x), 'c': arg_max(c, x)}}
                 ]) AS one FROM parts WHERE n0 IS NOT NULL GROUP BY s, part
                 UNION ALL
                 SELECT s, {{'x': min(x), 'n': NULL, 'c': 0}} FROM parts
                 GROUP BY s, part HAVING count(n0) = 0
             )
             SELECT DISTINCT s, one.x AS x, one.n, one.c FROM shape ORDER BY s, x",
            in_parts(&own, ends, PARTS)
        ),
        false => format!("SELECT s, x, n0, c FROM ({own}) ORDER BY s, x"),
    };
    let mut lines = vec![Vec::new(); groups];
    for (group, point) in reading.all(&sql, |row| {
        let point = ((row.get(1)?, row.get(2)?), row.get(3)?);
        Ok((row.get::<_, usize>(0)?, point))
    })? {
        lines[group].push(point);
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Line, Mark};

    fn lines(figure: &Figure) -> Vec<&Line> {
        let marks = chart(figure).marks.iter();
        marks
            .map(|mark| match mark {
                Mark::Line(line) => line,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn it_takes_the_same_as_pandas() {
        let (sql, says) = expected("groups");
        let show =
            "small_multiples, across = \"n\", by = \"drink\", of = \"cups\", take = \"average\"";
        let got = figure(&sql, show).expect("charts");
        assert!(chart(&got).is_split);
        for (line, name) in lines(&got).into_iter().zip(&chart(&got).series) {
            let all = numbers(&says["over_n"][&name.name]);
            assert_eq!(line.points.len(), all.len());
            for ((_, one), other) in line.points.iter().zip(all) {
                assert!(close(one.expect("a number"), other), "{}", name.name);
            }
            assert_eq!(line.rows.len(), line.points.len());
        }
        assert_eq!(got.about, "average cups by drink");
    }

    #[test]
    fn twelve_with_the_most_rows_are_shown_in_the_order_of_the_table() {
        // The first group has only one row.
        let sql = "SELECT i AS x, i AS n, CASE WHEN i = 0 THEN 'rare' ELSE 'g' || i % 14 END AS g
                   FROM range(140) AS r(i)";
        let show = "small_multiples, across = \"x\", of = \"n\", by = \"g\"";
        let got = figure(sql, show).expect("charts");
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names.len(), 12);
        assert_eq!(names[..3], ["g1", "g2", "g3"]);
        assert_eq!(got.left_out, ["3 more groups not shown"]);
    }

    #[test]
    fn a_long_line_keeps_its_peak_and_its_gap() {
        let sql =
            "SELECT i AS x, 'a' AS g, CASE WHEN i = 4321 THEN 900 WHEN i < 6000 THEN i % 3 END AS n
                   FROM range(9000) AS r(i)";
        let show = "small_multiples, across = \"x\", of = \"n\", by = \"g\"";
        let got = figure(sql, show).expect("a chart");
        let line = lines(&got)[0];
        assert!(line.points.len() <= 400, "{}", line.points.len());
        assert!(line.points.contains(&(4321.0, Some(900.0))));
        assert!(line.points.contains(&(5999.0, Some(2.0))));
        assert_eq!(line.points.last().map(|(_, value)| *value), Some(None));
        assert!(line.points.is_sorted_by(|one, other| one.0 < other.0));
    }

    #[test]
    fn little_and_wrong_data_is_said() {
        let show = "small_multiples, across = \"x\", of = \"n\", by = \"g\"";
        let one = figure("SELECT 1 AS x, -2 AS n, 'a' AS g", show).expect("one row");
        assert_eq!(lines(&one)[0].points, [(1.0, Some(-2.0))]);
        for none in [
            "SELECT 1 AS x, 1 AS n, 'a' AS g WHERE false",
            "SELECT 1 AS x, NULL::INTEGER AS n, 'a' AS g",
            "SELECT 1 AS x, 1 AS n, NULL::VARCHAR AS g",
        ] {
            let got = figure(none, show).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        let twice = "SELECT 1 AS x, i AS n, 'a' AS g FROM range(2) AS r(i)";
        let why = figure(twice, show).expect_err("twice");
        assert!(why.starts_with("`t` has several rows with the same `x`"));
        let long = format!("SELECT 1 AS x, 1 AS n, '{}' AS g", "long ".repeat(400));
        assert_eq!(
            chart(&figure(&long, show).expect("a chart")).series[0]
                .name
                .len(),
            1000
        );
    }

    #[test]
    fn the_largest_group_is_found_behind_a_thousand_others() {
        let sql = "SELECT i AS x, 1 AS n, CASE WHEN i < 1100 THEN 's' || i ELSE 'BIG' END AS g
                   FROM range(3000) AS r(i)";
        let show = "small_multiples, across = \"x\", of = \"n\", by = \"g\"";
        let got = figure(sql, show).expect("charts");
        let series = &chart(&got).series;
        assert_eq!(series.len(), 12);
        assert_eq!((&series[0].name[..], &series[11].name[..]), ("s0", "BIG"));
        let show = "line_chart, across = \"x\", of = \"n\", by = \"g\"";
        let got = figure(sql, show).expect("lines");
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names[names.len() - 2..], ["BIG", "all others"]);
    }
}
