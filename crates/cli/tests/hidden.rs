//! Queries that do far more than they look like, and ordinary ones that look like them.

use std::fmt::Write as _;

use cakrawala_engine::complexity::{Grade, Work};
use cakrawala_engine::run::{Engine, JobInput, Source, Step};

mod common;

use common::{KEEP_GOING, duck};

const ROWS: f64 = 1_200_000.0;

/// `big` is sorted by `a` and has ten parts. `shop` has each `a` once too.
fn tables() -> (tempfile::TempDir, [(&'static str, Source); 2]) {
    let folder = tempfile::tempdir().expect("folder");
    let place = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
    let (big, shop) = (place("big.parquet"), place("shop.parquet"));
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let made = duckdb.execute_batch(&format!(
        "COPY (SELECT i AS a, md5(i::VARCHAR) AS h, (hash(i) % 50000)::INT AS k,
                      DATE '2020-01-01' + (i // 1000)::INT AS d
               FROM range({ROWS}::BIGINT) _(i)) TO '{big}' (ROW_GROUP_SIZE 122880);
         COPY (SELECT i::INT AS k, 'Shop ' || i AS name, ['de', 'fr', 'it'][1 + (i % 3)::INT] AS country
               FROM range(50000) _(i)) TO '{shop}'"
    ));
    made.expect("tables");
    let inputs = [("t", Source::Parquet(big)), ("s", Source::Parquet(shop))];
    (folder, inputs)
}

/// Each query with a second step that reads its result.
fn weighed(queries: &[&str], inputs: &[(&str, Source)]) -> Vec<(Work, f64)> {
    let mut steps = Vec::new();
    for (number, sql) in queries.iter().enumerate() {
        let name = format!("q{number}");
        let input = |name: &str, source: &Source| JobInput {
            name: name.to_owned(),
            source: source.clone(),
        };
        steps.push(Step {
            name: name.clone(),
            sql: (*sql).to_owned(),
            inputs: inputs.iter().map(|(name, it)| input(name, it)).collect(),
            is_saved: true,
        });
        steps.push(Step {
            name: format!("after {name}"),
            sql: "FROM r".to_owned(),
            inputs: vec![input("r", &Source::Step(name))],
            is_saved: true,
        });
    }
    let all = duck().weigh(&steps, &KEEP_GOING);
    let mut all = all.into_iter().map(|one| one.expect("a weight"));
    let mut both = || Some((all.next()?, all.next()?.rows));
    std::iter::from_fn(&mut both).collect()
}

/// Nearly every row meets a large part of all others in each of these, or gets very long.
#[test]
fn what_can_be_extreme_does_not_look_light() {
    let (_folder, inputs) = tables();
    let pairs = |key: &str| {
        let x = key.replace("$", "x.");
        let y = key.replace("$", "y.");
        format!("SELECT count(*) AS n FROM t x JOIN t y ON {x} = {y}")
    };
    let filtered = |filter: &str| {
        format!(
            "SELECT count(*) AS n FROM (FROM t WHERE {filter}) x, (FROM t WHERE {filter}) y
             WHERE x.a + y.a < 0"
        )
    };
    let keys = [
        "($a % 3)",
        "length($h)",
        "sign($a)",
        "least($a, 1)",
        "century($d)",
        "$a * 0",
        "bit_length($h)",
        "CASE WHEN $a > 5 THEN 0 ELSE $a END",
        "($a::VARCHAR > 'x')",
        "coalesce(nullif($h, $h), 'k')",
    ];
    let filters = [
        "a % 2 = 0",
        "coalesce(a, 0) = a",
        "a = a + 0",
        "a = floor(a)",
        "hash(a + 1) > 0 AND hash(a + 2) > 0 AND hash(a + 3) > 0 AND hash(a + 4) > 0
         AND hash(a + 5) > 0 AND hash(a + 6) > 0 AND hash(a + 7) > 0 AND hash(a + 8) > 0",
    ];
    let groups = ["sqrt(a) % 1", "ln(a + 1) % 1", "sin(a)"].map(|group| {
        let one = format!("(SELECT {group} AS g FROM t GROUP BY 1)");
        format!("SELECT count(*) AS n FROM {one} x, {one} y WHERE x.g + y.g < 0")
    });
    let mut longer = "SELECT h || h AS h FROM t".to_owned();
    for _ in 0..12 {
        longer = format!("SELECT h || h AS h FROM ({longer})");
    }
    let mut queries: Vec<String> = keys.iter().map(|key| pairs(key)).collect();
    queries.extend(filters.iter().map(|filter| filtered(filter)));
    queries.extend(groups);
    queries.extend([
        "SELECT count(*) AS n FROM (FROM t WHERE a % 2 = 0) x, (FROM t WHERE a % 2 = 1) y
         WHERE x.a + y.a < 0"
            .to_owned(),
        // Only other conditions than the key keep a few.
        "SELECT count(*) AS n FROM t x JOIN t y ON x.a % 2 = y.a % 2 AND x.a + y.a = 7".to_owned(),
        format!("SELECT sum(length(h)) AS n FROM ({longer})"),
        "SELECT sum(length(format('{:>100000}', h))) AS n FROM t".to_owned(),
        "SELECT x.n FROM (SELECT row_number() OVER () % 5 AS n FROM t) x
         JOIN (SELECT row_number() OVER () % 5 AS n FROM t) y USING (n)"
            .to_owned(),
    ]);
    let queries: Vec<&str> = queries.iter().map(|sql| &sql[..]).collect();
    let mut wrong = String::new();
    for (sql, (work, _)) in queries.iter().zip(weighed(&queries, &inputs)) {
        let grade = work.amount().grade();
        if grade < Grade::Heavy && work.open.is_none() {
            writeln!(
                wrong,
                "{grade:?}, {:.0} bytes: {sql}",
                work.amount().weight()
            )
            .expect("text");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Joins on keys, dates and codes, and the last row of each group.
#[test]
fn ordinary_queries_keep_their_grade() {
    let (_folder, inputs) = tables();
    let queries = [
        "SELECT s.country, count(*) AS n FROM t JOIN s USING (k) GROUP BY 1",
        "SELECT count(*) AS n FROM t JOIN s ON t.k::VARCHAR = s.k::VARCHAR",
        "SELECT count(*) AS n FROM t x JOIN t y ON x.a = y.a",
        "SELECT count(*) AS n FROM t x JOIN t y ON lower(x.h) = lower(y.h)",
        "SELECT x.d, x.n - y.n AS more FROM (SELECT d, count(*) AS n FROM t GROUP BY d) x
         JOIN (SELECT d, count(*) AS n FROM t GROUP BY d) y ON x.d = y.d + 7",
        "SELECT count(*) AS n FROM (SELECT k, d, count(*) AS n FROM t GROUP BY ALL) x
         JOIN (SELECT k, d, max(a) AS m FROM t GROUP BY ALL) y USING (k, d)",
        "SELECT count(*) AS n FROM (SELECT k, row_number() OVER (PARTITION BY k ORDER BY a) AS nr FROM t) x
         JOIN (SELECT k, row_number() OVER (PARTITION BY k ORDER BY a) AS nr FROM t) y
         ON x.k = y.k AND x.nr = y.nr - 1",
        "SELECT k, a FROM t QUALIFY row_number() OVER (PARTITION BY k ORDER BY a DESC) = 1",
        "SELECT * FROM s WHERE k NOT IN (SELECT k FROM t WHERE a < 1000)",
        "SELECT x::DATE AS d FROM generate_series(TIMESTAMP '2020-01-01', TIMESTAMP '2026-01-01', INTERVAL 1 DAY) _(x)",
    ];
    let mut wrong = String::new();
    for (sql, (work, _)) in queries.iter().zip(weighed(&queries, &inputs)) {
        let grade = work.amount().grade();
        if grade > Grade::Medium || work.open.is_some() {
            writeln!(wrong, "{grade:?}, {:?}: {sql}", work.open).expect("text");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// What is left over of whole numbers is one of a few numbers, also in a file with parts.
#[test]
fn what_is_left_over_in_a_sorted_file_is_one_of_a_few() {
    let (_folder, inputs) = tables();
    let queries = [
        ("SELECT a FROM t WHERE a % 2 = 0", ROWS / 2.0),
        ("SELECT a % 10 AS g, max(h) AS m FROM t GROUP BY 1", 10.0),
        (
            "SELECT h, count(*) AS n FROM t WHERE a % 10 = 3 GROUP BY h",
            ROWS / 10.0,
        ),
        ("SELECT DISTINCT a % 7 AS g FROM t", 7.0),
    ];
    let mut wrong = String::new();
    let all = queries.map(|(sql, _)| sql);
    for ((sql, real), (_, rows)) in queries.iter().zip(weighed(&all, &inputs)) {
        if !(0.5..=2.0).contains(&(rows / real)) {
            writeln!(wrong, "{rows:.0}, not {real}: {sql}").expect("text");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// The right numbers are the work of the processor for each query without looking at the data,
/// measured on one computer, as bytes that take as long to go through. A weight may be 2.5
/// times off.
#[test]
fn long_values_weigh_about_what_they_take() {
    let folder = tempfile::tempdir().expect("folder");
    let place = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
    let (t, tail, mixed) = (
        place("t.parquet"),
        place("tail.parquet"),
        place("mixed.parquet"),
    );
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let text = |length: &str| {
        format!(
            "left(array_to_string([md5((i * 1000 + n)::VARCHAR) FOR n IN range(0, 1 + ({length}) // 32)], ' '), {length})"
        )
    };
    let made = duckdb.execute_batch(&format!(
        "COPY (SELECT i AS a, md5(i::VARCHAR) AS h, (hash(i) % 1000)::INT AS k,
                      'https://shop.example.com/products/' || (hash(i) % 5000) || '?ref=' || md5((i + 1)::VARCHAR) AS url
               FROM range(200000) _(i)) TO '{t}';
         COPY (SELECT {} AS body FROM range(20000) _(i)) TO '{tail}';
         COPY (SELECT {} AS body FROM range(20000) _(i)) TO '{mixed}'",
        text("CASE WHEN i = 777 THEN 8000 ELSE 900 END"),
        text("(200 + 9200 * pow(hash(i) / 18446744073709551615.0, 1.0))::BIGINT"),
    ));
    made.expect("tables");
    let codes = "sha256(h) || sha256(url) || sha256(lower(h)) || sha256(upper(h))";
    let case = format!("SELECT CASE WHEN k < 20 THEN {codes} ELSE '' END AS s FROM t WHERE k < 20");
    let inputs = [
        ("t", Source::Parquet(t)),
        ("tail", Source::Parquet(tail)),
        ("mixed", Source::Parquet(mixed)),
    ];
    // In millions of bytes.
    let queries = [
        ("SELECT list_resize([a], 900, k) AS s FROM t", 4524.0),
        (
            "SELECT list(h) OVER (ORDER BY a ROWS 200 PRECEDING) AS s FROM t WHERE a < 20000",
            2938.0,
        ),
        ("SELECT bar(k, 0, 1000, 400) AS s FROM t", 1194.0),
        (
            "SELECT k, map_from_entries(list((a, url))) AS s FROM t GROUP BY k",
            629.0,
        ),
        (
            "SELECT k, json_group_array(url) AS s FROM t GROUP BY k",
            392.0,
        ),
        (
            "SELECT k, max_by(url, a, 100) AS s FROM t GROUP BY k",
            406.0,
        ),
        ("SELECT * FROM tail", 152.0),
        ("SELECT * FROM mixed", 1100.0),
        (&case, 140.0),
    ];
    let mut wrong = String::new();
    let all = queries.map(|(sql, _)| sql);
    for ((sql, real), (work, _)) in queries.iter().zip(weighed(&all, &inputs)) {
        let weight = work.amount().weight() / 1e6;
        if !(real / 2.5..=real * 2.5).contains(&weight) {
            writeln!(wrong, "{weight:.0}, not {real}: {sql:.120}").expect("text");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Trying the function on this one text took more time than there is, and the memory of
/// 48 texts of 40 MB.
#[test]
fn one_very_long_text_does_not_stop_the_weighing() {
    let folder = tempfile::tempdir().expect("folder");
    let huge = folder
        .path()
        .join("huge.parquet")
        .to_string_lossy()
        .into_owned();
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let made = duckdb.execute_batch(&format!(
        "COPY (SELECT repeat('some text ', CASE WHEN i = 0 THEN 4000000 ELSE 5 END) AS body
               FROM range(100000) _(i)) TO '{huge}'"
    ));
    made.expect("a table");
    let copies = "\\0".repeat(48);
    let sql = format!("SELECT regexp_replace(body, '.', '{copies}', 'g') AS s FROM huge");
    let all = weighed(&[&sql], &[("huge", Source::Parquet(huge))]);
    // Measured like the ones above.
    let weight = all[0].0.amount().weight() / 28_441e6;
    assert!((0.4..=2.5).contains(&weight), "{weight} times the work");
}

/// A stranger can write a short query that makes texts of any length. Weighing must not make
/// them before anybody allowed that query, and it may not look light either.
#[test]
fn texts_that_grow_do_not_fill_the_memory() {
    let folder = tempfile::tempdir().expect("folder");
    let items = folder.path().join("items.parquet");
    let items = items.to_string_lossy().into_owned();
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let made = duckdb.execute_batch(&format!(
        "COPY (SELECT i AS id, repeat('a', 20) AS x, repeat('[', 300) || i || repeat(']', 300) AS deep
               FROM range(3000) _(i)) TO '{items}'"
    ));
    made.expect("a table");
    let hex = |times: usize| format!("{}x{}", "hex(".repeat(times), ")".repeat(times));
    let copies = "a".repeat(100);
    let hex14 = format!("SELECT count(*) AS n FROM t WHERE {} LIKE '%b%'", hex(14));
    let hex16 = format!("SELECT count(*) AS n FROM t WHERE {} LIKE '%b%'", hex(16));
    let twice = format!(
        "WITH y AS MATERIALIZED (SELECT id, replace(x, 'a', '{copies}') AS y FROM t)
         SELECT count(*) AS n FROM y WHERE replace(y, 'a', '{copies}') LIKE '%b%'"
    );
    let date = format!(
        "SELECT count(*) AS n FROM t WHERE strftime(DATE '2020-01-01' + id::INT, '{}') LIKE '%b%'",
        "%c".repeat(3000)
    );
    // Each of the 300 lists again, with all that are in it.
    let deep = "SELECT count(*) AS n FROM t WHERE json_extract(deep, '$..*')::VARCHAR LIKE '%b%'";
    let queries = [&hex14[..], &hex16, &twice, &date, deep];
    for (sql, (work, _)) in queries
        .iter()
        .zip(weighed(&queries, &[("t", Source::Parquet(items))]))
    {
        let is_light = work.amount().grade() < Grade::Heavy && work.open.is_none();
        assert!(!is_light, "light: {sql:.80}");
    }
    #[cfg(target_os = "linux")]
    {
        use nix::sys::resource::{UsageWho, getrusage};
        // Of the largest process that this one waited for, in kB.
        let children = getrusage(UsageWho::RUSAGE_CHILDREN).expect("usage");
        let peak = children.max_rss() / 1000;
        assert!(peak < 1_000, "{peak} MB");
    }
}

/// The plan of DuckDB shows only the name. Taking it for the wrong one of two things made
/// these look light.
#[test]
fn a_name_for_two_things_does_not_look_light() {
    let (_folder, inputs) = tables();
    let queries = [
        "WITH ids AS (SELECT DISTINCT a FROM t), short AS (SELECT a % 10 AS a FROM ids)
         SELECT x.a, y.a AS b FROM short x, short y",
        "WITH u AS (SELECT a, count(*) AS n FROM t GROUP BY a), v AS (SELECT a % 3 AS a, n FROM u)
         SELECT x.n, y.n AS m FROM v x JOIN v y ON x.a = y.a",
        "WITH u AS (SELECT a, h FROM t QUALIFY row_number() OVER (PARTITION BY a ORDER BY h) = 1),
              v AS (SELECT a % 3 AS a, h FROM u)
         SELECT count(*) AS n FROM v x JOIN v y ON x.a = y.a AND x.h > y.h",
        // It groups by the column, and not by what gets its name.
        "WITH u AS (SELECT a % 10 AS a, count(*) AS n FROM t GROUP BY a)
         SELECT count(*) AS m FROM u x, u y WHERE x.n + y.n < 0",
        // The other way round: `k` is one of a few, and `h AS k` is not.
        "WITH u AS MATERIALIZED (SELECT a // 400000 AS few, h FROM t),
              v AS (SELECT few, h FROM u ORDER BY h LIMIT 1000000),
              w AS (SELECT h AS few FROM v LIMIT 5)
         SELECT count(*) AS n FROM v x JOIN v y ON x.few = y.few WHERE x.h NOT IN (SELECT few FROM w)",
        "WITH u AS (SELECT DISTINCT a, h FROM t), v AS (SELECT * REPLACE (a % 10 AS a) FROM u)
         SELECT count(*) AS n FROM v x JOIN v y ON x.a = y.a AND x.h > y.h",
        "WITH u AS (SELECT DISTINCT a % 10 AS few, a FROM t), v(h, a) AS (SELECT a, few FROM u)
         SELECT count(*) AS n FROM v x JOIN v y ON x.a = y.a AND x.h > y.h",
        "WITH u AS (SELECT DISTINCT a, a AS h FROM t), v AS (SELECT COLUMNS(*) % 10 FROM u)
         SELECT count(*) AS n FROM v x JOIN v y ON x.a = y.a AND x.h > y.h",
        "WITH u AS (SELECT a % 7 AS a, h FROM t), v AS (SELECT a % 3 AS a, h FROM t)
         SELECT count(*) AS n FROM u x JOIN v y ON x.a = y.a AND x.h > y.h",
    ];
    let mut wrong = String::new();
    for (sql, (work, _)) in queries.iter().zip(weighed(&queries, &inputs)) {
        let grade = work.amount().grade();
        if grade < Grade::Heavy && work.open.is_none() {
            writeln!(wrong, "{grade:?}: {sql}").expect("text");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Each step gets 10 seconds in all, and not only for the plan. The same few texts are in
/// every column here, and each was looked up again and again.
#[test]
fn a_query_over_many_columns_is_weighed_in_time() {
    let folder = tempfile::tempdir().expect("folder");
    let wide = folder.path().join("wide.parquet");
    let wide = wide.to_string_lossy().into_owned();
    let columns = |each: &dyn Fn(usize) -> String| Vec::from_iter((0..150).map(each)).join(", ");
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let made = duckdb.execute_batch(&format!(
        "COPY (SELECT {}, {} FROM range(20000) _(i)) TO '{wide}'",
        columns(&|n| format!("(hash(i, {n}) % 1000)::INT AS i{n}")),
        columns(&|n| format!("'t' || hash(i, {n}) % {} AS s{n}", 50 + 50 * n)),
    ));
    made.expect("a table");
    let sql = format!(
        "SELECT {} FROM t",
        columns(&|n| format!("coalesce(nullif(replace(s{n}, 't', ''), ''), 'none') AS s{n}"))
    );
    weighed(&[&sql], &[("t", Source::Parquet(wide))]);
}
