//! How the owner talks with the factory (`[owner] ways`): the daemon, the spawned `ovenspring mcp`
//! and `ovenspring status-line`, and the error-notice records, with Slack not chosen, removed
//! while the daemon runs, or chosen through a configuration saved before the choice existed.
//!
//! Test skeleton (GH-140). Governing design: `docs/design/talk-with-the-factory-design.md`
//! (Acceptance Criteria: Running with the session only, Session gate, Settings' event; Test
//! Boundaries, Integration Verification Points; Early Verification Point). PRDs:
//! `docs/prd/install-and-set-up-prd.md` AC-098, AC-099, AC-060; `docs/prd/owner-decisions-in-slack-prd.md`
//! AC-029, AC-068, AC-092, AC-095, AC-096; `docs/prd/sprint-management-prd.md` AC-014;
//! `docs/prd/events-and-error-notices-prd.md` AC-077.
//!
//! Each test is added, with its imports, setup and assertions, in the earliest task where its
//! boundary runs: all of them after design steps 1 and 2 (Technical Dependencies and
//! Implementation Order). Test 1 is the Early Verification Point; its failure response is the
//! design's (Early Verification Point, Failure response). Those not yet runnable stay as comments.

// Harness contract for every test here (design, Test Boundaries, Mock Boundary Decisions):
// - Real: `.ovenspring/config.toml` read through `Config` (so `[owner] ways` and the legacy
//   derivation are what production reads), the store and its isolated directory, `Daemon::tick`
//   (`support::daemon` / `support::daemon_timed`), `overview::waits`, `merge_agreements`,
//   `session::requests`, the owner handlers, `events.jsonl`, `prerequisites.json`, and the
//   `ovenspring` binary (`support::Env::ovenspring`) wherever a test says "spawned".
// - "Running daemon" = the test holds `<state>/daemon.lock` and ticks an in-process `Daemon` on
//   the same state directory, as `owner_session_int.rs` does (`hold_daemon_lock`).
// - With Slack not chosen, the services hold no channel (`Services.channel: None`), exactly what
//   `services_for` builds for `connection_inputs` with `slack: None`. Do not give such a test a
//   stub channel: that proves a state production never builds (design, Risks). That production
//   builds `None` (also with a pending Slack marker and previous services holding a channel) is
//   owned by the `daemon_cmd` unit test on `connection_inputs`/`services_for`.
// - Substitutes allowed only outside the claimed boundary: Slack = `SlackStub` behind the real
//   `Slack` channel while Slack is chosen (as `owner_channel_int.rs` `slack_services`), GitHub =
//   `FakeGitHub`, the tracker = the existing recording tracker, the owner's CLI = the JSON-RPC test
//   client `owner_session_int.rs` uses (initialize, `tools/call`, answering `elicitation/create`).
// - The run leaves no process behind: each spawned `ovenspring mcp` is held in `support::Running`
//   and ended by closing its stdin; every JSON-RPC read has a deadline.
//
// Existing proof kept, updated only where it builds the configuration (design, Verification
// Strategy): `owner_session_int.rs`
// `with_answering_through_mcp_off_nothing_is_read_answered_or_shown_until_it_is_saved_on` and
// `a_request_reaching_the_daemon_after_the_setting_is_saved_off_is_refused` are rewritten
// from `[owner_session] mcp` to `[owner] ways` without the session and assert the new
// `session::OFF` text ("Your coding agent session is not chosen in Settings, under How you talk
// with the factory; nothing was done."); `with_answering_through_mcp_on_slack_presses_and_replies_work_as_before`
// proves both ways chosen with `ways = ["slack", "session"]`. Every other Slack-path
// integration test stays green with fixtures that set `owner.ways = {slack}`.
//
// Proof owned elsewhere (not repeated here): `Config::from_text`/`check_shape` cases (config.rs
// unit tests); setup save without Slack and `config_of` output (setup.rs unit tests); the `ways`
// settings section keep/add/refusal-by-part (settings.rs unit tests) and each `check_setup` step's
// `SlackPart` (slack.rs unit tests); `session::requests` agreements entry for each ask and its
// texts (session.rs unit tests); `Overview.ways` from `of_repo`, null while `Config::load` fails
// (overview.rs unit tests); `notice_state()` order and the drain's `not-due` outcome per rule
// (errors.rs unit tests); the approval-form refusal text by ways (session_cmd unit test); EventLine
// with no told line for `NotDue` (EventsView story).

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

