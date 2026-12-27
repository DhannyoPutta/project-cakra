//! Looks around in folders before anything reads them: where they lead, and what is
//! hidden in them. For an agent it keeps to the places that the user said yes to, goes
//! through each folder once, and stops when nobody pays for the question any more.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::files::{self, Belongs, is_hidden, named};

/// Tools leave these behind in many projects, and nobody keeps a password in them.
const HARMLESS: &[&str] = &[".gitkeep", ".gitignore", ".DS_Store"];

/// The user may look everywhere, and always sees what is there now. That is the default.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scout {
    question: Option<Arc<Question>>,
    /// The places outside the project that an agent may look at.
    allowed: Vec<PathBuf>,
    /// Whether a data file can be missing. Then nothing may run or be taken.
    without_data: bool,
}

/// One question of an agent, which can be about a project and a branch of it.
#[derive(Debug)]
struct Question {
    stop: Arc<AtomicBool>,
    walked: Mutex<HashMap<PathBuf, Walked>>,
}

/// Also remembers that a folder could not be listed, and why.
type Walked = Result<Arc<[Special]>, (ErrorKind, String)>;

/// A link, or something with a hidden name.
#[derive(Debug)]
struct Special {
    /// Relative, with `/` on every system. A folder ends in `/`.
    name: String,
    path: PathBuf,
    is_link: bool,
}

impl Scout {
    /// For an agent. It looks at nothing outside the project before `with` says so.
    pub fn for_agent(stop: Arc<AtomicBool>) -> Self {
        let walked = Mutex::default();
        Self {
            question: Some(Arc::new(Question { stop, walked })),
            ..Self::default()
        }
    }

    /// The same question, with these places outside the project.
    pub fn with(&self, allowed: Vec<PathBuf>) -> Self {
        Self {
            question: self.question.clone(),
            allowed,
            without_data: self.without_data,
        }
    }

    /// For the user, who only wants to see what the project file and the code say.
    pub fn without_data() -> Self {
        Self {
            without_data: true,
            ..Self::default()
        }
    }

    pub fn lets_data_miss(&self) -> bool {
        self.without_data
    }

    pub fn is_for_agent(&self) -> bool {
        self.question.is_some()
    }

    /// Fails when nobody pays for this any more. For everything that takes long.
    pub fn go_on(&self) -> io::Result<()> {
        match &self.question {
            Some(question) if question.stop.load(Ordering::Relaxed) => {
                // Not `Interrupted`: whoever reads a file tries again after that.
                Err(io::Error::other("it was stopped"))
            }
            _ => Ok(()),
        }
    }

    /// Whether anyone may find out if there is something in this place.
    pub fn may_look(&self, path: &Path, project: &Path) -> io::Result<bool> {
        if !self.is_for_agent() {
            return Ok(true);
        }
        let real = place(path)?;
        let is_in = |outer: &Path| real.starts_with(outer);
        Ok(is_in(&project.canonicalize()?) || self.allowed.iter().any(|allowed| is_in(allowed)))
    }

    /// The links in a folder of the user, however deep. None for a file.
    pub fn links(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        let found = self.specials(path)?;
        let links = found.iter().filter(|found| found.is_link);
        Ok(links.map(|link| link.path.clone()).collect())
    }

    /// Every place outside of `inside` that this file or folder leads to, itself first
    /// and then its links by name. What is in one of these places already is left out.
    pub fn outside(&self, path: &Path, inside: &Path) -> io::Result<Vec<PathBuf>> {
        if !self.may_look(path, inside)? {
            return Ok(vec![place(path)?]);
        }
        let mut known = HashSet::from([inside.canonicalize()?]);
        let mut places = Vec::new();
        for path in [path.to_owned()].into_iter().chain(self.links(path)?) {
            self.go_on()?;
            let real = path.canonicalize().map_err(|error| named(&path, error))?;
            if !real.ancestors().any(|place| known.contains(place)) {
                known.insert(real.clone());
                places.push(real);
            }
        }
        Ok(places)
    }

