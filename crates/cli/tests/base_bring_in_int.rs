//! The daemon pushes to a bare origin so tests can check the ancestry of the head offered for merge.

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
        |_| {},
        |d| stage(d, "ACME-123") == Stage::Ci && stage(d, "ACME-124") == Stage::Ci,
    );
    // ACME-123's checks stay pending, so ACME-124 reaches the owner while ACME-123 is unmerged.
    let first = pushed(&env, "ACME-123")[0].clone();
    gh.pending_heads.lock().unwrap().insert(first);
    release.store(true, Ordering::SeqCst);
    run_until(
        &mut d,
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
        |_| {},
        |d| stage(d, "ACME-124") == Stage::BlockedOnGitHub,
    );
    assert_eq!(
        merge_requests(&d, "ACME-124")[0].status,
        DecisionStatus::Answered
    );
    gh.pending_heads.lock().unwrap().clear();
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-123") == Stage::Merged);
    let merged_123 = git(&env.origin, &["rev-parse", "develop"]);
    assert_eq!(stage(&d, "ACME-124"), Stage::BlockedOnGitHub);

    gh.forced_merge_state.lock().unwrap().remove(&head_124);
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-124") == Stage::Merged);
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
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-123") == Stage::Merged);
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

/// The lead's recovery, which someone carries out by hand.
fn recover() -> Value {
    json!({"output": {"action": "recover", "note": "The test database is down.",
        "procedure": "echo start the test database", "summary": "The test database must run again."}})
}

fn incomplete() -> Value {
    json!({"status": "verification_incomplete", "summary": "s", "checksPerformed": {}, "fixesApplied": [],
        "missingPrerequisites": [{"type": "running_service", "description": "No test database",
            "affectedTests": ["e2e/orders"]}]})
}

fn recoveries(d: &ovenspring_daemon::Daemon) -> Vec<DecisionRecord> {
    d.decisions()
        .unwrap()
        .into_iter()
        .filter(|x| x.kind == DecisionKind::Recovery)
        .collect()
}

/// How many launches of ACME-123's `merge-base` started.
fn merge_base_launches(env: &Env) -> usize {
    env.records()
        .iter()
        .filter(|r| {
            r["prompt"]
                .as_str()
                .unwrap_or_default()
                .contains("-merge-base-ACME-123")
        })
        .count()
}

/// The commits the factory made for ACME-123 after `point`, oldest first.
fn commits_at(env: &Env, point: &str) -> Vec<String> {
    env.events()
        .iter()
        .filter(|e| e["event"] == "committed" && e["issue"] == "ACME-123" && e["after"] == point)
        .map(|e| e["sha"].as_str().unwrap().to_owned())
        .collect()
}

const RESOLUTION: &str = "both the export and the base\n";

/// A commit whose `src/ACME-123.ts` is `RESOLUTION`, for a scripted run to stage it from.
fn prepared_resolution(env: &Env) -> String {
    env.add_branch("resolution");
    push_as_person(env, "resolution", "src/ACME-123.ts", RESOLUTION)
}

/// Stages the prepared resolution, and does nothing about the merge itself.
fn stage_resolution_from(resolution: &str) -> Value {
    json!([["checkout", "-q", resolution, "--", "src/ACME-123.ts"]])
}

/// The worktree holds the merge of `incoming` into `head`, stopped at its conflict.
fn assert_conflict_handed_over(env: &Env, head: &str, incoming: &str) {
    let worktree = env.state().join("worktrees/ACME-123");
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&worktree, &["rev-parse", "MERGE_HEAD"]), incoming);
    assert_eq!(
        git(&worktree, &["diff", "--name-only", "--diff-filter=U"]),
        "src/ACME-123.ts"
    );
}

