//! Grades that come from the last run, for steps whose code does not tell. Each
//! rule for when such a grade stops being true has a test.

use std::path::Path;

mod common;

use common::{Demo, Ended, approve, cakrawala, serve};

fn learned(demo: &Demo, arguments: &[&str]) -> String {
    let ended = cakrawala(demo, arguments, "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    ended.output
}

fn preflight(demo: &Demo) -> String {
    learned(demo, &["preflight", "--all"])
}

fn run(demo: &Demo) -> Ended {
    let ended = cakrawala(demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    ended
}

/// The line of the table for a step, and what is said about it below.
fn about(text: &str, step: &str) -> (String, String) {
    let line = |line: &&str| {
        let words = line.trim_start_matches(['▲', ' ']);
        words.starts_with(&format!("{step} "))
    };
    let found = text.lines().find(line);
    let found = found.unwrap_or_else(|| panic!("no {step}: {text}"));
    let words: Vec<&str> = found
        .trim_start_matches(['▲', ' '])
        .split_whitespace()
        .collect();
    let why = text
        .lines()
        .filter(|line| line.trim().starts_with('?') && line.contains(step));
    // The second word says what runs it.
    (words[2..].join(" "), why.collect())
}

/// True of a website, and of a computer that is busy with something else.
const NOTHING: &str =
    "Most of the time in its last run it did nothing, and its work does not show that.";

/// The same without what a busy computer adds: a step that had to share the
/// processor with others also counts as one that waited.
fn calm(text: &str, step: &str) -> (String, String) {
    let (line, why) = about(text, step);
    match why.contains(NOTHING) {
        true => (line.replacen("at least ", "", 1), String::new()),
        false => (line, why),
    }
}

/// A program works for a time that depends on the word in the file `seconds`,
/// then waits.
const WORK: &str = "
import sys, time
work, wait = map(float, sys.argv[1].split(','))
end = time.process_time() + work
while time.process_time() < end: pass
time.sleep(wait)
print('a')
print(1)
";

/// The step `x` works for so long on a table with so many rows.
fn demo(work: &str, rows: usize) -> Demo {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\ninputs = [\"t\"]\ngives = \"csv\"\n",
        &[("work.py", WORK)],
    );
    set_work(&demo, work);
    set_rows(&demo, rows);
    demo
}

fn set_work(demo: &Demo, work: &str) {
    let toml = format!(
        "[project]\nname = \"demo\"\nformat = 1\n[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\n\
         run = [\"python3\", \"work.py\", \"{work}\", \"{{t}}\"]\ninputs = [\"t\"]\ngives = \"csv\"\n"
    );
    demo.write("cakrawala.toml", &toml);
}

fn set_rows(demo: &Demo, rows: usize) {
    let lines: String = (0..rows).map(|row| format!("{:07}\n", row)).collect();
    demo.write("t.csv", &format!("a\n{lines}"));
}

const NOT_KNOWN: &str = "not known - - - - - - [unknown]";

#[test]
fn a_program_gets_a_grade_from_its_first_run() {
    // More than a second on any computer that needs less than that for 1 GB.
    let demo = demo("3,0", 1000);
    assert_eq!(calm(&preflight(&demo), "x").0, NOT_KNOWN);
    run(&demo);
    let text = preflight(&demo);
    let (line, why) = calm(&text, "x");
    assert!(line.starts_with("medium 1,000 1 "), "{text}");
    assert!(line.ends_with("learned - [unknown] learned"), "{text}");
    assert_eq!(why, "", "{text}");
    assert!(
        text.to_lowercase().contains("medium [growth unknown]\n"),
        "{text}"
    );
    // The usual screen too.
    let text = learned(&demo, &["preflight"]);
    let line = text.lines().find(|line| line.ends_with(" learned"));
    let line = line.unwrap_or_else(|| panic!("{text}"));
    assert!(line.starts_with("  x  "), "{text}");
    let why = "\n  learned: measured when it last ran on this computer.\n";
    assert!(text.contains(why), "{text}");
}

#[test]
fn changed_code_makes_it_unknown_again_and_says_what_it_was() {
    let demo = demo("3,0", 1000);
    run(&demo);
    set_work(&demo, "0,0");
    let text = preflight(&demo);
    let (line, why) = calm(&text, "x");
    assert_eq!(line, NOT_KNOWN, "{text}");
    assert!(
        why.contains("Its code changed since its last run, when it was medium."),
        "{text}"
    );
    // The usual screen says it too, and knows nothing else.
    let text = learned(&demo, &["preflight"]);
    assert!(text.contains("\n  Not known yet\n"), "{text}");
    let all = learned(&demo, &["preflight", "--all"]);
    assert!(all.contains("\n  work       not known  1 step\n"), "{all}");
    let why = "  ? x  Its code changed since its last run, when it was medium.\n";
    assert!(text.contains(why), "{text}");
    // The file that it runs counts as code too.
    set_work(&demo, "3,0");
    assert!(calm(&preflight(&demo), "x").0.starts_with("medium"));
    demo.write("work.py", &format!("{WORK}#\n"));
    assert_eq!(calm(&preflight(&demo), "x").0, NOT_KNOWN);
}

#[test]
fn it_says_what_changed() {
    let demo = demo("0,0", 10);
    let with = |settings: &str, name: &str| {
        let toml = format!(
            "[project]\nname = \"demo\"\nformat = 1\n[nodes.t]\ndata = \"t.csv\"\n[nodes.x]\n\
             run = [\"python3\", \"{name}\", \"0,0\", \"{{t}}\", \"{{speed}}\"]\ninputs = [\"t\"]\n\
             gives = \"csv\"\nsettings = {{ {settings} }}\n"
        );
        demo.write("cakrawala.toml", &toml);
    };
    demo.write("other.py", WORK);
    with("speed = 1", "work.py");
    run(&demo);
    let why = |expected: &str| {
        let text = preflight(&demo);
        let start = format!("{expected} changed since its last run");
        assert!(about(&text, "x").1.contains(&start), "{text}");
    };
    with("speed = 2", "work.py");
    why("Its settings");
    with("speed = 1", "other.py");
    why("Its code");
    with("speed = 2", "other.py");
    why("Its code, settings or packages");
}

/// The number in the column `work`, in MB, and whether it says `~`.
fn weight(line: &str) -> (f64, bool) {
    let words: Vec<&str> = line.split_whitespace().collect();
    let place = words
        .iter()
        .position(|word| *word == "learned")
        .expect("learned");
    let number = words[place - 2];
    let unit = match words[place - 1] {
        "GB" => 1000.0,
        "MB" => 1.0,
        "kB" => 0.001,
        other => panic!("{other}: {line}"),
    };
    let value: f64 = number.trim_start_matches('~').parse().expect(line);
    (value * unit, number.starts_with('~'))
}

#[test]
fn work_is_scaled_along_with_data_up_to_3_times() {
    let demo = demo("2,0", 10_000);
    run(&demo);
    let (before, is_about) = weight(&calm(&preflight(&demo), "x").0);
    assert!(!is_about);
    for (rows, times) in [(30_000, 3.0), (5_000, 0.5), (100, 1.0 / 3.0)] {
        set_rows(&demo, rows);
        let text = preflight(&demo);
        let (line, why) = calm(&text, "x");
        let (now, is_about) = weight(&line);
        assert!(is_about, "{text}");
        assert!(
            // The screen shows two digits.
            (now / before / times - 1.0).abs() < 0.1,
            "{rows}: {before} {text}"
        );
        assert_eq!(why, "", "{text}");
        assert!(!line.contains("at least"), "{text}");
    }
    // Back to what it was, also if the file is a new one.
    set_rows(&demo, 10_000);
    assert_eq!(weight(&calm(&preflight(&demo), "x").0), (before, false));
}

#[test]
fn with_much_more_data_it_is_at_least_that() {
    let demo = demo("2,0", 1000);
    run(&demo);
    set_rows(&demo, 3_100);
    let text = preflight(&demo);
    let (line, why) = about(&text, "x");
    assert!(line.starts_with("at least medium"), "{text}");
    assert!(why.contains("more than 3 times"), "{text}");
    assert!(
        text.contains("\n  At least medium [growth unknown]\n"),
        "{text}"
    );
}

#[test]
fn what_mostly_waited_is_at_least_that() {
    let demo = demo("0.01,2.5", 10);
    run(&demo);
    let text = preflight(&demo);
    let (line, why) = about(&text, "x");
    assert!(line.starts_with("at least light"), "{text}");
    assert!(why.contains(NOTHING), "{text}");
}

#[test]
fn a_step_that_went_over_its_limit_is_at_least_that() {
    let demo = demo("60,0", 10);
    // Limits are not a part of the code.
    let limits = |text: &str| {
        let toml = std::fs::read_to_string(demo.folder.path().join("cakrawala.toml"));
        let toml = toml.expect("read");
        let toml = toml.lines().filter(|line| !line.starts_with("limits"));
        demo.write(
            "cakrawala.toml",
            &format!(
                "{}\n{text}\n[nodes.q]\ncode = \"q.sql\"\n",
                toml.collect::<Vec<_>>().join("\n")
            ),
        );
    };
    demo.write("q.sql", "SELECT 1 AS a");
    limits("limits = { time = \"4 s\" }");
    assert_eq!(cakrawala(&demo, &["run"], "", true).code, Some(1));
    let text = preflight(&demo);
    let (line, why) = about(&text, "x");
    assert!(line.starts_with("at least "), "{text}");
    assert!(why.contains("limit"), "{text}");
}

/// It may have ended at the start or at the end, so it says nothing.
#[test]
fn a_run_that_failed_gives_no_grade() {
    let demo = demo("1,0", 10);
    demo.write("q.sql", "SELECT 1 AS a");
    demo.write("work.py", &format!("{WORK}sys.exit(3)\n"));
    let toml = std::fs::read_to_string(demo.folder.path().join("cakrawala.toml")).expect("read");
    demo.write(
        "cakrawala.toml",
        &format!("{toml}[nodes.q]\ncode = \"q.sql\"\n"),
    );
    assert_eq!(cakrawala(&demo, &["run"], "", true).code, Some(1));
    assert_eq!(about(&preflight(&demo), "x").0, NOT_KNOWN);
}

/// As with a project that was downloaded together with its `.cakrawala`.
#[test]
fn a_ledger_from_elsewhere_does_not_count() {
    let mut demo = demo("0,0", 10);
    run(&demo);
    assert!(calm(&preflight(&demo), "x").0.starts_with("light"));
    let elsewhere = std::mem::replace(&mut demo.home, tempfile::tempdir().expect("folder"));
    assert_eq!(calm(&preflight(&demo), "x").0, NOT_KNOWN);
    // On the computer where it was measured, it still counts.
    demo.home = elsewhere;
    assert!(calm(&preflight(&demo), "x").0.starts_with("light"));
}

/// Only what is new is a guess.
#[test]
fn each_file_of_a_folder_counts_by_itself() {
    let demo = Demo::new(
        "[nodes.many]\ndata = \"many\"\n[nodes.x]\nrun = [\"python3\", \"each.py\", \"{many}\"]\n\
         inputs = [\"many\"]\nfor_each = \"many\"\ngives = \"txt\"\n",
        &[
            (
                "each.py",
                "import sys, time\nend = time.process_time() + len(open(sys.argv[1]).read()) / 100\n\
                 while time.process_time() < end: pass\n",
            ),
            ("many/a", &"x".repeat(100)),
            ("many/b", &"y".repeat(50)),
        ],
    );
    run(&demo);
    let (before, is_about) = weight(&about(&preflight(&demo), "x").0);
    assert!(!is_about);
    demo.write("many/c", &"z".repeat(150));
    let (more, is_about) = weight(&about(&preflight(&demo), "x").0);
    assert!(
        is_about && (more / before - 2.0).abs() < 0.2,
        "{before} {more}"
    );
    std::fs::remove_file(demo.folder.path().join("many/a")).expect("delete");
    std::fs::remove_file(demo.folder.path().join("many/c")).expect("delete");
    let (less, is_about) = weight(&about(&preflight(&demo), "x").0);
    assert!(!is_about && less < before * 0.5, "{before} {less}");
    // One file that is larger than any before.
    demo.write("many/d", &"z".repeat(500));
    let text = preflight(&demo);
    assert!(about(&text, "x").0.starts_with("at least"), "{text}");
}

/// Nobody knows how large the result of the first step will be this time.
#[test]
fn an_input_that_is_not_there_yet_leaves_it_open() {
    let demo = Demo::new(
        "[nodes.first]\nrun = [\"python3\", \"work.py\", \"0,0\"]\ngives = \"csv\"\n\
         [nodes.x]\nrun = [\"python3\", \"work.py\", \"0,0\", \"{first}\"]\ninputs = [\"first\"]\ngives = \"csv\"\n",
        &[("work.py", WORK)],
    );
    run(&demo);
    assert!(calm(&preflight(&demo), "x").0.starts_with("light"));
    let toml = demo.folder.path().join("cakrawala.toml");
    let text = std::fs::read_to_string(&toml).expect("read");
    let text = text.replacen("0,0", "0.0,0", 1);
    std::fs::write(&toml, text).expect("write");
    let text = preflight(&demo);
    assert_eq!(calm(&text, "first").0, NOT_KNOWN, "{text}");
    let (line, why) = calm(&text, "x");
    assert!(line.starts_with("at least light"), "{text}");
    assert!(why.contains("not known yet"), "{text}");
    // Nothing was counted, and nothing was scaled.
    assert!(
        line.starts_with("at least light - - ") && !line.contains('~'),
        "{text}"
    );
}

/// Nothing changed since the run, so nothing is open and nothing is a guess.
#[track_caller]
fn as_before(demo: &Demo, step: &str) {
    let text = preflight(demo);
    let (line, why) = calm(&text, step);
    assert!(line.starts_with("light ") && why.is_empty(), "{text}");
    assert!(!weight(&line).1, "{text}");
}

/// `x` gets the table of the step that ran, and the other one still has an old
/// result.
#[test]
fn only_the_source_that_ran_counts() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.ask]\ncode = \"ask.sql\"\ninputs = [\"t\"]\ngives = \"choice\"\n\
         [nodes.low]\ncode = \"some.sql\"\nafter = [\"ask.yes\"]\n\
         [nodes.fine]\ncode = \"many.sql\"\nafter = [\"ask.no\"]\n\
         [nodes.x]\nrun = [\"python3\", \"work.py\", \"0,0\", \"{from}\"]\n\
         inputs = { from = [\"low\", \"fine\"] }\ngives = \"csv\"\n",
        &[
            ("work.py", WORK),
            ("ask.sql", "SELECT min(a) < 10 AS yes FROM t"),
            ("some.sql", "SELECT i AS a FROM range(10) _(i)"),
            ("many.sql", "SELECT i AS a FROM range(5000) _(i)"),
        ],
    );
    demo.write("t.csv", "a\n1\n");
    run(&demo);
    // The other one never ran.
    as_before(&demo, "x");
    demo.write("t.csv", "a\n50\n");
    run(&demo);
    as_before(&demo, "x");
    // Back to the first one, which was not the last to run.
    demo.write("t.csv", "a\n1\n");
    let text = preflight(&demo);
    let (line, why) = calm(&text, "x");
    assert!(line.starts_with("light 10 1 ") && why.is_empty(), "{text}");
    assert!(weight(&line).1, "{text}");
}

