//! Tries expressions of a query on some rows that were looked at. That says more than any
//! rule about how many different values come out, and how many rows a filter keeps. Only
//! expressions made of functions from a list run here, because the query can be a stranger's.
//! How much is tried is counted and not timed, so every computer gets the same answers.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::Value;

use super::cost;
use super::guess::{Field, Words, arguments, children, column_exactly, text};
use super::letters;
use super::look::{Column, Looked, Seen, Stat, Table, ask, distinct};
use super::size::{self, Size};
use super::texts::Look;
use super::worker::quote;

/// This many rows are enough to try an expression on.
const ROWS: f64 = 20_480.0;
/// Rows with a longer text than this are left out. Some functions make a text many times as
/// long, and one of 40 MB would take all the time and memory.
pub(super) const LONGEST: f64 = 4_000.0;
/// Without this part of the rows, the others say nothing.
const MOST_LOST: f64 = 0.5;
/// What can be tried for one query, in bytes that would take as long to go through. It is
/// about a second on the computer of the owner.
const MOST_WORK: f64 = 1.5e9;
/// What finding out how many different values there are takes for each row.
const EACH: f64 = 150.0;
/// Rows that tell what texts look like, and so much of each.
const TEXTS: f64 = 300.0;
const LETTERS: usize = 100;
/// Expressions that are written in more letters than this are not tried. Names can stand
/// for each other, and then they become very long.
const MOST_LETTERS: usize = 20_000;
/// The longest new text or pattern for functions that replace something.
const SHORT: usize = 100;
/// Nothing is tried that can make more bytes than this for one row. DuckDB makes them for
/// 2,048 rows at once in each thread, before it looks at its own limit.
const MOST_BYTES: f64 = 70_000.0;
/// So many rows that meet are no chance.
const ENOUGH: f64 = 30.0;

/// The rows on which something can be tried, and what to try.
#[derive(Debug, Clone)]
pub(super) struct Sample {
    /// A table or query. It has a number for each row in `nr`, and the place that the row
    /// is from in `piece`.
    pub rows_of: Arc<str>,
    pub value: String,
    /// All samples with the same one have the same rows of the same file.
    origin: Arc<str>,
    /// How many rows there are, and which part of them had to be left out.
    rows: f64,
    lost: f64,
    /// What it takes to calculate the value for one row, in bytes.
    work: f64,
    /// How long the value is.
    size: Size,
    /// How many bytes are made for one row at most, until the value is there: for the value,
    /// and for the rows themselves.
    made: f64,
    below: f64,
    /// How many times longer the texts are that were left out, on average.
    longer: f64,
    /// A filter that could not be tried left only one in so many of these rows, and nobody
    /// knows which.
    loose: f64,
    /// See `Looked::is_spread`.
    pub is_spread: bool,
    /// It is a column of a file with all its rows, so its values are known already.
    pub is_plain: bool,
}

/// Lets expressions be tried on the columns of a table. All of its columns get the same
/// rows, so that an expression can use several.
pub(super) fn attach(table: &mut Table) {
    let mut origins: BTreeMap<String, Vec<(usize, Arc<Looked>)>> = BTreeMap::new();
    for (place, column) in table.columns.iter().enumerate() {
        if let Some(looked) = column.stat.looked.as_ref() {
            let all = origins.entry(looked.origin.clone()).or_default();
            all.push((place, Arc::clone(looked)));
        }
    }
    for (origin, columns) in origins {
        let tables: BTreeSet<&str> = columns.iter().map(|(_, it)| &it.table[..]).collect();
        let first = &columns[0].1;
        let one = tables.first().copied().unwrap_or_default();
        let names = columns.iter().map(|(_, looked)| &looked.column[..]);
        let names = names.collect::<Vec<_>>().join(", ");
        let long = columns.iter().filter(|(_, looked)| looked.lost > 0.0);
        let mut filters: Vec<String> = long
            .map(|(_, looked)| {
                let name = &looked.column;
                format!("coalesce(strlen({name}::VARCHAR), 0) <= {LONGEST}")
            })
            .collect();
        let every = (first.rows / ROWS).ceil().max(1.0);
        if every > 1.0 {
            // Not each second one, or all could be even.
            filters.push(format!("hash({one}.rowid, 2) % {every} = 0"));
        }
        let filter = match filters.is_empty() {
            true => String::new(),
            false => format!(" WHERE {}", filters.join(" AND ")),
        };
        let from = Vec::from_iter(tables.iter().copied()).join(" POSITIONAL JOIN ");
        let rows_of = format!(
            "(SELECT {one}.{} AS nr, {one}.piece AS piece, {names} FROM {from}{filter})",
            first.number
        );
        let (rows_of, origin) = (Arc::from(rows_of), Arc::from(origin));
        let lost: f64 = columns.iter().map(|(_, looked)| looked.lost).sum();
        for (place, looked) in &columns {
            let size = Size {
                mean: table.columns[*place].width().min(LONGEST),
                most: looked.longest,
            };
            table.columns[*place].stat.sample = (lost <= MOST_LOST).then(|| {
                Arc::new(Sample {
                    rows_of: Arc::clone(&rows_of),
                    value: looked.column.clone(),
                    origin: Arc::clone(&origin),
                    rows: first.rows / every,
                    lost,
                    work: 0.0,
                    size,
                    made: 0.0,
                    below: 0.0,
                    longer: looked.longer,
                    loose: 1.0,
                    is_spread: looked.is_spread,
                    is_plain: true,
                })
            });
        }
    }
}