/// The worktree still holds the merge of `incoming` into `head`, with the resolution staged and
/// on disk.
fn assert_resolution_waits(env: &Env, head: &str, incoming: &str) {
    let worktree = env.state().join("worktrees/ACME-123");
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&worktree, &["rev-parse", "MERGE_HEAD"]), incoming);
    assert_eq!(
        git(&worktree, &["show", ":src/ACME-123.ts"]),
        RESOLUTION.trim()
    );
    assert_eq!(
        std::fs::read_to_string(worktree.join("src/ACME-123.ts")).unwrap(),
        RESOLUTION
    );
}

#[test]
fn a_conflict_resolution_left_unchecked_survives_recovery_and_is_committed_only_after_a_pass() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let resolution = prepared_resolution(&env);
    let mut script = straight("ACME-123");
    script.insert(
        "merge-base@ACME-123".into(),
        json!([
            {"wait": true, "git": stage_resolution_from(&resolution), "output": incomplete()},
            {"wait": true, "output": quality_pass()["output"]}
        ]),
    );
    script.insert("exception@ACME-123".into(), json!([recover()]));
    env.script_agents(&Value::Object(script));
    let mut gh = always_passing(&env, requiring_test());
    gh.approvals_required = 1;
    let gh = Arc::new(gh);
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
    run_until(
        &mut d,
        |_| {},
        |d| stage(d, "ACME-123") == Stage::WaitingReview,
    );
    let worktree = env.state().join("worktrees/ACME-123");
    let head = git(&worktree, &["rev-parse", "HEAD"]);
    let base = push_as_person(&env, "develop", "src/ACME-123.ts", "the base's own\n");
    run_until(&mut d, |_| {}, |_| merge_base_launches(&env) == 1);
    assert_conflict_handed_over(&env, &head, &base);
    // Both later launches have a branch head to bring in.
    let person = push_as_person(&env, "ovenspring/ACME-123", "docs/NOTE.md", "note\n");
    let release = env
        .fake_bin
        .parent()
        .unwrap()
        .join("release-ACME-123-merge-base");
    std::fs::write(&release, "").unwrap();

    run_until(&mut d, |_| {}, |d| !recoveries(d).is_empty());
    std::fs::remove_file(&release).unwrap();
    assert_resolution_waits(&env, &head, &base);
    channel.push_event(ChannelEvent::Action {
        decision: recoveries(&d)[0].id.clone(),
        button: Button::Resolved,
        user: "U0123456789".into(),
    });
    run_until(&mut d, |_| {}, |_| merge_base_launches(&env) == 2);
    assert_resolution_waits(&env, &head, &base);
    assert_eq!(commits_at(&env, "merge-base"), Vec::<String>::new());
    assert_eq!(pushed(&env, "ACME-123").len(), 1);

    std::fs::write(&release, "").unwrap();
    run_until(&mut d, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    let commits = commits_at(&env, "merge-base");
    assert_eq!(commits.len(), 1);
    assert_eq!(
        git(&worktree, &["show", "-s", "--format=%P", &commits[0]]),
        format!("{head} {base}")
    );
    assert_eq!(
        git(
            &worktree,
            &["show", &format!("{}:src/ACME-123.ts", commits[0])]
        ),
        RESOLUTION.trim()
    );
    let second = pushed(&env, "ACME-123")[1].clone();
    assert!(contains(&env, &second, &commits[0]));
    assert!(contains(&env, &second, &person));
    assert_eq!(recoveries(&d).len(), 1);
    let steps = filed_steps(&env, "ACME-123");
    assert_eq!(steps.iter().filter(|s| *s == "exception").count(), 1);

    gh.review(pr_of(&d, "ACME-123"), "acme-lead", ReviewState::Approved);
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-123") == Stage::Merged);
    let all = merges(&gh);
    assert_eq!(all.len(), 1);
    assert!(contains(&env, all[0].rsplit(' ').next().unwrap(), &base));
}

