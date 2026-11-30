//! @lane: integration
//! Area: what an issue used on the owner's disk is released when its work ends (merged or
//! dropped), and the sprint's agreements checkout when the sprint ends.
//!
//! Governing design: `docs/design/issue-cleanup-design.md` (cited below as "Design"), sections
//! Acceptance Criteria, Test Boundaries › Integration Verification Points and Verification
//! Strategy.
//!
//! Proof contract for every test here:
//! - Entry: a real `ovenspring_daemon::Daemon` driven through `tick` / `run_until` (the
//!   `support::{Env, daemon, run_until}` harness), so `Daemon::apply` (sets `release_due` in the
//!   ending save) and `Daemon::release_owed` (runs `end_work` + `release_issue` after
//!   `reconcile`) are both traversed.
//!   Calling `release_issue` or `remove_checkout` directly does not prove the ending reaches them.
//! - Real: git (the repository, `worktrees/<key>`, `git worktree list`, `refs/heads/...`), the
//!   state directory, the dashboard HTTP server for `GET /api/v1/issues/<key>/prototype`.
//! - Substitutes: `FakeGitHub` (support/fake_github.rs; it keeps `refs/pull/<n>/head` in its
//!   remote and records `merge_commit_sha` on merge), `RecordingTracker`, `RecordingChannel`, fake
//!   agents. No other substitute for git or the filesystem.
//! - Oracles: literal paths and refs, and `git cat-file blob <commit>:<path>` read untrimmed for
//!   prototype bytes. Never the daemon's own prototype read.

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

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ovenspring_core::flow::Stage;
use ovenspring_daemon::Daemon;
use ovenspring_daemon::owner::DecisionStatus;
use ovenspring_integrations::channel::{Button, ChannelEvent, DecisionKind, MessageRef};
use ovenspring_integrations::github::{GitHub as _, ReviewState};
use serde_json::{Map, Value, json};
use support::dashboard::Dashboard;
use support::fake_github::FakeGitHub;
use support::http::Response;
use support::recording::{RecordingChannel, RecordingTracker, Sent};
use support::scripts::{
    always_passing, history_entry, implement_run, requiring_test, stage, straight,
};
use support::{
    Env, QUICK, SPRINT, daemon, daemon_deleting, git, push_as_person, run_until, services,
    wait_until,
};

const CONFIG: &str = "[repo]\nbase_branch = \"develop\"\n[review]\n";
const OWNER: &str = "U0123456789";

/// The factory with `script` for its agents, `extra` added to the configuration, and a GitHub
/// whose merge waits for one approval, so the test decides when each pull request merges.
struct Factory {
    d: Daemon,
    gh: Arc<FakeGitHub>,
    channel: Arc<RecordingChannel>,
    tracker: Arc<RecordingTracker>,
}

fn factory(env: &Env, extra: &str, script: Map<String, Value>) -> Factory {
    factory_deleting(env, extra, script, None)
}

fn factory_deleting(
    env: &Env,
    extra: &str,
    script: Map<String, Value>,
    delete: Option<ovenspring_daemon::DeleteFolder>,
) -> Factory {
    env.configure(&format!("{CONFIG}{extra}"));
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
        Some(delete) => daemon_deleting(env, built, QUICK, delete),
        None => daemon(env, built),
    };
    Factory {
        d,
        gh,
        channel,
        tracker,
    }
}

/// `key`'s pull request, from its working record or, once released, its history entry.
fn pr_of(d: &Daemon, key: &str) -> u64 {
    d.issue(key)
        .unwrap()
        .or_else(|| history_entry(d, key))
        .unwrap()
        .flow
        .pr
        .unwrap()
}

fn release_due(d: &Daemon, key: &str) -> bool {
    d.issue(key).unwrap().unwrap().release_due
}

fn checkout(env: &Env, key: &str) -> PathBuf {
    env.state().join("worktrees").join(key)
}

fn app_folder(env: &Env, key: &str) -> PathBuf {
    env.state().join("apps").join(key)
}

/// An app folder as a stopped app leaves it.
fn leave_app_folder(env: &Env, key: &str) {
    std::fs::create_dir_all(app_folder(env, key).join("data")).unwrap();
    std::fs::write(app_folder(env, key).join("port"), "4100\n").unwrap();
}

fn branch_tip(env: &Env, key: &str) -> String {
    git(
        &env.repo,
        &["rev-parse", &format!("refs/heads/ovenspring/{key}")],
    )
}

fn branch_tip_exists(env: &Env, key: &str) -> bool {
    let branches = git(&env.repo, &["for-each-ref", "refs/heads/ovenspring/"]);
    branches.contains(&format!("refs/heads/ovenspring/{key}"))
}

/// Whether `ancestor` is reachable from `descendant` in the repository at `dir`.
fn is_ancestor(dir: &Path, ancestor: &str, descendant: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["merge-base", "--is-ancestor", ancestor, descendant])
        .status()
        .unwrap()
        .success()
}

fn registered(env: &Env) -> String {
    git(&env.repo, &["worktree", "list", "--porcelain"])
}

fn removing(env: &Env) -> Vec<PathBuf> {
    std::fs::read_dir(env.state().join("removing"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect()
}

fn cleanup_errors(env: &Env) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| e["event"] == "cleanup-error")
        .collect()
}

/// The issue's checkout and app folder have left their paths and git's registrations, and its
/// record has left `issues/` for `history/<sprint>/`, ended and with nothing left to release.
fn assert_released(env: &Env, d: &Daemon, key: &str) {
    assert!(!checkout(env, key).exists(), "{key}'s checkout");
    assert!(!app_folder(env, key).exists(), "{key}'s app folder");
    let listed = registered(env);
    assert!(!listed.contains(&format!("worktrees/{key}")), "{listed}");
    assert!(d.issue(key).unwrap().is_none(), "{key}'s working record");
    assert!(
        !env.state().join(format!("issues/{key}.json")).exists(),
        "issues/{key}.json"
    );
    let kept = env.history(SPRINT, key).expect("its history entry");
    assert!(kept.flow.stage.has_ended(), "{:?}", kept.flow.stage);
    assert!(!kept.release_due);
}

/// Ticks until every folder moved aside is deleted.
fn deleted_off_the_loop(env: &Env, d: &mut Daemon) {
    run_until(d, 30, |_| {}, |_| removing(env).is_empty());
}

/// Ticks until `key` has `stage`, waiting on agents in between.
fn until_stage(d: &mut Daemon, key: &str, wanted: &Stage) {
    run_until(d, 60, |_| {}, |d| &stage(d, key) == wanted);
}

/// Approves `key`'s pull request and ticks until it merges; the last tick is the one that saw it.
fn approve_and_merge(f: &mut Factory, key: &str) {
    f.gh.review(pr_of(&f.d, key), "acme-lead", ReviewState::Approved);
    until_stage(&mut f.d, key, &Stage::Merged);
}

fn cancel(d: &Daemon, key: &str) {
    support::request_cancel(d.store(), key, "Not needed any more.");
}

/// Where the fake agents note their runs and wait for `release-<issue>-<step>`.
fn agent_dir(env: &Env) -> PathBuf {
    env.fake_bin.parent().unwrap().to_path_buf()
}

fn release_agent(env: &Env, key: &str, step: &str) {
    std::fs::write(agent_dir(env).join(format!("release-{key}-{step}")), "").unwrap();
}

fn agent_waits(env: &Env, key: &str, step: &str) -> bool {
    agent_dir(env)
        .join(format!("pids-{key}-{step}.json"))
        .exists()
}

/// Makes everything under the state directory writable again when the test ends, so a folder the
/// test made undeletable does not outlive it.
struct Writable(PathBuf);

impl Drop for Writable {
    fn drop(&mut self) {
        let _ = std::process::Command::new("chmod")
            .args(["-R", "u+w"])
            .arg(&self.0)
            .status();
    }
}

/// A directory inside `key`'s checkout whose file cannot be deleted.
fn undeletable_inside(env: &Env, key: &str) -> Writable {
    let locked = checkout(env, key).join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("build.bin"), "output\n").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    Writable(env.state())
}

/// Where ACME-123's prototype page is, in the repository.
const PAGE: &str = "docs/ui-spec/assets/export/prototype.html";

/// An implement run whose change also appends `page` to `PAGE`, so the factory commits both.
fn implement_with_page(page: &str) -> Value {
    let mut run = implement_run("src/ACME-123.ts");
    run["files"] = json!([{"path": PAGE, "content": page}]);
    run
}

/// ACME-123's `prototype` output names `PAGE`, as the prototype step leaves it.
fn name_the_prototype(env: &Env, d: &Daemon) {
    let out = env.state().join("ACME-123-prototype.json");
    std::fs::write(
        &out,
        json!({"path": PAGE, "referenceStrength": "reference", "basis": "No design tokens."})
            .to_string(),
    )
    .unwrap();
    let mut record = d.issue("ACME-123").unwrap().unwrap();
    record
        .outputs
        .insert("prototype".into(), out.display().to_string());
    d.store()
        .write_record("issues/ACME-123.json", &record)
        .unwrap();
}

/// `object` (`<commit>:<path>`) as the repository at `dir` holds it, read untrimmed.
fn blob(dir: &Path, object: &str) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["cat-file", "blob", object])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{object}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn origin(f: &Factory) -> PathBuf {
    PathBuf::from(&f.gh.remote)
}

