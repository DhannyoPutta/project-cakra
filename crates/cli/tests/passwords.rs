//! The password in the address of a proxy, when a step says it.
#![cfg(unix)]

use std::fs;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

mod common;

use common::{Demo, FREE, command};

const PROXY: &str = "http://sari:decoy-1234@proxy.example:3128";
const VARIABLES: [&str; 6] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
];

/// A step `x` with this script, which gives a text.
fn demo(script: &str, more: &str) -> Demo {
    Demo::new(
        &format!("[nodes.x]\nrun = [\"bash\", \"step.sh\"]\ngives = \"txt\"\n{more}"),
        &[("step.sh", script)],
    )
}

fn run(demo: &Demo) -> Command {
    let mut command = command(demo, &["run"], true);
    command.stdin(Stdio::null());
    for name in VARIABLES {
        command.env(name, PROXY);
    }
    command
}

/// How it ended, and everything that the user sees.
fn seen(command: &mut Command) -> (bool, String) {
    let ended = command.output().expect("start");
    let text = [ended.stdout, ended.stderr].concat();
    (
        ended.status.success(),
        String::from_utf8(text).expect("text"),
    )
}

fn log(demo: &Demo) -> Vec<u8> {
    fs::read(demo.folder.path().join(".cakrawala/logs/x.log")).expect("a log")
}

#[test]
fn a_step_that_fails_does_not_show_it() {
    let demo = demo(
        "echo \"asked $HTTPS_PROXY\" >&2\necho 'the password decoy-1234 is wrong' >&2\nexit 1\n",
        FREE,
    );
    let (is_good, shown) = seen(&mut run(&demo));
    assert!(!is_good && !shown.contains("decoy"), "{shown}");
    assert!(shown.contains("the password *** is wrong"), "{shown}");
    assert_eq!(
        String::from_utf8_lossy(&log(&demo)),
        "asked ***\nthe password *** is wrong\n"
    );
}

/// `curl -v` prints the line that it sends to the proxy.
#[test]
fn a_step_that_ends_well_does_not_keep_it() {
    let demo = demo(
        "printf '> Proxy-Authorization: Basic %s\\n' \"$(printf sari:decoy-1234 | base64)\" >&2\n\
         printf '\\xff\\r\\n%s\\x00' \"$http_proxy\" >&2\necho ok\n",
        FREE,
    );
    let (is_good, shown) = seen(&mut run(&demo));
    assert!(is_good, "{shown}");
    assert_eq!(
        log(&demo),
        b"> Proxy-Authorization: Basic ***\n\xff\r\n***\x00"
    );
}

#[test]
fn a_step_for_each_file_does_not_keep_it() {
    let demo = Demo::new(
        &format!(
            "[nodes.many]\ndata = \"many\"\n[nodes.x]\n{FREE}run = [\"bash\", \"step.sh\", \"{{many}}\"]\n\
             inputs = [\"many\"]\nfor_each = \"many\"\ngives = \"txt\"\n"
        ),
        &[
            (
                "step.sh",
                "echo \"$http_proxy\" >&2\necho ok\ngrep -q good \"$1\"\n",
            ),
            ("many/a", "good"),
            ("many/b", "bad"),
        ],
    );
    let (is_good, shown) = seen(&mut run(&demo));
    assert!(!is_good && !shown.contains("decoy"), "{shown}");
    assert_eq!(
        String::from_utf8_lossy(&log(&demo)),
        "== a ==\n***\n== b ==\n***\n"
    );
}

