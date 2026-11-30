//! @lane: integration
//! Area: the owner channel wired into the daemon: the real `Slack` channel against an in-memory stub
//! of the Web API, fed the Socket Mode envelopes Slack sends.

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

use ovenspring_core::step::Step;
use std::sync::Arc;

use ovenspring_core::flow::{Cause, Stage};
use ovenspring_daemon::issues::IssueRecord;
use ovenspring_daemon::owner::{AnswerKind, ApprovalRecord, DecisionRecord, DecisionStatus};
use ovenspring_daemon::{Daemon, Services};
use ovenspring_integrations::channel::DecisionKind;
use ovenspring_integrations::channel::slack::Slack;
use ovenspring_integrations::github::CommentKind;
use ovenspring_integrations::github::Permission;
use ovenspring_integrations::tracker::TrackerIssue;
use serde_json::{Map, Value, json};
use support::dashboard::Dashboard;
use support::fake_github::{FakeGitHub, Planned};
use support::recording::RecordingTracker;
use support::scripts::{always_passing, implement_run, requiring_test, stage, straight};
use support::slack_stub::{SlackStub, deliver, mention, message, press_on};
use support::{Env, daemon, run_until, wait_until};

const OWNER: &str = "U0123456789";
const STRANGER: &str = "U0999999999";

const CONFIG: &str = r#"
[repo]
base_branch = "develop"
[review]
[held.schema]
paths = ["db/migrations/**"]
"#;

fn slack_services(
    gh: Arc<FakeGitHub>,
    slack: Arc<Slack<SlackStub>>,
    tracker: Arc<RecordingTracker>,
) -> Services {
    Services {
        github: Some(gh),
        channel: slack,
        tracker: Some(support::linear(tracker)),
        secrets: Vec::new(),
    }
}

fn merges(gh: &FakeGitHub) -> Vec<String> {
    gh.calls()
        .into_iter()
        .filter(|c| c.starts_with("merge "))
        .collect()
}

fn approvals(env: &Env) -> Vec<ApprovalRecord> {
    std::fs::read_dir(env.isolated().join("approvals"))
        .into_iter()
        .flatten()
        .map(|e| {
            serde_json::from_str(&std::fs::read_to_string(e.unwrap().path()).unwrap()).unwrap()
        })
        .collect()
}

fn merge_requests(d: &Daemon) -> Vec<DecisionRecord> {
    d.decisions()
        .unwrap()
        .into_iter()
        .filter(|x| x.kind == DecisionKind::Merge)
        .collect()
}

fn pending_merge_request(d: &Daemon) -> Option<DecisionRecord> {
    merge_requests(d)
        .into_iter()
        .find(|x| x.status == DecisionStatus::Pending)
}

fn ticks(d: &mut Daemon, n: usize) {
    for _ in 0..n {
        d.tick().unwrap();
    }
}

/// ACME-125 adds a migration, so the gate holds its merge for the owner; `extra` is appended to
/// the configuration and `script` extends the issue's straight path.
fn held_merge(
    env: &Env,
    extra: &str,
    script: Map<String, Value>,
) -> (Daemon, Arc<FakeGitHub>, SlackStub, Arc<Slack<SlackStub>>) {
    held_merge_told(env, extra, script, Arc::new(RecordingTracker::default()))
}

/// `held_merge`, with the tracker the test reads afterwards.
fn held_merge_told(
    env: &Env,
    extra: &str,
    script: Map<String, Value>,
    tracker: Arc<RecordingTracker>,
) -> (Daemon, Arc<FakeGitHub>, SlackStub, Arc<Slack<SlackStub>>) {
    env.configure(&format!("{CONFIG}{extra}"));
    env.add_branch("develop");
    let mut steps = straight("ACME-125");
    steps.insert(
        "implement@ACME-125".into(),
        json!([implement_run("db/migrations/0002_add_index.sql")]),
    );
    steps.extend(script);
    env.script_agents(&Value::Object(steps));
    let mut gh = always_passing(env, requiring_test());
    gh.permissions.insert("acme-dev".into(), Permission::Write);
    let gh = Arc::new(gh);
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(env, slack_services(gh.clone(), slack.clone(), tracker));
    d.begin_issue(&support::new_issue("ACME-125", "Add an index", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-125") == Stage::HeldForOwner && pending_merge_request(d).is_some(),
    );
    (d, gh, stub, slack)
}

/// The executor applies a writer's comment on ACME-125 and the fix is committed.
fn comment_applied_script() -> Map<String, Value> {
    let mut script = Map::new();
    script.insert(
        "review-response@ACME-125".into(),
        json!([{"change": {"path": "db/migrations/0002_add_index.sql", "content": "create index concurrently\n"},
                "output": {"status": "completed", "taskName": "comments", "changeSummary": "Create the index concurrently", "requiresTestReview": false,
                           "dispositions": [{"id": "review-comment-1", "disposition": "apply", "reason": "db/migrations/0002_add_index.sql:1 locks the table (AC 2)"}]}}]),
    );
    script
}

/// Whether `message` was updated to say `says`.
fn updated(stub: &SlackStub, message: &Value, says: &str) -> bool {
    stub.calls("chat.update")
        .iter()
        .any(|u| u["ts"] == message["ts"] && u["blocks"].to_string().contains(says))
}

/// `user`, and only they, was told why their press did nothing.
fn assert_told_privately(stub: &SlackStub, user: &str) {
    let told = stub.calls("chat.postEphemeral");
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["user"], user);
    assert!(
        told[0]["text"]
            .as_str()
            .unwrap()
            .contains("Only the owners")
    );
}

fn assert_nothing_counted(env: &Env, gh: &FakeGitHub, why: &str) {
    assert_eq!(approvals(env), [] as [ApprovalRecord; 0], "{why}");
    assert_eq!(merges(gh), [] as [String; 0], "{why}");
}

// AC: docs/design/owner-interface-design.md § Acceptance Criteria > Channel: "When the core requests
//     an owner decision, the system shall post its message (UI Spec M-01 to M-07) and record a
//     pending decision with the message's link (AC-029)"; "When an owner presses
//     Approve, the system shall record the approval with the Slack user, the time, the message link
//     and, for a merge, the commit sha shown, and update the message to show who approved (AC-032)";
//     "If someone who is not an owner presses a button, then the system shall record
//     nothing and tell that person privately why (AC-032)".
//     Integration Verification Point: "A merge decision: posted, a press by someone who is not an
//     owner refused, an owner's press recorded with sha, superseded by a new push, re-requested."
//     docs/design/factory-core-design.md § Merge gate: "An owner approval is tied to the sha shown in
//     its request; a later push requests it again."
// Behavior: ACME-125 is held (schema path) with head sha A -> merge request M-05 posted -> U0999999999
//     presses Approve -> a PR comment is applied and pushed (head sha B) -> the first message is
//     marked superseded and a new request for B is posted -> U0123456789 presses Approve on the old
//     message -> U0123456789 presses Approve on the new message -> merge with sha B.
// @lane: integration
// @dependency: Slack channel, decisions and approvals store, daemon, gate, fake agent, FakeGitHub
#[test]
fn merge_approval_counts_only_from_an_owner_for_the_sha_shown_and_is_rerequested_after_a_push() {
    let env = Env::new();
    let (mut d, gh, stub, slack) = held_merge(&env, "", comment_applied_script());
    let first = pending_merge_request(&d).unwrap();
    let sha_a = d.issue("ACME-125").unwrap().unwrap().pushed_sha.unwrap();
    assert_eq!(first.sha.as_deref(), Some(sha_a.as_str()));
    assert!(
        first.message.clone().unwrap().permalink.is_some(),
        "recorded with its link"
    );
    let first_message = stub.message_of(&first.id);
    let press_first = |user| press_on(&first_message, "approve", user);
    assert_eq!(
        press_first(OWNER)["payload"]["actions"][0]["value"],
        first.id
    );

    deliver(&slack, &[press_first(STRANGER)]);
    ticks(&mut d, 3);
    assert_nothing_counted(&env, &gh, "a stranger's press");
    assert_told_privately(&stub, STRANGER);

    let pr = d.issue("ACME-125").unwrap().unwrap().flow.pr.unwrap();
    gh.comment(pr, "acme-dev", "Create the index concurrently.");
    run_until(
        &mut d,
        60,
        |_| {},
        |d| pending_merge_request(d).is_some_and(|x| x.id != first.id),
    );
    let second = pending_merge_request(&d).unwrap();
    let sha_b = d.issue("ACME-125").unwrap().unwrap().pushed_sha.unwrap();
    assert_ne!(sha_a, sha_b);
    assert_eq!(second.sha.as_deref(), Some(sha_b.as_str()));
    let superseded = merge_requests(&d)
        .into_iter()
        .find(|x| x.id == first.id)
        .unwrap();
    assert_eq!(superseded.status, DecisionStatus::Superseded);
    assert!(updated(
        &stub,
        &first_message,
        "The branch changed after this was asked"
    ));

    deliver(&slack, &[press_first(OWNER)]);
    ticks(&mut d, 3);
    assert_nothing_counted(&env, &gh, "the superseded message counts nothing");

    let second_message = stub.message_of(&second.id);
    deliver(&slack, &[press_on(&second_message, "approve", OWNER)]);
    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-125") == Stage::Merged,
    );
    let recorded = approvals(&env);
    assert_eq!(recorded.len(), 1);
    assert_eq!(
        (recorded[0].user.as_str(), recorded[0].sha.as_deref()),
        (OWNER, Some(sha_b.as_str()))
    );
    assert_ne!(recorded[0].at, "");
    assert_eq!(recorded[0].permalink, second.message.unwrap().permalink);
    assert!(updated(
        &stub,
        &second_message,
        &format!("Approved by <@{OWNER}>")
    ));
    assert_eq!(merges(&gh), [format!("merge {pr} {sha_b}")]);
}

/// A credential the daemon and the dashboard hold, planted in the proposal's purpose.
const HELD: &str = "pk-held-7f3a9c2e41";

/// The plan proposes ACME-123, ACME-124 and ACME-125 toward `purpose`; each issue's requirements
/// run hangs, so the sprint holds still once approved.
fn three_issue_proposal(env: &Env, purpose: &str) -> (Arc<FakeGitHub>, Arc<RecordingTracker>) {
    let keys = ["ACME-123", "ACME-124", "ACME-125"];
    env.script_agents(&json!({
        "sprint-plan": [{"output": {"purpose": purpose, "key_results": ["Saved addresses fill in"],
                         "issues": keys.map(|k| json!({"key": k, "depends_on": []})),
                         "message": format!("Sprint: {purpose}")}}],
        "requirements": [{"hang": true}]
    }));
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = keys
        .map(|key| TrackerIssue {
            key: key.into(),
            title: format!("Saved addresses, {key}"),
            body: "Fill in the saved address.".into(),
            url: format!("https://linear.app/acme/issue/{key}"),
            state: "Todo".into(),
            ..TrackerIssue::default()
        })
        .to_vec();
    (Arc::new(always_passing(env, requiring_test())), tracker)
}

