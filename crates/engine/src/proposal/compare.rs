//! Finds what is different between two results of the same step.
//!
//! The order of rows does not count, and neither do the last digits of a number with a
//! fraction: sums get other ones in every run. If only those are different, that is said.
//! Everything else counts, whatever DuckDB takes for equal: a column can say itself that
//! case and accents do not count.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::approval::visible;
use crate::command::Type;
use crate::export;
use crate::files::Tree;
use crate::limits::Limits;
use crate::run::{Engine, Failure, Format, Job, JobInput, read_value};
use crate::store::{Draft, SavedResult, Store};

/// How many rows are shown.
const EXAMPLES: usize = 5;
/// How many columns are shown next to the key.
const MOST_COLUMNS: usize = 3;
/// The most of one value to show, in characters.
const LONGEST: usize = 60;
/// Columns that could name a row are tried alone, and then the first of these in pairs.
const IN_PAIRS: usize = 5;
/// The most of one value to look at, to find where two are different.
const LONGEST_READ: usize = 1000;
/// How much of what is the same comes before that, in characters.
const LEAD: usize = 20;
/// How far two numbers may be apart, as a part of themselves, if one of them has a
/// fraction. Two whole numbers have to be the same.
const CLOSE: f64 = 1e-12;
/// The same for a `FLOAT`, which has only about 7 digits.
const CLOSE_FLOAT: f64 = 1e-6;
/// With fewer digits, nobody worked out a single value from fractions. It can be the number
/// of a version.
const LAST_DIGITS: usize = 15;

/// What a comparison found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Compared {
    /// The number of rows, if it is a table.
    Same(Option<u64>),
    /// The same too, but not in every way.
    Nearly(Nearly),
    Table(Table),
    /// Files in a folder. The hidden ones are not counted, so `hidden` is the first of
    /// those that is not the same.
    Files {
        counts: Counts,
        hidden: Option<String>,
    },
    /// Two values or answers, ready to be shown.
    Values(String, String),
    /// A file with something else in it.
    Other,
    /// Another kind of result, so there is nothing to compare.
    OtherKind,
}

/// What is different between two results that are the same otherwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nearly {
    /// How many, if it is a table.
    pub rows: Option<u64>,
    /// The last digits of some numbers.
    pub last_digits: bool,
    /// The file with the rows is written in another way, such as in another order.
    pub written: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub before: u64,
    pub now: u64,
    /// The same in both.
    pub same: u64,
    /// In both, but with another value. Always 0 if nothing says which belong together.
    pub changed: u64,
}

impl Counts {
    /// Only in the one from before.
    pub fn gone(&self) -> u64 {
        self.before.saturating_sub(self.same + self.changed)
    }

