//! The owner channel wired into the daemon: the real `Slack` channel against an in-memory stub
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

use ovenspring_core::flow::Stage;
use ovenspring_daemon::issues::IssueRecord;
use ovenspring_daemon::owner::{AnswerKind, ApprovalRecord, By, DecisionRecord, DecisionStatus};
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
use support::slack_stub::{
    SlackStub, deliver, file_url, mention, message, png_file, press_on, with_files,
};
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
        channel: Some(slack),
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
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-125") == Stage::Merged);
    let recorded = approvals(&env);
    assert_eq!(recorded.len(), 1);
    assert_eq!(
        (&recorded[0].by, recorded[0].sha.as_deref()),
        (&By::Slack(OWNER.into()), Some(sha_b.as_str()))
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
        wait_until(|| !env.records().is_empty()),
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
    run_until(&mut d, |_| {}, |_| replies().len() == 1);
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
    run_until(&mut d, |_| {}, |_| replies().len() == 2);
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
        (answer.kind, answer.by),
        (AnswerKind::Hold, By::Slack(OWNER.into()))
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
    let detail = ovenspring_daemon::history::issue_detail(d.store(), "ACME-125", None, None)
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
    run_until(&mut d, |_| {}, |d| question(d).is_some());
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
    run_until(&mut d, |_| {}, |_| lead_replies().len() == 1);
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
    run_until(&mut d, |_| {}, |_| lead_replies().len() == 2);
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
        |_| {},
        |d| {
            d.decisions()
                .unwrap()
                .iter()
                .any(|x| x.kind == DecisionKind::Design && x.status == DecisionStatus::Pending)
        },
    );
    let request = d.decisions().unwrap().remove(0);
    assert!(d.issue("ACME-125").unwrap().unwrap().resume.is_none());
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
        |_| {},
        |_| {
            support::scripts::filed_steps(&env, "ACME-125")
                .iter()
                .filter(|s| *s == "design")
                .count()
                == 2
        },
    );

    assert_eq!(
        env.events()
            .iter()
            .filter(|e| e["event"] == "filed"
                && e["issue"] == "ACME-125"
                && e["step"] == "design"
                && e["turn"] == "prepare")
            .count(),
        2,
        "a revision starts with its own preparation"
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
        |_| {},
        |d| stage(d, "ACME-125") == Stage::running(Step::ReviewResponse),
    );

    deliver(&slack, &[press_on(&request, "approve", OWNER)]);
    ticks(&mut d, 5);

    assert_eq!(merges(&gh), [] as [String; 0]);
    assert_eq!(stage(&d, "ACME-125"), Stage::running(Step::ReviewResponse));
}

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
            channel: Some(channel.clone()),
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
    run_until(&mut d, |_| {}, |d| question(d).is_some());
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

