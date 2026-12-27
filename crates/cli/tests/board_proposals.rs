//! What agents propose, on the board: what the page gets, and what it can do with it.

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use cakrawala_engine::wallet::{Limits, Wallet};
use common::agent::{Client, NEWEST, taxi};
use common::board::{Board, step};
use common::{Demo, cakrawala, read};
use serde_json::{Value, json};

const PROJECT: &str = r#"[project]
name = "demo"
format = 1

[nodes.trips]
data = "data/trips.csv"

[nodes.long_trips]
code = "nodes/long_trips.sql"
inputs = ["trips"]
save = true

[nodes.by_zone]
code = "nodes/by_zone.sql"
inputs = ["long_trips"]

[nodes.dearest]
code = "nodes/dearest.sql"
inputs = ["long_trips"]
"#;

const BY_ZONE: &str = "SELECT zone, count(*) AS trips\nFROM long_trips\nGROUP BY zone\n";
const DEAREST: &str = "SELECT max(fare) AS fare\nFROM long_trips\n";
/// One zone counts one more.
const OTHER_ZONE: &str =
    "SELECT zone, count(*) + (zone = 'zone 1')::INTEGER AS trips\nFROM long_trips\nGROUP BY zone\n";
const OTHER_DEAREST: &str = "SELECT max(fare) + 1 AS fare\nFROM long_trips\n";

fn demo() -> Demo {
    let demo = taxi();
    demo.write("cakrawala.toml", PROJECT);
    demo.write(
        "nodes/long_trips.sql",
        "SELECT *\nFROM trips\nWHERE fare > 10\n",
    );
    demo.write("nodes/by_zone.sql", BY_ZONE);
    demo.write("nodes/dearest.sql", DEAREST);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    demo
}

/// An agent that changes these files in the branch `faster`, runs it and proposes it.
fn propose(demo: &Demo, files: &[(&str, &str)]) -> Client {
    let mut client = Client::start(demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    again(&mut client, files);
    client
}

fn again(client: &mut Client, files: &[(&str, &str)]) {
    for (path, text) in files {
        let file = json!({"branch": "faster", "path": path, "text": text});
        client.done("write_file", file);
    }
    let run = client.done("run", json!({"branch": "faster", "wait": 60}));
    assert_eq!(run["state"], "done", "{run}");
    let why = "It is <b>faster</b>.";
    client.done("propose", json!({"branch": "faster", "why": why}));
}

fn waits(board: &Board) -> Value {
    let state = board.until("a proposal", |state| {
        state["proposals"]["all"]
            .as_array()
            .is_some_and(|all| !all.is_empty())
    });
    state["proposals"]["all"][0].clone()
}

fn get(board: &Board, take: &str) -> Value {
    let reply = board.get(&format!("/api/at/1/proposals/faster{take}"));
    assert_eq!(reply.status, 200, "{}", reply.text());
    reply.json()
}

fn post(board: &Board, what: &str, body: &Value) -> (u16, Value) {
    let reply = board.post(&format!("/api/at/1/proposals/faster/{what}"), body);
    (reply.status, reply.json())
}

fn file(demo: &Demo, name: &str) -> String {
    read(&demo.folder.path().join(name))
}

fn row<'a>(shown: &'a Value, name: &str) -> &'a Value {
    let mut steps = shown["steps"].as_array().expect("steps").iter();
    steps.find(|step| step["name"] == name).expect("a step")
}

