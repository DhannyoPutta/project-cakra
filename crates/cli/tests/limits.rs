//! Steps that go over a limit: they end, count as failed and leave nothing.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod common;

use cakrawala_engine::flow::{self, End, Plan};
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::project;
use cakrawala_engine::recipe::Data;
use cakrawala_engine::run::{Context, Engine, Failure, Job};

use common::{
    Demo, Ended, KEEP_GOING, Script, approved, cakrawala, duck, lines, results, script,
    serve_and_count,
};

const ENDLESS: &str =
    "SELECT count(*) AS n FROM range(10000000) a, range(10000000) b WHERE hash(a, b) = 1";

/// Generous, because the computer can be busy. By hand it is about a second.
const SOON: Duration = Duration::from_secs(15);

/// Starts another process that writes to a file again and again, and waits.
fn endless() -> Script {
    script(
        "(while true; do echo x >> beats; sleep 0.05; done) &\nwait\n",
        "Start-Process pwsh -NoNewWindow -ArgumentList '-NoProfile', '-Command', \
         \"while (`$true) { 'x' | Add-Content beats; Start-Sleep -Milliseconds 50 }\"\nStart-Sleep 600\n",
    )
}

/// Runs the project until it ends by itself, and makes sure that nothing is
/// left of the steps that did not finish.
fn run(demo: &Demo) -> Ended {
    let started = Instant::now();
    let ended = cakrawala(demo, &["run"], "", true);
    assert!(started.elapsed() < SOON, "{}", ended.errors);
    let drafts = fs::read_dir(demo.folder.path().join(".cakrawala/drafts"));
    let left: Vec<_> = drafts.expect("folder").flatten().collect();
    assert!(left.is_empty(), "{left:?}");
    assert_no_process(demo.folder.path());
    ended
}

