//! ClickHouse as a small server inside the test, which writes down what it is
//! sent and answers what the test wants.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;

use super::*;
use crate::database::{Brand, Password};

const PASSWORD: &str = "s3cret & pass";
const PARQUET: &[u8] = b"PAR1 something PAR1";
/// What `DESCRIBE` says about one harmless column.
const COLUMNS: &str = "a\tUInt8\t\t\t\t\t\n";

/// What the server does with one request.
enum Do {
    Answer(String, Vec<u8>),
    /// Says nothing, and tells when the other side is gone.
    Wait,
    /// Sends without an end.
    Flood,
}

fn ok(body: impl AsRef<[u8]>) -> Do {
    let summary = r#"{"read_rows":"7","read_bytes":"70","written_rows":"0"}"#;
    answer(
        &format!("200 OK\r\nX-ClickHouse-Summary: {summary}"),
        body.as_ref(),
    )
}

fn error(code: u32, text: &str) -> Do {
    let status = format!("500 Internal Server Error\r\nX-ClickHouse-Exception-Code: {code}");
    answer(
        &status,
        format!("Code: {code}. DB::Exception: {text} (version 26.8.73.10 (official build))")
            .as_bytes(),
    )
}

fn answer(status: &str, body: &[u8]) -> Do {
    let length = body.len();
    Do::Answer(
        format!("{status}\r\nContent-Length: {length}"),
        body.to_vec(),
    )
}

struct Fake {
    address: String,
    requests: Receiver<String>,
    gone: Receiver<()>,
}

impl Fake {
    fn new(todo: Vec<Do>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("free port");
        let address = format!("http://{}", listener.local_addr().expect("address"));
        let (heard, requests) = channel();
        let (left, gone) = channel();
        thread::spawn(move || {
            for what in todo {
                let (mut stream, _) = listener.accept().expect("visitor");
                heard.send(request(&mut stream)).expect("test");
                match what {
                    Do::Answer(head, body) => {
                        let head = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
                        let _ = stream.write_all(head.as_bytes());
                        let _ = stream.write_all(&body);
                    }
                    Do::Wait => {
                        let _ = stream.read(&mut [0; 16]);
                        let _ = left.send(());
                    }
                    Do::Flood => {
                        let head = "HTTP/1.1 200 OK\r\nX-ClickHouse-Query-Id: 1\r\n\r\nPAR1";
                        let _ = stream.write_all(head.as_bytes());
                        while stream.write_all(&[0; 4096]).is_ok() {}
                        let _ = left.send(());
                    }
                }
            }
        });
        Self {
            address,
            requests,
            gone,
        }
    }

    fn login(&self) -> Login {
        Login {
            brand: Brand::ClickHouse,
            address: self.address.clone(),
            database: "my shop".to_owned(),
            user: "sari".to_owned(),
            password: Password::new(PASSWORD),
            limits: Limits {
                time: Duration::from_secs(60),
                read: 5_000_000,
                result: 2_000_000,
            },
        }
    }

    fn open(&self) -> Box<dyn Database> {
        open(&self.login()).expect("login")
    }

    fn requests(&self) -> Vec<String> {
        self.requests.try_iter().collect()
    }
}

/// Reads one whole request.
fn request(stream: &mut impl Read) -> String {
    let mut all = Vec::new();
    let mut piece = [0; 4096];
    loop {
        let length = stream.read(&mut piece).expect("read");
        all.extend(&piece[..length]);
        let text = String::from_utf8_lossy(&all).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let wanted = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(": ")?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.parse::<usize>().expect("number"))
                })
                .unwrap_or(0);
            if body.len() >= wanted {
                return text;
            }
        }
        assert!(length > 0, "the request ended early");
    }
}

fn run(database: &dyn Database, sql: &str) -> (Result<Answer, Failure>, tempfile::TempDir) {
    let folder = tempfile::tempdir().expect("folder");
    let result = database.run(sql, folder.path(), &AtomicBool::new(false));
    (result, folder)
}

fn is_empty(folder: &tempfile::TempDir) -> bool {
    fs::read_dir(folder).expect("folder").next().is_none()
}

fn check_secret(text: &str) {
    let coded = BASE64_STANDARD.encode(format!("sari:{PASSWORD}"));
    for secret in [PASSWORD, "s3cret", &coded] {
        assert!(!text.contains(secret), "{text}");
    }
}

