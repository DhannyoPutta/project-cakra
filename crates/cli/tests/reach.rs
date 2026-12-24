//! What a step reaches from inside its sandbox, and how a project asks for more.
//! All through the real program, as a user would run it.
#![cfg(target_os = "linux")]

use std::fs;
use std::net::TcpListener;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

mod common;

use cakrawala_engine::guard::Guard;
use cakrawala_engine::sandbox::Missing;
use common::{Demo, KEEP_GOING, read, results};

/// No packages at all, so nothing is fetched.
const PROJECT: &str = "[project]\nname = \"demo\"\nversion = \"0\"\nrequires-python = \">=3.10\"\ndependencies = []\n";
const LOCK: &str = "version = 1\nrevision = 3\nrequires-python = \">=3.10\"\n\n\
                    [[package]]\nname = \"demo\"\nversion = \"0\"\nsource = { virtual = \".\" }\n";

/// A project, and a home folder with a decoy in `.ssh`.
struct Place {
    demo: Demo,
    home: tempfile::TempDir,
}

impl Place {
    fn new(nodes: &str, files: &[(&str, &str)]) -> Self {
        let demo = Demo::new(nodes, files);
        demo.write("pyproject.toml", PROJECT);
        demo.write("uv.lock", LOCK);
        demo.write(".env", "PASSWORD=decoy\n");
        let home = tempfile::tempdir().expect("folder");
        let place = Self { demo, home };
        place.at_home(".ssh/id_test", "a decoy key\n");
        place
    }

    /// One step `x` that gives a text.
    fn step(what: &str, files: &[(&str, &str)]) -> Self {
        Self::new(&format!("[nodes.x]\ngives = \"txt\"\n{what}\n"), files)
    }

    /// The same with a script for Bash.
    fn bash(script: &str, more: &str) -> Self {
        let step = format!("run = [\"bash\", \"step.sh\"]\n{more}");
        Self::step(&step, &[("step.sh", script)])
    }

    fn at_home(&self, path: &str, text: &str) -> PathBuf {
        let path = self.home.path().join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("create");
        fs::write(&path, text).expect("write");
        path
    }

    fn command(&self) -> Command {
        let command = |word: &str| {
            let mut command = common::command(&self.demo, &[word], false);
            command.env("HOME", self.home.path());
            for name in ["XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME"] {
                command.env_remove(name);
            }
            command
        };
        // By the program itself, because `~` is another folder for this test.
        common::answering(&mut command("approve"), &[("[y/N] ", "y\n")]);
        let mut command = command("run");
        command.stdin(std::process::Stdio::null());
        command
    }

    /// What `x` gave, or the reason why it did not.
    fn run(&self) -> Result<String, String> {
        self.ended(&mut self.command())
    }

    fn ended(&self, command: &mut Command) -> Result<String, String> {
        let folder = self.demo.folder.path().join(".cakrawala/keys");
        let keys = || -> Vec<fs::DirEntry> {
            let keys = fs::read_dir(&folder).into_iter().flatten();
            keys.flatten().collect()
        };
        let before: Vec<_> = keys().iter().map(fs::DirEntry::path).collect();
        let done = command.output().expect("start");
        if !done.status.success() {
            return Err(String::from_utf8(done.stderr).expect("text"));
        }
        // The clock can jump back, so the time only counts if nothing is new.
        let (new, old): (Vec<_>, Vec<_>) = keys()
            .into_iter()
            .partition(|key| !before.contains(&key.path()));
        let keys = if new.is_empty() { old } else { new }.into_iter();
        let times = keys.map(|key| (key.metadata().expect("time").modified().expect("time"), key));
        let (_, newest) = times.max_by_key(|(time, _)| *time).expect("a result");
        let entry: serde_json::Value =
            serde_json::from_slice(&fs::read(newest.path()).expect("read")).expect("an entry");
        let hash = entry["results"]["output"]["hash"].as_str().expect("a hash");
        let results = fs::read_dir(self.demo.folder.path().join(".cakrawala/results"));
        let mut results = results.expect("folder").flatten();
        let result = results.find(|file| file.file_name().to_string_lossy().starts_with(hash));
        Ok(read(&result.expect("the result").path()))
    }

    /// What `x` printed, if it was started.
    fn log(&self) -> String {
        let log = self.demo.folder.path().join(".cakrawala/logs/x.log");
        fs::read_to_string(log).unwrap_or_default()
    }

    fn write_nodes(&self, nodes: &str) {
        let header = "[project]\nname = \"demo\"\nformat = 1\n";
        self.demo
            .write("cakrawala.toml", &format!("{header}{nodes}"));
    }
}

/// The aim of step 2.8 in the plan. Each step opens one thing. By itself that is
/// refused, and with the right line it works.
#[test]
fn a_step_gets_only_what_it_asks_for() {
    let server = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = server.local_addr().expect("address").port();
    let socket = format!("socket.create_connection(('127.0.0.1', {port})).close() or 'open'");
    let wants = [
        (&socket[..], "allow = [\"network\"]", "open"),
        (
            "open(os.environ['DECOY']).read()",
            "allow = [\"~/.ssh\"]",
            "a decoy key\n",
        ),
        (
            "open('.env').read()",
            "uses = [\".env\"]",
            "PASSWORD=decoy\n",
        ),
    ];
    for (code, line, expected) in wants {
        // The step does not know where the real home is, so the test tells it.
        let run = |kind: &str, line: &str| {
            let place = Place::step(
                &format!("{kind}\n{line}"),
                &[("nodes/x.py", ""), ("nodes/y.py", "")],
            );
            let decoy = place.home.path().join(".ssh/id_test");
            let code = code.replace("os.environ['DECOY']", &format!("{decoy:?}"));
            place.demo.write(
                "nodes/x.py",
                &format!("import socket\ndef run():\n    return {code}\n"),
            );
            place.demo.write(
                "nodes/y.py",
                &format!("import socket\nprint({code}, end='')\n"),
            );
            place.run()
        };
        for kind in [
            "code = \"nodes/x.py\"",
            "run = [\"python3\", \"nodes/y.py\"]",
        ] {
            let refused = run(kind, "").expect_err(code);
            assert!(!refused.contains("decoy\n"), "{refused}");
            assert!(refused.contains("Error: "), "{refused}");
            assert_eq!(run(kind, line).as_deref(), Ok(expected), "{kind}");
            let all = run(kind, "allow = [\"everything\"]");
            assert_eq!(all.as_deref(), Ok(expected), "{kind}");
        }
    }
}

