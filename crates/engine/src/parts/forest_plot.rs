//! What several studies or groups found, each with its range, and what they say together.

use super::certain::Estimate;
use super::figure::{Axis, Body, Chart, Figure, Mark, Said, Series, Val};
use super::ranking::without_value;
use super::reading::{Reading, counted};
use super::student::NORMAL;
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "forest_plot",
    title: "Forest plot",
    group: Group::Certainty,
    about: "One line for each study or group: its estimate, the range where the true one could be, \
            and a dashed line where nothing differs. A diamond below is what all say together. Take \
            it when each row of a result already has an estimate and a range. The overall result is \
            weighted by inverse variance (fixed effect): the narrower a range, the more it counts.",
    settings: &[
        FROM,
        Setting::needed(
            "by",
            Takes::Column,
            "the column with the studies or groups, one row each",
        ),
        Setting::needed("of", Takes::Numbers, "the column with the estimates"),
        Setting::needed(
            "low",
            Takes::Numbers,
            "the column with the lower ends of the ranges. To count an overall result, these must \
             be ranges for 95 times of 100",
        ),
        Setting::needed("high", Takes::Numbers, "the column with their upper ends"),
        Setting::free(
            "compares",
            Takes::OneOf {
                words: &["difference", "ratio"],
            },
            "what the estimates are. A difference is 0 where nothing differs, and a ratio, such as \
             twice as many, is 1",
        ),
        Setting::free(
            "overall",
            Takes::Text,
            "the name of the row with the overall result, if the table has one. Without it, the \
             overall result is counted from all rows",
        ),
    ],
    example: r#"show = { part = "forest_plot", from = "menu_test", by = "shop", of = "more_cups", low = "low", high = "high" }"#,
    looks: &[look::LYING],
    clash: NO_CLASH,
    count,
};

/// More lines cannot be read, and without some of them the overall result would look wrong.
const MOST: u64 = 40;

/// What a row with the overall result is often called, in small letters.
const OVERALL: &str = "overall";

const NOTHING: &str =
    "There is nothing to draw yet, because no row has an estimate with both ends of its range.";

struct Row {
    name: String,
    value: f64,
    from: f64,
    to: f64,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let of = &reading.column("of")?.name;
    let by = &reading.column("by")?.name;
    let is_ratio = reading.word("compares") == "ratio";
    let (mut rows, empty) = rows(reading, is_ratio)?;
    let mut left_out: Vec<String> = without_value(empty).into_iter().collect();
    let mut overall = None;
    if let Some(wanted) = reading.show.text("overall") {
        let Some(at) = rows.iter().position(|row| row.name == wanted) else {
            return Err(Failure::new(format!(
                "`{}` has no row with an estimate and a range that is called `{}`, which `overall` \
                 names",
                visible(by),
                visible(wanted)
            )));
        };
        overall = Some((rows.remove(at), None));
    } else if let Some(row) = rows.iter().find(|row| row.name.to_lowercase() == OVERALL) {
        // To count it again as one of the studies would give a wrong result.
        left_out.push(format!(
            "no overall result, because a row is called `{}`. If it has that result, name it with \
             the setting `overall`",
            row.name
        ));
    } else if rows.len() > 1 {
        match together(&rows, is_ratio) {
            Ok((value, from, to)) => {
                let row = Row {
                    name: "Overall".to_owned(),
                    value,
                    from,
                    to,
                };
                overall = Some((row, Some(rows.len() as u64)));
            }
            Err(why) => left_out.push(why),
        }
    }
    if rows.is_empty() && overall.is_none() {
        return Ok(Figure::nothing(NOTHING));
    }
    let is_counted = matches!(overall, Some((_, Some(_))));
    let has_overall = overall.is_some();
    let rows = rows.into_iter().map(|row| (row, None)).chain(overall);
    let mut names = Vec::new();
    let mut estimates: Vec<Estimate> = Vec::new();
    for (row, of_rows) in rows {
        let Row {
            value, from, to, ..
        } = row;
        let mut said = vec![
            Said::number(of, value),
            Said {
                name: "From".to_owned(),
                value: Val::Range { from, to },
            },
        ];
        said.extend(of_rows.map(|rows| Said::rows("Rows", rows)));
        estimates.push(Estimate {
            up: names.len(),
            value,
            from,
            to,
            is_overall: false,
            said,
        });
        names.push(row.name);
    }
    let mut now = Vec::new();
    if let Some(last) = estimates.last_mut() {
        last.is_overall = has_overall;
        now.push(Said::words("", &names[last.up]));
        now.extend(last.said.iter().take(2).cloned());
    }
    let weights = match is_counted {
        true => ", the narrower a range, the more it counts overall",
        false => "",
    };
    Ok(Figure {
        about: format!("{of} by {by}{weights}"),
        left_out,
        body: Body::Chart(Chart {
            marks: vec![Mark::Estimates {
                series: 0,
                estimates,
                is_ratio,
            }],
            ..Chart::new(
                Axis::number(None, None).named(of),
                Axis::words(names),
                Series::all(std::slice::from_ref(of)),
            )
        }),
        now,
    })
}

