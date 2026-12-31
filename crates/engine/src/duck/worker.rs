//! The worker's side: does what it was asked and ends. DuckDB is locked down
//! before it sees any of the user's SQL.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fs;
use std::io::{self, BufRead, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use duckdb::Connection;
use serde::{Deserialize, Serialize};

use super::crew;
use super::draw;
use super::figure;
use super::kind;
use super::peek;
use super::sift;
use super::spread;
use super::write;
use super::{Answer, Line, Reply, Request};
use crate::choice;
use crate::flow::MOST;
use crate::limits::{Limits, Over};
use crate::recipe::is_remote;
use crate::run::{Failure, Format, Job, JobInput, Source};

/// Names with a space cannot clash with node names.
const RESULT: &str = "\"the result\"";
/// The schema of the step that the job is about.
const JOB: &str = "\"the job\"";
/// DuckDB reads CSV rows of up to about this many bytes without being asked.
const LONGEST_ROW: usize = 2_000_000;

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
    match request {
        Request::Run(jobs) => run(&jobs),
        Request::RemoteVersion(address) => tell(0, remote_version(&address)),
        Request::Peek(wanted) => tell(0, peek::peek(&wanted).and_then(|start| as_json(&start))),
        Request::Draw(wanted) => tell(0, draw::draw(&wanted).and_then(|drawn| as_json(&drawn))),
        Request::Show(wanted) => tell(
            0,
            figure::count(&wanted).and_then(|figure| as_json(&figure)),
        ),
        Request::Row(wanted, at) => tell(0, figure::row(&wanted, at).and_then(|row| as_json(&row))),
        Request::Write(wanted) => {
            let mut part = |text| say(&Line::Part(text));
            tell(
                0,
                write::write(&wanted, &mut part).and_then(|written| as_json(&written)),
            );
        }
        Request::List(wanted) => tell(0, sift::list(&wanted).and_then(|listed| as_json(&listed))),
        Request::Spread(wanted) => {
            tell(
                0,
                spread::spread(&wanted).and_then(|spread| as_json(&spread)),
            );
        }
        Request::Weigh { steps, one_by_one } => {
            limit_memory();
            let begin = |step| say(&Line::Started(step));
            crew::weigh(&steps, one_by_one, &begin, &|step, weighed| {
                tell(step, weighed.and_then(|weighed| as_json(&weighed)));
            })
        }
    }
    ExitCode::SUCCESS
}

fn as_json(answer: &impl Serialize) -> Reply {
    let text = serde_json::to_string(answer);
    text.map(Some)
        .map_err(|error| Failure::new(error.to_string()))
}

/// The engine sees from the end of our output which answers are missing, so it
/// does not matter if one cannot be sent.
pub(super) fn tell(job: usize, reply: Reply) {
    say(&Line::Ended(Answer { job, reply }));
}

fn say(line: &Line) {
    if let Ok(mut line) = serde_json::to_vec(line) {
        line.push(b'\n');
        let mut output = io::stdout().lock();
        let _ = output.write_all(&line).and_then(|()| output.flush());
    }
}

/// Queries are weighed before anybody allowed them, and DuckDB does not count everything
/// that it needs. More than this is an error in it, and not the end of the memory for
/// everybody. If the system does not know this limit, there is none.
fn limit_memory() {
    #[cfg(target_os = "linux")]
    {
        use nix::sys::resource::{Resource, setrlimit};
        /// Usually it needs less than 1 GB.
        const MOST: u64 = 4_000_000_000;
        let _ = setrlimit(Resource::RLIMIT_DATA, MOST, MOST);
    }
}

/// The engine never sends a second line. When reading ends, the engine has
/// closed or crashed, and nobody is waiting for the answer.
fn end_with_the_engine() {
    thread::spawn(|| {
        let _ = io::stdin().lock().skip_until(b'\n');
        std::process::exit(1);
    });
}

