//! Finds out how much each SQL step has to do, without running any of them.
//!
//! First it looks at the files: how many rows and columns, and how large. Then a
//! second DuckDB, which cannot reach any file, plans each query. It gets empty
//! stand-ins that only have the right columns and say that they have as many
//! rows.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use duckdb::Connection;

use super::plan::{self, STAND_IN};
use super::worker::{self, Sources, no_pattern, quote};
use crate::complexity::{Basis, Work};
use crate::run::{Failure, Source, Step};

/// Enough for a plan as deep as DuckDB makes it.
const STACK_BYTES: usize = 64 * 1024 * 1024;

/// CSV files up to this size are counted, and larger ones estimated.
const COUNTED: u64 = 8_000_000;
/// How much of a large CSV file to look at: this many pieces of this size.
const PIECES: u64 = 32;
const PIECE: u64 = 64 * 1024;

/// What a table looks like from the outside.
#[derive(Debug, Clone)]
struct Table {
    /// The name and type of each.
    columns: Vec<(String, String)>,
    rows: f64,
    basis: Basis,
    bytes: f64,
}

/// Answers for each step in turn. They come in run order, and an input can be
/// the result of an earlier one, which is then an estimate too.
pub(super) fn weigh(steps: &[Step], tell: &(dyn Fn(usize, Result<Work, Failure>) + Sync)) {
    std::thread::scope(|scope| {
        let work = || match start(steps) {
            Ok((duckdb, files)) => each(&duckdb, steps, files, tell),
            Err(failure) => {
                for index in 0..steps.len() {
                    tell(index, Err(failure.clone()));
                }
            }
        };
        let thread = std::thread::Builder::new().stack_size(STACK_BYTES);
        // If this fails there is no answer, and the engine says so.
        let _ = thread
            .spawn_scoped(scope, work)
            .map(std::thread::ScopedJoinHandle::join);
    });
}

/// How long to think about one step. DuckDB calculates a number such as the one
/// after `LIMIT` while it plans, and nothing can interrupt that.
const PATIENCE: Duration = Duration::from_secs(10);

/// Ends the worker when a step takes too long. The engine then asks again
/// without that step.
struct Clock(Arc<Mutex<(usize, Instant)>>);

impl Clock {
    fn start() -> Self {
        let now = Arc::new(Mutex::new((0, Instant::now())));
        let watched = Arc::clone(&now);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let Ok(now) = watched.lock() else { return };
                if now.1.elapsed() > PATIENCE {
                    let message = "it takes too long to find out what this does";
                    worker::tell(now.0, Err(Failure::new(message)));
                    std::process::exit(1);
                }
            }
        });
        Self(now)
    }

    fn next(&self, step: usize) {
        if let Ok(mut now) = self.0.lock() {
            *now = (step, Instant::now());
        }
    }
}

type Files = HashMap<String, Result<Table, Failure>>;

/// A source as text, to look it up by.
fn name_of(source: &Source) -> String {
    match source {
        Source::Step(name) => format!("step {name}"),
        other => format!("{other:?}"),
    }
}

/// Looks at all files, and gives a DuckDB that cannot reach any.
fn start(steps: &[Step]) -> Result<(Connection, Files), Failure> {
    let files = look_at_files(steps)?;
    let duckdb = worker::open()?;
    // Two parts of the optimizer calculate everything that does not depend on
    // the data, and that can be the whole work of a query.
    duckdb.execute_batch(
        "SET disabled_optimizers = 'expression_rewriter,statistics_propagation';
         SET memory_limit = '1GB';
         SET enable_external_access = false;
         SET lock_configuration = true;",
    )?;
    Ok((duckdb, files))
}

fn look_at_files(steps: &[Step]) -> Result<Files, Failure> {
    let duckdb = worker::open()?;
    let mut sources = Sources {
        duckdb: &duckdb,
        allowed: Vec::new(),
        folders: Vec::new(),
        saved: BTreeMap::new(),
    };
    let mut found = BTreeMap::new();
    for input in steps.iter().flat_map(|step| &step.inputs) {
        let name = name_of(&input.source);
        if !matches!(input.source, Source::Step(_)) && !found.contains_key(&name) {
            found.insert(name, (&input.source, sources.from(&input.source)));
        }
    }
    // A saved result can come with the project, and can contain a query. That
    // must not reach anything else, so the lock comes before the first look.
    duckdb.execute_batch(&format!(
        "SET allowed_paths = [{}];
         SET enable_external_access = false;
         SET lock_configuration = true;",
        sources.allowed.join(", ")
    ))?;
    let look = |(name, (source, from)): (String, (&Source, Result<String, Failure>))| {
        let table = from.and_then(|from| look(&duckdb, source, &from));
        (name, table)
    };
    Ok(found.into_iter().map(look).collect())
}

