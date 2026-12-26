//! Where the panel of the page is and how large, for all projects of the user. So it is kept
//! in the user's own folder, in `board.json`.
//!
//! Losing it only costs a drag, so what cannot be read counts as nothing.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::places::replace;

const FILE: &str = "board.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Side {
    Bottom,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    side: Side,
    is_hidden: bool,
    /// At the bottom, in pixels.
    height: u16,
    /// At the right.
    width: u16,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            side: Side::Bottom,
            is_hidden: false,
            height: 280,
            width: 420,
        }
    }
}

impl Panel {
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
    fn the_panel_is_where_the_user_left_it() {
        let home = tempfile::tempdir().expect("folder");
        let home = home.path().join("new");
        assert_eq!(Panel::read(&home), Panel::default());
        let moved = Panel {
            side: Side::Right,
            is_hidden: true,
            height: 120,
            width: 700,
        };
        moved.write(&home).expect("written");
        assert_eq!(Panel::read(&home), moved);
        let text = fs::read_to_string(home.join(FILE)).expect("read");
        assert_eq!(
            text,
            r#"{"side":"right","is_hidden":true,"height":120,"width":700}"#
        );
        for text in [r#"{"side":"left"}"#, r#"{"height":-1}"#, "?", ""] {
            fs::write(home.join(FILE), text).expect("write");
            assert_eq!(Panel::read(&home), Panel::default(), "{text}");
        }
    }
}
