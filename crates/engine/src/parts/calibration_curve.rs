//! Whether what a model calls 70% comes true in 70 of 100.

use super::figure::{
    Answers, Axis, Body, Chart, Colour, Figure, Line, Mark, Percent, Said, Series, Sign, Val,
};
use super::reading::{Reading, counted, plain};
use super::scores::{self, BY, POSITIVE, SCORE, Scores, TRUTH};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "calibration_curve",
    title: "Calibration curve",
    group: Group::Model,
    about: "What share really came true, for everything that a model called about equally likely. \
            Take it to see whether one can trust its percentages. On the dashed line they are \
            exactly right.",
    settings: &[
        FROM,
        TRUTH,
        SCORE,
        BY,
        POSITIVE,
        Setting::free(
            "bins",
            Takes::Whole { from: 2, to: 50 },
            "into how many equal parts to put the scores from 0 to 1. Without it, 10",
        ),
    ],
    example: r#"show = { part = "calibration_curve", from = "guesses", truth = "came_back", score = "score" }"#,
    looks: &[look::AXES, look::LINES],
    clash: NO_CLASH,
    count,
};

const BINS: u64 = 10;

/// The rows with a score from one edge to the next.
struct Bin {
    at: usize,
    rows: u64,
    yes: u64,
    /// The average of their scores.
    said: f64,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let Some(scores) = Scores::read(reading)? else {
        return Ok(scores::nothing());
    };
    let outside: u64 = reading.one(
        &format!(
            "SELECT count(*) FROM ({}) WHERE n < 0 OR n > 1",
            scores.rows.sql
        ),
        |row| row.get(0),
    )?;
    if outside > 0 {
        return Err(Failure::new(format!(
            "`{}` has {} below 0 or above 1, and a calibration needs how sure the model is, from \
             0 to 1. If they are percentages, add a step that divides them by 100",
            visible(&reading.column("score")?.name),
            counted(outside, "row", "rows"),
        )));
    }
    let count = reading.whole("bins").unwrap_or(BINS);
    // As NumPy makes them, because a score that is exactly an edge belongs below it.
    let edges: Vec<f64> = (0..=count)
        .map(|i| i as f64 * (1.0 / count as f64))
        .collect();
    let part = |at: usize| format!("{} to {}%", percent(edges[at]), percent(edges[at + 1]));
    let mut series = Vec::new();
    let mut marks = Vec::new();
    let mut farthest: Option<(f64, Vec<Said>)> = None;
    for (group, name, colour) in scores.models() {
        let bins = bins(reading, &scores.own(group), &edges)?;
        if bins.is_empty() {
            continue;
        }
        let mut line = Line {
            series: series.len(),
            ..Line::default()
        };
        for bin in &bins {
            let came = bin.yes as f64 / bin.rows as f64;
            let true_ones = Said::share("Came true", bin.yes, bin.rows, "these");
            let off = (came - bin.said).abs();
            if farthest.as_ref().is_none_or(|(most, _)| off > *most) {
                let mut now = vec![
                    Said::words("Farthest off", &part(bin.at)),
                    true_ones.clone(),
                ];
                if reading.has("by") {
                    now.insert(0, Said::words("", name));
                }
                farthest = Some((off, now));
            }
            line.points.push((bin.said * 100.0, Some(came * 100.0)));
            line.said.push(vec![
                Said::words("Said", &part(bin.at)),
                Said {
                    name: "On average".to_owned(),
                    value: Val::Percent {
                        percent: bin.said * 100.0,
                    },
                },
                true_ones,
            ]);
        }
        marks.push(Mark::Line(line));
        series.push(Series {
            sign: Some(Sign::Dot),
            ..Series::new(name, colour)
        });
    }
    let Some((_, now)) = farthest else {
        return Ok(scores::nothing());
    };
    marks.push(Mark::Line(Line {
        series: series.len(),
        points: vec![(0.0, Some(0.0)), (100.0, Some(100.0))],
        is_dashed: true,
        is_guide: true,
        ..Line::default()
    }));
    series.push(Series::new("Perfect", Colour::Grey));
    Ok(Figure {
        about: format!(
            "{}, how often it came true against what was said",
            scores.truth
        ),
        left_out: scores.rows.left_out(),
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            percent: Some(Percent::Both),
            marks,
            ..Chart::new(
                Axis::number(Some(0.0), Some(100.0)).named("said"),
                Axis::number(Some(0.0), Some(100.0)),
                series,
            )
        }),
        now,
    })
}

