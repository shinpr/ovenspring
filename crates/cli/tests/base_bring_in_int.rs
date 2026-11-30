//! @lane: integration
//! Area: when the base is brought into an issue or agreements branch, and which base (GH-83, AC-082).
//!
//! Governing sources: `docs/prd/merge-gate-prd.md` AC-082 and AC-026;
//! `docs/design/base-bring-in-design.md` § Acceptance Criteria, § Test Boundaries > Integration
//! Verification Points.
//!
//! Shared proof contract for every test here:
//! - Production composition: `support::daemon(..)` with `support::services(..)`, driven by
//!   `run_until` / `tick` (gate, flow, `Daemon::push`, `Daemon::merge`, restart reconciliation in
//!   `Stage::Pushing`, the agreements gate in `poll_agreements_pr`).
//! - Real: git, the bare `env.origin` repository, worktrees, the store and issue records. Pushed
//!   heads and merge calls are asserted against the real origin (`git merge-base --is-ancestor`,
//!   `FakeGitHub::calls()` `merge <pr> <sha>`).
//! - Substitutes: `FakeGitHub` for GitHub, fake agent scripts for agents. `FakeGitHub` gains (design
//!   § Integration Verification Points): an up-to-date mode, off by default, in which `standing`
//!   reports `MergeState::Behind` for a head that does not contain its pull request's target head
//!   and `merge` refuses such a head; a way to change a pull request's target branch; and
//!   `open_pull_for_branch`, which answers only an open pull request. A test may still force
//!   `standing` to `Blocked` or `Behind` for one head.
//!
//! Kept elsewhere as existing proof (unchanged expectations):
//! - `outside_change_int.rs` `a_conflict_with_the_base_at_the_push_goes_to_the_executor_then_merges`:
//!   the opening push brings in the configured base, and a conflict there files `merge-base`.
//! - `outside_change_int.rs` `a_persons_commit_pushed_while_the_issue_waits_is_judged_by_the_gate_and_merged`
//!   and `a_commit_pushed_during_an_agent_step_is_in_the_next_steps_worktree`: a person's commit is
//!   carried (AC-063).
//!
//! Proved below the integration lane (owned by the plan's unit and contract tasks, not here):
//! `github_contract.rs` (`"BEHIND"` -> `MergeState::Behind`; branch lookup sends `state=open`),
//! `gate.rs` decision rows (including `Behind` with checks pending -> `Return::Push`), `flow.rs`
//! `base_due` transitions and the saved default.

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

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ovenspring_core::flow::{IssueState, Stage};
use ovenspring_core::sprint::{SprintStage, SprintState};
use ovenspring_daemon::issues::IssueRecord;
use ovenspring_daemon::owner::{DecisionRecord, DecisionStatus};
use ovenspring_integrations::channel::{Button, ChannelEvent, DecisionKind};
use ovenspring_integrations::github::{CheckState, MergeState, Permission, ReviewState};
use serde_json::{Value, json};
use support::fake_github::FakeGitHub;
use support::recording::{RecordingChannel, RecordingTracker};
use support::scripts::{
    always_passing, filed_items, filed_steps, implement_run, quality_pass, requiring_test, stage,
    straight,
};
use support::{Env, daemon, git, push_as_person, run_until, services};

const CONFIG: &str = r#"
[repo]
base_branch = "develop"
[review]
"#;

fn in_daemon(env: &Env, gh: &Arc<FakeGitHub>) -> ovenspring_daemon::Daemon {
    daemon(
        env,
        services(
            gh.clone(),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    )
}

fn merges(gh: &FakeGitHub) -> Vec<String> {
    gh.calls()
        .into_iter()
        .filter(|c| c.starts_with("merge "))
        .collect()
}

fn opened(gh: &FakeGitHub) -> usize {
    gh.calls()
        .iter()
        .filter(|c| c.starts_with("open_pull "))
        .count()
}

fn pr_of(d: &ovenspring_daemon::Daemon, key: &str) -> u64 {
    d.issue(key)
        .unwrap()
        .or_else(|| support::scripts::history_entry(d, key))
        .unwrap()
        .flow
        .pr
        .unwrap()
}

/// The owner's merge-approval decisions for `key`.
fn merge_requests(d: &ovenspring_daemon::Daemon, key: &str) -> Vec<DecisionRecord> {
    d.decisions()
        .unwrap()
        .into_iter()
        .filter(|x| x.kind == DecisionKind::Merge && x.issue.as_deref() == Some(key))
        .collect()
}

/// A GitHub whose checks all report pending until the returned flag is set, then pass.
fn checks_held_until_released(env: &Env) -> (Arc<FakeGitHub>, Arc<AtomicBool>) {
    let release = Arc::new(AtomicBool::new(false));
    let open = release.clone();
    let gh = FakeGitHub::new(
        env.origin.clone(),
        requiring_test(),
        Box::new(move |_| {
            let state = if open.load(Ordering::SeqCst) {
                CheckState::Success
            } else {
                CheckState::Pending
            };
            vec![("test".to_owned(), state)]
        }),
    );
    (Arc::new(gh), release)
}

/// The heads pushed for `key`, oldest first.
fn pushed(env: &Env, key: &str) -> Vec<String> {
    env.events()
        .iter()
        .filter(|e| e["event"] == "pushed" && e["issue"] == key)
        .map(|e| e["sha"].as_str().unwrap().to_owned())
        .collect()
}

fn contains(env: &Env, head: &str, commit: &str) -> bool {
    std::process::Command::new("git")
        .arg("--git-dir")
        .arg(&env.origin)
        .args(["merge-base", "--is-ancestor", commit, head])
        .status()
        .unwrap()
        .success()
}

/// A person commits `path` on `branch` from `repo`, a clone of origin, and pushes it.
fn push_from(repo: &Path, branch: &str, path: &str, content: &str) -> String {
    git(repo, &["fetch", "-q", "origin", branch]);
    git(repo, &["checkout", "-q", "-B", "person", "FETCH_HEAD"]);
    std::fs::write(repo.join(path), content).unwrap();
    git(repo, &["add", path]);
    git(
        repo,
        &[
            "-c",
            "user.name=dev",
            "-c",
            "user.email=dev@example.com",
            "commit",
            "-q",
            "-m",
            "A person's change",
        ],
    );
    git(
        repo,
        &["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")],
    );
    git(repo, &["rev-parse", "HEAD"])
}

