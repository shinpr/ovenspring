//! The owner's own coding agent session: what it reads of the waits on the owner, and the files
//! through which its responses reach the daemon and their results come back. The session's
//! process (`ovenspring mcp`) only reads records and writes requests; the daemon applies them.

use ovenspring_core::config::{Config, MergeBy, Way};
use ovenspring_integrations::channel::{Button, DecisionKind};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::errors::ERRORS_NOW;
use crate::overview::Ask;
use crate::owner::{By, DecisionRecord, DecisionStatus, OWNER_PAUSE, PreviewTo, TextAnswer};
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
/// What a pause from the session says once the daemon has applied it.
const PAUSED: &str =
    "Paused. Agents already at work finish their step; nothing new starts until you resume.";
/// What a resume from the session says once the daemon has applied it.
const RESUMED: &str = "Resumed.";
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
        crate::overview::merge_agreements(store, sprint.as_ref(), Some(config))?.map(|w| {
            SessionWait {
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
            }
        });
    let waits = crate::overview::waits(
        &open,
        &issues,
        &ready,
        crate::overview::ShownAs {
            purpose,
            saved: crate::slack_place(config).as_ref(),
        },
    )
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

/// What the owner's status line shows, each part read on its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusParts {
    /// The pause's reason while the factory is paused.
    pub paused: Option<String>,
    /// The names of the errors going on.
    pub errors: Vec<String>,
    /// How many requests wait on the owner.
    pub waits: usize,
}

/// The characters of a row both CLIs show: Claude Code shows 96 columns of a 100-column
/// terminal, and Codex as much before it clips.
const ROW_CHARS: usize = 96;

/// The status line for `parts`: at most two rows joined by "\n", none when there is nothing to
/// show. Row 1 holds each part's fixed words before any free text, so a cut loses only the end of
/// the error names; row 2 holds the pause's reason, unless the owner paused without one.
pub fn status_line(parts: &StatusParts) -> Option<String> {
    let mut shown = Vec::new();
    if parts.paused.is_some() {
        shown.push("paused (resume it here)".to_owned());
    }
    match parts.waits {
        0 => {}
        1 => shown.push("1 request waits for you".to_owned()),
        n => shown.push(format!("{n} requests wait for you")),
    }
    match parts.errors.as_slice() {
        [] => {}
        [name] => shown.push(format!("1 error going on: {name}")),
        names => shown.push(format!(
            "{} errors going on: {}",
            names.len(),
            names.join(", ")
        )),
    }
    if shown.is_empty() {
        return None;
    }
    let mut rows = vec![row(&format!("Oven Spring: {}", shown.join(" · ")))];
    if let Some(reason) = parts
        .paused
        .as_deref()
        .filter(|r| !r.trim().is_empty() && r.trim() != OWNER_PAUSE)
    {
        rows.push(row(&format!("Paused because {reason}")));
    }
    Some(rows.join("\n"))
}

/// `text` as one row: every control character, line breaks included, a space, each run of
/// whitespace one space, and past [`ROW_CHARS`] its first characters ending in "…".
fn row(text: &str) -> String {
    let line = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if line.chars().count() <= ROW_CHARS {
        return line;
    }
    line.chars()
        .take(ROW_CHARS - 1)
        .chain(std::iter::once('…'))
        .collect()
}