/// A step replaced before its agent starts leaves its scripted run to the next launch.
fn waiting_turn(d: &Daemon, env: &Env, step: &str) -> bool {
    work_turn(d, step).is_some_and(|(name, _)| env.agent_waits_on("ACME-130", step, &name))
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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
    release(&env, "ACME-130", "requirements");
    run_until(
        &mut d,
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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
    release(&env, "ACME-130", "requirements");
    run_until(
        &mut d,
        |_| {},
        |d| work_turn(d, "requirements").is_some_and(|(_, t)| t.contains("status: done")),
    );
    release(&env, "none", "conversation");
    run_until(
        &mut d,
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
    let (request, _) = turns[1].1.split_once("## Result").unwrap();
    assert!(
        request.contains(correction),
        "the request carries the owner's words"
    );
    assert!(
        record.correction.is_none(),
        "a later assignment cannot inherit the correction"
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
        2,
        "the replacement starts a new dialogue with the correction"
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
    run_until(&mut d, |_| {}, |d| d.issue("ACME-130").unwrap().is_none());
    d.begin_issue(&IssueRecord::new(
        "ACME-130",
        "Export order history",
        vec![],
        "20261102-090000",
    ))
    .unwrap();
    (d, stub, slack, a_thread, run_a)
}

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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 2);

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
    run_until(&mut d, |_| {}, |d| open(d).is_some());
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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 2);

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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
    stub.fail("chat.postMessage", true);
    release(&env, "none", "conversation");
    run_until(
        &mut d,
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
    assert!(
        implementation.contains(&format!(
            "## The owner's correction\n\nThis item runs again for what the owner wrote in Slack:\n\n> {change}\n\n## Result"
        )),
        "the request states the words it runs again for: {implementation}"
    );
}

/// ACME-132 asks the owner a question; `conversation` is the lead's turns, given the question.
/// Returns the daemon, its Slack and the question.
fn question_asked(
    env: &Env,
    conversation: impl FnOnce(&DecisionRecord) -> Value,
) -> (Daemon, SlackStub, Arc<Slack<SlackStub>>, DecisionRecord) {
    let (d, stub, slack, mut questions) =
        questions_asked(env, &["ACME-132"], |q| conversation(&q[0]));
    (d, stub, slack, questions.remove(0))
}

/// Each of `keys` asks the owner a question; `conversation` is the lead's turns, given the
/// questions in the order of `keys`. Returns the daemon, its Slack and the questions.
fn questions_asked(
    env: &Env,
    keys: &[&str],
    conversation: impl FnOnce(&[DecisionRecord]) -> Value,
) -> (
    Daemon,
    SlackStub,
    Arc<Slack<SlackStub>>,
    Vec<DecisionRecord>,
) {
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = Map::new();
    for key in keys {
        script.insert(
            format!("requirements@{key}"),
            json!([{"output": {
                "decision": "ask", "question": "Should the export include archived orders?",
                "structuralScale": "small", "convergence": {"outcome": "Orders export as CSV"}, "evidence": "README.md"}},
                support::scripts::requirements(key, "small")]),
        );
        script.insert(format!("implement@{key}"), json!([{"hang": true}]));
    }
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
    for key in keys {
        d.begin_issue(&support::new_issue(key, "Export order history", vec![]))
            .unwrap();
    }
    let open = |d: &Daemon, key: &str| {
        d.decisions().unwrap().into_iter().find(|x| {
            x.kind == DecisionKind::Spec
                && x.status == DecisionStatus::Pending
                && x.issue.as_deref() == Some(key)
        })
    };
    run_until(
        &mut d,
        |_| {},
        |d| keys.iter().all(|key| open(d, key).is_some()),
    );
    let questions: Vec<DecisionRecord> = keys.iter().map(|key| open(&d, key).unwrap()).collect();
    script.insert("conversation".into(), conversation(&questions));
    env.script_agents(&Value::Object(script));
    (d, stub, slack, questions)
}

fn decision(d: &Daemon, id: &str) -> DecisionRecord {
    d.decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.id == id)
        .unwrap()
}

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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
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
    run_until(&mut d, |_| {}, |_| thread_posts(&stub, thread).len() == 2);

    let answered = decision(&d, &question.id).answer.unwrap();
    assert_eq!(
        (
            answered.text.as_deref(),
            &answered.by,
            answered.message.as_deref()
        ),
        (Some(answer), &By::Slack(OWNER.into()), Some(thread))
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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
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
        |_| {},
        |d| decision(d, &question.id).status == DecisionStatus::Answered,
    );
    release(&env, "none", "conversation");
    run_until(&mut d, |_| {}, |_| !thread_posts(&stub, thread).is_empty());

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

#[test]
fn a_kept_correction_does_not_reach_a_later_run_of_its_issue() {
    a_kept_correction_finds_its_run_ended(|later| {
        later.begun_at = "2099-01-01T00:00:00Z".into();
        later.answers.clear();
    });
}

