//! Finds out how much each SQL step has to do, without running any of them.
//!
//! First it looks at the files: how many rows and columns, how large, and what
//! the values are like. Then a second DuckDB, which cannot reach any file, makes
//! two plans for each query. One is over empty tables. It tells which columns
//! the query needs, and what it filters. The other one gets stand-ins that say
//! they have as many rows as the real tables. It tells how the rows are joined
//! and grouped.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use duckdb::Connection;

use super::cost;
use super::guess::{self, Words, find};
use super::inside;
use super::look::{self, Column, Known, Learned, Table};
use super::plan::{self, Input, STAND_IN, Scan};
use super::{Shape, Weighed, worker};
use crate::complexity::{Amount, Basis, Growth, Kind, Open, Part, Work};
use crate::run::{Failure, Step};

/// What the values are like is found out for this many columns of a table.
const MOST_COLUMNS: usize = 100;

/// If a guess can hide so many times as much work, and that would be another grade, nobody
/// can tell how much there is. A guess that is wrong by less than that changes little.
const HIDDEN: f64 = 10.0;

/// Connections to a DuckDB that makes plans and cannot reach any file.
pub(super) fn planners(threads: usize) -> Result<Vec<Connection>, Failure> {
    let duckdb = worker::open()?;
    let planners = worker::connect(&duckdb, threads)?;
    // Two parts of the optimizer calculate everything that does not depend on
    // the data, and that can be the whole work of a query.
    duckdb.execute_batch(
        "SET disabled_optimizers = 'expression_rewriter,statistics_propagation';
         SET memory_limit = '1GB';
         SET enable_external_access = false;
         SET lock_configuration = true;",
    )?;
    Ok(planners)
}

/// What one step does, and what comes out. Tells `plans` when DuckDB starts and stops
/// making plans.
pub(super) fn one(
    duckdb: &Connection,
    looker: &Connection,
    step: &Step,
    index: usize,
    inputs: Vec<Known>,
    learned: &Learned,
    plans: &dyn Fn(bool),
) -> Result<(Weighed, Table), Failure> {
    let mut tables = inputs.into_iter().collect::<Result<Vec<_>, _>>()?;
    let empty = format!("\"empty {index}\"");
    let stand = format!("\"weigh {index}\"");
    let mut text = format!("CREATE SCHEMA {empty};\nCREATE SCHEMA {stand};\n");
    let mut stand_ins = Vec::new();
    let mut taken = HashSet::new();
    for (input, table) in step.inputs.iter().zip(&tables) {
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

    plans(true);
    let empty = plan_of(duckdb, &empty, &step.sql);
    let stand = empty.and_then(|empty| Ok((empty, plan_of(duckdb, &stand, &step.sql)?)));
    plans(false);
    let ((_, empty), (columns, stand)) = stand?;
    let there = step.inputs.iter().zip(&tables).map(|(input, table)| {
        let names = table
            .columns
            .iter()
            .map(|column| column.name.to_lowercase());
        (input.name.to_lowercase(), names.collect())
    });
    let words = Words::new(duckdb, &step.sql, &there.collect());
    // What nobody can read can have anything in it.
    let is_open_inside = guess::tree(duckdb, &step.sql).is_none_or(|tree| inside::is_open(&tree));

    let names = step.inputs.iter().map(|input| &input.name[..]);
    let named: Vec<_> = names.zip(tables.iter().map(Arc::as_ref)).collect();
    let scans = plan::scans(&empty, &named, &words);
    let mut needed = vec![BTreeSet::new(); step.inputs.len()];
    for scan in &scans {
        needed[scan.table].extend(&scan.columns);
    }
    for (table, input) in tables.iter_mut().zip(&step.inputs) {
        // A file can be there under several names.
        let same = step.inputs.iter().zip(&needed);
        let same = same.filter(|(other, _)| other.source == input.source);
        let columns: BTreeSet<usize> = same.flat_map(|(_, needed)| needed).copied().collect();
        let columns: Vec<usize> = columns.into_iter().take(MOST_COLUMNS).collect();
        *table = learned.get(looker, &input.source, table, &columns);
    }

    let inputs = tables.iter().zip(stand_ins).zip(&needed);
    let inputs = inputs.map(|((table, stand_in), needed)| Input {
        stand_in,
        needed,
        table,
    });
    let inputs: Vec<Input<'_>> = inputs.collect();
    let words = words.with(looker);
    let (mut work, gives) = judge(
        &scans,
        &needed,
        &inputs,
        &stand,
        columns,
        &words,
        step.is_saved,
    );
    if is_open_inside {
        work.open = work.open.or(Some(Open::Inside));
    }
    let named = step.inputs.iter().zip(&tables);
    let weighed = Weighed {
        work,
        inputs: named
            .map(|(input, table)| (input.name.clone(), shape(table)))
            .collect(),
        gives: shape(&gives),
    };
    Ok((weighed, gives))
}

fn shape(table: &Table) -> Shape {
    let columns = table.columns.iter();
    Shape {
        columns: columns
            .map(|column| (column.name.clone(), column.kind.clone()))
            .collect(),
        rows: table.rows,
        basis: table.basis,
    }
}

/// The columns that a query gives, and DuckDB's plan for it.
fn plan_of(
    duckdb: &Connection,
    schema: &str,
    sql: &str,
) -> Result<(Vec<Column>, Vec<plan::Operation>), Failure> {
    // A view cannot write, and finds its tables in its own schema.
    let result = format!("{schema}.\"the result\"");
    let start = format!("CREATE VIEW {result} AS\n");
    let made = duckdb.execute_batch(&format!("{start}{sql}\n;"));
    made.map_err(|error| {
        let (mut failure, position) = worker::explain(&error);
        let place = position.and_then(|position| position.checked_sub(start.len()));
        failure.offset = place.filter(|place| *place < sql.len());
        failure
    })?;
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
    is_saved: bool,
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
        parts.push(Part {
            kind: Kind::Open,
            amount: Amount {
                extra: cost::open(table) + scan.unpacked(table, &part),
                ..Amount::default()
            },
            growth: Growth::default(),
            ..part
        });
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
    let mut hidden = plan.hidden;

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
        ..Work::default()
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
    let saving = [
        (Kind::Save, cost::save(&columns, plan.rows)),
        (Kind::Shrink, cost::shrink(&columns, plan.rows)),
    ];
    hidden += saving.iter().map(|(_, each)| each * plan.rows).sum::<f64>() * (plan.times - 1.0);
    work.parts.extend(saving.map(|(kind, each)| Part {
        kind,
        amount: Amount {
            extra: (each * plan.rows).min(1e30),
            ..Amount::default()
        },
        growth: Growth {
            power: plan.power,
            log: false,
        },
        rows: plan.rows,
    }));
    let known = work.amount();
    let all = Amount {
        extra: known.extra + hidden,
        ..known
    };
    if all.grade() > known.grade() && all.weight() > HIDDEN * known.weight() {
        work.open = work.open.or(Some(Open::Lists));
    }
    let mut table = Table::guessed(columns, plan.rows, is_saved);
    table.most = plan.rows * plan.times;
    (work, table)
}
