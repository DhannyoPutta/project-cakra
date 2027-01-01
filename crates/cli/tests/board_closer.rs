//! Looking closer at the files that a step gave, over the calls of the board.

use serde_json::{Value, json};

mod common;

use common::Demo;
use common::board::Board;

const PICTURE: &str = "GIF89a one";

/// Without a package, so nothing comes from the internet.
const PYPROJECT: &str = "[project]\nname = \"p\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
const LOCK: &str = "version = 1\nrevision = 3\nrequires-python = \">=3.10\"\n\n\
    [[package]]\nname = \"p\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";

/// Pictures with their labels beside them, and what a model says about each.
fn photos() -> Demo {
    Demo::new(
        "[nodes.photos]\ndata = \"photos\"\n\
         [nodes.labels]\ndata = \"labels.csv\"\n\
         [nodes.notes]\ndata = \"notes.csv\"\n\
         [nodes.log]\ndata = \"run.log\"\n\
         [nodes.guesses]\ncode = \"guess.py\"\ninputs = [\"photos\", \"labels\"]\n",
        &[
            ("photos/cat/1.gif", PICTURE),
            ("photos/cat/2.gif", PICTURE),
            ("photos/dog/3.gif", PICTURE),
            ("photos/read me.txt", "first\nsecond ERROR here\n"),
            ("photos/.hidden", "key"),
            (
                "labels.csv",
                "id,file,label,sure\n7,cat/1.gif,cat,0.5\n8,C:\\x\\cat\\2.gif,cat,\n\
                 9,dog/3.gif,dog,0.9\n10,dog/3.gif,dog,0.1\n11,gone.gif,dog,1\n",
            ),
            ("notes.csv", "day,words\n1,nothing\n"),
            ("run.log", "INFO start\nERROR no table\n"),
            ("guess.py", "def run(photos, labels):\n    return labels\n"),
            ("pyproject.toml", PYPROJECT),
            ("uv.lock", LOCK),
        ],
    )
}

fn ask(board: &Board, path: &str) -> Value {
    let reply = board.get(&format!("/api/at/1/steps/{path}"));
    assert_eq!(reply.status, 200, "{path}: {}", reply.text());
    reply.json()
}

fn send(board: &Board, path: &str, body: &Value) -> Value {
    let reply = board.post(&format!("/api/at/1/steps/{path}"), body);
    assert_eq!(reply.status, 200, "{path}: {}", reply.text());
    reply.json()
}

#[test]
fn the_files_of_a_folder_are_listed_and_each_says_what_it_is() {
    let demo = photos();
    let board = Board::start(&demo, true);
    let all = ask(&board, "photos/things");
    let names = json!(["cat/1.gif", "cat/2.gif", "dog/3.gif", "read me.txt"]);
    assert_eq!(all["names"], names);
    assert_eq!(
        (&all["bytes"][0], &all["left_out"]),
        (&json!(10), &json!(1))
    );
    assert_eq!(all["is_alone"], false);
    let one = ask(&board, "log/things");
    assert_eq!(
        (&one["is_alone"], &one["names"]),
        (&json!(true), &json!(["log"]))
    );

    let picture = ask(&board, "photos/thing?name=cat%2F1.gif");
    assert_eq!(picture["shape"], "picture");
    let text = ask(&board, "photos/thing?name=read%20me.txt");
    assert_eq!(
        (&text["shape"], &text["bytes"]),
        (&json!("lines"), &json!(24))
    );
    let bytes = ask(&board, "photos/thing?name=read%20me.txt&read_as=bytes");
    assert_eq!(bytes["shape"], "bytes");

    let lines = json!({ "name": "read me.txt", "ask": { "is": "from", "from": 0, "most": 9 } });
    let lines = send(&board, "photos/thing", &lines);
    assert_eq!(lines["lines"][1]["text"], "second ERROR here");
    let sum = send(&board, "log/thing", &json!({ "ask": { "is": "sum" } }));
    assert_eq!(
        (&sum["lines"], &sum["levels"]["error"]),
        (&json!(2), &json!(1))
    );
}