/// ACME-123's branch on origin with one commit over `develop`, and a record a push stopped in:
/// `pushing` with `pr` as given.
fn seed_pushing(env: &Env, pr: Option<u64>) {
    let store = ovenspring_store::Store::open(env.state()).unwrap();
    let worktree =
        ovenspring_daemon::worktree::ensure(&env.repo, &store, "ACME-123", "develop").unwrap();
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    std::fs::write(worktree.join("src/ACME-123.ts"), "export\n").unwrap();
    git(&worktree, &["add", "-A"]);
    git(
        &worktree,
        &[
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@example.com",
            "commit",
            "-q",
            "-m",
            "Export",
        ],
    );
    git(
        &worktree,
        &[
            "push",
            "-q",
            "origin",
            "HEAD:refs/heads/ovenspring/ACME-123",
        ],
    );
    let mut record = IssueRecord::new("ACME-123", "Export", vec![], support::SPRINT);
    record.flow = IssueState {
        stage: Stage::Pushing,
        pr,
        ..IssueState::new("ACME-123")
    };
    store.write_record("issues/ACME-123.json", &record).unwrap();
}

// 1. Riskiest premise; run first (design § Early Verification Point).
// AC: AC-082 "When another pull request merges and GitHub still reports a waiting pull request
//     mergeable and allowed, the system shall merge that pull request's existing head without
//     pushing it again, so CI and review are not asked again and an owner approval given on that
//     head is used."
// Behavior: up-to-date mode off; ACME-123 and ACME-124 reach the gate on one `develop` head
//     (checks held pending until both are in `Ci`, as the superseded test does); ACME-123's checks
//     stay pending while ACME-124, which changes a held category, reaches the owner -> the owner
//     approves ACME-124's head while GitHub blocks it for another reason -> ACME-123 merges,
//     moving `develop` -> GitHub stops blocking -> ACME-124 merges with the head it pushed, on the
//     approval given before `develop` moved.
// Assert: exactly one `pushed` event for ACME-124; exactly one owner merge-approval decision for
//     ACME-124; its merge call is `merge <pr> <the sha of its only push>`; that sha does not
//     contain ACME-123's merge commit; `merge-base` was never filed for ACME-124.
// @dependency: daemon, gate, flow, store, owner channel (RecordingChannel), fake agent, FakeGitHub (mode off)
#[test]
fn a_waiting_pull_request_github_still_allows_merges_its_existing_head_after_another_merges() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = straight("ACME-123");
    script.extend(straight("ACME-124"));
    script.insert(
        "implement@ACME-124".into(),
        json!([implement_run("AGENTS.md")]),
    );
    env.script_agents(&Value::Object(script));
    // Checks stay pending until both issues have pushed, so both reach the gate on one base.
    let (gh, release) = checks_held_until_released(&env);
    let channel = Arc::new(RecordingChannel::default());
    let mut d = daemon(
        &env,
        services(
            gh.clone(),
            channel.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    d.begin_issue(&support::new_issue("ACME-124", "Import", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::Ci && stage(d, "ACME-124") == Stage::Ci,
    );
    // ACME-123's checks stay pending, so ACME-124 reaches the owner while ACME-123 is unmerged.
    let first = pushed(&env, "ACME-123")[0].clone();
    gh.pending_heads.lock().unwrap().insert(first);
    release.store(true, Ordering::SeqCst);
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-124") == Stage::HeldForOwner,
    );
    let request = merge_requests(&d, "ACME-124").remove(0);
    assert_eq!(request.status, DecisionStatus::Pending);
    // The owner approves ACME-124's head; GitHub then blocks it for a reason of its own, so it
    // still waits when ACME-123 merges.
    let head_124 = pushed(&env, "ACME-124")[0].clone();
    gh.forced_merge_state
        .lock()
        .unwrap()
        .insert(head_124.clone(), MergeState::Blocked);
    channel.push_event(ChannelEvent::Action {
        decision: request.id,
        button: Button::Approve,
        user: "U0123456789".into(),
    });
    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-124") == Stage::BlockedOnGitHub,
    );
    assert_eq!(
        merge_requests(&d, "ACME-124")[0].status,
        DecisionStatus::Answered
    );
    gh.pending_heads.lock().unwrap().clear();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::Merged,
    );
    let merged_123 = git(&env.origin, &["rev-parse", "develop"]);
    assert_eq!(stage(&d, "ACME-124"), Stage::BlockedOnGitHub);

    gh.forced_merge_state.lock().unwrap().remove(&head_124);
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-124") == Stage::Merged,
    );
    let pushes = pushed(&env, "ACME-124");
    assert_eq!(pushes.len(), 1, "ACME-124 was pushed once");
    assert_eq!(
        merge_requests(&d, "ACME-124").len(),
        1,
        "the owner was asked once"
    );
    assert_eq!(
        merges(&gh)[1],
        format!("merge {} {}", pr_of(&d, "ACME-124"), pushes[0])
    );
    assert!(
        !contains(&env, &pushes[0], &merged_123),
        "the merged head is the one pushed before ACME-123 merged"
    );
    assert!(!filed_steps(&env, "ACME-124").contains(&"merge-base".to_owned()));
}

