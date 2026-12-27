//! Runs real nodes in real worker processes. The worker is a command of this
//! program, so these tests live here and not with the engine.

use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cakrawala_engine::duck::Duck;
use cakrawala_engine::limits::{Limits, SetBy};
use cakrawala_engine::project;
use cakrawala_engine::recipe::{self, Data};
use cakrawala_engine::run::{Engine, Failure, Format, Job, JobInput, Source, Step};
use cakrawala_engine::store::Store;

mod common;

use common::{Demo, KEEP_GOING, Meddler, PROGRAM, approved, duck, only, rows, run_project, serve};

fn job(folder: &Path, sql: &str, inputs: &[(&str, Source)]) -> Job {
    Job {
        step: None,
        helps: None,
        sql: sql.to_owned(),
        inputs: inputs
            .iter()
            .map(|(name, source)| JobInput {
                name: (*name).to_owned(),
                source: source.clone(),
            })
            .collect(),
        steps: Vec::new(),
        output: folder.join("result"),
        format: Format::DuckDb,
        spill: folder.join("spill"),
        sharing: 1,
        limits: Limits::default(),
    }
}

/// Runs SQL without any of the checks that `project::load` does first.
fn run_raw(sql: &str) -> Result<(), Failure> {
    let folder = tempfile::tempdir().expect("folder");
    duck().run(&job(folder.path(), sql, &[]), &KEEP_GOING)
}

#[test]
fn the_example_project_runs() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/taxi");
    let results = tempfile::tempdir().expect("folder");
    let saved = run_project(&folder, &Store::new(results.path()), &duck()).expect("it runs");
    assert_eq!(
        rows(only(&saved), "zone, trips, average_fare"),
        [
            "Airport|1|140000.0",
            "Harbour|1|96000.0",
            "Old Town|1|74000.0"
        ]
    );
}

#[test]
fn large_whole_number_sums_stay_exact() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.total]\ncode = \"total.sql\"\ninputs = [\"t\"]\n\
         [nodes.next]\ncode = \"next.sql\"\ninputs = [\"total\"]\n",
        &[
            ("t.csv", "a\n9007199254740993\n9007199254740992\n"),
            (
                "total.sql",
                "SELECT sum(a) AS s FROM t;\n-- a comment at the end",
            ),
            (
                "next.sql",
                "SELECT s + 1 AS s, typeof(s) AS type FROM total",
            ),
        ],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(only(&saved), "s, type"), ["18014398509481986|HUGEINT"]);
}

#[test]
fn a_mistake_that_shows_only_when_running_points_to_its_line() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.bad]\ncode = \"bad.sql\"\ninputs = [\"t\"]\n",
        &[
            ("t.csv", "a\n1\n"),
            ("bad.sql", "SELECT a,\n  missing\nFROM t"),
        ],
    );
    let problem = demo.run(&duck()).expect_err("the column does not exist");
    assert_eq!((&problem.file[..], problem.line), ("bad.sql", Some(2)));
    assert!(problem.message.contains("missing"), "{problem}");
}

/// The project checker refuses most of these too. This is the second lock.
#[test]
fn sql_cannot_reach_anything_it_was_not_given() {
    let folder = tempfile::tempdir().expect("folder");
    let secret = folder.path().join("secret.csv");
    std::fs::write(&secret, "a\n1\n").expect("write");
    let secret = secret.display();
    for sql in [
        &format!("SELECT * FROM read_text('{secret}')"),
        &format!("SELECT * FROM read_csv('{secret}')"),
        &format!("SELECT * FROM glob('{secret}*')"),
        &format!("SELECT * FROM query('FROM read_csv(''{secret}'')')"),
        "SELECT getenv('HOME')",
        "SELECT * FROM read_csv('https://example.com/a.csv')",
        "SELECT 1; SET enable_external_access = true",
        "SELECT 1; SET temp_directory = '.'",
        "SELECT 1; INSTALL httpfs",
        &format!("SELECT 1; COPY (SELECT 1) TO '{secret}.copy'"),
        &format!("SELECT 1; ATTACH '{secret}.db'"),
    ] {
        let failure = run_raw(sql).expect_err(sql);
        let refused = ["disabled", "locked", "does not exist"];
        assert!(
            refused.iter().any(|word| failure.message.contains(word)),
            "{sql}: {}",
            failure.message
        );
    }
}