#[test]
fn nothing_else_of_the_project_gets_out() {
    let demo = photos();
    let board = Board::start(&demo, true);
    for no in [
        "photos/thing",
        "photos/thing?name=.hidden",
        "photos/thing?name=..%2Fguess.py",
        "photos/thing?name=%2Fetc%2Fpasswd",
        "photos/thing?name=cat",
        "photos/thing?name=gone",
        "log/thing?name=run.log",
        "nobody/things",
        "guesses/things",
    ] {
        let status = board.get(&format!("/api/at/1/steps/{no}")).status;
        assert_eq!(status, 404, "{no}");
    }
    let wrong = json!({ "name": "read me.txt", "ask": { "is": "delete" } });
    let status = board.post("/api/at/1/steps/photos/thing", &wrong).status;
    assert_eq!(status, 409);
    // Nobody said yes to this project yet, so none of its data shows.
    let stranger = photos();
    let board = Board::start(&stranger, false);
    for path in [
        "photos/things",
        "photos/thing?name=cat%2F1.gif",
        "photos/told",
    ] {
        let status = board.get(&format!("/api/at/1/steps/{path}")).status;
        assert_eq!(status, 409, "{path}");
    }
}

#[test]
fn a_table_says_something_about_each_file() {
    let demo = photos();
    let board = Board::start(&demo, true);
    let tables = ask(&board, "photos/told");
    let tables = tables.as_array().expect("tables");
    assert_eq!(tables.len(), 1, "{tables:?}");
    assert_eq!(
        (&tables[0]["step"], &tables[0]["file"]),
        (&json!("labels"), &json!("file"))
    );
    let columns = tables[0]["columns"].as_array().expect("columns").iter();
    let columns: Vec<_> = columns
        .map(|one| (&one["name"], &one["is_number"]))
        .collect();
    let yes = json!(true);
    let no = json!(false);
    let names = [json!("id"), json!("label"), json!("sure")];
    assert_eq!(
        columns,
        [(&names[0], &yes), (&names[1], &no), (&names[2], &yes)]
    );

    let wanted = json!({
        "from": { "step": "labels", "result": tables[0]["result"] }, "file": "file",
        "columns": ["label", "sure"],
    });
    let told = send(&board, "photos/told", &wanted);
    assert_eq!(told["things"], json!([0, 1, 2]));
    let label = json!({ "name": "label", "words": ["cat", "dog"], "at": [0, 0, 1] });
    assert_eq!(told["columns"][0], label);
    assert_eq!(told["columns"][1]["numbers"], json!([0.5, null, 0.9]));
    assert_eq!((&told["lost"], &told["again"]), (&json!(1), &json!(1)));
    let gone = json!({ "from": { "step": "labels" }, "file": "nothing", "columns": [] });
    let status = board.post("/api/at/1/steps/photos/told", &gone).status;
    assert_eq!(status, 409);
}

/// Nobody has to connect the labels with the pictures first. And the other way round, a table of
/// some of them can show as pictures.
#[test]
fn a_table_and_a_folder_find_each_other() {
    let files = [
        ("photos/a.gif", PICTURE),
        ("photos/b.gif", PICTURE),
        ("other/1.gif", PICTURE),
        ("notes.csv", "day,words\n1,nothing\n"),
        ("labels.csv", "file,label\na.gif,cat\nb.gif,dog\n"),
        ("dogs.sql", "SELECT * FROM labels WHERE label = 'dog'\n"),
    ];
    let demo = Demo::new(
        "[nodes.photos]\ndata = \"photos\"\n\
         [nodes.other]\ndata = \"other\"\n\
         [nodes.notes]\ndata = \"notes.csv\"\n\
         [nodes.labels]\ndata = \"labels.csv\"\n\
         [nodes.dogs]\ncode = \"dogs.sql\"\ninputs = [\"labels\"]\n",
        &files,
    );
    let board = Board::start(&demo, true);
    let tables = ask(&board, "photos/told");
    assert_eq!(tables[0]["step"], "labels", "{tables}");
    let photos = json!([{ "step": "photos", "result": "output", "file": "file" }]);
    assert_eq!(ask(&board, "labels/named"), photos);
    let all = ask(&board, "photos/things?result=output");
    assert_eq!(all["names"], json!(["a.gif", "b.gif"]));
    assert_eq!(ask(&board, "notes/named"), json!([]));
    let status = board.get("/api/at/1/steps/photos/named").status;
    assert_eq!(status, 404, "it is no table");
}