#[test]
fn a_query_is_sent_with_everything_it_needs() {
    let fake = Fake::new(vec![ok(COLUMNS), ok(PARQUET)]);
    let folder = tempfile::tempdir().expect("folder");
    let answer = fake
        .open()
        .run(
            "SELECT a FROM t; -- )",
            folder.path(),
            &AtomicBool::new(false),
        )
        .expect("request");
    assert_eq!(fs::read(&answer.file).expect("read"), PARQUET);
    assert_eq!(answer.form, Form::Parquet);
    let read = Amount {
        rows: 7.0,
        bytes: Some(70.0),
    };
    assert_eq!(answer.read, Some(read));

    let requests = fake.requests();
    assert_eq!(requests.len(), 2);
    let mut ids: Vec<String> = Vec::new();
    for request in &requests {
        let (head, _) = request.split_once("\r\n\r\n").expect("two parts");
        let (first, headers) = head.split_once("\r\n").expect("two parts");
        check_secret(first);
        assert!(!first.contains("sari"));
        let coded = BASE64_STANDARD.encode(format!("sari:{PASSWORD}"));
        assert!(
            headers
                .to_lowercase()
                .contains(&format!("authorization: basic {}", coded.to_lowercase()))
        );
        let settings = first
            .strip_prefix("POST /?")
            .and_then(|rest| rest.strip_suffix(" HTTP/1.1"))
            .expect("settings");
        let settings: Vec<&str> = settings.split('&').collect();
        for wanted in [
            "readonly=1",
            "wait_end_of_query=1",
            "cancel_http_readonly_queries_on_client_close=1",
            "max_execution_time=60",
            "max_bytes_to_read=5000000",
            "max_result_bytes=2000000",
            "read_overflow_mode=throw",
            "result_overflow_mode=throw",
            "timeout_overflow_mode=throw",
            "group_by_overflow_mode=throw",
            "database=my%20shop",
        ] {
            assert!(settings.contains(&wanted), "{wanted} in {first}");
        }
        ids.extend(
            settings
                .iter()
                .find(|name| name.starts_with("query_id="))
                .map(|id| (*id).to_owned()),
        );
    }
    assert_ne!(ids[0], ids[1]);
    assert!(requests[0].ends_with("\r\n\r\nDESCRIBE TABLE (\nSELECT a FROM t\n)"));
    assert!(requests[1].ends_with("\r\n\r\nSELECT * FROM (\nSELECT a FROM t\n)"));
}

#[test]
fn sql_that_gets_out_is_never_sent() {
    let fake = Fake::new(Vec::new());
    let database = fake.open();
    let sql = "SELECT 1) UNION ALL (SELECT 2";
    assert_eq!(
        run(&*database, sql).0.expect_err("a failure").offset,
        Some(8)
    );
    let stop = AtomicBool::new(false);
    assert_eq!(
        database.estimate(sql, &stop).expect_err("a failure").offset,
        Some(8)
    );
    assert!(fake.requests().is_empty());
}

#[test]
fn a_redirect_is_not_followed() {
    let stranger = TcpListener::bind("127.0.0.1:0").expect("free port");
    stranger.set_nonblocking(true).expect("socket");
    let place = stranger.local_addr().expect("address");
    for status in ["301 Moved", "302 Found", "307 Temporary", "308 Permanent"] {
        let head = format!("{status}\r\nLocation: http://{place}/");
        let fake = Fake::new(vec![answer(&head, b"")]);
        let (result, _folder) = run(&*fake.open(), "SELECT 1");
        let message = result.expect_err("a failure").message;
        assert!(message.contains("another address"), "{message}");
        assert!(stranger.accept().is_err());
    }
}

#[test]
fn an_error_is_translated_and_has_a_place() {
    let text = "Syntax error: failed at position 27 (FRM) (line 2, col 10): FRM t. (SYNTAX_ERROR)";
    let fake = Fake::new(vec![error(62, text)]);
    let (result, folder) = run(&*fake.open(), "SELECT a FRM t");
    let failure = result.expect_err("a failure");
    assert_eq!(failure.offset, Some(9));
    assert_eq!(
        failure.message,
        "ClickHouse cannot read this SQL from `FRM` on"
    );
    assert!(is_empty(&folder));
}

#[test]
fn every_limit_is_named() {
    for (code, word) in [
        (159, "1 minute (`time`"),
        (307, "5 MB (`read`"),
        (396, "2 MB (`result`"),
    ] {
        let fake = Fake::new(vec![ok(COLUMNS), error(code, "Limit. (X)")]);
        let message = run(&*fake.open(), "SELECT 1")
            .0
            .expect_err("a failure")
            .message;
        assert!(message.contains(word), "{message}");
    }
}

