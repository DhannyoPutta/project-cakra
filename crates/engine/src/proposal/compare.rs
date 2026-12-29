//! Finds what is different between two results of the same step.
//!
//! Two tables with the same rows are the same, and the last digits of a number with a
//! fraction do not count: sums get other ones in every run. If only those are different, that
//! is said. The order of the rows is said too, if the caller knows that it counts.
//! Everything else counts, whatever DuckDB takes for equal: a column can say itself that
//! case and accents do not count.

mod order;
mod pairs;
mod texts;
mod written;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, PoisonError, RwLock};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::approval::visible;
use crate::command::Type;
use crate::export;
use crate::files::{Tree, is_hidden};
use crate::limits::{Limits, Over};
use crate::run::{Engine, Failure, Format, Job, JobInput, Why, read_value};
use crate::store::{Draft, SavedResult, Store};

/// How many rows are shown.
const EXAMPLES: usize = 5;
/// How many columns are shown next to the key.
const MOST_COLUMNS: usize = 3;
/// How many of the other columns with a difference are named.
const MOST_OTHERS: usize = 4;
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
/// Up to this many bytes, two results together are small. Starting DuckDB then takes most
/// of the time, and several can be compared at the same time.
const SMALL: u64 = 4_000_000;

/// What a comparison found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Compared {
    /// The number of rows, if it is a table.
    Same(Option<u64>),
    /// The same too, but not in every way.
    Nearly(Nearly),
    Table(Table),
    /// Files in a folder. Only the ones that people see are counted, so `unseen` is the
    /// first of the others that is not the same.
    Files {
        counts: Counts,
        unseen: Option<Unseen>,
    },
    /// Two values or answers, ready to be shown.
    Values(String, String),
    /// Two texts in files.
    Lines(Lines),
    /// A file with something else in it.
    Other,
    /// Another kind of result, so there is nothing to compare.
    OtherKind,
}

/// A hidden file in a folder, or a folder in it. A folder with files is only one of these if
/// all of them are hidden.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unseen {
    /// Ready to be shown.
    pub name: String,
    pub is_folder: bool,
    pub is_hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lines {
    pub counts: Counts,
    /// The first ones that are only in one of them, ready to be shown, and whether that is
    /// the one now.
    pub some: Vec<(bool, String)>,
    /// How many are in both except for the spaces at their end. Nobody can see those.
    #[serde(default)]
    pub only_spaces: u64,
}

/// What is different between two results that are the same otherwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nearly {
    /// How many, if it is a table.
    pub rows: Option<u64>,
    /// The last digits of some numbers.
    pub last_digits: bool,
    /// The order of the rows, if that counts.
    pub order: bool,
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
    /// How many of those that are only in one table may differ from a row of the other one
    /// only in their last digits. So many in each of the two, at most. It is not 0 if there
    /// was too much to look at.
    #[serde(default)]
    pub may_be_close: u64,
    /// Only in one of them. The others are compared.
    pub columns_gone: Vec<String>,
    pub columns_new: Vec<String>,
    /// Whether the file is written in another way too, if it is a CSV file.
    pub is_written: bool,
    /// With another type: its name, and the type before and now.
    pub types: Vec<(String, String, String)>,
    /// Whether the columns of both are in another order.
    pub is_moved: bool,
    /// Whether the rows that both have are in another order, if that counts.
    #[serde(default)]
    pub is_reordered: bool,
    /// Whether nobody can say that, although it counts.
    #[serde(default)]
    pub is_order_unknown: bool,
    /// The columns that name a row, so that it can be found again in the other table.
    pub key: Vec<String>,
    /// The other columns in `examples`: those with the most differences. Without a key,
    /// first those that tell the rows of the two tables apart.
    pub columns: Vec<String>,
    /// Some of the others with a difference, each with its number of rows. Without a key,
    /// nobody knows them.
    pub others: Vec<(String, u64)>,
    /// How many more there are.
    pub more_others: u64,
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
    store: &'a Store,
    engine: &'a dyn Engine,
    limits: Limits,
    stop: &'a AtomicBool,
    /// Whoever compares something large has this for itself. The others share it.
    room: RwLock<()>,
    /// For who has pairs of close rows in memory.
    pairs: Mutex<()>,
}

