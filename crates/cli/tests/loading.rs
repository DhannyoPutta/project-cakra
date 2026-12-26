//! What starting Python and loading packages costs an agent, and that it stays out of the
//! grade. The steps say themselves how long they work, and the speed of the computer is
//! set, so nothing here depends on how fast it is.

use std::fs;
use std::path::Path;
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

/// Runs the branch to its end, which can take longer than one call may wait.
fn run(client: &mut Client) -> Value {
    let mut answer = client.call("run", json!({"branch": "a", "wait": 45})).value;
    while ["running", "looking at the data"].contains(&answer["state"].as_str().unwrap_or("")) {
        let again = json!({"run": answer["run"], "wait": 45});
        answer = client.call("get_run", again).value;
    }
    answer
}

fn run_well(client: &mut Client) -> Value {
    let answer = run(client);
    assert_eq!(answer["state"], "done", "{answer}");
    answer
}

fn weighed(client: &mut Client) -> Value {
    client.done("preflight", json!({"branch": "a"}))
}

fn used(demo: &Demo) -> f64 {
    wallet(demo).state().expect("a wallet").data_used as f64
}

/// Python started slowly on a busy computer can look as if it waited, which gives `at least
/// light`.
fn is_light(grade: &Value) -> bool {
    text(grade).trim_start_matches("at least ") == "light"
}

/// The most that rounding for an answer changes: 0.05 of 1 to 10, and less of anything else.
const ROUNDED: f64 = 0.051;
/// What has to be there for a program besides its price: what one processor does in 250 ms.
const ROOM: f64 = 0.25 * GB;

/// Whether an answer can say this for so many bytes.
fn is_about(shown: f64, bytes: f64) -> bool {
    (shown / bytes - 1.0).abs() <= ROUNDED
}

/// Whether an answer can name this price for the next run of a step that used so much in its
/// first. The first run also pays for the time that writing out its table really took, and
/// the price has only an estimate of that. `second` is a second of work, in bytes.
fn is_next_price(shown: f64, used: f64, second: f64) -> bool {
    (shown * (1.0 - ROUNDED)..shown * (1.0 + ROUNDED) + 0.5 * second).contains(&used)
}

/// The bytes in a text such as `1.2 GB of it`, as rounded there.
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
        let run = run_well(&mut client);
        let used = used(&demo);
        println!("{used} for {code}");
        let expected = seconds * GB;
        assert!(
            (expected..expected + STARTING).contains(&used),
            "{used}: {code}"
        );
        assert!(is_about(bytes(&run["price"]), used), "{run}");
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
        let run = run(&mut client);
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
    // Nobody knows it yet, and its code says nothing about loading.
    let not_known = &weighed(&mut client)["not_known"];
    mentions(not_known, "a guess from its Python code");
    run_well(&mut client);
    let first = used(&demo);
    demo.write("t.csv", "a\n2\n");

    let weighed = weighed(&mut client);
    let price = bytes(&weighed["price"]);
    assert!(is_next_price(price, first, GB), "{first}: {weighed}");
    assert!(is_light(&weighed["grade"]["branch"]), "{weighed}");
    let light = bytes(&weighed["go_through"]["branch"]);
    assert!(light < 0.9 * GB, "{weighed}");
    // Both numbers are there, and what is between them has a name.
    let loading = bytes(&weighed["loading"]);
    assert!(loading >= 2.0 * GB * (1.0 - ROUNDED), "{weighed}");
    assert!(is_about(price, loading + light), "{weighed}");
    let looked = client.done("look", json!({"branch": "a"}));
    assert!(is_light(&step(&looked, "x")["grade"]), "{looked}");
    assert_eq!(bytes(&step(&looked, "x")["loading"]), loading, "{looked}");

    // It costs its price, or what it takes this time if that is more.
    run_well(&mut client);
    let second = used(&demo) - first;
    assert!(
        (price * (1.0 - ROUNDED)..first + STARTING).contains(&second),
        "{second} after {first} for {price}"
    );
    client.leave();
}

