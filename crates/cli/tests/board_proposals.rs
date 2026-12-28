//! What agents propose, on the board: what the page gets, and what it can do with it.

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use cakrawala_engine::approval::Approvals;
use cakrawala_engine::branch::Branch;
use cakrawala_engine::database::logins::Logins;
use cakrawala_engine::database::{self, Brand, Login, Password};
use cakrawala_engine::project;
use cakrawala_engine::wallet::{Limits, Wallet};
use common::agent::{Client, NEWEST, leave_a_note, taxi};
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

/// What the user does in the meantime is no work of the proposal.
#[test]
fn the_weight_is_about_the_proposal_only() {
    let demo = demo();
    let _client = propose(&demo, &[("nodes/by_zone.sql", OTHER_ZONE)]);
    let board = Board::start(&demo, true);
    waits(&board);
    let first = get(&board, "");
    let more =
        format!("{PROJECT}\n[nodes.pairs]\ncode = \"nodes/pairs.sql\"\ninputs = [\"trips\"]\n");
    demo.write(
        "nodes/pairs.sql",
        "SELECT a.fare\nFROM trips a CROSS JOIN trips b CROSS JOIN trips c\n",
    );
    demo.write("cakrawala.toml", &more);
    board.until("the new step", |state| {
        state["steps"].to_string().contains("pairs")
    });
    let shown = get(&board, "");
    assert!(shown["since"].to_string().contains("You changed pairs"));
    assert_ne!(shown["now"]["work"], first["now"]["work"], "{shown:#}");
    assert_eq!(shown["before"], shown["now"], "{shown:#}");
}

/// Another step can break because of it, and nobody has said that yet.
#[test]
fn a_change_anywhere_in_the_project_needs_another_look() {
    let demo = demo();
    let _client = propose(&demo, &[("nodes/by_zone.sql", OTHER_ZONE)]);
    let board = Board::start(&demo, true);
    waits(&board);
    let shown = get(&board, "");
    let wanted = json!({ "steps": ["by_zone"], "id": shown["id"] });
    demo.write("nodes/dearest.sql", OTHER_DEAREST);
    assert_eq!(post(&board, "take", &wanted).1["error"], "changed");
    assert_eq!(file(&demo, "nodes/by_zone.sql"), BY_ZONE);
    board.until("the change", |state| {
        step(state, "dearest")["standing"]["is"] == "would_run"
    });
    let shown = get(&board, "");
    let wanted = json!({ "steps": ["by_zone"], "id": shown["id"] });
    assert_eq!(post(&board, "take", &wanted).0, 200);
}

/// Otherwise the ticks are gone, and a click takes one away that nobody sees.
#[test]
fn steps_that_do_not_fit_together_stay_ticked() {
    let demo = demo();
    let more = PROJECT
        .replace(
            "[nodes.by_zone]\ncode = \"nodes/by_zone.sql\"\ninputs = [\"long_trips\"]\n",
            "[nodes.by_zone]\ncode = \"nodes/by_zone.sql\"\ninputs = [\"long_trips\"]\ngives = \"choice\"\n",
        )
        .replace(
            "[nodes.dearest]\n",
            "[nodes.dearest]\nafter = [\"by_zone.yes\"]\n",
        );
    let _client = propose(
        &demo,
        &[
            (
                "nodes/by_zone.sql",
                "SELECT count(*) > 1 AS yes\nFROM long_trips\n",
            ),
            ("cakrawala.toml", &more),
        ],
    );
    let board = Board::start(&demo, true);
    waits(&board);
    let shown = get(&board, "?take=dearest");
    assert_eq!(shown["id"], Value::Null, "{shown:#}");
    assert_eq!(row(&shown, "dearest")["is_picked"], true);
    assert_eq!(row(&shown, "by_zone")["is_picked"], false);
    assert!(
        shown["reasons"].to_string().contains("does not fit"),
        "{shown:#}"
    );
}

const HALF: &[(&str, Option<&str>, &str)] = &[
    ("nodes/by_zone.sql", Some(BY_ZONE), OTHER_ZONE),
    ("nodes/dearest.sql", Some(DEAREST), OTHER_DEAREST),
];

/// A proposal that was taken only in part, because the computer went off.
fn half_taken() -> (Demo, Client) {
    let demo = demo();
    let files = HALF.iter().map(|(file, _, now)| (*file, *now));
    let client = propose(&demo, &files.collect::<Vec<_>>());
    demo.write("nodes/by_zone.sql", OTHER_ZONE);
    leave_a_note(&demo, "faster", HALF);
    (demo, client)
}

