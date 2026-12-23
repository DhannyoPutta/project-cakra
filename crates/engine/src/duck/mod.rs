//! The built-in engine: DuckDB, in a process of its own for each job. If it
//! crashes or runs out of memory, only that job is lost.

mod child;
pub mod worker;

pub use child::Duck;

use serde::{Deserialize, Serialize};

use crate::recipe::is_remote;
use crate::run::{Failure, Job, Source};

/// What the engine asks of a worker: one line of JSON on its standard input.
#[derive(Serialize, Deserialize)]
enum Request {
    Run(Job),
    RemoteVersion(String),
}

impl Request {
    fn uses_network(&self) -> bool {
        match self {
            Self::RemoteVersion(_) => true,
            Self::Run(job) => {
                let steps = job.steps.iter().flat_map(|step| &step.inputs);
                let mut inputs = job.inputs.iter().chain(steps);
                inputs.any(|input| match &input.source {
                    Source::Csv(location) | Source::Parquet(location) => is_remote(location),
                    Source::Saved(_)
                    | Source::Step(_)
                    | Source::Many { .. }
                    | Source::Values(_) => false,
                })
            }
        }
    }
}

/// The worker's answer to `RemoteVersion`. `Run` answers with `None`.
type Reply = Result<Option<String>, Failure>;
