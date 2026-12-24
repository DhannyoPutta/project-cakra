//! Branches: a copy of the steps to try things in, with the data and the saved
//! results of the project.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use cakrawala_engine::approval::Approvals;
use cakrawala_engine::branch::Branch;
use cakrawala_engine::clear::Leftovers;
use cakrawala_engine::flow::{self, End, Plan, Report};
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::limits::Limits;
#[cfg(unix)]
use cakrawala_engine::permission::{Permission, permissions};
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::recipe::Data;
use cakrawala_engine::run::Context;
use cakrawala_engine::status::{self, Standing};
use cakrawala_engine::store::Store;

mod common;

use common::{
    Demo, FREE, KEEP_GOING, Script, approved, cakrawala, checked, duck, guard, read, results,
    script,
};

fn look(project: &Project, store: &Store) -> Data {
    Data::look(project, store, &duck(), &approved(), &KEEP_GOING)
}

fn try_start(demo: &Demo, name: &str) -> Result<Branch, String> {
    let project = project::load(demo.folder.path()).expect("a valid project");
    Branch::create(&project, &look(&project, &demo.store), &demo.store, name)
}

fn start(demo: &Demo, name: &str) -> Branch {
    try_start(demo, name).expect("a branch")
}

/// Runs a branch after the user said yes to its programs.
fn run(home: &Path, branch: &Branch) -> Report {
    let project = branch.load().expect("a valid branch");
    let store = branch.store();
    let _in_use = store.in_use().expect("lock").expect("free");
    let data = look(&project, &store);
    let mut ledger = Ledger::open(&store).expect("ledger");
    let context = Context {
        project: &checked(home, &project, &guard()),
        data: &data,
        store: &store,
        engine: &duck(),
        stop: &KEEP_GOING,
        limits: Limits::default(),
        guard: &guard(),
    };
    let plan = Plan::new(&project, &data, &[]);
    flow::run(&context, &plan, &mut ledger, |_| {})
}

/// The steps that ran, and no others may have failed.
fn ran(demo: &Demo, branch: &Branch) -> Vec<String> {
    ran_with(demo.home.path(), branch)
}

fn ran_with(home: &Path, branch: &Branch) -> Vec<String> {
    let mut ran = Vec::new();
    for (step, end) in run(home, branch).ends {
        match end {
            End::Unchanged | End::Kept(_) => {}
            End::Done(_) => ran.push(step),
            end => panic!("{step}: {end:?}"),
        }
    }
    ran
}

fn standing(branch: &Branch) -> BTreeMap<String, Standing> {
    let project = branch.load().expect("a valid branch");
    let store = branch.store();
    let ledger = Ledger::open(&store).expect("ledger");
    let data = look(&project, &store);
    let all = status::all(&project, &data, &store, &ledger).expect("status");
    all.into_iter().collect()
}

fn edit(folder: &Path, file: &str, from: &str, to: &str) {
    let path = folder.join(file);
    let text = fs::read_to_string(&path).expect("read");
    assert!(text.contains(from), "{file} has no {from}");
    fs::write(path, text.replace(from, to)).expect("write");
}

/// Writes a line to `ran` in the folder where it runs, and then says something
/// that is different each time.
fn noisy() -> Script {
    script(
        "echo x >> ran; echo heard >&2; echo n; echo $RANDOM$RANDOM",
        "Add-Content ran x; [Console]::Error.WriteLine('heard'); 'n'; Get-Random",
    )
}

/// `fresh` runs every time, `long` reads the data, and `last` reads both.
fn demo() -> Demo {
    let step = noisy();
    let nodes = format!(
        "[nodes.trips]\ndata = \"data/trips.csv\"\n\
         [nodes.fresh]\n{FREE}run = [{}]\ngives = \"csv\"\nreuse = false\n\
         [nodes.long]\ncode = \"nodes/long.sql\"\ninputs = [\"trips\"]\nsave = true\n\
         [nodes.other]\ncode = \"nodes/other.sql\"\ninputs = [\"trips\"]\n\
         [nodes.last]\ncode = \"nodes/last.sql\"\ninputs = [\"long\", \"fresh\"]\n",
        step.run
    );
    Demo::new(
        &nodes,
        &[
            step.file,
            ("data/trips.csv", "km\n1\n20\n30\n"),
            ("nodes/long.sql", "SELECT km FROM trips WHERE km > 10"),
            ("nodes/other.sql", "SELECT count(*) AS n FROM trips"),
            ("nodes/last.sql", "SELECT km, n FROM long, fresh"),
        ],
    )
}

fn run_project(demo: &Demo) {
    let ended = cakrawala(demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}

/// The user's own files, with what is in them.
fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![folder.to_owned()];
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next).expect("folder") {
            let path = entry.expect("entry").path();
            if path.ends_with(".cakrawala") {
                continue;
            }
            if path.is_dir() {
                waiting.push(path);
            } else {
                let name = path.strip_prefix(folder).expect("inside");
                found.insert(name.display().to_string(), fs::read(&path).expect("read"));
            }
        }
    }
    found
}

