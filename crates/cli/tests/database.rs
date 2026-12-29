//! Steps that run in a database, in the real program. The database is a small
//! server in the test that says what a ClickHouse would say.

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::branch::Branch;
use cakrawala_engine::database::logins::Logins;
use cakrawala_engine::database::{Brand, Limits, Login, Password};
use cakrawala_engine::flow::{self, End, Plan};
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::recipe::{self, Data};
use cakrawala_engine::run::Context;
use cakrawala_engine::wallet::{self, Wallet};
use common::agent::{Client, NEWEST, mentions, step};
use common::{Demo, Ended, KEEP_GOING, approved, cakrawala, duck, guard, lines, only, rows};
use serde_json::json;

const PASSWORD: &str = "hunter2";

/// What the server says next.
#[derive(Default)]
struct Mind {
    /// SQL for DuckDB that makes the answer of every step.
    table: String,
    /// How many rows a step reads, with eight bytes each.
    rows: u64,
    /// An error for every step, with its number.
    error: Option<(u32, String)>,
    /// How long a step takes.
    takes: Duration,
    /// The SQL of the steps that ran.
    ran: Vec<String>,
}

struct Server {
    address: String,
    mind: Arc<Mutex<Mind>>,
}

impl Server {
    fn start(table: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("free port");
        let address = format!("http://{}", listener.local_addr().expect("address"));
        let mind = Arc::new(Mutex::new(Mind {
            table: table.to_owned(),
            rows: 1000,
            ..Mind::default()
        }));
        let own = Arc::clone(&mind);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mind = Arc::clone(&own);
                thread::spawn(move || answer(stream, &mind));
            }
        });
        Self { address, mind }
    }

    fn change(&self, change: impl FnOnce(&mut Mind)) {
        change(&mut self.mind.lock().expect("mind"));
    }

    /// The SQL of the steps that ran since the last time.
    fn ran(&self) -> Vec<String> {
        std::mem::take(&mut self.mind.lock().expect("mind").ran)
    }

    fn sign_in(&self, demo: &Demo, limits: Limits) {
        let login = Login {
            brand: Brand::ClickHouse,
            address: self.address.clone(),
            database: "shop".to_owned(),
            user: "sari".to_owned(),
            password: Password::new(PASSWORD),
            limits,
        };
        let logins = Logins::new(demo.home.path());
        logins.set("shop", &login).expect("saved");
    }
}

