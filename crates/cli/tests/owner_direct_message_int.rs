//! The factory talking with the owner in a direct message with its Slack app, and moving what
//! waits for the owner when the place in Slack changes: the daemon with the real `Slack` adapter
//! built for a direct message (or a channel) over `SlackStub`, fed the `message.im` and
//! `block_actions` envelopes Slack sends from a `D…` conversation.
//!
//! GH-146. Governing design: `docs/design/slack-direct-message-design.md`
//! (Acceptance Criteria: In the direct message, Moving between places; Test Boundaries, Mock
//! Boundary Decisions and Integration Verification Points). UI Spec:
//! `docs/ui-spec/oven-spring-ui-spec.md` Slack Messages (M-03, M-06, M-08, M-11, M-13, M-14,
//! Commands, Moving between places). PRDs: `docs/prd/owner-decisions-in-slack-prd.md` AC-031 to
//! AC-034, AC-068, AC-108, AC-109; `docs/prd/events-and-error-notices-prd.md` AC-077.
//!

// Harness contract for every test here (design, Test Boundaries, Mock Boundary Decisions):
// - Real: `.ovenspring/config.toml` read through `Config` (`[slack] place = "direct-message"`,
//   one owner, no `channel`; or a channel), the `Slack` adapter built for
//   `Place::DirectMessage(<member>)` or `Place::Channel(<C…>)`, `Daemon::tick`
//   (`support::daemon`), the owner handlers, the store's records (decisions, `ready.json`,
//   conversations, `error-starts.json`) read from the test's temporary state directory.
// - Substitutes only outside the claimed boundary: Slack's Web API and Socket Mode = `SlackStub`
//   (`support/slack_stub.rs`): `conversations.open` answering a fixed `D…` per member,
//   per-conversation records of posts, replies, uploads and reactions, and `fail` refusing posts
//   until it is turned off. GitHub = `FakeGitHub`, the
//   tracker = `RecordingTracker`, agents = the fake agent scripts, as `owner_channel_int.rs` uses.
// - "Nothing in <place>" is asserted on `SlackStub`'s per-conversation records for that
//   conversation ID (every `chat.postMessage`, `chat.update`, `files.completeUploadExternal` and
//   `reactions.add`), not on the absence of one method.
// - "A switch" = the configuration rewritten with the new place (or member) and the daemon's
//   services rebuilt for it, as `daemon_cmd::refresh` does after a save; the services for the new
//   place are the real adapter built for that place over the same `SlackStub`.
//
// Existing proof kept unchanged (design, Output Comparison): every test in
// `owner_channel_int.rs` runs with `[slack]` written without `place` (`support/mod.rs`), which is
// the 0.7.2 configuration loading as a channel and behaving as today (AC-107).
//
// Proof owned elsewhere (not repeated here): the manifests, envelope → `Raw` parsing, the write
// guard, Preview's `block_actions` from `D…`, `attach`'s `channel_id`/`thread_ts`, and the check
// by place with its scope comparison (`crates/integrations/tests/slack_contract.rs`);
// `Config` loading and `check_slack` (config.rs unit tests); `services_for` giving `Unconnected`
// with no place while the pending marker is set, `refresh` reading the persisted marker and
// building the new place's services once it clears, and rebuilding when only the place or member
// changes (`crates/cli/src/daemon_cmd.rs` unit tests); the overview's and issue page's
// `delivered`/`link` by saved place (overview.rs unit tests, and the issue route's test in
// dashboard_int.rs); M-08's resume words by place (owner.rs unit test) and FactoryStatus' (dashboard
// stories);
// refusal keys (server setup.rs and settings.rs unit tests).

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

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use ovenspring_core::config::{Config, SlackConfig, SlackPlace, Way};
use ovenspring_core::flow::Stage;
use ovenspring_daemon::issues::IssueRecord;
use ovenspring_daemon::owner::{AnswerKind, By, DecisionRecord, DecisionStatus};
use ovenspring_daemon::session::{self, Response, SessionRequest};
use ovenspring_daemon::{Daemon, Services};
use ovenspring_integrations::channel::slack::Slack;
use ovenspring_integrations::channel::{
    Channel, DecisionKind, MessageRef, Notice, NoticeKind, Place, Unconnected,
};
use ovenspring_integrations::github::{GitHub, Permission};
use serde_json::{Map, Value, json};
use support::recording::RecordingTracker;
use support::scripts::{always_passing, implement_run, requiring_test, stage, straight};
use support::slack_stub::{
    BOT, CHANNEL, SlackStub, deliver_direct, direct_message, direct_message_of, press_on,
};
use support::{Env, QUICK, daemon, run_until};

const OWNER: &str = "U0123456789";
const STRANGER: &str = "U0999999999";

const CONFIG: &str = r#"
[repo]
base_branch = "develop"
[review]
[held.schema]
paths = ["db/migrations/**"]
"#;

/// Rewrites the configuration `env.configure` wrote to talk in the direct message with `OWNER`,
/// as a save of that place writes it: no channel, the one member.
fn choose_the_direct_message(env: &Env) {
    choose_the_direct_message_with(env, OWNER);
}

/// As [`choose_the_direct_message`], with `member`.
fn choose_the_direct_message_with(env: &Env, member: &str) {
    rewrite_config(env, |config| {
        config.slack = Some(SlackConfig {
            place: SlackPlace::DirectMessage,
            channel: None,
            owners: vec![member.into()],
        });
    });
}

/// Rewrites the configuration as a settings save writes it, changed by `change`.
fn rewrite_config(env: &Env, change: impl FnOnce(&mut Config)) {
    let mut config = Config::read(&env.repo).unwrap();
    change(&mut config);
    std::fs::write(
        env.repo.join(".ovenspring/config.toml"),
        config.to_toml().unwrap(),
    )
    .unwrap();
}

/// A switch: the configuration names the direct message with `member`, and the daemon's services
/// are rebuilt for it, `services` talking through the adapter built for that place over the same
/// Slack, as `daemon_cmd::refresh` does after the save.
fn switch_to(d: &mut Daemon, env: &Env, member: &str, services: Services) {
    choose_the_direct_message_with(env, member);
    d.reload_settings().unwrap();
    d.replace_services(services);
}

