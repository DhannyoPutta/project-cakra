//! In a branch, a yes covers one version of a program.

use std::fs;
use std::path::Path;
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use cakrawala_engine::branch::Branch;
use cakrawala_engine::flow::{self, End, Event, Plan, Report};
use cakrawala_engine::guard::Guard;
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::limits::Limits;
use cakrawala_engine::paid::Payer;
use cakrawala_engine::programs::{Change, Checked, Difference, Program, Programs, Question, Text};
use cakrawala_engine::project::{self, Project};
use cakrawala_engine::recipe::Data;
use cakrawala_engine::run::Context;
use cakrawala_engine::wallet::{self, Wallet};

mod common;

#[cfg(target_os = "linux")]
use common::only;
use common::{Demo, FREE, KEEP_GOING, Script, approved, duck, guard, script};

/// A program with one of everything that counts for its version. `{a}` is its data.
fn demo() -> Demo {
    let step = script(
        "cat lib/helper.txt; echo \"$1 $2\"",
        "Get-Content lib/helper.txt; \"$($args[0]) $($args[1])\"",
    );
    let nodes = format!(
        "[nodes.x]\n{FREE}run = [{}, \"one\", \"{{word}}\"]\nsettings = {{ word = \"hi\" }}\n\
         uses = [\"lib\"]\ngives = \"txt\"\n",
        step.run
    );
    Demo::new(&nodes, &[step.file, ("lib/helper.txt", "help\n")])
}

fn start(demo: &Demo, name: &str) -> Branch {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &KEEP_GOING);
    Branch::create(&project, &data, &demo.store, name).expect("a branch")
}

fn edit(branch: &Branch, file: &str, from: &str, to: &str) {
    let path = branch.path(file).expect("a file");
    let text = fs::read_to_string(&path).expect("read");
    assert!(text.contains(from), "{file} has no {from}");
    fs::write(path, text.replace(from, to)).expect("write");
}

fn look(home: &Path, branch: &Branch, guard: &Guard) -> Option<Question> {
    let project = branch.load().expect("a valid branch");
    let programs = Programs::new(home);
    programs.check(&project, guard).expect("readable").err()
}

/// The steps that wait for a yes.
fn asks(demo: &Demo, branch: &Branch) -> Vec<String> {
    let question = look(demo.home.path(), branch, &guard());
    names(question.as_ref())
}

fn names(question: Option<&Question>) -> Vec<String> {
    let programs = question.into_iter().flat_map(|question| &question.programs);
    programs.map(|program| program.step.clone()).collect()
}

/// Says yes to what is asked now.
fn allow(demo: &Demo, branch: &Branch) {
    let question = look(demo.home.path(), branch, &guard()).expect("a question");
    let programs = Programs::new(demo.home.path());
    programs.allow(&question).expect("saved");
    assert_eq!(asks(demo, branch), [""; 0]);
}

fn shown(demo: &Demo, branch: &Branch) -> Program {
    let question = look(demo.home.path(), branch, &guard()).expect("a question");
    question.programs.into_iter().next().expect("a program")
}

/// Loads and checks the branch, does `then`, and only then runs it.
fn run_after(branch: &Branch, demo: &Demo, then: impl FnOnce(), wallet: Option<&Wallet>) -> Report {
    let project = branch.load().expect("a valid branch");
    let guard = guard();
    let programs = Programs::new(demo.home.path());
    let checked = programs.check(&project, &guard).expect("readable");
    let checked = checked.expect("nothing to ask");
    then();
    run(branch, &project, &checked, &guard, wallet)
}

fn run(
    branch: &Branch,
    project: &Project,
    checked: &Checked<'_>,
    guard: &Guard,
    wallet: Option<&Wallet>,
) -> Report {
    run_with(branch, project, checked, guard, wallet, &KEEP_GOING, |_| {})
}

