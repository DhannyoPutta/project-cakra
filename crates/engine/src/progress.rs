//! How far a running step is. A program does not have to know that anyone looks:
//! what it prints and how far it has read its input can be seen from outside.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::hide::Secrets;
use crate::program;

/// How far one step is, as far as anyone can tell.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    /// Nothing if nobody knows, and also when everything counted is done.
    pub count: Option<Count>,
    /// Whether `count` is from what the program printed.
    pub is_said: bool,
    /// How many files a step has that runs once for each.
    pub files: Option<u64>,
    /// The size of the input, once the program went through all of it. It can
    /// still have work to do.
    pub read: Option<u64>,
    /// The last line the program printed. Without colour codes, but anything
    /// else can be in it.
    pub printed: Option<String>,
    /// Whether the Python packages of the step are not there yet.
    pub gets_packages: bool,
    /// Those that `uv` downloads now, the largest first, with how many bytes each has.
    pub downloads: Vec<(String, u64)>,
}

impl Progress {
    /// What can be seen from outside, without anything that the program said itself.
    pub fn forget_words(&mut self) {
        self.printed = None;
        if std::mem::take(&mut self.is_said) {
            self.count = None;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Count {
    pub done: f64,
    pub total: f64,
    pub of: Of,
    pub per_second: Option<f64>,
    pub left: Option<Duration>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    Things,
    Bytes,
    Percent,
}

/// The speed is what happened in this time.
const RECENT: Duration = Duration::from_secs(30);
/// But at least so many changes count, because some work comes in bursts.
const CHANGES: usize = 10;
/// Changes closer together than this are one.
const APART: Duration = Duration::from_millis(100);
/// Nothing is said about the speed before this.
const SETTLE: Duration = Duration::from_secs(1);

/// Something that is counted from 0 up to a total.
#[derive(Debug)]
pub(crate) struct Track {
    of: Of,
    total: f64,
    done: f64,
    /// Part of `done`, but it took no time.
    kept: f64,
    /// When how much was done, without what was `kept`.
    samples: VecDeque<(Instant, f64)>,
    /// Whether it went up since the start.
    moved: bool,
    /// Whether another one came before it. More can follow then, so nobody
    /// knows when the step ends.
    again: bool,
}

impl Track {
    pub fn new(now: Instant, of: Of, done: f64, total: f64) -> Self {
        Self {
            of,
            total,
            done,
            kept: 0.0,
            samples: VecDeque::from([(now, done)]),
            moved: false,
            again: false,
        }
    }

    pub fn set(&mut self, now: Instant, done: f64) {
        if done <= self.done {
            return;
        }
        self.done = done;
        self.moved = true;
        // What was there at the first look can have taken any time.
        if self.samples.len() == 1 && self.samples[0].0 == now {
            self.samples[0].1 = done - self.kept;
            return;
        }
        let is_apart = self
            .samples
            .back()
            .is_none_or(|(last, _)| now.duration_since(*last) >= APART);
        if is_apart {
            self.samples.push_back((now, done - self.kept));
        }
        while self.samples.len() > CHANGES && now.duration_since(self.samples[1].0) > RECENT {
            self.samples.pop_front();
        }
    }

    pub fn count(&self, now: Instant) -> Option<Count> {
        if self.done >= self.total {
            return None;
        }
        let since = self.samples.front().and_then(|(start, done)| {
            let took = now.duration_since(*start);
            (took >= SETTLE).then(|| (self.done - self.kept - done) / took.as_secs_f64())
        });
        let per_second = since.filter(|speed| *speed > 0.0);
        let left = per_second
            .filter(|_| !self.again)
            .and_then(|speed| Duration::try_from_secs_f64((self.total - self.done) / speed).ok());
        Some(Count {
            done: self.done,
            total: self.total,
            of: self.of,
            per_second,
            left,
        })
    }
}

/// Numbers that may be a count. Only those that behave like one are believed.
#[derive(Debug, Default)]
struct Guess {
    track: Option<Track>,
    /// Another count that takes over if it goes up while the first one stands
    /// still. A single `saved part 1/3` in between does not.
    other: Option<Track>,
    /// These went up and down, so they are something else, such as a score.
    wrong: Vec<(Of, f64)>,
}

impl Guess {
    /// Returns whether this is what is counted now.
    fn see(&mut self, now: Instant, of: Of, done: f64, total: f64) -> bool {
        if self.wrong.contains(&(of, total)) {
            return false;
        }
        let is_same = |track: &&mut Track| track.of == of && track.total == total;
        if let Some(track) = self.track.as_mut().filter(is_same) {
            self.other = None;
            match step(track, done) {
                Step::On => track.set(now, done),
                Step::Late => {}
                Step::Again => {
                    let mut new = Track::new(now, of, done, total);
                    new.again = track.moved || track.again;
                    *track = new;
                }
                Step::Wrong => {
                    self.wrong.push((of, total));
                    self.track = None;
                    return false;
                }
            }
            return true;
        }
        if let Some(track) = self.other.as_mut().filter(is_same)
            && matches!(step(track, done), Step::On)
        {
            track.set(now, done);
            if track.moved {
                self.track = self.other.take();
                return true;
            }
            return false;
        }
        // Nothing starts in the middle.
        if done > total / 2.0 {
            return false;
        }
        let mut new = Track::new(now, of, done, total);
        new.again = self
            .track
            .as_ref()
            .is_some_and(|old| old.moved || old.again);
        let is_first = self.track.is_none();
        match is_first {
            true => self.track = Some(new),
            false => self.other = Some(new),
        }
        is_first
    }

    fn count(&self, now: Instant) -> Option<Count> {
        let track = self.track.as_ref().filter(|track| track.moved)?;
        track.count(now)
    }

    fn is_done(&self) -> bool {
        let track = self.track.as_ref();
        track.is_some_and(|track| track.moved && track.done >= track.total)
    }
}

/// What the next number means for a count.
enum Step {
    On,
    /// Several workers do not always print in order.
    Late,
    /// A new round.
    Again,
    Wrong,
}

fn step(track: &Track, done: f64) -> Step {
    let small = track.total / 10.0;
    let was_all = track.done >= track.total;
    match done {
        _ if done >= track.done => Step::On,
        _ if was_all && done <= track.total / 2.0 => Step::Again,
        _ if track.done - done <= small => Step::Late,
        _ if done <= small || done <= 1.0 => Step::Again,
        _ => Step::Wrong,
    }
}

/// Where a step says how far it is while others look.
#[derive(Debug, Default)]
pub(crate) struct Watch(Mutex<Watched>);

#[derive(Debug, Default)]
struct Watched {
    files: Option<Track>,
    /// Of a database.
    seen: Progress,
    /// How many of its programs wait for their packages.
    getting: usize,
    /// What they download now.
    downloads: Vec<(String, u64)>,
}

impl Watch {
    fn lock(&self) -> MutexGuard<'_, Watched> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn now(&self) -> Progress {
        let watched = self.lock();
        let seen = match &watched.files {
            None => watched.seen.clone(),
            Some(files) => Progress {
                count: files.count(Instant::now()),
                files: Some(files.total as u64),
                ..Progress::default()
            },
        };
        Progress {
            gets_packages: watched.getting > 0,
            downloads: watched.downloads.clone(),
            ..seen
        }
    }

    /// Until what this gives is dropped, the step gets its packages.
    pub fn gets_packages(&self) -> Getting<'_> {
        self.lock().getting += 1;
        Getting(self)
    }

    /// A line that uv says, such as `Downloading polars (49.7MiB)` and later
    /// ` Downloaded polars`. It says so only about large ones.
    fn hear_of_download(&self, line: &str) {
        let is_name = |name: &str| {
            let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
            !name.is_empty() && name.len() <= 100 && name.chars().all(is_plain)
        };
        let downloads = &mut self.lock().downloads;
        if let Some(name) = line.strip_prefix("Downloaded ") {
            downloads.retain(|(other, _)| other != name);
        } else if let Some((name, size)) = line
            .strip_prefix("Downloading ")
            .and_then(|rest| rest.strip_suffix(')')?.split_once(" ("))
            && let Some(bytes) = binary_size(size)
            // The last line is looked at again and again.
            && is_name(name)
            && !downloads.iter().any(|(other, _)| other == name)
        {
            downloads.push((name.to_owned(), bytes));
            downloads.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
        }
    }

    /// From now on, files are counted.
    pub fn has_files(&self, total: usize) {
        self.lock().files = Some(Track::new(Instant::now(), Of::Things, 0.0, total as f64));
    }

    /// One more file has ended. `kept` means its result was there already.
    pub fn file_ended(&self, kept: bool) {
        if let Some(files) = &mut self.lock().files {
            if kept {
                files.kept += 1.0;
            }
            files.set(Instant::now(), files.done + 1.0);
        }
    }
}

/// As long as a step gets its packages.
pub(crate) struct Getting<'a>(&'a Watch);