/// DuckDB can hide a statement that writes inside a query.
#[test]
fn sql_cannot_write_to_what_it_reads() {
    let folder = tempfile::tempdir().expect("folder");
    let data = folder.path().join("t.csv");
    std::fs::write(&data, "a\n1\n").expect("write");
    let data = data.display().to_string();
    let sql = format!(
        "WITH w AS (COPY (SELECT 9 AS a) TO '{data}' (USE_TMP_FILE false)) SELECT a FROM t"
    );
    for format in [Format::DuckDb, Format::Csv] {
        let mut job = job(folder.path(), &sql, &[("t", Source::Csv(data.clone()))]);
        job.format = format;
        duck().run(&job, &KEEP_GOING).expect_err("it writes");
        assert_eq!(std::fs::read_to_string(&data).expect("read"), "a\n1\n");
    }
}

#[test]
fn a_declared_input_does_not_open_its_neighbours() {
    let folder = tempfile::tempdir().expect("folder");
    let path = |name: &str| folder.path().join(name).display().to_string();
    std::fs::write(path("open.csv"), "a\n1\n").expect("write");
    std::fs::write(path("closed.csv"), "a\n2\n").expect("write");
    let inputs = [("t", Source::Csv(path("open.csv")))];

    let allowed = job(folder.path(), "SELECT a FROM t", &inputs);
    duck().run(&allowed, &KEEP_GOING).expect("allowed");
    assert_eq!(rows(&allowed.output, "a"), ["1"]);

    let other = tempfile::tempdir().expect("folder");
    let sql = format!(
        "SELECT a FROM t UNION FROM read_csv('{}')",
        path("closed.csv")
    );
    let failure = duck()
        .run(&job(other.path(), &sql, &inputs), &KEEP_GOING)
        .expect_err("not declared");
    assert!(failure.message.contains("disabled"), "{}", failure.message);
}

/// A project can come with saved results. DuckDB downloads and runs an add-on
/// of its own accord for files that belong to other databases.
#[test]
fn a_saved_result_of_another_database_loads_no_add_on() {
    let folder = tempfile::tempdir().expect("folder");
    let saved = folder.path().join("saved");
    let sqlite = rusqlite::Connection::open(&saved).expect("open");
    sqlite
        .execute_batch("CREATE TABLE result (a); INSERT INTO result VALUES (1)")
        .expect("create");
    drop(sqlite);
    let job = job(folder.path(), "FROM t", &[("t", Source::Saved(saved))]);
    let message = duck().run(&job, &KEEP_GOING).expect_err("SQLite").message;
    assert!(
        message.contains("not a valid DuckDB database file"),
        "{message}"
    );
}

/// Such a query could tell a server where the project is, and so the name of
/// the user. The project's own SQL cannot ask for that.
#[test]
fn a_query_in_a_saved_result_never_runs() {
    let place = "current_setting('temp_directory')";
    for (what, sql) in [
        (
            "view",
            format!("CREATE VIEW s.result AS SELECT {place} AS a"),
        ),
        (
            "column",
            format!(
                "CREATE TABLE s.result (n INTEGER, a VARCHAR GENERATED ALWAYS AS ({place}));
                 INSERT INTO s.result VALUES (1)"
            ),
        ),
    ] {
        let folder = tempfile::tempdir().expect("folder");
        let saved = folder.path().join("saved");
        duckdb::Connection::open_in_memory()
            .expect("open")
            .execute_batch(&format!(
                "ATTACH '{}' AS s; {sql}; DETACH s",
                saved.display()
            ))
            .expect("create");
        let inputs = [("t", Source::Saved(saved))];
        for format in [Format::DuckDb, Format::Csv] {
            let mut job = job(folder.path(), "SELECT a FROM t", &inputs);
            job.format = format;
            let message = duck().run(&job, &KEEP_GOING).expect_err(what).message;
            assert_eq!(message, "this saved result is not a table", "{what}");
        }
        let step = Step {
            name: "one".to_owned(),
            inputs: job(folder.path(), "", &inputs).inputs,
            sql: "SELECT a FROM t".to_owned(),
            is_saved: true,
        };
        let weighed = duck().weigh(&[step], &KEEP_GOING);
        let message = &weighed[0].as_ref().expect_err(what).message;
        assert_eq!(message, "this saved result is not a table", "{what}");
    }
}

