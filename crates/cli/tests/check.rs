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

/// Sales as data, and `daily`, which adds them up.
fn cafe() -> Demo {
    Demo::new(
        "[nodes.sales]\ndata = \"sales.csv\"\n\
         [nodes.daily]\ncode = \"daily.sql\"\ninputs = [\"sales\"]\n",
        &[
            (
                "sales.csv",
                "date,cups,note\n2026-12-01,3,\n2026-12-02,4,\n",
            ),
            (
                "daily.sql",
                "SELECT date, sum(cups) AS cups FROM sales GROUP BY date",
            ),
        ],
    )
}

fn look(demo: &Demo) -> common::Ended {
    common::cakrawala(demo, &["check"], "", false)
}

/// An AI made such a card, and only somebody who opened the board could see it.
#[test]
fn a_card_that_cannot_be_drawn_is_named_with_the_reason_of_the_board() {
    let demo = cafe();
    demo.write(
        "views/week.toml",
        "[[card]]\nshow = { part = \"histogram\", from = \"sales\", of = \"cups\" }\n\n\
         [[card]]\ntitle = \"Notes\"\n\
         show = { part = \"heatmap\", from = \"sales\", across = \"date\", by = \"note\" }\n\n\
         [[card]]\nshow = { part = \"histogram\", from = \"sales\", of = \"cupps\" }\n",
    );
    let ended = look(&demo);
    assert_eq!(ended.code, Some(1), "{}", ended.errors);
    assert_eq!(
        ended.errors,
        "\nviews/week.toml:6: There is nothing to draw yet, because no row has a value in every column that is needed.\n\
         views/week.toml:9: `sales` has no column `cupps`. Did you mean `cups`?\n\
         \n2 problems\n"
    );
}

const OF_CUPPS: &str =
    "[[card]]\nshow = { part = \"histogram\", from = \"daily\", of = \"cupps\" }\n";

/// The check itself runs nothing, and leaves nothing behind.
#[test]
fn a_card_counts_only_once_its_step_ran() {
    let demo = cafe();
    demo.write("views/week.toml", OF_CUPPS);
    let ended = look(&demo);
    assert_eq!((ended.code, &ended.errors[..]), (Some(0), ""));
    assert!(!demo.folder.path().join(".cakrawala").exists());

    assert_eq!(common::cakrawala(&demo, &["run"], "", true).code, Some(0));
    let wrong = "\nviews/week.toml:2: `daily` has no column `cupps`. Did you mean `cups`?\n\
                 \n1 problem\n";
    let ended = look(&demo);
    assert_eq!((ended.code, &ended.errors[..]), (Some(1), wrong));

    // The board shows what is there, also if it is out of date.
    demo.write(
        "daily.sql",
        "SELECT date, sum(cups) AS cupps FROM sales GROUP BY date",
    );
    let before = common::results(&demo);
    assert_eq!(look(&demo).errors, wrong);
    assert_eq!(common::results(&demo), before);
    common::cakrawala(&demo, &["run"], "", true);
    let ended = look(&demo);
    assert_eq!((ended.code, &ended.errors[..]), (Some(0), ""));
}

