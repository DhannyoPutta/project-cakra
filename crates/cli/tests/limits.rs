//! Steps that go over a limit: they end, count as failed and leave nothing.

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod common;

use cakrawala_engine::flow::{self, End, Plan, Report};
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::limits::{Limit, Limits, SetBy};
use cakrawala_engine::programs::Checked;
use cakrawala_engine::project;
use cakrawala_engine::recipe::Data;
use cakrawala_engine::run::{Context, Engine, Failure, Job};

use common::{
    Demo, ENDLESS, Ended, FREE, KEEP_GOING, NEVER_ASK, Script, approve, approved,
    assert_no_process, cakrawala, duck, endless, guard, lines, results, script, serve_and_count,
};

/// Generous, because the computer can be busy. By hand it is about a second.
const SOON: Duration = Duration::from_secs(15);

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

/// The same inside this process, with limits of the user.
fn run_with(demo: &Demo, engine: &dyn Engine, stop: &AtomicBool, limits: Limits) -> Report {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let context = Context {
        project: &Checked::of_project(&project).expect("no branch"),
        data: &data,
        store: &demo.store,
        engine,
        stop,
        limits,
        guard: &guard(),
    };
    let plan = Plan::new(&project, &data, &[]);
    let mut ledger = Ledger::open(&demo.store).expect("ledger");
    flow::run(&context, &plan, &mut ledger, |_| {})
}

const TOO_LONG: &str =
    "it went over the limit of 1 s in cakrawala.toml. Its unfinished result was deleted.";

