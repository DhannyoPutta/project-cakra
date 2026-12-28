//! The order in which somebody wants to see the rows of a table, and which of them. It is about
//! the whole table, so all of it has to be read. The table itself stays as it is.

use duckdb::Connection;
use serde::{Deserialize, Serialize};

use super::peek::{MOST_COLUMNS, find};
use super::table::is_number;
use super::worker::{Sources, check_saved, columns, name, open, quote};
use crate::approval::visible;
use crate::run::{Failure, Source};

/// So many filters fit in one question, and so many values in all of them.
const MOST: usize = 200;
const MOST_VALUES: usize = 5_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Sift {
    pub sort: Option<Sort>,
    /// A row has to fit all of them.
    pub filters: Vec<Filter>,
    /// Some value of the row has this in it.
    pub search: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sort {
    pub column: String,
    /// The largest first.
    pub down: bool,
}

/// What a value of one column has to be. Everything that is given has to fit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Filter {
    pub column: String,
    /// One of these. Nothing stands for a value that is not there.
    pub among: Option<Vec<Option<String>>>,
    /// At least this number or day.
    pub from: Option<String>,
    /// At most this number, or until the end of this day, month or year.
    pub to: Option<String>,
    /// With this in it. Small and capital letters are the same.
    pub has: Option<String>,
}

impl Sift {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// What has to be true for a row. Nothing if every row fits.
    pub(super) fn condition(
        &self,
        duckdb: &Connection,
        all: &[(String, String)],
    ) -> Result<Option<String>, Failure> {
        let values = self
            .filters
            .iter()
            .filter_map(|filter| filter.among.as_ref());
        if self.filters.len() > MOST || values.map(Vec::len).sum::<usize>() > MOST_VALUES {
            return Err(Failure::new("these are too many filters at once"));
        }
        let mut every = Vec::new();
        for filter in &self.filters {
            let (column, kind) = find(all, &filter.column)?;
            every.extend(filter.conditions(duckdb, column, kind)?);
        }
        if !self.search.is_empty() {
            // As they are shown, large numbers have separators.
            let plain = self.search.replace(',', "");
            let is_number = plain.parse::<f64>().is_ok();
            let columns = all.iter().take(MOST_COLUMNS);
            let any = columns.flat_map(|(column, _)| {
                let numbers = (is_number && plain != self.search).then(|| has(column, &plain));
                [Some(has(column, &self.search)), numbers]
            });
            let any: Vec<String> = any.flatten().collect();
            every.push(format!("coalesce({}, false)", any.join(" OR ")));
        }
        Ok((!every.is_empty()).then(|| every.join(" AND ")))
    }

    /// Rows with the same value stay as they are in the table, or two pages could show the same
    /// one. `row` is their number in it.
    pub(super) fn order(
        &self,
        all: &[(String, String)],
        row: &str,
    ) -> Result<Option<String>, Failure> {
        let Some(Sort { column, down }) = &self.sort else {
            return Ok(None);
        };
        let (column, kind) = find(all, column)?;
        // As people do, with `apple` before `Zebra`.
        let letters = if kind == "VARCHAR" {
            " COLLATE NOCASE.NOACCENT"
        } else {
            ""
        };
        let way = if *down { "DESC" } else { "ASC" };
        Ok(Some(format!(
            "ORDER BY {}{letters} {way} NULLS LAST, {row}",
            name(column)
        )))
    }
}