use std::sync::Arc;
use std::sync::atomic::Ordering;

use ovenspring_core::flow::Stage;
use ovenspring_core::sprint::{SprintStage, SprintState};
use ovenspring_daemon::overview::{self, State};
use ovenspring_daemon::owner::{DecisionRecord, DecisionStatus};
use ovenspring_daemon::{Daemon, Services, prerequisites};
use ovenspring_integrations::channel::DecisionKind;
use ovenspring_store::Store;
use serde_json::{Value, json};
use support::dashboard::Dashboard;
use support::fake_github::FakeGitHub;
use support::owner_session::{
    Session, decision, hold_daemon_lock, pending_design, record, status_line, tool_outcome,
};
use support::recording::RecordingTracker;
use support::scripts::{always_passing, implement_run, requiring_test, stage, straight};
use support::slack_stub::SlackStub;
use support::{Env, daemon, run_until};

const KEY: &str = "ACME-125";
/// The session chosen, Slack not.
const SESSION_ONLY: &str = "\n[owner]\nways = [\"session\"]\n";
/// The `[slack]` table `support::CONFIG` writes, which a session-only setup never writes.
const SLACK_TABLE: &str = "[slack]\nchannel = \"C0123456789\"\nowners = [\"U0123456789\"]\n";
/// A migration is held for the owner's merge.
const HELD_SCHEMA: &str = "\n[held.schema]\npaths = [\"db/migrations/**\"]\n";
const ACCEPT: &str = r#"{"action": "accept", "content": {"approve": true}}"#;
const ONE_WAITS: &str = "Oven Spring: 1 request waits for you\n";

/// The repository configured as a session-only setup leaves it: `[owner] ways = ["session"]`, no
/// `[slack]` table, and `extra`.
fn configure_session_only(env: &Env, extra: &str) {
    env.configure(&format!("{SESSION_ONLY}{extra}"));
    let path = env.repo.join(".ovenspring/config.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let without_slack = text.replace(SLACK_TABLE, "");
    assert_ne!(text, without_slack, "the [slack] table is removed");
    std::fs::write(&path, without_slack).unwrap();
    support::commit_all(&env.repo, "Talk with the factory through the session only");
    support::git(&env.repo, &["push", "-q", "origin", "main"]);
}

/// Appends `extra` to the configuration file in place, as a Settings save changes it.
fn append_config(env: &Env, extra: &str) {
    let path = env.repo.join(".ovenspring/config.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}\n{extra}")).unwrap();
}

/// The services `services_for` builds while Slack is not chosen: no channel.
fn without_slack(github: Arc<FakeGitHub>, tracker: Arc<RecordingTracker>) -> Services {
    Services {
        github: Some(github),
        channel: None,
        tracker: Some(support::linear(tracker)),
        secrets: Vec::new(),
    }
}

fn on_slack(github: Arc<FakeGitHub>, stub: &SlackStub, tracker: Arc<RecordingTracker>) -> Services {
    Services {
        github: Some(github),
        channel: Some(stub.channel()),
        tracker: Some(support::linear(tracker)),
        secrets: Vec::new(),
    }
}

fn open_decision(d: &Daemon, kind: DecisionKind) -> Option<DecisionRecord> {
    d.decisions().unwrap().into_iter().find(|x| {
        x.kind == kind && matches!(x.status, DecisionStatus::Unsent | DecisionStatus::Pending)
    })
}