/// Also what the board says without asking the engine, or in the words of the page.
#[test]
fn everything_on_a_card_is_drawn() {
    let demo = cafe();
    demo.write(
        "views/week.toml",
        "[[card]]\nvalue = \"sales\"\n\n\
         [[card]]\nacross = \"date\"\ndraw = [\n  { bars = \"cups\", from = \"sales\" },\n\
         \x20 { line = \"cupps\", from = \"sales\" },\n]\n\n\
         [[card]]\nacross = \"date\"\ndraw = [{ line = \"cups\", from = \"none\" }]\n\n\
         [[card]]\nacross = \"at\"\ndraw = [{ line = \"n\", from = \"none\" }, { line = \"n\", from = \"words\" }]\n\n\
         [[card]]\ntable = \"sales\"\nvalue = \"one\"\nacross = \"date\"\n\
         draw = [{ bars = \"cups\", from = \"sales\" }]\n",
    );
    let nodes = "[project]\nname = \"demo\"\nformat = 1\n[nodes.sales]\ndata = \"sales.csv\"\n\
                 [nodes.none]\ndata = \"none.csv\"\n[nodes.words]\ndata = \"words.csv\"\n\
                 [nodes.one]\ndata = \"one.csv\"\n";
    demo.write("cakrawala.toml", nodes);
    demo.write("none.csv", "date,at,cups,n\n2026-12-01,1,,1\n");
    demo.write("words.csv", "at,n\nMon,1\n");
    demo.write("one.csv", "n\n7\n");
    let ended = look(&demo);
    // `cups` of `none` is empty, so it could be anything but a number.
    let expected = [
        "views/week.toml:1: `sales` is a table. A large value needs one row with one column",
        "views/week.toml:8: `sales` has no column `cupps`. Did you mean `cups`?",
        "views/week.toml:13: `cups` in `none` has no numbers",
        "views/week.toml:15: These do not fit into one chart, because one has dates or numbers \
         from left to right, and another one has something else.",
    ];
    assert_eq!(
        ended.errors,
        format!("\n{}\n\n4 problems\n", expected.join("\n"))
    );
}

#[test]
fn a_chart_of_layers_without_a_number_has_nothing_to_draw() {
    let demo = cafe();
    demo.write(
        "daily.sql",
        "SELECT 1 AS day, NULL::INTEGER AS cups FROM sales",
    );
    demo.write(
        "views/week.toml",
        "[[card]]\nacross = \"day\"\ndraw = [{ line = \"cups\", from = \"daily\" }]\n",
    );
    common::cakrawala(&demo, &["run"], "", true);
    assert_eq!(
        look(&demo).errors,
        "\nviews/week.toml:1: There is nothing to draw yet, because no row has a number.\n\
         \n1 problem\n"
    );
}

/// Such as one with the errors of today, on a good day.
#[test]
fn a_table_without_rows_is_no_mistake() {
    let demo = cafe();
    demo.write(
        "daily.sql",
        "SELECT date, sum(cups) AS cups FROM sales WHERE cups > 100 GROUP BY date",
    );
    demo.write(
        "views/week.toml",
        "[[card]]\nacross = \"date\"\ndraw = [{ line = \"cups\", from = \"daily\" }]\n\n\
         [[card]]\nshow = { part = \"histogram\", from = \"daily\", of = \"cups\" }\n",
    );
    common::cakrawala(&demo, &["run"], "", true);
    let ended = look(&demo);
    assert_eq!((ended.code, &ended.errors[..]), (Some(0), ""));
}

/// A chart of the canvas is a card too, and its step keeps a result for it.
#[test]
fn charts_of_the_canvas_are_drawn_too() {
    let demo = cafe();
    demo.write(
        "charts/cups.toml",
        "title = \"Cups\"\nshow = { part = \"histogram\", from = \"daily\", of = \"cupps\" }\n",
    );
    let ended = look(&demo);
    assert_eq!((ended.code, &ended.errors[..]), (Some(0), ""));
    common::cakrawala(&demo, &["run"], "", true);
    assert_eq!(
        look(&demo).errors,
        "\ncharts/cups.toml:2: `daily` has no column `cupps`. Did you mean `cups`?\n\n1 problem\n"
    );
}

/// The page has these sentences too, and somebody could change only one of them.
#[test]
fn the_page_says_the_same() {
    let check = include_str!("../src/board/cards.rs");
    let page = [
        include_str!("../page/src/views/layers.ts"),
        include_str!("../page/src/views/views.ts"),
        include_str!("../page/src/views/ViewCard.tsx"),
        include_str!("../page/src/parts/chart/plot.ts"),
    ]
    .concat();
    for sentence in [
        "These do not fit into one chart, because one has dates or numbers from left to right, and another one has something else.",
        "There is nothing to draw yet, because no row has a number.",
        "is a table. A large value needs one row with one column",
        "Add a chart of it on the canvas. Then it keeps its result, and this card can show it too.",
    ] {
        assert!(check.contains(sentence), "{sentence}");
        assert!(page.contains(sentence), "{sentence}");
    }
}