    pub fn added(&self) -> u64 {
        self.now.saturating_sub(self.same + self.changed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    pub rows: Counts,
    /// Whether some rows only count as the same because their numbers are so close.
    pub last_digits: bool,
    /// Only in one of them. The others are compared.
    pub columns_gone: Vec<String>,
    pub columns_new: Vec<String>,
    /// With another type: its name, and the type before and now.
    pub types: Vec<(String, String, String)>,
    /// Whether the columns of both are in another order.
    pub is_moved: bool,
    /// The columns that name a row, so that it can be found again in the other table.
    pub key: Vec<String>,
    /// The other columns in `examples`: those with the most differences.
    pub columns: Vec<String>,
    /// For each of `key` and then `columns`, whether it has numbers.
    pub are_numbers: Vec<bool>,
    pub examples: Vec<Example>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Example {
    /// The values of `key`, ready to be shown.
    pub key: Vec<Option<String>>,
    /// Those of `columns`, unless only the other table has the row.
    pub before: Option<Vec<Option<String>>>,
    pub now: Option<Vec<Option<String>>>,
}

/// What a comparison needs.
pub struct Comparing<'a> {
    pub store: &'a Store,
    pub engine: &'a dyn Engine,
    pub limits: Limits,
    pub stop: &'a AtomicBool,
}

/// A column that both tables have.
#[derive(Clone)]
struct Column {
    name: String,
    before: String,
    now: String,
}

impl Comparing<'_> {
    /// What comes out can go to a terminal.
    pub fn compare(&self, before: &SavedResult, now: &SavedResult) -> Result<Compared, Failure> {
        let is_table = before.kind.is_table() && now.kind.is_table();
        if !is_table && before.kind != now.kind {
            return Ok(Compared::OtherKind);
        }
        if !is_table && before.hash == now.hash {
            return Ok(Compared::Same(None));
        }
        if !is_table {
            return match (&now.kind, &before.files, &now.files) {
                (Type::Value | Type::Choice, ..) => {
                    let read = |result: &SavedResult| read_value(&result.path);
                    Ok(values(&read(before)?, &read(now)?))
                }
                (_, Some(before), Some(now)) => Ok(files(before, now)),
                _ => Ok(Compared::Other),
            };
        }
        let draft = self.store.draft().map_err(problem)?;
        let tables = Tables {
            draft: &draft,
            inputs: [("before", before), ("now", now)]
                .into_iter()
                .map(|(name, result)| {
                    let source = export::source(result).map_err(problem)?;
                    let name = name.to_owned();
                    Ok(JobInput { name, source })
                })
                .collect::<Result<_, Failure>>()?,
            of: self,
        };
        if before.hash == now.hash || before.identity == now.identity {
            let (rows,): (u64,) = tables.ask("[count(*)]", "now", 0)?;
            return Ok(Compared::Same(Some(rows)));
        }
        let is_csv = |result: &SavedResult| result.kind == Type::File("csv".to_owned());
        let has_csv = is_csv(before) || is_csv(now);
        Ok(match tables.compare()? {
            Compared::Same(rows) if has_csv => Compared::Nearly(Nearly {
                rows,
                written: true,
                ..Nearly::default()
            }),
            Compared::Table(table) => Compared::Table(shown(table)),
            other => other,
        })
    }
}

fn files(before: &Tree, now: &Tree) -> Compared {
    let known: BTreeMap<&str, &str> = before.visible_files().collect();
    let files: BTreeMap<&str, &str> = now.visible_files().collect();
    let mut counts = Counts {
        before: known.len() as u64,
        now: files.len() as u64,
        ..Counts::default()
    };
    for (name, now) in &files {
        match known.get(name) {
            Some(before) if before == now => counts.same += 1,
            Some(_) => counts.changed += 1,
            None => {}
        }
    }
    let all = |tree: &Tree| tree.0.iter().cloned().collect::<BTreeSet<_>>();
    let (before, now) = (all(before), all(now));
    let is_hidden = |name: &str| !known.contains_key(name) && !files.contains_key(name);
    let mut hidden = before.symmetric_difference(&now).map(|(name, _)| name);
    let hidden = hidden.find(|name| is_hidden(name));
    Compared::Files {
        counts,
        hidden: hidden.map(|name| short(name)),
    }
}

fn values(before: &str, now: &str) -> Compared {
    if before == now {
        return Compared::Same(None);
    }
    // Only with a point, because 007 is not 7.
    let number = |text: &str| {
        let is_one = text.contains('.') && !text.starts_with("00");
        text.parse::<f64>().ok().filter(|_| is_one)
    };
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).count();
    let is_long = digits(before).max(digits(now)) >= LAST_DIGITS;
    let is_near = number(before).zip(number(now));
    // Two whole ones with other digits are never the same, also if a DOUBLE has no place
    // for these digits.
    if is_long && is_near.is_some_and(|(b, n)| b != n && are_close(b, n, CLOSE)) {
        return Compared::Nearly(Nearly {
            last_digits: true,
            ..Nearly::default()
        });
    }
    let mut both = (Some(before.to_owned()), Some(now.to_owned()));
    show_pair(&mut both.0, &mut both.1, false);
    Compared::Values(both.0.unwrap_or_default(), both.1.unwrap_or_default())
}

/// As `Column::differs` in SQL.
fn are_close(before: f64, now: f64, width: f64) -> bool {
    let is_whole = |number: f64| number == number.trunc();
    before == now
        || before.is_finite()
            && now.is_finite()
            && !(is_whole(before) && is_whole(now))
            && (before - now).abs() <= width * before.abs().max(now.abs())
}

fn problem(error: std::io::Error) -> Failure {
    Failure::new(format!("could not use the saved results: {error}"))
}

struct Tables<'a> {
    draft: &'a Draft,
    inputs: Vec<JobInput>,
    of: &'a Comparing<'a>,
}