impl Filter {
    fn conditions(
        &self,
        duckdb: &Connection,
        column: &str,
        kind: &str,
    ) -> Result<Vec<String>, Failure> {
        let value = name(column);
        let mut every = Vec::new();
        if let Some(among) = &self.among {
            let texts: Vec<String> = among.iter().flatten().map(|text| quote(text)).collect();
            let mut any = Vec::new();
            if !texts.is_empty() {
                any.push(format!(
                    "CAST({value} AS VARCHAR) IN ({})",
                    texts.join(", ")
                ));
            }
            if among.contains(&None) {
                any.push(format!("{value} IS NULL"));
            }
            any.push("false".to_owned());
            every.push(format!("coalesce({}, false)", any.join(" OR ")));
        }
        if let Some(text) = &self.has {
            every.push(format!("coalesce({}, false)", has(column, text)));
        }
        let ends = [(">=", &self.from), ("<=", &self.to)];
        for (sign, end) in ends {
            let Some(end) = end else { continue };
            every.push(if is_number(kind) {
                let number = number(end, kind)?;
                // For DuckDB, what is no number is larger than all of them.
                let is_one = match kind {
                    "FLOAT" | "DOUBLE" => format!("NOT isnan({value}) AND "),
                    _ => String::new(),
                };
                format!("({is_one}{value} {sign} {number})")
            } else if kind == "DATE" || kind.starts_with("TIMESTAMP") && !kind.ends_with(']') {
                let (start, long) = moment(duckdb, end)?;
                let value = format!("CAST({value} AS TIMESTAMP)");
                match sign {
                    ">=" => format!("{value} >= {start}"),
                    _ => format!("{value} < {start} + INTERVAL 1 {long}"),
                }
            } else {
                return Err(Failure::new(format!(
                    "`{}` has no numbers and no days",
                    visible(column)
                )));
            });
        }
        Ok(every)
    }
}

fn has(column: &str, text: &str) -> String {
    let column = name(column);
    format!(
        "contains(lower(CAST({column} AS VARCHAR)), lower({}))",
        quote(text)
    )
}

fn number(text: &str, kind: &str) -> Result<String, Failure> {
    let is_whole_column = !(kind.starts_with("DECIMAL") || matches!(kind, "FLOAT" | "DOUBLE"));
    if let (true, Ok(whole)) = (is_whole_column, text.parse::<i128>()) {
        return Ok(format!("CAST('{whole}' AS HUGEINT)"));
    }
    match text.parse::<f64>() {
        // One in a column with short numbers is not quite the same as a long one.
        Ok(number) if number.is_finite() => Ok(match kind {
            "FLOAT" => format!("CAST('{number:e}' AS FLOAT)"),
            _ => format!("CAST('{number:e}' AS DOUBLE)"),
        }),
        _ => Err(Failure::new(format!("`{}` is no number", visible(text)))),
    }
}

/// When this begins, and how long it lasts: `2026`, `2026-03`, `2026-03-01`, and the same with
/// a time such as `18:30`.
fn moment(duckdb: &Connection, text: &str) -> Result<(String, &'static str), Failure> {
    let is_like = |shape: &str| {
        text.len() == shape.len()
            && text
                .chars()
                .zip(shape.chars())
                .all(|(one, like)| match like {
                    '0' => one.is_ascii_digit(),
                    like => one == like,
                })
    };
    let shapes = [
        ("0000", "-01-01", "YEAR"),
        ("0000-00", "-01", "MONTH"),
        ("0000-00-00", "", "DAY"),
        ("0000-00-00 00:00", "", "MINUTE"),
        ("0000-00-00 00:00:00", "", "SECOND"),
    ];
    let no_day = || Failure::new(format!("`{}` is no day such as 2026-03-01", visible(text)));
    let found = shapes.into_iter().find(|(shape, ..)| is_like(shape));
    let (_, rest, long) = found.ok_or_else(no_day)?;
    let start = quote(&format!("{text}{rest}"));
    let sql = format!("SELECT TRY_CAST({start} AS TIMESTAMP) IS NOT NULL");
    match duckdb.query_row(&sql, [], |row| row.get(0))? {
        true => Ok((format!("CAST({start} AS TIMESTAMP)"), long)),
        false => Err(no_day()),
    }
}

/// Which values a column has.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Listing {
    pub source: Source,
    pub column: String,
    /// More than that are no list that anybody reads.
    pub most: usize,
    pub characters: usize,
}

/// Each value with how often it is there. Nothing stands for one that is not there. There is no
/// list if they are too many or too long.
pub type Listed = Option<Vec<(Option<String>, u64)>>;