/// ACME-123's prototype page, which its run in `SPRINT` serves the same when asked for by sprint.
fn prototype_page(dash: &Dashboard) -> Response {
    let latest = dash.get("/api/v1/issues/ACME-123/prototype");
    let of_the_sprint = dash.get(&format!(
        "/api/v1/issues/ACME-123/prototype?sprint={SPRINT}"
    ));
    assert_eq!(
        (of_the_sprint.status, &of_the_sprint.body),
        (latest.status, &latest.body),
        "?sprint={SPRINT}"
    );
    latest
}

/// The page answers exactly `body`, under the same headers as while the checkout exists.
fn assert_served_sandboxed(served: &Response, body: &str) {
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
    assert_eq!(served.body, body);
}

/// ACME-123 waits for the owner with an app folder and `PAGE` as its prototype in three versions:
/// the pushed head's, a later one committed on the local branch only, and an uncommitted one in
/// the checkout. Only the local branch tip holds the second.
fn waiting_with_a_committed_prototype(env: &Env) -> Factory {
    let mut script = straight("ACME-123");
    script.insert(
        "implement@ACME-123".into(),
        json!([implement_with_page("<!doctype html>\n<p>Export</p>\n")]),
    );
    let mut f = factory(env, "", script);
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    name_the_prototype(env, &f.d);
    leave_app_folder(env, "ACME-123");
    let worktree = checkout(env, "ACME-123");
    std::fs::write(
        worktree.join(PAGE),
        "<!doctype html>\n<p>Export, committed</p>\n",
    )
    .unwrap();
    git(&worktree, &["add", PAGE]);
    git(
        &worktree,
        &[
            "-c",
            "user.name=agent",
            "-c",
            "user.email=agent@example.com",
            "commit",
            "-q",
            "-m",
            "A commit not pushed",
        ],
    );
    std::fs::write(
        worktree.join(PAGE),
        "<!doctype html>\n<p>Export, uncommitted</p>\n",
    )
    .unwrap();
    f
}

/// The owner merges ACME-123 on GitHub; ticks until the factory sees it.
fn merge_as_owner(f: &mut Factory) {
    f.gh.merge_as_owner(pr_of(&f.d, "ACME-123"));
    until_stage(&mut f.d, "ACME-123", &Stage::Merged);
}

// ---------------------------------------------------------------------------------------------
// Dropped endings
// ---------------------------------------------------------------------------------------------

// AC: "When an issue is dropped (the owner's cancel, a requirements close or the lead's drop, from
//     any stage Held included), the system shall leave no `worktrees/<key>` and no `apps/<key>`.
//     `refs/heads/ovenspring/<key>` shall remain at its last commit." — Design › AC › Issue ending.
// Why each ending is a case: the owner's words "Handling each way on its own will miss one sooner
//     or later" — every ending must reach the release through `apply`'s save; the requirements
//     close never stopped the app before this change (Design › Current Challenges).
// Behavior: ACME-123 has a checkout and `apps/ACME-123` -> the issue is dropped -> after the
//     ending's tick the checkout and app folder are gone, and the branch is at the commit it was
//     at before the drop.
// @dependency: daemon, real git, FakeGitHub, RecordingTracker, RecordingChannel

/// After the drop: released into the sprint's history as Dropped, the branch where it was, and the
/// moved files deleted off the loop.
fn assert_dropped_and_released(env: &Env, d: &mut Daemon, tip: &str) {
    assert_released(env, d, "ACME-123");
    assert_eq!(
        env.history(SPRINT, "ACME-123").unwrap().flow.stage,
        Stage::Dropped
    );
    assert_eq!(branch_tip(env, "ACME-123"), tip);
    deleted_off_the_loop(env, d);
    assert_eq!(cleanup_errors(env), Vec::<Value>::new());
}

// Case (a): the owner cancels from the dashboard while the issue is Held.
#[test]
fn a_held_issue_the_owner_cancels_leaves_no_checkout_or_app_folder_and_keeps_its_branch() {
    let env = Env::new();
    let mut script = straight("ACME-123");
    // A change to the agent instructions always waits for the owner.
    let mut run = implement_run("AGENTS.md");
    run["files"] = json!([{"path": PAGE, "content": "<!doctype html>\n<p>Export</p>\n"}]);
    script.insert("implement@ACME-123".into(), json!([run]));
    let mut f = factory(&env, "", script);
    let dash = Dashboard::start(&env);
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    f.gh.review(pr_of(&f.d, "ACME-123"), "acme-lead", ReviewState::Approved);
    run_until(
        &mut f.d,
        60,
        |_| {},
        |d| {
            d.decisions()
                .unwrap()
                .iter()
                .any(|x| x.kind == DecisionKind::Merge && x.status == DecisionStatus::Pending)
        },
    );
    let request =
        f.d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Merge && x.status == DecisionStatus::Pending)
            .unwrap();
    f.channel.push_event(ChannelEvent::Action {
        decision: request.id,
        button: Button::Hold,
        user: OWNER.into(),
    });
    until_stage(&mut f.d, "ACME-123", &Stage::Held);
    leave_app_folder(&env, "ACME-123");
    let tip = branch_tip(&env, "ACME-123");
    name_the_prototype(&env, &f.d);
    let uncommitted = "<!doctype html>\n<p>Export, edited</p>\n";
    std::fs::write(checkout(&env, "ACME-123").join(PAGE), uncommitted).unwrap();

    cancel(&f.d, "ACME-123");
    f.d.tick().unwrap();

    assert!(
        f.gh.calls()
            .contains(&format!("close_pull {}", pr_of(&f.d, "ACME-123")))
    );
    assert_dropped_and_released(&env, &mut f.d, &tip);
    assert_eq!(
        env.history(SPRINT, "ACME-123").unwrap().canceled.as_deref(),
        Some("Not needed any more.")
    );
    let served = prototype_page(&dash);
    let committed = blob(&env.repo, &format!("ovenspring/ACME-123:{PAGE}"));
    assert_served_sandboxed(&served, &committed);
    assert_ne!(served.body, uncommitted);
}

// Case (b): the `requirements` output decides `close`.
#[test]
fn an_issue_its_requirements_close_leaves_no_checkout_or_app_folder_and_keeps_its_branch() {
    let env = Env::new();
    let mut script = Map::new();
    script.insert(
        "requirements@ACME-123".into(),
        json!([{"wait": true, "output": {"decision": "close", "structuralScale": "small",
                           "convergence": {"outcome": "Checkout retries a failed payment"},
                           "evidence": "Already delivered by src/checkout/retry.rs"}}]),
    );
    let mut f = factory(&env, "", script);
    f.d.begin_issue(&support::new_issue("ACME-123", "Retry payments", vec![]))
        .unwrap();
    run_until(
        &mut f.d,
        60,
        |_| {},
        |_| agent_waits(&env, "ACME-123", "requirements"),
    );
    assert!(checkout(&env, "ACME-123").join(".git").exists());
    leave_app_folder(&env, "ACME-123");
    let tip = branch_tip(&env, "ACME-123");

    release_agent(&env, "ACME-123", "requirements");
    until_stage(&mut f.d, "ACME-123", &Stage::Dropped);

    assert_dropped_and_released(&env, &mut f.d, &tip);
}

// Case (c): the lead drops the issue its executor escalated.
#[test]
fn an_issue_the_lead_drops_leaves_no_checkout_or_app_folder_and_keeps_its_branch() {
    let env = Env::new();
    let mut script = straight("ACME-123");
    script.insert(
        "implement@ACME-123".into(),
        json!([{"output": {"status": "escalation_needed",
                           "reason": "The export needs an API the product does not have."}}]),
    );
    script.insert(
        "exception@ACME-123".into(),
        json!([{"wait": true, "output": {"action": "drop", "note": "Out of scope for now."}}]),
    );
    let mut f = factory(&env, "", script);
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(
        &mut f.d,
        60,
        |_| {},
        |_| agent_waits(&env, "ACME-123", "exception"),
    );
    assert!(checkout(&env, "ACME-123").join(".git").exists());
    leave_app_folder(&env, "ACME-123");
    let tip = branch_tip(&env, "ACME-123");

    release_agent(&env, "ACME-123", "exception");
    until_stage(&mut f.d, "ACME-123", &Stage::Dropped);

    assert_dropped_and_released(&env, &mut f.d, &tip);
}

// ---------------------------------------------------------------------------------------------
// Owed release: interruption
// ---------------------------------------------------------------------------------------------

// AC: "If the daemon stops, or `end_work` fails, after an ending is saved and before its release
//     has run, then the system shall carry out the release on a later pass. An issue that ended
//     before this change shall keep its checkout." — Design › AC › Issue ending; Non-Goal "Removing
//     the checkouts already left behind by issues that finished before this change".
// Behavior: two records in the store, each with a checkout present: ACME-123 saved as `ended`
//     with `release_due: true`, as a stop right after the ending save leaves it; ACME-124 saved as
//     Merged with no `release_due` field (an earlier ending) -> a new daemon runs one `tick` ->
//     ACME-123's checkout and app folder are gone and its record is not due; ACME-124's
//     `worktrees/ACME-124` still exists.
// @dependency: daemon (started on an existing state directory), real git, FakeGitHub