// 2.
// AC: AC-082 "If GitHub refuses the merge call, then the system shall not merge, and the gate
//     shall decide again from GitHub's next report"; "When the merge gate finds that GitHub
//     reports the pull request ... out of date (`mergeStateStatus = BEHIND`), the system shall
//     return the issue to push, and that push shall bring in the branch the pull request targets";
//     AC-026 (only the exact checked commit merges).
// Behavior: up-to-date mode on; ACME-123 passes the gate -> a commit lands on `develop` after the
//     gate's look and before the merge call -> the merge call is refused (`merge-refused` event) ->
//     GitHub's next reports are forced `Blocked`: the issue waits and nothing is pushed -> the
//     next poll reads `Behind` -> the push brings in `origin/develop` -> CI -> merge.
// Assert: two merge calls, the first refused and the second of a head that contains the hotfix
//     commit; a `merge-refused` event precedes the second `pushed` event; `develop` holds
//     ACME-123's merge.
// @dependency: daemon, gate, flow, fake agent, FakeGitHub (mode on, a hook that pushes to the base
//     before the merge call)
#[test]
fn a_merge_github_refuses_for_an_out_of_date_head_returns_the_issue_to_bring_in_the_base() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&Value::Object(straight("ACME-123")));
    let gh = always_passing(&env, requiring_test());
    gh.up_to_date.store(true, Ordering::SeqCst);
    let repo = env.repo.clone();
    let hotfix = Arc::new(std::sync::Mutex::new(String::new()));
    let landed = hotfix.clone();
    *gh.before_merge.lock().unwrap() = Some(Box::new(move || {
        *landed.lock().unwrap() = push_from(&repo, "develop", "HOTFIX.md", "hotfix\n");
    }));
    let gh = Arc::new(gh);
    let mut d = in_daemon(&env, &gh);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |_| env.events().iter().any(|e| e["event"] == "merge-refused"),
    );
    // GitHub's next report names no cause it can be brought up to date for: the refusal alone
    // brings nothing in.
    let first = pushed(&env, "ACME-123")[0].clone();
    gh.forced_merge_state
        .lock()
        .unwrap()
        .insert(first.clone(), MergeState::Blocked);
    for _ in 0..5 {
        d.tick().unwrap();
    }
    assert_eq!(stage(&d, "ACME-123"), Stage::BlockedOnGitHub);
    assert_eq!(pushed(&env, "ACME-123").len(), 1);

    gh.forced_merge_state.lock().unwrap().remove(&first);
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::Merged,
    );
    let hotfix = hotfix.lock().unwrap().clone();
    let all = merges(&gh);
    assert_eq!(all.len(), 2, "{all:?}");
    let pushes = pushed(&env, "ACME-123");
    assert_eq!(all[0].rsplit(' ').next().unwrap(), pushes[0]);
    let second = all[1].rsplit(' ').next().unwrap();
    assert_eq!(second, pushes[1]);
    assert!(contains(&env, second, &hotfix));
    let events = env.events();
    let refused = events
        .iter()
        .position(|e| e["event"] == "merge-refused")
        .expect("GitHub refused the first merge");
    let second_push = events
        .iter()
        .enumerate()
        .filter(|(_, e)| e["event"] == "pushed" && e["issue"] == "ACME-123")
        .nth(1)
        .unwrap()
        .0;
    assert!(refused < second_push);
    let develop = git(&env.origin, &["rev-parse", "develop"]);
    assert!(
        contains(&env, &develop, second),
        "develop holds ACME-123's merge"
    );
}

