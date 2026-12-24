//! Finds what is different between two results of the same step.
//!
//! The order of rows does not count, and neither do the last digits of a number with a
//! fraction: sums get other ones in every run.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::approval::visible;
use crate::export;
use crate::limits::Limits;
use crate::run::{Engine, Failure, Format, Job, JobInput};
use crate::store::{Draft, SavedResult, Store};

/// How many rows are shown.
const EXAMPLES: usize = 5;
/// How many columns are shown next to the key.
const MOST_COLUMNS: usize = 3;
/// The most of one value to show, in characters.
const LONGEST: usize = 60;
/// Columns that could name a row are tried alone, and then the first of these in pairs.
const IN_PAIRS: usize = 5;
/// How far two numbers with a fraction may be apart: they agree in 9 digits.
const CLOSE: &str = "1e-9";

/// What a comparison found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Compared {
    /// The number of rows, if it is a table.
    Same(Option<u64>),
    Table(Table),
    /// Files in a folder.
    Files(Counts),
    /// Something else is not the same: a file, a text or an answer.
    Other,
    /// Another kind of result, so there is nothing to compare.
    OtherKind,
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
    /// Only in one of them. The others are compared.
    pub columns_gone: Vec<String>,
    pub columns_new: Vec<String>,
    /// With another type: its name, and the type before and now.
    pub types: Vec<(String, String, String)>,
    /// The columns that name a row, so that it can be found again in the other table.
    pub key: Vec<String>,
    /// The other columns in `examples`: those with the most differences.
    pub columns: Vec<String>,
    pub examples: Vec<Example>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Example {
    /// The values of `key`.
    pub key: Vec<Option<String>>,
    /// The values of `columns`, unless only the other table has the row.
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
    pub fn compare(&self, before: &SavedResult, now: &SavedResult) -> Result<Compared, Failure> {
        let is_table = before.kind.is_table() && now.kind.is_table();
        let is_same = before.identity == now.identity || before.hash == now.hash;
        if !is_table {
            return Ok(match (&before.files, &now.files) {
                _ if before.kind != now.kind => Compared::OtherKind,
                _ if is_same => Compared::Same(None),
                (Some(before), Some(now)) => {
                    let known: BTreeMap<&str, &str> = before.visible_files().collect();
                    let files: BTreeMap<&str, &str> = now.visible_files().collect();
                    let both = files.iter().filter_map(|(name, now)| {
                        let before = known.get(name)?;
                        Some(before == now)
                    });
                    let mut counts = Counts {
                        before: known.len() as u64,
                        now: files.len() as u64,
                        ..Counts::default()
                    };
                    for is_same in both {
                        match is_same {
                            true => counts.same += 1,
                            false => counts.changed += 1,
                        }
                    }
                    Compared::Files(counts)
                }
                _ => Compared::Other,
            });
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
        if is_same {
            let (rows,): (u64,) = tables.ask("[count(*)]", "now", 0)?;
            return Ok(Compared::Same(Some(rows)));
        }
        tables.compare()
    }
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
            columns_gone: only_in(&before, &now),
            columns_new: only_in(&now, &before),
            types: types.collect(),
            key: Vec::new(),
            columns: Vec::new(),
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
        let is_alike = table.columns_gone.is_empty() && table.columns_new.is_empty();
        let rows = table.rows;
        Ok(
            match is_alike && table.types.is_empty() && rows.same == rows.before.max(rows.now) {
                true => Compared::Same(Some(rows.now)),
                false => Compared::Table(shown(table)),
            },
        )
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
                let columns: Vec<String> = columns.iter().map(|column| column.quoted()).collect();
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
            let list = |of: &str| {
                let columns = columns.iter().map(|it| format!("{of}{}", it.quoted()));
                columns.collect::<Vec<_>>().join(", ")
            };
            let is_once = |table: &str| {
                let some = columns.iter().map(|it| format!("{} IS NULL", it.quoted()));
                let some = some.collect::<Vec<_>>().join(" OR ");
                format!(
                    "(NOT EXISTS (FROM {table} WHERE {some}) AND NOT EXISTS (SELECT 1 FROM {table} GROUP BY {} HAVING count(*) > 1))",
                    list("")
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
        let what = format!(
            "{{'both': count(*), 'changed': count(*) FILTER ({any}), 'each': [{}]::BIGINT[]}}",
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
        different.truncate(MOST_COLUMNS);
        let columns: Vec<&Column> = different.into_iter().map(|(column, _)| column).collect();
        table.columns = columns.iter().map(|column| column.name.clone()).collect();

        let list = |of: &str, columns: &[&Column]| {
            let columns = columns.iter().map(|column| column.text(of));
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
        let gone = self.only_in(["before", "now"], all, 12)?;
        let added = self.only_in(["now", "before"], all, 13)?;
        table.rows.same = table.rows.before.saturating_sub(gone.count);
        let names = all.iter().take(MOST_COLUMNS + 1);
        table.columns = names.map(|column| column.name.clone()).collect();
        let example = |row, is_gone| {
            let (before, now) = match is_gone {
                true => (Some(row), None),
                false => (None, Some(row)),
            };
            let key = Vec::new();
            Example { key, before, now }
        };
        let gone = gone.some.into_iter().map(|row| example(row, true));
        let added = added.some.into_iter().map(|row| example(row, false));
        table.examples = some_of_each(vec![gone.collect(), added.collect()]);
        Ok(())
    }

    /// The rows of one table that the other does not have, or not as often.
    fn only_in(
        &self,
        [one, other]: [&str; 2],
        all: &[Column],
        number: usize,
    ) -> Result<Rows, Failure> {
        let columns: Vec<String> = all.iter().map(Column::rounded).collect();
        let columns = columns.join(", ");
        let shown = all.iter().take(MOST_COLUMNS + 1);
        let shown: Vec<String> = shown.map(|column| column.text("t")).collect();
        let what = format!(
            "{{'count': count(*), 'some': coalesce(list([{}]::VARCHAR[]) FILTER (number <= {EXAMPLES}), [])}}",
            shown.join(", ")
        );
        let from = format!(
            "(SELECT *, row_number() OVER () AS number FROM \
             (SELECT {columns} FROM {one} EXCEPT ALL SELECT {columns} FROM {other})) t"
        );
        self.ask(&what, &from, number)
    }
}

type Values = Vec<Option<String>>;

#[derive(Deserialize)]
struct Found {
    both: u64,
    changed: u64,
    each: Vec<u64>,
}

#[derive(Deserialize)]
struct Rows {
    count: u64,
    some: Vec<Values>,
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

impl Column {
    fn quoted(&self) -> String {
        format!("\"{}\"", self.name.replace('"', "\"\""))
    }

    fn is_fraction(&self) -> bool {
        [&self.before, &self.now]
            .into_iter()
            .any(|kind| ["FLOAT", "DOUBLE"].contains(&&kind[..]))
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

    /// Both sides in one type, for a condition on `b` and `n`.
    fn sides(&self) -> [String; 2] {
        let is_number = |kind: &str| {
            kind.contains("INT")
                || ["FLOAT", "DOUBLE", "DECIMAL"]
                    .iter()
                    .any(|it| kind.starts_with(it))
        };
        let as_text = self.before != self.now && !(is_number(&self.before) && is_number(&self.now));
        ["b", "n"].map(|of| match as_text {
            true => format!("{of}.{}::VARCHAR", self.quoted()),
            false => format!("{of}.{}", self.quoted()),
        })
    }

    fn is_equal(&self) -> String {
        let [before, now] = self.sides();
        format!("{before} = {now}")
    }

    fn differs(&self) -> String {
        let [before, now] = self.sides();
        let differs = format!("{before} IS DISTINCT FROM {now}");
        if !self.is_fraction() || differs.contains("::VARCHAR") {
            return format!("({differs})");
        }
        let [b, n] = [before, now].map(|side| format!("{side}::DOUBLE"));
        format!(
            "({differs} AND NOT coalesce(isfinite({b}) AND isfinite({n}) \
             AND abs({b} - {n}) <= {CLOSE} * greatest(abs({b}), abs({n})), false))"
        )
    }

    /// The same text for two numbers that are close.
    fn rounded(&self) -> String {
        let name = self.quoted();
        let value = match (self.is_fraction(), self.before == self.now) {
            (true, _) => format!(
                "CASE WHEN {name} = 0 OR NOT isfinite({name}::DOUBLE) THEN {name}::DOUBLE::VARCHAR \
                 ELSE format('{{:.8e}}', {name}::DOUBLE)::DOUBLE::VARCHAR END"
            ),
            (false, true) => name.clone(),
            (false, false) => format!("{name}::VARCHAR"),
        };
        format!("{value} AS {name}")
    }

    /// As a text to show.
    fn text(&self, of: &str) -> String {
        format!("left({of}.{}::VARCHAR, {})", self.quoted(), LONGEST + 1)
    }
}

/// With everything in it as in `approval::visible`, because it goes to a terminal.
fn shown(mut table: Table) -> Table {
    let names = [
        &mut table.columns_gone,
        &mut table.columns_new,
        &mut table.key,
        &mut table.columns,
    ];
    for name in names.into_iter().flatten() {
        *name = visible(name);
    }
    for (name, before, now) in &mut table.types {
        for text in [name, before, now] {
            *text = visible(text);
        }
    }
    let values = table.examples.iter_mut().flat_map(|example| {
        let rows = [
            Some(&mut example.key),
            example.before.as_mut(),
            example.now.as_mut(),
        ];
        rows.into_iter().flatten().flatten().flatten()
    });
    for value in values {
        let is_long = value.chars().count() > LONGEST;
        let mut text = visible(&value.chars().take(LONGEST).collect::<String>());
        if is_long {
            text.push('…');
        }
        *value = text;
    }
    table
}