/// ACME-123 ended as `ended` with its release owed, and ACME-124 merged before releases existed,
/// both with their checkouts; then a new daemon on that state directory.
fn left_by_a_stop(env: &Env, ended: &str) -> Daemon {
    let mut f = factory(env, "", Map::new());
    for key in ["ACME-123", "ACME-124"] {
        f.d.begin_issue(&support::new_issue(key, "Export", vec![]))
            .unwrap();
        ovenspring_daemon::worktree::ensure(&env.repo, f.d.store(), key, "develop").unwrap();
        let file = env.state().join("issues").join(format!("{key}.json"));
        let mut record: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let fields = record.as_object_mut().unwrap();
        fields["flow"]["stage"] =
            json!({"stage": if key == "ACME-123" { ended } else { "merged" }});
        if key == "ACME-123" {
            fields.insert("release_due".into(), json!(true));
        } else {
            fields.remove("release_due");
        }
        std::fs::write(&file, record.to_string()).unwrap();
    }
    leave_app_folder(env, "ACME-123");
    drop(f);
    daemon(
        env,
        services(
            Arc::new(always_passing(env, requiring_test())),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    )
}

/// The release of ACME-123 waits: its working record stays due, no history entry is written, and
/// the content its run selected is gone.
fn assert_release_waits(env: &Env, d: &Daemon) {
    assert!(release_due(d, "ACME-123"));
    assert!(env.history(SPRINT, "ACME-123").is_none());
    assert!(!env.state().join("sources/issues/ACME-123.md").exists());
}

fn assert_only_the_owed_release_ran(env: &Env, d: &Daemon) {
    assert_released(env, d, "ACME-123");
    assert!(checkout(env, "ACME-124").join(".git").exists());
    assert!(registered(env).contains("worktrees/ACME-124"));
}

// Case (a): Merged.
#[test]
fn a_merge_saved_before_a_stop_is_released_on_the_next_pass_and_an_earlier_ending_is_kept() {
    let env = Env::new();
    let mut d = left_by_a_stop(&env, "merged");
    assert_release_waits(&env, &d);

    d.tick().unwrap();

    assert_only_the_owed_release_ran(&env, &d);
}

// Case (b): Dropped, its branch kept.
#[test]
fn a_drop_saved_before_a_stop_is_released_on_the_next_pass_and_keeps_its_branch() {
    let env = Env::new();
    let mut d = left_by_a_stop(&env, "dropped");
    let tip = branch_tip(&env, "ACME-123");
    assert_release_waits(&env, &d);

    d.tick().unwrap();

    assert_only_the_owed_release_ran(&env, &d);
    assert_eq!(branch_tip(&env, "ACME-123"), tip);
}

// ---------------------------------------------------------------------------------------------
// The pass is not held; failures are logged and the ending goes on
// ---------------------------------------------------------------------------------------------

/// A deletion the test holds open: it notes when it is entered and when it returns, and deletes
/// only once the test opens it, or after 120 s, longer than the test's own waits, so a pass that
/// waits on it fails the test instead of hanging it.
#[derive(Default)]
struct HeldDeletion {
    entered: AtomicBool,
    returned: AtomicBool,
    open: AtomicBool,
}

impl HeldDeletion {
    fn function(self: &Arc<Self>) -> ovenspring_daemon::DeleteFolder {
        let held = Arc::clone(self);
        Arc::new(move |folder: &Path| {
            held.entered.store(true, Ordering::SeqCst);
            let deadline = Instant::now() + Duration::from_secs(120);
            while !held.open.load(Ordering::SeqCst) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            let deleted = std::fs::remove_dir_all(folder);
            held.returned.store(true, Ordering::SeqCst);
            deleted
        })
    }

    fn returned(&self) -> bool {
        self.returned.load(Ordering::SeqCst)
    }
}

// AC: "When an issue ends, the pass that releases it shall return without deleting the checkout's
//     files: `worktrees/<key>` and `apps/<key>` are gone from their paths when the release returns,
//     and their files are deleted off the loop. While a release is owed, a changed board item for
//     another issue shall be taken up within 5 seconds, also when the deletion is slow ..." — Design
//     › AC › Issue ending; NFR Daemon responsiveness.
// Behavior: ACME-123's checkout and app folder each hold a file, and the daemon deletes released
//     folders with a deletion the test holds open; ACME-124's requirements run waits -> ACME-123
//     merges -> the `tick` that releases it returns with `worktrees/ACME-123` and `apps/ACME-123`
//     gone from their paths, both folders' files under `removing/`, and the deletion entered but
//     not returned -> ACME-124's requirements run finishes -> with the deletion still held, the
//     daemon's ticks take up ACME-124's item -> once the deletion is let finish, `removing/`
//     empties with no `cleanup-error`.
// Control: the test decides when the deletion may finish. The 5 seconds are not timed here, as
//     how fast the agent's exit reaches the daemon would decide them: a pass that deleted inline or
//     waited on the deletion returns only once the deletion does, which the gate's assertions see.
// @dependency: daemon, real git, real filesystem, FakeGitHub, fake agents
#[test]
fn a_slow_deletion_does_not_hold_the_pass_and_another_issues_item_is_taken_up() {
    let env = Env::new();
    let held = Arc::new(HeldDeletion::default());
    let mut script = straight("ACME-123");
    script.extend(straight("ACME-124"));
    script.insert(
        "requirements@ACME-124".into(),
        json!([{"wait": true, "output": support::scripts::requirements("ACME-124", "small")["output"]}]),
    );
    let mut f = factory_deleting(&env, "", script, Some(held.function()));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    f.d.begin_issue(&support::new_issue("ACME-124", "Import", vec![]))
        .unwrap();
    run_until(
        &mut f.d,
        60,
        |_| {},
        |d| {
            stage(d, "ACME-123") == Stage::WaitingReview
                && agent_waits(&env, "ACME-124", "requirements")
        },
    );
    std::fs::write(checkout(&env, "ACME-123").join("build.bin"), "output\n").unwrap();
    std::fs::create_dir_all(app_folder(&env, "ACME-123")).unwrap();
    std::fs::write(app_folder(&env, "ACME-123").join("app.log"), "log\n").unwrap();

    approve_and_merge(&mut f, "ACME-123");

    assert!(!checkout(&env, "ACME-123").exists());
    assert!(!app_folder(&env, "ACME-123").exists());
    let moved = removing(&env);
    assert_eq!(moved.len(), 2, "{moved:?}");
    assert!(
        moved.iter().any(|m| m.join("build.bin").exists()),
        "{moved:?}"
    );
    assert!(
        moved.iter().any(|m| m.join("app.log").exists()),
        "{moved:?}"
    );
    assert!(!held.returned());
    assert!(
        wait_until(10, || held.entered.load(Ordering::SeqCst)),
        "the deletion starts off the loop"
    );
    assert!(!held.returned());

    release_agent(&env, "ACME-124", "requirements");
    let requirements = Stage::running(ovenspring_core::step::Step::Requirements);
    run_until(
        &mut f.d,
        60,
        |_| {},
        |d| stage(d, "ACME-124") != requirements,
    );
    assert!(!held.returned(), "the gate is still closed");

    held.open.store(true, Ordering::SeqCst);
    deleted_off_the_loop(&env, &mut f.d);
    assert_eq!(cleanup_errors(&env), Vec::<Value>::new());
}

/// An `[app]` configuration whose app does not become ready until the returned file exists, so
/// the test decides how long a Preview start holds the `previews` lock.
fn gated_app(env: &Env) -> (String, PathBuf) {
    let ready = env.home.join("app-may-start");
    let start = format!(
        r#"while [ ! -e "{}" ]; do sleep 0.1; done; touch "$OVENSPRING_DATA_DIR/started"; {}"#,
        ready.display(),
        support::serve("\"$OVENSPRING_DATA_DIR\"")
    );
    let app = format!(
        "\n[app]\nstart = {}\nready = \"http://127.0.0.1:$PORT/started\"\n",
        serde_json::to_string(&start).unwrap()
    );
    (app, ready)
}

/// A message posted now: its Slack `ts` is the time, to the microsecond.
fn posted_now() -> MessageRef {
    let now = jiff::Timestamp::now();
    MessageRef {
        channel: "C0123".into(),
        ts: format!("{}.{:06}", now.as_second(), now.subsec_microsecond()),
        permalink: None,
    }
}

/// The owner presses Preview for `key` on a message posted now; returns that message.
fn press_preview(f: &Factory, key: &str) -> MessageRef {
    let pressed = posted_now();
    f.channel.push_event(ChannelEvent::Preview {
        issue: key.into(),
        user: OWNER.into(),
        at: pressed.clone(),
    });
    pressed
}

/// The replies in the thread of the press at `ts`.
fn replies_to(f: &Factory, ts: &str) -> Vec<String> {
    f.channel
        .sent()
        .into_iter()
        .filter_map(|s| match s {
            Sent::Reply { thread, text } => (thread == ts).then_some(text),
            Sent::Decision(_)
            | Sent::Notice(_)
            | Sent::Attached { .. }
            | Sent::Resolved { .. }
            | Sent::Ended { .. }
            | Sent::Told { .. } => None,
        })
        .collect()
}

// AC: "... also when ... a Preview start holds the `previews` lock." — Design › AC › Issue ending;
//     Design › Main Components › `Daemon::release_issue` ("returns Ok without changing anything while
//     ... a Preview start holds the `previews` lock (`try_lock`)").
// Behavior: the owner presses Preview for ACME-123, whose app does not become ready until a file
//     the test creates exists -> ACME-123 merges while the start holds the lock -> the `tick` that
//     saw the merge returns with the checkout present and the release still due -> the test lets
//     the app become ready, the preview's URL reply arrives and its app is running -> the next
//     `tick`s release the checkout and stop that app.
// @dependency: daemon, owner channel (RecordingChannel), app start, real git, FakeGitHub
#[test]
fn a_release_waits_for_a_preview_start_without_holding_the_pass() {
    let env = Env::new();
    let (app, ready) = gated_app(&env);
    let mut f = factory(&env, &app, straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    env.tracker_issue("ACME-123", "Export", "Export the orders.");
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    assert!(env.state().join("sources/issues/ACME-123.md").exists());
    let pressed = press_preview(&f, "ACME-123");
    f.d.tick().unwrap();
    let pid_file = app_folder(&env, "ACME-123").join("app.pid");
    assert!(
        wait_until(30, || pid_file.exists()),
        "the preview start is under way"
    );
    let pid: u32 = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    approve_and_merge(&mut f, "ACME-123");

    assert!(checkout(&env, "ACME-123").join(".git").exists());
    assert_release_waits(&env, &f.d);
    std::fs::write(&ready, "").unwrap();
    let replied = || {
        f.channel.sent().iter().any(|s| {
            matches!(s, Sent::Reply { thread, text } if *thread == pressed.ts && text.starts_with("ACME-123's preview: [http://localhost:"))
        })
    };
    assert!(wait_until(60, replied), "{:?}", f.channel.sent());
    assert!(ovenspring_daemon::app::alive(pid), "the preview's app runs");
    run_until(
        &mut f.d,
        30,
        |_| {},
        |d| d.issue("ACME-123").unwrap().is_none(),
    );
    assert_released(&env, &f.d, "ACME-123");
    assert!(!ovenspring_daemon::app::alive(pid));
}

// AC: "If a cleanup step fails, then the system shall record a `cleanup-error` event naming the
//     issue (or sprint) with the error, and still carry out the remaining cleanup steps and the
//     ending's other actions." — Design › AC › Issue ending; NFR Failure visibility.
// Behavior: a directory inside ACME-123's checkout is made non-writable so deleting it fails ->
//     the issue merges -> `worktrees/ACME-123` and `apps/ACME-123` are gone from their paths, the
//     ending's actions happened (FakeGitHub saw the remote branch deletion), the record is not due, and the `tick` that takes in the deletion logs exactly one
//     `cleanup-error` with `issue: "ACME-123"` and the folder under `removing/`.
// @dependency: daemon, real git, real filesystem permissions, FakeGitHub

/// ACME-123 waits for its approval with an undeletable directory in its checkout and an app
/// folder.
fn undeletable_and_waiting(env: &Env) -> (Factory, Writable) {
    let mut f = factory(env, "", straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    leave_app_folder(env, "ACME-123");
    let writable = undeletable_inside(env, "ACME-123");
    (f, writable)
}

/// The release ran, and the failed deletion of the checkout's files is logged once under the
/// issue, naming the folder under `removing/`.
fn assert_released_with_one_failed_deletion(env: &Env, d: &mut Daemon) {
    assert_released(env, d, "ACME-123");
    run_until(d, 30, |_| {}, |_| !cleanup_errors(env).is_empty());
    d.tick().unwrap();
    let errors = cleanup_errors(env);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["issue"], "ACME-123");
    let error = errors[0]["error"].as_str().unwrap();
    let folder = env.state().join("removing").join("ACME-123.");
    assert!(error.contains(&folder.display().to_string()), "{error}");
}

// Case (a): merge; then a restart deletes what is left under `removing/`.
#[test]
fn a_failed_deletion_after_a_merge_is_logged_once_and_a_restart_deletes_it() {
    let env = Env::new();
    let (mut f, writable) = undeletable_and_waiting(&env);

    approve_and_merge(&mut f, "ACME-123");

    assert!(
        f.gh.calls()
            .contains(&"delete_branch ovenspring/ACME-123".to_owned())
    );
    assert_released_with_one_failed_deletion(&env, &mut f.d);
    drop(writable);
    drop(f);
    let mut restarted = daemon(
        &env,
        services(
            Arc::new(always_passing(&env, requiring_test())),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    );
    deleted_off_the_loop(&env, &mut restarted);
    assert_eq!(cleanup_errors(&env).len(), 1);
}

// Behavior: the factory is paused -> the owner cancels ACME-123 -> the cancel's tick, which stops
//     before the paused work, releases the checkout and app folder all the same.
#[test]
fn an_issue_canceled_while_the_factory_is_paused_is_released() {
    let env = Env::new();
    let mut f = factory(&env, "", straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    leave_app_folder(&env, "ACME-123");
    let tip = branch_tip(&env, "ACME-123");
    std::fs::write(f.d.halt_file(), "paused by the owner\n").unwrap();

    cancel(&f.d, "ACME-123");
    f.d.tick().unwrap();

    assert!(f.d.halt_file().exists());
    assert_dropped_and_released(&env, &mut f.d, &tip);
}

// Case (c): `worktrees/ACME-123` is a plain directory git does not know: it is moved aside and
//     deleted with no `cleanup-error`.
#[test]
fn a_checkout_git_does_not_know_is_moved_aside_and_deleted_without_an_error() {
    let env = Env::new();
    let mut d = left_by_a_stop(&env, "dropped");
    let plain = checkout(&env, "ACME-123");
    git(
        &env.repo,
        &["worktree", "remove", "--force", plain.to_str().unwrap()],
    );
    std::fs::create_dir_all(&plain).unwrap();
    std::fs::write(plain.join("notes.txt"), "kept by hand\n").unwrap();

    d.tick().unwrap();

    assert_only_the_owed_release_ran(&env, &d);
    deleted_off_the_loop(&env, &mut d);
    assert_eq!(cleanup_errors(&env), Vec::<Value>::new());
}

// Case (d): the app cannot be stopped (its lock is held with no pid recorded) -> one
//     `cleanup-error` names the app stop, no `app-stop-error` is written, and the checkout and the
//     app folder still leave their paths.
#[test]
fn an_app_that_cannot_be_stopped_is_logged_once_and_the_rest_is_still_released() {
    let env = Env::new();
    let mut f = factory(&env, "", straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    leave_app_folder(&env, "ACME-123");
    let lock = std::fs::File::create(app_folder(&env, "ACME-123").join("app.lock")).unwrap();
    lock.lock().unwrap();

    cancel(&f.d, "ACME-123");
    f.d.tick().unwrap();

    assert_released(&env, &f.d, "ACME-123");
    let errors = cleanup_errors(&env);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["issue"], "ACME-123");
    assert!(
        errors[0]["error"]
            .as_str()
            .unwrap()
            .contains("stopping its app"),
        "{errors:?}"
    );
    assert!(!env.events().iter().any(|e| e["event"] == "app-stop-error"));
}

// ---------------------------------------------------------------------------------------------
// The kept prototype after the end
// ---------------------------------------------------------------------------------------------

// AC: "When the prototype of a dropped issue is requested, the system shall serve the file as
//     committed on the kept branch." — Design › AC › Prototype after the end.
// Behavior: dropped case (a) above, with a committed prototype later edited and left uncommitted
//     in the checkout -> after the cancel, `GET /api/v1/issues/ACME-123/prototype` returns exactly
//     `git cat-file blob ovenspring/ACME-123:<prototype path>` (not the uncommitted bytes) with the
//     existing sandbox headers.
// @dependency: daemon, dashboard server, real git, FakeGitHub, RecordingTracker, RecordingChannel

// AC: "If the prototype was never committed, then the system shall answer 404 'This issue has no
//     prototype.'" — Design › AC › Prototype after the end. With
//     `docs/design/issue-record-lifetime-design.md` › Data Contracts › Dashboard API: "prototype is
//     set for a history entry only while its copy exists".
// Behavior: ACME-123 writes a prototype file in its checkout but never commits it -> the owner
//     cancels -> `GET /api/v1/issues/ACME-123/prototype` answers 404 with that message,
//     `history/<sprint>/ACME-123.html` does not exist, and the issue's page advertises no prototype.
// @dependency: daemon, dashboard server, real git
#[test]
fn a_prototype_never_committed_is_not_found_once_its_dropped_issue_is_released() {
    let env = Env::new();
    let mut f = factory(&env, "", straight("ACME-123"));
    let dash = Dashboard::start(&env);
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    let page = checkout(&env, "ACME-123").join(PAGE);
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(&page, "<!doctype html>\n<p>Export</p>\n").unwrap();
    name_the_prototype(&env, &f.d);
    assert_eq!(
        prototype_page(&dash).status,
        200,
        "served from the checkout"
    );

    cancel(&f.d, "ACME-123");
    f.d.tick().unwrap();

    assert_released(&env, &f.d, "ACME-123");
    let served = prototype_page(&dash);
    assert_eq!(served.status, 404, "{}", served.body);
    assert_eq!(
        served.json()["errors"]["request"],
        "This issue has no prototype."
    );
    assert!(
        !env.state()
            .join(format!("history/{SPRINT}/ACME-123.html"))
            .exists()
    );
    let page = dash.get(&format!("/api/v1/issues/ACME-123?sprint={SPRINT}"));
    assert_eq!(page.status, 200, "{}", page.body);
    assert_eq!(page.json()["prototype"], Value::Null, "{}", page.body);
}

// AC: `docs/design/issue-record-lifetime-design.md` › Data Contracts › Dashboard API: "prototype
//     is set for a history entry only while its copy exists" — a page offers only a copy its
//     prototype route serves.
// Behavior: ACME-123 commits a prototype that is not UTF-8 text -> the owner cancels -> the release
//     keeps the committed bytes in history, the issue's page advertises no prototype, and the
//     prototype route answers 404, so no link leads to a page that cannot be served.
// @dependency: daemon, dashboard server, real git
#[test]
fn a_kept_prototype_the_dashboard_cannot_serve_is_not_offered_on_the_page() {
    let env = Env::new();
    let mut f = factory(&env, "", straight("ACME-123"));
    let dash = Dashboard::start(&env);
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    let worktree = checkout(&env, "ACME-123");
    let latin1: &[u8] = b"<!doctype html>\n<p>Export \xe9t\xe9</p>\n";
    std::fs::create_dir_all(worktree.join(PAGE).parent().unwrap()).unwrap();
    std::fs::write(worktree.join(PAGE), latin1).unwrap();
    git(&worktree, &["add", PAGE]);
    git(
        &worktree,
        &[
            "-c",
            "user.name=agent",
            "-c",
            "user.email=agent@example.com",
            "commit",
            "-q",
            "-m",
            "A prototype in Latin-1",
        ],
    );
    name_the_prototype(&env, &f.d);

    cancel(&f.d, "ACME-123");
    f.d.tick().unwrap();

    assert_released(&env, &f.d, "ACME-123");
    assert_eq!(
        std::fs::read(env.state().join(format!("history/{SPRINT}/ACME-123.html"))).unwrap(),
        latin1
    );
    let page = dash.get(&format!("/api/v1/issues/ACME-123?sprint={SPRINT}"));
    assert_eq!(page.status, 200, "{}", page.body);
    assert_eq!(page.json()["prototype"], Value::Null, "{}", page.body);
    assert_eq!(prototype_page(&dash).status, 404);
}

// ---------------------------------------------------------------------------------------------
// Merged endings: branch decision and the merged prototype
// ---------------------------------------------------------------------------------------------

// AC: "If the owner merges on GitHub a pull request head that does not contain the local branch's
//     tip (the factory had committed again and not pushed), then the system shall remove the
//     checkout, keep `refs/heads/ovenspring/<key>` at that tip, and record a `cleanup-error` naming
//     the issue and the kept branch." — Design › AC › Issue ending.
// Behavior: ACME-123's head is pushed and waits on the owner -> a commit is made in the checkout and
//     not pushed -> `gh.merge_as_owner` merges the pushed head -> the checkout is gone,
//     `refs/heads/ovenspring/ACME-123` equals the unpushed commit, and exactly one `cleanup-error`
//     event has `issue: "ACME-123"` and an error naming `ovenspring/ACME-123`.
// @dependency: daemon, real git, FakeGitHub (merge of the pushed head only)
#[test]
fn an_owner_merge_of_an_older_head_keeps_the_branch_at_the_unpushed_commit() {
    let env = Env::new();
    let mut f = factory(&env, "", straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    let worktree = checkout(&env, "ACME-123");
    std::fs::write(worktree.join("NOTES.md"), "Not pushed yet.\n").unwrap();
    git(&worktree, &["add", "NOTES.md"]);
    git(
        &worktree,
        &[
            "-c",
            "user.name=agent",
            "-c",
            "user.email=agent@example.com",
            "commit",
            "-q",
            "-m",
            "A commit not pushed",
        ],
    );
    let unpushed = git(&worktree, &["rev-parse", "HEAD"]);

    merge_as_owner(&mut f);

    assert_released(&env, &f.d, "ACME-123");
    assert_eq!(branch_tip(&env, "ACME-123"), unpushed);
    let errors = cleanup_errors(&env);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["issue"], "ACME-123");
    assert!(
        errors[0]["error"]
            .as_str()
            .unwrap()
            .contains("ovenspring/ACME-123"),
        "{errors:?}"
    );
}

// AC: "When the prototype of a merged issue is requested, the system shall serve the file byte for
//     byte as it is in the commit the merge produced on the base (`merge_commit_sha`), including an
//     edit the base had and the head did not and the file's final newline, even when the checkout
//     held different bytes at the end, with the existing sandbox headers." — Design › AC ›
//     Prototype after the end; Design › Verification Strategy › Output Comparison.
// Behavior: ACME-123 commits a prototype ending in a newline -> the base branch gets a commit that
//     edits another part of the same file -> the owner pushes a new head on FakeGitHub that changes
//     the prototype, and the checkout holds yet other bytes -> FakeGitHub squash-merges (one parent,
//     so the local tip is in the merged head but not in the base's history), and the base is edited
//     again before the next poll -> the response body equals `git cat-file blob
//     <merge_commit_sha>:<path>` read untrimmed (base edit and final newline present), differs from
//     the checkout's last bytes, the head's bytes and the later base's bytes, the three sandbox
//     headers equal those asserted in `a_prototype_is_served_sandboxed_from_its_issue_worktree_only`,
//     and `refs/heads/ovenspring/ACME-123` is deleted.
// Substitute constraint: FakeGitHub must create a real merge commit on the base in its remote and
//     report it as `merge_commit_sha`; a fake that reports the head sha does not prove this AC.
// @dependency: daemon, dashboard server, real git, FakeGitHub
#[test]
fn a_merged_prototype_is_served_byte_for_byte_as_the_merge_commit_holds_it() {
    let env = Env::new();
    let lines = |title: &str, fourth: &str| {
        format!(
            "<h1>{title}</h1>\n<p>1</p>\n<p>2</p>\n<p>3</p>\n<p>{fourth}</p>\n<p>5</p>\n<p>6</p>\n"
        )
    };
    let mut script = straight("ACME-123");
    script.insert(
        "implement@ACME-123".into(),
        json!([implement_with_page("<p>issue</p>\n")]),
    );
    let mut f = factory(&env, "", script);
    let dash = Dashboard::start(&env);
    push_as_person(&env, "develop", PAGE, &lines("Export", "4"));
    git(&env.repo, &["fetch", "-q", "origin"]);
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    name_the_prototype(&env, &f.d);
    push_as_person(&env, "develop", PAGE, &lines("Order export", "4"));
    let head = push_as_person(
        &env,
        "ovenspring/ACME-123",
        PAGE,
        &format!("{}<p>issue</p>\n", lines("Export", "four")),
    );
    let last_bytes = "<p>uncommitted</p>\n";
    std::fs::write(checkout(&env, "ACME-123").join(PAGE), last_bytes).unwrap();
    let tip = branch_tip(&env, "ACME-123");
    f.gh.squash.store(true, Ordering::SeqCst);
    f.gh.merge_as_owner(pr_of(&f.d, "ACME-123"));
    let merge_commit =
        f.gh.pull(pr_of(&f.d, "ACME-123"))
            .unwrap()
            .merge_commit_sha
            .unwrap();
    // The squash leaves the local tip only in the merged head, not in the base's history.
    assert!(is_ancestor(&origin(&f), &tip, &head));
    assert!(!is_ancestor(&origin(&f), &tip, &merge_commit));
    // The base moves on before the factory looks, editing the prototype again.
    let later = format!(
        "{}<p>issue</p>\n<p>later</p>\n",
        lines("Order export", "four")
    );
    push_as_person(&env, "develop", PAGE, &later);

    until_stage(&mut f.d, "ACME-123", &Stage::Merged);

    let merged = blob(&origin(&f), &format!("{merge_commit}:{PAGE}"));
    assert_eq!(
        merged,
        format!("{}<p>issue</p>\n", lines("Order export", "four")),
        "the merge holds the base's edit, the head's edit and the final newline"
    );
    assert_eq!(blob(&origin(&f), &format!("develop:{PAGE}")), later);
    let served = prototype_page(&dash);
    assert_served_sandboxed(&served, &merged);
    assert_ne!(served.body, last_bytes);
    assert_ne!(served.body, later);
    assert_ne!(served.body, blob(&origin(&f), &format!("{head}:{PAGE}")));
    assert!(
        !branch_tip_exists(&env, "ACME-123"),
        "the merged head holds the tip"
    );
}

// AC: "If an ending issue's checkout directory is already gone but still registered, then the
//     system shall remove that registration (and on merge delete the branch), and leave other
//     worktree registrations unchanged." — Design › AC › Issue ending.
// Behavior: ACME-123's checkout directory is deleted by the test while still registered, and an
//     unrelated worktree is registered in the repository with its directory also gone, so a
//     repository-wide prune would forget it too -> the issue merges -> `git worktree list`
//     no longer lists ACME-123's path, `refs/heads/ovenspring/ACME-123` is deleted, and the
//     unrelated worktree is still listed.
// @dependency: daemon, real git, FakeGitHub
#[test]
fn a_registered_checkout_whose_directory_is_gone_is_unregistered_on_merge() {
    let env = Env::new();
    let mut f = factory(&env, "", straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    let unrelated = env.dir.path().join("unrelated-checkout");
    git(
        &env.repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            unrelated.to_str().unwrap(),
        ],
    );
    std::fs::remove_dir_all(checkout(&env, "ACME-123")).unwrap();
    // Gone as well, so a repository-wide prune would also forget it.
    std::fs::remove_dir_all(&unrelated).unwrap();
    let before = registered(&env);
    assert!(before.contains("worktrees/ACME-123"), "{before}");
    assert!(before.contains("unrelated-checkout"), "{before}");

    merge_as_owner(&mut f);

    let listed = registered(&env);
    assert!(!listed.contains("worktrees/ACME-123"), "{listed}");
    assert!(listed.contains("unrelated-checkout"), "{listed}");
    let branches = git(&env.repo, &["for-each-ref", "refs/heads/ovenspring/"]);
    assert!(!branches.contains("ovenspring/ACME-123"), "{branches}");
    assert_eq!(cleanup_errors(&env), Vec::<Value>::new());
}

// ---------------------------------------------------------------------------------------------
// Owed release: GitHub
// ---------------------------------------------------------------------------------------------

// AC: "If GitHub is out of reach when a merged issue is released, then the system shall still have
//     closed the issue on the tracker and deleted its GitHub branch, shall keep the checkout and the
//     release owed, and shall release it on the first pass where GitHub answers. The issue stays
//     Merged and is not stopped." — Design › AC › Issue ending.
// Behavior: ACME-123 merges -> FakeGitHub answers pull reads with a 5xx from then on -> over several
//     `tick`s: the tracker saw the close, FakeGitHub saw `delete_branch ovenspring/ACME-123`, the
//     checkout exists, the record is Merged, `release_due` true, `stopped` unset, and no
//     `exception` item is filed -> reads succeed again -> the next `tick` releases (checkout gone,
//     not due).
// @dependency: daemon, real git, FakeGitHub (5xx on pull reads), RecordingTracker
#[test]
fn a_merged_issue_is_released_on_the_first_pass_github_answers_again() {
    let env = Env::new();
    let mut f = factory(&env, "", straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    *f.gh.after_merge_read.lock().unwrap() = Some(Box::new(|gh: &FakeGitHub| {
        gh.failing_pull_reads.store(true, Ordering::SeqCst);
    }));

    merge_as_owner(&mut f);
    for _ in 0..3 {
        f.d.tick().unwrap();
    }

    assert!(
        f.tracker
            .calls()
            .contains(&("ACME-123".to_owned(), "state: Done".to_owned())),
        "{:?}",
        f.tracker.calls()
    );
    assert!(
        f.gh.calls()
            .contains(&"delete_branch ovenspring/ACME-123".to_owned())
    );
    assert!(checkout(&env, "ACME-123").join(".git").exists());
    let record = f.d.issue("ACME-123").unwrap().unwrap();
    assert_eq!(record.flow.stage, Stage::Merged);
    assert!(record.release_due);
    assert!(record.stopped.is_none());
    assert!(
        !env.events()
            .iter()
            .any(|e| e["event"] == "filed" && e["step"] == "exception"),
        "no exception is filed"
    );
    f.gh.failing_pull_reads.store(false, Ordering::SeqCst);
    f.d.tick().unwrap();
    assert_released(&env, &f.d, "ACME-123");
    assert!(!branch_tip_exists(&env, "ACME-123"));
}

// AC: "If GitHub answers but the merge cannot be read (the pull request read is refused, it names no
//     merge commit, or the fetch is refused), then the system shall release the checkout and the app
//     folder, keep `refs/heads/ovenspring/<key>`, keep the prototype from the branch tip, record one
//     `cleanup-error` naming the issue and what could not be read, and leave the issue Merged and
//     not stopped." — Design › AC › Issue ending.
// Behavior: ACME-123 with an app folder and a prototype whose pushed, locally committed and
//     uncommitted bytes all differ merges -> FakeGitHub refuses the pull read -> one `tick`
//     releases: checkout and `apps/ACME-123` gone, `refs/heads/ovenspring/ACME-123` kept, `GET
//     /prototype` equals `git cat-file blob ovenspring/ACME-123:<path>`, exactly one `cleanup-error`
//     with `issue: "ACME-123"` saying what could not be read, the record Merged, not due, not
//     stopped.
// Cases: (a) pull read answers 404 (`refuse_pull_of`); (b) a merged pull without `merge_commit_sha`.
// @dependency: daemon, dashboard server, real git, FakeGitHub

/// One pass released ACME-123 without reading the merge: the branch and the prototype on it kept,
/// one `cleanup-error` saying the merge could not be read and `why`, and the issue Merged, neither
/// due nor stopped.
fn assert_released_from_the_branch(env: &Env, f: &Factory, tip: &str, why: &str) {
    assert_released(env, &f.d, "ACME-123");
    assert_eq!(branch_tip(env, "ACME-123"), tip);
    assert_served_sandboxed(
        &prototype_page(&Dashboard::start(env)),
        &blob(&env.repo, &format!("ovenspring/ACME-123:{PAGE}")),
    );
    let errors = cleanup_errors(env);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0]["issue"], "ACME-123");
    let error = errors[0]["error"].as_str().unwrap();
    assert!(
        error.contains("could not read what the merge holds") && error.contains(why),
        "{error}"
    );
    let record = env.history(SPRINT, "ACME-123").unwrap();
    assert_eq!(record.flow.stage, Stage::Merged);
    assert!(record.stopped.is_none());
}

// Case (a): the pull request read is refused once the merge was seen.
#[test]
fn a_refused_pull_request_read_releases_with_the_branch_and_its_prototype_kept() {
    let env = Env::new();
    let mut f = waiting_with_a_committed_prototype(&env);
    let tip = branch_tip(&env, "ACME-123");
    *f.gh.after_merge_read.lock().unwrap() = Some(Box::new(|gh: &FakeGitHub| {
        *gh.refuse_pull_of.lock().unwrap() = Some("ovenspring/ACME-123".into());
    }));

    merge_as_owner(&mut f);

    assert_released_from_the_branch(&env, &f, &tip, "HTTP 403");
}

// Case (b): the merged pull request names no merge commit.
#[test]
fn a_merge_without_a_merge_commit_releases_with_the_branch_and_its_prototype_kept() {
    let env = Env::new();
    let mut f = waiting_with_a_committed_prototype(&env);
    let tip = branch_tip(&env, "ACME-123");
    f.gh.omit_merge_commit.store(true, Ordering::SeqCst);

    merge_as_owner(&mut f);

    assert_released_from_the_branch(&env, &f, &tip, "names no merge commit");
}

// ---------------------------------------------------------------------------------------------
// Work under way in the checkout: recovery procedures
// ---------------------------------------------------------------------------------------------

/// ACME-123 stopped on its pull request, which GitHub refuses to show, with `procedure` as its
/// lead's way forward, waiting for the owner to approve it.
fn awaiting_a_recovery(env: &Env, procedure: &str) -> Factory {
    let mut script = straight("ACME-123");
    script.insert(
        "exception@ACME-123".into(),
        json!([
            {"output": {"action": "recover", "note": "GitHub refuses the pull request",
                "procedure": procedure,
                "summary": "The factory's token cannot read the pull request."}},
            {"hang": true},
        ]),
    );
    let mut f = factory(env, "", script);
    *f.gh.refuse_pull_of.lock().unwrap() = Some("ovenspring/ACME-123".into());
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(&mut f.d, 60, |_| {}, |d| pending_recovery(d).is_some());
    f
}

fn pending_recovery(d: &Daemon) -> Option<String> {
    d.decisions()
        .unwrap()
        .into_iter()
        .find(|x| x.kind == DecisionKind::Recovery && x.status == DecisionStatus::Pending)
        .map(|x| x.id)
}

/// The owner approves the pending procedure; ticks until it works in ACME-123's checkout.
fn approve_the_recovery(env: &Env, f: &mut Factory) {
    let decision = pending_recovery(&f.d).unwrap();
    f.channel.push_event(ChannelEvent::Action {
        decision,
        button: Button::Approve,
        user: OWNER.into(),
    });
    let working = checkout(env, "ACME-123").join("WORKING.txt");
    run_until(&mut f.d, 30, |_| {}, |_| working.exists());
}

/// A procedure that sends its output elsewhere, works in the checkout, and waits for `go`, for at
/// most a minute, so a failed test leaves nothing running.
fn waiting_procedure(go: &Path) -> String {
    format!(
        "#!/bin/sh\nexec >other.log 2>&1\necho working > WORKING.txt\ni=0\nwhile [ ! -e '{}' ] && [ $i -lt 600 ]; do sleep 0.1; i=$((i + 1)); done\n",
        go.display()
    )
}

fn markers(env: &Env) -> Vec<PathBuf> {
    std::fs::read_dir(env.isolated().join("running-recoveries"))
        .map(|dir| dir.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default()
}

fn recovery_ended(env: &Env) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| e["event"] == "recovery-ended")
        .collect()
}

// AC: "While an approved recovery procedure for the issue is running, ... the system shall keep
//     `worktrees/<key>`, and shall release it on the first pass after the procedure ends." — Design
//     › AC › Work under way in the checkout.
// Behavior: an approved procedure works in ACME-123's checkout when it is canceled -> over `tick`s
//     the checkout stays and the record stays due -> the procedure ends -> the pass that takes it
//     in releases.
// @dependency: daemon, real git, real child process
#[test]
fn a_checkout_a_recovery_procedure_works_in_is_released_on_the_first_pass_after_it_ends() {
    let env = Env::new();
    let go = env.dir.path().join("go");
    let mut f = awaiting_a_recovery(&env, &waiting_procedure(&go));
    approve_the_recovery(&env, &mut f);

    cancel(&f.d, "ACME-123");
    for _ in 0..3 {
        f.d.tick().unwrap();
    }

    assert_eq!(stage(&f.d, "ACME-123"), Stage::Dropped);
    assert!(checkout(&env, "ACME-123").join("WORKING.txt").exists());
    assert!(release_due(&f.d, "ACME-123"));
    std::fs::write(&go, "").unwrap();
    run_until(&mut f.d, 30, |_| {}, |_| !recovery_ended(&env).is_empty());
    assert_released(&env, &f.d, "ACME-123");
}

// AC: the same AC "including one still running after the daemon restarted", and "When the daemon
//     starts while a procedure is still marked under way, the system shall take it as failed with an
//     unknown result on the first pass and not run it again, as today, whether or not it still runs.
//     One still running stays recorded only to hold its issue's release, and is not reported again
//     when it ends." — Design › AC › Work under way in the checkout.
// Behavior: a daemon with `TZ=UTC` approves a recovery for ACME-123 whose script first runs
//     `exec >other.log 2>&1`, then writes in the checkout and waits on a file the test controls ->
//     the daemon is stopped after the spawn and ACME-123 is canceled -> a new daemon with
//     `TZ=Asia/Tokyo` on its first `tick` records one `recovery-ended` event, the log note, and
//     the failure taken in; on each later `tick` the marker (now `reported`) and the checkout
//     stay, with no second `recovery-ended` -> the test lets the script finish -> the marker is
//     deleted with no event, and the checkout is released.
// Why the TZ change: the saved start time must match across daemon environments (Design › Assumed
//     Behaviors, `ps -o lstart=` with `TZ=UTC0 LC_ALL=C`); without it the procedure would be taken
//     as gone and the checkout released under a running script. The daemon runs in the test's
//     process, so each daemon runs in its own run of this test, under its own `TZ`.
// @dependency: daemon (two instances in two processes, real child process), real git, real `ps`
#[test]
fn a_procedure_still_running_after_a_restart_in_another_timezone_holds_the_release_until_it_ends() {
    const TEST: &str = "a_procedure_still_running_after_a_restart_in_another_timezone_holds_the_release_until_it_ends";
    match std::env::var(PHASE).as_deref() {
        Ok("before") => {
            let env = Env::new();
            let mut f = awaiting_a_recovery(&env, &waiting_procedure(&env.dir.path().join("go")));
            approve_the_recovery(&env, &mut f);
            cancel(&f.d, "ACME-123");
            drop(f);
            rerun(TEST, "Asia/Tokyo", "after", Some(env.dir.path()));
        }
        Ok(_) => after_a_restart_while_the_procedure_runs(&Env::reopen(Path::new(
            &std::env::var(ROOT).unwrap(),
        ))),
        Err(_) => rerun(TEST, "UTC", "before", None),
    }
}

const PHASE: &str = "ISSUE_CLEANUP_PHASE";
const ROOT: &str = "ISSUE_CLEANUP_ROOT";

/// Runs `test` again in a new process with `TZ=tz` and `phase`, on the environment under `root`
/// when given, and fails when that run fails.
fn rerun(test: &str, tz: &str, phase: &str, root: Option<&Path>) {
    let mut run = std::process::Command::new(std::env::current_exe().unwrap());
    run.args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env("TZ", tz)
        .env(PHASE, phase);
    if let Some(root) = root {
        run.env(ROOT, root);
    }
    let out = run.output().unwrap();
    let printed = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.status.success() && printed.contains("1 passed"),
        "the run with TZ={tz}:\n{printed}"
    );
}

fn after_a_restart_while_the_procedure_runs(env: &Env) {
    let mut d = daemon(
        env,
        services(
            Arc::new(always_passing(env, requiring_test())),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    );
    let [marker] = markers(env).try_into().unwrap();
    let working = checkout(env, "ACME-123").join("WORKING.txt");

    d.tick().unwrap();

    let ended = recovery_ended(env);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0]["succeeded"], false);
    let decision = ended[0]["decision"].as_str().unwrap();
    let log = std::fs::read_to_string(
        env.isolated()
            .join("recoveries")
            .join(format!("{decision}.log")),
    )
    .unwrap();
    assert!(log.contains("its result is unknown"), "{log}");
    let record = d.issue("ACME-123").unwrap().unwrap();
    assert!(record.recovery_log.is_some(), "the failure is taken in");
    assert_eq!(record.flow.stage, Stage::Dropped);
    for _ in 0..3 {
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(&marker).unwrap()).unwrap();
        assert_eq!(kept["reported"], true);
        assert!(working.exists());
        assert!(release_due(&d, "ACME-123"));
        d.tick().unwrap();
    }
    assert_eq!(recovery_ended(env).len(), 1);
    std::fs::write(env.dir.path().join("go"), "").unwrap();
    run_until(&mut d, 30, |_| {}, |_| !marker.exists());
    d.tick().unwrap();
    assert_eq!(recovery_ended(env).len(), 1, "not reported again");
    assert_released(env, &d, "ACME-123");
}