/// All our processes work in the folder of the project.
#[cfg(target_os = "linux")]
fn assert_no_process(folder: &Path) {
    let find = || {
        let processes = fs::read_dir("/proc").expect("/proc").flatten();
        let mut inside = processes.filter(|process| {
            fs::read_link(process.path().join("cwd")).is_ok_and(|place| place == folder)
        });
        inside
            .next()
            .map(|process| fs::read_to_string(process.path().join("cmdline")))
    };
    // The one that waits for the end of Cakrawala needs a moment to see it.
    let deadline = Instant::now() + Duration::from_secs(5);
    while let Some(process) = find() {
        assert!(Instant::now() < deadline, "still running: {process:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(not(target_os = "linux"))]
fn assert_no_process(folder: &Path) {
    let size = || fs::metadata(folder.join("beats")).map_or(0, |beats| beats.len());
    std::thread::sleep(Duration::from_millis(500));
    let before = size();
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(size(), before, "something is still running");
}

const TOO_LONG: &str =
    "it went over the limit of 1 s in cakrawala.toml. Its unfinished result was deleted.";

#[test]
fn an_endless_query_and_an_endless_program_end_and_leave_nothing() {
    let step = endless();
    let demo = Demo::new(
        &format!(
            "[nodes.query]\ncode = \"query.sql\"\nlimits = {{ time = \"1 s\" }}\n\
             [nodes.program]\nrun = [{}]\ngives = \"txt\"\nlimits = {{ time = \"1 s\" }}\n\
             [nodes.next]\ncode = \"next.sql\"\ninputs = [\"query\"]\n\
             [nodes.other]\ncode = \"other.sql\"\n",
            step.run
        ),
        &[
            step.file,
            ("query.sql", ENDLESS),
            ("next.sql", "FROM query"),
            ("other.sql", "SELECT 1 AS a"),
        ],
    );
    let ended = run(&demo);
    assert_eq!(ended.code, Some(1));
    let lines = lines(&ended.errors);
    assert!(lines["query"].starts_with("failed"), "{}", ended.errors);
    assert!(lines["program"].starts_with("failed"), "{}", ended.errors);
    assert_eq!(lines["next"], "skipped needs query");
    assert!(lines["other"].starts_with("done"), "{}", ended.errors);
    for step in ["query", "program"] {
        let message = format!("\n{step}: {TOO_LONG}\n");
        assert!(ended.errors.contains(&message), "{}", ended.errors);
    }
    assert!(demo.folder.path().join("beats").exists());
    // Only the one of `other`.
    assert_eq!(results(&demo), 1);
}

/// One after the other, each file would stay under the limit.
#[test]
fn all_files_of_a_step_share_its_time() {
    let step = script(
        "case \"$1\" in *a) echo ok;; *) sleep 0.8; echo ok;; esac\n",
        "if ($args[0] -notlike '*a') { Start-Sleep -Milliseconds 800 }\n'ok'\n",
    );
    let nodes = |time: &str| {
        format!(
            "[nodes.s]\ndata = \"s/\"\n\
             [nodes.x]\nrun = [{}, \"{{s}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\nat_once = 1\n\
             gives = \"txt\"\nlimits = {{ time = \"{time}\" }}\n",
            step.run
        )
    };
    let files = ["s/a", "s/b", "s/c", "s/d", "s/e", "s/f", "s/g", "s/h"];
    let mut all: Vec<_> = files.iter().map(|file| (*file, *file)).collect();
    all.push(step.file);
    // PowerShell alone can need a second to start.
    let time = if cfg!(windows) { "5 s" } else { "2 s" };
    let demo = Demo::new(&nodes(time), &all);
    let ended = run(&demo);
    let message = format!("\nx: {}\n", TOO_LONG.replace("1 s", time));
    assert!(ended.errors.contains(&message), "{}", ended.errors);
    assert_eq!(ended.code, Some(1));
    // What was ready is kept, so with more time only the rest runs.
    let ready = results(&demo);
    assert!((1..files.len()).contains(&ready), "{ready}");
}

/// Stops the whole run just before it reports a mistake.
struct Unlucky(AtomicBool);

impl Engine for Unlucky {
    fn run(&self, _: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        assert!(!stop.load(Ordering::Relaxed));
        self.0.store(true, Ordering::Relaxed);
        Err(Failure::new("a real mistake"))
    }

    fn remote_version(&self, _: &str, _: &AtomicBool) -> Result<Option<String>, Failure> {
        unreachable!("this project has no data")
    }
}

#[test]
fn a_mistake_is_not_lost_while_a_run_is_stopped() {
    let demo = Demo::new(
        "[nodes.a]\ncode = \"a.sql\"\nsave = true\n[nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n",
        &[("a.sql", "SELECT 1 AS a"), ("b.sql", "FROM a")],
    );
    let project = project::load(demo.folder.path()).expect("a valid project");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let engine = Unlucky(AtomicBool::new(false));
    let context = Context {
        project: &project,
        data: &data,
        store: &demo.store,
        engine: &engine,
        stop: &engine.0,
    };
    let plan = Plan::new(&project, &data, &[]);
    let mut ledger = Ledger::open(&demo.store).expect("ledger");
    let report = flow::run(&context, &plan, &mut ledger, |_| {});
    let End::Failed(_, problem) = &report.ends["a"] else {
        panic!("{:?}", report.ends);
    };
    assert_eq!(problem.to_string(), "a.sql: a real mistake");
}

#[test]
fn a_file_that_failed_is_named_next_to_the_limit() {
    let step = script(
        "case \"$1\" in *a) echo broken >&2; exit 3;; *) sleep 600;; esac\n",
        "if ($args[0] -like '*a') { [Console]::Error.WriteLine('broken'); exit 3 }\nStart-Sleep 600\n",
    );
    let time = if cfg!(windows) { "5 s" } else { "1 s" };
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n\
             [nodes.x]\nrun = [{}, \"{{s}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\nat_once = 2\n\
             gives = \"txt\"\nlimits = {{ time = \"{time}\" }}\n",
            step.run
        ),
        &[("s/a", "a"), ("s/b", "b"), step.file],
    );
    let ended = run(&demo);
    let message = format!(
        "\nx: {}\n1 of 2 files failed\n`a`: `",
        TOO_LONG.replace("1 s", time)
    );
    assert!(ended.errors.contains(&message), "{}", ended.errors);
    assert!(ended.errors.contains("\n  broken\n"), "{}", ended.errors);
}

const BIG_SORT: &str = "SELECT hash(i) AS h, i::VARCHAR AS s FROM range(60000000) t(i) ORDER BY h";
/// Has to be in memory as a whole.
const BIG_LIST: &str = "SELECT length(list(i ORDER BY hash(i))) AS n FROM range(100000000) t(i)";
const BIG_RESULT: &str = "SELECT i, hash(i) AS h FROM range(2000000000) t(i)";

/// One step `x` with this query and these limits, and what it says at the end.
fn query(sql: &str, limits: &str) -> (Demo, Ended) {
    let demo = Demo::new(
        &format!("[nodes.x]\ncode = \"x.sql\"\nlimits = {{ {limits} }}\n"),
        &[("x.sql", sql)],
    );
    let ended = run(&demo);
    (demo, ended)
}

#[test]
fn a_query_stays_under_its_memory_and_disk() {
    let memory = "it needed more than the limit of 200 MB of memory in cakrawala.toml.";
    let disk = "it wrote more to disk than the limit of 300 MB in cakrawala.toml.";
    for (sql, limits, expected) in [
        (BIG_SORT, "memory = \"200 MB\", disk = \"300 MB\"", disk),
        (BIG_LIST, "memory = \"200 MB\"", memory),
        (BIG_RESULT, "disk = \"300 MB\"", disk),
    ] {
        let (demo, ended) = query(sql, limits);
        let message = format!("\nx: {expected} Its unfinished result was deleted.\n");
        assert!(
            ended.errors.contains(&message),
            "{limits}: {}",
            ended.errors
        );
        assert_eq!((ended.code, results(&demo)), (Some(1), 0));
    }
    // DuckDB first moves data to disk, so little memory is enough.
    let (_, ended) = query(
        "SELECT count(*) AS n FROM (SELECT DISTINCT hash(i) FROM range(5000000) t(i))",
        "memory = \"200 MB\", disk = \"2 GB\"",
    );
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

/// It can be written faster than anybody looks at it.
#[test]
fn a_result_that_is_too_large_at_the_end_is_not_kept() {
    let (demo, ended) = query(
        "SELECT hash(i) AS h FROM range(100000) t(i)",
        "disk = \"100 kB\"",
    );
    assert!(
        ended.errors.contains("the limit of 100 kB"),
        "{}",
        ended.errors
    );
    assert_eq!(results(&demo), 0);
}

/// Steps that read the same remote file are in one DuckDB, and that has one
/// limit for its memory.
#[test]
fn a_step_with_a_limit_for_memory_has_a_duckdb_of_its_own() {
    for (limits, times) in [
        ("limits = { time = \"1 h\" }", 1),
        ("limits = { memory = \"200 MB\" }", 2),
        ("limits = { disk = \"200 MB\" }", 2),
    ] {
        let (address, _, sent) = serve_and_count(|_| "ETag: \"1\"\r\n".to_owned());
        let demo = Demo::new(
            &format!(
                "[nodes.t]\ndata = \"{address}\"\n\
                 [nodes.a]\ncode = \"a.sql\"\ninputs = [\"t\"]\n{limits}\n\
                 [nodes.b]\ncode = \"a.sql\"\ninputs = [\"t\"]\n"
            ),
            &[("a.sql", "FROM t")],
        );
        let before = sent.load(Ordering::Relaxed);
        let project = project::load(demo.folder.path()).expect("a valid project");
        let engine = duck();
        let data = Data::look(&project, &demo.store, &engine, &approved(), &KEEP_GOING);
        let context = Context {
            project: &project,
            data: &data,
            store: &demo.store,
            engine: &engine,
            stop: &KEEP_GOING,
        };
        let plan = Plan::new(&project, &data, &[]);
        let mut ledger = Ledger::open(&demo.store).expect("ledger");
        let report = flow::run(&context, &plan, &mut ledger, |_| {});
        let is_done = |end: &End| matches!(end, End::Done(_));
        assert!(report.ends.values().all(is_done), "{:?}", report.ends);
        let sent = sent.load(Ordering::Relaxed) - before;
        assert_eq!(sent, times, "{limits}");
    }
}