impl Drop for Getting<'_> {
    fn drop(&mut self) {
        let mut watched = self.0.lock();
        watched.getting -= 1;
        if watched.getting == 0 {
            watched.downloads.clear();
        }
    }
}

/// `49.7MiB`, as uv writes it, in bytes.
fn binary_size(text: &str) -> Option<u64> {
    let start = text.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = text.split_at(start);
    let units = ["B", "KiB", "MiB", "GiB"];
    let times = units.iter().position(|other| *other == unit)?;
    let bytes = number.parse::<f64>().ok()? * 1024_f64.powi(times as i32);
    Some(bytes as u64)
}

/// How often to look at a program.
const PAUSE: Duration = Duration::from_millis(250);

/// Looks at one program from outside while it runs.
pub(crate) struct Eyes<'a> {
    watch: &'a Watch,
    is_uv: bool,
    last: Instant,
    log: Log,
    printed: Guess,
    inputs: Inputs,
}

impl<'a> Eyes<'a> {
    /// `stdin` is the same open file that the program reads, with its path. `is_uv` says that
    /// it gets the packages for a step, and is not the step.
    pub fn new(
        watch: &'a Watch,
        is_uv: bool,
        log: &Path,
        inputs: &[PathBuf],
        stdin: Option<(&Path, File)>,
    ) -> Self {
        Self {
            watch,
            is_uv,
            last: Instant::now(),
            log: Log::new(log),
            printed: Guess::default(),
            inputs: Inputs::new(inputs, stdin),
        }
    }

