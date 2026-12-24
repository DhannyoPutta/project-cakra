//! Tells measurements of this computer apart from all others, with a random code
//! that only the user's own folder has.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tempfile::NamedTempFile;

use super::yardstick;
use crate::moved;

/// The name of the file with the code.
const CODE: &str = "computer";

/// These keep the name and the seal apart, so neither says anything about the
/// other. Older measurements stop to count if they change.
const NAME: &str = "cakrawala 2026-12-24 name of a computer in ledgers";
const SEAL: &str = "cakrawala 2026-12-24 seal of measurements in ledgers";

type Code = [u8; 32];

/// This computer, for the user who runs Cakrawala. The code itself never leaves
/// the user's folder. A ledger gets only what can be worked out from it, so
/// nobody who once saw a ledger can make measurements that count here.
#[derive(Clone)]
pub struct Computer {
    home: PathBuf,
    name: String,
    key: [u8; 32],
}

impl Computer {
    /// `home` is a folder that belongs to the user, as for the approvals. The
    /// first time, a new code is put there.
    pub fn this(home: &Path) -> io::Result<Self> {
        fs::create_dir_all(home)?;
        let path = home.join(CODE);
        let code = match read(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let draft = Draft::new(home)?;
                match draft.file.persist_noclobber(&path) {
                    Ok(_) => draft.code,
                    // Another Cakrawala was faster.
                    Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                        read(&path)?
                    }
                    Err(error) => return Err(error.error),
                }
            }
            // What was measured before no longer counts.
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                let draft = Draft::new(home)?;
                moved::put(draft.file.into_temp_path(), &path)?;
                draft.code
            }
            code => code?,
        };
        Ok(Self {
            home: home.to_owned(),
            name: blake3::Hash::from(blake3::derive_key(NAME, &code)).to_string(),
            key: blake3::derive_key(SEAL, &code),
        })
    }

    /// How long one core of this computer needs to go through 1 GB. Measured the
    /// first time, which takes about half a second, and the same ever after. Ask
    /// before anything heavy runs, because that would make it slower.
    pub fn per_gb(&self) -> io::Result<Duration> {
        yardstick::per_gb(&self.home)
    }

    /// What a ledger calls this computer.
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Something that only this computer can make out of this content.
    pub(super) fn seal(&self, content: &[u8]) -> String {
        blake3::keyed_hash(&self.key, content).to_string()
    }
}

fn read(path: &Path) -> io::Result<Code> {
    let mut text = Vec::new();
    let file = fs::File::open(path)?;
    file.take(100).read_to_end(&mut text)?;
    let damaged = |_| {
        let message = format!("{} is damaged", path.display());
        io::Error::new(io::ErrorKind::InvalidData, message)
    };
    let code = blake3::Hash::from_hex(text.trim_ascii()).map_err(damaged)?;
    Ok(code.into())
}

/// A new code in a file that only the user can read. It still needs its name, so
/// nobody ever sees half of it.
struct Draft {
    code: Code,
    file: NamedTempFile,
}

impl Draft {
    fn new(home: &Path) -> io::Result<Self> {
        let mut code = Code::default();
        let random = rustls::crypto::aws_lc_rs::default_provider().secure_random;
        random
            .fill(&mut code)
            .map_err(|_| io::Error::other("the system gave no random numbers"))?;
        let mut file = NamedTempFile::new_in(home)?;
        writeln!(file, "{}", blake3::Hash::from(code))?;
        file.as_file().sync_all()?;
        Ok(Self { code, file })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> tempfile::TempDir {
        tempfile::tempdir().expect("folder")
    }

    fn marks(home: &Path) -> (String, String) {
        let computer = Computer::this(home).expect("computer");
        (computer.name().to_owned(), computer.seal(b"content"))
    }

    #[test]
    fn it_stays_the_same_and_differs_from_every_other() {
        let (here, other) = (home(), home());
        // Also if the folder is not there yet.
        let here = here.path().join("a/b");
        let first = marks(&here);
        assert_eq!(marks(&here), first);
        let other = marks(other.path());
        assert!(other.0 != first.0 && other.1 != first.1);
    }

    #[test]
    fn the_code_is_only_in_the_folder_of_the_user() {
        let home = home();
        let (name, seal) = marks(home.path());
        let path = home.path().join(CODE);
        let code = fs::read_to_string(&path).expect("read");
        assert!(code.trim() != name && code.trim() != seal);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("file").permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn several_that_start_at_once_agree() {
        for _ in 0..20 {
            let home = home();
            let start = std::sync::Barrier::new(8);
            let found: Vec<_> = std::thread::scope(|scope| {
                let each = |_| {
                    scope.spawn(|| {
                        start.wait();
                        marks(home.path())
                    })
                };
                let all: Vec<_> = (0..8).map(each).collect();
                all.into_iter()
                    .map(|one| one.join().expect("no panic"))
                    .collect()
            });
            assert!(found.iter().all(|one| *one == found[0]), "{found:?}");
        }
    }

    #[test]
    fn a_damaged_code_is_replaced() {
        let long = "a".repeat(1_000_000);
        for content in ["", "abc", &"g".repeat(64), &"ä".repeat(32), &long] {
            let home = home();
            fs::write(home.path().join(CODE), content).expect("write");
            let first = marks(home.path());
            assert_eq!(marks(home.path()), first);
        }
    }

    #[test]
    fn a_damaged_code_is_replaced_while_somebody_reads_it() {
        let home = home();
        let path = home.path().join(CODE);
        fs::write(&path, "abc").expect("write");
        let _open = fs::File::open(&path).expect("open");
        let first = marks(home.path());
        assert_eq!(marks(home.path()), first);
    }
}
