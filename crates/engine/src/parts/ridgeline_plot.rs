//! A curve for each group below each other.

use super::bar_chart::NOTHING;
use super::curves::{self, Own, SMOOTH};
use super::figure::{Axis, Body, Chart, Figure, Kind, Mark, Ridge, Series};
use super::reading::Reading;
use super::rows::{Wanted, rows};
use super::{FROM, Group, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "ridgeline_plot",
    title: "Ridgeline plot",
    group: Group::Spread,
    about: "A curve for each group, below each other and a little over each other. Take it to see \
            how the spread moves from group to group, such as from month to month.",
    settings: &[
        FROM,
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::needed(
            "by",
            Takes::Column,
            "the column with the groups, one curve each",
        ),
        SMOOTH,
    ],
    example: r#"show = { part = "ridgeline_plot", from = "visits", of = "minutes", by = "day" }"#,
    looks: &[look::LYING],
    clash: curves::clash,
    count,
};

const MOST: u64 = 30;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(
        reading,
        Wanted {
            across: Some("by"),
            of: Some("of"),
            most_places: MOST,
            ..Wanted::NONE
        },
    )?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    let numbers = format!(
        "SELECT CAST(p AS INTEGER) AS k, n FROM ({}) WHERE n IS NOT NULL",
        rows.placed()
    );
    let smooth = reading.number("smooth").unwrap_or(1.0);
    let (whole, all) = curves::groups(reading, &numbers, smooth)?;
    let mut left_out = rows.left_out();
    if let Kind::Words { words } = &rows.across.kind {
        left_out.extend(curves::without(&all, words));
    }
    let drawn: Vec<&Own> = all.iter().filter(|own| own.wide.is_some()).collect();
    if drawn.is_empty() {
        return Ok(Figure {
            left_out,
            ..Figure::nothing("There is no curve, because it needs several different numbers.")
        });
    }
    let places = curves::places(&whole, &all);
    let ends = (places[0], places[places.len() - 1]);
    left_out.extend(curves::beyond(reading, &numbers, ends)?);
    let wanted: Vec<_> = drawn
        .iter()
        .map(|own| (*own, curves::closer(&places, &[*own])))
        .collect();
    let heights = curves::curves(reading, &numbers, &wanted)?;
    let ridges = wanted
        .iter()
        .zip(heights)
        .map(|((own, places), heights)| Ridge {
            up: own.group,
            points: places.iter().copied().zip(heights).collect(),
            said: own.said(),
        });
    let ridges = ridges.collect();
    Ok(Figure {
        about: format!(
            "{of} by {}, higher means more rows",
            reading.column("by")?.name
        ),
        left_out,
        body: Body::Chart(Chart {
            marks: vec![Mark::Ridges { series: 0, ridges }],
            ..Chart::new(
                Axis::number(Some(ends.0), Some(ends.1)).named(of),
                rows.across,
                Series::all(std::slice::from_ref(of)),
            )
        }),
        now: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Mark, Ridge, Said};

    fn ridges(figure: &Figure) -> &[Ridge] {
        match &chart(figure).marks[0] {
            Mark::Ridges { ridges, .. } => ridges,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_is_the_curve_of_scipy() {
        let (sql, says) = expected("density_plot");
        let got = figure(&sql, "ridgeline_plot, of = \"minutes\", by = \"day\"").expect("ridges");
        assert_eq!(got.about, "minutes by day, higher means more rows");
        for (ridge, name) in ridges(&got).iter().zip(["Mon", "Sun"]) {
            for (place, theirs) in numbers(&says["at"])
                .into_iter()
                .zip(numbers(&says["usual"][name]))
            {
                let found = ridge
                    .points
                    .iter()
                    .find(|(at, _)| (at - place).abs() < 1e-9);
                let ours = found.expect("a place").1;
                assert!(
                    (ours - theirs).abs() <= 1e-3 * theirs + 1e-8,
                    "{ours} {theirs}"
                );
            }
        }
    }

    #[test]
    fn little_and_much_data_is_said() {
        let show = "ridgeline_plot, of = \"n\", by = \"g\"";
        let sql = "FROM (VALUES ('a', -5), ('b', -1), ('b', 2)) AS t(g, n)";
        let got = figure(sql, show).expect("a ridge");
        assert_eq!((ridges(&got).len(), ridges(&got)[0].up), (1, 1));
        assert_eq!(ridges(&got)[0].said[0], Said::number("Median", 0.5));
        assert_eq!(
            got.left_out[0],
            "no curve for a, because it has only one number"
        );
        for none in [
            "SELECT 'a' AS g, 1 AS n WHERE false",
            "SELECT 'a' AS g, NULL::INTEGER AS n",
            "SELECT 'a' AS g, 1 AS n",
        ] {
            let got = figure(none, show).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is no"), "{none}");
        }
        let many = "SELECT i AS g, i AS n FROM range(31) AS r(i)";
        let why = figure(many, show).expect_err("too many");
        assert!(why.contains("there is room for 30"), "{why}");
    }
}
