//! The built-in engine: DuckDB, in a process of its own for each job. If it
//! crashes or runs out of memory, only that job is lost.
//!
//! Jobs that read the same remote file share a process, because DuckDB then
//! downloads it once. If one of them breaks it, the others run again alone.

mod child;
mod cost;
mod crew;
pub(crate) mod draw;
mod figure;
mod guess;
mod inside;
mod kind;
mod letters;
mod look;
mod peek;
mod plan;
mod sample;
mod scope;
mod sift;
mod size;
mod spread;
pub(crate) mod table;
mod texts;
mod weigh;
pub mod worker;
mod write;

pub use child::Duck;
pub use draw::{Across, At, Drawing, Drawn};
pub use figure::Showing;
pub use peek::{Start, Wanted};
pub use sift::{Filter, Listed, Listing, Sift, Sort};
pub use spread::{Spread, Spreading};
pub use write::{Form, Writing, Written};

use serde::{Deserialize, Serialize};

use crate::complexity::{Basis, Work};
use crate::recipe::is_remote;
use crate::run::{Failure, Job, JobInput, Source, Step};

/// Why a step has no estimate when it took too long to find one.
const TOO_LONG: &str = "it takes too long to find out what this does";

/// A table that nobody has read as a whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    /// The name and the type of each column.
    pub columns: Vec<(String, String)>,
    pub rows: f64,
    /// Where the number of rows comes from.
    pub basis: Basis,
}

/// What weighing finds out about a step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weighed {
    pub work: Work,
    /// Each input, by the name that the step has for it.
    pub inputs: Vec<(String, Shape)>,
    pub gives: Shape,
}

/// What the engine asks of a worker: one line of JSON on its standard input.
#[derive(Serialize, Deserialize)]
enum Request {
    Run(Vec<Job>),
    RemoteVersion(String),
    /// Only looks. Each step gets an answer of its own.
    Weigh {
        steps: Vec<Step>,
        one_by_one: bool,
    },
    Peek(Wanted),
    Draw(Drawing),
    Show(Showing),
    /// The row of one point of it.
    Row(Showing, (f64, f64)),
    List(Listing),
    Spread(Spreading),
    /// Everything of a table, in parts.
    Write(Writing),
}

impl Request {
    fn uses_network(&self) -> bool {
        match self {
            Self::RemoteVersion(_) => true,
            Self::Peek(_)
            | Self::Draw(_)
            | Self::Show(_)
            | Self::Row(..)
            | Self::List(_)
            | Self::Spread(_)
            | Self::Write(_) => false,
            Self::Weigh { steps, .. } => steps.iter().flat_map(|step| &step.inputs).any(is_on_web),
            Self::Run(jobs) => {
                let steps = jobs.iter().flat_map(|job| &job.steps);
                let inputs = jobs.iter().flat_map(|job| &job.inputs);
                let mut inputs = inputs.chain(steps.flat_map(|step| &step.inputs));
                inputs.any(is_on_web)
            }
        }
    }
}

fn is_on_web(input: &JobInput) -> bool {
    match &input.source {
        Source::Csv(location) | Source::Parquet(location) => is_remote(location),
        Source::Saved(_)
        | Source::Step(_)
        | Source::Many { .. }
        | Source::Values(_)
        | Source::Typed { .. } => false,
    }
}

/// The worker's answer: a version for `RemoteVersion`, and `Weighed` as JSON for
/// `Weigh`, `Start` for `Peek`, `Drawn` for `Draw`, `Figure` for `Show`, a list of
/// `Said` for `Row`, `Listed` for `List`, `Spread` for `Spread`, or
/// `Written` for `Write`. `Run` answers with `None`.
type Reply = Result<Option<String>, Failure>;

/// One line of JSON on the worker's standard output.
#[derive(Serialize, Deserialize)]
enum Line {
    /// This job of `Run` or step of `Weigh` has got its turn. Its time counts from now.
    Started(usize),
    /// The next part of what `Write` writes. All of them come before the end.
    Part(String),
    /// Comes as soon as a job ends.
    Ended(Answer),
}

#[derive(Serialize, Deserialize)]
struct Answer {
    /// The position in `Run` or `Weigh`, otherwise 0.
    job: usize,
    reply: Reply,
}
