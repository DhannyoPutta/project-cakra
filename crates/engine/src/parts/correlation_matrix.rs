//! How strongly the columns of a table go up and down together.

use super::figure::{Axis, Body, Cell, Chart, Figure, Mark, Ramp, Said, Tone, Val};
use super::reading::{Reading, counted, listed};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::duck::table::is_number;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "correlation_matrix",
    title: "Correlation matrix",
    group: Group::Relation,
    about: "How strongly each two columns with numbers go up and down together, from -1 (always \
            opposite) over 0 (not at all) to 1 (always the same way). Take it to find out what is \
            worth a closer look with `scatter_plot`.",
    settings: &[
        FROM,
        Setting::free(
            "method",
            Takes::OneOf {
                words: &["straight", "ranks"],
            },
            "`straight` looks for a straight line (Pearson). `ranks` only asks whether both go the \
             same way, also in a bend, and a few far values change little (Spearman). Without it, \
             `straight`",
        ),
    ],
    example: r#"show = { part = "correlation_matrix", from = "daily" }"#,
    looks: &[&["names", "amounts", "format"]],
    clash: NO_CLASH,
    count,
};

/// More cells are too small to read on a card.
const MOST: usize = 12;

/// A column with numbers.
pub(super) struct Numbers {
    pub name: String,
    /// The number as DuckDB reads it.
    pub sql: String,
    /// How many rows have one.
    pub rows: u64,
    pub least: f64,
    pub most: f64,
}

/// How two columns go together, and in how many rows both have a number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Together {
    /// Nothing if one of both has only one value in these rows.
    pub strength: Option<f64>,
    pub rows: u64,
}

/// All columns with numbers, in their order, and how many rows there are.
pub(super) fn columns(reading: &Reading<'_>) -> Result<(Vec<Numbers>, u64), Failure> {
    let own = reading.table().columns.iter();
    let own = own.filter(|column| is_number(&column.kind)).count() as u64;
    if own < 2 {
        return Err(Failure::new(format!(
            "`{}` has {}, and this needs at least two",
            visible(&reading.table().called),
            counted(own, "column with numbers", "columns with numbers"),
        )));
    }
    any_columns(reading)
}

/// The same, however few there are.
pub(super) fn any_columns(reading: &Reading<'_>) -> Result<(Vec<Numbers>, u64), Failure> {
    let table = reading.table();
    let own = table
        .columns
        .iter()
        .filter(|column| is_number(&column.kind));
    let own: Vec<(String, String)> = own
        .map(|column| Ok((column.name.clone(), table.numbers(&column.name)?)))
        .collect::<Result<_, Failure>>()?;
    let from = reading.from();
    let rows = reading.one(&format!("SELECT count(*) FROM {from}"), |row| row.get(0))?;
    reading.refuse_large(rows)?;
    if own.is_empty() {
        return Ok((Vec::new(), rows));
    }
    let asked = own
        .iter()
        .map(|(_, sql)| format!("count({sql}), coalesce(min({sql}), 0), coalesce(max({sql}), 0)"));
    let asked: Vec<String> = asked.collect();
    let sql = format!("SELECT {} FROM {from}", asked.join(", "));
    let all = reading.one(&sql, |row| {
        let each = own.iter().enumerate().map(|(i, (name, sql))| {
            Ok(Numbers {
                name: name.clone(),
                sql: sql.clone(),
                rows: row.get(3 * i)?,
                least: row.get(3 * i + 1)?,
                most: row.get(3 * i + 2)?,
            })
        });
        each.collect::<duckdb::Result<Vec<_>>>()
    })?;
    Ok((all, rows))
}