/// The versions from before are then in two places.
#[test]
fn the_way_back_from_an_interrupted_one_is_said_once_more() {
    let (demo, _client) = half_taken();
    let board = Board::start(&demo, true);
    waits(&board);
    assert_eq!(
        board.state()["proposals"]["halves"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    let shown = get(&board, "");
    assert!(
        !shown["since"].to_string().contains("You changed"),
        "{shown:#}"
    );
    let wanted = json!({ "steps": ["dearest"], "id": shown["id"] });
    let (status, done) = post(&board, "take", &wanted);
    assert_eq!(status, 200, "{done}");
    is_earlier(&done);
}

#[test]
fn refusing_an_interrupted_one_says_what_stays() {
    let (demo, _client) = half_taken();
    let board = Board::start(&demo, true);
    let id = waits(&board)["id"].clone();
    let (status, done) = post(&board, "refuse", &json!({ "id": id, "why": null }));
    assert_eq!(status, 200, "{done}");
    is_earlier(&done);
    assert_eq!(file(&demo, "nodes/by_zone.sql"), OTHER_ZONE);
}

fn is_earlier(done: &Value) {
    let earlier = &done["earlier"][0];
    assert_eq!(earlier["files"], json!(["nodes/by_zone.sql"]), "{done:#}");
    assert_eq!(earlier["new"], json!([]));
    let command = earlier["command"].as_str().expect("a command");
    assert!(command.contains("faster-2"), "{command}");
}

/// Two rows that differ are not a whole table.
#[test]
fn a_table_says_how_many_rows_both_have() {
    let demo = demo();
    let fares = "SELECT fare\nFROM long_trips\n";
    demo.write("nodes/dearest.sql", fares);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let _client = propose(&demo, &[("nodes/dearest.sql", OTHER_DEAREST)]);
    let board = Board::start(&demo, true);
    waits(&board);
    let result = get(&board, "")["results"][0].clone();
    assert_eq!(result["is"], "table", "{result:#}");
    assert!(result["all"][0].as_u64() > Some(1), "{result:#}");
    assert_eq!(result["all"][1], 1);
}

/// Nobody should take lines for unchanged that are only too many.
#[test]
fn what_is_too_long_to_show_is_said() {
    let demo = demo();
    let long = (0..2100).map(|line| format!("-- {line}\n"));
    let long = format!("{}{OTHER_ZONE}", long.collect::<String>());
    let files = [
        ("nodes/by_zone.sql", &long[..]),
        ("nodes/dearest.sql", OTHER_DEAREST),
    ];
    let _client = propose(&demo, &files);
    let board = Board::start(&demo, true);
    waits(&board);
    let shown = get(&board, "");
    let files = shown["files"].as_array().expect("files");
    let of = |name: &str| {
        let found = files.iter().find(|file| file["file"] == name);
        found.expect("a file").clone()
    };
    let by_zone = of("nodes/by_zone.sql");
    let last = by_zone["lines"].as_array().and_then(|lines| lines.last());
    let last = last.expect("a line");
    assert_eq!(last["is"], "more");
    assert_eq!(last["text"], "102 more lines are different");
    let notes = by_zone["notes"].to_string();
    assert!(notes.contains("Look at it yourself"), "{notes}");
    // The other files have room of their own.
    let dearest = of("nodes/dearest.sql")["lines"].to_string();
    assert!(dearest.contains("max(fare) + 1"), "{dearest}");
}

/// The user said yes to the program and not to this code, so nothing asks again.
#[test]
fn other_code_of_a_known_program_is_named() {
    let demo = demo();
    let script = common::script("echo 5", "echo 5");
    let more = format!(
        "{PROJECT}\n[nodes.known]\nrun = [{}]\ngives = \"value\"\n",
        script.run
    );
    demo.write(script.file.0, script.file.1);
    demo.write("cakrawala.toml", &more);
    common::approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    let file = json!({"branch": "faster", "path": script.file.0, "text": "echo 6"});
    client.done("write_file", file);
    client.done("propose", json!({"branch": "faster", "why": "More."}));
    let board = Board::start(&demo, true);
    waits(&board);
    let shown = get(&board, "");
    assert_eq!(shown["rights"], Value::Null, "{shown:#}");
    assert_eq!(shown["code"]["steps"], json!(["known"]));
    let has_sandbox = common::guard().has_sandbox().expect("known");
    assert_eq!(shown["code"]["notice"].is_null(), has_sandbox);
}

/// The user signed in to it for another project.
#[test]
fn a_new_database_is_a_new_right() {
    let demo = demo();
    let login = Login {
        brand: Brand::ClickHouse,
        address: "http://127.0.0.1:1".to_owned(),
        database: "shop".to_owned(),
        user: "sari".to_owned(),
        password: Password::new("hunter2"),
        limits: database::Limits::default(),
    };
    let logins = Logins::new(demo.home.path());
    logins.set("shop", &login).expect("saved");
    let more = format!(
        "{PROJECT}\n[connections.shop]\ntype = \"clickhouse\"\n\n[nodes.orders]\ncode = \"nodes/orders.sql\"\nconnection = \"shop\"\n"
    );
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    for (path, text) in [
        ("nodes/orders.sql", "SELECT 1 AS one"),
        ("cakrawala.toml", &more),
    ] {
        let file = json!({"branch": "faster", "path": path, "text": text});
        client.done("write_file", file);
    }
    let folder = demo.folder.path();
    let own = project::load(folder).expect("valid");
    let branch = Branch::open(folder, "faster").expect("a branch");
    let mut branch = branch.load().expect("valid");
    branch.use_logins(&logins);
    let approvals = Approvals::new(demo.home.path());
    let news = approvals.news_of_branch(&own, &branch.folder, &branch);
    let news = news.expect("readable");
    approvals.allow_in_branch(&branch, &news).expect("allowed");
    client.done("propose", json!({"branch": "faster", "why": "More."}));
    let board = Board::start(&demo, true);
    waits(&board);
    let shown = get(&board, "");
    let rights = shown["rights"].to_string();
    assert!(
        rights.contains("ClickHouse") && rights.contains("sari"),
        "{shown:#}"
    );
}

/// Before the yes, nobody knows from whom the files are.
#[test]
fn an_interrupted_one_is_not_said_before_the_yes() {
    let (demo, _client) = half_taken();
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
    assert_eq!(state["proposals"]["halves"], json!([]));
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
        if offer["again"] != true {
            client.done("start_branch", json!({ "name": branch }));
        }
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

const WEEK: &str = "title = \"Week\"\n\n[[card]]\ntitle = \"Dearest\"\nvalue = \"dearest\"\n";
/// The same with one more card.
const OTHER_WEEK: &str = "title = \"Week\"\n\n[[card]]\ntitle = \"Dearest\"\nvalue = \"dearest\"\n\n[[card]]\ntitle = \"Zones\"\ntable = \"by_zone\"\n";

/// Views and stories explain the results, so an agent can bring them along. Each has a tick.
#[test]
fn a_view_and_a_story_are_taken_like_a_step() {
    let demo = demo();
    demo.write("views/week.toml", WEEK);
    demo.write("stories/dearest.md", "The highest fare.\n");
    demo.write("stories/by_zone.md", "Mine.\n");
    let _client = propose(
        &demo,
        &[
            ("nodes/dearest.sql", OTHER_DEAREST),
            ("views/week.toml", OTHER_WEEK),
            ("stories/dearest.md", "The highest fare, and one more.\n"),
        ],
    );
    let board = Board::start(&demo, true);
    let all = ["dearest", "stories/dearest.md", "views/week.toml"];
    assert_eq!(waits(&board)["steps"], json!(all));
    let shown = get(&board, "");
    assert_eq!(shown["since"], json!([]));
    let week = row(&shown, "views/week.toml");
    assert_eq!(week["is"], "changed");
    assert_eq!(week["files"], json!(["views/week.toml"]));
    let cards = |side: &str| week["view"][side]["cards"].as_array().map(Vec::len);
    assert_eq!([cards("before"), cards("now")], [Some(1), Some(2)]);
    assert_eq!(week["view"]["now"]["cards"][1]["table"], "by_zone");
    assert_eq!(row(&shown, "stories/dearest.md")["view"], Value::Null);
    assert_eq!(row(&shown, "dearest")["view"], Value::Null);
    // They run nothing, so nothing else is about them.
    assert_eq!(shown["results"].as_array().map(Vec::len), Some(1));
    assert_eq!(shown["rights"], Value::Null);

    // Without the tick, they stay as they are.
    let one = get(&board, "?take=views/week.toml");
    assert_eq!(one["is_all"], false);
    assert_eq!(one["before"], one["now"]);
    let wanted = json!({ "steps": ["views/week.toml"], "id": one["id"] });
    let (status, done) = post(&board, "take", &wanted);
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["files"], json!(["views/week.toml"]));
    assert_eq!(file(&demo, "views/week.toml"), OTHER_WEEK);
    assert_eq!(file(&demo, "nodes/dearest.sql"), DEAREST);
    assert_eq!(file(&demo, "stories/dearest.md"), "The highest fare.\n");
    let place = done["before"]["place"].as_str().expect("a place");
    assert_eq!(file(&demo, &format!("{place}/views/week.toml")), WEEK);
    assert_eq!(
        waits(&board)["steps"],
        json!(["dearest", "stories/dearest.md"])
    );

    let rest = get(&board, "");
    let wanted = json!({ "steps": ["dearest", "stories/dearest.md"], "id": rest["id"] });
    assert_eq!(post(&board, "take", &wanted).0, 200);
    let story = file(&demo, "stories/dearest.md");
    assert_eq!(story, "The highest fare, and one more.\n");
    assert_eq!(file(&demo, "stories/by_zone.md"), "Mine.\n");
    assert_eq!(board.state()["proposals"]["all"], json!([]));
}

#[test]
fn a_view_brings_the_new_step_that_it_shows() {
    let demo = demo();
    let manifest = format!(
        "{PROJECT}\n[nodes.cheapest]\ncode = \"nodes/cheapest.sql\"\ninputs = [\"long_trips\"]\n"
    );
    let _client = propose(
        &demo,
        &[
            (
                "nodes/cheapest.sql",
                "SELECT min(fare) AS fare\nFROM long_trips\n",
            ),
            ("cakrawala.toml", &manifest),
            ("views/fares.toml", "[[card]]\nvalue = \"cheapest\"\n"),
            (
                "views/often.toml",
                "[[card]]\nshow = { part = \"histogram\", from = \"cheapest\", of = \"fare\" }\n",
            ),
            ("stories/cheapest.md", "The lowest fare.\n"),
        ],
    );
    let board = Board::start(&demo, true);
    waits(&board);
    for page in [
        "views/fares.toml",
        "views/often.toml",
        "stories/cheapest.md",
    ] {
        let shown = get(&board, &format!("?take={page}"));
        let step = row(&shown, "cheapest");
        assert_eq!(step["is_picked"], true, "{page}");
        assert_eq!(step["needed_by"], json!([page]));
        assert_eq!(row(&shown, page)["is"], "new");
    }
}

#[test]
fn a_view_of_the_user_is_never_overwritten() {
    let demo = demo();
    demo.write("views/week.toml", WEEK);
    let _client = propose(
        &demo,
        &[
            ("nodes/dearest.sql", OTHER_DEAREST),
            ("views/week.toml", OTHER_WEEK),
            ("views/other.toml", WEEK),
            ("stories/dearest.md", "New.\n"),
        ],
    );
    demo.write("views/week.toml", "title = \"My week\"\n");
    demo.write("views/other.toml", "title = \"Mine too\"\n");
    let board = Board::start(&demo, true);
    waits(&board);
    let shown = get(&board, "");
    for name in ["views/week.toml", "views/other.toml"] {
        let page = row(&shown, name);
        assert_eq!(page["is_free"], false);
        let why = page["why_not"].as_str().expect("a reason");
        let expected = format!("You and the agent both changed {name}, so it cannot be taken.");
        assert_eq!(why, expected);
    }
    let wanted = json!({ "steps": ["dearest", "stories/dearest.md"], "id": shown["id"] });
    assert_eq!(post(&board, "take", &wanted).0, 200);
    assert_eq!(file(&demo, "views/week.toml"), "title = \"My week\"\n");
    assert_eq!(file(&demo, "stories/dearest.md"), "New.\n");
}

/// What the agent does not touch or deletes is no change, also if the user goes on with it.
#[test]
fn only_what_the_agent_wrote_is_proposed() {
    let demo = demo();
    demo.write("views/week.toml", WEEK);
    demo.write("stories/dearest.md", "Mine.\n");
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    let branch = demo.folder.path().join(".cakrawala/branches/faster");
    std::fs::remove_file(branch.join("views/week.toml")).expect("deleted");
    client.refused("propose", json!({"branch": "faster", "why": "Less."}));
    // Another step is not explained by it.
    for (path, text) in [
        ("stories/nobody.md", "Who?\n"),
        ("nodes/dearest.sql", OTHER_DEAREST),
    ] {
        let file = json!({"branch": "faster", "path": path, "text": text});
        client.done("write_file", file);
    }
    client.done("propose", json!({"branch": "faster", "why": "More."}));
    demo.write("stories/dearest.md", "Mine, and longer.\n");
    demo.write("views/new.toml", WEEK);
    let board = Board::start(&demo, true);
    assert_eq!(waits(&board)["steps"], json!(["dearest"]));
    assert_eq!(get(&board, "")["since"], json!([]));
}

/// Its story stays with the user, who can still want it.
#[test]
fn a_step_with_a_story_can_go_away() {
    let demo = demo();
    demo.write("stories/dearest.md", "The highest fare.\n");
    let (start, _) = PROJECT
        .split_once("[nodes.dearest]")
        .expect("the last step");
    let _client = propose(&demo, &[("cakrawala.toml", start)]);
    let board = Board::start(&demo, true);
    assert_eq!(waits(&board)["steps"], json!(["dearest"]));
    let shown = get(&board, "");
    let wanted = json!({ "steps": ["dearest"], "id": shown["id"] });
    assert_eq!(post(&board, "take", &wanted).0, 200);
    assert!(!file(&demo, "cakrawala.toml").contains("dearest"));
    assert_eq!(file(&demo, "stories/dearest.md"), "The highest fare.\n");
}

/// Nobody proposes that, also if the user goes on with it before or after.
#[test]
fn a_view_that_the_agent_deleted_never_comes_back_as_its_own() {
    let demo = demo();
    demo.write("views/week.toml", WEEK);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    let branch = demo.folder.path().join(".cakrawala/branches/faster");
    std::fs::remove_file(branch.join("views/week.toml")).expect("deleted");
    demo.write("views/week.toml", OTHER_WEEK);
    let file = json!({"branch": "faster", "path": "nodes/dearest.sql", "text": OTHER_DEAREST});
    client.done("write_file", file);
    let done = client.done("propose", json!({"branch": "faster", "why": "More."}));
    assert_eq!(done["views_and_stories"], Value::Null, "{done}");
    let board = Board::start(&demo, true);
    assert_eq!(waits(&board)["steps"], json!(["dearest"]));
    for text in ["title = \"My week\"\n", WEEK] {
        demo.write("views/week.toml", text);
        let shown = get(&board, "");
        let steps = shown["steps"].as_array().map(Vec::len);
        assert_eq!(steps, Some(1), "{shown:#}");
    }
}

/// The name would look like another one, or could not be ticked.
#[test]
fn a_view_with_an_odd_name_is_not_left_out_in_silence() {
    let demo = demo();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "faster"}));
    for name in ["my week", "we\u{200b}ek", "we\u{202e}ek", "a,b"] {
        let path = format!("views/{name}.toml");
        let written = json!({"branch": "faster", "path": path, "text": WEEK});
        let written = client.done("write_file", written);
        let mistake = written["mistakes"][0].as_str().expect("a mistake");
        assert!(mistake.starts_with("nobody can take"), "{mistake}");
        let why = json!({"branch": "faster", "why": "A view."});
        let refused = client.refused("propose", why).to_string();
        assert!(refused.contains("another name"), "{refused}");
        let branch = demo.folder.path().join(".cakrawala/branches/faster");
        std::fs::remove_file(branch.join(path)).expect("deleted");
    }
}

