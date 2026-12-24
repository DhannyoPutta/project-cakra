//! What a step can ask for on top of its own files, in the words of the project
//! file. The owner has not settled on the words, so they are written only here.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::approval::visible;
use crate::project::{FAR, is_on_another_computer};

/// The setting itself.
pub(crate) const ALLOW: &str = "allow";
pub(crate) const NETWORK: &str = "network";
pub(crate) const GPU: &str = "gpu";
pub(crate) const EVERYTHING: &str = "everything";
/// How a path in the user's own folder starts.
const HOME: &str = "~/";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allow {
    /// The internet and everything else that this computer can reach.
    pub network: bool,
    /// The graphics card.
    pub gpu: bool,
    /// No sandbox at all.
    pub everything: bool,
    /// Files and folders outside the project that may be read, as written.
    pub paths: BTreeSet<String>,
}

impl Allow {
    /// Adds one word. The error is the end of a sentence about it.
    pub(crate) fn add(&mut self, word: &str) -> Result<(), String> {
        match word {
            NETWORK => self.network = true,
            GPU => self.gpu = true,
            EVERYTHING => self.everything = true,
            _ if !word.starts_with('/') && !word.starts_with(HOME) => {
                return Err(format!(
                    "is not known: it can be `{NETWORK}`, `{GPU}`, `{EVERYTHING}`, or a path that starts with `/` or `{HOME}`"
                ));
            }
            _ if is_on_another_computer(word)
                || word.strip_prefix(HOME).is_some_and(is_on_another_computer) =>
            {
                return Err(FAR.to_owned());
            }
            _ if word.split('/').any(|part| part == "..") => {
                return Err("cannot have `..` in it".to_owned());
            }
            _ => {
                let path = match word.trim_end_matches('/') {
                    "" => "/",
                    "~" => HOME,
                    path => path,
                };
                self.paths.insert(path.to_owned());
            }
        }
        Ok(())
    }

    /// The same list for the same wishes, however they were written. Empty if
    /// there are none.
    pub(crate) fn words(&self) -> Vec<&str> {
        let words = [
            (self.everything, EVERYTHING),
            (self.gpu, GPU),
            (self.network, NETWORK),
        ];
        let words = words.into_iter().filter(|(is_there, _)| *is_there);
        let paths = self.paths.iter().map(|path| &path[..]);
        words.map(|(_, word)| word).chain(paths).collect()
    }
}

/// Where a path of `allow` is on this computer. It can still be a link.
pub(crate) fn place(path: &str) -> Result<PathBuf, String> {
    let Some(rest) = path.strip_prefix(HOME) else {
        return Ok(path.into());
    };
    let home = std::env::home_dir().filter(|home| home.is_absolute());
    let home = home.ok_or_else(|| {
        format!(
            "`{}` in `{ALLOW}`: could not find your own folder",
            visible(path)
        )
    })?;
    Ok(home.join(rest))
}