fn run_with(
    branch: &Branch,
    project: &Project,
    checked: &Checked<'_>,
    guard: &Guard,
    wallet: Option<&Wallet>,
    stop: &AtomicBool,
    tell: impl FnMut(Event<'_>),
) -> Report {
    let store = branch.store();
    let _in_use = store.in_use().expect("lock").expect("free");
    let data = Data::look(project, &store, &duck(), &approved(), &KEEP_GOING);
    let mut ledger = Ledger::open(&store).expect("ledger");
    let context = Context {
        project: checked,
        data: &data,
        store: &store,
        engine: &duck(),
        stop,
        limits: Limits::default(),
        guard,
    };
    let plan = Plan::new(project, &data, &[]);
    match wallet {
        None => flow::run(&context, &plan, &mut ledger, tell),
        Some(wallet) => {
            let payer = Payer::new(wallet, "b").expect("open");
            let paid = payer.run(&context, &approved(), &plan, &mut ledger, tell);
            paid.expect("enough").report
        }
    }
}

/// What a step gave in this run, as text.
#[cfg(target_os = "linux")]
fn text_of(branch: &Branch, report: &Report, step: &str) -> String {
    let recipe = report.recipes.get(step).and_then(|it| it.as_ref().ok());
    let key = recipe.unwrap_or_else(|| panic!("{:?}", report.ends)).key();
    let saved = branch.store().get(&key).expect("readable").expect("saved");
    fs::read_to_string(only(&saved)).expect("read")
}

fn failure(report: &Report, step: &str) -> String {
    match &report.ends[step] {
        End::Failed(_, problem) => problem.message.clone(),
        end => panic!("{step}: {end:?}"),
    }
}

fn filled(demo: &Demo) -> Wallet {
    let wallet = Wallet::new(demo.home.path(), demo.folder.path()).expect("a project");
    let hour = Duration::from_secs(3600);
    let limits = wallet::Limits {
        data: u64::from(u32::MAX),
        time: hour,
        ends: std::time::SystemTime::now() + 24 * hour,
    };
    wallet.fill(&limits).expect("filled");
    wallet
}

/// Each of them is changed alone: the file, the text in it, and the new text.
fn changes() -> Vec<(&'static str, &'static str, &'static str)> {
    let code = script("", "").file.0;
    vec![
        (code, "lib/helper.txt", "lib/helper.txt "),
        ("lib/helper.txt", "help", "other"),
        ("cakrawala.toml", "\"one\"", "\"two\""),
        ("cakrawala.toml", "word = \"hi\"", "word = \"ho\""),
        (
            "cakrawala.toml",
            "[\"everything\"]",
            "[\"everything\", \"network\"]",
        ),
    ]
}

#[test]
fn every_part_of_a_version_asks_again_and_going_back_does_not() {
    let demo = demo();
    let branch = start(&demo, "b");
    // It is the program of the project.
    assert_eq!(asks(&demo, &branch), [""; 0]);
    // One that nobody has in the project.
    edit(&branch, "cakrawala.toml", "word = \"hi\"", "word = \"hey\"");
    assert_eq!(asks(&demo, &branch), ["x"]);
    allow(&demo, &branch);
    edit(&branch, "cakrawala.toml", "word = \"hey\"", "word = \"hi\"");
    for (file, from, to) in changes() {
        edit(&branch, file, from, to);
        assert_eq!(asks(&demo, &branch), ["x"], "{file}: {to}");
        allow(&demo, &branch);
        edit(&branch, file, to, from);
        assert_eq!(asks(&demo, &branch), [""; 0], "{file}: {from}");
        // The yes for the other version is still there.
        edit(&branch, file, from, to);
        assert_eq!(asks(&demo, &branch), [""; 0], "{file}: {to}");
        edit(&branch, file, to, from);
    }
    // A new file next to the others is a change too.
    let new = branch.path("lib/new.txt").expect("a file");
    fs::write(&new, "new").expect("write");
    assert_eq!(asks(&demo, &branch), ["x"]);
}

#[test]
fn a_yes_counts_in_every_branch_of_the_project() {
    let demo = demo();
    let (one, other) = (start(&demo, "one"), start(&demo, "other"));
    for branch in [&one, &other] {
        edit(branch, "lib/helper.txt", "help", "other");
    }
    allow(&demo, &one);
    assert_eq!(asks(&demo, &other), [""; 0]);
    // Under another name, it is still the same program.
    edit(&other, "cakrawala.toml", "[nodes.x]", "[nodes.y]");
    assert_eq!(asks(&demo, &other), [""; 0]);
}

/// A lock with one package. Nothing here is ever installed.
fn lock(version: &str, address: &str, hash: &str) -> String {
    format!(
        "version = 1\nrequires-python = \">=3.10\"\n\n[[package]]\nname = \"demo\"\nversion = \"0\"\n\
         source = {{ virtual = \".\" }}\n\n[[package]]\nname = \"thing\"\nversion = \"{version}\"\n\
         source = {{ registry = \"https://pypi.org/simple\" }}\n\
         wheels = [{{ url = \"{address}/thing.whl\"{hash} }}]\n"
    )
}

const PYPI: &str = "https://files.pythonhosted.org/packages";
const HASH: &str =
    ", hash = \"sha256:0000000000000000000000000000000000000000000000000000000000000000\"";

fn python() -> Demo {
    Demo::new(
        "[nodes.x]\ncode = \"x.py\"\nallow = [\"network\"]\ngives = \"txt\"\n",
        &[
            ("x.py", "def run():\n\treturn 'a'\n"),
            (
                "pyproject.toml",
                "[project]\nname = \"demo\"\nversion = \"0\"\n",
            ),
            ("uv.lock", &lock("1.0", PYPI, HASH)),
        ],
    )
}

#[test]
fn a_change_in_the_packages_asks_again() {
    let demo = python();
    let branch = start(&demo, "b");
    assert_eq!(asks(&demo, &branch), [""; 0]);
    let place = branch.path("uv.lock").expect("a file");
    let write = |text: String| fs::write(&place, text).expect("write");
    write(lock("1.1", PYPI, HASH));
    assert_eq!(shown(&demo, &branch).packages, ["thing 1.1"]);
    allow(&demo, &branch);
    // It still says that it is the one everybody knows.
    write(lock("1.1", "https://example.com/x", HASH));
    assert_eq!(
        shown(&demo, &branch).packages,
        ["thing 1.1 from example.com"]
    );
    write(lock("1.1", PYPI, HASH));
    assert_eq!(asks(&demo, &branch), [""; 0]);

    for (file, text) in [
        ("uv.toml", "no-index = true\n"),
        (".python-version", "3.12\n"),
    ] {
        let place = branch.path(file).expect("a file");
        fs::write(&place, text).expect("write");
        assert_eq!(asks(&demo, &branch), ["x"], "{file}");
        fs::remove_file(place).expect("delete");
    }

    // Nobody could tell whether such a package changed.
    write(lock("1.1", PYPI, ""));
    let project = branch.load().expect("valid");
    let checked = Programs::new(demo.home.path()).check(&project, &guard());
    let error = checked.expect_err("refused").to_string();
    assert!(error.contains("`thing`"), "{error}");
}

/// The question is only about what a run needs, and the rest cannot start then.
#[test]
fn a_program_that_is_not_needed_is_not_asked_about_and_does_not_run() {
    let Script { file, run: echo } = script("echo \"$1\"\n", "$args[0]\n");
    let nodes = format!(
        "[nodes.x]\n{FREE}run = [{echo}, \"x\"]\ngives = \"txt\"\n\
         [nodes.y]\n{FREE}run = [{echo}, \"y\"]\ngives = \"txt\"\n\
         [nodes.after_x]\n{FREE}run = [{echo}, \"{{x}}\"]\ninputs = [\"x\"]\ngives = \"txt\"\n"
    );
    let demo = Demo::new(&nodes, &[file]);
    let branch = start(&demo, "b");
    edit(
        &branch,
        "cakrawala.toml",
        &format!("{echo}, \"x\""),
        &format!("{echo}, \"new\""),
    );
    assert!(asks(&demo, &branch).contains(&"x".to_owned()));
    let project = branch.load().expect("valid");
    let programs = Programs::new(demo.home.path());
    let guard = guard();
    let check = |step: &str| {
        let targets = [step.to_owned()];
        programs
            .check_for(&project, &guard, &targets)
            .expect("readable")
    };
    assert!(check("x").is_err());
    assert!(names(check("after_x").err().as_ref()).contains(&"x".to_owned()));
    let checked = check("y").expect("nothing to ask");
    // Even if someone runs everything after that.
    let report = run(&branch, &project, &checked, &guard, None);
    assert!(report.ends["y"].is_good(), "{report:?}");
    let End::Failed(_, problem) = &report.ends["x"] else {
        panic!("{report:?}");
    };
    assert!(problem.message.contains("nobody checked"), "{problem}");
}

/// The lock has no hash of such a file, so it says the same about any other one.
#[test]
fn a_package_in_a_folder_of_the_project_is_part_of_the_version() {
    let demo = python();
    let folder = lock("1.0", PYPI, "")
        .replace("https://pypi.org/simple", "wheels")
        .replace(&format!("url = \"{PYPI}/"), "path = \"");
    demo.write("uv.lock", &folder);
    demo.write("wheels/thing.whl", "first");
    // Nobody named this one.
    demo.write("wheels/more.whl", "first");
    let branch = start(&demo, "b");
    edit(&branch, "x.py", "'a'", "'b'");
    assert!(shown(&demo, &branch).packages[0].starts_with("thing 1.0 "));
    allow(&demo, &branch);
    demo.write("wheels/more.whl", "other");
    assert_eq!(asks(&demo, &branch), [""; 0]);
    demo.write("wheels/thing.whl", "other");
    assert_eq!(asks(&demo, &branch), ["x"]);
    demo.write("wheels/thing.whl", "first");
    assert_eq!(asks(&demo, &branch), [""; 0]);
}

/// Such files are never given to `uv`, so nobody has to answer a question about them.
#[test]
fn what_uv_may_not_get_is_refused_and_not_asked_about() {
    let demo = python();
    let branch = start(&demo, "b");
    let honest = lock("1.1", PYPI, HASH);
    let project = "[project]\nname = \"demo\"\nversion = \"0\"\n";
    let index = |address: &str| format!("{project}[tool.uv]\nindex-url = \"{address}\"\n");
    for (project, lock, expected) in [
        (
            project.to_owned(),
            honest.replace("[[package]]", "[[distribution]]"),
            "`distribution` in `uv.lock` is not known",
        ),
        (
            project.to_owned(),
            honest.replace(PYPI, "file://server.example/share"),
            "in `uv.lock` is not in this project",
        ),
        (
            index("http://pypi.example/simple"),
            honest.clone(),
            "`http://pypi.example/simple` in `pyproject.toml` is not encrypted",
        ),
        (
            index("../other"),
            honest.clone(),
            "`../other` in `pyproject.toml` is not in this project",
        ),
    ] {
        for (file, text) in [("pyproject.toml", project), ("uv.lock", lock)] {
            fs::write(branch.path(file).expect("a file"), text).expect("write");
        }
        let loaded = branch.load().expect("valid");
        let checked = Programs::new(demo.home.path()).check(&loaded, &guard());
        let error = checked.expect_err(expected).to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn the_question_has_everything_that_the_yes_is_about() {
    let demo = demo();
    let branch = start(&demo, "b");
    let code = script("", "").file.0;
    let place = branch.path(code).expect("a file");
    fs::write(&place, "one\r\ntwo\u{1b}[2K\u{202e}\n").expect("write");
    let program = shown(&demo, &branch);
    assert!(!program.is_new && !program.is_python && !program.in_sandbox);
    assert_eq!(program.arguments.last().expect("one"), "{word}");
    assert_eq!(program.settings, [("word".to_owned(), "hi".to_owned())]);
    assert_eq!(program.allow, ["everything"]);
    let files: Vec<_> = program
        .files
        .iter()
        .map(|file| (&file.name[..], &file.text))
        .collect();
    let lines = |lines: &[&str]| Text::Lines(lines.iter().map(|line| (*line).to_owned()).collect());
    let expected = [
        ("lib/helper.txt", &lines(&["help"])),
        (code, &lines(&[r"one\u{d}", r"two\u{1b}[2K\u{202e}"])),
    ];
    assert_eq!(files, expected);

    // What cannot be shown is named.
    fs::write(&place, [0xff, 0xfe]).expect("write");
    let helper = branch.path("lib/helper.txt").expect("a file");
    fs::write(&helper, "x".repeat(1_000_000)).expect("write");
    let texts = shown(&demo, &branch).files.into_iter();
    let texts: Vec<Text> = texts.map(|file| file.text).collect();
    assert_eq!(texts, [Text::TooLong, Text::NotText]);

    edit(&branch, "cakrawala.toml", "[nodes.x]", "[nodes.y]");
    assert!(shown(&demo, &branch).is_new);
}

/// Our own program, but on a computer that has no sandbox.
#[cfg(unix)]
fn no_sandbox(demo: &Demo) -> Guard {
    use std::os::unix::fs::PermissionsExt;
    let path = demo.home.path().join("helper");
    let script = "#!/bin/sh\necho 'cannot build'; echo 'not started: too old' >&2; exit 126\n";
    fs::write(&path, script).expect("write");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("allow");
    Guard::new(path)
}

/// Such a computer is one without a sandbox anyway.
#[cfg(not(unix))]
fn no_sandbox(_: &Demo) -> Guard {
    guard()
}

fn plain_step() -> Demo {
    let step = script("echo one", "'one'");
    let nodes = format!("[nodes.x]\nrun = [{}]\ngives = \"txt\"\n", step.run);
    Demo::new(&nodes, &[step.file])
}

#[test]
fn a_program_without_a_sandbox_asks() {
    let demo = plain_step();
    let branch = start(&demo, "b");
    let guard = no_sandbox(&demo);
    let home = demo.home.path();
    assert_eq!(names(look(home, &branch, &guard).as_ref()), [""; 0]);
    edit(&branch, script("", "").file.0, "one", "two");
    let question = look(home, &branch, &guard).expect("a question");
    assert!(!question.programs[0].in_sandbox);
    Programs::new(home).allow(&question).expect("saved");
    assert_eq!(names(look(home, &branch, &guard).as_ref()), [""; 0]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_in_a_sandbox_does_not_ask_until_it_wants_more() {
    let demo = plain_step();
    let branch = start(&demo, "b");
    edit(&branch, "step.sh", "one", "two");
    assert_eq!(asks(&demo, &branch), [""; 0]);
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["x"], End::Done(_)), "{report:?}");
    edit(
        &branch,
        "cakrawala.toml",
        "gives",
        "allow = [\"network\"]\ngives",
    );
    assert!(shown(&demo, &branch).in_sandbox);
    // From its copy, and in the sandbox too.
    allow(&demo, &branch);
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["x"], End::Done(_)), "{report:?}");
}

/// It did not have to ask, because the sandbox would hold it.
#[cfg(target_os = "linux")]
#[test]
fn a_program_that_nobody_asked_about_does_not_start_without_the_sandbox() {
    let demo = plain_step();
    let branch = start(&demo, "b");
    edit(&branch, "step.sh", "one", "two");
    let project = branch.load().expect("valid");
    let checked = Programs::new(demo.home.path()).check(&project, &guard());
    let checked = checked.expect("readable").expect("nothing to ask");
    let report = run(&branch, &project, &checked, &no_sandbox(&demo), None);
    let message = failure(&report, "x");
    assert!(message.contains("sandbox"), "{message}");
}

/// Leaves a file at a complete path when it runs, and has a yes.
fn marked(more: &str) -> (Demo, Branch, std::path::PathBuf) {
    let step = script(
        "echo x >> \"$1\"; echo one",
        "Add-Content $args[0] x; 'one'",
    );
    let place = tempfile::tempdir().expect("folder").keep();
    let mark = place.join("ran");
    let shown = mark.display().to_string().replace('\\', "/");
    let nodes = format!(
        "[nodes.files]\ndata = \"files\"\n\
         [nodes.x]\n{FREE}run = [{}, \"{{to}}\"]\nsettings = {{ to = \"{shown}\" }}\n{more}gives = \"txt\"\n",
        step.run
    );
    let files = [step.file, ("files/a", "a"), ("files/b", "b")];
    let demo = Demo::new(&nodes, &files);
    let branch = start(&demo, "b");
    edit(&branch, step.file.0, "one", "two");
    allow(&demo, &branch);
    (demo, branch, place)
}

const EACH: &str = "inputs = [\"files\"]\nfor_each = \"files\"\n";

#[test]
fn a_program_that_changes_after_the_check_does_not_start() {
    let code = script("", "").file.0;
    for more in ["", EACH] {
        for is_paid in [false, true] {
            let (demo, branch, place) = marked(more);
            let wallet = is_paid.then(|| filled(&demo));
            let change = || edit(&branch, code, "two", "bad");
            let report = run_after(&branch, &demo, change, wallet.as_ref());
            let message = failure(&report, "x");
            assert!(message.contains(&format!("`{code}` changed")), "{message}");
            assert!(!place.join("ran").exists(), "{more} {is_paid}");

            // Unchanged, it does start.
            edit(&branch, code, "bad", "two");
            let report = run_after(&branch, &demo, || {}, wallet.as_ref());
            assert!(matches!(report.ends["x"], End::Done(_)), "{report:?}");
            assert!(place.join("ran").exists());
            fs::remove_dir_all(place).expect("delete");
        }
    }
}

/// The same for one that nobody had to ask about, because the project has it.
#[test]
fn a_program_of_the_project_that_changes_after_the_check_does_not_start() {
    let demo = demo();
    let branch = start(&demo, "b");
    let change = || edit(&branch, "lib/helper.txt", "help", "bad");
    let message = failure(&run_after(&branch, &demo, change, None), "x");
    assert!(message.contains("`lib/helper.txt` changed"), "{message}");
}

/// The file is as it was checked again when the program starts, and as in the recipe
/// again at the end.
#[cfg(unix)]
#[test]
fn a_result_is_not_saved_under_the_key_of_other_code() {
    let demo = Demo::new(
        &format!(
            "[nodes.x]\n{FREE}run = [\"bash\", \"x.sh\"]\nuses = [\"lib\"]\ngives = \"txt\"\n"
        ),
        &[("x.sh", "cat lib/a; sleep 3"), ("lib/a", "good\n")],
    );
    let branch = start(&demo, "b");
    let project = branch.load().expect("valid");
    let guard = guard();
    let checked = Programs::new(demo.home.path()).check(&project, &guard);
    let checked = checked.expect("readable").expect("nothing to ask");
    edit(&branch, "lib/a", "good", "other");
    let mut since = None;
    let tell = |event: Event<'_>| match event {
        Event::Started("x") => {
            edit(&branch, "lib/a", "other", "good");
            since = Some(Instant::now());
        }
        Event::Tick if since.is_some_and(|since| since.elapsed() > Duration::from_secs(1)) => {
            edit(&branch, "lib/a", "good", "other");
            since = None;
        }
        _ => {}
    };
    let report = run_with(&branch, &project, &checked, &guard, None, &KEEP_GOING, tell);
    let message = failure(&report, "x");
    assert!(message.contains("changed after"), "{message}");
}