#[test]
fn a_wrong_password_is_never_shown() {
    let text = "sari: Authentication failed: password is incorrect. (AUTHENTICATION_FAILED)";
    let fake = Fake::new(vec![error(516, text)]);
    let failure = fake
        .open()
        .about(&AtomicBool::new(false))
        .expect_err("a failure");
    assert!(failure.message.contains("`sari`"));
    check_secret(&failure.message);
}

#[test]
fn something_that_is_not_clickhouse_is_not_repeated() {
    let echo = format!("You sent {PASSWORD}");
    for status in ["200 OK", "404 Not Found", "502 Bad Gateway"] {
        let fake = Fake::new(vec![answer(status, echo.as_bytes())]);
        let message = run(&*fake.open(), "SELECT 1")
            .0
            .expect_err("a failure")
            .message;
        assert!(message.contains("like a ClickHouse"), "{message}");
        check_secret(&message);
    }
    check_secret(&format!("{:?}", Fake::new(Vec::new()).login()));
}

fn id(request: &str) -> &str {
    let (_, rest) = request.split_once("query_id=").expect("two parts");
    rest.split(['&', ' ']).next().expect("first")
}

#[test]
fn stopping_ends_the_query_at_once() {
    let fake = Fake::new(vec![ok(COLUMNS), Do::Wait, ok("1")]);
    let database = fake.open();
    let stop = AtomicBool::new(false);
    let folder = tempfile::tempdir().expect("folder");
    let (result, waited) = thread::scope(|scope| {
        let work = scope.spawn(|| {
            let result = database.run("SELECT 1", folder.path(), &stop);
            (result, Instant::now())
        });
        // Both requests are there, so the second one is waiting now.
        fake.requests.recv().expect("request");
        let request = fake.requests.recv().expect("request");
        let start = Instant::now();
        stop.store(true, Ordering::Relaxed);
        let (result, end) = work.join().expect("thread");
        // The server hears about it too, under the same id.
        let last = fake.requests.recv().expect("request");
        assert!(last.contains("replace_running_query=1"));
        assert_eq!(id(&request), id(&last));
        (result, end - start)
    });
    assert_eq!(result.expect_err("a failure").message, "stopped");
    assert!(waited < Duration::from_secs(2), "{waited:?}");
    fake.gone
        .recv_timeout(Duration::from_secs(5))
        .expect("the other side is gone");
    assert!(is_empty(&folder));
}

#[test]
fn a_server_that_never_answers_runs_into_the_time_limit() {
    let fake = Fake::new(vec![Do::Wait]);
    let login = fake.login();
    let database = ClickHouse {
        server: Server::new(&login.address, &login.user, PASSWORD).expect("session"),
        database: login.database,
        user: login.user,
        limits: Limits {
            // Long enough that the question arrives whole, also on a busy computer.
            time: Duration::from_secs(1),
            ..login.limits
        },
        patience: Duration::ZERO,
    };
    let (result, _folder) = run(&database, "SELECT 1");
    let message = result.expect_err("a failure").message;
    assert!(
        message.contains("than your limit of 1 second (`time`"),
        "{message}"
    );
    fake.gone
        .recv_timeout(Duration::from_secs(5))
        .expect("the other side is gone");
}

/// Nobody wants to wait for as long as a real query may take.
#[test]
fn looking_at_a_silent_server_ends_early() {
    let fake = Fake::new(vec![Do::Wait, Do::Wait]);
    let database = ClickHouse {
        server: Server::new(&fake.address, "sari", PASSWORD).expect("session"),
        database: String::new(),
        user: "sari".to_owned(),
        limits: Limits::default(),
        patience: Duration::ZERO,
    };
    let wait = database.look();
    let left = wait.until - Instant::now();
    assert!(left <= LOOK, "{left:?}");
    let soon = Wait {
        until: Instant::now() + Duration::from_millis(100),
        ..wait
    };
    let query = Query::own("SELECT 1");
    let stop = AtomicBool::new(false);
    let failure = database.ask(query, &soon, &stop).expect_err("a failure");
    assert!(
        failure.message.contains("did not answer within 20 seconds"),
        "{}",
        failure.message
    );
}

