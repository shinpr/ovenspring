//! The GitHub account the factory's own Git commands act as: commit identity, the token a
//! push and its reads authenticate with, and the `origin` they may reach.
//!
//! GitHub's Git endpoint is `support::git_http`, which demands the test token. Owner Git settings
//! go into the repository's own `.git/config`, never the process environment, because tests in
//! this binary run concurrently. What the connection guard keeps from reaching another destination
//! is proven by the unit tests in `crates/daemon/src/worktree.rs`; the tests here prove the
//! production routes and how a refusal is classified.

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

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use ovenspring_core::config::Config;
use ovenspring_core::flow::{Cause, Stage};
use ovenspring_daemon::token_account::TokenAccount;
use ovenspring_integrations::github::{Account, BranchRules, GitRemote, Permission};
use serde_json::{Value, json};
use support::dashboard::Dashboard;
use support::fake_github::{ChangeRequest, FakeGitHub};
use support::git_http::{GitHttp, TEST_TOKEN_AUTHORIZATION};
use support::recording::{RecordingChannel, RecordingTracker};
use support::scripts::{always_passing, code_pass, filed_steps, stage, straight};
use support::{Env, daemon, git, run_until, services};

const CONFIG: &str = r#"
[repo]
base_branch = "develop"
[review]
"#;

/// `FakeGitHub`'s account, in both roles of `%an <%ae> | %cn <%ce>`.
const ACCOUNT_IN_BOTH_ROLES: &str = "factory-bot <12345678+factory-bot@users.noreply.github.com> | \
     factory-bot <12345678+factory-bot@users.noreply.github.com>";

/// Both roles of a commit.
const IDENTITY: &str = "--format=%an <%ae> | %cn <%ce>";

/// `Authorization` with the owner's own login, `owner` / `owner-secret`.
const OWNER_AUTHORIZATION: &str = "Basic b3duZXI6b3duZXItc2VjcmV0";

fn marker_helper(env: &Env) -> PathBuf {
    env.dir.path().join("owner-helper")
}

/// The owner's Git settings for the fixture's endpoint, in the repository's own `.git/config`: a
/// credential helper that leaves `marker` behind and answers the owner's login, and an extra
/// header carrying that login. Both keys name the fixture's port, without which they would not
/// match it.
fn owners_settings(env: &Env, url: &str, marker: &Path) {
    let helper = marker_helper(env);
    std::fs::write(
        &helper,
        format!(
            "#!/bin/sh\necho \"$1\" >> '{}'\ntest \"$1\" = get && echo username=owner && echo password=owner-secret\nexit 0\n",
            marker.display()
        ),
    )
    .unwrap();
    let mut permissions = std::fs::metadata(&helper).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    std::fs::set_permissions(&helper, permissions).unwrap();
    let endpoint = url.rsplit_once('/').unwrap().0;
    git(&env.repo, &["remote", "set-url", "origin", url]);
    git(
        &env.repo,
        &[
            "config",
            &format!("credential.{endpoint}.helper"),
            helper.to_str().unwrap(),
        ],
    );
    git(
        &env.repo,
        &[
            "config",
            &format!("http.{url}.extraHeader"),
            &format!("Authorization: {OWNER_AUTHORIZATION}"),
        ],
    );
}

/// A daemon whose GitHub connection was built for `url`, with a check that always passes.
fn daemon_connected_to(env: &Env, url: &str) -> ovenspring_daemon::Daemon {
    let mut gh = always_passing(
        env,
        BranchRules {
            required_checks: ["test".to_owned()].into(),
        },
    );
    url.clone_into(&mut gh.remote);
    daemon(
        env,
        services(
            Arc::new(gh),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    )
}

/// The value of `key` plain Git in the repository uses for `url`.
fn effective(env: &Env, key: &str, url: &str) -> String {
    git(&env.repo, &["config", "--get-urlmatch", key, url])
}

/// The operation `key` is stopped on and its error, if it is stopped.
fn stopped(d: &ovenspring_daemon::Daemon, key: &str) -> Option<(String, String)> {
    d.issue(key)
        .unwrap()
        .unwrap()
        .stopped
        .map(|s| (s.operation, s.error))
}

/// `operation-failed` lines for `key`, in order.
fn operation_failures(env: &Env, key: &str) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| e["event"] == "operation-failed" && e["issue"] == key)
        .collect()
}

/// The count each `operation-failed` line of `operation` recorded, in order.
fn counts_of(failed: &[Value], operation: &str) -> Vec<Value> {
    failed
        .iter()
        .filter(|e| e["operation"] == operation)
        .map(|e| e["count"].clone())
        .collect()
}

/// The operation a failure while an issue waits to push, commit or step is retried under.
const RECONCILING: &str = "filing its step, committing or pushing";

fn no_github_unreachable_start(env: &Env) -> bool {
    !env.events()
        .iter()
        .any(|e| e["failure"]["key"] == "github-unreachable" && e["failure"]["start"] == true)
}