#[test]
fn a_pull_request_closed_during_an_open_merge_is_pushed_again_with_the_resolution_kept() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let resolution = prepared_resolution(&env);
    let retry = json!({"output": {"action": "retry", "note": "Go on."}});
    let mut script = straight("ACME-123");
    script.insert(
        "merge-base@ACME-123".into(),
        json!([
            {"git": stage_resolution_from(&resolution), "output": incomplete()},
            {"wait": true, "output": quality_pass()["output"]},
            quality_pass()
        ]),
    );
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
        |_| {},
        |d| stage(d, "ACME-123") == Stage::WaitingReview,
    );
    let head = pushed(&env, "ACME-123")[0].clone();
    let base = push_as_person(&env, "develop", "src/ACME-123.ts", "the base's own\n");
    run_until(&mut d, |_| {}, |_| merge_base_launches(&env) == 2);
    gh.close_as_owner(pr_of(&d, "ACME-123"));

    run_until(&mut d, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    let commits = commits_at(&env, "merge-base");
    assert_eq!(commits.len(), 1);
    let worktree = env.state().join("worktrees/ACME-123");
    assert_eq!(
        git(&worktree, &["show", "-s", "--format=%P", &commits[0]]),
        format!("{head} {base}")
    );
    assert_eq!(
        git(
            &worktree,
            &["show", &format!("{}:src/ACME-123.ts", commits[0])]
        ),
        RESOLUTION.trim()
    );
}

const PRD: &str = "docs/prd/product-wide-prd.md";

/// A small issue whose conflict resolution, from the commit `resolution`, is left unchecked; the
/// lead's `rescope` then has it update a PRD before a second implementation.
fn rescoped_during_a_merge(resolution: &str) -> Value {
    let mut script = straight("ACME-123");
    let small = support::scripts::requirements("ACME-123", "small");
    let mut updating = small.clone();
    updating["output"]["prdUpdates"] = json!([PRD]);
    let runs = [
        ("requirements", json!([small, updating])),
        (
            "implement",
            json!([
                implement_run("src/ACME-123.ts"),
                implement_run("src/archive.ts")
            ]),
        ),
        (
            "merge-base",
            json!([{"git": stage_resolution_from(resolution), "output": incomplete()}]),
        ),
        (
            "exception",
            json!([{"output": {"action": "rescope", "note": "The PRD must state it."}}]),
        ),
        (
            "prd",
            json!([support::scripts::document_run(PRD, "Archive")]),
        ),
        ("prd-review", json!([support::scripts::document_pass()])),
    ];
    for (step, run) in runs {
        script.insert(format!("{step}@ACME-123"), run);
    }
    Value::Object(script)
}