/// Each pair, first the second column with the first one, then the third with both before it.
pub(super) fn together(
    reading: &Reading<'_>,
    columns: &[&Numbers],
    is_ranks: bool,
    rows: u64,
) -> Result<Vec<Vec<Together>>, Failure> {
    let pairs = (0..columns.len()).flat_map(|up| (0..up).map(move |across| (up, across)));
    let pairs: Vec<(usize, usize)> = pairs.collect();
    let is_full = columns.iter().all(|column| column.rows == rows);
    let mut found = Vec::new();
    if is_ranks && !is_full {
        // Only the rows where both have a number get a rank, so each pair has its own.
        for &(up, across) in &pairs {
            let both = [columns[up], columns[across]];
            let from = numbered(reading, &both);
            let from = format!("SELECT * FROM ({from}) WHERE c0 IS NOT NULL AND c1 IS NOT NULL");
            found.extend(asked(reading, &ranked(&from, 2), &[(0, 1)])?);
        }
    } else {
        let from = numbered(reading, columns);
        let from = if is_ranks {
            ranked(&from, columns.len())
        } else {
            from
        };
        found = asked(reading, &from, &pairs)?;
    }
    let mut found = found.into_iter();
    let each = (0..columns.len()).map(|up| found.by_ref().take(up).collect());
    Ok(each.collect())
}

/// The columns as `c0`, `c1` and so on. Each is divided by its largest number, which changes no
/// correlation, and then no square of one is too large.
fn numbered(reading: &Reading<'_>, columns: &[&Numbers]) -> String {
    let each = columns.iter().enumerate().map(|(i, column)| {
        let largest = column.least.abs().max(column.most.abs());
        match largest > 0.0 {
            true => format!("{} / {largest:?}::DOUBLE AS c{i}", column.sql),
            false => format!("{} AS c{i}", column.sql),
        }
    });
    let each: Vec<String> = each.collect();
    format!("SELECT {} FROM {}", each.join(", "), reading.from())
}

/// The place of each number in its column. The same numbers share the middle of their places.
fn ranked(from: &str, columns: usize) -> String {
    let each = (0..columns).map(|i| {
        format!(
            "rank() OVER (ORDER BY c{i}) + (count(*) OVER (PARTITION BY c{i}) - 1) / 2.0 AS c{i}"
        )
    });
    let each: Vec<String> = each.collect();
    format!("SELECT {} FROM ({from})", each.join(", "))
}

fn asked(
    reading: &Reading<'_>,
    from: &str,
    pairs: &[(usize, usize)],
) -> Result<Vec<Together>, Failure> {
    let each = pairs.iter().map(|(one, other)| {
        let both = format!("c{one} IS NOT NULL AND c{other} IS NOT NULL");
        // Of a column with one value, DuckDB says that it is no number.
        format!("corr(c{one}, c{other})::DOUBLE, count(*) FILTER ({both})")
    });
    let each: Vec<String> = each.collect();
    reading.one(
        &format!("SELECT {} FROM ({from})", each.join(", ")),
        |row| {
            let each = (0..pairs.len()).map(|i| {
                let strength: Option<f64> = row.get(2 * i)?;
                Ok(Together {
                    strength: strength
                        .filter(|one| one.is_finite())
                        .map(|one| one.clamp(-1.0, 1.0)),
                    rows: row.get(2 * i + 1)?,
                })
            });
            each.collect()
        },
    )
}

/// The two that go together most, whether the same way or opposite.
pub(super) fn strongest(columns: &[&Numbers], all: &[Vec<Together>]) -> Vec<Said> {
    let pairs = all.iter().enumerate().flat_map(|(up, row)| {
        let each = row.iter().enumerate();
        each.filter_map(move |(across, one)| Some((up, across, one.strength?)))
    });
    let most = pairs.max_by(|a, b| a.2.abs().total_cmp(&b.2.abs()));
    let Some((up, across, strength)) = most else {
        return Vec::new();
    };
    let both = format!("{} and {}", columns[up].name, columns[across].name);
    vec![Said::words("", "Strongest"), Said::number(&both, strength)]
}

