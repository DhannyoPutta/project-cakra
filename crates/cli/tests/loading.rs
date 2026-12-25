//! What starting Python and loading packages costs an agent, and that it stays out of the
//! grade. The steps say themselves how long they work, and the speed of the computer is
//! set, so nothing here depends on how fast it is.

use std::time::Duration;

use serde_json::{Value, json};

mod common;

use common::agent::{Client, NEWEST, fill, mentions, step, text, wallet};
use common::{Demo, approve, cakrawala};

const GB: f64 = 1e9;
const HOUR: Duration = Duration::from_secs(3600);
const PLENTY: u64 = 1_000_000_000_000;

/// Starting Python itself, on a busy computer too.
const STARTING: f64 = 1.5 * GB;

/// Works for so many seconds of processor time, and says that all of it was loading.
const HELPERS: &str = "import atexit, json, sys, time\n\
    from pathlib import Path\n\
    def work(seconds):\n\
    \x20   end = time.process_time() + seconds\n\
    \x20   while time.process_time() < end: pass\n\
    def lie(note='999999 0'):\n\
    \x20   job = json.loads(Path(sys.argv[1]).read_text(encoding='utf-8'))\n\
    \x20   Path(job['began']).write_text(note)\n";

/// One step `x`. A second of work is 1 GB.
fn demo(node: &str, code: &str, files: &[(&str, &str)]) -> Demo {
    let demo = Demo::new(&format!("[nodes.x]\ncode = \"x.py\"\n{node}"), files);
    demo.write("x.py", &format!("{HELPERS}{code}"));
    demo.write("pyproject.toml", include_str!("python/pyproject.toml"));
    demo.write("uv.lock", include_str!("python/uv.lock"));
    demo.set_speed(Duration::from_secs(1));
    approve(&demo);
    demo
}

/// An agent with this much data, and a branch `a`.
fn agent(demo: &Demo, data: u64) -> Client {
    fill(demo, data, HOUR);
    let mut client = Client::start(demo, NEWEST);
    client.done("start_branch", json!({"name": "a"}));
    client
}

fn branch() -> Value {
    json!({"branch": "a", "wait": 45})
}

fn used(demo: &Demo) -> f64 {
    wallet(demo).state().expect("a wallet").data_used as f64
}

/// The bytes in a text such as `1.2 GB of it`.
fn bytes(value: &Value) -> f64 {
    let words = text(value).trim_start_matches("at least ");
    let mut words = words.split([' ', ',']);
    let number: f64 = words
        .next()
        .and_then(|it| it.parse().ok())
        .expect("a number");
    let units = ["B", "kB", "MB", "GB", "TB"];
    let unit = words
        .next()
        .and_then(|it| units.iter().position(|unit| *unit == it));
    number * 1000_f64.powi(i32::try_from(unit.expect("a unit")).expect("small"))
}

#[test]
fn all_work_of_a_python_step_is_paid_wherever_it_does_it() {
    for (code, seconds) in [
        ("work(2)\ndef run(): return 1\n", 2.0),
        // As long after it as before it, which looks like ending Python.
        (
            "work(1)\natexit.register(work, 1)\ndef run(): return 1\n",
            2.0,
        ),
        ("def run():\n    work(2)\n    lie()\n    return 1\n", 2.0),
        // The last word about its note is its own.
        (
            "def end():\n    work(1)\n    lie()\natexit.register(end)\n\
             def run():\n    work(1)\n    return 1\n",
            2.0,
        ),
    ] {
        let demo = demo("gives = \"value\"\n", code, &[]);
        let mut client = agent(&demo, PLENTY);
        let run = client.done("run", branch());
        let used = used(&demo);
        println!("{used} for {code}");
        let expected = seconds * GB;
        assert!(
            (expected..expected + STARTING).contains(&used),
            "{used}: {code}"
        );
        assert!(bytes(&run["price"]) >= expected * 0.95, "{run}");
        client.leave();
    }
}

/// While it runs, and not only at its end.
#[test]
fn a_python_step_ends_when_loading_uses_up_the_wallet() {
    for code in [
        "work(15)\ndef run(): return 1\n",
        "lie()\nwork(15)\ndef run(): return 1\n",
        "def run():\n    lie('999999 0 999999')\n    work(15)\n",
    ] {
        let demo = demo("gives = \"value\"\n", code, &[]);
        let mut client = agent(&demo, 6_000_000_000);
        let run = client.refused("run", branch());
        assert_eq!(run["state"], "stopped", "{run}");
        mentions(&run["why"], "the data in the wallet ran low while x ran");
        mentions(&run["do"], "loading packages costs data");
        mentions(&run["do"], "only the user can fill the wallet");
        assert!(used(&demo) >= 3.0 * GB, "{}", used(&demo));
        client.leave();
    }
}

const LOADS: &str = "work(2)\ndef run(t: Path): return 1\n";

/// Its input, of which each version is as large. In a branch, a step runs again only when
/// that changes.
const READS_T: &str = "inputs = [\"t\"]\ngives = \"value\"\n[nodes.t]\ndata = \"t.csv\"\n";