// 3.
// AC: AC-082 "When the merge gate finds that GitHub reports the pull request conflicting with its
//     target (`mergeable = false`) ..., the system shall return the issue to push ...; if bringing
//     it in conflicts, then it shall file `merge-base` naming that branch and the issue branch."
// Behavior: ACME-123's pull request is open and waiting -> a person pushes to `develop` a commit
//     that edits the same lines as ACME-123 -> FakeGitHub reports `mergeable = false` -> the gate
//     returns the issue to push -> the push conflicts -> `merge-base` runs (fake agent merges both
//     refs it is asked for) -> push -> CI -> merge.
// Assert: `merge-base` filed exactly once; its request text names `origin/ovenspring/ACME-123`
//     and `origin/develop`; the merged head contains the person's `develop` commit.
// @dependency: daemon, gate, flow, issues (MergeBase request), fake agent, FakeGitHub (mergeable
//     computed by merge-tree, as today)
#[test]
fn a_conflict_github_reports_after_the_pull_request_opened_brings_the_base_in_through_merge_base() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = straight("ACME-123");
    script.insert(
        "merge-base@ACME-123".into(),
        json!([{"git": [["fetch", "-q", "origin"],
                        ["merge", "-q", "--no-edit", "-X", "ours", "origin/ovenspring/ACME-123"],
                        ["merge", "-q", "--no-edit", "-X", "ours", "origin/develop"]],
                "output": {"status": "pass", "summary": "s", "checksPerformed": {}, "fixesApplied": []}}]),
    );
    env.script_agents(&Value::Object(script));
    let mut gh = always_passing(&env, requiring_test());
    gh.approvals_required = 1;
    let gh = Arc::new(gh);
    let mut d = in_daemon(&env, &gh);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::WaitingReview,
    );
    let person = push_as_person(&env, "develop", "src/ACME-123.ts", "the base's own\n");

    run_until(&mut d, 60, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    gh.review(pr_of(&d, "ACME-123"), "acme-lead", ReviewState::Approved);
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::Merged,
    );
    let requests = filed_items(&env, "ACME-123", "merge-base");
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0].contains("`origin/ovenspring/ACME-123`")
            && requests[0].contains("`origin/develop`"),
        "{}",
        requests[0]
    );
    let all = merges(&gh);
    assert_eq!(all.len(), 1);
    assert!(contains(&env, all[0].rsplit(' ').next().unwrap(), &person));
}

// 4.
// AC: AC-082 "When the factory pushes an issue branch whose pull request is open and the gate has
//     not asked for the base (after a CI fix, a review or comment correction, a conflict
//     resolution, or a refused push), the system shall bring only the branch's head on `origin`
//     ...; if that conflicts, then it shall file `merge-base` naming only `origin/<branch>`."
//     Consolidation: this conflicting case also proves the non-conflicting rule (no base on a
//     correction push, a person's commit carried); the head-only fast path is also exercised by
//     tests 1 and 5.
// Behavior: ACME-123 waits for review -> a comment goes to the executor (`review-response` held
//     with `wait`, as `a_commit_pushed_during_an_agent_step_is_in_the_next_steps_worktree` does) ->
//     meanwhile a non-conflicting commit lands on `develop` and a person pushes to the issue branch
//     a commit that edits the same lines as the correction -> the push conflicts -> `merge-base`
//     is filed -> the fake agent resolves it -> push.
// Assert: the `merge-base` request names `origin/ovenspring/ACME-123` and does not name
//     `origin/develop`; the next pushed head contains the person's commit and does not contain the
//     `develop` commit.
// @dependency: daemon, launcher, flow, issues (MergeBase request), fake agent, FakeGitHub
#[test]
fn a_correction_push_brings_in_only_the_branch_head_and_a_conflict_there_names_only_the_branch() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = straight("ACME-123");
    script.insert(
        "review-response@ACME-123".into(),
        json!([{"wait": true, "change": {"path": "src/ACME-123.ts", "content": "refunds\n"},
                "output": {"status": "completed", "taskName": "comments", "changeSummary": "Count refunds", "requiresTestReview": false,
                           "dispositions": [{"id": "$COMMENT_1", "disposition": "apply", "reason": "the total must count refunds (AC 1)"}]}}]),
    );
    script.insert(
        "quality@ACME-123".into(),
        json!([quality_pass(), quality_pass()]),
    );
    script.insert(
        "merge-base@ACME-123".into(),
        json!([{"git": [["fetch", "-q", "origin"],
                        ["merge", "-q", "--no-edit", "-X", "theirs", "origin/ovenspring/ACME-123"]],
                "output": {"status": "pass", "summary": "s", "checksPerformed": {}, "fixesApplied": []}}]),
    );
    env.script_agents(&Value::Object(script));
    let mut gh = always_passing(&env, requiring_test());
    gh.approvals_required = 1;
    gh.permissions.insert("acme-dev".into(), Permission::Write);
    let gh = Arc::new(gh);
    let mut d = in_daemon(&env, &gh);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::WaitingReview,
    );
    gh.comment(
        pr_of(&d, "ACME-123"),
        "acme-dev",
        "The total ignores refunds.",
    );
    let root = env.fake_bin.parent().unwrap().to_path_buf();
    run_until(
        &mut d,
        30,
        |_| {},
        |_| {
            env.records().iter().any(|r| {
                r["prompt"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("-review-response-ACME-123")
            })
        },
    );
    let base = push_as_person(&env, "develop", "docs/BASE.md", "the base moved\n");
    let person = push_as_person(
        &env,
        "ovenspring/ACME-123",
        "src/ACME-123.ts",
        "the person's\n",
    );
    std::fs::write(root.join("release-ACME-123-review-response"), "").unwrap();

    run_until(&mut d, 60, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    let requests = filed_items(&env, "ACME-123", "merge-base");
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0].contains("`origin/ovenspring/ACME-123`"),
        "{}",
        requests[0]
    );
    assert!(!requests[0].contains("origin/develop"), "{}", requests[0]);
    let head = &pushed(&env, "ACME-123")[1];
    assert!(contains(&env, head, &person));
    assert!(!contains(&env, head, &base));
}

