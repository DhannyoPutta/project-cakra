//! The scratchpad of `cakrawala board`: lines that somebody tries on the results of a project.
//! The tests with Python need uv.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

mod common;

use common::board::Board;
use common::{Demo, cakrawala, results};

const PYPROJECT: &str = include_str!("python/pyproject.toml");
const LOCK: &str = include_str!("python/uv.lock");

/// Two days, and a step in Python with two results.
fn demo() -> Demo {
    let demo = Demo::new(
        "[nodes.sales]\ndata = \"sales.csv\"\n\
         [nodes.daily]\ncode = \"daily.sql\"\ninputs = [\"sales\"]\nsave = true\n\
         [nodes.forecast]\ncode = \"forecast.py\"\ninputs = [\"daily\"]\n\
         gives = { cups = \"parquet\", best = \"value\" }\n",
        &[
            ("sales.csv", "day,cups\nMon,3\nMon,4\nTue,5\n"),
            (
                "daily.sql",
                "SELECT day, sum(cups) AS cups FROM sales GROUP BY day ORDER BY day",
            ),
            (
                "forecast.py",
                "def run(daily):\n    return {'cups': daily.head(1), 'best': 'Mon'}\n",
            ),
        ],
    );
    demo.write("pyproject.toml", PYPROJECT);
    demo.write("uv.lock", LOCK);
    demo
}

fn only_sql() -> Demo {
    Demo::new(
        "[nodes.sales]\ndata = \"sales.csv\"\n\
         [nodes.daily]\ncode = \"daily.sql\"\ninputs = [\"sales\"]\nsave = true\n",
        &[
            ("sales.csv", "day,cups\nMon,3\nMon,4\nTue,5\n"),
            (
                "daily.sql",
                "SELECT day, sum(cups) AS cups FROM sales GROUP BY day ORDER BY day",
            ),
        ],
    )
}

/// Everything in the project but what is only on this computer.
fn files(demo: &Demo) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut open = vec![demo.folder.path().to_owned()];
    while let Some(folder) = open.pop() {
        for entry in fs::read_dir(folder).expect("read") {
            let path = entry.expect("entry").path();
            if path.ends_with(".cakrawala") {
                continue;
            }
            match path.is_dir() {
                true => open.push(path),
                false => {
                    let bytes = fs::read(&path).expect("read");
                    files.insert(path.display().to_string(), bytes);
                }
            }
        }
    }
    files
}

fn post(board: &Board, path: &str, body: &Value) -> Value {
    let reply = board.post(&format!("/api/at/1/tries{path}"), body);
    assert_eq!(reply.status, 200, "{path}: {}", reply.text());
    reply.json()
}

/// Why it did not do that.
fn refused(board: &Board, path: &str, body: &Value) -> String {
    let reply = board.post(&format!("/api/at/1/tries{path}"), body);
    assert_ne!(reply.status, 200, "{path}: {}", reply.text());
    let message = &reply.json()["message"];
    message.as_str().expect("a message").to_owned()
}

fn add(board: &Board, language: &str) -> u64 {
    // Before its first look at the project the board knows nothing.
    board.state();
    let id = &post(board, "", &json!({ "language": language }))["id"];
    id.as_u64().expect("a number")
}

fn write(board: &Board, id: u64, language: &str, text: &str) {
    type_in(board, id, language, text);
    // Where nothing holds a program back, the first one is asked about.
    if language == "python" && !has_sandbox() {
        let asked = settled(board, id)["question"]["id"].take();
        if !asked.is_null() {
            post(board, &format!("/{id}/allow"), &json!({ "id": asked }));
            board.until("looked again", |state| one(state, id)["question"].is_null());
        }
    }
}

fn type_in(board: &Board, id: u64, language: &str, text: &str) {
    let text = json!({ "language": language, "text": text });
    post(board, &format!("/{id}"), &text);
}

fn has_sandbox() -> bool {
    common::guard().has_sandbox().expect("known")
}

fn one(state: &Value, id: u64) -> &Value {
    let mut tries = state["tries"].as_array().expect("tries").iter();
    tries.find(|one| one["id"] == id).expect("the try")
}

