//! Checks that the tools the engine depends on are present and usable.

use std::path::Path;
use std::process::Command;

use crate::{program, starting};

pub struct Check {
    pub name: &'static str,
    pub result: Result<String, String>,
}

pub fn run() -> Vec<Check> {
    vec![
        Check {
            name: "duckdb",
            result: duckdb_version(),
        },
        Check {
            name: "uv",
            result: command_version(&program::find_anywhere("uv").unwrap_or_else(|| "uv".into())),
        },
    ]
}

fn duckdb_version() -> Result<String, String> {
    let conn = duckdb::Connection::open_in_memory().map_err(|e| e.to_string())?;
    conn.query_row("SELECT version()", [], |row| row.get(0))
        .map_err(|e| e.to_string())
}

fn command_version(program: &Path) -> Result<String, String> {
    let name = program.display();
    let output = starting::output(Command::new(program).arg("--version"))
        .map_err(|e| format!("could not run `{name}`: {e}"))?;
    if !output.status.success() {
        return Err(format!("`{name} --version` exited with {}", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duckdb_is_the_pinned_major_version() {
        let version = duckdb_version().expect("DuckDB should open in memory");
        assert!(version.starts_with("v2."), "unexpected version {version}");
    }

    #[test]
    fn missing_program_is_reported_by_name() {
        let error =
            command_version(Path::new("cakrawala-no-such-program")).expect_err("should be missing");
        assert!(error.contains("cakrawala-no-such-program"));
    }
}