/// What a question's details, after its summary, say.
const DETAILS: &str = "## Details\nArchived orders are those older than two years.";

/// A question about no issue with its details, recorded and not yet sent.
fn unsent(id: &str) -> Value {
    json!({"id": id, "kind": "spec", "issue": null, "sha": null, "categories": [],
           "title": "Archived orders?", "text": format!("Include archived orders?\n\n{DETAILS}"),
           "status": "unsent", "answer": null, "message": null})
}

fn services_with(env: &Env, slack: Arc<dyn Channel>) -> Services {
    services_over(Arc::new(always_passing(env, requiring_test())), slack)
}

fn services_over(github: Arc<dyn GitHub>, slack: Arc<dyn Channel>) -> Services {
    Services {
        github: Some(github),
        channel: Some(slack),
        tracker: Some(support::linear(Arc::new(RecordingTracker::default()))),
        secrets: Vec::new(),
    }
}

/// The daemon over `env` configured with `CONFIG` and `extra` and the direct message with
/// `OWNER`, its agents running `script`, talking through the real adapter built for that place.
fn in_the_direct_message(
    env: &Env,
    extra: &str,
    script: Map<String, Value>,
) -> (Daemon, SlackStub, Arc<Slack<SlackStub>>) {
    env.configure(&format!("{CONFIG}{extra}"));
    env.add_branch("develop");
    choose_the_direct_message(env);
    env.script_agents(&Value::Object(script));
    let stub = SlackStub::default();
    let slack = stub.direct_message_with(OWNER);
    let d = daemon(env, services_with(env, slack.clone()));
    (d, stub, slack)
}

/// ACME-125's design asks for the owner's approval, its Design Doc written.
fn design_approval_script() -> Map<String, Value> {
    support::scripts::designed("ACME-125", &["schema"], &[("T1", "none")])
}

fn pending(d: &Daemon, kind: DecisionKind) -> Option<DecisionRecord> {
    d.decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.kind == kind && x.status == DecisionStatus::Pending)
}

fn decision(d: &Daemon, id: &str) -> DecisionRecord {
    d.decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.id == id)
        .unwrap()
}

/// Runs the daemon until ACME-125's design approval is posted.
fn design_approval_posted(d: &mut Daemon) -> DecisionRecord {
    d.begin_issue(&support::new_issue("ACME-125", "Add an index", vec![]))
        .unwrap();
    run_until(
        d,
        60,
        |_| {},
        |d| pending(d, DecisionKind::Design).is_some(),
    );
    pending(d, DecisionKind::Design).unwrap()
}

fn ticks(d: &mut Daemon, n: usize) {
    for _ in 0..n {
        d.tick().unwrap();
    }
}

/// The messages Slack accepted in the thread of `thread`.
fn in_thread(stub: &SlackStub, thread: &str) -> Vec<Value> {
    stub.posted()
        .into_iter()
        .filter(|m| m["thread_ts"] == thread)
        .collect()
}

/// The conversations Slack recorded any write in.
fn written_in(stub: &SlackStub) -> Vec<String> {
    stub.written().into_keys().collect()
}

/// How many writes Slack recorded in `conversation`.
fn writes_in(stub: &SlackStub, conversation: &str) -> usize {
    stub.written().get(conversation).map_or(0, Vec::len)
}

/// The top-level messages Slack accepted in `conversation` whose metadata names `id`.
fn posted_with(stub: &SlackStub, conversation: &str, id: &str) -> Vec<Value> {
    stub.posted()
        .into_iter()
        .filter(|m| {
            m["channel"] == conversation
                && m.get("thread_ts").is_none()
                && m["metadata"]["event_payload"]["id"] == id
        })
        .collect()
}

/// The ids the metadata of every message Slack accepted names.
fn posted_ids(stub: &SlackStub) -> Vec<String> {
    stub.posted()
        .iter()
        .filter_map(|m| {
            m["metadata"]["event_payload"]["id"]
                .as_str()
                .map(str::to_owned)
        })
        .collect()
}

