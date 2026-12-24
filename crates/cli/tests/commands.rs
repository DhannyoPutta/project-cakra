//! Runs steps that start real programs: Bash on Linux and macOS, PowerShell on
//! Windows. Each test has the same step in both.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod common;

use common::{Demo, FREE, Script, duck, keys, only, read, results, rows, script, try_node};
#[cfg(unix)]
use common::{cakrawala, lines};

fn text(demo: &Demo) -> String {
    let saved = demo.run(&duck()).expect("it runs");
    read(only(&saved))
}

/// One step with two results, one value and one setting, and SQL on one of the
/// results: every wire goes from a named exit to a named entry.
#[test]
fn named_results_go_to_named_inputs() {
    let step = script(
        "grep -v \"$3\" \"$1\" | head -n \"$2\" > \"$4\"\n\
         printf 'kept\\n%s\\n' \"$(wc -l < \"$4\" | tr -d ' ')\" > \"$5\"\n",
        "param($from, $most, $skip, $clean, $report)\n\
         $kept = @(Get-Content $from | Where-Object { $_ -notmatch $skip } | Select-Object -First $most)\n\
         $kept | Set-Content $clean\n\
         \"kept\", $kept.Count | Set-Content $report\n",
    );
    let limit = if cfg!(windows) {
        r#""pwsh", "-NoProfile", "-Command", "2""#
    } else {
        r#""echo", "2""#
    };
    let demo = Demo::new(
        &format!(
            "[nodes.reads]\ndata = \"reads.txt\"\n\
             [nodes.few]\nrun = [{limit}]\ngives = \"value\"\n\
             [nodes.trim]\n\
             run = [{}, \"{{from}}\", \"{{most}}\", \"{{skip}}\", \"{{clean}}\", \"{{report}}\"]\n\
             inputs = {{ from = \"reads\", most = \"few\" }}\n\
             settings = {{ skip = \"bad\" }}\n\
             gives = {{ clean = \"txt\", report = \"csv\" }}\n\
             [nodes.x_sum]\ncode = \"sum.sql\"\ninputs = {{ stats = \"trim.report\" }}\n",
            step.run
        ),
        &[
            ("reads.txt", "one\nbad\ntwo\nthree\n"),
            ("sum.sql", "SELECT kept * 10 AS a FROM stats"),
            step.file,
        ],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(rows(only(&saved), "a"), ["20"]);
    // few, clean, report and the sum.
    assert_eq!(results(&demo), 4);
}

#[test]
fn an_input_and_a_result_that_are_not_named_go_through_like_a_pipe() {
    let step = script(
        "tr a-z A-Z\n",
        "[Console]::In.ReadToEnd().ToUpper().Trim()\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.txt\"\n[nodes.up]\nrun = [{}]\ninputs = [\"t\"]\ngives = \"txt\"\n",
            step.run
        ),
        &[("t.txt", "hello\n"), step.file],
    );
    assert_eq!(text(&demo), "HELLO\n");
}

/// The scripts are for Bash, which most Windows computers lack.
#[cfg(not(windows))]
#[test]
fn the_reads_example_runs() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/reads");
    let results = tempfile::tempdir().expect("folder");
    let store = cakrawala_engine::store::Store::new(results.path());
    let saved = common::run_all(&folder, &store, &duck()).expect("it runs");
    assert_eq!(
        rows(only(&saved["summary"]), "sample, kept, percent_kept"),
        ["control|6|75.0", "treated|5|62.5"]
    );
    assert_eq!(read(only(&saved["bases"])).lines().count(), 9);
}

const COPY: (&str, &str) = (
    "cat \"$1\" > \"$2\"\n",
    "param($from, $to)\n[IO.File]::WriteAllBytes($to, [IO.File]::ReadAllBytes($from))\n",
);

