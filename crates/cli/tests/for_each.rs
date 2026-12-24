//! Steps that run once for each file in a folder.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod common;

use cakrawala_engine::store::Store;
use common::{
    Demo, FREE, Script, duck, keys, only, read, results, rows, run_all, run_project, script,
    try_node,
};

/// Copies one file, notes that it ran, and fails for a file that says `bad`. Several
/// run at once, and `Add-Content` of PowerShell loses lines then, so on Windows only
/// one at a time has the file open.
fn copy() -> Script {
    script(
        "echo \"$1\" >> ran.txt\n\
         if grep -q bad \"$1\"; then echo 'cannot use this' >&2; exit 1; fi\n\
         cat \"$1\" > \"$2\"\n",
        "param($from, $to)\n\
         $name = $from\n\
         while ($true) { try { $ran = [IO.File]::Open(\"$PWD\\ran.txt\", 'Append', 'Write', 'None'); break } catch { Start-Sleep -Milliseconds 20 } }\n\
         $line = [Text.Encoding]::UTF8.GetBytes(\"$name`n\")\n\
         $ran.Write($line, 0, $line.Length); $ran.Close()\n\
         if ((Get-Content -LiteralPath $from -Raw) -match 'bad') { [Console]::Error.WriteLine('cannot use this'); exit 1 }\n\
         [IO.File]::WriteAllBytes($to, [IO.File]::ReadAllBytes($from))\n",
    )
}

fn copies(gives: &str, files: &[(&str, &str)]) -> Demo {
    let step = copy();
    let nodes = format!(
        "[nodes.sales]\ndata = \"sales/\"\n\
         [nodes.x]\n{FREE}run = [{}, \"{{sales}}\", \"{{output}}\"]\ninputs = [\"sales\"]\nfor_each = \"sales\"\ngives = \"{gives}\"\n",
        step.run
    );
    let demo = Demo::new(&nodes, files);
    demo.write(step.file.0, step.file.1);
    demo
}