pub(super) fn list(wanted: &Listing) -> Result<Listed, Failure> {
    let duckdb = open()?;
    let mut sources = Sources {
        duckdb: &duckdb,
        allowed: Vec::new(),
        folders: Vec::new(),
        saved: std::collections::BTreeMap::new(),
    };
    let from = sources.from(&wanted.source)?;
    duckdb.execute_batch(&format!(
        "SET allowed_paths = [{}];
         SET enable_external_access = false;
         SET lock_configuration = true;",
        sources.allowed.join(", ")
    ))?;
    for database in sources.saved.values() {
        check_saved(&duckdb, database)?;
    }
    let all = columns(&duckdb, &format!("FROM {from}"))?;
    let (column, _) = find(&all, &wanted.column)?;
    let value = format!("CAST({} AS VARCHAR)", name(column));
    let most = wanted.most as u64;
    // Needs little memory, also if every value is another one.
    let sql = format!(
        "SELECT approx_count_distinct({value}), coalesce(max(length({value})), 0) FROM {from}"
    );
    let (about, longest): (u64, usize) =
        duckdb.query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?)))?;
    if about > 2 * most || longest > wanted.characters {
        return Ok(None);
    }
    let sql = format!(
        "SELECT v, count(*) FROM (SELECT {value} AS v FROM {from}) GROUP BY v
         ORDER BY v COLLATE NOCASE.NOACCENT NULLS LAST, v LIMIT {}",
        most + 1
    );
    let mut statement = duckdb.prepare(&sql)?;
    let found = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    let found: Vec<_> = found.collect::<Result<_, _>>()?;
    Ok((found.len() as u64 <= most).then_some(found))
}

#[cfg(test)]
mod tests {
    use super::super::peek::{Start, Wanted, peek};
    use super::*;