    /// What is hidden in a file or folder of the project, by its name or behind a link,
    /// and where that really is. A hidden folder counts as one. For an agent also what is
    /// hidden below a place outside that the user said yes to.
    pub fn hidden(&self, project: &Path, path: &str) -> io::Result<Vec<(String, PathBuf)>> {
        let full = project.join(path);
        if !self.may_look(&full, project)? {
            return Ok(Vec::new());
        }
        let inside = project.canonicalize()?;
        let mut known = HashSet::new();
        let mut found = Vec::new();
        let mut look = |name: String, place: &Path| -> io::Result<()> {
            self.go_on()?;
            let real = place.canonicalize().map_err(|error| named(place, error))?;
            let is_known = real.ancestors().any(|place| known.contains(place));
            let around = |path: &Path| is_hidden(path.parent().unwrap_or(path));
            let is_harmless = |path: &Path| {
                let is_one = HARMLESS.iter().any(|name| path.ends_with(name));
                real.is_file() && is_one && !around(path)
            };
            let is_secret = |path: &Path| is_hidden(path) && !is_harmless(path);
            // Of a place that the user knows, only what is below it counts.
            let places = [&inside].into_iter().chain(&self.allowed);
            let mut below = places.filter_map(|place| real.strip_prefix(place).ok());
            let first = below.next();
            let behind = first.is_some_and(is_secret) && below.all(is_secret);
            // A link with a harmless name can lead to anything.
            let is_link = fs::symlink_metadata(place)?.is_symlink();
            let is_named = |path: &Path| is_hidden(path) && (is_link || !is_harmless(path));
            // In a complete path, only the part in the project counts.
            let written = Path::new(&name);
            let written = written.strip_prefix(project).unwrap_or(written);
            let written = written.strip_prefix(&inside).unwrap_or(written);
            let is_named = match written.is_relative() {
                true => is_named(written),
                false => self.is_for_agent() && place.strip_prefix(&full).is_ok_and(is_named),
            };
            if !is_known && (is_named || behind) {
                known.insert(real.clone());
                found.push((name, real));
            }
            Ok(())
        };
        look(path.to_owned(), &full)?;
        let folder = path.trim_end_matches('/');
        for special in self.specials(&full)?.iter() {
            look(format!("{folder}/{}", special.name), &special.path)?;
        }
        Ok(found)
    }

    /// Whether a path of the project leads to something hidden, by where it leads alone.
    /// The answer is the same whether anything is there or not. Of a place outside that the
    /// user said yes to, only what is below it counts.
    pub fn is_hidden_place(&self, project: &Path, path: &str) -> io::Result<bool> {
        let inside = project.canonicalize()?;
        let mut own = inside.clone();
        own.extend(path.split('/'));
        let real = place(&own)?;
        let is_harmless = |path: &Path| {
            let around = path.parent().unwrap_or(path);
            HARMLESS.iter().any(|name| path.ends_with(name)) && !is_hidden(around)
        };
        let is_secret = |path: &Path| is_hidden(path) && !is_harmless(path);
        let places = [&inside].into_iter().chain(&self.allowed);
        let mut below = places.filter_map(|place| real.strip_prefix(place).ok());
        let first = below.next();
        let behind = first.is_some_and(is_secret) && below.all(is_secret);
        // A link with a harmless name can lead to anything.
        let path = Path::new(path);
        Ok(behind || is_hidden(path) && (real != own || !is_harmless(path)))
    }

    /// None for a file.
    fn specials(&self, folder: &Path) -> io::Result<Arc<[Special]>> {
        if !folder.is_dir() {
            return Ok(Arc::default());
        }
        let Some(question) = &self.question else {
            return self.walk(folder);
        };
        // One at a time, so that two cannot go through the same folder.
        let mut walked = question.walked.lock();
        let walked = walked.as_mut().unwrap_or_else(PoisonError::get_mut);
        if let Some(known) = walked.get(folder) {
            return known
                .clone()
                .map_err(|(kind, message)| io::Error::new(kind, message));
        }
        let found = self.walk(folder);
        let known = match &found {
            Ok(found) => Ok(Arc::clone(found)),
            Err(error) => Err((error.kind(), error.to_string())),
        };
        walked.insert(folder.to_owned(), known);
        found
    }