fn each(
    duckdb: &Connection,
    steps: &[Step],
    mut known: Files,
    tell: &dyn Fn(usize, Result<Work, Failure>),
) {
    let clock = Clock::start();
    for (index, step) in steps.iter().enumerate() {
        clock.next(index);
        let schema = format!("\"weigh {index}\"");
        let result = one(duckdb, step, &schema, &known);
        let (work, table) = match result {
            Ok((work, table)) => (Ok(work), Ok(table)),
            Err(failure) => (Err(failure.clone()), Err(failure)),
        };
        // A step that can get its input from several others is there once for
        // each. Whoever reads it has to expect the largest result.
        let name = name_of(&Source::Step(step.name.clone()));
        let size = |table: &Result<Table, Failure>| table.as_ref().map_or(0.0, |table| table.rows);
        if known.get(&name).is_none_or(|old| size(old) < size(&table)) {
            known.insert(name, table);
        }
        tell(index, work);
    }
}

/// What one step does, and what comes out.
fn one(
    duckdb: &Connection,
    step: &Step,
    schema: &str,
    known: &Files,
) -> Result<(Work, Table), Failure> {
    let mut inputs = Vec::new();
    let mut taken = HashSet::new();
    let mut text = format!("CREATE SCHEMA {schema};\n");
    for input in &step.inputs {
        let missing = || Err(Failure::new("one of its inputs is not known"));
        let table = known.get(&name_of(&input.source)).cloned();
        let table = table.unwrap_or_else(missing)?;
        // An estimate can be far too high, and DuckDB counts in whole numbers.
        let mut stand_in = table.rows.clamp(1.0, 1e15) as u64;
        while !taken.insert(stand_in) {
            stand_in += 1;
        }
        let types = table
            .columns
            .iter()
            .map(|(_, kind)| format!("NULL::{kind}"));
        let types: Vec<String> = types.collect();
        let names = table.columns.iter().map(|(name, _)| worker::name(name));
        let names: Vec<String> = names.collect();
        text += &format!(
            "CREATE VIEW {schema}.\"{}\" AS FROM {STAND_IN}({}, num_rows = {stand_in}) AS _({});\n",
            input.name,
            types.join(", "),
            names.join(", ")
        );
        inputs.push((table, stand_in));
    }
    duckdb.execute_batch(&text)?;
    // A view cannot write, and finds its tables in its own schema.
    let result = format!("{schema}.\"the result\"");
    duckdb.execute_batch(&format!("CREATE VIEW {result} AS\n{}\n;", step.sql))?;
    let columns = columns(duckdb, &format!("FROM {result}"))?;
    let json: String =
        duckdb.query_row(&format!("EXPLAIN (FORMAT json) FROM {result}"), [], |row| {
            row.get(1)
        })?;
    let tables: Vec<plan::Table> = inputs
        .iter()
        .map(|(table, stand_in)| plan::Table {
            stand_in: *stand_in,
            rows: table.rows,
            columns: table.columns.len(),
            bytes: table.bytes,
        })
        .collect();
    let plan = plan::read(&json, &tables)
        .map_err(|error| Failure::new(format!("could not read DuckDB's plan: {error}")))?;

    let largest = inputs
        .iter()
        .map(|(table, _)| table)
        .max_by(|one, other| one.rows.total_cmp(&other.rows));
    let work = Work {
        rows: inputs.iter().fold(0.0, |sum, (table, _)| sum + table.rows),
        columns: largest.map_or(0, |table| table.columns.len()),
        basis: inputs
            .iter()
            .map(|(table, _)| table.basis)
            .max()
            .unwrap_or_default(),
        parts: plan.parts,
        open: plan.open,
    };
    let table = Table {
        bytes: plan.rows * width(&columns),
        columns,
        rows: plan.rows,
        basis: Basis::Guessed,
    };
    Ok((work, table))
}

