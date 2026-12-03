//! The owner's coding agent session: `ovenspring mcp` and `ovenspring status-line` spawned as
//! the owner's Claude Code or Codex runs them, and the requests they write applied by the daemon's
//! tick through the same handlers a Slack press or reply uses.
//!
//! Test skeleton (GH-108). Governing design: `docs/design/owner-session-mcp-design.md`
//! (Acceptance Criteria; Test Boundaries; Verification Strategy). PRD:
//! `docs/prd/owner-decisions-in-slack-prd.md` AC-092 to AC-097, AC-032, AC-068; also
//! `docs/prd/merge-gate-prd.md` AC-028, `docs/prd/record-export-prd.md` AC-046,
//! `docs/prd/factory-recovery-prd.md` AC-064.
//!
//! Each test is added, with its imports, setup and assertions, in the earliest task where its
//! boundary runs (design, Technical Dependencies and Implementation Order: tests 1-4, 6 and 7
//! after step 1; test 5 after step 4; tests 8-15 after steps 2-3). Those not yet runnable stay as
//! comments.

// Harness contract for every test here (design, Test Boundaries, Mock Boundary Decisions):
// - Real: the `ovenspring` binary (`support::Env::ovenspring`), the store and its isolated
//   directory, `.ovenspring/config.toml`, `overview::waits`, the owner handlers, `Daemon::tick`.
// - "Running daemon" = the test holds `<state>/daemon.lock` (the lock `daemon_cmd::lock_held`
//   tries) and ticks an in-process `Daemon` (`support::daemon`) on the same state directory. Do
//   not substitute a fake lock check or call `session::*` functions in place of the spawned binary
//   where a test says "spawned".
// - Substitutes allowed only outside the claimed boundary: Slack = `SlackStub` behind the real
//   `Slack` channel (as `owner_channel_int.rs` `slack_services`), GitHub = `FakeGitHub`, the
//   owner's CLI = a test JSON-RPC client over the child's stdin/stdout that sends the messages
//   Claude Code / Codex send (initialize with a chosen `protocolVersion` and `capabilities`,
//   `notifications/initialized`, `tools/list`, `tools/call`, `resources/list`, `resources/read`)
//   and answers `elicitation/create` as the test directs.
// - Sprint purpose: the run leaves no process behind. End each spawned `ovenspring mcp` by closing
//   its stdin and waiting on it, and hold it in `support::Running` so a failed assertion still
//   ends it. A preview's app is ended by `Env`'s drop, which takes every app's lock, killing the
//   group in `<state>/apps/*/app.pid` that holds it, so no app starts under the root afterwards.
// - Each JSON-RPC read the test waits on has a deadline (`support::wait_until`-style), so a hung
//   server fails the test instead of hanging the run.
//
// Proof owned elsewhere (not repeated here): `session::offers` per kind, `session::status_line`
// wording, `By` serde (old `"user"` files load as Slack; `"via":"mcp"` without `"user"`; neither
// is corrupt), `mcp::available`/`resolve` recognition of both registration forms, and
// `SettingsSection::OwnerSession` saving only `[owner_session]` are unit tests beside their code
// (design, Correctness Proof Method). The existing `export_int.rs` approval fixture keeps proving
// that an approval file in today's shape still loads and exports unchanged.

#![cfg_attr(
    test,
    allow(
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "Test helpers use concise assertions; production paths remain strict."
    )
)]

mod support;

use std::fs::File;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use ovenspring_core::config::Config;
use ovenspring_core::flow::{Approve, Cause, Stage};
use ovenspring_core::output::Approval;
use ovenspring_core::sprint::{SprintStage, SprintState};
use ovenspring_core::step::Step;
use ovenspring_daemon::app::READY_WAIT;
use ovenspring_daemon::download::{Scope, download};
use ovenspring_daemon::owner::{DecisionRecord, DecisionStatus};
use ovenspring_daemon::session::{self, Response, SessionRequest, SessionResult};
use ovenspring_daemon::{Daemon, Services};
use ovenspring_integrations::channel::slack::Slack;
use ovenspring_integrations::channel::{DecisionKind, MessageRef};
use ovenspring_store::Store;
use serde_json::{Value, json};
use support::fake_github::FakeGitHub;
use support::recording::RecordingTracker;
use support::scripts::{
    always_passing, history_entry, implement_run, requiring_test, stage, straight,
};
use support::slack_stub::{SlackStub, deliver, press_on};
use support::{Env, Running, daemon, run_until};

const ON: &str = "\n[owner_session]\nmcp = true\n";
const STATUS_URI: &str = "ui://ovenspring/status";
/// How long a test waits for any one message from the server before it fails.
const WAIT: Duration = Duration::from_secs(10);
const OFF_SETTING: &str = "[owner_session] mcp";
const NOTHING_APPROVED: &str = "Nothing was approved.";
const NO_FORM: &str = "This CLI cannot show the approval form; approve in Slack.";

/// `state`'s `daemon.lock`, held as a running daemon holds it, for as long as the file lives.
fn hold_daemon_lock(state: &Path) -> File {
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

fn store(state: &Path) -> Store {
    Store::open(state).unwrap()
}

fn decision(id: &str, kind: DecisionKind, issue: Option<&str>, title: &str) -> DecisionRecord {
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
        }),
        answer: None,
        procedure: None,
        asked_by: None,
        proposal: None,
    }
}

fn record(store: &Store, d: &DecisionRecord) {
    store
        .write_isolated(&format!("decisions/{}.json", d.id), d)
        .unwrap();
}

/// A Pending design approval about `issue`, recorded as the daemon records it.
fn pending_design(store: &Store, id: &str, issue: &str) -> DecisionRecord {
    let d = decision(id, DecisionKind::Design, Some(issue), "Approve the design?");
    record(store, &d);
    d
}

/// The requests the session published for the daemon: the complete JSON records, read as the
/// store lists them, so a write still in progress is not seen.
fn request_files(env: &Env) -> Vec<Value> {
    let store = store(&env.state());
    store
        .isolated_names("session/requests")
        .unwrap()
        .into_iter()
        .filter_map(|name| {
            store
                .read_isolated(&format!("session/requests/{name}.json"))
                .unwrap()
        })
        .collect()
}

