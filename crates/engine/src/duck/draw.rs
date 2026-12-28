//! Reads the numbers of one layer of a chart. A chart has room for about a thousand of them, so
//! of a longer table come only those that make a difference in the picture.

use serde::{Deserialize, Serialize};

use super::worker::{Sources, check_saved, columns, name, open};
use crate::approval::visible;
use crate::run::{Failure, Source};
use crate::similar::{did_you_mean, similar};
use crate::views::Way;

/// So many rows come as they are. Of more, a line keeps its shape and points are picked.
const MOST: u64 = 1000;
/// Of a longer line, four rows of each part come: the first, the last, the lowest and the
/// highest.
const PARTS: u64 = MOST / 4;
/// More bars than this are thinner than a line.
const MOST_BARS: u64 = 400;
const MOST_WORDS: u64 = 100;
/// The longest word, in characters.
const LONGEST_WORD: usize = 100;

/// All rows are read, so larger tables need a step that makes them smaller.
const MOST_ROWS: u64 = 50_000_000;
/// The same for text files, in bytes, because these are slower to read.
const LONGEST_FILE: u64 = 256 * 1024 * 1024;

/// What to read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Drawing {
    pub source: Source,
    /// What the user calls the table.
    pub called: String,
    pub way: Way,
    pub across: String,
    /// The one with the numbers, or two for a band.
    pub columns: Vec<String>,
}

/// A layer that can be drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drawn {
    pub across: Across,
    /// From left to right: where it is, and the number of each column. Nothing stands for one
    /// that is not there.
    pub points: Vec<(At, Vec<Option<f64>>)>,
    pub all_rows: u64,
    /// Whether some points were left out that one could have seen.
    pub is_part: bool,
}

/// What a chart has from left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Across {
    /// In milliseconds since 1970, each at midnight.
    Day,
    /// The same with the time of the day.
    Time,
    Number,
    Word,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum At {
    Number(f64),
    Word(String),
}

