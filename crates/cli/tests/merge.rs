//! Neighbouring SQL steps that run as one query.

use std::path::Path;

use cakrawala_engine::project;

mod common;

use common::{Demo, duck, keys, only, results, rows, run_all, serve, try_node};

/// The files of a flow in which every step but the last is merged. Two steps
/// call different tables `rows`, and `clean` is read by both branches.
const NODES: &str = "[nodes.sales]\ndata = \"sales.csv\"\n\
    [nodes.shops]\ndata = \"shops.csv\"\n\
    [nodes.clean]\ncode = \"clean.sql\"\ninputs = { rows = \"sales\" }\n\
    [nodes.names]\ncode = \"names.sql\"\ninputs = { rows = \"shops\" }\n\
    [nodes.per_shop]\ncode = \"per_shop.sql\"\ninputs = [\"clean\"]\n\
    [nodes.best]\ncode = \"best.sql\"\ninputs = { rows = \"clean\" }\n\
    [nodes.report]\ncode = \"report.sql\"\ninputs = [\"per_shop\", \"best\", \"names\"]\n";
const FILES: &[(&str, &str)] = &[
    (
        "sales.csv",
        "shop,day,cups\n1,mon,5\n1,tue,7\n2,mon,3\n2,tue,-1\n",
    ),
    ("shops.csv", "id,name\n1,Harbour\n2,Airport\n"),
    (
        "clean.sql",
        "SELECT * FROM rows WHERE cups > 0; -- no refunds",
    ),
    (
        "names.sql",
        "SELECT id AS shop, upper(name) AS name FROM rows",
    ),
    (
        "per_shop.sql",
        "WITH rows AS (FROM clean) SELECT shop, sum(cups) AS cups, NULL AS note FROM rows GROUP BY shop",
    ),
    ("best.sql", "SELECT max(cups) AS cups FROM rows"),
    (
        "report.sql",
        "SELECT name, per_shop.cups, best.cups AS best, typeof(per_shop.cups) AS type, note\n\
         FROM per_shop JOIN names USING (shop), best ORDER BY name",
    ),
];

/// The same flow with `save = true` in every step.
fn separate(nodes: &str) -> String {
    nodes.replace(".sql\"\n", ".sql\"\nsave = true\n")
}

fn runs_inside(demo: &Demo, node: &str) -> Vec<String> {
    let project = project::load(demo.folder.path()).expect("a valid project");
    project.runs_inside(node).to_vec()
}

#[test]
fn merged_steps_give_the_same_as_separate_ones() {
    let merged = Demo::new(NODES, FILES);
    let apart = Demo::new(&separate(NODES), FILES);
    let columns = "name, cups, best, type, note";
    let expected = ["AIRPORT|3|7|HUGEINT", "HARBOUR|12|7|HUGEINT"];
    for (demo, saved) in [(&merged, 1), (&apart, 5)] {
        let all = run_all(demo.folder.path(), &demo.store, &duck()).expect("it runs");
        assert_eq!(all.len(), saved);
        assert_eq!(results(demo), saved);
        assert_eq!(rows(only(&all["report"]), columns), expected);
    }
    // Someone who changes `save` does not have to run anything again.
    assert_eq!(keys(&merged, "report"), keys(&apart, "report"));
}

#[test]
fn a_step_runs_inside_every_step_that_needs_it() {
    let demo = Demo::new(NODES, FILES);
    for node in ["clean", "names", "per_shop", "best"] {
        assert_eq!(runs_inside(&demo, node), ["report"], "{node}");
    }
    assert_eq!(runs_inside(&demo, "report"), Vec::<String>::new());

    let two = Demo::new(
        "[nodes.a]\ncode = \"a.sql\"\n\
         [nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n\
         [nodes.c]\ncode = \"b.sql\"\ninputs = [\"a\"]\n",
        &[("a.sql", "SELECT 1 AS n"), ("b.sql", "SELECT n FROM a")],
    );
    assert_eq!(runs_inside(&two, "a"), ["b", "c"]);
}