#[test]
fn an_endless_query_and_an_endless_program_end_and_leave_nothing() {
    let step = endless();
    // PowerShell can need more than a second to start twice.
    let time = if cfg!(windows) { "8 s" } else { "1 s" };
    let demo = Demo::new(
        &format!(
            "[nodes.query]\ncode = \"query.sql\"\nlimits = {{ time = \"1 s\" }}\n\
             [nodes.program]\n{FREE}run = [{}]\ngives = \"txt\"\nlimits = {{ time = \"{time}\" }}\n\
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
    demo.set(NEVER_ASK);
    let ended = run(&demo);
    assert_eq!(ended.code, Some(1));
    let lines = lines(&ended.errors);
    assert!(
        lines["query"].starts_with("stopped after "),
        "{}",
        ended.errors
    );
    assert!(
        lines["program"].starts_with("stopped after "),
        "{}",
        ended.errors
    );
    assert_eq!(lines["next"], "skipped needs query");
    assert!(lines["other"].starts_with("done"), "{}", ended.errors);
    for (step, time) in [("query", "1 s"), ("program", time)] {
        let message = format!("\n{step}: {}\n", TOO_LONG.replace("1 s", time));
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
        "if ($args[0] -notlike '*a') { Start-Sleep -Milliseconds 1700 }\n'ok'\n",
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
    // PowerShell alone can need a second to start. All files together need more than two
    // runs have.
    let time = if cfg!(windows) { "5 s" } else { "2 s" };
    let demo = Demo::new(&nodes(time), &all);
    let ended = run(&demo);
    assert_eq!(ended.code, Some(1));
    // What was ready is kept, so with more time only the rest runs.
    let ready = |ended: &Ended| -> usize {
        let state = &lines(&ended.errors)["x"];
        let number = state.strip_prefix("stopped after TIME ");
        let number = number.and_then(|rest| rest.split_once(" of 8 files "));
        let number = number.and_then(|(number, _)| number.parse().ok());
        number.unwrap_or_else(|| panic!("{}", ended.errors))
    };
    let some = ready(&ended);
    let kept = match some {
        1 => "The file that was finished is kept.".to_owned(),
        _ => format!("The {some} finished files are kept."),
    };
    let start = TOO_LONG.replace("1 s", time);
    let start = start.split_once(" Its").expect("two sentences").0;
    let message = format!("\nx: {start} {kept}\n");
    assert!(ended.errors.contains(&message), "{}", ended.errors);
    // It got further, so the same limit is no reason not to start again.
    let again = run(&demo);
    assert!(ready(&again) > some, "{}", again.errors);
}

/// The query `q` and the program `x` never end, and `y` waits for `q`.
fn endless_demo(limits: &str) -> Demo {
    let step = endless();
    let nodes = format!(
        "[nodes.q]\ncode = \"q.sql\"\n{limits}\n[nodes.x]\nrun = [{}]\ngives = \"txt\"\n{limits}\n\
         [nodes.y]\ncode = \"y.sql\"\nafter = [\"q\"]\n",
        step.run
    );
    let demo = Demo::new(
        &nodes,
        &[("q.sql", ENDLESS), ("y.sql", "SELECT 1 AS one"), step.file],
    );
    demo.set(NEVER_ASK);
    demo
}

/// The same text if midnight came between the run and the question about it.
fn on_the_day(text: &str) -> String {
    text.replace(" yesterday at ", " today at ")
}

#[test]
fn it_does_not_go_over_the_same_limit_twice() {
    let demo = endless_demo("");
    let start = |limits: &[&str]| {
        let mut arguments = vec!["run"];
        for limit in limits {
            arguments.extend(["--limit", limit]);
        }
        let ended = cakrawala(&demo, &arguments, "", true);
        assert_eq!(ended.code, Some(1), "{}", ended.errors);
        ended.errors
    };
    let errors = start(&["time=1s"]);
    let more = "To give it more: cakrawala run --limit time=1min\n";
    assert!(
        errors.contains(&format!(
            "\nq: it went over your limit of 1 s. Its unfinished result was deleted.\n{more}"
        )),
        "{errors}"
    );
    let found = lines(&errors);
    assert!(found["q"].starts_with("stopped after "), "{errors}");
    assert!(found["x"].starts_with("stopped after "), "{errors}");
    assert_eq!(found["y"], "skipped needs q");
    assert!(
        errors.ends_with("\n2 steps stopped, 1 skipped\n"),
        "{errors}"
    );

    let errors = start(&["time=1s"]);
    for step in ["q", "x"] {
        let state = &lines(&errors)[step];
        assert_eq!(
            state, "not run it would go over your limit again",
            "{errors}"
        );
        let message = format!("\n{step}: it was stopped after 1 s today at ");
        assert!(on_the_day(&errors).contains(&message), "{errors}");
    }
    assert!(
        errors.contains(&format!(", and nothing changed since.\n{more}")),
        "{errors}"
    );
    assert!(
        errors.ends_with("\n2 steps not run, 1 skipped\n"),
        "{errors}"
    );
    // Not much more, but more.
    assert!(lines(&start(&["time=2s"]))["q"].starts_with("stopped after "));
    // Another kind of limit has nothing to do with it. A change always counts.
    demo.write("q.sql", &format!("{ENDLESS} -- changed"));
    let state = &lines(&start(&["time=2s", "memory=4GB"]))["q"];
    assert!(state.starts_with("stopped after "), "{state}");
    let status = cakrawala(&demo, &["status"], "", true).output;
    assert!(status.contains("went over a limit last time"), "{status}");
    let why = cakrawala(&demo, &["why", "q"], "", true).output;
    assert!(
        on_the_day(&why).starts_with("q has no result, because it went over a limit today at "),
        "{why}"
    );
}

#[test]
fn a_limit_of_the_project_changes_in_the_project() {
    let demo = endless_demo("limits = { time = \"1 s\" }");
    run(&demo);
    let errors = cakrawala(&demo, &["run", "--limit", "time=1h"], "", true).errors;
    assert_eq!(
        lines(&errors)["q"],
        "not run it would go over its limit again"
    );
    let more = "To give it more: change `limits` of `q` in cakrawala.toml\n";
    assert!(errors.contains(more), "{errors}");
}

#[test]
fn your_own_settings_hold_for_every_project() {
    let demo = endless_demo("");
    demo.set(&format!("{NEVER_ASK}limits = {{ time = \"1 s\" }}\n"));
    let ended = run(&demo);
    assert!(
        ended.errors.contains("your limit of 1 s."),
        "{}",
        ended.errors
    );
    demo.set("limits = { time = \"1\" }\n");
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(1));
    assert!(
        ended.errors.contains("settings.toml:1: `time` must be"),
        "{}",
        ended.errors
    );
    demo.set("");
    let ended = cakrawala(&demo, &["run", "--limit", "speed=1"], "", true);
    assert!(
        ended
            .errors
            .starts_with("`--limit speed=1`: must be `time`"),
        "{}",
        ended.errors
    );
}

/// Whoever set the limit that is in the way now.
#[test]
fn the_advice_is_about_the_limit_that_holds_now() {
    let demo = endless_demo("");
    let errors = |limit: &str| {
        let arguments = ["run", "--out", "q", "--limit", limit];
        cakrawala(&demo, &arguments, "", true).errors
    };
    errors("time=2s");
    let file = demo.folder.path().join("cakrawala.toml");
    let text = common::read(&file);
    let first = "[nodes.q]\n";
    let text = text.replace(first, &format!("{first}limits = {{ time = \"1 s\" }}\n"));
    fs::write(file, text).expect("write");
    let found = errors("time=1min");
    assert_eq!(
        lines(&found)["q"],
        "not run it would go over its limit again"
    );
    let more = "To give it more: change `limits` of `q` in cakrawala.toml\n";
    assert!(found.contains(more), "{found}");
}

/// Also if another limit ended it later.
#[test]
fn it_remembers_every_limit_that_was_too_low() {
    let demo = Demo::new(
        "[nodes.big]\ncode = \"big.sql\"\n",
        &[("big.sql", BIG_LIST)],
    );
    let state = |limit: &str| {
        let ended = cakrawala(&demo, &["run", "--limit", limit], "", true);
        lines(&ended.errors)["big"].clone()
    };
    assert!(state("time=1s").starts_with("stopped after"));
    assert!(state("memory=100MB").starts_with("stopped after"));
    for limit in ["time=1s", "memory=100MB"] {
        assert_eq!(state(limit), "not run it would go over your limit again");
    }
}

/// A project can come with a ledger that somebody else filled.
#[test]
fn only_what_this_computer_stopped_counts() {
    let demo = endless_demo("");
    let run = || {
        let ended = cakrawala(&demo, &["run", "--limit", "time=1s"], "", true);
        lines(&ended.errors)["q"].clone()
    };
    assert!(run().starts_with("stopped after"));
    assert!(run().starts_with("not run"));
    // A copy for another user.
    let other = tempfile::tempdir().expect("folder");
    let copy = Demo {
        home: other,
        ..demo
    };
    copy.set(NEVER_ASK);
    let ended = cakrawala(&copy, &["run", "--limit", "time=1s"], "", true);
    let state = &lines(&ended.errors)["q"];
    assert!(state.starts_with("stopped after"), "{state}");
    let ledger = copy.folder.path().join(".cakrawala/ledger.db");
    let ledger = rusqlite::Connection::open(ledger).expect("open");
    let much = "UPDATE runs SET outcome = 'over time 9000000000000 computer'";
    ledger.execute(much, []).expect("change");
    drop(ledger);
    let ended = cakrawala(&copy, &["run", "--limit", "time=1s"], "", true);
    let state = &lines(&ended.errors)["q"];
    assert!(state.starts_with("stopped after"), "{state}");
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
    let engine = Unlucky(AtomicBool::new(false));
    let report = run_with(&demo, &engine, &engine.0, Limits::default());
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

/// The next run would otherwise take it for one of the files.
#[test]
fn what_a_stopped_program_left_next_to_its_input_is_named() {
    let step = script(
        "echo half > \"$1.half\"\nsleep 600\n",
        "'half' | Set-Content \"$($args[0]).half\"\nStart-Sleep 600\n",
    );
    let time = if cfg!(windows) { "5 s" } else { "1 s" };
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n\
             [nodes.x]\n{FREE}run = [{}, \"{{s}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\n\
             gives = \"txt\"\nlimits = {{ time = \"{time}\" }}\n",
            step.run
        ),
        &[("s/a", "a"), step.file],
    );
    let ended = run(&demo);
    let message = format!("\nx: {}\n", TOO_LONG.replace("1 s", time));
    assert!(ended.errors.contains(&message), "{}", ended.errors);
    assert!(ended.errors.contains("a.half"), "{}", ended.errors);
}

/// The step that made the input runs again the next time, and this says why.
#[test]
fn an_input_that_a_stopped_program_changed_is_named_next_to_the_limit() {
    let step = script(
        "case \"$1\" in\n\
         make) echo 1 > \"$2/a.txt\";;\n\
         *) if [ -d \"$2\" ]; then echo 2 > \"$2/b.txt\"; else echo 2 > \"$2.more\"; fi; sleep 600;;\n\
         esac\n",
        "param($what, $path)\n\
         if ($what -eq 'make') { '1' | Set-Content \"$path/a.txt\"; exit }\n\
         if (Test-Path $path -PathType Container) { '2' | Set-Content \"$path/b.txt\" }\n\
         else { '2' | Set-Content \"$path.more\" }\nStart-Sleep 600\n",
    );
    let time = if cfg!(windows) { "5 s" } else { "1 s" };
    for each in ["", "for_each = \"made\"\n"] {
        let demo = Demo::new(
            &format!(
                "[nodes.made]\n{FREE}run = [{0}, \"make\", \"{{output}}\"]\ngives = \"folder\"\n\
                 [nodes.x]\n{FREE}run = [{0}, \"use\", \"{{made}}\"]\ninputs = [\"made\"]\n{each}\
                 gives = \"txt\"\nlimits = {{ time = \"{time}\" }}\n",
                step.run
            ),
            &[step.file],
        );
        let ended = run(&demo);
        let message = format!("\nx: {}\n", TOO_LONG.replace("1 s", time));
        assert!(ended.errors.contains(&message), "{each}{}", ended.errors);
        let change = "changed its input `made`; let it work on a copy\n";
        assert!(ended.errors.contains(change), "{each}{}", ended.errors);
    }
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
    let computer = of_the_computer(Some(200_000_000), Some(1));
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
        let report = run_with(&demo, &duck(), &KEEP_GOING, computer);
        let is_done = |end: &End| matches!(end, End::Done(_));
        assert!(report.ends.values().all(is_done), "{:?}", report.ends);
        let sent = sent.load(Ordering::Relaxed) - before;
        assert_eq!(sent, times, "{limits}");
    }
}

/// The limits of the computer, which nobody chose.
fn of_the_computer(memory: Option<u64>, room: Option<u64>) -> Limits {
    let limit = |most| Limit {
        most,
        set_by: SetBy::Computer,
    };
    Limits {
        memory: memory.map(limit),
        room: room.map(limit),
        ..Limits::default()
    }
}

/// The problem of each step that went over a limit.
fn over(report: &Report) -> Vec<(&str, &str)> {
    let over = report.ends.iter().filter_map(|(step, end)| match end {
        End::Over(_, went) => Some((&step[..], &went.problem.message[..])),
        _ => None,
    });
    over.collect()
}

#[test]
fn every_step_ends_when_the_disk_is_almost_full() {
    let step = endless();
    let demo = Demo::new(
        &format!(
            "[nodes.program]\n{FREE}run = [{}]\ngives = \"txt\"\n\
             [nodes.query]\ncode = \"query.sql\"\n",
            step.run
        ),
        &[step.file, ("query.sql", ENDLESS)],
    );
    approve(&demo);
    // No disk has this much.
    let limits = of_the_computer(None, Some(1_000_000_000_000_000_000));
    let report = run_with(&demo, &duck(), &KEEP_GOING, limits);
    let problems = over(&report);
    assert_eq!(problems.len(), 2, "{:?}", report.ends);
    for (_, problem) in problems {
        let end = "less than 1 EB of the disk was free. Its unfinished result was deleted.";
        assert!(problem.ends_with(end), "{problem}");
    }
    assert_eq!(results(&demo), 0);
    assert_no_process(demo.folder.path());
}

/// A query needs no such limit: DuckDB moves to the disk what does not fit.
#[test]
fn only_a_program_can_take_too_much_memory_of_the_computer() {
    let step = script(
        "perl -e '$x = \"x\" x 400_000_000; sleep 60'\n",
        "$x = [byte[]]::new(400000000); [Array]::Fill($x, [byte]1); Start-Sleep 60\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.program]\nrun = [{}]\ngives = \"txt\"\n\
             [nodes.query]\ncode = \"query.sql\"\n",
            step.run
        ),
        &[
            step.file,
            (
                "query.sql",
                "SELECT count(DISTINCT hash(i)) AS n FROM range(20000000) t(i)",
            ),
        ],
    );
    approve(&demo);
    let limits = of_the_computer(Some(300_000_000), None);
    let report = run_with(&demo, &duck(), &KEEP_GOING, limits);
    let problems = over(&report);
    let [("program", problem)] = problems[..] else {
        panic!("{:?}", report.ends);
    };
    let end = "it needed more than 300 MB of memory, and the computer needs the rest. \
               Its unfinished result was deleted.";
    assert!(problem.ends_with(end), "{problem}");
    assert!(matches!(report.ends["query"], End::Done(_)));
}

