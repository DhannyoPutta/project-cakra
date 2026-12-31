//! The terminal of the board, as a page uses it.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::board::{Board, LONG};
use common::{Demo, assert_no_process, cakrawala};
use serde_json::{Value, json};

fn small() -> Demo {
    Demo::new(
        "[nodes.a]\ncode = \"a.sql\"\n",
        &[("a.sql", "SELECT 1 AS n")],
    )
}

/// Such as `/api/at/1/terminal`.
fn of(at: u64) -> String {
    format!("/api/at/{at}/terminal")
}

/// Gives whether the shell is a new one.
fn open(board: &Board, at: u64) -> bool {
    let reply = board.post(&of(at), &json!({ "columns": 100, "rows": 30 }));
    assert_eq!(reply.status, 200, "{}", reply.text());
    reply.json()["is_new"].as_bool().expect("yes or no")
}

/// Types a line and presses Enter, in the first shell of a project.
fn enter(board: &Board, at: u64, line: &str) {
    enter_in(board, at, 1, line);
}

fn enter_in(board: &Board, at: u64, shell: u32, line: &str) {
    let text = json!({ "shell": shell, "text": format!("{line}\r") });
    let reply = board.post(&format!("{}/keys", of(at)), &text);
    assert_eq!(reply.status, 200, "{}", reply.text());
}

/// Reads until the shell said this, or without words until it has ended. Gives all of it, and
/// the last piece.
fn until(board: &Board, path: &str, words: &str) -> (String, Value) {
    let since = Instant::now();
    let mut all = String::new();
    // A thread of its own, because a stream without news waits for ever.
    let (sender, heard) = std::sync::mpsc::channel();
    let events = board.events(path);
    std::thread::spawn(move || {
        for event in events {
            if sender.send(event).is_err() {
                break;
            }
        }
    });
    while let Ok((name, said)) = heard.recv_timeout(LONG / 2) {
        assert_eq!(name, "said");
        if said["is_start"] == true {
            all.clear();
        }
        let text = said["text"].as_str().expect("a text");
        all += text;
        let is_there = match words {
            "" => said["is_over"] == true,
            words => is_new_in(&all, text, words),
        };
        if is_there {
            return (all, said);
        }
        assert!(since.elapsed() < LONG, "never {words}: {all}");
    }
    panic!("never {words:?} at {path}: {all:?}");
}

fn size_of(shell: u32, columns: u16, rows: u16) -> Value {
    json!({ "shell": shell, "columns": columns, "rows": rows })
}

/// One letter for the first shell.
fn x() -> Value {
    json!({ "shell": 1, "text": "x" })
}

/// Looks only where it can be new. All of it each time takes too long after a flood.
fn is_new_in(all: &str, text: &str, words: &str) -> bool {
    let from = all.len().saturating_sub(text.len() + words.len());
    all[all.ceil_char_boundary(from)..].contains(words)
}

#[test]
fn without_the_switch_there_is_no_terminal() {
    let demo = small();
    let board = Board::start(&demo, false);
    assert_eq!(board.tabs()["has_terminal"], false);
    let size = json!({ "columns": 80, "rows": 24 });
    for reply in [
        board.get(&of(1)),
        board.post(&of(1), &size),
        board.post(&format!("{}/size", of(1)), &size_of(1, 80, 24)),
        board.post(&format!("{}/keys", of(1)), &x()),
    ] {
        assert_eq!((reply.status, &reply.json()["error"]), (409, &json!("off")));
    }
}

