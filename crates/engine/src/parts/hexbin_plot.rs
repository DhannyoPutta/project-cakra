//! Where very many points are, with a colour for how many.

use super::bar_chart::NOTHING;
use super::figure::{Answers, Axis, Body, Chart, Figure, Hexagon, Kind, Mark, Ramp, Said};
use super::reading::{Reading, counted};
use super::rows::{DAY, rows};
use super::scatter_plot::WANTED;
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "hexbin_plot",
    title: "Hexbin plot",
    group: Group::Relation,
    about: "Hexagons over two numbers of each row, stronger in colour for more rows. Take it instead of \
            `scatter_plot` if there are so many that they cover each other.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column with numbers or days that goes from left to right",
        ),
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with the numbers that go up",
        ),
    ],
    example: r#"show = { part = "hexbin_plot", from = "hours", across = "temperature", of = "cups" }"#,
    looks: &[&[
        "up", "across", "format", "lines", "areas", "notes", "amounts", "legend", "grid", "height",
    ]],
    clash: NO_CLASH,
    count,
};

/// So many from left to right, and so many double rows. On a card, each is about as wide as high.
const ACROSS: u32 = 24;
const UP: u32 = 6;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(reading, WANTED)?;
    let across = &reading.column("across")?.name;
    if matches!(rows.across.kind, Kind::Words { .. }) {
        return Err(Failure::new(format!(
            "`{}` in `{}` has no numbers or dates. `heatmap` can show groups",
            visible(across),
            visible(&reading.table().called),
        )));
    }
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let there = format!("SELECT p, n FROM ({}) WHERE n IS NOT NULL", rows.placed());
    let ends = reading.one(
        &format!("SELECT min(p), max(p), min(n), max(n) FROM ({there})"),
        |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?]),
    )?;
    let [left, right, low, high] = ends;
    let (left, wide) = steps(left, right, ACROSS);
    // A little wider, so that hardly any point is exactly between two (as in Matplotlib).
    let far = wide * f64::from(ACROSS) * 1e-9;
    let (left, wide) = ((left - far).max(f64::MIN), wide * (1.0 + 2e-9));
    let (low, high) = steps(low, high, UP);
    // Hexagons stand on two grids, one of them half a step beside the other. Each point belongs to
    // the nearest middle of both (as in Matplotlib).
    let hexagons = reading.all(
        &format!(
            "WITH own AS (
                 SELECT p / {wide:?} - {left:?} / {wide:?} AS x, n / {high:?} - {low:?} / {high:?} AS y
                 FROM ({there})
             ), near AS (
                 SELECT round_even(x, 0) AS x1, round_even(y, 0) AS y1, floor(x) + 0.5 AS x2,
                        floor(y) + 0.5 AS y2,
                        (x - x1) * (x - x1) + 3 * (y - y1) * (y - y1)
                            < (x - x2) * (x - x2) + 3 * (y - y2) * (y - y2) AS is_first
                 FROM own
             )
             SELECT CASE WHEN is_first THEN x1 ELSE x2 END AS i,
                    CASE WHEN is_first THEN y1 ELSE y2 END AS j, count(*)
             FROM near GROUP BY i, j ORDER BY i, j"
        ),
        |row| {
            Ok(Hexagon {
                at: (left + row.get::<_, f64>(0)? * wide).clamp(f64::MIN, f64::MAX),
                value: (low + row.get::<_, f64>(1)? * high).clamp(f64::MIN, f64::MAX),
                rows: row.get(2)?,
            })
        },
    )?;
    let Some(most) = hexagons.iter().max_by_key(|one| one.rows).cloned() else {
        return Ok(Figure::nothing(NOTHING));
    };
    let of = &reading.column("of")?.name;
    let all = rows.all - rows.empty;
    let axis = rows.across.clone().named(across);
    let place = match axis.kind {
        // The nearest one, because its middle can be a little before the day of its points.
        Kind::Time { is_day: true } => (most.at / DAY).round() * DAY,
        _ => rounded(most.at, wide),
    };
    let now = vec![
        Said::words("", "Most"),
        Said {
            name: across.clone(),
            value: axis.at(place),
        },
        Said::number(of, rounded(most.value, high)),
        Said::rows("Rows", most.rows),
    ];
    Ok(Figure {
        about: format!(
            "{of} by {across}, {}, a stronger colour for more",
            counted(all, "row", "rows")
        ),
        left_out: rows.left_out(),
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks: vec![Mark::Hexagons {
                name: of.clone(),
                wide,
                high,
                all,
                ramp: Ramp {
                    from: 1.0,
                    to: most.rows as f64,
                    middle: None,
                    name: if most.rows == 1 { "row" } else { "rows" }.to_owned(),
                },
                hexagons,
            }],
            ..Chart::new(axis, Axis::number(None, None), Vec::new())
        }),
        now,
    })
}

