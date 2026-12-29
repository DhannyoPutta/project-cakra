//! What a model said against what it really was, for numbers.

use super::bar_chart::NOTHING;
use super::figure::{Answers, Axis, Body, Chart, Colour, Figure, Line, Mark, Rule, Said, Series};
use super::reading::{Reading, counted};
use super::rows::{Parts, Rows};
use super::scatter_plot::{self, Place};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::run::Failure;

const TRUTH: Setting = Setting::needed("truth", Takes::Numbers, "the column with the real numbers");
const PREDICTED: Setting = Setting::needed(
    "predicted",
    Takes::Numbers,
    "the column with what the model said",
);

pub(super) const REAL: Part = Part {
    name: "actual_vs_predicted",
    title: "Actual vs. predicted",
    group: Group::Model,
    about: "One point for each row, by its real number and what a model said. Take it to see how \
            far off a model is that predicts numbers. On the dashed line it was exactly right.",
    settings: &[FROM, TRUTH, PREDICTED],
    example: r#"show = { part = "actual_vs_predicted", from = "guesses", truth = "cups", predicted = "guess" }"#,
    looks: &[look::AXES, look::POINTS],
    clash: NO_CLASH,
    count: real,
};

pub(super) const RESIDUALS: Part = Part {
    name: "residual_plot",
    title: "Residual plot",
    group: Group::Model,
    about: "Predicted minus real for each row, against what was predicted. Take it to see whether \
            a model is often too high or too low, and where it misses most.",
    settings: &[FROM, TRUTH, PREDICTED],
    example: r#"show = { part = "residual_plot", from = "guesses", truth = "cups", predicted = "guess" }"#,
    looks: &[look::AXES, look::POINTS],
    clash: NO_CLASH,
    count: residuals,
};

/// How far off a model is, over all rows.
struct Off {
    average: f64,
    /// What it explains of how much the real numbers differ. Nothing if they are all the same.
    r2: Option<f64>,
    /// Above zero if it says too much.
    mean: f64,
    nine_of_ten: f64,
    /// The smallest and the largest number of both columns.
    ends: (f64, f64),
}

fn real(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(reading, &real_place(reading)?, "truth")?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let off = off(reading, &rows, "n - p", "p")?;
    let (truth, predicted) = names(reading)?;
    let mut left_out = left_out(&rows);
    let mut now = said([("Off on average", off.average)]);
    match off.r2 {
        Some(r2) => now.push(Said::number("R²", r2)),
        None => left_out.push("no R², because all real numbers are the same".to_owned()),
    }
    let mut marks = scatter_plot::dots(reading, &rows, 1)?;
    let (low, high) = off.ends;
    marks.push(Mark::Line(Line {
        series: 1,
        points: vec![(low, Some(low)), (high, Some(high))],
        is_dashed: true,
        is_guide: true,
        ..Line::default()
    }));
    Ok(Figure {
        about: format!("{predicted} against {truth}, {}", points_of(&rows)),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks,
            ..Chart::new(
                rows.across,
                Axis::number(None, None),
                vec![
                    Series::new(predicted, Colour::Blue),
                    Series::new("Exactly right", Colour::Grey),
                ],
            )
        }),
        now,
    })
}

fn residuals(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(reading, &residual_place(reading)?, "predicted")?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let off = off(reading, &rows, "n", "p - n")?;
    let (truth, predicted) = names(reading)?;
    let side = match off.mean < 0.0 {
        true => "Too low on average",
        false => "Too high on average",
    };
    let mut marks = scatter_plot::dots(reading, &rows, 1)?;
    marks.push(Mark::Rule(Rule {
        is_upright: false,
        at: 0.0,
        name: String::new(),
        is_event: false,
    }));
    Ok(Figure {
        about: format!(
            "{predicted} minus {truth}, too high above the line, {}",
            points_of(&rows)
        ),
        left_out: left_out(&rows),
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks,
            ..Chart::new(
                rows.across,
                Axis::number(None, None),
                vec![Series::new(
                    format!("{predicted} minus {truth}"),
                    Colour::Blue,
                )],
            )
        }),
        now: said([
            (side, off.mean.abs()),
            ("9 of 10 are within", off.nine_of_ten),
        ]),
    })
}

