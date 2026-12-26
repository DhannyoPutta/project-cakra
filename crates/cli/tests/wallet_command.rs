//! `cakrawala wallet`: how the user opens a wallet for agents, sees what happened with it
//! and closes it.

mod common;

use std::fs;
use std::time::{Duration, SystemTime};

use cakrawala_engine::ledger::Outcome;
use cakrawala_engine::wallet::{Limits, Refused, Work};
use common::agent::{taxi, wallet};
use common::{Demo, cakrawala, command};

/// A project whose user has never opened a wallet.
fn without_wallet() -> Demo {
    let demo = taxi();
    fs::remove_dir_all(demo.home.path().join("wallets")).expect("delete");
    demo
}

fn is_missing(demo: &Demo) -> bool {
    matches!(wallet(demo).state(), Err(Refused::Missing))
}

const OPEN: [&str; 5] = ["wallet", "--data", "20GB", "--time", "30min"];

#[test]
fn nobody_at_the_terminal_opens_nothing() {
    let demo = without_wallet();
    let ended = cakrawala(&demo, &OPEN, "y\n", true);
    assert_eq!(ended.code, Some(1));
    assert_eq!(
        ended.errors,
        "A wallet has to be opened in a terminal, because only you can do that\n"
    );
    assert!(is_missing(&demo));
}

#[test]
fn it_needs_to_know_how_much() {
    let demo = without_wallet();
    for (arguments, expected) in [
        (&["--data", "20GB"][..], "`--data 20GB --time 30min`"),
        (&["--time", "30min"], "`--data 20GB --time 30min`"),
        (&["--data", "20"], "a number and a unit"),
        (&["--data", "0GB"], "more than 0"),
        (&["--time", "30"], "a whole number"),
        (&["--time", "0min"], "more than 0"),
    ] {
        let arguments = [&["wallet"], arguments].concat();
        let ended = cakrawala(&demo, &arguments, "", true);
        assert_ne!(ended.code, Some(0));
        assert!(ended.errors.contains(expected), "{}", ended.errors);
    }
}

const GB: u64 = 1_000_000_000;
const MB: u64 = 1_000_000;

/// A run of the branch `faster`, as the server for agents pays for it.
fn past(demo: &Demo, steps: &str, data: u64, seconds: u64, end: (Outcome, &str)) {
    let wallet = wallet(demo);
    let work = Work {
        branch: "faster",
        steps,
        on_sample: false,
    };
    let run = wallet.take(&work, data).expect("enough");
    let time = Duration::from_secs(seconds);
    wallet.take_time(&run, time).expect("enough");
    wallet.finish(&run, end.0, end.1, None).expect("noted");
}

