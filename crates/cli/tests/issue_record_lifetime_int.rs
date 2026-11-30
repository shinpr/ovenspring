//! @lane: integration
//! Area: an issue's working record lasts only while the factory works on it. Its release moves the
//! record into the history of its sprint, an issue reported open after its work ended is an
//! ordinary candidate, and every view of past work reads each sprint's own run of a key.
//!
//! Governing design: `docs/design/issue-record-lifetime-design.md` (cited below as "Design"),
//! sections Acceptance Criteria, Test Boundaries › Integration Verification Points, and Verification
//! Strategy. The design's ACs have no IDs; each test quotes the AC's opening words under its heading.
//! Requirement context: `docs/prd/issue-intake-filter-prd.md` AC-074, SC-6;
//! `docs/prd/dashboard-progress-prd.md` AC-079.
//!
//! Proof contract for every test here:
//! - Entry: a real `ovenspring_daemon::Daemon` driven through `tick` / `run_until` (the
//!   `support::{Env, daemon, run_until}` harness). The ending save (`apply_with`), `reconcile`,
//!   `release_issue`, `intake_pass` and `start_sprint_issues` must all be traversed. A test that
//!   calls `release_issue`, `selected` or a `records::` history function directly does not prove
//!   the ending reaches it. Dashboard claims go through the real HTTP server
//!   (`support::dashboard::Dashboard`) over the state the daemon wrote.
//! - Real: git (repository, `worktrees/<key>`, `refs/heads/ovenspring/<key>`), the state directory
//!   (`issues/`, `history/<sprint>/`, `sources/`, `plans/`), the filter command run as a process,
//!   the dashboard server.
//! - Substitutes allowed: `RecordingTracker` (a reopen is the tracker reporting the issue open
//!   again), `FakeGitHub`, `RecordingChannel` / `SlackStub`, fake agents. Nothing else replaces git
//!   or the filesystem (Design › Test Boundaries › Mock Boundary Decisions).
//! - Oracles: literal paths, stages, keys, titles, sprint ids, event kinds and message texts taken
//!   from the Design. Not the daemon's own history readers.
//! - Unremovable path: a non-empty directory placed where the file should be (Design › Integration
//!   Verification Points). It is made removable again by deleting that directory.
//!
//! Dashboard rendering of these runs (Sprints issue links, `?sprint=` on the issue and prototype
//! pages, cancel offered only on the working record's page and naming its run) is proved in
//! `dashboard/e2e/issue-runs.fixture.e2e.test.ts`.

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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ovenspring_core::flow::Stage;
use ovenspring_core::item::Status;
use ovenspring_core::output::{PlannedIssue, SprintPlanOutput};
use ovenspring_core::sprint::SprintStage;
use ovenspring_core::step::Step;
use ovenspring_daemon::Daemon;
use ovenspring_daemon::owner::DecisionStatus;
use ovenspring_integrations::channel::{Button, ChannelEvent, DecisionKind};
use ovenspring_integrations::github::ReviewState;
use ovenspring_integrations::tracker::TrackerIssue;
use serde_json::{Map, Value, json};
use support::dashboard::Dashboard;
use support::fake_github::FakeGitHub;
use support::recording::{RecordingChannel, RecordingTracker, Sent};
use support::scripts::{
    always_passing, implement_run, requirements, requiring_test, stage, straight,
};
use support::{Env, SPRINT, daemon, git, run_until, services};

const KEY: &str = "ACME-123";
const OTHER: &str = "ACME-124";
const LATER: &str = "ACME-125";
const WORDS: &str = "Not needed any more.";
const BODY: &str = "Export the orders.";
const OWNER: &str = "U0123456789";
/// Where the prototype page is, in the repository.
const PAGE: &str = "docs/ui-spec/assets/export/prototype.html";
const PAGE_BYTES: &str = "<!doctype html>\n<p>Export</p>\n";

/// The factory with `script` for its agents and a GitHub whose merge waits for one approval, so the
/// test decides when a pull request merges. Its issues are begun in `SPRINT`, a known sprint.
struct Factory {
    d: Daemon,
    gh: Arc<FakeGitHub>,
    channel: Arc<RecordingChannel>,
    tracker: Arc<RecordingTracker>,
}

fn factory(env: &Env, script: Map<String, Value>) -> Factory {
    filtered_factory(env, script, None)
}

/// [`factory`] with `filter` as the tracker filter's shell script, when one is given.
fn filtered_factory(env: &Env, script: Map<String, Value>, filter: Option<&str>) -> Factory {
    filtered_factory_deleting(env, script, filter, None)
}

/// [`filtered_factory`], deleting released folders with `delete` when one is given.
fn filtered_factory_deleting(
    env: &Env,
    script: Map<String, Value>,
    filter: Option<&str>,
    delete: Option<ovenspring_daemon::DeleteFolder>,
) -> Factory {
    env.configure("[repo]\nbase_branch = \"develop\"\n[review]\n");
    if let Some(filter) = filter {
        env.set_tracker_filter(Some(&env.write_filter_script(filter)));
    }
    env.record_sprint();
    env.add_branch("develop");
    env.script_agents(&Value::Object(script));
    let mut gh = always_passing(env, requiring_test());
    gh.approvals_required = 1;
    let gh = Arc::new(gh);
    let channel = Arc::new(RecordingChannel::default());
    let tracker = Arc::new(RecordingTracker::default());
    let built = services(gh.clone(), channel.clone(), tracker.clone());
    let d = match delete {
        Some(delete) => support::daemon_deleting(env, built, support::QUICK, delete),
        None => daemon(env, built),
    };
    Factory {
        d,
        gh,
        channel,
        tracker,
    }
}

/// The tracker reports `keys` open, as it does for an issue the factory works on or holds.
fn report_open(f: &Factory, keys: &[&str]) {
    let issues: Vec<(&str, &str)> = keys.iter().map(|key| (*key, BODY)).collect();
    report(f, &issues);
}

/// The tracker reports each `(key, body)` open, and no other issue.
fn report(f: &Factory, issues: &[(&str, &str)]) {
    *f.tracker.issues.lock().unwrap() = issues
        .iter()
        .map(|(key, body)| TrackerIssue {
            key: (*key).into(),
            title: "Export".into(),
            author: "Author".into(),
            body: (*body).into(),
            url: format!("https://linear.app/acme/issue/{key}"),
            state: "Todo".into(),
            ..TrackerIssue::default()
        })
        .collect();
}

fn begin(f: &mut Factory, key: &str) {
    f.d.begin_issue(&support::new_issue(key, "Export", vec![]))
        .unwrap();
}

fn until_stage(d: &mut Daemon, key: &str, wanted: &Stage) {
    run_until(d, 60, |_| {}, |d| &stage(d, key) == wanted);
}

fn working_record(env: &Env, key: &str) -> PathBuf {
    env.state().join(format!("issues/{key}.json"))
}

fn snapshot(env: &Env, key: &str) -> PathBuf {
    env.state().join(format!("sources/issues/{key}.md"))
}

/// Puts a non-empty directory where the file `path` would be, so removing the file fails.
fn unremovable(path: &Path) {
    let _ = std::fs::remove_file(path);
    std::fs::create_dir_all(path).unwrap();
    std::fs::write(path.join("keep"), "kept\n").unwrap();
}

fn removable_again(path: &Path) {
    std::fs::remove_dir_all(path).unwrap();
}

fn write_file(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn pr_of(d: &Daemon, key: &str) -> u64 {
    d.issue(key).unwrap().unwrap().flow.pr.unwrap()
}

fn events_where(env: &Env, check: impl Fn(&Value) -> bool) -> Vec<Value> {
    env.events().into_iter().filter(|e| check(e)).collect()
}

fn operation_failures(env: &Env, key: &str, operation: &str) -> usize {
    events_where(env, |e| {
        e["event"] == "operation-failed" && e["issue"] == key && e["operation"] == operation
    })
    .len()
}

fn cleanup_errors(env: &Env) -> Vec<Value> {
    events_where(env, |e| e["event"] == "cleanup-error")
}

/// The issue's record has left `issues/` for the history of `SPRINT` in `ended`.
fn assert_moved(env: &Env, key: &str, ended: &Stage) {
    assert!(!working_record(env, key).exists(), "issues/{key}.json");
    let kept = env
        .history(SPRINT, key)
        .unwrap_or_else(|| panic!("history/{SPRINT}/{key}.json"));
    assert_eq!(&kept.flow.stage, ended);
    assert!(!kept.release_due);
}

/// The owner merges `key` on GitHub; ticks until its release moved the record.
fn merge_as_owner(f: &mut Factory, env: &Env, key: &str) {
    f.gh.merge_as_owner(pr_of(&f.d, key));
    let working = working_record(env, key);
    run_until(&mut f.d, 60, |_| {}, |_| !working.exists());
}

// ---------------------------------------------------------------------------------------------
// Slice 1: the release moves the record and removes the run's files
// ---------------------------------------------------------------------------------------------

// AC: "When an issue's work ends, merged or dropped, and its release runs to the end, the system
//     shall have no `issues/<key>.json` and shall have `history/<sprint>/<key>.json`"; "When an
//     issue's release runs, the system shall remove its Work Plan (`plans/<key>.md`), its task files
//     (`plans/tasks/<key>-task-*.md`) and its pull request comment sources"; "When a run's page
//     advertises a prototype, `/issues/{key}/prototype?sprint={id}` shall serve that run's copy,
//     including the first copy kept in a sprint's new history directory".
// Behavior: an issue whose run wrote a Work Plan, task files, a pull request comment source and a
//     committed prototype merges in a sprint with no `history/<sprint>/` yet -> after the release:
//     no `issues/<key>.json`, `history/<sprint>/<key>.json` stage Merged, `history/<sprint>/<key>.html`
//     present, `GET /api/v1/issues/<key>/prototype?sprint=<sprint>` serves its bytes sandboxed, no
//     `plans/<key>.md`, no `plans/tasks/<key>-task-*.md`, no `sources/comments/<key>-*.md`, no
//     `sources/issues/<key>.md`, no `cleanup-error`.
// @dependency: Daemon::tick, release_issue, FakeGitHub (merge), git, dashboard server
#[test]
fn a_released_issue_leaves_no_run_files_and_its_prototype_is_served_from_its_sprints_history() {
    let env = Env::new();
    let mut script = straight(KEY);
    let mut run = implement_run(&format!("src/{KEY}.ts"));
    run["files"] = json!([{"path": PAGE, "content": PAGE_BYTES}]);
    script.insert(format!("implement@{KEY}"), json!([run]));
    let mut f = factory(&env, script);
    let dash = Dashboard::start(&env);
    begin(&mut f, KEY);
    env.tracker_issue(KEY, "Export", "Export the orders.");
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    let out = env.state().join("ACME-123-prototype.json");
    std::fs::write(
        &out,
        json!({"path": PAGE, "referenceStrength": "reference", "basis": "No design tokens."})
            .to_string(),
    )
    .unwrap();
    let mut record = f.d.issue(KEY).unwrap().unwrap();
    record
        .outputs
        .insert("prototype".into(), out.display().to_string());
    f.d.store()
        .write_record(&format!("issues/{KEY}.json"), &record)
        .unwrap();
    let state = env.state();
    let run_files = [
        state.join(format!("plans/{KEY}.md")),
        state.join(format!("plans/tasks/{KEY}-task-01.md")),
        state.join(format!("plans/tasks/{KEY}-task-02.md")),
        state.join(format!("sources/comments/{KEY}-1.md")),
    ];
    for path in &run_files {
        write_file(path, "What the run kept.\n");
    }
    let unrelated = state.join(format!("sources/comments/{OTHER}-1.md"));
    write_file(&unrelated, "Another issue's comments.\n");
    assert!(!state.join(format!("history/{SPRINT}")).exists());

    merge_as_owner(&mut f, &env, KEY);

    assert_moved(&env, KEY, &Stage::Merged);
    assert!(state.join(format!("history/{SPRINT}/{KEY}.html")).exists());
    let served = dash.get(&format!("/api/v1/issues/{KEY}/prototype?sprint={SPRINT}"));
    assert_eq!(
        (
            served.status,
            served.header("content-type"),
            served.header("content-security-policy"),
            served.header("x-content-type-options"),
        ),
        (
            200,
            Some("text/html; charset=utf-8"),
            Some("sandbox allow-scripts"),
            Some("nosniff"),
        ),
        "{}",
        served.body
    );
    assert_eq!(served.body, PAGE_BYTES);
    // A sprint that is not a known sprint id holds no run of the key, whatever its value names.
    for unknown in [
        "20991231-0000".to_owned(),
        format!("..%2F..%2Fhistory%2F{SPRINT}"),
    ] {
        let refused = dash.get(&format!("/api/v1/issues/{KEY}/prototype?sprint={unknown}"));
        assert_eq!(refused.status, 404, "?sprint={unknown}: {}", refused.body);
    }
    for path in &run_files {
        assert!(!path.exists(), "{}", path.display());
    }
    assert!(unrelated.exists(), "another issue's comment source stays");
    assert!(!snapshot(&env, KEY).exists());
    assert_eq!(cleanup_errors(&env), Vec::<Value>::new());
}

// AC: "If a removal fails, then the system shall record one `cleanup-error` naming the issue and
//     the path, and the release shall still move the record to history".
// Behavior: one `sources/comments/<key>-*.md` made unremovable -> the issue is dropped and
//     released -> exactly one `cleanup-error` whose issue is the key and whose text names that path,
//     no `issues/<key>.json`, `history/<sprint>/<key>.json` stage Dropped.
// @dependency: Daemon::tick, release_issue, state directory
#[test]
fn an_unremovable_comment_source_is_one_cleanup_error_and_the_record_still_moves() {
    let env = Env::new();
    let mut f = factory(&env, straight(KEY));
    begin(&mut f, KEY);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    let comments = env.state().join(format!("sources/comments/{KEY}-1.md"));
    unremovable(&comments);

    support::request_cancel(f.d.store(), KEY, WORDS);
    let working = working_record(&env, KEY);
    run_until(&mut f.d, 30, |_| {}, |_| !working.exists());

    let errors = cleanup_errors(&env);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["issue"], KEY);
    let error = errors[0]["error"].as_str().unwrap();
    assert!(error.contains(&comments.display().to_string()), "{error}");
    assert_moved(&env, KEY, &Stage::Dropped);
    removable_again(&comments);
}