/// A sum of whole numbers is where Parquet would round.
#[test]
fn tables_reach_a_program_exactly_as_csv_or_parquet() {
    let step = script(COPY.0, COPY.1);
    let copy = |input: &str, gives: &str| {
        let demo = Demo::new(
            &format!(
                "[nodes.total]\ncode = \"total.sql\"\n\
                 [nodes.x]\nrun = [{}, \"{{{input}}}\", \"{{output}}\"]\ninputs = [\"total\"]\ngives = \"{gives}\"\n\
                 [nodes.y]\ncode = \"y.sql\"\ninputs = [\"x\"]\n",
                step.run
            ),
            &[
                (
                    "total.sql",
                    "SELECT 9007199254740993::HUGEINT AS s, 'a,b' AS \"odd \"\" name\", \
                     [{'n': s}] AS list",
                ),
                (
                    "y.sql",
                    "SELECT s, x.\"odd \"\" name\" AS t, list::VARCHAR AS list FROM x",
                ),
                step.file,
            ],
        );
        rows(only(&demo.run(&duck()).expect("it runs")), "s, t, list")
    };
    assert_eq!(
        copy("total", "csv"),
        ["9007199254740993|a,b|[{'n': 9007199254740993}]"]
    );
    assert_eq!(
        copy("total.parquet", "parquet"),
        ["9007199254740993|a,b|[{'n': 9007199254740993}]"]
    );
}

#[test]
fn folders_go_in_and_come_out() {
    let step = script(
        "for f in \"$1\"/*; do cat \"$f\" \"$f\" > \"$2/$(basename \"$f\")\"; done\n",
        "param($from, $to)\n\
         Get-ChildItem $from | ForEach-Object { (Get-Content $_), (Get-Content $_) | Set-Content (Join-Path $to $_.Name) }\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.photos]\ndata = \"photos/\"\n\
             [nodes.twice]\nrun = [{}, \"{{photos}}\", \"{{output}}\"]\ninputs = [\"photos\"]\ngives = \"folder\"\n",
            step.run
        ),
        &[
            ("photos/a b.txt", "1\n"),
            ("photos/c.txt", "2\n"),
            step.file,
        ],
    );
    let before = keys(&demo, "twice");
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(read(&only(&saved).join("a b.txt")), "1\n1\n");
    assert_eq!(read(&only(&saved).join("c.txt")), "2\n2\n");

    demo.write("photos/new.txt", "3\n");
    assert_ne!(keys(&demo, "twice"), before);
}

#[test]
fn a_program_that_fails_shows_its_last_words_and_leaves_nothing() {
    let step = script(
        "echo half > \"$1\"\necho 'cannot read the genome' >&2\nexit 3\n",
        "param($to)\n'half' | Set-Content $to\n[Console]::Error.WriteLine('cannot read the genome')\nexit 3\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.x]\nrun = [{}, \"{{output}}\"]\ngives = \"txt\"\n",
            step.run
        ),
        &[step.file],
    );
    let problem = demo.run(&duck()).expect_err("it fails").to_string();
    assert!(
        problem.starts_with("cakrawala.toml:4: node `x`: `"),
        "{problem}"
    );
    assert!(problem.contains(": 3)"), "{problem}");
    assert!(problem.ends_with("\n  cannot read the genome"), "{problem}");
    assert_eq!(results(&demo), 0);
}

#[test]
fn a_result_has_to_be_what_the_step_promised() {
    let step = script(
        "case \"$1\" in *folder*) mkdir \"$2\";; *lines*) printf 'a\\nb\\n' > \"$2\";; esac\n",
        "param($what, $to)\n\
         if ($what -eq 'folder') { New-Item -ItemType Directory $to | Out-Null }\n\
         if ($what -eq 'lines') { \"a\", \"b\" | Set-Content $to }\n",
    );
    for (what, gives, expected) in [
        ("nothing", "txt", "ended without writing `{output}`"),
        ("folder", "txt", "it is a folder and not a `txt` file"),
        ("lines", "value", "a value has to be one line of text"),
    ] {
        let demo = Demo::new(
            &format!(
                "[nodes.x]\nrun = [{}, \"{what}\", \"{{output}}\"]\ngives = \"{gives}\"\n",
                step.run
            ),
            &[step.file],
        );
        let problem = demo.run(&duck()).expect_err(what).to_string();
        assert!(problem.ends_with(expected), "{problem}");
        assert_eq!(results(&demo), 0);
    }
}

