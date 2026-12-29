//! One number for each pair of two groups, as a table: with colours, or with everything added up
//! at the edges.

use std::collections::HashMap;

use super::bar_chart::NOTHING;
use super::figure::{Body, Figure, Said, Val};
use super::ranking::{OF, clash, without_value};
use super::reading::{Reading, counted};
use super::rows::{TAKE, described, how_many, names, number_of, position};
use super::sheet::{Head, MOST_ROWS, RowKind, Sheet, SheetCell, SheetRow, Shows, Weight};
use super::{FROM, Group, Part, Setting, Takes, look};
use crate::duck::table::Column;
use crate::run::Failure;

const SETTINGS: &[Setting] = &[
    FROM,
    Setting::needed(
        "by",
        Takes::Column,
        "the column with the groups below each other",
    ),
    Setting::needed(
        "across",
        Takes::Column,
        "the column with the groups from left to right",
    ),
    OF,
    TAKE,
];

pub(super) const COLOURED: Part = Part {
    name: "highlight_table",
    title: "Highlight table",
    group: Group::Table,
    about: "A number for each pair of two groups, on a stronger colour for more. Take it instead \
            of a `heatmap` where people want to read the numbers too.",
    settings: SETTINGS,
    example: r#"show = { part = "highlight_table", from = "sales", by = "shop", across = "hour", of = "cups" }"#,
    looks: &[look::TABLE, &["amounts"]],
    clash,
    count: coloured,
};

pub(super) const PIVOT: Part = Part {
    name: "pivot_table",
    title: "Pivot table",
    group: Group::Table,
    about: "A number for each pair of two groups, and `All` for each row, each column and the \
            whole table. `All` comes from the rows themselves, so that an average is right too.",
    settings: SETTINGS,
    example: r#"show = { part = "pivot_table", from = "sales", by = "shop", across = "kind_of_day", of = "cups" }"#,
    looks: &[look::TABLE],
    clash,
    count: pivot,
};

/// More columns do not fit on a card.
const MOST_ACROSS: usize = 12;
const ALL: &str = "All";

struct Crossed {
    what: String,
    about: String,
    /// Those that are shown.
    down: Vec<String>,
    across: Vec<String>,
    /// By row and column. Nothing stands for all of them.
    cells: HashMap<(Option<usize>, Option<usize>), Taken>,
    /// Whether to say how many rows a number is made of.
    has_rows: bool,
    left_out: Vec<String>,
}

#[derive(Clone, Copy)]
struct Taken {
    value: Option<f64>,
    rows: u64,
}

