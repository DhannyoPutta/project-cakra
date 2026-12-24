//! The user's passwords in `.netrc`, for uv. Its entry `default` is for every server
//! that has none of its own. A project names the servers that uv asks, so a stranger's
//! would get that password. uv gets a copy without it.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::str::Chars;

use tempfile::NamedTempFile;

/// Where uv looks for the file instead. If there is none in this place, it takes the
/// user's own after all.
const VARIABLE: &str = "NETRC";
const DEFAULT: &str = "default";

/// What uv gets instead of the user's own file. It is gone as soon as this is.
pub(crate) struct Netrc {
    /// `None` if the user's own file is fine, or if there is none.
    copy: Option<NamedTempFile>,
    /// Why there is nothing in the copy.
    problem: Option<String>,
}

impl Netrc {
    /// Looks at the file in the user's home folder.
    pub fn look() -> Result<Self, String> {
        let Some(path) = find() else {
            return Ok(Self {
                copy: None,
                problem: None,
            });
        };
        let kept = match fs::read(&path) {
            Ok(bytes) => without_default(&String::from_utf8_lossy(&bytes))
                .map_err(|line| format!("line {line} in it could not be understood")),
            Err(error) => Err(format!("it could not be read: {error}")),
        };
        let (text, problem) = match kept {
            Ok(text) => (text, None),
            Err(problem) => (Some(String::new()), Some(problem)),
        };
        let copy = text.map(|text| private(&text)).transpose();
        let copy = copy.map_err(|error| format!("could not prepare your `.netrc`: {error}"))?;
        Ok(Self { copy, problem })
    }

    /// The variable that leads uv to the copy.
    pub fn variable(&self) -> Result<Option<(&'static str, OsString)>, String> {
        let Some(copy) = &self.copy else {
            return Ok(None);
        };
        // uv ignores any other path, and then takes the user's own file.
        let path = copy.path().to_str();
        let path = path.ok_or("the path of the folder for temporary files is not valid text")?;
        Ok(Some((VARIABLE, path.into())))
    }

    /// Adds to a message of uv that a password may be missing, and why.
    pub fn explain(&self, message: String) -> String {
        match &self.problem {
            None => message,
            Some(problem) => {
                format!("{message}\n`uv` got no passwords from your `.netrc`, because {problem}")
            }
        }
    }
}

/// The file that uv would take.
fn find() -> Option<PathBuf> {
    let (home, names) = match cfg!(windows) {
        true => ("USERPROFILE", &[".netrc", "_netrc"][..]),
        false => ("HOME", &[".netrc"][..]),
    };
    let home = PathBuf::from(std::env::var_os(home)?);
    let mut paths = names.iter().map(|name| home.join(name));
    paths.find(|path| path.exists())
}

/// A file that only the user can read, which `tempfile` takes care of.
fn private(text: &str) -> std::io::Result<NamedTempFile> {
    let mut file = NamedTempFile::new()?;
    file.write_all(text.as_bytes())?;
    file.flush()?;
    Ok(file)
}

/// The text without each entry for every server, or `None` if there is none. Fails with
/// the number of the line that makes no sense.
fn without_default(text: &str) -> Result<Option<String>, usize> {
    let entries = defaults(text)?;
    if entries.is_empty() {
        return Ok(None);
    }
    let mut kept = String::new();
    let mut at = 0;
    for (start, end) in entries {
        kept += &text[at..start];
        at = end;
    }
    kept += &text[at..];
    // Nothing else may have become one.
    match defaults(&kept)?.is_empty() {
        true => Ok(Some(kept)),
        false => Err(1),
    }
}

/// Where each entry for every server starts and ends. This reads the file the way uv
/// does, with its peculiarities, so both see the same entries.
fn defaults(text: &str) -> Result<Vec<(usize, usize)>, usize> {
    let line = |at: usize| text[..at].matches('\n').count() + 1;
    let mut words = Words::new(text);
    let mut found = Vec::new();
    let mut next = words.next();
    loop {
        let (start, word) = next;
        let name = match &word[..] {
            "" => return Ok(found),
            word if word.starts_with('#') => {
                words.skip_comment();
                next = words.next();
                continue;
            }
            "macdef" => {
                words.next();
                while !words.line().trim().is_empty() {}
                next = words.next();
                continue;
            }
            "machine" => words.next().1,
            DEFAULT => DEFAULT.to_owned(),
            _ => return Err(line(start)),
        };
        if name.is_empty() {
            return Err(line(start));
        }
        next = loop {
            let (start, word) = words.next();
            match &word[..] {
                "" | "machine" | DEFAULT | "macdef" => break (start, word),
                "login" | "user" | "account" | "password" => {
                    words.next();
                }
                word if word.starts_with('#') => words.skip_comment(),
                _ => return Err(line(start)),
            }
        };
        // For uv, a server with this name is the same thing.
        if name == DEFAULT {
            found.push((start, next.0));
        }
    }
}