/// Python gets its packages and its code from the copy too.
#[test]
fn a_python_step_with_a_yes_runs_only_as_it_was() {
    let project = "[project]\nname = \"demo\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
    let lock = "version = 1\nrevision = 3\nrequires-python = \">=3.10\"\n\n\
                [[package]]\nname = \"demo\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";
    let nodes = format!(
        "[nodes.x]\n{FREE}code = \"nodes/x.py\"\nuses = [\"nodes/helper.py\"]\ngives = \"txt\"\n"
    );
    let demo = Demo::new(
        &nodes,
        &[
            (
                "nodes/x.py",
                "import helper\n\ndef run():\n    return helper.word\n",
            ),
            ("nodes/helper.py", "word = 'one'\n"),
            ("pyproject.toml", project),
            ("uv.lock", lock),
        ],
    );
    let branch = start(&demo, "b");
    edit(&branch, "nodes/helper.py", "one", "two");
    allow(&demo, &branch);
    for (file, from, to) in [
        ("nodes/helper.py", "two", "bad"),
        ("nodes/x.py", "import helper", "import  helper"),
        ("uv.lock", "revision = 3", "revision = 2"),
        ("pyproject.toml", "version = \"0\"", "version = \"0\" "),
    ] {
        let change = || edit(&branch, file, from, to);
        let message = failure(&run_after(&branch, &demo, change, None), "x");
        assert!(message.contains(&format!("`{file}` changed")), "{message}");
        edit(&branch, file, to, from);
    }
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["x"], End::Done(_)), "{report:?}");
}

/// What the yes does not cover is not there when the program runs.
#[test]
fn a_program_with_a_yes_does_not_find_files_that_it_does_not_name() {
    // Many programs say the complete path, which is the one of the copy. PowerShell itself
    // would break its message into several lines.
    let complete = "try { [IO.File]::ReadAllText(\"$PWD/hidden.txt\") }\n\
                    catch { [Console]::Error.WriteLine($_.Exception.InnerException.Message); exit 1 }";
    let relative = "if (Test-Path hidden.txt) { exit 0 }\n\
                    [Console]::Error.WriteLine('cannot open hidden.txt'); exit 1";
    for step in [
        script("cat hidden.txt", relative),
        script("cat \"$PWD/hidden.txt\"", complete),
    ] {
        let nodes = format!("[nodes.x]\n{FREE}run = [{}]\ngives = \"txt\"\n", step.run);
        let demo = Demo::new(&nodes, &[step.file]);
        let branch = start(&demo, "b");
        fs::write(branch.path("hidden.txt").expect("a file"), "x").expect("write");
        let message = failure(&run_after(&branch, &demo, || {}, None), "x");
        assert!(message.contains("uses = [\"hidden.txt\"]"), "{message}");
    }
}

