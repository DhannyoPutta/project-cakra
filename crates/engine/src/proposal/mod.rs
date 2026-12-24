//! What an agent proposes: the changes of its branch, with what they do to the results.
//!
//! Everything about it is in the user's own folder, in `proposals/PLACE/NAME/`:
//!
//! - `files/` has the branch as it was then. Nothing that happens to the branch later
//!   changes what the user sees and takes.
//! - `proposal.json` has the rest: from what the branch went on, what the project
//!   was when this was proposed, how the results differ, and the words of the agent.
//!
//! An agent can propose the same branch again at any time, also while the user reads. So
//! `Proposal::open` reads everything once, and nobody looks into the folder after that.
//!
//! What it would do to the project is worked out again each time, because the project
//! can have changed.

pub mod compare;
pub mod refusal;
pub(crate) mod results;
pub(crate) mod side;
mod taking;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use crate::approval::visible;
use crate::binding;
use crate::branch::{Branch, Start, check_name};
use crate::changes::{Change, name_of_file};
use crate::complexity::{Grade, Growth};
use crate::feeds;
use crate::files::{self, Belongs, Content};
use crate::manifest::FILE;
use crate::moved;
use crate::preflight::Preflight;
use crate::problem::Problem;
use crate::project::{Kind, Project};
use crate::recipe;
use crate::scout::Scout;
use crate::store::{self, ROOT, Store, create_private, if_exists};
use crate::version::Text;

use refusal::Alone;
pub use results::{End, NotCompared, OtherColumns, Results};
use side::{Conflict, Side};
pub use taking::{Interrupted, interrupted};
use taking::{Note, Planned};

/// Raise this when `proposal.json` or the folder looks different. Older ones are gone
/// then.
const VERSION: u32 = 5;

const PROPOSALS: &str = "proposals";
const FILES: &str = "files";
const ABOUT: &str = "proposal.json";
/// Where the user's own versions go, in `.cakrawala`.
pub(crate) const BEFORE: &str = "before";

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
    base: Start,
    /// The steps that the user took of this branch since.
    taken: BTreeSet<String>,
    /// The project when this was proposed. The results are about this one.
    own: Side,
    /// How its data looked then, see `looks`.
    data: BTreeMap<String, String>,
    /// What is in `files/`.
    there: Side,
    results: Results,
    before: Price,
    now: Price,
}

/// The part of `About` that every version has.
#[derive(Deserialize)]
struct Of {
    version: u32,
    code: String,
}

impl About {
    /// What the branch and `now`, the project, both began with. Steps that the user took and
    /// then put back count as if nobody had taken them, so that they are open again.
    fn base_for(&self, now: &Side) -> Side {
        let changed = now.changed(&self.own);
        let open = self.there.changed(now);
        let is_back = |step: &&String| !changed.contains(*step) && open.contains(*step);
        let back: BTreeSet<String> = self.taken.iter().filter(is_back).cloned().collect();
        let mut base = self.base.side.with(&self.own, &back);
        base.forget_new(&self.there, &self.own, now, &back);
        base
    }

    /// What is in the folder of a proposal, also as text. Nothing if it is from another
    /// version, or from a project that was in the same place before.
    fn read(folder: &Path, project_folder: &Path) -> io::Result<Option<(Self, Vec<u8>)>> {
        let Some(text) = if_exists(fs::read(folder.join(ABOUT)))? else {
            return Ok(None);
        };
        let Of { version, code } = serde_json::from_slice(&text)?;
        if version != VERSION || Some(code) != binding::code(project_folder)? {
            return Ok(None);
        }
        Ok(Some((serde_json::from_slice(&text)?, text)))
    }

    /// Whether the agent has not proposed something else. Where it starts from does not
    /// count, because that changes when a part is taken.
    fn is_the_same(&self, other: &Self) -> bool {
        self.made == other.made && self.why == other.why && self.there == other.there
    }
}

