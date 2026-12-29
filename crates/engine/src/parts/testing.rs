//! Lets the tests of the parts count on small tables, and compare with well-known packages.

use std::sync::LazyLock;

use serde_json::Value;
use toml_edit::DocumentMut;

use super::{
    Bin, Body, Cell, Chart, Figure, Given, Images, Length, Line, Listing, Mark, Said, Show, count,
};
use crate::duck::table::{Column, Table};
use crate::run::Failure;

/// What `tests/parts/expected.py` wrote.
static EXPECTED: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../tests/parts/expected.json")).expect("expected.json")
});

/// Data and what a package says about it.
pub fn expected(name: &str) -> (String, &'static Value) {
    let one = &EXPECTED[name];
    let columns = one["columns"].as_object().expect("columns");
    let rows = columns
        .values()
        .next()
        .and_then(Value::as_array)
        .expect("a column")
        .len();
    let columns = columns.iter().map(|(name, values)| {
        let values = values.as_array().expect("values").iter();
        let values: Vec<String> = values
            .map(|value| match value {
                Value::String(text) => format!("'{}'", text.replace('\'', "''")),
                Value::Null => "NULL".to_owned(),
                Value::Number(number) => format!("{number}::DOUBLE"),
                other => other.to_string(),
            })
            .collect();
        format!("([{}])[i + 1] AS \"{name}\"", values.join(", "))
    });
    let sql = format!(
        "SELECT {} FROM range({rows}) AS r(i)",
        columns.collect::<Vec<_>>().join(", ")
    );
    (sql, &one["says"])
}

pub fn numbers(value: &Value) -> Vec<f64> {
    let all = value.as_array().expect("a list").iter();
    all.map(|one| one.as_f64().expect("a number")).collect()
}

/// The settings are written as in a file, without the result.
pub fn figure(sql: &str, show: &str) -> Result<Figure, String> {
    on(&[("t", sql)], show, no_images)
}

/// What else the row of a point has.
pub fn row(sql: &str, show: &str, at: (f64, f64)) -> Result<Vec<Said>, String> {
    on(&[("t", sql)], show, |duckdb, tables, show| {
        super::row(duckdb, tables, show, at)
    })
}

/// The same with a second result, called `e`.
pub fn figure_with(sql: &str, other: &str, show: &str) -> Result<Figure, String> {
    on(&[("t", sql), ("e", other)], show, no_images)
}

/// For a part whose two results have names of their own. Each has the name of its setting.
pub fn compared(both: &[(&str, &str); 2], show: &str) -> Result<Figure, String> {
    on(both, show, no_images)
}

fn no_images(
    duckdb: &duckdb::Connection,
    tables: Vec<Table>,
    show: &Show,
) -> Result<Figure, Failure> {
    count(duckdb, tables, Vec::new(), show)
}

/// For a part with images: a folder called `i` with these, and maybe a table.
pub fn figure_of_images(names: &[&str], sql: Option<&str>, show: &str) -> Result<Figure, String> {
    with_images(Some(names), sql, show)
}

/// The same where the result `i` is one image.
pub fn figure_of_image(sql: &str, show: &str) -> Result<Figure, String> {
    with_images(None, Some(sql), show)
}

fn with_images(names: Option<&[&str]>, sql: Option<&str>, show: &str) -> Result<Figure, String> {
    let names = names.map(|all| all.iter().map(|name| (*name).to_owned()).collect());
    let listing = Listing {
        called: "i".to_owned(),
        names,
    };
    let show = match show.split_once(',') {
        Some((part, rest)) => format!("{part}, images = \"i\", {rest}"),
        None => format!("{show}, images = \"i\""),
    };
    let tables: Vec<(&str, &str)> = sql.map(|sql| ("t", sql)).into_iter().collect();
    on(&tables, &show, |duckdb, tables, show| {
        count(duckdb, tables, vec![listing.clone()], show)
    })
}

pub fn images(figure: &Figure) -> &Images {
    match &figure.body {
        Body::Images(images) => images,
        other => panic!("{other:?}"),
    }
}

