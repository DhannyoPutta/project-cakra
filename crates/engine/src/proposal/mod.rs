//! What an agent proposes: the changes of its branch, with what they do to the results.
//!
//! Everything about it is in the user's own folder, in `proposals/PLACE/NAME/`:
//!
//! - `files/` has the branch as it was then. Nothing that happens to the branch later
//!   changes what the user sees and takes.
//! - `proposal.json` has the rest: what the project was when the branch began, what it
//!   was when this was proposed, how the results differ, and the words of the agent.
//!
//! What it would do to the project is worked out again each time, because the project
//! can have changed.

pub mod compare;
pub(crate) mod results;
pub(crate) mod side;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use crate::approval::visible;
use crate::binding;
use crate::branch::{Branch, check_name};
use crate::changes::Change;
use crate::complexity::{Grade, Growth};
use crate::files;
use crate::manifest::FILE;
use crate::preflight::Preflight;
use crate::problem::Problem;
use crate::project::Project;
use crate::store::{self, ROOT, Store, create_private, if_exists};
use crate::version::Text;

pub use results::{End, NotCompared, OtherColumns, Results};
use side::Side;

/// Raise this when `proposal.json` or the folder looks different. Older ones are gone
/// then.
const VERSION: u32 = 1;

const PROPOSALS: &str = "proposals";
const FILES: &str = "files";
const ABOUT: &str = "proposal.json";
/// Where the user's own versions go, in `.cakrawala`.
const BEFORE: &str = "before";

/// The most of a file to show, in bytes.
const MOST_SHOWN: usize = 256 * 1024;

/// How heavy the project is, or would be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub grade: Grade,
    /// Whether that is all. Otherwise it is at least this.
    pub complete: bool,
    pub growth: Option<Growth>,
    /// The weight, in bytes.
    pub weight: f64,
    /// The same for each step, and whether that is all of it. Nothing if nobody knows.
    pub steps: BTreeMap<String, Option<(f64, bool)>>,
}

impl Price {
    pub fn of(found: &Preflight<'_>) -> Self {
        let load = found.load();
        let overall = load.overall();
        let steps = found.steps.iter().map(|(step, work)| {
            let work = work.as_ref().ok();
            let weight = work.map(|work| (work.amount().weight(), work.open.is_none()));
            ((*step).to_owned(), weight)
        });
        Self {
            grade: overall.grade,
            complete: overall.complete,
            growth: load.growth(),
            weight: load.amount().weight(),
            steps: steps.collect(),
        }
    }
}

/// What `proposal.json` contains.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct About {
    version: u32,
    /// Ties it to the project, as an approval.
    code: String,
    /// The words of the agent.
    why: String,
    /// Seconds since 1970.
    made: u64,
    base: Side,
    /// The project when this was proposed. The results are about this one.
    own: Side,
    results: Results,
    before: Price,
    now: Price,
}

#[derive(Debug)]
pub struct Proposal {
    pub name: String,
    folder: PathBuf,
    about: About,
}

/// What a proposal says when it is made.
pub(crate) struct New<'a> {
    pub name: &'a str,
    pub why: &'a str,
    pub base: Side,
    pub own: Side,
    pub results: Results,
    pub before: Price,
    pub now: Price,
}

/// A copy of a branch in the user's own folder, before it is a proposal.
pub(crate) struct Frozen {
    /// Of the folder around it, which goes away if nothing comes of it.
    draft: TempDir,
    pub project: Project,
}

/// Where the proposals of a project are.
fn folder_of(home: &Path, project_folder: &Path) -> io::Result<PathBuf> {
    Ok(home.join(PROPOSALS).join(binding::place(project_folder)?))
}