/// The `decision` lines Events lists as posted.
fn posted_decisions(dash: &Dashboard) -> Vec<Value> {
    dash.get("/api/v1/events?from=0").json()["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["kind"] == "decision" && l["fields"]["posted"] == true)
        .cloned()
        .collect()
}

/// One posted line for decision `id`, a pass after its post: the current sprint as its subject, the
/// plan's three issues, and the purpose masked there, in the saved decision and in the log.
fn assert_events_read_the_proposal_once(env: &Env, d: &Daemon, dash: &Dashboard, id: &str) {
    let sprint = d.sprint().unwrap().unwrap().id;
    let masked = "Returning customers check out without retyping their address ([masked])";
    let lines = posted_decisions(dash);
    assert_eq!(
        lines.len(),
        1,
        "one post, still one a pass later: {lines:?}"
    );
    assert_eq!(
        lines[0]["fields"],
        json!({"id": id, "kind": "sprint", "issue": null, "sprint": sprint, "posted": true,
               "proposal": {"issues": 3, "purpose": masked}})
    );
    assert_eq!(lines[0]["sprint"]["id"], json!(sprint));
    assert_eq!(
        d.decisions().unwrap()[0]
            .proposal
            .as_ref()
            .map(|p| p.purpose.as_str()),
        Some(masked)
    );
    assert!(
        env.events()
            .iter()
            .filter(|e| e["event"] == "decision")
            .all(|e| !e.to_string().contains(HELD)),
        "the log's decision lines hold no credential"
    );
}

// AC: docs/design/owner-interface-design.md § Decisions and approvals: "A decision is written
//     `unsent`, with its content, before anything is posted. ... Posting fails -> it stays `unsent`
//     and is retried on every loop until delivered. ... An action or reply resolves a decision by the
//     id the message carries, so the owner answers once and the answer counts once."
//     Integration Verification Point: "Restart while a post fails: the decision stays `unsent`, is
//     delivered after restart, and the owner's one answer resolves it."
//     PRD AC-029: "Every decision that belongs to the owner reaches them as a Slack message they can
//     answer in place".
// Behavior: a sprint proposal decision is requested while the stub fails `chat.postMessage` -> the
//     daemon instance is dropped -> the stub accepts posts again and a new instance starts on the same
//     state directory -> the proposal is posted once -> U0123456789 presses Approve once.
//     Events (docs/design/events-and-error-notices-design.md § Acceptance Criteria > Events page;
//     PRD AC-076, AC-047): "When Slack accepts a sprint proposal through the decision delivery
//     path, the system shall show which sprint it concerned, how many issues it proposed and its
//     purpose. While the decision is unsent, the system shall show no successful proposal post for
//     it." The plan proposes three issues and its purpose holds a credential the daemon holds:
//     GET /api/v1/events on the real server lists no posted `decision` line while Unsent, then
//     exactly one, still one after more passes, with the sprint as its subject, the count and the
//     purpose masked in the saved decision, the log and the response.
// @lane: integration
// @dependency: Slack channel, decisions and approvals store, daemon, dashboard server
#[test]
fn unsent_decision_is_delivered_after_restart_and_resolved_by_one_answer() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let purpose = format!("Returning customers check out without retyping their address ({HELD})");
    let (gh, tracker) = three_issue_proposal(&env, &purpose);
    let holding = |services: Services| Services {
        secrets: vec![HELD.to_owned()],
        ..services
    };
    let dash = Dashboard::start(&env);
    dash.hold(HELD);
    let stub = SlackStub::default();
    stub.fail("chat.postMessage", true);
    let mut d = daemon(
        &env,
        holding(slack_services(gh.clone(), stub.channel(), tracker.clone())),
    );
    d.set_goal("Make checkout reliable for returning customers")
        .unwrap();
    run_until(
        &mut d,
        30,
        |_| {},
        |d| {
            d.decisions()
                .unwrap()
                .iter()
                .any(|x| x.kind == DecisionKind::Sprint)
        },
    );
    ticks(&mut d, 3);
    let unsent = d.decisions().unwrap().remove(0);
    assert_eq!(unsent.status, DecisionStatus::Unsent);
    assert!(unsent.text.contains(&purpose));
    assert_eq!(
        posted_decisions(&dash),
        Vec::<Value>::new(),
        "nothing posted while Unsent"
    );
    drop(d);

    stub.fail("chat.postMessage", false);
    let slack = stub.channel();
    let mut d = daemon(&env, holding(slack_services(gh, slack.clone(), tracker)));
    d.recover().unwrap();
    run_until(
        &mut d,
        30,
        |_| {},
        |d| d.decisions().unwrap()[0].status == DecisionStatus::Pending,
    );
    ticks(&mut d, 2);
    assert_events_read_the_proposal_once(&env, &d, &dash, &unsent.id);
    let posted: Vec<Value> = stub
        .posted()
        .into_iter()
        .filter(|m| m["metadata"]["event_payload"]["id"] == unsent.id)
        .collect();
    assert_eq!(posted.len(), 1);
    assert!(
        d.decisions().unwrap()[0]
            .message
            .as_ref()
            .unwrap()
            .permalink
            .is_some()
    );

    deliver(&slack, &[press_on(&posted[0], "approve", OWNER)]);
    run_until(
        &mut d,
        30,
        |_| {},
        |_| {
            env.events()
                .iter()
                .any(|e| e["event"] == "filed" && e["issue"] == "ACME-123")
        },
    );
    ticks(&mut d, 3);
    assert_eq!(approvals(&env).len(), 1);
    assert_eq!(d.decisions().unwrap()[0].status, DecisionStatus::Answered);
    let events = env.events();
    let count = |name: &str| events.iter().filter(|e| e["event"] == name).count();
    assert_eq!(count("decision-answered"), 1);
    assert_eq!(
        events
            .iter()
            .filter(|e| e["event"] == "sprint-fact" && e["to"]["stage"] == "running")
            .map(|e| e["fact"].clone())
            .collect::<Vec<_>>(),
        [json!("Approved")],
        "the sprint starts once, recorded with the fact that started it"
    );
}

// AC: docs/design/owner-interface-design.md § Acceptance Criteria > Channel: "When an owner mentions
//     the bot with `!pause` or `!resume` right after the mention, the system shall pause or resume
//     and confirm in the command's thread (AC-034)"; "A message that does not mention the bot shall
//     never be taken as a command (AC-034)"; "Messages and presses from users not in `slack.owners`
//     shall be ignored (AC-012)".
// Behavior: recorded `app_mention` envelopes (each with its `message` twin) with each command arrive
//     from U0123456789 (an owner) and from U0999999999 (not one), and a plain `!pause` without a
//     mention -> the Slack channel turns them into facts or drops them -> the daemon pauses or
//     resumes.
// Cases (reported distinctly): owner `@bot !pause`; owner `@bot !resume` after it; owner `!pause`
//     without a mention; `@bot !pause` from U0999999999.
// @lane: integration
// @dependency: Slack channel, daemon, store
#[test]
fn commands_from_owners_through_a_mention_take_effect_and_nothing_else_does() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&json!({"requirements": [{"hang": true}]}));
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    let halt = env.state().join("HALT");
    let replies_in = |ts: &str| {
        stub.calls("chat.postMessage")
            .into_iter()
            .filter(|m| m["thread_ts"] == ts)
            .collect::<Vec<_>>()
    };

    deliver(
        &slack,
        &mention(
            OWNER,
            "!pause the release is today",
            "1800000001.000001",
            None,
        ),
    );
    ticks(&mut d, 2);
    assert!(halt.exists(), "owner !pause");
    let paused: Vec<Value> = env
        .events()
        .into_iter()
        .filter(|e| e["event"] == "paused")
        .collect();
    assert_eq!(paused.len(), 1);
    assert_eq!(
        (&paused[0]["reason"], &paused[0]["user"]),
        (&json!("the release is today"), &json!(OWNER)),
        "the paused line names the owner who sent it and their words"
    );
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    ticks(&mut d, 3);
    assert_eq!(env.records(), [] as [Value; 0], "no launch while paused");
    let paused = replies_in("1800000001.000001");
    assert_eq!(paused.len(), 1);
    assert!(paused[0]["text"].as_str().unwrap().starts_with("Paused."));

    deliver(
        &slack,
        &mention(OWNER, "!resume", "1800000002.000001", None),
    );
    ticks(&mut d, 2);
    assert!(!halt.exists(), "owner !resume");
    assert!(
        wait_until(10, || !env.records().is_empty()),
        "the open item launches"
    );
    assert_eq!(replies_in("1800000002.000001").len(), 1);

    let posts = stub.calls("chat.postMessage").len();
    deliver(
        &slack,
        &mention(STRANGER, "!pause", "1800000004.000001", None),
    );
    ticks(&mut d, 3);
    assert!(!halt.exists(), "a stranger's !pause pauses nothing");
    assert_eq!(stub.calls("chat.postMessage").len(), posts);
    assert_eq!(stub.calls("chat.postEphemeral"), [] as [Value; 0]);
}

// AC: the owner finds the dashboard from Slack: the port is the one its daemon serves on, which the
//     owner cannot see from Slack (owner, 2026-11-24).
// Behavior: an owner mentions the bot with `!dashboard` -> the reply in its thread gives the
//     dashboard's address.
// @lane: integration
// @dependency: Slack channel, daemon
#[test]
fn an_owner_asking_for_the_dashboard_gets_its_address() {
    let env = Env::new();
    env.configure(CONFIG);
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );

    deliver(
        &slack,
        &mention(OWNER, "!dashboard", "1800000005.000001", None),
    );
    ticks(&mut d, 2);

    let replies: Vec<Value> = stub
        .calls("chat.postMessage")
        .into_iter()
        .filter(|m| m["thread_ts"] == "1800000005.000001")
        .collect();
    assert_eq!(
        replies
            .iter()
            .map(|m| m["text"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["The dashboard: http://127.0.0.1:7171/"]
    );
}

// AC: "A restart reconstructs everything from the directory" (AC-039): what Slack received while
//     the factory was stopped is read from the last record on, so a command already answered is
//     not answered again.
// Behavior: an owner's `!dashboard` is answered -> it is recorded, so the next start's catch-up
//     begins after it.
// @lane: integration
// @dependency: Slack channel, daemon
#[test]
fn an_answered_command_is_recorded_so_a_restart_does_not_answer_it_again() {
    let env = Env::new();
    env.configure(CONFIG);
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );

    deliver(
        &slack,
        &mention(OWNER, "!dashboard", "1800000005.000001", None),
    );
    ticks(&mut d, 2);

    assert!(
        env.events()
            .iter()
            .any(|e| e["event"] == "command" && e["command"] == "dashboard"),
        "{:#?}",
        env.events()
    );
}