/// The names of the files the script ran for since the last time.
fn ran(demo: &Demo) -> Vec<String> {
    let path = demo.folder.path().join("ran.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    let mut names: Vec<String> = text
        .lines()
        .filter_map(|line| Some(Path::new(line).file_name()?.to_str()?.to_owned()))
        .collect();
    names.sort();
    names
}

#[test]
fn tables_become_one_with_the_name_of_each_file() {
    let demo = copies(
        "csv",
        &[
            ("sales/jakarta.csv", "n,t\n1,x\n2,y\n"),
            ("sales/west/bandung [old].csv.gz", "n,t\n2.5,z\n"),
            ("sales/empty.csv", "n,t\n"),
            ("sales/same.csv", "n,t\n1,x\n2,y\n"),
            ("sales/.DS_Store", "not a table"),
        ],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(
        rows(only(&saved), "file, n, t, typeof(n)"),
        [
            "jakarta.csv|1.0|x|DOUBLE",
            "jakarta.csv|2.0|y|DOUBLE",
            "same.csv|1.0|x|DOUBLE",
            "same.csv|2.0|y|DOUBLE",
            "west/bandung [old].csv.gz|2.5|z|DOUBLE",
        ]
    );
}

#[test]
fn only_new_and_changed_files_run_again() {
    let demo = copies("txt", &[("sales/a.csv", "1\n"), ("sales/b.csv", "2\n")]);
    let first = demo.run(&duck()).expect("it runs");
    assert_eq!(read(&only(&first).join("a.txt")), "1\n");
    assert_eq!(ran(&demo), ["a.csv", "b.csv"]);

    demo.write("sales/b.csv", "3\n");
    demo.write("sales/sub/c.csv", "4\n");
    let second = demo.run(&duck()).expect("it runs");
    assert_eq!(ran(&demo), ["b.csv", "c.csv"]);
    assert_eq!(read(&only(&second).join("a.txt")), "1\n");
    assert_eq!(read(&only(&second).join("b.txt")), "3\n");
    assert_eq!(read(&only(&second).join("sub/c.txt")), "4\n");
    // The first result is still whole.
    assert_eq!(read(&only(&first).join("b.txt")), "2\n");

    std::fs::remove_file(demo.folder.path().join("sales/a.csv")).expect("delete");
    let third = demo.run(&duck()).expect("it runs");
    assert_eq!(ran(&demo), Vec::<String>::new());
    assert!(!only(&third).join("a.txt").exists());

    let drafts = demo.folder.path().join(".cakrawala/drafts");
    assert_eq!(std::fs::read_dir(drafts).expect("folder").count(), 0);
}

#[test]
fn one_bad_file_does_not_undo_the_others() {
    let demo = copies(
        "txt",
        &[
            ("sales/a.csv", "1\n"),
            ("sales/b.csv", "bad\n"),
            ("sales/c.csv", "3\n"),
        ],
    );
    let problem = demo.run(&duck()).expect_err("b fails").to_string();
    assert!(
        problem.contains("1 of 3 files failed; the results of the others are kept\n`b.csv`: "),
        "{problem}"
    );
    assert!(problem.ends_with("cannot use this"), "{problem}");
    assert_eq!(ran(&demo), ["a.csv", "b.csv", "c.csv"]);

    demo.write("sales/b.csv", "2\n");
    demo.run(&duck()).expect("it runs");
    assert_eq!(ran(&demo), ["b.csv"]);
}

#[test]
fn values_become_a_table() {
    let demo = copies("value", &[("sales/a.txt", "29\n"), ("sales/b.txt", "31\n")]);
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(
        rows(only(&saved), "file, value + 1"),
        ["a.txt|30", "b.txt|32"]
    );
}

#[test]
fn files_that_would_get_the_same_name_are_refused() {
    let demo = copies("png", &[("sales/a.gif", "1"), ("sales/a.jpg", "2")]);
    let problem = demo.run(&duck()).expect_err("two a.png").to_string();
    assert!(
        problem.ends_with("`a.gif` and `a.jpg` would both give `a.png`: rename one of them"),
        "{problem}"
    );
    let empty = copies("png", &[("sales/.keep", "")]);
    let problem = empty.run(&duck()).expect_err("nothing to do").to_string();
    assert!(
        problem.ends_with("the folder `sales` has no files"),
        "{problem}"
    );
}

/// Two steps after each other, both once per file: a change stays with its file.
#[test]
fn a_change_travels_only_along_its_own_file() {
    let step = copy();
    let demo = Demo::new(
        &format!(
            "[nodes.sales]\ndata = \"sales/\"\n\
             [nodes.x]\n{FREE}run = [{0}, \"{{sales}}\", \"{{output}}\"]\ninputs = [\"sales\"]\nfor_each = \"sales\"\ngives = \"txt\"\n\
             [nodes.y]\n{FREE}run = [{0}, \"{{x}}\", \"{{output}}\"]\ninputs = [\"x\"]\nfor_each = \"x\"\ngives = \"md\"\n",
            step.run
        ),
        &[("sales/a.csv", "1\n"), ("sales/b.csv", "2\n"), step.file],
    );
    demo.run(&duck()).expect("it runs");
    ran(&demo);
    demo.write("sales/b.csv", "3\n");
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(ran(&demo), ["b.csv", "b.txt"]);
    assert_eq!(read(&only(&saved).join("b.md")), "3\n");
}

/// The step before runs again, but says the same as before.
#[test]
fn an_unchanged_answer_does_not_make_the_rest_run_again() {
    let first_line = script(
        "head -n 1 \"$1\"\n",
        "param($from)\nGet-Content $from -TotalCount 1\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.t]\ndata = \"t.txt\"\n\
             [nodes.first]\n{FREE}run = [{0}, \"{{t}}\"]\ninputs = [\"t\"]\ngives = \"value\"\n\
             [nodes.next]\n{FREE}run = [{0}, \"{{first}}\"]\ninputs = [\"first\"]\ngives = \"txt\"\n",
            first_line.run
        ),
        &[("t.txt", "t.txt\nx\n"), first_line.file],
    );
    demo.run(&duck()).expect("it runs");
    let before = keys(&demo, "next").expect("a key");

    demo.write("t.txt", "t.txt\ny\n");
    assert!(keys(&demo, "next").is_err(), "`first` has to run first");
    demo.run(&duck()).expect("it runs");
    assert_eq!(keys(&demo, "next"), Ok(before));
}

/// Waits until two of them are running, which only works side by side.
#[test]
fn files_run_at_the_same_time_and_stop_together() {
    if std::thread::available_parallelism().map_or(1, usize::from) < 4 {
        return; // One at a time on a computer this small.
    }
    let step = script(
        "touch \"$(basename \"$1\").here\"\nwhile [ \"$(ls ./*.here | wc -l)\" -lt 2 ]; do sleep 0.05; done\n\
         [ \"$2\" = go ] || sleep 60\necho ok\n",
        "param($from, $what)\n'' | Set-Content \"$(Split-Path -Leaf $from).here\"\n\
         while (@(Get-ChildItem *.here).Count -lt 2) { Start-Sleep -Milliseconds 50 }\n\
         if ($what -ne 'go') { Start-Sleep 60 }\n'ok'\n",
    );
    let demo = |what: &str| {
        Demo::new(
            &format!(
                "[nodes.s]\ndata = \"s/\"\n\
                 [nodes.x]\n{FREE}run = [{}, \"{{s}}\", \"{what}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\ngives = \"txt\"\n",
                step.run
            ),
            &[("s/a", "1"), ("s/b", "2"), step.file],
        )
    };
    demo("go").run(&duck()).expect("both run");

    let waiting = demo("wait");
    let stop = Arc::new(AtomicBool::new(false));
    let later = Arc::clone(&stop);
    let folder = waiting.folder.path().to_owned();
    std::thread::spawn(move || {
        let both = || folder.join("a.here").exists() && folder.join("b.here").exists();
        let deadline = Instant::now() + Duration::from_secs(30);
        while !both() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        later.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let problem = try_node(&waiting, "x", &stop).expect_err("stopped");
    assert!(problem.to_string().ends_with("stopped"), "{problem}");
    assert!(started.elapsed() < Duration::from_secs(40));
    assert_eq!(results(&waiting), 0);
}

#[test]
fn a_file_put_next_to_a_saved_input_is_noticed() {
    let step = script(
        "case \"$1\" in make) echo 1 > \"$2/a.txt\";; *) echo index > \"$2.idx\"; echo ok;; esac\n",
        "param($what, $path)\n\
         if ($what -eq 'make') { '1' | Set-Content \"$path/a.txt\" } else { 'index' | Set-Content \"$path.idx\"; 'ok' }\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.made]\n{FREE}run = [{0}, \"make\", \"{{output}}\"]\ngives = \"folder\"\n\
             [nodes.x]\n{FREE}run = [{0}, \"use\", \"{{made}}\"]\ninputs = [\"made\"]\nfor_each = \"made\"\ngives = \"txt\"\n",
            step.run
        ),
        &[step.file],
    );
    let problem = demo.run(&duck()).expect_err("it changed its input");
    assert!(
        problem.to_string().contains("changed its input `made`"),
        "{problem}"
    );
    assert!(keys(&demo, "x").is_err(), "`made` has to run again");
}

/// Other inputs are the same for every file.
#[test]
fn every_run_gets_the_other_inputs_too() {
    let step = script(
        "echo \"$(cat \"$1\") $(tail -n 1 \"$2\") $3\"\n",
        "param($from, $rates, $unit)\n\"$(Get-Content $from) $(Get-Content $rates -Tail 1) $unit\"\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n[nodes.rates]\ncode = \"rates.sql\"\n\
             [nodes.x]\nrun = [{}, \"{{s}}\", \"{{rates}}\", \"{{unit}}\"]\ninputs = [\"s\", \"rates\"]\nfor_each = \"s\"\n\
             settings = {{ unit = \"kg\" }}\ngives = \"txt\"\n",
            step.run
        ),
        &[
            ("s/a", "1"),
            ("s/b", "2"),
            ("rates.sql", "SELECT 7 AS rate"),
            step.file,
        ],
    );
    let all = run_all(demo.folder.path(), &demo.store, &duck()).expect("it runs");
    assert_eq!(read(&only(&all["x"]).join("a.txt")), "1 7 kg\n");
    assert_eq!(read(&only(&all["x"]).join("b.txt")), "2 7 kg\n");
}

/// A folder and a file, or two folders, cannot share one place.
#[test]
fn a_result_cannot_be_inside_another_one() {
    let demo = copies("folder", &[("sales/a.zip", "1"), ("sales/a/f.zip", "2")]);
    let problem = demo.run(&duck()).expect_err("a and a/f").to_string();
    assert!(
        problem.ends_with(
            "`a/f.zip` would give `a/f`, inside the result `a` of `a.zip`: rename one of them"
        ),
        "{problem}"
    );
    assert_eq!(ran(&demo), Vec::<String>::new());
}

#[test]
fn folders_become_a_folder_of_folders() {
    let step = script(
        "cat \"$1\" > \"$2/copy.txt\"\n",
        "param($from, $to)\nCopy-Item -LiteralPath $from \"$to/copy.txt\"\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n\
             [nodes.x]\nrun = [{}, \"{{s}}\", \"{{output}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\ngives = \"folder\"\n",
            step.run
        ),
        &[("s/a.zip", "1\n"), ("s/sub/b.zip", "2\n"), step.file],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(read(&only(&saved).join("a/copy.txt")), "1\n");
    assert_eq!(read(&only(&saved).join("sub/b/copy.txt")), "2\n");
}

#[test]
fn a_column_that_one_file_lacks_is_empty_there() {
    let demo = copies(
        "csv",
        &[("sales/a.csv", "n\n1\n"), ("sales/b.csv", "t,n\nx,2\n")],
    );
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(
        rows(only(&saved), "file, n, coalesce(t, 'empty')"),
        ["a.csv|1|empty", "b.csv|2|x"]
    );
}

#[test]
fn parquet_tables_become_one() {
    let demo = copies("parquet", &[("sales/.keep", "")]);
    let sales = demo.folder.path().join("sales").display().to_string();
    duckdb::Connection::open_in_memory()
        .expect("open")
        .execute_batch(&format!(
            "COPY (SELECT 1 AS n) TO '{sales}/a.parquet'; COPY (SELECT 2 AS n) TO '{sales}/b.parquet';"
        ))
        .expect("write");
    let saved = demo.run(&duck()).expect("it runs");
    assert_eq!(
        rows(only(&saved), "file, n"),
        ["a.parquet|1", "b.parquet|2"]
    );
}

#[test]
fn a_column_called_file_is_refused_in_plain_words() {
    let demo = copies("csv", &[("sales/a.csv", "file,n\nx,1\n")]);
    let problem = demo.run(&duck()).expect_err("two columns").to_string();
    assert!(
        problem.ends_with(
            "a table already has a column `file`, which Cakrawala adds itself: give it another name"
        ),
        "{problem}"
    );
}

/// DuckDB would read these as a pattern.
#[test]
fn a_project_folder_may_have_brackets_in_its_name() {
    let demo = copies("csv", &[("sales/a.csv", "n\n1\n")]);
    let outer = tempfile::tempdir().expect("folder");
    let folder = outer.path().join("data[1]");
    std::fs::rename(demo.folder.path(), &folder).expect("rename");
    let store = Store::new(&folder);
    let saved = run_project(&folder, &store, &duck()).expect("it runs");
    assert_eq!(rows(only(&saved), "file, n"), ["a.csv|1"]);
}

/// All runs read the same file, so one of them could mislead the others.
#[test]
fn a_run_that_changes_a_shared_table_is_not_saved() {
    let step = script(
        "echo 9 >> \"$2\"\ncat \"$2\" > \"$3\"\n",
        "param($from, $rates, $to)\nAdd-Content $rates 9\nCopy-Item $rates $to\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n[nodes.rates]\ncode = \"rates.sql\"\n\
             [nodes.x]\n{FREE}run = [{}, \"{{s}}\", \"{{rates}}\", \"{{output}}\"]\ninputs = [\"s\", \"rates\"]\nfor_each = \"s\"\ngives = \"txt\"\n",
            step.run
        ),
        &[("s/a", "1"), ("rates.sql", "SELECT 7 AS rate"), step.file],
    );
    let problem = demo
        .run(&duck())
        .expect_err("it changed `rates`")
        .to_string();
    assert!(
        problem.ends_with("`rates` changed during the run, so the result was not saved"),
        "{problem}"
    );
}