/// Runs them at the same time. DuckDB divides the computer between them.
fn run(jobs: &[Job]) {
    let prepared = match prepare(jobs) {
        Ok(prepared) => prepared,
        // With several, nobody knows whose mistake it is. Without an answer,
        // the engine runs each of them alone.
        Err(_) if jobs.len() > 1 => return,
        Err(failure) => return tell(0, Err(as_limit(failure, &jobs[0].limits))),
    };
    let at_once = prepared.len().min(MOST);
    let waiting = Mutex::new(prepared.into_iter().enumerate());
    let next = || waiting.lock().ok()?.next();
    thread::scope(|scope| {
        for _ in 0..at_once {
            scope.spawn(|| {
                while let Some((index, job)) = next() {
                    say(&Line::Started(index));
                    tell(index, job.run().map(|()| None));
                }
            });
        }
    });
}

/// A job for which only its SQL still has to run.
struct Prepared<'a> {
    job: &'a Job,
    /// Those that hold here.
    limits: Limits,
    /// A connection of its own to the same DuckDB. It works in a database of
    /// its own, because two jobs can use the same names.
    duckdb: Connection,
    script: Script<'a>,
    /// The database for the result, if it becomes one.
    output: String,
}

/// Opens DuckDB with everything the jobs need, and then locks it.
fn prepare(jobs: &[Job]) -> Result<Vec<Prepared<'_>>, Failure> {
    let duckdb = open()?;
    let mut sources = Sources {
        duckdb: &duckdb,
        allowed: Vec::new(),
        folders: Vec::new(),
        saved: BTreeMap::new(),
    };
    let mut prepared = Vec::new();
    for (index, job) in jobs.iter().enumerate() {
        let mut script = Script::default();
        for step in &job.steps {
            let inputs = sources.views(&step.inputs)?;
            script.add(&schema(&step.name), &inputs, Some(&step.name), &step.sql);
        }
        let inputs = sources.views(&job.inputs)?;
        script.add(JOB, &inputs, None, &job.sql);

        let own = duckdb.try_clone()?;
        own.execute_batch(SETTINGS)?;
        own.execute_batch(&format!(
            "ATTACH ':memory:' AS \"job {index}\"; USE \"job {index}\";"
        ))?;
        let path = quote(&job.output.to_string_lossy());
        let output = format!("\"output {index}\"");
        match job.format {
            // Small blocks, because many results have only a few rows.
            Format::DuckDb => {
                own.execute_batch(&format!("ATTACH {path} AS {output} (BLOCK_SIZE 16384)"))?;
            }
            Format::Csv | Format::Parquet => sources.allowed.push(path),
            // Written without DuckDB.
            Format::Choice => {}
        }
        prepared.push(Prepared {
            job,
            limits: job.limits,
            duckdb: own,
            script,
            output,
        });
    }
    let Sources {
        allowed,
        folders,
        saved,
        ..
    } = sources;
    if allowed.iter().any(|location| is_remote(location)) {
        load_httpfs(&duckdb)?;
        // Every view asks the server about the file, and one answer is enough.
        duckdb.execute_batch("SET enable_http_metadata_cache = true;")?;
    }

    if let Some(job) = jobs.first() {
        if job.sharing > 1 {
            // Alone, DuckDB takes 80%.
            let percent = (80 / job.sharing).max(1);
            duckdb.execute_batch(&format!("SET memory_limit = '{percent}%';"))?;
        }
        if let Some(limit) = job.limits.memory
            && limit.most < memory(&duckdb)?
        {
            duckdb.execute_batch(&format!("SET memory_limit = '{} B';", limit.most))?;
        } else if let Some(prepared) = prepared.first_mut() {
            // What this computer has is less, and not a limit of anybody.
            prepared.limits.memory = None;
        }
        if let Some(limit) = job.limits.disk {
            duckdb.execute_batch(&format!(
                "SET max_temp_directory_size = '{} B';",
                limit.most
            ))?;
        }
        fs::create_dir_all(&job.spill).map_err(|error| Failure::new(error.to_string()))?;
        let spill = quote(&job.spill.to_string_lossy());
        duckdb.execute_batch(&format!("SET temp_directory = {spill};"))?;
    }
    // From here on, DuckDB can reach only the files above.
    duckdb.execute_batch(&format!(
        "SET allowed_paths = [{}];
         SET allowed_directories = [{}];
         SET enable_external_access = false;
         SET lock_configuration = true;",
        allowed.join(", "),
        folders.join(", ")
    ))?;
    for database in saved.values() {
        check_saved(&duckdb, database)?;
    }
    Ok(prepared)
}