fn columns(duckdb: &Connection, from: &str) -> Result<Vec<(String, String)>, Failure> {
    let columns = duckdb
        .prepare(&format!(
            "SELECT column_name, column_type FROM (DESCRIBE {from})"
        ))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(columns)
}

/// About how many bytes one row takes when it is unpacked.
fn width(columns: &[(String, String)]) -> f64 {
    let width = |kind: &str| match kind {
        "BOOLEAN" | "TINYINT" | "UTINYINT" => 1.0,
        "SMALLINT" | "USMALLINT" => 2.0,
        "INTEGER" | "UINTEGER" | "DATE" | "FLOAT" => 4.0,
        "HUGEINT" | "UHUGEINT" | "UUID" | "INTERVAL" => 16.0,
        // Nobody knows how long a text is.
        _ => 8.0,
    };
    columns.iter().map(|(_, kind)| width(kind)).sum()
}

/// Looks at a file without reading all of it.
fn look(duckdb: &Connection, source: &Source, from: &str) -> Result<Table, Failure> {
    if matches!(source, Source::Saved(_)) {
        let database = from.trim_end_matches(".result").trim_matches('"');
        let is_table: bool = duckdb.query_row(
            "SELECT count(*) = 1 FROM duckdb_tables()
             WHERE database_name = ? AND schema_name = 'main' AND table_name = 'result'",
            [database],
            |row| row.get(0),
        )?;
        if !is_table {
            return Err(Failure::new("this saved result is not a table"));
        }
    }
    let columns = columns(duckdb, &format!("FROM {from}"))?;
    let count = || {
        duckdb.query_row(&format!("SELECT count(*) FROM {from}"), [], |row| {
            row.get(0)
        })
    };
    let unpacked = |rows: f64| rows * width(&columns);
    let size = |path: &str| -> Result<u64, Failure> {
        let file = std::fs::metadata(path).map_err(|error| Failure::new(error.to_string()))?;
        Ok(file.len())
    };
    let (rows, basis, bytes) = match source {
        Source::Csv(path) => {
            let bytes = size(path)?;
            if bytes <= COUNTED {
                (count()?, Basis::Counted, bytes as f64)
            } else {
                let lines = lines(path, bytes).map_err(|error| Failure::new(error.to_string()))?;
                (lines, Basis::Sampled, bytes as f64)
            }
        }
        Source::Parquet(path) => {
            // It says at its end how many rows it has.
            let path = quote(&no_pattern(path));
            let rows = count()?;
            let stored: Option<f64> = duckdb.query_row(
                &format!(
                    "SELECT sum(total_uncompressed_size)::DOUBLE FROM parquet_metadata({path})"
                ),
                [],
                |row| row.get(0),
            )?;
            // Repeated values are stored once, but each counts as work.
            (
                rows,
                Basis::Counted,
                unpacked(rows).max(stored.unwrap_or(0.0)),
            )
        }
        Source::Saved(path) => {
            let rows = count()?;
            let stored = size(&path.to_string_lossy())? as f64;
            // Empty space in a small file is not work.
            let stored = if stored > 1e6 { stored } else { 0.0 };
            (rows, Basis::Counted, unpacked(rows).max(stored))
        }
        _ => return Err(Failure::new("this input cannot be judged")),
    };
    Ok(Table {
        columns,
        rows,
        basis,
        bytes,
    })
}

/// Estimates how many lines a large file has, from pieces all over it.
fn lines(path: &str, bytes: u64) -> io::Result<f64> {
    let mut file = File::open(path)?;
    let mut piece = Vec::new();
    let (mut seen, mut ends) = (0_usize, 0_usize);
    for number in 0..PIECES {
        // So large a file has room for all pieces next to each other.
        file.seek(SeekFrom::Start((bytes - PIECE) / (PIECES - 1) * number))?;
        piece.clear();
        (&mut file).take(PIECE).read_to_end(&mut piece)?;
        seen += piece.len();
        ends += piece.iter().filter(|byte| **byte == b'\n').count();
    }
    Ok(bytes as f64 * ends.max(1) as f64 / seen.max(1) as f64)
}
