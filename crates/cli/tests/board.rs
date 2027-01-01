//! `cakrawala board`: the server behind the board, and what it says and does.

use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};

mod common;

#[cfg(unix)]
use common::assert_no_process;
use common::board::{Board, LONG, Reply, step};
use common::{Demo, ENDLESS, FREE, cakrawala, command, endless};

/// Numbers that need no package, so nothing comes from the internet.
const PYPROJECT: &str = "[project]\nname = \"p\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
const LOCK: &str = "version = 1\nrevision = 3\nrequires-python = \">=3.10\"\n\n\
    [[package]]\nname = \"p\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";

/// Like the café: SQL adds up the days, and Python says something about them.
fn cafe() -> Demo {
    let demo = Demo::new(
        "[nodes.sales]\ndata = \"data/sales.csv\"\n\
         [nodes.daily]\ncode = \"nodes/daily.sql\"\ninputs = [\"sales\"]\nsave = true\n\
         [nodes.busiest]\ncode = \"nodes/busiest.py\"\ngives = { day = \"value\", page = \"html\", drawing = \"svg\" }\n\
         [nodes.many]\ncode = \"nodes/many.sql\"\ninputs = [\"daily\"]\n",
        &[
            (
                "data/sales.csv",
                "date,cups\n2026-12-01,3\n2026-12-01,4\n2026-12-02,5\n",
            ),
            (
                "nodes/daily.sql",
                "SELECT date, sum(cups) AS cups FROM sales GROUP BY date ORDER BY date",
            ),
            (
                "nodes/busiest.py",
                "def run(page, drawing):\n\
                 \x20   print('looked at 2 days')\n\
                 \x20   page.write_text('<script>steal()</script>')\n\
                 \x20   drawing.write_text('<svg xmlns=\"http://www.w3.org/2000/svg\"/>')\n\
                 \x20   return 'Monday'\n",
            ),
            (
                "nodes/many.sql",
                "SELECT i, cups FROM daily, range(250) AS _(i) ORDER BY i, cups",
            ),
        ],
    );
    demo.write("pyproject.toml", PYPROJECT);
    demo.write("uv.lock", LOCK);
    demo
}

#[test]
fn results_come_in_the_order_of_the_project_file() {
    let demo = cafe();
    let board = Board::start(&demo, true);
    let state = board.until("cards", |state| {
        step(state, "busiest")["results"].is_array()
    });
    let results = step(&state, "busiest")["results"]
        .as_array()
        .expect("results")
        .clone();
    let names: Vec<_> = results
        .iter()
        .map(|result| result["name"].clone())
        .collect();
    assert_eq!(names, ["day", "page", "drawing"]);
}

/// Only SQL, so there is nothing to ask.
fn only_sql(nodes: &str, files: &[(&str, &str)]) -> Demo {
    Demo::new(nodes, files)
}

fn small() -> Demo {
    only_sql(
        "[nodes.a]\ncode = \"a.sql\"\n",
        &[("a.sql", "SELECT 1 AS n")],
    )
}

#[test]
fn nobody_gets_in_without_the_key_or_from_elsewhere() {
    let demo = small();
    let board = Board::start(&demo, false);
    let (host, key) = (&board.host[..], &board.key[..]);
    let port = host.split(':').nth(1).expect("a port");
    assert!(host.starts_with("127.0.0.1:"), "{host}");
    assert!(key.len() >= 43, "{key}");

    let own = format!("http://{host}");
    let named = format!("localhost:{port}");
    let other = if key.ends_with('0') { '1' } else { '0' };
    let wrong = format!("{}{other}", &key[..key.len() - 1]);
    let path = "GET /api/at/1/state";
    for (why, status, start, headers) in [
        (
            "fine",
            200,
            path,
            vec![("Host", host), ("Cakrawala-Key", key)],
        ),
        (
            "from the board itself",
            200,
            path,
            vec![("Host", host), ("Cakrawala-Key", key), ("Origin", &own)],
        ),
        ("no key", 401, path, vec![("Host", host)]),
        (
            "a wrong key",
            401,
            path,
            vec![("Host", host), ("Cakrawala-Key", &wrong)],
        ),
        (
            "two keys",
            401,
            path,
            vec![
                ("Host", host),
                ("Cakrawala-Key", &wrong),
                ("Cakrawala-Key", key),
            ],
        ),
        (
            "a rebound name",
            403,
            path,
            vec![("Host", "evil.example"), ("Cakrawala-Key", key)],
        ),
        (
            "another name of this computer",
            403,
            path,
            vec![("Host", &named), ("Cakrawala-Key", key)],
        ),
        (
            "two hosts",
            403,
            path,
            vec![
                ("Host", host),
                ("Host", "evil.example"),
                ("Cakrawala-Key", key),
            ],
        ),
        (
            "another page",
            403,
            path,
            vec![
                ("Host", host),
                ("Cakrawala-Key", key),
                ("Origin", "https://evil.example"),
            ],
        ),
        (
            "a page without rights",
            403,
            path,
            vec![("Host", host), ("Cakrawala-Key", key), ("Origin", "null")],
        ),
        (
            "a question of a browser before a call",
            403,
            "OPTIONS /api/at/1/run",
            vec![("Host", host), ("Origin", "https://evil.example")],
        ),
        ("the page itself", 200, "GET /", vec![("Host", host)]),
        (
            "the page by a rebound name",
            403,
            "GET /",
            vec![("Host", "evil.example")],
        ),
        (
            "a call that is not there",
            401,
            "GET /api/nothing",
            vec![("Host", host)],
        ),
    ] {
        let reply = board.raw(start, &headers, "");
        assert_eq!(reply.status, status, "{why}: {}", reply.text());
        assert!(
            !reply.head.contains("access-control"),
            "{why}: {}",
            reply.head
        );
        assert!(!reply.text().contains(key), "{why}");
        assert_eq!(
            reply.header("x-content-type-options"),
            Some("nosniff"),
            "{why}"
        );
        assert_eq!(
            reply.header("referrer-policy"),
            Some("no-referrer"),
            "{why}"
        );
        let policy = reply.header("content-security-policy").expect(why);
        assert!(policy.contains("default-src 'none'"), "{why}: {policy}");
        assert!(policy.contains("frame-ancestors 'none'"), "{why}: {policy}");
        assert!(!policy.contains("unsafe"), "{why}: {policy}");
    }
    for start in [
        format!("GET /api/at/1/state?key={key}"),
        format!("GET /api/at/1/state/{key}"),
    ] {
        let reply = board.raw(&start, &[("Host", host)], "");
        assert_eq!(reply.status, 401, "{start}");
    }

    // One byte too many, so that nothing is still on its way when the answer comes. Windows
    // would throw the answer away.
    let limit = 64 * 1024;
    let headers = [("Host", host), ("Cakrawala-Key", key)];
    for (length, status) in [(limit, 404), (limit + 1, 413)] {
        let around = "{\"step\":\"\"}".len();
        let long = format!("{{\"step\":\"{}\"}}", "a".repeat(length - around));
        assert_eq!(long.len(), length);
        let reply = board.raw("POST /api/at/1/run", &headers, &long);
        assert_eq!(reply.status, status, "{length} bytes");
    }
}

/// Anybody can get the page, because there is nothing of the project in it, and the browser
/// runs only the script that belongs to it.
#[test]
fn the_page_brings_everything_and_may_run_only_its_own_script() {
    let demo = small();
    let board = Board::start(&demo, false);
    let reply = board.raw("GET /", &[("Host", &board.host)], "");
    assert_eq!(reply.status, 200);
    let page = reply.text();
    assert!(page.contains("<div id=\"page\">"), "{page}");
    // Our code can have such words in a text. The policy below is about what it loads.
    let (before, script) = page.split_once("<script type=\"module\">").expect("ours");
    let (_, after) = script.rsplit_once("</script>").expect("its end");
    for part in [before, after] {
        assert!(!part.contains("<script"), "another script: {part}");
        assert!(
            !part.contains(" src=") && !part.contains(" href="),
            "it loads something else"
        );
    }
    assert!(!page.contains(&board.key));
    let policy = reply.header("content-security-policy").expect("a policy");
    assert!(
        !policy.contains("http"),
        "it can load from elsewhere: {policy}"
    );
    for what in ["script-src", "style-src"] {
        let rule = policy.split("; ").find(|rule| rule.starts_with(what));
        let rule = rule.unwrap_or_else(|| panic!("no {what}: {policy}"));
        let mut allowed = rule.split(' ').skip(1);
        assert!(allowed.all(|one| one.starts_with("'sha256-")), "{rule}");
    }
    let state = board.get("/api/at/1/state");
    let policy = state.header("content-security-policy").expect("a policy");
    assert!(!policy.contains("script-src"), "{policy}");
}

