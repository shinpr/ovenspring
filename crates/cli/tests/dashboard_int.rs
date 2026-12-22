//! The dashboard server's HTTP boundary over the real state directory.
//!
//! Setup's connection checks are a stand-in here; the checks against the real services are their
//! contract tests'.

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
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use ovenspring_core::config::{Cli, Config, MergeBy, Role, SlackConfig, SlackPlace, TrackerKind};
use ovenspring_core::flow::{Cause, Stage};
use ovenspring_core::output::{Review, SprintPlanOutput};
use ovenspring_core::sprint::{SprintStage, SprintState};
use ovenspring_daemon::issues::IssueRecord;
use ovenspring_daemon::owner::{DecisionRecord, DecisionStatus};
use ovenspring_daemon::records;
use ovenspring_daemon::token_account::TokenAccount;
use ovenspring_integrations::channel::slack::{SlackPart, SlackRefusal};
use ovenspring_integrations::channel::{DecisionKind, MessageRef};
use ovenspring_integrations::github::{Account, GitRemote};
use ovenspring_server::setup::{
    CheckedGitHub, GitHubAccount, GitHubConnection, SetupChecks, SlackSetup, TrackerSetup,
};
use ovenspring_store::Store;
use serde_json::{Value, json};
use support::dashboard::Dashboard;
use support::http::{request, request_to};
use support::{Env, git, wait_until};

/// The account `Checks` answers a GitHub token belongs to: `later-token` belongs to `mira`,
/// every other token to `kai`, so a record written under the wrong token shows.
fn checked_account(token: &str) -> Account {
    if token == "later-token" {
        Account {
            login: "mira".into(),
            id: 5151,
        }
    } else {
        Account {
            login: "kai".into(),
            id: 4242,
        }
    }
}

/// Setup's connection checks, answering as the test sets: a section named in `refuse` fails.
struct Checks {
    refuse: Option<&'static str>,
}

impl Checks {
    fn answer(&self, section: &str, found: &str) -> Result<String, String> {
        if self.refuse == Some(section) {
            Err(format!("{section} refused the connection."))
        } else {
            Ok(found.to_owned())
        }
    }
}

impl SetupChecks for Checks {
    fn tracker(&self, _: &Path, _: &TrackerSetup, _: Option<&str>) -> Result<String, String> {
        self.answer("tracker", "Team ACME, 14 open issues.")
    }
    fn slack(&self, _: &SlackSetup) -> Result<String, SlackRefusal> {
        self.answer("slack", "Connected to channel C0123456789, as Kai Moreno.")
            .map_err(|why| SlackRefusal {
                part: SlackPart::BotToken,
                why,
            })
    }
    fn github(&self, repo: &Path, token: Option<&str>, _: &str) -> Result<CheckedGitHub, String> {
        self.answer("github", "Signed in as kai.").map(|_| {
            let remote = git(repo, &["remote", "get-url", "origin"]);
            let token = token.unwrap_or("gh-token");
            let account = checked_account(token);
            CheckedGitHub {
                identity: TokenAccount::new(
                    GitRemote {
                        url: &remote,
                        token,
                    },
                    &account,
                ),
                connection: GitHubConnection {
                    account: GitHubAccount {
                        login: account.login,
                        from_gh: false,
                    },
                    remote,
                },
            }
        })
    }
}

fn goal_events(store: &Store) -> usize {
    std::fs::read_to_string(store.root().join("events.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.contains("\"goal-set\""))
        .count()
}

#[test]
fn only_requests_addressed_to_the_dashboard_reach_it() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    records::set_goal(&dash.store, "Shop customers manage their own orders").unwrap();
    write_overview_records(&dash.store);
    let addr = dash.server.addr;

    assert_eq!(addr.ip(), std::net::Ipv4Addr::LOCALHOST);

    let rebound = request_to(
        addr,
        &format!("attacker.example:{}", addr.port()),
        "GET /api/v1/overview",
        None,
    );
    assert_eq!(rebound.status, 403);
    assert!(!rebound.body.contains("Shop customers"), "{}", rebound.body);

    let deep = dash.get("/issues/ACME-123");
    assert_eq!(deep.status, 200);
    assert_eq!(
        deep.header("content-type"),
        Some("text/html; charset=utf-8")
    );

    let overview = request_to(addr, "localhost:8080", "GET /api/v1/overview", None);
    assert_eq!(overview.status, 200);
    assert_eq!(
        overview.json()["goal"],
        "Shop customers manage their own orders"
    );

    let form = form_post(addr, "/api/v1/issues/ACME-156/cancel");
    assert_eq!(form, 415);
    assert!(
        !dash.store.isolated().join("cancels/ACME-156.json").exists(),
        "a form leaves no cancel"
    );
}

/// Posts to `path` as an HTML form would, and returns the status. No body: one the server never
/// reads makes the connection reset, which can lose the answer.
fn form_post(addr: std::net::SocketAddr, path: &str) -> u16 {
    use std::io::{Read as _, Write as _};
    let mut stream = std::net::TcpStream::connect(addr).unwrap();
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: 0\r\n\r\n"
    )
    .unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    raw.split(' ').nth(1).unwrap().parse().unwrap()
}

#[test]
fn goal_saved_through_the_api_is_stored_logged_and_served_back() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });

    let saved = dash.put(
        "/api/v1/goal",
        &json!({"text": "  Make checkout fast on mobile  "}),
    );
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(saved.json()["goal"], "Make checkout fast on mobile");
    assert_eq!(
        std::fs::read_to_string(dash.store.root().join("goal.md")).unwrap(),
        "Make checkout fast on mobile\n"
    );
    assert_eq!(goal_events(&dash.store), 1);
    assert_eq!(
        dash.get("/api/v1/overview").json()["goal"],
        "Make checkout fast on mobile"
    );

    let refused = dash.put("/api/v1/goal", &json!({"text": "   "}));
    assert_eq!(refused.status, 400, "{}", refused.body);
    assert_eq!(refused.json()["errors"]["text"], "a goal cannot be empty");
    assert_eq!(
        records::goal(&dash.store).unwrap(),
        "Make checkout fast on mobile"
    );
    assert_eq!(goal_events(&dash.store), 1, "a refused goal logs nothing");
}

fn decision(id: &str, issue: &str, title: &str, status: DecisionStatus) -> DecisionRecord {
    DecisionRecord {
        id: id.into(),
        kind: DecisionKind::Spec,
        issue: Some(issue.into()),
        sprint: None,
        sha: None,
        categories: vec![],
        title: title.into(),
        text: title.into(),
        status,
        message: (status == DecisionStatus::Pending).then(|| MessageRef {
            channel: "C0123456789".into(),
            ts: format!("{id}.0"),
            permalink: Some(format!("https://acme.slack.test/p/{id}")),
            place: ovenspring_integrations::channel::Place::Channel("C0123456789".into()),
        }),
        answer: None,
        procedure: None,
        asked_by: None,
        proposal: None,
        review: None,
    }
}

/// A paused factory with three decisions waiting and a running sprint of eight issues, two merged.
fn write_overview_records(store: &Store) {
    std::fs::write(
        store.root().join("HALT"),
        "the agent on ACME-142 (implement) stopped with an error: You've hit your usage limit\n",
    )
    .unwrap();
    for d in [
        decision(
            "d1",
            "ACME-153",
            "Queue or refuse a second export?",
            DecisionStatus::Pending,
        ),
        decision(
            "d2",
            "ACME-149",
            "Merge the new export_jobs table?",
            DecisionStatus::Pending,
        ),
        decision(
            "d3",
            "ACME-160",
            "Which date format?",
            DecisionStatus::Unsent,
        ),
    ] {
        store
            .write_isolated(&format!("decisions/{}.json", d.id), &d)
            .unwrap();
    }
    store
        .write_record(
            "sprint.json",
            &SprintState {
                id: "20261121-0905".into(),
                stage: SprintStage::Running,
                plan: Some(SprintPlanOutput {
                    purpose: "Customers export their order history".into(),
                    key_results: vec![],
                    issues: vec![],
                    message: "m".into(),
                }),
                review: None,
                agreements_pr: None,
                agreements_url: None,
                agreements_need_approval: false,
                agreements_pushed_at: None,
                started_at: Some("2026-11-21T09:05:00Z".into()),
                ended_at: None,
                failed: None,
                failure: None,
                resume: None,
                proposed_toward: None,
            },
        )
        .unwrap();
    for (key, stage) in [
        ("ACME-142", Stage::Merged),
        ("ACME-143", Stage::Merged),
        ("ACME-149", Stage::Gate),
        (
            "ACME-153",
            Stage::Asking {
                step: Step::Requirements,
            },
        ),
        ("ACME-156", Stage::running(Step::FixCi)),
        ("ACME-160", Stage::running(Step::Design)),
        ("ACME-161", Stage::Queued),
        ("ACME-162", Stage::ReadyForOwner),
    ] {
        let depends_on = if key == "ACME-161" {
            vec!["ACME-143".to_owned(), "ACME-160".to_owned()]
        } else {
            vec![]
        };
        let mut r = IssueRecord::new(key, &format!("Title of {key}"), depends_on, "20261121-0905");
        r.flow.stage = stage;
        if key == "ACME-162" {
            r.pr_url = Some("https://github.test/acme/storefront/pull/7".into());
        }
        // A merged issue's release moved its record out of `issues/` into its sprint's history.
        let path = if r.flow.stage == Stage::Merged {
            format!("history/20261121-0905/{key}.json")
        } else {
            format!("issues/{key}.json")
        };
        store.write_record(&path, &r).unwrap();
    }
}

/// The wait a request shows, without what the dashboard adds about the work it holds.
fn waiting(request: &Value) -> Value {
    json!({
        "issue": request["issue"], "ask": request["ask"], "title": request["title"],
        "link": request["link"], "delivered": request["delivered"]
    })
}

#[test]
fn with_a_direct_message_saved_a_wait_in_the_channel_reads_as_not_delivered_on_both_pages() {
    let env = Env::new();
    env.configure("");
    let mut config = Config::read(&env.repo).unwrap();
    config.slack = Some(SlackConfig {
        place: SlackPlace::DirectMessage,
        channel: None,
        owners: vec!["U0123456789".into()],
    });
    std::fs::write(
        env.repo.join(".ovenspring/config.toml"),
        config.to_toml().unwrap(),
    )
    .unwrap();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_overview_records(&dash.store);

    let issue = dash.get("/api/v1/issues/ACME-153").json();
    let o = dash.get("/api/v1/overview").json();

    let not_delivered = json!({"issue": "ACME-153", "ask": "answer-question",
                               "title": "Title of ACME-153", "link": null, "delivered": false});
    assert_eq!(waiting(&issue["decision"]), not_delivered);
    let shown = |key: &str| {
        waiting(
            o["decisions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|w| w["issue"] == key)
                .unwrap(),
        )
    };
    assert_eq!(shown("ACME-153"), not_delivered);
    assert_eq!(
        shown("ACME-162")["link"],
        "https://github.test/acme/storefront/pull/7"
    );
    assert_eq!(o["slackPlace"], "direct-message");
}

#[test]
fn overview_reports_pause_cause_pending_decisions_and_sprint_progress_from_the_store() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_overview_records(&dash.store);

    let o = dash.get("/api/v1/overview").json();

    assert_eq!(o["status"]["state"], "paused");
    assert_eq!(
        o["status"]["reason"],
        "the agent on ACME-142 (implement) stopped with an error: You've hit your usage limit"
    );
    assert_eq!(
        o["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .map(waiting)
            .collect::<Value>(),
        json!([
            {"issue": "ACME-149", "ask": "answer-question", "title": "Title of ACME-149",
             "link": "https://acme.slack.test/p/d2", "delivered": true},
            {"issue": "ACME-153", "ask": "answer-question", "title": "Title of ACME-153",
             "link": "https://acme.slack.test/p/d1", "delivered": true},
            {"issue": "ACME-160", "ask": "answer-question", "title": "Title of ACME-160",
             "link": null, "delivered": false},
            {"issue": "ACME-162", "ask": "merge-on-github", "title": "Title of ACME-162",
             "link": "https://github.test/acme/storefront/pull/7", "delivered": false},
        ])
    );
    // No ready-to-merge message is recorded for ACME-162, and the issue page reads the same list.
    let decision = dash.get("/api/v1/issues/ACME-162").json()["decision"].clone();
    assert_eq!(
        (&decision["ask"], &decision["link"], &decision["delivered"]),
        (
            &json!("merge-on-github"),
            &json!("https://github.test/acme/storefront/pull/7"),
            &json!(false)
        )
    );
    assert_eq!(
        o["sprint"],
        json!({"id": "20261121-0905", "purpose": "Customers export their order history",
               "startedAt": "2026-11-21T09:05:00Z", "done": 2, "total": 8,
               "spend": {"launches": 0, "costUsd": 0.0, "pending": 0, "uncosted": 0}})
    );
    let place = |key: &str| {
        o["issues"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == key)
            .unwrap()["now"]
            .clone()
    };
    assert_eq!(place("ACME-142")["section"], "done");
    assert_eq!(place("ACME-142")["ended"], "merged");
    for key in ["ACME-149", "ACME-153", "ACME-160", "ACME-162"] {
        assert_eq!(place(key)["section"], "you", "{key}");
    }
    let running = place("ACME-156");
    assert_eq!(
        (
            &running["section"],
            &running["phase"],
            &running["activity"],
            &running["onHold"]
        ),
        (
            &json!("in-progress"),
            &json!("merge"),
            &json!("fixing-ci"),
            &json!(true)
        )
    );
    assert_eq!(
        place("ACME-161")["wait"],
        json!({"reason": "after", "keys": ["ACME-160"], "lost": null})
    );
}

#[test]
fn overview_names_the_service_out_of_reach_from_the_errors_in_the_event_log() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    for line in [
        json!({"event": "service-unreachable", "operation": "reading the tracker", "why": "no-connection",
               "at": "2026-11-27T04:30:00Z",
               "failure": {"key": "tracker-unreachable", "since": "2026-11-27T04:30:00Z", "cause": "no answer",
                           "start": true, "notice": "waiting"}}),
        json!({"event": "service-unreachable", "operation": "reading its pull request", "why": "server-error",
               "issue": "ACME-142", "at": "2026-11-27T04:41:00Z",
               "failure": {"key": "github-unreachable", "since": "2026-11-27T04:41:00Z", "cause": "HTTP 502",
                           "via": ["api"], "start": true, "notice": "waiting"}}),
        json!({"event": "error-cleared", "count": 1, "at": "2026-11-27T04:42:00Z",
               "failure": {"key": "tracker-unreachable", "since": "2026-11-27T04:30:00Z", "notice": "waiting"}}),
        json!({"event": "service-unreachable", "operation": "pushing its branch", "why": "rate-limited",
               "issue": "ACME-142", "at": "2026-11-27T04:43:00Z",
               "failure": {"key": "github-unreachable", "since": "2026-11-27T04:41:00Z", "cause": "HTTP 429",
                           "via": ["api"]}}),
    ] {
        dash.store.append_event(&line).unwrap();
    }

    let o = dash.get("/api/v1/overview").json();

    assert_eq!(o["status"]["state"], "unreachable");
    assert_eq!(
        o["status"]["unreachable"],
        json!({"service": "github", "since": "2026-11-27T04:41:00Z", "why": "rate-limited"})
    );
}

#[test]
fn activity_lists_runs_by_when_they_ended_with_a_running_one_first() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let start = |at: &str, item: &str, step: &str| {
        json!({"at": at, "role": "reviewer", "item": item, "step": step, "issue": "ACME-1",
               "sprint": "S1", "cli": "claude", "model": null, "effort": null,
               "permissions": "auto", "attempt": 1, "pid": 999_999, "log": "x.log"})
    };
    let end = |at: &str, item: &str| {
        json!({"at": at, "item": item, "ended": true, "code": 0, "attempt": 1, "failure": null,
               "error_kind": null, "session": null,
               "usage": {"input": 0, "output": 0, "cache_read": 0, "cache_write": 0},
               "cost_usd": null})
    };
    for line in [
        start("2026-11-24T12:18:00Z", "code", "code-review"),
        start("2026-11-24T12:18:30Z", "security", "security-review"),
        end("2026-11-24T12:19:00Z", "security"),
        start("2026-11-24T12:20:00Z", "fix", "review-response"),
        end("2026-11-24T12:21:00Z", "code"),
    ] {
        dash.store.append_launch(&line).unwrap();
    }

    let rows = dash.get("/api/v1/launches?sprint=S1").json();

    let steps: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["step"].as_str().unwrap())
        .collect();
    assert_eq!(steps, ["review-response", "code-review", "security-review"]);
}

#[test]
fn a_sprint_decision_waiting_on_the_owner_is_titled_by_the_sprints_purpose() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    dash.store
        .write_record(
            "sprint.json",
            &SprintState {
                id: "20261124-2113".into(),
                stage: SprintStage::AwaitingApproval,
                plan: Some(SprintPlanOutput {
                    purpose: "Each card states small values truthfully".into(),
                    key_results: vec![],
                    issues: vec![],
                    message: "m".into(),
                }),
                review: None,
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
            },
        )
        .unwrap();
    let proposal = DecisionRecord {
        kind: DecisionKind::Sprint,
        issue: None,
        sprint: Some("20261124-2113".into()),
        title: "Sprint proposal".into(),
        ..decision("sprint-1", "unused", "unused", DecisionStatus::Pending)
    };
    dash.store
        .write_isolated("decisions/sprint-1.json", &proposal)
        .unwrap();

    let o = dash.get("/api/v1/overview").json();

    assert_eq!(
        o["decisions"][0]["title"],
        "Each card states small values truthfully"
    );
}

#[test]
fn a_proposed_issue_title_is_masked_or_withheld_when_credentials_cannot_be_read() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let secret = "lin_api_heldvalue0123456789";
    let mut held = ovenspring_store::credentials::Credentials::default();
    held.linear.api_key = Some(secret.into());
    ovenspring_store::credentials::write(&dash.credentials, &held).unwrap();
    let snapshot = dash.store.source("issues/GH-300.md");
    std::fs::create_dir_all(snapshot.parent().unwrap()).unwrap();
    std::fs::write(
        &snapshot,
        format!(
            "# GH-300: Rotate {secret}\n\n- URL: https://github.com/acme/storefront/issues/300\n"
        ),
    )
    .unwrap();
    dash.store
        .write_record(
            "sprint.json",
            &SprintState {
                id: "20261124-2113".into(),
                stage: SprintStage::AwaitingApproval,
                plan: Some(SprintPlanOutput {
                    purpose: "Keys rotate".into(),
                    key_results: vec![],
                    issues: vec![ovenspring_core::output::PlannedIssue {
                        key: "GH-300".into(),
                        depends_on: vec![],
                    }],
                    message: "m".into(),
                }),
                review: None,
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
            },
        )
        .unwrap();
    let proposal = DecisionRecord {
        kind: DecisionKind::Sprint,
        issue: None,
        sprint: Some("20261124-2113".into()),
        title: "Sprint proposal".into(),
        ..decision("sprint-1", "unused", "unused", DecisionStatus::Pending)
    };
    dash.store
        .write_isolated("decisions/sprint-1.json", &proposal)
        .unwrap();

    let masked = dash.get("/api/v1/overview").json();

    assert_eq!(
        masked["decisions"][0]["proposed"],
        json!([{"key": "GH-300", "title": "Rotate [masked]"}])
    );

    std::fs::remove_file(&dash.credentials).unwrap();
    std::fs::create_dir(&dash.credentials).unwrap();

    let withheld = dash.get("/api/v1/overview").json();

    assert!(!withheld.to_string().contains(secret), "{withheld}");
    assert_eq!(
        withheld["decisions"][0]["proposed"],
        json!([{"key": "GH-300", "title": null}])
    );
}

