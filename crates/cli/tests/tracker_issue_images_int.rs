//! Tracker issue images reach the agents: the daemon's intake pass stores each tracker upload an
//! issue shows under `sources/issues/<key>/` and references it from the snapshot after the body
//! holding it (`docs/design/tracker-issue-images-design.md`).
//!
//! The tracker is `RecordingTracker`, serving image bytes or a refusal per upload link and
//! answering `None` for a link it does not list, as an adapter does for a link off its upload
//! host. Expected snapshots are literal strings; expected files are the fixture's bytes.
#![cfg_attr(
    test,
    allow(
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "Integration tests use concise assertions; production paths remain strict."
    )
)]

mod support;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ovenspring_integrations::http::{HttpError, Method, Request, Response, Transport};
use ovenspring_integrations::tracker::linear::Linear;
use ovenspring_integrations::tracker::{TrackerComment, TrackerIssue};
use support::recording::{RecordingChannel, RecordingTracker};
use support::{Env, daemon};

const KIWI: &[u8] = include_bytes!("fixtures/images/kiwi.png");
/// A PNG other than `KIWI`, so a file holding the wrong download shows.
const DOT: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01";
const KEY: &str = "GH-7";
const A: &str = "https://github.com/user-attachments/assets/A";
const B: &str = "https://github.com/user-attachments/assets/B";
const C: &str = "https://github.com/user-attachments/assets/C";
const D: &str = "https://github.com/user-attachments/assets/D";
const E: &str = "https://github.com/user-attachments/assets/E";
const DESCRIPTION: &str = "It crashes here:\n<img width=\"300\" alt=\"x\" src=\"https://github.com/user-attachments/assets/A\" />\nOur logo: ![logo](https://example.com/logo.png)";
const COMMENT: &str = "Same on mobile ![shot](https://github.com/user-attachments/assets/B)";

fn issue(body: &str, comments: &[&str]) -> TrackerIssue {
    TrackerIssue {
        key: KEY.into(),
        title: "Checkout crashes".into(),
        body: body.into(),
        url: "https://github.com/acme/storefront/issues/7".into(),
        state: "open".into(),
        comments: comments
            .iter()
            .map(|body| TrackerComment {
                author: "dana".into(),
                body: (*body).into(),
            })
            .collect(),
        ..TrackerIssue::default()
    }
}

fn services(tracker: &Arc<RecordingTracker>) -> ovenspring_daemon::Services {
    ovenspring_daemon::Services {
        github: None,
        channel: Some(Arc::new(RecordingChannel::default())),
        tracker: Some(ovenspring_daemon::ConnectedTracker {
            kind: ovenspring_core::config::TrackerKind::Github,
            client: tracker.clone(),
        }),
        secrets: Vec::new(),
    }
}

/// A daemon without a filter whose tracker reports `issue`.
fn connected(env: &Env, issue: TrackerIssue) -> (ovenspring_daemon::Daemon, Arc<RecordingTracker>) {
    env.configure("");
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![issue];
    (daemon(env, services(&tracker)), tracker)
}

/// The path of each `![image](<path>)` reference in `snapshot`, in order.
fn references(snapshot: &str) -> Vec<PathBuf> {
    snapshot
        .lines()
        .filter_map(|line| line.strip_prefix("![image](<")?.strip_suffix(">)"))
        .map(PathBuf::from)
        .collect()
}

/// A reference line for `path`, as the snapshot writes it.
fn reference(path: &Path) -> String {
    format!("![image](<{}>)", path.display())
}

/// Each image the snapshot of `KEY` references, after checking it is stored in the issue's folder.
fn referenced(env: &Env) -> Vec<PathBuf> {
    let paths = references(&read_snapshot(env));
    for path in &paths {
        assert_eq!(path.parent(), Some(images_dir(env).as_path()));
    }
    paths
}

fn images_dir(env: &Env) -> PathBuf {
    env.state().join(format!("sources/issues/{KEY}"))
}

fn snapshot(env: &Env) -> PathBuf {
    env.state().join(format!("sources/issues/{KEY}.md"))
}

fn read_snapshot(env: &Env) -> String {
    std::fs::read_to_string(snapshot(env)).unwrap()
}

