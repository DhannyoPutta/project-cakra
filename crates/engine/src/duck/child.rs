//! The engine's side: starts a worker, waits for it, stops it.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use super::{Reply, Request};
use crate::minder;
use crate::run::{Engine, Failure, Job};

/// The only environment variables a worker gets, so passwords and tokens that
/// happen to be set stay out of it.
const ENVIRONMENT: &[&str] = &[
    // To find DuckDB's library and add-ons.
    "PATH",
    "LD_LIBRARY_PATH",
    "DYLD_LIBRARY_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "HOME",
    "USERPROFILE",
    // Windows programs do not start without these.
    "SYSTEMROOT",
    "WINDIR",
    "TEMP",
    "TMP",
];

/// Added only for jobs that read remote files, because a proxy address can hold
/// a password.
const NETWORK_ENVIRONMENT: &[&str] = &[
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSL_CERT_DIR",
    "SSL_CERT_FILE",
];

/// How often to look whether a worker has finished or has to stop.
const PAUSE: Duration = Duration::from_millis(5);

pub struct Duck {
    program: PathBuf,
}

impl Duck {
    /// `program worker` must call `worker::main`.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    fn ask(&self, request: &Request, stop: &AtomicBool) -> Reply {
        let mut child = self
            .start(request.uses_network())
            .map_err(|error| Failure::new(format!("could not start DuckDB: {error}")))?;
        let finished = talk(&mut child, request, stop);
        // Does nothing if the worker has already ended.
        let _ = child.kill();
        let _ = child.wait();
        let (status, answer, errors) =
            finished.map_err(|error| Failure::new(format!("lost contact with DuckDB: {error}")))?;
        match serde_json::from_slice(&answer) {
            Ok(reply) => reply,
            Err(_) if stop.load(Ordering::Relaxed) => Err(Failure::new("stopped")),
            Err(_) => Err(Failure::new(crash_message(status, &errors))),
        }
    }

    fn start(&self, network: bool) -> io::Result<Child> {
        let extra = if network { NETWORK_ENVIRONMENT } else { &[] };
        let allowed = ENVIRONMENT
            .iter()
            .chain(extra)
            .filter_map(|name| Some((name, std::env::var_os(name)?)));
        let mut command = Command::new(&self.program);
        minder::alone(&mut command);
        command
            .arg("worker")
            .env_clear()
            .envs(allowed)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    }
}

impl Engine for Duck {
    fn run(&self, job: &Job, stop: &AtomicBool) -> Result<(), Failure> {
        self.ask(&Request::Run(job.clone()), stop).map(|_| ())
    }

    fn remote_version(&self, address: &str, stop: &AtomicBool) -> Reply {
        self.ask(&Request::RemoteVersion(address.to_owned()), stop)
    }
}

/// Returns how the worker ended, its answer and its error output.
fn talk(
    child: &mut Child,
    request: &Request,
    stop: &AtomicBool,
) -> io::Result<(ExitStatus, Vec<u8>, Vec<u8>)> {
    // Kept open until the end: a worker whose standard input closes knows that
    // the engine is gone, and ends itself.
    let mut input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let answer = read_all(child.stdout.take());
    let errors = read_all(child.stderr.take());

    let mut line = serde_json::to_vec(request)?;
    line.push(b'\n');
    // If the worker died at once, its exit status says more than this error.
    let _ = input.write_all(&line);

    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if stop.load(Ordering::Relaxed) {
            child.kill()?;
        }
        thread::sleep(PAUSE);
    };
    let finish = |reader: thread::JoinHandle<Vec<u8>>| reader.join().unwrap_or_default();
    Ok((status, finish(answer), finish(errors)))
}

/// Reads on another thread, because a full pipe would block the worker.
fn read_all(stream: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            let _ = stream.read_to_end(&mut bytes);
        }
        bytes
    })
}

fn crash_message(status: ExitStatus, errors: &[u8]) -> String {
    let errors = String::from_utf8_lossy(errors);
    match errors.lines().rfind(|line| !line.trim().is_empty()) {
        Some(last) => format!("DuckDB ended unexpectedly ({status}): {}", last.trim()),
        None => format!("DuckDB ended unexpectedly ({status})"),
    }
}