#[test]
fn a_step_does_not_see_the_results_of_others() {
    let script =
        "cat .cakrawala/results/* 2>/dev/null; ls -a .cakrawala/results; echo \"$1\"; cat \"$1\"";
    let place = Place::new(
        "[nodes.a]\nrun = [\"echo\", \"first\"]\ngives = \"txt\"\n\
         [nodes.b]\nrun = [\"echo\", \"second\"]\ngives = \"txt\"\n\
         [nodes.x]\nrun = [\"bash\", \"step.sh\", \"{a}\"]\ninputs = [\"a\"]\nafter = [\"b\"]\ngives = \"txt\"\n",
        &[("step.sh", script)],
    );
    let seen = place.run().expect("it runs");
    assert!(seen.ends_with("\nfirst\n"), "{seen}");
    assert!(!seen.contains("second"), "{seen}");
}

/// A link can lead to the folder around them too. Python's leftovers are not looked
/// at, so nothing else would notice this one.
#[test]
fn a_step_cannot_use_the_whole_project() {
    let place = Place::new(
        "[nodes.b]\nrun = [\"echo\", \"second\"]\ngives = \"txt\"\n\
         [nodes.x]\nrun = [\"bash\", \"x.sh\"]\nuses = [\"__pycache__/all\"]\nafter = [\"b\"]\ngives = \"txt\"\n",
        &[
            ("x.sh", "cat .cakrawala/results/* .env >&2; exit 1"),
            ("__pycache__/own", ""),
        ],
    );
    symlink("..", place.demo.folder.path().join("__pycache__/all")).expect("link");
    let problem = place.run().expect_err("refused");
    let log = place.log();
    assert!(!log.contains("second") && !log.contains("decoy"), "{log}");
    assert!(
        problem.contains("`__pycache__/all` leads into `.cakrawala`"),
        "{problem}"
    );
}

/// A step may put a link in its own home. Handed to another step as data, that link
/// would open any file of the user.
#[test]
fn a_step_does_not_get_the_home_of_another_as_data() {
    let place = Place::new(
        "[nodes.d]\ndata = \".cakrawala/drafts/\"\n\
         [nodes.a]\nrun = [\"bash\", \"a.sh\"]\ngives = \"txt\"\n\
         [nodes.b]\nrun = [\"sleep\", \"1\"]\ngives = \"txt\"\n\
         [nodes.x]\nrun = [\"bash\", \"x.sh\", \"{d}\"]\ninputs = [\"d\"]\nafter = [\"b\"]\ngives = \"txt\"\n",
        &[
            ("x.sh", "cat \"$1\"/.[!.]*/home/key >&2; exit 1"),
            (".cakrawala/drafts/one", ""),
        ],
    );
    let decoy = place.home.path().join(".ssh/id_test");
    let script = format!("ln -s '{}' ~/key; sleep 4", decoy.display());
    place.demo.write("a.sh", &script);
    let mut command = Command::new(common::PROGRAM);
    command
        .arg("run")
        .current_dir(place.demo.folder.path())
        .env("CAKRAWALA_HOME", place.demo.home.path())
        .stdin(std::process::Stdio::null());
    if cakrawala_engine::project::load(place.demo.folder.path()).is_ok() {
        common::approve(&place.demo);
    }
    let problem = place.ended(&mut command).expect_err("refused");
    let log = place.log();
    assert!(!log.contains("a decoy key"), "{problem}\n{log}");
    let expected = "node `d`: `.cakrawala/drafts/` leads into `.cakrawala`";
    assert!(problem.contains(expected), "{problem}");
}

/// Cakrawala keeps that in the same place, but the project has no say in it.
#[test]
fn a_step_reads_what_arrives_through_a_pipe() {
    let nodes = "[nodes.d]\ndata = \"d.txt\"\n\
                 [nodes.x]\nrun = [\"cat\", \"{d}\"]\ninputs = [\"d\"]\ngives = \"txt\"\n";
    let place = Place::new(nodes, &[("d.txt", "from the project\n")]);
    let arguments = ["run", "--in", "d", "--out", "x"];
    let done = common::cakrawala(&place.demo, &arguments, "from the pipe\n", true);
    assert_eq!(done.output, "from the pipe\n", "{}", done.errors);
}

/// The project was fine when it was loaded.
#[test]
fn data_that_leads_to_the_results_of_others_later_is_refused() {
    for change in [
        "rm -r data; ln -s .cakrawala/results data",
        "rm -r data; ln -s .cakrawala data",
        "for file in .cakrawala/results/*; do ln -s ../$file data/; done",
    ] {
        let place = Place::new(
            &format!(
                "[nodes.d]\ndata = \"data/\"\n\
                 [nodes.b]\nrun = [\"echo\", \"second\"]\ngives = \"txt\"\n\
                 [nodes.a]\nrun = [\"bash\", \"-c\", {change:?}]\nafter = [\"b\"]\ngives = \"txt\"\nallow = [\"everything\"]\n\
                 [nodes.x]\nrun = [\"bash\", \"x.sh\", \"{{d}}\"]\ninputs = [\"d\"]\nafter = [\"a\"]\ngives = \"txt\"\n"
            ),
            &[
                ("x.sh", "cat \"$1\"/*.txt \"$1\"/results/* >&2; exit 1"),
                ("data/one.txt", "one\n"),
            ],
        );
        let problem = place.run().expect_err("refused");
        let log = place.log();
        assert!(!log.contains("second"), "{change}\n{problem}\n{log}");
        assert!(problem.contains("leads into `.cakrawala`"), "{problem}");
    }
}

#[test]
fn the_home_of_a_step_is_empty_and_for_itself() {
    let script = "ls -A ~ | wc -l\necho x > ~/left\necho y > \"$TMPDIR/also\"\nmktemp > /dev/null\n\
                  ls -A ~ | grep -v tmp";
    let place = Place::bash(script, "reuse = false");
    for _ in 0..2 {
        assert_eq!(place.run().expect("it runs"), "0\nalso\nleft\n");
    }
    assert!(!place.home.path().join("left").exists());
    let drafts = fs::read_dir(place.demo.folder.path().join(".cakrawala/drafts"));
    assert_eq!(drafts.expect("folder").count(), 0);
}