/// What came out of trying things for one query.
#[derive(Default)]
pub(super) struct Tried {
    spent: Cell<f64>,
    seen: RefCell<HashMap<String, Option<Arc<Seen>>>>,
    looks: RefCell<HashMap<String, Option<Look>>>,
}

impl Tried {
    /// Whether there is enough left for this.
    fn pay(&self, work: f64) -> bool {
        let spent = self.spent.get() + work;
        let is_enough = spent <= MOST_WORK;
        if is_enough {
            self.spent.set(spent);
        }
        is_enough
    }
}

/// How often filters are true for some rows.
pub(super) struct Hits {
    pub rows: f64,
    /// All of them together, and each by itself.
    pub all: f64,
    pub each: Vec<f64>,
    /// The rows that are left.
    pub kept: Sample,
}

impl Sample {
    /// The same value for the rows that a filter left.
    pub fn after(&self, left: &Self) -> Option<Self> {
        let is_short = left.rows_of.len() <= MOST_LETTERS;
        (is_short && self.made + left.below <= MOST_BYTES).then(|| Self {
            rows_of: Arc::clone(&left.rows_of),
            rows: left.rows,
            lost: left.lost,
            below: left.below,
            is_plain: false,
            ..self.clone()
        })
    }

    /// Only one in `times` of these rows is still there.
    pub fn loosely(&self, times: f64) -> Self {
        Self {
            loose: self.loose * times.max(1.0),
            is_plain: false,
            ..self.clone()
        }
    }
}

