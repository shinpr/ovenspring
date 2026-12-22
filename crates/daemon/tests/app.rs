//! The product started from an issue's worktree, on the issue's first port with the issue's own data
//! directory: its reuse, its failures and its stop.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        reason = "tests fail loudly"
    )
)]

use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

use ovenspring_core::config::AppConfig;
use ovenspring_daemon::app::{APP_PORTS, App, AppError, PortPool};
use ovenspring_daemon::issues::IssueRecord;
use ovenspring_store::Store;

const WAIT: Duration = Duration::from_secs(20);

/// The CLI tests' HTTP server, which listens without first looking up its host's name, and exits
/// once the test process whose pid it is given is gone.
const SERVE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../cli/tests/support/serve");

/// A server that answers `/health` with 200 and writes the data directory it was given to a file
/// there, so the test sees which environment each app received.
fn server_config() -> AppConfig {
    AppConfig {
        setup: Some("echo setup >> \"$OVENSPRING_DATA_DIR/setup.log\"".into()),
        start: Some(format!(
            r#"echo "$OVENSPRING_DATA_DIR" > "$OVENSPRING_DATA_DIR/started"; exec python3 "{SERVE}" "$PORT" "$OVENSPRING_DATA_DIR" {}"#,
            std::process::id()
        )),
        ready: Some("http://127.0.0.1:$PORT/started".into()),
        ..AppConfig::default()
    }
}

/// Stops the app when the test ends, passed or failed, so no server outlives it.
struct Stopping<'a>(&'a App<'a>);

impl Drop for Stopping<'_> {
    fn drop(&mut self) {
        let _ = self.0.stop();
    }
}

fn answers(port: u16) -> bool {
    TcpStream::connect(("127.0.0.1", port)).is_ok()
}

/// A worktree of `issue`, whose working record holds a port reserved as its start reserves it.
fn worktree(state: &Path, issue: &str) -> std::path::PathBuf {
    let store = Store::open(state).unwrap();
    let path = format!("issues/{issue}.json");
    let pool = PortPool::account().unwrap();
    let claims = pool.lock().unwrap();
    let mut record = IssueRecord::new(issue, "Export", vec![], "20261101-090000");
    let owner = state.canonicalize().unwrap().join(&path);
    record.ports = claims.reserve(&owner, 1).unwrap();
    store.write_record(&path, &record).unwrap();
    let w = store.worktree(issue);
    fs::create_dir_all(&w).unwrap();
    w
}

#[test]
fn starting_a_running_app_again_keeps_its_port_and_runs_setup_once() {
    let state = tempfile::tempdir().unwrap();
    let config = server_config();
    let tree = worktree(state.path(), "ACME-1");
    let app = App {
        state: state.path(),
        issue: "ACME-1",
        worktree: &tree,
        config: &config,
    };
    let _stop = Stopping(&app);
    let port = app.start(WAIT).unwrap();

    assert_eq!(app.start(WAIT).unwrap(), port);
    assert_eq!(
        fs::read_to_string(app.data_dir().join("setup.log")).unwrap(),
        "setup\n"
    );
}

#[test]
fn an_apps_port_is_never_one_the_system_hands_out_for_port_0() {
    let handed_out: Vec<TcpListener> = (0..100)
        .map(|_| TcpListener::bind(("127.0.0.1", 0)).unwrap())
        .collect();
    let lowest = handed_out
        .iter()
        .map(|l| l.local_addr().unwrap().port())
        .min()
        .unwrap();

    assert!(
        *APP_PORTS.end() < lowest,
        "{APP_PORTS:?} reaches the ports handed out from {lowest}"
    );
}