/// What each point of `actual_vs_predicted` stands for.
pub(super) fn real_place(reading: &Reading<'_>) -> Result<Place, Failure> {
    Ok(Place {
        from: reading.from().to_owned(),
        across: reading.numbers("truth")?,
        number: reading.numbers("predicted")?,
        known: &["truth", "predicted"],
    })
}

/// The same for `residual_plot`, where the real number is not in the chart.
pub(super) fn residual_place(reading: &Reading<'_>) -> Result<Place, Failure> {
    let [truth, predicted] = [reading.numbers("truth")?, reading.numbers("predicted")?];
    Ok(Place {
        from: reading.from().to_owned(),
        number: format!(
            "CASE WHEN isfinite(({predicted}) - ({truth})) THEN ({predicted}) - ({truth}) END"
        ),
        across: predicted,
        known: &["predicted"],
    })
}

fn names(reading: &Reading<'_>) -> Result<(String, String), Failure> {
    let name = |setting| Ok::<_, Failure>(reading.column(setting)?.name.clone());
    Ok((name("truth")?, name("predicted")?))
}

fn rows(reading: &Reading<'_>, place: &Place, across: &str) -> Result<Rows, Failure> {
    let axis = Axis::number(None, None).named(&reading.column(across)?.name);
    Rows::new(
        reading,
        Parts {
            place: (place.across.clone(), axis),
            group: ("0".to_owned(), Vec::new()),
            number: place.number.clone(),
            name: "NULL".to_owned(),
        },
    )
}

/// Without what is too large for a number.
fn said<const MANY: usize>(all: [(&str, f64); MANY]) -> Vec<Said> {
    let all = all.into_iter().filter(|(_, number)| number.is_finite());
    all.map(|(name, number)| Said::number(name, number))
        .collect()
}

fn points_of(rows: &Rows) -> String {
    counted(rows.all - rows.empty, "row", "rows")
}

fn left_out(rows: &Rows) -> Vec<String> {
    let mut left_out = rows.left_out();
    left_out.extend(scatter_plot::sampled(rows));
    left_out
}