/// Six at the same time, each far below the limit.
const SIX: &str = "for i in 1 2 3 4 5 6; do\n\
     perl -e '$x = \"x\" x 250_000_000; sleep 60' &\ndone\nwait\n";

fn program(source: Script, limits: &str) -> (Demo, Ended) {
    program_with(source, limits, "")
}

fn program_with(source: Script, limits: &str, more: &str) -> (Demo, Ended) {
    let demo = Demo::new(
        &format!(
            "[nodes.x]\n{more}run = [{}, \"{{output}}\"]\ngives = \"txt\"\nlimits = {{ {limits} }}\n",
            source.run
        ),
        &[source.file],
    );
    let ended = run(&demo);
    (demo, ended)
}

fn assert_over(ended: &Ended, demo: &Demo, limit: &str) {
    let message =
        format!("\nx: it {limit} in cakrawala.toml. Its unfinished result was deleted.\n");
    assert!(ended.errors.contains(&message), "{}", ended.errors);
    assert_eq!((ended.code, results(demo)), (Some(1), 0));
}

#[test]
fn the_memory_of_everything_that_a_program_started_counts_together() {
    let (demo, ended) = program(
        script(
            SIX,
            "1..6 | ForEach-Object { Start-Process pwsh -NoNewWindow -ArgumentList '-NoProfile', '-Command', \
             \"`$x = [byte[]]::new(250000000); [Array]::Fill(`$x, [byte]1); Start-Sleep 60\" }\nStart-Sleep 60\n",
        ),
        "memory = \"1 GB\"",
    );
    assert_over(
        &ended,
        &demo,
        "needed more than the limit of 1 GB of memory",
    );
}