#[test]
fn a_step_that_is_stopped_does_not_keep_it() {
    let demo = demo("echo \"$HTTP_PROXY\" >&2\ntouch started\nsleep 600\n", FREE);
    let child = run(&demo).spawn().expect("start");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !demo.folder.path().join("started").exists() {
        assert!(Instant::now() < deadline, "it does not run");
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = child.id().to_string();
    let sent = Command::new("kill").args(["-INT", &pid]).status();
    assert!(sent.expect("kill").success());
    let ended = child.wait_with_output().expect("wait");
    assert!(!ended.status.success());
    let shown = String::from_utf8_lossy(&ended.stderr);
    assert!(!shown.contains("decoy"), "{shown}");
    assert_eq!(String::from_utf8_lossy(&log(&demo)), "***\n");
    common::assert_no_process(demo.folder.path());
}

/// Its answer is in the error if it is not `yes` or `no`.
#[test]
fn a_wrong_answer_does_not_show_it() {
    let demo = Demo::new(
        &format!("[nodes.x]\nrun = [\"bash\", \"step.sh\"]\ngives = \"choice\"\n{FREE}"),
        &[("step.sh", "echo \"$HTTPS_PROXY\"\n")],
    );
    let (is_good, shown) = seen(&mut run(&demo));
    assert!(!is_good && !shown.contains("decoy"), "{shown}");
    assert!(shown.contains("and this gave `***`"), "{shown}");
}

/// Only the start of a long answer is read, which can end inside the address. The
/// first half of a password is a secret too.
#[test]
fn a_long_wrong_answer_does_not_show_half_of_it() {
    // Each time, another part of the address is the last that is read.
    for before in [950, 970, 976, 980, 990] {
        let script =
            format!("printf 'x%.0s' $(seq {before})\nprintf ' %s and more\\n' \"$http_proxy\"\n");
        let demo = Demo::new(
            &format!("[nodes.x]\nrun = [\"bash\", \"step.sh\"]\ngives = \"choice\"\n{FREE}"),
            &[("step.sh", &script)],
        );
        let (is_good, shown) = seen(&mut run(&demo));
        assert!(!is_good && !shown.contains("sari"), "{before}: {shown}");
        assert!(shown.contains("and this gave `xxx"), "{before}: {shown}");
        assert!(!shown.contains(&"x".repeat(200)), "{before}: {shown}");
    }
}

/// Some Windows programs print two bytes for each letter.
#[test]
fn a_text_with_two_bytes_for_each_letter_does_not_show_it() {
    for (name, bytes) in [
        ("utf-16le", u16::to_le_bytes as fn(u16) -> [u8; 2]),
        ("utf-16be", u16::to_be_bytes),
    ] {
        let demo = demo(
            &format!(
                "printf 'cannot reach %s now\\n' \"$http_proxy\" | iconv -f utf-8 -t {name} >&2\nexit 1\n"
            ),
            FREE,
        );
        let (is_good, shown) = seen(&mut run(&demo));
        assert!(!is_good && !shown.contains("decoy"), "{name}: {shown}");
        assert!(shown.contains("cannot reach *** now"), "{name}: {shown}");
        let expected = "cannot reach *** now\n".encode_utf16();
        let expected: Vec<u8> = expected.flat_map(bytes).collect();
        let log = log(&demo);
        assert!(log == expected, "{name}: {}", String::from_utf8_lossy(&log));
    }
}

/// A control character inside it is taken away before a message is shown.
#[test]
fn a_password_with_control_characters_in_it_is_not_put_together_again() {
    let demo = demo("printf 'got decoy\\a-1234 here\\n' >&2\nexit 1\n", FREE);
    let (is_good, shown) = seen(&mut run(&demo));
    assert!(!is_good && !shown.contains("decoy"), "{shown}");
}

/// A log can be anything, not only text.
#[test]
fn a_log_without_the_password_stays_as_it_was() {
    let demo = demo("printf 'a%%40\\xff\\x00\\r\\nb' >&2\necho ok\n", FREE);
    let (is_good, shown) = seen(&mut run(&demo));
    assert!(is_good, "{shown}");
    assert_eq!(log(&demo), b"a%40\xff\x00\r\nb");
}

/// It could not use it anyway.
#[cfg(target_os = "linux")]
#[test]
fn a_step_without_the_network_does_not_get_it() {
    let script = "env | grep -ic _proxy= >&2\necho ok\n";
    for (more, count) in [
        ("", "0\n"),
        ("allow = [\"network\"]\n", "6\n"),
        (FREE, "6\n"),
    ] {
        let demo = demo(script, more);
        let (is_good, shown) = seen(&mut run(&demo));
        assert!(is_good, "{shown}");
        assert_eq!(String::from_utf8_lossy(&log(&demo)), count, "{more}");
    }
}
