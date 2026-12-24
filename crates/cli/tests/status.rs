//! `cakrawala status` and `why`.

use std::net::TcpListener;

use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::recipe::Recipe;

mod common;

use common::{Demo, cakrawala, script};

/// `word` gives its setting, and `count` reads that.
fn demo() -> Demo {
    let step = script("cat; echo $1", "$input; $args[0]");
    let nodes = format!(
        "[nodes.start]\ndata = \"start.txt\"\n\
         [nodes.word]\nrun = [{run}, \"{{letter}}\"]\ninputs = [\"start\"]\nsettings = {{ letter = \"a\" }}\ngives = \"csv\"\n\
         [nodes.again]\nrun = [{run}, \"{{other}}\"]\ninputs = [\"word\"]\nsettings = {{ other = \"b\" }}\ngives = \"csv\"\n\
         [nodes.all]\ncode = \"all.sql\"\ninputs = [\"word\"]\n\
         [nodes.last]\ncode = \"last.sql\"\ninputs = [\"all\"]\n",
        run = step.run
    );
    let files = [
        step.file,
        ("start.txt", "x\n"),
        ("all.sql", "SELECT x FROM word"),
        ("last.sql", "SELECT x FROM \"all\""),
    ];
    Demo::new(
        &nodes
            .replace("nodes.all]", "nodes.every]")
            .replace("\"all\"]", "\"every\"]"),
        &files,
    )
}