/// A column that both tables have.
#[derive(Clone)]
struct Column {
    name: String,
    before: String,
    now: String,
}

/// Whether the values of a column are different, as SQL for a row `b` of the table from before and
/// a row `n` of the one now. `before` and `now` are its types there.
pub(crate) fn differs(name: &str, before: &str, now: &str) -> String {
    let [name, before, now] = [name, before, now].map(str::to_owned);
    Column { name, before, now }.differs()
}

impl<'a> Comparing<'a> {
    pub fn new(
        store: &'a Store,
        engine: &'a dyn Engine,
        limits: Limits,
        stop: &'a AtomicBool,
    ) -> Self {
        Self {
            store,
            engine,
            limits,
            stop,
            room: RwLock::new(()),
            pairs: Mutex::new(()),
        }
    }

    /// What comes out can go to a terminal. `has_order` says whether the order of the rows
    /// counts. Up to `sharing` threads may call this at the same time: together they stay
    /// below the limits, and something large still gets all of the memory.
    pub fn compare(
        &self,
        before: &SavedResult,
        now: &SavedResult,
        has_order: bool,
        sharing: usize,
    ) -> Result<Compared, Failure> {
        if sharing > 1 && is_small([before, now]) {
            let _some = self.room.read().unwrap_or_else(PoisonError::into_inner);
            let found = self.compare_with(before, now, has_order, sharing);
            match &found {
                // It can need more than its share.
                Err(failure) if !matches!(failure.why, Why::Stopped | Why::Over(Over::Time(_))) => {
                }
                _ => return found,
            }
        }
        let _all = self.room.write().unwrap_or_else(PoisonError::into_inner);
        self.compare_with(before, now, has_order, 1)
    }