/// Each of these needs a result of its own.
#[test]
fn some_steps_always_run_by_themselves() {
    let command =
        "[nodes.c]\nrun = [\"git\", \"hash-object\", \"{a}\"]\ninputs = [\"a\"]\ngives = \"txt\"\n";
    for (why, a, more) in [
        ("asked for", "SELECT 1 AS n", "save = true\n"),
        ("not repeatable", "SELECT random() AS n", ""),
        ("read by a program", "SELECT 1 AS n", command),
        (
            "someone waits for it",
            "SELECT 1 AS n",
            "[nodes.c]\ncode = \"c.sql\"\nafter = [\"a\"]\n",
        ),
        (
            "it waits itself",
            "SELECT 1 AS n",
            "after = [\"d\"]\n[nodes.d]\ncode = \"c.sql\"\n",
        ),
    ] {
        let demo = Demo::new(
            &format!(
                "[nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n[nodes.a]\ncode = \"a.sql\"\n{more}"
            ),
            &[
                ("a.sql", a),
                ("b.sql", "SELECT n FROM a"),
                ("c.sql", "SELECT 1"),
            ],
        );
        assert_eq!(runs_inside(&demo, "a"), Vec::<String>::new(), "{why}");
        run_all(demo.folder.path(), &demo.store, &duck()).expect(why);
    }
}

/// Each step reads the one before it twice, so the work would double every time.
#[test]
fn a_step_is_not_repeated_without_end() {
    let mut nodes = "[nodes.s0]\ncode = \"s0.sql\"\n".to_owned();
    let mut files = vec![("s0.sql".to_owned(), "SELECT 1 AS n".to_owned())];
    for step in 1..=20 {
        let before = step - 1;
        nodes += &format!("[nodes.s{step}]\ncode = \"s{step}.sql\"\ninputs = [\"s{before}\"]\n");
        files.push((
            format!("s{step}.sql"),
            format!("SELECT x.n + y.n AS n FROM s{before} x, s{before} y"),
        ));
    }
    let files: Vec<_> = files.iter().map(|(a, b)| (&a[..], &b[..])).collect();
    let demo = Demo::new(&nodes, &files);
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(only(&saved), "n"), ["1048576"]);
    assert_eq!(runs_inside(&demo, "s19"), ["s20"]);
    // 2, 4 and 8 times, and 16 would be too often.
    assert_eq!(runs_inside(&demo, "s17"), ["s20"]);
    assert_eq!(runs_inside(&demo, "s16"), Vec::<String>::new());
}

#[test]
fn a_long_chain_becomes_a_few_queries() {
    let mut nodes = "[nodes.s0]\ncode = \"s0.sql\"\n".to_owned();
    let mut files = vec![("s0.sql".to_owned(), "SELECT 1 AS n".to_owned())];
    for step in 1..=300 {
        let before = step - 1;
        nodes += &format!("[nodes.s{step}]\ncode = \"s{step}.sql\"\ninputs = [\"s{before}\"]\n");
        files.push((
            format!("s{step}.sql"),
            format!("SELECT n + 1 AS n FROM s{before}"),
        ));
    }
    let files: Vec<_> = files.iter().map(|(a, b)| (&a[..], &b[..])).collect();
    let demo = Demo::new(&nodes, &files);
    assert_eq!(runs_inside(&demo, "s299"), ["s300"]);
    assert_eq!(runs_inside(&demo, "s280"), ["s300"]);
    assert_eq!(runs_inside(&demo, "s279"), Vec::<String>::new());
    assert_eq!(
        rows(only(&demo.run(&duck()).expect("it runs")), "n"),
        ["301"]
    );
}

/// The user looks for the mistake in the file that has it.
#[test]
fn a_mistake_points_to_its_own_file() {
    for (file, sql, expected) in [
        (
            "clean.sql",
            "SELECT *\nFROM rows\nWHERE nope > 0",
            "clean.sql:3: ",
        ),
        (
            "clean.sql",
            "SELECT shop,\n  upper(day)::INT AS cups\nFROM rows",
            "clean.sql:2: ",
        ),
        (
            "best.sql",
            "SELECT\n\n  max(upper(day)::INT) AS cups\nFROM rows",
            "best.sql:3: ",
        ),
        (
            "report.sql",
            "SELECT (name || 'x')::INT\nFROM names, best, per_shop",
            "report.sql:1: ",
        ),
    ] {
        let demo = Demo::new(NODES, FILES);
        demo.write(file, sql);
        let problem = demo.run(&duck()).expect_err("a mistake").to_string();
        assert!(problem.starts_with(expected), "{problem}");
    }
}

