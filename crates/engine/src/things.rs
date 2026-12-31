//! The files that a result is made of: all files of a folder, or the one that is a result by
//! itself. The folder can come from anyone, and so can the name of a file.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::approval::visible;
use crate::files::{inside, named};
use crate::store::refuse_link;

/// Nobody waits for a list of more files than this.
const MOST_FILES: usize = 500_000;

/// So much of the start of a file tells what it is.
const START: u64 = 4096;

/// Where the files of a result are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Folder(PathBuf),
    /// The result is a file itself.
    Alone(PathBuf),
}

/// All files in a folder and in those inside it, in the order of their names.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Things {
    /// Written with `/`.
    pub names: Vec<String>,
    /// How large each of them is.
    pub bytes: Vec<u64>,
    /// How many are not in the list: hidden ones, links, and names that not every system knows.
    pub left_out: u64,
}

/// What is hidden or a link is only counted, and nothing is read of what is behind it.
pub fn list(folder: &Path) -> io::Result<Things> {
    let mut left_out = 0;
    let mut all = Vec::new();
    walk(folder, &mut |name, entry| {
        match name.filter(|name| inside(name).is_ok()) {
            Some(name) => all.push((name, entry.metadata()?.len())),
            None => left_out += 1,
        }
        Ok(())
    })?;
    all.sort_unstable();
    let (names, bytes) = all.into_iter().unzip();
    Ok(Things {
        names,
        bytes,
        left_out,
    })
}

/// Tells about each file in a folder and in those inside it, in no order. One without a name is
/// hidden, a link, or no file and no folder.
pub(crate) fn walk(
    folder: &Path,
    tell: &mut dyn FnMut(Option<String>, &fs::DirEntry) -> io::Result<()>,
) -> io::Result<()> {
    let mut waiting = vec![(String::new(), folder.to_owned())];
    let mut seen = 0;
    while let Some((before, folder)) = waiting.pop() {
        for entry in fs::read_dir(&folder).map_err(|error| named(&folder, error))? {
            let entry = entry?;
            seen += 1;
            if seen > MOST_FILES {
                return Err(io::Error::other(format!(
                    "the folder has more than {MOST_FILES} files"
                )));
            }
            let name = entry.file_name();
            let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
                tell(None, &entry)?;
                continue;
            };
            // Of the entry itself, and not of what is behind a link.
            let kind = entry.file_type()?;
            let name = format!("{before}{name}");
            if kind.is_dir() {
                waiting.push((format!("{name}/"), entry.path()));
            } else {
                tell(kind.is_file().then_some(name), &entry)?;
            }
        }
    }
    Ok(())
}

/// Where the file with this name from [`list`] is. Nothing if there is none, if it is hidden or
/// if a link is on the way.
pub fn find(folder: &Path, name: &str) -> Option<PathBuf> {
    let parts = inside(name).ok()?;
    if parts.iter().any(|part| part.starts_with('.')) {
        return None;
    }
    let mut path = folder.to_owned();
    for part in parts {
        path.push(part);
        refuse_link(&path).ok()?;
    }
    fs::symlink_metadata(&path).ok()?.is_file().then_some(path)
}

/// Which files a table can mean with a path that has `/` in it: the path as it is, and without the
/// first of its folders, one after the other. It can come from another computer.
pub fn ways(file: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(file), |way| Some(way.split_once('/')?.1))
}

/// One file that somebody looks at.
#[derive(Debug)]
pub struct Thing {
    pub(crate) path: PathBuf,
    /// What the user calls it.
    pub called: String,
    pub bytes: u64,
    pub(crate) changed: Option<SystemTime>,
    /// What stands after the last dot of its name, in small letters.
    pub(crate) ending: String,
    /// The first bytes of it.
    pub(crate) start: Vec<u8>,
}

impl Thing {
    /// The one with this name in the folder, or the one that is alone and has no name.
    pub fn open(place: &Place, name: Option<&str>, called: &str) -> Result<Self, String> {
        let gone = |name: &str| format!("There is no file `{}`", visible(name));
        let (path, called) = match (place, name) {
            (Place::Folder(folder), Some(name)) => {
                (find(folder, name).ok_or_else(|| gone(name))?, name)
            }
            (Place::Alone(path), None) => (path.clone(), called),
            (Place::Folder(_), None) => {
                return Err("this result has several files; name one".to_owned());
            }
            (Place::Alone(_), Some(_)) => return Err("this result is only one file".to_owned()),
        };
        // Opening something else, such as a pipe, would wait for ever.
        let found = fs::symlink_metadata(&path).ok();
        let found = found.filter(fs::Metadata::is_file);
        let found = found.ok_or_else(|| gone(called))?;
        let ending = path.extension().and_then(|ending| ending.to_str());
        let mut thing = Self {
            called: called.to_owned(),
            bytes: found.len(),
            changed: found.modified().ok(),
            ending: ending.unwrap_or_default().to_lowercase(),
            start: Vec::new(),
            path,
        };
        thing.start = thing.part(0, START)?;
        Ok(thing)
    }

