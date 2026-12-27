//! Reads the code of a Python step and says how its work grows with the rows of its
//! inputs, and roughly how much there is. Starts nothing and looks at no data.
//!
//! It goes through the code like Python would, but instead of values it keeps how large
//! they are. What a call does is known for the usual packages, see `calls.rs`. Whatever it
//! does not know for sure makes the whole step "not known", with the line, because a guess
//! that looks sure and is wrong is worse than none.

use std::collections::BTreeMap;
use std::thread;

use crate::command::{Setting, Type};
use crate::complexity::{Amount, Growth, Kind, Part};
use crate::similar::did_you_mean;

mod arguments;
mod arrays;
mod builtin;
mod calls;
mod files;
mod models;
mod often;
mod size;
#[cfg(test)]
mod strange;
mod tables;
#[cfg(test)]
mod tests;
pub(crate) mod tree;
mod turns;
mod value;
mod walk;

use size::{Size, Symbols};

/// Files with more bytes than this are not read.
pub(crate) const MOST_BYTES: usize = tree::LONGEST;
/// A line of a file has so many bytes on average.
pub(crate) const PER_LINE: f64 = files::LINE;

/// The tree of a file can be as deep as `tree::DEEPEST`, and each level takes up to 9 kB
/// in the development build. The interpreter gets the rest.
const STACK: usize = 256 * 1024 * 1024;
/// So many pieces of code are looked at for one step, more than any real one needs. This
/// counts, and looks at no clock, so that every computer gives the same answer.
const MOST: usize = 200_000;
/// The same for all steps of a project together.
pub(crate) const MOST_TOGETHER: usize = 10 * MOST;
/// The most of a line of code that is shown.
const MOST_SHOWN: usize = 80;

/// Why code does not tell.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// It calls something that nobody knows, with that name.
    Call(String),
    /// A loop whose number of turns cannot be told.
    Turns,
    /// A function that calls itself.
    Recursion,
    /// How often something happens depends on a number in the data.
    Number,
    /// It depends on how many different values there are.
    Different,
    /// Something with that name can hold anything.
    Holds(String),
    /// Something in a loop gets larger in a way that nobody can follow.
    Grows(String),
    /// A file of the project, or `*`, that cannot be followed.
    Import(String),
    /// A decorator that nobody knows.
    Decorator(String),
    /// It makes code on the way, as `eval` does.
    Made,
    /// It changes what a package does.
    Patched,
    /// There is no function `run`.
    NoRun,
    /// `run` has a parameter with the first name, which the step does not get. The second
    /// is what was probably meant.
    Takes(String, Option<String>),
    /// No parameter of `run` takes the input with that name.
    Leaves(String),
    /// With the reason of the parser.
    NotPython(String),
    NotText,
    TooLong,
    TooDeep,
    /// It takes too long to read all of it.
    TooMuch,
}

impl Why {
    /// Whether the step cannot work like this, as far as anybody can see from here.
    pub fn is_mistake(&self) -> bool {
        let is_about_run = matches!(self, Self::NoRun | Self::Takes(..) | Self::Leaves(_));
        is_about_run || matches!(self, Self::NotPython(_))
    }

    /// Such as "Did you mean `daily`?"
    pub fn suggestion(&self) -> Option<String> {
        match self {
            Self::Takes(_, meant) => meant.as_deref().map(did_you_mean),
            _ => None,
        }
    }
}

/// A line of code.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub file: String,
    pub line: usize,
    /// What is there, from the first word on. Written by whoever made the project.
    pub code: String,
    /// How many spaces come before it.
    pub indent: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Untold {
    pub why: Why,
    pub place: Option<Place>,
}

/// What makes code grow fast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// A loop inside a loop goes over all of that.
    Loops(String),
    /// Something in a loop goes over all of that.
    Inside(String),
    /// One call does all of it.
    Call(String),
    /// Two tables are joined so that every row meets every other. With the rows of both
    /// today, if they are known.
    Pairs(Option<(u64, u64)>),
    /// A loop goes over all of that so many times, however much data there is.
    Again(String, u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heavy {
    pub cause: Cause,
    pub places: Vec<Place>,
}

/// A loop that goes over an input more than once, and the code says how often.
pub(crate) struct Repeat {
    heavy: Heavy,
    /// The work that would be saved if it did so only once.
    more: Size,
}

/// What a step gets for one of its inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Takes {
    Table,
    Value,
    File,
    Folder,
}

/// A module that a file imports.
pub(crate) enum Own {
    /// It does not belong to the project.
    No,
    /// Its path in the project, and what is in it if that can be read.
    File(String, Option<Vec<u8>>),
}

