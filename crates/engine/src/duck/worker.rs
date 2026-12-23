//! The worker's side: does one job and ends. DuckDB is locked down before it
//! sees any of the user's SQL.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use duckdb::Connection;
use serde::Deserialize;

use super::{Reply, Request};
use crate::recipe::is_remote;
use crate::run::{Failure, Format, Job, Source};

/// Names with a space cannot clash with node names.
const OUTPUT: &str = "\"the output\"";

pub fn main() -> ExitCode {
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_err() {
        return ExitCode::FAILURE;
    }
    let Ok(request) = serde_json::from_str(&line) else {
        eprintln!("this command is used by Cakrawala itself");
        return ExitCode::FAILURE;
    };
    end_with_the_engine();
    let reply = answer(request);
    let sent = serde_json::to_vec(&reply)
        .map_err(io::Error::from)
        .and_then(|bytes| io::stdout().write_all(&bytes));
    match sent {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// The engine never sends a second line. When reading ends, the engine has
/// closed or crashed, and nobody is waiting for the answer.
fn end_with_the_engine() {
    std::thread::spawn(|| {
        let _ = io::stdin().lock().skip_until(b'\n');
        std::process::exit(1);
    });
}

fn answer(request: Request) -> Reply {
    match request {
        Request::Run(job) => run(&job).map(|()| None),
        Request::RemoteVersion(address) => remote_version(&address),
    }
}

fn run(job: &Job) -> Result<(), Failure> {
    let duckdb = open()?;
    let mut allowed = Vec::new();
    let mut folders = Vec::new();
    let mut views = String::new();
    for (number, input) in job.inputs.iter().enumerate() {
        let from = match &input.source {
            Source::Csv(location) => {
                format!("read_csv({})", reader_options(location, &mut allowed))
            }
            Source::Parquet(location) => {
                format!("read_parquet({})", reader_options(location, &mut allowed))
            }
            Source::Saved(path) => {
                let path = quote(&path.to_string_lossy());
                let database = format!("\"input {number}\"");
                duckdb.execute_batch(&format!("ATTACH {path} AS {database} (READ_ONLY)"))?;
                format!("{database}.result")
            }
            Source::Many {
                folder,
                names,
                format,
            } => many(folder, names, *format, &mut folders),
            // Nothing is left for DuckDB to guess.
            Source::Values(path) => format!(
                "read_csv({}, auto_detect = false, header = true, delim = ',', quote = '\"', \
                 escape = '\"', parallel = false, columns = {{'file': 'VARCHAR', 'value': 'VARCHAR'}})",
                reader_options(&path.to_string_lossy(), &mut allowed)
            ),
        };
        views += &format!("CREATE TEMP VIEW \"{}\" AS FROM {from};\n", input.name);
    }
    if allowed.iter().any(|location| is_remote(location)) {
        load_httpfs(&duckdb)?;
    }

    fs::create_dir_all(&job.spill).map_err(|error| Failure::new(error.to_string()))?;
    let output = quote(&job.output.to_string_lossy());
    let spill = quote(&job.spill.to_string_lossy());
    if job.format == Format::DuckDb {
        // Small blocks, because many results have only a few rows.
        duckdb.execute_batch(&format!("ATTACH {output} AS {OUTPUT} (BLOCK_SIZE 16384)"))?;
    } else {
        allowed.push(output.clone());
    }
    duckdb.execute_batch(&format!(
        "SET temp_directory = {spill};
         SET allowed_paths = [{}];
         SET allowed_directories = [{}];
         SET enable_external_access = false;
         SET lock_configuration = true;",
        allowed.join(", "),
        folders.join(", ")
    ))?;

    // From here on, DuckDB can reach only the files above.
    duckdb.execute_batch(&views)?;
    let options = match job.format {
        Format::DuckDb => return save(&duckdb, &job.sql),
        Format::Csv => "FORMAT csv, HEADER",
        Format::Parquet => "FORMAT parquet",
    };
    let exact = match job.format {
        Format::Parquet => exact_numbers(&duckdb, &job.sql)?,
        _ => String::new(),
    };
    duckdb.execute_batch(&format!(
        // DuckDB would first write to another name, which is not allowed.
        "COPY (SELECT * {exact} FROM ({})) TO {output} ({options}, USE_TMP_FILE false)",
        job.sql
    ))?;
    Ok(())
}

fn save(duckdb: &Connection, sql: &str) -> Result<(), Failure> {
    let before = format!("CREATE TABLE {OUTPUT}.result AS\n");
    duckdb
        .execute_batch(&format!("{before}{sql}"))
        .map_err(|error| {
            let (mut failure, position) = explain(&error);
            failure.offset = position.and_then(|position| position.checked_sub(before.len()));
            failure
        })?;
    // Moves everything into the one file.
    duckdb.execute_batch(&format!("CHECKPOINT {OUTPUT}; DETACH {OUTPUT};"))?;
    Ok(())
}

/// Parquet has no type for DuckDB's largest whole numbers, which every `sum()`
/// gives, and would round them. Nearly always the numbers themselves are small
/// enough for the usual type. If not, decimals with 38 digits keep them exact.
fn exact_numbers(duckdb: &Connection, sql: &str) -> Result<String, Failure> {
    let columns: Vec<(String, String)> = duckdb
        .prepare(&format!(
            "SELECT column_name, column_type FROM (DESCRIBE {sql}) WHERE column_type LIKE '%HUGEINT%'"
        ))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let casts = columns
        .iter()
        .map(|(column, kind)| {
            let column = column.replace('"', "\"\"");
            if kind == "HUGEINT" || kind == "UHUGEINT" {
                let fits: bool = duckdb.query_row(
                    &format!(
                        "SELECT count(\"{column}\") = count(TRY_CAST(\"{column}\" AS BIGINT)) FROM ({sql})"
                    ),
                    [],
                    |row| row.get(0),
                )?;
                if fits {
                    return Ok(format!("\"{column}\"::BIGINT AS \"{column}\""));
                }
            }
            // Also inside lists and structs, such as `HUGEINT[]`.
            let kind = kind
                .replace("UHUGEINT", "HUGEINT")
                .replace("HUGEINT", "DECIMAL(38, 0)");
            Ok(format!("\"{column}\"::{kind} AS \"{column}\""))
        })
        .collect::<Result<Vec<String>, Failure>>()?;
    Ok(if casts.is_empty() {
        String::new()
    } else {
        format!("REPLACE ({})", casts.join(", "))
    })
}

/// One table out of many files. Their first lines have to be column names, and
/// a column that only some files have is empty for the others.
fn many(folder: &Path, names: &[String], format: Format, folders: &mut Vec<String>) -> String {
    let start = format!("{}/", folder.to_string_lossy());
    // In both forms, as in `reader_options`.
    folders.push(quote(&start));
    folders.push(quote(&no_pattern(&start)));
    let paths: Vec<String> = names
        .iter()
        .map(|name| quote(&no_pattern(&format!("{start}{name}"))))
        .collect();
    let (reader, options) = match format {
        // The names keep endings such as `.gz`, which would mislead DuckDB.
        Format::Csv => ("read_csv", ", header = true, compression = 'none'"),
        _ => ("read_parquet", ""),
    };
    let mut name = format!("substr(file, {})", start.chars().count() + 1);
    if cfg!(windows) {
        // DuckDB turns `west/a.csv` into `west\\a.csv` there.
        name = format!("replace({name}, '\\', '/')");
    }
    format!(
        "(SELECT {name} AS file, * EXCLUDE (file) FROM {reader}([{}], \
         filename = 'file', union_by_name = true, hive_partitioning = false{options}))",
        paths.join(", ")
    )
}

/// The arguments that make DuckDB read exactly this file, and nothing else.
fn reader_options(location: &str, allowed: &mut Vec<String>) -> String {
    allowed.push(quote(location));
    let mut path = location.to_owned();
    if !is_remote(location) {
        // Otherwise a folder called `data[1]` would be read as a pattern.
        path = no_pattern(&path);
        allowed.push(quote(&path));
    }
    // Otherwise a folder called `year=2026` would add or replace a column.
    format!("{}, hive_partitioning = false", quote(&path))
}

fn no_pattern(path: &str) -> String {
    path.replace('[', "[[]")
        .replace('*', "[*]")
        .replace('?', "[?]")
}

/// The settings that could change a result are fixed here. Changing one means
/// raising `VERSION` in `recipe`.
fn open() -> Result<Connection, Failure> {
    let duckdb = Connection::open_in_memory()?;
    duckdb.execute_batch(
        "SET errors_as_json = true;
         SET allow_persistent_secrets = false;
         SET TimeZone = 'UTC';",
    )?;
    Ok(duckdb)
}

fn load_httpfs(duckdb: &Connection) -> Result<(), Failure> {
    // Downloads the add-on the first time only.
    duckdb
        .execute_batch("INSTALL httpfs; LOAD httpfs;")
        .map_err(|error| {
            let failure = Failure::from(error);
            Failure::new(format!(
                "could not load DuckDB's add-on for remote files: {}",
                failure.message
            ))
        })
}

/// Asks for the file's headers and not its content. The log is the only place
/// where DuckDB shows the version tag.
fn remote_version(address: &str) -> Reply {
    let duckdb = open()?;
    load_httpfs(&duckdb)?;
    duckdb.execute_batch(
        "SET http_timeout = 10; SET http_retries = 1;
         SET redact_http_logs = false; CALL enable_logging('HTTP', storage = 'memory');",
    )?;
    duckdb.query_row("SELECT size FROM read_blob(?)", [address], |_| Ok(()))?;
    let version = duckdb.query_row(
        "WITH answers AS (
             SELECT response.headers AS headers FROM duckdb_logs_parsed('HTTP')
             WHERE response.status::VARCHAR IN ('OK_200', 'PartialContent_206')
         ), named AS (
             SELECT lower(header.key) AS name, header.value AS value
             FROM answers, unnest(map_entries(headers)) AS _(header)
         ), found AS (
             SELECT max(value) FILTER (name = 'etag') AS etag,
                    max(value) FILTER (name = 'last-modified') AS modified,
                    max(value) FILTER (name = 'content-length') AS size
             FROM named
         )
         SELECT CASE WHEN etag IS NOT NULL THEN 'etag ' || etag
                     WHEN modified IS NOT NULL THEN 'modified ' || modified || ', size ' || size
                END
         FROM found",
        [],
        |row| row.get(0),
    )?;
    Ok(version)
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// DuckDB's error as `errors_as_json` writes it.
#[derive(Deserialize)]
struct JsonError {
    exception_type: String,
    exception_message: String,
    position: Option<String>,
}

/// What went wrong, and where in the SQL that DuckDB was given.
fn explain(error: &duckdb::Error) -> (Failure, Option<usize>) {
    let text = error.to_string();
    let json = text.find('{').map_or("", |start| &text[start..]);
    match serde_json::from_str::<JsonError>(json) {
        Ok(error) => (
            Failure::new(format!(
                "{} error: {}",
                error.exception_type, error.exception_message
            )),
            error.position.and_then(|position| position.parse().ok()),
        ),
        Err(_) => (Failure::new(text), None),
    }
}

/// Leaves the position out: only `run` knows whether it is in the user's SQL.
impl From<duckdb::Error> for Failure {
    fn from(error: duckdb::Error) -> Self {
        explain(&error).0
    }
}