/// Starts another process that writes to `beat.txt` again and again, and then
/// waits for it, or ends at once if told so.
fn heart() -> Script {
    script(
        "(while true; do echo x >> beat.txt; sleep 0.05; done) &\n\
         while [ ! -s beat.txt ]; do sleep 0.05; done\n\
         echo started\n\
         [ \"$1\" = leave ] || wait\n",
        "param($what)\n\
         $loop = 'while ($true) { Add-Content beat.txt x; Start-Sleep -Milliseconds 50 }'\n\
         $other = Start-Process pwsh -ArgumentList '-NoProfile', '-Command', \"`\"$loop`\"\" -NoNewWindow -PassThru\n\
         while (-not (Test-Path beat.txt)) { Start-Sleep -Milliseconds 50 }\n\
         'started'\n\
         if ($what -ne 'leave') { $other.WaitForExit() }\n",
    )
}

fn heart_demo(what: &str) -> Demo {
    let step = heart();
    let nodes = format!(
        "[nodes.x]\n{FREE}run = [{}, \"{what}\"]\ngives = \"txt\"\n",
        step.run
    );
    Demo::new(&nodes, &[step.file])
}

fn assert_no_beat(demo: &Demo) {
    let beat = demo.folder.path().join("beat.txt");
    let size = || std::fs::metadata(&beat).expect("it started").len();
    // A write that was under way may still arrive.
    std::thread::sleep(Duration::from_millis(200));
    let before = size();
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(size(), before, "something is still running");
}

#[test]
fn stopping_a_step_also_ends_what_it_started() {
    let demo = heart_demo("wait");
    let stop = Arc::new(AtomicBool::new(false));
    let later = Arc::clone(&stop);
    let beat = demo.folder.path().join("beat.txt");
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !beat.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        later.store(true, Ordering::Relaxed);
    });
    let problem = try_node(&demo, "x", &stop).expect_err("stopped");
    assert_eq!(problem.to_string(), "cakrawala.toml:4: node `x`: stopped");
    assert_no_beat(&demo);
    assert_eq!(results(&demo), 0);
}

#[test]
fn what_a_step_leaves_running_is_ended_too() {
    let demo = heart_demo("leave");
    assert_eq!(text(&demo), "started\n");
    assert_no_beat(&demo);
}

#[test]
fn only_known_environment_variables_are_passed_on() {
    let step = script(
        "echo \"[$CARGO_MANIFEST_DIR]\"\n[ -n \"$PATH\" ]\n",
        "\"[$env:CARGO_MANIFEST_DIR]\"\nif (-not $env:PATH) { exit 1 }\n",
    );
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    let demo = Demo::new(
        &format!("[nodes.x]\nrun = [{}]\ngives = \"txt\"\n", step.run),
        &[step.file],
    );
    assert_eq!(text(&demo), "[]\n");
}

#[test]
fn a_step_runs_again_when_anything_it_uses_changes() {
    let step = script("cat lib/a.txt\n", "Get-Content lib/a.txt\n");
    let nodes = |setting: &str| {
        format!(
            "[nodes.x]\nrun = [{}, \"{{n}}\"]\nsettings = {{ n = {setting} }}\nuses = [\"lib/\"]\ngives = \"txt\"\n\
             [nodes.y]\nrun = [\"no-such-program-here\"]\ngives = \"txt\"\n",
            step.run
        )
    };
    let demo = Demo::new(&nodes("1"), &[("lib/a.txt", "1\n"), step.file]);
    let first = keys(&demo, "x").expect("a key");
    assert_eq!(keys(&demo, "x"), Ok(first.clone()));

    demo.write("lib/a.txt", "2\n");
    let second = keys(&demo, "x").expect("a key");
    demo.write(step.file.0, "\n");
    let third = keys(&demo, "x").expect("a key");
    demo.write(
        "cakrawala.toml",
        &format!("[project]\nname = \"demo\"\nformat = 1\n{}", nodes("2")),
    );
    let fourth = keys(&demo, "x").expect("a key");
    let mut all = vec![first, second, third, fourth];
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 4);
    assert_eq!(
        keys(&demo, "y"),
        Err("the program `no-such-program-here` is not installed on this computer".to_owned())
    );
}

#[test]
fn a_step_that_changes_its_own_input_leaves_no_result() {
    let step = script(
        "echo changed > \"$1\"\n",
        "param($from)\n'changed' | Set-Content $from\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.txt\"\n[nodes.x]\n{FREE}run = [{}, \"{{t}}\"]\ninputs = [\"t\"]\ngives = \"txt\"\n",
            step.run
        ),
        &[("t.txt", "hello\n"), step.file],
    );
    let problem = demo.run(&duck()).expect_err("the data changed").to_string();
    assert!(problem.contains("the data of `t` changed"), "{problem}");
    assert_eq!(results(&demo), 0);
}