#[test]
fn a_kept_correction_does_not_reach_its_run_once_it_ended_before_its_release() {
    a_kept_correction_finds_its_run_ended(|ended| {
        ended.flow.stage = Stage::Merged;
        ended.answers.clear();
    });
}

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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
    let mut later = d.issue("ACME-130").unwrap().unwrap();
    later.begun_at = "2099-01-01T00:00:00Z".into();
    later.answers.clear();
    d.store()
        .write_record("issues/ACME-130.json", &later)
        .unwrap();
    let filed = support::scripts::filed_steps(&env, "ACME-130");

    release(&env, "none", "conversation");
    run_until(&mut d, |_| {}, |_| !thread_posts(&stub, said).is_empty());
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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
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
    run_until(&mut d, |_| {}, |_| kept());
    let mut record = d.issue("ACME-130").unwrap().unwrap();
    change(&mut record);
    d.store()
        .write_record("issues/ACME-130.json", &record)
        .unwrap();
    let filed = support::scripts::filed_steps(&env, "ACME-130");

    std::fs::remove_file(&answers).unwrap();
    run_until(&mut d, |_| {}, |_| !thread_posts(&stub, &thread).is_empty());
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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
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
    let deadline = std::time::Instant::now() + support::PATIENCE;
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
        |_| {},
        |d| stage(d, "ACME-130") == Stage::running(Step::Implement),
    );
    assert_eq!(thread_posts(&stub, &thread), [] as [String; 0]);
    drop(d);
    stub.fail("chat.postMessage", false);
    let mut d = restarted();
    run_until(&mut d, |_| {}, |_| !thread_posts(&stub, &thread).is_empty());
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
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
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
    let deadline = std::time::Instant::now() + support::PATIENCE;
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
    run_until(&mut d, |_| {}, |_| !thread_posts(&stub, thread).is_empty());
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

#[test]
fn a_correction_to_a_judgment_still_reaches_it_after_its_change_goes_to_quality() {
    correct_judgment(true);
}

#[test]
fn a_correction_before_the_judgment_changes_code_keeps_the_declines_without_another_review() {
    correct_judgment(false);
}

fn export_dispositions(choice: &str) -> Value {
    json!([
        {"review":"code-review/1","id":"F010","disposition":choice,"reason":"Reason for the judgment."},
        {"review":"security-review","id":"S001","disposition":choice,"reason":"Same change."}
    ])
}

fn export_judgment_script(key: &str) -> Map<String, Value> {
    let mut script = straight(key);
    let code = json!({"verdict":"needs-improvement","findings":[{"id":"F010","description":"Change the export."}]});
    let security = json!({"status":"needs_revision","findings":[{"id":"S001","description":"Make the same change."}]});
    script.insert(
        format!("code-review@{key}"),
        json!([{"output":code},{"hang":true}]),
    );
    script.insert(
        format!("security-review@{key}"),
        json!([{"output":security},{"hang":true}]),
    );
    let mut first = implement_run("src/optional.ts");
    first["wait"] = json!(true);
    first["output"]["dispositions"] = export_dispositions("apply");
    let revised = json!({"git":[["clean","-f","--","src/optional.ts"]],"output":{
        "status":"completed","taskName":"Restore the export","changeSummary":"Removed the optional change",
        "testsAdded":[],"newTestsPassed":true,"requiresTestReview":false,"dispositions":export_dispositions("decline")
    }});
    script.insert(format!("review-response@{key}"), json!([first, revised]));
    script.insert(
        format!("quality@{key}"),
        json!([support::scripts::quality_pass(),{"hang":true},support::scripts::quality_pass()]),
    );
    script
}

