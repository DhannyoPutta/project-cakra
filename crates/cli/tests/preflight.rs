//! `cakrawala preflight`: how heavy a project is, without running it.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cakrawala_engine::complexity::{Basis, Kind, Open, Work};
use cakrawala_engine::run::{Engine, Failure, JobInput, Source, Step};
use cakrawala_engine::{preflight, project};

mod common;

use common::{Demo, KEEP_GOING, PROGRAM, cakrawala, command, duck, script};

fn step(name: &str, sql: &str, inputs: &[(&str, Source)]) -> Step {
    let inputs = inputs.iter().map(|(name, source)| JobInput {
        name: (*name).to_owned(),
        source: source.clone(),
    });
    Step {
        name: name.to_owned(),
        sql: sql.to_owned(),
        inputs: inputs.collect(),
        is_saved: false,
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
        (
            "SELECT * FROM u QUALIFY row_number() OVER (PARTITION BY a ORDER BY x) <= 3",
            "O(n)",
        ),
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
    // Short lists, so that it ends for the time that it takes and not for its memory.
    let endless = "SELECT * FROM t LIMIT list_sum(list_transform(range(1000), lambda s:
        list_sum(list_transform(range(1000), lambda u:
        list_sum(list_transform(range(1000), lambda v:
        list_sum(list_transform(range(1000), lambda w: s + u + v + w))))))))::BIGINT";
    let from = |step: &str| Source::Step(step.to_owned());
    let start = Instant::now();
    let all = weigh(&[
        step("first", "FROM t", std::slice::from_ref(&t)),
        step("endless", endless, std::slice::from_ref(&t)),
        step("another", endless, std::slice::from_ref(&t)),
        step("reader", "FROM endless", &[("endless", from("endless"))]),
        step("last", "FROM first", &[("first", from("first"))]),
    ]);
    // Each of the two gets 10 seconds, at the same time.
    assert!(start.elapsed() < Duration::from_secs(18));
    let known: Vec<bool> = all.iter().map(Result::is_ok).collect();
    assert_eq!(known, [true, false, false, false, true]);
    for late in &all[1..3] {
        let message = &late.as_ref().expect_err("too long").message;
        assert!(message.contains("takes too long"), "{message}");
    }
}

/// Steps are estimated at the same time, so the numbers would change from one
/// time to the next.
#[test]
fn an_estimate_does_not_depend_on_the_other_steps() {
    let folder = tempfile::tempdir().expect("folder");
    let (one, two) = (
        path(folder.path(), "one.parquet"),
        path(folder.path(), "two.csv"),
    );
    let columns = "i AS a, (i * 7919) % 5003 AS b, repeat('x', (i % 90)::INT) || i % 700 AS c,
        repeat('word ', 190) || i % 11 AS d, (i % 13) / 7 AS e";
    duckdb(&format!(
        "COPY (SELECT {columns} FROM range(200000) _(i)) TO '{one}';
         COPY (SELECT {columns} FROM range(20000) _(i)) TO '{two}'"
    ));
    let inputs = [("one", Source::Parquet(one)), ("two", Source::Csv(two))];
    let steps: Vec<Step> = [
        "SELECT b, count(*) FROM one GROUP BY b",
        "SELECT d, sum(b) FROM one GROUP BY d",
        "SELECT * FROM one WHERE c LIKE '%69' AND d LIKE '%3'",
        "SELECT c, max(d) FROM one WHERE e > 1 GROUP BY c",
        "SELECT * FROM one JOIN two USING (b)",
        "SELECT x.c FROM one x JOIN two y ON x.c = y.c WHERE y.e < 1",
        "SELECT DISTINCT b, c, e FROM two",
        "SELECT * FROM two ORDER BY d",
    ]
    .iter()
    .enumerate()
    .map(|(number, sql)| step(&format!("s{number}"), sql, &inputs))
    .collect();
    let together = weigh(&steps);
    for (step, together) in steps.iter().zip(together) {
        let alone = weigh(std::slice::from_ref(step)).remove(0).expect("known");
        assert_eq!(together.expect("known"), alone, "{}", step.sql);
    }
}

#[test]
fn work_is_what_is_read_and_what_is_compared() {
    let (_folder, inputs) = tables();
    let values = |sql: &str| weigh_one(sql, &inputs).amount().values;
    // Rows times the columns it needs, once for each time it is read.
    assert_eq!(values("SELECT a FROM t"), 1e3);
    assert_eq!(values("SELECT a FROM t WHERE b <> 'x'"), 2e3);
    assert_eq!(values("SELECT a FROM t UNION ALL SELECT a FROM t"), 2e3);
    assert_eq!(values("SELECT * FROM t JOIN u USING (a)"), 3e3 + 10e3);
    // And each pair is as much as the widest row.
    assert_eq!(
        values("SELECT * FROM t x JOIN t y ON x.a <> y.a"),
        6e3 + 3e6
    );
    assert_eq!(
        values("SELECT x.a FROM t x JOIN t y ON x.a <> y.a"),
        2e3 + 1e6
    );
    assert_eq!(values("SELECT * FROM range(100)"), 100.0);
    // A file knows how many rows it has, but they still count a little.
    let counted = weigh_one("SELECT count(*) FROM t", &inputs).amount();
    assert_eq!((counted.values, counted.bytes), (0.0, 1e3));

    let work = weigh_one("SELECT * FROM t JOIN u USING (a)", &inputs);
    assert_eq!(
        (work.rows, work.columns, work.basis),
        (6e3, 2, Basis::Counted)
    );
}

/// The work besides going through the data, in bytes that would take as long.
#[test]
fn sorting_functions_and_saving_count_extra() {
    let (folder, mut inputs) = tables();
    let extra = |sql: &str, kind: Kind, inputs: &[(&str, Source)]| -> f64 {
        let parts = weigh_one(sql, inputs).parts.into_iter();
        let parts = parts.filter(|part| part.kind == kind);
        parts.map(|part| part.amount.extra).sum()
    };
    let of = |sql: &str, kind| extra(sql, kind, &inputs);

    // 150 bytes to put a row in order, and four times its 8 bytes to move it.
    assert_eq!(of("SELECT a FROM t ORDER BY a", Kind::Sort), 182e3);
    let wide = of("SELECT * FROM t ORDER BY a", Kind::Sort);
    assert!((205e3..215e3).contains(&wide), "{wide}");
    assert_eq!(of("SELECT a FROM t", Kind::Sort), 0.0);
    // The first few are found without sorting.
    let few = "SELECT a FROM t ORDER BY a LIMIT 5";
    assert_eq!(
        (of(few, Kind::Sort), of(few, Kind::Compute)),
        (0.0, 5.0 * 1e3)
    );

    // Sums are part of going through the data.
    assert_eq!(of("SELECT sum(a), max(d) FROM t", Kind::Compute), 0.0);
    let functions = [
        "b LIKE '%7%'",
        "lower(b)",
        "regexp_replace(b, '[0-7]', '', 'g')",
    ];
    let mut last = 0.0;
    for function in functions {
        let cost = of(&format!("SELECT {function} AS x FROM t"), Kind::Compute);
        assert!(cost > last, "{function}: {cost}");
        last = cost;
    }
    // Two long texts are compared letter by letter.
    let long = "SELECT levenshtein(repeat(b, 1), 'a text with about thirty letters') AS x FROM t";
    assert!(of(long, Kind::Compute) > 2.0 * last);
    // In a filter as well, and in a sum.
    for sql in [
        "SELECT a FROM t WHERE regexp_replace(b, '1', '') = '2'",
        "SELECT sum(length(regexp_replace(b, '1', ''))) AS x FROM t",
        "SELECT b FROM t GROUP BY b, regexp_replace(b, '1', '')",
    ] {
        assert!(of(sql, Kind::Compute) >= 100e3, "{sql}");
    }
    // It stops after a few rows.
    let sql = "SELECT lower(b) AS x FROM t";
    let first = "SELECT lower(x) AS y FROM (SELECT b AS x FROM u, t LIMIT 5)";
    assert!(of(first, Kind::Compute) < of(sql, Kind::Compute));

    // A result of 1,000 rows with 8 bytes each.
    assert_eq!(of("SELECT a FROM t", Kind::Save), 64e3);
    assert_eq!(of("SELECT max(a) AS a FROM t", Kind::Save), 64.0);

    let text = path(folder.path(), "t.csv");
    std::fs::write(&text, "a,b\n1,2\n").expect("write");
    inputs[0].1 = Source::Csv(text);
    assert_eq!(extra("SELECT a FROM t", Kind::TextFile, &inputs), 5.0 * 8.0);
}

