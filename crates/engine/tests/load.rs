//! Loads small projects from disk and checks the exact messages people see.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use cakrawala_engine::database::{Brand, Text};
use cakrawala_engine::limits::{Limits, SetBy};
use cakrawala_engine::project::{self, Kind, Project, Replaced, Reuse};
use cakrawala_engine::run::Failure;

const HEADER: &str = "[project]\nname = \"demo\"\nformat = 1\n";

fn load(manifest: &str, files: &[(&str, &str)]) -> Result<Project, Vec<String>> {
    let folder = tempfile::tempdir().expect("temporary folder");
    std::fs::write(folder.path().join("cakrawala.toml"), manifest).expect("write manifest");
    for (path, content) in files {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create folder");
        std::fs::write(path, content).expect("write file");
    }
    load_folder(folder.path())
}

fn load_folder(folder: &Path) -> Result<Project, Vec<String>> {
    project::load_reading(folder, &Replaced::new(), read_words)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

/// Stands in for `Brand::read`, so that these tests are only about the project.
/// Counts every word outside of text in quotes.
fn read_words(brand: Brand, sql: &str) -> Result<Text, Failure> {
    if sql.matches('(').count() != sql.matches(')').count() {
        let mut failure = Failure::new("this `(` is never closed");
        failure.offset = sql.find('(');
        return Err(failure);
    }
    let mut names = BTreeMap::new();
    for part in sql.split('\'').step_by(2) {
        for word in part.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            let name = match brand {
                Brand::ClickHouse => word.to_owned(),
                Brand::Postgres => word.to_lowercase(),
            };
            *names.entry(name).or_insert(0) += 1;
        }
    }
    let varies = ["rand", "random"].into_iter();
    Ok(Text {
        sql: sql.to_owned(),
        varies: varies
            .filter(|name| names.contains_key(*name))
            .map(str::to_owned)
            .collect(),
        names,
        ..Text::default()
    })
}

/// One step reads the table `orders`, and a later one has another `orders`.
#[test]
fn names_that_clickhouse_would_mix_up_are_refused() {
    let step = |name: &str, inputs: &str| {
        format!("[nodes.{name}]\ncode = \"{name}.sql\"\nconnection = \"shop\"\ninputs = {inputs}\n")
    };
    let try_with = |brand: &str, a: &str, c: &str, inputs: &str| {
        let folder = tempfile::tempdir().expect("folder");
        let shop = format!("{HEADER}[connections.shop]\ntype = \"{brand}\"\n");
        let nodes = [
            shop,
            step("a", "[]"),
            step("b", "[\"a\"]"),
            step("n", "[]"),
            step("c", inputs),
        ];
        for (name, text) in [
            ("cakrawala.toml", &nodes.concat()[..]),
            ("a.sql", a),
            ("b.sql", "SELECT x FROM a"),
            ("n.sql", "SELECT 1 AS y FROM orders"),
            ("c.sql", c),
        ] {
            fs::write(folder.path().join(name), text).expect("write");
        }
        match project::load(folder.path()) {
            Ok(_) => String::new(),
            Err(problems) => problems.iter().map(ToString::to_string).collect(),
        }
    };
    let (mixed, both) = (
        "{ b = \"b\", orders = \"n\" }",
        "SELECT x, y FROM b, orders",
    );
    let found = try_with("clickhouse", "SELECT x FROM orders", both, mixed);
    // `n` itself is what `orders` means later, so it can read that table.
    assert_eq!(
        found,
        "a.sql: `orders` is a table in the database here, but the later step `c` uses the same name for something else, and ClickHouse would mix them up: write the table with its database in front, such as `shop.orders`, or use another name in `c`"
    );
    let with = "WITH orders AS (SELECT 1 AS y) SELECT x, y FROM b, orders";
    let found = try_with("clickhouse", "SELECT x FROM orders", with, "[\"b\"]");
    assert!(
        found.contains("the later step `c` uses the same name"),
        "{found}"
    );

    // The table has its database in front, or this is a column.
    for a in ["SELECT x FROM shop.orders", "SELECT orders AS x FROM t"] {
        assert_eq!(try_with("clickhouse", a, both, mixed), "", "{a}");
    }
    assert_eq!(
        try_with("postgres", "SELECT x FROM orders", both, mixed),
        ""
    );
}

fn problems(nodes: &str, files: &[(&str, &str)]) -> Vec<String> {
    load(&format!("{HEADER}{nodes}"), files).expect_err("should have problems")
}

#[test]
fn the_example_project_loads_in_run_order() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/taxi");
    let project = project::load(&folder).expect("the example should be valid");
    let names: Vec<&str> = project
        .nodes
        .iter()
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(names, ["trips", "long_trips", "zones", "by_zone"]);
    assert_eq!(project.depth, 3);
}

#[test]
fn every_problem_is_reported_at_once() {
    let found = problems(
        "[nodes.trips]\ndata = \"missing.csv\"\n[nodes.Bad]\ncode = \"a.sql\"\n[nodes.x]\ncolour = 1\n",
        &[("a.sql", "SELECT 1")],
    );
    assert_eq!(
        found,
        [
            "cakrawala.toml:4: node `trips`: there is no file or folder `missing.csv`",
            "cakrawala.toml:6: `Bad` cannot be a node name: use lowercase letters, digits and `_`, starting with a letter",
            "cakrawala.toml:8: node `x` needs `data`, `code` or `run`",
            "cakrawala.toml:9: unknown setting `colour` in node `x`; expected `data`, `code`, `run`, `inputs`, `for_each`, `at_once`, `settings`, `gives`, `uses`, `allow`, `after`, `reuse`, `packages`, `save`, `connection` or `limits`",
        ]
    );
}

#[test]
fn sql_that_reads_an_undeclared_table_names_both_places() {
    let found = problems(
        "[nodes.trips]\ndata = \"t.csv\"\n[nodes.clean]\ncode = \"nodes/clean.sql\"\ninputs = [\"trips\"]\n",
        &[
            ("t.csv", "a\n1\n"),
            (
                "nodes/clean.sql",
                "SELECT *\nFROM trips\nJOIN zones USING (a)\n",
            ),
        ],
    );
    assert_eq!(
        found,
        [
            "nodes/clean.sql:3: reads `zones`, which is not in the inputs of node `clean` (cakrawala.toml:6)"
        ]
    );
}

#[test]
fn a_misspelled_input_is_one_problem() {
    let read = |inputs: &str, sql: &str| {
        let nodes = format!(
            "[nodes.trips]\ndata = \"t.csv\"\n[nodes.zones]\ndata = \"t.csv\"\n\
             [nodes.clean]\ncode = \"clean.sql\"\ninputs = [{inputs}]\n"
        );
        problems(&nodes, &[("t.csv", "a\n1\n"), ("clean.sql", sql)])
    };
    assert_eq!(
        read("\"trips\"", "SELECT *\nFROM trip"),
        ["clean.sql:2: reads `trip`, which is not an input of `clean`. Did you mean `trips`?"]
    );
    // Nothing is missing, so the name is a table that nobody listed.
    assert_eq!(
        read("\"trips\"", "FROM trips, trip"),
        [
            "clean.sql:1: reads `trip`, which is not in the inputs of node `clean` (cakrawala.toml:8)"
        ]
    );
    assert_eq!(
        read("\"trips\", \"zones\"", "FROM trip, places"),
        [
            "clean.sql:1: reads `places`, which is not in the inputs of node `clean` (cakrawala.toml:8)",
            "clean.sql:1: reads `trip`, which is not an input of `clean`. Did you mean `trips`?",
        ]
    );
}

/// Whoever connects two steps on the board writes the SQL after that. The step gives the same
/// with that input and without it.
#[test]
fn an_input_the_sql_never_reads_is_a_warning() {
    let nodes = "[nodes.trips]\ndata = \"t.csv\"\n[nodes.clean]\ncode = \"clean.sql\"\ninputs = [\n  \"trips\",\n]\n";
    let files = [("t.csv", "a\n1\n"), ("clean.sql", "SELECT 1")];
    let project = load(&format!("{HEADER}{nodes}"), &files).expect("valid");
    let warnings: Vec<String> = project.warnings.iter().map(ToString::to_string).collect();
    assert_eq!(
        warnings,
        [
            "cakrawala.toml:9: warning: node `clean` lists the input `trips`, but clean.sql never reads it"
        ]
    );
}

#[test]
fn looking_around_in_duckdb_is_a_problem() {
    let nodes = "[nodes.a]\ncode = \"a.sql\"\n[nodes.b]\ncode = \"b.sql\"\n";
    let files = [
        ("a.sql", "SELECT 1,\n  current_setting('temp_directory')"),
        ("b.sql", "FROM (SHOW ALL TABLES)"),
    ];
    assert_eq!(
        problems(nodes, &files),
        [
            "a.sql:2: `current_setting` cannot be used in a node: its answer differs between computers",
            "b.sql: `SHOW` cannot be used in a node: use `DESCRIBE` for the columns of a table",
        ]
    );
}

#[test]
fn reading_a_file_from_sql_is_a_problem() {
    let found = problems(
        "[nodes.clean]\ncode = \"clean.sql\"\n",
        &[("clean.sql", "SELECT *\nFROM read_csv('t.csv')")],
    );
    assert_eq!(
        found,
        [
            "clean.sql:2: `read_csv` can read data that the graph does not show: add a `data` node and use it as an input"
        ]
    );
}