fn percent(share: f64) -> String {
    plain((share * 1000.0).round() / 10.0)
}

/// Those that have rows, from the lowest scores to the highest. Dividing can end just beside an
/// edge, so the edges themselves decide.
fn bins(reading: &Reading<'_>, rows: &str, edges: &[f64]) -> Result<Vec<Bin>, Failure> {
    let last = edges.len() - 2;
    let count = last + 1;
    let edges: Vec<String> = edges.iter().map(|edge| format!("{edge:?}")).collect();
    let sql = format!(
        "WITH edges AS MATERIALIZED (SELECT [{}]::DOUBLE[] AS e), near AS (
             SELECT p, n, e, least(CAST(floor(n * {count}) AS INTEGER), {last}) AS i
             FROM ({rows}), edges
         )
         SELECT CASE WHEN i > 0 AND n <= e[i + 1] THEN i - 1
                     WHEN i < {last} AND n > e[i + 2] THEN i + 1
                     ELSE i END AS bin, count(*), sum(p)::UBIGINT, avg(n)
         FROM near GROUP BY bin ORDER BY bin",
        edges.join(", ")
    );
    reading.all(&sql, |row| {
        Ok(Bin {
            at: row.get(0)?,
            rows: row.get(1)?,
            yes: row.get(2)?,
            said: row.get(3)?,
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, line, numbers, why_nothing};
    use crate::parts::{Said, Val};

    const SHOW: &str = "calibration_curve, truth = \"t\", score = \"s\"";

    #[test]
    fn it_says_the_same_as_scikit_learn() {
        let (sql, says) = expected("calibration_curve");
        let show = "calibration_curve, truth = \"came\", score = \"sure\"";
        let got = figure(&sql, show).expect("a curve");
        let points = &line(&got, 0).points;
        let (said, came) = (numbers(&says["said"]), numbers(&says["came_true"]));
        assert_eq!(points.len(), said.len());
        for ((x, y), (said, came)) in points.iter().zip(said.into_iter().zip(came)) {
            assert!(close(*x, said * 100.0) && close(y.expect("a number"), came * 100.0));
        }
    }

    #[test]
    fn a_part_says_how_many_rows_it_has() {
        let sql = "FROM (VALUES ('a', 'yes', 0.7), ('a', 'no', 0.65), ('a', 'yes', 0.0),
                   ('b', 'yes', 1.0), ('b', NULL, 0.3)) AS t(m, t, s)";
        let got = figure(sql, &format!("{SHOW}, by = \"m\"")).expect("curves");
        let first = &line(&got, 0).said;
        assert_eq!(first.len(), 2);
        // An edge belongs to the part below it, and nothing to the first one.
        assert_eq!(first[0][0], Said::words("Said", "0 to 10%"));
        assert_eq!(first[1][0], Said::words("Said", "60 to 70%"));
        assert_eq!(first[1][2], Said::share("Came true", 1, 2, "these"));
        let Val::Percent { percent } = first[1][1].value else {
            panic!("no percentage")
        };
        assert!(close(percent, 67.5));
        assert_eq!(line(&got, 1).points, [(100.0, Some(100.0))]);
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["a", "b", "Perfect"]);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        assert_eq!(got.now[0], Said::words("", "a"));
        assert_eq!(got.now[1], Said::words("Farthest off", "0 to 10%"));
    }

    #[test]
    fn the_number_of_parts_can_be_chosen() {
        let sql = "SELECT i % 2 AS t, i / 999.0 AS s FROM range(1000) AS r(i)";
        let got = figure(sql, &format!("{SHOW}, bins = 3")).expect("a curve");
        assert_eq!(
            line(&got, 0).said[1][0],
            Said::words("Said", "33.3 to 66.7%")
        );
        let rows = line(&got, 0).said.iter().map(|said| match said[2].value {
            Val::Share { all, .. } => all,
            _ => panic!("no share"),
        });
        assert_eq!(rows.sum::<f64>(), 1000.0);
    }

    #[test]
    fn scores_that_are_no_shares_are_refused() {
        let sql = "FROM (VALUES (1, 80.0), (0, -3.0), (0, 0.5)) AS t(t, s)";
        let why = figure(sql, SHOW).expect_err("no shares");
        assert!(
            why.starts_with("`s` has 2 rows below 0 or above 1"),
            "{why}"
        );
        for none in [
            "SELECT 1 AS t, 1 AS s WHERE false",
            "SELECT i AS t, NULL::DOUBLE AS s FROM range(2) AS r(i)",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).starts_with("There is nothing"));
        }
    }
}