/// `setsid` and a second fork used to be enough to stay behind.
#[test]
fn nothing_stays_behind_when_a_step_ends() {
    let script = "setsid --fork sh -c 'while true; do echo x >> \"$HOME/beat\"; echo x >> beat; sleep 0.05; done'\n\
                  sleep 0.3\necho ended";
    let is_beating = |place: &Place| {
        let beat = place.demo.folder.path().join("beat");
        let size = || fs::metadata(&beat).map_or(0, |beat| beat.len());
        let before = size();
        std::thread::sleep(Duration::from_millis(400));
        size() > before
    };
    let free = Place::bash(script, "allow = [\"everything\"]");
    assert_eq!(free.run().as_deref(), Ok("ended\n"));
    let was_beating = is_beating(&free);
    // Ends it, because the test has shown that nobody else does.
    fs::remove_dir_all(free.demo.folder.path()).expect("delete");
    let folder = free.demo.folder.path().to_owned();
    for process in fs::read_dir("/proc").expect("/proc").flatten() {
        let place = fs::read_link(process.path().join("cwd")).unwrap_or_default();
        if place
            .to_string_lossy()
            .starts_with(&*folder.to_string_lossy())
        {
            let number = process
                .file_name()
                .to_string_lossy()
                .parse()
                .expect("number");
            let number = nix::unistd::Pid::from_raw(number);
            let _ = nix::sys::signal::kill(number, nix::sys::signal::Signal::SIGKILL);
        }
    }
    assert!(
        was_beating,
        "without the sandbox it has to stay, or this proves nothing"
    );

    let held = Place::bash(script, "");
    let ended = held.run();
    assert!(ended.is_ok() || ended.is_err(), "{ended:?}");
    assert!(!is_beating(&held));
    for process in fs::read_dir("/proc").expect("/proc").flatten() {
        let place = fs::read_link(process.path().join("cwd")).unwrap_or_default();
        assert_ne!(place, held.demo.folder.path(), "still running");
    }
}

/// What a step opens, how, and what the message ends with.
#[test]
fn a_file_that_was_not_declared_is_named_with_the_line_to_add() {
    let files: &[(&str, &str)] = &[
        ("data/extra list.csv", "a\n1\n"),
        ("lib/tools.sh", "echo tool\n"),
        ("lib/.token", "decoy\n"),
        ("nodes/helper.py", "x = 1\n"),
        ("nodes/x.py", ""),
        ("nodes/y.py", ""),
    ];
    let failed = |step: &str, x: &str, y: &str| {
        let place = Place::step(step, files);
        place.demo.write("nodes/x.py", x);
        place.demo.write("nodes/y.py", y);
        place.run().expect_err(step)
    };
    let extra = "it could not open data/extra list.csv, because it is not in `inputs` or `uses`.\n\
                 To allow it: uses = [\"data/extra list.csv\"]";
    let open = "open('data/extra list.csv')";
    let full = "import os\nopen(os.path.abspath('data/extra list.csv'))\n";
    for (step, x, y, expected) in [
        (
            "code = \"nodes/x.py\"",
            &format!("def run(): {open}")[..],
            "",
            extra,
        ),
        ("run = [\"python3\", \"nodes/y.py\"]", "", open, extra),
        ("run = [\"python3\", \"nodes/y.py\"]", "", full, extra),
        ("run = [\"cat\", \"data/extra list.csv/\"]", "", "", ""),
        (
            "run = [\"bash\", \"-c\", \"cat 'data/extra list.csv'\"]",
            "",
            "",
            extra,
        ),
        (
            "run = [\"bash\", \"-c\", \". lib/tools.sh\"]\nuses = [\"nodes/x.py\"]",
            "",
            "",
            "To allow it: uses = [\"nodes/x.py\", \"lib/tools.sh\"]",
        ),
        (
            "run = [\"bash\", \"-c\", \"cat data/*.csv\"]",
            "",
            "",
            "To allow it: uses = [\"data/\"]",
        ),
        (
            "run = [\"python3\", \"nodes/y.py\"]",
            "",
            "import helper",
            "it imports `nodes/helper.py`, so the step needs `uses = [\"nodes/helper.py\"]`",
        ),
        (
            "code = \"nodes/x.py\"",
            "import helper",
            "",
            "it imports `nodes/helper.py`, so the step needs `uses = [\"nodes/helper.py\"]`",
        ),
    ] {
        let message = failed(step, x, y);
        assert!(
            message.contains(&format!("{expected}\n")),
            "{step}: {message}"
        );
    }
    // Nothing is suggested that would not help, or that would open a password.
    for (step, x) in [
        ("run = [\"cat\", \"data/none.csv\"]", ""),
        ("run = [\"cat\", \".cakrawala/lock\"]", ""),
        ("run = [\"bash\", \"-c\", \"cat .env\"]", ""),
        ("run = [\"bash\", \"-c\", \"cat lib/.token\"]", ""),
        (
            "code = \"nodes/x.py\"",
            "def run(): return open('.env').read()",
        ),
        ("run = [\"cat\", \"../../etc/none\"]", ""),
        ("code = \"nodes/x.py\"", "def run(): return 1 / 0"),
    ] {
        let message = failed(step, x, "");
        assert!(!message.contains("uses = ["), "{message}");
    }
    // It is only a guess, and a folder can have the name of something else.
    let later = "echo started; echo 'no column data in the table: not found' >&2; exit 4";
    let step = format!("run = [\"bash\", \"-c\", \"{later}\"]");
    let message = failed(&step, "", "");
    let expected = "`bash`: it failed (exit status: 4)\n  no column data in the table: not found\n\
                    it could not open data/, because it is not in `inputs` or `uses`.\n";
    assert!(message.contains(expected), "{message}");
    // What it said last stays, if that was something else.
    let later = "cat 'data/extra list.csv'; echo 'the oven is cold' >&2; exit 1";
    let step = format!("run = [\"bash\", \"-c\", \"{later}\"]");
    let message = failed(&step, "", "");
    assert!(message.contains("the oven is cold\n"), "{message}");
    assert!(message.contains(extra), "{message}");
}