#[test]
fn the_agreements_pull_request_names_what_the_owner_should_do() {
    let env = Env::new();
    env.configure("");
    let dash = Dashboard::start(&env);
    let url = "https://github.com/acme/storefront/pull/9";
    let (mut sprint, _) = ovenspring_core::sprint::begin("20261124-2113");
    sprint.stage = SprintStage::ApplyingAgreements;
    sprint.agreements_pr = Some(9);
    sprint.agreements_url = Some(url.into());
    dash.store.write_record("sprint.json", &sprint).unwrap();
    let read = || dash.get("/api/v1/overview").json();

    let linked = read();
    assert_eq!(linked["agreements"], url);
    assert_eq!(linked["decisions"], json!([]));

    sprint.agreements_need_approval = true;
    dash.store.write_record("sprint.json", &sprint).unwrap();
    let review = read();
    assert_eq!(review["decisions"][0]["ask"], "approve-on-github");
    assert_eq!(review["decisions"][0]["link"], url);

    sprint.agreements_need_approval = false;
    dash.store.write_record("sprint.json", &sprint).unwrap();
    env.configure("[merge]\nby = \"owner\"\n");
    let merge = read();
    assert_eq!(merge["decisions"][0]["ask"], "merge-on-github");
    assert_eq!(merge["decisions"][0]["link"], url);
}

