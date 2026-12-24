//! Tests with a real server. They need a folder with the programs of
//! PostgreSQL, such as `initdb`:
//!
//! ```text
//! CAKRAWALA_POSTGRES=/usr/lib/postgresql/17/bin cargo nextest run postgres
//! ```
//!
//! Each test starts a server of its own, which nobody else can reach, and
//! throws it away.

use std::env;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Instant;

use tempfile::TempDir;
use tokio_postgres::NoTls;

use super::*;
use crate::database::{Brand, Limits, Password};

const PROGRAMS: &str = "CAKRAWALA_POSTGRES";

const PASSWORD: &str = "correct horse battery";

const IS_OLD: &str = "SELECT current_setting('server_version_num')::int < 150000";

/// Settings that write values in another way than we need.
const STRANGE: &str = "
listen_addresses = '127.0.0.1'
unix_socket_directories = ''
fsync = off
timezone = 'Asia/Jakarta'
datestyle = 'SQL, DMY'
intervalstyle = 'sql_standard'
bytea_output = 'escape'
extra_float_digits = -10
";

struct Cluster {
    programs: PathBuf,
    folder: TempDir,
    port: u16,
}

impl Cluster {
    /// `None` if there is no PostgreSQL to try.
    fn start(settings: &str) -> Option<Self> {
        let Some(programs) = env::var_os(PROGRAMS).map(PathBuf::from) else {
            println!("skipped: {PROGRAMS} does not name a folder with the programs of PostgreSQL");
            return None;
        };
        let folder = tempfile::tempdir().expect("a folder");
        let free = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = free.local_addr().expect("a port").port();
        drop(free);
        let cluster = Self {
            programs,
            folder,
            port,
        };
        let password = cluster.folder.path().join("password");
        fs::write(&password, PASSWORD).expect("a file");
        let mut initdb = cluster.program("initdb");
        initdb.args(["-U", "boss", "-A", "scram-sha-256", "-E", "UTF8"]);
        initdb.args(["--locale=C", "--pwfile"]).arg(&password);
        run(&mut initdb);
        let file = cluster.data().join("postgresql.conf");
        let usual = fs::read_to_string(&file).expect("a file");
        fs::write(&file, format!("{usual}{STRANGE}port = {port}\n{settings}")).expect("a file");
        let mut start = cluster.program("pg_ctl");
        let log = cluster.folder.path().join("log");
        run(start.args(["-w", "-l"]).arg(log).arg("start"));
        Some(cluster)
    }

    fn data(&self) -> PathBuf {
        self.folder.path().join("data")
    }

    fn program(&self, name: &str) -> Command {
        let mut command = Command::new(self.programs.join(name));
        command.arg("-D").arg(self.data());
        command.stdin(Stdio::null()).stdout(Stdio::null());
        command
    }

    /// Runs any SQL as the owner of the server and returns the first value.
    fn boss(&self, sql: &str) -> String {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        runtime.block_on(async {
            let mut config = tokio_postgres::Config::new();
            config.host("127.0.0.1").port(self.port).user("boss");
            config.password(PASSWORD).dbname("postgres");
            let (client, connection) = config.connect(NoTls).await.expect("a server");
            tokio::spawn(connection);
            let answer = client.simple_query(sql).await.expect("an answer");
            let first = answer.iter().find_map(|message| match message {
                tokio_postgres::SimpleQueryMessage::Row(row) => row.get(0),
                _ => None,
            });
            first.unwrap_or_default().to_owned()
        })
    }

    fn login(&self, user: &str) -> Login {
        Login {
            brand: Brand::Postgres,
            address: format!("127.0.0.1:{}", self.port),
            database: "postgres".to_owned(),
            user: user.to_owned(),
            password: Password::new(PASSWORD),
            limits: Limits::default(),
        }
    }

    fn open(&self, user: &str) -> Postgres {
        opened(&self.login(user))
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        let mut stop = self.program("pg_ctl");
        let _ = stop.args(["-m", "immediate", "-w", "stop"]).status();
    }
}

fn run(command: &mut Command) {
    assert!(
        command.status().expect("a program").success(),
        "{command:?}"
    );
}

fn opened(login: &Login) -> Postgres {
    Postgres {
        server: Server::new(login).expect("a good address"),
        most_bytes: login.limits.result,
        time: login.limits.time,
    }
}

fn go() -> AtomicBool {
    AtomicBool::new(false)
}

fn ask(postgres: &Postgres, sql: &str) -> Result<(TempDir, Answer), Failure> {
    let folder = tempfile::tempdir().expect("a folder");
    let answer = postgres.run(sql, folder.path(), &go());
    if answer.is_err() {
        let left = fs::read_dir(folder.path()).expect("a file").count();
        assert_eq!(left, 0, "a failed step leaves nothing behind");
    }
    Ok((folder, answer?))
}