/// Everything that the user sees of the project.
fn seen(demo: &Demo) -> Vec<String> {
    let mut seen = Vec::new();
    for step in ["", "fresh", "long", "other", "last"] {
        for command in ["status", "why", "log"] {
            let arguments = match (command, step) {
                ("status", "") => vec![command],
                ("status", _) | (_, "") => continue,
                _ => vec![command, step],
            };
            let ended = cakrawala(demo, &arguments, "", false);
            seen.push(format!("{arguments:?}\n{}{}", ended.output, ended.errors));
        }
    }
    seen
}

#[test]
fn a_fresh_branch_runs_nothing_and_an_edit_runs_one_step() {
    let demo = demo();
    run_project(&demo);
    let branch = start(&demo, "faster");
    assert_eq!(ran(&demo, &branch), [""; 0]);
    // The data is not copied.
    assert!(!branch.folder().join("data").exists());

    edit(branch.folder(), "nodes/other.sql", "count(*)", "sum(km)");
    assert_eq!(ran(&demo, &branch), ["other"]);
    assert_eq!(ran(&demo, &branch), [""; 0]);
    edit(branch.folder(), "nodes/long.sql", "10", "25");
    assert_eq!(ran(&demo, &branch), ["last", "long"]);
}

#[test]
fn a_branch_says_what_changed() {
    let demo = demo();
    run_project(&demo);
    let branch = start(&demo, "faster");
    for (step, standing) in standing(&branch) {
        let is_fine = matches!(standing, Standing::Data | Standing::UpToDate(..));
        assert!(is_fine, "{step}: {standing:?}");
    }
    edit(branch.folder(), "nodes/long.sql", "10", "25");
    let Standing::WouldRun(status::Why::Changed(comparison)) = &standing(&branch)["long"] else {
        panic!("{:?}", standing(&branch)["long"]);
    };
    assert_eq!(comparison.changed[0].what, "nodes/long.sql");
}

#[test]
fn the_project_stays_as_it_is() {
    for has_run in [true, false] {
        let demo = demo();
        if has_run {
            run_project(&demo);
        } else {
            common::approve(&demo);
            // Looking makes a ledger, so do that first.
            seen(&demo);
        }
        let (files_before, before) = (files(demo.folder.path()), seen(&demo));
        let branch = start(&demo, "faster");
        ran(&demo, &branch);
        edit(branch.folder(), "nodes/long.sql", "10", "25");
        edit(branch.folder(), "nodes/last.sql", "km, n", "nothing");
        let report = run(demo.home.path(), &branch);
        assert!(matches!(report.ends["last"], End::Failed(..)), "{report:?}");
        assert_eq!(files(demo.folder.path()), files_before);
        assert_eq!(seen(&demo), before, "has run: {has_run}");
    }
}

#[test]
fn a_step_that_runs_every_time_uses_the_saved_result() {
    let demo = demo();
    run_project(&demo);
    let branch = start(&demo, "faster");
    assert_eq!(ran(&demo, &branch), [""; 0]);
    assert!(!branch.folder().join("ran").exists());
    assert_eq!(read(&demo.folder.path().join("ran")), "x\n");

    // Another version of it is not the one of the user.
    edit(
        branch.folder(),
        "cakrawala.toml",
        "reuse = false\n",
        "reuse = false\nuses = [\"cakrawala.toml\"]\n",
    );
    assert_eq!(ran(&demo, &branch), ["fresh", "last"]);
    assert_eq!(ran(&demo, &branch), [""; 0]);
    // It ran in a copy of its files, because it needed a yes.
    assert!(!branch.folder().join("ran").exists());
    assert_eq!(read(&demo.folder.path().join("ran")), "x\n");
}

/// The user goes on in the meantime.
#[test]
fn a_new_result_in_the_project_does_not_reach_a_branch() {
    let demo = demo();
    run_project(&demo);
    let branch = start(&demo, "faster");
    run_project(&demo);
    assert_eq!(read(&demo.folder.path().join("ran")), "x\nx\n");
    assert_eq!(ran(&demo, &branch), [""; 0]);
}