#[test]
fn a_cancel_is_left_for_the_daemon_only_for_an_issue_that_has_not_ended() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_overview_records(&dash.store);
    let begun_at = records::issue(&dash.store, "ACME-156")
        .unwrap()
        .unwrap()
        .begun_at;
    assert!(records::issue(&dash.store, "ACME-142").unwrap().is_none());

    let accepted = dash.post(
        "/api/v1/issues/ACME-156/cancel",
        &json!({"words": "Billing takes this over.", "begunAt": begun_at}),
    );
    let merged = dash.post(
        "/api/v1/issues/ACME-142/cancel",
        &json!({"words": "", "begunAt": begun_at}),
    );
    let unknown = dash.post(
        "/api/v1/issues/ACME-999/cancel",
        &json!({"words": "", "begunAt": begun_at}),
    );

    assert_eq!(accepted.status, 202, "{}", accepted.body);
    let left: Value = serde_json::from_str(
        &std::fs::read_to_string(dash.store.isolated().join("cancels/ACME-156.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(left["words"], "Billing takes this over.");
    assert_eq!(left["begun_at"], json!(begun_at));
    assert!(!dash.store.root().join("cancels").exists());
    assert_eq!(merged.status, 409, "{}", merged.body);
    assert!(
        merged.body.contains("ACME-142 has already ended"),
        "{}",
        merged.body
    );
    assert_eq!(unknown.status, 409, "{}", unknown.body);
    assert!(
        unknown
            .body
            .contains("ACME-999 is not an issue of this factory"),
        "{}",
        unknown.body
    );
}

#[test]
fn a_sprint_not_yet_running_has_no_sprint_line_whatever_its_proposal_says() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    for stage in [SprintStage::AwaitingApproval, SprintStage::WaitingForIssues] {
        dash.store
            .write_record(
                "sprint.json",
                &SprintState {
                    id: "20261124-1800".into(),
                    stage: stage.clone(),
                    plan: Some(SprintPlanOutput {
                        purpose: "No sprint: no open issue moves the goal".into(),
                        key_results: vec![],
                        issues: vec![],
                        message: "m".into(),
                    }),
                    review: None,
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
                },
            )
            .unwrap();

        let o = dash.get("/api/v1/overview").json();

        assert_eq!(o["sprint"], Value::Null, "{stage:?}");
    }
}

fn setup_request() -> Value {
    json!({
        "cli": "codex",
        "tracker": {"kind": "linear", "team": "ACME", "apiKey": "lin_api_fixture0001"},
        "depth": 2,
        "ways": ["slack"],
        "slack": {"botToken": "xoxb-fixture-0001", "appToken": "xapp-fixture-0001", "channel": "C0123456789", "owner": "U0123456789"},
        "repo": {"baseBranch": "main", "mergeBy": "owner"},
        "github": {"token": null}
    })
}

/// A product that starts: it answers `/ready` on `$PORT` once up.
fn serving() -> Value {
    json!({
        "runs": "commands",
        "setup": "mkdir -p \"$OVENSPRING_DATA_DIR/www\" && touch \"$OVENSPRING_DATA_DIR/www/ready\"",
        "start": support::serve("\"$OVENSPRING_DATA_DIR/www\""),
        "ready": "http://127.0.0.1:$PORT/ready"
    })
}

fn changed(repo: &Path) -> String {
    git(repo, &["status", "--porcelain", "--untracked-files=all"])
}

fn assert_connected(env: &Env, dash: &Dashboard) {
    let config = Config::load(&env.repo).unwrap();
    assert_eq!(
        (
            config.tracker.kind,
            config.tracker.team.as_deref(),
            config.tracker.depth,
            config.merge.by,
            config.chosen_slack().map(|slack| slack.owners.clone())
        ),
        (
            TrackerKind::Linear,
            Some("ACME"),
            2,
            MergeBy::Owner,
            Some(vec!["U0123456789".to_owned()])
        )
    );
    assert!(
        Role::ALL
            .into_iter()
            .all(|r| config.roles.get(r).cli == Cli::Codex),
        "every role on the agent chosen: {:?}",
        config.roles
    );
    assert!(!config.app.settled());
    let text = std::fs::read_to_string(env.repo.join(".ovenspring/config.toml")).unwrap();
    assert!(
        !text.contains("fixture"),
        "no token in the repository: {text}"
    );
    // A file without `[owner]` also loads as Slack-only, so the choice is read from the text.
    assert!(
        text.contains("[owner]\nways = [\"slack\"]\n"),
        "the Slack-only choice is written: {text}"
    );
    let held = std::fs::read_to_string(&dash.credentials).unwrap();
    assert!(
        held.contains("xoxb-fixture-0001") && held.contains("lin_api_fixture0001"),
        "{held}"
    );
    assert_eq!(
        std::fs::metadata(&dash.credentials)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        dash.get("/api/v1/settings").json()["githubAccount"],
        json!({"login": "kai", "fromGh": false}),
        "the account the GitHub check answered as, for Settings"
    );
}

#[test]
fn connect_checks_each_block_and_writes_the_connections_with_the_chosen_agent() {
    let env = Env::new();
    let refused = Dashboard::with_checks(
        &env,
        Checks {
            refuse: Some("slack"),
        },
    );
    let state = refused.get("/api/v1/setup").json();
    assert_eq!(
        (state["step"].clone(), state["repository"].clone()),
        (json!("connect"), json!("storefront"))
    );

    let github = refused.post(
        "/api/v1/setup/check",
        &json!({"section": "github", "token": null, "baseBranch": "main"}),
    );
    assert_eq!(github.status, 200, "{}", github.body);
    assert_eq!(github.json()["found"], "Signed in as kai.");
    let slack = refused.post(
        "/api/v1/setup/check",
        &json!({"section": "slack", "botToken": "xoxb-1", "appToken": "xapp-1", "channel": "C0123456789", "owner": "U0123456789"}),
    );
    assert_eq!(slack.status, 400);
    assert_eq!(
        slack.json()["errors"]["slack"],
        "slack refused the connection."
    );

    let failed = refused.put("/api/v1/setup", &setup_request());
    assert_eq!(failed.status, 400, "{}", failed.body);
    assert_eq!(
        failed.json()["errors"]["slack"],
        "slack refused the connection."
    );
    assert_eq!(changed(&env.repo), "");
    assert!(!refused.credentials.exists());

    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let saved = dash.put("/api/v1/setup", &setup_request());
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(saved.json()["step"], "run");
    assert_eq!(changed(&env.repo), "?? .ovenspring/config.toml");
    assert_connected(&env, &dash);
    assert_eq!(dash.put("/api/v1/setup", &setup_request()).status, 409);
}

#[test]
fn run_the_product_writes_commands_only_once_they_start_then_the_goal_finishes_setup() {
    let env = Env::new();
    env.configure("[app]\n");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    dash.connect_github("test-token", env.origin.to_str().unwrap());
    assert_eq!(dash.get("/api/v1/setup").json()["step"], "run");

    let broken = dash.put(
        "/api/v1/setup/run",
        &json!({"runs": "commands", "setup": null, "start": "echo 'cannot find module next' >&2; exit 1", "ready": null}),
    );
    assert_eq!(broken.status, 400, "{}", broken.body);
    let output = broken.json()["errors"]["check"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(output.contains("cannot find module next"), "{output}");
    assert!(!Config::load(&env.repo).unwrap().app.settled());

    let started = dash.put("/api/v1/setup/run", &serving());
    assert_eq!(started.status, 200, "{}", started.body);
    assert_eq!(started.json()["step"], "goal");
    let app = Config::load(&env.repo).unwrap().app;
    assert_eq!(app.ready.as_deref(), Some("http://127.0.0.1:$PORT/ready"));

    let goal = dash.put(
        "/api/v1/goal",
        &json!({"text": "Shop customers manage their own orders"}),
    );
    assert_eq!(goal.status, 200, "{}", goal.body);
    assert_eq!(dash.get("/api/v1/setup").json()["step"], "done");
}

#[test]
fn keeping_the_leads_started_commands_or_nothing_to_run_settles_how_the_product_runs() {
    let env = Env::new();
    env.configure("[app]\n");
    // Would fail if it ran again: the recorded start is the check that passed.
    let found = json!({"runs": "commands", "setup": null, "start": "exit 1", "ready": null,
                       "reason": "README.md"});
    std::fs::create_dir_all(env.state()).unwrap();
    std::fs::write(
        env.state().join("product-run.json"),
        json!({"item": null, "found": found, "check": {"started": {"port": 4100, "seconds": 3}}})
            .to_string(),
    )
    .unwrap();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let kept = dash.put(
        "/api/v1/setup/run",
        &json!({"runs": "commands", "setup": null, "start": "exit 1", "ready": null, "port_count": 3}),
    );
    assert_eq!(kept.status, 200, "{}", kept.body);
    assert_eq!(kept.json()["step"], "goal");
    let app = Config::load(&env.repo).unwrap().app;
    assert_eq!((app.start.as_deref(), app.port_count), (Some("exit 1"), 3));

    let other = Env::new();
    other.configure("[app]\n");
    let dash = Dashboard::with_checks(&other, Checks { refuse: None });
    let nothing = dash.put("/api/v1/setup/run", &json!({"runs": "nothing"}));
    assert_eq!(nothing.status, 200, "{}", nothing.body);
    assert_eq!(nothing.json()["step"], "goal");
    let app = Config::load(&other.repo).unwrap().app;
    assert!(app.nothing_to_run && app.start.is_none(), "{app:?}");
    assert_eq!(app.port_count, 1, "no count was sent");
}

#[test]
fn a_first_start_serves_setup_and_leaves_the_repository_unchanged() {
    let env = Env::new();
    env.install_fake_agents();
    let mut daemon = env
        .ovenspring(&["daemon"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let record = env.isolated().join("dashboard.json");
    assert!(
        wait_until(|| record.exists()),
        "no dashboard address recorded"
    );
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    let url = v["url"].as_str().unwrap().strip_prefix("http://").unwrap();
    let addr = url.split_once('/').unwrap().0.parse().unwrap();

    let setup = request(addr, "GET /api/v1/setup", None).json();
    assert_eq!(setup["step"], "connect");
    assert_eq!(changed(&env.repo), "");

    daemon.kill().unwrap();
    daemon.wait().unwrap();
}

/// Stops the daemon `ovenspring start` left, even when an assertion failed first.
struct Started(PathBuf);

impl Drop for Started {
    fn drop(&mut self) {
        if let Ok(pid) = std::fs::read_to_string(&self.0) {
            let _ = std::process::Command::new("kill")
                .args(["-TERM", pid.trim()])
                .status();
        }
    }
}

/// Puts `open` and `xdg-open` on PATH, recording each address they are asked to open; the
/// returned function lists them in order.
fn record_opened_addresses(env: &Env) -> impl Fn() -> Vec<String> {
    let opened = env.dir.path().join("opened");
    for name in ["open", "xdg-open"] {
        let browser = env.fake_bin.join(name);
        std::fs::write(
            &browser,
            format!("#!/bin/sh\necho \"$1\" >> '{}'\n", opened.display()),
        )
        .unwrap();
        std::fs::set_permissions(&browser, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    move || {
        std::fs::read_to_string(&opened)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

/// The socket address of `http://<addr>/...`.
fn address_of(url: &str) -> std::net::SocketAddr {
    url.strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap()
        .0
        .parse()
        .unwrap()
}

/// The pid of the daemon `start` started, once its output says it started one.
fn started_daemon(start: &std::process::Output, pid_file: &Path) -> String {
    assert!(start.status.success(), "{start:?}");
    let pid = std::fs::read_to_string(pid_file).unwrap().trim().to_owned();
    assert_eq!(
        String::from_utf8_lossy(&start.stdout).trim(),
        format!("Oven Spring started (pid {pid}). The dashboard is open in your browser.")
    );
    pid
}

/// Concurrent copies keep the UDP port as their claim while the daemon binds and rebinds TCP.
fn kept_port() -> std::net::UdpSocket {
    (10_000..*ovenspring_daemon::app::APP_PORTS.start())
        .find_map(|port| {
            let addr = ("127.0.0.1", port);
            let claim = std::net::UdpSocket::bind(addr).ok()?;
            std::net::TcpListener::bind(addr).ok()?;
            Some(claim)
        })
        .unwrap()
}

#[test]
fn start_runs_one_daemon_and_opens_its_dashboard_and_stop_ends_it() {
    let env = Env::new();
    env.install_fake_agents();
    let opened_lines = record_opened_addresses(&env);
    let claim = kept_port();
    let port = claim.local_addr().unwrap().port();
    // The address an earlier daemon served at, on a port no server another test binds to port 0
    // is given, so the port is still free when the daemon restarts.
    std::fs::create_dir_all(env.isolated()).unwrap();
    std::fs::write(
        env.isolated().join("dashboard.json"),
        json!({"pid": 0, "url": format!("http://127.0.0.1:{port}/")}).to_string(),
    )
    .unwrap();
    let pid_file = env.state().join("daemon.pid");
    let _cleanup = Started(pid_file.clone());

    // A pid file left by a daemon that ended (a crash, a reboot), naming a process that is alive
    // but is not a daemon: here, this test's own process.
    std::fs::create_dir_all(env.state()).unwrap();
    std::fs::write(&pid_file, format!("{}\n", std::process::id())).unwrap();
    let not_running = env.run(&["stop"]);
    assert_eq!(
        String::from_utf8_lossy(&not_running.stdout).trim(),
        "Oven Spring is not running"
    );

    let pid = started_daemon(&env.run(&["start"]), &pid_file);
    let url = opened_lines()[0].clone();
    assert_eq!(
        request(address_of(&url), "GET /api/v1/setup", None).status,
        200,
        "the address opens the dashboard"
    );

    let again = env.run(&["start"]);
    assert!(again.status.success(), "{again:?}");
    assert!(
        String::from_utf8_lossy(&again.stdout)
            .starts_with(&format!("Oven Spring is already running (pid {pid}).")),
        "{again:?}"
    );
    assert_eq!(opened_lines(), [url.clone(), url.clone()]);
    assert_eq!(std::fs::read_to_string(&pid_file).unwrap().trim(), pid);

    let stopped = env.run(&["stop"]);
    assert!(stopped.status.success(), "{stopped:?}");
    assert_eq!(
        String::from_utf8_lossy(&stopped.stdout).trim(),
        format!("Oven Spring stopped (pid {pid})")
    );

    // Started at once: `stop` returned only after the daemon let the repository go.
    started_daemon(&env.run(&["start"]), &pid_file);
    assert_eq!(
        opened_lines().last(),
        Some(&url),
        "a new daemon serves at the same address"
    );
    // Reaping the exited process is the operating system's, so its end is awaited.
    let stopped_pid = pid.parse().unwrap();
    assert!(
        support::wait_until(|| !ovenspring_daemon::app::alive(stopped_pid)),
        "the stopped daemon's process has ended"
    );
    let stopped_again = env.run(&["stop"]);
    assert!(stopped_again.status.success(), "{stopped_again:?}");
}

#[test]
fn start_reports_what_the_daemon_wrote_when_it_ends_before_serving() {
    let env = Env::new();
    std::fs::create_dir_all(env.state()).unwrap();
    std::fs::write(env.state().join("daemon.log"), "an earlier daemon's line\n").unwrap();
    std::fs::write(env.state().join("board"), "").unwrap();

    let start = env.run(&["start"]);

    assert!(!start.status.success(), "{start:?}");
    let error = String::from_utf8_lossy(&start.stderr);
    assert!(error.contains("Oven Spring did not start"), "{error}");
    assert!(
        error.contains(&env.state().join("board/active").display().to_string()),
        "{error}"
    );
    assert!(!error.contains("an earlier daemon's line"), "{error}");
}

/// A medium issue whose design review finds one thing its author applies, stopped at its Work
/// Plan.
fn recorded_issue_script() -> Value {
    json!({
        "requirements": [{"output": {"convergence": {"outcome": "Owners export their orders as CSV.", "nonGoals": ["XLSX"]},
                                     "costEvidence": {"drivers": [{"kind": "observed", "fact": "The export touches the orders API and a new job table.", "source": "src/orders.ts"}]},
                                     "structuralScale": "medium", "decision": "proceed"}}],
        "codebase-analysis": [{"output": {}}],
        "scope-check": [{"output": {"decision": "proceed", "structuralScale": "medium"}}],
        "design": [
            support::scripts::document_run("docs/design/ACME-123.md", "DesignDoc"),
            {"change": {"path": "docs/design/ACME-123.md", "content": "Test the header row.\n"},
             "output": {"status": "completed", "documentType": "DesignDoc", "path": "docs/design/ACME-123.md",
                        "dispositions": [{"id": "I001", "disposition": "apply", "reason": "A test now reads the header."}]}}
        ],
        "design-review": [
            {"output": {"verdict": {"decision": "needs_revision"}, "issues": [{"id": "I001", "location": "s 2", "description": "The header row is untested.", "correction": "Test it."}]}, "verdict": "findings"},
            {"output": {"verdict": {"decision": "pass"}, "prior_feedback_reconciliation": [{"id": "I001", "prior_disposition": "apply", "status": "resolved", "evidence": "e"}]}, "verdict": "pass"}
        ],
        "design-sync": [{"output": {"sync_status": "SKIPPED"}, "verdict": "pass"}],
        "test-design": [{"output": {"status": "completed", "feature": "f", "generatedFiles": {}}}],
        "work-plan": [{"hang": true}]
    })
}

#[test]
fn an_issue_is_read_back_from_the_records_its_run_left() {
    let env = Env::new();
    env.configure("");
    env.script_agents(&recorded_issue_script());
    let tracker = Arc::new(support::recording::RecordingTracker::default());
    *tracker.issues.lock().unwrap() = vec![ovenspring_integrations::tracker::TrackerIssue {
        key: "ACME-123".into(),
        title: "Export order history".into(),
        body: "As CSV.".into(),
        url: "https://linear.app/acme/issue/ACME-123".into(),
        state: "Todo".into(),
        ..Default::default()
    }];
    let gh = Arc::new(support::scripts::always_passing(
        &env,
        support::scripts::requiring_test(),
    ));
    let mut d = support::daemon(
        &env,
        support::services(
            gh,
            Arc::new(support::recording::RecordingChannel::default()),
            tracker,
        ),
    );
    // The tracker is read before an issue begins, as it is before any sprint plans one.
    d.tick().unwrap();
    d.begin_issue(&support::new_issue(
        "ACME-123",
        "Export order history",
        vec![],
    ))
    .unwrap();
    // This test begins the issue directly; sprint start copies this link from its selected snapshot.
    let mut record = d.issue("ACME-123").unwrap().unwrap();
    record.url = Some("https://linear.app/acme/issue/ACME-123".into());
    d.store()
        .write_record(&format!("issues/{}.json", record.key()), &record)
        .unwrap();
    support::run_until(
        &mut d,
        |_| {},
        |d| d.issue("ACME-123").unwrap().unwrap().flow.stage == Stage::running(Step::WorkPlan),
    );
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    assert!(wait_until(|| {
        dash.get("/api/v1/issues/ACME-123").json()["now"]["since"].is_string()
    }));

    let issue = dash.get("/api/v1/issues/ACME-123").json();

    assert_eq!(
        (issue["outcome"].clone(), issue["nonGoals"].clone()),
        (json!("Owners export their orders as CSV."), json!(["XLSX"]))
    );
    assert_eq!(
        (issue["scale"].clone(), issue["scaleEvidence"].clone()),
        (
            json!("medium"),
            json!(["The export touches the orders API and a new job table."])
        )
    );
    assert_eq!(issue["tracker"], "https://linear.app/acme/issue/ACME-123");
    assert_eq!(
        issue["findings"],
        json!([{"source": {"kind": "review", "review": "design-review", "round": 1}, "text": "The header row is untested. Test it.", "disposition": "apply", "answer": "A test now reads the header."}])
    );
    assert_eq!(
        (
            issue["now"]["section"].clone(),
            issue["now"]["phase"].clone(),
            issue["now"]["activity"].clone()
        ),
        (json!("in-progress"), json!("design"), json!("planning"))
    );
    let path: Vec<(String, String)> = issue["path"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["phase"].as_str().unwrap().into(),
                p["state"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        path,
        [
            ("requirements", "done"),
            ("design", "now"),
            ("build", "ahead"),
            ("review", "ahead"),
            ("merge", "ahead")
        ]
        .map(|(p, s)| (p.to_owned(), s.to_owned()))
    );
    assert!(issue["path"][0]["endedAt"].is_string(), "{issue}");
    // Design's completed runs leave it open: the phase under way has no end.
    assert!(issue["path"][1]["startedAt"].is_string(), "{issue}");
    assert_eq!(issue["path"][1]["endedAt"], Value::Null, "{issue}");
    assert_eq!(dash.get("/api/v1/issues/NOPE-1").status, 404);
}

/// The runs of the two ended sprints, as their releases left them: each record in its sprint's
/// history, ACME-122 dropped in the first sprint and worked again in the second, and each launch
/// with its sprint and cost.
fn write_sprint_runs(store: &Store) {
    for (sprint, key, title, stage) in [
        ("20261117-0900", "ACME-122", "Export orders", Stage::Dropped),
        ("20261119-0900", "ACME-120", "Delay reasons", Stage::Merged),
        ("20261119-0900", "ACME-121", "Order notes", Stage::Held),
        (
            "20261119-0900",
            "ACME-122",
            "Export every order",
            Stage::Merged,
        ),
    ] {
        let mut record = IssueRecord::new(key, title, vec![], sprint);
        record.flow.stage = stage;
        store
            .write_record(&format!("history/{sprint}/{key}.json"), &record)
            .unwrap();
    }
    for (item, issue, sprint, cost) in [
        ("requirements-1", Some("ACME-122"), "20261117-0900", 0.5),
        ("requirements-2", Some("ACME-122"), "20261119-0900", 1.25),
        ("implement-3", Some("ACME-120"), "20261119-0900", 2.0),
        ("sprint-review-4", None, "20261119-0900", 0.25),
    ] {
        let at = format!(
            "{}-{}-{}T10:00:00Z",
            &sprint[..4],
            &sprint[4..6],
            &sprint[6..8]
        );
        store
            .append_launch(&json!({"at": at, "role": "executor", "item": item,
                "step": "requirements", "issue": issue, "sprint": sprint, "cli": "claude",
                "model": null, "effort": null, "permissions": "auto", "attempt": 1,
                "pid": 999_999, "log": "x.log"}))
            .unwrap();
        store
            .append_launch(&json!({"at": at, "item": item, "ended": true, "code": 0,
                "attempt": 1, "failure": null, "error_kind": null, "session": null,
                "usage": {"input": 0, "output": 0, "cache_read": 0, "cache_write": 0},
                "cost_usd": cost}))
            .unwrap();
    }
}

#[test]
fn ended_sprints_come_back_newest_first_with_their_results() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let review = |met: bool, agreements: Value| {
        serde_json::from_value::<ovenspring_core::output::SprintReviewOutput>(json!({
            "key_results": [{"text": "A delayed order shows its reason.", "met": met, "evidence": "ACME-120 merged"}],
            "agreements": agreements,
            "message": "m"
        }))
        .unwrap()
    };
    for (id, met, agreements) in [
        ("20261117-0900", false, json!([])),
        (
            "20261119-0900",
            true,
            json!([{"file": "common.md", "content": "- Name the precedent.\n"}]),
        ),
    ] {
        dash.store
            .write_record(
                &format!("sprints/{id}.json"),
                &SprintState {
                    id: id.into(),
                    stage: SprintStage::ApplyingAgreements,
                    plan: Some(SprintPlanOutput {
                        purpose: format!("Purpose {id}"),
                        key_results: vec![],
                        issues: vec![],
                        message: "m".into(),
                    }),
                    review: Some(review(met, agreements)),
                    agreements_pr: None,
                    agreements_url: None,
                    agreements_need_approval: false,
                    agreements_pushed_at: None,
                    started_at: Some(format!(
                        "{}-{}-{}T09:00:00Z",
                        &id[..4],
                        &id[4..6],
                        &id[6..8]
                    )),
                    ended_at: Some("2026-11-20T18:00:00Z".into()),
                    failed: None,
                    failure: None,
                    resume: None,
                    proposed_toward: None,
                },
            )
            .unwrap();
    }
    write_sprint_runs(&dash.store);

    let sprints = dash.get("/api/v1/sprints").json();

    let ids: Vec<&str> = sprints
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["20261119-0900", "20261117-0900"]);
    assert_eq!(sprints[0]["keyResults"][0]["met"], true);
    assert_eq!(sprints[0]["agreements"], json!(["common.md"]));
    assert_eq!(
        sprints[0]["issues"],
        json!([
            {"key": "ACME-120", "title": "Delay reasons", "ending": "merged"},
            {"key": "ACME-121", "title": "Order notes", "ending": "held"},
            {"key": "ACME-122", "title": "Export every order", "ending": "merged"},
        ])
    );
    assert_eq!(
        (
            sprints[0]["launches"].clone(),
            sprints[0]["costUsd"].clone()
        ),
        (json!(3), json!(3.5))
    );
    assert_eq!(
        (
            sprints[1]["agreements"].clone(),
            sprints[1]["keyResults"][0]["met"].clone()
        ),
        (json!([]), json!(false))
    );
    assert_eq!(
        sprints[1]["issues"],
        json!([{"key": "ACME-122", "title": "Export orders", "ending": "dropped"}])
    );
    assert_eq!(
        (
            sprints[1]["launches"].clone(),
            sprints[1]["costUsd"].clone()
        ),
        (json!(1), json!(0.5))
    );
}

#[test]
fn launches_recorded_by_the_launcher_are_listed_and_detailed_by_the_api() {
    let env = Env::new();
    env.configure("");
    env.script_agents(&json!({
        "requirements": [{"output": {"convergence": {"outcome": "o"}, "structuralScale": "small", "decision": "proceed"}}],
        "implement": [support::scripts::implement_run("src/d.ts")],
        "quality": [{"hang": true}]
    }));
    let gh = Arc::new(support::scripts::always_passing(
        &env,
        support::scripts::requiring_test(),
    ));
    let mut d = support::daemon(
        &env,
        support::services(
            gh,
            Arc::new(support::recording::RecordingChannel::default()),
            Arc::new(support::recording::RecordingTracker::default()),
        ),
    );
    for key in ["ACME-123", "ACME-124"] {
        d.begin_issue(&support::new_issue(key, key, vec![]))
            .unwrap();
    }
    support::run_until(
        &mut d,
        |_| {},
        |d| {
            ["ACME-123", "ACME-124"]
                .iter()
                .all(|k| d.issue(k).unwrap().unwrap().flow.stage == Stage::running(Step::Quality))
        },
    );
    // ACME-123's record leaves `issues/` for its sprint's history, as its release moves it.
    env.record_sprint();
    let r = records::issue(d.store(), "ACME-123").unwrap().unwrap();
    d.store()
        .write_record(&format!("history/{}/ACME-123.json", support::SPRINT), &r)
        .unwrap();
    std::fs::remove_file(d.store().root().join("issues/ACME-123.json")).unwrap();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });

    let rows = dash
        .get(&format!(
            "/api/v1/launches?sprint={}&issue=ACME-123",
            support::SPRINT
        ))
        .json();

    let seen: Vec<(String, String, String)> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["step"].as_str().unwrap().into(),
                r["phase"].as_str().unwrap().into(),
                r["result"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("quality", "build", "running"),
            ("implement", "build", "done"),
            // The requirements step's work turn, then its preparation turn.
            ("requirements", "requirements", "done"),
            ("requirements", "requirements", "done")
        ]
        .map(|(s, p, r)| (s.to_owned(), p.to_owned(), r.to_owned()))
    );
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .all(|r| r["issue"] == "ACME-123")
    );
    assert_eq!(rows[2]["detail"]["scale"], "small");
    let id = rows[2]["id"].as_str().unwrap();
    let detail = dash.get(&format!("/api/v1/launches/{id}")).json();
    assert_eq!(
        (detail["cli"].clone(), detail["costUsd"].clone()),
        (json!("claude"), json!(0.01))
    );
    assert!(detail["endedAt"].is_string(), "{detail}");
    assert!(
        detail["messages"]
            .as_array()
            .unwrap()
            .last()
            .and_then(Value::as_str)
            .unwrap()
            .starts_with("Finished requirements for "),
        "{detail}"
    );
    assert_eq!(
        // Requirements' preparation and work turns, and the implementation.
        dash.get("/api/v1/issues/ACME-123").json()["costUsd"],
        json!(0.03)
    );
    assert_eq!(dash.get("/api/v1/launches/..%2F..%2Fgoal.md").status, 404);
}

#[test]
fn credentials_saved_through_settings_are_write_only_and_stay_out_of_config_toml() {
    let env = Env::new();
    env.configure("");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });

    let saved = dash.put(
        "/api/v1/settings/slack",
        &json!({"channel": "C0987654321", "owners": ["U0123456789", "U0234567890"],
                "botToken": "xoxb-fixture-0001", "appToken": "xapp-fixture-0002"}),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    let config = Config::load(&env.repo).unwrap();
    assert_eq!(
        config
            .chosen_slack()
            .map(|slack| (slack.channel.as_deref(), slack.owners.len())),
        Some((Some("C0987654321"), 2))
    );
    let text = std::fs::read_to_string(env.repo.join(".ovenspring/config.toml")).unwrap();
    assert!(!text.contains("fixture"), "{text}");
    let held = std::fs::read_to_string(&dash.credentials).unwrap();
    assert!(
        held.contains("xoxb-fixture-0001") && held.contains("xapp-fixture-0002"),
        "{held}"
    );
    assert_eq!(
        std::fs::metadata(&dash.credentials)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let read = dash.get("/api/v1/settings");
    assert_eq!(
        read.json()["held"],
        json!([
            {"credential": "slack-bot-token", "ending": "0001"},
            {"credential": "slack-app-token", "ending": "0002"},
        ])
    );
    for body in [&saved.body, &read.body] {
        assert!(!body.contains("fixture"), "{body}");
    }
    assert_eq!(changed(&env.repo), "M .ovenspring/config.toml");
}

#[test]
fn settings_the_factory_refuses_are_shown_and_corrected_in_settings() {
    let env = Env::new();
    env.configure("[roles.lead]\ncli = \"claude\"\nskills = [\"payments-domain\"]\n");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let read = dash.get("/api/v1/settings");
    assert_eq!(read.status, 200, "{}", read.body);
    let problem = read.json()["problem"].as_str().unwrap().to_owned();
    assert!(problem.contains("roles.lead.skills"), "{problem}");

    let saved = dash.put(
        "/api/v1/settings/roles",
        &json!({"role": "lead", "cli": "claude", "model": null, "effort": null, "skills": [], "append": ""}),
    );
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(saved.json()["problem"], Value::Null);
    assert!(Config::load(&env.repo).is_ok());
}

#[test]
fn app_guard_and_review_settings_are_saved_to_the_configuration() {
    let env = Env::new();
    env.configure("");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    dash.connect_github("test-token", env.origin.to_str().unwrap());

    let broken = dash.put(
        "/api/v1/settings/app",
        &json!({"runs": "commands", "setup": "", "start": "exit 3", "ready": ""}),
    );
    assert_eq!(broken.status, 400, "{}", broken.body);
    assert!(broken.json()["errors"]["check"].is_string());
    let mut serving = serving();
    serving["ready"] = json!("");
    let start = serving["start"].clone();
    for (section, body) in [
        ("app", serving),
        ("guard", json!({"deny": ["terraform apply *", " "]})),
        ("review", json!({"bots": ["ai-reviewer[bot]"]})),
    ] {
        let saved = dash.put(&format!("/api/v1/settings/{section}"), &body);
        assert_eq!(saved.status, 200, "{section}: {}", saved.body);
    }

    let config = Config::load(&env.repo).unwrap();
    assert!(config.app.setup.is_some() && !config.app.nothing_to_run);
    assert_eq!(config.app.start.as_deref(), start.as_str());
    assert_eq!(config.app.ready, None);
    assert_eq!(config.guard.deny, ["terraform apply *"]);
    assert_eq!(config.review.bots, ["ai-reviewer[bot]"]);
}

#[test]
fn a_port_count_saved_in_settings_is_kept_and_starts_the_product_only_for_changed_commands() {
    let env = Env::new();
    let starts = env.dir.path().join("starts");
    let recording = |then: &str| {
        format!(
            "echo \"$OVENSPRING_PORTS\" >> '{}'; {then}",
            starts.display()
        )
    };
    let started_with = || -> Vec<usize> {
        std::fs::read_to_string(&starts)
            .unwrap_or_default()
            .lines()
            .map(|ports| ports.split(',').count())
            .collect()
    };
    let commands = |start: &str, count: u32| json!({"runs": "commands", "setup": null, "start": start, "ready": null, "port_count": count});
    let saved_start = recording(&support::serve("\"$OVENSPRING_DATA_DIR\""));
    env.configure(&format!(
        "[app]\nstart = {}\n",
        serde_json::to_string(&saved_start).unwrap()
    ));
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let origin = env.origin.to_str().unwrap();
    dash.connect_github("test-token", origin);
    let put = |body: &Value| dash.put("/api/v1/settings/app", body);
    let kept = || {
        let app = Config::load(&env.repo).unwrap().app;
        (app.start, app.port_count)
    };

    // A fetch is refused while `origin` is not the one the connection was checked for.
    git(&env.repo, &["remote", "set-url", "origin", "/elsewhere"]);
    let count_only = put(&commands(&saved_start, 3));
    assert_eq!(count_only.status, 200, "{}", count_only.body);
    assert_eq!(
        dash.get("/api/v1/settings").json()["config"]["app"]["port_count"],
        3
    );
    assert_eq!(kept(), (Some(saved_start.clone()), 3));
    let unfetched = put(&commands("exit 3", 2));
    assert!(
        unfetched.json()["errors"]["request"].is_string(),
        "changed commands are fetched for: {}",
        unfetched.body
    );
    git(&env.repo, &["remote", "set-url", "origin", origin]);
    assert_eq!(started_with(), [0_usize; 0], "nothing was started");

    let failed = put(&commands(&recording("exit 3"), 2));
    assert_eq!(failed.status, 400, "{}", failed.body);
    assert!(failed.json()["errors"]["check"].is_string());
    assert_eq!(kept(), (Some(saved_start.clone()), 3));

    let changed_start = format!("true; {saved_start}");
    let changed = put(&commands(&changed_start, 2));
    assert_eq!(changed.status, 200, "{}", changed.body);
    assert_eq!(kept(), (Some(changed_start), 2));
    assert_eq!(started_with(), [2, 2], "each check got the count sent");
}

#[test]
fn a_port_count_is_saved_with_nothing_to_run() {
    let env = Env::new();
    env.configure("[app]\nstart = \"pnpm dev\"\n");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });

    let saved = dash.put(
        "/api/v1/settings/app",
        &json!({"runs": "nothing", "port_count": 4}),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    let app = Config::load(&env.repo).unwrap().app;
    assert_eq!(
        (app.start, app.nothing_to_run, app.port_count),
        (None, true, 4)
    );
}

#[test]
fn a_port_count_outside_the_range_is_refused_for_both_answers_before_a_start_or_a_save() {
    let env = Env::new();
    env.configure("[app]\nstart = \"pnpm dev\"\n");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    dash.connect_github("test-token", env.origin.to_str().unwrap());
    let started = env.dir.path().join("started");
    let start = format!("touch '{}'; exit 3", started.display());
    let file = env.repo.join(".ovenspring/config.toml");
    let before = std::fs::read_to_string(&file).unwrap();

    for count in [0, 12_769] {
        for body in [
            json!({"runs": "commands", "setup": null, "start": start, "ready": null, "port_count": count}),
            json!({"runs": "nothing", "port_count": count}),
        ] {
            let refused = dash.put("/api/v1/settings/app", &body);
            assert_eq!(refused.status, 400, "{body}: {}", refused.body);
            assert!(
                refused.json()["errors"]["app.port_count"].is_string(),
                "{body}: {}",
                refused.body
            );
        }
    }

    assert!(!started.exists(), "a refused count started the product");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
}

/// The GitHub connection the last passed check recorded, as stored.
fn recorded_connection(dash: &Dashboard) -> Option<String> {
    std::fs::read_to_string(dash.store.root().join("github-account.json")).ok()
}

fn general_with_token(token: Option<&str>) -> Value {
    json!({"baseBranch": "main", "mergeBy": "factory", "held": {}, "githubToken": token,
           "personReviews": {}, "agreementsPath": "docs/factory/agreements",
           "knowledgePath": "docs/knowledge", "agreementsInRepository": true})
}

#[test]
fn an_origin_the_factorys_git_would_refuse_is_refused_before_the_connection_is_recorded() {
    let env = Env::new();
    env.configure("");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    dash.connect_github("test-token", env.origin.to_str().unwrap());
    let before = recorded_connection(&dash);

    for (origin, expected) in [
        ("git@github.com:acme/storefront.git", "HTTPS"),
        (
            "https://kai:hunter2@github.com/acme/storefront.git",
            "kai:***@github.com",
        ),
    ] {
        git(&env.repo, &["remote", "set-url", "origin", origin]);

        let checked = dash.post(
            "/api/v1/setup/check",
            &json!({"section": "github", "token": null, "baseBranch": "main"}),
        );
        let saved = dash.put("/api/v1/settings/general", &general_with_token(None));
        let fresh = Env::new();
        git(&fresh.repo, &["remote", "set-url", "origin", origin]);
        let connect = Dashboard::with_checks(&fresh, Checks { refuse: None });
        let first_save = connect.put("/api/v1/setup", &setup_request());

        for response in [&checked, &saved, &first_save] {
            assert_eq!(response.status, 400, "{origin}: {}", response.body);
            assert!(
                response.body.contains(expected),
                "{origin}: {}",
                response.body
            );
            assert!(!response.body.contains("hunter2"), "{}", response.body);
        }
        assert_eq!(recorded_connection(&dash), before, "{origin}");
        assert_eq!(recorded_connection(&connect), None, "{origin}");
        assert!(!fresh.repo.join(".ovenspring/config.toml").exists());
    }
}

#[test]
fn a_save_that_fails_partway_leaves_no_connection_the_base_fetch_can_use() {
    let credentials_staging = |dash: &Dashboard| dash.credentials.with_extension("toml.new");
    let record_staging = |dash: &Dashboard| dash.store.root().join("github-account.tmp");
    for (case, blocked, token_after) in [
        (
            "credentials",
            &credentials_staging as &dyn Fn(&Dashboard) -> PathBuf,
            "old-token",
        ),
        ("record", &record_staging, "new-token"),
    ] {
        let env = Env::new();
        env.configure("");
        let fixture = support::git_http::GitHttp::serve(&env.origin);
        let dash = Dashboard::with_checks(&env, Checks { refuse: None });
        dash.connect_github("old-token", &fixture.url);
        let elsewhere = env.dir.path().join("elsewhere.git");
        git(
            env.dir.path(),
            &["init", "-q", "--bare", elsewhere.to_str().unwrap()],
        );
        git(
            &env.repo,
            &["remote", "set-url", "origin", elsewhere.to_str().unwrap()],
        );
        std::fs::create_dir_all(blocked(&dash)).unwrap();

        let saved = dash.put(
            "/api/v1/settings/general",
            &general_with_token(Some("new-token")),
        );
        git(&env.repo, &["remote", "set-url", "origin", &fixture.url]);
        let fetched = dash.put(
            "/api/v1/settings/app",
            &json!({"runs": "commands", "setup": "", "start": "exit 3", "ready": ""}),
        );

        assert_eq!(saved.status, 500, "{case}: {}", saved.body);
        let held = ovenspring_store::credentials::read(&dash.credentials).unwrap();
        assert_eq!(held.github.token.as_deref(), Some(token_after), "{case}");
        assert_eq!(recorded_connection(&dash), None, "{case}");
        assert_eq!(fetched.status, 400, "{case}: {}", fetched.body);
        assert!(
            fetched.json()["errors"]["request"]
                .as_str()
                .is_some_and(|why| why.contains("Settings › GitHub and issue tracker")),
            "{case}: {}",
            fetched.body
        );
        assert_eq!(
            fixture.requests(),
            0,
            "{case}: the connected repository was contacted"
        );
    }

    let fresh = Env::new();
    let connect = Dashboard::with_checks(&fresh, Checks { refuse: None });
    std::fs::create_dir_all(connect.credentials.with_extension("toml.new")).unwrap();
    let mut request = setup_request();
    request["github"]["token"] = json!("new-token");

    let failed = connect.put("/api/v1/setup", &request);

    assert_eq!(failed.status, 500, "{}", failed.body);
    assert_eq!(recorded_connection(&connect), None);
    assert!(!fresh.repo.join(".ovenspring/config.toml").exists());
}

#[test]
fn what_a_person_reviews_and_the_agreements_and_knowledge_folders_are_saved_from_settings() {
    let env = Env::new();
    env.configure("");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let general = |reviews: Value, folder: &str| {
        json!({"baseBranch": "main", "mergeBy": "factory", "held": {}, "githubToken": null,
               "personReviews": reviews, "agreementsPath": "docs/factory/agreements/",
               "knowledgePath": folder, "agreementsInRepository": true})
    };

    let saved = dash.put(
        "/api/v1/settings/general",
        &general(
            json!({"payments": " How customers are charged "}),
            "docs/knowledge/",
        ),
    );
    let outside = dash.put("/api/v1/settings/general", &general(json!({}), "../notes"));
    let wordless = dash.put(
        "/api/v1/settings/general",
        &general(json!({"payments": ""}), "docs/knowledge"),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    let config = Config::load(&env.repo).unwrap();
    assert!(config.agreements.in_repository);
    assert_eq!(config.agreements.path, "docs/factory/agreements");
    assert_eq!(config.knowledge.path, "docs/knowledge");
    assert_eq!(
        config.person_reviews.get("payments").map(String::as_str),
        Some("How customers are charged")
    );
    assert_eq!(outside.status, 400, "{}", outside.body);
    assert!(
        outside.json()["errors"]["knowledge.path"].is_string(),
        "{}",
        outside.body
    );
    assert_eq!(wordless.status, 400, "{}", wordless.body);
    assert!(
        wordless.json()["errors"]["person_reviews"].is_string(),
        "{}",
        wordless.body
    );
}

#[test]
fn keeping_the_agreements_and_knowledge_only_on_this_machine_is_saved_from_settings() {
    let env = Env::new();
    env.configure("");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let mut on_this_machine = general_with_token(None);
    on_this_machine["agreementsInRepository"] = json!(false);

    let kept = dash.put("/api/v1/settings/general", &on_this_machine);

    assert_eq!(kept.status, 200, "{}", kept.body);
    assert_eq!(
        kept.json()["config"]["agreements"]["in_repository"],
        json!(false),
        "{}",
        kept.body
    );
    let config = Config::load(&env.repo).unwrap();
    assert!(!config.agreements.in_repository);
    assert_eq!(config.agreements.path, "docs/factory/agreements");
    assert_eq!(config.knowledge.path, "docs/knowledge");
    let text = std::fs::read_to_string(env.repo.join(".ovenspring/config.toml")).unwrap();
    let agreements = text
        .split("\n[")
        .find(|table| table.starts_with("agreements]"))
        .unwrap_or_else(|| panic!("no [agreements] in {text}"));
    assert!(
        agreements
            .lines()
            .any(|line| line == "in_repository = false"),
        "{text}"
    );
}

/// A dashboard opened before the daemon was upgraded sends the general section without
/// `agreementsInRepository`; the save still applies, and the place configured stays.
#[test]
fn a_general_save_without_the_storage_choice_keeps_the_agreements_on_this_machine() {
    let env = Env::new();
    env.configure("[agreements]\nin_repository = false\n");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let mut previous = general_with_token(None);
    previous["baseBranch"] = json!("trunk");
    previous
        .as_object_mut()
        .unwrap()
        .remove("agreementsInRepository");

    let saved = dash.put("/api/v1/settings/general", &previous);

    assert_eq!(saved.status, 200, "{}", saved.body);
    let config = Config::load(&env.repo).unwrap();
    assert_eq!(config.repo.base_branch, "trunk");
    assert!(!config.agreements.in_repository);
}

#[test]
fn a_prototype_is_served_sandboxed_from_its_issue_worktree_only() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let page = "<!doctype html><title>Orders</title><p>Every order, newest first.</p>";
    let assets = dash
        .store
        .worktree("ACME-130")
        .join("docs/ui-spec/assets/orders");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("prototype.html"), page).unwrap();
    std::fs::write(dash.store.root().join("outside.html"), "not the prototype").unwrap();
    std::fs::create_dir_all(dash.store.worktree("ACME-131")).unwrap();
    let issue = |key: &str, path: &str| {
        let out = dash.store.root().join(format!("{key}-prototype.json"));
        std::fs::write(&out, json!({"path": path}).to_string()).unwrap();
        let mut record = IssueRecord::new(key, "Orders", vec![], support::SPRINT);
        record
            .outputs
            .insert("prototype".into(), out.display().to_string());
        dash.store
            .write_record(&format!("issues/{key}.json"), &record)
            .unwrap();
    };
    issue("ACME-130", "docs/ui-spec/assets/orders/prototype.html");
    issue("ACME-131", "../../outside.html");

    let served = dash.get("/api/v1/issues/ACME-130/prototype");
    let detail = dash.get("/api/v1/issues/ACME-130").json();
    let escaped = dash.get("/api/v1/issues/ACME-131/prototype");

    assert_eq!(
        (
            served.status,
            served.header("content-type"),
            served.header("content-security-policy"),
            served.body.as_str(),
        ),
        (
            200,
            Some("text/html; charset=utf-8"),
            Some("sandbox allow-scripts allow-forms; form-action 'none'"),
            page
        ),
        "the page runs in an opaque origin, away from the dashboard's API"
    );
    assert_eq!(detail["prototype"], true);
    assert_eq!(escaped.status, 404, "{}", escaped.body);
}

/// Puts `content` at `path` as the install script does: written beside it, then moved over it in
/// one step.
fn install(path: &Path, content: &[u8]) {
    let next = path.with_file_name(".ovenspring.new");
    std::fs::write(&next, content).unwrap();
    std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::rename(&next, path).unwrap();
}

#[test]
fn the_version_answer_offers_a_newer_release_then_a_restart_once_it_is_installed() {
    let temp = tempfile::tempdir().unwrap();
    let installed = temp.path().join("bin/ovenspring");
    std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
    install(
        &installed,
        &std::fs::read(env!("CARGO_BIN_EXE_ovenspring")).unwrap(),
    );
    let running = env!("CARGO_PKG_VERSION");
    let dash = Dashboard::read_only(temp.path(), support::versions(installed.clone(), "v99.0.0"));
    let version = || dash.get("/api/v1/version").json();

    let offered = wait_until(|| !version()["update"].is_null());
    assert!(offered, "no update offered: {}", version());
    assert_eq!(
        version(),
        json!({"running": running, "update": {"kind": "available", "version": "99.0.0"}}),
        "(a) the installed executable is the running version, and the release is newer"
    );

    install(&installed, b"#!/bin/sh\necho 'ovenspring 99.0.0'\n");

    assert_eq!(
        version(),
        json!({"running": running, "update": {"kind": "restart", "version": "99.0.0"}}),
        "(b) the release is installed and waits for a restart"
    );
}

const YEAR_OF_LINES: usize = 130_000;
/// The poll bounds the release build the owner runs; the unoptimized build `cargo test` makes was
/// measured about ten times slower. A factor below that ratio still fails before the release build
/// would miss a poll, while leaving room for a shared CI runner's variance.
const UNOPTIMIZED_ALLOWANCE: u32 = if cfg!(debug_assertions) { 4 } else { 1 };

#[test]
fn the_events_page_answers_within_a_poll_over_a_year_of_lines() {
    let temp = tempfile::tempdir().unwrap();
    let dash = Dashboard::read_only(temp.path(), support::no_new_version());
    let mut lines = Vec::with_capacity(YEAR_OF_LINES);
    for i in 0..YEAR_OF_LINES {
        let line = if i % 100 == 0 {
            json!({"event": "service-unreachable", "operation": "reading the tracker", "why": "no-connection",
                   "tracker": "linear", "at": "2026-11-27T04:00:00Z",
                   "failure": {"key": "tracker-unreachable", "since": "2026-11-27T04:00:00Z",
                               "cause": "no answer", "start": i == 0, "notice": "waiting"}})
        } else {
            json!({"event": "pushed", "issue": format!("ACME-{}", i % 400), "sha": format!("{i:040x}"),
                   "at": "2026-11-27T04:00:00Z"})
        };
        lines.push(line.to_string());
    }
    let text = lines.join("\n");
    std::fs::write(dash.store.root().join("events.jsonl"), &text).unwrap();

    // Every hundredth line belongs to the same error, folded into its first row.
    let failures = YEAR_OF_LINES / 100;
    let timed = |path: &str| {
        let started = std::time::Instant::now();
        let answer = dash.get(path);
        let took = started.elapsed();
        eprintln!(
            "{path}: {took:?} over {YEAR_OF_LINES} lines ({} bytes)",
            text.len()
        );
        assert_eq!(answer.status, 200, "{path}");
        assert!(
            took < std::time::Duration::from_secs(5) * UNOPTIMIZED_ALLOWANCE,
            "{path} took {took:?}, longer than the page's poll (x{UNOPTIMIZED_ALLOWANCE} unoptimized)"
        );
        let page = answer.json();
        assert_eq!(page["unreadable"], false, "{path}");
        page
    };
    assert_eq!(
        timed("/api/v1/events")["lines"][0]["seq"],
        YEAR_OF_LINES - 1
    );
    assert_eq!(
        timed("/api/v1/events?show=errors")["lines"][0]["error"]["times"],
        failures
    );
    assert_eq!(
        timed("/api/v1/events?from=0")["lines"]
            .as_array()
            .unwrap()
            .len(),
        YEAR_OF_LINES - failures + 1
    );
}

#[test]
fn an_unsettled_security_round_is_served_with_the_security_review_as_its_feedback() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    dash.store
        .write_record(
            "sprint.json",
            &SprintState {
                id: "20261128-0900".into(),
                stage: SprintStage::Running,
                plan: None,
                review: None,
                agreements_pr: None,
                agreements_url: None,
                agreements_need_approval: false,
                agreements_pushed_at: None,
                started_at: Some("2026-11-28T09:00:00Z".into()),
                ended_at: None,
                failed: None,
                failure: None,
                resume: None,
                proposed_toward: None,
            },
        )
        .unwrap();
    let mut r = IssueRecord::new("ACME-170", "Title of ACME-170", vec![], "20261128-0900");
    r.flow.stage = Stage::Exception {
        cause: Cause::Unsettled {
            step: Step::CodeReview,
        },
        resume: None,
    };
    r.flow.round.correcting = [Review::SecurityReview].into();
    dash.store.write_record("issues/ACME-170.json", &r).unwrap();

    let o = dash.get("/api/v1/overview").json();

    let issue = o["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "ACME-170")
        .unwrap();
    let now = &issue["now"];
    assert_eq!(now["section"], "in-progress");
    assert_eq!(
        now["problem"],
        json!({"cause": "unsettled", "step": "code-review"})
    );
    assert_eq!(now["feedback"], json!(["security-review"]));
    assert_eq!(now["activity"], Value::Null);
}

fn identity_record(dash: &Dashboard) -> Option<Value> {
    let text = std::fs::read_to_string(dash.store.root().join("github-identity.json")).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

#[test]
fn saving_a_github_token_records_its_account() {
    // Hex SHA-256 of each token, from `printf %s <token> | shasum -a 256`.
    const EARLIER_TOKEN: &str = "6e43b832ac43cb66ba6d8e9f3c092da1e06ca23f9a15ccd7833e9e3c1127ccd5";
    const LATER_TOKEN: &str = "f184685c9b8daabe4768f63108afb91e4b8fe62998e3146a28426a64c9e22a5c";
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let mut connect = setup_request();
    connect["github"]["token"] = json!("earlier-token");
    let connected = dash.put("/api/v1/setup", &connect);
    assert_eq!(connected.status, 200, "{}", connected.body);
    assert_eq!(
        identity_record(&dash),
        Some(json!({"token_sha256": EARLIER_TOKEN, "login": "kai", "id": 4242}))
    );

    let saved = dash.put(
        "/api/v1/settings/general",
        &general_with_token(Some("later-token")),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(
        identity_record(&dash),
        Some(json!({"token_sha256": LATER_TOKEN, "login": "mira", "id": 5151}))
    );
}

// ---------------------------------------------------------------------------------------------
// GH-192 dashboard owner journey: integration skeletons (comments only until implemented).
//
// Governing sources: docs/design/dashboard-owner-journey-design.md (§ Data Contracts, § Test
// Boundaries, § Verification Strategy > Early Verification Point and Output Comparison) and
// docs/prd/dashboard-owner-journey-prd.md (AC-112–128).
//
// Boundary for every test below: the real `ovenspring_server` router started by
// `support::dashboard::Dashboard` over a temporary repository and isolated `Store`, real
// config/credential/record readers and writers, real serde. Only provider checks are
// substituted, through the `Checks` (`SetupChecks`) stand-in above; extend it to record which
// checks ran when a test asserts check selection. Compare credentials inside the test without
// printing them.
//
// Logic cases (dependency traversal shapes, repetition/correction counting rules, price sums,
// review-visibility states, timeline ordering) are owned by unit tests beside
// crates/daemon/src/{overview,history,events,sprint}.rs. The tests here keep one representative
// case each and prove wiring, serialization, masking and persistence through HTTP.
//
// Already covered elsewhere, keep as is: prototype selection by sprint and 404 for an absent
// explicit copy (issue_record_lifetime_int.rs), per-sprint issue pages and launches of a reopened
// key (issue_record_lifetime_int.rs: each_sprints_page_of_a_key_worked_twice_shows_only_that_runs_work),
// masked issue/sprint export (export_int.rs, issue_record_lifetime_int.rs), cancellation guards,
// local Host rejection, JSON-only writes and prototype sandbox headers (this file), legacy
// settings sections (this file and launch_int.rs).
// ---------------------------------------------------------------------------------------------

/// Roles and shared agent settings with known values, for the role and access tasks to change.
const ROLES_AND_ACCESS: &str = r#"
[roles.lead]
cli = "codex"
model = "gpt-lead"
[roles.executor]
cli = "codex"
model = "gpt-executor"
effort = "high"
[roles.reviewer]
cli = "claude"
model = "claude-reviewer"
skills = ["style-guide"]
append = "Quote the line."
[roles.analyzer]
cli = "claude"
[agents]
permissions = "bypass"
mcp = ["chrome-devtools"]
[guard]
deny = ["npm publish"]
"#;

/// Puts a repository skill where Claude Code loads it.
fn claude_skill(repo: &Path, name: &str) {
    let dir = repo.join(".claude/skills").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: {name}.\n---\n"),
    )
    .unwrap();
}

fn config_bytes(repo: &Path) -> Vec<u8> {
    std::fs::read(repo.join(".ovenspring/config.toml")).unwrap()
}

#[test]
fn a_role_edits_save_refused_on_the_second_role_writes_neither_and_the_corrected_save_writes_both()
{
    let env = Env::new();
    claude_skill(&env.repo, "style-guide");
    claude_skill(&env.repo, "security-review");
    env.configure(ROLES_AND_ACCESS);
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let before = config_bytes(&env.repo);
    let reviewer = json!({"role": "reviewer", "cli": "claude", "model": " claude-later ",
        "effort": "max", "skills": ["style-guide", "security-review"], "append": " Quote the line.\nName the rule. "});
    let executor = |skill: &str| {
        json!({"role": "executor", "cli": "claude", "model": "", "effort": null,
            "skills": [skill], "append": ""})
    };

    let refused = dash.put(
        "/api/v1/settings/role-edits",
        &json!({"roles": [reviewer, executor("invoice-tests")]}),
    );
    assert_eq!(refused.status, 400, "{}", refused.body);
    let errors = refused.json()["errors"].clone();
    assert!(
        errors["roles.executor.skills"]
            .as_str()
            .is_some_and(|why| why.contains("invoice-tests")),
        "{errors}"
    );
    assert_eq!(
        config_bytes(&env.repo),
        before,
        "the reviewer's change was written"
    );

    let saved = dash.put(
        "/api/v1/settings/role-edits",
        &json!({"roles": [reviewer, executor("security-review")]}),
    );
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(
        saved.json()["config"]["roles"]["reviewer"]["model"],
        "claude-later"
    );
    let config = Config::load(&env.repo).unwrap();
    let reviewer = config.roles.get(Role::Reviewer);
    assert_eq!(
        (
            reviewer.cli,
            reviewer.model.as_deref(),
            reviewer.effort.as_deref(),
            reviewer.skills.clone(),
            reviewer.append.as_str()
        ),
        (
            Cli::Claude,
            Some("claude-later"),
            Some("max"),
            vec!["style-guide".to_owned(), "security-review".to_owned()],
            "Quote the line.\nName the rule."
        )
    );
    let executor = config.roles.get(Role::Executor);
    assert_eq!(
        (
            executor.cli,
            executor.model.as_deref(),
            executor.effort.as_deref(),
            executor.skills.clone()
        ),
        (Cli::Claude, None, None, vec!["security-review".to_owned()])
    );
    let lead = config.roles.get(Role::Lead);
    assert_eq!(
        (lead.cli, lead.model.as_deref()),
        (Cli::Codex, Some("gpt-lead"))
    );
    assert_eq!(config.roles.get(Role::Analyzer).cli, Cli::Claude);
    assert_eq!(
        serde_json::to_value(&config.agents).unwrap(),
        json!({"permissions": "bypass", "mcp": ["chrome-devtools"]})
    );
    assert_eq!(config.guard.deny, ["npm publish"]);
}

#[test]
fn an_access_save_that_leaves_out_a_shared_field_writes_nothing() {
    let env = Env::new();
    env.configure(ROLES_AND_ACCESS);
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let before = config_bytes(&env.repo);

    for body in [
        json!({"agents": {"permissions": "auto", "mcp": []}, "guard": {}}),
        json!({"agents": {"permissions": "auto"}, "guard": {"deny": []}}),
        json!({"agents": {"mcp": []}, "guard": {"deny": []}}),
    ] {
        let refused = dash.put("/api/v1/settings/access", &body);
        assert_eq!(refused.status, 400, "{body}: {}", refused.body);
    }
    assert_eq!(config_bytes(&env.repo), before);
}

#[test]
fn a_malformed_settings_save_does_not_repeat_what_was_submitted() {
    let env = Env::new();
    env.configure(ROLES_AND_ACCESS);
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let pasted = "lin_api_pastedvalue0123456789";

    let refused = dash.put(
        "/api/v1/settings/connections",
        &json!({"github": null, "tracker": {"kind": pasted}}),
    );

    assert_eq!(refused.status, 400, "{}", refused.body);
    assert!(
        refused.json()["errors"]["request"].is_string(),
        "{}",
        refused.body
    );
    assert!(!refused.body.contains(pasted), "{}", refused.body);
}

#[test]
fn a_role_edits_save_naming_no_role_or_one_role_twice_writes_nothing() {
    let env = Env::new();
    env.configure(ROLES_AND_ACCESS);
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let before = config_bytes(&env.repo);
    let lead = json!({"role": "lead", "cli": "claude", "model": null, "effort": null,
        "skills": [], "append": ""});

    for body in [json!({"roles": []}), json!({"roles": [lead, lead]})] {
        let refused = dash.put("/api/v1/settings/role-edits", &body);
        assert_eq!(refused.status, 400, "{body}: {}", refused.body);
        assert!(
            refused.json()["errors"]["request"].is_string(),
            "{}",
            refused.body
        );
    }
    assert_eq!(config_bytes(&env.repo), before);
}

#[test]
fn the_access_task_saves_only_the_shared_agent_settings_and_keeps_a_selected_missing_server() {
    let env = Env::new();
    claude_skill(&env.repo, "style-guide");
    env.configure(ROLES_AND_ACCESS);
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let roles_before = Config::load(&env.repo).unwrap().roles;
    let before = config_bytes(&env.repo);

    let unknown = dash.put(
        "/api/v1/settings/access",
        &json!({"agents": {"permissions": "auto", "mcp": []}, "guard": {"deny": []},
                "roles": {}}),
    );
    assert_eq!(unknown.status, 400, "{}", unknown.body);
    assert_eq!(config_bytes(&env.repo), before);

    let saved = dash.put(
        "/api/v1/settings/access",
        &json!({"agents": {"permissions": "auto", "mcp": ["docs", "chrome-devtools"]},
                "guard": {"deny": ["terraform apply *", " ", "npm publish"]}}),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    let config = Config::load(&env.repo).unwrap();
    assert_eq!(
        serde_json::to_value(&config.agents).unwrap(),
        json!({"permissions": "auto", "mcp": ["docs", "chrome-devtools"]})
    );
    assert_eq!(config.guard.deny, ["terraform apply *", "npm publish"]);
    assert_eq!(config.roles, roles_before);
}

/// Merge rules, storage folders, Slack and three kinds a person reviews, for the task saves below
/// to change from one known baseline.
const TASK_BASELINE: &str = r#"
[person_reviews]
payments = "When we charge a customer."
pricing = "The plans and prices customers see."
refunds = "When we refund."
[agreements]
path = "docs/factory/agreements"
[knowledge]
path = "docs/knowledge"
[review]
bots = ["old-bot[bot]"]
"#;

/// Two repositories configured alike, each with its own dashboard and the checks it ran: one saved
/// through a new task, the other through the legacy sections it replaces.
fn twin_dashboards(extra: &str) -> [(Env, Dashboard, Ran); 2] {
    [(), ()].map(|()| {
        let env = Env::new();
        env.configure(extra);
        let (dash, ran) = recorded_dashboard(&env, None);
        (env, dash, ran)
    })
}

fn put_ok(dash: &Dashboard, section: &str, body: &Value) {
    let saved = dash.put(&format!("/api/v1/settings/{section}"), body);
    assert_eq!(saved.status, 200, "{section}: {}", saved.body);
}

#[test]
fn the_limits_task_keeps_round_limits_and_escalation_apart_and_blank_optionals_off() {
    let env = Env::new();
    env.configure("[limits]\nreview_rounds = 4\nfix_ci_rounds = 5\nescalation = 2\n");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });

    put_ok(
        &dash,
        "limits",
        &json!({"issues_at_once": 3, "review_rounds": null, "fix_ci_rounds": null,
                "escalation": 3}),
    );

    assert_eq!(
        serde_json::to_value(Config::load(&env.repo).unwrap().limits).unwrap(),
        json!({"issues_at_once": 3, "escalation": 3})
    );
}

#[test]
fn the_merging_task_writes_what_general_and_review_wrote_and_leaves_storage_and_the_token() {
    let [(new_env, new, new_ran), (legacy_env, legacy, legacy_ran)] =
        twin_dashboards(TASK_BASELINE);
    let held = vec!["db/migrations/**".to_owned(), " ".to_owned()];
    let reviews = json!({"payments": " When we charge a customer. ", "refunds": "When we refund."});

    put_ok(
        &new,
        "merging",
        &json!({"baseBranch": "trunk", "mergeBy": "owner", "held": {"schema": held},
                "personReviews": reviews, "bots": ["ai-reviewer[bot]", " "]}),
    );
    put_ok(
        &legacy,
        "general",
        &json!({"baseBranch": "trunk", "mergeBy": "owner", "held": {"schema": held},
                "personReviews": reviews, "agreementsPath": "docs/factory/agreements",
                "knowledgePath": "docs/knowledge", "agreementsInRepository": true,
                "githubToken": null}),
    );
    put_ok(
        &legacy,
        "review",
        &json!({"bots": ["ai-reviewer[bot]", " "]}),
    );

    let base_check = [(
        "github",
        json!({"token": "kept-token", "baseBranch": "trunk"}),
    )];
    assert_eq!(*new_ran.lock().unwrap(), base_check);
    assert_eq!(*legacy_ran.lock().unwrap(), base_check);
    let config = Config::load(&new_env.repo).unwrap();
    assert_eq!(config, Config::load(&legacy_env.repo).unwrap());
    assert_eq!(config.repo.base_branch, "trunk");
    assert_eq!(config.merge.by, MergeBy::Owner);
    assert_eq!(
        serde_json::to_value(&config.held).unwrap(),
        json!({"schema": {"paths": ["db/migrations/**"]}})
    );
    assert_eq!(
        serde_json::to_value(&config.person_reviews).unwrap(),
        json!({"payments": "When we charge a customer.", "refunds": "When we refund."})
    );
    assert_eq!(config.review.bots, ["ai-reviewer[bot]"]);
    assert_eq!(config.agreements.path, "docs/factory/agreements");
    let token = ovenspring_store::credentials::read(&new.credentials).unwrap();
    assert_eq!(token.github.token.as_deref(), Some("kept-token"));
}

#[test]
fn the_storage_task_writes_both_folders_only_for_the_repository_and_keeps_them_otherwise() {
    for (body, legacy_storage, kept, agreements) in [
        (
            json!({"agreementsInRepository": true,
                   "agreementsPath": " docs/memory/agreements/ ",
                   "knowledgePath": "docs/memory/knowledge"}),
            json!([true, "docs/memory/agreements/", "docs/memory/knowledge"]),
            true,
            "docs/memory/agreements",
        ),
        (
            json!({"agreementsInRepository": false}),
            json!([false, "docs/factory/agreements", "docs/knowledge"]),
            false,
            "docs/factory/agreements",
        ),
    ] {
        let [(new_env, new, _), (legacy_env, legacy, _)] = twin_dashboards(TASK_BASELINE);

        put_ok(&new, "storage", &body);
        put_ok(
            &legacy,
            "general",
            &json!({"baseBranch": "main", "mergeBy": "factory", "held": {},
                    "personReviews": {"payments": "When we charge a customer.",
                                      "pricing": "The plans and prices customers see.",
                                      "refunds": "When we refund."},
                    "agreementsInRepository": legacy_storage[0],
                    "agreementsPath": legacy_storage[1], "knowledgePath": legacy_storage[2],
                    "githubToken": null}),
        );

        let config = Config::load(&new_env.repo).unwrap();
        assert_eq!(config, Config::load(&legacy_env.repo).unwrap(), "{body}");
        assert_eq!(config.agreements.in_repository, kept, "{body}");
        assert_eq!(config.agreements.path, agreements, "{body}");
    }

    let [(env, dash, _), _] = twin_dashboards(TASK_BASELINE);
    let before = config_bytes(&env.repo);
    for body in [
        json!({"agreementsInRepository": true, "agreementsPath": "docs/a"}),
        json!({"agreementsInRepository": false, "agreementsPath": "docs/a",
               "knowledgePath": "docs/k"}),
    ] {
        let refused = dash.put("/api/v1/settings/storage", &body);
        assert_eq!(refused.status, 400, "{body}: {}", refused.body);
        assert!(refused.json()["errors"]["request"].is_string(), "{body}");
    }
    assert_eq!(config_bytes(&env.repo), before);
}

#[test]
fn the_communication_task_writes_what_the_ways_and_notices_sections_wrote() {
    let [(new_env, new, _), (legacy_env, legacy, _)] = twin_dashboards(TASK_BASELINE);

    put_ok(
        &new,
        "communication",
        &json!({"ways": ["session"], "slack": null, "notices": {"errors": false}}),
    );
    put_ok(
        &legacy,
        "ways",
        &json!({"ways": ["session"], "slack": null}),
    );
    put_ok(&legacy, "notices", &json!({"errors": false}));

    let config = Config::load(&new_env.repo).unwrap();
    assert_eq!(config, Config::load(&legacy_env.repo).unwrap());
    assert_eq!(
        serde_json::to_value(&config.owner.ways).unwrap(),
        json!(["session"])
    );
    assert!(!config.notices.errors);
    assert_eq!(
        config.slack.as_ref().and_then(|s| s.channel.as_deref()),
        Some("C0123456789"),
        "Slack's connection is kept for a return"
    );
}

#[test]
fn a_communication_slack_edit_is_checked_and_written_as_the_slack_and_notices_sections_did() {
    let [(new_env, new, new_ran), (legacy_env, legacy, legacy_ran)] =
        twin_dashboards(TASK_BASELINE);
    let direct = json!({"place": "direct-message", "channel": "C0123456789",
                        "owners": ["U0234567890"], "botToken": "xoxb-new", "appToken": null});

    put_ok(
        &new,
        "communication",
        &communication(&json!(["slack"]), &direct, false),
    );
    put_ok(&legacy, "slack", &direct);
    put_ok(&legacy, "notices", &json!({"errors": false}));

    let slack_check = [(
        "slack",
        json!({"place": "direct-message", "channel": "C0123456789", "owner": "U0234567890",
               "botToken": "xoxb-new", "appToken": "xapp-kept"}),
    )];
    assert_eq!(*new_ran.lock().unwrap(), slack_check);
    assert_eq!(*legacy_ran.lock().unwrap(), slack_check);
    let config = Config::load(&new_env.repo).unwrap();
    assert_eq!(config, Config::load(&legacy_env.repo).unwrap());
    assert_eq!(
        config.chosen_slack(),
        Some(&SlackConfig {
            place: SlackPlace::DirectMessage,
            channel: Some("C0123456789".into()),
            owners: vec!["U0234567890".into()],
        })
    );
    assert!(!config.notices.errors);
    let held = ovenspring_store::credentials::read(&new.credentials).unwrap();
    assert_eq!(
        held,
        ovenspring_store::credentials::read(&legacy.credentials).unwrap()
    );
    assert_eq!(
        (
            held.slack.bot_token.as_deref(),
            held.slack.app_token.as_deref()
        ),
        (Some("xoxb-new"), Some("xapp-kept"))
    );
}

/// Each check a save ran, in order: its section and the values the check was given, so a check
/// made with anything but the candidate's token, base branch, key, team or Slack details shows.
type Ran = Arc<std::sync::Mutex<Vec<(&'static str, Value)>>>;

/// The sections of the checks a save ran, in order.
fn sections(ran: &Ran) -> Vec<&'static str> {
    ran.lock()
        .unwrap()
        .iter()
        .map(|(section, _)| *section)
        .collect()
}

/// `Checks`, recording each check it answers.
struct Recorded {
    checks: Checks,
    ran: Ran,
}

impl Recorded {
    fn ran(&self, section: &'static str, given: Value) {
        self.ran.lock().unwrap().push((section, given));
    }
}

impl SetupChecks for Recorded {
    fn tracker(
        &self,
        repo: &Path,
        t: &TrackerSetup,
        github: Option<&str>,
    ) -> Result<String, String> {
        let tracker = match t {
            TrackerSetup::Linear { team, api_key } => json!({"team": team, "apiKey": api_key}),
            TrackerSetup::Github => json!("github"),
        };
        self.ran(
            "tracker",
            json!({"tracker": tracker, "githubToken": github}),
        );
        self.checks.tracker(repo, t, github)
    }
    fn slack(&self, slack: &SlackSetup) -> Result<String, SlackRefusal> {
        self.ran(
            "slack",
            json!({"place": slack.place, "channel": slack.channel, "owner": slack.owner,
                   "botToken": slack.bot_token, "appToken": slack.app_token}),
        );
        self.checks.slack(slack)
    }
    fn github(
        &self,
        repo: &Path,
        token: Option<&str>,
        base: &str,
    ) -> Result<CheckedGitHub, String> {
        self.ran("github", json!({"token": token, "baseBranch": base}));
        self.checks.github(repo, token, base)
    }
}

/// A dashboard whose checks are recorded, with Slack, GitHub and Linear credentials held, and the
/// GitHub token's checked connection and account recorded as a passed check leaves them.
fn recorded_dashboard(env: &Env, refuse: Option<&'static str>) -> (Dashboard, Ran) {
    let ran = Ran::default();
    let dash = Dashboard::with_checks(
        env,
        Recorded {
            checks: Checks { refuse },
            ran: Arc::clone(&ran),
        },
    );
    let mut held = ovenspring_store::credentials::Credentials::default();
    held.slack.bot_token = Some("xoxb-kept".into());
    held.slack.app_token = Some("xapp-kept".into());
    held.linear.api_key = Some("lin_api_kept".into());
    ovenspring_store::credentials::write(&dash.credentials, &held).unwrap();
    let remote = env.origin.to_str().unwrap();
    dash.connect_github("kept-token", remote);
    TokenAccount::new(
        GitRemote {
            url: remote,
            token: "kept-token",
        },
        &checked_account("kept-token"),
    )
    .record(&dash.store)
    .unwrap();
    (dash, ran)
}

/// What a connection save may write, as stored: the configuration, the credentials, which
/// connections wait for a save, the checked connection and the token's account.
fn connection_files(env: &Env, dash: &Dashboard) -> [Option<Vec<u8>>; 5] {
    let store = dash.store.root();
    [
        env.repo.join(".ovenspring/config.toml"),
        dash.credentials.clone(),
        store.join("connection-save-state.json"),
        store.join("github-account.json"),
        store.join("github-identity.json"),
    ]
    .map(|path| std::fs::read(path).ok())
}

fn set_pending(dash: &Dashboard, slack: bool, tracker: bool) {
    std::fs::write(
        dash.store.root().join("connection-save-state.json"),
        json!({"slack": slack, "tracker": tracker}).to_string(),
    )
    .unwrap();
}

fn pending(dash: &Dashboard) -> Option<Value> {
    let text =
        std::fs::read_to_string(dash.store.root().join("connection-save-state.json")).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

fn linear(team: &str, key: Option<&str>) -> Value {
    json!({"kind": "linear", "team": team, "filter": null, "depth": 1, "apiKey": key})
}

fn communication(ways: &Value, slack: &Value, errors: bool) -> Value {
    json!({"ways": ways, "slack": slack, "notices": {"errors": errors}})
}

#[test]
fn a_notices_only_communication_save_makes_no_slack_check_while_slack_would_refuse() {
    let env = Env::new();
    env.configure("");
    let (dash, ran) = recorded_dashboard(&env, Some("slack"));
    let held = std::fs::read(&dash.credentials).unwrap();

    let saved = dash.put(
        "/api/v1/settings/communication",
        &communication(&json!(["slack"]), &Value::Null, false),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    let config = Config::load(&env.repo).unwrap();
    assert!(!config.notices.errors);
    assert_eq!(
        config.chosen_slack(),
        Some(&SlackConfig {
            place: SlackPlace::Channel,
            channel: Some("C0123456789".into()),
            owners: vec!["U0123456789".into()],
        })
    );
    assert_eq!(std::fs::read(&dash.credentials).unwrap(), held);
    assert!(sections(&ran).is_empty(), "{:?}", sections(&ran));
}

#[test]
fn a_communication_save_adding_slack_without_its_details_or_a_direct_message_without_one_member_writes_nothing()
 {
    let env = Env::new();
    env.configure("[owner]\nways = [\"session\"]\n");
    let (dash, ran) = recorded_dashboard(&env, None);
    let before = connection_files(&env, &dash);
    let direct = |owners: Value| {
        json!({"place": "direct-message", "channel": "C0123456789", "owners": owners,
               "botToken": null, "appToken": null})
    };

    for (body, key) in [
        (
            communication(&json!(["slack", "session"]), &Value::Null, true),
            "slack",
        ),
        (
            communication(&json!(["slack"]), &direct(json!([])), true),
            "slack.owners",
        ),
        (
            communication(
                &json!(["slack"]),
                &direct(json!(["U0123456789", "U0234567890"])),
                true,
            ),
            "slack.owners",
        ),
    ] {
        let refused = dash.put("/api/v1/settings/communication", &body);

        assert_eq!(refused.status, 400, "{body}: {}", refused.body);
        assert!(
            refused.json()["errors"][key].is_string(),
            "{body}: {}",
            refused.body
        );
    }
    assert_eq!(connection_files(&env, &dash), before);
    assert!(sections(&ran).is_empty(), "{:?}", sections(&ran));
}

#[test]
fn a_connections_save_of_the_tracker_alone_runs_only_its_check_and_writes_what_tracker_wrote() {
    let env = Env::new();
    env.configure("");
    let (dash, ran) = recorded_dashboard(&env, Some("github"));
    let [_, _, _, account, identity] = connection_files(&env, &dash);
    assert!(identity.is_some(), "the kept token's account is recorded");

    let saved = dash.put(
        "/api/v1/settings/connections",
        &json!({"github": null, "tracker": linear("ACME", Some("lin_api_new"))}),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(sections(&ran), ["tracker"]);
    let held = ovenspring_store::credentials::read(&dash.credentials).unwrap();
    assert_eq!(held.linear.api_key.as_deref(), Some("lin_api_new"));
    assert_eq!(held.github.token.as_deref(), Some("kept-token"));
    let [_, _, flags, account_after, identity_after] = connection_files(&env, &dash);
    assert_eq!((account_after, identity_after), (account, identity));
    assert_eq!(flags, None, "no connection waits for a save");
    let legacy_env = Env::new();
    legacy_env.configure("");
    let (legacy, _) = recorded_dashboard(&legacy_env, Some("github"));
    put_ok(&legacy, "tracker", &linear("ACME", Some("lin_api_new")));
    assert_eq!(
        Config::load(&env.repo).unwrap(),
        Config::load(&legacy_env.repo).unwrap()
    );
    assert_eq!(
        ovenspring_store::credentials::read(&legacy.credentials).unwrap(),
        held
    );
}

#[test]
fn a_connections_save_of_github_alone_runs_only_its_check_and_leaves_the_tracker() {
    let env = Env::new();
    env.configure("");
    let (dash, ran) = recorded_dashboard(&env, Some("tracker"));
    set_pending(&dash, false, true);
    let config = config_bytes(&env.repo);

    let saved = dash.put(
        "/api/v1/settings/connections",
        &json!({"github": {"githubToken": "later-token"}, "tracker": null}),
    );

    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(sections(&ran), ["github"]);
    let held = ovenspring_store::credentials::read(&dash.credentials).unwrap();
    assert_eq!(held.github.token.as_deref(), Some("later-token"));
    assert_eq!(held.linear.api_key.as_deref(), Some("lin_api_kept"));
    assert_eq!(config_bytes(&env.repo), config);
    assert_eq!(
        pending(&dash),
        Some(json!({"slack": false, "tracker": true}))
    );
    assert_eq!(identity_record(&dash).unwrap()["login"], json!("mira"));
    assert!(recorded_connection(&dash).is_some_and(|c| c.contains("mira")));
}

#[test]
fn a_connections_recheck_runs_the_one_check_on_the_saved_values_and_changes_no_file() {
    for (body, check) in [
        (
            json!({"github": {"githubToken": null}, "tracker": null}),
            (
                "github",
                json!({"token": "kept-token", "baseBranch": "main"}),
            ),
        ),
        (
            json!({"github": null, "tracker": linear("ACME", None)}),
            (
                "tracker",
                json!({"tracker": {"team": "ACME", "apiKey": "lin_api_kept"},
                       "githubToken": "kept-token"}),
            ),
        ),
    ] {
        let env = Env::new();
        env.configure("");
        let (dash, ran) = recorded_dashboard(&env, None);
        let [config, held, ..] = connection_files(&env, &dash);

        let checked = dash.put("/api/v1/settings/connections", &body);

        assert_eq!(checked.status, 200, "{body}: {}", checked.body);
        assert_eq!(*ran.lock().unwrap(), [check], "{body}");
        let [config_after, held_after, ..] = connection_files(&env, &dash);
        assert_eq!((config_after, held_after), (config, held), "{body}");
    }
}

#[test]
fn a_combined_connections_save_refused_by_the_tracker_check_leaves_every_saved_value() {
    let env = Env::new();
    env.configure("");
    let (dash, ran) = recorded_dashboard(&env, Some("tracker"));
    set_pending(&dash, true, false);
    let before = connection_files(&env, &dash);
    assert!(before[4].is_some(), "the kept token's account is recorded");

    let refused = dash.put(
        "/api/v1/settings/connections",
        &json!({"github": {"githubToken": "later-token"},
                "tracker": linear("ACMX", Some("lin_api_new"))}),
    );

    assert_eq!(refused.status, 400, "{}", refused.body);
    assert_eq!(
        refused.json()["errors"],
        json!({"tracker": "tracker refused the connection."})
    );
    assert_eq!(sections(&ran), ["github", "tracker"]);
    assert_eq!(connection_files(&env, &dash), before);
}

#[test]
fn a_combined_connections_save_records_both_and_an_interrupted_pair_write_leaves_no_usable_destination()
 {
    let both = json!({"github": {"githubToken": "later-token"},
                      "tracker": linear("ACMX", Some("lin_api_new"))});
    let env = Env::new();
    env.configure("");
    let (dash, ran) = recorded_dashboard(&env, None);
    set_pending(&dash, true, true);

    let saved = dash.put("/api/v1/settings/connections", &both);

    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(sections(&ran), ["github", "tracker"]);
    let held = ovenspring_store::credentials::read(&dash.credentials).unwrap();
    assert_eq!(
        (held.github.token.as_deref(), held.linear.api_key.as_deref()),
        (Some("later-token"), Some("lin_api_new"))
    );
    assert_eq!(
        Config::load(&env.repo).unwrap().tracker.team.as_deref(),
        Some("ACMX")
    );
    assert!(recorded_connection(&dash).is_some_and(|c| c.contains("mira")));
    assert_eq!(identity_record(&dash).unwrap()["login"], json!("mira"));
    assert_eq!(
        pending(&dash),
        Some(json!({"slack": true, "tracker": false})),
        "only the verified tracker is cleared"
    );

    let env = Env::new();
    env.configure("");
    let (dash, _) = recorded_dashboard(&env, None);
    let [config, held, flags, ..] = connection_files(&env, &dash);
    std::fs::create_dir(env.repo.join(".ovenspring/config.toml.saving")).unwrap();

    let failed = dash.put("/api/v1/settings/connections", &both);

    assert_eq!(failed.status, 500, "{}", failed.body);
    let [config_after, held_after, flags_after, account, _] = connection_files(&env, &dash);
    assert_eq!(
        (config_after, held_after, flags_after),
        (config, held, flags),
        "the previous credentials are restored"
    );
    assert_eq!(account, None, "the base fetch waits for a save that passes");
}

/// The running sprint the owner-journey fixtures below work in.
const JOURNEY_SPRINT: &str = "20261212-0800";
/// The earlier sprint GH-204 was also worked in.
const EARLIER_SPRINT: &str = "20261201-0800";

/// A running sprint `JOURNEY_SPRINT` proposing `issues` (key, depends on).
fn write_journey_sprint(store: &Store, issues: &[(&str, &[&str])]) {
    store
        .write_record(
            "sprint.json",
            &SprintState {
                id: JOURNEY_SPRINT.into(),
                stage: SprintStage::Running,
                plan: Some(SprintPlanOutput {
                    purpose: "Overdue invoices get reminders".into(),
                    key_results: vec![],
                    issues: issues
                        .iter()
                        .map(|(key, on)| ovenspring_core::output::PlannedIssue {
                            key: (*key).into(),
                            depends_on: on.iter().map(|k| (*k).to_owned()).collect(),
                        })
                        .collect(),
                    message: "m".into(),
                }),
                review: None,
                agreements_pr: None,
                agreements_url: None,
                agreements_need_approval: false,
                agreements_pushed_at: None,
                started_at: Some("2026-12-12T08:00:00Z".into()),
                ended_at: None,
                failed: None,
                failure: None,
                resume: None,
                proposed_toward: None,
            },
        )
        .unwrap();
}

/// Files a finished item `name` of GH-208 for `step` in `round`, its output `output`; returns
/// where the output is.
fn finished_item(store: &Store, name: &str, (step, round): (Step, u32), output: &Value) -> String {
    requested_item(store, name, (step, round, ""), output)
}

/// `finished_item` with `body` as its request.
fn requested_item(
    store: &Store,
    name: &str,
    (step, round, body): (Step, u32, &str),
    output: &Value,
) -> String {
    use ovenspring_core::item::{Front, Item, Status};
    let out = store.output_path(name);
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    std::fs::write(&out, output.to_string()).unwrap();
    let front = Front {
        step,
        to: step.role(),
        status: Status::Done,
        issue: Some("GH-208".into()),
        sprint: Some(JOURNEY_SPRINT.into()),
        round: Some(round),
        unit: None,
        refs: vec![],
        out: out.display().to_string(),
        prepare: false,
        resume: None,
    };
    store
        .file_item(
            name,
            &Item {
                front,
                body: body.to_owned(),
            },
        )
        .unwrap();
    out.display().to_string()
}

/// A launch of GH-208: its item, step and phase, when it started (12 Dec, UTC) and, once ended,
/// when and at what cost (null for an unreported price).
type JourneyRun<'a> = (&'a str, Step, &'a str, &'a str, Option<(&'a str, Value)>);

/// Records the launch `run` of GH-208.
fn journey_launch(store: &Store, (item, step, phase, at, end): JourneyRun<'_>) {
    store
        .append_launch(
            &json!({"at": format!("2026-12-12T{at}:00Z"), "role": step.role(),
            "item": item, "step": step, "phase": phase, "issue": "GH-208",
            "sprint": JOURNEY_SPRINT, "cli": "claude", "model": null, "effort": null,
            "permissions": "auto", "attempt": 1, "pid": 999_999,
            "log": format!("launches/{item}.1.log")}),
        )
        .unwrap();
    if let Some((ended, cost)) = end {
        store
            .append_launch(
                &json!({"at": format!("2026-12-12T{ended}:00Z"), "item": item,
                "ended": true, "code": 0, "attempt": 1, "failure": null, "error_kind": null,
                "session": null,
                "usage": {"input": 0, "output": 0, "cache_read": 0, "cache_write": 0},
                "cost_usd": cost}),
            )
            .unwrap();
    }
}

/// GH-208 in its third code review round: two earlier rounds whose findings its review responses
/// applied, each response answering the round before it.
fn write_gh208_reviews(store: &Store, r: &mut IssueRecord) {
    r.pr_url = Some("https://github.test/acme/invoices/pull/57".into());
    r.flow.round.number = 3;
    let code_1 = finished_item(
        store,
        "GH-208-code-1",
        (Step::CodeReview, 1),
        &json!({"result": "fail"}),
    );
    finished_item(
        store,
        "GH-208-security-1",
        (Step::SecurityReview, 1),
        &json!({"result": "pass"}),
    );
    let response_1 = finished_item(
        store,
        "GH-208-response-1",
        (Step::ReviewResponse, 1),
        &json!({"dispositions": [{"id": "F1", "disposition": "apply"},
                                 {"id": "F2", "disposition": "apply"}]}),
    );
    let code_2 = finished_item(
        store,
        "GH-208-code-2",
        (Step::CodeReview, 2),
        &json!({"result": "fail"}),
    );
    let response_2 = finished_item(
        store,
        "GH-208-response-2",
        (Step::ReviewResponse, 2),
        &json!({"dispositions": [{"id": "F3", "disposition": "apply"}]}),
    );
    finished_item(
        store,
        "GH-208-code-3",
        (Step::CodeReview, 3),
        &json!({"result": "pass"}),
    );
    r.answered
        .insert(response_1, vec![Some(code_1.clone()), Some(code_1)]);
    r.answered.insert(response_2, vec![Some(code_2)]);
}

/// GH-208's launches: its build, then three code review rounds with a security review beside the
/// first and a review response after each of the first two; the third is running.
fn write_gh208_launches(store: &Store) {
    for run in [
        (
            "GH-208-implement-0",
            Step::Implement,
            "build",
            "09:00",
            Some(("09:40", json!(0.1))),
        ),
        (
            "GH-208-code-1",
            Step::CodeReview,
            "review",
            "10:00",
            Some(("10:20", json!(0.0))),
        ),
        (
            "GH-208-security-1",
            Step::SecurityReview,
            "review",
            "10:01",
            Some(("10:15", json!(0.0))),
        ),
        (
            "GH-208-response-1",
            Step::ReviewResponse,
            "review",
            "10:21",
            Some(("10:40", json!(1.25))),
        ),
        (
            "GH-208-code-2",
            Step::CodeReview,
            "review",
            "10:41",
            Some(("11:00", Value::Null)),
        ),
        (
            "GH-208-response-2",
            Step::ReviewResponse,
            "review",
            "11:01",
            Some(("11:30", json!(0.5))),
        ),
        ("GH-208-code-3", Step::CodeReview, "review", "12:00", None),
    ] {
        journey_launch(store, run);
    }
}

/// GH-204 asks a question in `JOURNEY_SPRINT` (and an older question of its earlier run is still
/// open), GH-206 and GH-207 wait on it in a chain, GH-209 waits for a free place, and GH-208 is
/// in its third code review round after two corrections, its current review running since 12:00.
fn write_journey_overview(store: &Store, question: &str) {
    write_journey_sprint(
        store,
        &[
            ("GH-204", &[]),
            ("GH-206", &["GH-204"]),
            ("GH-207", &["GH-206"]),
            ("GH-208", &[]),
            ("GH-209", &[]),
        ],
    );
    for (key, stage, on) in [
        ("GH-204", Stage::Asking { step: Step::Design }, &[][..]),
        ("GH-206", Stage::Queued, &["GH-204"][..]),
        ("GH-207", Stage::Queued, &["GH-206"][..]),
        ("GH-209", Stage::Queued, &[][..]),
        ("GH-208", Stage::running(Step::CodeReview), &[][..]),
    ] {
        let mut r = IssueRecord::new(
            key,
            &format!("Title of {key}"),
            on.iter().map(|k| (*k).to_owned()).collect(),
            JOURNEY_SPRINT,
        );
        r.flow.stage = stage;
        if key == "GH-208" {
            write_gh208_reviews(store, &mut r);
        }
        store
            .write_record(&format!("issues/{key}.json"), &r)
            .unwrap();
    }
    write_gh208_launches(store);
    let mut asking = decision(
        "q-204",
        "GH-204",
        "Reminders to customers?",
        DecisionStatus::Pending,
    );
    asking.sprint = Some(JOURNEY_SPRINT.into());
    asking.asked_by = Some(Step::Design);
    asking.text = format!("{question}\n\nThey could also go to you.\n\n## Context\nThe scheduler.");
    let mut earlier = decision("q-old", "GH-204", "Late fees?", DecisionStatus::Pending);
    earlier.sprint = Some(EARLIER_SPRINT.into());
    for d in [asking, earlier] {
        store
            .write_isolated(&format!("decisions/{}.json", d.id), &d)
            .unwrap();
    }
}

#[test]
fn the_overview_serves_a_waits_ask_its_direct_and_indirect_dependents_and_the_work_rows_timing_and_spend()
 {
    let env = Env::new();
    env.configure("[app]\nstart = \"npm start -- --port $PORT\"\n");
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_journey_overview(&dash.store, "Should reminders go directly to customers?");

    let o = dash.get("/api/v1/overview").json();

    let request = |id: &str| {
        o["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["link"] == format!("https://acme.slack.test/p/{id}"))
            .unwrap()
            .clone()
    };
    let asked = request("q-204");
    assert_eq!(
        [
            "issue",
            "sprint",
            "summary",
            "askedBy",
            "direct",
            "indirect",
            "delivered"
        ]
        .map(|field| asked[field].clone()),
        [
            json!("GH-204"),
            json!(JOURNEY_SPRINT),
            json!("Should reminders go directly to customers?"),
            json!("design"),
            json!(["GH-206"]),
            json!(["GH-207"]),
            json!(true)
        ]
    );
    // The earlier run's open question names its own sprint, so no row of this sprint takes it.
    assert_eq!(request("q-old")["sprint"], EARLIER_SPRINT);
    assert_eq!(o["previewEnabled"], true);
    let row = o["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "GH-208")
        .unwrap()
        .clone();
    assert_eq!(
        [
            "pullRequest",
            "phaseStartedAt",
            "runningSince",
            "repetition",
            "spend",
            "endingReason"
        ]
        .map(|field| row[field].clone()),
        [
            json!("https://github.test/acme/invoices/pull/57"),
            json!("2026-12-12T10:00:00Z"),
            json!("2026-12-12T12:00:00Z"),
            json!([{"step": "code-review", "task": null, "round": 3, "corrections": 2,
                     "earlierPlan": false}]),
            json!({"launches": 7, "costUsd": 1.85, "pending": 1, "uncosted": 1}),
            Value::Null
        ]
    );
    // GH-209 waits for a place, which holds nothing of GH-204's.
    let waiting_place = o["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "GH-209")
        .unwrap()["now"]["wait"]["reason"]
        .clone();
    assert_eq!(waiting_place, "place");
}

/// A finished item of GH-204's run in a sprint: the sprint, the item's name and step, when it
/// launched, and its output, if one was kept.
type Occurrence<'a> = (&'a str, &'a str, Step, &'a str, Option<Value>);

/// Files the finished item `occurrence` of `key`'s run, with its launch.
fn occurrence_item(store: &Store, key: &str, (sprint, name, step, at, output): Occurrence<'_>) {
    use ovenspring_core::item::{Front, Item, Status};
    let out = store.output_path(name);
    if let Some(output) = &output {
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(&out, output.to_string()).unwrap();
    }
    let front = Front {
        step,
        to: step.role(),
        status: Status::Done,
        issue: Some(key.into()),
        sprint: Some(sprint.into()),
        round: None,
        unit: None,
        refs: vec![],
        out: out.display().to_string(),
        prepare: false,
        resume: None,
    };
    store
        .file_item(
            name,
            &Item {
                front,
                body: String::new(),
            },
        )
        .unwrap();
    store
        .append_launch(
            &json!({"at": at, "role": step.role(), "item": name, "step": step,
            "issue": key, "sprint": sprint, "cli": "claude", "model": null, "effort": null,
            "permissions": "auto", "attempt": 1, "pid": 999_999,
            "log": format!("launches/{name}.1.log")}),
        )
        .unwrap();
}

/// An answered decision about GH-204's run in `sprint`.
fn answered(id: &str, sprint: &str, question: &str, answer: Value) -> DecisionRecord {
    let mut d = decision(id, "GH-204", question, DecisionStatus::Answered);
    d.sprint = Some(sprint.into());
    d.text = format!("{question}\n\n## Details\nMore.");
    d.answer = Some(serde_json::from_value(answer).unwrap());
    d
}

/// The owner's answers in each run of GH-204: two in the earlier run, one in the working run.
fn write_reopened_answers(store: &Store, secret: &str) {
    for d in [
        answered(
            "a-2",
            EARLIER_SPRINT,
            &format!("Send reminders with {secret}?"),
            json!({"kind": "approve", "text": "Yes, weekly.", "user": "U01", "at": "2026-12-01T09:30:00Z"}),
        ),
        answered(
            "a-1",
            EARLIER_SPRINT,
            "Approve the requirements?",
            json!({"kind": "approve", "text": null, "user": "U01", "at": "2026-12-01T08:30:00Z"}),
        ),
        answered(
            "b-1",
            JOURNEY_SPRINT,
            "Who receives the reminder?",
            json!({"kind": "reply", "text": format!("The customer, not {secret}."), "via": "mcp",
                   "at": "2026-12-12T09:30:00Z"}),
        ),
    ] {
        store
            .write_isolated(&format!("decisions/{}.json", d.id), &d)
            .unwrap();
    }
}

/// GH-204 worked in `EARLIER_SPRINT`, where the lead closed it, and again in `JOURNEY_SPRINT`,
/// each run with its own answers and documents. The earlier run's design output is gone.
fn write_reopened_issue(store: &Store, secret: &str) {
    write_journey_sprint(store, &[("GH-204", &[])]);
    let requirements = store.output_path("GH-204-requirements-a");
    let mut earlier = IssueRecord::new("GH-204", "Overdue reminders", vec![], EARLIER_SPRINT);
    earlier.flow.stage = Stage::Dropped;
    earlier.begun_at = "2026-12-01T08:00:00Z".into();
    earlier
        .outputs
        .insert("requirements".into(), requirements.display().to_string());
    store
        .write_record(&format!("history/{EARLIER_SPRINT}/GH-204.json"), &earlier)
        .unwrap();
    store
        .write_record(
            &Store::sprint_record(EARLIER_SPRINT),
            &SprintState {
                id: EARLIER_SPRINT.into(),
                stage: SprintStage::Running,
                plan: None,
                review: None,
                agreements_pr: None,
                agreements_url: None,
                agreements_need_approval: false,
                agreements_pushed_at: None,
                started_at: Some("2026-12-01T08:00:00Z".into()),
                ended_at: Some("2026-12-02T08:00:00Z".into()),
                failed: None,
                failure: None,
                resume: None,
                proposed_toward: None,
            },
        )
        .unwrap();
    let mut working = IssueRecord::new("GH-204", "Overdue reminders", vec![], JOURNEY_SPRINT);
    working.flow.stage = Stage::running(Step::Design);
    working.begun_at = "2026-12-12T08:00:00Z".into();
    store.write_record("issues/GH-204.json", &working).unwrap();
    let close = json!({"decision": "close", "structuralScale": "small",
        "convergence": {"outcome": "Reminders go out"},
        "evidence": format!("Reminders already ship; key {secret} was in the old config.")});
    for occurrence in [
        (
            EARLIER_SPRINT,
            "GH-204-prd-a",
            Step::Prd,
            "2026-12-01T09:00:00Z",
            Some(json!({"status": "completed", "path": "docs/prd/reminders-prd.md"})),
        ),
        (
            EARLIER_SPRINT,
            "GH-204-prototype-a",
            Step::Prototype,
            "2026-12-01T10:00:00Z",
            Some(json!({"path": format!("docs/prototypes/{secret}/reminders.html")})),
        ),
        (
            EARLIER_SPRINT,
            "GH-204-design-a",
            Step::Design,
            "2026-12-01T11:00:00Z",
            None,
        ),
        (
            EARLIER_SPRINT,
            "GH-204-requirements-a",
            Step::Requirements,
            "2026-12-01T12:00:00Z",
            Some(close),
        ),
        (
            JOURNEY_SPRINT,
            "GH-204-prd-b",
            Step::Prd,
            "2026-12-12T09:00:00Z",
            Some(
                json!({"status": "completed", "path": "docs/prd/reminders-prd.md",
                     "paths": ["docs/prd/reminders-prd.md", "docs/prd/billing-prd.md"]}),
            ),
        ),
    ] {
        occurrence_item(store, "GH-204", occurrence);
    }
    write_reopened_answers(store, secret);
}

#[test]
fn the_issue_page_serves_its_own_occurrences_answers_documents_and_ending() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_reopened_issue(&dash.store, "plain");

    let earlier = dash
        .get(&format!("/api/v1/issues/GH-204?sprint={EARLIER_SPRINT}"))
        .json();
    let working = dash
        .get(&format!("/api/v1/issues/GH-204?sprint={JOURNEY_SPRINT}"))
        .json();

    assert_eq!(
        [
            "answers",
            "documents",
            "endingReason",
            "historyIncomplete",
            "live"
        ]
        .map(|field| earlier[field].clone()),
        [
            json!([
                {"question": "Approve the requirements?", "kind": "approve", "text": null,
                 "at": "2026-12-01T08:30:00Z", "via": "slack"},
                {"question": "Send reminders with plain?", "kind": "approve",
                 "text": "Yes, weekly.", "at": "2026-12-01T09:30:00Z", "via": "slack"}
            ]),
            json!([
                "docs/prd/reminders-prd.md",
                "docs/prototypes/plain/reminders.html"
            ]),
            json!("Reminders already ship; key plain was in the old config."),
            json!(true),
            json!(false)
        ]
    );
    assert_eq!(earlier["now"]["ended"], "closed");
    assert_eq!(
        [
            "answers",
            "documents",
            "endingReason",
            "historyIncomplete",
            "live"
        ]
        .map(|field| working[field].clone()),
        [
            json!([{"question": "Who receives the reminder?", "kind": "reply",
                    "text": "The customer, not plain.", "at": "2026-12-12T09:30:00Z",
                    "via": "mcp"}]),
            json!(["docs/prd/reminders-prd.md", "docs/prd/billing-prd.md"]),
            Value::Null,
            json!(false),
            json!(true)
        ]
    );
}

#[test]
fn an_answered_recovery_serves_its_summary_without_the_procedure() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_reopened_issue(&dash.store, "plain");
    let mut recovery = answered(
        "r-1",
        JOURNEY_SPRINT,
        "The lockfile is stale.\n\nApprove runs exactly this, in the issue's checkout:\n\n```sh\n#!/bin/sh\nrm -rf node_modules\n```\n\nResolved tells the factory you fixed it yourself; a reply goes back to the lead.",
        json!({"kind": "approve", "text": null, "user": "U01", "at": "2026-12-12T10:30:00Z"}),
    );
    recovery.kind = DecisionKind::Recovery;
    recovery.procedure = Some("r-1.sh".into());
    dash.store
        .write_isolated("decisions/r-1.json", &recovery)
        .unwrap();

    let working = dash.get("/api/v1/issues/GH-204").json();

    assert!(!working.to_string().contains("rm -rf"), "{working}");
    assert_eq!(working["answers"][1]["question"], "The lockfile is stale.");
}

#[test]
fn free_text_newly_served_on_the_overview_and_issue_pages_is_masked() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let secret = "lin_api_heldvalue0123456789";
    let mut held = ovenspring_store::credentials::Credentials::default();
    held.linear.api_key = Some(secret.into());
    ovenspring_store::credentials::write(&dash.credentials, &held).unwrap();
    write_reopened_issue(&dash.store, secret);
    let mut asking = decision("q-mask", "GH-204", "Reminders?", DecisionStatus::Pending);
    asking.sprint = Some(JOURNEY_SPRINT.into());
    asking.text = format!("Use the key {secret} for reminders?");
    dash.store
        .write_isolated("decisions/q-mask.json", &asking)
        .unwrap();

    let o = dash.get("/api/v1/overview").json();
    let earlier = dash
        .get(&format!("/api/v1/issues/GH-204?sprint={EARLIER_SPRINT}"))
        .json();
    let working = dash.get("/api/v1/issues/GH-204").json();

    for body in [&o, &earlier, &working] {
        assert!(!body.to_string().contains(secret), "{body}");
    }
    assert_eq!(
        o["decisions"][0]["summary"],
        "Use the key [masked] for reminders?"
    );
    assert_eq!(
        working["decision"]["summary"],
        "Use the key [masked] for reminders?"
    );
    assert_eq!(working["answers"][0]["text"], "The customer, not [masked].");
    assert_eq!(
        earlier["answers"][1]["question"],
        "Send reminders with [masked]?"
    );
    assert_eq!(
        earlier["documents"][1],
        "docs/prototypes/[masked]/reminders.html"
    );
    assert_eq!(
        earlier["endingReason"],
        "Reminders already ship; key [masked] was in the old config."
    );
}

/// The sprint GH-208's attempts ran in.
const ATTEMPTS_SPRINT: &str = "20261121-0905";

/// GH-208, titled `title`, working in the running sprint `ATTEMPTS_SPRINT` on its one task: its
/// decompose, the first attempt of its implement (`implement-2.1`, ended on an overloaded provider
/// after two messages), the retry under way (`implement-2.2`) and a requirements launch that
/// recorded no sprint.
fn write_attempts(env: &Env, store: &Store, title: &str) {
    use ovenspring_core::flow::PlannedTask;
    let task = env.dir.path().join("GH-208-task-01.md");
    std::fs::write(&task, "# Task 1: Keep the default for missing rates\n").unwrap();
    let task = task.display().to_string();
    let (mut sprint, _) = ovenspring_core::sprint::begin(ATTEMPTS_SPRINT);
    sprint.stage = SprintStage::Running;
    store.write_record("sprint.json", &sprint).unwrap();
    let mut record = IssueRecord::new("GH-208", title, vec![], ATTEMPTS_SPRINT);
    record.begun_at = "2026-11-21T08:00:00Z".into();
    record.flow.stage = Stage::running(Step::Implement);
    record.flow.tasks = vec![PlannedTask { path: task.clone() }];
    store.write_record("issues/GH-208.json", &record).unwrap();
    file_attempt_items(store, &task);
    write_attempt_launches(store);
}

/// GH-208's decompose, done, and its implement of `task`, under way.
fn file_attempt_items(store: &Store, task: &str) {
    use ovenspring_core::item::{Front, Item, Status};
    for (name, step, status, body) in [
        ("decompose-1", Step::Decompose, Status::Done, String::new()),
        (
            "implement-2",
            Step::Implement,
            Status::Doing,
            format!("task_file: {task}\n"),
        ),
    ] {
        let front = Front {
            step,
            to: step.role(),
            status,
            issue: Some("GH-208".into()),
            sprint: None,
            round: None,
            unit: None,
            refs: vec![],
            out: store.output_path(name).display().to_string(),
            prepare: false,
            resume: None,
        };
        store.file_item(name, &Item { front, body }).unwrap();
    }
}

/// The launches `write_attempts` names, each with its end once it ended, and what the first
/// attempt of the implement said.
fn write_attempt_launches(store: &Store) {
    let overloaded = json!("transient: the model is overloaded");
    let sprint = Some(ATTEMPTS_SPRINT);
    for (item, attempt, step, sprint, at, end) in [
        (
            "requirements-0",
            1,
            Step::Requirements,
            None,
            "09:00",
            Some(("09:05", Value::Null, 0.1)),
        ),
        (
            "decompose-1",
            1,
            Step::Decompose,
            sprint,
            "10:00",
            Some(("10:05", Value::Null, 0.2)),
        ),
        (
            "implement-2",
            1,
            Step::Implement,
            sprint,
            "11:00",
            Some(("11:20", overloaded, 0.4)),
        ),
        ("implement-2", 2, Step::Implement, sprint, "11:21", None),
    ] {
        store
            .append_launch(
                &json!({"at": format!("2026-11-21T{at}:00Z"), "role": step.role(),
                "item": item, "step": step, "issue": "GH-208",
                "sprint": sprint, "cli": "claude", "model": null, "effort": "high",
                "permissions": "auto", "attempt": attempt, "pid": 999_999,
                "log": format!("launches/{item}.{attempt}.log")}),
            )
            .unwrap();
        if let Some((at, failure, cost)) = end {
            store
                .append_launch(&json!({"at": format!("2026-11-21T{at}:00Z"), "item": item,
                    "ended": true, "code": 0, "attempt": attempt, "failure": failure,
                    "error_kind": null, "session": null,
                    "usage": {"input": 0, "output": 0, "cache_read": 0, "cache_write": 0},
                    "model": "claude-opus-5-5", "cost_usd": cost}))
                .unwrap();
        }
    }
    let said = |text: &str| {
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}})
            .to_string()
    };
    std::fs::create_dir_all(store.root().join("launches")).unwrap();
    std::fs::write(
        store.root().join("launches/implement-2.1.log"),
        format!(
            "{}\n{}\n",
            said("Reading the rates table."),
            said("Missing rates now keep the default.")
        ),
    )
    .unwrap();
}

/// Each launch's id with its sprint and issue title, as `GET /api/v1/launches` lists them.
fn identities(rows: &Value) -> Vec<(String, Value, Value)> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["id"].as_str().unwrap().to_owned(),
                r["sprint"].clone(),
                r["issueTitle"].clone(),
            )
        })
        .collect()
}