impl Words<'_> {
    /// What the values of a sample are like.
    pub fn seen(&self, sample: &Sample) -> Option<Arc<Seen>> {
        let duckdb = self.looked?;
        let name = format!("{} of {}", sample.value, sample.rows_of);
        if let Some(known) = self.tried.seen.borrow().get(&name) {
            return known.clone();
        }
        if !self.tried.pay(sample.rows * (EACH + sample.work)) {
            return None;
        }
        let from = format!(
            "(SELECT nr, piece, TRY({}) AS v FROM {})",
            sample.value, sample.rows_of
        );
        let find = || {
            let sql = format!("SELECT column_type FROM (DESCRIBE SELECT v FROM {from})");
            let kind: String = duckdb.query_row(&sql, [], |row| row.get(0)).ok()?;
            let column = Column {
                name: "v".to_owned(),
                kind,
                stat: Stat::default(),
            };
            ask(duckdb, &from, "v", &column).ok()
        };
        let found = find().map(Arc::new);
        let mut seen = self.tried.seen.borrow_mut();
        seen.insert(name, found.clone());
        found
    }

    /// The same as far as it is needed for an estimate. `rows` is how many there are in all.
    pub fn settled(&self, stat: &Stat, rows: f64) -> Stat {
        let Some(sample) = stat.sample.as_ref().filter(|sample| !sample.is_plain) else {
            return stat.clone();
        };
        let Some(seen) = self.seen(sample).filter(|seen| seen.rows >= 1.0) else {
            return stat.clone();
        };
        let filled = seen.filled / seen.rows;
        let found = distinct(
            rows * filled,
            seen.filled,
            seen.different,
            seen.piece,
            seen.pieces,
        );
        // A rule can know better that there are not more. One value more for each row that
        // was left out.
        let most = stat.distinct.unwrap_or(f64::INFINITY);
        let found = (found + sample.lost * rows).min(most).min(rows).max(1.0);
        Stat {
            distinct: Some(found),
            common: Some(((seen.common(found, rows) + sample.lost) * sample.loose).min(1.0)),
            // Those that follow from the ranges of the parts of a file say more.
            points: match &stat.points {
                Some(points) => Some(Arc::clone(points)),
                None => seen.points.as_deref().map(Arc::from),
            },
            empty: Some(1.0 - filled),
            sample: Some(Arc::new(Sample {
                is_spread: seen.is_spread(),
                ..Sample::clone(sample)
            })),
            ..stat.clone()
        }
    }

    /// `Stat::common` for several values together, if they can be tried.
    pub fn common_together(&self, side: &[&Stat], rows: f64) -> Option<f64> {
        let stat = Stat {
            sample: Some(Arc::new(together(side)?)),
            ..Stat::default()
        };
        self.settled(&stat, rows).common
    }

    /// How long and how random the texts are that come out, from a few of them.
    pub fn look_of(&self, sample: &Sample) -> Option<Look> {
        let duckdb = self.looked?;
        let every = (sample.rows / TEXTS).floor().max(1.0);
        let sql = format!(
            "SELECT avg(coalesce(strlen(v), 0))::DOUBLE,
                    to_json(list(left(v, {LETTERS})) FILTER (v IS NOT NULL))::VARCHAR
             FROM (SELECT ({})::VARCHAR AS v FROM {} WHERE hash(nr) % {every} = 0)",
            sample.value, sample.rows_of
        );
        if let Some(known) = self.tried.looks.borrow().get(&sql) {
            return *known;
        }
        // The rows themselves have to be found too.
        if !self
            .tried
            .pay(sample.rows * 20.0 + TEXTS * (EACH + sample.work))
        {
            return None;
        }
        let answer = duckdb.query_row(&sql, [], |row| {
            Ok((row.get::<_, Option<f64>>(0)?, row.get(1)?))
        });
        let look = answer.ok().and_then(|(bytes, texts): (_, Option<String>)| {
            let texts: Vec<String> = serde_json::from_str(&texts.unwrap_or("[]".into())).ok()?;
            let noise = letters::noise(texts.iter().map(|text| &text[..]));
            Some(Look {
                bytes: Some(bytes? * sample.longer),
                // Too short to look like anything.
                noise: noise.or(Some(0.0)),
                ..Look::default()
            })
        });
        self.tried.looks.borrow_mut().insert(sql, look);
        look
    }

    /// Tries filters on the rows of a sample. All of them have to be about the same rows.
    pub fn hits(&self, filters: &[Sample]) -> Option<Hits> {
        let duckdb = self.looked?;
        let first = filters.first()?;
        let work: f64 = filters.iter().map(|filter| filter.work + 10.0).sum();
        let below = made(filters)?;
        if !self.tried.pay(first.rows * (20.0 + 2.0 * work)) {
            return None;
        }
        let tests = filters
            .iter()
            .map(|filter| format!("coalesce(TRY({}), false)", filter.value));
        let tests: Vec<String> = tests.collect();
        let each = tests.iter().map(|test| format!("count(*) FILTER ({test})"));
        let all = tests.join(" AND ");
        let sql = format!(
            "SELECT [count(*), count(*) FILTER ({all}), {}]::VARCHAR FROM {}",
            Vec::from_iter(each).join(", "),
            first.rows_of
        );
        let answer: String = duckdb.query_row(&sql, [], |row| row.get(0)).ok()?;
        let counts: Vec<f64> = serde_json::from_str(&answer).ok()?;
        let (rows, hits) = (*counts.first()?, *counts.get(1)?);
        let kept = Sample {
            rows_of: Arc::from(format!("(SELECT * FROM {} WHERE {all})", first.rows_of)),
            rows: hits,
            lost: (first.lost * rows / hits.max(1.0)).min(1.0),
            below,
            is_plain: false,
            ..first.clone()
        };
        (rows > 0.0).then(|| Hits {
            rows,
            all: hits,
            each: counts[2..].to_vec(),
            kept,
        })
    }

    /// Which part of all pairs have the same value, by counting how often the rows that were
    /// looked at meet, and which part it is at most. A row does not count if it meets itself,
    /// because that is rare among all rows.
    pub fn meet(&self, one: &[&Stat], other: &[&Stat], is_with_empty: bool) -> Option<Met> {
        let duckdb = self.looked?;
        let (left, right) = (together(one)?, together(other)?);
        let work = left.rows * (EACH + left.work) + right.rows * (EACH + right.work);
        if !self.tried.pay(work) {
            return None;
        }
        // A pair with something empty in it is no match.
        let filled = |side: &str, count: usize| match (count, is_with_empty) {
            (_, true) => String::new(),
            (1, false) => format!(" WHERE {side}.v IS NOT NULL"),
            (count, false) => {
                let parts = (1..=count).map(|part| format!("{side}.v[{part}] IS NOT NULL"));
                format!(" WHERE {}", Vec::from_iter(parts).join(" AND "))
            }
        };
        let itself = match left.origin == right.origin {
            true => format!(
                "(SELECT count(*) FROM one JOIN other ON one.nr = other.nr
                  AND one.v IS NOT DISTINCT FROM other.v{})",
                filled("one", one.len())
            ),
            false => "0".to_owned(),
        };
        let sql = format!(
            "WITH one AS MATERIALIZED (SELECT nr, {} AS v FROM {}),
                  other AS MATERIALIZED (SELECT nr, {} AS v FROM {}),
                  a AS (SELECT v, count(*)::DOUBLE AS n FROM one{} GROUP BY v),
                  b AS (SELECT v, count(*)::DOUBLE AS n FROM other{} GROUP BY v)
             SELECT (SELECT coalesce(sum(a.n * b.n), 0) FROM a JOIN b
                     ON a.v IS NOT DISTINCT FROM b.v)::DOUBLE - {itself},
                    (SELECT count(*) FROM one)::DOUBLE * (SELECT count(*) FROM other)",
            left.value,
            left.rows_of,
            right.value,
            right.rows_of,
            filled("one", one.len()),
            filled("other", other.len()),
        );
        let answer = duckdb.query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?)));
        let (met, all): (f64, f64) = answer.ok()?;
        if all < 1.0 {
            return None;
        }
        Some(Met {
            part: (met >= ENOUGH).then_some(met / all),
            most: ((3.0 * (met + ENOUGH / 3.0) / all + left.lost + right.lost)
                * left.loose
                * right.loose)
                .min(1.0),
            is_spread: left.is_spread || right.is_spread,
        })
    }
}