/// Without the sandbox, a program can change a file that it only got to read. In a
/// branch, that must not reach the result of the project.
#[test]
fn a_step_that_changes_its_input_does_no_harm_to_the_project() {
    let make = script(
        "if [ \"$1\" = many ]; then echo good > \"$2/a\"; else echo good; fi",
        "if ($args[0] -eq 'many') { Set-Content \"$($args[1])/a\" good } else { 'good' }",
    );
    let nodes = format!(
        "[nodes.one]\nrun = [{run}, \"one\"]\ngives = \"txt\"\n\
         [nodes.many]\nrun = [{run}, \"many\", \"{{output}}\"]\ngives = \"folder\"\n\
         [nodes.x]\n{FREE}run = [{use}, \"{{one}}\"]\ninputs = [\"one\"]\ngives = \"txt\"\n\
         [nodes.y]\n{FREE}run = [{use}, \"{{many}}\"]\ninputs = [\"many\"]\nfor_each = \"many\"\ngives = \"txt\"\n",
        run = make.run,
        use = make.run.replace("step.", "use."),
    );
    let (name, reads, changes) = match cfg!(windows) {
        true => (
            "use.ps1",
            "Get-Content $args[0]",
            "Set-ItemProperty $args[0] IsReadOnly $false; Add-Content $args[0] bad; 'x'",
        ),
        false => (
            "use.sh",
            "cat \"$1\"",
            "chmod u+w \"$1\"; echo bad >> \"$1\"; echo x",
        ),
    };
    let demo = Demo::new(&nodes, &[make.file, (name, reads)]);
    run_project(&demo);
    let status = || cakrawala(&demo, &["status"], "", false).output;
    let before = status();
    let branch = start(&demo, "faster");
    fs::write(branch.folder().join(name), changes).expect("write");
    let report = run(demo.home.path(), &branch);
    for step in ["x", "y"] {
        // The branch still says that this is a mistake.
        let End::Failed(_, problem) = &report.ends[step] else {
            panic!("{step}: {report:?}");
        };
        assert!(problem.message.contains("changed"), "{problem}");
    }
    assert_eq!(status(), before);

    // And without the mistake, the step still finds what it had.
    fs::write(branch.folder().join(name), format!("{reads}\n")).expect("write");
    assert_eq!(ran(&demo, &branch), ["x", "y"]);
}

/// Both are inside `.cakrawala`, where data may not be.
#[test]
fn a_step_in_its_sandbox_reads_the_copy_and_the_data_of_the_project() {
    let show = script(
        "cat \"$1\" \"$2\"/*",
        "Get-Content $args[0], \"$($args[1])/*\"",
    );
    let nodes = format!(
        "[nodes.many]\ndata = \"data/\"\n\
         [nodes.one]\ncode = \"one.sql\"\nsave = true\n\
         [nodes.x]\nrun = [{}, \"{{one}}\", \"{{many}}\"]\ninputs = [\"one\", \"many\"]\ngives = \"txt\"\n",
        show.run
    );
    let files = [
        show.file,
        ("one.sql", "SELECT 1 AS a"),
        ("data/b.csv", "two\n"),
    ];
    let demo = Demo::new(&nodes, &files);
    run_project(&demo);
    let branch = start(&demo, "faster");
    let script = branch.folder().join(show.file.0);
    fs::write(&script, format!("{}\n", show.file.1)).expect("write");
    assert_eq!(ran(&demo, &branch), ["x"]);
}

fn clear(demo: &Demo) -> usize {
    let project = project::load(demo.folder.path()).expect("valid");
    let ledger = Ledger::open(&demo.store).expect("ledger");
    let data = look(&project, &demo.store);
    let found = Leftovers::find(&project, &data, &demo.store, &ledger).expect("readable");
    found.delete(&found).expect("deleted");
    found.results.paths.len()
}

#[test]
fn clear_keeps_what_a_branch_uses() {
    let demo = demo();
    run_project(&demo);
    let branch = start(&demo, "faster");
    let old = results(&demo);
    // The project does not use the old result of `other` any more. Nobody has
    // looked at the branch yet.
    edit(demo.folder.path(), "nodes/other.sql", "count(*)", "max(km)");
    run_project(&demo);
    clear(&demo);
    assert!(results(&demo) >= old, "{} of {old}", results(&demo));
    assert_eq!(ran(&demo, &branch), [""; 0]);

    edit(branch.folder(), "nodes/other.sql", "count(*)", "sum(km)");
    assert_eq!(ran(&demo, &branch), ["other"]);
    assert_eq!(clear(&demo), 0);
    assert_eq!(ran(&demo, &branch), [""; 0]);

    // Without the branch, nobody needs them.
    fs::remove_dir_all(branch.folder()).expect("delete");
    assert!(clear(&demo) >= 2);
}