fn refusal(postgres: &Postgres, sql: &str) -> Failure {
    match ask(postgres, sql) {
        Ok(_) => panic!("{sql} worked"),
        Err(failure) => failure,
    }
}

/// Puts the answer into DuckDB as the table `answer`, the way a run does.
fn in_duckdb(answer: &Answer) -> duckdb::Connection {
    let Form::Csv { columns, .. } = &answer.form else {
        panic!("{answer:?}");
    };
    let columns: Vec<_> = columns
        .iter()
        .map(|(name, kind)| format!("\"{}\": '{kind}'", name.replace('"', "\"\"")))
        .collect();
    let duckdb = duckdb::Connection::open_in_memory().expect("DuckDB");
    let sql = format!(
        "SET TimeZone = 'UTC';
         CREATE TABLE answer AS FROM read_csv('{}', auto_detect = false, header = false,
             delim = ',', quote = '\"', escape = '\"', nullstr = '', allow_quoted_nulls = false,
             new_line = '\\n', parallel = false, max_line_size = 100000000, columns = {{{}}})",
        answer.file.display(),
        columns.join(", ")
    );
    duckdb.execute_batch(&sql).expect("DuckDB");
    duckdb
}

fn one(duckdb: &duckdb::Connection, sql: &str) -> String {
    let value = duckdb.query_row(sql, [], |row| row.get::<_, Option<String>>(0));
    value
        .expect("an answer")
        .unwrap_or_else(|| "NULL".to_owned())
}

