//! How an agent hands its branch to the user: frozen, weighed and compared with the
//! project. Whether it is taken is up to the user, and nothing here can do that.

use std::collections::BTreeMap;

use super::{Found, Need, branch_name, in_use};
use crate::approval::visible;
use crate::branch::Branch;
use crate::project::Project;
use crate::proposal::compare::Comparing;
use crate::proposal::pages::{self, is_page};
use crate::proposal::refusal::{Alone, Refusal, Refusals};
use crate::proposal::results::{self, Columns, Known};
use crate::proposal::side::{Conflict, Side};
use crate::proposal::{self, Frozen, New, Price, Proposal};
use crate::recipe::{self, Data};
use crate::store::Store;

/// The most an agent can say about a proposal, in characters.
const LONGEST: usize = 500;

/// Why there is no proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoProposal {
    NeedsUser(Vec<Need>),
    /// The branch and the project have the same steps, views and stories.
    NoChange,
    /// The user refused exactly this already, maybe in another branch.
    Refused {
        branch: String,
        why: Option<String>,
    },
    /// The user changed this file after the branch began, and so did the agent for this
    /// step.
    UserChanged {
        step: String,
        file: String,
    },
    /// The user has a file with this name that no step of the project uses.
    FileExists {
        step: String,
        file: String,
    },
    Because(String),
}

impl From<String> for NoProposal {
    fn from(why: String) -> Self {
        Self::Because(why)
    }
}