fn crossed(reading: &Reading<'_>) -> Result<Option<Crossed>, Failure> {
    let (by, across) = (reading.column("by")?, reading.column("across")?);
    let has_of = reading.has("of");
    let number = match has_of {
        true => reading.numbers("of")?,
        false => "1::DOUBLE".to_owned(),
    };
    let (down, more_down) = first_names(reading, by, MOST_ROWS, ["row", "rows"])?;
    let (to_right, more_across) = first_names(reading, across, MOST_ACROSS, ["column", "columns"])?;
    let rows = format!(
        "SELECT {} AS d, {} AS a, {number} AS n, {} IS NULL OR {} IS NULL AS lost FROM {}",
        position(by, &down),
        position(across, &to_right),
        by.words(),
        across.words(),
        reading.from()
    );
    let (all, empty): (u64, u64) = reading.one(
        &format!("SELECT count(*), count(*) FILTER (lost OR n IS NULL) FROM ({rows})"),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    reading.refuse_large(all)?;
    if all == empty {
        return Ok(None);
    }
    let take = reading.word("take");
    // Those that are not shown have no place, but count for all.
    let sql = format!(
        "SELECT d, a, {}, count(*) FROM ({rows}) WHERE NOT lost AND n IS NOT NULL
         GROUP BY GROUPING SETS ((d, a), (d), (a), ())
         HAVING (grouping(d) = 1 OR d IS NOT NULL) AND (grouping(a) = 1 OR a IS NOT NULL)",
        number_of(take)
    );
    let cells = reading.all(&sql, |row| {
        let taken = Taken {
            value: row.get(2)?,
            rows: row.get(3)?,
        };
        Ok(((row.get(0)?, row.get(1)?), taken))
    })?;
    let of = has_of.then(|| reading.column("of")).transpose()?;
    let what = described(of.map(|column| &column.name[..]), Some(take));
    Ok(Some(Crossed {
        about: format!("{what} by {} and {}", by.name, across.name),
        what,
        down,
        across: to_right,
        cells: cells.into_iter().collect(),
        has_rows: has_of && take != "sum",
        left_out: [more_down, more_across, without_value(empty)]
            .into_iter()
            .flatten()
            .collect(),
    }))
}

/// As many as there is room for, and what to say about the others.
fn first_names(
    reading: &Reading<'_>,
    column: &Column,
    most: usize,
    [one, many]: [&str; 2],
) -> Result<(Vec<String>, Option<String>), Failure> {
    let all = names(reading, column)?;
    let count = all.len();
    let more = (count > most).then(|| match how_many(count) {
        // Nobody counted all of them.
        about if about.contains(' ') => format!("only {most} of {about} {many} shown"),
        _ => {
            let (one, many) = (format!("more {one}"), format!("more {many}"));
            format!("{} not shown", counted((count - most) as u64, &one, &many))
        }
    });
    let shown = all.into_iter().take(most).map(|(name, _)| name);
    Ok((shown.collect(), more))
}

impl Crossed {
    fn at(&self, down: Option<usize>, across: Option<usize>) -> Option<(f64, Vec<Said>)> {
        let taken = self.cells.get(&(down, across))?;
        let value = taken.value?;
        let mut said = vec![Said::number(&self.what, value)];
        if self.has_rows {
            said.push(Said::rows("Rows", taken.rows));
        }
        Some((value, said))
    }

    fn heads(&self) -> Vec<Head> {
        let across = self.across.iter().map(Head::number);
        [Head::words("")].into_iter().chain(across).collect()
    }
}

fn coloured(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let Some(crossed) = crossed(reading)? else {
        return Ok(Figure::nothing(NOTHING));
    };
    let pairs = crossed.cells.iter();
    let pairs = pairs.filter(|((down, across), _)| down.is_some() && across.is_some());
    let values: Vec<f64> = pairs.filter_map(|(_, taken)| taken.value).collect();
    let most = values.iter().copied().fold(f64::MIN, f64::max);
    // Nothing is the weakest colour, unless there is less than nothing.
    let least = values.iter().copied().fold(0.0, f64::min);
    let strength = |value: f64| match most > least {
        true => (value / 2.0 - least / 2.0) / (most / 2.0 - least / 2.0),
        false => 0.0,
    };
    let mut top: Option<(f64, String, Vec<Said>)> = None;
    let mut rows = Vec::new();
    for (down, name) in crossed.down.iter().enumerate() {
        let mut cells = Vec::new();
        for (across, column) in crossed.across.iter().enumerate() {
            let Some((value, said)) = crossed.at(Some(down), Some(across)) else {
                cells.push(SheetCell::from(Shows::None));
                continue;
            };
            if top.as_ref().is_none_or(|(most, ..)| value > *most) {
                top = Some((value, format!("{name}, {column}"), said.clone()));
            }
            let strength = strength(value);
            cells.push(SheetCell::from(Shows::Amount { value, strength }).saying(said));
        }
        rows.push(SheetRow::new(name, cells));
    }
    let now = top.map(|(_, name, said)| [vec![Said::words("Most", &name)], said].concat());
    Ok(Figure {
        body: Body::Table(Sheet {
            heads: crossed.heads(),
            rows,
        }),
        about: crossed.about,
        left_out: crossed.left_out,
        now: now.unwrap_or_default(),
    })
}

fn pivot(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let Some(crossed) = crossed(reading)? else {
        return Ok(Figure::nothing(NOTHING));
    };
    let cell = |down: Option<usize>, across: Option<usize>| match crossed.at(down, across) {
        Some((value, said)) => {
            let weight = match down.is_none() || across.is_none() {
                true => Weight::Strong,
                false => Weight::Plain,
            };
            SheetCell::weighted(Val::Number(value), weight).saying(said)
        }
        None => Shows::None.into(),
    };
    let row = |down: Option<usize>| {
        let across = (0..crossed.across.len()).map(Some).chain([None]);
        across.map(|across| cell(down, across)).collect()
    };
    let names = crossed.down.iter().enumerate();
    let mut rows: Vec<SheetRow> = names
        .map(|(down, name)| SheetRow::new(name, row(Some(down))))
        .collect();
    rows.push(SheetRow {
        kind: RowKind::All,
        ..SheetRow::new(ALL, row(None))
    });
    let mut heads = crossed.heads();
    heads.push(Head {
        is_all: true,
        ..Head::number(ALL)
    });
    let all = crossed.at(None, None);
    let now = all.map(|(_, said)| [vec![Said::words("", ALL)], said].concat());
    Ok(Figure {
        body: Body::Table(Sheet { heads, rows }),
        about: crossed.about,
        left_out: crossed.left_out,
        now: now.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::sheet::tests::{heads, names, number, sheet};
    use crate::parts::testing::{close, expected, figure, numbers, why_nothing};
    use crate::parts::{Said, Shows};

    #[test]
    fn they_take_the_same_as_pandas() {
        let (sql, says) = expected("pivot");
        for take in ["sum", "average", "median"] {
            let settings =
                format!("by = \"shop\", across = \"day\", of = \"cups\", take = \"{take}\"");
            let pivot = figure(&sql, &format!("pivot_table, {settings}")).expect(take);
            let pivot = sheet(&pivot);
            let coloured = figure(&sql, &format!("highlight_table, {settings}")).expect(take);
            let coloured = sheet(&coloured);
            for row in &pivot.rows {
                let all = numbers(&says[take][&row.name]);
                assert_eq!(row.cells.len(), all.len());
                for (cell, other) in row.cells.iter().zip(all) {
                    let one = number(cell).expect("a number");
                    assert!(close(one, other), "{take} {}: {one} {other}", row.name);
                }
            }
            for (row, same) in coloured.rows.iter().zip(&pivot.rows) {
                for (one, other) in row.cells.iter().zip(&same.cells) {
                    assert_eq!((number(one), &one.said), (number(other), &other.said));
                }
            }
            assert_eq!(pivot.rows.len(), coloured.rows.len() + 1);
        }
    }

    const SALES: &str = "FROM (VALUES ('a', 'x', 1), ('a', 'x', 1), ('a', 'x', 1), ('a', 'y', 5),
                         ('b', 'x', -3), ('b', NULL, 9), ('c', 'y', NULL)) AS t(g, x, n)";

    /// The average of 1 and 5 is 3, but four rows with 1, 1, 1 and 5 have 2.
    #[test]
    fn all_comes_from_the_rows() {
        let show = "pivot_table, by = \"g\", across = \"x\", of = \"n\", take = \"average\"";
        let got = figure(SALES, show).expect("a table");
        let table = sheet(&got);
        assert_eq!(heads(table), ["", "x", "y", "All"]);
        assert_eq!(names(table), ["a", "b", "c", "All"]);
        let cells =
            |at: usize| -> Vec<Option<f64>> { table.rows[at].cells.iter().map(number).collect() };
        assert_eq!(cells(0), [Some(1.0), Some(5.0), Some(2.0)]);
        assert_eq!(cells(1), [Some(-3.0), None, Some(-3.0)]);
        assert_eq!(cells(2), [None, None, None]);
        assert_eq!(cells(3), [Some(0.0), Some(5.0), Some(1.0)]);
        assert_eq!(
            got.now,
            [
                Said::words("", "All"),
                Said::number("average n", 1.0),
                Said::rows("Rows", 5)
            ]
        );
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
    }

    #[test]
    fn a_colour_goes_from_nothing_to_the_largest() {
        let show = "highlight_table, by = \"g\", across = \"x\", of = \"n\"";
        let strengths = |sql: &str| -> Vec<Option<f64>> {
            let got = figure(sql, show).expect("a table");
            let cells = sheet(&got).rows.iter().flat_map(|row| &row.cells);
            let strengths = cells.map(|cell| match cell.shows {
                Shows::Amount { strength, .. } => Some(strength),
                _ => None,
            });
            strengths.collect()
        };
        assert_eq!(
            strengths(SALES),
            [Some(0.75), Some(1.0), Some(0.0), None, None, None]
        );
        assert_eq!(strengths("SELECT 1 AS g, 1 AS x, 0 AS n"), [Some(0.0)]);
        let got = figure(SALES, show).expect("a table");
        assert_eq!(
            got.now,
            [Said::words("Most", "a, y"), Said::number("n", 5.0)]
        );
    }

    #[test]
    fn what_has_no_room_is_said_and_still_counts() {
        let sql = "SELECT i % 60 AS g, i % 14 AS x FROM range(840) AS r(i)";
        let got = figure(sql, "pivot_table, by = \"g\", across = \"x\"").expect("a table");
        let table = sheet(&got);
        assert_eq!((table.rows.len(), table.heads.len()), (51, 14));
        assert_eq!(
            got.left_out,
            ["10 more rows not shown", "2 more columns not shown"]
        );
        let last = table.rows[50].cells.last().expect("all");
        assert_eq!(number(last), Some(840.0));
        let many = "SELECT i AS g, 1 AS x FROM range(3000) AS r(i)";
        let got = figure(many, "pivot_table, by = \"g\", across = \"x\"").expect("a table");
        assert_eq!(got.left_out, ["only 50 of more than 1000 rows shown"]);
        let none = "SELECT 1 AS g, 1 AS x WHERE false";
        for part in ["pivot_table", "highlight_table"] {
            let none = figure(none, &format!("{part}, by = \"g\", across = \"x\""));
            assert!(why_nothing(&none.expect("nothing")).starts_with("There is nothing"));
        }
    }
}