/// What there is to know about a step besides its code.
pub(crate) struct About {
    /// The path of its file in the project.
    pub path: String,
    pub code: Vec<u8>,
    pub inputs: Vec<(String, Takes)>,
    pub settings: BTreeMap<String, Setting>,
    pub gives: BTreeMap<String, Type>,
    /// The files that `uses` names, with their size in bytes.
    pub uses: BTreeMap<String, u64>,
    /// Finds a module of the project. It gets the path of the file that imports it, and the
    /// name as it is there.
    pub own: Finds,
}

pub(crate) type Finds = Box<dyn Fn(&str, &str) -> Own + Send>;

/// How much of an input there is today.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Today {
    /// Rows of a table, or lines of a file. Nothing if nobody knows.
    pub rows: Option<f64>,
    pub columns: f64,
}

/// What the code tells.
pub(crate) struct Told {
    symbols: Symbols,
    costs: Vec<(Kind, Size)>,
    /// How many rows or lines each result has.
    gives: BTreeMap<String, Size>,
    pub growth: Growth,
    /// Only if it grows faster than its data. Without what depends on the data of today.
    heavy: Option<Heavy>,
    /// The rows of two tables that are paired, if that is why.
    pairs: Option<(Size, Size)>,
    /// Only if it does not grow so fast.
    repeats: Vec<Repeat>,
}

impl Told {
    /// The parts of the work with the data of today. Nothing if the size of an input is
    /// not known, and matters.
    pub fn parts(&self, today: &[Today]) -> Option<Vec<Part>> {
        let of: Vec<_> = today.iter().map(|one| (one.rows, one.columns)).collect();
        let rows = today.iter().filter_map(|one| one.rows).fold(0.0, f64::max);
        let mut parts: BTreeMap<(Kind, Growth), f64> = BTreeMap::new();
        for (kind, size) in &self.costs {
            for (growth, one) in self.symbols.by_growth(size) {
                let extra = self.symbols.today(&one, &of)?;
                *parts.entry((*kind, growth)).or_default() += extra.max(0.0);
            }
        }
        let part = |((kind, growth), extra): ((Kind, Growth), f64)| Part {
            kind,
            amount: Amount {
                extra: extra.min(1e30),
                ..Amount::default()
            },
            growth,
            rows,
        };
        Some(parts.into_iter().map(part).collect())
    }

    /// What makes it grow faster than its data, if it does.
    pub fn heavy(&self, today: &[Today]) -> Option<Heavy> {
        let mut heavy = self.heavy.clone()?;
        if let (Cause::Pairs(rows), Some((one, other))) = (&mut heavy.cause, &self.pairs) {
            let of: Vec<_> = today.iter().map(|one| (one.rows, one.columns)).collect();
            let count = |size| Some(self.symbols.today(size, &of)?.round() as u64);
            *rows = count(one).zip(count(other));
        }
        Some(heavy)
    }

    /// The loop that makes the most work by going over an input again and again, and how
    /// much of it, in bytes.
    pub fn repeats(&self, today: &[Today]) -> Option<(&Heavy, f64)> {
        let of: Vec<_> = today.iter().map(|one| (one.rows, one.columns)).collect();
        let all = self.repeats.iter().filter_map(|one| {
            let more = self.symbols.today(&one.more, &of)?;
            Some((&one.heavy, more))
        });
        all.max_by(|(_, one), (_, other)| one.total_cmp(other))
    }

    /// The rows of a result today, if that can be said.
    pub fn rows_of(&self, result: &str, today: &[Today]) -> Option<f64> {
        let of: Vec<_> = today.iter().map(|one| (one.rows, one.columns)).collect();
        self.symbols.today(self.gives.get(result)?, &of)
    }
}

/// Reads the code of a step. Never crashes, however strange the file is. `left` is how much
/// may still be looked at for all steps together, and gets less.
pub(crate) fn read(about: About, left: &mut usize) -> Result<Told, Untold> {
    let too_much = Untold {
        why: Why::TooMuch,
        place: None,
    };
    let most = MOST.min(*left);
    // Everything of the tree is gone before this ends. Taking it apart needs the stack too.
    let Some((told, looked_at)) = with_room(move || walk::read(&about, most)) else {
        return Err(too_much);
    };
    *left = left.saturating_sub(looked_at);
    told
}

/// Does something with a tree where its stack is large enough. Nothing if that broke.
pub(crate) fn with_room<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let worker = thread::Builder::new().stack_size(STACK).spawn(work);
    worker.ok()?.join().ok()
}
