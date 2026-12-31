//! How the user wants the board to look, for all projects. So it is kept in the user's own
//! folder, in `look.json`.
//!
//! Losing it only costs a few clicks, so what cannot be read counts as nothing. Which colours
//! there are knows only the page (`page/src/themes`), and it shows the first of them for a name
//! that it does not know. It gets all of this with the page itself, so that nobody sees a dark
//! page before a light one.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};

use super::places::replace;

const FILE: &str = "look.json";

/// The longest name of a colour.
const LONGEST: usize = 20;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    #[default]
    Dark,
    Light,
    /// What the computer says.
    Computer,
}

/// How large everything can be, in percent.
const SIZES: std::ops::RangeInclusive<u16> = 50..=400;

/// Without a colour, it is as at first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    theme: Theme,
    /// What is behind the cards in the dark theme, and in the light one.
    #[serde(deserialize_with = "colour")]
    dark: String,
    #[serde(deserialize_with = "colour")]
    light: String,
    /// How large everything in an app is, in percent. A browser has that itself.
    #[serde(default = "usual", deserialize_with = "size")]
    size: u16,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            dark: String::new(),
            light: String::new(),
            size: usual(),
        }
    }
}

fn usual() -> u16 {
    100
}

/// What somebody chose just now. The rest stays, because another page can have changed that since.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Choice {
    theme: Option<Theme>,
    #[serde(deserialize_with = "some_colour")]
    dark: Option<String>,
    #[serde(deserialize_with = "some_colour")]
    light: Option<String>,
    #[serde(deserialize_with = "some_size")]
    size: Option<u16>,
}

fn some_size<'de, D: Deserializer<'de>>(from: D) -> Result<Option<u16>, D::Error> {
    size(from).map(Some)
}

fn size<'de, D: Deserializer<'de>>(from: D) -> Result<u16, D::Error> {
    let size = u16::deserialize(from)?;
    if SIZES.contains(&size) {
        Ok(size)
    } else {
        Err(serde::de::Error::custom("nothing can be this large"))
    }
}

fn some_colour<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    colour(from).map(Some)
}

/// A name, or `#` with six digits. Nothing else, because it stands in the page as it is.
fn colour<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let text = String::deserialize(from)?;
    let is_sound = match text.strip_prefix('#') {
        Some(digits) => digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()),
        None => text.len() <= LONGEST && text.bytes().all(|letter| letter.is_ascii_alphabetic()),
    };
    if is_sound {
        Ok(text)
    } else {
        Err(serde::de::Error::custom("this is no colour"))
    }
}

impl Look {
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

    pub fn with(&self, choice: Choice) -> Self {
        Self {
            theme: choice.theme.unwrap_or(self.theme),
            dark: choice.dark.unwrap_or_else(|| self.dark.clone()),
            light: choice.light.unwrap_or_else(|| self.light.clone()),
            size: choice.size.unwrap_or(self.size),
        }
    }

    /// The page with this written at its first tag, where its script reads it.
    pub fn on(&self, page: &str) -> String {
        let theme = match self.theme {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::Computer => "computer",
        };
        let Self { dark, light, .. } = self;
        let said =
            format!(r#"<html data-theme="{theme}" data-dark="{dark}" data-light="{light}" "#);
        page.replacen("<html ", &said, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_theme_two_colours_and_a_size_are_kept() {
        let home = tempfile::tempdir().expect("folder");
        let home = home.path().join("new");
        assert_eq!(Look::read(&home), Look::default());
        let text = r##"{"theme":"light","dark":"Navy","light":"#a0B1c2","size":125}"##;
        let look: Look = serde_json::from_str(text).expect("sound");
        look.write(&home).expect("written");
        assert_eq!(Look::read(&home), look);
        // One from before there was a size.
        fs::write(
            home.join(FILE),
            r#"{"theme":"light","dark":"Navy","light":""}"#,
        )
        .expect("write");
        let old = Look::read(&home);
        assert_eq!((old.theme, old.size), (Theme::Light, 100));
        for wrong in [
            r#"{"theme":"dark","dark":"","light":"","size":0}"#,
            r#"{"theme":"dark","dark":"","light":"","size":100000}"#,
            r#"{"theme":"dark","dark":"","light":"","size":"125"}"#,
            r#"{"theme":"pink","dark":"","light":""}"#,
            r#"{"theme":"dark","dark":"Navy"}"#,
            r#"{"theme":"dark","dark":"","light":"","path":"../x"}"#,
            r##"{"theme":"dark","dark":"#12345","light":""}"##,
            r##"{"theme":"dark","dark":"#12345g","light":""}"##,
            r#"{"theme":"dark","dark":"","light":"\"><script>"}"#,
            r#"{"theme":"dark","dark":"","light":"url(x)"}"#,
            r#"{"theme":"dark","dark":"","light":"averyveryverylongname"}"#,
        ] {
            assert!(serde_json::from_str::<Look>(wrong).is_err(), "{wrong}");
            fs::write(home.join(FILE), wrong).expect("write");
            assert_eq!(Look::read(&home), Look::default(), "{wrong}");
        }
    }

    #[test]
    fn the_page_says_it_once_at_its_first_tag() {
        let look = Look {
            theme: Theme::Computer,
            dark: "Navy".to_owned(),
            light: "#a0b1c2".to_owned(),
            ..Look::default()
        };
        let page = look.on("<!doctype html>\n<html lang=\"en\">\n<html again>");
        let first =
            r##"<html data-theme="computer" data-dark="Navy" data-light="#a0b1c2" lang="en">"##;
        assert_eq!(page, format!("<!doctype html>\n{first}\n<html again>"));
    }
}