pub(super) fn draw(wanted: &Drawing) -> Result<Drawn, Failure> {
    if let Source::Csv(path) = &wanted.source
        && std::fs::metadata(path).is_ok_and(|file| file.len() > LONGEST_FILE)
    {
        return Err(too_large(wanted));
    }
    let duckdb = open()?;
    let mut sources = Sources {
        duckdb: &duckdb,
        allowed: Vec::new(),
        folders: Vec::new(),
        saved: std::collections::BTreeMap::new(),
    };
    let from = sources.from(&wanted.source)?;
    // One thread, so that the same table always gives the same picture.
    duckdb.execute_batch(&format!(
        "SET threads = 1;
         SET allowed_paths = [{}];
         SET enable_external_access = false;
         SET lock_configuration = true;",
        sources.allowed.join(", ")
    ))?;
    for database in sources.saved.values() {
        check_saved(&duckdb, database)?;
    }
    // Both write down how many rows they have, so this reads nothing. It comes first, because
    // what follows reads all of them, also the ones that have no place in the chart.
    if matches!(wanted.source, Source::Saved(_) | Source::Parquet(_)) {
        let count = format!("SELECT count(*) FROM {from}");
        let rows: u64 = duckdb.query_row(&count, [], |row| row.get(0))?;
        if rows > MOST_ROWS {
            return Err(too_large(wanted));
        }
    }
    let all = columns(&duckdb, &format!("FROM {from}"))?;
    let (across, kind) = pick(&all, &wanted.across, wanted)?;
    // DuckDB cannot make milliseconds of these.
    let has_nanoseconds = kind == "TIMESTAMP_NS";
    let kind = kind_of(kind);
    let mut numbers = Vec::new();
    for column in &wanted.columns {
        let (column, kind) = pick(&all, column, wanted)?;
        if !is_number(kind) {
            return Err(Failure::new(format!(
                "`{}` in `{}` has no numbers",
                visible(column),
                visible(&wanted.called)
            )));
        }
        // What is no number, such as the result of 0/0, is a gap.
        let column = format!("CAST({} AS DOUBLE)", name(column));
        numbers.push(format!("CASE WHEN isfinite({column}) THEN {column} END"));
    }
    let column = name(across);
    let (at, is_there) = match kind {
        Across::Day | Across::Time => (
            // Without a time zone, a day is the same day everywhere.
            match has_nanoseconds {
                true => format!("CAST(epoch_ms(CAST({column} AS TIMESTAMP)) AS DOUBLE)"),
                false => format!("CAST(epoch_ms({column}) AS DOUBLE)"),
            },
            format!("{column} IS NOT NULL AND isfinite({column})"),
        ),
        Across::Number => (
            format!("CAST({column} AS DOUBLE)"),
            format!("isfinite(CAST({column} AS DOUBLE))"),
        ),
        Across::Word => (
            format!("left(CAST({column} AS VARCHAR), {LONGEST_WORD})"),
            format!("{column} IS NOT NULL"),
        ),
    };
    let numbers: Vec<String> = numbers
        .iter()
        .enumerate()
        .map(|(i, number)| format!("{number} AS n{i}"))
        .collect();
    let mut rows = format!(
        "SELECT {at} AS x, {} FROM {from} WHERE {is_there}",
        numbers.join(", ")
    );
    if wanted.way == Way::Points {
        rows = format!("SELECT * FROM ({rows}) WHERE n0 IS NOT NULL");
    }
    // In a query of its own, because in the same one DuckDB would keep all rows in memory.
    let (all_rows, low, high) = match kind {
        Across::Word => {
            let count = format!("SELECT count(*) FROM ({rows})");
            (duckdb.query_row(&count, [], |row| row.get(0))?, None, None)
        }
        _ => {
            let ends = format!("SELECT count(*), min(x), max(x) FROM ({rows})");
            duckdb.query_row(&ends, [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        }
    };
    let parts = in_parts(&rows, low.unwrap_or(0.0), high.unwrap_or(0.0));
    let is_part = all_rows > MOST && matches!(wanted.way, Way::Points);
    let sql = match (kind, wanted.way) {
        _ if all_rows > MOST_ROWS => return Err(too_large(wanted)),
        // Weekdays and months have an order that only the table knows.
        (Across::Word, _) if all_rows > MOST_WORDS => {
            return Err(too_many(wanted, across, all_rows, "words"));
        }
        (Across::Word, _) => rows,
        (_, Way::Bars) if all_rows > MOST_BARS => {
            return Err(too_many(wanted, across, all_rows, "bars"));
        }
        _ if all_rows <= MOST => format!("{rows} ORDER BY x"),
        (_, Way::Points) => format!(
            "FROM (FROM ({rows}) USING SAMPLE reservoir({MOST} ROWS) REPEATABLE (1)) ORDER BY x"
        ),
        (_, Way::Band) => format!(
            "{parts} SELECT min(x) AS x, min(n0), max(n1) FROM parts GROUP BY part ORDER BY x"
        ),
        (_, Way::Line | Way::Bars) => format!(
            "{parts}, shape AS (
                 SELECT unnest([
                     {{'x': min(x), 'n': arg_min(n0, x)}},
                     {{'x': arg_min(x, n0), 'n': min(n0)}},
                     {{'x': arg_max(x, n0), 'n': max(n0)}},
                     {{'x': max(x), 'n': arg_max(n0, x)}}
                 ]) AS one FROM parts WHERE n0 IS NOT NULL GROUP BY part
                 -- A part without any number is a gap.
                 UNION ALL
                 SELECT {{'x': min(x), 'n': NULL}} FROM parts GROUP BY part HAVING count(n0) = 0
             )
             SELECT DISTINCT one.x AS x, one.n AS n FROM shape ORDER BY x, n"
        ),
    };
    if wanted.way == Way::Bars {
        let twice = format!("SELECT count(*) > count(DISTINCT x) FROM ({sql})");
        if duckdb.query_row(&twice, [], |row| row.get(0))? {
            return Err(Failure::new(format!(
                "`{}` has several rows with the same `{}`, and there is one bar for each. \
                 Add a step that adds them up",
                visible(&wanted.called),
                visible(across)
            )));
        }
    }
    let mut statement = duckdb.prepare(&sql)?;
    let points = statement.query_map([], |row| {
        let at = match kind {
            Across::Word => At::Word(row.get(0)?),
            _ => At::Number(row.get(0)?),
        };
        let numbers = (1..=wanted.columns.len()).map(|i| row.get(i));
        Ok((at, numbers.collect::<Result<_, _>>()?))
    })?;
    Ok(Drawn {
        across: kind,
        points: points.collect::<Result<_, _>>()?,
        all_rows,
        is_part,
    })
}

/// All rows, each with the part of the chart in which it is.
fn in_parts(rows: &str, low: f64, high: f64) -> String {
    // Halves, because the whole way between the two can be more than a number can be.
    let part = match high > low {
        true => format!(
            "least(floor((x / 2 - {low:?}::DOUBLE / 2) / ({high:?}::DOUBLE / 2 - {low:?}::DOUBLE / 2) \
             * {PARTS}), {PARTS} - 1)"
        ),
        false => "0".to_owned(),
    };
    format!("WITH parts AS (SELECT *, {part} AS part FROM ({rows}))")
}

/// As in SQL, capital letters do not matter.
fn pick<'a>(
    all: &'a [(String, String)],
    wanted: &str,
    drawing: &Drawing,
) -> Result<(&'a str, &'a str), Failure> {
    let exact = all.iter().find(|(column, _)| column == wanted);
    let alike = || {
        let mut all = all.iter();
        all.find(|(column, _)| column.to_lowercase() == wanted.to_lowercase())
    };
    if let Some((column, kind)) = exact.or_else(alike) {
        return Ok((column, kind));
    }
    let table = visible(&drawing.called);
    let meant = similar(wanted, all.iter().map(|(column, _)| &column[..]));
    let meant = meant.map(|column| format!(". {}", did_you_mean(&visible(column))));
    Err(Failure::new(format!(
        "`{table}` has no column `{}`{}",
        visible(wanted),
        meant.unwrap_or_default()
    )))
}

