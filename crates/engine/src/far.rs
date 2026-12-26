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

/// Every link where we read files of our own without a question. `ours` is a `.cakrawala`. It
/// can come with a project, and we never put links there. A link to another folder of the
/// project counts too, because that can hold one to another computer.
pub(crate) fn links_in(ours: &Path) -> Vec<PathBuf> {
    let is_link = |path: &Path| fs::symlink_metadata(path).is_ok_and(|found| found.is_symlink());
    if is_link(ours) {
        return vec![ours.to_owned()];
    }
    let mut links = Vec::new();
    for folder in [ours.to_owned(), ours.join("keys"), ours.join("looks")] {
        // This one is in the list already.
        if is_link(&folder) {
            continue;
        }
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let entries = entries.map(|entry| entry.path());
        links.extend(entries.filter(|entry| is_link(entry)));
    }
    links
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

    /// On other systems too, because Windows lets not everybody make links.
    #[cfg(unix)]
    #[test]
    fn no_link_hides_another_one_in_our_folder() {
        use std::os::unix::fs::symlink;

        let project = tempfile::tempdir().expect("folder");
        let at = |path: &str| project.path().join(path);
        let ours = at(".cakrawala");
        assert!(links_in(&ours).is_empty());
        fs::create_dir_all(at("stuff/keys")).expect("create");
        symlink("//server/share", at("stuff/keys/x.json")).expect("link");
        symlink("stuff", &ours).expect("link");
        assert_eq!(links_in(&ours), std::slice::from_ref(&ours));

        fs::remove_file(&ours).expect("delete");
        fs::create_dir_all(ours.join("looks")).expect("create");
        fs::write(ours.join("looks/y.json"), "").expect("write");
        assert!(links_in(&ours).is_empty());
        symlink("../stuff/keys", ours.join("keys")).expect("link");
        symlink("../../a.csv", ours.join("looks/x.json")).expect("link");
        assert_eq!(
            links_in(&ours),
            [ours.join("keys"), ours.join("looks/x.json")]
        );
    }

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