/// DuckDB lets the CSV reader do this conversion, and then cannot say who asked.
#[test]
fn a_mistake_without_a_place_names_every_step() {
    let demo = Demo::new(NODES, FILES);
    demo.write("clean.sql", "SELECT shop, day::INT AS cups FROM rows");
    let problem = demo.run(&duck()).expect_err("a mistake").to_string();
    assert!(problem.contains("\"mon\""), "{problem}");
    assert!(
        problem.ends_with(
            "\nThis can also come from `clean`, `per_shop`, `best`, `names`: they run inside this step"
        ),
        "{problem}"
    );
}

/// Each step has its own names, also when the last one uses the same.
#[test]
fn steps_can_call_different_tables_the_same() {
    let sum = "SELECT sum(n) AS n FROM rows";
    let demo = Demo::new(
        "[nodes.x]\ndata = \"x.csv\"\n[nodes.y]\ndata = \"y.csv\"\n\
         [nodes.a]\ncode = \"a.sql\"\ninputs = { rows = \"x\" }\n\
         [nodes.b]\ncode = \"a.sql\"\ninputs = { rows = \"a\" }\n\
         [nodes.c]\ncode = \"c.sql\"\ninputs = { b = \"b\", rows = \"y\" }\n",
        &[
            ("x.csv", "n\n1\n2\n"),
            ("y.csv", "n\n10\n"),
            ("a.sql", sum),
            ("c.sql", "SELECT b.n AS b, rows.n AS rows FROM b, rows"),
        ],
    );
    assert_eq!(runs_inside(&demo, "a"), ["c"]);
    assert_eq!(
        rows(only(&demo.run(&duck()).expect("it runs")), "b, rows"),
        ["3|10"]
    );

    let chain = Demo::new(
        "[nodes.x]\ndata = \"x.csv\"\n\
         [nodes.a]\ncode = \"a.sql\"\ninputs = { rows = \"x\" }\n\
         [nodes.b]\ncode = \"a.sql\"\ninputs = { rows = \"a\" }\n",
        &[("x.csv", "n\n1\n2\n"), ("a.sql", sum)],
    );
    assert_eq!(
        rows(only(&chain.run(&duck()).expect("it runs")), "n"),
        ["3"]
    );
}

/// The server could give each branch something else.
#[test]
fn branches_share_a_remote_file_without_a_version() {
    let (address, _) = serve(|_| String::new());
    let start = format!(
        "[nodes.t]\ndata = \"{address}\"\n[nodes.a]\ncode = \"a.sql\"\ninputs = [\"t\"]\n\
         [nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n"
    );
    let files = &[("a.sql", "FROM t"), ("b.sql", "FROM a")];
    let one = Demo::new(&start, files);
    let all = run_all(one.folder.path(), &one.store, &duck()).expect("it runs");
    assert_eq!(all.keys().collect::<Vec<_>>(), ["b"]);

    let two = format!("{start}[nodes.c]\ncode = \"b.sql\"\ninputs = [\"a\"]\n");
    let two = Demo::new(&two, files);
    let all = run_all(two.folder.path(), &two.store, &duck()).expect("it runs");
    assert_eq!(all.keys().collect::<Vec<_>>(), ["a", "b", "c"]);
}