/// Reads one word after the other.
struct Words<'a> {
    text: &'a str,
    rest: Chars<'a>,
    /// The number of the line, now and before the last word.
    number: usize,
    before: usize,
}

impl<'a> Words<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            rest: text.chars(),
            number: 1,
            before: 1,
        }
    }

    fn at(&self) -> usize {
        self.text.len() - self.rest.as_str().len()
    }

    fn letter(&mut self) -> Option<char> {
        let letter = self.rest.next();
        self.number += usize::from(letter == Some('\n'));
        letter
    }

    /// The rest of this line.
    fn line(&mut self) -> &'a str {
        let start = self.at();
        while self.letter().is_some_and(|letter| letter != '\n') {}
        &self.text[start..self.at()]
    }

    /// After a word that starts with `#`. The line may have ended with it already.
    fn skip_comment(&mut self) {
        if self.number == self.before {
            self.line();
        }
    }

    /// The next word and where it starts. It is empty at the end, and for `""`.
    fn next(&mut self) -> (usize, String) {
        self.before = self.number;
        let is_space = |letter: char| [' ', '\t', '\r', '\n'].contains(&letter);
        let mut start = self.at();
        let mut first = self.letter();
        while first.is_some_and(is_space) {
            start = self.at();
            first = self.letter();
        }
        let is_quoted = first == Some('"');
        let mut letter = match is_quoted {
            true => self.letter(),
            false => first,
        };
        let mut word = String::new();
        while let Some(found) = letter {
            match found {
                '"' if is_quoted => break,
                found if is_space(found) && !is_quoted => break,
                '\\' => word.push(self.letter().unwrap_or(' ')),
                found => word.push(found),
            }
            letter = self.letter();
        }
        (start, word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_entry_for_every_server_is_left_out() {
        for (text, kept) in [
            ("", None),
            ("machine a login b password default\n", None),
            ("machine a login default\npassword b\n", None),
            ("machine a password \"x\\\" default login b\"\n", None),
            ("machine a password x\\ default\n", None),
            ("machine a login b # default login c\npassword d\n", None),
            ("# default login c\nmachine a login b\n", None),
            ("macdef init\ndefault login c\n\nmachine a login b\n", None),
            // uv stops at an empty word.
            ("machine a login b \"\" default login c\n", None),
            ("default login a password b", Some("")),
            (
                "machine a login b\ndefault login c password d\n",
                Some("machine a login b\n"),
            ),
            (
                "default\n  user c\n  account x # machine\n  password \"machine q\"\nmachine a login b\n",
                Some("machine a login b\n"),
            ),
            ("machine default login c machine a", Some("machine a")),
            ("\"default\" login c machine a", Some("machine a")),
            ("machine \"default\" login c machine a", Some("machine a")),
            ("de\\fault login c machine a", Some("machine a")),
            (
                "machine a password \"b\"default login c",
                Some("machine a password \"b\""),
            ),
            (
                "default login a default login b\nmacdef init\ndefault\n\nmachine a\n",
                Some("macdef init\ndefault\n\nmachine a\n"),
            ),
            // With these line ends, uv sees no lines in a `macdef`.
            (
                "macdef init\r\ndefault\r\n\r\nmachine a\r\n",
                Some("macdef init\r\nmachine a\r\n"),
            ),
        ] {
            assert_eq!(without_default(text), Ok(kept.map(str::to_owned)), "{text}");
        }
        for (text, line) in [
            ("nonsense", 1),
            ("machine a login b\nport 21\ndefault login c\n", 2),
            ("machine", 1),
            ("default a login c\n", 1),
        ] {
            assert_eq!(without_default(text), Err(line), "{text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn nobody_else_can_read_the_copy() {
        use std::os::unix::fs::PermissionsExt;
        let file = private("machine a password decoy\n").expect("a file");
        let mode = file.as_file().metadata().expect("metadata").permissions();
        assert_eq!(mode.mode() & 0o777, 0o600);
        let path = file.path().to_owned();
        drop(file);
        assert!(!path.exists());
    }
}
