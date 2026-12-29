//! Sees when a file of the project changes, whoever changed it. It asks the system about each
//! file again and again, because the messages that systems send about changes do not come for
//! every disk: not for the ones of Windows under WSL, and not for shared folders.
//!
//! Nothing is read here. All that can run because of it is light SQL.

use std::collections::BTreeMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::project;
use cakrawala_engine::store::Store;
use cakrawala_engine::stories;
use cakrawala_engine::views;

use super::places;
use super::proposals;
use super::session::Session;
use crate::ask;

/// How long to wait before asking again.
const PAUSE: Duration = Duration::from_millis(400);

/// Asking takes at most this part of the time of one processor: one hundredth.
const SHARE: u32 = 100;

/// Also a project with very many files is looked at in this time.
const LONGEST_PAUSE: Duration = Duration::from_secs(10);

/// After a mistake of ours. The terminal gets a message each time.
const AFTER_A_MISTAKE: Duration = Duration::from_secs(5);

/// So many files of a folder are asked about. In a larger one, a change of another file is
/// only seen with the next look.
const MOST: usize = 5_000;

/// Steps and Python write these by themselves.
const NOT_CONTENT: &[&str] = &["__pycache__", ".cakrawala"];

/// How long a file is and when it was changed. Nothing if it is not there.
type Sign = Option<(u64, SystemTime)>;
pub type Signs = BTreeMap<PathBuf, Sign>;

/// How everything was at one moment.
#[derive(Clone)]
struct Look {
    files: Signs,
    /// Of the cards, the views, the charts and the stories.
    places: Signs,
    /// What agents propose. All of it is in the user's own folder.
    proposals: Signs,
    records: Signs,
}

impl Look {
    fn new(session: &Session) -> Self {
        let mut places = Signs::new();
        for folder in [
            places::FOLDER,
            views::FOLDER,
            views::charts::FOLDER,
            stories::FOLDER,
        ] {
            // A link there is never used, so nobody has to know what is behind it.
            ask_about(&mut places, session.folder.join(folder), session, false);
        }
        Self {
            files: files(session),
            places,
            proposals: proposals(session),
            records: records(session),
        }
    }
}

#[derive(Default)]
struct Follower {
    /// How it was at the last look at the project, and when it was last asked.
    known: Option<(Look, Look)>,
    /// How long it took to ask the last time.
    took: Duration,
}

impl Follower {
    /// Asks once, and looks at the project if something is new. Gives how long to wait.
    fn step(&mut self, session: &Arc<Session>) -> Duration {
        let clock = Instant::now();
        // Both before the look at the disk. A run that ends later is met the next time.
        let was_running = session.is_running();
        if let (Some(records), Some((looked, _))) = (session.take_records(), &mut self.known) {
            looked.records = records;
        }
        let now = Look::new(session);
        session.look_elsewhere();
        let took = clock.elapsed();
        let pause = pause_after(took, std::mem::replace(&mut self.took, took));
        let Some((mut looked, before)) = self.known.take() else {
            // From before the first look. What changes while it goes on is then seen.
            self.known = Some((now.clone(), now.clone()));
            session.look();
            session.run_light(&now.files);
            session.follow_tries();
            return pause;
        };
        // A file that still changes is left alone, or a long download would be read all the
        // time.
        let has_new_files = has_changed(&looked.files, &before.files, &now.files);
        let has_new_places = has_changed(&looked.places, &before.places, &now.places);
        let has_new_proposals = has_changed(&looked.proposals, &before.proposals, &now.proposals);
        // Our own runs change them all the time, and look by themselves.
        let has_new_records =
            !was_running && has_changed(&looked.records, &before.records, &now.records);
        let looks =
            has_new_files || has_new_records || has_new_places && session.has_other_charts();
        if looks {
            looked = now.clone();
        } else {
            if has_new_places {
                looked.places.clone_from(&now.places);
            }
            if has_new_proposals {
                looked.proposals.clone_from(&now.proposals);
            }
        }
        let is_still = looked.files == now.files;
        // Before the look, so that one that ends in a mistake is not tried again and again.
        self.known = Some((looked, now.clone()));
        if looks {
            session.look_at_change(&now.files, &now.records);
        } else {
            if has_new_places {
                session.read_places();
            }
            if has_new_proposals {
                session.read_proposals();
            }
        }
        if is_still {
            session.run_light(&now.files);
            session.follow_tries();
        }
        pause
    }
}

/// Looks at the project once, and then after each change, until the program ends.
pub fn follow(session: &Arc<Session>) {
    let mut follower = Follower::default();
    go_on(session, || follower.step(session));
}

/// Also after a mistake of ours, or the board would stay as it is without a word.
fn go_on(session: &Session, mut step: impl FnMut() -> Duration) {
    while !session.is_over.load(Ordering::SeqCst) {
        let pause = catch_unwind(AssertUnwindSafe(&mut step));
        thread::sleep(pause.unwrap_or_else(|_| {
            session.say_broken();
            AFTER_A_MISTAKE
        }));
    }
}

/// What is not as it was at the last look, and did not change since the last time.
fn has_changed(looked: &Signs, before: &Signs, now: &Signs) -> bool {
    let is_new = now.iter().any(|(path, sign)| {
        let is_still = before.get(path) == Some(sign);
        is_still && looked.get(path) != Some(sign)
    });
    is_new || looked.keys().any(|path| !now.contains_key(path))
}

