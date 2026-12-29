//! The numbers of a column against those that a normal curve would have in the same places.

use super::bar_chart::NOTHING;
use super::curves;
use super::figure::{Answers, Axis, Body, Chart, Colour, Figure, Line, Mark, Said, Series, Val};
use super::normal::{by_chance, normal};
use super::reading::{Reading, counted};
use super::rows::{Wanted, rows};
use super::scatter_plot::Place;
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "q_q_plot",
    title: "Q-Q plot",
    group: Group::Spread,
    about: "Whether numbers follow a normal curve, and where they leave it. Each point is a row: \
            how high it is says its number, and how far to the right the number that a normal \
            curve has in its place. Points on the line follow the curve. The band is where chance \
            alone puts each of them 95 times of 100.",
    settings: &[
        FROM,
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
    ],
    example: r#"show = { part = "q_q_plot", from = "visits", of = "minutes" }"#,
    looks: &[look::AXES, look::POINTS],
    clash: NO_CLASH,
    count,
};

const WANTED: Wanted<'static> = Wanted {
    of: Some("of"),
    ..Wanted::NONE
};
const CURVE: &str = "Normal curve";
const CHANCE: &str = "Chance alone";

/// Closer points are less than a pixel from each other.
const MOST: u64 = 600;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(reading, WANTED)?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    let numbers = format!(
        "SELECT 0 AS k, n FROM ({}) WHERE n IS NOT NULL",
        rows.placed()
    );
    let (whole, _) = curves::groups(reading, &numbers, 1.0)?;
    let all = whole.rows;
    // The curve that has the same quarters. A few numbers far away change nothing of it, so they
    // stand out.
    let wide = (whole.to - whole.from) / (2.0 * normal(0.75));
    let middle = f64::midpoint(whole.from, whole.to);
    if whole.from == whole.to {
        return Ok(Figure::nothing(format!(
            "There is no normal curve to compare with, because the middle half of `{}` is all the \
             same number.",
            visible(of)
        )));
    }
    let on_curve = |at: f64| middle + wide * at;
    if ![1, all].iter().all(|i| {
        let (low, high) = by_chance(*i, all);
        on_curve(low).is_finite() && on_curve(high).is_finite()
    }) {
        return Ok(Figure::nothing(format!(
            "There is no normal curve to compare with, because the numbers of `{}` are too far \
             apart.",
            visible(of)
        )));
    }

    let places = places(all);
    // From the middle of a row, DuckDB surely takes this one.
    let shares = places
        .iter()
        .map(|i| format!("{:?}", (*i as f64 - 0.5) / all as f64));
    let shares: Vec<String> = shares.collect();
    // Several rows can have the same number, and none of them is below the others.
    let sql = format!(
        "WITH places AS (
             SELECT unnest(range({})) AS i, unnest(quantile_disc(n, [{}])) AS n FROM ({numbers})
         ), each AS (
             SELECT n, sum(count(*)) OVER (ORDER BY n) - count(*) AS below FROM ({numbers}) GROUP BY n
         )
         SELECT n, below::UBIGINT FROM places JOIN each USING (n) ORDER BY i",
        places.len(),
        shares.join(", ")
    );
    let values: Vec<(f64, u64)> = reading.all(&sql, |row| Ok((row.get(0)?, row.get(1)?)))?;

    let mut points = Vec::with_capacity(places.len());
    let (mut band, mut said) = (Vec::new(), Vec::new());
    for (i, (value, below)) in places.iter().zip(values) {
        let at = on_curve(normal((*i as f64 - 0.5) / all as f64));
        let (low, high) = by_chance(*i, all);
        // Where nothing is below 0, such as with minutes, chance does not go there either.
        let end = if whole.least >= 0.0 { 0.0 } else { f64::MIN };
        let (low, high) = (on_curve(low).max(end), on_curve(high).max(end));
        points.push((at, value));
        band.push((at, Some(low), Some(high)));
        said.push(vec![
            Said::number(of, value),
            Said::number(CURVE, at),
            Said {
                name: CHANCE.to_owned(),
                value: Val::Range {
                    from: low,
                    to: high,
                },
            },
            Said::share("Rows below it", below, all, "all"),
        ]);
    }
    let (first, last) = (points[0].0, points[points.len() - 1].0);
    let mut left_out = rows.left_out();
    if points.len() as u64 != all {
        left_out.push(format!(
            "{} of {} shown",
            points.len(),
            counted(all, "point", "points")
        ));
    }
    Ok(Figure {
        about: format!("{of}, real numbers up, a normal curve across"),
        left_out,
        now: vec![
            Said::rows("Rows", all),
            Said::number("Largest", whole.most),
            Said::number(CURVE, last),
        ],
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks: vec![
                Mark::Area {
                    series: 2,
                    points: band,
                    is_steps: false,
                    is_guide: true,
                },
                Mark::Line(Line {
                    series: 1,
                    points: vec![(first, Some(first)), (last, Some(last))],
                    is_dashed: true,
                    is_guide: true,
                    ..Line::default()
                }),
                Mark::Dots {
                    series: 0,
                    points,
                    names: Vec::new(),
                    said,
                },
            ],
            ..Chart::new(
                Axis::number(None, None),
                Axis::number(None, None),
                vec![
                    Series::new("One row", Colour::Blue),
                    Series::new(CURVE, Colour::Grey),
                    Series::new(CHANCE, Colour::Grey),
                ],
            )
        }),
    })
}

