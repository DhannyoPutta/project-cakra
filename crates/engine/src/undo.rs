//! Brings back what one delete on the board took away. Whoever deletes keeps the few files that
//! it changes in memory: what was in them before, and what the delete left. They come back only
//! if all of them are still as the delete left them, so nobody loses what they wrote since then.
//!
//! The names are ours: the project file, and the small files of a card. None comes from the page.

use std::fs::{self, File, Permissions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::approval::visible;
use crate::edit::version_of;
use crate::files;
use crate::store::if_exists;

/// The longest file that is kept, in bytes. All of these are small.
const LONGEST: u64 = 4 * 1024 * 1024;

/// One file that a delete changed.
#[derive(Debug)]
pub struct Kept {
    /// From the folder of the project on, with `/`.
    name: String,
    before: Vec<u8>,
    /// What the delete left. Nothing if the file is gone.
    after: Option<Vec<u8>>,
    /// Who may do what with a file that is gone.
    rights: Option<Permissions>,
}

/// Why nothing came back.
#[derive(Debug, PartialEq)]
pub enum No {
    /// Somebody changed one of the files. It says which one.
    Changed(String),
    /// It can work the next time.
    Trouble(String),
}

impl Kept {
    /// A file that is about to go. Nothing if it is not there.
    pub fn going(folder: &Path, name: &str) -> io::Result<Option<Self>> {
        let Some(before) = read(folder, name)? else {
            return Ok(None);
        };
        let rights = fs::metadata(place(folder, name)?)?.permissions();
        Ok(Some(Self {
            name: name.to_owned(),
            before,
            after: None,
            rights: Some(rights),
        }))
    }

    /// A file that is still there and says something else now.
    pub fn changed(name: &str, before: &str, after: &str) -> Self {
        Self {
            name: name.to_owned(),
            before: before.as_bytes().to_vec(),
            after: Some(after.as_bytes().to_vec()),
            rights: None,
        }
    }

    /// Lets a file that is gone go along with a change to the others of its kind, such as a new
    /// name of a step. Nothing is different without a new text.
    pub fn follow(&mut self, change: impl FnOnce(&str) -> Option<String>) {
        let text = std::str::from_utf8(&self.before).ok();
        if let (None, Some(new)) = (&self.after, text.and_then(change)) {
            self.before = new.into_bytes();
        }
    }

    /// The same if its name also says what it is about. `change` gets both and gives both.
    pub fn follow_to(&mut self, change: impl FnOnce(&str, &str) -> Option<(String, String)>) {
        let text = std::str::from_utf8(&self.before).ok();
        let new = text.and_then(|text| change(&self.name, text));
        if let (None, Some((name, text))) = (&self.after, new) {
            self.name = name;
            self.before = text.into_bytes();
        }
    }

    /// Whether it is directly in this folder of the project.
    pub fn is_in(&self, folder: &str) -> bool {
        let parts = self.name.rsplit_once('/');
        parts.is_some_and(|(around, _)| around == folder)
    }

    /// Whether this is the version of the file that somebody saw.
    pub fn is_version(&self, version: &str) -> bool {
        version_of(&self.before) == version
    }

    /// Whether a file that should have gone is still there as it was, so nothing of it is lost.
    pub fn has_stayed(&self, folder: &Path) -> bool {
        self.after.is_none()
            && read(folder, &self.name).is_ok_and(|now| now.as_ref() == Some(&self.before))
    }

    /// Says no if the file is not as the delete left it.
    fn is_as_left(&self, folder: &Path) -> Result<(), No> {
        let shown = visible(&self.name);
        match read(folder, &self.name) {
            Ok(now) if now == self.after => Ok(()),
            Ok(_) => Err(No::Changed(format!("`{shown}` changed after that"))),
            // Another program can have it open for a moment.
            Err(error) => Err(No::Trouble(format!("Could not read `{shown}`: {error}"))),
        }
    }

    /// The new text next to where it goes, so that nobody ever sees half of it.
    fn draft(&self, folder: &Path) -> io::Result<(NamedTempFile, PathBuf)> {
        let place = place(folder, &self.name)?;
        let around = place.parent().unwrap_or(folder);
        if if_exists(fs::symlink_metadata(around))?.is_none() {
            fs::create_dir(around)?;
        }
        let rights = match &self.rights {
            Some(rights) => rights.clone(),
            None => fs::metadata(&place)?.permissions(),
        };
        if self.after.is_some() && rights.readonly() {
            // Another file in its place would go around that.
            return Err(io::Error::other("it is read-only"));
        }
        let mut draft = NamedTempFile::new_in(around)?;
        draft.write_all(&self.before)?;
        draft.as_file().sync_all()?;
        fs::set_permissions(draft.path(), rights)?;
        Ok((draft, place))
    }

    fn bring_back(&self, folder: &Path) -> Result<(), No> {
        let shown = visible(&self.name);
        let trouble = |error: io::Error| No::Trouble(format!("Could not write `{shown}`: {error}"));
        let (draft, place) = self.draft(folder).map_err(trouble)?;
        // The disk can have taken its time.
        self.is_as_left(folder)?;
        let done = match self.after {
            // What somebody made there in this moment stays.
            None => draft.persist_noclobber(place),
            Some(_) => draft.persist(place),
        };
        done.map(drop).map_err(|error| trouble(error.error))
    }

    /// Takes away again what was just brought back.
    fn take_back(&self, folder: &Path) {
        let is_ours = read(folder, &self.name).is_ok_and(|now| now.as_ref() == Some(&self.before));
        if let (true, None, Ok(place)) = (is_ours, &self.after, place(folder, &self.name)) {
            // What stays is a file that shows where a card is.
            let _ = fs::remove_file(&place);
            // Only if it is empty.
            let _ = place.parent().map(fs::remove_dir);
        }
    }
}

/// Writes all of them as they were before, or none of them and says why.
pub fn bring_back(folder: &Path, files: &[Kept]) -> Result<(), No> {
    for file in files {
        file.is_as_left(folder)?;
    }
    // What is still there comes last. If it cannot be written, the others go again.
    let (gone, there): (Vec<_>, Vec<_>) = files.iter().partition(|file| file.after.is_none());
    let mut done: Vec<&Kept> = Vec::new();
    for file in gone.into_iter().chain(there) {
        if let Err(why) = file.bring_back(folder) {
            done.iter().for_each(|file| file.take_back(folder));
            return Err(why);
        }
        done.push(file);
    }
    Ok(())
}

/// Where a file is, if there is no link on the way. A link could lead out of the project.
fn place(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let mut place = folder.to_owned();
    for part in files::inside(name).map_err(io::Error::other)? {
        place.push(part);
        let found = if_exists(fs::symlink_metadata(&place))?;
        if found.is_some_and(|found| found.is_symlink()) {
            return Err(io::Error::other("it is a link"));
        }
    }
    Ok(place)
}

/// What is in it now, or nothing if it is not there.
fn read(folder: &Path, name: &str) -> io::Result<Option<Vec<u8>>> {
    let place = place(folder, name)?;
    let Some(found) = if_exists(fs::symlink_metadata(&place))? else {
        return Ok(None);
    };
    // Asked before it is opened. Something else than a file could never end.
    if !found.is_file() {
        return Err(io::Error::other("it is no plain file"));
    }
    let mut bytes = Vec::new();
    File::open(&place)?
        .take(LONGEST + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LONGEST {
        return Err(io::Error::other("it is too long"));
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "cakrawala.toml";
    const PLACE: &str = "layout/daily.toml";

    /// A project from which a delete took a step and the place of its card.
    fn deleted() -> (tempfile::TempDir, Vec<Kept>) {
        let project = tempfile::tempdir().expect("folder");
        let folder = project.path();
        fs::create_dir(folder.join("layout")).expect("create");
        fs::write(folder.join(PLACE), "by = [4, 3]\n").expect("write");
        let place = Kept::going(folder, PLACE).expect("read").expect("a file");
        fs::remove_dir_all(folder.join("layout")).expect("delete");
        fs::write(folder.join(FILE), "without").expect("write");
        let all = vec![Kept::changed(FILE, "# mine\r\nwith", "without"), place];
        (project, all)
    }

    fn text(folder: &Path, name: &str) -> Option<String> {
        fs::read_to_string(folder.join(name)).ok()
    }

    #[test]
    fn all_files_are_as_they_were_before() {
        let (project, all) = deleted();
        let folder = project.path();
        bring_back(folder, &all).expect("brought back");
        assert_eq!(text(folder, FILE).as_deref(), Some("# mine\r\nwith"));
        assert_eq!(text(folder, PLACE).as_deref(), Some("by = [4, 3]\n"));
        // Once is enough.
        assert!(bring_back(folder, &all).is_err());
    }

    #[test]
    fn a_file_that_is_gone_can_come_back_with_another_name() {
        let (project, mut all) = deleted();
        for file in &mut all {
            file.follow_to(|name, text| Some((name.replace("daily", "days"), text.to_uppercase())));
        }
        bring_back(project.path(), &all).expect("brought back");
        let text = |name: &str| text(project.path(), name);
        assert_eq!(text("layout/days.toml").as_deref(), Some("BY = [4, 3]\n"));
        assert_eq!(text(PLACE), None);
        // One that is still there keeps what it says.
        assert_eq!(text(FILE).as_deref(), Some("# mine\r\nwith"));
    }

    #[test]
    fn if_one_changed_since_then_none_comes_back() {
        for (name, new) in [(FILE, "without, and more"), (PLACE, "by = [1, 1]\n")] {
            let (project, all) = deleted();
            let folder = project.path();
            fs::create_dir_all(folder.join("layout")).expect("create");
            fs::write(folder.join(name), new).expect("write");
            let others = [FILE, PLACE].map(|name| text(folder, name));
            let why = bring_back(folder, &all).expect_err("refused");
            assert_eq!(why, No::Changed(format!("`{name}` changed after that")));
            assert_eq!([FILE, PLACE].map(|name| text(folder, name)), others);
        }
        let (project, all) = deleted();
        fs::remove_file(project.path().join(FILE)).expect("delete");
        assert!(bring_back(project.path(), &all).is_err());
        assert_eq!(text(project.path(), PLACE), None);
    }

    #[test]
    fn what_was_written_goes_again_if_the_next_one_cannot_be_written() {
        let (project, all) = deleted();
        let folder = project.path();
        let mut rights = fs::metadata(folder.join(FILE))
            .expect("there")
            .permissions();
        rights.set_readonly(true);
        fs::set_permissions(folder.join(FILE), rights).expect("set");
        let why = bring_back(folder, &all).expect_err("refused");
        assert!(
            matches!(&why, No::Trouble(why) if why.contains("read-only")),
            "{why:?}"
        );
        assert!(!folder.join("layout").exists());
    }

    #[test]
    fn a_file_that_nobody_can_read_now_is_not_called_changed() {
        let (project, all) = deleted();
        let folder = project.path();
        fs::remove_file(folder.join(FILE)).expect("delete");
        fs::create_dir(folder.join(FILE)).expect("create");
        let why = bring_back(folder, &all).expect_err("refused");
        assert!(matches!(why, No::Trouble(_)), "{why:?}");
        fs::remove_dir(folder.join(FILE)).expect("delete");
        fs::write(folder.join(FILE), "without").expect("write");
        bring_back(folder, &all).expect("brought back");
    }

    #[test]
    fn the_place_of_a_chart_goes_again_if_its_file_cannot_come_back() {
        const CHART: &str = "own/charts/daily.toml";
        let project = tempfile::tempdir().expect("folder");
        let folder = project.path();
        let all = [PLACE, CHART].map(|name| {
            let around = folder.join(name).parent().map(Path::to_owned);
            fs::create_dir_all(around.expect("a folder")).expect("create");
            fs::write(folder.join(name), "mine").expect("write");
            let kept = Kept::going(folder, name).expect("read").expect("a file");
            let first = name.split('/').next().expect("a folder");
            fs::remove_dir_all(folder.join(first)).expect("delete");
            kept
        });
        // Only the last folder on the way is made again.
        let why = bring_back(folder, &all).expect_err("refused");
        assert!(matches!(why, No::Trouble(_)), "{why:?}");
        assert!(!folder.join("layout").exists());
        fs::create_dir(folder.join("own")).expect("create");
        bring_back(folder, &all).expect("brought back");
        assert_eq!(text(folder, PLACE).as_deref(), Some("mine"));
        assert_eq!(text(folder, CHART).as_deref(), Some("mine"));
    }

    #[test]
    fn a_file_that_is_not_there_or_did_not_go_needs_nothing() {
        let project = tempfile::tempdir().expect("folder");
        fs::write(project.path().join(FILE), "here").expect("write");
        let here = Kept::going(project.path(), FILE).expect("read");
        let here = here.expect("a file");
        assert!(here.has_stayed(project.path()));
        fs::remove_file(project.path().join(FILE)).expect("delete");
        assert!(!here.has_stayed(project.path()));
        assert!(matches!(Kept::going(project.path(), PLACE), Ok(None)));
        assert!(Kept::going(project.path(), "../outside.toml").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_read_or_written_through_a_link() {
        let (project, all) = deleted();
        let folder = project.path();
        let outside = tempfile::tempdir().expect("folder");
        std::os::unix::fs::symlink(outside.path(), folder.join("layout")).expect("link");
        assert!(bring_back(folder, &all).is_err());
        assert_eq!(fs::read_dir(outside.path()).expect("read").count(), 0);
        assert_eq!(text(folder, FILE).as_deref(), Some("without"));
        fs::write(outside.path().join("daily.toml"), "secret").expect("write");
        assert!(Kept::going(folder, PLACE).is_err());
    }
}
