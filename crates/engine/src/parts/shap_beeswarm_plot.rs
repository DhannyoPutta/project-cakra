//! How much each thing that a model looks at adds to each of its guesses, or takes away.

use super::bar_chart::NOTHING;
use super::figure::{Answers, Axis, Body, Chart, Figure, Mark, Said, Series};
use super::finding::{Reason, Swarm};
use super::reading::{Reading, counted};
use super::rows::groups_not_shown;
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::duck::worker::quote;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "shap_beeswarm_plot",
    title: "SHAP beeswarm plot",
    group: Group::Model,
    about: "Why a model says what it says: for each thing that it looks at a row of points, one for \
            each guess, further to the right the more it added. Small and orange is a low value of \
            that thing, and large and blue a high one. The strongest is on top, and of many the \
            first 12 show. A step works out the SHAP values, such as with the package `shap`, and \
            gives one row for each guess and thing.",
    settings: &[
        FROM,
        Setting::needed(
            "by",
            Takes::Column,
            "the column with what the model looks at",
        ),
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with how much it added to the guess, below 0 if it took away",
        ),
        Setting::needed(
            "value",
            Takes::Numbers,
            "the column with the value it had there, which says how low or high",
        ),
    ],
    example: r#"show = { part = "shap_beeswarm_plot", from = "reasons", by = "feature", of = "shap_value", value = "feature_value" }"#,
    looks: &[&["names", "order", "format", "legend", "grid", "opacity"]],
    clash: NO_CLASH,
    count,
};

const MOST: usize = 12;
/// Of more points in one row, there is no room beside each other.
const MOST_POINTS: u64 = 300;

/// One thing that the model looks at.
struct Thing {
    name: String,
    /// How much it adds or takes away, on average.
    size: f64,
    points: u64,
    /// The values that count as low and as high for the colours.
    ends: Option<(f64, f64)>,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let (by, of) = (reading.column("by")?, reading.column("of")?);
    let value = &reading.column("value")?.name;
    let rows = format!(
        "SELECT {} AS g, {} AS n, {} AS v, row_number() OVER () AS i FROM {}",
        by.words(),
        reading.numbers("of")?,
        reading.numbers("value")?,
        reading.from()
    );
    let (all, full, groups): (u64, u64, usize) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER (g IS NOT NULL AND n IS NOT NULL),
                    count(DISTINCT g) FILTER (n IS NOT NULL) FROM ({rows})"
        ),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    reading.refuse_large(all)?;
    if full == 0 {
        return Ok(Figure::nothing(NOTHING));
    }
    let full_rows = format!("SELECT * FROM ({rows}) WHERE g IS NOT NULL AND n IS NOT NULL");
    let things = things(reading, &full_rows)?;
    let names: Vec<String> = things.iter().map(|one| one.name.clone()).collect();

    let mut left_out = Vec::new();
    if all > full {
        let empty = counted(all - full, "row", "rows");
        left_out.push(format!("{empty} without a value left out"));
    }
    if groups > things.len() {
        left_out.push(groups_not_shown(groups, things.len()));
    }
    let most = things.iter().map(|one| one.points).max().unwrap_or(0);
    if most > MOST_POINTS {
        left_out.push(match things.iter().all(|one| one.points == most) {
            true => format!(
                "{MOST_POINTS} of {} shown in each row",
                counted(most, "point", "points")
            ),
            false => format!("at most {MOST_POINTS} points shown in each row"),
        });
    }

    // By chance, and always the same ones.
    let quoted: Vec<String> = names.iter().map(|name| quote(name)).collect();
    let sql = format!(
        "SELECT f, n, v FROM (
             SELECT list_position([{}], g) - 1 AS f, n, v,
                    row_number() OVER (PARTITION BY g ORDER BY hash(i), i) AS place
             FROM ({full_rows}) WHERE f IS NOT NULL
         ) WHERE place <= {MOST_POINTS} ORDER BY f, n, v",
        quoted.join(", ")
    );
    let mut swarms: Vec<Swarm> = (0..things.len())
        .map(|up| Swarm {
            up,
            points: Vec::new(),
        })
        .collect();
    for (up, adds, value) in reading.all(&sql, |row| {
        Ok((
            row.get::<_, usize>(0)?,
            row.get(1)?,
            row.get::<_, Option<f64>>(2)?,
        ))
    })? {
        let strength = value.map(|value| match things[up].ends {
            // Halves, because the whole way can be more than a number can be.
            Some((low, high)) if low < high => {
                ((value / 2.0 - low / 2.0) / (high / 2.0 - low / 2.0)).clamp(0.0, 1.0)
            }
            _ => 0.5,
        });
        swarms[up].points.push(Reason {
            adds,
            value,
            strength,
        });
    }
    let points = swarms.iter().flat_map(|swarm| &swarm.points);
    match points.filter(|point| point.value.is_none()).count() {
        0 => {}
        1 => left_out.push("1 point has no value and is grey".to_owned()),
        many => left_out.push(format!(
            "{} have no value and are grey",
            counted(many as u64, "", "points")
        )),
    }
    Ok(Figure {
        about: format!("how much each {} adds to a guess, or takes away", by.name),
        left_out,
        now: strongest(reading, &full_rows, &things[0])?,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks: vec![Mark::Swarms {
                swarms,
                adds: of.name.clone(),
                value: value.clone(),
            }],
            ..Chart::new(
                Axis::number(None, None),
                Axis::words(names),
                Series::all(std::slice::from_ref(&of.name)),
            )
        }),
    })
}

