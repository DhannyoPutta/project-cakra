//! Where most numbers of each group are.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Mark, Said, Series, Spread, Style, Val};
use super::reading::{Reading, counted};
use super::rows::{Wanted, rows};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "box_plot",
    title: "Box plot",
    group: Group::Spread,
    about: "Where most numbers of each group are: the box holds the middle half, with a line at the \
            median, and numbers far away are points. Take it to compare how spread out groups are, \
            and not only their averages.",
    settings: &[
        FROM,
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one box each. Without it, there is one box",
        ),
    ],
    example: r#"show = { part = "box_plot", from = "visits", of = "minutes", by = "day" }"#,
    looks: &[look::AXES, &["order"]],
    clash: NO_CLASH,
    count,
};

const MOST_BOXES: u64 = 30;
/// Points far away of one box. The farthest ones matter most.
const MOST_FAR: usize = 100;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(
        reading,
        Wanted {
            across: reading.has("by").then_some("by"),
            of: Some("of"),
            most_places: MOST_BOXES,
            ..Wanted::NONE
        },
    )?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    // The lines end at the last number within one and a half times the box, as everywhere, but
    // not inside of it.
    let near = format!(
        "WITH rows AS (SELECT p, n FROM ({}) WHERE n IS NOT NULL), boxes AS (
             SELECT p, count(*) AS c, quantile_cont(n, 0.25) AS a, quantile_cont(n, 0.5) AS m,
                    quantile_cont(n, 0.75) AS b
             FROM rows GROUP BY p
         ), near AS (
             SELECT p, n, c, a, m, b,
                    n BETWEEN a - 1.5 * (b - a) AND b + 1.5 * (b - a) AS is_near
             FROM rows JOIN boxes USING (p)
         )",
        rows.placed()
    );
    let mut boxes = reading.all(
        &format!(
            "{near} SELECT p, any_value(c), any_value(a), any_value(m), any_value(b),
                    least(min(n) FILTER (is_near), any_value(a)),
                    greatest(max(n) FILTER (is_near), any_value(b)),
                    count(*) FILTER (NOT is_near)
             FROM near GROUP BY p ORDER BY p"
        ),
        |row| {
            let (count, from, to): (u64, f64, f64) = (row.get(1)?, row.get(2)?, row.get(4)?);
            let far: u64 = row.get(7)?;
            let middle = row.get(3)?;
            let mut said = vec![
                Said::number("Median", middle),
                Said {
                    name: "Middle half".to_owned(),
                    value: Val::Range { from, to },
                },
                Said::rows("Rows", count),
            ];
            if far > 0 {
                said.push(Said::rows("Far away", far));
            }
            Ok((
                Spread {
                    at: row.get(0)?,
                    low: row.get(5)?,
                    from,
                    middle,
                    to,
                    high: row.get(6)?,
                    far: Vec::new(),
                    curve: Vec::new(),
                    said,
                },
                far,
            ))
        },
    )?;
    let far = reading.all(
        &format!(
            "{near} SELECT p, n FROM near WHERE NOT is_near
             QUALIFY row_number() OVER (PARTITION BY p ORDER BY abs(n / 2 - m / 2) DESC, n) <= {MOST_FAR}
             ORDER BY p, n"
        ),
        |row| Ok((row.get::<_, f64>(0)?, row.get(1)?)),
    )?;
    for (place, number) in far {
        if let Some((one, _)) = boxes.iter_mut().find(|(one, _)| one.at == place) {
            one.far.push(number);
        }
    }
    let hidden: u64 = boxes
        .iter()
        .map(|(one, far)| far - one.far.len() as u64)
        .sum();
    let mut left_out = rows.left_out();
    if hidden > 0 {
        left_out.push(format!(
            "{} far away not shown",
            counted(hidden, "more point", "more points")
        ));
    }
    let of = &reading.column("of")?.name;
    let (across, by) = match reading.has("by") {
        true => (rows.across, format!(" by {}", reading.column("by")?.name)),
        false => (Axis::words(vec![of.clone()]), String::new()),
    };
    Ok(Figure {
        about: format!("{of}{by}, the box holds the middle half"),
        left_out,
        body: Body::Chart(Chart {
            marks: vec![Mark::Boxes {
                series: 0,
                style: Style::Box,
                boxes: boxes.into_iter().map(|(one, _)| one).collect(),
            }],
            ..Chart::new(
                across,
                Axis::number(None, None),
                Series::all(std::slice::from_ref(of)),
            )
        }),
        now: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Mark, Spread, Val};

    fn boxes(figure: &Figure) -> &[Spread] {
        match &chart(figure).marks[0] {
            Mark::Boxes { boxes, .. } => boxes,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_says_the_same_as_matplotlib() {
        let (sql, says) = expected("box_plot");
        let got = figure(&sql, "box_plot, of = \"minutes\", by = \"day\"").expect("boxes");
        assert_eq!(
            boxes(&got).len(),
            says["boxes"].as_array().expect("boxes").len()
        );
        for (one, says) in boxes(&got)
            .iter()
            .zip(says["boxes"].as_array().expect("boxes"))
        {
            let ours = [one.low, one.from, one.middle, one.to, one.high];
            for (ours, theirs) in ours.into_iter().zip(numbers(&says["ends"])) {
                assert!(close(ours, theirs), "{ours} {theirs}");
            }
            assert_eq!(one.far, numbers(&says["far"]));
        }
    }

    #[test]
    fn one_box_without_groups_and_one_number_is_enough() {
        let got =
            figure("FROM (VALUES (5), (NULL)) AS t(n)", "box_plot, of = \"n\"").expect("a box");
        let one = &boxes(&got)[0];
        assert_eq!([one.low, one.from, one.middle, one.to, one.high], [5.0; 5]);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        assert_eq!(one.said[1].value, Val::Range { from: 5.0, to: 5.0 });
        let none = figure("SELECT 1 AS n WHERE false", "box_plot, of = \"n\"").expect("nothing");
        assert!(why_nothing(&none).starts_with("There is nothing"));
    }

    #[test]
    fn of_many_far_away_the_farthest_are_drawn() {
        let sql = "SELECT CASE WHEN i < 1000 THEN i % 10 ELSE -i END AS n FROM range(1150) AS r(i)";
        let got = figure(sql, "box_plot, of = \"n\"").expect("a box");
        let far = &boxes(&got)[0].far;
        assert_eq!((far.len(), far[0]), (100, -1149.0));
        assert_eq!(got.left_out, ["50 more points far away not shown"]);
        let many = "SELECT i AS g, 1 AS n FROM range(31) AS r(i)";
        let why = figure(many, "box_plot, of = \"n\", by = \"g\"").expect_err("too many");
        assert!(why.contains("there is room for 30"), "{why}");
    }

    /// With few rows, the quarter lies between two numbers, and the next one may be far away.
    #[test]
    fn a_line_never_ends_inside_the_box() {
        for (sql, high) in [
            ("FROM (VALUES (0), (0), (0), (1), (100)) AS t(n)", 1.0),
            ("FROM (VALUES (1), (1), (1), (10)) AS t(n)", 3.25),
        ] {
            let got = figure(sql, "box_plot, of = \"n\"").expect("a box");
            let one = &boxes(&got)[0];
            assert!(one.low <= one.from && one.to <= one.high, "{one:?}");
            assert_eq!(one.high, high, "{sql}");
        }
    }
}
