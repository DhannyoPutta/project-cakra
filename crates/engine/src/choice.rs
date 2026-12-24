//! Yes/no choices: which steps an answer leaves out, and which source of an
//! input ran.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::command::{OUTPUT, Type};
use crate::manifest::FILE;
use crate::problem::Problem;
use crate::project::{Node, Project};
use crate::store::Saved;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Yes,
    No,
}

impl Answer {
    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "yes" => Some(Self::Yes),
            "no" => Some(Self::No),
            _ => None,
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Yes => Self::No,
            Self::No => Self::Yes,
        }
    }
}

impl From<bool> for Answer {
    fn from(yes: bool) -> Self {
        match yes {
            true => Self::Yes,
            false => Self::No,
        }
    }
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Yes => "yes",
            Self::No => "no",
        })
    }
}

/// An answer, and the step it is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub choice: String,
    pub answer: Answer,
}

/// The answer in the result of a step, if that is a choice.
pub(crate) fn answer(saved: &Saved) -> Result<Option<Answer>, String> {
    let Some(result) = saved.results.get(OUTPUT) else {
        return Ok(None);
    };
    if result.kind != Type::Choice {
        return Ok(None);
    }
    std::fs::read_to_string(&result.path)
        .ok()
        .and_then(|text| Answer::parse(&text))
        .map(Some)
        .ok_or_else(|| "its saved answer cannot be read".to_owned())
}

/// Where a node stands that another one needs.
pub(crate) enum State {
    /// It has not ended, or nobody knows its answer.
    Open,
    There,
    LeftOut(Said),
    /// It failed, or was skipped because another step failed.
    Broken,
}

/// What this means for the node that needs them.
pub(crate) enum Turn<'a> {
    Wait,
    /// The node, with only those sources of its inputs that ran.
    Go(Box<Node>),
    LeftOut(Said),
    Broken(&'a str),
    /// Two sources of one input ran.
    Twice(String),
}

/// Whether it is the turn of a node. `answer` is asked about choices that are
/// `State::There`.
pub(crate) fn turn<'a>(
    project: &Project,
    node: &'a Node,
    state: impl Fn(&str) -> State,
    answer: impl Fn(&str) -> Option<Answer>,
) -> Turn<'a> {
    let mut waits = false;
    // Whether a step that is still open could leave this one out.
    let mut undecided = false;
    let mut broken = None;
    for after in &node.after {
        match (state(&after.node), after.answer) {
            (State::There, Some(wanted)) => match answer(&after.node) {
                Some(given) if given != wanted => {
                    return Turn::LeftOut(Said {
                        choice: after.node.clone(),
                        answer: given,
                    });
                }
                Some(_) => {}
                None => (waits, undecided) = (true, true),
            },
            (State::LeftOut(said), Some(_)) => return Turn::LeftOut(said),
            // Whoever only waits for a step does not need its result.
            (State::There | State::LeftOut(_), None) => {}
            (State::Open, wanted) => {
                waits = true;
                undecided |= wanted.is_some();
            }
            (State::Broken, _) => broken = broken.or(Some(&after.node[..])),
        }
    }

    let mut ran = Vec::new();
    // The last reason for each input that has no source so far.
    let mut left_out: BTreeMap<&str, Said> = BTreeMap::new();
    let mut maybe = BTreeSet::new();
    for input in &node.inputs {
        match state(&input.node) {
            State::There => ran.push(input),
            State::Open => {
                waits = true;
                undecided |= project.conditions.can_be_left_out(&input.node);
                maybe.insert(&input.name[..]);
            }
            State::LeftOut(said) => {
                left_out.insert(&input.name, said);
            }
            State::Broken => {
                broken = broken.or(Some(&input.node[..]));
                maybe.insert(&input.name[..]);
            }
        }
    }
    for (name, said) in left_out {
        if !maybe.contains(name) && ran.iter().all(|input| input.name != name) {
            return Turn::LeftOut(said);
        }
    }
    // A step that turns out to be left out did not need the one that failed.
    // Without this, the end would depend on which of them is faster.
    if let Some(broken) = broken.filter(|_| !undecided) {
        return Turn::Broken(broken);
    }
    if waits {
        return Turn::Wait;
    }
    for (index, input) in ran.iter().enumerate() {
        if let Some(first) = ran[..index].iter().find(|first| first.name == input.name) {
            return Turn::Twice(twice(&input.name, &first.node, &input.node));
        }
    }
    let mut now = node.clone();
    now.inputs = ran.into_iter().cloned().collect();
    Turn::Go(Box::new(now))
}