/// All that have what they need, as they stand in the table, and how many have not.
fn rows(reading: &Reading<'_>, is_ratio: bool) -> Result<(Vec<Row>, u64), Failure> {
    let by = reading.column("by")?;
    let table = visible(&reading.table().called);
    let rows = format!(
        "SELECT row_number() OVER () AS i, {} AS w, {} AS n, {} AS a, {} AS b FROM {}",
        by.words(),
        reading.numbers("of")?,
        reading.numbers("low")?,
        reading.numbers("high")?,
        reading.from()
    );
    let there = "w IS NOT NULL AND n IS NOT NULL AND a IS NOT NULL AND b IS NOT NULL";
    let (all, own, names): (u64, u64, u64) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER ({there}), count(DISTINCT w) FILTER ({there})
             FROM ({rows})"
        ),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    if own > names {
        return Err(Failure::new(format!(
            "`{table}` has several rows with the same `{}`, and there is one line for each",
            visible(&by.name),
        )));
    }
    if own > MOST {
        return Err(Failure::new(format!(
            "`{table}` has {}, and there is room for {MOST} lines. Add a step that keeps those to \
             compare",
            counted(own, "row", "rows"),
        )));
    }
    let rows = reading.all(
        &format!("SELECT w, n, a, b FROM ({rows}) WHERE {there} ORDER BY i"),
        |row| {
            Ok(Row {
                name: row.get(0)?,
                value: row.get(1)?,
                from: row.get(2)?,
                to: row.get(3)?,
            })
        },
    )?;
    for row in &rows {
        let name: String = row.name.chars().take(40).collect();
        let name = visible(&name);
        if row.value < row.from || row.value > row.to {
            return Err(Failure::new(format!(
                "the estimate of `{name}` is not between its `low` and its `high`"
            )));
        }
        if is_ratio && row.from <= 0.0 {
            return Err(Failure::new(format!(
                "a ratio is always above 0, and the range of `{name}` is not. If these are \
                 differences, leave out `compares`"
            )));
        }
    }
    Ok((rows, all - own))
}