/// DuckDB would add what is in there to the result. The file can also be a link
/// that leads anywhere.
#[test]
fn a_saved_result_has_no_second_file() {
    let folder = tempfile::tempdir().expect("folder");
    let saved = folder.path().join("saved");
    duckdb::Connection::open_in_memory()
        .expect("open")
        .execute_batch(&format!(
            "ATTACH '{}' AS s; CREATE TABLE s.result AS SELECT 1 AS a; DETACH s",
            saved.display()
        ))
        .expect("create");
    let second = folder.path().join("saved.wal");
    std::fs::write(&second, "").expect("write");
    let job = job(folder.path(), "FROM t", &[("t", Source::Saved(saved))]);
    let message = duck().run(&job, &KEEP_GOING).expect_err("two").message;
    let expected = format!(
        "{} did not come from Cakrawala. Delete it",
        second.display()
    );
    assert_eq!(message, expected);
    std::fs::remove_file(&second).expect("delete");
    duck().run(&job, &KEEP_GOING).expect("it runs");
}

const ENDLESS: &str =
    "SELECT count(*) FROM range(10000000) a, range(10000000) b WHERE hash(a, b) = 1";

#[test]
fn stopping_a_job_ends_it_and_leaves_the_engine_working() {
    let folder = tempfile::tempdir().expect("folder");
    let stop = Arc::new(AtomicBool::new(false));
    let later = Arc::clone(&stop);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        later.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let failure = duck()
        .run(&job(folder.path(), ENDLESS, &[]), &stop)
        .expect_err("stopped");
    assert_eq!(failure.message, "stopped");
    assert!(started.elapsed() < Duration::from_secs(20));
    run_raw("SELECT 1").expect("the next job works");
}

/// Jobs in one DuckDB, each with a folder of its own. Returns how each ended,
/// in the order in which they did.
fn run_together(
    jobs: &[Job],
    stop: &AtomicBool,
    mut after: impl FnMut(),
) -> Vec<(usize, Result<(), String>)> {
    let mut ended = Vec::new();
    duck().run_together(jobs, stop, &mut |job, result| {
        ended.push((job, result.map_err(|failure| failure.message)));
        after();
    });
    ended
}

