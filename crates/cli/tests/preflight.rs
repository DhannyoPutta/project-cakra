//! `cakrawala preflight`: how heavy a project is, without running it.

use std::fmt::Write;
use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, Instant};

use cakrawala_engine::complexity::{Basis, Work};
use cakrawala_engine::run::{Engine, Failure, JobInput, Source, Step};

mod common;

use common::{Demo, KEEP_GOING, cakrawala, duck, script};

fn step(name: &str, sql: &str, inputs: &[(&str, Source)]) -> Step {
    let inputs = inputs.iter().map(|(name, source)| JobInput {
        name: (*name).to_owned(),
        source: source.clone(),
    });
    Step {
        name: name.to_owned(),
        sql: sql.to_owned(),
        inputs: inputs.collect(),
    }
}

fn weigh(steps: &[Step]) -> Vec<Result<Work, Failure>> {
    duck().weigh(steps, &KEEP_GOING)
}

fn weigh_one(sql: &str, inputs: &[(&str, Source)]) -> Work {
    let mut all = weigh(&[step("one", sql, inputs)]);
    all.remove(0)
        .unwrap_or_else(|error| panic!("{sql}: {}", error.message))
}

fn path(folder: &Path, name: &str) -> String {
    folder.join(name).to_string_lossy().into_owned()
}

fn duckdb(sql: &str) {
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    duckdb.execute_batch(sql).expect(sql);
}