#[test]
fn only_the_page_of_the_board_reaches_it() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    let (host, key) = (&board.host[..], &board.key[..]);
    let size = r#"{"columns":80,"rows":24}"#;
    let new_size = r#"{"shell":1,"columns":80,"rows":24}"#;
    let keys = r#"{"shell":1,"text":"echo > made_by_a_stranger\r"}"#;
    open(&board, 1);
    for (path, body) in [("", size), ("/size", new_size), ("/keys", keys)] {
        let start = format!("POST {}{path}", of(1));
        for (status, headers) in [
            (401, vec![("Host", host)]),
            (401, vec![("Host", host), ("Cakrawala-Key", "no")]),
            (403, vec![("Host", "evil.example"), ("Cakrawala-Key", key)]),
            (
                403,
                vec![
                    ("Host", host),
                    ("Cakrawala-Key", key),
                    ("Origin", "http://evil.example"),
                ],
            ),
        ] {
            assert_eq!(board.raw(&start, &headers, body).status, status, "{start}");
        }
    }
    let start = format!("GET {}", of(1));
    assert_eq!(board.raw(&start, &[("Host", host)], "").status, 401);
    std::thread::sleep(Duration::from_millis(500));
    assert!(!demo.folder.path().join("made_by_a_stranger").exists());
}

/// What is typed here means the same for `sh` and for `PowerShell`.
#[test]
fn it_is_a_shell_in_the_folder_of_the_project() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    assert_eq!(board.tabs()["has_terminal"], true);
    let early = board.post(&format!("{}/keys", of(1)), &x());
    assert_eq!(
        (early.status, &early.json()["error"]),
        (409, &json!("ended"))
    );
    let odd = board.post(&of(1), &json!({ "columns": 0, "rows": 24 }));
    assert_eq!(odd.status, 400);

    assert!(open(&board, 1));
    enter(&board, 1, "echo \"in$(echo side) é\"");
    // As bytes, each of them one character.
    until(&board, &of(1), "inside \u{c3}\u{a9}");
    enter(&board, 1, "echo \"$(echo he)re\" > made.txt");
    enter(&board, 1, "echo \"wri$(echo tten)\"");
    let (_, last) = until(&board, &of(1), "written");
    let made = std::fs::read(demo.folder.path().join("made.txt")).expect("read");
    // `PowerShell` writes two bytes for each letter.
    let made = String::from_utf8_lossy(&made).replace('\0', "");
    assert!(made.contains("here"), "{made}");

    // The page that was there gets only what is new, and another one gets everything.
    let place = format!("{}?shell={}&from={}", of(1), last["shell"], last["from"]);
    enter(&board, 1, "echo \"la$(echo ter)\"");
    let (new, _) = until(&board, &place, "later");
    assert!(!new.contains("inside"), "{new}");
    assert!(until(&board, &of(1), "later").0.contains("inside"));

    // The program itself is found, also if it is not installed.
    enter(&board, 1, "cakrawala --version");
    until(&board, &place, "cakrawala 0.");

    // Opening it again gives the same one.
    assert!(!open(&board, 1));
    enter(&board, 1, "exit");
    let (_, end) = until(&board, &place, "");
    assert_eq!(end["shell"], last["shell"]);
    open(&board, 1);
    // What was meant for the first one does not reach the second one.
    let late = board.post(&format!("{}/keys", of(1)), &x());
    assert_eq!(
        (late.status, &late.json()["error"]),
        (409, &json!("another"))
    );
    let late = board.post(&format!("{}/size", of(1)), &size_of(1, 50, 20));
    assert_eq!(late.status, 409);
    enter_in(&board, 1, 2, "echo \"an$(echo other)\"");
    let (all, next) = until(&board, &place, "another");
    assert_eq!(next["shell"], 2);
    assert!(!all.contains("inside"), "{all}");
}

#[cfg(unix)]
#[test]
fn programs_know_the_size_of_the_terminal() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    open(&board, 1);
    enter(&board, 1, "stty size");
    until(&board, &of(1), "30 100");
    let size = size_of(1, 71, 13);
    assert_eq!(board.post(&format!("{}/size", of(1)), &size).status, 200);
    enter(&board, 1, "stty size; echo $TERM");
    until(&board, &of(1), "13 71\r\nxterm-256color");
}

