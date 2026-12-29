//! How good each run of a search for the best settings was.

use super::bar_chart::NOTHING;
use super::figure::{Answers, Axis, Body, Chart, Colour, Figure, Kind, Line, Mark, Said, Series};
use super::learning_curve::whole;
use super::reading::{Reading, counted};
use super::rows::{Parts, Rows, Scale, Wanted, parts};
use super::scatter_plot::{self, Place};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "optimization_history",
    title: "Optimization history",
    group: Group::Model,
    about: "A point for how good each run was, and a line for the best one so far. Take it after a \
            search for good settings, to see whether more runs would still help. The settings of \
            the best run stand below.",
    settings: &[
        FROM,
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with how good each run was",
        ),
        Setting::free(
            "across",
            Takes::Column,
            "the column with the number of the run. Without it, runs are counted from the first \
             row on",
        ),
        Setting::free(
            "best",
            Takes::OneOf {
                words: &["largest", "smallest"],
            },
            "which number is the best. Without it, the largest one. For an error it is the smallest",
        ),
    ],
    example: r#"show = { part = "optimization_history", from = "runs", of = "accuracy" }"#,
    looks: &[look::AXES, look::POINTS],
    clash: NO_CLASH,
    count,
};

/// More steps of the line than this cannot be told apart.
const MOST_STEPS: usize = 1000;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let is_largest = reading.word("best") == "largest";
    let rows = rows(reading)?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let there = format!("SELECT p, n FROM ({}) WHERE n IS NOT NULL", rows.placed());
    let is_whole = reading.one(
        &format!("SELECT bool_and(p = floor(p)) FROM ({there})"),
        |row| row.get(0),
    )?;
    let steps = steps(reading, &there, is_largest)?;
    let Some(&best) = steps.last() else {
        return Ok(Figure::nothing(NOTHING));
    };
    let last = reading.one(&format!("SELECT max(p) FROM ({there})"), |row| row.get(0))?;
    let mut marks = vec![Mark::Line(Line {
        series: 1,
        points: stairs(&steps, last),
        // Each run says itself how good it was.
        is_guide: true,
        ..Line::default()
    })];
    // The best one has the colour of the line, and is not there twice.
    for mark in scatter_plot::dots(reading, &rows, 1)? {
        marks.push(match mark {
            Mark::Dots {
                series,
                mut points,
                names,
                ..
            } => {
                if let Some(at) = points.iter().position(|point| *point == best) {
                    points.remove(at);
                }
                Mark::Dots {
                    series,
                    points,
                    names,
                    said: Vec::new(),
                }
            }
            other => other,
        });
    }
    marks.push(Mark::Dots {
        series: 1,
        points: vec![best],
        names: Vec::new(),
        said: Vec::new(),
    });
    let across = whole(rows.across.clone(), is_whole);
    let run = across.name.clone().unwrap_or_default();
    let of = &reading.column("of")?.name;
    let mut now = vec![
        Said {
            name: format!("Best {run}"),
            value: across.at(best.0),
        },
        Said::number(of, best.1),
    ];
    now.extend(scatter_plot::row(reading, &place(reading)?, best)?);
    let mut left_out = rows.left_out();
    left_out.extend(scatter_plot::sampled(&rows));
    let side = if is_largest { "higher" } else { "lower" };
    Ok(Figure {
        about: format!(
            "{of} of {}, {side} is better",
            counted(rows.all - rows.empty, "run", "runs")
        ),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks,
            ..Chart::new(
                across,
                Axis::number(None, None),
                vec![
                    Series::new("One run", Colour::Grey),
                    Series::new("Best so far", Colour::Blue),
                ],
            )
        }),
        now,
    })
}

/// Without a column for it, the number of a run is that of its row.
const RUN: &str = "cakrawala run";

fn rows(reading: &Reading<'_>) -> Result<Rows, Failure> {
    let wanted = Wanted {
        across: reading.has("across").then_some("across"),
        of: Some("of"),
        scale: Scale::TimeAndNumbers,
        ..Wanted::NONE
    };
    let mut parts: Parts = parts(reading, wanted)?;
    match reading.has("across") {
        true => parts.place.1 = parts.place.1.named(&reading.column("across")?.name),
        false => {
            let axis = Axis {
                kind: Kind::Number {
                    from: None,
                    to: None,
                    is_whole: true,
                },
                name: Some("run".to_owned()),
            };
            parts.place = ("(row_number() OVER ())::DOUBLE".to_owned(), axis);
        }
    }
    Rows::new(reading, parts)
}

/// How to find the row of a run again.
pub(super) fn place(reading: &Reading<'_>) -> Result<Place, Failure> {
    let from = reading.from();
    let number = reading.numbers("of")?;
    let known = &["across", "of"];
    if reading.has("across") {
        let wanted = Wanted {
            across: Some("across"),
            scale: Scale::TimeAndNumbers,
            ..Wanted::NONE
        };
        let across = parts(reading, wanted)?.place.0;
        return Ok(Place {
            from: from.to_owned(),
            across,
            number,
            known,
        });
    }
    Ok(Place {
        from: format!("(SELECT *, row_number() OVER () AS \"{RUN}\" FROM {from})"),
        across: format!("\"{RUN}\"::DOUBLE"),
        number,
        known,
    })
}

