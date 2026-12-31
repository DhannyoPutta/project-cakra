//! A shell on Windows. Rust cannot start a program in a console without a window, so this
//! asks Windows directly. It is the only part of the board with `unsafe` in it (D38).

#![expect(unsafe_code, reason = "Rust has no way to ask Windows for this")]

use std::ffi::{OsStr, OsString};
use std::io::{self, PipeReader, PipeWriter};
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
};
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, INFINITE, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_JOB_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
};

use super::{Size, searched};
use crate::board::session::lock;

/// How long programs may tidy up before they are ended without asking.
const PATIENCE: Duration = Duration::from_secs(1);

/// A console without a window, and everything that was started in it.
pub struct Screen {
    /// Windows ends all programs in it when this is closed, also if the board crashes. The
    /// first one here, because the console may wait for these programs when it is closed.
    job: OwnedHandle,
    console: Mutex<Option<Console>>,
    shell: OwnedHandle,
}

struct Console(HPCON);

impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: it came from `CreatePseudoConsole` and is closed only here.
        unsafe { ClosePseudoConsole(self.0) };
    }
}

pub fn start(folder: &Path, size: Size) -> io::Result<(Screen, PipeReader, PipeWriter)> {
    let (inside_in, keys) = io::pipe()?;
    let (output, inside_out) = io::pipe()?;
    let console = console(size, &inside_in, &inside_out)?;
    // The console has its own ones now. With ours open, the output would never end.
    drop((inside_in, inside_out));
    // If something fails from here on, this is closed before the console, which could wait for
    // ever for someone to read it.
    let output = output;
    let job = job()?;
    let shell = shell_in(&console, &job, folder)?;
    let screen = Screen {
        job,
        console: Mutex::new(Some(console)),
        shell,
    };
    Ok((screen, output, keys))
}

fn console(size: Size, input: &PipeReader, output: &PipeWriter) -> io::Result<Console> {
    let mut console: HPCON = 0;
    // SAFETY: both pipes are open during the call, and `console` can be written to.
    let result = unsafe {
        CreatePseudoConsole(
            coord(size),
            input.as_raw_handle(),
            output.as_raw_handle(),
            0,
            &raw mut console,
        )
    };
    good(result)?;
    Ok(Console(console))
}

fn job() -> io::Result<OwnedHandle> {
    // SAFETY: both can be nothing. What comes back is ours if it is not null.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: it was just made, and nobody else closes it.
    let job = unsafe { OwnedHandle::from_raw_handle(job) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the pointer and the size are those of `limits`, which has the type that belongs
    // to this question.
    let went_well = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )
    };
    yes(went_well)?;
    Ok(job)
}

/// The words that go along with a new program. Windows only tells their size when asked.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0;
        // SAFETY: without a list, it only writes the size. That it fails is as documented.
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &raw mut size) };
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        // Numbers, so that it begins where Windows can read pointers.
        let mut list = vec![0_usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: the list has at least `size` bytes.
        let went_well = unsafe {
            InitializeProcThreadAttributeList(list.as_mut_ptr().cast(), count, 0, &raw mut size)
        };
        yes(went_well)?;
        Ok(Self(list))
    }

    /// # Safety
    /// `value` and `size` have to be right for `what`, and stay there until the program is
    /// started.
    unsafe fn add(
        &mut self,
        what: u32,
        value: *const core::ffi::c_void,
        size: usize,
    ) -> io::Result<()> {
        let list = self.0.as_mut_ptr().cast();
        // SAFETY: the list was made in `new`, and the rest is for the caller.
        let went_well = unsafe {
            UpdateProcThreadAttribute(list, 0, what as usize, value, size, null_mut(), null())
        };
        yes(went_well)
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: it was made in `new`, and nobody uses it any more.
        unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) };
    }
}

/// Starts the shell in the console and in the job at once, so nothing of it is ever outside.
fn shell_in(console: &Console, job: &OwnedHandle, folder: &Path) -> io::Result<OwnedHandle> {
    let shell = own_shell()?;
    let program = wide(shell.as_os_str())?;
    let mut line = OsString::from("\"");
    line.push(&shell);
    line.push("\" -NoLogo");
    let mut line = wide(&line)?;
    let folder = wide(folder.as_os_str())?;
    let mut environment = environment()?;
    let job: HANDLE = job.as_raw_handle();

    let mut attributes = Attributes::new(2)?;
    // SAFETY: for this one, the value is the console itself and not where it is. It is open
    // until this function ends.
    unsafe {
        attributes.add(
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
            console.0 as *const _,
            size_of::<HPCON>(),
        )?;
    }
    // SAFETY: a list with one job, which is there until this function ends.
    unsafe {
        attributes.add(
            PROC_THREAD_ATTRIBUTE_JOB_LIST,
            (&raw const job).cast(),
            size_of::<HANDLE>(),
        )?;
    }

    let mut about = STARTUPINFOEXW::default();
    let mut started = PROCESS_INFORMATION::default();
    about.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    // With none of its own. Otherwise it would get ours, and write to the terminal of the
    // board, if that is a file or a pipe.
    about.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    about.lpAttributeList = attributes.0.as_mut_ptr().cast();
    // SAFETY: all texts end with a zero, the environment with two. `line` may be changed, and
    // nobody else has it. `about` says its own size, and its list is there until the end.
    let went_well = unsafe {
        CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            environment.as_mut_ptr().cast(),
            folder.as_ptr(),
            // All of it and not only its first part, because Windows reads the list behind that.
            (&raw const about).cast(),
            &raw mut started,
        )
    };
    yes(went_well)?;
    // SAFETY: after a success, both are ours, and nobody else closes them.
    let (shell, _thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(started.hProcess),
            OwnedHandle::from_raw_handle(started.hThread),
        )
    };
    Ok(shell)
}

