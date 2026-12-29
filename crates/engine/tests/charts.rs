//! Charts of the canvas: reading the files in `charts/`, and changing them from the board.

use std::collections::BTreeMap;
use std::fs;

use cakrawala_engine::command::Type;
use cakrawala_engine::project;
use cakrawala_engine::views::charts::{self, Change};
use cakrawala_engine::views::{self, Results, View};
use serde_json::{Value, json};
use tempfile::TempDir;

const MINUTES: &str = "# For Ana
title = \"Minutes per visit\"
show = { part = \"histogram\", from = \"visits\", of = \"minutes\" } # all of them
";

fn results() -> Results {
    let output = || BTreeMap::from([("output".to_owned(), Type::Table)]);
    ["visits", "daily"]
        .map(|step| (step.to_owned(), output()))
        .into()
}

fn project(files: &[(&str, &str)]) -> TempDir {
    let project = tempfile::tempdir().expect("folder");
    fs::create_dir(project.path().join("charts")).expect("create");
    for (file, text) in files {
        fs::write(project.path().join("charts").join(file), text).expect("write");
    }
    project
}

fn all(project: &TempDir) -> Vec<View> {
    charts::all(project.path(), Some(&results()))
}

fn text(project: &TempDir, name: &str) -> String {
    fs::read_to_string(project.path().join(format!("charts/{name}.toml"))).expect("text")
}

/// Does it with the version that is there now.
fn change(project: &TempDir, mut what: Value) -> Result<String, String> {
    if let Some(chart) = what.get("chart").and_then(Value::as_str)
        && what.get("version").is_none()
    {
        let is_it = |one: &View| one.name == chart;
        let version = all(project).into_iter().find(is_it).map(|one| one.version);
        what["version"] = json!(version.unwrap_or_default());
    }
    let what: Change = serde_json::from_value(what).expect("a change");
    charts::change(project.path(), &what, Some(&results()))
}

fn bars(from: &str) -> Value {
    let settings = json!({ "from": from, "across": "day", "of": "cups" });
    json!({ "show": { "part": "bar_chart", "settings": settings } })
}

/// The message about one that is not right.
fn mistake(project: &TempDir, name: &str) -> String {
    let chart = all(project).into_iter().find(|one| one.name == name);
    let chart = chart.expect("the chart");
    let card = chart.cards.into_iter().next().and_then(|card| card.mistake);
    chart.mistake.or(card).expect("a mistake").message
}

#[test]
fn a_chart_is_a_view_with_one_card() {
    let project = project(&[("minutes.toml", MINUTES), ("README.md", "no chart")]);
    let charts = all(&project);
    assert_eq!(charts.len(), 1);
    let [card] = &charts[0].cards[..] else {
        panic!("one card");
    };
    assert_eq!(
        (&charts[0].name[..], &charts[0].mistake),
        ("minutes", &None)
    );
    assert_eq!(card.mistake, None);
    assert_eq!(card.shows.title.as_deref(), Some("Minutes per visit"));
    assert_eq!(card.shows.results(), ["visits"]);
    assert_eq!(charts::placed(project.path()), ["minutes"]);
}

#[test]
fn one_result_can_have_many_charts_and_each_gets_a_file() {
    let project = tempfile::tempdir().expect("folder");
    assert_eq!(all(&project), []);
    let add = |shows: Value| change(&project, json!({ "do": "add", "shows": shows }));
    assert_eq!(add(bars("visits")).as_deref(), Ok("bar_chart"));
    assert_eq!(add(bars("visits")).as_deref(), Ok("bar_chart_2"));
    let titled = |title: &str| {
        let mut shows = bars("daily");
        shows["title"] = json!(title);
        add(shows)
    };
    assert_eq!(titled("../Cups per day").as_deref(), Ok("cups_per_day"));
    // Its name also names the file with its place.
    assert_eq!(titled("2026").as_deref(), Ok("chart_2026"));
    assert_eq!(titled("con").as_deref(), Ok("con_chart"));
    assert_eq!(all(&project).len(), 5);
    assert_eq!(
        text(&project, "bar_chart"),
        "show = { part = \"bar_chart\", from = \"visits\", across = \"day\", of = \"cups\" }\n"
    );
    // What nobody could draw is not written.
    let why = add(bars("visit")).expect_err("refused");
    assert_eq!(why, "There is no step `visit`. Did you mean `visits`?");
    add(json!({})).expect_err("nothing is on it");
    assert_eq!(all(&project).len(), 5);
}

#[test]
fn another_chart_leaves_the_rest_of_the_file_as_it_was() {
    let project = project(&[("minutes.toml", MINUTES)]);
    let mut shows = bars("visits");
    shows["title"] = json!("Minutes per visit");
    let set = json!({ "do": "set", "chart": "minutes", "shows": shows });
    let old = all(&project).remove(0).version;
    assert_eq!(change(&project, set.clone()).as_deref(), Ok("minutes"));
    let now = text(&project, "minutes");
    assert!(
        now.starts_with("# For Ana\ntitle = \"Minutes per visit\"\n"),
        "{now}"
    );
    assert!(
        now.contains("part = \"bar_chart\"") && now.ends_with("# all of them\n"),
        "{now}"
    );
    // Somebody else still has the old one.
    let late = json!({ "do": "set", "chart": "minutes", "version": old, "shows": bars("daily") });
    let why = change(&project, late).expect_err("refused");
    assert!(why.starts_with("Somebody changed this chart"), "{why}");
    let late = json!({ "do": "delete", "chart": "minutes", "version": old });
    change(&project, late).expect_err("refused");
    assert_eq!(text(&project, "minutes"), now);

    let delete = json!({ "do": "delete", "chart": "minutes" });
    assert_eq!(change(&project, delete.clone()).as_deref(), Ok("minutes"));
    assert!(!project.path().join("charts").exists());
    assert_eq!(
        change(&project, delete).expect_err("gone"),
        "This chart is not there any more"
    );
}

#[test]
fn only_a_chart_that_was_listed_is_changed() {
    let project = project(&[("minutes.toml", MINUTES)]);
    fs::write(project.path().join("cakrawala.toml"), "").expect("write");
    for name in [
        "../cakrawala",
        "../charts/minutes",
        "",
        "minutes.toml",
        "chart-minutes",
    ] {
        for what in ["set", "delete"] {
            let mut what = json!({ "do": what, "chart": name, "version": "" });
            if what["do"] == "set" {
                what["shows"] = bars("visits");
            }
            change(&project, what).expect_err(name);
        }
    }
    assert_eq!(text(&project, "minutes"), MINUTES);
    assert!(project.path().join("cakrawala.toml").exists());
}

#[test]
fn what_is_wrong_is_said_with_its_file_and_line() {
    let project = project(&[
        ("good.toml", MINUTES),
        (
            "lost.toml",
            "title = \"a\"\nshow = { part = \"histogram\", from = \"visit\", of = \"minutes\" }\n",
        ),
        ("merged.toml", "title = \"a\"\n<<<<<<< ours\n"),
        ("Two words.toml", MINUTES),
        (
            "view.toml",
            "title = \"a\"\n\n[[card]]\ntable = \"visits\"\n",
        ),
    ]);
    assert!(mistake(&project, "lost").contains("no step `visit`"));
    assert!(mistake(&project, "merged").contains("not merged"));
    assert!(mistake(&project, "Two words").contains("small letters"));
    assert!(mistake(&project, "view").contains("one card already"));
    assert!(!charts::placed(project.path()).contains(&"Two words".to_owned()));
    let found = views::problems(
        project.path(),
        &charts::all(project.path(), Some(&results())),
    );
    let found: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found[1].starts_with("charts/lost.toml:2: there is no step `visit`"),
        "{found:?}"
    );
}