pub(crate) fn twice(input: &str, first: &str, second: &str) -> String {
    format!("its input `{input}` gets two results, because both `{first}` and `{second}` run")
}

/// The answers without which a node is left out, as far as the project file
/// tells.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Condition {
    needs: BTreeSet<(String, Answer)>,
    /// Whether nothing else can leave it out.
    exact: bool,
}

impl Condition {
    /// Whether the two can never both run.
    fn excludes(&self, other: &Self) -> bool {
        let opposite = |(choice, answer): &(String, Answer)| (choice.clone(), answer.other());
        self.needs
            .iter()
            .any(|need| other.needs.contains(&opposite(need)))
    }

    /// Whether this one runs each time that the other does.
    fn always_with(&self, other: &Self) -> bool {
        self.exact && self.needs.is_subset(&other.needs)
    }

    /// The condition for one of these to run.
    fn any(mut of: Vec<Self>) -> Self {
        // "a and yes" or "a and no" is just "a".
        while let Some((first, second)) = pair(&of) {
            let second = of.remove(second);
            of[first].needs.retain(|need| second.needs.contains(need));
        }
        let mut of = of.into_iter();
        let mut one = of.next().unwrap_or_default();
        for other in of {
            one.needs.retain(|need| other.needs.contains(need));
            one.exact = false;
        }
        one
    }
}

/// Two conditions that differ only in one answer.
fn pair(of: &[Condition]) -> Option<(usize, usize)> {
    let differ = |a: &Condition, b: &Condition| {
        let mut different = a.needs.symmetric_difference(&b.needs);
        let (one, two, three) = (different.next(), different.next(), different.next());
        let is_same_choice = one.map(|(choice, _)| choice) == two.map(|(choice, _)| choice);
        a.exact && b.exact && two.is_some() && three.is_none() && is_same_choice
    };
    (0..of.len()).find_map(|second| {
        let first = (0..second).find(|first| differ(&of[*first], &of[second]))?;
        Some((first, second))
    })
}

/// By the name of the node.
#[derive(Debug, Clone, Default)]
pub(crate) struct Conditions(BTreeMap<String, Condition>);

impl Conditions {
    /// Expects the nodes in run order.
    pub fn new(nodes: &[Node]) -> Self {
        let mut all: BTreeMap<String, Condition> = BTreeMap::new();
        for node in nodes {
            let mut own = Condition {
                needs: BTreeSet::new(),
                exact: true,
            };
            let mut add = |other: Condition| {
                own.needs.extend(other.needs);
                own.exact &= other.exact;
            };
            for after in &node.after {
                if let Some(answer) = after.answer {
                    add(all[&after.node].clone());
                    add(Condition {
                        needs: BTreeSet::from([(after.node.clone(), answer)]),
                        exact: true,
                    });
                }
            }
            for sources in node.sources().values() {
                add(Condition::any(
                    sources.iter().map(|from| all[*from].clone()).collect(),
                ));
            }
            all.insert(node.name.clone(), own);
        }
        Self(all)
    }

