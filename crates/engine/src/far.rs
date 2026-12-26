//! Finds links to other computers without following them. Windows contacts the other
//! computer as soon as anyone looks behind such a link, and tells it who the user is. A
//! project from a stranger could do that before the user said yes to anything (D10).

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::project::is_on_another_computer;

/// The end of a sentence about such a link.
pub(crate) const LINK: &str = "is a link to another computer, which is not supported";

/// As many links in a row as Windows follows. Nobody knows where more of them lead.
const MOST_LINKS: usize = 63;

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

/// Every link to another computer right in this folder of ours. It comes with a project, so a
/// stranger can have put them there.
pub(crate) fn links_in(folder: &Path) -> Vec<PathBuf> {
    if !cfg!(windows) || fs::symlink_metadata(folder).is_ok_and(|found| found.is_symlink()) {
        return Vec::new();
    }
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let links = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_symlink()));
    let links = links.map(|entry| entry.path());
    links.filter(|link| is_link(folder, link)).collect()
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
        if let Some(to) = read(&real) {
            *links = links.checked_sub(1)?;
            if is_far(&to) {
                return None;
            }
            real.pop();
            real = follow(&real, &to, read, links)?;
        }
    }
    Some(real)
}

/// Windows writes complete paths of its own disks also as `\\?\C:\x` or `\\?\Volume{ID}\x`.
/// Everything else that begins like that can lead away, such as `\\?\UNC\server\share`.
fn is_far(target: &Path) -> bool {
    let target = target.to_string_lossy().replace('\\', "/");
    let own = ["//?/", "//./", "/??/"];
    match own.iter().find_map(|start| target.strip_prefix(start)) {
        Some(rest) => {
            let is_disk =
                rest.starts_with(|c: char| c.is_ascii_alphabetic()) && rest[1..].starts_with(':');
            !is_disk && !rest.to_ascii_lowercase().starts_with("volume{")
        }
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
            ("/p/device", "\\\\?\\GLOBALROOT\\Device\\Mup\\server\\share"),
            ("/p/two", "far"),
            ("/p/up", "sub/../two"),
            ("/p/here", "data/x.csv"),
            ("/p/disk", "\\\\?\\C:\\data"),
            ("/p/volume", "\\\\?\\Volume{1-2}\\data"),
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
            "device",
            "round",
            "two",
            "up/x",
            "../q/other",
            "/q/other",
        ] {
            assert!(is_link(path), "{path}");
        }
        for path in ["here", "disk", "volume", "nothing", "./data", "../q/x"] {
            assert!(!is_link(path), "{path}");
        }
    }
}