/// Work was measured on the computer of the owner: the processor time of a run without the
/// time that DuckDB needs to start, turned into MB by how fast it goes through data. The
/// weight does not depend on the computer that runs this test.
#[test]
fn small_queries_weigh_about_as_much_as_they_work() {
    let folder = tempfile::tempdir().expect("folder");
    let make = |name: &str, format: &str, columns: &str, count: usize, rows: usize| -> String {
        let file = path(folder.path(), name);
        let columns: Vec<String> = (0..count)
            .map(|place| {
                let column = columns.replace('@', &format!("hash(i * 1000 + {place})"));
                format!("{column} AS c{place}")
            })
            .collect();
        let columns = columns.join(", ");
        duckdb(&format!(
            "COPY (SELECT {columns} FROM range({rows}) _(i)) TO '{file}' (FORMAT {format})"
        ));
        file
    };
    let number = "(@ % 100000)::INT";
    let time = "TIMESTAMP '2024-01-01' + to_seconds((@ % 10000000)::BIGINT)";
    let csv = |name, columns, count, rows| Source::Csv(make(name, "csv", columns, count, rows));
    let parquet_of = |name, columns, rows| Source::Parquet(make(name, "parquet", columns, 1, rows));
    let parquet = |name, columns| parquet_of(name, columns, 200_000);

    let ten = path(folder.path(), "ten.parquet");
    duckdb(&format!(
        "COPY (SELECT i AS a, md5(i::VARCHAR) AS h, 'Customer ' || (i % 90000) AS n,
                      (hash(i) % 1000)::INT AS k, (hash(i * 7) % 1000003) / 1000003.0 AS x,
                      'https://shop.example.com/products/' || (hash(i) % 5000) || '?ref=' ||
                      md5((i * 3)::VARCHAR) AS url
               FROM range(1200000) _(i)) TO '{ten}'"
    ));
    let few = path(folder.path(), "few.parquet");
    duckdb(&format!(
        "COPY (SELECT h, url FROM '{ten}' LIMIT 200000) TO '{few}'"
    ));
    let ten = || Source::Parquet(ten.clone());
    let few = || Source::Parquet(few.clone());

    let mut wrong = String::new();
    let count = "SELECT count(*) AS n FROM t";
    let all = "SELECT c0 FROM t";
    for (what, sql, source, measured) in [
        // DuckDB tries out what the columns are, each time it plans.
        ("wide", count, csv("wide.csv", number, 80, 2_000), 490e6),
        ("usual", count, csv("usual.csv", number, 20, 20_000), 230e6),
        ("times", count, csv("times.csv", time, 7, 1_000), 180e6),
        // It tries several ways to make texts smaller.
        ("names", all, parquet("a", "'Customer ' || i"), 137e6),
        ("codes", all, parquet("b", "md5(i::VARCHAR)"), 509e6),
        ("digits", all, parquet("c", "@::VARCHAR"), 321e6),
        (
            "kinds",
            all,
            parquet("d", "['new', 'paid'][(@ % 2 + 1)::INT]"),
            30e6,
        ),
        (
            "md5",
            "SELECT md5(c0::VARCHAR) AS c FROM t",
            parquet("e", "i"),
            490e6,
        ),
        (
            "sha256",
            "SELECT sha256(c0::VARCHAR) AS c FROM t",
            parquet("f", "i"),
            1_000e6,
        ),
        // Texts in lists and structs are saved like others.
        (
            "struct",
            "SELECT {'a': h, 'b': url} AS r FROM t",
            few(),
            758e6,
        ),
        ("list", "SELECT [h, url] AS r FROM t", few(), 780e6),
        (
            "all in one list",
            "SELECT list(h) AS r FROM t",
            few(),
            379e6,
        ),
        (
            "all in one text",
            "SELECT string_agg(h, ',') AS r FROM t",
            few(),
            121e6,
        ),
        (
            "words",
            "SELECT string_split(url, '/') AS r FROM t",
            few(),
            700e6,
        ),
        // What a function gives decides, and not what it gets.
        (
            "often nothing",
            "SELECT CASE WHEN length(url) > 74 THEN sha256(h) ELSE '' END AS r FROM t",
            few(),
            718e6,
        ),
        ("or", "SELECT coalesce(NULL, h) AS r FROM t", few(), 353e6),
        (
            "all but the last",
            "SELECT left(url, -10) AS r FROM t",
            few(),
            500e6,
        ),
        ("repeated", "SELECT repeat(h, 5) AS r FROM t", few(), 900e6),
        (
            "filled",
            "SELECT rpad(h, 200, '.') AS r FROM t",
            few(),
            837e6,
        ),
        (
            "piece",
            "SELECT split_part(url, '=', 2) AS r FROM t",
            few(),
            381e6,
        ),
        (
            "number",
            "SELECT length(url)::VARCHAR AS r FROM t",
            few(),
            79e6,
        ),
        // The first rows of a table can look different from the others.
        (
            "late",
            all,
            parquet(
                "late",
                "CASE WHEN i < 300 THEN 'none' ELSE sha256(i::VARCHAR) END",
            ),
            1_015e6,
        ),
        // DuckDB writes large texts as they are.
        (
            "large",
            all,
            parquet_of("large", "repeat(md5(i::VARCHAR), 260)", 2_000),
            160e6,
        ),
        (
            "less large",
            all,
            parquet_of("less", "repeat(md5(i::VARCHAR), 190)", 2_600),
            1_195e6,
        ),
        // A few rows of a Parquet file cost the page that they are in, for each column.
        ("ten", "FROM t LIMIT 10", ten(), 97e6),
        ("found", "FROM t WHERE k = 3 LIMIT 10", ten(), 305e6),
        ("top", "FROM t ORDER BY x LIMIT 10", ten(), 272e6),
        // All of them are in one part of the file.
        ("last", "FROM t ORDER BY a DESC LIMIT 10", ten(), 65e6),
    ] {
        let weight = weigh_one(sql, &[("t", source)]).amount().weight();
        let close = measured / 2.2..measured * 2.5;
        if !close.contains(&weight) {
            wrong += &format!("{what}: {weight:e} for {measured:e}\n");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Any mistake about how many groups there are is there twice when they are compared.
#[test]
fn a_format_for_dates_does_not_hide_groups() {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "t.parquet");
    // One row for each millisecond, or for each second.
    duckdb(&format!(
        "COPY (SELECT i AS a, TIMESTAMP '2026-01-01' + to_milliseconds(i) AS fast,
                      TIMESTAMP '2026-01-01' + to_seconds(i) AS slow
               FROM range(100000) _(i)) TO '{file}'"
    ));
    let inputs = [("t", Source::Parquet(file))];
    for (text, other) in [
        ("strftime('%Y-%m-%d %H:%M:%S', slow)", 1e5),
        ("strftime(slow, '%Y-%m-%d %H:%M:%S')", 1e5),
        ("strftime(fast, '%H:%M:%S.%f')", 1e5),
        ("strftime(fast, '%H:%M:%S.%g')", 1e5),
        ("strftime(fast, '%H:%M:%S')", 101.0),
        ("strftime('%Y', slow)", 2.0),
    ] {
        let groups = format!("SELECT {text} AS s, sum(a) AS v FROM t GROUP BY 1");
        let sql = format!("WITH g AS ({groups}) SELECT count(*) AS n FROM g JOIN t ON g.v < t.a");
        let step = weigh_one(&sql, &inputs);
        let pairs = step.parts.iter().filter(|part| part.kind == Kind::Pairs);
        let pairs: f64 = pairs.map(|part| part.amount.values).sum();
        let found = pairs / 1e5 / step.columns as f64;
        let close = other * 0.45..=other * 1.1;
        assert!(close.contains(&found), "{text}: {found} for {other}");
    }
}

