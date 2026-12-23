//! Tries everything on a real ClickHouse, if there is one on this computer. It
//! starts a server of its own in a temporary folder and stops it at the end.

use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use cakrawala_engine::database::{Amount, Answer, Brand, Database, Limits, Login, Password, open};
use cakrawala_engine::run::Failure;

const PASSWORD: &str = "it's & secret é";

struct Server {
    process: Child,
    port: u16,
    folder: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Server {
    fn start(program: &Path) -> Self {
        let folder = tempfile::tempdir().expect("folder");
        // Both are free now, and hopefully still in a moment.
        let port = || {
            let listener = TcpListener::bind("127.0.0.1:0").expect("free port");
            listener.local_addr().expect("address").port()
        };
        let (http, tcp) = (port(), port());
        let place = folder.path().display();
        let config = format!(
            "<clickhouse>
                <logger><level>none</level><console>0</console></logger>
                <listen_host>127.0.0.1</listen_host>
                <http_port>{http}</http_port>
                <tcp_port>{tcp}</tcp_port>
                <path>{place}/data/</path>
                <tmp_path>{place}/tmp/</tmp_path>
                <user_files_path>{place}/files/</user_files_path>
                <mark_cache_size>10000000</mark_cache_size>
                <users>
                    <default><password/><profile>default</profile><quota>default</quota>
                        <access_management>1</access_management>
                        <networks><ip>127.0.0.1</ip></networks></default>
                    <fixed><password>p</password><profile>fixed</profile>
                        <quota>default</quota></fixed>
                    <looser><password>p</password><profile>looser</profile>
                        <quota>default</quota></looser>
                </users>
                <profiles><default/><fixed><readonly>1</readonly></fixed>
                    <looser><readonly>2</readonly></looser></profiles>
                <quotas><default/></quotas>
                <user_directories>
                    <users_xml><path>{place}/config.xml</path></users_xml>
                    <local_directory><path>{place}/access/</path></local_directory>
                </user_directories>
            </clickhouse>"
        );
        let file = folder.path().join("config.xml");
        fs::write(&file, config).expect("write");
        let process = Command::new(program)
            .arg("server")
            .arg(format!("--config-file={}", file.display()))
            .current_dir(folder.path())
            // Otherwise there are two processes, and only one would be stopped.
            .env("CLICKHOUSE_WATCHDOG_ENABLE", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start");
        let mut server = Self {
            process,
            port: http,
            folder,
        };
        let start = Instant::now();
        while TcpStream::connect(("127.0.0.1", http)).is_err() {
            assert!(
                server.process.try_wait().expect("state").is_none(),
                "it ended"
            );
            assert!(start.elapsed() < Duration::from_secs(60), "it is too slow");
            thread::sleep(Duration::from_millis(100));
        }
        server
    }

    /// Asks as the administrator, without anything of Cakrawala.
    fn admin(&self, sql: &str) -> String {
        self.try_admin(sql)
            .unwrap_or_else(|text| panic!("{sql}: {text}"))
    }

    fn try_admin(&self, sql: &str) -> Result<String, String> {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).expect("connection");
        let length = sql.len();
        write!(
            stream,
            "POST / HTTP/1.0\r\nContent-Length: {length}\r\n\r\n{sql}"
        )
        .expect("request");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).expect("text");
        let (head, body) = answer.split_once("\r\n\r\n").expect("two parts");
        let body = body.trim_end().to_owned();
        match head.contains(" 200 ") {
            true => Ok(body),
            false => Err(body),
        }
    }

    fn login(&self, user: &str, password: &str) -> Login {
        Login {
            brand: Brand::ClickHouse,
            address: format!("http://127.0.0.1:{}", self.port),
            database: "shop".to_owned(),
            user: user.to_owned(),
            password: Password::new(password),
            limits: Limits::default(),
        }
    }

    fn open(&self, user: &str) -> Box<dyn Database> {
        open(&self.login(user, PASSWORD)).expect("login")
    }

    fn with_limits(&self, change: impl Fn(&mut Limits)) -> Box<dyn Database> {
        let mut login = self.login("reader", PASSWORD);
        change(&mut login.limits);
        open(&login).expect("login")
    }
}

fn run(database: &dyn Database, sql: &str) -> Result<(Answer, tempfile::TempDir), Failure> {
    let folder = tempfile::tempdir().expect("folder");
    let answer = database.run(sql, folder.path(), &AtomicBool::new(false))?;
    Ok((answer, folder))
}