fn correct_judgment(advance_to_quality: bool) {
    let key = "ACME-130";
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let stub = SlackStub::default();
    let slack = stub.channel();
    let mut script = export_judgment_script(key);
    env.script_agents(&Value::Object(script.clone()));
    let mut d = daemon(
        &env,
        slack_services(
            Arc::new(always_passing(&env, requiring_test())),
            slack.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.begin_issue(&support::new_issue(key, "Export order history", vec![]))
        .unwrap();
    run_until(&mut d, |_| {}, |d| waiting_turn(d, &env, "review-response"));
    let (original, _) = work_turn(&d, "review-response").unwrap();
    script.insert(
        "conversation".into(),
        json!([{"wait":true,"output":{
            "action":"correct","issue":key,"assignment":original
        }}]),
    );
    env.script_agents(&Value::Object(script));
    let message = "Keep F010 and S001 declined. Keep the existing export.";
    let ts = "1800000500.000001";
    deliver(&slack, &mention(OWNER, message, ts, None));
    run_until(&mut d, |_| {}, |_| conversation_turns(&env) == 1);
    let target = shown_issue(&shown_targets(&env, ts, 0), key);
    assert!(
        target["assignments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["reference"] == original
                && a["takes"] == "judgment"
                && a["findings"] == json!(["code-review/1 F010", "security-review S001"]))
    );
    let worktree = env.state().join("worktrees").join(key);
    if advance_to_quality {
        release(&env, key, "review-response");
        run_until(&mut d, |_| {}, |d| waiting_turn(d, &env, "quality"));
        assert!(worktree.join("src/optional.ts").exists());
    }
    release(&env, "none", "conversation");
    run_until(
        &mut d,
        |_| {},
        |d| {
            if advance_to_quality {
                stage(d, key) == Stage::Reviewing
            } else {
                d.issue(key)
                    .unwrap()
                    .is_some_and(|r| r.pushed_sha.is_some())
            }
        },
    );
    assert_eq!(conversation_turns(&env), 1);
    let record = d.issue(key).unwrap().unwrap();
    assert_eq!(
        record.raw_output("review-response").unwrap()["dispositions"],
        export_dispositions("decline")
    );
    assert!(!worktree.join("src/optional.ts").exists());
    assert_eq!(
        std::fs::read_to_string(worktree.join("src/ACME-130.ts")).unwrap(),
        "export\n"
    );
    let turns = archived_work_turns(&env, key, "review-response");
    assert!(turns.iter().any(|(_, body)| body.contains(message)));
    if advance_to_quality {
        assert_eq!(
            record
                .flow
                .round
                .pending
                .iter()
                .copied()
                .map(String::from)
                .collect::<Vec<_>>(),
            ["code-review/1", "security-review"]
        );
    } else {
        assert_eq!(support::scripts::filed_items(&env, key, "quality").len(), 1);
        assert_eq!(
            support::scripts::filed_items(&env, key, "code-review").len(),
            1
        );
    }
}

// =============================================================================================
// GH-163: images in the owner's Slack messages reach the agents
// =============================================================================================
//
// Test skeleton (GH-163). Governing design: `docs/design/slack-reply-images-design.md`
// (Acceptance Criteria "Images reach the agents", "Failures are ordinary Slack failures"; Test
// Boundaries, Mock Boundary Decisions and Integration Verification Points; Verification Strategy,
// Output Comparison). PRDs: `docs/prd/owner-decisions-in-slack-prd.md` AC-110;
// `docs/prd/install-and-set-up-prd.md` AC-012. Owner's words: GH-163-prd-140 (a failed download is
// an ordinary Slack error), GH-163-spec-144 (skip cases the agents cannot read),
// GH-163-design-146 (download when the message is taken in).
//
// Harness contract for every GH-163 test (design, Mock Boundary Decisions):
// - Real: the `Slack` adapter over `SlackStub` (its `message_event` listing rule and its `image`
//   download with the 20 MiB `limit` and the signature check), `Daemon::tick` (`support::daemon`)
//   with `on_reply` / `on_said` and `owner_text`, `write_source` into the test's temporary state
//   directory, answer files, conversation records and item bodies read from that directory.
// - Substitutes only outside the claimed boundary: Slack's file host = `SlackStub` serving
//   `https://files.slack.com/...` URLs (PNG bytes under `content-type: application/force-download`,
//   a `200 text/html` sign-in page, `403`, a body longer than the request's `limit`, which the stub
//   fails as `Ureq` does) and recording every file request; GitHub = `FakeGitHub`, tracker =
//   `RecordingTracker`, agents = the fake agent scripts, as the tests above use them.
// - Events carry Slack file objects (`id`, `mimetype`, `mode: "hosted"`, `size`, `url_private`,
//   `url_private_download`) built by `slack_stub::png_file`.
// - A "reference" is the line `![image](<absolute path>)`. Expected bytes are the fixture bytes
//   the stub served; each referenced path is checked to hold them and to be the only files under
//   `<state>/sources/slack/`.
//
// Existing proof kept, not repeated: every existing test in this file and in
// `owner_direct_message_int.rs` passes with `files: vec![]` and asserts today's answer text, item
// body, events and order (design Output Comparison), proving messages without files are unchanged.
//
// Proof owned elsewhere:
// - The listing rule (types, `size` over 20 MiB, `mode: external`, a host other than
//   `files.slack.com`), `url_private` over `url_private_download`, files on catch-up history and
//   `message.im` events, the download request (bearer, `limit`), signature → type, and the
//   manifests and direct-message setup check: `crates/integrations/tests/slack_contract.rs`,
//   GH-163 section. The direct message differs from a channel only in event parsing there; the
//   daemon path below is the same, so it is not repeated per place.
// - The read limit inside the real transport (exactly n bytes kept, n + 1 fails with and without
//   `content-length`, no limit reads at most the 10 MiB default): unit test beside `Ureq::send` in
//   `crates/integrations/src/http.rs` against a `127.0.0.1` listener.
// - An agent viewing the stored image (L1): `crates/cli/tests/slack_images_service_e2e.rs`.
//

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nthe first image";
const SECOND_PNG: &[u8] = b"\x89PNG\r\n\x1a\nthe second image";

/// Every file stored under `sources/slack/`, sorted.
fn slack_images(env: &Env) -> Vec<std::path::PathBuf> {
    let mut found: Vec<_> = std::fs::read_dir(env.state().join("sources/slack"))
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().path())
        .collect();
    found.sort();
    found
}

/// The paths `text` references as images, in order.
fn referenced(text: &str) -> Vec<std::path::PathBuf> {
    text.lines()
        .filter_map(|l| l.strip_prefix("![image](<")?.strip_suffix(">)"))
        .map(std::path::PathBuf::from)
        .collect()
}

fn reference(path: &std::path::Path) -> String {
    format!("![image](<{}>)", path.display())
}

/// The Answer section of decision `id`'s answer file, when it was written.
fn answer_section(env: &Env, id: &str) -> Option<String> {
    let text =
        std::fs::read_to_string(env.state().join(format!("sources/answers/{id}.md"))).ok()?;
    let (_, answer) = text.split_once("Answer:\n\n")?;
    Some(answer.trim_end_matches('\n').to_owned())
}

/// The owner's threaded reply `text` with `files`, under the posted message `under`.
fn reply_with(under: &Value, text: &str, ts: &str, files: &[Value]) -> Value {
    with_files(message(OWNER, text, ts, under["ts"].as_str()), files)
}

fn channel_errors(env: &Env) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| e["event"] == "channel-error")
        .collect()
}