    /// To be called often. Without it, everything else still works, so nothing
    /// here is an error.
    pub fn look(&mut self, program: u32) {
        let now = Instant::now();
        if now.duration_since(self.last) < PAUSE {
            return;
        }
        self.last = now;
        if self.is_uv {
            let _ = self.log.look(&mut |line| {
                self.watch.hear_of_download(line);
                false
            });
            return;
        }
        let printed = &mut self.printed;
        let _ = self.log.look(&mut |line| match count_in(line) {
            Some((done, total, of)) => printed.see(now, of, done, total),
            None => false,
        });
        self.inputs.look(now, program);
        let is_recent = self.log.since <= STALE;
        let printed = self.printed.count(now).filter(|_| is_recent);
        let seen = Progress {
            is_said: printed.is_some(),
            count: printed.or_else(|| self.inputs.count(now)),
            files: None,
            read: self.inputs.read(),
            printed: self.log.last.clone(),
            gets_packages: false,
            downloads: Vec::new(),
        };
        self.watch.lock().seen = seen;
    }
}

/// The most to read of what was printed since the last time.
const MOST: u64 = 64 * 1024;
/// After so many other lines, a count is no longer about now.
const STALE: usize = 20;
/// The most characters of a line to keep.
const LONGEST: usize = 500;

/// What a program prints, line by line. A progress bar that draws itself again
/// begins with the mark for the start of a line, so each state is a line too.
struct Log {
    path: PathBuf,
    file: Option<File>,
    /// Up to where it was read.
    at: u64,
    /// The end, which is not a whole line yet.
    rest: Vec<u8>,
    /// The last line that says anything.
    last: Option<String>,
    /// How many lines came after the last count.
    since: usize,
    /// What the last line must not show.
    secrets: Secrets,
}

impl Log {
    fn new(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            file: None,
            at: 0,
            rest: Vec::new(),
            last: None,
            since: 0,
            secrets: program::secrets(),
        }
    }

    /// Gives every new line to `is_count`.
    fn look(&mut self, is_count: &mut dyn FnMut(&str) -> bool) -> io::Result<()> {
        let mut file = match self.file.take() {
            Some(file) => file,
            None => File::open(&self.path)?,
        };
        let length = file.metadata()?.len();
        if length == self.at {
            self.file = Some(file);
            // Nothing was added to the end for a while, so it is not cut off
            // in the middle of a number.
            let rest = String::from_utf8_lossy(&self.rest).into_owned();
            self.line(&rest, false, is_count);
            return Ok(());
        }
        let start = length.saturating_sub(MOST).max(self.at);
        let mut cut = start > self.at;
        if cut {
            self.rest.clear();
        }
        file.seek(SeekFrom::Start(start))?;
        let mut new = Vec::new();
        let read = (&mut file).take(MOST).read_to_end(&mut new)?;
        self.at = start + read as u64;
        self.file = Some(file);
        self.rest.extend(new);
        let bytes = std::mem::take(&mut self.rest);
        let mut lines = bytes.split(|byte| matches!(byte, b'\n' | b'\r'));
        let rest = lines.next_back().unwrap_or_default();
        for line in lines {
            // The start of this one is missing.
            if !std::mem::take(&mut cut) {
                self.line(&String::from_utf8_lossy(line), true, is_count);
            }
        }
        let start = rest.len().saturating_sub(MOST as usize);
        self.rest = rest[start..].to_vec();
        Ok(())
    }

    fn line(&mut self, line: &str, is_whole: bool, is_count: &mut dyn FnMut(&str) -> bool) {
        let mut line = without_colours(line);
        if !self.secrets.is_empty() {
            line = self.secrets.hide(&line);
        }
        let line: String = line.trim().chars().take(LONGEST).collect();
        if line.is_empty() {
            return;
        }
        if is_count(&line) {
            self.since = 0;
        } else if is_whole {
            self.since += 1;
        }
        self.last = Some(line);
    }
}