/// The middle of a hexagon, as exact as it matters for steps of this size.
fn rounded(value: f64, step: f64) -> f64 {
    let digits = (1.0 - step.log10().floor()).clamp(0.0, 15.0);
    format!("{value:.*}", digits as usize)
        .parse()
        .unwrap_or(value)
}

/// Where the first middle is, and how far it is to the next one.
fn steps(from: f64, to: f64, count: u32) -> (f64, f64) {
    let count = f64::from(count);
    // Halves, because the whole way can be more than a number can be.
    let step = (to / count) - (from / count);
    // If all are the same, there still is something around them.
    let least = (from.abs() * f64::EPSILON * 4.0).max(f64::MIN_POSITIVE);
    match step > least {
        true => (from, step),
        false => (from, (from.abs() / 10.0).max(1.0) / count),
    }
}

#[cfg(test)]
mod tests {
    use crate::parts::rows::DAY;
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Hexagon, Mark, Said, Val};

    const SHOW: &str = "hexbin_plot, across = \"x\", of = \"y\"";

    fn hexagons(figure: &Figure) -> &[Hexagon] {
        match &chart(figure).marks[0] {
            Mark::Hexagons { hexagons, .. } => hexagons,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_counts_like_matplotlib() {
        let (sql, says) = expected("hexbin_plot");
        let got = figure(&sql, "hexbin_plot, across = \"warm\", of = \"sold\"").expect("hexagons");
        let theirs = says["hexagons"].as_array().expect("a list");
        assert_eq!(hexagons(&got).len(), theirs.len());
        for (one, other) in hexagons(&got).iter().zip(theirs) {
            let other = numbers(other);
            assert!(
                close(one.at, other[0]) && close(one.value, other[1]),
                "{one:?} {other:?}"
            );
            assert_eq!(one.rows as f64, other[2], "{one:?}");
        }
    }

    #[test]
    fn every_row_is_in_one_hexagon() {
        for sql in [
            "SELECT i % 200 AS x, -((i * 7919) % 1000) AS y FROM range(30000) AS r(i)",
            "SELECT i AS x, 5 AS y FROM range(1000) AS r(i)",
            "SELECT 1 AS x, 0 AS y",
            "SELECT 1e15 + i AS x, 1e-9 * i AS y FROM range(1000) AS r(i)",
            "FROM (VALUES (1.7e308, -1.7e308), (-1.7e308, 1.7e308), (0, 0)) AS t(x, y)",
            "SELECT DATE '2026-01-01' + i::INTEGER AS x, i AS y FROM range(90) AS r(i)",
        ] {
            let got = figure(sql, SHOW).expect(sql);
            let rows: u64 = hexagons(&got).iter().map(|one| one.rows).sum();
            let Mark::Hexagons { all, .. } = chart(&got).marks[0] else {
                panic!("no hexagons")
            };
            assert_eq!(rows, all, "{sql}");
            assert!(hexagons(&got).len() <= 25 * 7 + 24 * 6, "{sql}");
            assert!(
                hexagons(&got)
                    .iter()
                    .all(|one| one.at.is_finite() && one.value.is_finite())
            );
        }
    }

    #[test]
    fn the_most_are_said() {
        let sql = "FROM (VALUES (0, 0), (0, 0), (24, 12), (NULL, 3)) AS t(x, y)";
        let got = figure(sql, SHOW).expect("hexagons");
        assert_eq!(got.about, "y by x, 3 rows, a stronger colour for more");
        assert_eq!(got.now[3], Said::rows("Rows", 2));
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn nothing_and_words() {
        for none in [
            "SELECT 1 AS x, 2 AS y WHERE false",
            "SELECT 1 AS x, NULL::DOUBLE AS y",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).starts_with("There is nothing"));
        }
        let why = figure("SELECT 'a' AS x, 2 AS y", SHOW).expect_err("words");
        assert_eq!(
            why,
            "`x` in `t` has no numbers or dates. `heatmap` can show groups"
        );
    }

    #[test]
    fn a_day_is_said_as_itself() {
        // Most are at the first day, or at the last one, or between two others.
        for day in [0, 29, 8, 13] {
            let sql = format!(
                "SELECT DATE '2026-01-01' + (CASE WHEN i < 30 THEN i ELSE {day} END)::INTEGER AS x,
                        CASE WHEN i < 30 THEN i % 3 ELSE 1 END AS y
                 FROM range(100) AS r(i)"
            );
            let got = figure(&sql, SHOW).expect("hexagons");
            let time = f64::from(20_454 + day) * DAY;
            assert_eq!(got.now[1].value, Val::When { time, is_day: true });
        }
    }
}
