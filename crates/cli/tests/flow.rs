//! `cakrawala run`: whole projects, as a user starts them.

use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

mod common;

use common::{Demo, FREE, cakrawala, command, script, serve_and_count, without_times};

/// The taxi example, in a folder of its own.
fn taxi() -> Demo {
    let demo = Demo::new("", &[]);
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/taxi");
    for file in [
        "cakrawala.toml",
        "data/trips.csv",
        "data/zones.csv",
        "nodes/long_trips.sql",
        "nodes/by_zone.sql",
    ] {
        demo.write(file, &fs::read_to_string(from.join(file)).expect("read"));
    }
    demo
}

const BY_ZONE: &str =
    "zone,trips,average_fare\nAirport,1,140000.0\nHarbour,1,96000.0\nOld Town,1,74000.0\n";

/// `name` runs the script with `mode` as its argument.
fn step(run: &str, name: &str, mode: &str, more: &str) -> String {
    format!("[nodes.{name}]\nrun = [{run}, \"{mode}\"]\ngives = \"txt\"\n{more}\n")
}

#[test]
fn a_run_says_what_it_did() {
    let demo = taxi();
    let first = cakrawala(&demo, &["run"], "", false);
    assert_eq!(first.code, Some(0), "{}", first.errors);
    assert_eq!(first.output, "");
    assert_eq!(
        without_times(&first.errors),
        "taxi  Light [O(n log n)]\n\n  by_zone  done       TIME\n\n1 step done in TIME"
    );
    let again = cakrawala(&demo, &["run"], "", false);
    assert_eq!(
        again.errors,
        "taxi  Light [O(n log n)]\n\n  by_zone  unchanged\n\n1 step unchanged\n"
    );
}

#[test]
fn a_project_works_in_a_pipe() {
    let demo = taxi();
    let trips = fs::read_to_string(demo.folder.path().join("data/trips.csv")).expect("read");
    // The project does not even need data of its own then.
    fs::remove_file(demo.folder.path().join("data/trips.csv")).expect("delete");
    let arguments = ["run", "--in", "trips", "--out", "by_zone"];
    let ended = cakrawala(&demo, &arguments, &trips, false);
    assert_eq!(
        (ended.code, &ended.output[..]),
        (Some(0), BY_ZONE),
        "{}",
        ended.errors
    );

    let same = cakrawala(&demo, &arguments, &trips, false);
    assert!(same.errors.contains("1 step unchanged"), "{}", same.errors);
    let other = cakrawala(&demo, &arguments, &trips.replace("140", "150"), false);
    assert!(
        other.output.contains("Airport,1,150000.0"),
        "{}",
        other.output
    );
}

/// As in most programs.
#[test]
fn a_dash_is_the_pipe_and_no_file() {
    let demo = taxi();
    let run = |outputs: &[&str]| {
        let outputs = outputs.iter().flat_map(|output| ["--out", output]);
        let arguments: Vec<&str> = ["run"].into_iter().chain(outputs).collect();
        cakrawala(&demo, &arguments, "", false)
    };
    let file = demo.folder.path().join("-");
    let ended = run(&["by_zone=-"]);
    assert_eq!(ended.output, BY_ZONE, "{}", ended.errors);
    assert!(!file.exists());

    let two = run(&["by_zone=-", "long_trips"]);
    let start = "only one `--out` can go through the pipe";
    assert!(two.errors.starts_with(start), "{}", two.errors);

    let ended = run(&["by_zone=./-"]);
    assert_eq!(ended.output, "", "{}", ended.errors);
    assert_eq!(fs::read_to_string(file).expect("a file"), BY_ZONE);
}

#[test]
fn files_can_go_in_and_out() {
    let demo = taxi();
    let folder = demo.folder.path();
    let trips = fs::read_to_string(folder.join("data/trips.csv")).expect("read");
    demo.write("may.csv", &trips.replace("140", "150"));
    let ended = cakrawala(
        &demo,
        &[
            "run",
            "--in",
            "trips=may.csv",
            "--out",
            "by_zone=out.csv",
            "--out",
            "long_trips=long.parquet",
        ],
        "",
        false,
    );
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let out = fs::read_to_string(folder.join("out.csv")).expect("read");
    assert_eq!(out, BY_ZONE.replace("140", "150"));
    assert!(
        fs::read(folder.join("long.parquet"))
            .expect("read")
            .starts_with(b"PAR1")
    );
    // It was asked for, so it ran by itself.
    assert!(
        ended.errors.contains("long_trips  done"),
        "{}",
        ended.errors
    );
}