#[test]
fn a_cycle_names_the_whole_loop() {
    let found = problems(
        "[nodes.a]\ncode = \"a.sql\"\ninputs = [\"b\"]\n[nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n",
        &[("a.sql", "FROM b"), ("b.sql", "FROM a")],
    );
    assert_eq!(
        found,
        ["cakrawala.toml:7: these nodes wait for each other: b -> a -> b"]
    );
}

#[test]
fn a_missing_input_node_is_a_problem() {
    let found = problems(
        "[nodes.a]\ncode = \"a.sql\"\ninputs = [\"ghost\"]\n",
        &[("a.sql", "FROM ghost")],
    );
    assert_eq!(
        found,
        ["cakrawala.toml:6: node `a` needs `ghost`, but no node has that name"]
    );
}

#[test]
fn sql_mistakes_point_into_the_sql_file() {
    let found = problems(
        "[nodes.a]\ncode = \"a.sql\"\n",
        &[("a.sql", "SELECT 1\nFROM\nWHERE x")],
    );
    assert_eq!(found.len(), 1);
    assert!(
        found[0].starts_with("a.sql:3: syntax error"),
        "{}",
        found[0]
    );
}

#[test]
fn reserved_words_cannot_be_names() {
    let found = problems(
        "[nodes.select]\ncode = \"a.sql\"\n[nodes.lambda]\ncode = \"a.sql\"\n[nodes.import]\ncode = \"a.sql\"\n",
        &[("a.sql", "SELECT 1")],
    );
    assert_eq!(found.len(), 3, "{found:#?}");
}

#[test]
fn code_cannot_live_outside_the_project() {
    let found = problems("[nodes.a]\ncode = \"../a.sql\"\n", &[]);
    assert_eq!(
        found,
        [
            "cakrawala.toml:4: node `a`: `../a.sql` must be a path inside the project, written with `/`"
        ]
    );
}