/// How many bytes are made for one row at most, with several values of the same rows. `None`
/// if that is too much to try it.
fn made<'a>(all: impl IntoIterator<Item = &'a Sample>) -> Option<f64> {
    let (mut made, mut below) = (0.0, 0.0);
    for one in all {
        made += one.made;
        below = f64::max(below, one.below);
    }
    (made + below <= MOST_BYTES).then_some(made + below)
}

/// Several values of the same rows as one.
fn together(side: &[&Stat]) -> Option<Sample> {
    let all = side.iter().map(|stat| stat.sample.as_ref());
    let all: Vec<&Arc<Sample>> = all.collect::<Option<_>>()?;
    let first = all.first()?;
    let is_same = all.iter().all(|it| it.rows_of == first.rows_of);
    let values = all.iter().map(|it| format!("TRY({})", it.value));
    let value = match all.len() {
        1 => format!("TRY({})", first.value),
        _ => format!("row({})", Vec::from_iter(values).join(", ")),
    };
    let below = first.below;
    let made = made(all.iter().map(|it| &***it))? - below;
    is_same.then(|| Sample {
        value,
        size: size::together(all.iter().map(|it| it.size)),
        made,
        work: all.iter().map(|it| it.work).sum(),
        is_spread: all.iter().all(|it| it.is_spread),
        is_plain: all.len() == 1 && first.is_plain,
        ..Sample::clone(first)
    })
}

/// How often two sides of a join meet.
pub(super) struct Met {
    /// `None` if there were too few to tell.
    pub part: Option<f64>,
    pub most: f64,
    /// Whether the values of one side at least are all over it. Otherwise this says little.
    pub is_spread: bool,
}

/// The rows of a sample once for each different combination of these values, as after a
/// `GROUP BY`.
pub(super) fn grouped(keys: &[Stat]) -> Vec<Option<Arc<Sample>>> {
    let samples: Option<Vec<&Arc<Sample>>> = keys.iter().map(|key| key.sample.as_ref()).collect();
    let nothing = || vec![None; keys.len()];
    let Some(samples) = samples else {
        return nothing();
    };
    let Some(first) = samples.first() else {
        return nothing();
    };
    let is_long = samples.iter().map(|it| it.value.len()).sum::<usize>() > MOST_LETTERS;
    if is_long || samples.iter().any(|it| it.rows_of != first.rows_of) {
        return nothing();
    }
    let values = samples.iter().enumerate();
    let values = values.map(|(place, it)| format!("TRY({}) AS g{place}", it.value));
    let names = (0..samples.len()).map(|place| format!("g{place}"));
    let rows_of: Arc<str> = Arc::from(format!(
        "(SELECT min(nr) AS nr, 0 AS piece, {names} FROM (SELECT nr, {} FROM {}) GROUP BY {names})",
        Vec::from_iter(values).join(", "),
        first.rows_of,
        names = Vec::from_iter(names).join(", "),
    ));
    if rows_of.len() > MOST_LETTERS {
        return nothing();
    }
    let Some(below) = made(samples.iter().map(|it| &***it)) else {
        return nothing();
    };
    let work: f64 = samples.iter().map(|it| it.work).sum();
    let samples = samples.iter().enumerate();
    let samples = samples.map(|(place, it)| {
        Some(Arc::new(Sample {
            rows_of: Arc::clone(&rows_of),
            value: format!("g{place}"),
            work: work + EACH,
            made: 0.0,
            below,
            is_spread: true,
            is_plain: false,
            ..Sample::clone(it)
        }))
    });
    samples.collect()
}