/// Opens DuckDB with one table and nothing else that it could reach, and gives what the table
/// is called there. `settings` are ours, because nobody can change one afterwards.
pub(super) fn open_only(source: &Source, settings: &str) -> Result<(Connection, String), Failure> {
    let duckdb = open()?;
    let mut sources = Sources {
        duckdb: &duckdb,
        allowed: Vec::new(),
        folders: Vec::new(),
        saved: BTreeMap::new(),
    };
    let from = sources.from(source)?;
    duckdb.execute_batch(&format!(
        "{settings}
         SET allowed_paths = [{}];
         SET enable_external_access = false;
         SET lock_configuration = true;",
        sources.allowed.join(", ")
    ))?;
    for database in sources.saved.values() {
        check_saved(&duckdb, database)?;
    }
    drop(sources);
    Ok((duckdb, from))
}

/// A saved result can come with the project, and could contain a query instead
/// of rows, also in a single column. Comes after the lock, like everything that
/// looks into one.
pub(super) fn check_saved(duckdb: &Connection, database: &str) -> Result<(), Failure> {
    let is_table: bool = duckdb.query_row(
        "SELECT count(*) = 1 AND NOT EXISTS (
             FROM duckdb_columns()
             WHERE database_name = $1 AND table_name = 'result' AND is_generated
         )
         FROM duckdb_tables()
         WHERE database_name = $1 AND schema_name = 'main' AND table_name = 'result'",
        [database.trim_matches('"')],
        |row| row.get(0),
    )?;
    match is_table {
        true => Ok(()),
        false => Err(Failure::new("this saved result is not a table")),
    }
}

impl Prepared<'_> {
    fn run(self) -> Result<(), Failure> {
        let time = self.limits.time;
        let clock = time.map(|limit| (limit, Clock::start(limit.most, &self.duckdb)));
        let done = self.work();
        let over = clock.and_then(|(limit, clock)| clock.end().then_some(Over::Time(limit)));
        // Also after a mistake, because others may still be running, and
        // Windows does not delete an open file.
        let closed = match self.job.format {
            Format::DuckDb => self
                .duckdb
                .execute_batch(&format!("DETACH {}", self.output)),
            _ => Ok(()),
        };
        match (done, over) {
            (Err(_), Some(over)) => Err(Failure::over(over)),
            (Err(failure), None) => Err(as_limit(failure, &self.limits)),
            (Ok(()), _) => closed.map_err(|failure| as_limit(failure.into(), &self.limits)),
        }
    }

    fn work(&self) -> Result<(), Failure> {
        let Self {
            job,
            duckdb,
            script,
            output,
            ..
        } = self;
        let everything = format!("FROM {JOB}.{RESULT}");
        let options = match job.format {
            Format::DuckDb => {
                // Then moves everything into the one file.
                return script.run_and(
                    duckdb,
                    &format!("CREATE TABLE {output}.result AS {everything}; CHECKPOINT {output};"),
                );
            }
            Format::Choice => {
                script.run_and(duckdb, "")?;
                let answer = one_answer(duckdb, &everything, script)?;
                return fs::write(&job.output, answer.to_string())
                    .map_err(|error| Failure::new(error.to_string()));
            }
            Format::Csv => "FORMAT csv, HEADER",
            Format::Parquet => "FORMAT parquet",
        };
        script.run_and(duckdb, "")?;
        let exact = match job.format {
            Format::Parquet => exact_numbers(duckdb, &everything)?,
            _ => String::new(),
        };
        let path = quote(&job.output.to_string_lossy());
        duckdb.execute_batch(&format!(
            // DuckDB would first write to another name, which is not allowed.
            "COPY (SELECT * {exact} {everything}) TO {path} ({options}, USE_TMP_FILE false)"
        ))?;
        Ok(())
    }
}

/// DuckDB calls both the memory and the temporary files its memory. When it runs
/// out while it saves, the reason comes after another error.
fn as_limit(failure: Failure, limits: &Limits) -> Failure {
    let message = &failure.message;
    let is_out = message.to_lowercase().starts_with("out of memory error")
        || (message.starts_with("IO error: Checkpoint failed")
            && message.contains("could not allocate block of size"));
    let over = match is_out {
        false => None,
        true if message.contains("max_temp_directory_size") => limits.disk.map(Over::Disk),
        true => limits.memory.map(Over::Memory),
    };
    over.map_or(failure, Failure::over)
}

