//! Talks to `cakrawala board` with plain HTTP, as any program on this computer could.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use cakrawala_engine::approval::Approvals;
use serde_json::{Value, json};

use super::{Demo, command};

/// Longer than anything takes, also on a busy computer.
pub const LONG: Duration = Duration::from_secs(60);

pub struct Board {
    pub child: Child,
    /// Such as `127.0.0.1:41234`.
    pub host: String,
    pub key: String,
}

pub struct Reply {
    pub status: u16,
    /// In small letters.
    pub head: String,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|_| panic!("{}: {}", self.status, self.text()))
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let mut lines = self.head.lines();
        lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(": "))
    }
}

impl Board {
    /// `approved` is whether the user said yes before. Nothing runs by itself.
    pub fn start(demo: &Demo, approved: bool) -> Self {
        let place = Self::switch(demo);
        std::fs::create_dir_all(place.parent().expect("a folder")).expect("create");
        std::fs::write(place, "light_sql = false\n").expect("write");
        Self::start_as_it_is(demo, approved)
    }

    /// Where the user's own folder says whether light SQL runs by itself.
    pub fn switch(demo: &Demo) -> PathBuf {
        let approvals = Approvals::new(demo.home.path());
        let place = approvals.place(demo.folder.path()).expect("a place");
        let name = place.file_name().expect("a name").to_str().expect("text");
        demo.home.path().join("board").join(format!("{name}.toml"))
    }

    /// With a terminal. Its shell is one that reads no settings of whoever runs the tests.
    pub fn start_with_terminal(demo: &Demo) -> Self {
        let mut command = command(demo, &["board", "--no-open", "--terminal"], false);
        command.env("SHELL", "/bin/sh").env_remove("ENV");
        Self::begin(command)
    }

    pub fn start_as_it_is(demo: &Demo, approved: bool) -> Self {
        Self::begin(command(demo, &["board", "--no-open"], approved))
    }

    /// As an agent program starts it.
    pub fn start_from_an_agent(demo: &Demo) -> Self {
        let mut command = command(demo, &["board", "--no-open"], false);
        command.env("CLAUDE_CODE_CHILD_SESSION", "1");
        Self::begin(command)
    }

    /// These words, and programs from this folder first.
    #[cfg(unix)]
    pub fn start_with(demo: &Demo, words: &[&str], programs: &std::path::Path) -> Self {
        let mut command = command(demo, words, false);
        let path = std::env::var_os("PATH").unwrap_or_default();
        let paths = std::iter::once(programs.to_owned()).chain(std::env::split_paths(&path));
        command.env("PATH", std::env::join_paths(paths).expect("a path"));
        Self::begin(command)
    }

    fn begin(mut command: std::process::Command) -> Self {
        let mut child = command.stderr(Stdio::inherit()).spawn().expect("start");
        let mut lines = BufReader::new(child.stdout.take().expect("output")).lines();
        let address = lines.find_map(|line| {
            let line = line.expect("text");
            let start = line.find("http://")?;
            line[start..].split_whitespace().next().map(str::to_owned)
        });
        // It may say more later.
        std::thread::spawn(move || lines.for_each(drop));
        let address = address.expect("an address");
        let rest = address.strip_prefix("http://").expect("http");
        let (host, key) = rest.split_once("/#key=").expect("a key after the #");
        Self {
            child,
            host: host.to_owned(),
            key: key.to_owned(),
        }
    }

    /// Exactly these headers, with nothing added.
    pub fn raw(&self, start: &str, headers: &[(&str, &str)], body: &str) -> Reply {
        let mut stream = self.open(start, headers, body);
        let mut all = Vec::new();
        let read = stream.read_to_end(&mut all);
        read.unwrap_or_else(|error| panic!("{start}, {} bytes: {error}", body.len()));
        let end = all.windows(4).position(|four| four == b"\r\n\r\n");
        let end = end.unwrap_or_else(|| panic!("no answer: {}", String::from_utf8_lossy(&all)));
        let head = String::from_utf8_lossy(&all[..end]).to_ascii_lowercase();
        let status = head.split(' ').nth(1).and_then(|code| code.parse().ok());
        let mut body = all[end + 4..].to_vec();
        if head.contains("transfer-encoding: chunked") {
            body = unchunked(&body);
        }
        Reply {
            status: status.expect("a status"),
            head,
            body,
        }
    }

