//! Changes several files of the user together: all of them or none, with the versions from
//! before next to them. If the computer goes off in the middle, `taking` finds that out.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::BEFORE;
use super::taking::{Note, Planned};
use crate::approval::visible;
use crate::files::{self, Content};
use crate::moved;
use crate::store::{self, ROOT, Store, if_exists};

/// How long to wait until nobody reads the results any more.
const PATIENCE: Duration = Duration::from_secs(5);

/// A file that would change.
pub(crate) struct Edit {
    pub path: String,
    /// Nothing if it is new.
    pub before: Option<Vec<u8>>,
    pub now: Vec<u8>,
    /// Whether it can be started as a program before, if that counts and is known.
    pub could_start: Option<bool>,
    /// Whether it can after this. Nothing if that stays.
    pub starts: Option<bool>,
}

impl Edit {
    pub fn has_same_bytes(&self) -> bool {
        self.before.as_ref() == Some(&self.now)
    }

    fn planned(&self) -> Planned {
        let before = self.before.as_ref();
        Planned {
            path: self.path.clone(),
            before: before.map(|bytes| Content::of(bytes, self.could_start)),
            now: Content::of(&self.now, self.starts.or(self.could_start)),
        }
    }
}

/// Says what all of these would do together: it is another id as soon as one file is
/// different, before or after.
pub(crate) fn id(edits: &[Edit]) -> String {
    let mut hasher = blake3::Hasher::new();
    for edit in edits {
        let before = edit.before.as_deref().unwrap_or_default();
        for part in [edit.path.as_bytes(), before, &edit.now] {
            hasher.update(&(part.len() as u64).to_le_bytes());
            hasher.update(part);
        }
        let starts = match edit.starts {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        hasher.update(&[u8::from(edit.before.is_some()), starts]);
    }
    hasher.finalize().to_string()
}

pub(crate) struct Edits<'a> {
    /// The user's own folder.
    pub home: &'a Path,
    /// The project.
    pub folder: &'a Path,
    pub all: &'a [Edit],
    /// What to do if a file is not as it was shown.
    pub again: &'a str,
}

