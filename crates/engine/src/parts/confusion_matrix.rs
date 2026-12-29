//! What a model says, against what is true.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use super::figure::{Axis, Body, Cell, Chart, Colour, Figure, Mark, Said, Series, Tone, Val};
use super::reading::{Reading, counted, listed};
use super::{Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::duck::table::Column;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "confusion_matrix",
    title: "Confusion matrix",
    group: Group::Model,
    about: "What a model said against what was true: one row for each true class and one column for \
            each predicted one. Take it to see which classes a model mixes up.",
    settings: &[
        Setting {
            name: "from",
            about: "the result with one row for each prediction",
            takes: Takes::Table,
            is_needed: true,
        },
        Setting {
            name: "truth",
            about: "the column with what is true",
            takes: Takes::Column,
            is_needed: true,
        },
        Setting {
            name: "predicted",
            about: "the column with what the model said",
            takes: Takes::Column,
            is_needed: true,
        },
        Setting {
            name: "share",
            about: "what the percentages are out of: all of a true class, all that was \
                    predicted as one class, or all rows",
            takes: Takes::OneOf {
                words: &["row", "column", "all"],
            },
            is_needed: false,
        },
    ],
    example: r#"show = { part = "confusion_matrix", from = "guesses", truth = "drink", predicted = "guess" }"#,
    looks: &[look::CLASSES],
    clash: NO_CLASH,
    count,
};

/// More classes are too small to read on a card.
const MOST_CLASSES: u64 = 20;
fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let (truth, predicted) = (reading.column("truth")?, reading.column("predicted")?);
    let both = format!(
        "SELECT {} AS t, {} AS p FROM {}",
        truth.words(),
        predicted.words(),
        reading.from()
    );
    let (rows, empty, classes) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER (t IS NULL OR p IS NULL),
                    (SELECT count(DISTINCT c) FROM (
                         SELECT unnest([t, p]) AS c FROM ({both}) WHERE t IS NOT NULL AND p IS NOT NULL
                     ))
             FROM ({both})"
        ),
        |row| Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?, row.get::<_, u64>(2)?)),
    )?;
    reading.refuse_large(rows)?;
    if rows == empty {
        return Ok(Figure::nothing(
            "There is nothing to draw yet, because no row has both a true and a predicted class.",
        ));
    }
    if classes > MOST_CLASSES {
        return Err(too_many_classes(&[truth, predicted], classes, MOST_CLASSES));
    }
    let counts = counts(reading, &both)?;
    let names: BTreeSet<&String> = counts.keys().flat_map(|(t, p)| [t, p]).collect();
    let mut names: Vec<&String> = names.into_iter().collect();
    names.sort_by(|a, b| in_order(a, b));

    let of = |t: &String, p: &String| counts.get(&(t.clone(), p.clone())).copied().unwrap_or(0);
    let all: u64 = counts.values().sum();
    let row = |t: &String| names.iter().map(|p| of(t, p)).sum::<u64>();
    let column = |p: &String| names.iter().map(|t| of(t, p)).sum::<u64>();
    let share = reading.word("share");
    let mut cells = Vec::new();
    for (up, t) in names.iter().enumerate() {
        for (across, p) in names.iter().enumerate() {
            let count = of(t, p);
            let (whole, of) = match share {
                "column" => (column(p), "column"),
                "all" => (all, "all"),
                _ => (row(t), "row"),
            };
            // A class that never came has no share.
            let strength = if whole == 0 {
                0.0
            } else {
                count as f64 / whole as f64
            };
            cells.push(Cell {
                across,
                up,
                tone: if t == p { Tone::Main } else { Tone::Wrong },
                strength,
                words: vec![
                    Val::Number(count as f64),
                    Val::Percent {
                        percent: strength * 100.0,
                    },
                ],
                name: match t == p {
                    true => format!("{t}, and predicted so"),
                    false => format!("{t}, but predicted {p}"),
                },
                said: vec![Said::share("Rows", count, whole, of)],
            });
        }
    }
    let right: u64 = names.iter().map(|name| of(name, name)).sum();
    let words: Vec<String> = names.iter().map(|name| (*name).clone()).collect();
    let left_out = (empty > 0).then(|| {
        let rows = counted(empty, "row", "rows");
        format!("{rows} without a value left out")
    });
    Ok(Figure {
        about: format!(
            "{} against {}, {}",
            truth.name,
            predicted.name,
            counted(all, "row", "rows")
        ),
        left_out: left_out.into_iter().collect(),
        body: Body::Chart(Chart {
            marks: vec![Mark::Cells { cells, ramp: None }],
            ..Chart::new(
                Axis::words(words.clone()).named("predicted"),
                Axis::words(words),
                vec![
                    Series::new("Right", Colour::Blue),
                    Series::new("Wrong", Colour::Orange),
                ],
            )
        }),
        now: vec![Said::share("Right", right, all, "all")],
    })
}

/// How many rows have which true and which predicted class.
pub(super) type Counts = BTreeMap<(String, String), u64>;