// AC: "When an issue's release runs, the system shall remove ... its task files
//     (`plans/tasks/<key>-task-*.md`) ... If a removal fails, then the system shall record one
//     `cleanup-error` naming the issue and the path, and the release shall still move the record to
//     history"; security review S002: removal stays inside the state directory.
// Behavior: an agent-writable `plans/tasks` is replaced by a link to a folder outside the state
//     directory holding `<key>-task-1.md` -> the owner cancels -> the outside file is still there,
//     one `cleanup-error` names the issue and the task folder, and the record moves to history.
// @dependency: Daemon::tick, release_issue (remove_run_files), state directory
#[test]
fn a_task_folder_replaced_by_a_link_leads_no_deletion_outside_the_state_directory() {
    let env = Env::new();
    let mut f = factory(&env, straight(KEY));
    begin(&mut f, KEY);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    let outside = env.dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let elsewhere = outside.join(format!("{KEY}-task-1.md"));
    write_file(&elsewhere, "# Task 1: Not the factory's\n");
    let tasks = env.state().join("plans/tasks");
    if tasks.exists() {
        std::fs::remove_dir_all(&tasks).unwrap();
    }
    std::fs::create_dir_all(tasks.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&outside, &tasks).unwrap();

    support::request_cancel(f.d.store(), KEY, WORDS);
    let working = working_record(&env, KEY);
    run_until(&mut f.d, 30, |_| {}, |_| !working.exists());

    assert!(elsewhere.exists());
    let errors = cleanup_errors(&env);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["issue"], KEY);
    let error = errors[0]["error"].as_str().unwrap();
    assert!(error.contains(&tasks.display().to_string()), "{error}");
    assert_moved(&env, KEY, &Stage::Dropped);
}

// AC: "When an issue's work ends ... the system shall remove its snapshot `sources/issues/<key>.md`
//     before it saves the record in the ended stage ... If the removal fails, then the record shall
//     keep its previous stage ... An owner's cancel is applied again while the record keeps their
//     words. The second failure in a row stops an issue whose stage can stop".
// Behavior: the snapshot path made unremovable, then the owner cancels the issue together with a
//     second issue in the same pass's request set -> the second issue is dropped; the first keeps its
//     stage with `canceled` holding the owner's words, and each failing pass records
//     `operation-failed`. The second failure in a row stops the issue -> the path is made removable
//     -> on the first pass after that the issue is Dropped and its snapshot is absent.
// @dependency: Daemon::tick, take_cancels, stops (settle), state directory
#[test]
fn an_unremovable_snapshot_holds_a_cancel_until_it_can_be_removed() {
    let env = Env::new();
    let mut script = straight(KEY);
    script.extend(straight(OTHER));
    let mut f = factory(&env, script);
    report_open(&f, &[KEY, OTHER]);
    begin(&mut f, KEY);
    begin(&mut f, OTHER);
    run_until(
        &mut f.d,
        60,
        |_| {},
        |d| stage(d, KEY) == Stage::WaitingReview && stage(d, OTHER) == Stage::WaitingReview,
    );
    let held = snapshot(&env, KEY);
    unremovable(&held);
    let failures = |env: &Env| {
        events_where(env, |e| {
            e["event"] == "operation-failed" && e["issue"] == KEY
        })
        .len()
    };

    for key in [KEY, OTHER] {
        support::request_cancel(f.d.store(), key, WORDS);
    }
    f.d.tick().unwrap();

    assert_moved(&env, OTHER, &Stage::Dropped);
    let first = f.d.issue(KEY).unwrap().unwrap();
    assert_eq!(first.flow.stage, Stage::WaitingReview);
    assert_eq!(first.canceled.as_deref(), Some(WORDS));
    let after_first = failures(&env);
    assert_ne!(after_first, 0, "the failing pass records operation-failed");

    f.d.tick().unwrap();

    let stopped = f.d.issue(KEY).unwrap().unwrap();
    assert_eq!(
        stopped.stopped.as_ref().map(|s| s.operation.as_str()),
        Some("canceling it"),
        "{:?}",
        stopped.flow.stage
    );
    assert!(stopped.flow.resume().is_some(), "{:?}", stopped.flow.stage);
    assert_eq!(stopped.canceled.as_deref(), Some(WORDS));
    assert!(failures(&env) > after_first, "each failing pass records it");
    assert!(held.exists());

    removable_again(&held);
    f.d.tick().unwrap();

    assert_eq!(stage(&f.d, KEY), Stage::Dropped);
    assert!(!snapshot(&env, KEY).exists());
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| !working_record(&env, KEY).exists(),
    );
    assert_moved(&env, KEY, &Stage::Dropped);
    assert_eq!(
        env.history(SPRINT, KEY).unwrap().canceled.as_deref(),
        Some(WORDS)
    );
}

// AC: "If the removal fails, then the record shall keep its previous stage, and the ending shall be
//     applied on the first pass after the file can be removed ... An owner's cancel is applied again
//     while the record keeps their words"; Factory Core Design › Worktrees and apps: a cancel and its
//     release go on while the factory is paused.
// Behavior: the snapshot path made unremovable and the factory paused -> the owner cancels -> the
//     issue keeps its stage with `canceled` holding the owner's words -> the path is made removable
//     while the factory stays paused -> on the next pass the issue is Dropped and released.
// @dependency: Daemon::tick (paused), take_cancels, release_owed, state directory
#[test]
fn a_cancel_held_by_an_unremovable_snapshot_applies_while_the_factory_is_paused() {
    let env = Env::new();
    let mut f = factory(&env, straight(KEY));
    report_open(&f, &[KEY]);
    begin(&mut f, KEY);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    let held = snapshot(&env, KEY);
    unremovable(&held);
    std::fs::write(f.d.halt_file(), "paused by the owner\n").unwrap();
    support::request_cancel(f.d.store(), KEY, WORDS);
    f.d.tick().unwrap();
    let waiting = f.d.issue(KEY).unwrap().unwrap();
    assert_eq!(waiting.flow.stage, Stage::WaitingReview);
    assert_eq!(waiting.canceled.as_deref(), Some(WORDS));

    removable_again(&held);
    f.d.tick().unwrap();

    assert!(f.d.halt_file().exists(), "still paused");
    assert!(!working_record(&env, KEY).exists());
    assert_moved(&env, KEY, &Stage::Dropped);
}

// AC: same AC, "A merge of a held issue leaves it Held until then" and "If the removal fails"
//     (Design › Error Handling: a Held issue cannot stop).
// Behavior: a Held issue's snapshot path made unremovable, then the owner merges its pull request
//     on FakeGitHub -> after several passes the record is still Held, with one `operation-failed`
//     per pass and no stop -> the path is made removable -> on the first pass after that the record
//     is Merged and `sources/issues/<key>.md` is absent.
// @dependency: Daemon::tick, observe_pull, FakeGitHub, state directory
#[test]
fn an_unremovable_snapshot_keeps_a_held_issue_held_until_its_merge_can_apply() {
    let env = Env::new();
    let mut script = straight(KEY);
    // A change to the agent instructions always waits for the owner.
    script.insert(
        format!("implement@{KEY}"),
        json!([implement_run("AGENTS.md")]),
    );
    let mut f = factory(&env, script);
    report_open(&f, &[KEY]);
    begin(&mut f, KEY);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    f.gh.review(pr_of(&f.d, KEY), "acme-lead", ReviewState::Approved);
    let pending_merge = |d: &Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Merge && x.status == DecisionStatus::Pending)
    };
    run_until(&mut f.d, 60, |_| {}, |d| pending_merge(d).is_some());
    f.channel.push_event(ChannelEvent::Action {
        decision: pending_merge(&f.d).unwrap().id,
        button: Button::Hold,
        user: OWNER.into(),
    });
    until_stage(&mut f.d, KEY, &Stage::Held);
    let held = snapshot(&env, KEY);
    unremovable(&held);

    f.gh.merge_as_owner(pr_of(&f.d, KEY));
    for pass in 1..=3 {
        f.d.tick().unwrap();
        let record = f.d.issue(KEY).unwrap().unwrap();
        assert_eq!(record.flow.stage, Stage::Held, "pass {pass}");
        assert!(record.stopped.is_none(), "pass {pass}");
        assert_eq!(
            operation_failures(&env, KEY, "reading its pull request"),
            pass,
            "pass {pass}"
        );
    }

    removable_again(&held);
    f.d.tick().unwrap();

    assert_eq!(stage(&f.d, KEY), Stage::Merged);
    assert!(!snapshot(&env, KEY).exists());
}

// AC: same AC, "A requirements `close` or an exception `drop` runs its step again".
// Behavior: the snapshot path made unremovable, and the requirements step outputs `close` -> the
//     record keeps the Requirements stage, `operation-failed` is recorded, and the requirements
//     step is filed again -> the path is made removable and that step outputs `close` again -> the
//     record is Dropped and the snapshot is absent.
// @dependency: Daemon::tick, reconcile (refile), fake agent, state directory
#[test]
fn an_unremovable_snapshot_files_the_requirements_step_again_on_a_close() {
    let env = Env::new();
    let close = json!({"decision": "close", "structuralScale": "small",
                       "convergence": {"outcome": "Checkout retries a failed payment"},
                       "evidence": "Already delivered by src/checkout/retry.rs"});
    let mut script = Map::new();
    script.insert(
        format!("requirements@{KEY}"),
        json!([{"output": close}, {"wait": true, "output": close}]),
    );
    let mut f = factory(&env, script);
    let held = snapshot(&env, KEY);
    unremovable(&held);
    begin(&mut f, KEY);
    let filed = |env: &Env| {
        events_where(env, |e| {
            e["event"] == "filed"
                && e["issue"] == KEY
                && e["step"] == "requirements"
                && e["turn"] != "prepare"
        })
        .len()
    };

    run_until(&mut f.d, 60, |_| {}, |_| filed(&env) == 2);

    assert_eq!(
        f.d.issue(KEY).unwrap().unwrap().flow.stage,
        Stage::running(Step::Requirements)
    );
    assert_eq!(
        operation_failures(&env, KEY, "taking in its finished step"),
        1
    );
    removable_again(&held);
    let agents = env.fake_bin.parent().unwrap().to_path_buf();
    std::fs::write(agents.join(format!("release-{KEY}-requirements")), "").unwrap();
    until_stage(&mut f.d, KEY, &Stage::Dropped);

    assert!(!snapshot(&env, KEY).exists());
}

// ---------------------------------------------------------------------------------------------
// Slice 2: intake and the sprint flow (early verification point)
// ---------------------------------------------------------------------------------------------

/// The sprint running while its issues end, apart from `SPRINT`, which the factory records as
/// ended.
const RUNNING: &str = "20261115-090000";
/// The sprint whose proposal begins after an issue ended.
const NEXT: &str = "20261201-090000";
const CHANGED: &str = "Export the orders with their refunds.";
const REOPENED: &str = "The export misses refunded orders.";

/// A filter command that notes each issue it judges in `.ovenspring/calls`, then admits it. Its
/// `gated` call waits for `.ovenspring/gate` first, for at most a minute.
fn recording_filter(gated: Option<u32>) -> String {
    let gated = gated.unwrap_or(0);
    format!(
        "input=$(cat)\nn=$(cat .ovenspring/count 2>/dev/null || echo 0)\nn=$((n + 1))\nprintf '%s\\n' \"$n\" > .ovenspring/count\nprintf '%s\\n' \"$input\" >> .ovenspring/calls\nif [ \"$n\" -eq {gated} ]; then i=0; while [ ! -f .ovenspring/gate ] && [ $i -lt 600 ]; do sleep 0.1; i=$((i + 1)); done; fi\nexit 0\n"
    )
}