// AC: the same AC "and not run it again" — Design › AC › Work under way in the checkout; Design ›
//     Integration Points List › Recovery marker (stdin gate, pid and start time).
// Behavior: (a) a daemon in another process launches the approved procedure for ACME-123 and is
//     killed after the spawn, at its lookup of the gate's start time (a `ps` on its PATH stalls
//     only that lookup), before the marker gets the pid -> the gate, its input closed with the
//     daemon, exits; the procedure's file outside the checkout was never written and the marker
//     has no pid -> ACME-123 is canceled and the first pass of a new daemon takes the marker as
//     failed, deletes it, and releases the checkout; (b) a marker whose pid names another live process (its saved
//     start time differs) is taken as failed and deleted on the first pass, and the issue's
//     release is not held by it.
// @dependency: daemon (case (a): two instances in two processes), real child process, real `ps`

/// ACME-123 dropped with its release owed, and the procedure `decision` with `marker`, left by a
/// stopped daemon; then a new daemon. The procedure's path.
fn left_with_a_marker(env: &Env, decision: &str, marker: &Value) -> (Daemon, PathBuf) {
    let d = left_by_a_stop(env, "dropped");
    let recoveries = env.isolated().join("recoveries");
    std::fs::create_dir_all(&recoveries).unwrap();
    let procedure = recoveries.join(format!("{decision}.sh"));
    std::fs::write(&procedure, "#!/bin/sh\necho ran > RAN.txt\n").unwrap();
    std::fs::set_permissions(&procedure, std::fs::Permissions::from_mode(0o700)).unwrap();
    let running = env.isolated().join("running-recoveries");
    std::fs::create_dir_all(&running).unwrap();
    std::fs::write(running.join(format!("{decision}.json")), marker.to_string()).unwrap();
    (d, procedure)
}

