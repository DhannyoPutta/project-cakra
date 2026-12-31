//! How the user arranged the cards and the tabs of the page, for all projects. So it is kept
//! in the user's own folder, in `board.json`.
//!
//! Losing it only costs a few drags, so what cannot be read counts as nothing. Which tabs
//! there are knows the page too (`page/src/panel/areas.ts`), and it puts in what is missing.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::places::replace;

const FILE: &str = "board.json";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Tab {
    Result,
    Code,
    Setup,
    Output,
    Why,
    Story,
    Scratchpad,
    Views,
    History,
    Proposals,
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Way {
    Row,
    Column,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "lowercase", deny_unknown_fields)]
enum Part {
    Cards {},
    /// They stand in one row, and one of them is open.
    Tabs {
        tabs: Vec<Tab>,
        /// Only their names show.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        is_folded: bool,
    },
    /// The sizes only say how large the parts are next to each other.
    Split {
        way: Way,
        parts: Vec<Part>,
        sizes: Vec<f64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrangement {
    is_hidden: bool,
    #[serde(deserialize_with = "sound")]
    areas: Part,
}

impl Default for Arrangement {
    fn default() -> Self {
        use Tab::{
            Code, History, Output, Proposals, Result, Scratchpad, Setup, Story, Terminal, Views,
            Why,
        };
        let tabs = vec![
            Result, Code, Setup, Output, Why, Story, Scratchpad, Views, History, Proposals,
            Terminal,
        ];
        Self {
            is_hidden: false,
            areas: Part::Split {
                way: Way::Column,
                parts: vec![
                    Part::Cards {},
                    Part::Tabs {
                        tabs,
                        is_folded: false,
                    },
                ],
                sizes: vec![3.0, 2.0],
            },
        }
    }
}

/// Only what the page can show: the cards once, no tab twice, and nothing empty.
fn sound<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Part, D::Error> {
    fn is_sound(part: &Part, cards: &mut usize, seen: &mut Vec<Tab>) -> bool {
        match part {
            Part::Cards {} => {
                *cards += 1;
                true
            }
            Part::Tabs { tabs, .. } => {
                let is_new = |tab: &Tab| {
                    let is_new = !seen.contains(tab);
                    seen.push(*tab);
                    is_new
                };
                !tabs.is_empty() && tabs.iter().all(is_new)
            }
            Part::Split { parts, sizes, .. } => {
                parts.len() > 1
                    && parts.len() == sizes.len()
                    && sizes.iter().all(|size| *size > 0.0 && *size < 1e6)
                    && parts.iter().all(|part| is_sound(part, cards, seen))
            }
        }
    }
    let part = Part::deserialize(from)?;
    let mut cards = 0;
    if is_sound(&part, &mut cards, &mut Vec::new()) && cards == 1 {
        Ok(part)
    } else {
        Err(serde::de::Error::custom("the page cannot show this"))
    }
}

impl Arrangement {
    /// `home` is the user's own folder.
    pub fn read(home: &Path) -> Self {
        let text = fs::read_to_string(home.join(FILE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn write(&self, home: &Path) -> Result<(), String> {
        let file = home.join(FILE);
        let text = serde_json::to_string(self).map_err(|error| error.to_string())?;
        fs::create_dir_all(home)
            .and_then(|()| replace(home, &file, &text))
            .map_err(|error| format!("could not write {}: {error}", file.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_where_the_user_left_it() {
        let home = tempfile::tempdir().expect("folder");
        let home = home.path().join("new");
        assert_eq!(Arrangement::read(&home), Arrangement::default());
        let text = r#"{"is_hidden":true,"areas":{"is":"split","way":"row","parts":[{"is":"tabs","tabs":["Code"],"is_folded":true},{"is":"cards"}],"sizes":[1.5,2.0]}}"#;
        let moved: Arrangement = serde_json::from_str(text).expect("sound");
        moved.write(&home).expect("written");
        assert_eq!(Arrangement::read(&home), moved);
        assert_eq!(
            fs::read_to_string(home.join(FILE)).expect("read"),
            text,
            "as the page writes it"
        );
        let code = r#"{"is":"tabs","tabs":["Code"]}"#;
        let cards = r#"{"is":"cards"}"#;
        let split = |parts: &str, sizes: &str| {
            format!(r#"{{"is":"split","way":"row","parts":[{parts}],"sizes":[{sizes}]}}"#)
        };
        let both = format!("{code},{cards}");
        for (areas, is_sound) in [
            (cards.to_owned(), true),
            (split(&both, "1,2"), true),
            (
                split(
                    &both.replace("[\"Code\"]", "[\"Code\"],\"is_folded\":true"),
                    "1,2",
                ),
                true,
            ),
            (
                split(
                    &both.replace("[\"Code\"]", "[\"Code\"],\"is_folded\":1"),
                    "1,2",
                ),
                false,
            ),
            // After many moves, a size can be tiny.
            (split(&both, "0.00001,2"), true),
            // Without the cards, or with them twice.
            (code.to_owned(), false),
            (split(&format!("{cards},{both}"), "1,1,1"), false),
            // A tab twice, no tab, and one that nobody knows.
            (split(&format!("{code},{both}"), "1,1,1"), false),
            (
                split(&format!(r#"{{"is":"tabs","tabs":[]}},{cards}"#), "1,1"),
                false,
            ),
            (
                split(&format!(r#"{{"is":"tabs","tabs":["X"]}},{cards}"#), "1,1"),
                false,
            ),
            // Sizes that say nothing.
            (split(&both, "1"), false),
            (split(&both, "0,1"), false),
            (split(&both, "-1,1"), false),
            (split(cards, "1"), false),
            (r#"{"is":"cards","path":"../x"}"#.to_owned(), false),
        ] {
            let text = format!(r#"{{"is_hidden":true,"areas":{areas}}}"#);
            fs::write(home.join(FILE), &text).expect("write");
            let read = Arrangement::read(&home);
            assert_eq!(read.is_hidden, is_sound, "{text}");
        }
        // From before there were areas.
        let old = r#"{"side":"right","is_hidden":true,"height":120,"width":700}"#;
        fs::write(home.join(FILE), old).expect("write");
        assert_eq!(Arrangement::read(&home), Arrangement::default());
    }
}