#[test]
fn charts_go_along_when_a_step_gets_another_name() {
    let broken = "title = \"a\"\nshow = \"visits\"\n";
    let project = project(&[("minutes.toml", MINUTES), ("broken.toml", broken)]);
    charts::rename(project.path(), "visits", "stays").expect("renamed");
    assert_eq!(
        text(&project, "minutes"),
        MINUTES.replace("\"visits\"", "\"stays\"")
    );
    assert_eq!(text(&project, "broken"), broken);
}

#[cfg(unix)]
#[test]
fn nothing_behind_a_link_is_read_or_written() {
    use std::os::unix::fs::symlink;
    let outside = tempfile::tempdir().expect("folder");
    let far = outside.path().join("minutes.toml");
    fs::write(&far, MINUTES).expect("write");
    let one = project(&[]);
    symlink(&far, one.path().join("charts/minutes.toml")).expect("link");
    assert_eq!(mistake(&one, "minutes"), "this is no plain file");
    assert!(charts::placed(one.path()).is_empty());

    let folder = tempfile::tempdir().expect("folder");
    symlink(outside.path(), folder.path().join("charts")).expect("link");
    assert_eq!(
        mistake(&folder, "charts"),
        "this folder is a link to elsewhere"
    );
    assert!(charts::placed(folder.path()).is_empty());
    for project in [&one, &folder] {
        let set = json!({ "do": "set", "chart": "minutes", "shows": bars("visits") });
        change(project, set).expect_err("refused");
        change(project, json!({ "do": "delete", "chart": "minutes" })).expect_err("refused");
        charts::rename(project.path(), "visits", "stays").expect("nothing to do");
    }
    change(&folder, json!({ "do": "add", "shows": bars("visits") })).expect_err("refused");
    assert_eq!(fs::read_to_string(&far).expect("read"), MINUTES);
    assert_eq!(fs::read_dir(outside.path()).expect("folder").count(), 1);
}

/// Inside another step, one has no result that a chart could show.
#[test]
fn a_chart_lets_its_step_keep_a_result() {
    let folder = tempfile::tempdir().expect("folder");
    let write = |file: &str, text: &str| fs::write(folder.path().join(file), text).expect("write");
    write("visits.csv", "day,minutes\nMon,3\n");
    write("daily.sql", "SELECT day, minutes FROM visits");
    write("long.sql", "SELECT * FROM daily WHERE minutes > 2");
    write(
        "cakrawala.toml",
        "[project]\nname = \"visits\"\nformat = 1\n
[nodes.visits]\ndata = \"visits.csv\"\n
[nodes.daily]\ncode = \"daily.sql\"\ninputs = [\"visits\"]\n
[nodes.long]\ncode = \"long.sql\"\ninputs = [\"daily\"]\n",
    );
    let load = || project::load(folder.path()).expect("a project");
    let before = load();
    assert_eq!(before.runs_inside("daily"), ["long"]);
    assert!(!before.is_older_than_charts());

    fs::create_dir(folder.path().join("charts")).expect("create");
    // Nobody reads `long`, so it has a result anyway.
    write("charts/long.toml", "table = \"long\"\n");
    assert!(!before.is_older_than_charts());
    write("charts/daily.toml", "table = \"daily.output\"\n");
    assert!(before.is_older_than_charts());
    let with = load();
    assert!(with.runs_inside("daily").is_empty());
    assert!(!with.is_older_than_charts());

    // One that cannot be read draws nothing.
    write("charts/daily.toml", "table = ");
    assert!(with.is_older_than_charts());
    assert_eq!(load().runs_inside("daily"), ["long"]);
}