#[derive(Debug)]
pub struct Proposal {
    pub name: String,
    /// The user's own folder.
    home: PathBuf,
    folder: PathBuf,
    about: About,
    /// Goes away with it.
    copy: TempDir,
    there: Result<Project, Refused>,
}

/// What a proposal says when it is made.
pub(crate) struct New<'a> {
    pub name: &'a str,
    pub why: &'a str,
    pub base: Start,
    pub own: Side,
    pub data: BTreeMap<String, String>,
    pub there: Side,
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

/// The size and time of every data file that is not on the web, by the name of its node.
pub(crate) fn looks(project: &Project) -> BTreeMap<String, String> {
    let nodes = project.nodes.iter();
    let looks = nodes.filter_map(|node| match &node.kind {
        Kind::Data(location) if !recipe::is_remote(location) => {
            let look = files::look(&project.folder.join(location), Belongs::ToUser);
            let look = look.map(|look| look.stamp()).unwrap_or_default();
            Some((node.name.clone(), look))
        }
        _ => None,
    });
    looks.collect()
}

/// Whether there is a proposal of a branch with this name.
pub(crate) fn is_there(home: &Path, project_folder: &Path, name: &str) -> io::Result<bool> {
    let folder = folder_of(home, project_folder)?.join(name);
    Ok(About::read(&folder, project_folder)?.is_some())
}

/// Where the proposals of a project are.
fn folder_of(home: &Path, project_folder: &Path) -> io::Result<PathBuf> {
    Ok(home.join(PROPOSALS).join(binding::place(project_folder)?))
}

impl Frozen {
    /// Copies the branch, which has to be kept still meanwhile. Ends when nobody pays for
    /// `scout` any more.
    pub fn new(home: &Path, branch: &Branch, own: &Project, scout: &Scout) -> Result<Self, String> {
        let problem = |error: io::Error| format!("could not copy the branch: {error}");
        let folder = folder_of(home, &own.folder).map_err(problem)?;
        create_private(&folder).map_err(problem)?;
        let draft = tempfile::Builder::new()
            .prefix(".draft-")
            .tempdir_in(&folder)
            .map_err(problem)?;
        let project = branch
            .load_for(scout.clone())
            .map_err(|problems| list(&problems))?;
        let copy = Branch::copy_at(&draft.path().join(FILES), &own.folder).map_err(problem)?;
        copy.take_files_of(&project)?;
        let project = copy
            .load_for(scout.clone())
            .map_err(|problems| list(&problems))?;
        Ok(Self { draft, project })
    }