    const TABLE: &str = "FROM (VALUES
        (3, 'Zebra', DATE '2026-03-31', 1.5::DOUBLE, 12345.10::DECIMAL(9, 2)),
        (1, 'apple', DATE '2026-04-01', 'nan'::DOUBLE, 0.1::DECIMAL(9, 2)),
        (NULL, 'Éclair', NULL, NULL, NULL),
        (2, NULL, DATE '2025-12-31', -4, 7),
        (3, 'it''s', DATE '2026-03-01', 2, 7)
    ) AS t(n, word, day, part, money)";

    fn save(sql: &str) -> (tempfile::TempDir, Source) {
        let folder = tempfile::tempdir().expect("a folder");
        let place = folder.path().join("t.duckdb");
        let duckdb = Connection::open(&place).expect("open");
        let make = format!("CREATE TABLE result AS {sql}");
        duckdb.execute_batch(&make).expect("save");
        (folder, Source::Saved(place))
    }

    fn see(sql: &str, sift: Sift, skip: usize, rows: usize) -> Result<Start, String> {
        let (_folder, source) = save(sql);
        let wanted = Wanted {
            source,
            columns: Vec::new(),
            skip,
            rows,
            counts: true,
            characters: 100,
            sift,
        };
        peek(&wanted).map_err(|failure| failure.message)
    }

    /// The numbers of the first column.
    fn firsts(start: &Start) -> Vec<&str> {
        let rows = start.rows.iter();
        rows.map(|row| row[0].as_deref().unwrap_or("-")).collect()
    }

    fn sorted(column: &str, down: bool) -> Sift {
        let column = column.to_owned();
        Sift {
            sort: Some(Sort { column, down }),
            ..Sift::default()
        }
    }

    fn only(filter: Filter) -> Sift {
        Sift {
            filters: vec![filter],
            ..Sift::default()
        }
    }

    fn between(column: &str, from: Option<&str>, to: Option<&str>) -> Sift {
        only(Filter {
            column: column.to_owned(),
            from: from.map(str::to_owned),
            to: to.map(str::to_owned),
            ..Filter::default()
        })
    }

    #[test]
    fn rows_come_in_the_order_of_a_column_and_empty_ones_last() {
        for (column, down, expected) in [
            ("n", false, ["1", "2", "3", "3", "-"]),
            ("n", true, ["3", "3", "2", "1", "-"]),
            ("day", false, ["2", "3", "3", "1", "-"]),
            // Capital letters and accents do not matter.
            ("word", false, ["1", "-", "3", "3", "2"]),
        ] {
            let start = see(TABLE, sorted(column, down), 0, 9).expect(column);
            assert_eq!(firsts(&start), expected, "{column} {down}");
            assert_eq!((start.all_rows, start.fits), (Some(5), Some(5)));
        }
    }

    /// Otherwise a row could come twice while one scrolls, and another one never.
    #[test]
    fn rows_with_the_same_value_stay_in_their_order_on_every_page() {
        let sql = "SELECT range AS i, range % 3 AS same, 1 AS \"the row\" FROM range(50000)";
        let (_folder, source) = save(sql);
        let mut found = Vec::new();
        for skip in (0..900).step_by(300) {
            let wanted = Wanted {
                source: source.clone(),
                columns: Vec::new(),
                skip,
                rows: 300,
                counts: true,
                characters: 100,
                sift: sorted("same", true),
            };
            let start = peek(&wanted).expect("a page");
            assert_eq!(start.columns.len(), 3);
            found.extend(
                start
                    .rows
                    .iter()
                    .map(|row| row[0].clone().expect("a number")),
            );
        }
        let expected: Vec<String> = (0..900).map(|i| (3 * i + 2).to_string()).collect();
        assert_eq!(found, expected);
    }

    /// Several threads read such a table, and each of them gets another part.
    #[test]
    fn a_long_table_keeps_its_order_too() {
        let (folder, saved) = save("SELECT range AS i, range % 7 AS same FROM range(1500000)");
        let place = folder.path().join("t.csv");
        let duckdb = Connection::open_in_memory().expect("open");
        let copy = format!(
            "COPY (SELECT range AS i, range % 7 AS same FROM range(1500000)) TO {}",
            quote(&place.to_string_lossy())
        );
        duckdb.execute_batch(&copy).expect("a file");
        let csv = Source::Csv(place.to_string_lossy().into_owned());
        for source in [saved, csv] {
            for sift in [sorted("same", false), between("same", None, Some("0"))] {
                for skip in [0, 100_000] {
                    let wanted = Wanted {
                        source: source.clone(),
                        columns: Vec::new(),
                        skip,
                        rows: 500,
                        counts: true,
                        characters: 100,
                        sift: sift.clone(),
                    };
                    let start = peek(&wanted).expect("a page");
                    let expected: Vec<String> =
                        (skip..skip + 500).map(|i| (7 * i).to_string()).collect();
                    assert_eq!(firsts(&start), expected, "{source:?} {sift:?} {skip}");
                }
            }
        }
    }

    #[test]
    fn filters_keep_the_rows_that_fit() {
        let among = |column: &str, all: &[Option<&str>]| {
            only(Filter {
                column: column.to_owned(),
                among: Some(all.iter().map(|one| one.map(str::to_owned)).collect()),
                ..Filter::default()
            })
        };
        let having = |text: &str| {
            only(Filter {
                column: "word".to_owned(),
                has: Some(text.to_owned()),
                ..Filter::default()
            })
        };
        let search = |text: &str| Sift {
            search: text.to_owned(),
            ..Sift::default()
        };
        for (sift, expected) in [
            (between("n", Some("2"), None), vec!["3", "2", "3"]),
            (between("n", Some("1.5"), Some("2.5")), vec!["2"]),
            // What is no number is not large.
            (between("part", Some("1.5"), None), vec!["3", "3"]),
            (between("money", None, Some("0.1")), vec!["1"]),
            (
                between("day", Some("2026-03-01"), Some("2026-03-31")),
                vec!["3", "3"],
            ),
            (between("day", None, Some("2026-03")), vec!["3", "2", "3"]),
            (between("day", Some("2026"), None), vec!["3", "1", "3"]),
            (among("word", &[Some("it's"), None]), vec!["2", "3"]),
            (among("word", &[]), vec![]),
            (having("ZEB"), vec!["3"]),
            (having("'"), vec!["3"]),
            (search("APP"), vec!["1"]),
            (search("12,345.1"), vec!["3"]),
            (search("2026-03"), vec!["3", "3"]),
            (search("nowhere"), vec![]),
        ] {
            let start =
                see(TABLE, sift.clone(), 0, 9).unwrap_or_else(|why| panic!("{sift:?}: {why}"));
            assert_eq!(firsts(&start), expected, "{sift:?}");
            let count = Some(expected.len() as u64);
            assert_eq!((start.all_rows, start.fits), (Some(5), count), "{sift:?}");
        }
    }

    #[test]
    fn a_time_fits_until_the_end_of_its_day() {
        for kind in ["TIMESTAMP", "TIMESTAMP_NS", "TIMESTAMP_S", "TIMESTAMPTZ"] {
            let sql = format!(
                "SELECT i, ('2026-03-0' || i || ' 23:59:59+00')::{kind} AS t FROM range(1, 4) AS _(i)"
            );
            for (from, to, expected) in [
                (None, Some("2026-03-02"), vec!["1", "2"]),
                (Some("2026-03-02 23:59"), None, vec!["2", "3"]),
                (
                    Some("2026-03-01 23:59:59"),
                    Some("2026-03-01 23:59:59"),
                    vec!["1"],
                ),
            ] {
                let start = see(&sql, between("t", from, to), 0, 9);
                let start = start.unwrap_or_else(|why| panic!("{kind}: {why}"));
                assert_eq!(firsts(&start), expected, "{kind} {from:?} {to:?}");
            }
        }
    }

    #[test]
    fn a_question_that_makes_no_sense_is_refused() {
        for (sift, expected) in [
            (sorted("nn", false), "there is no column 'nn'"),
            (between("n", Some("many"), None), "`many` is no number"),
            (between("n", Some("inf"), None), "`inf` is no number"),
            (between("n", Some("1\0"), None), "`1\\u{0}` is no number"),
            (
                between("day", Some("2026-02-31"), None),
                "`2026-02-31` is no day such as 2026-03-01",
            ),
            (
                between("day", Some("soon"), None),
                "`soon` is no day such as 2026-03-01",
            ),
            (
                between("word", Some("a"), None),
                "`word` has no numbers and no days",
            ),
        ] {
            assert_eq!(see(TABLE, sift, 0, 9).expect_err(expected), expected);
        }
        let list = between("days", Some("2026"), None);
        let why = see("SELECT [TIMESTAMP '2026-01-01'] AS days", list, 0, 9);
        assert_eq!(
            why.expect_err("a list"),
            "`days` has no numbers and no days"
        );
    }

    /// The name of a column and what somebody types are never SQL.
    #[test]
    fn nothing_that_is_typed_or_named_is_read_as_sql() {
        let sql = "SELECT 1 AS \"a\"\"; DROP TABLE result; --\", 'x''); --' AS b";
        let column = "a\"; DROP TABLE result; --";
        let both = Sift {
            sort: Some(Sort {
                column: column.to_owned(),
                down: false,
            }),
            filters: vec![Filter {
                column: "b".to_owned(),
                among: Some(vec![Some("x'); --".to_owned())]),
                has: Some("'); --".to_owned()),
                ..Filter::default()
            }],
            search: "'); --".to_owned(),
        };
        assert_eq!(firsts(&see(sql, both, 0, 9).expect("a row")), ["1"]);
    }

    #[test]
    fn a_list_has_every_value_with_its_number_of_rows() {
        let list = |sql: &str, most| {
            let (_folder, source) = save(sql);
            let wanted = Listing {
                source,
                column: "v".to_owned(),
                most,
                characters: 5,
            };
            super::list(&wanted).expect("a list")
        };
        let some = "FROM (VALUES ('b'), ('A'), (NULL), ('b'), ('')) AS t(v)";
        let own = |text: &str| Some(text.to_owned());
        let expected = vec![(own(""), 1), (own("A"), 1), (own("b"), 2), (None, 1)];
        assert_eq!(list(some, 4), Some(expected));
        assert_eq!(list(some, 3), None);
        assert_eq!(list("SELECT range AS v FROM range(100000)", 50), None);
        assert_eq!(list("SELECT 'too long' AS v", 50), None);
        // Another column can be called like the one that we make.
        let (_folder, source) = save("SELECT 'a' AS word, 1 AS v UNION ALL SELECT 'a', 2");
        let wanted = Listing {
            source,
            column: "word".to_owned(),
            most: 9,
            characters: 5,
        };
        assert_eq!(
            super::list(&wanted).expect("a list"),
            Some(vec![(own("a"), 2)])
        );
    }
}
