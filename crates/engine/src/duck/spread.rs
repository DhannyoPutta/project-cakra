//! What all columns of a table are like: from where to where the values go and how they are
//! spread, which ones are frequent, and where some are missing. All of the table is read twice.

use duckdb::Connection;
use duckdb::types::Value;
use serde::{Deserialize, Serialize};

use super::peek::MOST_COLUMNS;
use super::worker::{columns, name, open_only};
use crate::run::{Failure, Source};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spreading {
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    pub rows: u64,
    pub columns: Vec<Of>,
    /// Those that nobody looked at.
    pub more_columns: usize,
}

/// One column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Of {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub is: Is,
    pub missing: u64,
    /// How many different values there are, more or less.
    pub different: Option<u64>,
    /// Of numbers and days. Days count in seconds since 1970, and `low_day` says them in words.
    pub low: Option<f64>,
    pub high: Option<f64>,
    pub mean: Option<f64>,
    /// Which value has a quarter, half and three quarters of the others below it, more or less.
    pub quarters: Option<[f64; 3]>,
    pub low_day: Option<String>,
    pub high_day: Option<String>,
    /// How many are NaN or infinite. They stand in none of the bins.
    pub odd: u64,
    /// How many values are in each of `BINS` parts of the way from `low` to `high`.
    pub bins: Vec<u64>,
    /// The most frequent values, and how many of each there are.
    pub values: Vec<(String, u64)>,
    /// The table cut into `PLACES` parts, and how many are missing in each of them. Nothing if none
    /// is missing.
    pub gaps: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Is {
    Number,
    Day,
    /// Texts, yes or no, and other short values.
    Value,
    /// Lists, pictures, and other things that are not compared.
    Other,
}

const BINS: usize = 40;
pub const PLACES: usize = 200;
/// With more different values than that, none is frequent enough to be shown.
const MOST_DIFFERENT: u64 = 1000;
const SHOWN: usize = 20;
const LONGEST: usize = 100;

fn is_of(kind: &str) -> Is {
    let kind = kind.to_uppercase();
    let begins = |names: &[&str]| names.iter().any(|name| kind.starts_with(name));
    if kind.ends_with(']') || begins(&["STRUCT", "MAP", "UNION", "BLOB", "JSON", "BIT"]) {
        return Is::Other;
    }
    let numbers = [
        "TINYINT",
        "SMALLINT",
        "INTEGER",
        "BIGINT",
        "HUGEINT",
        "UTINYINT",
        "USMALLINT",
        "UINTEGER",
        "UBIGINT",
        "UHUGEINT",
        "FLOAT",
        "DOUBLE",
        "DECIMAL",
        "BIGNUM",
    ];
    if begins(&numbers) {
        return Is::Number;
    }
    match kind == "DATE" || kind.starts_with("TIMESTAMP") {
        true => Is::Day,
        false => Is::Value,
    }
}

/// The value as a number, or nothing if it is missing or no place on a line.
fn number_of(column: &str, is: Is) -> String {
    let column = name(column);
    match is {
        Is::Day => {
            format!("CASE WHEN isfinite({column}) THEN epoch(CAST({column} AS TIMESTAMP)) END")
        }
        _ => format!(
            "CASE WHEN isfinite(CAST({column} AS DOUBLE)) THEN CAST({column} AS DOUBLE) END"
        ),
    }
}

pub(super) fn spread(wanted: &Spreading) -> Result<Spread, Failure> {
    let (duckdb, from) = open_only(&wanted.source, "")?;
    let all = columns(&duckdb, &format!("FROM {from}"))?;
    let more_columns = all.len().saturating_sub(MOST_COLUMNS);
    let mut found: Vec<Of> = all
        .into_iter()
        .take(MOST_COLUMNS)
        .map(|(name, kind)| Of {
            is: is_of(&kind),
            name,
            kind,
            missing: 0,
            different: None,
            low: None,
            high: None,
            mean: None,
            quarters: None,
            low_day: None,
            high_day: None,
            odd: 0,
            bins: Vec::new(),
            values: Vec::new(),
            gaps: Vec::new(),
        })
        .collect();
    let rows = first(&duckdb, &from, &mut found)?;
    if rows > 0 {
        second(&duckdb, &from, rows, &mut found)?;
    }
    Ok(Spread {
        rows,
        columns: found,
        more_columns,
    })
}