fn answer(mut stream: TcpStream, mind: &Mutex<Mind>) {
    let mut request = Vec::new();
    let mut piece = [0; 4096];
    let sql = loop {
        let length = stream.read(&mut piece).unwrap_or(0);
        if length == 0 {
            return;
        }
        request.extend(&piece[..length]);
        let text = String::from_utf8_lossy(&request).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let head = head.to_ascii_lowercase();
        let size = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "));
        if body.len() >= size.map_or(0, |size| size.parse().expect("number")) {
            assert!(head.contains("authorization: basic "), "{head}");
            assert!(head.contains("readonly=1"), "{head}");
            break body.to_owned();
        }
    };
    let mut mind = mind.lock().expect("mind");
    let is_step = sql.starts_with("SELECT * FROM (");
    let (status, body) = match &mind.error {
        Some((code, text)) if is_step || sql.starts_with("DESCRIBE") => (
            format!("500 Error\r\nX-ClickHouse-Exception-Code: {code}"),
            format!("Code: {code}. DB::Exception: {text}").into_bytes(),
        ),
        _ => {
            let body = if sql.starts_with("DESCRIBE") {
                b"n\tInt32\t\t\t\t\t\n".to_vec()
            } else if sql.starts_with("EXPLAIN ESTIMATE") {
                format!("shop\torders\t1\t{}\t1\n", mind.rows).into_bytes()
            } else if sql.contains("system.columns") {
                b"shop\torders\tn\tInt64\t\t8000\t1000\t8000\n".to_vec()
            } else if is_step {
                thread::sleep(mind.takes);
                mind.ran.push(sql);
                parquet(&mind.table)
            } else {
                b"26.8\n".to_vec()
            };
            let summary = r#"{"read_rows":"7","read_bytes":"70"}"#;
            (format!("200 OK\r\nX-ClickHouse-Summary: {summary}"), body)
        }
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}

fn parquet(table: &str) -> Vec<u8> {
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join("answer.parquet");
    let path = file.display().to_string().replace('\'', "''");
    duckdb::Connection::open_in_memory()
        .expect("DuckDB")
        .execute_batch(&format!("COPY ({table}) TO '{path}' (FORMAT parquet)"))
        .expect("answer");
    std::fs::read(file).expect("answer")
}

const SHOP: &str = "[connections.shop]\ntype = \"clickhouse\"\n";
/// One step in the database, and one on this computer that reads it.
const TWO: &str = "[nodes.sales]\ncode = \"sales.sql\"\nconnection = \"shop\"\n\
                   [nodes.best]\ncode = \"best.sql\"\ninputs = [\"sales\"]\n";

fn demo(server: &Server) -> Demo {
    let demo = Demo::new(
        &format!("{SHOP}{TWO}"),
        &[
            ("sales.sql", "SELECT n\nFROM orders\nWHERE n > 0"),
            ("best.sql", "SELECT max(n) AS n FROM sales"),
        ],
    );
    server.sign_in(&demo, Limits::default());
    demo
}

fn approve(demo: &Demo) {
    let mut project = cakrawala_engine::project::load(demo.folder.path()).expect("valid");
    project.use_logins(&Logins::new(demo.home.path()));
    common::say_yes(demo.home.path(), &project, true).expect("approve");
}

fn run(demo: &Demo) -> Ended {
    let ended = cakrawala(demo, &["run"], "", false);
    assert!(!ended.errors.contains(PASSWORD), "{}", ended.errors);
    ended
}

fn states(demo: &Demo) -> Vec<String> {
    let ended = run(demo);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let lines = lines(&ended.errors);
    ["sales", "best"]
        .map(|step| lines[step].split(' ').next().expect("word").to_owned())
        .to_vec()
}

fn results(demo: &Demo) -> usize {
    let folder = demo.folder.path().join(".cakrawala/results");
    std::fs::read_dir(folder).expect("results").count()
}

#[test]
fn the_same_answer_runs_nothing_after_it_and_is_kept_once() {
    let server = Server::start("SELECT unnest([1, 2, 3])::INTEGER AS n");
    let demo = demo(&server);
    approve(&demo);
    assert_eq!(states(&demo), ["done", "done"]);
    assert_eq!(server.ran().len(), 1);
    assert_eq!(results(&demo), 2);

    // The same rows. Without `ORDER BY`, the order means nothing.
    server.change(|mind| mind.table = "SELECT unnest([3, 1, 2])::INTEGER AS n".to_owned());
    assert_eq!(states(&demo), ["done", "unchanged"]);
    assert_eq!(server.ran().len(), 1);
    assert_eq!(results(&demo), 2);

    // Other rows. Nothing can use the answer from before any more.
    server.change(|mind| mind.table = "SELECT unnest([1, 2, 4])::INTEGER AS n".to_owned());
    assert_eq!(states(&demo), ["done", "done"]);
    assert_eq!(results(&demo), 3);

    // Other types, and no rows at all.
    server.change(|mind| mind.table = "SELECT 1::INTEGER AS n WHERE false".to_owned());
    assert_eq!(states(&demo), ["done", "done"]);
    server.change(|mind| mind.table = "SELECT 1::BIGINT AS n WHERE false".to_owned());
    assert_eq!(states(&demo), ["done", "done"]);

    // The user may want another order.
    demo.write(
        "sales.sql",
        "SELECT n\nFROM orders\nWHERE n > 0\nORDER BY n",
    );
    assert_eq!(states(&demo), ["done", "done"]);
}

fn signed_in(demo: &Demo, mut project: Project) -> Project {
    project.use_logins(&Logins::new(demo.home.path()));
    project
}

/// The answer in a branch stays, also when nobody has looked at it before the
/// project gets another one.
#[test]
fn a_branch_keeps_the_answer_of_a_database() {
    let server = Server::start("SELECT unnest([1, 2, 3])::INTEGER AS n");
    let demo = demo(&server);
    approve(&demo);
    assert_eq!(states(&demo), ["done", "done"]);
    let project = signed_in(&demo, project::load(demo.folder.path()).expect("valid"));
    let look =
        |project: &Project, store| Data::look(project, store, &duck(), &approved(), &KEEP_GOING);
    let data = look(&project, &demo.store);
    let branch = Branch::create(&project, &data, &demo.store, "faster").expect("a branch");

    server.change(|mind| mind.table = "SELECT unnest([7, 8])::INTEGER AS n".to_owned());
    assert_eq!(states(&demo), ["done", "done"]);

    let project = signed_in(&demo, branch.load().expect("valid"));
    let store = branch.store();
    let data = look(&project, &store);
    let recipes = recipe::recipes(&project, &data, &store).expect("recipes");
    let answer = |step: &str| {
        let key = recipes[step].as_ref().expect("a recipe").key();
        let saved = store.get(&key).expect("readable").expect("an answer");
        rows(only(&saved), "n")
    };
    assert_eq!(answer("sales"), ["1", "2", "3"]);
    assert_eq!(answer("best"), ["3"]);
}

/// It would compare the steps on other rows, and cost the database something.
#[test]
fn running_a_branch_does_not_ask_the_database_again() {
    let server = Server::start("SELECT unnest([1, 2, 3])::INTEGER AS n");
    let demo = demo(&server);
    approve(&demo);
    assert_eq!(states(&demo), ["done", "done"]);
    // The project asks each time.
    assert_eq!(states(&demo), ["done", "unchanged"]);
    assert_eq!(server.ran().len(), 2);

    let project = signed_in(&demo, project::load(demo.folder.path()).expect("valid"));
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    let branch = Branch::create(&project, &data, &demo.store, "faster").expect("a branch");
    let path = branch.path("best.sql").expect("a file");
    std::fs::write(path, "SELECT min(n) AS n FROM sales").expect("write");
    server.change(|mind| mind.table = "SELECT unnest([7, 8])::INTEGER AS n".to_owned());
    // The project gets another answer.
    assert_eq!(states(&demo), ["done", "done"]);
    assert_eq!(server.ran().len(), 1);

    let project = signed_in(&demo, branch.load().expect("valid"));
    let store = branch.store();
    let data = Data::look(&project, &store, &duck(), &approved(), &KEEP_GOING);
    let context = Context {
        project: &common::checked(demo.home.path(), &project, &guard()),
        data: &data,
        store: &store,
        engine: &duck(),
        stop: &KEEP_GOING,
        limits: cakrawala_engine::limits::Limits::default(),
        guard: &guard(),
    };
    let mut ledger = Ledger::open(&store).expect("ledger");
    let plan = Plan::new(&project, &data, &[]);
    let ends = flow::run(&context, &plan, &mut ledger, |_| {}).ends;
    let ends: std::collections::BTreeMap<_, _> = ends.into_iter().collect();
    assert_eq!(server.ran(), [""; 0]);
    assert!(matches!(ends["sales"], End::Kept(_)), "{:?}", ends["sales"]);
    assert!(matches!(ends["best"], End::Done(_)), "{:?}", ends["best"]);
    let recipes = recipe::recipes(&project, &data, &store).expect("recipes");
    let key = recipes["best"].as_ref().expect("a recipe").key();
    let saved = store.get(&key).expect("readable").expect("a result");
    // From the rows that the project had at first.
    assert_eq!(rows(only(&saved), "n"), ["1"]);
}

#[test]
fn a_new_order_counts_if_the_step_asked_for_one() {
    let server = Server::start("SELECT unnest([1, 2, 3])::INTEGER AS n");
    let demo = demo(&server);
    demo.write("sales.sql", "SELECT n FROM orders ORDER BY sold DESC");
    approve(&demo);
    assert_eq!(states(&demo), ["done", "done"]);
    assert_eq!(states(&demo), ["done", "unchanged"]);
    server.change(|mind| mind.table = "SELECT unnest([3, 1, 2])::INTEGER AS n".to_owned());
    assert_eq!(states(&demo), ["done", "done"]);
}

/// Another step in the database reads one that has two possible sources.
#[test]
fn only_the_branch_that_ran_is_in_the_query() {
    let server = Server::start("SELECT 1::INTEGER AS n");
    let step = |name: &str, rest: &str| {
        format!("[nodes.{name}]\ncode = \"{name}.sql\"\nconnection = \"shop\"\n{rest}\n")
    };
    let nodes = [
        SHOP,
        "[nodes.ask]\ncode = \"ask.sql\"\ngives = \"choice\"\n",
        &step("a", "after = [\"ask.yes\"]"),
        &step("b", "after = [\"ask.no\"]"),
        &step("c", "inputs = { x = [\"a\", \"b\"] }"),
        &step("d", "inputs = [\"c\"]"),
    ]
    .concat();
    let demo = Demo::new(
        &nodes,
        &[
            ("ask.sql", "SELECT false"),
            ("a.sql", "SELECT 1 AS n FROM first"),
            ("b.sql", "SELECT 2 AS n FROM second"),
            ("c.sql", "SELECT n FROM x"),
            ("d.sql", "SELECT n FROM c"),
        ],
    );
    server.sign_in(&demo, Limits::default());
    approve(&demo);
    let ended = run(&demo);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let ran = server.ran();
    let last = ran.last().expect("a query");
    assert!(last.contains("FROM second"), "{last}");
    assert!(!last.contains("FROM first"), "{last}");
}

#[test]
fn a_database_that_is_not_needed_is_not_missed() {
    let server = Server::start("SELECT 1::INTEGER AS n");
    let demo = demo(&server);
    let head = "[project]\nname = \"demo\"\nformat = 1\n";
    let own = "[nodes.own]\ncode = \"own.sql\"\n";
    demo.write("cakrawala.toml", &format!("{head}{SHOP}{TWO}{own}"));
    demo.write("own.sql", "SELECT 7 AS n");
    approve(&demo);
    let logins = Logins::new(demo.home.path());
    std::fs::remove_file(logins.file()).expect("removed");
    let ended = cakrawala(&demo, &["run", "--out", "own"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert_eq!(ended.output, "n\n7\n");
    let ended = cakrawala(&demo, &["run", "--out", "best"], "", false);
    assert_eq!(ended.code, Some(1));
    assert!(
        ended.errors.contains("Nothing was run."),
        "{}",
        ended.errors
    );
}

#[test]
fn an_answer_is_kept_for_as_long_as_the_step_says() {
    let server = Server::start("SELECT 5::INTEGER AS n");
    let demo = demo(&server);
    let text = TWO.replace(
        "connection = \"shop\"",
        "connection = \"shop\"\nreuse = \"1 day\"",
    );
    let head = "[project]\nname = \"demo\"\nformat = 1\n";
    demo.write("cakrawala.toml", &format!("{head}{SHOP}{text}"));
    approve(&demo);
    assert_eq!(states(&demo), ["done", "done"]);
    let ended = run(&demo);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let lines = lines(&ended.errors);
    let is_kept =
        |line: &str| line.contains("answer from today ") && line.contains(", asks again tomorrow ");
    assert!(lines["sales"].starts_with("kept "), "{}", ended.errors);
    assert!(is_kept(&lines["sales"]), "{}", ended.errors);
    assert!(lines["best"].starts_with("unchanged"), "{}", ended.errors);
    assert!(
        ended.errors.contains("1 step kept, 1 unchanged"),
        "{}",
        ended.errors
    );
    let status = cakrawala(&demo, &["status"], "", false).output;
    let line = status
        .lines()
        .find(|line| line.starts_with("  sales  kept "));
    assert!(line.is_some_and(is_kept), "{status}");
    let why = cakrawala(&demo, &["why", "sales"], "", false).output;
    assert!(
        why.contains("sales keeps the answer of its database. It ran today at "),
        "{why}"
    );
    assert!(why.contains(". It asks again tomorrow at "), "{why}");
    assert_eq!(server.ran().len(), 1);
}

/// The server says it would read 1,000 rows with 8 bytes each.
#[test]
fn preflight_says_that_a_step_would_not_start() {
    let server = Server::start("SELECT 5::INTEGER AS n");
    let demo = demo(&server);
    approve(&demo);
    let preflight = || cakrawala(&demo, &["preflight"], "", false).output;
    assert!(!preflight().contains('✗'), "{}", preflight());
    let limits = |read| Limits {
        read,
        ..Limits::default()
    };
    server.sign_in(&demo, limits(4_000));
    approve(&demo);
    let text = preflight();
    let expected = "\n  ✗ sales would not start: it reads about 8 kB, and your limit for shop is 4 kB.\n    \
                    Change the limit: cakrawala connect shop\n";
    assert!(text.contains(expected), "{text}");
    // It is right about that.
    let ended = run(&demo);
    assert_eq!(ended.code, Some(1));
    assert!(
        ended.errors.contains("your limit is 4 kB"),
        "{}",
        ended.errors
    );

    // With `LIMIT`, nobody knows how much of that it really reads.
    demo.write("sales.sql", "SELECT n FROM orders LIMIT 3");
    assert!(!preflight().contains('✗'), "{}", preflight());
    // A mistake has its place.
    demo.write("best.sql", "SELECT max(n) AS n\nFROM sales\nWHERE m > 1");
    server.sign_in(&demo, Limits::default());
    approve(&demo);
    let ended = run(&demo);
    assert_eq!(ended.code, Some(1));
    assert!(ended.errors.contains("best.sql:3"), "{}", ended.errors);
}

#[test]
fn nothing_is_asked_before_the_user_agrees() {
    let server = Server::start("SELECT 1::INTEGER AS n");
    let demo = demo(&server);
    let ended = run(&demo);
    assert_eq!(ended.code, Some(1));
    assert!(
        ended.errors.contains("needs your approval first"),
        "{}",
        ended.errors
    );
    let ended = cakrawala(&demo, &["preflight"], "", false);
    assert!(
        ended.output.contains("needs your approval first"),
        "{}",
        ended.output
    );
    assert!(server.ran().is_empty());

    approve(&demo);
    let ended = cakrawala(&demo, &["preflight", "--all"], "", false);
    assert!(ended.output.contains("~1,000"), "{}", ended.output);
    // Nobody knows how many columns a step in a database has.
    let mut all = ended.output.lines();
    let sales = all.find(|line| line.contains("sales ")).expect("a line");
    assert!(sales.split_whitespace().any(|word| word == "-"), "{sales}");
    assert!(server.ran().is_empty());
}

#[test]
fn a_step_that_reads_too_much_does_not_run() {
    let server = Server::start("SELECT 1::INTEGER AS n");
    server.change(|mind| mind.rows = 1_000_000_000);
    let demo = demo(&server);
    let limits = Limits {
        read: 5_000_000_000,
        ..Limits::default()
    };
    server.sign_in(&demo, limits);
    approve(&demo);
    let ended = run(&demo);
    assert_eq!(ended.code, Some(1));
    let expected = "sales: it would read about 8 GB in shop, and your limit is 5 GB for each step.\n  \
                    Read less, for example with a shorter time in WHERE,\n  \
                    or change the limit:  cakrawala connect shop\n";
    assert!(ended.errors.contains(expected), "{}", ended.errors);
    assert!(server.ran().is_empty());

    // Only the word itself makes the estimate useless.
    demo.write("sales.sql", "SELECT credit_limit FROM orders -- no limit");
    assert_eq!(run(&demo).code, Some(1));
    assert!(server.ran().is_empty());
    demo.write("sales.sql", "SELECT n FROM orders Limit 5");
    run(&demo);
    assert_eq!(server.ran().len(), 1);
}

/// The user's own limits hold everywhere, next to those of the login.
#[test]
fn a_step_in_a_database_stops_at_the_limit_of_the_run() {
    let server = Server::start("SELECT 1::INTEGER AS n");
    server.change(|mind| mind.takes = Duration::from_secs(20));
    let demo = demo(&server);
    approve(&demo);
    let clock = Instant::now();
    let ended = cakrawala(&demo, &["run", "--limit", "time=1s"], "", false);
    assert!(clock.elapsed() < Duration::from_secs(15));
    assert_eq!(ended.code, Some(1));
    let state = &lines(&ended.errors)["sales"];
    assert!(state.starts_with("stopped after"), "{}", ended.errors);
    let more = "To give it more: cakrawala run --limit time=1min";
    assert!(ended.errors.contains(more), "{}", ended.errors);
}

#[test]
fn a_mistake_says_in_which_line_it_is() {
    let server = Server::start("SELECT 1::INTEGER AS n");
    let demo = demo(&server);
    approve(&demo);
    for (code, text, line) in [
        (47, "Unknown expression identifier `orders` in scope x", 2),
        (
            60,
            "Unknown table expression identifier 'orders' in scope x",
            2,
        ),
        (
            62,
            "Syntax error: failed at position 45 (WHERE) (line 4, col 1): W",
            3,
        ),
    ] {
        server.change(|mind| mind.error = Some((code, text.to_owned())));
        let ended = run(&demo);
        assert_eq!(ended.code, Some(1));
        let expected = format!("sales: sales.sql:{line}: ClickHouse");
        assert!(ended.errors.contains(&expected), "{}", ended.errors);
    }
}

/// Someone who sees one of these has to know what to do next.
#[test]
fn a_login_that_fails_says_how_to_change_it() {
    let server = Server::start("SELECT 1::INTEGER AS n");
    let demo = demo(&server);
    approve(&demo);
    for (code, said) in [
        (516, "the user name or the password is wrong"),
        (159, "than your limit of 10 minutes"),
    ] {
        server.change(|mind| mind.error = Some((code, "No.".to_owned())));
        let folder = demo.folder.path().display().to_string();
        let ended = cakrawala(&demo, &["run", &folder], "", false);
        assert_eq!(ended.code, Some(1));
        assert!(ended.errors.contains(said), "{}", ended.errors);
        let command = format!("Change the login or its limits:  cakrawala connect shop {folder}");
        assert!(ended.errors.contains(&command), "{}", ended.errors);
    }
}

/// Some databases have no type of their own for yes and no.
#[test]
fn a_database_can_answer_yes_or_no() {
    let server = Server::start("SELECT 1::UTINYINT AS n");
    let choice = "[nodes.busy]\ncode = \"busy.sql\"\nconnection = \"shop\"\ngives = \"choice\"\n";
    let demo = Demo::new(&format!("{SHOP}{choice}"), &[("busy.sql", "SELECT 1 AS n")]);
    server.sign_in(&demo, Limits::default());
    approve(&demo);
    for (answer, said) in [
        ("1::UTINYINT", "yes"),
        ("0::UTINYINT", "no"),
        ("true", "yes"),
    ] {
        server.change(|mind| mind.table = format!("SELECT {answer} AS n"));
        let ended = run(&demo);
        assert!(
            ended.errors.contains(&format!("said {said}")),
            "{}",
            ended.errors
        );
    }
    server.change(|mind| mind.table = "SELECT 7 AS n".to_owned());
    let ended = run(&demo);
    assert!(
        ended.errors.contains("a choice has to give"),
        "{}",
        ended.errors
    );
}

/// `save = true` cannot stand beside `connection`, so nobody should be told to add it.
#[test]
fn a_card_of_a_step_that_runs_inside_another_one_of_the_database_says_what_helps() {
    let server = Server::start("SELECT 5::INTEGER AS n");
    let demo = demo(&server);
    let both = TWO.replace("inputs", "connection = \"shop\"\ninputs");
    let file = format!("[project]\nname = \"demo\"\nformat = 1\n{SHOP}{both}");
    demo.write("cakrawala.toml", &file);
    demo.write("views/week.toml", "[[card]]\ntable = \"sales\"\n");
    let folder = demo.folder.path().display().to_string();
    let ended = cakrawala(&demo, &["check", &folder], "", false);
    let errors = ended.errors;
    assert!(errors.contains("runs inside other steps"), "{errors}");
    assert!(
        errors.contains("Add a chart of it on the canvas"),
        "{errors}"
    );
    assert!(!errors.contains("save = true"), "{errors}");

    demo.write("charts/sales.toml", "table = \"sales\"\n");
    let ended = cakrawala(&demo, &["check", &folder], "", false);
    assert_eq!((ended.code, &ended.errors[..]), (Some(0), ""));
}

/// Then a run does not fit, although the wallet has enough for it.
#[test]
fn an_agent_hears_that_a_step_would_not_start() {
    let server = Server::start("SELECT 5::INTEGER AS n");
    let demo = demo(&server);
    let limits = |read| Limits {
        read,
        ..Limits::default()
    };
    server.sign_in(&demo, limits(4_000));
    approve(&demo);
    let wallet = Wallet::new(demo.home.path(), demo.folder.path()).expect("a wallet");
    let filled = wallet.fill(&wallet::Limits {
        data: 1_000_000_000,
        time: Duration::from_secs(600),
        ends: SystemTime::now() + Duration::from_secs(3600),
    });
    filled.expect("filled");
    let mut client = Client::start(&demo, NEWEST);
    let why = "it reads about 8 kB, and the limit of the user for shop is 4 kB";
    let all = client.done("look", json!({}));
    assert_eq!(step(&all, "sales")["would_not_start"], why);
    client.done("start_branch", json!({"name": "a"}));
    let found = client.done("preflight", json!({"branch": "a"}));
    assert_eq!(found["fits"], false, "{found}");
    let expected = json!([{"step": "sales", "why": why}]);
    assert_eq!(found["would_not_start"], expected);
    mentions(&found["do"], "make sales read less");

    server.sign_in(&demo, limits(1_000_000));
    approve(&demo);
    let found = client.done("preflight", json!({"branch": "a"}));
    assert_eq!(found["fits"], true, "{found}");
    assert!(found["would_not_start"].is_null(), "{found}");
    client.leave();
}