#[test]
fn launches_carry_their_sprint_and_issue_title_and_a_completed_run_serves_its_messages_in_order() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_attempts(&env, &dash.store, "Rates default when missing");

    let rows = dash.get("/api/v1/launches").json();
    let first = dash.get("/api/v1/launches/implement-2.1").json();
    let first_log = dash.get("/api/v1/launches/implement-2.1/log");

    // The completed attempt's own raw log, not its retry's (which wrote none).
    let stored_log =
        std::fs::read_to_string(dash.store.root().join("launches/implement-2.1.log")).unwrap();
    assert_eq!((first_log.status, first_log.body), (200, stored_log));
    let retry = dash.get("/api/v1/launches/implement-2.2/log");
    assert_eq!((retry.status, retry.body.as_str()), (200, ""));
    std::fs::write(dash.store.root().join("launches/unknown.log"), "unrecorded").unwrap();
    assert_eq!(dash.get("/api/v1/launches/unknown/log").status, 404);
    let title = json!("Rates default when missing");
    let sprint = json!(ATTEMPTS_SPRINT);
    assert_eq!(
        identities(&rows),
        [
            ("implement-2.2", sprint.clone(), title.clone()),
            ("implement-2.1", sprint.clone(), title.clone()),
            ("decompose-1.1", sprint, title),
            // Recorded before launches named their sprint: no run of the key can be vouched for.
            ("requirements-0.1", Value::Null, Value::Null),
        ]
        .map(|(id, s, t)| (id.to_owned(), s, t))
    );
    assert_eq!(
        first["messages"],
        json!([
            "Reading the rates table.",
            "Missing rates now keep the default."
        ])
    );
    assert_eq!(
        [
            "role",
            "cli",
            "model",
            "effort",
            "startedAt",
            "endedAt",
            "costUsd",
            "result",
            "failure",
            "issueTitle"
        ]
        .map(|field| first[field].clone()),
        [
            json!("executor"),
            json!("claude"),
            json!("claude-opus-5-5"),
            json!("high"),
            json!("2026-11-21T11:00:00Z"),
            json!("2026-11-21T11:20:00Z"),
            json!(0.4),
            json!("retried"),
            json!("transient: the model is overloaded"),
            json!("Rates default when missing"),
        ]
    );
}