impl Tables<'_> {
    /// The one row that this gives, as JSON.
    fn ask<T: DeserializeOwned>(
        &self,
        what: &str,
        from: &str,
        number: usize,
    ) -> Result<T, Failure> {
        let job = Job {
            step: None,
            sql: format!("SELECT to_json({what})::VARCHAR AS found FROM {from}"),
            inputs: self.inputs.clone(),
            steps: Vec::new(),
            output: self.draft.file(&format!("compared-{number}.csv")),
            format: Format::Csv,
            limits: self.of.limits,
            spill: self.draft.file(&format!("spill-{number}")),
            sharing: 1,
        };
        self.of.engine.run(&job, self.of.stop)?;
        let text = std::fs::read_to_string(&job.output).map_err(problem)?;
        let (_, text) = text.split_once('\n').unwrap_or_default();
        let text = text.trim_end_matches(['\r', '\n']);
        let inside = text
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'));
        let text = inside.map_or_else(|| text.to_owned(), |text| text.replace("\"\"", "\""));
        serde_json::from_str(&text)
            .map_err(|error| Failure::new(format!("could not read the comparison: {error}")))
    }

    fn compare(&self) -> Result<Compared, Failure> {
        let of = |table: &str| {
            format!("(SELECT list([column_name, column_type]) FROM (DESCRIBE {table}))")
        };
        let what = format!("[{}, {}]", of("before"), of("now"));
        type Columns = Vec<(String, String)>;
        let (before, now): (Columns, Columns) = self.ask(&what, "(SELECT 1)", 0)?;
        let find = |columns: &[(String, String)], name: &str| {
            let found = columns.iter().find(|column| column.0 == name);
            found.map(|column| column.1.clone())
        };
        let only_in = |one: &[(String, String)], other: &[(String, String)]| {
            let names = one.iter().map(|column| &column.0);
            let names = names.filter(|name| find(other, name).is_none());
            names.cloned().collect::<Vec<_>>()
        };
        let both = now.iter().filter_map(|(name, kind)| {
            Some(Column {
                name: name.clone(),
                before: find(&before, name)?,
                now: kind.clone(),
            })
        });
        let both: Vec<Column> = both.collect();
        let types = both.iter().filter(|column| column.before != column.now);
        let types = types.map(|it| (it.name.clone(), it.before.clone(), it.now.clone()));
        let mut table = Table {
            rows: Counts::default(),
            last_digits: false,
            columns_gone: only_in(&before, &now),
            columns_new: only_in(&now, &before),
            types: types.collect(),
            is_moved: {
                let there = before.iter().map(|column| &column.0);
                let there = there.filter(|name| find(&now, name).is_some());
                !there.eq(both.iter().map(|column| &column.name))
            },
            key: Vec::new(),
            columns: Vec::new(),
            are_numbers: Vec::new(),
            examples: Vec::new(),
        };
        let what = "[(SELECT count(*) FROM before), (SELECT count(*) FROM now)]";
        (table.rows.before, table.rows.now) = self.ask(what, "(SELECT 1)", 1)?;
        if both.is_empty() {
            return Ok(Compared::Table(table));
        }
        match self.key(&both, table.rows)? {
            Some(key) => self.by_key(&mut table, &key, &both)?,
            None => self.as_a_whole(&mut table, &both)?,
        }
        let is_alike = table.columns_gone.is_empty()
            && table.columns_new.is_empty()
            && table.types.is_empty()
            && !table.is_moved;
        let rows = table.rows;
        Ok(match is_alike && rows.same == rows.before.max(rows.now) {
            true if table.last_digits => Compared::Nearly(Nearly {
                rows: Some(rows.now),
                last_digits: true,
                ..Nearly::default()
            }),
            true => Compared::Same(Some(rows.now)),
            false => Compared::Table(table),
        })
    }

    /// The columns that name each row once, in both tables. Of several, those by which
    /// the most rows are found again.
    fn key(&self, columns: &[Column], rows: Counts) -> Result<Option<Vec<Column>>, Failure> {
        let names = columns.iter().filter(|column| column.can_name());
        let names: Vec<&Column> = names.collect();
        let mut tries: Vec<Vec<&Column>> = names.iter().map(|column| vec![*column]).collect();
        let first = &names[..names.len().min(IN_PAIRS)];
        for (at, one) in first.iter().enumerate() {
            tries.extend(first[at + 1..].iter().map(|other| vec![*one, *other]));
        }
        if names.len() > 2 {
            tries.push(names.clone());
        }
        if tries.is_empty() || rows.before == 0 || rows.now == 0 {
            return Ok(None);
        }
        // Quick and not exact, so that only a few have to be counted.
        let about = |table: &str| {
            let counts = tries.iter().map(|columns| {
                let columns: Vec<String> = columns.iter().map(|column| column.exact("")).collect();
                format!("approx_count_distinct(hash({}))", columns.join(", "))
            });
            let counts: Vec<String> = counts.collect();
            format!("(SELECT [{}] FROM {table})", counts.join(", "))
        };
        let what = format!("[{}, {}]", about("before"), about("now"));
        let (before, now): (Vec<u64>, Vec<u64>) = self.ask(&what, "(SELECT 1)", 2)?;
        let is_near = |count: u64, rows: u64| count as f64 > rows as f64 * 0.8;
        let likely = tries.iter().zip(before.into_iter().zip(now));
        let likely = likely
            .filter(|(_, (before, now))| is_near(*before, rows.before) && is_near(*now, rows.now));
        let likely: Vec<&Vec<&Column>> = likely.map(|(columns, _)| columns).take(6).collect();
        let mut best = None;
        for (at, columns) in likely.into_iter().enumerate() {
            let list = columns.iter().map(|it| it.exact(""));
            let list = list.collect::<Vec<_>>().join(", ");
            let is_once = |table: &str| {
                let some = columns.iter().map(|it| format!("{} IS NULL", it.quoted()));
                let some = some.collect::<Vec<_>>().join(" OR ");
                format!(
                    "(NOT EXISTS (FROM {table} WHERE {some}) AND NOT EXISTS (SELECT 1 FROM {table} GROUP BY {list} HAVING count(*) > 1))"
                )
            };
            let same = columns.iter().map(|it| it.is_equal());
            let same = same.collect::<Vec<_>>().join(" AND ");
            let what = format!(
                "[CASE WHEN {} AND {} THEN (SELECT count(*) FROM before b JOIN now n ON {same}) ELSE -1 END]",
                is_once("before"),
                is_once("now"),
            );
            let (found,): (i64,) = self.ask(&what, "(SELECT 1)", 3 + at)?;
            if found > best.as_ref().map_or(0, |(most, _)| *most) {
                best = Some((found, columns));
            }
            if found.unsigned_abs() == rows.before.min(rows.now) {
                break;
            }
        }
        let key = best.map(|(_, columns)| columns.iter().map(|it| (*it).clone()).collect());
        Ok(key)
    }

    fn by_key(&self, table: &mut Table, key: &[Column], all: &[Column]) -> Result<(), Failure> {
        let is_key = |column: &&Column| key.iter().any(|it| it.name == column.name);
        let rest: Vec<&Column> = all.iter().filter(|column| !is_key(column)).collect();
        let on: Vec<String> = key.iter().map(Column::is_equal).collect();
        let on = on.join(" AND ");
        // One number for each column: in how many rows it is different.
        let differs: Vec<String> = rest.iter().map(|column| column.differs()).collect();
        let any = match differs.is_empty() {
            true => "false".to_owned(),
            false => differs.join(" OR "),
        };
        let each = differs.iter().map(|it| format!("count(*) FILTER ({it})"));
        let each: Vec<String> = each.collect();
        let close = rest.iter().filter(|column| column.can_be_close());
        let close: Vec<String> = close.map(|column| column.is_other()).collect();
        let close = match close.is_empty() {
            true => "false".to_owned(),
            false => format!("NOT ({any}) AND ({})", close.join(" OR ")),
        };
        let what = format!(
            "{{'both': count(*), 'changed': count(*) FILTER ({any}), 'close': count(*) FILTER ({close}), 'each': [{}]::BIGINT[]}}",
            each.join(", ")
        );
        let found: Found = self.ask(&what, &format!("before b JOIN now n ON {on}"), 10)?;
        table.rows.changed = found.changed;
        table.rows.same = found.both - found.changed;
        table.last_digits = found.close > 0;
        table.key = key.iter().map(|column| column.name.clone()).collect();

        let is_moved = found.both < table.rows.before.max(table.rows.now);
        let mut different: Vec<(&Column, u64)> = rest.iter().copied().zip(found.each).collect();
        // Rows that are only in one table show all, so there the first ones have to do.
        different.retain(|(_, count)| *count > 0 || is_moved);
        different.sort_by_key(|(_, count)| Reverse(*count));
        different.truncate(MOST_COLUMNS);
        let columns: Vec<&Column> = different.into_iter().map(|(column, _)| column).collect();
        table.columns = columns.iter().map(|column| column.name.clone()).collect();
        let all = key.iter().chain(columns.iter().copied());
        table.are_numbers = all.map(Column::is_number).collect();

        let list = |of: &str, columns: &[&Column]| {
            let columns = columns.iter().map(|column| {
                let value = column.text(&format!("{of}."));
                format!("left({value}, {LONGEST_READ})")
            });
            format!("[{}]::VARCHAR[]", columns.collect::<Vec<_>>().join(", "))
        };
        let keys: Vec<&Column> = key.iter().collect();
        let order = |of: &str| {
            let keys = keys
                .iter()
                .map(|column| format!("{of}.{}", column.quoted()));
            keys.collect::<Vec<_>>().join(", ")
        };
        let some = |key: &str, before: &str, now: &str, from: &str, order: &str| {
            format!(
                "coalesce((SELECT list({{'key': k, 'before': b, 'now': n}}) FROM (SELECT {key} AS k, {before} AS b, {now} AS n FROM {from} ORDER BY {order} LIMIT {EXAMPLES})), [])"
            )
        };
        let none = "NULL::VARCHAR[]";
        let what = format!(
            "[{}, {}, {}]",
            some(
                &list("b", &keys),
                &list("b", &columns),
                &list("n", &columns),
                &format!("before b JOIN now n ON {on} WHERE {any}"),
                &order("b"),
            ),
            some(
                &list("b", &keys),
                &list("b", &columns),
                none,
                &format!("before b ANTI JOIN now n ON {on}"),
                &order("b"),
            ),
            some(
                &list("n", &keys),
                none,
                &list("n", &columns),
                &format!("now n ANTI JOIN before b ON {on}"),
                &order("n"),
            ),
        );
        let found: Vec<Vec<Example>> = self.ask(&what, "(SELECT 1)", 11)?;
        table.examples = some_of_each(found);
        Ok(())
    }

    /// Without a key, a row is only in both or not.
    fn as_a_whole(&self, table: &mut Table, all: &[Column]) -> Result<(), Failure> {
        let first = || all.iter().take(MOST_COLUMNS + 1).enumerate();
        let order = (0..all.len()).map(|at| format!("c{at}"));
        let order = order.collect::<Vec<_>>().join(", ");
        let some = |of: &str| {
            let columns = first().map(|(at, column)| {
                let value = match column.compared() {
                    By::Text => format!("decode(c{at})"),
                    By::Itself | By::Closeness(_) => format!("c{at}::VARCHAR"),
                };
                format!("left({value}, {LONGEST_READ})")
            });
            let columns = columns.collect::<Vec<_>>().join(", ");
            format!(
                "coalesce((SELECT list([{columns}]::VARCHAR[]) FROM (FROM {of} ORDER BY {order} LIMIT {EXAMPLES})), [])"
            )
        };
        let (parts, last) = only_in_one(all);
        let [gone, added] = ["b", "n"].map(|side| format!("{side}{last}"));
        let what = format!(
            "{{'gone': (SELECT count(*) FROM {gone}), 'close': (SELECT count(*) FROM b0) - (SELECT count(*) FROM {gone}), 'some_gone': {}, 'some_added': {}}}",
            some(&gone),
            some(&added),
        );
        let from = format!("(WITH {parts} SELECT {what} AS answer)");
        let rows: Rows = self.ask("answer", &from, 12)?;
        table.rows.same = table.rows.before.saturating_sub(rows.gone);
        table.last_digits = rows.close > 0;
        table.columns = first().map(|(_, column)| column.name.clone()).collect();
        table.are_numbers = first().map(|(_, column)| column.is_number()).collect();
        let example = |row, is_gone| {
            let (before, now) = match is_gone {
                true => (Some(row), None),
                false => (None, Some(row)),
            };
            let key = Vec::new();
            Example { key, before, now }
        };
        let gone = rows.some_gone.into_iter().map(|row| example(row, true));
        let added = rows.some_added.into_iter().map(|row| example(row, false));
        table.examples = some_of_each(vec![gone.collect(), added.collect()]);
        Ok(())
    }
}