/// Without what differs from time to time.
fn grades(demo: &Demo) -> String {
    let ended = cakrawala(demo, &["preflight", "--all"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    ended.output
}

/// The grade, work and growth of each step on the board are those of `preflight --all`.
fn assert_same_grades(demo: &Demo, state: &Value) {
    let text = grades(demo);
    let mut lines = text.lines();
    let first = lines.nth(2).expect("the grade").trim();
    let overall = &state["overall"];
    let grade = overall["words"].as_str().expect("words");
    let growth = overall["growth"].as_str().unwrap_or("growth unknown");
    assert_eq!(first, format!("{grade} [{growth}]"), "{text}");
    let head = lines.nth(1).expect("the head");
    let place = |name: &str| {
        let place = head.find(name).expect(name);
        head[..place].chars().count()
    };
    let steps = state["steps"].as_array().expect("steps");
    for step in steps.iter().filter(|step| step["kind"] != "data") {
        let name = step["name"].as_str().expect("a name");
        let row = text.lines().find(|line| {
            let line = line.trim_start_matches([' ', '▲']);
            line.split(' ').next() == Some(name)
        });
        let row = row.unwrap_or_else(|| panic!("no {name}: {text}"));
        let cell = |column: &str| {
            let rest: String = row.chars().skip(place(column)).collect();
            rest.split("  ")
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let weight = &step["weight"];
        let shown = |field: &str| weight[field].as_str().unwrap_or("-").to_owned();
        assert_eq!(
            cell("weight"),
            weight["words"].as_str().unwrap_or("not known"),
            "{text}\n{step:#}"
        );
        assert_eq!(cell("work"), shown("work"), "{text}\n{step:#}");
        assert_eq!(cell("mostly"), shown("mostly"), "{text}\n{step:#}");
        let growth = step["growth"].as_str().unwrap_or("unknown");
        assert_eq!(cell("growth"), format!("[{growth}]"), "{text}\n{step:#}");
    }
}

/// What `status` says about each step, in one line without colours.
fn assert_same_standings(demo: &Demo, state: &Value) {
    let ended = cakrawala(demo, &["status"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    for line in ended.output.lines().skip(2) {
        let (name, rest) = line.trim().split_once(' ').expect("a name");
        let standing = &step(state, name)["standing"];
        let word = standing["word"].as_str().expect("a word");
        let more = standing["more"].as_str().expect("more");
        let shown = format!("{word} {more}");
        let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(words(&shown), words(rest), "{}", ended.output);
    }
}

#[test]
fn before_the_yes_it_says_what_it_can_and_nothing_runs() {
    let demo = cafe();
    let board = Board::start(&demo, false);
    let state = board.state();
    assert_eq!(state["name"], "demo");
    let check = cakrawala(&demo, &["check"], "", false).output;
    let names = check
        .lines()
        .skip(2)
        .filter_map(|line| line.split_whitespace().next());
    assert_eq!(state["order"], json!(names.collect::<Vec<_>>()));
    let question = &state["question"];
    assert_eq!(question["name"], "demo");
    assert_eq!(question["folder"], state["folder"]);
    let row = &question["rows"][0];
    assert_eq!(row["step"], "busiest");
    assert_eq!(
        row["words"],
        json!([{ "text": "python", "is": "command" }, { "text": "nodes/busiest.py", "is": "plain" }])
    );
    assert!(!question.to_string().contains("\\u001b"), "{question}");
    assert_same_grades(&demo, &state);
    for name in ["daily", "busiest", "many"] {
        assert_eq!(step(&state, name)["standing"]["is"], "asks_first");
    }
    assert_eq!(state["overall"]["would_run"], 3);

    let refused = board.post("/api/at/1/run", &json!({}));
    assert_eq!(refused.status, 409);
    assert_eq!(refused.json()["error"], "asks_first");
    assert!(!demo.home.path().join("environments").exists());

    // Its own data can be seen, because the question is not about it.
    let rows = board.get("/api/at/1/steps/sales/rows").json();
    assert_eq!(rows["rows"][0], json!(["2026-12-01", "3"]));
    assert!(!demo.folder.path().join(".cakrawala").exists());
}

/// The page is calm about what the next run answers, and not about what nobody can know.
#[test]
fn what_only_waits_for_a_run_says_so() {
    let demo = Demo::new(
        "[nodes.download]\nrun = [\"curl\", \"{output}\"]\ngives = \"parquet\"\n\
         [nodes.total]\ncode = \"total.sql\"\ninputs = [\"download\"]\n",
        &[("total.sql", "SELECT count(*) AS n FROM download")],
    );
    let state = Board::start(&demo, false).state();
    assert_eq!(state["mistakes"], Value::Null);
    assert_eq!(state["overall"]["unknown"], json!(["download", "total"]));
    let until = |name: &str| step(&state, name)["unknown"]["until"].clone();
    assert_eq!(until("download"), Value::Null);
    assert_eq!(until("total"), "inputs");
}

#[test]
fn a_yes_counts_only_for_the_question_that_was_shown() {
    let demo = cafe();
    let board = Board::start(&demo, false);
    let old = board.state()["question"]["id"].clone();
    let allow = |id: &Value| board.post("/api/at/1/allow", &json!({ "id": id }));
    assert_eq!(allow(&json!("something else")).status, 409);

    // Now it also wants the network.
    let file = demo.folder.path().join("cakrawala.toml");
    let text = std::fs::read_to_string(&file).expect("read");
    let more = text.replace(
        "code = \"nodes/busiest.py\"\n",
        "code = \"nodes/busiest.py\"\nallow = [\"network\"]\n",
    );
    assert_ne!(text, more);
    std::fs::write(&file, more).expect("write");
    let refused = allow(&old);
    assert_eq!(refused.status, 409, "{}", refused.text());
    assert_eq!(refused.json()["error"], "question_changed");
    let status = cakrawala(&demo, &["status"], "", false);
    assert_eq!(status.code, Some(1), "it is approved: {}", status.output);

    // The state has the new question already.
    let state = board.state();
    let new = &state["question"]["id"];
    assert_ne!(*new, old);
    let note = &state["question"]["rows"][0]["notes"][0][0];
    assert_eq!(
        *note,
        json!({ "text": "uses the network, also other programs here", "is": "notice" })
    );
    let allowed = allow(new);
    assert_eq!(allowed.status, 200, "{}", allowed.text());
    let state = board.state();
    assert_eq!(state["question"], Value::Null);
    assert_eq!(step(&state, "busiest")["standing"]["is"], "would_run");
    assert_same_standings(&demo, &state);
}

#[test]
fn a_run_gives_the_same_as_the_command_line() {
    let demo = cafe();
    let board = Board::start(&demo, true);
    let state = board.state();
    assert_eq!(state["overall"]["would_run"], 3);
    assert_same_standings(&demo, &state);
    assert_same_grades(&demo, &state);
    let mut changes = board.changes();
    let first = changes.next().expect("an event");
    assert_eq!(first.0, "state");

    board.run(&json!({}));
    // The page hears that it runs, and what is there afterwards, without asking.
    let mut heard_that_it_runs = false;
    let last = changes.find(|(name, data)| {
        // Both kinds say it. A quick run may only be in the first, which has everything.
        heard_that_it_runs |= data["run"].is_object();
        name == "state" && data["run"].is_null() && data["last_run"].is_object()
    });
    let (_, last) = last.expect("the state after the run");
    assert!(heard_that_it_runs);
    assert_eq!(step(&last, "many")["standing"]["is"], "up_to_date");

    let state = board.until("complete", |state| step(state, "many")["rows"].is_number());
    assert_eq!(state["overall"]["would_run"], 0);
    assert_eq!(state["last_run"]["is_good"], true);
    assert_same_standings(&demo, &state);
    assert_same_grades(&demo, &state);
    assert_eq!(step(&state, "sales")["rows"], 3);
    assert_eq!(step(&state, "daily")["rows"], 2);
    assert_eq!(step(&state, "many")["rows"], 500);
    let looks = json!([
        { "result": "day", "value": "Monday" },
        { "result": "drawing", "picture": "svg" },
    ]);
    assert_eq!(step(&state, "busiest")["looks"], looks);

    // Nothing is left to do for the command line.
    let ended = cakrawala(&demo, &["run"], "", false);
    let errors = &ended.errors;
    assert!(errors.contains("3 steps unchanged"), "{errors}");
    let ended = cakrawala(&demo, &["run", "--out", "many"], "", false);
    let expected: Vec<&str> = ended.output.lines().skip(1).collect();
    let mut found: Vec<String> = Vec::new();
    loop {
        let path = format!("/api/at/1/steps/many/rows?from={}&most=200", found.len());
        let page = board.get(&path).json();
        assert_eq!(page["all_rows"], 500);
        assert_eq!(page["columns"][0]["name"], "i");
        for row in page["rows"].as_array().expect("rows") {
            let cells = row.as_array().expect("cells").iter();
            let cells: Vec<&str> = cells.map(|cell| cell.as_str().expect("text")).collect();
            found.push(cells.join(","));
        }
        if page["has_more"] == false {
            break;
        }
    }
    assert_eq!(found, expected);
}

#[test]
fn the_parts_of_a_step_can_be_read() {
    let demo = cafe();
    let board = Board::start(&demo, true);
    let why = |name: &str| {
        let ended = cakrawala(&demo, &["why", name], "", false);
        let shown = board.get(&format!("/api/at/1/steps/{name}/why")).json();
        assert_eq!(shown["text"], ended.output.trim_end());
    };
    why("busiest");
    assert_eq!(
        board.get("/api/at/1/steps/busiest/log").json()["text"],
        Value::Null
    );
    board.run(&json!({ "step": "busiest" }));
    why("busiest");
    why("daily");
    let state = board.state();
    assert_eq!(step(&state, "daily")["standing"]["is"], "would_run");

    let code = board.get("/api/at/1/steps/busiest/code").json();
    assert_eq!(code["file"], "nodes/busiest.py");
    assert!(
        code["text"]
            .as_str()
            .expect("text")
            .contains("return 'Monday'")
    );
    let log = board.get("/api/at/1/steps/busiest/log").json();
    assert_eq!(log["text"], "looked at 2 days\n");
    let value = board.get("/api/at/1/steps/busiest/text?result=day").json();
    assert_eq!(value["text"], "Monday");
    assert_eq!(board.get("/api/at/1/steps/nobody/code").status, 404);
    assert_eq!(
        board
            .get("/api/at/1/steps/busiest/text?result=nothing")
            .status,
        404
    );
    // It has not run yet.
    assert_eq!(board.get("/api/at/1/steps/daily/rows").status, 404);
}

/// A result can be written by a stranger, so it gets no rights at all.
#[test]
fn a_page_as_a_result_is_locked_in() {
    let demo = cafe();
    let board = Board::start(&demo, true);
    board.run(&json!({ "step": "busiest" }));
    let assert_locked = |reply: &common::board::Reply| {
        assert_eq!(reply.status, 200, "{}", reply.text());
        let policy = reply.header("content-security-policy").expect("a policy");
        assert!(policy.starts_with("sandbox;"), "{policy}");
        assert!(policy.contains("default-src 'none'"), "{policy}");
        assert!(
            !policy.contains("allow-") && !policy.contains("http"),
            "{policy}"
        );
        assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
        assert!(!reply.head.contains("access-control"));
    };
    let page = board.get("/api/at/1/steps/busiest/file?result=page");
    assert_locked(&page);
    assert_eq!(page.text(), "<script>steal()</script>");
    let drawing = board.get("/api/at/1/steps/busiest/file?result=drawing");
    assert_locked(&drawing);
    assert_eq!(drawing.header("content-type"), Some("image/svg+xml"));

    // The page of the board takes out what could reach the network, and hands in the rest. A
    // frame cannot send the key, so it gets an address that works once.
    let headers = [("Host", &board.host[..]), ("Cakrawala-Key", &board.key)];
    let clean = format!("<p>clean</p>{}", " ".repeat(200_000));
    let ticket = board.raw("POST /api/page", &headers, &clean);
    let path = ticket.json()["path"].as_str().expect("a path").to_owned();
    assert!(!path.contains(&board.key));
    let start = format!("GET {path}");
    let elsewhere = board.raw(&start, &[("Host", "evil.example")], "");
    assert_eq!(elsewhere.status, 403);
    let shown = board.raw(&start, &[("Host", &board.host)], "");
    assert_locked(&shown);
    assert_eq!(
        shown.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(shown.text(), clean);
    let again = board.raw(&start, &[("Host", &board.host)], "");
    assert_eq!(again.status, 404);
    // Short, because Windows drops the answer to a long one that was not read to its end.
    let stranger = board.raw("POST /api/page", &[("Host", &board.host)], "<p>");
    assert_eq!(stranger.status, 401);
}

#[test]
fn mistakes_in_the_project_come_by_line() {
    let demo = small();
    let board = Board::start(&demo, false);
    let good = std::fs::read_to_string(demo.folder.path().join("cakrawala.toml")).expect("read");
    demo.write("cakrawala.toml", &good.replace("a.sql", "b.sql"));
    let state = board.post("/api/at/1/look", &json!({})).json();
    let check = cakrawala(&demo, &["check"], "", false);
    let mistake = &state["mistakes"][0];
    let line = format!(
        "{}:{}: {}",
        mistake["file"].as_str().expect("a file"),
        mistake["line"],
        mistake["message"].as_str().expect("a message")
    );
    assert!(check.errors.starts_with(&line), "{line}\n{}", check.errors);
    assert_eq!(state["steps"], Value::Null);
    let tab = &board.tabs()["tabs"][0];
    assert_eq!(
        (&tab["is"], &tab["mistakes"]),
        (&json!("mistakes"), &json!(1))
    );
    let refused = board.post("/api/at/1/run", &json!({}));
    assert_eq!(refused.json()["error"], "mistakes");

    demo.write("cakrawala.toml", &good);
    let state = board.post("/api/at/1/look", &json!({})).json();
    assert_eq!(state["mistakes"], Value::Null);
    assert_eq!(step(&state, "a")["standing"]["is"], "would_run");
}

#[test]
fn a_failed_step_says_why_and_what_needs_it_is_skipped() {
    let demo = only_sql(
        "[nodes.bad]\ncode = \"bad.sql\"\nsave = true\n[nodes.next]\ncode = \"next.sql\"\ninputs = [\"bad\"]\n",
        &[
            (
                "bad.sql",
                "SELECT CAST('x' || range AS INTEGER) AS n FROM range(3)",
            ),
            ("next.sql", "SELECT n FROM bad"),
        ],
    );
    let board = Board::start(&demo, false);
    let state = board.run(&json!({}));
    assert_eq!(state["last_run"]["is_good"], false);
    let bad = &step(&state, "bad")["standing"];
    assert_eq!(bad["is"], "failed");
    let message = bad["message"].as_str().expect("a message");
    assert!(message.contains("x0"), "{message}");
    let next = &step(&state, "next")["standing"];
    assert_eq!(
        (&next["is"], &next["more"]),
        (&json!("skipped"), &json!("needs bad"))
    );
}

/// Its question comes before anything runs, and an old answer does not count for it.
#[test]
fn an_extreme_step_is_asked_about_first() {
    let demo = Demo::new(
        "[nodes.daily]\ncode = \"daily.sql\"\n\
         [nodes.pairs]\ncode = \"pairs.sql\"\nsave = true\n\
         [nodes.report]\ncode = \"report.sql\"\ninputs = [\"pairs\"]\n",
        &[
            ("daily.sql", "SELECT 1 AS day"),
            ("pairs.sql", ENDLESS),
            ("report.sql", "SELECT n + 1 AS n FROM pairs"),
        ],
    );
    let board = Board::start(&demo, false);
    let first = board.post("/api/at/1/run", &json!({})).json();
    assert_eq!(first["started"], false);
    let asks = &first["asks"];
    assert_eq!(asks["steps"], json!(["pairs"]));
    assert_eq!(asks["has_rest"], true);
    let text = asks["text"].as_str().expect("a text");
    assert!(text.starts_with("pairs is extreme: "), "{text}");
    assert!(text.contains("report needs it."), "{text}");
    let state = board.state();
    assert_eq!(state["asks"], *asks);
    assert_eq!(step(&state, "daily")["standing"]["is"], "would_run");

    let old = json!({ "heavy": { "id": "old", "allow": true } });
    assert_eq!(board.post("/api/at/1/run", &old).json()["asks"], *asks);

    // With a no, the rest runs, as in the terminal.
    let state = board.run(&json!({ "heavy": { "id": asks["id"], "allow": false } }));
    assert_eq!(state["asks"], Value::Null);
    assert_eq!(step(&state, "daily")["standing"]["is"], "up_to_date");
    let pairs = &step(&state, "pairs")["standing"];
    assert_eq!(
        (&pairs["is"], &pairs["more"]),
        (&json!("not_run"), &json!("extreme, and you said no"))
    );
    assert_eq!(step(&state, "report")["standing"]["is"], "skipped");

    // With a yes, it starts.
    let asks = board
        .post("/api/at/1/run", &json!({ "step": "pairs" }))
        .json()["asks"]
        .clone();
    // The row of tabs says that it waits for an answer, until nobody wants to give one.
    assert_eq!(board.tabs()["tabs"][0]["is"], "asks");
    for (id, left) in [(json!("other"), "asks"), (asks["id"].clone(), "")] {
        let reply = board.post("/api/at/1/dismiss", &json!({ "id": id }));
        assert_eq!(reply.status, 200, "{}", reply.text());
        assert_eq!(board.tabs()["tabs"][0]["is"].as_str().unwrap_or(""), left);
    }
    assert_eq!(board.state()["asks"], Value::Null);
    // Alone, there is nothing that could run without it.
    assert_eq!(asks["has_rest"], false);
    let yes = json!({ "step": "pairs", "heavy": { "id": asks["id"], "allow": true } });
    assert_eq!(
        board.post("/api/at/1/run", &yes).json(),
        json!({ "started": true })
    );
    board.until("running", |state| {
        step(state, "pairs")["standing"]["is"] == "running"
    });
    assert_eq!(board.post("/api/at/1/stop", &json!({})).status, 200);
    let state = board.until("stopped", |state| state["run"].is_null());
    assert_eq!(state["last_run"]["was_stopped"], true);
    assert_eq!(
        step(&state, "pairs")["standing"]["more"],
        "was stopped last time"
    );
}

/// A program that goes on for ever, with another one that it started.
fn endless_program() -> Demo {
    let step = endless();
    let nodes = format!("[nodes.a]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run);
    Demo::new(&nodes, &[step.file])
}

fn start_endless(demo: &Demo) -> Board {
    let board = Board::start(demo, true);
    let started = board.post("/api/at/1/run", &json!({}));
    assert_eq!(started.status, 200, "{}", started.text());
    let beats = demo.folder.path().join("beats");
    board.until("beating", |_| beats.exists());
    board
}

#[test]
fn a_second_run_is_refused_and_stop_ends_the_programs() {
    let demo = endless_program();
    let board = start_endless(&demo);
    let state = board.state();
    assert_eq!(state["run"]["has_started"], true);
    assert_eq!(step(&state, "a")["standing"]["is"], "running");
    let second = board.post("/api/at/1/run", &json!({}));
    assert_eq!(
        (second.status, &second.json()["error"]),
        (409, &json!("busy"))
    );

    // A page that is closed stops nothing.
    let mut changes = board.changes();
    assert!(changes.next().is_some());
    drop(changes);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(step(&board.state(), "a")["standing"]["is"], "running");

    assert_eq!(board.post("/api/at/1/stop", &json!({})).status, 200);
    let state = board.until("stopped", |state| state["run"].is_null());
    assert_eq!(step(&state, "a")["standing"]["is"], "would_run");
    assert_nothing_beats(&demo);
    assert_eq!(board.post("/api/at/1/stop", &json!({})).status, 409);
}

/// The server itself works in that folder too, so this looks at what the program writes.
fn assert_nothing_beats(demo: &Demo) {
    let size = || {
        demo.folder
            .path()
            .join("beats")
            .metadata()
            .map_or(0, |beats| beats.len())
    };
    let before = size();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(size(), before, "it still runs");
}

#[cfg(unix)]
#[test]
fn ending_the_program_leaves_nothing_behind() {
    let demo = endless_program();
    assert_eq!(start_endless(&demo).interrupt(), Some(0));
    assert_no_process(demo.folder.path());

    // Also if it cannot do anything itself any more.
    std::fs::remove_file(demo.folder.path().join("beats")).expect("delete");
    drop(start_endless(&demo));
    assert_no_process(demo.folder.path());
}

/// A yes for what an agent wrote needs a terminal.
#[test]
fn a_branch_has_no_board() {
    let demo = small();
    for file in ["cakrawala.toml", "a.sql"] {
        let text = std::fs::read_to_string(demo.folder.path().join(file)).expect("read");
        demo.write(&format!(".cakrawala/branches/b/{file}"), &text);
    }
    let ended = cakrawala(
        &demo,
        &["board", "--no-open", ".cakrawala/branches/b"],
        "",
        false,
    );
    assert_eq!(ended.code, Some(1), "{}", ended.output);
    assert!(
        ended.errors.contains("a branch of an agent"),
        "{}",
        ended.errors
    );
}

/// Nobody gets to see what a stranger's project points at before the yes.
#[cfg(unix)]
#[test]
fn what_is_outside_or_hidden_stays_closed_before_the_yes() {
    let outside = tempfile::tempdir().expect("folder");
    std::fs::write(outside.path().join("own.csv"), "a\nsecret\n").expect("write");
    let demo = Demo::new(
        "[nodes.link]\ndata = \"link.csv\"\n[nodes.dot]\ndata = \".dot.csv\"\n\
         [nodes.x]\ncode = \"x.sql\"\ninputs = [\"link\", \"dot\"]\n",
        &[
            (".dot.csv", "a\nsecret\n"),
            ("x.sql", "SELECT * FROM link UNION ALL FROM dot"),
        ],
    );
    let link = demo.folder.path().join("link.csv");
    std::os::unix::fs::symlink(outside.path().join("own.csv"), link).expect("link");
    let board = Board::start(&demo, false);
    for name in ["link", "dot"] {
        let reply = board.get(&format!("/api/at/1/steps/{name}/rows"));
        assert_eq!(reply.status, 409, "{name}: {}", reply.text());
    }
    assert!(!board.state().to_string().contains("secret"));
}

/// The page can show each result as soon as it is there, and names only what is missing.
#[test]
fn while_others_run_the_finished_steps_are_there() {
    let program = endless();
    let nodes = format!(
        "[nodes.first]\ncode = \"first.sql\"\nsave = true\n\
         [nodes.slow]\n{FREE}run = [{}]\ngives = \"csv\"\n\
         [nodes.last]\ncode = \"last.sql\"\ninputs = [\"first\", \"slow\"]\n",
        program.run
    );
    let files = [
        program.file,
        ("first.sql", "SELECT 7 AS n"),
        ("last.sql", "SELECT n FROM first, slow"),
    ];
    let demo = Demo::new(&nodes, &files);
    let board = Board::start(&demo, true);
    assert_eq!(board.post("/api/at/1/run", &json!({})).status, 200);
    let state = board.until("there", |state| !step_looks(state, "first").is_empty());
    assert_eq!(step(&state, "slow")["standing"]["is"], "running");
    let first = step(&state, "first");
    assert_eq!(first["results"][0]["is_there"], true);
    assert_eq!(
        first["looks"],
        json!([{ "result": "output", "value": "7", "type": "INTEGER" }])
    );
    let rows = board.get("/api/at/1/steps/first/rows").json();
    assert_eq!(rows["rows"], json!([["7"]]));
    let last = &step(&state, "last")["standing"];
    assert_eq!(
        (&last["is"], &last["more"]),
        (&json!("waiting"), &json!("slow"))
    );
}

fn step_looks<'a>(state: &'a Value, name: &str) -> &'a [Value] {
    step(state, name)["looks"]
        .as_array()
        .map_or(&[], Vec::as_slice)
}

#[test]
fn every_field_is_always_there() {
    let demo = cafe();
    let board = Board::start(&demo, false);
    let fields = |value: &Value| -> Vec<String> {
        value
            .as_object()
            .expect("an object")
            .keys()
            .cloned()
            .collect()
    };
    let state = board.state();
    assert_eq!(fields(step(&state, "sales")), fields(step(&state, "daily")));
    demo.write("nodes/daily.sql", "SELEC");
    let broken = board.post("/api/at/1/look", &json!({})).json();
    assert!(broken["mistakes"][0]["line"].is_number(), "{broken}");
    assert_eq!(fields(&broken), fields(&state));
}

/// Long enough for the board to look, and to see that nothing changed.
const A_WHILE: std::time::Duration = std::time::Duration::from_millis(2500);

/// Waits until the board looked by itself. No test asks for a look here.
fn until_seen(board: &Board, what: &str, is_so: impl Fn(&Value) -> bool) -> Value {
    let since = std::time::Instant::now();
    let state = board.until(what, is_so);
    eprintln!("{what}: after {:?}", since.elapsed());
    state
}

#[test]
fn changes_from_another_editor_show_by_themselves() {
    let demo = only_sql(
        "[nodes.sales]\ndata = \"sales.csv\"\n[nodes.a]\ncode = \"a.sql\"\ninputs = [\"sales\"]\n",
        &[("a.sql", "SELECT * FROM sales"), ("sales.csv", "n\n1\n")],
    );
    let board = Board::start(&demo, false);
    let manifest =
        std::fs::read_to_string(demo.folder.path().join("cakrawala.toml")).expect("read");
    let is = |name: &'static str, is: &'static str| {
        move |state: &Value| step(state, name)["standing"]["is"] == is
    };
    board.run(&json!({ "step": null }));
    board.until("run", is("a", "up_to_date"));

    demo.write("a.sql", "SELECT n + 1 AS n FROM sales");
    until_seen(&board, "new code", is("a", "would_run"));
    demo.write("a.sql", "SELECT * FROM sales");
    until_seen(&board, "the old code", is("a", "up_to_date"));
    demo.write("sales.csv", "n\n1\n2\n3\n");
    until_seen(&board, "new data", |state| {
        is("a", "would_run")(state) && step(state, "sales")["rows"] == 3
    });

    demo.write("a.sql", "SELEC");
    until_seen(&board, "a mistake", |state| !state["mistakes"].is_null());
    demo.write("a.sql", "SELECT 1 AS n FROM sales");
    until_seen(&board, "no mistake", |state| state["mistakes"].is_null());

    let more = format!("{manifest}[nodes.b]\ncode = \"b.sql\"\n");
    demo.write("cakrawala.toml", &more);
    until_seen(&board, "a missing file", |state| {
        !state["mistakes"].is_null()
    });
    // Nothing but this file changes now, and it was never there.
    demo.write("b.sql", "SELECT 2 AS n");
    let state = until_seen(&board, "a new step", |state| state["mistakes"].is_null());
    assert_eq!(state["steps"].as_array().map(Vec::len), Some(3));

    // None of this ran anything, and a quiet project is left alone.
    let state = board.until("rest", |state| state["run"].is_null());
    assert_eq!(state["last_run"], Value::Null);
    std::thread::sleep(A_WHILE);
    assert_eq!(board.state()["looks"], state["looks"]);
}

#[test]
fn a_changed_project_asks_again_and_a_run_goes_on() {
    let demo = endless_program();
    let board = start_endless(&demo);
    let good = std::fs::read_to_string(demo.folder.path().join("cakrawala.toml")).expect("read");
    demo.write("cakrawala.toml", "[project");
    let state = until_seen(&board, "a mistake", |state| !state["mistakes"].is_null());
    assert!(!state["run"].is_null(), "{state:#}");
    demo.write("cakrawala.toml", &good);
    let state = until_seen(&board, "no mistake", |state| state["mistakes"].is_null());
    assert!(!state["run"].is_null(), "{state:#}");
    assert_eq!(board.post("/api/at/1/stop", &json!({})).status, 200);
    board.until("stopped", |state| state["run"].is_null());
}

#[test]
fn places_are_kept_in_small_files_and_come_back() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\n[nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n",
        &[("a.sql", "SELECT 1 AS n"), ("b.sql", "SELECT * FROM a")],
    );
    let layout = demo.folder.path().join("layout");
    let board = Board::start(&demo, false);
    assert_eq!(board.state()["places"], json!({}));
    assert!(!layout.exists());

    let cards = json!({ "cards": { "b": { "after": "a", "by": [4, -3] } } });
    assert_eq!(board.post("/api/at/1/places", &cards).status, 200);
    let text = std::fs::read_to_string(layout.join("b.toml")).expect("a file");
    assert_eq!(text, "after = \"a\"\nby = [4, -3]\n");
    let place = json!({ "b": { "after": "a", "before": null, "by": [4.0, -3.0] } });
    assert_eq!(board.state()["places"], place);
    drop(board);

    let board = Board::start(&demo, false);
    let looks = board.until("seen", |state| state["places"] == place)["looks"].clone();
    // Somebody else moves it, and nothing else is looked at for that.
    demo.write("layout/b.toml", "after = \"a\"\nby = [9, 0]\n");
    let state = until_seen(&board, "another place", |state| {
        state["places"]["b"]["by"] == json!([9.0, 0.0])
    });
    assert_eq!(state["looks"], looks);

    // A file that Git could not merge changes nothing else, and says so.
    demo.write("layout/b.toml", "<<<<<<< ours\nby = [1, 1]\n=======\n");
    let state = until_seen(&board, "a problem", |state| state["warnings"] != json!([]));
    assert_eq!(state["warnings"][0]["file"], "layout/b.toml");
    assert_eq!(state["places"], json!({}));
    assert_eq!(state["mistakes"], Value::Null);

    let none = json!({ "cards": { "a": null, "b": null } });
    assert_eq!(board.post("/api/at/1/places", &none).status, 200);
    assert_eq!(board.state()["warnings"], json!([]));
    assert!(!layout.exists());
}

#[test]
fn places_are_only_written_for_cards_and_only_in_their_folder() {
    let demo = small();
    let board = Board::start(&demo, false);
    board.state();
    let place = |name: &str, place: Value| {
        board.post("/api/at/1/places", &json!({ "cards": { name: place } }))
    };
    let good = json!({ "by": [1, 1] });
    assert_eq!(place("../a", good.clone()).json()["error"], "no_step");
    assert_eq!(place("nobody", good.clone()).json()["error"], "no_step");
    let bad = json!({ "after": "x\"\nby = 1", "by": [1, 1] });
    assert_eq!(place("a", bad).json()["error"], "trouble");
    let far = json!({ "by": [1e12, 1] });
    assert_eq!(place("a", far).json()["error"], "trouble");
    assert_eq!(place("a", json!({ "by": [1, 1], "x": 1 })).status, 422);
    assert!(!demo.folder.path().join("layout").exists());

    // A link could lead out of the project.
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().expect("folder");
        std::os::unix::fs::symlink(outside.path(), demo.folder.path().join("layout"))
            .expect("link");
        assert_eq!(place("a", good.clone()).json()["error"], "trouble");
        assert_eq!(std::fs::read_dir(outside.path()).expect("read").count(), 0);
        let state = until_seen(&board, "a problem", |state| state["warnings"] != json!([]));
        assert_eq!(state["warnings"][0]["file"], "layout");
        std::fs::remove_file(demo.folder.path().join("layout")).expect("delete");
    }
    assert_eq!(place("a", good).status, 200);
}

/// The choice of a way, and a step that takes what one of the two ways gives.
const WAYS: &str = "[nodes.a]\ncode = \"a.sql\"\n\
    [nodes.is_big]\ncode = \"big.sql\"\ngives = \"choice\"\ninputs = [\"a\"]\n\
    [nodes.one]\ncode = \"a.sql\"\nafter = [\"is_big.yes\"]\n\
    [nodes.two]\ncode = \"a.sql\"\nafter = [\"is_big.no\", \"a\"]\n\
    [nodes.b]\ncode = \"b.sql\"\ninputs = { rows = [\"one\", \"two\"] }\n";

fn ways() -> Demo {
    only_sql(
        WAYS,
        &[
            ("a.sql", "SELECT 1 AS n"),
            ("big.sql", "SELECT n > 0 AS yes FROM a"),
            ("b.sql", "SELECT * FROM rows"),
            ("charts/sum.toml", "table = \"b\"\n"),
        ],
    )
}

fn wire(from: [Option<&str>; 2], to: &str, input: Option<&str>, answer: Option<&str>) -> Value {
    let [from, result] = from;
    json!({ "from": from, "result": result, "to": to, "input": input, "answer": answer })
}

/// Of a wire from the only result of a step.
fn into(from: &str, to: &str, input: Option<&str>) -> Value {
    wire([Some(from), Some("output")], to, input, None)
}

fn colour(board: &Board, wire: &Value, colour: Option<&str>) -> Reply {
    board.post(
        "/api/at/1/wires",
        &json!({ "wire": wire, "colour": colour }),
    )
}

/// The wires of the state that have a colour, by where they begin and end.
fn coloured(state: &Value) -> Vec<String> {
    let all = state["wire_colours"].as_array().expect("a list").iter();
    let said = all.map(|one| {
        let [from, to, colour] = ["from", "to", "colour"].map(|key| one[key].as_str());
        [from, to, colour].map(Option::unwrap_or_default).join(" ")
    });
    let mut said: Vec<String> = said.collect();
    said.sort();
    said
}

fn colour_files(demo: &Demo) -> Vec<String> {
    let folder = std::fs::read_dir(demo.folder.path().join("layout"));
    let files = folder.into_iter().flatten().map(|file| {
        let name = file.expect("a file").file_name();
        name.into_string().expect("a name")
    });
    let mut files: Vec<String> = files.filter(|name| name.starts_with("wire-")).collect();
    files.sort();
    files
}

#[test]
fn a_wire_of_every_kind_can_have_a_colour() {
    let demo = ways();
    let board = Board::start(&demo, true);
    let state = until_seen(&board, "the chart", |state| {
        state["charts"].as_array().map(Vec::len) == Some(1) && state["steps"].is_array()
    });
    assert_eq!(state["wire_colours"], json!([]));
    assert_eq!(
        (
            state["mistakes"].clone(),
            state["charts"][0]["mistake"].clone()
        ),
        (Value::Null, Value::Null)
    );
    let standings = |state: &Value| {
        let steps = state["steps"].as_array().expect("steps").iter();
        steps
            .map(|step| step["standing"].clone())
            .collect::<Vec<_>>()
    };
    let before = standings(&state);
    std::thread::sleep(A_WHILE);
    let looks = board.state()["looks"].clone();
    assert_eq!(before.len(), 5);

    let all = [
        (into("a", "is_big", Some("a")), "blue"),
        // Both lead into the same input.
        (into("one", "b", Some("rows")), "teal"),
        (into("two", "b", Some("rows")), "purple"),
        (
            wire([Some("is_big"), None], "one", None, Some("yes")),
            "pink",
        ),
        (
            wire([Some("is_big"), None], "two", None, Some("no")),
            "orange",
        ),
        // It only waits.
        (wire([Some("a"), None], "two", None, None), "teal"),
        (into("b", "chart-sum", None), "pink"),
    ];
    let mut placed = 0;
    for (wire, one) in &all {
        let answer = colour(&board, wire, Some(one));
        assert_eq!(answer.status, 200, "{wire}: {}", answer.text());
        let next = answer.json()["placed"].as_u64().expect("a number");
        assert!(next > placed);
        placed = next;
    }
    let state = board.state();
    assert_eq!(state["placed"].as_u64(), Some(placed));
    for (wire, one) in &all {
        let mut said = wire.clone();
        said["colour"] = json!(one);
        let known = state["wire_colours"].as_array().expect("a list");
        assert!(known.contains(&said), "{said}");
        // The launcher finds them among its wires.
        let wires = state["wires"].as_array().expect("wires");
        assert!(wires.contains(wire) || wire["to"] == "chart-sum", "{wire}");
    }
    assert_eq!(
        colour_files(&demo),
        [
            "wire-b-rows-one-output.toml",
            "wire-b-rows-two-output.toml",
            "wire-chart-sum--b-output.toml",
            "wire-is_big-a-a-output.toml",
            "wire-one--is_big-yes.toml",
            "wire-two--a.toml",
            "wire-two--is_big-no.toml",
        ]
    );
    let text = |file: &str| std::fs::read_to_string(demo.folder.path().join("layout").join(file));
    assert_eq!(
        text("wire-b-rows-one-output.toml").expect("a file"),
        "from = \"one.output\"\ncolour = \"teal\"\n"
    );
    // Nothing is out of date because of it, and nothing was looked at again.
    std::thread::sleep(A_WHILE);
    let state = board.state();
    assert_eq!((standings(&state), &state["looks"]), (before, &looks));

    for (wire, _) in &all {
        assert_eq!(colour(&board, wire, None).status, 200, "{wire}");
    }
    // Once more is no mistake.
    assert_eq!(colour(&board, &all[0].0, None).status, 200);
    assert_eq!(board.state()["wire_colours"], json!([]));
    assert!(!demo.folder.path().join("layout").exists());
}

#[test]
fn colours_come_back_and_broken_ones_say_so() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\n[nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n",
        &[
            ("a.sql", "SELECT 1 AS n"),
            ("b.sql", "SELECT * FROM a"),
            (
                "layout/wire-b-a-a-output.toml",
                "from = \"a.output\"\ncolour = \"teal\"\n",
            ),
            // Not of a wire that is there.
            ("layout/wire-b-a-z-output.toml", "?"),
        ],
    );
    let file = "layout/wire-b-a-a-output.toml";
    let board = Board::start(&demo, false);
    let state = board.until("seen", |state| state["steps"].is_array());
    assert_eq!(
        (coloured(&state), &state["warnings"]),
        (vec!["a b teal".to_owned()], &json!([]))
    );
    std::thread::sleep(A_WHILE);
    let looks = board.state()["looks"].clone();
    // Somebody else picks another one, and nothing else is looked at for that.
    demo.write(file, "from = \"a.output\"\ncolour = \"orange\"\n");
    let state = until_seen(&board, "another colour", |state| {
        coloured(state) == ["a b orange"]
    });
    assert_eq!(state["looks"], looks);
    // The file belongs to a wire that came from elsewhere.
    demo.write(file, "from = \"z.output\"\ncolour = \"orange\"\n");
    let state = until_seen(&board, "no colour", |state| coloured(state).is_empty());
    assert_eq!(state["warnings"], json!([]));

    for broken in ["<<<<<<< ours\n", "from = \"a.output\"\ncolour = \"red\"\n"] {
        demo.write(file, broken);
        let state = until_seen(&board, "a problem", |state| state["warnings"] != json!([]));
        assert_eq!(state["warnings"][0]["file"], file);
        assert_eq!(
            (coloured(&state), &state["mistakes"]),
            (Vec::new(), &Value::Null)
        );
        demo.write(file, "from = \"a.output\"\ncolour = \"blue\"\n");
        until_seen(&board, "no problem", |state| state["warnings"] == json!([]));
    }
    demo.write(file, "?");
    until_seen(&board, "a problem", |state| state["warnings"] != json!([]));
    assert_eq!(
        colour(&board, &into("a", "b", Some("a")), Some("pink")).status,
        200
    );
    let state = board.state();
    assert_eq!(
        (coloured(&state), &state["warnings"]),
        (vec!["a b pink".to_owned()], &json!([]))
    );
}

#[test]
fn colours_are_only_written_for_wires_and_only_in_their_folder() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\n[nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n",
        &[("a.sql", "SELECT 1 AS n"), ("b.sql", "SELECT * FROM a")],
    );
    let board = Board::start(&demo, false);
    board.until("seen", |state| state["steps"].is_array());
    let good = into("a", "b", Some("a"));
    for odd in [
        into("../a", "b", Some("a")),
        into("a", "../b", Some("a")),
        into("a", "b", Some("../a")),
        into("a", "b", Some("c")),
        into("b", "a", Some("a")),
        into("a", "b", None),
        wire([Some("a"), None], "b", Some("a"), None),
    ] {
        let answer = colour(&board, &odd, Some("teal"));
        assert_eq!(
            (answer.status, answer.json()["error"].as_str()),
            (409, Some("no_wire")),
            "{odd}"
        );
        assert_eq!(colour(&board, &odd, None).status, 409, "{odd}");
    }
    assert_eq!(colour(&board, &good, Some("red")).status, 422);
    let post = |body: Value| board.post("/api/at/1/wires", &body).status;
    assert_eq!(post(json!({ "wire": good })), 422);
    assert_eq!(post(json!({ "wire": good, "colour": "teal", "x": 1 })), 422);
    assert!(!demo.folder.path().join("layout").exists());

    // A link could lead out of the project.
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().expect("folder");
        std::os::unix::fs::symlink(outside.path(), demo.folder.path().join("layout"))
            .expect("link");
        assert_eq!(
            colour(&board, &good, Some("teal")).json()["error"],
            "trouble"
        );
        assert_eq!(std::fs::read_dir(outside.path()).expect("read").count(), 0);
        std::fs::remove_file(demo.folder.path().join("layout")).expect("delete");
    }
    assert_eq!(colour(&board, &good, Some("teal")).status, 200);
}