/// Even if the program also puts back the time of the file, and gives it one more name
/// somewhere else, also next to one that is its result.
#[cfg(unix)]
#[test]
fn a_file_that_was_swapped_and_put_back_is_noticed() {
    let both = "ln \"$1\" more\nrm \"$2\"\nln \"$1\" \"$2\"\n";
    for more in ["", "ln \"$1\" more\n", both] {
        let demo = Demo::new(
            &format!(
                "[nodes.s]\ndata = \"s/\"\n\
                 [nodes.x]\n{FREE}run = [\"sh\", \"swap.sh\", \"{{s}}\", \"{{output}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\ngives = \"txt\"\n"
            ),
            &[("s/a", "1")],
        );
        let swap = "cp -p \"$1\" kept\necho 9 > \"$1\"\ncat \"$1\" > \"$2\"\ncat kept > \"$1\"\ntouch -r kept \"$1\"\nrm kept\n";
        demo.write("swap.sh", &format!("{swap}{more}"));
        let problem = demo.run(&duck()).expect_err("it changed `a`").to_string();
        assert!(
            problem.contains("changed during the run, so the result was not saved"),
            "{more}: {problem}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_only_got_other_rights_is_explained() {
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n\
             [nodes.x]\n{FREE}run = [\"sh\", \"x.sh\", \"{{s}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\ngives = \"txt\"\n"
        ),
        &[("s/a", "1"), ("x.sh", "chmod 600 \"$1\"\ncat \"$1\"\n")],
    );
    let problem = demo.run(&duck()).expect_err("it looks changed").to_string();
    assert!(
        problem.contains("a step can write only to its own results. Its size and time are as"),
        "{problem}"
    );
}

/// Linking to the input is no change of it, and neither is what we do about the link.
/// All files run at the same time here, and one of them fails.
#[cfg(unix)]
#[test]
fn a_step_for_each_file_can_link_to_its_input() {
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n[nodes.other]\ndata = \"other\"\n\
             [nodes.x]\n{FREE}run = [\"sh\", \"link.sh\", \"{{s}}\", \"{{other}}\", \"{{output}}\"]\n\
             inputs = [\"s\", \"other\"]\nfor_each = \"s\"\ngives = \"folder\"\n"
        ),
        &[("other", "shared")],
    );
    let good = "ln \"$1\" \"$3/one\"\nln \"$2\" \"$3/two\"\nsleep 0.2\n";
    for file in 0..20 {
        demo.write(&format!("s/{file}"), &format!("{file}"));
    }
    demo.write("link.sh", &format!("{good}! grep -qx 7 \"$1\"\n"));
    let problem = demo.run(&duck()).expect_err("one fails").to_string();
    assert!(problem.contains("1 of 20 files failed"), "{problem}");
    assert!(!problem.contains("changed"), "{problem}");

    demo.write("link.sh", good);
    let saved = demo.run(&duck()).expect("done");
    let result = common::only(&saved);
    assert_eq!(common::read(&result.join("7/one")), "7");
    assert_eq!(common::read(&result.join("7/two")), "shared");
    // The files of the user have nothing to do with ours.
    demo.write("s/7", "new");
    assert_eq!(common::read(&result.join("7/one")), "7");
}