impl Frozen {
    /// Copies the branch, which has to be kept still meanwhile.
    pub fn new(home: &Path, branch: &Branch, own: &Project) -> Result<Self, String> {
        let problem = |error: io::Error| format!("could not copy the branch: {error}");
        let folder = folder_of(home, &own.folder).map_err(problem)?;
        create_private(&folder).map_err(problem)?;
        let draft = tempfile::Builder::new()
            .prefix(".draft-")
            .tempdir_in(&folder)
            .map_err(problem)?;
        let project = branch.load().map_err(|problems| list(&problems))?;
        let copy = Branch::copy_at(&draft.path().join(FILES), &own.folder).map_err(problem)?;
        copy.take_files_of(&project)?;
        let project = copy.load().map_err(|problems| list(&problems))?;
        Ok(Self { draft, project })
    }

    /// Makes a proposal of it, in the place of an earlier one of the same branch.
    pub fn propose(self, home: &Path, own: &Project, new: New<'_>) -> Result<Proposal, String> {
        let problem = |error: io::Error| format!("could not save the proposal: {error}");
        check_name(new.name)?;
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let about = About {
            version: VERSION,
            code: binding::settle(home, &own.folder).map_err(problem)?,
            why: new.why.to_owned(),
            made: since.unwrap_or_default().as_secs(),
            base: new.base,
            own: new.own,
            results: new.results,
            before: new.before,
            now: new.now,
        };
        let text = serde_json::to_vec(&about).map_err(io::Error::from);
        text.and_then(|text| fs::write(self.draft.path().join(ABOUT), text))
            .map_err(problem)?;
        let folder = folder_of(home, &own.folder)
            .map_err(problem)?
            .join(new.name);
        store::remove(&folder).map_err(problem)?;
        fs::rename(self.draft.path(), &folder).map_err(problem)?;
        Ok(Proposal {
            name: new.name.to_owned(),
            folder,
            about,
        })
    }
}

fn list(problems: &[Problem]) -> String {
    let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
    problems.join("\n")
}

/// The steps that are not as they were when an agent proposed something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Since {
    /// Now as the agent proposed them.
    pub taken: Vec<String>,
    pub by_user: Vec<String>,
}

/// Why some steps cannot be taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The user changed something that this step changes too: its name, and the file.
    YouChanged(String, String),
    /// These steps and the project do not fit together.
    Mistakes(Vec<Problem>),
    Because(String),
}

impl From<String> for Refused {
    fn from(why: String) -> Self {
        Self::Because(why)
    }
}

impl Proposal {
    /// Those of a project, the newest first. Some can be left out because they are from
    /// another version, or from a project that was in the same place before.
    pub fn all(home: &Path, project_folder: &Path) -> io::Result<Vec<Self>> {
        let folder = folder_of(home, project_folder)?;
        let mut all = Vec::new();
        for entry in if_exists(fs::read_dir(&folder))?.into_iter().flatten() {
            let name = entry?.file_name().to_string_lossy().into_owned();
            all.extend(Self::open(home, project_folder, &name)?);
        }
        all.sort_by(|one, other| (other.about.made, &one.name).cmp(&(one.about.made, &other.name)));
        Ok(all)
    }

    pub fn open(home: &Path, project_folder: &Path, name: &str) -> io::Result<Option<Self>> {
        if check_name(name).is_err() {
            return Ok(None);
        }
        let folder = folder_of(home, project_folder)?.join(name);
        let Some(text) = if_exists(fs::read(folder.join(ABOUT)))? else {
            return Ok(None);
        };
        let about = serde_json::from_slice::<About>(&text).ok();
        let code = binding::code(project_folder)?;
        let about =
            about.filter(|about| about.version == VERSION && Some(&about.code) == code.as_ref());
        Ok(about.map(|about| Self {
            name: name.to_owned(),
            folder,
            about,
        }))
    }

    pub fn made(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(self.about.made)
    }

    /// What the agent says about it, as in `approval::visible`.
    pub fn why(&self) -> String {
        visible(&self.about.why)
    }

    pub fn results(&self) -> &Results {
        &self.about.results
    }

    /// The price before and with it, from when it was made.
    pub fn prices(&self) -> (&Price, &Price) {
        (&self.about.before, &self.about.now)
    }

