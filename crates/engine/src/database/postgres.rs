//! PostgreSQL. The answer arrives as CSV, because the server can write that
//! itself while it works.

mod plan;
mod session;
mod sheet;
#[cfg(test)]
mod tests;
mod text;

use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::Value;
use tokio_postgres::Client;
use tokio_postgres::types::{FromSql, Type};

use super::limits::{size_in_words, time_in_words};
use super::{About, Amount, Answer, Database, Form, Login, Text};
use crate::run::Failure;
use plan::{Matches, Reads, Size, Table};
use session::{Server, failure, failure_in, too_long};
use sheet::{Columns, Sheet, cannot_save};

/// A look at the server should not take longer than this.
const LOOK: Duration = Duration::from_secs(20);

/// The SQL goes between these. There it can only ask, and it cannot end the
/// query that it is in.
const BEFORE: &str = "SELECT * FROM (\n";
const AFTER: &str = "\n) AS answer";

/// Whether this user can change anything, also as a role that it can take on.
const MAY_WRITE: &str = "
SELECT EXISTS (
    SELECT FROM pg_roles AS r
    WHERE pg_has_role(current_user, r.oid, 'MEMBER') AND (
        r.rolsuper OR r.rolcreaterole OR r.rolcreatedb OR r.rolreplication
        OR r.rolname IN ('pg_execute_server_program', 'pg_maintain', 'pg_signal_backend',
                         'pg_write_all_data', 'pg_write_server_files')
        OR has_database_privilege(r.oid, current_database(), 'CREATE')
        OR EXISTS (
            SELECT FROM pg_namespace AS n
            WHERE n.nspname !~ '^pg_' AND n.nspname <> 'information_schema'
              AND has_schema_privilege(r.oid, n.oid, 'CREATE')
        )
        OR EXISTS (
            SELECT FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace
            WHERE c.relkind IN ('r', 'p', 'v', 'f')
              AND n.nspname !~ '^pg_' AND n.nspname <> 'information_schema'
              AND has_schema_privilege(r.oid, n.oid, 'USAGE')
              AND (has_table_privilege(r.oid, c.oid, 'INSERT, UPDATE, DELETE, TRUNCATE')
                   OR has_any_column_privilege(r.oid, c.oid, 'INSERT, UPDATE'))
        )
    )
)";

/// A long value leaves 18 bytes in the table itself, so a column with less than
/// that has none.
const SIZES: &str = "
SELECT n.nspname::text, c.relname::text, c.reltuples::float8, c.relpages::float8,
       pg_relation_size(c.oid)::float8,
       coalesce(pg_relation_size(nullif(c.reltoastrelid, 0)), 0)::float8,
       ARRAY(
           SELECT a.attname::text FROM pg_attribute AS a
           WHERE a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
             AND a.attstorage <> 'p'
             AND NOT EXISTS (
                 SELECT FROM pg_stats AS s
                 WHERE s.schemaname = n.nspname AND s.tablename = c.relname
                   AND s.attname = a.attname AND s.avg_width < 18
             )
       )
FROM unnest($1::text[], $2::text[]) AS wanted (schema, name)
JOIN pg_namespace AS n ON n.nspname = wanted.schema
JOIN pg_class AS c ON c.relnamespace = n.oid AND c.relname = wanted.name";

/// The first of these functions that comes with PostgreSQL or an extension and
/// can have side effects. They have to be marked as volatile. A read-only
/// transaction does not stop most of them, and ending it does not undo them.
const SIDE_EFFECTS: &str = "
SELECT p.proname::text FROM pg_catalog.pg_proc AS p
WHERE p.proname::text = ANY ($1::text[]) AND p.proname::text <> ALL ($2::text[])
  AND p.provolatile = 'v'
  AND (p.pronamespace = 'pg_catalog'::pg_catalog.regnamespace OR EXISTS (
      SELECT FROM pg_catalog.pg_depend AS d
      WHERE d.classid = 'pg_catalog.pg_proc'::pg_catalog.regclass
        AND d.objid = p.oid AND d.deptype = 'e'
  ))
ORDER BY 1 LIMIT 1";

/// With these, a plan shows how many rows an index finds before other
/// conditions.
const ONLY_BITMAPS: &str = "
SET LOCAL enable_indexscan = off;
SET LOCAL enable_indexonlyscan = off;
SET LOCAL enable_seqscan = off";