/// The ready-to-merge messages the daemon keeps, by issue key.
fn ready_notices(d: &Daemon) -> Map<String, Value> {
    d.store()
        .read_isolated::<Value>("ready.json")
        .unwrap()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// When Slack took the message with this `ts`: its whole seconds.
fn sent_at(ts: &str) -> jiff::Timestamp {
    jiff::Timestamp::from_second(ts.split('.').next().unwrap().parse().unwrap()).unwrap()
}

fn remind_interval() -> jiff::SignedDuration {
    jiff::SignedDuration::try_from(QUICK.remind).unwrap()
}

/// The owner says `text` in the direct message, as message `ts`, in the thread of `thread` when
/// given.
fn say(slack: &Slack<SlackStub>, text: &str, ts: &str, thread: Option<&str>) {
    deliver_direct(slack, OWNER, &[direct_message(OWNER, text, ts, thread)]);
}

/// The one message Slack accepted in the thread of `thread`, in the direct message with `OWNER`.
fn the_reply_in(stub: &SlackStub, thread: &str) -> Value {
    let replies = in_thread(stub, thread);
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(replies[0]["channel"], direct_message_of(OWNER).as_str());
    replies[0].clone()
}

/// How many lead turns have been filed for the owner's messages.
fn conversation_turns(env: &Env) -> usize {
    env.events()
        .iter()
        .filter(|e| e["event"] == "filed" && e["step"] == "conversation")
        .count()
}

/// The decision is posted in the direct message `conversations.open` gave for `OWNER`, with its
/// buttons, and recorded there.
fn assert_posted_in_the_direct_message(stub: &SlackStub, request: &DecisionRecord) {
    let direct = direct_message_of(OWNER);
    let posted = stub.message_of(&request.id);
    assert_eq!(stub.calls("conversations.open"), [json!({"users": OWNER})]);
    assert_eq!(posted["channel"], direct.as_str());
    assert!(
        posted["blocks"].to_string().contains("\"approve\""),
        "{posted}"
    );
    let recorded = request.message.clone().unwrap();
    assert_eq!(
        (recorded.channel.as_str(), &recorded.place),
        (direct.as_str(), &Place::DirectMessage(OWNER.into()))
    );
}

// 1. Criteria: design AC In the direct message items 1, 2 and 4; AC-108, AC-034, AC-032.
#[test]
fn a_decision_commands_and_presses_work_in_the_direct_message_and_nothing_reaches_a_channel() {
    let env = Env::new();
    let (mut d, stub, slack) = in_the_direct_message(&env, "", design_approval_script());
    let halt = env.state().join("HALT");

    let request = design_approval_posted(&mut d);
    assert_posted_in_the_direct_message(&stub, &request);
    assert_eq!(written_in(&stub), [direct_message_of(OWNER)]);

    let posted = stub.message_of(&request.id);
    let ts = posted["ts"].as_str().unwrap().to_owned();
    d.remind_owner(sent_at(&ts) + remind_interval()).unwrap();
    the_reply_in(&stub, &ts);

    say(&slack, "!pause holding", "1800000001.000001", None);
    ticks(&mut d, 2);
    assert!(halt.exists(), "!pause without a mention pauses");
    let paused = the_reply_in(&stub, "1800000001.000001");
    assert!(paused["text"].as_str().unwrap().starts_with("Paused."));
    let resume = format!("<@{BOT}> !resume");
    say(&slack, &resume, "1800000002.000001", None);
    ticks(&mut d, 2);
    assert!(!halt.exists(), "a mentioned !resume resumes");
    the_reply_in(&stub, "1800000002.000001");

    deliver_direct(&slack, OWNER, &[press_on(&posted, "approve", STRANGER)]);
    ticks(&mut d, 2);
    assert_eq!(
        decision(&d, &request.id).status,
        DecisionStatus::Pending,
        "another member's press counts nothing"
    );
    deliver_direct(&slack, OWNER, &[press_on(&posted, "approve", OWNER)]);
    run_until(
        &mut d,
        30,
        |_| {},
        |d| decision(d, &request.id).answer.is_some(),
    );

    let answer = decision(&d, &request.id).answer.unwrap();
    assert_eq!(
        (answer.kind, answer.by),
        (AnswerKind::Approve, By::Slack(OWNER.into()))
    );
    assert_eq!(written_in(&stub), [direct_message_of(OWNER)]);
    assert_eq!(stub.calls("conversations.open").len(), 1);
}

/// ACME-132's requirements ask the owner a question; the lead's conversation turns answer
/// `replies` in order.
fn question_script(replies: &[&str]) -> Map<String, Value> {
    let mut script = Map::new();
    script.insert(
        "requirements@ACME-132".into(),
        json!([{"output": {
            "decision": "ask", "question": "Should the export include archived orders?",
            "structuralScale": "small", "convergence": {"outcome": "Orders export as CSV"}, "evidence": "README.md"}},
            support::scripts::requirements("ACME-132", "small")]),
    );
    script.insert("implement@ACME-132".into(), json!([{"hang": true}]));
    let turns: Vec<Value> = replies
        .iter()
        .map(|reply| json!({"output": {"reply": reply}}))
        .collect();
    script.insert("conversation".into(), Value::Array(turns));
    script
}

/// The M-08 as the daemon posts it when the factory pauses itself: its `ts`.
fn post_m08(slack: &Slack<SlackStub>) -> String {
    slack
        .post_notice(&Notice {
            kind: NoticeKind::Paused,
            issue: None,
            text: "Oven Spring paused because Claude Code failed to start.".into(),
            preview: false,
            marker: None,
            thread: None,
            origin: None,
        })
        .unwrap()
        .ts
}

// 2. Criteria: design AC In the direct message item 3; AC-108, AC-033;
//    `docs/design/owner-replies-design.md` Receiving a reply.
#[test]
fn talk_in_the_direct_message_is_routed_as_in_a_channel() {
    let env = Env::new();
    let lead_reply = "ACME-132 waits for your answer on archived orders.";
    let pause_reply = "The agent CLI failed to start; resume once it signs in again.";
    let (mut d, stub, slack) =
        in_the_direct_message(&env, "", question_script(&[lead_reply, pause_reply]));
    d.begin_issue(&support::new_issue(
        "ACME-132",
        "Export order history",
        vec![],
    ))
    .unwrap();
    run_until(
        &mut d,
        30,
        |_| {},
        |d| pending(d, DecisionKind::Spec).is_some(),
    );
    let question = pending(&d, DecisionKind::Spec).unwrap();
    let question_ts = question.message.clone().unwrap().ts;
    let top = "1800000100.000001";

    say(&slack, "What is ACME-132 waiting for?", top, None);
    run_until(&mut d, 30, |_| {}, |_| !in_thread(&stub, top).is_empty());
    assert_eq!(the_reply_in(&stub, top)["text"], lead_reply);

    // The factory pauses itself and posts M-08.
    std::fs::write(d.halt_file(), "Claude Code failed to start.\n").unwrap();
    let m08 = post_m08(&slack);
    let turns = conversation_turns(&env);
    say(&slack, "ok", "1800000101.000001", Some(&m08));
    ticks(&mut d, 5);
    assert!(
        d.halt_file().exists(),
        "a plain reply under M-08 resumes nothing"
    );
    assert_eq!(
        conversation_turns(&env),
        turns,
        "a plain reply under M-08 starts nothing"
    );
    assert_eq!(in_thread(&stub, &m08), [] as [Value; 0]);
    assert_eq!(decision(&d, &question.id).status, DecisionStatus::Pending);
    d.resume(None).unwrap();

    let reply = "Active orders only.";
    say(&slack, reply, "1800000102.000001", Some(&question_ts));
    run_until(
        &mut d,
        30,
        |_| {},
        |d| decision(d, &question.id).status == DecisionStatus::Answered,
    );
    assert_eq!(
        decision(&d, &question.id).answer.unwrap().text.as_deref(),
        Some(reply)
    );

    let mentioned = format!("<@{BOT}> why did it pause?");
    say(&slack, &mentioned, "1800000103.000001", Some(&m08));
    run_until(&mut d, 30, |_| {}, |_| !in_thread(&stub, &m08).is_empty());
    assert_eq!(conversation_turns(&env), turns + 1);
    assert_eq!(the_reply_in(&stub, &m08)["text"], pause_reply);
    assert_eq!(written_in(&stub), [direct_message_of(OWNER)]);
}

// 3. Criteria: design AC In the direct message item 5; AC-108, AC-031.
#[test]
fn preview_pressed_in_the_direct_message_answers_in_its_thread_there() {
    let env = Env::new();
    let start = format!(
        r#"printf "%s" "$PORT" > "$OVENSPRING_DATA_DIR/started"; {}"#,
        support::serve("\"$OVENSPRING_DATA_DIR\"")
    );
    let extra = format!(
        "[merge]\nby = \"owner\"\n[app]\nstart = {}\nready = \"http://127.0.0.1:$PORT/started\"\n",
        serde_json::to_string(&start).unwrap()
    );
    let (mut d, stub, slack) = in_the_direct_message(&env, &extra, straight("ACME-123"));
    let direct = direct_message_of(OWNER);
    let ready_notice = |stub: &SlackStub| {
        stub.posted().into_iter().find(|m| {
            m.get("thread_ts").is_none() && m["blocks"].to_string().contains("\"preview\"")
        })
    };
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::ReadyForOwner && ready_notice(&stub).is_some(),
    );
    let notice = ready_notice(&stub).unwrap();
    assert_eq!(notice["channel"], direct.as_str());
    let ts = notice["ts"].as_str().unwrap().to_owned();

    deliver_direct(&slack, OWNER, &[press_on(&notice, "preview", OWNER)]);
    run_until(&mut d, 30, |_| {}, |_| !in_thread(&stub, &ts).is_empty());

    let port = std::fs::read_to_string(env.state().join("apps/ACME-123/port")).unwrap();
    let port = port.trim();
    let reply = &in_thread(&stub, &ts)[0];
    assert_eq!(
        (&reply["channel"], &reply["text"]),
        (
            &json!(direct),
            &json!(format!(
                "ACME-123's preview: [http://localhost:{port}](http://localhost:{port})"
            ))
        )
    );
    assert_eq!(
        std::fs::read_to_string(env.state().join("apps/ACME-123/data/started")).unwrap(),
        port
    );
    assert_eq!(written_in(&stub), [direct]);
}