impl Edits<'_> {
    /// Nothing else may use the store until the end. Waits a little for whoever only looks at
    /// it, such as the board.
    pub fn alone(&self, store: &Store) -> Result<File, String> {
        let until = Instant::now() + PATIENCE;
        loop {
            let alone = store
                .alone()
                .map_err(|error| format!("nothing was changed: {error}"))?;
            if let Some(alone) = alone {
                return Ok(alone);
            }
            if store.is_running() {
                return Err("nothing was changed, because this project is running now; try again when that has ended".to_owned());
            }
            if Instant::now() > until {
                return Err("nothing was changed, because the results of this project are being used right now; try again in a moment".to_owned());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Changes the files, and returns where the versions from before are. If one cannot be
    /// changed, all are put back. `name` says whose they are, and `before_file` is called right
    /// before each file changes.
    pub fn write(
        &self,
        name: &str,
        store: &Store,
        _: &File,
        mut before_file: impl FnMut(usize),
    ) -> Result<PathBuf, String> {
        let problem = |error: io::Error| format!("nothing was changed: {error}");
        let mut places = Vec::new();
        for edit in self.all {
            let place = self.place(edit);
            places.push(place.map_err(|why| format!("nothing was changed: {why}"))?);
        }
        // Everything that needs room on the disk comes first, also what is needed to go
        // back.
        let draft = store.draft().map_err(problem)?;
        let new = |number: usize| draft.file(&format!("new-{number}"));
        let old = |number: usize| draft.file(&format!("old-{number}"));
        for (number, (edit, place)) in self.all.iter().zip(&places).enumerate() {
            write_new(&new(number), &edit.now).map_err(problem)?;
            if let Some(before) = &edit.before {
                write_new(&old(number), before).map_err(problem)?;
                let rights = fs::metadata(place).map_err(problem)?.permissions();
                for path in [new(number), old(number)] {
                    fs::set_permissions(path, rights.clone()).map_err(problem)?;
                }
            }
            if let Some(starts) = edit.starts {
                files::let_start(&new(number), starts).map_err(problem)?;
            }
        }
        let before = store
            .own_folder(&format!("{BEFORE}/{name}"))
            .map_err(problem)?;
        let kept = self.all.iter().filter_map(|edit| {
            let old = edit.before.as_ref()?;
            let place = before.join(&edit.path);
            let done = write_new(&place, old).and_then(|()| match edit.could_start {
                Some(true) => files::let_start(&place, true),
                _ => Ok(()),
            });
            Some(done)
        });
        let files: Vec<Planned> = self.all.iter().map(Edit::planned).collect();
        let kept = kept.collect::<io::Result<Vec<()>>>();
        let noted = kept.and_then(|_| Note::leave(self.home, self.folder, name, &before, &files));
        let note = match noted {
            Ok(note) => note,
            Err(error) => {
                // Nobody should take half of them for the versions from before.
                let _ = store::remove(&before);
                return Err(problem(error));
            }
        };

        let change = |number: usize| {
            let edit = &self.all[number];
            let place = &places[number];
            let folder = place.parent().map_or(Ok(()), fs::create_dir_all);
            let problem =
                |error: io::Error| format!("could not write `{}`: {error}", visible(&edit.path));
            folder.map_err(problem)?;
            // All that came before took a while, and the user can have saved something.
            if self.place(edit)? != *place {
                return Err(format!(
                    "`{}` leads somewhere else now",
                    visible(&edit.path)
                ));
            }
            match &edit.before {
                Some(_) => moved::rename(&new(number), place),
                None => put_new(&new(number), place),
            }
            .map_err(problem)
        };
        for number in 0..self.all.len() {
            before_file(number);
            let Err(what) = change(number) else {
                continue;
            };
            let undone = (0..number).rev().map(|number| {
                let (edit, place) = (&self.all[number], &places[number]);
                // What the user saved there since then is theirs.
                let is_ours = if_exists(fs::read(place))?.is_some_and(|now| now == edit.now);
                match &edit.before {
                    _ if !is_ours => Ok(()),
                    Some(_) => moved::rename(&old(number), place),
                    None => store::remove(place),
                }
            });
            let undone = undone.collect::<io::Result<Vec<()>>>();
            return Err(match undone {
                Ok(_) => {
                    let _ = store::remove(&note);
                    let _ = store::remove(&before);
                    format!("nothing was changed: {what}")
                }
                Err(_) => format!(
                    "{what}. Some files are changed; your versions from before are in {}",
                    before.display()
                ),
            });
        }
        let _ = store::remove(&note);
        Ok(before)
    }

    /// Where a file of the user really is, or why it cannot change. It has to be as it was
    /// shown.
    fn place(&self, edit: &Edit) -> Result<PathBuf, String> {
        let shown = visible(&edit.path);
        let refuse = |why: &str| format!("`{shown}` {why}");
        let parts = files::inside(&edit.path).map_err(|why| refuse(&why))?;
        if parts[0].eq_ignore_ascii_case(ROOT) {
            return Err(refuse("belongs to Cakrawala"));
        }
        let problem = |error: io::Error| refuse(&format!("cannot be looked at: {error}"));
        let folder = self.folder.canonicalize().map_err(problem)?;
        let path = folder.join(parts.join("/"));
        // The part of the way that is there already, without links.
        let there = path.ancestors().find(|place| place.exists());
        let there = there.unwrap_or(&folder);
        let real = there.canonicalize().map_err(problem)?;
        if !real.starts_with(&folder) || real.starts_with(folder.join(ROOT)) {
            return Err(refuse("leads out of the project"));
        }
        let rest = path.strip_prefix(there).unwrap_or(Path::new(""));
        let real = match rest.as_os_str().is_empty() {
            true => real,
            false => real.join(rest),
        };
        let now = if_exists(fs::read(&real)).map_err(problem)?;
        let starts = if_exists(fs::metadata(&real)).map_err(problem)?;
        let starts = starts.as_ref().and_then(files::starts);
        let is_same_right = edit.could_start.is_none() || edit.could_start == starts;
        match now == edit.before && is_same_right {
            true => Ok(real),
            false => Err(refuse(&format!("changed in the meantime. {}", self.again))),
        }
    }
}

/// Gives a new file its place. What the user made there in this moment stays.
pub(super) fn put_new(new: &Path, place: &Path) -> io::Result<()> {
    match fs::hard_link(new, place) {
        // The other name goes away with the draft.
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
        // Not every disk can do that.
        Err(_) => moved::rename(new, place),
    }
}

pub(super) fn write_new(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = fs::File::create_new(path)?;
    file.write_all(content)?;
    file.sync_all()
}