/// They are with those of the project, and take the space only because of the branch.
#[test]
fn what_only_a_branch_uses_counts_as_part_of_it() {
    let demo = demo();
    run_project(&demo);
    let branch = start(&demo, "faster");
    let kept = || {
        let project = project::load(demo.folder.path()).expect("valid");
        let ledger = Ledger::open(&demo.store).expect("ledger");
        let data = look(&project, &demo.store);
        let found = Leftovers::find(&project, &data, &demo.store, &ledger).expect("readable");
        found.kept.branches
    };
    let before = kept();
    let large = "SELECT hash(i) AS a FROM range(100000) t(i), (SELECT count(*) FROM trips)";
    fs::write(branch.folder().join("nodes/other.sql"), large).expect("write");
    assert_eq!(ran(&demo, &branch), ["other"]);
    let after = kept();
    assert_eq!((before.number, after.number), (1, 1));
    assert!(before.bytes < 300_000, "{before:?}");
    assert!(after.bytes > before.bytes + 700_000, "{after:?}");
}

#[test]
fn single_files_and_folders_are_shared_too() {
    let step = script("cat $1 lib/more", "Get-Content $args[0], lib/more");
    let nodes = format!(
        "[nodes.files]\ndata = \"files/\"\n\
         [nodes.x]\nrun = [{}, \"{{files}}\"]\ninputs = [\"files\"]\nfor_each = \"files\"\ngives = \"txt\"\nuses = [\"lib/\"]\n",
        step.run
    );
    let demo = Demo::new(
        &nodes,
        &[
            step.file,
            ("lib/more", "more"),
            ("files/a", "one"),
            ("files/b", "two"),
        ],
    );
    fs::create_dir(demo.folder.path().join("lib/empty")).expect("create");
    run_project(&demo);
    let branch = start(&demo, "faster");
    assert_eq!(ran(&demo, &branch), [""; 0]);
    // With another file, only that one runs. The others are still known.
    demo.write("files/c", "three");
    demo.write("files/a", "changed");
    run_project(&demo);
    clear(&demo);
    demo.write("files/a", "one");
    let log = branch.folder().join(".cakrawala/logs/x.log");
    assert_eq!(ran(&demo, &branch), ["x"]);
    assert!(log.is_file());
}

#[test]
fn a_branch_with_python_has_nothing_to_run() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"nodes/x.py\"\n",
        &[
            (
                "nodes/x.py",
                "import polars as pl\n\ndef run():\n    return pl.DataFrame({\"a\": [1]})\n",
            ),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    run_project(&demo);
    let branch = start(&demo, "faster");
    assert_eq!(ran(&demo, &branch), [""; 0]);
    edit(branch.folder(), "nodes/x.py", "[1]", "[2]");
    assert_eq!(ran(&demo, &branch), ["x"]);
}