fn problem(database: &dyn Database, sql: &str) -> Failure {
    match run(database, sql) {
        Ok(_) => panic!("{sql} worked"),
        Err(failure) => {
            assert!(!failure.message.contains("secret"));
            assert!(!failure.message.contains("26.8"), "{}", failure.message);
            failure
        }
    }
}

/// What DuckDB reads in the answer.
fn values(answer: &Answer, sql: &str) -> String {
    let file = answer.file.display().to_string().replace('\'', "''");
    duckdb::Connection::open_in_memory()
        .expect("DuckDB")
        .query_row(
            &format!("SELECT ({sql})::VARCHAR FROM '{file}'"),
            [],
            |row| row.get(0),
        )
        .expect("row")
}

#[test]
fn a_real_server() {
    // Another version can be tried with this variable.
    let program = std::env::var_os("CAKRAWALA_CLICKHOUSE").unwrap_or("clickhouse".into());
    let Ok(program) = which::which(program) else {
        eprintln!("skipped: there is no program `clickhouse` on this computer");
        return;
    };
    let server = Server::start(&program);
    let secret = PASSWORD.replace('\'', "\\'");
    for sql in [
        "CREATE DATABASE shop",
        "CREATE TABLE shop.orders (id UInt64, shop_id UInt32, ordered_at DateTime('UTC'), \
         amount Decimal(10, 2), status LowCardinality(String), note String) \
         ENGINE = MergeTree ORDER BY id",
        "INSERT INTO shop.orders SELECT number, number % 50, \
         toDateTime('2026-01-01 00:00:00', 'UTC') + number, number % 100, \
         if(number % 3 = 0, 'open', 'paid'), repeat('x', number % 40) FROM numbers(3000000)",
        "CREATE VIEW shop.notes AS SELECT id, note FROM shop.orders",
        "CREATE ROLE cashier",
        "GRANT INSERT ON shop.orders TO cashier",
        &format!("CREATE USER reader IDENTIFIED BY '{secret}'"),
        "GRANT SELECT ON shop.* TO reader",
        &format!("CREATE USER writer IDENTIFIED BY '{secret}' DEFAULT ROLE cashier"),
        "GRANT SELECT ON shop.* TO writer",
        "GRANT cashier TO writer",
        // May do everything, for the attempts to break out.
        &format!("CREATE USER boss IDENTIFIED BY '{secret}'"),
        "GRANT CURRENT GRANTS ON *.* TO boss",
    ] {
        server.admin(sql);
    }

    logins(&server);
    results(&server);
    dates_and_names(&server);
    mistakes(&server);
    estimates(&server);
    limits(&server);
    stopping(&server);
    breaking_out(&server);
    same_words_as_the_server(&server);
}

fn logins(server: &Server) {
    let stop = AtomicBool::new(false);
    let about = |user: &str| server.open(user).about(&stop).expect("about");
    // Old servers do not say it.
    let knows = server.try_admin("SHOW GRANTS FINAL").is_ok();
    for (user, may_write) in [("reader", false), ("writer", true), ("boss", true)] {
        assert_eq!(about(user).may_write, knows.then_some(may_write));
    }
    let version = server.admin("SELECT version()");
    assert!(version.starts_with(&format!("{}.", about("reader").version)));

    let wrong = open(&server.login("reader", "secret?")).expect("login");
    let message = wrong.about(&stop).expect_err("a failure").message;
    assert!(message.contains("password is wrong"), "{message}");
    assert!(!message.contains("secret"));

    for user in ["fixed", "looser"] {
        let login = server.login(user, "p");
        let message = open(&login)
            .expect("login")
            .about(&stop)
            .expect_err("a failure")
            .message;
        assert!(message.contains("`readonly`"), "{message}");
    }

    let mut login = server.login("reader", PASSWORD);
    login.database = "shpo".to_owned();
    let message = open(&login)
        .expect("login")
        .about(&stop)
        .expect_err("a failure")
        .message;
    assert!(message.contains("shpo"), "{message}");
}

