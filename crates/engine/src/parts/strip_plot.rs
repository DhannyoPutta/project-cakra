//! Every row of a group as a point.

use super::bar_chart::NOTHING;
use super::curves;
use super::figure::{Answers, Axis, Body, Chart, Figure, Mark, Said, Series, Spread, Style};
use super::reading::{Reading, counted};
use super::rows::{Wanted, rows};
use super::scatter_plot::MOST;
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "strip_plot",
    title: "Strip plot",
    group: Group::Spread,
    about: "Every row as a point above its group, with a line at the median. The points are spread \
            a little to the sides, which means nothing, so that they do not hide each other. Take \
            it if there are few rows, or if single ones matter.",
    settings: &[
        FROM,
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups. Without it, all points are in one",
        ),
    ],
    example: r#"show = { part = "strip_plot", from = "visits", of = "minutes", by = "day" }"#,
    looks: &[look::AXES, look::POINTS, &["order"]],
    clash: NO_CLASH,
    count,
};

const MOST_GROUPS: u64 = 30;
/// So far a point can stand beside the middle of its group, where 1 is from one group to the next.
const SIDE: f64 = 0.27;
/// The golden ratio. Going on by it each time spreads any number of points evenly.
const GOLDEN: f64 = 0.618_033_988_749_894_9;

/// Which columns say where a point stands.
pub(super) fn wanted<'a>(reading: &Reading<'_>) -> Wanted<'a> {
    Wanted {
        across: reading.has("by").then_some("by"),
        of: Some("of"),
        most_places: MOST_GROUPS,
        ..Wanted::NONE
    }
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(reading, wanted(reading))?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    let numbers = format!(
        "SELECT CAST(p AS INTEGER) AS k, n FROM ({}) WHERE n IS NOT NULL",
        rows.placed()
    );
    let all = rows.all - rows.empty;
    let shown = match all > MOST {
        true => format!("FROM ({numbers}) USING SAMPLE reservoir({MOST} ROWS) REPEATABLE (1)"),
        false => numbers.clone(),
    };
    let mut points = reading
        .all(
            &format!("SELECT k, n FROM ({shown}) ORDER BY k, n"),
            |row| Ok((row.get::<_, u32>(0)?, row.get::<_, f64>(1)?)),
        )?
        .into_iter()
        .scan((0, 0), |(group, before), (own, value)| {
            (*group, *before) = if own == *group {
                (own, *before + 1)
            } else {
                (own, 1)
            };
            Some((f64::from(own) + side(*before - 1), value))
        })
        .collect::<Vec<_>>();
    // The page needs them from left to right.
    points.sort_by(|one, other| one.partial_cmp(other).unwrap_or(std::cmp::Ordering::Equal));
    let (_, groups) = curves::groups(reading, &numbers, 1.0)?;
    let middles = groups.iter().map(|own| Spread {
        at: own.group as f64,
        low: own.median,
        from: own.median,
        middle: own.median,
        to: own.median,
        high: own.median,
        far: Vec::new(),
        curve: Vec::new(),
        said: vec![
            Said::rows("Rows", own.rows),
            Said::number("Median", own.median),
        ],
    });
    let middles = middles.collect();
    let mut left_out = rows.left_out();
    if all > MOST {
        left_out.push(format!(
            "{} of {} shown",
            counted(MOST, "", "").trim_end(),
            counted(all, "point", "points")
        ));
    }
    let (across, by) = match reading.has("by") {
        true => (rows.across, format!(" by {}", reading.column("by")?.name)),
        false => (Axis::words(vec![of.clone()]), String::new()),
    };
    Ok(Figure {
        about: format!(
            "{of}{by}, {}, the line is the median",
            counted(all, "row", "rows")
        ),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks: vec![
                Mark::Dots {
                    series: 0,
                    points,
                    names: Vec::new(),
                    said: Vec::new(),
                },
                Mark::Boxes {
                    series: 0,
                    boxes: middles,
                    style: Style::Middle,
                },
            ],
            ..Chart::new(
                across,
                Axis::number(None, None),
                Series::all(std::slice::from_ref(of)),
            )
        }),
        now: Vec::new(),
    })
}

/// Without chance, so that a point is where it was before. The first one is in the middle, and
/// those with nearly the same number, which come one after the other, stand far from each other.
fn side(before: u32) -> f64 {
    ((f64::from(before) * GOLDEN + 0.5).fract() - 0.5) * 2.0 * SIDE
}

