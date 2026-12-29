//! How numbers spread, as a smooth curve for each group.

use super::bar_chart::{NOTHING, series_of};
use super::curves::{self, Own, SMOOTH};
use super::figure::{Axis, Body, Chart, Figure, Line, Mark, Percent, Said, Series, Val};
use super::reading::{Reading, counted, plain};
use super::rows::{Wanted, rows};
use super::{FROM, Group, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "density_plot",
    title: "Density plot",
    group: Group::Spread,
    about: "Where most numbers of a column are, as a smooth curve, or one for each group. Take it \
            to compare how two or three groups spread. For one group, `histogram` shows the rows \
            as they are.",
    settings: &[
        FROM,
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one curve each",
        ),
        SMOOTH,
    ],
    example: r#"show = { part = "density_plot", from = "visits", of = "minutes", by = "weekend" }"#,
    looks: &[look::AXES, look::LINES, &["order"]],
    clash: curves::clash,
    count,
};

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
    let smooth = reading.number("smooth").unwrap_or(1.0);
    let (whole, all) = curves::groups(reading, &numbers, smooth)?;
    let names = series_of(&rows, of);
    let mut left_out = rows.left_out();
    left_out.extend(curves::without(&all, &names));
    let drawn: Vec<&Own> = all.iter().filter(|own| own.wide.is_some()).collect();
    if drawn.is_empty() {
        return Ok(Figure {
            left_out,
            ..Figure::nothing("There is no curve, because it needs several different numbers.")
        });
    }
    let places = curves::closer(&curves::places(&whole, &all), &drawn);
    let wanted: Vec<_> = drawn.iter().map(|own| (*own, places.clone())).collect();
    let heights = curves::curves(reading, &numbers, &wanted)?;
    let highest = heights.iter().flatten().copied().fold(0.0, f64::max);
    let range = range(highest);
    let ends = (places[0], places[places.len() - 1]);
    left_out.extend(curves::beyond(reading, &numbers, ends)?);
    let marks = drawn.iter().zip(&heights).map(|(own, heights)| {
        let shares: Vec<f64> = heights.iter().map(|height| height * range).collect();
        Mark::Line(Line {
            series: own.group,
            points: places
                .iter()
                .zip(&shares)
                .map(|(at, share)| (*at, Some(share * 100.0)))
                .collect(),
            said: shares.iter().map(|share| said(*share, own.rows)).collect(),
            is_filled: true,
            ..Line::default()
        })
    });
    let marks = marks.collect();
    let (by, whose) = match reading.has("by") {
        true => (format!(" by {}", reading.column("by")?.name), "each group"),
        false => (String::new(), "the rows"),
    };
    let now = match reading.has("by") {
        true => {
            let medians = all
                .iter()
                .map(|own| Said::number(&names[own.group], own.median));
            [Said::words("", "Median")]
                .into_iter()
                .chain(medians)
                .collect()
        }
        false => all[0].said(),
    };
    Ok(Figure {
        about: format!("{of}{by}, share of {whose} in a range of {}", plain(range)),
        left_out,
        body: Body::Chart(Chart {
            percent: Some(Percent::Up),
            marks,
            ..Chart::new(
                Axis::number(None, None).named(of),
                Axis::number(None, None),
                Series::all(&names),
            )
        }),
        now,
    })
}

/// The height of a curve is a share only together with a range: 40% where a range is 1 means that
/// about 40% of the rows are between half below and half above that place. So the range is 1, 10,
/// 0.1 and so on, and narrow enough for the curve to be nearly even in it.
fn range(highest: f64) -> f64 {
    let power = (0.5 / highest).log10().floor() as i32;
    // Not 0.010000000000000002.
    format!("1e{power}").parse().unwrap_or(1.0)
}

/// A percentage always comes with how many that is. The curve only says about how many.
fn said(share: f64, rows: u64) -> Vec<Said> {
    let here = share * rows as f64;
    let all = counted(rows, "", "").trim_end().to_owned();
    let here = match here {
        _ if here > 0.0 && here < 0.5 => format!("under 1 of {all}"),
        _ => format!("about {}of {all}", counted(here.round() as u64, "", "")),
    };
    vec![
        Said {
            name: "Share".to_owned(),
            value: Val::Percent {
                percent: share * 100.0,
            },
        },
        Said::words("Rows", &here),
    ]
}

