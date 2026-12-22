//! `/api/v1`: JSON for the dashboard app.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ovenspring_core::config::Config;
use ovenspring_daemon::download::{self, Scope};
use ovenspring_daemon::events::{self, EventsQuery};
use ovenspring_daemon::{DaemonError, history, overview, records};
use ovenspring_store::credentials::{self, Credentials};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::settings::{Refusal, SettingsSection};
use crate::setup::{RunRequest, SetupCheck, SetupRefused, SetupRequest};
use crate::{Shared, settings, setup};

pub(crate) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/overview", get(get_overview))
        .route("/goal", put(put_goal))
        .route("/setup", get(get_setup).put(put_setup))
        .route("/setup/check", post(post_setup_check))
        .route("/setup/run", put(put_setup_run))
        .route("/issues/{key}", get(get_issue))
        .route("/issues/{key}/cancel", post(post_cancel))
        .route("/issues/{key}/prototype", get(get_prototype))
        .route("/sprints", get(get_sprints))
        .route("/launches", get(get_launches))
        .route("/launches/{id}", get(get_launch))
        .route("/launches/{id}/log", get(get_launch_log))
        .route("/events", get(get_events))
        .route("/export", get(get_export))
        .route("/settings", get(get_settings))
        .route("/settings/{section}", put(put_settings))
        .route("/skills", get(get_skills))
        .route("/version", get(get_version))
}

/// Every refused or failed call answers this: why, by the field or section it concerns, or by
/// `request` when it concerns the request as a whole.
#[derive(Debug, Serialize, TS)]
pub struct ApiErrors {
    pub errors: BTreeMap<String, String>,
}

fn refuse(status: StatusCode, errors: BTreeMap<String, String>) -> Response {
    (status, Json(ApiErrors { errors })).into_response()
}

fn refuse_request(status: StatusCode, why: &str) -> Response {
    refuse(
        status,
        BTreeMap::from([("request".to_owned(), why.to_owned())]),
    )
}

/// A failure the owner cannot fix from the request: logged, and answered without details.
fn internal(e: &impl std::fmt::Display) -> Response {
    eprintln!("ovenspring: dashboard: {e}");
    refuse_request(
        StatusCode::INTERNAL_SERVER_ERROR,
        "The factory could not read its records.",
    )
}

/// The goal as it is saved.
#[derive(Debug, Serialize, TS)]
pub struct GoalSaved {
    pub goal: String,
}

async fn get_overview(State(shared): State<Arc<Shared>>) -> Response {
    tokio::task::spawn_blocking(move || {
        match overview::of_repo(&shared.context.store, &shared.context.repo) {
            Ok(mut o) => {
                let held = held_credentials(&shared);
                let secrets = held.as_ref().map(Credentials::values);
                for request in &mut o.decisions {
                    mask_request(request, secrets.as_deref());
                }
                for row in &mut o.issues {
                    mask(&mut row.ending_reason, secrets.as_deref());
                }
                Json(o).into_response()
            }
            Err(e) => internal(&e),
        }
    })
    .await
    .unwrap_or_else(|e| internal(&e))
}