/// DuckDB can stop early, and calculates each side of `<` only once.
#[test]
fn functions_count_for_the_rows_they_see() {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "t.parquet");
    duckdb(&format!(
        "COPY (SELECT i AS a, 'text ' || i AS b, hash(i) % 1000 AS c FROM range(300000) _(i)) TO '{file}'"
    ));
    let inputs = [("t", Source::Parquet(file))];
    let rows = |sql: &str, kind: Kind| -> f64 {
        let parts = weigh_one(sql, &inputs).parts.into_iter();
        let parts = parts.filter(|part| part.kind == kind);
        parts.map(|part| part.rows).fold(0.0, f64::max)
    };
    let lower = |rest: &str| {
        rows(
            &format!("SELECT * FROM (SELECT lower(b) AS x, c FROM t{rest}"),
            Kind::Compute,
        )
    };
    assert_eq!(lower(")"), 300e3);
    // The smaller one of two limits counts.
    assert_eq!(lower(" LIMIT 90000) LIMIT 5"), 2048.0);
    // It needs more than 20,000 rows to find as many that are kept.
    let kept = lower(" WHERE random() < 2) WHERE x || random() > 'text 5' LIMIT 20000");
    assert!((30e3..=300e3).contains(&kept), "{kept}");
    let sides = rows(
        "SELECT * FROM t x JOIN t y ON lower(x.b) < y.b",
        Kind::Compute,
    );
    assert!(sides <= 600e3, "{sides}");
    let pairs = "SELECT * FROM t x JOIN t y ON x.a <> y.a AND levenshtein(x.b, y.b) < 5";
    assert_eq!(rows(pairs, Kind::Compute), 9e10);
    // A function that sees both rows has no side of its own.
    let pairs = "SELECT * FROM t x JOIN t y ON x.a <> y.a AND regexp_matches(x.b, y.b)";
    assert_eq!(rows(pairs, Kind::Compute), 9e10);
    // If fewer rows come out than the limit, all of them have to be looked at.
    let few = "SELECT * FROM t WHERE lower(b) = 'x' AND upper(b) = 'Y' LIMIT 5";
    assert_eq!(rows(few, Kind::Compute), 300e3);
    // Only a few rows are kept without sorting.
    assert_eq!(rows("SELECT * FROM t ORDER BY b LIMIT 10", Kind::Sort), 0.0);
    assert_eq!(
        rows("SELECT * FROM t ORDER BY b LIMIT 50000", Kind::Sort),
        300e3
    );
}

#[test]
fn the_parts_of_a_join_have_their_own_kind_and_growth() {
    let (_folder, inputs) = tables();
    let growth = |sql: &str, kind: Kind| {
        let parts = weigh_one(sql, &inputs).parts.into_iter();
        let parts = parts.filter(|part| part.kind == kind);
        parts.map(|part| part.growth.power).max()
    };
    // `lower` runs once for each row, and only the comparing for each pair.
    let sides = "SELECT * FROM t x JOIN t y ON lower(x.b) < lower(y.b)";
    assert_eq!(growth(sides, Kind::Compute), Some(1));
    assert_eq!(growth(sides, Kind::Pairs), Some(2));

    // Far more rows come out than go in. That is no reading.
    let many = "SELECT x.x + y.x AS z FROM (SELECT a % 2 AS k, x FROM u) x \
                JOIN (SELECT a % 2 AS k, x FROM u) y USING (k)";
    let parts = weigh_one(many, &inputs).parts;
    let read = parts.iter().filter(|part| part.kind == Kind::Through);
    let read = read.map(|part| part.amount.values).fold(0.0, f64::max);
    assert!(read <= 10e3, "{read}");
}

/// The values of the other columns still say how many rows are kept.
#[test]
fn a_damaged_column_does_not_hide_the_others() {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "t.parquet");
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    duckdb
        .execute_batch(&format!(
            "COPY (SELECT 'text ' || i % 100 AS a, 'other ' || hash(i) AS b FROM range(100000) _(i))
             TO '{file}'"
        ))
        .expect("written");
    let places =
        "SELECT min(least(data_page_offset, coalesce(dictionary_page_offset, data_page_offset))),
                         sum(total_compressed_size)::BIGINT
                  FROM parquet_metadata(?) WHERE path_in_schema = 'b' AND row_group_id = 0";
    let (start, length): (usize, usize) = duckdb
        .query_row(places, [&file], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("its place");
    let mut bytes = std::fs::read(&file).expect("read");
    bytes[start..start + length].fill(0xff);
    std::fs::write(&file, bytes).expect("written");

    let inputs = [("t", Source::Parquet(file))];
    let rows = rows_of("SELECT a, b FROM t WHERE a LIKE '%7'", &inputs);
    assert!((8e3..12e3).contains(&rows), "{rows}");
}

/// Each step gets as good an estimate as if it were alone, however many there
/// are and whatever they look at.
#[test]
fn many_steps_on_one_wide_file_are_all_estimated() {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "wide.parquet");
    let columns: Vec<String> = (0..10)
        .map(|n| format!("repeat('some words ', 12) || (i + {n}) % 100 AS c{n}"))
        .collect();
    duckdb(&format!(
        "COPY (SELECT {} FROM range(100000) _(i)) TO '{file}'",
        columns.join(", ")
    ));
    let inputs = [("wide", Source::Parquet(file))];
    let steps: Vec<Step> = (0..45)
        .map(|n| {
            let skipped = [n % 10, (n / 10 + n + 1) % 10];
            let kept = (0..10).filter(|column| !skipped.contains(column));
            let kept: Vec<String> = kept.map(|column| format!("c{column}")).collect();
            let sql = format!(
                "SELECT {} FROM wide WHERE {} LIKE '%7'",
                kept.join(", "),
                kept[0]
            );
            step(&format!("s{n}"), &sql, &inputs)
        })
        .collect();
    for (step, work) in steps.iter().zip(weigh(&steps)) {
        let parts = work.expect("known").parts;
        let saved = parts.iter().find(|part| part.kind == Kind::Save);
        let rows = saved.expect("saved").rows;
        assert!((8e3..12e3).contains(&rows), "{}: {rows}", step.sql);
    }
}

/// Finding equal rows is quick as long as there are few different ones.
#[test]
fn many_groups_count_more_than_few() {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "t.parquet");
    duckdb(&format!(
        "COPY (SELECT i AS id, i % 10 AS kind FROM range(2000000) _(i)) TO '{file}'"
    ));
    let inputs = [("t", Source::Parquet(file))];
    let matching = |sql: &str| -> f64 {
        let parts = weigh_one(sql, &inputs).parts.into_iter();
        let parts = parts.filter(|part| part.kind == Kind::Match);
        parts.map(|part| part.amount.extra).sum()
    };
    let few = matching("SELECT kind, count(*) AS n FROM t GROUP BY 1");
    let many = matching("SELECT id, count(*) AS n FROM t GROUP BY 1");
    assert!(many > 10.0 * few, "{many} and {few}");
    let small = matching("SELECT x.id FROM t x JOIN (FROM t WHERE id < 1000) y USING (id)");
    let large = matching("SELECT x.id FROM t x JOIN t y USING (id)");
    assert!(large > 5.0 * small, "{large} and {small}");
}

/// A step that runs inside of another one writes nothing.
#[test]
fn only_what_is_saved_counts_as_saving() {
    let nodes = |save: &str| {
        format!(
            "[nodes.t]\ndata = \"t.csv\"\n\
             [nodes.first]\ncode = \"first.sql\"\ninputs = [\"t\"]\n{save}\
             [nodes.last]\ncode = \"last.sql\"\ninputs = [\"first\"]\n"
        )
    };
    let files = [
        ("t.csv", "a\n1\n2\n"),
        ("first.sql", "FROM t"),
        ("last.sql", "SELECT a FROM first"),
    ];
    for (save, expected) in [("", false), ("save = true\n", true)] {
        let demo = Demo::new(&nodes(save), &files);
        let project = project::load(demo.folder.path()).expect("a valid project");
        let found = preflight::look(&project, None, false, None, &duck(), &KEEP_GOING);
        let saves: Vec<bool> = found
            .steps
            .iter()
            .map(|(name, work)| {
                let work = work.as_ref().unwrap_or_else(|_| panic!("{name}"));
                work.parts.iter().any(|part| part.kind == Kind::Save)
            })
            .collect();
        assert_eq!(saves, [expected, true], "{save}");
    }
}

