//! What holds the runs of an agent besides the wallet: the limits of the user and of the
//! computer, which it cannot raise.

mod common;

use std::time::Duration;

use cakrawala_engine::ledger::Outcome;
use cakrawala_engine::wallet::Ended;
use common::agent::{Client, FAST, NEWEST, fill, mentions, step, taxi, wallet};
use common::{Demo, ENDLESS, FREE, approve, assert_no_process, read};
use serde_json::json;

/// Never ends, and reads what it says it reads.
const LONG: &str = "SELECT count(*) AS n FROM long_trips, range(10000000) a, range(100000) b \
                    WHERE hash(a, b, fare) = 1";

const MINUTES: Duration = Duration::from_secs(1800);

/// A client in the branch `a`, whose step `by_zone` never ends. The wallet has more than
/// that needs.
fn endless_branch(demo: &Demo) -> Client {
    fill(demo, 1 << 62, MINUTES);
    let mut client = Client::start(demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    write(&mut client, "nodes/by_zone.sql", LONG);
    client
}

fn write(client: &mut Client, path: &str, text: &str) {
    let file = json!({"branch": "a", "path": path, "text": text});
    client.done("write_file", file);
}

#[test]
fn a_step_of_an_agent_stops_at_the_limit_of_the_user() {
    let demo = taxi();
    demo.set("limits = { time = \"2 s\" }\n");
    let mut client = endless_branch(&demo);
    let run = client.refused("run", json!({"branch": "a", "wait": 30}));
    assert_eq!(run["state"], "failed", "{run}");
    let stopped = step(&run, "by_zone");
    assert_eq!(stopped["state"], "over a limit");
    assert_eq!(
        stopped["why"],
        "it ran longer than the user's limit of 2 s, so it was stopped"
    );
    mentions(&stopped["do"], "make by_zone lighter");
    mentions(&stopped["do"], "ask the user");
    mentions(&stopped["do"], "settings.toml");
    client.leave();
    assert_no_process(demo.folder.path());
    // The user reads why in the wallet.
    let runs = wallet(&demo).state().expect("a wallet").runs;
    let run = runs.iter().find(|run| run.branch == "a").expect("a run");
    assert_eq!(run.ended, Some(Ended::Run(Outcome::Failed)));
    assert_eq!(run.message, "by_zone went over your limit of 2 s");
}

/// Neither the time nor the data is spent on something that ends in the same way.
#[test]
fn it_does_not_go_over_the_same_limit_twice() {
    let demo = taxi();
    demo.set("limits = { time = \"2 s\" }\n");
    let mut client = endless_branch(&demo);
    let all = json!({"branch": "a", "wait": 30});
    client.refused("run", all.clone());
    let used = wallet(&demo).state().expect("a wallet").data_used;

    let weighed = client.done("preflight", json!({"branch": "a"}));
    let stays = &weighed["would_not_start"][0];
    assert_eq!(stays["step"], "by_zone", "{weighed}");
    let why = "it ran longer than the user's limit of 2 s the last time, and nothing changed since";
    assert_eq!(stays["why"], why);
    assert_eq!(weighed["fits"], false);
    assert_eq!(weighed["price"], "0 B");
    mentions(&stays["do"], "make by_zone lighter");
    mentions(&weighed["do"], "would_not_start");

    let again = client.refused("run", all.clone());
    assert_eq!(again["state"], "failed", "{again}");
    assert_eq!(again["price"], "0 B");
    let held = step(&again, "by_zone");
    assert_eq!(held["state"], "not run");
    assert_eq!(held["why"], why);
    mentions(&held["do"], "make by_zone lighter");
    let now = wallet(&demo).state().expect("a wallet");
    assert_eq!(now.data_used, used);
    let message = "by_zone would go over the same limit again, so it did not start";
    assert_eq!(now.runs[0].message, message);

    // Only the user can change that, and it counts at once.
    demo.set("limits = { time = \"4 s\" }\n");
    let more = client.refused("run", all);
    assert_eq!(step(&more, "by_zone")["state"], "over a limit", "{more}");
    client.leave();
}

/// What waits for such a step does not start either, and everything else runs and pays.
#[test]
fn the_other_steps_of_the_run_go_on() {
    let demo = taxi();
    demo.set("limits = { time = \"2 s\" }\n");
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    let steps = "\n[nodes.report]\ncode = \"report.sql\"\nafter = [\"by_zone\"]\n\
                 inputs = [\"trips\"]\n\
                 [nodes.other]\ncode = \"other.sql\"\ninputs = [\"trips\"]\n";
    demo.write("cakrawala.toml", &(manifest + steps));
    demo.write("report.sql", "SELECT max(fare) AS most FROM trips");
    demo.write("other.sql", "SELECT min(fare) AS least FROM trips");
    let mut client = endless_branch(&demo);
    let all = json!({"branch": "a", "wait": 30});
    client.refused("run", all.clone());
    write(
        &mut client,
        "other.sql",
        "SELECT sum(fare) AS all FROM trips",
    );

    let weighed = client.done("preflight", json!({"branch": "a"}));
    assert_eq!(weighed["would_run"], json!(["other"]), "{weighed}");
    assert_ne!(weighed["price"], "0 B");
    let run = client.refused("run", all);
    assert_eq!(run["price"], weighed["price"]);
    for (name, state) in [
        ("by_zone", "not run"),
        ("report", "skipped"),
        ("other", "done"),
    ] {
        assert_eq!(step(&run, name)["state"], state, "{run}");
    }
    client.leave();
    // The user still reads that the agent wanted all of them.
    let runs = wallet(&demo).state().expect("a wallet").runs;
    assert!(runs[0].steps.contains("by_zone"), "{runs:?}");
}

/// Without the file nobody knows how far a step may go, so nothing runs.
#[test]
fn a_mistake_in_the_settings_waits_for_the_user() {
    let demo = taxi();
    demo.write("nodes/by_zone.sql", FAST);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    demo.set("limits = { time = \"2\" }\n");
    let run = client.refused("run", json!({"branch": "a"}));
    assert_eq!(run["refused"], "needs the user", "{run}");
    mentions(&run["why"], "settings.toml:1: `time` must be");
    assert_eq!(run["do"], "ask the user to repair that file");
    let weighed = client.done("preflight", json!({"branch": "a"}));
    mentions(&weighed["needs_user"][0]["why"], "settings.toml:1:");
    client.done("look", json!({}));
    let runs = wallet(&demo).state().expect("a wallet").runs;
    assert!(runs.iter().all(|run| run.branch.is_empty()), "{runs:?}");

    demo.set("");
    assert_eq!(client.done("run", json!({"branch": "a"}))["state"], "done");
    client.leave();
}

/// The project file in the branch belongs to the agent, so it can only make them stricter.
#[test]
fn an_agent_cannot_raise_a_limit() {
    let demo = taxi();
    demo.set("limits = { time = \"2 s\" }\n");
    let mut client = endless_branch(&demo);
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    let own = |time: &str| {
        let limit = format!("[nodes.by_zone]\nlimits = {{ time = \"{time}\" }}\n");
        manifest.replace("[nodes.by_zone]\n", &limit)
    };
    let all = json!({"branch": "a", "wait": 30});
    write(&mut client, "cakrawala.toml", &own("10 h"));
    let run = client.refused("run", all.clone());
    mentions(&step(&run, "by_zone")["why"], "the user's limit of 2 s");
    let asked = json!({"branch": "a", "limits": {"time": "10 h"}});
    mentions(&client.refused("run", asked), "limits");
    let settings = json!({"branch": "a", "path": "../settings.toml", "text": ""});
    client.refused("write_file", settings);

    write(
        &mut client,
        "nodes/by_zone.sql",
        &format!("{LONG} AND 1 = 1"),
    );
    write(&mut client, "cakrawala.toml", &own("1 s"));
    let run = client.refused("run", all);
    let stopped = step(&run, "by_zone");
    mentions(&stopped["why"], "the limit in cakrawala.toml of 1 s");
    mentions(&stopped["do"], "change its `limits` in cakrawala.toml");
    client.leave();
}

/// There is no question about it, because the wallet is a yes to so much data.
#[test]
fn an_extreme_query_is_more_than_an_ordinary_wallet_has() {
    let demo = taxi();
    let mut client = endless_branch(&demo);
    fill(&demo, 20_000_000_000, MINUTES);
    let weighed = client.done("preflight", json!({"branch": "a"}));
    assert_eq!(weighed["grade"]["branch"], "extreme", "{weighed}");
    assert_eq!(weighed["fits"], false);
    let run = client.refused("run", json!({"branch": "a"}));
    assert_eq!(run["refused"], "over the wallet", "{run}");
    assert_eq!(wallet(&demo).state().expect("a wallet").data_used, 0);
    client.leave();
}

/// The first time nobody knows, so a program goes on as long as the wallet gives something.
/// Then its own past counts, and the wallet looks at bytes and not at the grade. This one is heavy: for an extreme
/// one, a computer has to work for longer than a test should.
#[test]
#[cfg(target_os = "linux")]
fn a_program_that_was_too_heavy_last_time_does_not_run_again() {
    let program = common::script(
        "i=0; while [ $i -lt 200000 ]; do i=$((i+1)); done; echo done > $1\n",
        "",
    );
    let demo = taxi();
    // As if this computer went through 1 GB in 10 ms. Then the program is heavy.
    demo.set_speed(Duration::from_millis(10));
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    let program_step = format!(
        "\n[nodes.work]\nrun = [{}, \"{{output}}\", \"{{by_zone}}\"]\ninputs = [\"by_zone\"]\ngives = \"txt\"\n",
        program.run
    );
    demo.write("cakrawala.toml", &(manifest + &program_step));
    demo.write(program.file.0, program.file.1);
    demo.write("nodes/by_zone.sql", FAST);
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    fill(&demo, u64::MAX >> 1, MINUTES);
    let work = json!({"branch": "a", "steps": ["work"], "wait": 40});
    let first = client.done("run", work.clone());
    assert_eq!(step(&first, "work")["state"], "done", "{first}");
    let used = wallet(&demo).state().expect("a wallet").data_used;
    assert!(used > 1_000_000_000, "{used}");
    // The user puts in more, but still less than it needs.
    fill(&demo, used + 1_000_000_000, MINUTES);
    write(
        &mut client,
        "nodes/by_zone.sql",
        &FAST.replace("sum", "max"),
    );
    let second = client.refused("run", work);
    assert_eq!(second["refused"], "over the wallet", "{second}");
    mentions(&second["heaviest"], "work");
    client.leave();
}

/// Its input was not there when the run was paid. The wallet ends it then, and nobody
/// says that the user has to agree to the grade.
#[test]
fn a_query_that_turns_out_to_be_extreme_ends_at_the_wallet() {
    let demo = taxi();
    let manifest = read(&demo.folder.path().join("cakrawala.toml"));
    let steps = format!(
        "\n[nodes.n]\nrun = [\"hostname\"]\ngives = \"csv\"\n{FREE}\
         [nodes.pairs]\ncode = \"pairs.sql\"\ninputs = [\"n\"]\n"
    );
    demo.write("cakrawala.toml", &(manifest + &steps));
    demo.write("pairs.sql", &ENDLESS.replace(" WHERE", ", n WHERE"));
    approve(&demo);
    let mut client = Client::start(&demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    let run = json!({"branch": "a", "steps": ["pairs"], "wait": 40});
    let run = client.refused("run", run);
    assert_eq!(run["state"], "stopped", "{run}");
    mentions(&run["why"], "too little data was left for pairs");
    client.leave();
}
