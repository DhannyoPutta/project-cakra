//! How an amount goes on, filled down to nothing, also for several groups on each other.

use super::bar_chart::{NOTHING, series_of};
use super::figure::{Axis, Body, Chart, Figure, Line, Mark, Series, Stand};
use super::line_chart::ends;
use super::reading::{Reading, counted};
use super::rows::{Rows, Scale, TAKE, Wanted, described, number_of, rows};
use super::{FROM, Group, Part, Setting, Show, Takes, look};
use crate::duck::draw::{MOST, shape};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "area_chart",
    title: "Area chart",
    group: Group::Time,
    about: "A line that is filled down to 0, or one area for each group on top of each other. Take \
            it for amounts over time that add up, such as cups of each drink. To compare groups \
            with each other, `line_chart` is easier to read.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column that goes from left to right, mostly days",
        ),
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one area each. A group without a value at a place counts \
             as 0 there",
        ),
        TAKE,
        Setting::free(
            "groups",
            Takes::OneOf {
                words: &["stacked", "shares"],
            },
            "whether the groups stand on each other as they are, or as shares of 100%",
        ),
    ],
    example: r#"show = { part = "area_chart", from = "sales", across = "day", of = "cups", by = "drink", groups = "stacked" }"#,
    looks: &[look::AXES, look::LINES, &["order"]],
    clash,
    count,
};

fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    let is_sum = matches!(show.text("take"), None | Some("sum"));
    if has("groups") && !has("by") {
        return Some("has `groups`, and for these it needs `by`, the column with the groups");
    }
    if has("by") && !is_sum {
        return Some("can only put sums on each other. Leave out `take`, or use `line_chart`");
    }
    None
}

/// One place of one group: where, which group, the number and its rows.
type Place = (f64, usize, Option<f64>, u64);

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let has_groups = reading.has("by");
    let rows = rows(
        reading,
        Wanted {
            across: Some("across"),
            by: has_groups.then_some("by"),
            of: Some("of"),
            scale: Scale::TimeAndNumbers,
            ..Wanted::NONE
        },
    )?;
    let Some(ends) = ends(reading, &rows)? else {
        return Ok(Figure::nothing(NOTHING));
    };
    let take = reading.word("take");
    let what = described(Some(&reading.column("of")?.name), Some(take));
    let names = series_of(&rows, &what);
    let (places, missing) = places(reading, &rows, take, ends, names.len())?;
    let mut left_out = rows.left_out();
    if has_groups && missing > 0 {
        left_out.push(match missing {
            1 => "1 missing value counts as 0".to_owned(),
            _ => format!("{} count as 0", counted(missing, "", "missing values")),
        });
    }
    let marks = (0..names.len()).map(|series| {
        let own = places.iter().filter(|(_, group, ..)| *group == series);
        let (points, counts) = own.map(|&(at, _, value, rows)| ((at, value), rows)).unzip();
        Mark::Line(Line {
            series,
            points,
            // Of a sum nobody asks from how many rows it is, but of an average.
            rows: if take == "sum" { Vec::new() } else { counts },
            is_filled: true,
            ..Line::default()
        })
    });
    let marks = marks.collect();
    let by = match has_groups {
        true => format!(" by {}", reading.column("by")?.name),
        false => String::new(),
    };
    let stand = match (has_groups, reading.word("groups")) {
        (false, _) => Stand::Beside,
        (true, "shares") => Stand::Shares,
        _ => Stand::Stacked,
    };
    Ok(Figure {
        about: format!("{what}{by}"),
        left_out,
        body: Body::Chart(Chart {
            bars: stand,
            marks,
            ..Chart::new(rows.across, Axis::number(None, None), Series::all(&names))
        }),
        now: Vec::new(),
    })
}