fn stored_names(env: &Env) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(images_dir(env))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Each `tracker-image-error` event as logged, without the time and sprint every event carries.
fn image_errors(env: &Env) -> Vec<serde_json::Value> {
    env.events()
        .into_iter()
        .filter(|event| event["event"] == "tracker-image-error")
        .map(|mut event| {
            let fields = event.as_object_mut().unwrap();
            fields.remove("at");
            fields.remove("sprint");
            event
        })
        .collect()
}

/// The snapshot of the issue with `DESCRIPTION` and `COMMENT`, `labels` the line it shows them on,
/// referencing `a` after the description and `b` after the comment.
fn expected_with_images(description: &str, labels: &str, a: &Path, b: &Path) -> String {
    format!(
        "# GH-7: Checkout crashes\n\n- URL: https://github.com/acme/storefront/issues/7\n- State: open\n{labels}\n\
         ## Description\n\n{description}\n\n{a}\n\n## Comments\n\n### dana\n\n{COMMENT}\n\n{b}\n",
        a = reference(a),
        b = reference(b),
    )
}

#[test]
fn a_github_issues_images_are_stored_and_referenced_after_the_body_holding_them() {
    let env = Env::new();
    let (mut daemon, tracker) = connected(&env, issue(DESCRIPTION, &[COMMENT]));
    tracker.serve_image(A, Ok(KIWI.to_vec()));
    tracker.serve_image(B, Ok(DOT.to_vec()));

    daemon.tick().unwrap();

    let [a, b] = referenced(&env).try_into().unwrap();
    assert_eq!(stored_names(&env).len(), 2);
    assert_eq!(std::fs::read(&a).unwrap(), KIWI);
    assert_eq!(std::fs::read(&b).unwrap(), DOT);
    assert_eq!(
        read_snapshot(&env),
        expected_with_images(DESCRIPTION, "", &a, &b)
    );
    assert_eq!(tracker.image_requests(), [A, B]);
}

/// Linear for the daemon: the open-issues query answered with one issue whose description, when
/// the query selects it, is `LINEAR_DESCRIPTION`, the upload `LINEAR_UPLOAD` answered with `KIWI_JPEG`, and anything else
/// with 500; every request is kept.
#[derive(Clone, Default)]
struct LinearHost(Arc<Mutex<Vec<Request>>>);

const LINEAR_API: &str = "https://linear.test/graphql";
const LINEAR_KEY: &str = "lin_api_fixture0001";
const LINEAR_UPLOAD: &str = "https://uploads.linear.app/9f2c/4e1a/shot";
const LINEAR_DESCRIPTION: &str = "Checkout fails:\n![x](https://uploads.linear.app/9f2c/4e1a/shot)";
const KIWI_JPEG: &[u8] = include_bytes!("fixtures/images/kiwi.jpg");

impl Transport for LinearHost {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        self.0.lock().unwrap().push(request.clone());
        let query = request
            .body
            .as_ref()
            .and_then(|body| body["query"].as_str())
            .filter(|query| request.url == LINEAR_API && query.contains("OpenIssues"));
        let (status, body) = if let Some(query) = query {
            let mut node = serde_json::json!({
                "identifier": "ACME-1", "title": "Checkout fails",
                "url": "https://linear.app/acme/issue/ACME-1",
                "creator": null, "state": {"name": "Todo"}, "assignee": null,
                "labels": {"nodes": []}, "comments": {"nodes": []},
                "inverseRelations": {"nodes": []}, "children": {"nodes": []}
            });
            // As Linear does, the description is answered only when the query selects it.
            if query.split_whitespace().any(|field| field == "description") {
                node["description"] = LINEAR_DESCRIPTION.into();
            }
            let page = serde_json::json!({"data": {"issues": {
                "nodes": [node],
                "pageInfo": {"hasNextPage": false, "endCursor": null}
            }}});
            (200, page.to_string().into_bytes())
        } else if request.method == Method::Get && request.url == LINEAR_UPLOAD {
            (200, KIWI_JPEG.to_vec())
        } else {
            (500, Vec::new())
        };
        Ok(Response {
            status,
            headers: Vec::new(),
            body,
        })
    }
}