#[test]
fn colours_follow_what_somebody_changes_on_the_board() {
    let demo = ways();
    let board = Board::start(&demo, false);
    let state = until_seen(&board, "the chart", |state| {
        state["charts"].as_array().map(Vec::len) == Some(1) && state["steps"].is_array()
    });
    let version = state["charts"][0]["version"].clone();
    for (wire, one) in [
        (into("one", "b", Some("rows")), "teal"),
        (into("two", "b", Some("rows")), "purple"),
        (
            wire([Some("is_big"), None], "two", None, Some("no")),
            "orange",
        ),
        (into("b", "chart-sum", None), "pink"),
    ] {
        assert_eq!(colour(&board, &wire, Some(one)).status, 200);
    }
    let change = |new: Value| {
        let answer = board.post("/api/at/1/change", &json!({ "change": new }));
        assert_eq!(answer.status, 200, "{new}: {}", answer.text());
        answer.json()["undo"].clone()
    };
    let undo = |id: &Value| {
        let answer = board.post("/api/at/1/undo", &json!({ "id": id }));
        assert_eq!(answer.status, 200, "{}", answer.text());
    };
    let shows = |what: &str, all: &[&str]| {
        until_seen(&board, what, |state| coloured(state) == all);
    };
    shows(
        "all",
        &[
            "b chart-sum pink",
            "is_big two orange",
            "one b teal",
            "two b purple",
        ],
    );

    // One of two wires into the same input goes, and comes back.
    let from = json!({ "step": "two", "result": "output" });
    let id = change(json!({ "do": "disconnect", "step": "b", "input": "rows", "from": from }));
    shows(
        "one less",
        &["b chart-sum pink", "is_big two orange", "one b teal"],
    );
    assert!(!colour_files(&demo).contains(&"wire-b-rows-two-output.toml".to_owned()));
    undo(&id);
    shows(
        "it again",
        &[
            "b chart-sum pink",
            "is_big two orange",
            "one b teal",
            "two b purple",
        ],
    );

    // The chart goes, and its step gets another name in the meantime.
    let delete = json!({ "change": { "do": "delete", "chart": "sum", "version": version } });
    let gone = board.post("/api/at/1/charts", &delete);
    assert_eq!(gone.status, 200, "{}", gone.text());
    shows(
        "no chart",
        &["is_big two orange", "one b teal", "two b purple"],
    );
    change(json!({ "do": "rename", "step": "b", "name": "best" }));
    undo(&gone.json()["undo"]);
    let all = [
        "best chart-sum pink",
        "is_big two orange",
        "one best teal",
        "two best purple",
    ];
    shows("the new name", &all);

    change(json!({ "do": "rename", "step": "is_big", "name": "large" }));
    // The input has only one start after this, so the other wire is gone.
    let from = json!({ "step": "one" });
    demo.write("b.sql", "SELECT 1 AS n");
    change(
        json!({ "do": "input", "step": "best", "input": "rows", "name": "those", "from": from }),
    );
    shows(
        "another input",
        &["best chart-sum pink", "large two orange", "one best teal"],
    );
    assert_eq!(
        colour_files(&demo),
        [
            "wire-best-those-one-output.toml",
            "wire-chart-sum--best-output.toml",
            "wire-two--large-no.toml",
        ]
    );

    // A step takes the colours along, and an earlier one leaves nothing to a new one.
    let id = change(json!({ "do": "delete", "step": "two" }));
    shows("no step", &["best chart-sum pink", "one best teal"]);
    undo(&id);
    shows(
        "the step",
        &["best chart-sum pink", "large two orange", "one best teal"],
    );
    change(json!({ "do": "delete", "step": "two" }));
    shows("no step again", &["best chart-sum pink", "one best teal"]);
    demo.write(
        "layout/wire-two--large-no.toml",
        "from = \"large.no\"\ncolour = \"blue\"\n",
    );
    let from = json!({ "step": "large", "result": "no" });
    change(json!({ "do": "add_step", "name": "two", "kind": "sql", "from": from }));
    let state = until_seen(&board, "a new step", |state| {
        state["order"]
            .as_array()
            .is_some_and(|all| all.contains(&json!("two")))
    });
    assert_eq!(coloured(&state), ["best chart-sum pink", "one best teal"]);
}

/// The board looks at the project only now and then, but a click can come right after a change.
#[test]
fn a_colour_for_a_wire_that_just_went_is_refused_and_everything_can_come_back() {
    let demo = ways();
    let board = Board::start(&demo, false);
    until_seen(&board, "the chart", |state| {
        state["charts"].as_array().map(Vec::len) == Some(1) && state["steps"].is_array()
    });
    let gone = into("two", "b", Some("rows"));
    assert_eq!(colour(&board, &gone, Some("teal")).status, 200);
    let from = json!({ "step": "two", "result": "output" });
    let cut = json!({ "do": "disconnect", "step": "b", "input": "rows", "from": from });
    let deleted = board.post("/api/at/1/change", &json!({ "change": cut }));
    assert_eq!(deleted.status, 200, "{}", deleted.text());
    let answer = colour(&board, &gone, Some("pink"));
    assert_eq!(answer.json()["error"], "no_wire", "{}", answer.text());
    assert_eq!(colour_files(&demo), Vec::<String>::new());
    let id = deleted.json()["undo"].clone();
    let back = board.post("/api/at/1/undo", &json!({ "id": id }));
    assert_eq!(back.status, 200, "{}", back.text());
    until_seen(&board, "it again", |state| {
        coloured(state) == ["two b teal"]
    });
}

/// Later it can show the first one again, and that is a new wire.
#[test]
fn a_chart_that_shows_something_else_keeps_no_colour_of_a_wire_that_went() {
    let demo = ways();
    let board = Board::start(&demo, false);
    let state = until_seen(&board, "the chart", |state| {
        state["charts"].as_array().map(Vec::len) == Some(1) && state["steps"].is_array()
    });
    let version = state["charts"][0]["version"].clone();
    assert_eq!(
        colour(&board, &into("b", "chart-sum", None), Some("teal")).status,
        200
    );
    let shows = json!({ "table": "a" });
    let set =
        json!({ "change": { "do": "set", "chart": "sum", "version": version, "shows": shows } });
    let answer = board.post("/api/at/1/charts", &set);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(colour_files(&demo), Vec::<String>::new());
}

/// A yes that cannot be looked up is no yes. Then nobody knows what the project wants, so
/// nothing that it points at is shown.
#[test]
fn without_a_look_at_the_yes_no_data_is_shown() {
    let demo = only_sql(
        "[nodes.dot]\ndata = \".dot.csv\"\n[nodes.x]\ncode = \"x.sql\"\ninputs = [\"dot\"]\n",
        &[(".dot.csv", "a\nsecret\n"), ("x.sql", "SELECT * FROM dot")],
    );
    let board = Board::start(&demo, true);
    assert_eq!(board.get("/api/at/1/steps/dot/rows").status, 200);
    drop(board);
    for file in std::fs::read_dir(demo.home.path().join("approved")).expect("approvals") {
        let file = file.expect("a file").path();
        std::fs::remove_file(&file).expect("delete");
        std::fs::create_dir(&file).expect("in its place");
    }
    let ours = demo.folder.path().join(".cakrawala");
    if ours.exists() {
        std::fs::remove_dir_all(&ours).expect("delete");
    }
    let board = Board::start(&demo, false);
    let state = board.state();
    assert!(state["trouble"].is_string(), "{state:#}");
    let reply = board.get("/api/at/1/steps/dot/rows");
    assert_eq!(reply.status, 409, "{}", reply.text());
    for ask in ["rows", "csv", "copy"] {
        let path = format!("/api/at/1/steps/dot/{ask}");
        let reply = board.post(&path, &json!({ "sift": {} }));
        assert_eq!(reply.status, 409, "{ask}: {}", reply.text());
    }
    // There is no question that a yes could answer.
    for part in ["log", "why"] {
        let reply = board.get(&format!("/api/at/1/steps/x/{part}"));
        assert_eq!(reply.status, 409, "{part}: {}", reply.text());
        assert_eq!(reply.json()["error"], "trouble", "{part}");
    }
    assert_eq!(
        board.post("/api/at/1/run", &json!({ "step": "x" })).status,
        409
    );
    assert!(!ours.exists());
    // The cards are filled a moment later.
    std::thread::sleep(A_WHILE);
    assert!(!board.state().to_string().contains("secret"));
}

/// The board notices a saved file a moment later. A run that began in between knew it already.
#[test]
fn what_a_run_said_stays_when_the_board_notices_a_file_that_it_had() {
    let demo = only_sql(
        "[nodes.pairs]\ncode = \"pairs.sql\"\nsave = true\n",
        &[("pairs.sql", ENDLESS)],
    );
    let board = Board::start(&demo, false);
    board.state();
    demo.write("pairs.sql", &format!("{ENDLESS} -- once more"));
    let asks = board.post("/api/at/1/run", &json!({})).json()["asks"].clone();
    assert_eq!(asks["steps"], json!(["pairs"]));
    std::thread::sleep(A_WHILE);
    assert_eq!(board.state()["asks"], asks);

    // What was said about older files is gone.
    demo.write("pairs.sql", "SELECT 1 AS n");
    until_seen(&board, "new code", |state| state["asks"].is_null());
}