/// Each issue the filter command was given, as `(key, body)`, oldest first.
fn filter_calls(env: &Env) -> Vec<(String, String)> {
    std::fs::read_to_string(env.filter_file("calls"))
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let input: Value = serde_json::from_str(line).unwrap();
            (
                input["key"].as_str().unwrap().to_owned(),
                input["body"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The snapshot intake writes for an issue [`report`] reports open with `body`.
fn rendered(key: &str, body: &str) -> String {
    format!(
        "# {key}: Export\n\n- URL: https://linear.app/acme/issue/{key}\n- State: Todo\n\n## Description\n\n{body}\n"
    )
}

/// `id` is the current sprint, approved with `issues` as its plan.
fn run_sprint(f: &Factory, id: &str, issues: &[(&str, &[&str])]) {
    let (mut state, _) = ovenspring_core::sprint::begin(id);
    state.stage = SprintStage::Running;
    state.plan = Some(sprint_plan(issues));
    f.d.store().write_record("sprint.json", &state).unwrap();
}

fn sprint_plan(issues: &[(&str, &[&str])]) -> SprintPlanOutput {
    SprintPlanOutput {
        purpose: "Orders export completely".into(),
        key_results: vec!["Every order is in the export".into()],
        issues: issues
            .iter()
            .map(|(key, depends_on)| PlannedIssue {
                key: (*key).into(),
                depends_on: depends_on.iter().map(|d| (*d).to_owned()).collect(),
            })
            .collect(),
        message: "Sprint: orders export completely".into(),
    }
}

/// `NEXT` begins its proposal; ticks until its `sprint-plan` item is filed.
fn enter_proposing(f: &mut Factory, env: &Env) {
    let (state, _) = ovenspring_core::sprint::begin(NEXT);
    f.d.store().write_record("sprint.json", &state).unwrap();
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| !events_where(env, |e| e["event"] == "filed" && e["step"] == "sprint-plan").is_empty(),
    );
}

/// The lead's hanging `sprint-plan` launch finishes proposing `keys`, and the daemon takes it in.
fn complete_sprint_plan(f: &mut Factory, env: &Env, keys: &[&str]) {
    let issues: Vec<(&str, &[&str])> = keys.iter().map(|key| (*key, &[][..])).collect();
    complete_sprint_plan_with(f, env, &issues);
}

/// [`complete_sprint_plan`] with each key's dependencies.
fn complete_sprint_plan_with(f: &mut Factory, env: &Env, issues: &[(&str, &[&str])]) {
    let store = f.d.store();
    let path = store
        .active_items()
        .unwrap()
        .into_iter()
        .find(|path| {
            store
                .read_item(path)
                .is_ok_and(|item| item.front.step == Step::SprintPlan)
        })
        .expect("an open sprint-plan item");
    let item = store.read_item(&path).unwrap();
    std::fs::write(
        &item.front.out,
        serde_json::to_vec(&sprint_plan(issues)).unwrap(),
    )
    .unwrap();
    store
        .update_item(&path, |item| item.front.status = Status::Done)
        .unwrap();
    // Ending only this launch, not every launch, leaves a filter run under way to finish.
    let release = env
        .fake_bin
        .parent()
        .unwrap()
        .join("release-none-sprint-plan");
    std::fs::write(&release, "").unwrap();
    run_until(&mut f.d, 30, |_| {}, |_| !path.exists());
    // The next proposal's launch hangs again.
    std::fs::remove_file(&release).unwrap();
}

/// A recovery procedure that works in the checkout and waits for `go`, for at most a minute, so a
/// failed test leaves nothing running.
fn waiting_procedure(go: &Path) -> String {
    format!(
        "#!/bin/sh\nexec >other.log 2>&1\necho working > WORKING.txt\ni=0\nwhile [ ! -e '{}' ] && [ $i -lt 600 ]; do sleep 0.1; i=$((i + 1)); done\n",
        go.display()
    )
}

/// `KEY`, begun in `SPRINT` with `script` (a recording filter admitting it), is dropped by the
/// owner while a recovery procedure the owner approved works in its checkout until `go` exists, so
/// its release is held. The tracker reports it open with `CHANGED`.
fn dropped_with_its_release_held(env: &Env, mut script: Map<String, Value>, go: &Path) -> Factory {
    script.insert(
        format!("exception@{KEY}"),
        json!([
            {"output": {"action": "recover", "note": "GitHub refuses the pull request",
                "procedure": waiting_procedure(go),
                "summary": "The factory's token cannot read the pull request."}},
            {"hang": true},
        ]),
    );
    let mut f = filtered_factory(env, script, Some(&recording_filter(None)));
    report(&f, &[(KEY, BODY)]);
    run_until(&mut f.d, 30, |_| {}, |_| snapshot(env, KEY).exists());
    *f.gh.refuse_pull_of.lock().unwrap() = Some(format!("ovenspring/{KEY}"));
    begin(&mut f, KEY);
    let pending_recovery = |d: &Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Recovery && x.status == DecisionStatus::Pending)
            .map(|x| x.id)
    };
    run_until(&mut f.d, 60, |_| {}, |d| pending_recovery(d).is_some());
    f.channel.push_event(ChannelEvent::Action {
        decision: pending_recovery(&f.d).unwrap(),
        button: Button::Approve,
        user: OWNER.into(),
    });
    let working_in_checkout = env.state().join(format!("worktrees/{KEY}/WORKING.txt"));
    run_until(&mut f.d, 30, |_| {}, |_| working_in_checkout.exists());
    report(&f, &[(KEY, CHANGED)]);
    support::request_cancel(f.d.store(), KEY, WORDS);
    until_stage(&mut f.d, KEY, &Stage::Dropped);
    assert!(f.d.issue(KEY).unwrap().unwrap().release_due);
    f
}

// AC: "When an issue's work ends ... remove its snapshot ... before it saves the record in the
//     ended stage"; "When the tracker reports open an issue whose work ended and whose working
//     record has left `issues/` ... This holds whether or not the sprint it ended in is still
//     running"; "When an issue merged and closed in a sprint is later reported open again with a
//     filter configured, the filter command shall run on it ... the next `tracker-issues` event shall
//     list its key"; Sprint flow: "When an issue merges and its record moves to history, a queued
//     issue of the same sprint that depends on it shall start"; "When every planned issue of the
//     running sprint has ended or is held, the system shall settle the sprint"; "When sprint issues
//     are put on the board again while an issue of this sprint has already ended and been moved to
//     history, the system shall not begin it again".
// Behavior (Design › Verification Strategy › Early Verification Point): one sprint with A and B,
//     B depending on A, and a filter command that records each run and admits. A merges ->
//     A's `sources/issues/A.md` is absent once its record says Merged, though the plan names A ->
//     the tracker closes A and A is released -> B starts -> the tracker reports A open with a new
//     body while the sprint still runs -> a new filter run for A is recorded, `sources/issues/A.md`
//     holds the new body, and a `tracker-issues` event's `open` lists A -> B is dropped and released
//     -> the sprint reaches `IssuesSettled`, `issues/` is empty, and `history/<sprint>/A.json` and
//     `B.json` exist. Across the whole run there is exactly one `issue-begun` for A and one for B.
// Failure response: if a working-record reader still needs the record after release, return to
//     Design › Selected Design before building the views (Early Verification Point).
// @dependency: Daemon::tick, intake_pass, filter command process, start_sprint_issues,
//     plan_settled, unmerged_dependencies, RecordingTracker, FakeGitHub
#[test]
fn a_merged_issue_reported_open_again_is_judged_and_published_while_its_sprint_runs() {
    let env = Env::new();
    let mut script = straight(KEY);
    script.extend(straight(OTHER));
    script.insert("facts".into(), json!([{"hang": true}]));
    let mut f = filtered_factory(&env, script, Some(&recording_filter(None)));
    report(&f, &[(KEY, BODY), (OTHER, BODY)]);
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| snapshot(&env, KEY).exists() && snapshot(&env, OTHER).exists(),
    );
    run_sprint(&f, RUNNING, &[(KEY, &[]), (OTHER, &[KEY])]);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    assert_eq!(stage(&f.d, OTHER), Stage::Queued);
    // The tracker closes A when its pull request merges.
    report(&f, &[(OTHER, BODY)]);

    f.gh.merge_as_owner(pr_of(&f.d, KEY));
    let working = working_record(&env, KEY);
    run_until(
        &mut f.d,
        60,
        |d| {
            if d.issue(KEY)
                .unwrap()
                .is_some_and(|r| r.flow.stage == Stage::Merged)
            {
                assert!(
                    !snapshot(&env, KEY).exists(),
                    "a Merged record keeps no snapshot"
                );
            }
        },
        |_| !working.exists(),
    );
    run_until(&mut f.d, 60, |_| {}, |d| stage(d, OTHER) != Stage::Queued);
    assert!(!snapshot(&env, KEY).exists());
    assert_eq!(
        filter_calls(&env).len(),
        2,
        "A is not judged while it is closed"
    );

    report(&f, &[(KEY, REOPENED), (OTHER, BODY)]);
    let published = |d: &Daemon| {
        std::fs::read_to_string(snapshot(&env, KEY)).is_ok_and(|s| s == rendered(KEY, REOPENED))
            && d.open_issues().iter().any(|issue| issue.key == KEY)
    };
    run_until(&mut f.d, 30, |_| {}, published);

    assert_eq!(
        filter_calls(&env).last().unwrap(),
        &(KEY.to_owned(), REOPENED.to_owned())
    );
    let listed = events_where(&env, |e| e["event"] == "tracker-issues");
    assert_eq!(listed.last().unwrap()["open"], json!([KEY, OTHER]));
    assert!(!working.exists(), "A is not begun again");
    assert_eq!(
        f.d.sprint().unwrap().unwrap().stage,
        SprintStage::Running,
        "A is judged while its sprint runs"
    );

    // The tracker closes A again: its plan entry no longer keeps its snapshot.
    report(&f, &[(OTHER, BODY)]);
    run_until(&mut f.d, 30, |_| {}, |_| !snapshot(&env, KEY).exists());
    assert_eq!(
        f.d.sprint().unwrap().unwrap().stage,
        SprintStage::Running,
        "A's snapshot leaves while its sprint runs"
    );

    until_stage(&mut f.d, OTHER, &Stage::WaitingReview);
    support::request_cancel(f.d.store(), OTHER, WORDS);
    run_until(
        &mut f.d,
        60,
        |_| {},
        |_| {
            !events_where(&env, |e| {
                e["event"] == "sprint-fact" && e["fact"] == "IssuesSettled"
            })
            .is_empty()
        },
    );

    assert_eq!(
        std::fs::read_dir(env.state().join("issues"))
            .unwrap()
            .count(),
        0,
        "issues/ is empty"
    );
    for (key, ended) in [(KEY, Stage::Merged), (OTHER, Stage::Dropped)] {
        let entry = env
            .history(RUNNING, key)
            .unwrap_or_else(|| panic!("history/{RUNNING}/{key}.json"));
        assert_eq!(entry.flow.stage, ended, "{key}");
        let begun = events_where(&env, |e| e["event"] == "issue-begun" && e["issue"] == key);
        assert_eq!(begun.len(), 1, "{key}: {begun:?}");
    }
}

// AC: "When a proposal begins (the sprint enters Proposing) while an issue whose work ended is
//     reported open with changed content and its verdict is still pending, whether its release has
//     finished or is still due, the planner shall find no snapshot of the key under
//     `sources/issues/` ... its snapshot is published once proposing ends"; "While a key ... is in
//     the current sprint's plan with no record of the current sprint ... (no snapshot write, no
//     filter run)".
// Behavior (release finished): an issue dropped in sprint A is still reported open. Its body
//     changes while the filter command blocks (verdict pending). Sprint A ends, so the next sprint
//     enters Proposing and its sprint-plan item is filed -> at that filing, `sources/issues/<key>.md`
//     is absent and the published open list omits the key -> the filter admits the changed body ->
//     the snapshot stays unpublished until proposing ends, and then holds the changed body -> a
//     proposal names the key -> a later body change no longer rewrites the snapshot and starts no
//     filter run.
// @dependency: Daemon::tick, intake_pass, filter command process (gated), sprint flow, fake agent
#[test]
fn a_proposal_begun_while_an_ended_issues_changed_content_is_pending_reads_no_snapshot_of_it() {
    let env = Env::new();
    let mut script = straight(KEY);
    script.insert(
        "sprint-plan".into(),
        json!([{"hang": true}, {"hang": true}]),
    );
    let mut f = filtered_factory(&env, script, Some(&recording_filter(Some(2))));
    report(&f, &[(KEY, BODY)]);
    run_until(&mut f.d, 30, |_| {}, |_| snapshot(&env, KEY).exists());
    begin(&mut f, KEY);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    report(&f, &[(KEY, CHANGED)]);
    support::request_cancel(f.d.store(), KEY, WORDS);
    let working = working_record(&env, KEY);
    run_until(&mut f.d, 30, |_| {}, |_| !working.exists());
    run_until(&mut f.d, 30, |_| {}, |_| filter_calls(&env).len() == 2);
    assert_eq!(filter_calls(&env)[1], (KEY.to_owned(), CHANGED.to_owned()));

    enter_proposing(&mut f, &env);

    assert!(!snapshot(&env, KEY).exists(), "at the sprint-plan filing");
    assert!(!f.d.open_issues().iter().any(|issue| issue.key == KEY));
    // A second candidate's judgment starts only once the key's verdict was taken.
    report(&f, &[(KEY, CHANGED), (OTHER, BODY)]);
    std::fs::write(env.filter_file("gate"), "go").unwrap();
    run_until(
        &mut f.d,
        30,
        |d| {
            assert!(!snapshot(&env, KEY).exists(), "unpublished while proposing");
            assert!(!d.open_issues().iter().any(|issue| issue.key == KEY));
        },
        |_| filter_calls(&env).len() == 3,
    );
    assert_eq!(filter_calls(&env)[2].0, OTHER);

    complete_sprint_plan(&mut f, &env, &[]);

    assert_eq!(
        std::fs::read_to_string(snapshot(&env, KEY)).unwrap(),
        rendered(KEY, CHANGED)
    );
    assert!(f.d.open_issues().iter().any(|issue| issue.key == KEY));

    run_until(
        &mut f.d,
        30,
        |_| {},
        |d| d.sprint().unwrap().unwrap().stage == SprintStage::Proposing,
    );
    complete_sprint_plan(&mut f, &env, &[KEY]);
    let earlier_calls = filter_calls(&env).len();
    let judged_since = |key: &str| {
        filter_calls(&env)
            .iter()
            .skip(earlier_calls)
            .any(|(judged, _)| judged == key)
    };
    // Filter runs go one at a time in the tracker's order, so a run for the key, listed first,
    // would be logged before the later candidate's.
    report(
        &f,
        &[
            (KEY, "Export the orders as CSV."),
            (OTHER, BODY),
            (LATER, BODY),
        ],
    );
    run_until(&mut f.d, 30, |_| {}, |_| judged_since(LATER));

    assert_eq!(
        std::fs::read_to_string(snapshot(&env, KEY)).unwrap(),
        rendered(KEY, CHANGED),
        "a proposed key's snapshot is frozen"
    );
    assert!(!judged_since(KEY), "a proposed key is not judged");
}

// AC: same AC as above, "or is still due".
// Behavior (release held by a recovery under way): the same arrangement, with A's release held ->
//     at the sprint-plan filing, `sources/issues/<key>.md` is absent and the open list omits the key
//     -> no filter run starts for the key while the release is due -> the recovery ends and the
//     release finishes -> a filter run starts for the key on its current body.
// @dependency: Daemon::tick, intake_pass, release_issue (recovery marker), filter command process
#[test]
fn a_proposal_begun_while_an_ended_issues_release_is_held_reads_no_snapshot_of_it() {
    let env = Env::new();
    let go = env.dir.path().join("go");
    let mut script = straight(KEY);
    script.insert("sprint-plan".into(), json!([{"hang": true}]));
    let mut f = dropped_with_its_release_held(&env, script, &go);

    enter_proposing(&mut f, &env);

    assert!(!snapshot(&env, KEY).exists(), "at the sprint-plan filing");
    assert!(!f.d.open_issues().iter().any(|issue| issue.key == KEY));
    // Filter runs go one at a time in the tracker's order, so a run for the key, listed first,
    // would be logged before the later candidate's.
    report(&f, &[(KEY, CHANGED), (OTHER, BODY)]);
    run_until(&mut f.d, 30, |_| {}, |_| filter_calls(&env).len() == 2);
    assert!(f.d.issue(KEY).unwrap().unwrap().release_due, "still due");
    assert_eq!(
        filter_calls(&env)[1],
        (OTHER.to_owned(), BODY.to_owned()),
        "no judgment while the release is due"
    );

    std::fs::write(&go, "").unwrap();
    let working = working_record(&env, KEY);
    run_until(&mut f.d, 30, |_| {}, |_| !working.exists());
    run_until(&mut f.d, 30, |_| {}, |_| filter_calls(&env).len() == 3);

    assert_eq!(filter_calls(&env)[2], (KEY.to_owned(), CHANGED.to_owned()));
    assert_moved(&env, KEY, &Stage::Dropped);
}

