//! A small client that starts `cakrawala mcp` as an agent program does, and speaks the
//! protocol with it line by line.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime};

use cakrawala_engine::wallet::{Limits, Wallet};

use serde_json::{Value, json};

use super::{Demo, command};

pub const NEWEST: &str = "2026-07-28";
pub const BEFORE: &str = "2025-11-25";

pub struct Client {
    pub child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<Value>,
    /// Answers that came before someone waited for them.
    early: Vec<Value>,
    version: &'static str,
    asked: u64,
}

pub struct Answer {
    pub is_error: bool,
    pub value: Value,
    pub text: String,
}

impl Client {
    pub fn start(demo: &Demo, version: &'static str) -> Self {
        Self::start_with(demo, version, &["mcp"])
    }

    pub fn start_with(demo: &Demo, version: &'static str, arguments: &[&str]) -> Self {
        Self::of(command(demo, arguments, false), version)
    }

    pub fn of(mut command: Command, version: &'static str) -> Self {
        let mut child = command.stdin(Stdio::piped()).spawn().expect("start");
        let (send, lines) = mpsc::channel();
        let output = BufReader::new(child.stdout.take().expect("output"));
        std::thread::spawn(move || {
            for line in output.lines() {
                let line = line.expect("text");
                // Nothing but the protocol may be on standard output.
                let line = serde_json::from_str(&line).unwrap_or_else(|_| panic!("{line}"));
                if send.send(line).is_err() {
                    return;
                }
            }
        });
        let mut client = Self {
            input: child.stdin.take(),
            child,
            lines,
            early: Vec::new(),
            version,
            asked: 0,
        };
        if version != NEWEST {
            let asked = client.ask(
                "initialize",
                json!({
                    "protocolVersion": version,
                    "capabilities": {},
                    "clientInfo": {"name": "test", "version": "1"},
                }),
            );
            let answer = client.answer_to(asked);
            assert_eq!(answer["result"]["protocolVersion"], version);
            client.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        }
        client
    }

    pub fn send(&mut self, message: &Value) {
        let input = self.input.as_mut().expect("still open");
        writeln!(input, "{message}").expect("write");
        input.flush().expect("write");
    }

    pub fn ask(&mut self, method: &str, mut params: Value) -> u64 {
        self.asked += 1;
        if self.version == NEWEST {
            // There is no greeting any more, so each question says who asks.
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": self.version,
                "io.modelcontextprotocol/clientCapabilities": {},
                "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "1"},
            });
        }
        let id = self.asked;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    pub fn answer_to(&mut self, id: u64) -> Value {
        let until = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(place) = self.early.iter().position(|line| line["id"] == id) {
                return self.early.remove(place);
            }
            let left = until.saturating_duration_since(Instant::now());
            self.early
                .push(self.lines.recv_timeout(left).expect("an answer"));
        }
    }

    pub fn start_call(&mut self, tool: &str, arguments: Value) -> u64 {
        self.ask("tools/call", json!({"name": tool, "arguments": arguments}))
    }

    pub fn end_call(&mut self, id: u64) -> Answer {
        let answer = self.answer_to(id);
        let result = &answer["result"];
        let content = result["content"]
            .as_array()
            .unwrap_or_else(|| panic!("{answer}"));
        assert_eq!(content.len(), 1);
        let text = content[0]["text"].as_str().expect("text").to_owned();
        let value = result["structuredContent"].clone();
        let same: Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(same, value);
        assert!(text.chars().count() <= 8000, "{}", text.chars().count());
        Answer {
            is_error: result["isError"] == true,
            value,
            text,
        }
    }

    pub fn call(&mut self, tool: &str, arguments: Value) -> Answer {
        let id = self.start_call(tool, arguments);
        self.end_call(id)
    }

    pub fn done(&mut self, tool: &str, arguments: Value) -> Value {
        let answer = self.call(tool, arguments);
        assert!(!answer.is_error, "{}", answer.text);
        answer.value
    }

    pub fn refused(&mut self, tool: &str, arguments: Value) -> Value {
        let answer = self.call(tool, arguments);
        assert!(answer.is_error, "{}", answer.text);
        answer.value
    }

    /// Until this step of a run is running. A busy computer needs a while to get there.
    pub fn wait_for(&mut self, run: &str, name: &str) -> Value {
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            let now = self.done("get_run", json!({"run": run, "wait": 1}));
            let steps = now["steps"].as_array();
            let mut steps = steps.into_iter().flatten();
            if steps.any(|step| step["name"] == name && step["state"] == "running") {
                return now;
            }
            assert!(Instant::now() < until, "{now}");
        }
    }

    /// What a client does at the end. Returns what was on standard error.
    pub fn leave(mut self) -> String {
        drop(self.input.take());
        let mut errors = String::new();
        let mut stderr = self.child.stderr.take().expect("errors");
        stderr.read_to_string(&mut errors).expect("text");
        let ended = self.child.wait().expect("wait");
        assert!(ended.success(), "{ended}: {errors}");
        errors
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn step<'a>(answer: &'a Value, name: &str) -> &'a Value {
    let steps = answer["steps"].as_array().expect("steps");
    let found = steps.iter().find(|step| step["name"] == name);
    found.unwrap_or_else(|| panic!("{answer}"))
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("{value}"))
}