/// The weight of each step of a project, without what its results take.
fn weights(nodes: &[(&str, &str, &str, &str)], columns: usize) -> Vec<f64> {
    let mut manifest = "[nodes.t]\ndata = \"t.csv\"\n".to_owned();
    let mut files = Vec::new();
    for (name, sql, inputs, more) in nodes {
        manifest += &format!("[nodes.{name}]\ncode = \"{name}.sql\"\ninputs = [{inputs}]\n{more}");
        files.push((format!("{name}.sql"), (*sql).to_owned()));
    }
    let line = |cell: &dyn Fn(usize) -> String| {
        let cells: Vec<String> = (0..columns).map(cell).collect();
        cells.join(",") + "\n"
    };
    let rows = (0..500).map(|row| line(&|place| (row * place).to_string()));
    let table = line(&|place| format!("c{place}")) + &rows.collect::<String>();
    files.push(("t.csv".to_owned(), table));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (&**name, &**text))
        .collect();
    let demo = Demo::new(&manifest, &files);
    let project = project::load(demo.folder.path()).expect("a valid project");
    let found = preflight::look(&project, None, false, None, &duck(), &KEEP_GOING);
    let weight = |(name, work): &(&str, Result<Work, _>)| match work {
        Ok(work) => work.amount().weight(),
        Err(_) => panic!("{name}"),
    };
    found.steps.iter().map(weight).collect()
}

/// Measured: DuckDB plans a file three times for a step by itself, and for one inside another
/// once more for itself, and once more for each step around it that it is planned for.
#[test]
fn a_step_that_others_read_opens_its_files_for_each_of_them() {
    let first = |others: &[(&str, &str, &str, &str)]| {
        let mut nodes = vec![("first", "FROM t", "\"t\"", "")];
        nodes.extend(others);
        weights(&nodes, 30)[0]
    };
    let alone = weights(&[("first", "FROM t", "\"t\"", "save = true\n")], 30)[0];
    let names: Vec<String> = (0..10).map(|n| format!("r{n}")).collect();
    let readers: Vec<_> = names
        .iter()
        .map(|name| (&name[..], "SELECT c0 FROM first", "\"first\"", ""))
        .collect();
    let last = ("last", "SELECT c0 FROM b", "\"b\"", "");
    let twice = "SELECT x.c0 FROM first x JOIN first y USING (c0)";
    for (what, others, times) in [
        ("one", readers[..1].to_vec(), 5.0 / 3.0),
        ("four", readers[..4].to_vec(), 20.0 / 3.0),
        ("ten", readers.clone(), 50.0 / 3.0),
        (
            "levels",
            vec![("b", "FROM first", "\"first\"", ""), last],
            7.0 / 3.0,
        ),
        ("twice", vec![("b", twice, "\"first\"", "")], 7.0 / 3.0),
    ] {
        let found = first(&others) / alone;
        let close = times * 0.95..times * 1.05;
        assert!(close.contains(&found), "{what}: {found} for {times}");
    }
}

/// Who adds one more reader to a step pays for that one, and not for those that ran before.
#[test]
fn only_the_steps_that_run_repeat_what_they_take_along() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.first]\ncode = \"first.sql\"\ninputs = [\"t\"]\n\
         [nodes.one]\ncode = \"one.sql\"\ninputs = [\"first\"]\n\
         [nodes.two]\ncode = \"one.sql\"\ninputs = [\"first\"]\n",
        &[
            ("t.csv", "a\n1\n2\n"),
            ("first.sql", "FROM t"),
            ("one.sql", "SELECT a FROM first"),
        ],
    );
    let project = project::load(demo.folder.path()).expect("a valid project");
    let found = preflight::look(&project, None, false, None, &duck(), &KEEP_GOING);
    let weight = |steps: &[&str]| {
        let load = found.load_of(&|step| steps.contains(&step));
        load.amount().weight()
    };
    let (one, both) = (weight(&["first", "one"]), weight(&["first", "one", "two"]));
    assert!((one * 1.99..one * 2.01).contains(&both), "{one} and {both}");
}

/// A result that a run saves first has to be opened as one that is there.
#[test]
fn opening_a_result_counts_before_it_is_there() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.first]\ncode = \"first.sql\"\ninputs = [\"t\"]\nsave = true\n\
         [nodes.last]\ncode = \"last.sql\"\ninputs = [\"first\"]\n",
        &[
            ("t.csv", "a\n1\n2\n"),
            ("first.sql", "FROM t"),
            ("last.sql", "SELECT a + 1 AS a FROM first"),
        ],
    );
    let weight = || -> f64 {
        let shown = ask(&demo, &["preflight", "--all"]);
        let line = shown
            .lines()
            .find(|line| line.trim_start().starts_with("last"));
        let words: Vec<&str> = line.expect("last").split_whitespace().collect();
        let place = words.iter().rposition(|word| *word == "MB");
        // Less than that is shown in kB.
        place.map_or(0.0, |place| words[place - 1].parse().expect("a number"))
    };
    let before = weight();
    assert!((14.0..20.0).contains(&before), "{before}");
    cakrawala(&demo, &["run"], "", true);
    assert!((before - weight()).abs() <= 1.0, "{before}, {}", weight());
}

/// 100,000 trips in ten parts, in the order of their time.
fn trips() -> (tempfile::TempDir, String) {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "trips.parquet");
    duckdb(&format!(
        "COPY (SELECT TIMESTAMP '2026-01-01' + to_minutes(i::INT) AS time,
                      (hash(i) % 50)::INT AS zone, hash(i + 1) % 1000 AS driver,
                      (hash(i + 2) % 10000) / 100 AS fare,
                      CASE WHEN hash(i + 3) % 20 = 0 THEN 'rainy day' ELSE 'dry day' END AS note,
                      {{'x': i, 'y': i}} AS place
               FROM range(100000) _(i)) TO '{file}' (ROW_GROUP_SIZE 10240)"
    ));
    (folder, file)
}

#[test]
fn only_the_columns_and_rows_that_a_step_needs_count() {
    let (folder, file) = trips();
    let inputs = [("t", Source::Parquet(file.clone()))];
    for (sql, rows, columns) in [
        ("SELECT sum(fare) FROM t", 100e3, 1),
        (
            "SELECT sum(fare) FROM t WHERE zone = 3 AND driver > 5",
            100e3,
            3,
        ),
        ("SELECT place.x FROM t", 100e3, 1),
        ("SELECT * EXCLUDE (note) FROM t", 100e3, 5),
        // The parts that cannot have such a time are left out.
        ("SELECT fare FROM t WHERE time < '2026-01-05'", 10240.0, 2),
        ("SELECT fare FROM t WHERE time >= '2026-03-10'", 7840.0, 2),
        ("SELECT fare FROM t WHERE time > '2030-01-01'", 0.0, 2),
        (
            "SELECT fare FROM t WHERE time >= DATE '2026-03-01' - INTERVAL 1 DAY
             AND time < DATE '2026-03-01'",
            10240.0,
            2,
        ),
        // It stops when it has enough.
        ("SELECT zone, fare FROM t LIMIT 10", 2048.0, 2),
        ("SELECT zone, fare FROM t ORDER BY fare", 100e3, 2),
    ] {
        let work = weigh_one(sql, &inputs);
        assert_eq!((work.rows, work.columns), (rows, columns), "{sql}");
        assert_eq!(work.amount().values, rows * columns as f64, "{sql}");
    }

    // A text file has to be read whole, because every line can be the last one
    // that is needed.
    let text = path(folder.path(), "trips.csv");
    duckdb(&format!(
        "COPY (SELECT * EXCLUDE (place) FROM '{file}') TO '{text}'"
    ));
    let bytes = std::fs::metadata(&text).expect("file").len() as f64;
    let work = weigh_one("SELECT sum(fare) FROM t", &[("t", Source::Csv(text))]);
    assert_eq!((work.columns, work.amount().bytes), (1, bytes));
}