// AC: "cancellation reaches unfinished work and history holds the record as it ended" (Design ›
//     Acceptance Criteria, cancel); PRD AC-067, AC-079.
// Behavior: an issue dropped with its release held -> a cancel request for that same run, with other
//     words, accepted while the run was live (written as the dashboard writes it, since the
//     dashboard now refuses it), is taken while the release is still due -> the record keeps the
//     words of the cancel that dropped it, and its history entry, once released, holds those words.
// @dependency: Daemon::tick, take_cancels, cancel_issue, release_owed
#[test]
fn a_cancel_taken_after_its_run_ended_leaves_the_ending_as_it_was() {
    let env = Env::new();
    let go = env.dir.path().join("go");
    let mut f = dropped_with_its_release_held(&env, straight(KEY), &go);

    let begun_at = f.d.issue(KEY).unwrap().unwrap().begun_at;
    f.d.store()
        .write_isolated(
            &format!("cancels/{KEY}.json"),
            &ovenspring_daemon::records::CancelRequest {
                words: "Some other words.".into(),
                at: "2026-11-30T09:00:00Z".into(),
                begun_at,
            },
        )
        .unwrap();
    f.d.tick().unwrap();

    assert!(f.d.issue(KEY).unwrap().unwrap().release_due, "still due");
    assert_eq!(
        f.d.issue(KEY).unwrap().unwrap().canceled.as_deref(),
        Some(WORDS)
    );
    std::fs::write(&go, "").unwrap();
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| !working_record(&env, KEY).exists(),
    );
    assert_eq!(
        env.history(SPRINT, KEY).unwrap().canceled.as_deref(),
        Some(WORDS)
    );
}

// AC: "When an approved proposal includes an issue whose work ended in an earlier sprint and whose
//     snapshot intake wrote after that run's release, the system shall begin a new working record for
//     it in the new sprint from that snapshot, starting from the kept branch when one exists"; "When
//     a key is about to be begun and any of those files of the key is still present, the system
//     shall remove them before creating the working record"; Requirements "A later run of a key is a
//     run of its own".
// Behavior: an issue dropped in sprint A after committing work (its branch kept), with a Work Plan
//     and task file left in `plans/` -> the tracker reports it open with a new body, the filter
//     admits it, and sprint B's approved proposal names it -> `issue-begun` for the key with sprint
//     B; `issues/<key>.json` has sprint B, a `begun_at` and the new title; `worktrees/<key>` is on
//     `refs/heads/ovenspring/<key>` and contains A's commit; the requirements item reads the new
//     body; no earlier `plans/<key>.md`, task file or comment source exists before B writes its
//     own; `history/A/<key>.json` still says Dropped with sprint A.
// @dependency: Daemon::tick, start_sprint_issues, begin_issue, worktree::ensure, git, filter command
#[test]
fn a_dropped_issue_reopened_and_approved_next_sprint_begins_a_new_run_on_its_kept_branch() {
    let env = Env::new();
    let mut script = straight(KEY);
    script.insert(
        format!("requirements@{KEY}"),
        json!([requirements(KEY, "small"), {"hang": true}]),
    );
    let mut f = filtered_factory(&env, script, Some(&recording_filter(None)));
    report(&f, &[(KEY, BODY)]);
    run_until(&mut f.d, 30, |_| {}, |_| snapshot(&env, KEY).exists());
    begin(&mut f, KEY);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    let committed = git(
        &env.repo,
        &["rev-parse", &format!("refs/heads/ovenspring/{KEY}")],
    );
    support::request_cancel(f.d.store(), KEY, WORDS);
    let working = working_record(&env, KEY);
    run_until(&mut f.d, 30, |_| {}, |_| !working.exists());
    let state = env.state();
    let left = [
        state.join(format!("plans/{KEY}.md")),
        state.join(format!("plans/tasks/{KEY}-task-01.md")),
        state.join(format!("sources/comments/{KEY}-1.md")),
    ];
    for path in &left {
        write_file(path, "What the earlier run kept.\n");
    }
    *f.tracker.issues.lock().unwrap() = vec![TrackerIssue {
        key: KEY.into(),
        title: "Export refunds".into(),
        author: "Author".into(),
        body: REOPENED.into(),
        url: format!("https://linear.app/acme/issue/{KEY}"),
        state: "Todo".into(),
        ..TrackerIssue::default()
    }];
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| std::fs::read_to_string(snapshot(&env, KEY)).is_ok_and(|s| s.contains(REOPENED)),
    );

    run_sprint(&f, NEXT, &[(KEY, &[])]);
    run_until(&mut f.d, 30, |_| {}, |_| working.exists());

    let begun = events_where(&env, |e| e["event"] == "issue-begun" && e["issue"] == KEY);
    assert_eq!(begun.len(), 2, "{begun:?}");
    assert_eq!(begun[1]["sprint"], NEXT);
    let record = f.d.issue(KEY).unwrap().unwrap();
    assert_eq!(record.sprint.as_deref(), Some(NEXT));
    assert_eq!(record.title, "Export refunds");
    assert_eq!(
        record.url.as_deref(),
        Some("https://linear.app/acme/issue/ACME-123")
    );
    assert_ne!(record.begun_at, "");
    for path in &left {
        assert!(!path.exists(), "{}", path.display());
    }
    let earlier = env.history(SPRINT, KEY).unwrap();
    assert_eq!(
        (earlier.flow.stage, earlier.sprint.as_deref()),
        (Stage::Dropped, Some(SPRINT))
    );

    let checkout = state.join(format!("worktrees/{KEY}"));
    let filed = |env: &Env| {
        events_where(env, |e| {
            e["event"] == "filed"
                && e["issue"] == KEY
                && e["step"] == "requirements"
                && e["sprint"] == NEXT
        })
    };
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| checkout.join(".git").exists() && !filed(&env).is_empty(),
    );
    assert_eq!(
        git(&checkout, &["symbolic-ref", "HEAD"]),
        format!("refs/heads/ovenspring/{KEY}")
    );
    git(
        &checkout,
        &["merge-base", "--is-ancestor", &committed, "HEAD"],
    );
    let item =
        f.d.store()
            .find_item(filed(&env)[0]["item"].as_str().unwrap())
            .unwrap();
    let refs = f.d.store().read_item(&item).unwrap().front.refs;
    assert!(
        refs.iter().any(|r| Path::new(r) == snapshot(&env, KEY)),
        "{refs:?}"
    );
    assert!(
        std::fs::read_to_string(snapshot(&env, KEY))
            .unwrap()
            .contains(REOPENED)
    );
}

// AC: "While the earlier run's release is still due, the earlier record shall keep its sprint, and
//     its history entry shall be written under that sprint"; "When an approved proposal includes a
//     key that has no working record and no snapshot under `sources/issues/` and has a history entry
//     (... an ended run brought back while its release was still due), the system shall begin no run
//     for it ... and write its latest history entry, relabeled with the new sprint, under
//     `history/<new sprint>/`".
// Behavior: key K ends in sprint A with its release held (a recovery under way), and sprint B's
//     approved plan names K -> while held, `issues/K.json` keeps sprint A and no `issue-begun` for K
//     is logged in B -> the recovery ends -> the release writes `history/A/K.json` -> the next pass
//     writes `history/B/K.json` with K's ending and sprint B, and logs no `issue-begun` for K.
// @dependency: Daemon::tick, release_issue (recovery marker), start_sprint_issues, reconcile_sprint
#[test]
fn an_ended_run_of_an_earlier_sprint_is_filed_there_before_the_next_sprint_files_it_as_ended() {
    let env = Env::new();
    let go = env.dir.path().join("go");
    let mut script = straight(KEY);
    script.insert("facts".into(), json!([{"hang": true}]));
    let mut f = dropped_with_its_release_held(&env, script, &go);

    run_sprint(&f, NEXT, &[(KEY, &[])]);
    for pass in 1..=3 {
        f.d.tick().unwrap();
        let record = f.d.issue(KEY).unwrap().unwrap();
        assert_eq!(record.sprint.as_deref(), Some(SPRINT), "pass {pass}");
        assert!(record.release_due, "pass {pass}");
        assert!(env.history(NEXT, KEY).is_none(), "pass {pass}");
    }
    std::fs::write(&go, "").unwrap();
    run_until(&mut f.d, 30, |_| {}, |_| env.history(NEXT, KEY).is_some());

    assert_moved(&env, KEY, &Stage::Dropped);
    let filed = env.history(NEXT, KEY).unwrap();
    assert_eq!(
        (filed.flow.stage, filed.sprint.as_deref()),
        (Stage::Dropped, Some(NEXT))
    );
    let begun = events_where(&env, |e| e["event"] == "issue-begun" && e["issue"] == KEY);
    assert_eq!(begun.len(), 1, "{begun:?}");
    assert!(!snapshot(&env, KEY).exists());
}

// AC: "When an approved proposal includes a key that has no working record and no snapshot under
//     `sources/issues/` and has a history entry (a held run the plan carried forward that the owner
//     merged or canceled before approval, whether during the planner's run or after `PlanDone` ...)
//     ... This holds when the tracker reports the issue open with changed content that the filter
//     would drop"; Sprint flow "When every planned issue of the running sprint has ended or is held,
//     the system shall settle the sprint".
// Behavior, run once per timing, each reported as its own case (after `PlanDone` and before
//     approval; during the planner's run, while the sprint-plan item is doing): a Held issue of
//     sprint A is carried into B's plan. Its pull request is merged by the owner. The release
//     finishes. The tracker reports the issue open with changed content, and the filter command
//     drops it. A later-listed new issue is reported open with it, and its filter run waits until B
//     files the key: the filter runs one issue at a time, taking the first candidate in the
//     tracker's order, so that run starting shows the key was no candidate, and its wait keeps any
//     run from starting before the filing -> on approval: no `issue-begun` for the key;
//     `issues/<key>.json` and `sources/issues/<key>.md` absent; no filter run for the key before B
//     files it;
//     `history/B/<key>.json` says Merged -> B's other issues end -> B reaches `IssuesSettled` -> the
//     filter runs on the key's current content, drops it, and logs `filter-dropped`.
// @dependency: Daemon::tick, start_sprint_issues, intake_pass, filter command process, FakeGitHub
#[test]
fn a_held_issue_merged_after_plan_done_is_filed_in_the_new_sprint_without_a_new_run() {
    let env = Env::new();
    let mut f = held_in_sprint(&env);
    enter_proposing(&mut f, &env);
    complete_sprint_plan(&mut f, &env, &[KEY, OTHER]);
    assert_eq!(
        f.d.sprint().unwrap().unwrap().stage,
        SprintStage::AwaitingApproval
    );

    merge_as_owner(&mut f, &env, KEY);
    report(&f, &[(KEY, CHANGED), (OTHER, BODY), (LATER, BODY)]);

    assert_filed_as_merged_once_approved(&mut f, &env);
}

#[test]
fn a_held_issue_merged_during_the_planners_run_is_filed_in_the_new_sprint_without_a_new_run() {
    let env = Env::new();
    let mut f = held_in_sprint(&env);
    enter_proposing(&mut f, &env);

    merge_as_owner(&mut f, &env, KEY);
    assert_eq!(f.d.sprint().unwrap().unwrap().stage, SprintStage::Proposing);
    complete_sprint_plan(&mut f, &env, &[KEY, OTHER]);
    report(&f, &[(KEY, CHANGED), (OTHER, BODY), (LATER, BODY)]);

    assert_filed_as_merged_once_approved(&mut f, &env);
}

// AC: "When an approved proposal includes a key that has no working record and no snapshot under
//     `sources/issues/` and has a history entry (a held run the plan carried forward that the owner
//     merged or canceled before approval ...) ... so the new sprint lists it with its earlier
//     outcome and settles"; PRD AC-067: the issues that depend on a canceled issue go to the lead.
// Behavior: a Held issue of sprint A is carried into B's plan, and B's other issue depends on it ->
//     the owner cancels the held issue after `PlanDone` and its release finishes -> on approval the
//     key is filed in B as Dropped, and the dependent, begun in B after that ending, is told
//     `DependencyLost` (its exception step goes to the lead) instead of staying Queued -> once the
//     dependent is canceled, B reaches `IssuesSettled`.
// @dependency: Daemon::tick, start_sprint_issues, schedule, take_cancels, release_owed, FakeGitHub
#[test]
fn the_dependent_of_a_held_issue_canceled_before_approval_learns_of_it_and_the_sprint_settles() {
    let env = Env::new();
    let mut f = held_in_sprint(&env);
    enter_proposing(&mut f, &env);
    complete_sprint_plan_with(&mut f, &env, &[(KEY, &[]), (OTHER, &[KEY])]);
    assert_eq!(
        f.d.sprint().unwrap().unwrap().stage,
        SprintStage::AwaitingApproval
    );
    support::request_cancel(f.d.store(), KEY, WORDS);
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| !working_record(&env, KEY).exists(),
    );
    let proposal =
        f.d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Sprint && x.status == DecisionStatus::Pending)
            .expect("the proposal waits for the owner");

    f.channel.push_event(ChannelEvent::Action {
        decision: proposal.id,
        button: Button::Approve,
        user: OWNER.into(),
    });
    run_until(&mut f.d, 30, |_| {}, |_| env.history(NEXT, KEY).is_some());

    assert_eq!(env.history(NEXT, KEY).unwrap().flow.stage, Stage::Dropped);
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| {
            !events_where(&env, |e| {
                e["event"] == "fact" && e["issue"] == OTHER && e["fact"] == "DependencyLost"
            })
            .is_empty()
        },
    );
    support::request_cancel(f.d.store(), OTHER, WORDS);
    run_until(
        &mut f.d,
        60,
        |_| {},
        |_| {
            !events_where(&env, |e| {
                e["event"] == "sprint-fact" && e["sprint"] == NEXT && e["fact"] == "IssuesSettled"
            })
            .is_empty()
        },
    );
}

