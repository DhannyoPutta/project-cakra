//! How many are left after each step, such as from looking at a page to buying something.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Length, Mark, Said, Series};
use super::ordered::ordered;
use super::reading::Reading;
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "funnel_chart",
    title: "Funnel chart",
    group: Group::Compare,
    about: "How many are left after each step, and which share of the step before that is. Take \
            it for things that people do one after the other, where some leave each time.",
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
            "the column that says how many there are at each step",
        ),
    ],
    example: r#"show = { part = "funnel_chart", from = "visits", by = "step", of = "visitors" }"#,
    looks: &[look::LYING],
    clash: NO_CLASH,
    count,
};

const MOST: usize = 20;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let ordered = ordered(reading, MOST)?;
    let steps = ordered.steps;
    let Some(first) = steps.first() else {
        return Ok(Figure::nothing(NOTHING));
    };
    let (of, by) = (reading.column("of")?, reading.column("by")?);
    if steps.iter().any(|step| step.value < 0.0) {
        return Err(Failure::new(format!(
            "a funnel needs numbers that are not below zero, and `{}` has some",
            visible(&of.name)
        )));
    }
    let twice = steps.iter().enumerate();
    let twice = twice.filter(|(at, step)| steps[..*at].iter().any(|one| one.name == step.name));
    if let Some((_, step)) = twice.into_iter().next() {
        return Err(Failure::new(format!(
            "`{}` has several rows with `{}` as `{}`, and each step has one bar. Add a step that \
             adds them up",
            visible(&reading.table().called),
            visible(&step.name),
            visible(&by.name)
        )));
    }
    let of = &of.name;
    let share =
        |value: f64, all: &super::ordered::Step| Said::part(of, value, all.value, &all.name);
    let lengths = steps.iter().enumerate().map(|(up, step)| Length {
        up,
        value: step.value,
        said: match up {
            0 => vec![Said::number(of, step.value)],
            1 => vec![share(step.value, first)],
            _ => vec![share(step.value, &steps[up - 1]), share(step.value, first)],
        },
    });
    let last = &steps[steps.len() - 1];
    let said = match steps.len() {
        1 => Said::number(of, last.value),
        _ => share(last.value, first),
    };
    Ok(Figure {
        about: format!("{of} by {}", by.name),
        left_out: ordered.left_out,
        now: vec![Said::words("", &last.name), said],
        body: Body::Chart(Chart {
            marks: vec![Mark::Stages {
                series: 0,
                lengths: lengths.collect(),
            }],
            ..Chart::new(
                Axis::number(None, None),
                Axis::words(steps.iter().map(|step| step.name.clone()).collect()),
                Series::all(std::slice::from_ref(of)),
            )
        }),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, figure, why_nothing};
    use crate::parts::{Figure, Kind, Length, Mark, Said};

    const SHOW: &str = "funnel_chart, by = \"step\", of = \"visitors\"";

    fn stages(figure: &Figure) -> &[Length] {
        match &chart(figure).marks[0] {
            Mark::Stages { lengths, .. } => lengths,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_step_has_its_share_of_the_one_before() {
        let sql =
            "FROM (VALUES ('Opened', 4820), ('Chose', 3110), ('Basket', 1490), ('Left', NULL),
                   ('Paid', 1120)) AS t(step, visitors)";
        let got = figure(sql, SHOW).expect("a funnel");
        let Kind::Words { words } = &chart(&got).up.kind else {
            panic!("no words")
        };
        assert_eq!(words, &["Opened", "Chose", "Basket", "Paid"]);
        let part = |value, all, of| Said::part("visitors", value, all, of);
        assert_eq!(stages(&got)[0].said, [Said::number("visitors", 4820.0)]);
        assert_eq!(stages(&got)[1].said, [part(3110.0, 4820.0, "Opened")]);
        assert_eq!(
            stages(&got)[3].said,
            [
                part(1120.0, 1490.0, "Basket"),
                part(1120.0, 4820.0, "Opened")
            ]
        );
        assert_eq!(
            got.now,
            [Said::words("", "Paid"), part(1120.0, 4820.0, "Opened")]
        );
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn what_cannot_be_drawn_is_said() {
        let one = figure("SELECT 'a' AS step, 0 AS visitors", SHOW).expect("one step");
        assert_eq!(one.now[1], Said::number("visitors", 0.0));
        for (rows, why) in [
            (
                "('a', 3), ('b', -1)",
                "not below zero, and `visitors` has some",
            ),
            (
                "('a', 3), ('b', 2), ('a', 1)",
                "several rows with `a` as `step`",
            ),
        ] {
            let sql = format!("FROM (VALUES {rows}) AS t(step, visitors)");
            let got = figure(&sql, SHOW).expect_err(why);
            assert!(got.contains(why), "{got}");
        }
        let many = "SELECT i AS step, 1 AS visitors FROM range(21) AS r(i)";
        let why = figure(many, SHOW).expect_err("too many");
        assert!(why.contains("there is room for 20 steps"), "{why}");
        let none = figure("SELECT 1 AS step, 1 AS visitors WHERE false", SHOW);
        assert!(why_nothing(&none.expect("nothing")).starts_with("There is nothing"));
    }
}