#[test]
fn only_what_the_result_needs_runs() {
    let step = script("echo $1; echo hi >&2", "$args[0]");
    let nodes = [
        self::step(step.run, "a", "a", ""),
        self::step(step.run, "b", "b", "after = [\"a\"]"),
        self::step(step.run, "c", "c", ""),
    ];
    let demo = Demo::new(&nodes.concat(), &[step.file]);
    let ended = cakrawala(&demo, &["run", "--out", "b"], "", true);
    assert_eq!(ended.output.trim(), "b", "{}", ended.errors);
    assert_eq!(
        without_times(&ended.errors),
        "demo  Not known yet\n\n  a  done       TIME\n  b  done       TIME\n\n2 steps done in TIME"
    );
}

#[test]
fn a_value_is_printed_as_a_line() {
    let step = script("printf hi", "[Console]::Write('hi')");
    let nodes = format!("[nodes.a]\nrun = [{}]\ngives = \"value\"\n", step.run);
    let demo = Demo::new(&nodes, &[step.file]);
    let ended = cakrawala(&demo, &["run", "--out", "a"], "", true);
    assert_eq!(ended.output, "hi\n", "{}", ended.errors);
}

#[test]
fn a_wrong_in_or_out_is_reported_before_anything_runs() {
    let demo = taxi();
    for (arguments, expected) in [
        (
            &["--out", "zones"][..],
            "`--out zones`: there is no step `zones`",
        ),
        (
            &["--out", "nope=x.csv"],
            "`--out nope`: there is no step `nope`",
        ),
        (
            &["--out", "by_zon=x.csv"],
            "`--out by_zon`: there is no step `by_zon`. Did you mean `by_zone`?",
        ),
        (
            &["--out", "by_zone.x"],
            "`--out by_zone.x`: write `by_zone.output`",
        ),
        (
            &["--out", "by_zone="],
            "`--out by_zone=` has no file after the `=`",
        ),
        (
            &["--out", "by_zone=x.png"],
            "`--out by_zone=x.png`: a table can be written as `.csv` or `.parquet`",
        ),
        (
            &["--out", "by_zone=data/trips.csv"],
            "`--out by_zone=data/trips.csv`: that would change the data of `trips`",
        ),
        (
            &["--out", "by_zone", "--out", "long_trips"],
            "only one `--out` can go through the pipe; write the others to a file, such as `--out x=x.csv`",
        ),
        (
            &["--in", "trips", "--in", "zones"],
            "only one `--in` can take what arrives through the pipe",
        ),
        (
            &["--in", "by_zone=data"],
            "--in by_zone: there is no such data node; there is `trips`, `zones`",
        ),
    ] {
        let ended = cakrawala(&demo, &[&["run"], arguments].concat(), "", false);
        assert_eq!(ended.code, Some(1), "{arguments:?}");
        assert_eq!(ended.errors.lines().next(), Some(expected));
        assert_eq!(ended.output, "");
    }
}

#[test]
fn a_reader_that_stops_early_is_no_mistake() {
    let demo = Demo::new(
        "[nodes.many]\ncode = \"many.sql\"\n",
        &[("many.sql", "SELECT range AS a FROM range(1000000)")],
    );
    let mut child = command(&demo, &["run", "--out", "many"], false)
        .spawn()
        .expect("start");
    drop(child.stdout.take());
    let ended = child.wait_with_output().expect("wait");
    assert!(
        ended.status.success(),
        "{}",
        String::from_utf8_lossy(&ended.stderr)
    );
}

