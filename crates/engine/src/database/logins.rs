//! The user's own list of databases.

use std::io;
use std::path::{Path, PathBuf};

use super::Login;

/// The file `connections.toml` in the user's own folder.
pub struct Logins {
    file: PathBuf,
}

/// Why there is no login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// Nobody set it up on this computer.
    NotSetUp,
    /// This environment variable has the password, and it is not there.
    NoVariable(String),
    /// The file cannot be read, or has a mistake.
    Broken(String),
}

impl Logins {
    /// `home` is a folder that belongs to the user.
    pub fn new(home: &Path) -> Self {
        Self {
            file: home.join("connections.toml"),
        }
    }

    pub fn get(&self, _name: &str) -> Result<Login, Missing> {
        let _ = &self.file;
        Err(Missing::NotSetUp)
    }

    /// Adds or replaces one, and leaves the others as they are.
    pub fn set(&self, _name: &str, _login: &Login) -> io::Result<()> {
        Err(io::Error::other("not built yet"))
    }
}