/// The rows of several tables one after the other, as many of each as there are in all.
/// `sides` has the number of rows and the columns of each.
pub(super) fn united(sides: &[(f64, &[Field])]) -> Vec<Option<Arc<Sample>>> {
    let count = sides.iter().map(|(_, fields)| fields.len()).min();
    let count = count.unwrap_or(0);
    let nothing = || vec![None; count];
    let sample = |fields: &[Field], place: usize| fields[place].stat.sample.clone();
    let has_all = |place: &usize| sides.iter().all(|(_, it)| sample(it, *place).is_some());
    let places: Vec<usize> = (0..count).filter(has_all).collect();
    let mut firsts = Vec::new();
    for (rows, fields) in sides {
        let mut samples = places.iter().filter_map(|place| sample(fields, *place));
        let Some(first) = samples.next() else {
            return nothing();
        };
        if samples.any(|it| it.rows_of != first.rows_of) || *rows < 1.0 {
            return nothing();
        }
        firsts.push((rows, first));
    }
    let share = |(rows, sample): &(&f64, Arc<Sample>)| sample.rows / **rows;
    let least = firsts.iter().map(share).fold(f64::INFINITY, f64::min);
    let mut parts = Vec::new();
    let mut rows = 0.0;
    let mut below: f64 = 0.0;
    for (number, ((_, fields), first)) in sides.iter().zip(&firsts).enumerate() {
        let all: Vec<_> = places.iter().filter_map(|it| sample(fields, *it)).collect();
        let Some(made) = made(all.iter().map(|it| &**it)) else {
            return nothing();
        };
        below = below.max(made);
        let every = (share(first) / least).round().max(1.0);
        rows += first.1.rows / every;
        let values = places.iter().filter_map(|place| {
            let sample = sample(fields, *place)?;
            Some(format!("TRY({}) AS u{place}", sample.value))
        });
        parts.push(format!(
            "SELECT nr * {} + {number} AS nr, piece::VARCHAR || ' {number}' AS piece, {}
             FROM {} WHERE hash(nr) % {every} = 0",
            sides.len(),
            Vec::from_iter(values).join(", "),
            first.1.rows_of,
        ));
    }
    let rows_of: Arc<str> = Arc::from(format!("({})", parts.join(" UNION ALL ")));
    if rows_of.len() > MOST_LETTERS || !least.is_normal() {
        return nothing();
    }
    let most = |of: &dyn Fn(&Sample) -> f64| {
        let all = firsts.iter().map(|(_, sample)| of(sample));
        all.fold(0.0, f64::max)
    };
    let one = Sample {
        value: String::new(),
        origin: Arc::clone(&rows_of),
        rows_of,
        rows,
        lost: most(&|it| it.lost),
        work: most(&|it| it.work) + EACH,
        size: Size::NOTHING,
        made: 0.0,
        below,
        longer: most(&|it| it.longer),
        loose: most(&|it| it.loose),
        is_spread: firsts.iter().all(|(_, it)| it.is_spread),
        is_plain: false,
    };
    let all = (0..count).map(|place| {
        let is_there = places.contains(&place);
        is_there.then(|| {
            Arc::new(Sample {
                value: format!("u{place}"),
                size: size::either(
                    sides
                        .iter()
                        .filter_map(|(_, it)| Some(sample(it, place)?.size)),
                ),
                ..one.clone()
            })
        })
    });
    all.collect()
}