// AC: docs/design/owner-interface-design.md § Acceptance Criteria > Channel: "When Preview is
//     pressed on a merge request, the system shall start the issue's app and reply in the thread
//     with its local address (AC-031)".
//     PRD AC-031: "A merge request in Slack lets the owner start the issue's preview and receive its
//     local address in the thread, and approve or hold."
// Behavior: ACME-125 waits on a posted merge request; `[app] start` runs a test script that serves
//     the `[app] ready` URL on `$PORT` -> U0123456789 presses Preview -> the daemon starts the app in
//     ACME-125's worktree -> a thread reply gives the local address.
// @lane: integration
// @dependency: Slack channel, daemon, worktree app control, store
#[test]
fn preview_press_starts_the_issue_app_and_replies_with_its_local_address() {
    let env = Env::new();
    let start = format!(
        r#"printf "%s %s %s" "$PWD" "$PORT" "$OVENSPRING_DATA_DIR" > "$OVENSPRING_DATA_DIR/started"; {}"#,
        support::serve("\"$OVENSPRING_DATA_DIR\"")
    );
    let app = format!(
        "\n[app]\nstart = {}\nready = \"http://127.0.0.1:$PORT/started\"\n",
        serde_json::to_string(&start).unwrap()
    );
    let (mut d, gh, stub, slack) = held_merge(&env, &app, Map::new());
    let request = stub.message_of(&pending_merge_request(&d).unwrap().id);
    let ts = request["ts"].as_str().unwrap().to_owned();
    let replies = || {
        stub.calls("chat.postMessage")
            .into_iter()
            .filter(|m| {
                m["thread_ts"] == ts.as_str() && m["text"].as_str().unwrap().contains("preview")
            })
            .map(|m| m["text"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };

    deliver(&slack, &[press_on(&request, "preview", OWNER)]);
    d.tick().unwrap();
    assert!(wait_until(30, || replies().len() == 1), "{:?}", replies());
    let apps = env.state().join("apps/ACME-125");
    let port = std::fs::read_to_string(apps.join("port")).unwrap();
    let port = port.trim();
    assert_eq!(
        replies()[0],
        format!("ACME-125's preview: [http://localhost:{port}](http://localhost:{port})")
    );
    let started = std::fs::read_to_string(apps.join("data/started")).unwrap();
    let worktree = env.state().join("worktrees/ACME-125");
    assert_eq!(
        started,
        format!(
            "{} {port} {}",
            worktree.display(),
            apps.join("data").display()
        )
    );
    assert!(answers(&format!("http://127.0.0.1:{port}/started")));
    let pid = std::fs::read_to_string(apps.join("app.pid")).unwrap();

    deliver(&slack, &[press_on(&request, "preview", OWNER)]);
    d.tick().unwrap();
    assert!(wait_until(30, || replies().len() == 2), "{:?}", replies());
    assert_eq!(replies()[1], replies()[0]);
    assert_eq!(std::fs::read_to_string(apps.join("app.pid")).unwrap(), pid);
    assert_nothing_counted(&env, &gh, "Preview approves nothing");
    assert_eq!(stage(&d, "ACME-125"), Stage::HeldForOwner);
}

fn answers(url: &str) -> bool {
    std::process::Command::new("curl")
        .args(["-sf", "-o", "/dev/null", url])
        .status()
        .is_ok_and(|s| s.success())
}

// AC: UI Spec M-05: "Hold keeps it for the sprint review"; PRD AC-031: "a merge request also lets
//     the owner approve or hold."
// Behavior: ACME-125 waits on a posted merge request -> U0123456789 presses Hold -> the issue ends
//     the sprint held, its pull request unmerged, and the message shows who held it.
// @lane: integration
// @dependency: Slack channel, daemon, flow, store
#[test]
fn hold_keeps_the_merge_for_the_sprint_review() {
    let env = Env::new();
    let (mut d, gh, stub, slack) = held_merge(&env, "", Map::new());
    let request = pending_merge_request(&d).unwrap();
    let message = stub.message_of(&request.id);

    deliver(&slack, &[press_on(&message, "hold", OWNER)]);
    ticks(&mut d, 3);

    assert_eq!(stage(&d, "ACME-125"), Stage::Held);
    assert_nothing_counted(&env, &gh, "Hold approves nothing");
    let answered = merge_requests(&d).remove(0);
    let answer = answered.answer.unwrap();
    assert_eq!(
        (answer.kind, answer.user.as_str()),
        (AnswerKind::Hold, OWNER)
    );
    assert!(updated(
        &stub,
        &message,
        &format!("Held for the sprint review by <@{OWNER}>")
    ));
}

/// What each `closed-on-tracker` event of ACME-125 records of the close.
fn closed_on_tracker(env: &Env) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| e["event"] == "closed-on-tracker" && e["issue"] == "ACME-125")
        .map(|e| json!({"state": e["state"], "tracker": e["tracker"]}))
        .collect()
}

// AC: UI Spec Vocabulary "Events", closed on the tracker: "Canceled on <Tracker>." names the
//     tracker the event records. The daemon reloads its configuration at the start of a pass and
//     rebuilds its tracker client only before the next one.
// Behavior: ACME-125's merge is held -> the configuration switches the tracker to GitHub Issues
//     and the owner cancels ACME-125 -> the pass that reloads the configuration takes the cancel
//     through the client still connected to Linear.
// @lane: integration
// @dependency: dashboard cancel request, daemon (`reload_config`, `take_cancels`), RecordingTracker
#[test]
fn a_cancel_taken_as_the_tracker_setting_changes_names_the_tracker_that_closed_it() {
    let env = Env::new();
    let tracker = Arc::new(RecordingTracker::default());
    let (mut d, _, _, _) = held_merge_told(&env, "", Map::new(), tracker.clone());
    let config = env.repo.join(".ovenspring/config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        text.replacen("kind = \"linear\"", "kind = \"github\"", 1),
    )
    .unwrap();

    support::request_cancel(d.store(), "ACME-125", "Not needed.");
    d.tick().unwrap();

    assert_eq!(
        d.config().tracker.kind,
        ovenspring_core::config::TrackerKind::Github
    );
    assert_eq!(
        closed_on_tracker(&env),
        [json!({"state": "canceled", "tracker": "linear"})]
    );
}

fn tracker_said(tracker: &RecordingTracker, key: &str) -> Vec<String> {
    tracker
        .calls()
        .into_iter()
        .filter(|(k, w)| k == key && w != "start")
        .map(|(_, w)| w)
        .collect()
}

// AC: PRD AC-067: "The owner can cancel an issue that has not ended, from its page on the dashboard
//     or from any Slack message it waits on them with; the factory stops its work, closes its pull
//     request and keeps its branch, and the tracker records it canceled with the owner's words."
// Behavior: ACME-125's merge is held for the owner -> the owner cancels it on the dashboard with a
//     reason -> the issue is dropped, its pull request closed and its branch kept, the merge request
//     settled, nothing merged, and the tracker told the owner's words.
// @lane: integration
// @dependency: dashboard cancel request, daemon, flow, FakeGitHub, Slack channel, RecordingTracker
#[test]
fn a_cancel_from_the_dashboard_ends_a_held_issue_and_settles_its_merge_request() {
    let env = Env::new();
    env.record_sprint();
    let tracker = Arc::new(RecordingTracker::default());
    let (mut d, gh, stub, _) = held_merge_told(&env, "", Map::new(), tracker.clone());
    let request = pending_merge_request(&d).unwrap();
    let message = stub.message_of(&request.id);
    let pr = d.issue("ACME-125").unwrap().unwrap().flow.pr.unwrap();

    support::request_cancel(
        d.store(),
        "ACME-125",
        "The index moves to the billing service.",
    );
    ticks(&mut d, 2);

    assert_eq!(stage(&d, "ACME-125"), Stage::Dropped);
    assert!(gh.calls().contains(&format!("close_pull {pr}")));
    assert!(!gh.calls().iter().any(|c| c.starts_with("delete_branch")));
    assert!(merges(&gh).is_empty(), "a canceled issue never merges");
    assert_eq!(merge_requests(&d)[0].status, DecisionStatus::Superseded);
    assert!(updated(&stub, &message, "Settled another way"));
    assert_eq!(
        tracker_said(&tracker, "ACME-125"),
        [
            "comment: Canceled by the owner: The index moves to the billing service.",
            "state: Canceled"
        ]
    );
    assert_eq!(
        closed_on_tracker(&env),
        [json!({"state": "canceled", "tracker": "linear"})]
    );
    // The issue page says the owner canceled it, in their words.
    let detail = ovenspring_daemon::history::issue_detail(d.store(), "ACME-125", None)
        .unwrap()
        .unwrap();
    assert_eq!(
        (detail.now.ended, detail.canceled.as_deref()),
        (
            Some(ovenspring_daemon::overview::Ending::Canceled),
            Some("The index moves to the billing service.")
        )
    );
}

// AC: PRD AC-067 (as above), from Slack.
// Behavior: ACME-125's executor escalates a writer's comment on its pull request and the lead asks
//     the owner about it, and ACME-126 waits on ACME-125 -> the owner presses Cancel issue on the
//     question -> ACME-125 is
//     dropped with its pull request closed, the tracker records it canceled, the question says who
//     canceled it, and ACME-126's lead learns it lost its dependency.
// @lane: integration
// @dependency: Slack channel, daemon, flow, FakeGitHub, RecordingTracker, fake agent
#[test]
fn cancel_on_a_question_the_issue_waits_on_ends_it_and_its_dependent_learns_of_it() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = straight("ACME-125");
    script.extend(straight("ACME-126"));
    script.insert(
        "review-response@ACME-125".into(),
        json!([{"output": {"status": "escalation_needed",
                           "reason": "Including archived orders would widen the issue's outcome."}}]),
    );
    script.insert(
        "exception@ACME-125".into(),
        json!([
            {"output": {"action": "ask", "note": "A comment asks for more than the issue",
                        "question": "Should the export include archived orders? The comment asks for them; the issue does not."}},
            {"hang": true}
        ]),
    );
    env.script_agents(&Value::Object(script));
    let mut gh = always_passing(&env, requiring_test());
    gh.permissions.insert("acme-dev".into(), Permission::Write);
    gh.on_open = vec![Planned {
        kind: CommentKind::ReviewComment,
        author: "acme-dev".into(),
        bot: false,
        body: "Include archived orders too.".into(),
        branch: Some("ovenspring/ACME-125".into()),
    }];
    let gh = Arc::new(gh);
    let stub = SlackStub::default();
    let slack = stub.channel();
    let tracker = Arc::new(RecordingTracker::default());
    let mut d = daemon(
        &env,
        slack_services(gh.clone(), slack.clone(), tracker.clone()),
    );
    d.begin_issue(&support::new_issue("ACME-125", "Export", vec![]))
        .unwrap();
    d.begin_issue(&support::new_issue(
        "ACME-126",
        "Import",
        vec!["ACME-125".into()],
    ))
    .unwrap();
    let question = |d: &Daemon| {
        d.decisions().unwrap().into_iter().find(|x| {
            x.kind == DecisionKind::Spec
                && x.issue.as_deref() == Some("ACME-125")
                && x.status == DecisionStatus::Pending
        })
    };
    run_until(&mut d, 60, |_| {}, |d| question(d).is_some());
    let message = stub.message_of(&question(&d).unwrap().id);
    let pr = d.issue("ACME-125").unwrap().unwrap().flow.pr.unwrap();

    deliver(&slack, &[press_on(&message, "cancel", OWNER)]);
    ticks(&mut d, 3);

    assert_eq!(stage(&d, "ACME-125"), Stage::Dropped);
    assert!(gh.calls().contains(&format!("close_pull {pr}")));
    assert_eq!(
        tracker_said(&tracker, "ACME-125"),
        ["comment: Canceled by the owner.", "state: Canceled"]
    );
    assert!(updated(
        &stub,
        &message,
        &format!("Issue canceled by <@{OWNER}>")
    ));
    assert!(
        support::scripts::filed_steps(&env, "ACME-126").contains(&"exception".to_owned()),
        "{:?}",
        support::scripts::filed_steps(&env, "ACME-126")
    );
}