async fn get_version(State(shared): State<Arc<Shared>>) -> Response {
    Json(shared.versions.state(&shared.context.version)).into_response()
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct GoalRequest {
    text: String,
}

async fn put_goal(State(shared): State<Arc<Shared>>, Json(body): Json<GoalRequest>) -> Response {
    let store = &shared.context.store;
    match records::set_goal(store, &body.text) {
        Ok(()) => match records::goal(store) {
            Ok(goal) => Json(GoalSaved { goal }).into_response(),
            Err(e) => internal(&e),
        },
        Err(DaemonError::Invalid(message)) => refuse(
            StatusCode::BAD_REQUEST,
            BTreeMap::from([("text".to_owned(), message)]),
        ),
        Err(e) => internal(&e),
    }
}

async fn get_setup(State(shared): State<Arc<Shared>>) -> Response {
    match setup::state(&shared.context) {
        Ok(state) => Json(state).into_response(),
        Err(e) => internal(&e),
    }
}

// The checks call Slack, the tracker and GitHub, and start the product; they run off the
// server's own thread.

async fn post_setup_check(
    State(shared): State<Arc<Shared>>,
    Json(body): Json<SetupCheck>,
) -> Response {
    match tokio::task::spawn_blocking(move || setup::check(&shared.context, &body)).await {
        Ok(Ok(found)) => Json(found).into_response(),
        Ok(Err(errors)) => refuse(StatusCode::BAD_REQUEST, errors),
        Err(e) => internal(&e),
    }
}

async fn put_setup(State(shared): State<Arc<Shared>>, Json(body): Json<SetupRequest>) -> Response {
    setup_answer(
        tokio::task::spawn_blocking(move || {
            shared.with_connection_writes(|| setup::save(&shared.context, &body))
        })
        .await,
    )
}

async fn put_setup_run(
    State(shared): State<Arc<Shared>>,
    Json(body): Json<RunRequest>,
) -> Response {
    setup_answer(
        tokio::task::spawn_blocking(move || {
            shared.with_connection_writes(|| setup::save_run(&shared.context, body))
        })
        .await,
    )
}

fn setup_answer(
    result: Result<Result<setup::SetupState, SetupRefused>, tokio::task::JoinError>,
) -> Response {
    match result {
        Ok(Ok(state)) => Json(state).into_response(),
        Ok(Err(SetupRefused::Invalid(errors))) => refuse(StatusCode::BAD_REQUEST, errors),
        Ok(Err(SetupRefused::Done)) => refuse_request(
            StatusCode::CONFLICT,
            "This step of setup is done; change it in Settings.",
        ),
        Ok(Err(SetupRefused::Failed(e))) => internal(&e),
        Err(e) => internal(&e),
    }
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CancelRequest {
    /// Why the owner cancels it, told to the tracker; may be empty.
    words: String,
    /// The `begunAt` of the run the owner's page showed; the cancel reaches only that run.
    begun_at: String,
}

/// The owner cancels an issue; the factory ends it within seconds, on its next pass.
async fn post_cancel(
    State(shared): State<Arc<Shared>>,
    Path(key): Path<String>,
    Json(body): Json<CancelRequest>,
) -> Response {
    match records::request_cancel(&shared.context.store, &key, &body.words, &body.begun_at) {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(DaemonError::Invalid(why)) => refuse_request(StatusCode::CONFLICT, &why),
        Err(e) => internal(&e),
    }
}

/// One run of an issue (`?sprint=`; the working record, else the latest run, when none is named).
/// A sprint that is not a known sprint id holds no run of it. Its decision reads as delivered only
/// in the Slack place the settings file names, as the overview reads it.
async fn get_issue(
    State(shared): State<Arc<Shared>>,
    Path(key): Path<String>,
    Query(run): Query<RunQuery>,
) -> Response {
    tokio::task::spawn_blocking(move || {
        let saved = Config::read(&shared.context.repo)
            .ok()
            .as_ref()
            .and_then(ovenspring_daemon::slack_place);
        match history::issue_detail(
            &shared.context.store,
            &key,
            run.sprint.as_deref(),
            saved.as_ref(),
        ) {
            Ok(Some(mut detail)) => {
                let held = held_credentials(&shared);
                mask_issue(
                    &mut detail,
                    held.as_ref().map(Credentials::values).as_deref(),
                );
                Json(detail).into_response()
            }
            Ok(None) => refuse_request(StatusCode::NOT_FOUND, "No such issue."),
            Err(e) => internal(&e),
        }
    })
    .await
    .unwrap_or_else(|e| internal(&e))
}

/// One run of an issue: the sprint's, when one is named.
#[derive(Deserialize)]
struct RunQuery {
    sprint: Option<String>,
}

/// The prototype of one run of the issue (`?sprint=`; the working record, else the latest run,
/// when none is named) as the page it is. An agent wrote it, so it runs sandboxed: in an opaque
/// origin, it cannot read the dashboard's API or send it JSON. Its forms submit so it can simulate
/// a save in place, but never to a URL.
async fn get_prototype(
    State(shared): State<Arc<Shared>>,
    Path(key): Path<String>,
    Query(run): Query<RunQuery>,
) -> Response {
    match history::prototype_html(&shared.context.store, &key, run.sprint.as_deref()) {
        Ok(Some(html)) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (
                    header::CONTENT_SECURITY_POLICY,
                    "sandbox allow-scripts allow-forms; form-action 'none'",
                ),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            html,
        )
            .into_response(),
        Ok(None) => refuse_request(StatusCode::NOT_FOUND, "This issue has no prototype."),
        Err(e) => internal(&e),
    }
}

/// Which sprints `/sprints` lists: the ended ones, or with `current=true` the current sprint first.
#[derive(Deserialize)]
struct SprintsQuery {
    #[serde(default)]
    current: bool,
}

/// The sprints that ended, newest first, or with `?current=true` the current sprint before them.
/// What their plans and reviews wrote is masked with the held credentials; when those cannot be
/// read, nothing is served rather than unmasked text.
async fn get_sprints(
    State(shared): State<Arc<Shared>>,
    Query(query): Query<SprintsQuery>,
) -> Response {
    tokio::task::spawn_blocking(move || {
        let store = &shared.context.store;
        let listed = if query.current {
            history::sprints(store)
        } else {
            history::ended_sprints(store)
        };
        let mut sprints = match listed {
            Ok(sprints) => sprints,
            Err(e) => return internal(&e),
        };
        let held = match credentials::read(&shared.context.credentials) {
            Ok(held) => held,
            Err(e) => return internal(&e),
        };
        let secrets = held.values();
        for sprint in &mut sprints {
            mask_sprint(sprint, &secrets);
        }
        Json(sprints).into_response()
    })
    .await
    .unwrap_or_else(|e| internal(&e))
}

/// The free text a sprint's record holds: its purpose, key results, judgments and issue titles.
fn mask_sprint(sprint: &mut history::EndedSprint, secrets: &[&str]) {
    sprint.purpose = download::mask(&sprint.purpose, secrets);
    for text in &mut sprint.planned {
        *text = download::mask(text, secrets);
    }
    for k in &mut sprint.key_results {
        k.text = download::mask(&k.text, secrets);
        k.evidence = download::mask(&k.evidence, secrets);
    }
    for issue in &mut sprint.issues {
        issue.title = download::mask(&issue.title, secrets);
    }
}

#[derive(Deserialize)]
struct LaunchFilter {
    sprint: Option<String>,
    issue: Option<String>,
}

/// The credentials the factory holds, to mask what is served; `None`, logged, when they cannot be
/// read, so what would need masking is withheld instead.
fn held_credentials(shared: &Shared) -> Option<Credentials> {
    credentials::read(&shared.context.credentials)
        .inspect_err(|e| eprintln!("ovenspring: dashboard: {e}"))
        .ok()
}

/// Free text the records hold, masked with `secrets`, or withheld when they are unknown.
fn mask(text: &mut Option<String>, secrets: Option<&[&str]>) {
    *text = match secrets {
        Some(secrets) => text.as_deref().map(|t| download::mask(t, secrets)),
        None => None,
    };
}

/// A launch's issue title and why its review was blocked, the free text its row adds to the
/// records.
fn mask_launch(row: &mut history::LaunchRow, secrets: Option<&[&str]>) {
    mask(&mut row.issue_title, secrets);
    mask(&mut row.detail.blocked_reason, secrets);
}

/// A request's decision text and its proposed issues' titles, the free text it adds to the wait.
fn mask_request(request: &mut overview::Request, secrets: Option<&[&str]>) {
    mask(&mut request.summary, secrets);
    for proposed in &mut request.proposed {
        mask(&mut proposed.title, secrets);
    }
}

/// The free text an issue's page adds to its record: its request, the owner's answers and the
/// questions they answer, the recorded document paths and why it ended. Without `secrets` the
/// answers and documents are withheld.
fn mask_issue(detail: &mut history::IssueDetail, secrets: Option<&[&str]>) {
    if let Some(request) = &mut detail.decision {
        mask_request(request, secrets);
    }
    mask(&mut detail.ending_reason, secrets);
    let Some(secrets) = secrets else {
        detail.answers.clear();
        detail.documents.clear();
        detail.history_incomplete = true;
        return;
    };
    for a in &mut detail.answers {
        a.question = download::mask(&a.question, secrets);
        a.text = a.text.as_deref().map(|t| download::mask(t, secrets));
    }
    for path in &mut detail.documents {
        *path = download::mask(path, secrets);
    }
}

async fn get_launches(
    State(shared): State<Arc<Shared>>,
    Query(f): Query<LaunchFilter>,
) -> Response {
    tokio::task::spawn_blocking(move || {
        match history::launch_rows(
            &shared.context.store,
            f.sprint.as_deref(),
            f.issue.as_deref(),
        ) {
            Ok(mut rows) => {
                let held = held_credentials(&shared);
                let secrets = held.as_ref().map(Credentials::values);
                for row in &mut rows {
                    mask_launch(row, secrets.as_deref());
                }
                Json(rows).into_response()
            }
            Err(e) => internal(&e),
        }
    })
    .await
    .unwrap_or_else(|e| internal(&e))
}

fn no_launch() -> Response {
    refuse_request(StatusCode::NOT_FOUND, "No such launch.")
}

async fn get_launch(State(shared): State<Arc<Shared>>, Path(id): Path<String>) -> Response {
    tokio::task::spawn_blocking(
        move || match history::launch_detail(&shared.context.store, &id) {
            Ok(Some(mut detail)) => {
                let held = held_credentials(&shared);
                mask_launch(
                    &mut detail.row,
                    held.as_ref().map(Credentials::values).as_deref(),
                );
                Json(detail).into_response()
            }
            Ok(None) => no_launch(),
            Err(e) => internal(&e),
        },
    )
    .await
    .unwrap_or_else(|e| internal(&e))
}

async fn get_launch_log(State(shared): State<Arc<Shared>>, Path(id): Path<String>) -> Response {
    tokio::task::spawn_blocking(
        move || match history::launch_log(&shared.context.store, &id) {
            Ok(Some(log)) => (
                [(
                    axum::http::header::CONTENT_TYPE,
                    "text/plain; charset=utf-8",
                )],
                log,
            )
                .into_response(),
            Ok(None) => no_launch(),
            Err(e) => internal(&e),
        },
    )
    .await
    .unwrap_or_else(|e| internal(&e))
}

#[derive(Deserialize)]
struct EventsParams {
    show: Option<String>,
    issue: Option<String>,
    sprint: Option<String>,
    from: Option<String>,
}

impl EventsParams {
    /// The query the page asked for, or why each parameter it cannot be is refused.
    fn query(self) -> Result<EventsQuery, BTreeMap<String, String>> {
        let mut errors = BTreeMap::new();
        let show = match self.show.as_deref().map(str::parse).transpose() {
            Ok(show) => show.unwrap_or_default(),
            Err(why) => {
                errors.insert("show".to_owned(), why);
                events::Show::All
            }
        };
        let from = self
            .from
            .as_deref()
            .map(str::parse::<u64>)
            .transpose()
            .unwrap_or_else(|_| {
                errors.insert(
                    "from".to_owned(),
                    "Give the number of the oldest line to list.".to_owned(),
                );
                None
            });
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(EventsQuery {
            show,
            issue: self.issue,
            sprint: self.sprint,
            from,
        })
    }
}

/// Records' event lines, every string masked with the held credentials.
async fn get_events(
    State(shared): State<Arc<Shared>>,
    Query(params): Query<EventsParams>,
) -> Response {
    let query = match params.query() {
        Ok(query) => query,
        Err(errors) => return refuse(StatusCode::BAD_REQUEST, errors),
    };
    tokio::task::spawn_blocking(move || {
        let held = match credentials::read(&shared.context.credentials) {
            Ok(held) => held,
            Err(e) => return internal(&e),
        };
        // Notices are on unless the settings in force say otherwise, as the daemon reads them.
        let notices = Config::read(&shared.context.repo).map_or(true, |c| c.notices.errors);
        match events::page(&shared.context.store, &query, notices, &held.values()) {
            Ok(page) => Json(page).into_response(),
            Err(e) => internal(&e),
        }
    })
    .await
    .unwrap_or_else(|e| internal(&e))
}

#[derive(Deserialize)]
struct ExportQuery {
    scope: String,
}

/// The records of a sprint or an issue as one JSON Lines attachment, every secret masked.
async fn get_export(State(shared): State<Arc<Shared>>, Query(q): Query<ExportQuery>) -> Response {
    let Some(scope) = Scope::parse(&q.scope) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            BTreeMap::from([(
                "scope".to_owned(),
                "Ask for `sprint:<id>` or `issue:<key>`.".to_owned(),
            )]),
        );
    };
    tokio::task::spawn_blocking(move || {
        let held = match credentials::read(&shared.context.credentials) {
            Ok(held) => held,
            Err(e) => return internal(&e),
        };
        match download::download(&shared.context.store, &scope, &held.values()) {
            Ok(text) => (
                [
                    (
                        axum::http::header::CONTENT_TYPE,
                        "application/jsonl; charset=utf-8".to_owned(),
                    ),
                    (
                        axum::http::header::CONTENT_DISPOSITION,
                        format!("attachment; filename=\"ovenspring-{}.jsonl\"", scope.name()),
                    ),
                ],
                text,
            )
                .into_response(),
            Err(e) => internal(&e),
        }
    })
    .await
    .unwrap_or_else(|e| internal(&e))
}