#[test]
fn every_type_arrives_right_or_says_how_to_convert_it() {
    let Some(cluster) = Cluster::start("") else {
        return;
    };
    cluster.boss(
        "CREATE TYPE size AS ENUM ('small', 'very \"big\"');
         CREATE DOMAIN price AS numeric(8, 2) CHECK (VALUE >= 0);
         CREATE TYPE pair AS (a int, b int)",
    );
    let postgres = cluster.open("boss");
    // In PostgreSQL, the DuckDB type, and the same value in DuckDB.
    let same = [
        ("true", "BOOLEAN", "true"),
        ("(-32768)::int2", "SMALLINT", "-32768"),
        ("(-2147483648)::int", "INTEGER", "-2147483648"),
        ("9223372036854775807", "BIGINT", "9223372036854775807"),
        ("4294967295::oid", "UINTEGER", "4294967295"),
        ("0.1::float4", "FLOAT", "0.1::FLOAT"),
        (
            "0.1::float8 + 0.2::float8",
            "DOUBLE",
            "0.30000000000000004::DOUBLE",
        ),
        ("5e-324::float8", "DOUBLE", "5e-324::DOUBLE"),
        ("'NaN'::float8", "DOUBLE", "'NaN'::DOUBLE"),
        ("'-Infinity'::float8", "DOUBLE", "'-Infinity'::DOUBLE"),
        ("12.50::numeric(10, 2)", "DECIMAL(10,2)", "12.50"),
        (
            "12345678901234567890.123456789::numeric",
            "DECIMAL(38,9)",
            "12345678901234567890.123456789",
        ),
        ("3.5::price", "DECIMAL(8,2)", "3.50"),
        ("12345::numeric(3, -2)", "DECIMAL(38,0)", "12300"),
        // The server believes this size without looking.
        (
            "(SELECT p FROM unnest(ARRAY[ROW(1234.5678)]) AS t (p numeric(10, 2)))",
            "DECIMAL(38,4)",
            "1234.5678",
        ),
        ("''::text", "VARCHAR", "''"),
        (
            "E'a \"b\", ''c''\\r\\n\\\\N \\\\. é 猫 \\t'::text",
            "VARCHAR",
            "'a \"b\", ''c''' || chr(13) || chr(10) || '\\N \\. é 猫 ' || chr(9)",
        ),
        ("'NULL'::varchar(9)", "VARCHAR", "'NULL'"),
        ("'ab'::char(4)", "VARCHAR", "'ab  '"),
        ("'very \"big\"'::size", "VARCHAR", "'very \"big\"'"),
        ("'2026-12-24'::date", "DATE", "DATE '2026-12-24'"),
        ("'0044-03-15 BC'::date", "DATE", "DATE '0044-03-15 (BC)'"),
        ("'infinity'::date", "DATE", "'infinity'::DATE"),
        ("'5874897-12-31'::date", "DATE", "DATE '5874897-12-31'"),
        (
            "'2026-12-24 23:59:59.123456'::timestamp",
            "TIMESTAMP",
            "TIMESTAMP '2026-12-24 23:59:59.123456'",
        ),
        (
            "'0044-03-15 10:00 BC'::timestamp",
            "TIMESTAMP",
            "TIMESTAMP '0044-03-15 (BC) 10:00:00'",
        ),
        (
            "'-infinity'::timestamp",
            "TIMESTAMP",
            "'-infinity'::TIMESTAMP",
        ),
        (
            "'2026-12-24 01:00+07'::timestamptz",
            "TIMESTAMP WITH TIME ZONE",
            "TIMESTAMPTZ '2026-12-23 18:00:00+00'",
        ),
        (
            "'0044-03-15 10:00+00 BC'::timestamptz",
            "TIMESTAMP WITH TIME ZONE",
            "TIMESTAMPTZ '0044-03-15 (BC) 10:00:00+00'",
        ),
        // The day begins in UTC, whatever the server prefers.
        (
            "('2026-12-24 01:00+07'::timestamptz)::date",
            "DATE",
            "DATE '2026-12-23'",
        ),
        ("'24:00'::time", "TIME", "TIME '24:00:00'"),
        (
            "'12:00:00.5-03:30'::timetz",
            "TIME WITH TIME ZONE",
            "TIMETZ '12:00:00.5-03:30'",
        ),
        (
            "'-1 year 3 days -04:05:06.7'::interval",
            "INTERVAL",
            "INTERVAL '-1 year 3 days -04:05:06.7'",
        ),
        (
            "'-3 days 04:05'::interval",
            "INTERVAL",
            "INTERVAL '-3 days 04:05:00'",
        ),
        (
            "'\\xdeadbeef00'::bytea",
            "BLOB",
            "'\\xDE\\xAD\\xBE\\xEF\\x00'::BLOB",
        ),
        ("''::bytea", "BLOB", "''::BLOB"),
        (
            "'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'::uuid",
            "UUID",
            "UUID 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'",
        ),
        (
            "'{\"a\":  [1, null, \"x\\\"y\"]}'::json",
            "JSON",
            "'{\"a\":  [1, null, \"x\\\"y\"]}'::JSON",
        ),
        ("'null'::jsonb", "JSON", "'null'::JSON"),
        ("ARRAY[1, NULL, 3]", "INTEGER[]", "[1, NULL, 3]"),
        ("'{}'::int[]", "INTEGER[]", "[]::INTEGER[]"),
        ("'[0:1]={1,2}'::int[]", "INTEGER[]", "[1, 2]"),
        (
            "ARRAY['', 'NULL', NULL, 'q\"x', 'b\\c', ' s ', '[1]', '{a}', 'x,y', E'l\\n', '''']",
            "VARCHAR[]",
            "['', 'NULL', NULL, 'q\"x', 'b\\c', ' s ', '[1]', '{a}', 'x,y', 'l' || chr(10), '''']",
        ),
        ("ARRAY[true, false]", "BOOLEAN[]", "[true, false]"),
        ("ARRAY[1.5, 2.25]", "DECIMAL(38,2)[]", "[1.5, 2.25]"),
        ("ARRAY['\\xdead'::bytea]", "BLOB[]", "['\\xDE\\xAD'::BLOB]"),
        (
            "ARRAY['0044-03-15 BC'::date]",
            "DATE[]",
            "[DATE '0044-03-15 (BC)']",
        ),
        (
            "ARRAY['2026-12-24 01:00+07'::timestamptz, 'infinity']",
            "TIMESTAMP WITH TIME ZONE[]",
            "[TIMESTAMPTZ '2026-12-23 18:00:00+00', 'infinity'::TIMESTAMPTZ]",
        ),
        (
            "ARRAY['-1 mon +00:00:01'::interval]",
            "INTERVAL[]",
            "[INTERVAL '-1 month 00:00:01']",
        ),
        (
            "ARRAY['NaN'::float8, 0.1]",
            "DOUBLE[]",
            "['NaN'::DOUBLE, 0.1::DOUBLE]",
        ),
        (
            "ARRAY['a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'::uuid]",
            "UUID[]",
            "[UUID 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11']",
        ),
        (
            "ARRAY['very \"big\"'::size]",
            "VARCHAR[]",
            "['very \"big\"']",
        ),
    ];
    // Sizes below zero came with version 15.
    let is_old = cluster.boss(IS_OLD) == "t";
    let same = same
        .into_iter()
        .filter(|(sql, ..)| !is_old || !sql.contains(", -2)"));
    let same: Vec<_> = same.collect();
    let list: Vec<_> = same
        .iter()
        .enumerate()
        .map(|(index, (sql, _, _))| format!("{sql} AS c{index}"))
        .collect();
    // One column at a time would take a connection each.
    let nothing: Vec<_> = (0..same.len()).map(|_| "NULL").collect();
    let sql = format!(
        "SELECT {} UNION ALL SELECT {}",
        list.join(",\n"),
        nothing.join(", ")
    );
    // A value of a union loses the details of its type, so ask without it too.
    let (_folder, answer) =
        ask(&postgres, &format!("SELECT {}", list.join(",\n"))).expect("an answer");
    let duckdb = in_duckdb(&answer);
    for (index, (sql, kind, value)) in same.iter().enumerate() {
        let shown = one(
            &duckdb,
            &format!(
                "SELECT typeof(c{index}) || ' ' || (c{index} IS NOT DISTINCT FROM {value}) || ' ' || c{index}::VARCHAR FROM answer"
            ),
        );
        assert!(
            shown.starts_with(&format!("{kind} true ")),
            "{sql}: {shown}"
        );
    }
    let (_folder, answer) = ask(&postgres, &sql).expect("an answer");
    let duckdb = in_duckdb(&answer);
    for (index, (sql, _, _)) in same.iter().enumerate() {
        let there = format!("SELECT count(*) || ' ' || count(c{index}) FROM answer");
        assert_eq!(one(&duckdb, &there), "2 1", "{sql}");
    }

    for (sql, way) in [
        ("'10.0.0.1'::inet", "::text"),
        ("'1.50'::money", "::numeric"),
        ("'[1,2)'::int4range", "::text"),
        ("point(1, 2)", "::text"),
        ("B'101'", "::text"),
        ("'<a/>'::xml", "::text"),
        ("(1, 2)::pair", "::text"),
        ("'1 2'::int2vector", "::text"),
        ("'NaN'::numeric", "::float8"),
        ("'NaN'::numeric(10, 2)", "::float8"),
        ("10::numeric ^ 40 + 0.5", "::numeric(38, 6)"),
        ("ARRAY[[1, 2], [3, 4]]", "to_jsonb"),
        ("ARRAY['1'::jsonb, NULL]", "to_jsonb"),
        ("'294276-12-31'::timestamp", "::text"),
    ] {
        let failure = refusal(&postgres, &format!("SELECT {sql} AS strange"));
        let message = &failure.message;
        assert!(message.contains("`strange`"), "{sql}: {message}");
        assert!(message.contains(way), "{sql}: {message}");
    }
    let twice = refusal(&postgres, "SELECT 1 AS id, 2 AS id").message;
    assert!(twice.contains("two columns are called `id`"), "{twice}");
}