/// A mistake in the SQL would show a part of that file.
#[cfg(unix)]
#[test]
fn sql_cannot_be_a_link_to_a_file_outside_the_project() {
    use std::os::unix::fs::symlink;

    let elsewhere = tempfile::tempdir().expect("folder");
    std::fs::write(elsewhere.path().join("a.sql"), "secret").expect("write");
    let folder = tempfile::tempdir().expect("folder");
    let at = |path: &str| folder.path().join(path);
    let nodes = "[nodes.x]\ncode = \"nodes/a.sql\"\n";
    std::fs::write(at("cakrawala.toml"), format!("{HEADER}{nodes}")).expect("write");
    let problems = || {
        let found = project::load(folder.path()).expect_err("a problem");
        found.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    let expected = [
        "cakrawala.toml:4: node `x`: `nodes/a.sql` is a link to a file outside the project; copy the file into the project",
    ];
    // The folder can be the link as well.
    symlink(elsewhere.path(), at("nodes")).expect("link");
    assert_eq!(problems(), expected);
    std::fs::remove_file(at("nodes")).expect("remove");
    std::fs::create_dir(at("nodes")).expect("create");
    symlink(elsewhere.path().join("a.sql"), at("nodes/a.sql")).expect("link");
    assert_eq!(problems(), expected);

    // A path on another computer is refused before anyone looks at it.
    let nodes = format!(
        "[nodes.x]\ncode = '/{}/a.sql'\n",
        elsewhere.path().display()
    );
    std::fs::write(at("cakrawala.toml"), format!("{HEADER}{nodes}")).expect("write");
    assert!(problems()[0].contains("must be a path inside the project"));
    let nodes = "[nodes.x]\ncode = \"nodes/a.sql\"\n";
    std::fs::write(at("cakrawala.toml"), format!("{HEADER}{nodes}")).expect("write");

    // Inside the project, links are fine.
    std::fs::remove_file(at("nodes/a.sql")).expect("remove");
    std::fs::write(at("one.sql"), "SELECT 1 AS one").expect("write");
    symlink("../one.sql", at("nodes/a.sql")).expect("link");
    project::load(folder.path()).expect("valid");
}

/// They are read before the user has agreed to anything, like SQL.
#[cfg(unix)]
#[test]
fn no_file_that_is_read_early_can_be_a_link_out_of_the_project() {
    let elsewhere = tempfile::tempdir().expect("folder");
    let folder = tempfile::tempdir().expect("folder");
    let files = [
        (
            "cakrawala.toml",
            format!("{HEADER}[nodes.x]\ncode = \"nodes/a.py\"\n"),
        ),
        ("pyproject.toml", "[project]\nname = \"a\"\n".to_owned()),
        ("nodes/a.py", "def a():\n    pass\n".to_owned()),
        ("uv.lock", String::new()),
    ];
    std::fs::create_dir(folder.path().join("nodes")).expect("create");
    for (path, content) in &files {
        std::fs::write(folder.path().join(path), content).expect("write");
    }
    project::load(folder.path()).expect("valid");
    let end = "is a link to a file outside the project; copy the file into the project";
    for (path, expected) in [
        ("cakrawala.toml", format!("cakrawala.toml: this {end}")),
        ("pyproject.toml", format!("pyproject.toml: this {end}")),
        (
            "nodes/a.py",
            format!("cakrawala.toml:4: node `x`: `nodes/a.py` {end}"),
        ),
    ] {
        let (own, other) = (folder.path().join(path), elsewhere.path().join("file"));
        std::fs::rename(&own, &other).expect("move");
        std::os::unix::fs::symlink(&other, &own).expect("link");
        let found = project::load(folder.path()).expect_err("a problem");
        let found: Vec<String> = found.iter().map(ToString::to_string).collect();
        assert_eq!(found, [expected]);
        std::fs::remove_file(&own).expect("remove");
        std::fs::rename(&other, &own).expect("move");
    }
    let link = folder.path().join("cakrawala.toml");
    std::fs::rename(&link, elsewhere.path().join("file")).expect("move");
    std::os::unix::fs::symlink(elsewhere.path().join("file"), &link).expect("link");
    assert_eq!(project::location(folder.path(), "x"), None);
}

#[test]
fn web_addresses_are_accepted_without_being_opened() {
    let manifest =
        format!("{HEADER}[nodes.a]\ndata = \"https://example.invalid/a.parquet?token=1\"\n");
    assert_eq!(load(&manifest, &[]).expect("valid").nodes.len(), 1);
}

/// On Windows, only looking at such a path already contacts that computer.
#[test]
fn data_on_another_computer_is_refused() {
    for path in ["//server/share/t.csv", r"\\server\share\t.csv"] {
        assert_eq!(
            problems(&format!("[nodes.t]\ndata = '{path}'\n"), &[]),
            [format!(
                "cakrawala.toml:4: node `t`: `{path}` is on another computer, which is not supported"
            )]
        );
    }
}

/// The question about a step says where such a path leads, so it is looked at before anyone
/// can say no.
#[test]
fn nothing_on_another_computer_can_be_allowed() {
    for path in [
        "//evil.example/share",
        "///evil.example/share",
        r"/\evil.example\share",
        "~///evil.example/share",
        r"~/\\evil.example\share",
        "//?/UNC/evil.example/share",
    ] {
        let nodes = format!("[nodes.x]\nrun = [\"echo\"]\ngives = \"txt\"\nallow = ['{path}']\n");
        assert_eq!(
            problems(&nodes, &[]),
            [format!(
                "cakrawala.toml:7: `{path}` in `allow` of node `x` is on another computer, which is not supported"
            )]
        );
    }
}

#[test]
fn a_newer_format_is_refused() {
    let found = load("[project]\nname = \"demo\"\nformat = 2\n", &[]).expect_err("too new");
    assert_eq!(
        found,
        ["cakrawala.toml:3: this version of Cakrawala reads `format = 1` only"]
    );
}

#[test]
fn broken_toml_gives_a_line() {
    let found = load("[project]\nname = \"demo\nformat = 1\n", &[]).expect_err("broken");
    assert!(found[0].starts_with("cakrawala.toml:2: "), "{}", found[0]);
}

#[test]
fn windows_line_endings_keep_line_numbers_right() {
    let manifest = format!("{HEADER}[nodes.a]\ndata = \"gone.csv\"\n").replace('\n', "\r\n");
    let found = load(&manifest, &[]).expect_err("missing file");
    assert_eq!(
        found,
        ["cakrawala.toml:4: node `a`: there is no file or folder `gone.csv`"]
    );
}

const RUN: &str = "[nodes.reads]\ndata = \"reads/\"\n[nodes.t]\ndata = \"t.csv\"\n";
const RUN_FILES: &[(&str, &str)] = &[
    ("reads/a.fastq", "x"),
    ("t.csv", "a\n1\n"),
    ("trim.sh", ""),
    ("q.sql", "SELECT * FROM stats"),
    ("one.sql", "SELECT 1"),
];

fn run_problems(nodes: &str) -> Vec<String> {
    problems(&format!("{RUN}{nodes}"), RUN_FILES)
}

#[test]
fn every_input_setting_and_result_can_be_wired_by_name() {
    let manifest = format!(
        "{HEADER}{RUN}\
         [nodes.best]\nrun = [\"tune\"]\ngives = \"value\"\n\
         [nodes.trim]\nrun = [\"bash\", \"trim.sh\", \"{{from}}\", \"{{q}}\", \"-n{{n}}\", \"{{clean}}\", \"{{report}}\"]\n\
         inputs = {{ from = \"reads\", q = \"best\" }}\nsettings = {{ n = 1e-5 }}\n\
         gives = {{ clean = \"fastq.gz\", report = \"csv\" }}\nuses = [\"trim.sh\"]\nreuse = false\n\
         [nodes.sum]\ncode = \"q.sql\"\ninputs = {{ stats = \"trim.report\" }}\nafter = [\"t\"]\n"
    );
    let project = load(&manifest, RUN_FILES).expect("valid");
    let trim = project
        .nodes
        .iter()
        .find(|node| node.name == "trim")
        .expect("trim");
    let Kind::Command(command) = &trim.kind else {
        panic!("{trim:?}");
    };
    assert_eq!(command.settings["n"].text, "1e-5");
    assert!(!command.reuse);
    let sum = project.nodes.last().expect("a node");
    let (output, kind) = project.source(&sum.inputs[0]);
    assert_eq!((output, kind.is_table()), ("report", true));
}

#[test]
fn mistakes_in_a_command_say_what_to_write() {
    let found = run_problems(
        "[nodes.a]\nrun = [\"x\", \"{reads}\", \"{tyop}\"]\ninputs = [\"reads\"]\nsettings = { n = 1 }\ngives = \"csv\"\n\
         [nodes.b]\nrun = \"x y\"\ngives = \"csv\"\n\
         [nodes.c]\nrun = [\"x\"]\n\
         [nodes.d]\nrun = [\"x\"]\ngives = \"../csv\"\n\
         [nodes.e]\nrun = [\"{t}\"]\ninputs = [\"t\"]\ngives = \"csv\"\n\
         [nodes.f]\nrun = [\"x\"]\ninputs = [\"t\", \"reads\"]\ngives = { p = \"csv\", q = \"folder\" }\n\
         [nodes.g]\nrun = [\"x\", \"{t}\"]\ninputs = [\"t\"]\nsettings = { t = 1 }\ngives = \"csv\"\n\
         [nodes.h]\ncode = \"one.sql\"\ngives = \"csv\"\n\
         [nodes.i]\nrun = [\"../x\"]\nuses = [\"./\", \"gone\"]\ngives = \"csv\"\n",
    );
    assert_eq!(
        found,
        [
            "cakrawala.toml:9: node `a` has no input, setting or result called `tyop`; for the plain text write `{{tyop}}`",
            "cakrawala.toml:9: node `a` never uses the setting `n`",
            "cakrawala.toml:14: `run` of node `b` must be a list of texts, like `[\"python3\", \"clean.py\"]`",
            "cakrawala.toml:17: node `c` needs `gives`, the type of its result, such as `csv`",
            "cakrawala.toml:20: `../csv` is not a type: use `folder`, `value`, `choice`, or a file ending in lowercase, such as `csv` or `fastq.gz`",
            "cakrawala.toml:22: node `e`: the program cannot be `{t}`",
            "cakrawala.toml:26: `run` of node `f` does not mention `{p}` and `{q}`, and only one can be what the program prints",
            "cakrawala.toml:26: `run` of node `f` does not mention `{t}` and `{reads}`, and only one can arrive on standard input",
            "cakrawala.toml:26: node `f` gives a folder, so `run` must mention `{q}`",
            "cakrawala.toml:30: node `g` uses the name `t` twice: inputs, settings and results share their names",
            "cakrawala.toml:36: `gives` of node `h` can only be `\"choice\"`, because SQL gives a table otherwise",
            "cakrawala.toml:37: node `i`: `../x` must be a path inside the project, written with `/`",
            "cakrawala.toml:37: node `i`: `uses` cannot be the whole project",
            "cakrawala.toml:37: node `i`: there is no file or folder `gone`",
        ]
    );
}

#[test]
fn a_wire_has_to_fit_at_both_ends() {
    let two =
        "[nodes.two]\nrun = [\"x\", \"{a}\", \"{b}\"]\ngives = { a = \"csv\", b = \"png\" }\n";
    let found = run_problems(&format!(
        "{two}\
         [nodes.a]\ncode = \"q.sql\"\ninputs = {{ stats = \"two\" }}\n\
         [nodes.b]\ncode = \"q.sql\"\ninputs = {{ stats = \"two.c\" }}\n\
         [nodes.c]\ncode = \"q.sql\"\ninputs = {{ stats = \"two.b\" }}\n\
         [nodes.d]\nrun = [\"x\"]\ninputs = [\"reads\"]\ngives = \"csv\"\n\
         [nodes.e]\nrun = [\"x\", \"{{b.csv}}\", \"{{t.xlsx}}\"]\ninputs = [\"two.b\", \"t\"]\ngives = \"csv\"\n\
         [nodes.f]\nrun = [\"x\", \"{{far}}\"]\ninputs = [\"far\"]\ngives = \"csv\"\nafter = [\"ghost\"]\n\
         [nodes.far]\ndata = \"https://example.invalid/a.csv\"\n"
    ));
    assert_eq!(
        found,
        [
            "cakrawala.toml:13: node `a` needs one result of `two`, which gives several: write `two.a` or `two.b`",
            "cakrawala.toml:16: node `b` needs `two.c`, which does not exist: write `two.a` or `two.b`",
            "cakrawala.toml:19: node `c` reads `stats` as a table, but it is a `png` file",
            "cakrawala.toml:22: node `d` takes the folder `reads`, so `run` must mention `{reads}`",
            "cakrawala.toml:26: node `e` asks for `{b.csv}`, but `b` is a `png` file and not a table",
            "cakrawala.toml:26: node `e` asks for `{t.xlsx}`: a table can be `csv` or `parquet`",
            "cakrawala.toml:30: node `f` cannot read the web address of `far`; download it with a `run` step first",
            "cakrawala.toml:32: node `f` waits for `ghost`, but no node has that name",
        ]
    );
}

#[test]
fn data_cannot_be_the_folder_around_the_project() {
    let found = problems("[nodes.a]\ndata = \"./\"\n", &[]);
    assert_eq!(
        found,
        ["cakrawala.toml:4: node `a`: `./` contains the project itself"]
    );
}

/// It has the results of all steps, and changes while they run.
#[test]
fn data_cannot_be_what_cakrawala_saved() {
    let folder = tempfile::tempdir().expect("temporary folder");
    let folder = folder.path();
    fs::create_dir_all(folder.join(".cakrawala/results/b")).expect("create");
    fs::create_dir_all(folder.join("data")).expect("create");
    fs::write(folder.join(".cakrawala/results/a.csv"), "a\n1\n").expect("write");
    let check = |location: &str| {
        let manifest = format!("{HEADER}[nodes.a]\ndata = \"{location}\"\n");
        fs::write(folder.join("cakrawala.toml"), manifest).expect("write");
        let expected = format!(
            "cakrawala.toml:4: node `a`: `{location}` leads into `.cakrawala`, where Cakrawala keeps what it saved: use the step that made it as an input"
        );
        assert_eq!(load_folder(folder).expect_err(location), [expected]);
    };
    for location in [
        ".cakrawala/",
        ".cakrawala/results/",
        "data/../.cakrawala/results/b/",
        ".cakrawala/results/a.csv",
    ] {
        check(location);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink("../.cakrawala/results/a.csv", folder.join("data/a.csv")).expect("link");
        symlink(".cakrawala/results", folder.join("kept")).expect("link");
        for location in ["data/", "data/a.csv", "kept/", "kept/b/"] {
            check(location);
        }
        // The folder of ours can be a link too, and then this is around it.
        let elsewhere = tempfile::tempdir().expect("temporary folder");
        let ours = elsewhere.path().join("in/ours");
        fs::create_dir_all(elsewhere.path().join("in")).expect("create");
        fs::rename(folder.join(".cakrawala"), &ours).expect("move");
        symlink(&ours, folder.join(".cakrawala")).expect("link");
        check(&format!("{}/", elsewhere.path().display()));
    }
}

#[test]
fn a_step_can_run_once_for_each_file_of_a_folder() {
    let step = |each: &str, gives: &str| {
        format!(
            "[nodes.a]\nrun = [\"x\", \"{{reads}}\", \"{{t}}\"]\ninputs = [\"reads\", \"t\"]\n\
             for_each = \"{each}\"\ngives = \"{gives}\"\n\
             [nodes.b]\ncode = \"q.sql\"\ninputs = {{ stats = \"a\" }}\n"
        )
    };
    for gives in ["csv", "parquet", "value"] {
        let manifest = format!("{HEADER}{RUN}{}", step("reads", gives));
        load(&manifest, RUN_FILES).expect("many tables or values become one table");
    }
    assert_eq!(
        run_problems(&step("reads", "png")),
        ["cakrawala.toml:15: node `b` reads `stats` as a table, but it is a folder"]
    );
    assert_eq!(
        run_problems(&step("t", "csv")),
        [
            "cakrawala.toml:10: node `a` runs for each file in `t`, so that must be a folder, but it is a `csv` file"
        ]
    );
    assert_eq!(
        run_problems(&step("tyop", "csv")),
        ["cakrawala.toml:11: `for_each` of node `a` must be one of its inputs, but `tyop` is not"]
    );
}

#[test]
fn at_once_is_a_number_of_files() {
    let step = |more: &str| {
        format!(
            "[nodes.a]\nrun = [\"x\", \"{{reads}}\"]\ninputs = [\"reads\"]\ngives = \"csv\"\n{more}\n"
        )
    };
    load(
        &format!("{HEADER}{RUN}{}", step("for_each = \"reads\"\nat_once = 2")),
        RUN_FILES,
    )
    .expect("valid");
    assert_eq!(
        run_problems(&step("at_once = 2")),
        ["cakrawala.toml:12: node `a` has `at_once`, which needs `for_each`"]
    );
    for wrong in ["0", "-1", "1.5", "\"2\""] {
        assert_eq!(
            run_problems(&step(&format!("for_each = \"reads\"\nat_once = {wrong}"))),
            ["cakrawala.toml:13: `at_once` of node `a` must be a whole number, 1 or more"]
        );
    }
}

#[test]
fn only_sql_can_choose_whether_to_save() {
    assert_eq!(
        problems(
            "[nodes.t]\ndata = \"t.csv\"\nsave = true\n\
             [nodes.a]\ncode = \"a.sql\"\nsave = \"yes\"\n\
             [nodes.b]\nrun = [\"x\"]\ngives = \"csv\"\nsave = true\n",
            &[("t.csv", "a\n1\n"), ("a.sql", "SELECT 1")],
        ),
        [
            "cakrawala.toml:6: node `t` has `save`, which only SQL files can use",
            "cakrawala.toml:9: `save` must be `true` or `false`",
            "cakrawala.toml:13: node `b` has `save`, which only SQL files can use"
        ]
    );
}

/// Only if they come from a data file. A step that names its columns has
/// already made the choice.
#[test]
fn python_that_gets_every_column_is_a_warning() {
    let warnings = |a: &str, b: &str| {
        let nodes = "[nodes.t]\ndata = \"t.csv\"\n\
             [nodes.a]\ncode = \"a.sql\"\ninputs = { rows = \"t\" }\n\
             [nodes.b]\ncode = \"b.sql\"\ninputs = [\"a\"]\n\
             [nodes.p]\ncode = \"p.py\"\ninputs = [\"b\"]\n\
             [nodes.q]\ncode = \"p.py\"\ninputs = [\"b\"]\n";
        let files = [
            ("t.csv", "x\n1\n"),
            ("a.sql", a),
            ("b.sql", b),
            ("p.py", "def run(b): return b\n"),
            ("pyproject.toml", ""),
            ("uv.lock", ""),
        ];
        let project = load(&format!("{HEADER}{nodes}"), &files).expect("a valid project");
        let warnings = project.warnings.iter().map(ToString::to_string);
        warnings.collect::<Vec<_>>()
    };
    assert_eq!(
        warnings("FROM rows", "SELECT\n  *\nFROM a"),
        [
            "b.sql:2: warning: `SELECT *` gives every column to the Python steps `p` and `q`;\n\
             name the ones it uses, and the rest is left out"
        ]
    );
    assert_eq!(warnings("SELECT x FROM rows", "FROM a"), [""; 0]);
    assert_eq!(warnings("FROM rows", "SELECT x FROM a"), [""; 0]);
}

#[test]
fn a_missing_file_for_several_python_steps_is_one_problem() {
    let steps = |names: &[&str]| {
        let step = |name: &&str| format!("[nodes.{name}]\ncode = \"a.py\"\n");
        names.iter().map(step).collect::<String>()
    };
    let code = ("a.py", "def run(): pass\n");
    let packages = ("pyproject.toml", "[project]\nname = \"x\"\n");
    let two = steps(&["forecast", "chart"]);
    assert_eq!(
        problems(&two, &[code]),
        [
            "pyproject.toml: is missing. It lists the packages for `chart` and `forecast`: run `uv init --bare` and then for example `uv add polars`"
        ]
    );
    for (steps, expected) in [
        (two, "`chart` and `forecast`"),
        (steps(&["c", "b", "a"]), "`a`, `b` and `c`"),
        (
            steps(&["e", "d", "c", "b", "a"]),
            "`a`, `b`, `c` and 2 more steps",
        ),
    ] {
        assert_eq!(
            problems(&steps, &[code, packages]),
            [format!(
                "uv.lock: is missing. It has the exact package versions for {expected}: run `uv lock`"
            )]
        );
    }
}

/// Making a new one would not help then, or would lose what is in it.
#[test]
fn a_file_with_packages_that_cannot_be_read_is_not_missing() {
    let load = |prepare: &dyn Fn(&Path)| {
        let folder = tempfile::tempdir().expect("a folder");
        let write = |name: &str, text: &str| {
            std::fs::write(folder.path().join(name), text).expect("write");
        };
        write(
            "cakrawala.toml",
            &format!("{HEADER}[nodes.a]\ncode = \"a.py\"\n"),
        );
        write("a.py", "def run(): pass\n");
        write("pyproject.toml", "[project]\nname = \"x\"\n");
        write("uv.lock", "");
        prepare(folder.path());
        match project::load(folder.path()) {
            Ok(_) => Vec::new(),
            Err(problems) => problems.iter().map(ToString::to_string).collect(),
        }
    };
    assert_eq!(load(&|_| ()), Vec::<String>::new());
    for name in ["pyproject.toml", "uv.lock"] {
        let not_text = load(&|folder| {
            std::fs::write(folder.join(name), b"name = \"caf\xe9\"\n").expect("write");
        });
        let expected = format!("{name}: cannot be read: it is not UTF-8 text");
        assert_eq!(not_text, [expected]);
        let is_folder = load(&|folder| {
            std::fs::remove_file(folder.join(name)).expect("remove");
            std::fs::create_dir(folder.join(name)).expect("a folder");
        });
        let expected = format!("{name}: cannot be read: it is not a file");
        assert_eq!(is_folder, [expected]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let is_closed = load(&|folder| {
                let nobody = std::fs::Permissions::from_mode(0o000);
                std::fs::set_permissions(folder.join(name), nobody).expect("close it");
            });
            // Root can read everything.
            if let Some(problem) = is_closed.first() {
                let start = format!("{name}: cannot be read: ");
                assert!(problem.starts_with(&start), "{problem}");
                assert!(!problem.contains("uv "), "{problem}");
            }
        }
    }
}

#[test]
fn a_python_step_needs_its_packages_written_down() {
    let step = "[nodes.a]\ncode = \"a.py\"\npackages = \"charts\"\n";
    let code = ("a.py", "def run(): pass\n");
    let packages = "[project]\nname = \"x\"\n[dependency-groups]\ncharts = []\n";
    let lock = ("uv.lock", "");
    assert_eq!(
        problems(step, &[code]),
        [
            "pyproject.toml: is missing. It lists the packages for `a`: run `uv init --bare` and then for example `uv add polars`"
        ]
    );
    assert_eq!(
        problems(step, &[code, ("pyproject.toml", packages)]),
        ["uv.lock: is missing. It has the exact package versions for `a`: run `uv lock`"]
    );
    assert_eq!(
        problems(
            step,
            &[code, ("pyproject.toml", "[project]\nname = \"x\"\n"), lock]
        ),
        [
            "pyproject.toml: node `a` asks for the packages `charts`, but `[dependency-groups]` has no `charts`"
        ]
    );
    let good = &[code, ("pyproject.toml", packages), lock];
    load(&format!("{HEADER}{step}"), good).expect("a valid project");
    // uv sees these as the same name.
    let spelled = step.replace("charts", "My-Charts");
    let packages = packages.replace("charts", "my__charts");
    let same = &[code, ("pyproject.toml", &packages[..]), lock];
    load(&format!("{HEADER}{spelled}"), same).expect("a valid project");
    assert_eq!(
        problems(
            "[nodes.a]\ncode = \"a.py\"\nsettings = { lambda = 1 }\n\
             [nodes.b]\nrun = [\"x\"]\ngives = \"csv\"\npackages = \"charts\"\n",
            good
        ),
        [
            "cakrawala.toml:4: node `a` cannot use the name `lambda`: Python reserves the word",
            "cakrawala.toml:10: node `b` has `packages`, which only Python files can use"
        ]
    );
}

const ASK: (&str, &str) = ("ask.sql", "SELECT true");
const ONE: (&str, &str) = ("one.sql", "SELECT 1 AS n");
const TWO: (&str, &str) = ("two.sql", "SELECT n FROM a UNION ALL SELECT n FROM b");
const EITHER: (&str, &str) = ("either.sql", "SELECT n FROM found");

/// The choice `ask` with the branches `a` and `b`, and more.
fn branches(more: &str) -> String {
    format!(
        "[nodes.ask]\ncode = \"ask.sql\"\ngives = \"choice\"\n\
         [nodes.a]\ncode = \"one.sql\"\nafter = [\"ask.yes\"]\n\
         [nodes.b]\ncode = \"one.sql\"\nafter = [\"ask.no\"]\n{more}"
    )
}

#[test]
fn branches_can_meet_again() {
    let nodes = branches(
        "[nodes.x]\ncode = \"either.sql\"\ninputs = { found = [\"a\", \"b\"] }\n\
         [nodes.always]\ncode = \"one.sql\"\nafter = [\"ask\"]\n\
         [nodes.y]\ncode = \"either.sql\"\ninputs = { found = [\"always\", \"b\"] }\nafter = [\"ask.yes\"]\n",
    );
    let project = load(&format!("{HEADER}{nodes}"), &[ASK, ONE, EITHER]).expect("a valid project");
    assert_eq!(project.depth, 3);
}

#[test]
fn steps_that_cannot_work_with_any_answer_are_found() {
    let files = [ASK, ONE, TWO, EITHER, ("x.csv", "n\n1\n")];
    for (more, expected) in [
        (
            // Once, and not again for what comes after it.
            "[nodes.x]\ncode = \"two.sql\"\ninputs = [\"a\", \"b\"]\n\
             [nodes.y]\ncode = \"one.sql\"\nafter = [\"x\"]\n\
             [nodes.z]\ncode = \"either.sql\"\ninputs = { found = \"x\" }\n",
            "cakrawala.toml:13: node `x` can never run: it needs `ask` to say both yes and no; to take the result of the one that ran, write `{ a = [\"a\", \"b\"] }`",
        ),
        (
            "[nodes.x]\ncode = \"one.sql\"\nafter = [\"ask.yes\", \"ask.no\"]\n",
            "cakrawala.toml:13: node `x` can never run: it needs `ask` to say both yes and no",
        ),
        (
            "[nodes.c]\ncode = \"one.sql\"\n\
             [nodes.x]\ncode = \"either.sql\"\ninputs = { found = [\n  \"a\",\n  \"c\"] }\n",
            "cakrawala.toml:19: `x` gets `found` twice: `a` and `c` can both run",
        ),
        (
            "[nodes.data]\ndata = \"x.csv\"\n\
             [nodes.x]\ncode = \"either.sql\"\ninputs = { found = [\"data\", \"b\"] }\n",
            "cakrawala.toml:17: `x` gets `found` twice: `data` and `b` can both run",
        ),
    ] {
        assert_eq!(problems(&branches(more), &files), [expected]);
    }
}

#[test]
fn choices_are_written_in_one_way() {
    let nodes = branches(
        "[nodes.c]\ncode = \"one.sql\"\nafter = [\"ask.maybe\"]\n\
         [nodes.d]\ncode = \"one.sql\"\ngives = \"csv\"\n\
         [nodes.e]\nrun = [\"echo\", \"{x}\"]\ngives = { x = \"choice\" }\n\
         [nodes.f]\nrun = [\"echo\", \"{t}\"]\ninputs = [\"t\"]\nfor_each = \"t\"\ngives = \"choice\"\n\
         [nodes.g]\ncode = \"either.sql\"\ninputs = { found = [] }\n\
         [nodes.h]\ncode = \"either.sql\"\ninputs = { found = [\"a\", \"a\", 1] }\n\
         [nodes.i]\nrun = [\"echo\", \"{log}\"]\ngives = { log = \"txt\", output = \"choice\" }\n",
    );
    assert_eq!(
        problems(&nodes, &[ASK, ONE, EITHER]),
        [
            "cakrawala.toml:15: node `c` waits for `ask.maybe`: write `ask`, or `ask.yes` or `ask.no` for one answer",
            "cakrawala.toml:18: `gives` of node `d` can only be `\"choice\"`, because SQL gives a table otherwise",
            "cakrawala.toml:21: a choice is the only result of a step: write `gives = \"choice\"` in node `e`",
            "cakrawala.toml:23: node `f` runs once for each file, so it cannot give one yes or no",
            "cakrawala.toml:29: input `found` of node `g` is empty",
            "cakrawala.toml:32: input `found` of node `h` lists `a` twice",
            "cakrawala.toml:32: the sources of input `found` of node `h` must be node names in quotes",
            "cakrawala.toml:35: a choice is the only result of a step: write `gives = \"choice\"` in node `i`",
            "either.sql:1: reads `found`, which is not in the inputs of node `g` (cakrawala.toml:27)",
        ]
    );
}

#[test]
fn a_choice_is_not_a_result_to_read() {
    let nodes = branches(
        "[nodes.x]\ncode = \"either.sql\"\ninputs = { found = \"ask\" }\n\
         [nodes.y]\ncode = \"one.sql\"\nafter = [\"a.yes\"]\n\
         [nodes.text]\nrun = [\"echo\"]\ngives = \"value\"\nafter = [\"ask.no\"]\n\
         [nodes.z]\nrun = [\"echo\", \"{t}\"]\ninputs = { t = [\"a\", \"text\"] }\ngives = \"txt\"\n",
    );
    assert_eq!(
        problems(&nodes, &[ASK, ONE, EITHER]),
        [
            "cakrawala.toml:15: node `x` cannot read `ask`, because that is a choice: write `after = [\"ask.yes\"]` or `after = [\"ask.no\"]`",
            "cakrawala.toml:18: node `y` waits for `a.yes`, but that is not a choice; one has `gives = \"choice\"`",
            "cakrawala.toml:25: input `t` of node `z` can be a table or a value: every source has to give the same",
        ]
    );
}

#[test]
fn a_mistake_in_a_name_is_reported_once() {
    let nodes = branches(
        "[nodes.x]\ncode = \"either.sql\"\ninputs = { select = [\"a\", \"b\"] }\n\
         [nodes.y]\ncode = \"y.py\"\ninputs = { from = [\"a\", \"b\"] }\n",
    );
    let found = problems(&nodes, &[ASK, ONE, EITHER]);
    for word in ["SQL reserves the word", "Python reserves the word"] {
        let times = found.iter().filter(|found| found.contains(word)).count();
        assert_eq!(times, 1, "{found:?}");
    }
}

const SHOP: &str = "[connections.shop]\ntype = \"clickhouse\"\n";

/// A step in the database `shop`. Its SQL is in `NAME.sql`.
fn step(name: &str, more: &str) -> String {
    format!("[nodes.{name}]\ncode = \"{name}.sql\"\nconnection = \"shop\"\n{more}")
}

#[test]
fn the_example_with_a_database_loads() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/targets");
    let project = load_folder(&folder).expect("the example should be valid");
    let names: Vec<&str> = project.nodes.iter().map(|node| &node.name[..]).collect();
    assert_eq!(
        names,
        ["daily_sales", "best_days", "targets", "against_target"]
    );
    assert_eq!(project.connections["shop"], Brand::ClickHouse);
    assert!(project.warnings.is_empty(), "{:?}", project.warnings);
    // DuckDB would have refused this SQL, and does not get to see it.
    assert!(
        project.remote_code["best_days"]
            .text
            .contains("LIMIT 1 BY shop_id")
    );
    assert!(!project.code.contains_key("best_days"));
    // The database gets both as one query.
    assert_eq!(project.runs_inside("daily_sales"), ["best_days"]);
    for name in &names[1..] {
        assert!(project.runs_inside(name).is_empty(), "{name}");
    }
}

