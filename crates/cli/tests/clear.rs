//! What `cakrawala clear` finds and deletes.

use std::fs;

use cakrawala_engine::clear::Leftovers;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::project;
use cakrawala_engine::recipe::Data;

mod common;

use common::{Demo, FREE, KEEP_GOING, approved, cakrawala, duck, results, script};

fn find(demo: &Demo) -> Leftovers {
    let project = project::load(demo.folder.path()).expect("valid");
    let ledger = Ledger::open(&demo.store).expect("ledger");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    Leftovers::find(&project, &data, &demo.store, &ledger).expect("readable")
}

/// Runs the project and returns the summary.
fn run(demo: &Demo, input: Option<&str>) -> String {
    let arguments = match input {
        Some(_) => &["run", "--in", "start"][..],
        None => &["run"],
    };
    let ended = cakrawala(demo, arguments, input.unwrap_or_default(), true);
    ended.errors.lines().last().unwrap_or_default().to_owned()
}

#[test]
fn only_what_no_step_uses_is_deleted() {
    let demo = Demo::new(
        "[nodes.start]\ndata = \"start.csv\"\n\
         [nodes.x]\ncode = \"x.sql\"\ninputs = [\"start\"]\n",
        &[("start.csv", "a\n1\n"), ("x.sql", "SELECT a FROM start")],
    );
    run(&demo, None);
    assert!(find(&demo).is_empty());
    // An old version, one with other data, and a run that crashed.
    demo.write("x.sql", "SELECT a + 1 AS a FROM start");
    run(&demo, None);
    run(&demo, Some("a\n5\n"));
    demo.write(".cakrawala/drafts/crashed/spill", "12345");
    let shown = cakrawala(&demo, &["clear"], "y\n", true);
    assert_eq!(shown.code, Some(1));
    let start = "Not used by this project any more:\n\n  2 old results     ";
    assert!(shown.output.starts_with(start), "{}", shown.output);
    assert!(
        shown.output.contains("\n  1 unfinished run"),
        "{}",
        shown.output
    );
    assert!(
        shown.errors.starts_with("Nothing was deleted"),
        "{}",
        shown.errors
    );
    assert_eq!(results(&demo), 3);

    let found = find(&demo);
    assert_eq!(found.drafts.bytes, 5);
    // Only what the user saw may go.
    found.delete(&Leftovers::default()).expect("deleted");
    assert_eq!(results(&demo), 3);
    found.delete(&found).expect("deleted");
    assert_eq!(results(&demo), 1);
    assert!(find(&demo).is_empty());
    assert_eq!(run(&demo, None), "1 step unchanged");
    assert_eq!(
        cakrawala(&demo, &["clear"], "", true).output,
        "There is nothing to clear\n"
    );
}

/// Left by a run that crashed. Its owner can still open them again.
#[cfg(unix)]
#[test]
fn closed_folders_are_deleted_and_nothing_behind_a_link_changes() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.sql\"\n",
        &[("x.sql", "SELECT 1 AS a")],
    );
    run(&demo, None);
    demo.write("mine/file", "1");
    let folder = demo.folder.path();
    let rights = |path: &str, mode| {
        let rights = fs::Permissions::from_mode(mode);
        fs::set_permissions(folder.join(path), rights).expect("change");
    };
    demo.write(".cakrawala/drafts/crashed/home/read/inner/x", "12345");
    demo.write(".cakrawala/drafts/crashed/home/shut/x", "12345");
    symlink(
        folder.join("mine"),
        folder.join(".cakrawala/drafts/crashed/home/link"),
    )
    .expect("link");
    rights(".cakrawala/drafts/crashed/home/read/inner", 0o500);
    rights(".cakrawala/drafts/crashed/home/read", 0o500);
    rights(".cakrawala/drafts/crashed/home/shut", 0o000);
    rights("mine", 0o500);
    let found = find(&demo);
    assert_eq!(found.drafts.paths.len(), 1);
    found.delete(&found).expect("deleted");
    assert!(find(&demo).is_empty());
    let mine = fs::metadata(folder.join("mine")).expect("still there");
    assert_eq!(mine.permissions().mode() & 0o777, 0o500);
    assert!(folder.join("mine/file").exists());
    rights("mine", 0o700);
}

#[test]
fn files_that_went_well_are_kept_after_a_failure() {
    let step = script(
        "echo x >> ran; if grep -q bad $1; then exit 1; fi; cat $1",
        "Add-Content ran x; $text = Get-Content $args[0]; if ($text -match 'bad') { exit 1 }; $text",
    );
    let nodes = format!(
        "[nodes.files]\ndata = \"files/\"\n\
         [nodes.x]\n{FREE}run = [{}, \"{{files}}\"]\ninputs = [\"files\"]\nfor_each = \"files\"\nat_once = 1\ngives = \"txt\"\n",
        step.run
    );
    let files = [
        step.file,
        ("files/a", "one"),
        ("files/b", "two"),
        ("files/c", "bad"),
    ];
    let demo = Demo::new(&nodes, &files);
    assert_eq!(run(&demo, None), "1 step failed");
    assert!(find(&demo).is_empty());

    demo.write("files/c", "fine");
    let ran = || {
        fs::read_to_string(demo.folder.path().join("ran"))
            .expect("read")
            .lines()
            .count()
    };
    assert_eq!(ran(), 3);
    run(&demo, None);
    // Only the third one ran again.
    assert_eq!(ran(), 4);
    assert!(find(&demo).is_empty());

    demo.write("files/b", "other");
    run(&demo, None);
    let found = find(&demo);
    // The old `b`. The old folder with all three was only names for them.
    assert_eq!(found.results.paths.len(), 2);
    found.delete(&found).expect("deleted");
    fs::remove_file(demo.folder.path().join("ran")).expect("delete");
    assert_eq!(run(&demo, None), "1 step unchanged");
}

#[test]
fn a_running_project_is_not_cleared() {
    let demo = Demo::new("", &[]);
    let _running = demo.store.in_use().expect("lock").expect("free");
    let ended = cakrawala(&demo, &["clear"], "", false);
    assert_eq!(
        ended.errors,
        "demo is running now; clear it when that has ended\n"
    );
}

#[test]
fn what_the_project_uses_now_is_kept_even_without_a_run() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.sql\"\n",
        &[("x.sql", "SELECT 1 AS a")],
    );
    run(&demo, None);
    demo.write("x.sql", "SELECT 2 AS a");
    run(&demo, None);
    demo.write("x.sql", "SELECT 1 AS a");
    assert!(find(&demo).is_empty());

    // The ledger can be lost. Then only the second version counts as old.
    fs::remove_file(demo.folder.path().join(".cakrawala/ledger.db")).expect("delete");
    let found = find(&demo);
    assert_eq!(found.results.paths.len(), 1);
    found.delete(&found).expect("deleted");
    assert_eq!(run(&demo, None), "1 step unchanged");
}

#[test]
fn single_files_are_kept_without_a_ledger() {
    let step = script("cat $1", "Get-Content $args[0]");
    let nodes = format!(
        "[nodes.files]\ndata = \"files/\"\n\
         [nodes.x]\nrun = [{}, \"{{files}}\"]\ninputs = [\"files\"]\nfor_each = \"files\"\ngives = \"txt\"\n",
        step.run
    );
    let demo = Demo::new(&nodes, &[step.file, ("files/a", "one"), ("files/b", "two")]);
    run(&demo, None);
    fs::remove_file(demo.folder.path().join(".cakrawala/ledger.db")).expect("delete");
    assert!(find(&demo).is_empty());
}