/// The lines that say the factory tried Slack: a `channel-error`, or a `told` word.
fn slack_lines(events: &[Value]) -> Vec<Value> {
    events
        .iter()
        .filter(|e| e["event"] == "channel-error" || e["event"] == "told")
        .cloned()
        .collect()
}

/// `waiting` as the spawned server returns it.
fn waiting(session: &mut Session) -> Vec<Value> {
    let (is_error, waiting) = session.tool("waiting", &json!({}));
    assert!(!is_error, "{waiting}");
    serde_json::from_str(&waiting).unwrap()
}

/// The replies posted in the thread of `ts`.
fn thread_posts(stub: &SlackStub, ts: &str) -> usize {
    stub.calls("chat.postMessage")
        .iter()
        .filter(|m| m["thread_ts"] == ts)
        .count()
}

/// Records `decision` as delivered to Slack an hour from now, to the whole second, and returns
/// when. The daemon's reminder check starts at the wall clock, so every due time of a wait
/// delivered later than now falls after it and an explicit check past one sees it due.
fn delivered_after_now(decision: &mut DecisionRecord) -> jiff::Timestamp {
    let delivered = jiff::Timestamp::from_second(
        (jiff::Timestamp::now() + jiff::SignedDuration::from_hours(1)).as_second(),
    )
    .unwrap();
    decision.message.as_mut().unwrap().ts = format!("{}.000100", delivered.as_second());
    delivered
}

/// A record in the isolated directory as stored, or null when there is none.
fn stored(env: &Env, rel: &str) -> Value {
    std::fs::read_to_string(env.isolated().join(rel))
        .map_or(Value::Null, |text| serde_json::from_str(&text).unwrap())
}

/// Test 1 (Early Verification Point).
/// Criteria: design AC "Running with the session only" items 1, 2 (decision) and 4; AC-099,
/// AC-060, AC-029, AC-095, AC-096; owner-decisions PRD scenario 5.
#[test]
fn with_only_the_session_chosen_a_decision_waits_unsent_is_approved_through_mcp_and_the_issue_continues()
 {
    // Arrange: config.toml with `[owner] ways = ["session"]`, no `[slack]` table, no Slack tokens
    // in the credentials; services with no channel; FakeGitHub; running daemon. Drive an issue
    // until it waits on an owner decision: its migration's merge, held for the owner.
    let env = Env::new();
    configure_session_only(&env, HELD_SCHEMA);
    let mut steps = straight(KEY);
    steps.insert(
        format!("implement@{KEY}"),
        json!([implement_run("db/migrations/0002_add_index.sql")]),
    );
    env.script_agents(&Value::Object(steps));
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let mut d = daemon(
        &env,
        without_slack(gh.clone(), Arc::new(RecordingTracker::default())),
    );
    let _daemon = hold_daemon_lock(&env.state());
    d.begin_issue(&support::new_issue(KEY, "Add an index", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, KEY) == Stage::HeldForOwner && open_decision(d, DecisionKind::Merge).is_some(),
    );
    let request = open_decision(&d, DecisionKind::Merge).unwrap();
    let missing = prerequisites::missing(d.store()).unwrap();
    let state = overview::of_repo(d.store(), &env.repo)
        .unwrap()
        .status
        .state;
    let line = status_line(&env, &env.repo);

    // Act: through a spawned `ovenspring mcp`, `waiting`, `read_request` on the decision, then
    // approve it with the form accepted; tick until the request is applied.
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));
    let listed = waiting(&mut session);
    let read = session.tool("read_request", &json!({"id": request.id}));
    let call = session.approve(&request.id, &serde_json::from_str(ACCEPT).unwrap());
    run_until(&mut d, 30, |_| {}, |_| session.answered(call));
    let outcome = tool_outcome(&session.response(call));
    run_until(&mut d, 60, |_| {}, |d| stage(d, KEY) == Stage::Merged);
    session.close();

    // Assert, before the answer: no Slack prerequisite, so the factory is not "Partly on hold";
    // the decision is unsent with no message; the session lists it and the status line counts it.
    assert!(
        missing
            .iter()
            .all(|m| m.setting.as_deref() != Some("slack")),
        "{missing:?}"
    );
    assert_ne!(state, State::Prerequisites);
    assert_eq!(
        (request.status, request.message.is_none()),
        (DecisionStatus::Unsent, true)
    );
    assert_eq!(
        listed.iter().map(|w| w["id"].clone()).collect::<Vec<_>>(),
        [json!(request.id)]
    );
    assert!(!read.0, "{}", read.1);
    let read: Value = serde_json::from_str(&read.1).unwrap();
    assert_eq!(
        (&read["id"], &read["title"], &read["text"]),
        (
            &json!(request.id),
            &json!(request.title),
            &json!(request.text)
        ),
        "{read}"
    );
    assert_eq!(line, ONE_WAITS);
    // After the answer: approved through MCP, resolved, and the issue went on to its merge.
    assert_eq!(outcome, (false, "Approved.".to_owned()));
    let approval = stored(&env, &format!("approvals/{}.json", request.id));
    assert_eq!(approval["via"], "mcp", "{approval}");
    let answered = d
        .decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.id == request.id)
        .unwrap();
    assert_eq!(answered.status, DecisionStatus::Answered);
    assert!(
        gh.calls().iter().any(|c| c.starts_with("merge ")),
        "the gate merged the approved pull request"
    );
    // Across every tick: nothing was attempted in Slack.
    assert_eq!(slack_lines(&env.events()), [] as [Value; 0]);
}

