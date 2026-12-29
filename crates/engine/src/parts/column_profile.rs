//! What each column of a table is like: how its values spread, and how many are empty.

use super::figure::{Axis, Body, Figure, Kind, Said, Val};
use super::histogram;
use super::key_facts::more;
use super::missing_values::is_empty;
use super::reading::{Reading, counted};
use super::sheet::{Head, MOST_ROWS, Sheet, SheetCell, SheetRow, Shows, Weight};
use super::{FROM, Group, NO_CLASH, Part, look};
use crate::duck::draw::Across;
use crate::duck::table::Column;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "column_profile",
    title: "Column profile",
    group: Group::Table,
    about: "A line for each column: a small histogram and the median, or how many different words \
            there are and the most frequent one, and how many rows are empty. Take it to get to \
            know a table.",
    settings: &[FROM],
    example: r#"show = { part = "column_profile", from = "visits" }"#,
    looks: &[look::TABLE],
    clash: NO_CLASH,
    count,
};

/// So many fit into a small picture.
const BARS: u64 = 14;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let columns = &reading.table().columns;
    let shown = &columns[..columns.len().min(MOST_ROWS)];
    let empty = shown
        .iter()
        .map(|column| format!("count(*) FILTER ({})", is_empty(column)));
    let sql = format!(
        "SELECT count(*), {} FROM {}",
        empty.collect::<Vec<_>>().join(", "),
        reading.from()
    );
    let counts: Vec<u64> =
        reading.one(&sql, |row| (0..=shown.len()).map(|i| row.get(i)).collect())?;
    let all = counts[0];
    reading.refuse_large(all)?;
    if all == 0 {
        return Ok(Figure::nothing(
            "There is nothing to show yet, because the table has no rows.",
        ));
    }
    let mut rows = Vec::new();
    for (column, &empty) in shown.iter().zip(&counts[1..]) {
        let [spread, middle] = match column.across() {
            Across::Word => words(reading, column)?,
            _ => spread(reading, column)?,
        };
        let weight = if empty == 0 {
            Weight::Soft
        } else {
            Weight::Plain
        };
        let missing = SheetCell::weighted(Val::Rows { rows: empty as f64 }, weight);
        let missing = missing.saying(vec![Said::share("Rows", empty, all, "all")]);
        rows.push(SheetRow::new(&column.name, vec![spread, middle, missing]));
    }
    Ok(Figure {
        about: counted(all, "row", "rows"),
        left_out: more(columns.len() as u64, "column", "columns"),
        now: Vec::new(),
        body: Body::Table(Sheet {
            heads: vec![
                Head::words("Column"),
                Head::words("Spread"),
                Head::number("Middle"),
                Head::number("Empty"),
            ],
            rows,
        }),
    })
}

/// A small histogram and the median.
fn spread(reading: &Reading<'_>, column: &Column) -> Result<[SheetCell; 2], Failure> {
    let (at, is_there) = column.place();
    let rows = format!("SELECT {at} AS n FROM {} WHERE {is_there}", reading.from());
    let sql = format!(
        "SELECT min(n), max(n), quantile_cont(n, 0.5), bool_and(n = floor(n)) FROM ({rows})"
    );
    let ends = reading.one(&sql, |row| {
        let ends: (Option<f64>, Option<f64>) = (row.get(0)?, row.get(1)?);
        let middle: (Option<f64>, Option<bool>) = (row.get(2)?, row.get(3)?);
        Ok(ends.0.zip(ends.1).zip(middle.0.zip(middle.1)))
    })?;
    let Some(((least, most), (median, is_whole))) = ends else {
        return Ok([Shows::None.into(), Shows::None.into()]);
    };
    let is_time = column.across() != Across::Number;
    let is_day = column.across() == Across::Day;
    let is_whole = is_whole && !is_time;
    let bins = histogram::few(reading, &rows, (least, most), is_whole, BARS)?;
    let kind = match is_time {
        true => Kind::Time { is_day },
        false => Kind::Number {
            from: None,
            to: None,
            is_whole: is_whole && bins.len() < BARS as usize
                || is_whole && most - least < BARS as f64,
        },
    };
    let value = |value: f64| match is_time {
        true => Val::When {
            time: value,
            is_day,
        },
        false => Val::Number(value),
    };
    let ends = [("Median", median), ("Smallest", least), ("Largest", most)];
    let ends = ends.map(|(name, one)| Said {
        name: name.to_owned(),
        value: value(one),
    });
    let across = Axis { kind, name: None };
    Ok([
        Shows::Bins { across, bins }.into(),
        SheetCell::value(value(median)).saying(ends.to_vec()),
    ])
}

/// How many different ones there are, and the most frequent one.
fn words(reading: &Reading<'_>, column: &Column) -> Result<[SheetCell; 2], Failure> {
    let sql = format!(
        "WITH words AS (SELECT {} AS w, count(*) AS c FROM {} WHERE {} IS NOT NULL GROUP BY 1)
         SELECT w, c, (SELECT count(*) FROM words), (SELECT sum(c)::UBIGINT FROM words)
         FROM words ORDER BY c DESC, w LIMIT 1",
        column.words(),
        reading.from(),
        column.sql()
    );
    let mut most = reading.all(&sql, |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u64>(1)?,
            row.get::<_, u64>(2)?,
            row.get::<_, u64>(3)?,
        ))
    })?;
    let Some((word, rows, different, there)) = most.pop() else {
        return Ok([Shows::None.into(), Shows::None.into()]);
    };
    let words = counted(different, "word", "words");
    let said = match different == there && there > 1 {
        // Then none of them is more frequent.
        true => format!("{words}, each only once"),
        false => format!("{words}, most: {word}"),
    };
    let cell = SheetCell::weighted(Val::Words(said), Weight::Soft);
    let cell = cell.saying(vec![
        Said::words("Most frequent", &word),
        Said::share("Rows", rows, there, "those with a word"),
    ]);
    Ok([cell, Shows::None.into()])
}