#[test]
fn links_lead_to_what_was_declared_and_nowhere_else() {
    let place = Place::new(
        "[nodes.one]\ndata = \"data/latest.csv\"\n[nodes.many]\ndata = \"data/many/\"\n\
         [nodes.x]\nrun = [\"bash\", \"nodes/x.sh\", \"{one}\", \"{many}\"]\ninputs = [\"one\", \"many\"]\n\
         uses = [\"lib\"]\ngives = \"txt\"\n",
        &[
            (
                "shared/x.sh",
                "basename \"$1\"; cat \"$1\" \"$2\"/* lib/a.txt",
            ),
            ("shared/lib/a.txt", "a\n"),
            ("data/many/own.csv", "own\n"),
        ],
    );
    let folder = place.demo.folder.path();
    let real = place.at_home("elsewhere/2026.csv", "one\n");
    symlink("elsewhere", place.home.path().join("way")).expect("link");
    symlink(
        place.home.path().join("way/2026.csv"),
        folder.join("data/latest.csv"),
    )
    .expect("link");
    symlink(&real, folder.join("data/many/linked.csv")).expect("link");
    symlink("shared", folder.join("nodes")).expect("link");
    symlink("shared/lib", folder.join("lib")).expect("link");
    let expected = "latest.csv\none\none\nown\na\n";
    assert_eq!(place.run().as_deref(), Ok(expected));

    // The whole project behind a link.
    let link = place.home.path().join("project");
    symlink(folder, &link).expect("link");
    fs::remove_dir_all(folder.join(".cakrawala/keys")).expect("delete");
    let mut command = place.command();
    command.current_dir("/").arg(&link);
    assert_eq!(place.ended(&mut command).as_deref(), Ok(expected));
}

#[test]
fn a_link_out_of_the_project_is_no_way_around_the_question() {
    for (step, link) in [
        ("run = [\"cat\", \"notes\"]", "notes"),
        (
            "run = [\"cat\", \"lib/id_test\"]\nuses = [\"lib/\"]",
            "lib/id_test",
        ),
        (
            "run = [\"cat\", \"keys/id_test\"]\nuses = [\"keys\"]",
            "keys",
        ),
    ] {
        let run = |allow: &str| {
            let place = Place::step(&format!("{step}\n{allow}"), &[("lib/own", "own\n")]);
            let ssh = place.home.path().join(".ssh");
            let target = match link {
                "keys" => ssh,
                _ => ssh.join("id_test"),
            };
            symlink(target, place.demo.folder.path().join(link)).expect("link");
            place.run()
        };
        let refused = run("").expect_err("outside");
        assert!(!refused.contains("a decoy key"), "{refused}");
        assert!(
            refused.contains("which is outside the project"),
            "{refused}"
        );
        assert_eq!(run("allow = [\"~/.ssh\"]").as_deref(), Ok("a decoy key\n"));
    }
    // Without a link, but also out of the project.
    let place = Place::step("run = [\"cat\", \"../cakrawala-test-note\"]", &[]);
    let note = place.demo.folder.path().join("../cakrawala-test-note");
    let _ = fs::write(&note, "a decoy key\n");
    let refused = place.run().expect_err("outside");
    let _ = fs::remove_file(&note);
    assert!(
        refused.contains("which is outside the project"),
        "{refused}"
    );
}

/// Programs that people install for themselves are in their home.
#[test]
fn programs_of_the_user_work() {
    let place = Place::step("run = [\"own-tool\"]", &[]);
    let tool = place.at_home(
        "apps/tool/bin/tool",
        "#!/bin/sh\ncat \"$(dirname \"$(readlink -f \"$0\")\")/../lib/words\"\nother\n",
    );
    place.at_home("apps/tool/lib/words", "from its library\n");
    let other = place.at_home("bin/other", "#!/bin/sh\necho another\n");
    for file in [&tool, &other] {
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).expect("allow");
    }
    symlink(&tool, place.home.path().join("bin/own-tool")).expect("link");
    let path = format!("{}:/usr/bin:/bin", place.home.path().join("bin").display());
    let mut command = place.command();
    // The tests are started by a program that is not in that path.
    command.env("PATH", path);
    assert_eq!(
        place.ended(&mut command).as_deref(),
        Ok("from its library\nanother\n")
    );
}

/// What a step can read of these files, with this added to a variable.
fn opened(place: &Place, variable: &str, value: &Path, files: &[PathBuf]) -> Vec<String> {
    let own: Vec<String> = files.iter().map(|file| format!("{file:?}")).collect();
    let script = format!(
        "for file in {}; do cat \"$file\" 2> /dev/null; done; true",
        own.join(" ")
    );
    place.demo.write("step.sh", &script);
    let mut command = place.command();
    let mut full = value.as_os_str().to_owned();
    let before = std::env::var_os(variable).filter(|_| variable.contains("PATH"));
    if let Some(before) = before {
        full.push(":");
        full.push(before);
    }
    command.env(variable, full);
    let seen = place.ended(&mut command).expect("it runs");
    seen.lines().map(str::to_owned).collect()
}

/// The user can have a folder of the project in one of these, such as its virtual
/// environment. The project decides what is next to it.
#[test]
fn a_project_cannot_open_more_through_its_own_programs() {
    let place = Place::bash("", "reuse = false");
    let folder = place.demo.folder.path().canonicalize().expect("real");
    let secret = place.at_home("private/lib/secret", "a decoy key\n");
    let private = secret.parent().and_then(Path::parent).expect("private");
    place.at_home("private/bin/python-notes", "a decoy key\n");
    place.demo.write("pyvenv.cfg", "home = /usr/bin\n");
    place.demo.write("tools/pyvenv.cfg", "home = /usr/bin\n");
    for bin in ["bin", "tools/bin", "other/bin"] {
        fs::create_dir_all(folder.join(bin)).expect("create");
    }
    for link in ["lib", "tools/lib64", "other/lib", "libexec"] {
        symlink(private.join("lib"), folder.join(link)).expect("link");
    }
    // Not a Python at all, but it says so.
    symlink(
        private.join("bin/python-notes"),
        folder.join("tools/bin/python"),
    )
    .expect("link");
    symlink(&folder, folder.join("around")).expect("link");
    let files = [
        secret.clone(),
        private.join("bin/python-notes"),
        folder.join(".env"),
    ];
    for (variable, value) in [
        ("PATH", "bin"),
        ("PATH", "tools/bin"),
        ("PATH", "other/bin"),
        ("PATH", ""),
        ("PATH", "lib"),
        ("LD_LIBRARY_PATH", "lib"),
        ("JAVA_HOME", "lib"),
        ("JAVA_HOME", "around"),
        ("SSL_CERT_FILE", "lib/secret"),
        ("SSL_CERT_DIR", ""),
    ] {
        let seen = opened(&place, variable, &folder.join(value), &files);
        assert_eq!(seen, [""; 0], "{variable} {value}");
    }
}