// 5a.
// AC: AC-082 "When the factory pushes an issue branch after an earlier push opened its pull
//     request but stopped before the issue record saved the pull request's number ..., the system
//     shall find that open pull request and bring in only the branch's head on `origin`."
// Behavior: seeded state (as `resilience_int.rs` seeds records): the issue branch is on origin, an
//     open pull request for it exists (`FakeGitHub::add_pull`), the issue record is in
//     `Stage::Pushing` with `flow.pr = None`, and `develop` has a commit the branch lacks -> the
//     daemon starts and restart reconciliation pushes.
// Assert: no `open_pull` call; the record's `flow.pr` is the seeded pull request's number; the
//     pushed head does not contain the `develop` commit.
// @dependency: daemon (restart reconciliation in `Stage::Pushing`), store, FakeGitHub
#[test]
fn a_push_that_finds_its_pull_request_already_open_records_it_and_brings_in_no_base() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    seed_pushing(&env, None);
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let open = gh.add_pull("ovenspring/ACME-123", "develop");
    let base = push_as_person(&env, "develop", "docs/BASE.md", "the base moved\n");
    let mut d = in_daemon(&env, &gh);

    run_until(&mut d, 30, |_| {}, |_| !pushed(&env, "ACME-123").is_empty());
    assert_eq!(opened(&gh), 0);
    assert_eq!(pr_of(&d, "ACME-123"), open);
    assert!(!contains(&env, &pushed(&env, "ACME-123")[0], &base));
}

// 5a, from a record an earlier version saved.
// AC: same as 5a, "(including the replacement after `PullClosed`)".
// Behavior: an earlier version kept the closed pull request's number through the lead's retry: the
//     record is in `Stage::Pushing` with `flow.pr` naming a closed pull request, the replacement
//     that push opened is open for the branch, and `develop` has a commit the branch lacks -> the
//     daemon starts.
// Assert: no `exception` item; no `open_pull` call; `flow.pr` is the replacement's number; the
//     pushed head does not contain the `develop` commit.
#[test]
fn a_saved_push_naming_a_closed_pull_request_records_the_replacement_open_for_the_branch() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let closed = gh.add_pull("ovenspring/ACME-123", "develop");
    gh.close_as_owner(closed);
    seed_pushing(&env, Some(closed));
    let replacement = gh.add_pull("ovenspring/ACME-123", "develop");
    let base = push_as_person(&env, "develop", "docs/BASE.md", "the base moved\n");
    let mut d = in_daemon(&env, &gh);

    run_until(&mut d, 30, |_| {}, |_| !pushed(&env, "ACME-123").is_empty());
    assert_eq!(
        filed_items(&env, "ACME-123", "exception"),
        Vec::<String>::new()
    );
    assert_eq!(opened(&gh), 0);
    assert_eq!(pr_of(&d, "ACME-123"), replacement);
    assert!(!contains(&env, &pushed(&env, "ACME-123")[0], &base));
}