/// `ovenspring status-line` run in `dir`, as Claude Code runs it: what it printed.
fn status_line(env: &Env, dir: &Path) -> String {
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
struct Session {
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
    fn start(env: &Env, dir: &Path, version: &str, capabilities: &Value) -> Session {
        let mut mcp = env.ovenspring(&["mcp"]);
        mcp.current_dir(dir);
        Session::spawn(mcp, version, capabilities)
    }

    /// As [`Session::start`], spawning `mcp`.
    fn spawn(mut mcp: Command, version: &str, capabilities: &Value) -> Session {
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

    fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    }

    /// Sends a request and returns its id without waiting for its response.
    fn request(&mut self, method: &str, params: &Value) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    /// The first message `matches` accepts, read within `WAIT`; others are kept for later.
    fn wait_for(&mut self, what: &str, matches: impl Fn(&Value) -> bool) -> Value {
        self.wait_for_within(what, WAIT, matches)
    }

    /// As [`Session::wait_for`], read within `within`.
    fn wait_for_within(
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

    fn response(&mut self, id: u64) -> Value {
        self.response_within(id, WAIT)
    }

    fn response_within(&mut self, id: u64, within: Duration) -> Value {
        self.wait_for_within(&format!("response {id}"), within, |m| {
            m["id"] == id && m.get("method").is_none()
        })
    }

    /// Sends `respond approve` on decision `id` and answers its form with `answer`; returns the
    /// call's id without waiting for its result.
    fn approve(&mut self, id: &str, answer: &Value) -> u64 {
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

    fn call(&mut self, method: &str, params: &Value) -> Value {
        let id = self.request(method, params);
        self.response(id)
    }

    /// A tool's result: whether it is an error, and its one text.
    fn tool(&mut self, name: &str, arguments: &Value) -> (bool, String) {
        let id = self.request("tools/call", &json!({"name": name, "arguments": arguments}));
        tool_outcome(&self.response(id))
    }

    /// The status resource's one content, checked against the envelope Codex decodes.
    fn status(&mut self) -> Value {
        let read = self.call("resources/read", &json!({"uri": STATUS_URI}));
        status_of(&read)
    }

    /// Whether the server sent the client a request named `method` so far.
    fn received(&mut self, method: &str) -> bool {
        self.drain();
        self.held.iter().any(|m| m["method"] == method)
    }

    /// Whether the request `id` has its response so far.
    fn answered(&mut self, id: u64) -> bool {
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
    fn close(mut self) {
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

fn tool_outcome(response: &Value) -> (bool, String) {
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
fn status_of(read: &Value) -> Value {
    let contents = read["result"]["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 1, "{read}");
    assert_eq!(contents[0]["uri"], STATUS_URI, "{read}");
    assert_eq!(contents[0]["mimeType"], "application/json", "{read}");
    let tree: Value = serde_json::from_str(contents[0]["text"].as_str().unwrap()).unwrap();
    assert!(tree.is_null() || tree.is_string(), "{read}");
    tree
}

// ---------------------------------------------------------------------------------------------
// Spawned `ovenspring mcp` / `ovenspring status-line` (step 1; no tick needed)
// ---------------------------------------------------------------------------------------------

/// Test 1. AC-094 (design AC "Status line" first bullet); the Codex provider contract (design,
/// Assumed Behaviors: entry point in one tool's `_meta`, envelope, `UiTree` = null or string).
#[test]
fn status_resource_and_status_line_show_the_waits_in_the_envelope_codex_decodes() {
    let env = Env::new();
    env.configure(ON);
    let _daemon = hold_daemon_lock(&env.state());
    let store = store(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));

    let tools = session.call("tools/list", &json!({}));
    let resources = session.call("resources/list", &json!({}));
    let idle = session.status();
    let idle_line = status_line(&env, &env.repo);
    pending_design(&store, "d1", "ACME-1");
    let one = (session.status(), status_line(&env, &env.repo));
    pending_design(&store, "d2", "ACME-2");
    let two = (session.status(), status_line(&env, &env.repo));
    let other = session.call("resources/read", &json!({"uri": "ui://ovenspring/other"}));

    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["waiting", "read_request", "respond"]);
    for tool in tools["result"]["tools"].as_array().unwrap() {
        let entry = &tool["_meta"]["openai/ui"]["entrypoints"];
        if tool["name"] == "waiting" {
            assert_eq!(
                *entry,
                json!([{"type": "statusline", "resourceUri": STATUS_URI}])
            );
        } else {
            assert!(entry.is_null(), "only `waiting` is the entry point: {tool}");
        }
    }
    assert_eq!(
        resources["result"]["resources"],
        json!([{"uri": STATUS_URI, "name": "status", "mimeType": "application/json"}])
    );
    assert_eq!((idle, idle_line.as_str()), (Value::Null, "\n"));
    assert_eq!(
        one,
        (
            json!("Oven Spring: 1 request waits for you"),
            "Oven Spring: 1 request waits for you\n".to_owned()
        )
    );
    assert_eq!(
        two,
        (
            json!("Oven Spring: 2 requests wait for you"),
            "Oven Spring: 2 requests wait for you\n".to_owned()
        )
    );
    assert_eq!(other["error"]["code"], -32002, "{other}");
    session.close();
}

/// Test 2. AC-092 (design AC "Turning it on" first and fourth bullets).
#[test]
fn with_answering_through_mcp_off_nothing_is_read_answered_or_shown_until_it_is_saved_on() {
    let env = Env::new();
    env.configure("");
    let _daemon = hold_daemon_lock(&env.state());
    let store = store(&env.state());
    let d = pending_design(&store, "d1", "ACME-1");
    let stored = || std::fs::read_to_string(env.isolated().join("decisions/d1.json")).unwrap();
    let before = stored();
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));

    let refusals = [
        session.tool("waiting", &json!({})),
        session.tool("read_request", &json!({"id": d.id})),
        session.tool("respond", &json!({"id": d.id, "response": "approve"})),
    ];
    let off = (session.status(), status_line(&env, &env.repo));

    for (is_error, text) in &refusals {
        assert!(*is_error, "{text}");
        assert!(text.contains(OFF_SETTING), "names the setting: {text}");
    }
    assert!(!session.received("elicitation/create"), "no form while off");
    assert_eq!(request_files(&env), [] as [Value; 0]);
    assert_eq!(stored(), before, "the decision is unchanged");
    assert_eq!(off, (Value::Null, "\n".to_owned()));

    let config = env.repo.join(".ovenspring/config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("{text}{ON}")).unwrap();
    let (is_error, waiting) = session.tool("waiting", &json!({}));
    let on = session.status();

    assert!(!is_error, "{waiting}");
    let listed: Vec<Value> = serde_json::from_str(&waiting).unwrap();
    assert_eq!(
        listed.iter().map(|w| w["id"].clone()).collect::<Vec<_>>(),
        [json!("d1")]
    );
    assert_eq!(on, json!("Oven Spring: 1 request waits for you"));
    session.close();
}

/// Test 3. AC-093 (design AC "One repository, never started" first bullet).
#[test]
fn without_a_running_daemon_both_show_nothing_tools_refuse_and_nothing_is_started() {
    let env = Env::new();
    env.configure(ON);
    let store = store(&env.state());
    let d = pending_design(&store, "d1", "ACME-1");
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));

    let line = status_line(&env, &env.repo);
    let status = session.status();
    let refusals = [
        session.tool("waiting", &json!({})),
        session.tool("read_request", &json!({"id": d.id})),
        session.tool("respond", &json!({"id": d.id, "response": "approve"})),
    ];
    session.close();

    assert_eq!((line.as_str(), status), ("\n", Value::Null));
    for (is_error, text) in &refusals {
        assert!(*is_error, "{text}");
        assert!(
            text.contains("Oven Spring is not running for this repository"),
            "{text}"
        );
    }
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(env.state().join("daemon.lock"))
        .unwrap();
    assert!(lock.try_lock().is_ok(), "no daemon holds the lock");
    assert!(
        !env.state().join("daemon.pid").exists(),
        "no daemon was started"
    );
    assert_eq!(request_files(&env), [] as [Value; 0]);
}

/// The daemon lock taken the way a status-line or tool probe takes it while it checks.
fn probe_lock(state: &Path) -> File {
    std::fs::create_dir_all(state).unwrap();
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(state.join("daemon.lock"))
        .unwrap();
    lock.try_lock_shared().unwrap();
    lock
}

/// Test 3, a reader probing at the same instant as another. AC-093 (design AC "One repository,
/// never started" first bullet); status lines poll every second, so their probes overlap.
#[test]
fn a_reader_probing_while_another_probes_still_sees_no_daemon() {
    let env = Env::new();
    env.configure(ON);
    pending_design(&store(&env.state()), "d1", "ACME-1");
    let _other_probe = probe_lock(&env.state());

    let line = status_line(&env, &env.repo);

    assert_eq!(line, "\n");
}

/// Test 4. AC-093 (design AC second bullet: repository from `git rev-parse --show-toplevel`).
#[test]
fn a_server_started_in_one_repository_shows_only_that_repositorys_waits() {
    let a = Env::new();
    let b = Env::new();
    a.configure(ON);
    b.configure(ON);
    // Both repositories keep their state under one state home, as on one machine.
    let base = a.state_base();
    let b_state = ovenspring_store::state_dir_in(&base, &b.repo);
    let _a_daemon = hold_daemon_lock(&a.state());
    let _b_daemon = hold_daemon_lock(&b_state);
    pending_design(&store(&a.state()), "a1", "ACME-1");
    let b_store = store(&b_state);
    pending_design(&b_store, "b1", "ACME-2");
    pending_design(&b_store, "b2", "ACME-3");
    let inside = b.repo.join("src/deep");
    std::fs::create_dir_all(&inside).unwrap();
    let in_b = |args: &[&str]| {
        let mut cmd = b.ovenspring(args);
        cmd.env("OVENSPRING_STATE_HOME", &base).current_dir(&inside);
        cmd
    };

    let line = in_b(&["status-line"]).output().unwrap();
    let mut session = Session::spawn(in_b(&["mcp"]), "2025-11-25", &json!({}));
    let (is_error, waiting) = session.tool("waiting", &json!({}));
    session.close();

    assert!(!is_error, "{waiting}");
    let ids: Vec<Value> = serde_json::from_str::<Vec<Value>>(&waiting)
        .unwrap()
        .into_iter()
        .map(|w| w["id"].clone())
        .collect();
    assert_eq!(ids, [json!("b1"), json!("b2")]);
    assert_eq!(
        String::from_utf8(line.stdout).unwrap(),
        "Oven Spring: 2 requests wait for you\n"
    );
}

/// Every file under `dir` with its content, to show nothing was written there.
fn files_under(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.is_file() {
                files.push((path.clone(), std::fs::read(&path).unwrap()));
            } else {
                // A FIFO: reading it would block, so only its path is compared.
                files.push((path, Vec::new()));
            }
        }
    }
    files.sort();
    files
}

/// Test 5. AC-064 (design AC "Launch isolation" first bullet).
#[test]
fn inside_a_factory_launch_ovenspring_mcp_refuses_to_start_before_reading_any_record() {
    let env = Env::new();
    env.configure(ON);
    let _daemon = hold_daemon_lock(&env.state());
    pending_design(&store(&env.state()), "d1", "ACME-1");
    // The decision record becomes a FIFO no one writes: opening it to read blocks, so a server
    // that read a record before refusing never exits, even if it discarded what it read.
    let record = env.isolated().join("decisions/d1.json");
    std::fs::remove_file(&record).unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(&record)
            .status()
            .unwrap()
            .success()
    );
    let direct = env.ovenspring(&["mcp"]);
    // The guide's Claude Code registration, through which the variable passes.
    let mut through_sh = Command::new("sh");
    through_sh.arg("-c").arg(format!(
        "cd \"{}\" && exec \"{}\" mcp",
        env.repo.display(),
        env!("CARGO_BIN_EXE_ovenspring")
    ));
    for (key, value) in direct.get_envs() {
        match value {
            Some(value) => through_sh.env(key, value),
            None => through_sh.env_remove(key),
        };
    }
    let before = (files_under(&env.state()), files_under(&env.isolated()));

    for (form, mut mcp) in [("direct", direct), ("sh -c", through_sh)] {
        let mut child = Running(
            mcp.env(
                ovenspring_store::LAUNCH_ENV,
                "20261203-000000-implement-ACME-1",
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
        );
        let mut stdin = child.0.stdin.take().unwrap();
        // The server may already have exited, closing the pipe; the outcome is in its output.
        let _ = writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                   "params": {"protocolVersion": "2025-11-25", "capabilities": {},
                              "clientInfo": {"name": "test-cli", "version": "1.0.0"}}})
        );
        drop(stdin);
        let mut status = None;
        assert!(
            support::wait_until(10, || {
                status = child.0.try_wait().unwrap();
                status.is_some()
            }),
            "{form}: ovenspring mcp did not exit (it blocks if it opened the record)"
        );
        let (mut stdout, mut stderr) = (String::new(), String::new());
        child
            .0
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut stdout)
            .unwrap();
        child
            .0
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut stderr)
            .unwrap();

        assert!(!status.unwrap().success(), "{form}: exits non-zero");
        assert_eq!(stdout, "", "{form}: initialize is not answered");
        assert!(
            stderr.contains("does not start inside a factory launch"),
            "{form}: the launch refusal, not a store error: {stderr}"
        );
    }
    assert_eq!(
        (files_under(&env.state()), files_under(&env.isolated())),
        before,
        "nothing is written under the state or isolated directory"
    );
}