    fn open(&self, start: &str, headers: &[(&str, &str)], body: &str) -> TcpStream {
        let mut stream = TcpStream::connect(&self.host).expect("connect");
        stream.set_read_timeout(Some(LONG)).expect("a limit");
        let mut text = format!("{start} HTTP/1.1\r\nConnection: close\r\n");
        for (name, value) in headers {
            text += &format!("{name}: {value}\r\n");
        }
        if !body.is_empty() {
            text += &format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            );
        }
        text += "\r\n";
        text += body;
        // It can answer before it read everything.
        let _ = stream.write_all(text.as_bytes());
        stream
    }

    pub fn get(&self, path: &str) -> Reply {
        let headers = [("Host", &self.host[..]), ("Cakrawala-Key", &self.key)];
        self.raw(&format!("GET {path}"), &headers, "")
    }

    pub fn post(&self, path: &str, body: &Value) -> Reply {
        let headers = [("Host", &self.host[..]), ("Cakrawala-Key", &self.key)];
        self.raw(&format!("POST {path}"), &headers, &body.to_string())
    }

    /// Asks, and hangs up after this time.
    #[allow(dead_code, reason = "not every file with tests needs it")]
    pub fn post_and_leave(&self, path: &str, body: &Value, after: Duration) {
        let headers = [("Host", &self.host[..]), ("Cakrawala-Key", &self.key)];
        let stream = self.open(&format!("POST {path}"), &headers, &body.to_string());
        std::thread::sleep(after);
        drop(stream);
    }

    /// Waits until the answer begins, and then reads nothing more of it.
    pub fn post_and_hold(&self, path: &str, body: &Value) -> TcpStream {
        let headers = [("Host", &self.host[..]), ("Cakrawala-Key", &self.key)];
        let mut stream = self.open(&format!("POST {path}"), &headers, &body.to_string());
        stream.read_exact(&mut [0]).expect("an answer");
        stream
    }

    pub fn state(&self) -> Value {
        let reply = self.get("/api/at/1/state");
        assert_eq!(reply.status, 200, "{}", reply.text());
        reply.json()
    }

    /// What the row of tabs shows.
    pub fn tabs(&self) -> Value {
        self.get("/api/tabs").json()
    }

    /// Asks again until the state is like that.
    pub fn until(&self, what: &str, is_so: impl Fn(&Value) -> bool) -> Value {
        let since = Instant::now();
        loop {
            let state = self.state();
            if is_so(&state) {
                return state;
            }
            assert!(since.elapsed() < LONG, "never {what}: {state:#}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Starts a run and waits for its end.
    pub fn run(&self, order: &Value) -> Value {
        let reply = self.post("/api/at/1/run", order);
        assert_eq!(reply.status, 200, "{}", reply.text());
        assert_eq!(reply.json(), json!({ "started": true }));
        self.until("done", |state| state["run"].is_null())
    }

    /// The events of the first project from now on, each with its name.
    pub fn changes(&self) -> impl Iterator<Item = (String, Value)> + use<> {
        self.all_changes(1).filter(|(name, _)| name != "tabs")
    }

    /// Also those about the row of tabs.
    pub fn all_changes(&self, at: u64) -> impl Iterator<Item = (String, Value)> + use<> {
        self.events(&format!("/api/changes?at={at}"))
    }

    /// Everything that comes from there, each with its name.
    pub fn events(&self, path: &str) -> impl Iterator<Item = (String, Value)> + use<> {
        let headers = [("Host", &self.host[..]), ("Cakrawala-Key", &self.key)];
        let stream = self.open(&format!("GET {path}"), &headers, "");
        let mut name = String::new();
        let lines = BufReader::new(stream).lines().map_while(Result::ok);
        lines.filter_map(move |line| {
            if let Some(event) = line.strip_prefix("event: ") {
                event.clone_into(&mut name);
            }
            let data = line.strip_prefix("data: ")?;
            Some((name.clone(), serde_json::from_str(data).expect("JSON")))
        })
    }

    /// Ends it as Ctrl-C does.
    #[cfg(unix)]
    pub fn interrupt(mut self) -> Option<i32> {
        use nix::sys::signal::{Signal, kill};
        use nix::unistd::Pid;

        let id = Pid::from_raw(self.child.id().try_into().expect("a process"));
        kill(id, Signal::SIGINT).expect("interrupt");
        self.child.wait().expect("wait").code()
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn unchunked(mut body: &[u8]) -> Vec<u8> {
    let mut whole = Vec::new();
    while let Some(end) = body.windows(2).position(|two| two == b"\r\n") {
        let size = std::str::from_utf8(&body[..end]).expect("a size");
        let size = usize::from_str_radix(size, 16).expect("a size");
        if size == 0 {
            break;
        }
        let start = end + 2;
        whole.extend_from_slice(&body[start..start + size]);
        body = &body[start + size + 2..];
    }
    whole
}

/// A step of the state, or a data node.
pub fn step<'a>(state: &'a Value, name: &str) -> &'a Value {
    let steps = state["steps"].as_array().expect("steps");
    let found = steps.iter().find(|step| step["name"] == name);
    found.unwrap_or_else(|| panic!("no {name}: {state:#}"))
}