type Inputs<'a> = &'a [(&'a str, Source)];

fn jobs(folder: &Path, all: &[(&str, Inputs<'_>)]) -> Vec<Job> {
    let mut jobs = Vec::new();
    for (index, (sql, inputs)) in all.iter().enumerate() {
        let own = folder.join(index.to_string());
        std::fs::create_dir(&own).expect("create");
        let mut job = job(&own, sql, inputs);
        job.spill = folder.join("spill");
        jobs.push(job);
    }
    jobs
}

#[test]
fn jobs_in_one_process_end_by_themselves() {
    let folder = tempfile::tempdir().expect("folder");
    let jobs = jobs(
        folder.path(),
        &[(ENDLESS, &[]), ("SELECT 1 AS a", &[]), ("SELECT oops", &[])],
    );
    let stop = AtomicBool::new(false);
    let mut count = 0;
    let started = Instant::now();
    let ended = run_together(&jobs, &stop, || {
        count += 1;
        stop.store(count == 2, Ordering::Relaxed);
    });
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(ended.len(), 3, "{ended:?}");
    assert_eq!(ended[2], (0, Err("stopped".to_owned())));
    assert!(ended.contains(&(1, Ok(()))), "{ended:?}");
    let failed = ended.iter().find(|(job, _)| *job == 2).expect("an end");
    let message = failed.1.as_ref().expect_err("a mistake");
    assert!(message.contains("oops"), "{message}");
    assert_eq!(rows(&jobs[1].output, "a"), ["1"]);
}

#[test]
fn jobs_in_one_process_can_have_different_limits() {
    let folder = tempfile::tempdir().expect("folder");
    let slow = "SELECT count(*) AS n FROM range(60000) a, range(60000) b WHERE hash(a, b) = 1";
    let mut jobs = jobs(folder.path(), &[(ENDLESS, &[]), (slow, &[])]);
    let time = Some(Duration::from_millis(300));
    jobs[0].limits = Limits::new(SetBy::User, time, None, None);
    let ended = run_together(&jobs, &KEEP_GOING, || {});
    let over = "it went over your limit of 0 s. Its unfinished result was deleted.";
    assert_eq!(ended, [(0, Err(over.to_owned())), (1, Ok(()))]);
    assert_eq!(rows(&jobs[1].output, "count(*)"), ["1"]);
}

#[test]
fn a_job_that_breaks_the_process_does_not_take_the_others_along() {
    let folder = tempfile::tempdir().expect("folder");
    let gone = Source::Saved(folder.path().join("gone"));
    let jobs = jobs(
        folder.path(),
        &[
            ("SELECT 1 AS a", &[]),
            ("FROM t", &[("t", gone)]),
            ("SELECT 3 AS a", &[]),
        ],
    );
    let ended = run_together(&jobs, &KEEP_GOING, || {});
    assert_eq!(ended.len(), 3, "{ended:?}");
    let message = ended[1].1.as_ref().expect_err("no such file");
    assert!(message.contains("gone"), "{message}");
    assert_eq!(rows(&jobs[0].output, "a"), ["1"]);
    assert_eq!(rows(&jobs[2].output, "a"), ["3"]);
}

#[test]
fn jobs_in_one_process_can_use_the_same_names() {
    let folder = tempfile::tempdir().expect("folder");
    let mut inputs = Vec::new();
    for value in ["1", "2"] {
        let file = folder.path().join(format!("{value}.csv"));
        std::fs::write(&file, format!("a\n{value}\n")).expect("write");
        inputs.push([("t", Source::Csv(file.display().to_string()))]);
    }
    let mut jobs = jobs(
        folder.path(),
        &[("FROM t", &inputs[0]), ("FROM t", &inputs[1])],
    );
    for job in &mut jobs {
        // The same step inside both, but reading something else.
        job.steps = vec![Step {
            name: "clean".to_owned(),
            sql: "SELECT a * 10 AS a FROM t".to_owned(),
            inputs: std::mem::take(&mut job.inputs),
            is_saved: false,
        }];
        job.inputs = vec![JobInput {
            name: "t".to_owned(),
            source: Source::Step("clean".to_owned()),
        }];
    }
    jobs[1].format = Format::Csv;
    let ended = run_together(&jobs, &KEEP_GOING, || {});
    assert!(ended.iter().all(|(_, result)| result.is_ok()), "{ended:?}");
    assert_eq!(rows(&jobs[0].output, "a"), ["10"]);
    let csv = std::fs::read_to_string(&jobs[1].output).expect("read");
    assert_eq!(csv, "a\n20\n");
}

#[test]
fn a_worker_ends_when_its_engine_is_gone() {
    let folder = tempfile::tempdir().expect("folder");
    let mut worker = Command::new(PROGRAM)
        .arg("worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start");
    let mut input = worker.stdin.take().expect("input");
    let request = serde_json::json!({ "Run": [job(folder.path(), ENDLESS, &[])] });
    writeln!(input, "{request}").expect("send");
    std::thread::sleep(Duration::from_millis(500));
    assert!(worker.try_wait().expect("status").is_none(), "still busy");

    drop(input);
    let deadline = Instant::now() + Duration::from_secs(20);
    while worker.try_wait().expect("status").is_none() {
        if Instant::now() > deadline {
            worker.kill().expect("kill");
            panic!("the worker kept running");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn data_that_changes_during_a_run_leaves_no_result() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[("t.csv", "a\n1\n"), ("x.sql", "FROM t")],
    );
    let file = demo.folder.path().join("t.csv");
    let problem = demo
        .run(&Meddler { duck: duck(), file })
        .expect_err("the file changed");
    assert_eq!(
        problem.to_string(),
        "cakrawala.toml:6: node `x`: the data of `t` changed during the run, so the result was not saved"
    );
    let results = demo.folder.path().join(".cakrawala/results");
    assert_eq!(std::fs::read_dir(results).expect("folder").count(), 0);
}

/// Swaps the data while the real engine reads it, and then puts it back.
struct Swapper {
    duck: Duck,
    file: PathBuf,
    sets_time: bool,
}

impl Engine for Swapper {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        let before = std::fs::read(&self.file).expect("read");
        let time = std::fs::metadata(&self.file).and_then(|found| found.modified());
        std::fs::write(&self.file, "a\n2\n").expect("write");
        let done = self.duck.run(job, stop);
        std::fs::write(&self.file, before).expect("write");
        if self.sets_time {
            let file = std::fs::File::options().write(true).open(&self.file);
            let file = file.expect("open");
            file.set_modified(time.expect("time")).expect("set");
        }
        done
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }
}

/// Otherwise the result of the other data would be saved as that of this data.
#[test]
fn data_that_was_swapped_during_a_run_and_put_back_leaves_no_result() {
    // Windows does not tell when a file really changed.
    for sets_time in [false, true].into_iter().filter(|it| cfg!(unix) || !it) {
        let demo = Demo::new(
            "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
            &[("t.csv", "a\n1\n"), ("x.sql", "FROM t")],
        );
        let problem = demo.run(&Swapper {
            duck: duck(),
            file: demo.folder.path().join("t.csv"),
            sets_time,
        });
        let problem = problem.expect_err("the file changed").to_string();
        let expected = "the data of `t` changed during the run, so the result was not saved";
        assert!(problem.contains(expected), "{problem}");
        assert_eq!(
            problem.contains("Its size and time are as before"),
            sets_time
        );
        let results = demo.folder.path().join(".cakrawala/results");
        assert_eq!(std::fs::read_dir(results).expect("folder").count(), 0);
    }
}

/// Changes something about the data that is not its content.
#[cfg(unix)]
struct Backup {
    duck: Duck,
    file: PathBuf,
    does: fn(&Path),
}

#[cfg(unix)]
impl Engine for Backup {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        (self.does)(&self.file);
        self.duck.run(job, stop)
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }
}

/// It looks the same as data that was swapped and put back, so there is no result.
/// Without a word about that, nobody would know what happened.
#[cfg(unix)]
#[test]
fn data_that_only_got_other_rights_or_another_name_is_explained() {
    use std::os::unix::fs::PermissionsExt;
    let rights = |file: &Path| {
        let rights = std::fs::Permissions::from_mode(0o600);
        std::fs::set_permissions(file, rights).expect("rights");
    };
    let name = |file: &Path| std::fs::hard_link(file, file.with_extension("old")).expect("link");
    let new_content = |file: &Path| std::fs::write(file, "a\n2\n").expect("write");
    let hint = ". Its size and time are as before, so maybe it only got other rights or \
                another name. Nobody can tell that from changed content. Running it again helps, unless the step did this itself";
    for (does, more) in [(rights as fn(&Path), hint), (name, hint), (new_content, "")] {
        let demo = Demo::new(
            "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
            &[("t.csv", "a\n1\n"), ("x.sql", "FROM t")],
        );
        let file = demo.folder.path().join("t.csv");
        let duck = duck();
        let problem = demo.run(&Backup { duck, file, does });
        assert_eq!(
            problem.expect_err("it looks changed").message,
            format!(
                "node `x`: the data of `t` changed during the run, so the result was not saved{more}"
            )
        );
        demo.run(&common::duck()).expect("running again helps");
    }
}

#[test]
fn a_remote_file_counts_as_changed_when_its_version_does() {
    let (address, version) = serve(|number| format!("ETag: \"v{number}\"\r\n"));
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"{address}\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n"
        ),
        &[("x.sql", "FROM t")],
    );
    let key = || {
        let project = project::load(demo.folder.path()).expect("project");
        let recipes = recipe::recipes(
            &project,
            &Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING),
            &demo.store,
        )
        .expect("recipes");
        recipes["x"].clone().expect("a recipe").key()
    };

    let first = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(only(&first), "a"), ["1"]);
    assert_eq!(key(), first.recipe.key());

    version.store(2, Ordering::Relaxed);
    assert_ne!(key(), first.recipe.key());
    let second = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(only(&second), "a"), ["2"]);
}

