//! The owner's own coding agent session: what it reads of the waits on the owner, and the files
//! through which its responses reach the daemon and their results come back. The session's
//! process (`ovenspring mcp`) only reads records and writes requests; the daemon applies them.

use ovenspring_core::config::{Config, MergeBy, Way};
use ovenspring_integrations::channel::{Button, DecisionKind};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::overview::Ask;
use crate::owner::{By, DecisionRecord, DecisionStatus, PreviewTo, TextAnswer};
use crate::{Daemon, DaemonError, records};
use ovenspring_store::{Store, StoreError};

/// Where the session's process leaves a response for the daemon, in the isolated directory.
const REQUESTS: &str = "session/requests";
/// Where the daemon leaves the result of each response for the process that asked.
const RESULTS: &str = "session/results";

/// What a request refused because the owner has not chosen their coding agent session says.
pub const OFF: &str = "Your coding agent session is not chosen in Settings, under How you talk with the factory; nothing was done.";
/// What an answer without text says.
pub const NO_TEXT: &str = "An answer needs its text; nothing was done.";
/// What a request file the daemon could not read is answered with.
const UNREADABLE: &str = "Oven Spring could not read this response; nothing was done.";

/// What a response to decision `id`, unknown or settled, says.
pub fn not_open(id: &str) -> String {
    format!("There is no open request {id} in this repository; it may have been settled already.")
}

/// What a response decision `d` does not take says.
pub fn not_offered(d: &DecisionRecord, response: Response) -> String {
    let name = serde_json::to_value(response)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    format!("“{}” does not take {name}; nothing was done.", d.title)
}

/// A response the owner gives a decision from their session: a button of its Slack message,
/// Preview of a merge request, or a text answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Response {
    Approve,
    Hold,
    Resolved,
    Cancel,
    Preview,
    Answer,
}

impl From<Button> for Response {
    fn from(b: Button) -> Response {
        match b {
            Button::Approve => Response::Approve,
            Button::Hold => Response::Hold,
            Button::Resolved => Response::Resolved,
            Button::Cancel => Response::Cancel,
        }
    }
}

/// The responses decision `d` takes: what its Slack message offers, with Preview on a merge
/// request when the product can be started (`preview`), and none once it is settled.
pub fn offers(d: &DecisionRecord, preview: bool) -> Vec<Response> {
    if !matches!(d.status, DecisionStatus::Pending | DecisionStatus::Unsent) {
        return Vec::new();
    }
    ovenspring_integrations::channel::buttons(d.kind, d.issue.is_some())
        .into_iter()
        .map(Response::from)
        .chain((d.kind == DecisionKind::Merge && preview).then_some(Response::Preview))
        .chain(
            crate::owner::reply_reaches(d)
                .is_some()
                .then_some(Response::Answer),
        )
        .collect()
}

/// A wait on the owner as the session lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionWait {
    /// The decision that asks; none for a pull request waiting on the owner on GitHub.
    pub id: Option<String>,
    pub issue: Option<String>,
    pub ask: Ask,
    pub title: String,
    pub delivered: bool,
    pub link: Option<String>,
    pub responses: Vec<Response>,
    /// For a pull request waiting on GitHub: what it waits for, and where to act on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// What the working agreements pull request waiting for the owner's merge says.
const AGREEMENTS_MERGE: &str = "Merge the working agreements and knowledge on GitHub. The next sprint is proposed once they are merged.";
/// What the working agreements pull request waiting for the owner's approving review says.
const AGREEMENTS_APPROVE: &str = "Approve the working agreements and knowledge on GitHub. The factory then merges them and proposes the next sprint.";