/// Leaves out codes such as `ESC[31m`, also those that move the cursor.
fn without_colours(text: &str) -> String {
    let mut shown = String::new();
    let mut parts = text.split("\u{1b}[");
    shown.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let end = part.find(|c: char| ('@'..='~').contains(&c));
        shown.push_str(end.map_or("", |end| &part[end + 1..]));
    }
    shown
}

/// Finds how far a program is in what it printed: `60/200`, `60 / 200` or
/// `30%`. With both, such as in the bars of tqdm, the numbers say more.
fn count_in(line: &str) -> Option<(f64, f64, Of)> {
    let mut counts = Vec::new();
    let mut percent = None;
    let mut before = ' ';
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        // Not in names, dates, paths and versions.
        let is_start =
            c.is_ascii_digit() && !before.is_alphanumeric() && !"/.,-_:".contains(before);
        if !is_start {
            before = c;
            at += c.len_utf8();
            continue;
        }
        let (done, length) = number(&line[at..]);
        at += length;
        before = '0';
        let Some(done) = done else {
            continue;
        };
        let after = line[at..].trim_start_matches(' ');
        if after.starts_with('%') {
            if done <= 100.0 {
                percent = percent.or(Some(done));
            }
            continue;
        }
        let Some(total) = after.strip_prefix('/') else {
            continue;
        };
        let total = total.trim_start_matches(' ');
        let (Some(number), length) = number(total) else {
            continue;
        };
        let end = &total[length..];
        let goes_on = |c: char| c.is_alphanumeric() || "/-_:%".contains(c);
        if !end.starts_with(goes_on) && done <= number && number >= 2.0 {
            counts.push((done, number, Of::Things));
        }
        at = line.len() - end.len();
    }
    let Some(percent) = percent else {
        return counts.first().copied();
    };
    // Others can be about something else, such as `epoch 3/10: 30% 60/200`.
    let fits = |(done, total, _): &(f64, f64, Of)| (done / total * 100.0 - percent).abs() <= 1.0;
    let fitting = counts.into_iter().find(fits);
    fitting.or(Some((percent, 100.0, Of::Percent)))
}

/// The number at the start, such as `1,250` or `0.5`, if it is one, and how long
/// the text is that looks like it.
fn number(text: &str) -> (Option<f64>, usize) {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',');
    let text = text[..end.unwrap_or(text.len())].trim_end_matches(['.', ',']);
    let number = text.replace(',', "").parse().ok();
    (number.filter(|number: &f64| number.is_finite()), text.len())
}

/// One local file that a program reads.
struct Input {
    /// Without links.
    path: PathBuf,
    bytes: u64,
    /// How far the program was the last time.
    at: u64,
    is_open: bool,
    /// Windows shows the position only for a file that we opened ourselves.
    #[cfg_attr(not(windows), allow(dead_code))]
    handle: Option<File>,
}

/// How far a program has read its input files.
struct Inputs {
    files: Vec<Input>,
    guess: Guess,
    is_reading: bool,
}

impl Inputs {
    fn new(paths: &[PathBuf], stdin: Option<(&Path, File)>) -> Self {
        let mut files: Vec<Input> = Vec::new();
        let stdin = stdin.into_iter().map(|(path, file)| (path, Some(file)));
        // Files that nobody can look at would only make the total wrong.
        let others = paths.iter().filter(|_| cfg!(target_os = "linux"));
        let others = others.map(|path| (path.as_path(), None));
        for (path, handle) in stdin.chain(others) {
            if let Ok(found) = std::fs::metadata(path)
                && found.is_file()
                && found.len() > 0
                && let Ok(path) = path.canonicalize()
                && !files.iter().any(|file| file.path == path)
            {
                files.push(Input {
                    path,
                    bytes: found.len(),
                    at: 0,
                    is_open: false,
                    handle,
                });
            }
        }
        Self {
            files,
            guess: Guess::default(),
            is_reading: false,
        }
    }

    fn look(&mut self, now: Instant, program: u32) {
        if self.files.is_empty() {
            return;
        }
        for (index, at) in self.positions(program).into_iter().enumerate() {
            let file = &mut self.files[index];
            match at {
                Some(at) => file.at = at.min(file.bytes),
                // It was closed just before we could see the end.
                None if file.is_open && file.at >= file.bytes / 10 * 9 => file.at = file.bytes,
                None => {}
            }
            file.is_open = at.is_some();
        }
        let is_in_the_middle = |file: &Input| file.is_open && file.at > 0 && file.at < file.bytes;
        self.is_reading = self.files.iter().any(is_in_the_middle);
        let done: u64 = self.files.iter().map(|file| file.at).sum();
        if done > 0 {
            let total = self.bytes() as f64;
            self.guess.see(now, Of::Bytes, done as f64, total);
        }
    }

    fn bytes(&self) -> u64 {
        self.files.iter().map(|file| file.bytes).sum()
    }

    fn count(&self, now: Instant) -> Option<Count> {
        self.guess.count(now).filter(|_| self.is_reading)
    }

