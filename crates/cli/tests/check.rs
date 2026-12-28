//! What `cakrawala check` prints.

use std::path::Path;
use std::process::Command;

mod common;

use common::{Demo, PROGRAM};

/// What goes to standard output and to standard error.
fn check(folder: &Path) -> (String, String) {
    let ended = Command::new(PROGRAM)
        .arg("check")
        .arg(folder)
        .output()
        .expect("start");
    assert!(ended.status.success(), "{ended:?}");
    let text = |bytes| String::from_utf8(bytes).expect("text");
    (text(ended.stdout), text(ended.stderr))
}

#[test]
fn a_step_says_where_it_runs() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/taxi");
    let (printed, warned) = check(&folder);
    assert_eq!(
        printed,
        "taxi: 4 nodes, longest chain 3\n\
         \n\
         \x20 trips       data    data/trips.csv\n\
         \x20 long_trips  sql     nodes/long_trips.sql  <- trips  (runs inside by_zone)\n\
         \x20 zones       data    data/zones.csv\n\
         \x20 by_zone     sql     nodes/by_zone.sql  <- long_trips, zones\n"
    );
    assert_eq!(warned, "");
}

#[test]
fn a_warning_does_not_fail_the_check() {
    let demo = Demo::new(
        "[nodes.sales]\ndata = \"sales.csv\"\n\
         [nodes.orders]\ncode = \"orders.sql\"\ninputs = [\"sales\"]\n\
         [nodes.forecast]\ncode = \"forecast.py\"\ninputs = [\"orders\"]\n",
        &[
            ("sales.csv", "a\n1\n"),
            ("orders.sql", "SELECT * FROM sales"),
            ("forecast.py", "def run(orders): return orders\n"),
            ("pyproject.toml", ""),
            ("uv.lock", ""),
        ],
    );
    let (printed, warned) = check(demo.folder.path());
    assert!(printed.starts_with("demo: 3 nodes"), "{printed}");
    assert_eq!(
        warned,
        "\norders.sql:1: warning: `SELECT *` gives every column to the Python step `forecast`;\n\
         name the ones it uses, and the rest is left out\n\
         \n\
         1 warning\n"
    );
}

/// A step `forecast` with that code, and an input `daily`.
fn forecast(code: &str) -> Demo {
    Demo::new(
        "[nodes.daily]\ndata = \"daily.csv\"\n\
         [nodes.forecast]\ncode = \"nodes/forecast.py\"\ninputs = [\"daily\"]\n",
        &[
            ("daily.csv", "a\n1\n"),
            ("nodes/forecast.py", code),
            ("pyproject.toml", ""),
            ("uv.lock", ""),
        ],
    )
}

/// The Python of the user can be newer than what Cakrawala can read.
#[test]
fn python_that_cannot_be_read_is_a_note_below_the_list() {
    let code =
        "import polars as pl\n\n\ndef run(daily: pl.DataFrame, days: int = 7)\n    return daily\n";
    let demo = forecast(code);
    let (printed, warned) = check(demo.folder.path());
    assert!(printed.starts_with("demo: 2 nodes"), "{printed}");
    assert_eq!(
        warned,
        "\n! forecast  This does not look like valid Python: expected `:`, found newline\n\
         \x20           nodes/forecast.py:4  def run(daily: pl.DataFrame, days: int = 7)\n"
    );
    demo.write("nodes/forecast.py", "def run(daily):\n    return daily\n");
    assert_eq!(check(demo.folder.path()).1, "");
}

#[test]
fn a_function_run_that_does_not_fit_is_a_note_too() {
    for (code, note) in [
        (
            "def run(dayly):\n    return dayly\n",
            "`run` takes `dayly`, which this step does not get. Did you mean `daily`?\n\
             \x20           nodes/forecast.py:1  def run(dayly):",
        ),
        (
            "def run(sales):\n    return sales\n",
            "`run` takes `sales`, which this step does not get.\n\
             \x20           nodes/forecast.py:1  def run(sales):",
        ),
        (
            "\ndef run():\n    return 1\n",
            "`run` does not take `daily`, which this step gives it.\n\
             \x20           nodes/forecast.py:2  def run():",
        ),
        (
            "def main(daily):\n    return daily\n",
            "It needs a function called `run`.\n            nodes/forecast.py",
        ),
    ] {
        let demo = forecast(code);
        let (_, warned) = check(demo.folder.path());
        assert_eq!(warned, format!("\n! forecast  {note}\n"));
    }
}

/// Whoever made the project wrote the line, and one letter of the reason.
#[test]
fn a_note_brings_nothing_harmful_to_the_terminal() {
    let demo = forecast("def run(daily):\n    return daily \u{202e} '\u{1b}[31m'\n");
    let (_, warned) = check(demo.folder.path());
    assert_eq!(
        warned,
        "\n! forecast  This does not look like valid Python: got unexpected token \\u{202e}\n\
         \x20           nodes/forecast.py:2  return daily \\u{202e} '\\u{1b}[31m'\n"
    );
}

/// A run does not look at them, so nobody would know before the board is open.
#[test]
fn mistakes_in_views_are_reported_with_their_line() {
    let demo = forecast("def run(daily):\n    return daily\n");
    demo.write("views/good.toml", "[[card]]\ntable = \"daily\"\n");
    assert_eq!(check(demo.folder.path()).1, "");
    demo.write(
        "views/week.toml",
        "title = \"Week\"\n\n[[card]]\ntable = \"forcast\"\n\n[[card]]\nrows = 0\n",
    );
    demo.write("views/twice.toml", "title = \"A\"\ntitle = \"B\"\n");
    let ended = common::cakrawala(&demo, &["check"], "", false);
    assert_eq!(ended.code, Some(1), "{}", ended.output);
    assert!(
        ended.output.starts_with("demo: 2 nodes"),
        "{}",
        ended.output
    );
    for part in [
        "views/twice.toml:2: ",
        "views/week.toml:4: there is no step `forcast`. Did you mean `forecast`?\n",
        "views/week.toml:7: `rows` must be a number from 1 to ",
        "\n\n3 problems\n",
    ] {
        assert!(ended.errors.contains(part), "{part}: {}", ended.errors);
    }
}