// AC: docs/design/owner-interface-design.md § Acceptance Criteria > Channel: "When an owner mentions
//     the bot outside a decision thread with anything but a command, the system shall start or
//     continue a `conversation` with the lead in that thread (AC-033)".
//     PRD AC-033: "...the lead is the only agent that speaks to the owner."
// Behavior: a recorded `app_mention` from U0123456789 "why is ACME-124 waiting?" outside any decision
//     thread -> a `conversation` item for the lead -> its `{reply}` output is posted in that thread ->
//     a follow-up message in the same thread continues the conversation.
// @lane: integration
// @dependency: Slack channel, daemon, flow, launcher, store, fake agent
#[test]
fn mention_starts_a_lead_conversation_answered_in_the_same_thread() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let first_reply = "ACME-124 waits for ACME-123, whose pull request is in review.";
    let second_reply = "No: it starts as soon as ACME-123 merges.";
    env.script_agents(&json!({"conversation": [
        {"output": {"reply": first_reply}},
        {"output": {"reply": second_reply}}
    ]}));
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    let thread = "1800000010.000001";
    let lead_replies = || {
        stub.calls("chat.postMessage")
            .into_iter()
            .filter(|m| m["thread_ts"] == thread)
            .map(|m| m["text"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };

    deliver(
        &slack,
        &mention(OWNER, "why is ACME-124 waiting?", thread, None),
    );
    run_until(&mut d, 30, |_| {}, |_| lead_replies().len() == 1);
    assert_eq!(lead_replies(), [first_reply]);

    deliver(
        &slack,
        &[
            message(STRANGER, "me too", "1800000011.000001", Some(thread)),
            message(
                OWNER,
                "Does it need anything from me?",
                "1800000012.000001",
                Some(thread),
            ),
        ],
    );
    run_until(&mut d, 30, |_| {}, |_| lead_replies().len() == 2);
    ticks(&mut d, 3);
    assert_eq!(lead_replies(), [first_reply, second_reply]);

    let mut paths: Vec<_> = std::fs::read_dir(env.state().join("board/archive"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("-conversation-"))
        .collect();
    paths.sort();
    let items: Vec<String> = paths
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    assert_eq!(items.len(), 2);
    let (first, second) = (&items[0], &items[1]);
    assert!(first.contains("to: lead") && first.contains("why is ACME-124 waiting?"));
    for said in [
        "why is ACME-124 waiting?",
        first_reply,
        "Does it need anything from me?",
    ] {
        assert!(second.contains(said), "{said} in\n{second}");
    }
    assert!(!second.contains("me too"));
    let launched: Vec<(String, String)> =
        std::fs::read_to_string(env.state().join("launches.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .filter(|l| l.get("role").is_some())
            .map(|l| {
                (
                    l["role"].as_str().unwrap().to_owned(),
                    l["step"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
    assert_eq!(
        launched,
        [
            ("lead".to_owned(), "conversation".to_owned()),
            ("lead".to_owned(), "conversation".to_owned())
        ]
    );
}

// AC: docs/design/owner-interface-design.md § Acceptance Criteria > Channel: "When an owner replies
//     in a decision's thread, the system shall pass the reply to the waiting step as the answer
//     (AC-029, AC-017)"; UI Spec M-03: "Approve, or reply".
// Behavior: ACME-125's design declares a schema change -> the design approval M-03 is posted ->
//     U0123456789 replies in its thread instead of approving -> the lead's `design` runs again with
//     the reply as a source.
// @lane: integration
// @dependency: Slack channel, daemon, flow, store, fake agent
#[test]
fn a_reply_to_a_design_approval_goes_back_to_the_lead_as_the_answer() {
    let env = Env::new();
    env.configure(CONFIG);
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
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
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
    let request = d.decisions().unwrap().remove(0);
    let posted = stub.message_of(&request.id);
    let upload = stub.calls("files.getUploadURLExternal");
    assert_eq!(
        (upload.len(), &upload[0]["filename"]),
        (1, &json!("ACME-125.md"))
    );
    assert_eq!(
        stub.calls("https://files.slack.test/upload/v1/F0FILE0001"),
        [json!("# ACME-125\n")]
    );
    let shared = stub.calls("files.completeUploadExternal");
    assert_eq!(
        (&shared[0]["thread_ts"], &shared[0]["channel_id"]),
        (&posted["ts"], &posted["channel"])
    );
    let reply = "Use a partial index on active orders only.";

    deliver(
        &slack,
        &[message(
            OWNER,
            reply,
            "1800000020.000001",
            posted["ts"].as_str(),
        )],
    );
    run_until(
        &mut d,
        30,
        |_| {},
        |_| {
            support::scripts::filed_steps(&env, "ACME-125")
                .iter()
                .filter(|s| *s == "design")
                .count()
                == 2
        },
    );

    let answered = d.decisions().unwrap().remove(0);
    assert_eq!(answered.status, DecisionStatus::Answered);
    assert_eq!(answered.answer.unwrap().text.as_deref(), Some(reply));
    assert_eq!(approvals(&env), [] as [ApprovalRecord; 0]);
    let item = d
        .store()
        .active_items()
        .unwrap()
        .into_iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .find(|t| t.contains("step: design\n"))
        .expect("the design runs again");
    let answer = env
        .state()
        .join(format!("sources/answers/{}.md", request.id));
    assert!(item.contains(&answer.display().to_string()), "{item}");
    assert!(std::fs::read_to_string(answer).unwrap().contains(reply));
}

// AC: "When the merge setting is `factory`, the system shall merge only the head commit whose
//     required checks passed ... and every owner approval for that commit is recorded" (AC-026,
//     AC-028); new comments are judged before the gate (AC-022).
// Behavior: a merge request waits; a write-access reviewer comments and the issue goes back to
//     judging the comments -> the owner presses Approve merge on the earlier message -> nothing
//     merges while the comments are judged.
#[test]
fn approving_a_merge_while_new_comments_are_judged_merges_nothing() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert("review-response@ACME-125".into(), json!([{"hang": true}]));
    let (mut d, gh, stub, slack) = held_merge(&env, "", script);
    let request = stub.message_of(&pending_merge_request(&d).unwrap().id);
    let pr = d.issue("ACME-125").unwrap().unwrap().flow.pr.unwrap();
    gh.comment(pr, "acme-dev", "Create the index concurrently.");
    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-125") == Stage::running(Step::ReviewResponse),
    );

    deliver(&slack, &[press_on(&request, "approve", OWNER)]);
    ticks(&mut d, 5);

    assert_eq!(merges(&gh), [] as [String; 0]);
    assert_eq!(stage(&d, "ACME-125"), Stage::running(Step::ReviewResponse));
}

// AC: "Held categories are the union of what the design declared and what path rules in
//     `held.<category>.paths` match in the diff from base" — factory-core design § Merge gate.
// Behavior: the change adds a migration whose name is not ASCII -> the gate matches it to the held
//     path as stored, not as git quotes it for display -> the merge waits for the owner.
#[test]
fn a_held_path_with_a_name_git_would_quote_is_still_held() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "implement@ACME-125".into(),
        json!([implement_run("db/migrations/0002_索引.sql")]),
    );
    let (d, gh, _, _) = held_merge(&env, "", script);
    assert_eq!(stage(&d, "ACME-125"), Stage::HeldForOwner);
    assert_eq!(merges(&gh), [] as [String; 0]);
}

// AC: "Each part of the daemon's pass (... the owner's answers ...) handles each issue and the
//     sprint on its own: an error is recorded ... and the pass goes on with the others" —
//     docs/design/factory-core-design.md § Exceptions, recovery and resilience.
// Behavior: the owner's reply to ACME-1's question and their `!pause` arrive together -> taking in
//     the reply fails (its answer cannot be written) -> the pause still takes effect, instead of
//     the rest of the batch Slack already handed over being dropped.
// @lane: integration
// @dependency: daemon, owner channel, RecordingChannel
#[test]
fn one_owner_event_that_fails_does_not_drop_the_others_taken_in_with_it() {
    use ovenspring_integrations::channel::ChannelEvent;
    use support::recording::RecordingChannel;

    let env = Env::new();
    env.configure("");
    env.script_agents(&json!({"requirements@ACME-1": [{"output": {
        "decision": "ask", "question": "Should the export include archived orders?",
        "structuralScale": "small", "convergence": {"outcome": "Orders export as CSV"}, "evidence": "README.md"}}]}));
    let channel = Arc::new(RecordingChannel::default());
    let mut d = daemon(
        &env,
        Services {
            github: Some(Arc::new(always_passing(&env, requiring_test()))),
            channel: channel.clone(),
            tracker: Some(support::linear(Arc::new(RecordingTracker::default()))),
            secrets: Vec::new(),
        },
    );
    d.begin_issue(&support::new_issue("ACME-1", "Export", vec![]))
        .unwrap();
    let question = |d: &Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Spec && x.status == DecisionStatus::Pending)
    };
    run_until(&mut d, 30, |_| {}, |d| question(d).is_some());
    let asked = question(&d).unwrap();
    let answers = env.state().join("sources/answers");
    let _ = std::fs::remove_dir_all(&answers);
    std::fs::write(&answers, "not a directory").unwrap();

    channel.push_event(channel.reply_to(&asked.id, "Active orders only.", OWNER));
    channel.push_event(ChannelEvent::Command {
        name: "pause".into(),
        args: String::new(),
        user: OWNER.into(),
        at: None,
    });
    let _ = d.tick();
    assert!(question(&d).is_some(), "the reply could not be taken in");
    assert!(
        d.halt_file().exists(),
        "the pause was taken in with the failed reply"
    );
}

/// What ACME-130's requirements tell the owner before their work turn.
const PREPARATION: &str = "The export reads archived orders too.";

/// The work turn of ACME-130's `step` on the board, by name, with its text.
fn work_turn(d: &Daemon, step: &str) -> Option<(String, String)> {
    d.store()
        .active_items()
        .unwrap()
        .into_iter()
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(p).unwrap())
        })
        .find(|(_, t)| {
            t.contains(&format!("step: {step}\n"))
                && t.contains("issue: ACME-130\n")
                && !t.contains("turn: prepare")
        })
}

/// The preparation notice as Slack holds it.
fn preparation(stub: &SlackStub) -> Option<Value> {
    stub.posted()
        .into_iter()
        .find(|m| m["metadata"]["event_payload"]["kind"] == "preparation")
}

/// What ACME-130's agents do: its requirements tell the owner [`PREPARATION`], their first work
/// turn waits for the test, and a later one settles a narrower outcome; its implementation then
/// runs on, so the issue stays where the requirements left it. `more` adds runs.
fn preparation_script(more: Map<String, Value>) -> Map<String, Value> {
    let saying = |outcome: &str| {
        let mut run = support::scripts::requirements("ACME-130", "small");
        run["output"]["convergence"]["outcome"] = json!(outcome);
        run
    };
    let mut first = saying("Export every order, archived ones too.");
    first["wait"] = json!(true);
    let mut script = Map::new();
    script.insert(
        "prepare:requirements@ACME-130".into(),
        json!([{"output": {"message": PREPARATION, "question": false}}]),
    );
    script.insert(
        "requirements@ACME-130".into(),
        json!([first, saying("Export active orders only.")]),
    );
    script.insert("implement@ACME-130".into(), json!([{"hang": true}]));
    script.extend(more);
    script
}