/// Test 2.
/// Criteria: design AC "Running with the session only" item 2 (the non-decision posts); AC-099;
/// factory-recovery PRD AC-037 (the pause still shows on the dashboard). A reminder falling due
/// needs a delivered wait, which a session-only setup never makes: test 3 owns that case.
#[test]
fn with_only_the_session_chosen_ready_pull_requests_preparations_pauses_and_waiting_tell_nothing_and_record_no_channel_error()
 {
    // Arrange: session only, no channel; an issue whose requirements step tells the owner a
    // preparation and whose pull request becomes ready to merge with `merge.by = owner`; a goal
    // whose sprint finds no issue to work on.
    let env = Env::new();
    configure_session_only(&env, "\n[merge]\nby = \"owner\"\n");
    let mut steps = straight(KEY);
    steps.insert(
        format!("prepare:requirements@{KEY}"),
        json!([{"output": {"message": "Open a Stripe account; the checkout needs its test keys.", "question": false}}]),
    );
    steps.insert(
        "sprint-plan".into(),
        json!([{"output": {"purpose": "Checkout", "key_results": ["Pay at checkout"], "issues": [],
                           "message": "No open issue serves the goal yet."}}]),
    );
    env.script_agents(&Value::Object(steps));
    let mut d = daemon(
        &env,
        without_slack(
            Arc::new(always_passing(&env, requiring_test())),
            Arc::new(RecordingTracker::default()),
        ),
    );
    let _daemon = hold_daemon_lock(&env.state());
    d.set_goal("Customers pay at checkout").unwrap();
    d.begin_issue(&support::new_issue(KEY, "Pay at checkout", vec![]))
        .unwrap();

    // Act: tick through each state: the preparation, the ready pull request and the sprint
    // waiting for issues; then a pause.
    run_until(
        &mut d,
        60,
        |_| {},
        |d| {
            stage(d, KEY) == Stage::ReadyForOwner
                && d.sprint()
                    .unwrap()
                    .is_some_and(|s| s.stage == SprintStage::WaitingForIssues)
        },
    );
    std::fs::write(d.halt_file(), "the owner paused the factory").unwrap();
    for _ in 0..3 {
        d.tick().unwrap();
    }
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    let listed = waiting(&mut session);
    session.close();

    // Assert: nothing was told or attempted in Slack; the ready pull request is still listed, with
    // its link and no id; the pause is in force and the overview shows it.
    let events = env.events();
    assert!(
        events
            .iter()
            .any(|e| e["event"] == "filed" && e["turn"] == "prepare"),
        "the preparation turn ran"
    );
    assert_eq!(slack_lines(&events), [] as [Value; 0]);
    let pr = d.issue(KEY).unwrap().unwrap().flow.pr.unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["id"], Value::Null);
    assert_eq!(listed[0]["issue"], KEY);
    assert!(
        listed[0]["link"]
            .as_str()
            .is_some_and(|l| l.ends_with(&format!("/pull/{pr}"))),
        "{listed:?}"
    );
    assert!(d.halt_file().exists());
    assert_eq!(
        overview::of_repo(d.store(), &env.repo)
            .unwrap()
            .status
            .state,
        State::Paused
    );
}

