//! Looks at the data that steps read, without reading all of it: how many rows
//! and columns there are, how large they are, and what the values are like.
//! Only queries of our own run here, never one of the project.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use duckdb::Connection;
use serde::Deserialize;

use super::cost;
use super::kind;
use super::letters;
use super::sample::{self, Sample};
use super::size::Size;
use super::texts;
use super::worker::{self, Sources, name, no_pattern, quote};
use crate::complexity::Basis;
use crate::recipe::is_remote;
use crate::run::{Failure, Source, Step};

/// CSV files up to this size are read whole, and larger ones in pieces.
const WHOLE: u64 = 8_000_000;
/// How much of larger data to look at: this many pieces, spread all over it.
const PIECES: u64 = 32;
/// The size of one piece of a CSV file.
const PIECE_BYTES: u64 = 64 * 1024;
/// The size of one piece of any other data. Fewer rows if they are large.
const PIECE_ROWS: u64 = 2048;
/// How much to keep of the values that were looked at, to try expressions on them, and at
/// least so many rows. All files together have to fit into the memory of this DuckDB, or
/// what is known would depend on which comes last.
const KEPT: f64 = 8e6;
const KEPT_ROWS: f64 = 8_192.0;
/// Each part of a Parquet file that is looked into has to be fetched, so not
/// all of them are.
const PARTS: u64 = 8;
/// Values larger than this, such as pictures, are not looked at.
const LARGE_VALUE: f64 = 1_000.0;
/// How much to fetch of a CSV file on the web. No line can be longer than half.
const WEB_BYTES: u64 = 128 * 1024;
/// Enough for a long line, and few enough to need no more than that.
const WEB_LINES: usize = 1_000;
/// A file on the web up to this size may be fetched whole.
const SMALL: f64 = 1e6;
/// How many files on the web to ask for at the same time.
const MOST_AT_ONCE: usize = 8;
/// A file with more row groups times columns than this is not worth the time.
const MOST_RANGES: usize = 200_000;
/// So many texts, and so much of each, tell how random they look.
const TEXTS: usize = 300;
const LETTERS: usize = 100;
/// How many values divide a sorted column into equal parts, minus one.
const STEPS: usize = 32;

/// What is known about the values of a column.
#[derive(Debug, Clone, Default)]
pub(super) struct Stat {
    /// How many different ones there are.
    pub distinct: Option<f64>,
    /// Which part of the rows has the most common value, at most. `None` if nobody has
    /// looked at these values. Then all of them can be the same.
    pub common: Option<f64>,
    /// Whether they are whole numbers, by their type.
    pub is_whole: bool,
    /// Some of them in order, with as many rows between each two. The first is
    /// the smallest and the last the largest. Dates count as seconds.
    pub points: Option<Arc<[f64]>>,
    /// The mean number of bytes, for texts and lists.
    pub bytes: Option<f64>,
    /// How random texts look, see `letters::noise`. `None` if it is no text.
    pub noise: Option<f64>,
    /// Which part of the texts is longer than `cost::LONGEST`.
    pub huge: Option<f64>,
    /// How many texts are in one list or struct.
    pub texts: Option<f64>,
    /// Which part of the rows has none, from 0 to 1.
    pub empty: Option<f64>,
    /// Set for long lists and texts: how many rows have one of their own. In more rows
    /// than that, the same ones are there again and again.
    pub long_in: Option<f64>,
    /// Where some of the values of a column in a file are.
    pub looked: Option<Arc<Looked>>,
    /// The rows to try things with these values on.
    pub sample: Option<Arc<Sample>>,
}

/// Some values of a column, in a table of the DuckDB that looks at files.
#[derive(Debug)]
pub(super) struct Looked {
    pub table: String,
    /// The column there with the number of each row.
    pub number: &'static str,
    pub rows: f64,
    /// Where these rows are from. All tables with the same have the same rows in the same
    /// order, with other columns.
    pub origin: String,
    pub column: String,
    /// The same value is found all over the table, and not only in one place.
    /// Then these values stand for all others.
    pub is_spread: bool,
    /// Which part of the rows has a longer text than `sample::LONGEST`, and how many times
    /// longer all texts are than the others, on average.
    pub lost: f64,
    pub longer: f64,
    /// How many bytes the longest of the others has.
    pub longest: f64,
}

#[derive(Debug, Clone)]
pub(super) struct Column {
    pub name: String,
    pub kind: String,
    pub stat: Stat,
}

impl Column {
    /// About how many bytes one value takes when it is unpacked.
    pub fn width(&self) -> f64 {
        let fixed = match &self.kind[..] {
            "BOOLEAN" | "TINYINT" | "UTINYINT" => 1.0,
            "SMALLINT" | "USMALLINT" => 2.0,
            "INTEGER" | "UINTEGER" | "DATE" | "FLOAT" => 4.0,
            "HUGEINT" | "UHUGEINT" | "UUID" | "INTERVAL" => 16.0,
            _ => 8.0,
        };
        self.stat.bytes.unwrap_or(fixed)
    }

    /// Keeps the size of a value only where it is not always the same.
    pub fn settle(&mut self) {
        if !self.is_text() && !self.is_nested() {
            self.stat.bytes = None;
        }
    }

    /// Lists, structs and the like. A list of dates is no date.
    fn is_nested(&self) -> bool {
        let kind = &self.kind;
        let is_plain = ["DECIMAL(", "ENUM("]
            .iter()
            .any(|start| kind.starts_with(start) && kind.ends_with(')'));
        !is_plain && kind.contains(['(', '[']) || kind == "VARIANT" || kind == "GEOMETRY"
    }

    fn is_whole_number(&self) -> bool {
        self.kind.ends_with("INT") || self.kind.ends_with("INTEGER")
    }