#[test]
fn free_text_newly_served_with_launches_is_masked() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let secret = "lin_api_heldvalue0123456789";
    let mut held = ovenspring_store::credentials::Credentials::default();
    held.linear.api_key = Some(secret.into());
    ovenspring_store::credentials::write(&dash.credentials, &held).unwrap();
    write_attempts(&env, &dash.store, &format!("Rates leak {secret} in logs"));

    let rows = dash.get("/api/v1/launches").json();
    let detail = dash.get("/api/v1/launches/implement-2.1").json();

    for body in [&rows, &detail] {
        assert!(!body.to_string().contains(secret), "{body}");
    }
    assert_eq!(rows[0]["issueTitle"], "Rates leak [masked] in logs");
    assert_eq!(detail["issueTitle"], "Rates leak [masked] in logs");
}

/// GH-208's code review `code-review-3`, done with a blocked verdict for `limitation`, launched
/// once per entry of `failures`, each launch ended with that failure or none.
fn write_blocked_review(store: &Store, limitation: &str, failures: &[Option<&str>]) {
    use ovenspring_core::item::Status;
    let name = "code-review-3";
    let mut review = support::item(store, name, Step::CodeReview, Some("GH-208"));
    review.front.status = Status::Done;
    let out = Path::new(&review.front.out);
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    std::fs::write(
        out,
        json!({"verdict": "blocked", "findings": [], "limitations": [limitation]}).to_string(),
    )
    .unwrap();
    store.file_item(name, &review).unwrap();
    for (attempt, failure) in (1..).zip(failures) {
        store
            .append_launch(
                &json!({"at": format!("2026-11-21T12:{attempt}0:00Z"), "role": "reviewer",
                "item": name, "step": "code-review", "issue": "GH-208",
                "sprint": ATTEMPTS_SPRINT, "cli": "claude", "model": null, "effort": "high",
                "permissions": "auto", "attempt": attempt, "pid": 999_999,
                "log": format!("launches/{name}.{attempt}.log")}),
            )
            .unwrap();
        store
            .append_launch(
                &json!({"at": format!("2026-11-21T12:{attempt}5:00Z"), "item": name,
                "ended": true, "code": i32::from(failure.is_some()), "attempt": attempt,
                "failure": failure, "error_kind": null, "session": null,
                "usage": {"input": 0, "output": 0, "cache_read": 0, "cache_write": 0},
                "model": "claude-opus-5-5", "cost_usd": 0.3}),
            )
            .unwrap();
    }
}

