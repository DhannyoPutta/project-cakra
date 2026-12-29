//! Two groups against each other, with a colour for how much.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Cell, Chart, Figure, Kind, Mark, Ramp, Said, Tone, Val};
use super::reading::Reading;
use super::rows::{
    Parts, Rows, TAKE, Wanted, described, names, number_of, parts, position, too_many,
};
use super::{FROM, Group, Part, Setting, Show, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "heatmap",
    title: "Heatmap",
    group: Group::Relation,
    about: "A cell for each pair of two groups, stronger in colour for more, such as weekday and hour. Take it \
            to see where much happens at once.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column with the groups from left to right",
        ),
        Setting::needed(
            "by",
            Takes::Column,
            "the column with the groups below each other",
        ),
        Setting::free(
            "of",
            Takes::Numbers,
            "the column with the numbers. Without it, rows are counted",
        ),
        TAKE,
    ],
    example: r#"show = { part = "heatmap", from = "sales", across = "hour", by = "weekday", of = "cups" }"#,
    looks: &[look::CELLS],
    clash,
    count,
};

/// Narrower cells cannot be told apart.
const MOST_ACROSS: u64 = 60;
const MOST_UP: usize = 40;

fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    (has("take") && !has("of")).then_some("has `take` but no `of`, the column with the numbers")
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let across = reading.column("across")?;
    let by = reading.column("by")?;
    let has_of = reading.has("of");
    let up = names(reading, by)?;
    if up.len() > MOST_UP {
        return Err(too_many(reading, by, up.len(), MOST_UP as u64));
    }
    let up: Vec<String> = up.into_iter().map(|(name, _)| name).collect();
    let wanted = Wanted {
        across: Some("across"),
        of: has_of.then_some("of"),
        most_places: MOST_ACROSS,
        ..Wanted::NONE
    };
    // Every group has its own row here, so rare ones do not become one.
    let rows = Rows::new(
        reading,
        Parts {
            group: (position(by, &up), Vec::new()),
            ..parts(reading, wanted)?
        },
    )?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let take = reading.word("take");
    let sql = format!(
        "SELECT p, s, {}, count(n) FROM ({}) WHERE n IS NOT NULL GROUP BY p, s ORDER BY s, p",
        number_of(take),
        rows.placed()
    );
    let all = reading.all(&sql, |row| {
        Ok((
            row.get::<_, f64>(0)? as usize,
            row.get::<_, usize>(1)?,
            row.get::<_, Option<f64>>(2)?,
            row.get::<_, u64>(3)?,
        ))
    })?;
    let there = all.iter().filter_map(|(.., value, _)| *value);
    let Some(most) = there.clone().reduce(f64::max) else {
        return Ok(Figure::nothing(NOTHING));
    };
    // Nothing is the weakest colour, unless there is less than nothing.
    let least = there.fold(0.0, f64::min);
    let of = has_of.then(|| reading.column("of")).transpose()?;
    let what = described(of.map(|column| &column.name[..]), Some(take));
    let Kind::Words { words } = &rows.across.kind else {
        return Ok(Figure::nothing(NOTHING));
    };
    let strength = |value: f64| match most > least {
        true => (value / 2.0 - least / 2.0) / (most / 2.0 - least / 2.0),
        false => 0.0,
    };
    let cells = all.iter().filter_map(|&(across, up_, value, rows)| {
        let value = value?;
        let mut said = vec![Said::number(&what, value)];
        if has_of && take != "sum" {
            said.push(Said::rows("Rows", rows));
        }
        Some(Cell {
            across,
            up: up_,
            tone: Tone::Main,
            strength: strength(value),
            words: vec![Val::Number(value)],
            name: format!("{}, {}", up[up_], words[across]),
            said,
        })
    });
    let cells: Vec<Cell> = cells.collect();
    let top = cells
        .iter()
        .max_by(|a, b| a.strength.total_cmp(&b.strength));
    let now = top.map(|cell| {
        let mut now = vec![Said::words("Most", &cell.name)];
        now.extend(cell.said.iter().cloned());
        now
    });
    Ok(Figure {
        about: format!("{what} by {} and {}", by.name, across.name),
        left_out: rows.left_out(),
        now: now.unwrap_or_default(),
        body: Body::Chart(Chart {
            marks: vec![Mark::Cells {
                cells,
                ramp: Some(Ramp {
                    from: least,
                    to: most,
                    middle: None,
                    name: what,
                }),
            }],
            ..Chart::new(rows.across.clone(), Axis::words(up.clone()), Vec::new())
        }),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{cells, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Said, Val};

    #[test]
    fn it_takes_the_same_as_pandas() {
        let (sql, says) = expected("groups");
        for take in ["sum", "average", "largest"] {
            let show = format!(
                "heatmap, across = \"day\", by = \"drink\", of = \"cups\", take = \"{take}\""
            );
            let got = figure(&sql, &show).expect(take);
            for cell in cells(&got) {
                let (drink, _) = cell.name.split_once(", ").expect("two names");
                let other = numbers(&says[take][drink])[cell.across];
                assert_eq!(cell.words.len(), 1);
                let Val::Number(one) = cell.words[0] else {
                    panic!("no number")
                };
                assert!(close(one, other), "{take} {}: {one} {other}", cell.name);
            }
        }
    }

    #[test]
    fn many_rows_stay_apart_and_pairs_without_rows_are_not_there() {
        let sql = "SELECT 'g' || i AS g, i % 2 AS x, i AS n FROM range(8) AS r(i)";
        let got = figure(sql, "heatmap, across = \"x\", by = \"g\", of = \"n\"").expect("cells");
        assert_eq!(cells(&got).len(), 8);
        assert_eq!(cells(&got)[7].strength, 1.0);
        assert_eq!(cells(&got)[7].name, "g7, 1");
        assert_eq!(
            got.now,
            [Said::words("Most", "g7, 1"), Said::number("n", 7.0)]
        );
    }

    #[test]
    fn less_than_nothing_is_the_weakest() {
        let sql = "FROM (VALUES ('a', 1, -4), ('b', 1, 4), ('b', NULL, 4)) AS t(g, x, n)";
        let got = figure(sql, "heatmap, across = \"x\", by = \"g\", of = \"n\"").expect("cells");
        let strengths: Vec<f64> = cells(&got).iter().map(|cell| cell.strength).collect();
        assert_eq!(strengths, [0.0, 1.0]);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        let none = figure(
            "SELECT 1 AS g, 1 AS x WHERE false",
            "heatmap, across = \"x\", by = \"g\"",
        );
        assert!(why_nothing(&none.expect("nothing")).starts_with("There is nothing"));
        let many = "SELECT i AS g, 1 AS x FROM range(41) AS r(i)";
        let why = figure(many, "heatmap, across = \"x\", by = \"g\"").expect_err("too many");
        assert!(why.contains("there is room for 40"), "{why}");
    }
}