    pub(crate) fn file(&self) -> Result<File, String> {
        File::open(&self.path).map_err(|error| self.trouble(&error))
    }

    /// Up to so many bytes from there on. Fewer if the file ends before.
    pub(crate) fn part(&self, from: u64, most: u64) -> Result<Vec<u8>, String> {
        let mut file = self.file()?;
        let mut part = Vec::new();
        let read = file.seek(SeekFrom::Start(from));
        let read = read.and_then(|_| file.take(most).read_to_end(&mut part));
        read.map_err(|error| self.trouble(&error))?;
        Ok(part)
    }

    pub(crate) fn trouble(&self, error: &io::Error) -> String {
        format!("`{}` could not be read: {error}", visible(&self.called))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn folder(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("a folder");
        for (name, content) in files {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, content).expect("a file");
        }
        folder
    }

    #[test]
    fn all_files_are_listed_with_their_sizes() {
        let folder = folder(&[
            ("b.wav", b"four"),
            ("a/2.JPG", b""),
            ("a/deep/1", b"1"),
            (".hidden", b"no"),
            (".git/c.png", b"no"),
        ]);
        let things = list(folder.path()).expect("things");
        assert_eq!(things.names, ["a/2.JPG", "a/deep/1", "b.wav"]);
        assert_eq!(things.bytes, [0, 1, 4]);
        assert_eq!(things.left_out, 2);
        list(&folder.path().join("gone")).expect_err("no folder");
    }

    #[test]
    fn a_file_is_opened_by_its_name() {
        let folder = folder(&[
            ("a/b.WAV", b"RIFF and more"),
            (".env", b"key"),
            ("a/.b/c", b""),
        ]);
        let place = Place::Folder(folder.path().to_owned());
        let thing = Thing::open(&place, Some("a/b.WAV"), "songs").expect("a file");
        assert_eq!((&thing.called[..], thing.bytes), ("a/b.WAV", 13));
        assert_eq!(
            (&thing.ending[..], &thing.start[..4]),
            ("wav", &b"RIFF"[..])
        );
        assert_eq!(thing.part(9, 100).expect("the end"), b"more");
        for name in [
            "",
            "a",
            "gone",
            ".env",
            "a/.b/c",
            "../x",
            "a/../a/b.WAV",
            "/etc/passwd",
        ] {
            let why = Thing::open(&place, Some(name), "songs").expect_err(name);
            assert!(why.starts_with("There is no file `"), "{name}: {why}");
        }
        Thing::open(&place, None, "songs").expect_err("it needs a name");
        let alone = Place::Alone(folder.path().join("a").join("b.WAV"));
        let thing = Thing::open(&alone, None, "song").expect("a file");
        assert_eq!(thing.called, "song");
        Thing::open(&alone, Some("b.WAV"), "song").expect_err("it has no name");
    }

    #[test]
    fn a_path_loses_its_first_folders() {
        let all: Vec<&str> = ways("/home/a/1.png").collect();
        assert_eq!(all, ["/home/a/1.png", "home/a/1.png", "a/1.png", "1.png"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_or_a_pipe_is_no_file() {
        use std::os::unix::fs::symlink;
        let outside = folder(&[("secret", b"key")]);
        let folder = folder(&[("own", b"")]);
        symlink(outside.path().join("secret"), folder.path().join("link")).expect("a link");
        symlink(outside.path(), folder.path().join("other")).expect("a link");
        let pipe = folder.path().join("pipe");
        nix::unistd::mkfifo(&pipe, nix::sys::stat::Mode::S_IRWXU).expect("a pipe");
        let things = list(folder.path()).expect("things");
        assert_eq!(
            (&things.names[..], things.left_out),
            (&["own".to_owned()][..], 3)
        );
        let place = Place::Folder(folder.path().to_owned());
        for name in ["link", "other/secret", "pipe"] {
            Thing::open(&place, Some(name), "all").expect_err(name);
        }
        Thing::open(&Place::Alone(pipe), None, "pipe").expect_err("a pipe");
    }
}
