//! What is known about a step while it runs, and how that looks in a terminal.

#[cfg(unix)]
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};

use cakrawala_engine::flow::{self, Event, Plan};
use cakrawala_engine::ledger::Ledger;
use cakrawala_engine::limits::Limits;
use cakrawala_engine::programs::Checked;
use cakrawala_engine::progress::{Of, Progress};
use cakrawala_engine::project;
use cakrawala_engine::recipe::Data;
use cakrawala_engine::run::Context;

mod common;

use common::{Demo, KEEP_GOING, Script, approved, cakrawala, duck, guard, lines, script};

/// Reading this takes longer than nothing is shown, also when all of it is in memory. It takes no
/// room on the disk. The Macs of GitHub read only about 55 MB of it in a second.
#[cfg(unix)]
const LARGE: u64 = if cfg!(target_os = "macos") {
    2_000_000_000
} else {
    4_000_000_000
};

/// Runs the project and returns what was said about the step `x`.
fn heard(demo: &Demo) -> Vec<Progress> {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let engine = duck();
    let data = Data::look(&project, &demo.store, &engine, &approved(), &KEEP_GOING);
    let context = Context {
        project: &Checked::of_project(&project).expect("no branch"),
        data: &data,
        store: &demo.store,
        engine: &engine,
        stop: &KEEP_GOING,
        limits: Limits::default(),
        guard: &guard(),
    };
    let mut ledger = Ledger::open(&demo.store).expect("ledger");
    let mut all: Vec<Progress> = Vec::new();
    let plan = Plan::new(&project, &data, &[]);
    let report = flow::run(&context, &plan, &mut ledger, |event| {
        if let Event::Moved("x", progress) = event
            && all.last() != Some(progress)
        {
            all.push(progress.clone());
        }
    });
    assert!(
        matches!(report.ends["x"], flow::End::Done(_)),
        "{:?}",
        report.ends
    );
    all
}

/// Everything that was counted, as `done/total`.
fn counted(heard: &[Progress], of: Of) -> Vec<String> {
    let counts = heard.iter().filter_map(|progress| progress.count.as_ref());
    let mut counts: Vec<String> = counts
        .filter(|count| count.of == of)
        .map(|count| format!("{}/{}", count.done, count.total))
        .collect();
    counts.dedup();
    counts
}

fn step(script: &Script, arguments: &str, more: &str) -> Demo {
    let nodes = format!(
        "[nodes.x]\nrun = [{}{arguments}]\ngives = \"txt\"\n{more}",
        script.run
    );
    let demo = Demo::new(&nodes, &[]);
    demo.write(script.file.0, script.file.1);
    demo
}

#[test]
fn a_count_that_a_program_prints_is_its_progress() {
    let counting = script(
        "for i in 1 2 3 4 5 6; do echo \"$i/6\" >&2; sleep 0.4; done\n\
         echo 'round 1, error 0.5' >&2; sleep 0.7; echo result\n",
        "1..6 | ForEach-Object { [Console]::Error.WriteLine(\"$_/6\"); Start-Sleep -Milliseconds 400 }\n\
         [Console]::Error.WriteLine('round 1, error 0.5'); Start-Sleep -Milliseconds 700; 'result'\n",
    );
    let heard = heard(&step(&counting, "", ""));
    let counts = counted(&heard, Of::Things);
    assert!(counts.len() >= 3, "{heard:?}");
    assert!(counts.contains(&"4/6".to_owned()), "{counts:?}");
    // When the counting is over, nobody knows how long the rest takes.
    let last = heard.last().expect("something");
    assert_eq!(last.count, None);
    assert_eq!(last.printed.as_deref(), Some("round 1, error 0.5"));
}

/// Reads 100 bytes at a time from what `open` gives.
#[cfg(any(target_os = "linux", windows))]
fn slow_reader() -> Script {
    script(
        "if [ -n \"$1\" ]; then exec <\"$1\"; fi\n\
         for i in 1 2 3 4 5 6; do dd bs=100 count=1 status=none >/dev/null; sleep 0.4; done\n\
         sleep 0.7; echo result\n",
        "$in = [Console]::OpenStandardInput(); $piece = [byte[]]::new(100)\n\
         1..6 | ForEach-Object { $null = $in.Read($piece, 0, 100); Start-Sleep -Milliseconds 400 }\n\
         Start-Sleep -Milliseconds 700; 'result'\n",
    )
}

#[cfg(any(target_os = "linux", windows))]
#[test]
fn how_far_a_program_has_read_is_its_progress() {
    // Named in the command, only Linux shows it.
    let ways: &[&str] = match cfg!(windows) {
        true => &[""],
        false => &["", ", \"{letters}\""],
    };
    for arguments in ways {
        let more = "inputs = [\"letters\"]\n[nodes.letters]\ndata = \"letters.txt\"\n";
        let demo = step(&slow_reader(), arguments, more);
        demo.write("letters.txt", &"x".repeat(600));
        let heard = heard(&demo);
        let counts = counted(&heard, Of::Bytes);
        assert!(counts.len() >= 3, "{heard:?}");
        assert!(counts.contains(&"400/600".to_owned()), "{counts:?}");
        let last = heard.last().expect("something");
        assert_eq!((&last.count, last.read), (&None, Some(600)));
    }
}