/// The sprint's review waiting for the owner's approval, with one agreements change.
fn review_waiting() -> SprintState {
    SprintState {
        id: support::SPRINT.into(),
        stage: SprintStage::AwaitingReviewApproval,
        plan: None,
        review: Some(
            serde_json::from_value(json!({
                "key_results": [{"text": "Pay at checkout", "met": true, "evidence": "ACME-120 merged"}],
                "agreements": [{"file": "common.md", "content": "# Working agreements\n- Run migrations in the e2e lane.\n"}],
                "message": "Review: the key result is met."
            }))
            .unwrap(),
        ),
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

/// The decision that asks the owner to close `review_waiting`'s review, as it is posted.
fn review_decision() -> DecisionRecord {
    DecisionRecord {
        sprint: Some(support::SPRINT.into()),
        review: review_waiting().review,
        ..decision(
            "sprint-review",
            DecisionKind::Review,
            None,
            "Approve the review?",
        )
    }
}

/// Test 3.
/// Criteria: design AC "Running with the session only" item 3, item 2 for a reminder falling due on
/// a wait delivered while Slack was chosen, and Settings' event item; AC-099; design Integration
/// Verification Points "Slack removed from a running daemon".
#[test]
fn removing_slack_from_a_running_daemon_makes_no_slack_call_on_threads_recorded_while_it_was_chosen()
 {
    // Arrange: running daemon with Slack chosen and the `SlackStub` channel; a lead conversation
    // holding a turn Slack did not confirm, and a sprint in its review with the review decision
    // delivered to Slack (message recorded).
    let env = Env::new();
    env.configure("");
    env.script_agents(&json!({}));
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let tracker = Arc::new(RecordingTracker::default());
    let stub = SlackStub::default();
    let mut d = daemon(&env, on_slack(gh.clone(), &stub, tracker.clone()));
    let _daemon = hold_daemon_lock(&env.state());
    d.store()
        .write_record("sprint.json", &review_waiting())
        .unwrap();
    let mut review = review_decision();
    let delivered = delivered_after_now(&mut review);
    record(d.store(), &review);
    let thread = "1800000000.000500";
    d.store()
        .write_isolated(
            &format!("conversations/{thread}.json"),
            &json!({
                "channel": "C0123456789", "thread": thread, "item": null, "asked": 1,
                "turns": [
                    {"who": "U0123456789", "text": "Why this order?", "at": "2026-12-04T03:00:00Z", "ts": thread},
                    {"who": "lead", "text": "The index comes first.", "at": "2026-12-04T03:01:00Z", "undelivered": true}
                ]
            }),
        )
        .unwrap();
    stub.fail("chat.postMessage", true);
    d.tick().unwrap();
    assert!(
        !stub.calls("chat.postMessage").is_empty(),
        "while chosen, Slack is tried"
    );
    stub.fail("chat.postMessage", false);
    let review_thread = review.message.as_ref().unwrap().ts.clone();
    d.remind_owner(delivered + jiff::SignedDuration::from_mins(61))
        .unwrap();
    assert_eq!(
        thread_posts(&stub, &review_thread),
        1,
        "while chosen, a due reminder replies in the review's thread"
    );

    // Act: rewrite config.toml to the session only, keeping `[slack]` (and the tokens), as a Ways
    // save does; the daemon reloads it and its services are replaced as `refresh` builds them, with
    // no channel. Tick several passes, then approve the review through the session so the working
    // agreements pull request opens.
    append_config(&env, SESSION_ONLY);
    d.reload_settings().unwrap();
    d.replace_services(without_slack(gh, tracker));
    let calls = stub.requests().len();
    let removed = env.events().len();
    for _ in 0..3 {
        d.tick().unwrap();
    }
    d.remind_owner(delivered + jiff::SignedDuration::from_mins(121))
        .unwrap();
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({"elicitation": {}}));
    let call = session.approve(&review.id, &serde_json::from_str(ACCEPT).unwrap());
    run_until(&mut d, 30, |_| {}, |_| session.answered(call));
    let outcome = tool_outcome(&session.response(call));
    session.close();
    run_until(
        &mut d,
        60,
        |_| {},
        |_| env.events().iter().any(|e| e["event"] == "agreements-pr"),
    );
    for _ in 0..3 {
        d.tick().unwrap();
    }

    // Assert: no Slack call after the services were replaced, the next reminder due included, and
    // no `channel-error` or reminder; the turn is still saved undelivered; the reload is recorded with exactly the change of ways.
    assert_eq!(outcome, (false, "Sprint closed.".to_owned()));
    assert_eq!(
        stub.requests().len(),
        calls,
        "no Slack call after the removal"
    );
    let events = env.events();
    let after: Vec<Value> = events[removed..]
        .iter()
        .filter(|e| e["event"] == "channel-error")
        .cloned()
        .collect();
    assert_eq!(after, [] as [Value; 0]);
    assert!(
        !events[removed..].iter().any(|e| e["event"] == "reminded"),
        "no reminder after the removal"
    );
    let conversation = stored(&env, &format!("conversations/{thread}.json"));
    assert_eq!(
        conversation["turns"][1]["undelivered"], true,
        "{conversation}"
    );
    let reloaded: Vec<Value> = events
        .iter()
        .filter(|e| e["event"] == "config-reloaded")
        .map(|e| e["changes"].clone())
        .collect();
    assert_eq!(reloaded, [json!([{"setting": "owner.ways"}])]);
}

/// Test 4.
/// Criteria: design AC "Running with the session only" item 5; AC-014, AC-029, AC-068, AC-099.
/// "Whatever the ways": Slack is chosen too, since only a channel lets the reminder pass reach the
/// sprint review thread that links the pull request; without one it returns before any wait.
#[test]
fn the_working_agreements_pull_request_waiting_on_the_owner_is_listed_by_waiting_counted_by_the_status_line_and_not_reminded()
 {
    // Arrange: both ways chosen, the `SlackStub` channel; a sprint in `ApplyingAgreements` with
    // `merge.by = owner` and a recorded `agreements_url`; its review approved in a delivered Slack
    // thread; no other wait; running daemon.
    let env = Env::new();
    env.configure("\n[owner]\nways = [\"slack\", \"session\"]\n\n[merge]\nby = \"owner\"\n");
    env.script_agents(&json!({}));
    let stub = SlackStub::default();
    let mut d = daemon(
        &env,
        on_slack(
            Arc::new(always_passing(&env, requiring_test())),
            &stub,
            Arc::new(RecordingTracker::default()),
        ),
    );
    let _daemon = hold_daemon_lock(&env.state());
    let url = "https://github.com/acme/storefront/pull/9";
    let mut applying = review_waiting();
    applying.stage = SprintStage::ApplyingAgreements;
    applying.agreements_pr = Some(9);
    applying.agreements_url = Some(url.into());
    d.store().write_record("sprint.json", &applying).unwrap();
    let mut review = decision(
        "sprint-review",
        DecisionKind::Review,
        None,
        "Approve the review?",
    );
    review.sprint = Some(support::SPRINT.into());
    review.status = DecisionStatus::Answered;
    let delivered = delivered_after_now(&mut review);
    record(d.store(), &review);
    let review_thread = review.message.as_ref().unwrap().ts.clone();

    // Act: spawned `ovenspring mcp` `waiting`, and spawned `ovenspring status-line`; tick, then
    // check the reminders past the interval since the review thread was delivered.
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));
    let listed = waiting(&mut session);
    session.close();
    let line = status_line(&env, &env.repo);
    d.tick().unwrap();
    let posted = thread_posts(&stub, &review_thread);
    d.remind_owner(delivered + jiff::SignedDuration::from_mins(61))
        .unwrap();

    // Assert: exactly the agreements pull request, with no id, its link and its text; counted by
    // the status line; no reminder in the review thread or anywhere.
    assert_eq!(
        listed,
        [json!({
            "id": null, "issue": null, "ask": "merge-on-github",
            "title": "Working agreements and knowledge", "delivered": true, "link": url,
            "responses": [],
            "text": "Merge the working agreements and knowledge on GitHub. The next sprint is proposed once they are merged."
        })]
    );
    assert_eq!(line, ONE_WAITS);
    assert_eq!(thread_posts(&stub, &review_thread), posted);
    assert!(!env.events().iter().any(|e| e["event"] == "reminded"));
}