/// Otherwise the next run would work on what this one left behind.
#[test]
fn a_run_that_writes_next_to_its_file_is_noticed() {
    let step = script(
        "cat \"$1\" > \"$1.idx\"\necho ok\n",
        "param($from)\nCopy-Item $from \"$from.idx\"\n'ok'\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n\
             [nodes.x]\n{FREE}run = [{}, \"{{s}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\ngives = \"txt\"\n",
            step.run
        ),
        &[("s/a.csv", "1\n"), step.file],
    );
    let problem = demo.run(&duck()).expect_err("a new file").to_string();
    assert!(
        problem.contains("`a.csv.idx` in `s` is new or changed since the run started"),
        "{problem}"
    );
}

/// DuckDB writes other bytes each time, also for the same rows.
#[test]
fn an_unchanged_table_does_not_make_the_rest_run_again() {
    let head = script(
        "head -n 2 \"$1\"\n",
        "param($from)\nGet-Content $from -TotalCount 2\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.s]\ndata = \"s/\"\n\
             [nodes.x]\nrun = [{}, \"{{s}}\"]\ninputs = [\"s\"]\nfor_each = \"s\"\ngives = \"csv\"\n\
             [nodes.q]\ncode = \"q.sql\"\ninputs = [\"x\"]\n",
            head.run
        ),
        &[
            ("s/a.csv", "n\n1\n2\n"),
            ("q.sql", "SELECT sum(n) AS n FROM x"),
            head.file,
        ],
    );
    demo.run(&duck()).expect("it runs");
    let before = keys(&demo, "q").expect("a key");
    demo.write("s/a.csv", "n\n1\n3\n");
    demo.run(&duck()).expect("it runs");
    assert_eq!(keys(&demo, "q"), Ok(before.clone()));
    demo.write("s/a.csv", "n\n4\n3\n");
    demo.run(&duck()).expect("it runs");
    assert_ne!(keys(&demo, "q"), Ok(before));
}