    /// Makes a proposal of it, in the place of an earlier one of the same branch. The
    /// refusals must have nothing about it.
    pub fn propose(
        self,
        home: &Path,
        own: &Project,
        new: New<'_>,
        _: &Alone,
    ) -> Result<Proposal, String> {
        let problem = |error: io::Error| format!("could not save the proposal: {error}");
        check_name(new.name)?;
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let about = About {
            version: VERSION,
            code: binding::settle(home, &own.folder).map_err(problem)?,
            why: new.why.to_owned(),
            made: since.unwrap_or_default().as_secs(),
            base: new.base,
            taken: BTreeSet::new(),
            own: new.own,
            data: new.data,
            there: new.there,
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
        moved::rename(self.draft.path(), &folder).map_err(problem)?;
        let new = Proposal::open(home, &own.folder, new.name).map_err(problem)?;
        new.ok_or_else(|| "the proposal is gone again".to_owned())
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
    /// Now as the agent proposed them earlier, and it has something newer here.
    pub taken_older: Vec<String>,
    pub by_user: Vec<String>,
    /// Some of it as the agent proposed it, and the rest as before. That is what an
    /// interrupted one leaves behind.
    pub partly: Vec<String>,
    /// Those with other data.
    pub data: Vec<String>,
}

/// Why some steps cannot be taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The user changed something that this step changes too: its name, and the file.
    YouChanged(String, String),
    /// This step makes a file, and the user has one with that name that no step uses.
    FileExists(String, String),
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
    /// Those of a project, the newest first, and the names of those that are damaged. Some
    /// can be left out because they are from another version, or from a project that was in
    /// the same place before. `own` can be without its data.
    pub fn all(home: &Path, own: &Project) -> io::Result<(Vec<Self>, Vec<String>)> {
        let project_folder = &own.folder;
        let folder = folder_of(home, project_folder)?;
        // If this fails, it is not because of one of them.
        binding::code(project_folder)?;
        let (mut all, mut damaged) = (Vec::new(), Vec::new());
        for entry in if_exists(fs::read_dir(&folder))?.into_iter().flatten() {
            let name = entry?.file_name().to_string_lossy().into_owned();
            match Self::open_with(home, project_folder, &name, Some(own)) {
                Ok(found) => all.extend(found),
                Err(_) => damaged.push(name),
            }
        }
        all.sort_by(|one, other| (other.about.made, &one.name).cmp(&(one.about.made, &other.name)));
        damaged.sort();
        Ok((all, damaged))
    }

    pub fn open(home: &Path, project_folder: &Path, name: &str) -> io::Result<Option<Self>> {
        Self::open_with(home, project_folder, name, None)
    }

    /// What is missing of the data of `own` can be missing here too.
    fn open_with(
        home: &Path,
        project_folder: &Path,
        name: &str,
        own: Option<&Project>,
    ) -> io::Result<Option<Self>> {
        if check_name(name).is_err() {
            return Ok(None);
        }
        let folder = folder_of(home, project_folder)?.join(name);
        // The agent can put another one in its place while this is read.
        for _ in 0..5 {
            let (about, _) = match About::read(&folder, project_folder) {
                Ok(Some(found)) => found,
                Ok(None) => return Ok(None),
                // It is not complete, or no text of ours.
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
                    ) =>
                {
                    break;
                }
                Err(error) => return Err(error),
            };
            let copy = tempfile::tempdir()?;
            let to = copy.path().join(FILES);
            let from = folder.join(FILES);
            if if_exists(files::copy(&from, &to, Belongs::ToUser, &mut |_| Ok(())))?.is_none() {
                continue;
            }
            let there = Branch::copy_at(&to, project_folder)?;
            let missing = own.map(Project::places_of_missing_data).unwrap_or_default();
            let there = match missing.is_empty() {
                true => there.load(),
                // If more is missing, that is a mistake of the proposal.
                false => match there.load_for(Scout::without_data()) {
                    Ok(found) if found.places_of_missing_data().is_subset(&missing) => Ok(found),
                    _ => there.load(),
                },
            };
            let is_whole = match &there {
                Ok(there) => Side::read(there).is_ok_and(|side| side == about.there),
                // It can also be fine and not fit to the project any more.
                Err(_) => about.there.is_in(&to),
            };
            if is_whole {
                return Ok(Some(Self {
                    name: name.to_owned(),
                    home: home.to_owned(),
                    folder,
                    about,
                    copy,
                    there: there.map_err(Refused::Mistakes),
                }));
            }
        }
        Err(io::Error::other(format!(
            "the proposal `{name}` is damaged; ask the agent to propose it again"
        )))
    }

    pub fn made(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(self.about.made)
    }

    /// What the agent says about it, as in `approval::visible` and with single spaces, so
    /// that it cannot make lines of its own.
    pub fn why(&self) -> String {
        let words: Vec<&str> = self.about.why.split_whitespace().collect();
        visible(&words.join(" "))
    }

    /// The folder with its files, as long as this exists.
    pub fn files(&self) -> PathBuf {
        self.copy.path().join(FILES)
    }

    pub fn results(&self) -> &Results {
        &self.about.results
    }

    /// The price before and with it, from when it was made.
    pub fn prices(&self) -> (&Price, &Price) {
        (&self.about.before, &self.about.now)
    }