fn refused(refusal: Refusal) -> Response {
    match refusal {
        Refusal::Unconfigured(why) => refuse_request(StatusCode::CONFLICT, &why),
        Refusal::Invalid(errors) => refuse(StatusCode::BAD_REQUEST, errors),
        Refusal::Failed(e) => internal(&e),
    }
}

async fn get_settings(State(shared): State<Arc<Shared>>) -> Response {
    match settings::state(&shared.context) {
        Ok(state) => Json(state).into_response(),
        Err(refusal) => refused(refusal),
    }
}

async fn put_settings(
    State(shared): State<Arc<Shared>>,
    Path(section): Path<SettingsSection>,
    Json(body): Json<serde_json::Value>,
) -> Response {
    // A connection section calls the tracker or Slack; that runs off the server's own thread.
    let result = tokio::task::spawn_blocking(move || {
        shared.with_connection_writes(|| settings::save(&shared.context, section, body))
    })
    .await;
    match result {
        Ok(Ok(state)) => Json(state).into_response(),
        Ok(Err(refusal)) => refused(refusal),
        Err(e) => internal(&e),
    }
}

async fn get_skills(State(shared): State<Arc<Shared>>) -> Response {
    match settings::skills(&shared.context) {
        Ok(skills) => Json(skills).into_response(),
        Err(e) => internal(&e),
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::path::Path;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use super::*;
    use ovenspring_integrations::channel::slack::SlackRefusal;

    use crate::setup::{CheckedGitHub, SetupChecks, SlackSetup, TrackerSetup};
    use crate::test_support::configured;

    const TIMEOUT: Duration = Duration::from_secs(10);

    struct BlockingChecks {
        slack_entered: mpsc::Sender<()>,
        release_slack: Mutex<mpsc::Receiver<()>>,
    }

    impl SetupChecks for BlockingChecks {
        fn tracker(&self, _: &Path, _: &TrackerSetup, _: Option<&str>) -> Result<String, String> {
            Ok("checked".into())
        }

        fn slack(&self, slack: &SlackSetup) -> Result<String, SlackRefusal> {
            if slack.channel.as_deref() == Some("C9999999999") {
                self.slack_entered.send(()).unwrap();
                self.release_slack
                    .lock()
                    .unwrap()
                    .recv()
                    .map_err(|_| SlackRefusal {
                        part: ovenspring_integrations::channel::slack::SlackPart::Channel,
                        why: "save test stopped".into(),
                    })?;
            }
            Ok("checked".into())
        }

        fn github(&self, _: &Path, _: Option<&str>, _: &str) -> Result<CheckedGitHub, String> {
            unreachable!("only Slack and tracker are saved")
        }
    }

    fn put(addr: SocketAddr, path: &str, body: &serde_json::Value) -> u16 {
        use ovenspring_integrations::http::{Method, Request, Transport, Ureq};
        Ureq::new()
            .send(&Request {
                method: Method::Put,
                url: format!("http://{addr}{path}"),
                headers: Vec::new(),
                body: Some(body.clone()),
                raw: None,
                limit: None,
            })
            .unwrap()
            .status
    }

    #[test]
    fn settings_saves_do_not_overwrite_each_others_connection_fields() {
        let temp = tempfile::tempdir().unwrap();
        let (slack_entered_tx, slack_entered_rx) = mpsc::channel();
        let (release, release_slack_rx) = mpsc::channel();
        let checks = Arc::new(BlockingChecks {
            slack_entered: slack_entered_tx,
            release_slack: Mutex::new(release_slack_rx),
        });
        let (lock_attempt_tx, lock_attempt_rx) = mpsc::channel();
        let context = configured(temp.path(), checks);
        let repo = context.repo.clone();
        let credentials = context.credentials.clone();
        let server = crate::start_with_connection_writes(
            context,
            0,
            Arc::new(crate::ConnectionWriteLock {
                before_lock: Some(lock_attempt_tx),
                ..Default::default()
            }),
        )
        .unwrap();

        // On panic, disconnect the blocked check before Server joins its runtime.
        let release_slack_tx = release;
        let addr = server.addr;
        let a = std::thread::spawn(move || {
            put(
                addr,
                "/api/v1/settings/slack",
                &serde_json::json!({
                    "channel": "C9999999999",
                    "owners": ["U9999999999"],
                    "botToken": "xoxb-new-value",
                    "appToken": "xapp-new-value"
                }),
            )
        });
        lock_attempt_rx
            .recv_timeout(TIMEOUT)
            .expect("the first save reached the shared lock");
        slack_entered_rx
            .recv_timeout(TIMEOUT)
            .expect("the first save reached its connection check");
        assert!(
            server.try_with_connection_writes(|| ()).is_none(),
            "the daemon defers its refresh during a save"
        );

        let b = std::thread::spawn(move || {
            put(
                addr,
                "/api/v1/settings/tracker",
                &serde_json::json!({
                    "kind": "linear",
                    "team": "TEAM-B",
                    "filter": null,
                    "depth": 1,
                    "apiKey": "lin_api-new-value"
                }),
            )
        });
        lock_attempt_rx
            .recv_timeout(TIMEOUT)
            .expect("the second save reached the shared lock before A was released");
        release_slack_tx.send(()).unwrap();

        assert_eq!(a.join().unwrap(), 200);
        assert_eq!(b.join().unwrap(), 200);
        let config = Config::read(&repo).unwrap();
        assert_eq!(
            config.chosen_slack().and_then(|s| s.channel.as_deref()),
            Some("C9999999999")
        );
        assert_eq!(
            config.tracker.kind,
            ovenspring_core::config::TrackerKind::Linear
        );
        assert_eq!(config.tracker.team.as_deref(), Some("TEAM-B"));
        let saved = ovenspring_store::credentials::read(&credentials).unwrap();
        assert!(matches!(
            saved.slack.bot_token.as_deref(),
            Some("xoxb-new-value")
        ));
        assert!(matches!(
            saved.slack.app_token.as_deref(),
            Some("xapp-new-value")
        ));
        assert!(matches!(
            saved.linear.api_key.as_deref(),
            Some("lin_api-new-value")
        ));
    }
}