#[test]
fn only_the_folder_that_was_made_counts() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.ask]\ncode = \"ask.sql\"\ninputs = [\"t\"]\ngives = \"choice\"\n\
         [nodes.low]\nrun = [\"python3\", \"make.py\", \"{output}\"]\ngives = \"folder\"\n\
         after = [\"ask.yes\"]\n\
         [nodes.fine]\nrun = [\"python3\", \"make.py\", \"{output}\"]\ngives = \"folder\"\n\
         after = [\"ask.no\"]\n\
         [nodes.x]\nrun = [\"python3\", \"each.py\", \"{from}\"]\n\
         inputs = { from = [\"low\", \"fine\"] }\nfor_each = \"from\"\ngives = \"txt\"\n",
        &[
            (
                "make.py",
                "import os, sys\nos.makedirs(sys.argv[1], exist_ok=True)\n\
                 for i in 'ab': open(sys.argv[1] + '/' + i, 'w').write(i)\n",
            ),
            (
                "each.py",
                "import time\nwhile time.process_time() < 0.1: pass\n",
            ),
            ("ask.sql", "SELECT min(a) < 10 AS yes FROM t"),
        ],
    );
    demo.write("t.csv", "a\n1\n");
    run(&demo);
    as_before(&demo, "x");
    let measured = weight(&calm(&preflight(&demo), "x").0).0;
    // Two files of 0.1 s each, on a computer that needs `per_gb` for 1 GB.
    let speed = std::fs::read_to_string(demo.home.path().join("speed")).expect("speed");
    let nanos = speed.split_whitespace().nth(1).expect("number");
    let per_gb: f64 = nanos.parse::<f64>().expect("number") / 1e9;
    let expected = 0.2 / per_gb * 1000.0;
    assert!(
        (0.9..1.6).contains(&(measured / expected)),
        "{measured} {expected}"
    );
}