// 5b.
// AC: same as 5a, "(including the replacement after `PullClosed`)"; design I003.
// Behavior: ACME-123's pull request is closed -> the lead retries -> the push opens a replacement
//     -> the replacement is closed, the first one is reopened and `develop` gets a commit the
//     branch lacks -> the lead retries -> the push finds the reopened pull request while the
//     record names the closed replacement. A restart in `pushing` after the lead's retry is 5a's
//     seeded state: the retry drops the closed number in the same save (`flow.rs` unit test
//     `a_closed_pull_request_goes_to_the_lead_once_and_retry_opens_another`).
// Assert: no further `open_pull` call; `flow.pr` becomes the reopened pull request's number; the
//     pushed head does not contain the `develop` commit.
// @dependency: daemon (lead's retry of `PullClosed` -> `Daemon::push`), store, FakeGitHub
#[test]
fn a_push_whose_recorded_pull_request_is_closed_finds_the_open_one_for_the_branch() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = straight("ACME-123");
    let retry = json!({"output": {"action": "retry", "note": "Open it again."}});
    script.insert("exception@ACME-123".into(), json!([retry, retry]));
    env.script_agents(&Value::Object(script));
    let mut gh = always_passing(&env, requiring_test());
    gh.approvals_required = 1;
    let gh = Arc::new(gh);
    let mut d = in_daemon(&env, &gh);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::WaitingReview,
    );
    let first = pr_of(&d, "ACME-123");
    gh.close_as_owner(first);
    run_until(&mut d, 60, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    let replacement = pr_of(&d, "ACME-123");
    assert_ne!(replacement, first);
    let opened_before = opened(&gh);

    gh.close_as_owner(replacement);
    gh.reopen(first);
    let base = push_as_person(&env, "develop", "docs/BASE.md", "the base moved\n");
    run_until(&mut d, 60, |_| {}, |_| pushed(&env, "ACME-123").len() == 3);
    assert_eq!(opened(&gh), opened_before);
    assert_eq!(pr_of(&d, "ACME-123"), first);
    assert!(!contains(&env, &pushed(&env, "ACME-123")[2], &base));
}

// 6.
// AC: AC-082 "When GitHub reports the merge blocked (`mergeStateStatus = BLOCKED`), the system
//     shall not bring the base in, whether or not the head contains it; the issue waits as blocked
//     on GitHub"; design I001 (the wait ends when GitHub reports `BEHIND`).
// Behavior: up-to-date mode off; ACME-123 passes checks and reviews; `develop` has a commit its
//     head lacks; `standing` is forced to `Blocked` -> several ticks -> `standing` is forced to
//     `Behind` for the same head -> the issue returns to push.
// Assert: while `Blocked`: the issue waits blocked on GitHub, no `pushed` event and no merge call
//     follow. After `Behind`: the next pushed head contains the `develop` commit.
// @dependency: daemon, gate, flow, fake agent, FakeGitHub (forced standing)
#[test]
fn a_blocked_pull_request_waits_without_the_base_until_github_reports_it_out_of_date() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&Value::Object(straight("ACME-123")));
    let mut gh = always_passing(&env, requiring_test());
    gh.approvals_required = 1;
    let gh = Arc::new(gh);
    let mut d = in_daemon(&env, &gh);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::WaitingReview,
    );
    let head = pushed(&env, "ACME-123")[0].clone();
    let base = push_as_person(&env, "develop", "docs/BASE.md", "the base moved\n");
    gh.forced_merge_state
        .lock()
        .unwrap()
        .insert(head.clone(), MergeState::Blocked);
    gh.review(pr_of(&d, "ACME-123"), "acme-lead", ReviewState::Approved);
    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::BlockedOnGitHub,
    );
    for _ in 0..5 {
        d.tick().unwrap();
    }
    assert_eq!(stage(&d, "ACME-123"), Stage::BlockedOnGitHub);
    assert_eq!(pushed(&env, "ACME-123").len(), 1);
    assert_eq!(merges(&gh), Vec::<String>::new());

    gh.forced_merge_state
        .lock()
        .unwrap()
        .insert(head, MergeState::Behind);
    run_until(&mut d, 30, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    assert!(contains(&env, &pushed(&env, "ACME-123")[1], &base));
}

// 7.
// AC: AC-082 "When the pull request's target on GitHub is not the configured base and GitHub
//     reports a conflict or `BEHIND`, the system shall bring in the target GitHub names and not
//     the configured base."
// Behavior: up-to-date mode on; ACME-123's pull request is open; its target on FakeGitHub is
//     changed to `release`; `release` gets a commit and `develop` gets a different newer commit ->
//     the gate reads `Behind` against `release` -> push.
// Assert: the pushed head contains the `release` commit and does not contain the newer `develop`
//     commit.
// @dependency: daemon, gate, flow, fake agent, FakeGitHub (mode on, retargeting)
#[test]
fn a_pull_request_retargeted_on_github_brings_in_the_branch_github_names() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.add_branch("release");
    let mut script = straight("ACME-123");
    script.insert(
        "implement@ACME-123".into(),
        json!([implement_run("AGENTS.md")]),
    );
    env.script_agents(&Value::Object(script));
    let gh = always_passing(&env, requiring_test());
    gh.up_to_date.store(true, Ordering::SeqCst);
    let gh = Arc::new(gh);
    let mut d = in_daemon(&env, &gh);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut d,
        60,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::HeldForOwner,
    );
    let develop = push_as_person(&env, "develop", "docs/DEVELOP.md", "develop moved\n");
    gh.retarget(pr_of(&d, "ACME-123"), "release");
    let release = push_as_person(&env, "release", "docs/RELEASE.md", "release moved\n");

    run_until(&mut d, 30, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    let head = &pushed(&env, "ACME-123")[1];
    assert!(contains(&env, head, &release));
    assert!(!contains(&env, head, &develop));
}