/// The files that the project names.
pub fn files(session: &Session) -> Signs {
    let is_trusted = session.is_trusted();
    let mut signs = Signs::new();
    for file in project::files(&session.folder) {
        ask_about(&mut signs, file, session, is_trusted);
    }
    signs
}

/// What changes with a run, a yes or a login, also in a terminal. The records of runs are in
/// the project, so a link there is never followed (D10).
pub fn records(session: &Session) -> Signs {
    let mut signs = Signs::new();
    let approved = ask::approvals().map(|approvals| approvals.place(&session.folder));
    if let Ok(Ok(approved)) = approved {
        let found = fs::metadata(&approved).ok();
        signs.insert(approved, sign(found.as_ref()));
    }
    if let Ok(logins) = ask::logins() {
        let found = fs::metadata(logins.file()).ok();
        signs.insert(logins.file().to_owned(), sign(found.as_ref()));
    }
    for path in Store::new(&session.folder).records() {
        if is_inside(&path, &session.folder) {
            let found = fs::symlink_metadata(&path).ok();
            signs.insert(path, sign(found.as_ref()));
        }
    }
    signs
}

/// Nobody hears of them before the yes.
fn proposals(session: &Session) -> Signs {
    match session.is_trusted() {
        true => signs_of(proposals::signs(&session.folder)),
        false => Signs::new(),
    }
}

/// How these files are right now.
pub fn signs_of(files: Vec<PathBuf>) -> Signs {
    let signs = files.into_iter().map(|path| {
        let found = fs::symlink_metadata(&path).ok();
        (path, sign(found.as_ref()))
    });
    signs.collect()
}

fn sign(found: Option<&fs::Metadata>) -> Sign {
    found.and_then(|found| Some((found.len(), found.modified().ok()?)))
}

/// `is_trusted` is whether the user said yes to the project. Before that, it could use a link
/// to make us ask about something outside of it (D10).
fn ask_about(signs: &mut Signs, file: PathBuf, session: &Session, is_trusted: bool) {
    if is_trusted || is_inside(&file, &session.folder) {
        add(signs, file, is_trusted);
    }
}

fn is_inside(file: &Path, folder: &Path) -> bool {
    let is_link = |way: &Path| fs::symlink_metadata(way).is_ok_and(|found| found.is_symlink());
    is_inside_without(file, folder, is_link)
}

/// Without links on the way.
fn is_inside_without(file: &Path, folder: &Path, is_link: impl Fn(&Path) -> bool) -> bool {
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
    // Every folder on the way, because one of them could be a link too. From the outside in,
    // or the question about an inner one would already go through a link around it.
    let ways = file.ancestors().skip(1).take_while(|way| *way != folder);
    let ways: Vec<&Path> = ways.collect();
    let mut ways = ways.into_iter().rev();
    ways.all(|way| !is_link(way))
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
        let sign = sign(found.as_ref());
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

/// How long to wait after asking took so long, now and the time before. The shorter one counts,
/// because anything else on the computer can hold up one of them.
fn pause_after(took: Duration, before: Duration) -> Duration {
    (took.min(before) * SHARE).clamp(PAUSE, LONGEST_PAUSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_slow_moment_of_the_computer_makes_nobody_wait() {
        let [quick, slow] = [2, 60].map(Duration::from_millis);
        assert_eq!(pause_after(slow, quick), PAUSE);
        assert_eq!(pause_after(quick, slow), PAUSE);
        // But if it always takes long, it is asked less often.
        assert_eq!(pause_after(slow, slow), slow * SHARE);
        assert_eq!(pause_after(slow * 100, slow * 100), LONGEST_PAUSE);
    }

    #[test]
    fn nothing_behind_a_link_is_asked_about() {
        let asked = std::cell::RefCell::new(Vec::new());
        let is_link = |way: &Path| {
            asked.borrow_mut().push(way.to_owned());
            way == Path::new("/p/far")
        };
        let folder = Path::new("/p");
        assert!(!is_inside_without(
            Path::new("/p/far/sub/x.csv"),
            folder,
            is_link
        ));
        assert_eq!(asked.take(), [Path::new("/p/far")]);
        assert!(is_inside_without(
            Path::new("/p/a/b/x.csv"),
            folder,
            is_link
        ));
        assert_eq!(asked.take(), [Path::new("/p/a"), Path::new("/p/a/b")]);
    }

    #[test]
    fn a_mistake_of_ours_is_said_and_following_goes_on() {
        let folder = tempfile::tempdir().expect("folder");
        let session = Session::new(folder.path(), tokio::sync::watch::Sender::new(()), false)
            .expect("a session");
        let mut times = 0;
        go_on(&session, || {
            times += 1;
            if times > 1 {
                session.is_over.store(true, Ordering::SeqCst);
                return Duration::ZERO;
            }
            panic!("on purpose");
        });
        assert_eq!(times, 2);
        let state = session.state().expect("nobody waits for ever");
        let trouble = state["trouble"].as_str().expect("a text");
        assert!(trouble.contains("a bug on our side"), "{trouble}");
    }
}