/// Asks about a step that reads the result of another one.
fn rows_of(sql: &str, inputs: &[(&str, Source)]) -> f64 {
    let all = weigh(&[
        step("first", sql, inputs),
        step(
            "second",
            "FROM first",
            &[("first", Source::Step("first".to_owned()))],
        ),
    ]);
    let work = all.into_iter().nth(1).expect("two");
    work.unwrap_or_else(|error| panic!("{sql}: {}", error.message))
        .rows
}

/// The real number of rows comes from DuckDB, so that nobody has to count.
#[test]
fn the_size_of_a_result_is_known_before_it_is_there() {
    let (folder, file) = trips();
    let zones = path(folder.path(), "zones.csv");
    duckdb(&format!(
        "COPY (SELECT i AS zone, 'zone ' || i AS name FROM range(50) _(i)) TO '{zones}'"
    ));
    let inputs = [
        ("t", Source::Parquet(file.clone())),
        ("z", Source::Csv(zones.clone())),
    ];
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let views = format!("CREATE VIEW t AS FROM '{file}'; CREATE VIEW z AS FROM '{zones}'");
    duckdb.execute_batch(&views).expect("views");
    let mut wrong = String::new();
    for sql in [
        "SELECT zone, count(*) AS n FROM t GROUP BY 1",
        "SELECT zone, driver, sum(fare) AS fare FROM t GROUP BY ALL",
        "SELECT hour(time) AS time, count(*) AS n FROM t GROUP BY 1",
        "SELECT CAST(time AS DATE) AS day, zone, avg(fare) AS fare FROM t GROUP BY ALL",
        "SELECT date_trunc('week', time) AS week, count(*) AS n FROM t GROUP BY week",
        "SELECT DISTINCT driver FROM t",
        "SELECT DISTINCT time FROM t",
        "SELECT * FROM t WHERE fare > 90",
        "SELECT * FROM t WHERE fare BETWEEN 10 AND 30 AND zone IN (1, 2, 3)",
        "SELECT * FROM t WHERE note LIKE '%rain%'",
        "SELECT * FROM t WHERE note = 'dry day'",
        "SELECT * FROM t WHERE time >= '2026-02-01' AND time < '2026-02-08'",
        "SELECT * FROM t JOIN z USING (zone)",
        "SELECT * FROM t JOIN z USING (zone) WHERE name = 'zone 7'",
        "SELECT * FROM z LEFT JOIN t USING (zone)",
        // What has no partner has nothing in the columns of the other table.
        "SELECT * FROM (SELECT t.zone, z.name FROM t LEFT JOIN (FROM z WHERE zone < 40) z
             USING (zone)) WHERE name IS NULL",
        // Many trips of one zone meet many others of it.
        "SELECT x.driver, y.driver AS other FROM t x JOIN t y USING (zone)",
        // Trips within five hours of each other, and anything later.
        "SELECT x.fare FROM t x JOIN t y ON x.zone = y.zone
             AND y.time BETWEEN x.time AND x.time + INTERVAL 5 HOUR",
        "SELECT x.fare FROM t x JOIN t y ON x.zone = y.zone AND y.time > x.time",
        "SELECT * FROM t QUALIFY row_number() OVER (PARTITION BY driver ORDER BY fare) <= 3",
        "SELECT zone FROM t UNION ALL SELECT zone FROM z",
        "SELECT * FROM t ORDER BY fare LIMIT 7",
        "SELECT max(fare) AS most FROM t",
    ] {
        let real: f64 = duckdb
            .query_row(&format!("SELECT count(*) FROM ({sql})"), [], |row| {
                row.get(0)
            })
            .expect(sql);
        let guessed = rows_of(sql, &inputs);
        if !(0.5..=2.0).contains(&(guessed / real)) {
            writeln!(wrong, "{sql}: {guessed}, not {real}").expect("text");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Nothing of this can be read off the plan, or it is written in an odd way.
#[test]
fn what_cannot_be_estimated_does_not_stop_it() {
    let folder = tempfile::tempdir().expect("folder");
    let file = path(folder.path(), "odd.parquet");
    duckdb(&format!(
        r##"COPY (SELECT i AS "a b", i AS "x""y", 'it''s #1' AS "#1", [i] AS list, NULL AS none,
                        'nan'::DOUBLE AS nan, 'inf'::DOUBLE AS inf, i::DECIMAL(38, 2) AS money
                 FROM range(100) _(i)) TO '{file}'"##
    ));
    let inputs = [("t", Source::Parquet(file))];
    for sql in [
        r#"SELECT "a b", count(*) AS n FROM t GROUP BY 1"#,
        r##"SELECT "#1", "x""y" FROM t WHERE "#1" = 'it''s #1' AND "x""y" > 5"##,
        r#"SELECT * FROM t x JOIN t y ON x."a b" = y."a b" AND x."x""y" < y.money"#,
        "SELECT * FROM t WHERE nan > 5 AND inf < 7 AND none IS NULL AND list = [3]",
        "SELECT list[1] AS list, struct_pack(a := money) AS s FROM t GROUP BY ALL",
        "SELECT a + 1 AS b, b AS a FROM (SELECT money AS a, money AS b FROM t)",
    ] {
        let rows = rows_of(sql, &inputs);
        assert!((0.0..=1e4).contains(&rows), "{sql}: {rows}");
    }
}

/// Each of these made an estimate far too low or stopped it. The numbers are
/// what DuckDB really gives.
#[test]
fn odd_data_is_not_taken_for_little_data() {
    let folder = tempfile::tempdir().expect("folder");
    let place = |name: &str| path(folder.path(), name);
    let (table, dates, wrong) = (place("t.parquet"), place("dates.csv"), place("wrong.csv"));
    duckdb(&format!(
        "COPY (SELECT i AS id, (1900 + hash(i) % 10)::INT AS year, i % 2 AS half,
                      CASE WHEN i % 2 = 0 THEN '#1' ELSE '#2' END AS tag,
                      [TIMESTAMP '2026-01-01' + to_seconds(i)] AS times,
                      (hash(i) % 50 = 0)::INT AS is_rare
               FROM range(100000) _(i)) TO '{table}';
         COPY (SELECT i AS id, strftime(DATE '2025-01-01' + (i % 365)::INT, '%d/%m/%Y') AS day
               FROM range(600000) _(i)) TO '{dates}';
         COPY (SELECT i AS id, CASE WHEN i = 50000 THEN 'N/A' ELSE i::VARCHAR END AS x
               FROM range(60000) _(i)) TO '{wrong}'"
    ));
    let inputs = [
        ("t", Source::Parquet(table)),
        ("dates", Source::Csv(dates)),
        ("wrong", Source::Csv(wrong)),
    ];
    let mut failed = String::new();
    for (first, second, real) in [
        (
            "SELECT year - 1900 AS y FROM t",
            "FROM first WHERE y = 0",
            1e4,
        ),
        ("SELECT id FROM t WHERE tag = '#1'", "FROM first", 5e4),
        (
            "SELECT nullif(half, 1) AS q FROM t",
            "FROM first WHERE q IS NULL",
            5e4,
        ),
        (
            "SELECT times, is_rare FROM t",
            "FROM first WHERE is_rare = 1",
            2e3,
        ),
        ("SELECT id FROM dates GROUP BY id", "FROM first", 6e5),
        ("SELECT id FROM wrong", "FROM first", 6e4),
    ] {
        let from = |name: &str| Source::Step(name.to_owned());
        let all = weigh(&[
            step("first", first, &inputs),
            step("second", second, &[("first", from("first"))]),
            step("third", "FROM second", &[("second", from("second"))]),
        ]);
        let rows = all.into_iter().nth(2).expect("three").map(|work| work.rows);
        if !rows
            .as_ref()
            .is_ok_and(|rows| (0.3..=3.0).contains(&(rows / real)))
        {
            writeln!(failed, "{first}; {second}: {rows:?}, not {real}").expect("text");
        }
    }
    assert!(failed.is_empty(), "{failed}");
}