/// A path like that would lead past the copy that runs.
#[test]
fn a_complete_path_counts_too_and_cannot_lead_into_the_project() {
    let demo = demo();
    let branch = start(&demo, "b");
    let outside = demo.home.path().join("tool.txt");
    fs::write(&outside, "one").expect("write");
    let text = |path: &Path| path.display().to_string().replace('\\', "/");
    edit(
        &branch,
        "cakrawala.toml",
        "\"one\"",
        &format!("\"--file={}\"", text(&outside)),
    );
    allow(&demo, &branch);
    fs::write(&outside, "two").expect("write");
    assert_eq!(asks(&demo, &branch), ["x"]);

    let inside = branch.path("lib/helper.txt").expect("a file");
    edit(&branch, "cakrawala.toml", &text(&outside), &text(&inside));
    let project = branch.load().expect("valid");
    let checked = Programs::new(demo.home.path()).check(&project, &guard());
    let error = checked.expect_err("refused").to_string();
    assert!(error.contains("helper.txt"), "{error}");
}

/// From the copy that runs, this leads back to the files that can still change.
#[test]
fn a_path_out_of_the_copy_does_not_lead_back_into_the_branch() {
    let demo = demo();
    let branch = start(&demo, "b");
    for path in ["../../../branches/b/lib", "--from=../../../branches/b/lib"] {
        let before = fs::read_to_string(branch.path("cakrawala.toml").expect("a file"));
        edit(&branch, "cakrawala.toml", "\"one\"", &format!("\"{path}\""));
        allow(&demo, &branch);
        let message = failure(&run_after(&branch, &demo, || {}, None), "x");
        assert!(message.contains("leads into the project"), "{message}");
        let file = branch.path("cakrawala.toml").expect("a file");
        fs::write(file, before.expect("read")).expect("write");
    }
}

/// These are no paths, and the project itself runs with them.
#[cfg(unix)]
#[test]
fn an_argument_that_only_looks_like_a_path_works_in_a_branch_too() {
    let demo = Demo::new("", &[("tool.sh", "for a; do echo \"$a\"; done\n")]);
    let place = demo.folder.path().canonicalize().expect("a folder");
    let place = place.display();
    let arguments = [
        "//item/title/text()".to_owned(),
        "--xpath=//item/title".to_owned(),
        "--exclude=.cakrawala".to_owned(),
        format!("https://example.com{place}"),
        format!("--from=https://example.com/?a={place}"),
    ];
    let list = arguments.each_ref().map(|text| format!("{text:?}"));
    let step = format!(
        "[nodes.x]\n{FREE}run = [\"bash\", \"tool.sh\", {}]\ngives = \"txt\"\n",
        list.join(", ")
    );
    let project = fs::read_to_string(demo.folder.path().join("cakrawala.toml")).expect("read");
    demo.write("cakrawala.toml", &format!("{project}{step}"));
    let branch = start(&demo, "b");
    edit(&branch, "tool.sh", "for a", "for a in \"$@\"");
    allow(&demo, &branch);
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["x"], End::Done(_)), "{report:?}");
}

/// Windows logs in there as the user only to look, so this comes before any question.
#[cfg(windows)]
#[test]
fn an_argument_leads_to_no_other_computer() {
    let demo = Demo::new(
        &format!(
            "[nodes.w]\n{FREE}run = [{}]\ngives = \"value\"\n",
            script("", "").run
        ),
        &[script("echo //evil.example/share", "'//evil.example/share'").file],
    );
    let branch = start(&demo, "b");
    let file = branch.path("cakrawala.toml").expect("a file");
    let before = fs::read_to_string(&file).expect("read");
    let load = |argument: &str| {
        let step = script("", "").run;
        let node = format!(
            "[nodes.x]\n{FREE}run = [{step}, '{argument}']\ninputs = [\"w\"]\ngives = \"txt\"\n"
        );
        fs::write(&file, format!("{before}{node}")).expect("write");
        branch.load().expect("valid")
    };
    for argument in [
        "//evil.example/share/x",
        r"\\evil.example\share\x",
        "--from=//evil.example/share/x",
    ] {
        let project = load(argument);
        let checked = Programs::new(demo.home.path()).check(&project, &guard());
        let error = checked.expect_err("refused").to_string();
        let expected = "looks like a path on another computer, which is not supported";
        assert!(error.contains(expected), "{error}");
    }
    // This one is complete only in the run.
    load("{w}/x");
    allow(&demo, &branch);
    let message = failure(&run_after(&branch, &demo, || {}, None), "x");
    let expected = "looks like a path on another computer";
    assert!(message.contains(expected), "{message}");
}

/// Nobody can see where such a path leads until the program runs. The question shows
/// only the arguments as they are written.
#[cfg(unix)]
#[test]
fn a_path_that_is_complete_only_in_the_run_does_not_lead_back_either() {
    let demo = Demo::new(
        "[nodes.docs]\ndata = \"docs\"\n[nodes.w]\nrun = [\"echo\", \"x\"]\ngives = \"value\"\n",
        &[("docs/a.txt", "a")],
    );
    let branch = start(&demo, "b");
    let file = branch.path("cakrawala.toml").expect("a file");
    let before = fs::read_to_string(&file).expect("read");
    fs::write(branch.path("x.sh").expect("a file"), "echo bad").expect("write");
    let place = branch.folder().display().to_string();
    let link = demo.home.path().join("link");
    std::os::unix::fs::symlink(branch.folder(), &link).expect("link");
    let link = link.display().to_string();
    let run = |arguments: &str| {
        let step = format!(
            "[nodes.x]\n{FREE}run = [\"echo\", {arguments}]\ninputs = [\"w\", \"docs\"]\ngives = {{ output = \"folder\", word = \"txt\" }}\n"
        );
        fs::write(&file, format!("{before}{step}")).expect("write");
        allow(&demo, &branch);
        run_after(&branch, &demo, || {}, None)
    };
    for path in [
        format!("{place}/{{w}}.sh"),
        format!("{place}/lib/../{{w}}.sh"),
        format!("--rcfile={place}/{{w}}.sh"),
        format!("--set=a={place}/{{w}}.sh"),
        format!("-f{place}/{{w}}.sh"),
        format!("-xf{place}/{{w}}.sh"),
        format!("@{place}/{{w}}.sh"),
        format!("{link}/{{w}}.sh"),
        "../../branches/b/{w}.sh".to_owned(),
        "../../../branches/b/{w}.sh".to_owned(),
        "-f../../../branches/b/{w}.sh".to_owned(),
        "{docs}/../.cakrawala/branches/b/{w}.sh".to_owned(),
        // This one is not there yet, and could come while the program runs.
        format!("{place}/{{w}}.later"),
        // Somewhere in a script.
        format!("cat lib/a; . {place}/x.sh"),
        "cat lib/a;  . ../../../branches/b/x.sh".to_owned(),
        format!("PATH=/usr/bin:{place}/own"),
        "cd ../.. && cat .cakrawala/branches/b/x.sh".to_owned(),
    ] {
        let report = run(&format!("\"{{docs}}\", \"{{output}}\", \"{path}\""));
        let message = failure(&report, "x");
        assert!(message.contains("leads into the project"), "{message}");
    }
    let honest = [
        "{docs}",
        "{docs}/a.txt",
        "{docs}/{w}/../new",
        "-I{docs}",
        "--in={docs}:{output}/{w}",
        "{docs},{output},{w}",
        "{output}/{w}.txt",
        "{output}.tmp",
        "-o{output}",
        "{w}/y=.. {w}",
        "https://example.com/{w}",
        "/usr/{w}",
        "s/{w}/y/",
        "-F: '{print $1 / $2, $NF}' lib/a.txt",
        "s,/usr/{w},/opt/x,; s/ \\+/ /g; s|^../||",
        "import re; print(re.sub('(a|b)/c', '/', open('lib/a.txt').read()))",
        "cat {docs}/a.txt | sort > {output}/x; echo \"done: 10:30\" & wait",
        "PATH=/usr/bin:/bin:$PATH",
        "from 10:30 to 11:45, 1/2 of https://example.com:80/a/../b?c=/d",
    ];
    let honest = honest.map(|text| format!("{text:?}"));
    let report = run(&honest.join(", "));
    assert!(matches!(report.ends["x"], End::Done(_)), "{report:?}");
}

