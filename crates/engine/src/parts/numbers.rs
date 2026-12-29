//! One large number: how it changed, how it got there, and how far it is to a goal.

use super::bar_chart::NOTHING;
use super::figure::{Body, Change, Figure, Kind, Large, Said, Trail, Val};
use super::line_chart::{ends, points};
use super::reading::{Reading, counted, share_of};
use super::rows::{Rows, Scale, TAKE, TAKE_IF_MANY, Wanted, described, number_of, rows};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::run::Failure;

const ACROSS: Setting = Setting::needed(
    "across",
    Takes::Column,
    "the column that says what comes after what, mostly days. The last one counts",
);
const OF: Setting = Setting::needed("of", Takes::Numbers, "the column with the numbers");

pub(super) const WITH_CHANGE: Part = Part {
    name: "number_with_change",
    title: "Number with change",
    group: Group::Number,
    about: "The newest number, and how much more or less it is than the one before. Take it for \
            this week against last week.",
    settings: &[FROM, ACROSS, OF, TAKE_IF_MANY],
    example: r#"show = { part = "number_with_change", from = "weekly", across = "week", of = "cups" }"#,
    looks: &[look::NUMBER],
    clash: NO_CLASH,
    count: |reading| newest(reading, false),
};

pub(super) const WITH_LINE: Part = Part {
    name: "number_with_sparkline",
    title: "Number with sparkline",
    group: Group::Number,
    about: "The newest number, with a small line of how it got there. Take it for a number that \
            somebody looks at every day.",
    settings: &[FROM, ACROSS, OF, TAKE_IF_MANY],
    example: r#"show = { part = "number_with_sparkline", from = "daily", across = "day", of = "cups" }"#,
    looks: &[look::NUMBER],
    clash: NO_CLASH,
    count: |reading| newest(reading, true),
};

pub(super) const PROGRESS: Part = Part {
    name: "progress_bar",
    title: "Progress bar",
    group: Group::Number,
    about: "How much of a goal is reached, as a bar.",
    settings: &[
        FROM,
        OF,
        TAKE,
        Setting::needed("goal", Takes::Number, "the number to reach, above zero"),
    ],
    example: r#"show = { part = "progress_bar", from = "daily", of = "cups", goal = 5000 }"#,
    looks: &[look::NUMBER],
    clash: |show| {
        let is_wrong =
            matches!(show.settings.get("goal"), Some(super::Given::Number(goal)) if *goal <= 0.0);
        is_wrong.then_some("needs a `goal` above zero")
    },
    count: progress,
};

fn newest(reading: &Reading<'_>, has_line: bool) -> Result<Figure, Failure> {
    let rows = rows(
        reading,
        Wanted {
            across: Some("across"),
            of: Some("of"),
            scale: Scale::TimeAndNumbers,
            ..Wanted::NONE
        },
    )?;
    let Some(ends) = ends(reading, &rows)? else {
        return Ok(Figure::nothing(NOTHING));
    };
    let take = reading.show.text("take");
    if take.is_none() {
        rows.refuse_twice(reading, "across")?;
    }
    let sql = format!(
        "SELECT p, {} AS v FROM ({}) GROUP BY p HAVING v IS NOT NULL ORDER BY p DESC LIMIT 2",
        number_of(take.unwrap_or("sum")),
        rows.placed()
    );
    let last: Vec<(f64, f64)> = reading.all(&sql, |row| Ok((row.get(0)?, row.get(1)?)))?;
    let Some(&(place, value)) = last.first() else {
        return Ok(Figure::nothing(NOTHING));
    };
    let line = match has_line {
        true => Some(Trail {
            points: points(reading, &rows, 0, take, ends)?.0,
            across: rows.across.clone(),
        }),
        false => None,
    };
    let change = last
        .get(1)
        .filter(|(_, before)| !has_line && (value - before).is_finite())
        .map(|&(on, before)| Change {
            by: share_of(value - before, before)
                .filter(|_| value >= 0.0)
                .unwrap_or(Val::Number((value - before).abs())),
            is_more: (value != before).then_some(value > before),
            on: said_place(&rows, on),
        });
    let what = described(Some(&reading.column("of")?.name), take);
    Ok(Figure {
        about: what,
        left_out: rows.left_out(),
        body: Body::Number(Large {
            value: Val::Number(value),
            change,
            line,
            goal: None,
        }),
        now: vec![Said {
            name: String::new(),
            value: said_place(&rows, place),
        }],
    })
}

/// A place as something to read.
fn said_place(rows: &Rows, place: f64) -> Val {
    match &rows.across.kind {
        Kind::Time { is_day } => Val::When {
            time: place,
            is_day: *is_day,
        },
        Kind::Words { words } => Val::Words(words.get(place as usize).cloned().unwrap_or_default()),
        Kind::Number { .. } => {
            let name = rows.across.name.as_deref().unwrap_or_default();
            Val::Words(
                format!("{name} {}", super::reading::plain(place))
                    .trim()
                    .to_owned(),
            )
        }
    }
}

