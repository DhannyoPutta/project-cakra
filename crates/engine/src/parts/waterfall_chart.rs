//! How a number came to be another one: a bar for each change, where the one before it ended.

use super::bar_chart::NOTHING;
use super::comparing::Fall;
use super::figure::{Axis, Body, Chart, Colour, Figure, Mark, Said, Series};
use super::ordered::ordered;
use super::reading::{Reading, plain, share_of};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "waterfall_chart",
    title: "Waterfall chart",
    group: Group::Compare,
    about: "What was added and what was taken away, one after the other, and what that comes to. \
            Take it to explain why a number changed, such as the profit since last year.",
    settings: &[
        FROM,
        Setting::needed(
            "by",
            Takes::Column,
            "the column with the name of each step, in the order of the rows",
        ),
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with the changes. One below zero takes something away",
        ),
        Setting::free(
            "whole",
            Takes::Column,
            "a column with `true` for each row that is not a change but a whole, such as the \
             profit of last year. Without it, a last bar shows all changes together",
        ),
    ],
    example: r#"show = { part = "waterfall_chart", from = "profit", by = "what", of = "euros", whole = "is_whole" }"#,
    looks: &[look::FALLS],
    clash: NO_CLASH,
    count,
};

const MOST: usize = 30;
/// The series of each kind of bar.
const MORE: usize = 0;
const LESS: usize = 1;
const WHOLE: usize = 2;
const TOGETHER: &str = "All together";

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let ordered = ordered(reading, MOST)?;
    let (steps, mut left_out) = (ordered.steps, ordered.left_out);
    if steps.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let (of, by) = (&reading.column("of")?.name, &reading.column("by")?.name);
    let mut falls = Vec::new();
    let mut names = Vec::new();
    // How high the last bar ended.
    let mut height = 0.0;
    let mut largest: f64 = 0.0;
    for step in &steps {
        largest = largest.max(step.value.abs());
        let at = falls.len();
        names.push(step.name.clone());
        if !step.is_whole {
            let (series, name) = match step.value < 0.0 {
                true => (LESS, "Less"),
                false => (MORE, "More"),
            };
            let to = height + step.value;
            falls.push(Fall {
                series,
                at,
                from: height,
                to,
                said: vec![
                    Said::number(name, step.value.abs()),
                    Said::number("Comes to", to),
                ],
            });
            height = to;
            continue;
        }
        // Somebody would add up the bars and wonder.
        if at > 0 && !is_close(height, step.value, largest) {
            left_out.push(format!(
                "{} is {}, but what stands before it comes to {}",
                step.name,
                plain(step.value),
                plain(height)
            ));
        }
        height = step.value;
        falls.push(whole(at, height, of));
    }
    if !reading.has("whole") {
        names.push(TOGETHER.to_owned());
        falls.push(whole(falls.len(), height, of));
    }
    if !falls.iter().all(|fall| fall.to.is_finite()) {
        return Err(Failure::new(format!(
            "the numbers in `{of}` are too large to add up"
        )));
    }
    let mut now = vec![
        Said::words("", &names[names.len() - 1]),
        Said::number(of, height),
    ];
    let first = &steps[0];
    if first.is_whole && steps.len() > 1 && first.value > 0.0 && height != first.value {
        let by = height - first.value;
        let word = if by < 0.0 { "Less" } else { "More" };
        if by.is_finite() {
            now.push(Said::number(
                &format!("{word} than {}", first.name),
                by.abs(),
            ));
        }
        now.extend(share_of(by, first.value).map(|value| Said {
            name: "In percent".to_owned(),
            value,
        }));
    }
    Ok(Figure {
        about: format!("{of} by {by}"),
        left_out,
        now,
        body: Body::Chart(Chart {
            marks: vec![Mark::Falls { falls }],
            ..Chart::new(
                Axis::words(names),
                Axis::number(None, None),
                vec![
                    Series::new("More", Colour::Blue),
                    Series::new("Less", Colour::Orange),
                    Series::new("Whole", Colour::Grey),
                ],
            )
        }),
    })
}

fn whole(at: usize, value: f64, of: &str) -> Fall {
    Fall {
        series: WHOLE,
        at,
        from: 0.0,
        to: value,
        said: vec![Said::number(of, value)],
    }
}

/// Adding up fractions gives other last digits than whoever wrote the whole. How many depends on
/// the largest number that was added.
fn is_close(one: f64, other: f64, largest: f64) -> bool {
    (one - other).abs() <= 1e-9 * largest
}

#[cfg(test)]
mod tests {
    use super::{LESS, MORE, WHOLE};
    use crate::parts::testing::{chart, figure, why_nothing};
    use crate::parts::{Fall, Figure, Kind, Mark, Said, Val};

    fn falls(figure: &Figure) -> &[Fall] {
        match &chart(figure).marks[0] {
            Mark::Falls { falls } => falls,
            other => panic!("{other:?}"),
        }
    }

    fn ends(figure: &Figure) -> Vec<(usize, f64, f64)> {
        let falls = falls(figure).iter();
        falls.map(|one| (one.series, one.from, one.to)).collect()
    }