/// `missed` is predicted minus real, and `real` the real number, both of a row of `rows`.
fn off(reading: &Reading<'_>, rows: &Rows, missed: &str, real: &str) -> Result<Off, Failure> {
    let sql = format!(
        "WITH own AS (
             SELECT {missed} AS e, {real} AS t, p, n FROM ({}) WHERE n IS NOT NULL
         ), middle AS (SELECT avg(t) AS m FROM own)
         SELECT avg(abs(e)), sum(e * e), sum((t - m) * (t - m)), avg(e),
                quantile_cont(abs(e), 0.9), min(least(p, n)), max(greatest(p, n)), min(t) = max(t)
         FROM own, middle",
        rows.placed()
    );
    reading.one(&sql, |row| {
        let (missed, differ): (f64, f64) = (row.get(1)?, row.get(2)?);
        let is_same: bool = row.get(7)?;
        let r2 = 1.0 - missed / differ;
        Ok(Off {
            average: row.get(0)?,
            r2: Some(r2).filter(|r2| !is_same && r2.is_finite()),
            mean: row.get(3)?,
            nine_of_ten: row.get(4)?,
            ends: (row.get(5)?, row.get(6)?),
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, dots, expected, figure, line, row, why_nothing};
    use crate::parts::{Figure, Mark, Said, Val};

    const REAL: &str = "actual_vs_predicted, truth = \"t\", predicted = \"p\"";
    const OFF: &str = "residual_plot, truth = \"t\", predicted = \"p\"";

    fn number(said: &Said) -> f64 {
        match said.value {
            Val::Number(number) => number,
            ref other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_says_the_same_as_scikit_learn() {
        let (sql, says) = expected("regression");
        let says = |name: &str| says[name].as_f64().expect(name);
        let both = "truth = \"cups\", predicted = \"guess\"";
        let got = figure(&sql, &format!("actual_vs_predicted, {both}")).expect("points");
        assert!(close(number(&got.now[0]), says("off")));
        assert!(close(number(&got.now[1]), says("r2")));
        assert_eq!(dots(&got, 0).0.len(), 150);
        assert_eq!(got.about, "guess against cups, 150 rows");
        let got = figure(&sql, &format!("residual_plot, {both}")).expect("points");
        assert_eq!(got.now[0].name, "Too low on average");
        assert!(close(number(&got.now[0]), -says("mean")));
        assert!(close(number(&got.now[1]), says("nine_of_ten")));
    }

    #[test]
    fn a_point_is_where_both_numbers_are() {
        let sql = "FROM (VALUES (10, 12.5, 'Ana'), (-20, -26, 'Ben'), (5, NULL, 'Cem'), (NULL, 5, 'Dee')) AS t(t, p, who)";
        let got = figure(sql, REAL).expect("points");
        assert_eq!(dots(&got, 0).0, [(-20.0, -26.0), (10.0, 12.5)]);
        // The line goes as far as the points, on both axes.
        let right = line(&got, 1);
        assert_eq!(right.points, [(-26.0, Some(-26.0)), (12.5, Some(12.5))]);
        assert!(right.is_guide);
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
        let got = figure(sql, OFF).expect("points");
        assert_eq!(dots(&got, 0).0, [(-26.0, -6.0), (12.5, 2.5)]);
        assert!(matches!(&chart(&got).marks[1], Mark::Rule(rule) if rule.at == 0.0));
        assert_eq!(got.now[0], Said::number("Too low on average", 1.75));
        // What the point itself does not say.
        let who = row(sql, REAL, (10.0, 12.5)).expect("a row");
        assert_eq!(who, [Said::words("who", "Ana")]);
        let who = row(sql, OFF, (-26.0, -6.0)).expect("a row");
        assert_eq!(who, [Said::words("t", "-20"), Said::words("who", "Ben")]);
    }

    #[test]
    fn one_row_or_the_same_number_everywhere_has_no_r2() {
        for sql in [
            "SELECT 3 AS t, 4 AS p",
            "SELECT 3 AS t, i AS p FROM range(5) AS r(i)",
        ] {
            let got = figure(sql, REAL).expect(sql);
            assert_eq!(got.now.len(), 1);
            assert_eq!(
                got.left_out,
                ["no R², because all real numbers are the same"]
            );
        }
        for none in [
            "SELECT 1 AS t, 1 AS p WHERE false",
            "SELECT NULL::DOUBLE AS t, 1 AS p",
        ] {
            for show in [REAL, OFF] {
                assert!(why_nothing(&figure(none, show).expect(none)).starts_with("There is"));
            }
        }
        let why = figure("SELECT 'a' AS t, 1 AS p", REAL).expect_err("words");
        assert_eq!(why, "`t` in `t` has no numbers");
    }

    #[test]
    fn of_very_many_some_are_shown_and_all_count() {
        let sql = "SELECT i AS t, i + 2 AS p FROM range(25000) AS r(i)";
        for show in [REAL, OFF] {
            let got = figure(sql, show).expect("points");
            assert_eq!(dots(&got, 0).0.len(), 20_000);
            assert_eq!(got.left_out, ["20,000 of 25,000 points shown"]);
            assert_eq!(got.now[0].value, Val::Number(2.0));
        }
    }

    #[test]
    fn numbers_as_large_as_they_can_be_are_no_mistake() {
        let sql = "FROM (VALUES (1.7e308, -1.7e308), (-1.7e308, 1.7e308), (1.0, 2.0)) AS t(t, p)";
        for show in [REAL, OFF] {
            let got = figure(sql, show).expect("points");
            let text = serde_json::to_string(&got).expect("text");
            assert_eq!(serde_json::from_str::<Figure>(&text).expect(&text), got);
        }
    }
}
