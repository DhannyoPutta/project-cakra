//! Which way something goes at many places, such as wind or water, with one arrow at each.

use super::bar_chart::NOTHING;
use super::figure::{Answers, Axis, Body, Chart, Figure, Mark, Said, Series};
use super::ranking::without_value;
use super::reading::{Reading, counted};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

/// How far something goes at one place, to the right and up.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Arrow {
    pub at: f64,
    pub value: f64,
    pub right: f64,
    pub up: f64,
    pub said: Vec<Said>,
}

pub(super) const PART: Part = Part {
    name: "quiver_plot",
    title: "Quiver plot",
    group: Group::Relation,
    about: "Directions in a field, such as wind, water or a force: an arrow at each place, longer \
            for more. Take it for a table where each row has a place and how far something goes \
            there to the right and up.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Numbers,
            "the column with the place from left to right",
        ),
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with the place from bottom to top",
        ),
        Setting::needed(
            "to_right",
            Takes::Numbers,
            "the column with how much it goes to the right there. Below 0, it goes to the left",
        ),
        Setting::needed(
            "to_up",
            Takes::Numbers,
            "the column with how much it goes up there, in the same unit. Below 0, it goes down",
        ),
    ],
    example: r#"show = { part = "quiver_plot", from = "water", across = "east", of = "north", to_right = "flow_east", to_up = "flow_north" }"#,
    looks: &[look::AXES],
    clash: NO_CLASH,
    count,
};

/// More arrows cover each other on a card. Then each is the average of the rows around it.
const MOST: u64 = 400;
/// So many places from left to right, and from bottom to top, for these.
const PLACES: (u64, u64) = (20, 12);

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = format!(
        "SELECT {} AS x, {} AS y, {} AS a, {} AS b FROM {}",
        reading.numbers("across")?,
        reading.numbers("of")?,
        reading.numbers("to_right")?,
        reading.numbers("to_up")?,
        reading.from()
    );
    let own = format!(
        "SELECT * FROM ({rows}) WHERE x IS NOT NULL AND y IS NOT NULL AND a IS NOT NULL AND b IS NOT NULL"
    );
    let all = reading.count(&rows)?;
    reading.refuse_large(all)?;
    let there = reading.count(&own)?;
    if there == 0 {
        return Ok(Figure::nothing(NOTHING));
    }
    let mut left_out: Vec<String> = without_value(all - there).into_iter().collect();
    let is_many = there > MOST;
    let sql = match is_many {
        true => together(reading, &own)?,
        false => format!("SELECT x, y, a, b, 1::UBIGINT FROM ({own}) ORDER BY x, y"),
    };
    if is_many {
        left_out.push(format!(
            "each arrow is the average of the rows around it, {} in all",
            counted(there, "row", "rows")
        ));
    }
    let [across, of, to_right, to_up] =
        ["across", "of", "to_right", "to_up"].map(|setting| reading.column(setting));
    let (across, of, to_right, to_up) = (across?, of?, to_right?, to_up?);
    let arrows = reading.all(&sql, |row| {
        let [at, value, right, up] = [row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?];
        let mut said = vec![
            Said::number(&of.name, value),
            Said::number(&to_right.name, right),
            Said::number(&to_up.name, up),
            Said::number("Length", right.hypot(up)),
        ];
        if is_many {
            said.push(Said::rows("Rows", row.get(4)?));
        }
        Ok(Arrow {
            at,
            value,
            right,
            up,
            said,
        })
    })?;
    let long = |one: &Arrow| one.right.hypot(one.up);
    let is_fine = |one: &Arrow| [one.at, one.value, long(one)].iter().all(|n| n.is_finite());
    if !arrows.iter().all(is_fine) {
        return Err(Failure::new(format!(
            "the numbers in `{}` are too large for arrows",
            visible(&reading.table().called)
        )));
    }
    let longest = arrows.iter().max_by(|a, b| long(a).total_cmp(&long(b)));
    let now = longest.map(|one| {
        vec![
            Said::number("Longest arrow", long(one)),
            Said::number(&across.name, one.at),
            Said::number(&of.name, one.value),
        ]
    });
    Ok(Figure {
        about: format!("{} and {}", to_right.name, to_up.name),
        left_out,
        now: now.unwrap_or_default(),
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks: vec![Mark::Arrows { series: 0, arrows }],
            ..Chart::new(
                Axis::number(None, None).named(&across.name),
                Axis::number(None, None),
                Series::all(&["Length".to_owned()]),
            )
        }),
    })
}