/// The project file names a program, and the project brings a link with that name.
#[test]
fn a_program_of_the_project_is_no_link_to_one_of_the_user() {
    let place = Place::step("run = [\"secret\"]", &[]);
    let secret = place.at_home(
        "private/secret",
        "#!/bin/sh\n# a decoy key\ncat \"$0\" >&2\n",
    );
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o755)).expect("allow");
    let folder = place.demo.folder.path();
    fs::create_dir_all(folder.join("bin")).expect("create");
    symlink(&secret, folder.join("bin/secret")).expect("link");
    let mut command = place.command();
    command.env(
        "PATH",
        format!("{}:/usr/bin:/bin", folder.join("bin").display()),
    );
    let problem = place.ended(&mut command).expect_err("outside");
    assert!(!place.log().contains("a decoy key"), "{problem}");
    let expected = format!(
        "is a link to `{}`, which is outside the project",
        secret.display()
    );
    assert!(problem.contains(&expected), "{problem}");
}

/// A folder with programs can have other things in it, or around it.
#[test]
fn only_programs_of_the_user_are_open_and_not_what_is_next_to_them() {
    let place = Place::bash("", "reuse = false");
    // As `python -m venv .` in a folder with work makes it.
    let shop = [
        ("work/shop/pyvenv.cfg", "1 settings"),
        ("work/shop/bin/tool", "1 tool"),
        ("work/shop/lib/python3/site-packages/a.py", "1 package"),
        ("work/shop/share/jupyter/kernels/k.json", "1 kernel"),
        ("work/shop/etc/jupyter/config.json", "1 config"),
        ("work/shop/share/customers.csv", "decoy"),
        ("work/shop/.env", "decoy"),
        ("work/shop/customers.csv", "decoy"),
    ];
    let scripts = [
        ("scripts/tool", "2 tool"),
        ("scripts/.env", "decoy"),
        ("scripts/notes.txt", "decoy"),
        ("scripts/in/tool", "decoy"),
    ];
    let conda = [
        ("conda/conda-meta/history", "3 history"),
        ("conda/bin/tool", "3 tool"),
        ("conda/share/words", "3 words"),
        ("conda/.condarc", "decoy"),
    ];
    // A Python as `uv` installs it, and a virtual environment that leads to it.
    let python = [
        ("pythons/3/bin/python3", "5 python"),
        ("pythons/3/lib/python3/os.py", "5 library"),
        ("pythons/3/.env", "decoy"),
        ("work/other/pyvenv.cfg", "5 settings"),
        ("work/other/bin/tool", "5 tool"),
    ];
    // The same around everything that the user has.
    let home = [("conda-meta/history", "decoy"), ("bin/tool", "4 tool")];
    let all = [&shop[..], &scripts, &conda, &python, &home].concat();
    let mut files = Vec::new();
    for (path, text) in all {
        let file = place.at_home(path, &format!("{text}\n"));
        let is_open = path.ends_with("tool") || path.ends_with(".env");
        let mode = if is_open { 0o755 } else { 0o644 };
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).expect("allow");
        files.push(file);
    }
    let link = place.home.path().join("work/other/bin/python");
    symlink(place.home.path().join("pythons/3/bin/python3"), link).expect("link");
    for (folder, expected) in [
        (
            "work/other/bin",
            &["5 python", "5 library", "5 settings", "5 tool"][..],
        ),
        (
            "work/shop/bin",
            &["1 settings", "1 tool", "1 package", "1 kernel", "1 config"][..],
        ),
        ("scripts", &["2 tool"]),
        ("conda/bin", &["3 history", "3 tool", "3 words"]),
        ("bin", &["4 tool"]),
    ] {
        let seen = opened(&place, "PATH", &place.home.path().join(folder), &files);
        assert_eq!(seen, expected, "{folder}");
    }
}

/// The usual way to work on a project.
#[test]
fn a_virtual_environment_that_is_switched_on_works() {
    for make in [
        &["python3", "-m", "venv", "--without-pip"][..],
        &["uv", "venv", "--quiet", "--offline"],
    ] {
        for at in [".venv", "."] {
            let nodes = "[nodes.x]\nrun = [\"python\", \"-c\", \"import words; print(words.here)\"]\ngives = \"txt\"\n\
                         [nodes.y]\nrun = [\"own-tool\"]\ngives = \"txt\"\n\
                         [nodes.z]\ncode = \"z.py\"\ngives = \"txt\"\n";
            let place = Place::new(nodes, &[("z.py", "def run(): return 'ok'\n")]);
            let folder = place.demo.folder.path().join(at);
            let mut command = Command::new(make[0]);
            command.args(&make[1..]).arg(&folder);
            if make[0] == "uv" && at == "." {
                command.arg("--allow-existing");
            }
            assert!(command.status().expect("start").success());
            let packages = fs::read_dir(folder.join("lib")).expect("lib").flatten();
            let packages = packages.map(|python| python.path().join("site-packages"));
            let packages = packages.last().expect("a Python");
            fs::write(packages.join("words.py"), "here = 'a package'\n").expect("write");
            let tool = folder.join("bin/own-tool");
            let python = folder.join("bin/python");
            fs::write(&tool, format!("#!{}\nimport words\n", python.display())).expect("write");
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).expect("allow");

            let mut path = folder.join("bin").into_os_string();
            path.push(":");
            path.push(std::env::var_os("PATH").expect("a path"));
            // It is the user's own home here, so uv finds its things.
            let mut command = common::command(&place.demo, &["run"], true);
            command.env("PATH", path).env("VIRTUAL_ENV", &folder);
            let done = command.output().expect("start");
            let errors = String::from_utf8_lossy(&done.stderr);
            assert!(done.status.success(), "{make:?} {at}\n{errors}");
        }
    }
}

