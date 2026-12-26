//! Finds links to other computers without following them. Windows contacts the other
//! computer as soon as anyone looks behind such a link, and tells it who the user is. A
//! project from a stranger could do that before the user said yes to anything (D10).

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::project::is_on_another_computer;

/// The end of a sentence about such a link.
pub(crate) const LINK: &str = "is a link to another computer, which is not supported";

/// As many links in a row as Linux follows.
const MOST_LINKS: usize = 40;

/// Whether `path` leads to another computer by a link in it. `folder` is the user's own, so
/// that part is not looked at. Other systems than Windows have no such links.
pub(crate) fn is_link(folder: &Path, path: &Path) -> bool {
    cfg!(windows) && {
        let path = path.strip_prefix(folder).unwrap_or(path);
        follow(folder, path, &|link| fs::read_link(link).ok(), &mut {
            MOST_LINKS
        })
        .is_none()
    }
}

/// Where this leads, or nothing if it is another computer. Reads each link before anything
/// looks behind it.
fn follow(
    from: &Path,
    path: &Path,
    read: &dyn Fn(&Path) -> Option<PathBuf>,
    links: &mut usize,
) -> Option<PathBuf> {
    let mut real = from.to_owned();
    for part in path.components() {
        match part {
            Component::CurDir => continue,
            Component::ParentDir => {
                real.pop();
                continue;
            }
            // A complete path replaces the one before.
            part => real.push(part),
        }
        if *links > 0
            && let Some(to) = read(&real)
        {
            *links -= 1;
            if is_far(&to) {
                return None;
            }
            real.pop();
            real = follow(&real, &to, read, links)?;
        }
    }
    Some(real)
}

/// Windows writes complete paths of its own disks also as `\\?\C:\x` or `\\?\Volume{ID}\x`,
/// and those of others as `\\?\UNC\server\share`.
fn is_far(target: &Path) -> bool {
    let target = target.to_string_lossy().replace('\\', "/");
    let own = ["//?/", "//./", "/??/"];
    match own.iter().find_map(|start| target.strip_prefix(start)) {
        Some(rest) => rest.to_ascii_uppercase().starts_with("UNC/"),
        None => is_on_another_computer(&target),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_another_computer_is_found_before_anyone_looks_behind_it() {
        let links = [
            ("/p/far", "\\\\server\\share\\x.csv"),
            ("/p/slashes", "//server/share"),
            ("/p/long", "\\\\?\\UNC\\server\\share"),
            ("/p/kernel", "\\??\\UNC\\server\\share"),
            ("/p/two", "far"),
            ("/p/up", "sub/../two"),
            ("/p/here", "data/x.csv"),
            ("/p/disk", "\\\\?\\C:\\data"),
            ("/p/round", "round"),
            ("/q/other", "/p/far"),
        ];
        let read = |path: &Path| {
            // Nobody may ask about anything behind the link.
            let path = path.to_str().expect("text").replace('\\', "/");
            assert!(!path.contains("far/") && !path.contains("server"), "{path}");
            let found = links.iter().find(|(link, _)| *link == path)?;
            Some(PathBuf::from(found.1))
        };
        let is_link = |path: &str| {
            let mut links = MOST_LINKS;
            follow(Path::new("/p"), Path::new(path), &read, &mut links).is_none()
        };
        for path in [
            "far",
            "far/x",
            "slashes/x",
            "long",
            "kernel",
            "two",
            "up/x",
            "../q/other",
            "/q/other",
        ] {
            assert!(is_link(path), "{path}");
        }
        for path in ["here", "disk", "round", "nothing", "./data", "../q/x"] {
            assert!(!is_link(path), "{path}");
        }
    }
}