#[test]
fn a_database_step_says_how_long_its_result_is_good() {
    let reuse = |brand: &str, line: &str| {
        let manifest = format!(
            "{HEADER}[connections.shop]\ntype = \"{brand}\"\n{}",
            step("a", line)
        );
        let project = load(&manifest, &[("a.sql", "SELECT 1\r\nFROM t")]).expect("valid");
        assert_eq!(project.connections["shop"].word(), brand);
        assert_eq!(project.remote_code["a"].text, "SELECT 1\nFROM t");
        let Kind::Remote(remote) = &project.nodes[0].kind else {
            panic!("{:?}", project.nodes);
        };
        assert_eq!(
            (&remote.path[..], &remote.connection[..]),
            ("a.sql", "shop")
        );
        assert!(!remote.choice);
        remote.reuse
    };
    for (line, expected) in [
        ("", Reuse::Never),
        ("reuse = false", Reuse::Never),
        ("reuse = true", Reuse::Always),
        ("reuse = \"1 day\"", Reuse::For(Duration::from_secs(86400))),
    ] {
        assert_eq!(reuse("clickhouse", line), expected, "{line}");
        assert_eq!(reuse("postgres", line), expected, "{line}");
    }
}

#[test]
fn reuse_says_what_it_can_be() {
    let found = problems(
        &[
            SHOP,
            &step("a", "reuse = \"often\"\n"),
            &step("b", "reuse = 1\n"),
            &step("c", "reuse = \"0 days\"\n"),
            "[nodes.d]\nrun = [\"x\"]\ngives = \"csv\"\nreuse = \"1 day\"\n",
            "[nodes.e]\ncode = \"a.sql\"\nreuse = true\n",
        ]
        .concat(),
        &[
            ("a.sql", "SELECT 1"),
            ("b.sql", "SELECT 1"),
            ("c.sql", "SELECT 1"),
        ],
    );
    assert!(
        found[0].starts_with("cakrawala.toml:9: `reuse` of node `a` "),
        "{found:?}"
    );
    assert_eq!(
        found[1..],
        [
            "cakrawala.toml:13: `reuse` of node `b` must be `true`, `false` or a time such as `\"1 day\"`",
            "cakrawala.toml:17: `reuse` of node `c` is no time at all: write `false`",
            "cakrawala.toml:21: `reuse` of node `d` must be `true` or `false`; a time works only for SQL with a `connection`",
            "cakrawala.toml:24: node `e` has `reuse`, which needs `run`, a Python file, or SQL with a `connection`",
        ]
    );
}