#[test]
fn a_wallet_that_is_too_small_for_loading_says_what_helps() {
    let demo = demo(READS_T, LOADS, &[("t.csv", "a\n1\n")]);
    let mut client = agent(&demo, PLENTY);
    run_well(&mut client);
    let before = used(&demo);
    demo.write("t.csv", "a\n2\n");
    // More than its weight, and less than loading.
    fill(&demo, before as u64 + 1_500_000_000, HOUR);
    let weighed = weighed(&mut client);
    assert_eq!(weighed["fits"], false, "{weighed}");
    let refused = run(&mut client);
    assert_eq!(refused["refused"], "over the wallet");
    assert!(
        is_next_price(bytes(&refused["needs"]) - ROOM, before, GB),
        "{refused} after {before}"
    );
    let room = text(&weighed["needs_room"]);
    let (room, why) = room.split_once(": ").expect("a size and why");
    assert_eq!(bytes(&json!(room)), bytes(&refused["needs"]), "{weighed}");
    assert!(why.contains("has to be left when it starts"), "{why}");
    for answer in [&weighed, &refused] {
        mentions(&answer["loading"], "to start Python and load any packages");
        mentions(&answer["do"], "load fewer packages in x if it loads any");
        mentions(&answer["do"], "query");
        mentions(&answer["do"], "nly the user can fill the wallet");
    }
    assert_eq!(used(&demo), before);
    client.leave();
}

/// The step with the grade and the step with the price can be two.
#[test]
fn the_heaviest_step_is_that_of_the_grade_and_the_price_names_the_dearest() {
    let y = "[nodes.y]\ncode = \"y.py\"\ninputs = [\"t\"]\ngives = \"value\"\n";
    let works = "def run(t: Path):\n    work(1)\n    return 1\n";
    let demo = demo(
        &format!("{READS_T}{y}"),
        "work(3)\ndef run(t: Path): return 1\n",
        &[("t.csv", "a\n1\n"), ("y.py", &format!("{HELPERS}{works}"))],
    );
    let mut client = agent(&demo, PLENTY);
    run_well(&mut client);
    let before = used(&demo);
    demo.write("t.csv", "a\n2\n");
    fill(&demo, before as u64 + 1_500_000_000, HOUR);
    let weighed = weighed(&mut client);
    let refused = run(&mut client);
    for (answer, price) in [(&weighed, "price"), (&refused, "needs")] {
        let heaviest = text(&answer["heaviest"]);
        let weight = heaviest.strip_prefix("y, ").expect("the step that works");
        let weight = bytes(&json!(weight));
        assert!((1.0 * GB..1.9 * GB).contains(&weight), "{answer}");
        mentions(&answer[price], " of it for x");
        mentions(&answer["do"], "load fewer packages in x");
    }
    client.leave();
}

const FILES: usize = 6;

/// Python starts again for each file, however small they are.
fn many() -> (&'static str, Vec<(String, String)>) {
    let node = "inputs = [\"many\"]\nfor_each = \"many\"\ngives = \"txt\"\n\
                [nodes.many]\ndata = \"many\"\n";
    let names = (0..FILES).map(|file| format!("many/{file}"));
    (node, names.map(|name| (name.clone(), name)).collect())
}

const EACH: &str = "work(0.5)\ndef run(many): return many.read_text()\n";