#[test]
fn a_linear_issues_image_is_downloaded_with_the_key_and_stored_as_jpeg() {
    let env = Env::new();
    env.configure("");
    let host = LinearHost::default();
    let linear = Linear::with_api(host.clone(), LINEAR_API, LINEAR_KEY.into(), "ACME".into());
    let mut daemon = daemon(
        &env,
        ovenspring_daemon::Services {
            github: None,
            channel: Some(Arc::new(RecordingChannel::default())),
            tracker: Some(ovenspring_daemon::ConnectedTracker {
                kind: ovenspring_core::config::TrackerKind::Linear,
                client: Arc::new(linear),
            }),
            secrets: Vec::new(),
        },
    );

    daemon.tick().unwrap();

    let downloads: Vec<Request> = host
        .0
        .lock()
        .unwrap()
        .iter()
        .filter(|request| request.url == LINEAR_UPLOAD)
        .cloned()
        .collect();
    assert_eq!(downloads.len(), 1, "{downloads:?}");
    assert_eq!(downloads[0].method, Method::Get);
    assert_eq!(
        downloads[0].headers,
        [("authorization".to_owned(), LINEAR_KEY.to_owned())]
    );
    assert_eq!(downloads[0].limit, Some(20 * 1024 * 1024));
    let snapshot = std::fs::read_to_string(env.state().join("sources/issues/ACME-1.md")).unwrap();
    let [stored] = references(&snapshot).try_into().unwrap();
    assert_eq!(
        stored.parent(),
        Some(env.state().join("sources/issues/ACME-1").as_path())
    );
    assert_eq!(stored.extension().unwrap(), "jpg");
    assert_eq!(std::fs::read(&stored).unwrap(), KIWI_JPEG);
    assert_eq!(
        snapshot,
        format!(
            "# ACME-1: Checkout fails\n\n- URL: https://linear.app/acme/issue/ACME-1\n- State: Todo\n\n\
             ## Description\n\n{LINEAR_DESCRIPTION}\n\n{}\n",
            reference(&stored)
        )
    );
}

// T9 (Linear half), AC4, is `linear_sends_nothing_for_a_link_off_its_upload_host` in
// crates/integrations/tests/tracker_contract.rs.

#[test]
fn stored_images_are_not_downloaded_again_while_the_snapshot_follows_the_issue() {
    let env = Env::new();
    let (mut daemon, tracker) = connected(&env, issue(DESCRIPTION, &[COMMENT]));
    tracker.serve_image(A, Ok(KIWI.to_vec()));
    tracker.serve_image(B, Ok(DOT.to_vec()));
    daemon.tick().unwrap();
    let first = read_snapshot(&env);
    let [a, b] = referenced(&env).try_into().unwrap();
    let files_intact = || {
        assert_eq!(std::fs::read(&a).unwrap(), KIWI);
        assert_eq!(std::fs::read(&b).unwrap(), DOT);
        assert_eq!(stored_names(&env).len(), 2);
    };
    files_intact();
    tracker.image_requests.lock().unwrap().clear();

    daemon.tick().unwrap();
    assert_eq!(
        read_snapshot(&env),
        first,
        "an unchanged issue, an unchanged snapshot"
    );
    files_intact();

    let edited = DESCRIPTION.replace("It crashes here", "It crashes at checkout");
    let mut changed = issue(&edited, &[COMMENT]);
    changed.labels = vec!["bug".into()];
    *tracker.issues.lock().unwrap() = vec![changed];
    daemon.tick().unwrap();

    assert_eq!(
        read_snapshot(&env),
        expected_with_images(&edited, "- Labels: bug\n", &a, &b)
    );
    files_intact();
    assert_eq!(tracker.image_requests(), Vec::<String>::new());
}