/// Which rows to draw, from 1 for the smallest number. Of many, those that stand apart on the
/// curve, so all at both ends.
fn places(all: u64) -> Vec<u64> {
    if all <= MOST {
        return (1..=all).collect();
    }
    let at = |i: u64| normal((i as f64 - 0.5) / all as f64);
    let (first, last) = (at(1), at(all));
    let places = (0..=MOST).map(|step| {
        let wanted = first + (last - first) * step as f64 / MOST as f64;
        let (mut low, mut high) = (1, all);
        while low < high {
            let middle = u64::midpoint(low, high);
            if at(middle) < wanted {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    });
    let mut places: Vec<u64> = places.collect();
    places.dedup();
    places
}

/// How to find the row of a point again. How far to the right it stands follows from its number.
pub(super) fn place(reading: &Reading<'_>) -> Result<Place, Failure> {
    super::scatter_plot::place(reading, WANTED)
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, dots, expected, figure, numbers, row, why_nothing};
    use crate::parts::{Figure, Mark, Said, Val};

    const SHOW: &str = "q_q_plot, of = \"n\"";

    fn band(figure: &Figure) -> &[(f64, Option<f64>, Option<f64>)] {
        match &chart(figure).marks[0] {
            Mark::Area { points, .. } => points,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_is_the_same_as_in_scipy() {
        let (sql, says) = expected("q_q_plot");
        let got = figure(&sql, "q_q_plot, of = \"minutes\"").expect("points");
        let (points, _) = dots(&got, 2);
        let sorted = numbers(&says["sorted"]);
        let curve = numbers(&says["curve"]);
        assert_eq!(points.len(), sorted.len());
        for ((at, value), (own, there)) in points.iter().zip(curve.iter().zip(&sorted)) {
            assert!(
                close(*at, *own) && value == there,
                "{at} {own} {value} {there}"
            );
        }
        let both = numbers(&says["low"])
            .into_iter()
            .zip(numbers(&says["high"]));
        for ((_, low, high), (own_low, own_high)) in band(&got).iter().zip(both) {
            assert!((low.expect("low") - own_low.max(0.0)).abs() < 1e-9);
            assert!((high.expect("high") - own_high).abs() < 1e-9);
        }
    }

    #[test]
    fn a_point_says_its_place_and_what_chance_does() {
        let sql = "SELECT i + 1 AS n, 'visit ' || i AS name FROM range(5) AS r(i)";
        let got = figure(sql, SHOW).expect("points");
        let Mark::Dots { points, said, .. } = &chart(&got).marks[2] else {
            panic!("no dots")
        };
        assert_eq!(points[2], (3.0, 3.0));
        assert_eq!(said[2][0], Said::number("n", 3.0));
        assert_eq!(said[2][1], Said::number("Normal curve", 3.0));
        assert!(matches!(said[2][2].value, Val::Range { from, to } if close(from + to, 6.0)));
        assert_eq!(said[2][3], Said::share("Rows below it", 2, 5, "all"));
        assert_eq!(got.about, "n, real numbers up, a normal curve across");
        let now: Vec<&str> = got.now.iter().map(|one| &one.name[..]).collect();
        assert_eq!(now, ["Rows", "Largest", "Normal curve"]);
        // Its place says nothing about the row, so any will do.
        assert_eq!(
            row(sql, SHOW, (3.0, 3.0)).expect("a row"),
            [Said::words("name", "visit 2")]
        );
    }

    #[test]
    fn of_many_rows_all_far_ones_are_there() {
        let sql = "SELECT i AS n FROM range(200000) AS r(i)";
        let got = figure(sql, SHOW).expect("points");
        let (points, _) = dots(&got, 2);
        assert!(
            points.len() > 400 && points.len() <= 601,
            "{}",
            points.len()
        );
        let ends: Vec<f64> = points[..5].iter().map(|(_, value)| *value).collect();
        assert_eq!(ends, [0.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(points.last().expect("a point").1, 199_999.0);
        assert_eq!(
            got.left_out,
            [format!("{} of 200,000 points shown", points.len())]
        );
    }

    #[test]
    fn without_different_numbers_there_is_no_curve() {
        for none in ["SELECT 1 AS n WHERE false", "SELECT NULL::DOUBLE AS n"] {
            let got = figure(none, SHOW).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        for same in [
            "SELECT 7 AS n",
            "FROM (VALUES (1), (5), (5), (5), (5), (9)) AS t(n)",
        ] {
            let got = figure(same, SHOW).expect("nothing");
            assert!(
                why_nothing(&got).contains("middle half"),
                "{}",
                why_nothing(&got)
            );
        }
        let got = figure("FROM (VALUES (-1.7e308), (1.7e308), (0)) AS t(n)", SHOW);
        assert!(why_nothing(&got.expect("nothing")).contains("too far"));
        let got = figure("FROM (VALUES (-3), (NULL), (-1)) AS t(n)", SHOW).expect("two");
        assert_eq!(dots(&got, 2).0.len(), 2);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn rows_with_the_same_number_are_not_below_each_other() {
        let below = |figure: &Figure| -> Vec<Said> {
            let Mark::Dots { said, .. } = &chart(figure).marks[2] else {
                panic!("no points")
            };
            said.iter().map(|one| one[3].clone()).collect()
        };
        let got = figure("SELECT unnest([5, 1, 3, 3, 3, 9]) AS n", SHOW).expect("points");
        let wanted = [0, 1, 1, 1, 4, 5].map(|rows| Said::share("Rows below it", rows, 6, "all"));
        assert_eq!(below(&got), wanted);
        // Of many, where the first one of them is not drawn.
        let many = "SELECT i // 500 AS n FROM range(10000) AS r(i)";
        let got = figure(many, SHOW).expect("points");
        let (points, _) = dots(&got, 2);
        for (one, (_, value)) in below(&got).iter().zip(points) {
            let rows = *value as u64 * 500;
            assert_eq!(*one, Said::share("Rows below it", rows, 10_000, "all"));
        }
    }
}