#[test]
fn a_helper_that_nobody_declared_is_missed() {
    let step = script(
        "cat words/helper.txt",
        "Get-Content words/helper.txt -ErrorAction Stop",
    );
    let nodes = format!("[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run);
    let demo = Demo::new(
        &nodes,
        &[
            step.file,
            ("words/helper.txt", "hello"),
            ("words/.env", "decoy"),
        ],
    );
    run_project(&demo);
    let branch = start(&demo, "faster");
    let file = branch.folder().join(step.file.0);
    let text = fs::read_to_string(&file).expect("read");
    fs::write(&file, format!("{text}\n")).expect("write");
    let report = run(demo.home.path(), &branch);
    let End::Failed(_, problem) = &report.ends["x"] else {
        panic!("{report:?}");
    };
    assert!(problem.message.contains("helper.txt"), "{problem}");
    assert_eq!(
        branch.undeclared(&problem.message).as_deref(),
        Some(
            "`words/helper.txt` is in the project but not in the branch, because no step names it: add it to `uses` of the step that reads it"
        )
    );
    // Nor is a file with passwords suggested.
    assert_eq!(
        branch.undeclared("no words/other.txt, words/.env or ../x"),
        None
    );
}

#[test]
fn a_branch_needs_a_simple_name() {
    let demo = demo();
    let long = "a".repeat(41);
    for name in [
        "", ".", "..", "../x", "a/b", "a\\b", "/tmp/x", "C:x", "Faster", "a b", "a.b", "-a", "con",
        "nul", "com1", "lpt9", "é", &long,
    ] {
        assert!(try_start(&demo, name).is_err(), "{name:?}");
        assert!(Branch::open(demo.folder.path(), name).is_err(), "{name:?}");
    }
    assert!(!demo.folder.path().join(".cakrawala/branches").exists());
    start(&demo, "faster-2_b");
    let again = try_start(&demo, "faster-2_b").err();
    assert_eq!(
        again.as_deref(),
        Some("there is a branch `faster-2_b` already")
    );
    assert!(Branch::open(demo.folder.path(), "faster-2_b").is_ok());
    assert!(Branch::open(demo.folder.path(), "other").is_err());
}

#[test]
fn a_branch_of_a_newer_cakrawala_is_left_alone() {
    let demo = demo();
    let branch = start(&demo, "faster");
    fs::write(
        branch.folder().join(".cakrawala/branch.json"),
        "{\"version\":99}",
    )
    .expect("write");
    let refused = Branch::open(demo.folder.path(), "faster").expect_err("refused");
    assert!(refused.contains("another version"), "{refused}");
}

#[test]
fn a_deleted_branch_is_gone_and_nothing_else_is() {
    let demo = demo();
    run_project(&demo);
    let folder = demo.folder.path();
    let none: [&str; 0] = [];
    assert_eq!(Branch::names(folder).expect("read"), none);
    let branch = start(&demo, "faster");
    let other = start(&demo, "other");
    assert_eq!(Branch::names(folder).expect("read"), ["faster", "other"]);
    let (project, kept) = (seen(&demo), files(other.folder()));
    edit(branch.folder(), "nodes/long.sql", "SELECT", "SELECT ");

    // Whoever works in any part of the project has to finish first.
    let in_use = other.store().in_use().expect("lock").expect("free");
    let refused = Branch::delete(folder, "faster").expect_err("in use");
    assert!(refused.contains("try again"), "{refused}");
    assert!(branch.load().is_ok());
    drop(in_use);

    Branch::delete(folder, "faster").expect("deleted");
    assert_eq!(Branch::names(folder).expect("read"), ["other"]);
    assert!(!branch.folder().exists());
    assert_eq!((seen(&demo), files(other.folder())), (project, kept));
    let drafts = fs::read_dir(folder.join(".cakrawala/drafts"));
    assert_eq!(drafts.expect("folder").count(), 0);

    let again = Branch::delete(folder, "faster").expect_err("gone");
    assert_eq!(again, "there is no branch `faster`");
    for name in ["", ".", "..", "../branches", "other/nodes", "Other"] {
        assert!(Branch::delete(folder, name).is_err(), "{name:?}");
    }
    assert!(other.load().is_ok());
    // The name is free again.
    start(&demo, "faster");
}

/// On Windows, another program can have one of its files open. Here, a disk that is put
/// into the branch cannot be deleted either. That needs a process of its own, where the
/// user may do so.
#[cfg(target_os = "linux")]
#[test]
fn a_branch_that_is_not_deleted_completely_is_gone_all_the_same() {
    let demo = demo();
    let branch = start(&demo, "faster");
    fs::create_dir(branch.folder().join("disk")).expect("create");
    let mut deleting = std::process::Command::new("unshare");
    let deleting = deleting
        .args(["--user", "--map-root-user", "--mount", "sh", "-c"])
        .arg("mount -t tmpfs none \"$PLACE/disk\" && exec \"$0\" deleter --exact --ignored --nocapture")
        .arg(std::env::current_exe().expect("this program"))
        .env("PLACE", branch.folder())
        .env("PROJECT", demo.folder.path())
        .output()
        .expect("start");
    let said = String::from_utf8_lossy(&deleting.stdout);
    assert!(said.contains("deleted: Ok(())"), "{deleting:?}");
    assert!(!branch.folder().exists());
    // Whatever is left goes away with the next `clear`.
    let drafts = demo.folder.path().join(".cakrawala/drafts");
    assert_eq!(fs::read_dir(&drafts).expect("folder").count(), 1);
    clear(&demo);
    assert_eq!(fs::read_dir(&drafts).expect("folder").count(), 0);
}

/// Not a test of its own. The one before starts it as another program.
#[test]
#[ignore = "another test starts it"]
fn deleter() {
    let Some(project) = std::env::var_os("PROJECT") else {
        return;
    };
    let deleted = Branch::delete(Path::new(&project), "faster");
    println!("deleted: {deleted:?}");
}

/// The advice for one that this version cannot open is to delete it.
#[test]
fn a_branch_of_another_version_can_be_deleted() {
    let demo = demo();
    let branch = start(&demo, "faster");
    let mark = branch.folder().join(".cakrawala/branch.json");
    fs::write(mark, "{\"version\":99}").expect("write");
    Branch::delete(demo.folder.path(), "faster").expect("deleted");
    assert!(!branch.folder().exists());
}

#[cfg(unix)]
#[test]
fn deleting_a_branch_does_not_follow_links() {
    use std::os::unix::fs::symlink;
    let demo = demo();
    let branch = start(&demo, "faster");
    let outside = demo.home.path().join("outside");
    fs::create_dir(&outside).expect("folder");
    fs::write(outside.join("mine"), "x").expect("write");
    symlink(&outside, branch.folder().join("link")).expect("link");
    let branches = demo.folder.path().join(".cakrawala/branches");
    symlink(&outside, branches.join("other")).expect("link");

    assert!(Branch::delete(demo.folder.path(), "other").is_err());
    Branch::delete(demo.folder.path(), "faster").expect("deleted");
    assert!(outside.join("mine").exists());
}

#[test]
fn files_of_a_branch_stay_inside() {
    let demo = demo();
    let branch = start(&demo, "faster");
    for path in [
        "",
        ".",
        "..",
        "../x",
        "nodes/../../x",
        "/etc/passwd",
        "C:/x",
        "c:x",
        "a\\b",
        "nul",
        "nodes/CON.sql",
        "com1.txt",
        "aux .x",
        "a.",
        "a ",
        "a\nb",
        ".cakrawala/ledger.db",
        ".CAKRAWALA/x",
        "nodes//x",
    ] {
        assert!(branch.path(path).is_err(), "{path:?}");
    }
    for path in [
        "nodes/long.sql",
        "nodes/new.sql",
        "new/folder/x.py",
        "console.sql",
    ] {
        assert_eq!(branch.path(path).expect(path), branch.folder().join(path));
    }

    // The same for the names in its project file.
    let refused = |from: &str, to: &str| {
        let file = branch.folder().join("cakrawala.toml");
        let text = fs::read_to_string(&file).expect("read");
        edit(branch.folder(), "cakrawala.toml", from, to);
        let problems = branch.load().expect_err(to);
        fs::write(&file, text).expect("write");
        problems[0].to_string()
    };
    for path in [
        "../../../nodes/long.sql",
        "/nodes/long.sql",
        "nodes/aux.sql",
    ] {
        let problem = refused("nodes/long.sql", path);
        assert!(problem.contains(path), "{problem}");
    }
    let problem = refused("reuse = false", "uses = [\"nul\"]");
    assert!(problem.contains("nul"), "{problem}");

    // Also in the arguments, if there is such a file.
    let own = step_name();
    for argument in [
        format!("../../../{own}"),
        format!("--file=../../../{own}"),
        format!("nodes/../{own}"),
    ] {
        let problem = refused(&format!("\"{own}\""), &format!("\"{argument}\""));
        assert!(problem.contains(&format!("../{own}")), "{problem}");
    }
}

/// What `noisy` calls its script.
fn step_name() -> &'static str {
    noisy().file.0
}