/// The rows of each table that the other does not have, or not as often. They are in `b`
/// and `n` with the number that comes back. `r` is the place of a row in its table, and its
/// columns are `c0`, `c1` and so on.
///
/// The first tables are without the rows that are exactly the same. Then those that are
/// close find each other. For that, all numbers are cut into cells that are as wide as two
/// close ones may be apart. Two of them can still be on both sides of a border, so it
/// happens again with the borders moved by half a cell.
fn only_in_one(all: &[Column]) -> (String, usize) {
    let list = |what: &dyn Fn(usize, &Column) -> String, by: &str| {
        let parts = all.iter().enumerate();
        let parts = parts.map(|(at, column)| what(at, column));
        parts.collect::<Vec<_>>().join(by)
    };
    let named = |at: usize, _: &Column| format!("c{at}");
    let names = list(&named, ", ");
    let mut parts = Vec::new();
    for (side, table) in [("b", "before"), ("n", "now")] {
        let columns = list(
            &|at, column| format!("{} AS c{at}", column.exact("t.")),
            ", ",
        );
        // What is lost on the way to a DOUBLE cannot be in the other table.
        let lost = all.iter().filter_map(|column| column.is_lost("t.", side));
        let lost = lost.collect::<Vec<_>>().join(" OR ");
        let lost = match lost.is_empty() {
            true => "NULL".to_owned(),
            false => format!("CASE WHEN {lost} THEN '{side}' END"),
        };
        parts.push(format!(
            "{side}_all AS MATERIALIZED (SELECT *, row_number() OVER (PARTITION BY {names}) AS copy \
             FROM (SELECT row_number() OVER () AS r, {columns}, {lost}::VARCHAR AS lost FROM {table} t))"
        ));
    }
    let same = list(
        &|at, _| format!("t.c{at} IS NOT DISTINCT FROM o.c{at}"),
        " AND ",
    );
    for (side, other) in [("b", "n"), ("n", "b")] {
        parts.push(format!(
            "{side}0 AS MATERIALIZED (SELECT t.* EXCLUDE (copy) FROM {side}_all t ANTI JOIN {other}_all o \
             ON t.copy = o.copy AND t.lost IS NULL AND o.lost IS NULL AND {same})"
        ));
    }
    if !all.iter().any(Column::can_be_close) {
        return (parts.join(", "), 0);
    }
    let close = list(
        &|at, column| match column.compared() {
            By::Closeness(width) => {
                format!(
                    "NOT {}",
                    far(&format!("t.c{at}"), &format!("o.c{at}"), width)
                )
            }
            By::Itself | By::Text => format!("t.c{at} IS NOT DISTINCT FROM o.c{at}"),
        },
        " AND ",
    );
    for round in 0..2 {
        let cell = |at: usize, column: &Column| {
            let By::Closeness(width) = column.compared() else {
                return format!("c{at}");
            };
            let shift = f64::from(round) / 2.0;
            // Zero, infinity and what is no number have a cell of their own.
            format!(
                "CASE WHEN c{at} = 0 OR NOT isfinite(c{at}) THEN c{at} + 0.0 \
                 ELSE sign(c{at}) * (1e15 + floor(ln(abs(c{at})) / {width:e} + {shift})) END"
            )
        };
        let cells = list(&cell, ", ");
        let g = list(&|at, column| format!("{} AS g{at}", cell(at, column)), ", ");
        for side in ["b", "n"] {
            parts.push(format!(
                "{side}_{round} AS MATERIALIZED (SELECT *, {g}, row_number() OVER (PARTITION BY {cells} ORDER BY {names}) AS copy FROM {side}{round})"
            ));
        }
        let pairs = list(
            &|at, _| format!("t.g{at} IS NOT DISTINCT FROM o.g{at}"),
            " AND ",
        );
        for (side, other) in [("b", "n"), ("n", "b")] {
            parts.push(format!(
                "{side}{} AS MATERIALIZED (SELECT t.r, t.lost, {} FROM {side}_{round} t ANTI JOIN {other}_{round} o \
                 ON t.copy = o.copy AND t.lost IS NULL AND o.lost IS NULL AND {pairs} AND {close})",
                round + 1,
                list(&|at, _| format!("t.c{at}"), ", "),
            ));
        }
    }
    (parts.join(", "), 2)
}

