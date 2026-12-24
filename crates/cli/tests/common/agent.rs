//! A small client that starts `cakrawala mcp` as an agent program does, and speaks the
//! protocol with it line by line.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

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
        let mut command = command(demo, &["mcp"], false);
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

pub fn mentions(value: &Value, words: &str) {
    assert!(value.to_string().contains(words), "{words}: {value}");
}