/// `t` has 1,000 rows and `u` has 5,000.
fn tables() -> (tempfile::TempDir, [(&'static str, Source); 2]) {
    let folder = tempfile::tempdir().expect("folder");
    let (t, u) = (
        path(folder.path(), "t.parquet"),
        path(folder.path(), "u.parquet"),
    );
    duckdb(&format!(
        "COPY (SELECT i AS a, i::VARCHAR AS b, DATE '2026-01-01' + i::INT AS d FROM range(1000) _(i)) TO '{t}';
         COPY (SELECT i % 1000 AS a, i / 2 AS x FROM range(5000) _(i)) TO '{u}'"
    ));
    let inputs = [("t", Source::Parquet(t)), ("u", Source::Parquet(u))];
    (folder, inputs)
}

#[test]
fn the_growth_of_a_query_comes_from_its_plan() {
    let (_folder, inputs) = tables();
    let mut wrong = String::new();
    for (sql, expected) in [
        ("SELECT a FROM t WHERE b <> 'x'", "O(n)"),
        ("SELECT a, count(*) FROM t GROUP BY a", "O(n)"),
        (
            "SELECT DISTINCT b FROM t UNION SELECT x::VARCHAR FROM u",
            "O(n)",
        ),
        ("SELECT * FROM t JOIN u USING (a)", "O(n)"),
        // The same join, written another way.
        ("SELECT * FROM t, u WHERE t.a = u.a", "O(n)"),
        ("SELECT * FROM t WHERE a IN (SELECT a FROM u)", "O(n)"),
        (
            "SELECT * FROM t WHERE EXISTS (SELECT 1 FROM u WHERE u.a = t.a)",
            "O(n)",
        ),
        (
            "SELECT (SELECT max(x) FROM u WHERE u.a = t.a) FROM t",
            "O(n)",
        ),
        // One row on one side is no comparison of all with all.
        ("SELECT * FROM t WHERE a > (SELECT avg(x) FROM u)", "O(n)"),
        ("SELECT * FROM t CROSS JOIN (SELECT max(x) FROM u)", "O(n)"),
        // Nor is a fixed number of rows.
        ("SELECT * FROM t, range(10)", "O(n)"),
        ("SELECT * FROM t, (FROM u LIMIT 5)", "O(n)"),
        ("SELECT a FROM t LIMIT 5", "O(n)"),
        ("SELECT a FROM t ORDER BY x_or(a) LIMIT 5", "O(n)"),
        ("SELECT * FROM t ORDER BY b", "O(n log n)"),
        (
            "SELECT sum(a) OVER (PARTITION BY b ORDER BY d) FROM t",
            "O(n log n)",
        ),
        ("SELECT * FROM t ASOF JOIN u ON t.a >= u.a", "O(n log n)"),
        ("SELECT * FROM t x JOIN t y ON x.a <> y.a", "O(n²)"),
        ("SELECT * FROM t, u", "O(n²)"),
        ("SELECT * FROM t JOIN u ON t.a < u.a", "O(n²)"),
        (
            "SELECT * FROM t x JOIN t y ON x.a < y.a AND x.d > y.d",
            "O(n²)",
        ),
        (
            "SELECT count(*) FROM t x JOIN t y ON levenshtein(x.b, y.b) < 3",
            "O(n²)",
        ),
        (
            "SELECT * FROM t WHERE EXISTS (SELECT 1 FROM u WHERE u.a > t.a)",
            "O(n²)",
        ),
        ("SELECT * FROM t x, t y ORDER BY x.b, y.b", "O(n² log n)"),
        ("SELECT * FROM t x, t y, u", "O(n³)"),
        (
            "WITH m AS MATERIALIZED (SELECT a FROM t) SELECT * FROM m x, m y",
            "O(n²)",
        ),
        ("SELECT * FROM range(100)", "O(1)"),
        ("SELECT 1 AS one", "O(1)"),
        ("DESCRIBE t", "O(1)"),
        (
            "WITH RECURSIVE r AS (SELECT 1 AS n UNION ALL SELECT n + 1 FROM r WHERE n < 3)
             SELECT * FROM r, t",
            "unknown",
        ),
        ("SELECT unnest(range(1000000)) AS n, a FROM t", "unknown"),
        ("SELECT * FROM t, range(t.a)", "unknown"),
    ] {
        let sql = sql.replace("x_or", "abs");
        let growth = weigh_one(&sql, &inputs).growth();
        let growth = growth.map_or("unknown".to_owned(), |growth| growth.to_string());
        if growth != expected {
            writeln!(wrong, "{sql}: {growth}, not {expected}").expect("text");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Whoever tries something with a small file has to be warned as well.
#[test]
fn the_growth_does_not_depend_on_todays_rows() {
    let folder = tempfile::tempdir().expect("folder");
    for content in ["a\n", "a\n1\n", "a\n1\n2\n3\n"] {
        let file = folder.path().join("s.csv");
        std::fs::write(&file, content).expect("write");
        let inputs = [("s", Source::Csv(path(folder.path(), "s.csv")))];
        for sql in [
            "SELECT * FROM s x, s y",
            "SELECT * FROM (FROM s WHERE a = 2) x JOIN s y ON x.a < y.a",
        ] {
            let growth = weigh_one(sql, &inputs).growth().expect("known");
            assert_eq!(growth.to_string(), "O(n²)", "{sql} with {content:?}");
        }
    }
}

/// DuckDB would calculate this while it makes its plan.
#[test]
fn weighing_does_not_do_the_work() {
    let sum = "list_sum(list_transform(range(200000000), lambda v: v * 2))::BIGINT";
    let start = Instant::now();
    let work = weigh_one(&format!("SELECT {sum} AS n"), &[]);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!((work.rows, work.rows.is_sign_negative()), (0.0, false));
}

/// Nothing keeps DuckDB from calculating what comes after `LIMIT`.
#[test]
fn a_step_that_cannot_be_weighed_does_not_cost_the_others_their_grade() {
    let (_folder, [t, _]) = tables();
    let endless = "SELECT * FROM t LIMIT list_sum(list_transform(range(20000), lambda v:
        list_sum(list_transform(range(1000000), lambda w: w + v))))::BIGINT";
    let from = |step: &str| Source::Step(step.to_owned());
    let start = Instant::now();
    let all = weigh(&[
        step("first", "FROM t", std::slice::from_ref(&t)),
        step("endless", endless, std::slice::from_ref(&t)),
        step("reader", "FROM endless", &[("endless", from("endless"))]),
        step("last", "FROM first", &[("first", from("first"))]),
    ]);
    assert!(start.elapsed() < Duration::from_secs(40));
    let known: Vec<bool> = all.iter().map(Result::is_ok).collect();
    assert_eq!(known, [true, false, false, true]);
    let message = &all[1].as_ref().expect_err("too long").message;
    assert!(message.contains("takes too long"), "{message}");
}

#[test]
fn work_is_what_is_read_and_what_is_compared() {
    let (_folder, inputs) = tables();
    let values = |sql: &str| weigh_one(sql, &inputs).amount().values;
    // Rows times columns, once for each time it is read.
    assert_eq!(values("SELECT a FROM t"), 3e3);
    assert_eq!(values("SELECT a FROM t UNION ALL SELECT a FROM t"), 6e3);
    assert_eq!(values("SELECT * FROM t JOIN u USING (a)"), 3e3 + 10e3);
    // And each pair is as much as the widest row.
    assert_eq!(
        values("SELECT * FROM t x JOIN t y ON x.a <> y.a"),
        6e3 + 3e6
    );
    assert_eq!(values("SELECT * FROM range(100)"), 100.0);

    let work = weigh_one("SELECT * FROM t JOIN u USING (a)", &inputs);
    assert_eq!(
        (work.rows, work.columns, work.basis),
        (6e3, 2, Basis::Counted)
    );
}

#[test]
fn rows_are_counted_whatever_a_file_looks_like() {
    let folder = tempfile::tempdir().expect("folder");
    let file = |name: &str, content: &str| {
        std::fs::write(folder.path().join(name), content).expect("write");
        Source::Csv(path(folder.path(), name))
    };
    for (content, rows, columns) in [
        ("a,b\n1,2\n3,4\n", 2.0, 2),
        ("a;b;c\n1;2;3", 1.0, 3),
        // A line can end inside a text.
        ("a,b\n1,\"x\ny\"\n2,\"z\"\n", 2.0, 2),
        ("a,b\n", 0.0, 2),
    ] {
        let work = weigh_one("FROM t", &[("t", file("odd[1] name.csv", content))]);
        assert_eq!((work.rows, work.columns), (rows, columns), "{content:?}");
        assert_eq!(work.basis, Basis::Counted);
        assert_eq!(work.amount().bytes, content.len() as f64);
    }
}

#[test]
fn a_large_text_file_is_estimated_from_pieces() {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "large.csv");
    // The lines get longer on the way, so its start alone would mislead.
    duckdb(&format!(
        "COPY (SELECT i, repeat('x', (i // 10000)::INT) AS b FROM range(400000) _(i)) TO '{file}'"
    ));
    let work = weigh_one("FROM t", &[("t", Source::Csv(file))]);
    assert_eq!(work.basis, Basis::Sampled);
    assert!((work.rows / 400_000.0 - 1.0).abs() < 0.1, "{}", work.rows);
}

/// Parquet stores repeated values once, so its size on disk says nothing.
#[test]
fn a_tiny_file_with_many_rows_is_not_light() {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "repeated.parquet");
    duckdb(&format!(
        "COPY (SELECT 1::TINYINT AS a, true AS b FROM range(60000000)) TO '{file}'"
    ));
    let bytes = std::fs::metadata(&file).expect("file").len();
    assert!(bytes < 1_000_000, "{bytes}");
    let work = weigh_one("SELECT sum(a) FROM t", &[("t", Source::Parquet(file))]);
    assert_eq!(work.amount().values, 120e6);
    assert_eq!(work.amount().grade().to_string(), "medium");
}

#[test]
fn a_step_is_judged_before_the_one_it_needs_has_run() {
    let (_folder, [t, u]) = tables();
    let from = |step: &str| Source::Step(step.to_owned());
    let all = weigh(&[
        // Types and names that are easy to get wrong.
        step(
            "odd",
            r#"SELECT a, {'x': a, 'y': [b]} AS "two ""words""", 'p'::ENUM ('p', 'q') AS e,
                      a::DECIMAL(38, 3) AS m, a::HUGEINT AS h, NULL AS nothing FROM t"#,
            &[t],
        ),
        step("few", "FROM u LIMIT 10", &[u]),
        step(
            "pairs",
            r#"SELECT x."two ""words"""."y"[1] AS b, x.e, y.m FROM odd x JOIN odd y ON x.a <> y.a"#,
            &[("odd", from("odd"))],
        ),
        step("wrong", "SELECT missing FROM few", &[("few", from("few"))]),
        step("after", "FROM wrong", &[("wrong", from("wrong"))]),
        step(
            "last",
            "FROM few, pairs",
            &[("few", from("few")), ("pairs", from("pairs"))],
        ),
    ]);
    let rows = |index: usize| all[index].as_ref().expect("known").rows;
    assert_eq!((rows(0), rows(1), rows(2)), (1e3, 5e3, 1e3));
    // About a million pairs came out of `pairs`, and 10 rows out of `few`.
    assert!((0.9e6..1.1e6).contains(&rows(5)), "{}", rows(5));
    assert_eq!(all[5].as_ref().expect("known").basis, Basis::Guessed);
    let message = &all[3].as_ref().expect_err("no such column").message;
    assert!(message.contains("missing"), "{message}");
    assert!(all[4].is_err());
}

fn ask(demo: &Demo, arguments: &[&str]) -> String {
    let ended = cakrawala(demo, arguments, "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert_eq!(ended.errors, "");
    ended.output
}

fn shops() -> Demo {
    let mut shops = "shop,town\n".to_owned();
    for shop in 0..100 {
        writeln!(shops, "{shop},{}", shop % 7).expect("text");
    }
    Demo::new(
        "[nodes.shops]\ndata = \"shops.csv\"\n\
         [nodes.towns]\ncode = \"towns.sql\"\ninputs = [\"shops\"]\n\
         [nodes.similar]\ncode = \"similar.sql\"\ninputs = [\"shops\"]\n",
        &[
            ("shops.csv", &shops),
            (
                "towns.sql",
                "SELECT town, count(*) AS n FROM shops GROUP BY town",
            ),
            (
                "similar.sql",
                "SELECT a.shop, b.shop AS other FROM shops a JOIN shops b ON a.shop <> b.shop",
            ),
        ],
    )
}

#[test]
fn it_shows_the_grade_the_growth_and_the_heaviest_step() {
    let demo = shops();
    // It only looks, so it needs no approval and leaves nothing behind.
    let ended = cakrawala(&demo, &["preflight", "--all"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert!(!demo.folder.path().join(".cakrawala").exists());
    assert_eq!(
        ask(&demo, &["preflight"]),
        "demo\n\
         \n  Light [O(n²)]\n\
         \n  light                   medium  heavy   extreme\
         \n  ─●───────●──────────────┼───────┼───────┼───────\
         \n           similar\n\
         \n  Heaviest: similar, 99% of the 52 kB to go through.\n\
         \nEvery step: cakrawala preflight --all\n"
    );
    assert_eq!(
        ask(&demo, &["preflight", "--all"]),
        "demo\n\
         \n  Light [O(n²)]\n\
         \n  step     weight  rows  columns  to go through  twice the data    growth\
         \n  similar  light   100   2        51 kB          4 times the work  [O(n²)]\
         \n  towns    light   100   2        500 B          2 times the work  [O(n)]\n\
         \n  data       light  52 kB to go through, 20,600 values\
         \n  structure  light  2 steps, the longest chain is 1\
         \n  external   light  no web files or outside services\
         \n  money      light  nothing that costs money\n"
    );
}

#[test]
fn it_says_how_much_is_left_to_do() {
    let demo = shops();
    let run = cakrawala(&demo, &["run"], "", true);
    assert!(
        run.errors.starts_with("demo  Light [O(n²)]\n\n"),
        "{}",
        run.errors
    );
    let text = ask(&demo, &["preflight"]);
    let done = "  If you run it now: nothing to do. Every step is up to date.\n";
    assert!(text.contains(done), "{text}");

    demo.write(
        "towns.sql",
        "SELECT town, max(shop) AS n FROM shops GROUP BY town",
    );
    let text = ask(&demo, &["preflight"]);
    let left = "  If you run it now: light. similar is up to date.\n";
    assert!(text.contains(left), "{text}");
    // The project itself is as heavy as before.
    assert!(text.contains("Light [O(n²)]"), "{text}");
}

#[test]
fn it_says_what_it_does_not_know() {
    let step = script("cat", "$input");
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.csv\"\n\
             [nodes.web]\ndata = \"https://example.com/t.csv\"\n\
             [nodes.fine]\ncode = \"fine.sql\"\ninputs = [\"t\"]\n\
             [nodes.wrong]\ncode = \"wrong.sql\"\ninputs = [\"t\"]\n\
             [nodes.far]\ncode = \"far.sql\"\ninputs = [\"web\"]\n\
             [nodes.program]\nrun = [{}]\ninputs = [\"t\"]\ngives = \"csv\"\n\
             [nodes.later]\ncode = \"later.sql\"\ninputs = [\"program\"]\n",
            step.run
        ),
        &[
            step.file,
            ("t.csv", "a\n1\n"),
            ("fine.sql", "FROM t"),
            ("wrong.sql", "SELECT b FROM t"),
            ("far.sql", "FROM web"),
            ("later.sql", "FROM program"),
        ],
    );
    let ended = cakrawala(&demo, &["preflight"], "", false);
    assert_eq!((ended.code, &ended.errors[..]), (Some(0), ""));
    let text = ended.output;
    for expected in [
        "  At least light [growth unknown]\n",
        "  Not known yet: program. It runs a program, which does not tell.\n",
        "  Not known yet: far. It reads data from the web, which is not looked up yet.\n",
        "  Not known yet: later. It needs a result that is not there yet.\n",
        "  Not known yet: wrong. Binder error: ",
        "  Heaviest so far: fine, 1 row and 1 column.\n",
    ] {
        assert!(text.contains(expected), "{expected:?} is not in:\n{text}");
    }
}

/// Without the user's approval, a project cannot even make it look elsewhere.
#[test]
fn it_stays_inside_the_project_without_approval() {
    let elsewhere = tempfile::tempdir().expect("folder");
    std::fs::write(elsewhere.path().join("t.csv"), "secret_name\n1\n").expect("write");
    let data = path(elsewhere.path(), "t.csv").replace('\\', "/");
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"{data}\"\n\
             [nodes.all]\ncode = \"a.sql\"\ninputs = [\"t\"]\n"
        )
        .replace("nodes.all", "nodes.every"),
        &[("a.sql", "SELECT nothing FROM t")],
    );
    let approved = ask(&demo, &["preflight"]);
    assert!(
        approved.contains("Not known yet: every. Binder error"),
        "{approved}"
    );
    demo.write(".cakrawala/id", "another project");
    let ended = cakrawala(&demo, &["preflight"], "", false);
    let expected = "Not known yet: every. It reads a file outside the project, which needs your approval first.";
    assert!(ended.output.contains(expected), "{}", ended.output);
    assert!(!ended.output.contains("secret_name"));
}