    fn names(figure: &Figure) -> &[String] {
        match &chart(figure).across.kind {
            Kind::Words { words } => words,
            other => panic!("{other:?}"),
        }
    }

    const PROFIT: &str = "FROM (VALUES ('Last year', 820, true), ('New shop', 240, false),
        ('Prices', 95, NULL), ('Rent', -180, false), ('Staff', -70, false),
        ('This year', 905, true)) AS t(what, euros, is_whole)";
    const SHOW: &str = "waterfall_chart, by = \"what\", of = \"euros\", whole = \"is_whole\"";

    #[test]
    fn each_bar_begins_where_the_last_one_ended() {
        let got = figure(PROFIT, SHOW).expect("a waterfall");
        assert_eq!(
            ends(&got),
            [
                (WHOLE, 0.0, 820.0),
                (MORE, 820.0, 1060.0),
                (MORE, 1060.0, 1155.0),
                (LESS, 1155.0, 975.0),
                (LESS, 975.0, 905.0),
                (WHOLE, 0.0, 905.0),
            ]
        );
        assert_eq!(
            falls(&got)[3].said,
            [Said::number("Less", 180.0), Said::number("Comes to", 975.0)]
        );
        assert!(got.left_out.is_empty());
        assert_eq!(got.now[1], Said::number("euros", 905.0));
        assert_eq!(got.now[2], Said::number("More than Last year", 85.0));
        let Val::Percent { percent } = got.now[3].value else {
            panic!("no percentage")
        };
        assert!((percent - 8500.0 / 820.0).abs() < 1e-9);
    }

    #[test]
    fn without_a_whole_there_is_one_at_the_end() {
        let sql = "FROM (VALUES ('a', 0.1), ('b', 0.2), ('c', -0.5), ('c', NULL)) AS t(w, n)";
        let got = figure(sql, "waterfall_chart, by = \"w\", of = \"n\"").expect("a waterfall");
        assert_eq!(names(&got), ["a", "b", "c", "All together"]);
        let last = falls(&got).last().expect("a bar");
        assert_eq!((last.series, last.from), (WHOLE, 0.0));
        assert!((last.to + 0.2).abs() < 1e-12);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        assert_eq!(got.now.len(), 2);
        let one = figure(
            "SELECT 'a' AS w, 0 AS n",
            "waterfall_chart, by = \"w\", of = \"n\"",
        );
        assert_eq!(
            ends(&one.expect("one")),
            [(MORE, 0.0, 0.0), (WHOLE, 0.0, 0.0)]
        );
    }

    /// Whoever reads the bars would add them up and find another number.
    #[test]
    fn a_whole_that_does_not_fit_is_said() {
        let sql = PROFIT.replace("905", "900");
        let got = figure(&sql, SHOW).expect("a waterfall");
        assert_eq!(
            got.left_out,
            ["This year is 900, but what stands before it comes to 905"]
        );
        let fine = "FROM (VALUES ('a', 0.1, false), ('b', 0.2, false), ('c', 0.3, true)) AS t(what, euros, is_whole)";
        assert!(figure(fine, SHOW).expect("a waterfall").left_out.is_empty());
    }

    #[test]
    fn the_last_digits_of_a_sum_are_no_mistake() {
        // In a computer, this comes to 5.5e-17 and not to 0.
        let sql = "FROM (VALUES ('a', 0.1::DOUBLE, false), ('b', 0.2, false), ('c', -0.3, false),
                   ('d', 0, true)) AS t(what, n, w)";
        let got = figure(
            sql,
            "waterfall_chart, by = \"what\", of = \"n\", whole = \"w\"",
        );
        assert!(got.expect("a chart").left_out.is_empty());
    }

    #[test]
    fn what_cannot_be_drawn_is_said() {
        let wrong = "SELECT 'a' AS what, 1 AS euros, 'maybe' AS is_whole";
        let why = figure(wrong, SHOW).expect_err("words");
        assert!(why.contains("`is_whole` in `t` must have `true`"), "{why}");
        let many = "SELECT i AS what, 1 AS euros, false AS is_whole FROM range(31) AS r(i)";
        let why = figure(many, SHOW).expect_err("too many");
        assert!(
            why.contains("has 31 rows, and there is room for 30"),
            "{why}"
        );
        let large = "SELECT i AS what, 1.7e308 AS euros, false AS is_whole FROM range(2) AS r(i)";
        let why = figure(large, SHOW).expect_err("too large");
        assert!(why.contains("too large to add up"), "{why}");
        let none = figure(&format!("SELECT * FROM ({PROFIT}) WHERE false"), SHOW);
        assert!(why_nothing(&none.expect("nothing")).starts_with("There is nothing"));
    }

    #[test]
    fn a_change_too_large_for_a_number_is_not_said() {
        let sql = "FROM (VALUES ('a', 1e-300, true), ('b', 1e300, false), ('c', 1e300, true)) AS t(what, euros, is_whole)";
        let got = figure(sql, SHOW).expect("a waterfall");
        assert_eq!(got.now.len(), 3);
        assert!(!format!("{got:?}").contains("inf"), "{got:?}");
    }
}