    /// The answers without which a node is left out.
    pub fn needs<'a>(&'a self, node: &str) -> impl Iterator<Item = (&'a str, Answer)> + use<'a> {
        let needs = self.0.get(node).into_iter().flat_map(|it| &it.needs);
        needs.map(|(choice, answer)| (&choice[..], *answer))
    }

    pub fn can_be_left_out(&self, node: &str) -> bool {
        let condition = self.0.get(node);
        condition.is_some_and(|condition| !condition.exact || !condition.needs.is_empty())
    }

    /// Whether an answer always leaves out one of the two.
    pub fn exclude(&self, a: &str, b: &str) -> bool {
        match (self.0.get(a), self.0.get(b)) {
            (Some(a), Some(b)) => a.excludes(b),
            _ => false,
        }
    }

    /// Finds steps that cannot work, whatever the answers are.
    pub fn problems(&self, nodes: &[Node]) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut hopeless = BTreeSet::new();
        for node in nodes {
            let condition = &self.0[&node.name];
            let sources = node.sources();
            if condition.excludes(condition) {
                let needs = node.inputs.iter().map(|input| &input.node);
                let needs = needs.chain(node.after.iter().map(|after| &after.node));
                // One message is enough for everything that comes after it.
                if !needs.into_iter().any(|need| hopeless.contains(need)) {
                    problems.push(self.hopeless(node, condition));
                }
                hopeless.insert(&node.name);
                continue;
            }
            for (name, sources) in sources {
                for (index, second) in sources.iter().enumerate() {
                    for first in &sources[..index] {
                        let (a, b) = (&self.0[*first], &self.0[*second]);
                        // What the node itself needs can leave one out as well.
                        let can_both =
                            !a.excludes(b) && ![a, b].iter().any(|c| c.excludes(condition));
                        if can_both && (a.always_with(b) || b.always_with(a)) {
                            let line = node.inputs.iter().find(|input| input.node == **second);
                            problems.push(Problem::new(
                                FILE,
                                line.map(|input| input.line),
                                format!(
                                    "`{}` gets `{name}` twice: `{first}` and `{second}` can both run",
                                    node.name
                                ),
                            ));
                        }
                    }
                }
            }
        }
        problems
    }

    fn hopeless(&self, node: &Node, condition: &Condition) -> Problem {
        let both = condition.needs.iter().find(|(choice, answer)| {
            *answer == Answer::Yes && condition.needs.contains(&(choice.clone(), Answer::No))
        });
        let choice = both.map_or("", |(choice, _)| choice);
        let mut message = format!(
            "node `{}` can never run: it needs `{choice}` to say both yes and no",
            node.name
        );
        let inputs = &node.inputs;
        let pair = inputs.iter().enumerate().find_map(|(index, second)| {
            let mut firsts = inputs[..index].iter();
            let first = firsts.find(|first| self.exclude(&first.node, &second.node))?;
            Some((first, second))
        });
        if let Some((first, second)) = pair {
            message += &format!(
                "; to take the result of the one that ran, write `{{ {} = [\"{}\", \"{}\"] }}`",
                first.name, first.node, second.node
            );
        }
        Problem::new(FILE, node.line, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn condition(needs: &[&str]) -> Condition {
        let need = |text: &&str| {
            let (choice, answer) = text.split_once('.').expect("an answer");
            (choice.to_owned(), Answer::parse(answer).expect("yes or no"))
        };
        Condition {
            needs: needs.iter().map(need).collect(),
            exact: true,
        }
    }

    #[test]
    fn branches_that_cover_every_answer_have_no_condition() {
        for (of, expected, exact) in [
            (&[&["a.yes"][..], &["a.no"]][..], &[][..], true),
            (&[&["b.no", "a.yes"], &["b.no", "a.no"]], &["b.no"], true),
            (
                &[&["a.no"], &["a.yes", "b.no"], &["a.yes", "b.yes"]],
                &[],
                true,
            ),
            // Neither runs if both say no.
            (&[&["a.yes"], &["b.yes"]], &[], false),
            (&[&["a.yes", "c.no"], &["b.yes", "c.no"]], &["c.no"], false),
        ] {
            let found = Condition::any(of.iter().map(|needs| condition(needs)).collect());
            let expected = Condition {
                exact,
                ..condition(expected)
            };
            assert_eq!(found, expected, "{of:?}");
        }
    }
}
