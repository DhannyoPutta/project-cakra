//! Earlier runs on the board: what the page gets, and what it can do with them.

use std::fs;

use serde_json::{Value, json};

mod common;

use common::board::{Board, step};
use common::{Demo, cakrawala, read};

const TOTAL: &str = "SELECT sum(cups) AS cups FROM daily";

/// Adds up the cups of each day, and all of them.
fn shop() -> Demo {
    Demo::new(
        "[nodes.sales]\ndata = \"sales.csv\"\n\
         [nodes.daily]\ncode = \"nodes/daily.sql\"\ninputs = [\"sales\"]\nsave = true\n\
         [nodes.total]\ncode = \"nodes/total.sql\"\ninputs = [\"daily\"]\n",
        &[
            ("sales.csv", "day,cups\n1,3\n1,4\n2,5\n"),
            (
                "nodes/daily.sql",
                "SELECT day, sum(cups) AS cups FROM sales GROUP BY day ORDER BY day",
            ),
            ("nodes/total.sql", TOTAL),
        ],
    )
}

fn run(demo: &Demo) {
    let ended = cakrawala(demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

/// Two runs, with other SQL in the second one.
fn two_runs() -> Demo {
    let demo = shop();
    run(&demo);
    demo.write(
        "nodes/daily.sql",
        "SELECT day, sum(cups) * 10 AS cups FROM sales GROUP BY day ORDER BY day",
    );
    run(&demo);
    demo
}

fn get(board: &Board, path: &str) -> Value {
    let reply = board.get(&format!("/api/at/1{path}"));
    assert_eq!(reply.status, 200, "{path}: {}", reply.text());
    reply.json()
}

fn post(board: &Board, path: &str, body: &Value) -> Value {
    let reply = board.post(&format!("/api/at/1{path}"), body);
    assert_eq!(reply.status, 200, "{path}: {}", reply.text());
    reply.json()
}

/// The status and the short name of what is wrong.
fn refused(board: &Board, path: &str) -> (u16, String) {
    let reply = board.get(&format!("/api/at/1{path}"));
    let error = reply.json()["error"].as_str().map(str::to_owned);
    (reply.status, error.unwrap_or_default())
}

fn file(demo: &Demo, name: &str) -> String {
    read(&demo.folder.path().join(name))
}

#[test]
fn the_list_says_what_changed_and_how_the_values_moved() {
    let demo = two_runs();
    let board = Board::start(&demo, true);
    // On a slow computer there is not enough time for all values, and then one asks again.
    let mut lists = (0..50).map(|_| get(&board, "/history"));
    let list = lists.find(|list| list["is_whole"] == true);
    let list = list.expect("all values at some time");
    assert_eq!(list["has_more"], false);
    let runs = list["runs"].as_array().expect("runs");
    let [second, first] = &runs[..] else {
        panic!("{list:#}");
    };
    assert_eq!((&second["id"], &first["id"]), (&json!(2), &json!(1)));
    assert_eq!(second["is_now"], true);
    assert_eq!(first["is_now"], false);
    assert_eq!(second["bad"], json!([]));
    assert_eq!(second["grade"], "light");
    let changes = second["changes"].to_string();
    assert!(changes.contains("daily.sql"), "{changes}");
    assert_eq!(
        second["values"],
        json!([{ "name": "total", "before": "12", "now": "120" }]),
    );
    assert_eq!(list["count"], 2);
    assert_eq!(list["room"]["limit"], "5 GB");
    assert_eq!(list["room"]["is_over"], false);

    let older = get(&board, "/history?before=2");
    assert_eq!(older["runs"].as_array().map(Vec::len), Some(1));
    assert_eq!(older["runs"][0]["id"], 1);
}

#[test]
fn an_earlier_run_is_shown_as_it_was() {
    let demo = two_runs();
    let board = Board::start(&demo, true);
    let now = board.until("seen", |state| step(state, "total")["looks"][0].is_object());
    let then = get(&board, "/history/1");
    for (field, _) in now.as_object().expect("a state") {
        assert!(then.get(field).is_some(), "{field} is not there");
    }
    assert_eq!(then["past"]["id"], 1);
    assert_eq!(then["folder"], now["folder"]);
    assert_eq!(step(&then, "sales")["file"], "sales.csv");
    assert_eq!(step(&then, "daily")["standing"]["is"], "up_to_date");
    assert_eq!(step(&then, "total")["looks"][0]["value"], "12");
    assert_eq!(step(&now, "total")["looks"][0]["value"], "120");

    let rows = |path: &str| get(&board, path)["rows"].clone();
    assert_eq!(
        rows("/steps/daily/rows?past=1"),
        json!([["1", "7"], ["2", "5"]])
    );
    assert_eq!(rows("/steps/daily/rows"), json!([["1", "70"], ["2", "50"]]));
    let then_as_text = json!({ "past": 1, "sift": { "sort": { "column": "day", "down": true } } });
    let reply = board.post("/api/at/1/steps/daily/csv", &then_as_text);
    assert_eq!(reply.text(), "day,cups\n2,5\n1,7\n");
    let copied = post(&board, "/steps/daily/copy", &then_as_text);
    assert_eq!(copied["text"], "day\tcups\n2\t5\n1\t7\n");
    let code = get(&board, "/steps/daily/code?past=1");
    let text = code["text"].as_str().expect("code");
    assert!(!text.contains("* 10"), "{text}");
    assert_eq!(code["version"], Value::Null);
    assert_eq!(code["why"], "This is the code of an earlier run");

    // The data is still the same one.
    assert_eq!(
        rows("/steps/sales/rows?past=1").as_array().map(Vec::len),
        Some(3)
    );
    demo.write("sales.csv", "day,cups\n1,3\n");
    get(&board, "/history/1");
    let reply = board.get("/api/at/1/steps/sales/rows?past=1");
    assert_eq!(reply.status, 404);
    assert!(
        reply.text().contains("this data may have changed"),
        "{}",
        reply.text()
    );

    let none = || (404, "no_run".to_owned());
    assert_eq!(refused(&board, "/history/9"), none());
    assert_eq!(refused(&board, "/steps/daily/rows?past=9"), none());
    assert_eq!(refused(&board, "/history/x").0, 400);
}

#[test]
fn two_runs_are_compared() {
    let demo = two_runs();
    let board = Board::start(&demo, true);
    let same_as_now = get(&board, "/history/compare?one=1");
    let found = get(&board, "/history/compare?one=1&other=2");
    assert_eq!(found, same_as_now);
    assert_eq!(found["has_mistakes"], false);
    assert_eq!(found["files"].as_array().map(Vec::len), Some(1));
    assert_eq!(found["files"][0]["file"], "nodes/daily.sql");
    let lines = found["files"][0]["lines"].as_array().expect("lines");
    let kinds: Vec<_> = lines.iter().map(|line| &line["is"]).collect();
    assert_eq!(kinds, ["gone", "new"]);
    assert_eq!(
        found["values"],
        json!([{
            "step": "total", "result": "output", "before": "12", "now": "120", "is_same": false,
        }]),
    );
    let results = found["results"].as_array().expect("results");
    assert_eq!(results.len(), 1, "{found:#}");
    assert_eq!(results[0]["step"], "daily");
    assert_eq!(results[0]["is"], "table");
    assert_eq!(results[0]["words"], "2 of 2 rows are different");
    assert_eq!(results[0]["rows"].as_array().map(Vec::len), Some(2));

    let same = get(&board, "/history/compare?one=2");
    assert_eq!(same["files"], json!([]));
    assert_eq!(same["results"], json!([]));
    assert_eq!(same["values"][0]["is_same"], true);
}

/// The page can have one open while somebody runs the project again.
#[test]
fn an_earlier_run_does_not_keep_what_is_gone() {
    let demo = two_runs();
    let board = Board::start(&demo, true);
    board.until("seen", |state| {
        step(state, "total")["looks"][0]["value"] == "120"
    });
    let found = get(&board, "/history/compare?one=1&other=2");
    assert_eq!(found["results"][0]["is"], "table", "{found:#}");
    let daily = file(&demo, "nodes/daily.sql");
    demo.write("nodes/daily.sql", &daily.replace("* 10", "* 100"));
    demo.write(".cakrawala/history-limit", "1B");
    run(&demo);
    board.until("run again", |state| {
        step(state, "total")["looks"][0]["value"] == "1200"
    });
    let found = get(&board, "/history/compare?one=1&other=2");
    assert_eq!(found["results"][0]["step"], "daily", "{found:#}");
    let words = "Neither has a result any more";
    assert!(found["results"].to_string().contains(words), "{found:#}");
}

#[test]
fn a_star_and_the_limit_are_kept() {
    let demo = two_runs();
    let board = Board::start(&demo, true);
    post(&board, "/history/1/star", &json!({ "on": true }));
    let star = || get(&board, "/history")["runs"][1]["has_star"].clone();
    assert_eq!(star(), true);
    post(&board, "/history/1/star", &json!({ "on": false }));
    assert_eq!(star(), false);
    let reply = board.post("/api/at/1/history/9/star", &json!({ "on": true }));
    assert_eq!(reply.status, 404);

    let room = post(&board, "/history/limit", &json!({ "limit": "20 GB" }));
    assert_eq!(room["limit"], "20 GB");
    assert_eq!(get(&board, "/history")["room"]["limit"], "20 GB");
    let reply = board.post("/api/at/1/history/limit", &json!({ "limit": "a lot" }));
    assert_eq!(reply.status, 400);
    assert_eq!(get(&board, "/history")["room"]["limit"], "20 GB");
}

#[test]
fn a_run_comes_back_only_as_the_question_said() {
    let demo = two_runs();
    let board = Board::start(&demo, true);
    let question = get(&board, "/history/1/back");
    assert_eq!(question["changed"], json!(["nodes/daily.sql"]));
    assert_eq!(question["new"], json!([]));
    assert_eq!(question["is_empty"], false);
    let fits = question["fits"].to_string();
    assert!(fits.contains("nothing has to run"), "{fits}");

    // Somebody changes the file while the question is there.
    demo.write("nodes/daily.sql", "SELECT 1 AS day, 2 AS cups");
    let id = json!({ "id": question["id"] });
    let reply = board.post("/api/at/1/history/1/back", &id);
    assert_eq!(reply.status, 409, "{}", reply.text());
    assert_eq!(reply.json()["error"], "changed");
    assert_eq!(file(&demo, "nodes/daily.sql"), "SELECT 1 AS day, 2 AS cups");

    let question = get(&board, "/history/1/back");
    let id = json!({ "id": question["id"] });
    let done = post(&board, "/history/1/back", &id);
    assert_eq!(done["kept"], 3);
    assert!(!file(&demo, "nodes/daily.sql").contains("* 10"));
    let state = board.until("back", |state| {
        step(state, "total")["looks"][0]["value"] == "12"
    });
    assert_eq!(step(&state, "total")["standing"]["is"], "up_to_date");
    // The version of before is in the list, and nothing of it is lost.
    let list = get(&board, "/history");
    assert_eq!(list["runs"][0]["is_kept"], true);
    let code = get(&board, "/steps/daily/code?past=3");
    assert_eq!(code["text"], "SELECT 1 AS day, 2 AS cups");
    assert_eq!(get(&board, "/history/1/back")["is_empty"], true);
}

#[test]
fn a_project_with_mistakes_can_go_back() {
    let demo = two_runs();
    demo.write("cakrawala.toml", "[project");
    let board = Board::start(&demo, false);
    assert_eq!(
        get(&board, "/history")["runs"].as_array().map(Vec::len),
        Some(2)
    );
    let then = get(&board, "/history/2");
    assert_eq!(step(&then, "total")["looks"][0]["value"], "120");
    let question = get(&board, "/history/2/back");
    assert_eq!(question["changed"], json!(["cakrawala.toml"]));
    post(&board, "/history/2/back", &json!({ "id": question["id"] }));
    board.until("back", |state| state["trouble"].is_null());
    assert_eq!(get(&board, "/history/compare?one=2")["files"], json!([]));
}

/// The history can come with a project of somebody else.
#[test]
fn nothing_of_the_history_is_shown_before_the_yes() {
    let demo = two_runs();
    // Data outside of the project has to be allowed first.
    let outside = demo.home.path().join("other.csv");
    fs::write(&outside, "day,cups\n1,1\n").expect("write");
    let manifest = file(&demo, "cakrawala.toml");
    let place = outside.to_str().expect("text").replace('\\', "/");
    demo.write("cakrawala.toml", &manifest.replace("sales.csv", &place));
    let board = Board::start(&demo, false);
    assert!(board.state()["question"].is_object());
    for path in [
        "/history",
        "/history/1",
        "/history/1/back",
        "/history/compare?one=1",
        "/steps/daily/rows?past=1",
        "/steps/daily/code?past=1",
        "/steps/total/drawn?past=1&way=line&across=cups&column=cups",
    ] {
        let asks = (409, "asks_first".to_owned());
        assert_eq!(refused(&board, path), asks, "{path}");
    }
    for (path, body) in [
        ("/history/1/star", json!({ "on": true })),
        ("/history/limit", json!({ "limit": "1 GB" })),
        ("/history/1/back", json!({ "id": "x" })),
        ("/steps/daily/csv", json!({ "past": 1, "sift": {} })),
        ("/steps/daily/copy", json!({ "past": 1, "sift": {} })),
        (
            "/figure",
            json!({ "past": 1, "show": {
                "part": "histogram", "settings": { "from": "total", "of": "cups" },
            } }),
        ),
        (
            "/figure/row",
            json!({ "past": 1, "at": [1, 1], "show": {
                "part": "scatter_plot", "settings": { "from": "total", "across": "cups", "of": "cups" },
            } }),
        ),
    ] {
        let reply = board.post(&format!("/api/at/1{path}"), &body);
        assert_eq!(reply.status, 409, "{path}: {}", reply.text());
    }
}

#[test]
fn an_empty_list_says_whether_there_were_runs() {
    let demo = shop();
    let board = Board::start(&demo, true);
    assert_eq!(get(&board, "/history")["was_cleared"], false);
    run(&demo);
    let versions = demo.folder.path().join(".cakrawala/history/projects");
    fs::remove_dir_all(versions).expect("delete");
    let list = get(&board, "/history");
    assert_eq!(list["runs"], json!([]));
    assert_eq!(list["count"], 0);
    assert_eq!(list["was_cleared"], true);
}

/// The colours of the wires belong to a run as the places of the cards do.
#[test]
fn colours_of_wires_belong_to_a_run() {
    const WIRE: &str = "layout/wire-total-daily-daily-output.toml";
    let demo = shop();
    demo.write(WIRE, "from = \"daily.output\"\ncolour = \"teal\"\n");
    demo.write("layout/total.toml", "by = [1, 1]\n");
    run(&demo);
    demo.write("nodes/total.sql", "SELECT max(cups) AS cups FROM daily");
    demo.write(WIRE, "from = \"daily.output\"\ncolour = \"pink\"\n");
    let board = Board::start(&demo, true);
    let colour = |state: &Value| state["wire_colours"][0]["colour"].clone();
    board.until("seen", |state| colour(state) == "pink");
    let then = get(&board, "/history/1");
    assert_eq!((colour(&then), &then["placed"]), (json!("teal"), &json!(0)));

    let question = get(&board, "/history/1/back");
    assert_eq!(
        (&question["wires"], &question["cards"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(question["changed"], json!(["nodes/total.sql"]));
    post(&board, "/history/1/back", &json!({ "id": question["id"] }));
    board.until("back", |state| colour(state) == "teal");
}