// 4. Criteria: design AC In the direct message item 6; AC-108; UI Spec M-03, M-11.
//    The design approval carries its Design Doc (`owner::documents`); a PRD approval carries its
//    PRDs through the same `attach`.
#[test]
fn a_design_approval_in_the_direct_message_carries_its_documents_in_its_thread() {
    let env = Env::new();
    let (mut d, stub, _slack) = in_the_direct_message(&env, "", design_approval_script());
    let direct = direct_message_of(OWNER);

    let request = design_approval_posted(&mut d);

    let posted = stub.message_of(&request.id);
    let shared = stub.calls("files.completeUploadExternal");
    assert_eq!(shared.len(), 1, "{shared:?}");
    assert_eq!(
        (&shared[0]["channel_id"], &shared[0]["thread_ts"]),
        (&json!(direct), &posted["ts"])
    );
    assert_eq!(
        stub.calls("files.getUploadURLExternal")[0]["filename"],
        "ACME-125.md"
    );
    assert_eq!(written_in(&stub), [direct]);
}

// 5. Criteria: design AC In the direct message item 7; AC-108, AC-077; UI Spec M-13, M-14.
#[test]
fn error_notices_start_and_clear_in_the_direct_message() {
    let env = Env::new();
    env.configure("");
    choose_the_direct_message(&env);
    env.script_agents(&Value::Object(straight("ACME-123")));
    let gh = Arc::new(support::fake_github::FakeGitHub::new(
        env.origin.clone(),
        requiring_test(),
        Box::new(|_| {
            vec![(
                "test".to_owned(),
                ovenspring_integrations::github::CheckState::Success,
            )]
        }),
    ));
    gh.unreachable.store(true, Ordering::SeqCst);
    let stub = SlackStub::default();
    let direct = direct_message_of(OWNER);
    let mut d = daemon(
        &env,
        Services {
            github: Some(gh.clone()),
            channel: Some(stub.direct_message_with(OWNER)),
            tracker: None,
            secrets: Vec::new(),
        },
    );
    d.recover().unwrap();
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    let error_messages = |stub: &SlackStub, start: &str| -> Vec<Value> {
        stub.posted()
            .into_iter()
            .filter(|m| m["text"].as_str().is_some_and(|t| t.starts_with(start)))
            .collect()
    };

    run_until(
        &mut d,
        60,
        |_| {},
        |_| !error_messages(&stub, "**Error: can't reach GitHub.**").is_empty(),
    );
    let start = error_messages(&stub, "**Error: can't reach GitHub.**").remove(0);
    assert_eq!(
        (&start["channel"], start.get("thread_ts")),
        (&json!(direct), None)
    );
    let kept = d
        .store()
        .read_isolated::<Value>("error-starts.json")
        .unwrap()
        .unwrap();
    let kept: Vec<&Value> = kept.as_object().unwrap().values().collect();
    assert_eq!(
        kept,
        [&json!({"channel": direct, "ts": start["ts"],
                 "permalink": format!("https://acme.slack.test/archives/{direct}/p{}",
                                      start["ts"].as_str().unwrap().replace('.', "")),
                 "place": {"directMessage": OWNER}})]
    );

    gh.unreachable.store(false, Ordering::SeqCst);
    run_until(
        &mut d,
        60,
        |_| {},
        |_| !error_messages(&stub, "**Cleared: GitHub answers again.**").is_empty(),
    );

    let clear = error_messages(&stub, "**Cleared: GitHub answers again.**").remove(0);
    assert_eq!(
        (&clear["channel"], &clear["thread_ts"]),
        (&json!(direct), &start["ts"])
    );
    assert_eq!(
        stub.calls("reactions.add"),
        [json!({"channel": direct, "timestamp": start["ts"], "name": "white_check_mark"})]
    );
    assert_eq!(written_in(&stub), [direct]);
}