#[test]
fn a_saved_result_cannot_be_changed_by_accident() {
    let step = script("echo hello\n", "'hello'\n");
    let demo = Demo::new(
        &format!("[nodes.x]\nrun = [{}]\ngives = \"txt\"\n", step.run),
        &[step.file],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert!(std::fs::write(only(&saved), "other").is_err());
    // Running it again gives the same content, which is left alone.
    assert_eq!(text(&demo), "hello\n");
}

/// Read-only files do not stop a program from adding or replacing one.
#[test]
fn a_step_cannot_change_the_result_of_another() {
    let step = script(
        "case \"$1\" in\n\
         make) echo 1 > \"$2/a.txt\";;\n\
         fail) echo 2 > \"$2/b.txt\"; exit 1;;\n\
         *) echo 2 > \"$2/b.txt\";;\n\
         esac\n",
        "param($what, $folder)\n\
         if ($what -eq 'make') { '1' | Set-Content \"$folder/a.txt\" }\n\
         else { '2' | Set-Content \"$folder/b.txt\" }\n\
         if ($what -eq 'fail') { exit 1 }\n",
    );
    for (what, expected) in [("add", ""), ("fail", "it failed")] {
        let demo = Demo::new(
            &format!(
                "[nodes.made]\n{FREE}run = [{0}, \"make\", \"{{output}}\"]\ngives = \"folder\"\n\
                 [nodes.next]\n{FREE}run = [{0}, \"{what}\", \"{{made}}\"]\ninputs = [\"made\"]\ngives = \"txt\"\n",
                step.run
            ),
            &[step.file],
        );
        let problem = demo.run(&duck()).expect_err(what).to_string();
        assert!(problem.contains(expected), "{problem}");
        assert!(problem.contains("changed its input `made`"), "{problem}");
        // The damaged result is gone, so its step runs again.
        assert_eq!(results(&demo), 0, "{what}");
        assert!(keys(&demo, "next").is_err());
    }
}

#[test]
fn a_file_named_by_a_setting_counts_as_used() {
    let step = script("cat \"${1#--config=}\"\n", "param($c)\nGet-Content $c\n");
    let demo = Demo::new(
        &format!(
            "[nodes.x]\nrun = [{}, \"--config=conf/{{which}}.txt\"]\nsettings = {{ which = \"a\" }}\ngives = \"txt\"\n",
            step.run
        ),
        &[("conf/a.txt", "1\n"), step.file],
    );
    let before = keys(&demo, "x").expect("a key");
    demo.write("conf/a.txt", "2\n");
    assert_ne!(keys(&demo, "x"), Ok(before));
}

#[test]
fn an_input_of_a_command_may_have_any_name() {
    let step = script(COPY.0, COPY.1);
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ncode = \"s.sql\"\n\
             [nodes.x]\nrun = [{}, \"{{order}}\", \"{{output}}\"]\ninputs = {{ order = \"s\" }}\ngives = \"csv\"\n",
            step.run
        ),
        &[("s.sql", "SELECT 1 AS a"), step.file],
    );
    assert_eq!(text(&demo), "a\n1\n");
}

/// Linking is a common way to avoid a copy. The user's file must stay theirs.
#[cfg(unix)]
#[test]
fn a_result_that_is_linked_to_a_file_of_the_user_becomes_a_copy() {
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.txt\"\n\
             [nodes.x]\n{FREE}run = [\"ln\", \"{{t}}\", \"{{output}}\"]\ninputs = [\"t\"]\ngives = \"txt\"\n"
        ),
        &[("t.txt", "mine\n")],
    );
    let saved = demo.run(&duck()).expect("it runs");
    demo.write("t.txt", "new\n");
    assert_eq!(read(only(&saved)), "mine\n");
}