/// Every group at every place, because areas stand on each other only where all of them have a
/// value. Also how many of these were not there. A place where no group has one is a gap.
fn places(
    reading: &Reading<'_>,
    rows: &Rows,
    take: &str,
    ends: (f64, f64),
    groups: usize,
) -> Result<(Vec<Place>, u64), Failure> {
    let own = format!(
        "SELECT p, s, {} AS v, count(n) AS c FROM ({}) GROUP BY p, s",
        number_of(take),
        rows.placed()
    );
    let (least, missing) = reading.one(
        &format!(
            "SELECT min(least), sum({groups} - there)::UBIGINT FROM (
                 SELECT min(v) AS least, count(v) AS there FROM ({own}) GROUP BY p
             ) WHERE there > 0"
        ),
        |row| Ok((row.get::<_, Option<f64>>(0)?, row.get::<_, Option<u64>>(1)?)),
    )?;
    let has_groups = !rows.groups.is_empty();
    if has_groups && least.is_some_and(|least| least < 0.0) {
        return Err(Failure::new(
            "areas on each other need numbers that are not below zero. Use `line_chart`",
        ));
    }
    let totals = format!("SELECT p AS x, sum(v) AS n0 FROM ({own}) GROUP BY p");
    let all: u64 = reading.one(&format!("SELECT count(*) FROM ({totals})"), |row| {
        row.get(0)
    })?;
    // Of many places, those that make a difference for all groups together.
    let shown = match all > MOST {
        true => format!("SELECT DISTINCT x FROM ({})", shape(&totals, ends)),
        false => format!("SELECT x FROM ({totals})"),
    };
    let sql = format!(
        "WITH shown AS ({shown}), own AS ({own})
         SELECT x, g, v, coalesce(c, 0), count(v) OVER (PARTITION BY x)
         FROM shown CROSS JOIN range({groups}) AS r(g) LEFT JOIN own ON p = x AND s = g
         ORDER BY x, g"
    );
    let places = reading.all(&sql, |row| {
        let value: Option<f64> = row.get(2)?;
        let is_gap = row.get::<_, u64>(4)? == 0;
        let value = value.or((!is_gap).then_some(0.0));
        Ok((row.get(0)?, row.get::<_, usize>(1)?, value, row.get(3)?))
    })?;
    Ok((places, missing.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Line, Mark, Stand};

    fn lines(figure: &Figure) -> Vec<&Line> {
        let marks = chart(figure).marks.iter();
        marks
            .map(|mark| match mark {
                Mark::Line(line) => line,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    fn values(line: &Line) -> Vec<Option<f64>> {
        line.points.iter().map(|(_, value)| *value).collect()
    }

    #[test]
    fn it_adds_up_like_pandas_and_counts_missing_ones_as_0() {
        let (sql, says) = expected("area_chart");
        let show = "area_chart, across = \"day\", of = \"cups\", by = \"drink\"";
        let got = figure(&sql, show).expect("areas");
        assert_eq!(chart(&got).bars, Stand::Stacked);
        for (line, series) in lines(&got).into_iter().zip(&chart(&got).series) {
            let all = numbers(&says["sums"][&series.name]);
            assert_eq!(line.points.len(), all.len());
            for (one, other) in values(line).into_iter().zip(all) {
                assert!(close(one.expect("a number"), other), "{}", series.name);
            }
        }
        let missing = says["missing"].as_u64().expect("missing");
        assert_eq!(
            got.left_out,
            [format!("{missing} missing values count as 0")]
        );
        let shares = figure(&sql, &format!("{show}, groups = \"shares\"")).expect("shares");
        assert_eq!(chart(&shares).bars, Stand::Shares);
    }

    #[test]
    fn one_area_can_go_below_0_and_has_gaps() {
        let sql = "FROM (VALUES (1, 2.0), (1, 4.0), (2, NULL), (3, -1.0)) AS t(x, n)";
        let got = figure(sql, "area_chart, across = \"x\", of = \"n\"").expect("an area");
        assert_eq!(values(lines(&got)[0]), [Some(6.0), None, Some(-1.0)]);
        assert_eq!(chart(&got).bars, Stand::Beside);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        let average = "area_chart, across = \"x\", of = \"n\", take = \"average\"";
        let got = figure(sql, average).expect("an area");
        assert_eq!(lines(&got)[0].rows, [2, 0, 1]);
        assert_eq!(got.about, "average n");
    }

    #[test]
    fn a_place_where_no_group_has_a_value_is_a_gap() {
        let sql =
            "FROM (VALUES (1, 'a', 2), (1, 'b', 3), (2, 'a', NULL), (3, 'b', 4)) AS t(x, g, n)";
        let got = figure(sql, "area_chart, across = \"x\", of = \"n\", by = \"g\"").expect("areas");
        assert_eq!(values(lines(&got)[0]), [Some(2.0), None, Some(0.0)]);
        assert_eq!(values(lines(&got)[1]), [Some(3.0), None, Some(4.0)]);
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "1 missing value counts as 0"
            ]
        );
    }

    #[test]
    fn many_places_are_the_same_for_all_groups() {
        let sql = "SELECT i // 2 AS x, i % 2 AS g, CASE WHEN i = 8642 THEN 900 ELSE 1 END AS n
                   FROM range(20000) AS r(i)";
        let got = figure(sql, "area_chart, across = \"x\", of = \"n\", by = \"g\"").expect("areas");
        let [one, other] = &lines(&got)[..] else {
            panic!("two areas")
        };
        assert!(one.points.len() <= 1000, "{}", one.points.len());
        assert!(one.points.contains(&(4321.0, Some(900.0))));
        let places = |line: &Line| line.points.iter().map(|(at, _)| *at).collect::<Vec<_>>();
        assert_eq!(places(one), places(other));
        assert!(got.left_out.is_empty());
    }

    #[test]
    fn what_cannot_be_drawn_is_said() {
        let sql = "SELECT 1 AS x, -1 AS n, 'g' AS g";
        for (show, why) in [
            (
                "area_chart, across = \"x\", of = \"n\", by = \"g\"",
                "need numbers that are not below zero. Use `line_chart`",
            ),
            (
                "area_chart, across = \"x\", of = \"n\", groups = \"shares\"",
                "it needs `by`",
            ),
            (
                "area_chart, across = \"x\", of = \"n\", by = \"g\", take = \"median\"",
                "can only put sums on each other",
            ),
        ] {
            let got = figure(sql, show).expect_err(show);
            assert!(got.contains(why), "{show}: {got}");
        }
        let one = figure(sql, "area_chart, across = \"x\", of = \"n\"").expect("one row");
        assert_eq!(values(lines(&one)[0]), [Some(-1.0)]);
        for none in [
            "SELECT 1 AS x, 1 AS n, 'g' AS g WHERE false",
            "SELECT 1 AS x, NULL::INTEGER AS n, 'g' AS g",
        ] {
            let got =
                figure(none, "area_chart, across = \"x\", of = \"n\", by = \"g\"").expect("none");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
    }
}