/// Each file has a program of its own, and all of them run at the same time.
#[test]
fn all_files_of_a_step_share_its_memory() {
    let long = script(
        "perl -e '$x = \"x\" x 100_000_000; sleep 60'\n",
        "$x = [byte[]]::new(100000000); [Array]::Fill($x, [byte]1); Start-Sleep 60\n",
    );
    // Long enough for all four to be there at once.
    let short = script(
        "perl -e '$x = \"x\" x 100_000_000; sleep 1'\necho ok\n",
        "$x = [byte[]]::new(100000000); [Array]::Fill($x, [byte]1); Start-Sleep 5\n'ok'\n",
    );
    // PowerShell itself has about 100 MB.
    let (little, enough) = match cfg!(windows) {
        true => ("500 MB", "2 GB"),
        false => ("300 MB", "900 MB"),
    };
    for (step, memory, is_over) in [(long, little, true), (short, enough, false)] {
        let demo = Demo::new(
            &format!(
                "[nodes.s]\ndata = \"s/\"\n\
                 [nodes.x]\nrun = [{}, \"{{s}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\nat_once = 4\n\
                 gives = \"txt\"\nlimits = {{ memory = \"{memory}\" }}\n",
                step.run
            ),
            &[
                ("s/a", "a"),
                ("s/b", "b"),
                ("s/c", "c"),
                ("s/d", "d"),
                step.file,
            ],
        );
        let ended = run(&demo);
        match is_over {
            true => {
                let limit = format!("needed more than the limit of {memory} of memory");
                assert_over(&ended, &demo, &limit);
            }
            false => assert_eq!(ended.code, Some(0), "{}", ended.errors),
        }
    }
}