    /// The branch as it was then.
    fn frozen(&self, own: &Project) -> Result<Project, Refused> {
        let copy = Branch::copy_at(&self.folder.join(FILES), &own.folder);
        let copy = copy.map_err(|error| error.to_string())?;
        copy.load().map_err(Refused::Mistakes)
    }

    /// The steps that would change, in run order, and then those that would go.
    pub fn steps(&self, own: &Project) -> Result<Vec<String>, Refused> {
        let there = self.frozen(own)?;
        let (side, now) = (Side::read(&there)?, Side::read(own)?);
        // Those that are taken already are as in the project.
        let mut changed = side.changed(&self.about.base);
        let open = side.changed(&now);
        changed.retain(|name| open.contains(name));
        let order = there.nodes.iter().chain(&own.nodes).map(|node| &node.name);
        let mut steps: Vec<String> = Vec::new();
        for name in order {
            if changed.contains(name) && !steps.contains(name) {
                steps.push(name.clone());
            }
        }
        Ok(steps)
    }

    /// What happened to the project since this was proposed. What was compared did not have
    /// that yet.
    pub fn since(&self, own: &Project) -> Result<Since, Refused> {
        let (side, now) = (Side::read(&self.frozen(own)?)?, Side::read(own)?);
        let open = side.changed(&now);
        let changed = now.changed(&self.about.own).into_iter();
        let (by_user, taken) = changed.partition(|step| open.contains(step));
        Ok(Since { taken, by_user })
    }

    /// The project as it would be with these steps, and which steps come along because
    /// another one needs them: first that one, then what it needs.
    pub fn with(
        &self,
        own: &Project,
        steps: &[String],
    ) -> Result<(Merged, Vec<(String, String)>), Refused> {
        let there = self.frozen(own)?;
        let (side, now) = (Side::read(&there)?, Side::read(own)?);
        let base = &self.about.base;
        let mut taken: BTreeSet<String> = steps.iter().cloned().collect();
        let mut along = Vec::new();
        loop {
            let more = side.needs(base, &there, &taken);
            if more.is_empty() {
                break;
            }
            taken.extend(more.iter().map(|(_, needed)| needed.clone()));
            along.extend(more);
        }
        let conflict = side
            .conflict(base, &now, &own.folder, &taken)
            .map_err(|error| format!("could not compare your files: {error}"))?;
        if let Some((step, file)) = conflict {
            return Err(Refused::YouChanged(step, visible(&file)));
        }

        let read = |folder: &Path, name: &str| {
            fs::read(folder.join(name))
                .map_err(|error| format!("could not read `{}`: {error}", visible(name)))
        };
        let from = &there.folder;
        let mut edits = Vec::new();
        for name in side.files_to_take(base, &taken) {
            let before = match own.folder.join(name).exists() {
                true => Some(read(&own.folder, name)?),
                false => None,
            };
            edits.push(Edit {
                path: name.clone(),
                before,
                now: read(from, name)?,
            });
        }
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let own_file = read(&own.folder, FILE)?;
        let connections = side.connections_of(&taken);
        let new_file = side::put_together(
            &text(&own_file),
            &text(&read(from, FILE)?),
            &connections,
            &taken,
        )?;
        // The last one, so that nothing names a file that is not there yet.
        edits.push(Edit {
            path: FILE.to_owned(),
            before: Some(own_file),
            now: new_file.into_bytes(),
        });
        edits.retain(|edit| edit.before.as_ref() != Some(&edit.now));

        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let copy = Branch::copy_at(&folder.path().join(FILES), &own.folder);
        let copy = copy.map_err(|error| error.to_string())?;
        copy.take_files_of(own)?;
        for edit in &edits {
            let to = copy.folder().join(&edit.path);
            let parent = to.parent().unwrap_or(copy.folder());
            fs::create_dir_all(parent)
                .and_then(|()| fs::write(&to, &edit.now))
                .map_err(|error| format!("could not put it together: {error}"))?;
        }
        let project = copy.load().map_err(Refused::Mistakes)?;
        let merged = Merged {
            _folder: folder,
            project,
            edits,
        };
        Ok((merged, along))
    }