/// Each branch waits until the other one has started, so this only ends if
/// they run at the same time.
#[test]
fn branches_run_at_the_same_time_and_fail_alone() {
    let step = script(
        r#"case $1 in
            left) other=right;; right) other=left;;
            bad) echo oops >&2; exit 3;; *) echo $1; exit;;
        esac
        touch $1.started
        for i in $(seq 200); do
            if [ -e $other.started ]; then echo $1; exit; fi
            sleep 0.1
        done
        exit 1"#,
        r#"$me = $args[0]
        if ($me -eq "bad") { [Console]::Error.WriteLine("oops"); exit 3 }
        if ($me -ne "left" -and $me -ne "right") { $me; exit }
        $other = if ($me -eq "left") { "right" } else { "left" }
        New-Item "$me.started" | Out-Null
        foreach ($i in 1..200) {
            if (Test-Path "$other.started") { $me; exit }
            Start-Sleep -Milliseconds 100
        }
        exit 1"#,
    );
    let nodes = [
        self::step(step.run, "left", "left", FREE),
        self::step(step.run, "right", "right", FREE),
        self::step(step.run, "bad", "bad", ""),
        self::step(step.run, "next", "next", "after = [\"bad\"]"),
        self::step(step.run, "last", "last", "after = [\"next\", \"left\"]"),
        self::step(step.run, "fine", "fine", "after = [\"left\", \"right\"]"),
    ];
    let demo = Demo::new(&nodes.concat(), &[step.file]);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(1));
    for line in [
        "  left   done       TIME",
        "  right  done       TIME",
        "  fine   done       TIME",
        "  bad    failed     TIME",
        "  next   skipped    needs bad",
        "  last   skipped    needs bad",
        "  oops",
        "Everything it printed: cakrawala log bad",
        "1 step failed, 2 skipped, 3 done",
    ] {
        let errors = without_times(&ended.errors);
        assert!(
            errors.lines().any(|found| found == line),
            "{line}\n{errors}"
        );
    }
    let program = step.run.split('"').nth(1).expect("a program");
    assert!(
        ended
            .errors
            .contains(&format!("\nbad: `{program}`: it failed (")),
        "{}",
        ended.errors
    );

    let log = cakrawala(&demo, &["log", "bad"], "", false);
    assert!(log.output.starts_with("today "), "{}", log.output);
    assert!(log.output.contains(", failed after "), "{}", log.output);
    assert!(log.output.ends_with("\noops\n"), "{}", log.output);
}

#[test]
fn the_log_of_many_files_says_which_is_which() {
    let step = script(
        "cat $1 >&2; echo x",
        "[Console]::Error.WriteLine((Get-Content $args[0])); 1",
    );
    let nodes = format!(
        "[nodes.files]\ndata = \"files/\"\n\
         [nodes.each]\nrun = [{}, \"{{files}}\"]\ninputs = [\"files\"]\nfor_each = \"files\"\ngives = \"txt\"\n",
        step.run
    );
    let files = [
        step.file,
        ("files/a.txt", "one\n"),
        ("files/b/c.txt", "two\n"),
    ];
    let demo = Demo::new(&nodes, &files);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let log = cakrawala(&demo, &["log", "each"], "", false).output;
    let (_, printed) = log.split_once('\n').expect("two parts");
    assert_eq!(printed, "== a.txt ==\none\n== b/c.txt ==\ntwo\n");
}

/// A program that writes to a file again and again, until it is stopped.
fn endless() -> Demo {
    let step = script(
        "while true; do echo x >> beats; sleep 0.05; done",
        "while ($true) { Add-Content beats x; Start-Sleep -Milliseconds 50 }",
    );
    // The program that really works is a child of the first one.
    let nodes = self::step(step.run, "slow", "", FREE);
    Demo::new(&nodes, &[step.file])
}

fn beats(demo: &Demo) -> u64 {
    fs::metadata(demo.folder.path().join("beats")).map_or(0, |found| found.len())
}