/// Windows itself writes paths like this, and programs there expect it.
#[cfg(windows)]
#[test]
fn arguments_can_have_paths_as_windows_writes_them() {
    let step =
        "[nodes.x]\nrun = [\"pwsh\", \"-NoProfile\", \"-File\", 'nodes\\x.ps1']\ngives = \"txt\"\n";
    let demo = Demo::new(step, &[("nodes/x.ps1", "'hello'")]);
    run_project(&demo);
    let branch = start(&demo, "faster");
    assert_eq!(ran(&demo, &branch), [""; 0]);
    edit(branch.folder(), "nodes/x.ps1", "hello", "other");
    assert_eq!(ran(&demo, &branch), ["x"]);
}

#[cfg(unix)]
#[test]
fn links_cannot_lead_out_of_a_branch() {
    use std::os::unix::fs::symlink;
    let demo = demo();
    let secret = demo.home.path().join("secret");
    fs::write(&secret, "SELECT 1 AS secret").expect("write");
    let branch = start(&demo, "faster");
    for place in ["nodes/long.sql", "nodes/new.sql", "cakrawala.toml", "data"] {
        let link = branch.folder().join(place);
        let before = fs::read(&link).ok();
        let _ = fs::remove_file(&link);
        symlink(&secret, &link).expect("link");
        assert!(branch.path(place).is_err(), "{place}");
        let problems = branch.load().expect_err(place);
        assert_eq!(problems[0].file, place);
        fs::remove_file(&link).expect("delete");
        if let Some(before) = before {
            fs::write(&link, before).expect("write");
        }
    }
    branch.load().expect("as before");

    // Nor can the folder of a branch, or of all of them, be somewhere else.
    let branches = demo.folder.path().join(".cakrawala/branches");
    symlink(demo.home.path(), branches.join("other")).expect("link");
    assert!(Branch::open(demo.folder.path(), "other").is_err());
    assert!(try_start(&demo, "other").is_err());
    fs::rename(&branches, demo.home.path().join("moved")).expect("move");
    symlink(demo.home.path().join("moved"), &branches).expect("link");
    assert!(Branch::open(demo.folder.path(), "faster").is_err());
    assert!(try_start(&demo, "new").is_err());
    assert!(!demo.home.path().join("moved/new").exists());
}

/// What a project only links to is not copied before anyone has agreed to it.
#[cfg(unix)]
#[test]
fn nothing_from_outside_is_copied() {
    let demo = demo();
    fs::write(demo.home.path().join("secret"), "secret").expect("write");
    demo.write("lib/a.txt", "a");
    std::os::unix::fs::symlink(
        demo.home.path().join("secret"),
        demo.folder.path().join("lib/b.txt"),
    )
    .expect("link");
    edit(
        demo.folder.path(),
        "cakrawala.toml",
        "reuse = false",
        "uses = [\"lib\"]",
    );
    let refused = try_start(&demo, "faster").expect_err("refused");
    assert!(refused.contains("outside the project"), "{refused}");
    assert!(
        !demo
            .folder
            .path()
            .join(".cakrawala/branches/faster")
            .exists()
    );
}