// 6. Criteria: design AC Moving between places items 1, 2 and 4; AC-109, AC-068.
//    The dashboard's not-delivered reading is owned by overview.rs unit tests and the issue
//    route's test in dashboard_int.rs.
#[test]
fn a_change_of_place_or_member_moves_what_waits_and_leaves_the_former_place_silent() {
    const SECOND_OWNER: &str = "U0222222222";
    let env = Env::new();
    let InTheChannel {
        mut d,
        stub,
        github,
        waits,
    } = waiting_in_the_channel(&env);
    let request = &waits.request;
    let (first, second) = (direct_message_of(OWNER), direct_message_of(SECOND_OWNER));
    let in_channel = writes_in(&stub, CHANNEL);

    // A switch to the direct message with the owner.
    switch_to(
        &mut d,
        &env,
        OWNER,
        services_over(github.clone(), stub.direct_message_with(OWNER)),
    );
    let moved = moved_to(&mut d, &stub, &waits, OWNER);

    // The due reminder is a reply in the new decision's thread.
    let before = in_thread(&stub, &moved.ts).len();
    d.remind_owner(sent_at(&moved.ts) + remind_interval())
        .unwrap();
    let replies = in_thread(&stub, &moved.ts);
    assert_eq!(replies.len(), before + 1, "{replies:?}");
    assert_eq!(
        (&replies[before]["channel"], &replies[before]["text"]),
        (&json!(first), &json!("Still waiting for you."))
    );
    // The conversation's turn stays undelivered.
    let kept = d
        .store()
        .read_isolated::<Value>(CONVERSATION)
        .unwrap()
        .unwrap();
    assert_eq!(kept["turns"][0]["undelivered"], true);
    // GitHub answers again: the clear goes at the top level of the direct message, since its
    // start is in the channel, and the start gets no ✅.
    run_until(
        &mut d,
        30,
        |_| {},
        |_| posted_starting(&stub, CLEARED).is_some(),
    );
    let clear = posted_starting(&stub, CLEARED).unwrap();
    assert_eq!(
        (&clear["channel"], clear.get("thread_ts")),
        (&json!(first), None)
    );
    assert_eq!(stub.calls("reactions.add"), [] as [Value; 0]);
    assert_eq!(
        writes_in(&stub, CHANNEL),
        in_channel,
        "{:?}",
        stub.written()[CHANNEL]
    );

    // Then the member changes: the decision and the M-06 move to the second member's direct
    // message, and the first member's stays silent.
    let in_first = writes_in(&stub, &first);
    switch_to(
        &mut d,
        &env,
        SECOND_OWNER,
        services_over(github.clone(), stub.direct_message_with(SECOND_OWNER)),
    );
    let moved = moved_to(&mut d, &stub, &waits, SECOND_OWNER);
    assert_eq!(
        writes_in(&stub, &first),
        in_first,
        "{:?}",
        stub.written()[&first]
    );

    // The member changes back while Slack refuses the repost, so the decision's message is still
    // the one in the second member's (former) direct message, and the owner approves through
    // their session: the answer settles it, and that former message is neither marked nor tried.
    let in_second = writes_in(&stub, &second);
    let moved_ts = moved.ts.clone();
    let updates = stub.calls("chat.update").len();
    stub.fail("chat.postMessage", true);
    switch_to(
        &mut d,
        &env,
        OWNER,
        services_over(github, stub.direct_message_with(OWNER)),
    );
    d.tick().unwrap();
    assert_eq!(decision(&d, &request.id).message, Some(moved));
    let settled = approved_through_the_session(&mut d, &request.id);
    stub.fail("chat.postMessage", false);
    d.tick().unwrap();

    assert!(settled);
    assert_eq!(stub.calls("chat.update").len(), updates);
    assert_eq!(
        channel_errors_naming(&env, &moved_ts),
        [] as [Value; 0],
        "no write was tried on the former message"
    );
    assert_eq!(
        writes_in(&stub, &second),
        in_second,
        "{:?}",
        stub.written()[&second]
    );
    assert_eq!(writes_in(&stub, CHANNEL), in_channel);
    assert_eq!(
        posted_with(&stub, &first, &request.id).len(),
        1,
        "the answered decision is not posted again"
    );
}

/// The owner approves decision `id` through their session; runs the daemon until it is answered,
/// and gives whether the session was told it settled.
fn approved_through_the_session(d: &mut Daemon, id: &str) -> bool {
    let name = session::submit(
        d.store(),
        &SessionRequest::Respond {
            decision: id.into(),
            response: Response::Approve,
            text: None,
        },
    )
    .unwrap();
    run_until(
        d,
        30,
        |_| {},
        |d| decision(d, id).status == DecisionStatus::Answered,
    );
    session::take_result(d.store(), &name)
        .unwrap()
        .is_some_and(|r| r.settled)
}

/// The `channel-error` events logged about the message with `ts`.
fn channel_errors_naming(env: &Env, ts: &str) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| {
            e["event"] == "channel-error" && e["error"].as_str().is_some_and(|t| t.contains(ts))
        })
        .collect()
}

/// Where test 6's lead conversation is recorded.
const CONVERSATION: &str = "conversations/1800000200.000001.json";
const UNREACHABLE: &str = "**Error: can't reach GitHub.**";
const CLEARED: &str = "**Cleared: GitHub answers again.**";

/// What waits in the channel before a switch.
struct InTheChannel {
    d: Daemon,
    stub: SlackStub,
    github: Arc<dyn GitHub>,
    waits: Waits,
}