impl super::Asking {
    /// Proposes the branch as it is now. Runs nothing: a result that is not there is not
    /// compared.
    pub fn propose(
        &self,
        own: &Project,
        branch: &Branch,
        why: &str,
    ) -> Result<Proposal, NoProposal> {
        let because = |error: std::io::Error| NoProposal::Because(error.to_string());
        let agent = &*self.agent;
        if why.trim().is_empty() || why.chars().count() > LONGEST {
            return Err(NoProposal::Because(format!(
                "`why` needs a reason with at most {LONGEST} characters"
            )));
        }
        // First of all, because most of what follows reads files of the user.
        let access = agent.access(own)?;
        let Some(own_approved) = &access.approved else {
            return Err(NoProposal::NeedsUser(access.needs));
        };
        let scout = self.scout_for(&[&agent.folder, branch.folder()]);
        let scout = scout.map_err(|problems| {
            let problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
            problems.join("\n")
        })?;
        let (store, own_store) = (branch.store(), Store::new(&own.folder));
        // Nothing may be deleted while it is compared, and the user cannot take an earlier
        // one before this one is there.
        let _in_use = in_use(&own_store)?;
        let mut frozen = {
            let still = branch.keep_still().map_err(because)?;
            let _still = still.ok_or_else(|| {
                "a file of this branch is being written right now; try again".to_owned()
            })?;
            Frozen::new(&agent.home, branch, own, &scout)?
        };
        frozen.project.use_logins(&agent.logins);
        // Refuses what is hidden before anything of it is compared.
        let there = agent.access_of_branch(own, branch, &frozen.project)?;
        let (base, own_side) = (branch.base()?, Side::read(own)?);
        let side = Side::read(&frozen.project)?;
        let mut changed = side.changed(&base.side);
        // What the user has already.
        let is_other = side.changed(&own_side);
        changed.retain(|name| !is_page(name) || is_other.contains(name));
        // The copy is without them, and the agent has to hear that.
        if let Some((page, why)) = pages::odd(branch.folder(), &scout).first() {
            let page = visible(page);
            return Err(NoProposal::Because(format!(
                "`{page}` has a mistake: {why}"
            )));
        }
        for page in changed.iter().filter(|name| is_page(name)) {
            if let Some(mistake) = pages::mistakes(&frozen.project, page).first() {
                return Err(NoProposal::Because(format!(
                    "`{page}` has a mistake: {mistake}"
                )));
            }
        }
        if changed.is_empty() {
            return Err(NoProposal::NoChange);
        }
        let name = branch_name(branch);
        let brought = side.brings(&base.side);
        let is_open = |refusals: &Refusals| match refusals.about(&brought) {
            None => Ok(()),
            Some(refusal) => {
                let Refusal { branch, why, .. } = refusal.clone();
                Err(NoProposal::Refused { branch, why })
            }
        };
        is_open(&Refusals::read(&agent.home, &own.folder).map_err(because)?)?;
        let conflict = side.conflict(&base.side, &own_side, own, &changed);
        match conflict.map_err(because)? {
            None => {}
            Some(Conflict::Changed { step, file }) => {
                return Err(NoProposal::UserChanged { step, file });
            }
            Some(Conflict::Unused { step, file }) => {
                return Err(NoProposal::FileExists { step, file });
            }
        }
        // Before anything is read, so that no change is missed.
        let looks = proposal::looks(own);

        let Some(approved) = there.approved.as_ref().filter(|_| there.compare) else {
            return Err(NoProposal::NeedsUser(there.needs));
        };
        let limits = agent
            .limits(&own.folder)
            .map_err(|need| NoProposal::NeedsUser(vec![need]))?;

        let before = self.weigh(own)?;
        let now = self.weigh_with(
            &frozen.project,
            &store,
            agent.access_of_branch(own, branch, &frozen.project)?,
            None,
        )?;
        let engine = &agent.engine;
        let own_data = Data::look(own, &own_store, engine, own_approved, &self.stop);
        let data = Data::look(&frozen.project, &store, engine, approved, &self.stop);
        let own_known = recipe::with_choices(own, &own_data, &own_store, None);
        let (own_recipes, own_answers, own_left_out) = own_known.map_err(because)?;
        let known = recipe::with_choices(&frozen.project, &data, &store, None);
        let (recipes, answers, left_out) = known.map_err(because)?;
        let results = results::find(
            &Known {
                project: own,
                store: &own_store,
                recipes: &own_recipes,
                answers: &own_answers,
                left_out: &own_left_out,
                side: &own_side,
                columns: columns(own, &before),
            },
            &Known {
                project: &frozen.project,
                store: &store,
                recipes: &recipes,
                answers: &answers,
                left_out: &left_out,
                side: &side,
                columns: columns(&frozen.project, &now),
            },
            &base.side,
            &Comparing::new(&store, engine, limits, &self.stop),
        );
        let results = results.map_err(|failure| failure.message)?;
        let new = New {
            name: &name,
            why: why.trim(),
            results,
            before: Price::of(&before.preflight),
            now: Price::of(&now.preflight),
            base,
            own: own_side,
            data: looks,
            there: side,
        };
        drop(now);
        // Otherwise it would replace an earlier one that is complete.
        self.scout.go_on().map_err(because)?;
        // The user can have refused the same while it was compared.
        let refusals = Alone::new(&agent.home, &own.folder).map_err(because)?;
        is_open(refusals.all())?;
        Ok(frozen.propose(&agent.home, own, new, &refusals)?)
    }

    /// Whether the user refused what is in this branch, or what it proposed last, and why.
    /// `project` is the branch.
    pub fn refusal(&self, own: &Project, branch: &Branch, project: &Project) -> Option<Refusal> {
        let home = &self.agent.home;
        let refusals = Refusals::read(home, &own.folder).ok()?;
        let brought = branch.base().and_then(|base| {
            let side = Side::read(project)?;
            Ok(side.brings(&base.side))
        });
        let name = branch_name(branch);
        let is_waiting = || proposal::is_there(home, &own.folder, &name).unwrap_or(false);
        let same = brought.ok().and_then(|brought| refusals.about(&brought));
        let refusal = same.or_else(|| refusals.of(&name).filter(|_| !is_waiting()));
        refusal.cloned()
    }
}

fn columns(project: &Project, found: &Found<'_>) -> BTreeMap<String, Columns> {
    let nodes = project.nodes.iter();
    nodes
        .filter_map(|node| {
            let shape = found.table_of(project, &node.name)?;
            Some((node.name.clone(), shape.columns.clone()))
        })
        .collect()
}