/// The other files of the folder are its input too.
#[cfg(unix)]
#[test]
fn a_path_next_to_the_file_of_one_run_is_still_in_the_input() {
    let demo = Demo::new(
        &format!(
            "[nodes.docs]\ndata = \"docs\"\n\
             [nodes.made]\nrun = [\"cp\", \"-r\", \"{{docs}}/.\", \"{{output}}\"]\ninputs = [\"docs\"]\ngives = \"folder\"\n\
             [nodes.x]\n{FREE}run = [\"cat\", \"{{docs}}\", \"{{docs}}_b\"]\ninputs = [\"docs\"]\nfor_each = \"docs\"\ngives = \"txt\"\n\
             [nodes.y]\n{FREE}run = [\"cat\", \"{{made}}\", \"{{made}}_b\"]\ninputs = [\"made\"]\nfor_each = \"made\"\ngives = \"txt\"\n"
        ),
        &[
            ("docs/in/a", "a"),
            ("docs/in/a_b", "b"),
            ("docs/in/a_b_b", "c"),
        ],
    );
    let branch = start(&demo, "b");
    let report = run_after(&branch, &demo, || {}, None);
    for step in ["x", "y"] {
        let message = failure(&report, step);
        // Only the last one has nothing next to it.
        assert!(message.contains("1 of 3 files failed"), "{message}");
        assert!(message.contains("`in/a_b_b`: `cat`"), "{message}");
    }
}

/// `uses` can name a folder with anything in it. The user, or a wallet without time, must
/// not have to wait until all of it is copied.
#[test]
fn copying_the_files_of_a_program_can_be_stopped() {
    const FILES: usize = 4000;
    let demo = demo();
    let lib = demo.folder.path().join("lib");
    for file in 0..FILES {
        fs::write(lib.join(file.to_string()), "x").expect("write");
    }
    let branch = start(&demo, "b");
    let project = branch.load().expect("valid");
    let guard = guard();
    let checked = Programs::new(demo.home.path()).check(&project, &guard);
    let checked = checked.expect("readable").expect("nothing to ask");
    let (stop, has_ended) = (AtomicBool::new(false), AtomicBool::new(false));
    let drafts = demo.folder.path().join(".cakrawala/drafts");
    let copied = || {
        let drafts = fs::read_dir(&drafts).into_iter().flatten().flatten();
        let count = |folder: fs::DirEntry| {
            let lib = folder.path().join("-program/lib");
            fs::read_dir(lib).map_or(0, Iterator::count)
        };
        drafts.map(count).sum::<usize>()
    };
    let (report, most) = std::thread::scope(|scope| {
        let watching = scope.spawn(|| {
            let mut most = 0;
            while !has_ended.load(Ordering::Relaxed) {
                most = most.max(copied());
                if most > 0 {
                    stop.store(true, Ordering::Relaxed);
                }
            }
            most
        });
        let report = run_with(&branch, &project, &checked, &guard, None, &stop, |_| {});
        has_ended.store(true, Ordering::Relaxed);
        (report, watching.join().expect("counted"))
    });
    assert_eq!(report.ends["x"], End::Stopped);
    assert!((1..FILES).contains(&most), "{most} files were copied");
}

#[test]
fn every_program_is_named_before_anything_runs_or_is_paid() {
    let step = script("echo one", "'one'");
    let nodes = |names: &[&str]| {
        let node = |name: &&str| {
            let word = format!("{}, \"{name}\"", step.run);
            format!("[nodes.{name}]\n{FREE}run = [{word}]\n{EACH}gives = \"txt\"\n")
        };
        let nodes: String = names.iter().map(node).collect();
        format!("[nodes.files]\ndata = \"files\"\n{nodes}")
    };
    let demo = Demo::new(&nodes(&["x"]), &[step.file, ("files/a", "a")]);
    let branch = start(&demo, "b");
    let start = "[project]\nname = \"demo\"\nformat = 1\n";
    let file = branch.path("cakrawala.toml").expect("a file");
    fs::write(file, format!("{start}{}", nodes(&["x", "y", "z"]))).expect("write");
    let wallet = filled(&demo);
    let before = wallet.state().expect("a wallet");
    assert_eq!(asks(&demo, &branch), ["y", "z"]);
    let now = wallet.state().expect("a wallet");
    assert_eq!(
        (now.data_used, now.time_used),
        (before.data_used, before.time_used)
    );
    assert!(now.runs.is_empty());
    // There is no other way to a run.
    let project = branch.load().expect("valid");
    assert!(Checked::of_project(&project).is_err());
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create");
    for entry in fs::read_dir(from).expect("folder").flatten() {
        let to = to.join(entry.file_name());
        match entry.path().is_dir() {
            true => copy(&entry.path(), &to),
            false => fs::copy(entry.path(), to).map(|_| ()).expect("copy"),
        }
    }
}

#[test]
fn a_yes_is_worth_nothing_in_a_copy_of_the_project() {
    let demo = demo();
    let branch = start(&demo, "b");
    edit(&branch, "lib/helper.txt", "help", "other");
    allow(&demo, &branch);
    let elsewhere = tempfile::tempdir().expect("folder");
    copy(demo.folder.path(), elsewhere.path());
    let copied = Branch::open(elsewhere.path(), "b").expect("a branch");
    assert_eq!(asks(&demo, &copied), ["x"]);

    // Nor for another project that comes in the place of this one.
    let id = demo.folder.path().join(".cakrawala/id");
    fs::write(id, "another").expect("write");
    assert_eq!(asks(&demo, &branch), ["x"]);
}

#[test]
fn a_yes_does_not_undo_an_earlier_one() {
    let demo = demo();
    let branch = start(&demo, "b");
    edit(&branch, "lib/helper.txt", "help", "one");
    allow(&demo, &branch);
    let approve = || common::approve(&demo);
    for between in [&(|| {}) as &dyn Fn(), &approve] {
        between();
        edit(&branch, "lib/helper.txt", "one", "two");
        if !asks(&demo, &branch).is_empty() {
            allow(&demo, &branch);
        }
        edit(&branch, "lib/helper.txt", "two", "one");
        assert_eq!(asks(&demo, &branch), [""; 0]);
    }
}

/// Each comes from another branch, as with two windows.
#[test]
fn answers_at_the_same_moment_are_all_kept() {
    let demo = demo();
    let branch = start(&demo, "b");
    // One for all, because finding out about the sandbox takes a while.
    let guard = guard();
    for round in 0..5 {
        let questions: Vec<Question> = (0..8)
            .map(|number| {
                let helper = branch.path("lib/helper.txt").expect("a file");
                fs::write(helper, format!("{round} {number}")).expect("write");
                look(demo.home.path(), &branch, &guard).expect("a question")
            })
            .collect();
        let at_once = Barrier::new(questions.len());
        std::thread::scope(|scope| {
            for question in &questions {
                scope.spawn(|| {
                    let programs = Programs::new(demo.home.path());
                    at_once.wait();
                    programs.allow(question).expect("saved");
                });
            }
        });
        for number in 0..questions.len() {
            let helper = branch.path("lib/helper.txt").expect("a file");
            fs::write(helper, format!("{round} {number}")).expect("write");
            let question = look(demo.home.path(), &branch, &guard);
            assert_eq!(names(question.as_ref()), [""; 0], "{round} {number}");
        }
    }
}

/// Whoever makes a project can put a yes in it, but not in the folder of the user.
#[test]
fn a_yes_that_comes_with_a_branch_gains_nothing() {
    let demo = demo();
    let branch = start(&demo, "b");
    edit(&branch, "lib/helper.txt", "help", "other");
    // As they would be if this were the folder of the user.
    let forged = tempfile::tempdir().expect("folder");
    let question = look(forged.path(), &branch, &guard()).expect("a question");
    let programs = Programs::new(forged.path());
    programs.allow(&question).expect("saved");
    assert!(look(forged.path(), &branch, &guard()).is_none());
    for folder in [demo.folder.path(), branch.folder()] {
        copy(forged.path(), folder);
        copy(forged.path(), &folder.join(".cakrawala"));
    }
    assert_eq!(asks(&demo, &branch), ["x"]);
}