#[test]
fn failed_downloads_are_logged_without_their_links_and_asked_for_again_until_they_succeed() {
    let env = Env::new();
    let body = format!("![c]({C}) ![d]({D}) ![e]({E})");
    // The comment shows the failing `C` again: it is asked for and logged once per pass.
    let comment = format!("Still here ![c]({C})");
    let (mut daemon, tracker) = connected(&env, issue(&body, &[&comment]));
    tracker.serve_image(C, Err(404));
    tracker.serve_image(D, Ok(b"<html>Sign in</html>".to_vec()));
    tracker.serve_image(E, Ok(KIWI.to_vec()));

    daemon.tick().unwrap();

    assert_eq!(tracker.image_requests(), [C, D, E]);
    assert_eq!(
        image_errors(&env),
        [
            serde_json::json!({"event": "tracker-image-error", "issue": KEY, "failure": "HTTP 404"}),
            serde_json::json!({"event": "tracker-image-error", "issue": KEY, "failure": "unexpected answer"}),
        ]
    );
    let events = std::fs::read_to_string(env.state().join("events.jsonl")).unwrap();
    for leak in ["user-attachments", "Not Found", "Sign in"] {
        assert!(!events.contains(leak), "{leak} logged: {events}");
    }
    let head = "# GH-7: Checkout crashes\n\n- URL: https://github.com/acme/storefront/issues/7\n- State: open\n\n## Description\n\n";
    let comments = format!("## Comments\n\n### dana\n\n{comment}\n");
    let [e] = referenced(&env).try_into().unwrap();
    assert_eq!(
        read_snapshot(&env),
        format!("{head}{body}\n\n{}\n\n{comments}", reference(&e))
    );
    assert_eq!(stored_names(&env).len(), 1);
    assert_eq!(std::fs::read(&e).unwrap(), KIWI);

    tracker.serve_image(C, Ok(DOT.to_vec()));
    tracker.serve_image(D, Ok(DOT.to_vec()));
    tracker.image_requests.lock().unwrap().clear();
    daemon.tick().unwrap();

    assert_eq!(tracker.image_requests(), [C, D]);
    let [c, d, e_again, c_again] = referenced(&env).try_into().unwrap();
    assert_eq!((&e_again, &c_again), (&e, &c));
    assert_eq!(
        read_snapshot(&env),
        format!(
            "{head}{body}\n\n{}\n{}\n{}\n\n## Comments\n\n### dana\n\n{comment}\n\n{}\n",
            reference(&c),
            reference(&d),
            reference(&e),
            reference(&c)
        )
    );
    assert_eq!(std::fs::read(&c).unwrap(), DOT);
    assert_eq!(std::fs::read(&d).unwrap(), DOT);
    assert_eq!(std::fs::read(&e).unwrap(), KIWI);
    assert_eq!(stored_names(&env).len(), 3);
}

#[test]
fn a_dropped_issues_images_go_with_its_snapshot() {
    let env = Env::new();
    let command = env.write_filter_script(
        "input=$(cat)\ncase \"$input\" in *\"out of scope\"*) echo 'Not for the factory'; exit 2;; esac\nexit 0\n",
    );
    env.configure_filter(&command);
    let tracker = Arc::new(RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![issue(&format!("![a]({A})"), &[])];
    tracker.serve_image(A, Ok(KIWI.to_vec()));
    let mut daemon = daemon(&env, services(&tracker));
    support::run_until(
        &mut daemon,
        |_| {},
        |_| snapshot(&env).exists() && images_dir(&env).exists(),
    );
    assert_eq!(referenced(&env).len(), 1);

    *tracker.issues.lock().unwrap() = vec![issue(&format!("out of scope ![a]({A})"), &[])];
    support::run_until(
        &mut daemon,
        |_| {},
        |_| {
            env.events()
                .iter()
                .any(|event| event["event"] == "filter-dropped")
        },
    );

    assert!(!snapshot(&env).exists());
    assert!(!images_dir(&env).exists());
    assert!(!daemon.open_issues().iter().any(|issue| issue.key == KEY));
}

#[test]
fn a_closed_issues_images_go_with_its_snapshot() {
    let env = Env::new();
    let (mut daemon, tracker) = connected(&env, issue(&format!("![a]({A})"), &[]));
    tracker.serve_image(A, Ok(KIWI.to_vec()));
    daemon.tick().unwrap();
    assert_eq!(referenced(&env).len(), 1);

    tracker.issues.lock().unwrap().clear();
    daemon.tick().unwrap();

    assert!(!snapshot(&env).exists());
    assert!(!images_dir(&env).exists());
}

#[test]
fn a_closed_issues_images_left_without_its_snapshot_go_on_a_later_pass() {
    let env = Env::new();
    let (mut daemon, tracker) = connected(&env, issue(&format!("![a]({A})"), &[]));
    tracker.serve_image(A, Ok(KIWI.to_vec()));
    daemon.tick().unwrap();
    assert_eq!(stored_names(&env).len(), 1);
    // As a removal that failed after the snapshot went, or a write stopped before it, leaves them.
    std::fs::remove_file(snapshot(&env)).unwrap();

    tracker.issues.lock().unwrap().clear();
    daemon.tick().unwrap();

    assert!(!images_dir(&env).exists());
}
