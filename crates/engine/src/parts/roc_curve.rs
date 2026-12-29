//! How well a score tells two classes apart.

use super::figure::{
    Answers, Axis, Body, Chart, Colour, Figure, Line, Mark, Percent, Said, Series,
};
use super::reading::Reading;
use super::scores::{self, BY, POSITIVE, SCORE, Scores, Steps, TRUTH, rounded};
use super::{FROM, Group, NO_CLASH, Part, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "roc_curve",
    title: "ROC curve",
    group: Group::Model,
    about: "How many a model finds against how many false alarms it raises, for every limit of its \
            score. Take it to compare models that say yes or no. The nearer to the upper left \
            corner, the better.",
    settings: &[FROM, TRUTH, SCORE, BY, POSITIVE],
    example: r#"show = { part = "roc_curve", from = "guesses", truth = "came_back", score = "score", by = "model" }"#,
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
    for (group, name, colour) in scores.models() {
        let Some(steps) = scores.steps(reading, group)? else {
            left_out.push(format!("{name} has only one class"));
            continue;
        };
        marks.push(Mark::Line(Line {
            series: series.len(),
            ..curve(&steps, &scores.found)
        }));
        series.push(Series {
            note: format!("{:.2}", steps.area),
            ..Series::new(name, colour)
        });
        now.push(Said::number(name, rounded(steps.area)));
    }
    if marks.is_empty() {
        return Ok(scores::nothing());
    }
    now.insert(0, Said::words("", "Area under the curve"));
    marks.push(Mark::Line(Line {
        series: series.len(),
        points: vec![(0.0, Some(0.0)), (100.0, Some(100.0))],
        is_dashed: true,
        is_guide: true,
        ..Line::default()
    }));
    series.push(Series::new("Guessing", Colour::Grey));
    Ok(Figure {
        about: format!("{}, found against false alarms", scores.truth),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            percent: Some(Percent::Both),
            marks,
            ..Chart::new(
                Axis::number(Some(0.0), Some(100.0)).named("false alarms"),
                Axis::number(Some(0.0), Some(100.0)),
                series,
            )
        }),
        now,
    })
}

fn curve(steps: &Steps, found_name: &str) -> Line {
    let mut line = Line {
        points: vec![(0.0, Some(0.0))],
        said: vec![vec![Said::words("Limit", "above every score")]],
        ..Line::default()
    };
    let Steps { yes, no, .. } = *steps;
    for &(score, found, wrong) in &steps.limits {
        line.points
            .push((wrong / no * 100.0, Some(found / yes * 100.0)));
        line.said.push(vec![
            Said::number("Score from", score),
            Said::counted("Found", found, yes, found_name),
            Said::counted("False alarms", wrong, no, "the others"),
        ]);
    }
    line
}

#[cfg(test)]
mod tests {
    use crate::parts::figure::Percent;
    use crate::parts::testing::{chart, close, expected, figure, line, numbers, why_nothing};
    use crate::parts::{Said, Val};

    const SHOW: &str = "roc_curve, truth = \"t\", score = \"s\"";

    #[test]
    fn it_says_the_same_as_scikit_learn() {
        let (sql, says) = expected("roc_curve");
        let got = figure(&sql, "roc_curve, truth = \"came\", score = \"score\"").expect("a curve");
        let points = &line(&got, 0).points;
        let (across, up) = (numbers(&says["false_alarms"]), numbers(&says["found"]));
        assert_eq!(points.len(), across.len());
        for ((x, y), (across, up)) in points.iter().zip(across.into_iter().zip(up)) {
            assert!(close(*x, across * 100.0) && close(y.expect("a number"), up * 100.0));
        }
        let area = says["area"].as_f64().expect("an area");
        let one = &chart(&got).series[0];
        assert_eq!(
            (&one.name[..], &one.note[..]),
            ("score", &format!("{area:.2}")[..])
        );
        let Val::Number(ours) = got.now[1].value else {
            panic!("no number")
        };
        assert!((ours - area).abs() <= 0.0005, "{ours} {area}");
    }

