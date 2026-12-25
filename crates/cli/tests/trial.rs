//! `cakrawala try`: runs on a piece of the data, of which nothing is kept.

mod common;

use std::fmt::Write;
use std::fs;

use common::{Demo, Ended, cakrawala, read, results, script};

/// So many rows under the name `id`.
fn table(rows: usize) -> String {
    let mut text = "id\n".to_owned();
    for row in 0..rows {
        writeln!(text, "{row}").expect("text");
    }
    text
}

/// `big` and `small` go into `copy`, which notes how many lines it gets of each.
fn demo() -> Demo {
    let copy = script(
        "wc -l < \"$1\" >> \"$BIG\"; wc -l < \"$2\" >> \"$SMALL\"; head -3 \"$1\" > \"$3\"\n",
        "(Get-Content $args[0]).Count >> $env:BIG; (Get-Content $args[1]).Count >> $env:SMALL\n\
         Get-Content $args[0] -TotalCount 3 | Set-Content $args[2]\n",
    );
    let demo = Demo::new(
        &format!(
            "[nodes.big]\ndata = \"big.csv\"\n\
             [nodes.small]\ndata = \"small.csv\"\n\
             [nodes.even]\ncode = \"even.sql\"\ninputs = [\"big\"]\nsave = true\n\
             [nodes.copy]\nrun = [{}, \"{{even}}\", \"{{small}}\", \"{{output}}\"]\n\
             inputs = [\"even\", \"small\"]\ngives = \"csv\"\nallow = [\"everything\"]\n\
             [nodes.next]\nrun = [\"sort\", \"{{copy}}\"]\ninputs = [\"copy\"]\ngives = \"csv\"\n",
            copy.run
        ),
        &[
            copy.file,
            ("big.csv", &table(11_000)),
            ("small.csv", &table(1_200)),
            ("even.sql", "SELECT id FROM big WHERE id % 2 = 0"),
        ],
    );
    let mark = |name: &str| demo.folder.path().join(name).display().to_string();
    // The program has no variables of ours, so the paths go into it.
    let file = demo.folder.path().join(copy.file.0);
    let text = read(&file);
    let text = text
        .replace("$BIG", &mark("big"))
        .replace("$SMALL", &mark("small"));
    let text = text
        .replace("$env:BIG", &format!("'{}'", mark("big")))
        .replace("$env:SMALL", &format!("'{}'", mark("small")));
    fs::write(file, text).expect("write");
    demo
}

fn attempt(demo: &Demo, step: &str) -> Ended {
    cakrawala(demo, &["try", step], "", true)
}

/// The number of lines that the step got each time.
fn lines(demo: &Demo, name: &str) -> Vec<usize> {
    let text = read(&demo.folder.path().join(name));
    let number = |line: &str| line.trim().parse().expect("a number");
    text.lines().map(number).collect()
}