// AC: Design › Selected Design §7: `ended_at` is "set by `save_issue` when the stage is finished",
//     and a run's page shows when it ended; PRD AC-079.
// Behavior: an issue is held, then the owner cancels it later -> its history entry says Dropped,
//     and its `ended_at` is later than the time it was held.
// @dependency: Daemon::tick, apply_with, save_issue, take_cancels, release_owed
#[test]
fn a_held_issue_canceled_later_ends_at_the_time_of_its_cancel() {
    let env = Env::new();
    let mut f = held_in_sprint(&env);
    let held_at: jiff::Timestamp =
        f.d.issue(KEY)
            .unwrap()
            .unwrap()
            .ended_at
            .unwrap()
            .parse()
            .unwrap();

    support::request_cancel(f.d.store(), KEY, WORDS);
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| !working_record(&env, KEY).exists(),
    );

    let ended = env.history(SPRINT, KEY).unwrap();
    assert_eq!(ended.flow.stage, Stage::Dropped);
    let ended_at: jiff::Timestamp = ended.ended_at.unwrap().parse().unwrap();
    assert!(ended_at > held_at, "{ended_at} is not after {held_at}");
}

/// A filter command that notes each issue it judges in `.ovenspring/calls`, drops an issue whose
/// body is `CHANGED`, and admits every other. Its run on `LATER` waits for `.ovenspring/gate`
/// first, for at most a minute.
fn dropping_changed_filter() -> String {
    format!(
        "input=$(cat)\nprintf '%s\\n' \"$input\" >> .ovenspring/calls\ncase \"$input\" in *'{LATER}'*) i=0; while [ ! -f .ovenspring/gate ] && [ $i -lt 600 ]; do sleep 0.1; i=$((i + 1)); done;; esac\ncase \"$input\" in *'{CHANGED}'*) printf 'Out of scope\\n'; exit 2;; esac\nexit 0\n"
    )
}

/// `KEY`, begun in `SPRINT`, is Held after the owner presses Hold on its merge request. `OTHER` is
/// reported open with it; its requirements wait.
fn held_in_sprint(env: &Env) -> Factory {
    let mut script = straight(KEY);
    // A change to the agent instructions always waits for the owner.
    script.insert(
        format!("implement@{KEY}"),
        json!([implement_run("AGENTS.md")]),
    );
    script.insert(format!("requirements@{OTHER}"), json!([{"hang": true}]));
    script.insert("sprint-plan".into(), json!([{"hang": true}]));
    script.insert("facts".into(), json!([{"hang": true}]));
    let mut f = filtered_factory(env, script, Some(&dropping_changed_filter()));
    report(&f, &[(KEY, BODY), (OTHER, BODY)]);
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| snapshot(env, KEY).exists() && snapshot(env, OTHER).exists(),
    );
    begin(&mut f, KEY);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    f.gh.review(pr_of(&f.d, KEY), "acme-lead", ReviewState::Approved);
    let pending_merge = |d: &Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Merge && x.status == DecisionStatus::Pending)
    };
    run_until(&mut f.d, 60, |_| {}, |d| pending_merge(d).is_some());
    f.channel.push_event(ChannelEvent::Action {
        decision: pending_merge(&f.d).unwrap().id,
        button: Button::Hold,
        user: OWNER.into(),
    });
    until_stage(&mut f.d, KEY, &Stage::Held);
    f
}

/// The owner approves `NEXT`'s proposal of `KEY` and `OTHER`, after `KEY`'s held run merged and
/// was released and the tracker reports `KEY` changed and `LATER` new: the filter takes `LATER`,
/// not `KEY`, and `LATER`'s run holds the filter until `NEXT` files `KEY` as merged, beginning no
/// run of it. `NEXT` settles once `OTHER` ends, and the filter judges `KEY`'s current content.
fn assert_filed_as_merged_once_approved(f: &mut Factory, env: &Env) {
    assert_moved(env, KEY, &Stage::Merged);
    let calls_before = filter_calls(env).len();
    let judged_since = |env: &Env| -> Vec<String> {
        filter_calls(env)[calls_before..]
            .iter()
            .map(|(key, _)| key.clone())
            .collect()
    };
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| judged_since(env).contains(&LATER.to_owned()),
    );
    assert_eq!(
        judged_since(env),
        [LATER],
        "a proposed key is not judged before the new issue"
    );
    let proposal =
        f.d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Sprint && x.status == DecisionStatus::Pending)
            .expect("the proposal waits for the owner");
    f.channel.push_event(ChannelEvent::Action {
        decision: proposal.id,
        button: Button::Approve,
        user: OWNER.into(),
    });
    run_until(&mut f.d, 30, |_| {}, |_| env.history(NEXT, KEY).is_some());

    // `LATER`'s run has held the filter from before the approval until the filing.
    assert_eq!(judged_since(env), [LATER]);
    std::fs::write(env.filter_file("gate"), "go").unwrap();
    let filed = env.history(NEXT, KEY).unwrap();
    assert_eq!(
        (filed.flow.stage, filed.sprint.as_deref()),
        (Stage::Merged, Some(NEXT))
    );
    let begun = events_where(env, |e| e["event"] == "issue-begun" && e["issue"] == KEY);
    assert_eq!(begun.len(), 1, "{begun:?}");
    assert!(!working_record(env, KEY).exists());
    assert!(!snapshot(env, KEY).exists());
    until_stage(&mut f.d, OTHER, &Stage::running(Step::Requirements));
    support::request_cancel(f.d.store(), OTHER, WORDS);
    let settled = |env: &Env| {
        !events_where(env, |e| {
            e["event"] == "sprint-fact" && e["sprint"] == NEXT && e["fact"] == "IssuesSettled"
        })
        .is_empty()
    };
    run_until(&mut f.d, 60, |_| {}, |_| settled(env));
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| !events_where(env, |e| e["event"] == "filter-dropped" && e["issue"] == KEY).is_empty(),
    );

    assert_eq!(
        filter_calls(env).last().unwrap(),
        &(KEY.to_owned(), CHANGED.to_owned())
    );
    assert!(!snapshot(env, KEY).exists());
    assert!(!working_record(env, KEY).exists());
}

// AC: "When an issue held for a sprint's review is carried into a later sprint, the earlier sprint
//     shall still list it as held"; "When a run's page advertises a prototype ... including ... a
//     held run's copy kept at carry-over".
// Behavior: a Held issue of sprint A with a committed prototype is carried into sprint B ->
//     `history/A/<key>.json` says Held with sprint A, `history/A/<key>.html` exists,
//     `issues/<key>.json` has sprint B -> `GET /api/v1/sprints` lists the key in A with ending held
//     -> `GET /api/v1/issues/<key>?sprint=A` has `live: false` -> the checkout's page changes ->
//     `GET /api/v1/issues/<key>/prototype?sprint=A` serves A's copy, and `?sprint=B` the checkout's.
// @dependency: Daemon::tick, start_sprint_issues (carry-over), git, dashboard server
#[test]
fn a_held_issue_carried_into_the_next_sprint_stays_held_in_the_earlier_sprint_with_its_prototype() {
    let env = Env::new();
    let mut script = straight(KEY);
    // A change to the agent instructions always waits for the owner.
    let mut run = implement_run("AGENTS.md");
    run["files"] = json!([{"path": PAGE, "content": PAGE_BYTES}]);
    script.insert(format!("implement@{KEY}"), json!([run]));
    let mut f = factory(&env, script);
    let dash = Dashboard::start(&env);
    begin(&mut f, KEY);
    env.tracker_issue(KEY, "Export", BODY);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    let out = env.state().join("ACME-123-prototype.json");
    std::fs::write(
        &out,
        json!({"path": PAGE, "referenceStrength": "reference", "basis": "No design tokens."})
            .to_string(),
    )
    .unwrap();
    let mut record = f.d.issue(KEY).unwrap().unwrap();
    record
        .outputs
        .insert("prototype".into(), out.display().to_string());
    f.d.store()
        .write_record(&format!("issues/{KEY}.json"), &record)
        .unwrap();
    f.gh.review(pr_of(&f.d, KEY), "acme-lead", ReviewState::Approved);
    let pending_merge = |d: &Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Merge && x.status == DecisionStatus::Pending)
    };
    run_until(&mut f.d, 60, |_| {}, |d| pending_merge(d).is_some());
    f.channel.push_event(ChannelEvent::Action {
        decision: pending_merge(&f.d).unwrap().id,
        button: Button::Hold,
        user: OWNER.into(),
    });
    until_stage(&mut f.d, KEY, &Stage::Held);

    run_sprint(&f, NEXT, &[(KEY, &[])]);
    f.d.tick().unwrap();

    let earlier = env
        .history(SPRINT, KEY)
        .unwrap_or_else(|| panic!("history/{SPRINT}/{KEY}.json"));
    assert_eq!(
        (earlier.flow.stage, earlier.sprint.as_deref()),
        (Stage::Held, Some(SPRINT))
    );
    let kept = env.state().join(format!("history/{SPRINT}/{KEY}.html"));
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), PAGE_BYTES);
    assert_eq!(
        f.d.issue(KEY).unwrap().unwrap().sprint.as_deref(),
        Some(NEXT)
    );
    let sprints = dash.get("/api/v1/sprints").json();
    let earlier_sprint = sprints
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == SPRINT)
        .unwrap();
    assert_eq!(
        earlier_sprint["issues"],
        json!([{"key": KEY, "title": "Export", "ending": "held"}])
    );
    let page = dash
        .get(&format!("/api/v1/issues/{KEY}?sprint={SPRINT}"))
        .json();
    assert_eq!(
        (page["sprint"].clone(), page["live"].clone()),
        (json!(SPRINT), json!(false))
    );
    // The run taken up in the next sprint changes the page in its checkout, so only the copy kept
    // for the earlier sprint still holds the earlier bytes.
    let changed = "<!doctype html>\n<p>Export, changed in the next sprint</p>\n";
    write_file(
        &env.state().join(format!("worktrees/{KEY}/{PAGE}")),
        changed,
    );
    let served = dash.get(&format!("/api/v1/issues/{KEY}/prototype?sprint={SPRINT}"));
    assert_eq!(served.status, 200, "{}", served.body);
    assert_eq!(served.body, PAGE_BYTES);
    let current = dash.get(&format!("/api/v1/issues/{KEY}/prototype?sprint={NEXT}"));
    assert_eq!(current.body, changed);
}

// AC: "When a key is about to be begun and any of those files of the key is still present ... If a
//     removal fails, then the key shall not be begun on that pass; the failure shall be settled as an
//     operation of the sprint, so a second failure in a row stops the sprint for the owner, and the
//     key is begun on the first pass after the files are removable".
// Behavior: the owner approves a proposal of two keys, where K has a leftover `plans/K.md` made
//     unremovable -> on the approval's pass the other key begins; K does not; one
//     `operation-failed` names the sprint, which still runs -> a second failing pass stops the
//     sprint; the lead's `exception` ends blocked, so the owner is sent the sprint's Stopped
//     decision -> the path is made removable and the owner presses Resolved -> K begins
//     (`issue-begun`), and none of the earlier run's plan, task or comment files exist.
// @dependency: Daemon::tick, take_channel_events (approval), start_sprint_issues, reconcile_sprint,
//     begin_issue, settle_sprint, stops, RecordingChannel (Stopped decision, Resolved)
#[test]
fn an_unremovable_run_file_holds_only_its_key_and_stops_the_sprint_on_the_second_failure() {
    let env = Env::new();
    let mut script = Map::new();
    for key in [KEY, OTHER] {
        script.insert(format!("requirements@{key}"), json!([{"hang": true}]));
    }
    script.insert("sprint-plan".into(), json!([{"hang": true}]));
    // `exception` is left unscripted: the lead's step ends blocked, so the stop reaches the owner.
    let mut f = factory(&env, script);
    let state = env.state();
    let plan = state.join(format!("plans/{KEY}.md"));
    unremovable(&plan);
    let left = [
        state.join(format!("plans/tasks/{KEY}-task-01.md")),
        state.join(format!("sources/comments/{KEY}-1.md")),
    ];
    for path in &left {
        write_file(path, "What the earlier run kept.\n");
    }
    let operation = format!("beginning {KEY}");
    let failures = |env: &Env| {
        events_where(env, |e| {
            e["event"] == "operation-failed" && e["operation"] == operation.as_str()
        })
    };
    // The `issue-begun` lines of `KEY` and `OTHER`, with their sprints.
    let begun = |env: &Env| {
        [KEY, OTHER].map(|key| {
            events_where(env, |e| e["event"] == "issue-begun" && e["issue"] == key)
                .iter()
                .map(|e| e["sprint"].clone())
                .collect::<Vec<_>>()
        })
    };
    enter_proposing(&mut f, &env);
    complete_sprint_plan(&mut f, &env, &[KEY, OTHER]);
    let proposal =
        f.d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Sprint && x.status == DecisionStatus::Pending)
            .expect("the proposal waits for the owner");
    f.channel.push_event(ChannelEvent::Action {
        decision: proposal.id,
        button: Button::Approve,
        user: OWNER.into(),
    });

    f.d.tick().unwrap();

    assert_eq!(begun(&env), [vec![], vec![json!(NEXT)]]);
    assert!(!working_record(&env, KEY).exists());
    let first = failures(&env);
    assert_eq!(
        first
            .iter()
            .map(|e| e["sprint"].clone())
            .collect::<Vec<_>>(),
        [json!(NEXT)]
    );
    assert_eq!(f.d.sprint().unwrap().unwrap().stage, SprintStage::Running);

    f.d.tick().unwrap();

    let stopped = f.d.sprint().unwrap().unwrap();
    assert_eq!(
        (failures(&env).len(), stopped.stage, stopped.failed),
        (2, SprintStage::Exception, Some(operation.clone()))
    );
    assert_eq!(begun(&env), [vec![], vec![json!(NEXT)]]);
    let sent_stop = |channel: &RecordingChannel| {
        channel.sent().into_iter().find_map(|sent| {
            if let Sent::Decision(d) = sent
                && d.kind == DecisionKind::Stopped
                && d.issue.is_none()
            {
                return Some(d);
            }
            None
        })
    };
    let channel = f.channel.clone();
    run_until(&mut f.d, 30, |_| {}, |_| sent_stop(&channel).is_some());
    let stop = sent_stop(&channel).unwrap();
    assert_eq!(stop.title, format!("Sprint {NEXT}"));
    let open = f.d.decisions().unwrap();
    assert!(
        open.iter()
            .any(|x| x.id == stop.id && x.status == DecisionStatus::Pending),
        "{open:?}"
    );
    assert!(!working_record(&env, KEY).exists());

    removable_again(&plan);
    f.channel.push_event(ChannelEvent::Action {
        decision: stop.id,
        button: Button::Resolved,
        user: OWNER.into(),
    });
    run_until(&mut f.d, 30, |_| {}, |_| working_record(&env, KEY).exists());

    assert_eq!(f.d.sprint().unwrap().unwrap().stage, SprintStage::Running);
    assert_eq!(begun(&env), [vec![json!(NEXT)], vec![json!(NEXT)]]);
    let remaining: Vec<&PathBuf> = std::iter::once(&plan)
        .chain(&left)
        .filter(|path| path.exists())
        .collect();
    assert_eq!(remaining, Vec::<&PathBuf>::new());
}