/// Whether two DOUBLE values are too far apart to count as the same.
fn far(before: &str, now: &str, width: f64) -> String {
    let (b, n) = (before, now);
    format!(
        "({b} IS DISTINCT FROM {n} AND NOT coalesce(isfinite({b}) AND isfinite({n}) \
         AND NOT ({b} = trunc({b}) AND {n} = trunc({n})) \
         AND abs({b} - {n}) <= {width:e} * greatest(abs({b}), abs({n})), false))"
    )
}

type Values = Vec<Option<String>>;

#[derive(Deserialize)]
struct Found {
    both: u64,
    changed: u64,
    close: u64,
    each: Vec<u64>,
}

#[derive(Deserialize)]
struct Rows {
    gone: u64,
    close: u64,
    some_gone: Vec<Values>,
    some_added: Vec<Values>,
}

/// The first ones of each kind, so that none hides another.
fn some_of_each(kinds: Vec<Vec<Example>>) -> Vec<Example> {
    let mut takes = vec![0; kinds.len()];
    let mut left = EXAMPLES;
    while left > 0 {
        let before = left;
        for (take, kind) in takes.iter_mut().zip(&kinds) {
            if left > 0 && *take < kind.len() {
                *take += 1;
                left -= 1;
            }
        }
        if left == before {
            break;
        }
    }
    let kinds = kinds.into_iter().zip(takes);
    kinds
        .flat_map(|(kind, take)| kind.into_iter().take(take))
        .collect()
}

