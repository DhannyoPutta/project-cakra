//! Measures how fast one core of this computer goes through data, so that the
//! time a program worked can be written as bytes, like the work of a query.

use std::fs::File;
use std::io::{self, Read, Write};
use std::ops::RangeInclusive;
use std::path::Path;
use std::time::{Duration, Instant};

use tempfile::NamedTempFile;

use crate::moved;

/// The name of the file with the result.
const FILE: &str = "speed";

/// Raise this when the work below changes. Every computer then measures again.
const VERSION: &str = "2";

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

/// How long to repeat it, in processor time, because that is also how the work of
/// a program is measured. By the clock, a busy computer looked up to nine times
/// slower than it is, and that number would stay.
const REPEAT: Duration = Duration::from_millis(250);

/// By the clock, for a computer on which hardly any time is left.
const PATIENCE: Duration = Duration::from_secs(3);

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
    moved::put(file.into_temp_path(), &path)?;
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
    average(&write, &read).map_err(io::Error::other)
}

fn average(write: &str, read: &str) -> duckdb::Result<Duration> {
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
    // The first time also makes room in memory.
    duckdb.execute_batch(read)?;
    let clock = Instant::now();
    let now = || worked().unwrap_or_else(|| clock.elapsed());
    let start = now();
    let mut times = 0;
    loop {
        duckdb.execute_batch(read)?;
        times += 1;
        let all = now().saturating_sub(start);
        if all >= REPEAT || clock.elapsed() >= PATIENCE {
            let bytes = (times * ROWS * BYTES_PER_ROW) as f64;
            return Ok(all.mul_f64(1e9 / bytes));
        }
    }
}

/// The processor time of this thread. With one core, DuckDB works on it too.
#[cfg(unix)]
fn worked() -> Option<Duration> {
    use nix::time::{ClockId, clock_gettime};
    Some(clock_gettime(ClockId::CLOCK_THREAD_CPUTIME_ID).ok()?.into())
}

/// The same. Windows counts in steps of 16 ms.
#[cfg(windows)]
#[expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]
fn worked() -> Option<Duration> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let mut times = [FILETIME::default(); 4];
    let [made, ended, system, user] = &mut times;
    // SAFETY: Windows fills in all four, and they live longer than the call.
    let went_well = unsafe { GetThreadTimes(GetCurrentThread(), made, ended, system, user) };
    let time = |time: &FILETIME| {
        // In units of 100 ns.
        let units = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        Duration::from_nanos(units.saturating_mul(100))
    };
    (went_well != 0).then(|| time(&times[2]) + time(&times[3]))
}

#[cfg(not(any(unix, windows)))]
fn worked() -> Option<Duration> {
    None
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

    /// Otherwise everything else that runs would make this computer look slow.
    #[test]
    fn time_without_work_does_not_count() {
        let start = worked().expect("time");
        std::thread::sleep(Duration::from_millis(200));
        let waited = worked().expect("time") - start;
        assert!(waited < Duration::from_millis(100), "{waited:?}");
        let clock = Instant::now();
        while worked().expect("time") - start < Duration::from_millis(100) {
            assert!(clock.elapsed() < Duration::from_secs(60), "never counts");
        }
    }

    #[test]
    fn what_makes_no_sense_is_measured_again() {
        let long = "1 ".repeat(1_000_000);
        for content in [
            "",
            "1",
            "2 0",
            "2 -5",
            "2 99999999999999999999999",
            "2 999999999999999999",
            "1 570000000",
            "2 570000000 1",
            &long,
        ] {
            let home = tempfile::tempdir().expect("folder");
            fs::write(home.path().join(FILE), content).expect("write");
            let found = per_gb(home.path()).expect("measure");
            assert_ne!(found, Duration::from_millis(570));
            assert_eq!(per_gb(home.path()).expect("read"), found);
        }
        let home = tempfile::tempdir().expect("folder");
        fs::write(home.path().join(FILE), "2 570000000\n").expect("write");
        let found = per_gb(home.path()).expect("read");
        assert_eq!(found, Duration::from_millis(570));
    }

    #[test]
    fn a_new_measurement_is_kept_while_somebody_reads_the_old_one() {
        let home = tempfile::tempdir().expect("folder");
        let path = home.path().join(FILE);
        fs::write(&path, "1 570000000").expect("write");
        let _open = File::open(&path).expect("open");
        let found = per_gb(home.path()).expect("measure");
        assert_eq!(per_gb(home.path()).expect("read"), found);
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