// AC: "When a stopped sprint is resumed, the system shall supersede only the open Spec, Recovery
//     and Stopped decisions about the sprint ... and leave open the issue decisions made in that
//     sprint. The items the factory files for a sprint step shall name the answers of the sprint's
//     own decisions only".
// Behavior: a running sprint with an issue's pending Spec decision (it carries the sprint) is
//     stopped and resumed -> the sprint's Stopped decision is superseded; the issue's Spec decision
//     stays open -> the next sprint-step item filed names no answer of an issue decision.
// @dependency: Daemon::tick, Daemon::recover (resume_sprint), file_sprint_step, new_decision
#[test]
fn a_resumed_sprint_leaves_its_issue_decisions_open_and_its_items_name_only_sprint_answers() {
    let env = Env::new();
    let mut f = asking_in_running(&env);
    run_until(
        &mut f.d,
        60,
        |_| {},
        |d| pending_spec(d, Some(KEY)).is_some() && pending_spec(d, Some(OTHER)).is_some(),
    );
    let answered = pending_spec(&f.d, Some(KEY)).unwrap();
    let open = pending_spec(&f.d, Some(OTHER)).unwrap();
    assert_eq!(answered.sprint.as_deref(), Some(RUNNING));
    assert_eq!(open.sprint.as_deref(), Some(RUNNING));
    assert_run_lines_carry(&env, KEY, RUNNING);
    let issue_answer = env
        .state()
        .join(format!("sources/answers/{}.md", answered.id));
    f.channel.push_event(
        f.channel
            .reply_to(&answered.id, "Active orders only.", OWNER),
    );
    run_until(&mut f.d, 30, |_| {}, |_| issue_answer.exists());

    // The sprint stops as an operation's failure leaves it: with the lead, Running to return to.
    let mut stopped = f.d.sprint().unwrap().unwrap();
    stopped.resume = Some(Box::new(SprintStage::Running));
    stopped.failed = Some("starting the sprint's issues".into());
    stopped.failure = Some("disk full".into());
    stopped.stage = SprintStage::Exception;
    f.d.store().write_record("sprint.json", &stopped).unwrap();
    run_until(&mut f.d, 60, |_| {}, |d| pending_spec(d, None).is_some());
    let sprint_question = pending_spec(&f.d, None).unwrap();
    assert_eq!(sprint_question.sprint.as_deref(), Some(RUNNING));
    let sprint_answer = env
        .state()
        .join(format!("sources/answers/{}.md", sprint_question.id));
    f.channel.push_event(
        f.channel
            .reply_to(&sprint_question.id, "Yes, at night.", OWNER),
    );
    run_until(
        &mut f.d,
        60,
        |_| {},
        |d| pending_spec(d, None).is_some_and(|x| x.id != sprint_question.id),
    );
    let superseded = pending_spec(&f.d, None).unwrap();
    // The sprint's open Stopped decision, as `report_stopped_for` leaves it when the lead could
    // not be launched.
    let stop = ovenspring_daemon::owner::DecisionRecord {
        id: format!("sprint-{RUNNING}-stopped-90"),
        kind: DecisionKind::Stopped,
        message: None,
        ..superseded.clone()
    };
    f.d.store()
        .write_isolated(&format!("decisions/{}.json", stop.id), &stop)
        .unwrap();

    // Each exception item names the sprint's own answers, and never the issue's.
    let refs = exception_refs(&f.d, &env);
    assert_eq!(refs.len(), 2, "{refs:?}");
    let names = |refs: &[String], path: &Path| refs.iter().any(|r| Path::new(r) == path);
    assert!(refs.iter().all(|r| !names(r, &issue_answer)), "{refs:?}");
    assert!(names(&refs[1], &sprint_answer), "{:?}", refs[1]);

    // The factory starts again with the sprint stopped: it resumes.
    f.d.recover().unwrap();

    let status = |id: &str| {
        let decisions = f.d.decisions().unwrap();
        decisions.into_iter().find(|x| x.id == id).unwrap().status
    };
    assert_eq!(status(&superseded.id), DecisionStatus::Superseded);
    assert_eq!(status(&stop.id), DecisionStatus::Superseded);
    assert_eq!(status(&open.id), DecisionStatus::Pending);
    assert_eq!(f.d.sprint().unwrap().unwrap().stage, SprintStage::Running);
}

// AC: "When the owner presses a Slack ... button posted before the key's working record began ...
//     no app shall start", and the cancel refusal for another run (Design › Acceptance Criteria);
//     security review S003: a decision of a run that ended must not stay open for a later run of
//     the key.
// Behavior: `KEY` waits on a pending Spec decision -> the ending's save is made and the daemon
//     stops before it superseded the issue's decisions (the record written Dropped with its release
//     due) -> the release runs -> the decision is superseded and the record moves to history.
// @dependency: Daemon::tick, release_owed, supersede_open_decisions
#[test]
fn a_release_supersedes_the_decisions_an_interrupted_ending_left_open() {
    let env = Env::new();
    let mut f = asking_in_running(&env);
    run_until(
        &mut f.d,
        30,
        |_| {},
        |d| pending_spec(d, Some(KEY)).is_some(),
    );
    let open = pending_spec(&f.d, Some(KEY)).unwrap();
    let mut ended = f.d.issue(KEY).unwrap().unwrap();
    ended.flow.stage = Stage::Dropped;
    ended.release_due = true;
    f.d.store()
        .write_record(&format!("issues/{KEY}.json"), &ended)
        .unwrap();

    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| !working_record(&env, KEY).exists(),
    );

    let after =
        f.d.decisions()
            .unwrap()
            .into_iter()
            .find(|d| d.id == open.id)
            .unwrap();
    assert_eq!(after.status, DecisionStatus::Superseded);
    assert_eq!(
        env.history(RUNNING, KEY).unwrap().flow.stage,
        Stage::Dropped
    );
}

/// `RUNNING` runs with `KEY` and `OTHER` begun in it. Each issue's requirements ask the owner a
/// question (`KEY`'s then waits); the lead's `exception` asks the owner twice.
fn asking_in_running(env: &Env) -> Factory {
    let ask = |question: &str| {
        json!({"output": {"decision": "ask", "question": question, "structuralScale": "small",
            "convergence": {"outcome": "Orders export as CSV"}, "evidence": "README.md"}})
    };
    let lead_asks = |question: &str| json!({"output": {"action": "ask", "note": "The export job failed.", "question": question}});
    let mut script = Map::new();
    script.insert(
        format!("requirements@{KEY}"),
        json!([ask("Should the export include archived orders?"), {"hang": true}]),
    );
    script.insert(
        format!("requirements@{OTHER}"),
        json!([ask("Which columns does the export need?")]),
    );
    script.insert(
        "exception".into(),
        json!([
            lead_asks("May the export job run at night?"),
            lead_asks("May the export job skip archived orders?"),
        ]),
    );
    let mut f = factory(env, script);
    run_sprint(&f, RUNNING, &[(KEY, &[]), (OTHER, &[])]);
    for key in [KEY, OTHER] {
        let record = ovenspring_daemon::issues::IssueRecord::new(key, "Export", vec![], RUNNING);
        f.d.begin_issue(&record).unwrap();
    }
    f
}

/// The pending Spec decision about `issue`, or about the sprint when `None`.
fn pending_spec(
    d: &Daemon,
    issue: Option<&str>,
) -> Option<ovenspring_daemon::owner::DecisionRecord> {
    d.decisions().unwrap().into_iter().find(|x| {
        x.kind == DecisionKind::Spec
            && x.issue.as_deref() == issue
            && x.status == DecisionStatus::Pending
    })
}

/// `key`'s requirements launches, its `issue-begun` and its filings all carry `sprint`.
fn assert_run_lines_carry(env: &Env, key: &str, sprint: &str) {
    let launches = std::fs::read_to_string(env.state().join("launches.jsonl")).unwrap();
    let requirements: Vec<Value> = launches
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .filter(|l| l["issue"] == key && l["step"] == "requirements")
        .collect();
    assert_ne!(requirements, Vec::<Value>::new());
    assert!(
        requirements.iter().all(|l| l["sprint"] == sprint),
        "{requirements:?}"
    );
    let begun = events_where(env, |e| e["event"] == "issue-begun" && e["issue"] == key);
    assert_eq!(begun[0]["sprint"], sprint);
    let filed = events_where(env, |e| e["event"] == "filed" && e["issue"] == key);
    assert!(filed.iter().all(|e| e["sprint"] == sprint), "{filed:?}");
}

/// The refs of each `exception` item filed for the sprint, in filing order.
fn exception_refs(d: &Daemon, env: &Env) -> Vec<Vec<String>> {
    events_where(env, |e| {
        e["event"] == "filed" && e["step"] == "exception" && e["issue"].is_null()
    })
    .iter()
    .map(|e| {
        let path = d.store().find_item(e["item"].as_str().unwrap()).unwrap();
        d.store().read_item(&path).unwrap().front.refs
    })
    .collect()
}

// ---------------------------------------------------------------------------------------------
// Slice 3: views of past work over a key worked in two sprints
// ---------------------------------------------------------------------------------------------
//
// Shared arrangement `worked_in_two_sprints` (built through the daemon, not written by hand): key
// K runs in sprint A. Its requirements output, findings and launches are A's. K is canceled and
// released. The tracker reports K open with a new title, the filter admits it, and sprint B's
// approved proposal names it. K's run in B produces distinct requirements and findings, and it
// waits on a pending Merge decision. Oracles are the literal texts the fake agents wrote for each
// run, and the launch ids logged before B began.

/// The title the tracker gives K once it is reported open again.
const RETITLED: &str = "Export refunds";

/// A small issue's requirements output, its texts marked with `run`.
fn marked_requirements(run: &str) -> Value {
    json!({"output": {
        "scopeEvidence": {"affectedFiles": [], "affectedLayers": ["backend"], "executionRoute": {"status": "evident"}},
        "costEvidence": {"drivers": [{"fact": format!("{run}: orders sit in one table")}], "unknowns": []},
        "convergence": {"outcome": format!("{run}: orders export as CSV"), "requirements": [],
                        "nonGoals": [format!("{run}: no PDF export")]},
        "structuralScale": "small", "decision": "proceed"
    }})
}

/// What a marked review can find, in order; a run's review raises the first `n`.
const FLAWS: [&str; 2] = ["the last page is lost.", "the header row is lost."];

/// The id of the `i`th finding of a marked review.
fn finding_id(i: usize) -> String {
    format!("F00{}", i + 1)
}

/// A code review with the first `n` of [`FLAWS`], then its recheck passing; the findings' texts
/// marked with `run`.
fn marked_review(run: &str, n: usize) -> [Value; 2] {
    let findings: Vec<Value> = FLAWS[..n]
        .iter()
        .enumerate()
        .map(|(i, flaw)| json!({"id": finding_id(i), "location": "src/export.ts:1",
                                "description": format!("{run}: {flaw}"), "suggestion": "Include it."}))
        .collect();
    let resolved: Vec<Value> = (0..n)
        .map(|i| {
            json!({"id": finding_id(i), "prior_disposition": "apply", "status": "resolved",
                        "evidence": "src/export.ts"})
        })
        .collect();
    [
        json!({"output": {"verdict": "needs-improvement", "findings": findings}, "verdict": "findings"}),
        json!({"output": {"verdict": "pass", "prior_feedback_reconciliation": resolved}, "verdict": "pass"}),
    ]
}

/// The response applying each of a marked review's `n` findings, its reasons marked with `run`.
fn marked_response(run: &str, n: usize) -> Value {
    let dispositions: Vec<Value> = (0..n)
        .map(|i| {
            json!({"id": finding_id(i), "review": "code-review/1", "disposition": "apply",
                        "reason": format!("{run}: AC 1 exports every row")})
        })
        .collect();
    json!({"change": {"path": "src/export.ts", "content": "last page\n"},
           "output": {"status": "completed", "taskName": "F001", "changeSummary": "Keep the last page",
                      "requiresTestReview": false, "dispositions": dispositions}})
}

/// Whether the launch `id` (`<filed>-<step>-<key>[-<n>].<attempt>`) ran `step`.
fn of_step(id: &str, step: &str) -> bool {
    id.contains(&format!("-{step}-{KEY}"))
}