/// They are quick, and always give the same for the same.
const FUNCTIONS: &[&str] = &[
    // Numbers.
    "abs",
    "ceil",
    "ceiling",
    "floor",
    "round",
    "trunc",
    "sqrt",
    "cbrt",
    "ln",
    "log",
    "log2",
    "log10",
    "exp",
    "pow",
    "power",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "cot",
    "degrees",
    "radians",
    "sign",
    "signbit",
    "even",
    "mod",
    "fmod",
    "fdiv",
    "divide",
    "multiply",
    "subtract",
    "add",
    "greatest",
    "least",
    "isnan",
    "isinf",
    "isfinite",
    "xor",
    "bit_count",
    "hash",
    "gcd",
    "lcm",
    "pi",
    // Dates.
    "date_part",
    "datepart",
    "date_trunc",
    "datetrunc",
    "year",
    "month",
    "day",
    "decade",
    "century",
    "millennium",
    "quarter",
    "week",
    "weekofyear",
    "yearweek",
    "dayofweek",
    "isodow",
    "weekday",
    "dayofmonth",
    "dayofyear",
    "dayname",
    "monthname",
    "hour",
    "minute",
    "second",
    "millisecond",
    "microsecond",
    "nanosecond",
    "epoch",
    "epoch_ms",
    "epoch_us",
    "epoch_ns",
    "era",
    "isoyear",
    "last_day",
    "date_diff",
    "datediff",
    "date_sub",
    "datesub",
    "date_add",
    "time_bucket",
    "strftime",
    "strptime",
    "try_strptime",
    "make_date",
    "make_timestamp",
    "to_timestamp",
    "to_years",
    "to_months",
    "to_weeks",
    "to_days",
    "to_hours",
    "to_minutes",
    "to_seconds",
    "to_milliseconds",
    "to_microseconds",
    // Texts.
    "lower",
    "upper",
    "lcase",
    "ucase",
    "trim",
    "ltrim",
    "rtrim",
    "length",
    "len",
    "strlen",
    "char_length",
    "character_length",
    "contains",
    "prefix",
    "suffix",
    "starts_with",
    "ends_with",
    "left",
    "right",
    "substr",
    "substring",
    "array_extract",
    "array_slice",
    "split_part",
    "translate",
    "reverse",
    "strip_accents",
    "concat",
    "concat_ws",
    "nullif",
    "ifnull",
    "coalesce",
    "if",
    "md5",
    "sha1",
    "sha256",
    "ascii",
    "unicode",
    "ord",
    "chr",
    "instr",
    "strpos",
    "position",
    "json_extract",
    "json_extract_string",
    "json_value",
    "json_type",
    "json_valid",
    "json_array_length",
    "hex",
    "to_hex",
    "row",
    "struct_pack",
    "struct_extract",
    "list_value",
    "to_json",
    "json_array",
    "string_split",
    "str_split",
    "split",
    "string_to_array",
    "array_length",
    "bit_length",
    "octet_length",
    "encode",
    "url_encode",
    "list_sum",
    "list_min",
    "list_max",
    "list_contains",
];
/// These get a pattern, which has to be a short text in the query.
const WITH_PATTERN: &[&str] = &["regexp_matches", "regexp_full_match", "regexp_extract"];
/// They can make a text many times as long, so one of them is enough, with a short text.
const LONGER: &[&str] = &["replace", "regexp_replace"];
const SIGNS: &[&str] = &[
    "+", "-", "*", "/", "//", "%", "**", "^", "&", "|", "<<", ">>", "||", "->", "->>", "~~", "!~~",
    "~~*", "!~~*", "^@",
];
const KINDS: &[&str] = &[
    "VARCHAR",
    "BOOLEAN",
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
    "DATE",
    "TIME",
    "TIMESTAMP",
    "TIMESTAMP_S",
    "TIMESTAMP_MS",
    "TIMESTAMP_NS",
    "INTERVAL",
    "JSON",
];

/// Writes an expression again that is safe to try. `None` if anything in it is not known to
/// be quick and harmless.
pub(super) fn write(words: &Words<'_>, fields: &[Field], tree: &Value) -> Option<Sample> {
    let mut writer = Writer {
        words: Some(words),
        fields,
        found: None,
        letters: 0,
        work: 0.0,
        made: 0.0,
        is_longer: false,
    };
    let (value, size) = writer.write(tree, 0)?;
    let found = writer.found?;
    (writer.made + found.below <= MOST_BYTES).then_some(Sample {
        value,
        work: writer.work,
        size,
        made: writer.made,
        is_plain: false,
        ..found
    })
}

/// The same for something that uses no column.
pub(super) fn constant(tree: &Value) -> Option<String> {
    let mut writer = Writer {
        words: None,
        fields: &[],
        found: None,
        letters: 0,
        work: 0.0,
        made: 0.0,
        is_longer: false,
    };
    Some(writer.write(tree, 0)?.0)
}