#[test]
fn a_recursive_query_is_never_simply_light() {
    let demo = Demo::new(
        "[nodes.count]\ncode = \"a.sql\"\n",
        &[(
            "a.sql",
            "WITH RECURSIVE r AS (SELECT 1 AS n UNION ALL SELECT n + 1 FROM r WHERE n < 1000000000)
             SELECT max(n) AS n FROM r",
        )],
    );
    let text = ask(&demo, &["preflight"]);
    assert!(
        text.contains("  At least light [growth unknown]\n"),
        "{text}"
    );
    let why = "  Not known for count: how many rounds a recursive query takes.\n";
    assert!(text.contains(why), "{text}");
}

/// Which source runs is not known before, so the heaviest pair counts.
#[test]
fn of_several_ways_to_run_the_heaviest_counts() {
    let source = |name: &str, answer: &str| {
        format!(
            "[nodes.{name}]\ncode = \"{name}.sql\"\nafter = [\"{}.{answer}\"]\n",
            if name.ends_with('a') {
                "first"
            } else {
                "second"
            }
        )
    };
    let nodes = [
        "[nodes.first]\ncode = \"yes.sql\"\ngives = \"choice\"\n".to_owned(),
        "[nodes.second]\ncode = \"yes.sql\"\ngives = \"choice\"\n".to_owned(),
        source("small_a", "yes"),
        source("large_a", "no"),
        source("small_b", "yes"),
        source("large_b", "no"),
        "[nodes.pairs]\ncode = \"pairs.sql\"\n\
         inputs = { a = [\"small_a\", \"large_a\"], b = [\"large_b\", \"small_b\"] }\n"
            .to_owned(),
    ];
    let demo = Demo::new(
        &nodes.concat(),
        &[
            ("yes.sql", "SELECT true AS yes"),
            ("small_a.sql", "SELECT 1 AS x"),
            ("large_a.sql", "SELECT range AS x FROM range(1000)"),
            ("small_b.sql", "SELECT 1 AS x"),
            ("large_b.sql", "SELECT range AS x FROM range(1000)"),
            ("pairs.sql", "SELECT * FROM a, b"),
        ],
    );
    let text = ask(&demo, &["preflight", "--all"]);
    let line = text.lines().find(|line| line.starts_with("  pairs"));
    let line = line.unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("~2,000") && line.contains("8 MB"), "{text}");
}