#[cfg(test)]
mod tests {
    use crate::parts::sheet::tests::{names, number, sheet, words};
    use crate::parts::testing::{close, expected, figure, numbers, why_nothing};
    use crate::parts::{Axis, Bin, Figure, Kind, Said, Shows, Val};

    fn bins(figure: &Figure, row: usize) -> (&Axis, &[Bin]) {
        match &sheet(figure).rows[row].cells[0].shows {
            Shows::Bins { across, bins } => (across, bins),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_describes_the_same_as_pandas() {
        let (sql, says) = expected("profile");
        let got = figure(&sql, "column_profile").expect("a table");
        let table = sheet(&got);
        assert_eq!(names(table), ["guests", "minutes", "shop"]);
        for row in &table.rows {
            if let Some(median) = says["median"][&row.name].as_f64() {
                assert!(close(number(&row.cells[1]).expect("a median"), median));
            }
            assert_eq!(number(&row.cells[2]), says["empty"][&row.name].as_f64());
        }
        let (_, bars) = bins(&got, 1);
        let counts: Vec<f64> = bars.iter().map(|bin| bin.value).collect();
        assert_eq!(counts, numbers(&says["counts"]));
        let said = says["words"].as_str().expect("words");
        assert_eq!(words(&table.rows[2].cells[0]), said);
    }

    #[test]
    fn few_whole_numbers_have_a_bar_each() {
        let sql = "SELECT i % 3 + 1 AS guests, DATE '2026-01-01' + (i % 3)::INTEGER AS day
                   FROM range(8) AS r(i)";
        let got = figure(sql, "column_profile").expect("a table");
        let (axis, bars) = bins(&got, 0);
        assert!(matches!(axis.kind, Kind::Number { is_whole: true, .. }));
        let bars: Vec<(f64, f64)> = bars.iter().map(|bin| (bin.from, bin.value)).collect();
        assert_eq!(bars, [(1.0, 3.0), (2.0, 3.0), (3.0, 2.0)]);
        let (axis, days) = bins(&got, 1);
        assert_eq!(axis.kind, Kind::Time { is_day: true });
        assert_eq!(days.iter().map(|bin| bin.value).sum::<f64>(), 8.0);
        assert_eq!(days[0].said, [Said::share("Rows", 3, 8, "all")]);
        let Shows::Value { value, .. } = &sheet(&got).rows[1].cells[1].shows else {
            panic!("no median")
        };
        let time = 20455.0 * 86_400_000.0;
        assert_eq!(*value, Val::When { time, is_day: true });
    }

    #[test]
    fn a_column_can_have_nothing() {
        let sql =
            "SELECT NULL::DOUBLE AS a, NULL::VARCHAR AS b, 5 AS c, 'x' AS d, 'nan'::DOUBLE AS e";
        let got = figure(sql, "column_profile").expect("a table");
        let table = sheet(&got);
        let shows = |at: usize| &table.rows[at].cells[0].shows;
        assert_eq!(
            (shows(0), shows(1), shows(4)),
            (&Shows::None, &Shows::None, &Shows::None)
        );
        let empty: Vec<_> = table.rows.iter().map(|row| number(&row.cells[2])).collect();
        assert_eq!(empty, [1.0, 1.0, 0.0, 0.0, 1.0].map(Some));
        assert_eq!(bins(&got, 2).1.len(), 1);
        assert_eq!(words(&table.rows[3].cells[0]), "1 word, most: x");
        let each = figure(
            "SELECT 'a' || i AS a FROM range(3) AS r(i)",
            "column_profile",
        );
        let each = each.expect("a table");
        assert_eq!(
            words(&sheet(&each).rows[0].cells[0]),
            "3 words, each only once"
        );
        let none = figure("SELECT 1 AS a WHERE false", "column_profile").expect("nothing");
        assert!(why_nothing(&none).contains("no rows"));
        let wide: Vec<String> = (0..52).map(|i| format!("{i} AS c{i}")).collect();
        let got = figure(&format!("SELECT {}", wide.join(", ")), "column_profile");
        let got = got.expect("a table");
        assert_eq!(got.left_out, ["2 more columns not shown"]);
    }

    #[test]
    fn a_column_called_w_takes_nothing_from_the_others() {
        let sql = "FROM (VALUES (1, 'tea'), (2, 'tea'), (3, 'coffee')) AS t(w, drink)";
        let got = figure(sql, "column_profile").expect("a table");
        assert_eq!(words(&sheet(&got).rows[1].cells[0]), "2 words, most: tea");
    }

    #[test]
    fn no_row_of_very_large_whole_numbers_is_lost() {
        // Not each of these has a place of its own as a number with a point.
        for first in ["100000000000000000", "10000000000000000"] {
            let sql = format!("SELECT {first} + i AS id FROM range(10) AS r(i)");
            let got = figure(&sql, "column_profile").expect("a table");
            let (_, bars) = bins(&got, 0);
            let rows: f64 = bars.iter().map(|bar| bar.value).sum();
            assert_eq!(rows, 10.0, "{first}");
            assert!(bars.iter().all(|bar| bar.from < bar.to), "{first}");
        }
    }
}