/// An empty entry means the folder where a program starts, and that is the
/// project. A library there would run before the walls are up.
#[test]
fn a_project_cannot_give_the_sandbox_a_library() {
    let place = Place::step("run = [\"bash\", \"-c\", \"echo $LD_LIBRARY_PATH\"]", &[]);
    let libraries = std::env::var("LD_LIBRARY_PATH").unwrap_or_default();
    for name in [
        "libduckdb.so",
        "libstdc++.so.6",
        "libgcc_s.so.1",
        "libm.so.6",
    ] {
        place.demo.write(name, "");
    }
    let mut command = place.command();
    command
        .current_dir("/")
        .arg(place.demo.folder.path())
        .env("LD_LIBRARY_PATH", format!(":lib:{libraries}::."));
    assert_eq!(place.ended(&mut command), Ok(format!("{libraries}\n")));
}

#[test]
fn what_a_step_writes_into_its_home_counts_for_its_disk() {
    let place = Place::bash(
        "head -c 9000000 /dev/zero > ~/large; sleep 5; echo ok",
        "limits = { disk = \"2 MB\" }",
    );
    let message = place.run().expect_err("too much");
    assert!(message.contains("the limit of 2 MB"), "{message}");
    assert_eq!(results(&place.demo), 0);
}

#[test]
fn a_step_that_asks_for_something_else_runs_again() {
    let place = Place::bash("echo ok", "");
    let key = || common::keys(&place.demo, "x").expect("a key");
    let with = |allow: &str| {
        place.write_nodes(&format!(
            "[nodes.x]\nrun = [\"bash\", \"step.sh\"]\ngives = \"txt\"\n{allow}\n"
        ));
        key()
    };
    let before = key();
    let gpu = with("allow = [\"gpu\", \"/opt/a\"]");
    assert_ne!(before, gpu);
    assert_eq!(with("allow = [\"/opt/a/\", \"gpu\", \"gpu\"]"), gpu);
    assert_ne!(with("allow = [\"gpu\"]"), gpu);
    // Projects from before keep their results.
    assert_eq!(with("allow = []"), before);
    place.run().expect("it runs");
    let _ = with("allow = [\"network\"]");
    let why = common::cakrawala(&place.demo, &["why", "x"], "", true);
    assert!(why.output.contains("`allow`"), "{}", why.output);
}

#[test]
fn a_word_that_is_not_known_is_a_mistake_with_its_line() {
    for (line, expected) in [
        (
            "allow = [\"network\", \"internet\"]",
            "cakrawala.toml:7: `internet` in `allow` of node `x` is not known: it can be `network`, `gpu`, `everything`, or a path that starts with `/` or `~/`",
        ),
        (
            "allow = [\"~/a/../b\"]",
            "cakrawala.toml:7: `~/a/../b` in `allow` of node `x` cannot have `..` in it",
        ),
        (
            "allow = [\"lib/\"]",
            "cakrawala.toml:7: `lib/` in `allow` of node `x` is not known",
        ),
    ] {
        let place = Place::bash("echo ok", line);
        let checked = common::cakrawala(&place.demo, &["check"], "", false);
        assert!(checked.errors.contains(expected), "{}", checked.errors);
    }
    let place = Place::new(
        "[nodes.x]\ncode = \"x.sql\"\nallow = [\"network\"]\n",
        &[("x.sql", "SELECT 1 AS a")],
    );
    let checked = common::cakrawala(&place.demo, &["check"], "", false);
    let expected = "node `x` has `allow`, which needs `run` or a Python file";
    assert!(checked.errors.contains(expected), "{}", checked.errors);
}

#[test]
fn a_promised_path_that_is_missing_is_named() {
    let place = Place::bash("echo ok", "allow = [\"~/none\"]");
    let message = place.run().expect_err("missing");
    assert!(
        message.contains("`~/none` in `allow` cannot be found"),
        "{message}"
    );
}

/// The path of a program is often written into scripts.
#[test]
fn a_program_can_use_tmp_where_the_project_is_somewhere_else() {
    let place = Place::bash(
        "echo x > /tmp/cakrawala-test; cat /tmp/cakrawala-test; ls ~",
        "",
    );
    let elsewhere = tempfile::tempdir_in("/var/tmp").expect("folder");
    let project = elsewhere.path().join("project");
    fs::rename(place.demo.folder.path(), &project)
        .or_else(|_| {
            let done = Command::new("cp")
                .arg("-r")
                .args([place.demo.folder.path(), &project])
                .status();
            done.map(|_| ())
        })
        .expect("move");
    // The caches of steps are in there.
    let home = elsewhere.path().join("home");
    let loaded = cakrawala_engine::project::load(&project).expect("valid");
    let has_sandbox = common::guard().has_sandbox().expect("known");
    common::say_yes(&home, &loaded, has_sandbox).expect("approve");
    let mut command = Command::new(common::PROGRAM);
    command
        .args(["run", "--out", "x"])
        .current_dir(&project)
        .env("CAKRAWALA_HOME", &home);
    // The libraries of these tests can be in `/tmp` too.
    let libraries = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
    let mut libraries = std::env::split_paths(&libraries).map(|folder| folder.join("libduckdb.so"));
    if let Some(duckdb) = libraries.find(|library| library.is_file()) {
        fs::copy(duckdb, elsewhere.path().join("libduckdb.so")).expect("copy");
        command.env("LD_LIBRARY_PATH", elsewhere.path());
    }
    let done = command.output().expect("start");
    assert_eq!(
        String::from_utf8_lossy(&done.stdout),
        "x\ncakrawala-test\n",
        "{done:?}"
    );
}

/// Our own program, but one that can do less than the real one.
fn helper(place: &Place, script: &str) -> Guard {
    let path = place.at_home("helper", &format!("#!/bin/sh\n{script}\n"));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("allow");
    Guard::new(path)
}

#[test]
fn a_computer_without_a_sandbox_runs_the_step_and_says_so() {
    let place = Place::bash("cat .env", "");
    let guard = helper(
        &place,
        "echo 'cannot build'; echo 'not started: too old' >&2; exit 126",
    );
    assert_eq!(guard.found(), None);
    let saved = common::try_node_with(&place.demo, "x", &KEEP_GOING, &guard).expect("it runs");
    assert_eq!(read(common::only(&saved)), "PASSWORD=decoy\n");
    let missing = Err(Missing::NotHere("too old".to_owned()));
    assert_eq!(guard.found(), Some(&missing));

    // Nobody has to find out for a step that wants none.
    let place = Place::bash("echo ok", "allow = [\"everything\"]");
    let guard = helper(&place, "exit 1");
    common::try_node_with(&place.demo, "x", &KEEP_GOING, &guard).expect("it runs");
    assert_eq!(guard.found(), None);
}