#[test]
fn what_happens_in_a_terminal_shows_too() {
    let demo = small();
    let board = Board::start(&demo, false);
    let is = |is: &'static str| move |state: &Value| step(state, "a")["standing"]["is"] == is;
    board.until("seen", is("would_run"));
    let ran = cakrawala(&demo, &["run"], "", false);
    assert_eq!(ran.code, Some(0), "{}", ran.errors);
    until_seen(&board, "a run", is("up_to_date"));

    // A run of its own was looked at already.
    demo.write("a.sql", "SELECT 2 AS n");
    until_seen(&board, "new code", is("would_run"));
    let state = board.run(&json!({}));
    std::thread::sleep(A_WHILE);
    let later = board.state();
    assert_eq!(later["looks"], state["looks"]);
    assert_eq!(later["last_run"], state["last_run"]);
}

#[test]
fn a_yes_in_a_terminal_shows_too() {
    let demo = cafe();
    let board = Board::start(&demo, false);
    board.until("a question", |state| !state["question"].is_null());
    common::approve(&demo);
    until_seen(&board, "a yes", |state| {
        state["question"].is_null() && state["trouble"].is_null()
    });
}

fn is_done(state: &Value, name: &str) -> bool {
    step(state, name)["standing"]["is"] == "up_to_date"
}

/// Everything around one light step that must not run by itself.
#[test]
fn only_light_sql_runs_by_itself() {
    let program = endless();
    let nodes = format!(
        "[nodes.sales]\ndata = \"sales.csv\"\n\
         [nodes.total]\ncode = \"total.sql\"\ninputs = [\"sales\"]\nsave = true\n\
         [nodes.half]\ncode = \"half.sql\"\ninputs = [\"total\"]\n\
         [nodes.heavy]\ncode = \"heavy.sql\"\nsave = true\n\
         [nodes.behind]\ncode = \"behind.sql\"\ninputs = [\"heavy\"]\n\
         [nodes.program]\n{FREE}run = [{}]\ngives = \"csv\"\n\
         [nodes.last]\ncode = \"last.sql\"\ninputs = [\"program\", \"total\"]\n",
        program.run
    );
    let files = [
        program.file,
        ("sales.csv", "n\n1\n2\n"),
        ("total.sql", "SELECT sum(n) AS n FROM sales"),
        ("half.sql", "SELECT n / 2 AS n FROM total"),
        ("heavy.sql", ENDLESS),
        ("behind.sql", "SELECT * FROM heavy"),
        ("last.sql", "SELECT total.n FROM program, total"),
    ];
    let demo = Demo::new(&nodes, &files);
    let board = Board::start_as_it_is(&demo, false);
    // Not before the yes.
    board.until("a question", |state| !state["question"].is_null());
    std::thread::sleep(A_WHILE);
    let state = board.state();
    assert!(
        state["run"].is_null() && !is_done(&state, "total"),
        "{state:#}"
    );
    assert!(!demo.folder.path().join(".cakrawala").exists());

    let id = state["question"]["id"].clone();
    assert_eq!(
        board.post("/api/at/1/allow", &json!({ "id": id })).status,
        200
    );
    until_seen(&board, "light", |state| {
        is_done(state, "total") && is_done(state, "half") && state["run"].is_null()
    });
    // And then nothing more.
    std::thread::sleep(A_WHILE);
    let state = board.state();
    assert!(
        state["run"].is_null() && state["asks"].is_null(),
        "{state:#}"
    );
    for name in ["heavy", "behind", "program", "last"] {
        let standing = &step(&state, name)["standing"]["is"];
        assert!(
            *standing == "would_run" || *standing == "inside",
            "{name}: {standing}"
        );
    }

    // A change is enough.
    demo.write("total.sql", "SELECT sum(n) * 10 AS n FROM sales");
    until_seen(&board, "the new value", |state| {
        step_looks(state, "half")
            == [json!({ "result": "output", "value": "15.0", "type": "DOUBLE" })]
    });

    // While something else runs, the board says what starts after it, and what does not.
    let run = board.post("/api/at/1/run", &json!({ "step": "program" }));
    assert_eq!(run.status, 200, "{}", run.text());
    demo.write("total.sql", "SELECT sum(n) * 20 AS n FROM sales");
    until_seen(&board, "what comes next", |state| {
        !state["run"].is_null() && state["light"]["next"] == json!(["half", "total"])
    });
    let off = board.post("/api/at/1/light", &json!({ "on": false }));
    assert_eq!(off.status, 200, "{}", off.text());
    assert_eq!(board.state()["light"]["next"], json!([]));
    assert_eq!(board.post("/api/at/1/stop", &json!({})).status, 200);
}

#[test]
fn what_fails_by_itself_is_tried_once_and_a_run_of_the_user_keeps_its_words() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\nsave = true\n[nodes.b]\ncode = \"b.sql\"\nsave = true\n",
        &[("a.sql", "SELECT 1 AS n"), ("b.sql", "SELECT 2 AS n")],
    );
    let board = Board::start_as_it_is(&demo, false);
    until_seen(&board, "both", |state| {
        is_done(state, "a") && is_done(state, "b")
    });
    // Only when it runs does it turn out that this is no number.
    demo.write(
        "a.sql",
        "SELECT CAST(concat('x', 1) AS INTEGER) AS n FROM range(3)",
    );
    let state = until_seen(&board, "a failure", |state| {
        step(state, "a")["standing"]["is"] == "failed" && state["run"].is_null()
    });
    let message = step(&state, "a")["standing"]["message"].as_str();
    assert!(message.is_some_and(|text| text.contains("x1")), "{state:#}");
    let looks = state["looks"].clone();
    std::thread::sleep(A_WHILE);
    assert_eq!(board.state()["looks"], looks);
    demo.write("a.sql", "SELECT 3 AS n");
    until_seen(&board, "repaired", |state| is_done(state, "a"));
}

#[test]
fn the_switch_is_remembered_outside_of_the_project() {
    let demo = small();
    let board = Board::start_as_it_is(&demo, false);
    assert_eq!(
        board.until("on", |state| is_done(state, "a"))["light"]["is_on"],
        true
    );
    assert_eq!(
        board
            .post("/api/at/1/light", &json!({ "on": false }))
            .status,
        200
    );
    demo.write("a.sql", "SELECT 2 AS n");
    let is_open = |state: &Value| step(state, "a")["standing"]["is"] == "would_run";
    until_seen(&board, "new code", is_open);
    std::thread::sleep(A_WHILE);
    assert!(is_open(&board.state()));
    drop(board);

    // Also after a new start, and nothing of it is in the project.
    let board = Board::start_as_it_is(&demo, false);
    board.until("seen", is_open);
    std::thread::sleep(A_WHILE);
    let state = board.state();
    assert!(
        is_open(&state) && state["light"]["is_on"] == false,
        "{state:#}"
    );
    assert!(!demo.folder.path().join("board").exists());
    assert_eq!(
        board.post("/api/at/1/light", &json!({ "on": true })).status,
        200
    );
    until_seen(&board, "on again", |state| is_done(state, "a"));
    drop(board);

    // Nobody knows what the user wanted, so it is off.
    std::fs::write(Board::switch(&demo), "light_sql = maybe").expect("write");
    demo.write("a.sql", "SELECT 3 AS n");
    let board = Board::start_as_it_is(&demo, false);
    board.until("seen", is_open);
    std::thread::sleep(A_WHILE);
    let state = board.state();
    assert!(is_open(&state), "{state:#}");
    assert!(state["light"]["trouble"].is_string(), "{state:#}");
}

#[test]
fn the_areas_are_remembered_for_the_user_and_not_in_the_project() {
    let demo = small();
    let board = Board::start(&demo, false);
    let cards = json!({ "is": "cards" });
    let code = json!({ "is": "tabs", "tabs": ["Code", "Setup"] });
    let split =
        |parts: Value| json!({ "is": "split", "way": "row", "parts": parts, "sizes": [2.5, 1.0] });
    let arrangement = json!({ "is_hidden": true, "areas": split(json!([cards, code])) });
    assert_eq!(board.tabs()["arrangement"]["is_hidden"], false);
    assert_eq!(board.post("/api/areas", &arrangement).status, 200);
    for (field, value) in [
        ("is_hidden", json!("no")),
        ("areas", split(json!([cards, cards]))),
        ("areas", split(json!([code, code]))),
        ("path", json!("../x")),
    ] {
        let mut wrong = arrangement.clone();
        wrong[field] = value;
        assert_eq!(board.post("/api/areas", &wrong).status, 422, "{wrong}");
    }
    assert_eq!(board.tabs()["arrangement"], arrangement);
    drop(board);
    let board = Board::start_as_it_is(&demo, false);
    assert_eq!(board.tabs()["arrangement"], arrangement);
    assert!(demo.home.path().join("board.json").exists());
    assert!(!demo.folder.path().join("board.json").exists());
}

#[test]
fn the_look_is_remembered_for_all_projects_and_comes_with_the_page() {
    let demo = small();
    let board = Board::start(&demo, false);
    let first = r#"<html data-theme="dark" data-dark="" data-light="" lang="en">"#;
    assert!(board.get("/").text().contains(first));
    let look = json!({ "theme": "light", "dark": "Navy", "light": "#c3ccd8" });
    assert_eq!(board.post("/api/look", &look).status, 200);
    // What is no page asks for it.
    let mut kept = look.clone();
    kept["size"] = 100.into();
    assert_eq!(board.get("/api/look").json(), kept);
    assert_eq!(board.post("/api/look", &json!({ "size": 125 })).status, 200);
    assert_eq!(board.get("/api/look").json()["size"], 125);
    for (field, value) in [
        ("theme", json!("pink")),
        ("light", json!("\"><script>")),
        ("dark", json!("#12")),
        ("size", json!(5)),
        ("path", json!("../x")),
    ] {
        let mut wrong = look.clone();
        wrong[field] = value;
        assert_eq!(board.post("/api/look", &wrong).status, 422, "{wrong}");
    }
    let now = r##"<html data-theme="light" data-dark="Navy" data-light="#c3ccd8" lang="en">"##;
    assert!(board.get("/").text().contains(now));
    // Another page that is still open knows nothing of that, and only says what it changes.
    assert_eq!(
        board.post("/api/look", &json!({ "dark": "Forest" })).status,
        200
    );
    assert_eq!(
        board.post("/api/look", &json!({ "dark": null })).status,
        422
    );
    let now = r##"<html data-theme="light" data-dark="Forest" data-light="#c3ccd8" lang="en">"##;
    assert!(board.get("/").text().contains(now));
    drop(board);
    let board = Board::start_as_it_is(&demo, false);
    assert!(board.get("/").text().contains(now));
    assert!(demo.home.path().join("look.json").exists());
    assert!(!demo.folder.path().join("look.json").exists());
}

#[test]
fn the_cards_that_are_open_are_remembered_for_the_user_and_not_in_the_project() {
    let demo = small();
    let board = Board::start(&demo, false);
    assert_eq!(board.state()["open_cards"], json!([]));
    let put = |body: &Value| board.post("/api/at/1/cards", body).status;
    assert_eq!(put(&json!({ "open": ["total", "numbered", "total"] })), 200);
    for wrong in [
        json!({ "open": "total" }),
        json!({ "open": [1] }),
        json!({ "open": [], "path": "../x" }),
        json!({}),
    ] {
        assert_eq!(put(&wrong), 422, "{wrong}");
    }
    assert_eq!(board.state()["open_cards"], json!(["numbered", "total"]));
    drop(board);

    let board = Board::start_as_it_is(&demo, false);
    assert_eq!(board.state()["open_cards"], json!(["numbered", "total"]));
    assert!(demo.home.path().join("cards.json").exists());
    assert!(!demo.folder.path().join("cards.json").exists());
}

/// Another project of the same user.
fn beside(demo: &Demo, name: &str, nodes: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let folder = demo.folder.path().join(name);
    std::fs::create_dir_all(&folder).expect("create");
    let manifest = format!("[project]\nname = \"{name}\"\nformat = 1\n\n{nodes}");
    std::fs::write(folder.join("cakrawala.toml"), manifest).expect("write");
    for (file, text) in files {
        std::fs::write(folder.join(file), text).expect("write");
    }
    folder
}

const ONE: &str = "[nodes.a]\ncode = \"a.sql\"\n";

fn names(board: &Board) -> Vec<String> {
    let tabs = board.tabs();
    let tabs = tabs["tabs"].as_array().expect("tabs").iter();
    let name = |tab: &Value| tab["name"].as_str().unwrap_or("-").to_owned();
    tabs.map(name).collect()
}