#[cfg(test)]
mod tests {
    use super::{range, said};
    use crate::parts::testing::{chart, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Line, Mark, Said, Val};

    fn lines(figure: &Figure) -> Vec<&Line> {
        let marks = chart(figure).marks.iter();
        marks
            .map(|mark| match mark {
                Mark::Line(line) => line,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    /// Its value at one of its places.
    fn at(line: &Line, place: f64) -> f64 {
        let found = line.points.iter().find(|(at, _)| (at - place).abs() < 1e-9);
        found
            .and_then(|(_, value)| *value)
            .unwrap_or_else(|| panic!("nothing at {place}"))
    }

    #[test]
    fn it_is_the_curve_of_scipy() {
        for name in ["density_plot", "density_many"] {
            let (sql, says) = expected(name);
            for (smooth, key) in [("", "usual"), (", smooth = 0.5", "half")] {
                let show = format!("density_plot, of = \"minutes\", by = \"day\"{smooth}");
                let got = figure(&sql, &show).expect("curves");
                assert!(got.about.ends_with("in a range of 1"), "{}", got.about);
                let places = numbers(&says["at"]);
                for (line, series) in lines(&got).into_iter().zip(&chart(&got).series) {
                    let all = numbers(&says[key][&series.name]);
                    let highest = all.iter().copied().fold(0.0, f64::max);
                    let end = line.points[line.points.len() - 1].0;
                    let shown = places.iter().zip(all).filter(|(place, _)| **place <= end);
                    assert!(shown.clone().count() > 15);
                    for (place, other) in shown {
                        let one = at(line, *place) / 100.0;
                        // Within 1 part in 1,000 of the curve, also where it is low.
                        let far = (one - other).abs();
                        assert!(
                            far <= 1e-3 * other || far <= 1e-7 * highest,
                            "{name}{smooth} {} at {place}: {one} {other}",
                            series.name
                        );
                    }
                }
            }
        }
    }

    /// The card says "share in a range of 1", so that has to be so.
    #[test]
    fn the_height_is_about_the_share_of_the_rows_in_that_range() {
        let (sql, says) = expected("density_many");
        let got = figure(&sql, "density_plot, of = \"minutes\", by = \"day\"").expect("curves");
        for (line, series) in lines(&got).into_iter().zip(&chart(&got).series) {
            let all = numbers(&says["in_range"][&series.name]);
            for (place, share) in numbers(&says["at"]).into_iter().zip(all) {
                let far = (at(line, place) / 100.0 - share).abs();
                assert!(far < 0.05, "{} at {place}: {far}", series.name);
            }
        }
    }

    #[test]
    fn the_range_fits_to_the_numbers() {
        for (highest, wanted) in [
            (0.4, 1.0),
            (0.04, 10.0),
            (0.5, 1.0),
            (0.6, 0.1),
            (4e-6, 1e5),
        ] {
            assert_eq!(range(highest), wanted, "{highest}");
        }
        assert_eq!(said(0.382, 300)[1], Said::words("Rows", "about 115 of 300"));
        assert_eq!(said(1e-4, 1200)[1], Said::words("Rows", "under 1 of 1,200"));
        let sql = "SELECT 20000 + i * 10 AS n FROM range(1000) AS r(i)";
        let got = figure(sql, "density_plot, of = \"n\"").expect("a curve");
        assert_eq!(got.about, "n, share of the rows in a range of 1000");
        assert_eq!(got.now[0], Said::number("Median", 24_995.0));
        // The area below it is all of the rows.
        let line = lines(&got)[0];
        let step = line.points[1].0 - line.points[0].0;
        let area: f64 = line.points.iter().filter_map(|(_, value)| *value).sum();
        assert!((area / 100.0 * step / 1000.0 - 1.0).abs() < 0.01, "{area}");
    }

    #[test]
    fn a_group_without_different_numbers_has_no_curve() {
        let sql =
            "SELECT 'a' AS g, i AS n FROM range(9) AS r(i) UNION ALL SELECT 'b', 5 FROM range(3)
                   UNION ALL SELECT 'a', NULL";
        let show = "density_plot, of = \"n\", by = \"g\"";
        let got = figure(sql, show).expect("a curve");
        assert_eq!(lines(&got).len(), 1);
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "no curve for b, because all of its numbers are the same"
            ]
        );
        let one = figure("SELECT 'a' AS g, 5 AS n", show).expect("nothing");
        assert!(why_nothing(&one).contains("several different numbers"));
        assert_eq!(
            one.left_out,
            ["no curve for a, because it has only one number"]
        );
        let more = "SELECT i AS g, 5 AS n FROM range(3) AS r(i)";
        let got = figure(more, show).expect("nothing");
        assert_eq!(
            got.left_out,
            ["no curve for 3 groups, because each needs several different numbers"]
        );
        for none in [
            "SELECT 'a' AS g, 1 AS n WHERE false",
            "SELECT 'a' AS g, NULL::INTEGER AS n",
        ] {
            let got = figure(none, show).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
    }

    #[test]
    fn a_far_tail_is_counted_and_nothing_is_below_0_that_cannot_be() {
        let sql =
            "SELECT CASE WHEN i = 0 THEN 1000000 ELSE i % 20 END AS n FROM range(2000) AS r(i)";
        let got = figure(sql, "density_plot, of = \"n\"").expect("a curve");
        let line = lines(&got)[0];
        assert_eq!(line.points[0].0, 0.0);
        assert!(
            got.left_out[0].starts_with("1 row above "),
            "{:?}",
            got.left_out
        );
        let sql = "SELECT i - 50 AS n FROM range(101) AS r(i)";
        let got = figure(sql, "density_plot, of = \"n\"").expect("a curve");
        assert!(lines(&got)[0].points[0].0 < -50.0);
    }

    #[test]
    fn numbers_at_the_edge_of_what_there_is_are_no_mistake() {
        for sql in [
            "FROM (VALUES (-1.7e308), (0.0), (1.7e308)) AS t(n)",
            "SELECT 1e17 + i AS n FROM range(9) AS r(i)",
            "FROM (VALUES (5e-324), (1e-323)) AS t(n)",
            "SELECT 1798000000000000000 + i * 1000000000 AS n FROM range(500) AS r(i)",
            "SELECT i * 1e-9 AS n FROM range(500) AS r(i)",
        ] {
            let got = figure(sql, "density_plot, of = \"n\"")
                .unwrap_or_else(|why| panic!("{sql}: {why}"));
            if let crate::parts::Body::Chart(_) = got.body {
                let line = lines(&got)[0];
                assert!(
                    line.points
                        .iter()
                        .all(|(_, one)| one.is_some_and(f64::is_finite)),
                    "{sql}"
                );
                assert!(
                    line.points.is_sorted_by(|one, other| one.0 < other.0),
                    "{sql}"
                );
            }
        }
        for wrong in ["0", "-1", "11"] {
            let why = figure(
                "SELECT 1 AS n",
                &format!("density_plot, of = \"n\", smooth = {wrong}"),
            );
            assert_eq!(
                why.expect_err(wrong),
                "`density_plot` takes a `smooth` from 0.1 to 10"
            );
        }
    }

    #[test]
    fn the_curve_says_its_share_with_a_count() {
        let sql = "SELECT i % 10 AS n FROM range(300) AS r(i)";
        let got = figure(sql, "density_plot, of = \"n\"").expect("a curve");
        let line = lines(&got)[0];
        let Val::Percent { percent } = line.said[0][0].value else {
            panic!("no share")
        };
        assert_eq!(Some(percent), line.points[0].1);
    }

    #[test]
    fn a_narrow_group_beside_a_wide_one_has_a_curve_too() {
        let sql = "SELECT 'narrow' AS g, 5025 + (i % 21 - 10) / 100 AS n FROM range(1000) r(i)
                   UNION ALL SELECT 'wide', i * 10 FROM range(1000) r(i)";
        let got = figure(sql, "density_plot, of = \"n\", by = \"g\"").expect("a chart");
        let Mark::Line(line) = &chart(&got).marks[0] else {
            panic!("no line")
        };
        // The area below it is that of all rows. The height is in percent of a range.
        let range = 0.1;
        let area: f64 = line
            .points
            .windows(2)
            .map(|two| {
                let high = |i: usize| two[i].1.unwrap_or_default() / 100.0 / range;
                (two[1].0 - two[0].0) * (high(0) + high(1)) / 2.0
            })
            .sum();
        assert!(got.about.ends_with("in a range of 0.1"), "{}", got.about);
        assert!((area - 1.0).abs() < 0.01, "{area}");
    }
}