fn assert_taken_as_failed_and_released(env: &Env, d: &Daemon) {
    let ended = recovery_ended(env);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0]["succeeded"], false);
    assert_eq!(markers(env), Vec::<PathBuf>::new());
    assert_released(env, d, "ACME-123");
}

// Case (a): restart before the gate. The daemon's own launch is paused where it looks up the
// gate's start time, which is after the spawn and before the marker gets the pid, and its process
// is killed there.
#[test]
fn a_procedure_the_daemon_stopped_before_its_gate_ran_nothing_and_is_taken_as_failed() {
    const TEST: &str =
        "a_procedure_the_daemon_stopped_before_its_gate_ran_nothing_and_is_taken_as_failed";
    if let Ok(root) = std::env::var(ROOT) {
        let env = Env::reopen(Path::new(&root));
        let mut f = awaiting_a_recovery(
            &env,
            &format!("#!/bin/sh\necho ran > '{}'\n", ran(&env).display()),
        );
        let decision = pending_recovery(&f.d).unwrap();
        f.channel.push_event(ChannelEvent::Action {
            decision,
            button: Button::Approve,
            user: OWNER.into(),
        });
        // Ends only when the parent kills this process at the paused lookup.
        run_until(&mut f.d, 60, |_| {}, |_| false);
        return;
    }
    let env = Env::new();
    let (gate, stall) = stopped_at_the_gate(&env, TEST);
    assert!(
        wait_until(30, || !ovenspring_daemon::app::alive(gate)),
        "the gate still waits after the daemon was killed"
    );
    kill(stall);
    assert!(!ran(&env).exists(), "the procedure ran");
    let [marker] = markers(&env).try_into().unwrap();
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(&marker).unwrap()).unwrap();
    assert_eq!(kept.get("pid"), None, "{kept}");
    let mut d = daemon(
        &env,
        services(
            Arc::new(always_passing(&env, requiring_test())),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    );
    cancel(&d, "ACME-123");

    d.tick().unwrap();

    assert_eq!(stage(&d, "ACME-123"), Stage::Dropped);
    assert_taken_as_failed_and_released(&env, &d);
    assert!(!ran(&env).exists(), "the procedure ran after the restart");
}