fn conversation_record(env: &Env, thread: &str) -> Option<Value> {
    let text = std::fs::read_to_string(env.isolated().join(format!("conversations/{thread}.json")))
        .ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

/// The lead's conversation items, archived or still on the board, oldest first.
fn conversation_items(env: &Env) -> Vec<String> {
    let mut paths: Vec<_> = ["board/archive", "board/active"]
        .iter()
        .flat_map(|dir| {
            std::fs::read_dir(env.state().join(dir))
                .into_iter()
                .flatten()
        })
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("-conversation-"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect()
}

#[test]
fn an_owners_reply_with_text_and_a_png_answers_with_the_text_and_a_reference_to_the_stored_image() {
    let env = Env::new();
    let (mut d, stub, slack, question) = question_asked(&env, |_| json!([]));
    stub.serve_file(&file_url("F0IMAGE001"), "application/force-download", PNG);
    stub.serve_file(&file_url("F0IMAGE002"), "image/png", SECOND_PNG);

    deliver(
        &slack,
        &[reply_with(
            &stub.message_of(&question.id),
            "Use this layout.",
            "1800000400.000001",
            &[png_file("F0IMAGE001", 1024), png_file("F0IMAGE002", 2048)],
        )],
    );
    d.tick().unwrap();

    let answer = answer_section(&env, &question.id).expect("the question is answered");
    let paths = referenced(&answer);
    assert_eq!(paths.len(), 2, "{answer}");
    assert_eq!(
        answer,
        format!(
            "Use this layout.\n\n{}\n{}",
            reference(&paths[0]),
            reference(&paths[1])
        )
    );
    assert_eq!(
        paths,
        [
            // The first 16 hex characters of each file id's SHA-256.
            env.state().join("sources/slack/e7323385e31dbf34.png"),
            env.state().join("sources/slack/e28283dae6ab8c97.png")
        ],
        "each image is stored under the name of its own Slack file id"
    );
    assert_eq!(std::fs::read(&paths[0]).unwrap(), PNG);
    assert_eq!(std::fs::read(&paths[1]).unwrap(), SECOND_PNG);
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(slack_images(&env), sorted);
    assert_eq!(decision(&d, &question.id).status, DecisionStatus::Answered);
    assert_eq!(
        stub.file_requests(),
        [file_url("F0IMAGE001"), file_url("F0IMAGE002")],
        "each image is downloaded once, from its url_private"
    );
}

#[test]
fn an_owners_reply_with_only_an_image_answers_the_question_with_the_reference() {
    let env = Env::new();
    let (mut d, stub, slack, question) = question_asked(&env, |_| json!([]));
    stub.serve_file(&file_url("F0IMAGE001"), "image/png", PNG);

    deliver(
        &slack,
        &[reply_with(
            &stub.message_of(&question.id),
            "",
            "1800000410.000001",
            &[png_file("F0IMAGE001", 1024)],
        )],
    );
    d.tick().unwrap();

    let answered = decision(&d, &question.id);
    assert_eq!(answered.status, DecisionStatus::Answered);
    let answer = answer_section(&env, &question.id).unwrap();
    let paths = referenced(&answer);
    assert_eq!(paths.len(), 1, "{answer}");
    assert_eq!(answer, reference(&paths[0]));
    assert_eq!(answered.answer.unwrap().text, Some(answer));
    assert_eq!(std::fs::read(&paths[0]).unwrap(), PNG);
}

#[test]
fn an_owners_image_in_a_conversation_reaches_the_leads_item_and_the_owner_words_given_to_an_issue()
{
    let env = Env::new();
    let (mut d, stub, slack, notice) = preparation_told(&env, Map::new());
    let thread = notice["ts"].as_str().unwrap().to_owned();
    let (first, _) = work_turn(&d, "requirements").unwrap();
    let mut more = Map::new();
    more.insert(
        "conversation".into(),
        json!([{"output": {"action": "correct", "issue": "ACME-130", "assignment": first}}]),
    );
    env.script_agents(&Value::Object(preparation_script(more)));
    stub.serve_file(&file_url("F0IMAGE001"), "image/png", PNG);
    let said = "Make it look like this";
    let ts = "1800000420.000001";

    deliver(
        &slack,
        &[reply_with(
            &notice,
            said,
            ts,
            &[png_file("F0IMAGE001", 1024)],
        )],
    );
    run_until(
        &mut d,
        |_| {},
        |_| owner_source(&env, "ACME-130", &thread, ts).exists(),
    );

    let stored = slack_images(&env);
    assert_eq!(stored.len(), 1);
    assert_eq!(std::fs::read(&stored[0]).unwrap(), PNG);
    let message = format!("{said}\n\n{}", reference(&stored[0]));
    let items = conversation_items(&env);
    assert_eq!(items.len(), 1);
    let (_, handled) = items[0].split_once("## Message").unwrap();
    assert!(handled.contains(&message), "{}", items[0]);
    let words = std::fs::read_to_string(owner_source(&env, "ACME-130", &thread, ts)).unwrap();
    assert!(
        words.starts_with(&format!("# The owner's words in Slack\n\n{message}\n")),
        "{words}"
    );
}

#[test]
fn an_owners_image_the_lead_routes_as_an_answer_reaches_the_answer_source() {
    let env = Env::new();
    let (mut d, stub, slack, question) = question_asked(
        &env,
        |q| json!([{"output": {"action": "answer", "decision": q.id}}]),
    );
    stub.serve_file(&file_url("F0IMAGE001"), "image/png", PNG);
    let said = "On ACME-132's question: only what this shows.";

    deliver(
        &slack,
        &mention(OWNER, said, "1800000430.000001", None)
            .into_iter()
            .map(|e| with_files(e, &[png_file("F0IMAGE001", 1024)]))
            .collect::<Vec<_>>(),
    );
    run_until(
        &mut d,
        |_| {},
        |d| decision(d, &question.id).status == DecisionStatus::Answered,
    );

    let stored = slack_images(&env);
    assert_eq!(stored.len(), 1);
    assert_eq!(std::fs::read(&stored[0]).unwrap(), PNG);
    assert_eq!(
        answer_section(&env, &question.id).unwrap(),
        format!("{said}\n\n{}", reference(&stored[0]))
    );
    assert_eq!(stub.file_requests(), [file_url("F0IMAGE001")]);
}

#[test]
fn an_image_whose_body_exceeds_the_limit_is_logged_and_the_text_and_a_later_reply_go_on_in_the_same_pass()
 {
    let env = Env::new();
    let (mut d, stub, slack, questions) =
        questions_asked(&env, &["ACME-132", "ACME-133"], |_| json!([]));
    let (a, b) = (&questions[0], &questions[1]);
    let over_limit = [PNG, &vec![0; 20 * 1024 * 1024]].concat();
    stub.serve_file(&file_url("F0IMAGE001"), "image/png", &over_limit);

    deliver(
        &slack,
        &[
            reply_with(
                &stub.message_of(&a.id),
                "Text part",
                "1800000440.000001",
                &[png_file("F0IMAGE001", 1024)],
            ),
            reply_with(
                &stub.message_of(&b.id),
                "Second answer",
                "1800000441.000001",
                &[],
            ),
        ],
    );
    d.tick().unwrap();

    let errors = channel_errors(&env);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["file"], "F0IMAGE001");
    let error = errors[0]["error"].as_str().unwrap_or_default();
    assert!(
        error.starts_with("Slack file download:") && error.contains("exceeds the limit"),
        "the owner is told why the image was not taken in: {error:?}"
    );
    assert_eq!(answer_section(&env, &a.id).as_deref(), Some("Text part"));
    assert_eq!(slack_images(&env), [] as [std::path::PathBuf; 0]);
    assert_eq!(
        answer_section(&env, &b.id).as_deref(),
        Some("Second answer")
    );
    assert_eq!(decision(&d, &b.id).status, DecisionStatus::Answered);
}

#[test]
fn an_image_only_message_whose_image_is_not_an_image_is_not_taken_in() {
    let env = Env::new();
    let (mut d, stub, slack, question) =
        question_asked(&env, |_| json!([{"output": {"reply": "Here."}}]));
    let sign_in = b"<!DOCTYPE html><html><body>Sign in to Slack</body></html>";
    stub.serve_file(&file_url("F0IMAGE001"), "text/html", sign_in);
    stub.serve_file(&file_url("F0IMAGE002"), "text/html", sign_in);
    let mention_ts = "1800000451.000001";

    deliver(
        &slack,
        &[reply_with(
            &stub.message_of(&question.id),
            "",
            "1800000450.000001",
            &[png_file("F0IMAGE001", 1024)],
        )],
    );
    deliver(
        &slack,
        &mention(OWNER, "", mention_ts, None)
            .into_iter()
            .map(|e| with_files(e, &[png_file("F0IMAGE002", 1024)]))
            .collect::<Vec<_>>(),
    );
    ticks(&mut d, 3);

    let errors: Vec<(Value, Value)> = channel_errors(&env)
        .into_iter()
        .map(|e| (e["file"].clone(), e["error"].clone()))
        .collect();
    let not_an_image = json!("Slack file download: not a viewable image");
    assert_eq!(
        errors,
        [
            (json!("F0IMAGE001"), not_an_image.clone()),
            (json!("F0IMAGE002"), not_an_image)
        ]
    );
    assert_eq!(answer_section(&env, &question.id), None);
    assert_eq!(decision(&d, &question.id).status, DecisionStatus::Pending);
    assert_eq!(conversation_record(&env, mention_ts), None);
    assert_eq!(conversation_turns(&env), 0);
    assert_eq!(slack_images(&env), [] as [std::path::PathBuf; 0]);
}

#[test]
fn no_file_is_requested_for_a_strangers_image_or_an_owners_image_the_daemon_does_not_take_in() {
    use ovenspring_integrations::channel::{Channel, Notice, NoticeKind};

    let env = Env::new();
    let (mut d, stub, slack, question) = question_asked(&env, |_| json!([]));
    stub.serve_file(&file_url("F0IMAGE001"), "image/png", PNG);
    stub.serve_file(&file_url("F0IMAGE002"), "image/png", PNG);
    let error = slack
        .post_notice(&Notice {
            kind: NoticeKind::ErrorStarted,
            issue: None,
            text: "**Error: GitHub isn't answering.**".into(),
            preview: false,
            marker: None,
            thread: None,
            origin: None,
        })
        .unwrap();

    deliver(
        &slack,
        &[
            with_files(
                message(
                    STRANGER,
                    "Like this",
                    "1800000460.000001",
                    stub.message_of(&question.id)["ts"].as_str(),
                ),
                &[png_file("F0IMAGE001", 1024)],
            ),
            with_files(
                message(OWNER, "Is it fixed?", "1800000461.000001", Some(&error.ts)),
                &[png_file("F0IMAGE002", 1024)],
            ),
        ],
    );
    ticks(&mut d, 3);

    assert_eq!(stub.file_requests(), [] as [String; 0]);
    assert_eq!(decision(&d, &question.id).status, DecisionStatus::Pending);
    assert_eq!(conversation_turns(&env), 0);
    assert_eq!(slack_images(&env), [] as [std::path::PathBuf; 0]);
}

#[test]
fn a_bare_mention_with_no_files_opens_a_conversation_as_before() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&json!({"conversation": [{"output": {"reply": "Here."}}]}));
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
    let thread = "1800000470.000001";

    deliver(&slack, &mention(OWNER, "", thread, None));
    run_until(&mut d, |_| {}, |_| thread_posts(&stub, thread).len() == 1);

    let record = conversation_record(&env, thread).expect("a conversation is opened");
    let turns = record["turns"].as_array().unwrap();
    assert_eq!(
        (&turns[0]["who"], &turns[0]["text"]),
        (&json!(OWNER), &json!(""))
    );
    assert_eq!(thread_posts(&stub, thread), ["Here."]);
    assert_eq!(stub.file_requests(), [] as [String; 0]);
}