/// How the values of a column are compared.
#[derive(Clone, Copy, PartialEq)]
enum By {
    Itself,
    /// As a DOUBLE, and they may be apart by this part of themselves.
    Closeness(f64),
    /// What they look like as text, byte by byte. For everything where DuckDB takes
    /// different values for equal, or that has such values inside.
    Text,
}

const NUMBERS: &[&str] = &["FLOAT", "DOUBLE", "DECIMAL"];
const EXACT: &[&str] = &["DATE", "TIME", "BOOLEAN", "UUID", "BLOB"];

fn is_number(kind: &str) -> bool {
    let is_whole = kind.ends_with("INT") || kind.ends_with("INTEGER");
    is_whole || starts_with_one_of(kind, NUMBERS)
}

/// Whether it is one of these, also with something in brackets or the rest of its name.
/// A list of them is not.
fn starts_with_one_of(kind: &str, kinds: &[&str]) -> bool {
    !kind.ends_with(']') && kinds.iter().any(|it| kind.starts_with(it))
}

impl Column {
    fn quoted(&self) -> String {
        format!("\"{}\"", self.name.replace('"', "\"\""))
    }

    fn is_number(&self) -> bool {
        is_number(&self.before) && is_number(&self.now)
    }

    fn compared(&self) -> By {
        let kinds = [&self.before[..], &self.now[..]];
        if self.is_number() {
            return match kinds {
                _ if kinds.contains(&"FLOAT") => By::Closeness(CLOSE_FLOAT),
                _ if kinds.contains(&"DOUBLE") => By::Closeness(CLOSE),
                _ => By::Itself,
            };
        }
        match self.before == self.now && starts_with_one_of(&self.now, EXACT) {
            true => By::Itself,
            false => By::Text,
        }
    }