fn progress(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let numbers = reading.numbers("of")?;
    let take = reading.word("take");
    let sql = format!(
        "SELECT {}, count(*), count(*) - count(n) FROM (SELECT {numbers} AS n FROM {})",
        number_of(take),
        reading.from()
    );
    let (value, all, empty) = reading.one(&sql, |row| {
        Ok((row.get::<_, Option<f64>>(0)?, row.get(1)?, row.get(2)?))
    })?;
    reading.refuse_large(all)?;
    let Some(value) = value else {
        return Ok(Figure::nothing(NOTHING));
    };
    let goal = reading.number("goal").unwrap_or(1.0);
    let left: Option<String> =
        (empty > 0).then(|| format!("{} without a value left out", counted(empty, "row", "rows")));
    Ok(Figure {
        about: described(Some(&reading.column("of")?.name), Some(take)),
        left_out: left.into_iter().collect(),
        body: Body::Number(Large {
            value: Val::Number(value),
            change: None,
            line: None,
            goal: Some(goal),
        }),
        now: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{figure, why_nothing};
    use crate::parts::{Body, Figure, Large, Val};

    fn large(figure: &Figure) -> &Large {
        match &figure.body {
            Body::Number(large) => large,
            other => panic!("{other:?}"),
        }
    }

    const WEEKS: &str = "FROM (VALUES (DATE '2026-01-05', 100), (DATE '2026-01-19', NULL),
                         (DATE '2026-01-12', 60), (DATE '2026-01-12', 48)) AS t(week, cups)";

    #[test]
    fn the_newest_is_compared_with_the_one_before() {
        let show = "number_with_change, across = \"week\", of = \"cups\"";
        let why = figure(WEEKS, show).expect_err("twice");
        assert!(why.contains("Say with `take`"), "{why}");
        let got = figure(WEEKS, &format!("{show}, take = \"sum\"")).expect("a number");
        // The last week has no number yet.
        assert_eq!(large(&got).value, Val::Number(108.0));
        let change = large(&got).change.as_ref().expect("a change");
        assert_eq!(
            (&change.by, change.is_more),
            (&Val::Percent { percent: 8.0 }, Some(true))
        );
        let first = Val::When {
            time: 20458.0 * 86_400_000.0,
            is_day: true,
        };
        assert_eq!(change.on, first);
        assert_eq!(got.about, "cups");
    }

    #[test]
    fn there_is_no_percentage_of_nothing() {
        let of = |a: i32, b: i32| {
            let sql = format!("FROM (VALUES (1, {a}), (2, {b})) AS t(x, n)");
            let got =
                figure(&sql, "number_with_change, across = \"x\", of = \"n\"").expect("a number");
            let change = large(&got).change.clone().expect("a change");
            assert_eq!(change.on, Val::Words("x 1".to_owned()));
            (change.by, change.is_more)
        };
        assert_eq!(of(0, 5), (Val::Number(5.0), Some(true)));
        assert_eq!(of(-2, -5), (Val::Number(3.0), Some(false)));
        assert_eq!(of(4, 4), (Val::Percent { percent: 0.0 }, None));
        assert_eq!(of(4, 1), (Val::Percent { percent: 75.0 }, Some(false)));
        let one = figure(
            "SELECT 1 AS x, 7 AS n",
            "number_with_change, across = \"x\", of = \"n\"",
        );
        assert_eq!(large(&one.expect("a number")).change, None);
    }

    #[test]
    fn the_small_line_has_the_same_numbers() {
        let sql = "SELECT i AS x, i * i AS n FROM range(5) AS r(i)";
        let got =
            figure(sql, "number_with_sparkline, across = \"x\", of = \"n\"").expect("a number");
        let line = large(&got).line.as_ref().expect("a line");
        assert_eq!(line.points[4], (4.0, Some(16.0)));
        assert_eq!(large(&got).value, Val::Number(16.0));
        assert_eq!(large(&got).change, None);
    }

    #[test]
    fn a_goal_is_above_zero() {
        let sql = "FROM (VALUES (3000), (600), (NULL)) AS t(cups)";
        let got = figure(sql, "progress_bar, of = \"cups\", goal = 5000").expect("progress");
        assert_eq!(
            (&large(&got).value, large(&got).goal),
            (&Val::Number(3600.0), Some(5000.0))
        );
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        let why =
            figure(sql, "progress_bar, of = \"cups\", goal = 0").expect_err("nothing to reach");
        assert_eq!(why, "`progress_bar` needs a `goal` above zero");
        for none in [
            "SELECT 1 AS cups WHERE false",
            "SELECT NULL::INTEGER AS cups",
        ] {
            let got = figure(none, "progress_bar, of = \"cups\", goal = 5").expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
    }

    #[test]
    fn a_change_too_large_for_a_number_is_not_said() {
        let of = |a: &str, b: &str| {
            let sql = format!("FROM (VALUES (1, {a}::DOUBLE), (2, {b}::DOUBLE)) AS t(x, n)");
            let got = figure(&sql, "number_with_change, across = \"x\", of = \"n\"");
            large(&got.expect("a number")).change.clone()
        };
        let change = of("1e-300", "1e300").expect("a change");
        assert_eq!(change.by, Val::Number(1e300));
        assert_eq!(of("-1.7e308", "1.7e308"), None);
    }
}