/// The message may end up in a log or on a screen that others see.
#[test]
fn a_login_in_the_project_is_refused_and_not_repeated() {
    let keys = [
        "address", "host", "port", "user", "password", "database", "token", "url", "Password",
    ];
    for key in keys {
        assert_eq!(
            problems(&format!("{SHOP}{key} = \"hunter2\"\n"), &[]),
            [format!(
                "cakrawala.toml:6: `{key}` of connection `shop` does not belong in a project: take it out, and run `cakrawala connect shop` to keep it in your own folder"
            )]
        );
    }
    for nodes in [
        "[connections]\nshop = \"hunter2\"\n",
        "[connections.\"u:hunter2@db\"]\ntype = \"postgres\"\n",
        "[connections.shop]\ntype = \"postgres://u:hunter2@db\"\n",
        "[connections.shop]\ntype = \"postgres\"\nsize = \"hunter2\"\n",
        "[connections.shop]\ntype = \"postgres\"\n\"postgres://u:hunter2@db\" = true\n",
        "[nodes.a]\ncode = \"a.sql\"\nconnection = \"postgres://u:hunter2@db\"\n",
    ] {
        let found = problems(nodes, &[("a.sql", "SELECT 1")]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(!found[0].contains("hunter2"), "{found:?}");
    }
    let found =
        load(&format!("connections = \"hunter2\"\n{HEADER}"), &[]).expect_err("not a table");
    assert_eq!(
        found,
        [
            "cakrawala.toml:1: `connections` must be written like `[connections.shop]`, with a name for each database"
        ]
    );
}

#[test]
fn mistakes_in_a_connection_say_what_to_write() {
    let found = problems(
        "[connections.Shop]\ntype = \"postgres\"\n\
         [connections.a]\ntype = \"postgresql\"\n\
         [connections.b]\n\
         [connections.c]\ntype = \"postgres\"\ncolour = 1\n\
         [connections]\nd = 1\n\
         [nodes.x]\ncode = \"x.sql\"\nconnection = \"gone\"\n\
         [nodes.y]\ncode = \"x.sql\"\nconnection = \"No Name\"\n\
         [nodes.z]\ncode = \"x.sql\"\nconnection = \"a\"\n",
        &[("x.sql", "SELECT 1")],
    );
    assert_eq!(
        found,
        [
            "cakrawala.toml:4: this cannot be the name of a connection: use lowercase letters, digits and `_`, starting with a letter",
            "cakrawala.toml:7: `type` of connection `a` must be `clickhouse` or `postgres`, in quotes",
            "cakrawala.toml:8: connection `b` needs a `type`: `clickhouse` or `postgres`",
            "cakrawala.toml:11: unknown setting `colour` in connection `c`; expected `type`",
            "cakrawala.toml:13: connection `d` must be written as `[connections.d]` with a `type` below it",
            "cakrawala.toml:16: node `x` needs the connection `gone`, which this file does not have: add `[connections.gone]`, and below it `type = \"clickhouse\"` or `type = \"postgres\"`",
            "cakrawala.toml:19: `connection` of node `y` must be the name of an entry such as `[connections.shop]`",
        ]
    );
}

#[test]
fn only_sql_runs_in_a_database_and_it_saves_nothing_there() {
    let end = "so it cannot have a `connection`: let a SQL step with `connection` get the data, and use that step as an input";
    let found = problems(
        &[
            SHOP,
            "[nodes.t]\ndata = \"t.csv\"\nconnection = \"shop\"\n\
             [nodes.p]\ncode = \"p.py\"\nconnection = \"shop\"\n\
             [nodes.r]\nrun = [\"x\"]\ngives = \"csv\"\nconnection = \"shop\"\n",
            &step("a", "save = true\n"),
            &step("b", "gives = \"csv\"\nat_once = 2\n"),
        ]
        .concat(),
        &[
            ("t.csv", "a\n1\n"),
            ("p.py", ""),
            ("pyproject.toml", ""),
            ("uv.lock", ""),
            ("a.sql", "SELECT 1"),
            ("b.sql", "SELECT 1"),
        ],
    );
    assert_eq!(
        found,
        [
            format!("cakrawala.toml:8: node `t` is data that this computer reads, {end}"),
            format!("cakrawala.toml:11: node `p` is Python, which runs on this computer, {end}"),
            format!("cakrawala.toml:15: node `r` is a program on this computer, {end}"),
            "cakrawala.toml:19: node `a` cannot have `save` together with `connection`: Cakrawala only reads from a database, so it cannot keep a result there for the next steps".to_owned(),
            "cakrawala.toml:23: `gives` of node `b` can only be `\"choice\"`, because SQL gives a table otherwise".to_owned(),
            "cakrawala.toml:24: node `b` has `at_once`, which needs `run` or a Python file".to_owned(),
        ]
    );
}

#[test]
fn a_connection_that_nobody_uses_is_a_warning() {
    let manifest = format!("{HEADER}{SHOP}[nodes.a]\ncode = \"a.sql\"\n");
    let project = load(&manifest, &[("a.sql", "SELECT 1 AS n")]).expect("valid");
    let warnings: Vec<String> = project.warnings.iter().map(ToString::to_string).collect();
    assert_eq!(
        warnings,
        [
            "cakrawala.toml:4: warning: no step uses the connection `shop`;\na SQL step runs there with `connection = \"shop\"`"
        ]
    );
}

#[test]
fn a_database_step_cannot_upload_anything() {
    let found = problems(
        &[
            SHOP,
            "[connections.other]\ntype = \"postgres\"\n\
             [nodes.t]\ndata = \"t.csv\"\n\
             [nodes.here]\ncode = \"here.sql\"\n\
             [nodes.there]\ncode = \"there.sql\"\nconnection = \"other\"\n",
            &step(
                "a",
                "inputs = [\n\"t\",\n\"here\",\n\"there\",\n\"orders\"]\n",
            ),
        ]
        .concat(),
        &[
            ("t.csv", "n\n1\n"),
            ("here.sql", "SELECT 1 AS n"),
            ("there.sql", "SELECT 1 AS n"),
            ("a.sql", "SELECT * FROM t, here, there, orders"),
        ],
    );
    let end = "because that would upload it to the database `shop`: join them in a step without `connection`, which runs on this computer and can read both";
    assert_eq!(
        found,
        [
            format!("cakrawala.toml:19: node `a` cannot read `t`, {end}"),
            format!("cakrawala.toml:20: node `a` cannot read `here`, {end}"),
            format!(
                "cakrawala.toml:21: node `a` cannot read `there` from the database `other`, {end}"
            ),
            "cakrawala.toml:22: node `a` needs `orders`, but no node has that name; tables of the database do not have to be listed".to_owned(),
        ]
    );
}

#[test]
fn the_sql_for_a_database_has_to_read_its_inputs() {
    let nodes = |brand: &str| {
        [
            &SHOP.replace("clickhouse", brand),
            &step("sales", ""),
            &step("b", "inputs = [\"sales\"]\n")[..],
            &step("c", "inputs = [\"sales\"]\n"),
        ]
        .concat()
    };
    let files = [
        ("sales.sql", "SELECT * FROM orders"),
        ("b.sql", "SELECT 'sales' FROM orders"),
        ("c.sql", "SELECT * FROM Sales"),
    ];
    let unread = "cakrawala.toml:12: node `b` lists the input `sales`, but b.sql never reads it";
    assert_eq!(
        problems(&nodes("clickhouse"), &files),
        [
            unread,
            "cakrawala.toml:16: node `c` lists the input `sales`, but c.sql never reads it; it has `Sales`, which is another name because of its capital letters",
        ]
    );
    // PostgreSQL makes names lowercase.
    assert_eq!(problems(&nodes("postgres"), &files), [unread]);

    let reserved = step("d", "inputs = { select = \"sales\" }\n");
    let nodes = [SHOP, &step("sales", ""), &reserved].concat();
    assert_eq!(
        problems(&nodes, &[files[0], ("d.sql", "SELECT * FROM select")]),
        ["cakrawala.toml:12: `select` cannot be an input of a SQL node: SQL reserves the word"]
    );
}

/// It would give the name of the login, without an error.
#[test]
fn an_input_cannot_be_called_like_a_value_of_postgres() {
    let nodes = |brand: &str| {
        [
            HEADER,
            &SHOP.replace("clickhouse", brand),
            &step("user", ""),
            &step("b", "inputs = [\"user\"]\n"),
        ]
        .concat()
    };
    let files = [
        ("user.sql", "SELECT 1 AS n"),
        ("b.sql", "SELECT * FROM user"),
    ];
    load(&nodes("clickhouse"), &files).expect("an ordinary name there");
    assert_eq!(
        load(&nodes("postgres"), &files).expect_err("reserved"),
        [
            "cakrawala.toml:12: node `b` cannot call an input `user`, because that word is a value of its own in PostgreSQL: use another name, such as `inputs = { rows = \"user\" }`"
        ]
    );
}

#[test]
fn mistakes_in_the_sql_for_a_database_have_a_line() {
    let nodes = [SHOP, &step("a", ""), &step("b", "")].concat();
    let found = problems(&nodes, &[("a.sql", "SELECT\r\n  max(n\r\nFROM t")]);
    assert_eq!(
        found,
        [
            "a.sql:2: this `(` is never closed",
            "cakrawala.toml:9: node `b`: there is no file `b.sql`",
        ]
    );
    let outside = format!("{SHOP}[nodes.a]\ncode = \"../a.sql\"\nconnection = \"shop\"\n");
    assert_eq!(
        problems(&outside, &[]),
        [
            "cakrawala.toml:6: node `a`: `../a.sql` must be a path inside the project, written with `/`"
        ]
    );
}

#[cfg(unix)]
#[test]
fn sql_for_a_database_cannot_be_a_link_out_of_the_project() {
    let elsewhere = tempfile::tempdir().expect("folder");
    std::fs::write(elsewhere.path().join("a.sql"), "secret").expect("write");
    let folder = tempfile::tempdir().expect("folder");
    let manifest = [HEADER, SHOP, &step("a", "")].concat();
    std::fs::write(folder.path().join("cakrawala.toml"), manifest).expect("write");
    let link = folder.path().join("a.sql");
    std::os::unix::fs::symlink(elsewhere.path().join("a.sql"), link).expect("link");
    assert_eq!(
        load_folder(folder.path()).expect_err("a problem"),
        [
            "cakrawala.toml:6: node `a`: `a.sql` is a link to a file outside the project; copy the file into the project"
        ]
    );
}

/// The database may well have a table with that name, so it is only advice.
#[test]
fn a_step_that_is_missing_in_the_inputs_is_a_warning() {
    let manifest = [
        HEADER,
        SHOP,
        "[nodes.t]\ndata = \"t.csv\"\n",
        &step("low", "gives = \"choice\"\n"),
        &step("orders", ""),
        &step("b", ""),
    ]
    .concat();
    let files = [
        ("t.csv", "n\n1\n"),
        ("low.sql", "SELECT true"),
        // A step may be called like the table that it reads.
        ("orders.sql", "SELECT * FROM orders"),
        ("b.sql", "SELECT low FROM orders JOIN t USING (n)"),
    ];
    let project = load(&manifest, &files).expect("valid");
    let mut warnings: Vec<String> = project.warnings.iter().map(ToString::to_string).collect();
    warnings.sort();
    let start = |name: &str| {
        format!(
            "b.sql: warning: `{name}` means something in the database here, but a step has that name too;\nif you mean the step, "
        )
    };
    assert_eq!(
        warnings,
        [
            start("orders") + "add it to `inputs` of node `b`",
            start("t") + "read it in a step without `connection`, because `shop` cannot see it",
        ]
    );
}

#[test]
fn sql_that_varies_is_read_once_in_a_database() {
    let one = &step("b", "inputs = [\"a\"]\n")[..];
    let two = &step("c", "inputs = [\"b\"]\n")[..];
    let other = &step("d", "inputs = [\"a\"]\n")[..];
    let here = "[nodes.x]\ncode = \"x.sql\"\ninputs = [\"a\"]\n\
                [nodes.y]\ncode = \"x.sql\"\ninputs = [\"a\"]\n";
    let try_it = |steps: &[&str], b: &str, c: &str| {
        let nodes = [&[HEADER, SHOP, &step("a", "")], steps].concat().concat();
        let files = [
            ("a.sql", "SELECT rand() AS n"),
            ("b.sql", b),
            ("c.sql", c),
            ("d.sql", "SELECT n FROM a"),
            ("x.sql", "SELECT n FROM a"),
        ];
        load(&nodes, &files).map(|_| ())
    };
    let (once, once_b) = ("SELECT n FROM a", "SELECT n FROM b");
    // Steps on this computer all read the one saved result.
    assert_eq!(try_it(&[one, two], once, once_b), Ok(()));
    assert_eq!(try_it(&[here], once, once_b), Ok(()));
    let expected = Err(vec![
        "cakrawala.toml:6: `rand` in node `a` can give something else each time, but the database `shop` would work it out more than once, because nothing can be saved there: read `a` only once, or only in steps without `connection`".to_owned(),
    ]);
    let twice = "SELECT n FROM a UNION ALL SELECT n FROM a";
    let twice_b = "SELECT n FROM b UNION ALL SELECT n FROM b";
    assert_eq!(try_it(&[one], twice, once_b), expected);
    assert_eq!(try_it(&[one, two], once, twice_b), expected);
    assert_eq!(try_it(&[one, other], once, once_b), expected);
    // Its saved result and the one inside `b` would differ.
    assert_eq!(try_it(&[one, here], once, once_b), expected);
}

#[test]
fn a_choice_can_lead_to_a_database_and_come_from_one() {
    let nodes = [
        HEADER,
        SHOP,
        &step("ask", "gives = \"choice\"\n"),
        &step("a", ""),
        &step("b", "inputs = [\"a\"]\nafter = [\"ask.yes\"]\n"),
        &step("c", "inputs = [\"a\"]\nafter = [\"ask.no\"]\n"),
        &step("meet", "inputs = { found = [\"b\", \"c\"] }\n"),
        "[nodes.x]\ncode = \"x.sql\"\ninputs = { found = [\"b\", \"c\"] }\n",
    ]
    .concat();
    let files = [
        ("ask.sql", "SELECT count(*) > 0 FROM orders"),
        ("a.sql", "SELECT rand() AS n"),
        ("b.sql", "SELECT n FROM a"),
        ("c.sql", "SELECT n FROM a"),
        ("meet.sql", "SELECT n FROM found"),
        ("x.sql", "SELECT n FROM found"),
    ];
    // Only one branch runs, but `b` is also saved for `x`, so `a` is read twice.
    let found = load(&nodes, &files).expect_err("read twice");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("cakrawala.toml:10: `rand` in node `a`"),
        "{found:?}"
    );

    let without = nodes.split("[nodes.x]").next().expect("the start");
    let project = load(without, &files).expect("valid");
    let ask = project.nodes.iter().find(|node| node.name == "ask");
    assert!(
        matches!(&ask.expect("ask").kind, Kind::Remote(remote) if remote.choice),
        "{ask:?}"
    );

    let wrong = format!("{without}{}", step("z", "inputs = [\"ask\"]\n"));
    let files = [&files[..], &[("z.sql", "SELECT * FROM ask")]].concat();
    assert_eq!(
        load(&wrong, &files).expect_err("not a table"),
        [
            "cakrawala.toml:30: node `z` cannot read `ask`, because that is a choice: write `after = [\"ask.yes\"]` or `after = [\"ask.no\"]`"
        ]
    );
}