#[test]
fn a_result_that_is_too_large_is_cut_off() {
    let fake = Fake::new(vec![ok(COLUMNS), Do::Flood]);
    let (result, folder) = run(&*fake.open(), "SELECT 1");
    let message = result.expect_err("a failure").message;
    assert!(message.contains("2 MB (`result`"), "{message}");
    assert!(is_empty(&folder));
    fake.gone
        .recv_timeout(Duration::from_secs(5))
        .expect("the other side is gone");
}

#[test]
fn half_an_answer_is_not_saved() {
    let short = Do::Answer(
        "200 OK\r\nX-ClickHouse-Query-Id: 1\r\nContent-Length: 1000".to_owned(),
        PARQUET.to_vec(),
    );
    for what in [short, ok("PAR1 and then nothing"), ok("")] {
        let fake = Fake::new(vec![ok(COLUMNS), what]);
        let (result, folder) = run(&*fake.open(), "SELECT 1");
        result.expect_err("a failure");
        assert!(is_empty(&folder));
    }
}

#[test]
fn an_older_file_is_not_replaced() {
    let fake = Fake::new(vec![ok(COLUMNS), ok(PARQUET)]);
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("answer.parquet");
    fs::write(&path, "older").expect("write");
    fake.open()
        .run("SELECT 1", folder.path(), &AtomicBool::new(false))
        .expect_err("a failure");
    assert_eq!(fs::read_to_string(&path).expect("text"), "older");
}

#[test]
fn types_that_would_change_are_refused_before_the_query() {
    let fake = Fake::new(vec![ok("a\tUInt8\t\nb\\`c\tNullable(IPv4)\t\n")]);
    let message = run(&*fake.open(), "SELECT 1")
        .0
        .expect_err("a failure")
        .message;
    assert!(message.contains("toString(`b\\`c`)"), "{message}");
    assert_eq!(fake.requests().len(), 1);

    for kind in [
        "Int128",
        "UInt256",
        "Array(UInt128)",
        "Decimal(76, 2)",
        "FixedString(4)",
        "LowCardinality(FixedString(2))",
        "Map(String, IPv6)",
        "Tuple(a IPv4, b String)",
        "Nullable(Nothing)",
        "AggregateFunction(sum, UInt8)",
        "IntervalDay",
    ] {
        assert!(advice("a", kind).is_some(), "{kind}");
    }
    for kind in [
        "UInt64",
        "Decimal(38, 2)",
        "Enum8('IPv4' = 1)",
        "Tuple(Time UInt8, Point Int8)",
        "DateTime64(9, 'Asia/Jakarta')",
        "LowCardinality(Nullable(String))",
        "UUID",
    ] {
        assert_eq!(advice("a", kind), None, "{kind}");
    }
}

/// Servers before 24.12 write dates as numbers, and before 25.8 also names of an
/// `Enum`.
#[test]
fn an_old_server_does_not_turn_dates_and_names_into_numbers() {
    let all = "output_format_parquet_enum_as_byte_array\n\
               output_format_parquet_date_as_uint16\n\
               output_format_parquet_datetime_as_uint32\n";
    let whole = [
        ("Enum8('a' = 1)", "toString(`a`)"),
        ("Nullable(Enum16('a' = 1))", "toString(`a`)"),
        ("DateTime('UTC')", "toDateTime64(`a`, 0)"),
        ("Date", "toDate32(`a`)"),
    ];
    let answers = |kind: &str, known: &str| {
        let column = ok(format!("a\t{}\t\n", kind.replace('\'', "\\'")));
        let fake = Fake::new(vec![column, ok(known), ok(PARQUET)]);
        let (result, _folder) = run(&*fake.open(), "SELECT a FROM t");
        (result, fake.requests())
    };
    for (kind, converted) in whole {
        let (result, requests) = answers(kind, "");
        result.expect("an answer");
        let sent = format!("SELECT * REPLACE ({converted} AS `a`) FROM (\nSELECT a FROM t\n)");
        assert!(requests[2].ends_with(&sent), "{}", requests[2]);

        let (result, requests) = answers(kind, all);
        result.expect("an answer");
        assert!(requests[2].ends_with("SELECT * FROM (\nSELECT a FROM t\n)"));
        for name in all.lines() {
            let setting = format!("{name}={}", u8::from(name.contains("enum")));
            assert!(requests[2].contains(&setting), "{}", requests[2]);
        }
    }
    let (result, requests) = answers("Array(Date)", "");
    let message = result.expect_err("a failure").message;
    assert!(message.contains("too old"), "{message}");
    assert!(message.contains("toString(`a`)"), "{message}");
    assert_eq!(requests.len(), 2);
}