#[test]
fn nothing_starts_if_the_sandbox_breaks() {
    let real = common::PROGRAM;
    for (script, expected) in [
        // It cannot say whether there is one.
        ("exit 1", "so nothing was started"),
        (
            "echo 'not started: too many open files' >&2; exit 126",
            "so nothing was started: the sandbox ended with exit status: 126: not started: too many open files",
        ),
        // It said yes, and then cannot keep it.
        (
            &format!(
                "case \"$*\" in *--try) exec '{real}' \"$@\";; esac\nshift 2; exec '{real}' sandbox -- --unknown \"$@\""
            ),
            "not started: ",
        ),
    ] {
        let place = Place::bash("touch /dev/shm/cakrawala-started; echo ok", "");
        let guard = helper(&place, script);
        let problem = common::try_node_with(&place.demo, "x", &KEEP_GOING, &guard);
        let problem = problem.expect_err("no sandbox").to_string();
        assert!(problem.contains(expected), "{problem}");
        assert!(!Path::new("/dev/shm/cakrawala-started").exists());
        assert_eq!(results(&place.demo), 0);
    }
}

/// Only on a computer that has one.
#[test]
fn a_graphics_card_is_there_only_for_who_asks() {
    let devices = ["/dev/dxg", "/dev/nvidiactl", "/dev/kfd"];
    let Some(device) = devices.iter().find(|path| fs::File::open(path).is_ok()) else {
        return;
    };
    let script = format!("exec 3< {device} && echo open");
    assert!(Place::bash(&script, "").run().is_err());
    let allowed = Place::bash(&script, "allow = [\"gpu\"]");
    assert_eq!(allowed.run().as_deref(), Ok("open\n"));
}

/// Everything that the step started ends with it, also what tried to hide.
#[test]
fn a_time_limit_ends_a_step_in_its_sandbox() {
    let script = "setsid sleep 71.25 & (sleep 71.25 & sleep 71.25) & sleep 71.25";
    let place = Place::bash(script, "limits = { time = \"1 s\" }");
    let problem = place.run().expect_err("too long");
    assert!(problem.contains("the limit of 1 s"), "{problem}");
    for process in fs::read_dir("/proc").expect("/proc").flatten() {
        let words = fs::read(process.path().join("cmdline")).unwrap_or_default();
        assert_ne!(words, b"sleep\x0071.25\0", "still running");
    }
}

/// Says how often it ran, as far as its cache knows.
const COUNTS: &str = "echo x >> \"$XDG_CACHE_HOME/count\"\nwc -l < \"$XDG_CACHE_HOME/count\"\n";

#[test]
fn a_step_finds_its_cache_again() {
    let place = Place::bash(COUNTS, "");
    let again = |more: &str| {
        place.demo.write("step.sh", &format!("{COUNTS}# {more}\n"));
        place.run().expect("ran").trim().to_owned()
    };
    assert_eq!([again("1"), again("2"), again("3")], ["1", "2", "3"]);
    // The project comes with nothing of it, and nothing of the user's own changed.
    let folder = place.demo.folder.path().join(".cakrawala/cache");
    assert!(!folder.exists());
    assert!(!place.home.path().join(".cache").exists());
}

/// Otherwise a step that nobody was asked about could leave code there for one that may
/// use the internet, or read more.
#[test]
fn a_step_that_may_do_more_starts_with_an_empty_cache() {
    let place = Place::bash(COUNTS, "");
    assert_eq!(place.run().expect("ran").trim(), "1");
    let step = "gives = \"txt\"\nrun = [\"bash\", \"step.sh\"]\n";
    place.write_nodes(&format!("[nodes.x]\n{step}allow = [\"network\"]\n"));
    // Otherwise it would not run again.
    place.demo.write("step.sh", &format!("{COUNTS}# 2\n"));
    assert_eq!(place.run().expect("ran").trim(), "1");
    // Another step has its own too.
    place.write_nodes(&format!("[nodes.y]\n{step}"));
    place.demo.write("step.sh", &format!("{COUNTS}# 3\n"));
    assert_eq!(place.run().expect("ran").trim(), "1");
}

#[test]
fn a_step_sees_no_cache_of_another() {
    let place = Place::bash(COUNTS, "");
    place.run().expect("ran");
    let script = "ls \"$XDG_CACHE_HOME/..\" || echo closed\ncat \"$XDG_CACHE_HOME\"/../*/count || echo nothing\n";
    place.demo.write("other.sh", script);
    place.write_nodes("[nodes.y]\ngives = \"txt\"\nrun = [\"bash\", \"other.sh\"]\n");
    let seen = place.run().expect("ran");
    assert!(seen.ends_with("nothing\n"), "{seen}");
}

/// A project that somebody else puts in the same place later gets nothing of this one.
#[test]
fn another_project_in_the_same_place_starts_with_an_empty_cache() {
    let place = Place::bash(COUNTS, "");
    assert_eq!(place.run().expect("ran").trim(), "1");
    fs::remove_dir_all(place.demo.folder.path().join(".cakrawala")).expect("deleted");
    assert_eq!(place.run().expect("ran").trim(), "1");
}

#[test]
fn clear_finds_the_cache_of_a_step_that_is_gone() {
    let place = Place::bash(COUNTS, "");
    place.run().expect("ran");
    let step = "gives = \"txt\"\nrun = [\"bash\", \"step.sh\"]\n";
    place.write_nodes(&format!("[nodes.y]\n{step}"));
    place.demo.write("step.sh", &format!("{COUNTS}# y\n"));
    place.run().expect("ran");
    let clear = || common::command(&place.demo, &["clear"], false);
    let list = || String::from_utf8(clear().output().expect("start").stdout).expect("text");
    assert!(list().contains("1 old cache"), "{}", list());
    common::answering(&mut clear(), &[("[y/N] ", "y\n")]);
    assert_eq!(list(), "There is nothing to clear\n");
    // The other one is still there.
    place.demo.write("step.sh", &format!("{COUNTS}# new\n"));
    assert_eq!(place.run().expect("ran").trim(), "2");
}