/// It hears of a mistake when it writes the file, because no step finds it.
#[test]
fn an_agent_reads_stories_whole_and_hears_of_mistakes_in_views() {
    let demo = demo();
    let story: String = (0..40).map(|line| format!("Line {line}.\n")).collect();
    demo.write("stories/dearest.md", &story);
    let mut client = Client::start(&demo, NEWEST);
    let begun = client.done("start_branch", json!({"name": "faster"}));
    assert!(
        begun["files"].to_string().contains("stories/dearest.md"),
        "{begun}"
    );
    let look = client.done(
        "look",
        json!({"branch": "faster", "file": "stories/dearest.md"}),
    );
    assert!(look.to_string().contains("Line 39."), "{look}");
    let write = |client: &mut Client, text: &str| {
        let file = json!({"branch": "faster", "path": "views/week.toml", "text": text});
        client.done("write_file", file)
    };
    let wrong = write(&mut client, "[[card]]\nvalue = \"deerest\"\n");
    assert_eq!(
        wrong["mistakes"],
        json!(["line 2: there is no step `deerest`. Did you mean `dearest`?"])
    );
    let refused = client.refused("propose", json!({"branch": "faster", "why": "A view."}));
    assert!(refused.to_string().contains("views/week.toml"), "{refused}");
    let fine = write(&mut client, WEEK);
    assert_eq!(fine["mistakes"], Value::Null, "{fine}");
    let done = client.done("propose", json!({"branch": "faster", "why": "A view."}));
    assert_eq!(done["views_and_stories"], json!(["views/week.toml"]));
}
