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
    /// How many are NaN, infinite, or a day so far away that it is no moment. They stand in none of the bins.
    pub odd: u64,
    /// How many values are in each part of the way from `low` on, and how wide one part is. There are
    /// not more than `BINS`.
    pub bins: Vec<u64>,
    pub bin: Option<f64>,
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
/// Values often have only some places on the line, such as whole numbers, prices or days. These are
/// looked for, the widest first. Days are in seconds.
const NUMBER_GRAINS: [f64; 3] = [1.0, 0.1, 0.01];
const DAY_GRAINS: [f64; 3] = [86_400.0, 3600.0, 60.0];
/// With more places than that, it does not matter any more.
const MOST_PLACES: f64 = 4000.0;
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
            format!("CASE WHEN isfinite({column}) THEN epoch(TRY_CAST({column} AS TIMESTAMP)) END")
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
            bin: None,
            values: Vec::new(),
            gaps: Vec::new(),
        })
        .collect();
    let (rows, grains) = first(&duckdb, &from, &mut found)?;
    if rows > 0 {
        second(&duckdb, &from, rows, &grains, &mut found)?;
    }
    Ok(Spread {
        rows,
        columns: found,
        more_columns,
    })
}

/// How far the values go. Gives how many rows there are, and the grain of each column that has one.
fn first(
    duckdb: &Connection,
    from: &str,
    found: &mut [Of],
) -> Result<(u64, Vec<Option<f64>>), Failure> {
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
                        format!(
                            "CAST(min({column}) FILTER (WHERE {number} IS NOT NULL) AS VARCHAR)"
                        ),
                        format!(
                            "CAST(max({column}) FILTER (WHERE {number} IS NOT NULL) AS VARCHAR)"
                        ),
                    ),
                    _ => ("NULL".to_owned(), "NULL".to_owned()),
                };
                asked.extend([low, high]);
                asked.extend((0..3).map(|at| match one.is {
                    Is::Day => format!("bool_and({number} % {} = 0)", DAY_GRAINS[at]),
                    // 0.1 + 0.2 is not quite 0.3 in a computer.
                    _ => format!(
                        "bool_and(abs({number} - round({number}, {at})) <= {:e})",
                        NUMBER_GRAINS[at] / 10_000.0
                    ),
                }));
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
    let mut grains = vec![None; found.len()];
    for (at, one) in found.iter_mut().enumerate() {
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
            let all = match one.is {
                Is::Day => DAY_GRAINS,
                _ => NUMBER_GRAINS,
            };
            let fits = [next(), next(), next()].map(|value| value == Value::Boolean(true));
            grains[at] = all.into_iter().zip(fits).find(|(_, fits)| *fits);
        }
    }
    let grains = grains.into_iter();
    Ok((rows, grains.map(|found| Some(found?.0)).collect()))
}