#[test]
fn a_skipped_step_is_not_called_up_to_date() {
    let demo = Demo::new(
        "[nodes.rain]\ncode = \"yes.sql\"\ngives = \"choice\"\n\
         [nodes.wet]\ncode = \"one.sql\"\nafter = [\"rain.yes\"]\n\
         [nodes.dry]\ncode = \"one.sql\"\nafter = [\"rain.no\"]\n",
        &[
            ("yes.sql", "SELECT true AS yes"),
            ("one.sql", "SELECT 1 AS n"),
        ],
    );
    let run = cakrawala(&demo, &["run"], "", true);
    assert_eq!(run.code, Some(0), "{}", run.errors);
    let text = ask(&demo, &["preflight"]);
    let left = "  If you run it now: nothing to do. rain and wet are up to date. dry is skipped.\n";
    assert!(text.contains(left), "{text}");
}

/// A project can come with results that somebody made by hand.
#[test]
fn a_saved_result_cannot_reach_other_files() {
    let folder = tempfile::tempdir().expect("folder");
    let secret = path(folder.path(), "secret.csv");
    std::fs::write(&secret, "secret_name\n1\n2\n").expect("write");
    let saved = folder.path().join("saved.duckdb");
    duckdb(&format!(
        "ATTACH '{}' AS s; CREATE VIEW s.result AS FROM read_csv('{secret}')",
        saved.display()
    ));
    let all = weigh(&[step(
        "one",
        "SELECT x FROM t",
        &[("t", Source::Saved(saved))],
    )]);
    let message = &all[0].as_ref().expect_err("a view").message;
    assert_eq!(message, "this saved result is not a table");
}

#[test]
fn it_asks_no_server_without_approval() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.set_nonblocking(true).expect("set");
    let address = listener.local_addr().expect("address");
    let demo = Demo::new(
        &format!(
            "[nodes.web]\ndata = \"http://{address}/t.csv\"\n\
             [nodes.far]\ncode = \"far.sql\"\ninputs = [\"web\"]\n"
        ),
        &[
            ("far.sql", "FROM web"),
            // As if there were results from before.
            (".cakrawala/keys/x.json", "{}"),
        ],
    );
    let ended = cakrawala(&demo, &["preflight"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let asked = listener.accept().map(|(_, from)| from);
    assert!(asked.is_err(), "{asked:?}");
}