/// How a launch's review came out, as its row serves it: result, count and reason.
fn review_outcome(row: &Value) -> Value {
    json!([
        row["result"],
        row["detail"]["found"],
        row["detail"]["blockedReason"]
    ])
}

#[test]
fn a_blocked_review_whose_cli_failed_is_served_as_blocked_on_its_latest_attempt_only() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let failures = ["transient: the model is overloaded", "Process exited 1"];
    write_blocked_review(&dash.store, "Diff unavailable", &failures.map(Some));

    let rows = dash.get("/api/v1/launches").json();
    let first = dash.get("/api/v1/launches/code-review-3.1").json();
    let latest = dash.get("/api/v1/launches/code-review-3.2").json();

    let blocked = json!(["blocked", 0, "Diff unavailable"]);
    let retried = json!(["retried", null, null]);
    assert_eq!(
        (&rows[0]["id"], &rows[1]["id"]),
        (&json!("code-review-3.2"), &json!("code-review-3.1"))
    );
    assert_eq!(
        [&rows[0], &rows[1], &latest, &first].map(review_outcome),
        [blocked.clone(), retried.clone(), blocked, retried]
    );
    assert_eq!([&first["failure"], &latest["failure"]], failures);
}

#[test]
fn a_blocked_reviews_reason_is_masked_or_withheld_when_credentials_cannot_be_read() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    // No token format matches the held key, and no credential holds the token.
    let secret = "heldvalue0123456789";
    let token = format!("ghp_{}", "a1B2".repeat(9));
    let mut held = ovenspring_store::credentials::Credentials::default();
    held.linear.api_key = Some(secret.into());
    ovenspring_store::credentials::write(&dash.credentials, &held).unwrap();
    let limitation = format!("Diff unavailable: {secret} and {token} were refused");
    write_blocked_review(&dash.store, &limitation, &[None]);
    let read = || {
        ["/api/v1/launches", "/api/v1/launches/code-review-3.1"].map(|path| {
            let answer = dash.get(path);
            assert_eq!(answer.status, 200, "{path}");
            for value in [secret, token.as_str()] {
                assert!(!answer.body.contains(value), "{}", answer.body);
            }
            answer.json()
        })
    };

    let [rows, detail] = read();

    let masked = json!([
        "blocked",
        0,
        "Diff unavailable: [masked] and [masked] were refused"
    ]);
    assert_eq!(
        [&rows[0], &detail].map(review_outcome),
        [masked.clone(), masked]
    );

    std::fs::remove_file(&dash.credentials).unwrap();
    std::fs::create_dir(&dash.credentials).unwrap();

    let [rows, detail] = read();

    let withheld = json!(["blocked", 0, null]);
    assert_eq!(
        [&rows[0], &detail].map(review_outcome),
        [withheld.clone(), withheld]
    );
}