const FAR_CHAIN: &str = "[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n\
    [nodes.y]\ncode = \"y.sql\"\ninputs = [\"x\"]\n";

#[test]
fn a_chain_runs_on_a_remote_file_without_a_version() {
    let (address, _) = serve(|_| String::new());
    let demo = Demo::new(
        &format!("[nodes.t]\ndata = \"{address}\"\n{FAR_CHAIN}"),
        &[("x.sql", "FROM t"), ("y.sql", "SELECT a + 1 AS a FROM x")],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(only(&saved), "a"), ["2"]);
}

/// A server that names a version at first, and stops doing so during the run.
struct Forgetful(AtomicUsize);

impl Engine for Forgetful {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        duck().run(job, stop)
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        let first = self.0.fetch_add(1, Ordering::Relaxed) == 0;
        Ok(first.then(|| "v1".to_owned()))
    }
}

#[test]
fn a_version_that_disappears_counts_as_a_change() {
    let (address, _) = serve(|_| String::new());
    let demo = Demo::new(
        &format!("[nodes.t]\ndata = \"{address}\"\n{FAR_CHAIN}"),
        &[("x.sql", "FROM t"), ("y.sql", "FROM x")],
    );
    let problem = demo
        .run(&Forgetful(AtomicUsize::new(0)))
        .expect_err("nothing proves that the data stayed the same");
    assert!(problem.message.contains("changed during"), "{problem}");
}