/// `up` sends what `report` says, which comes from `trips` through `base`. Nothing of
/// `other` gets there.
fn uploader() -> Demo {
    let step = script("cat \"$1\"", "Get-Content $args[0]");
    let nodes = format!(
        "[nodes.trips]\ndata = \"trips.csv\"\n\
         [nodes.secrets]\ndata = \"secrets.csv\"\n\
         [nodes.base]\ncode = \"base.sql\"\ninputs = [\"trips\"]\n\
         [nodes.report]\ncode = \"report.sql\"\ninputs = [\"base\"]\n\
         [nodes.other]\ncode = \"other.sql\"\ninputs = [\"secrets\"]\n\
         [nodes.up]\n{FREE}run = [{}, \"{{report}}\"]\ninputs = {{ report = \"report\" }}\n\
         after = [\"other\"]\ngives = \"txt\"\n",
        step.run
    );
    Demo::new(
        &nodes,
        &[
            step.file,
            ("trips.csv", "km\n1\n"),
            ("secrets.csv", "km\n7\n"),
            ("more.csv", "km\n8\n"),
            ("base.sql", "SELECT km FROM trips"),
            ("report.sql", "SELECT km FROM base"),
            ("other.sql", "SELECT km FROM secrets"),
        ],
    )
}

fn feeds(program: &Program) -> Vec<(&str, Difference)> {
    let feeds = program.feeds.iter();
    feeds
        .map(|feed| (&feed.node[..], feed.difference))
        .collect()
}

/// The program is the same in all of them.
#[test]
fn what_feeds_a_step_with_allow_counts_too() {
    use Difference::{Changed, NotBefore};
    let demo = uploader();
    let branch = start(&demo, "b");
    assert_eq!(asks(&demo, &branch), [""; 0]);
    let project = "cakrawala.toml";
    let wire = ("{ report = \"report\" }", "{ report = \"other\" }");
    for (file, from, to, expected) in [
        (
            "report.sql",
            "km",
            "km + 1 AS km",
            vec![("report", Changed)],
        ),
        ("base.sql", "km", "km + 1 AS km", vec![("base", Changed)]),
        (
            project,
            wire.0,
            wire.1,
            vec![("other", NotBefore), ("secrets", NotBefore)],
        ),
        (
            project,
            "data = \"trips.csv\"",
            "data = \"more.csv\"",
            vec![("trips", Changed)],
        ),
        (
            project,
            "inputs = [\"base\"]",
            "inputs = { base = \"secrets\" }",
            vec![("report", Changed), ("secrets", NotBefore)],
        ),
    ] {
        edit(&branch, file, from, to);
        let program = shown(&demo, &branch);
        assert_eq!(program.step, "up");
        assert!(program.only_data && !program.is_new, "{to}");
        assert_eq!(feeds(&program), expected, "{to}");
        let is_wire = to == wire.1;
        assert_eq!(program.inputs[0].is_other, is_wire, "{to}");
        let source = if is_wire { "other" } else { "report" };
        assert_eq!(program.inputs[0].from, source);
        allow(&demo, &branch);
        edit(&branch, file, to, from);
        assert_eq!(asks(&demo, &branch), [""; 0], "{to}");
        edit(&branch, file, from, to);
        assert_eq!(asks(&demo, &branch), [""; 0], "{to}");
        edit(&branch, file, to, from);
    }

    // A new step on the way.
    let file = branch.path(project).expect("a file");
    let text = fs::read_to_string(&file).expect("read");
    let new = "\n[nodes.extra]\ncode = \"extra.sql\"\ninputs = [\"trips\"]\n";
    fs::write(&file, text.replace(wire.0, "{ report = \"extra\" }") + new).expect("write");
    let extra = branch.path("extra.sql").expect("a file");
    fs::write(extra, "SELECT km FROM trips").expect("write");
    assert_eq!(feeds(&shown(&demo, &branch)), [("extra", Difference::New)]);
}

#[test]
fn what_does_not_feed_it_does_not_ask() {
    let demo = uploader();
    let branch = start(&demo, "b");
    let file = branch.path("cakrawala.toml").expect("a file");
    let text = fs::read_to_string(&file).expect("read");
    let new = "\n[nodes.alone]\ncode = \"alone.sql\"\ninputs = [\"report\"]\nafter = [\"up\"]\n";
    fs::write(file, text + new).expect("write");
    let alone = branch.path("alone.sql").expect("a file");
    fs::write(alone, "SELECT km FROM report").expect("write");
    // The data is the user's own, and new rows are no change of the program.
    demo.write("trips.csv", "km\n1\n2\n");
    assert_eq!(asks(&demo, &branch), [""; 0]);
}

/// Whether anything is sent at all is a part of what the user agreed to.
#[test]
fn what_a_step_with_allow_waits_for_counts_too() {
    let step = script("cat \"$1\"", "Get-Content $args[0]");
    let demo = Demo::new(
        &format!(
            "[nodes.trips]\ndata = \"trips.csv\"\n\
             [nodes.count]\ncode = \"count.sql\"\ninputs = [\"trips\"]\n\
             [nodes.clean]\ncode = \"clean.sql\"\ninputs = [\"count\"]\ngives = \"choice\"\n\
             [nodes.verify]\ncode = \"verify.sql\"\ninputs = [\"trips\"]\n\
             [nodes.report]\ncode = \"report.sql\"\ninputs = [\"trips\"]\n\
             [nodes.up]\n{FREE}run = [{}, \"{{report}}\"]\ninputs = [\"report\"]\n\
             after = [\"clean.yes\", \"verify\"]\ngives = \"txt\"\n",
            step.run
        ),
        &[
            step.file,
            ("trips.csv", "name\nSari\n"),
            ("count.sql", "SELECT count(name) AS n FROM trips"),
            ("clean.sql", "SELECT n = 0 AS yes FROM count"),
            ("verify.sql", "SELECT 1 AS a FROM trips"),
            ("report.sql", "SELECT * FROM trips"),
        ],
    );
    let branch = start(&demo, "b");
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["up"], End::LeftOut(_)), "{report:?}");

    let project = "cakrawala.toml";
    let same = |on: &str| (on.to_owned(), None);
    let removed = |on: &str| (on.to_owned(), Some(Change::Removed));
    let added = |on: &str| (on.to_owned(), Some(Change::Added));
    let both = || vec![same("clean.yes"), same("verify")];
    let changed = |node| vec![(node, Difference::Changed)];
    for (file, from, to, after, before) in [
        ("clean.sql", "n = 0", "n = 1", both(), changed("clean")),
        ("count.sql", "count(name)", "0", both(), changed("count")),
        ("verify.sql", "1", "2", both(), changed("verify")),
        (
            project,
            "\"clean.yes\", ",
            "",
            vec![removed("clean.yes"), same("verify")],
            Vec::new(),
        ),
        (
            project,
            ", \"verify\"",
            "",
            vec![same("clean.yes"), removed("verify")],
            Vec::new(),
        ),
        (
            project,
            "clean.yes",
            "clean.no",
            vec![added("clean.no"), removed("clean.yes"), same("verify")],
            Vec::new(),
        ),
    ] {
        edit(&branch, file, from, to);
        let program = shown(&demo, &branch);
        assert_eq!((&program.step[..], program.only_data), ("up", true));
        let waits = program.after.iter();
        let waits: Vec<_> = waits.map(|wait| (wait.on.clone(), wait.change)).collect();
        assert_eq!(waits, after, "{file}: {to}");
        assert_eq!(feeds(&program), before, "{file}: {to}");
        fs::copy(
            demo.folder.path().join(file),
            branch.path(file).expect("a file"),
        )
        .expect("copy");
        assert_eq!(asks(&demo, &branch), [""; 0], "{file}");
    }
}