/// How much memory DuckDB would take, in bytes.
fn memory(duckdb: &Connection) -> Result<u64, Failure> {
    let sql = "SELECT current_setting('memory_limit')";
    let text: String = duckdb.query_row(sql, [], |row| row.get(0))?;
    let units = [
        ("KiB", 10),
        ("MiB", 20),
        ("GiB", 30),
        ("TiB", 40),
        ("PiB", 50),
    ];
    let bytes = text.split_once(' ').and_then(|(number, unit)| {
        let (_, power) = units.iter().find(|(name, _)| *name == unit)?;
        Some((number.parse::<f64>().ok()? * f64::from(2_u32).powi(*power)) as u64)
    });
    bytes.ok_or_else(|| Failure::new(format!("DuckDB takes {text} of memory")))
}

/// Interrupts a connection when its time is over. DuckDB has a setting for this
/// too, but that counts every statement by itself.
struct Clock {
    /// The thread hears when this is dropped.
    running: Sender<()>,
    thread: thread::JoinHandle<bool>,
}

/// An interruption between two statements has no effect, so one is not enough.
const AGAIN: Duration = Duration::from_millis(20);

impl Clock {
    fn start(time: Duration, duckdb: &Connection) -> Self {
        let (running, heard) = mpsc::channel::<()>();
        let duckdb = duckdb.interrupt_handle();
        let is_over = move |time| heard.recv_timeout(time) == Err(RecvTimeoutError::Timeout);
        let thread = thread::spawn(move || {
            if !is_over(time) {
                return false;
            }
            duckdb.interrupt();
            while is_over(AGAIN) {
                duckdb.interrupt();
            }
            true
        });
        Self { running, thread }
    }

    /// Nothing is interrupted after this. Returns whether the time was over.
    fn end(self) -> bool {
        drop(self.running);
        self.thread.join().unwrap_or(false)
    }
}

/// What the jobs read. Collects what DuckDB has to be allowed to open.
pub(super) struct Sources<'a> {
    pub duckdb: &'a Connection,
    pub allowed: Vec<String>,
    pub folders: Vec<String>,
    /// The names of the results that are open.
    pub saved: BTreeMap<PathBuf, String>,
}