/// About how many bytes, such as `23.2 MB`.
pub fn bytes(shown: &Value) -> f64 {
    let (number, unit) = text(shown).split_once(' ').expect("a unit");
    let unit = ["B", "kB", "MB", "GB", "TB"]
        .iter()
        .position(|known| *known == unit);
    let number: f64 = number.parse().expect("a number");
    number * 1000_f64.powi(unit.expect("a unit") as i32)
}

/// A run pays the price that `preflight` said. On a busy computer its queries take longer, and
/// they pay for that too.
pub fn costs_what_it_said(run: &Value, weighed: &Value) {
    let (paid, said) = (bytes(&run["price"]), bytes(&weighed["price"]));
    assert!(said > 0.0, "{weighed}");
    assert!((said..5.0 * said).contains(&paid), "{said}: {run}");
}

pub fn mentions(value: &Value, words: &str) {
    assert!(value.to_string().contains(words), "{words}: {value}");
}

pub const PROJECT: &str = r#"
[nodes.trips]
data = "data/trips.csv"

[nodes.long_trips]
code = "nodes/long_trips.sql"
inputs = ["trips"]

[nodes.by_zone]
code = "nodes/by_zone.sql"
inputs = ["long_trips"]
"#;

/// Compares every trip with every other one.
pub const SLOW: &str = "SELECT a.zone, count(*) AS pairs\nFROM long_trips a, long_trips b\n\
                    WHERE a.fare < b.fare\nGROUP BY a.zone\n";
pub const FAST: &str = "SELECT zone, sum(fare) AS pairs\nFROM long_trips\nGROUP BY zone\n";

pub fn taxi() -> Demo {
    let mut trips = "trip_id,zone,fare\n".to_owned();
    for trip in 0..3000 {
        trips += &format!("{trip},zone {},{}\n", trip % 7, trip % 100);
    }
    let demo = Demo::new(
        PROJECT,
        &[
            ("data/trips.csv", &trips[..]),
            (
                "nodes/long_trips.sql",
                "SELECT *\nFROM trips\nWHERE fare > 10\n",
            ),
            ("nodes/by_zone.sql", SLOW),
        ],
    );
    fill(&demo, 20_000_000_000, Duration::from_secs(1800));
    demo
}

pub fn wallet(demo: &Demo) -> Wallet {
    Wallet::new(demo.home.path(), demo.folder.path()).expect("a wallet")
}

/// What `cakrawala wallet` will do after the user said yes.
pub fn fill(demo: &Demo, data: u64, time: Duration) {
    let ends = SystemTime::now() + Duration::from_secs(3600);
    let limits = Limits { data, time, ends };
    wallet(demo).fill(&limits).expect("filled");
}

/// Its data is empty but so large that nobody has read it soon.
pub fn endless() -> Demo {
    let demo = taxi();
    let file = std::fs::File::create(demo.folder.path().join("data/trips.csv")).expect("file");
    file.set_len(400_000_000_000)
        .expect("a file with nothing in it");
    demo
}

/// Until nobody uses the store, not even to look at it.
pub fn is_free_soon(demo: &Demo) {
    let until = Instant::now() + Duration::from_secs(20);
    while demo.store.alone().expect("a lock").is_none() {
        assert!(Instant::now() < until, "something still holds the lock");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The same, but exactly `left` is left in it.
pub fn leave(demo: &Demo, left: u64, time: Duration) {
    let used = wallet(demo).state().map_or(0, |state| state.data_used);
    fill(demo, used + left, time);
}

/// Where the note about taking `name` is, if the computer went off in the middle.
pub fn note_of(demo: &Demo, name: &str) -> PathBuf {
    let folder = demo.folder.path().canonicalize().expect("a folder");
    let place = blake3::hash(folder.as_os_str().as_encoded_bytes()).to_string();
    demo.home.path().join("taking").join(place).join(name)
}

/// What is left behind when the computer goes off while `name` is taken. Each file has its
/// text before, unless it is new, and its text after. Returns where the note is.
pub fn leave_a_note(demo: &Demo, name: &str, files: &[(&str, Option<&str>, &str)]) -> PathBuf {
    let hash = |text: &str| json!({"hash": blake3::hash(text.as_bytes()).to_string()});
    let mut known = serde_json::Map::new();
    for (file, before, now) in files {
        known.insert((*file).to_owned(), json!([[before.map(hash)], [hash(now)]]));
        if let Some(before) = before {
            demo.write(&format!(".cakrawala/before/{name}-2/{file}"), before);
        }
    }
    let note = json!({"name": name, "before": format!("{name}-2"), "files": known});
    let place = note_of(demo, name);
    fs::create_dir_all(place.parent().expect("a folder")).expect("create");
    fs::write(&place, note.to_string()).expect("write");
    place
}