/// How far the values go.
fn first(duckdb: &Connection, from: &str, found: &mut [Of]) -> Result<u64, Failure> {
    let mut asked = vec!["count(*)".to_owned()];
    for one in found.iter() {
        let column = name(&one.name);
        asked.push(format!("count({column})"));
        asked.push(match one.is {
            Is::Other => "NULL".to_owned(),
            _ => format!("approx_count_distinct({column})"),
        });
        match one.is {
            Is::Number | Is::Day => {
                let number = number_of(&one.name, one.is);
                asked.push(format!("count({number})"));
                asked.push(format!("min({number})"));
                asked.push(format!("max({number})"));
                asked.push(format!("avg({number})"));
                for part in [0.25, 0.5, 0.75] {
                    asked.push(format!("approx_quantile({number}, {part})"));
                }
                let (low, high) = match one.is {
                    Is::Day => (
                        format!("CAST(min({column}) AS VARCHAR)"),
                        format!("CAST(max({column}) AS VARCHAR)"),
                    ),
                    _ => ("NULL".to_owned(), "NULL".to_owned()),
                };
                asked.extend([low, high]);
            }
            Is::Value | Is::Other => {}
        }
    }
    let sql = format!("SELECT {} FROM {from}", asked.join(", "));
    let said = duckdb.query_row(&sql, [], |row| {
        (0..asked.len()).map(|at| row.get(at)).collect()
    });
    let said: Vec<Value> = said?;
    let mut said = said.into_iter();
    let mut next = || said.next().unwrap_or(Value::Null);
    let rows = whole(&next()).unwrap_or(0);
    for one in found {
        let there = whole(&next()).unwrap_or(0);
        one.missing = rows.saturating_sub(there);
        one.different = whole(&next());
        if matches!(one.is, Is::Number | Is::Day) {
            one.odd = there.saturating_sub(whole(&next()).unwrap_or(0));
            (one.low, one.high, one.mean) = (part(&next()), part(&next()), part(&next()));
            let quarters = [part(&next()), part(&next()), part(&next())];
            if let [Some(low), Some(middle), Some(high)] = quarters {
                one.quarters = Some([low, middle, high]);
            }
            (one.low_day, one.high_day) = (words(next()), words(next()));
        }
    }
    Ok(rows)
}

/// How they are spread, once it is known how far they go.
fn second(duckdb: &Connection, from: &str, rows: u64, found: &mut [Of]) -> Result<(), Failure> {
    enum What {
        Bins,
        Values,
        Gaps,
    }
    let mut asked = Vec::new();
    let mut what = Vec::new();
    let mut row = "the row".to_owned();
    while found.iter().any(|one| one.name.eq_ignore_ascii_case(&row)) {
        row.push('_');
    }
    let row = name(&row);
    for (at, one) in found.iter().enumerate() {
        let column = name(&one.name);
        let is_few = one.different.is_some_and(|many| many <= MOST_DIFFERENT);
        if let (Some(low), Some(high)) = (one.low, one.high)
            && high > low
            && (high - low).is_finite()
        {
            let number = number_of(&one.name, one.is);
            let last = BINS - 1;
            // `least` leaves out what is missing, and would count it in the last one.
            asked.push(format!(
                "histogram(least({last}, floor(({number} - ({low:e})) / ({:e}) * {BINS}))::INTEGER)
                 FILTER (WHERE {number} IS NOT NULL)",
                high - low
            ));
            what.push((at, What::Bins));
        }
        if is_few && one.is == Is::Value {
            asked.push(format!(
                "histogram(left(CAST({column} AS VARCHAR), {LONGEST}))"
            ));
            what.push((at, What::Values));
        }
        if one.missing > 0 {
            asked.push(format!(
                "histogram(({row} * {PLACES} // {rows})::INTEGER) FILTER (WHERE {column} IS NULL)"
            ));
            what.push((at, What::Gaps));
        }
    }
    if asked.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "SELECT {} FROM (SELECT *, row_number() OVER () - 1 AS {row} FROM {from})",
        asked.join(", ")
    );
    let said = duckdb.query_row(&sql, [], |row| {
        (0..asked.len()).map(|at| row.get(at)).collect()
    });
    let said: Vec<Value> = said?;
    for ((at, what), said) in what.into_iter().zip(said) {
        let one = &mut found[at];
        let Value::Map(pairs) = said else { continue };
        let pairs: Vec<&(Value, Value)> = pairs.iter().collect();
        let fill = |into: usize| {
            let mut all = vec![0; into];
            for (key, count) in &pairs {
                if let (Some(key), Some(count)) = (whole(key), whole(count))
                    && let Some(place) = all.get_mut(key as usize)
                {
                    *place = count;
                }
            }
            all
        };
        match what {
            What::Bins => one.bins = fill(BINS),
            What::Gaps => one.gaps = fill(PLACES),
            What::Values => {
                let mut all: Vec<(String, u64)> = pairs
                    .iter()
                    .filter_map(|(key, count)| Some((words(key.clone())?, whole(count)?)))
                    .collect();
                // Now it is known and no guess.
                one.different = Some(all.len() as u64);
                all.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                all.truncate(SHOWN);
                one.values = all;
            }
        }
    }
    Ok(())
}