#[test]
fn it_runs_on_more_and_more_rows_of_the_largest_table_and_keeps_nothing() {
    let demo = demo();
    let ended = attempt(&demo, "copy");
    let message = "copy needs even, which has no result yet. This runs only what that needs: \
                   cakrawala run --out even\n";
    assert_eq!((ended.code, &ended.errors[..]), (Some(1), message));

    let ended = cakrawala(&demo, &["run", "--out", "even"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let before = (
        results(&demo),
        cakrawala(&demo, &["status"], "", true).output,
    );
    let ended = attempt(&demo, "copy");
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    // With the line of names.
    assert_eq!(lines(&demo, "big"), [1_001, 4_001, 5_501]);
    assert_eq!(lines(&demo, "small"), [1_201; 3]);
    let screen = common::without_times(&ended.output);
    assert!(
        screen.starts_with(
            "demo: copy on a piece of even. No result is kept.\n\n    \
             1,000 rows   TIME\n    4,000 rows   TIME\n    5,500 rows   TIME\n\n  \
             All 5,500 rows: light "
        ),
        "{screen}"
    );
    assert!(screen.contains("learned from this try"), "{screen}");
    let after = (
        results(&demo),
        cakrawala(&demo, &["status"], "", true).output,
    );
    assert_eq!(after, before);
    let drafts = fs::read_dir(demo.folder.path().join(".cakrawala/drafts"));
    assert_eq!(drafts.expect("folder").count(), 0);
}

#[test]
fn it_says_why_a_step_cannot_be_tried() {
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n[nodes.none]\ndata = \"none.csv\"\n\
         [nodes.photo]\ndata = \"photo.png\"\n[nodes.photos]\ndata = \"photos/\"\n\
         [nodes.query]\ncode = \"query.sql\"\ninputs = [\"t\"]\n\
         [nodes.shrink]\nrun = [\"sort\", \"{photo}\"]\ninputs = [\"photo\"]\ngives = \"png\"\n\
         [nodes.shrinks]\nrun = [\"sort\", \"{photos}\"]\ninputs = [\"photos\"]\n\
         for_each = \"photos\"\ngives = \"png\"\n\
         [nodes.alone]\nrun = [\"sort\", \"--version\"]\ngives = \"txt\"\n\
         [nodes.empty]\nrun = [\"sort\", \"{none}\"]\ninputs = [\"none\"]\ngives = \"csv\"\n\
         [nodes.wrong]\nrun = [\"sort\", \"--what\", \"{t}\"]\ninputs = [\"t\"]\ngives = \"csv\"\n",
        &[
            ("t.csv", "id\n1\n2\n"),
            ("none.csv", "id\n"),
            ("photo.png", "x"),
            ("photos/a.png", "x"),
            ("query.sql", "FROM t"),
        ],
    );
    let later = "The first run will show how heavy it is.\n";
    for (step, expected) in [
        ("nobody", "there is no node `nobody`\n".to_owned()),
        (
            "query",
            "query is not a program, so nothing has to run to know how heavy it is: \
             cakrawala preflight --all\n"
                .to_owned(),
        ),
        (
            "shrink",
            format!(
                "shrink cannot be tried on a piece: photo is a png file, and only tables can be cut.\n{later}"
            ),
        ),
        (
            "shrinks",
            "shrinks runs once for each file of photos, and what is done is kept. So try it with \
             a short time: cakrawala run --limit time=1min\n"
                .to_owned(),
        ),
        (
            "alone",
            format!("alone cannot be tried on a piece: it has no input.\n{later}"),
        ),
        (
            "empty",
            "empty cannot be tried on a piece: none has no rows\n".to_owned(),
        ),
    ] {
        let ended = attempt(&demo, step);
        assert_eq!((ended.code, ended.errors), (Some(1), expected), "{step}");
        assert_eq!(ended.output, "", "{step}");
    }
    if cfg!(unix) {
        let ended = attempt(&demo, "wrong");
        assert_eq!(ended.code, Some(1));
        assert!(
            ended.errors.contains("`wrong`: on 2 rows: "),
            "{}",
            ended.errors
        );
        assert!(ended.errors.contains("--what"), "{}", ended.errors);
    }
}

/// Nothing runs that the user did not allow, also not for a moment.
#[test]
fn it_asks_like_a_run() {
    let demo = demo();
    let ended = cakrawala(&demo, &["try", "copy"], "", false);
    assert_eq!(ended.code, Some(1));
    assert!(
        ended.errors.contains("cakrawala approve"),
        "{}",
        ended.errors
    );
    assert!(!demo.folder.path().join("big").exists());
}

#[cfg(unix)]
#[test]
fn it_finds_that_a_step_compares_every_row_with_every_other() {
    // Twice, so that 16,000 rows take long enough to be the last ones that it tries.
    let pairs = "my @a = <STDIN>; my $n = 0;\n\
                 for (1, 2) { for my $x (@a) { for my $y (@a) { $n++ if $x == $y } } }\nprint \"n\\n$n\\n\";\n";
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.pairs]\nrun = [\"perl\", \"pairs.pl\"]\nuses = [\"pairs.pl\"]\ninputs = [\"t\"]\n\
         gives = \"csv\"\n",
        &[("t.csv", &table(210_000)), ("pairs.pl", pairs)],
    );
    let ended = attempt(&demo, "pairs");
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let last = "All 210,000 rows: heavy [O(n²)]  learned from this try\n";
    assert!(ended.output.ends_with(last), "{}", ended.output);
}

/// That is what a limit is for, and what it stopped says something too.
#[cfg(unix)]
#[test]
fn a_limit_of_the_user_ends_a_run_and_not_the_try() {
    let cliff = "my @a = <STDIN>; if (@a > 2000) { while (1) { $x++ } }\n\
                 for my $n (1 .. 3000 * @a) { $y++ } print \"n\\n1\\n\";\n";
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.cliff]\nrun = [\"perl\", \"cliff.pl\"]\nuses = [\"cliff.pl\"]\ninputs = [\"t\"]\n\
         gives = \"csv\"\n",
        &[("t.csv", &table(5_000)), ("cliff.pl", cliff)],
    );
    demo.set("limits = { time = \"3 s\" }\n");
    let ended = attempt(&demo, "cliff");
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let shown = &ended.output;
    let stop =
        "    4,000 rows   stopped after 3.0 s: it went over your limit of 3 s.\n      250 rows";
    assert!(shown.contains(stop), "{shown}");
    assert!(shown.contains("All 5,000 rows: at least "), "{shown}");
    assert!(shown.contains("[growth unknown]"), "{shown}");
    let last = "\n  A run on all rows would probably go over that limit too.\n";
    assert!(shown.ends_with(last), "{shown}");
}