/// What test 6 moves.
struct Waits {
    /// ACME-125's design approval, waiting with its Design Doc.
    request: DecisionRecord,
    /// ACME-123's M-06, as `ready.json` keeps it before the switch.
    former_m06: Value,
}

/// The daemon talking in the channel, the owner's session chosen too: ACME-123 waits for its
/// merge with its M-06, ACME-125's design approval waits with its Design Doc, GitHub's error has
/// started, its start posted (GitHub answers again, so its clear waits to be told), and a lead
/// conversation has a turn Slack has not confirmed.
fn waiting_in_the_channel(env: &Env) -> InTheChannel {
    env.configure(&format!("{CONFIG}[merge]\nby = \"owner\"\n"));
    rewrite_config(env, |c| {
        c.owner.ways = BTreeSet::from([Way::Slack, Way::Session]);
    });
    env.add_branch("develop");
    let mut script = straight("ACME-123");
    script.extend(design_approval_script());
    env.script_agents(&Value::Object(script));
    let github: Arc<dyn GitHub> = Arc::new(always_passing(env, requiring_test()));
    let stub = SlackStub::default();
    let mut d = daemon(env, services_over(github.clone(), stub.channel()));
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| ready_notices(d).contains_key("ACME-123"),
    );
    let request = design_approval_posted(&mut d);
    let since = jiff::Timestamp::now().to_string();
    drop(d);
    let mut d = restarted_with(
        env,
        &github_unreachable(&since),
        services_over(github.clone(), stub.channel()),
    );
    run_until(
        &mut d,
        60,
        |_| {},
        |_| posted_starting(&stub, UNREACHABLE).is_some(),
    );
    assert_eq!(
        posted_starting(&stub, UNREACHABLE).unwrap()["channel"],
        CHANNEL
    );
    let former_m06 = ready_notices(&d)["ACME-123"].clone();
    assert_eq!(former_m06["message"]["channel"], CHANNEL);
    let conversation = json!({
        "channel": CHANNEL, "thread": "1800000200.000001", "place": {"channel": CHANNEL},
        "turns": [{"who": "lead", "text": "ACME-123 waits for your merge.",
                   "at": "2026-12-05T06:00:00Z", "undelivered": true}],
        "item": null, "asked": 0
    });
    d.store()
        .write_isolated(CONVERSATION, &conversation)
        .unwrap();
    InTheChannel {
        d,
        stub,
        github,
        waits: Waits {
            request,
            former_m06,
        },
    }
}

/// GitHub unreachable since `since`, its start waiting to be told, as the daemon records it.
fn github_unreachable(since: &str) -> Value {
    json!({"event": "service-unreachable", "operation": "reading its pull request",
           "why": "no-connection", "issue": "ACME-123", "at": since,
           "failure": {"key": "github-unreachable", "since": since, "cause": "no connection",
                       "via": ["api"], "start": true, "notice": "waiting"}})
}

/// The daemon started again over `env` with `line` appended to what it recorded.
fn restarted_with(env: &Env, line: &Value, services: Services) -> Daemon {
    let store = ovenspring_store::Store::open(env.state()).unwrap();
    store.append_event(line).unwrap();
    let mut d = daemon(env, services);
    d.recover().unwrap();
    d
}

/// The first message Slack accepted whose text starts with `start`.
fn posted_starting(stub: &SlackStub, start: &str) -> Option<Value> {
    stub.posted()
        .into_iter()
        .find(|m| m["text"].as_str().is_some_and(|t| t.starts_with(start)))
}

/// Runs the daemon until `request` is posted again in the direct message with `member`, and
/// asserts what moved there: the decision with its buttons and attachment, recorded there, and
/// ACME-123's M-06 for the same wait. Returns the decision's new message.
fn moved_to(d: &mut Daemon, stub: &SlackStub, waits: &Waits, member: &str) -> MessageRef {
    let Waits {
        request,
        former_m06,
    } = waits;
    let direct = direct_message_of(member);
    run_until(
        d,
        30,
        |_| {},
        |d| {
            decision(d, &request.id)
                .message
                .is_some_and(|m| m.channel == direct)
        },
    );
    let moved = decision(d, &request.id).message.unwrap();
    assert_eq!(
        (moved.channel.as_str(), &moved.place),
        (direct.as_str(), &Place::DirectMessage(member.into()))
    );
    let reposted = posted_with(stub, &direct, &request.id);
    assert_eq!(reposted.len(), 1, "{reposted:?}");
    assert_eq!(reposted[0]["ts"], moved.ts.as_str());
    assert!(
        reposted[0]["blocks"].to_string().contains("\"approve\""),
        "{}",
        reposted[0]
    );
    let shared = stub.calls("files.completeUploadExternal");
    let last = shared.last().unwrap();
    assert_eq!(
        (&last["channel_id"], &last["thread_ts"]),
        (&json!(direct), &json!(moved.ts))
    );
    let m06 = ready_notices(d)["ACME-123"].clone();
    assert_eq!(
        (
            &m06["since"],
            &m06["message"]["channel"],
            &m06["message"]["place"]
        ),
        (
            &former_m06["since"],
            &json!(direct),
            &json!({"directMessage": member})
        )
    );
    moved
}