/// ACME-130 has told the owner [`PREPARATION`] and its requirements' work turn is under way.
/// Returns the daemon, its Slack, and the notice as Slack holds it.
fn preparation_told(
    env: &Env,
    more: Map<String, Value>,
) -> (Daemon, SlackStub, Arc<Slack<SlackStub>>, Value) {
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&Value::Object(preparation_script(more)));
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        env,
        slack_services(
            Arc::new(always_passing(env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.begin_issue(&support::new_issue(
        "ACME-130",
        "Export order history",
        vec![],
    ))
    .unwrap();
    run_until(
        &mut d,
        30,
        |_| {},
        |d| work_turn(d, "requirements").is_some() && preparation(&stub).is_some(),
    );
    let notice = preparation(&stub).unwrap();
    (d, stub, slack, notice)
}

/// Lets the fake agent waiting on `issue`'s `step` run on.
fn release(env: &Env, issue: &str, step: &str) {
    let root = env.fake_bin.parent().unwrap();
    std::fs::write(root.join(format!("release-{issue}-{step}")), "").unwrap();
}

/// How many lead turns have been filed for the owner's messages.
fn conversation_turns(env: &Env) -> usize {
    env.events()
        .iter()
        .filter(|e| e["event"] == "filed" && e["step"] == "conversation")
        .count()
}

/// The texts posted in the thread of `thread` that Slack accepted.
fn thread_posts(stub: &SlackStub, thread: &str) -> Vec<String> {
    stub.posted()
        .into_iter()
        .filter(|m| m["thread_ts"] == thread)
        .map(|m| m["text"].as_str().unwrap().to_owned())
        .collect()
}

/// The archived items of `issue`'s `step` that were work turns, oldest first.
fn archived_work_turns(env: &Env, issue: &str, step: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(env.state().join("board/archive"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(p).unwrap())
        })
        .filter(|(_, t)| {
            t.contains(&format!("step: {step}\n"))
                && t.contains(&format!("issue: {issue}\n"))
                && !t.contains("turn: prepare")
        })
        .collect();
    found.sort();
    found
}

/// Where the owner's message `ts` in thread `thread` is kept for `issue`'s work.
fn owner_source(env: &Env, issue: &str, thread: &str, ts: &str) -> std::path::PathBuf {
    env.state().join(format!(
        "sources/answers/{issue}-owner-{}-{}.md",
        thread.replace('.', "-"),
        ts.replace('.', "-")
    ))
}

// AC: docs/design/owner-replies-design.md § Acceptance Criteria: "When the owner asks about a
//     Preparation message, the lead answers in its thread. The original assignment can finish and
//     its result can advance."
// Behavior: ACME-130's requirements post a preparation notice and their work turn runs -> the
//     owner asks under the notice -> the work turn finishes while the lead judges the question, and
//     its result waits -> the lead explains in the thread -> the same result is taken, once.
// @lane: integration
// @dependency: Slack channel, daemon, flow, store, fake agent
#[test]
fn a_question_under_a_preparation_notice_is_answered_there_and_the_step_under_way_finishes_once() {
    let env = Env::new();
    let explanation = "Archived orders are in the export, so your download grows with them.";
    let mut more = Map::new();
    more.insert(
        "conversation".into(),
        json!([{"wait": true, "output": {"reply": explanation}}]),
    );
    let (mut d, stub, slack, notice) = preparation_told(&env, more);
    let thread = notice["ts"].as_str().unwrap().to_owned();

    deliver(
        &slack,
        &[message(
            OWNER,
            "What does that mean for me?",
            "1800000100.000001",
            Some(&thread),
        )],
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    release(&env, "ACME-130", "requirements");
    run_until(
        &mut d,
        30,
        |_| {},
        |d| work_turn(d, "requirements").is_some_and(|(_, t)| t.contains("status: done")),
    );
    ticks(&mut d, 3);
    assert_eq!(
        stage(&d, "ACME-130"),
        Stage::running(Step::Requirements),
        "the finished work turn waits while the lead judges the owner's message"
    );

    release(&env, "none", "conversation");
    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-130") == Stage::running(Step::Implement),
    );

    assert_eq!(thread_posts(&stub, &thread), [explanation]);
    assert_eq!(
        support::scripts::filed_steps(&env, "ACME-130"),
        ["requirements", "implement"]
    );
    assert_eq!(
        d.issue("ACME-130").unwrap().unwrap().answers,
        [] as [String; 0],
        "an explanation gives the work no words"
    );
}

// AC: docs/design/owner-replies-design.md § Acceptance Criteria: "When the factory receives a
//     correction in that thread before accepting the assignment's result, subsequent work receives
//     the owner's correction and uses the corrected result."
// Behavior: ACME-130's requirements post a preparation notice and their work turn runs -> the
//     owner corrects the premise under the notice -> the work turn finishes with the obsolete result
//     while the lead judges -> the lead gives the correction to that work turn -> it is replaced by
//     a work turn with the owner's words, and only the replacement's result is taken.
// @lane: integration
// @dependency: Slack channel, daemon, flow, store, fake agent
#[test]
fn a_correction_under_a_preparation_notice_replaces_the_step_and_only_the_replacement_is_taken() {
    let env = Env::new();
    let (mut d, stub, slack, notice) = preparation_told(&env, Map::new());
    let thread = notice["ts"].as_str().unwrap().to_owned();
    let (first, _) = work_turn(&d, "requirements").unwrap();
    let mut more = Map::new();
    more.insert(
        "conversation".into(),
        json!([{"wait": true, "output": {"action": "correct", "issue": "ACME-130", "assignment": first}}]),
    );
    env.script_agents(&Value::Object(preparation_script(more)));
    let correction = "That assumption is wrong: archived orders stay out of the export.";

    deliver(
        &slack,
        &[message(
            OWNER,
            correction,
            "1800000101.000001",
            Some(&thread),
        )],
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    release(&env, "ACME-130", "requirements");
    run_until(
        &mut d,
        30,
        |_| {},
        |d| work_turn(d, "requirements").is_some_and(|(_, t)| t.contains("status: done")),
    );
    release(&env, "none", "conversation");
    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-130") == Stage::running(Step::Implement),
    );

    let record = d.issue("ACME-130").unwrap().unwrap();
    let taken: Value =
        serde_json::from_str(&std::fs::read_to_string(&record.outputs["requirements"]).unwrap())
            .unwrap();
    assert_eq!(
        taken["convergence"]["outcome"],
        "Export active orders only."
    );
    assert_eq!(
        support::scripts::filed_steps(&env, "ACME-130"),
        ["requirements", "requirements", "implement"]
    );
    let turns = archived_work_turns(&env, "ACME-130", "requirements");
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0].0, first);
    let source = owner_source(&env, "ACME-130", &thread, "1800000101.000001");
    assert!(
        turns[1].1.contains(&source.display().to_string()),
        "{}",
        turns[1].1
    );
    let words = std::fs::read_to_string(&source).unwrap();
    assert!(
        words.starts_with(&format!("# The owner's words in Slack\n\n{correction}\n")),
        "{words}"
    );
    assert!(
        words.contains(&format!(
            "## The factory's message they replied under\n\nACME-130: Export order history\n\n{PREPARATION}"
        )),
        "{words}"
    );
    assert_eq!(
        stub.posted()
            .iter()
            .filter(|m| m["metadata"]["event_payload"]["kind"] == "preparation")
            .count(),
        1,
        "the replacement goes on as the work turn, with no second preparation"
    );
    assert_eq!(
        thread_posts(&stub, &thread),
        [
            "ACME-130's requirements starts again with your words; the run that was under way was stopped."
        ]
    );
}

/// The targets the lead's turn in the thread of `thread` was shown, by its turn's place.
fn shown_targets(env: &Env, thread: &str, turn: usize) -> Value {
    let suffix = format!(
        "conversation-{}-{turn}-targets.json",
        thread.replace('.', "-")
    );
    let dir = env.state().join("sources/conversations");
    let path = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(&suffix))
        .unwrap_or_else(|| panic!("no {suffix} in {}", dir.display()));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// What a turn's targets show of `key`.
