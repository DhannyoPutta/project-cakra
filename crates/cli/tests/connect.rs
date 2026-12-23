//! `cakrawala connect` in the real program.

mod common;

use common::{Demo, cakrawala};

#[test]
fn a_project_without_a_database_has_nothing_to_connect() {
    let demo = Demo::new("", &[]);
    let ended = cakrawala(&demo, &["connect", "shop"], "", false);
    assert_eq!(ended.code, Some(1));
    assert_eq!(
        ended.errors,
        "demo needs no database, so there is nothing to connect\n"
    );
}

const SHOP: &str = "[connections.shop]\ntype = \"postgres\"\n";

#[ignore = "the project file has no connections yet"]
#[test]
fn without_a_terminal_nobody_is_asked() {
    let demo = Demo::new(SHOP, &[]);
    let ended = cakrawala(&demo, &["connect", "shop"], "db.example.com\n", false);
    assert_eq!(ended.code, Some(1));
    let start = "`cakrawala connect shop` has to run in a terminal";
    assert!(ended.errors.starts_with(start), "{}", ended.errors);
    assert!(!demo.home.path().join("connections.toml").exists());
}

/// Nothing listens at this address, so signing in fails.
#[cfg(unix)]
#[ignore = "the project file has no connections yet"]
#[test]
fn a_terminal_never_shows_the_password() {
    use std::io::{Read, Write};
    use std::process::Stdio;

    use nix::sys::termios::{LocalFlags, tcgetattr};

    let demo = Demo::new(SHOP, &[]);
    let pair = nix::pty::openpty(None, None).expect("a terminal");
    let slave = pair.slave.try_clone().expect("clone");
    let mut child = common::command(&demo, &["connect", "shop"], false)
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR")
        .stdin(slave)
        .stdout(Stdio::null())
        .stderr(pair.slave)
        .spawn()
        .expect("start");
    let mut terminal = std::fs::File::from(pair.master);
    let mut screen = String::new();
    let mut seen = 0;
    for (question, answer) in [
        ("Address    ", "127.0.0.1:1\n"),
        ("Database   ", "shop\n"),
        ("User       ", "sari\n"),
        ("Password   ", "hunter2\n"),
        // It did not work, so everything is asked again. This is Ctrl-D.
        ("Address    ", "\u{4}"),
    ] {
        while !screen[seen..].contains(question) {
            let mut piece = [0; 4096];
            let length = terminal.read(&mut piece).expect("a question");
            screen += &String::from_utf8_lossy(&piece[..length]);
        }
        seen = screen.len();
        // The question is there a moment before the terminal stops showing keys.
        while question.starts_with("Password")
            && tcgetattr(&terminal)
                .expect("settings")
                .local_flags
                .contains(LocalFlags::ECHO)
        {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        terminal.write_all(answer.as_bytes()).expect("answer");
    }
    assert_eq!(child.wait().expect("wait").code(), Some(1));
    let plain = console::strip_ansi_codes(&screen);
    assert!(plain.contains("User       sari"), "{plain}");
    assert!(plain.contains("  ✗ "), "{plain}");
    assert!(plain.contains("[127.0.0.1:1] "), "{plain}");
    assert!(!plain.contains("reached"), "{plain}");
    assert!(!screen.contains("hunter2"), "{plain}");
    assert!(!demo.home.path().join("connections.toml").exists());
}