/// As in `cakrawala try copy | head -1`, with the terminal still there for errors.
#[cfg(target_os = "linux")]
#[test]
fn it_ends_when_nobody_reads_any_more() {
    use std::io::{BufRead, BufReader, Read};
    use std::time::{Duration, Instant};

    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.x]\nrun = [\"bash\", \"-c\", \"sleep 0.3; echo n\"]\ninputs = [\"t\"]\ngives = \"csv\"\n",
        &[("t.csv", &table(5_000))],
    );
    let pair = nix::pty::openpty(None, None).expect("a terminal");
    let mut child = common::command(&demo, &["try", "x"], true)
        .env("TERM", "xterm-256color")
        .stderr(pair.slave)
        .spawn()
        .expect("start");
    let mut output = BufReader::new(child.stdout.take().expect("output"));
    let mut first = String::new();
    output.read_line(&mut first).expect("a line");
    assert!(first.starts_with("demo: x on a piece of t."), "{first}");
    drop(output);
    let screen = std::thread::spawn(move || {
        let (mut screen, mut piece) = (Vec::new(), [0; 4096]);
        let mut terminal = fs::File::from(pair.master);
        while let Ok(length @ 1..) = terminal.read(&mut piece) {
            screen.extend(&piece[..length]);
        }
        String::from_utf8_lossy(&screen).into_owned()
    });
    let deadline = Instant::now() + Duration::from_secs(20);
    let ended = loop {
        match child.try_wait().expect("wait") {
            None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            ended => break ended,
        }
    };
    if ended.is_none() {
        child.kill().expect("kill");
        child.wait().expect("wait");
    }
    let screen = screen.join().expect("the screen");
    assert_eq!(ended.map(|ended| ended.code()), Some(Some(0)), "{screen}");
    assert!(!screen.contains("panicked"), "{screen}");
    common::assert_no_process(demo.folder.path());
}

/// A real run hands over the file as it is, so a piece has to look like it.
#[cfg(unix)]
#[test]
fn a_piece_of_a_csv_file_is_the_same_text() {
    // `seen` keeps what it got each time.
    let mut text = "\u{feff}zip;price;note\r\n".to_owned();
    for row in 0..5_000 {
        write!(text, "{row:05};1,50;\"two\r\nlines; \"\"{row}\"\"\"\r\n").expect("text");
    }
    let demo = Demo::new(
        "[nodes.t]\ndata = \"t.csv\"\n\
         [nodes.x]\nrun = [\"bash\", \"step.sh\", \"{t}\"]\ninputs = [\"t\"]\ngives = \"txt\"\n\
         allow = [\"everything\"]\n",
        &[("t.csv", &text)],
    );
    let seen = demo.folder.path().join("seen");
    fs::create_dir(&seen).expect("create");
    // On macOS, `wc` writes spaces before the number. As a sum, it has none.
    let step = format!(
        "cat \"$1\" > \"{0}/$(($(ls {0} | wc -l)))\"; echo ok\n",
        seen.display()
    );
    demo.write("step.sh", &step);
    let ended = attempt(&demo, "x");
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    // Each row is two lines, and the names are one.
    for (place, rows) in [1_000, 4_000, 5_000].into_iter().enumerate() {
        let lines = text.split_inclusive('\n').take(1 + 2 * rows);
        let got = fs::read_to_string(seen.join(place.to_string())).expect("read");
        assert!(got == lines.collect::<String>(), "{rows}: {got:.200}");
    }
}

/// Only the sandbox gives a step a cache of ours. What it keeps there from a piece of the
/// data would be wrong for all of it.
#[cfg(target_os = "linux")]
#[test]
fn what_a_step_keeps_for_later_is_not_from_a_piece() {
    let steps = "[nodes.t]\ndata = \"t.csv\"\n\
                 [nodes.count]\nrun = [\"bash\", \"count.sh\", \"{t}\"]\ninputs = [\"t\"]\n\
                 gives = \"txt\"\n[nodes.slow]\nrun = [\"bash\", \"slow.sh\", \"{t}\"]\n\
                 inputs = [\"t\"]\ngives = \"txt\"\n";
    let count = "cd \"$XDG_CACHE_HOME\"\nif test -e n; then echo again >&2; fi\n\
                 test -e n || wc -l < \"$1\" > n\ncat n\n";
    let slow = "echo x > \"$XDG_CACHE_HOME/n\"\necho started >&2\nsleep 71\n";
    let demo = Demo::new(
        steps,
        &[
            ("t.csv", &table(11_000)),
            ("count.sh", count),
            ("slow.sh", slow),
        ],
    );
    let ended = attempt(&demo, "count");
    assert_eq!(ended.code, Some(0), "{}", ended.errors);

    let mut child = common::command(&demo, &["try", "slow"], true)
        .spawn()
        .expect("start");
    let drafts = demo.folder.path().join(".cakrawala/drafts");
    let is_started = || {
        let found = fs::read_dir(&drafts).into_iter().flatten().flatten();
        let mut logs = found.filter_map(|draft| fs::read_to_string(draft.path().join("log")).ok());
        logs.any(|log| log.contains("started"))
    };
    while !is_started() {
        assert_eq!(child.try_wait().expect("wait"), None, "it did not wait");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let process = child.id().to_string();
    let sent = std::process::Command::new("kill")
        .args(["-INT", &process])
        .status();
    assert!(sent.expect("kill").success());
    assert_ne!(child.wait().expect("wait").code(), Some(0));

    // Neither here nor with the caches of the user.
    assert_eq!(fs::read_dir(&drafts).expect("folder").count(), 0);
    assert!(!demo.home.path().join("cache").exists());

    let ended = cakrawala(&demo, &["run", "--out", "count"], "", true);
    assert_eq!(ended.output.trim(), "11001", "{}", ended.errors);
}