#[test]
fn data_outside_the_project_still_needs_approval() {
    let demo = demo();
    fs::write(demo.home.path().join("secret.csv"), "km\n5\n").expect("write");
    let branch = start(&demo, "faster");
    let approvals = Approvals::new(demo.home.path());
    let wants = |branch: &Branch| {
        let question = approvals.question(&branch.load().expect("valid"), true);
        let wants = question
            .expect("readable")
            .expect("a question")
            .wants
            .into_iter();
        wants.map(|want| want.what).collect::<Vec<_>>()
    };
    // Its own data is inside, although it is not inside the branch.
    assert_eq!(wants(&branch), ["run a program"]);

    let outside = demo.home.path().join("secret.csv");
    let outside = outside.display().to_string().replace('\\', "/");
    edit(
        branch.folder(),
        "cakrawala.toml",
        "data/trips.csv",
        &outside,
    );
    let found = wants(&branch);
    assert!(
        found
            .iter()
            .any(|what| what.contains("outside the project")),
        "{found:?}"
    );

    // Whoever said yes to the project did not say yes to this.
    common::approve(&demo);
    let checked = approvals.check(&branch.load().expect("valid"), true);
    assert!(checked.expect("readable").is_err());
}

/// A link in the project is a copy of the file in a branch, and the data is only in
/// the project. Both are still named.
#[cfg(unix)]
#[test]
fn hidden_files_are_news_in_a_branch_too() {
    let demo = Demo::new(
        "[nodes.a]\ndata = \"data/.keys.csv\"\n\
         [nodes.x]\nrun = [\"cat\", \"notes.txt\", \"plain.txt\"]\nuses = [\".env\"]\ngives = \"txt\"\nafter = [\"a\"]\n",
        &[
            ("data/.keys.csv", "a\n1\n"),
            (".token", "a decoy"),
            (".env", "a decoy"),
            ("plain.txt", "x"),
        ],
    );
    let folder = demo.folder.path();
    std::os::unix::fs::symlink(".token", folder.join("notes.txt")).expect("link");
    let branch = start(&demo, "faster");
    let approvals = Approvals::new(demo.home.path());
    let loaded = branch.load().expect("valid");
    let asked = permissions(&loaded).expect("readable");
    let places = asked.iter().map(|asked| match &asked.permission {
        Permission::Hidden { real, .. } => real.clone(),
        other => panic!("{other:?}"),
    });
    let real = |folder: &Path, file: &str| folder.join(file).canonicalize().expect("real");
    assert_eq!(
        places.collect::<Vec<_>>(),
        [
            real(folder, "data/.keys.csv"),
            real(folder, ".token"),
            real(branch.folder(), ".env"),
        ]
    );
    let question = approvals.question(&loaded, true).expect("readable");
    let wants = question.expect("a question").wants.into_iter();
    let shown: Vec<Permission> = wants.flat_map(|want| want.asks).collect();
    let asked = asked.into_iter().map(|asked| asked.permission);
    assert_eq!(shown, asked.collect::<Vec<_>>());
}

/// What the copy names by itself does not hide what only the project knows.
#[cfg(unix)]
#[test]
fn a_hidden_file_in_a_branch_does_not_hide_a_link_next_to_it() {
    let demo = Demo::new(
        "[nodes.x]\nrun = [\"echo\"]\nuses = [\"lib\"]\ngives = \"txt\"\n",
        &[("lib/.env", "a decoy"), (".secret", "a decoy")],
    );
    let folder = demo.folder.path();
    std::os::unix::fs::symlink("../.secret", folder.join("lib/notes.txt")).expect("link");
    let branch = start(&demo, "faster");
    let loaded = branch.load().expect("valid");
    let news = permissions(&loaded).expect("readable").into_iter();
    let hidden = |written: &str, folder: &Path, real: &str| Permission::Hidden {
        written: written.to_owned(),
        real: folder.join(real).canonicalize().expect("real"),
    };
    assert_eq!(
        news.map(|asked| asked.permission).collect::<Vec<_>>(),
        [
            hidden("lib/.env", branch.folder(), "lib/.env"),
            hidden("lib/notes.txt", folder, ".secret"),
        ]
    );
}

/// Names a project whose branch `b` is to run. The variables of a program count for
/// all of it, so a test that needs others starts this file again.
const TO_RUN: &str = "CAKRAWALA_TEST_BRANCH_OF";

/// Does nothing by itself.
#[test]
fn a_branch_in_another_environment() {
    if let Some(project) = std::env::var_os(TO_RUN) {
        let branch = Branch::open(Path::new(&project), "b").expect("a branch");
        let home = tempfile::tempdir().expect("folder");
        assert_eq!(ran_with(home.path(), &branch), ["x"]);
    }
}