/// The average of all estimates, and its range. Each counts by its inverse variance, so this takes
/// for granted that all of them look for the same true number (a fixed effect). What a ratio
/// multiplies by is added up as its logarithm.
fn together(rows: &[Row], is_ratio: bool) -> Result<(f64, f64, f64), String> {
    let put = |one: f64| if is_ratio { one.ln() } else { one };
    let back = |one: f64| if is_ratio { one.exp() } else { one };
    // How wide each range is, against the narrowest one, so that no square is too large.
    let wide = |row: &Row| put(row.to) - put(row.from);
    let narrowest = rows.iter().map(wide).fold(f64::INFINITY, f64::min);
    if narrowest <= 0.0 {
        return Err("no overall result, because a range has no width".to_owned());
    }
    let weights: Vec<f64> = rows
        .iter()
        .map(|row| (narrowest / wide(row)).powi(2))
        .collect();
    let all: f64 = weights.iter().sum();
    let each = rows.iter().zip(&weights);
    let middle: f64 = each
        .map(|(row, weight)| put(row.value) * (weight / all))
        .sum();
    let error = narrowest / (2.0 * NORMAL) / all.sqrt();
    let result = [middle, middle - NORMAL * error, middle + NORMAL * error].map(back);
    match result.iter().all(|one| one.is_finite()) {
        true => Ok((result[0], result[1], result[2])),
        false => Err("no overall result, because the numbers are too large".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Estimate, Figure, Kind, Mark, Said, Val};

    const SHOW: &str = "forest_plot, by = \"s\", of = \"n\", low = \"a\", high = \"b\"";

    fn estimates(figure: &Figure) -> (&[String], &[Estimate]) {
        let Kind::Words { words } = &chart(figure).up.kind else {
            panic!("no words")
        };
        match &chart(figure).marks[0] {
            Mark::Estimates { estimates, .. } => (words, estimates),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_overall_result_is_the_same_as_that_of_numpy() {
        for (name, compares) in [
            ("forest_plot", "difference"),
            ("forest_plot_ratio", "ratio"),
        ] {
            let (sql, says) = expected(name);
            let got = figure(&sql, &format!("{SHOW}, compares = \"{compares}\"")).expect(name);
            let (names, all) = estimates(&got);
            let last = all.last().expect("overall");
            assert!(last.is_overall);
            assert_eq!(names[last.up], "Overall");
            let says = numbers(&says["overall"]);
            for (ours, theirs) in [last.value, last.from, last.to].into_iter().zip(says) {
                assert!(close(ours, theirs), "{name}: {ours} {theirs}");
            }
        }
    }

    const SHOPS: &str = "FROM (VALUES ('Harbour', 8, 3, 13), ('Station', -4, -9, 1),
                         ('Closed', 1, NULL, 3)) AS t(s, n, a, b)";

    #[test]
    fn equal_ranges_count_the_same() {
        let got = figure(SHOPS, SHOW).expect("lines");
        let (names, all) = estimates(&got);
        assert_eq!(names, ["Harbour", "Station", "Overall"]);
        assert_eq!((all[1].value, all[1].from, all[1].to), (-4.0, -9.0, 1.0));
        assert!(!all[1].is_overall);
        // With two of them, the range is narrower by the root of 2.
        assert!(close(all[2].value, 2.0) && close(all[2].to, 2.0 + 5.0 / 2_f64.sqrt()));
        assert_eq!(all[2].said[2], Said::rows("Rows", 2));
        assert_eq!(got.now[0], Said::words("", "Overall"));
        assert_eq!(
            got.about,
            "n by s, the narrower a range, the more it counts overall"
        );
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn a_row_can_be_the_overall_result() {
        let got = figure(SHOPS, &format!("{SHOW}, overall = \"Harbour\"")).expect("lines");
        let (names, all) = estimates(&got);
        assert_eq!(names, ["Station", "Harbour"]);
        assert!(all[1].is_overall && all[1].value == 8.0);
        assert_eq!(got.about, "n by s");
        let why = figure(SHOPS, &format!("{SHOW}, overall = \"Closed\"")).expect_err("no range");
        assert!(why.contains("`Closed`, which `overall` names"), "{why}");
    }

    #[test]
    fn what_cannot_be_counted_together_says_why() {
        let one = figure("SELECT 'a' AS s, 1 AS n, 0 AS a, 2 AS b", SHOW).expect("one");
        assert_eq!(estimates(&one).0, ["a"]);
        assert!(!estimates(&one).1[0].is_overall);
        let flat = "FROM (VALUES ('a', 1, 1, 1), ('b', 2, 1, 3)) AS t(s, n, a, b)";
        let flat = figure(flat, SHOW).expect("lines");
        assert_eq!(
            flat.left_out,
            ["no overall result, because a range has no width"]
        );
        assert_eq!(estimates(&flat).1.len(), 2);
        let large = "FROM (VALUES ('a', 0, -1.7e308, 1.7e308), ('b', 0, -1.7e308, 1.7e308)) AS t(s, n, a, b)";
        let large = figure(large, SHOW).expect("lines");
        assert_eq!(
            large.left_out,
            ["no overall result, because the numbers are too large"]
        );
    }

    #[test]
    fn wrong_rows_are_refused() {
        for (sql, more, says) in [
            (
                "SELECT 'a' AS s, 5 AS n, 1 AS a, 2 AS b",
                "",
                "the estimate of `a` is not between",
            ),
            (
                "SELECT 'a' AS s, 1 AS n, 0 AS a, 2 AS b",
                ", compares = \"ratio\"",
                "always above 0",
            ),
            (
                "SELECT 'a' AS s, 1 AS n, 0 AS a, 2 AS b FROM range(2)",
                "",
                "several rows",
            ),
            (
                "SELECT 'a' || i AS s, 1 AS n, 0 AS a, 2 AS b FROM range(41) AS r(i)",
                "",
                "room for 40",
            ),
        ] {
            let why = figure(sql, &format!("{SHOW}{more}")).expect_err(says);
            assert!(why.contains(says), "{why}");
        }
        let empty = figure("SELECT 'a' AS s, 1 AS n, 0 AS a, NULL::INTEGER AS b", SHOW);
        assert!(why_nothing(&empty.expect("nothing")).starts_with("There is nothing"));
        let name = "w".repeat(3000);
        let long = figure(
            &format!("SELECT '{name}' AS s, 1 AS n, 0 AS a, 2 AS b"),
            SHOW,
        );
        assert_eq!(long.expect("long").now[1].value, Val::Number(1.0));
    }

    #[test]
    fn an_overall_row_is_not_counted_again() {
        let sql =
            "FROM (VALUES ('a', 1, 0, 2), ('b', 2, 1, 3), ('overall', 1.5, 1, 2)) AS t(s, n, a, b)";
        let got = figure(sql, SHOW).expect("lines");
        assert_eq!(estimates(&got).0, ["a", "b", "overall"]);
        assert!(estimates(&got).1.iter().all(|one| !one.is_overall));
        assert_eq!(
            got.left_out,
            [
                "no overall result, because a row is called `overall`. If it has that result, name it \
              with the setting `overall`"
            ]
        );
    }
}