    /// The value to compare. `of` is the table, with a point.
    fn exact(&self, of: &str) -> String {
        let value = format!("{of}{}", self.quoted());
        match self.compared() {
            By::Itself => value,
            By::Closeness(_) => format!("{value}::DOUBLE"),
            By::Text if self.has_union() => {
                format!("encode(concat({value}::VARCHAR, ' ', to_json({value})::VARCHAR))")
            }
            By::Text => format!("encode({value}::VARCHAR)"),
        }
    }

    /// The value as people see it.
    fn text(&self, of: &str) -> String {
        let value = format!("{of}{}", self.quoted());
        match self.has_union() {
            true => format!("to_json({value})::VARCHAR"),
            false => format!("{value}::VARCHAR"),
        }
    }

    /// As a text, a value in a `UNION` does not say of which kind it is.
    fn has_union(&self) -> bool {
        [&self.before, &self.now]
            .iter()
            .any(|kind| kind.contains("UNION("))
    }

    /// Whether it could say which row is which.
    fn can_name(&self) -> bool {
        const NEVER: &[&str] = &[
            "FLOAT", "DOUBLE", "DECIMAL", "STRUCT", "MAP", "UNION", "BLOB",
        ];
        self.before == self.now
            && !self.now.ends_with(']')
            && !NEVER.iter().any(|kind| self.now.starts_with(kind))
    }