// 7. Criteria: design AC Moving between places item 3; AC-109, AC-068.
#[test]
fn a_repost_refused_while_paused_is_retried_on_the_next_pass_without_resuming() {
    let env = Env::new();
    env.configure(CONFIG);
    let stub = SlackStub::default();
    let mut d = daemon(&env, services_with(&env, stub.channel()));
    d.store()
        .write_isolated("decisions/spec-waiting.json", &unsent("spec-waiting"))
        .unwrap();
    d.tick().unwrap();
    let former = decision(&d, "spec-waiting").message.unwrap();
    assert_eq!(former.place, Place::Channel(CHANNEL.into()));
    std::fs::write(d.halt_file(), "the owner paused it\n").unwrap();
    let in_channel = writes_in(&stub, CHANNEL);
    switch_to(
        &mut d,
        &env,
        OWNER,
        services_with(&env, stub.direct_message_with(OWNER)),
    );

    stub.fail("chat.postMessage", true);
    d.tick().unwrap();
    let direct = direct_message_of(OWNER);
    let tried: Vec<Value> = stub
        .calls("chat.postMessage")
        .into_iter()
        .filter(|c| {
            c["channel"] == direct && c["metadata"]["event_payload"]["id"] == "spec-waiting"
        })
        .collect();
    assert_eq!(tried.len(), 1, "tried on the first paused pass: {tried:?}");
    assert_eq!(decision(&d, "spec-waiting").message, Some(former));
    assert_eq!(writes_in(&stub, CHANNEL), in_channel);
    stub.fail("chat.postMessage", false);
    d.tick().unwrap();

    assert!(d.halt_file().exists(), "still paused");
    let moved = decision(&d, "spec-waiting").message.unwrap();
    assert_eq!(
        (moved.channel.as_str(), &moved.place),
        (
            direct_message_of(OWNER).as_str(),
            &Place::DirectMessage(OWNER.into())
        )
    );
    assert_eq!(
        posted_with(&stub, &direct_message_of(OWNER), "spec-waiting").len(),
        1
    );
    let details: Vec<Value> = in_thread(&stub, &moved.ts)
        .iter()
        .map(|m| json!([m["channel"], m["text"]]))
        .collect();
    assert_eq!(details, [json!([direct_message_of(OWNER), DETAILS])]);
    assert_eq!(writes_in(&stub, CHANNEL), in_channel);
}

// 8. Criteria: design AC Moving between places item 2; AC-109, AC-068. Scoped to reposts of
//    former messages: normal delivery (`owner.rs` `deliver_waits`) still gives an issue at
//    `ReadyForOwner` whose entry is for an earlier `ready_since` its own first M-06.
#[test]
fn only_a_current_ready_notice_is_posted_again_after_a_switch() {
    const EARLIER: &str = "2026-12-01T09:00:00Z";
    const NEWER: &str = "2026-12-02T09:00:00Z";
    let env = Env::new();
    env.configure(CONFIG);
    let stub = SlackStub::default();
    let mut d = daemon(&env, services_with(&env, stub.channel()));
    let record = |key: &str, stage: Stage, since: &str| {
        let mut r = IssueRecord::new(key, &format!("Title of {key}"), vec![], "20261201-0900");
        r.flow.stage = stage;
        r.ready_since = Some(since.into());
        r.pr_url = Some(format!("https://github.test/acme/storefront/pull/{key}"));
        r
    };
    let store = d.store().clone();
    store
        .write_record(
            "issues/ACME-201.json",
            &record("ACME-201", Stage::ReadyForOwner, NEWER),
        )
        .unwrap();
    store
        .write_record(
            "issues/ACME-202.json",
            &record("ACME-202", Stage::ReadyForOwner, EARLIER),
        )
        .unwrap();
    store
        .write_record(
            "history/20261201-0900/ACME-203.json",
            &record("ACME-203", Stage::Merged, EARLIER),
        )
        .unwrap();
    let in_channel = |ts: &str| json!({"channel": CHANNEL, "ts": ts, "permalink": null, "place": {"channel": CHANNEL}});
    let entries = json!({
        "ACME-201": {"since": EARLIER, "message": in_channel("1800000301.000001")},
        "ACME-202": {"since": EARLIER, "message": in_channel("1800000302.000001")},
        "ACME-203": {"since": EARLIER, "message": in_channel("1800000303.000001")},
    });
    store.write_isolated("ready.json", &entries).unwrap();

    switch_to(
        &mut d,
        &env,
        OWNER,
        services_with(&env, stub.direct_message_with(OWNER)),
    );
    d.tick().unwrap();

    let direct = direct_message_of(OWNER);
    let reposted = format!("ready:ACME-202@{EARLIER}/1800000302.000001");
    assert_eq!(posted_with(&stub, &direct, &reposted).len(), 1);
    assert_eq!(
        posted_with(&stub, &direct, &format!("ready:ACME-201@{NEWER}")).len(),
        1,
        "the newer wait's own first M-06"
    );
    let ids = posted_ids(&stub);
    assert!(
        !ids.iter()
            .any(|id| id.starts_with(&format!("ready:ACME-201@{EARLIER}/"))),
        "{ids:?}"
    );
    assert!(!ids.iter().any(|id| id.contains("ACME-203")), "{ids:?}");
    assert_eq!(written_in(&stub), [direct]);
    let kept = ready_notices(&d);
    assert_eq!(kept["ACME-203"], entries["ACME-203"]);
    assert_eq!(kept["ACME-202"]["since"], EARLIER);
    assert_eq!(
        kept["ACME-202"]["message"]["place"],
        json!({"directMessage": OWNER})
    );
}

