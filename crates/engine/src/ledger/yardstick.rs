//! Measures how fast one core of this computer goes through data, so that the
//! time a program worked can be written as bytes, like the work of a query.

use std::fs::File;
use std::io::{self, Read, Write};
use std::ops::RangeInclusive;
use std::path::Path;
use std::time::{Duration, Instant};

use tempfile::NamedTempFile;

/// The name of the file with the result.
const FILE: &str = "speed";

/// Raise this when the work below changes. Every computer then measures again.
const VERSION: &str = "1";

/// With fewer, opening the file would count too much. With more, one time takes
/// so long that a busy computer always interrupts it.
const ROWS: u64 = 100_000;

/// Columns like those of taxi trips: two times, a distance, a zone, a kind of
/// payment, a number of people, a fee that is always the same and a flag.
/// Going through all of them takes about as long for each byte as with a real
/// file of trips. Where the 0.57 s for 1 GB in `duck/cost.rs` were measured, it
/// gives nearly the same.
const TRIPS: &str = "
    SELECT TIMESTAMP '2024-01-01' + to_seconds((i * 6 + hash(i) % 900)::BIGINT) AS a,
        TIMESTAMP '2024-01-01' + to_seconds((i * 6 + hash(i) % 3600)::BIGINT) AS b,
        (hash(i + 1) % 4000)::DOUBLE / 100 AS c,
        (hash(i + 2) % 265)::INTEGER AS d,
        (hash(i + 3) % 7)::BIGINT AS e,
        (hash(i + 4) % 5)::DOUBLE AS f,
        2.5::DOUBLE AS g,
        CASE WHEN hash(i + 5) % 100 = 0 THEN 'Y' ELSE 'N' END AS h";
const BYTES_PER_ROW: u64 = 8 + 8 + 8 + 4 + 8 + 8 + 8 + 1;

/// How long to repeat it, and how often at least. The fastest time counts,
/// because everything else that runs can only make it slower.
const REPEAT: Duration = Duration::from_millis(250);
const LEAST: usize = 5;

/// Anything else is a mistake, such as a file that was changed.
const SENSIBLE: RangeInclusive<Duration> = Duration::from_millis(10)..=Duration::from_secs(100);

/// How long one core needs for 1 GB. Measured the first time and then kept in
/// `home`, because a measurement on a busy computer would change every grade.
pub(super) fn per_gb(home: &Path) -> io::Result<Duration> {
    let path = home.join(FILE);
    if let Some(known) = read(&path)? {
        return Ok(known);
    }
    let found = measure(home)?;
    if !SENSIBLE.contains(&found) {
        let message = format!("measuring the speed of this computer gave {found:?} for 1 GB");
        return Err(io::Error::other(message));
    }
    let mut file = NamedTempFile::new_in(home)?;
    writeln!(file, "{VERSION} {}", found.as_nanos())?;
    file.persist(&path)?;
    Ok(found)
}

/// `None` if it was not measured yet, or not in this way.
fn read(path: &Path) -> io::Result<Option<Duration>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut text = Vec::new();
    file.take(100).read_to_end(&mut text)?;
    let known = str::from_utf8(&text).ok().and_then(|text| {
        let (version, nanos) = text.trim_end().split_once(' ')?;
        let known = Duration::from_nanos(nanos.parse().ok()?);
        (version == VERSION && SENSIBLE.contains(&known)).then_some(known)
    });
    Ok(known)
}

/// Goes through a small file of our own again and again.
fn measure(home: &Path) -> io::Result<Duration> {
    let folder = tempfile::tempdir_in(home)?;
    let path = folder.path().join("trips.parquet");
    let path = path
        .to_str()
        .ok_or_else(|| io::Error::other(format!("{} is not a normal name", home.display())))?;
    let write = format!(
        "COPY ({TRIPS} FROM range({ROWS}) AS rows(i)) TO {} (FORMAT parquet)",
        quote(path)
    );
    // Otherwise the name could be a pattern.
    let path = path.replace('[', "[[]").replace('*', "[*]");
    let read = format!(
        "SELECT max(COLUMNS(*)) FROM read_parquet({}, hive_partitioning = false)",
        quote(&path.replace('?', "[?]"))
    );
    fastest(&write, &read).map_err(io::Error::other)
}

fn fastest(write: &str, read: &str) -> duckdb::Result<Duration> {
    let duckdb = duckdb::Connection::open_in_memory()?;
    // One core, no add-ons and no files in the current folder. And the file has
    // statistics that would answer the question without reading it.
    duckdb.execute_batch(
        "SET threads = 1;
         SET temp_directory = '';
         SET autoinstall_known_extensions = false;
         SET autoload_known_extensions = false;
         SET disabled_optimizers = 'statistics_propagation';",
    )?;
    duckdb.execute_batch(write)?;
    let mut fastest = Duration::MAX;
    let mut times = 0;
    let start = Instant::now();
    while times < LEAST || start.elapsed() < REPEAT {
        let one = Instant::now();
        duckdb.execute_batch(read)?;
        fastest = fastest.min(one.elapsed());
        times += 1;
    }
    let bytes = (ROWS * BYTES_PER_ROW) as f64;
    Ok(fastest.mul_f64(1e9 / bytes))
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn it_is_measured_once() {
        let home = tempfile::tempdir().expect("folder");
        let first = per_gb(home.path()).expect("measure");
        // 0.57 s where the score was made. This is not about how fast it is.
        let sensible = Duration::from_millis(50)..Duration::from_secs(20);
        assert!(sensible.contains(&first), "{first:?}");

        let start = Instant::now();
        assert_eq!(per_gb(home.path()).expect("read"), first);
        assert!(start.elapsed() < Duration::from_millis(100));
        // The data to measure with is gone.
        assert_eq!(fs::read_dir(home.path()).expect("list").count(), 1);
    }

    #[test]
    fn what_makes_no_sense_is_measured_again() {
        let long = "1 ".repeat(1_000_000);
        for content in [
            "",
            "1",
            "1 0",
            "1 -5",
            "1 99999999999999999999999",
            "1 999999999999999999",
            "2 570000000",
            "1 570000000 1",
            &long,
        ] {
            let home = tempfile::tempdir().expect("folder");
            fs::write(home.path().join(FILE), content).expect("write");
            let found = per_gb(home.path()).expect("measure");
            assert_ne!(found, Duration::from_millis(570));
            assert_eq!(per_gb(home.path()).expect("read"), found);
        }
        let home = tempfile::tempdir().expect("folder");
        fs::write(home.path().join(FILE), "1 570000000\n").expect("write");
        let found = per_gb(home.path()).expect("read");
        assert_eq!(found, Duration::from_millis(570));
    }

    /// DuckDB reads some names of files as a pattern, and some as a column.
    #[test]
    fn the_folder_can_have_any_name() {
        let folder = tempfile::tempdir().expect("folder");
        let home = folder.path().join("year=1 it's [mine]");
        fs::create_dir(&home).expect("create");
        per_gb(&home).expect("measure");
    }
}