/// Every query has a limit of its own.
#[test]
fn many_queries_can_read_the_same_step() {
    let reads = |times: usize| vec!["SELECT n FROM a"; times].join(" UNION ALL ");
    let try_it = |more: usize| {
        let nodes = [
            HEADER,
            SHOP,
            &step("ask", "gives = \"choice\"\n"),
            &step("a", ""),
            &step("b", "inputs = [\"a\"]\nafter = [\"ask.yes\"]\n"),
            &step("c", "inputs = [\"a\"]\nafter = [\"ask.no\"]\n"),
            &step("d", "inputs = [\"a\"]\n"),
        ]
        .concat();
        let files = [
            ("ask.sql", "SELECT true"),
            ("a.sql", "SELECT 1 AS n"),
            ("b.sql", &reads(5)),
            ("c.sql", &reads(5)),
            ("d.sql", &reads(more)),
        ];
        load(&nodes, &files).map(|_| ())
    };
    assert_eq!(try_it(10), Ok(()));
    let found = try_it(11).expect_err("11 times");
    assert!(found[0].contains("more than 10 times"), "{found:?}");
}

/// `s0`, and steps that each read the one before it.
fn chain(steps: usize, times: usize) -> Result<Project, Vec<String>> {
    let mut nodes = [SHOP, &step("s0", "")].concat();
    let mut files = vec![("s0.sql".to_owned(), "SELECT 1 AS n".to_owned())];
    for index in 1..steps {
        let before = format!("s{}", index - 1);
        nodes += &step(&format!("s{index}"), &format!("inputs = [\"{before}\"]\n"));
        let sql = vec![format!("SELECT n FROM {before}"); times].join(" UNION ALL ");
        files.push((format!("s{index}.sql"), sql));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&a[..], &b[..])).collect();
    load(&format!("{HEADER}{nodes}"), &files)
}