/// The owner's status line in this repository, read only once the session may show it. A source
/// that cannot be read leaves out only its own part. The errors come from the record the daemon
/// writes each pass, never from `events.jsonl`, so a read takes as long however long the factory
/// has run, and show only while error notices are on.
pub fn status(store: &Store, config: &Config) -> Option<String> {
    status_line(&StatusParts {
        paused: records::pause_reason(store).ok().flatten(),
        errors: if config.notices.errors {
            store
                .read_record::<Vec<String>>(ERRORS_NOW)
                .ok()
                .flatten()
                .unwrap_or_default()
        } else {
            Vec::new()
        },
        waits: requests(store, config).map_or(0, |waits| waits.len()),
    })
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

/// A request from the session, for the daemon to apply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SessionRequest {
    /// A response to an open decision.
    Respond {
        decision: String,
        response: Response,
        /// The answer's text, for `answer` only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// Pause the factory, as `!pause` does.
    Pause {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Resume the factory, as `!resume` does.
    Resume,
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

/// A result that took effect.
fn settled(text: impl Into<String>) -> SessionResult {
    SessionResult {
        settled: true,
        text: text.into(),
    }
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
    /// so a request of any kind that reaches the daemon after the owner stopped choosing the
    /// session changes nothing.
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
        let (decision, response, text) = match request {
            SessionRequest::Respond {
                decision,
                response,
                text,
            } => (decision, *response, text.as_deref()),
            SessionRequest::Pause { reason } => {
                self.pause_for_owner(reason.as_deref(), &By::Mcp)?;
                return Ok(Some(settled(PAUSED)));
            }
            SessionRequest::Resume => {
                self.resume_for_owner(Some(&By::Mcp))?;
                return Ok(Some(settled(RESUMED)));
            }
        };
        let Some(d) = open_decision(&self.store, decision)? else {
            let text = match records::decisions(&self.store)?
                .into_iter()
                .find(|d| d.id == *decision)
            {
                Some(d) => format!("“{}” was already settled; nothing changed.", d.title),
                None => not_open(decision),
            };
            return Ok(Some(refused(text)));
        };
        if !offers(&d, config.app.start.is_some()).contains(&response) {
            return Ok(Some(refused(not_offered(&d, response))));
        }
        let button = match response {
            Response::Approve => Button::Approve,
            Response::Hold => Button::Hold,
            Response::Resolved => Button::Resolved,
            Response::Cancel => Button::Cancel,
            Response::Answer => return self.answer_from_session(d, text),
            Response::Preview => {
                let Some(key) = d.issue.clone() else {
                    return Ok(Some(refused(not_offered(&d, response))));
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
            Some(done) => settled(format!("{done}.")),
            None => refused(not_offered(&d, response)),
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
        Ok(Some(settled("Answered.")))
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
            review: None,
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

    fn line(paused: Option<&str>, errors: &[&str], waits: usize) -> Option<String> {
        status_line(&StatusParts {
            paused: paused.map(str::to_owned),
            errors: errors.iter().map(|e| (*e).to_owned()).collect(),
            waits,
        })
    }

    #[test]
    fn the_status_line_counts_the_waits_and_is_blank_without_any() {
        assert_eq!(line(None, &[], 0), None);
        assert_eq!(
            line(None, &[], 1).as_deref(),
            Some("Oven Spring: 1 request waits for you")
        );
        assert_eq!(
            line(None, &[], 3).as_deref(),
            Some("Oven Spring: 3 requests wait for you")
        );
    }

    #[test]
    fn a_pause_comes_first_with_its_reason_on_a_row_of_its_own_unless_the_owner_gave_none() {
        let cases = [
            (
                line(Some("paused by the owner"), &[], 0),
                "Oven Spring: paused (resume it here)",
            ),
            (
                line(Some("lunch"), &[], 0),
                "Oven Spring: paused (resume it here)\nPaused because lunch",
            ),
            (
                line(Some("lunch"), &[], 2),
                "Oven Spring: paused (resume it here) · 2 requests wait for you\nPaused because lunch",
            ),
            (
                line(None, &["can't reach GitHub"], 0),
                "Oven Spring: 1 error going on: can't reach GitHub",
            ),
            (
                line(
                    None,
                    &["can't reach GitHub", "Codex stops with an error"],
                    0,
                ),
                "Oven Spring: 2 errors going on: can't reach GitHub, Codex stops with an error",
            ),
            (
                line(Some("lunch"), &["can't reach GitHub"], 1),
                "Oven Spring: paused (resume it here) · 1 request waits for you · 1 error going on: can't reach …\nPaused because lunch",
            ),
        ];
        for (shown, expected) in cases {
            assert_eq!(shown.as_deref(), Some(expected));
        }
    }

    #[test]
    fn a_reason_becomes_one_row_and_each_row_is_cut_at_96_characters() {
        assert_eq!(
            line(
                Some("the agent\r\nstopped:\t\u{1b}[31m  usage  limit"),
                &[],
                0
            )
            .as_deref(),
            Some(
                "Oven Spring: paused (resume it here)\nPaused because the agent stopped: [31m usage limit"
            )
        );
        // "Paused because " is 15 characters.
        let fits = "x".repeat(81);
        assert_eq!(
            line(Some(&fits), &[], 0).as_deref(),
            Some(format!("Oven Spring: paused (resume it here)\nPaused because {fits}").as_str())
        );
        let over = "x".repeat(82);
        assert_eq!(
            line(Some(&over), &[], 0).as_deref(),
            Some(
                format!(
                    "Oven Spring: paused (resume it here)\nPaused because {}…",
                    "x".repeat(80)
                )
                .as_str()
            )
        );
        let multibyte = format!("{}é日本", "x".repeat(79));
        assert_eq!(
            line(Some(&multibyte), &[], 0).as_deref(),
            Some(
                format!(
                    "Oven Spring: paused (resume it here)\nPaused because {}é…",
                    "x".repeat(79)
                )
                .as_str()
            )
        );
        // "Oven Spring: 1 error going on: " is 31 characters.
        let name = "n".repeat(70);
        assert_eq!(
            line(None, &[&name], 0).as_deref(),
            Some(format!("Oven Spring: 1 error going on: {}…", "n".repeat(64)).as_str())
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
        applying_agreements_kept(merge_by, need_approval, opened, true)
    }

    /// The owner's requests while the sprint applies a review prepared in the repository, with
    /// the files now kept there or not.
    fn applying_agreements_kept(
        merge_by: &str,
        need_approval: bool,
        opened: bool,
        in_repository: bool,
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
                    proposed_toward: None,
                },
            )
            .unwrap();
        let text = format!(
            "[roles.lead]\ncli = \"codex\"\n[roles.executor]\ncli = \"codex\"\n\
             [roles.reviewer]\ncli = \"codex\"\n[roles.analyzer]\ncli = \"codex\"\n\
             [tracker]\nkind = \"github\"\n[owner]\nways = [\"session\"]\n\
             [merge]\nby = \"{merge_by}\"\n[agreements]\nin_repository = {in_repository}\n"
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
    fn the_agreements_pull_request_waits_on_nobody_once_the_files_are_kept_only_on_this_machine() {
        assert_eq!(applying_agreements_kept("owner", false, true, false), []);
        assert_eq!(applying_agreements_kept("factory", true, true, false), []);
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
