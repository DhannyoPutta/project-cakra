//! Stories: reading and writing the text of a step, its pictures, and what it names.

use std::fs;
use std::path::Path;

use cakrawala_engine::edit::NotWritten;
use cakrawala_engine::stories::{self, Beginning};
use cakrawala_engine::views::{self, Shows, Way};
use tempfile::TempDir;

const PROJECT: &str = "[project]
name = \"cafe\"
format = 1
[nodes.sales]
data = \"sales.csv\"
[nodes.forecast]
code = \"forecast.sql\"
[nodes.aux]
code = \"aux.sql\"
";

fn project() -> TempDir {
    let project = tempfile::tempdir().expect("folder");
    fs::write(project.path().join("cakrawala.toml"), PROJECT).expect("write");
    project
}

fn file(project: &TempDir, name: &str) -> Option<String> {
    fs::read_to_string(project.path().join("stories").join(name)).ok()
}

fn put(project: &TempDir, name: &str, text: &str) {
    fs::create_dir_all(project.path().join("stories")).expect("create");
    fs::write(project.path().join("stories").join(name), text).expect("write");
}

fn write(project: &TempDir, text: &str, before: &str) -> Result<String, NotWritten> {
    stories::write(project.path(), "forecast", text, before, None)
}

fn trouble<T: std::fmt::Debug>(answer: Result<T, NotWritten>) -> String {
    match answer {
        Err(NotWritten::Trouble(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_story_is_a_file_that_is_there_as_soon_as_it_has_a_text() {
    let project = project();
    let empty = stories::read(project.path(), "forecast").expect("story");
    assert_eq!((&empty.text[..], &empty.version[..]), ("", ""));
    assert_eq!(empty.file, "stories/forecast.md");
    assert!(
        !project.path().join("stories").exists(),
        "looking makes nothing"
    );

    let first = write(&project, "Every *weekday*.\n", "").expect("written");
    assert_eq!(
        file(&project, "forecast.md").as_deref(),
        Some("Every *weekday*.\n")
    );
    let second = write(&project, "Every day.\n", &first).expect("written");
    let now = stories::read(project.path(), "forecast").expect("story");
    assert_eq!((&now.text[..], &now.version), ("Every day.\n", &second));

    // Nothing is left behind when the text is gone.
    let none = write(&project, " \n", &second).expect("written");
    assert_eq!(none, "");
    assert!(!project.path().join("stories").exists());
}

#[test]
fn what_somebody_else_wrote_is_never_lost() {
    let project = project();
    let version = write(&project, "One.", "").expect("written");
    put(&project, "forecast.md", "Two.");
    for text in ["Three.", ""] {
        match write(&project, text, &version) {
            Err(NotWritten::Changed(now)) => assert_eq!(now.text, "Two."),
            other => panic!("{other:?}"),
        }
    }
    // Somebody began to write while there was none.
    assert!(matches!(
        write(&project, "Three.", ""),
        Err(NotWritten::Changed(_))
    ));
    // It was deleted in the meantime.
    fs::remove_file(project.path().join("stories/forecast.md")).expect("delete");
    match write(&project, "Three.", &version) {
        Err(NotWritten::Changed(now)) => assert_eq!((&now.text[..], &now.version[..]), ("", "")),
        other => panic!("{other:?}"),
    }
    assert_eq!(file(&project, "forecast.md"), None);
}

#[test]
fn line_ends_of_windows_stay() {
    let project = project();
    put(&project, "forecast.md", "a\r\nb\r\n");
    let now = stories::read(project.path(), "forecast").expect("story");
    assert_eq!(now.text, "a\nb\n");
    write(&project, "a\nb\nc\n", &now.version).expect("written");
    assert_eq!(
        file(&project, "forecast.md").as_deref(),
        Some("a\r\nb\r\nc\r\n")
    );
}

#[test]
fn only_a_step_of_the_project_has_a_story() {
    let project = project();
    for name in ["nothing", "../cakrawala", "pictures/a", ""] {
        let read = stories::read(project.path(), name);
        assert!(read.expect_err("no step").contains("no step"), "{name}");
        let written = stories::write(project.path(), name, "a", "", None);
        assert!(trouble(written).contains("no step"), "{name}");
    }
}

#[test]
fn a_name_that_windows_keeps_gets_another_file() {
    let project = project();
    stories::write(project.path(), "aux", "Extra.", "", None).expect("written");
    assert_eq!(file(&project, "aux-.md").as_deref(), Some("Extra."));
    let beginnings = stories::beginnings(project.path());
    assert_eq!(beginnings.keys().collect::<Vec<_>>(), ["aux"]);
}

#[test]
fn letters_of_all_languages_and_emoji_are_fine_but_no_control_characters() {
    let project = project();
    // The second one is put together with a character that nobody can see.
    let text = "می\u{200c}خواهم 👨\u{200d}👩\u{200d}👧";
    let version = write(&project, text, "").expect("written");
    let bad = trouble(write(&project, "a\nb\u{1b}[2J", &version));
    assert!(bad.contains("line 2"), "{bad}");
    let long = trouble(write(&project, &"a".repeat(300 * 1024), &version));
    assert_eq!(long, "This text is too long");
    put(&project, "forecast.md", &"a".repeat(300 * 1024));
    let read = stories::read(project.path(), "forecast").expect_err("too long");
    assert!(read.contains("too long"), "{read}");
}

#[test]
fn the_board_gets_only_the_beginning() {
    let project = project();
    put(&project, "forecast.md", &"ä".repeat(5_000));
    put(&project, "sales.md", "Short.");
    put(&project, "README.md", "About this folder.");
    put(&project, "notes.txt", "No story.");
    fs::write(project.path().join("stories/aux-.md"), b"\xff\xfe").expect("write");
    let all = stories::beginnings(project.path());
    assert_eq!(all.keys().collect::<Vec<_>>(), ["aux", "forecast", "sales"]);
    let Beginning {
        text,
        version,
        trouble,
    } = &all["forecast"];
    assert!(
        text.chars().count() < 1_500 && text.starts_with("ää"),
        "{}",
        text.len()
    );
    assert!(trouble.is_none());
    let whole = stories::read(project.path(), "forecast").expect("story");
    assert_eq!(version, &whole.version, "of all of it");
    assert_eq!(all["sales"].text, "Short.");
    let trouble = all["aux"].trouble.as_deref().expect("trouble");
    assert!(trouble.contains("no text"), "{trouble}");
}

#[test]
fn a_new_name_of_a_step_takes_its_story_along() {
    let cases =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stories.json"));
    let cases: serde_json::Value = serde_json::from_str(&cases.expect("cases")).expect("json");
    for case in cases.as_array().expect("list") {
        let text = case["text"].as_str().expect("text");
        let project = project();
        put(&project, "forecast.md", text);
        put(&project, "sales.md", text);
        stories::rename(project.path(), "forecast", "plan").expect("renamed");
        assert_eq!(file(&project, "forecast.md"), None);
        for name in ["plan.md", "sales.md"] {
            assert_eq!(
                file(&project, name).as_deref(),
                case["renamed"].as_str(),
                "{text}"
            );
        }
    }
}

#[test]
fn a_strange_story_keeps_nobody_waiting() {
    let project = project();
    let start = std::time::Instant::now();
    for (at, odd) in [
        "$a ",
        "`a ``b ",
        "a](b ",
        "{a ",
        "$$\n$$\n",
        "```\n```\n",
        "![](  ",
        "https://a. ",
    ]
    .iter()
    .enumerate()
    {
        put(
            &project,
            &format!("s{at}.md"),
            &odd.repeat(200_000 / odd.len()),
        );
    }
    // The same with an end, but a far one.
    put(&project, "far.md", &format!("{}}}", "{".repeat(200_000)));
    stories::rename(project.path(), "forecast", "plan").expect("renamed");
    let took = start.elapsed();
    assert!(took.as_secs() < 10, "{took:?}");
}

#[test]
fn cards_in_a_story_go_along_too() {
    let card = "```card\n# mine\nacross = \"date\" # when\ndraw = [\n  { line = \"cups\", from = \"forecast.cups\" },\n]\n```\n";
    let project = project();
    put(
        &project,
        "sales.md",
        &format!("{card}```card\nvalue = {{\n```\n"),
    );
    stories::rename(project.path(), "forecast", "plan").expect("renamed");
    let new = format!("{card}```card\nvalue = {{\n```\n").replace("forecast", "plan");
    assert_eq!(file(&project, "sales.md"), Some(new));
}

#[test]
fn a_story_that_is_there_already_is_not_replaced() {
    let project = project();
    put(&project, "forecast.md", "Old.");
    put(
        &project,
        "plan.md",
        "Of a step that was deleted. {forecast}",
    );
    let trouble = stories::rename(project.path(), "forecast", "plan").expect_err("refused");
    assert!(trouble.contains("stories/plan.md"), "{trouble}");
    assert_eq!(file(&project, "forecast.md").as_deref(), Some("Old."));
    let other = file(&project, "plan.md").expect("there");
    assert_eq!(other, "Of a step that was deleted. {plan}");
}

#[test]
fn a_new_name_is_only_free_if_no_other_story_has_it() {
    let project = project();
    let may = || stories::may_rename(project.path(), "forecast", "plan");
    put(&project, "plan.md", "Of a step that was deleted.");
    may().expect("this story has a step again");
    put(&project, "forecast.md", "Old.");
    let trouble = may().expect_err("refused");
    assert!(trouble.contains("`stories/plan.md`"), "{trouble}");
    fs::remove_file(project.path().join("stories/plan.md")).expect("remove");
    may().expect("free");
}

#[test]
fn a_mark_that_some_programs_put_in_front_is_no_part_of_a_story() {
    let project = project();
    put(
        &project,
        "forecast.md",
        "\u{feff}```card\nvalue = \"forecast\"\n```\n{forecast}",
    );
    let story = stories::read(project.path(), "forecast").expect("story");
    assert!(story.text.starts_with("```card"));
    write(&project, "# Mine", &story.version).expect("written");
    put(
        &project,
        "sales.md",
        "\u{feff}```card\nvalue = \"forecast\"\n```\n{forecast}",
    );
    stories::rename(project.path(), "forecast", "plan").expect("renamed");
    let sales = file(&project, "sales.md").expect("there");
    assert_eq!(sales, "```card\nvalue = \"plan\"\n```\n{plan}");
}

#[test]
fn very_many_stories_are_not_all_read() {
    let project = project();
    let long = "a".repeat(250 * 1024);
    for at in 0..1_100 {
        let text = if at < 80 { &long[..] } else { "short" };
        put(&project, &format!("s{at:04}.md"), text);
    }
    let all = stories::beginnings(project.path());
    assert_eq!(all.len(), 1_000);
    assert_eq!(all["s0000"].trouble, None);
    let trouble = all["s0999"].trouble.as_deref().expect("too much");
    assert!(trouble.contains("16 MB"), "{trouble}");
}

#[test]
fn a_name_that_is_a_path_moves_nothing() {
    let project = project();
    put(&project, "sales.md", "a");
    fs::write(project.path().join("victim.md"), "mine").expect("write");
    for (old, new) in [("../victim", "b"), ("sales", "../b"), ("", "b")] {
        stories::rename(project.path(), old, new).expect_err("refused");
    }
    assert!(project.path().join("victim.md").exists());
    assert_eq!(file(&project, "sales.md").as_deref(), Some("a"));
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

#[test]
fn a_picture_is_saved_once_for_each_time() {
    let project = project();
    let save = |bytes: &[u8]| stories::save_picture(project.path(), "forecast", bytes);
    assert_eq!(save(PNG).as_deref(), Ok("pictures/forecast-1.png"));
    assert_eq!(save(PNG).as_deref(), Ok("pictures/forecast-2.png"));
    assert_eq!(
        save(b"GIF89arest").as_deref(),
        Ok("pictures/forecast-3.gif")
    );
    assert_eq!(
        save(b"\xff\xd8\xffrest").as_deref(),
        Ok("pictures/forecast-4.jpg")
    );
    assert_eq!(
        save(b"RIFF1234WEBPrest").as_deref(),
        Ok("pictures/forecast-5.webp")
    );
    let (path, kind) = stories::picture(project.path(), "forecast-1.png").expect("there");
    assert_eq!(
        (fs::read(path).expect("bytes"), kind),
        (PNG.to_vec(), "png")
    );

    for no in [&b"<svg onload='x'/>"[..], b"<html>", b""] {
        let trouble = save(no).expect_err("no picture");
        assert!(trouble.contains("PNG"), "{trouble}");
    }
    let nobody = stories::save_picture(project.path(), "../x", PNG);
    assert!(nobody.expect_err("no step").contains("no step"));
}

#[test]
fn only_pictures_of_the_stories_are_shown() {
    let project = project();
    fs::create_dir_all(project.path().join("stories/pictures/deep")).expect("create");
    fs::write(project.path().join("outside.png"), PNG).expect("write");
    let pictures = project.path().join("stories/pictures");
    fs::write(pictures.join("My photo.PNG"), PNG).expect("write");
    fs::write(pictures.join("fake.png"), "<script>").expect("write");
    fs::write(pictures.join(".hidden.png"), PNG).expect("write");
    fs::write(pictures.join("deep/a.png"), PNG).expect("write");
    let picture = |name: &str| stories::picture(project.path(), name);
    assert!(picture("My photo.PNG").is_ok());
    let huge = fs::File::create(pictures.join("huge.png")).expect("create");
    std::io::Write::write_all(&mut &huge, PNG).expect("write");
    huge.set_len(cakrawala_engine::images::LARGEST as u64 + 1)
        .expect("longer");
    let trouble = picture("huge.png").expect_err("too large");
    assert!(trouble.contains("20 MB"), "{trouble}");
    for name in [
        "fake.png",
        ".hidden.png",
        "deep",
        "deep/a.png",
        "../../outside.png",
        "..\\..\\outside.png",
        "gone.png",
        "",
        ".",
        "nul.png",
        "a:b.png",
    ] {
        assert!(picture(name).is_err(), "{name}");
    }
}

#[cfg(unix)]
#[test]
fn nothing_behind_a_link_is_read_or_changed() {
    use std::os::unix::fs::symlink;

    let elsewhere = tempfile::tempdir().expect("folder");
    fs::write(elsewhere.path().join("forecast.md"), "Secret.").expect("write");
    fs::write(elsewhere.path().join("a.png"), PNG).expect("write");
    let unchanged = || {
        let text = fs::read_to_string(elsewhere.path().join("forecast.md"));
        assert_eq!(text.expect("text"), "Secret.");
        assert_eq!(fs::read_dir(elsewhere.path()).expect("folder").count(), 2);
    };

    // The folder.
    let project = project();
    symlink(elsewhere.path(), project.path().join("stories")).expect("link");
    assert!(stories::read(project.path(), "forecast").is_err());
    trouble(write(&project, "a", ""));
    assert!(stories::save_picture(project.path(), "forecast", PNG).is_err());
    assert!(stories::beginnings(project.path()).is_empty());
    assert!(stories::rename(project.path(), "forecast", "plan").is_err());
    unchanged();

    // A file in it, and the folder of the pictures.
    fs::remove_file(project.path().join("stories")).expect("delete");
    fs::create_dir(project.path().join("stories")).expect("create");
    let link = project.path().join("stories/forecast.md");
    symlink(elsewhere.path().join("forecast.md"), link).expect("link");
    symlink(elsewhere.path(), project.path().join("stories/pictures")).expect("link");
    assert!(stories::read(project.path(), "forecast").is_err());
    trouble(write(&project, "a", ""));
    assert!(stories::picture(project.path(), "a.png").is_err());
    assert!(stories::save_picture(project.path(), "forecast", PNG).is_err());
    let beginning = &stories::beginnings(project.path())["forecast"];
    assert!(beginning.text.is_empty() && beginning.trouble.is_some());
    unchanged();
}

#[test]
fn a_card_in_a_story_is_written_like_one_in_a_view() {
    let old = "# mine\nvalue = \"forecast.busiest\" # the day\n";
    let card = views::card(old, None);
    assert_eq!(card.mistake, None);
    let shows = Shows {
        note: Some("will be busy".to_owned()),
        ..card.shows
    };
    let new = views::write_card(old, &shows, None).expect("written");
    assert_eq!(
        new,
        "# mine\nvalue = \"forecast.busiest\" # the day\nnote = \"will be busy\"\n"
    );

    let bad = views::card("title = \"A\"\n\ndraw = 3\n", None);
    assert_eq!(bad.mistake.expect("mistake").line, Some(3));
    // As it is written in a view, where a file has several cards.
    let show = "show = { part = \"bar_chart\", from = \"daily\", across = \"day\" }\n";
    let bad = views::card(&format!("{show}[card.style]\nheight = 200\n"), None);
    let mistake = bad.mistake.expect("a mistake");
    assert_eq!(mistake.line, Some(2));
    assert_eq!(
        mistake.message,
        "this is one card already, so leave `card` out. Write `[style]` instead of `[card.style]`"
    );
    let good = views::card(&format!("{show}[style]\nheight = 200\n"), None);
    assert_eq!(good.mistake, None);
    let bad = views::card("title = \n", None);
    assert_eq!(bad.mistake.expect("mistake").line, Some(1));
    let bad = views::write_card("", &Shows::default(), None);
    assert!(bad.is_err(), "a card with nothing on it");

    let layer = views::Layer {
        way: Way::Line,
        columns: vec!["cups".to_owned()],
        from: "daily".to_owned(),
        name: None,
        colour: None,
        line: 0,
    };
    let shows = Shows {
        across: Some("date".to_owned()),
        draw: vec![layer],
        ..Shows::default()
    };
    let new = views::write_card("", &shows, None).expect("written");
    assert_eq!(views::card(&new, None).mistake, None, "{new}");
}