    /// Next to the project as it is now.
    pub fn against<'a>(&'a self, own: &'a Project) -> Result<Against<'a>, Refused> {
        let now = Side::read(own)?;
        Ok(Against {
            home: &self.home,
            about: &self.about,
            there: self.there.as_ref().map_err(Clone::clone)?,
            own,
            base: self.about.base_for(&now),
            now,
        })
    }

    /// Deletes it, because the user does not want it. The branch stays, and the agent can
    /// read `why`. Says `false` and does nothing if the agent proposed something else in the
    /// meantime, because the user has not seen that.
    pub fn refuse(self, own: &Project, why: Option<String>) -> io::Result<bool> {
        let mut refusals = Alone::new(&self.home, &own.folder)?;
        let now = About::read(&self.folder, &own.folder)?;
        if now.is_some_and(|(now, _)| !now.is_the_same(&self.about)) {
            return Ok(false);
        }
        // First, so that the agent never finds neither of them.
        let base = self
            .about
            .base_for(&Side::read(own).map_err(io::Error::other)?);
        let what = self.about.there.brings(&base);
        refusals.add(&self.name, why, what)?;
        // It is no loss if this stays: the user hears once more what to do.
        let _ = taking::forget(&self.home, &own.folder, &self.name);
        store::remove(&self.folder).map(|()| true)
    }

    /// Whether the user took a part of it before.
    pub fn was_taken_in_part(&self) -> bool {
        !self.about.taken.is_empty()
    }

    /// Call this if it has no steps any more that are not in the project.
    pub fn nothing_is_left(&self, own: &Project) -> io::Result<()> {
        taking::forget(&self.home, &own.folder, &self.name)
    }

    /// Call this after `merged` was taken. A proposal of which nothing is left goes away, and
    /// otherwise it goes on from what the project is now. Returns whether the agent has
    /// proposed something else in the meantime, which stays and goes on in the same way.
    /// What the user refused of this branch before is over.
    pub fn settle(self, own: &Project, merged: &Merged, is_all: bool) -> io::Result<bool> {
        let mut refusals = Alone::new(&self.home, &own.folder)?;
        refusals.forget(&self.name)?;
        let Some((mut now, text)) = About::read(&self.folder, &own.folder)? else {
            return Ok(false);
        };
        let is_other = !now.is_the_same(&self.about);
        if is_all && !is_other {
            return store::remove(&self.folder).map(|()| false);
        }
        // Otherwise it would say that the user changed what was just taken.
        if now.base.id == merged.id {
            now.base.side = now.base.side.with(&merged.there, &merged.taken);
            now.taken.extend(merged.taken.iter().cloned());
            let about = self.folder.join(ABOUT);
            let mut file = tempfile::NamedTempFile::new_in(&self.folder)?;
            serde_json::to_writer(&mut file, &now)?;
            if fs::read(&about)? == text {
                moved::put(file.into_temp_path(), &about)?;
            }
        }
        Ok(is_other)
    }
}

/// What a proposal would do to the project.
pub struct Against<'a> {
    home: &'a Path,
    about: &'a About,
    there: &'a Project,
    own: &'a Project,
    /// Where both began, see `About::base_for`.
    base: Side,
    /// The project.
    now: Side,
}

