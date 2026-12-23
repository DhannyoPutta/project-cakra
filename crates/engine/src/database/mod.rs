//! Databases that people already have (D9). A step with a `connection` runs in
//! one of them, in its own SQL, and only the result comes back.
//!
//! The project says that it needs a database and which kind. The address, user
//! and password are in the user's own folder, in `logins` (D24).

pub mod address;
pub mod clickhouse;
pub mod limits;
pub mod logins;
pub mod postgres;
pub(crate) mod query;
pub(crate) mod run;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::run::Failure;

/// Which kind of database it is. That decides the SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Brand {
    ClickHouse,
    Postgres,
}

impl Brand {
    pub const ALL: [Self; 2] = [Self::ClickHouse, Self::Postgres];

    /// The word in files.
    pub fn word(self) -> &'static str {
        match self {
            Self::ClickHouse => "clickhouse",
            Self::Postgres => "postgres",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|brand| brand.word() == word)
    }

    /// Whether it can stop a query that reads too much.
    pub fn can_limit_reading(self) -> bool {
        self == Self::ClickHouse
    }

    /// Reads the SQL of a step without running it.
    pub fn read(self, sql: &str) -> Result<Text, Failure> {
        match self {
            Self::ClickHouse => clickhouse::read(sql),
            Self::Postgres => postgres::read(sql),
        }
    }
}

/// The name that people know.
impl fmt::Display for Brand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ClickHouse => "ClickHouse",
            Self::Postgres => "PostgreSQL",
        })
    }
}

/// What is known about the SQL of a step from its text alone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    /// One query without a `;` at the end. It is safe to put it in brackets:
    /// all of its own brackets, quotes and comments are closed, or end with the
    /// line.
    pub sql: String,
    /// How often each name appears that could be a table. Other names can be in
    /// here too. Names count as the database reads them.
    pub names: BTreeMap<String, usize>,
    /// Functions that can give something else each time, such as `rand()`.
    pub varies: Vec<String>,
    /// The names that stand where a table can be, and those that `WITH` makes.
    /// Only for ClickHouse, which can mix them up between steps.
    pub tables: BTreeSet<String>,
    pub made: BTreeSet<String>,
}

/// How to reach one database. Belongs to the user and never to a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub brand: Brand,
    /// Such as `https://db.example.com:8443` or `db.example.com:5432`.
    pub address: String,
    pub database: String,
    pub user: String,
    pub password: Password,
    pub limits: Limits,
}

impl Login {
    /// The server without `https://`, for people.
    pub fn server(&self) -> &str {
        let address = &self.address[..];
        address.split_once("://").map_or(address, |(_, rest)| rest)
    }

    /// Different for every server, database and user. The password does not
    /// matter: a new one leads to the same data.
    pub fn identity(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        for text in [self.brand.word(), &self.address, &self.database, &self.user] {
            // The length keeps "ab" + "c" apart from "a" + "bc".
            hasher.update(&(text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
        }
        hasher.finalize().to_string()
    }
}

/// Never appears in anything that is printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// Only for the database itself and for the user's own file.
    pub(crate) fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(hidden)")
    }
}

/// One step stops when it goes over any of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub time: Duration,
    /// Bytes that the database reads. PostgreSQL cannot limit this.
    pub read: u64,
    /// Bytes that come back.
    pub result: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(600),
            read: 100_000_000_000,
            result: 10_000_000_000,
        }
    }
}

/// An open way to one database. Everything it sends can only read, and is under
/// the limits of the login.
pub trait Database: Sync {
    /// Signs in and looks around.
    fn about(&self, stop: &AtomicBool) -> Result<About, Failure>;

    /// How much a query would read, without running it. `None` if the database
    /// does not say, which does not mean little.
    fn estimate(&self, sql: &str, stop: &AtomicBool) -> Result<Option<Amount>, Failure>;

    /// Runs a query and leaves the answer in a new file in `folder`. Setting
    /// `stop` to true ends it soon, also in the database. `moved` hears how much
    /// was read so far, if the database says so.
    ///
    /// The `offset` of a failure is a place in `sql`.
    fn run(
        &self,
        sql: &str,
        folder: &Path,
        moved: &mut dyn FnMut(&Moved),
        stop: &AtomicBool,
    ) -> Result<Answer, Failure>;
}

/// Opens the database of a login. This does not connect yet.
pub fn open(login: &Login) -> Result<Box<dyn Database>, Failure> {
    match login.brand {
        Brand::ClickHouse => clickhouse::open(login),
        Brand::Postgres => postgres::open(login),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    /// Such as `26.8`.
    pub version: String,
    /// Whether this user can change data there. `None` if nobody knows.
    pub may_write: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Amount {
    pub rows: f64,
    /// Without compression, as far as that is known.
    pub bytes: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Moved {
    pub rows: f64,
    pub bytes: f64,
    /// How many rows there are to read, as far as the database knows.
    pub all_rows: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub file: PathBuf,
    pub form: Form,
    /// What the database really read, if it says so.
    pub read: Option<Amount>,
}

/// How the answer is written down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    Parquet,
    /// CSV with quotes around every value that is there, and nothing at all for
    /// a missing one. The columns have these names and DuckDB types.
    Csv(Vec<(String, String)>),
}

/// Such as `100 GB`.
pub(crate) fn size(bytes: f64) -> String {
    let (mut number, mut name) = (bytes, "B");
    for larger in ["kB", "MB", "GB", "TB", "PB"] {
        if number < 999.5 {
            break;
        }
        number /= 1000.0;
        name = larger;
    }
    match number < 9.95 && number.fract() > 0.05 {
        true => format!("{number:.1} {name}"),
        false => format!("{number:.0} {name}"),
    }
}