/// `both` has the true class `t` and the predicted one `p`.
pub(super) fn counts(reading: &Reading<'_>, both: &str) -> Result<Counts, Failure> {
    let sql = format!(
        "SELECT t, p, count(*) FROM ({both}) WHERE t IS NOT NULL AND p IS NOT NULL GROUP BY t, p"
    );
    let all = reading.all(&sql, |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?;
    Ok(all.into_iter().collect())
}

pub(super) fn too_many_classes(columns: &[&Column], classes: u64, most: u64) -> Failure {
    let names = columns
        .iter()
        .map(|column| format!("`{}`", visible(&column.name)));
    let names: Vec<String> = names.collect();
    Failure::new(format!(
        "{} have {classes} different classes, and there is room for {most}. Add a step that puts \
         rare ones together",
        listed(&names)
    ))
}

/// First the numbers by their size, and then everything else like in a dictionary.
fn in_order(a: &str, b: &str) -> Ordering {
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(one), Ok(other)) => one.total_cmp(&other).then_with(|| a.cmp(b)),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{cells, chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Kind, Tone, Val};

    #[test]
    fn it_says_the_same_as_scikit_learn() {
        let (sql, says) = expected("confusion_matrix");
        for share in ["row", "column", "all"] {
            let show = format!(
                "confusion_matrix, truth = \"drink\", predicted = \"guess\", share = \"{share}\""
            );
            let got = figure(&sql, &show).expect(share);
            let Kind::Words { words } = &chart(&got).up.kind else {
                panic!("no words")
            };
            assert_eq!(serde_json::json!(words), says["names"]);
            assert_eq!(cells(&got).len(), 9);
            for cell in cells(&got) {
                let count = numbers(&says["counts"][cell.up])[cell.across];
                assert_eq!(cell.words[0], Val::Number(count), "{}", cell.name);
                let of = numbers(&says[share][cell.up])[cell.across];
                assert!(
                    close(cell.strength, of),
                    "{share} {}: {} {of}",
                    cell.name,
                    cell.strength
                );
                assert_eq!(cell.tone == Tone::Main, cell.across == cell.up);
            }
            let Val::Share { count, all, .. } = &got.now[0].value else {
                panic!("no share")
            };
            assert!(close(count / all, says["right"].as_f64().expect("right")));
        }
    }

    #[test]
    fn a_class_that_was_never_true_has_its_row() {
        let sql = "FROM (VALUES ('a', 'a'), ('a', 'b'), (NULL, 'a'), ('b', NULL)) AS t(t, p)";
        let got =
            figure(sql, "confusion_matrix, truth = \"t\", predicted = \"p\"").expect("a matrix");
        assert_eq!(got.about, "t against p, 2 rows");
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
        let strengths: Vec<f64> = cells(&got).iter().map(|cell| cell.strength).collect();
        assert_eq!(strengths, [0.5, 0.5, 0.0, 0.0]);
        assert_eq!(cells(&got)[1].name, "a, but predicted b");
    }

    #[test]
    fn classes_that_are_numbers_stand_by_their_size() {
        let sql = "SELECT i % 11 AS t, i % 11 AS p FROM range(22) AS r(i)";
        let got =
            figure(sql, "confusion_matrix, truth = \"t\", predicted = \"p\"").expect("a matrix");
        let Kind::Words { words } = &chart(&got).across.kind else {
            panic!("no words")
        };
        assert_eq!(words[9..], ["9", "10"]);
    }

    /// A model often gives 1.0 where the table says 1.
    #[test]
    fn the_same_number_is_the_same_class() {
        let sql = "SELECT i % 2 AS t, (i % 2)::DOUBLE AS p FROM range(4) AS r(i)";
        let got =
            figure(sql, "confusion_matrix, truth = \"t\", predicted = \"p\"").expect("a matrix");
        let names: Vec<&str> = cells(&got).iter().map(|cell| &cell.name[..]).collect();
        assert_eq!(names[0], "0, and predicted so");
        assert_eq!(names.len(), 4);
    }

    #[test]
    fn two_long_names_stay_two() {
        let sql =
            "SELECT repeat('x', 500) || i AS t, repeat('x', 500) || i AS p FROM range(2) AS r(i)";
        let got =
            figure(sql, "confusion_matrix, truth = \"t\", predicted = \"p\"").expect("a matrix");
        assert_eq!(cells(&got).len(), 4);
    }

    #[test]
    fn nothing_and_too_much_are_said() {
        let show = "confusion_matrix, truth = \"t\", predicted = \"p\"";
        for none in [
            "SELECT 1 AS t, 1 AS p WHERE false",
            "SELECT NULL::INTEGER AS t, 1 AS p",
        ] {
            assert!(
                why_nothing(&figure(none, show).expect("nothing")).starts_with("There is nothing")
            );
        }
        let why =
            figure("SELECT i AS t, i AS p FROM range(21) AS r(i)", show).expect_err("too many");
        assert_eq!(
            why,
            "`t` and `p` have 21 different classes, and there is room for 20. Add a step that puts \
             rare ones together"
        );
    }

    /// A code such as 01 is text, and not the same as 1.
    #[test]
    fn classes_that_only_look_like_the_same_number_stay_apart() {
        let sql = "FROM (VALUES ('1', '01'), ('01', '1'), ('a', '10'), ('10', '1.0'), ('2', 'a')) AS t(t, p)";
        let got =
            figure(sql, "confusion_matrix, truth = \"t\", predicted = \"p\"").expect("a matrix");
        let Kind::Words { words } = &chart(&got).across.kind else {
            panic!("no words")
        };
        assert_eq!(words[..], ["01", "1", "1.0", "2", "10", "a"]);
        assert_eq!(cells(&got).len(), 36);
    }
}