    fn read(&self) -> Option<u64> {
        self.guess.is_done().then(|| self.bytes())
    }

    /// Where the program is in each file, or nothing if it is not open. Looks
    /// at everything that the program started too. Never touches the files
    /// themselves, because one on a broken network disk would keep us waiting.
    #[cfg(target_os = "linux")]
    fn positions(&self, program: u32) -> Vec<Option<u64>> {
        let mut found = vec![None; self.files.len()];
        for process in linux::family(program) {
            for (number, place) in linux::entries(&process.join("fd")) {
                let Ok(open) = std::fs::read_link(place) else {
                    continue;
                };
                let same = self.files.iter().position(|file| file.path == open);
                if let Some(index) = same
                    && let Some(at) = linux::position(&process.join("fdinfo").join(number))
                {
                    found[index] = found[index].max(Some(at));
                }
            }
        }
        found
    }

    #[cfg(windows)]
    fn positions(&self, _: u32) -> Vec<Option<u64>> {
        let handles = self.files.iter().map(|file| file.handle.as_ref());
        handles.map(|file| windows::position(file?)).collect()
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    fn positions(&self, _: u32) -> Vec<Option<u64>> {
        self.files.iter().map(|_| None).collect()
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    /// More processes than this would take too long to look at.
    const MOST: usize = 200;

    /// The process with this number and all that it started, as folders.
    pub fn family(program: u32) -> Vec<PathBuf> {
        let mut found = vec![program.to_string()];
        let mut next = 0;
        while next < found.len() && found.len() < MOST {
            let threads = entries(&folder(&found[next]).join("task"));
            for (_, thread) in threads {
                let children = std::fs::read_to_string(thread.join("children"));
                let children = children.unwrap_or_default();
                found.extend(children.split_whitespace().map(str::to_owned));
            }
            next += 1;
        }
        found.iter().map(|process| folder(process)).collect()
    }

    fn folder(process: &str) -> PathBuf {
        Path::new("/proc").join(process)
    }

    pub fn entries(folder: &Path) -> Vec<(OsString, PathBuf)> {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        entries
            .map(|entry| (entry.file_name(), entry.path()))
            .collect()
    }

    pub fn position(info: &Path) -> Option<u64> {
        let text = std::fs::read_to_string(info).ok()?;
        let line = text.lines().find_map(|line| line.strip_prefix("pos:"))?;
        line.trim().parse().ok()
    }
}

#[cfg(windows)]
mod windows {
    use std::fs::File;
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Wdk::Storage::FileSystem::{
        FILE_POSITION_INFORMATION, FilePositionInformation, NtQueryInformationFile,
    };
    use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

    /// Where the next read begins. `Seek` would find it too, but on Windows that
    /// also sets the position to what it just was. The program can have read on in
    /// between, and would then get a part of its input twice.
    #[expect(unsafe_code, reason = "Rust has no way to ask without setting it")]
    pub fn position(file: &File) -> Option<u64> {
        let mut status = IO_STATUS_BLOCK::default();
        let mut found = FILE_POSITION_INFORMATION::default();
        // SAFETY: the file stays open during the call, and Windows writes no more
        // than the size it is given into `found`.
        let result = unsafe {
            NtQueryInformationFile(
                file.as_raw_handle(),
                &raw mut status,
                (&raw mut found).cast(),
                size_of::<FILE_POSITION_INFORMATION>() as u32,
                FilePositionInformation,
            )
        };
        (result >= 0).then(|| found.CurrentByteOffset.try_into().ok())?
    }
}

/// How often to say how far reading is.
const TELL: Duration = Duration::from_millis(80);

/// Counts what is read of the data of the user before a run.
pub(crate) struct Reading<'a> {
    track: Track,
    told: Instant,
    tell: &'a mut dyn FnMut(&Count),
}

impl<'a> Reading<'a> {
    pub fn new(total: u64, tell: &'a mut dyn FnMut(&Count)) -> Self {
        let now = Instant::now();
        Self {
            track: Track::new(now, Of::Bytes, 0.0, total as f64),
            told: now,
            tell,
        }
    }