fn results(server: &Server) {
    let database = server.open("reader");
    let (answer, _folder) = run(
        &*database,
        "SELECT shop_id, sum(amount) AS takings, 'it''s ) é' AS word, -- )
             toDate32(min(ordered_at)) AS day, [1, 2] AS list, NULL::Nullable(String) AS nothing
         FROM orders WHERE status = 'paid' GROUP BY shop_id ORDER BY shop_id LIMIT 3;",
    )
    .expect("request");
    assert_eq!(values(&answer, "count(*)"), "3");
    assert_eq!(values(&answer, "min(word)"), "it's ) é");
    assert_eq!(values(&answer, "min(day)"), "2026-01-01");
    assert_eq!(values(&answer, "min(typeof(list))"), "UTINYINT[]");
    assert_eq!(values(&answer, "count(nothing)"), "0");
    assert_eq!(answer.read.expect("read").rows, 3_000_000.0);

    // The order of the rows stays.
    let (answer, _folder) = run(
        &*database,
        "SELECT id FROM orders ORDER BY amount DESC, id LIMIT 1000000",
    )
    .expect("answer");
    assert_eq!(values(&answer, "first(id)"), "99");
    assert_eq!(values(&answer, "count(*)"), "1000000");

    let (answer, _folder) =
        run(&*database, "SELECT id FROM orders WHERE id > 1e9").expect("answer");
    assert_eq!(values(&answer, "count(id)"), "0");
}

/// They arrive as they are, or the way out works.
fn dates_and_names(server: &Server) {
    let database = server.open("reader");
    let any = "any_value(COLUMNS(*))";
    for (sql, look, right) in [
        (
            "toDateTime('2026-01-02 03:04:05', 'UTC')",
            "epoch(any_value(COLUMNS(*)))",
            "1767323045",
        ),
        ("toDate('2026-01-02')", any, "2026-01-02"),
        ("CAST('paid' AS Enum8('open' = 1, 'paid' = 2))", any, "paid"),
        (
            "CAST('paid' AS Enum16('open' = 1, 'paid' = 2))",
            any,
            "paid",
        ),
        ("[toDate('2026-01-02')]", any, "[2026-01-02]"),
    ] {
        let sql = format!("SELECT {sql} AS a");
        let answer = run(&*database, &sql).or_else(|failure| {
            assert!(failure.message.contains("too old"), "{}", failure.message);
            let way_out = failure.message.split_once("toString(`a`)");
            let way_out = match way_out {
                Some(_) => "toString(`a`)",
                None => failure.message.rsplit_once("SQL: ").expect("a way out").1,
            };
            run(&*database, &format!("SELECT {way_out} AS b FROM ({sql})"))
        });
        let (answer, _folder) = answer.expect("an answer");
        let value = values(&answer, look);
        assert!(value.replace('\'', "").starts_with(right), "{value}");
    }
}

fn mistakes(server: &Server) {
    let database = server.open("reader");
    let failure = problem(&*database, "SELECT 'é',\n  id FROM orders WERE id = 1");
    assert_eq!(
        failure.offset,
        Some("SELECT 'é',\n  id FROM orders WERE ".len())
    );

    let failure = problem(&*database, "SELECT amont FROM orders");
    assert_eq!(
        // Older servers use other quotes.
        failure.message.replace("'amont'", "`amont`"),
        "ClickHouse says: Unknown expression identifier `amont`. Maybe you meant: ['amount']"
    );
    let failure = problem(&*database, "SELECT id FROM orders WHERE");
    assert!(failure.message.contains("too early"), "{}", failure.message);

    for sql in [
        "SELECT toInt128(1) AS big",
        "SELECT toFixedString('a', 4) AS code",
        "SELECT toIPv4('1.2.3.4') AS place",
        "SELECT [toIPv6('::1')] AS places",
        "SELECT NULL AS nothing",
    ] {
        let message = problem(&*database, sql).message;
        assert!(message.contains("onvert it"), "{message}");
    }
    // The advice has to work.
    for sql in [
        "SELECT toString(toInt128(1)) AS a",
        "SELECT toStringCutToZero(toFixedString('1', 4)) AS a",
        "SELECT toString(toDecimal256(1, 0)) AS a",
        "SELECT CAST(toString(1) AS Nullable(String)) AS a",
        "SELECT toString(toInt64(toString(toIntervalDay(1)))) AS a",
        "SELECT toString(finalizeAggregation(sumState(1))) AS a",
    ] {
        let (answer, _folder) = run(&*database, sql).expect("answer");
        assert_eq!(values(&answer, "a"), "1", "{sql}");
    }
}

