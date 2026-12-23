//! Finds out how much each SQL step has to do, without running any of them.
//!
//! First it looks at the files: how many rows and columns, how large, and what
//! the values are like. Then a second DuckDB, which cannot reach any file, makes
//! two plans for each query. One is over empty tables. It tells which columns
//! the query needs, and what it filters. The other one gets stand-ins that say
//! they have as many rows as the real tables. It tells how the rows are joined
//! and grouped.

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use duckdb::Connection;

use super::cost;
use super::guess::{Words, find};
use super::look::{self, Column, Table, Tables};
use super::plan::{self, Input, STAND_IN, Scan};
use super::worker;
use crate::complexity::{Amount, Basis, Growth, Kind, Part, Work};
use crate::run::{Failure, Step};

/// Enough for a plan as deep as DuckDB makes it.
const STACK_BYTES: usize = 64 * 1024 * 1024;

/// What the values are like is found out for this many columns of a table.
const MOST_COLUMNS: usize = 100;

/// Answers for each step in turn. They come in run order, and an input can be
/// the result of an earlier one, which is then an estimate too.
pub(super) fn weigh(steps: &[Step], tell: &(dyn Fn(usize, Result<Work, Failure>) + Sync)) {
    std::thread::scope(|scope| {
        let work = || match start(steps) {
            Ok((duckdb, tables)) => each(&duckdb, steps, tables, tell),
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

/// How much of that may go into looking at values. What is not known by then
/// makes the estimate rougher, but there is one.
const LOOK: Duration = Duration::from_secs(4);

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

/// Looks at all files, and gives a DuckDB that cannot reach any.
fn start(steps: &[Step]) -> Result<(Connection, Tables), Failure> {
    let tables = Tables::look(steps)?;
    let duckdb = worker::open()?;
    // Two parts of the optimizer calculate everything that does not depend on
    // the data, and that can be the whole work of a query.
    duckdb.execute_batch(
        "SET disabled_optimizers = 'expression_rewriter,statistics_propagation';
         SET memory_limit = '1GB';
         SET enable_external_access = false;
         SET lock_configuration = true;",
    )?;
    Ok((duckdb, tables))
}

fn each(
    duckdb: &Connection,
    steps: &[Step],
    mut tables: Tables,
    tell: &dyn Fn(usize, Result<Work, Failure>),
) {
    let clock = Clock::start();
    for (index, step) in steps.iter().enumerate() {
        clock.next(index);
        let (work, table) = match one(duckdb, step, index, &mut tables) {
            Ok((work, table)) => (Ok(work), Ok(table)),
            Err(failure) => (Err(failure.clone()), Err(failure)),
        };
        tables.add(&step.name, table);
        tell(index, work);
    }
}

/// What one step does, and what comes out.
fn one(
    duckdb: &Connection,
    step: &Step,
    index: usize,
    tables: &mut Tables,
) -> Result<(Work, Table), Failure> {
    let empty = format!("\"empty {index}\"");
    let stand = format!("\"weigh {index}\"");
    let mut text = format!("CREATE SCHEMA {empty};\nCREATE SCHEMA {stand};\n");
    let mut stand_ins = Vec::new();
    let mut taken = HashSet::new();
    for input in &step.inputs {
        let table = tables.get(&input.source)?;
        // An estimate can be far too high, and DuckDB counts in whole numbers.
        let mut stand_in = table.rows.clamp(1.0, 1e15) as u64;
        while !taken.insert(stand_in) {
            stand_in += 1;
        }
        stand_ins.push(stand_in);
        let each = |format: &dyn Fn(&Column) -> String| {
            let columns: Vec<String> = table.columns.iter().map(format).collect();
            columns.join(", ")
        };
        let name = &input.name;
        text += &format!(
            "CREATE TABLE {empty}.\"{name}\" ({});\n",
            each(&|column| format!("{} {}", worker::name(&column.name), column.kind))
        );
        text += &format!(
            "CREATE VIEW {stand}.\"{name}\" AS FROM {STAND_IN}({}, num_rows = {stand_in}) AS _({});\n",
            each(&|column| format!("NULL::{}", column.kind)),
            each(&|column| worker::name(&column.name)),
        );
    }
    duckdb.execute_batch(&text)?;

    let (_, empty) = plan_of(duckdb, &empty, &step.sql)?;
    let (columns, stand) = plan_of(duckdb, &stand, &step.sql)?;
    let words = Words::new(duckdb, &step.sql);

    let names = |tables: &Tables| -> Result<Vec<Scan>, Failure> {
        let named = step.inputs.iter();
        let named = named.map(|input| Ok((&input.name[..], tables.get(&input.source)?)));
        let named = named.collect::<Result<Vec<_>, Failure>>()?;
        Ok(plan::scans(&empty, &named, &words))
    };
    let scans = names(tables)?;
    let mut needed = vec![BTreeSet::new(); step.inputs.len()];
    for scan in &scans {
        needed[scan.table].extend(&scan.columns);
    }
    let until = Instant::now() + LOOK;
    for (input, columns) in step.inputs.iter().zip(&needed) {
        let columns: Vec<usize> = columns.iter().copied().take(MOST_COLUMNS).collect();
        tables.learn(&input.source, &columns, until);
    }

    let inputs = step.inputs.iter().zip(stand_ins).zip(&needed);
    let inputs = inputs.map(|((input, stand_in), needed)| {
        Ok(Input {
            stand_in,
            needed,
            table: tables.get(&input.source)?,
        })
    });
    let inputs = inputs.collect::<Result<Vec<Input<'_>>, Failure>>()?;
    let words = words.with(&tables.duckdb);
    Ok(judge(&scans, &needed, &inputs, &stand, columns, &words))
}

/// The columns that a query gives, and DuckDB's plan for it.
fn plan_of(
    duckdb: &Connection,
    schema: &str,
    sql: &str,
) -> Result<(Vec<Column>, Vec<plan::Operation>), Failure> {
    // A view cannot write, and finds its tables in its own schema.
    let result = format!("{schema}.\"the result\"");
    duckdb.execute_batch(&format!("CREATE VIEW {result} AS\n{sql}\n;"))?;
    let columns = look::columns(duckdb, &format!("FROM {result}"))?;
    let json: String =
        duckdb.query_row(&format!("EXPLAIN (FORMAT json) FROM {result}"), [], |row| {
            row.get(1)
        })?;
    let plan = plan::parse(&json)
        .map_err(|error| Failure::new(format!("could not read DuckDB's plan: {error}")))?;
    Ok((columns, plan))
}

fn judge(
    scans: &[Scan],
    needed: &[BTreeSet<usize>],
    inputs: &[Input<'_>],
    plan: &[plan::Operation],
    mut columns: Vec<Column>,
    words: &Words<'_>,
) -> (Work, Table) {
    let mut parts = Vec::new();
    // How many rows of each input go in, and the widest row.
    let mut rows = vec![0.0; inputs.len()];
    let mut widest = (1.0, 1.0);
    for scan in scans {
        let table = inputs[scan.table].table;
        let Some(part) = scan.part(table, words) else {
            continue;
        };
        rows[scan.table] = f64::max(rows[scan.table], part.rows);
        let each = part.rows.max(1.0);
        widest.0 = f64::max(widest.0, part.amount.bytes / each);
        widest.1 = f64::max(widest.1, part.amount.values / each);
        parts.push(part);
        if table.whole.is_some() {
            parts.push(Part {
                kind: Kind::TextFile,
                amount: Amount {
                    extra: part.amount.bytes * cost::TEXT_FILE,
                    ..Amount::default()
                },
                ..part
            });
        }
    }
    let plan = plan::follow(plan, inputs, words, widest);
    parts.extend(plan.parts);

    let largest = (0..inputs.len()).max_by(|one, other| rows[*one].total_cmp(&rows[*other]));
    let used = inputs.iter().zip(needed).zip(&rows);
    let used = used.filter(|((_, needed), rows)| !needed.is_empty() || **rows > 0.0);
    let mut work = Work {
        rows: rows.iter().fold(0.0, |sum, rows| sum + rows),
        columns: largest.map_or(0, |place| needed[place].len()),
        basis: used
            .map(|((input, _), _)| input.table.basis)
            .max()
            .unwrap_or(Basis::Counted),
        parts,
        open: plan.open,
    };

    let is_whole = plan.fields.len() == columns.len();
    for (place, column) in columns.iter_mut().enumerate() {
        let field = match is_whole {
            true => Some(place),
            false => find(&plan.fields, &column.name),
        };
        if let Some(field) = field {
            column.stat = plan.fields[field].stat.clone();
            column.settle();
        }
    }
    let width: f64 = columns.iter().map(Column::width).sum();
    work.parts.push(Part {
        kind: Kind::Save,
        amount: Amount {
            extra: (width * plan.rows * cost::SAVE).min(1e30),
            ..Amount::default()
        },
        growth: Growth {
            power: plan.power,
            log: false,
        },
        rows: plan.rows,
    });
    (work, Table::guessed(columns, plan.rows))
}