// AC: AC-082 "When the factory opens the working agreements' pull request, the system shall bring
//     the configured base into its branch before pushing".
// Behavior: the agreements worktree was made from `develop` before `develop` got a commit; the
//     sprint applies the review's agreement with no pull request, and the branch is not on origin
//     -> the daemon opens the agreements pull request.
// Assert: one `open_pull` call; the agreements branch on origin contains the `develop` commit its
//     worktree lacked.
// @dependency: daemon (sprint flow, `open_agreements_pr`, `push_agreements`), store, FakeGitHub
#[test]
fn an_agreements_opening_brings_in_the_configured_base() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let store = ovenspring_store::Store::open(env.state()).unwrap();
    let key = format!("agreements-{AGREEMENTS_SPRINT}");
    ovenspring_daemon::worktree::ensure(&env.repo, &store, &key, "develop").unwrap();
    applying_agreements(&store, true);
    let base = push_as_person(&env, "develop", "docs/BASE.md", "the base moved\n");
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let mut d = in_daemon(&env, &gh);

    run_until(
        &mut d,
        30,
        |_| {},
        |d| d.sprint().unwrap().unwrap().agreements_pr.is_some(),
    );
    assert_eq!(opened(&gh), 1);
    let branch = ovenspring_daemon::worktree::branch_for(&key);
    let head = git(&env.origin, &["rev-parse", &format!("refs/heads/{branch}")]);
    assert!(contains(&env, &head, &base));
}

// AC: AC-082 retargeting with AC-014 and AC-028: what the owner approves before the factory merges
//     is judged on what merging into the target GitHub names changes.
// Behavior: `develop` has an agent-instructions commit that `release` lacks; ACME-123 starts from
//     `develop` with an ordinary change and its pull request targets `develop`; while its checks
//     are pending, its target on FakeGitHub is changed to `release` -> checks pass -> the gate.
// Assert: the issue is held for the owner with an approval request naming the factory's
//     configuration, and no merge call is made.
// @dependency: daemon, gate, owner approval, FakeGitHub (retargeting)
#[test]
fn a_pull_request_retargeted_on_github_is_held_for_what_merging_into_that_target_changes() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.add_branch("release");
    push_as_person(
        &env,
        "develop",
        "AGENTS.md",
        "# Agents\n- Run the e2e lane.\n",
    );
    env.script_agents(&Value::Object(straight("ACME-123")));
    let (gh, release_checks) = checks_held_until_released(&env);
    let mut d = in_daemon(&env, &gh);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(&mut d, 60, |_| {}, |d| stage(d, "ACME-123") == Stage::Ci);
    gh.retarget(pr_of(&d, "ACME-123"), "release");
    release_checks.store(true, Ordering::SeqCst);

    run_until(
        &mut d,
        30,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::HeldForOwner,
    );
    assert_eq!(merges(&gh), Vec::<String>::new());
    let requests = merge_requests(&d, "ACME-123");
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0]
            .categories
            .contains(&ovenspring_core::output::Approval::FactoryConfiguration),
        "{:?}",
        requests[0].categories
    );
}

// 8.
// AC: AC-082 "... when a retry finds the agreements branch's pull request already open, it shall
//     bring in only the branch's head on `origin`"; design I003 (agreements).
// Behavior: seeded state: an earlier opening committed the review's agreement on the agreements
//     branch, pushed it and opened its pull request, then stopped before the sprint record saved
//     it: `ApplyingAgreements` with the review and `agreements_pr: None`; a person then pushes a
//     commit to the agreements branch, which its worktree lacks, and `develop` gets a commit the
//     branch lacks -> the daemon retries the opening.
// Assert: no `open_pull` call; the sprint's `agreements_pr` is the open pull request's number; the
//     agreements worktree's head is the head on origin (the retry brought the person's commit in
//     and pushed), which contains the person's commit and does not contain the `develop` commit.
// @dependency: daemon (sprint flow, `open_agreements_pr`), store, FakeGitHub
#[test]
fn an_agreements_retry_that_finds_its_pull_request_open_brings_in_no_base() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let branch = seed_agreements(&env, true);
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let open = gh.add_pull(&branch, "develop");
    let person = push_as_person(&env, &branch, "docs/PERSON.md", "a person's note\n");
    let base = push_as_person(&env, "develop", "docs/BASE.md", "the base moved\n");
    let mut d = in_daemon(&env, &gh);

    run_until(
        &mut d,
        30,
        |_| {},
        |d| d.sprint().unwrap().unwrap().agreements_pr.is_some(),
    );
    assert_eq!(opened(&gh), 0);
    assert_eq!(d.sprint().unwrap().unwrap().agreements_pr, Some(open));
    let head = git(&env.origin, &["rev-parse", &format!("refs/heads/{branch}")]);
    let store = ovenspring_store::Store::open(env.state()).unwrap();
    let worktree = store.worktree(&format!("agreements-{AGREEMENTS_SPRINT}"));
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), head);
    assert!(contains(&env, &head, &person));
    assert!(!contains(&env, &head, &base));
}