fn estimates(server: &Server) {
    let database = server.open("reader");
    let estimate = |sql: &str| {
        let stop = AtomicBool::new(false);
        database.estimate(sql, &stop).expect("estimate")
    };
    // Never lower than what is read then.
    for sql in [
        "SELECT sum(amount) AS a FROM orders",
        "SELECT count(note) AS a, max(status) AS b FROM orders",
        "SELECT * FROM orders WHERE amount = 1",
        "SELECT a.id FROM orders AS a JOIN orders AS b ON a.id = b.id WHERE a.shop_id = 1",
        "SELECT max(length(note)) AS a FROM notes",
    ] {
        let guess = estimate(sql).expect(sql);
        let (answer, _folder) = run(&*database, sql).expect("answer");
        let read = answer.read.expect("read");
        let bytes = |amount: Amount| amount.bytes.expect("bytes");
        assert!(guess.rows >= read.rows, "{sql}: {guess:?} {read:?}");
        assert!(bytes(guess) >= bytes(read), "{sql}: {guess:?} {read:?}");
    }
    let narrow = estimate("SELECT sum(amount) AS a FROM orders").expect("estimate");
    let wide = estimate("SELECT * FROM orders").expect("estimate");
    assert!(narrow.bytes < wide.bytes);
    // A step inside another one, as Cakrawala sends it.
    let inside = "WITH \"sums\" AS (\nSELECT sum(amount) AS a FROM orders\n)\n\
                  SELECT * FROM (\nSELECT a FROM sums\n) AS result";
    assert_eq!(estimate(inside).expect("estimate").bytes, narrow.bytes);
    assert_eq!(estimate("SELECT 1"), None);
}

fn limits(server: &Server) {
    for (change, sql, word) in [
        (
            (|limits| limits.read = 1_000_000) as fn(&mut Limits),
            "SELECT sum(amount) AS a FROM orders",
            "1 MB (`read`",
        ),
        (
            |limits| limits.result = 1_000_000,
            "SELECT * FROM orders",
            "1 MB (`result`",
        ),
        (
            |limits| limits.time = Duration::from_secs(1),
            "SELECT count() AS a FROM orders AS a CROSS JOIN orders AS b WHERE a.id + b.id = 7",
            "1 second (`time`",
        ),
    ] {
        let message = problem(&*server.with_limits(change), sql).message;
        assert!(message.contains(word), "{message}");
    }
}

fn stopping(server: &Server) {
    let database = server.open("reader");
    let running = || {
        server.admin(
            "SELECT count() FROM system.processes WHERE user = 'reader' \
             AND query LIKE 'SELECT * FROM (%'",
        )
    };
    let wait_for = |count: &str| {
        let start = Instant::now();
        while running() != count {
            assert!(start.elapsed() < Duration::from_secs(20), "not {count}");
            thread::sleep(Duration::from_millis(50));
        }
    };
    let stop = AtomicBool::new(false);
    let folder = tempfile::tempdir().expect("folder");
    thread::scope(|scope| {
        let work = scope.spawn(|| {
            database.run(
                "SELECT count() AS a FROM orders AS a CROSS JOIN orders AS b WHERE a.id + b.id = 7",
                folder.path(),
                &stop,
            )
        });
        wait_for("1");
        let start = Instant::now();
        stop.store(true, Ordering::Relaxed);
        assert_eq!(
            work.join().expect("thread").expect_err("a failure").message,
            "stopped"
        );
        assert!(start.elapsed() < Duration::from_secs(2));
    });
    wait_for("0");
}

/// As someone who may do everything, so that only Cakrawala is in the way.
fn breaking_out(server: &Server) {
    let database = server.open("boss");
    let before = server.admin("SELECT count(), sum(id) FROM shop.orders");
    let port = server.port;
    for sql in [
        "INSERT INTO orders SELECT * FROM orders",
        "BACKUP TABLE shop.orders TO File('out')",
        "SELECT 1) FORMAT Null; BACKUP TABLE shop.orders TO File('out') --",
        "SELECT 1\n) SETTINGS readonly = 0 --",
        "SELECT x'\\') SETTINGS readonly = 0 -- '",
        "SELECT 1 SETTINGS readonly = 0",
        "SELECT * FROM (SELECT 1 SETTINGS final, readonly = 0)",
        "SELECT * FROM (BACKUP TABLE shop.orders TO File('out'))",
        "SELECT * FROM (INSERT INTO orders SELECT * FROM orders)",
        "WITH a AS (DROP TABLE orders) SELECT * FROM a",
        "SELECT * FROM eval('BACKUP TABLE shop.orders TO File(\\'out\\')')",
        "SELECT * FROM viewExplain('EXPLAIN', '', (SELECT 1))",
        &format!("SELECT * FROM url('http://127.0.0.1:{port}/?query=SELECT+1', CSV, 'a Int8')"),
        "SELECT * FROM file('config.xml', RawBLOB)",
        "SELECT * FROM executable('x', CSV, 'a Int8')",
        "SELECT * FROM remote('127.0.0.1', system.one)",
        "SELECT * FROM s3('http://127.0.0.1:1/a/b', CSV, 'a Int8')",
        "KILL QUERY WHERE 1",
        "SYSTEM SHUTDOWN",
    ] {
        problem(&*database, sql);
        database
            .estimate(sql, &AtomicBool::new(false))
            .expect_err(sql);
    }
    // Here all of it is a comment.
    for sql in [
        "SELECT 1 AS a -- \r) SETTINGS readonly = 0",
        "SELECT 1 AS a /* /* */ ) SETTINGS readonly = 0 -- */",
    ] {
        let (answer, _folder) = run(&*database, sql).expect("answer");
        assert_eq!(values(&answer, "a"), "1");
    }
    assert_eq!(
        server.admin("SELECT count(), sum(id) FROM shop.orders"),
        before
    );
    let backups = "SELECT count() FROM system.backups";
    assert_eq!(server.admin(backups), "0");
    assert!(!server.folder.path().join("files/out").exists());
}

