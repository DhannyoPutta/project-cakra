//! Sees when a file of the project changes, whoever changed it. It asks the system about each
//! file again and again, because the messages that systems send about changes do not come for
//! every disk: not for the ones of Windows under WSL, and not for shared folders.
//!
//! Nothing is read here, and nothing ever runs because of it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::project;

use super::places;
use super::session::Session;

/// How long to wait before asking again.
const PAUSE: Duration = Duration::from_millis(400);

/// Asking takes at most this part of the time of one processor: one hundredth.
const SHARE: u32 = 100;

/// Also a project with very many files is looked at in this time.
const LONGEST_PAUSE: Duration = Duration::from_secs(10);

/// So many files of a folder are asked about. In a larger one, a change of another file is
/// only seen with the next look.
const MOST: usize = 5_000;

/// Steps and Python write these by themselves.
const NOT_CONTENT: &[&str] = &["__pycache__", ".cakrawala"];

/// How long a file is and when it was changed. Nothing if it is not there.
type Sign = Option<(u64, SystemTime)>;
type Signs = BTreeMap<PathBuf, Sign>;

/// Looks at the project once, and then after each change, until the program ends.
pub fn follow(session: &Session) {
    let layout = session.folder.join(places::FOLDER);
    // Before the first look. What changes while it goes on is then seen.
    let mut looked = signs(session, false);
    session.look();
    let mut before = looked.clone();
    let mut pause = PAUSE;
    while !session.is_over.load(Ordering::SeqCst) {
        thread::sleep(pause);
        let clock = Instant::now();
        let now = signs(session, session.is_trusted());
        pause = (clock.elapsed() * SHARE).clamp(PAUSE, LONGEST_PAUSE);
        // A file that still changes is left alone, or a long download would be read all the
        // time.
        let changed = changed(&looked, &before, &now);
        if changed.iter().any(|path| !path.starts_with(&layout)) {
            looked.clone_from(&now);
            session.look();
        } else if !changed.is_empty() {
            looked.clone_from(&now);
            session.read_places();
        }
        before = now;
    }
}

/// What is not as it was at the last look, and did not change since the last time.
fn changed<'a>(looked: &'a Signs, before: &Signs, now: &'a Signs) -> Vec<&'a Path> {
    let new = now.iter().filter(|(path, sign)| {
        let is_still = before.get(*path) == Some(sign);
        is_still && looked.get(*path) != Some(sign)
    });
    let gone = looked.keys().filter(|path| !now.contains_key(*path));
    new.map(|(path, _)| path)
        .chain(gone)
        .map(PathBuf::as_path)
        .collect()
}

/// `is_trusted` is whether the user said yes to the project. Before that, it could use a link
/// to make us ask about something outside of it (D10).
fn signs(session: &Session, is_trusted: bool) -> Signs {
    let mut signs = Signs::new();
    let mut files = project::files(&session.folder);
    files.push(session.folder.join(places::FOLDER));
    for file in files {
        if !is_trusted && !is_inside(&file, &session.folder) {
            continue;
        }
        add(&mut signs, file, is_trusted);
    }
    signs
}

fn is_inside(file: &Path, folder: &Path) -> bool {
    use std::path::Component::{CurDir, Normal};
    let rest = file.strip_prefix(folder);
    let Ok(rest) = rest else {
        return false;
    };
    if !rest
        .components()
        .all(|part| matches!(part, Normal(_) | CurDir))
    {
        return false;
    }
    // Every folder on the way, because one of them could be a link too.
    let mut ways = file.ancestors().skip(1).take_while(|way| *way != folder);
    ways.all(|way| !fs::symlink_metadata(way).is_ok_and(|found| found.is_symlink()))
}

fn add(signs: &mut Signs, file: PathBuf, follows_links: bool) {
    let ask = |path: &Path| match follows_links {
        true => fs::metadata(path),
        false => fs::symlink_metadata(path),
    };
    let most = signs.len() + MOST;
    let mut open = vec![file];
    while let Some(path) = open.pop() {
        let found = ask(&path).ok();
        let is_folder = found.as_ref().is_some_and(fs::Metadata::is_dir);
        let sign = found.and_then(|found| Some((found.len(), found.modified().ok()?)));
        if is_folder && signs.len() < most {
            let room = most.saturating_sub(signs.len() + open.len());
            let entries = fs::read_dir(&path).into_iter().flatten().flatten();
            for entry in entries.take(room) {
                let name = entry.file_name();
                let is_content = !NOT_CONTENT.iter().any(|other| name == *other);
                // A link to a folder could go in circles.
                let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
                if is_content && !(is_link && follows_links && entry.path().is_dir()) {
                    open.push(entry.path());
                }
            }
            // The time of a folder also changes with what does not count.
            signs.insert(path, Some((0, SystemTime::UNIX_EPOCH)));
        } else {
            signs.insert(path, sign);
        }
    }
}