#[test]
fn documents_written_during_an_open_merge_wait_and_are_committed_with_it_after_quality() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    push_as_person(&env, "develop", PRD, "# Product-wide PRD\n");
    let resolution = prepared_resolution(&env);
    env.script_agents(&rescoped_during_a_merge(&resolution));
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let channel = Arc::new(RecordingChannel::default());
    let mut d = daemon(
        &env,
        services(gh, channel.clone(), Arc::new(RecordingTracker::default())),
    );
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-123") == Stage::Reviewing);
    let worktree = env.state().join("worktrees/ACME-123");
    let head = git(&worktree, &["rev-parse", "HEAD"]);
    let base = push_as_person(&env, "develop", "src/ACME-123.ts", "the base's own\n");
    let prd_request = |d: &ovenspring_daemon::Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Prd)
    };
    run_until(&mut d, |_| {}, |d| prd_request(d).is_some());

    assert_resolution_waits(&env, &head, &base);
    let updated = "# Product-wide PRD\n# Archive\n";
    assert_eq!(
        std::fs::read_to_string(worktree.join(PRD)).unwrap(),
        updated
    );
    assert_eq!(commits_at(&env, "prd-review"), Vec::<String>::new());
    let quality_runs = |env: &Env| {
        filed_steps(env, "ACME-123")
            .iter()
            .filter(|s| *s == "quality")
            .count()
    };
    assert_eq!(quality_runs(&env), 1);

    channel.push_event(ChannelEvent::Action {
        decision: prd_request(&d).unwrap().id,
        button: Button::Approve,
        user: "U0123456789".into(),
    });
    let reviews = |env: &Env| {
        filed_steps(env, "ACME-123")
            .iter()
            .filter(|s| matches!(s.as_str(), "code-review" | "security-review"))
            .count()
    };
    run_until(&mut d, |_| {}, |_| reviews(&env) == 4);
    assert_eq!(
        filed_steps(&env, "ACME-123")
            .iter()
            .filter(|s| *s == "scope-review")
            .count(),
        1
    );
    assert_eq!(quality_runs(&env), 2);
    let commits = commits_at(&env, "quality");
    assert_eq!(commits.len(), 2);
    let merge = &commits[1];
    assert_eq!(
        git(&worktree, &["show", "-s", "--format=%P", merge]),
        format!("{head} {base}")
    );
    for (path, content) in [
        ("src/ACME-123.ts", RESOLUTION),
        (PRD, updated),
        ("src/archive.ts", "export\n"),
    ] {
        assert_eq!(
            git(&worktree, &["show", &format!("{merge}:{path}")]),
            content.trim(),
            "{path}"
        );
    }
    let events = env.events();
    let committed = events
        .iter()
        .position(|e| e["event"] == "committed" && e["sha"] == merge.as_str())
        .unwrap();
    let reviewed_after = events[committed..]
        .iter()
        .filter(|e| e["event"] == "filed")
        .filter(|e| e["step"] == "code-review" || e["step"] == "security-review")
        .count();
    assert_eq!(reviewed_after, 2);
}

