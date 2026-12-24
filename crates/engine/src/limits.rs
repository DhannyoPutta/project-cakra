//! How far a step may go, who said so, and what to say when it went too far.
//! Only compares and words limits. Whether one was passed is found elsewhere.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::database::limits::size_in_words;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SetBy {
    /// The project file. It can come from a stranger, so it can only make the
    /// limits of the user stricter.
    Project,
    User,
    /// Nobody. It protects the computer, as long as the user says nothing else.
    Computer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit<T> {
    pub most: T,
    pub set_by: SetBy,
}

/// What a step may use at most. Without a value there is no limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Limits {
    pub time: Option<Limit<Duration>>,
    /// Bytes of everything the step started, together.
    pub memory: Option<Limit<u64>>,
    /// Bytes of the result and the temporary files in `.cakrawala`. Programs can
    /// also have files without a name, such as Python's `TemporaryFile`. Linux
    /// shows those while they are open. On macOS they do not count.
    pub disk: Option<Limit<u64>>,
    /// Bytes of the disk that have to stay free, whoever fills it.
    pub room: Option<Limit<u64>>,
}

impl Limits {
    pub fn new(
        set_by: SetBy,
        time: Option<Duration>,
        memory: Option<u64>,
        disk: Option<u64>,
    ) -> Self {
        Self {
            time: time.map(|most| Limit { most, set_by }),
            memory: memory.map(|most| Limit { most, set_by }),
            disk: disk.map(|most| Limit { most, set_by }),
            room: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The smaller one of each.
    #[must_use]
    pub fn stricter(self, other: Self) -> Self {
        Self {
            time: smaller(self.time, other.time),
            memory: smaller(self.memory, other.memory),
            disk: smaller(self.disk, other.disk),
            // Only the computer has one.
            room: self.room.or(other.room),
        }
    }

    /// The limits for a query. DuckDB takes no more than 80% of the memory by itself, and
    /// moves the rest to the disk. With a limit of its own, it could not share its
    /// process with others.
    #[must_use]
    pub fn of_query(self) -> Self {
        Self {
            memory: self.memory.filter(|limit| limit.set_by != SetBy::Computer),
            ..self
        }
    }
}

fn smaller<T: PartialOrd>(one: Option<Limit<T>>, other: Option<Limit<T>>) -> Option<Limit<T>> {
    match (one, other) {
        (Some(one), Some(other)) if other.most < one.most => Some(other),
        (one, other) => one.or(other),
    }
}

/// The limit that a step went over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Over {
    Time(Limit<Duration>),
    Memory(Limit<u64>),
    Disk(Limit<u64>),
    /// Too little of the disk was free.
    Room(Limit<u64>),
}

impl Over {
    /// Which of these limits a step that needs as much as before goes over too.
    pub fn comes_again(self, limits: &Limits) -> Option<Self> {
        fn too_low<T: PartialOrd>(before: Limit<T>, now: Option<Limit<T>>) -> Option<Limit<T>> {
            now.filter(|now| now.most <= before.most)
        }
        match self {
            Self::Time(before) => too_low(before, limits.time).map(Self::Time),
            Self::Memory(before) => too_low(before, limits.memory).map(Self::Memory),
            Self::Disk(before) => too_low(before, limits.disk).map(Self::Disk),
            // Another program could have filled the disk, or the user made room since.
            Self::Room(_) => None,
        }
    }