/// No run ever gives it a result, so waiting for one does not help.
#[test]
fn a_card_of_a_step_that_runs_inside_another_one_is_named() {
    let demo = cafe();
    demo.write(
        "cakrawala.toml",
        "[project]\nname = \"demo\"\nformat = 1\n[nodes.sales]\ndata = \"sales.csv\"\n\
         [nodes.daily]\ncode = \"daily.sql\"\ninputs = [\"sales\"]\n\
         [nodes.best]\ncode = \"best.sql\"\ninputs = [\"daily\"]\n",
    );
    demo.write("best.sql", "SELECT max(cups) AS cups FROM daily");
    // Both have the same reason, and one place has to be changed.
    demo.write(
        "views/week.toml",
        "[[card]]\nvalue = \"daily\"\ntable = \"daily\"\n",
    );
    let errors = look(&demo).errors;
    common::cakrawala(&demo, &["run"], "", true);
    assert_eq!(look(&demo).errors, errors);
    assert_eq!(
        errors,
        "\nviews/week.toml:1: `daily` runs inside other steps and has no result of its own. \
         To show it here, add `save = true` to it in `cakrawala.toml`.\n\n1 problem\n"
    );
}

/// The board shows data outside of the project only after a yes (D10).
#[test]
fn what_needs_a_yes_is_not_read_before_it() {
    let outside = tempfile::tempdir().expect("folder");
    let file = outside.path().join("sales.csv");
    std::fs::write(&file, "secret\n1\n").expect("write");
    let demo = cafe();
    let nodes = format!(
        "[project]\nname = \"demo\"\nformat = 1\n[nodes.sales]\ndata = '{}'\n\
         [nodes.daily]\ncode = \"daily.sql\"\ninputs = [\"sales\"]\n",
        file.to_str().expect("text").replace('\\', "/")
    );
    demo.write("cakrawala.toml", &nodes);
    demo.write("daily.sql", "SELECT secret FROM sales");
    let card = |from: &str| {
        format!(
            "[[card]]\nshow = {{ part = \"histogram\", from = \"{from}\", of = \"secrets\" }}\n"
        )
    };
    demo.write("views/week.toml", &(card("sales") + &card("daily")));
    let is_silent = |demo: &Demo| {
        let ended = look(demo);
        assert_eq!((ended.code, &ended.errors[..]), (Some(0), ""));
    };
    is_silent(&demo);
    // Somebody else can have sent the results along.
    common::cakrawala(&demo, &["run"], "", true);
    let wrong = look(&demo).errors;
    assert_eq!(
        wrong.matches("Did you mean `secret`?").count(),
        2,
        "{wrong}"
    );
    for entry in std::fs::read_dir(demo.home.path()).expect("home").flatten() {
        let path = entry.path();
        let _ = std::fs::remove_dir_all(&path).or_else(|_| std::fs::remove_file(&path));
    }
    is_silent(&demo);
}

/// Whoever made the project chose the names of its columns.
#[test]
fn a_reason_brings_nothing_harmful_to_the_terminal() {
    let demo = cafe();
    demo.write("sales.csv", "\"cu\u{1b}[31mps\u{202e}\"\nx\n");
    demo.write(
        "views/week.toml",
        "[[card]]\nshow = { part = \"histogram\", from = \"sales\", of = \"cu\\u001B[31mp\\nviews/x.toml:1: s\\u202E\" }\n",
    );
    let errors = look(&demo).errors;
    assert!(errors.contains("\\u{1b}[31m"), "{errors}");
    assert!(!errors.contains(['\u{1b}', '\u{202e}']), "{errors}");
    assert!(!errors.contains("\nviews/x.toml"), "{errors}");
}
