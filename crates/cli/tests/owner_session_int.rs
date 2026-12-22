//! The owner's coding agent session: `ovenspring mcp` and `ovenspring status-line` spawned as
//! the owner's Claude Code or Codex runs them, and the requests they write applied by the daemon's
//! tick through the same handlers a Slack press or reply uses.
//!
//! Test skeleton (GH-108). Governing design: `docs/design/owner-session-mcp-design.md`
//! (Acceptance Criteria; Test Boundaries; Verification Strategy). PRD:
//! `docs/prd/owner-decisions-in-slack-prd.md` AC-092 to AC-097, AC-032, AC-068; also
//! `docs/prd/merge-gate-prd.md` AC-028, `docs/prd/record-export-prd.md` AC-046,
//! `docs/prd/factory-recovery-prd.md` AC-064.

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
// `SettingsSection::Ways` saving only `[owner]` are unit tests beside their code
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
use std::io::{Read as _, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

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
use ovenspring_integrations::channel::DecisionKind;
use ovenspring_integrations::channel::slack::Slack;
use ovenspring_store::Store;
use serde_json::{Value, json};
use support::fake_github::FakeGitHub;
use support::owner_session::{
    STATUS_URI, Session, decision, hold_daemon_lock, pending_design, record, status_line,
    status_of, tool_outcome,
};
use support::recording::RecordingTracker;
use support::scripts::{
    always_passing, history_entry, implement_run, requiring_test, stage, straight,
};
use support::slack_stub::{SlackStub, deliver, mention, press_on};
use support::{Env, Running, daemon, run_until};

/// Slack and the session chosen.
const ON: &str = "\n[owner]\nways = [\"slack\", \"session\"]\n";
/// The session chosen, Slack not.
const SESSION_ONLY: &str = "\n[owner]\nways = [\"session\"]\n";
/// Slack chosen, the session not.
const SLACK_ONLY: &str = "\n[owner]\nways = [\"slack\"]\n";
/// What `session::OFF` reads, written out so a change to it is seen here.
const NOT_CHOSEN: &str =
    "Your coding agent session is not chosen in Settings, under Communication; nothing was done.";
const NOTHING_APPROVED: &str = "Nothing was approved.";
const NO_FORM: &str =
    "This CLI cannot show the approval form, so nothing was approved; approve in Slack.";

fn store(state: &Path) -> Store {
    Store::open(state).unwrap()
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

// ---------------------------------------------------------------------------------------------
// Spawned `ovenspring mcp` / `ovenspring status-line` (step 1; no tick needed)
// ---------------------------------------------------------------------------------------------

/// Test 1. AC-094 (design AC "Status line" first bullet); the Codex provider contract (design,
/// Assumed Behaviors: entry point in one tool's `_meta`, envelope, `UiTree` = null or string);
/// GH-142 design AC "Pausing and resuming from the session" last bullet (every tool's input
/// schema is an object).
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
    assert_eq!(
        names,
        ["waiting", "read_request", "respond", "pause", "resume"]
    );
    for tool in tools["result"]["tools"].as_array().unwrap() {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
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

/// Test 2. AC-092 (design AC "Turning it on" first and fourth bullets; GH-142 design AC "Not
/// chosen": nothing paused, resumed or shown while the factory is paused).
#[test]
fn with_answering_through_mcp_off_nothing_is_read_answered_or_shown_until_it_is_saved_on() {
    let env = Env::new();
    env.configure(SLACK_ONLY);
    env.script_agents(&json!({}));
    let _daemon = hold_daemon_lock(&env.state());
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut factory = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
        ),
    );
    deliver(&slack, &mention(OWNER, "!pause", "1800000001.000001", None));
    factory.tick().unwrap();
    let halt = || std::fs::read_to_string(env.state().join("HALT")).unwrap();
    let paused = halt();
    let store = store(&env.state());
    let d = pending_design(&store, "d1", "ACME-1");
    let stored = || std::fs::read_to_string(env.isolated().join("decisions/d1.json")).unwrap();
    let before = stored();
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));

    let refusals = [
        session.tool("waiting", &json!({})),
        session.tool("read_request", &json!({"id": d.id})),
        session.tool("respond", &json!({"id": d.id, "response": "approve"})),
        session.tool("pause", &json!({"reason": "lunch"})),
        session.tool("resume", &json!({})),
    ];
    let off = (session.status(), status_line(&env, &env.repo));

    for (is_error, text) in &refusals {
        assert!(*is_error, "{text}");
        assert_eq!(text, NOT_CHOSEN, "names the setting");
    }
    assert!(!session.received("elicitation/create"), "no form while off");
    assert_eq!(request_files(&env), [] as [Value; 0]);
    assert_eq!(stored(), before, "the decision is unchanged");
    assert_eq!(halt(), paused, "the pause is unchanged");
    assert_eq!(off, (Value::Null, "\n".to_owned()));

    let config = env.repo.join(".ovenspring/config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text.replace(SLACK_ONLY, ON)).unwrap();
    let (is_error, waiting) = session.tool("waiting", &json!({}));
    let on = session.status();

    assert!(!is_error, "{waiting}");
    let listed: Vec<Value> = serde_json::from_str(&waiting).unwrap();
    assert_eq!(
        listed.iter().map(|w| w["id"].clone()).collect::<Vec<_>>(),
        [json!("d1")]
    );
    assert_eq!(
        on,
        json!("Oven Spring: paused (resume it here) · 1 request waits for you")
    );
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
            support::wait_until(|| {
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
            channel: Some(stub.channel()),
            tracker: Some(support::linear(Arc::new(RecordingTracker::default()))),
            secrets: Vec::new(),
        },
    );
    d.begin_issue(&support::new_issue("ACME-125", "Add an index", vec![]))
        .unwrap();
    run_until(
        &mut d,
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
        let read = session.request("resources/read", &json!({"uri": STATUS_URI}));
        let status = session.response(read);
        let published_while_open = request_files(&env);
        session.send(&json!({"jsonrpc": "2.0", "id": form["id"],
                              "result": {"action": "accept", "content": {"approve": true}}}));
        let written = support::wait_until(|| request_files(&env).len() == 1);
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
            [json!({"kind": "respond", "decision": "d1", "response": "approve"})],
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
        channel: Some(slack),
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
    run_until(&mut d, |_| {}, |_| session.answered(call));
    let outcome = tool_outcome(&session.response(call));
    let listed = waiting_ids(&mut session);
    let line = status_line(&env, &env.repo);
    let posted = thread_posts(&stub, &thread);
    d.remind_owner(jiff::Timestamp::now() + jiff::SignedDuration::from_hours(2))
        .unwrap();
    let reminded = thread_posts(&stub, &thread) - posted;
    run_until(&mut d, |_| {}, |d| stage(d, KEY) == Stage::Merged);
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
/// its `[app] setup` is `setup` when given. Until the gate opens it waits as long as the test
/// process runs, so an app no one ended is still running when a test looks for it.
fn gated_app(marker: &str, gate: &Path, setup: Option<&str>) -> String {
    let start = format!(
        "{}; {} {marker}",
        support::wait_for(gate),
        support::serve("\"$OVENSPRING_DATA_DIR\"")
    );
    let setup = setup.map_or_else(String::new, |setup| {
        format!("setup = {}\n", serde_json::to_string(setup).unwrap())
    });
    format!(
        "\n[app]\nstart = {}\nready = \"http://127.0.0.1:$PORT/ready\"\n{setup}",
        serde_json::to_string(&start).unwrap()
    )
}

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
        support::wait_until(|| request_files(env).len() == 1),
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

    // Both starts serve the app but return 404 for the readiness probe. Only after the probe
    // does the test decide whether the app exits or becomes ready.
    let log = apps.join("app.log");
    let await_refused_probe = |session: &mut Session, call| {
        assert!(
            support::wait_until(|| {
                assert!(!session.answered(call), "preview answered before readiness");
                std::fs::read_to_string(&log)
                    .unwrap_or_default()
                    .contains("\"GET /ready HTTP/1.1\" 404")
            }),
            "the app received the readiness probe"
        );
    };
    let first = ask_preview(&mut session, &env, &request.id);
    d.tick().unwrap();
    assert!(support::wait_until(|| apps.join("app.pid").exists()));
    std::fs::write(&gate, "").unwrap();
    await_refused_probe(&mut session, first);
    let pid = std::fs::read_to_string(apps.join("app.pid")).unwrap();
    assert!(
        Command::new("kill")
            .args(["-TERM", pid.trim()])
            .status()
            .unwrap()
            .success()
    );
    let (failed, reason) = tool_outcome(&session.response(first));
    assert!(
        failed && reason.contains("exited before it was ready"),
        "{reason}"
    );

    std::fs::remove_file(&log).unwrap();
    let call = ask_preview(&mut session, &env, &request.id);
    d.tick().unwrap();
    await_refused_probe(&mut session, call);
    std::fs::write(apps.join("data/ready"), "ready").unwrap();
    let outcome = tool_outcome(&session.response(call));
    let port = env.ports(KEY)[0];
    let page = support::http::request(([127, 0, 0, 1], port).into(), "GET /", None);
    let pid = std::fs::read_to_string(apps.join("app.pid")).unwrap();
    let serving = running_with(&marker);
    session.close();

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
        support::wait_until(|| running_with(&marker).is_empty()),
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
        ": > '{}'; {}; :",
        started.display(),
        support::wait_for(&released)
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
    let in_setup = support::wait_until(|| started.exists());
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
    let met = support::wait_until(|| matches!(stand_in.0.try_wait(), Ok(Some(_))));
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
                let root = d.store().root().canonicalize().unwrap();
                let pool = ovenspring_daemon::app::PortPool::account().unwrap();
                let claims = pool.lock().unwrap();
                r.ports = claims
                    .reserve(&root.join(format!("issues/{key}.json")), 1)
                    .unwrap();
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
        proposed_toward: None,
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
    support::wait_until(|| {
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
            &SessionRequest::Respond {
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
/// status read meanwhile is answered before the tick, and the call returns once applied.
fn answer_through_spawned_server(env: &Env, d: &mut Daemon, id: &str) -> SessionResult {
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(env, &env.repo, "2025-11-25", &json!({}));
    let call = session.request(
        "tools/call",
        &json!({"name": "respond", "arguments": {"id": id, "response": "answer", "text": ANSWER_TEXT}}),
    );
    assert!(support::wait_until(|| request_files(env).len() == 1));
    let status = session.status();
    let waited = !session.answered(call);
    d.tick().unwrap();
    let (is_error, text) = tool_outcome(&session.response(call));
    session.close();

    assert!(waited, "the call waits for the daemon");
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
            &SessionRequest::Respond {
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
        &SessionRequest::Respond {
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

/// Test 13. AC-092 (design AC "Turning it on" second and third bullets; GH-142 design AC "Not
/// chosen" last sentence, for a pause).
#[test]
fn a_request_reaching_the_daemon_after_the_setting_is_saved_off_is_refused() {
    for on_at_start in [true, false] {
        let env = Env::new();
        env.configure(if on_at_start { ON } else { SLACK_ONLY });
        let stub = SlackStub::default();
        let mut d = daemon(
            &env,
            slack_services(
                Arc::new(always_passing(&env, requiring_test())),
                stub.channel(),
            ),
        );
        let design = pending_design(d.store(), "d1", "ACME-1");
        let names = [
            SessionRequest::Respond {
                decision: design.id.clone(),
                response: Response::Approve,
                text: None,
            },
            SessionRequest::Pause { reason: None },
        ]
        .map(|request| session::submit(d.store(), &request).unwrap());
        // Saved off after the daemon loaded its configuration, which still says on.
        let config = env.repo.join(".ovenspring/config.toml");
        let text = std::fs::read_to_string(&config).unwrap();
        std::fs::write(&config, text.replace(ON, SLACK_ONLY)).unwrap();

        d.tick_after_config_reload().unwrap();
        let results = names.map(|name| session::take_result(d.store(), &name).unwrap());

        let off = Some(SessionResult {
            settled: false,
            text: session::OFF.into(),
        });
        assert_eq!(results, [off.clone(), off], "on at start: {on_at_start}");
        assert_eq!(session::OFF, NOT_CHOSEN);
        assert_eq!(stored(&env, "approvals/d1.json"), Value::Null);
        assert_eq!(status_of_decision(&d, "d1"), DecisionStatus::Pending);
        assert_eq!(stub.calls("chat.update"), [] as [Value; 0]);
        assert!(!d.halt_file().exists(), "not paused");
        assert!(
            !env.events().iter().any(|e| e["event"] == "paused"),
            "no paused line"
        );
    }
}

/// Test 14. Design AC "Read and respond" sixth bullet; System Invariant "a session preview starts
/// an app only while its merge decision is open".
#[test]
fn a_preview_whose_merge_decision_closes_before_the_preview_lock_starts_nothing() {
    let env = Env::new();
    let root = env.dir.path().canonicalize().unwrap();
    let started = root.join("setup-started");
    let hold = tempfile::NamedTempFile::new_in(&root).unwrap();
    // ACME-1's setup holds the preview lock until the test opens the gate.
    let setup = format!(
        ": > '{}'; while [ -f '{}' ]; do kill -0 {} 2>/dev/null || exit 1; sleep 0.1; done",
        started.display(),
        hold.path().display(),
        std::process::id()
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
            &SessionRequest::Respond {
                decision: x.id.clone(),
                response: Response::Preview,
                text: None,
            },
        )
        .unwrap()
    };
    let gate = hold;
    let first = preview(&d, &asked[0]);
    d.tick().unwrap();
    assert!(
        support::wait_until(|| started.exists()),
        "ACME-1 holds the preview lock"
    );
    let second = preview(&d, &asked[1]);
    d.tick().unwrap();
    // ACME-2's merge decision closes after its preview was dispatched while the issue and its
    // worktree go on, as a new head supersedes it: only the closed decision can refuse the start.
    let mut superseded = asked[1].clone();
    superseded.status = DecisionStatus::Superseded;
    record(d.store(), &superseded);

    gate.close().unwrap();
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
        &SessionRequest::Respond {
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

// =============================================================================================
// GH-142: errors and pauses in the session, and `pause` / `resume` through MCP
// =============================================================================================
//
// Test skeleton (GH-142). Governing design: `docs/design/session-errors-and-pause-design.md`
// (Acceptance Criteria; Test Boundaries, Integration Verification Points 1-5; Verification
// Strategy, Output Comparison). PRD: `docs/prd/owner-decisions-in-slack-prd.md` AC-092, AC-094,
// AC-102, AC-103, AC-104; `docs/prd/factory-recovery-prd.md` AC-034, AC-037;
// `docs/prd/events-and-error-notices-prd.md` AC-077, AC-078; `docs/prd/install-and-set-up-prd.md`
// AC-099. Owner's words: GH-142-spec-119 (a self-pause shows with notices on or off),
// GH-142-spec-121 (any pause shows, whoever made it), GH-142-spec-122 (the same rows in every
// CLI layout).
//
// Each test below was added, with its setup and assertions, in the earliest task where its
// boundary runs: tests 16, 17 and 18 (the pause part) and the changes to tests 1, 2 and 13 with
// pause and resume from the session; tests 19, 20 and 21 with the errors part. The harness
// contract at the top of this file applies unchanged: real spawned `ovenspring mcp` /
// `ovenspring status-line`, real store, config and in-process `Daemon` ticks on the same state;
// Slack only as `SlackStub` behind the real `Slack` channel; agent CLIs only as the existing
// resilience fixtures (`support::scripts`, as `resilience_int.rs` /
// `errors_int.rs` produce a CLI-failure self-pause). Produce `paused` and error lines through the
// real daemon paths, not test-written lines. Do not call `session::status`,
// `Daemon::pause` or `pause_for_owner` in place of the spawned binary's tool call or status read.
// "Status read" below means both `status_line(&env, &env.repo)` and `session.status()`, asserted
// equal in content (command rows each end in "\n"; the resource is the rows joined by "\n" as one
// JSON string, or JSON null when there is nothing; the command prints "\n" then).
//
// Changes to existing tests in this file: tests 1, 2 and 13 carry the tool list, the refusals
// while the session is not chosen, and the late `pause` request (design AC "Pausing and resuming
// from the session" last bullet, "Not chosen"; IVP 4, 5). Test 19 reads the status with an
// error going on while the session is not chosen.
//
// Existing proof kept, not repeated: `resilience_int.rs`
// `an_owner_pauses_and_resumes_from_slack_and_hears_back_in_the_thread` keeps proving `!pause` /
// `!resume` replies, no M-08 for an owner pause, and no launch while paused; it must pass
// unchanged after `on_command` moves onto `pause_for_owner` / `resume_for_owner`.
// `errors_int.rs` keeps proving the Slack start notice text (`started_text`, now named by
// `ErrorKey::name`) and M-08 for a self-pause.
//
// Proof owned elsewhere (unit tests beside the code, design Test Boundaries "Unit"):
// `session::status_line` for each combination of parts, `OWNER_PAUSE` giving no row 2, and the
// row rule (control characters, whitespace runs, exactly 96 kept, 97 cut to 95 + "…", a multibyte
// character at the cut); `ErrorKey::name` per key; `write_errors_now` order and `[]`;
// `vocabulary.test.ts` for `paused` / `resumed` with `via: "mcp"`, with `user`, with neither.
// The tests here keep one representative case of each rule, for the wiring they add.
//
// Not provable by any lane here: what Claude Code and Codex actually render of the rows (one row
// per line, 96 of 100 columns, Codex's 2-row budget and its one-row Plan-mode layout). These are
// the design's Assumed Behaviors, confirmed from the CLIs' documentation and source; the tests
// below assert the text contract those behaviors were measured against (at most two rows, each
// at most 96 characters, fixed words within the first 96 columns).

/// What the session's `pause` says once the daemon has applied it.
const PAUSED: &str =
    "Paused. Agents already at work finish their step; nothing new starts until you resume.";
/// How M-08, the notice of a pause the factory made itself, begins.
const M08: &str = "Oven Spring paused because";

/// What a requirements step that goes through writes.
fn ok_requirements() -> Value {
    json!({"output": {"convergence": {"outcome": "o"}, "structuralScale": "medium", "decision": "proceed"}})
}

/// A factory configured with `extra`, its agents following `script`, that talks to Slack through
/// `SlackStub` while Slack is chosen and has no Slack service otherwise, as the daemon builds it.
fn pausable(env: &Env, extra: &str, script: &Value) -> (Daemon, SlackStub, Arc<Slack<SlackStub>>) {
    env.configure(extra);
    env.script_agents(script);
    let stub = SlackStub::default();
    let slack = stub.channel();
    let github = Arc::new(always_passing(env, requiring_test()));
    let services = if Config::load(&env.repo)
        .unwrap()
        .chooses(ovenspring_core::config::Way::Slack)
    {
        slack_services(github, slack.clone())
    } else {
        Services {
            github: Some(github),
            channel: None,
            tracker: Some(support::linear(Arc::new(RecordingTracker::default()))),
            secrets: Vec::new(),
        }
    };
    (daemon(env, services), stub, slack)
}

/// What the spawned server's tool `name` returned for `arguments`, ticking the daemon until the
/// call returns: it returns only once a tick has applied it.
fn applied(session: &mut Session, d: &mut Daemon, name: &str, arguments: &Value) -> (bool, String) {
    let call = session.request("tools/call", &json!({"name": name, "arguments": arguments}));
    returned(session, d, call)
}

/// What the call `call` returned, ticking the daemon until it returns.
fn returned(session: &mut Session, d: &mut Daemon, call: u64) -> (bool, String) {
    run_until(d, |_| {}, |_| session.answered(call));
    tool_outcome(&session.response(call))
}

/// Leaves the tool queued so the test can choose what the daemon sees at its next tick.
fn queued(session: &mut Session, env: &Env, name: &str, arguments: &Value) -> u64 {
    let call = session.request("tools/call", &json!({"name": name, "arguments": arguments}));
    assert!(
        support::wait_until(|| !request_files(env).is_empty()),
        "the {name} request is queued"
    );
    call
}

/// The halt file's text, none while the factory runs.
fn halt_text(env: &Env) -> Option<String> {
    std::fs::read_to_string(env.state().join("HALT")).ok()
}

/// The `event` lines recorded so far, each as who and what it says: without `at`.
fn lines_of(env: &Env, event: &str) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| e["event"] == event)
        .map(|mut e| {
            e.as_object_mut().unwrap().remove("at");
            e
        })
        .collect()
}

/// How many M-08 notices Slack received.
fn m08_posts(stub: &SlackStub) -> usize {
    stub.calls("chat.postMessage")
        .iter()
        .filter(|m| m["text"].as_str().is_some_and(|t| t.starts_with(M08)))
        .count()
}

/// Both rows of a status read, as `status-line` prints them and the resource returns them.
fn status_read(env: &Env, session: &mut Session) -> (Value, String) {
    (session.status(), status_line(env, &env.repo))
}

/// What a status read shows for `rows`: the resource's one string, and the command's lines.
fn shown(rows: &[&str]) -> (Value, String) {
    if rows.is_empty() {
        return (Value::Null, "\n".to_owned());
    }
    (json!(rows.join("\n")), format!("{}\n", rows.join("\n")))
}

/// Ticks the daemon `count` times.
fn ticks(d: &mut Daemon, count: usize) {
    for _ in 0..count {
        d.tick().unwrap();
    }
}

/// Ticks the daemon until issue `key` is launched on its requirements step.
fn starts(d: &mut Daemon, key: &str) {
    run_until(
        d,
        |_| {},
        |d| stage(d, key) == Stage::running(Step::Requirements),
    );
}

/// Test 16. AC-104, AC-034 (design AC "Pausing and resuming from the session" first three
/// bullets; Integration Verification Point 1; Output Comparison).
#[test]
fn pause_and_resume_through_mcp_have_the_same_effect_as_pause_and_resume_in_slack() {
    let hang = json!({"requirements": [{"hang": true}]});
    let env = Env::new();
    let (mut d, stub, _slack) = pausable(&env, ON, &hang);
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    // The same state, paused and resumed through Slack.
    let in_slack = Env::new();
    let (mut s, slack_stub, slack) = pausable(&in_slack, ON, &hang);

    // Queued before the tick that applies the pause, so that tick could launch it.
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    let pause = queued(&mut session, &env, "pause", &json!({"reason": "lunch"}));
    assert_eq!(halt_text(&env), None);
    let paused = returned(&mut session, &mut d, pause);
    let halt = halt_text(&env);
    ticks(&mut d, 3);
    let while_paused = stage(&d, "ACME-123");
    let resume = queued(&mut session, &env, "resume", &json!({}));
    assert_eq!(halt_text(&env).as_deref(), Some("lunch\n"));
    let resumed = returned(&mut session, &mut d, resume);
    let halt_after = halt_text(&env);
    starts(&mut d, "ACME-123");
    let posted = m08_posts(&stub);
    let (paused_lines, resumed_lines) = (lines_of(&env, "paused"), lines_of(&env, "resumed"));
    let mut pause_and_resume = |arguments: Value| {
        applied(&mut session, &mut d, "pause", &arguments);
        let reason = halt_text(&env);
        applied(&mut session, &mut d, "resume", &json!({}));
        reason
    };
    let unexplained = [
        pause_and_resume(json!({})),
        pause_and_resume(json!({"reason": "   "})),
    ];
    let with_token = pause_and_resume(json!({"reason": "lunch xoxb-1234-5678-abcdef"}));
    let token_line = lines_of(&env, "paused").pop().unwrap();
    session.close();

    s.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    deliver(
        &slack,
        &mention(OWNER, "!pause lunch", "1800000001.000001", None),
    );
    s.tick().unwrap();
    let slack_halt = halt_text(&in_slack);
    ticks(&mut s, 3);
    let slack_while_paused = stage(&s, "ACME-123");
    deliver(
        &slack,
        &mention(OWNER, "!resume", "1800000002.000001", None),
    );
    s.tick().unwrap();
    let slack_halt_after = halt_text(&in_slack);
    starts(&mut s, "ACME-123");

    assert_eq!(paused, (false, PAUSED.to_owned()));
    assert_eq!(resumed, (false, "Resumed.".to_owned()));
    assert_eq!(
        (halt.as_deref(), slack_halt.as_deref()),
        (Some("lunch\n"), Some("lunch\n"))
    );
    assert_eq!(
        (while_paused, slack_while_paused),
        (Stage::Queued, Stage::Queued),
        "nothing launches while paused, not even on the tick the pause is applied"
    );
    assert_eq!((halt_after, slack_halt_after), (None, None));
    assert_eq!(
        (posted, m08_posts(&slack_stub)),
        (0, 0),
        "an owner's pause posts no M-08"
    );
    // Field by field, only who paused differs.
    assert_eq!(
        (paused_lines, resumed_lines),
        (
            vec![json!({"event": "paused", "reason": "lunch", "via": "mcp"})],
            vec![json!({"event": "resumed", "via": "mcp"})]
        )
    );
    assert_eq!(
        (
            lines_of(&in_slack, "paused"),
            lines_of(&in_slack, "resumed")
        ),
        (
            vec![json!({"event": "paused", "reason": "lunch", "user": OWNER})],
            vec![json!({"event": "resumed"})]
        )
    );
    assert_eq!(
        unexplained,
        [
            Some("paused by the owner\n".to_owned()),
            Some("paused by the owner\n".to_owned())
        ]
    );
    let with_token = with_token.unwrap();
    assert!(
        with_token.starts_with("lunch ") && !with_token.contains("xoxb-"),
        "{with_token}"
    );
    assert_eq!(token_line["reason"], json!(with_token.trim_end()));
}

#[test]
fn queued_mcp_tools_return_the_daemons_refusal_when_the_session_is_disabled() {
    for name in ["pause", "resume"] {
        let env = Env::new();
        let (mut d, _stub, _slack) = pausable(&env, ON, &json!({}));
        let _daemon = hold_daemon_lock(&env.state());
        let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
        if name == "resume" {
            assert_eq!(
                applied(&mut session, &mut d, "pause", &json!({})),
                (false, PAUSED.into())
            );
        }
        let before = halt_text(&env);
        let events = || (lines_of(&env, "paused"), lines_of(&env, "resumed"));
        let recorded = events();
        let call = queued(&mut session, &env, name, &json!({}));
        assert_eq!(halt_text(&env), before);
        reconfigure(&env, ON, SLACK_ONLY);
        d.tick_after_config_reload().unwrap();
        assert_eq!(
            tool_outcome(&session.response(call)),
            (true, NOT_CHOSEN.into()),
            "{name}"
        );
        session.close();
        assert_eq!(halt_text(&env), before);
        assert_eq!(events(), recorded);
    }
}

/// Design: the `pause` tool's `reason` is an optional string. A supplied value that is not text
/// is refused rather than taken as no reason.
#[test]
fn pause_through_mcp_with_a_reason_that_is_not_text_is_refused_and_nothing_pauses() {
    let env = Env::new();
    let (mut d, _stub, _slack) = pausable(&env, ON, &json!({}));
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));

    let refused = session.tool("pause", &json!({"reason": 5}));
    ticks(&mut d, 1);
    session.close();

    assert_eq!(
        refused,
        (
            true,
            "`reason` must be text; the factory was not paused.".to_owned()
        )
    );
    assert_eq!(request_files(&env), [] as [Value; 0]);
    assert_eq!(halt_text(&env), None);
}

/// Test 17. AC-104, AC-103 (design AC "Pausing and resuming from the session" second bullet:
/// whether the factory paused itself, or the owner paused it from Slack; Integration Verification
/// Point 1).
#[test]
fn resume_through_mcp_resumes_a_pause_the_factory_made_itself_or_the_owner_made_in_slack() {
    // (a) The factory pauses itself for an agent CLI's failure.
    let env = Env::new();
    let (mut d, stub, _slack) = pausable(
        &env,
        ON,
        &json!({
            "requirements@ACME-123": [{"fail": "fatal"}, ok_requirements()],
            "requirements@ACME-124": [{"fail": "fatal"}],
            "codebase-analysis": [{"hang": true}],
        }),
    );
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        |_| {},
        |d| d.halt_file().exists() && m08_posts(&stub) == 1,
    );

    let resumed = applied(&mut session, &mut d, "resume", &json!({}));
    let halt_after = halt_text(&env);
    run_until(
        &mut d,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::running(Step::CodebaseAnalysis),
    );
    d.begin_issue(&support::new_issue("ACME-124", "Import", vec![]))
        .unwrap();
    run_until(&mut d, |_| {}, |d| d.halt_file().exists());
    ticks(&mut d, 3);
    session.close();

    assert_eq!(resumed, (false, "Resumed.".to_owned()));
    assert_eq!(halt_after, None);
    assert_eq!(
        lines_of(&env, "resumed"),
        [json!({"event": "resumed", "via": "mcp"})]
    );
    assert_eq!(
        m08_posts(&stub),
        2,
        "a later pause it makes itself is told again"
    );

    // (b) The owner pauses in Slack.
    let env = Env::new();
    let (mut d, _stub, slack) = pausable(&env, ON, &json!({"requirements": [{"hang": true}]}));
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    deliver(&slack, &mention(OWNER, "!pause", "1800000001.000001", None));
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    ticks(&mut d, 3);
    let while_paused = stage(&d, "ACME-123");

    let resumed = applied(&mut session, &mut d, "resume", &json!({}));
    let halt_after = halt_text(&env);
    starts(&mut d, "ACME-123");
    session.close();

    assert_eq!(while_paused, Stage::Queued);
    assert_eq!(resumed, (false, "Resumed.".to_owned()));
    assert_eq!(halt_after, None);
    assert_eq!(
        lines_of(&env, "resumed"),
        [json!({"event": "resumed", "via": "mcp"})]
    );
}

/// Test 18. AC-103, AC-037, AC-078, AC-099 (design AC "Pauses in the session" both bullets;
/// Integration Verification Point 2; GH-142-spec-119, GH-142-spec-121). Error notices are off, and
/// where the case allows, only the session is chosen and there is no Slack service.
#[test]
fn any_pause_shows_in_the_status_line_with_its_cause_and_that_it_resumes_here_until_resumed() {
    const NOTICES_OFF: &str = "\n[notices]\nerrors = false\n";
    let session_only = format!("{SESSION_ONLY}{NOTICES_OFF}");
    let both = format!("{ON}{NOTICES_OFF}");

    // (a) The factory pauses itself for an agent CLI's failure.
    let env = Env::new();
    let (mut d, _, _) = pausable(
        &env,
        &session_only,
        &json!({"requirements": [{"fail": "fatal"}, {"hang": true}]}),
    );
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(&mut d, |_| {}, |d| d.halt_file().exists());
    let (resource, command) = status_read(&env, &mut session);
    let resumed = applied(&mut session, &mut d, "resume", &json!({}));
    let after = status_read(&env, &mut session);
    session.close();

    let rows: Vec<&str> = command.lines().collect();
    assert_eq!(resource, json!(command.trim_end_matches('\n')));
    assert_eq!(rows.len(), 2, "{command}");
    assert_eq!(rows[0], "Oven Spring: paused (resume it here)");
    // The CLI's diagnostic, cut with the row at 96 characters.
    assert_eq!(
        rows[1],
        "Paused because the agent on ACME-123 (requirements) stopped with an error: Claude AI usage limi…"
    );
    assert_eq!(resumed, (false, "Resumed.".to_owned()));
    assert_eq!(after, shown(&[]));

    // (b) The owner pauses from Slack without a reason.
    let env = Env::new();
    let (mut d, _, slack) = pausable(&env, &both, &json!({}));
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    deliver(&slack, &mention(OWNER, "!pause", "1800000001.000001", None));
    d.tick().unwrap();
    let paused = status_read(&env, &mut session);
    applied(&mut session, &mut d, "resume", &json!({}));
    let after = status_read(&env, &mut session);
    session.close();

    assert_eq!(paused, shown(&["Oven Spring: paused (resume it here)"]));
    assert_eq!(after, shown(&[]));

    // (c) The owner pauses from the session.
    let env = Env::new();
    let (mut d, _, _) = pausable(&env, &session_only, &json!({}));
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    applied(&mut session, &mut d, "pause", &json!({"reason": "lunch"}));
    let paused = status_read(&env, &mut session);
    applied(&mut session, &mut d, "resume", &json!({}));
    let after = status_read(&env, &mut session);
    session.close();

    assert_eq!(
        paused,
        shown(&[
            "Oven Spring: paused (resume it here)",
            "Paused because lunch"
        ])
    );
    assert_eq!(after, shown(&[]));
}

/// Takes the bare repository behind `origin` away, so `origin` does not answer while its URL stays
/// as it is.
fn take_origin_away(env: &Env) {
    std::fs::rename(&env.origin, env.dir.path().join("origin-away.git")).unwrap();
}

fn bring_origin_back(env: &Env) {
    std::fs::rename(env.dir.path().join("origin-away.git"), &env.origin).unwrap();
}

/// Whether a line records that GitHub's error `phase` happened: its start, or its clear.
fn github_error(env: &Env, phase: &str) -> bool {
    env.events().iter().any(|e| {
        e["failure"]["key"] == "github-unreachable"
            && match phase {
                "started" => e["failure"]["start"] == true,
                _ => e["event"] == "error-cleared",
            }
    })
}

/// Replaces the file at `path` by a directory for as long as `read` runs, then puts it back.
fn unreadable_while<T>(path: &Path, read: impl FnOnce() -> T) -> T {
    let away = path.with_extension("away");
    std::fs::rename(path, &away).unwrap();
    std::fs::create_dir(path).unwrap();
    let read = read();
    std::fs::remove_dir(path).unwrap();
    std::fs::rename(&away, path).unwrap();
    read
}

/// Rewrites the repository's configuration, `from` replaced by `to`.
fn reconfigure(env: &Env, from: &str, to: &str) {
    let config = env.repo.join(".ovenspring/config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains(from), "{text}");
    std::fs::write(&config, text.replacen(from, to, 1)).unwrap();
}

/// Test 19. AC-102, AC-077, AC-078, AC-092, AC-099 (design AC "Errors in the session" all bullets,
/// "Every part" fourth bullet, "Not chosen"; Integration Verification Point 3; Output Comparison,
/// transformation pipeline). Only the session is chosen and there is no Slack service.
#[test]
fn an_error_going_on_shows_in_the_status_line_while_notices_are_on_and_goes_when_it_clears() {
    let env = Env::new();
    // A small issue goes through its steps to the push of its work to `origin`.
    let (mut d, _, _) = pausable(&env, SESSION_ONLY, &Value::Object(straight("ACME-123")));
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    let before_any_tick = status_read(&env, &mut session);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    take_origin_away(&env);
    run_until(&mut d, |_| {}, |_| github_error(&env, "started"));
    let going_on = status_read(&env, &mut session);
    let page = ovenspring_daemon::events::page(
        d.store(),
        &ovenspring_daemon::events::EventsQuery::default(),
        true,
        &[],
    )
    .unwrap();
    let on_the_page: Vec<String> = page
        .errors_now
        .iter()
        .map(|e| {
            e.key
                .name(e.tracker.unwrap_or(d.config().tracker.kind).name())
        })
        .collect();
    let without_events = unreadable_while(&env.state().join("events.jsonl"), || {
        status_read(&env, &mut session)
    });
    reconfigure(
        &env,
        SESSION_ONLY,
        &format!("{SESSION_ONLY}\n[notices]\nerrors = false\n"),
    );
    let notices_off = status_read(&env, &mut session);
    reconfigure(&env, "errors = false", "errors = true");
    reconfigure(&env, SESSION_ONLY, SLACK_ONLY);
    let not_chosen = status_read(&env, &mut session);
    reconfigure(&env, SLACK_ONLY, SESSION_ONLY);
    bring_origin_back(&env);
    run_until(&mut d, |_| {}, |_| github_error(&env, "cleared"));
    let cleared = status_read(&env, &mut session);
    session.close();

    assert_eq!(before_any_tick, shown(&[]));
    assert_eq!(
        going_on,
        shown(&["Oven Spring: 1 error going on: can't reach GitHub"])
    );
    assert_eq!(
        on_the_page,
        ["can't reach GitHub"],
        "the events page's Errors now"
    );
    assert_eq!(
        without_events, going_on,
        "a status read does not read events.jsonl"
    );
    assert_eq!(notices_off, shown(&[]));
    assert_eq!(not_chosen, shown(&[]));
    assert_eq!(
        cleared,
        shown(&[]),
        "read right after the tick that cleared it"
    );
}

/// Test 20. AC-094, AC-102, AC-103 (design AC "Every part within what the CLI shows" first two
/// bullets; Integration Verification Point 3a; Selected Design 2).
#[test]
fn every_part_fits_within_the_96_columns_and_two_rows_both_clis_show() {
    // A self-pause for Claude Code's failure with `message`, two decisions waiting, and the
    // status read after it.
    let read = |message: &str| {
        let env = Env::new();
        let (mut d, _, _) = pausable(
            &env,
            ON,
            &json!({"requirements": [{"fail": "fatal", "message": message}, {"hang": true}]}),
        );
        let _daemon = hold_daemon_lock(&env.state());
        let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
        d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
            .unwrap();
        run_until(&mut d, |_| {}, |d| d.halt_file().exists());
        let store = store(&env.state());
        pending_design(&store, "d1", "ACME-1");
        pending_design(&store, "d2", "ACME-2");
        let read = status_read(&env, &mut session);
        session.close();
        read
    };

    let representative = read("usage limit reached");
    let long = read(&format!("usage\nlimit {}", "z".repeat(290)));

    let (resource, command) = &representative;
    assert_eq!(*resource, json!(command.trim_end_matches('\n')));
    let rows: Vec<&str> = command.lines().collect();
    assert_eq!(
        rows,
        [
            "Oven Spring: paused (resume it here) · 2 requests wait for you · 1 error going on: Claude Code …",
            "Paused because the agent on ACME-123 (requirements) stopped with an error: usage limit reached",
        ]
    );
    for row in &rows {
        assert!(row.chars().count() <= 96, "{row}");
        assert!(!row.chars().any(char::is_control), "{row:?}");
    }
    let within = |row: &str, part: &str| {
        let shown: String = row.chars().take(96).collect();
        assert!(shown.contains(part), "{part} within 96 characters of {row}");
    };
    for part in [
        "paused (resume it here)",
        "2 requests wait for you",
        "1 error going on",
    ] {
        within(rows[0], part);
    }
    within(
        rows[1],
        "the agent on ACME-123 (requirements) stopped with an error: usage limit reached",
    );

    assert_eq!(
        long,
        shown(&[
            rows[0],
            "Paused because the agent on ACME-123 (requirements) stopped with an error: usage limit zzzzzzzz…",
        ])
    );
}

/// Test 21. Design AC "Every part within what the CLI shows" third bullet; Selected Design 4
/// (Integration Verification Point 3b).
#[test]
fn an_unreadable_errors_record_still_shows_the_pause_and_the_waits() {
    let env = Env::new();
    let (mut d, _, _) = pausable(&env, ON, &json!({}));
    let _daemon = hold_daemon_lock(&env.state());
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    applied(&mut session, &mut d, "pause", &json!({"reason": "lunch"}));
    pending_design(&store(&env.state()), "d1", "ACME-1");
    let record = env.state().join("errors-now.json");
    assert!(record.is_file(), "the tick wrote the record");

    let read = unreadable_while(&record, || status_read(&env, &mut session));
    session.close();

    assert_eq!(
        read,
        shown(&[
            "Oven Spring: paused (resume it here) · 1 request waits for you",
            "Paused because lunch",
        ])
    );
}