impl Against<'_> {
    /// The steps that would change, in run order, and then those that would go.
    pub fn steps(&self) -> Vec<String> {
        let side = &self.about.there;
        // Those that are taken already are as in the project.
        let mut changed = side.changed(&self.base);
        let open = side.changed(&self.now);
        changed.retain(|name| open.contains(name));
        let nodes = self.there.nodes.iter().chain(&self.own.nodes);
        let mut steps: Vec<String> = Vec::new();
        for name in nodes.map(|node| &node.name) {
            if changed.contains(name) && !steps.contains(name) {
                steps.push(name.clone());
            }
        }
        steps
    }

    /// Those of `steps` that a result comes from, which can be the step itself.
    pub fn causes<'a>(&self, step: &str, steps: &'a [String]) -> Vec<&'a str> {
        let mut before = BTreeSet::from([step]);
        for project in [self.own, self.there] {
            let node = feeds::find(project, step);
            before.extend(
                node.map(|node| feeds::before(project, node))
                    .unwrap_or_default(),
            );
        }
        let steps = steps.iter().map(|step| &step[..]);
        steps.filter(|step| before.contains(step)).collect()
    }

    /// What came out of comparing, without what only comes from steps that were taken.
    pub fn results(&self) -> Results {
        let results = &self.about.results;
        results.of_open(self.own, self.there, &self.steps())
    }

    /// Whether the project would have this step.
    pub fn keeps(&self, step: &str) -> bool {
        self.there.nodes.iter().any(|node| node.name == step)
    }

    /// What happened to the project since this was proposed. What was compared did not have
    /// that yet.
    pub fn since(&self) -> Since {
        let open = self.about.there.changed(&self.now);
        let changed = self.now.changed(&self.about.own).into_iter();
        let (open, same): (Vec<_>, Vec<_>) = changed.partition(|step| open.contains(step));
        // Of the other steps, the user only undid an own change.
        let proposed = self.about.there.changed(&self.base);
        let can_be_taken =
            |step: &String| proposed.contains(step) || self.about.taken.contains(step);
        let (taken, undone): (Vec<_>, Vec<_>) = same.into_iter().partition(can_be_taken);
        let sides = [&self.about.own, &self.about.there];
        // The start only gets steps that were taken. Whoever put back an own change finds
        // the old start, but then the agent had made the same change.
        let is_older = |step: &String| {
            let is_other = |side: &Side| side.changed(&self.about.own).contains(step);
            !self.now.changed(&self.base).contains(step) && is_other(&self.about.there)
        };
        let (taken_older, open): (Vec<_>, Vec<_>) = open.into_iter().partition(is_older);
        let (partly, mut by_user): (Vec<_>, Vec<_>) = open
            .into_iter()
            .partition(|step| self.now.is_a_mix_of(sides, step));
        by_user.extend(undone);
        by_user.sort();
        let looks = looks(self.own).into_iter();
        let other = looks.filter(|(name, look)| {
            let before = self.about.data.get(name);
            before.is_some_and(|before| before != look)
        });
        Since {
            taken,
            taken_older,
            by_user,
            partly,
            data: other.map(|(name, _)| name).collect(),
        }
    }

    /// The project as it would be with these steps, and which steps come along because
    /// another one needs them: first that one, then what it needs.
    pub fn with(&self, steps: &[String]) -> Result<(Merged, Vec<(String, String)>), Refused> {
        let (there, side, own) = (self.there, &self.about.there, self.own);
        let base = &self.base;
        let mut taken: BTreeSet<String> = steps.iter().cloned().collect();
        let mut along = Vec::new();
        loop {
            let more = side.needs(base, there, &taken);
            if more.is_empty() {
                break;
            }
            taken.extend(more.iter().map(|(_, needed)| needed.clone()));
            along.extend(more);
        }
        let conflict = side
            .conflict(base, &self.now, own, &taken)
            .map_err(|error| format!("could not compare your files: {error}"))?;
        match conflict {
            None => {}
            Some(Conflict::Changed { step, file }) => {
                return Err(Refused::YouChanged(step, name_of_file(&visible(&file))));
            }
            Some(Conflict::Unused { step, file }) => {
                return Err(Refused::FileExists(step, name_of_file(&visible(&file))));
            }
        }

        let read = |folder: &Path, name: &str| {
            fs::read(folder.join(name))
                .map_err(|error| format!("could not read `{}`: {error}", visible(name)))
        };
        let from = &there.folder;
        let mut edits = Vec::new();
        for name in side.files_to_take(base, &taken) {
            let found = if_exists(fs::metadata(own.folder.join(name)));
            let found =
                found.map_err(|error| format!("could not read `{}`: {error}", visible(name)))?;
            let before = match &found {
                Some(_) => Some(read(&own.folder, name)?),
                None => None,
            };
            let could_start = found.as_ref().and_then(files::starts);
            // A new file cannot be started if nobody says so.
            let starts = side.starts(name);
            let starts = starts.filter(|starts| *starts != could_start.unwrap_or(false));
            edits.push(Edit {
                path: name.clone(),
                before,
                now: read(from, name)?,
                could_start,
                starts,
            });
        }
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let own_file = read(&own.folder, FILE)?;
        let connections = side.connections_of(&taken);
        let new_file = side::put_together(
            &text(&own_file),
            &text(&read(from, FILE)?),
            base,
            &connections,
            &taken,
        )?;
        // The last one, so that nothing names a file that is not there yet.
        edits.push(Edit {
            path: FILE.to_owned(),
            before: Some(own_file),
            now: new_file.into_bytes(),
            could_start: None,
            starts: None,
        });

        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let copy = Branch::copy_at(&folder.path().join(FILES), &own.folder);
        let copy = copy.map_err(|error| error.to_string())?;
        copy.take_files_of(own)?;
        for edit in &edits {
            let to = copy.folder().join(&edit.path);
            // The one that is there can be read-only, as in the project.
            store::remove(&to)
                .and_then(|()| write_new(&to, &edit.now))
                .map_err(|error| format!("could not put it together: {error}"))?;
        }
        // Only now, because a file that is there already can still be new to the steps.
        edits.retain(|edit| !edit.has_same_bytes() || edit.starts.is_some());
        let project = copy.load().map_err(Refused::Mistakes)?;
        let changed: BTreeSet<&str> = edits.iter().map(|edit| &edit.path[..]).collect();
        let merged = Merged {
            _folder: folder,
            home: self.home.to_owned(),
            project,
            others: self.now.others_with(&changed, &taken),
            stay: {
                let stay = side.stay(there, &own.folder, &taken)?;
                stay.iter()
                    .map(|file| name_of_file(&visible(file)))
                    .collect()
            },
            id: self.about.base.id.clone(),
            there: side.clone(),
            taken,
            edits,
        };
        Ok((merged, along))
    }
}