#[test]
fn rows_arrive_complete_and_in_order() {
    let Some(cluster) = Cluster::start("") else {
        return;
    };
    let postgres = cluster.open("boss");
    let (_folder, answer) = ask(
        &postgres,
        "SELECT n, 'line' || chr(10) || repeat('\"', (n % 5)::int) AS t, n / 4.0 AS q
         FROM generate_series(1, 200000) AS n ORDER BY n DESC; -- the end",
    )
    .expect("an answer");
    let duckdb = in_duckdb(&answer);
    let right = one(
        &duckdb,
        "SELECT (count(*) = 200000 AND sum(q) = 5000025000
             AND bool_and(t = 'line' || chr(10) || repeat('\"', n % 5))
             AND bool_and(n = 200000 - rowid))::VARCHAR
         FROM answer",
    );
    assert_eq!(right, "true");
    // One column can have empty lines, which are missing values.
    let (_folder, answer) = ask(
        &postgres,
        "SELECT NULLIF(n % 3, 0) AS a FROM generate_series(1, 9) AS n",
    )
    .expect("an answer");
    assert_eq!(
        one(
            &in_duckdb(&answer),
            "SELECT count(*) || ' ' || count(a) FROM answer"
        ),
        "9 6"
    );
    let (_folder, answer) = ask(&postgres, "SELECT NULL::text AS a").expect("an answer");
    assert_eq!(
        one(&in_duckdb(&answer), "SELECT count(*)::VARCHAR FROM answer"),
        "1"
    );
    // No rows still have columns.
    let (_folder, answer) =
        ask(&postgres, "SELECT 1.5 AS a, now() AS b WHERE false").expect("an answer");
    assert_eq!(
        one(&in_duckdb(&answer), "SELECT count(*)::VARCHAR FROM answer"),
        "0"
    );
    let (_folder, answer) = ask(&postgres, "SELECT repeat('é', 3000000) AS a").expect("an answer");
    assert_eq!(
        one(&in_duckdb(&answer), "SELECT length(a)::VARCHAR FROM answer"),
        "3000000"
    );
}