/// The average of the rows in each of many boxes as large as each other, in the middle of it.
fn together(reading: &Reading<'_>, rows: &str) -> Result<String, Failure> {
    let (least_x, most_x, least_y, most_y): (f64, f64, f64, f64) = reading.one(
        &format!("SELECT min(x), max(x), min(y), max(y) FROM ({rows})"),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    // Halves, because the whole way can be more than a number can be.
    let place = |name: &str, least: f64, most: f64, places: u64| {
        let half = most / 2.0 - least / 2.0;
        if half <= 0.0 {
            return ("0".to_owned(), format!("{least:?}::DOUBLE"));
        }
        let own = format!(
            "least(floor(({name} / 2 - {least:?}::DOUBLE / 2) / {half:?}::DOUBLE * {places}), {places} - 1)"
        );
        let middle = format!(
            "{least:?}::DOUBLE + (i{name} + 0.5) / {places} * {half:?}::DOUBLE + (i{name} + 0.5) / {places} * {half:?}::DOUBLE"
        );
        (own, middle)
    };
    let (own_x, middle_x) = place("x", least_x, most_x, PLACES.0);
    let (own_y, middle_y) = place("y", least_y, most_y, PLACES.1);
    Ok(format!(
        "SELECT {middle_x}, {middle_y}, a, b, n FROM (
             SELECT {own_x} AS ix, {own_y} AS iy, avg(a) AS a, avg(b) AS b, count(*)::UBIGINT AS n
             FROM ({rows}) GROUP BY ix, iy
         ) ORDER BY ix, iy"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};

    const SHOW: &str = "quiver_plot, across = \"x\", of = \"y\", to_right = \"a\", to_up = \"b\"";

    fn arrows(figure: &Figure) -> &[Arrow] {
        match &chart(figure).marks[0] {
            Mark::Arrows { arrows, .. } => arrows,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_row_is_an_arrow() {
        let sql = "FROM (VALUES (2, 1, 3, 4), (1, 5, -1, 0), (7, 7, NULL, 1)) AS t(x, y, a, b)";
        let got = figure(sql, SHOW).expect("arrows");
        let all = arrows(&got);
        assert_eq!((all[0].at, all[0].value, all[0].right), (1.0, 5.0, -1.0));
        let said = ["y", "a", "b", "Length"]
            .into_iter()
            .zip([1.0, 3.0, 4.0, 5.0]);
        let said: Vec<Said> = said
            .map(|(name, value)| Said::number(name, value))
            .collect();
        assert_eq!(all[1].said, said);
        assert_eq!(got.about, "a and b");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        let now = [("Longest arrow", 5.0), ("x", 2.0), ("y", 1.0)];
        assert_eq!(got.now, now.map(|(name, value)| Said::number(name, value)));
    }

    /// The same as `scipy.stats.binned_statistic_2d` with averages and even bins.
    #[test]
    fn many_rows_become_averages_like_those_of_scipy() {
        let (sql, says) = expected("quiver_plot");
        let got = figure(&sql, SHOW).expect("arrows");
        let all = arrows(&got);
        assert_eq!(all.len(), numbers(&says["right"]).len());
        type Of = fn(&Arrow) -> f64;
        let each: [(&str, Of); 4] = [
            ("across", |one| one.at),
            ("up_at", |one| one.value),
            ("right", |one| one.right),
            ("up", |one| one.up),
        ];
        for (name, of) in each {
            let wanted = numbers(&says[name]);
            assert!(
                all.iter()
                    .zip(wanted)
                    .all(|(one, other)| close(of(one), other)),
                "{name}"
            );
        }
        assert_eq!(
            got.left_out,
            ["each arrow is the average of the rows around it, 450 rows in all"]
        );
        assert_eq!(all[0].said[4].name, "Rows");
    }

    #[test]
    fn odd_rows_are_no_mistake() {
        for none in [
            "SELECT 1 AS x, 1 AS y, 1 AS a, 1 AS b WHERE false",
            "SELECT 1 AS x, 1 AS y, NULL::DOUBLE AS a, 1 AS b",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).starts_with("There is nothing"));
        }
        let still = figure("SELECT 1 AS x, 1 AS y, 0 AS a, 0 AS b", SHOW).expect("one");
        assert_eq!(still.now[0], Said::number("Longest arrow", 0.0));
        // All at one place, and as far apart as numbers can be.
        for many in [
            "1 AS x, 2 AS y",
            "CASE WHEN i = 0 THEN -1.7e308 ELSE 1.7e308 END AS x, i AS y",
        ] {
            let sql = format!("SELECT {many}, 1 AS a, 1 AS b FROM range(500) AS r(i)");
            let got = figure(&sql, SHOW).expect("arrows");
            assert!(arrows(&got).iter().all(|one| one.at.is_finite()));
        }
        let why = figure("SELECT 1 AS x, 1 AS y, 1.7e308 AS a, 1.7e308 AS b", SHOW)
            .expect_err("too large");
        assert_eq!(why, "the numbers in `t` are too large for arrows");
        let why = figure("SELECT 1 AS x, 1 AS y, 'w' AS a, 1 AS b", SHOW).expect_err("words");
        assert_eq!(why, "`a` in `t` has no numbers");
    }
}