/// Asks again until the row of tabs is like that.
fn until_tabs(board: &Board, what: &str, is_so: impl Fn(&Value) -> bool) -> Value {
    let since = std::time::Instant::now();
    loop {
        let tabs = board.tabs();
        if is_so(&tabs) {
            return tabs;
        }
        assert!(
            since.elapsed() < common::board::LONG,
            "never {what}: {tabs:#}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_second_terminal_opens_its_project_as_a_tab() {
    let demo = small();
    let other = beside(&demo, "other", ONE, &[("a.sql", "SELECT 'other' AS n")]);
    let board = Board::start(&demo, false);
    board.state();
    assert_eq!(names(&board), ["demo"]);
    let wanted = board.tabs()["wanted"].clone();

    let ended = cakrawala(
        &demo,
        &["board", "--no-open", other.to_str().expect("text")],
        "",
        false,
    );
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert!(
        ended.output.contains("other is now a tab in the board"),
        "{}",
        ended.output
    );
    assert!(
        ended.output.contains("Its address is in the terminal"),
        "{}",
        ended.output
    );
    assert!(!ended.output.contains("http://") && !ended.output.contains(&board.key));

    let state = board.get("/api/at/2/state");
    assert_eq!(state.json()["name"], "other", "{}", state.text());
    assert_eq!(names(&board), ["demo", "other"]);
    assert_eq!(board.tabs()["wanted"]["at"], 2);
    assert_ne!(board.tabs()["wanted"], wanted);

    // With a page that listens, the words are others. A project that is open is not opened
    // twice, and the page goes to it.
    let _page = board.changes().next().expect("a state");
    let page = board.changes();
    let ended = cakrawala(&demo, &["board", "."], "", false);
    assert!(
        ended
            .output
            .contains("is now a tab in the board that you have open"),
        "{}",
        ended.output
    );
    assert_eq!(names(&board), ["demo", "other"]);
    assert_eq!(board.tabs()["wanted"], json!({ "at": 1, "times": 3 }));
    drop(page);

    // What cannot be opened is said where it was asked.
    let branch = demo.folder.path().join(".cakrawala/branches/x");
    std::fs::create_dir_all(&branch).expect("create");
    std::fs::write(branch.join("cakrawala.toml"), "").expect("write");
    let ended = cakrawala(&demo, &["board", branch.to_str().expect("text")], "", false);
    assert_ne!(ended.code, Some(0));
    assert!(
        ended.errors.contains("this is a branch of an agent"),
        "{}",
        ended.errors
    );
    assert_eq!(names(&board), ["demo", "other"]);
}

#[test]
fn projects_of_different_tabs_do_not_mix() {
    let demo = small();
    let nodes = "[nodes.a]\ncode = \"a.sql\"\n[nodes.b]\ncode = \"b.sql\"\n";
    let files = [("a.sql", "SELECT 'other' AS n"), ("b.sql", "SELECT 1 AS n")];
    let other = beside(&demo, "other", nodes, &files);
    let board = Board::start(&demo, false);
    cakrawala(
        &demo,
        &["board", "--no-open", other.to_str().expect("text")],
        "",
        false,
    );
    for (at, sql) in [(1, "SELECT 1 AS n"), (2, "SELECT 'other' AS n")] {
        let code = board.get(&format!("/api/at/{at}/steps/a/code"));
        assert_eq!(code.json()["text"], sql);
    }
    assert_eq!(board.get("/api/at/1/steps/b/code").status, 404);
    let run = board.post("/api/at/2/run", &json!({ "step": "a" }));
    assert_eq!(run.status, 200, "{}", run.text());
    let is_done = |state: &Value| step(state, "a")["standing"]["is"] == "up_to_date";
    while !is_done(&board.get("/api/at/2/state").json()) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(!is_done(&board.state()));

    // Only its own news, and the row of tabs first.
    let mut heard = board.all_changes(2);
    assert_eq!(heard.next().expect("news").0, "tabs");
    let (name, state) = heard.next().expect("news");
    assert_eq!((&name[..], &state["name"]), ("state", &json!("other")));

    // Two that stand next to each other come in one stream, each under its own name.
    let mut heard = board
        .events("/api/changes?at=2&beside=1")
        .filter(|(name, _)| name != "tabs");
    let both = [heard.next().expect("news"), heard.next().expect("news")];
    let both = both.map(|(name, state)| (name, state["name"].clone()));
    assert_eq!(
        both,
        [
            ("state".to_owned(), json!("other")),
            ("state beside".to_owned(), json!("demo")),
        ]
    );
    demo.write("a.sql", "SELECT 5 AS n");
    assert!(heard.any(|(name, _)| name == "state beside"));
    // The same one twice is only one, and one that is gone has no news.
    for beside in [2, 9] {
        let path = format!("/api/changes?at=2&beside={beside}");
        let mut heard = board.events(&path).filter(|(name, _)| name != "tabs");
        assert_eq!(heard.next().expect("news").0, "state", "{path}");
    }

    for at in ["0", "3", "-1", "x", "1%2F..%2F2"] {
        let reply = board.get(&format!("/api/at/{at}/state"));
        assert!([400, 404].contains(&reply.status), "{at}: {}", reply.text());
    }
}

/// The page can only name what the user opened before.
#[test]
fn a_closed_project_opens_again_from_the_list() {
    let demo = small();
    let other = beside(&demo, "other", ONE, &[("a.sql", "SELECT 2 AS n")]);
    let never = beside(&demo, "never", ONE, &[("a.sql", "SELECT 3 AS n")]);
    let board = Board::start(&demo, false);
    board.state();
    assert_eq!(board.get("/api/known").json(), json!([]));
    cakrawala(
        &demo,
        &["board", "--no-open", other.to_str().expect("text")],
        "",
        false,
    );
    assert_eq!(board.post("/api/close", &json!({ "at": 2 })).status, 200);
    assert_eq!(names(&board), ["demo"]);
    assert_eq!(board.get("/api/at/2/state").json()["error"], "closed");
    assert_eq!(board.post("/api/close", &json!({ "at": 2 })).status, 404);

    let known = board.get("/api/known").json();
    assert_eq!(known.as_array().expect("a list").len(), 1, "{known}");
    assert_eq!(
        (&known[0]["name"], &known[0]["folder"]),
        (&json!("other"), &json!(other))
    );
    for wrong in [
        json!({ "id": never }),
        json!({ "id": other }),
        json!({ "id": "" }),
        json!({ "folder": other }),
    ] {
        let reply = board.post("/api/open", &wrong);
        assert!(
            [409, 422].contains(&reply.status),
            "{wrong}: {}",
            reply.text()
        );
    }
    assert_eq!(names(&board), ["demo"]);
    let opened = board.post("/api/open", &json!({ "id": known[0]["id"] }));
    let at = opened.json()["at"].as_u64().expect("a number");
    assert_eq!(
        board.get(&format!("/api/at/{at}/state")).json()["name"],
        "other"
    );
    assert_eq!(board.tabs()["wanted"]["at"], at);

    // All of them can be closed, and the board stays.
    for at in [1, at] {
        assert_eq!(board.post("/api/close", &json!({ "at": at })).status, 200);
    }
    assert_eq!(names(&board), Vec::<String>::new());
    assert_eq!(
        board
            .get("/api/known")
            .json()
            .as_array()
            .expect("a list")
            .len(),
        2
    );
}

/// A project from a stranger stays in the list. Its file can lead anywhere, and the list is
/// only for looking.
#[cfg(unix)]
#[test]
fn the_list_reads_nothing_outside_of_a_project() {
    let demo = small();
    let board = Board::start(&demo, false);
    let secret = demo.home.path().join("secret.toml");
    std::fs::write(&secret, "[project]\nname = \"outside\"\n").expect("write");
    let start = |name: &str| {
        let folder = beside(&demo, name, ONE, &[("a.sql", "SELECT 1 AS n")]);
        let path = folder.to_str().expect("text");
        cakrawala(&demo, &["board", "--no-open", path], "", false);
        let at = board.tabs()["wanted"]["at"].clone();
        board.post("/api/close", &json!({ "at": at }));
        let file = folder.join("cakrawala.toml");
        std::fs::remove_file(&file).expect("remove");
        file
    };
    std::os::unix::fs::symlink(&secret, start("led_away")).expect("link");
    let pipe = start("piped");
    nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).expect("a pipe");
    let long = format!("[project]\nname = \"long\"\n#{}", "x".repeat(20_000_000));
    std::fs::write(start("stretched"), long).expect("write");
    let known = board.get("/api/known").json();
    let known = known.as_array().expect("a list").iter();
    let names: Vec<_> = known.map(|known| known["name"].clone()).collect();
    assert_eq!(names, ["stretched", "piped", "led_away"]);
}

/// The same folder can be written in many ways.
#[test]
fn a_project_is_in_the_list_only_once() {
    let demo = small();
    let other = beside(&demo, "other", ONE, &[("a.sql", "SELECT 2 AS n")]);
    let around = beside(&demo, "third", ONE, &[("a.sql", "SELECT 3 AS n")]).join("../other");
    // As the board wrote it down before it noticed.
    let folders = json!({ "folders": [around, other] });
    std::fs::write(demo.home.path().join("boards.json"), folders.to_string()).expect("write");
    let board = Board::start(&demo, false);
    let known = || {
        let known = board.get("/api/known").json();
        known.as_array().expect("a list").len()
    };
    assert_eq!(known(), 1);
    for folder in [&other, &around] {
        let path = folder.to_str().expect("text");
        let ended = cakrawala(&demo, &["board", "--no-open", path], "", false);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        assert_eq!(known(), 0);
    }
    board.post("/api/close", &json!({ "at": 2 }));
    assert_eq!(known(), 1);
}

/// Who presses Run and closes the tab at once has not seen the question yet.
#[test]
fn a_question_waits_until_its_tab_is_open_again() {
    let demo = only_sql(
        "[nodes.pairs]\ncode = \"pairs.sql\"\n",
        &[("pairs.sql", ENDLESS)],
    );
    let board = Board::start(&demo, false);
    let asks = board.post("/api/at/1/run", &json!({})).json()["asks"].clone();
    assert!(asks["id"].is_string(), "{asks}");
    board.post("/api/close", &json!({ "at": 1 }));
    std::thread::sleep(std::time::Duration::from_millis(600));
    let known = board.get("/api/known").json();
    let opened = board.post("/api/open", &json!({ "id": known[0]["id"] }));
    assert_eq!(opened.json()["at"], 1);
    assert_eq!(board.state()["asks"], asks);
}

/// Otherwise the file that the browser is about to open would be gone.
#[cfg(unix)]
#[test]
fn a_second_terminal_leaves_a_browser_alone_that_is_about_to_come() {
    let demo = small();
    let other = beside(&demo, "other", ONE, &[("a.sql", "SELECT 2 AS n")]);
    let (fake, said) = fake_browsers();
    let board = Board::start_with(&demo, &["board"], fake.path());
    let since = std::time::Instant::now();
    let starts = || {
        let said = std::fs::read_to_string(&said).unwrap_or_default();
        said.lines().count()
    };
    while starts() == 0 {
        assert!(since.elapsed() < common::board::LONG, "no browser");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let files = || {
        let files = std::fs::read_dir(demo.home.path().join("open")).expect("a folder");
        let names: Vec<_> = files
            .map(|file| file.expect("a file").file_name())
            .collect();
        names
    };
    let before = files();
    assert_eq!(before.len(), 1);
    let path = other.to_str().expect("text");
    let ended = cakrawala(&demo, &["board", path], "", false);
    assert!(
        ended.output.contains("is open in your browser"),
        "{}",
        ended.output
    );
    assert_eq!((files(), starts()), (before, 1));
    drop(board);
}

#[cfg(unix)]
#[test]
fn a_second_terminal_that_wants_no_browser_gets_none() {
    let demo = small();
    let other = beside(&demo, "other", ONE, &[("a.sql", "SELECT 2 AS n")]);
    let (fake, said) = fake_browsers();
    let board = Board::start_with(&demo, &["board"], fake.path());
    // The page came and went.
    board.state();
    drop(board.changes().next());
    let since = std::time::Instant::now();
    while std::fs::read_dir(demo.home.path().join("open")).is_ok_and(|files| files.count() > 0) {
        assert!(since.elapsed() < common::board::LONG, "it is still there");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let before = std::fs::read_to_string(&said).expect("one start");
    let path = other.to_str().expect("text");
    let ended = cakrawala(&demo, &["board", "--no-open", path], "", false);
    assert!(
        ended.output.contains("Its address is in the terminal"),
        "{}",
        ended.output
    );
    assert_eq!(std::fs::read_to_string(&said).expect("the same"), before);
}

/// Programs that only write down with what they were started, in place of all that could
/// open a browser.
#[cfg(unix)]
fn fake_browsers() -> (tempfile::TempDir, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;

    let fake = tempfile::tempdir().expect("folder");
    let said = fake.path().join("said");
    // Under WSL, the last one opens the browser of Windows.
    for name in ["xdg-open", "open", "rundll32.exe"] {
        let file = fake.path().join(name);
        let script = format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n", said.display());
        std::fs::write(&file, script).expect("write");
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).expect("allow");
    }
    (fake, said)
}

#[cfg(unix)]
#[test]
fn closing_a_tab_stops_nothing_and_ctrl_c_ends_all() {
    let demo = small();
    let step = endless();
    let nodes = format!("[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run);
    let other = beside(&demo, "other", &nodes, &[step.file]);
    let project = cakrawala_engine::project::load(&other).expect("a project");
    // Not every Mac has one.
    let has_sandbox = common::guard().has_sandbox().expect("known");
    common::say_yes(demo.home.path(), &project, has_sandbox).expect("approve");
    let board = Board::start(&demo, false);
    let path = other.to_str().expect("text");
    cakrawala(&demo, &["board", "--no-open", path], "", false);
    let run = board.post("/api/at/2/run", &json!({}));
    assert_eq!(run.status, 200, "{}", run.text());
    until_tabs(&board, "running", |tabs| tabs["tabs"][1]["is"] == "running");
    let close = board.post("/api/close", &json!({ "at": 2 }));
    assert_eq!(close.status, 200, "{}", close.text());
    assert_eq!(names(&board), ["demo"]);
    std::thread::sleep(std::time::Duration::from_millis(600));
    // A launcher can ask before it ends the core, although no tab shows it.
    assert_eq!(board.tabs()["running"][0]["name"], "other");
    // The same one, and it still runs.
    cakrawala(&demo, &["board", "--no-open", path], "", false);
    assert_eq!(board.tabs()["tabs"][1]["at"], 2);
    assert_eq!(board.tabs()["tabs"][1]["is"], "running");
    board.post("/api/close", &json!({ "at": 2 }));
    assert_eq!(board.interrupt(), Some(0));
    assert_no_process(&other);
}

#[test]
fn a_tab_says_what_goes_on() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\nsave = true\n",
        &[("a.sql", "SELECT error('no') AS n")],
    );
    let board = Board::start(&demo, false);
    board.state();
    assert_eq!(board.tabs()["tabs"][0]["is"], Value::Null);
    assert_eq!(board.tabs()["running"], json!([]));
    board.post("/api/at/1/run", &json!({}));
    until_tabs(&board, "failed", |tabs| tabs["tabs"][0]["is"] == "failed");
    // Half a sentence is a mistake, and the name stays.
    let whole = common::read(&demo.folder.path().join("cakrawala.toml"));
    demo.write("cakrawala.toml", "[project");
    let tabs = until_tabs(&board, "a mistake", |tabs| {
        tabs["tabs"][0]["is"] == "mistakes"
    });
    assert_eq!(tabs["tabs"][0]["name"], "demo");
    demo.write("cakrawala.toml", &whole);
    demo.write("a.sql", "SELECT 1 AS n");
    until_tabs(&board, "well again", |tabs| tabs["tabs"][0]["is"].is_null());
}

/// Two light steps that need nothing from each other, both done by themselves.
fn two_light() -> (Demo, Board) {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\nsave = true\n[nodes.b]\ncode = \"b.sql\"\nsave = true\n",
        &[("a.sql", "SELECT 1 AS n"), ("b.sql", "SELECT 2 AS n")],
    );
    let board = Board::start_as_it_is(&demo, false);
    until_seen(&board, "both", |state| {
        is_done(state, "a") && is_done(state, "b") && state["run"].is_null()
    });
    (demo, board)
}

/// Whatever was in the way can be gone without a change of the project.
#[test]
fn light_sql_that_could_not_start_says_why_and_starts_later() {
    let (demo, board) = two_light();
    let waits = |why: &'static str| {
        move |state: &Value| {
            let trouble = state["light"]["trouble"].as_str();
            trouble.is_some_and(|trouble| trouble.contains(why)) && !is_done(state, "a")
        }
    };
    let goes_on = |state: &Value| is_done(state, "a") && state["light"]["trouble"].is_null();

    let alone = demo.store.alone().expect("lock").expect("free");
    demo.write("a.sql", "SELECT 10 AS n");
    until_seen(&board, "someone else", waits("is changing this project"));
    drop(alone);
    until_seen(&board, "free again", goes_on);

    demo.set("time = 5");
    demo.write("a.sql", "SELECT 20 AS n");
    until_seen(&board, "a mistake", waits("settings.toml"));
    demo.set("");
    until_seen(&board, "repaired", goes_on);
}

#[test]
fn light_sql_runs_again_when_its_result_is_gone() {
    let (demo, board) = two_light();
    std::fs::remove_dir_all(demo.folder.path().join(".cakrawala")).expect("delete");
    until_seen(&board, "gone", |state| !is_done(state, "a"));
    until_seen(&board, "again", |state| {
        is_done(state, "a") && is_done(state, "b")
    });
}

/// The user can say that every step has to ask. That counts here as well.
#[test]
fn light_sql_waits_for_a_click_if_the_user_wants_to_be_asked_about_light_steps() {
    let demo = small();
    demo.set("ask_from = \"light\"");
    let board = Board::start_as_it_is(&demo, false);
    let state = until_seen(&board, "why it waits", |state| {
        state["light"]["trouble"].is_string()
    });
    assert_eq!(
        state["light"]["trouble"],
        "Paused: your settings ask before every step."
    );
    let hint = state["light"]["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("`ask_from`") && hint.contains("settings.toml"),
        "{hint}"
    );
    std::thread::sleep(A_WHILE);
    let state = board.state();
    assert!(!is_done(&state, "a") && state["run"].is_null(), "{state:#}");
    demo.set("");
    until_seen(&board, "allowed", |state| {
        is_done(state, "a") && state["light"]["trouble"].is_null()
    });
}

/// All other cards stay as they are while light SQL runs, with their pictures.
#[test]
fn only_the_steps_that_run_by_themselves_look_as_if_they_run() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\nsave = true\n\
         [nodes.b]\ncode = \"b.sql\"\nsave = true\n\
         [nodes.heavy]\ncode = \"heavy.sql\"\nsave = true\n",
        &[
            ("a.sql", "SELECT 1 AS n"),
            ("b.sql", "SELECT 2 AS n"),
            ("heavy.sql", ENDLESS),
        ],
    );
    let board = Board::start_as_it_is(&demo, false);
    until_seen(&board, "both", |state| {
        is_done(state, "a") && is_done(state, "b") && state["run"].is_null()
    });
    let changes = board.changes();
    demo.write("a.sql", "SELECT sum(range) AS n FROM range(5000000)");
    let mut is_out_of_date = false;
    for (name, news) in changes {
        let standing = |step_name: &str| match &name[..] {
            "state" => step(&news, step_name)["standing"]["is"].clone(),
            _ => news["steps"][step_name]["is"].clone(),
        };
        for (other, is) in [("b", "up_to_date"), ("heavy", "would_run")] {
            let found = standing(other);
            assert!(found == is || found.is_null(), "{other}: {found}");
        }
        let is_done = standing("a") == "up_to_date";
        if is_out_of_date && is_done {
            break;
        }
        is_out_of_date |= !is_done && !standing("a").is_null();
    }
}

#[test]
fn quick_clicks_on_the_switch_leave_the_same_on_the_page_and_in_the_file() {
    let demo = small();
    let board = Board::start(&demo, false);
    for _ in 0..300 {
        std::thread::scope(|scope| {
            for is_on in [true, false, true, false] {
                let board = &board;
                scope.spawn(move || board.post("/api/at/1/light", &json!({ "on": is_on })));
            }
        });
        let kept = std::fs::read_to_string(Board::switch(&demo)).expect("read");
        let is_on = &board.state()["light"]["is_on"];
        assert_eq!(kept, format!("light_sql = {is_on}\n"));
    }
}