/// In a loop, DuckDB would work out the merged step again in every round. A
/// sample with a fixed seed picks other rows when they arrive in another way.
#[test]
fn loops_and_samples_read_saved_results() {
    let rounds = "r AS (SELECT 1 AS n UNION ALL SELECT r.n + 1 FROM r, a WHERE r.n < most) SELECT max(n) AS n FROM r";
    for (sql, expected) in [
        (format!("WITH RECURSIVE {rounds}"), Some("5")),
        (
            format!(
                "WITH RECURSIVE x AS (FROM a), {}",
                rounds.replace("r, a", "r, x")
            ),
            Some("5"),
        ),
        (
            "SELECT count(*) AS n FROM a TABLESAMPLE reservoir(1 ROWS) REPEATABLE (42)".to_owned(),
            Some("1"),
        ),
        (
            "WITH x AS (FROM a) SELECT n FROM x USING SAMPLE bernoulli(50%) REPEATABLE (42)"
                .to_owned(),
            None,
        ),
    ] {
        let demo = Demo::new(
            "[nodes.a]\ncode = \"a.sql\"\n[nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n",
            &[("a.sql", "SELECT 5 AS most, 1 AS n"), ("b.sql", &sql)],
        );
        assert_eq!(runs_inside(&demo, "a"), Vec::<String>::new(), "{sql}");
        let found = rows(only(&demo.run(&duck()).expect(&sql)), "n");
        if let Some(expected) = expected {
            assert_eq!(found, [expected], "{sql}");
        }
    }
}

/// DuckDB refuses to open the same file under two names.
#[test]
fn one_saved_result_can_have_several_readers() {
    let demo = Demo::new(
        "[nodes.a]\ncode = \"a.sql\"\nsave = true\n\
         [nodes.b]\ncode = \"b.sql\"\ninputs = { x = \"a\", y = \"a\" }\n\
         [nodes.c]\ncode = \"c.sql\"\ninputs = [\"a\", \"b\"]\n",
        &[
            ("a.sql", "SELECT 1 AS n"),
            ("b.sql", "SELECT x.n + y.n AS n FROM x, y"),
            ("c.sql", "SELECT a.n + b.n AS n FROM a, b"),
        ],
    );
    assert_eq!(rows(only(&demo.run(&duck()).expect("it runs")), "n"), ["3"]);
}

/// Also when a merged step reads it, and not the one that runs.
#[test]
fn data_behind_a_merged_step_is_watched() {
    let demo = Demo::new(NODES, FILES);
    let engine = common::Meddler {
        duck: duck(),
        file: demo.folder.path().join("sales.csv"),
    };
    let problem = demo.run(&engine).expect_err("changed").to_string();
    assert!(
        problem.contains("the data of `sales` changed during the run"),
        "{problem}"
    );
    assert_eq!(results(&demo), 0);

    let before = keys(&demo, "report");
    demo.write("clean.sql", "SELECT * FROM rows");
    assert_ne!(keys(&demo, "report"), before);
}

/// For example to look at it.
#[test]
fn a_merged_step_can_also_run_by_itself() {
    let demo = Demo::new(NODES, FILES);
    let saved = try_node(&demo, "per_shop", &common::KEEP_GOING).expect("it runs");
    assert_eq!(rows(only(&saved), "shop, cups"), ["1|12", "2|3"]);
}

#[test]
fn an_order_survives_the_merge() {
    let nodes = "[nodes.a]\ncode = \"a.sql\"\n[nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n";
    let demo = Demo::new(
        nodes,
        &[
            (
                "a.sql",
                "SELECT n, n % 7 AS m FROM range(300000) t(n) ORDER BY m DESC, n",
            ),
            ("b.sql", "SELECT n, m FROM a WHERE n % 2 = 0"),
        ],
    );
    let saved = demo.run(&duck()).expect("it runs");
    let sorted = |path: &Path| {
        rows(
            path,
            "(SELECT count(*) FROM (SELECT m < lead(m) OVER (ORDER BY rowid) AS up FROM r.result) WHERE up)",
        )
    };
    assert_eq!(sorted(only(&saved))[0], "0");
}

/// Its limit is about its own work, and nobody can tell that apart inside
/// another step.
#[test]
fn a_step_with_limits_runs_by_itself() {
    let demo = |limits: &str| {
        let nodes = NODES.replace("[nodes.names]\n", &format!("[nodes.names]\n{limits}\n"));
        Demo::new(&nodes, FILES)
    };
    assert_eq!(runs_inside(&demo(""), "names"), ["report"]);
    let limited = demo("limits = { time = \"1 h\" }");
    assert!(runs_inside(&limited, "names").is_empty());
    assert_eq!(runs_inside(&limited, "best"), ["report"]);
}