fn beside(demo: &Demo) -> std::path::PathBuf {
    let folder = demo.folder.path().join("other");
    std::fs::create_dir_all(&folder).expect("create");
    let manifest = "[project]\nname = \"other\"\nformat = 1\n";
    std::fs::write(folder.join("cakrawala.toml"), manifest).expect("write");
    let path = folder.to_str().expect("text");
    let ended = cakrawala(demo, &["board", "--no-open", path], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    folder
}

/// A browser has room for few streams, so two that show at once share one.
#[test]
fn two_of_them_can_be_heard_together() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    beside(&demo);
    open(&board, 1);
    open(&board, 2);
    enter(&board, 2, "echo \"ear$(echo lier)\"");
    let (_, last) = until(&board, &of(2), "earlier");
    let (shell, from) = (&last["shell"], &last["from"]);
    let both = format!("{}?beside=2&beside_shell={shell}&beside_from={from}", of(1));
    let (sender, heard) = std::sync::mpsc::channel();
    let events = board.events(&both);
    std::thread::spawn(move || events.into_iter().try_for_each(|event| sender.send(event)));
    enter(&board, 1, "echo \"fi$(echo rst)\"");
    enter(&board, 2, "echo \"sec$(echo ond)\"");
    let mut said = [String::new(), String::new()];
    while !said[0].contains("first") || !said[1].contains("second") {
        let (name, news) = heard.recv_timeout(LONG / 2).expect("both of them");
        let which = usize::from(name == "said beside");
        said[which] += news["text"].as_str().expect("a text");
    }
    assert!(!said[0].contains("second") && !said[1].contains("first"));
    assert!(!said[1].contains("earlier"), "{}", said[1]);

    // The second one closes, and the first one goes on.
    board.post("/api/close", &json!({ "at": 2 }));
    enter(&board, 1, "echo \"la$(echo ter)\"");
    until(&board, &format!("{}?beside=2", of(1)), "later");
}

#[test]
fn each_project_has_its_own_and_a_closed_tab_keeps_it() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    let other = beside(&demo);
    open(&board, 1);
    open(&board, 2);
    enter(&board, 2, "echo \"se$(echo cret)\" > here.txt");
    enter(&board, 2, "echo \"se$(echo cret)\"");
    until(&board, &of(2), "secret");
    assert!(other.join("here.txt").exists());
    enter(&board, 1, "echo \"fi$(echo rst)\"");
    assert!(!until(&board, &of(1), "first").0.contains("secret"));

    board.post("/api/close", &json!({ "at": 2 }));
    assert_eq!(board.get(&of(2)).status, 404);
    std::thread::sleep(Duration::from_millis(600));
    let known = board.get("/api/known").json();
    let opened = board.post("/api/open", &json!({ "id": known[0]["id"] }));
    assert_eq!(opened.json()["at"], 2);
    until(&board, &of(2), "secret");
}