#[test]
fn a_proposal_shows_up_and_is_taken_with_one_click() {
    let demo = demo();
    let board = Board::start(&demo, true);
    assert_eq!(board.state()["proposals"]["all"], json!([]));
    let _client = propose(&demo, &[("nodes/by_zone.sql", OTHER_ZONE)]);
    let waiting = waits(&board);
    assert_eq!(waiting["name"], "faster");
    assert_eq!(waiting["steps"], json!(["by_zone"]));

    let shown = get(&board, "");
    assert_eq!(shown["proposal"], waiting["id"]);
    // The page shows it as text.
    assert_eq!(shown["why"], "It is <b>faster</b>.");
    assert_eq!(shown["before"]["grade"], "light");
    assert_eq!(shown["now"]["grade"], "light");
    assert_eq!(shown["rights"], Value::Null);
    let results = shown["results"].as_array().expect("results");
    assert_eq!(results.len(), 1, "{shown:#}");
    assert_eq!(results[0]["step"], "by_zone");
    assert_eq!(results[0]["is"], "table");
    assert_eq!(results[0]["tone"], "note");
    assert_eq!(results[0]["words"], "1 of 7 rows is different");
    let by_zone = row(&shown, "by_zone");
    assert_eq!(by_zone["is"], "changed");
    assert_eq!(by_zone["is_picked"], true);
    assert_eq!(by_zone["files"], json!(["nodes/by_zone.sql"]));
    assert_eq!(shown["files"].as_array().map(Vec::len), Some(1));
    let lines = shown["files"][0]["lines"].as_array().expect("lines");
    assert!(lines.iter().any(|line| line["is"] == "gone"), "{lines:?}");

    let wanted = json!({ "steps": ["by_zone"], "id": shown["id"] });
    let (status, done) = post(&board, "take", &wanted);
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["files"], json!(["nodes/by_zone.sql"]));
    assert_eq!(done["is_other"], false);
    assert_eq!(file(&demo, "nodes/by_zone.sql"), OTHER_ZONE);
    let place = done["before"]["place"].as_str().expect("a place");
    assert_eq!(file(&demo, &format!("{place}/nodes/by_zone.sql")), BY_ZONE);
    let state = board.state();
    assert_eq!(state["proposals"]["all"], json!([]));
    assert_eq!(step(&state, "by_zone")["standing"]["is"], "would_run");
    // It cannot be taken twice.
    assert_eq!(post(&board, "take", &wanted).0, 404);
}

#[test]
fn some_steps_are_taken_and_the_rest_waits() {
    let demo = demo();
    let _client = propose(
        &demo,
        &[
            ("nodes/by_zone.sql", OTHER_ZONE),
            ("nodes/dearest.sql", OTHER_DEAREST),
        ],
    );
    let board = Board::start(&demo, true);
    waits(&board);
    let all = get(&board, "");
    assert_eq!(all["is_all"], true);
    let one = get(&board, "?take=dearest");
    assert_eq!(one["is_all"], false);
    assert_ne!(one["id"], all["id"]);
    assert_eq!(row(&one, "by_zone")["is_picked"], false);
    assert_eq!(one["files"].as_array().map(Vec::len), Some(1));
    let none = get(&board, "?take=");
    assert_eq!(none["id"], Value::Null);

    // The answer belongs to what was shown.
    let wrong = json!({ "steps": ["dearest"], "id": all["id"] });
    assert_eq!(post(&board, "take", &wrong).1["error"], "changed");
    assert_eq!(file(&demo, "nodes/dearest.sql"), DEAREST);
    let right = json!({ "steps": ["dearest"], "id": one["id"] });
    assert_eq!(post(&board, "take", &right).0, 200);
    assert_eq!(file(&demo, "nodes/dearest.sql"), OTHER_DEAREST);
    assert_eq!(file(&demo, "nodes/by_zone.sql"), BY_ZONE);
    assert_eq!(waits(&board)["steps"], json!(["by_zone"]));
    let rest = get(&board, "");
    let since = rest["since"].to_string();
    assert!(since.contains("You took dearest already"), "{since}");
}