#[test]
fn a_command_run_against_an_app_gets_its_port_and_data_directory() {
    let state = tempfile::tempdir().unwrap();
    let config = server_config();
    let tree = worktree(state.path(), "ACME-1");
    let app = App {
        state: state.path(),
        issue: "ACME-1",
        worktree: &tree,
        config: &config,
    };
    let _stop = Stopping(&app);
    let port = app.start(WAIT).unwrap();
    let out = app.data_dir().join("env.txt");

    let status = app
        .prepare_command(
            &[
                "sh".into(),
                "-c".into(),
                format!("echo \"$PORT $OVENSPRING_DATA_DIR\" > {}", out.display()),
            ],
            WAIT,
        )
        .unwrap()
        .status()
        .unwrap();

    assert!(status.success());
    assert_eq!(
        fs::read_to_string(&out).unwrap().trim(),
        format!("{port} {}", app.data_dir().display())
    );
}

#[test]
fn a_stopped_app_no_longer_answers_and_has_nothing_left_to_stop() {
    let state = tempfile::tempdir().unwrap();
    let config = server_config();
    let tree = worktree(state.path(), "ACME-1");
    let app = App {
        state: state.path(),
        issue: "ACME-1",
        worktree: &tree,
        config: &config,
    };
    let _stop = Stopping(&app);
    let port = app.start(WAIT).unwrap();

    assert!(app.stop().unwrap());

    assert!(!answers(port));
    assert!(!app.stop().unwrap());
}

#[test]
fn an_app_that_exits_before_it_is_ready_reports_its_log() {
    let state = tempfile::tempdir().unwrap();
    let worktree = worktree(state.path(), "ACME-3");
    let config = AppConfig {
        setup: None,
        start: Some("echo 'cannot find module next' >&2; exit 1".into()),
        ready: None,
        ..AppConfig::default()
    };
    let app = App {
        state: state.path(),
        issue: "ACME-3",
        worktree: &worktree,
        config: &config,
    };
    match app.start(WAIT) {
        Err(AppError::Exited { tail }) => {
            assert!(tail.contains("cannot find module next"), "{tail}");
        }
        other => panic!("expected Exited, got {other:?}"),
    }
}

#[test]
fn a_failing_setup_stops_before_the_app_starts() {
    let state = tempfile::tempdir().unwrap();
    let worktree = worktree(state.path(), "ACME-4");
    let config = AppConfig {
        setup: Some("echo 'lockfile out of date'; exit 3".into()),
        start: Some("touch \"$OVENSPRING_DATA_DIR/started\"; sleep 30".into()),
        ready: None,
        ..AppConfig::default()
    };
    let app = App {
        state: state.path(),
        issue: "ACME-4",
        worktree: &worktree,
        config: &config,
    };
    match app.start(WAIT) {
        Err(AppError::Setup { tail, .. }) => assert!(tail.contains("lockfile out of date")),
        other => panic!("expected Setup, got {other:?}"),
    }
    assert!(!app.data_dir().join("started").exists());
}

#[test]
fn a_start_whose_pid_cannot_be_recorded_runs_nothing_and_the_next_one_succeeds() {
    let state = tempfile::tempdir().unwrap();
    let tree = worktree(state.path(), "ACME-5");
    let served = server_config();
    let app = App {
        state: state.path(),
        issue: "ACME-5",
        worktree: &tree,
        config: &served,
    };
    let in_the_way = state.path().join("apps/ACME-5/app.pid");
    let config = AppConfig {
        setup: Some(format!("mkdir '{}'", in_the_way.display())),
        ..server_config()
    };
    let blocked = App {
        config: &config,
        ..app
    };
    let _stop = Stopping(&app);

    let failed = blocked.start(WAIT);

    assert!(
        matches!(&failed, Err(AppError::Exited { tail }) if tail.contains("app.pid")),
        "{failed:?}"
    );
    assert!(!app.data_dir().join("started").exists(), "no product ran");
    assert!(!app.stop().unwrap(), "nothing is left to stop");

    fs::remove_dir(&in_the_way).unwrap();
    let port = app.start(WAIT).unwrap();

    assert!(answers(port));
    assert!(app.stop().unwrap());
    assert!(!answers(port));
}