/// The try when nothing about it goes on any more.
fn settled(board: &Board, id: u64) -> Value {
    let state = board.until("settled", |state| {
        let one = one(state, id);
        let is_known = one["is_known"] == true || one["text"] == "";
        is_known && one["is_running"] == false && one["seconds"].is_null()
    });
    one(&state, id).clone()
}

/// Its answer to the text that it has.
fn answered(board: &Board, id: u64) -> Value {
    let state = board.until("answered", |state| {
        let one = one(state, id);
        one["ran"]["is_current"] == true && one["is_running"] == false
    });
    one(&state, id).clone()
}

fn run(board: &Board, id: u64) -> Value {
    post(board, &format!("/{id}/run"), &json!({}));
    settled(board, id)
}

fn rows(board: &Board, id: u64) -> Value {
    let reply = board.get(&format!("/api/at/1/tries/{id}/rows"));
    assert_eq!(reply.status, 200, "{}", reply.text());
    reply.json()["rows"].take()
}

#[test]
fn light_sql_answers_while_somebody_types_and_changes_nothing() {
    let demo = only_sql();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let (before, saved) = (files(&demo), results(&demo));
    let board = Board::start_as_it_is(&demo, true);
    assert_eq!(board.state()["tries"], json!([]));

    let id = add(&board, "sql");
    write(&board, id, "sql", "SELECT max(cups) AS most FROM daily");
    let found = answered(&board, id);
    assert_eq!(rows(&board, id), json!([["7"]]));
    assert_eq!(found["reads"], json!(["daily"]));
    assert_eq!(found["ran"]["rows"], 1);
    assert_eq!(found["weight"]["grade"], "light");
    assert_eq!(
        (&found["is_light"], &found["mistake"]),
        (&json!(true), &Value::Null)
    );

    // Half a query says what is wrong, and the last answer stays.
    write(&board, id, "sql", "SELECT max(cups) AS most\nFROM dayly");
    let found = settled(&board, id);
    let mistake =
        json!({ "line": 2, "message": "There is no result `dayly`. Did you mean `daily`?" });
    assert_eq!(found["mistake"], mistake);
    assert_eq!(found["ran"]["is_current"], false);
    assert_eq!(rows(&board, id), json!([["7"]]));

    write(&board, id, "sql", "SELECT cupz FROM daily");
    let message = settled(&board, id)["mistake"]["message"].take();
    assert!(
        message
            .as_str()
            .expect("text")
            .contains("\"cupz\" not found"),
        "{message}"
    );

    assert_eq!((files(&demo), results(&demo)), (before, saved));
    let log = cakrawala(&demo, &["status"], "", true).output;
    assert!(!log.contains("scratchpad"), "{log}");
}

/// Otherwise somebody would look at numbers of yesterday.
#[test]
fn an_answer_is_new_when_what_it_read_is() {
    let demo = only_sql();
    let board = Board::start_as_it_is(&demo, true);
    board.until("run", |state| {
        state["steps"][1]["standing"]["is"] == "up_to_date"
    });
    let id = add(&board, "sql");
    write(&board, id, "sql", "SELECT sum(cups) AS s FROM daily");
    answered(&board, id);
    assert_eq!(rows(&board, id), json!([["12"]]));
    demo.write("sales.csv", "day,cups\nMon,3\n");
    let is_new = |_: &Value| rows(&board, id) == json!([["3"]]);
    board.until("new", is_new);
}

#[test]
fn without_the_switch_sql_waits_for_a_click() {
    let demo = only_sql();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let board = Board::start(&demo, true);
    let id = add(&board, "sql");
    write(&board, id, "sql", "FROM daily");
    assert_eq!(settled(&board, id)["ran"], Value::Null);
    run(&board, id);
    assert_eq!(rows(&board, id), json!([["Mon", "7"], ["Tue", "5"]]));
}