/// The strongest ones, the first one on top. What is low and high is as in the package `shap`.
fn things(reading: &Reading<'_>, rows: &str) -> Result<Vec<Thing>, Failure> {
    let sql = format!(
        "SELECT g, avg(abs(n)) AS size, count(*),
                quantile_cont(v, 0.05), quantile_cont(v, 0.95),
                quantile_cont(v, 0.01), quantile_cont(v, 0.99), min(v), max(v)
         FROM ({rows}) GROUP BY g ORDER BY size DESC, g LIMIT {MOST}"
    );
    reading.all(&sql, |row| {
        let mut ends = None;
        for at in [3, 5, 7] {
            let both: (Option<f64>, Option<f64>) = (row.get(at)?, row.get(at + 1)?);
            if let (Some(low), Some(high)) = both
                && low < high
            {
                ends = Some((low, high));
                break;
            }
        }
        Ok(Thing {
            name: row.get(0)?,
            size: row.get(1)?,
            points: row.get(2)?,
            ends,
        })
    })
}

/// What the lowest and the highest tenth of the values do, of the thing that counts most. If nearly
/// all are the same, such as with a rare yes, low and high are those of the colours.
fn strongest(reading: &Reading<'_>, rows: &str, thing: &Thing) -> Result<Vec<Said>, Failure> {
    let name = visible(&thing.name);
    let average = vec![Said::number(&format!("{name}, on average"), thing.size)];
    let Some((least, most)) = thing.ends else {
        return Ok(average);
    };
    let own = format!("SELECT n, v FROM ({rows}) WHERE g = {}", quote(&thing.name));
    let (low, high): (Option<f64>, Option<f64>) = reading.one(
        &format!(
            "WITH own AS ({own}), tenths AS (
                 SELECT quantile_cont(v, 0.1) AS low, quantile_cont(v, 0.9) AS high FROM own
             ), ends AS (
                 SELECT CASE WHEN low < high THEN low ELSE {least:?}::DOUBLE END AS low,
                        CASE WHEN low < high THEN high ELSE {most:?}::DOUBLE END AS high FROM tenths
             )
             SELECT avg(n) FILTER (v <= low), avg(n) FILTER (v >= high) FROM own, ends"
        ),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(match (low, high) {
        (Some(low), Some(high)) => vec![
            Said::number(&format!("{name}, low values"), low),
            Said::number("high values", high),
        ],
        _ => average,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::figure::Kind;
    use crate::parts::testing::{chart, close, expected, figure, why_nothing};

    const SHOW: &str = "shap_beeswarm_plot, by = \"g\", of = \"n\", value = \"v\"";

    fn swarms(figure: &Figure) -> Vec<(&str, &[Reason])> {
        let (Mark::Swarms { swarms, .. }, Kind::Words { words }) =
            (&chart(figure).marks[0], &chart(figure).up.kind)
        else {
            panic!("{figure:?}")
        };
        let all = swarms
            .iter()
            .map(|one| (&words[one.up][..], &one.points[..]));
        all.collect()
    }

    #[test]
    fn the_order_and_the_colours_are_those_of_shap() {
        let (sql, says) = expected("shap_beeswarm_plot");
        let show = "shap_beeswarm_plot, by = \"feature\", of = \"adds\", value = \"value\"";
        let got = figure(&sql, show).expect("points");
        let names: Vec<&str> = swarms(&got).iter().map(|one| one.0).collect();
        assert_eq!(serde_json::json!(names), says["order"]);
        for (name, points) in swarms(&got) {
            let theirs = says["points"][name].as_array().expect("points");
            assert_eq!(points.len(), theirs.len());
            for (ours, theirs) in points.iter().zip(theirs) {
                let their = |i: usize| theirs[i].as_f64().expect("a number");
                assert!(close(ours.adds, their(0)), "{name}");
                assert!(
                    close(ours.strength.expect("a value"), their(1)),
                    "{name} {ours:?}"
                );
                assert_eq!(ours.value, Some(their(2)));
            }
        }
        assert_eq!(
            got.about,
            "how much each feature adds to a guess, or takes away"
        );
    }

    #[test]
    fn the_strongest_one_says_what_low_and_high_values_do() {
        let sql = "SELECT 'heat' AS g, i AS v, 50 - i AS n FROM range(1, 100) AS r(i)";
        let got = figure(sql, SHOW).expect("points");
        // The lowest tenth goes from 1 to 10 and the highest one from 90 to 99.
        assert_eq!(
            got.now,
            [
                Said::number("heat, low values", 44.5),
                Said::number("high values", -44.5)
            ]
        );
    }

    /// Both ends of nearly all rows are 0, so they say nothing about the rows with 1.
    #[test]
    fn a_rare_yes_is_the_high_value() {
        let sql =
            "SELECT 'card' AS g, (i < 4)::INTEGER AS v, CASE WHEN i < 4 THEN 10 ELSE -1 END AS n
                   FROM range(100) AS r(i)";
        let got = figure(sql, SHOW).expect("points");
        assert_eq!(
            got.now,
            [
                Said::number("card, low values", -1.0),
                Said::number("high values", 10.0)
            ]
        );
    }

    #[test]
    fn a_thing_without_values_or_with_the_same_ones_is_in_the_middle() {
        let sql = "SELECT * FROM (VALUES ('a', 1.0, 5), ('a', NULL, 7), ('a', 1.0, -9), ('b', 2.0, NULL)) AS t(g, v, n)";
        let got = figure(sql, SHOW).expect("points");
        let swarms = swarms(&got);
        assert_eq!(swarms.len(), 1);
        let strengths: Vec<Option<f64>> = swarms[0].1.iter().map(|one| one.strength).collect();
        assert_eq!(strengths, [Some(0.5), Some(0.5), None]);
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "1 point has no value and is grey"
            ]
        );
        assert_eq!(got.now, [Said::number("a, on average", 7.0)]);
        for none in [
            "SELECT 'a' AS g, 1 AS v, NULL::DOUBLE AS n",
            "SELECT 'a' AS g, 1 AS v, 1 AS n WHERE false",
        ] {
            assert_eq!(why_nothing(&figure(none, SHOW).expect("nothing")), NOTHING);
        }
        let words = figure("SELECT 'a' AS g, 'x' AS v, 1 AS n", SHOW);
        assert_eq!(words.expect_err("words"), "`v` in `t` has no numbers");
    }

    #[test]
    fn of_many_things_and_points_some_are_shown() {
        let sql =
            "SELECT 'g' || (i % 20) AS g, i AS v, (i % 20) * 1.0 AS n FROM range(20000) AS r(i)";
        let got = figure(sql, SHOW).expect("points");
        let swarms = swarms(&got);
        assert_eq!((swarms.len(), swarms[0].0), (12, "g19"));
        assert!(swarms.iter().all(|one| one.1.len() == 300));
        assert_eq!(
            got.left_out,
            [
                "8 more groups not shown",
                "300 of 1,000 points shown in each row"
            ]
        );
        assert_eq!(figure(sql, SHOW).expect("again"), got);
    }

    #[test]
    fn only_points_that_are_shown_are_counted_as_grey() {
        let sql = "SELECT 'a' AS g, NULL::DOUBLE AS v, i AS n FROM range(1000) AS r(i)";
        let got = figure(sql, SHOW).expect("points");
        assert_eq!(
            got.left_out,
            [
                "300 of 1,000 points shown in each row",
                "300 points have no value and are grey"
            ]
        );
    }
}