/// Everybody on this computer can read the words that a program was started with, also a
/// step in its sandbox. The key would give them the whole board.
#[cfg(unix)]
#[test]
fn the_browser_gets_the_key_from_a_file_that_only_the_user_can_read() {
    use std::os::unix::fs::PermissionsExt;

    let demo = small();
    let (fake, said) = fake_browsers();
    let board = Board::start_with(&demo, &["board"], fake.path());
    let since = std::time::Instant::now();
    let words = loop {
        let words = std::fs::read_to_string(&said).unwrap_or_default();
        if words.ends_with('\n') {
            break words;
        }
        assert!(since.elapsed() < common::board::LONG, "no browser");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert!(!words.contains(&board.key), "{words}");
    let place = demo.home.path().join("open");
    let mode = |path: &std::path::Path| {
        let found = std::fs::metadata(path).expect("there");
        found.permissions().mode() & 0o777
    };
    assert_eq!(mode(&place), 0o700);
    let files: Vec<_> = std::fs::read_dir(&place).expect("a folder").collect();
    assert_eq!(files.len(), 1);
    let file = files[0].as_ref().expect("a file").path();
    let name = file.file_name().expect("a name").to_str().expect("text");
    assert!(words.contains(name), "{words}");
    assert_eq!(mode(&file), 0o600);
    let page = std::fs::read_to_string(&file).expect("read");
    assert!(page.contains(&format!("http://{}/#key={}", board.host, board.key)));

    // It has done its work when the page asks for the first time.
    board.state();
    let since = std::time::Instant::now();
    while file.exists() {
        assert!(since.elapsed() < common::board::LONG, "it is still there");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(board);

    // Or when the board ends and no browser ever came.
    let board = Board::start_with(&demo, &["board"], fake.path());
    let files = || std::fs::read_dir(&place).expect("a folder").count();
    let since = std::time::Instant::now();
    while files() == 0 {
        assert!(since.elapsed() < common::board::LONG, "no file");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(board.interrupt(), Some(0));
    assert_eq!(files(), 0);
}

/// When the board is over, another program can get its place. The page has to notice that.
#[test]
fn each_answer_shows_that_it_is_from_the_same_board() {
    let demo = small();
    let board = Board::start(&demo, false);
    let proof = |reply: &common::board::Reply| {
        let proof = reply.header("cakrawala-proof").map(str::to_owned);
        proof.filter(|proof| proof.len() >= 43 && *proof != board.key)
    };
    let first = proof(&board.get("/api/at/1/state")).expect("a proof");
    assert_eq!(proof(&board.get("/api/nothing")), Some(first.clone()));
    assert_eq!(
        proof(&board.post("/api/at/1/look", &json!({}))),
        Some(first)
    );
    // Whoever has no key could show it to the page.
    for start in ["GET /", "GET /api/at/1/state", "GET /result/x"] {
        let reply = board.raw(start, &[("Host", &board.host)], "");
        assert_eq!(reply.header("cakrawala-proof"), None, "{start}");
    }
}

/// A project can come with a folder of results in which it wrote what it likes.
#[test]
fn before_the_yes_nothing_is_made_or_read_for_the_output() {
    let demo = cafe();
    let board = Board::start(&demo, false);
    let reply = board.get("/api/at/1/steps/busiest/log");
    assert_eq!(reply.status, 409, "{}", reply.text());
    assert_eq!(reply.json()["error"], "asks_first");
    assert!(!demo.folder.path().join(".cakrawala").exists());
}

/// Someone reads the code before the yes, so it has to be what it looks like.
#[test]
fn signs_that_nobody_sees_are_written_out_in_code() {
    let code = "SELECT 1 AS n -- \u{202e}drawkcab\u{2066} no\u{200b}thing\u{a0}\n\t, 'é ü 日本 \\u{41}' AS b\n";
    let demo = only_sql("[nodes.a]\ncode = \"a.sql\"\n", &[("a.sql", code)]);
    let board = Board::start(&demo, false);
    let shown = board.get("/api/at/1/steps/a/code").json()["text"].clone();
    assert_eq!(
        shown,
        "SELECT 1 AS n -- \\u{202e}drawkcab\\u{2066} no\\u{200b}thing\\u{a0}\n\t, 'é ü 日本 \\u{41}' AS b\n"
    );
}

/// Two runs of the same step at the same time would only cost more.
#[test]
fn a_run_in_a_terminal_is_seen_while_it_goes_on() {
    let demo = endless_program();
    let board = Board::start(&demo, true);
    assert_eq!(board.state()["is_running_elsewhere"], false);
    let mut run = common::command(&demo, &["run"], false);
    let mut run = run
        .stderr(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("start");
    until_seen(&board, "a run elsewhere", |state| {
        state["is_running_elsewhere"] == true && state["run"].is_null()
    });
    // That one does not end with the board.
    assert_eq!(board.tabs()["tabs"][0]["is"], "running");
    assert_eq!(board.tabs()["running"], json!([]));
    let refused = board.post("/api/at/1/run", &json!({}));
    assert_eq!(refused.status, 409, "{}", refused.text());
    assert_eq!(refused.json()["error"], "busy");
    assert!(refused.text().contains("in a terminal"));
    run.kill().expect("kill");
    run.wait().expect("wait");
    until_seen(&board, "its end", |state| {
        state["is_running_elsewhere"] == false
    });
    // Its own run is no other one.
    assert_eq!(board.post("/api/at/1/run", &json!({})).status, 200);
    std::thread::sleep(A_WHILE);
    let state = board.state();
    assert!(!state["run"].is_null());
    assert_eq!(state["is_running_elsewhere"], false);
}

/// A card has room for about three words.
#[test]
fn a_card_says_in_a_few_words_why_its_step_would_run() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"nodes/a.sql\"\nsave = true\n\
         [nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n",
        &[
            ("nodes/a.sql", "SELECT 1 AS n"),
            ("b.sql", "SELECT n + 1 AS n FROM a"),
        ],
    );
    let board = Board::start(&demo, false);
    let brief = |state: &Value, name: &str| step(state, name)["standing"]["brief"].clone();
    assert_eq!(brief(&board.state(), "a"), "not run yet");
    assert_eq!(brief(&board.run(&json!({})), "a"), Value::Null);
    demo.write("nodes/a.sql", "SELECT 2 AS n");
    let state = until_seen(&board, "new code", |state| {
        brief(state, "a") == "a.sql changed"
    });
    assert_eq!(brief(&state, "b"), "a changed");
}

#[test]
fn an_earlier_result_stays_until_there_is_a_new_one() {
    let nodes = "[nodes.a]\ncode = \"a.sql\"\nsave = true\n\
                 [nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n";
    let files = [
        ("a.sql", "SELECT 1 AS n"),
        ("b.sql", "SELECT n + 10 AS n FROM a"),
    ];
    let demo = only_sql(nodes, &files);
    let board = Board::start(&demo, false);
    let result = |state: &Value, name: &str| {
        let step = step(state, name);
        let result = &step["results"][0];
        (
            step["old"].clone(),
            result["is_there"].clone(),
            result["is_old"].clone(),
        )
    };
    let state = board.state();
    assert_eq!(
        result(&state, "a"),
        (Value::Null, json!(false), json!(false))
    );
    assert_eq!(board.get("/api/at/1/steps/a/rows").status, 404);
    let state = board.run(&json!({}));
    assert_eq!(
        result(&state, "a"),
        (Value::Null, json!(true), json!(false))
    );

    demo.write("a.sql", "SELECT 2 AS n");
    let state = until_seen(&board, "new code", |state| {
        step(state, "a")["old"] == "changed"
    });
    assert_eq!(
        result(&state, "a"),
        (json!("changed"), json!(false), json!(true))
    );
    // It reads the other one.
    assert_eq!(
        result(&state, "b"),
        (json!("changed"), json!(false), json!(true))
    );
    let rows =
        |name: &str| board.get(&format!("/api/at/1/steps/{name}/rows")).json()["rows"].clone();
    assert_eq!(rows("a"), json!([["1"]]));
    assert_eq!(rows("b"), json!([["11"]]));
    until_seen(&board, "its value on the card", |state| {
        step(state, "a")["looks"][0]["value"] == "1"
    });

    let state = board.run(&json!({}));
    assert_eq!(
        result(&state, "a"),
        (Value::Null, json!(true), json!(false))
    );
    assert_eq!((rows("a"), rows("b")), (json!([["2"]]), json!([["12"]])));
}

#[test]
fn a_mistake_in_sql_is_said_in_a_few_words() {
    let files = [("a.sql", "SELECT pric FROM d"), ("d.csv", "price\n1\n")];
    let nodes = "[nodes.d]\ndata = \"d.csv\"\n[nodes.a]\ncode = \"a.sql\"\ninputs = [\"d\"]\n";
    let demo = only_sql(nodes, &files);
    let board = Board::start(&demo, false);
    let state = board.state();
    let mistake = &step(&state, "a")["mistake"];
    assert_eq!(mistake["short"], "no column called pric");
    let message = mistake["message"].as_str().expect("a text");
    assert!(
        message.contains("a.sql:1") && message.contains("\"price\""),
        "{message}"
    );
    demo.write("a.sql", "SELECT price FROM d");
    until_seen(&board, "good code", |state| {
        step(state, "a")["mistake"].is_null()
    });
}

#[test]
fn the_project_is_changed_from_the_page() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\n",
        &[
            ("a.sql", "SELECT 1 AS n"),
            ("more/numbers.csv", "n\n1\n"),
            (".hidden/secret.csv", "n\n1\n"),
            ("notes.md", "nothing"),
        ],
    );
    let board = Board::start(&demo, false);
    let change = |new: &Value| board.post("/api/at/1/change", new);
    let done = |new: Value| {
        let answer = change(&json!({ "change": new }));
        assert_eq!(answer.status, 200, "{new}: {}", answer.json());
    };
    let folder = demo.folder.path();
    let project = || common::read(&folder.join("cakrawala.toml"));

    // A new step, there where the wire was let go.
    let new = json!({
        "change": { "do": "add_step", "name": "b", "kind": "sql", "from": { "step": "a", "result": null } },
        "place": { "after": "a", "by": [4, 3] },
    });
    assert_eq!(change(&new).status, 200);
    let state = until_seen(&board, "the new step", |state| {
        state["order"]
            .as_array()
            .is_some_and(|order| order.len() == 2)
    });
    assert_eq!(
        common::read(&folder.join("nodes/b.sql")),
        "SELECT * FROM a\n"
    );
    assert_eq!(step(&state, "b")["inputs"][0]["from"], "a");
    assert_eq!(state["places"]["b"]["by"], json!([4.0, 3.0]));
    let there = change(&new);
    assert_eq!(there.json()["message"], "There is a step `b` already");

    // The place goes along, and so do those that stand next to it.
    done(json!({ "do": "rename", "step": "a", "name": "first" }));
    let state = until_seen(&board, "the new name", |state| state["order"][0] == "first");
    assert_eq!(state["places"]["b"]["after"], "first");
    assert_eq!(step(&state, "b")["inputs"][0]["name"], "a");

    let lines = board.get("/api/at/1/steps/b/section").json();
    assert_eq!(lines["file"], "cakrawala.toml");
    let text = lines["text"].as_str().unwrap_or_default();
    assert!(
        text.starts_with("[nodes.b]\ncode = \"nodes/b.sql\""),
        "{text}"
    );

    // Refused, with a reason for the user, and nothing is different.
    let before = project();
    let refused = change(&json!({ "change": { "do": "delete", "step": "first" } }));
    assert_eq!(refused.json()["error"], "trouble");
    let why = refused.json()["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(why.contains("`b` still uses `first`"), "{why}");
    assert_eq!(project(), before);

    let files = board.get("/api/at/1/data").json();
    assert_eq!(files, json!(["more/numbers.csv"]));
    done(json!({ "do": "add_data", "name": "numbers", "data": "more/numbers.csv" }));

    done(json!({ "do": "delete", "step": "b" }));
    let state = until_seen(&board, "that it is gone", |state| {
        state["order"] == json!(["first", "numbers"])
            || state["order"] == json!(["numbers", "first"])
    });
    assert_eq!(state["places"], json!({}));
    assert!(!folder.join("layout").exists());

    // Only what is known, and only for steps of this project.
    for odd in [
        json!({ "change": { "do": "run", "step": "first" } }),
        json!({ "change": { "do": "delete", "step": "first", "file": "/etc/passwd" } }),
        json!({ "change": { "do": "delete", "step": "first" }, "folder": "/" }),
    ] {
        assert_eq!(change(&odd).status, 422, "{odd}");
    }
    let outside = json!({ "do": "add_step", "name": "../x", "kind": "sql", "from": null });
    assert_eq!(
        change(&json!({ "change": outside })).json()["error"],
        "trouble"
    );
}

/// What the last delete took away comes back as it was, and only if nobody changed it since then.
#[test]
fn a_delete_can_be_taken_back_once() {
    let demo = only_sql(
        "# Counts.\n[nodes.a]\ncode = \"a.sql\"\n\n# Reads it.\n[nodes.b]\ncode = \"b.sql\" # mine\ninputs = [\"a\"]\n",
        &[
            ("a.sql", "SELECT 1 AS n"),
            ("b.sql", "SELECT * FROM a"),
            ("stories/b.md", "# Why\n"),
            ("charts/rows.toml", "# My chart\ntable = \"b\"\n"),
        ],
    );
    let board = Board::start(&demo, false);
    let change = |new: Value| {
        let answer = board.post("/api/at/1/change", &json!({ "change": new }));
        assert_eq!(answer.status, 200, "{new}: {}", answer.json());
        answer.json()["undo"].clone()
    };
    let undo = |id: &Value| board.post("/api/at/1/undo", &json!({ "id": id }));
    let folder = demo.folder.path();
    let all = || {
        let files = [
            "cakrawala.toml",
            "layout/b.toml",
            "layout/chart-rows.toml",
            "charts/rows.toml",
            "stories/b.md",
            "b.sql",
        ];
        files.map(|file| std::fs::read_to_string(folder.join(file)).ok())
    };
    let cards = json!({ "cards": { "b": { "after": "a", "by": [4, 9] }, "chart-rows": { "after": "b", "by": [4, 0] } } });
    until_seen(&board, "the steps", |state| state["order"].is_array());
    assert_eq!(board.post("/api/at/1/places", &cards).status, 200);
    let before = all();
    assert!(before.iter().all(Option::is_some));

    // A wire, and then the step.
    let wire = json!({ "do": "disconnect", "step": "b", "input": "a", "from": { "step": "a" } });
    demo.write("b.sql", "SELECT 2 AS n");
    let id = change(wire.clone());
    assert_ne!(all()[0], before[0]);
    assert_eq!(undo(&id).status, 200);
    assert_eq!(all()[..5], before[..5]);
    let first = change(json!({ "do": "delete", "step": "b" }));
    assert_eq!(all()[1], None);
    assert_eq!(undo(&first).status, 200);
    assert_eq!(all()[..5], before[..5]);
    let state = until_seen(&board, "that it is back", |state| {
        state["order"].as_array().map(Vec::len) == Some(2)
    });
    assert_eq!(state["places"]["b"]["by"], json!([4.0, 9.0]));
    assert_eq!(state["run"], Value::Null);
    // Only once.
    assert_eq!(undo(&first).status, 409);

    // A chart.
    let version = state["charts"][0]["version"].clone();
    let delete = json!({ "change": { "do": "delete", "chart": "rows", "version": version } });
    let answer = board.post("/api/at/1/charts", &delete).json();
    assert_eq!((&all()[2], &all()[3]), (&None, &None));
    assert_eq!(undo(&answer["undo"]).status, 200);
    assert_eq!(all()[..5], before[..5]);
    assert_eq!(board.state()["charts"][0]["name"], "rows");

    // Only the last one, and nothing that somebody changed.
    let old = change(wire);
    let last = change(json!({ "do": "delete", "step": "b" }));
    assert_eq!(undo(&old).status, 409);
    let text = common::read(&folder.join("cakrawala.toml"));
    demo.write("cakrawala.toml", &format!("{text}# more\n"));
    let now = all();
    let refused = undo(&last);
    assert_eq!(refused.status, 409);
    assert_eq!(
        refused.json()["message"],
        "Nothing was brought back: `cakrawala.toml` changed after that"
    );
    assert_eq!(all(), now);

    // What takes nothing away has nothing to undo.
    assert_eq!(
        change(json!({ "do": "rename", "step": "a", "name": "c" })),
        Value::Null
    );
}

/// One more than the canvas shows would hide another one without a word.
#[test]
fn a_chart_comes_back_only_if_there_is_room_for_it() {
    let demo = small();
    for i in 0..100 {
        demo.write(&format!("charts/c{i:02}.toml"), "table = \"a\"\n");
    }
    let board = Board::start(&demo, false);
    let state = until_seen(&board, "the charts", |state| {
        state["order"].is_array() && state["charts"].as_array().map(Vec::len) == Some(100)
    });
    let charts = |change: Value| {
        let answer = board.post("/api/at/1/charts", &json!({ "change": change }));
        assert_eq!(answer.status, 200, "{}", answer.json());
        answer.json()
    };
    let version = &state["charts"][0]["version"];
    let id = charts(json!({ "do": "delete", "chart": "c00", "version": version }))["undo"].clone();
    let shows = json!({ "table": "a", "title": "zzz" });
    let new = charts(json!({ "do": "add", "shows": shows }))["chart"].clone();
    let undo = || board.post("/api/at/1/undo", &json!({ "id": id }));
    let refused = undo();
    assert_eq!(refused.status, 409);
    assert_eq!(
        refused.json()["message"],
        "Nothing was brought back: A project can have 100 charts on the canvas. Delete one first"
    );
    let folder = demo.folder.path().join("charts");
    assert!(!folder.join("c00.toml").exists());
    // With room for it, the same number still works.
    let new = new.as_str().expect("a name");
    std::fs::remove_file(folder.join(format!("{new}.toml"))).expect("delete");
    assert_eq!(undo().status, 200);
    assert!(folder.join("c00.toml").exists());
}

/// A step can get another name in a second window, while the chart is gone.
#[test]
fn a_chart_that_comes_back_knows_the_new_name_of_its_step() {
    let demo = only_sql(
        "[nodes.daily]\ncode = \"daily.sql\"\n",
        &[
            ("daily.sql", "SELECT 1 AS n"),
            ("charts/rows.toml", "# Mine\r\ntable = \"daily\"\r\n"),
        ],
    );
    let board = Board::start(&demo, false);
    let state = until_seen(&board, "the chart", |state| {
        state["order"].is_array() && state["charts"].as_array().map(Vec::len) == Some(1)
    });
    let place = json!({ "cards": { "chart-rows": { "after": "daily", "by": [4, 0] } } });
    assert_eq!(board.post("/api/at/1/places", &place).status, 200);
    let version = &state["charts"][0]["version"];
    let delete = json!({ "change": { "do": "delete", "chart": "rows", "version": version } });
    let gone = board.post("/api/at/1/charts", &delete).json();
    let rename = json!({ "change": { "do": "rename", "step": "daily", "name": "days" } });
    assert_eq!(board.post("/api/at/1/change", &rename).status, 200);
    let undone = board.post("/api/at/1/undo", &json!({ "id": gone["undo"] }));
    assert_eq!(undone.status, 200, "{}", undone.json());
    let text = |file: &str| std::fs::read_to_string(demo.folder.path().join(file)).expect(file);
    assert_eq!(text("charts/rows.toml"), "# Mine\r\ntable = \"days\"\r\n");
    assert_eq!(
        text("layout/chart-rows.toml"),
        "after = \"days\"\nby = [4, 0]\n"
    );
    let state = until_seen(&board, "the chart again", |state| {
        state["charts"].as_array().map(Vec::len) == Some(1)
    });
    assert_eq!(state["charts"][0]["mistake"], Value::Null);
}

/// What comes back is what was there, also its line ends, and nobody has said yes to it.
#[test]
fn a_step_that_comes_back_still_needs_its_yes() {
    let demo = cafe();
    let file = demo.folder.path().join("cakrawala.toml");
    let text = common::read(&file).replace('\n', "\r\n");
    demo.write("cakrawala.toml", &text);
    let board = Board::start(&demo, false);
    let asked = |state: &Value| state["question"].to_string().contains("busiest");
    let question = until_seen(&board, "a question", asked)["question"].clone();
    let delete = json!({ "change": { "do": "delete", "step": "busiest" } });
    let answer = board.post("/api/at/1/change", &delete);
    assert_eq!(answer.status, 200, "{}", answer.json());
    until_seen(&board, "that it is gone", |state| !asked(state));
    let id = &answer.json()["undo"];
    let undone = board.post("/api/at/1/undo", &json!({ "id": id }));
    assert_eq!(undone.status, 200, "{}", undone.json());
    assert_eq!(std::fs::read_to_string(&file).expect("read"), text);
    let state = until_seen(&board, "the question again", asked);
    assert_eq!(state["question"], question);
}

/// A step can say how a chart looks. The page gets only what can be set.
#[test]
fn the_look_of_a_chart_comes_from_a_step() {
    let demo = Demo::new(
        "[nodes.style]\ncode = \"style.py\"\ngives = { good = \"json\", odd = \"json\", long = \"json\", note = \"txt\" }\n",
        &[(
            "style.py",
            "def run():\n    names = {str(i): 'x' * 1000 for i in range(400)}\n    \
             return {'good': {'colours': {'Sat': 'orange'}}, 'odd': {'lines': [{'at': 'x'}]}, \
             'long': {'names': names}, 'note': 'hi'}\n",
        )],
    );
    demo.write("pyproject.toml", PYPROJECT);
    demo.write("uv.lock", LOCK);
    let board = Board::start(&demo, true);
    let ask = |name: &str| board.get(&format!("/api/at/1/steps/style/style?result={name}"));
    assert_eq!(ask("good").json()["error"], "no_result");
    board.run(&json!({ "step": "style" }));
    assert_eq!(
        ask("good").json(),
        json!({ "colours": { "Sat": "orange" } })
    );
    assert_eq!(
        ask("odd").json()["message"],
        "`style` cannot be used, in `lines[0].at`: `at` must be a number"
    );
    assert_eq!(
        ask("long").json()["message"],
        "`style` is too long to say how a chart looks"
    );
    assert_eq!(ask("note").json()["error"], "no_result");
}

#[test]
fn the_page_knows_every_part_and_what_it_takes() {
    let demo = Demo::new("", &[]);
    let all = Board::start(&demo, true).get("/api/parts").json();
    let histogram = all.as_array().expect("parts").iter();
    let mut histogram = histogram.filter(|part| part["name"] == "histogram");
    let histogram = histogram.next().expect("histogram");
    assert_eq!(histogram["group"], "How numbers spread");
    assert_eq!(histogram["settings"][0]["takes"], json!({ "is": "table" }));
    assert_eq!(histogram["settings"][0]["is_needed"], true);
}

/// A ready-made part names its results itself, so the page asks for all of it at once.
#[test]
fn a_ready_made_part_is_counted_for_the_page() {
    let demo = cafe();
    demo.write(
        "views/week.toml",
        "[[card]]\nshow = { part = \"histogram\", from = \"daily\", of = \"cups\", bins = 2 }\n",
    );
    let board = Board::start(&demo, true);
    let show = &board.state()["views"][0]["cards"][0]["show"];
    assert_eq!(show["part"], "histogram");
    let ask = |show: &Value| board.post("/api/at/1/figure", &json!({ "show": show }));
    assert_eq!(ask(show).json()["error"], "no_result");
    board.run(&json!({ "step": "daily" }));
    let figure = ask(show).json();
    assert_eq!(
        (&figure["is"], &figure["about"]),
        (&json!("chart"), &json!("cups, 2 rows"))
    );
    assert_eq!(figure["marks"][0]["bins"][1]["value"], 1.0);
    // Data too, without a run.
    let of_data = json!({ "part": "histogram", "settings": { "from": "sales", "of": "cups" } });
    assert_eq!(ask(&of_data).json()["about"], "cups, 3 rows");
    let wrong = json!({ "part": "histogram", "settings": { "from": "daily", "of": "cupps" } });
    assert_eq!(
        ask(&wrong).json()["message"],
        "`daily` has no column `cupps`. Did you mean `cups`?"
    );
    for odd in [
        json!({ "part": "pie", "settings": {} }),
        json!({ "part": "histogram", "settings": { "from": "daily" } }),
        json!({ "part": "histogram", "settings": { "from": "daily", "of": "cups", "bins": 1e9 } }),
        json!({ "part": "histogram", "settings": { "from": "daily", "of": "cups", "sql": "1" } }),
    ] {
        assert_eq!(ask(&odd).json()["error"], "bad_question", "{odd}");
    }
    let nowhere = json!({ "part": "histogram", "settings": { "from": "../x", "of": "cups" } });
    assert_eq!(ask(&nowhere).json()["error"], "no_step");
}

/// The page gets one image after the other, and nothing else from their folder.
#[test]
fn the_images_of_a_folder_are_shown() {
    let demo = cafe();
    for (name, content) in [
        ("photos/a b.gif", "GIF89a first"),
        ("photos/more/c.gif", "GIF89a second"),
        ("photos/page.gif", "<script>alert(1)</script>"),
        ("photos/.hidden.gif", "GIF89a hidden"),
        ("photos/notes.txt", "GIF89a notes"),
        ("outside.gif", "GIF89a outside"),
    ] {
        demo.write(name, content);
    }
    let mut file = common::read(&demo.folder.path().join("cakrawala.toml"));
    file += "\n[nodes.photos]\ndata = \"photos\"\n\n[nodes.one]\ndata = \"outside.gif\"\n";
    demo.write("cakrawala.toml", &file);
    let show = json!({ "part": "image_grid", "settings": { "images": "photos" } });

    let board = Board::start(&demo, true);
    let figure = board
        .post("/api/at/1/figure", &json!({ "show": show }))
        .json();
    let files = figure["images"].as_array().expect("images").iter();
    let files: Vec<&Value> = files.map(|one| &one["file"]).collect();
    assert_eq!(files, ["a b.gif", "more/c.gif", "page.gif"]);
    let image = |rest: &str| board.get(&format!("/api/at/1/steps/{rest}"));
    let shown = image("photos/image?name=a%20b.gif");
    assert_eq!(shown.text(), "GIF89a first");
    assert_eq!(shown.header("content-type"), Some("image/gif"));
    let policy = shown.header("content-security-policy").expect("policy");
    assert!(policy.contains("sandbox"), "{policy}");
    assert_eq!(
        image("photos/image?name=more%2Fc.gif").text(),
        "GIF89a second"
    );
    assert_eq!(image("one/image").text(), "GIF89a outside");
    for no in [
        "photos/image",
        "photos/image?name=",
        "photos/image?name=page.gif",
        "photos/image?name=.hidden.gif",
        "photos/image?name=gone.gif",
        "photos/image?name=..%2Foutside.gif",
        "photos/image?name=more%2F..%2F..%2Foutside.gif",
        "one/image?name=outside.gif",
        "sales/image",
        "nobody/image",
    ] {
        assert_eq!(image(no).status, 404, "{no}");
    }
    let start = "GET /api/at/1/steps/one/image";
    assert_eq!(board.raw(start, &[("Host", &board.host)], "").status, 401);
}

/// The page has only what it draws, and asks for the rest of a row when the pointer rests on it.
#[test]
fn the_row_of_a_point_is_read_for_the_page() {
    let demo = cafe();
    let board = Board::start(&demo, true);
    let ask = |settings: Value, at: Value| {
        let show = json!({ "part": "scatter_plot", "settings": settings });
        board.post("/api/at/1/figure/row", &json!({ "show": show, "at": at }))
    };
    let show = json!({ "from": "sales", "across": "cups", "of": "cups" });
    let row = ask(show.clone(), json!([5, 5])).json();
    let names: Vec<&str> = row
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(names, ["date"], "{row}");
    assert_eq!(ask(show.clone(), json!([-1, 5])).json(), json!([]));
    assert_eq!(
        ask(json!({}), json!([5, 5])).json()["error"],
        "bad_question"
    );
    for odd in [json!(["1", 5]), json!([5]), json!(null)] {
        assert_eq!(ask(show.clone(), odd.clone()).status, 422, "{odd}");
    }
}

/// Views name results. Whoever changes one, the page has it soon, and nothing runs for it.
#[test]
fn views_are_read_and_changed_and_their_charts_are_drawn() {
    let demo = cafe();
    demo.write(
        "views/week.toml",
        "title = \"This week\"\n\n# by Ana\n[[card]]\nacross = \"date\"\n\
         draw = [{ bars = \"cups\", from = \"daily\" }]\n\n[[card]]\nvalue = \"dayly\"\n",
    );
    let board = Board::start(&demo, true);
    let state = board.state();
    let view = &state["views"][0];
    assert_eq!(
        (&view["name"], &view["title"]),
        (&json!("week"), &json!("This week"))
    );
    assert_eq!(view["cards"][0]["draw"][0]["from"], "daily");
    let mistake = &view["cards"][1]["mistake"];
    assert_eq!(mistake["line"], 9);
    assert_eq!(
        mistake["message"],
        "there is no step `dayly`. Did you mean `daily`?"
    );

    let bars = "/api/at/1/steps/daily/drawn?way=bars&across=date&column=cups";
    assert_eq!(board.get(bars).json()["error"], "no_result");
    board.run(&json!({ "step": "daily" }));
    let drawn = board.get(bars).json();
    let day = 1_796_083_200_000.0;
    assert_eq!(
        drawn,
        json!({
            "across": "day", "all_rows": 2, "is_part": false,
            "points": [[day, [7.0]], [day + 86_400_000.0, [5.0]]],
        })
    );
    // Data can be drawn too.
    let sales = board.get("/api/at/1/steps/sales/drawn?way=points&across=date&column=cups");
    assert_eq!(sales.json()["all_rows"], 3);
    let wrong = board.get("/api/at/1/steps/daily/drawn?way=line&across=date&column=cupps");
    let wrong = wrong.json();
    assert_eq!(
        wrong["message"],
        "`daily` has no column `cupps`. Did you mean `cups`?"
    );
    for odd in [
        "way=pie&across=date&column=cups",
        "way=band&across=date&column=cups",
    ] {
        let odd = board.get(&format!("/api/at/1/steps/daily/drawn?{odd}"));
        assert_eq!(odd.json()["error"], "bad_question");
    }

    let folder = demo.folder.path();
    let week = || common::read(&folder.join("views/week.toml"));
    let version = view["version"].clone();
    let set = json!({
        "do": "set_card", "view": "week", "version": version, "at": 1,
        "shows": { "value": "busiest.day" },
    });
    let answer = board.post("/api/at/1/views", &set);
    assert_eq!(answer.json(), json!({ "view": "week" }));
    assert!(week().contains("# by Ana\n") && week().ends_with("value = \"busiest.day\"\n"));
    let state = board.state();
    assert_eq!(state["views"][0]["cards"][1]["mistake"], Value::Null);
    // The page of somebody else still has the old one.
    let late = board.post("/api/at/1/views", &set).json();
    assert_eq!(late["error"], "trouble");

    let looks = state["looks"].clone();
    demo.write("views/more.toml", "title = \"More\"\n");
    let state = until_seen(&board, "another view", |state| {
        state["views"]
            .as_array()
            .is_some_and(|views| views.len() == 2)
    });
    assert_eq!(state["looks"], looks);
    let new = json!({ "do": "add_view", "title": "../../Mine" });
    assert_eq!(board.post("/api/at/1/views", &new).json()["view"], "mine");
    let odd = json!({ "do": "add_view", "title": "a", "file": "/etc/passwd" });
    assert_eq!(board.post("/api/at/1/views", &odd).status, 422);

    let rename = json!({ "change": { "do": "rename", "step": "daily", "name": "days" } });
    assert_eq!(board.post("/api/at/1/change", &rename).status, 200);
    assert!(week().contains("from = \"days\""), "{}", week());
    let state = until_seen(&board, "the new name", |state| {
        state["order"]
            .as_array()
            .is_some_and(|all| all.contains(&json!("days")))
    });
    assert_eq!(state["views"][1]["name"], "more");
    assert_eq!(state["views"][2]["cards"][0]["mistake"], Value::Null);
}

#[test]
fn a_chart_stands_beside_its_step_and_runs_nothing() {
    let demo = cafe();
    let board = Board::start(&demo, true);
    assert_eq!(board.state()["charts"], json!([]));
    board.run(&json!({ "step": "daily" }));
    let before = board.state()["last_run"].clone();
    let send = |change: &Value| board.post("/api/at/1/charts", change);
    let shows = json!({ "show": {
        "part": "bar_chart", "settings": { "from": "daily", "across": "date", "of": "cups" },
    } });
    let place = json!({ "after": "daily", "by": [4, -3] });
    let add = json!({ "change": { "do": "add", "shows": shows }, "place": place });
    assert_eq!(send(&add).json(), json!({ "chart": "bar_chart" }));
    let second = json!({ "change": { "do": "add", "shows": shows } });
    assert_eq!(send(&second).json(), json!({ "chart": "bar_chart_2" }));
    let state = board.state();
    assert_eq!(state["last_run"], before);
    assert_eq!(state["charts"][0]["cards"][0]["show"]["part"], "bar_chart");
    assert_eq!(state["places"]["chart-bar_chart"]["after"], "daily");
    assert_eq!(state["places"].get("chart-bar_chart_2"), None);

    // It is moved like a step.
    let cards = json!({ "cards": { "chart-bar_chart_2": { "after": "daily", "by": [4, 9] } } });
    assert_eq!(board.post("/api/at/1/places", &cards).status, 200);
    let nobody = json!({ "cards": { "chart-none": { "by": [1, 1] } } });
    assert_eq!(
        board.post("/api/at/1/places", &nobody).json()["error"],
        "no_step"
    );
    let folder = demo.folder.path();
    let of_second = folder.join("layout/chart-bar_chart_2.toml");

    // One with a wrong name has no place, and holds up no other.
    demo.write("charts/My-Chart.toml", "table = \"daily\"\n");
    let all = json!({ "cards": { "chart-My-Chart": { "by": [1, 1] }, "chart-bar_chart_2": { "after": "daily", "by": [4, 12] } } });
    assert_eq!(board.post("/api/at/1/places", &all).status, 200);
    let places = board.state()["places"].clone();
    assert_eq!(places["chart-bar_chart_2"]["by"], json!([4.0, 12.0]));
    assert!(!folder.join("layout/chart-My-Chart.toml").exists());
    std::fs::remove_file(folder.join("charts/My-Chart.toml")).expect("removed");
    assert!(of_second.exists());

    // It goes along when its step gets another name, and so does its place.
    let rename = json!({ "change": { "do": "rename", "step": "daily", "name": "days" } });
    assert_eq!(board.post("/api/at/1/change", &rename).status, 200);
    let state = until_seen(&board, "the new name", |state| {
        state["order"]
            .as_array()
            .is_some_and(|all| all.contains(&json!("days")))
    });
    for chart in 0..2 {
        let card = &state["charts"][chart]["cards"][0];
        assert_eq!(card["show"]["settings"]["from"], "days");
        assert_eq!(card["mistake"], Value::Null);
    }
    assert_eq!(state["places"]["chart-bar_chart"]["after"], "days");

    // Another chart runs nothing, and with a chart goes its place.
    let looks = state["looks"].clone();
    let line = json!({ "show": {
        "part": "line_chart", "settings": { "from": "days", "across": "date", "of": "cups" },
    } });
    let version = &state["charts"][0]["version"];
    let set = json!({ "change": { "do": "set", "chart": "bar_chart", "version": version, "shows": line } });
    assert_eq!(send(&set).status, 200);
    assert_eq!(send(&set).json()["error"], "trouble");
    let version = &state["charts"][1]["version"];
    let delete =
        json!({ "change": { "do": "delete", "chart": "bar_chart_2", "version": version } });
    assert_eq!(send(&delete).status, 200);
    assert!(!of_second.exists());
    let state = board.state();
    assert_eq!(state["charts"].as_array().map(Vec::len), Some(1));
    assert_eq!(state["charts"][0]["cards"][0]["show"]["part"], "line_chart");
    assert_eq!((&state["looks"], &state["run"]), (&looks, &Value::Null));
    let odd = json!({ "change": { "do": "delete", "chart": "a", "version": "", "file": "/etc" } });
    assert_eq!(send(&odd).status, 422);
}

/// A project from a stranger can have any name in it. It is no path for us.
#[test]
fn a_step_with_the_name_of_a_path_takes_no_file_along() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\n[nodes.\"../../victim\"]\ncode = \"a.sql\"\n",
        &[
            ("a.sql", "SELECT 1 AS n"),
            ("layout/a.toml", "by = [1, 1]\n"),
        ],
    );
    let victim = demo.folder.path().parent().expect("a folder");
    let victim = victim.join("victim.toml");
    std::fs::write(&victim, "").expect("write");
    let board = Board::start(&demo, false);
    for change in [
        json!({ "do": "rename", "step": "../../victim", "name": "b" }),
        json!({ "do": "delete", "step": "../../victim" }),
    ] {
        board.post("/api/at/1/change", &json!({ "change": change }));
        assert!(victim.exists(), "{change}");
    }
    std::fs::remove_file(&victim).expect("remove");
}

