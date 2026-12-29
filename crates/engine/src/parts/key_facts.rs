//! Names with their values, one below the other.

use super::figure::Body;
use super::figure::Figure;
use super::reading::{Reading, counted};
use super::sheet::{Head, MOST_ROWS, Sheet, SheetCell, SheetRow, value_of, value_sql};
use super::{FROM, Group, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::duck::table::Column;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "key_facts",
    title: "Key facts",
    group: Group::Table,
    about: "A few names with their values, such as how many rows and days there are. A table with \
            one row gives a fact for each of its columns. With more rows, name the two columns.",
    settings: &[
        FROM,
        Setting::free("name", Takes::Column, "the column with the names"),
        Setting::free(
            "of",
            Takes::Column,
            "the column with the values, which can also be words or days",
        ),
    ],
    example: r#"show = { part = "key_facts", from = "summary" }"#,
    looks: &[look::TABLE],
    clash: |show| {
        let has = |name: &str| show.settings.contains_key(name);
        (has("name") != has("of")).then_some("needs both `name` and `of`, or none of them")
    },
    count,
};

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let table = reading.table();
    let (rows, left_out) = match reading.has("name") {
        true => two_columns(reading)?,
        false => one_row(reading, &table.columns)?,
    };
    if rows.is_empty() {
        return Ok(Figure::nothing(
            "There is nothing to show yet, because the table has no rows.",
        ));
    }
    Ok(Figure {
        about: String::new(),
        left_out,
        now: Vec::new(),
        body: Body::Table(Sheet {
            // Without a line above them, as the names say what the values are.
            heads: vec![Head::default(), Head::number("")],
            rows,
        }),
    })
}

type Facts = (Vec<SheetRow>, Vec<String>);

fn one_row(reading: &Reading<'_>, columns: &[Column]) -> Result<Facts, Failure> {
    let shown = &columns[..columns.len().min(MOST_ROWS)];
    let values: Vec<String> = shown.iter().flat_map(value_sql).collect();
    let sql = format!(
        "SELECT {} FROM {} LIMIT 2",
        values.join(", "),
        reading.from()
    );
    let mut rows = reading.all(&sql, |row| {
        let facts = shown.iter().enumerate().map(|(i, column)| {
            let value = value_of(column, row.get(2 * i)?, row.get(2 * i + 1)?);
            Ok(SheetRow::new(
                &column.name,
                vec![SheetCell::or_empty(value)],
            ))
        });
        facts.collect::<duckdb::Result<Vec<_>>>()
    })?;
    if rows.len() > 1 {
        return Err(Failure::new(format!(
            "`{}` has more than one row, so `key_facts` needs `name` and `of`, the columns with the \
             names and the values",
            visible(&reading.table().called)
        )));
    }
    let left_out = more(columns.len() as u64, "column", "columns");
    Ok((rows.pop().unwrap_or_default(), left_out))
}

fn two_columns(reading: &Reading<'_>) -> Result<Facts, Failure> {
    let (name, of) = (reading.column("name")?, reading.column("of")?);
    let [number, words] = value_sql(of);
    let all = reading.one(&format!("SELECT count(*) FROM {}", reading.from()), |row| {
        row.get(0)
    })?;
    reading.refuse_large(all)?;
    let sql = format!(
        "SELECT {}, {number}, {words} FROM {} LIMIT {MOST_ROWS}",
        name.words(),
        reading.from()
    );
    let rows = reading.all(&sql, |row| {
        let name: Option<String> = row.get(0)?;
        let value = value_of(of, row.get(1)?, row.get(2)?);
        let name = name.unwrap_or_else(|| "without a name".to_owned());
        Ok(SheetRow::new(name, vec![SheetCell::or_empty(value)]))
    })?;
    Ok((rows, more(all, "row", "rows")))
}

/// What to say if there are more than a card shows.
pub(super) fn more(all: u64, one: &str, many: &str) -> Vec<String> {
    let more = all.saturating_sub(MOST_ROWS as u64);
    let one = format!("more {one}");
    let more =
        (more > 0).then(|| format!("{} not shown", counted(more, &one, &format!("more {many}"))));
    more.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use crate::parts::sheet::tests::{names, sheet, words};
    use crate::parts::testing::{figure, why_nothing};
    use crate::parts::{Shows, Val};

    #[test]
    fn one_row_gives_a_fact_for_each_column() {
        let sql = "SELECT 9120 AS \"Rows\", DATE '2026-12-28' AS \"Newest\", 'Harbour' AS \"Shop\",
                   NULL AS \"Note\", 12345678901234567 AS \"Order\", 0.1 AS \"Share\", true AS \"Open\"";
        let got = figure(sql, "key_facts").expect("facts");
        let table = sheet(&got);
        assert_eq!(
            names(table),
            ["Rows", "Newest", "Shop", "Note", "Order", "Share", "Open"]
        );
        let value = |at: usize| match &table.rows[at].cells[0].shows {
            Shows::Value { value, .. } => value.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(value(0), Val::Number(9120.0));
        let time = 20815.0 * 86_400_000.0;
        assert_eq!(value(1), Val::When { time, is_day: true });
        assert_eq!(words(&table.rows[2].cells[0]), "Harbour");
        assert_eq!(table.rows[3].cells[0].shows, Shows::Empty);
        // Not rounded, because it can be the number of an order.
        assert_eq!(words(&table.rows[4].cells[0]), "12345678901234567");
        assert_eq!(value(5), Val::Number(0.1));
        assert_eq!(words(&table.rows[6].cells[0]), "true");
    }

    #[test]
    fn two_columns_give_a_fact_for_each_row() {
        let sql = "FROM (VALUES ('Rows', '9,120'), (NULL, '4'), ('Empty', NULL)) AS t(what, it)";
        let got = figure(sql, "key_facts, name = \"what\", of = \"it\"").expect("facts");
        assert_eq!(names(sheet(&got)), ["Rows", "without a name", "Empty"]);
        assert_eq!(words(&sheet(&got).rows[0].cells[0]), "9,120");
        let many = "SELECT i AS what, i AS it FROM range(52) AS r(i)";
        let got = figure(many, "key_facts, name = \"what\", of = \"it\"").expect("facts");
        assert_eq!(sheet(&got).rows.len(), 50);
        assert_eq!(got.left_out, ["2 more rows not shown"]);
    }

    #[test]
    fn what_cannot_be_shown_is_said() {
        let two = "SELECT i AS a FROM range(2) AS r(i)";
        let why = figure(two, "key_facts").expect_err("two rows");
        assert!(
            why.contains("`t` has more than one row, so `key_facts` needs"),
            "{why}"
        );
        let why = figure(two, "key_facts, name = \"a\"").expect_err("one column");
        assert_eq!(
            why,
            "`key_facts` needs both `name` and `of`, or none of them"
        );
        let none = figure(&format!("{two} WHERE false"), "key_facts").expect("nothing");
        assert!(why_nothing(&none).contains("has no rows"));
        let wide: Vec<String> = (0..51).map(|i| format!("{i} AS c{i}")).collect();
        let got = figure(&format!("SELECT {}", wide.join(", ")), "key_facts").expect("facts");
        assert_eq!(got.left_out, ["1 more column not shown"]);
    }
}