fn wait_for_beats(demo: &Demo) {
    let start = Instant::now();
    while beats(demo) == 0 {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "it did not start"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn assert_silence(demo: &Demo) {
    let start = Instant::now();
    loop {
        let before = beats(demo);
        std::thread::sleep(Duration::from_millis(500));
        if beats(demo) == before {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "it is still running"
        );
    }
}

#[test]
fn programs_end_when_cakrawala_is_killed() {
    let demo = endless();
    let mut child = command(&demo, &["run"], true)
        .stdin(Stdio::null())
        .spawn()
        .expect("start");
    wait_for_beats(&demo);
    child.kill().expect("kill");
    child.wait().expect("wait");
    assert_silence(&demo);
}

/// Nobody would know about the program if it could start before that. Several
/// at the same time, because it takes a busy computer to notice.
#[cfg(unix)]
#[test]
fn a_program_ends_even_if_cakrawala_is_killed_at_once() {
    let step = script(
        "kill -9 $PPID; for i in {1..100}; do echo x >> beats; sleep 0.05; done",
        "",
    );
    let nodes = self::step(step.run, "slow", "", FREE);
    let demos: Vec<Demo> = (0..ATTEMPTS)
        .map(|_| Demo::new(&nodes, &[step.file]))
        .collect();
    std::thread::scope(|scope| {
        for demo in &demos {
            scope.spawn(|| {
                let ended = command(demo, &["run"], true)
                    .stdin(Stdio::null())
                    .status()
                    .expect("start");
                let signal = std::os::unix::process::ExitStatusExt::signal(&ended);
                assert_eq!(signal, Some(9));
            });
        }
    });
    // Time for the last ones to be ended.
    std::thread::sleep(Duration::from_secs(1));
    let before: Vec<u64> = demos.iter().map(beats).collect();
    std::thread::sleep(Duration::from_millis(500));
    let left = demos
        .iter()
        .zip(before)
        .filter(|(demo, before)| beats(demo) != *before);
    assert_eq!(left.count(), 0, "of {ATTEMPTS} are still running");
}

#[cfg(unix)]
const ATTEMPTS: usize = 40;

/// Some programs leave the process group they were started in, such as
/// `timeout`.
#[cfg(unix)]
#[test]
fn programs_that_make_their_own_group_end_too() {
    let demo = || {
        let demo = endless();
        let manifest = demo.folder.path().join("cakrawala.toml");
        let text = fs::read_to_string(&manifest).expect("read");
        let leave = r#"run = ["perl", "-e", "setpgrp(0, 0); exec @ARGV", "#;
        fs::write(&manifest, text.replace("run = [", leave)).expect("write");
        demo
    };
    std::thread::scope(|scope| {
        for signal in ["-INT", "-KILL"] {
            scope.spawn(move || {
                let demo = demo();
                let mut child = command(&demo, &["run"], true)
                    .stdin(Stdio::null())
                    .spawn()
                    .expect("start");
                wait_for_beats(&demo);
                let sent = std::process::Command::new("kill")
                    .args([signal, &child.id().to_string()])
                    .status();
                assert!(sent.expect("kill").success());
                child.wait().expect("wait");
                assert_silence(&demo);
            });
        }
    });
}

#[cfg(unix)]
#[test]
fn an_interrupted_run_stops_its_programs() {
    let demo = endless();
    let child = command(&demo, &["run"], true)
        .stdin(Stdio::null())
        .spawn()
        .expect("start");
    wait_for_beats(&demo);
    let sent = std::process::Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status();
    assert!(sent.expect("kill").success());
    let ended = child.wait_with_output().expect("wait");
    assert_eq!(ended.status.code(), Some(130));
    let errors = String::from_utf8_lossy(&ended.stderr);
    assert!(
        errors.ends_with("  slow  stopped\n\n1 step stopped\n"),
        "{errors}"
    );
    assert_silence(&demo);
    let log = cakrawala(&demo, &["log", "slow"], "", false);
    assert!(log.output.contains(", stopped after "), "{}", log.output);
}

/// `uv` asks the project's own build code which packages it needs, so even
/// looking at such a project would run code. That is refused after the approval
/// too, because it would run outside the sandbox.
#[test]
fn nothing_of_a_project_runs_before_it_is_approved() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\n",
        &[
            ("x.py", "def run(): return 'x'\n"),
            (
                "pyproject.toml",
                "[project]\nname = \"x\"\nversion = \"0\"\nrequires-python = \">=3.10\"\ndynamic = [\"dependencies\"]\n\
                 [build-system]\nrequires = []\nbuild-backend = \"backend\"\nbackend-path = [\".\"]\n",
            ),
            (
                "backend.py",
                "from pathlib import Path\nPath('ran').write_text('yes')\n\
                 def prepare_metadata_for_build_wheel(folder, *_):\n\
                 \x20   place = Path(folder, 'x-0.dist-info')\n\
                 \x20   place.mkdir()\n\
                 \x20   (place / 'METADATA').write_text('Metadata-Version: 2.1\\nName: x\\nVersion: 0\\n')\n\
                 \x20   (place / 'WHEEL').write_text('Wheel-Version: 1.0\\n')\n\
                 \x20   return place.name\n\
                 prepare_metadata_for_build_editable = prepare_metadata_for_build_wheel\n\
                 def build_wheel(*_): raise SystemExit(1)\n\
                 build_editable = build_wheel\n",
            ),
        ],
    );
    let locked = std::process::Command::new("uv")
        .args(["lock", "--quiet"])
        .current_dir(demo.folder.path())
        .env("UV_CACHE_DIR", common::DOWNLOADS)
        .status();
    assert!(locked.expect("uv").success());
    let ran = demo.folder.path().join("ran");
    for arguments in [
        &["run"][..],
        &["status"],
        &["why", "x"],
        &["run", "--out", "x"],
        &["check"],
    ] {
        let _ = fs::remove_file(&ran);
        let cache = tempfile::tempdir().expect("folder");
        let mut started = command(&demo, arguments, false);
        started
            .env("UV_CACHE_DIR", cache.path())
            .stdin(Stdio::null());
        let ended = started.output().expect("start");
        if arguments != ["check"] {
            assert_eq!(ended.status.code(), Some(1));
            assert_eq!(
                String::from_utf8_lossy(&ended.stderr),
                "demo needs your approval first: run `cakrawala approve` in a terminal\n"
            );
        }
        assert!(!ran.exists(), "{arguments:?}");
    }
    let cache = tempfile::tempdir().expect("folder");
    let mut status = command(&demo, &["status"], true);
    status.env("UV_CACHE_DIR", cache.path());
    let status = String::from_utf8(status.output().expect("start").stdout).expect("text");
    assert!(status.contains("`dynamic` in `pyproject.toml`"), "{status}");
    assert!(!ran.exists());
    // This test would be worth nothing if that code could not run at all. `uv`
    // remembers the answer, so it needs an empty memory.
    let exported = std::process::Command::new("uv")
        .args(["export", "--quiet", "--locked"])
        .current_dir(demo.folder.path())
        .env("UV_CACHE_DIR", cache.path())
        .output();
    exported.expect("uv");
    assert!(ran.exists());
}