/// What waits on the owner in this repository, as the dashboard reads it: the working agreements
/// pull request first, then `overview::waits`, with each decision's id and the responses it takes.
pub fn requests(store: &Store, config: &Config) -> Result<Vec<SessionWait>, DaemonError> {
    let issues = records::issues(store)?;
    let ready = records::ready_notices(store)?;
    let open: Vec<DecisionRecord> = records::decisions(store)?
        .into_iter()
        .filter(|d| matches!(d.status, DecisionStatus::Unsent | DecisionStatus::Pending))
        .collect();
    let sprint = records::sprint(store)?;
    let purpose = sprint
        .as_ref()
        .and_then(|s| s.plan.as_ref())
        .map(|p| p.purpose.as_str());
    let preview = config.app.start.is_some();
    let agreements =
        crate::overview::merge_agreements(sprint.as_ref(), Some(config)).map(|w| SessionWait {
            id: None,
            issue: w.issue,
            ask: w.ask,
            title: w.title,
            delivered: w.delivered,
            link: w.link,
            responses: Vec::new(),
            text: Some(
                match config.merge.by {
                    MergeBy::Owner => AGREEMENTS_MERGE,
                    MergeBy::Factory => AGREEMENTS_APPROVE,
                }
                .to_owned(),
            ),
        });
    let waits = crate::overview::waits(&open, &issues, &ready, purpose)
        .into_iter()
        .map(|w| {
            let decision = w
                .decision
                .as_deref()
                .and_then(|id| open.iter().find(|d| d.id == id));
            let text = match decision {
                Some(_) => None,
                None => w
                    .shown
                    .issue
                    .as_deref()
                    .and_then(|key| issues.iter().find(|r| r.key() == key))
                    .map(|r| {
                        format!(
                            "{}\nMerge it on GitHub.",
                            crate::owner::ready_text(r, config)
                        )
                    }),
            };
            SessionWait {
                id: w.decision,
                issue: w.shown.issue,
                ask: w.shown.ask,
                title: w.shown.title,
                delivered: w.shown.delivered,
                link: w.shown.link,
                responses: decision.map(|d| offers(d, preview)).unwrap_or_default(),
                text,
            }
        });
    Ok(agreements.into_iter().chain(waits).collect())
}

/// The status line for `waits` requests waiting on the owner; none when nothing waits.
pub fn status_line(waits: usize) -> Option<String> {
    match waits {
        0 => None,
        1 => Some("Oven Spring: 1 request waits for you".into()),
        n => Some(format!("Oven Spring: {n} requests wait for you")),
    }
}

/// A document a decision asks the owner to read, as its Slack message attaches it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Document {
    pub name: String,
    pub content: String,
}

/// An open decision as the session reads it: what its Slack message and thread hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reading {
    pub id: String,
    pub title: String,
    /// The summary and the details, all the text its Slack thread holds.
    pub text: String,
    pub documents: Vec<Document>,
    pub responses: Vec<Response>,
}

/// The open decision `id`: one still Pending or Unsent. The id is looked up among the recorded
/// decisions, never used as a path.
pub fn open_decision(store: &Store, id: &str) -> Result<Option<DecisionRecord>, DaemonError> {
    Ok(records::decisions(store)?
        .into_iter()
        .find(|d| d.id == id)
        .filter(|d| matches!(d.status, DecisionStatus::Pending | DecisionStatus::Unsent)))
}

/// The open decision `id` with its documents and responses; none when it is unknown or settled.
pub fn read(store: &Store, config: &Config, id: &str) -> Result<Option<Reading>, DaemonError> {
    let Some(d) = open_decision(store, id)? else {
        return Ok(None);
    };
    let documents = crate::owner::documents(store, &d)?
        .into_iter()
        .map(|(name, content)| Document { name, content })
        .collect();
    Ok(Some(Reading {
        responses: offers(&d, config.app.start.is_some()),
        id: d.id,
        title: d.title,
        text: d.text,
        documents,
    }))
}

/// What the approval form asks: the decision's title and the summary its Slack message shows.
pub fn approval_question(d: &DecisionRecord) -> String {
    format!(
        "Approve {}?\n\n{}",
        d.title,
        crate::owner::split_details(&d.text).0
    )
}

/// A response from the session, for the daemon to apply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRequest {
    pub decision: String,
    pub response: Response,
    /// The answer's text, for `answer` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// What a response came to, as the tool call returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionResult {
    /// The response took effect.
    pub settled: bool,
    pub text: String,
}