// 9.
// AC: AC-082 "... when the merge gate returns that [agreements] pull request to push, it shall
//     bring in the target GitHub names for it."
// Behavior: up-to-date mode on; seeded `ApplyingAgreements` with `agreements_pr` set to the open
//     agreements pull request; its target on FakeGitHub is changed to `release`; `release` gets a
//     commit and `develop` a different newer one -> the agreements gate reads `Behind` against
//     `release` -> the agreements branch is pushed with `release` brought in -> it merges.
// Assert: one merge call for the agreements pull request, of a head that contains the `release`
//     commit and not the `develop` commit.
// @dependency: daemon (sprint flow, `poll_agreements_pr`, `push_agreements`), gate, store, FakeGitHub (mode on, retargeting)
#[test]
fn an_agreements_pull_request_github_reports_out_of_date_brings_in_its_target_and_merges() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.add_branch("release");
    let branch = seed_agreements(&env, false);
    let gh = always_passing(&env, requiring_test());
    gh.up_to_date.store(true, Ordering::SeqCst);
    let gh = Arc::new(gh);
    let pr = gh.add_pull(&branch, "develop");
    gh.retarget(pr, "release");
    let release = push_as_person(&env, "release", "docs/RELEASE.md", "release moved\n");
    let develop = push_as_person(&env, "develop", "docs/DEVELOP.md", "develop moved\n");
    let store = ovenspring_store::Store::open(env.state()).unwrap();
    let mut sprint: SprintState = store.read_record("sprint.json").unwrap().unwrap();
    sprint.agreements_pr = Some(pr);
    store.write_record("sprint.json", &sprint).unwrap();
    let mut d = in_daemon(&env, &gh);

    run_until(&mut d, 30, |_| {}, |_| !merges(&gh).is_empty());
    let merged = merges(&gh);
    assert_eq!(merged.len(), 1);
    let (number, head) = merged[0]
        .strip_prefix("merge ")
        .unwrap()
        .split_once(' ')
        .unwrap();
    assert_eq!(number, pr.to_string());
    assert!(contains(&env, head, &release));
    assert!(!contains(&env, head, &develop));
}

const AGREEMENTS_SPRINT: &str = "20261127-0900";
const AGREEMENT_TEXT: &str = "# Working agreements\n- Run migrations in the e2e lane.\n";

/// The sprint's agreements branch as an earlier opening left it: its worktree from `develop`
/// with the review's agreement committed and pushed to origin, and the sprint applying the
/// agreements with no pull request recorded. `with_review` keeps the review on the record, which
/// a retried opening writes again. Returns the branch.
fn seed_agreements(env: &Env, with_review: bool) -> String {
    let key = format!("agreements-{AGREEMENTS_SPRINT}");
    let store = ovenspring_store::Store::open(env.state()).unwrap();
    let worktree = ovenspring_daemon::worktree::ensure(&env.repo, &store, &key, "develop").unwrap();
    let agreements = worktree.join(".ovenspring/agreements");
    std::fs::create_dir_all(&agreements).unwrap();
    std::fs::write(agreements.join("common.md"), AGREEMENT_TEXT).unwrap();
    git(&worktree, &["add", "-A"]);
    git(
        &worktree,
        &[
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@example.com",
            "commit",
            "-q",
            "-m",
            "Update working agreements",
        ],
    );
    let branch = ovenspring_daemon::worktree::branch_for(&key);
    git(
        &worktree,
        &["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")],
    );
    applying_agreements(&store, with_review);
    branch
}

/// The sprint applying the review's agreements with no pull request recorded. `with_review` keeps
/// the review on the record, which an opening writes.
fn applying_agreements(store: &ovenspring_store::Store, with_review: bool) {
    let review = with_review.then(|| {
        serde_json::from_value(json!({
            "key_results": [{"text": "Saved addresses fill in at checkout", "met": true, "evidence": "ACME-123 merged"}],
            "agreements": [{"file": "common.md", "content": AGREEMENT_TEXT}],
            "message": "Review: the key result is met."
        }))
        .unwrap()
    });
    let sprint = SprintState {
        id: AGREEMENTS_SPRINT.into(),
        stage: SprintStage::ApplyingAgreements,
        plan: None,
        review,
        agreements_pr: None,
        agreements_url: None,
        agreements_need_approval: false,
        agreements_pushed_at: None,
        started_at: None,
        ended_at: None,
        failed: None,
        failure: None,
        resume: None,
    };
    store.write_record("sprint.json", &sprint).unwrap();
}
