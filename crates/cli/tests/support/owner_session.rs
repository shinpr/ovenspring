//! The owner's coding agent session as a test drives it: `ovenspring mcp` spawned with a JSON-RPC
//! client over its stdin and stdout that sends what Claude Code / Codex send, `ovenspring
//! status-line` run as Claude Code runs it, and the daemon lock a running daemon holds.

use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use ovenspring_daemon::owner::{DecisionRecord, DecisionStatus};
use ovenspring_integrations::channel::{DecisionKind, MessageRef};
use ovenspring_store::Store;
use serde_json::{Value, json};

use super::{Env, Running};

pub const STATUS_URI: &str = "ui://ovenspring/status";
/// How long a test waits for any one message from the server before it fails.
pub const WAIT: Duration = Duration::from_secs(10);
/// `state`'s `daemon.lock`, held as a running daemon holds it, for as long as the file lives.
pub fn hold_daemon_lock(state: &Path) -> File {
    std::fs::create_dir_all(state).unwrap();
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(state.join("daemon.lock"))
        .unwrap();
    lock.lock().unwrap();
    lock
}

/// `ovenspring status-line` run in `dir`, as Claude Code runs it: what it printed.
pub fn status_line(env: &Env, dir: &Path) -> String {
    let out = env
        .ovenspring(&["status-line"])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .output()
        .unwrap();
    assert!(out.status.success(), "status-line exits 0: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The owner's CLI: a JSON-RPC client over the spawned `ovenspring mcp`'s stdin and stdout.
pub struct Session {
    stdin: Option<ChildStdin>,
    incoming: Receiver<Value>,
    /// Messages read while waiting for another.
    held: Vec<Value>,
    next_id: u64,
    child: Running,
}

impl Session {
    /// Spawns `ovenspring mcp` in `dir` and completes the handshake on `version` with the
    /// client's `capabilities`.
    pub fn start(env: &Env, dir: &Path, version: &str, capabilities: &Value) -> Session {
        let mut mcp = env.ovenspring(&["mcp"]);
        mcp.current_dir(dir);
        Session::spawn(mcp, version, capabilities)
    }

    /// As [`Session::start`], spawning `mcp`.
    pub fn spawn(mut mcp: Command, version: &str, capabilities: &Value) -> Session {
        let mut child = mcp
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (send, incoming) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if send.send(serde_json::from_str(&line).unwrap()).is_err() {
                    break;
                }
            }
        });
        let mut session = Session {
            stdin,
            incoming,
            held: Vec::new(),
            next_id: 0,
            child: Running(child),
        };
        let init = session.call(
            "initialize",
            &json!({"protocolVersion": version, "capabilities": capabilities,
                   "clientInfo": {"name": "test-cli", "version": "1.0.0"}}),
        );
        assert_eq!(init["result"]["protocolVersion"], version, "{init}");
        session.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        session
    }

    pub fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    /// Sends a request and returns its id without waiting for its response.
    pub fn request(&mut self, method: &str, params: &Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    /// The first message `matches` accepts, read within `WAIT`; others are kept for later.
    pub fn wait_for(&mut self, what: &str, matches: impl Fn(&Value) -> bool) -> Value {
        self.wait_for_within(what, WAIT, matches)
    }

    /// As [`Session::wait_for`], read within `within`.
    pub fn wait_for_within(
        &mut self,
        what: &str,
        within: Duration,
        matches: impl Fn(&Value) -> bool,
    ) -> Value {
        if let Some(i) = self.held.iter().position(&matches) {
            return self.held.remove(i);
        }
        let deadline = Instant::now() + within;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.incoming.recv_timeout(left) {
                Ok(m) if matches(&m) => return m,
                Ok(m) => self.held.push(m),
                Err(RecvTimeoutError::Timeout) => panic!("no {what} within {within:?}"),
                Err(RecvTimeoutError::Disconnected) => panic!("the server ended before {what}"),
            }
        }
    }

    pub fn response(&mut self, id: u64) -> Value {
        self.response_within(id, WAIT)
    }

    pub fn response_within(&mut self, id: u64, within: Duration) -> Value {
        self.wait_for_within(&format!("response {id}"), within, |m| {
            m["id"] == id && m.get("method").is_none()
        })
    }

    /// Sends `respond approve` on decision `id` and answers its form with `answer`; returns the
    /// call's id without waiting for its result.
    pub fn approve(&mut self, id: &str, answer: &Value) -> u64 {
        let call = self.request(
            "tools/call",
            &json!({"name": "respond", "arguments": {"id": id, "response": "approve"}}),
        );
        let form = self.wait_for("elicitation/create", |m| {
            m["method"] == "elicitation/create"
        });
        self.send(&json!({"jsonrpc": "2.0", "id": form["id"], "result": answer}));
        call
    }

    pub fn call(&mut self, method: &str, params: &Value) -> Value {
        let id = self.request(method, params);
        self.response(id)
    }

    /// A tool's result: whether it is an error, and its one text.
    pub fn tool(&mut self, name: &str, arguments: &Value) -> (bool, String) {
        let id = self.request("tools/call", &json!({"name": name, "arguments": arguments}));
        tool_outcome(&self.response(id))
    }

    /// The status resource's one content, checked against the envelope Codex decodes.
    pub fn status(&mut self) -> Value {
        let read = self.call("resources/read", &json!({"uri": STATUS_URI}));
        status_of(&read)
    }

    /// Whether the server sent the client a request named `method` so far.
    pub fn received(&mut self, method: &str) -> bool {
        self.drain();
        self.held.iter().any(|m| m["method"] == method)
    }

    /// Whether the request `id` has its response so far.
    pub fn answered(&mut self, id: u64) -> bool {
        self.drain();
        self.held
            .iter()
            .any(|m| m["id"] == id && m.get("method").is_none())
    }

    fn drain(&mut self) {
        while let Ok(m) = self.incoming.try_recv() {
            self.held.push(m);
        }
    }

    /// Ends the session as a CLI does, by closing the server's stdin, and waits for it to exit.
    pub fn close(mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + WAIT;
        while Instant::now() < deadline {
            if let Some(status) = self.child.0.try_wait().unwrap() {
                assert!(status.success(), "ovenspring mcp exits cleanly: {status}");
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("ovenspring mcp did not end within {WAIT:?} of its stdin closing");
    }
}

pub fn tool_outcome(response: &Value) -> (bool, String) {
    let result = &response["result"];
    let content = result["content"].as_array().unwrap();
    assert_eq!(content.len(), 1, "{response}");
    assert_eq!(content[0]["type"], "text", "{response}");
    (
        result["isError"].as_bool().unwrap(),
        content[0]["text"].as_str().unwrap().to_owned(),
    )
}

/// The one text of a `resources/read` result for the status, with the envelope Codex's
/// `decode_tree` requires, parsed as JSON: `null` or a string.
pub fn status_of(read: &Value) -> Value {
    let contents = read["result"]["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 1, "{read}");
    assert_eq!(contents[0]["uri"], STATUS_URI, "{read}");
    assert_eq!(contents[0]["mimeType"], "application/json", "{read}");
    let tree: Value = serde_json::from_str(contents[0]["text"].as_str().unwrap()).unwrap();
    assert!(tree.is_null() || tree.is_string(), "{read}");
    tree
}

pub fn decision(id: &str, kind: DecisionKind, issue: Option<&str>, title: &str) -> DecisionRecord {
    DecisionRecord {
        id: id.into(),
        kind,
        issue: issue.map(str::to_owned),
        sprint: None,
        sha: None,
        categories: Vec::new(),
        title: title.into(),
        text: format!("{title}\n\n## Details\nWhat the lead found."),
        status: DecisionStatus::Pending,
        message: Some(MessageRef {
            channel: "C0123456789".into(),
            ts: "1800000000.000100".into(),
            permalink: Some(format!("https://slack.test/archives/C0123456789/p{id}")),
            place: ovenspring_integrations::channel::Place::Channel("C0123456789".into()),
        }),
        answer: None,
        procedure: None,
        asked_by: None,
        proposal: None,
        review: None,
    }
}

pub fn record(store: &Store, d: &DecisionRecord) {
    store
        .write_isolated(&format!("decisions/{}.json", d.id), d)
        .unwrap();
}

/// A Pending design approval about `issue`, recorded as the daemon records it.
pub fn pending_design(store: &Store, id: &str, issue: &str) -> DecisionRecord {
    let d = decision(id, DecisionKind::Design, Some(issue), "Approve the design?");
    record(store, &d);
    d
}
