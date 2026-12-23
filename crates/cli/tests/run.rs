//! Runs real nodes in real worker processes. The worker is a command of this
//! program, so these tests live here and not with the engine.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cakrawala_engine::Problem;
use cakrawala_engine::duck::Duck;
use cakrawala_engine::project;
use cakrawala_engine::recipe::{self, Data};
use cakrawala_engine::run::{self, Engine, Failure, Job, JobInput, Source};
use cakrawala_engine::store::{Saved, Store};

const PROGRAM: &str = env!("CARGO_BIN_EXE_cakrawala");
static KEEP_GOING: AtomicBool = AtomicBool::new(false);

fn duck() -> Duck {
    Duck::new(PROGRAM.into())
}

fn job(folder: &Path, sql: &str, inputs: &[(&str, Source)]) -> Job {
    Job {
        sql: sql.to_owned(),
        inputs: inputs
            .iter()
            .map(|(name, source)| JobInput {
                name: (*name).to_owned(),
                source: source.clone(),
            })
            .collect(),
        output: folder.join("result"),
        spill: folder.join("spill"),
    }
}

/// Runs SQL without any of the checks that `project::load` does first.
fn run_raw(sql: &str) -> Result<(), Failure> {
    let folder = tempfile::tempdir().expect("folder");
    duck().run(&job(folder.path(), sql, &[]), &KEEP_GOING)
}

/// The result as text, one line per row.
fn rows(result: &Path, columns: &str) -> Vec<String> {
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let path = result.display().to_string().replace('\'', "''");
    duckdb
        .execute_batch(&format!("ATTACH '{path}' AS r (READ_ONLY)"))
        .expect("attach");
    duckdb
        .prepare(&format!(
            "SELECT concat_ws('|', {columns}) FROM r.result ORDER BY ALL"
        ))
        .expect("query")
        .query_map([], |row| row.get(0))
        .expect("query")
        .collect::<Result<_, _>>()
        .expect("rows")
}

struct Demo {
    folder: tempfile::TempDir,
    store: Store,
}

impl Demo {
    fn new(nodes: &str, files: &[(&str, &str)]) -> Self {
        let folder = tempfile::tempdir().expect("folder");
        let manifest = format!("[project]\nname = \"demo\"\nformat = 1\n{nodes}");
        std::fs::write(folder.path().join("cakrawala.toml"), manifest).expect("write");
        for (path, content) in files {
            std::fs::write(folder.path().join(path), content).expect("write");
        }
        let store = Store::new(folder.path());
        Self { folder, store }
    }

    fn run(&self, engine: &dyn Engine) -> Result<Saved, Problem> {
        run_project(self.folder.path(), &self.store, engine)
    }
}

/// Runs every SQL node in order and returns the result of the last one.
fn run_project(folder: &Path, store: &Store, engine: &dyn Engine) -> Result<Saved, Problem> {
    let project = project::load(folder).expect("a valid project");
    let data = Data::look(&project, engine, &KEEP_GOING);
    let mut last = None;
    for node in &project.nodes {
        if project.code.contains_key(&node.name) {
            let recipes = recipe::recipes(&project, &data, store).expect("recipes");
            let recipe = recipes[&node.name].clone().expect("a recipe");
            let saved = run::node(&project, node, &data, &recipe, store, engine, &KEEP_GOING)?;
            last = Some(saved);
        }
    }
    Ok(last.expect("a SQL node"))
}

#[test]
fn the_example_project_runs() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/taxi");
    let results = tempfile::tempdir().expect("folder");
    let saved = run_project(&folder, &Store::new(results.path()), &duck()).expect("it runs");
    assert_eq!(
        rows(&saved.path, "zone, trips, average_fare"),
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
    assert_eq!(rows(&saved.path, "s, type"), ["18014398509481986|HUGEINT"]);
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
    let request = serde_json::json!({ "Run": job(folder.path(), ENDLESS, &[]) });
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

/// Changes the data file just after the real engine has read it.
struct Meddler {
    file: PathBuf,
}

impl Engine for Meddler {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        let done = duck().run(job, stop);
        std::fs::write(&self.file, "a\n2\n").expect("write");
        done
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has only local files")
    }
}

#[test]
fn data_that_changes_during_a_run_leaves_no_result() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"t\"]\n",
        &[("t.csv", "a\n1\n"), ("x.sql", "FROM t")],
    );
    let file = demo.folder.path().join("t.csv");
    let problem = demo.run(&Meddler { file }).expect_err("the file changed");
    assert_eq!(
        problem.to_string(),
        "cakrawala.toml:6: node `x`: the data of `t` changed during the run, so the result was not saved"
    );
    let results = demo.folder.path().join(".cakrawala/results");
    assert_eq!(std::fs::read_dir(results).expect("folder").count(), 0);
}

/// A small web server for one CSV file. Its content changes with each version.
fn serve(headers: fn(usize) -> String) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = format!("http://{}/t.csv", listener.local_addr().expect("address"));
    let version = Arc::new(AtomicUsize::new(1));
    let current = Arc::clone(&version);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("stream");
            let number = current.load(Ordering::Relaxed);
            let request: Vec<String> = BufReader::new(stream.try_clone().expect("clone"))
                .lines()
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .collect();
            let body = format!("a\n{number}\n");
            let head_only = request.first().is_some_and(|line| line.starts_with("HEAD"));
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n{}",
                body.len(),
                headers(number),
                if head_only { "" } else { &body }
            );
        }
    });
    (address, version)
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
            &Data::look(&project, &duck(), &KEEP_GOING),
            &demo.store,
        )
        .expect("recipes");
        recipes["x"].clone().expect("a recipe").key()
    };

    let first = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(&first.path, "a"), ["1"]);
    assert_eq!(key(), first.recipe.key());

    version.store(2, Ordering::Relaxed);
    assert_ne!(key(), first.recipe.key());
    let second = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(&second.path, "a"), ["2"]);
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
    assert_eq!(rows(&saved.path, "a"), ["2"]);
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