    /// The SQL that turns a value into a number that keeps the order.
    fn as_number(&self, value: &str) -> Option<String> {
        if self.is_nested() {
            return None;
        }
        let is_number = self.is_whole_number()
            || matches!(&self.kind[..], "FLOAT" | "DOUBLE")
            || self.kind.starts_with("DECIMAL");
        match &self.kind[..] {
            _ if is_number => Some(format!("{value}::DOUBLE")),
            "BOOLEAN" => Some(format!("{value}::INTEGER::DOUBLE")),
            kind if kind == "DATE" || kind.starts_with("TIMESTAMP") => {
                Some(format!("epoch({value})::DOUBLE"))
            }
            _ => None,
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(&self.kind[..], "VARCHAR" | "BLOB" | "JSON")
    }

    /// How many texts are in one value. Of a list, nobody has counted them.
    pub fn texts(&self) -> f64 {
        const SOME_TEXT: f64 = 16.0;
        let named = texts::texts_in(&self.kind);
        let in_list = match self.kind.contains("[]") {
            true => self.width() / SOME_TEXT,
            false => 0.0,
        };
        match self.is_nested() && named > 0.0 {
            true => self.stat.texts.unwrap_or(in_list).max(named),
            false => named.min(1.0),
        }
    }
}

/// Rows of a Parquet file that can be skipped together.
#[derive(Debug, Clone, Default)]
pub(super) struct Group {
    pub rows: f64,
    /// The smallest and the largest value of some columns.
    pub ranges: HashMap<usize, (f64, f64)>,
}

/// Where to find out more about a table.
#[derive(Debug, Clone)]
enum Place {
    Parquet(String),
    /// Also says how many bytes one row takes there.
    Saved(String, f64),
    /// A table with pieces of it. The columns are called `c0`, `c1` and so on.
    Pieces(String),
    Nowhere,
}

/// What a table looks like from the outside.
#[derive(Debug, Clone)]
pub(super) struct Table {
    pub columns: Vec<Column>,
    pub rows: f64,
    /// There are not more than this, as far as the data tells, if `rows` is a guess.
    pub most: f64,
    pub basis: Basis,
    /// The size of a file that has to be read whole, also for one column.
    pub whole: Option<f64>,
    pub groups: Vec<Group>,
    /// Whether reading it opens a file. The result of a step inside another has none.
    pub is_file: bool,
    place: Place,
}

impl Table {
    /// The result of a step that did not run.
    pub fn guessed(columns: Vec<Column>, rows: f64, is_file: bool) -> Self {
        Self {
            is_file,
            columns,
            rows,
            most: rows,
            basis: Basis::Guessed,
            whole: None,
            groups: Vec::new(),
            place: Place::Nowhere,
        }
    }
}

/// What is known about a table, or why nothing is.
pub(super) type Known = Result<Arc<Table>, Failure>;

/// A source as text, to look it up by.
pub(super) fn name_of(source: &Source) -> String {
    format!("{source:?}")
}

/// All files that steps read, by the name of their source.
pub(super) struct Files {
    pub here: BTreeMap<String, File>,
    pub on_web: Vec<(String, Source)>,
}

/// A file on this computer that is ready to be looked at.
pub(super) struct File {
    source: Source,
    /// How DuckDB reads it.
    from: Result<String, Failure>,
    pieces: Result<Option<Cut>, Failure>,
    number: usize,
}

impl Files {
    /// Also gives connections to a DuckDB that cannot reach anything but the
    /// files on this computer.
    pub fn open(steps: &[Step], threads: usize) -> Result<(Self, Vec<Connection>), Failure> {
        let duckdb = worker::open()?;
        let lookers = worker::connect(&duckdb, threads)?;
        let mut sources = Sources {
            duckdb: &duckdb,
            allowed: Vec::new(),
            folders: Vec::new(),
            saved: BTreeMap::new(),
        };
        let mut wanted: BTreeMap<String, &Source> = BTreeMap::new();
        for input in steps.iter().flat_map(|step| &step.inputs) {
            if !matches!(input.source, Source::Step(_)) {
                wanted.insert(name_of(&input.source), &input.source);
            }
        }
        let mut on_web = Vec::new();
        let mut here = BTreeMap::new();
        for (number, (name, source)) in wanted.into_iter().enumerate() {
            match source {
                Source::Csv(address) | Source::Parquet(address) if is_remote(address) => {
                    on_web.push((name, source.clone()));
                }
                _ => {
                    let from = sources.from(source);
                    // Has to happen before the lock.
                    let pieces = match source {
                        Source::Csv(path) => cut(path).map_err(problem),
                        _ => Ok(None),
                    };
                    if let Ok(Some(pieces)) = &pieces {
                        sources.folders.push(quote(&pieces.folder()));
                    }
                    let source = source.clone();
                    let file = File {
                        source,
                        from,
                        pieces,
                        number,
                    };
                    here.insert(name, file);
                }
            }
        }
        let Sources {
            allowed, folders, ..
        } = sources;
        // A saved result can come with the project, and can contain a query.
        // That must not reach anything else, so the lock comes before the first
        // look.
        lock(&duckdb, &allowed, &folders)?;
        Ok((Self { here, on_web }, lookers))
    }
}

impl File {
    pub fn look(self, duckdb: &Connection) -> Result<Table, Failure> {
        let from = self.from?;
        match &self.source {
            Source::Csv(path) => look_at_text(duckdb, path, &from, self.pieces?, self.number),
            Source::Parquet(path) => look_at_parquet(duckdb, path, &from),
            Source::Saved(path) => look_at_saved(duckdb, path, &from),
            _ => Err(Failure::new("this input cannot be judged")),
        }
    }
}

/// What the values of each column are like. A column is looked at once, for all
/// steps that need it.
#[derive(Default)]
pub(super) struct Learned {
    tables: Mutex<HashMap<String, Lesson>>,
    changed: Condvar,
    looks: AtomicUsize,
}

#[derive(Default)]
struct Lesson {
    /// Those whose values were looked at, also if that did not work.
    known: HashMap<usize, Stat>,
    /// Those that a thread looks at now.
    busy: HashSet<usize>,
}

impl Learned {
    /// The table with what the values of these columns are like. What other steps found out
    /// about other columns is left out, because it depends on who came first. Nothing here
    /// looks at the time either, or a busy computer would get other answers.
    pub fn get(
        &self,
        duckdb: &Connection,
        source: &Source,
        table: &Arc<Table>,
        columns: &[usize],
    ) -> Arc<Table> {
        if columns.is_empty() || matches!(table.place, Place::Nowhere) {
            return Arc::clone(table);
        }
        let name = name_of(source);
        let mut tables = self.tables.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let lesson = tables.entry(name.clone()).or_default();
            let missing = columns.iter().filter(|one| !lesson.known.contains_key(one));
            let missing: Vec<usize> = missing.copied().collect();
            if missing.is_empty() {
                let mut table = Table::clone(table);
                for place in columns {
                    if let Some(stat) = lesson.known.get(place) {
                        table.columns[*place].stat = stat.clone();
                    }
                }
                sample::attach(&mut table);
                return Arc::new(table);
            }
            // Others can be looked at while a thread is busy with some of them.
            let missing = missing.into_iter();
            let missing: Vec<usize> = missing.filter(|it| !lesson.busy.contains(it)).collect();
            if missing.is_empty() {
                let waited = self.changed.wait(tables);
                tables = waited.unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            lesson.busy.extend(&missing);
            let look = self.looks.fetch_add(1, Ordering::Relaxed);
            drop(tables);
            let mut learned = Table::clone(table);
            learn_all(duckdb, &mut learned, &missing, look);
            tables = self.tables.lock().unwrap_or_else(PoisonError::into_inner);
            let lesson = tables.entry(name.clone()).or_default();
            for place in &missing {
                let stat = learned.columns[*place].stat.clone();
                lesson.known.insert(*place, stat);
            }
            lesson.busy.retain(|place| !missing.contains(place));
            self.changed.notify_all();
        }
    }
}

fn learn_all(duckdb: &Connection, table: &mut Table, columns: &[usize], look: usize) {
    let looked = format!("looked {look}");
    if learn(duckdb, table, columns, &looked).is_err() {
        // One that cannot be read says nothing about the others.
        for place in columns {
            let looked = format!("looked {look} {place}");
            let _ = learn(duckdb, table, &[*place], &looked);
        }
    }
}

fn problem(error: io::Error) -> Failure {
    Failure::new(error.to_string())
}

/// Asks for several files at the same time, because every answer takes a while.
pub(super) fn look_on_web(
    files: Vec<(String, Source)>,
    found: &(dyn Fn(String, Result<Table, Failure>) + Sync),
) {
    let files = Mutex::new(files.into_iter());
    let next = || files.lock().unwrap_or_else(PoisonError::into_inner).next();
    let look = |(name, source): (String, Source)| {
        let failed = |_| Err(Failure::new("could not look at this file"));
        let table = catch_unwind(AssertUnwindSafe(|| look_at_address(&source)));
        found(name, table.unwrap_or_else(failed));
    };
    // The first one alone, because it can have to install DuckDB's add-on.
    next().into_iter().for_each(look);
    let others = files.lock().unwrap_or_else(PoisonError::into_inner).len();
    std::thread::scope(|scope| {
        for _ in 0..others.min(MOST_AT_ONCE) {
            scope.spawn(|| std::iter::from_fn(next).for_each(look));
        }
    });
}

/// In a DuckDB of its own that reaches only this address, so the one that opens
/// the files on this computer needs no network.
fn look_at_address(source: &Source) -> Result<Table, Failure> {
    let (Source::Csv(address) | Source::Parquet(address)) = source else {
        return Err(Failure::new("this input cannot be judged"));
    };
    let duckdb = worker::open_with_web()?;
    let headers = worker::headers(&duckdb, address)?;
    // Some links work only for fetching, not for asking about the file. Then
    // DuckDB asks for a part of it, and the answer is `bytes 0-1/12345`.
    let part = headers.get("content-range");
    let size = match part {
        Some(part) => part.rsplit('/').next(),
        None => headers.get("content-length").map(String::as_str),
    };
    let size: Option<f64> = size.and_then(|size| size.parse().ok());
    // Without this word, a server sends all of a file when it is asked for a
    // part of it.
    let accepts = headers.get("accept-ranges");
    let sends_parts = part.is_some() || accepts.is_some_and(|unit| unit == "bytes");
    let size = match size {
        Some(size) if sends_parts || size <= SMALL => size,
        _ => {
            return Err(Failure::new(
                "its server does not say how large it is, or only sends all of it",
            ));
        }
    };
    let path = quote(address);
    if matches!(source, Source::Parquet(_)) {
        // One answer about the file and one look at its end are enough.
        duckdb.execute_batch(
            "SET parquet_metadata_cache = true; SET enable_http_metadata_cache = true;",
        )?;
        lock(&duckdb, &[path], &[])?;
        let from = format!(
            "read_parquet({}, hive_partitioning = false)",
            quote(address)
        );
        return look_at_parquet(&duckdb, address, &from);
    }
    // Otherwise it would fetch more than was asked for.
    duckdb.execute_batch("SET threads = 1; SET enable_external_file_cache = false;")?;
    lock(&duckdb, std::slice::from_ref(&path), &[])?;
    look_at_web_text(&duckdb, &path, size)
}

fn lock(duckdb: &Connection, allowed: &[String], folders: &[String]) -> Result<(), Failure> {
    duckdb.execute_batch(&format!(
        "SET allowed_paths = [{}];
         SET allowed_directories = [{}];
         SET memory_limit = '1GB';
         SET enable_external_access = false;
         SET lock_configuration = true;",
        allowed.join(", "),
        folders.join(", ")
    ))?;
    Ok(())
}

pub(super) fn columns(duckdb: &Connection, from: &str) -> Result<Vec<Column>, Failure> {
    let columns: Vec<Column> = duckdb
        .prepare(&format!(
            "SELECT column_name, column_type FROM (DESCRIBE {from})"
        ))?
        .query_map([], |row| {
            Ok(Column {
                name: row.get(0)?,
                kind: row.get(1)?,
                stat: Stat::default(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let kinds = columns
        .iter()
        .map(|column| (&column.name[..], &column.kind[..]));
    kind::check(duckdb, kinds)?;
    Ok(columns)
}

fn count(duckdb: &Connection, from: &str) -> Result<f64, Failure> {
    let sql = format!("SELECT count(*) FROM {from}");
    Ok(duckdb.query_row(&sql, [], |row| row.get(0))?)
}

fn look_at_saved(duckdb: &Connection, path: &Path, from: &str) -> Result<Table, Failure> {
    worker::check_saved(duckdb, from.trim_end_matches(".result"))?;
    let rows = count(duckdb, from)?;
    let bytes = std::fs::metadata(path).map_err(problem)?.len() as f64;
    let mut columns = columns(duckdb, &format!("FROM {from}"))?;
    // Nothing says how large a list is, only how large all of the file is. Texts
    // get a share too, until their values are looked at. An empty file has its
    // size as well.
    let is_open = |column: &Column| column.is_text() || column.is_nested();
    let open = columns.iter().filter(|column| is_open(column)).count();
    if bytes > SMALL && open > 0 {
        let fixed = columns.iter().filter(|column| !is_open(column));
        let fixed: f64 = fixed.map(Column::width).sum();
        let share = (bytes / rows.max(1.0) - fixed) / open as f64;
        for column in columns.iter_mut().filter(|column| column.is_nested()) {
            column.stat.bytes = Some(share.max(8.0));
        }
    }
    Ok(Table {
        columns,
        rows,
        most: rows,
        basis: Basis::Counted,
        whole: None,
        groups: Vec::new(),
        is_file: true,
        place: Place::Saved(from.to_owned(), bytes / rows.max(1.0)),
    })
}

/// It says at its end how many rows it has, and what is in each part. So this
/// reads very little, also from the web.
fn look_at_parquet(duckdb: &Connection, location: &str, from: &str) -> Result<Table, Failure> {
    let mut columns = columns(duckdb, &format!("FROM {from}"))?;
    let path = match is_remote(location) {
        true => quote(location),
        false => quote(&no_pattern(location)),
    };
    // Lists and structs have several of these for one column.
    let owner = "split_part(path_in_schema, ', ', 1)";
    let mut parts = duckdb.prepare(&format!(
        "SELECT {owner}, sum(total_uncompressed_size)::DOUBLE, count(DISTINCT row_group_id),
                max(CASE WHEN dictionary_page_offset > 0 AND data_page_offset > dictionary_page_offset
                         THEN data_page_offset - dictionary_page_offset END)::DOUBLE
         FROM parquet_metadata({path}) GROUP BY ALL"
    ))?;
    let sizes = parts.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            (row.get::<_, f64>(1)?, row.get(2)?, row.get(3)?),
        ))
    })?;
    let sizes = sizes.collect::<Result<HashMap<String, (f64, usize, Option<f64>)>, _>>()?;
    let mut groups = duckdb
        .prepare(&format!(
            "SELECT any_value(row_group_num_rows)::DOUBLE FROM parquet_metadata({path})
             GROUP BY row_group_id ORDER BY row_group_id"
        ))?
        .query_map([], |row| {
            Ok(Group {
                rows: row.get(0)?,
                ranges: HashMap::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let rows = match groups.is_empty() {
        true => count(duckdb, from)?,
        false => groups.iter().map(|group| group.rows).sum(),
    };

    for column in &mut columns {
        let Some((size, parts, words)) = sizes.get(&column.name) else {
            continue;
        };
        let each = size / rows.max(1.0);
        if column.is_text() || column.is_nested() {
            column.stat.bytes = Some(each.max(1.0));
        }
        // Each part starts with a list of its different values, unless there
        // are too many. This is replaced when the values can be looked at.
        if let Some(words) = words {
            let many = 1e6;
            let own = (words / column.width().max(1.0)).max(1.0);
            let parts = if *words > many { *parts as f64 } else { 1.0 };
            column.stat.distinct = Some((own * parts).min(rows.max(1.0)));
        }
    }
    if groups.len() * columns.len() <= MOST_RANGES {
        // Without them, less can be skipped.
        let _ = ranges(duckdb, &path, &columns, &mut groups);
    }
    for (position, column) in columns.iter_mut().enumerate() {
        let known = groups.iter().map(|group| group.ranges.get(&position));
        let Some(known) = known
            .collect::<Option<Vec<_>>>()
            .filter(|all| !all.is_empty())
        else {
            continue;
        };
        let low = known
            .iter()
            .map(|range| range.0)
            .fold(f64::INFINITY, f64::min);
        let high = known
            .iter()
            .map(|range| range.1)
            .fold(f64::NEG_INFINITY, f64::max);
        if column.is_whole_number() {
            let most = high - low + 1.0;
            column.stat.distinct = column.stat.distinct.map(|distinct| distinct.min(most));
        }
        column.stat.points = Some(Arc::from([low, high]));
    }
    Ok(Table {
        columns,
        rows,
        most: rows,
        basis: Basis::Counted,
        whole: None,
        groups,
        is_file: true,
        place: match is_remote(location) {
            true => Place::Nowhere,
            false => Place::Parquet(from.to_owned()),
        },
    })
}

/// The smallest and largest value of each column in each part of a file.
fn ranges(
    duckdb: &Connection,
    path: &str,
    columns: &[Column],
    groups: &mut [Group],
) -> Result<(), Failure> {
    let number = |value: &str| {
        format!("coalesce(TRY_CAST({value} AS DOUBLE), epoch(TRY_CAST({value} AS TIMESTAMP)))")
    };
    let low = number("coalesce(stats_min_value, stats_min)");
    let high = number("coalesce(stats_max_value, stats_max)");
    let mut found = duckdb.prepare(&format!(
        "SELECT row_group_id, path_in_schema, {low} AS low, {high} AS high
         FROM parquet_metadata({path}) WHERE low IS NOT NULL AND high IS NOT NULL"
    ))?;
    let places: HashMap<&str, usize> = columns
        .iter()
        .enumerate()
        .filter(|(_, column)| column.as_number("x").is_some())
        .map(|(position, column)| (&column.name[..], position))
        .collect();
    let mut rows = found.query([])?;
    while let Some(row) = rows.next()? {
        let (group, name): (usize, String) = (row.get(0)?, row.get(1)?);
        let range = (row.get(2)?, row.get(3)?);
        if let (Some(group), Some(place)) = (groups.get_mut(group), places.get(&name[..])) {
            group.ranges.insert(*place, range);
        }
    }
    Ok(())
}

/// Pieces of a large CSV file, each in a file of its own.
struct Cut {
    folder: tempfile::TempDir,
    /// How many rows the whole file has, from its number of line ends.
    rows: f64,
}

impl Cut {
    fn folder(&self) -> String {
        format!("{}/", self.folder.path().to_string_lossy())
    }
}

/// Every folder that was made, to delete those that are left at the end.
static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Has to come before this process is ended early, because the folders are only
/// deleted by themselves when the work on them is done.
pub(super) fn delete_folders() {
    let folders = FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    for folder in folders.iter() {
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// A temporary folder that nobody else on this computer can look into.
fn private_folder() -> io::Result<tempfile::TempDir> {
    let builder = &mut tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let mut folders = FOLDERS.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = builder.tempdir()?;
    folders.push(folder.path().to_owned());
    Ok(folder)
}

/// Cuts pieces out of a large file. They start and end where a line does.
fn cut(path: &str) -> io::Result<Option<Cut>> {
    let bytes = std::fs::metadata(path)?.len();
    if bytes <= WHOLE {
        return Ok(None);
    }
    let folder = private_folder()?;
    let mut file = std::fs::File::open(path)?;
    let mut piece = Vec::new();
    let (mut seen, mut ends) = (0_usize, 0_usize);
    for number in 0..PIECES {
        // So large a file has room for all pieces next to each other.
        file.seek(SeekFrom::Start(
            (bytes - PIECE_BYTES) / (PIECES - 1) * number,
        ))?;
        piece.clear();
        (&mut file).take(PIECE_BYTES).read_to_end(&mut piece)?;
        seen += piece.len();
        let is_end = |byte: &u8| *byte == b'\n';
        ends += piece.iter().filter(|byte| is_end(byte)).count();
        let first = piece.iter().position(is_end);
        let last = piece.iter().rposition(is_end);
        if let (Some(first), Some(last)) = (first, last) {
            let lines = &piece[first + 1..=last.max(first)];
            std::fs::write(folder.path().join(format!("{number}.csv")), lines)?;
        }
    }
    Ok(Some(Cut {
        folder,
        rows: bytes as f64 * ends.max(1) as f64 / seen.max(1) as f64,
    }))
}

/// How DuckDB reads a CSV file, so that it reads pieces of it the same way.
fn dialect(duckdb: &Connection, path: &str) -> Result<String, Failure> {
    let options = duckdb.query_row(
        &format!(
            "SELECT Delimiter, Quote, Escape, Comment, DateFormat, TimestampFormat
             FROM sniff_csv({path})"
        ),
        [],
        |row| {
            let mut text = String::new();
            let names = ["delim", "quote", "escape", "comment"];
            let formats = ["dateformat", "timestampformat"];
            for (place, option) in names.iter().chain(&formats).enumerate() {
                let value: Option<String> = row.get(place)?;
                let value = value.filter(|value| value != "(empty)").unwrap_or_default();
                if !value.is_empty() || !formats.contains(option) {
                    text += &format!(", {option} = {}", quote(&value));
                }
            }
            Ok(text)
        },
    )?;
    Ok(options)
}

fn look_at_text(
    duckdb: &Connection,
    path: &str,
    from: &str,
    pieces: Option<Cut>,
    number: usize,
) -> Result<Table, Failure> {
    let columns = columns(duckdb, &format!("FROM {from}"))?;
    let table = format!("\"pieces {number}\"");
    let names: Vec<String> = (0..columns.len())
        .map(|column| format!("c{column}"))
        .collect();
    let names = names.join(", ");
    let whole = Some(std::fs::metadata(path).map_err(problem)?.len() as f64);
    let Some(pieces) = pieces else {
        let loaded = duckdb.execute_batch(&format!(
            "CREATE TABLE {table} AS
             SELECT * FROM (SELECT 0, * FROM {from}) AS _(piece, {names})"
        ));
        // A mistake in one value matters only to a query that reads it.
        let (rows, place) = match loaded {
            Ok(()) => (count(duckdb, &table)?, Place::Pieces(table)),
            Err(_) => (count(duckdb, from)?, Place::Nowhere),
        };
        return Ok(Table {
            columns,
            rows,
            most: rows,
            basis: Basis::Counted,
            whole,
            groups: Vec::new(),
            is_file: true,
            place,
        });
    };
    let load = || -> Result<(), Failure> {
        let kinds = columns.iter().enumerate();
        let kinds = kinds.map(|(place, column)| format!("'c{place}': {}", quote(&column.kind)));
        let kinds: Vec<String> = kinds.collect();
        duckdb.execute_batch(&format!(
            "CREATE TABLE {table} AS
             SELECT hash(filename) AS piece, * EXCLUDE (filename)
             FROM read_csv({}, auto_detect = false, header = false, ignore_errors = true,
                           hive_partitioning = false, filename = true, columns = {{{}}}{})",
            quote(&format!("{}*.csv", no_pattern(&pieces.folder()))),
            kinds.join(", "),
            dialect(duckdb, &quote(&no_pattern(path)))?
        ))?;
        Ok(())
    };
    // The number of rows is known either way.
    let place = match load() {
        Ok(()) => Place::Pieces(table),
        Err(_) => Place::Nowhere,
    };
    Ok(Table {
        columns,
        rows: pieces.rows,
        most: pieces.rows,
        basis: Basis::Sampled,
        whole,
        groups: Vec::new(),
        is_file: true,
        place,
    })
}

/// Fetches only the first lines of a file on the web, and then looks at those as
/// at a file on this computer.
fn look_at_web_text(web: &Connection, address: &str, size: f64) -> Result<Table, Failure> {
    let line = WEB_BYTES / 2;
    // Nothing separates columns yet, so each line is one text.
    let lines = web
        .prepare(&format!(
            "SELECT coalesce(line, '') FROM read_csv({address}, auto_detect = false, header = false,
                 columns = {{'line': 'VARCHAR'}}, delim = '\u{1}', quote = '', escape = '',
                 hive_partitioning = false, parallel = false, buffer_size = {WEB_BYTES},
                 max_line_size = {line}) LIMIT {WEB_LINES}"
        ))?
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    let text = lines.join("\n") + "\n";
    let folder = private_folder().map_err(problem)?;
    let file = folder.path().join("start.csv");
    std::fs::write(&file, &text).map_err(problem)?;
    let path = file.to_string_lossy();

    let duckdb = worker::open()?;
    let pattern = quote(&no_pattern(&path));
    lock(&duckdb, &[quote(&path), pattern.clone()], &[])?;
    let from = format!("read_csv({pattern}, hive_partitioning = false)");
    let mut table = look_at_text(&duckdb, &path, &from, None, 0)?;
    if text.len() as f64 + 1.0 < size {
        table.rows = (table.rows * size / text.len() as f64).round();
        table.most = table.rows;
        table.basis = Basis::Sampled;
    }
    table.whole = Some(size);
    let all: Vec<usize> = (0..table.columns.len()).collect();
    learn(&duckdb, &mut table, &all, "looked")?;
    table.place = Place::Nowhere;
    for column in &mut table.columns {
        // They are gone with this DuckDB.
        column.stat.looked = None;
    }
    Ok(table)
}

/// What one query says about some values.
#[derive(Debug, Deserialize)]
pub(super) struct Seen {
    pub rows: f64,
    pub filled: f64,
    pub different: f64,
    /// How often the most common one is there, and in how many pieces.
    top: f64,
    spread: f64,
    bytes: Option<f64>,
    /// How many texts and lists are longer than `sample::LONGEST`, the mean of the other
    /// texts, and the longest of the others.
    long: f64,
    short: Option<f64>,
    longest: Option<f64>,
    /// How many are longer than `cost::LONGEST`.
    huge: f64,
    texts: Option<Vec<String>>,
    pub points: Option<Vec<f64>>,
    pub pieces: f64,
    /// Different values in one piece, on average.
    pub piece: Option<f64>,
    /// How many pairs of rows have the same value, and how many of them are in one piece.
    pairs: f64,
    near: f64,
}

impl Seen {
    /// See `Looked::is_spread`.
    pub fn is_spread(&self) -> bool {
        /// So many pairs are no chance.
        const ENOUGH: f64 = 30.0;
        // If each row has any value, this part of the pairs is in one piece.
        let is_near = self.near * self.pieces > 4.0 * self.pairs;
        self.pieces < 2.0
            || self.different < 0.5 * self.pieces * self.piece.unwrap_or(0.0)
            || (self.pairs >= ENOUGH && !is_near)
    }

    /// `Stat::common`, if there are so many different values in all `rows`.
    pub fn common(&self, distinct: f64, rows: f64) -> f64 {
        /// A value in fewer pieces than this can be there because its neighbours have the
        /// same, and not because it is common.
        const FEW_PIECES: f64 = 4.0;
        let distinct = distinct.max(1.0);
        if self.rows >= rows {
            return (self.top / self.rows.max(1.0)).max(1.0 / distinct).min(1.0);
        }
        let each = self.filled / distinct;
        let is_common =
            self.top > 5.0 + 4.0 * each && (self.is_spread() || self.spread >= FEW_PIECES);
        // If all are different in very few rows, that says little.
        let times = if self.top <= 1.0 { 1.0 } else { 4.0 };
        let least = f64::max(times / distinct, 9.0 / self.filled.powi(2).max(1.0));
        match is_common || self.different <= 1.0 {
            true => (self.top / self.rows.max(1.0)).max(1.0 / distinct),
            false => least,
        }
        .min(1.0)
    }
}

/// Finds out how many texts of the large columns are longer than others that fit into a
/// block of a result. Only their lengths count, and in a few places.
fn learn_lengths(duckdb: &Connection, table: &mut Table, columns: &[usize]) {
    const PLACES: u64 = 4;
    const ROWS: u64 = 512;
    let is_long = |place: &usize| {
        let column = &table.columns[*place];
        column.is_text() && column.width() > LARGE_VALUE && column.width() <= cost::LONGEST
    };
    let wanted: Vec<usize> = columns.iter().copied().filter(is_long).collect();
    let starts = match table.groups.len() as u64 {
        0 | 1 => (0..PLACES)
            .map(|n| n * (table.rows as u64 / PLACES))
            .collect(),
        parts => {
            let all = table.groups.iter().scan(0, |start, group| {
                *start += group.rows as u64;
                Some(*start - group.rows as u64)
            });
            let all: Vec<u64> = all.collect();
            let some = (0..PLACES.min(parts)).map(|n| n * (parts - 1) / (PLACES.min(parts) - 1));
            some.map(|part| all[part as usize]).collect::<Vec<_>>()
        }
    };
    let pieces: Vec<(u64, u64)> = starts.into_iter().map(|start| (start, ROWS)).collect();
    for place in wanted {
        let theirs = name(&table.columns[place].name);
        let from = match &table.place {
            Place::Nowhere => return,
            Place::Pieces(from) => format!("SELECT 0, c{place} FROM {from}"),
            Place::Parquet(from) => {
                let from = format!("{}, file_row_number = true)", from.trim_end_matches(')'));
                pick(&from, "file_row_number", &pieces, &theirs)
            }
            Place::Saved(from, _) => pick(from, "rowid", &pieces, &theirs),
        };
        let sql = format!(
            "SELECT count(*) FILTER (strlen(v::VARCHAR) > {}) / count(*) FROM ({from}) AS _(piece, v)",
            cost::LONGEST
        );
        let part: Option<f64> = duckdb.query_row(&sql, [], |row| row.get(0)).ok().flatten();
        table.columns[place].stat.huge = part;
    }
}

/// Looks at some rows, and keeps them in a table called `looked`.
fn learn(
    duckdb: &Connection,
    table: &mut Table,
    columns: &[usize],
    looked: &str,
) -> Result<(), Failure> {
    learn_lengths(duckdb, table, columns);
    // All of the large ones are different, more or less.
    let is_small = |place: &usize| table.columns[*place].width() <= LARGE_VALUE;
    let wanted: Vec<usize> = columns.iter().copied().filter(is_small).collect();
    if wanted.is_empty() {
        return Ok(());
    }
    let names = wanted.iter().map(|place| format!("c{place}"));
    let names = names.collect::<Vec<_>>().join(", ");
    let theirs = wanted.iter().map(|place| name(&table.columns[*place].name));
    let theirs = theirs.collect::<Vec<_>>().join(", ");
    let widths = table.columns.iter().map(Column::width);
    let each: f64 = widths.filter(|width| *width <= LARGE_VALUE).sum();
    let (rows_of, origin) = match &table.place {
        Place::Nowhere => return Ok(()),
        Place::Pieces(pieces) => (None, pieces.clone()),
        Place::Parquet(from) => {
            let numbered = format!("{}, file_row_number = true)", from.trim_end_matches(')'));
            // The same rows for all columns, whichever are wanted.
            let pieces = pieces(&table.groups, table.rows, rows_in_piece(each));
            let rows = pick(&numbered, "file_row_number", &pieces, &theirs);
            (Some(rows), from.clone())
        }
        Place::Saved(from, each) => {
            let pieces = pieces(&[], table.rows, rows_in_piece(*each));
            (Some(pick(from, "rowid", &pieces, &theirs)), from.clone())
        }
    };
    let is_ours = rows_of.is_some();
    let (all, kept) = match rows_of {
        None => (origin.clone(), origin.clone()),
        Some(rows) => {
            let all = format!("\"all {looked}\"");
            duckdb.execute_batch(&format!(
                "CREATE TABLE {all} AS SELECT * FROM ({rows}) AS _(piece, {names})"
            ))?;
            (all, format!("\"{looked}\""))
        }
    };
    let seen_rows = count(duckdb, &all)?;
    // Without any, these rows say nothing about the others.
    for place in wanted.iter().copied().filter(|_| seen_rows >= 1.0) {
        let column = &mut table.columns[place];
        // The other columns can still work.
        let Ok(seen) = ask(duckdb, &all, &format!("c{place}"), column) else {
            continue;
        };
        let empty = 1.0 - seen.filled / seen_rows;
        let rows = table.rows * (1.0 - empty);
        let mut distinct = distinct(rows, seen.filled, seen.different, seen.piece, seen.pieces);
        if let (true, Some([low, .., high])) = (column.is_whole_number(), seen.points.as_deref()) {
            // The pieces can miss the smallest and the largest.
            distinct = distinct.min((high - low + 1.0) * 1.05);
        }
        let distinct = distinct.max(1.0);
        let bytes = seen.bytes.filter(|_| column.is_text());
        let points = from_ranges(&table.groups, place).or(seen.points.as_deref().map(Arc::from));
        let texts = seen.texts.as_deref();
        column.stat = Stat {
            long_in: column.stat.long_in,
            distinct: Some(distinct),
            common: Some(seen.common(distinct, table.rows)),
            is_whole: column.is_whole_number(),
            points,
            bytes: bytes.or(column.stat.bytes),
            texts: None,
            huge: column.is_text().then_some(seen.huge / seen_rows),
            noise: texts.and_then(|texts| letters::noise(texts.iter().map(|text| &text[..]))),
            empty: Some(empty),
            looked: Some(Arc::new(Looked {
                table: kept.clone(),
                number: if is_ours { "nr" } else { "rowid" },
                rows: seen_rows,
                origin: origin.clone(),
                column: format!("c{place}"),
                is_spread: seen.is_spread(),
                lost: seen.long / seen_rows,
                longer: match (seen.bytes, seen.short) {
                    (Some(all), Some(short)) => (all / short.max(1.0)).max(1.0),
                    _ => 1.0,
                },
                longest: seen.longest.unwrap_or(Size::SMALL.most),
            })),
            sample: None,
        };
    }
    if is_ours {
        let rows = (KEPT / each.max(1.0)).max(KEPT_ROWS);
        // Not each second one, or all could be even.
        let every = (seen_rows / rows).ceil().max(1.0);
        duckdb.execute_batch(&format!(
            "CREATE TABLE {kept} AS
             SELECT rowid AS nr, piece, {names} FROM {all} WHERE hash(rowid, 1) % {every} = 0;
             DROP TABLE {all};"
        ))?;
        let kept_rows = count(duckdb, &kept)?;
        for place in wanted {
            let looked = table.columns[place].stat.looked.as_mut();
            if let Some(looked) = looked.and_then(Arc::get_mut) {
                looked.rows = kept_rows;
            }
        }
    }
    Ok(())
}

/// If the rows of a file are in the order of a column, the ranges of its parts
/// say more than some of its values.
fn from_ranges(groups: &[Group], column: usize) -> Option<Arc<[f64]>> {
    /// The parts count as at least so many values, with the same distance.
    const INSIDE: usize = 9;
    const VALUES: usize = 1_000;
    let inside = INSIDE.max(VALUES / groups.len().max(1));
    if groups.len() < 2 {
        return None;
    }
    let mut values = Vec::new();
    let mut widths = 0.0;
    for group in groups {
        let (low, high) = group.ranges.get(&column)?;
        widths += high - low;
        for step in 0..inside {
            let value = low + (high - low) * step as f64 / (inside - 1) as f64;
            values.push((value, group.rows / inside as f64));
        }
    }
    values.sort_by(|one, other| one.0.total_cmp(&other.0));
    let (first, last) = (values.first()?.0, values.last()?.0);
    // Of two or three, none may begin before the one before it ends.
    let ranges = groups.iter().map(|group| group.ranges[&column]);
    let mut pairs = ranges.clone().zip(ranges.skip(1));
    let is_in_order = widths < (last - first) * groups.len() as f64 / 4.0;
    if !is_in_order && !pairs.all(|(one, next)| one.1 <= next.0) {
        return None;
    }
    let all: f64 = values.iter().map(|(_, rows)| rows).sum();
    let (mut points, mut seen) = (Vec::new(), 0.0);
    for (value, rows) in &values {
        seen += rows;
        while points.len() <= STEPS && seen >= all * points.len() as f64 / STEPS as f64 {
            points.push(*value);
        }
    }
    *points.last_mut()? = last;
    Some(Arc::from(points))
}

/// All pieces together take up to 64 MB, unless there are very many columns. Fewer
/// rows would say too little.
fn rows_in_piece(bytes_of_row: f64) -> u64 {
    ((64e6 / PIECES as f64 / bytes_of_row.max(1.0)) as u64).clamp(64, PIECE_ROWS)
}

/// Where the pieces to look at are: their first row, and how many there are.
fn pieces(groups: &[Group], rows: f64, in_piece: u64) -> Vec<(u64, u64)> {
    let rows = rows as u64;
    if rows <= PIECES * in_piece {
        return vec![(0, rows)];
    }
    if groups.len() < 2 {
        let step = (rows - in_piece) / (PIECES - 1);
        return (0..PIECES).map(|n| (n * step, in_piece)).collect();
    }
    let mut start = 0;
    let starts = groups.iter().map(|group| {
        start += group.rows as u64;
        (start - group.rows as u64, group.rows as u64)
    });
    let starts: Vec<(u64, u64)> = starts.collect();
    let parts = PARTS.min(starts.len() as u64);
    let in_each = PIECES / parts;
    let mut pieces = Vec::new();
    for part in 0..parts {
        let last = starts.len() as u64 - 1;
        let (start, rows) = starts[(part * last / (parts - 1)) as usize];
        // Near the start of the part, because everything before a row has to be
        // read to get there.
        let step = (rows / 4 / in_each).max(in_piece);
        let inside = (0..in_each).map(|n| n * step).filter(|from| *from < rows);
        pieces.extend(inside.map(|from| (start + from, in_piece.min(rows - from))));
    }
    pieces
}

/// A query for these rows, with the number of their piece in front.
fn pick(from: &str, row: &str, pieces: &[(u64, u64)], columns: &str) -> String {
    let mut number = "CASE".to_owned();
    let mut ranges = Vec::new();
    for (place, (first, rows)) in pieces.iter().enumerate() {
        let last = first + rows.saturating_sub(1);
        number += &format!(" WHEN {row} <= {last} THEN {place}");
        ranges.push(format!("{row} BETWEEN {first} AND {last}"));
    }
    format!(
        "SELECT {number} END, {columns} FROM {from} WHERE {}",
        ranges.join(" OR ")
    )
}

/// What the values of a column or an expression in `from` are like. `from` also has the
/// piece that a row is from.
pub(super) fn ask(
    duckdb: &Connection,
    from: &str,
    value: &str,
    column: &Column,
) -> Result<Seen, Failure> {
    let points = column.as_number(value).map_or("NULL".to_owned(), |number| {
        let steps: Vec<String> = (0..=STEPS)
            .map(|step| (step as f64 / STEPS as f64).to_string())
            .collect();
        format!(
            "(SELECT quantile_disc(v, [{}]) FROM (SELECT {number} AS v FROM {from}) WHERE isfinite(v))",
            steps.join(", ")
        )
    });
    // From everywhere, but the same ones each time, so that the answer is the same.
    let size = format!("strlen({value}::VARCHAR)");
    let of = |what: &str| format!("(SELECT {what} FROM {from})");
    let most = sample::LONGEST;
    // The value of an enum can be any text, and a list can be long without one.
    let (long, longest) = match column.as_number(value) {
        Some(_) => ("0".to_owned(), "NULL".to_owned()),
        None => (
            of(&format!("count(*) FILTER ({size} > {most})")),
            of(&format!("max({size}) FILTER ({size} <= {most})")),
        ),
    };
    let (bytes, huge, short, texts) = match column.is_text() {
        true => (
            of(&format!("avg({size})")),
            of(&format!("count(*) FILTER ({size} > {})", cost::LONGEST)),
            of(&format!("avg({size}) FILTER ({size} <= {most})")),
            format!(
                "(SELECT list(v) FROM (SELECT left({value}::VARCHAR, {LETTERS}) AS v,
                                                  row_number() OVER () AS place,
                                                  count(*) OVER () AS rows
                                           FROM {from})
                      WHERE v IS NOT NULL AND (place - 1) % (rows // {TEXTS} + 1) = 0)"
            ),
        ),
        false => ["NULL", "0", "NULL", "NULL"].map(str::to_owned).into(),
    };
    // Whether two values are the same shows in their hash, which is shorter than a text.
    let json: String = duckdb.query_row(
        &format!(
            "WITH one AS MATERIALIZED (
                      SELECT hash({value}) AS v, piece, count(*) AS n
                      FROM {from} WHERE {value} IS NOT NULL GROUP BY ALL),
                  pieces AS (SELECT count(*) AS different FROM one GROUP BY piece),
                  each AS (SELECT sum(n) AS n, count(*) AS pieces, sum(n * (n - 1) / 2) AS near FROM one GROUP BY v)
             SELECT to_json({{
                 rows: (SELECT count(*) FROM {from})::DOUBLE,
                 filled: (SELECT coalesce(sum(n), 0) FROM one)::DOUBLE,
                 different: count(*)::DOUBLE,
                 top: coalesce(max(n), 0)::DOUBLE,
                 spread: coalesce(arg_max(pieces, (n, pieces)), 0)::DOUBLE,
                 bytes: {bytes}::DOUBLE,
                 long: {long}::DOUBLE,
                 huge: {huge}::DOUBLE,
                 short: {short}::DOUBLE,
                 longest: {longest}::DOUBLE,
                 texts: {texts}::VARCHAR[],
                 points: {points}::DOUBLE[],
                 pieces: (SELECT count(DISTINCT piece) FROM {from})::DOUBLE,
                 piece: (SELECT avg(different) FROM pieces)::DOUBLE,
                 pairs: coalesce(sum(n::DOUBLE * (n - 1) / 2), 0)::DOUBLE,
                 near: coalesce(sum(near), 0)::DOUBLE
             }})::VARCHAR FROM each"
        ),
        [],
        |row| row.get(0),
    )?;
    serde_json::from_str(&json).map_err(|error| Failure::new(error.to_string()))
}

/// How many different values all rows have, when `seen` of them have `found`
/// and one piece has `piece` on average.
pub(super) fn distinct(rows: f64, seen: f64, found: f64, piece: Option<f64>, pieces: f64) -> f64 {
    if seen >= rows || found <= 1.0 {
        return found;
    }
    // If any row can have any value, this many of them show up.
    let show_up = |all: f64, seen: f64| all * -f64::exp_m1(-seen / all);
    let (mut below, mut above) = (found, rows);
    for _ in 0..60 {
        let middle = f64::sqrt(below * above);
        match show_up(middle, seen) < found {
            true => below = middle,
            false => above = middle,
        }
    }
    let Some(piece) = piece.filter(|_| pieces >= 2.0) else {
        return above;
    };
    if piece >= 0.8 * show_up(above, seen / pieces) {
        return above;
    }
    // Otherwise values are close to their equals, or a few are much more common
    // than others. Then new ones keep coming at the rate seen so far.
    let rate = ((found / piece.max(1.0)).ln() / pieces.ln()).clamp(0.0, 1.0);
    (found * (rows / seen).powf(rate)).min(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_does_not_wait_for_another() {
        let duckdb = Connection::open_in_memory().expect("open");
        let made = "CREATE TABLE t AS SELECT i AS a, i % 7 AS b FROM range(1000) _(i)";
        duckdb.execute_batch(made).expect("made");
        let table = Table {
            columns: columns(&duckdb, "t").expect("columns"),
            rows: 1000.0,
            place: Place::Saved("t".to_owned(), 16.0),
            ..Table::guessed(Vec::new(), 0.0, true)
        };
        let source = Source::Saved(PathBuf::from("t"));
        let learned = Learned::default();
        let busy = Lesson {
            busy: HashSet::from([0]),
            ..Lesson::default()
        };
        let lessons = HashMap::from([(name_of(&source), busy)]);
        *learned.tables.lock().expect("lock") = lessons;

        let table = learned.get(&duckdb, &source, &Arc::new(table), &[1]);
        assert_eq!(table.columns[1].stat.distinct, Some(7.0));
    }

    /// Takes `pieces` pieces of 2,048 out of a million rows, as `learn` does.
    fn guess(value: impl Fn(u64) -> u64) -> f64 {
        let rows = 1_000_000;
        let all = pieces(&[], rows as f64, PIECE_ROWS);
        let mut found = std::collections::HashSet::new();
        let mut in_pieces = 0;
        for (first, count) in &all {
            let piece: std::collections::HashSet<u64> =
                (*first..first + count).map(&value).collect();
            in_pieces += piece.len();
            found.extend(piece);
        }
        let seen = all.iter().map(|(_, rows)| rows).sum::<u64>();
        let piece = in_pieces as f64 / all.len() as f64;
        distinct(
            rows as f64,
            seen as f64,
            found.len() as f64,
            Some(piece),
            all.len() as f64,
        )
    }

    /// Mixes the bits, so that neighbours have nothing in common.
    fn random(row: u64) -> u64 {
        let mut x = row.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    #[test]
    fn different_values_are_estimated_from_pieces() {
        for (what, guessed, right) in [
            ("a number of its own", guess(|row| row), 1e6),
            ("one of seven", guess(|row| random(row) % 7), 7.0),
            ("one of 1,000", guess(|row| random(row) % 1_000), 1e3),
            ("one of 100,000", guess(|row| random(row) % 100_000), 1e5),
            ("four rows in a row", guess(|row| row / 4), 250e3),
            ("a thousand rows in a row", guess(|row| row / 1_000), 1e3),
        ] {
            let times = guessed / right;
            assert!((0.5..2.0).contains(&times), "{what}: {guessed}");
        }
    }
}