fn ask(demo: &Demo, arguments: &[&str]) -> String {
    let ended = cakrawala(demo, arguments, "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    // Without the moment and how long it took.
    let line = |line: &str| match line.split_once("today") {
        Some((before, _)) => format!("{before}today"),
        None => line.to_owned(),
    };
    ended
        .output
        .lines()
        .map(line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn change(demo: &Demo, path: &str, from: &str, to: &str) {
    let text = std::fs::read_to_string(demo.folder.path().join(path)).expect("read");
    assert!(text.contains(from));
    demo.write(path, &text.replace(from, to));
}

#[test]
fn it_says_what_would_run_and_why() {
    let demo = demo();
    demo.write("last.sql", "SELECT x FROM every");
    assert_eq!(
        ask(&demo, &["status"]),
        "demo\n\n  word   would run   has not run yet\n  again  would run   has not run yet\n  every  runs inside last\n  last   would run   has not run yet"
    );
    assert_eq!(ask(&demo, &["run"]), "");
    assert_eq!(
        ask(&demo, &["status"]),
        "demo\n\n  word   up to date  today\n  again  up to date  today\n  every  runs inside last\n  last   up to date  today"
    );
    assert_eq!(
        ask(&demo, &["why", "last"]),
        "last is up to date. It ran today"
    );

    change(&demo, "cakrawala.toml", "letter = \"a\"", "letter = \"c\"");
    change(&demo, "cakrawala.toml", "other = \"b\"", "other = \"d\"");
    assert_eq!(
        ask(&demo, &["status"]),
        "demo\n\n  word   would run   setting `letter` changed\n  again  would run   setting `other` changed\n  every  runs inside last\n  last   may run     if the result of word changes"
    );
    let why = ask(&demo, &["why", "word"]);
    let start = "word would run again. Since the last run, today";
    assert!(why.starts_with(start), "{why}");
    assert!(
        why.contains(
            "\n\n  setting `letter`  was a, is now c\n\nThe same as before: input `start`, "
        ),
        "{why}"
    );
    let why = ask(&demo, &["why", "last"]);
    assert!(why.starts_with("last may run again, if the result of word changes\n\nThe same as before: last.sql, DuckDB 2"), "{why}");
}

#[test]
fn it_looks_through_sql_for_the_reason() {
    let demo = demo();
    demo.write("last.sql", "SELECT x FROM every");
    ask(&demo, &["run"]);
    change(&demo, "all.sql", "SELECT x", "SELECT upper(x) AS x");
    let why = ask(&demo, &["why", "last"]);
    assert!(
        why.contains("\n  input `every`  changed, because\n    all.sql      changed\n"),
        "{why}"
    );
    let status = ask(&demo, &["status"]);
    assert!(
        status.contains("last   would run   input `every` changed"),
        "{status}"
    );
    assert!(status.contains("word   up to date"), "{status}");
}

#[test]
fn going_back_to_an_earlier_version_is_up_to_date() {
    let demo = demo();
    demo.write("last.sql", "SELECT x FROM every");
    ask(&demo, &["run"]);
    change(&demo, "last.sql", "SELECT", "SELECT DISTINCT");
    ask(&demo, &["run"]);
    change(&demo, "last.sql", "SELECT DISTINCT", "SELECT");
    ask(&demo, &["run"]);
    // From here on, the first version is the last one that was used.
    change(&demo, "last.sql", "SELECT", "SELECT 1 AS one,");
    let why = ask(&demo, &["why", "last"]);
    assert!(why.contains("\n  last.sql  changed\n"), "{why}");
}

#[test]
fn data_from_a_pipe_does_not_count_as_the_last_run() {
    let demo = demo();
    demo.write("last.sql", "SELECT x FROM every");
    ask(&demo, &["run"]);
    let ended = cakrawala(&demo, &["run", "--in", "start"], "x\nother\n", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert!(ask(&demo, &["status"]).contains("word   up to date"));
    change(&demo, "cakrawala.toml", "letter = \"a\"", "letter = \"c\"");
    let why = ask(&demo, &["why", "word"]);
    assert!(why.contains("The same as before: input `start`"), "{why}");
}

#[test]
fn a_step_can_run_every_time_or_have_failed() {
    let step = script("echo x; exit $1", "\"x\"; exit $args[0]");
    let nodes = format!(
        "[nodes.fresh]\nrun = [{run}, \"0\"]\ngives = \"csv\"\nreuse = false\n\
         [nodes.next]\ncode = \"next.sql\"\ninputs = [\"fresh\"]\n\
         [nodes.bad]\nrun = [{run}, \"3\"]\ngives = \"csv\"\n",
        run = step.run
    );
    let demo = Demo::new(&nodes, &[step.file, ("next.sql", "SELECT * FROM fresh")]);
    assert_eq!(cakrawala(&demo, &["run"], "", true).code, Some(1));
    assert_eq!(
        ask(&demo, &["status"]),
        "demo\n\n  bad    would run   failed last time\n  fresh  would run   runs every time\n  next   may run     if the result of fresh changes"
    );
    let why = ask(&demo, &["why", "bad"]);
    assert!(
        why.starts_with("bad would run again, because it failed today"),
        "{why}"
    );
    assert!(why.contains("it failed ("), "{why}");
}

/// A run may read one file from the web without a question. Whoever only looks
/// does not expect the internet to be used.
#[test]
fn looking_asks_no_server_without_approval() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.set_nonblocking(true).expect("set");
    let address = listener.local_addr().expect("address");
    let demo = Demo::new(
        &format!(
            "[nodes.web]\ndata = \"http://{address}/t.csv\"\n\
             [nodes.far]\ncode = \"far.sql\"\ninputs = [\"web\"]\n"
        ),
        &[("far.sql", "FROM web")],
    );
    for arguments in [&["status"][..], &["why", "far"], &["clear"]] {
        let ended = cakrawala(&demo, arguments, "", false);
        let asked = listener.accept().map(|(_, from)| from);
        assert!(asked.is_err(), "{arguments:?}: {asked:?}");
        assert_eq!(
            ended.errors,
            "demo needs your approval first: run `cakrawala approve` in a terminal\n"
        );
    }
}

/// A project can come with a ledger of its own, and names of files can contain
/// anything.
#[test]
fn nothing_from_a_project_can_control_the_terminal() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.sql\"\n",
        &[("x.sql", "SELECT 1 AS a")],
    );
    ask(&demo, &["run"]);
    let ledger = Ledger::open(&demo.store).expect("ledger");
    let recipe = ledger.last_recipe("x").expect("read").expect("a recipe");
    drop(ledger);
    let mut forged = serde_json::to_value(&recipe).expect("json");
    for part in ["input", "setting", "gives", "name", "file"] {
        forged["parts"][format!("{part} \u{1b}[2J")] = "x".into();
    }
    let forged: Recipe = serde_json::from_value(forged).expect("recipe");
    let db = rusqlite::Connection::open(demo.folder.path().join(".cakrawala/ledger.db"));
    let db = db.expect("open");
    let text = serde_json::to_string(&forged).expect("json");
    let key = forged.key().to_string();
    db.execute("INSERT INTO recipes VALUES (?, ?)", [&key, &text])
        .expect("insert");
    db.execute("UPDATE used SET key = ?", [&key])
        .expect("update");
    drop(db);
    demo.write("x.sql", "SELECT 2 AS a");
    let why = ask(&demo, &["why", "x"]);
    assert!(why.contains("is gone"), "{why}");
    assert!(!why.contains('\u{1b}'), "{why:?}");
}

/// Each step reads the two before it, so there are more than a million ways to the first.
#[test]
fn a_reason_is_said_once_however_many_ways_lead_to_it() {
    let mut nodes = String::from("[nodes.start]\ndata = \"start.csv\"\n");
    let mut files = vec![("start.csv".to_owned(), "x\n1\n".to_owned())];
    let name = |at: usize| match at.checked_sub(2) {
        Some(step) => format!("s{step}"),
        None => "start".to_owned(),
    };
    for at in 2..34 {
        let (step, one, two) = (name(at), name(at - 1), name(at - 2));
        let (inputs, sql) = match at {
            2 => (format!("\"{one}\""), format!("SELECT x FROM {one}")),
            _ => (
                format!("\"{one}\", \"{two}\""),
                format!("SELECT x FROM {one} UNION ALL SELECT x FROM {two} WHERE x < 0"),
            ),
        };
        nodes +=
            &format!("[nodes.{step}]\ncode = \"{step}.sql\"\ninputs = [{inputs}]\nsave = true\n");
        files.push((format!("{step}.sql"), sql));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (&name[..], &text[..]))
        .collect();
    let demo = Demo::new(&nodes, &files);
    ask(&demo, &["run"]);
    change(&demo, "s0.sql", "x", "x + 1 AS x");
    let start = std::time::Instant::now();
    let why = ask(&demo, &["why", "s3"]);
    let expected = "\n  input `s1`    changed, because\
                    \n    input `s0`  changed, because\
                    \n      s0.sql    changed\
                    \n  input `s2`    changed, because\
                    \n    input `s0`  changed\
                    \n    input `s1`  changed\n";
    assert!(why.contains(expected), "{why}");
    let why = ask(&demo, &["why", "s31"]);
    assert_eq!(why.matches("s0.sql").count(), 1, "{why}");
    ask(&demo, &["preflight"]);
    assert!(start.elapsed().as_secs() < 30);
}