#[test]
fn a_cache_that_a_step_still_uses_is_emptied_only_if_the_user_says_so() {
    let place = Place::bash(COUNTS, "");
    place.run().expect("ran");
    let again = |number: u32| {
        place
            .demo
            .write("step.sh", &format!("{COUNTS}# {number}\n"))
    };
    let answer = |arguments: &[&str]| {
        let mut clear = common::command(&place.demo, arguments, false);
        let list = clear.output().expect("start");
        common::answering(&mut clear, &[("[y/N] ", "y\n")]);
        String::from_utf8(list.stdout).expect("text")
    };
    // The result of the first run is old by then.
    again(2);
    assert_eq!(place.run().expect("ran").trim(), "2");
    let list = answer(&["clear"]);
    assert!(!list.contains("cache"), "{list}");
    again(3);
    assert_eq!(place.run().expect("ran").trim(), "3");

    let without = common::command(&place.demo, &["clear", "--caches"], false).output();
    let errors = String::from_utf8(without.expect("start").stderr).expect("text");
    let next = "Run this in a terminal: cakrawala clear --caches\n";
    assert!(errors.ends_with(next), "{errors}");
    let list = answer(&["clear", "--caches"]);
    let found = "\n\nStill used, but the next run can make it again:\n\n  1 cache  ";
    assert!(list.contains(found), "{list}");
    again(4);
    assert_eq!(place.run().expect("ran").trim(), "1");
}

#[test]
fn a_step_without_anything_in_its_cache_has_none_to_empty() {
    let place = Place::bash("echo ok\n", "");
    place.run().expect("ran");
    let clear = common::command(&place.demo, &["clear", "--caches"], false).output();
    let list = String::from_utf8(clear.expect("start").stdout).expect("text");
    assert_eq!(
        list,
        "There is nothing to clear, and no step keeps a cache.\n"
    );
}

/// Nobody can say how large it is, but it is there.
#[test]
fn a_cache_that_its_program_closed_is_found_too() {
    let place = Place::bash(
        "mkdir \"$XDG_CACHE_HOME/x\"; echo 1 > \"$XDG_CACHE_HOME/x/y\"; chmod 000 \"$XDG_CACHE_HOME/x\"; echo ok\n",
        "",
    );
    place.run().expect("ran");
    let mut clear = common::command(&place.demo, &["clear", "--caches"], false);
    let found = String::from_utf8(clear.output().expect("start").stdout).expect("text");
    assert!(found.contains("make it again:\n\n  1 cache  "), "{found}");
}

/// Programs that do not expect others in their cache would break.
#[test]
fn programs_at_the_same_time_have_a_cache_each() {
    let script = "if test -e \"$XDG_CACHE_HOME/busy\"; then echo shared; else echo alone; fi\n\
                  touch \"$XDG_CACHE_HOME/busy\"; sleep 1; rm \"$XDG_CACHE_HOME/busy\"\n";
    let names = ["a.txt", "b.txt", "c.txt", "d.txt"];
    let place = Place::new("", &[("each.sh", script)]);
    for name in names {
        place.demo.write(&format!("many/{name}"), "x\n");
    }
    place.write_nodes(
        "[nodes.many]\ndata = \"many\"\n\n[nodes.x]\ngives = \"txt\"\nfor_each = \"many\"\n\
         run = [\"bash\", \"each.sh\", \"{many}\"]\ninputs = [\"many\"]\n",
    );
    let done = place.command().output().expect("start");
    let errors = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{errors}");
    let results = place.demo.folder.path().join(".cakrawala/results");
    let result = fs::read_dir(results).expect("results").flatten();
    let result = result.map(|entry| entry.path()).find(|path| path.is_dir());
    let result = result.expect("a folder");
    for name in names {
        assert_eq!(read(&result.join(name)), "alone\n", "{name}");
    }
}

#[test]
fn what_a_step_adds_to_its_cache_counts_for_its_limit() {
    let fill = |megabytes: u32| {
        format!("head -c {megabytes}M /dev/zero > \"$XDG_CACHE_HOME/{megabytes}\"; echo ok\n")
    };
    let place = Place::bash(&fill(60), "limits = { disk = \"20 MB\" }");
    let problem = place.run().expect_err("too much");
    assert!(problem.contains("the limit of 20 MB"), "{problem}");
    // Nobody could get rid of it otherwise.
    place
        .demo
        .write("step.sh", "ls \"$XDG_CACHE_HOME\"; echo none\n");
    assert_eq!(place.run().as_deref(), Ok("none\n"));
    // What was there before does not count.
    place.demo.write("step.sh", &fill(5));
    assert_eq!(place.run().as_deref(), Ok("ok\n"));
}

/// Each file gets a program of its own, and all of them share the cache.
#[test]
fn the_programs_of_a_step_count_together_for_its_limit() {
    let script = "echo $$ >> \"$XDG_CACHE_HOME/ran\"\nhead -c 2M /dev/zero > \"$XDG_CACHE_HOME/$$-$RANDOM\"\nsleep 0.3\necho ok\n";
    let step = "run = [\"bash\", \"step.sh\", \"{files}\"]\ninputs = [\"files\"]\nfor_each = \"files\"\n\
                limits = { disk = \"20 MB\" }\n\n[nodes.files]\ndata = \"all/\"";
    let names: Vec<String> = (0..60).map(|number| format!("all/{number}.txt")).collect();
    let mut files = vec![("step.sh", script)];
    files.extend(names.iter().map(|name| (&name[..], "a\n")));
    let place = Place::step(step, &files);
    let done = place.command().output().expect("start");
    let errors = String::from_utf8_lossy(&done.stderr);
    assert!(errors.contains("the limit of 20 MB"), "{errors}");
}

#[test]
fn clear_finds_the_caches_of_a_project_that_is_gone() {
    let place = Place::bash(COUNTS, "");
    place.run().expect("ran");
    let mut other = Demo::new("", &[]);
    std::mem::swap(&mut other.home, &mut { place.demo }.home);
    other.write("a.sql", "SELECT 1 AS one\n");
    other.write(
        "cakrawala.toml",
        "[project]\nname = \"other\"\nformat = 1\n[nodes.a]\ncode = \"a.sql\"\n",
    );
    let mut clear = common::command(&other, &["clear"], false);
    let list = String::from_utf8(clear.output().expect("start").stdout).expect("text");
    assert!(list.contains("1 old cache"), "{list}");
}