/// Only the functions and tables of PostgreSQL itself, for our own questions.
const OWN_NAMES: &str = "SET LOCAL search_path = pg_catalog";

pub(super) fn read(sql: &str) -> Result<Text, Failure> {
    Ok(text::read(sql)?.text)
}

pub(super) fn open(login: &Login) -> Result<Box<dyn Database>, Failure> {
    Ok(Box::new(Postgres {
        server: Server::new(login)?,
        most_bytes: login.limits.result,
        time: login.limits.time,
    }))
}

struct Postgres {
    server: Server,
    /// The most that may come back.
    most_bytes: u64,
    time: Duration,
}

/// Text that came as JSON.
struct Json(String);

impl<'a> FromSql<'a> for Json {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        Ok(Self(std::str::from_utf8(raw)?.to_owned()))
    }

    fn accepts(type_: &Type) -> bool {
        *type_ == Type::JSON
    }
}

impl Database for Postgres {
    fn about(&self, stop: &AtomicBool) -> Result<About, Failure> {
        let found = self.server.with(stop, LOOK, async |client| {
            let ask = async |sql: &str| {
                let row = client.query_one(sql, &[]).await;
                row.map_err(|error| failure(&error))
            };
            own_names(client).await?;
            let version = ask("SELECT current_setting('server_version')").await?;
            let version: String = version.try_get(0).map_err(|error| failure(&error))?;
            let may_write = ask(MAY_WRITE).await?;
            Ok(About {
                // Some add the name of their system: `17.2 (Debian 17.2-1)`.
                version: version.split(' ').next().unwrap_or_default().to_owned(),
                may_write: may_write.try_get(0).ok(),
            })
        });
        found.map_err(|failure| match failure == too_long() {
            true => Failure::new("PostgreSQL takes too long to answer; try again later"),
            false => failure,
        })
    }

    /// PostgreSQL runs a function while it makes the plan, if someone declared
    /// that it always gives the same for the same values. So this has the same
    /// rules as a real run, and needs the same approval.
    fn estimate(&self, sql: &str, stop: &AtomicBool) -> Result<Option<Amount>, Failure> {
        let query = text::read(sql)?;
        let start = query.place.start;
        let found = self.server.with(stop, LOOK, async |client| {
            refuse_side_effects(client, &query).await?;
            let sql = &query.text.sql;
            // With several workers, the plan says how much each of them does.
            client
                .batch_execute("SET LOCAL max_parallel_workers_per_gather = 0")
                .await
                .map_err(|error| failure(&error))?;
            let Some(plan) = explain(client, sql).await? else {
                return Ok(None);
            };
            let mut matches = Matches::new();
            if plan::needs_matches(&plan) {
                let set = client.batch_execute(ONLY_BITMAPS).await;
                set.map_err(|error| failure(&error))?;
                if let Some(plan) = explain(client, sql).await? {
                    matches = plan::matches(&plan);
                }
            }
            let Some(reads) = Reads::new(&plan, &matches) else {
                return Ok(None);
            };
            let sizes = sizes(client, &reads).await?;
            Ok(reads.amount(&sizes))
        });
        match found {
            // A plan that takes this long says nothing about how much is read.
            Err(failure) if failure == too_long() => Ok(None),
            Err(failure) => Err(moved_by(failure, start)),
            Ok(amount) => Ok(amount),
        }
    }

    fn run(&self, sql: &str, folder: &Path, stop: &AtomicBool) -> Result<Answer, Failure> {
        let query = text::read(sql)?;
        let start = query.place.start;
        let path = folder.join("answer.csv");
        let file = File::create_new(&path).map_err(|error| Failure::new(cannot_save(&error)))?;
        let done = self.server.with(stop, self.time, async |client| {
            refuse_side_effects(client, &query).await?;
            self.copy(client, &query.text.sql, file).await
        });
        match done {
            Ok(form) => Ok(Answer {
                file: path,
                form,
                read: None,
            }),
            Err(failure) => {
                // Half an answer is of no use.
                let _ = fs::remove_file(&path);
                Err(match failure == too_long() {
                    true => Failure::of_login(format!(
                        "this query took longer than your limit of {} (`time` in the limits of this login)",
                        time_in_words(self.time)
                    )),
                    false => moved_by(failure, start),
                })
            }
        }
    }
}