impl Sources<'_> {
    /// Each input as a name and what it reads.
    fn views(&mut self, inputs: &[JobInput]) -> Result<Vec<(String, String)>, Failure> {
        let view = |input: &JobInput| Ok((input.name.clone(), self.from(&input.source)?));
        inputs.iter().map(view).collect()
    }

    pub fn from(&mut self, source: &Source) -> Result<String, Failure> {
        let allowed = &mut self.allowed;
        Ok(match source {
            Source::Csv(location) => {
                format!("read_csv({})", reader_options(location, allowed))
            }
            Source::Parquet(location) => {
                format!("read_parquet({})", reader_options(location, allowed))
            }
            Source::Saved(path) => {
                // DuckDB refuses to open the same file twice.
                let next = format!("\"input {}\"", self.saved.len());
                let database = match self.saved.entry(path.clone()) {
                    Entry::Occupied(found) => found.into_mut(),
                    Entry::Vacant(place) => {
                        refuse_second_file(path)?;
                        let path = quote(&path.to_string_lossy());
                        // Without the type, DuckDB would also open files of
                        // other databases, and load an add-on for that.
                        self.duckdb.execute_batch(&format!(
                            "ATTACH {path} AS {next} (TYPE duckdb, READ_ONLY)"
                        ))?;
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
            } => many(folder, names, *format, &mut self.folders),
            // Nothing is left for DuckDB to guess.
            Source::Values(path) => format!(
                "read_csv({}, auto_detect = false, header = true, delim = ',', quote = '\"', \
                 escape = '\"', parallel = false, columns = {{'file': 'VARCHAR', 'value': 'VARCHAR'}})",
                reader_options(&path.to_string_lossy(), allowed)
            ),
            Source::Typed {
                file,
                columns,
                longest,
            } => {
                let columns = columns.iter().map(|(name, kind)| {
                    let column = quote(name);
                    Ok(format!("{column}: {}", quote(kind)))
                });
                let columns = columns.collect::<Result<Vec<_>, Failure>>()?.join(", ");
                // DuckDB takes this much memory at once, and by itself 16 times
                // the longest row.
                let longest = (*longest).max(LONGEST_ROW);
                let buffer = (longest + 1).max(16 * LONGEST_ROW);
                // A value is there if it has quotes, also an empty text.
                format!(
                    "read_csv({}, auto_detect = false, header = false, delim = ',', \
                     new_line = '\\n', max_line_size = {longest}, buffer_size = {buffer}, \
                     quote = '\"', escape = '\"', parallel = false, nullstr = '', \
                     allow_quoted_nulls = false, columns = {{{columns}}})",
                    reader_options(file, allowed)
                )
            }
        })
    }
}

/// DuckDB would add what is in the second file to the first, and follow a link.
/// Our results never have one.
fn refuse_second_file(saved: &Path) -> Result<(), Failure> {
    let mut second = saved.as_os_str().to_owned();
    second.push(".wal");
    let second = Path::new(&second);
    match fs::symlink_metadata(second) {
        Err(_) => Ok(()),
        Ok(_) => Err(Failure::new(format!(
            "{} did not come from Cakrawala. Delete it",
            second.display()
        ))),
    }
}

/// Reads a yes or no. Never guesses, because a wrong guess would go unnoticed.
fn one_answer(
    duckdb: &Connection,
    sql: &str,
    script: &Script<'_>,
) -> Result<choice::Answer, Failure> {
    let columns = columns(duckdb, sql)?;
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

    /// Runs it with something of ours after it.
    fn run_and(&self, duckdb: &Connection, more: &str) -> Result<(), Failure> {
        let text = format!("{}{more}", self.text);
        duckdb.execute_batch(&text).map_err(|error| {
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

/// The name and the type of each column.
pub(super) fn columns(duckdb: &Connection, from: &str) -> Result<Vec<(String, String)>, Failure> {
    let sql = format!("SELECT column_name, column_type FROM (DESCRIBE {from})");
    let mut statement = duckdb.prepare(&sql)?;
    let columns = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(columns.collect::<Result<_, _>>()?)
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
    let kinds = columns
        .iter()
        .map(|(column, kind)| (&column[..], &kind[..]));
    kind::check(duckdb, kinds)?;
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

pub(super) fn no_pattern(path: &str) -> String {
    path.replace('[', "[[]")
        .replace('*', "[*]")
        .replace('?', "[?]")
}

/// The settings that could change a result are fixed here. Changing one means
/// raising `VERSION` in `recipe`. Every connection needs them again.
const SETTINGS: &str = "SET errors_as_json = true;
     SET allow_persistent_secrets = false;
     SET TimeZone = 'UTC';";

pub(super) fn open() -> Result<Connection, Failure> {
    let duckdb = Connection::open_in_memory()?;
    // Otherwise it is `.tmp` in the current folder, which DuckDB may always use.
    // A project can bring a link with that name that leads anywhere.
    duckdb.execute_batch("SET temp_directory = '';")?;
    // Add-ons are programs from the internet. Only we decide to load one.
    duckdb.execute_batch(
        "SET autoinstall_known_extensions = false;
         SET autoload_known_extensions = false;",
    )?;
    duckdb.execute_batch(SETTINGS)?;
    Ok(duckdb)
}

/// Several connections to one DuckDB, each for a thread of its own. This has to
/// happen before its settings are locked.
pub(super) fn connect(duckdb: &Connection, times: usize) -> Result<Vec<Connection>, Failure> {
    let connect = |_| {
        let connection = duckdb.try_clone()?;
        connection.execute_batch(SETTINGS)?;
        Ok(connection)
    };
    (0..times).map(connect).collect()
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

/// Makes DuckDB remember what servers answer.
pub(super) fn open_with_web() -> Result<Connection, Failure> {
    let duckdb = open()?;
    load_httpfs(&duckdb)?;
    duckdb.execute_batch(
        "SET http_timeout = 10; SET http_retries = 1;
         SET redact_http_logs = false; CALL enable_logging('HTTP', storage = 'memory');",
    )?;
    Ok(duckdb)
}

/// Asks for the file's headers and not its content. The log is the only place
/// where DuckDB shows them. Their names are in lowercase.
pub(super) fn headers(
    duckdb: &Connection,
    address: &str,
) -> Result<BTreeMap<String, String>, Failure> {
    duckdb.query_row("SELECT size FROM read_blob(?)", [address], |_| Ok(()))?;
    let headers = duckdb
        .prepare(
            "WITH answers AS (
                 SELECT response.headers AS headers FROM duckdb_logs_parsed('HTTP')
                 WHERE response.status::VARCHAR IN ('OK_200', 'PartialContent_206')
             )
             SELECT lower(header.key), max(header.value)
             FROM answers, unnest(map_entries(headers)) AS _(header) GROUP BY ALL",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(headers)
}

fn remote_version(address: &str) -> Reply {
    let headers = headers(&open_with_web()?, address)?;
    let get = |name: &str| headers.get(name);
    Ok(match (get("etag"), get("last-modified")) {
        (Some(etag), _) => Some(format!("etag {etag}")),
        (None, Some(modified)) => {
            get("content-length").map(|size| format!("modified {modified}, size {size}"))
        }
        (None, None) => None,
    })
}

pub(crate) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The name of a column, whatever is in it.
pub(super) fn name(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// DuckDB's error as `errors_as_json` writes it.
#[derive(Deserialize)]
struct JsonError {
    exception_type: String,
    exception_message: String,
    position: Option<String>,
}

/// What went wrong, and where in the SQL that DuckDB was given.
pub(super) fn explain(error: &duckdb::Error) -> (Failure, Option<usize>) {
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

/// Leaves the position out: only who made the SQL knows whether it is in the user's.
impl From<duckdb::Error> for Failure {
    fn from(error: duckdb::Error) -> Self {
        explain(&error).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::SetBy;

    /// DuckDB adds its folder for temporary files to the ones it may use.
    #[test]
    fn a_locked_duckdb_reaches_no_folder() {
        let duckdb = open().expect("open");
        let lock = "SET enable_external_access = false";
        duckdb.execute_batch(lock).expect("lock");
        let sql = "SELECT current_setting('allowed_directories')::VARCHAR";
        let folders: String = duckdb
            .query_row(sql, [], |row| row.get(0))
            .expect("folders");
        assert_eq!(folders, "[]");
    }

    #[test]
    fn duckdb_fetches_no_add_on_by_itself() {
        let duckdb = open().expect("open");
        for setting in ["autoinstall", "autoload"] {
            let sql = format!("SELECT current_setting('{setting}_known_extensions')");
            let is_on: bool = duckdb
                .query_row(&sql, [], |row| row.get(0))
                .expect("the setting");
            assert!(!is_on, "{setting}");
        }
    }

    /// Which of these texts comes depends on the moment DuckDB looks, so no
    /// query gives each of them every time. The texts of DuckDB 2.0.1, some cut short.
    #[test]
    fn running_out_names_the_limit_that_was_passed() {
        let limits = Limits::new(SetBy::Project, None, Some(1), Some(2));
        let while_saving = "IO error: Checkpoint failed for database \"output 0\". The database \
            has been invalidated. Original error: could not allocate block of size 16.0 KiB \
            (21.9 KiB/1 byte used)";
        let memory = limits.memory.map(Over::Memory);
        let disk = limits.disk.map(Over::Disk);
        for (text, over) in [
            (while_saving, memory),
            ("Out of Memory Error: could not allocate block", memory),
            (
                "Out of Memory Error: This limit was set by the 'max_temp_directory_size' setting.",
                disk,
            ),
            ("IO error: Checkpoint failed for another reason", None),
            ("Conversion Error: 'out of memory error' is no number", None),
        ] {
            let of = |limits| as_limit(Failure::new(text), limits).message;
            let expected = over.map_or(text.to_owned(), |over| Failure::over(over).message);
            assert_eq!(of(&limits), expected);
            assert_eq!(of(&Limits::default()), text, "not a limit of ours");
        }
    }
}