/// The fixture accepted `service` with the test token and received no other credential, and the
/// owner's helper left no `marker`.
fn assert_only_the_token_reached(fixture: &GitHttp, service: &str, marker: &Path) {
    assert!(
        fixture.accepted().iter().any(|s| s == service),
        "{:?}",
        fixture.accepted()
    );
    let authorizations = fixture.authorizations();
    assert!(
        authorizations.iter().all(|a| a == TEST_TOKEN_AUTHORIZATION),
        "{authorizations:?}"
    );
    assert!(!marker.exists(), "the owner's helper was called");
}

/// A person's commit to `path` on the base, pushed from a scratch clone of the bare repository
/// behind the fixture, so the factory's push has a real base to merge.
fn commit_to_base_as_person(env: &Env, path: &str) -> String {
    let scratch = env.dir.path().join("person");
    git(
        env.dir.path(),
        &[
            "clone",
            "-q",
            "-b",
            "develop",
            env.origin.to_str().unwrap(),
            scratch.to_str().unwrap(),
        ],
    );
    let file = scratch.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "note\n").unwrap();
    git(&scratch, &["add", path]);
    git(
        &scratch,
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
        &scratch,
        &["push", "-q", "origin", "HEAD:refs/heads/develop"],
    );
    git(&scratch, &["rev-parse", "HEAD"])
}

// ---------------------------------------------------------------------------------------------
// Both owner keys name the fixture's port, without which they would not match its endpoint, so
// plain Git would use them (the control below).
#[test]
fn the_factorys_commits_and_push_carry_the_token_account_while_the_owners_helper_and_header_stay_unused()
 {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&Value::Object(straight("ACME-123")));
    let fixture = GitHttp::serve(&env.origin);
    let marker = env.dir.path().join("owner-helper-called");
    owners_settings(&env, &fixture.url, &marker);
    let mut d = daemon_connected_to(&env, &fixture.url);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    let worktree = d.store().worktree("ACME-123");
    run_until(&mut d, |_| {}, |_| worktree.join(".git").exists());
    assert_eq!(
        git(
            &env.repo,
            &["rev-list", "--count", "ovenspring/ACME-123", "^develop"]
        ),
        "0",
        "the snapshot precedes the factory's first commit"
    );
    let config_before = std::fs::read(env.repo.join(".git/config")).unwrap();
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-123") == Stage::Reviewing);
    let person = commit_to_base_as_person(&env, "docs/NOTE.md");
    assert_eq!(
        effective(&env, "credential.helper", &fixture.url),
        marker_helper(&env).display().to_string(),
        "plain Git would ask the owner's helper"
    );
    assert_eq!(
        effective(&env, "http.extraHeader", &fixture.url),
        format!("Authorization: {OWNER_AUTHORIZATION}"),
        "plain Git would send the owner's header"
    );

    run_until(
        &mut d,
        |_| {},
        |d| d.issue("ACME-123").unwrap().unwrap().pushed_sha.is_some(),
    );

    let pushed = d.issue("ACME-123").unwrap().unwrap().pushed_sha.unwrap();
    let parents = git(&env.origin, &["log", "-1", "--format=%P", &pushed]);
    assert_eq!(
        parents.split(' ').nth(1),
        Some(person.as_str()),
        "the pushed head is the merge of the base: {parents}"
    );
    let factorys = git(
        &env.origin,
        &["log", IDENTITY, &pushed, &format!("^{person}")],
    );
    let issue_commits = git(
        &env.origin,
        &[
            "rev-list",
            "--count",
            "--no-merges",
            &pushed,
            &format!("^{person}"),
        ],
    );
    assert!(issue_commits != "0", "the issue's own commit was pushed");
    assert!(
        factorys
            .lines()
            .all(|identity| identity == ACCOUNT_IN_BOTH_ROLES),
        "{factorys}"
    );
    assert_eq!(
        git(&env.origin, &["log", "-1", IDENTITY, &person]),
        "dev <dev@example.com> | dev <dev@example.com>"
    );
    assert_only_the_token_reached(&fixture, "git-receive-pack", &marker);
    assert_eq!(
        std::fs::read(env.repo.join(".git/config")).unwrap(),
        config_before
    );
}