#[test]
fn each_file_pays_for_loading_and_only_if_it_runs() {
    let (node, files) = many();
    let files: Vec<_> = files
        .iter()
        .map(|(name, it)| (&name[..], &it[..]))
        .collect();
    for all_change in [true, false] {
        let demo = demo(node, EACH, &files);
        let mut client = agent(&demo, PLENTY);
        run_well(&mut client);
        let first = used(&demo);
        let all = FILES as f64;
        assert!(first >= 0.5 * all * GB, "{first}");
        // It says what loading was, also if there is nothing left to do.
        let looked = client.done("look", json!({"branch": "a"}));
        let looked = step(&looked, "x");
        assert_eq!(looked["state"], "up to date");
        assert!(
            bytes(&looked["loading"]) >= 0.5 * all * GB * (1.0 - ROUNDED),
            "{looked}"
        );
        mentions(
            &looked["loading"],
            "to start Python 6 times and load any packages",
        );
        let nothing = weighed(&mut client);
        assert_eq!(
            (&nothing["price"], nothing.get("loading")),
            (&json!("0 B"), None)
        );

        demo.write("many/new", "many/n");
        if all_change {
            for (name, _) in &files {
                demo.write(name, &name.to_uppercase());
            }
        }
        let weighed = weighed(&mut client);
        assert!(is_light(&weighed["grade"]["branch"]), "{weighed}");
        let price = bytes(&weighed["price"]);
        let runs = if all_change { all + 1.0 } else { 1.0 };
        let expected = first / all * runs;
        assert!(
            (price / expected - 1.0).abs() < 0.4,
            "{price}, not {expected}: {weighed}"
        );
        run_well(&mut client);
        let second = used(&demo) - first;
        assert!(second >= 0.5 * runs * GB, "{second}");
        client.leave();
    }
}

/// None of these files loads a package, so that advice would be of no use.
#[test]
fn a_step_that_starts_for_many_files_hears_what_helps_it() {
    let (node, files) = many();
    let files: Vec<_> = files
        .iter()
        .map(|(name, it)| (&name[..], &it[..]))
        .collect();
    let demo = demo(node, EACH, &files);
    let mut client = agent(&demo, PLENTY);
    run_well(&mut client);
    let before = used(&demo);
    for (name, _) in &files {
        demo.write(name, &name.to_uppercase());
    }
    fill(&demo, before as u64 + 1_500_000_000, HOUR);
    for answer in [weighed(&mut client), run(&mut client)] {
        mentions(&answer["loading"], "to start Python 6 times");
        mentions(
            &answer["do"],
            "start Python once for all files of x, without `for_each`",
        );
        assert!(!text(&answer["do"]).contains("packages"), "{answer}");
    }
    client.leave();
}