#[test]
fn nothing_can_be_changed() {
    let Some(cluster) = Cluster::start("") else {
        return;
    };
    cluster.boss(
        "CREATE TABLE t (a int);
         CREATE SEQUENCE s;
         CREATE FUNCTION write_nothing() RETURNS int LANGUAGE sql AS 'SELECT 1';
         CREATE FUNCTION write() RETURNS int LANGUAGE sql AS 'INSERT INTO t VALUES (1) RETURNING a';
         CREATE FUNCTION allow_and_write() RETURNS int LANGUAGE plpgsql AS $$
         BEGIN
             PERFORM set_config('transaction_read_only', 'off', true);
             INSERT INTO t VALUES (1);
             RETURN 1;
         END $$;
         CREATE FUNCTION commit_and_write() RETURNS int LANGUAGE plpgsql AS $$
         BEGIN
             COMMIT;
             INSERT INTO t VALUES (1);
             RETURN 1;
         END $$",
    );
    // This login could do anything.
    let postgres = cluster.open("boss");
    for sql in [
        "SELECT write()",
        "SELECT allow_and_write()",
        "SELECT commit_and_write()",
        "SELECT nextval('s')",
        "SELECT * FROM t FOR UPDATE",
        "SELECT 1 AS a INTO new",
        "WITH w AS (INSERT INTO t VALUES (1) RETURNING a) SELECT * FROM w",
        "WITH w AS (SELECT 1) INSERT INTO t SELECT * FROM w",
        "SELECT * FROM (INSERT INTO t VALUES (1) RETURNING a) AS x",
        "SELECT 1; INSERT INTO t VALUES (1)",
        "SELECT 1) AS a) TO PROGRAM 'touch /tmp/cakrawala' --",
    ] {
        refusal(&postgres, sql);
        let _ = postgres.estimate(sql, &go());
    }
    // These work in a read-only transaction, and stay after it.
    let missing = "a function that can do more";
    for (sql, name) in [
        ("SELECT 1, pg_reload_conf()", "pg_reload_conf"),
        (
            "SELECT pg_create_physical_replication_slot('s', true)::text",
            "pg_create_physical",
        ),
        (
            "SELECT t.pg_terminate_backend FROM generate_series(0, 0) AS t",
            "pg_terminate",
        ),
        ("SELECT (0).pg_terminate_backend", "pg_terminate"),
        (
            "SELECT pg_catalog.\"pg_stat_reset\" ()::text",
            "\"pg_stat_reset",
        ),
        (
            "SELECT * FROM ts_stat($$SELECT to_tsvector(pg_reload_conf()::text)$$)",
            "ts_stat",
        ),
        (
            "SELECT query_to_xml('SELECT 1', true, true, '')::text",
            "query_to_xml",
        ),
        ("SELECT lo_create(0)", "lo_create"),
    ] {
        for failure in [
            refusal(&postgres, sql),
            postgres.estimate(sql, &go()).expect_err(missing),
        ] {
            assert!(
                failure.message.contains("more than read"),
                "{sql}: {failure:?}"
            );
            let at = failure.offset.expect("a place");
            assert!(sql[at..].starts_with(name), "{sql}: {failure:?}");
        }
    }
    // These have the same mark but are fine.
    for sql in [
        "SELECT pg_relation_size('t'), random(), gen_random_uuid(), pg_sleep(0)::text",
        "SELECT * FROM t TABLESAMPLE system (10)",
        "SELECT write_nothing()",
    ] {
        ask(&postgres, sql).expect("an answer");
    }
    assert_eq!(cluster.boss("SELECT count(*) FROM t"), "0");
    assert_eq!(cluster.boss("SELECT is_called FROM s"), "f");
}

#[test]
fn stopping_also_stops_the_server() {
    let Some(cluster) = Cluster::start("") else {
        return;
    };
    cluster.boss(
        "CREATE FUNCTION no_limit() RETURNS text LANGUAGE plpgsql AS $$
         BEGIN
             PERFORM set_config('statement_timeout', '0', false);
             PERFORM pg_sleep(60);
             RETURN 'late';
         END $$",
    );
    let busy = || {
        let sql = "SELECT count(*) FROM pg_stat_activity
                   WHERE application_name = 'cakrawala' AND state = 'active'";
        // It takes a moment to end.
        std::thread::sleep(Duration::from_millis(300));
        cluster.boss(sql)
    };
    // One big `generate_series` would fill the disk first.
    let many = "generate_series(1, 1000000) AS b, generate_series(1, 1000000) AS c";
    let endless = &format!("SELECT count(*) AS n FROM {many}")[..];
    let rows = &format!("SELECT repeat('x', 1000) AS a FROM {many}")[..];
    let postgres = cluster.open("boss");
    for sql in [endless, rows, "SELECT no_limit() AS a"] {
        let stop = go();
        let folder = tempfile::tempdir().expect("a folder");
        std::thread::scope(|scope| {
            let work = scope.spawn(|| postgres.run(sql, folder.path(), &stop));
            std::thread::sleep(Duration::from_millis(700));
            assert!(!work.is_finished(), "{sql}");
            stop.store(true, Ordering::Relaxed);
            let begin = Instant::now();
            assert_eq!(
                work.join()
                    .expect("no panic")
                    .expect_err("a refusal")
                    .message,
                "stopped"
            );
            assert!(begin.elapsed() < Duration::from_secs(2), "{sql}");
        });
        assert_eq!(busy(), "0", "{sql}");
    }

    // Nobody stops the work of a program that was killed, so the server looks.
    let version = "SELECT current_setting('server_version_num')::int >= 140000
                   AND version() ~ 'linux'";
    if cluster.boss(version) == "t" {
        let sql = "SELECT current_setting('client_connection_check_interval') AS a";
        let (_folder, answer) = ask(&postgres, sql).expect("an answer");
        let text = fs::read_to_string(&answer.file).expect("a file");
        assert_eq!(text, "\"2s\"\n");
    }

    let mut login = cluster.login("boss");
    login.limits.time = Duration::from_millis(500);
    let hasty = opened(&login);
    for sql in [endless, "SELECT no_limit() AS a"] {
        let begin = Instant::now();
        let message = refusal(&hasty, sql).message;
        assert!(message.contains("longer than your limit"), "{message}");
        assert!(begin.elapsed() < Duration::from_secs(4), "{sql}");
        assert_eq!(busy(), "0", "{sql}");
    }

    let mut login = cluster.login("boss");
    login.limits.result = 1_000_000;
    let message = refusal(&opened(&login), rows).message;
    assert!(message.contains("larger than your limit"), "{message}");
    assert_eq!(busy(), "0");
}