impl Postgres {
    async fn copy(&self, client: &Client, sql: &str, file: File) -> Result<Form, Failure> {
        // Preparing it does not run it, but tells the columns.
        let query = client
            .prepare(&format!("{BEFORE}{sql}{AFTER}"))
            .await
            .map_err(|error| failure_in(&error, BEFORE, sql))?;
        let columns = query
            .columns()
            .iter()
            .map(|column| (column.name(), column.type_(), column.type_modifier()));
        let columns = Columns::new(columns).map_err(Failure::new)?;
        let mut sheet = Sheet::new(columns, file);

        let before = format!("COPY ({BEFORE}");
        let copy = format!("{before}{sql}{AFTER}) TO STDOUT (FORMAT csv, FORCE_QUOTE *)");
        let wrong = |error| failure_in(&error, &before, sql);
        let pieces = client.copy_out(&copy).await.map_err(wrong)?;
        let mut pieces = std::pin::pin!(pieces);
        let mut bytes = 0;
        while let Some(piece) = pieces.next().await {
            let piece = piece.map_err(wrong)?;
            bytes += piece.len() as u64;
            if bytes > self.most_bytes {
                return Err(Failure::of_login(format!(
                    "the result is larger than your limit of {} (`result` in the limits of this login). It was not saved",
                    size_in_words(self.most_bytes)
                )));
            }
            sheet.add(&piece).map_err(Failure::new)?;
        }
        sheet.finish().map_err(Failure::new)
    }
}

async fn own_names(client: &Client) -> Result<(), Failure> {
    let done = client.batch_execute(OWN_NAMES).await;
    done.map_err(|error| failure(&error))
}

async fn refuse_side_effects(client: &Client, query: &text::Query) -> Result<(), Failure> {
    let calls: Vec<_> = query.calls.keys().collect();
    let found = client
        .query_opt(SIDE_EFFECTS, &[&calls, &text::harmless()])
        .await
        .map_err(|error| failure(&error))?;
    let Some(row) = found else {
        return Ok(());
    };
    let name: String = row.try_get(0).map_err(|error| failure(&error))?;
    let at = query.calls.get(&name);
    Err(Failure {
        // Like all others, counted from where the query begins.
        offset: at.map(|at| at - query.place.start),
        ..Failure::new(text::cannot_use(&name))
    })
}

/// Asks how the server would work the query out.
async fn explain(client: &Client, sql: &str) -> Result<Option<Value>, Failure> {
    let before = format!("EXPLAIN (FORMAT JSON, VERBOSE) {BEFORE}");
    let row = client
        .query_one(&format!("{before}{sql}{AFTER}"), &[])
        .await
        .map_err(|error| failure_in(&error, &before, sql))?;
    let Ok(Json(plan)) = row.try_get(0) else {
        return Ok(None);
    };
    let mut reader = serde_json::Deserializer::from_str(&plan);
    // A long chain of steps makes a deep plan.
    reader.disable_recursion_limit();
    Ok(Value::deserialize(&mut reader).ok())
}

async fn sizes(client: &Client, reads: &Reads) -> Result<BTreeMap<Table, Size>, Failure> {
    let tables = reads.tables();
    let schemas: Vec<_> = tables.iter().map(|(schema, _)| schema).collect();
    let names: Vec<_> = tables.iter().map(|(_, name)| name).collect();
    own_names(client).await?;
    let rows = client.query(SIZES, &[&schemas, &names]).await;
    let rows = rows.map_err(|error| failure(&error))?;
    let sizes = rows.iter().filter_map(|row| {
        let size = Size {
            rows: row.try_get(2).ok()?,
            pages: row.try_get(3).ok()?,
            bytes: row.try_get(4).ok()?,
            long_bytes: row.try_get(5).ok()?,
            long_columns: row.try_get(6).ok()?,
        };
        Some(((row.try_get(0).ok()?, row.try_get(1).ok()?), size))
    });
    Ok(sizes.collect())
}

/// The place in the text that we were given.
fn moved_by(failure: Failure, start: usize) -> Failure {
    Failure {
        offset: failure.offset.map(|offset| offset + start),
        ..failure
    }
}