#[test]
fn a_wrong_folder_is_left_alone() {
    let demo = taxi();
    fs::create_dir(demo.folder.path().join("empty")).expect("create");
    for folder in ["typo/taxi", "empty"] {
        let ended = cakrawala(&demo, &["run", folder, "--in", "trips"], "x", false);
        assert_eq!(ended.code, Some(1));
        assert!(
            ended
                .errors
                .starts_with(&format!("There is no project in {folder}, because")),
            "{}",
            ended.errors
        );
    }
    let mut here = command(&demo, &["run", "--in", "trips"], false);
    here.current_dir(demo.folder.path().join("empty"));
    let ended = here.output().expect("start");
    assert_eq!(
        String::from_utf8_lossy(&ended.stderr),
        "There is no project here, because there is no cakrawala.toml.\n\
         Go to the folder of your project, or name it: cakrawala run --in trips FOLDER\n"
    );
    assert!(!demo.folder.path().join("typo").exists());
    assert!(!demo.folder.path().join("empty/.cakrawala").exists());
}

#[cfg(unix)]
#[test]
fn a_private_file_stays_private() {
    use std::os::unix::fs::PermissionsExt;
    let demo = taxi();
    demo.write("out.csv", "old");
    let path = demo.folder.path().join("out.csv");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("change");
    let ended = cakrawala(&demo, &["run", "--out", "by_zone=out.csv"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert_eq!(fs::read_to_string(&path).expect("read"), BY_ZONE);
    let mode = fs::metadata(&path).expect("look").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_result_cannot_become_a_new_file_of_its_own_data() {
    let step = script("ls $1", "(Get-ChildItem $args[0]).Name");
    let nodes = format!(
        "[nodes.files]\ndata = \"files/\"\n\
         [nodes.x]\nrun = [{}, \"{{files}}\"]\ninputs = [\"files\"]\ngives = \"txt\"\n",
        step.run
    );
    let demo = Demo::new(&nodes, &[step.file, ("files/a", "one")]);
    let ended = cakrawala(&demo, &["run", "--out", "x=files/new.txt"], "", true);
    assert_eq!(
        ended.errors,
        "`--out x=files/new.txt`: that would change the data of `files`\n"
    );
}

#[cfg(unix)]
#[test]
fn waiting_for_a_pipe_can_be_interrupted() {
    use std::io::Write;

    let demo = taxi();
    let mut child = command(&demo, &["run", "--in", "trips"], false)
        .stdin(Stdio::piped())
        .spawn()
        .expect("start");
    // Long enough to be waiting for the rest.
    child
        .stdin
        .as_mut()
        .expect("input")
        .write_all(b"start")
        .expect("write");
    std::thread::sleep(Duration::from_secs(1));
    let sent = std::process::Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status();
    assert!(sent.expect("kill").success());
    let start = Instant::now();
    while child.try_wait().expect("wait").is_none() {
        assert!(start.elapsed() < Duration::from_secs(5), "it goes on");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Otherwise a project could bring its own approval.
#[test]
fn approvals_are_never_looked_up_in_the_current_folder() {
    let demo = taxi();
    for home in ["", "home"] {
        let mut started = command(&demo, &["approve"], false);
        started.env("CAKRAWALA_HOME", home).stdin(Stdio::null());
        let ended = started.output().expect("start");
        assert_eq!(
            String::from_utf8_lossy(&ended.stderr).trim_end(),
            "CAKRAWALA_HOME has to be a complete path"
        );
    }
}

/// On Windows, looking at such a path contacts the other computer. Here it is
/// a folder, which would be noticed.
#[cfg(unix)]
#[test]
fn a_pipe_does_not_look_for_data_on_another_computer() {
    let other = tempfile::tempdir().expect("folder");
    let place = other.path().join("t.csv");
    fs::create_dir(&place).expect("create");
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"/{}\"\n[nodes.s]\ncode = \"s.sql\"\ninputs = [\"t\"]\n",
            place.display()
        ),
        &[("s.sql", "FROM t")],
    );
    let ended = cakrawala(&demo, &["run", "--in", "t", "--out", "s"], "a\n1\n", false);
    assert_eq!(ended.output, "a\n1\n", "{}", ended.errors);
}

/// Following the project's own instructions must not change the user's files.
#[cfg(unix)]
#[test]
fn a_link_in_the_project_cannot_send_a_result_elsewhere() {
    let demo = taxi();
    let other = tempfile::tempdir().expect("folder");
    let mine = other.path().join("mine");
    fs::write(&mine, "mine").expect("write");
    let link = |from: &Path, to: &str| {
        std::os::unix::fs::symlink(from, demo.folder.path().join(to)).expect("link");
    };
    link(&mine, "out.csv");
    link(&other.path().join("new"), "new.csv");
    link(other.path(), "folder");
    for file in ["out.csv", "new.csv", "folder/mine"] {
        let wish = format!("by_zone={file}");
        let ended = cakrawala(&demo, &["run", "--out", &wish], "", false);
        assert_eq!(
            ended.errors,
            format!(
                "`--out {wish}`: the project has a link there, which leads out of its folder\n"
            )
        );
    }
    assert_eq!(fs::read_to_string(&mine).expect("read"), "mine");
    assert_eq!(fs::read_dir(other.path()).expect("list").count(), 1);

    // A link of the user's own is fine.
    let own = other.path().join("own.csv");
    std::os::unix::fs::symlink(&mine, &own).expect("link");
    let wish = format!("by_zone={}", own.display());
    let ended = cakrawala(&demo, &["run", "--out", &wish], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert_eq!(fs::read_to_string(&mine).expect("read"), BY_ZONE);
}

/// The same link, with other ways to say where it is.
#[cfg(unix)]
#[test]
fn a_link_in_the_project_is_found_from_every_folder() {
    let demo = taxi();
    let other = tempfile::tempdir().expect("folder");
    let mine = other.path().join("mine.csv");
    fs::write(&mine, "mine").expect("write");
    let project = demo.folder.path();
    fs::create_dir(project.join("docs")).expect("create");
    let link = |from: &Path, to: &Path| {
        std::os::unix::fs::symlink(from, to).expect("link");
    };
    link(&mine, &project.join("docs/out.csv"));
    link(other.path(), &project.join("folder"));
    link(Path::new("docs"), &project.join("inside"));
    let alias = other.path().join("alias");
    link(project, &alias);
    let content = |file: &Path| fs::read_to_string(file).expect("read");
    let docs = project.join("docs");
    let full = docs.join("out.csv").display().to_string();
    let through = alias.join("docs/out.csv").display().to_string();
    let run = |place: &Path, project: &str, file: &str| {
        let wish = format!("by_zone={file}");
        let mut started = command(&demo, &["run", project, "--out", &wish], false);
        let ended = started.current_dir(place).stdin(Stdio::null()).output();
        String::from_utf8(ended.expect("start").stderr).expect("text")
    };
    for (place, project, file) in [
        (&*docs, "..", "out.csv"),
        (&docs, "..", "../folder/mine.csv"),
        (&docs, "..", "../new/../folder/mine.csv"),
        (&docs, "..", "../inside/out.csv"),
        (other.path(), "alias", &full),
        (&docs, "..", &through),
    ] {
        let errors = run(place, project, file);
        let refused = "the project has a link there, which leads out of its folder\n";
        assert!(errors.ends_with(refused), "{file}: {errors}");
        assert_eq!(content(&mine), "mine", "{file}");
    }

    // The folder that the link leads to belongs to the user.
    run(&docs, "..", "../inside/good.csv");
    assert_eq!(content(&docs.join("good.csv")), BY_ZONE);
    let file = mine.display().to_string();
    run(&docs, "..", &file);
    assert_eq!(content(&mine), BY_ZONE);
}

/// A project can come with a log of its own.
#[cfg(unix)]
#[test]
fn a_log_cannot_be_a_link_to_another_file() {
    let demo = taxi();
    cakrawala(&demo, &["run"], "", false);
    demo.write("secret", "secret");
    let log = demo.folder.path().join(".cakrawala/logs/by_zone.log");
    std::os::unix::fs::symlink(demo.folder.path().join("secret"), log).expect("link");
    let ended = cakrawala(&demo, &["log", "by_zone"], "", false);
    assert!(
        ended.output.ends_with("SQL prints nothing\n"),
        "{}",
        ended.output
    );
}

/// Two branches that both read a file from the web, one of them through a step
/// that runs inside it.
fn branches(address: &str) -> String {
    format!(
        "[nodes.far]\ndata = \"{address}\"\n\
         [nodes.clean]\ncode = \"clean.sql\"\ninputs = [\"far\"]\n\
         [nodes.left]\ncode = \"left.sql\"\ninputs = [\"clean\"]\n\
         [nodes.right]\ncode = \"right.sql\"\ninputs = [\"far\"]\n"
    )
}

const TAGGED: fn(usize) -> String = |number| format!("ETag: \"v{number}\"\r\n");

const BRANCHES: [(&str, &str); 3] = [
    ("clean.sql", "SELECT a + 1 AS a FROM far"),
    ("left.sql", "SELECT a * 10 AS a FROM clean"),
    ("right.sql", "SELECT a * 100 AS a FROM far"),
];

#[test]
fn a_remote_file_that_two_branches_read_is_fetched_once() {
    let (address, _, sent) = serve_and_count(TAGGED);
    let alone = Demo::new(&branches(&address), &BRANCHES);
    let ended = cakrawala(&alone, &["run", "--out", "right"], "", true);
    assert_eq!(ended.output, "a\n100\n", "{}", ended.errors);
    let by_one = sent.swap(0, Ordering::Relaxed);

    let both = Demo::new(&branches(&address), &BRANCHES);
    let ended = cakrawala(&both, &["run"], "", true);
    assert!(
        ended.errors.contains("\n2 steps done in "),
        "{}",
        ended.errors
    );
    assert_eq!(sent.load(Ordering::Relaxed), by_one);
    let left = cakrawala(&both, &["run", "--out", "left"], "", true);
    assert_eq!(left.output, "a\n20\n", "{}", left.errors);
}

#[test]
fn a_mistake_in_one_branch_leaves_the_other_alone() {
    let (address, _, _) = serve_and_count(TAGGED);
    let mut files = BRANCHES;
    files[0].1 = "SELECT a\n  + oops AS a FROM far";
    let demo = Demo::new(&branches(&address), &files);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(1), "{}", ended.errors);
    assert!(ended.errors.contains("\n  right  done"), "{}", ended.errors);
    assert!(ended.errors.contains("clean.sql:2: "), "{}", ended.errors);
    let right = cakrawala(&demo, &["run", "--out", "right"], "", true);
    assert_eq!(right.output, "a\n100\n", "{}", right.errors);
    assert!(
        right.errors.contains("right  unchanged"),
        "{}",
        right.errors
    );
}