#[test]
fn tries_are_there_the_next_day_and_only_on_this_computer() {
    let demo = only_sql();
    let board = Board::start(&demo, true);
    let (first, second) = (add(&board, "sql"), add(&board, "python"));
    write(&board, first, "sql", "FROM daily");
    write(&board, second, "python", "daily");
    drop(board);
    let board = Board::start(&demo, true);
    let state = board.until("read", |state| {
        state["tries"].as_array().is_some_and(|all| all.len() == 2)
    });
    assert_eq!(one(&state, second)["text"], "daily");
    assert_eq!(one(&state, second)["language"], "python");
    post(&board, &format!("/{second}/delete"), &json!({}));
    assert_eq!(board.state()["tries"].as_array().map(Vec::len), Some(1));
    let shelf = demo.folder.path().join(".cakrawala/scratch");
    assert_eq!(fs::read_dir(shelf).expect("read").count(), 1);
    assert_eq!(
        refused(&board, &format!("/{second}/run"), &json!({})),
        "This try is not there any more."
    );
}

#[test]
fn before_the_yes_nothing_is_tried_or_shown() {
    let demo = demo();
    let shelf = demo.folder.path().join(".cakrawala/scratch");
    fs::create_dir_all(&shelf).expect("a folder");
    fs::write(shelf.join("1.sql"), "FROM sales").expect("write");
    let board = Board::start_as_it_is(&demo, false);
    assert_eq!(board.state()["tries"], json!([]));
    let new = json!({ "language": "sql" });
    assert_eq!(refused(&board, "", &new), "Allow this project first.");
    assert_eq!(
        refused(&board, "/1/run", &json!({})),
        "This try is not there any more."
    );
}

