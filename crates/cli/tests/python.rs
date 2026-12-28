//! Python steps with real packages. Needs uv.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use cakrawala_engine::branch::Branch;
use cakrawala_engine::clear::Leftovers;
use cakrawala_engine::command::Type;
use cakrawala_engine::flow::{self, End, Plan};
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::limits::Limits;
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::recipe::Data;
use cakrawala_engine::run::Context;
use cakrawala_engine::store::Store;

mod common;

use common::{
    Demo, FREE, KEEP_GOING, approved, cakrawala, checked, duck, guard, in_parts, keys, only, read,
    results, rows, run_all, serve, try_node,
};

const PROJECT: &str = include_str!("python/pyproject.toml");
const LOCK: &str = include_str!("python/uv.lock");

/// A step `x` that reads the table `t` and runs this file.
fn demo(more: &str, code: &str) -> Demo {
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ncode = \"t.sql\"\n[nodes.x]\ncode = \"nodes/x.py\"\ninputs = [\"t\"]\n{more}"
        ),
        &[
            (
                "t.sql",
                "SELECT * FROM (VALUES (1, 'a'), (2, 'b')) AS _(n, s) ORDER BY n",
            ),
            ("nodes/x.py", code),
        ],
    );
    demo.write("pyproject.toml", PROJECT);
    demo.write("uv.lock", LOCK);
    demo
}

fn problem(more: &str, code: &str) -> String {
    let demo = demo(more, code);
    demo.run(&duck()).expect_err("a mistake").to_string()
}

/// The columns of a result that is a Parquet file.
fn parquet(path: &Path, columns: &str) -> Vec<String> {
    let path = path.display().to_string().replace('\'', "''");
    let duckdb = duckdb::Connection::open_in_memory().expect("open");
    let mut found = duckdb
        .prepare(&format!(
            "SELECT concat_ws('|', {columns}) FROM read_parquet('{path}') ORDER BY ALL"
        ))
        .expect("query");
    let rows = found.query_map([], |row| row.get(0)).expect("query");
    rows.collect::<Result<_, _>>().expect("rows")
}

#[test]
fn the_cafe_example_runs() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cafe");
    let folder_of_results = tempfile::tempdir().expect("folder");
    let store = Store::new(folder_of_results.path());
    let saved = run_all(&folder, &store, &duck()).expect("it runs");
    let forecast = &saved["forecast"].results;
    assert_eq!(
        parquet(&forecast["cups"].path, "date, cups").len(),
        7,
        "one row for each day"
    );
    assert_eq!(read(&forecast["busiest"].path), "2026-12-19");
    let picture = std::fs::read(&saved["chart"].results["picture"].path).expect("read");
    assert!(picture.starts_with(b"\x89PNG"));
    assert_eq!(rows(only(&saved["shopping"]), "kilos_of_beans"), ["15.0"]);
    // Nothing of ours may be left in the project itself.
    for name in [".venv", ".cakrawala", "nodes/__pycache__"] {
        assert!(!folder.join(name).exists(), "{name}");
    }
}