/// Each run that was better than all before it.
fn steps(reading: &Reading<'_>, there: &str, is_largest: bool) -> Result<Vec<(f64, f64)>, Failure> {
    let (best, is_better, order) = match is_largest {
        true => ("max", ">", "ASC"),
        false => ("min", "<", "DESC"),
    };
    let sql = format!(
        "SELECT p, n FROM (
             SELECT p, n, {best}(n) OVER (
                 ORDER BY p, n {order} ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING
             ) AS before FROM ({there})
         ) WHERE before IS NULL OR n {is_better} before ORDER BY p, n {order}"
    );
    let all = reading.all(&sql, |row| Ok((row.get(0)?, row.get(1)?)))?;
    let every = all.len().div_ceil(MOST_STEPS).max(1);
    // From the end, because that one is the best of all.
    let mut some: Vec<_> = all.into_iter().rev().step_by(every).collect();
    some.reverse();
    Ok(some)
}

/// The best stays as it is until a better run comes.
fn stairs(steps: &[(f64, f64)], last: f64) -> Vec<(f64, Option<f64>)> {
    let mut points = Vec::new();
    for (i, &(at, value)) in steps.iter().enumerate() {
        if i > 0 {
            points.push((at, Some(steps[i - 1].1)));
        }
        points.push((at, Some(value)));
    }
    points.extend(steps.last().map(|&(_, value)| (last, Some(value))));
    points
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{dots, figure, line, row, why_nothing};
    use crate::parts::{Said, Val};

    const RUNS: &str =
        "FROM (VALUES (0.5, 2, 'a'), (0.4, 3, 'b'), (0.8, 4, 'c'), (NULL, 5, 'd'), (0.8, 6, 'e'),
                        (0.7, 7, 'f')) AS t(score, depth, word)";

    #[test]
    fn the_best_so_far_goes_up_in_stairs() {
        let got = figure(RUNS, "optimization_history, of = \"score\"").expect("runs");
        assert_eq!(got.about, "score of 5 runs, higher is better");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        assert_eq!(
            line(&got, 0).points,
            [
                (1.0, Some(0.5)),
                (3.0, Some(0.5)),
                (3.0, Some(0.8)),
                (6.0, Some(0.8))
            ]
        );
        // A run that failed keeps its number, and the best one is only there once.
        assert_eq!(
            dots(&got, 1).0,
            [(1.0, 0.5), (2.0, 0.4), (5.0, 0.8), (6.0, 0.7)]
        );
        assert_eq!(dots(&got, 2).0, [(3.0, 0.8)]);
        assert_eq!(
            got.now,
            [
                Said::words("Best run", "3"),
                Said::number("score", 0.8),
                Said::words("depth", "4"),
                Said::words("word", "c"),
            ]
        );
        let other = row(RUNS, "optimization_history, of = \"score\"", (6.0, 0.7)).expect("a row");
        assert_eq!(other[0], Said::words("depth", "7"));
    }

    #[test]
    fn of_an_error_the_smallest_is_the_best() {
        let show = "optimization_history, of = \"score\", across = \"depth\", best = \"smallest\"";
        let got = figure(RUNS, show).expect("runs");
        assert_eq!(got.about, "score of 5 runs, lower is better");
        assert_eq!(got.now[0], Said::words("Best depth", "3"));
        assert_eq!(got.now[2..], [Said::words("word", "b")]);
        assert_eq!(line(&got, 0).points.last(), Some(&(7.0, Some(0.4))));
        assert_eq!(
            row(RUNS, show, (7.0, 0.7)).expect("a row"),
            [Said::words("word", "f")]
        );
        // Words have places too.
        let show = "optimization_history, of = \"score\", across = \"word\"";
        let got = figure(RUNS, show).expect("runs");
        assert_eq!(got.now[0], Said::words("Best word", "c"));
    }

    #[test]
    fn one_run_and_none() {
        let got = figure("SELECT -2.5 AS n", "optimization_history, of = \"n\"").expect("one");
        assert_eq!(dots(&got, 1).0, []);
        assert_eq!(dots(&got, 2).0, [(1.0, -2.5)]);
        for none in ["SELECT 1 AS n WHERE false", "SELECT NULL::DOUBLE AS n"] {
            let got = figure(none, "optimization_history, of = \"n\"").expect(none);
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
    }

    #[test]
    fn of_very_many_runs_the_line_has_few_steps_and_the_best() {
        let got = figure(
            "SELECT i AS n FROM range(30000) AS r(i)",
            "optimization_history, of = \"n\"",
        );
        let got = got.expect("runs");
        assert!(line(&got, 0).points.len() <= 2001);
        assert_eq!(got.left_out, ["20,000 of 30,000 points shown"]);
        assert_eq!(got.now[1].value, Val::Number(29_999.0));
        assert_eq!(dots(&got, 2).0, [(30_000.0, 29_999.0)]);
    }
}