#[cfg(not(windows))]
/// The steps after it read the same data, some of them at the same time.
#[cfg(unix)]
#[test]
fn a_step_that_links_to_its_input_does_no_harm_to_the_others() {
    let step = |name: &str, script: &str| {
        format!(
            "[nodes.{name}]\n{FREE}run = [\"sh\", \"-c\", \"{script}\", \"sh\", \"{{t}}\", \"{{output}}\"]\n\
             inputs = [\"t\"]\ngives = \"csv\"\n"
        )
    };
    let nodes = [
        "[nodes.t]\ndata = \"t.csv\"\n".to_owned(),
        step("a_links", "ln $1 $2"),
        step("b_links", "ln $1 $2; sleep 1"),
        step("c_fails", "ln $1 $2; sleep 0.5; exit 1"),
        step("d_reads", "sleep 0.7; cat $1 > $2"),
        step("e_reads", "sleep 1.5; cat $1 > $2"),
        // It starts when all that is over.
        format!(
            "{}after = [\"b_links\", \"e_reads\"]\n",
            step("f_reads", "cat $1 > $2")
        ),
    ];
    let demo = Demo::new(&nodes.concat(), &[("t.csv", "a\n1\n")]);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert!(!ended.errors.contains("changed"), "{}", ended.errors);
    let ended = lines(&ended.output);
    for (step, end) in &ended {
        let expected = if step == "c_fails" { "failed" } else { "done" };
        assert!(end.starts_with(expected), "{ended:?}");
    }
}

#[test]
fn the_stores_example_runs() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/stores");
    let results = tempfile::tempdir().expect("folder");
    let store = cakrawala_engine::store::Store::new(results.path());
    let saved = common::run_all(&folder, &store, &duck()).expect("it runs");
    assert_eq!(
        rows(only(&saved["quality"]), "shop, received, left_out"),
        ["bandung|9|2", "jakarta|14|3", "surabaya|11|2"]
    );
    assert_eq!(
        rows(only(&saved["monthly"]), "shop, month, total"),
        [
            "bandung|2026-10|864000",
            "bandung|2026-11|370000",
            "jakarta|2026-10|1038000",
            "jakarta|2026-11|661000",
            "jakarta|2026-12|822000",
            "surabaya|2026-10|332000",
            "surabaya|2026-11|444000",
            "surabaya|2026-12|1489000",
        ]
    );
}

/// `{first}` is the text of a value, but the path of a file.
#[test]
fn a_result_of_another_type_makes_the_next_step_run_again() {
    let step = script("echo \"${1:-abc}\"\n", "param($text = 'abc')\n$text\n");
    let nodes = |gives: &str| {
        format!(
            "[nodes.first]\nrun = [{0}]\ngives = \"{gives}\"\n\
             [nodes.next]\nrun = [{0}, \"{{first}}\"]\ninputs = [\"first\"]\ngives = \"txt\"\n",
            step.run
        )
    };
    let demo = Demo::new(&nodes("value"), &[step.file]);
    demo.run(&duck()).expect("it runs");
    let before = keys(&demo, "next").expect("a key");
    let header = "[project]\nname = \"demo\"\nformat = 1\n";
    demo.write("cakrawala.toml", &format!("{header}{}", nodes("txt")));
    demo.run(&duck()).expect("it runs");
    assert_ne!(keys(&demo, "next"), Ok(before));
}

/// Whoever gives a step more time does not want to wait for it once more.
#[test]
fn other_limits_do_not_change_the_key() {
    let step = script("echo ok\n", "'ok'\n");
    let nodes = |limits: &str| {
        format!(
            "[nodes.x]\nrun = [{}]\ngives = \"txt\"\n{limits}\n[nodes.y]\ncode = \"y.sql\"\n{limits}\n",
            step.run
        )
    };
    let demo = Demo::new(&nodes(""), &[step.file, ("y.sql", "SELECT 1 AS a")]);
    let before = ["x", "y"].map(|node| keys(&demo, node).expect("a key"));
    for limits in [
        "limits = { time = \"1 h\" }",
        "limits = { time = \"2 h\", memory = \"4 GB\", disk = \"20 GB\" }",
    ] {
        let header = "[project]\nname = \"demo\"\nformat = 1\n";
        demo.write("cakrawala.toml", &format!("{header}{}", nodes(limits)));
        let now = ["x", "y"].map(|node| keys(&demo, node).expect("a key"));
        assert_eq!(now, before, "{limits}");
    }
}