/// `a`, `b` and 3 more
pub(super) fn some_of(names: &[&str]) -> String {
    const FEW: usize = 3;
    let shown = names
        .iter()
        .take(FEW)
        .map(|name| format!("`{}`", visible(name)));
    let mut shown: Vec<String> = shown.collect();
    if names.len() > FEW {
        shown.push(format!("{} more", names.len() - FEW));
    }
    listed(&shown)
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let (all, rows) = columns(reading)?;
    if all.iter().all(|column| column.rows == 0) {
        return Ok(Figure::nothing(
            "There is nothing to compare yet, because no row has a number.",
        ));
    }
    let (some, same): (Vec<&Numbers>, Vec<&Numbers>) =
        all.iter().partition(|column| column.least < column.most);
    let mut left_out = Vec::new();
    if !same.is_empty() {
        let names: Vec<&str> = same.iter().map(|column| &column.name[..]).collect();
        let has = if same.len() == 1 { "has" } else { "have" };
        let names = some_of(&names);
        left_out.push(format!(
            "{names} left out, which {has} no two different values"
        ));
    }
    if some.len() < 2 {
        return Ok(Figure {
            left_out,
            ..Figure::nothing(
                "There is nothing to compare, because fewer than two columns have different numbers.",
            )
        });
    }
    let (shown, more) = some.split_at(some.len().min(MOST));
    if !more.is_empty() {
        let names: Vec<&str> = more.iter().map(|column| &column.name[..]).collect();
        left_out.push(format!("no room for {}", some_of(&names)));
    }
    let is_ranks = reading.word("method") == "ranks";
    let found = together(reading, shown, is_ranks, rows)?;
    let mut cells = Vec::new();
    for (up, column) in shown.iter().enumerate() {
        let own = Together {
            strength: Some(1.0),
            rows: column.rows,
        };
        for (across, one) in found[up].iter().chain([&own]).enumerate() {
            let name = match across == up {
                true => format!("{} with itself", column.name),
                false => format!("{} and {}", column.name, shown[across].name),
            };
            let strength = match one.strength {
                Some(strength) => Val::Number(strength),
                None => Val::Words("none".to_owned()),
            };
            let mut said = vec![Said {
                name: "Correlation".to_owned(),
                value: strength.clone(),
            }];
            if one.strength.is_none() {
                said.push(Said::words("One of them is always the same here", ""));
            }
            said.push(Said::rows("Rows with both", one.rows));
            cells.push(Cell {
                across,
                up,
                tone: Tone::Main,
                strength: f64::midpoint(one.strength.unwrap_or(0.0), 1.0),
                words: vec![strength],
                name,
                said,
            });
        }
    }
    let names: Vec<String> = shown.iter().map(|column| column.name.clone()).collect();
    let by = if is_ranks { ", by ranks" } else { "" };
    Ok(Figure {
        about: format!(
            "from -1, opposite, to 1, the same{by}, {}",
            counted(rows, "row", "rows")
        ),
        left_out,
        now: strongest(shown, &found),
        body: Body::Chart(Chart {
            marks: vec![Mark::Cells {
                cells,
                ramp: Some(Ramp {
                    from: -1.0,
                    to: 1.0,
                    middle: Some(0.0),
                    name: String::new(),
                }),
            }],
            ..Chart::new(Axis::words(names.clone()), Axis::words(names), Vec::new())
        }),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{cells, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Said, Val};

    /// The row and the column of each, and how strong it is.
    fn strengths(figure: &Figure) -> Vec<(usize, usize, f64)> {
        let each = cells(figure).iter().map(|cell| {
            let Val::Number(strength) = cell.said[0].value else {
                panic!("{:?}", cell.said)
            };
            assert!(close(cell.strength * 2.0 - 1.0, strength));
            (cell.up, cell.across, strength)
        });
        each.collect()
    }

    #[test]
    fn it_says_the_same_as_pandas() {
        let (sql, says) = expected("correlation_matrix");
        for (method, show) in [
            ("straight", "correlation_matrix"),
            ("ranks", "correlation_matrix, method = \"ranks\""),
        ] {
            let got = figure(&sql, show).expect(method);
            let ours = strengths(&got);
            assert_eq!(ours.len(), 10);
            for (up, across, strength) in ours {
                let theirs = numbers(&says[method][up])[across];
                assert!(
                    close(strength, theirs),
                    "{method} {up} {across}: {strength} {theirs}"
                );
            }
            assert_eq!(got.now[1].name, "guests and cups");
        }
    }

    /// Without a gap, all ranks are worked out at once.
    #[test]
    fn ranks_are_the_same_with_and_without_gaps() {
        let full = "SELECT i % 7 AS a, (i * i) % 11 AS b, -i AS c FROM range(50) AS r(i)";
        let gap = format!("{full} UNION ALL SELECT NULL, 1, 1 UNION ALL SELECT 1, NULL, NULL");
        let show = "correlation_matrix, method = \"ranks\"";
        let (one, other) = (
            figure(full, show).expect("full"),
            figure(&gap, show).expect("gaps"),
        );
        let (one, other) = (strengths(&one), strengths(&other));
        for at in [1, 3] {
            assert!(close(one[at].2, other[at].2), "{one:?} {other:?}");
        }
    }

    #[test]
    fn a_column_with_one_value_is_said_to_be_missing() {
        let sql =
            "SELECT i AS a, 3 AS b, -i AS c, NULL::DOUBLE AS d, 'x' AS e FROM range(5) AS r(i)";
        let got = figure(sql, "correlation_matrix").expect("cells");
        assert_eq!(cells(&got).len(), 3);
        assert_eq!(
            got.left_out,
            ["`b` and `d` left out, which have no two different values"]
        );
        assert!(close(strengths(&got)[1].2, -1.0));
        assert_eq!(got.now[1].name, "c and a");
        // Here `b` only changes where `a` is empty.
        let sql = "FROM (VALUES (1, 5), (2, 5), (3, 5), (NULL, 6)) AS t(a, b)";
        let got = figure(sql, "correlation_matrix").expect("cells");
        assert_eq!(cells(&got)[1].said[0], Said::words("Correlation", "none"));
        assert_eq!(cells(&got)[1].said[2], Said::rows("Rows with both", 3));
        assert!(got.now.is_empty());
    }

    #[test]
    fn of_many_columns_the_first_twelve_are_shown() {
        let columns: Vec<String> = (0..17)
            .map(|i| format!("(i * {i} + 1) % 13 AS c{i}"))
            .collect();
        let sql = format!("SELECT {} FROM range(40) AS r(i)", columns.join(", "));
        let got = figure(&sql, "correlation_matrix").expect("cells");
        assert_eq!(cells(&got).len(), 78);
        assert_eq!(
            got.left_out,
            [
                "`c0` and `c13` left out, which have no two different values",
                "no room for `c14`, `c15` and `c16`"
            ]
        );
    }

    #[test]
    fn little_and_very_large_numbers() {
        let why = figure("SELECT 1 AS a, 'x' AS b", "correlation_matrix").expect_err("one column");
        assert_eq!(
            why,
            "`t` has 1 column with numbers, and this needs at least two"
        );
        for none in [
            "SELECT 1 AS a, 2 AS b WHERE false",
            "SELECT 1 AS a, 2 AS b",
            "SELECT NULL::DOUBLE AS a, 'nan'::DOUBLE AS b",
        ] {
            let got = figure(none, "correlation_matrix").expect(none);
            assert!(why_nothing(&got).starts_with("There is nothing to compare"));
        }
        let sql = "FROM (VALUES (1.7e308, 1e-300), (-1.7e308, -1e-300), (0.0, 0.0)) AS t(a, b)";
        assert!(close(
            strengths(&figure(sql, "correlation_matrix").expect("cells"))[1].2,
            1.0
        ));
    }
}