    fn is_equal(&self) -> String {
        format!("{} = {}", self.exact("b."), self.exact("n."))
    }

    /// Whether two values count as different.
    fn differs(&self) -> String {
        let By::Closeness(width) = self.compared() else {
            return self.is_other();
        };
        let far = far(&self.exact("b."), &self.exact("n."), width);
        let lost = [("b.", "b"), ("n.", "n")];
        let lost = lost.iter().filter_map(|(of, side)| self.is_lost(of, side));
        let lost: String = lost.map(|lost| format!(" OR {lost}")).collect();
        format!("({far}{lost})")
    }

    /// Whether two values are not exactly the same.
    fn is_other(&self) -> String {
        format!(
            "({} IS DISTINCT FROM {})",
            self.exact("b."),
            self.exact("n.")
        )
    }

    fn can_be_close(&self) -> bool {
        matches!(self.compared(), By::Closeness(_))
    }

    /// Whether a whole number is so long that a DOUBLE cannot say it exactly. `side` is `b`
    /// or `n`. Nothing if the column has no such numbers there.
    fn is_lost(&self, of: &str, side: &str) -> Option<String> {
        let kind = if side == "b" { &self.before } else { &self.now };
        if !self.can_be_close() || kind == "FLOAT" || kind == "DOUBLE" {
            return None;
        }
        let value = format!("{of}{}", self.quoted());
        Some(format!(
            "coalesce({value} = trunc({value}) AND TRY_CAST({value}::DOUBLE AS HUGEINT) \
             IS DISTINCT FROM TRY_CAST({value} AS HUGEINT), false)"
        ))
    }
}

/// Everything in it as in `approval::visible`, and short.
fn shown(mut table: Table) -> Table {
    let names = [
        &mut table.columns_gone,
        &mut table.columns_new,
        &mut table.key,
        &mut table.columns,
    ];
    for name in names.into_iter().flatten() {
        *name = short(name);
    }
    for (name, before, now) in &mut table.types {
        for text in [name, before, now] {
            *text = short(text);
        }
    }
    let (of_key, of_columns) = table.are_numbers.split_at(table.key.len());
    for example in &mut table.examples {
        for (value, is_number) in example.key.iter_mut().zip(of_key) {
            show_pair(value, &mut None, *is_number);
        }
        let count = of_columns.len();
        let (mut none, mut none_now) = (vec![None; count], vec![None; count]);
        let before = example.before.as_mut().unwrap_or(&mut none);
        let now = example.now.as_mut().unwrap_or(&mut none_now);
        for ((before, now), is_number) in before.iter_mut().zip(now).zip(of_columns) {
            show_pair(before, now, *is_number);
        }
    }
    table
}

/// A text from the data or the agent that can go to a terminal.
pub(crate) fn short(text: &str) -> String {
    cut(text, 0)
}

/// The characters from `start` on.
fn cut(text: &str, start: usize) -> String {
    let mut rest = text.chars().skip(start);
    let mut some: String = rest.by_ref().take(LONGEST).collect();
    let mut shown = visible(&some);
    let mut is_cut = false;
    // What is written out is longer.
    while shown.chars().count() > LONGEST {
        some.pop();
        shown = visible(&some);
        is_cut = true;
    }
    if start > 0 {
        shown.insert(0, '…');
    }
    if is_cut || rest.next().is_some() {
        shown.push('…');
    }
    shown
}

/// Two values that stand next to each other. If only the end of a long one is different,
/// that is shown. A text that could be taken for something else is in quotes.
fn show_pair(before: &mut Option<String>, now: &mut Option<String>, are_numbers: bool) {
    let mut start = 0;
    if let (Some(before), Some(now)) = (&before, &now) {
        let both = before.chars().zip(now.chars());
        let same = both.take_while(|(before, now)| before == now).count();
        if before != now && same + LEAD > LONGEST {
            start = same - LEAD;
        }
    }
    for value in [before, now].into_iter().flatten() {
        let is_odd = value.is_empty()
            || value.starts_with([' ', '"'])
            || value.ends_with(' ')
            || value == "nothing";
        *value = match is_odd && !are_numbers {
            true => format!("\"{}\"", cut(value, start)),
            false => cut(value, start),
        };
    }
}
