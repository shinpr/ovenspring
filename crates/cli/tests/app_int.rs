//! `ovenspring app run` (an agent's command in its worktree -> the issue's app on its port ->
//! the command's result).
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
use std::path::Path;

use ovenspring_core::item::Status;
use ovenspring_store::Store;
use support::Env;

fn app() -> String {
    let start = support::serve("\"$OVENSPRING_DATA_DIR\"");
    format!(
        "\n[app]\nstart = {}\nready = \"http://127.0.0.1:$PORT/\"\n",
        serde_json::to_string(&start).unwrap()
    )
}

/// Fetches `/` from the app on `$PORT` and prints the status.
const PROBE: &str = "import os, urllib.request; print(urllib.request.urlopen('http://127.0.0.1:' + os.environ['PORT'] + '/').status)";

fn file_item(store: &Store, name: &str, issue: &str) {
    let mut item = support::item(store, name, Step::Implement, Some(issue));
    item.front.status = Status::Doing;
    store.file_item(name, &item).unwrap();
}

fn in_worktree(
    env: &Env,
    worktree: &Path,
    launch: Option<&str>,
    args: &[&str],
) -> std::process::Output {
    let mut cmd = env.ovenspring(args);
    cmd.current_dir(worktree.join("src"));
    match launch {
        Some(l) => cmd.env(ovenspring_store::LAUNCH_ENV, l),
        None => cmd.env_remove(ovenspring_store::LAUNCH_ENV),
    };
    cmd.output().unwrap()
}

#[test]
fn an_agent_runs_its_check_against_its_own_issues_app() {
    let env = Env::new();
    env.configure("");
    let config = env.repo.join(".ovenspring/config.toml");
    let text = std::fs::read_to_string(&config)
        .unwrap()
        .replace("[app]\nnothing_to_run = true\n", "");
    std::fs::write(&config, format!("{text}\n{}", app())).unwrap();
    let state = env.state();
    let store = Store::open(&state).unwrap();
    let worktree =
        ovenspring_daemon::worktree::ensure(&env.repo, &store, "ACME-1", "main").unwrap();
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    file_item(&store, "20261121-120000-implement-ACME-1", "ACME-1");
    file_item(&store, "20261121-120000-implement-ACME-2", "ACME-2");

    let out = in_worktree(
        &env,
        &worktree,
        Some("20261121-120000-implement-ACME-1"),
        &["app", "run", "--", "python3", "-c", PROBE],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "200");

    let out = in_worktree(
        &env,
        &worktree,
        Some("20261121-120000-implement-ACME-1"),
        &["app", "run", "--", "sh", "-c", "exit 7"],
    );
    assert_eq!(out.status.code(), Some(7), "the command's own exit status");
    let pid = app_pid(&env);
    assert!(ovenspring_daemon::app::alive(pid));

    drop(env);

    assert!(
        support::wait_until(10, || !ovenspring_daemon::app::alive(pid)),
        "the app outlived its test"
    );
}

#[test]
fn only_a_launch_of_the_issue_runs_its_app() {
    let env = Env::new();
    env.configure(&app());
    let state = env.state();
    let store = Store::open(&state).unwrap();
    let worktree =
        ovenspring_daemon::worktree::ensure(&env.repo, &store, "ACME-1", "main").unwrap();
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    file_item(&store, "20261121-120000-implement-ACME-2", "ACME-2");

    for (launch, says) in [
        (None, "is for factory launches"),
        (
            Some("20261121-120000-implement-ACME-2"),
            "is not an item of ACME-1",
        ),
        (
            Some("20261121-120000-implement-ACME-9"),
            "not an active item",
        ),
    ] {
        let out = in_worktree(&env, &worktree, launch, &["app", "run", "--", "true"]);
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(says), "{err}");
    }
    assert!(
        !state.join("apps/ACME-1/app.pid").exists(),
        "no app was started"
    );
}

#[test]
fn the_daemons_stop_ends_the_apps_it_started() {
    let env = Env::new();
    let pid = started_app(&env);
    assert!(ovenspring_daemon::app::alive(pid));
    let mut d = support::daemon(
        &env,
        support::services(
            std::sync::Arc::new(support::scripts::always_passing(
                &env,
                support::scripts::requiring_test(),
            )),
            std::sync::Arc::new(support::recording::RecordingChannel::default()),
            std::sync::Arc::new(support::recording::RecordingTracker::default()),
        ),
    );

    d.stop_launches();

    assert!(support::wait_until(15, || !ovenspring_daemon::app::alive(
        pid
    )));
    assert!(!env.state().join("apps/ACME-1/app.pid").exists());
}

/// Where the interrupted run of the test below keeps its environment.
const ROOT: &str = "APP_INT_ROOT";

#[test]
fn an_app_started_by_an_interrupted_test_ends_once_that_test_is_gone() {
    const TEST: &str = "an_app_started_by_an_interrupted_test_ends_once_that_test_is_gone";
    if let Ok(root) = std::env::var(ROOT) {
        let env = Env::reopen(Path::new(&root));
        started_app(&env);
        std::fs::write(env.dir.path().join("app-up"), "").unwrap();
        // The outer run interrupts this one long before the sleep ends.
        std::thread::sleep(std::time::Duration::from_secs(120));
        return;
    }
    let env = Env::new();
    let run = support::Rerun::start(
        TEST,
        &[(ROOT, env.dir.path())],
        &env.dir.path().join("app-up"),
    );
    let pid = app_pid(&env);
    assert!(ovenspring_daemon::app::alive(pid));

    run.interrupt();

    assert!(
        support::wait_until(10, || !ovenspring_daemon::app::alive(pid)),
        "the app outlived its interrupted test"
    );
}

/// Starts ACME-1's app, the `support::serve` one, through `ovenspring app run` as an agent of the
/// issue does, and returns its pid.
fn started_app(env: &Env) -> u32 {
    env.configure(&app());
    let store = Store::open(env.state()).unwrap();
    let worktree =
        ovenspring_daemon::worktree::ensure(&env.repo, &store, "ACME-1", "main").unwrap();
    std::fs::create_dir_all(worktree.join("src")).unwrap();
    file_item(&store, "20261121-120000-implement-ACME-1", "ACME-1");
    let out = in_worktree(
        env,
        &worktree,
        Some("20261121-120000-implement-ACME-1"),
        &["app", "run", "--", "true"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    app_pid(env)
}

/// The pid ACME-1's app was recorded with when it started.
fn app_pid(env: &Env) -> u32 {
    std::fs::read_to_string(env.state().join("apps/ACME-1/app.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}
