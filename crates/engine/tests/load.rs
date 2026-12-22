//! Loads small projects from disk and checks the exact messages people see.

use std::path::Path;

use cakrawala_engine::project::{self, Project};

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
            "cakrawala.toml:4: node `trips`: there is no file `missing.csv`",
            "cakrawala.toml:6: `Bad` cannot be a node name: use lowercase letters, digits and `_`, starting with a letter",
            "cakrawala.toml:8: node `x` needs `data` or `code`",
            "cakrawala.toml:9: unknown setting `colour` in node `x`; expected `data`, `code` or `inputs`",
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

#[test]
fn web_addresses_are_accepted_without_being_opened() {
    let manifest =
        format!("{HEADER}[nodes.a]\ndata = \"https://example.invalid/a.parquet?token=1\"\n");
    assert_eq!(load(&manifest, &[]).expect("valid").nodes.len(), 1);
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
        ["cakrawala.toml:4: node `a`: there is no file `gone.csv`"]
    );
}
