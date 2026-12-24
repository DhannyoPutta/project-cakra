//! What a review of the server for agents found: files of the user that got out, work that
//! the wallet did not stop, and answers that were not true.

mod common;

use common::agent::{Client, FAST, NEWEST, taxi, text, wallet};
use common::{Demo, FREE, approve, read, script};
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