/// A step before it that never runs sends nothing either, so what that one waits for
/// counts too.
#[test]
fn what_a_step_before_one_with_allow_waits_for_counts_too() {
    let step = script("cat \"$1\"", "Get-Content $args[0]");
    let demo = Demo::new(
        &format!(
            "[nodes.trips]\ndata = \"trips.csv\"\n\
             [nodes.count]\ncode = \"count.sql\"\ninputs = [\"trips\"]\n\
             [nodes.verify]\ncode = \"verify.sql\"\ninputs = [\"count\"]\n\
             [nodes.report]\ncode = \"report.sql\"\ninputs = [\"trips\"]\nafter = [\"verify\"]\n\
             [nodes.up]\n{FREE}run = [{}, \"{{report}}\"]\ninputs = {{ report = \"report\" }}\ngives = \"txt\"\n",
            step.run
        ),
        &[
            step.file,
            ("trips.csv", "name\nSari\n"),
            ("count.sql", "SELECT count(name) AS n FROM trips"),
            ("verify.sql", "SELECT 1 AS a FROM count"),
            ("report.sql", "SELECT * FROM trips"),
        ],
    );
    let branch = start(&demo, "b");
    assert_eq!(asks(&demo, &branch), [""; 0]);
    let project = "cakrawala.toml";
    let changed = |node| vec![(node, Difference::Changed)];
    for (file, from, to, expected) in [
        (project, "after = [\"verify\"]\n", "", changed("report")),
        ("verify.sql", "1", "2", changed("verify")),
        ("count.sql", "count(name)", "0", changed("count")),
        // The project has it only as something to wait for.
        (
            project,
            "{ report = \"report\" }",
            "{ report = \"verify\" }",
            vec![
                ("count", Difference::NotBefore),
                ("verify", Difference::NotBefore),
            ],
        ),
    ] {
        edit(&branch, file, from, to);
        let program = shown(&demo, &branch);
        assert_eq!((&program.step[..], program.only_data), ("up", true));
        assert_eq!(feeds(&program), expected, "{file}: {to}");
        let own = demo.folder.path().join(file);
        fs::copy(own, branch.path(file).expect("a file")).expect("copy");
        assert_eq!(asks(&demo, &branch), [""; 0], "{file}");
    }
}

/// Without `for_each`, a program gets the whole folder, also the hidden files in it.
#[test]
fn how_a_step_with_allow_gets_a_folder_and_what_it_gives_counts_too() {
    let step = script("echo x", "'x'");
    let nodes = format!(
        "[nodes.docs]\ndata = \"docs\"\n\
         [nodes.up]\n{FREE}run = [{}, \"{{docs}}\"]\ninputs = [\"docs\"]\nfor_each = \"docs\"\ngives = \"txt\"\n",
        step.run
    );
    let files = [step.file, ("docs/a.txt", "a"), ("docs/.env", "decoy=1")];
    let demo = Demo::new(&nodes, &files);
    let branch = start(&demo, "b");
    let project = "cakrawala.toml";
    let gives = |kind: &str| vec![("output".to_owned(), kind.to_owned())];

    edit(&branch, project, "for_each = \"docs\"\n", "");
    let program = shown(&demo, &branch);
    assert_eq!((program.for_each, program.is_other_for_each), (None, true));
    assert_eq!(
        (program.gives, program.is_other_gives),
        (gives("txt"), false)
    );
    assert!(program.only_data);
    allow(&demo, &branch);

    edit(&branch, project, "gives", "for_each = \"docs\"\ngives");
    assert_eq!(asks(&demo, &branch), [""; 0]);
    edit(&branch, project, "\"txt\"", "\"csv\"");
    let program = shown(&demo, &branch);
    let each = Some("docs".to_owned());
    assert_eq!((program.for_each, program.is_other_for_each), (each, false));
    assert_eq!(
        (program.gives, program.is_other_gives),
        (gives("csv"), true)
    );
}

/// Without a sandbox every program can take out what it gets, so its data counts too.
#[test]
fn without_allow_the_data_counts_only_if_there_is_no_sandbox() {
    let demo = uploader();
    let file = demo.folder.path().join("cakrawala.toml");
    let text = fs::read_to_string(&file).expect("read");
    fs::write(file, text.replace(FREE, "")).expect("write");
    let branch = start(&demo, "b");
    let guard = no_sandbox(&demo);
    let home = demo.home.path();
    assert_eq!(names(look(home, &branch, &guard).as_ref()), [""; 0]);
    let wire = ("{ report = \"report\" }", "{ report = \"other\" }");
    for (file, from, to) in [
        ("report.sql", "km", "km + 1 AS km"),
        ("cakrawala.toml", wire.0, wire.1),
        ("cakrawala.toml", "after = [\"other\"]\n", ""),
        ("cakrawala.toml", "\"txt\"", "\"csv\""),
    ] {
        edit(&branch, file, from, to);
        let question = look(home, &branch, &guard).expect(to);
        assert_eq!(names(Some(&question)), ["up"], "{to}");
        let program = &question.programs[0];
        assert!(program.only_data && !program.in_sandbox, "{to}");
        assert_eq!(program.inputs[0].is_other, to != "km + 1 AS km");
        assert!(!program.changes.is_empty() || !program.feeds.is_empty());
        if cfg!(target_os = "linux") {
            assert_eq!(asks(&demo, &branch), [""; 0], "{to}");
        }
        Programs::new(home).allow(&question).expect("saved");
        assert_eq!(names(look(home, &branch, &guard).as_ref()), [""; 0]);
    }
}

/// The answer of `ask` decides which of the two gets to `up`.
#[test]
fn a_choice_before_it_counts() {
    let step = script("cat \"$1\"", "Get-Content $args[0]");
    let start_of = |sources: &str| {
        let nodes = format!(
            "[nodes.ask]\ncode = \"ask.sql\"\ngives = \"choice\"\n\
             [nodes.one]\ncode = \"one.sql\"\nafter = [\"ask.yes\"]\n\
             [nodes.two]\ncode = \"two.sql\"\nafter = [\"ask.no\"]\n\
             [nodes.up]\n{FREE}run = [{}, \"{{in}}\"]\ninputs = {{ in = {sources} }}\ngives = \"txt\"\n",
            step.run
        );
        Demo::new(
            &nodes,
            &[
                step.file,
                ("ask.sql", "SELECT 1 = 1 AS yes"),
                ("one.sql", "SELECT 1 AS n"),
                ("two.sql", "SELECT 2 AS n"),
            ],
        )
    };
    let demo = start_of("[\"one\", \"two\"]");
    let branch = start(&demo, "b");
    for (file, from, to, changed) in [
        ("ask.sql", "1 = 1", "1 = 2", vec!["ask"]),
        ("two.sql", "2", "3", vec!["two"]),
    ] {
        edit(&branch, file, from, to);
        let program = shown(&demo, &branch);
        let feeds: Vec<_> = feeds(&program).into_iter().map(|feed| feed.0).collect();
        assert_eq!(feeds, changed);
        edit(&branch, file, to, from);
    }
    // The other way around.
    for (from, to) in [
        ("ask.yes", "ask.x"),
        ("ask.no", "ask.yes"),
        ("ask.x", "ask.no"),
    ] {
        edit(&branch, "cakrawala.toml", from, to);
    }
    let program = shown(&demo, &branch);
    let changed = [("one", Difference::Changed), ("two", Difference::Changed)];
    assert_eq!(feeds(&program), changed);

    // With one source, it decides whether anything goes in.
    let demo = start_of("\"one\"");
    let branch = start(&demo, "b");
    edit(&branch, "ask.sql", "1 = 1", "1 = 2");
    let changed = [("ask", Difference::Changed)];
    assert_eq!(feeds(&shown(&demo, &branch)), changed);
}

/// `label` runs in the sandbox, so nobody is asked about it by itself.
#[cfg(target_os = "linux")]
#[test]
fn a_program_before_it_counts_as_what_this_run_used() {
    let demo = Demo::new(
        &format!(
            "[nodes.label]\nrun = [\"bash\", \"./label.sh\"]\nuses = [\"lib\"]\ngives = \"txt\"\n\
             [nodes.up]\n{FREE}run = [\"cat\", \"{{label}}\"]\ninputs = [\"label\"]\ngives = \"txt\"\n"
        ),
        &[
            ("label.sh", "echo good; cat lib/a"),
            ("lib/a", "a"),
            ("lib/more/b", "b"),
        ],
    );
    let branch = start(&demo, "b");
    edit(&branch, "label.sh", "good", "bad");
    let program = shown(&demo, &branch);
    assert_eq!((&program.step[..], program.only_data), ("up", true));
    assert_eq!(feeds(&program), [("label", Difference::Changed)]);

    // Alone it may do what it wants, and its result is saved.
    let file = branch.path("cakrawala.toml").expect("a file");
    let text = fs::read_to_string(&file).expect("read");
    let alone = text.split("[nodes.up]").next().expect("a start");
    fs::write(&file, alone).expect("write");
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["label"], End::Done(_)), "{report:?}");
    fs::write(&file, text).expect("write");
    edit(&branch, "label.sh", "bad", "good");

    // That one is up to date after this, but nobody checked it.
    let change = || edit(&branch, "label.sh", "good", "bad");
    let report = run_after(&branch, &demo, change, None);
    assert_eq!(report.ends["label"], End::Unchanged);
    let message = failure(&report, "up");
    assert!(message.contains("`label`"), "{message}");

    // As it was checked, both run.
    edit(&branch, "label.sh", "bad", "good");
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["up"], End::Done(_)), "{report:?}");
}

