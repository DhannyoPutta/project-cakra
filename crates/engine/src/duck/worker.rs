//! The worker's side: does one job and ends. DuckDB is locked down before it
//! sees any of the user's SQL.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fs;
use std::io::{self, BufRead, Write};
use std::ops::Range;
use std::path::Path;
use std::process::ExitCode;

use duckdb::Connection;
use serde::Deserialize;

use super::{Reply, Request};
use crate::choice::Answer;
use crate::recipe::is_remote;
use crate::run::{Failure, Format, Job, JobInput, Source};

/// Names with a space cannot clash with node names.
const OUTPUT: &str = "\"the output\"";
const RESULT: &str = "\"the result\"";
/// The schema of the step that the job is about.
const JOB: &str = "\"the job\"";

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
    let mut saved = BTreeMap::new();
    let mut from = |input: &JobInput| -> Result<String, Failure> {
        Ok(match &input.source {
            Source::Csv(location) => {
                format!("read_csv({})", reader_options(location, &mut allowed))
            }
            Source::Parquet(location) => {
                format!("read_parquet({})", reader_options(location, &mut allowed))
            }
            Source::Saved(path) => {
                // DuckDB refuses to open the same file twice.
                let next = format!("\"input {}\"", saved.len());
                let database = match saved.entry(path.clone()) {
                    Entry::Occupied(found) => found.into_mut(),
                    Entry::Vacant(place) => {
                        let path = quote(&path.to_string_lossy());
                        duckdb.execute_batch(&format!("ATTACH {path} AS {next} (READ_ONLY)"))?;
                        place.insert(next)
                    }
                };
                format!("{database}.result")
            }
            Source::Step(name) => format!("{}.{RESULT}", schema(name)),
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
        })
    };
    let mut script = Script::default();
    for step in &job.steps {
        let inputs = views(&step.inputs, &mut from)?;
        script.add(&schema(&step.name), &inputs, Some(&step.name), &step.sql);
    }
    let inputs = views(&job.inputs, &mut from)?;
    script.add(JOB, &inputs, None, &job.sql);
    if allowed.iter().any(|location| is_remote(location)) {
        load_httpfs(&duckdb)?;
        // Every view asks the server about the file, and one answer is enough.
        duckdb.execute_batch("SET enable_http_metadata_cache = true;")?;
    }

    fs::create_dir_all(&job.spill).map_err(|error| Failure::new(error.to_string()))?;
    let output = quote(&job.output.to_string_lossy());
    let spill = quote(&job.spill.to_string_lossy());
    match job.format {
        // Small blocks, because many results have only a few rows.
        Format::DuckDb => {
            duckdb.execute_batch(&format!("ATTACH {output} AS {OUTPUT} (BLOCK_SIZE 16384)"))?;
        }
        Format::Csv | Format::Parquet => allowed.push(output.clone()),
        // Written without DuckDB.
        Format::Choice => {}
    }
    if job.sharing > 1 {
        // Alone, DuckDB takes 80%.
        let percent = (80 / job.sharing).max(1);
        duckdb.execute_batch(&format!("SET memory_limit = '{percent}%';"))?;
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
    let everything = format!("FROM {JOB}.{RESULT}");
    let options = match job.format {
        Format::DuckDb => {
            // Then moves everything into the one file.
            script.text += &format!(
                "CREATE TABLE {OUTPUT}.result AS {everything};
                 CHECKPOINT {OUTPUT}; DETACH {OUTPUT};"
            );
            return script.run(&duckdb);
        }
        Format::Choice => {
            script.run(&duckdb)?;
            let answer = one_answer(&duckdb, &everything, &script)?;
            return fs::write(&job.output, answer.to_string())
                .map_err(|error| Failure::new(error.to_string()));
        }
        Format::Csv => "FORMAT csv, HEADER",
        Format::Parquet => "FORMAT parquet",
    };
    script.run(&duckdb)?;
    let exact = match job.format {
        Format::Parquet => exact_numbers(&duckdb, &everything)?,
        _ => String::new(),
    };
    duckdb.execute_batch(&format!(
        // DuckDB would first write to another name, which is not allowed.
        "COPY (SELECT * {exact} {everything}) TO {output} ({options}, USE_TMP_FILE false)"
    ))?;
    Ok(())
}