/// The `<item>.<attempt>` id of every launch of `key` logged so far, oldest first.
fn launch_ids(env: &Env, key: &str) -> Vec<String> {
    std::fs::read_to_string(env.state().join("launches.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .filter(|l| l["issue"] == key && l.get("role").is_some())
        .map(|l| format!("{}.{}", l["item"].as_str().unwrap(), l["attempt"]))
        .collect()
}

/// `KEY` begun in `SPRINT` with `script`, admitted by a recording filter; with `delete`, released
/// folders are deleted with it.
fn first_run(
    env: &Env,
    script: Map<String, Value>,
    delete: Option<ovenspring_daemon::DeleteFolder>,
) -> Factory {
    let mut f = filtered_factory_deleting(env, script, Some(&recording_filter(None)), delete);
    report(&f, &[(KEY, BODY)]);
    run_until(&mut f.d, 30, |_| {}, |_| snapshot(env, KEY).exists());
    begin(&mut f, KEY);
    f
}

/// `KEY`'s run in `SPRINT`, waiting for review, is canceled and released. The tracker then
/// reports it open as [`RETITLED`] with `REOPENED`, intake admits it, and `NEXT` begins with it.
/// Returns the ids of the launches of the run in `SPRINT`.
fn canceled_and_begun_again(f: &mut Factory, env: &Env) -> Vec<String> {
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    let earlier = launch_ids(env, KEY);
    support::request_cancel(f.d.store(), KEY, WORDS);
    let working = working_record(env, KEY);
    run_until(&mut f.d, 30, |_| {}, |_| !working.exists());
    *f.tracker.issues.lock().unwrap() = vec![TrackerIssue {
        key: KEY.into(),
        title: RETITLED.into(),
        author: "Author".into(),
        body: REOPENED.into(),
        url: format!("https://linear.app/acme/issue/{KEY}"),
        state: "Todo".into(),
        ..TrackerIssue::default()
    }];
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| std::fs::read_to_string(snapshot(env, KEY)).is_ok_and(|s| s.contains(REOPENED)),
    );
    run_sprint(f, NEXT, &[(KEY, &[])]);
    run_until(&mut f.d, 30, |_| {}, |_| working.exists());
    earlier
}

/// The two runs of `KEY`: the factory, and the launch ids of each run.
struct TwoRuns {
    f: Factory,
    a: Vec<String>,
    b: Vec<String>,
}

/// The agents' script for `KEY`'s two runs: each run's requirements, review and response marked
/// with its sprint, and B's change waiting on the owner.
fn two_runs_script() -> Map<String, Value> {
    let mut script = straight(KEY);
    // A's review raises one finding and B's two, so each launch's counts name its own run.
    let [a_review, a_recheck] = marked_review("A", 1);
    let [b_review, b_recheck] = marked_review("B", 2);
    script.insert(
        format!("requirements@{KEY}"),
        json!([marked_requirements("A"), marked_requirements("B")]),
    );
    // A change to the agent instructions always waits for the owner, so B waits on a decision.
    script.insert(
        format!("implement@{KEY}"),
        json!([
            implement_run(&format!("src/{KEY}.ts")),
            implement_run("AGENTS.md")
        ]),
    );
    script.insert(
        format!("code-review@{KEY}"),
        json!([a_review, a_recheck, b_review, b_recheck]),
    );
    script.insert(
        format!("review-response@{KEY}"),
        json!([marked_response("A", 1), marked_response("B", 2)]),
    );
    script.insert(
        format!("rerun-check@{KEY}"),
        json!([{"output": {"rerun": []}}]),
    );
    script
}

/// `worked_in_two_sprints`, above. With `delete`, released folders are deleted with it.
fn worked_in_two_sprints(env: &Env, delete: Option<ovenspring_daemon::DeleteFolder>) -> TwoRuns {
    let script = two_runs_script();
    let mut f = first_run(env, script, delete);
    let a = canceled_and_begun_again(&mut f, env);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    f.gh.review(pr_of(&f.d, KEY), "acme-lead", ReviewState::Approved);
    run_until(&mut f.d, 60, |_| {}, |d| pending_merge(d, KEY).is_some());
    let b = launch_ids(env, KEY)
        .into_iter()
        .filter(|id| !a.contains(id))
        .collect();
    TwoRuns { f, a, b }
}

/// The pending Merge decision about `key`.
fn pending_merge(d: &Daemon, key: &str) -> Option<ovenspring_daemon::owner::DecisionRecord> {
    d.decisions().unwrap().into_iter().find(|x| {
        x.kind == DecisionKind::Merge
            && x.issue.as_deref() == Some(key)
            && x.status == DecisionStatus::Pending
    })
}

/// The texts of a page's findings.
fn finding_texts(page: &Value) -> Vec<String> {
    page["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["text"].as_str().unwrap().to_owned())
        .collect()
}

fn sorted(ids: &[String]) -> Vec<String> {
    let mut ids = ids.to_vec();
    ids.sort();
    ids
}

// AC: "When the owner opens `/issues/{key}?sprint={id}`, the page shall show that sprint's run of
//     the issue ... When no sprint is given, the page shall show the working record when there is
//     one"; "While sprint B works on a key that sprint A worked on before, A's page and the Activity
//     rows and drawer of A's launches shall show A's requirements, findings and task context, and a
//     pending decision shall appear only on B's page"; "When an issue dropped in sprint A is worked
//     again in sprint B, sprint A shall list it as dropped with sprint A's launches and cost";
//     "The events page shall name every issue that has a working record or a history entry by its
//     title"; Error Handling "unknown `sprint` query ... 404".
// Behavior: over `worked_in_two_sprints`:
//     `GET /api/v1/issues/K?sprint=A` has A's title, outcome (canceled), A's requirements and
//     findings, only A's launches and their cost, no decision, `live: false`;
//     `GET /api/v1/issues/K?sprint=B` has B's, the pending decision, `live: true` and B's `begunAt`;
//     `GET /api/v1/issues/K` equals the B answer; `GET /api/v1/issues/K?sprint=<unknown id>` is 404
//     "No such issue."; `GET /api/v1/sprints` lists K in A as canceled with A's launches and cost
//     only; `GET /api/v1/launches?sprint=` lists each run's own launches, and the drawer of A's
//     review shows its own finding; the events page's issue filter names K by its newest title.
// @dependency: Daemon::tick, dashboard server, history readers (through the API only)
#[test]
fn each_sprints_page_of_a_key_worked_twice_shows_only_that_runs_work() {
    let env = Env::new();
    let runs = worked_in_two_sprints(&env, None);
    let dash = Dashboard::start(&env);

    let a = dash
        .get(&format!("/api/v1/issues/{KEY}?sprint={SPRINT}"))
        .json();
    let b = dash
        .get(&format!("/api/v1/issues/{KEY}?sprint={NEXT}"))
        .json();
    let unnamed = dash.get(&format!("/api/v1/issues/{KEY}")).json();
    let unknown = dash.get(&format!("/api/v1/issues/{KEY}?sprint=20990101-000000"));

    assert_a_page(&a, &runs);
    let begun_at = runs.f.d.issue(KEY).unwrap().unwrap().begun_at;
    assert_eq!(
        (&b["sprint"], &b["title"], &b["live"], &b["begunAt"]),
        (
            &json!(NEXT),
            &json!(RETITLED),
            &json!(true),
            &json!(begun_at)
        )
    );
    assert_eq!(b["outcome"], "B: orders export as CSV");
    assert_eq!(
        finding_texts(&b),
        [
            "B: the last page is lost. Include it.",
            "B: the header row is lost. Include it."
        ]
    );
    assert_eq!(b["launches"], json!(runs.b.len()));
    assert_ne!(b["decision"], Value::Null, "{b}");
    assert_eq!(unnamed, b);
    assert_eq!(
        (unknown.status, unknown.json()["errors"]["request"].clone()),
        (404, json!("No such issue."))
    );
    assert_a_listed_in_its_sprint(&dash, &runs);
    assert_runs_listed_by_sprint(&dash, &runs);
    let events = dash.get("/api/v1/events").json();
    assert!(
        events["issues"]
            .as_array()
            .unwrap()
            .contains(&json!({"key": KEY, "title": RETITLED})),
        "{}",
        events["issues"]
    );
}

/// What `n` fake launches cost: each reports 0.01.
fn fake_cost(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap()) * 0.01
}

/// A's page: A's title, ending, requirements, findings, launches and cost, past work with no
/// decision.
fn assert_a_page(a: &Value, runs: &TwoRuns) {
    assert_eq!(
        (&a["sprint"], &a["title"], &a["now"]["ended"], &a["live"]),
        (
            &json!(SPRINT),
            &json!("Export"),
            &json!("canceled"),
            &json!(false)
        )
    );
    assert_eq!(a["outcome"], "A: orders export as CSV");
    assert_eq!(a["nonGoals"], json!(["A: no PDF export"]));
    assert_eq!(a["scaleEvidence"], json!(["A: orders sit in one table"]));
    assert_eq!(finding_texts(a), ["A: the last page is lost. Include it."]);
    assert_eq!(a["launches"], json!(runs.a.len()));
    assert!(
        (a["costUsd"].as_f64().unwrap() - fake_cost(runs.a.len())).abs() < 1e-9,
        "{a}"
    );
    assert_eq!(a["decision"], Value::Null);
}

/// Sprints lists the key in A as A's run ended, with A's launches and cost only.
fn assert_a_listed_in_its_sprint(dash: &Dashboard, runs: &TwoRuns) {
    let sprints = dash.get("/api/v1/sprints").json();
    let earlier = sprints
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == SPRINT)
        .unwrap()
        .clone();
    assert_eq!(
        earlier["issues"],
        json!([{"key": KEY, "title": "Export", "ending": "canceled"}])
    );
    assert_eq!(earlier["launches"], json!(runs.a.len()));
    assert!((earlier["costUsd"].as_f64().unwrap() - fake_cost(runs.a.len())).abs() < 1e-9);
}

/// Activity lists each sprint's own launches of the key, and each run's first review and its
/// response show that run's findings (A one, B two), in the list and the drawer alike.
fn assert_runs_listed_by_sprint(dash: &Dashboard, runs: &TwoRuns) {
    for (sprint, ids, findings) in [(SPRINT, &runs.a, 1), (NEXT, &runs.b, 2)] {
        let rows: BTreeMap<String, Value> = dash
            .get(&format!("/api/v1/launches?issue={KEY}&sprint={sprint}"))
            .json()
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["id"].as_str().unwrap().to_owned(), r["detail"].clone()))
            .collect();
        assert_eq!(rows.keys().cloned().collect::<Vec<_>>(), sorted(ids));
        let review = ids.iter().find(|id| of_step(id, "code-review")).unwrap();
        let response = ids
            .iter()
            .find(|id| of_step(id, "review-response"))
            .unwrap();
        let drawer =
            |id: &str| dash.get(&format!("/api/v1/launches/{id}")).json()["detail"].clone();
        assert_eq!(
            (
                &rows[review]["found"],
                &drawer(review)["found"],
                &rows[response]["applied"],
                &drawer(response)["applied"],
            ),
            (
                &json!(findings),
                &json!(findings),
                &json!(findings),
                &json!(findings)
            ),
            "{sprint}"
        );
    }
}

// AC: "While sprint B works on a key that sprint A worked on before, ... the Activity rows and
//     drawer of A's launches shall show A's requirements".
// Behavior: K's requirements judge it small in A; K is canceled and begun again in B, whose
//     requirements judge it medium -> each sprint's requirements launch shows its own run's scale
//     (A small, B medium) in the Activity list and the drawer alike.
// @dependency: Daemon::tick, dashboard server (`/launches`, `/launches/<id>`), fake agents
#[test]
fn a_requirements_launch_shows_the_scale_its_own_run_judged() {
    let env = Env::new();
    let mut script = straight(KEY);
    script.insert(
        format!("requirements@{KEY}"),
        json!([requirements(KEY, "small"), requirements(KEY, "medium")]),
    );
    script.insert(format!("codebase-analysis@{KEY}"), json!([{"hang": true}]));
    let mut f = first_run(&env, script, None);
    let a = canceled_and_begun_again(&mut f, &env);
    run_until(
        &mut f.d,
        30,
        |_| {},
        |_| {
            launch_ids(&env, KEY)
                .iter()
                .any(|id| of_step(id, "codebase-analysis"))
        },
    );
    let b: Vec<String> = launch_ids(&env, KEY)
        .into_iter()
        .filter(|id| !a.contains(id))
        .collect();
    let dash = Dashboard::start(&env);

    // A run's last requirements launch is the one that judged; the preparation before it judged
    // nothing.
    let shown = |sprint: &str, ids: &[String]| {
        let id = ids.iter().rfind(|id| of_step(id, "requirements")).unwrap();
        let row = dash
            .get(&format!("/api/v1/launches?issue={KEY}&sprint={sprint}"))
            .json()
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id.as_str())
            .unwrap()["detail"]["scale"]
            .clone();
        let drawer = dash.get(&format!("/api/v1/launches/{id}")).json()["detail"]["scale"].clone();
        (row, drawer)
    };

    assert_eq!(shown(SPRINT, &a), (json!("small"), json!("small")));
    assert_eq!(shown(NEXT, &b), (json!("medium"), json!("medium")));
}

/// A decompose run that writes one task file per `(id, dependencies)` and reports them.
fn decompose_run(tasks: &[(&str, &str)]) -> Value {
    let path = |id: &str| format!("$STATE/plans/tasks/{KEY}-task-{id}.md");
    let files: Vec<Value> = tasks
        .iter()
        .map(|(id, deps)| json!({"path": path(id), "content": support::scripts::task_file(id, deps)}))
        .collect();
    let paths: Vec<String> = tasks.iter().map(|(id, _)| path(id)).collect();
    json!({"files": files, "output": {"status": "completed", "paths": paths}})
}