fn shown_issue(targets: &Value, key: &str) -> Value {
    targets["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["issue"] == key)
        .cloned()
        .unwrap_or_else(|| panic!("{key} is not shown: {targets}"))
}

/// The names of the items on the board for `issue`.
fn board_items(d: &Daemon, issue: &str) -> Vec<String> {
    let mut names: Vec<String> = d
        .store()
        .active_items()
        .unwrap()
        .into_iter()
        .filter(|p| {
            std::fs::read_to_string(p)
                .unwrap()
                .contains(&format!("issue: {issue}\n"))
        })
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// ACME-130's first run told the owner its preparation notice, was canceled and released, and the
/// key was begun again in a later sprint. Returns the daemon, its Slack, the first run's notice
/// thread and the first run's record as it was before the cancel.
fn begun_again_after_a_told_run(
    env: &Env,
    more: Map<String, Value>,
) -> (
    Daemon,
    SlackStub,
    Arc<Slack<SlackStub>>,
    String,
    IssueRecord,
) {
    env.record_sprint();
    let (mut d, stub, slack, a_notice) = preparation_told(env, more);
    let a_thread = a_notice["ts"].as_str().unwrap().to_owned();
    let run_a = d.issue("ACME-130").unwrap().unwrap();
    support::request_cancel(d.store(), "ACME-130", "Not needed.");
    // The first run's work turn waits for the test; its end lets the release finish.
    release(env, "ACME-130", "requirements");
    run_until(
        &mut d,
        30,
        |_| {},
        |d| d.issue("ACME-130").unwrap().is_none(),
    );
    d.begin_issue(&IssueRecord::new(
        "ACME-130",
        "Export order history",
        vec![],
        "20261102-090000",
    ))
    .unwrap();
    (d, stub, slack, a_thread, run_a)
}

// AC: docs/design/issue-record-lifetime-design.md "When the owner replies without a mention under a
//     factory message about a key, and that message was posted before the key's working record
//     began, the turn shall see the run that message was posted for, which has ended"; owner-replies
//     Candidate-001: the root supplies the subject, and an ended subject has no eligible assignment.
// Behavior: ACME-130's first run posts its preparation notice (A) -> the owner cancels it and its
//     release moves the record to history -> ACME-130 is begun again in a later sprint, posts its
//     own preparation notice (B) and its implementation is filed -> a plain reply under A -> the
//     turn's targets show ACME-130 as Dropped with no assignments, and their record reference reads
//     run A (its begun_at, Dropped); the lead's correction of B's implementation is reported as ended, and B's items and filed steps are unchanged -> a plain
//     reply under B lists B's implementation among ACME-130's assignments, with the working record
//     as its record (control).
// @lane: integration
// @dependency: Slack channel, daemon, conversation, corrections, history, fake agent
#[test]
fn a_reply_under_an_earlier_runs_notice_sees_that_run_ended_and_reaches_nothing_of_the_current_run()
{
    let env = Env::new();
    let (mut d, stub, slack, a_thread, run_a) = begun_again_after_a_told_run(&env, Map::new());
    let preparations = |stub: &SlackStub| {
        stub.posted()
            .into_iter()
            .filter(|m| m["metadata"]["event_payload"]["kind"] == "preparation")
            .collect::<Vec<_>>()
    };
    run_until(
        &mut d,
        30,
        |_| {},
        |d| preparations(&stub).len() == 2 && work_turn(d, "implement").is_some(),
    );
    let b_thread = preparations(&stub)[1]["ts"].as_str().unwrap().to_owned();
    let (implementation, _) = work_turn(&d, "implement").unwrap();
    let mut more = Map::new();
    more.insert(
        "conversation".into(),
        json!([
            {"output": {"action": "correct", "issue": "ACME-130", "assignment": implementation}},
            {"output": {"reply": "Its implementation is under way."}}
        ]),
    );
    env.script_agents(&Value::Object(preparation_script(more)));
    let items = board_items(&d, "ACME-130");
    let filed = support::scripts::filed_steps(&env, "ACME-130");
    let ended = "ACME-130 has ended, so nothing was changed.";

    deliver(
        &slack,
        &[message(
            OWNER,
            "Leave archived orders out.",
            "1800000300.000001",
            Some(&a_thread),
        )],
    );
    run_until(
        &mut d,
        30,
        |_| {},
        |_| thread_posts(&stub, &a_thread).iter().any(|p| p == ended),
    );

    let shown = shown_issue(&shown_targets(&env, &a_thread, 0), "ACME-130");
    assert_eq!(shown["stage"], json!(Stage::Dropped));
    assert_eq!(shown["assignments"], json!([]));
    let a_record: Value =
        serde_json::from_str(&std::fs::read_to_string(shown["record"].as_str().unwrap()).unwrap())
            .unwrap();
    assert_eq!(a_record["begun_at"], json!(run_a.begun_at));
    assert_eq!(a_record["flow"]["stage"], json!(Stage::Dropped));
    assert_eq!(thread_posts(&stub, &a_thread), [ended]);
    assert_eq!(board_items(&d, "ACME-130"), items);
    assert_eq!(support::scripts::filed_steps(&env, "ACME-130"), filed);
    assert_eq!(
        d.issue("ACME-130").unwrap().unwrap().answers,
        [] as [String; 0]
    );

    deliver(
        &slack,
        &[message(
            OWNER,
            "How is it going?",
            "1800000301.000001",
            Some(&b_thread),
        )],
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 2);

    let shown = shown_issue(&shown_targets(&env, &b_thread, 0), "ACME-130");
    assert_eq!(shown["stage"], json!(Stage::running(Step::Implement)));
    assert_eq!(
        shown["record"],
        json!(
            env.state()
                .join("issues/ACME-130.json")
                .display()
                .to_string()
        )
    );
    assert!(
        shown["assignments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["reference"] == implementation.as_str()),
        "{shown}"
    );
}

// AC: docs/design/issue-record-lifetime-design.md Selected Design §9: a thread about an earlier run
//     reaches only that run; the later run of the key is reached through its own messages or a
//     mention.
// Behavior: ACME-130's first run posts its preparation notice (A) and is canceled and released ->
//     ACME-130 is begun again and its requirements ask the owner a question -> a plain reply under A
//     whose lead turn answers that question -> the turn's targets list no question of ACME-130, the
//     thread is told nothing was done, and the question stays pending with no answer -> a mention
//     outside that thread lists it among the decisions (control).
// @lane: integration
// @dependency: Slack channel, decisions store, daemon, conversation, corrections, history, fake agent
#[test]
fn a_reply_under_an_earlier_runs_notice_cannot_answer_the_current_runs_question() {
    let env = Env::new();
    let ask = json!({"output": {
        "decision": "ask", "question": "Should the export include archived orders?",
        "structuralScale": "small", "convergence": {"outcome": "Orders export as CSV"}, "evidence": "README.md"}});
    let mut first = ask.clone();
    first["wait"] = json!(true);
    // Whether the canceled first run's turn started its agent or not, the second run asks.
    let mut more = Map::new();
    more.insert("requirements@ACME-130".into(), json!([first, ask]));
    let (mut d, stub, slack, a_thread, _) = begun_again_after_a_told_run(&env, more.clone());
    let open = |d: &Daemon| {
        d.decisions().unwrap().into_iter().find(|x| {
            x.issue.as_deref() == Some("ACME-130")
                && x.kind == DecisionKind::Spec
                && x.status == DecisionStatus::Pending
        })
    };
    run_until(&mut d, 30, |_| {}, |d| open(d).is_some());
    let question = open(&d).unwrap();
    more.insert(
        "conversation".into(),
        json!([
            {"output": {"action": "answer", "decision": question.id}},
            {"output": {"reply": "It waits on your answer."}}
        ]),
    );
    env.script_agents(&Value::Object(preparation_script(more)));
    let refused = format!(
        "Nothing was done: {} is not a question waiting on your answer.",
        question.id
    );

    deliver(
        &slack,
        &[message(
            OWNER,
            "Active orders only.",
            "1800000300.000001",
            Some(&a_thread),
        )],
    );
    run_until(
        &mut d,
        30,
        |_| {},
        |_| thread_posts(&stub, &a_thread).contains(&refused),
    );

    let targets = shown_targets(&env, &a_thread, 0);
    assert!(
        targets["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|q| q["issue"] != "ACME-130"),
        "{targets}"
    );
    assert_eq!(thread_posts(&stub, &a_thread), [refused]);
    let after = decision(&d, &question.id);
    assert_eq!(after.status, DecisionStatus::Pending);
    assert_eq!(after.answer, None);

    let elsewhere = "1800000301.000001";
    deliver(
        &slack,
        &mention(OWNER, "What does ACME-130 need?", elsewhere, None),
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 2);

    let targets = shown_targets(&env, elsewhere, 0);
    assert!(
        targets["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|q| q["decision"] == question.id.as_str()),
        "{targets}"
    );
}

// AC: docs/design/owner-replies-design.md § Acceptance Criteria: "When the owner requests a change
//     at a merge wait, the selected work receives the correction, superseded approvals cannot
//     merge the change, and the thread identifies the action taken."; "If ... delivery fails, then
//     ... A response reporting an action agrees with the daemon's recorded outcome."
// Behavior: ACME-125, a small issue, waits on its merge request -> the owner asks for a change in
//     its thread -> the lead sends the issue back to its implementation while Slack refuses posts ->
//     the request is superseded and an Approve press on it merges nothing -> once Slack accepts
//     posts again, the report of what happened arrives in the thread once.
// @lane: integration
// @dependency: Slack channel, decisions store, daemon, flow, gate, fake agent, FakeGitHub
#[test]
fn a_change_asked_under_a_merge_request_sends_a_small_issue_back_and_its_report_follows_once_slack_answers()
 {
    let env = Env::new();
    let mut script = Map::new();
    let mut again = implement_run("db/migrations/0002_add_index.sql");
    again["wait"] = json!(true);
    script.insert(
        "implement@ACME-125".into(),
        json!([implement_run("db/migrations/0002_add_index.sql"), again]),
    );
    script.insert(
        "conversation".into(),
        json!([{"wait": true, "output": {"action": "correct", "issue": "ACME-125", "assignment": "implement"}}]),
    );
    let (mut d, gh, stub, slack) = held_merge(&env, "", script);
    let asked = pending_merge_request(&d).unwrap();
    let request = stub.message_of(&asked.id);
    let thread = request["ts"].as_str().unwrap().to_owned();
    let change = "The index must be partial: active orders only.";

    deliver(
        &slack,
        &[message(OWNER, change, "1800000200.000001", Some(&thread))],
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    stub.fail("chat.postMessage", true);
    release(&env, "none", "conversation");
    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-125") == Stage::running(Step::Implement),
    );

    let superseded = merge_requests(&d)
        .into_iter()
        .find(|x| x.id == asked.id)
        .unwrap();
    assert_eq!(superseded.status, DecisionStatus::Superseded);
    deliver(&slack, &[press_on(&request, "approve", OWNER)]);
    ticks(&mut d, 3);
    assert_nothing_counted(&env, &gh, "the request the change superseded");
    assert_eq!(thread_posts(&stub, &thread), [] as [String; 0]);

    stub.fail("chat.postMessage", false);
    ticks(&mut d, 3);
    assert_eq!(
        thread_posts(&stub, &thread),
        [
            "ACME-125 goes back to its implementation with your words; the work after it runs again, through its checks and the merge gate."
        ]
    );
    assert_eq!(
        support::scripts::filed_steps(&env, "ACME-125")
            .iter()
            .filter(|s| *s == "implement")
            .count(),
        2,
        "sending the report again sends the issue back no second time"
    );
    let implementation = d
        .store()
        .active_items()
        .unwrap()
        .into_iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .find(|t| t.contains("step: implement\n"))
        .expect("the implementation runs again");
    let source = owner_source(&env, "ACME-125", &thread, "1800000200.000001");
    assert!(
        implementation.contains(&source.display().to_string()),
        "{implementation}"
    );
    assert!(std::fs::read_to_string(source).unwrap().contains(change));
}

/// ACME-132 asks the owner a question; `conversation` is the lead's turns, given the question.
/// Returns the daemon, its Slack and the question.
fn question_asked(
    env: &Env,
    conversation: impl FnOnce(&DecisionRecord) -> Value,
) -> (Daemon, SlackStub, Arc<Slack<SlackStub>>, DecisionRecord) {
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = Map::new();
    script.insert(
        "requirements@ACME-132".into(),
        json!([{"output": {
            "decision": "ask", "question": "Should the export include archived orders?",
            "structuralScale": "small", "convergence": {"outcome": "Orders export as CSV"}, "evidence": "README.md"}},
            support::scripts::requirements("ACME-132", "small")]),
    );
    script.insert("implement@ACME-132".into(), json!([{"hang": true}]));
    env.script_agents(&Value::Object(script.clone()));
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        env,
        slack_services(
            Arc::new(always_passing(env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.begin_issue(&support::new_issue(
        "ACME-132",
        "Export order history",
        vec![],
    ))
    .unwrap();
    let open = |d: &Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Spec && x.status == DecisionStatus::Pending)
    };
    run_until(&mut d, 30, |_| {}, |d| open(d).is_some());
    let question = open(&d).unwrap();
    script.insert("conversation".into(), conversation(&question));
    env.script_agents(&Value::Object(script));
    (d, stub, slack, question)
}

fn decision(d: &Daemon, id: &str) -> DecisionRecord {
    d.decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.id == id)
        .unwrap()
}

// AC: docs/design/owner-replies-design.md § Acceptance Criteria: "When an owner replies to an open
//     decision that takes text, the waiting issue or sprint step receives the reply once."; "If ...
//     a second owner writes ..., then a judgment can act only on the message and work it covers."
// Behavior: ACME-132 asks the owner a question -> the owner mentions the bot with its answer, and
//     writes again while the lead judges it -> the lead answers the question with the first
//     message -> the question's answer is that message alone, by its author, and the second message
//     gets its own turn after the factory's report.
// @lane: integration
// @dependency: Slack channel, decisions store, daemon, flow, fake agent
#[test]
fn a_message_written_while_the_lead_judges_another_waits_its_turn_and_only_the_judged_one_answers()
{
    let env = Env::new();
    let later = "About a day, once its requirements are settled.";
    let (mut d, stub, slack, question) = question_asked(&env, |q| {
        json!([{"wait": true, "output": {"action": "answer", "decision": q.id}},
               {"output": {"reply": later}}])
    });
    let thread = "1800000300.000001";
    let answer = "On ACME-132's question: active orders only.";
    let second = "And how long will the export take?";

    deliver(&slack, &mention(OWNER, answer, thread, None));
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    deliver(
        &slack,
        &[message(OWNER, second, "1800000301.000001", Some(thread))],
    );
    ticks(&mut d, 3);
    assert_eq!(
        conversation_turns(&env),
        1,
        "the second message waits for the first one's turn"
    );
    release(&env, "none", "conversation");
    run_until(
        &mut d,
        30,
        |_| {},
        |_| thread_posts(&stub, thread).len() == 2,
    );

    let answered = decision(&d, &question.id).answer.unwrap();
    assert_eq!(
        (
            answered.text.as_deref(),
            answered.user.as_str(),
            answered.message.as_deref()
        ),
        (Some(answer), OWNER, Some(thread))
    );
    let source = std::fs::read_to_string(
        env.state()
            .join(format!("sources/answers/{}.md", question.id)),
    )
    .unwrap();
    assert!(
        source.contains(answer) && !source.contains(second),
        "{source}"
    );
    assert_eq!(
        thread_posts(&stub, thread),
        [
            "Your message answered “ACME-132: Export order history”.",
            later
        ]
    );
    let mut turns: Vec<_> = std::fs::read_dir(env.state().join("board/archive"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("-conversation-"))
        .collect();
    turns.sort();
    let next = std::fs::read_to_string(&turns[1]).unwrap();
    let (context, handled) = next.split_once("## Message").unwrap();
    assert!(
        context.contains(answer) && context.contains("Your message answered"),
        "{next}"
    );
    assert!(handled.contains(second), "{next}");
}

// AC: docs/design/owner-replies-design.md § Applying the judgment: "A closed decision cannot
//     redirect an answer to a different question."; § Acceptance Criteria: "A response reporting an
//     action agrees with the daemon's recorded outcome."
// Behavior: ACME-132 asks the owner a question -> the owner mentions the bot with an answer -> while
//     the lead judges it, the owner answers the question in its own thread -> the lead chooses to
//     answer the question -> the question keeps the answer given in its thread, and the thread of
//     the mention says it was settled before.
// @lane: integration
// @dependency: Slack channel, decisions store, daemon, flow, fake agent
#[test]
fn an_answer_chosen_for_a_question_settled_meanwhile_changes_nothing_and_says_so() {
    let env = Env::new();
    let (mut d, stub, slack, question) = question_asked(
        &env,
        |q| json!([{"wait": true, "output": {"action": "answer", "decision": q.id}}]),
    );
    let thread = "1800000310.000001";
    let in_its_thread = stub.message_of(&question.id)["ts"]
        .as_str()
        .unwrap()
        .to_owned();

    deliver(
        &slack,
        &mention(OWNER, "Active orders only, for ACME-132.", thread, None),
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    deliver(
        &slack,
        &[message(
            OWNER,
            "Archived orders too.",
            "1800000311.000001",
            Some(&in_its_thread),
        )],
    );
    run_until(
        &mut d,
        30,
        |_| {},
        |d| decision(d, &question.id).status == DecisionStatus::Answered,
    );
    release(&env, "none", "conversation");
    run_until(
        &mut d,
        30,
        |_| {},
        |_| !thread_posts(&stub, thread).is_empty(),
    );

    assert_eq!(
        decision(&d, &question.id).answer.unwrap().text.as_deref(),
        Some("Archived orders too.")
    );
    assert_eq!(
        thread_posts(&stub, thread),
        [
            "“ACME-132: Export order history” was settled before your message reached it, so nothing changed."
        ]
    );
    assert_eq!(
        conversation_turns(&env),
        1,
        "the message is not judged again toward another question"
    );
}

// AC: docs/design/issue-record-lifetime-design.md § Acceptance Criteria: "When the owner replies
//     without a mention under a factory message about a key, and that message was posted before the
//     key's working record began ... No correction from that turn shall reach the current run"; § 9:
//     "a message posted for one run acts only on that run".
// Behavior: the owner corrects ACME-130's requirements under its preparation notice -> the lead
//     gives the correction to the work turn -> the words cannot be written, so the chosen action
//     stays kept -> another run of ACME-130 replaces the one the turn was shown (its working record
//     begins anew, as a cancel, a reopen and a new sprint leave it) -> the words can be written again
//     -> the thread is told ACME-130 has ended, no item is filed or replaced, and the new run holds
//     none of the owner's words.
// @lane: integration
// @dependency: Slack channel, daemon, store, fake agent
#[test]
fn a_kept_correction_does_not_reach_a_later_run_of_its_issue() {
    a_kept_correction_finds_its_run_ended(|later| {
        later.begun_at = "2099-01-01T00:00:00Z".into();
        later.answers.clear();
    });
}

// AC: docs/design/owner-replies-design.md § The lead's turn: an issue that has ended is reported
//     as ended; docs/design/issue-record-lifetime-design.md § 9: the kept action acts only on the
//     run it was shown.
// Behavior: as above, but the run the turn was shown ends as merged and its release has not yet
//     removed its working record (same `begun_at`) when the words can be written again -> the
//     thread is told ACME-130 has ended, no item is filed or replaced, and the ended run gains none
//     of the owner's words.
// @lane: integration
// @dependency: Slack channel, daemon, store, fake agent
#[test]
fn a_kept_correction_does_not_reach_its_run_once_it_ended_before_its_release() {
    a_kept_correction_finds_its_run_ended(|ended| {
        ended.flow.stage = Stage::Merged;
        ended.answers.clear();
    });
}

// AC: docs/design/issue-record-lifetime-design.md § 9: "a message posted for one run acts only on
//     that run"; security review S004: a general mention judged again after its run ends.
// Behavior: the owner mentions the factory outside any thread to correct ACME-130's requirements
//     -> while the lead's turn runs, another run of ACME-130 replaces the one the turn was shown ->
//     the lead's choice no longer matches, so the message is judged again -> that turn is not shown
//     the later run, so the lead's same choice changes nothing: no item is filed or replaced and
//     the later run holds none of the owner's words.
// @lane: integration
// @dependency: Slack channel, daemon, store, fake agent
#[test]
fn a_mention_judged_again_after_its_run_ended_does_not_reach_the_later_run() {
    let env = Env::new();
    let (mut d, stub, slack, _) = preparation_told(&env, Map::new());
    let (first, _) = work_turn(&d, "requirements").unwrap();
    let choice = json!({"action": "correct", "issue": "ACME-130", "assignment": first});
    let mut more = Map::new();
    more.insert(
        "conversation".into(),
        json!([{"wait": true, "output": choice}, {"output": choice}]),
    );
    env.script_agents(&Value::Object(preparation_script(more)));
    let said = "1800000400.000001";
    deliver(
        &slack,
        &mention(
            OWNER,
            "ACME-130: archived orders stay out of the export.",
            said,
            None,
        ),
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    let mut later = d.issue("ACME-130").unwrap().unwrap();
    later.begun_at = "2099-01-01T00:00:00Z".into();
    later.answers.clear();
    d.store()
        .write_record("issues/ACME-130.json", &later)
        .unwrap();
    let filed = support::scripts::filed_steps(&env, "ACME-130");

    release(&env, "none", "conversation");
    run_until(
        &mut d,
        30,
        |_| {},
        |_| !thread_posts(&stub, said).is_empty(),
    );
    ticks(&mut d, 3);

    assert_eq!(conversation_turns(&env), 2, "judged again");
    // The first turn was shown the run the owner wrote about, the second is shown no ACME-130.
    let dir = env.state().join("sources/conversations");
    let showing: Vec<bool> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with("-targets.json"))
        .map(|p| {
            let targets: Value =
                serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
            targets["issues"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["issue"] == "ACME-130")
        })
        .collect();
    assert_eq!(showing.len(), 2);
    assert_eq!(showing.iter().filter(|shows| **shows).count(), 1);
    assert_eq!(
        thread_posts(&stub, said),
        ["Nothing was done: ACME-130 is not an issue this thread can change."]
    );
    assert_eq!(support::scripts::filed_steps(&env, "ACME-130"), filed);
    assert_eq!(
        d.issue("ACME-130").unwrap().unwrap().answers,
        [] as [String; 0]
    );
}

/// The owner's correction for ACME-130 is kept because its words cannot be written; `change`
/// then ends the run the turn was shown; once the words can be written, nothing reaches the
/// working record.
fn a_kept_correction_finds_its_run_ended(change: impl FnOnce(&mut IssueRecord)) {
    let env = Env::new();
    let (mut d, stub, slack, notice) = preparation_told(&env, Map::new());
    let thread = notice["ts"].as_str().unwrap().to_owned();
    let (first, _) = work_turn(&d, "requirements").unwrap();
    let mut more = Map::new();
    more.insert(
        "conversation".into(),
        json!([{"wait": true, "output": {"action": "correct", "issue": "ACME-130", "assignment": first}}]),
    );
    env.script_agents(&Value::Object(preparation_script(more)));
    deliver(
        &slack,
        &[message(
            OWNER,
            "Archived orders stay out of the export.",
            "1800000400.000001",
            Some(&thread),
        )],
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    let answers = env.state().join("sources/answers");
    let _ = std::fs::remove_dir_all(&answers);
    std::fs::write(&answers, "not a directory").unwrap();
    release(&env, "none", "conversation");
    let kept = || {
        let c: Value = serde_json::from_str(
            &std::fs::read_to_string(env.isolated().join(format!("conversations/{thread}.json")))
                .unwrap(),
        )
        .unwrap();
        !c["effect"].is_null()
    };
    run_until(&mut d, 30, |_| {}, |_| kept());
    let mut record = d.issue("ACME-130").unwrap().unwrap();
    change(&mut record);
    d.store()
        .write_record("issues/ACME-130.json", &record)
        .unwrap();
    let filed = support::scripts::filed_steps(&env, "ACME-130");

    std::fs::remove_file(&answers).unwrap();
    run_until(
        &mut d,
        30,
        |_| {},
        |_| !thread_posts(&stub, &thread).is_empty(),
    );
    ticks(&mut d, 3);

    assert_eq!(
        thread_posts(&stub, &thread),
        ["ACME-130 has ended, so nothing was changed."]
    );
    assert_eq!(support::scripts::filed_steps(&env, "ACME-130"), filed);
    assert_eq!(
        d.issue("ACME-130").unwrap().unwrap().answers,
        [] as [String; 0]
    );
}

// AC: docs/design/owner-replies-design.md § Test Boundaries, Restart: "Interrupt an action between
//     source persistence, applying its effect and delivering its receipt. After restart observe one
//     effective answer or replacement and a recoverable receipt."
// Behavior: the owner corrects ACME-130's requirements under its preparation notice -> the lead
//     gives the correction to the work turn -> the words cannot be written, so the chosen action
//     stops after it was kept -> the factory restarts while Slack refuses posts -> the work turn is
//     replaced once -> the factory restarts again with Slack answering -> the report arrives once.
// @lane: integration
// @dependency: Slack channel, daemon, flow, store, fake agent
#[test]
fn an_action_stopped_after_it_was_chosen_is_carried_out_once_after_a_restart() {
    let env = Env::new();
    let (mut d, stub, slack, notice) = preparation_told(&env, Map::new());
    let thread = notice["ts"].as_str().unwrap().to_owned();
    let (first, _) = work_turn(&d, "requirements").unwrap();
    let mut more = Map::new();
    more.insert(
        "conversation".into(),
        json!([{"wait": true, "output": {"action": "correct", "issue": "ACME-130", "assignment": first}}]),
    );
    env.script_agents(&Value::Object(preparation_script(more)));
    deliver(
        &slack,
        &[message(
            OWNER,
            "Archived orders stay out of the export.",
            "1800000400.000001",
            Some(&thread),
        )],
    );
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    let answers = env.state().join("sources/answers");
    let _ = std::fs::remove_dir_all(&answers);
    std::fs::write(&answers, "not a directory").unwrap();
    release(&env, "none", "conversation");
    let kept = || {
        let c: Value = serde_json::from_str(
            &std::fs::read_to_string(env.isolated().join(format!("conversations/{thread}.json")))
                .unwrap(),
        )
        .unwrap();
        !c["effect"].is_null()
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !kept() {
        assert!(
            std::time::Instant::now() < deadline,
            "the action was not kept"
        );
        let _ = d.tick();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    drop(d);
    std::fs::remove_file(&answers).unwrap();
    let restarted = || {
        let mut d = daemon(
            &env,
            slack_services(
                Arc::new(always_passing(&env, requiring_test())),
                slack.clone(),
                Arc::new(RecordingTracker::default()),
            ),
        );
        d.recover().unwrap();
        d
    };

    stub.fail("chat.postMessage", true);
    let mut d = restarted();
    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-130") == Stage::running(Step::Implement),
    );
    assert_eq!(thread_posts(&stub, &thread), [] as [String; 0]);
    drop(d);
    stub.fail("chat.postMessage", false);
    let mut d = restarted();
    run_until(
        &mut d,
        30,
        |_| {},
        |_| !thread_posts(&stub, &thread).is_empty(),
    );
    ticks(&mut d, 3);

    assert_eq!(
        support::scripts::filed_steps(&env, "ACME-130"),
        ["requirements", "requirements", "implement"]
    );
    let source = owner_source(&env, "ACME-130", &thread, "1800000400.000001");
    assert_eq!(
        d.issue("ACME-130").unwrap().unwrap().answers,
        [source.display().to_string()]
    );
    assert_eq!(
        thread_posts(&stub, &thread),
        [
            "ACME-130's requirements starts again with your words; the run that was under way was stopped."
        ]
    );
}

// AC: docs/design/owner-replies-design.md § Persistence and failure: "The issue transition or
//     decision answer records that identity in the same write as its effect."; § Test Boundaries,
//     Restart: "After restart observe one effective answer ... and a recoverable receipt."
// Behavior: ACME-132 asks the owner a question -> the owner answers it in a mention -> the waiting
//     step takes the answer, and recording the question answered fails -> the factory restarts ->
//     the question is recorded answered with no second answer to the step, and the report arrives.
// @lane: integration
// @dependency: Slack channel, decisions store, daemon, flow, fake agent
#[test]
fn an_answer_stopped_before_its_question_was_recorded_answered_is_finished_once_after_a_restart() {
    let env = Env::new();
    let (mut d, stub, slack, question) = question_asked(
        &env,
        |q| json!([{"wait": true, "output": {"action": "answer", "decision": q.id}}]),
    );
    let thread = "1800000600.000001";
    let answer = "Active orders only, for ACME-132.";
    deliver(&slack, &mention(OWNER, answer, thread, None));
    run_until(&mut d, 30, |_| {}, |_| conversation_turns(&env) == 1);
    // The decision is written through a temporary file beside it; a directory there fails the
    // write while the decision still reads.
    let blocked = env
        .isolated()
        .join(format!("decisions/{}.tmp", question.id));
    std::fs::create_dir_all(&blocked).unwrap();
    release(&env, "none", "conversation");
    let requirements = |env: &Env| {
        support::scripts::filed_steps(env, "ACME-132")
            .iter()
            .filter(|s| *s == "requirements")
            .count()
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while requirements(&env) < 2 {
        assert!(
            std::time::Instant::now() < deadline,
            "the answer did not reach the step"
        );
        let _ = d.tick();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(decision(&d, &question.id).status, DecisionStatus::Pending);
    drop(d);
    std::fs::remove_dir(&blocked).unwrap();

    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.recover().unwrap();
    run_until(
        &mut d,
        30,
        |_| {},
        |_| !thread_posts(&stub, thread).is_empty(),
    );
    ticks(&mut d, 3);

    let answered = decision(&d, &question.id).answer.unwrap();
    assert_eq!(
        (answered.text.as_deref(), answered.message.as_deref()),
        (Some(answer), Some(thread))
    );
    assert_eq!(requirements(&env), 2, "the step took the answer once");
    let source = env
        .state()
        .join(format!("sources/answers/{}.md", question.id))
        .display()
        .to_string();
    assert_eq!(
        d.issue("ACME-132")
            .unwrap()
            .unwrap()
            .answers
            .iter()
            .filter(|a| **a == source)
            .count(),
        1
    );
    assert_eq!(
        thread_posts(&stub, thread),
        ["Your message answered “ACME-132: Export order history”."]
    );
}

// AC: docs/design/owner-replies-design.md § Test Boundaries, Slack adapter contract: "A different
//     repository using the same bot and an operational notice cannot supply that origin."; § Receiving
//     a reply: "Other roots, including error and pause notices ... A plain reply alone has no work
//     effect."
// Behavior: the same bot posts another factory's preparation notice and an error notice -> the
//     owner replies under each without a mention -> no conversation starts.
// @lane: integration
// @dependency: Slack channel, daemon, store
#[test]
fn replies_under_another_factorys_notice_or_an_error_notice_start_no_conversation() {
    use ovenspring_integrations::channel::{Channel, Notice, NoticeKind, Origin, Subject};

    let env = Env::new();
    env.configure(CONFIG);
    env.script_agents(&json!({"conversation": [{"output": {"reply": "Not mine to answer."}}]}));
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    let notice = |kind, text: &str, origin| Notice {
        kind,
        issue: None,
        text: text.into(),
        preview: false,
        marker: None,
        thread: None,
        origin,
    };
    let other = stub.channel();
    let foreign = other
        .post_notice(&notice(
            NoticeKind::Preparation,
            "ACME-130: Export order history\n\nArchived orders are included.",
            Some(Origin {
                factory: "acme/back-office".into(),
                subject: Subject::Issue("ACME-130".into()),
            }),
        ))
        .unwrap();
    let error = other
        .post_notice(&notice(
            NoticeKind::ErrorStarted,
            "**Error: GitHub isn't answering.**",
            None,
        ))
        .unwrap();

    deliver(
        &slack,
        &[
            message(
                OWNER,
                "That assumption is wrong.",
                "1800000500.000001",
                Some(&foreign.ts),
            ),
            message(OWNER, "Is it fixed?", "1800000501.000001", Some(&error.ts)),
        ],
    );
    ticks(&mut d, 5);

    assert_eq!(conversation_turns(&env), 0);
    assert_eq!(thread_posts(&stub, &foreign.ts), [] as [String; 0]);
    assert_eq!(thread_posts(&stub, &error.ts), [] as [String; 0]);
}

/// ACME-140, a medium issue, whose design review raised I001, the designer applied it, and the
/// review's recheck maintained it once. The designer's second correction of I001 is under way
/// when the owner asks for a change to the design and the lead sends the issue back to it. The
/// rerun design reports `rerun_dispositions`; the design review's next run maintains I001 again.
/// Returns the daemon once the rerun design has ended, with the record's `design` output as it
/// stood before the owner's words.
fn design_revised_while_its_maintained_finding_is_corrected(
    env: &Env,
    rerun_dispositions: Value,
) -> (Daemon, String) {
    env.configure(CONFIG);
    env.add_branch("develop");
    let doc = "docs/design/ACME-140.md";
    let design = |content: &str, dispositions: Value| {
        json!({"change": {"path": doc, "content": content},
               "output": {"status": "completed", "documentType": "DesignDoc", "path": doc,
                          "dispositions": dispositions}})
    };
    let applied = |reason: &str| json!([{"id": "I001", "disposition": "apply", "reason": reason}]);
    let mut script = support::scripts::designed("ACME-140", &[], &[("01", "")]);
    script.insert(
        "design@ACME-140".into(),
        json!([
            design("# ACME-140\n", json!([])),
            design("Archived orders stay out.\n", applied("the archive rule was missing")),
            {"hang": true},
            design("Active orders only.\n", rerun_dispositions),
        ]),
    );
    let reconciled = json!({"output": {"verdict": {"decision": "needs_revision"}, "issues": [],
        "prior_feedback_reconciliation": [{"id": "I001", "prior_disposition": "apply",
            "status": "maintained", "evidence": "the export still reads archived orders"}]}});
    script.insert(
        "design-review@ACME-140".into(),
        json!([
            {"output": {"verdict": {"decision": "needs_revision"}, "issues": [
                {"id": "I001", "description": "The export's archive rule is unstated",
                 "correction": "State which orders the export reads"}]}},
            reconciled,
            reconciled,
        ]),
    );
    script.insert("exception@ACME-140".into(), json!([{"hang": true}]));
    script.insert(
        "conversation".into(),
        json!([{"output": {"action": "correct", "issue": "ACME-140", "work": "redesign"}}]),
    );
    env.script_agents(&Value::Object(script));
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut d = daemon(
        env,
        slack_services(
            Arc::new(always_passing(env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.begin_issue(&support::new_issue("ACME-140", "Export orders", vec![]))
        .unwrap();
    let designs = |env: &Env| {
        support::scripts::filed_steps(env, "ACME-140")
            .iter()
            .filter(|s| *s == "design")
            .count()
    };
    // The hanging design writes its pids file only after it has taken the script's third run, so
    // the replacement the owner's words start takes the fourth.
    let hanging = env
        .fake_bin
        .parent()
        .unwrap()
        .join("pids-ACME-140-design.json");
    run_until(
        &mut d,
        60,
        |_| {},
        |d| hanging.exists() && stage(d, "ACME-140") == Stage::running(Step::Design),
    );
    let before = d.issue("ACME-140").unwrap().unwrap().outputs["design"].clone();

    deliver(
        &slack,
        &mention(
            OWNER,
            "ACME-140 should export active orders only.",
            "1800000400.000001",
            None,
        ),
    );
    run_until(
        &mut d,
        60,
        |_| {},
        |d| designs(env) == 4 && stage(d, "ACME-140") != Stage::running(Step::Design),
    );
    (d, before)
}

/// The JSON file an item's input entry `name` points to.
fn input_json(item: &str, name: &str) -> Value {
    let path = item
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{name}: ")))
        .unwrap_or_else(|| panic!("no {name} in {item}"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

// AC: GH-87 Maintained-twice stop: "When a document check maintains applied finding A once and
//     the owner revises that document while its correction or recheck runs, the author's rerun
//     shall receive A in correction_findings, and the check's next run shall carry
//     prior_feedback holding A with the author's new disposition. If it maintains A, then the
//     flow shall file exception with Cause::Unsettled { step: <that check> }."
// Behavior: ACME-140's design review maintains I001 once -> while the designer corrects it again,
//     the owner asks for a change and the lead revises the design -> the rerun design's item holds
//     I001 in correction_findings and its output disposes of I001 -> the design review's next item
//     holds prior_feedback with I001 and that new disposition -> its maintain stops the issue as
//     an unsettled design review.
// @lane: integration
// @dependency: Slack channel, daemon, flow, handoff, fake agent, FakeGitHub
#[test]
fn a_design_finding_maintained_before_the_owners_revision_is_reconciled_and_stops_when_maintained_again()
 {
    let env = Env::new();
    let (mut d, _) = design_revised_while_its_maintained_finding_is_corrected(
        &env,
        json!([{"id": "I001", "disposition": "apply", "reason": "only active orders are read now"}]),
    );
    run_until(
        &mut d,
        60,
        |_| {},
        |d| matches!(stage(d, "ACME-140"), Stage::Exception { .. }),
    );

    let rerun = &support::scripts::filed_items(&env, "ACME-140", "design")[3];
    let handed = input_json(rerun, "correction_findings");
    let ids: Vec<&str> = handed
        .as_array()
        .expect("correction_findings is an array")
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["I001"], "{rerun}");

    let reviews = support::scripts::filed_items(&env, "ACME-140", "design-review");
    assert_eq!(reviews.len(), 3);
    let prior = input_json(&reviews[2], "prior_feedback");
    let entries = prior.as_array().expect("prior_feedback is an array");
    assert_eq!(entries.len(), 1, "{prior}");
    assert_eq!(entries[0]["id"], "I001");
    assert_eq!(entries[0]["disposition"], "apply");
    assert_eq!(entries[0]["reason"], "only active orders are read now");
    assert!(reviews[2].contains("round: 3\n"), "{}", reviews[2]);

    assert_eq!(
        stage(&d, "ACME-140"),
        Stage::Exception {
            cause: Cause::Unsettled {
                step: Step::DesignReview
            },
            resume: None,
        }
    );
}

// AC: GH-87 Maintained-twice stop (as above) and Design § Integration Verification Points: "a
//     rerun output without A's disposition is rejected (unreadable-output naming A, the earlier
//     design output kept)".
// Behavior: the same revision -> the rerun design completes without a disposition of I001 -> the
//     daemon records `unreadable-output` for `design` naming I001, keeps the design output that
//     judged I001, and files no design review after the revision.
// @lane: integration
// @dependency: Slack channel, daemon, flow, handoff, fake agent, FakeGitHub
#[test]
fn a_rerun_design_that_leaves_a_carried_finding_undisposed_is_rejected_and_the_earlier_design_kept()
{
    let env = Env::new();
    let (d, before) = design_revised_while_its_maintained_finding_is_corrected(&env, json!([]));

    let rejected: Vec<Value> = env
        .events()
        .into_iter()
        .filter(|e| e["event"] == "unreadable-output" && e["step"] == "design")
        .collect();
    assert_eq!(rejected.len(), 1, "{rejected:?}");
    assert!(
        rejected[0]["error"].as_str().unwrap().contains("I001"),
        "{rejected:?}"
    );
    let record = d.issue("ACME-140").unwrap().unwrap();
    assert_eq!(record.outputs["design"], before);
    assert_eq!(
        support::scripts::filed_items(&env, "ACME-140", "design-review").len(),
        2,
        "no design review follows the rejected design"
    );
}