/// Where the procedure of case (a) writes when it runs: outside the checkout, so its removal does
/// not hide a run.
fn ran(env: &Env) -> PathBuf {
    env.dir.path().join("ran")
}

/// Runs `test` in a new process on `env`, with a `ps` that stalls only the lookup of the recovery
/// gate's start time, and kills that process once the lookup stalls. The gate's pid, and the
/// stalled `ps`'s pid.
fn stopped_at_the_gate(env: &Env, test: &str) -> (u32, u32) {
    let real = std::process::Command::new("sh")
        .args(["-c", "command -v ps"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap().trim().to_owned();
    let bin = env.dir.path().join("stall-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let paused = env.dir.path().join("paused");
    let stall = bin.join("ps");
    std::fs::write(
        &stall,
        format!(
            "#!/bin/sh\n\
             if [ \"$1 $2 $3 $4 $5\" = '-o stat= -o lstart= -p' ] && '{real}' -o command= -p \"$6\" | grep -q '/recoveries/[^ ]*[.]sh'; then\n\
             echo \"$6 $$\" > '{paused}.tmp' && mv '{paused}.tmp' '{paused}'\n\
             exec sleep 60\n\
             fi\n\
             exec '{real}' \"$@\"\n",
            paused = paused.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&stall, std::fs::Permissions::from_mode(0o755)).unwrap();
    let printed = env.dir.path().join("stopped.log");
    let out = std::fs::File::create(&printed).unwrap();
    let mut run = std::process::Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(ROOT, env.dir.path())
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        )
        .stdout(out.try_clone().unwrap())
        .stderr(out)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(120);
    while !paused.exists() {
        let ended = run.try_wait().unwrap();
        if ended.is_some() || Instant::now() > deadline {
            let _ = run.kill();
            panic!(
                "the launch did not reach the lookup:\n{}",
                std::fs::read_to_string(&printed).unwrap()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    run.kill().unwrap();
    run.wait().unwrap();
    let pids: Vec<u32> = std::fs::read_to_string(&paused)
        .unwrap()
        .split_whitespace()
        .map(|pid| pid.parse().unwrap())
        .collect();
    (pids[0], pids[1])
}

fn kill(pid: u32) {
    let _ = std::process::Command::new("kill")
        .arg(pid.to_string())
        .status();
}

// Case (b): reused pid.
#[test]
fn a_marker_whose_pid_now_names_another_process_is_taken_as_failed_and_holds_no_release() {
    let env = Env::new();
    let mut other = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let (mut d, _) = left_with_a_marker(
        &env,
        "reused-pid",
        &json!({"issue": "ACME-123", "pid": other.id(), "started": "Thu Jan  1 00:00:00 1970"}),
    );

    d.tick().unwrap();

    other.kill().unwrap();
    other.wait().unwrap();
    assert_taken_as_failed_and_released(&env, &d);
}

// ---------------------------------------------------------------------------------------------
// Preview after the end
// ---------------------------------------------------------------------------------------------

// AC: "If the owner presses Preview for an ended issue, then the system shall reply that the issue
//     has ended, and shall not create `apps/<key>` or start an app. This holds for a press accepted
//     before the ending whose start had not yet begun, also while the release waits on a
//     recovery." — Design › AC › Work under way in the checkout.
// Behavior: (a) ACME-123 has ended -> the owner presses Preview -> the channel reply says the issue
//     has ended and `apps/ACME-123` does not exist; (b) a Preview press for ACME-123 is accepted
//     while ACME-124's Preview start holds the `previews` lock (its app does not become ready
//     until a file the test creates exists), a `running-recoveries/` marker names ACME-123, and
//     the issue is canceled -> the test lets ACME-124's app become ready -> the worker replies that
//     the issue has ended and `apps/ACME-123` does not exist (the checkout is still present because
//     the recovery holds the release).
// Harness: `owner_channel_int.rs` `preview_press_starts_the_issue_app_and_replies_with_its_local_address`
//     (RecordingChannel, configured `app.start`).
// @dependency: daemon, owner channel (RecordingChannel), real git, app start configured

// Case (a): the press comes after the ending.
#[test]
fn a_preview_pressed_for_an_ended_issue_replies_that_it_has_ended_and_starts_nothing() {
    let env = Env::new();
    let (app, ready) = gated_app(&env);
    std::fs::write(&ready, "").unwrap();
    let mut f = factory(&env, &app, straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    approve_and_merge(&mut f, "ACME-123");
    assert_released(&env, &f.d, "ACME-123");

    let pressed = press_preview(&f, "ACME-123");
    f.d.tick().unwrap();

    assert_eq!(
        replies_to(&f, &pressed.ts),
        vec![
            "ACME-123's preview cannot start: ACME-123 has ended, so there is nothing to preview."
                .to_owned()
        ]
    );
    assert!(!app_folder(&env, "ACME-123").exists());
}

// Case (b): the press is accepted before the ending, behind another issue's start that holds the
// lock, and a recovery procedure under way holds ACME-123's release.
#[test]
fn a_preview_accepted_before_the_ending_starts_nothing_once_its_turn_comes() {
    let env = Env::new();
    let (app, ready) = gated_app(&env);
    let mut script = straight("ACME-123");
    script.extend(straight("ACME-124"));
    let mut f = factory(&env, &app, script);
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    f.d.begin_issue(&support::new_issue("ACME-124", "Import", vec![]))
        .unwrap();
    run_until(
        &mut f.d,
        60,
        |_| {},
        |d| {
            stage(d, "ACME-123") == Stage::WaitingReview
                && stage(d, "ACME-124") == Stage::WaitingReview
        },
    );
    press_preview(&f, "ACME-124");
    f.d.tick().unwrap();
    assert!(
        wait_until(30, || app_folder(&env, "ACME-124").join("app.pid").exists()),
        "ACME-124's preview start holds the lock"
    );
    let pressed = press_preview(&f, "ACME-123");
    f.d.tick().unwrap();
    let running = env.isolated().join("running-recoveries");
    std::fs::create_dir_all(&running).unwrap();
    std::fs::write(
        running.join("recovery-1.json"),
        json!({"issue": "ACME-123"}).to_string(),
    )
    .unwrap();
    cancel(&f.d, "ACME-123");
    f.d.tick().unwrap();
    assert_eq!(stage(&f.d, "ACME-123"), Stage::Dropped);
    assert!(
        release_due(&f.d, "ACME-123"),
        "the recovery holds the release"
    );

    std::fs::write(&ready, "").unwrap();

    let ended = vec!["ACME-123 has ended, so there is nothing to preview.".to_owned()];
    assert!(
        wait_until(60, || replies_to(&f, &pressed.ts) == ended),
        "{:?}",
        f.channel.sent()
    );
    assert!(!app_folder(&env, "ACME-123").exists());
    assert!(checkout(&env, "ACME-123").join(".git").exists());
}

// AC: issue-record-lifetime Design "When the owner presses a Slack Preview button posted before the
//     key's working record began, the reply shall say "<key> has ended, so there is nothing to
//     preview", and no app shall start".
// Behavior: ACME-123's first run waits for review and a message with its Preview button is posted
//     -> the owner cancels it and its release moves the record to history -> ACME-123 is begun
//     again in a later sprint and waits for review -> the owner presses the first run's button ->
//     the reply says the issue has ended and `apps/ACME-123` does not exist -> a press on a button
//     posted in the current run still starts the app (control).
// @dependency: daemon, owner channel (RecordingChannel), real git, app start configured
#[test]
fn a_preview_button_posted_before_the_current_run_began_replies_that_the_issue_has_ended() {
    let env = Env::new();
    let (app, ready) = gated_app(&env);
    std::fs::write(&ready, "").unwrap();
    let mut f = factory(&env, &app, straight("ACME-123"));
    f.d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);
    let earlier = posted_now();
    cancel(&f.d, "ACME-123");
    run_until(
        &mut f.d,
        30,
        |_| {},
        |d| d.issue("ACME-123").unwrap().is_none(),
    );
    f.d.begin_issue(&ovenspring_daemon::issues::IssueRecord::new(
        "ACME-123",
        "Export",
        vec![],
        "20261102-090000",
    ))
    .unwrap();
    until_stage(&mut f.d, "ACME-123", &Stage::WaitingReview);

    f.channel.push_event(ChannelEvent::Preview {
        issue: "ACME-123".into(),
        user: OWNER.into(),
        at: earlier.clone(),
    });
    f.d.tick().unwrap();

    assert_eq!(
        replies_to(&f, &earlier.ts),
        vec![
            "ACME-123's preview cannot start: ACME-123 has ended, so there is nothing to preview."
                .to_owned()
        ]
    );
    assert!(!app_folder(&env, "ACME-123").exists());

    let current = press_preview(&f, "ACME-123");
    f.d.tick().unwrap();

    assert!(
        wait_until(60, || replies_to(&f, &current.ts)
            .iter()
            .any(|r| r.starts_with("ACME-123's preview: [http://localhost:"))),
        "{:?}",
        f.channel.sent()
    );
    assert!(app_folder(&env, "ACME-123").join("app.pid").exists());
}