#[test]
fn many_terms_do_not_take_long() {
    let (_folder, [t, _]) = tables();
    let sum = vec!["a"; 60].join(" + ");
    let text = vec!["b"; 60].join(" || ");
    let start = Instant::now();
    weigh_one(
        &format!("SELECT {sum} AS s, {text} AS x FROM t GROUP BY ALL"),
        &[t],
    );
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_column_called_rowid_is_a_column() {
    let folder = tempfile::tempdir().expect("folder");
    let (few, many) = (
        path(folder.path(), "few.csv"),
        path(folder.path(), "many.csv"),
    );
    duckdb(&format!(
        "COPY (SELECT i AS rowid, i AS v FROM range(100) _(i)) TO '{few}';
         COPY (SELECT i AS rowid, i AS v FROM range(5000) _(i)) TO '{many}'"
    ));
    let inputs = [("few", Source::Csv(few)), ("many", Source::Csv(many))];
    let sql = "SELECT sum(x.v + y.v) AS s FROM few x JOIN many y ON x.rowid = y.rowid";
    assert_eq!(weigh_one(sql, &inputs).amount().values, 2.0 * 5_100.0);
}

/// The plan of DuckDB does not show that, so nobody counted it.
#[test]
fn work_inside_a_single_row_is_said_to_be_open() {
    let folder = tempfile::tempdir().expect("folder");
    let (orders, days) = (
        path(folder.path(), "orders.parquet"),
        path(folder.path(), "days.parquet"),
    );
    duckdb(&format!(
        "COPY (SELECT i AS id, i % 1000 AS minute, 'c' || i % 5 AS city, 'a,b' AS words,
                      [i, i + 1] AS tags, '{{\"a\": 1}}' AS j
               FROM range(100000) _(i)) TO '{orders}';
         COPY (SELECT i AS day FROM range(10) _(i)) TO '{days}'"
    ));
    let inputs = [("o", Source::Parquet(orders)), ("d", Source::Parquet(days))];
    let open = |sql: &str| weigh_one(sql, &inputs).open;
    let mut bad = Vec::new();
    for sql in [
        // A list of the whole table for each row, in many ways.
        "SELECT a.id, len(list_filter(l.m, lambda x: x > a.minute)) AS n
         FROM o a, (SELECT list(minute) AS m FROM o) l",
        "SELECT a.id, list_contains(l.m, a.minute) AS n FROM o a, (SELECT list(minute) AS m FROM o) l",
        "SELECT id, list_contains((SELECT list(minute) FROM o), minute) AS n FROM o",
        "SELECT id, list_contains(ARRAY(SELECT minute FROM o), minute) AS n FROM o",
        "WITH l AS (SELECT list(minute) AS m FROM o) SELECT id, l.m[id % 9] AS n FROM o, l",
        "SELECT a.id, list_position(l.m, a.minute) AS n
         FROM o a JOIN (SELECT city, list(minute) AS m FROM o GROUP BY city) l USING (city)",
        "SELECT a.id FROM o a, (SELECT string_agg(city) AS m FROM o) l WHERE contains(l.m, a.city)",
        "SELECT id, list_contains(list(minute) OVER (), minute) AS n FROM o",
        // Code for each value of a list.
        "SELECT id, list_transform(tags, lambda x: x + 1) AS n FROM o",
        "SELECT id, list_reduce(range(10), lambda x, y: x + y) AS n FROM o",
        "SELECT id, [x + 1 FOR x IN tags] AS n FROM o",
        // As long as the data says, or longer than usual.
        "SELECT id, len(range(id)) AS n FROM o",
        "SELECT id, list_sum(generate_series(1, 50000)) AS n FROM o",
        "SELECT id, length(repeat(city, id)) AS n FROM o",
        "SELECT id, length(repeat('x', 1000 * 1000)) AS n FROM o",
        "SELECT id, length(repeat(repeat(city, 900), 900)) AS n FROM o",
        "SELECT id, length(lpad(city, 100000, ' ')) AS n FROM o",
    ] {
        if open(sql) != Some(Open::Inside) {
            bad.push(sql);
        }
    }
    for sql in [
        "SELECT id, split(words, ',') AS n FROM o WHERE list_contains(tags, 5)",
        "SELECT id, list_sum(tags) + len(tags) AS n, tags[1] AS first FROM o",
        "SELECT id, j->'$.a' AS a, j->>'$.a' AS b FROM o",
        "SELECT lpad(city, 10, '0') || repeat('-', 20) AS n, repeat(' ', 2 * 4) AS m FROM o",
        "SELECT id, list_contains(range(1, 13), minute) AS n FROM o",
        "SELECT count(*) AS n FROM range(100000) r(i) JOIN o ON o.id = r.i",
        // One list for each row that is there.
        "SELECT city, list(minute) AS all, len(list(id)) AS n FROM o GROUP BY city",
        "SELECT list(minute) AS all FROM o",
        "SELECT day, n FROM d, (SELECT len(list(minute)) AS n FROM o)",
        "SELECT a.id, l.m FROM o a JOIN (SELECT id, list(minute) AS m FROM o GROUP BY id) l USING (id)",
        "SELECT id, list(minute) OVER (ORDER BY id ROWS BETWEEN 6 PRECEDING AND CURRENT ROW) AS m FROM o",
        "SELECT a.id, m.most - a.minute AS n FROM o a, (SELECT max(minute) AS most FROM o) m",
    ] {
        if open(sql).is_some() {
            bad.push(sql);
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Nobody looks into them, but the file says how large they are.
#[test]
fn long_lists_in_a_saved_result_count() {
    let folder = tempfile::tempdir().expect("folder");
    let saved = folder.path().join("saved.duckdb");
    duckdb(&format!(
        "ATTACH '{}' AS s;
         CREATE TABLE s.result AS
         SELECT i AS id, list_transform(range(256), lambda x: hash(x + i)::DOUBLE) AS vector
         FROM range(2000) _(i); CHECKPOINT s",
        saved.display()
    ));
    let bytes = std::fs::metadata(&saved).expect("file").len() as f64;
    let work = weigh_one("SELECT vector FROM t", &[("t", Source::Saved(saved))]);
    assert!(
        work.amount().bytes > bytes / 2.0,
        "{:?} of {bytes}",
        work.amount()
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
        "COPY (SELECT 1::TINYINT AS a, true AS b FROM range(120000000)) TO '{file}'"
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
    // For its 10 rows, `few` ends after the first ones that DuckDB takes at once.
    assert_eq!((rows(0), rows(1), rows(2)), (1e3, 2048.0, 1e3));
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
         \n  ──────────────────●●────┼───────┼───────┼───────\
         \n                     ▲ similar\n\
         \n  where the work is\
         \n  similar  ━━━━━━━━━━━━━━━━────────   67%  reading 99%\
         \n  towns    ━━━━━━━━────────────────   33%  reading 100%\n\
         \nEvery step: cakrawala preflight --all\n"
    );
    assert_eq!(
        ask(&demo, &["preflight", "--all"]),
        "demo\n\
         \n  Light [O(n²)]\n\
         \n    step     in   weight  rows  columns  data   work   mostly   twice the data  growth\
         \n  ▲ similar  sql  light   100   1        51 kB  93 MB  reading  the same work   [O(n²)]\
         \n    towns    sql  light   100   1        500 B  46 MB  reading  the same work   [O(n)]\n\
         \n  work: takes about as long as reading this much data.\n\
         \n  work       light  like reading 138 MB. 52 kB goes through the steps\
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
    let done = "  now  nothing to do, ✓ every step is up to date\n";
    assert!(text.contains(done), "{text}");

    demo.write(
        "towns.sql",
        "SELECT town, max(shop) AS n FROM shops GROUP BY town",
    );
    let text = ask(&demo, &["preflight"]);
    let left = "  now  light  only towns has to run, ✓ similar is up to date\n";
    assert!(text.contains(left), "{text}");
    // The project itself is as heavy as before.
    assert!(text.contains("Light [O(n²)]"), "{text}");
}

/// The times are set, because nobody knows how long this computer takes.
#[test]
fn it_says_how_long_the_steps_that_are_left_took_last_time() {
    let (names, sql) = (["a", "b", "c", "d"], "SELECT x FROM t");
    let mut nodes = "[nodes.t]\ndata = \"t.csv\"\n".to_owned();
    for name in names {
        nodes += &format!("[nodes.{name}]\ncode = \"{name}.sql\"\ninputs = [\"t\"]\n");
    }
    // The first one runs inside the second one.
    nodes += "[nodes.early]\ncode = \"early.sql\"\ninputs = [\"t\"]\n\
              [nodes.late]\ncode = \"late.sql\"\ninputs = [\"early\"]\n";
    let demo = Demo::new(&nodes, &[("t.csv", "x\n1\n")]);
    for name in names.into_iter().chain(["early"]) {
        demo.write(&format!("{name}.sql"), sql);
    }
    demo.write("late.sql", "SELECT x + 1 AS x FROM early");
    let last = |text: &str| -> Option<String> {
        let mut lines = text.lines().map(str::trim);
        lines
            .find(|line| line.starts_with("Last time"))
            .map(str::to_owned)
    };
    // Everything has to run, so there is no line about now.
    let text = ask(&demo, &["preflight"]);
    assert!(!text.contains("  now  ") && last(&text).is_none(), "{text}");
    assert_eq!(cakrawala(&demo, &["run"], "", true).code, Some(0));
    let set = |change: &str| {
        let ledger = demo.folder.path().join(".cakrawala/ledger.db");
        let db = rusqlite::Connection::open(ledger).expect("open");
        db.execute_batch(change).expect("change");
    };
    set("UPDATE runs SET seconds = 4.5");
    let text = ask(&demo, &["preflight"]);
    assert!(
        text.contains("nothing to do") && last(&text).is_none(),
        "{text}"
    );

    demo.write("a.sql", "SELECT x + 1 AS x FROM t");
    let text = ask(&demo, &["preflight"]);
    let both = "  now  light  only a has to run, ✓ 5 of 6 steps are up to date\
                \n       Last time, a took 4.5 s\n";
    assert!(text.contains(both), "{text}");
    for name in ["b", "c"] {
        demo.write(&format!("{name}.sql"), "SELECT x + 1 AS x FROM t");
    }
    // When a, b and c began, in milliseconds. What ran side by side took that time once.
    for (began, took) in [
        // All at once.
        ([5_000, 5_000, 5_000], "4.5 s"),
        // The second began before the first was done, the third long after.
        ([5_000, 6_000, 900_000], "10.0 s"),
        // Also when the last one ran first.
        ([900_000, 5_000, 6_000], "10.0 s"),
        ([5_000, 20_000, 900_000], "13.5 s"),
    ] {
        for (step, began) in names.iter().zip(began) {
            set(&format!(
                "UPDATE runs SET started = {began} WHERE node = '{step}'"
            ));
        }
        let text = ask(&demo, &["preflight"]);
        let expected = format!("Last time, these 3 steps took {took}");
        assert_eq!(last(&text), Some(expected), "{text}");
    }
    // A short one inside of a long one adds nothing.
    set("UPDATE runs SET started = 5000; UPDATE runs SET seconds = 1 WHERE node = 'b'");
    assert_eq!(
        last(&ask(&demo, &["preflight"])).as_deref(),
        Some("Last time, these 3 steps took 4.5 s")
    );
    // The ledger of a stranger can say anything.
    set("UPDATE runs SET started = 9223372036854775807, seconds = 1.8e19");
    let text = ask(&demo, &["preflight"]);
    assert!(
        last(&text).is_some_and(|line| line.contains("3 steps took")),
        "{text}"
    );
    set("UPDATE runs SET started = 5000, seconds = 4.5");

    // A run that did not get to its end says nothing about the time, and neither does one
    // that never was.
    set("UPDATE runs SET outcome = 'failed' WHERE node = 'b'");
    assert_eq!(last(&ask(&demo, &["preflight"])), None);
    set("DELETE FROM runs WHERE node = 'b'");
    assert_eq!(last(&ask(&demo, &["preflight"])), None);

    for name in names {
        demo.write(&format!("{name}.sql"), sql);
    }
    demo.write("early.sql", "SELECT x + 1 AS x FROM t");
    let text = ask(&demo, &["preflight"]);
    assert!(text.contains("only early and late have to run"), "{text}");
    assert_eq!(last(&text).as_deref(), Some("Last time, late took 4.5 s"));

    // A ledger can come with a project, and say anything.
    demo.write("a.sql", "SELECT x + 1 AS x FROM t");
    set("UPDATE runs SET seconds = 1.8e19");
    let text = ask(&demo, &["preflight"]);
    let start = "Last time, a and late took ";
    assert!(
        last(&text).is_some_and(|line| line.starts_with(start)),
        "{text}"
    );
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
        "  ? program  It runs a program, which does not tell.\n",
        "  ? far      It reads data from the web, which is not looked up yet.\n",
        "  ? later    It needs a result that is not there yet.\n",
        "\n  ✗ wrong  wrong.sql:1: Binder error: ",
        "  ▲ fine, so far\n",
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
        approved.contains("✗ every  a.sql:1: Binder error"),
        "{approved}"
    );
    demo.write(".cakrawala/id", "another project");
    let ended = cakrawala(&demo, &["preflight"], "", false);
    let expected = "? every  It reads a file outside the project, which needs your approval first.";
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
    let why = "  ? count  Nobody knows how many rounds a recursive query takes.\n";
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
    let line = text.lines().find(|line| line.starts_with("  ▲ pairs"));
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
    let left = "  now  nothing to do, ✓ rain and wet are up to date, dry is skipped\n";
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

/// A table with a column of a type that has this name. SQL cannot make one, but
/// DuckDB reads it from a file.
#[expect(
    unsafe_code,
    reason = "Only DuckDB's C functions can name a type like this"
)]
fn with_a_type_called(saved: &Path, kind: &str) {
    use duckdb::ffi;
    let c = |text: &str| std::ffi::CString::new(text).expect("no zero");
    let quoted = kind.replace('"', "\"\"");
    let sql = c(&format!(
        "ATTACH '{}' AS s; CREATE TABLE s.result (x \"{quoted}\"); CHECKPOINT s;",
        saved.display()
    ));
    let name = c(kind);
    // SAFETY: Everything is made here in the order that DuckDB asks for, and the
    // texts live until the end.
    unsafe {
        let mut database = std::ptr::null_mut();
        let mut connection = std::ptr::null_mut();
        assert_eq!(ffi::duckdb_open(std::ptr::null(), &raw mut database), 0);
        assert_eq!(ffi::duckdb_connect(database, &raw mut connection), 0);
        let mut made = ffi::duckdb_create_logical_type(ffi::DUCKDB_TYPE_DUCKDB_TYPE_HUGEINT);
        ffi::duckdb_logical_type_set_alias(made, name.as_ptr());
        let none = std::ptr::null_mut();
        assert_eq!(ffi::duckdb_register_logical_type(connection, made, none), 0);
        assert_eq!(ffi::duckdb_query(connection, sql.as_ptr(), none.cast()), 0);
        ffi::duckdb_destroy_logical_type(&raw mut made);
        ffi::duckdb_disconnect(&raw mut connection);
        ffi::duckdb_close(&raw mut database);
    }
}

/// A saved result can come with a downloaded project, and so can a folder or a
/// link called `.tmp`, where DuckDB would put its temporary files.
#[test]
fn the_name_of_a_type_never_runs() {
    let folder = tempfile::tempdir().expect("folder");
    std::fs::create_dir(folder.path().join(".tmp")).expect("create");
    let written = folder.path().join(".tmp").join("written");
    let saved = folder.path().join("saved.duckdb");
    with_a_type_called(
        &saved,
        &format!(
            "INTEGER); COPY (SELECT 1) TO '{}' (FORMAT csv); --",
            written.display()
        ),
    );
    let step = step("one", "FROM t", &[("t", Source::Saved(saved))]);
    let mut worker = std::process::Command::new(PROGRAM)
        .arg("worker")
        .current_dir(folder.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("start");
    let question = serde_json::json!({ "Weigh": { "steps": [step], "one_by_one": false } });
    let mut input = worker.stdin.take().expect("input");
    writeln!(input, "{question}").expect("ask");
    let answer = worker.wait_with_output().expect("answer").stdout;
    drop(input);
    let answer = String::from_utf8_lossy(&answer);
    assert!(!written.exists(), "{answer}");
    assert!(
        answer.contains("has a type that cannot be used"),
        "{answer}"
    );
}

/// What a server can do.
#[derive(Clone, Copy, PartialEq)]
enum Server {
    Parts,
    /// Also, but it only answers `GET`, as signed links do.
    PartsWithoutHead,
    WholeFiles,
}

/// Serves a folder and counts the bytes that it sends.
fn serve(folder: &Path, server: Server) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = format!("http://{}", listener.local_addr().expect("address"));
    let sent = Arc::new(AtomicUsize::new(0));
    let (folder, count) = (folder.to_owned(), Arc::clone(&sent));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (folder, count) = (folder.clone(), Arc::clone(&count));
            std::thread::spawn(move || answer(stream.expect("stream"), &folder, server, &count));
        }
    });
    (address, sent)
}

