//! Asks databases how much their steps would read.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::thread;

use super::{TooMuch, Unknown, placed};
use crate::complexity::{self, Amount, Basis, Growth, Open, Part, Work};
use crate::database::{self, query, run};
use crate::project::{Kind, Node, Project};

/// How many questions go out at the same time.
const AT_ONCE: usize = 8;

type Found<'a> = (
    BTreeMap<&'a str, Result<Work, Unknown>>,
    BTreeMap<&'a str, TooMuch<'a>>,
);

/// The work of each step that runs in a database, and those that would not start.
pub(super) fn look<'a>(project: &'a Project, stop: &AtomicBool) -> Found<'a> {
    let nodes = project.nodes.iter();
    let nodes: Vec<&Node> = nodes
        .filter(|node| matches!(node.kind, Kind::Remote(_)))
        .collect();
    let mut all: BTreeMap<&str, Result<database::Amount, Unknown>> = BTreeMap::new();
    let mut too_much = BTreeMap::new();
    for some in nodes.chunks(AT_ONCE) {
        thread::scope(|scope| {
            let asked: Vec<_> = some
                .iter()
                .map(|node| (*node, scope.spawn(|| ask(project, node, stop))))
                .collect();
            for (node, answer) in asked {
                let broken = |_| {
                    Err(Unknown::Broken(
                        "Cakrawala itself made a mistake here".into(),
                    ))
                };
                let answer = answer.join().unwrap_or_else(broken);
                let answer = answer.map(|(amount, limited)| {
                    // One that runs inside another does not start by itself.
                    if project.runs_inside(&node.name).is_empty() {
                        too_much.extend(limited.map(|it| (&node.name[..], it)));
                    }
                    amount
                });
                all.insert(&node.name, answer);
            }
        });
    }
    let own = own_part(project, &nodes, &all);
    let work = |(name, found): (&'a str, Result<database::Amount, Unknown>)| {
        let found = found.map(|amount| work(amount, own[name]));
        (name, found)
    };
    (all.into_iter().map(work).collect(), too_much)
}

type Asked<'a> = (database::Amount, Option<TooMuch<'a>>);

fn ask<'a>(project: &'a Project, node: &'a Node, stop: &AtomicBool) -> Result<Asked<'a>, Unknown> {
    let Kind::Remote(remote) = &node.kind else {
        return Err(Unknown::Silent);
    };
    let login = project.login(&remote.connection).map_err(Unknown::Broken)?;
    let broken = |failure| Unknown::Broken(placed(project, &node.name, failure));
    let database = database::open(login).map_err(broken)?;
    let estimate = run::estimate(project, node, &*database, stop).map_err(broken)?;
    let amount = estimate.amount.ok_or(Unknown::Silent)?;
    let too_much = estimate.over(login).map(|bytes| TooMuch {
        connection: &remote.connection,
        bytes,
        limit: login.limits.read,
    });
    Ok((amount, too_much))
}

/// How much of what a step reads is not read by the steps inside it, as a part
/// from 0 to 1. A filter in the last one can make the first ones read less.
fn own_part<'a>(
    project: &'a Project,
    nodes: &[&'a Node],
    all: &BTreeMap<&'a str, Result<database::Amount, Unknown>>,
) -> BTreeMap<&'a str, f64> {
    let whole = |name: &str| {
        let amount = all.get(name).and_then(|found| found.as_ref().ok());
        amount.map_or(0.0, |amount| amount.bytes.unwrap_or(amount.rows))
    };
    let mut own: BTreeMap<&str, f64> = BTreeMap::new();
    // In run order, so the steps inside come first.
    for node in nodes {
        let inside: Vec<&str> = query::parts(project, node)
            .into_iter()
            .skip(1)
            .map(|node| &node.name[..])
            .filter(|name| !project.runs_inside(name).is_empty())
            .collect();
        let sum: f64 = inside.iter().filter_map(|name| own.get(name)).sum();
        let all = whole(&node.name);
        own.insert(&node.name, (all - sum).max(0.0));
        if project.runs_inside(&node.name).is_empty() && sum > all {
            for name in inside {
                own.entry(name).and_modify(|own| *own *= all / sum);
            }
        }
    }
    let part = |(name, own): (&'a str, f64)| (name, (own / whole(name).max(1.0)).min(1.0));
    own.into_iter().map(part).collect()
}

fn work(amount: database::Amount, own: f64) -> Work {
    let rows = amount.rows * own;
    Work {
        rows,
        parts: vec![Part {
            kind: complexity::Kind::Through,
            amount: Amount {
                bytes: amount.bytes.unwrap_or(0.0) * own,
                // Without a size, the rows have to do.
                values: if amount.bytes.is_none() { rows } else { 0.0 },
                extra: 0.0,
            },
            growth: Growth {
                power: 1,
                log: false,
            },
            rows,
        }],
        // The database guesses too.
        basis: Basis::Sampled,
        open: Some(Open::Database),
        learned: None,
        ..Work::default()
    }
}