fn kind_of(kind: &str) -> Across {
    match kind {
        "DATE" => Across::Day,
        kind if kind.starts_with("TIMESTAMP") => Across::Time,
        kind if is_number(kind) => Across::Number,
        _ => Across::Word,
    }
}

pub(super) fn is_number(kind: &str) -> bool {
    let whole = kind.strip_prefix('U').unwrap_or(kind);
    let is_whole = ["TINYINT", "SMALLINT", "INTEGER", "BIGINT", "HUGEINT"].contains(&whole);
    let is_decimal = kind.starts_with("DECIMAL(") && kind.ends_with(')');
    is_whole || is_decimal || matches!(kind, "FLOAT" | "DOUBLE")
}

fn too_large(wanted: &Drawing) -> Failure {
    Failure::new(format!(
        "`{}` is too large to draw. Add a step that makes it smaller, and draw what that gives",
        visible(&wanted.called)
    ))
}

fn too_many(wanted: &Drawing, across: &str, rows: u64, what: &str) -> Failure {
    let (called, across) = (visible(&wanted.called), visible(across));
    let help = match what {
        "bars" => "Use `line`, or add a step that adds them up",
        _ => "Add a step that adds them up",
    };
    let most = match what {
        "bars" => MOST_BARS,
        _ => MOST_WORDS,
    };
    Failure::new(format!(
        "`{called}` has {rows} rows, and a chart has room for {most} {what} of `{across}`. {help}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(folder: &tempfile::TempDir, sql: &str) -> Source {
        let path = folder.path().join("t.parquet");
        let path = path.to_string_lossy().into_owned();
        let duckdb = duckdb::Connection::open_in_memory().expect("open");
        let sql = format!("COPY ({sql}) TO '{path}' (FORMAT parquet)");
        duckdb.execute_batch(&sql).expect("a table");
        Source::Parquet(path)
    }

    fn drawn(sql: &str, way: Way, across: &str, columns: &[&str]) -> Result<Drawn, String> {
        let folder = tempfile::tempdir().expect("folder");
        let wanted = Drawing {
            source: table(&folder, sql),
            called: "daily".to_owned(),
            way,
            across: across.to_owned(),
            columns: columns.iter().map(|&column| column.to_owned()).collect(),
        };
        draw(&wanted).map_err(|failure| failure.message)
    }

    fn number(at: f64, one: impl Into<Option<f64>>) -> (At, Vec<Option<f64>>) {
        (At::Number(at), vec![one.into()])
    }

    #[test]
    fn a_short_table_comes_as_it_is_from_left_to_right() {
        let sql = "FROM (VALUES (DATE '1970-01-03', 5::DECIMAL(9, 1)), (DATE '1970-01-02', 7),
                   (NULL, 1), (DATE 'infinity', 2), (DATE '1970-01-04', NULL)) AS t(day, Cups)";
        let got = drawn(sql, Way::Line, "day", &["cups"]).expect("a line");
        let day = 86_400_000.0;
        assert_eq!(got.across, Across::Day);
        let all = [
            number(day, 7.0),
            number(2.0 * day, 5.0),
            number(3.0 * day, None),
        ];
        assert_eq!(got.points, all);
        assert_eq!((got.all_rows, got.is_part), (3, false));
        let sql = "SELECT TIMESTAMP '1970-01-01 00:00:01' AS t, 'nan'::DOUBLE AS n";
        let got = drawn(sql, Way::Line, "t", &["n"]).expect("a line");
        assert_eq!(
            (got.across, &got.points[..]),
            (Across::Time, &[number(1000.0, None)][..])
        );
    }

    #[test]
    fn words_keep_the_order_of_the_table() {
        let sql = "FROM (VALUES ('Mon', 1), ('Tue', 2), ('Fri', 3)) AS t(day, cups)";
        let got = drawn(sql, Way::Bars, "day", &["cups"]).expect("bars");
        let words = got.points.into_iter().map(|(at, _)| at);
        let all = ["Mon", "Tue", "Fri"].map(|word| At::Word(word.to_owned()));
        assert_eq!(
            (got.across, words.collect::<Vec<_>>()),
            (Across::Word, all.to_vec())
        );
        let many = "SELECT 'w' || range AS w, 1 AS n FROM range(101)";
        let why = drawn(many, Way::Bars, "w", &["n"]).expect_err("too many");
        assert_eq!(
            why,
            "`daily` has 101 rows, and a chart has room for 100 words of `w`. Add a step that \
             adds them up"
        );
    }

    /// A day without a sale among a million rows must not disappear.
    #[test]
    fn a_long_line_keeps_its_ends_and_its_peaks() {
        let sql = "SELECT range AS x, CASE range WHEN 0 THEN 3 WHEN 77777 THEN 900
                   WHEN 88888 THEN -900 WHEN 99999 THEN 4 ELSE range % 2 END AS n
                   FROM range(100000)";
        let got = drawn(sql, Way::Line, "x", &["n"]).expect("a line");
        assert!(got.points.len() <= 1000, "{}", got.points.len());
        assert_eq!((got.all_rows, got.is_part), (100_000, false));
        assert_eq!(got.points.first(), Some(&number(0.0, 3.0)));
        assert_eq!(got.points.last(), Some(&number(99_999.0, 4.0)));
        for peak in [number(77_777.0, 900.0), number(88_888.0, -900.0)] {
            assert!(got.points.contains(&peak));
        }
        let places = got.points.iter().map(|(at, _)| match at {
            At::Number(at) => *at,
            At::Word(_) => panic!("a word"),
        });
        assert!(places.is_sorted());
    }

    #[test]
    fn a_long_band_stays_as_wide_as_it_is() {
        let sql = "SELECT range AS x, -(range % 10) AS low, range % 10 AS high FROM range(5000)";
        let got = drawn(sql, Way::Band, "x", &["low", "high"]).expect("a band");
        assert!(got.points.len() <= 250);
        let is_wide = |(_, ends): &(At, Vec<Option<f64>>)| *ends == [Some(-9.0), Some(9.0)];
        assert!(got.points.iter().all(is_wide));
    }

    #[test]
    fn of_many_points_the_same_ones_come_each_time() {
        let sql = "SELECT range AS x, range AS n FROM range(5000)";
        let got = drawn(sql, Way::Points, "x", &["n"]).expect("points");
        assert_eq!(
            (got.points.len(), got.all_rows, got.is_part),
            (1000, 5000, true)
        );
        assert_eq!(drawn(sql, Way::Points, "x", &["n"]).expect("again"), got);
        let why = drawn(sql, Way::Bars, "x", &["n"]).expect_err("too many");
        assert!(
            why.contains("has room for 400 bars of `x`. Use `line`"),
            "{why}"
        );
    }

    #[test]
    fn numbers_at_the_edge_of_what_there_is_can_be_drawn() {
        let sql = "SELECT CASE WHEN range = 0 THEN -1.7e308 WHEN range = 1 THEN 1.7e308
                   ELSE range END AS x, 1 AS n FROM range(2000)";
        let got = drawn(sql, Way::Line, "x", &["n"]).expect("a line");
        assert_eq!(got.points.last(), Some(&number(1.7e308, 1.0)));
        let same = "SELECT 5 AS x, range AS n FROM range(2000)";
        let got = drawn(same, Way::Line, "x", &["n"]).expect("a line");
        assert!(got.points.contains(&number(5.0, 1999.0)));
        let none = "SELECT 5 AS x, 1 AS n WHERE false";
        assert_eq!(
            drawn(none, Way::Line, "x", &["n"]).expect("nothing").points,
            []
        );
    }

    #[test]
    fn every_kind_of_time_can_be_drawn() {
        for kind in ["TIMESTAMP_NS", "TIMESTAMP_S", "TIMESTAMP_MS", "TIMESTAMPTZ"] {
            let sql = format!("SELECT '1970-01-01 00:00:02+00'::{kind} AS t, 1 AS n");
            let got = drawn(&sql, Way::Line, "t", &["n"]);
            let got = got.unwrap_or_else(|why| panic!("{kind}: {why}"));
            let first = &got.points[..];
            assert_eq!(first, [number(2000.0, 1.0)], "{kind}");
        }
    }

    #[test]
    fn a_long_line_keeps_its_gap() {
        let sql = "SELECT range AS x, CASE WHEN range NOT BETWEEN 2000 AND 8000 THEN 1 END AS n
                   FROM range(10000)";
        let got = drawn(sql, Way::Line, "x", &["n"]).expect("a line");
        let is_gap = |(at, all): &(At, Vec<Option<f64>>)| {
            all[0].is_none() && matches!(at, At::Number(at) if (2000.0..=8000.0).contains(at))
        };
        assert!(got.points.iter().any(is_gap));
        assert!(got.points.len() <= 1000, "{}", got.points.len());
    }

    #[test]
    fn two_bars_never_stand_on_the_same_place() {
        let sql = "FROM (VALUES ('Ana', 90), ('Ana', 10), ('Bo', 20)) AS t(who, cups)";
        let why = drawn(sql, Way::Bars, "who", &["cups"]).expect_err("twice");
        assert_eq!(
            why,
            "`daily` has several rows with the same `who`, and there is one bar for each. Add a \
             step that adds them up"
        );
        assert!(drawn(sql, Way::Points, "who", &["cups"]).is_ok());
    }

    #[test]
    fn rows_without_a_number_are_no_points() {
        let sql = "SELECT range AS x, CASE WHEN range % 50 = 0 THEN 1 END AS n FROM range(5000)";
        let got = drawn(sql, Way::Points, "x", &["n"]).expect("points");
        assert_eq!((got.points.len(), got.all_rows), (100, 100));
        assert!(!got.is_part);
    }

    /// Such a file can be tiny. Rows without a place are not in the chart, but are read too.
    #[test]
    fn a_table_that_takes_too_long_is_refused_before_it_is_read() {
        let sql = "SELECT NULL::INTEGER AS x, 1::TINYINT AS n FROM range(50000001)";
        let why = drawn(sql, Way::Line, "x", &["n"]).expect_err("too large");
        assert!(why.contains("too large"), "{why}");
    }

    #[test]
    fn a_wrong_column_is_said_with_the_one_that_was_meant() {
        let sql = "SELECT 1 AS cups, 'a' AS \"wo\"\"rd\"";
        let why = drawn(sql, Way::Line, "cups", &["cupps"]).expect_err("no column");
        assert_eq!(why, "`daily` has no column `cupps`. Did you mean `cups`?");
        let why = drawn(sql, Way::Line, "cups", &["wo\"rd"]).expect_err("no number");
        assert_eq!(why, "`wo\"rd` in `daily` has no numbers");
        assert!(drawn(sql, Way::Line, "wo\"rd", &["cups"]).is_ok());
    }
}
