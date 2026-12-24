//! What the user said no to for good, in `refused/PLACE.json` in the user's own folder. The
//! proposals themselves are gone then. This is about what would have come into the
//! project, so that the agent does not come back with the same in another way.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::side::Brought;
use crate::binding;
use crate::moved;
use crate::store::{create_private, if_exists};

/// Raise this when the file looks different. Older ones are gone then.
const VERSION: u32 = 2;

const REFUSED: &str = "refused";

/// How many are kept for each project.
const MOST: usize = 20;

/// The most that the user can say about it, in characters.
pub const LONGEST: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Refusal {
    /// The name of the branch then.
    pub branch: String,
    /// The words of the user, if there are any.
    pub why: Option<String>,
    what: Brought,
}

/// What is in the file.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Known {
    version: u32,
    /// The code of the project. Another one can sit in the same place later.
    code: Option<String>,
    /// The newest is the last one.
    refused: Vec<Refusal>,
}

/// All that the user refused in one project.
#[derive(Debug)]
pub(crate) struct Refusals {
    known: Known,
    file: PathBuf,
}

/// The same. As long as this exists, nobody else can change them, propose anything in the
/// project or refuse it. So whoever looks for one here can save a proposal after that.
pub(crate) struct Alone {
    refusals: Refusals,
    _alone: File,
}

impl Refusals {
    pub fn read(home: &Path, project_folder: &Path) -> io::Result<Self> {
        let name = format!("{}.json", binding::place(project_folder)?);
        let file = home.join(REFUSED).join(name);
        let code = binding::code(project_folder)?;
        let text = if_exists(fs::read(&file))?.unwrap_or_default();
        let known: Option<Known> = serde_json::from_slice(&text).ok();
        let known = known.filter(|known| known.version == VERSION && known.code == code);
        let known = known.unwrap_or(Known {
            version: VERSION,
            code,
            refused: Vec::new(),
        });
        Ok(Self { known, file })
    }

    /// The newest one about exactly this, from whatever branch.
    pub fn about(&self, what: &Brought) -> Option<&Refusal> {
        let mut all = self.known.refused.iter().rev();
        all.find(|refusal| refusal.what == *what)
    }

    /// The newest one of a branch with this name.
    pub fn of(&self, branch: &str) -> Option<&Refusal> {
        let mut all = self.known.refused.iter().rev();
        all.find(|refusal| refusal.branch == branch)
    }
}

impl Alone {
    /// Waits for others that change them.
    pub fn new(home: &Path, project_folder: &Path) -> io::Result<Self> {
        create_private(&home.join(REFUSED))?;
        let place = home.join(REFUSED).join(binding::place(project_folder)?);
        let alone = binding::alone(&place)?;
        Ok(Self {
            refusals: Refusals::read(home, project_folder)?,
            _alone: alone,
        })
    }

    pub fn all(&self) -> &Refusals {
        &self.refusals
    }

    pub fn add(&mut self, branch: &str, why: Option<String>, what: Brought) -> io::Result<()> {
        let refused = &mut self.refusals.known.refused;
        refused.push(Refusal {
            branch: branch.to_owned(),
            why,
            what,
        });
        refused.drain(..refused.len().saturating_sub(MOST));
        self.save()
    }

    /// Those of a branch with this name are over.
    pub fn forget(&mut self, branch: &str) -> io::Result<()> {
        if self.refusals.of(branch).is_none() {
            return Ok(());
        }
        let refused = &mut self.refusals.known.refused;
        refused.retain(|refusal| refusal.branch != branch);
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        let Refusals { known, file } = &self.refusals;
        let folder = file.parent().unwrap_or(file);
        let mut draft = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&mut draft, known)?;
        moved::put(draft.into_temp_path(), file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_are_kept() {
        let folder = || tempfile::tempdir().expect("folder");
        let (home, project) = (folder(), folder());
        let (home, project) = (home.path(), project.path());
        for number in 0..MOST + 5 {
            let mut alone = Alone::new(home, project).expect("alone");
            let why = Some(number.to_string());
            let branch = format!("b{}", number % 2);
            alone.add(&branch, why, Brought::default()).expect("saved");
        }
        let read = || Refusals::read(home, project).expect("readable");
        let known = read().known.refused;
        assert_eq!(known.len(), MOST);
        assert_eq!(known[0].why.as_deref(), Some("5"));
        assert_eq!(read().of("b1").expect("one").why.as_deref(), Some("23"));

        let mut alone = Alone::new(home, project).expect("alone");
        alone.forget("b1").expect("saved");
        assert!(read().of("b1").is_none());
        assert_eq!(read().known.refused.len(), MOST / 2);
    }

    #[test]
    fn a_newer_one_is_saved_while_somebody_reads_the_last() {
        let folder = || tempfile::tempdir().expect("folder");
        let (home, project) = (folder(), folder());
        let (home, project) = (home.path(), project.path());
        let mut alone = Alone::new(home, project).expect("alone");
        let mut add = |why: &str| alone.add("a", Some(why.to_owned()), Brought::default());
        add("one").expect("first");
        let known = Refusals::read(home, project).expect("readable");
        let _open = File::open(known.file).expect("open");
        add("two").expect("second");
        let known = Refusals::read(home, project).expect("readable");
        assert_eq!(known.of("a").expect("one").why.as_deref(), Some("two"));
    }
}