/// The step must say so at once, and not only when nothing else goes wrong.
#[test]
fn leftovers_are_reported_together_with_failed_files() {
    let step = script(
        "cat \"$1\" > \"$1.idx\"\n! grep bad \"$1\"\n",
        "param($from)\nCopy-Item $from \"$from.idx\"\nif ((Get-Content $from) -match 'bad') { exit 1 }\n",
    );
    let demo = Demo::new(
        &once_per_file(&step, "\"{s}\"", "gives = \"txt\""),
        &[("s/a.csv", "1\n"), ("s/b.csv", "bad\n"), step.file],
    );
    let problem = demo.run(&duck()).expect_err("b fails").to_string();
    assert!(problem.contains("1 of 2 files failed"), "{problem}");
    assert!(problem.contains("`a.csv.idx` in `s` is new"), "{problem}");
}

#[test]
fn a_run_that_writes_a_file_the_step_names_is_noticed() {
    let step = script(
        "echo x > \"${2#log=}\"\necho ok\n",
        "param($from, $log)\n'x' | Set-Content $log.Substring(4)\n'ok'\n",
    );
    let demo = Demo::new(
        &once_per_file(&step, "\"{s}\", \"log=tool.log\"", "gives = \"txt\""),
        &[("s/a.csv", "1\n"), step.file],
    );
    let problem = demo.run(&duck()).expect_err("a new file").to_string();
    assert!(
        problem.contains("`tool.log` changed during the run"),
        "{problem}"
    );
}