    pub fn add(&mut self, bytes: usize) {
        let now = Instant::now();
        self.track.set(now, self.track.done + bytes as f64);
        if now.duration_since(self.told) >= TELL {
            self.told = now;
            if let Some(count) = self.track.count(now) {
                (self.tell)(&count);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, seconds: f64) -> Instant {
        start + Duration::from_secs_f64(seconds)
    }

    #[test]
    fn downloads_come_and_go_with_what_uv_says() {
        let watch = Watch::default();
        let getting = watch.gets_packages();
        for line in [
            "Resolved 14 packages in 3ms",
            "Downloading numpy (15.0MiB)",
            "Downloading polars-runtime-32 (49.7MiB)",
            "Downloading polars-runtime-32 (49.7MiB)",
            "Downloading small (12.0KiB)",
            "Downloading <b>odd</b> (3.0MiB)",
            "Downloading odd (a lot)",
            "Downloaded numpy",
        ] {
            watch.hear_of_download(line);
        }
        let named = |name: &str, bytes| (name.to_owned(), bytes);
        let left = [
            named("polars-runtime-32", 52_114_227),
            named("small", 12_288),
        ];
        assert_eq!(watch.now().downloads, left);
        assert!(watch.now().gets_packages);
        drop(getting);
        assert_eq!(watch.now(), Progress::default());
    }

    #[test]
    fn counts_are_found_in_what_programs_print() {
        for (line, expected) in [
            ("60/200", Some((60.0, 200.0, Of::Things))),
            ("60 / 200", Some((60.0, 200.0, Of::Things))),
            ("step 60/200, loss 0.4", Some((60.0, 200.0, Of::Things))),
            ("[1,250/3,000] done", Some((1250.0, 3000.0, Of::Things))),
            ("1.5/6.0 MB", Some((1.5, 6.0, Of::Things))),
            ("30%", Some((30.0, 100.0, Of::Percent))),
            ("####      30.5 %", Some((30.5, 100.0, Of::Percent))),
            // tqdm, also with letters after the numbers.
            (
                "30%|███       | 60/200 [00:12<00:28,  4.99it/s]",
                Some((60.0, 200.0, Of::Things)),
            ),
            (
                "epoch 3/10:  30%|███  | 60/200 [00:12<00:28]",
                Some((60.0, 200.0, Of::Things)),
            ),
            (
                "30%|███       | 1.20M/4.00M [00:12<00:28, 1.2MB/s]",
                Some((30.0, 100.0, Of::Percent)),
            ),
            ("23/12/2026 started", None),
            ("2026/12/23 started", None),
            ("reading /data/60/200/a.csv", None),
            ("reading data/60/200", None),
            ("version v2/3", None),
            ("5/3 and 0/0 and 1/1", None),
            ("150% of it", None),
            ("at 12:30/40", None),
            ("/", None),
            ("7/", None),
            ("é 7/", None),
            ("", None),
        ] {
            assert_eq!(count_in(line), expected, "{line}");
        }
    }

    /// What is shown after these counts, one per second.
    fn guess(seen: &[(f64, f64)]) -> Option<(f64, f64)> {
        let start = Instant::now();
        let mut guess = Guess::default();
        let mut now = start;
        for (second, (done, total)) in seen.iter().enumerate() {
            now = at(start, second as f64);
            guess.see(now, Of::Things, *done, *total);
        }
        guess.count(now).map(|count| (count.done, count.total))
    }

    #[test]
    fn only_numbers_that_go_up_are_a_count() {
        for (seen, expected) in [
            (&[(1.0, 9.0), (2.0, 9.0)][..], Some((2.0, 9.0))),
            (&[(1.0, 9.0)], None),
            (&[(1.0, 9.0), (1.0, 9.0)], None),
            // A score that goes up and down.
            (&[(20.0, 100.0), (60.0, 100.0), (30.0, 100.0)], None),
            // That does not become better later.
            (
                &[(2.0, 100.0), (60.0, 100.0), (30.0, 100.0), (70.0, 100.0)],
                None,
            ),
            // It did not start there.
            (&[(91.0, 100.0), (93.0, 100.0)], None),
            // Two workers.
            (&[(5.0, 99.0), (7.0, 99.0), (6.0, 99.0)], Some((7.0, 99.0))),
            // A new round, and one with another length.
            (&[(1.0, 9.0), (9.0, 9.0), (1.0, 9.0)], None),
            (
                &[(1.0, 9.0), (9.0, 9.0), (1.0, 9.0), (2.0, 9.0)],
                Some((2.0, 9.0)),
            ),
            (
                &[(1.0, 9.0), (9.0, 9.0), (0.0, 5.0), (1.0, 5.0)],
                Some((1.0, 5.0)),
            ),
            // It prints rarely, so a new round does not begin near 0.
            (
                &[
                    (5.0, 20.0),
                    (10.0, 20.0),
                    (20.0, 20.0),
                    (5.0, 20.0),
                    (9.0, 20.0),
                ],
                Some((9.0, 20.0)),
            ),
            // Something else in between.
            (
                &[
                    (1.0, 200.0),
                    (120.0, 200.0),
                    (1.0, 3.0),
                    (121.0, 200.0),
                    (2.0, 3.0),
                ],
                Some((121.0, 200.0)),
            ),
            // The first loop ended early, and another one began.
            (
                &[(1.0, 200.0), (120.0, 200.0), (1.0, 50.0), (2.0, 50.0)],
                Some((2.0, 50.0)),
            ),
            // A score does not get in the way of a count.
            (
                &[
                    (20.0, 100.0),
                    (60.0, 100.0),
                    (30.0, 100.0),
                    (1.0, 9.0),
                    (2.0, 9.0),
                ],
                Some((2.0, 9.0)),
            ),
            // Everything counted is done, but maybe not the step.
            (&[(1.0, 9.0), (9.0, 9.0)], None),
        ] {
            assert_eq!(guess(seen), expected, "{seen:?}");
        }
    }

    #[test]
    fn the_speed_says_when_it_ends() {
        let start = Instant::now();
        let mut track = Track::new(start, Of::Things, 0.0, 100.0);
        track.set(at(start, 0.5), 10.0);
        let count = track.count(at(start, 0.5)).expect("a count");
        assert_eq!((count.per_second, count.left), (None, None));
        track.set(at(start, 5.0), 50.0);
        let count = track.count(at(start, 5.0)).expect("a count");
        assert_eq!(count.per_second, Some(10.0));
        assert_eq!(count.left, Some(Duration::from_secs(5)));
        // It stands still, so it gets slower.
        let count = track.count(at(start, 10.0)).expect("a count");
        assert_eq!(count.left, Some(Duration::from_secs(10)));
        track.set(at(start, 11.0), 100.0);
        assert_eq!(track.count(at(start, 11.0)), None);
    }

    #[test]
    fn what_was_printed_before_the_first_look_says_nothing_about_the_speed() {
        let start = Instant::now();
        let mut guess = Guess::default();
        for done in 1..=600 {
            guess.see(start, Of::Things, done as f64, 10_000.0);
        }
        let count = guess.count(at(start, 2.0)).expect("a count");
        assert_eq!((count.done, count.per_second), (600.0, None));
        guess.see(at(start, 60.0), Of::Things, 1200.0, 10_000.0);
        let count = guess.count(at(start, 60.0)).expect("a count");
        assert_eq!(count.per_second, Some(10.0));
    }

    #[test]
    fn other_numbers_do_not_keep_an_old_count_on_the_screen() {
        let now = Instant::now();
        let mut guess = Guess::default();
        assert!(guess.see(now, Of::Things, 1.0, 200.0));
        assert!(guess.see(now, Of::Things, 60.0, 200.0));
        assert!(!guess.see(now, Of::Percent, 91.0, 100.0));
        assert!(!guess.see(now, Of::Things, 1.0, 3.0));
    }

    #[test]
    fn long_lines_of_digits_and_dots_are_read_quickly() {
        let start = Instant::now();
        for line in ["0.12,0.53,", ".", "1.", "1 "] {
            assert_eq!(count_in(&line.repeat(100_000)), None);
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn only_the_recent_speed_counts() {
        let start = Instant::now();
        let mut track = Track::new(start, Of::Things, 0.0, 10_000.0);
        // Fast for a minute, then slow for a minute.
        for second in 1..=60 {
            track.set(at(start, second as f64), second as f64 * 100.0);
        }
        for second in 61..=120 {
            track.set(at(start, second as f64), 6000.0 + second as f64 - 60.0);
        }
        let count = track.count(at(start, 120.0)).expect("a count");
        assert_eq!(count.per_second, Some(1.0));
    }

    #[test]
    fn after_a_second_round_nobody_knows_when_the_step_ends() {
        let start = Instant::now();
        let mut guess = Guess::default();
        for (second, done) in [1.0, 5.0, 10.0, 1.0, 3.0, 5.0].into_iter().enumerate() {
            guess.see(at(start, second as f64), Of::Things, done, 10.0);
        }
        let count = guess.count(at(start, 5.0)).expect("a count");
        assert_eq!((count.per_second, count.left), (Some(2.0), None));
    }

    #[test]
    fn files_that_were_there_already_do_not_make_it_faster() {
        let watch = Watch::default();
        watch.has_files(10);
        for _ in 0..8 {
            watch.file_ended(true);
        }
        let progress = watch.now();
        assert_eq!(progress.files, Some(10));
        let count = progress.count.expect("a count");
        assert_eq!((count.done, count.per_second), (8.0, None));
        let later = Instant::now() + Duration::from_secs(5);
        let found = watch.lock().files.as_ref().and_then(|f| f.count(later));
        assert_eq!(found.expect("a count").per_second, None);
        watch.file_ended(false);
        let found = watch.lock().files.as_ref().and_then(|f| f.count(later));
        let speed = found.expect("a count").per_second.expect("a speed");
        assert!((0.15..0.25).contains(&speed), "{speed}");
    }

    struct Printing {
        folder: tempfile::TempDir,
        log: Log,
    }

    impl Printing {
        fn new() -> Self {
            let folder = tempfile::tempdir().expect("folder");
            let log = Log::new(&folder.path().join("log"));
            Self { folder, log }
        }

        /// The lines that are new after this was printed.
        fn print(&mut self, text: &str) -> Vec<String> {
            use std::io::Write;
            let path = self.folder.path().join("log");
            let mut file = File::options().create(true).append(true).open(path);
            let file = file.as_mut().expect("open");
            file.write_all(text.as_bytes()).expect("write");
            let mut lines = Vec::new();
            let heard = &mut |line: &str| {
                lines.push(line.to_owned());
                line.contains('/')
            };
            self.log.look(heard).expect("read");
            lines
        }
    }

    /// Also if the line is too long to show all of it.
    #[test]
    fn the_last_line_has_no_password() {
        let mut printing = Printing::new();
        printing.log.secrets = Secrets::in_addresses([b"http://sari:decoy@proxy".to_vec()]);
        let start = "x".repeat(LONGEST - "http://sari:dec".len());
        printing.print(&format!("{start}http://sari:decoy@proxy\n"));
        let last = printing.log.last.expect("a line");
        assert_eq!(last, format!("{start}***"));
    }

    #[test]
    fn a_line_counts_when_it_is_whole_or_stands_still() {
        let mut printing = Printing::new();
        assert_eq!(printing.print("one\r\n\n  \n6"), ["one"]);
        assert_eq!(printing.log.last.as_deref(), Some("one"));
        // It was in the middle of a number.
        assert_eq!(printing.print("0/200\r"), ["60/200"]);
        assert_eq!(printing.print("\r61/200"), Vec::<String>::new());
        assert_eq!(printing.print(""), ["61/200"]);
        assert_eq!(printing.log.last.as_deref(), Some("61/200"));
        assert_eq!(
            printing.print("\u{1b}[2K\u{1b}[32mgreen\u{1b}[0m\n").len(),
            1
        );
        assert_eq!(printing.log.last.as_deref(), Some("61/200green"));
    }

    #[test]
    fn a_program_that_prints_a_lot_is_read_only_at_the_end() {
        let mut printing = Printing::new();
        let many: String = (0..50_000).map(|n| format!("line {n}\n")).collect();
        let lines = printing.print(&many);
        assert!(lines.len() < 10_000, "{}", lines.len());
        assert!(lines[0].starts_with("line "), "{}", lines[0]);
        assert_eq!(printing.log.last.as_deref(), Some("line 49999"));
        assert_eq!(printing.log.since, lines.len());
        printing.print("1/2\n");
        assert_eq!(printing.log.since, 0);
        // One line without an end does not take up all memory.
        printing.print(&"x".repeat(200_000));
        assert!(printing.log.rest.len() <= MOST as usize);
        printing.print("");
        assert_eq!(printing.log.last.as_ref().map(String::len), Some(LONGEST));
    }

    #[test]
    fn colour_codes_are_left_out() {
        for (text, expected) in [
            ("\u{1b}[1;32mok\u{1b}[0m 5/9", "ok 5/9"),
            ("\u{1b}[2K\u{1b}[1A5/9", "5/9"),
            ("cut off \u{1b}[38;5", "cut off "),
            ("plain é", "plain é"),
        ] {
            assert_eq!(without_colours(text), expected);
        }
    }

    /// What is known after each piece of a file was read, one per second.
    #[cfg(any(target_os = "linux", windows))]
    fn reading(jumps: &[u64], close: bool) -> (Option<f64>, Option<u64>) {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("input");
        std::fs::write(&path, vec![b'x'; 1000]).expect("write");
        let mut file = File::open(&path).expect("open");
        let handle = file.try_clone().expect("a second handle");
        let mut inputs = Inputs::new(&[], Some((&path, handle)));
        let start = Instant::now();
        let mut second = 0.0;
        let mut look = |inputs: &mut Inputs| {
            second += 1.0;
            inputs.look(at(start, second), std::process::id());
            at(start, second)
        };
        let mut now = look(&mut inputs);
        for to in jumps {
            file.seek(SeekFrom::Start(*to)).expect("seek");
            now = look(&mut inputs);
        }
        if close {
            drop((file, inputs.files[0].handle.take()));
            now = look(&mut inputs);
        }
        (inputs.count(now).map(|count| count.done), inputs.read())
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn the_position_in_the_input_can_be_seen_from_outside() {
        for (jumps, expected) in [
            (&[][..], (None, None)),
            (&[100], (None, None)),
            (&[100, 300], (Some(300.0), None)),
            // All of it was read, and the program may have more to do.
            (&[100, 300, 1000], (None, Some(1000))),
            // It looks at the end first, as with many binary formats.
            (&[1000, 0, 100, 200], (Some(200.0), None)),
            // It jumps around.
            (&[100, 700, 300, 800], (None, None)),
        ] {
            assert_eq!(reading(jumps, false), expected, "{jumps:?}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_that_closes_its_input_is_done_with_it() {
        assert_eq!(reading(&[100, 300, 950], true), (None, Some(1000)));
        // But not if it wanted only a part.
        assert_eq!(reading(&[100, 300], true), (None, None));
    }
}