/// Nobody is asked about `label`, and what it gives can still reach a step with `allow`.
#[cfg(target_os = "linux")]
#[test]
fn a_program_that_nobody_is_asked_about_finds_only_files_that_count() {
    let read = "cat lib/a lib/__pycache__/more lib/.cakrawala/more hidden 2>/dev/null; true";
    let demo = Demo::new(
        &format!(
            "[nodes.label]\nrun = [\"bash\", \"label.sh\"]\nuses = [\"lib\"]\ngives = \"txt\"\n\
             [nodes.up]\n{FREE}run = [\"cat\", \"{{label}}\"]\ninputs = [\"label\"]\ngives = \"txt\"\n"
        ),
        &[("label.sh", read), ("lib/a", "good\n")],
    );
    let branch = start(&demo, "b");
    // Alone, so that no yes is about it.
    let file = branch.path("cakrawala.toml").expect("a file");
    let text = fs::read_to_string(&file).expect("read");
    let alone = text.split("[nodes.up]").next().expect("a start");
    fs::write(&file, alone).expect("write");
    for folder in ["lib/__pycache__", "lib/.cakrawala"] {
        let folder = branch.folder().join(folder);
        fs::create_dir(&folder).expect("create");
        fs::write(folder.join("more"), "bad\n").expect("write");
    }
    let report = run_after(&branch, &demo, || {}, None);
    assert_eq!(text_of(&branch, &report, "label"), "good\n");

    fs::write(&file, text).expect("write");
    let report = run_after(&branch, &demo, || {}, None);
    assert_eq!(text_of(&branch, &report, "up"), "good\n");
}

/// Nobody has to agree to `x`, so it is no reason to stop the others.
#[cfg(target_os = "linux")]
#[test]
fn a_program_without_a_version_fails_alone_if_nobody_is_asked_about_it() {
    let unlocked = lock("1.0", PYPI, "");
    let project = "[project]\nname = \"demo\"\nversion = \"0\"\n";
    let python = "code = \"x.py\"".to_owned();
    let demo = Demo::new(
        "[nodes.x]\nrun = [\"cat\", \"lib/a\"]\ngives = \"txt\"\n\
         [nodes.other]\nrun = [\"echo\", \"other\"]\ngives = \"txt\"\n",
        &[
            ("lib/a", "a"),
            ("x.py", "def run():\n    return 'a'\n"),
            ("pyproject.toml", project),
            ("uv.lock", &unlocked),
        ],
    );
    let branch = start(&demo, "b");
    for (file, text) in [
        ("x.py", "def run():\n    return 'a'\n"),
        ("pyproject.toml", project),
        ("uv.lock", &unlocked),
    ] {
        fs::write(branch.path(file).expect("a file"), text).expect("write");
    }
    let back = format!(
        "run = [\"cat\", \"{}\"]",
        branch.folder().join("lib/a").display()
    );
    let mut now = "run = [\"cat\", \"lib/a\"]".to_owned();
    for (next, expected) in [
        (back, "leads into the project"),
        (python, "nobody would notice"),
    ] {
        edit(&branch, "cakrawala.toml", &now, &next);
        let report = run_after(&branch, &demo, || {}, None);
        let message = failure(&report, "x");
        assert!(message.contains(expected), "{message}");
        assert!(
            !matches!(report.ends["other"], End::Failed(..)),
            "{report:?}"
        );
        assert_eq!(text_of(&branch, &report, "other"), "other\n");
        now = next;
    }
}

/// A branch with a link does not load. One that comes later would bring a file from
/// outside into the copy, where the sandbox lets the program read it.
#[cfg(target_os = "linux")]
#[test]
fn a_link_that_comes_later_brings_no_other_file_into_the_copy() {
    let demo = Demo::new(
        "[nodes.x]\nrun = [\"cat\", \"lib/a\"]\nuses = [\"lib\"]\ngives = \"txt\"\n",
        &[("lib/a", "a")],
    );
    let branch = start(&demo, "b");
    let outside = demo.home.path().join("private");
    fs::create_dir(&outside).expect("create");
    fs::write(outside.join("a"), "decoy").expect("write");
    let lib = branch.folder().join("lib");
    for is_folder in [false, true] {
        let project = branch.load().expect("valid");
        let link = match is_folder {
            false => lib.join("a"),
            true => {
                fs::remove_dir_all(&lib).expect("delete");
                lib.clone()
            }
        };
        let _ = fs::remove_file(&link);
        let to = if is_folder {
            outside.clone()
        } else {
            outside.join("a")
        };
        std::os::unix::fs::symlink(to, &link).expect("link");
        let guard = guard();
        let checked = Programs::new(demo.home.path()).check(&project, &guard);
        let checked = checked.expect("readable").expect("nothing to ask");
        let report = run(&branch, &project, &checked, &guard, None);
        let message = failure(&report, "x");
        assert!(message.contains("link"), "{message}");
        if !is_folder {
            fs::remove_file(&link).expect("delete");
            fs::write(&link, "a").expect("write");
        }
    }
}

/// Nothing changes here, so nothing may stop it.
#[cfg(target_os = "linux")]
#[test]
fn a_program_before_it_can_use_a_folder_and_one_inside_that() {
    let demo = Demo::new(
        &format!(
            "[nodes.label]\nrun = [\"cat\", \"lib/a\"]\nuses = [\"lib\", \"lib/more\", \"lib/more/most/\"]\ngives = \"txt\"\n\
             [nodes.up]\n{FREE}run = [\"cat\", \"{{label}}\"]\ninputs = [\"label\"]\ngives = \"txt\"\n"
        ),
        &[
            ("lib/a", "a"),
            ("lib/more/b", "b"),
            ("lib/more/most/c", "c"),
        ],
    );
    let branch = start(&demo, "b");
    let report = run_after(&branch, &demo, || {}, None);
    assert_eq!(text_of(&branch, &report, "up"), "a");
}

/// The packages of a program before it are in no file that its recipe names.
#[cfg(target_os = "linux")]
#[test]
fn the_packages_of_a_program_before_it_count_as_what_this_run_used() {
    let project = "[project]\nname = \"demo\"\nversion = \"0\"\nrequires-python = \">=3.10\"\n";
    let lock = "version = 1\nrevision = 3\nrequires-python = \">=3.10\"\n\n\
                [[package]]\nname = \"demo\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";
    let demo = Demo::new(
        &format!(
            "[nodes.label]\ncode = \"label.py\"\ngives = \"txt\"\n\
             [nodes.up]\n{FREE}run = [\"cat\", \"{{label}}\"]\ninputs = [\"label\"]\ngives = \"txt\"\n"
        ),
        &[
            ("label.py", "def run():\n    return 'a'\n"),
            ("pyproject.toml", project),
            ("uv.lock", lock),
        ],
    );
    let branch = start(&demo, "b");
    let change = || edit(&branch, "uv.lock", "revision = 3", "revision = 2");
    // Its result is saved, and stays up to date with the other lock.
    let file = branch.path("cakrawala.toml").expect("a file");
    let text = fs::read_to_string(&file).expect("read");
    let alone = text.split("[nodes.up]").next().expect("a start");
    fs::write(&file, alone).expect("write");
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["label"], End::Done(_)), "{report:?}");
    fs::write(&file, text).expect("write");

    let report = run_after(&branch, &demo, change, None);
    assert_eq!(report.ends["label"], End::Unchanged);
    let message = failure(&report, "up");
    assert!(message.contains("`label`"), "{message}");
    edit(&branch, "uv.lock", "revision = 2", "revision = 3");
    let report = run_after(&branch, &demo, || {}, None);
    assert!(matches!(report.ends["up"], End::Done(_)), "{report:?}");
}

#[test]
fn the_sql_of_a_database_before_it_counts_too() {
    let step = script("cat \"$1\"", "Get-Content $args[0]");
    let nodes = format!(
        "[connections.sales]\ntype = \"postgres\"\n\
         [nodes.rows]\ncode = \"rows.sql\"\nconnection = \"sales\"\n\
         [nodes.up]\n{FREE}run = [{}, \"{{rows}}\"]\ninputs = [\"rows\"]\ngives = \"txt\"\n",
        step.run
    );
    let demo = Demo::new(&nodes, &[step.file, ("rows.sql", "SELECT 1 AS a")]);
    let branch = start(&demo, "b");
    assert_eq!(asks(&demo, &branch), [""; 0]);
    edit(&branch, "rows.sql", "1", "2");
    let program = shown(&demo, &branch);
    assert_eq!(feeds(&program), [("rows", Difference::Changed)]);
}