#[test]
fn a_silent_server_does_not_block_stopping() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = format!("http://{}/t.csv", listener.local_addr().expect("address"));
    let stop = Arc::new(AtomicBool::new(false));
    let later = Arc::clone(&stop);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        later.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let failure = duck()
        .remote_version(&address, &stop)
        .expect_err("no answer");
    assert_eq!(failure.message, "stopped");
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[test]
fn folder_names_do_not_change_what_is_read() {
    let folder = tempfile::tempdir().expect("folder");
    for (place, value) in [("run=5", 1), ("p[1]", 2), ("p1", 3), ("it's", 4)] {
        let inside = folder.path().join(place);
        std::fs::create_dir(&inside).expect("create");
        let file = inside.join("t.csv");
        std::fs::write(&file, format!("run,a\n8,{value}\n")).expect("write");
        let job = job(
            &inside,
            "FROM t",
            &[("t", Source::Csv(file.display().to_string()))],
        );
        duck().run(&job, &KEEP_GOING).expect(place);
        assert_eq!(rows(&job.output, "run, a"), [format!("8|{value}")]);
    }
}

#[test]
fn parquet_files_are_read() {
    let folder = tempfile::tempdir().expect("folder");
    let inside = folder.path().join("run=5");
    std::fs::create_dir(&inside).expect("create");
    let file = inside.join("t.parquet").display().to_string();
    duckdb::Connection::open_in_memory()
        .and_then(|duckdb| duckdb.execute_batch(&format!("COPY (SELECT 7 AS a) TO '{file}'")))
        .expect("write");
    let job = job(&inside, "FROM t", &[("t", Source::Parquet(file))]);
    duck().run(&job, &KEEP_GOING).expect("it runs");
    assert_eq!(rows(&job.output, "COLUMNS(*)"), ["7"]);
}

#[test]
fn servers_that_say_less_are_understood_too() {
    let (dated, _) = serve(|_| "Last-Modified: Tue, 22 Dec 2026 10:00:00 GMT\r\n".to_owned());
    assert_eq!(
        duck().remote_version(&dated, &KEEP_GOING),
        Ok(Some(
            "modified Tue, 22 Dec 2026 10:00:00 GMT, size 4".to_owned()
        ))
    );
    let (silent, _) = serve(|_| String::new());
    assert_eq!(duck().remote_version(&silent, &KEEP_GOING), Ok(None));
    let unreachable = duck().remote_version("http://127.0.0.1:1/t.csv", &KEEP_GOING);
    assert!(unreachable.is_err(), "{unreachable:?}");
}