/// Each launch's id, role, result and cost, the facts that stay whether or not its task is known.
fn run_facts(rows: &Value) -> Vec<Value> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|r| json!([r["id"], r["role"], r["result"], r["costUsd"]]))
        .collect()
}

#[test]
fn an_unreadable_fact_log_still_serves_launches_without_task_references_and_recovers() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_attempts(&env, &dash.store, "Rates default when missing");
    let task = json!({"number": 1, "of": 1, "name": "Keep the default for missing rates"});
    let readable = dash.get("/api/v1/launches").json();
    let readable_detail = dash.get("/api/v1/launches/implement-2.1").json();
    assert_eq!(
        (
            readable[0]["detail"]["task"].clone(),
            readable[2]["detail"]["tasks"].clone(),
            readable_detail["detail"]["task"].clone()
        ),
        (task.clone(), json!(1), task.clone())
    );
    let facts = dash.store.root().join("events.jsonl");
    std::fs::create_dir(&facts).unwrap();

    let rows = dash.get("/api/v1/launches");
    let detail = dash.get("/api/v1/launches/implement-2.1");

    assert_eq!((rows.status, detail.status), (200, 200));
    let (rows, detail) = (rows.json(), detail.json());
    assert_eq!(run_facts(&rows), run_facts(&readable));
    assert_eq!(
        run_facts(&json!([detail])),
        run_facts(&json!([readable_detail]))
    );
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .all(|r| r["detail"]["task"].is_null() && r["detail"]["tasks"].is_null()),
        "{rows}"
    );
    assert_eq!(
        (detail["detail"]["task"].clone(), detail["messages"].clone()),
        (
            Value::Null,
            json!([
                "Reading the rates table.",
                "Missing rates now keep the default."
            ])
        )
    );
    std::fs::remove_dir(&facts).unwrap();
    let restored = dash.get("/api/v1/launches").json();
    let restored_detail = dash.get("/api/v1/launches/implement-2.1").json();
    assert_eq!(
        (
            restored[0]["detail"]["task"].clone(),
            restored[2]["detail"]["tasks"].clone(),
            restored_detail["detail"]["task"].clone()
        ),
        (task.clone(), json!(1), task)
    );
}