/// A program that catches the error and says that all is well would otherwise
/// give a wrong result.
#[test]
fn a_program_cannot_hide_that_it_needed_too_much() {
    let (demo, ended) = program(
        script(
            "perl -e '$x = \"x\" x 600_000_000; sleep 1' || true\necho fine > \"$1\"\nexit 0\n",
            "try { $x = [byte[]]::new(600000000); [Array]::Fill($x, [byte]1) } catch { }\n\
             'fine' | Set-Content $args[0]\nexit 0\n",
        ),
        "memory = \"300 MB\"",
    );
    assert_over(
        &ended,
        &demo,
        "needed more than the limit of 300 MB of memory",
    );
}

#[test]
fn what_a_program_writes_counts() {
    let endless = script(
        "while true; do head -c 5000000 /dev/zero; done > \"$1\"\n",
        "$file = [IO.File]::Create($args[0])\n$part = [byte[]]::new(5000000)\n\
         while ($true) { $file.Write($part, 0, $part.Length) }\n",
    );
    let (demo, ended) = program(endless, "disk = \"50 MB\"");
    assert_over(&ended, &demo, "wrote more to disk than the limit of 50 MB");
    // Faster than anybody looks.
    let quick = script(
        "head -c 2000000 /dev/zero > \"$1\"\n",
        "[IO.File]::WriteAllBytes($args[0], [byte[]]::new(2000000))\n",
    );
    let (demo, ended) = program(quick, "disk = \"1 MB\"");
    assert_over(&ended, &demo, "wrote more to disk than the limit of 1 MB");
}