fn one_per_file() -> Demo {
    let copy = script(
        "sleep 0.4; echo 1/2; cat \"$1\" > \"$2\"\n",
        "param($from, $to)\nStart-Sleep -Milliseconds 400; '1/2'\n[IO.File]::WriteAllBytes($to, [IO.File]::ReadAllBytes($from))\n",
    );
    let more = "inputs = [\"notes\"]\nfor_each = \"notes\"\nat_once = 1\n[nodes.notes]\ndata = \"notes/\"\n";
    let demo = step(&copy, ", \"{notes}\", \"{output}\"", more);
    for name in ["a", "b", "c", "d"] {
        demo.write(&format!("notes/{name}.txt"), name);
    }
    demo
}

#[test]
fn files_are_counted_and_not_what_is_printed_about_one() {
    let demo = one_per_file();
    let first = heard(&demo);
    assert_eq!(
        counted(&first, Of::Things),
        ["0/4", "1/4", "2/4", "3/4"],
        "{first:?}"
    );
    // Finding the files can take a while. Until then there is nothing to say.
    let mut found = first.iter().skip_while(|it| **it == Progress::default());
    assert!(found.all(|progress| progress.files == Some(4)), "{first:?}");
    // Even if it ends before anyone looked.
    demo.write("notes/a.txt", "changed");
    let again = heard(&demo);
    let last = again.last().expect("something");
    assert_eq!((&last.count, last.files), (&None, Some(4)));
}

#[test]
fn without_a_terminal_a_step_gets_one_line_with_its_files() {
    let demo = one_per_file();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert_eq!(lines(&ended.errors)["x"], "done TIME 4 files");
    assert!(!ended.errors.contains('\u{1b}'), "{}", ended.errors);
    assert_eq!(ended.errors.lines().count(), 5, "{}", ended.errors);
}

#[test]
fn a_python_step_shows_at_once_what_it_prints() {
    let code = "import time\n\ndef run():\n    for i in range(1, 7):\n        print(f\"{i}/6\")\n        time.sleep(0.4)\n    return \"done\"\n";
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\ngives = \"value\"\n",
        &[("x.py", code)],
    );
    demo.write("pyproject.toml", include_str!("python/pyproject.toml"));
    demo.write("uv.lock", include_str!("python/uv.lock"));
    let heard = heard(&demo);
    let counts = counted(&heard, Of::Things);
    assert!(counts.contains(&"4/6".to_owned()), "{heard:?}");
}

#[test]
fn reading_the_data_says_how_far_it_is_and_can_be_stopped() {
    let demo = Demo::new("[nodes.big]\ndata = \"big.csv\"\n", &[]);
    let file = std::fs::File::create(demo.folder.path().join("big.csv")).expect("create");
    // Takes no room on the disk.
    file.set_len(2_000_000_000).expect("grow");
    drop(file);
    let project = project::load(demo.folder.path()).expect("a valid project");
    let stop = AtomicBool::new(false);
    let mut told = Vec::new();
    let clock = std::time::Instant::now();
    Data::look_and_tell(
        &project,
        &demo.store,
        &duck(),
        &approved(),
        &stop,
        &mut |location, count| {
            told.push((location.to_owned(), count.clone()));
            if told.len() == 2 {
                stop.store(true, Ordering::Relaxed);
            }
        },
    );
    assert_eq!(told.len(), 2, "{told:?}, {:?}", clock.elapsed());
    let (location, count) = &told[1];
    assert_eq!((&location[..], count.total), ("big.csv", 2e9));
    assert!(count.done > told[0].1.done && count.done < 2e9, "{count:?}");
}

/// Runs the project in a terminal and returns everything that arrived there.
#[cfg(unix)]
fn terminal(demo: &Demo) -> String {
    terminal_for(demo, "run")
}