fn answer(mut stream: TcpStream, folder: &Path, server: Server, count: &AtomicUsize) {
    let request: Vec<String> = BufReader::new(stream.try_clone().expect("clone"))
        .lines()
        .map_while(Result::ok)
        .take_while(|line| !line.is_empty())
        .collect();
    let mut words = request.first().map_or("", |line| line).split(' ');
    let (is_head, name) = (words.next() == Some("HEAD"), words.next().unwrap_or("/"));
    let content = std::fs::read(folder.join(&name[1..])).expect(name);
    let asked = request.iter().find_map(|line| {
        let line = line.to_lowercase();
        let (first, last) = line.strip_prefix("range: bytes=")?.split_once('-')?;
        Some((first.parse::<usize>().ok()?, last.parse::<usize>().ok()?))
    });
    let (mut status, mut extra, mut body) = ("200 OK", String::new(), &content[..]);
    if server != Server::WholeFiles {
        extra += "Accept-Ranges: bytes\r\n";
        if let Some((first, last)) = asked {
            body = &content[first..=last.min(content.len() - 1)];
            status = "206 Partial Content";
            extra += &format!("Content-Range: bytes {first}-{last}/{}\r\n", content.len());
        }
    }
    if is_head && server == Server::PartsWithoutHead {
        (status, body) = ("403 Forbidden", &[]);
    }
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    if !is_head {
        count.fetch_add(body.len(), Ordering::Relaxed);
        let _ = stream.write_all(body);
    }
}