/// Systems and editors write these at any moment, and no run ever gets them.
#[test]
fn hidden_files_that_appear_during_the_run_do_not_matter() {
    let step = script(
        "echo x > s/.DS_Store\necho ok\n",
        "param($from)\n'x' | Set-Content s/.DS_Store\n'ok'\n",
    );
    let demo = Demo::new(
        &once_per_file(&step, "\"{s}\"", "gives = \"txt\""),
        &[("s/a.csv", "1\n"), step.file],
    );
    demo.run(&duck()).expect("it runs");
}

#[test]
fn nothing_is_promised_for_a_step_that_always_runs() {
    let step = script("exit 1\n", "exit 1\n");
    let demo = Demo::new(
        &once_per_file(&step, "\"{s}\"", "gives = \"txt\"\nreuse = false"),
        &[("s/a.csv", "1\n"), step.file],
    );
    let problem = demo.run(&duck()).expect_err("it fails").to_string();
    assert!(problem.contains("1 of 1 files failed\n"), "{problem}");
}

fn once_per_file(step: &Script, arguments: &str, rest: &str) -> String {
    format!(
        "[nodes.s]\ndata = \"s/\"\n\
         [nodes.x]\n{FREE}run = [{}, {arguments}]\ninputs = [\"s\"]\nfor_each = \"s\"\n{rest}\n",
        step.run
    )
}