#[test]
fn an_estimate_counts_what_is_read_and_runs_nothing() {
    let Some(cluster) = Cluster::start("autovacuum = off") else {
        return;
    };
    cluster.boss(
        "CREATE TABLE big (id int PRIMARY KEY, pad text);
         INSERT INTO big SELECT n, repeat('x', 100) FROM generate_series(1, 100000) AS n;
         CREATE TABLE parts (id int, pad text) PARTITION BY RANGE (id);
         CREATE TABLE parts_1 PARTITION OF parts FOR VALUES FROM (0) TO (50001);
         CREATE TABLE parts_2 PARTITION OF parts FOR VALUES FROM (50001) TO (100001);
         INSERT INTO parts SELECT * FROM big;
         ANALYZE big, parts;
         CREATE TABLE fresh AS SELECT * FROM big;
         CREATE TABLE ran (a int);
         CREATE FUNCTION fails() RETURNS int LANGUAGE plpgsql VOLATILE AS $$
         BEGIN RAISE EXCEPTION 'this ran'; END $$;
         -- Random, so that it cannot be made smaller.
         CREATE TABLE photos (id int, kind text, photo text);
         INSERT INTO photos SELECT n, 'cat',
             (SELECT string_agg(md5((i * n)::text), '') FROM generate_series(1, 200) AS i)
             FROM generate_series(1, 2000) AS n;
         CREATE TABLE kinds (kind int PRIMARY KEY, pad text);
         INSERT INTO kinds SELECT n, repeat('x', 100) FROM generate_series(0, 99) AS n;
         ANALYZE photos, kinds;
         CREATE USER sari PASSWORD 'correct horse battery';
         GRANT SELECT ON big, parts, fresh, photos, kinds TO sari",
    );
    let bytes: f64 = cluster
        .boss("SELECT pg_relation_size('big')")
        .parse()
        .expect("an answer");
    // A login that may only read can see all this too.
    let postgres = cluster.open("sari");
    let estimate = |sql: &str| {
        let amount = postgres.estimate(sql, &go()).expect("an estimate");
        amount.map(|amount| (amount.rows, amount.bytes.expect("an estimate")))
    };
    let near = |sql: &str, rows: f64, bytes: f64| {
        let (r, b) = estimate(sql).expect("an estimate");
        let close = |a: f64, b: f64| (a / b - 1.0).abs() < 0.15;
        assert!(
            close(r, rows) && close(b, bytes),
            "{sql}: {r} rows, {b} bytes"
        );
    };
    near("SELECT count(*) FROM big", 1e5, bytes);
    near("SELECT * FROM big WHERE pad = 'y'", 1e5, bytes);
    // Nobody has counted these rows yet, but the size is known.
    let (_, fresh) = estimate("SELECT * FROM fresh WHERE pad = 'y'").expect("an estimate");
    assert!((fresh / bytes - 1.0).abs() < 0.01, "{fresh}");
    near("SELECT sum(id) FROM parts", 1e5, bytes);
    near("SELECT * FROM parts WHERE id < 100", 5e4, bytes / 2.0);
    near(
        "SELECT * FROM big a JOIN big b USING (pad)",
        2e5,
        bytes * 2.0,
    );
    near("SELECT * FROM big LIMIT 1000", 1e3, bytes / 100.0);
    near("SELECT * FROM big ORDER BY pad LIMIT 10", 1e5, bytes);
    near(
        "WITH a AS (SELECT * FROM big) SELECT * FROM a, a AS b",
        1e5,
        bytes,
    );
    near(
        "SELECT * FROM big WHERE id BETWEEN 1 AND 1000",
        1e3,
        bytes / 100.0,
    );
    let (rows, _) = estimate("SELECT * FROM big WHERE id = 7").expect("an estimate");
    assert_eq!(rows, 1.0);
    // Rows count too if another condition throws them away.
    let some = "SELECT * FROM big WHERE id BETWEEN 1 AND 1000 AND pad = 'y'";
    near(some, 1e3, bytes / 100.0);
    near("SELECT * FROM big WHERE pad = 'y' ORDER BY id", 1e5, bytes);
    near("SELECT * FROM big LIMIT 10 OFFSET 50000", 5e4, bytes / 2.0);
    // The query inside runs for every row, although few come out.
    let inside = "SELECT * FROM big AS a
                  WHERE (SELECT max(b.pad) FROM big AS b WHERE b.id = a.id) = 'y'";
    near(inside, 2e5, bytes * 2.0);
    // The few rows of the other table are read once and remembered.
    let (rows, _) =
        estimate("SELECT * FROM big JOIN kinds ON kinds.kind = big.id % 100 WHERE big.pad <> 'y'")
            .expect("an estimate");
    assert!(rows < 1.1e5, "{rows}");
    // Long values are stored apart, and most questions do not read them.
    let (_, without) = estimate("SELECT count(*) FROM photos WHERE kind = 'cat'").expect("bytes");
    let (_, with) = estimate("SELECT photo FROM photos").expect("bytes");
    assert!(without < 1e6 && with > 1e7, "{without} {with}");
    assert_eq!(estimate("SELECT fails()"), None);
    near("SELECT fails() FROM big", 1e5, bytes);

    let wrong = postgres
        .estimate("  SELECT 'é', nothing FROM big", &go())
        .expect_err("a refusal");
    assert_eq!(wrong.offset, Some(15), "{wrong:?}");
}