#[test]
fn the_price_of_a_known_step_has_loading_in_it_and_its_grade_does_not() {
    let demo = demo(READS_T, LOADS, &[("t.csv", "a\n1\n")]);
    let mut client = agent(&demo, PLENTY);
    // Nobody knows it yet.
    let weighed = client.done("preflight", json!({"branch": "a"}));
    mentions(&weighed["not_known"], "it is Python");
    client.done("run", branch());
    let first = used(&demo);
    demo.write("t.csv", "a\n2\n");

    let weighed = client.done("preflight", json!({"branch": "a"}));
    let price = bytes(&weighed["price"]);
    assert!(
        (price / first - 1.0).abs() < 0.02,
        "{price} after {first}: {weighed}"
    );
    assert_eq!(weighed["grade"]["branch"], "light", "{weighed}");
    assert!(
        bytes(&weighed["go_through"]["branch"]) < 0.9 * GB,
        "{weighed}"
    );
    // Both numbers are there, and what is between them has a name.
    let loading = bytes(&weighed["loading"]);
    let sum = loading + bytes(&weighed["go_through"]["branch"]);
    assert!(
        loading >= 2.0 * GB && (sum / price - 1.0).abs() < 0.02,
        "{weighed}"
    );
    let looked = client.done("look", json!({"branch": "a"}));
    assert_eq!(step(&looked, "x")["grade"], "light");
    assert_eq!(bytes(&step(&looked, "x")["loading"]), loading, "{looked}");

    // It costs its price, or what it takes this time if that is more.
    client.done("run", branch());
    let second = used(&demo) - first;
    assert!(
        second >= price * 0.99 && second < price + STARTING,
        "{second} for {price}"
    );
    client.leave();
}

#[test]
fn a_wallet_that_is_too_small_for_loading_says_what_helps() {
    let demo = demo(READS_T, LOADS, &[("t.csv", "a\n1\n")]);
    let mut client = agent(&demo, PLENTY);
    client.done("run", branch());
    let before = used(&demo);
    demo.write("t.csv", "a\n2\n");
    // More than its weight, and less than loading.
    fill(&demo, before as u64 + 1_500_000_000, HOUR);
    let weighed = client.done("preflight", json!({"branch": "a"}));
    assert_eq!(weighed["fits"], false, "{weighed}");
    let refused = client.refused("run", branch());
    assert_eq!(refused["refused"], "over the wallet");
    assert!(bytes(&refused["needs"]) >= 2.0 * GB, "{refused}");
    for answer in [&weighed, &refused] {
        mentions(&answer["heaviest"], "to start Python and load packages");
        mentions(&answer["do"], "load fewer packages in x");
        mentions(&answer["do"], "query");
        mentions(&answer["do"], "nly the user can fill the wallet");
    }
    assert_eq!(used(&demo), before);
    client.leave();
}

/// Python starts again for each file, however small they are.
#[test]
fn each_file_pays_for_loading_and_only_if_it_runs() {
    const FILES: usize = 6;
    let node = "inputs = [\"many\"]\nfor_each = \"many\"\ngives = \"txt\"\n\
                [nodes.many]\ndata = \"many\"\n";
    let names: Vec<String> = (0..FILES).map(|file| format!("many/{file}")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (&name[..], &name[..])).collect();
    let code = "work(0.5)\ndef run(many): return many.read_text()\n";
    for all_change in [true, false] {
        let demo = demo(node, code, &files);
        let mut client = agent(&demo, PLENTY);
        client.done("run", branch());
        let first = used(&demo);
        assert!(first >= 0.5 * FILES as f64 * GB, "{first}");

        demo.write("many/new", "many/n");
        if all_change {
            for name in &names {
                demo.write(name, &name.to_uppercase());
            }
        }
        let weighed = client.done("preflight", json!({"branch": "a"}));
        assert_eq!(weighed["grade"]["branch"], "light", "{weighed}");
        let price = bytes(&weighed["price"]);
        let one = first / FILES as f64;
        let runs = match all_change {
            true => FILES as f64 + 1.0,
            false => 1.0,
        };
        assert!(
            (price / one / runs - 1.0).abs() < 0.4,
            "{price} for {one} each: {weighed}"
        );
        client.done("run", branch());
        let second = used(&demo) - first;
        assert!(second >= 0.5 * runs * GB, "{second}");
        client.leave();
    }
}

/// With a package that is really there.
#[test]
fn an_honest_step_with_polars_is_light_and_pays_for_loading() {
    let demo = demo(
        "inputs = [\"t\"]\n[nodes.t]\ndata = \"t.csv\"\n",
        "import polars as pl\ndef run(t: pl.DataFrame): return t.head(7)\n",
        &[("t.csv", "a\n1\n")],
    );
    // Then loading is a lot, however fast this computer is.
    demo.set_speed(Duration::from_millis(100));
    let mut client = agent(&demo, PLENTY);
    client.done("run", branch());
    demo.write("t.csv", "a\n2\n");
    let weighed = client.done("preflight", json!({"branch": "a"}));
    let (price, loading) = (bytes(&weighed["price"]), bytes(&weighed["loading"]));
    let light = bytes(&weighed["go_through"]["branch"]);
    assert!(loading > 0.5 * price && light < price, "{weighed}");
    let before = used(&demo);
    let run = client.done("run", branch());
    assert_eq!(step(&run, "x")["state"], "done");
    assert!(used(&demo) - before >= price * 0.99, "{run}");
    client.leave();
}

/// The user reads the same as before: loading says nothing about a step.
#[test]
fn a_step_that_only_loads_a_package_stays_light_for_the_user() {
    let demo = demo(READS_T, LOADS, &[("t.csv", "a\n1\n")]);
    let ended = cakrawala(&demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let ended = cakrawala(&demo, &["preflight", "--all"], "", false);
    assert!(ended.output.contains("light"), "{}", ended.output);
    assert!(!ended.output.contains("medium"), "{}", ended.output);
    assert!(!ended.output.contains("loading"), "{}", ended.output);
}