#[test]
fn an_estimate_counts_the_columns_that_are_used() {
    // Two columns with 8 bytes, and 4 bytes for each row in small parts.
    let columns = "s\tt\ta\tUInt64\t\t80\t10\t200\ns\tt\tb\tUInt64\t\t80\t10\t200\n";
    let estimate = |sql: &str, columns: Do| {
        let fake = Fake::new(vec![ok("s\tt\t1\t1000\t1\n"), columns]);
        let stop = AtomicBool::new(false);
        let amount = fake
            .open()
            .estimate(sql, &stop)
            .expect("estimate")
            .expect("amount");
        assert_eq!(amount.rows, 1000.0);
        let requests = fake.requests();
        assert!(requests[0].contains(" EXPLAIN ESTIMATE") || requests[0].contains("\nEXPLAIN"));
        amount.bytes
    };
    assert_eq!(estimate("SELECT a FROM t", ok(columns)), Some(12_000.0));
    assert_eq!(estimate("SELECT * FROM t", ok(columns)), Some(20_000.0));
    // Behind a view.
    assert_eq!(estimate("SELECT a FROM v", ok(columns)), Some(20_000.0));
    // This login may not see how large the columns are.
    assert_eq!(estimate("SELECT a FROM t", error(497, "No. (X)")), None);
    assert_eq!(estimate("SELECT a FROM t", ok("")), None);

    let fake = Fake::new(vec![ok("")]);
    let stop = AtomicBool::new(false);
    assert_eq!(fake.open().estimate("SELECT 1", &stop), Ok(None));
}

#[test]
fn about_says_whether_the_login_may_write() {
    for (grants, may_write) in [
        (ok("GRANT SELECT ON shop.* TO sari\n"), Some(false)),
        (
            ok("GRANT SELECT ON shop.* TO sari\nGRANT INSERT(a) ON shop.t TO sari\n"),
            Some(true),
        ),
        (
            ok("GRANT SHOW, SELECT, CREATE TEMPORARY TABLE ON *.* TO sari\n"),
            Some(false),
        ),
        (error(62, "Syntax error. (SYNTAX_ERROR)"), None),
    ] {
        let fake = Fake::new(vec![ok("26.8.73.10\n"), grants]);
        let about = fake.open().about(&AtomicBool::new(false)).expect("about");
        assert_eq!(about.version, "26.8");
        assert_eq!(about.may_write, may_write);
    }
}

#[test]
fn a_login_with_fixed_settings_is_explained() {
    let text = "Cannot modify 'max_execution_time' setting in readonly mode. (READONLY)";
    let fake = Fake::new(vec![error(164, text)]);
    let failure = fake
        .open()
        .about(&AtomicBool::new(false))
        .expect_err("a failure");
    assert!(failure.message.contains("CHANGEABLE_IN_READONLY"));
}

#[test]
fn only_safe_addresses_are_used() {
    let new = |address: &str| Server::new(address, "sari", PASSWORD);
    for address in [
        "https://db.example.com:8443",
        "https://db.example.com/",
        "http://localhost:8123",
        "http://127.0.0.1:8123",
        "http://[::1]:8123",
        "https://10.0.0.1:8443",
    ] {
        assert!(new(address).is_ok(), "{address}");
    }
    for address in [
        "http://db.example.com:8123",
        "http://localhost.example.com",
        "http://127.0.0.1.example.com",
        "http://0.0.0.0:8123",
        "http://10.0.0.1:8123",
        "http://localhost@db.example.com",
        "https://sari:s3cret@db.example.com",
        "https://db.example.com/path",
        "https://db.example.com?user=s3cret",
        "ftp://localhost",
        "db.example.com:8443",
        "",
    ] {
        let Err(failure) = new(address) else {
            panic!("{address} was accepted");
        };
        check_secret(&failure.message);
    }
}

#[test]
fn nobody_there_is_explained() {
    // The port was free a moment ago.
    let place = TcpListener::bind("127.0.0.1:0")
        .expect("free port")
        .local_addr()
        .expect("address");
    let mut login = Fake::new(Vec::new()).login();
    login.address = format!("http://{place}");
    let (result, _folder) = run(&*open(&login).expect("login"), "SELECT 1");
    let message = result.expect_err("a failure").message;
    assert!(message.contains("no database answers"), "{message}");
}

