//! Loads small projects from disk and checks the exact messages people see.

use std::path::Path;

use cakrawala_engine::project::{self, Kind, Project};

const HEADER: &str = "[project]\nname = \"demo\"\nformat = 1\n";

fn load(manifest: &str, files: &[(&str, &str)]) -> Result<Project, Vec<String>> {
    let folder = tempfile::tempdir().expect("temporary folder");
    std::fs::write(folder.path().join("cakrawala.toml"), manifest).expect("write manifest");
    for (path, content) in files {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create folder");
        std::fs::write(path, content).expect("write file");
    }
    project::load(folder.path())
        .map_err(|problems| problems.iter().map(ToString::to_string).collect())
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
            "cakrawala.toml:9: unknown setting `colour` in node `x`; expected `data`, `code`, `run`, `inputs`, `for_each`, `at_once`, `settings`, `gives`, `uses`, `after`, `reuse`, `packages` or `save`",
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
fn an_input_the_sql_never_reads_is_a_problem() {
    let found = problems(
        "[nodes.trips]\ndata = \"t.csv\"\n[nodes.clean]\ncode = \"clean.sql\"\ninputs = [\n  \"trips\",\n]\n",
        &[("t.csv", "a\n1\n"), ("clean.sql", "SELECT 1")],
    );
    assert_eq!(
        found,
        ["cakrawala.toml:9: node `clean` lists the input `trips`, but clean.sql never reads it"]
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
fn a_python_step_needs_its_packages_written_down() {
    let step = "[nodes.a]\ncode = \"a.py\"\npackages = \"charts\"\n";
    let code = ("a.py", "def run(): pass\n");
    let packages = "[project]\nname = \"x\"\n[dependency-groups]\ncharts = []\n";
    let lock = ("uv.lock", "");
    assert_eq!(
        problems(step, &[code]),
        [
            "pyproject.toml: node `a` is Python, so the project needs this file with its packages: run `uv init --bare` and then for example `uv add polars`"
        ]
    );
    assert_eq!(
        problems(step, &[code, ("pyproject.toml", packages)]),
        [
            "uv.lock: node `a` needs this file with the exact versions of its packages: run `uv lock`"
        ]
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