#[test]
fn a_correction_push_brings_in_only_the_branch_head_and_a_conflict_there_hands_over_only_the_branch()
 {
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
        json!([{"git": [["checkout", "-q", "--theirs", "--", "src/ACME-123.ts"], ["add", "src/ACME-123.ts"]],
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

    run_until(&mut d, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    let resolved = commits_at(&env, "merge-base");
    assert_eq!(resolved.len(), 1);
    assert_eq!(
        git(&env.origin, &["rev-parse", &format!("{}^2", resolved[0])]),
        person
    );
    let head = &pushed(&env, "ACME-123")[1];
    assert!(contains(&env, head, &person));
    assert!(!contains(&env, head, &base));
}

#[test]
fn a_merge_git_refuses_to_start_before_a_push_goes_to_the_lead_and_not_to_the_executor() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&json!({"exception@ACME-123": [{"hang": true}]}));
    seed_pushing(&env, None);
    push_as_person(&env, "develop", "BASE.md", "the base moved\n");
    let untracked = env.state().join("worktrees/ACME-123/BASE.md");
    std::fs::write(&untracked, "local\n").unwrap();
    let gh = Arc::new(always_passing(&env, requiring_test()));
    let mut d = in_daemon(&env, &gh);

    run_until(
        &mut d,
        |_| {},
        |_| !filed_steps(&env, "ACME-123").is_empty(),
    );
    assert_eq!(filed_steps(&env, "ACME-123"), ["exception"]);
    let requests = filed_items(&env, "ACME-123", "exception");
    assert!(requests[0].contains("BASE.md"), "{}", requests[0]);
    assert_eq!(std::fs::read_to_string(&untracked).unwrap(), "local\n");
    assert_eq!(pushed(&env, "ACME-123"), Vec::<String>::new());
}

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

    run_until(&mut d, |_| {}, |_| !pushed(&env, "ACME-123").is_empty());
    assert_eq!(opened(&gh), 0);
    assert_eq!(pr_of(&d, "ACME-123"), open);
    assert!(!contains(&env, &pushed(&env, "ACME-123")[0], &base));
}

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
        |_| {},
        |d| stage(d, "ACME-123") == Stage::WaitingReview,
    );
    let first = pr_of(&d, "ACME-123");
    gh.close_as_owner(first);
    run_until(&mut d, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    let replacement = pr_of(&d, "ACME-123");
    assert_ne!(replacement, first);
    let opened_before = opened(&gh);

    gh.close_as_owner(replacement);
    gh.reopen(first);
    let base = push_as_person(&env, "develop", "docs/BASE.md", "the base moved\n");
    run_until(&mut d, |_| {}, |_| pushed(&env, "ACME-123").len() == 3);
    assert_eq!(opened(&gh), opened_before);
    assert_eq!(pr_of(&d, "ACME-123"), first);
    assert!(!contains(&env, &pushed(&env, "ACME-123")[2], &base));
}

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
    run_until(&mut d, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    assert!(contains(&env, &pushed(&env, "ACME-123")[1], &base));
}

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
        |_| {},
        |d| stage(d, "ACME-123") == Stage::HeldForOwner,
    );
    let develop = push_as_person(&env, "develop", "docs/DEVELOP.md", "develop moved\n");
    gh.retarget(pr_of(&d, "ACME-123"), "release");
    let release = push_as_person(&env, "release", "docs/RELEASE.md", "release moved\n");

    run_until(&mut d, |_| {}, |_| pushed(&env, "ACME-123").len() == 2);
    let head = &pushed(&env, "ACME-123")[1];
    assert!(contains(&env, head, &release));
    assert!(!contains(&env, head, &develop));
}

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
        |_| {},
        |d| d.sprint().unwrap().unwrap().agreements_pr.is_some(),
    );
    assert_eq!(opened(&gh), 1);
    let branch = ovenspring_daemon::worktree::branch_for(&key);
    let head = git(&env.origin, &["rev-parse", &format!("refs/heads/{branch}")]);
    assert!(contains(&env, &head, &base));
}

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
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-123") == Stage::Ci);
    gh.retarget(pr_of(&d, "ACME-123"), "release");
    release_checks.store(true, Ordering::SeqCst);

    run_until(
        &mut d,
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

    run_until(&mut d, |_| {}, |_| !merges(&gh).is_empty());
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
/// the review on the record and the owner's closing of it, whose review an opening writes.
fn applying_agreements(store: &ovenspring_store::Store, with_review: bool) {
    let review: Option<ovenspring_core::output::SprintReviewOutput> = with_review.then(|| {
        serde_json::from_value(json!({
            "key_results": [{"text": "Saved addresses fill in at checkout", "met": true, "evidence": "ACME-123 merged"}],
            "agreements": [{"file": "common.md", "content": AGREEMENT_TEXT}],
            "message": "Review: the key result is met."
        }))
        .unwrap()
    });
    if let Some(closed) = &review {
        use ovenspring_daemon::owner::{Answer, AnswerKind, By, DecisionRecord, DecisionStatus};
        let id = format!("sprint-{AGREEMENTS_SPRINT}-review-1");
        let decision = DecisionRecord {
            id: id.clone(),
            kind: ovenspring_integrations::channel::DecisionKind::Review,
            issue: None,
            sprint: Some(AGREEMENTS_SPRINT.into()),
            sha: None,
            categories: Vec::new(),
            title: "Sprint review".into(),
            text: closed.message.clone(),
            status: DecisionStatus::Answered,
            message: None,
            answer: Some(Answer {
                kind: AnswerKind::Approve,
                text: None,
                by: By::Mcp,
                at: "2026-11-27T09:00:00Z".into(),
                message: None,
            }),
            procedure: None,
            asked_by: None,
            proposal: None,
            review: Some(closed.clone()),
        };
        store
            .write_isolated(&format!("decisions/{id}.json"), &decision)
            .unwrap();
    }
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
        proposed_toward: None,
    };
    store.write_record("sprint.json", &sprint).unwrap();
}
