//! Stories on the board: the text of each step, with its cards and pictures.

use std::fs;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

mod common;

use common::board::Board;
use common::{Demo, cakrawala, read};

fn shop() -> Demo {
    Demo::new(
        "[nodes.sales]\ndata = \"sales.csv\"\n\
         [nodes.daily]\ncode = \"nodes/daily.sql\"\ninputs = [\"sales\"]\nsave = true\n",
        &[
            ("sales.csv", "day,cups\n1,3\n1,4\n2,5\n"),
            (
                "nodes/daily.sql",
                "SELECT day, sum(cups) AS cups FROM sales GROUP BY day ORDER BY day",
            ),
        ],
    )
}

/// How often the board looked at the project, once it is done with what the first look made.
fn quiet(board: &Board) -> Value {
    // The first look counts the rows of the data. Its record is new, so there is a second look,
    // which comes late on a busy computer.
    let state = board.until("the second look", |state| state["looks"].as_u64() > Some(1));
    let looks = state["looks"].clone();
    thread::sleep(Duration::from_secs(3));
    match board.state()["looks"] == looks {
        true => looks,
        false => quiet(board),
    }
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

fn write(board: &Board, step: &str, text: &str, before: &Value) -> Value {
    let new = json!({ "text": text, "before": before });
    post(board, &format!("/steps/{step}/story"), &new)
}

#[test]
fn a_story_is_written_and_shown_and_nothing_runs() {
    let demo = shop();
    let board = Board::start(&demo, true);
    let path = "/steps/daily/story";
    let empty = get(&board, path);
    assert_eq!(empty["text"], "");
    assert_eq!(empty["file"], "stories/daily.md");
    assert_eq!(board.state()["stories"], json!({}));
    let looks = quiet(&board);

    let written = write(&board, "daily", "Cups of **each day**.", &empty["version"]);
    let file = demo.folder.path().join("stories/daily.md");
    assert_eq!(read(&file), "Cups of **each day**.");
    let state = board.state();
    let story = &state["stories"]["daily"];
    assert_eq!(story["text"], "Cups of **each day**.");
    assert_eq!(story["version"], written["version"]);
    assert_eq!(get(&board, path)["version"], written["version"]);

    // Another editor.
    demo.write("stories/daily.md", "All cups.");
    let state = board.until("the other text", |state| {
        state["stories"]["daily"]["text"] == "All cups."
    });
    assert_eq!(state["looks"], looks, "nobody looked at the project again");
    let late = write(&board, "daily", "Mine.", &written["version"]);
    assert_eq!(late["version"], Value::Null);
    assert_eq!(late["now"]["text"], "All cups.");
    assert_eq!(read(&file), "All cups.");

    // Data has one too, and an empty one is no file.
    let version = write(&board, "sales", "From the till.", &json!(""))["version"].clone();
    write(&board, "sales", "", &version);
    assert!(!demo.folder.path().join("stories/sales.md").exists());

    let nobody = json!({ "text": "a", "before": "" });
    let no = board.post("/api/at/1/steps/..%2Fx/story", &nobody).json();
    assert_eq!(no["error"], "trouble");
    assert!(!demo.folder.path().join("x.md").exists());
    assert_eq!(board.state()["last_run"], Value::Null);
}

#[test]
fn a_story_goes_along_when_its_step_gets_another_name() {
    let demo = shop();
    demo.write("stories/daily.md", "Of {daily}.");
    demo.write("stories/sales.md", "Goes to {daily.output}.");
    let board = Board::start(&demo, true);
    let rename = json!({ "change": { "do": "rename", "step": "daily", "name": "days" } });
    post(&board, "/change", &rename);
    let folder = demo.folder.path().join("stories");
    assert_eq!(read(&folder.join("days.md")), "Of {days}.");
    assert_eq!(read(&folder.join("sales.md")), "Goes to {days.output}.");
    board.until("the new name", |state| {
        state["stories"]["days"]["text"] == "Of {days}." && state["stories"]["daily"].is_null()
    });
}

#[test]
fn a_new_name_never_hides_a_story_behind_an_older_one() {
    let demo = shop();
    demo.write("stories/daily.md", "Mine.");
    demo.write("stories/days.md", "Of a step that is gone.");
    let board = Board::start(&demo, true);
    let rename = json!({ "change": { "do": "rename", "step": "daily", "name": "days" } });
    let refused = board.post("/api/at/1/change", &rename).json();
    let message = refused["message"].as_str().expect("why");
    assert!(message.contains("stories/days.md"), "{message}");
    let project = read(&demo.folder.path().join("cakrawala.toml"));
    assert!(project.contains("[nodes.daily]"), "nothing is changed");
    assert_eq!(read(&demo.folder.path().join("stories/daily.md")), "Mine.");
}

#[test]
fn cards_of_a_story_are_read_and_written() {
    let demo = shop();
    let board = Board::start(&demo, true);
    let texts = json!({ "texts": ["value = \"daily\"", "table = \"dayly\"", "value ="] });
    let cards = get_cards(&board, &texts);
    assert_eq!(cards[0]["value"], "daily");
    assert_eq!(cards[0]["mistake"], Value::Null);
    let message = cards[1]["mistake"]["message"].as_str().expect("text");
    assert!(message.contains("Did you mean `daily`?"), "{message}");
    assert_eq!(cards[2]["mistake"]["line"], 1);

    let new =
        json!({ "text": "# mine\ntable = \"daily\"\n", "shows": { "table": "daily", "rows": 3 } });
    let text = post(&board, "/stories/card", &new)["text"].clone();
    assert_eq!(text, "# mine\ntable = \"daily\"\nrows = 3\n");
    let bad = json!({ "text": "", "shows": { "table": "nothing" } });
    let bad = board.post("/api/at/1/stories/card", &bad).json();
    assert_eq!(bad["error"], "trouble");
}

fn get_cards(board: &Board, texts: &Value) -> Value {
    post(board, "/stories/cards", texts)["cards"].clone()
}

#[test]
fn a_picture_is_saved_and_shown_only_to_the_board() {
    let demo = shop();
    let board = Board::start(&demo, true);
    let add = |text: &str| {
        let start = "POST /api/at/1/steps/daily/story/pictures";
        let headers = [("Host", &board.host[..]), ("Cakrawala-Key", &board.key)];
        board.raw(start, &headers, text)
    };
    let saved = add("GIF89a and more");
    assert_eq!(saved.json(), json!({ "path": "pictures/daily-1.gif" }));
    let path = "/api/at/1/stories/pictures/daily-1.gif";
    let shown = board.get(path);
    assert_eq!(shown.text(), "GIF89a and more");
    assert_eq!(shown.header("content-type"), Some("image/gif"));
    let policy = shown.header("content-security-policy").expect("policy");
    assert!(policy.contains("sandbox"), "{policy}");
    assert_eq!(
        board
            .raw(&format!("GET {path}"), &[("Host", &board.host)], "")
            .status,
        401
    );

    let no = add("<svg xmlns='http://www.w3.org/2000/svg'/>");
    assert_eq!(no.json()["error"], "trouble");
    demo.write("stories/pictures/page.gif", "<script>alert(1)</script>");
    for name in ["page.gif", "..%2F..%2Fsales.csv", "gone.gif"] {
        let no = board.get(&format!("/api/at/1/stories/pictures/{name}"));
        assert_eq!(no.status, 404, "{name}");
    }
}

#[test]
fn an_earlier_run_has_the_stories_from_then() {
    let demo = shop();
    demo.write("stories/daily.md", "As it was.");
    let run = |demo: &Demo| {
        let ended = cakrawala(demo, &["run"], "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
    };
    run(&demo);
    demo.write("stories/daily.md", "As it is.");
    demo.write("nodes/daily.sql", "SELECT day, cups FROM sales");
    run(&demo);
    let board = Board::start(&demo, true);
    let past = get(&board, "/history/1");
    assert_eq!(past["stories"]["daily"]["text"], "As it was.");
    let story = get(&board, "/steps/daily/story?past=1");
    assert_eq!(
        (&story["text"], &story["version"]),
        (&json!("As it was."), &Value::Null)
    );
    let cards = post(
        &board,
        "/stories/cards",
        &json!({ "texts": ["table = \"daily\""], "past": 1 }),
    );
    assert_eq!(cards["cards"][0]["mistake"], Value::Null);
    assert_eq!(
        fs::read(demo.folder.path().join("stories/daily.md")).expect("text"),
        b"As it is."
    );
}
