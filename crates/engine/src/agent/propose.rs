//! How an agent hands its branch to the user: frozen, weighed and compared with the
//! project. Whether it is taken is up to the user, and nothing here can do that.

use std::collections::BTreeMap;

use super::{Found, Need, branch_name, in_use};
use crate::branch::Branch;
use crate::project::Project;
use crate::proposal::compare::Comparing;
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
    /// The branch and the project have the same steps.
    NoChange,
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
        let mut frozen = {
            let still = branch.keep_still().map_err(because)?;
            let _still = still.ok_or_else(|| {
                "a file of this branch is being written right now; try again".to_owned()
            })?;
            Frozen::new(&agent.home, branch, own)?
        };
        frozen.project.use_logins(&agent.logins);
        let (base, own_side) = (branch.base()?, Side::read(own)?);
        let side = Side::read(&frozen.project)?;
        let changed = side.changed(&base);
        if changed.is_empty() {
            return Err(NoProposal::NoChange);
        }
        let conflict = side.conflict(&base, &own_side, &own.folder, &changed);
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

        let access = agent.access(own)?;
        let there = agent.access_of_branch(own, branch, &frozen.project)?;
        let (Some(own_approved), Some(approved)) = (&access.approved, &there.approved) else {
            return Err(NoProposal::NeedsUser(there.needs));
        };
        if !there.compare {
            return Err(NoProposal::NeedsUser(there.needs));
        }
        let (store, own_store) = (branch.store(), Store::new(&own.folder));
        // Nothing may be deleted while it is compared.
        let _in_use = in_use(&own_store)?;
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
        let own_recipes = recipe::recipes(own, &own_data, &own_store).map_err(because)?;
        let recipes = recipe::recipes(&frozen.project, &data, &store).map_err(because)?;
        let results = results::find(
            &Known {
                project: own,
                store: &own_store,
                recipes: &own_recipes,
                side: &own_side,
                columns: columns(own, &before),
            },
            &Known {
                project: &frozen.project,
                store: &store,
                recipes: &recipes,
                side: &side,
                columns: columns(&frozen.project, &now),
            },
            &base,
            &Comparing {
                store: &store,
                engine,
                limits,
                stop: &self.stop,
            },
        );
        let results = results.map_err(|failure| failure.message)?;
        let new = New {
            name: &branch_name(branch),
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
        Ok(frozen.propose(&agent.home, own, new)?)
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