/// The screen, with `14:05` for every time of the day.
fn shown(demo: &Demo) -> String {
    let ended = cakrawala(demo, &["wallet"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let mut text = ended.output;
    let bytes: Vec<u8> = text.bytes().collect();
    for place in (0..bytes.len()).rev() {
        let is = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
        let is_time = bytes[place] == b':' && place >= 2;
        if is_time && is(place - 2) && is(place - 1) && is(place + 1) && is(place + 2) {
            text.replace_range(place - 2..place + 3, "14:05");
        }
    }
    text
}

fn ends_in(demo: &Demo, data: u64, time: Duration, hours: u64) {
    let ends = SystemTime::now() + Duration::from_secs(hours * 3600);
    let limits = Limits { data, time, ends };
    wallet(demo).fill(&limits).expect("filled");
}

#[test]
fn it_shows_what_was_done_with_it() {
    let demo = without_wallet();
    ends_in(&demo, 20 * GB, Duration::from_secs(1800), 24);
    let empty = "demo  open until tomorrow at 14:05

  data  ────────────────────────  0 B of 20 GB
  time  ────────────────────────  0 of 30 minutes
";
    assert_eq!(shown(&demo), empty);

    let asked = Work {
        branch: "",
        steps: "looking and weighing",
        on_sample: false,
    };
    let asked = wallet(&demo).take(&asked, 0).expect("enough");
    let little = Duration::from_millis(250);
    wallet(&demo).take_time(&asked, little).expect("enough");
    let text = shown(&demo);
    assert!(text.contains("less than 0.1 of 30 minutes"), "{text}");
    past(&demo, "by_zone", 3100 * MB, 38, (Outcome::Done, ""));
    let work = Work {
        branch: "faster",
        steps: "by_zone",
        on_sample: false,
    };
    let refused = wallet(&demo).take(&work, 97 * GB);
    assert!(matches!(refused, Err(Refused::NoData { .. })));
    let over = "the time in the wallet was used up";
    past(&demo, "label", 160 * MB, 720, (Outcome::Stopped, over));
    past(
        &demo,
        "label",
        160 * MB,
        3,
        (Outcome::Failed, "failed: label"),
    );
    let both = (Outcome::Failed, "failed: label");
    past(&demo, "label, by_zone, best", 160 * MB, 65, both);
    let screen = "demo  open until tomorrow at 14:05

  data  ━━━━╸───────────────────  3.6 GB of 20 GB
  time  ━━━━━━━━━━━─────────────  14 of 30 minutes

  14:05  faster  by_zone           done      3.1 GB   38 s
  14:05  faster  by_zone           refused            it needs 97 GB
  14:05  faster  label             stopped   160 MB   12 min  the time in the wallet was used up
  14:05  faster  label             failed    160 MB   3 s
  14:05  faster  label and 2 more  failed    160 MB   1 min   label
";
    assert_eq!(shown(&demo), screen);

    // The questions of an agent are no run, and only cost time.
    let asked = Work {
        branch: "",
        steps: "looking and weighing",
        on_sample: false,
    };
    wallet(&demo).take(&asked, 0).expect("enough");
    assert_eq!(shown(&demo), screen);
    wallet(&demo).take(&work, 0).expect("enough");
    let last = shown(&demo);
    assert!(
        last.ends_with("by_zone           not ended   0 B\n"),
        "{last}"
    );
}

#[test]
fn without_an_open_wallet_it_says_how_to_open_one() {
    let demo = without_wallet();
    let how = "cakrawala wallet --data 20GB --time 30min\n";
    let expected = format!(
        "demo has no wallet, so an agent that is connected with `cakrawala mcp` gets nothing here\n\
         ! An agent that can use a terminal can go around this.\n\nOpen one: {how}"
    );
    assert_eq!(shown(&demo), expected);

    ends_in(&demo, 20 * GB, Duration::from_secs(3600), 24);
    past(&demo, "by_zone", GB, 1, (Outcome::Done, ""));
    wallet(&demo).close().expect("closed");
    let text = shown(&demo);
    assert!(text.starts_with("demo  closed\n\n  data  "), "{text}");
    assert!(text.contains("  less than 0.1 of 1 hour\n"), "{text}");
    assert!(text.contains("by_zone  done   1 GB   1 s\n"), "{text}");
    assert!(
        text.ends_with(&format!("\n\nOpen it again: {how}")),
        "{text}"
    );

    let ends = SystemTime::now() + Duration::from_millis(300);
    let time = Duration::from_secs(90);
    let limits = Limits {
        data: GB,
        time,
        ends,
    };
    wallet(&demo).fill(&limits).expect("filled");
    // The clock of a computer can go back by a second at any time.
    while SystemTime::now() < ends + Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let text = shown(&demo);
    let start = format!(
        "demo  ended {} at 14:05\n",
        if text.contains("yesterday") {
            "yesterday"
        } else {
            "today"
        }
    );
    assert!(text.starts_with(&start), "{text}");
    assert!(text.contains(" of 90 seconds\n"), "{text}");
}

/// The file of the only wallet.
fn file(demo: &Demo) -> std::path::PathBuf {
    let files = fs::read_dir(demo.home.path().join("wallets")).expect("folder");
    let mut files = files.flatten().map(|file| file.path());
    let file = files.find(|file| file.extension().is_some_and(|end| end == "db"));
    file.expect("a wallet")
}

#[test]
fn a_wallet_that_cannot_be_read_can_be_replaced_or_removed() {
    let demo = without_wallet();
    let is_unreadable = || {
        let ended = cakrawala(&demo, &["wallet"], "", true);
        assert_eq!(ended.code, Some(1));
        assert_eq!(
            ended.errors,
            "The wallet of demo is damaged or from an older Cakrawala, so nobody can use it here\n\
             \n\
             Open a new one: cakrawala wallet --data 20GB --time 30min\n\
             Or remove it:   cakrawala wallet --close\n"
        );
    };
    let older = "PRAGMA user_version = 2";
    // A run with an end that nobody knows. Only looking at the wallet reads that.
    let run = "INSERT INTO runs SELECT 1, 'x', number, 0, '', '', 0, 0, 0, 'odd', '' FROM wallets";
    for damage in [None, Some(older), Some(run)] {
        let break_it = || {
            ends_in(&demo, 20 * GB, Duration::from_secs(1800), 24);
            match damage {
                None => fs::write(file(&demo), "nonsense").expect("write"),
                Some(sql) => {
                    let db = rusqlite::Connection::open(file(&demo)).expect("open");
                    db.execute_batch(sql).expect(sql);
                }
            }
            is_unreadable();
        };
        break_it();
        let closed = cakrawala(&demo, &["wallet", "--close"], "", false);
        assert_eq!(
            closed.output, "The wallet is closed.\n",
            "{}",
            closed.errors
        );
        assert!(is_missing(&demo), "{damage:?}");
        assert!(shown(&demo).starts_with("demo has no wallet, "));

        break_it();
        ends_in(&demo, GB, Duration::from_secs(60), 24);
        assert!(shown(&demo).contains("0 B of 1 GB\n"), "{damage:?}");
        fs::remove_file(file(&demo)).expect("delete");
    }
}

#[test]
fn the_help_says_how_to_open_one_and_for_how_long() {
    let help = cakrawala(&without_wallet(), &["wallet", "--help"], "", false).output;
    // Windows shows the whole name of the file.
    let help = help.replace("cakrawala.exe", "cakrawala");
    let start = "Say how much an AI agent may run in a project, and see what it did with that\n\
                 \n\
                 Without options, it shows the wallet. To open one for 24 hours, give both:\n\
                 cakrawala wallet --data 20GB --time 30min\n\
                 \n\
                 Usage: cakrawala wallet [OPTIONS] [FOLDER]\n";
    assert!(help.starts_with(start), "{help}");
    let options = [
        "Arguments:",
        "Options:",
        "--data <SIZE>",
        "--close",
        "--help",
    ];
    assert!(options.iter().all(|part| help.contains(part)), "{help}");
}

/// Taking something away needs no terminal and no question.
#[test]
fn it_can_be_closed() {
    let demo = without_wallet();
    let close = || cakrawala(&demo, &["wallet", "--close"], "", false);
    let ended = close();
    assert_eq!(ended.code, Some(1));
    assert_eq!(ended.errors, "This project has no wallet\n");

    ends_in(&demo, GB, Duration::from_secs(60), 24);
    // Also when the project has a mistake.
    demo.write("cakrawala.toml", "[nodes\n");
    for _ in 0..2 {
        let ended = close();
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        assert_eq!(ended.output, "The wallet is closed.\n");
    }
    assert_eq!(wallet(&demo).may_start(), Err(Refused::Closed));
    let both = cakrawala(&demo, &["wallet", "--close", "--data", "1GB"], "", false);
    assert_eq!(both.code, Some(2));
}

#[test]
fn closing_says_that_a_folder_has_no_project() {
    let demo = without_wallet();
    let ended = cakrawala(&demo, &["wallet", "typo", "--close"], "", false);
    assert_eq!(ended.code, Some(1));
    let expected = "There is no project in typo, because there is no cakrawala.toml.";
    assert!(ended.errors.starts_with(expected), "{}", ended.errors);
}

/// The names come from the branch of an agent, and the list can be long.
#[test]
fn names_cannot_paint_on_the_screen_and_a_long_list_is_cut() {
    let demo = without_wallet();
    ends_in(&demo, 20 * GB, Duration::from_secs(1800), 24);
    for number in 0..25 {
        past(&demo, &format!("s{number}"), MB, 0, (Outcome::Done, ""));
    }
    let nasty = "\u{1b}[2J\rby_zone\n  14:05  you";
    past(
        &demo,
        nasty,
        MB,
        0,
        (Outcome::Stopped, "\u{1b}]0;hello\u{7}"),
    );
    let text = shown(&demo);
    assert!(!text.contains(['\u{1b}', '\u{7}', '\r']), "{text}");
    assert!(
        text.contains("\n\n  6 runs before these\n  14:05  faster  s6 "),
        "{text}"
    );
    assert_eq!(text.lines().count(), 6 + 20, "{text}");
}

#[test]
fn how_a_run_ended_has_its_colour() {
    let demo = without_wallet();
    ends_in(&demo, 20 * GB, Duration::from_secs(1800), 24);
    past(&demo, "a", GB, 5, (Outcome::Done, ""));
    past(&demo, "b", GB, 5, (Outcome::Failed, "failed: b"));
    let ended = command(&demo, &["wallet"], true)
        .env("CLICOLOR_FORCE", "1")
        .env_remove("NO_COLOR")
        .env("TERM", "xterm-256color")
        .output()
        .expect("start");
    let text = String::from_utf8(ended.stdout).expect("text");
    // Green, red and blue, as everywhere.
    for start in ["38;5;114mdone", "38;5;203mfailed", "38;5;75m━"] {
        assert!(text.contains(start), "{start}: {text:?}");
    }
}

#[cfg(unix)]
mod in_a_terminal {
    use cakrawala_engine::wallet::Standing;

    use super::*;
    use common::in_a_terminal;

    #[test]
    fn a_yes_opens_it_until_tomorrow() {
        let demo = taxi();
        wallet(&demo).close().expect("closed");
        let (code, screen) = in_a_terminal(&demo, &OPEN, &[("[y/N] ", "y\n")]);
        assert_eq!(code, Some(0), "{screen}");
        let (first, rest) = screen.split_once('\n').expect("lines");
        let time = first
            .strip_prefix("demo: until tomorrow at ")
            .and_then(|rest| rest.strip_suffix(", an agent may"));
        assert_eq!(time.map(str::len), Some(5), "{screen}");
        let expected = "
  run steps      up to 20 GB to go through, and 30 minutes
  see your data  up to 20 rows at a time, which its company receives
                 (none with `cakrawala mcp --no-rows`)
  change files   in a branch, which you accept or not

  It has to ask you before it starts a new program, or reads another web
  address or a file outside this project.

  ! An agent that can use a terminal can go around this.

Open it? [y/N] ";
        assert!(rest.starts_with(expected), "{screen}");
        let state = wallet(&demo).state().expect("a wallet");
        assert_eq!(state.standing, Standing::Open);
        assert_eq!(state.limits.data, 20_000_000_000);
        assert_eq!(state.limits.time, Duration::from_secs(1800));
        let day = Duration::from_secs(24 * 3600);
        let left = state.limits.ends.duration_since(SystemTime::now());
        assert!(left.is_ok_and(|left| left <= day && left > day - Duration::from_secs(60)));
    }

    #[test]
    fn everything_but_a_yes_opens_nothing() {
        let demo = without_wallet();
        for answer in ["n\n", "\n", "\u{4}", "yeah\n"] {
            let (code, screen) = in_a_terminal(&demo, &OPEN, &[("[y/N] ", answer)]);
            assert_eq!(code, Some(1), "{screen}");
            assert!(screen.ends_with("\nNothing was opened.\n"), "{screen}");
            assert!(is_missing(&demo));
        }
    }

    /// An agent that means well is told that this is not for it. One that does not can
    /// still get around this, and the question says so.
    #[test]
    fn an_agent_that_says_so_opens_nothing() {
        let demo = without_wallet();
        let ended = command(&demo, &OPEN, true)
            .env("CLAUDE_CODE_CHILD_SESSION", "1")
            .output()
            .expect("start");
        assert_eq!(
            String::from_utf8_lossy(&ended.stderr),
            "An agent started this, and only you can open a wallet\n"
        );
        let pair = nix::pty::openpty(None, None).expect("a terminal");
        let ended = command(&demo, &OPEN, true)
            .env("CLAUDE_CODE_CHILD_SESSION", "1")
            .stdin(pair.slave.try_clone().expect("clone"))
            .stderr(pair.slave)
            .status()
            .expect("start");
        assert_eq!(ended.code(), Some(1));
        assert!(is_missing(&demo));
    }

    #[test]
    fn an_open_one_can_get_more_and_keeps_what_was_used() {
        let demo = without_wallet();
        ends_in(&demo, 20 * GB, Duration::from_secs(1800), 1);
        past(&demo, "by_zone", 3300 * MB, 60, (Outcome::Done, ""));
        let more = ["wallet", "--data", "40GB"];
        let (code, screen) = in_a_terminal(&demo, &more, &[("Change it? [y/N] ", "y\n")]);
        assert_eq!(code, Some(0), "{screen}");
        let lines = "
  run steps      up to 40 GB to go through, and 30 minutes
                 (3.3 GB and 1 min of that are used already)
";
        assert!(screen.contains(lines), "{screen}");
        let state = wallet(&demo).state().expect("a wallet");
        assert_eq!(state.limits.data, 40 * GB);
        assert_eq!(state.limits.time, Duration::from_secs(1800));
        assert_eq!(state.data_used, 3300 * MB);
        assert!(shown(&demo).starts_with("demo  open until tomorrow at "));

        assert!(!screen.contains("cannot run anything"), "{screen}");

        let (code, screen) = in_a_terminal(&demo, &more, &[("[y/N] ", "n\n")]);
        assert_eq!(code, Some(1));
        assert!(screen.ends_with("\nNothing was changed.\n"), "{screen}");

        for (less, used) in [(["--data", "3GB"], "3.3 GB"), (["--time", "60s"], "1 min")] {
            let less = [&["wallet"][..], &less].concat();
            let (_, screen) = in_a_terminal(&demo, &less, &[("[y/N] ", "n\n")]);
            let line = format!(
                "\n  ! {used} are used already, so an agent cannot run anything with this.\n"
            );
            assert!(screen.contains(&line), "{screen}");
        }
    }
}