/// A program that goes on by itself, next to the one that was started.
fn start_beating(board: &Board, folder: &Path, start: &str, end: &str) {
    let line = if cfg!(windows) {
        "Start-Process powershell -NoNewWindow -ArgumentList '-NoProfile', '-Command', \"while (`$true) { 'x' | Add-Content beats; Start-Sleep -Milliseconds 50 }\"".to_owned()
    } else {
        format!("{start} sh -c 'while true; do echo x >> beats; sleep 0.05; done' {end}")
    };
    enter(board, 1, &line);
    let since = Instant::now();
    while !folder.join("beats").exists() {
        assert!(since.elapsed() < LONG, "it never began");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
#[test]
fn the_end_of_the_board_ends_everything_in_it() {
    let demo = small();
    let folder = demo.folder.path();
    // One that does not listen when its terminal goes away.
    for start in ["", "nohup"] {
        let board = Board::start_with_terminal(&demo);
        open(&board, 1);
        start_beating(&board, folder, start, "&");
        assert_eq!(board.interrupt(), Some(0));
        assert_no_process(folder);
        std::fs::remove_file(folder.join("beats")).expect("delete");
    }
}

/// The names of the projects in whose terminal a program runs, once these are all.
fn until_busy(board: &Board, names: &[&str]) {
    let since = Instant::now();
    loop {
        let busy = board.get("/api/terminals").json();
        let busy: Vec<_> = busy["busy"].as_array().expect("a list").iter().collect();
        if busy.iter().map(|project| &project["name"]).eq(names) {
            return;
        }
        assert!(since.elapsed() < LONG, "never {names:?}: {busy:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// So that a launcher can ask before it ends the core, and with it what runs there.
#[test]
fn it_is_known_in_which_terminals_a_program_runs() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    beside(&demo);
    until_busy(&board, &[]);
    open(&board, 2);
    open(&board, 1);
    // A shell that waits is no program that somebody would miss.
    enter(&board, 1, "echo \"re$(echo ady)\"");
    until(&board, &of(1), "ready");
    until_busy(&board, &[]);
    start_beating(&board, demo.folder.path(), "", "&");
    until_busy(&board, &["demo"]);
    // Also if no tab shows it.
    board.post("/api/close", &json!({ "at": 1 }));
    until_busy(&board, &["demo"]);
    let known = board.get("/api/known").json();
    board.post("/api/open", &json!({ "id": known[0]["id"] }));
    enter(&board, 1, "exit");
    until(&board, &of(1), "");
    until_busy(&board, &[]);
}

/// Then the system has to do it. For what runs in the background, some shells do not listen
/// to it, as in every terminal.
#[test]
fn nothing_goes_on_if_the_board_is_killed() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    open(&board, 1);
    start_beating(&board, demo.folder.path(), "", "");
    drop(board);
    assert_no_process(demo.folder.path());
}

#[test]
fn what_runs_in_the_background_ends_with_the_shell() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    open(&board, 1);
    start_beating(&board, demo.folder.path(), "", "&");
    enter(&board, 1, "exit");
    until(&board, &of(1), "");
    let beats = demo.folder.path().join("beats");
    let size = || std::fs::metadata(&beats).map_or(0, |beats| beats.len());
    let before = size();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(size(), before);
}

/// Such as a program that has to finish what it is writing.
#[test]
fn what_runs_in_the_background_may_tidy_up_when_the_shell_ends() {
    let demo = small();
    let folder = demo.folder.path();
    let board = Board::start_with_terminal(&demo);
    open(&board, 1);
    let line = if cfg!(windows) {
        let script = r#"
Add-Type @"
using System; using System.IO; using System.Threading; using System.Runtime.InteropServices;
public static class Tidy {
    public delegate bool Told(int what);
    [DllImport("kernel32.dll")] static extern bool SetConsoleCtrlHandler(Told told, bool add);
    static Told told = what => { Thread.Sleep(400); File.WriteAllText("tidied", "x"); return false; };
    public static void Listen() { SetConsoleCtrlHandler(told, true); File.WriteAllText("ready", "x"); }
}
"@
[Environment]::CurrentDirectory = (Get-Location).Path
[Tidy]::Listen()
while ($true) { Start-Sleep -Milliseconds 50 }
"#;
        std::fs::write(folder.join("tidy.ps1"), script).expect("write");
        "Start-Process powershell -NoNewWindow -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'tidy.ps1'"
    } else {
        let script = "trap 'sleep 0.4; echo x > tidied; exit' HUP\necho x > ready\nwhile true; do sleep 0.05; done\n";
        std::fs::write(folder.join("tidy.sh"), script).expect("write");
        "sh tidy.sh &"
    };
    enter(&board, 1, line);
    let since = Instant::now();
    while !folder.join("ready").exists() {
        assert!(since.elapsed() < LONG, "it never began");
        std::thread::sleep(Duration::from_millis(50));
    }
    enter(&board, 1, "exit");
    until(&board, &of(1), "");
    assert!(folder.join("tidied").exists());
}

#[test]
fn ctrl_c_stops_the_program_and_not_the_shell() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    open(&board, 1);
    let line = if cfg!(windows) {
        "echo \"be$(echo gun)\"; ping -n 600 127.0.0.1"
    } else {
        "echo \"be$(echo gun)\"; sleep 600"
    };
    enter(&board, 1, line);
    until(&board, &of(1), "begun");
    std::thread::sleep(Duration::from_millis(500));
    let keys = json!({ "shell": 1, "text": "\u{3}" });
    let reply = board.post(&format!("{}/keys", of(1)), &keys);
    assert_eq!(reply.status, 200);
    std::thread::sleep(Duration::from_millis(500));
    enter(&board, 1, "echo \"st$(echo ill)\"");
    until(&board, &of(1), "still");
}

/// Programs ask the terminal things, such as where the cursor is, and a page answers. The
/// shell takes a second or a late answer for something typed.
#[test]
fn only_one_page_hears_something_as_new_and_only_when_it_is_said() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    // How often the words were heard, as new and as old. Without gaps in between.
    let heard = |stream: &mut dyn Iterator<Item = (String, Value)>, words: &str| {
        let (mut new, mut old) = (String::new(), String::new());
        while !new.contains(words) && !old.contains(words) {
            let (_, said) = stream.next().expect("more");
            let text = said["text"].as_str().expect("a text");
            match said["is_past"].as_bool().expect("yes or no") {
                true => old += text,
                false => new += text,
            }
        }
        (new.matches(words).count(), old.matches(words).count())
    };
    open(&board, 1);
    // What a new shell says before the page is there is new to it.
    std::thread::sleep(Duration::from_millis(500));
    let mut first = board.events(&of(1));
    let (_, said) = first.next().expect("a start");
    assert_eq!(
        (&said["is_start"], &said["is_past"]),
        (&json!(true), &json!(false))
    );
    let mut second = board.events(&of(1));
    let (_, said) = second.next().expect("a start");
    assert_eq!(
        (&said["is_start"], &said["is_past"]),
        (&json!(true), &json!(true))
    );

    enter(&board, 1, "echo \"to$(echo gether)\"");
    let (one, other) = (
        heard(&mut first, "together"),
        heard(&mut second, "together"),
    );
    assert_eq!(
        (one.0 + other.0, one.1 + other.1),
        (1, 1),
        "{one:?} {other:?}"
    );

    // Said while nobody listens, and more than one piece.
    drop((first, second));
    std::thread::sleep(Duration::from_millis(500));
    let line = if cfg!(windows) {
        "1..9000 | % { \"line $_ of many\" }; echo \"al$(echo one)\"; echo x > said"
    } else {
        "seq -f 'line %.0f of many' 9000; echo \"al$(echo one)\"; echo x > said"
    };
    enter(&board, 1, line);
    // A shell can need long for so many lines.
    let since = Instant::now();
    while !demo.folder.path().join("said").exists() {
        assert!(since.elapsed() < LONG, "it never ended");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_secs(1));
    let mut third = board.events(&of(1));
    assert_eq!(heard(&mut third, "alone"), (0, 1));
    enter(&board, 1, "echo \"n$(echo ow)\"");
    assert_eq!(heard(&mut third, "now"), (1, 0));
}

/// A page that reads slowly must not stop the program, and has to see the end.
#[test]
fn a_flood_reaches_the_end() {
    let demo = small();
    let board = Board::start_with_terminal(&demo);
    open(&board, 1);
    let line = if cfg!(windows) {
        "1..60000 | % { \"line $_ of many\" }; echo \"al$(echo l)\""
    } else {
        "seq -f 'line %.0f of many' 300000; echo \"al$(echo l)\""
    };
    let mut slow = board.events(&of(1));
    slow.next().expect("a start");
    enter(&board, 1, line);
    until(&board, &of(1), "\nall");
    std::thread::sleep(Duration::from_millis(300));
    let mut text = String::new();
    let since = Instant::now();
    let mut is_there = false;
    while !is_there {
        let (_, said) = slow.next().expect("more");
        if said["is_start"] == true {
            text.clear();
        }
        let new = said["text"].as_str().expect("a text");
        text += new;
        is_there = is_new_in(&text, new, "\nall");
        assert!(since.elapsed() < LONG, "never the end");
    }
}
