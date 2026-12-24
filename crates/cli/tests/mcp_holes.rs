//! What a review of the server for agents found: files of the user that got out, work that
//! the wallet did not stop, and answers that were not true.

mod common;

use common::agent::{Client, FAST, NEWEST, taxi, text, wallet};
use common::{Demo, FREE, approve, cakrawala, read, script};
use serde_json::{Value, json};

fn write(client: &mut Client, path: &str, text: &str) {
    let file = json!({"branch": "a", "path": path, "text": text});
    client.done("write_file", file);
}

/// Adds nodes to the project of the user.
fn add(demo: &Demo, nodes: &str) {
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    demo.write("cakrawala.toml", &(manifest + nodes));
}

/// About how many bytes, such as `23.2 MB`.
fn bytes(shown: &Value) -> f64 {
    let (number, unit) = text(shown).split_once(' ').expect("a unit");
    let unit = ["B", "kB", "MB", "GB", "TB"]
        .iter()
        .position(|known| *known == unit);
    let number: f64 = number.parse().expect("a number");
    number * 1000_f64.powi(unit.expect("a unit") as i32)
}

#[test]
fn the_price_of_a_run_is_what_the_wallet_took() {
    let demo = taxi();
    // Nobody knows before what it needs.
    let busy = script(
        "i=0\nwhile [ $i -lt 300000 ]; do i=$((i+1)); done\ncat \"$1\" > \"$2\"\n",
        "for ($i = 0; $i -lt 3000000; $i++) {}\nGet-Content $args[0] | Set-Content $args[1]\n",
    );
    add(
        &demo,
        &format!(
            "\n[nodes.copied]\nrun = [{}, \"{{by_zone}}\", \"{{output}}\"]\n\
             inputs = [\"by_zone\"]\ngives = \"csv\"\n{FREE}",
            busy.run
        ),
    );
    demo.write(busy.file.0, busy.file.1);
    demo.write("nodes/by_zone.sql", FAST);
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let run = client.done("run", json!({"branch": "a", "steps": ["copied"]}));
    let runs = wallet(&demo).state().expect("a wallet").runs;
    let paid = runs.iter().find(|run| !run.branch.is_empty());
    let taken = paid.expect("a run").data as f64;
    let shown = bytes(&run["price"]);
    assert!((shown / taken - 1.0).abs() < 0.05, "{taken}: {run}");
    client.leave();
}

/// The lines about runs of what `cakrawala wallet` shows.
fn shown_runs(demo: &Demo) -> Vec<String> {
    let ended = cakrawala(demo, &["wallet"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let lines = ended.output.lines().map(str::to_owned);
    lines.filter(|line| line.contains("  a  ")).collect()
}

#[test]
fn the_wallet_counts_the_steps_of_a_run_and_keeps_whole_names() {
    let demo = taxi();
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let names: Vec<String> = (0..41).map(|n| format!("a_long_name_{n}")).collect();
    let nodes = names
        .iter()
        .map(|name| format!("[nodes.{name}]\ncode = \"nodes/one.sql\"\n"));
    write(&mut client, "nodes/one.sql", "SELECT 1 AS one\n");
    let nodes = format!(
        "[project]\nformat = 1\nname = \"demo\"\n{}",
        nodes.collect::<String>()
    );
    write(&mut client, "cakrawala.toml", &nodes);
    client.done("run", json!({"branch": "a"}));
    assert!(shown_runs(&demo)[0].contains("  a_long_name_0 and 40 more  done"));
    let state = wallet(&demo).state().expect("a wallet");
    let listed = &state.runs[0].steps;
    let (listed, more) = listed.rsplit_once(" and ").expect("more");
    let listed: Vec<&str> = listed.split(", ").collect();
    let is_whole = |shown: &&str| names.iter().any(|name| name == shown);
    assert!(listed.iter().all(is_whole), "{listed:?}");
    assert_eq!(more, format!("{} more", 41 - listed.len()));

    // The second time, there is nothing left to do.
    client.done("run", json!({"branch": "a"}));
    let last = shown_runs(&demo).pop().expect("a line");
    assert!(last.contains("  a  nothing to run "), "{last}");
    client.leave();
}

#[test]
fn addresses_in_rows_stay_the_same_without_a_password() {
    let same = [
        "https://example.com:8080/@joe/post",
        "https://example.com/find?q=cats&at=@joe#top",
        "https://example.com:8080?by=a:b@c",
        "http://[::1]/@joe",
        "https://web.example/https://example.com:80/@joe",
        "ssh://git@example.com/a.git",
        "at 12:30 joe@example.com wrote",
    ];
    let hidden = [
        (
            "https://u:hunter2@a.example/b?c=1",
            "https://…@a.example/b?c=1",
        ),
        ("https://u:hunter/2@a.example", "https://…@a.example"),
        ("https://u:hunter?2@a.example", "https://…@a.example"),
        ("https://u:hunt@er2@a.example", "https://…@a.example"),
        (
            "https://web.example/https://u:hunter2@a.example and ftp://v:hunter2@b.example",
            "https://web.example/https://…@a.example and ftp://…@b.example",
        ),
    ];
    let demo = taxi();
    let written = same.into_iter().chain(hidden.map(|(written, _)| written));
    let rows = written.map(|address| format!("{address}\n"));
    demo.write(
        "data/links.csv",
        &format!("link\n{}", rows.collect::<String>()),
    );
    add(&demo, "\n[nodes.links]\ndata = \"data/links.csv\"\n");
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    let shown = client.done("read_rows", json!({"step": "links"}));
    let expected = same.into_iter().chain(hidden.map(|(_, shown)| shown));
    let expected: Vec<Value> = expected.map(|address| json!([address])).collect();
    assert_eq!(shown["rows"], json!(expected));
    client.leave();
}