#[test]
fn the_page_knows_what_a_step_may_do() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\n\
         [nodes.said]\nrun = [\"echo\", \"{days}\", \"{word}\"]\ngives = \"txt\"\n\
         settings = { days = 7, word = \"7\" }\nallow = [\"network\", \"/data\"]\n",
        &[("a.sql", "SELECT 1 AS n")],
    );
    let board = Board::start(&demo, false);
    let state = board.get("/api/at/1/state").json();
    assert_eq!(
        step(&state, "a")["setup"],
        json!({ "settings": null, "may": null, "knobs": [] })
    );
    // Nothing but the project file says anything about them.
    let set = |name: &str, takes: &str, value: &str| {
        json!({
            "name": name, "takes": takes, "options": null, "value": value, "usual": null,
            "is_set": true, "can_go_back": false, "is_extra": true,
        })
    };
    let expected = json!({
        "settings": [{ "name": "days", "value": "7" }, { "name": "word", "value": "\"7\"" }],
        "may": { "network": true, "gpu": false, "everything": false, "paths": ["/data"] },
        "knobs": [set("days", "number", "7"), set("word", "text", "7")],
    });
    assert_eq!(step(&state, "said")["setup"], expected);
}

#[test]
fn code_is_changed_from_the_page() {
    let demo = only_sql(
        "[nodes.a]\ncode = \"a.sql\"\n\
         [nodes.told]\nrun = [\"bash\", \"told.sh\"]\ngives = \"txt\"\n\
         [nodes.said]\nrun = [\"echo\", \"hello \u{202e}you\"]\ngives = \"txt\"\n",
        &[("a.sql", "SELECT 1 AS n"), ("told.sh", "echo told\n")],
    );
    let board = Board::start(&demo, false);
    let code = |step: &str| board.get(&format!("/api/at/1/steps/{step}/code")).json();
    let write = |new: &Value| board.post("/api/at/1/steps/a/code", new);

    // Before the yes too, because one has to be able to correct what one would allow.
    let first = code("a");
    assert_eq!(first["why"], Value::Null);
    let new = json!({ "text": "SELECT 2 AS n", "before": first["version"] });
    let written = write(&new).json();
    assert_eq!(written["now"], Value::Null, "{written}");
    let file = demo.folder.path().join("a.sql");
    assert_eq!(common::read(&file), "SELECT 2 AS n");
    assert_eq!(code("a")["version"], written["version"]);

    // Two at once: the second one hears what is there, and writes nothing.
    let new = json!({ "text": "SELECT 3 AS n", "before": first["version"] });
    let refused = write(&new).json();
    assert_eq!(refused["version"], Value::Null);
    assert_eq!(refused["now"]["text"], "SELECT 2 AS n");
    assert_eq!(common::read(&file), "SELECT 2 AS n");
    let new = json!({
        "text": "SELECT 3 AS n",
        "before": refused["now"]["version"],
        "other": "SELECT 2 AS n",
    });
    assert_eq!(write(&new).status, 200);
    assert_eq!(common::read(&file), "SELECT 3 AS n");

    // The board sees it like any other change, also a mistake, which can be corrected here.
    let broken = json!({ "text": "SELECT 1 +", "before": code("a")["version"] });
    let broken = write(&broken).json();
    until_seen(&board, "a mistake", |state| {
        !state["mistakes"].is_null() || !step(state, "a")["mistake"].is_null()
    });
    assert_eq!(code("a")["text"], "SELECT 1 +");
    let good = json!({ "text": "SELECT 4 AS n\n", "before": broken["version"] });
    assert_eq!(write(&good).status, 200);
    until_seen(&board, "no mistake", |state| {
        state["mistakes"].is_null() && step(state, "a")["mistake"].is_null()
    });

    let told = code("told");
    assert_eq!(told["run"], "bash told.sh");
    assert_eq!(
        (&told["file"], &told["text"]),
        (&json!("told.sh"), &json!("echo told\n"))
    );
    assert!(told["version"].is_string());
    let said = code("said");
    // It is read here before the yes, so nothing in it may look like something else.
    let quote = if cfg!(windows) { '"' } else { '\'' };
    let run = format!("echo {quote}hello \\u{{202e}}you{quote}");
    assert_eq!(said["run"], run);
    assert_eq!(
        (&said["text"], &said["version"]),
        (&Value::Null, &Value::Null)
    );
    assert!(said["why"].is_string());

    let odd = json!({ "text": "x", "before": "", "file": "/etc/passwd" });
    assert_eq!(write(&odd).status, 422);
    let nobody = board.post("/api/at/1/steps/nobody/code", &new);
    assert_eq!(nobody.json()["error"], "trouble");
    // More than fits into other questions, but not without an end.
    let long = "-".repeat(1024 * 1024);
    let long = json!({ "text": long, "before": code("a")["version"] });
    assert_eq!(write(&long).status, 200);
    // Only a little too long. The board does not read on, and on a Mac the answer is lost if
    // much is still on its way.
    let endless = json!({ "text": "-".repeat(32 * 1024 * 1024), "before": "" });
    assert_eq!(write(&endless).status, 413);
}

/// The project does not load, but its code can be read and corrected.
#[test]
fn code_is_changed_while_the_project_has_mistakes() {
    let demo = small();
    demo.write("a.sql", "SELECT 1 AS n; SELECT 2");
    let board = Board::start(&demo, false);
    let code = board.get("/api/at/1/steps/a/code").json();
    assert_eq!(code["text"], "SELECT 1 AS n; SELECT 2");
    let new = json!({ "text": "SELECT 1 AS n", "before": code["version"] });
    assert_eq!(board.post("/api/at/1/steps/a/code", &new).status, 200);
    board.until("no mistake", |state| {
        state["mistakes"].is_null() && step(state, "a")["mistake"].is_null()
    });
}

/// Starts it as a program that shows the board itself, and gives the first line that it gets.
fn launched(demo: &Demo, more: &[&str]) -> (std::process::Child, Value) {
    let mut command = command(demo, &[&["board", "--launcher"], more].concat(), false);
    let mut child = command.stdin(Stdio::piped()).spawn().expect("start");
    let mut line = String::new();
    let mut said = std::io::BufReader::new(child.stdout.take().expect("output"));
    said.read_line(&mut line).expect("a line");
    (child, serde_json::from_str(&line).expect("JSON"))
}

