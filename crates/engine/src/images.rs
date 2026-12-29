//! The images of a folder: which there are, and each one after a look at what it is. The folder
//! can come from anyone, and so can the name of an image.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::approval::visible;
use crate::command::Type;
use crate::files::{inside, named};
use crate::store::refuse_link;

/// The largest one, in bytes.
pub const LARGEST: usize = 20 * 1024 * 1024;

/// The endings of those that browsers show and that hold no program, as SVG can.
const ENDINGS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

/// Nobody waits for a list of more files than this.
const MOST_FILES: usize = 500_000;

/// Where the images of a result are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Folder(PathBuf),
    /// The result is an image itself.
    Alone(PathBuf),
}

/// Whether a result of this kind can have images.
pub fn fits(kind: &Type) -> bool {
    match kind {
        Type::Folder => true,
        Type::File(ending) => ENDINGS.contains(&&ending[..]),
        Type::Table | Type::Value | Type::Choice => false,
    }
}

/// The names of all images in a folder and in those inside it, written with `/` and in order. What
/// is hidden or a link is not in it.
pub fn list(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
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
                continue;
            };
            // Of the entry itself, and not of what is behind a link.
            let kind = entry.file_type()?;
            let name = format!("{before}{name}");
            if kind.is_dir() {
                waiting.push((format!("{name}/"), entry.path()));
            } else if kind.is_file() && has_ending(&name) && inside(&name).is_ok() {
                names.push(name);
            }
        }
    }
    names.sort_unstable();
    Ok(names)
}

fn has_ending(name: &str) -> bool {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);
    ending.is_some_and(|own| ENDINGS.iter().any(|one| one.eq_ignore_ascii_case(own)))
}

/// Where the image with this name from [`list`] is, and what it is by what is in it.
pub fn find(folder: &Path, name: &str) -> Result<(PathBuf, &'static str), String> {
    let gone = || format!("There is no image `{}`", visible(name));
    let parts = inside(name).map_err(|_| gone())?;
    if parts.iter().any(|part| part.starts_with('.')) {
        return Err(gone());
    }
    let mut path = folder.to_owned();
    for part in parts {
        path.push(part);
        refuse_link(&path).map_err(|_| gone())?;
    }
    look(&path, name).ok_or_else(gone)?
}

/// The same for an image that is a result by itself. `called` is what the user calls it.
pub fn only(path: &Path, called: &str) -> Result<(PathBuf, &'static str), String> {
    look(path, called).unwrap_or_else(|| Err(format!("`{}` is no image", visible(called))))
}

/// What a file is by how it begins, or why it cannot be shown. Nothing if there is no such file.
pub(crate) fn look(path: &Path, name: &str) -> Option<Result<(PathBuf, &'static str), String>> {
    let found = fs::symlink_metadata(path).ok()?;
    if !found.is_file() {
        return None;
    }
    if found.len() > LARGEST as u64 {
        let most = LARGEST / 1024 / 1024;
        return Some(Err(format!("`{}` has more than {most} MB", visible(name))));
    }
    let mut start = Vec::new();
    File::open(path)
        .ok()?
        .take(16)
        .read_to_end(&mut start)
        .ok()?;
    let kind = kind_of(&start).map(|kind| (path.to_owned(), kind));
    let wrong = || format!("`{}` is no PNG, JPEG, GIF or WebP file", visible(name));
    Some(kind.ok_or_else(wrong))
}

/// By how it begins, because a name can say anything. SVG is not here: it can hold a program.
pub(crate) fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nmore";

    fn folder(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("a folder");
        for (name, content) in files {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, content).expect("a file");
        }
        folder
    }

    #[test]
    fn only_images_are_listed() {
        let folder = folder(&[
            ("b.png", PNG),
            ("a/2.JPG", b""),
            ("a/1.webp", b""),
            ("notes.txt", b""),
            ("drawing.svg", b""),
            ("png", b""),
            (".hidden.png", PNG),
            (".git/c.png", PNG),
        ]);
        let names = list(folder.path()).expect("names");
        assert_eq!(names, ["a/1.webp", "a/2.JPG", "b.png"]);
        assert!(list(&folder.path().join("gone")).is_err());
    }

    #[test]
    fn an_image_is_found_by_its_name_and_by_what_is_in_it() {
        let folder = folder(&[
            ("a/b.jpg", PNG),
            ("page.png", b"<script>"),
            (".env", PNG),
            ("a/.b/c.png", PNG),
        ]);
        let (path, kind) = find(folder.path(), "a/b.jpg").expect("an image");
        assert_eq!((path, kind), (folder.path().join("a").join("b.jpg"), "png"));
        let why = find(folder.path(), "page.png").expect_err("a page");
        assert_eq!(why, "`page.png` is no PNG, JPEG, GIF or WebP file");
        for name in [
            "",
            "a",
            "gone.png",
            ".env",
            "a/.b/c.png",
            "../a/b.jpg",
            "a/../a/b.jpg",
            "/etc/passwd",
            "a\\b.jpg",
            "C:a.png",
            "nul",
            "a/b.jpg\0",
        ] {
            let why = find(folder.path(), name).expect_err(name);
            assert!(why.starts_with("There is no image `"), "{name}: {why}");
        }
        let long = File::create(folder.path().join("long.png")).expect("a file");
        long.set_len(LARGEST as u64 + 1).expect("long");
        let why = find(folder.path(), "long.png").expect_err("too long");
        assert_eq!(why, "`long.png` has more than 20 MB");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_no_image() {
        use std::os::unix::fs::symlink;
        let outside = folder(&[("secret.png", PNG)]);
        let folder = folder(&[("own.png", PNG)]);
        symlink(
            outside.path().join("secret.png"),
            folder.path().join("link.png"),
        )
        .expect("a link");
        symlink(outside.path(), folder.path().join("other")).expect("a link");
        assert_eq!(list(folder.path()).expect("names"), ["own.png"]);
        for name in ["link.png", "other/secret.png"] {
            find(folder.path(), name).expect_err(name);
        }
    }
}