// 9. Criteria: design AC Moving between places item 5; AC-108, AC-109.
#[test]
fn while_a_save_of_another_place_is_unfinished_nothing_is_written_and_the_waits_move_after() {
    let env = Env::new();
    env.configure(CONFIG);
    let stub = SlackStub::default();
    let mut d = daemon(&env, services_with(&env, stub.channel()));
    let write = |d: &Daemon, record: &Value| {
        d.store()
            .write_isolated(
                &format!("decisions/{}.json", record["id"].as_str().unwrap()),
                record,
            )
            .unwrap();
    };
    write(&d, &unsent("spec-waiting"));
    d.tick().unwrap();
    let waiting = decision(&d, "spec-waiting").message.unwrap();
    assert_eq!(waiting.place, Place::Channel(CHANNEL.into()));
    let before = stub.written();

    // The save of the direct message is written and its pending marker is still set: the
    // services are what `refresh` builds then, for no place (`daemon_cmd.rs` test
    // `refresh_puts_no_place_in_force_while_the_saved_slack_marker_is_set`).
    choose_the_direct_message(&env);
    d.reload_settings().unwrap();
    d.replace_services_for_place(services_with(&env, Arc::new(Unconnected)), None);
    write(&d, &unsent("spec-new"));
    d.tick().unwrap();
    d.remind_owner(sent_at(&waiting.ts) + remind_interval())
        .unwrap();

    assert_eq!(
        stub.written().len(),
        before.len(),
        "nothing written in any conversation"
    );
    assert_eq!(
        stub.written().values().map(Vec::len).sum::<usize>(),
        before.values().map(Vec::len).sum::<usize>()
    );
    assert_eq!(decision(&d, "spec-waiting").message, Some(waiting.clone()));
    assert_eq!(decision(&d, "spec-new").status, DecisionStatus::Unsent);

    // The marker clears and the services are refreshed for the direct message.
    let direct = stub.direct_message_with(OWNER);
    d.replace_services_for_place(
        services_with(&env, direct),
        Some(Place::DirectMessage(OWNER.into())),
    );
    d.tick().unwrap();

    let posted = decision(&d, "spec-new").message.unwrap();
    assert_eq!(
        (posted.channel.as_str(), &posted.place),
        (
            direct_message_of(OWNER).as_str(),
            &Place::DirectMessage(OWNER.into())
        )
    );
    let moved = decision(&d, "spec-waiting").message.unwrap();
    assert_eq!(
        (moved.channel.as_str(), &moved.place),
        (
            direct_message_of(OWNER).as_str(),
            &Place::DirectMessage(OWNER.into())
        ),
        "the decision waiting in the channel moves once the services are built"
    );
    let reposted = posted_with(&stub, &direct_message_of(OWNER), "spec-waiting");
    assert_eq!(reposted.len(), 1, "{reposted:?}");
    assert_eq!(
        reposted[0]["ts"],
        moved.ts.as_str(),
        "recorded as the post Slack took"
    );
    assert_eq!(
        stub.written()[CHANNEL].len(),
        before[CHANNEL].len(),
        "nothing more in the former channel"
    );
}

// 10. Criteria: design AC Moving between places item 7; AC-109.
#[test]
fn removing_slack_and_adding_it_back_with_the_same_place_moves_nothing() {
    let env = Env::new();
    env.configure(CONFIG);
    choose_the_direct_message(&env);
    let stub = SlackStub::default();
    let mut d = daemon(&env, services_with(&env, stub.direct_message_with(OWNER)));
    d.store()
        .write_isolated("decisions/spec-waiting.json", &unsent("spec-waiting"))
        .unwrap();
    d.tick().unwrap();
    let posted = decision(&d, "spec-waiting").message.unwrap();
    assert_eq!(posted.place, Place::DirectMessage(OWNER.into()));
    let before = stub.requests().len();
    let written = stub.written();

    rewrite_config(&env, |c| c.owner.ways = BTreeSet::from([Way::Session]));
    d.reload_settings().unwrap();
    d.replace_services(Services {
        channel: None,
        ..services_with(&env, stub.direct_message_with(OWNER))
    });
    d.tick().unwrap();
    rewrite_config(&env, |c| c.owner.ways = BTreeSet::from([Way::Slack]));
    d.reload_settings().unwrap();
    d.replace_services(services_with(&env, stub.direct_message_with(OWNER)));
    d.tick().unwrap();

    assert_eq!(decision(&d, "spec-waiting").message, Some(posted));
    assert_eq!(stub.written().len(), written.len());
    assert_eq!(
        stub.written().values().map(Vec::len).sum::<usize>(),
        written.values().map(Vec::len).sum::<usize>(),
        "{:?}",
        stub.requests().get(before..)
    );
}

// 11. Criteria: design Conversations and error clears (a supersede marks a decision's message
//     only in the place in force); AC-109.
#[test]
fn a_new_head_after_a_refused_move_supersedes_the_merge_request_without_touching_the_former_place()
{
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut steps = straight("ACME-125");
    steps.insert(
        "implement@ACME-125".into(),
        json!([implement_run("db/migrations/0002_add_index.sql")]),
    );
    steps.insert(
        "review-response@ACME-125".into(),
        json!([{"change": {"path": "db/migrations/0002_add_index.sql", "content": "create index concurrently\n"},
                "output": {"status": "completed", "taskName": "comments", "changeSummary": "Create the index concurrently", "requiresTestReview": false,
                           "dispositions": [{"id": "review-comment-1", "disposition": "apply", "reason": "db/migrations/0002_add_index.sql:1 locks the table"}]}}]),
    );
    env.script_agents(&Value::Object(steps));
    let mut gh = always_passing(&env, requiring_test());
    gh.permissions.insert("acme-dev".into(), Permission::Write);
    let gh = Arc::new(gh);
    let stub = SlackStub::default();
    let mut d = daemon(&env, services_over(gh.clone(), stub.channel()));
    d.begin_issue(&support::new_issue("ACME-125", "Add an index", vec![]))
        .unwrap();
    let merge_pending = |d: &Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Merge && x.status == DecisionStatus::Pending)
    };
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-125") == Stage::HeldForOwner && merge_pending(d).is_some(),
    );
    let first = merge_pending(&d).unwrap();
    let former = first.message.clone().unwrap();
    assert_eq!(former.place, Place::Channel(CHANNEL.into()));
    // The move to the direct message is refused, so the request's message stays in the channel.
    stub.fail("chat.postMessage", true);
    switch_to(
        &mut d,
        &env,
        OWNER,
        services_over(gh.clone(), stub.direct_message_with(OWNER)),
    );
    d.tick().unwrap();
    assert_eq!(decision(&d, &first.id).message, Some(former.clone()));
    let in_channel = writes_in(&stub, CHANNEL);

    let pr = d.issue("ACME-125").unwrap().unwrap().flow.pr.unwrap();
    gh.comment(pr, "acme-dev", "Create the index concurrently.");
    run_until(
        &mut d,
        60,
        |_| {},
        |d| decision(d, &first.id).status == DecisionStatus::Superseded,
    );

    assert_eq!(writes_in(&stub, CHANNEL), in_channel);
    assert_eq!(
        channel_errors_naming(&env, &former.ts),
        [] as [Value; 0],
        "no write was tried on the former message"
    );
}