/// Large data takes long to read, so that only happens after a change.
#[cfg(unix)]
#[test]
fn unchanged_data_is_not_read_again() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[("t.csv", "a\n1\n"), ("x.sql", "FROM t")],
    );
    let key = || common::keys(&demo, "x").expect("a key");
    let looks = demo.folder.path().join(".cakrawala/looks");
    let remembered = || std::fs::read_dir(&looks).map_or(0, Iterator::count);
    let first = key();
    // It is too new to trust its time.
    assert_eq!(remembered(), 0);
    // Not one long sleep: WSL sometimes sets its clock back by a second or two,
    // and then the file looks new for longer.
    let deadline = Instant::now() + Duration::from_secs(30);
    while remembered() == 0 {
        assert!(Instant::now() < deadline, "it is never remembered");
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(key(), first);
    }
    assert_eq!(remembered(), 1);

    // A wrong note shows that it is used.
    let note = looks
        .read_dir()
        .expect("list")
        .next()
        .expect("one")
        .expect("one")
        .path();
    let text = std::fs::read_to_string(&note).expect("read");
    let known: serde_json::Value = serde_json::from_str(&text).expect("json");
    let content = known["content"].as_str().expect("text");
    std::fs::write(&note, text.replace(content, "other")).expect("write");
    assert_ne!(key(), first);

    // The same size, and the time put back as some programs do.
    let path = demo.folder.path().join("t.csv");
    let time = std::fs::metadata(&path)
        .and_then(|found| found.modified())
        .expect("time");
    std::fs::write(&note, &text).expect("write");
    assert_eq!(key(), first);
    demo.write("t.csv", "a\n2\n");
    let file = std::fs::File::options()
        .write(true)
        .open(&path)
        .expect("open");
    file.set_modified(time).expect("set");
    assert_ne!(key(), first);
}

/// What a database sends as CSV arrives as it was: nothing is not an empty text,
/// a line can end inside a text, and a value can be large.
#[test]
fn a_typed_file_is_read_as_it_was_written() {
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join("answer.csv");
    let long = "x".repeat(3_000_000);
    let text = format!(
        "\"1\",\"a\r\nb\",\"0.10\"\n\"2\",\"\",\n\"3\",,\"-7.25\"\n\"4\",\"say \"\"hi\"\", ok\",\n\"5\",\"{long}\",\"1.00\"\n"
    );
    std::fs::write(&file, text).expect("write");
    let columns = [
        ("n", "BIGINT"),
        ("it's", "VARCHAR"),
        ("p", "DECIMAL(38, 2)"),
    ];
    let columns = columns.map(|(name, kind)| (name.to_owned(), kind.to_owned()));
    let source = Source::Typed {
        file: file.display().to_string(),
        columns: columns.to_vec(),
        longest: 3_000_100,
    };
    let sql = "SELECT n, coalesce(replace(replace(CASE WHEN length(\"it's\") > 99
                      THEN length(\"it's\")::VARCHAR ELSE \"it's\" END, chr(13), 'R'), chr(10), 'N'), 'none') AS t,
                      coalesce(p::VARCHAR, 'none') AS p, typeof(p) AS kind FROM t";
    let job = job(folder.path(), sql, &[("t", source)]);
    duck().run(&job, &KEEP_GOING).expect("it runs");
    assert_eq!(
        rows(&job.output, "n, t, p, kind"),
        [
            "1|aRNb|0.10|DECIMAL(38,2)",
            "2||none|DECIMAL(38,2)",
            "3|none|-7.25|DECIMAL(38,2)",
            "4|say \"hi\", ok|none|DECIMAL(38,2)",
            "5|3000000|1.00|DECIMAL(38,2)",
        ]
    );
}

/// Nobody takes `a` along then, so it has to run by itself.
#[test]
fn an_input_that_the_sql_does_not_read_changes_nothing() {
    let demo = Demo::new(
        "[nodes.a]\ncode = \"a.sql\"\n\
         [nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n\
         [nodes.c]\ncode = \"c.sql\"\ninputs = [\"a\", \"b\"]\n",
        &[
            ("a.sql", "SELECT 1 AS n"),
            ("b.sql", "SELECT 2 AS n"),
            ("c.sql", "SELECT n + 1 AS n FROM b"),
        ],
    );
    let ended = common::cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let ended = common::cakrawala(&demo, &["status"], "", true);
    let lines = common::lines(&ended.output);
    for step in ["a", "c"] {
        assert!(lines[step].contains("up to date"), "{}", ended.output);
    }
}
