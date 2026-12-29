//! How well a score tells two classes apart.

use super::figure::{Answers, Axis, Body, Chart, Colour, Figure, Line, Mark, Said, Series};
use super::reading::Reading;
use super::rows::{Parts, Rows, Wanted, how_many, names, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::duck::worker::quote;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "roc_curve",
    title: "ROC curve",
    group: Group::Model,
    about: "How many a model finds against how many false alarms it raises, for every limit of its \
            score. Take it to compare models that say yes or no. The nearer to the upper left \
            corner, the better.",
    settings: &[
        FROM,
        Setting::needed(
            "truth",
            Takes::Column,
            "the column with what is true, with two classes",
        ),
        Setting::needed(
            "score",
            Takes::Numbers,
            "the column with how sure the model is, higher for yes",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the model, one curve each",
        ),
        Setting::free(
            "positive",
            Takes::Text,
            "the class in `truth` that is to be found. It is only needed if that is not clear, as \
             it is with yes and no, true and false, or 1 and 0",
        ),
    ],
    example: r#"show = { part = "roc_curve", from = "guesses", truth = "came_back", score = "score", by = "model" }"#,
    looks: &[look::AXES, &["thick", "dashes"]],
    clash: NO_CLASH,
    count,
};

/// One colour each. Grey is for guessing.
const COLOURS: [Colour; 4] = [Colour::Blue, Colour::Orange, Colour::Teal, Colour::Purple];

/// Points of one curve. More make no difference in the picture.
const MOST: u64 = 400;

/// These say that something is so, and not what.
const YES: &[&str] = &["true", "yes", "1", "positive"];