#[test]
fn only_what_the_user_saw_is_taken() {
    let demo = demo();
    let mut client = propose(&demo, &[("nodes/by_zone.sql", OTHER_ZONE)]);
    let board = Board::start(&demo, true);
    let first = waits(&board);
    let shown = get(&board, "");
    let wanted = json!({ "steps": ["by_zone"], "id": shown["id"] });

    // The agent proposes something else.
    let newer = OTHER_ZONE.replace("zone 1", "zone 2");
    again(&mut client, &[("nodes/by_zone.sql", &newer)]);
    let (status, answer) = post(&board, "take", &wanted);
    assert_eq!((status, &answer["error"]), (409, &json!("changed")));
    let refusal = json!({ "id": first["id"], "why": null });
    let (status, answer) = post(&board, "refuse", &refusal);
    assert_eq!((status, &answer["error"]), (409, &json!("changed")));
    assert_eq!(file(&demo, "nodes/by_zone.sql"), BY_ZONE);

    // The user changes the same file.
    let shown = get(&board, "");
    let wanted = json!({ "steps": ["by_zone"], "id": shown["id"] });
    let mine = BY_ZONE.replace("count(*)", "count(*) * 2");
    demo.write("nodes/by_zone.sql", &mine);
    assert_eq!(post(&board, "take", &wanted).1["error"], "changed");
    assert_eq!(file(&demo, "nodes/by_zone.sql"), mine);
    board.until("the change", |state| {
        step(state, "by_zone")["standing"]["is"] == "would_run"
    });
    let shown = get(&board, "");
    assert_eq!(shown["id"], Value::Null);
    let by_zone = row(&shown, "by_zone");
    assert_eq!(by_zone["is_free"], false);
    let why = by_zone["why_not"].as_str().expect("a reason");
    assert!(why.contains("You and the agent both changed"), "{why}");
}

#[test]
fn a_refused_one_is_gone_and_the_agent_hears_why() {
    let demo = demo();
    let mut client = propose(&demo, &[("nodes/by_zone.sql", OTHER_ZONE)]);
    let board = Board::start(&demo, true);
    let id = waits(&board)["id"].clone();
    let long = json!({ "id": id, "why": "x".repeat(501) });
    assert_eq!(post(&board, "refuse", &long).0, 400);
    let why = json!({ "id": id, "why": " Zone 1 is right. " });
    let (status, answer) = post(&board, "refuse", &why);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(board.state()["proposals"]["all"], json!([]));
    assert_eq!(file(&demo, "nodes/by_zone.sql"), BY_ZONE);
    let heard = client.refused("propose", json!({"branch": "faster", "why": "Again."}));
    assert!(heard.to_string().contains("Zone 1 is right."), "{heard}");
}

/// Taking one is no yes to its programs.
#[test]
fn a_new_program_is_named_and_asks_before_it_runs() {
    let demo = demo();
    let script = common::script("echo 5", "echo 5");
    let more = format!(
        "{PROJECT}\n[nodes.new]\nrun = [{}]\ngives = \"value\"\n",
        script.run
    );
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    for (path, text) in [(script.file.0, script.file.1), ("cakrawala.toml", &more)] {
        let file = json!({"branch": "faster", "path": path, "text": text});
        client.done("write_file", file);
    }
    client.done("propose", json!({"branch": "faster", "why": "More."}));
    let board = Board::start(&demo, true);
    waits(&board);
    let shown = get(&board, "");
    assert_eq!(shown["rights"]["rows"][0]["step"], "new", "{shown:#}");
    assert_eq!(row(&shown, "new")["is"], "new");
    let results = shown["results"].to_string();
    assert!(
        results.contains("nobody knows whether it works"),
        "{results}"
    );
    let wanted = json!({ "steps": ["new"], "id": shown["id"] });
    assert_eq!(post(&board, "take", &wanted).0, 200);
    let state = board.state();
    assert_eq!(state["question"]["rows"][0]["step"], "new");
}