/// Reads a yes or no. Never guesses, because a wrong guess would go unnoticed.
fn one_answer(duckdb: &Connection, sql: &str, script: &Script<'_>) -> Result<Answer, Failure> {
    let columns: Vec<(String, String)> = duckdb
        .prepare(&format!(
            "SELECT column_name, column_type FROM (DESCRIBE {sql})"
        ))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    match &columns[..] {
        [(_, kind)] if kind == "BOOLEAN" => {}
        [(name, kind)] => {
            return Err(Failure::new(format!(
                "a choice needs a column that is true or false, and `{name}` is {kind}"
            )));
        }
        many => {
            return Err(Failure::new(format!(
                "a choice needs one column that is true or false, and this has {}",
                many.len()
            )));
        }
    }
    let read = || {
        duckdb
            .prepare(&format!("{sql} LIMIT 2"))?
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<Option<bool>>, _>>()
    };
    let rows = read().map_err(|error: duckdb::Error| {
        let mut failure = explain(&error).0;
        failure.message += &script.others();
        failure
    })?;
    match rows[..] {
        [Some(yes)] => Ok(yes.into()),
        [None] => Err(Failure::new(
            "the answer is empty (NULL). A choice needs true or false",
        )),
        [] => Err(Failure::new(
            "there is no answer, because no row came out. A choice needs one row",
        )),
        _ => Err(Failure::new(
            "there is more than one answer. A choice needs one row",
        )),
    }
}

/// Each input as a name and what it reads.
fn views(
    inputs: &[JobInput],
    from: &mut dyn FnMut(&JobInput) -> Result<String, Failure>,
) -> Result<Vec<(String, String)>, Failure> {
    let view = |input: &JobInput| Ok((input.name.clone(), from(input)?));
    inputs.iter().map(view).collect()
}

/// The SQL of the user with ours around it. It runs in one go, because DuckDB
/// counts positions from the start of what it was given.
#[derive(Default)]
struct Script<'a> {
    text: String,
    /// Where the code of each step is. The last one has no name.
    places: Vec<(Range<usize>, Option<&'a str>)>,
}

impl<'a> Script<'a> {
    /// Each step gets a schema of its own, because two steps can use the same
    /// name for different tables. A view finds its tables in its own schema,
    /// but after temporary ones, so there must be none of those.
    ///
    /// The SQL becomes a view too, because a view cannot write anything.
    fn add(&mut self, schema: &str, inputs: &[(String, String)], step: Option<&'a str>, sql: &str) {
        self.text += &format!("CREATE SCHEMA {schema};\n");
        for (name, from) in inputs {
            self.text += &format!("CREATE VIEW {schema}.\"{name}\" AS FROM {from};\n");
        }
        self.text += &format!("CREATE VIEW {schema}.{RESULT} AS\n");
        let start = self.text.len();
        self.text += sql;
        self.places.push((start..self.text.len(), step));
        // On a line of its own, because the SQL can end with a comment.
        self.text += "\n;\n";
    }

    fn run(&self, duckdb: &Connection) -> Result<(), Failure> {
        duckdb.execute_batch(&self.text).map_err(|error| {
            let (mut failure, position) = explain(&error);
            let place = position.and_then(|position| {
                let mut places = self.places.iter();
                let (range, step) = places.find(|(range, _)| range.contains(&position))?;
                Some((position - range.start, *step))
            });
            if let Some((offset, step)) = place {
                failure.offset = Some(offset);
                failure.step = step.map(str::to_owned);
            } else {
                failure.message += &self.others();
            }
            failure
        })
    }

    /// For a mistake that DuckDB gives no place for.
    fn others(&self) -> String {
        let steps = self.places.iter().filter_map(|(_, step)| *step);
        let steps: Vec<String> = steps.map(|step| format!("`{step}`")).collect();
        match steps.is_empty() {
            true => String::new(),
            false => format!(
                "\nThis can also come from {}: they run inside this step",
                steps.join(", ")
            ),
        }
    }
}

fn schema(step: &str) -> String {
    format!("\"step {step}\"")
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