/// Test 6. AC-095 reading (design AC "Read and respond" first and second bullets); AC-068
/// (Unsent decisions are waits too).
#[test]
fn waiting_and_read_request_give_what_the_slack_message_gives_and_offer_what_it_offers() {
    let env = Env::new();
    env.configure(&format!(
        r#"{ON}
[repo]
base_branch = "develop"
[review]
[held.schema]
paths = ["db/migrations/**"]
[person_reviews]
payments = "Card handling and refunds"
[app]
start = "exit 1"
ready = "http://127.0.0.1:$PORT/"
"#
    ));
    env.add_branch("develop");
    let mut steps = support::scripts::designed("ACME-125", &["schema"], &[("T1", "none")]);
    steps.insert(
        "design@ACME-125".into(),
        json!([{"change": {"path": "docs/design/ACME-125.md", "content": "# ACME-125\n"},
                "output": {"status": "completed", "documentType": "DesignDoc",
                           "path": "docs/design/ACME-125.md", "approvals": ["schema"]}},
               {"hang": true}]),
    );
    env.script_agents(&Value::Object(steps));
    let _daemon = hold_daemon_lock(&env.state());
    let stub = SlackStub::default();
    let mut d = daemon(
        &env,
        ovenspring_daemon::Services {
            github: Some(Arc::new(always_passing(&env, requiring_test()))),
            channel: stub.channel(),
            tracker: Some(support::linear(Arc::new(RecordingTracker::default()))),
            secrets: Vec::new(),
        },
    );
    d.begin_issue(&support::new_issue("ACME-125", "Add an index", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| {
            d.decisions()
                .unwrap()
                .iter()
                .any(|x| x.kind == DecisionKind::Design && x.status == DecisionStatus::Pending)
        },
    );
    let design = d.decisions().unwrap().remove(0);
    // ACME-200's pull request waits for the owner to merge it, and includes a kind a person
    // reviews; the daemon posts its ready notice on the next tick.
    let mut ready = support::new_issue("ACME-200", "Take card payments", vec![]);
    ready.flow.stage = ovenspring_core::flow::Stage::ReadyForOwner;
    ready.flow.approvals = vec![Approval::Named("payments".into())];
    ready.pr_url = Some("https://github.test/acme/storefront/pull/7".into());
    d.store()
        .write_record("issues/ACME-200.json", &ready)
        .unwrap();
    d.tick().unwrap();
    let notice = stub
        .posted()
        .into_iter()
        .find_map(|m| {
            m["text"]
                .as_str()
                .filter(|t| t.starts_with("ACME-200: "))
                .map(str::to_owned)
        })
        .unwrap();
    let merge = decision(
        "m1",
        DecisionKind::Merge,
        Some("ACME-125"),
        "Merge ACME-125?",
    );
    let mut recovery = decision(
        "r1",
        DecisionKind::Recovery,
        Some("ACME-125"),
        "Recover ACME-125?",
    );
    recovery.status = DecisionStatus::Unsent;
    recovery.message = None;
    let mut answered = decision("q1", DecisionKind::Spec, Some("ACME-125"), "Which index?");
    answered.status = DecisionStatus::Answered;
    for x in [&merge, &recovery, &answered] {
        record(d.store(), x);
    }
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));

    let (waiting_error, waiting) = session.tool("waiting", &json!({}));
    let (read_error, read) = session.tool("read_request", &json!({"id": design.id}));
    let settled = session.tool("read_request", &json!({"id": "q1"}));
    session.close();

    assert!(!waiting_error, "{waiting}");
    let listed: Vec<Value> = serde_json::from_str(&waiting).unwrap();
    let entry = |id: Value| {
        listed
            .iter()
            .find(|w| w["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("{id} in {waiting}"))
    };
    let design_link = design.message.as_ref().unwrap().permalink.clone();
    assert_eq!(
        entry(json!(design.id)),
        json!({"id": design.id, "issue": "ACME-125", "ask": "approve-design",
               "title": "Add an index", "delivered": true, "link": design_link,
               "responses": ["approve", "answer"]})
    );
    assert_eq!(
        entry(json!("m1")),
        json!({"id": "m1", "issue": "ACME-125", "ask": "approve-merge", "title": "Add an index",
               "delivered": true, "link": "https://slack.test/archives/C0123456789/pm1",
               "responses": ["approve", "hold", "preview"]})
    );
    assert_eq!(
        entry(json!("r1")),
        json!({"id": "r1", "issue": "ACME-125", "ask": "approve-recovery",
               "title": "Add an index", "delivered": false, "link": null,
               "responses": ["approve", "resolved", "cancel", "answer"]})
    );
    assert_eq!(
        entry(Value::Null),
        json!({"id": null, "issue": "ACME-200", "ask": "merge-on-github",
               "title": "Take card payments", "delivered": true,
               "link": "https://github.test/acme/storefront/pull/7", "responses": [],
               "text": format!("{notice}\nMerge it on GitHub.")})
    );
    assert!(
        notice.contains("\n- payments: Card handling and refunds"),
        "the Slack notice names the kind: {notice}"
    );
    assert_eq!(listed.len(), 4, "{waiting}");
    assert!(!read_error, "{read}");
    assert_eq!(
        serde_json::from_str::<Value>(&read).unwrap(),
        json!({"id": design.id, "title": design.title, "text": design.text,
               "documents": [{"name": "ACME-125.md", "content": "# ACME-125\n"}],
               "responses": ["approve", "answer"]})
    );
    assert!(settled.0, "{}", settled.1);
    assert!(settled.1.contains("no open request q1"), "{}", settled.1);
}

/// Test 7, the form and the read while it is open. AC-097, AC-032 (design AC "Approval" first
/// bullet); AC-094 resource latency (design AC "Status line" third bullet); design Early
/// Verification Point.
#[test]
fn the_approval_form_asks_for_one_required_boolean_and_only_an_affirmative_answer_writes_a_request()
{
    for version in ["2025-11-25", "2025-06-18"] {
        let env = Env::new();
        env.configure(ON);
        let _daemon = hold_daemon_lock(&env.state());
        let d = pending_design(&store(&env.state()), "d1", "ACME-1");
        let mut session = Session::start(&env, &env.repo, version, &json!({"elicitation": {}}));

        let call = session.request(
            "tools/call",
            &json!({"name": "respond", "arguments": {"id": d.id, "response": "approve"}}),
        );
        let form = session.wait_for("elicitation/create", |m| {
            m["method"] == "elicitation/create"
        });
        let asked = Instant::now();
        let read = session.request("resources/read", &json!({"uri": STATUS_URI}));
        let status = session.response(read);
        let read_took = asked.elapsed();
        let published_while_open = request_files(&env);
        session.send(&json!({"jsonrpc": "2.0", "id": form["id"],
                              "result": {"action": "accept", "content": {"approve": true}}}));
        let written = support::wait_until(10, || request_files(&env).len() == 1);
        let returned = session.answered(call);

        let params = &form["params"];
        assert!(params.get("mode").is_none(), "{version}: no mode: {form}");
        assert_eq!(
            params["requestedSchema"]["properties"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            ["approve"],
            "{version}: {form}"
        );
        assert_eq!(params["requestedSchema"]["type"], "object", "{version}");
        assert_eq!(
            params["requestedSchema"]["properties"]["approve"]["type"], "boolean",
            "{version}"
        );
        assert_eq!(
            params["requestedSchema"]["required"],
            json!(["approve"]),
            "{version}"
        );
        assert!(
            read_took < Duration::from_secs(1),
            "{version}: the status read while the form is open took {read_took:?}"
        );
        assert_eq!(
            status_of(&status),
            json!("Oven Spring: 1 request waits for you"),
            "{version}"
        );
        assert_eq!(
            published_while_open,
            [] as [Value; 0],
            "{version}: nothing is published while the form is unanswered"
        );
        assert!(written, "{version}: one request file");
        assert_eq!(
            request_files(&env),
            [json!({"decision": "d1", "response": "approve"})],
            "{version}"
        );
        assert!(
            !returned,
            "{version}: the call waits for the daemon's result"
        );
        session.close();
    }
}

/// Test 7, any other answer to the form. AC-097 (design AC "Approval" second bullet). A
/// declined form is proved end to end by `a_declined_approval_form_leaves_the_decision_waiting`.
#[test]
fn an_approval_form_cancelled_or_left_unchecked_writes_no_request() {
    for answer in [
        json!({"action": "cancel"}),
        json!({"action": "accept", "content": {"approve": false}}),
        json!({"action": "accept", "content": {}}),
    ] {
        let env = Env::new();
        env.configure(ON);
        let _daemon = hold_daemon_lock(&env.state());
        let d = pending_design(&store(&env.state()), "d1", "ACME-1");
        let mut session =
            Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));

        let call = session.request(
            "tools/call",
            &json!({"name": "respond", "arguments": {"id": d.id, "response": "approve"}}),
        );
        let form = session.wait_for("elicitation/create", |m| {
            m["method"] == "elicitation/create"
        });
        session.send(&json!({"jsonrpc": "2.0", "id": form["id"], "result": answer}));
        let outcome = tool_outcome(&session.response(call));
        session.close();

        assert_eq!(outcome, (true, NOTHING_APPROVED.to_owned()), "{answer}");
        assert_eq!(request_files(&env), [] as [Value; 0], "{answer}");
    }
}