/// How they are spread, once it is known how far they go.
fn second(
    duckdb: &Connection,
    from: &str,
    rows: u64,
    grains: &[Option<f64>],
    found: &mut [Of],
) -> Result<(), Failure> {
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
    for (at, one) in found.iter_mut().enumerate() {
        let column = name(&one.name);
        let is_few = one.different.is_some_and(|many| many <= MOST_DIFFERENT);
        if let (Some(low), Some(high)) = (one.low, one.high)
            && high > low
            && (high - low).is_finite()
        {
            let number = number_of(&one.name, one.is);
            // Each bin has as many of the places as the others. Else some look empty that are not.
            let places = |grain: f64| ((high - low) / grain).round() + 1.0;
            // Very small numbers are all close to the same whole one.
            let grain = grains[at].filter(|grain| (2.0..=MOST_PLACES).contains(&places(*grain)));
            let (far, wide, many) = match grain {
                Some(grain) => {
                    let each = (places(grain) / BINS as f64).ceil();
                    one.bin = Some(each * grain);
                    let far = format!("round(({number} - ({low:e})) / {grain:e})");
                    (far, each, (places(grain) / each).ceil() as usize)
                }
                None => {
                    let wide = (high - low) / BINS as f64;
                    one.bin = Some(wide);
                    (format!("({number} - ({low:e}))"), wide, BINS)
                }
            };
            one.bins = vec![0; many];
            let last = many - 1;
            // `least` leaves out what is missing, and would count it in the last one.
            asked.push(format!(
                "histogram(least({last}, floor({far} / {wide:e}))::INTEGER)
                 FILTER (WHERE {number} IS NOT NULL)"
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
            What::Bins => one.bins = fill(one.bins.len()),
            What::Gaps => one.gaps = fill(PLACES),
            What::Values => {
                let mut all: Vec<(String, u64)> = pairs
                    .iter()
                    .filter_map(|(key, count)| Some((words(key.clone())?, whole(count)?)))
                    .collect();
                // Now it is known and no guess, unless several long ones begin in the same way.
                if all.iter().all(|(text, _)| text.chars().count() < LONGEST) {
                    one.different = Some(all.len() as u64);
                }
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
        assert_eq!((n.bins.len(), n.bin), (BINS, Some(2.0)));
        assert!(n.bins.iter().all(|many| *many == 2), "{:?}", n.bins);
        assert!((n.quarters.expect("quarters")[1] - 39.5).abs() < 2.0);
        assert_eq!(day.is, Is::Day);
        assert_eq!(day.low_day.as_deref(), Some("2026-01-01"));
        assert_eq!(day.high_day.as_deref(), Some("2026-03-21"));
        assert_eq!(day.bins.iter().sum::<u64>(), 80);
        assert_eq!((part.is, part.high), (Is::Number, Some(19.75)));
        let both = [("false".to_owned(), 40), ("true".to_owned(), 40)];
        assert_eq!((even.is, &even.values[..]), (Is::Value, &both[..]));
    }

    /// Prices from 2 to 6 in steps of 0.1 have 41 places. In 40 bins of the same width, one would
    /// look twice as high as the others, and with 60 places every other one.
    #[test]
    fn values_with_few_places_are_spread_evenly() {
        let all = see(
            "SELECT 2 + (i % 40) / 10 AS price, TIMESTAMP '2026-01-01' + INTERVAL 1 DAY * (i % 60) AS day,
             (i % 50)::DOUBLE / 3 AS part, (i % 55) / 100 - 0.3 AS cents FROM range(66000) AS t(i)",
        );
        for one in &all.columns {
            assert_eq!(one.bins.iter().sum::<u64>(), 66000, "{}", one.name);
        }
        let [price, day, part, cents] = &all.columns[..] else {
            panic!("four columns")
        };
        assert!(price.bins.iter().all(|many| *many == 1650), "{price:?}");
        assert_eq!((day.bins.len(), day.bin), (30, Some(2.0 * 86_400.0)));
        assert!(day.bins.iter().all(|many| *many == 2200), "{day:?}");
        assert_eq!((part.bins.len(), cents.bins.len()), (BINS, 28));
        assert!(
            cents.bins[..27].iter().all(|many| *many == 2400),
            "{cents:?}"
        );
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

    #[test]
    fn very_small_numbers_are_still_spread() {
        let all = see(
            "SELECT (1 + i % 9) / 100000 AS a, 5 + (i % 9) / 100000 AS b FROM range(900) AS t(i)",
        );
        for one in &all.columns {
            assert_eq!(one.bins.len(), BINS, "{one:?}");
            let filled = one.bins.iter().filter(|many| **many > 0).count();
            assert_eq!((filled, one.bins.iter().sum::<u64>()), (9, 900));
        }
    }

    #[test]
    fn a_day_that_is_very_far_away_does_no_harm() {
        let all = see(
            "SELECT * FROM (VALUES (DATE '2026-01-01', TIMESTAMP 'infinity'), (DATE '400000-01-01', TIMESTAMP '2026-01-01'),
             (DATE '2026-01-03', TIMESTAMP '2026-01-05')) AS t(day, moment)",
        );
        let [day, moment] = &all.columns[..] else {
            panic!("two columns")
        };
        assert_eq!((day.odd, moment.odd), (1, 1));
        assert_eq!(day.high_day.as_deref(), Some("2026-01-03"));
        assert_eq!(moment.high_day.as_deref(), Some("2026-01-05 00:00:00"));
    }

    #[test]
    fn long_texts_that_begin_alike_are_still_different() {
        let all = see("SELECT repeat('x', 120) || i AS a FROM range(500) AS t(i)");
        let many = all.columns[0].different.expect("a number");
        assert!((400..600).contains(&many), "{many}");
    }
}