    pub fn set_by(self) -> SetBy {
        match self {
            Self::Time(limit) => limit.set_by,
            Self::Memory(limit) | Self::Disk(limit) | Self::Room(limit) => limit.set_by,
        }
    }
}

/// The whole sentence for people, without what happened to its result.
impl fmt::Display for Over {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = crate::manifest::FILE;
        match self {
            Self::Time(limit) => {
                let most = time_in_words(limit.most);
                match limit.set_by {
                    SetBy::User => write!(f, "it went over your limit of {most}."),
                    SetBy::Computer => write!(f, "it went over the limit of {most}."),
                    SetBy::Project => write!(f, "it went over the limit of {most} in {file}."),
                }
            }
            Self::Memory(limit) => {
                let most = size_in_words(limit.most);
                match limit.set_by {
                    SetBy::User => write!(f, "it needed more than your limit of {most} of memory."),
                    SetBy::Computer => write!(
                        f,
                        "it needed more than {most} of memory, and the computer needs the rest."
                    ),
                    SetBy::Project => write!(
                        f,
                        "it needed more than the limit of {most} of memory in {file}."
                    ),
                }
            }
            Self::Disk(limit) => {
                let most = size_in_words(limit.most);
                match limit.set_by {
                    SetBy::User => write!(f, "it wrote more than your limit of {most} to disk."),
                    SetBy::Computer => write!(f, "it wrote more than {most} to disk."),
                    SetBy::Project => write!(
                        f,
                        "it wrote more to disk than the limit of {most} in {file}."
                    ),
                }
            }
            Self::Room(limit) => {
                let most = size_in_words(limit.most);
                write!(f, "less than {most} of the disk was free.")
            }
        }
    }
}

/// Short, as in the project file: `90 s` or `10 min`.
pub fn time_in_words(time: Duration) -> String {
    let seconds = time.as_secs();
    for (unit, one) in [("h", 3600), ("min", 60)] {
        if seconds >= one && seconds.is_multiple_of(one) {
            return format!("{} {unit}", seconds / one);
        }
    }
    format!("{seconds} s")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(set_by: SetBy, seconds: u64) -> Limits {
        Limits::new(set_by, Some(Duration::from_secs(seconds)), None, None)
    }

    #[test]
    fn a_project_can_only_make_a_limit_stricter() {
        let user = seconds(SetBy::User, 60);
        for (project, expected) in [(10, SetBy::Project), (600, SetBy::User)] {
            let project = seconds(SetBy::Project, project);
            let both = project.stricter(user);
            assert_eq!(both.time.expect("a limit").set_by, expected);
            assert_eq!(both, user.stricter(project));
        }
        // Each by itself, also if only one of them has it.
        let memory = Limits::new(SetBy::Project, None, Some(5), None);
        let both = memory.stricter(user);
        assert_eq!((both.time, both.memory), (user.time, memory.memory));
        assert_eq!(both.disk, None);
    }

    #[test]
    fn it_says_which_limit_and_who_set_it() {
        let time = |set_by, seconds| {
            Over::Time(Limit {
                most: Duration::from_secs(seconds),
                set_by,
            })
        };
        let size = |set_by| Limit {
            most: 4_000_000_000,
            set_by,
        };
        for (over, expected) in [
            (
                time(SetBy::Project, 1),
                "it went over the limit of 1 s in cakrawala.toml.",
            ),
            (
                time(SetBy::Project, 90),
                "it went over the limit of 90 s in cakrawala.toml.",
            ),
            (time(SetBy::User, 600), "it went over your limit of 10 min."),
            (
                time(SetBy::User, 172_800),
                "it went over your limit of 48 h.",
            ),
            (
                Over::Memory(size(SetBy::Computer)),
                "it needed more than 4 GB of memory, and the computer needs the rest.",
            ),
            (
                Over::Room(size(SetBy::Computer)),
                "less than 4 GB of the disk was free.",
            ),
            (
                Over::Memory(size(SetBy::User)),
                "it needed more than your limit of 4 GB of memory.",
            ),
            (
                Over::Disk(size(SetBy::Project)),
                "it wrote more to disk than the limit of 4 GB in cakrawala.toml.",
            ),
        ] {
            assert_eq!(over.to_string(), expected);
        }
    }

    #[test]
    fn only_a_higher_limit_can_help() {
        let before = seconds(SetBy::User, 60).time.map(Over::Time);
        let before = before.expect("a limit");
        for (now, expected) in [(59, true), (60, true), (61, false)] {
            let now = seconds(SetBy::Project, now);
            let again = expected.then(|| now.time.map(Over::Time)).flatten();
            assert_eq!(before.comes_again(&now), again);
        }
        let memory = Limits::new(SetBy::User, None, Some(5), None);
        assert_eq!(before.comes_again(&memory), None);
    }
}