/// Test 7, a client that cannot show the form, and the responses refused before any form.
/// AC-097 (design AC "Approval" second bullet); design MCP server refusals.
#[test]
fn without_form_elicitation_or_with_a_response_not_offered_nothing_is_asked_or_written() {
    let env = Env::new();
    env.configure(ON);
    let _daemon = hold_daemon_lock(&env.state());
    let d = pending_design(&store(&env.state()), "d1", "ACME-1");
    for capabilities in [json!({"elicitation": {"url": {}}}), json!({})] {
        let mut session = Session::start(&env, &env.repo, "2025-11-25", &capabilities);

        let outcome = session.tool("respond", &json!({"id": d.id, "response": "approve"}));
        let asked = session.received("elicitation/create");
        session.close();

        assert_eq!(outcome, (true, NO_FORM.to_owned()), "{capabilities}");
        assert!(!asked, "{capabilities}: no form is sent");
    }
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));

    let hold = session.tool("respond", &json!({"id": d.id, "response": "hold"}));
    let empty = session.tool(
        "respond",
        &json!({"id": d.id, "response": "answer", "text": "  "}),
    );
    session.close();

    assert!(hold.0, "hold is not offered on a design: {}", hold.1);
    assert!(empty.0, "an empty answer is refused: {}", empty.1);
    assert_eq!(request_files(&env), [] as [Value; 0]);
}

// ---------------------------------------------------------------------------------------------
// Spawned `ovenspring mcp` to the in-process daemon, one composition (steps 2-3)
// ---------------------------------------------------------------------------------------------

const OWNER: &str = "U0123456789";
const STRANGER: &str = "U0999999999";
const KEY: &str = "ACME-125";
const ACCEPT: &str = r#"{"action": "accept", "content": {"approve": true}}"#;

const MERGE_CONFIG: &str = r#"
[repo]
base_branch = "develop"
[review]
[held.schema]
paths = ["db/migrations/**"]
"#;

fn accept() -> Value {
    serde_json::from_str(ACCEPT).unwrap()
}

fn slack_services(gh: Arc<FakeGitHub>, slack: Arc<Slack<SlackStub>>) -> Services {
    Services {
        github: Some(gh),
        channel: slack,
        tracker: Some(support::linear(Arc::new(RecordingTracker::default()))),
        secrets: Vec::new(),
    }
}

/// ACME-125 adds a migration, so the gate holds its merge for the owner; answering through MCP is
/// on and `extra` is appended to the configuration.
fn held_merge(env: &Env, extra: &str) -> (Daemon, Arc<FakeGitHub>, SlackStub) {
    env.configure(&format!("{ON}{MERGE_CONFIG}{extra}"));
    env.add_branch("develop");
    let mut steps = straight(KEY);
    steps.insert(
        format!("implement@{KEY}"),
        json!([implement_run("db/migrations/0002_add_index.sql")]),
    );
    env.script_agents(&Value::Object(steps));
    let gh = Arc::new(always_passing(env, requiring_test()));
    let stub = SlackStub::default();
    let mut d = daemon(env, slack_services(gh.clone(), stub.channel()));
    d.begin_issue(&support::new_issue(KEY, "Add an index", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, KEY) == Stage::HeldForOwner && pending_merge(d).is_some(),
    );
    (d, gh, stub)
}

fn pending_merge(d: &Daemon) -> Option<DecisionRecord> {
    d.decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.kind == DecisionKind::Merge && x.status == DecisionStatus::Pending)
}

fn status_of_decision(d: &Daemon, id: &str) -> DecisionStatus {
    d.decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.id == id)
        .unwrap()
        .status
}

fn merges(gh: &FakeGitHub) -> Vec<String> {
    gh.calls()
        .into_iter()
        .filter(|c| c.starts_with("merge "))
        .collect()
}

/// The note decision `d`'s Slack message shows since it was resolved, if it was.
fn note(stub: &SlackStub, d: &DecisionRecord) -> Option<String> {
    let ts = d.message.as_ref()?.ts.clone();
    stub.calls("chat.update")
        .into_iter()
        .rfind(|u| u["ts"] == ts.as_str())
        .and_then(|u| {
            u["blocks"].as_array()?.last()?["elements"][0]["text"]
                .as_str()
                .map(str::to_owned)
        })
}

/// What the daemon posted in the thread of the message `ts`.
fn thread_posts(stub: &SlackStub, ts: &str) -> usize {
    stub.calls("chat.postMessage")
        .iter()
        .filter(|m| m["thread_ts"] == ts)
        .count()
}

/// A record in the isolated directory as stored, or null when there is none.
fn stored(env: &Env, rel: &str) -> Value {
    std::fs::read_to_string(env.isolated().join(rel))
        .map_or(Value::Null, |text| serde_json::from_str(&text).unwrap())
}

/// The ids `waiting` lists, as the spawned server returns them.
fn waiting_ids(session: &mut Session) -> Vec<Value> {
    let (is_error, waiting) = session.tool("waiting", &json!({}));
    assert!(!is_error, "{waiting}");
    serde_json::from_str::<Vec<Value>>(&waiting)
        .unwrap()
        .into_iter()
        .map(|w| w["id"].clone())
        .collect()
}