#[test]
fn python_waits_for_a_click_and_shows_a_table_and_what_it_prints() {
    let demo = demo();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let (before, saved) = (files(&demo), results(&demo));
    let board = Board::start_as_it_is(&demo, true);
    let id = add(&board, "python");
    write(
        &board,
        id,
        "python",
        "import polars as pl\nprint(forecast.best)\nbest = daily.sort('cups')\nbest.head(1)",
    );
    let found = settled(&board, id);
    assert_eq!(
        (&found["ran"], &found["mistake"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(found["reads"], json!(["daily", "forecast.best"]));

    let found = run(&board, id);
    assert_eq!(found["mistake"], Value::Null, "{found:#}");
    let ran = &found["ran"];
    assert_eq!(
        (&ran["printed"], &ran["mistake"]),
        (&json!("Mon\n"), &Value::Null)
    );
    assert_eq!(rows(&board, id), json!([["Tue", "5"]]));

    // Every run begins with nothing.
    for (text, shown, printed) in [
        ("1 + 1", json!("2"), ""),
        ("'a text'", json!("a text"), ""),
        ("print('only this')", Value::Null, "only this\n"),
        ("x = 1", Value::Null, ""),
        ("[daily.height, forecast.cups.height]", json!("[2, 1]"), ""),
    ] {
        write(&board, id, "python", text);
        let found = run(&board, id);
        let ran = &found["ran"];
        assert_eq!(ran["mistake"], Value::Null, "{text}: {ran:#}");
        assert_eq!(
            (&ran["text"], &ran["printed"]),
            (&shown, &json!(printed)),
            "{text}"
        );
        assert_eq!(ran["has_rows"], false);
    }
    write(&board, id, "python", "best");
    let ran = run(&board, id)["ran"].take();
    let mistake =
        json!({ "line": 1, "message": "Line 1: best\nNameError: name 'best' is not defined" });
    assert_eq!(ran["mistake"], mistake);

    assert_eq!((files(&demo), results(&demo)), (before, saved));
}

/// Not after each change, or nobody could try anything.
#[test]
fn python_is_asked_about_once_where_nothing_holds_it_back() {
    let demo = demo();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let board = Board::start_as_it_is(&demo, true);
    let id = add(&board, "python");
    type_in(&board, id, "python", "1 + 1");
    let found = run(&board, id);
    if !has_sandbox() {
        assert_eq!(found["ran"], Value::Null, "{found:#}");
        let wrong = json!({ "id": "another" });
        let refusal = refused(&board, &format!("/{id}/allow"), &wrong);
        assert!(refusal.contains("asks for something else"), "{refusal}");
        let yes = json!({ "id": found["question"]["id"] });
        post(&board, &format!("/{id}/allow"), &yes);
        run(&board, id);
    }
    type_in(&board, id, "python", "1 + 2");
    assert_eq!(run(&board, id)["ran"]["text"], "3");
    let other = add(&board, "python");
    type_in(&board, other, "python", "1 + 3");
    assert_eq!(run(&board, other)["ran"]["text"], "4");
}

#[test]
fn a_mistake_in_python_names_the_line_that_was_typed() {
    let demo = demo();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let board = Board::start_as_it_is(&demo, true);
    let id = add(&board, "python");
    let text =
        "import math\n\ndef half(n):\n    return n / 0\n\nprint('so far')\nhalf(daily.height)";
    write(&board, id, "python", text);
    let ran = run(&board, id)["ran"].take();
    let message =
        "Line 7: half(daily.height)\nLine 4: return n / 0\nZeroDivisionError: division by zero";
    assert_eq!(ran["mistake"]["line"], 4);
    assert_eq!(ran["mistake"]["message"], message);
    assert_eq!(ran["printed"], "so far\n");
    write(&board, id, "python", "a = (");
    let found = settled(&board, id);
    assert_eq!(found["mistake"]["line"], 1, "{found:#}");
}

#[test]
fn what_has_no_result_yet_has_to_run_first() {
    let demo = demo();
    let board = Board::start(&demo, true);
    let id = add(&board, "python");
    write(&board, id, "python", "forecast.cups");
    assert_eq!(settled(&board, id)["needs"], "forecast");
    assert_eq!(run(&board, id)["needs"], "forecast");
    board.run(&json!({ "step": "forecast" }));
    board.until("ready", |state| one(state, id)["needs"].is_null());
    run(&board, id);
    assert_eq!(rows(&board, id), json!([["Mon", "7"]]));
}

/// The same question as before a run of the project, and an answer counts only for that one.
#[test]
fn heavy_work_asks_first_if_the_user_wants_that() {
    let demo = only_sql();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    demo.set("ask_from = \"light\"");
    let board = Board::start_as_it_is(&demo, true);
    let id = add(&board, "sql");
    write(&board, id, "sql", "FROM daily");
    assert_eq!(settled(&board, id)["ran"], Value::Null);
    let asks = run(&board, id)["asks"].take();
    assert!(asks["id"].is_string(), "{asks}");
    post(
        &board,
        &format!("/{id}/run"),
        &json!({ "allow": "another" }),
    );
    assert_eq!(settled(&board, id)["ran"], Value::Null);
    post(
        &board,
        &format!("/{id}/run"),
        &json!({ "allow": asks["id"] }),
    );
    settled(&board, id);
    assert_eq!(rows(&board, id), json!([["Mon", "7"], ["Tue", "5"]]));
}

/// A click that nobody can take back would be a bad surprise.
#[test]
fn endless_python_can_be_stopped_and_leaves_nothing() {
    let demo = demo();
    let board = Board::start(&demo, true);
    let id = add(&board, "python");
    write(&board, id, "python", "while True:\n    pass");
    settled(&board, id);
    post(&board, &format!("/{id}/run"), &json!({}));
    board.until("runs", |state| one(state, id)["seconds"].is_number());
    let other = add(&board, "python");
    write(&board, other, "python", "1");
    let busy = "Something else runs. Wait for its end first.";
    assert_eq!(refused(&board, &format!("/{other}/run"), &json!({})), busy);
    post(&board, &format!("/{id}/stop"), &json!({}));
    let found = settled(&board, id);
    assert_eq!(
        (&found["ran"], &found["mistake"]),
        (&Value::Null, &Value::Null)
    );
    let drafts = demo.folder.path().join(".cakrawala/drafts");
    board.until("clean", |_| {
        fs::read_dir(&drafts).expect("read").count() == 0
    });
}

#[test]
fn a_try_becomes_a_step_with_its_file_and_its_wires() {
    let demo = demo();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let board = Board::start(&demo, true);
    let read = |name: &str| fs::read_to_string(demo.folder.path().join(name)).expect("read");

    let id = add(&board, "sql");
    write(&board, id, "sql", "SELECT cups.day\nFROM forecast.cups\n");
    let place = format!("/{id}/step");
    let taken = refused(&board, &place, &json!({ "name": "daily" }));
    assert_eq!(taken, "There is a step `daily` already");
    post(&board, &place, &json!({ "name": "days" }));
    assert_eq!(
        read("nodes/days.sql"),
        "SELECT cups.day\nFROM forecast_cups AS cups\n"
    );
    let manifest = read("cakrawala.toml");
    let added = "\n[nodes.days]\ncode = \"nodes/days.sql\"\ninputs = { forecast_cups = \"forecast.cups\" }\n";
    assert!(manifest.ends_with(added), "{manifest}");
    assert_eq!(board.state()["tries"], json!([]));

    let id = add(&board, "python");
    let place = format!("/{id}/step");
    write(
        &board,
        id,
        "python",
        "import math\n\nbest = daily.head(math.floor(1.5))\nbest",
    );
    let first = refused(&board, &place, &json!({ "name": "best" }));
    assert_eq!(
        first,
        "Run it once, so that it is clear what the step gives."
    );
    run(&board, id);
    post(&board, &place, &json!({ "name": "best" }));
    let code = "import math\n\n\ndef run(daily):\n    best = daily.head(math.floor(1.5))\n    return best\n";
    assert_eq!(read("nodes/best.py"), code);

    let id = add(&board, "python");
    write(&board, id, "python", "print(daily)");
    run(&board, id);
    let nothing = refused(&board, &format!("/{id}/step"), &json!({ "name": "none" }));
    let message =
        "This gives nothing that a step could hand on. End it with a table, a number or a chart.";
    assert_eq!(nothing, message);

    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert!(Path::new(&demo.folder.path().join("nodes/best.py")).exists());
}

/// A query of polars runs only when it is saved, and then a mistake in it was lost.
#[test]
fn a_table_that_cannot_be_made_or_saved_says_or_prints_so() {
    let demo = demo();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let board = Board::start_as_it_is(&demo, true);
    let id = add(&board, "python");
    write(&board, id, "python", "daily.lazy().select('nope')");
    let ran = run(&board, id)["ran"].take();
    let message = ran["mistake"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("nope"), "{ran:#}");

    write(&board, id, "python", "daily.lazy().select('cups')");
    run(&board, id);
    assert_eq!(rows(&board, id), json!([["7"], ["5"]]));

    // Nothing else can read these, but they can be printed.
    let odd = "import polars as pl\npl.DataFrame({'odd': [object()]}, schema={'odd': pl.Object})";
    write(&board, id, "python", odd);
    let ran = run(&board, id)["ran"].take();
    assert_eq!(
        (&ran["mistake"], &ran["has_rows"]),
        (&Value::Null, &json!(false)),
        "{ran:#}"
    );
    assert!(
        ran["text"]
            .as_str()
            .is_some_and(|text| text.contains("odd"))
    );
}

/// Or a page would show what somebody typed in the one that is gone.
#[test]
fn a_new_try_never_gets_the_number_of_one_that_is_gone() {
    let demo = only_sql();
    let board = Board::start(&demo, true);
    let first = add(&board, "sql");
    post(&board, &format!("/{first}/delete"), &json!({}));
    assert_ne!(add(&board, "sql"), first);
}

/// Its result would look like one of the data that is there now.
#[test]
fn what_changes_during_a_try_makes_its_result_old() {
    let demo = demo();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let board = Board::start_as_it_is(&demo, true);
    let id = add(&board, "python");
    let text = "import time\nprint(daily.height)\ntime.sleep(8)";
    write(&board, id, "python", text);
    settled(&board, id);
    post(&board, &format!("/{id}/run"), &json!({}));
    board.until("runs", |state| one(state, id)["seconds"].is_number());
    demo.write("sales.csv", "day,cups\nMon,3\n");
    let state = board.until("ran", |state| !one(state, id)["ran"].is_null());
    assert_eq!(one(&state, id)["ran"]["printed"], "2\n");
    board.until("old", |state| {
        let one = one(state, id);
        one["is_known"] == true && one["ran"]["is_current"] == false
    });
}

/// It said nothing any more after the next look at the project.
#[test]
fn a_mistake_of_a_query_stays_until_something_changes() {
    let demo = only_sql();
    let board = Board::start_as_it_is(&demo, true);
    board.until("run", |state| {
        state["steps"][1]["standing"]["is"] == "up_to_date"
    });
    let id = add(&board, "sql");
    let text = "SELECT CAST(day AS INTEGER) AS n FROM daily";
    write(&board, id, "sql", text);
    let has_mistake = |state: &Value| {
        let one = one(state, id);
        let message = one["mistake"]["message"].as_str().unwrap_or_default();
        message.contains("Mon") && one["is_running"] == false && one["seconds"].is_null()
    };
    let looks = board.until("wrong", has_mistake)["looks"].take();
    let manifest = demo.folder.path().join("cakrawala.toml");
    let text = fs::read_to_string(&manifest).expect("read");
    let more = format!("{text}[nodes.more]\ndata = \"sales.csv\"\n");
    fs::write(&manifest, more).expect("write");
    board.until("looked again", |state| state["looks"] != looks);
    std::thread::sleep(std::time::Duration::from_secs(1));
    let found = settled(&board, id);
    let message = found["mistake"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("Mon"), "{found:#}");
}

/// Each of them can use all of the memory.
#[test]
fn a_run_waits_for_python_in_the_scratchpad() {
    let demo = demo();
    let board = Board::start(&demo, true);
    let id = add(&board, "python");
    write(&board, id, "python", "while True:\n    pass");
    settled(&board, id);
    post(&board, &format!("/{id}/run"), &json!({}));
    board.until("runs", |state| one(state, id)["seconds"].is_number());
    let reply = board.post("/api/at/1/run", &json!({ "step": "daily" }));
    assert_ne!(reply.status, 200, "{}", reply.text());
    assert_eq!(
        reply.json()["message"],
        "A try in the scratchpad runs. Wait for its end, or stop it first."
    );
    post(&board, &format!("/{id}/stop"), &json!({}));
    settled(&board, id);
    board.run(&json!({ "step": "daily" }));
}

#[test]
fn sql_answers_again_after_a_visit_to_python() {
    let demo = only_sql();
    let board = Board::start_as_it_is(&demo, true);
    board.until("run", |state| {
        state["steps"][1]["standing"]["is"] == "up_to_date"
    });
    let id = add(&board, "sql");
    write(&board, id, "sql", "FROM daily");
    answered(&board, id);
    write(&board, id, "python", "FROM daily");
    assert_eq!(settled(&board, id)["ran"], Value::Null);
    write(&board, id, "sql", "FROM daily");
    answered(&board, id);
}

/// The state goes to the page with every change.
#[test]
fn only_so_much_of_a_long_text_is_shown() {
    let demo = demo();
    let board = Board::start(&demo, true);
    let id = add(&board, "python");
    let text = "for n in range(20000):\n    print('line', n)\n'long' * 20000";
    write(&board, id, "python", text);
    let ran = run(&board, id)["ran"].take();
    let part = |name: &str| ran[name].as_str().expect("a text").to_owned();
    let (printed, text) = (part("printed"), part("text"));
    assert!(printed.len() < 40_000 && text.len() < 40_000);
    assert!(printed.starts_with("… (the start is not shown)\nline "));
    assert!(printed.ends_with("line 19999\n"));
    assert!(text.ends_with("long\n… (the rest is not shown)"), "{text}");
    write(&board, id, "python", "raise ValueError('long' * 90000)");
    let ran = run(&board, id)["ran"].take();
    let message = ran["mistake"]["message"].as_str().expect("a text");
    assert!(message.contains("ValueError: longlong"), "{message}");
    assert!(message.len() < 40_000);
    assert_eq!(ran["mistake"]["line"], 1);
}