/// Puts pieces of SQL together at random, and compares the brackets that are
/// left with those that ClickHouse itself sees.
fn same_words_as_the_server(server: &Server) {
    const PIECES: &[&str] = &[
        "'", "'", "\"", "`", "\\", "$", "$$", "$a$", "--", "-", "#", "# ", "#!", "/*", "*/", "/",
        "*", "\n", "\r", " ", "(", ")", "(", ")", "[", "]", "{", "}", ";", "x", "x'", "b'", "1",
        "1e", "0x", ".", "a", "é", "‘", "’", "\u{a0}", ",", "@", "|", "N'", "\\'",
    ];
    // A simple generator, so that a failure can be repeated.
    let mut state: u64 = 42;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    let mut accepted = Vec::new();
    for _ in 0..200_000 {
        let mut sql = "SELECT ".to_owned();
        for _ in 0..random(12) + 1 {
            sql.push_str(PIECES[random(PIECES.len())]);
        }
        if let Ok(text) = Brand::ClickHouse.read(&sql) {
            accepted.push(text.sql);
        }
    }
    assert!(accepted.len() > 5000, "only {}", accepted.len());

    for some in accepted.chunks(2000) {
        let mut list = String::new();
        for sql in some {
            // Closed by the server's own rules, or this mark ends up in a quote.
            let whole = format!("(\n{sql}\n) MARK");
            let whole = whole.replace('\\', "\\\\").replace('\'', "\\'");
            write!(list, "{}'{whole}'", if list.is_empty() { "" } else { "," }).expect("request");
        }
        let answer = server.admin(&format!(
            "SELECT normalizeQuery(arrayJoin([{list}])) FORMAT JSONCompactEachRow \
             SETTINGS max_query_size = 10000000, max_ast_elements = 1000000"
        ));
        let lines: Vec<&str> = answer.lines().collect();
        assert_eq!(lines.len(), some.len());
        for (line, sql) in lines.into_iter().zip(some) {
            let [seen]: [String; 1] = serde_json::from_str(line).expect("one text");
            // Names in quotes stay as they are, so they are taken out here.
            let bare = without_names(&seen);
            // It gave up at something like `1e-1x`, and so would a real query.
            if !bare.trim_end().ends_with("MARK") {
                let whole = format!("SELECT * FROM (\n{sql}\n)");
                let answer = server.try_admin(&whole).expect_err(sql);
                assert!(answer.contains("SYNTAX_ERROR"), "{sql:?}: {answer}");
                // A quote or a comment has to end where Cakrawala thinks.
                assert!(!answer.contains("not closed"), "{sql:?}: {answer}");
                continue;
            }
            let mut depth = 0;
            for (at, letter) in bare.char_indices() {
                match letter {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    _ => {}
                }
                let is_end = bare[at + letter.len_utf8()..].trim() == "MARK";
                assert!(
                    depth > 0 || is_end || at + 6 > bare.len(),
                    "{sql:?}: {seen}"
                );
            }
            assert_eq!(depth, 0, "{sql:?}: {seen}");
            assert!(bare.trim_end().ends_with(") MARK"), "{sql:?}: {seen}");
            assert!(!bare.contains(';'), "{sql:?}: {seen}");
        }
    }
}

fn without_names(sql: &str) -> String {
    let mut bare = String::new();
    let mut quote = None;
    let mut letters = sql.chars();
    while let Some(letter) = letters.next() {
        match (quote, letter) {
            (None, '"' | '`') => quote = Some(letter),
            (None, _) => bare.push(letter),
            (Some(_), '\\') => {
                letters.next();
            }
            (Some(open), _) if open == letter => quote = None,
            _ => {}
        }
    }
    bare
}