/// Test 8. AC-097, AC-032, AC-028, AC-046, AC-096, AC-068 (design AC "Approval" third and fourth
/// bullets; "Read and respond" ninth bullet).
#[test]
fn a_merge_approved_through_mcp_is_recorded_as_through_mcp_and_the_gate_merges_that_sha() {
    let env = Env::new();
    let (mut d, gh, stub) = held_merge(&env, "");
    let _daemon = hold_daemon_lock(&env.state());
    let request = pending_merge(&d).unwrap();
    let record = d.issue(KEY).unwrap().unwrap();
    let (sha, pr) = (record.pushed_sha.unwrap(), record.flow.pr.unwrap());
    let thread = request.message.as_ref().unwrap().ts.clone();
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));

    let call = session.approve(&request.id, &accept());
    run_until(&mut d, 30, |_| {}, |_| session.answered(call));
    let outcome = tool_outcome(&session.response(call));
    let listed = waiting_ids(&mut session);
    let line = status_line(&env, &env.repo);
    let posted = thread_posts(&stub, &thread);
    d.remind_owner(jiff::Timestamp::now() + jiff::SignedDuration::from_hours(2))
        .unwrap();
    let reminded = thread_posts(&stub, &thread) - posted;
    run_until(&mut d, 60, |_| {}, |d| stage(d, KEY) == Stage::Merged);
    session.close();

    assert_eq!(outcome, (false, "Approved.".to_owned()));
    let approval = stored(&env, &format!("approvals/{}.json", request.id));
    assert_eq!(
        (&approval["via"], approval.get("user"), &approval["sha"]),
        (&json!("mcp"), None, &json!(sha)),
        "{approval}"
    );
    let answer = stored(&env, &format!("decisions/{}.json", request.id))["answer"].clone();
    assert_eq!(
        (&answer["via"], answer.get("user")),
        (&json!("mcp"), None),
        "{answer}"
    );
    assert_eq!(
        note(&stub, &request).as_deref(),
        Some("Approved through MCP.")
    );
    assert_eq!(merges(&gh), [format!("merge {pr} {sha}")]);
    assert!(!listed.contains(&json!(request.id)), "{listed:?}");
    assert_eq!(line, "\n");
    assert_eq!(reminded, 0, "no reminder for an answered request");
    let exported = download(d.store(), &Scope::Issue(KEY.into()), &[]).unwrap();
    let exported: Vec<Value> = exported
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .filter(|v| v["type"] == "approval")
        .collect();
    let mut as_stored = approval.clone();
    as_stored["type"] = json!("approval");
    assert_eq!(exported, [as_stored]);
}

/// Test 9. AC-097 (design Integration Verification Points, stdio-to-daemon second bullet).
#[test]
fn a_declined_approval_form_leaves_the_decision_waiting() {
    let env = Env::new();
    env.configure(ON);
    let _daemon = hold_daemon_lock(&env.state());
    let stub = SlackStub::default();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            stub.channel(),
        ),
    );
    let design = pending_design(d.store(), "d1", "ACME-1");
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));

    let call = session.approve(&design.id, &json!({"action": "decline"}));
    let outcome = tool_outcome(&session.response(call));
    let published = request_files(&env);
    d.tick().unwrap();
    session.close();

    assert_eq!(outcome, (true, NOTHING_APPROVED.to_owned()));
    assert_eq!(published, [] as [Value; 0]);
    assert_eq!(stored(&env, "approvals/d1.json"), Value::Null);
    assert_eq!(status_of_decision(&d, "d1"), DecisionStatus::Pending);
    assert_eq!(stub.calls("chat.update"), [] as [Value; 0]);
}

/// The fixture app: it serves only once `gate` exists, its command line carries `marker`, and
/// its `[app] setup` is `setup` when given. It waits for the gate past `READY_WAIT` and the test's
/// wait for the call's result together, so an app no one ended is still running when a test looks
/// for it.
fn gated_app(marker: &str, gate: &Path, setup: Option<&str>) -> String {
    let start = format!(
        "{} {} {marker}",
        wait_for_file(gate, 2 * READY_WAIT.as_secs()),
        support::serve("\"$OVENSPRING_DATA_DIR\"")
    );
    let setup = setup.map_or_else(String::new, |setup| {
        format!("setup = {}\n", serde_json::to_string(setup).unwrap())
    });
    format!(
        "\n[app]\nstart = {}\nready = \"http://127.0.0.1:$PORT/\"\n{setup}",
        serde_json::to_string(&start).unwrap()
    )
}

/// A shell line that waits until `file` exists, at most `secs` seconds, and fails when it never
/// does.
fn wait_for_file(file: &Path, secs: u64) -> String {
    let file = file.display();
    let tries = secs * 10;
    format!(
        "i=0; while [ ! -e '{file}' ] && [ $i -lt {tries} ]; do sleep 0.1; i=$((i+1)); done; [ -e '{file}' ] &&"
    )
}

/// How long the test watches a preview call wait while its app does not answer: longer than the
/// session server takes to pass on a result it has (`RESULT_POLL`, 200 ms).
const UNANSWERED_FOR: u64 = 2;

/// A word only this environment's preview apps carry in their command line.
fn marker(env: &Env) -> String {
    format!(
        "owner-session-preview-{}",
        env.dir
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches('.')
    )
}