/// `007` is a code and not the number 7.
#[test]
fn values_become_numbers_only_if_nothing_is_lost() {
    let column = |one: &str, two: &str| {
        let demo = copies("value", &[("sales/a", one), ("sales/b, \"c\"", two)]);
        let saved = demo.run(&duck()).expect("it runs");
        rows(only(&saved), "file, typeof(value), value")
    };
    if cfg!(windows) {
        return; // No quotes in file names there. The rest is the same.
    }
    for (one, two, kind) in [
        ("29", "-31", "BIGINT"),
        ("29.0", "2.5", "DOUBLE"),
        ("007", "8", "VARCHAR"),
        ("1.10", "1.9", "VARCHAR"),
        ("a, \"b\";c", "2026-01-02", "VARCHAR"),
        ("12345678901234567890", "1", "VARCHAR"),
    ] {
        assert_eq!(
            column(one, two),
            [format!("a|{kind}|{one}"), format!("b, \"c\"|{kind}|{two}")]
        );
    }
}

/// Each run leaves a mark while it works, and says how many marks it saw.
#[test]
fn at_once_says_how_many_files_it_works_on() {
    let step = script(
        "mark=marks/$(basename \"$1\"); touch $mark\n\
         for i in $(seq $2); do\n\
           seen=$(ls marks | wc -l)\n\
           if [ $seen -ge 3 ]; then echo $seen; exit; fi\n\
           sleep 0.05\n\
         done\n\
         rm $mark; echo $seen\n",
        "$mark = Join-Path marks (Split-Path -Leaf $args[0])\n\
         New-Item $mark | Out-Null\n\
         foreach ($i in 1..[int]$args[1]) {\n\
           $seen = @(Get-ChildItem marks).Count\n\
           if ($seen -ge 3) { $seen; exit }\n\
           Start-Sleep -Milliseconds 50\n\
         }\n\
         Remove-Item $mark; $seen\n",
    );
    for (at_once, tries, seen) in [(1, 5, "1"), (3, 600, "3")] {
        let nodes = format!(
            "[nodes.files]\ndata = \"files/\"\n\
             [nodes.x]\n{FREE}run = [{}, \"{{files}}\", \"{tries}\"]\ninputs = [\"files\"]\nfor_each = \"files\"\nat_once = {at_once}\ngives = \"value\"\n",
            step.run
        );
        let files = [
            step.file,
            ("files/a", "1"),
            ("files/b", "2"),
            ("files/c", "3"),
        ];
        let demo = Demo::new(&nodes, &files);
        std::fs::create_dir(demo.folder.path().join("marks")).expect("create");
        let saved = demo.run(&duck()).expect("it runs");
        assert_eq!(rows(only(&saved), "value"), [seen, seen, seen]);

        // It is not part of what the result depends on.
        let before = keys(&demo, "x");
        let more = nodes.replace("at_once = ", "at_once = 1");
        let start = "[project]\nname = \"demo\"\nformat = 1\n";
        demo.write("cakrawala.toml", &format!("{start}{more}"));
        assert_eq!(keys(&demo, "x"), before);
    }
}