/// Test 5.
/// Criteria: design AC "Configuration" item 1 at the session gate; AC-092; design Integration
/// Verification Points "Session not chosen … plus one legacy-file case".
#[test]
fn a_configuration_saved_before_the_choice_existed_with_answering_through_mcp_on_answers_through_the_session()
 {
    // Arrange: config.toml in today's form: `[slack]` with valid ids and
    // `[owner_session] mcp = true`, no `[owner]` table; one pending decision; running daemon.
    let env = Env::new();
    env.configure("\n[owner_session]\nmcp = true\n");
    let text = std::fs::read_to_string(env.repo.join(".ovenspring/config.toml")).unwrap();
    assert!(
        text.contains("[slack]") && !text.contains("[owner]"),
        "the file is in today's form: {text}"
    );
    let _daemon = hold_daemon_lock(&env.state());
    pending_design(&Store::open(env.state()).unwrap(), "d1", "ACME-1");
    let mut session = Session::start(&env, &env.repo, "2025-11-25", &json!({}));

    // Act: spawned `ovenspring mcp` `waiting`, and spawned `ovenspring status-line`.
    let (is_error, waiting) = session.tool("waiting", &json!({}));
    let line = status_line(&env, &env.repo);
    session.close();

    // Assert: `waiting` lists the decision (not the session-off text) and the status line counts
    // it, so the spawned processes read the legacy file as Slack and the session chosen.
    assert!(!is_error, "{waiting}");
    let listed: Vec<Value> = serde_json::from_str(&waiting).unwrap();
    assert_eq!(
        listed.iter().map(|w| w["id"].clone()).collect::<Vec<_>>(),
        [json!("d1")]
    );
    assert_eq!(line, "Oven Spring: 1 request waits for you\n");
}