#[test]
fn a_login_that_may_write_is_known() {
    let Some(cluster) = Cluster::start("") else {
        return;
    };
    let version = cluster.boss("SHOW server_version");
    let is_old = cluster.boss(IS_OLD) == "t";
    // Before version 15, everybody could make tables in `public`.
    cluster.boss(
        "CREATE SCHEMA shop; CREATE TABLE shop.orders (id int, note text);
         CREATE USER reader PASSWORD 'correct horse battery';
         GRANT USAGE ON SCHEMA shop TO reader; GRANT SELECT ON shop.orders TO reader;
         CREATE USER editor PASSWORD 'correct horse battery' IN ROLE reader;
         GRANT UPDATE (note) ON shop.orders TO editor;
         CREATE ROLE writers; GRANT USAGE, CREATE ON SCHEMA shop TO writers;
         CREATE USER member PASSWORD 'correct horse battery' NOINHERIT IN ROLE writers;
         CREATE USER copier PASSWORD 'correct horse battery' REPLICATION;
         CREATE USER runner PASSWORD 'correct horse battery' IN ROLE pg_execute_server_program;
         -- Without the schema, the table cannot be reached.
         CREATE USER outside PASSWORD 'correct horse battery';
         GRANT INSERT ON shop.orders TO outside",
    );
    let about = |user: &str| cluster.open(user).about(&go()).expect("an answer");
    assert_eq!(
        about("boss").version,
        version.split(' ').next().expect("a version")
    );
    if is_old {
        assert_eq!(about("reader").may_write, Some(true));
        cluster.boss("REVOKE CREATE ON SCHEMA public FROM public");
    }
    for (user, may_write) in [
        ("boss", true),
        ("reader", false),
        ("editor", true),
        ("member", true),
        ("copier", true),
        ("runner", true),
        ("outside", false),
    ] {
        assert_eq!(about(user).may_write, Some(may_write), "{user}");
    }
}

#[test]
fn a_mistake_has_its_place_and_no_password() {
    let Some(cluster) = Cluster::start("") else {
        return;
    };
    cluster.boss("CREATE TABLE orders (amount int)");
    let postgres = cluster.open("boss");
    for (sql, at) in [
        ("\n-- é\nSELECT amuont FROM orders", "amuont"),
        ("SELECT amount\nFROM ordrs;", "ordrs"),
        ("SELECT 'é' ;; , 1", ", 1"),
        ("SELECT 1 +", "SELECT"),
    ] {
        let failure = refusal(&postgres, sql);
        match failure.offset {
            Some(offset) => assert!(sql[offset..].starts_with(at), "{sql}: {failure:?}"),
            // The server noticed it at our own bracket.
            None => assert_eq!(sql, "SELECT 1 +"),
        }
    }
    let hint = refusal(&postgres, "SELECT amuont FROM orders").message;
    assert_eq!(
        hint,
        "column \"amuont\" does not exist. Perhaps you meant to reference the column \"orders.amount\"."
    );
    let late = refusal(
        &postgres,
        "SELECT 1 / amount FROM (SELECT 0 AS amount) AS a",
    )
    .message;
    assert_eq!(late, "division by zero");

    let mut login = cluster.login("boss");
    login.password = Password::new("wrong-secret");
    let failure = opened(&login).about(&go()).expect_err("a refusal");
    assert!(
        failure
            .message
            .contains("did not accept the password for `boss`")
    );
    login.password = Password::new("");
    let empty = opened(&login).about(&go()).expect_err("a refusal");
    assert!(empty.message.contains("wants a password"), "{empty:?}");
    login.password = Password::new(PASSWORD);
    login.database = "nothing".to_owned();
    let missing = opened(&login).about(&go()).expect_err("a refusal");
    assert!(
        missing.message.contains("\"nothing\" does not exist"),
        "{missing:?}"
    );
    login.address = "127.0.0.1:1".to_owned();
    let nobody = opened(&login).about(&go()).expect_err("a refusal");
    assert!(
        nobody
            .message
            .contains("cannot connect to PostgreSQL at 127.0.0.1:1")
    );
    for failure in [failure, empty, missing, nobody] {
        for secret in ["wrong-secret", PASSWORD] {
            assert!(!format!("{failure:?}").contains(secret));
        }
    }
}

