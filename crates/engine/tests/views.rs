//! Views: reading the files that people write, and changing them from the board.

use std::collections::BTreeMap;
use std::fs;

use cakrawala_engine::command::Type;
use cakrawala_engine::views::{self, Change, Results, View};
use serde_json::{Value, json};
use tempfile::TempDir;

const WEEK: &str = "# For the Monday meeting
title = \"This week\"

[[card]]
title = \"Next week\" # short
value = \"forecast.busiest\"
note = \"will be the busiest day\"
across = \"date\"
draw = [
  { line = \"cups\", from = \"daily\", name = \"Sold\" },
  { band = [\"low\", \"high\"], from = \"forecast.cups\", colour = \"orange\" },
]

# What to buy
[[card]]
table = \"shopping\"
rows = 5
";

fn results() -> Results {
    let of = |all: &[(&str, Type)]| -> BTreeMap<String, Type> {
        let all = all.iter().cloned();
        all.map(|(name, kind)| (name.to_owned(), kind)).collect()
    };
    let steps = [
        ("daily", of(&[("output", Type::Table)])),
        ("shopping", of(&[("output", Type::Table)])),
        (
            "forecast",
            of(&[
                ("cups", Type::File("parquet".to_owned())),
                ("busiest", Type::Value),
            ]),
        ),
        ("draw", of(&[("picture", Type::File("png".to_owned()))])),
        ("style", of(&[("look", Type::File("json".to_owned()))])),
        ("clean", BTreeMap::new()),
    ];
    let steps = steps.into_iter();
    steps.map(|(name, all)| (name.to_owned(), all)).collect()
}

fn project(files: &[(&str, &str)]) -> TempDir {
    let project = tempfile::tempdir().expect("folder");
    fs::create_dir(project.path().join("views")).expect("create");
    for (file, text) in files {
        fs::write(project.path().join("views").join(file), text).expect("write");
    }
    project
}

fn all(project: &TempDir) -> Vec<View> {
    views::all(project.path(), Some(&results()))
}

fn one(text: &str) -> View {
    let project = project(&[("week.toml", text)]);
    all(&project).remove(0)
}

fn week(project: &TempDir) -> String {
    fs::read_to_string(project.path().join("views/week.toml")).expect("text")
}

/// Does it with the version that is there now.
fn change(project: &TempDir, mut what: Value) -> Result<String, String> {
    if let Some(view) = what.get("view").and_then(Value::as_str)
        && what["do"] != "add_card"
        && what.get("version").is_none()
    {
        let is_it = |one: &View| one.name == view;
        let version = all(project).into_iter().find(is_it).map(|one| one.version);
        what["version"] = json!(version.unwrap_or_default());
    }
    let what: Change = serde_json::from_value(what).expect("a change");
    views::change(project.path(), &what, Some(&results()))
}

#[test]
fn a_view_is_read_with_the_place_of_each_card() {
    let view = one(WEEK);
    assert_eq!(view.name, "week");
    assert_eq!(view.title.as_deref(), Some("This week"));
    assert_eq!(view.mistake, None);
    let cards = serde_json::to_value(&view.cards).expect("json");
    assert_eq!(
        cards,
        json!([
            {
                "line": 4, "mistake": null, "title": "Next week", "value": "forecast.busiest",
                "note": "will be the busiest day", "across": "date",
                "draw": [
                    { "way": "line", "columns": ["cups"], "from": "daily", "name": "Sold",
                      "colour": null, "line": 10 },
                    { "way": "band", "columns": ["low", "high"], "from": "forecast.cups",
                      "name": null, "colour": "orange", "line": 11 },
                ],
                "show": null, "style": null, "picture": null, "table": null, "rows": null, "text": null,
            },
            {
                "line": 15, "mistake": null, "title": null, "value": null, "note": null,
                "across": null, "draw": [], "show": null, "style": null, "picture": null, "table": "shopping", "rows": 5,
                "text": null,
            },
        ])
    );
}

#[test]
fn a_mistake_says_its_line_and_leaves_the_other_cards_alone() {
    let mistake = |card: &str| {
        let view = one(&format!(
            "title = \"T\"\n\n[[card]]\n{card}\n\n[[card]]\ntext = \"a\"\n"
        ));
        assert_eq!(view.mistake, None, "{card}");
        assert_eq!(view.cards.len(), 2, "{card}");
        assert_eq!(view.cards[1].mistake, None, "{card}");
        let mistake = view.cards[0].mistake.clone();
        let mistake = mistake.unwrap_or_else(|| panic!("no mistake: {card}"));
        (mistake.line.expect("a line"), mistake.message)
    };
    for (card, line, message) in [
        (
            "titel = \"a\"",
            4,
            "a card has no `titel`. Did you mean `title`?",
        ),
        (
            "size = 3",
            4,
            "a card has no `size`. It can have `title`, `value`, `note`, `across`, `draw`, \
             `show`, `picture`, `table`, `rows`, `text` and `style`.",
        ),
        ("title = 3", 4, "`title` must be text in quotes"),
        ("text = \" \"", 4, "`text` is empty"),
        (
            "title = \"a\"",
            3,
            "this card is empty. Give it a `value`, `draw`, `show`, `picture`, `table` or `text`",
        ),
        (
            "\nvalue = \"forcast.busiest\"",
            5,
            "there is no step `forcast`. Did you mean `forecast.busiest`?",
        ),
        (
            "value = \"forecast.busy\"",
            4,
            "`forecast` gives no result `busy`",
        ),
        (
            "table = \"forecast\"",
            4,
            "`forecast` gives several results. Name one of `forecast.busiest` and `forecast.cups`",
        ),
        ("table = \"clean\"", 4, "`clean` gives no result"),
        (
            "table = \"daily\"\nrows = 0",
            5,
            "`rows` must be a number from 1 to 100",
        ),
        (
            "draw = [{ line = \"a\", from = \"daily\" }]",
            4,
            "a chart needs `across`, the column that goes from left to right",
        ),
        (
            "across = \"a\"\ndraw = \"b\"",
            5,
            "`draw` must be a list, like `[{ line = \"cups\", from = \"daily\" }]`",
        ),
        (
            "across = \"a\"\ndraw = [\n  { line = \"a\", bars = \"b\", from = \"daily\" },\n]",
            6,
            "each layer needs one of `line`, `bars`, `points` and `band`",
        ),
        (
            "across = \"a\"\ndraw = [\n  { line = \"a\" },\n]",
            6,
            "each layer needs `from`, the result that has its numbers",
        ),
        (
            "across = \"a\"\ndraw = [{ band = \"a\", from = \"daily\" }]",
            5,
            "`band` needs two columns, like `[\"low\", \"high\"]`",
        ),
        (
            "across = \"a\"\ndraw = [\n  { line = \"a\", from = \"daily\", colour = \"red\" },\n]",
            6,
            "there is no colour `red` here. Use `blue`, `orange`, `teal`, `purple` and `grey`",
        ),
    ] {
        assert_eq!(mistake(card), (line, message.to_owned()), "{card}");
    }
    let (_, message) = mistake("picture = \"daily\"");
    assert!(message.ends_with("and this needs a picture"), "{message}");
}

const PART: &str = "[[card]]
title = \"How long people stay\"
# More bars than usual
show = { part = \"histogram\", from = \"daily\", of = \"minutes\", bins = 40 } # by day
";

#[test]
fn a_ready_made_part_is_read_with_its_settings() {
    let view = one(PART);
    assert_eq!(view.cards[0].mistake, None);
    assert_eq!(
        serde_json::to_value(&view.cards[0].shows.show).expect("json"),
        json!({
            "part": "histogram", "line": 4,
            "settings": { "from": "daily", "of": "minutes", "bins": 40.0 },
        })
    );
    // The same with a table of its own.
    let text = "[[card]]\n[card.show]\npart = \"histogram\"\nfrom = \"daily\"\nof = \"minutes\"\n";
    let view = one(text);
    assert_eq!(view.cards[0].mistake, None);
    assert!(view.cards[0].shows.show.is_some());
}

#[test]
fn a_mistake_in_a_ready_made_part_says_its_line() {
    let mistake = |card: &str| {
        let view = one(&format!("title = \"A\"\n\n[[card]]\n{card}\n"));
        let mistake = view.cards[0].mistake.clone().expect(card);
        (mistake.line, mistake.message)
    };
    let like = "show = { part = \"histogram\", from = \"visits\", of = \"minutes\" }";
    for (card, message) in [
        (
            "show = \"histogram\"",
            format!("`show` must name a part, like `{like}`"),
        ),
        (
            "show = { from = \"daily\" }",
            format!("`show` must name a part, like `{like}`"),
        ),
        (
            "show = { part = \"histogramm\" }",
            "there is no part `histogramm`. Did you mean `histogram`?".to_owned(),
        ),
        (
            "show = { part = \"cake\" }",
            "there is no part `cake`. `cakrawala parts` lists all of them".to_owned(),
        ),
        (
            "show = { part = \"histogram\", from = \"daily\" }",
            "`histogram` needs `of`, the column with the numbers".to_owned(),
        ),
        (
            "show = { part = \"histogram\", from = \"daily\", of = \"a\", bin = 3 }",
            "`histogram` has no `bin`. It can have `part`, `from`, `of` and `bins`.".to_owned(),
        ),
        (
            "show = { part = \"histogram\", from = \"daily\", of = \"a\", bins = 0 }",
            "`bins` must be a whole number from 1 to 200".to_owned(),
        ),
        (
            "show = { part = \"histogram\", from = \"daily\", of = [\"a\"] }",
            "`of` must be the name of a column, in quotes".to_owned(),
        ),
        (
            "show = { part = \"confusion_matrix\", from = \"daily\", truth = \"a\", predicted = \"b\", \
             share = \"rows\" }",
            "`share` must be `\"row\"`, `\"column\"` or `\"all\"`".to_owned(),
        ),
        (
            "show = { part = \"histogram\", from = \"dayly\", of = \"a\" }",
            "there is no step `dayly`. Did you mean `daily`?".to_owned(),
        ),
    ] {
        assert_eq!(mistake(card), (Some(4), message), "{card}");
    }
    let (_, message) =
        mistake("show = { part = \"histogram\", from = \"draw.picture\", of = \"a\" }");
    assert!(message.ends_with("and this needs a table"), "{message}");
    let both = "across = \"a\"\ndraw = [{ line = \"a\", from = \"daily\" }]\n";
    let (line, message) = mistake(&format!("{both}{like}").replace("visits", "daily"));
    assert_eq!(line, Some(6));
    assert!(
        message.starts_with("a card has either `draw` or `show`"),
        "{message}"
    );
}

#[test]
fn a_changed_part_keeps_the_comments_beside_it() {
    let project = project(&[("week.toml", PART)]);
    let mut card = serde_json::to_value(&all(&project)[0].cards[0].shows).expect("json");
    let set = |card: &Value| {
        let what = json!({ "do": "set_card", "view": "week", "at": 0, "shows": card });
        change(&project, what).expect("changed");
        week(&project)
    };
    assert_eq!(set(&card), PART);
    card["show"]["settings"]["bins"] = json!(12);
    let fewer = PART.replace("40", "12");
    assert_eq!(set(&card), fewer);
    let settings = card["show"]["settings"].as_object_mut().expect("settings");
    settings.remove("bins");
    let without = PART.replace(", bins = 40", "");
    assert_eq!(set(&card), without);
    card["show"]["settings"]["bins"] = json!(40);
    assert_eq!(set(&card), PART);
    card["show"] = json!({
        "part": "confusion_matrix",
        "settings": { "predicted": "guess", "from": "daily", "truth": "drink" },
    });
    let other = "{ part = \"confusion_matrix\", from = \"daily\", truth = \"drink\", predicted = \"guess\" }";
    let new = set(&card);
    assert!(new.contains(&format!("show = {other} # by day")), "{new}");
    // What the file would not take is not written.
    card["show"]["settings"]["truth"] = json!(3);
    let what = json!({ "do": "set_card", "view": "week", "at": 0, "shows": card });
    let why = change(&project, what).expect_err("no column");
    assert!(
        why.contains("`truth` must be the name of a column"),
        "{why}"
    );
    assert_eq!(week(&project), new);
}

#[test]
fn a_part_goes_along_when_its_step_gets_another_name() {
    let project = project(&[("week.toml", PART)]);
    views::rename(project.path(), "daily", "days").expect("renamed");
    assert_eq!(week(&project), PART.replace("\"daily\"", "\"days\""));
}

const STYLED: &str = "[[card]]
title = \"How long people wait\"
show = { part = \"bar_chart\", from = \"daily\", across = \"day\" }
[card.style] # as in the shop
colours.Sat = \"orange\" # the busy one
up = { to = 8, name = \"minutes\" }
# Agreed in May
lines = [
  { at = 5, name = \"goal\" },
]

[[card]]
text = \"Next\"
";

fn set_first(project: &TempDir, card: &Value) -> String {
    let what = json!({ "do": "set_card", "view": "week", "at": 0, "shows": card });
    change(project, what).expect("changed");
    week(project)
}

#[test]
fn a_look_is_read_and_only_what_is_different_is_written() {
    let project = project(&[("week.toml", STYLED)]);
    let first = all(&project)[0].cards[0].clone();
    assert_eq!(first.mistake, None);
    let mut card = serde_json::to_value(&first.shows).expect("json");
    let look = json!({
        "colours": { "Sat": "orange" },
        "up": { "to": 8, "name": "minutes" },
        "lines": [{ "at": 5, "name": "goal" }],
    });
    assert_eq!(card["style"], look);
    assert_eq!(set_first(&project, &card), STYLED);
    card["note"] = json!("minutes");
    card["style"]["colours"]["Sun"] = json!("#c58af9");
    card["style"]["up"]["to"] = json!(9.5);
    let now = set_first(&project, &card);
    let wanted = STYLED
        .replace("day\" }\n", "day\" }\nnote = \"minutes\"\n")
        .replace("to = 8", "to = 9.5")
        .replace(
            "the busy one\n",
            "the busy one\ncolours.Sun = \"#c58af9\"\n",
        );
    // A note stands above the chart in the file.
    let wanted = wanted
        .replace("note = \"minutes\"\n", "")
        .replace("show = {", "note = \"minutes\"\nshow = {");
    assert_eq!(now, wanted);
    card["style"]["colours"]
        .as_object_mut()
        .expect("table")
        .remove("Sun");
    card["style"]["up"]["to"] = json!(8);
    card["note"] = Value::Null;
    assert_eq!(set_first(&project, &card), STYLED);
    card["style"] = Value::Null;
    let none = set_first(&project, &card);
    assert!(
        !none.contains("style") && none.contains("[[card]]\ntext"),
        "{none}"
    );
    card["style"] = json!("style.look");
    let named = set_first(&project, &card);
    assert!(named.contains("style = \"style.look\"\n"), "{named}");
    card["style"] = look;
    let own = set_first(&project, &card);
    assert_eq!(
        all(&project)[0].cards[0].shows.style,
        first.shows.style,
        "{own}"
    );
    assert_eq!(
        all(&project)[0].cards[1].shows.text.as_deref(),
        Some("Next")
    );
    // What the reader would not take is not written.
    card["style"]["height"] = json!("tall");
    let what = json!({ "do": "set_card", "view": "week", "at": 0, "shows": card });
    let why = change(&project, what).expect_err("no height");
    assert!(why.contains("`height` must be a number"), "{why}");
    assert_eq!(week(&project), own);
}

#[test]
fn a_look_can_come_from_a_step() {
    let named = |style: &str| {
        format!(
            "[[card]]\nshow = {{ part = \"bar_chart\", from = \"daily\", across = \"day\" }}\nstyle = {style}\n"
        )
    };
    let project = project(&[("week.toml", &named("\"style\""))]);
    let card = all(&project)[0].cards[0].clone();
    assert_eq!(card.mistake, None);
    assert_eq!(card.shows.results(), ["style", "daily"]);
    views::rename(project.path(), "style", "looks").expect("renamed");
    assert_eq!(week(&project), named("\"looks\""));
}

#[test]
fn a_mistake_in_a_look_says_its_line() {
    let chart = "show = { part = \"bar_chart\", from = \"daily\", across = \"day\" }\n";
    let ranking = chart
        .replace("bar_chart", "horizontal_bar_chart")
        .replace("across", "by");
    let areas = "show = { part = \"area_chart\", from = \"daily\", across = \"day\", of = \"n\", by = \"kind\" }\n";
    for (card, line, message) in [
        (
            format!("{chart}[card.style]\ngrid = true\ncolours.Sat = \"pink\""),
            5,
            "`Sat` must be a colour",
        ),
        (
            format!(
                "{chart}[card.style]\ngrid = true\nlines = [\n  {{ at = 1 }},\n  {{ name = \"x\" }},\n]"
            ),
            7,
            "each of `lines` needs either `at`",
        ),
        (
            format!("{chart}[[card.style.lines]]\nat = 1\n[[card.style.lines]]\nat = \"x\""),
            6,
            "`at` must be a number",
        ),
        (
            format!("{chart}[card.style]\ncolour = \"red\""),
            4,
            "a style has no `colour`. Did you mean `colours`?",
        ),
        (
            format!("{ranking}style = {{ up = {{ to = 1 }} }}"),
            3,
            "`horizontal_bar_chart` does not take `up`. It takes `colours`, `names`, `order` and `format`",
        ),
        (
            format!("{areas}style = {{ height = 200, thick = 3 }}"),
            3,
            "`thick` changes nothing here. Areas of several groups have no lines",
        ),
        (
            format!("{chart}style = 3"),
            3,
            "`style` must be a table like",
        ),
        (
            format!("{chart}style = \"draw.picture\""),
            3,
            "`draw.picture` is a `png` file, and this needs JSON",
        ),
        (
            "text = \"x\"\nstyle = { grid = false }".to_owned(),
            3,
            "`style` is about a chart",
        ),
        (
            format!("{chart}style = {{ up = {{ to = inf }} }}"),
            3,
            "`to` must be a number",
        ),
    ] {
        let view = one(&format!("[[card]]\n{card}\n"));
        let mistake = view.cards[0].mistake.clone().expect(&card);
        assert_eq!(mistake.line, Some(line), "{card}\n{}", mistake.message);
        assert!(mistake.message.starts_with(message), "{}", mistake.message);
    }
}

#[test]
fn a_file_that_is_no_view_is_named_and_the_others_are_shown() {
    let project = project(&[
        ("a.toml", "title = \"A\"\ntitle = \"B\"\n"),
        ("b.toml", "name = \"A\"\n"),
        ("c.toml", "<<<<<<< mine\n"),
        ("d.toml", "title = \"D\"\n"),
        ("e.txt", "title = \"E\"\n"),
        (".f.toml", "title = \"F\"\n"),
    ]);
    fs::write(project.path().join("views/g.toml"), [0xff, 0xfe]).expect("write");
    let long = format!("title = \"H\"\n#{}", "h".repeat(300_000));
    fs::write(project.path().join("views/h.toml"), long).expect("write");
    let mistakes = all(&project).into_iter().map(|view| {
        let mistake = view.mistake.map(|mistake| (mistake.line, mistake.message));
        (view.name, mistake)
    });
    let mistakes: Vec<_> = mistakes.collect();
    let names: Vec<&str> = mistakes.iter().map(|(name, _)| &name[..]).collect();
    assert_eq!(names, ["a", "b", "c", "d", "g", "h"]);
    let line = |at: usize| mistakes[at].1.as_ref().map(|(line, _)| *line);
    assert_eq!(line(0), Some(Some(2)));
    assert_eq!(line(1), Some(Some(1)));
    assert_eq!(line(2), Some(Some(1)));
    assert_eq!(line(3), None);
    let message = |at: usize| mistakes[at].1.as_ref().map(|(_, message)| &message[..]);
    assert_eq!(message(4), Some("this file is no text"));
    assert_eq!(message(5), Some("this file is too long to be shown"));
}

#[test]
fn without_a_folder_there_are_no_views() {
    let empty = tempfile::tempdir().expect("folder");
    assert_eq!(all(&empty), []);
    views::rename(empty.path(), "daily", "days").expect("nothing to do");
}

#[test]
fn a_changed_card_leaves_the_rest_of_the_file_as_it_was() {
    let project = project(&[("week.toml", WEEK)]);
    let mut card = serde_json::to_value(&all(&project)[0].cards[0].shows).expect("json");
    card["note"] = json!("is the busiest");
    card["title"] = json!("The next week");
    change(
        &project,
        json!({ "do": "set_card", "view": "week", "at": 0, "shows": card }),
    )
    .expect("changed");
    let new = WEEK
        .replace("\"Next week\"", "\"The next week\"")
        .replace("will be the busiest day", "is the busiest");
    assert_eq!(week(&project), new);
    card["value"] = json!(null);
    card["text"] = json!("Each day.");
    card["draw"][1]["name"] = json!("Likely");
    card["draw"][1]["colour"] = json!(null);
    change(
        &project,
        json!({ "do": "set_card", "view": "week", "at": 0, "shows": card }),
    )
    .expect("changed");
    let new = new
        .replace("value = \"forecast.busiest\"\n", "")
        .replace(", colour = \"orange\"", ", name = \"Likely\"")
        .replace("},\n]\n", "},\n]\ntext = \"Each day.\"\n");
    assert_eq!(week(&project), new);
}

#[test]
fn comments_inside_a_chart_stay() {
    let old = "[[card]]
across = \"date\"
draw = [
  { line = \"cups\", from = \"daily\" }, # what we sold
  # the till counts these
  { bars = \"till\", from = \"daily\" }, # till
  { line = \"cups\", from = \"forecast.cups\" }, # the guess
]
";
    let project = project(&[("week.toml", old)]);
    let mut card = serde_json::to_value(&all(&project)[0].cards[0].shows).expect("json");
    let set = |card: &Value| {
        let what = json!({ "do": "set_card", "view": "week", "at": 0, "shows": card });
        change(&project, what).expect("changed");
        week(&project)
    };
    // Another name, another way to draw, and one more.
    card["draw"][0]["name"] = json!("Sold");
    card["draw"][1]["way"] = json!("points");
    let more = json!({ "way": "line", "columns": ["tea"], "from": "daily" });
    card["draw"].as_array_mut().expect("list").push(more);
    let new = old
        .replace(
            "from = \"daily\" }, # what",
            "from = \"daily\", name = \"Sold\" }, # what",
        )
        .replace("bars =", "points =")
        .replace(
            "# the guess\n",
            "# the guess\n  { line = \"tea\", from = \"daily\" },\n",
        );
    assert_eq!(set(&card), new);
    // The comments of the others stay when one goes.
    card["draw"].as_array_mut().expect("list").remove(1);
    let gone = "  # the till counts these\n  { points = \"till\", from = \"daily\" }, # till\n";
    let new = new.replace(gone, "");
    assert_eq!(set(&card), new);
    card["draw"].as_array_mut().expect("list").pop();
    let new = new.replace("  { line = \"tea\", from = \"daily\" },\n", "");
    assert_eq!(set(&card), new);
}

#[test]
fn a_view_with_a_mistake_is_not_deleted() {
    let text = "titel = \"T\"\n[[card]]\ntext = \"a\"\n";
    let project = project(&[("week.toml", text)]);
    let why = change(&project, json!({ "do": "delete_view", "view": "week" }));
    let broken = "This view has a mistake. Correct it in the file first".to_owned();
    assert_eq!(why, Err(broken));
    assert_eq!(week(&project), text);
}

#[test]
fn there_is_no_view_that_nobody_sees() {
    let project = project(&[]);
    for number in 0..50 {
        let title = format!("a{number}");
        change(&project, json!({ "do": "add_view", "title": title })).expect("added");
    }
    change(&project, json!({ "do": "add_view", "title": "z" })).expect_err("too many");
    assert!(!project.path().join("views/z.toml").exists());
}

#[test]
fn a_view_that_cannot_be_written_holds_up_no_other() {
    let project = project(&[("a.toml", WEEK), ("week.toml", WEEK)]);
    let first = project.path().join("views/a.toml");
    let set = |is_locked: bool| {
        let mut rights = fs::metadata(&first).expect("file").permissions();
        #[allow(clippy::permissions_set_readonly_false, reason = "a file of this test")]
        rights.set_readonly(is_locked);
        fs::set_permissions(&first, rights).expect("set");
    };
    set(true);
    let why = views::rename(project.path(), "daily", "days").expect_err("one stays");
    set(false);
    assert!(why.contains("views/a.toml"), "{why}");
    assert!(week(&project).contains("from = \"days\""));
}

#[test]
fn a_card_is_added_and_deleted() {
    let project = project(&[("week.toml", WEEK)]);
    let shows = json!({
        "title": "Sold", "across": "date", "text": "One\ntwo \"three\"",
        "draw": [{ "way": "bars", "columns": ["cups"], "from": "daily" }],
    });
    change(
        &project,
        json!({ "do": "add_card", "view": "week", "shows": shows }),
    )
    .expect("added");
    let added = "
[[card]]
title = \"Sold\"
across = \"date\"
draw = [
  { bars = \"cups\", from = \"daily\" },
]
text = \"\"\"
One
two \"three\"\"\"\"
";
    let text = week(&project);
    assert!(text.starts_with(WEEK), "{text}");
    let cards = &all(&project)[0].cards;
    assert_eq!(cards[2].shows.text.as_deref(), Some("One\ntwo \"three\""));
    assert!(text.ends_with(added), "{text}");
    change(
        &project,
        json!({ "do": "delete_card", "view": "week", "at": 2 }),
    )
    .expect("deleted");
    assert_eq!(week(&project), WEEK);
}

#[test]
fn a_new_view_gets_a_file_with_a_name_from_its_title() {
    let project = tempfile::tempdir().expect("folder");
    for (title, name) in [
        ("This week", "this_week"),
        ("This  week!", "this_week_2"),
        ("Café – März", "cafe_marz"),
        ("Con", "con_view"),
        ("COM1", "com1_view"),
        ("日本", "view"),
        ("../../x", "x"),
    ] {
        let made = change(&project, json!({ "do": "add_view", "title": title }));
        assert_eq!(made.as_deref(), Ok(name), "{title}");
    }
    let view = all(&project)
        .into_iter()
        .find(|view| view.name == "cafe_marz");
    assert_eq!(
        view.and_then(|view| view.title).as_deref(),
        Some("Café – März")
    );
    let empty = change(&project, json!({ "do": "add_view", "title": " " }));
    assert_eq!(empty, Err("A view needs a title".to_owned()));
    // The first card of an empty file.
    let card = json!({ "do": "add_card", "view": "this_week", "shows": { "text": "a" } });
    change(&project, card).expect("added");
    let text = fs::read_to_string(project.path().join("views/this_week.toml")).expect("text");
    assert_eq!(text, "title = \"This week\"\n\n[[card]]\ntext = \"a\"\n");
    let full = change(
        &project,
        json!({ "do": "delete_view", "view": "this_week" }),
    );
    assert_eq!(
        full,
        Err("This view still has cards. Delete them first".to_owned())
    );
    change(
        &project,
        json!({ "do": "delete_card", "view": "this_week", "at": 0 }),
    )
    .expect("done");
    change(
        &project,
        json!({ "do": "delete_view", "view": "this_week" }),
    )
    .expect("done");
    assert!(!project.path().join("views/this_week.toml").exists());
}

#[test]
fn a_change_that_does_not_fit_writes_nothing() {
    let project = project(&[("week.toml", WEEK), ("broken.toml", "[[card]\n")]);
    let set = |view: &str, version: &str, at: usize, shows: Value| {
        let what = json!({ "do": "set_card", "view": view, "version": version, "at": at,
                           "shows": shows });
        change(&project, what).expect_err("refused")
    };
    let now = all(&project).remove(1).version;
    let text = json!({ "text": "a" });
    let why = set("week", "old", 0, text.clone());
    assert_eq!(
        why,
        "Somebody changed this view in the meantime. Look at it again first"
    );
    assert_eq!(
        set("week", &now, 2, text.clone()),
        "This card is not there any more"
    );
    let gone = "This view is not there any more";
    for name in ["none", "../week", "../views/week", "", "week.toml"] {
        assert_eq!(set(name, &now, 0, text.clone()), gone, "{name}");
    }
    let broken = "This view has a mistake. Correct it in the file first";
    let version = all(&project).remove(0).version;
    assert_eq!(set("broken", &version, 0, text), broken);
    let why = set("week", &now, 0, json!({ "table": "dayly" }));
    assert_eq!(why, "There is no step `dayly`. Did you mean `daily`?");
    let why = set("week", &now, 0, json!({}));
    assert!(why.starts_with("This card is empty"), "{why}");
    assert_eq!(week(&project), WEEK);
}

#[test]
fn views_go_along_when_a_step_gets_another_name() {
    let project = project(&[("week.toml", WEEK), ("broken.toml", "[[card]\n")]);
    views::rename(project.path(), "forecast", "ahead").expect("renamed");
    let new = WEEK
        .replace("forecast.busiest", "ahead.busiest")
        .replace("forecast.cups", "ahead.cups");
    assert_eq!(week(&project), new);
    views::rename(project.path(), "daily", "days").expect("renamed");
    assert_eq!(
        week(&project),
        new.replace("from = \"daily\"", "from = \"days\"")
    );
}

#[test]
fn line_ends_of_windows_stay() {
    let windows = WEEK.replace('\n', "\r\n");
    let project = project(&[("week.toml", &windows)]);
    views::rename(project.path(), "daily", "days").expect("renamed");
    let new = windows.replace("from = \"daily\"", "from = \"days\"");
    assert_eq!(week(&project), new);
    let card = json!({ "do": "add_card", "view": "week", "shows": { "text": "a" } });
    change(&project, card).expect("added");
    let new = format!("{new}\r\n[[card]]\r\ntext = \"a\"\r\n");
    assert_eq!(week(&project), new);
}

/// A project can come with a link that leads to a file of the user.
#[cfg(unix)]
#[test]
fn nothing_behind_a_link_is_read_or_written() {
    use std::os::unix::fs::symlink;
    let outside = tempfile::tempdir().expect("folder");
    fs::write(outside.path().join("secret.toml"), "title = \"secret\"\n").expect("write");
    let one = project(&[]);
    let link = one.path().join("views/week.toml");
    symlink(outside.path().join("secret.toml"), link).expect("link");
    let view = all(&one).remove(0);
    assert_eq!(view.title, None);
    assert_eq!(
        view.mistake.expect("a mistake").message,
        "this is no plain file"
    );
    let card = json!({ "do": "add_card", "view": "week", "shows": { "text": "a" } });
    change(&one, card.clone()).expect_err("refused");

    let folder = tempfile::tempdir().expect("folder");
    symlink(outside.path(), folder.path().join("views")).expect("link");
    let view = all(&folder).remove(0);
    assert_eq!(
        view.mistake.expect("a mistake").message,
        "this folder is a link to elsewhere"
    );
    let found = views::problems(folder.path(), &views::all(folder.path(), None));
    let [problem] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(
        problem.to_string(),
        "views: this folder is a link to elsewhere"
    );
    change(&folder, json!({ "do": "add_view", "title": "a" })).expect_err("refused");
    change(&folder, card).expect_err("refused");
    views::rename(folder.path(), "daily", "days").expect("nothing to do");
    // The mistake about the folder has the same name as this file.
    let far = outside.path().join("views.toml");
    fs::write(&far, "title = \"far\"\n").expect("write");
    let card = json!({ "do": "add_card", "view": "views", "shows": { "text": "a" } });
    change(&folder, card).expect_err("refused");
    assert_eq!(fs::read_to_string(&far).expect("read"), "title = \"far\"\n");
    let names = fs::read_dir(outside.path()).expect("folder").count();
    assert_eq!(names, 2);
}