#[cfg(test)]
mod tests {
    use super::side;
    use crate::parts::testing::{chart, close, expected, figure, numbers, row, why_nothing};
    use crate::parts::{Figure, Mark, Said, Spread};

    const SHOW: &str = "strip_plot, of = \"n\", by = \"g\"";

    fn dots(figure: &Figure) -> &[(f64, f64)] {
        match &chart(figure).marks[0] {
            Mark::Dots { points, .. } => points,
            other => panic!("{other:?}"),
        }
    }

    fn middles(figure: &Figure) -> &[Spread] {
        match &chart(figure).marks[1] {
            Mark::Boxes { boxes, .. } => boxes,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_row_is_there_and_the_line_is_the_median() {
        let (sql, says) = expected("violin_plot");
        let got = figure(&sql, "strip_plot, of = \"minutes\", by = \"day\"").expect("points");
        assert_eq!(dots(&got).len(), 120);
        for (one, says) in middles(&got)
            .iter()
            .zip(says["days"].as_array().expect("days"))
        {
            assert!(close(one.middle, numbers(&says["ends"])[2]));
        }
        assert_eq!(
            got.about,
            "minutes by day, 120 rows, the line is the median"
        );
        assert!(dots(&got).is_sorted());
    }

    #[test]
    fn a_point_stays_where_it_is_and_near_its_group() {
        let sql = "SELECT 'g' || (i % 3) AS g, i % 5 AS n FROM range(300) AS r(i)";
        let got = figure(sql, SHOW).expect("points");
        assert_eq!(figure(sql, SHOW).expect("again"), got);
        assert!(
            dots(&got)
                .iter()
                .all(|(at, _)| (at - at.round()).abs() <= 0.27)
        );
        // Those with the same number do not hide each other.
        let mut same: Vec<f64> = dots(&got)
            .iter()
            .filter(|(at, n)| at.round() == 0.0 && *n == 0.0)
            .map(|(at, _)| *at)
            .collect();
        same.sort_by(f64::total_cmp);
        assert_eq!(same.len(), 20);
        assert!(
            same.windows(2).all(|two| two[1] - two[0] > 0.005),
            "{same:?}"
        );
        assert_eq!(side(0), 0.0);
    }

    #[test]
    fn little_and_much_data_is_said() {
        let one = figure(
            "FROM (VALUES (-5), (NULL)) AS t(n)",
            "strip_plot, of = \"n\"",
        );
        let one = one.expect("a point");
        assert_eq!(dots(&one), [(0.0, -5.0)]);
        assert_eq!(one.left_out, ["1 row without a value left out"]);
        let many = "SELECT i % 2 AS g, i AS n FROM range(25000) AS r(i)";
        let got = figure(many, SHOW).expect("points");
        assert_eq!(dots(&got).len(), 20_000);
        assert_eq!(got.left_out, ["20,000 of 25,000 points shown"]);
        // The median is that of all rows.
        assert_eq!(middles(&got)[0].middle, 12_499.0);
        let none = figure("SELECT 1 AS n, 1 AS g WHERE false", SHOW).expect("nothing");
        assert!(why_nothing(&none).starts_with("There is nothing"));
        let groups = "SELECT i AS g, 1 AS n FROM range(31) AS r(i)";
        let why = figure(groups, SHOW).expect_err("too many");
        assert!(why.contains("there is room for 30"), "{why}");
    }

    #[test]
    fn a_point_says_what_else_its_row_has() {
        let sql =
            "FROM (VALUES ('a', 1, 'Ana'), ('b', 2, 'Ben'), ('b', 2.5, 'Cem')) AS t(g, n, who)";
        let got = figure(sql, SHOW).expect("points");
        let ben = dots(&got).iter().find(|(_, value)| *value == 2.0);
        let (at, value) = *ben.expect("a point");
        assert_eq!(
            row(sql, SHOW, (at, value)).expect("a row"),
            [Said::words("who", "Ben")]
        );
        // Without groups, the group is one of the other columns.
        let all = row(sql, "strip_plot, of = \"n\"", (0.1, 2.5)).expect("a row");
        assert_eq!(all, [Said::words("g", "b"), Said::words("who", "Cem")]);
    }
}