#[test]
fn a_database_does_not_get_endless_queries() {
    chain(21, 1).expect("valid");
    assert_eq!(
        chain(30, 1).expect_err("too deep"),
        [
            "cakrawala.toml:37: node `s8` is inside more than 20 other steps, and the database `shop` gets all of them as one query: do some of the later steps without `connection`"
        ]
    );
    chain(4, 2).expect("8 times");
    let doubled = "the database `shop` would do the work of node `s5` more than 10 times in one query, because nothing can be saved there: read it fewer times, or do the later steps without `connection`";
    let found = chain(10, 2).expect_err("too often");
    assert_eq!(found, [format!("cakrawala.toml:25: {doubled}")]);
}

/// Neither the DuckDB query nor the one in the database can contain the other.
#[test]
fn steps_here_never_run_inside_steps_of_a_database() {
    let nodes = [
        HEADER,
        SHOP,
        &step("a", ""),
        &step("b", "inputs = [\"a\"]\n"),
        "[nodes.c]\ncode = \"c.sql\"\ninputs = [\"a\", \"b\"]\n\
         [nodes.d]\ncode = \"d.sql\"\ninputs = [\"c\"]\n\
         [nodes.e]\ncode = \"e.py\"\ninputs = [\"b\"]\n\
         [nodes.f]\nrun = [\"x\", \"{b.parquet}\"]\ninputs = [\"b\"]\ngives = \"csv\"\n",
    ]
    .concat();
    let files = [
        ("a.sql", "SELECT 1 AS n"),
        ("b.sql", "SELECT n FROM a"),
        ("c.sql", "SELECT n FROM a JOIN b USING (n)"),
        ("d.sql", "SELECT n FROM c"),
        ("e.py", ""),
        ("pyproject.toml", ""),
        ("uv.lock", ""),
    ];
    let mut project = load(&nodes, &files).expect("valid");
    let check = |project: &Project| {
        assert!(project.runs_inside("a").is_empty());
        assert!(project.runs_inside("b").is_empty());
    };
    check(&project);
    assert_eq!(project.runs_inside("c"), ["d"]);
    project.keep("b");
    check(&project);
}