/// A part that is used twice in one query is worked out once, so that both see
/// the same values.
#[test]
fn a_step_that_is_read_twice_gives_the_same() {
    let Some(cluster) = Cluster::start("") else {
        return;
    };
    let (_folder, answer) = ask(
        &cluster.open("boss"),
        "WITH \"a\" AS (SELECT random() AS x, clock_timestamp() AS t)
         SELECT one.x = two.x AND one.t = two.t AS same FROM a AS one, a AS two",
    )
    .expect("an answer");
    assert_eq!(
        one(&in_duckdb(&answer), "SELECT same::VARCHAR FROM answer"),
        "true"
    );
}

/// Linux only, because the others have no simple way to trust a certificate for
/// one program.
#[cfg(target_os = "linux")]
#[test]
fn another_computer_needs_a_certificate_that_is_right() {
    const TRUSTED: &str = "CAKRAWALA_TEST_PORT";
    // As if it was on another computer.
    let far = |login: &Login| {
        let mut postgres = opened(login);
        postgres.server.is_here = false;
        postgres
            .server
            .config
            .ssl_mode(tokio_postgres::config::SslMode::Require);
        postgres
    };
    let login = |address: String| Login {
        brand: Brand::Postgres,
        address,
        database: "postgres".to_owned(),
        user: "boss".to_owned(),
        password: Password::new(PASSWORD),
        limits: Limits::default(),
    };
    // The second time, with the certificate in the list of trusted ones.
    if let Ok(port) = env::var(TRUSTED) {
        let postgres = far(&login(format!("localhost:{port}")));
        let (_folder, answer) = ask(
            &postgres,
            "SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()",
        )
        .expect("an answer");
        assert_eq!(
            one(&in_duckdb(&answer), "SELECT ssl::VARCHAR FROM answer"),
            "true"
        );
        let stop = go();
        let folder = tempfile::tempdir().expect("a folder");
        std::thread::scope(|scope| {
            let sql = "SELECT pg_sleep(60)::text AS a";
            let work = scope.spawn(|| postgres.run(sql, folder.path(), &stop));
            std::thread::sleep(Duration::from_millis(500));
            stop.store(true, Ordering::Relaxed);
            assert_eq!(
                work.join()
                    .expect("no panic")
                    .expect_err("a refusal")
                    .message,
                "stopped"
            );
        });
        let other_name = far(&login(format!("127.0.0.1:{port}")));
        let message = other_name.about(&go()).expect_err("a refusal").message;
        assert!(message.contains("another name"), "{message}");
        return;
    }

    let files = tempfile::tempdir().expect("a folder");
    let make = Command::new("openssl")
        .current_dir(&files)
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
        ])
        .args([
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=DNS:localhost",
        ])
        .args(["-addext", "basicConstraints=critical,CA:FALSE"])
        .args(["-keyout", "key.pem", "-out", "cert.pem"])
        .stderr(Stdio::null())
        .status();
    if !make.is_ok_and(|status| status.success()) {
        println!("skipped: there is no `openssl` to make a certificate");
        return;
    }
    // The clock can go back a little, and then the certificate is not valid yet.
    std::thread::sleep(Duration::from_secs(3));
    let file = |name: &str| files.path().join(name).display().to_string();
    let settings = format!(
        "ssl = on\nssl_cert_file = '{}'\nssl_key_file = '{}'\n",
        file("cert.pem"),
        file("key.pem")
    );
    let Some(cluster) = Cluster::start(&settings) else {
        return;
    };
    // On this computer, any certificate is better than none.
    let near = opened(&login(format!("127.0.0.1:{}", cluster.port)));
    let ssl = "SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()";
    let (_folder, answer) = ask(&near, ssl).expect("an answer");
    let shown = one(&in_duckdb(&answer), "SELECT ssl::VARCHAR FROM answer");
    assert_eq!(shown, "true");

    let stranger = far(&login(format!("localhost:{}", cluster.port)));
    let message = stranger.about(&go()).expect_err("a refusal").message;
    assert!(message.contains("vouches"), "{message}");

    let name = std::thread::current().name().expect("a name").to_owned();
    let mut again = Command::new(env::current_exe().expect("a name"));
    again.args(["--exact", &name, "--nocapture"]);
    again.env("SSL_CERT_FILE", file("cert.pem"));
    run(again.env(TRUSTED, cluster.port.to_string()));
}