    #[test]
    fn every_model_has_its_curve() {
        let sql = "FROM (VALUES ('new', 'yes', 0.9), ('new', 'no', 0.1), ('old', 'yes', 0.5),
                   ('old', 'no', 0.5), ('one', 'no', 0.5), ('new', NULL, 1)) AS t(m, t, s)";
        let got = figure(sql, &format!("{SHOW}, by = \"m\"")).expect("curves");
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["new", "old", "Guessing"]);
        assert_eq!(
            got.left_out,
            ["1 row without a value left out", "one has only one class"]
        );
        // The same score for both is one step to the side and up at once.
        assert_eq!(
            line(&got, 1).points,
            [(0.0, Some(0.0)), (100.0, Some(100.0))]
        );
        assert_eq!(line(&got, 0).said[1][1], Said::share("Found", 1, 1, "t"));
        assert_eq!(chart(&got).percent, Some(Percent::Both));
    }

    #[test]
    fn a_long_curve_has_fewer_points_and_the_same_area() {
        let sql = "SELECT i % 3 = 0 AS t, (i * 7919) % 20011 + (i % 3 = 0)::INTEGER * 5000 AS s
                   FROM range(20000) AS r(i)";
        let got = figure(sql, SHOW).expect("a curve");
        let points = &line(&got, 0).points;
        assert!((100..=402).contains(&points.len()), "{}", points.len());
        assert_eq!(points[points.len() - 1], (100.0, Some(100.0)));
        assert!(points.is_sorted());
    }

    #[test]
    fn what_is_to_be_found_must_be_clear() {
        let sql = "FROM (VALUES ('cat', 1.0), ('dog', 0.2)) AS t(t, s)";
        let why = figure(sql, SHOW).expect_err("not clear");
        assert_eq!(
            why,
            "say with `positive` which value of `t` is to be found: `cat` or `dog`"
        );
        assert!(figure(sql, &format!("{SHOW}, positive = \"cat\"")).is_ok());
        let why = figure(sql, &format!("{SHOW}, positive = \"cow\"")).expect_err("never there");
        assert_eq!(why, "`t` never has the value `cow`, which `positive` names");
        let three = "SELECT i AS t, i AS s FROM range(3) AS r(i)";
        let why = figure(three, SHOW).expect_err("three");
        assert!(why.starts_with("`t` has 3 different values"), "{why}");
        for none in [
            "SELECT 1 AS t, 1 AS s WHERE false",
            "SELECT 1 AS t, 1 AS s",
            "SELECT 'no' AS t, 1 AS s",
            "SELECT i AS t, NULL::DOUBLE AS s FROM range(2) AS r(i)",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).contains("both classes"));
        }
    }

    /// So `colours = { new = … }` finds it. The area only stands beside the name.
    #[test]
    fn a_curve_is_called_like_its_model() {
        let sql = "SELECT i % 2 AS t, (i * 7) % 5 AS s, 'm' || i // 20 AS m FROM range(80) AS r(i)";
        let got = figure(sql, &format!("{SHOW}, by = \"m\"")).expect("curves");
        let series = &chart(&got).series;
        let names: Vec<&str> = series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["m0", "m1", "m2", "m3", "Guessing"]);
        assert_eq!((&series[0].note[..], &series[4].note[..]), ("0.50", ""));
        for (i, one) in series.iter().enumerate() {
            assert!(series[..i].iter().all(|other| other.colour != one.colour));
        }
    }

    /// Several models in one curve would say nothing about any of them.
    #[test]
    fn more_models_than_colours_are_refused() {
        let sql = "SELECT i % 2 AS t, i AS s, 'm' || i // 20 AS m FROM range(100) AS r(i)";
        let why = figure(sql, &format!("{SHOW}, by = \"m\"")).expect_err("too many");
        assert_eq!(
            why,
            "`m` in `t` has 5 different values, and there is room for 4 curves. Add a step that \
             keeps those to compare"
        );
    }
}