/// The processes whose command line carries `marker`. `pgrep` exits 1 when none matches; any
/// other failure means the process list was not read, which proves nothing either way.
fn running_with(marker: &str) -> Vec<u32> {
    let out = Command::new("pgrep").args(["-f", marker]).output().unwrap();
    assert!(
        matches!(out.status.code(), Some(0 | 1)),
        "pgrep could not list the processes ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

fn process_group(pid: u32) -> String {
    let out = Command::new("ps")
        .args(["-o", "pgid=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Sends `respond preview` on decision `id` and waits until its request is published.
fn ask_preview(session: &mut Session, env: &Env, id: &str) -> u64 {
    let call = session.request(
        "tools/call",
        &json!({"name": "respond", "arguments": {"id": id, "response": "preview"}}),
    );
    assert!(
        support::wait_until(10, || request_files(env).len() == 1),
        "the preview request is published"
    );
    call
}

/// Test 10. AC-095 preview, AC-096 "starting a preview leaves the merge approval waiting" (design
/// AC "Read and respond" fifth and seventh bullets; finding I011); sprint purpose (no app left
/// running).
#[test]
fn a_preview_through_mcp_returns_the_local_address_once_the_app_answers_however_long_it_takes() {
    let env = Env::new();
    let marker = marker(&env);
    let gate = env.dir.path().join("gate");
    let (mut d, gh, _stub) = held_merge(&env, &gated_app(&marker, &gate, None));
    let _daemon = hold_daemon_lock(&env.state());
    let request = pending_merge(&d).unwrap();
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    let apps = env.state().join("apps").join(KEY);

    let call = ask_preview(&mut session, &env, &request.id);
    d.tick().unwrap();
    let spawned = support::wait_until(10, || apps.join("app.pid").exists());
    let port: u16 = std::fs::read_to_string(apps.join("port"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // The app runs but does not answer until the gate opens.
    let answered_while_closed = support::wait_until(UNANSWERED_FOR, || session.answered(call));
    let closed = std::net::TcpStream::connect(("127.0.0.1", port)).is_err();
    std::fs::write(&gate, "").unwrap();
    let outcome = tool_outcome(&session.response_within(call, READY_WAIT));
    let page = support::http::request(([127, 0, 0, 1], port).into(), "GET /", None);
    let pid = std::fs::read_to_string(apps.join("app.pid")).unwrap();
    let serving = running_with(&marker);
    session.close();

    assert!(spawned, "the preview's app was started");
    assert!(closed, "the app did not answer before the gate opened");
    assert!(
        !answered_while_closed,
        "the call waits while the app does not answer"
    );
    assert_eq!(
        outcome,
        (false, format!("{KEY}'s preview: http://localhost:{port}"))
    );
    assert_eq!(page.status, 200, "the returned address serves the preview");
    assert_eq!(status_of_decision(&d, &request.id), DecisionStatus::Pending);
    assert_eq!(
        stored(&env, &format!("approvals/{}.json", request.id)),
        Value::Null
    );
    assert_eq!(merges(&gh), [] as [String; 0]);
    assert!(!serving.is_empty(), "the preview serves");
    for p in &serving {
        assert_eq!(
            process_group(*p),
            pid.trim(),
            "app.pid names the app's group"
        );
    }

    drop(d);
    drop(env);

    assert!(
        support::wait_until(10, || running_with(&marker).is_empty()),
        "no process of the preview outlives the environment: {:?}",
        running_with(&marker)
    );
}

/// Test 10, a preview still in its `[app] setup` when the environment's drop begins. Sprint purpose
/// (no test app server left running); Work Plan P2-T1 preview teardown.
#[test]
fn a_preview_in_its_setup_when_an_environment_drops_starts_no_app() {
    let env = Env::new();
    let marker = marker(&env);
    let root = env.dir.path();
    let (started, released, gate) = (
        root.join("setup-started"),
        root.join("setup-released"),
        root.join("gate"),
    );
    // The gate stays closed, so the app never answers: the call can end only by the drop ending
    // the app, and an app the drop missed keeps running and is seen below.
    // The setup holds the app's lock until the test releases it.
    let setup = format!(
        ": > '{}'; {} :",
        started.display(),
        wait_for_file(&released, 60)
    );
    let (mut d, _gh, _stub) = held_merge(&env, &gated_app(&marker, &gate, Some(&setup)));
    let _daemon = hold_daemon_lock(&env.state());
    let request = pending_merge(&d).unwrap();
    // On the same root, which its drop leaves in place, so an app started after it would run.
    let reopened = Env::reopen(env.dir.path());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    let apps = env.state().join("apps").join(KEY);

    let call = ask_preview(&mut session, &env, &request.id);
    d.tick().unwrap();
    let in_setup = support::wait_until(10, || started.exists());
    // A process named as the app's group while the setup still runs: the teardown ends it once it
    // has met this start, which shows the drop began before the setup was released.
    let mut stand_in = Running(
        Command::new("sleep")
            .arg("60")
            .process_group(0)
            .spawn()
            .unwrap(),
    );
    std::fs::write(apps.join("app.pid"), format!("{}\n", stand_in.0.id())).unwrap();
    let teardown = std::thread::spawn(move || drop(reopened));
    let met = support::wait_until(10, || matches!(stand_in.0.try_wait(), Ok(Some(_))));
    std::fs::write(&released, "").unwrap();
    teardown.join().unwrap();
    let outcome = tool_outcome(&session.response_within(call, READY_WAIT));
    let serving = running_with(&marker);
    session.close();

    assert!(in_setup, "the preview reached its setup");
    assert!(met, "the drop met the start while its setup ran");
    assert!(
        outcome.0
            && outcome
                .1
                .starts_with(&format!("{KEY}'s preview did not start: ")),
        "{outcome:?}"
    );
    assert_eq!(serving, [] as [u32; 0], "no app runs after the drop");
}

// ---------------------------------------------------------------------------------------------
// In-process daemon with request files written by `session::submit` (steps 2-3)
// ---------------------------------------------------------------------------------------------

/// The stage an issue waits on the owner in for a decision of `kind`.
fn waiting_stage(kind: DecisionKind) -> Stage {
    match kind {
        DecisionKind::Spec => Stage::Asking {
            step: Step::Requirements,
        },
        DecisionKind::Design => Stage::AwaitingApproval {
            of: Approve::Design,
        },
        DecisionKind::Merge => Stage::HeldForOwner,
        DecisionKind::Recovery => Stage::AwaitingRecovery {
            cause: Cause::Push,
            resume: Some(Box::new(Stage::Pushing)),
        },
        DecisionKind::Stopped => Stage::Stopped {
            cause: Cause::Push,
            resume: Some(Box::new(Stage::Pushing)),
        },
        DecisionKind::Sprint
        | DecisionKind::Review
        | DecisionKind::Prototype
        | DecisionKind::Prd => unreachable!("not asked about an issue here: {kind:?}"),
    }
}

/// A factory whose decisions in `asked`, each of its kind about its issue or, for a review, the
/// sprint, wait on the owner: delivered in Slack, with the issue or sprint waiting on them.
fn waiting_on(
    env: &Env,
    extra: &str,
    asked: &[(DecisionKind, Option<&str>)],
) -> (
    Daemon,
    SlackStub,
    Arc<Slack<SlackStub>>,
    Vec<DecisionRecord>,
) {
    env.configure(&format!("{ON}{extra}"));
    env.script_agents(&json!({}));
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        env,
        slack_services(
            Arc::new(always_passing(env, requiring_test())),
            slack.clone(),
        ),
    );
    let mut ids = Vec::new();
    for &(kind, issue) in asked {
        match issue {
            Some(key) => {
                let mut r = support::new_issue(key, "Add an index", vec![]);
                r.flow.stage = waiting_stage(kind);
                d.store()
                    .write_record(&format!("issues/{key}.json"), &r)
                    .unwrap();
            }
            None => {
                d.store()
                    .write_record("sprint.json", &review_waiting())
                    .unwrap();
            }
        }
        let id = format!("{}-{kind:?}", issue.unwrap_or("sprint")).to_lowercase();
        let mut x = decision(&id, kind, issue, "Which way?");
        x.status = DecisionStatus::Unsent;
        x.message = None;
        x.sprint = Some(support::SPRINT.into());
        record(d.store(), &x);
        ids.push(id);
    }
    d.tick().unwrap();
    let delivered: Vec<DecisionRecord> = ids
        .iter()
        .map(|id| {
            d.decisions()
                .unwrap()
                .into_iter()
                .find(|x| &x.id == id)
                .unwrap()
        })
        .collect();
    for x in &delivered {
        assert_eq!(x.status, DecisionStatus::Pending, "{} is delivered", x.id);
    }
    (d, stub, slack, delivered)
}

/// The sprint's review waiting for the owner's approval.
fn review_waiting() -> SprintState {
    SprintState {
        id: support::SPRINT.into(),
        stage: SprintStage::AwaitingReviewApproval,
        plan: None,
        review: None,
        agreements_pr: None,
        agreements_url: None,
        agreements_need_approval: false,
        agreements_pushed_at: None,
        started_at: Some("2026-11-01T09:00:00Z".into()),
        ended_at: None,
        failed: None,
        failure: None,
        resume: None,
    }
}

/// `value` with the keys that name who responded, when, and from which Slack message removed, at
/// any depth: what a response through MCP and the same one in Slack may differ in.
fn without_responder(mut value: Value) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(fields) => {
                for k in ["user", "via", "at", "id"] {
                    fields.remove(k);
                }
                // A Slack reply names the message it came from; an answer through MCP has none.
                if let Some(answer) = fields.get_mut("answer").and_then(Value::as_object_mut) {
                    answer.remove("message");
                }
                fields.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        }
    }
    strip(&mut value);
    value
}

/// What a response changed: the decision, its answer source, the issue's stage and answers or the
/// sprint's stage, and the approval. Paths are read under the environment's state directory, and
/// the decision without the Slack message each environment's stub delivered it in.
fn effects(env: &Env, d: &Daemon, x: &DecisionRecord) -> Value {
    let state = env.state();
    let answer = std::fs::read_to_string(state.join(format!("sources/answers/{}.md", x.id))).ok();
    let waits_on = match &x.issue {
        Some(key) => {
            // Once a response ended the issue, its record is read from the sprint's history.
            let r = d
                .issue(key)
                .unwrap()
                .or_else(|| history_entry(d, key))
                .unwrap();
            let answers: Vec<String> = r
                .answers
                .iter()
                .map(|a| {
                    Path::new(a)
                        .strip_prefix(&state)
                        .unwrap()
                        .display()
                        .to_string()
                })
                .collect();
            json!({"stage": r.flow.stage, "answers": answers})
        }
        None => json!({"sprint": d.sprint().unwrap().map(|s| s.stage)}),
    };
    let mut decision = stored(env, &format!("decisions/{}.json", x.id));
    let message = decision.as_object_mut().unwrap().remove("message").unwrap();
    let mut approval = stored(env, &format!("approvals/{}.json", x.id));
    if let Some(fields) = approval.as_object_mut() {
        assert_eq!(
            fields["permalink"], message["permalink"],
            "the approved message"
        );
        fields.remove("permalink");
    }
    json!({
        "decision": decision,
        "answer": answer,
        "waits_on": waits_on,
        "approval": approval,
    })
}

/// Takes the result of the session request `name` once the daemon has left it.
fn result_of(store: &Store, name: &str) -> Option<SessionResult> {
    let mut result = None;
    support::wait_until(30, || {
        result = session::take_result(store, name).unwrap();
        result.is_some()
    });
    result
}

/// Test 11. AC-096, AC-095, AC-068 (design AC "Read and respond" third, fourth and ninth bullets;
/// design Output Comparison).
#[test]
fn each_response_through_mcp_has_the_same_effect_as_the_same_response_in_slack() {
    let cases = [
        Case {
            kind: DecisionKind::Spec,
            issue: Some("ACME-1"),
            response: Response::Answer,
            done: "Answered.".to_owned(),
            // An answer's note names no responder.
            notes: ("Answered.".to_owned(), "Answered.".to_owned()),
        },
        Case::responded(DecisionKind::Design, Response::Approve, "Approved"),
        Case {
            issue: None,
            ..Case::responded(DecisionKind::Review, Response::Approve, "Sprint closed")
        },
        Case::responded(
            DecisionKind::Merge,
            Response::Hold,
            "Held for the sprint review",
        ),
        Case::responded(DecisionKind::Recovery, Response::Resolved, "Resolved"),
        Case::responded(DecisionKind::Stopped, Response::Cancel, "Issue canceled"),
    ];
    for case in &cases {
        same_effect_in_slack_and_through_mcp(case);
    }
}

/// One case of test 11: the decision of `kind` about `issue` answered with `response`, the
/// session's result saying `done` and the decision's message showing the Slack and MCP `notes`.
struct Case {
    kind: DecisionKind,
    issue: Option<&'static str>,
    response: Response,
    done: String,
    notes: (String, String),
}

impl Case {
    /// A case about ACME-1 whose result and notes say `done`, the notes with who responded: the
    /// Slack user, or through MCP.
    fn responded(kind: DecisionKind, response: Response, done: &str) -> Case {
        Case {
            kind,
            issue: Some("ACME-1"),
            response,
            done: format!("{done}."),
            notes: (
                format!("{done} by <@{OWNER}>."),
                format!("{done} through MCP."),
            ),
        }
    }
}

/// The Slack event giving `response` on the decision `message`.
fn slack_event(response: Response, message: &Value) -> Value {
    match response {
        Response::Answer => support::slack_stub::message(
            OWNER,
            ANSWER_TEXT,
            "1900000000.000100",
            message["ts"].as_str(),
        ),
        Response::Approve | Response::Hold | Response::Resolved | Response::Cancel => press_on(
            message,
            serde_json::to_value(response).unwrap().as_str().unwrap(),
            OWNER,
        ),
        Response::Preview => unreachable!(),
    }
}

/// `c` answered in Slack in one factory and through MCP in another.
fn same_effect_in_slack_and_through_mcp(c: &Case) {
    let case = format!("{:?} {:?}", c.kind, c.response);
    let in_slack = Env::new();
    let through_mcp = Env::new();
    let (mut slack_daemon, slack_stub, slack, asked) =
        waiting_on(&in_slack, "", &[(c.kind, c.issue)]);
    let (mut mcp_daemon, mcp_stub, _, mcp_asked) =
        waiting_on(&through_mcp, "", &[(c.kind, c.issue)]);
    let (slack_decision, mcp_decision) = (&asked[0], &mcp_asked[0]);
    let event = slack_event(c.response, &slack_stub.message_of(&slack_decision.id));

    deliver(&slack, &[event]);
    slack_daemon.tick().unwrap();
    let result = if c.response == Response::Answer {
        answer_through_spawned_server(&through_mcp, &mut mcp_daemon, &mcp_decision.id)
    } else {
        let name = session::submit(
            mcp_daemon.store(),
            &SessionRequest {
                decision: mcp_decision.id.clone(),
                response: c.response,
                text: None,
            },
        )
        .unwrap();
        mcp_daemon.tick().unwrap();
        result_of(mcp_daemon.store(), &name).unwrap()
    };

    assert_eq!(
        result,
        SessionResult {
            settled: true,
            text: c.done.clone()
        },
        "{case}"
    );
    let slack_effects = effects(&in_slack, &slack_daemon, slack_decision);
    let mcp_effects = effects(&through_mcp, &mcp_daemon, mcp_decision);
    assert_eq!(
        slack_effects["decision"]["status"],
        json!("answered"),
        "{case}: {slack_effects}"
    );
    assert_eq!(
        without_responder(mcp_effects.clone()),
        without_responder(slack_effects.clone()),
        "{case}"
    );
    if c.response == Response::Answer {
        assert_answer_applied(&case, c.kind, &mcp_decision.id, &mcp_effects);
    }
    assert_responders(&case, c.response, &slack_effects, &mcp_effects);
    assert_eq!(
        (
            note(&slack_stub, slack_decision),
            note(&mcp_stub, mcp_decision)
        ),
        (Some(c.notes.0.clone()), Some(c.notes.1.clone())),
        "{case}"
    );
    let config = Config::load(&through_mcp.repo).unwrap();
    let still_waiting = session::requests(mcp_daemon.store(), &config).unwrap();
    assert!(
        still_waiting
            .iter()
            .all(|w| w.id.as_deref() != Some(mcp_decision.id.as_str())),
        "{case}: {still_waiting:?}"
    );
}

/// The submitted text is the answer source of decision `id`, and the issue, which waited on the
/// decision of `kind`, has taken that source and no longer waits.
fn assert_answer_applied(case: &str, kind: DecisionKind, id: &str, effects: &Value) {
    assert!(
        effects["answer"]
            .as_str()
            .is_some_and(|a| a.contains(ANSWER_TEXT)),
        "{case}: {effects}"
    );
    assert!(
        effects["waits_on"]["answers"]
            .as_array()
            .unwrap()
            .contains(&json!(format!("sources/answers/{id}.md"))),
        "{case}: {effects}"
    );
    assert_ne!(
        effects["waits_on"]["stage"],
        serde_json::to_value(waiting_stage(kind)).unwrap(),
        "{case}: {effects}"
    );
}

/// Each route's answer, and for an approval each route's approval record, names its responder:
/// the Slack user, or MCP. Other responses record no approval.
fn assert_responders(case: &str, response: Response, slack: &Value, mcp: &Value) {
    let mut records = vec![
        (&slack["decision"]["answer"], json!({"user": OWNER})),
        (&mcp["decision"]["answer"], json!({"via": "mcp"})),
    ];
    if response == Response::Approve {
        records.push((&slack["approval"], json!({"user": OWNER})));
        records.push((&mcp["approval"], json!({"via": "mcp"})));
    } else {
        assert_eq!(slack["approval"], Value::Null, "{case}");
    }
    for (record, responder) in records {
        assert!(record.is_object(), "{case}: {record}");
        assert_eq!(
            (record.get("user"), record.get("via")),
            (responder.get("user"), responder.get("via")),
            "{case}: {record}"
        );
    }
}

/// The text the Spec case of test 11 answers with.
const ANSWER_TEXT: &str = "Use the v2 endpoint";

/// The Spec case of test 11 through the spawned server: `respond answer` waits for the tick, a
/// status read meanwhile is answered within a second, and the call returns once applied.
fn answer_through_spawned_server(env: &Env, d: &mut Daemon, id: &str) -> SessionResult {
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(env, &env.repo, "2025-11-25", &json!({}));
    let call = session.request(
        "tools/call",
        &json!({"name": "respond", "arguments": {"id": id, "response": "answer", "text": ANSWER_TEXT}}),
    );
    assert!(support::wait_until(10, || request_files(env).len() == 1));
    let asked = Instant::now();
    let status = session.status();
    let read_took = asked.elapsed();
    let waited = !session.answered(call);
    d.tick().unwrap();
    let (is_error, text) = tool_outcome(&session.response(call));
    session.close();

    assert!(waited, "the call waits for the daemon");
    assert!(
        read_took < Duration::from_secs(1),
        "the status read while the call waits took {read_took:?}"
    );
    assert_eq!(status, json!("Oven Spring: 1 request waits for you"));
    SessionResult {
        settled: !is_error,
        text,
    }
}

/// Test 12. Design AC "Read and respond" tenth bullet; Error Handling (invalid file).
#[test]
fn a_request_the_daemon_cannot_apply_changes_nothing_and_its_result_says_why() {
    let env = Env::new();
    env.configure(ON);
    let stub = SlackStub::default();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            stub.channel(),
        ),
    );
    let mut answered = decision("q1", DecisionKind::Spec, Some("ACME-1"), "Which index?");
    answered.status = DecisionStatus::Answered;
    record(d.store(), &answered);
    pending_design(d.store(), "d1", "ACME-1");
    let before = |id: &str| stored(&env, &format!("decisions/{id}.json"));
    let (answered_before, design_before) = (before("q1"), before("d1"));
    let submit = |decision: &str, response| {
        session::submit(
            d.store(),
            &SessionRequest {
                decision: decision.into(),
                response,
                text: None,
            },
        )
        .unwrap()
    };
    let settled = submit("q1", Response::Cancel);
    let not_offered = submit("d1", Response::Hold);
    std::fs::write(
        env.isolated().join("session/requests/1-1.json"),
        "not a response",
    )
    .unwrap();

    d.tick().unwrap();
    let left = request_files(&env);
    let results = [
        session::take_result(d.store(), &settled).unwrap(),
        session::take_result(d.store(), &not_offered).unwrap(),
        session::take_result(d.store(), "1-1").unwrap(),
    ];
    d.tick().unwrap();
    let again = store(&env.state())
        .isolated_names("session/results")
        .unwrap();

    assert_eq!(
        left,
        [] as [Value; 0],
        "each request is deleted as it is taken"
    );
    assert!(
        !env.isolated().join("session/requests/1-1.json").exists(),
        "the unreadable request is deleted too"
    );
    assert_eq!(
        results,
        [
            Some(SessionResult {
                settled: false,
                text: "“Which index?” was already settled; nothing changed.".into()
            }),
            Some(SessionResult {
                settled: false,
                text: "“Approve the design?” does not take hold; nothing was done.".into()
            }),
            Some(SessionResult {
                settled: false,
                text: "Oven Spring could not read this response; nothing was done.".into()
            }),
        ]
    );
    assert_eq!(
        (before("q1"), before("d1")),
        (answered_before, design_before)
    );
    assert!(
        env.events()
            .iter()
            .any(|e| e["event"] == "session-request-invalid" && e["name"] == "1-1"),
        "the unreadable request is logged by its name"
    );
    assert_eq!(
        again,
        [] as [String; 0],
        "a second tick applies nothing again"
    );
}

/// Test 12, the order: a request leaves the queue before it is applied, so a request still queued
/// was never applied and can be taken again without applying it twice. Design Data Contracts
/// (Request and result files).
#[test]
fn a_request_that_cannot_leave_the_queue_is_not_applied() {
    let env = Env::new();
    env.configure(ON);
    let stub = SlackStub::default();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            stub.channel(),
        ),
    );
    let design = pending_design(d.store(), "d1", "ACME-1");
    session::submit(
        d.store(),
        &SessionRequest {
            decision: design.id.clone(),
            response: Response::Approve,
            text: None,
        },
    )
    .unwrap();
    // A queue whose files cannot be deleted.
    let requests = env.isolated().join("session/requests");
    std::fs::set_permissions(&requests, std::fs::Permissions::from_mode(0o555)).unwrap();

    d.tick().unwrap();
    std::fs::set_permissions(&requests, std::fs::Permissions::from_mode(0o755)).unwrap();
    let left = request_files(&env);

    assert_eq!(left.len(), 1, "the request is still queued");
    assert_eq!(status_of_decision(&d, "d1"), DecisionStatus::Pending);
    assert_eq!(stored(&env, "approvals/d1.json"), Value::Null);
}

