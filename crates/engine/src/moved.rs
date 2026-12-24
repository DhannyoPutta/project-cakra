//! Puts files and folders in their final place, also when somebody looks at them at that
//! moment. On Windows that can fail: another program can have a file open, such as a virus
//! scanner that looks at everything new. On the other systems it cannot.

use std::fs;
use std::io;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempPath;

/// How long to wait for the other program. Then it is no scanner, but for example a
/// spreadsheet that has the file for itself.
const PATIENCE: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(10);

/// `fs::rename`, with some patience. A folder cannot go while any file in it is open, and
/// a file can only be replaced if whoever has it open allows that. Our own readers do.
pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let start = Instant::now();
    loop {
        match fs::rename(from, to) {
            Err(error) if is_in_use(&error) && start.elapsed() < PATIENCE => thread::sleep(PAUSE),
            done => return done,
        }
    }
}

/// Puts a finished file in the place of an older one. Whoever has that one open goes on
/// with it. `TempPath::persist` does not do this on Windows: it fails if anybody only reads
/// the older one, or replaces it at the same moment.
pub fn put(file: TempPath, to: &Path) -> io::Result<()> {
    put_with(file, to, rename)
}

/// The same without patience, for a file that the user can edit. Whoever has that for
/// itself can be saving it, and what it saves must not be lost.
pub(crate) fn put_at_once(file: TempPath, to: &Path) -> io::Result<()> {
    put_with(file, to, |from, to| fs::rename(from, to))
}

fn put_with(
    file: TempPath,
    to: &Path,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let from = file.keep().map_err(|error| error.error)?;
    rename(&from, to).inspect_err(|_| {
        let _ = fs::remove_file(&from);
    })
}

/// Whether another program is the reason. Windows says "access denied" for that too.
fn is_in_use(error: &io::Error) -> bool {
    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;
    let code = error.raw_os_error();
    cfg!(windows) && matches!(code, Some(ACCESS_DENIED | SHARING_VIOLATION))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stays_behind_if_it_does_not_work() {
        let folder = tempfile::tempdir().expect("folder");
        let new = tempfile::NamedTempFile::new_in(folder.path()).expect("file");
        let nowhere = folder.path().join("none/a");
        put(new.into_temp_path(), &nowhere).expect_err("no folder");
        assert_eq!(fs::read_dir(folder.path()).expect("list").count(), 0);
    }

    /// Some programs let nobody replace what they read.
    #[cfg(windows)]
    #[test]
    fn it_waits_for_a_program_that_has_the_file_for_itself() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = tempfile::tempdir().expect("folder");
        let to = folder.path().join("a");
        fs::write(&to, "old").expect("write");
        let open = fs::File::options().read(true).share_mode(0).open(&to);
        let open = open.expect("open");
        let new = || {
            let new = tempfile::NamedTempFile::new_in(folder.path()).expect("file");
            fs::write(new.path(), "new").expect("write");
            new.into_temp_path()
        };
        let start = Instant::now();
        put(new(), &to).expect_err("it is open all the time");
        assert!(start.elapsed() < PATIENCE * 3, "{:?}", start.elapsed());
        thread::scope(|scope| {
            scope.spawn(move || {
                thread::sleep(Duration::from_millis(300));
                drop(open);
            });
            put(new(), &to).expect("after a while");
        });
        assert_eq!(fs::read_to_string(&to).expect("read"), "new");
    }
}
