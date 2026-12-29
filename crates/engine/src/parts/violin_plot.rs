//! How the numbers of each group spread, as a shape on both sides.

use super::bar_chart::NOTHING;
use super::curves::{self, SMOOTH};
use super::figure::{Axis, Body, Chart, Figure, Kind, Mark, Series, Spread, Style};
use super::reading::Reading;
use super::rows::{Wanted, rows};
use super::{FROM, Group, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "violin_plot",
    title: "Violin plot",
    group: Group::Spread,
    about: "A shape for each group that is wide where many of its numbers are, with the median and \
            the middle half. Take it instead of `box_plot` if groups can have more than one peak.",
    settings: &[
        FROM,
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one shape each. Without it, there is one",
        ),
        SMOOTH,
    ],
    example: r#"show = { part = "violin_plot", from = "visits", of = "minutes", by = "day" }"#,
    looks: &[look::AXES, &["order"]],
    clash: curves::clash,
    count,
};

const MOST: u64 = 30;
const POINTS: u32 = 100;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(
        reading,
        Wanted {
            across: reading.has("by").then_some("by"),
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
    let (_, all) = curves::groups(reading, &numbers, smooth)?;
    // Only from the smallest number to the largest, because there are none beyond.
    let wanted: Vec<_> = all
        .iter()
        .map(|own| match own.wide {
            Some(_) => (own, curves::between(own, POINTS)),
            None => (own, Vec::new()),
        })
        .collect();
    let heights = curves::curves(reading, &numbers, &wanted)?;
    let boxes = wanted.iter().zip(heights).map(|((own, places), heights)| {
        let highest = heights.iter().copied().fold(0.0, f64::max);
        let wide = heights.iter().map(|height| height / highest);
        Spread {
            at: own.group as f64,
            low: own.least,
            from: own.from,
            middle: own.median,
            to: own.to,
            high: own.most,
            far: Vec::new(),
            curve: places.iter().copied().zip(wide).collect(),
            said: own.said(),
        }
    });
    let boxes = boxes.collect();
    let (across, by) = match reading.has("by") {
        true => (
            rows.across.clone(),
            format!(" by {}", reading.column("by")?.name),
        ),
        false => (Axis::words(vec![of.clone()]), String::new()),
    };
    let mut left_out = rows.left_out();
    if let Kind::Words { words } = &across.kind {
        left_out.extend(curves::without(&all, words));
    }
    Ok(Figure {
        about: format!("{of}{by}, wider means more rows"),
        left_out,
        body: Body::Chart(Chart {
            marks: vec![Mark::Boxes {
                series: 0,
                boxes,
                style: Style::Violin,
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
    use crate::parts::{Figure, Mark, Spread};

    fn boxes(figure: &Figure) -> &[Spread] {
        match &chart(figure).marks[0] {
            Mark::Boxes { boxes, .. } => boxes,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_is_as_wide_as_the_curve_of_scipy() {
        let (sql, says) = expected("violin_plot");
        let got = figure(&sql, "violin_plot, of = \"minutes\", by = \"day\"").expect("violins");
        for (one, says) in boxes(&got)
            .iter()
            .zip(says["days"].as_array().expect("days"))
        {
            let ours = [one.low, one.from, one.middle, one.to, one.high];
            for (ours, theirs) in ours.into_iter().zip(numbers(&says["ends"])) {
                assert!(close(ours, theirs), "{ours} {theirs}");
            }
            let wide = numbers(&says["wide"]);
            assert_eq!(one.curve.len(), wide.len());
            for ((_, ours), theirs) in one.curve.iter().zip(wide) {
                assert!((ours - theirs).abs() <= 1e-3 * theirs, "{ours} {theirs}");
            }
        }
    }

    #[test]
    fn a_group_with_one_number_has_only_its_middle() {
        let sql = "FROM (VALUES ('a', -5), ('b', 1), ('b', 2), ('a', NULL)) AS t(g, n)";
        let got = figure(sql, "violin_plot, of = \"n\", by = \"g\"").expect("violins");
        assert!(boxes(&got)[0].curve.is_empty());
        assert_eq!(boxes(&got)[0].middle, -5.0);
        assert_eq!(boxes(&got)[1].curve.len(), 101);
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "no curve for a, because it has only one number"
            ]
        );
        let none = figure("SELECT 1 AS n WHERE false", "violin_plot, of = \"n\"").expect("nothing");
        assert!(why_nothing(&none).starts_with("There is nothing"));
        let many = "SELECT i AS g, 1 AS n FROM range(31) AS r(i)";
        let why = figure(many, "violin_plot, of = \"n\", by = \"g\"").expect_err("too many");
        assert!(why.contains("there is room for 30"), "{why}");
    }
}