#[test]
fn a_function_gets_tables_and_settings_and_returns_a_table() {
    let demo = demo(
        "settings = { plus = 10, factor = 0.5, word = \"80\", loud = true }\n",
        "import polars as pl\n\
         def run(t, plus, factor, word, loud, more=3):\n\
         \x20   assert isinstance(t, pl.DataFrame), type(t)\n\
         \x20   assert (plus, factor, word, loud, more) == (10, 0.5, '80', True, 3)\n\
         \x20   return t.with_columns(pl.col('n') + plus)\n",
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(parquet(only(&saved), "n, s"), ["11|a", "12|b"]);
}

/// The type in the function decides, and every kind of table can be returned.
#[test]
fn tables_can_be_of_any_common_kind() {
    let demo = demo(
        "packages = \"pandas\"\ngives = { lazy = \"csv\", group = \"parquet\", arrow = \"parquet\", path = \"value\" }\n\
         [nodes.y]\ncode = \"y.py\"\ninputs = { a = \"x.lazy\", b = \"x.group\", c = \"x.arrow\", d = \"t\" }\npackages = \"pandas\"\n",
        "from __future__ import annotations\n\
         from pathlib import Path\n\
         import polars as pl\n\
         def run(t: Path):\n\
         \x20   lazy = pl.scan_parquet(t)\n\
         \x20   pandas = lazy.collect().to_pandas()\n\
         \x20   return {'lazy': lazy, 'group': pandas.groupby('s').sum(), 'arrow': lazy.collect().to_arrow(), 'path': t.suffix}\n",
    );
    demo.write(
        "y.py",
        "import pandas as pd, polars as pl, pyarrow as pa\n\
         def run(a: pl.LazyFrame, b: pd.DataFrame, c: pa.Table, d: pl.DataFrame):\n\
         \x20   assert (type(a), type(b), type(c), type(d)) == (pl.LazyFrame, pd.DataFrame, pa.Table, pl.DataFrame)\n\
         \x20   assert list(b.columns) == ['s', 'n'], b\n\
         \x20   return b[b.n > 1]\n",
    );
    let all = run_all(demo.folder.path(), &demo.store, &duck()).expect("it runs");
    assert_eq!(read(&all["x"].results["path"].path), ".parquet");
    assert_eq!(parquet(only(&all["y"]), "s, n, #1, #2"), ["b|2|b|2"]);
}

/// A sum in SQL has a type that Parquet lacks. It should still be a number to
/// calculate with, unless it is too large for that.
#[test]
fn sums_from_sql_are_whole_numbers() {
    let demo = demo(
        "gives = \"value\"\n",
        "def run(t):\n    return ' '.join(str(kind) for kind in t.dtypes)\n",
    );
    demo.write(
        "t.sql",
        "SELECT sum(n) AS a, sum(n) * 10000000000000000000 AS b, [sum(n)] AS c FROM (VALUES (1), (2)) AS _(n)",
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(
        read(only(&saved)),
        "Int64 Decimal(precision=38, scale=0) List(Decimal(precision=38, scale=0))"
    );
}

#[test]
fn a_function_can_write_files_and_folders_itself() {
    let demo = demo(
        "gives = { note = \"txt\", data = \"bin\", many = \"folder\", copy = \"txt\" }\n",
        "from pathlib import Path\n\
         def run(t, many: Path, data):\n\
         \x20   (many / 'a.txt').write_text('in a folder')\n\
         \x20   data.write_bytes(b'\\0\\1')\n\
         \x20   print('this goes to the log')\n\
         \x20   return {'note': 'h\\u00e9\\n', 'copy': many / 'a.txt'}\n",
    );
    let saved = demo.run(&duck()).expect("it runs").results;
    assert_eq!(read(&saved["note"].path), "h\u{e9}\n");
    assert_eq!(read(&saved["copy"].path), "in a folder");
    assert_eq!(read(&saved["many"].path.join("a.txt")), "in a folder");
    assert_eq!(std::fs::read(&saved["data"].path).expect("read"), [0, 1]);
    assert_eq!(saved["note"].kind, Type::File("txt".to_owned()));
}

/// NumPy gives a count of nanoseconds for these, which would be a wrong number without a word.
#[test]
fn dates_of_numpy_in_json_stay_dates() {
    let one = demo(
        "packages = \"pandas\"\ngives = \"json\"\n",
        "import numpy as np, pandas as pd\n\
         def run(t):\n\
         \x20   days = pd.Series(pd.to_datetime(['2026-01-02', None]))\n\
         \x20   return {'one': np.datetime64('2026-01-02T10:30', 'ns'), 'many': days.to_numpy().astype('datetime64[ns]'),\n\
         \x20           'day': np.datetime64('2026-01-02'), 'pandas': days[:1]}\n",
    );
    let saved = one.run(&duck()).expect("it runs").results;
    let expected = "{\"one\": \"2026-01-02T10:30:00\", \"many\": [\"2026-01-02T00:00:00\", null], \
                    \"day\": \"2026-01-02\", \"pandas\": [\"2026-01-02T00:00:00\"]}";
    assert_eq!(read(&saved["output"].path), expected);
    let span = "import numpy as np\ndef run(t): return [np.timedelta64(5, 'ns')]\n";
    let why = problem("packages = \"pandas\"\ngives = \"json\"\n", span);
    assert!(why.contains("`output` cannot become JSON: "), "{why}");
}

/// So a step can say how a chart looks.
#[test]
fn a_dict_becomes_json() {
    let one = demo(
        "gives = \"json\"\n",
        "from datetime import date\n\
         def run(t):\n\
         \x20   return {'up': {'to': t['n'].max()}, 'ticks': t['n'], 'day': date(2026, 1, 2), 'name': 'h\\u00e9'}\n",
    );
    let saved = one.run(&duck()).expect("it runs").results;
    let expected =
        "{\"up\": {\"to\": 2}, \"ticks\": [1, 2], \"day\": \"2026-01-02\", \"name\": \"h\u{e9}\"}";
    assert_eq!(read(&saved["output"].path), expected);
    let two = demo(
        "gives = { look = \"json\", many = \"json\" }\n",
        "def run(t): return {'look': {'grid': False}, 'many': [1.5, None]}\n",
    );
    let saved = two.run(&duck()).expect("it runs").results;
    assert_eq!(read(&saved["look"].path), "{\"grid\": false}");
    assert_eq!(read(&saved["many"].path), "[1.5, null]");
    let nan = problem("gives = \"json\"\n", "def run(t): return [float('nan')]\n");
    assert!(nan.contains("`output` cannot become JSON: "), "{nan}");
}

#[test]
fn values_arrive_as_the_type_the_function_asks_for() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\ngives = { a = \"value\", b = \"value\" }\n\
         [nodes.y]\ncode = \"y.py\"\ninputs = { a = \"x.a\", b = \"x.b\", c = \"x.b\" }\ngives = \"value\"\n",
        &[
            ("x.py", "def run():\n    return {'a': 29, 'b': True}\n"),
            (
                "y.py",
                "def run(a: int, b: bool, c):\n    assert (a, b, c) == (29, True, 'true')\n    return a / 2\n",
            ),
            ("pyproject.toml", PROJECT),
            ("uv.lock", LOCK),
        ],
    );
    assert_eq!(read(only(&demo.run(&duck()).expect("it runs"))), "14.5");
    demo.write("x.py", "def run():\n    return {'a': 2.5, 'b': False}\n");
    let problem = demo.run(&duck()).expect_err("no int").to_string();
    assert!(
        problem.ends_with("`a` is `2.5`, which is not int"),
        "{problem}"
    );
}

#[test]
fn a_function_runs_once_for_each_file() {
    let demo = Demo::new(
        "[nodes.shops]\ndata = \"shops/\"\n\
         [nodes.x]\ncode = \"x.py\"\ninputs = [\"shops\"]\nfor_each = \"shops\"\n",
        &[
            ("shops/a.csv", "n\n1\n2\n"),
            ("shops/b.csv", "n\n5\n"),
            (
                "x.py",
                "import polars as pl\ndef run(shops):\n    return pl.read_csv(shops).sum()\n",
            ),
            ("pyproject.toml", PROJECT),
            ("uv.lock", LOCK),
        ],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(only(&saved), "file, n"), ["a.csv|3", "b.csv|5"]);
}

/// All files are worked on with the same copy of the table.
#[test]
fn a_table_from_the_web_can_join_a_run_for_each_file() {
    let (address, _) = serve(|number| format!("ETag: \"{number}\"\r\n"));
    let demo = Demo::new(
        &format!(
            "[nodes.shops]\ndata = \"shops/\"\n[nodes.rates]\ndata = \"{address}\"\n\
             [nodes.x]\ncode = \"x.py\"\ninputs = [\"shops\", \"rates\"]\nfor_each = \"shops\"\ngives = \"value\"\n"
        ),
        &[
            ("shops/a.csv", "n\n1\n"),
            ("shops/b.csv", "n\n5\n"),
            (
                "x.py",
                "def run(shops, rates): return f\"{shops.name} {rates['a'].sum()}\"\n",
            ),
            ("pyproject.toml", PROJECT),
            ("uv.lock", LOCK),
        ],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(only(&saved), "value"), ["a.csv 1", "b.csv 1"]);
}

/// pandas keeps some labels outside the columns, where they are easy to lose.
#[test]
fn row_labels_of_pandas_are_kept() {
    let demo = demo(
        "packages = \"pandas\"\ngives = { labels = \"parquet\", numbers = \"parquet\" }\n",
        "import pandas as pd\n\
         def run(t: pd.DataFrame):\n\
         \x20   return {'labels': t[['n']].describe(), 'numbers': t[t.n > 1]}\n",
    );
    let saved = demo.run(&duck()).expect("it runs").results;
    let labels = parquet(&saved["labels"].path, "\"index\", n");
    assert!(labels.contains(&"max|2.0".to_owned()), "{labels:?}");
    // Row numbers are not data.
    assert_eq!(parquet(&saved["numbers"].path, "*COLUMNS(*)"), ["2|b"]);
}

/// NumPy turns some dates into a count of nanoseconds, without a word.
#[test]
fn a_value_is_what_the_function_meant() {
    let good = demo(
        "packages = \"pandas\"\ngives = { time = \"value\", day = \"value\", half = \"value\", yes = \"value\", seven = \"value\" }\n",
        "import numpy as np, polars as pl\n\
         def run(t):\n\
         \x20   return {'time': np.datetime64('2026-12-19T10:30', 'ns'), 'day': np.datetime64('2026-12-19'),\n\
         \x20           'half': np.float32(0.5), 'yes': np.bool_(True), 'seven': pl.Series([7])}\n",
    );
    let saved = good.run(&duck()).expect("it runs").results;
    for (name, expected) in [
        ("time", "2026-12-19 10:30:00"),
        ("day", "2026-12-19"),
        ("half", "0.5"),
        ("yes", "true"),
        ("seven", "7"),
    ] {
        assert_eq!(read(&saved[name].path), expected, "{name}");
    }
}

const NOT_VALUES: &[&str] = &[
    "pl.Series([None])",
    "np.datetime64('NaT')",
    "np.timedelta64(5, 'ns')",
    "np.array([1, 2])",
];

fn check_not_values(part: usize, parts: usize) {
    for code in NOT_VALUES.iter().skip(part).step_by(parts) {
        let code = format!("import numpy as np, polars as pl\ndef run(t): return {code}\n");
        let problem = problem("packages = \"pandas\"\ngives = \"value\"\n", &code);
        assert!(
            problem.contains("`output` cannot be made from"),
            "{problem}"
        );
    }
}

in_parts! { check_not_values: what_is_not_a_value_is_refused => one two }

/// The project file, the code, and how the message ends. Each says what to change,
/// without a wall of text around it.
const MISTAKES: &[(&str, &str, &str)] = &[
    ("", "x = 1\n", "it needs a function called `run`"),
    (
        "",
        "def run(t, u): pass\n",
        "`run` takes `u`, which is not an input, a setting or a result of this step",
    ),
    (
        "settings = { u = 1 }\n",
        "def run(t): pass\n",
        "`run` does not take `u`, which this step gives it",
    ),
    (
        "",
        "def run(t): pass\n",
        "there is no result `output`: return it, or take a parameter `output` and write to that path",
    ),
    (
        "",
        "def run(t): return [1]\n",
        "`output` must be a table from Polars, pandas or Arrow, but is list",
    ),
    (
        "gives = { a = \"value\", b = \"value\" }\n",
        "def run(t): return {'a': 1}\n",
        "`run` must return a dict with `a` and `b`, but returned a dict with ['a']",
    ),
    (
        "gives = \"png\"\n",
        "def run(t): return 1\n",
        "`output` cannot be made from int: take a parameter `output` and write to that path",
    ),
    (
        "gives = \"json\"\n",
        "def run(t): return {'a': run}\n",
        "`output` cannot become JSON: it has something of the type function",
    ),
    (
        "",
        "def run(t: list): pass\n",
        "`t` is a table: its type can be `pl.DataFrame`, `pl.LazyFrame`, `pd.DataFrame`, `pa.Table` or `Path`",
    ),
];

fn check_mistakes(part: usize, parts: usize) {
    for (more, code, expected) in MISTAKES.iter().skip(part).step_by(parts) {
        let problem = problem(more, code);
        assert!(problem.ends_with(expected), "{problem}");
    }
}

in_parts! { check_mistakes: mistakes_are_explained => one two three four }

/// Starts at the user's own line, with the path as they know it.
#[test]
fn an_error_in_the_code_shows_its_line() {
    let failed = problem("", "def run(t):\n    return t['nope']\n");
    assert!(!failed.contains("site-packages"), "{failed}");
    assert!(
        failed.contains("\n    File \"nodes/x.py\", line 2, in run\n")
            || failed.contains("\n    File \"nodes\\x.py\", line 2, in run\n"),
        "{failed}"
    );
    assert!(failed.contains("ColumnNotFoundError"), "{failed}");
    let broken = problem("", "def run(t)\n    return t\n");
    assert!(
        broken.contains("line 1") && broken.contains("SyntaxError"),
        "{broken}"
    );
}

#[test]
fn a_file_that_is_imported_must_be_declared() {
    let code = "def run(t):\n    from helper import twice\n    return twice(t)\n";
    let helper = "import polars as pl\ndef twice(t):\n    return t.select(pl.col('n') * 2)\n";
    let undeclared = demo("", code);
    undeclared.write("nodes/helper.py", helper);
    let problem = undeclared.run(&duck()).expect_err("undeclared").to_string();
    assert!(
        problem.ends_with(
            "it imports `nodes/helper.py`, so the step needs `uses = [\"nodes/helper.py\"]`"
        ),
        "{problem}"
    );

    let declared = demo("uses = [\"nodes/helper.py\"]\n", code);
    declared.write("nodes/helper.py", helper);
    let saved = declared.run(&duck()).expect("it runs");
    assert_eq!(parquet(only(&saved), "n"), ["2", "4"]);
    let before = keys(&declared, "x").expect("a key");
    declared.write("nodes/helper.py", &helper.replace('2', "3"));
    assert_ne!(keys(&declared, "x"), Ok(before));
}

/// PyTorch gives some of its modules the name of a file that does not exist.
#[test]
fn a_module_without_a_real_file_is_fine() {
    let demo = demo(
        "",
        "import sys, types\n\
         ops = types.ModuleType('ops')\n\
         ops.__file__ = '_ops.py'\n\
         sys.modules['ops'] = ops\n\
         def run(t): return t\n",
    );
    demo.run(&duck()).expect("it runs");
}

/// Otherwise `polars.py` would replace Polars itself. `time` has no file.
#[test]
fn a_file_cannot_have_the_name_of_a_package() {
    for name in ["polars", "time"] {
        let demo = demo("", "");
        demo.write(&format!("nodes/{name}.py"), "def run(t): return t\n");
        demo.write(
            "cakrawala.toml",
            &format!(
                "[project]\nname = \"demo\"\nformat = 1\n[nodes.t]\ncode = \"t.sql\"\n\
                 [nodes.x]\ncode = \"nodes/{name}.py\"\ninputs = [\"t\"]\n"
            ),
        );
        let problem = demo.run(&duck()).expect_err("the same name").to_string();
        let expected =
            format!("`{name}.py` has the same name as a Python package: rename the file");
        assert!(problem.ends_with(&expected), "{problem}");
    }
}

/// Python trusts what it compiled before if the time and size of the file are
/// the same, which would save the old outcome as that of the new code.
#[test]
fn code_that_was_compiled_before_is_not_used() {
    let demo = demo("gives = \"value\"\n", "def run(t): return 1\n");
    demo.run(&duck()).expect("it runs");
    let nodes = demo.folder.path().join("nodes");
    let ended = std::process::Command::new(python_in(&environment(&demo)))
        .args(["-c", "import x"])
        .env_remove("PYTHONDONTWRITEBYTECODE")
        .current_dir(&nodes)
        .status();
    assert!(ended.expect("start").success());
    assert!(nodes.join("__pycache__").exists());

    let code = nodes.join("x.py");
    let time = std::fs::metadata(&code).and_then(|found| found.modified());
    demo.write("nodes/x.py", "def run(t): return 2\n");
    let file = std::fs::File::options().write(true).open(&code);
    file.and_then(|file| file.set_modified(time?))
        .expect("time");
    assert_eq!(read(only(&demo.run(&duck()).expect("it runs"))), "2");
}

/// The first time can take minutes, and then nobody knows why such a small step is slow.
#[cfg(unix)]
#[test]
fn a_step_that_waits_for_its_packages_says_so() {
    let demo = demo("", "def run(t): return t\n");
    demo.run(&duck()).expect("it runs");
    let all = std::fs::read_dir(demo.folder.path().join(".cakrawala/python")).expect("packages");
    let mut all = all.map(|entry| entry.expect("entry").path());
    let packages = all.find(|path| path.is_dir()).expect("packages");
    std::fs::remove_dir_all(&packages).expect("remove");
    demo.write("nodes/x.py", "def run(t): return t.head(1)\n");
    // As if they came from a slow server.
    let lock = std::fs::File::options();
    let lock = lock
        .clone()
        .write(true)
        .open(packages.with_extension("lock"));
    let lock = lock.expect("the lock");
    lock.lock().expect("locked");
    // Until the screen says it. A busy computer can take longer than any fixed time to get there.
    let mut lock = Some(lock);
    let (code, screen, seen) = common::answering_with(
        &mut common::command(&demo, &["run"], true),
        &[("getting Python packages", "")],
        &mut |_| drop(lock.take()),
    );
    assert_eq!((code, seen), (Some(0), 1), "{screen}");
    assert!(screen.contains(" x  getting Python packages  "), "{screen}");
    let rest = screen
        .rsplit("getting Python packages")
        .next()
        .expect("the end");
    assert!(rest.contains(" x  done "), "{screen}");
}

/// Somebody who looks for space wants to know where it went.
#[test]
fn clear_says_how_large_the_packages_are_that_stay() {
    let demo = demo("packages = \"pandas\"\n", "def run(t): return t\n");
    demo.run(&duck()).expect("it runs");
    let ended = cakrawala(&demo, &["clear"], "", true);
    let start = "There is nothing to clear\n\nKept, because it is still needed:\n\n  \
                 1 set of Python packages ";
    let size = ended.output.strip_prefix(start);
    let size = size.and_then(|rest| rest.split_once(" MB\n"));
    let size = size.and_then(|(size, _)| size.trim().parse::<f64>().ok());
    // It counts them although `uv` has them under a second name.
    assert!(size.is_some_and(|size| size > 30.0), "{}", ended.output);
}

/// The computer may have stopped halfway.
#[test]
fn packages_that_are_half_installed_are_installed_again() {
    let demo = demo("", "def run(t): return t\n");
    demo.run(&duck()).expect("it runs");
    let environment = environment(&demo);
    std::fs::remove_dir_all(&environment).expect("delete");
    demo.write(
        &format!(
            ".cakrawala/python/{}/CACHEDIR.TAG",
            environment.file_name().expect("name").display()
        ),
        "",
    );
    demo.run(&duck()).expect("it runs again");
}

/// The packages of another group do not matter, and the ones of its own do.
#[test]
fn only_its_own_packages_make_a_step_run_again() {
    let demo = demo(
        "[nodes.y]\ncode = \"nodes/x.py\"\ninputs = [\"t\"]\npackages = \"pandas\"\n",
        "def run(t): return t\n",
    );
    try_node(&demo, "t", &AtomicBool::new(false)).expect("it runs");
    let before = (keys(&demo, "x"), keys(&demo, "y"));
    assert!(before.0.is_ok() && before.1.is_ok(), "{before:?}");
    // Another version of pandas, in both files.
    let version = LOCK
        .split("name = \"pandas\"\nversion = \"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("a version");
    let other = LOCK.replace(
        &format!("name = \"pandas\"\nversion = \"{version}\""),
        "name = \"pandas\"\nversion = \"3.0.99\"",
    );
    demo.write(
        "uv.lock",
        &other.replace(&format!("pandas-{version}"), "pandas-3.0.99"),
    );
    let after = (keys(&demo, "x"), keys(&demo, "y"));
    assert_eq!(before.0, after.0);
    assert!(after.1.is_ok(), "{after:?}");
    assert_ne!(before.1, after.1);
}

#[test]
fn a_lock_file_that_is_out_of_date_is_never_changed() {
    let demo = demo("", "def run(t): return t\n");
    demo.write(
        "pyproject.toml",
        &PROJECT.replace("[\"polars\"]", "[\"polars\", \"tqdm\"]"),
    );
    let reason = keys(&demo, "x").expect_err("out of date");
    assert!(reason.contains("uv lock"), "{reason}");
    let lock = demo.folder.path().join("uv.lock");
    assert_eq!(read(&lock), LOCK.replace("\r\n", "\n"));
}

#[test]
fn a_stopped_function_leaves_nothing() {
    let demo = Demo::new(
        &format!("[nodes.x]\n{FREE}code = \"x.py\"\ngives = \"txt\"\n"),
        &[
            (
                "x.py",
                "import time, pathlib\ndef run():\n    pathlib.Path('started').touch()\n    time.sleep(60)\n",
            ),
            ("pyproject.toml", PROJECT),
            ("uv.lock", LOCK),
        ],
    );
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let later = std::sync::Arc::clone(&stop);
    let started = demo.folder.path().join("started");
    std::thread::spawn(move || {
        while !started.exists() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        later.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let problem = try_node(&demo, "x", &stop)
        .expect_err("stopped")
        .to_string();
    assert!(problem.ends_with("stopped"), "{problem}");
    assert_eq!(results(&demo), 0);
}

/// Stands in for uv on a slow connection.
#[cfg(unix)]
#[test]
fn installing_packages_does_not_count_for_the_time_of_a_step() {
    use std::os::unix::fs::PermissionsExt;
    let files = |code| {
        [
            ("x.py", code),
            ("pyproject.toml", PROJECT),
            ("uv.lock", LOCK),
        ]
    };
    let nodes = "[nodes.x]\ncode = \"x.py\"\ngives = \"txt\"\nlimits = { time = \"5 s\" }\n";
    let folder = tempfile::tempdir().expect("folder");
    let slow = folder.path().join("uv");
    let real = which("uv");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *' sync '*) sleep 6;; esac\nexec '{}' \"$@\"\n",
        real.display()
    );
    std::fs::write(&slow, script).expect("write");
    std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o700)).expect("allow");
    let path = std::env::var("PATH").expect("a path");
    let run = |demo: &Demo, path: &str| {
        let ended = common::command(demo, &["run"], true)
            .env("PATH", path)
            .stdin(std::process::Stdio::null())
            .output()
            .expect("start");
        String::from_utf8_lossy(&ended.stderr).into_owned()
    };
    let quick = Demo::new(nodes, &files("def run():\n    return 'ok'\n"));
    let errors = run(&quick, &format!("{}:{path}", folder.path().display()));
    assert!(errors.contains("  x  done "), "{errors}");

    let endless = Demo::new(
        &nodes.replace("5 s", "1 s"),
        &files("import time\ndef run():\n    time.sleep(600)\n"),
    );
    let errors = run(&endless, &path);
    assert!(
        errors.contains("\nx: it went over the limit of 1 s in cakrawala.toml. "),
        "{errors}"
    );
    assert_eq!(results(&endless), 0);
}