/// The tracker's error lines: starts, repeats and clears, oldest first.
fn tracker_lines(env: &Env) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| e["failure"]["key"] == "tracker-unreachable" && e["event"] != "error-notice")
        .collect()
}

/// Ticks until the tracker's error has `starts` starts and `clears` clears recorded.
fn tick_until_tracker(d: &mut Daemon, env: &Env, starts: usize, clears: usize) {
    run_until(
        d,
        60,
        |_| {},
        |_| {
            let lines = tracker_lines(env);
            lines
                .iter()
                .filter(|e| e["failure"]["start"] == true)
                .count()
                == starts
                && lines
                    .iter()
                    .filter(|e| e["event"] == "error-cleared")
                    .count()
                    == clears
        },
    );
}

/// Test 6.
/// Criteria: design AC "Running with the session only" item 6; AC-077, AC-099; UI Spec Events
/// "No notice".
#[test]
fn while_slack_is_not_chosen_error_starts_and_clears_are_recorded_not_due_and_a_notice_queued_before_its_removal_is_settled_unattempted()
 {
    // Arrange (a): Slack chosen with the `SlackStub` channel; the tracker becomes unreachable and
    // its start line is recorded with `"notice": "waiting"`; before a pass drains it, the
    // configuration is changed to the session only and the services rebuilt with no channel.
    let env = Env::new();
    env.configure("");
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let tracker = Arc::new(RecordingTracker::default());
    tracker.unreachable.store(true, Ordering::SeqCst);
    let stub = SlackStub::default();
    let mut d = daemon(&env, on_slack(gh.clone(), &stub, tracker.clone()));
    d.recover().unwrap();
    tick_until_tracker(&mut d, &env, 1, 0);
    let queued = tracker_lines(&env)[0].clone();
    assert_eq!(queued["failure"]["notice"], "waiting", "{queued}");
    append_config(&env, SESSION_ONLY);
    d.reload_settings().unwrap();
    d.replace_services(without_slack(gh.clone(), tracker.clone()));
    let calls = stub.requests().len();

    // Act: tick across the error clearing, across one daemon restart, and (b) across a start and
    // a clear with `notices.errors` on and another pair with it off.
    d.tick().unwrap();
    drop(d);
    let mut d = daemon(&env, without_slack(gh.clone(), tracker.clone()));
    d.recover().unwrap();
    d.tick().unwrap();
    tracker.unreachable.store(false, Ordering::SeqCst);
    tick_until_tracker(&mut d, &env, 1, 1);
    tracker.unreachable.store(true, Ordering::SeqCst);
    tick_until_tracker(&mut d, &env, 2, 1);
    tracker.unreachable.store(false, Ordering::SeqCst);
    tick_until_tracker(&mut d, &env, 2, 2);
    append_config(&env, "[notices]\nerrors = false\n");
    tracker.unreachable.store(true, Ordering::SeqCst);
    tick_until_tracker(&mut d, &env, 3, 2);
    tracker.unreachable.store(false, Ordering::SeqCst);
    tick_until_tracker(&mut d, &env, 3, 3);
    for _ in 0..2 {
        d.tick().unwrap();
    }
    let dash = Dashboard::start(&env);
    let page = dash.get("/api/v1/events?from=0").json();

    // Assert: no notice was posted after the removal; the queued notice was settled once,
    // `not-due`; every start and clear written while Slack is not chosen is `not-due`, whatever
    // `notices.errors` says; the events endpoint gives each of them, and the queued start, no told
    // line (`notDue`).
    assert_eq!(
        stub.requests().len(),
        calls,
        "no Slack call after the removal"
    );
    let settled: Vec<Value> = env
        .events()
        .into_iter()
        .filter(|e| e["event"] == "error-notice" && e["failure"]["key"] == "tracker-unreachable")
        .map(|e| json!([e["failure"]["since"], e["phase"], e["outcome"]]))
        .collect();
    assert_eq!(
        settled,
        [json!([queued["failure"]["since"], "started", "not-due"])]
    );
    let transitions: Vec<Value> = tracker_lines(&env)
        .into_iter()
        .filter(|e| e["failure"]["start"] == true || e["event"] == "error-cleared")
        .collect();
    assert_eq!(transitions.len(), 6, "{transitions:?}");
    for line in &transitions[1..] {
        assert_eq!(line["failure"]["notice"], "not-due", "{line}");
    }
    let mut told: Vec<(String, Value)> = Vec::new();
    for line in page["lines"].as_array().unwrap() {
        let error = &line["error"];
        if error["key"] == "tracker-unreachable" && error.get("told").is_some() {
            told.push((
                line["at"].as_str().unwrap().to_owned(),
                error["told"].clone(),
            ));
        }
    }
    assert_eq!(told.len(), 6, "{page}");
    assert!(
        told.iter().all(|(_, t)| *t == json!({"state": "notDue"})),
        "{told:?}"
    );
}