fn whole(value: &Value) -> Option<u64> {
    match value {
        Value::Int(value) => u64::try_from(*value).ok(),
        Value::BigInt(value) => u64::try_from(*value).ok(),
        Value::HugeInt(value) => u64::try_from(*value).ok(),
        Value::UInt(value) => Some(u64::from(*value)),
        Value::UBigInt(value) => Some(*value),
        _ => None,
    }
}

fn part(value: &Value) -> Option<f64> {
    match value {
        Value::Double(value) => Some(*value).filter(|value| value.is_finite()),
        Value::Float(value) => Some(f64::from(*value)).filter(|value| value.is_finite()),
        _ => None,
    }
}

fn words(value: Value) -> Option<String> {
    match value {
        Value::Text(value) => Some(value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn see(sql: &str) -> Spread {
        let folder = tempfile::tempdir().expect("a folder");
        let place = folder.path().join("t.duckdb");
        let duckdb = Connection::open(&place).expect("open");
        let make = format!("CREATE TABLE result AS {sql}");
        duckdb.execute_batch(&make).expect("save");
        drop(duckdb);
        let source = Source::Saved(place);
        spread(&Spreading { source }).expect("a spread")
    }

    #[test]
    fn numbers_and_days_have_a_range_and_bins() {
        let all = see(
            "SELECT i AS n, DATE '2026-01-01' + i::INTEGER AS day, i / 4 AS part, i % 2 = 0 AS even
             FROM range(80) AS t(i)",
        );
        assert_eq!((all.rows, all.more_columns), (80, 0));
        let [n, day, part, even] = &all.columns[..] else {
            panic!("four columns")
        };
        assert_eq!((n.is, n.low, n.high), (Is::Number, Some(0.0), Some(79.0)));
        assert_eq!((n.mean, n.missing), (Some(39.5), 0));
        assert_eq!((n.bins.len(), n.bins.iter().sum::<u64>()), (BINS, 80));
        assert!(n.bins.iter().all(|many| *many > 0), "{:?}", n.bins);
        assert!((n.quarters.expect("quarters")[1] - 39.5).abs() < 2.0);
        assert_eq!(day.is, Is::Day);
        assert_eq!(day.low_day.as_deref(), Some("2026-01-01"));
        assert_eq!(day.high_day.as_deref(), Some("2026-03-21"));
        assert_eq!(day.bins.iter().sum::<u64>(), 80);
        assert_eq!((part.is, part.high), (Is::Number, Some(19.75)));
        let both = [("false".to_owned(), 40), ("true".to_owned(), 40)];
        assert_eq!((even.is, &even.values[..]), (Is::Value, &both[..]));
    }

    #[test]
    fn what_is_missing_is_known_with_its_place() {
        let all = see(
            "SELECT CASE WHEN i < 100 OR i = 399 THEN NULL ELSE 'x' || (i % 3) END AS word, i AS i
             FROM range(400) AS t(i)",
        );
        let word = &all.columns[0];
        assert_eq!((word.missing, word.different), (101, Some(3)));
        assert_eq!(word.values.iter().map(|one| one.1).sum::<u64>(), 299);
        assert_eq!((word.gaps[0], word.gaps[49], word.gaps[50]), (2, 2, 0));
        assert_eq!(word.gaps[PLACES - 1], 1, "one at the very end still shows");
        assert_eq!(all.columns[1].gaps, Vec::<u64>::new());
    }

    #[test]
    fn odd_values_and_odd_names_do_no_harm() {
        let all = see(
            "SELECT * FROM (VALUES ('nan'::DOUBLE, [1], '\"; DROP', 5, NULL::INTEGER),
             ('inf'::DOUBLE, [2], 'b', 5, NULL), (2.5, NULL, 'b', 5, NULL), (1, [], '', 5, NULL))
             AS t(\"a \"\"b\"\"\", list, \"the row\", same, nothing)",
        );
        let [odd, list, text, same, nothing] = &all.columns[..] else {
            panic!("five columns")
        };
        assert_eq!((odd.odd, odd.low, odd.high), (2, Some(1.0), Some(2.5)));
        assert_eq!(odd.bins.iter().sum::<u64>(), 2);
        assert_eq!((list.is, list.missing), (Is::Other, 1));
        assert_eq!(text.values[0], ("b".to_owned(), 2));
        assert_eq!(
            (same.low, same.high, same.bins.len()),
            (Some(5.0), Some(5.0), 0)
        );
        assert_eq!((nothing.missing, nothing.low), (4, None));
        assert_eq!(see("SELECT 1 AS a WHERE false").rows, 0);
    }
}
