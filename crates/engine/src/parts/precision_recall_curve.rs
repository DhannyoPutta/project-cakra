//! How many of the hits of a model are right, against how many it finds.

use super::figure::{
    Answers, Axis, Body, Chart, Colour, Figure, Line, Mark, Percent, Said, Series,
};
use super::reading::Reading;
use super::scores::{self, BY, POSITIVE, SCORE, Scores, Steps, TRUTH, rounded};
use super::{FROM, Group, NO_CLASH, Part, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "precision_recall_curve",
    title: "Precision-recall curve",
    group: Group::Model,
    about: "How many of its hits are right against how many a model finds, for every limit of its \
            score. Take it instead of `roc_curve` if what is to be found is rare. The nearer to \
            the upper right corner, the better.",
    settings: &[FROM, TRUTH, SCORE, BY, POSITIVE],
    example: r#"show = { part = "precision_recall_curve", from = "guesses", truth = "came_back", score = "score", by = "model" }"#,
    looks: &[look::AXES, &["thick", "dashes"]],
    clash: NO_CLASH,
    count,
};

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let Some(scores) = Scores::read(reading)? else {
        return Ok(scores::nothing());
    };
    let mut series = Vec::new();
    let mut marks = Vec::new();
    let mut now = Vec::new();
    let mut left_out = scores.rows.left_out();
    let (mut yes, mut all) = (0.0, 0.0);
    for (group, name, colour) in scores.models() {
        let Some(steps) = scores.steps(reading, group)? else {
            left_out.push(format!("{name} has only one class"));
            continue;
        };
        yes += steps.yes;
        all += steps.yes + steps.no;
        marks.push(Mark::Line(Line {
            series: series.len(),
            ..curve(&steps, &scores.found)
        }));
        series.push(Series {
            note: format!("{:.2}", steps.precision),
            ..Series::new(name, colour)
        });
        now.push(Said::number(name, rounded(steps.precision)));
    }
    if marks.is_empty() {
        return Ok(scores::nothing());
    }
    now.insert(0, Said::words("", "Average precision"));
    // Whoever guesses is right as often as there are some to be found.
    let guess = Some(yes / all * 100.0);
    marks.push(Mark::Line(Line {
        series: series.len(),
        points: vec![(0.0, guess), (100.0, guess)],
        is_dashed: true,
        is_guide: true,
        ..Line::default()
    }));
    series.push(Series::new("Guessing", Colour::Grey));
    Ok(Figure {
        about: format!(
            "{}, how many hits are right against how many are found",
            scores.truth
        ),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            percent: Some(Percent::Both),
            marks,
            ..Chart::new(
                Axis::number(Some(0.0), Some(100.0)).named("found"),
                Axis::number(Some(0.0), Some(100.0)),
                series,
            )
        }),
        now,
    })
}

/// Above every score nothing is found, so nothing can be right either, and the curve begins at
/// the first limit.
fn curve(steps: &Steps, found_name: &str) -> Line {
    let mut line = Line::default();
    for &(score, found, wrong) in &steps.limits {
        let hits = found + wrong;
        let point = (found / steps.yes * 100.0, Some(found / hits * 100.0));
        line.points.push(point);
        line.said.push(vec![
            Said::number("Score from", score),
            Said::counted("Right", found, hits, "its hits"),
            Said::counted("Found", found, steps.yes, found_name),
        ]);
    }
    line
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, line, numbers, why_nothing};
    use crate::parts::{Said, Val};

    const SHOW: &str = "precision_recall_curve, truth = \"t\", score = \"s\"";

    #[test]
    fn it_says_the_same_as_scikit_learn() {
        let (sql, says) = expected("precision_recall_curve");
        let show = "precision_recall_curve, truth = \"came\", score = \"score\"";
        let got = figure(&sql, show).expect("a curve");
        let points = &line(&got, 0).points;
        let (found, right) = (numbers(&says["found"]), numbers(&says["precision"]));
        assert_eq!(points.len(), found.len());
        for ((x, y), (found, right)) in points.iter().zip(found.into_iter().zip(right)) {
            assert!(close(*x, found * 100.0) && close(y.expect("a number"), right * 100.0));
        }
        let average = says["average"].as_f64().expect("an average");
        assert_eq!(chart(&got).series[0].note, format!("{average:.2}"));
        let Val::Number(ours) = got.now[1].value else {
            panic!("no number")
        };
        assert!((ours - average).abs() <= 0.0005, "{ours} {average}");
    }

    #[test]
    fn guessing_is_right_as_often_as_there_are_some() {
        let sql = "FROM (VALUES ('new', 1, 0.9), ('new', 0, 0.1), ('old', 1, 0.5), ('old', 0, 0.6),
                   ('old', 0, 0.2), ('one', 0, 0.5), ('new', 1, NULL)) AS t(m, t, s)";
        let got = figure(sql, &format!("{SHOW}, by = \"m\"")).expect("curves");
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["new", "old", "Guessing"]);
        assert_eq!(
            got.left_out,
            ["1 row without a value left out", "one has only one class"]
        );
        assert_eq!(
            line(&got, 2).points,
            [(0.0, Some(40.0)), (100.0, Some(40.0))]
        );
        assert_eq!(line(&got, 0).points[0], (100.0, Some(100.0)));
        assert_eq!(
            line(&got, 1).said[1][1],
            Said::share("Right", 1, 2, "its hits")
        );
    }

    #[test]
    fn a_long_curve_has_fewer_points_and_the_same_average() {
        let sql = "SELECT i % 3 = 0 AS t, i // 3 AS s FROM range(30000) AS r(i)";
        let got = figure(sql, SHOW).expect("a curve");
        assert!((100..=402).contains(&line(&got, 0).points.len()));
        // Always one of three.
        assert_eq!(chart(&got).series[0].note, "0.33");
    }

    #[test]
    fn nothing_is_said_and_the_same_mistakes_as_in_a_roc_curve() {
        for none in [
            "SELECT 1 AS t, 1 AS s WHERE false",
            "SELECT 1 AS t, 1 AS s",
            "SELECT i AS t, NULL::DOUBLE AS s FROM range(2) AS r(i)",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).contains("both classes"));
        }
        let three = "SELECT i AS t, i AS s FROM range(3) AS r(i)";
        let why = figure(three, SHOW).expect_err("three");
        assert!(why.starts_with("`t` has 3 different values"), "{why}");
    }
}