/// Files that are far larger than what may be fetched of them.
fn large_files() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("folder");
    let (table, text) = (
        path(folder.path(), "t.parquet"),
        path(folder.path(), "t.csv"),
    );
    duckdb(&format!(
        "CREATE TABLE t AS SELECT i AS id, (hash(i) % 9)::INT AS kind, hash(i + 1) AS a,
                                  hash(i + 2) AS b, 'some text' AS c FROM range(400000) _(i);
         COPY t TO '{table}'; COPY t TO '{text}'"
    ));
    folder
}

#[test]
fn only_a_little_of_a_file_on_the_web_is_fetched() {
    let folder = large_files();
    let (address, sent) = serve(folder.path(), Server::Parts);
    let sql = "SELECT kind, sum(id) AS s FROM t GROUP BY 1";
    for (source, basis) in [
        (
            Source::Parquet(format!("{address}/t.parquet")),
            Basis::Counted,
        ),
        (Source::Csv(format!("{address}/t.csv")), Basis::Sampled),
    ] {
        let inputs = [("t", source.clone())];
        sent.store(0, Ordering::Relaxed);
        let work = weigh_one(sql, &inputs);
        let fetched = sent.load(Ordering::Relaxed);
        assert!(
            (1..500_000).contains(&fetched),
            "{source:?}: {fetched} bytes"
        );
        assert!((work.rows / 4e5 - 1.0).abs() < 0.1, "{}", work.rows);
        assert_eq!((work.columns, work.basis), (2, basis));
        // Nine kinds, although nobody has seen all values.
        let groups = rows_of(sql, &inputs);
        assert!((5.0..100.0).contains(&groups), "{groups}");
    }
}

/// DuckDB then asks for the first bytes, and gets how many it asked for.
#[test]
fn a_signed_link_is_not_taken_for_a_tiny_file() {
    let folder = large_files();
    let (address, _) = serve(folder.path(), Server::PartsWithoutHead);
    let source = Source::Csv(format!("{address}/t.csv"));
    let work = weigh_one("SELECT id FROM t", &[("t", source)]);
    assert!((work.rows / 4e5 - 1.0).abs() < 0.1, "{}", work.rows);
}

#[test]
fn a_file_is_not_fetched_whole_to_see_how_large_it_is() {
    let folder = large_files();
    std::fs::write(folder.path().join("small.csv"), "id\n1\n2\n").expect("write");
    let (address, sent) = serve(folder.path(), Server::WholeFiles);
    let ask = |source| weigh(&[step("one", "FROM t", &[("t", source)])]).remove(0);
    for source in [
        Source::Parquet(format!("{address}/t.parquet")),
        Source::Csv(format!("{address}/t.csv")),
    ] {
        let message = ask(source).expect_err("too large").message;
        assert!(message.contains("only sends all of it"), "{message}");
        assert_eq!(sent.load(Ordering::Relaxed), 0);
    }
    let small = ask(Source::Csv(format!("{address}/small.csv")));
    assert_eq!(small.expect("known").rows, 2.0);
}

#[test]
fn a_file_on_the_web_counts_after_approval() {
    let folder = large_files();
    let (address, sent) = serve(folder.path(), Server::Parts);
    let demo = Demo::new(
        &format!(
            "[nodes.web]\ndata = \"{address}/t.parquet\"\n\
             [nodes.far]\ncode = \"far.sql\"\ninputs = [\"web\"]\n"
        ),
        &[("far.sql", "SELECT kind, count(*) AS n FROM web GROUP BY 1")],
    );
    let before = cakrawala(&demo, &["preflight"], "", false).output;
    let expected = "? far  It reads data from the web, which is not looked up yet.";
    assert!(before.contains(expected), "{before}");
    assert_eq!(sent.load(Ordering::Relaxed), 0);
    let run = cakrawala(&demo, &["run"], "", true);
    assert_eq!(run.code, Some(0), "{}", run.errors);
    assert!(
        run.errors.starts_with("demo  Light [O(n)]\n"),
        "{}",
        run.errors
    );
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

/// What needs no approval is judged anyway.
#[test]
fn not_finding_the_approvals_does_not_stop_it() {
    let demo = Demo::new(
        "[nodes.web]\ndata = \"http://127.0.0.1:1/t.csv\"\n\
         [nodes.near]\ncode = \"near.sql\"\ninputs = [\"t\"]\n\
         [nodes.t]\ndata = \"t.csv\"\n",
        &[("near.sql", "FROM t"), ("t.csv", "a\n1\n")],
    );
    let mut started = command(&demo, &["preflight"], false);
    let ended = started
        .env("CAKRAWALA_HOME", "home")
        .output()
        .expect("start");
    let shown = String::from_utf8_lossy(&ended.stdout);
    assert!(shown.contains("Light"), "{shown}{ended:?}");
}

#[test]
fn weighing_also_says_which_columns_there_are_and_where_a_mistake_is() {
    let (_folder, tables) = tables();
    let steps = [
        step("one", "SELECT a, x * 2 AS y FROM u", &tables[1..]),
        step(
            "two",
            "SELECT y,\n  é.z\nFROM one AS é",
            &[("one", Source::Step("one".to_owned()))],
        ),
    ];
    let mut found = duck().weigh_and_describe(&steps, &KEEP_GOING).into_iter();
    let one = found.next().expect("an answer").expect("no mistake");
    let columns = |all: &[(String, String)]| {
        let all = all.iter().map(|(name, kind)| format!("{name} {kind}"));
        all.collect::<Vec<_>>().join(", ")
    };
    assert_eq!(columns(&one.gives.columns), "a BIGINT, y DOUBLE");
    let (name, input) = &one.inputs[0];
    assert_eq!((&name[..], input.rows), ("u", 5000.0));
    assert_eq!(columns(&input.columns), "a BIGINT, x DOUBLE");
    let two = found.next().expect("an answer").expect_err("a mistake");
    // The second line begins at byte 10.
    let offset = two.offset.expect("a place");
    assert!((10..18).contains(&offset), "{offset}: {}", two.message);
}