/// Only a price needs to know which files are done, and it does not need their results.
#[test]
fn weighing_does_not_look_at_the_result_of_each_file() {
    let (node, files) = many();
    let files: Vec<_> = files
        .iter()
        .map(|(name, it)| (&name[..], &it[..]))
        .collect();
    let demo = demo(node, EACH, &files);
    // A new branch notes all that the project has, so the project runs later.
    let mut client = agent(&demo, PLENTY);
    let ended = cakrawala(&demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    demo.write("many/new", "many/n");
    client.done("look", json!({"branch": "a"}));
    let weighed = weighed(&mut client);
    // The price of one file and not of seven, although it is the project that has the others.
    assert!(bytes(&weighed["loading"]) < 0.5 * 4.0 * GB, "{weighed}");
    // A branch keeps a note of every result of the project that it looked at.
    let branches = demo.folder.path().join(".cakrawala/branches");
    let notes = notes_in(&branches);
    assert!(notes < FILES, "{notes}");
    client.leave();
}

/// How many results a folder has notes of, in all folders below it.
fn notes_in(folder: &Path) -> usize {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    let entries = entries.map(|entry| entry.expect("entry").path());
    entries
        .map(|path| match path.is_dir() {
            true => notes_in(&path),
            false => usize::from(path.parent().is_some_and(|it| it.ends_with("keys"))),
        })
        .sum()
}

/// Reading takes a millisecond of work for each row, on any computer.
const READS: &str = "import polars as pl\nread = pl.read_parquet\n\
    def slowly(*path, **how):\n\
    \x20   table = read(*path, **how)\n\
    \x20   work(table.height / 1000)\n\
    \x20   return table\n\
    pl.read_parquet = slowly\n\
    def run(t: pl.DataFrame): return t.height\n";

fn rows(count: usize) -> String {
    format!("a\n{}", "1\n".repeat(count))
}

#[test]
fn reading_the_tables_grows_with_them_and_is_no_loading() {
    for (first_rows, then_rows) in [(2000, 5800), (5800, 2000)] {
        let demo = demo(READS_T, READS, &[("t.csv", &rows(first_rows))]);
        let mut client = agent(&demo, PLENTY);
        run_well(&mut client);
        let first = used(&demo);
        let looked = client.done("look", json!({"branch": "a"}));
        let reading = bytes(&step(&looked, "x")["reading"]);
        let loading = bytes(&step(&looked, "x")["loading"]);
        let expected = first_rows as f64 / 1000.0 * GB;
        assert!(reading >= expected * (1.0 - ROUNDED), "{looked}");
        assert!(
            is_next_price(loading + reading, first, GB),
            "{first}: {looked}"
        );
        assert!(is_light(&step(&looked, "x")["grade"]), "{looked}");

        demo.write("t.csv", &rows(then_rows));
        let weighed = weighed(&mut client);
        let more = then_rows as f64 / first_rows as f64;
        assert_eq!(bytes(&weighed["loading"]), loading, "{weighed}");
        let then_reading = bytes(&weighed["reading"]);
        assert!(
            (then_reading / (reading * more) - 1.0).abs() < 2.1 * ROUNDED,
            "{weighed}"
        );
        assert!(is_light(&weighed["grade"]["branch"]), "{weighed}");
        let price = bytes(&weighed["price"]);
        run_well(&mut client);
        let second = used(&demo) - first;
        assert!(
            (price * (1.0 - ROUNDED)..price + STARTING).contains(&second),
            "{second}: {weighed}"
        );
        client.leave();
    }
}

#[test]
fn a_step_that_mostly_reads_hears_what_helps_it() {
    let demo = demo(READS_T, READS, &[("t.csv", &rows(6000))]);
    let mut client = agent(&demo, PLENTY);
    run_well(&mut client);
    demo.write("t.csv", &rows(6001));
    fill(&demo, used(&demo) as u64 + 1_500_000_000, HOUR);
    for answer in [weighed(&mut client), run(&mut client)] {
        mentions(&answer["reading"], "to read tables into Python");
        mentions(&answer["do"], "give x fewer rows or columns");
    }
    client.leave();
}

/// With a package that is really there, also if only we import it, to read the table.
#[test]
fn an_honest_step_with_polars_is_light_and_pays_for_loading() {
    for code in [
        "import polars as pl\ndef run(t: pl.DataFrame): return t.head(7)\n",
        "def run(t): return t.head(7)\n",
    ] {
        let node = "inputs = [\"t\"]\n[nodes.t]\ndata = \"t.csv\"\n";
        let demo = demo(node, code, &[("t.csv", "a\n1\n")]);
        // Then loading is a lot, however fast this computer is.
        demo.set_speed(Duration::from_millis(100));
        let mut client = agent(&demo, PLENTY);
        run_well(&mut client);
        let first = used(&demo);
        demo.write("t.csv", "a\n2\n");
        let weighed = weighed(&mut client);
        let (price, loading) = (bytes(&weighed["price"]), bytes(&weighed["loading"]));
        let light = bytes(&weighed["go_through"]["branch"]);
        assert!(is_next_price(price, first, 10.0 * GB), "{first}: {weighed}");
        let reading = weighed.get("reading").map_or(0.0, bytes);
        // It is left out if it is little.
        let sum = loading + light + reading;
        assert!((price / sum - 1.0).abs() < 2.0 * ROUNDED, "{weighed}");
        assert!(loading > 0.5 * price && light < price, "{weighed}");
        run_well(&mut client);
        // What is taken for the price never comes back.
        let second = used(&demo) - first;
        assert!(second >= price * (1.0 - ROUNDED), "{second}: {weighed}");
        client.leave();
    }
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
