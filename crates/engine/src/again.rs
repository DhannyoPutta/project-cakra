//! Steps that went over a limit and would again, because neither the step nor the limit
//! changed. They do not start, so nobody has to wait or pay for them.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::Command;
use crate::flow::NotRun;
use crate::ledger::Ledger;
use crate::limits::Limits;
use crate::project::{Kind, Node, Project};
use crate::recipe::{Key, Recipes};
use crate::status::Standing;

/// What is known before a run starts.
#[derive(Debug, Default)]
pub(crate) struct Again {
    pub over: BTreeMap<String, NotRun>,
    /// These steps, and those that cannot run without one of them.
    pub stays: BTreeSet<String>,
}

impl Again {
    /// `limits` are those of the user and of the computer.
    pub fn find(
        project: &Project,
        standings: &[(String, Standing)],
        recipes: &Recipes,
        limits: Limits,
        ledger: &Ledger,
    ) -> Self {
        let mut found = Self::default();
        // What these give can be something else than before, so nothing is sure after them.
        let mut moving: BTreeSet<&str> = BTreeSet::new();
        for node in &project.nodes {
            let name = &node.name[..];
            let before = || {
                let inputs = node.inputs.iter().map(|input| &input.node[..]);
                inputs.chain(node.after.iter().map(|after| &after.node[..]))
            };
            // With several sources, another one can still be there.
            if !node.has_several_sources() && before().any(|need| found.stays.contains(need)) {
                found.stays.insert(name.to_owned());
                continue;
            }
            let after_moving = before().any(|need| moving.contains(need));
            let standing = standings.iter().find(|(known, _)| known == name);
            match standing.map(|(_, standing)| standing) {
                Some(Standing::Inside(_)) if !after_moving => continue,
                Some(Standing::Data | Standing::UpToDate(..) | Standing::LeftOut(..)) => continue,
                Some(Standing::WouldRun(_)) if !after_moving => {
                    let recipe = recipes.get(name).and_then(|recipe| recipe.as_ref().ok());
                    let why =
                        recipe.and_then(|recipe| over_again(limits, node, &recipe.key(), ledger));
                    if let Some(why) = why {
                        found.over.insert(name.to_owned(), why);
                        found.stays.insert(name.to_owned());
                        continue;
                    }
                }
                _ => {}
            }
            moving.insert(name);
        }
        found
    }

    /// What is left of a run without them.
    pub fn without(&self, standings: &mut Vec<(String, Standing)>) {
        standings.retain(|(name, _)| !self.stays.contains(name));
    }
}

/// Why it would be a waste to start a step that went over a limit the last time.
pub(crate) fn over_again(
    limits: Limits,
    node: &Node,
    key: &Key,
    ledger: &Ledger,
) -> Option<NotRun> {
    match &node.kind {
        Kind::Sql { .. } => {}
        // One that runs once for each file goes on where it was. And one that runs every
        // time does so because something can be different that nobody sees.
        Kind::Command(command) if is_steady(command) => {}
        _ => return None,
    }
    let limits = node.limits.stricter(limits);
    let before = ledger.overs_with(&node.name, &key.to_string()).ok()?;
    let mut again = before.into_iter().filter_map(|then| {
        let now = then.0.comes_again(&limits)?;
        Some(NotRun::OverAgain { then, now })
    });
    again.next()
}

fn is_steady(command: &Command) -> bool {
    command.reuse && command.for_each.is_none()
}
