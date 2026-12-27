//! Changing the code of a step from the board, next to editors that change it too.

use std::fs;

use cakrawala_engine::edit::{NotWritten, Section, read_code, section, write_code};
use tempfile::TempDir;

const MANIFEST: &str = "[project]\nname = \"demo\"\nformat = 1\n
[nodes.daily]\ncode = \"nodes/daily.sql\"\n
[nodes.draw]\nrun = [\"bash\", \"nodes/draw.sh\", \"{daily}\"]\ninputs = [\"daily\"]\ngives = \"txt\"\n
[nodes.get]\nrun = [\"curl\", \"-s\", \"https://example.com\"]\ngives = \"txt\"\nallow = [\"network\"]\n
[nodes.both]\nrun = [\"bash\", \"a.sh\", \"b.sh\"]\ngives = \"txt\"\n
[nodes.sales]\ndata = \"sales.csv\"\n";

fn demo() -> TempDir {
    let demo = tempfile::tempdir().expect("folder");
    fs::create_dir(demo.path().join("nodes")).expect("create");
    for (file, text) in [
        ("cakrawala.toml", MANIFEST),
        ("nodes/daily.sql", "SELECT 1 AS n\n"),
        ("nodes/draw.sh", "cat $1\n"),
        ("a.sh", "a\n"),
        ("b.sh", "b\n"),
        ("sales.csv", "a\n1\n"),
    ] {
        fs::write(demo.path().join(file), text).expect("write");
    }
    demo
}

fn text(demo: &TempDir, file: &str) -> String {
    fs::read_to_string(demo.path().join(file)).expect("text")
}

/// Everything that is kept for looking back, as text.
fn kept(demo: &TempDir) -> Vec<String> {
    let files = fs::read_dir(demo.path().join(".cakrawala/history/files"));
    let files = files.into_iter().flatten().flatten();
    let mut kept: Vec<String> = files
        .map(|file| fs::read_to_string(file.path()).expect("text"))
        .collect();
    kept.sort();
    kept
}

#[test]
fn the_lines_of_a_step_in_the_project_file_are_found() {
    let demo = demo();
    let text = "[project]\nname = \"demo\"\nformat = 1\n\n\
        # Adds up.\n# Twice.\n[nodes.a]\ncode = \"a.sql\" # here\n# inside\ninputs = [\n  \"b\",\n]\n\
        [nodes.a.settings]\ndays = 7\n\n# About b.\n[nodes.b]\ndata = \"b.csv\"\n\n# The end.\n\
        [connections.x]\nkind = \"postgres\"\n";
    fs::write(demo.path().join("cakrawala.toml"), text).expect("write");
    let of = |step: &str| section(demo.path(), step);
    let a = "# Adds up.\n# Twice.\n[nodes.a]\ncode = \"a.sql\" # here\n# inside\ninputs = [\n  \"b\",\n]\n\
        [nodes.a.settings]\ndays = 7";
    let expected = |line, text: &str| Section {
        file: "cakrawala.toml",
        line,
        text: text.to_owned(),
    };
    assert_eq!(of("a"), Ok(expected(5, a)));
    assert_eq!(
        of("b"),
        Ok(expected(16, "# About b.\n[nodes.b]\ndata = \"b.csv\""))
    );
    assert_eq!(of("c"), Err("There is no step `c`".to_owned()));
}

#[test]
fn the_code_of_a_step_is_read_and_written() {
    let demo = demo();
    let code = read_code(demo.path(), "daily").expect("code");
    assert_eq!(code.file, "nodes/daily.sql");
    assert_eq!(code.text, "SELECT 1 AS n\n");
    let new = write_code(demo.path(), "daily", "SELECT 2 AS n\n", &code.version, None);
    let new = new.expect("written");
    assert_eq!(text(&demo, "nodes/daily.sql"), "SELECT 2 AS n\n");
    assert_eq!(read_code(demo.path(), "daily").expect("code").version, new);
    assert_ne!(new, code.version);
    // Nothing else is left behind.
    let files = fs::read_dir(demo.path().join("nodes")).expect("folder");
    assert_eq!(files.count(), 2);
    assert!(!demo.path().join(".cakrawala").exists());

    // The script of a program, if it is clear which one that is.
    let code = read_code(demo.path(), "draw").expect("code");
    assert_eq!(
        (&code.file[..], &code.text[..]),
        ("nodes/draw.sh", "cat $1\n")
    );
    for step in ["get", "both", "sales", "none"] {
        read_code(demo.path(), step).expect_err(step);
    }
}

#[test]
fn it_works_while_the_project_has_mistakes() {
    let demo = demo();
    fs::write(demo.path().join("nodes/daily.sql"), "SELEC\n").expect("write");
    fs::remove_file(demo.path().join("nodes/draw.sh")).expect("delete");
    let code = read_code(demo.path(), "daily").expect("code");
    write_code(demo.path(), "daily", "SELECT 1 AS n\n", &code.version, None).expect("written");
    assert_eq!(text(&demo, "nodes/daily.sql"), "SELECT 1 AS n\n");
}

#[test]
fn a_change_from_another_editor_is_never_overwritten() {
    let demo = demo();
    let mine = read_code(demo.path(), "daily").expect("code");
    fs::write(
        demo.path().join("nodes/daily.sql"),
        "SELECT 'theirs' AS n\n",
    )
    .expect("write");
    let refused = write_code(
        demo.path(),
        "daily",
        "SELECT 'mine' AS n\n",
        &mine.version,
        None,
    );
    let Err(NotWritten::Changed(now)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(now.text, "SELECT 'theirs' AS n\n");
    assert_eq!(text(&demo, "nodes/daily.sql"), "SELECT 'theirs' AS n\n");

    // Whichever is chosen, the other one is kept.
    write_code(
        demo.path(),
        "daily",
        "SELECT 'mine' AS n\n",
        &now.version,
        Some(&now.text),
    )
    .expect("written");
    assert_eq!(text(&demo, "nodes/daily.sql"), "SELECT 'mine' AS n\n");
    assert_eq!(kept(&demo), ["SELECT 'theirs' AS n\n"]);
    let projects = fs::read_dir(demo.path().join(".cakrawala/history/projects"));
    let project = projects.expect("folder").flatten().next().expect("one");
    let project = fs::read_to_string(project.path()).expect("text");
    assert!(
        project.starts_with(r#"{"format":1,"files":{"nodes/daily.sql":""#),
        "{project}"
    );

    // The same text from both is no conflict.
    let old = read_code(demo.path(), "daily").expect("code");
    fs::write(demo.path().join("nodes/daily.sql"), "SELECT 3 AS n\n").expect("write");
    write_code(demo.path(), "daily", "SELECT 3 AS n\n", &old.version, None).expect("written");

    // A file that is gone stays gone until somebody decides.
    let old = read_code(demo.path(), "daily").expect("code");
    fs::remove_file(demo.path().join("nodes/daily.sql")).expect("delete");
    let refused = write_code(demo.path(), "daily", "SELECT 4 AS n\n", &old.version, None);
    assert!(
        matches!(refused, Err(NotWritten::Trouble(_))),
        "{refused:?}"
    );
    assert!(!demo.path().join("nodes/daily.sql").exists());
}

#[test]
fn line_ends_of_windows_stay() {
    let demo = demo();
    let file = demo.path().join("nodes/daily.sql");
    fs::write(&file, "SELECT 1 AS n\r\nWHERE true\r\n").expect("write");
    let code = read_code(demo.path(), "daily").expect("code");
    assert_eq!(code.text, "SELECT 1 AS n\nWHERE true\n");
    let new = "SELECT 2 AS n\nWHERE true\n";
    write_code(demo.path(), "daily", new, &code.version, None).expect("written");
    assert_eq!(
        text(&demo, "nodes/daily.sql"),
        "SELECT 2 AS n\r\nWHERE true\r\n"
    );
}

/// What an editor would change or hide without a word is not for ours.
#[test]
fn what_cannot_be_shown_as_it_is_cannot_be_changed() {
    let demo = demo();
    let file = demo.path().join("nodes/daily.sql");
    for text in [
        &b"SELECT 1 AS n\r\nWHERE true\n"[..],
        "SELECT '\u{202e}x' AS n".as_bytes(),
        "\u{feff}SELECT 1 AS n".as_bytes(),
        b"SELECT '\xff' AS n",
        b"a\0b",
    ] {
        fs::write(&file, text).expect("write");
        let refused = read_code(demo.path(), "daily").expect_err("it cannot be changed here");
        assert!(refused.contains("another editor"), "{refused}");
    }
    // And nothing gets in that way.
    fs::write(&file, "SELECT 1 AS n\n").expect("write");
    let code = read_code(demo.path(), "daily").expect("code");
    let refused = write_code(demo.path(), "daily", "a\u{202e}b", &code.version, None);
    assert!(
        matches!(refused, Err(NotWritten::Trouble(_))),
        "{refused:?}"
    );
}

#[test]
fn only_code_in_the_project_is_read_and_written() {
    let demo = demo();
    let secret = "SECRET=1\n";
    fs::create_dir_all(demo.path().join(".hidden")).expect("create");
    for file in [".env", ".hidden/a.sql", ".a.sql"] {
        fs::write(demo.path().join(file), secret).expect("write");
    }
    let outside = tempfile::tempdir().expect("folder");
    let far = outside.path().join("a.sql");
    fs::write(&far, secret).expect("write");
    let mut paths = vec![
        ".hidden/a.sql".to_owned(),
        ".a.sql".to_owned(),
        "../a.sql".to_owned(),
        "nodes".to_owned(),
        far.to_str().expect("text").replace('\\', "/"),
    ];
    #[cfg(unix)]
    for (name, to) in [("far.sql", &far), ("env.sql", &demo.path().join(".env"))] {
        std::os::unix::fs::symlink(to, demo.path().join(name)).expect("link");
        paths.push(name.to_owned());
    }
    paths.push("cakrawala.toml".to_owned());
    for path in &paths {
        let nodes = [
            format!("[nodes.x]\ncode = \"{path}\"\n"),
            format!("[nodes.x]\nrun = [\"bash\", \"{path}\"]\ngives = \"txt\"\n"),
        ];
        for node in nodes {
            let manifest = format!("[project]\nname = \"demo\"\nformat = 1\n{node}");
            fs::write(demo.path().join("cakrawala.toml"), manifest).expect("write");
            read_code(demo.path(), "x").expect_err(path);
            write_code(demo.path(), "x", "new", "", None).expect_err(path);
        }
    }
    assert_eq!(fs::read_to_string(&far).expect("text"), secret);
    assert_eq!(text(&demo, ".env"), secret);
}

#[cfg(unix)]
#[test]
fn a_script_stays_a_program_and_a_link_stays_a_link() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let demo = demo();
    let script = demo.path().join("nodes/draw.sh");
    fs::set_permissions(&script, PermissionsExt::from_mode(0o750)).expect("allow");
    fs::rename(&script, demo.path().join("real.sh")).expect("move");
    symlink("../real.sh", &script).expect("link");
    let code = read_code(demo.path(), "draw").expect("code");
    write_code(demo.path(), "draw", "echo new\n", &code.version, None).expect("written");
    let real = demo.path().join("real.sh");
    assert_eq!(text(&demo, "real.sh"), "echo new\n");
    assert!(fs::symlink_metadata(&script).expect("there").is_symlink());
    let mode = fs::metadata(&real).expect("there").permissions().mode();
    assert_eq!(mode & 0o777, 0o750);
}

#[test]
fn a_text_that_is_too_long_is_refused() {
    let demo = demo();
    let code = read_code(demo.path(), "daily").expect("code");
    let long = "-".repeat(4 * 1024 * 1024 + 1);
    let refused = write_code(demo.path(), "daily", &long, &code.version, None);
    assert!(matches!(refused, Err(NotWritten::Trouble(_))));
    fs::write(demo.path().join("nodes/daily.sql"), long).expect("write");
    read_code(demo.path(), "daily").expect_err("too long");
}

#[test]
fn a_file_that_is_read_only_stays_as_it_is() {
    let demo = demo();
    let file = demo.path().join("nodes/daily.sql");
    let code = read_code(demo.path(), "daily").expect("code");
    let mut permissions = fs::metadata(&file).expect("there").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions).expect("lock");
    let refused = write_code(demo.path(), "daily", "SELECT 2\n", &code.version, None);
    assert!(
        matches!(&refused, Err(NotWritten::Trouble(why)) if why.contains("read-only")),
        "{refused:?}"
    );
    assert_eq!(text(&demo, "nodes/daily.sql"), "SELECT 1 AS n\n");
}

/// The folder for our own files can come with a project.
#[cfg(unix)]
#[test]
fn the_other_version_is_not_kept_outside() {
    let outside = tempfile::tempdir().expect("folder");
    for part in ["", "/history", "/history/files", "/history/projects"] {
        let demo = demo();
        let link = demo.path().join(format!(".cakrawala{part}"));
        fs::create_dir_all(link.parent().expect("a folder")).expect("create");
        std::os::unix::fs::symlink(outside.path(), &link).expect("link");
        let code = read_code(demo.path(), "daily").expect("code");
        let refused = write_code(demo.path(), "daily", "SELECT 2\n", &code.version, Some("x"));
        assert!(
            matches!(refused, Err(NotWritten::Trouble(_))),
            "{refused:?}"
        );
        assert_eq!(text(&demo, "nodes/daily.sql"), "SELECT 1 AS n\n");
        assert_eq!(fs::read_dir(outside.path()).expect("folder").count(), 0);
    }
}