// ---------------------------------------------------------------------------------------------
#[test]
fn saving_how_the_product_runs_fetches_the_base_with_the_configured_token() {
    let env = Env::new();
    env.configure("[app]\n");
    let fixture = GitHttp::serve(&env.origin);
    let marker = env.dir.path().join("owner-helper-called");
    owners_settings(&env, &fixture.url, &marker);
    let dash = Dashboard::start(&env);
    dash.connect_github("test-token", &fixture.url);

    let saved = dash.put(
        "/api/v1/setup/run",
        &json!({
            "runs": "commands",
            "setup": "mkdir -p \"$OVENSPRING_DATA_DIR/www\" && touch \"$OVENSPRING_DATA_DIR/www/ready\"",
            "start": support::serve("\"$OVENSPRING_DATA_DIR/www\""),
            "ready": "http://127.0.0.1:$PORT/ready"
        }),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    assert!(Config::load(&env.repo).unwrap().app.settled());
    assert_only_the_token_reached(&fixture, "git-upload-pack", &marker);
}

// Both save routes reach the base through the same fetch; this one goes through Settings. A
// command that fails its check shows whether the fetch before it ran: a refused fetch is refused
// under `request`, and a fetch that passed lets the check refuse under `check`.
#[test]
fn a_save_after_origin_changed_since_the_github_check_is_refused_before_any_contact() {
    let env = Env::new();
    env.configure("");
    let fixture = GitHttp::serve(&env.origin);
    let dash = Dashboard::start(&env);
    let connected = env.origin.to_str().unwrap();
    dash.connect_github("test-token", connected);
    git(&env.repo, &["remote", "set-url", "origin", &fixture.url]);
    let failing = json!({"runs": "commands", "setup": "", "start": "exit 3", "ready": ""});

    let saved = dash.put("/api/v1/settings/app", &failing);

    assert_eq!(saved.status, 400, "{}", saved.body);
    let why = &saved.json()["errors"]["request"];
    let why = why.as_str().unwrap_or_else(|| panic!("{}", saved.body));
    assert!(
        why.contains(&fixture.url) && why.contains(connected),
        "{why}"
    );
    assert_eq!(
        fixture.requests(),
        0,
        "the replacement endpoint was contacted"
    );
    git(&env.repo, &["remote", "set-url", "origin", connected]);
    let restored = dash.put("/api/v1/settings/app", &failing);
    assert_eq!(restored.status, 400, "control: {}", restored.body);
    assert!(
        restored.json()["errors"]["check"].is_string(),
        "control: {}",
        restored.body
    );
}

#[test]
fn an_origin_changed_while_the_daemon_runs_stops_the_issue_instead_of_retrying_as_unreachable() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&Value::Object(straight("ACME-123")));
    let mut d = daemon_connected_to(&env, env.origin.to_str().unwrap());
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    let elsewhere = env.dir.path().join("elsewhere.git");
    git(
        env.dir.path(),
        &["init", "-q", "--bare", elsewhere.to_str().unwrap()],
    );
    git(
        &env.repo,
        &["remote", "set-url", "origin", elsewhere.to_str().unwrap()],
    );

    run_until(&mut d, |_| {}, |d| stopped(d, "ACME-123").is_some());

    let failed = operation_failures(&env, "ACME-123");
    let (operation, error) = stopped(&d, "ACME-123").unwrap();
    assert_eq!(
        counts_of(&failed, &operation),
        [json!(1), json!(2)],
        "{failed:?}"
    );
    assert!(
        env.events()
            .iter()
            .all(|e| e["event"] != "service-unreachable"),
        "{:?}",
        env.events()
    );
    assert!(
        error.contains(env.origin.to_str().unwrap()) && error.contains(elsewhere.to_str().unwrap()),
        "{error}"
    );
    assert!(filed_steps(&env, "ACME-123").contains(&"exception".to_owned()));
    assert!(no_github_unreachable_start(&env), "{:?}", env.events());
}