#[cfg(unix)]
fn which(program: &str) -> PathBuf {
    let path = std::env::var_os("PATH").expect("a path");
    let mut places = std::env::split_paths(&path).map(|folder| folder.join(program));
    places
        .find(|place| place.is_file())
        .expect("uv is installed")
}

/// The folder with the packages of the only Python step.
fn environment(demo: &Demo) -> PathBuf {
    let all = std::fs::read_dir(demo.folder.path().join(".cakrawala/python"));
    let mut folders = all.expect("folder").flatten().map(|entry| entry.path());
    folders.find(|path| path.is_dir()).expect("one")
}

fn python_in(environment: &Path) -> PathBuf {
    environment.join(match cfg!(windows) {
        true => "Scripts/python.exe",
        false => "bin/python",
    })
}

/// The file has nothing of Cakrawala in it.
#[test]
fn a_step_works_without_cakrawala() {
    let demo = demo("", "def run(t): return t\n");
    demo.run(&duck()).expect("it runs");
    let ended = std::process::Command::new(python_in(&environment(&demo)))
        .args(["-c", "from x import run; assert run(4) == 4"])
        .current_dir(demo.folder.path().join("nodes"))
        .status();
    assert!(ended.expect("start").success());
}

/// DuckDB fetches it, so the function gets the same table as SQL would.
#[test]
fn a_function_can_read_a_table_from_the_web() {
    let (address, _) = serve(|number| format!("ETag: \"{number}\"\r\n"));
    let demo = demo("", "def run(t): return t\n");
    demo.write(
        "cakrawala.toml",
        &format!(
            "[project]\nname = \"demo\"\nformat = 1\n[nodes.t]\ndata = \"{address}\"\n\
             [nodes.x]\ncode = \"nodes/x.py\"\ninputs = [\"t\"]\n"
        ),
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(parquet(only(&saved), "#1"), ["1"]);
}

/// Polars would read the brackets as a pattern.
#[test]
fn a_project_folder_may_have_an_odd_name() {
    let demo = demo(
        "[nodes.y]\ncode = \"y.py\"\ninputs = [\"x\"]\n",
        "def run(t): return t\n",
    );
    demo.write(
        "y.py",
        "import polars as pl\ndef run(x: pl.LazyFrame): return x\n",
    );
    let outer = tempfile::tempdir().expect("folder");
    let folder = outer.path().join("d\u{e9}mo [1] it's");
    std::fs::rename(demo.folder.path(), &folder).expect("rename");
    let all = run_all(&folder, &Store::new(&folder), &duck()).expect("it runs");
    assert_eq!(parquet(only(&all["x"]), "n"), ["1", "2"]);
    let last = &all["y"].results["output"];
    assert_eq!(last.hash, all["x"].results["output"].hash);
}

/// Otherwise another Python would not make the step run again.
#[test]
fn the_version_of_python_is_part_of_the_recipe() {
    let demo = demo(
        "gives = \"value\"\n",
        "import platform\ndef run(t): return platform.python_version()\n",
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(saved.recipe.parts()["python"], read(only(&saved)));
}

/// What a choice returns, and the answer or the complaint.
const ANSWERS: &[(&str, Result<&str, &str>)] = &[
    ("True", Ok("yes")),
    ("t['n'].sum() > 5", Ok("no")),
    // The type of NumPy, which is not a `bool`.
    ("t['n'].to_numpy().all()", Ok("yes")),
    ("None", Err("returned nothing")),
    ("'yes'", Err("returned str")),
    ("1", Err("returned int")),
    ("{'output': True}", Err("returned dict")),
];

fn check_answers(part: usize, parts: usize) {
    for (returned, answer) in ANSWERS.iter().skip(part).step_by(parts) {
        let demo = demo(
            "gives = \"choice\"\npackages = \"pandas\"\n",
            &format!("def run(t): return {returned}\n"),
        );
        let ended = demo.run(&duck());
        match (ended, answer) {
            (Ok(saved), Ok(answer)) => assert_eq!(read(only(&saved)), *answer, "{returned}"),
            (Err(problem), Err(message)) => {
                let expected = format!("`run` must return `True` or `False`, but {message}");
                assert!(problem.message.contains(&expected), "{problem}");
            }
            (ended, _) => panic!("{returned}: {ended:?}"),
        }
    }
}

in_parts! { check_answers: a_function_can_answer_yes_or_no => one two three four }

/// Two steps with different packages. In the branch, one of them asks for others.
#[test]
fn clearing_keeps_the_packages_of_branches() {
    let look = |project: &Project, store: &Store| {
        Data::look(project, store, &duck(), &approved(), &KEEP_GOING)
    };
    let packages = |demo: &Demo| -> BTreeSet<PathBuf> {
        let folder = demo.folder.path().join(".cakrawala/python");
        let found = std::fs::read_dir(folder).expect("packages");
        found
            .map(|entry| entry.expect("entry").path())
            .filter(|path| path.is_dir())
            .collect()
    };
    let clear = |demo: &Demo| {
        let project = project::load(demo.folder.path()).expect("valid");
        let ledger = Ledger::open(&demo.store).expect("ledger");
        let data = look(&project, &demo.store);
        let found = Leftovers::find(&project, &data, &demo.store, &ledger).expect("readable");
        found.delete(&found).expect("deleted");
    };
    let nodes = "[nodes.x]\ncode = \"x.py\"\ngives = \"value\"\n";
    let demo = Demo::new(nodes, &[("x.py", "def run():\n    return 1\n")]);
    demo.write("pyproject.toml", PROJECT);
    demo.write("uv.lock", LOCK);
    run_all(demo.folder.path(), &demo.store, &duck()).expect("it runs");
    let plain = packages(&demo);
    assert_eq!(plain.len(), 1);

    // Nothing ran in this one yet.
    let project = project::load(demo.folder.path()).expect("valid");
    let start = |name| Branch::create(&project, &look(&project, &demo.store), &demo.store, name);
    start("fresh").expect("a branch");
    // This one gets packages that the project never had.
    let other = start("other").expect("a branch");
    let file = other.path("cakrawala.toml").expect("a file");
    let text = read(&file) + "packages = \"pandas\"\n";
    std::fs::write(file, text).expect("write");
    let changed = other.load().expect("valid");
    let store = other.store();
    let data = look(&changed, &store);
    let context = Context {
        project: &checked(demo.home.path(), &changed, &guard()),
        data: &data,
        store: &store,
        engine: &duck(),
        stop: &KEEP_GOING,
        limits: Limits::default(),
        guard: &guard(),
    };
    let mut ledger = Ledger::open(&store).expect("ledger");
    let plan = Plan::new(&changed, &data, &[]);
    let ends = flow::run(&context, &plan, &mut ledger, |_| {}).ends;
    assert!(
        ends.iter().all(|(_, end)| matches!(end, End::Done(_))),
        "{ends:?}"
    );
    // Windows deletes no file that is open, and the branch goes below.
    drop(ledger);
    let both = packages(&demo);
    assert_eq!(both.len(), 2);

    // The project itself has no use for Python any more.
    let text = read(&demo.folder.path().join("cakrawala.toml"));
    demo.write(
        "cakrawala.toml",
        &text
            .replace("x.py", "y.sql")
            .replace("gives = \"value\"\n", ""),
    );
    demo.write("y.sql", "SELECT 1 AS n");
    clear(&demo);
    assert_eq!(packages(&demo), both);

    let branches = demo.folder.path().join(".cakrawala/branches");
    std::fs::remove_dir_all(branches.join("other")).expect("deleted");
    clear(&demo);
    assert_eq!(packages(&demo), plain);
    std::fs::remove_dir_all(branches.join("fresh")).expect("deleted");
    clear(&demo);
    assert_eq!(packages(&demo), BTreeSet::new());
}