#[test]
fn a_step_can_have_limits() {
    let project = load(
        &format!(
            "{HEADER}[nodes.a]\ncode = \"a.sql\"\nlimits = {{ time = \"1 s\" }}\n\
             [nodes.b]\nrun = [\"b\"]\ngives = \"csv\"\nlimits = {{ time = \"5 min\", memory = \"2 GB\", disk = \"10 GB\" }}\n\
             [nodes.c]\nrun = [\"c\"]\ngives = \"csv\"\n"
        ),
        &[("a.sql", "SELECT 1 AS a")],
    )
    .expect("a valid project");
    let limits = |name: &str| {
        let node = project.nodes.iter().find(|node| node.name == name);
        node.expect("the node").limits
    };
    let of_project = |time, memory, disk| Limits::new(SetBy::Project, time, memory, disk);
    let seconds = |seconds| Some(Duration::from_secs(seconds));
    assert_eq!(limits("a"), of_project(seconds(1), None, None));
    assert_eq!(
        limits("b"),
        of_project(seconds(300), Some(2_000_000_000), Some(10_000_000_000))
    );
    assert_eq!(limits("c"), Limits::default());
}

#[test]
fn mistakes_in_limits_say_what_to_write() {
    let problems = load(
        &format!(
            "{HEADER}[connections.shop]\ntype = \"postgres\"\n\
             [nodes.a]\ncode = \"a.sql\"\nlimits = \"5 min\"\n\
             [nodes.b]\ncode = \"a.sql\"\nlimits = {{ time = 5, memory = \"2\", disk = \"0 GB\", read = \"1 GB\" }}\n\
             [nodes.c]\ncode = \"a.sql\"\nconnection = \"shop\"\nlimits = {{ time = \"1 s\" }}\n\
             [nodes.d]\ndata = \"d.csv\"\nlimits = {{ time = \"1 s\" }}\n"
        ),
        &[("a.sql", "SELECT 1 AS a"), ("d.csv", "a\n1\n")],
    )
    .expect_err("mistakes");
    assert_eq!(
        problems,
        [
            "cakrawala.toml:8: `limits` of node `a` must be written like `{ time = \"5 min\", memory = \"2 GB\", disk = \"10 GB\" }`",
            "cakrawala.toml:11: `disk` in `limits` of node `b` must be more than 0",
            "cakrawala.toml:11: `memory` in `limits` of node `b` must be a number and a unit, such as `500 MB`, `100 GB` or `1.5 TB`",
            "cakrawala.toml:11: `time` in `limits` of node `b` must be text in quotes",
            "cakrawala.toml:11: unknown setting `read` in `limits` of node `b`; expected `time`, `memory` or `disk`",
            "cakrawala.toml:15: node `c` runs in a database, so the limits of your login hold for it and it cannot have `limits`: `cakrawala connect shop` changes those",
            "cakrawala.toml:18: node `d` is data, so it cannot have `limits`",
        ]
    );
}

/// Windows contacts the other computer as soon as anyone looks behind such a link, and that
/// is before the user said yes to anything.
#[cfg(windows)]
#[test]
fn a_link_to_another_computer_is_refused_and_not_followed() {
    use std::os::windows::fs::{symlink_dir, symlink_file};

    // Nothing has this name, and asking for it would take seconds.
    let far = r"\\cakrawala.invalid\share";
    let nodes = "[nodes.d]\ndata = \"d.csv\"\n[nodes.a]\ncode = \"a.sql\"\ninputs = [\"d\"]\n\
        [nodes.p]\nrun = [\"tool\", \"{s}\", \"--file=after-is.sh\"]\ngives = \"txt\"\n\
        settings = { s = \"in-setting.sh\" }\n";
    let make = || {
        let folder = tempfile::tempdir().expect("temporary folder");
        fs::write(
            folder.path().join("cakrawala.toml"),
            format!("{HEADER}{nodes}"),
        )
        .expect("write");
        fs::write(folder.path().join("a.sql"), "SELECT * FROM d").expect("write");
        fs::write(folder.path().join("d.csv"), "n\n1\n").expect("write");
        folder
    };
    let folder = make();
    if let Err(error) = symlink_file(far, folder.path().join("probe")) {
        eprintln!("not tested, because links cannot be made here: {error}");
        return;
    }
    load_folder(folder.path()).expect("other files do not count");
    let is_far = "is a link to another computer, which is not supported";
    let is_ours = "is a link, but Cakrawala keeps its own files there";
    for (name, is_folder, why) in [
        ("d.csv", false, is_far),
        ("a.sql", false, is_far),
        ("uv.toml", false, is_far),
        ("in-setting.sh", false, is_far),
        ("after-is.sh", false, is_far),
        (".cakrawala", true, is_far),
        (".cakrawala/keys", true, is_ours),
        (".cakrawala/keys/x.json", false, is_ours),
    ] {
        let folder = make();
        if let Some((around, _)) = name.rsplit_once('/') {
            fs::create_dir_all(folder.path().join(around)).expect("create");
        }
        let place = folder.path().join(name);
        let _ = fs::remove_file(&place);
        match is_folder {
            true => symlink_dir(far, &place),
            false => symlink_file(format!("{far}\\x"), &place),
        }
        .expect("link");
        let clock = std::time::Instant::now();
        let problems = load_folder(folder.path()).expect_err(name).join("\n");
        let expected = format!("`{name}` {why}");
        assert!(problems.contains(&expected), "{problems}");
        assert!(clock.elapsed() < Duration::from_secs(2), "{name}");
    }
}

/// Everybody can make this kind of link on Windows. It leads to a folder of this computer, and
/// that one can hold a link to another computer.
#[cfg(windows)]
#[test]
fn our_folder_is_no_link_to_another_folder() {
    let folder = tempfile::tempdir().expect("temporary folder");
    // `mklink` takes a `/` for an option.
    let at = |name: &str| folder.path().join(name.replace('/', "\\"));
    let text = format!("{HEADER}[nodes.d]\ndata = \"d.csv\"\n");
    fs::write(at("cakrawala.toml"), text).expect("write");
    fs::write(at("d.csv"), "n\n1\n").expect("write");
    fs::create_dir_all(at("stuff/keys")).expect("create");
    fs::create_dir_all(at("other")).expect("create");
    load_folder(folder.path()).expect("nothing is wrong yet");
    let join = |from: &str, to: &str| {
        let mut command = std::process::Command::new("cmd");
        command
            .args(["/c", "mklink", "/J"])
            .arg(at(from))
            .arg(at(to));
        assert!(command.output().expect("cmd").status.success());
    };
    join(".cakrawala", "stuff");
    let refused = |name: &str| {
        let problems = load_folder(folder.path()).expect_err(name).join("\n");
        let expected = format!("`{name}` is a link, but Cakrawala keeps its own files there");
        assert!(problems.contains(&expected), "{problems}");
    };
    refused(".cakrawala");
    fs::remove_dir(at(".cakrawala")).expect("delete the link");
    fs::create_dir(at(".cakrawala")).expect("create");
    join(".cakrawala/keys", "other");
    refused(".cakrawala/keys");
}

/// Making a folder where a link is would ask what is behind it.
#[cfg(unix)]
#[test]
fn a_link_is_refused_before_our_folders_are_made() {
    for name in [".cakrawala", ".cakrawala/keys"] {
        let folder = tempfile::tempdir().expect("temporary folder");
        let link = folder.path().join(name);
        fs::create_dir_all(link.parent().expect("a folder")).expect("create");
        std::os::unix::fs::symlink("nothing", &link).expect("link");
        let store = cakrawala_engine::store::Store::new(folder.path());
        let error = store.in_use().expect_err(name).to_string();
        assert!(error.contains("is a link to another place"), "{error}");
    }
}

#[test]
fn the_name_of_a_project_needs_no_whole_project() {
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join("cakrawala.toml");
    let name = || cakrawala_engine::project::name(folder.path());
    assert_eq!(name(), None);
    for (text, wanted) in [
        ("[project]\nname = \"Sales\"\n[nodes.x]\n", Some("Sales")),
        ("[project]\nname = 3\n", None),
        ("[project", None),
        ("", None),
    ] {
        std::fs::write(&file, text).expect("write");
        assert_eq!(name().as_deref(), wanted, "{text}");
    }
}