/// A project with some of the steps of a proposal.
pub struct Merged {
    _folder: TempDir,
    /// The user's own folder.
    home: PathBuf,
    pub project: Project,
    /// Steps of the user that use a file that changes, each with that file.
    pub others: Vec<(String, String)>,
    /// Files of the user in a folder that one of the steps uses, ready to be shown. The
    /// proposal does not have them, so nobody knows what the step does with them.
    pub stay: Vec<String>,
    /// Of the branch that this comes from.
    id: String,
    /// The proposal, and the steps of it that are here.
    there: Side,
    taken: BTreeSet<String>,
    edits: Vec<Edit>,
}

/// A file that would change.
struct Edit {
    path: String,
    /// Nothing if it is new.
    before: Option<Vec<u8>>,
    now: Vec<u8>,
    /// Whether it can be started as a program before, if that counts and is known.
    could_start: Option<bool>,
    /// Whether it can after this. Nothing if that stays.
    starts: Option<bool>,
}

impl Edit {
    fn has_same_bytes(&self) -> bool {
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

impl Merged {
    /// Every file that would change, for people.
    pub fn changes(&self) -> Vec<Change> {
        // Only of whole lines: SQL and Python also end a comment at a single `\r` in the
        // middle of one.
        let same_ends = |bytes: &[u8]| {
            let text = std::str::from_utf8(bytes).ok()?;
            Some(text.replace("\r\n", "\n"))
        };
        let changes = self.edits.iter().map(|edit| {
            let before = edit.before.as_deref();
            // Otherwise every line would be there twice, to say this one thing.
            let only_ends = !edit.has_same_bytes()
                && before
                    .and_then(same_ends)
                    .is_some_and(|before| Some(before) == same_ends(&edit.now));
            let text = |bytes: &[u8]| match std::str::from_utf8(bytes) {
                _ if bytes.len() > MOST_SHOWN => Text::TooLong,
                Ok(text) if only_ends => Text::of(&text.replace("\r\n", "\n")),
                Ok(text) => Text::of(text),
                Err(_) => Text::NotText,
            };
            Change {
                name: name_of_file(&visible(&edit.path)),
                before: before.map(text),
                now: Some(text(&edit.now)),
                only_ends,
                starts: edit.starts,
                only_starts: edit.has_same_bytes(),
            }
        });
        changes.collect()
    }

    /// Changes the files of the user. Returns their names, and where the versions from
    /// before are. If one cannot be changed, all are put back. `interrupted` finds out if
    /// the computer went off in the middle.
    pub fn take(&self, own: &Project, name: &str) -> Result<(Vec<String>, PathBuf), String> {
        self.take_after(own, name, |_| ())
    }

    /// The same. `before_file` is called right before each file changes.
    fn take_after(
        &self,
        own: &Project,
        name: &str,
        mut before_file: impl FnMut(usize),
    ) -> Result<(Vec<String>, PathBuf), String> {
        let problem = |error: io::Error| format!("nothing was changed: {error}");
        let store = Store::new(&own.folder);
        let _alone = store.alone().map_err(problem)?.ok_or(
            "nothing was changed, because this project is running now; try again when that has ended",
        )?;
        let mut places = Vec::new();
        for edit in &self.edits {
            let place = self.place(own, edit);
            places.push(place.map_err(|why| format!("nothing was changed: {why}"))?);
        }
        // Everything that needs room on the disk comes first, also what is needed to go
        // back.
        let draft = store.draft().map_err(problem)?;
        let new = |number: usize| draft.file(&format!("new-{number}"));
        let old = |number: usize| draft.file(&format!("old-{number}"));
        for (number, (edit, place)) in self.edits.iter().zip(&places).enumerate() {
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
        let kept = self.edits.iter().filter_map(|edit| {
            let old = edit.before.as_ref()?;
            let place = before.join(&edit.path);
            let done = write_new(&place, old).and_then(|()| match edit.could_start {
                Some(true) => files::let_start(&place, true),
                _ => Ok(()),
            });
            Some(done)
        });
        let files: Vec<Planned> = self.edits.iter().map(Edit::planned).collect();
        let kept = kept.collect::<io::Result<Vec<()>>>();
        let noted = kept.and_then(|_| Note::leave(&self.home, &own.folder, name, &before, &files));
        let note = match noted {
            Ok(note) => note,
            Err(error) => {
                // Nobody should take half of them for the versions from before.
                let _ = store::remove(&before);
                return Err(problem(error));
            }
        };

        let change = |number: usize| {
            let edit = &self.edits[number];
            let place = &places[number];
            let folder = place.parent().map_or(Ok(()), fs::create_dir_all);
            let problem =
                |error: io::Error| format!("could not write `{}`: {error}", visible(&edit.path));
            folder.map_err(problem)?;
            // All that came before took a while, and the user can have saved something.
            if self.place(own, edit)? != *place {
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
        for number in 0..self.edits.len() {
            before_file(number);
            let Err(what) = change(number) else {
                continue;
            };
            let undone = (0..number).rev().map(|number| {
                let (edit, place) = (&self.edits[number], &places[number]);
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
        // The agent can go on in the same branch. If this fails, it needs a new one.
        if let Ok(branch) = Branch::open(&own.folder, name) {
            let _ = branch.begin_again(&self.id, &self.there, &self.taken);
        }
        let names = self.edits.iter().map(|edit| edit.path.clone());
        Ok((names.collect(), before))
    }

    /// Where a file of the user really is, or why it cannot change. It has to be as it was
    /// shown.
    fn place(&self, own: &Project, edit: &Edit) -> Result<PathBuf, String> {
        let shown = visible(&edit.path);
        let refuse = |why: &str| format!("`{shown}` {why}");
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
        let starts = if_exists(fs::metadata(&real)).map_err(problem)?;
        let starts = starts.as_ref().and_then(files::starts);
        let is_same_right = edit.could_start.is_none() || edit.could_start == starts;
        match now == edit.before && is_same_right {
            true => Ok(real),
            false => Err(refuse(
                "changed in the meantime. Look at the proposal again",
            )),
        }
    }
}

/// Gives a new file its place. What the user made there in this moment stays.
fn put_new(new: &Path, place: &Path) -> io::Result<()> {
    match fs::hard_link(new, place) {
        // The other name goes away with the draft.
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
        // Not every disk can do that.
        Err(_) => moved::rename(new, place),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;

    const OWN: &str = "[project]\nname = \"x\"\nformat = 1\n\n[nodes.a]\ncode = \"a.sql\"\n";

    fn edit(path: &str, before: Option<&str>, now: &str) -> Edit {
        Edit {
            path: path.to_owned(),
            before: before.map(|text| text.as_bytes().to_vec()),
            now: now.as_bytes().to_vec(),
            could_start: None,
            starts: None,
        }
    }

    #[test]
    fn a_new_file_takes_no_place_of_another_one() {
        let folder = tempfile::tempdir().expect("folder");
        let [new, place] = ["new", "place"].map(|name| folder.path().join(name));
        fs::write(&new, "new").expect("write");
        fs::write(&place, "mine").expect("write");
        put_new(&new, &place).expect_err("it is there");
        assert_eq!(fs::read_to_string(&place).expect("read"), "mine");
        fs::remove_file(&place).expect("delete");
        put_new(&new, &place).expect("put");
        assert_eq!(fs::read_to_string(&place).expect("read"), "new");
    }

    /// Copying takes a while if there are many files.
    #[test]
    fn what_the_user_saves_while_a_proposal_is_taken_stays() {
        let folder = tempfile::tempdir().expect("folder");
        let home = tempfile::tempdir().expect("folder");
        let write = |name: &str, text: &str| {
            fs::write(folder.path().join(name), text).expect("write");
        };
        let read = |name: &str| fs::read_to_string(folder.path().join(name)).ok();
        let merged = || {
            let own = project::load(folder.path()).expect("valid");
            let merged = Merged {
                _folder: tempfile::tempdir().expect("folder"),
                home: home.path().to_owned(),
                others: Vec::new(),
                stay: Vec::new(),
                id: String::new(),
                there: Side::read(&own).expect("read"),
                taken: BTreeSet::new(),
                edits: vec![
                    edit("a.sql", Some("SELECT 1"), "SELECT 2"),
                    edit("b.txt", None, "new"),
                    edit("c.txt", Some("c"), "other"),
                ],
                project: project::load(folder.path()).expect("valid"),
            };
            (own, merged)
        };
        // Which file is about to change, what the user saves then, and what is there after.
        for (at, name, expected) in [
            (0, "a.sql", ["mine", "", "c"]),
            (1, "b.txt", ["SELECT 1", "mine", "c"]),
            (2, "c.txt", ["SELECT 1", "", "mine"]),
            // One that is changed already.
            (2, "a.sql", ["mine", "", "c"]),
        ] {
            write(FILE, OWN);
            write("a.sql", "SELECT 1");
            write("c.txt", "c");
            let _ = fs::remove_file(folder.path().join("b.txt"));
            let (own, merged) = merged();
            let done = merged.take_after(&own, "faster", |number| {
                if number == at {
                    write(name, "mine");
                    if name == "a.sql" {
                        write("c.txt", "c, saved too");
                    }
                }
            });
            let why = done.expect_err("something changed");
            assert!(why.starts_with("nothing was changed: `"), "{why}");
            assert!(why.contains("changed in the meantime"), "{why}");
            let mut expected = expected.map(str::to_owned);
            if name == "a.sql" {
                expected[2] = "c, saved too".to_owned();
            }
            let found = ["a.sql", "b.txt", "c.txt"].map(|name| read(name).unwrap_or_default());
            assert_eq!(found, expected, "{at} {name}");
            assert_eq!(interrupted(home.path(), folder.path()).expect("read"), []);
        }
    }
}