#[test]
fn another_launcher_gets_one_line_and_the_core_ends_with_it() {
    let demo = small();
    // It can start without a project, so that the user chooses one.
    let (mut child, said) = launched(&demo, &[]);
    assert_eq!(said["door"], 1);
    let host = said["address"].as_str().expect("an address");
    let host = host.strip_prefix("http://").expect("http");
    let ask = |key: &str| {
        let mut stream = std::net::TcpStream::connect(host).expect("connect");
        let request = format!(
            "GET /api/tabs HTTP/1.1\r\nConnection: close\r\nHost: {host}\r\nCakrawala-Key: {key}\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).expect("ask");
        let mut answer = String::new();
        stream.read_to_string(&mut answer).expect("an answer");
        answer
    };
    let key = said["key"].as_str().expect("a key");
    assert!(ask(key).contains(r#""tabs":[]"#), "{}", ask(key));
    assert!(ask("wrong").contains("no_key"));

    // Another start brings its project to the one that is there.
    let folder = demo.folder.path().to_str().expect("text");
    let (mut second, said) = launched(&demo, &[folder]);
    assert!(
        said["opened"]
            .as_str()
            .is_some_and(|how| how.contains("is now a tab")),
        "{said}"
    );
    assert!(second.wait().expect("an end").success());
    assert!(ask(key).contains(r#""at":1"#), "{}", ask(key));
    let (mut third, said) = launched(&demo, &[]);
    assert!(
        said["problem"]
            .as_str()
            .is_some_and(|why| why.contains("open already")),
        "{said}"
    );
    assert!(!third.wait().expect("an end").success());
    let (mut wrong, said) = launched(&demo, &["nowhere"]);
    assert!(
        said["problem"]
            .as_str()
            .is_some_and(|why| why.contains("no project")),
        "{said}"
    );
    assert!(!wrong.wait().expect("an end").success());

    // A launcher that is gone closes this too, however it ended.
    drop(child.stdin.take());
    let since = std::time::Instant::now();
    while child.try_wait().expect("a look").is_none() {
        assert!(since.elapsed() < LONG, "it is still there");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The input can be closed from the beginning. Then it still says how it went, each time.
#[test]
fn the_one_line_is_there_also_if_the_launcher_is_gone_at_once() {
    let demo = small();
    let folder = demo.folder.path().to_str().expect("text");
    for _ in 0..5 {
        let mut command = command(&demo, &["board", "--launcher", folder], false);
        let ended = command.stdin(Stdio::null()).output().expect("start");
        let said: Value = serde_json::from_slice(&ended.stdout).expect("one line of JSON");
        assert!(said["address"].is_string(), "{said}");
        assert!(ended.status.success());
    }
}

/// Neither of them can be ended with Ctrl-C by the one who reads this.
#[test]
fn who_is_told_that_one_is_open_hears_what_to_do() {
    let demo = small();
    let _board = Board::start(&demo, false);
    let (mut app, said) = launched(&demo, &[]);
    let why = said["problem"].as_str().expect("a problem");
    assert!(why.contains("or in a browser"), "{why}");
    assert!(!app.wait().expect("an end").success());
}

#[test]
fn a_board_in_a_terminal_goes_to_the_app_that_is_open() {
    let demo = small();
    let (_app, said) = launched(&demo, &[]);
    assert!(said["address"].is_string(), "{said}");
    let told = cakrawala(&demo, &["board", "--no-open", "--terminal"], "", false);
    let output = told.output;
    assert!(output.contains("now a tab in the Cakrawala"), "{output}");
    assert!(output.contains("terminal was decided"), "{output}");
    assert!(!output.contains("Ctrl-C"), "{output}");
}

/// Starts it as an app does, and gives a way to ask about the settings.
fn app(demo: &Demo) -> (std::process::Child, impl FnMut(Value) -> Value, Value) {
    let folder = demo.folder.path().to_str().expect("text").to_owned();
    let mut command = command(demo, &["board", "--launcher", &folder], false);
    let mut child = command.stdin(Stdio::piped()).spawn().expect("start");
    let mut said = std::io::BufReader::new(child.stdout.take().expect("output"));
    let mut input = child.stdin.take().expect("input");
    let mut line = String::new();
    said.read_line(&mut line).expect("a line");
    let first = serde_json::from_str(&line).expect("JSON");
    let ask = move |question: Value| {
        writeln!(input, "{question}").expect("ask");
        let mut line = String::new();
        said.read_line(&mut line).expect("an answer");
        serde_json::from_str(&line).expect("JSON")
    };
    (child, ask, first)
}

#[test]
fn an_app_reads_and_changes_the_settings() {
    let demo = small();
    let file = demo.home.path().join("settings.toml");
    let (_child, mut ask, _) = app(&demo);
    let usual = ask(json!({ "id": 7, "settings": {} }));
    assert_eq!(usual["id"], 7);
    let settings = &usual["settings"];
    assert_eq!(settings["ask_from"], "extreme");
    assert_eq!(settings["terminal"], false);
    assert!(
        settings["time"].is_null() && settings["memory"].is_null(),
        "{usual}"
    );
    assert!(settings["version"].is_string());
    assert!(!file.exists(), "asking writes nothing");

    let change =
        json!({ "id": 8, "settings": { "ask_from": "heavy", "time": "2 h", "memory": "none" } });
    let changed = ask(change);
    assert_eq!(changed["settings"]["time"], "2 h", "{changed}");
    let text = std::fs::read_to_string(&file).expect("the file");
    assert!(
        text.contains("ask_from = \"heavy\"") && text.contains("2 h"),
        "{text}"
    );
    let back = ask(json!({ "id": 9, "settings": { "time": null } }));
    assert!(
        back["settings"]["time"].is_null() && back["settings"]["memory"] == "none",
        "{back}"
    );

    // Nothing that is wrong gets into the file, and what is wrong there already is not touched.
    let before = std::fs::read_to_string(&file).expect("the file");
    let wrong = ask(json!({ "id": 10, "settings": { "time": "long" } }));
    assert!(
        wrong["problem"]
            .as_str()
            .is_some_and(|why| why.contains("`time`")),
        "{wrong}"
    );
    assert!(ask(json!({ "id": 11, "limit": 1 }))["problem"].is_string());
    assert_eq!(std::fs::read_to_string(&file).expect("the file"), before);
    demo.set("ask = 1\n");
    let broken = ask(json!({ "id": 12, "settings": { "time": "1 h" } }));
    assert!(
        broken["problem"]
            .as_str()
            .is_some_and(|why| why.contains("settings.toml:1:")),
        "{broken}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("the file"),
        "ask = 1\n"
    );
}

/// Who starts Cakrawala for the first time has no project.
#[test]
fn an_app_makes_a_project_around_a_file() {
    let demo = small();
    let (_child, mut ask, _) = app(&demo);
    let around = tempfile::tempdir().expect("folder");
    let at = |path: &str| around.path().join(path);
    std::fs::write(at("Sales 2027.csv"), "day,cups\n1,90\n2,80\n").expect("write");

    // First it says what it would be called, and makes nothing.
    let place = ask(json!({ "id": 1, "place": { "data": at("Sales 2027.csv") } }));
    assert_eq!(
        (&place["id"], &place["place"]["name"]),
        (&json!(1), &json!("Sales 2027"))
    );
    let folder = place["place"]["folder"].as_str().expect("a folder");
    assert!(
        folder.ends_with("Sales-2027") && folder.contains("Cakrawala"),
        "{folder}"
    );
    std::fs::create_dir_all(at("mine/Sales-2027")).expect("create");
    let mine = ask(json!({ "id": 1, "place": { "name": "Sales 2027", "around": at("mine") } }));
    assert_eq!(
        mine["place"]["folder"],
        json!(at("mine").join("Sales-2027-2"))
    );
    let wrong = ask(json!({ "id": 1, "place": { "name": "a", "around": "b" } }));
    assert!(wrong["problem"].is_string(), "{wrong}");

    let new =
        json!({ "name": "Sales 2027", "folder": at("made/sales"), "data": at("Sales 2027.csv") });
    let made = ask(json!({ "id": 2, "new": new }));
    assert_eq!(made["project"]["step"], "sales_2027", "{made}");
    // It is a tab already, beside the one of the start.
    assert_eq!(made["project"]["at"], 2);
    let project = at("made/sales");
    let text = std::fs::read_to_string(project.join("cakrawala.toml")).expect("the project");
    assert_eq!(
        text,
        "[project]\nname = \"Sales 2027\"\nformat = 1\n\n[nodes.sales_2027]\ndata = \"data/Sales 2027.csv\"\n"
    );
    assert!(at("Sales 2027.csv").exists(), "the original stays");
    let copied = std::fs::read(project.join("data/Sales 2027.csv")).expect("the copy");
    assert_eq!(
        copied,
        std::fs::read(at("Sales 2027.csv")).expect("the original")
    );

    // Nothing that is there already is touched.
    let again = ask(json!({ "id": 3, "new": { "name": "other", "folder": project } }));
    let why = again["problem"].as_str().unwrap_or_default();
    assert!(why.contains("something in it already"), "{again}");
    assert_eq!(
        std::fs::read_to_string(at("made/sales/cakrawala.toml")).expect("the project"),
        text
    );

    // What does not work leaves nothing behind.
    for (data, says) in [
        (at("nowhere.csv"), "nowhere.csv"),
        (around.path().to_owned(), "inside"),
    ] {
        let new = json!({ "name": "other", "folder": at("other"), "data": data });
        let said = ask(json!({ "id": 4, "new": new }));
        assert!(
            said["problem"]
                .as_str()
                .is_some_and(|why| why.contains(says)),
            "{said}"
        );
        assert!(!at("other").exists());
    }
    for (name, folder) in [("", at("other")), ("x", "other".into())] {
        let said = ask(json!({ "id": 5, "new": { "name": name, "folder": folder } }));
        assert!(said["problem"].is_string(), "{said}");
    }
}

#[test]
fn an_app_makes_a_project_around_a_folder_and_an_empty_one() {
    let demo = small();
    let (_child, mut ask, _) = app(&demo);
    let around = tempfile::tempdir().expect("folder");
    let at = |path: &str| around.path().join(path);
    std::fs::create_dir_all(at("select/deep")).expect("create");
    for (name, text) in [("a.txt", "one"), ("deep/b.txt", "two"), (".hidden", "no")] {
        std::fs::write(at("select").join(name), text).expect("write");
    }
    // SQL has this word for itself, so the step gets another name.
    let new = json!({ "name": "pictures", "folder": at("made"), "data": at("select") });
    let made = ask(json!({ "id": 1, "new": new }));
    assert_eq!(made["project"]["step"], "select_data", "{made}");
    assert_eq!(made["project"]["left_out"], 1);
    let text = std::fs::read_to_string(at("made/cakrawala.toml")).expect("the project");
    assert!(text.contains("data = \"data/select/\""), "{text}");
    assert!(at("made/data/select/deep/b.txt").exists() && !at("made/data/select/.hidden").exists());

    // A folder that is there and empty is as good as none.
    std::fs::create_dir(at("empty")).expect("create");
    let made = ask(json!({ "id": 2, "new": { "name": "empty", "folder": at("empty") } }));
    assert!(
        made["project"]["step"].is_null() && made["project"]["at"].is_u64(),
        "{made}"
    );
}

#[test]
fn an_app_finds_a_name_and_a_folder_for_every_file() {
    let demo = small();
    let (_child, mut ask, _) = app(&demo);
    let around = tempfile::tempdir().expect("folder");
    let at = |path: &str| around.path().join(path);
    let long = "a".repeat(120);
    std::fs::create_dir(at("2027.01 trip")).expect("create");
    std::fs::write(at("2027.01 trip/a.txt"), "one").expect("write");
    // The folder comes back as it is, also with signs that do not show.
    let odd = "資料\u{3000}2027";
    for (number, (file, name, kept)) in [
        ("export[1].csv".to_owned(), "export[1]", "data/export-1.csv"),
        (format!("{long}.csv"), &long[..80], ""),
        (
            "2027.01 trip".to_owned(),
            "2027.01 trip",
            "data/2027.01 trip/",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        if !at(&file).exists() {
            std::fs::write(at(&file), "day,cups\n1,90\n").expect("write");
        }
        let place = json!({ "data": at(&file), "around": at(odd).join(number.to_string()) });
        let place = &ask(json!({ "id": 1, "place": place }))["place"];
        assert_eq!(place["name"], name);
        let folder = place["folder"].as_str().expect("a folder");
        assert!(folder.contains(odd), "{folder}");
        let new = json!({ "name": name, "folder": folder, "data": at(&file) });
        let made = ask(json!({ "id": 2, "new": new }));
        assert_eq!(made["project"]["folder"], folder, "{made}");
        let text = std::fs::read_to_string(Path::new(folder).join("cakrawala.toml"));
        assert!(text.expect("the project").contains(kept));
    }
    assert_eq!(std::fs::read_dir(around.path()).expect("list").count(), 4);
}

/// Nobody wants it any more, or the app is gone, while its data is copied.
#[test]
fn a_project_that_is_cancelled_leaves_nothing_behind() {
    let demo = small();
    let around = tempfile::tempdir().expect("folder");
    let at = |path: &str| around.path().join(path);
    std::fs::create_dir(at("many")).expect("create");
    for number in 0..4000 {
        std::fs::write(at("many").join(format!("{number}.txt")), "one").expect("write");
    }
    let folder = demo.folder.path().to_str().expect("text").to_owned();
    let new = json!({ "id": 5, "new": { "name": "a", "folder": at("made"), "data": at("many") } });
    for cancel in [
        format!("{}\n", json!({ "id": 6, "cancel": 5 })),
        String::new(),
    ] {
        let mut command = command(&demo, &["board", "--launcher", &folder], false);
        let mut child = command.stdin(Stdio::piped()).spawn().expect("start");
        let mut input = child.stdin.take().expect("input");
        write!(input, "{new}\n{cancel}").expect("ask");
        let mut said = std::io::BufReader::new(child.stdout.take().expect("output")).lines();
        let mut next = || said.next().expect("a line").expect("text");
        next();
        if !cancel.is_empty() {
            let mut answers = [next(), next()];
            answers.sort();
            assert!(answers[0].contains("\"cancelled\":5"), "{answers:?}");
            assert!(answers[1].contains("It was cancelled"), "{answers:?}");
        }
        drop(input);
        child.wait().expect("it ends");
        assert!(!at("made").exists());
    }
}

#[test]
fn an_app_opens_a_copy_of_an_example() {
    let demo = small();
    let (_child, mut ask, _) = app(&demo);
    let around = tempfile::tempdir().expect("folder");
    for (number, name) in ["cafe", "restock", "taxi"].into_iter().enumerate() {
        let folder = around.path().join(name);
        let made = ask(json!({ "id": 1, "example": { "name": name, "folder": folder } }));
        assert_eq!(made["project"]["at"], number + 2, "{made}");
        let ours = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(name);
        for file in files_below(&ours) {
            let same =
                std::fs::read(ours.join(&file)).ok() == std::fs::read(folder.join(&file)).ok();
            assert!(same, "{name}: {}", file.display());
        }
    }
    let said = ask(json!({ "id": 2, "example": { "name": "../cafe" } }));
    assert!(said["problem"].is_string(), "{said}");
}

/// All that belong to an example, and not what a run left there.
fn files_below(folder: &Path) -> Vec<std::path::PathBuf> {
    let mut all = Vec::new();
    let mut waiting = vec![std::path::PathBuf::new()];
    while let Some(part) = waiting.pop() {
        for entry in std::fs::read_dir(folder.join(&part)).expect("read") {
            let entry = entry.expect("entry");
            let path = part.join(entry.file_name());
            match entry.file_type().expect("type").is_dir() {
                _ if entry.file_name().to_string_lossy().starts_with(['.', '_']) => {}
                true => waiting.push(path),
                false => all.push(path),
            }
        }
    }
    assert!(all.len() > 3);
    all
}

/// Some keep such files in a folder that is not always there. Their limits come back with it.
#[cfg(unix)]
#[test]
fn a_link_to_settings_that_are_not_there_stays() {
    let demo = small();
    let file = demo.home.path().join("settings.toml");
    std::os::unix::fs::symlink(demo.home.path().join("away/settings.toml"), &file).expect("link");
    let (_child, mut ask, _) = app(&demo);
    let said = ask(json!({ "id": 1, "settings": { "time": "2 h" } }));
    let why = said["problem"].as_str().unwrap_or_default();
    assert!(
        why.contains("settings.toml") && why.contains("link"),
        "{said}"
    );
    assert!(file.is_symlink());
}

/// Whoever closes the input is gone, also when an answer about the settings takes long.
#[cfg(unix)]
#[test]
fn the_end_of_the_input_is_heard_while_the_settings_cannot_be_read() {
    let demo = small();
    let (mut child, _) = {
        let folder = demo.folder.path().to_str().expect("text").to_owned();
        let mut command = command(&demo, &["board", "--launcher", &folder], false);
        let mut child = command.stdin(Stdio::piped()).spawn().expect("start");
        let mut said = std::io::BufReader::new(child.stdout.take().expect("output"));
        said.read_line(&mut String::new()).expect("a line");
        let file = demo.home.path().join("settings.toml");
        // Whoever reads that waits until somebody writes there.
        let made = std::process::Command::new("mkfifo").arg(&file).status();
        assert!(made.expect("start").success());
        let mut input = child.stdin.take().expect("input");
        writeln!(input, "{}", json!({ "id": 1, "settings": {} })).expect("ask");
        std::thread::sleep(std::time::Duration::from_millis(500));
        (child, said)
    };
    let since = std::time::Instant::now();
    while child.try_wait().expect("look").is_none() {
        if since.elapsed() > LONG {
            child.kill().expect("end");
            panic!("it goes on without anybody");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// An app can close as soon as it said what to change.
#[test]
fn what_was_asked_last_still_counts_when_the_input_ends() {
    let demo = small();
    let folder = demo.folder.path().to_str().expect("text").to_owned();
    let mut command = command(&demo, &["board", "--launcher", &folder], false);
    let mut child = command.stdin(Stdio::piped()).spawn().expect("start");
    let mut said = std::io::BufReader::new(child.stdout.take().expect("output"));
    said.read_line(&mut String::new()).expect("a line");
    let mut input = child.stdin.take().expect("input");
    writeln!(
        input,
        "{}",
        json!({ "id": 1, "settings": { "time": "2 h" } })
    )
    .expect("ask");
    drop(input);
    child.wait().expect("an end");
    let text = std::fs::read_to_string(demo.home.path().join("settings.toml"));
    assert!(text.expect("the file").contains("2 h"));
}

/// Asks the core of an app, and gives the whole answer.
fn call(said: &Value, line: &str, body: &Value) -> String {
    let host = said["address"].as_str().expect("an address");
    let host = host.strip_prefix("http://").expect("http");
    let key = said["key"].as_str().expect("a key");
    let body = match body {
        Value::Null => String::new(),
        body => body.to_string(),
    };
    let length = body.len();
    let request = format!(
        "{line} HTTP/1.1\r\nConnection: close\r\nHost: {host}\r\nCakrawala-Key: {key}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
    );
    let mut stream = std::net::TcpStream::connect(host).expect("connect");
    stream.write_all(request.as_bytes()).expect("ask");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("an answer");
    answer
}

/// Without a new start. The next start of an app has it too, but not a board for a browser.
#[test]
fn an_app_switches_the_terminal_on_and_off() {
    let demo = small();
    let (mut child, mut ask, said) = app(&demo);
    let size = json!({ "columns": 80, "rows": 20 });
    let open = || call(&said, "POST /api/at/1/terminal", &size);
    assert!(open().contains("switched off"));
    // Whoever only has the address cannot change that.
    assert!(
        call(&said, "POST /api/settings", &json!({ "terminal": true })).starts_with("HTTP/1.1 404")
    );

    let on = ask(json!({ "id": 1, "settings": { "terminal": true } }));
    assert_eq!(on["settings"]["terminal"], true, "{on}");
    assert!(call(&said, "GET /api/tabs", &json!(null)).contains(r#""has_terminal":true"#));
    let opened = open();
    assert!(opened.contains(r#""is_new":true"#), "{opened}");
    let beat = "while true; do echo x >> beats; sleep 0.05; done &\r";
    if cfg!(unix) {
        let typed = call(
            &said,
            "POST /api/at/1/terminal/keys",
            &json!({ "shell": 1, "text": beat }),
        );
        assert!(typed.starts_with("HTTP/1.1 200"), "{typed}");
        let since = std::time::Instant::now();
        while !demo.folder.path().join("beats").exists() {
            assert!(since.elapsed() < LONG, "nothing ran");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    ask(json!({ "id": 2, "settings": { "terminal": false } }));
    assert!(open().contains("switched off"));
    assert!(call(&said, "GET /api/tabs", &json!(null)).contains(r#""has_terminal":false"#));
    if cfg!(unix) {
        let size = || {
            std::fs::metadata(demo.folder.path().join("beats"))
                .expect("beats")
                .len()
        };
        let before = size();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(size(), before, "it still runs");
    }

    ask(json!({ "id": 3, "settings": { "terminal": true } }));
    assert!(open().contains(r#""is_new":true"#));
    drop(ask);
    child.wait().expect("an end");
    let (mut child, ask, said) = app(&demo);
    assert!(call(&said, "GET /api/tabs", &json!(null)).contains(r#""has_terminal":true"#));
    drop(ask);
    child.wait().expect("an end");
    let board = Board::start(&demo, false);
    assert_eq!(board.get("/api/tabs").json()["has_terminal"], false);
}