/// `PowerShell`, by its complete path, so that no file in the project can take its place.
fn own_shell() -> io::Result<PathBuf> {
    let system = std::env::var_os("SystemRoot").map(PathBuf::from);
    let system = system.filter(|system| system.is_absolute());
    let system = system.unwrap_or_else(|| r"C:\Windows".into());
    let shell = system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    match shell.is_file() {
        true => Ok(shell),
        false => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "PowerShell is not there",
        )),
    }
}

/// Ours, with the folder of this program at the end of `PATH`. In the order that Windows
/// wants.
fn environment() -> io::Result<Vec<u16>> {
    let mut all: Vec<_> = std::env::vars_os().collect();
    if let Some(folders) = searched() {
        all.retain(|(name, _)| !name.eq_ignore_ascii_case("PATH"));
        all.push(("Path".into(), folders));
    }
    all.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    let mut block = Vec::new();
    for (mut line, value) in all {
        line.push("=");
        line.push(value);
        block.extend(wide(&line)?);
    }
    block.push(0);
    Ok(block)
}

/// As Windows wants a text, with a zero at the end.
fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut wide: Vec<u16> = text.encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    wide.push(0);
    Ok(wide)
}

fn coord(size: Size) -> COORD {
    // Both are 1000 at most.
    let short = |number: u16| i16::try_from(number).unwrap_or(i16::MAX);
    COORD {
        X: short(size.columns),
        Y: short(size.rows),
    }
}

/// For functions that say no with a zero.
fn yes(went_well: i32) -> io::Result<()> {
    match went_well {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// For functions that say what is wrong with a number below zero.
fn good(result: i32) -> io::Result<()> {
    match result {
        0.. => Ok(()),
        _ => Err(io::Error::from_raw_os_error(result)),
    }
}

impl Screen {
    pub fn resize(&self, size: Size) -> io::Result<()> {
        match &*lock(&self.console) {
            // SAFETY: it is open, because it is closed only when it is taken out of here.
            Some(console) => good(unsafe { ResizePseudoConsole(console.0, coord(size)) }),
            None => Ok(()),
        }
    }

    /// Until the shell itself has ended.
    pub fn wait(&self) {
        // SAFETY: the shell is ours as long as `self` is there.
        unsafe { WaitForSingleObject(self.shell.as_raw_handle(), INFINITE) };
    }

    /// Whether something that was started in it still runs, and not only the shell itself.
    pub fn is_busy(&self) -> bool {
        self.count().is_some_and(|count| count > 1)
    }

    /// How many programs run in it, with the shell. Nothing if Windows does not say it.
    fn count(&self) -> Option<u32> {
        let mut found = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the job is ours as long as `self` is there. The pointer and the size are
        // those of `found`, which has the type that belongs to this question.
        let went_well = unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&raw mut found).cast(),
                size_of_val(&found) as u32,
                null_mut(),
            )
        };
        (went_well != 0).then_some(found.ActiveProcesses)
    }

    /// Ends all that was started in it.
    pub fn end(&self) {
        let Some(console) = lock(&self.console).take() else {
            return;
        };
        // This asks all of them to end. Before Windows 11 24H2 it waits for that, so it is
        // for another thread.
        let closing = thread::Builder::new().spawn(move || drop(console));
        // The shell may be gone already, and what it started still has something to finish.
        until(|| self.count() == Some(0));
        // SAFETY: the job is ours as long as `self` is there.
        unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) };
        if let Ok(closing) = closing {
            until_read(closing);
        }
    }
}

/// What it said before its end, but not for ever.
pub fn until_read(read: JoinHandle<()>) {
    until(|| read.is_finished());
}

fn until(is_so: impl Fn() -> bool) {
    let since = Instant::now();
    while !is_so() && since.elapsed() < PATIENCE {
        thread::sleep(Duration::from_millis(20));
    }
}