/// Test 13. AC-092 (design AC "Turning it on" second and third bullets).
#[test]
fn a_request_reaching_the_daemon_after_the_setting_is_saved_off_is_refused() {
    for on_at_start in [true, false] {
        let env = Env::new();
        env.configure(if on_at_start { ON } else { "" });
        let stub = SlackStub::default();
        let mut d = daemon(
            &env,
            slack_services(
                Arc::new(always_passing(&env, requiring_test())),
                stub.channel(),
            ),
        );
        let design = pending_design(d.store(), "d1", "ACME-1");
        let name = session::submit(
            d.store(),
            &SessionRequest {
                decision: design.id.clone(),
                response: Response::Approve,
                text: None,
            },
        )
        .unwrap();
        // Saved off after the daemon loaded its configuration, which still says on.
        let config = env.repo.join(".ovenspring/config.toml");
        let text = std::fs::read_to_string(&config).unwrap();
        std::fs::write(&config, text.replace("mcp = true", "mcp = false")).unwrap();

        d.tick_after_config_reload().unwrap();
        let result = session::take_result(d.store(), &name).unwrap();

        assert_eq!(
            result,
            Some(SessionResult {
                settled: false,
                text: session::OFF.into()
            }),
            "on at start: {on_at_start}"
        );
        assert!(session::OFF.contains("off in Settings"));
        assert_eq!(stored(&env, "approvals/d1.json"), Value::Null);
        assert_eq!(status_of_decision(&d, "d1"), DecisionStatus::Pending);
        assert_eq!(stub.calls("chat.update"), [] as [Value; 0]);
    }
}