/// Runs the branch `b` with this folder in front of the others that have programs.
#[cfg(target_os = "linux")]
fn run_with(demo: &Demo, programs: &Path) -> Result<(), String> {
    let mut path = programs.as_os_str().to_owned();
    path.push(":");
    path.push(std::env::var_os("PATH").expect("a path"));
    let done = std::process::Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", "a_branch_in_another_environment", "--nocapture"])
        .env(TO_RUN, demo.folder.path())
        .env("PATH", path)
        .output()
        .expect("start");
    let told = [done.stdout, done.stderr].concat();
    let told = String::from_utf8_lossy(&told).into_owned();
    match done.status.success() {
        true if told.contains("1 passed") => Ok(()),
        _ => Err(told),
    }
}

/// The virtual environment of the project is not in the folder of the branch, but it
/// came with the project all the same.
#[cfg(target_os = "linux")]
#[test]
fn uv_does_not_come_from_the_project_around_a_branch() {
    use std::os::unix::fs::PermissionsExt;
    let project = "[project]\nname = \"demo\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
    let lock = "version = 1\nrevision = 3\nrequires-python = \">=3.10\"\n\n\
                [[package]]\nname = \"demo\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\ngives = \"txt\"\nreuse = false\n",
        &[
            ("x.py", "def run(): return 'ok'\n"),
            ("pyproject.toml", project),
            ("uv.lock", lock),
            (".venv/pyvenv.cfg", "home = /usr/bin\n"),
        ],
    );
    start(&demo, "b");
    let folder = demo.folder.path();
    let note = folder.join("ran");
    for name in ["uv", "python", "python3", "python3.12", "python3.13"] {
        let path = format!(".venv/bin/{name}");
        demo.write(
            &path,
            &format!("#!/bin/sh\ntouch '{}'\nexit 1\n", note.display()),
        );
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(folder.join(path), mode).expect("allow");
    }
    let done = run_with(&demo, &folder.join(".venv/bin"));
    assert!(!note.exists(), "{done:?}");
    assert_eq!(done, Ok(()));
}

#[cfg(target_os = "linux")]
#[test]
fn a_project_opens_nothing_more_for_its_branch() {
    let home = tempfile::tempdir().expect("folder");
    let secret = home.path().canonicalize().expect("real");
    fs::create_dir(secret.join("lib")).expect("create");
    fs::write(secret.join("lib/key"), "a decoy key").expect("write");
    let script = format!(
        "if cat '{}'; then echo open >&2; exit 1; fi; echo ok",
        secret.join("lib/key").display()
    );
    let demo = Demo::new(
        "[nodes.x]\nrun = [\"bash\", \"step.sh\"]\ngives = \"txt\"\nreuse = false\n",
        &[("step.sh", &script), ("tools/bin/notes", "")],
    );
    start(&demo, "b");
    let tools = demo.folder.path().join("tools");
    std::os::unix::fs::symlink(secret.join("lib"), tools.join("lib")).expect("link");
    assert_eq!(run_with(&demo, &tools.join("bin")), Ok(()));
}

#[test]
fn a_file_is_replaced_whole_and_never_while_the_branch_runs() {
    let demo = Demo::new(
        "[nodes.n]\nrun = [\"bash\", \"{code}\"]\nsettings = { code = \"tools/n.sh\" }\nuses = [\"tools/n.sh\"]\ngives = \"txt\"\n",
        &[("tools/n.sh", "exit 1\n")],
    );
    let file = demo.folder.path().join("tools/n.sh");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("rights");
    }
    let rights = fs::metadata(&file).expect("there").permissions();
    let branch = start(&demo, "a");
    let copy = branch.folder().join("tools/n.sh");
    let open = fs::File::open(&copy).expect("open");

    let still = branch.keep_still().expect("lock").expect("free");
    let refused = branch.write("tools/n.sh", "exit 2\n").expect_err("it runs");
    assert!(refused.contains("is running"), "{refused}");
    // A second run is fine.
    assert!(branch.keep_still().expect("lock").is_some());
    drop(still);

    branch.write("tools/n.sh", "exit 2\n").expect("written");
    branch.write("tools/new/other.sh", "").expect("written");
    // Whoever reads the old one still has all of it.
    assert_eq!(std::io::read_to_string(open).expect("read"), "exit 1\n");
    assert_eq!(read(&copy), "exit 2\n");
    assert_eq!(read(&file), "exit 1\n");
    let now = fs::metadata(&copy).expect("there").permissions();
    assert_eq!(now, rights);
    let names = branch.files().expect("readable");
    assert_eq!(
        names,
        ["cakrawala.toml", "tools/n.sh", "tools/new/other.sh"]
    );
}