    /// Deletes it. The branch stays.
    pub fn delete(self) -> io::Result<()> {
        store::remove(&self.folder)
    }
}

/// A project with some of the steps of a proposal.
pub struct Merged {
    _folder: TempDir,
    pub project: Project,
    edits: Vec<Edit>,
}

/// A file that would change.
struct Edit {
    path: String,
    /// Nothing if it is new.
    before: Option<Vec<u8>>,
    now: Vec<u8>,
}

impl Merged {
    /// Every file that would change, for people.
    pub fn changes(&self) -> Vec<Change> {
        let text = |bytes: &Vec<u8>| match std::str::from_utf8(bytes) {
            _ if bytes.len() > MOST_SHOWN => Text::TooLong,
            Ok(text) => Text::Lines(text.lines().map(visible).collect()),
            Err(_) => Text::NotText,
        };
        let edits = self.edits.iter();
        edits
            .map(|edit| Change {
                name: visible(&edit.path),
                before: edit.before.as_ref().map(text),
                now: Some(text(&edit.now)),
            })
            .collect()
    }

    /// Changes the files of the user. Returns their names, and where the versions from
    /// before are. If anything goes wrong, all files are as before.
    pub fn take(&self, own: &Project, name: &str) -> Result<(Vec<String>, PathBuf), String> {
        let problem = |error: io::Error| format!("nothing was changed: {error}");
        let store = Store::new(&own.folder);
        let _alone = store.alone().map_err(problem)?.ok_or(
            "nothing was changed, because this project is running now; try again when that has ended",
        )?;
        let mut places = Vec::new();
        for edit in &self.edits {
            places.push(self.place(own, edit)?);
        }
        let before = store
            .own_folder(&format!("{BEFORE}/{name}"))
            .map_err(problem)?;
        for edit in &self.edits {
            if let Some(old) = &edit.before {
                write_new(&before.join(&edit.path), old).map_err(problem)?;
            }
        }

        let draft = store.draft().map_err(problem)?;
        let write = |number: usize, content: &[u8]| -> io::Result<()> {
            let new = draft.file(&format!("new-{number}"));
            store::remove(&new)?;
            write_new(&new, content)?;
            let to = &places[number];
            if let Some(old) = if_exists(fs::metadata(to))? {
                fs::set_permissions(&new, old.permissions())?;
            }
            if let Some(folder) = to.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::rename(&new, to)
        };
        for (number, edit) in self.edits.iter().enumerate() {
            let Err(error) = write(number, &edit.now) else {
                continue;
            };
            let undone = self.edits[..number].iter().enumerate().rev();
            let undone = undone.map(|(number, edit)| match &edit.before {
                Some(old) => write(number, old),
                None => store::remove(&places[number]),
            });
            let what = format!("could not write `{}`: {error}", visible(&edit.path));
            return Err(match undone.collect::<io::Result<Vec<()>>>() {
                Ok(_) => format!("{what}. Your files are as before"),
                Err(_) => format!(
                    "{what}. Some files are changed; your versions from before are in {}",
                    before.display()
                ),
            });
        }
        let names = self.edits.iter().map(|edit| edit.path.clone());
        Ok((names.collect(), before))
    }

    /// Where a file of the user really is. It has to be as it was shown.
    fn place(&self, own: &Project, edit: &Edit) -> Result<PathBuf, String> {
        let shown = visible(&edit.path);
        let refuse = |why: &str| format!("nothing was changed: `{shown}` {why}");
        let parts = files::inside(&edit.path).map_err(|why| refuse(&why))?;
        if parts[0].eq_ignore_ascii_case(ROOT) {
            return Err(refuse("belongs to Cakrawala"));
        }
        let problem = |error: io::Error| refuse(&format!("cannot be looked at: {error}"));
        let folder = own.folder.canonicalize().map_err(problem)?;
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
        match now == edit.before {
            true => Ok(real),
            false => Err(refuse(
                "changed in the meantime. Look at the proposal again",
            )),
        }
    }
}

fn write_new(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = fs::File::create_new(path)?;
    file.write_all(content)?;
    file.sync_all()
}