struct Curve {
    line: Line,
    area: f64,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let nothing =
        "There is nothing to draw yet, because both classes are needed, each with a score.";
    let truth = reading.column("truth")?;
    let classes: Vec<String> = names(reading, truth)?
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    if classes.is_empty() {
        return Ok(Figure::nothing(nothing));
    }
    let positive = positive(reading, &classes)?;
    if reading.has("by") {
        refuse_many(reading)?;
    }
    let wanted = Wanted {
        by: reading.has("by").then_some("by"),
        of: Some("score"),
        ..Wanted::NONE
    };
    // The place is whether it is one of those to be found.
    let words = truth.words();
    let is_positive = format!("(({words}) = {})::INTEGER", quote(&positive));
    let rows = Rows::new(
        reading,
        Parts {
            place: (is_positive, Axis::words(Vec::new())),
            ..parts(reading, wanted)?
        },
    )?;
    let found = match YES.contains(&&positive.to_lowercase()[..]) {
        true => &truth.name,
        false => &positive,
    };
    let mut names = rows.groups.clone();
    if names.is_empty() {
        names.push(reading.column("score")?.name.clone());
    }
    let mut series = Vec::new();
    let mut marks = Vec::new();
    let mut now = Vec::new();
    let mut left_out = rows.left_out();
    for (group, (name, colour)) in names.iter().zip(COLOURS).enumerate() {
        let Some(mut curve) = curve(reading, &rows.sql, group, found)? else {
            left_out.push(format!("{name} has only one class"));
            continue;
        };
        curve.line.series = series.len();
        series.push(Series {
            note: format!("{:.2}", curve.area),
            ..Series::new(name, colour)
        });
        marks.push(Mark::Line(curve.line));
        now.push(Said::number(name, (curve.area * 1000.0).round() / 1000.0));
    }
    if marks.is_empty() {
        return Ok(Figure::nothing(nothing));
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
        about: format!("{}, found against false alarms, in percent", truth.name),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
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

/// Elsewhere rare groups become one, but one curve of several models says nothing about any.
fn refuse_many(reading: &Reading<'_>) -> Result<(), Failure> {
    let by = reading.column("by")?;
    let models = names(reading, by)?.len();
    if models <= COLOURS.len() {
        return Ok(());
    }
    Err(Failure::new(format!(
        "`{}` in `{}` has {} different values, and there is room for {} curves. Add a step that \
         keeps those to compare",
        visible(&by.name),
        visible(&reading.table().called),
        how_many(models),
        COLOURS.len()
    )))
}

/// Which class is to be found.
fn positive(reading: &Reading<'_>, classes: &[String]) -> Result<String, Failure> {
    let column = &reading.column("truth")?.name;
    if let Some(wanted) = reading.show.text("positive") {
        return match classes.iter().find(|one| *one == wanted) {
            Some(one) => Ok(one.clone()),
            None => Err(Failure::new(format!(
                "`{}` never has the value `{}`, which `positive` names",
                visible(column),
                visible(wanted)
            ))),
        };
    }
    if classes.len() > 2 {
        return Err(Failure::new(format!(
            "`{}` has {} different values. Say with `positive` which one is to be found",
            visible(column),
            classes.len()
        )));
    }
    let is_known = |one: &&String| YES.contains(&&one.to_lowercase()[..]);
    if let Some(one) = classes.iter().find(is_known) {
        return Ok(one.clone());
    }
    // Only the other one ever came.
    let others = ["false", "no", "0", "negative"];
    if let [only] = classes
        && others.contains(&&only.to_lowercase()[..])
    {
        return Ok("yes".to_owned());
    }
    let either: Vec<String> = classes
        .iter()
        .map(|one| format!("`{}`", visible(one)))
        .collect();
    Err(Failure::new(format!(
        "say with `positive` which value of `{}` is to be found: {}",
        visible(column),
        either.join(" or ")
    )))
}

/// The rows with the same score belong to one point, because no limit can tell them apart.
fn curve(
    reading: &Reading<'_>,
    rows: &str,
    group: usize,
    found_name: &str,
) -> Result<Option<Curve>, Failure> {
    let steps = format!(
        "WITH each AS (
             SELECT n, sum(p) AS y, count(*) - sum(p) AS f FROM ({rows})
             WHERE s = {group} AND p IS NOT NULL AND n IS NOT NULL GROUP BY n
         ), steps AS (
             SELECT n, y, f, sum(y) OVER so_far AS found, sum(f) OVER so_far AS wrong,
                    sum(y) OVER () AS yes, sum(f) OVER () AS no
             FROM each WINDOW so_far AS (ORDER BY n DESC)
         )"
    );
    let ends = reading.all(
        &format!(
            "{steps} SELECT any_value(yes)::DOUBLE, any_value(no)::DOUBLE,
                    sum(f::DOUBLE * (found - y / 2.0)) FROM steps"
        ),
        |row| {
            let number = |i| row.get::<_, Option<f64>>(i);
            Ok((number(0)?, number(1)?, number(2)?))
        },
    )?;
    let Some(&(Some(yes), Some(no), Some(area))) = ends.first() else {
        return Ok(None);
    };
    if yes == 0.0 || no == 0.0 {
        return Ok(None);
    }
    // Of many points, the last one of each short part of the way.
    let sql = format!(
        "{steps} SELECT n, found::DOUBLE, wrong::DOUBLE FROM steps
         QUALIFY count(*) OVER () <= {MOST} OR row_number() OVER (
             PARTITION BY floor((found / {yes:?} + wrong / {no:?}) * {MOST} / 2) ORDER BY n
         ) = 1
         ORDER BY found, wrong"
    );
    let points = reading.all(&sql, |row| {
        Ok((
            row.get::<_, f64>(0)?,
            row.get::<_, f64>(1)?,
            row.get::<_, f64>(2)?,
        ))
    })?;
    let mut line = Line {
        points: vec![(0.0, Some(0.0))],
        said: vec![vec![Said::words("Limit", "above every score")]],
        ..Line::default()
    };
    for (score, found, wrong) in points {
        line.points
            .push((wrong / no * 100.0, Some(found / yes * 100.0)));
        line.said.push(vec![
            Said::number("Score from", score),
            Said::part("Found", found, yes, found_name),
            Said::part("False alarms", wrong, no, "the others"),
        ]);
    }
    Ok(Some(Curve {
        line,
        area: area / yes / no,
    }))
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Line, Mark, Said, Val};

    fn line(figure: &Figure, i: usize) -> &Line {
        match &chart(figure).marks[i] {
            Mark::Line(line) => line,
            other => panic!("{other:?}"),
        }
    }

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
        assert_eq!(line(&got, 0).said[1][1], Said::part("Found", 1.0, 1.0, "t"));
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