fn on<T>(
    all: &[(&str, &str)],
    show: &str,
    ask: impl Fn(&duckdb::Connection, Vec<Table>, &Show) -> Result<T, Failure>,
) -> Result<T, String> {
    let (part, settings) = show.split_once(',').unwrap_or((show, ""));
    let text = format!("x = {{ {settings} }}");
    let text: DocumentMut = text.parse().expect("settings");
    let settings = text["x"].as_inline_table().expect("a table").iter();
    let settings = settings.map(|(key, value)| {
        let number = value
            .as_integer()
            .map(|one| one as f64)
            .or_else(|| value.as_float());
        let given = match (value.as_str(), value.as_bool(), number) {
            (Some(text), ..) => Given::Text(text.to_owned()),
            (_, Some(yes), _) => Given::Yes(yes),
            (.., Some(number)) => Given::Number(number),
            _ => panic!("{value}"),
        };
        (key.to_owned(), given)
    });
    let named = |(name, _): &(&str, &str)| ((*name).to_owned(), Given::Text((*name).to_owned()));
    let from = match all {
        [("t", _), ..] => vec![("from".to_owned(), Given::Text("t".to_owned()))],
        _ => all.iter().map(named).collect(),
    };
    let show = Show {
        part: part.to_owned(),
        settings: settings.chain(from).collect(),
        line: 0,
    };
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let tables = all.iter().map(|(name, sql)| {
        let made = duckdb.execute_batch(&format!("CREATE TABLE {name} AS {sql}"));
        made.expect("a table");
        let mut columns = duckdb
            .prepare(&format!(
                "SELECT column_name, column_type FROM (DESCRIBE {name})"
            ))
            .expect("columns");
        let columns = columns.query_map([], |row| {
            Ok(Column {
                name: row.get(0)?,
                kind: row.get(1)?,
            })
        });
        let columns = columns.expect("columns");
        Table {
            called: (*name).to_owned(),
            from: (*name).to_owned(),
            columns: columns.map(|column| column.expect("a column")).collect(),
        }
    });
    let tables = tables.collect();
    ask(&duckdb, tables, &show).map_err(|failure| failure.message)
}

pub fn chart(figure: &Figure) -> &Chart {
    match &figure.body {
        Body::Chart(chart) => chart,
        other => panic!("{other:?}"),
    }
}

pub fn why_nothing(figure: &Figure) -> &str {
    match &figure.body {
        Body::Nothing { why } => why,
        other => panic!("{other:?}"),
    }
}

pub fn bins(figure: &Figure) -> &[Bin] {
    let mut marks = chart(figure).marks.iter();
    let bins = marks.find_map(|mark| match mark {
        Mark::Bins { bins, .. } => Some(bins),
        _ => None,
    });
    bins.expect("bins")
}

pub fn lengths(figure: &Figure, i: usize) -> &[Length] {
    match &chart(figure).marks[i] {
        Mark::Lengths { lengths, .. } => lengths,
        other => panic!("{other:?}"),
    }
}

pub fn line(figure: &Figure, i: usize) -> &Line {
    match &chart(figure).marks[i] {
        Mark::Line(line) => line,
        other => panic!("{other:?}"),
    }
}

pub fn dots(figure: &Figure, i: usize) -> (&[(f64, f64)], &[String]) {
    match &chart(figure).marks[i] {
        Mark::Dots { points, names, .. } => (points, names),
        other => panic!("{other:?}"),
    }
}

pub fn cells(figure: &Figure) -> &[Cell] {
    let mut marks = chart(figure).marks.iter();
    let cells = marks.find_map(|mark| match mark {
        Mark::Cells { cells, .. } => Some(cells),
        _ => None,
    });
    cells.expect("cells")
}

/// Nearly the same, as far as adding up in another order goes.
pub fn close(one: f64, other: f64) -> bool {
    (one - other).abs() <= 1e-9 * one.abs().max(other.abs()).max(1.0)
}