/// A proxy from the environment must not see the login. The test starts itself
/// again, because a program cannot safely change its own environment.
#[test]
fn a_proxy_in_the_environment_is_not_used() {
    const MARK: &str = "CAKRAWALA_TEST_PROXY";
    if std::env::var_os(MARK).is_some() {
        let fake = Fake::new(vec![ok(COLUMNS), ok(PARQUET)]);
        run(&*fake.open(), "SELECT 1").0.expect("answer");
        assert_eq!(fake.requests().len(), 2);
        return;
    }
    let proxy = TcpListener::bind("127.0.0.1:0").expect("free port");
    proxy.set_nonblocking(true).expect("socket");
    let place = format!("http://{}", proxy.local_addr().expect("address"));
    let mut again = std::process::Command::new(std::env::current_exe().expect("this program"));
    again.args([
        "--exact",
        "database::clickhouse::tests::a_proxy_in_the_environment_is_not_used",
    ]);
    for name in ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "HTTPS_PROXY"] {
        again.env(name, &place);
    }
    again.env_remove("NO_PROXY").env_remove("no_proxy");
    let output = again.env(MARK, "1").output().expect("start again");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    assert!(proxy.accept().is_err());
}

/// Made for this test only, and valid for `localhost`. Nobody vouches for it.
const CERTIFICATE: &str = "MIIBmDCCAT6gAwIBAgIUN4f/QtuCZu2n0I4bYvEF7uvBUCAwCgYIKoZIzj0EAwIwFDESMBAGA1UEAwwJbG9jYWxob3\
    N0MCAXDTI2MTIyMzE5MTYyNFoYDzIxMjYxMTI5MTkxNjI0WjAUMRIwEAYDVQQDDAlsb2NhbGhvc3QwWTATBgcqhkjO\
    PQIBBggqhkjOPQMBBwNCAATxj6uUkUKbkHhZQFo8GZ4Zn8wCaDpncwK1LEKdN4ok/sLqFekEpaPgcCjAbvnmRO7VuK\
    3xSZqssMuqgP0Xqzmko2wwajAdBgNVHQ4EFgQU+iJ6zNJGme4m9dP9UDbDauyw+cgwHwYDVR0jBBgwFoAU+iJ6zNJG\
    me4m9dP9UDbDauyw+cgwGgYDVR0RBBMwEYIJbG9jYWxob3N0hwR/AAABMAwGA1UdEwEB/wQCMAAwCgYIKoZIzj0EAw\
    IDSAAwRQIgRS4vHD+bEbGcax4SwaRkQHvU+G/Vv+xFAeLFW1c6V3UCIQCkj1PPr1izGp5ZJYfIPbiNZR4QWl4Eo5aS\
    qxhhLB1iow==";
const KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg2mWB88F6njFDiI2TP9EwYkOV1zXj5fB5Jdq7pKM64c\
    ahRANCAATxj6uUkUKbkHhZQFo8GZ4Zn8wCaDpncwK1LEKdN4ok/sLqFekEpaPgcCjAbvnmRO7VuK3xSZqssMuqgP0X\
    qzmk";

#[test]
fn a_certificate_that_nobody_vouches_for_is_refused() {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    let certificate = CertificateDer::from(BASE64_STANDARD.decode(CERTIFICATE).expect("base64"));
    let key = PrivatePkcs8KeyDer::from(BASE64_STANDARD.decode(KEY).expect("base64"));
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_no_client_auth()
        .with_single_cert(vec![certificate], PrivateKeyDer::from(key))
        .expect("certificate");

    let listener = TcpListener::bind("127.0.0.1:0").expect("free port");
    let port = listener.local_addr().expect("address").port();
    let server = thread::spawn(move || {
        let (stream, _): (TcpStream, _) = listener.accept().expect("visitor");
        let session = rustls::ServerConnection::new(std::sync::Arc::new(config)).expect("session");
        let mut stream = rustls::StreamOwned::new(session, stream);
        let mut heard = Vec::new();
        let _ = stream.read_to_end(&mut heard);
        heard
    });
    let mut login = Fake::new(Vec::new()).login();
    login.address = format!("https://localhost:{port}");
    let (result, _folder) = run(&*open(&login).expect("login"), "SELECT 1");
    let message = result.expect_err("a failure").message;
    assert!(message.contains("could not prove who it is"), "{message}");
    assert_eq!(server.join().expect("thread"), b"");
}