/// Leaves `request` for the daemon and returns the name its result will have. The name is made
/// from this process and the time, never from input.
pub fn submit(store: &Store, request: &SessionRequest) -> Result<String, DaemonError> {
    let name = format!(
        "{}-{}",
        std::process::id(),
        jiff::Timestamp::now().as_nanosecond()
    );
    store.write_isolated(&format!("{REQUESTS}/{name}.json"), request)?;
    Ok(name)
}

/// Leaves the result of the request named `name` for the process that asked.
pub(crate) fn write_result(
    store: &Store,
    name: &str,
    result: &SessionResult,
) -> Result<(), DaemonError> {
    store.write_isolated(&format!("{RESULTS}/{name}.json"), result)?;
    Ok(())
}

/// A result that changed nothing, saying why.
fn refused(text: impl Into<String>) -> SessionResult {
    SessionResult {
        settled: false,
        text: text.into(),
    }
}

impl Daemon {
    /// Applies the responses the owner's session left, each through the handler a Slack press or
    /// reply uses, and leaves each one's result. Each request is deleted before it is applied, so
    /// none is applied twice, and every one is taken in before the first failure is reported.
    pub(crate) fn take_session_responses(&mut self) -> Result<(), DaemonError> {
        let mut first_error = None;
        for name in self.store.isolated_names(REQUESTS)? {
            let rel = format!("{REQUESTS}/{name}.json");
            let path = self.store.isolated().join(&rel);
            let request = match self.store.read_isolated::<SessionRequest>(&rel) {
                Ok(Some(request)) => request,
                Ok(None) => continue,
                Err(StoreError::Corrupt { .. }) => {
                    std::fs::remove_file(&path).map_err(StoreError::io(&path))?;
                    self.event(&json!({"event": "session-request-invalid", "name": name}))?;
                    write_result(&self.store, &name, &refused(UNREADABLE))?;
                    continue;
                }
                // Read again on a later pass.
                Err(e) => {
                    first_error.get_or_insert(e.into());
                    continue;
                }
            };
            std::fs::remove_file(&path).map_err(StoreError::io(&path))?;
            let result = match self.apply_session_request(&name, &request) {
                Ok(result) => result,
                Err(e) => {
                    let result = refused(format!("The response could not be completed: {e}"));
                    first_error.get_or_insert(e);
                    Some(result)
                }
            };
            if let Some(result) = result {
                write_result(&self.store, &name, &result)?;
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Applies `request`, named `name`, and returns its result; none for a preview, whose start
    /// leaves its own. The setting is read from the configuration file as the request is applied,
    /// so a request that reaches the daemon after the owner stopped choosing the session
    /// changes nothing.
    fn apply_session_request(
        &mut self,
        name: &str,
        request: &SessionRequest,
    ) -> Result<Option<SessionResult>, DaemonError> {
        let config = Config::read(&self.paths.repo)
            .map_err(|e| DaemonError::Invalid(format!("the settings could not be read: {e}")))?;
        if !config.chooses(Way::Session) {
            return Ok(Some(refused(OFF)));
        }
        let Some(d) = open_decision(&self.store, &request.decision)? else {
            let text = match records::decisions(&self.store)?
                .into_iter()
                .find(|d| d.id == request.decision)
            {
                Some(d) => format!("“{}” was already settled; nothing changed.", d.title),
                None => not_open(&request.decision),
            };
            return Ok(Some(refused(text)));
        };
        if !offers(&d, config.app.start.is_some()).contains(&request.response) {
            return Ok(Some(refused(not_offered(&d, request.response))));
        }
        let button = match request.response {
            Response::Approve => Button::Approve,
            Response::Hold => Button::Hold,
            Response::Resolved => Button::Resolved,
            Response::Cancel => Button::Cancel,
            Response::Answer => return self.answer_from_session(d, request.text.as_deref()),
            Response::Preview => {
                let Some(key) = d.issue.clone() else {
                    return Ok(Some(refused(not_offered(&d, request.response))));
                };
                let to = PreviewTo::Session {
                    name: name.to_owned(),
                    decision: d.id,
                };
                self.start_preview(&key, &By::Mcp, to)?;
                return Ok(None);
            }
        };
        Ok(Some(match self.press(&d.id, button, &By::Mcp)? {
            Some(done) => SessionResult {
                settled: true,
                text: format!("{done}."),
            },
            None => refused(not_offered(&d, request.response)),
        }))
    }

    fn answer_from_session(
        &mut self,
        d: DecisionRecord,
        text: Option<&str>,
    ) -> Result<Option<SessionResult>, DaemonError> {
        let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else {
            return Ok(Some(refused(NO_TEXT)));
        };
        let Some(to) = crate::owner::reply_reaches(&d) else {
            return Ok(Some(refused(not_offered(&d, Response::Answer))));
        };
        self.answer_by_reply(
            d,
            to,
            &TextAnswer {
                text,
                by: &By::Mcp,
                message: None,
            },
        )?;
        Ok(Some(SessionResult {
            settled: true,
            text: "Answered.".into(),
        }))
    }
}

/// The result of the request named `name`, removed as it is returned; none until the daemon has
/// written it.
pub fn take_result(store: &Store, name: &str) -> Result<Option<SessionResult>, DaemonError> {
    let rel = format!("{RESULTS}/{name}.json");
    let Some(result) = store.read_isolated::<SessionResult>(&rel)? else {
        return Ok(None);
    };
    let path = store.isolated().join(&rel);
    std::fs::remove_file(&path).map_err(StoreError::io(&path))?;
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decision(kind: DecisionKind, issue: Option<&str>, status: DecisionStatus) -> DecisionRecord {
        DecisionRecord {
            id: "d1".into(),
            kind,
            issue: issue.map(str::to_owned),
            sprint: None,
            sha: None,
            categories: Vec::new(),
            title: "t".into(),
            text: "x".into(),
            status,
            message: None,
            answer: None,
            procedure: None,
            asked_by: None,
            proposal: None,
        }
    }

    fn offered(kind: DecisionKind, issue: Option<&str>, preview: bool) -> Vec<Response> {
        offers(&decision(kind, issue, DecisionStatus::Pending), preview)
    }

    #[test]
    fn each_kind_offers_its_slack_buttons_and_a_text_answer_where_a_reply_reaches() {
        use Response::{Answer, Approve, Cancel, Hold, Preview, Resolved};
        let cases: [(DecisionKind, Option<&str>, bool, Vec<Response>); 12] = [
            (
                DecisionKind::Spec,
                Some("GH-1"),
                false,
                vec![Cancel, Answer],
            ),
            (DecisionKind::Spec, None, false, vec![Answer]),
            (
                DecisionKind::Merge,
                Some("GH-1"),
                false,
                vec![Approve, Hold],
            ),
            (
                DecisionKind::Merge,
                Some("GH-1"),
                true,
                vec![Approve, Hold, Preview],
            ),
            (
                DecisionKind::Design,
                Some("GH-1"),
                true,
                vec![Approve, Answer],
            ),
            (
                DecisionKind::Prd,
                Some("GH-1"),
                false,
                vec![Approve, Answer],
            ),
            (
                DecisionKind::Prototype,
                Some("GH-1"),
                false,
                vec![Approve, Answer],
            ),
            (DecisionKind::Sprint, None, true, vec![Approve, Answer]),
            (DecisionKind::Review, None, false, vec![Approve, Answer]),
            (
                DecisionKind::Recovery,
                Some("GH-1"),
                false,
                vec![Approve, Resolved, Cancel, Answer],
            ),
            (
                DecisionKind::Recovery,
                None,
                false,
                vec![Approve, Resolved, Answer],
            ),
            (
                DecisionKind::Stopped,
                Some("GH-1"),
                false,
                vec![Resolved, Cancel, Answer],
            ),
        ];
        for (kind, issue, preview, expected) in cases {
            assert_eq!(
                offered(kind, issue, preview),
                expected,
                "{kind:?} about {issue:?}, preview {preview}"
            );
        }
    }

    #[test]
    fn a_settled_decision_offers_nothing_and_an_unsent_one_offers_as_a_pending_one() {
        for status in [DecisionStatus::Answered, DecisionStatus::Superseded] {
            let d = decision(DecisionKind::Design, Some("GH-1"), status);
            assert_eq!(offers(&d, true), [] as [Response; 0], "{status:?}");
        }
        assert_eq!(
            offers(
                &decision(DecisionKind::Design, Some("GH-1"), DecisionStatus::Unsent),
                true
            ),
            vec![Response::Approve, Response::Answer]
        );
    }

    #[test]
    fn the_status_line_counts_the_waits_and_is_blank_without_any() {
        assert_eq!(status_line(0), None);
        assert_eq!(
            status_line(1).as_deref(),
            Some("Oven Spring: 1 request waits for you")
        );
        assert_eq!(
            status_line(3).as_deref(),
            Some("Oven Spring: 3 requests wait for you")
        );
    }

    fn applying_agreements(merge_by: &str, need_approval: bool) -> Vec<SessionWait> {
        applying_agreements_opened(merge_by, need_approval, true)
    }

    fn applying_agreements_opened(
        merge_by: &str,
        need_approval: bool,
        opened: bool,
    ) -> Vec<SessionWait> {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(temp.path().join("state")).unwrap();
        store
            .write_record(
                records::SPRINT,
                &ovenspring_core::sprint::SprintState {
                    id: "s1".into(),
                    stage: ovenspring_core::sprint::SprintStage::ApplyingAgreements,
                    plan: None,
                    review: None,
                    agreements_pr: opened.then_some(9),
                    agreements_url: opened.then(|| "https://github.com/acme/app/pull/9".into()),
                    agreements_need_approval: need_approval,
                    agreements_pushed_at: None,
                    started_at: None,
                    ended_at: None,
                    failed: None,
                    failure: None,
                    resume: None,
                },
            )
            .unwrap();
        let text = format!(
            "[roles.lead]\ncli = \"codex\"\n[roles.executor]\ncli = \"codex\"\n\
             [roles.reviewer]\ncli = \"codex\"\n[roles.analyzer]\ncli = \"codex\"\n\
             [tracker]\nkind = \"github\"\n[owner]\nways = [\"session\"]\n\
             [merge]\nby = \"{merge_by}\"\n"
        );
        let config = Config::parse(&text, "config.toml").unwrap();
        requests(&store, &config).unwrap()
    }

    #[test]
    fn the_agreements_pull_request_waiting_on_the_owner_is_listed_with_what_it_waits_for() {
        let cases = [
            (
                "owner",
                false,
                Ask::MergeOnGithub,
                "Merge the working agreements and knowledge on GitHub. The next sprint is proposed once they are merged.",
            ),
            (
                "factory",
                true,
                Ask::ApproveOnGithub,
                "Approve the working agreements and knowledge on GitHub. The factory then merges them and proposes the next sprint.",
            ),
        ];
        for (merge_by, need_approval, ask, text) in cases {
            let listed = applying_agreements(merge_by, need_approval);
            assert_eq!(
                listed,
                [SessionWait {
                    id: None,
                    issue: None,
                    ask,
                    title: "Working agreements and knowledge".into(),
                    delivered: true,
                    link: Some("https://github.com/acme/app/pull/9".into()),
                    responses: Vec::new(),
                    text: Some(text.into()),
                }],
                "merge.by = {merge_by}"
            );
        }
    }

    #[test]
    fn the_agreements_pull_request_the_factory_merges_unreviewed_waits_on_nobody() {
        assert_eq!(applying_agreements("factory", false), []);
    }

    #[test]
    fn agreements_whose_pull_request_the_factory_has_not_opened_yet_wait_on_nobody() {
        assert_eq!(applying_agreements_opened("owner", false, false), []);
        assert_eq!(applying_agreements_opened("factory", true, false), []);
    }

    #[test]
    fn a_result_is_returned_once_and_removed() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(temp.path().join("state")).unwrap();
        assert_eq!(take_result(&store, "1-2").unwrap(), None);
        let written = SessionResult {
            settled: true,
            text: "Approved.".into(),
        };
        store
            .write_isolated(&format!("{RESULTS}/1-2.json"), &written)
            .unwrap();
        assert_eq!(take_result(&store, "1-2").unwrap(), Some(written));
        assert_eq!(take_result(&store, "1-2").unwrap(), None);
    }
}