    fn walk(&self, folder: &Path) -> io::Result<Arc<[Special]>> {
        let entries = files::list_with(folder, Belongs::ToUser, &mut |_| self.go_on())?;
        let entries = entries.into_iter();
        let special = entries.filter(|entry| entry.is_link || is_hidden(Path::new(&entry.name)));
        let special = special.map(|entry| Special {
            name: entry.name,
            path: entry.path,
            is_link: entry.is_link,
        });
        Ok(special.collect())
    }
}

/// Where a path leads, also if nothing is there. Then it is the place where something
/// would be, also behind a link.
pub(crate) fn place(path: &Path) -> io::Result<PathBuf> {
    place_with(path, &mut { MOST_LINKS })
}

/// As many links in a row as Linux follows. After that, they go round in a circle.
const MOST_LINKS: usize = 40;

fn place_with(path: &Path, links: &mut usize) -> io::Result<PathBuf> {
    let mut real = PathBuf::new();
    for part in std::path::absolute(path)?.components() {
        match part {
            Component::ParentDir => {
                real.pop();
            }
            part => real.push(part),
        }
        // On Windows, `C:` alone is the folder where we are.
        if !real.has_root() {
            continue;
        }
        if let Ok(found) = real.canonicalize() {
            real = found;
        } else if *links > 0
            && let Ok(to) = fs::read_link(&real)
        {
            *links -= 1;
            real.pop();
            real = place_with(&real.join(to), links)?;
        }
    }
    Ok(real)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_goes_through_a_folder_once_and_not_outside() {
        let folder = tempfile::tempdir().expect("folder");
        let place = |name: &str| folder.path().join(name);
        for name in ["project/data", "shared"] {
            fs::create_dir_all(place(name)).expect("folders");
        }
        fs::write(place("shared/.env"), "").expect("write");
        fs::write(place("project/data/.env"), "").expect("write");
        let project = place("project");
        let stop = Arc::new(AtomicBool::new(false));
        let agent = Scout::for_agent(Arc::clone(&stop));
        let count = |scout: &Scout, path: &str| scout.hidden(&project, path).map(|all| all.len());

        assert_eq!(count(&agent, "data").expect("readable"), 1);
        fs::write(place("project/data/.other"), "").expect("write");
        assert_eq!(count(&agent, "data").expect("readable"), 1);
        assert_eq!(count(&Scout::default(), "data").expect("readable"), 2);

        // It says the same about a place with something in it and one without.
        assert_eq!(count(&agent, "../shared").expect("readable"), 0);
        for name in ["shared", "nothing"] {
            let real = folder.path().canonicalize().expect("a folder").join(name);
            let found = agent.outside(&place(name), &project).expect("readable");
            assert_eq!(found, std::slice::from_ref(&real));
            assert_eq!(
                agent.with(vec![real]).may_look(&place(name), &project).ok(),
                Some(true)
            );
        }
        let shared = place("shared").canonicalize().expect("a folder");
        let agent = agent.with(vec![shared]);
        assert_eq!(count(&agent, "../shared").expect("readable"), 1);

        // A link leads to the same place whether anything is there or not.
        #[cfg(unix)]
        for (name, to) in [("there", "shared"), ("gone", "nothing"), ("round", "round")] {
            let link = place("project").join(name);
            std::os::unix::fs::symlink(place("project/..").join(to), &link).expect("link");
            let is_open = agent.may_look(&link, &project).expect("readable");
            assert_eq!(is_open, name == "there", "{name}");
        }

        stop.store(true, Ordering::Relaxed);
        count(&agent, "data").expect_err("nobody pays");
        let folder = place("project");
        assert!(agent.links(&folder).is_err());
    }
}