/// Each table is less than the limit. For the second one, only a part of that was
/// left, and nobody knows that number.
#[test]
fn a_table_that_is_written_for_a_program_counts_and_names_the_whole_limit() {
    let step = script("wc -l < \"$1\"\n", "(Get-Content $args[0]).Length\n");
    let nodes = |disk: &str| {
        format!(
            "[nodes.a]\ncode = \"t.sql\"\n[nodes.b]\ncode = \"t.sql\"\n\
             [nodes.x]\nrun = [{}, \"{{a}}\", \"{{b}}\"]\ninputs = [\"a\", \"b\"]\ngives = \"txt\"\n\
             limits = {{ disk = \"{disk}\" }}\n",
            step.run
        )
    };
    // About 600 kB as CSV.
    let files = [
        ("t.sql", "SELECT hash(i) AS h FROM range(30000) t(i)"),
        step.file,
    ];
    let demo = Demo::new(&nodes("1 MB"), &files);
    let ended = run(&demo);
    let message = "\nx: it wrote more to disk than the limit of 1 MB in cakrawala.toml. ";
    assert!(ended.errors.contains(message), "{}", ended.errors);
    let enough = Demo::new(&nodes("2 MB"), &files);
    let ended = run(&enough);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

/// Python's `TemporaryFile` is one of these. It takes space until it is closed.
#[cfg(target_os = "linux")]
#[test]
fn a_file_without_a_name_counts_once() {
    let source = |bytes: &str| {
        format!(
            "exec 3<> \"$TMPDIR/x\"\nrm \"$TMPDIR/x\"\nhead -c {bytes} /dev/zero >&3\n\
             sleep 2 &\nwait\necho ok > \"$1\"\n"
        )
    };
    let nodes = "[nodes.x]\nrun = [\"bash\", \"step.sh\", \"{output}\"]\ngives = \"txt\"\n\
                 limits = { disk = \"10 MB\" }\n";
    let demo = Demo::new(nodes, &[("step.sh", &source("20000000"))]);
    let ended = run(&demo);
    assert_over(&ended, &demo, "wrote more to disk than the limit of 10 MB");
    // Two programs have it open.
    let demo = Demo::new(nodes, &[("step.sh", &source("6000000"))]);
    let ended = run(&demo);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

/// `uv` for example puts the files of its cache into another folder like that.
#[cfg(unix)]
#[test]
fn a_file_with_two_names_counts_once() {
    let links = script(
        "cd \"$TMPDIR\"\nhead -c 6000000 /dev/zero > a\nln a b\nsleep 1\necho ok\n",
        "",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.x]\nrun = [{}]\ngives = \"txt\"\nlimits = {{ disk = \"10 MB\" }}\n",
            links.run
        ),
        &[links.file],
    );
    let ended = run(&demo);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

/// A program could otherwise fill the disk where nobody looks.
#[cfg(unix)]
#[test]
fn a_closed_folder_counts_as_it_was_seen_last() {
    // Only in the sandbox, `TMPDIR` is a folder of the step. Without one, it is that of the
    // user, which does not count.
    let has_sandbox = guard().has_sandbox().expect("known");
    let temporary = has_sandbox.then_some(("$TMPDIR", "/home/d"));
    for (place, name) in [("$1", "/out-output/d")].into_iter().chain(temporary) {
        closes_a_folder(place, name);
    }
}

/// `place` is where the step writes, and `name` the end of what the folder is called.
#[cfg(unix)]
fn closes_a_folder(place: &str, name: &str) {
    let over = "wrote more to disk than the limit of 10 MB";
    let unknown = "nobody can tell how much it writes to disk, because the folder `";
    for (code, expected) in [
        // Seen, and then closed. A result has to be open again at the end.
        (
            "mkdir d; head -c 6000000 /dev/zero > d/x; sleep 1; chmod 000 d; sleep 1; chmod 700 d",
            None,
        ),
        (
            "mkdir d; head -c 6000000 /dev/zero > d/x; sleep 1; chmod 000 d; head -c 6000000 /dev/zero > y",
            Some(over),
        ),
        // Closed before anybody could look. The second one still tells its names.
        ("perl -e 'mkdir \"d\", 0'", Some(unknown)),
        (
            "perl -e 'mkdir \"d\"; open F, \">d/x\"; chmod 0400, \"d\"'",
            Some(unknown),
        ),
    ] {
        let demo = Demo::new(
            "[nodes.x]\nrun = [\"bash\", \"step.sh\", \"{output}\"]\ngives = \"folder\"\nlimits = { disk = \"10 MB\" }\n",
            &[(
                "step.sh",
                &format!("cd \"{place}\"\n{code}\nsleep 1\necho ok > \"$1/ok\"\n"),
            )],
        );
        let ended = run(&demo);
        let code_of_run = i32::from(expected.is_some());
        let about = format!("{place}: {code}: {}", ended.errors);
        assert_eq!(ended.code, Some(code_of_run), "{about}");
        let message = expected.unwrap_or_default();
        assert!(ended.errors.contains(message), "{about}");
        let named = format!("{name}` cannot be read");
        let names_it = expected != Some(unknown) || ended.errors.contains(&named);
        assert!(names_it, "{about}");
    }
}

/// `go` for example takes away the right to write in the folders of its modules.
/// The others are of steps that end by themselves.
#[cfg(unix)]
#[test]
fn a_folder_that_was_closed_is_deleted_too() {
    let closes = "mkdir -p \"$HOME/go/m\"\necho x > \"$HOME/go/m/x\"\nchmod -R a-w \"$HOME/go\"\n";
    for (end, code) in [("sleep 600", 1), ("echo ok", 0), ("exit 3", 1)] {
        let demo = Demo::new(
            "[nodes.x]\nrun = [\"bash\", \"step.sh\"]\ngives = \"txt\"\nlimits = { time = \"1 s\" }\n",
            &[("step.sh", &format!("{closes}{end}\n"))],
        );
        // Looks whether anything is left.
        assert_eq!(run(&demo).code, Some(code), "{end}");
    }
}

/// It would go on while the many files are measured, and all of it be saved.
#[cfg(unix)]
#[test]
fn what_is_written_after_the_end_of_a_program_is_not_saved() {
    let leaves_a_writer = script(
        "cd \"$1\"\nfor i in $(seq 6000); do : > $i; done\n\
         (sleep 0.01; exec head -c 200000000 /dev/zero > big) &\n",
        "",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.x]\nrun = [{}, \"{{output}}\"]\ngives = \"folder\"\nlimits = {{ disk = \"10 MB\" }}\n",
            leaves_a_writer.run
        ),
        &[leaves_a_writer.file],
    );
    let started = Instant::now();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_no_process(demo.folder.path());
    let results = demo.folder.path().join(".cakrawala/results");
    let folders = fs::read_dir(results).expect("folder").flatten();
    let written = folders.map(|folder| {
        let big = folder.path().join("big");
        fs::metadata(big).map_or(0, |big| big.len())
    });
    let written: u64 = written.sum();
    assert!(
        written <= 10_000_000,
        "{written} bytes in {:?}: {}",
        started.elapsed(),
        ended.errors
    );
}