#[test]
fn a_sound_is_told_and_read_in_windows() {
    // 64 values of 8 bits at 8,000 in a second. From 0 to 127 such a value is below the middle.
    let header = "RIFF\x64\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0";
    let values: String = (0_u8..64).map(|at| char::from(at + 64)).collect();
    let sound = format!("{header}data\x40\0\0\0{values}");
    let demo = Demo::new(
        "[nodes.sound]\ndata = \"one.wav\"\n",
        &[("one.wav", &sound)],
    );
    let board = Board::start(&demo, true);
    let said = ask(&board, "sound/thing");
    assert_eq!(
        (&said["kind"], &said["shape"]),
        (&json!("wav"), &json!("strip"))
    );
    assert_eq!(said["about"]["long"], json!(0.008));
    assert_eq!(said["about"]["notes"], json!([]));

    let far =
        json!({ "ask": { "is": "window", "channels": [0], "from": 0, "to": 0.008, "places": 4 } });
    let far = send(&board, "sound/thing", &far);
    // Four numbers with 32 bits each, as base64.
    for side in ["low", "high"] {
        let text = far["channels"][0][side].as_str().expect("numbers");
        assert_eq!(text.len(), 24, "{side}");
    }
    let all = json!({ "ask": { "is": "stretch", "channels": [0], "from": 0, "to": 0.008 } });
    let all = &send(&board, "sound/thing", &all)["channels"][0];
    assert_eq!(
        (&all["many"], &all["low"], &all["low_at"]),
        (&json!(64), &json!(-0.5), &json!(0.0))
    );
    let wrong =
        json!({ "ask": { "is": "window", "channels": [1], "from": 0, "to": 1, "places": 4 } });
    let status = board.post("/api/at/1/steps/sound/thing", &wrong).status;
    assert_eq!(status, 409);
}

#[test]
fn files_that_belong_together_are_found_in_all_steps() {
    let demo = Demo::new(
        "[nodes.genes]\ndata = \"genes.gff\"\n\
         [nodes.genome]\ndata = \"genome.fa\"\n\
         [nodes.log]\ndata = \"run.log\"\n\
         [nodes.more]\ndata = \"more\"\n",
        &[
            (
                "genes.gff",
                "##gff-version 3\nchr1\tx\tgene\t2\t4\t.\t+\t.\tID=a\n",
            ),
            ("genome.fa", ">chr1\nGATTACA\n"),
            ("run.log", "INFO start\n"),
            ("more/read me.txt", "first\n"),
            ("more/small.fa", ">chr2\nGATT\n"),
        ],
    );
    let board = Board::start(&demo, true);
    let found = ask(&board, "genome/beside");
    let found: Vec<_> = found.as_array().expect("files").iter().collect();
    let said = |one: &Value| {
        (
            one["step"].clone(),
            one["name"].clone(),
            one["kind"].clone(),
        )
    };
    assert_eq!(
        found.iter().map(|one| said(one)).collect::<Vec<_>>(),
        [
            (json!("genes"), Value::Null, json!("gff")),
            (json!("more"), json!("small.fa"), json!("fasta")),
        ]
    );
    let small = ask(&board, "more/beside?name=small.fa");
    assert_eq!(small.as_array().expect("files").len(), 2);
    let log = ask(&board, "log/beside");
    assert_eq!(log[0]["name"], "read me.txt");
}

/// A large folder of something else comes before the genes, in the order of the names.
#[test]
fn a_large_folder_does_not_hide_the_files_that_come_after_it() {
    let demo = Demo::new(
        "[nodes.genome]\ndata = \"genome.fa\"\n\
         [nodes.many]\ndata = \"many\"\n\
         [nodes.regions]\ndata = \"genes.gff\"\n",
        &[
            (
                "genes.gff",
                "##gff-version 3\nchr1\tx\tgene\t2\t4\t.\t+\t.\tID=a\n",
            ),
            ("genome.fa", ">chr1\nGATTACA\n"),
        ],
    );
    for i in 0..500 {
        demo.write(&format!("many/{i}.txt"), "text");
    }
    let board = Board::start(&demo, true);
    let found = ask(&board, "genome/beside");
    let steps = found.as_array().expect("files").iter();
    let steps: Vec<_> = steps.map(|one| &one["step"]).collect();
    assert_eq!(steps, ["regions"]);
}