// ---------------------------------------------------------------------------------------------
#[test]
fn a_token_github_refuses_stops_the_issue_instead_of_retrying_as_unreachable() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    env.script_agents(&Value::Object(straight("ACME-123")));
    let gh = Arc::new(always_passing(
        &env,
        BranchRules {
            required_checks: ["test".to_owned()].into(),
        },
    ));
    let mut d = daemon(
        &env,
        services(
            gh.clone(),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(&mut d, |_| {}, |d| stage(d, "ACME-123") == Stage::Reviewing);
    assert_ne!(
        git(
            &env.repo,
            &["rev-list", "--count", "ovenspring/ACME-123", "^develop"]
        ),
        "0",
        "the issue's commit is on its branch before its push"
    );
    std::fs::rename(&env.origin, env.dir.path().join("origin-away.git")).unwrap();
    gh.refuse_viewer.store(true, Ordering::SeqCst);

    run_until(&mut d, |_| {}, |d| stopped(d, "ACME-123").is_some());

    let failed = operation_failures(&env, "ACME-123");
    let (operation, error) = stopped(&d, "ACME-123").unwrap();
    assert_eq!(operation, RECONCILING);
    assert_eq!(
        d.issue("ACME-123").unwrap().unwrap().flow.resume(),
        Some(&Stage::Pushing),
        "it stopped publishing"
    );
    assert_eq!(
        counts_of(&failed, RECONCILING),
        [json!(1), json!(2)],
        "{failed:?}"
    );
    assert!(error.starts_with("git "), "{error}");
    assert!(filed_steps(&env, "ACME-123").contains(&"exception".to_owned()));
    assert!(no_github_unreachable_start(&env), "{:?}", env.events());

    // The account recorded for the token needs no request, so the lead starts on the stop.
    run_until(&mut d, |_| {}, |_| launched(&env, "-exception-ACME-123"));
}

// ---------------------------------------------------------------------------------------------
// The agent's own Git configuration names another person, as the owner's would on their machine.
#[test]
fn a_merge_an_agent_makes_in_its_step_carries_the_token_account() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = straight("ACME-123");
    script.insert(
        "implement@ACME-123".into(),
        json!([{"wait": true, "change": {"path": "src/ACME-123.ts", "content": "export\n"},
                "git": [["fetch", "-q", "origin", "develop"], ["merge", "-q", "--no-ff", "--no-edit", "FETCH_HEAD"]],
                "output": {"status": "completed", "taskName": "export", "changeSummary": "Merge at $SHA",
                           "testsAdded": [], "requiresTestReview": false, "newTestsPassed": true}}]),
    );
    env.script_agents(&Value::Object(script));
    let mut gh = always_passing(
        &env,
        BranchRules {
            required_checks: ["test".to_owned()].into(),
        },
    );
    env.origin.to_str().unwrap().clone_into(&mut gh.remote);
    let gh = Arc::new(gh);
    let mut d = daemon(
        &env,
        services(
            gh.clone(),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    let root = env.fake_bin.parent().unwrap().to_path_buf();
    run_until(
        &mut d,
        |_| {},
        |_| {
            env.records().iter().any(|r| {
                r["prompt"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("-implement-ACME-123")
            })
        },
    );
    let branch_head = git(
        &env.state().join("worktrees").join("ACME-123"),
        &["rev-parse", "HEAD"],
    );
    let person = commit_to_base_as_person(&env, "docs/NOTE.md");
    std::fs::write(root.join("release-ACME-123-implement"), "").unwrap();

    run_until(
        &mut d,
        |_| {},
        |d| d.issue("ACME-123").unwrap().unwrap().pushed_sha.is_some(),
    );

    // The agent's own merge, as its output names the head it left: the push that opens the
    // pull request would merge the base too, and its merge must not stand in for this one.
    let agents_merge = agents_head(&env, "implement-ACME-123");
    let pushed = d.issue("ACME-123").unwrap().unwrap().pushed_sha.unwrap();
    assert_eq!(
        git(&env.origin, &["rev-parse", &format!("{agents_merge}^1")]),
        branch_head,
        "the agent's merge does not start from the issue branch"
    );
    assert_eq!(
        git(&env.origin, &["rev-parse", &format!("{agents_merge}^2")]),
        person,
        "the agent's head is not its merge of the base"
    );
    git(
        &env.origin,
        &["merge-base", "--is-ancestor", &agents_merge, &pushed],
    );
    assert_eq!(
        git(&env.origin, &["log", "-1", IDENTITY, &agents_merge]),
        ACCOUNT_IN_BOTH_ROLES
    );

    // The same merge made without the account, from the same parents, has the same content.
    let baseline = merged_without_the_account(&env, &branch_head, &person);
    let tree = |repo: &Path, commit: &str| git(repo, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let parents = |repo: &Path, commit: &str| git(repo, &["log", "-1", "--format=%P", commit]);
    assert_eq!(tree(&baseline, "HEAD"), tree(&env.origin, &agents_merge));
    assert_eq!(
        parents(&baseline, "HEAD"),
        parents(&env.origin, &agents_merge)
    );
}

/// A clone of `origin` where `second` is merged into `first` as the fake agent merges, with a
/// configured identity and no identity variables: the merge as it was made before the account
/// was carried.
fn merged_without_the_account(env: &Env, first: &str, second: &str) -> PathBuf {
    let baseline = env.dir.path().join("baseline");
    git(
        env.dir.path(),
        &[
            "clone",
            "-q",
            env.origin.to_str().unwrap(),
            baseline.to_str().unwrap(),
        ],
    );
    git(&baseline, &["checkout", "-q", "--detach", first]);
    // Run under a factory launch, the test inherits that launch's identity variables, which
    // would outrank the configured identity.
    let merged = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=baseline",
            "-c",
            "user.email=baseline@example.com",
            "merge",
            "-q",
            "--no-ff",
            "--no-edit",
            second,
        ])
        .env_remove("GIT_AUTHOR_NAME")
        .env_remove("GIT_AUTHOR_EMAIL")
        .env_remove("GIT_COMMITTER_NAME")
        .env_remove("GIT_COMMITTER_EMAIL")
        .current_dir(&baseline)
        .output()
        .unwrap();
    assert!(
        merged.status.success(),
        "{}",
        String::from_utf8_lossy(&merged.stderr)
    );
    baseline
}

/// The head the agent of the item ending in `item` left, from the last word of its output's
/// `changeSummary` (the fake agent's `$SHA`).
fn agents_head(env: &Env, item: &str) -> String {
    let output = std::fs::read_dir(env.state().join("outputs"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_str().unwrap().ends_with(&format!("-{item}.json")))
        .unwrap_or_else(|| panic!("no output of {item}"));
    let output: Value = serde_json::from_str(&std::fs::read_to_string(output).unwrap()).unwrap();
    output["changeSummary"]
        .as_str()
        .unwrap()
        .rsplit(' ')
        .next()
        .unwrap()
        .to_owned()
}

/// Whether an agent launched for an item whose name ends in `item`.
fn launched(env: &Env, item: &str) -> bool {
    env.records()
        .iter()
        .any(|r| r["prompt"].as_str().unwrap_or_default().contains(item))
}

// =============================================================================================
// Commits an agent creates in its step carry the account recorded for the token in force.
//
// Only `GET /user` fails in these tests (`viewer_unreachable`, `refuse_viewer`); every other
// GitHub call answers. The all-calls `unreachable` would open a GitHub outage, which they observe
// as absent.
// =============================================================================================

/// `test-token`'s fingerprint, `printf %s test-token | shasum -a 256`.
const TEST_TOKEN_SHA256: &str = "4c5dc9b7708905f77f5e5d16316b5dfb425e68cb326dcd55a860e90a7707031e";

/// `other-token`'s fingerprint, `printf %s other-token | shasum -a 256`.
const OTHER_TOKEN_SHA256: &str = "6c67163bbed989f232b31acc4f04df54b31285bfc01bd022c735b71e041a4754";

/// The person with write access who asks for changes.
const REQUESTER: &str = "acme-dev";

/// The id `FakeGitHub` answers with unless a test sets another.
const FACTORY_BOT_ID: u64 = 12_345_678;

/// The four identity variables of a launch carrying the account `login` with `id`.
fn account_env(login: &str, id: u64) -> [(&'static str, String); 4] {
    let email = format!("{id}+{login}@users.noreply.github.com");
    [
        ("GIT_AUTHOR_NAME", login.to_owned()),
        ("GIT_AUTHOR_EMAIL", email.clone()),
        ("GIT_COMMITTER_NAME", login.to_owned()),
        ("GIT_COMMITTER_EMAIL", email),
    ]
}

/// The fake agent's record of the launch of the item whose name ends in `item`.
fn launch_record(env: &Env, item: &str) -> Value {
    env.records()
        .into_iter()
        .find(|r| r["prompt"].as_str().unwrap_or_default().contains(item))
        .unwrap_or_else(|| panic!("no launch of {item}"))
}

/// Asserts the launch of `item` carried the account `login` with `id` in both roles.
fn assert_carries(env: &Env, item: &str, login: &str, id: u64) {
    let record = launch_record(env, item);
    for (name, value) in account_env(login, id) {
        assert_eq!(record["env"][name], json!(value), "{name} of {item}");
    }
}

/// The record of the token with fingerprint `sha256`, as stored.
fn identity_record(env: &Env, sha256: &str) -> Option<Value> {
    let path = env.state().join(format!("github-identity/{sha256}.json"));
    let text = std::fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

/// How many times `GET /user` was called on `gh`, answered or not.
fn viewer_reads(gh: &FakeGitHub) -> usize {
    gh.calls().iter().filter(|c| *c == "viewer").count()
}

fn account_unread(env: &Env) -> Vec<Value> {
    env.events()
        .into_iter()
        .filter(|e| e["event"] == "github-account-unread")
        .collect()
}

/// Nothing paused and no outage was recorded: no halt file, no `service-unreachable` event and no
/// error going on.
fn assert_nothing_paused(env: &Env, d: &ovenspring_daemon::Daemon) {
    assert!(!d.halt_file().exists(), "the factory paused");
    assert!(
        env.events()
            .iter()
            .all(|e| e["event"] != "service-unreachable"),
        "{:?}",
        env.events()
    );
    let now: Value = serde_json::from_str(
        &std::fs::read_to_string(env.state().join("errors-now.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(now, json!([]), "errors going on");
    assert!(no_github_unreachable_start(env), "{:?}", env.events());
}

/// The name of the latest item filed for `issue`'s `step`.
fn filed_item(env: &Env, issue: &str, step: &str) -> Option<String> {
    env.events()
        .iter()
        .rev()
        .find(|e| e["event"] == "filed" && e["issue"] == issue && e["step"] == step)
        .map(|e| e["item"].as_str().unwrap().to_owned())
}

/// The launch starts `launches.jsonl` holds, as the `item` each started.
fn launch_starts(env: &Env) -> Vec<String> {
    std::fs::read_to_string(env.state().join("launches.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .filter(|l| l.get("pid").is_some())
        .map(|l| l["item"].as_str().unwrap().to_owned())
        .collect()
}

/// Whether `launches.jsonl` holds a start of `item`.
fn launch_started(env: &Env, item: &str) -> bool {
    launch_starts(env).iter().any(|started| started == item)
}

/// A daemon over `env`'s state with `gh`, as `ovenspring daemon` builds one at start.
fn started(env: &Env, gh: &Arc<FakeGitHub>) -> ovenspring_daemon::Daemon {
    let mut d = daemon(
        env,
        services(
            gh.clone(),
            Arc::new(RecordingChannel::default()),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.recover().unwrap();
    d
}

/// Writes the file the fake agent waits for before running `issue`'s `step`.
fn release(env: &Env, issue: &str, step: &str) {
    let root = env.fake_bin.parent().unwrap();
    std::fs::write(root.join(format!("release-{issue}-{step}")), "").unwrap();
}

/// `keys` each run to an open pull request that waits for an approval, with the first GitHub poll
/// recording `factory-bot` for `test-token`. ACME-123's review response waits to be released,
/// then merges the base as AC-1's agent does, and its check finds the request resolved;
/// ACME-124's lead hangs.
fn open_pull_requests(env: &Env, keys: &[&str]) -> (ovenspring_daemon::Daemon, Arc<FakeGitHub>) {
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = serde_json::Map::new();
    for key in keys {
        script.extend(straight(key));
    }
    script.insert(
        "review-response@ACME-123".into(),
        json!([{"wait": true,
                "git": [["fetch", "-q", "origin", "develop"], ["merge", "-q", "--no-ff", "--no-edit", "FETCH_HEAD"]],
                "output": {"status": "completed", "taskName": "base", "changeSummary": "Merge at $SHA",
                           "requiresTestReview": false,
                           "dispositions": [{"id": "$COMMENT_1", "disposition": "apply", "reason": "the owner asks for the base"}]}}]),
    );
    script.insert(
        "code-review@ACME-123".into(),
        json!([code_pass(), {"output": {"verdict": "pass", "findings": [], "prior_feedback_reconciliation": [
            {"id": "$COMMENT_1", "prior_disposition": "apply", "status": "resolved", "evidence": "the base is merged"}]},
            "verdict": "pass"}]),
    );
    script.insert("exception@ACME-124".into(), json!([{"hang": true}]));
    env.script_agents(&Value::Object(script));
    let mut gh = always_passing(
        env,
        BranchRules {
            required_checks: ["test".to_owned()].into(),
        },
    );
    gh.approvals_required = 1;
    gh.permissions.insert(REQUESTER.into(), Permission::Write);
    let gh = Arc::new(gh);
    let mut d = started(env, &gh);
    for key in keys {
        d.begin_issue(&support::new_issue(key, "Export", vec![]))
            .unwrap();
    }
    run_until(
        &mut d,
        |_| {},
        |d| keys.iter().all(|k| stage(d, k) == Stage::WaitingReview),
    );
    assert_eq!(
        identity_record(env, TEST_TOKEN_SHA256),
        Some(json!({"login": "factory-bot", "id": FACTORY_BOT_ID}))
    );
    (d, gh)
}

fn pull_of(d: &ovenspring_daemon::Daemon, key: &str) -> u64 {
    d.issue(key).unwrap().unwrap().flow.pr.unwrap()
}

/// The owner asks for changes on `key`'s pull request: to bring the base in.
fn ask_for_the_base(d: &ovenspring_daemon::Daemon, gh: &FakeGitHub, key: &str) {
    gh.request_changes(
        pull_of(d, key),
        &ChangeRequest {
            author: REQUESTER,
            body: "Merge the base into this branch.",
            lines: &[],
        },
    );
}

// ---------------------------------------------------------------------------------------------
#[test]
fn a_restart_while_the_account_cannot_be_read_launches_with_the_recorded_account_and_pauses_nothing()
 {
    let env = Env::new();
    let (d, gh) = open_pull_requests(&env, &["ACME-123", "ACME-124"]);
    let first_push = d.issue("ACME-123").unwrap().unwrap().pushed_sha.unwrap();
    let closed = pull_of(&d, "ACME-124");
    gh.viewer_unreachable.store(true, Ordering::SeqCst);
    drop(d);
    let reads_before_the_restart = viewer_reads(&gh);
    let mut d = started(&env, &gh);
    ask_for_the_base(&d, &gh, "ACME-123");
    gh.close_as_owner(closed);
    run_until(
        &mut d,
        |_| {},
        |_| launched(&env, "-review-response-ACME-123"),
    );
    assert_eq!(
        viewer_reads(&gh),
        reads_before_the_restart,
        "GET /user was called between the restart and the launch: {:?}",
        gh.calls()
    );
    let person = commit_to_base_as_person(&env, "docs/NOTE.md");
    release(&env, "ACME-123", "review-response");
    run_until(
        &mut d,
        |_| {},
        |d| {
            d.issue("ACME-123").unwrap().unwrap().pushed_sha.as_deref() != Some(first_push.as_str())
                && launched(&env, "-exception-ACME-124")
        },
    );

    assert_carries(
        &env,
        "-review-response-ACME-123",
        "factory-bot",
        FACTORY_BOT_ID,
    );
    let agents_merge = agents_head(&env, "review-response-ACME-123");
    let pushed = d.issue("ACME-123").unwrap().unwrap().pushed_sha.unwrap();
    assert_eq!(
        git(&env.origin, &["rev-parse", &format!("{agents_merge}^2")]),
        person,
        "the agent's head is not its merge of the base"
    );
    git(
        &env.origin,
        &["merge-base", "--is-ancestor", &agents_merge, &pushed],
    );
    assert_eq!(
        git(&env.origin, &["log", "-1", IDENTITY, &agents_merge]),
        ACCOUNT_IN_BOTH_ROLES
    );
    assert!(gh.viewer_unreachable.load(Ordering::SeqCst));
    assert_nothing_paused(&env, &d);
}

// ---------------------------------------------------------------------------------------------
/// A step of an issue launched without a GitHub connection would commit as the owner, and the
/// issue's next push after reconnecting would publish it: the step waits for the connection.
#[test]
fn an_issues_step_waits_for_github_after_a_restart_without_it_and_then_carries_the_account() {
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = straight("ACME-123");
    let mut run = script["requirements@ACME-123"][0].clone();
    run["wait"] = json!(true);
    script.insert("requirements@ACME-123".into(), json!([run.clone(), run]));
    env.script_agents(&Value::Object(script));
    let gh = Arc::new(always_passing(&env, BranchRules::default()));
    let mut d = started(&env, &gh);
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(&mut d, |_| {}, |_| launched(&env, "-requirements-ACME-123"));
    drop(d);

    let mut d = daemon(
        &env,
        ovenspring_daemon::Services {
            github: None,
            channel: Some(Arc::new(RecordingChannel::default())),
            tracker: Some(support::linear(Arc::new(RecordingTracker::default()))),
            secrets: Vec::new(),
        },
    );
    d.recover().unwrap();
    let item = filed_item(&env, "ACME-123", "requirements").unwrap();
    for _ in 0..5 {
        d.tick().unwrap();
    }
    assert_eq!(
        launch_starts(&env).iter().filter(|i| **i == item).count(),
        1,
        "a step of ACME-123 launched without GitHub"
    );

    d.replace_services(services(
        gh,
        Arc::new(RecordingChannel::default()),
        Arc::new(RecordingTracker::default()),
    ));
    run_until(
        &mut d,
        |_| {},
        |_| {
            env.records()
                .iter()
                .filter(|r| {
                    r["prompt"]
                        .as_str()
                        .unwrap_or_default()
                        .contains("-requirements-ACME-123")
                })
                .count()
                == 2
        },
    );
    let relaunch = env
        .records()
        .into_iter()
        .rev()
        .find(|r| {
            r["prompt"]
                .as_str()
                .unwrap_or_default()
                .contains("-requirements-ACME-123")
        })
        .unwrap();
    for (name, value) in account_env("factory-bot", FACTORY_BOT_ID) {
        assert_eq!(relaunch["env"][name], json!(value), "{name}");
    }
}

// ---------------------------------------------------------------------------------------------
#[test]
fn replaced_services_launch_with_the_account_recorded_for_the_token_in_force() {
    const OTHER_BOT_ID: u64 = 87_654_321;
    let env = Env::new();
    env.configure(CONFIG);
    env.add_branch("develop");
    let mut script = straight("ACME-123");
    for step in ["requirements", "implement"] {
        let key = format!("{step}@ACME-123");
        let mut run = script[&key][0].clone();
        run["wait"] = json!(true);
        script.insert(key, json!([run]));
    }
    env.script_agents(&Value::Object(script));
    let github = |token: &str, login: &str, id: u64| {
        let mut gh = always_passing(
            &env,
            BranchRules {
                required_checks: ["test".to_owned()].into(),
            },
        );
        token.clone_into(&mut gh.token);
        login.clone_into(&mut gh.viewer);
        gh.viewer_id = id;
        Arc::new(gh)
    };
    let mut d = started(&env, &github("test-token", "factory-bot", FACTORY_BOT_ID));
    d.begin_issue(&support::new_issue("ACME-123", "Export", vec![]))
        .unwrap();
    run_until(&mut d, |_| {}, |_| launched(&env, "-requirements-ACME-123"));
    assert_carries(
        &env,
        "-requirements-ACME-123",
        "factory-bot",
        FACTORY_BOT_ID,
    );

    // The same token, whose account GitHub now refuses to read.
    let same_token = github("test-token", "other-bot", OTHER_BOT_ID);
    same_token.refuse_viewer.store(true, Ordering::SeqCst);
    d.replace_services(services(
        same_token.clone(),
        Arc::new(RecordingChannel::default()),
        Arc::new(RecordingTracker::default()),
    ));
    release(&env, "ACME-123", "requirements");
    run_until(&mut d, |_| {}, |_| launched(&env, "-implement-ACME-123"));

    assert_carries(&env, "-implement-ACME-123", "factory-bot", FACTORY_BOT_ID);
    assert_eq!(viewer_reads(&same_token), 0, "{:?}", same_token.calls());

    // Another token, whose account GitHub reads.
    let other_token = github("other-token", "other-bot", OTHER_BOT_ID);
    d.replace_services(services(
        other_token,
        Arc::new(RecordingChannel::default()),
        Arc::new(RecordingTracker::default()),
    ));
    release(&env, "ACME-123", "implement");
    run_until(&mut d, |_| {}, |_| launched(&env, "-quality-ACME-123"));

    assert_carries(&env, "-quality-ACME-123", "other-bot", OTHER_BOT_ID);
    assert_eq!(
        identity_record(&env, OTHER_TOKEN_SHA256),
        Some(json!({"login": "other-bot", "id": OTHER_BOT_ID}))
    );
}

// ---------------------------------------------------------------------------------------------
#[test]
fn a_refused_account_read_holds_launches_while_pull_requests_are_still_observed() {
    let env = Env::new();
    let (d, gh) = open_pull_requests(&env, &["ACME-123", "ACME-124"]);
    let closed = pull_of(&d, "ACME-124");
    drop(d);
    std::fs::remove_dir_all(env.state().join("github-identity")).unwrap();
    gh.refuse_viewer.store(true, Ordering::SeqCst);
    let reads_before_the_refusal = viewer_reads(&gh);
    let starts_before_the_refusal = launch_starts(&env);
    let mut d = started(&env, &gh);
    ask_for_the_base(&d, &gh, "ACME-123");
    run_until(
        &mut d,
        |_| {},
        |_| {
            account_unread(&env).len() >= 2
                && filed_item(&env, "ACME-123", "review-response").is_some()
        },
    );
    let held = filed_item(&env, "ACME-123", "review-response").unwrap();
    let unread_before_the_close = account_unread(&env).len();

    gh.close_as_owner(closed);
    run_until(
        &mut d,
        |_| {},
        |d| {
            stage(d, "ACME-124")
                == Stage::Exception {
                    cause: Cause::PullClosed,
                    resume: None,
                }
        },
    );

    let unread = account_unread(&env);
    assert!(unread.len() > unread_before_the_close, "{unread:?}");
    assert_eq!(
        unread.len(),
        viewer_reads(&gh) - reads_before_the_refusal,
        "each refused read records one event: {unread:?}"
    );
    assert!(
        unread
            .iter()
            .all(|e| e["error"].as_str().is_some_and(|s| s.contains("401"))),
        "{unread:?}"
    );
    assert_nothing_paused(&env, &d);
    assert_eq!(
        launch_starts(&env),
        starts_before_the_refusal,
        "a step launched while the account was unread"
    );
    assert!(!launched(&env, &held));
    let item =
        std::fs::read_to_string(env.state().join(format!("board/active/{held}.md"))).unwrap();
    assert!(item.contains("\nstatus: open\n"), "{item}");

    // The held step launches on the pass that records the account.
    gh.refuse_viewer.store(false, Ordering::SeqCst);
    run_until(
        &mut d,
        |_| {
            assert_eq!(
                launch_started(&env, &held),
                identity_record(&env, TEST_TOKEN_SHA256).is_some(),
                "{held} must start on the pass that records the account, not before or after"
            );
        },
        |_| launch_started(&env, &held),
    );
    assert_eq!(
        identity_record(&env, TEST_TOKEN_SHA256),
        Some(json!({"login": "factory-bot", "id": FACTORY_BOT_ID}))
    );
    run_until(&mut d, |_| {}, |_| launched(&env, &held));
    assert_carries(&env, &held, "factory-bot", FACTORY_BOT_ID);
}

// ---------------------------------------------------------------------------------------------
#[test]
fn a_record_written_for_another_token_leaves_the_account_of_the_token_in_force() {
    let env = Env::new();
    let (mut d, gh) = open_pull_requests(&env, &["ACME-123"]);
    gh.viewer_unreachable.store(true, Ordering::SeqCst);
    TokenAccount::new(
        GitRemote {
            url: &gh.remote,
            token: "other-token",
        },
        &Account {
            login: "other-bot".into(),
            id: 87_654_321,
        },
    )
    .record(d.store())
    .unwrap();
    let reads_before = viewer_reads(&gh);

    ask_for_the_base(&d, &gh, "ACME-123");
    run_until(
        &mut d,
        |_| {},
        |_| launched(&env, "-review-response-ACME-123"),
    );

    assert_carries(
        &env,
        "-review-response-ACME-123",
        "factory-bot",
        FACTORY_BOT_ID,
    );
    assert_eq!(viewer_reads(&gh), reads_before, "{:?}", gh.calls());
    assert_eq!(account_unread(&env), Vec::<Value>::new());
    assert_eq!(
        identity_record(&env, TEST_TOKEN_SHA256),
        Some(json!({"login": "factory-bot", "id": FACTORY_BOT_ID}))
    );
}