/// What it prints goes to the disk too.
#[test]
fn a_program_under_its_limits_just_runs() {
    let quick = script(
        "echo working\necho ok > \"$1\"\n",
        "'working'\n'ok' | Set-Content $args[0]\n",
    );
    let (demo, ended) = program(quick, "time = \"1 h\", memory = \"1 GB\", disk = \"1 MB\"");
    assert_eq!(
        (ended.code, results(&demo)),
        (Some(0), 1),
        "{}",
        ended.errors
    );
}

#[test]
fn all_files_of_a_step_share_its_disk() {
    let step = script(
        "head -c 400000 /dev/zero > \"$2\"\n",
        "[IO.File]::WriteAllBytes($args[1], [byte[]]::new(400000))\n",
    );
    let nodes = |disk: &str| {
        format!(
            "[nodes.s]\ndata = \"s/\"\n\
             [nodes.x]\nrun = [{}, \"{{s}}\", \"{{output}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\n\
             at_once = 1\ngives = \"txt\"\nlimits = {{ disk = \"{disk}\" }}\n",
            step.run
        )
    };
    let files = [("s/a", "a"), ("s/b", "b"), ("s/c", "c"), step.file];
    let demo = Demo::new(&nodes("1 MB"), &files);
    let ended = run(&demo);
    let message = "\nx: it wrote more to disk than the limit of 1 MB in cakrawala.toml. ";
    assert!(ended.errors.contains(message), "{}", ended.errors);
    let enough = Demo::new(&nodes("1300 kB"), &files);
    let ended = run(&enough);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

/// It has left the group of the step, and would go on after its end. The sandbox
/// does not let it leave.
#[cfg(target_os = "linux")]
#[test]
fn a_program_with_a_session_of_its_own_counts_and_ends_too() {
    let hidden = script(
        "setsid perl -e '$x = \"x\" x 600_000_000; sleep 60' &\nwait\n",
        "",
    );
    let (demo, ended) = program_with(hidden, "memory = \"300 MB\"", FREE);
    assert_over(
        &ended,
        &demo,
        "needed more than the limit of 300 MB of memory",
    );
}

/// Memory that processes share is there only once.
#[cfg(target_os = "linux")]
#[test]
fn shared_memory_counts_once() {
    let forks = script(
        "perl -e '$x = \"x\" x 200_000_000; for (1..5) { if (!fork) { sleep 1; exit } } wait for 1..5; print \"ok\\n\"' > \"$1\"\n",
        "",
    );
    let (demo, ended) = program(forks, "memory = \"700 MB\"");
    assert_eq!(
        (ended.code, results(&demo)),
        (Some(0), 1),
        "{}",
        ended.errors
    );
}

/// Files there are in memory, but only those that a program maps count as its own.
/// Without a view of its own, a step has the `/dev/shm` of the computer.
#[cfg(target_os = "linux")]
#[test]
fn files_in_shared_memory_stay_under_the_limit_for_memory() {
    if !matches!(guard().walls(), Ok(walls) if walls.view.is_ok()) {
        return;
    }
    let writes = || {
        script(
            "set -e\nhead -c 60000000 /dev/zero > /dev/shm/x\necho ok > \"$1\"\n",
            "",
        )
    };
    let (demo, ended) = program(writes(), "memory = \"50 MB\"");
    assert_eq!((ended.code, results(&demo)), (Some(1), 0));
    assert!(ended.errors.contains("No space left"), "{}", ended.errors);
    let (_, ended) = program(writes(), "memory = \"200 MB\"");
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    // A large limit gives no more than there is without one.
    let room = |limits| {
        let shows = script(
            "df --output=size /dev/shm | tail -n 1 > \"$1\"\ncat \"$1\" >&2\n",
            "",
        );
        let (demo, ended) = program(shows, limits);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        // Above it is when the step ran.
        let log = cakrawala(&demo, &["log", "x"], "", true).output;
        log.lines().last().map(str::to_owned)
    };
    assert_eq!(room("memory = \"9000 TB\""), room("time = \"1 h\""));
}

/// The system takes the memory of a file that is only read back when it needs
/// it. Not in the usual folder, because that can be in memory as a whole.
#[cfg(target_os = "linux")]
#[test]
fn a_large_file_that_is_only_read_does_not_count_as_memory() {
    let large = concat!(env!("CARGO_TARGET_TMPDIR"), "/large");
    let file = fs::File::create(large).expect("create");
    file.set_len(600_000_000).expect("make it large");
    let reads = script(
        concat!(
            "perl -e 'open my $file, \"<:mmap\", \"",
            env!("CARGO_TARGET_TMPDIR"),
            "/large\"; 1 while read $file, $part, 1_000_000; sleep 1; print \"ok\\n\"' > \"$1\"\n",
        ),
        "",
    );
    let (demo, ended) = program(reads, "memory = \"300 MB\"");
    fs::remove_file(large).expect("delete");
    let done = (ended.code, results(&demo));
    assert_eq!(done, (Some(0), 1), "{}", ended.errors);
}

/// Some programs make a file as large as it may become, and fill it later.
#[cfg(unix)]
#[test]
fn only_what_a_file_takes_on_the_disk_counts() {
    let sparse = script(
        "perl -e 'truncate STDOUT, 10_000_000_000; sleep 1; truncate STDOUT, 0; print \"ok\\n\"' > \"$1\"\n",
        "",
    );
    let (demo, ended) = program(sparse, "disk = \"1 MB\"");
    let done = (ended.code, results(&demo));
    assert_eq!(done, (Some(0), 1), "{}", ended.errors);
}

#[test]
fn a_project_can_only_make_the_limits_of_the_user_stricter() {
    let (yours, theirs) = (
        "it went over your limit of 1 s.",
        "it went over the limit of 1 s in cakrawala.toml.",
    );
    let step = endless();
    for (user, project, expected) in [
        (1, "", yours),
        (1, "limits = { time = \"1 h\" }", yours),
        (3600, "limits = { time = \"1 s\" }", theirs),
    ] {
        let nodes = format!(
            "[nodes.x]\ncode = \"x.sql\"\n{project}\n\
             [nodes.y]\nrun = [{}]\ngives = \"txt\"\n{project}\n",
            step.run
        );
        let demo = Demo::new(&nodes, &[("x.sql", ENDLESS), step.file]);
        let time = Some(Duration::from_secs(user));
        let limits = Limits::new(SetBy::User, time, None, None);
        let report = run_with(&demo, &duck(), &KEEP_GOING, limits);
        for step in ["x", "y"] {
            let End::Over(_, went) = &report.ends[step] else {
                panic!("{:?}", report.ends);
            };
            let message = format!("node `{step}`: {expected} Its unfinished result was deleted.");
            assert_eq!(went.problem.message, message);
        }
    }
}