    fn compare_with(
        &self,
        before: &SavedResult,
        now: &SavedResult,
        has_order: bool,
        sharing: usize,
    ) -> Result<Compared, Failure> {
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
                _ => texts::compare(&before.path, &now.path).map_err(problem),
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
            sharing,
        };
        if before.hash == now.hash || before.identity == now.identity {
            let (rows,): (u64,) = tables.ask("[count(*)]", "now", 0)?;
            return Ok(Compared::Same(Some(rows)));
        }
        let csv = Type::File("csv".to_owned());
        let are_csv = [before, now].map(|result| result.kind == csv);
        let (found, close) = tables.compare(has_order)?;
        // `differ` is how many rows of each table are not exactly the same.
        let is_written = |differ: [u64; 2]| match are_csv {
            [true, true] => written::is_other(&before.path, &now.path, differ, self.stop)
                .map_err(problem)?
                .ok_or_else(Failure::stopped),
            _ => Ok(true),
        };
        Ok(match found {
            Compared::Same(rows) if are_csv.contains(&true) => Compared::Nearly(Nearly {
                rows,
                written: true,
                ..Nearly::default()
            }),
            Compared::Nearly(found) if are_csv.contains(&true) => Compared::Nearly(Nearly {
                written: is_written([close; 2])?,
                ..found
            }),
            Compared::Table(mut table) => {
                let has_same_columns = table.columns_gone.is_empty()
                    && table.columns_new.is_empty()
                    && !table.is_moved;
                // With other columns, every line is another one.
                if are_csv == [true, true] && has_same_columns {
                    let rows = table.rows;
                    let differ = [rows.gone(), rows.added()];
                    let differ = differ.map(|only| only + rows.changed + close);
                    table.is_written = is_written(differ)?;
                }
                Compared::Table(shown(table))
            }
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
    let is_seen = |name: &str| {
        let mut seen = known.keys().chain(files.keys());
        match name.ends_with('/') {
            true => seen.any(|file| file.starts_with(name)),
            false => known.contains_key(name) || files.contains_key(name),
        }
    };
    let unseen = before.symmetric_difference(&now).map(|(name, _)| name);
    let unseen = unseen.filter(|name| !is_seen(name)).map(|name| {
        let (is_folder, is_hidden) = (name.ends_with('/'), is_hidden(Path::new(name)));
        (!is_hidden, is_folder, name)
    });
    // A hidden file says the most.
    let unseen = unseen.min().map(|(is_plain, is_folder, name)| Unseen {
        name: short(name.trim_end_matches('/')),
        is_folder,
        is_hidden: !is_plain,
    });
    Compared::Files { counts, unseen }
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
    let [before, now] = [before, now].map(|text| Cell {
        text: Some(text.to_owned()),
        hash: None,
    });
    let mut both = show(&[&before, &now], false).into_iter().flatten();
    Compared::Values(
        both.next().unwrap_or_default(),
        both.next().unwrap_or_default(),
    )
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

fn is_small(results: [&SavedResult; 2]) -> bool {
    let bytes = results.map(|result| std::fs::metadata(&result.path).map(|found| found.len()));
    let bytes: io::Result<u64> = bytes.into_iter().sum();
    bytes.is_ok_and(|bytes| bytes <= SMALL)
}

fn problem(error: io::Error) -> Failure {
    Failure::new(format!("could not use the saved results: {error}"))
}

struct Tables<'a> {
    draft: &'a Draft,
    inputs: Vec<JobInput>,
    of: &'a Comparing<'a>,
    sharing: usize,
}

impl Tables<'_> {
    /// The one row that this gives, as JSON.
    fn ask<T: DeserializeOwned>(
        &self,
        what: &str,
        from: &str,
        number: usize,
    ) -> Result<T, Failure> {
        let sql = format!("SELECT to_json({what})::VARCHAR AS found FROM {from}");
        let output = self.write(sql, number)?;
        let text = std::fs::read_to_string(&output).map_err(problem)?;
        let (_, text) = text.split_once('\n').unwrap_or_default();
        let text = text.trim_end_matches(['\r', '\n']);
        let inside = text
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'));
        let text = inside.map_or_else(|| text.to_owned(), |text| text.replace("\"\"", "\""));
        serde_json::from_str(&text)
            .map_err(|error| Failure::new(format!("could not read the comparison: {error}")))
    }

    /// Runs this, and says where its rows are as CSV. Each number is a file of its own.
    fn write(&self, sql: String, number: usize) -> Result<PathBuf, Failure> {
        let mut limits = self.of.limits;
        for limit in [&mut limits.memory, &mut limits.disk].into_iter().flatten() {
            limit.most /= self.sharing as u64;
        }
        let job = Job {
            step: None,
            helps: None,
            sql,
            inputs: self.inputs.clone(),
            steps: Vec::new(),
            output: self.draft.file(&format!("compared-{number}.csv")),
            format: Format::Csv,
            limits,
            spill: self.draft.file(&format!("spill-{number}")),
            sharing: self.sharing,
        };
        self.of.engine.run(&job, self.of.stop)?;
        Ok(job.output)
    }

    /// Also says how many rows are only the same because they are so close.
    fn compare(&self, has_order: bool) -> Result<(Compared, u64), Failure> {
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
            may_be_close: 0,
            columns_gone: only_in(&before, &now),
            columns_new: only_in(&now, &before),
            is_written: false,
            types: types.collect(),
            is_moved: {
                let there = before.iter().map(|column| &column.0);
                let there = there.filter(|name| find(&now, name).is_some());
                !there.eq(both.iter().map(|column| &column.name))
            },
            is_reordered: false,
            is_order_unknown: false,
            key: Vec::new(),
            columns: Vec::new(),
            others: Vec::new(),
            more_others: 0,
            are_numbers: Vec::new(),
            examples: Vec::new(),
        };
        let what = "[(SELECT count(*) FROM before), (SELECT count(*) FROM now)]";
        (table.rows.before, table.rows.now) = self.ask(what, "(SELECT 1)", 1)?;
        if both.is_empty() {
            return Ok((Compared::Table(table), 0));
        }
        let key = self.key(&both, table.rows)?;
        let close = match &key {
            Some(key) => self.by_key(&mut table, key, &both)?,
            None => self.as_a_whole(&mut table, &both)?,
        };
        table.last_digits = close > 0;
        let is_alike = table.columns_gone.is_empty()
            && table.columns_new.is_empty()
            && table.types.is_empty()
            && !table.is_moved;
        let rows = table.rows;
        let has_same_rows = rows.same == rows.before.max(rows.now);
        let order = match has_order {
            true => self.is_in_another_order(key.as_deref(), &both, rows, table.may_be_close)?,
            false => Some(false),
        };
        if !is_alike || !has_same_rows {
            table.is_reordered = order == Some(true);
            table.is_order_unknown = order.is_none();
            return Ok((Compared::Table(table), close));
        }
        let order = order == Some(true);
        let rows = Some(rows.now);
        let found = match table.last_digits || order {
            true => Compared::Nearly(Nearly {
                rows,
                last_digits: table.last_digits,
                order,
                ..Nearly::default()
            }),
            false => Compared::Same(rows),
        };
        Ok((found, close))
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

    fn by_key(&self, table: &mut Table, key: &[Column], all: &[Column]) -> Result<u64, Failure> {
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
        table.key = key.iter().map(|column| column.name.clone()).collect();

        let is_moved = found.both < table.rows.before.max(table.rows.now);
        let mut different: Vec<(&Column, u64)> = rest.iter().copied().zip(found.each).collect();
        // Rows that are only in one table show all, so there the first ones have to do.
        different.retain(|(_, count)| *count > 0 || is_moved);
        different.sort_by_key(|(_, count)| Reverse(*count));
        let others = different.split_off(different.len().min(MOST_COLUMNS));
        let others = others.into_iter().filter(|(_, count)| *count > 0);
        let mut others = others.map(|(column, count)| (column.name.clone(), count));
        table.others = others.by_ref().take(MOST_OTHERS).collect();
        table.more_others = others.count() as u64;
        let columns: Vec<&Column> = different.into_iter().map(|(column, _)| column).collect();
        table.columns = columns.iter().map(|column| column.name.clone()).collect();
        let all = key.iter().chain(columns.iter().copied());
        table.are_numbers = all.map(Column::is_number).collect();

        // The rows with a difference that can be seen.
        let shown: Vec<String> = columns.iter().map(|column| column.differs()).collect();
        let shown = match shown.is_empty() {
            true => "false".to_owned(),
            false => shown.join(" OR "),
        };

        let list = |of: &str, columns: &[&Column]| {
            let cells = columns.iter().map(|column| {
                let value = format!("{of}.{}", column.quoted());
                column.cell(&value)
            });
            format!("[{}]::{CELL}[]", cells.collect::<Vec<_>>().join(", "))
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
        let none = &format!("NULL::{CELL}[]");
        let what = format!(
            "[{}, {}, {}]",
            some(
                &list("b", &keys),
                &list("b", &columns),
                &list("n", &columns),
                &format!("before b JOIN now n ON {on} WHERE {shown}"),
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
        let rows: Vec<Vec<Row>> = self.ask(&what, "(SELECT 1)", 11)?;
        table.examples = examples(&some_of_each(rows), &table.are_numbers);
        Ok(found.close)
    }

    /// Without a key, a row is only in both or not.
    fn as_a_whole(&self, table: &mut Table, all: &[Column]) -> Result<u64, Failure> {
        let (alone, cells) = match all.iter().any(Column::can_be_close) {
            true => match self.alone(all)? {
                pairs::Found::Alone(alone) => (Some(alone), None),
                pairs::Found::TooMuch(cells) => (None, Some(cells)),
            },
            false => (None, None),
        };
        let order = (0..all.len()).map(|at| format!("c{at}"));
        let order = order.collect::<Vec<_>>().join(", ");
        // They come from the table itself: what was compared can look different.
        let some = |of: &str, table: &str| {
            let columns = all.iter().enumerate();
            let columns = columns.map(|(at, column)| format!("t.{} AS v{at}", column.quoted()));
            let columns = columns.collect::<Vec<_>>().join(", ");
            let cells = all.iter().enumerate();
            let cells = cells.map(|(at, column)| column.cell(&format!("v{at}")));
            let cells = cells.collect::<Vec<_>>().join(", ");
            format!(
                "coalesce((SELECT list([{cells}]::{CELL}[] ORDER BY place) \
                 FROM (SELECT row_number() OVER () AS r, {columns} FROM {table} t) \
                 JOIN {of} USING (r)), [])"
            )
        };
        let from = match alone {
            Some(pairs::Alone {
                sides: [gone, added],
                close,
                may_be_close,
            }) => {
                let places = |side: &pairs::Side| {
                    let rows = side.some.iter().enumerate();
                    let rows = rows.map(|(place, row)| format!("({row}, {place})"));
                    // One that no table has, because a list cannot be empty here.
                    let rows = rows.chain(["(0, 0)".to_owned()]);
                    let rows = rows.collect::<Vec<_>>().join(", ");
                    format!("(VALUES {rows}) places(r, place)")
                };
                format!(
                    "(SELECT {{'gone': {}, 'close': {close}, 'may_be_close': {may_be_close}, 'some_gone': {}, 'some_added': {}}} AS answer)",
                    gone.count,
                    some(&places(&gone), "before"),
                    some(&places(&added), "now"),
                )
            }
            None => {
                let (parts, last) = only_in_one(all);
                let places = |of: &str| {
                    format!(
                        "(SELECT r, row_number() OVER (ORDER BY {order}, r) AS place FROM {of} \
                         ORDER BY place LIMIT {EXAMPLES})"
                    )
                };
                let [gone, added] = ["b", "n"].map(|side| format!("{side}{last}"));
                let may_be_close = cells.map_or_else(
                    || "0".to_owned(),
                    |cells| {
                        let gone =
                            cells.near(&format!("(SELECT *, 1 AS copies FROM {gone})"), "n_all");
                        let added =
                            cells.near(&format!("(SELECT *, 1 AS copies FROM {added})"), "b_all");
                        format!("least({gone}, {added})")
                    },
                );
                format!(
                    "(WITH {parts} SELECT {{'gone': (SELECT count(*) FROM {gone}), 'close': (SELECT count(*) FROM b0) - (SELECT count(*) FROM {gone}), 'may_be_close': {may_be_close}, 'some_gone': {}, 'some_added': {}}} AS answer)",
                    some(&places(&gone), "before"),
                    some(&places(&added), "now"),
                )
            }
        };
        let mut rows: Rows = self.ask("answer", &from, 12)?;
        table.rows.same = table.rows.before.saturating_sub(rows.gone);
        table.may_be_close = rows.may_be_close;
        let columns = tell_apart(all, &rows.some_gone, &mut rows.some_added);
        table.columns = columns.iter().map(|at| all[*at].name.clone()).collect();
        table.are_numbers = columns.iter().map(|at| all[*at].is_number()).collect();
        let pick = |row: Vec<Cell>| columns.iter().map(|at| row[*at].clone()).collect();
        let row = |cells, is_gone| {
            let cells = Some(pick(cells));
            let (before, now) = match is_gone {
                true => (cells, None),
                false => (None, cells),
            };
            let key = Vec::new();
            Row { key, before, now }
        };
        let gone = rows.some_gone.into_iter().map(|cells| row(cells, true));
        let added = rows.some_added.into_iter().map(|cells| row(cells, false));
        let some = some_of_each(vec![gone.collect(), added.collect()]);
        table.examples = examples(&some, &table.are_numbers);
        Ok(rows.close)
    }
}

/// The rows of each table that the other does not have, or not as often. They are in `b`
/// and `n` with the number that comes back. `r` is the place of a row in its table, and its
/// columns are `c0`, `c1` and so on.
///
/// The first tables are without the rows that are exactly the same. Then those that are
/// close find each other, if they are too many for `pairs`. For that, all numbers are cut into cells, and the first one of a
/// cell is compared with the first one there from the other table, and so on. Two that are
/// close can still be on both sides of a border, so it happens again with other cells: narrow
/// ones for many rows that are nearly alike, and wide ones for many columns. If only a few
/// rows are left then, each is compared with each.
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
    for (round, (times, shift)) in ROUNDS.iter().enumerate() {
        let cell = |at: usize, column: &Column| {
            let By::Closeness(width) = column.compared() else {
                return format!("c{at}");
            };
            let width = width * times;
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
    let last = ROUNDS.len();
    let next = last + 1;
    parts.push(format!(
        "pairs AS MATERIALIZED (SELECT t.r AS b, o.r AS n FROM \
           (FROM b{last} WHERE lost IS NULL AND (SELECT count(*) FROM b{last}) * (SELECT count(*) FROM n{last}) <= {MOST_PAIRS}) t \
           JOIN n{last} o ON o.lost IS NULL AND {close})"
    ));
    // All that are close to the same one belong together, and each of them gets a partner.
    parts.push(
        "b_of AS MATERIALIZED (SELECT b, min(n) AS first FROM pairs GROUP BY b), \
         n_of AS (SELECT n, min(first) AS first FROM pairs JOIN b_of USING (b) GROUP BY n), \
         partners AS MATERIALIZED (SELECT b, n \
           FROM (SELECT *, row_number() OVER (PARTITION BY first ORDER BY b) AS copy FROM b_of) \
           JOIN (SELECT *, row_number() OVER (PARTITION BY first ORDER BY n) AS copy FROM n_of) USING (first, copy) \
           JOIN pairs USING (b, n))"
            .to_owned(),
    );
    for side in ["b", "n"] {
        parts.push(format!(
            "{side}{next} AS MATERIALIZED (SELECT t.* FROM {side}{last} t ANTI JOIN partners o ON t.r = o.{side})"
        ));
    }
    (parts.join(", "), next)
}

/// How wide the cells are, as a number of times that two close ones may be apart, and by
/// which part of a cell the borders are moved. Never by nothing, because then 1 would be on
/// a border every time.
const ROUNDS: &[(f64, f64)] = &[
    (1.0, 0.137),
    (1.0, 0.637),
    (100.0, 0.382),
    (10_000.0, 0.731),
];
/// How many rows of one table times those of the other are compared one by one at the end.
const MOST_PAIRS: u64 = 25_000_000;

/// Whether two DOUBLE values are too far apart to count as the same.
fn far(before: &str, now: &str, width: f64) -> String {
    let (b, n) = (before, now);
    format!(
        "({b} IS DISTINCT FROM {n} AND NOT coalesce(isfinite({b}) AND isfinite({n}) \
         AND NOT ({b} = trunc({b}) AND {n} = trunc({n})) \
         AND abs({b} - {n}) <= {width:e} * greatest(abs({b}), abs({n})), false))"
    )
}

/// The start of a value, and a hash of all of it if there is more than the text says.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Cell {
    text: Option<String>,
    hash: Option<String>,
}

/// The type of that in DuckDB.
const CELL: &str = "STRUCT(\"text\" VARCHAR, hash VARCHAR)";

/// An example before it is ready to be shown.
#[derive(Deserialize)]
struct Row {
    key: Vec<Cell>,
    before: Option<Vec<Cell>>,
    now: Option<Vec<Cell>>,
}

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
    may_be_close: u64,
    some_gone: Vec<Vec<Cell>>,
    some_added: Vec<Vec<Cell>>,
}

/// Which columns to show of rows that are only in one table. Each of `gone` should look
/// different from each of `added`. The ones in `added` for which that is not possible go away.
fn tell_apart(all: &[Column], gone: &[Vec<Cell>], added: &mut Vec<Vec<Cell>>) -> Vec<usize> {
    let differing = |b: &Vec<Cell>, n: &Vec<Cell>| -> BTreeSet<usize> {
        let columns = (0..all.len()).filter(|at| !all[*at].is_alike(&b[*at], &n[*at]));
        columns.collect()
    };
    let pairs: Vec<Vec<BTreeSet<usize>>> = gone
        .iter()
        .map(|b| added.iter().map(|n| differing(b, n)).collect())
        .collect();
    let fewest = |sets: &mut dyn Iterator<Item = &BTreeSet<usize>>| {
        let sets = sets.filter(|set| !set.is_empty());
        sets.min_by_key(|set| set.len()).cloned()
    };
    // What is different to the row that is most alike says why it is not the same.
    let nearest = pairs.iter().map(|sets| fewest(&mut sets.iter()));
    let nearest = nearest
        .chain((0..added.len()).map(|at| fewest(&mut pairs.iter().map(|sets: &Vec<_>| &sets[at]))));
    let mut open: Vec<BTreeSet<usize>> = nearest.flatten().collect();
    let mut chosen: Vec<usize> = Vec::new();
    let mut choose = |open: &mut Vec<BTreeSet<usize>>| {
        open.retain(|set| !chosen.iter().any(|at| set.contains(at)));
        while !open.is_empty() && chosen.len() <= MOST_COLUMNS {
            let count = |at: usize| open.iter().filter(|set| set.contains(&at)).count();
            let best = (0..all.len()).max_by_key(|at| (count(*at), Reverse(*at)));
            chosen.extend(best);
            open.retain(|set| !best.is_some_and(|at| set.contains(&at)));
        }
    };
    choose(&mut open);
    choose(
        &mut pairs
            .into_iter()
            .flatten()
            .filter(|set| !set.is_empty())
            .collect(),
    );
    let rest = (0..all.len()).filter(|at| !chosen.contains(at));
    let rest: Vec<usize> = rest
        .take((MOST_COLUMNS + 1).saturating_sub(chosen.len()))
        .collect();
    chosen.extend(rest);
    let looks_like = |b: &Vec<Cell>, n: &Vec<Cell>| chosen.iter().all(|at| b[*at] == n[*at]);
    added.retain(|n| !gone.iter().any(|b| looks_like(b, n)));
    chosen
}

/// The rows, ready to be shown.
fn examples(rows: &[Row], are_numbers: &[bool]) -> Vec<Example> {
    let has_key = rows.first().is_some_and(|row| !row.key.is_empty());
    // One column over all rows: nobody should take two values in it for the same one.
    let column = |of: fn(&Row) -> [Option<&[Cell]>; 2], at: usize, is_number: bool| {
        let cells = rows
            .iter()
            .flat_map(|row| of(row).map(|cells| cells.map(|it| &it[at])));
        let cells: Vec<Option<&Cell>> = cells.collect();
        let there: Vec<&Cell> = cells.iter().flatten().copied().collect();
        let mut shown = show(&there, is_number).into_iter();
        let shown = cells
            .iter()
            .map(|cell| cell.and_then(|_| shown.next().flatten()));
        shown.collect::<Vec<Option<String>>>()
    };
    let keys = rows.first().map_or(0, |row| row.key.len());
    let of_key: Vec<_> = (0..keys)
        .map(|at| column(|row| [Some(&row.key), None], at, are_numbers[at]))
        .collect();
    let numbers = &are_numbers[keys.min(are_numbers.len())..];
    let of_columns: Vec<_> = match has_key {
        true => Vec::new(),
        false => (0..numbers.len())
            .map(|at| {
                column(
                    |row| [row.before.as_deref(), row.now.as_deref()],
                    at,
                    numbers[at],
                )
            })
            .collect(),
    };
    let example = |(number, row): (usize, &Row)| {
        let side = |other: usize, cells: &Option<Vec<Cell>>| {
            let count = cells.as_ref()?.len();
            let value = |at: usize| match (has_key, &row.before, &row.now) {
                (false, ..) => of_columns[at][number * 2 + other].clone(),
                // Only next to the other one, because the key says which row it is.
                (true, Some(before), Some(now)) => {
                    show(&[&before[at], &now[at]], numbers[at])[other].clone()
                }
                (true, one, two) => {
                    let cells = one.as_ref().or(two.as_ref())?;
                    show(&[&cells[at]], numbers[at])[0].clone()
                }
            };
            Some((0..count).map(value).collect())
        };
        Example {
            key: of_key
                .iter()
                .map(|column| column[number * 2].clone())
                .collect(),
            before: side(0, &row.before),
            now: side(1, &row.now),
        }
    };
    rows.iter().enumerate().map(example).collect()
}

/// The first ones of each kind, so that none hides another.
fn some_of_each(kinds: Vec<Vec<Row>>) -> Vec<Row> {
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
            By::Text if self.has_variant() => format!(
                "encode(concat({value}::VARCHAR, ' ', to_json({value})::VARCHAR, ' ', {}))",
                variant_of(&value)
            ),
            By::Text if self.has_union() => {
                format!("encode(concat({value}::VARCHAR, ' ', to_json({value})::VARCHAR))")
            }
            By::Text => format!("encode({value}::VARCHAR)"),
        }
    }

    /// The start of a value as people see it, as a `Cell`.
    fn cell(&self, value: &str) -> String {
        let text = if self.before == "VARIANT" && self.now == "VARIANT" {
            format!("({value}::VARCHAR || ' (' || variant_typeof({value}) || ')')")
        } else if self.has_union() || self.has_variant() {
            format!("to_json({value})::VARCHAR")
        } else {
            format!("{value}::VARCHAR")
        };
        let long = format!("CASE WHEN length({text}) > {LONGEST_READ} THEN md5({text}) END");
        let hash = match self.has_variant() {
            // Further inside, a day and its text still look the same.
            true => format!("md5(concat({text}, ' ', {}))", variant_of(value)),
            false => long,
        };
        format!("{{'text': left({text}, {LONGEST_READ}), 'hash': {hash}}}")
    }

    /// Whether two values count as the same, as far as their texts say.
    fn is_alike(&self, before: &Cell, now: &Cell) -> bool {
        let By::Closeness(width) = self.compared() else {
            return before == now;
        };
        let number = |cell: &Cell| cell.text.as_ref()?.parse::<f64>().ok();
        let both = number(before).zip(number(now));
        before == now || both.is_some_and(|(b, n)| are_close(b, n, width))
    }

    /// As a text, a value in a `UNION` does not say of which kind it is.
    fn has_union(&self) -> bool {
        [&self.before, &self.now]
            .iter()
            .any(|kind| kind.contains("UNION("))
    }

    /// The same for a `VARIANT`, which can have a value of any kind.
    fn has_variant(&self) -> bool {
        [&self.before, &self.now]
            .iter()
            .any(|kind| kind.contains("VARIANT"))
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

/// What DuckDB sorts such a value by. It is another one for each kind of value, but not for
/// two whole numbers that only take more or less room.
fn variant_of(value: &str) -> String {
    format!("hex(variant_comparator({value}::VARIANT))")
}

/// Every name in it as in `approval::visible`, and short.
fn shown(mut table: Table) -> Table {
    let names = [
        &mut table.columns_gone,
        &mut table.columns_new,
        &mut table.key,
        &mut table.columns,
    ];
    let others = table.others.iter_mut().map(|(name, _)| name);
    for name in names.into_iter().flatten().chain(others) {
        *name = short(name);
    }
    for (name, before, now) in &mut table.types {
        for text in [name, before, now] {
            *text = short(text);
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

/// Values that stand next to or below each other. If only the end of a long one is
/// different, that is shown. A text that could be taken for something else is in quotes, and
/// two different ones never look the same.
fn show(cells: &[&Cell], are_numbers: bool) -> Vec<Option<String>> {
    let start = |cell: &Cell, text: &str| {
        let others = cells.iter().filter(|other| **other != cell);
        let same = others.filter_map(|other| {
            let both = text.chars().zip(other.text.as_ref()?.chars());
            Some(both.take_while(|(one, other)| one == other).count())
        });
        let same = same.max().unwrap_or(0);
        if same + LEAD > LONGEST {
            same - LEAD
        } else {
            0
        }
    };
    let mut known: BTreeMap<String, &Cell> = BTreeMap::new();
    let shown = cells.iter().map(|cell| {
        let text = cell.text.as_ref()?;
        let is_odd = text.is_empty()
            || text.starts_with([' ', '"'])
            || text.ends_with(' ')
            || text == "nothing";
        let mut shown = cut(text, start(cell, text));
        let is_long = cell.hash.is_some() && text.chars().count() == LONGEST_READ;
        if is_long && !shown.ends_with('…') {
            shown.push('…');
        }
        if is_odd && !are_numbers {
            shown = format!("\"{shown}\"");
        }
        let plain = shown.clone();
        let mut number = 1;
        while known.get(&shown).is_some_and(|other| other != cell) {
            number += 1;
            shown = match number {
                2 => format!("{plain} (another text)"),
                _ => format!("{plain} (another text, {number})"),
            };
        }
        known.insert(shown.clone(), cell);
        Some(shown)
    });
    shown.collect()
}
