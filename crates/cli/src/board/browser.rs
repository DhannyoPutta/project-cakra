//! Opens the browser of the user.
//!
//! Everybody on a computer can read the words that a program was started with, and a step
//! in its sandbox can too. So the browser does not get the address with the key that way,
//! but the path of a small file that leads there, which only the user can read.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use cakrawala_engine::starting;

use super::door::secret;
use crate::ask;

/// One that is still there after this time was never opened.
const OLD: Duration = Duration::from_secs(10 * 60);

/// A browser that has to start first can take that long on a busy computer.
const SOON: Duration = Duration::from_secs(30);

/// The file that the browser was sent to and when, until it was there.
static OPENED: Mutex<Option<(PathBuf, Instant)>> = Mutex::new(None);

/// Whether something was started that opens the address, now or a moment ago.
pub fn open(address: &str) -> bool {
    let Some(folder) = folder() else {
        return false;
    };
    let file = {
        // Until it is noted, or the end of the board could miss it.
        let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((file, since)) = opened.take() {
            if since.elapsed() < SOON && file.exists() {
                *opened = Some((file, since));
                return true;
            }
            // Nobody opened it. The board has only one key.
            let _ = fs::remove_file(file);
        }
        let Ok(file) = write(&folder, address) else {
            return false;
        };
        opened.insert((file, Instant::now())).0.clone()
    };
    let is_started = start(&file);
    if !is_started {
        forget();
    }
    is_started
}

/// The key is in the file, so it goes away when the page is there, or when the board ends.
pub fn forget() {
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((file, _)) = opened.take() {
        let _ = fs::remove_file(file);
    }
}

fn folder() -> Option<PathBuf> {
    if cfg!(target_os = "linux")
        && !is_wsl()
        && let Some(folder) = said_by("xdg-settings", &["get", "default-web-browser"])
            .and_then(|browser| of_a_snap(&browser, &std::env::home_dir()?))
    {
        return Some(folder);
    }
    Some(ask::home().ok()?.join("open"))
}

/// A browser that is a snap, as on Ubuntu, sees no hidden folder of the user. It has one of
/// its own. `browser` is such as `firefox_firefox.desktop`.
fn of_a_snap(browser: &str, home: &Path) -> Option<PathBuf> {
    let (snap, _) = browser.split_once('_')?;
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-';
    let folder = home.join("snap").join(snap).join("common");
    (!snap.is_empty() && snap.chars().all(is_name) && folder.is_dir()).then_some(folder)
}

fn write(folder: &Path, address: &str) -> io::Result<PathBuf> {
    const START: &str = "cakrawala-";
    let mut all = fs::DirBuilder::new();
    let mut new = fs::OpenOptions::new();
    new.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        all.mode(0o700);
        new.mode(0o600);
    }
    all.recursive(true).create(folder)?;
    for file in fs::read_dir(folder)?.flatten() {
        let is_ours = file.file_name().to_string_lossy().starts_with(START);
        let changed = file.metadata().and_then(|found| found.modified());
        let age = changed.ok().and_then(|changed| changed.elapsed().ok());
        if is_ours && age.is_some_and(|age| age > OLD) {
            let _ = fs::remove_file(file.path());
        }
    }
    let name = secret().map_err(io::Error::other)?;
    let file = folder.join(format!("{START}{}.html", &name[..16]));
    let page = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Cakrawala</title>\n\
         <meta http-equiv=\"refresh\" content=\"0;url={address}\">\n\
         <a href=\"{address}\">Open the board</a>\n"
    );
    new.open(&file)?.write_all(page.as_bytes())?;
    Ok(file)
}

fn start(file: &Path) -> bool {
    // Windows opens a file without a shell this way, also from WSL, where the browser of the
    // user is usually the one of Windows.
    const ON_WINDOWS: (&str, &[&str]) = ("rundll32.exe", &["url.dll,FileProtocolHandler"]);
    let own = file.to_owned();
    let mut ways: Vec<((&str, &[&str]), PathBuf)> = Vec::new();
    if cfg!(windows) {
        ways.push((ON_WINDOWS, own));
    } else if cfg!(target_os = "macos") {
        ways.push((("open", &[]), own));
    } else {
        let there = file.to_str().filter(|_| is_wsl());
        let there = there.and_then(|file| said_by("wslpath", &["-w", file]));
        ways.extend(there.map(|there| (ON_WINDOWS, there.into())));
        ways.push((("xdg-open", &[]), own));
    }
    ways.into_iter().any(|((program, words), file)| {
        let mut command = Command::new(program);
        command.args(words).arg(file);
        command.stdin(Stdio::null());
        command.stdout(Stdio::null()).stderr(Stdio::null());
        let Ok(mut child) = starting::one(|| command.spawn()) else {
            return false;
        };
        // It ends soon, and nobody else would notice that.
        std::thread::spawn(move || child.wait());
        true
    })
}

/// The one line that a small program prints.
fn said_by(program: &str, words: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    let ended = starting::output(command.args(words)).ok()?;
    let said = String::from_utf8(ended.stdout).ok()?;
    let said = said.trim();
    (ended.status.success() && !said.is_empty()).then(|| said.to_owned())
}

fn is_wsl() -> bool {
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease");
    kernel.is_ok_and(|kernel| kernel.to_lowercase().contains("microsoft"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_that_is_a_snap_gets_the_file_where_it_can_read_it() {
        let home = tempfile::tempdir().expect("folder");
        let own = home.path().join("snap/firefox/common");
        fs::create_dir_all(&own).expect("create");
        let of = |browser| of_a_snap(browser, home.path());
        assert_eq!(of("firefox_firefox.desktop"), Some(own));
        for other in [
            "firefox.desktop",
            "chromium_chromium.desktop",
            "../firefox_x",
            "_x",
            "",
        ] {
            assert_eq!(of(other), None, "{other}");
        }
    }

    #[test]
    fn a_file_that_nobody_opened_goes_away_with_the_next_one() {
        let folder = tempfile::tempdir().expect("folder");
        let first = write(folder.path(), "http://127.0.0.1:1/#key=a").expect("write");
        let other = folder.path().join("other.html");
        fs::write(&other, "").expect("write");
        let second = write(folder.path(), "http://127.0.0.1:1/#key=b").expect("write");
        assert!(first.exists() && second.exists());
        let old = std::time::SystemTime::now() - OLD * 2;
        for file in [&first, &other] {
            let file = fs::File::options().write(true).open(file).expect("open");
            file.set_modified(old).expect("change");
        }
        write(folder.path(), "http://127.0.0.1:1/#key=c").expect("write");
        assert!(!first.exists() && second.exists() && other.exists());
    }
}