/// The results in a proposal are of data, and the project can be from somebody else.
#[test]
fn nothing_is_shown_or_taken_before_the_yes() {
    let demo = demo();
    let _client = propose(&demo, &[("nodes/by_zone.sql", OTHER_ZONE)]);
    let script = common::script("echo 5", "echo 5");
    demo.write(script.file.0, script.file.1);
    let more = format!(
        "{PROJECT}\n[nodes.new]\nrun = [{}]\ngives = \"value\"\n",
        script.run
    );
    demo.write("cakrawala.toml", &more);
    let board = Board::start_as_it_is(&demo, false);
    let state = board.state();
    assert!(state["question"].is_object(), "{state:#}");
    assert_eq!(state["proposals"]["all"], json!([]));
    let reply = board.get("/api/at/1/proposals/faster");
    assert_eq!(
        (reply.status, &reply.json()["error"]),
        (409, &json!("asks_first"))
    );
    for (what, body) in [
        ("take", json!({ "steps": ["by_zone"], "id": "x" })),
        ("refuse", json!({ "id": "x", "why": null })),
    ] {
        assert_eq!(post(&board, what, &body).1["error"], "asks_first", "{what}");
    }
}

/// Such as one that opens the board and answers its own proposal.
#[test]
fn a_board_that_an_agent_started_answers_nothing() {
    let demo = demo();
    let _client = propose(&demo, &[("nodes/by_zone.sql", OTHER_ZONE)]);
    let board = Board::start_from_an_agent(&demo);
    let id = waits(&board)["id"].clone();
    let shown = get(&board, "");
    let wanted = json!({ "steps": ["by_zone"], "id": shown["id"] });
    for (what, body) in [
        ("take", wanted),
        ("refuse", json!({ "id": id, "why": null })),
    ] {
        let (status, answer) = post(&board, what, &body);
        assert_eq!(status, 409);
        let message = answer["message"].as_str().expect("a message");
        assert!(message.contains("An agent started this board"), "{message}");
    }
    assert_eq!(file(&demo, "nodes/by_zone.sql"), BY_ZONE);
}

#[test]
fn a_proposal_that_does_not_exist_is_no_mistake_of_ours() {
    let demo = demo();
    let board = Board::start(&demo, true);
    for name in ["other", "..", ".draft-x", "a%2Fb"] {
        let reply = board.get(&format!("/api/at/1/proposals/{name}"));
        assert_eq!(reply.status, 404, "{name}: {}", reply.text());
    }
}

/// The agent of the browser tests (`page/tests/browser/project.ts`). They say in `OFFER` which
/// project it is and what it proposes.
#[test]
#[ignore = "only for the tests of the page"]
fn agent_of_the_page() {
    let given = std::env::var("OFFER").expect("what to propose");
    let given: Value = serde_json::from_str(&given).expect("JSON");
    let text = |value: &Value| value.as_str().expect("text").to_owned();
    let (folder, home) = (text(&given["folder"]), text(&given["home"]));
    let wallet = Wallet::new(Path::new(&home), Path::new(&folder)).expect("a wallet");
    let limits = Limits {
        data: 1_000_000_000,
        time: Duration::from_secs(600),
        ends: SystemTime::now() + Duration::from_secs(600),
    };
    wallet.fill(&limits).expect("filled");
    let mut command = Command::new(env!("CARGO_BIN_EXE_cakrawala"));
    command.args(["mcp", &folder]).env("CAKRAWALA_HOME", &home);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut client = Client::of(command, NEWEST);
    for offer in given["offers"].as_array().expect("offers") {
        let branch = &offer["name"];
        client.done("start_branch", json!({ "name": branch }));
        for (path, text) in offer["files"].as_object().expect("files") {
            let file = json!({ "branch": branch, "path": path, "text": text });
            client.done("write_file", file);
        }
        if offer["runs"] == true {
            let run = client.done("run", json!({ "branch": branch, "wait": 60 }));
            assert_eq!(run["state"], "done", "{run}");
        }
        client.done("propose", json!({ "branch": branch, "why": offer["why"] }));
    }
}