/// Test 14. Design AC "Read and respond" sixth bullet; System Invariant "a session preview starts
/// an app only while its merge decision is open".
#[test]
fn a_preview_whose_merge_decision_closes_before_the_preview_lock_starts_nothing() {
    let env = Env::new();
    let root = env.dir.path().canonicalize().unwrap();
    let (started, gate) = (root.join("setup-started"), root.join("gate"));
    // ACME-1's setup holds the preview lock until the test opens the gate, at most ten seconds.
    let setup = format!(
        ": > '{}'; i=0; while [ ! -e '{}' ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done",
        started.display(),
        gate.display()
    );
    let (mut d, _stub, _slack, asked) = waiting_on(
        &env,
        &format!(
            "\n[app]\nstart = \"exit 1\"\nsetup = {}\n",
            serde_json::to_string(&setup).unwrap()
        ),
        &[
            (DecisionKind::Merge, Some("ACME-1")),
            (DecisionKind::Merge, Some("ACME-2")),
        ],
    );
    for key in ["ACME-1", "ACME-2"] {
        std::fs::create_dir_all(env.state().join("worktrees").join(key)).unwrap();
    }
    let preview = |d: &Daemon, x: &DecisionRecord| {
        session::submit(
            d.store(),
            &SessionRequest {
                decision: x.id.clone(),
                response: Response::Preview,
                text: None,
            },
        )
        .unwrap()
    };
    let first = preview(&d, &asked[0]);
    d.tick().unwrap();
    assert!(
        support::wait_until(10, || started.exists()),
        "ACME-1 holds the preview lock"
    );
    let second = preview(&d, &asked[1]);
    d.tick().unwrap();
    // ACME-2's merge decision closes after its preview was dispatched while the issue and its
    // worktree go on, as a new head supersedes it: only the closed decision can refuse the start.
    let mut superseded = asked[1].clone();
    superseded.status = DecisionStatus::Superseded;
    record(d.store(), &superseded);

    std::fs::write(&gate, "").unwrap();
    let after_the_lock = result_of(d.store(), &second);
    let first_result = result_of(d.store(), &first);

    assert_eq!(
        after_the_lock,
        Some(SessionResult {
            settled: false,
            text: "ACME-2 has no work left to preview.".into()
        })
    );
    assert!(
        first_result.is_some_and(|r| !r.settled),
        "ACME-1's start ended"
    );
    assert!(!env.state().join("apps/ACME-2/app.pid").exists());
    assert_eq!(
        d.issue("ACME-2").unwrap().unwrap().flow.stage,
        Stage::HeldForOwner,
        "the issue still goes on"
    );
}

/// Test 14, a merge decision already settled when its preview request is taken.
#[test]
fn a_preview_of_a_settled_merge_decision_is_refused_and_starts_nothing() {
    let env = Env::new();
    let (mut d, _stub, _slack, asked) = waiting_on(
        &env,
        "\n[app]\nstart = \"exit 1\"\n",
        &[(DecisionKind::Merge, Some("ACME-1"))],
    );
    let mut answered = asked[0].clone();
    answered.status = DecisionStatus::Answered;
    record(d.store(), &answered);
    let name = session::submit(
        d.store(),
        &SessionRequest {
            decision: answered.id.clone(),
            response: Response::Preview,
            text: None,
        },
    )
    .unwrap();

    d.tick().unwrap();
    let result = session::take_result(d.store(), &name).unwrap();

    assert_eq!(
        result,
        Some(SessionResult {
            settled: false,
            text: "“Which way?” was already settled; nothing changed.".into()
        })
    );
    assert!(!env.state().join("apps/ACME-1").exists(), "no app started");
}

/// Test 15. AC-096 "Slack keeps working", AC-012 (design AC "Read and respond" last bullet).
#[test]
fn with_answering_through_mcp_on_slack_presses_and_replies_work_as_before() {
    let env = Env::new();
    let (mut d, stub, slack, asked) = waiting_on(
        &env,
        "",
        &[
            (DecisionKind::Design, Some("ACME-1")),
            (DecisionKind::Spec, Some("ACME-2")),
            (DecisionKind::Design, Some("ACME-3")),
        ],
    );
    let (approved, replied, pressed_by_stranger) = (&asked[0], &asked[1], &asked[2]);
    let reply_to = stub.message_of(&replied.id);

    deliver(
        &slack,
        &[
            press_on(&stub.message_of(&approved.id), "approve", OWNER),
            support::slack_stub::message(
                OWNER,
                "Use the v2 endpoint",
                "1900000000.000100",
                reply_to["ts"].as_str(),
            ),
            press_on(
                &stub.message_of(&pressed_by_stranger.id),
                "approve",
                STRANGER,
            ),
        ],
    );
    d.tick().unwrap();

    for (x, record) in [
        (
            approved,
            stored(&env, &format!("approvals/{}.json", approved.id)),
        ),
        (
            approved,
            stored(&env, &format!("decisions/{}.json", approved.id))["answer"].clone(),
        ),
        (
            replied,
            stored(&env, &format!("decisions/{}.json", replied.id))["answer"].clone(),
        ),
    ] {
        assert_eq!(
            (record.get("user"), record.get("via")),
            (Some(&json!(OWNER)), None),
            "{}: {record}",
            x.id
        );
    }
    assert_eq!(
        note(&stub, approved).as_deref(),
        Some(format!("Approved by <@{OWNER}>.").as_str())
    );
    assert_eq!(note(&stub, replied).as_deref(), Some("Answered."));
    assert_eq!(
        status_of_decision(&d, &pressed_by_stranger.id),
        DecisionStatus::Pending
    );
    assert_eq!(
        stored(&env, &format!("approvals/{}.json", pressed_by_stranger.id)),
        Value::Null
    );
}