/// Each served line's kind with the issue and sprint it concerns, newest first.
fn attributed(page: &Value) -> Vec<Value> {
    page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| json!([l["kind"], l["issue"]["key"], l["sprint"]["id"]]))
        .collect()
}

// Design § Records timeline (Subjects and Subjects::read), § Integration Verification Points.
#[test]
fn an_event_with_an_issue_and_a_sprint_is_served_with_both_and_unreadable_launches_flag_incomplete_attribution()
 {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_attempts(&env, &dash.store, "Rates default when missing");
    for line in [
        json!({"event": "committed", "issue": "GH-208", "sprint": ATTEMPTS_SPRINT,
               "sha": "abc1234", "at": "2026-11-21T11:10:00Z"}),
        json!({"event": "step-done", "item": "implement-2", "at": "2026-11-21T11:20:00Z"}),
        json!({"event": "service-unreachable", "operation": "pushing its branch",
               "why": "rate-limited", "at": "2026-11-21T11:30:00Z",
               "failure": {"key": "github-unreachable", "since": "2026-11-21T11:30:00Z",
                           "cause": "HTTP 429", "via": ["api"], "start": true,
                           "notice": "waiting"}}),
    ] {
        dash.store.append_event(&line).unwrap();
    }
    let readable = dash.get("/api/v1/events?from=0").json();
    let launches = dash.store.root().join("launches.jsonl");
    let kept = std::fs::read(&launches).unwrap();
    std::fs::remove_file(&launches).unwrap();
    std::fs::create_dir(&launches).unwrap();

    let failing = dash.get("/api/v1/events?from=0");

    assert_eq!(failing.status, 200);
    let failing = failing.json();
    assert_eq!(
        (
            failing["unreadable"].clone(),
            failing["attributionIncomplete"].clone(),
            failing["errorsNow"][0]["key"].clone()
        ),
        (json!(false), json!(true), json!("github-unreachable"))
    );
    assert_eq!(
        attributed(&failing),
        [
            json!(["service-unreachable", null, null]),
            json!(["step-done", null, null]),
            json!(["committed", "GH-208", ATTEMPTS_SPRINT]),
        ]
    );
    std::fs::remove_dir(&launches).unwrap();
    std::fs::write(&launches, kept).unwrap();

    let restored = dash.get("/api/v1/events?from=0").json();
    let both = dash
        .get(&format!(
            "/api/v1/events?sprint={ATTEMPTS_SPRINT}&issue=GH-208"
        ))
        .json();

    assert_eq!(restored["attributionIncomplete"], json!(false));
    assert_eq!(restored, readable);
    assert_eq!(
        attributed(&restored)[1],
        json!(["step-done", "GH-208", ATTEMPTS_SPRINT])
    );
    assert_eq!(
        attributed(&both),
        [
            json!(["step-done", "GH-208", ATTEMPTS_SPRINT]),
            json!(["committed", "GH-208", ATTEMPTS_SPRINT]),
        ]
    );
}

/// The sprint the review is with the owner for, and the two that ended before it.
const REVIEWED_SPRINT: &str = "20261212-0800";
const APPLIED_SPRINT: &str = "20261201-0800";
const DROPPED_SPRINT: &str = "20261205-0800";

/// A sprint review judging `judged` (text, met, evidence) and changing the agreement `files`.
fn sprint_review(
    judged: &[(&str, bool, &str)],
    files: &[&str],
) -> ovenspring_core::output::SprintReviewOutput {
    let key_results: Vec<Value> = judged
        .iter()
        .map(|(text, met, evidence)| json!({"text": text, "met": met, "evidence": evidence}))
        .collect();
    let agreements: Vec<Value> = files
        .iter()
        .map(|file| json!({"file": file, "content": "- Name the precedent.\n"}))
        .collect();
    serde_json::from_value(
        json!({"key_results": key_results, "agreements": agreements, "message": "m"}),
    )
    .unwrap()
}

/// Sprint `id` at `stage`, current, planned with `planned` key results and holding `review`.
fn sprint_at(
    id: &str,
    stage: SprintStage,
    planned: &[&str],
    review: Option<ovenspring_core::output::SprintReviewOutput>,
) -> SprintState {
    SprintState {
        id: id.into(),
        stage,
        plan: Some(SprintPlanOutput {
            purpose: format!("Purpose {id}"),
            key_results: planned.iter().map(|k| (*k).to_owned()).collect(),
            issues: vec![],
            message: "m".into(),
        }),
        review,
        agreements_pr: None,
        agreements_url: None,
        agreements_need_approval: false,
        agreements_pushed_at: None,
        started_at: Some(format!(
            "{}-{}-{}T08:00:00Z",
            &id[..4],
            &id[4..6],
            &id[6..8]
        )),
        ended_at: None,
        failed: None,
        failure: None,
        resume: None,
        proposed_toward: None,
    }
}

/// The review the daemon kept for sprint `id` when the lead's review was read.
fn keep_review(store: &Store, id: &str, review: ovenspring_core::output::SprintReviewOutput) {
    store
        .write_isolated(
            "sprint-review.json",
            &ovenspring_core::sprint::ReviewRecord {
                sprint: id.into(),
                place: ovenspring_core::sprint::ReviewPlace::Repository,
                review: Some(review),
            },
        )
        .unwrap();
}

/// A launch of sprint `sprint`'s own work: ended with `cost` when `ended`, else still running.
fn sprint_launch(store: &Store, (item, sprint, ended, cost): (&str, &str, bool, Option<f64>)) {
    store
        .append_launch(
            &json!({"at": "2026-12-12T09:00:00Z", "role": "analyzer", "item": item,
            "step": "facts", "issue": null, "sprint": sprint, "cli": "claude", "model": null,
            "effort": null, "permissions": "auto", "attempt": 1, "pid": 999_999, "log": "x.log"}),
        )
        .unwrap();
    if ended {
        store
            .append_launch(
                &json!({"at": "2026-12-12T09:20:00Z", "item": item, "ended": true,
                "code": 0, "attempt": 1, "failure": null, "error_kind": null, "session": null,
                "usage": {"input": 0, "output": 0, "cache_read": 0, "cache_write": 0},
                "cost_usd": cost}),
            )
            .unwrap();
    }
}

/// The day an ended sprint of this file ended: the day before the next one began.
fn ended_on(id: &str) -> &'static str {
    if id == APPLIED_SPRINT {
        "2026-12-04"
    } else {
        "2026-12-11"
    }
}

/// The current sprint, with the owner for its review: one key result judged, one written target
/// the review did not judge, and two ended sprints whose agreement changes were applied and
/// dropped.
fn write_reviewed_sprints(store: &Store) {
    for (id, files, settled) in [
        (
            APPLIED_SPRINT,
            ["common.md"],
            json!({"event": "agreements-applied", "sprint": APPLIED_SPRINT}),
        ),
        (
            DROPPED_SPRINT,
            ["executor.md"],
            json!({"event": "sprint-fact", "sprint": DROPPED_SPRINT, "fact": "AgreementsDropped",
                "from": {"stage": "applying-agreements"}, "to": {"stage": "proposing"}}),
        ),
    ] {
        let review = sprint_review(&[("Earlier result.", true, "It shipped.")], &files);
        let ended = SprintState {
            ended_at: Some(format!("{}T18:00:00Z", ended_on(id))),
            ..sprint_at(
                id,
                SprintStage::ApplyingAgreements,
                &["Earlier result."],
                Some(review),
            )
        };
        store
            .write_record(&Store::sprint_record(id), &ended)
            .unwrap();
        records::event(store, &settled).unwrap();
    }
    let current = sprint_at(
        REVIEWED_SPRINT,
        SprintStage::AwaitingReviewApproval,
        &[
            "An overdue invoice gets a reminder without anyone writing it.",
            "A customer can pay an invoice by card from the invoice itself.",
        ],
        None,
    );
    store.write_record("sprint.json", &current).unwrap();
    keep_review(
        store,
        REVIEWED_SPRINT,
        sprint_review(
            &[(
                "An overdue invoice gets a reminder without anyone writing it.",
                true,
                "The scheduled job sent one reminder in the GH-204 integration test.",
            )],
            &["common.md"],
        ),
    );
    sprint_launch(store, ("facts-1", REVIEWED_SPRINT, true, Some(0.75)));
    sprint_launch(store, ("sprint-review-2", REVIEWED_SPRINT, false, None));
}

#[test]
fn the_current_sprint_list_leads_with_the_started_sprint_and_exposes_review_judgments_only_at_owner_review()
 {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_reviewed_sprints(&dash.store);

    let listed = dash.get("/api/v1/sprints?current=true").json();
    let ended = dash.get("/api/v1/sprints").json();

    let ids = |body: &Value| -> Vec<String> {
        body.as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        ids(&listed),
        [REVIEWED_SPRINT, DROPPED_SPRINT, APPLIED_SPRINT]
    );
    let current = &listed[0];
    assert_eq!(current["endedAt"], Value::Null);
    assert_eq!(
        current["planned"],
        json!([
            "An overdue invoice gets a reminder without anyone writing it.",
            "A customer can pay an invoice by card from the invoice itself.",
        ])
    );
    assert_eq!(current["reviewed"], true);
    // The second written target has no judgment: nothing pairs it with the first one's evidence.
    assert_eq!(
        current["keyResults"],
        json!([{
            "text": "An overdue invoice gets a reminder without anyone writing it.",
            "met": true,
            "evidence": "The scheduled job sent one reminder in the GH-204 integration test.",
        }])
    );
    assert_eq!(
        (
            current["agreements"].clone(),
            current["agreementState"].clone()
        ),
        (json!(["common.md"]), json!("proposed"))
    );
    assert_eq!(
        [
            &current["launches"],
            &current["costUsd"],
            &current["pending"],
            &current["uncosted"]
        ],
        [&json!(2), &json!(0.75), &json!(1), &json!(0)]
    );
    assert_eq!(listed[1]["agreementState"], "dropped");
    assert_eq!(listed[2]["agreementState"], "applied");
    assert_eq!(listed[2]["planned"], json!(["Earlier result."]));
    assert_eq!(ids(&ended), [DROPPED_SPRINT, APPLIED_SPRINT]);
    assert_eq!(
        dash.get("/api/v1/overview").json()["lastSprintEndedAt"],
        "2026-12-11T18:00:00Z"
    );
}

#[test]
fn a_review_the_owner_replied_to_is_not_served_while_the_lead_revises_it() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    // The owner replied: the sprint is back with the lead, the review it left behind is stale.
    let stale = sprint_review(&[("Reminders go out.", false, "Not yet.")], &["common.md"]);
    let revising = sprint_at(
        REVIEWED_SPRINT,
        SprintStage::Reviewing,
        &["Reminders go out."],
        Some(stale.clone()),
    );
    dash.store.write_record("sprint.json", &revising).unwrap();
    keep_review(&dash.store, REVIEWED_SPRINT, stale);

    let listed = dash.get("/api/v1/sprints?current=true").json();

    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["planned"], json!(["Reminders go out."]));
    assert_eq!(listed[0]["reviewed"], false);
    assert_eq!(listed[0]["keyResults"], json!([]));
    assert_eq!(
        (
            listed[0]["agreements"].clone(),
            listed[0]["agreementState"].clone()
        ),
        (json!([]), json!("unknown"))
    );

    // As the sprint ends its record is archived before the next sprint replaces it: listed once.
    let mut archived = revising;
    archived.ended_at = Some("2026-12-13T09:00:00Z".into());
    dash.store
        .write_record(&Store::sprint_record(REVIEWED_SPRINT), &archived)
        .unwrap();

    let handed_over = dash.get("/api/v1/sprints?current=true").json();

    assert_eq!(handed_over.as_array().unwrap().len(), 1, "{handed_over}");
    assert_eq!(handed_over[0]["endedAt"], "2026-12-13T09:00:00Z");
}

#[test]
fn free_text_newly_served_with_sprints_is_masked() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    let secret = "lin_api_heldvalue0123456789";
    let mut held = ovenspring_store::credentials::Credentials::default();
    held.linear.api_key = Some(secret.into());
    ovenspring_store::credentials::write(&dash.credentials, &held).unwrap();
    let written = format!("Reminders use {secret}.");
    let review = sprint_review(&[(&written, true, &format!("Sent with {secret}."))], &[]);
    let current = sprint_at(
        REVIEWED_SPRINT,
        SprintStage::AwaitingReviewApproval,
        &[&written],
        Some(review),
    );
    dash.store.write_record("sprint.json", &current).unwrap();

    let listed = dash.get("/api/v1/sprints?current=true").json();

    assert!(!listed.to_string().contains(secret), "{listed}");
    assert_eq!(listed[0]["planned"][0], "Reminders use [masked].");
    assert_eq!(
        listed[0]["keyResults"][0]["text"],
        "Reminders use [masked]."
    );
    assert_eq!(
        listed[0]["keyResults"][0]["evidence"],
        "Sent with [masked]."
    );

    // Credentials that cannot be read leave nothing to mask with: no text is served.
    std::fs::remove_file(&dash.credentials).unwrap();
    std::fs::create_dir(&dash.credentials).unwrap();

    let unreadable = dash.get("/api/v1/sprints?current=true");

    assert_eq!(unreadable.status, 500);
    assert!(!unreadable.body.contains(secret));
}

/// GH-208 in Build after a replan at 11:00: under the plan installed at 09:00 its third task's
/// file was implemented and its test review ran twice around an applied correction; the new plan
/// reuses that file for its task 3, implemented at 12:00 and reviewed once.
fn write_replanned_build(store: &Store) {
    write_journey_sprint(store, &[("GH-208", &[])]);
    let mut r = IssueRecord::new("GH-208", "Tax rates", vec![], JOURNEY_SPRINT);
    r.begun_at = "2026-12-12T08:30:00Z".into();
    r.flow.stage = Stage::running(Step::TestReview);
    r.flow.tasks = [1, 2, 3]
        .map(|n| ovenspring_core::flow::PlannedTask {
            path: format!("plans/tasks/GH-208-task-0{n}.md"),
        })
        .to_vec();
    r.flow.task = 3;
    let request = "Carry out the task in plans/tasks/GH-208-task-03.md.";
    let fail = json!({"result": "fail"});
    requested_item(
        store,
        "GH-208-implement-old",
        (Step::Implement, 1, request),
        &json!({}),
    );
    let test_1 = finished_item(store, "GH-208-test-1", (Step::TestReview, 1), &fail);
    let response = finished_item(
        store,
        "GH-208-response-1",
        (Step::ReviewResponse, 1),
        &json!({"dispositions": [{"id": "F1", "disposition": "apply"}]}),
    );
    finished_item(store, "GH-208-test-2", (Step::TestReview, 2), &fail);
    requested_item(
        store,
        "GH-208-implement-new",
        (Step::Implement, 1, request),
        &json!({}),
    );
    finished_item(store, "GH-208-test-new", (Step::TestReview, 1), &fail);
    r.answered.insert(response, vec![Some(test_1)]);
    store.write_record("issues/GH-208.json", &r).unwrap();
    for (item, step, at) in [
        ("GH-208-implement-old", Step::Implement, "10:00"),
        ("GH-208-test-1", Step::TestReview, "10:10"),
        ("GH-208-response-1", Step::ReviewResponse, "10:20"),
        ("GH-208-test-2", Step::TestReview, "10:30"),
        ("GH-208-implement-new", Step::Implement, "12:00"),
        ("GH-208-test-new", Step::TestReview, "12:10"),
    ] {
        journey_launch(store, (item, step, "build", at, Some((at, json!(0.0)))));
    }
    for at in ["09:00", "11:00"] {
        store
            .append_event(
                &json!({"event": "fact", "issue": "GH-208", "fact": "Planned",
                "from": {"stage": "running", "step": "decompose"},
                "to": {"stage": "running", "step": "implement"},
                "sprint": JOURNEY_SPRINT, "at": format!("2026-12-12T{at}:00Z")}),
            )
            .unwrap();
    }
}

#[test]
fn a_replanned_issue_in_build_serves_its_earlier_plans_test_reviews_apart_from_the_current_tasks() {
    let env = Env::new();
    let dash = Dashboard::with_checks(&env, Checks { refuse: None });
    write_replanned_build(&dash.store);

    let o = dash.get("/api/v1/overview").json();

    let row = o["issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "GH-208")
        .unwrap()
        .clone();
    assert_eq!(
        row["repetition"],
        json!([
            {"step": "test-review", "task": null, "round": 2, "corrections": 1, "earlierPlan": true},
            {"step": "test-review", "task": 3, "round": 1, "corrections": 0, "earlierPlan": false}
        ])
    );
}