/// The task context Activity shows for each launch of `KEY`: `(tasks, task)` by launch id.
fn task_context(dash: &Dashboard) -> BTreeMap<String, (Value, Value)> {
    dash.get(&format!("/api/v1/launches?issue={KEY}"))
        .json()
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["id"].as_str().unwrap().to_owned(),
                (r["detail"]["tasks"].clone(), r["detail"]["task"].clone()),
            )
        })
        .collect()
}

// AC: "A task number and count shall come from A's own latest installation and A's task list, so a
//     launch of A shows none from B, and a launch of A before A's latest installation shows none, as
//     `docs/design/replacement-work-plan-design.md` AC-7 states ... a run that ended shows no task
//     names".
// Behavior: in run A, K installs a first plan of two independent tasks; T2 ends blocked, the lead redesigns, and a
//     replacement plan reuses T2's task path. K is canceled and begun again in B, where it installs
//     its own plan of three tasks -> A's launches from before the replacement have no task number
//     or count. A's replacement decompose counts one task, and A's launch after it shows task 1 of
//     1 with no name. B's decompose counts three, and B's first launch shows task 1 of 3, named.
// @dependency: Daemon::tick, dashboard server (`/launches`, `/launches/<id>`), fake agents
#[test]
fn a_launch_shows_the_task_number_of_its_own_runs_installation_only() {
    let env = Env::new();
    let mut script = support::scripts::designed(KEY, &[], &[("T1", "none"), ("T2", "none")]);
    let doc = format!("docs/design/{KEY}.md");
    let design = |text: &str| {
        json!({"change": {"path": doc, "content": text},
               "output": {"status": "completed", "documentType": "DesignDoc", "path": doc}})
    };
    script.insert(
        format!("design@{KEY}"),
        json!([
            design("# A\n"),
            design("Revised after the blocked task.\n"),
            design("# B\n")
        ]),
    );
    script.insert(
        format!("exception@{KEY}"),
        json!([{"output": {"action": "redesign", "note": "The task needs a revised design."}}]),
    );
    script.insert(
        format!("decompose@{KEY}"),
        json!([
            decompose_run(&[("T1", "none"), ("T2", "none")]),
            decompose_run(&[("T2", "none")]),
            decompose_run(&[("T1", "none"), ("T2", "none"), ("T3", "none")]),
        ]),
    );
    script.insert(
        format!("implement@{KEY}"),
        json!([
            implement_run("src/a1.ts"),
            {"change": {"path": "src/a2.ts", "content": "export\n"}, "status": "blocked"},
            implement_run("src/a2.ts"),
            implement_run("src/b1.ts"),
            {"hang": true},
        ]),
    );
    let mut f = first_run(&env, script, None);
    let a = canceled_and_begun_again(&mut f, &env);
    let implements = |env: &Env| {
        launch_ids(env, KEY)
            .iter()
            .filter(|id| of_step(id, "implement"))
            .count()
    };
    run_until(&mut f.d, 120, |_| {}, |_| implements(&env) == 5);
    let dash = Dashboard::start(&env);

    let context = task_context(&dash);

    let of = |step: &str, ids: &[String]| -> Vec<(Value, Value)> {
        ids.iter()
            .filter(|id| of_step(id, step))
            .map(|id| context[id].clone())
            .collect()
    };
    let b: Vec<String> = launch_ids(&env, KEY)
        .into_iter()
        .filter(|id| !a.contains(id))
        .collect();
    let none = (Value::Null, Value::Null);
    assert_eq!(of("decompose", &a), [none.clone(), (json!(1), Value::Null)]);
    assert_eq!(
        of("implement", &a),
        [
            none.clone(),
            none.clone(),
            (Value::Null, json!({"number": 1, "of": 1, "name": null})),
        ]
    );
    assert_eq!(of("decompose", &b), [(json!(3), Value::Null)]);
    assert_eq!(
        of("implement", &b)[0],
        (Value::Null, json!({"number": 1, "of": 3, "name": "T1"}))
    );
    let after = a.iter().rfind(|id| of_step(id, "implement")).unwrap();
    let drawer = dash.get(&format!("/api/v1/launches/{after}")).json();
    assert_eq!(
        drawer["detail"]["task"],
        json!({"number": 1, "of": 1, "name": null})
    );
}

// AC: "When the owner downloads a sprint's records, the download shall include the launches,
//     events, decisions and approvals of that sprint, and none of another sprint's run of the same
//     key. Its `issue-begun` events and the `cleanup-error` events of its issues' releases, an
//     off-the-loop deletion failure included, shall be in it. When the owner downloads an issue's
//     records, the download shall include every run of the key".
// Behavior: over `worked_in_two_sprints`, with A's release given a deletion that fails off the loop
//     and is logged while B works -> sprint A's export holds A's launches, A's `issue-begun`, A's
//     fact events and that `cleanup-error`, and nothing of B. Once the owner approves B's Merge
//     decision, sprint B's export holds B's own launches, `issue-begun`, fact events, Merge decision,
//     its approval and its `decision-answered` event, and nothing of A. The `issue:K` export holds both runs' lines. Fact lines
//     are compared whole against each run's own lines.
// @dependency: Daemon::tick, dashboard server (download), append_event sprint stamping
#[test]
fn a_sprint_export_holds_only_its_own_run_of_a_key_and_the_issue_export_holds_every_run() {
    let env = Env::new();
    let (runs, merge) = approved_after_a_failed_deletion(&env);
    // The key's fact lines each run logged, split where B's `issue-begun` is: the oracle for the
    // sprint stamps.
    let events = env.events();
    let b_begun = events
        .iter()
        .rposition(|e| e["event"] == "issue-begun" && e["issue"] == KEY)
        .unwrap();
    let (a_facts, b_facts) = (facts_of(&events[..b_begun]), facts_of(&events[b_begun..]));
    assert!(!a_facts.is_empty() && !b_facts.is_empty());
    let dash = Dashboard::start(&env);

    let a = exported(&dash, &format!("sprint:{SPRINT}"));
    let b = exported(&dash, &format!("sprint:{NEXT}"));
    let issue = exported(&dash, &format!("issue:{KEY}"));

    assert_eq!(
        a,
        Holdings {
            launches: sorted(&runs.a),
            begun: vec![json!(SPRINT)],
            facts: a_facts.clone(),
            cleanup_error: true,
            decisions: vec![],
            approvals: vec![],
            answered: vec![],
        }
    );
    assert_eq!(
        b,
        Holdings {
            launches: sorted(&runs.b),
            begun: vec![json!(NEXT)],
            facts: b_facts.clone(),
            cleanup_error: false,
            decisions: vec![json!(merge)],
            approvals: vec![json!(merge)],
            answered: vec![json!(merge)],
        }
    );
    assert_eq!(
        issue,
        Holdings {
            launches: sorted(&[runs.a.clone(), runs.b.clone()].concat()),
            begun: vec![json!(SPRINT), json!(NEXT)],
            facts: sorted(&[a_facts, b_facts].concat()),
            cleanup_error: true,
            decisions: vec![json!(merge)],
            approvals: vec![json!(merge)],
            answered: vec![json!(merge)],
        }
    );
}

/// `worked_in_two_sprints` with A's released folders deleted only once B works, the deletion
/// failing, and then the owner approving B's merge, so B has an approval of the key. Returns the
/// runs and the Merge decision's id.
fn approved_after_a_failed_deletion(env: &Env) -> (TwoRuns, String) {
    let gate = env.dir.path().join("delete");
    let waited = gate.clone();
    let delete: ovenspring_daemon::DeleteFolder = Arc::new(move |_: &Path| {
        let mut waits = 0;
        while !waited.exists() && waits < 600 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            waits += 1;
        }
        Err(std::io::Error::other("refused"))
    });
    let mut runs = worked_in_two_sprints(env, Some(delete));
    std::fs::write(&gate, "").unwrap();
    run_until(
        &mut runs.f.d,
        30,
        |_| {},
        |_| !cleanup_errors(env).is_empty(),
    );
    let merge = pending_merge(&runs.f.d, KEY).unwrap().id;
    runs.f.channel.push_event(ChannelEvent::Action {
        decision: merge.clone(),
        button: Button::Approve,
        user: OWNER.into(),
    });
    run_until(
        &mut runs.f.d,
        30,
        |_| {},
        |d| pending_merge(d, KEY).is_none(),
    );
    (runs, merge)
}

/// What a download holds of `KEY`.
#[derive(Debug, PartialEq)]
struct Holdings {
    /// The `<item>.<attempt>` ids of its agent launches, sorted.
    launches: Vec<String>,
    /// The sprint of each `issue-begun`, in order.
    begun: Vec<Value>,
    /// Its fact lines, as [`facts_of`] gives them.
    facts: Vec<String>,
    cleanup_error: bool,
    /// The ids of its decisions, and the decisions its approvals answer.
    decisions: Vec<Value>,
    approvals: Vec<Value>,
    /// The decisions its `decision-answered` events name.
    answered: Vec<Value>,
}

/// `KEY`'s fact lines, each whole and without the `type` a download adds, sorted.
fn facts_of(lines: &[Value]) -> Vec<String> {
    let mut facts: Vec<String> = lines
        .iter()
        .filter(|e| e["event"] == "fact" && e["issue"] == KEY)
        .map(|e| {
            let mut e = e.clone();
            e.as_object_mut().unwrap().remove("type");
            e.to_string()
        })
        .collect();
    facts.sort();
    facts
}

/// What the download of `scope` holds of `KEY`.
fn exported(dash: &Dashboard, scope: &str) -> Holdings {
    let response = dash.get(&format!("/api/v1/export?scope={scope}"));
    assert_eq!(response.status, 200, "{}", response.body);
    let lines: Vec<Value> = response
        .body
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let of_type = |kind: &str, field: &str| -> Vec<Value> {
        lines
            .iter()
            .filter(|l| l["type"] == kind)
            .map(|l| l[field].clone())
            .collect()
    };
    let launches: Vec<String> = lines
        .iter()
        .filter(|l| l["type"] == "launch" && l.get("role").is_some())
        .map(|l| format!("{}.{}", l["item"].as_str().unwrap(), l["attempt"]))
        .collect();
    Holdings {
        launches: sorted(&launches),
        begun: lines
            .iter()
            .filter(|l| l["event"] == "issue-begun" && l["issue"] == KEY)
            .map(|l| l["sprint"].clone())
            .collect(),
        facts: facts_of(&lines),
        cleanup_error: lines.iter().any(|l| l["event"] == "cleanup-error"),
        decisions: of_type("decision", "id"),
        approvals: of_type("approval", "decision"),
        answered: lines
            .iter()
            .filter(|l| l["event"] == "decision-answered")
            .map(|l| l["id"].clone())
            .collect(),
    }
}

// AC: "When the owner submits a cancel from a page loaded for one run of a key after that run ended
//     or another run of the key began, the system shall refuse it with "<key> has already ended" and
//     leave the current run unchanged, also when the request was accepted before the other run began
//     and taken up after it".
// Behavior (case a, sent late): over `worked_in_two_sprints`, `POST /api/v1/issues/K/cancel` with
//     A's `begunAt` while B works -> 409 "K has already ended", and after a pass K's working record
//     keeps B's stage and is not canceled.
// @dependency: Daemon::tick, dashboard server, request_cancel, cancel_issue
#[test]
fn a_cancel_sent_for_a_run_that_is_no_longer_the_working_record_leaves_the_current_run() {
    let env = Env::new();
    let mut runs = worked_in_two_sprints(&env, None);
    let a_begun = env.history(SPRINT, KEY).unwrap().begun_at;
    let b = runs.f.d.issue(KEY).unwrap().unwrap();
    assert_ne!(b.begun_at, a_begun);
    let dash = Dashboard::start(&env);

    let refused = dash.post(
        &format!("/api/v1/issues/{KEY}/cancel"),
        &json!({"words": WORDS, "begunAt": a_begun}),
    );
    runs.f.d.tick().unwrap();

    assert_eq!(refused.status, 409, "{}", refused.body);
    assert!(
        refused.body.contains(&format!("{KEY} has already ended")),
        "{}",
        refused.body
    );
    let after = runs.f.d.issue(KEY).unwrap().unwrap();
    assert_eq!(after.canceled, None);
    assert_eq!(after.flow.stage, b.flow.stage);
    assert_eq!(after.begun_at, b.begun_at);
}

// AC: as above, "also when the request was accepted before the other run began and taken up after
//     it".
// Behavior (case b, taken up late): the dashboard accepts a cancel carrying A's `begunAt` while A
//     is the working record. The request file is set aside before any daemon pass, A is canceled
//     and released, and B begins K and waits for review. The request file is put back -> the pass
//     that takes it up leaves B waiting for review, `issues/K.json` is not canceled, no second
//     `canceled` event is logged, and the queued request is gone.
// @dependency: Daemon::tick, dashboard server, request_cancel, take_cancels, cancel_issue
#[test]
fn a_cancel_taken_up_after_another_run_of_the_key_began_leaves_that_run() {
    let env = Env::new();
    let mut f = first_run(&env, two_runs_script(), None);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    let a_begun = f.d.issue(KEY).unwrap().unwrap().begun_at;
    let dash = Dashboard::start(&env);
    let accepted = dash.post(
        &format!("/api/v1/issues/{KEY}/cancel"),
        &json!({"words": "Sent from A's page.", "begunAt": a_begun}),
    );
    assert_eq!(accepted.status, 202, "{}", accepted.body);
    let queued = f.d.store().isolated().join(format!("cancels/{KEY}.json"));
    let request = std::fs::read(&queued).unwrap();
    std::fs::remove_file(&queued).unwrap();
    canceled_and_begun_again(&mut f, &env);
    until_stage(&mut f.d, KEY, &Stage::WaitingReview);
    assert_ne!(f.d.issue(KEY).unwrap().unwrap().begun_at, a_begun);
    std::fs::write(&queued, request).unwrap();

    f.d.tick().unwrap();

    assert!(!queued.exists());
    let b = f.d.issue(KEY).unwrap().unwrap();
    assert_eq!(b.canceled, None);
    assert_eq!(b.flow.stage, Stage::WaitingReview);
    assert_eq!(
        events_where(&env, |e| e["event"] == "canceled" && e["issue"] == KEY).len(),
        1
    );
}
