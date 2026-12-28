//! `cakrawala parts`: the list for people of what can be on a card.

use std::process::Command;

use cakrawala_engine::parts::{self, look};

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
    let (is_done, wrong) = said(&["histogramm"]);
    assert!(!is_done);
    assert_eq!(
        wrong,
        "there is no part `histogramm`. Did you mean `histogram`?\n"
    );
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