/// Nobody knows how large a file on the web is.
#[test]
fn a_new_small_file_next_to_one_from_the_web_is_not_much_more() {
    let (address, _) = serve(|_| "ETag: \"1\"\r\n".to_owned());
    let demo = Demo::new(
        &format!(
            "[nodes.many]\ndata = \"many\"\n[nodes.w]\ndata = \"{address}\"\n\
             [nodes.x]\ncode = \"x.py\"\ninputs = [\"many\", \"w\"]\nfor_each = \"many\"\n\
             gives = \"value\"\n"
        ),
        &[
            // Enough work that the clock of Windows sees it.
            (
                "x.py",
                "import time\n\
                 def run(many, w):\n\
                 \x20   end = time.process_time() + 0.2\n\
                 \x20   while time.process_time() < end: pass\n\
                 \x20   return 1\n",
            ),
            ("many/a", "a"),
            ("many/b", "b"),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    run(&demo);
    as_before(&demo, "x");
    demo.write("many/c", "c");
    let text = preflight(&demo);
    let (line, why) = calm(&text, "x");
    assert_eq!(why, "", "{text}");
    assert!(weight(&line).1, "{text}");
}

/// The rows of a large CSV file are not counted, because that takes too long.
#[test]
fn a_large_table_next_to_another_file_is_compared_by_its_size() {
    let demo = Demo::new(
        "[nodes.t]\ncode = \"t.sql\"\n[nodes.s]\ndata = \"s.txt\"\n\
         [nodes.x]\nrun = [\"python3\", \"work.py\", \"0,0\", \"{t}\", \"{s}\"]\n\
         inputs = [\"t\", \"s\"]\ngives = \"csv\"\n",
        &[
            ("work.py", WORK),
            ("t.sql", "SELECT i AS a FROM range(1500000) _(i)"),
            ("s.txt", "settings"),
        ],
    );
    run(&demo);
    demo.write("s.txt", "other settings");
    let text = preflight(&demo);
    let (line, why) = calm(&text, "x");
    assert_eq!(why, "", "{text}");
    assert!(weight(&line).1, "{text}");
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create");
    for entry in std::fs::read_dir(from).expect("list") {
        let entry = entry.expect("entry");
        let to = to.join(entry.file_name());
        match entry.file_type().expect("type").is_dir() {
            true => copy(&entry.path(), &to),
            false => drop(std::fs::copy(entry.path(), to).expect("copy")),
        }
    }
}

#[test]
fn the_python_steps_of_the_cafe_get_a_grade() {
    let demo = Demo::new("", &[]);
    let cafe = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cafe");
    copy(&cafe, demo.folder.path());
    approve(&demo);
    let guessed = preflight(&demo);
    for step in ["forecast", "chart"] {
        let line = about(&guessed, step).0;
        assert!(line.starts_with("light "), "{guessed}");
        assert!(line.ends_with(" [O(n)] guess"), "{guessed}");
    }
    run(&demo);
    let text = preflight(&demo);
    // Without the start of Python, which takes a second or more.
    let forecast = calm(&text, "forecast").0;
    assert!(forecast.starts_with("light "), "{text}");
    // In the sandbox, the chart makes the list of fonts again each time. That is
    // work too, and close to where medium begins.
    let chart = calm(&text, "chart").0;
    let is_known = ["light ", "medium "];
    let is_known = is_known.iter().any(|it| chart.starts_with(it));
    assert!(is_known, "{text}");
    for line in [forecast, chart] {
        assert!(line.ends_with(" [O(n)] learned"), "{text}");
    }
    // Only the step that changed is a guess again.
    let code = std::fs::read_to_string(demo.folder.path().join("nodes/forecast.py"));
    let code = format!("{}\n# changed\n", code.expect("read"));
    demo.write("nodes/forecast.py", &code);
    let text = preflight(&demo);
    assert!(about(&text, "forecast").0.ends_with(" guess"), "{text}");
    assert!(about(&text, "chart").0.ends_with(" learned"), "{text}");
    // Or not known, if its code does not tell.
    let code = code.replace("import polars", "import strange as polars");
    demo.write("nodes/forecast.py", &code);
    let text = preflight(&demo);
    let (line, why) = about(&text, "forecast");
    assert!(line.starts_with("not known "), "{text}");
    assert!(why.contains("when it was light"), "{text}");
}