#[cfg(unix)]
fn terminal_for(demo: &Demo, word: &str) -> String {
    use std::io::Read;
    let size = nix::pty::Winsize {
        ws_row: 24,
        ws_col: 90,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let pair = nix::pty::openpty(Some(&size), None).expect("a terminal");
    let mut child = common::command(demo, &[word], true)
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR")
        .stdin(std::process::Stdio::null())
        .stderr(pair.slave)
        .spawn()
        .expect("start");
    let mut screen = std::fs::File::from(pair.master);
    let mut all = Vec::new();
    let mut piece = [0; 4096];
    // Linux gives an error when the other side is gone.
    while let Ok(length @ 1..) = screen.read(&mut piece) {
        all.extend(&piece[..length]);
    }
    assert!(child.wait().expect("wait").success());
    String::from_utf8(all).expect("text")
}

#[cfg(unix)]
#[test]
fn a_terminal_gets_dots_a_bar_and_the_last_line() {
    let step = Demo::new(
        "[nodes.x]\nrun = [\"bash\", \"x.sh\"]\ngives = \"txt\"\n",
        &[(
            "x.sh",
            "printf 'very\\tbusy\\033]0;title\\007\\033[2J\\n' >&2; sleep 0.8\n\
             for i in 1 2 3 4 5 6; do printf '\\r%s/6' $i >&2; sleep 0.4; done; echo result\n",
        )],
    );
    let screen = terminal(&step);
    let plain = console::strip_ansi_codes(&screen);
    // The dots turn. A busy computer can miss any of them, except the first one.
    let before = plain
        .split(" x  running")
        .filter_map(|text| text.chars().last());
    let dots: BTreeSet<char> = before.filter(|dot| "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏".contains(*dot)).collect();
    assert!(dots.contains(&'⠋') && dots.len() > 2, "{dots:?}: {plain}");
    assert!(plain.contains("  4 of 6 "), "{plain}");
    assert!(plain.contains(" per second, "), "{plain}");
    assert!(plain.contains("very busy\\u{1b}]0;title\\u{7}"), "{plain}");
    // Nothing that the program prints can change the terminal.
    assert!(!screen.contains("\u{1b}]") && !screen.contains("\u{1b}[2J"));
    // Lines are cut off by the terminal only while they are drawn.
    let count = |code| screen.matches(code).count();
    assert!(count("\u{1b}[?7l") > 5 && count("\u{1b}[?7l") == count("\u{1b}[?7h"));
    let end = plain.trim_end().lines().rev().take(3).collect::<Vec<_>>();
    assert!(end[2].contains("  x  done "), "{end:?}");
}

#[cfg(unix)]
#[test]
fn a_terminal_shows_how_far_reading_the_data_is() {
    let demo = Demo::new(
        "[nodes.big]\ndata = \"data/big.csv\"\n[nodes.x]\nrun = [\"echo\", \"hi\"]\ngives = \"txt\"\n",
        &[("data/small", "")],
    );
    let file = std::fs::File::create(demo.folder.path().join("data/big.csv")).expect("create");
    file.set_len(LARGE).expect("grow");
    drop(file);
    let screen = terminal(&demo);
    let plain = console::strip_ansi_codes(&screen);
    assert!(plain.contains(" reading big.csv  "), "{plain}");
    let all = format!(" of {} GB ", LARGE / 1_000_000_000);
    assert!(plain.contains(&all), "{plain}");
    // The line is gone, and the title is there again.
    assert!(screen.contains("\r\u{1b}[K\u{1b}[2Ademo"), "{plain}");
}

#[cfg(unix)]
#[test]
fn other_commands_show_how_far_reading_is_too() {
    let demo = Demo::new(
        "[nodes.big]\ndata = \"big.csv\"\n[nodes.x]\nrun = [\"echo\", \"hi\"]\ngives = \"txt\"\n",
        &[("big.csv", "a\n1\n")],
    );
    // Without an earlier run, `preflight` has no reason to read the data.
    assert_eq!(cakrawala(&demo, &["run"], "", true).code, Some(0));
    let file = std::fs::File::options()
        .write(true)
        .open(demo.folder.path().join("big.csv"))
        .expect("open");
    for (extra, word) in ["status", "preflight", "clear"].into_iter().enumerate() {
        // Another size, or it is known already.
        file.set_len(LARGE + extra as u64).expect("grow");
        let screen = terminal_for(&demo, word);
        let shown = console::strip_ansi_codes(&screen);
        assert!(shown.contains(" reading big.csv  "), "{word}: {shown}");
        assert!(screen.starts_with("\u{1b}[?7l\r"), "{word}: {screen:?}");
        // Nothing of it is left.
        assert!(screen.ends_with("\r\u{1b}[K"), "{word}: {screen:?}");
    }
}

#[cfg(unix)]
#[test]
fn names_with_several_lines_stay_in_one() {
    let demo = Demo::new(
        "[nodes.big]\ndata = \"a\\nb.csv\"\n[nodes.x]\nrun = [\"echo\", \"hi\"]\ngives = \"txt\"\n",
        &[],
    );
    let path = demo.folder.path().join("cakrawala.toml");
    let text = std::fs::read_to_string(&path).expect("read");
    std::fs::write(&path, text.replace("\"demo\"", "\"de\\nmo\"")).expect("write");
    let file = std::fs::File::create(demo.folder.path().join("a\nb.csv")).expect("create");
    file.set_len(LARGE).expect("grow");
    drop(file);
    let screen = terminal(&demo);
    let plain = console::strip_ansi_codes(&screen);
    assert!(plain.contains(r"reading a\u{a}b.csv"), "{plain}");
    assert!(plain.starts_with(r"de\u{a}mo"), "{plain}");
}
