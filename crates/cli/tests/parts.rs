//! `cakrawala parts`: the list for people of what can be on a card.

use std::process::Command;

use cakrawala_engine::parts::{self, look};
use cakrawala_engine::views;

mod common;

use common::PROGRAM;

fn said(name: &[&str]) -> (bool, String) {
    let mut command = Command::new(PROGRAM);
    let output = command.arg("parts").args(name).output().expect("start");
    let text = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8(text).expect("text"),
    )
}

#[test]
fn every_part_is_listed_and_explained() {
    let (is_done, all) = said(&[]);
    assert!(is_done, "{all}");
    for part in parts::ALL {
        assert!(all.contains(&format!("  {} ", part.name)), "{all}");
        let (_, one) = said(&[part.name]);
        assert!(one.contains(&format!("\n  {}\n", part.example)), "{one}");
        for setting in part.settings {
            assert!(one.contains(setting.about), "{one}");
        }
    }
}

#[test]
fn the_look_is_explained_too() {
    let (_, style) = said(&["style"]);
    for field in look::ALL {
        assert!(style.contains(field.example), "{}", field.name);
    }
    // Where a look goes is easier to see than to say.
    let card = look::ON_A_CARD.lines().filter(|line| !line.is_empty());
    for line in card {
        assert!(style.contains(&format!("\n  {line}\n")), "{style}");
    }
    assert!(style.contains(look::WHICH_NAMES), "{style}");
    let (is_done, wrong) = said(&["histogramm"]);
    assert!(!is_done);
    assert_eq!(
        wrong,
        "there is no part `histogramm`. Did you mean `histogram`?\n"
    );
}

#[test]
fn the_card_that_shows_where_a_look_goes_can_be_read() {
    let project = tempfile::tempdir().expect("folder");
    let folder = project.path().join("views");
    std::fs::create_dir(&folder).expect("folder");
    std::fs::write(folder.join("week.toml"), look::ON_A_CARD).expect("written");
    let views = cakrawala_engine::views::all(project.path(), None);
    let card = &views[0].cards[0];
    assert_eq!(card.mistake, None);
    let card = serde_json::to_value(&card.shows).expect("json");
    assert_eq!(card["style"]["colours"]["Sat"], "orange", "{card}");
}

#[test]
fn a_card_and_its_file_are_explained() {
    let (_, card) = said(&["card"]);
    for (name, about) in views::CARD_HAS {
        assert!(card.contains(&format!("\n  {name} ")), "{card}");
        assert!(card.contains(about), "{card}");
    }
    for line in views::EXAMPLE.lines().filter(|line| !line.is_empty()) {
        assert!(card.contains(&format!("\n  {line}\n")), "{card}");
    }
    let project = tempfile::tempdir().expect("folder");
    let folder = project.path().join(views::FOLDER);
    std::fs::create_dir(&folder).expect("folder");
    std::fs::write(folder.join("week.toml"), views::EXAMPLE).expect("written");
    let read = views::all(project.path(), None);
    assert_eq!((&read[0].mistake, read[0].cards.len()), (&None, 2));
    assert!(read[0].cards.iter().all(|card| card.mistake.is_none()));
}

/// Somebody who makes a card chooses by it.
#[test]
fn every_part_has_a_small_picture() {
    let pictures = include_str!("../page/src/parts/pictures.ts");
    for part in parts::ALL {
        let picture = format!("\n  {}: ", part.name);
        assert!(pictures.contains(&picture), "{} has none", part.name);
    }
}

/// The browser tests move a real pointer over these, so a part without one is never tried.
#[test]
fn every_part_has_an_example_for_the_browser_tests() {
    let examples = include_str!("../page/tests/browser/gallery.ts");
    for part in parts::ALL {
        let show = format!("part = \"{}\"", part.name);
        assert!(examples.contains(&show), "{} has no example", part.name);
    }
}