struct Writer<'a> {
    words: Option<&'a Words<'a>>,
    fields: &'a [Field],
    /// The rows of the columns so far. All have to be the same.
    found: Option<Sample>,
    letters: usize,
    /// What it takes for one row so far, and how many bytes are made for it at most.
    work: f64,
    made: f64,
    is_longer: bool,
}

/// An expression, and how long its values are.
type Written = (String, Size);

impl Writer<'_> {
    fn all<'t>(
        &mut self,
        trees: impl IntoIterator<Item = &'t Value>,
        depth: usize,
    ) -> Option<(Vec<String>, Vec<Size>)> {
        let trees = trees.into_iter();
        trees.map(|tree| self.write(tree, depth + 1)).collect()
    }

    fn write(&mut self, tree: &Value, depth: usize) -> Option<Written> {
        if depth > 100 {
            return None;
        }
        let (written, size) = self.one(tree, depth)?;
        // Each part counts again in what it is a part of, which only makes this stricter.
        self.letters += written.len();
        (self.letters <= 10 * MOST_LETTERS && written.len() <= MOST_LETTERS)
            .then_some((written, size))
    }

    /// A value that is made anew for each row.
    fn make(&mut self, work: f64, size: Size) -> Option<Size> {
        self.work += work + size.mean;
        self.made += size.most;
        (self.made <= MOST_BYTES).then_some(size)
    }

    fn column(&mut self, place: usize) -> Option<Written> {
        let sample = self.fields[place].stat.sample.as_ref()?;
        self.work += sample.work;
        self.made += sample.made;
        let found = match self.found.take() {
            None => Sample::clone(sample),
            Some(found) if found.rows_of == sample.rows_of => Sample {
                loose: found.loose.max(sample.loose),
                longer: found.longer.max(sample.longer),
                is_spread: found.is_spread && sample.is_spread,
                ..found
            },
            Some(_) => return None,
        };
        self.found = Some(found);
        Some((format!("({})", sample.value), sample.size))
    }

    fn one(&mut self, tree: &Value, depth: usize) -> Option<Written> {
        let kind = tree["type"].as_str()?;
        match tree["class"].as_str()? {
            "COLUMN_REF" => match column_exactly(self.fields, tree) {
                Some(place) => self.column(place),
                None => {
                    let named = self.words?.stands_for(tree)?;
                    self.write(&named, depth + 1)
                }
            },
            "CONSTANT" => {
                let text = tree["literal"]["text"].as_str();
                let size = Size::of(text.map_or(0, str::len)).or(Size::SMALL);
                let written = match tree["literal"]["kind"].as_str()? {
                    "STRING" => Some(quote(text?)),
                    "NULL_LITERAL" | "NULL" => Some("NULL".to_owned()),
                    "BOOLEAN" => Some((text? == "true").to_string()),
                    _ => {
                        let text = text?;
                        let is_plain = |byte: u8| byte.is_ascii_digit() || b"+-.eE".contains(&byte);
                        let is_number = text.parse::<f64>().is_ok() && text.bytes().all(is_plain);
                        is_number.then(|| format!("({text})"))
                    }
                }?;
                Some((written, size))
            }
            "CAST" => {
                let to = &tree["type_expr"];
                let name = to["type_name"].as_str()?;
                let more: Vec<u32> = to["children"]
                    .as_array()?
                    .iter()
                    .map(|one| one["literal"]["text"].as_str()?.parse().ok())
                    .collect::<Option<_>>()?;
                let to = match (name, &more[..]) {
                    ("DECIMAL", [all, after]) => format!("DECIMAL({all}, {after})"),
                    (name, []) if KINDS.contains(&name) => name.to_owned(),
                    _ => return None,
                };
                let (inner, size) = self.write(&tree["child"], depth + 1)?;
                let size = match &to[..] {
                    "VARCHAR" | "JSON" => size.or(Size::SMALL),
                    _ => Size::SMALL,
                };
                let size = self.make(45.0, size)?;
                Some((format!("CAST({inner} AS {to})"), size))
            }
            "COMPARISON" => {
                let sign = match kind {
                    "COMPARE_EQUAL" => "=",
                    "COMPARE_NOTEQUAL" => "<>",
                    "COMPARE_LESSTHAN" => "<",
                    "COMPARE_GREATERTHAN" => ">",
                    "COMPARE_LESSTHANOREQUALTO" => "<=",
                    "COMPARE_GREATERTHANOREQUALTO" => ">=",
                    "COMPARE_DISTINCT_FROM" => "IS DISTINCT FROM",
                    "COMPARE_NOT_DISTINCT_FROM" => "IS NOT DISTINCT FROM",
                    _ => return None,
                };
                let (sides, _) = self.all([&tree["left"], &tree["right"]], depth)?;
                Some((format!("({} {sign} {})", sides[0], sides[1]), Size::SMALL))
            }
            "BETWEEN" => {
                let (all, _) = self.all([&tree["input"], &tree["lower"], &tree["upper"]], depth)?;
                let written = format!("({} BETWEEN {} AND {})", all[0], all[1], all[2]);
                Some((written, Size::SMALL))
            }
            "CONJUNCTION" => {
                let sign = match kind {
                    "CONJUNCTION_AND" => " AND ",
                    "CONJUNCTION_OR" => " OR ",
                    _ => return None,
                };
                let (sides, _) = self.all(children(tree), depth)?;
                Some((format!("({})", sides.join(sign)), Size::SMALL))
            }
            "CASE" => {
                let mut text = "CASE".to_owned();
                let mut size = Size::SMALL;
                for check in tree["case_checks"].as_array()? {
                    let (both, sizes) =
                        self.all([&check["when_expr"], &check["then_expr"]], depth)?;
                    size = size.or(sizes[1]);
                    text += &format!(" WHEN {} THEN {}", both[0], both[1]);
                }
                let (last, other) = self.write(&tree["else_expr"], depth + 1)?;
                Some((format!("({text} ELSE {last} END)"), size.or(other)))
            }
            "OPERATOR" => {
                let (given, sizes) = self.all(children(tree), depth)?;
                let size = match kind {
                    "ARRAY_CONSTRUCTOR" => {
                        let size = size::made("list_value", &[], &sizes)?;
                        self.make(0.0, size)?
                    }
                    _ => size::either(sizes),
                };
                let all = || given.join(", ");
                let first = given.first()?;
                let written = match kind {
                    "OPERATOR_COALESCE" => format!("coalesce({})", all()),
                    "OPERATOR_TRY" => format!("TRY({first})"),
                    "OPERATOR_NOT" => format!("(NOT {first})"),
                    "OPERATOR_IS_NULL" => format!("({first} IS NULL)"),
                    "OPERATOR_IS_NOT_NULL" => format!("({first} IS NOT NULL)"),
                    "ARRAY_EXTRACT" => format!("array_extract({})", all()),
                    "ARRAY_SLICE" => format!("array_slice({})", all()),
                    "ARRAY_CONSTRUCTOR" => format!("list_value({})", all()),
                    "COMPARE_IN" | "COMPARE_NOT_IN" => {
                        let not = if kind == "COMPARE_IN" { "" } else { "NOT " };
                        format!("({first} {not}IN ({}))", given.get(1..)?.join(", "))
                    }
                    _ => return None,
                };
                Some((written, size))
            }
            "FUNCTION" => self.function(tree, depth),
            _ => None,
        }
    }

    fn function(&mut self, tree: &Value, depth: usize) -> Option<Written> {
        let name = tree["function_name"].as_str()?.to_lowercase();
        let name = &name[..];
        let given = arguments(tree);
        let is_short = |place: usize| {
            let text = given.get(place).and_then(|one| text(one));
            text.is_some_and(|text| text.len() <= SHORT)
        };
        if LONGER.contains(&name) {
            if self.is_longer || !is_short(1) || !is_short(2) {
                return None;
            }
            self.is_longer = true;
        }
        if WITH_PATTERN.contains(&name) && !is_short(1) {
            return None;
        }
        // Whoever has names for the arguments means more than their values.
        let has_names = tree["arguments"].as_array()?.iter().any(|one| {
            let name = one["name"].as_str().unwrap_or_default();
            !name.is_empty()
        });
        if has_names && name != "struct_pack" {
            return None;
        }
        let (written, sizes) = self.all(given.iter().copied(), depth)?;
        let work = cost::once(name, size::either(sizes.iter().copied()).mean);
        let size = size::made(name, &given, &sizes)?;
        let size = self.make(work, size)?;
        let written = match &written[..] {
            [one, other] if SIGNS.contains(&name) => Some(format!("({one} {name} {other})")),
            [one] if name == "-" => Some(format!("(- {one})")),
            all if name == "struct_pack" => Some(format!("row({})", all.join(", "))),
            all if [FUNCTIONS, WITH_PATTERN, LONGER]
                .iter()
                .any(|list| list.contains(&name)) =>
            {
                Some(format!("\"{name}\"({})", all.join(", ")))
            }
            _ => None,
        }?;
        Some((written, size))
    }
}
