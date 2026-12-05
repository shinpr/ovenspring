//! The one owner of "an error": an operation whose failures repeat on their own until it
//! answers again. Its first failure is a start line in `events.jsonl`, each later one a repeat
//! line, and its next success a cleared line; each start and clear is told once in Slack. The
//! errors going on and the notices still to post are derived from those lines alone, so one
//! appended line is the one commit of each transition.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use ovenspring_core::config::{Cli, TrackerKind};
use ovenspring_integrations::channel::{MessageRef, Notice, NoticeKind, Place};
use ovenspring_integrations::http::{HttpError, Unanswered};
use ovenspring_store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::records::{self, Failing, Service};
use crate::{Daemon, DaemonError};

const EVENTS: &str = "events.jsonl";

/// The message that told each error's start, by `<key>@<since>`, for its clear's thread and ✅.
/// It lives in the isolated directory, which no agent can reach, so the clear replies to and
/// reacts on only a message the daemon posted itself.
const ERROR_STARTS: &str = "error-starts.json";

type ErrorStarts = BTreeMap<String, MessageRef>;

/// An occurrence's key in `ERROR_STARTS`.
fn start_id(key: ErrorKey, since: &str) -> String {
    format!("{key}@{since}")
}

/// The names of the errors going on, which the daemon writes each pass for the owner's session
/// to read without replaying `events.jsonl`.
pub const ERRORS_NOW: &str = "errors-now.json";

/// What an earlier version kept of the services failing to answer, imported once at start.
const UNANSWERED: &str = "services-unanswered.json";

/// The longest text of a failure written to a line, in bytes.
const TEXT_MAX: usize = 300;

/// An error, as its lines name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKey {
    GithubUnreachable,
    TrackerUnreachable,
    TrackerRefused,
    CliClaude,
    CliCodex,
    CliOpencode,
    CliAgy,
    Filter,
}

impl ErrorKey {
    /// The error of an agent CLI's runs.
    pub fn of_cli(cli: Cli) -> ErrorKey {
        match cli {
            Cli::Claude => ErrorKey::CliClaude,
            Cli::Codex => ErrorKey::CliCodex,
            Cli::Opencode => ErrorKey::CliOpencode,
            Cli::Agy => ErrorKey::CliAgy,
        }
    }

    /// The agent CLI whose runs fail, for a CLI's error.
    pub fn cli(self) -> Option<Cli> {
        match self {
            ErrorKey::CliClaude => Some(Cli::Claude),
            ErrorKey::CliCodex => Some(Cli::Codex),
            ErrorKey::CliOpencode => Some(Cli::Opencode),
            ErrorKey::CliAgy => Some(Cli::Agy),
            ErrorKey::GithubUnreachable
            | ErrorKey::TrackerUnreachable
            | ErrorKey::TrackerRefused
            | ErrorKey::Filter => None,
        }
    }

    /// The owner-facing name of the error, as the Slack start notice and the session show it;
    /// `tracker` names the issue tracker the error concerns.
    pub fn name(self, tracker: &str) -> String {
        let stops = |cli: Cli| format!("{} stops with an error", cli.name());
        match self {
            ErrorKey::GithubUnreachable => "can't reach GitHub".to_owned(),
            ErrorKey::TrackerUnreachable => format!("can't reach {tracker}"),
            ErrorKey::TrackerRefused => format!("{tracker} refuses the connection"),
            ErrorKey::Filter => "the issue filter fails".to_owned(),
            ErrorKey::CliClaude => stops(Cli::Claude),
            ErrorKey::CliCodex => stops(Cli::Codex),
            ErrorKey::CliOpencode => stops(Cli::Opencode),
            ErrorKey::CliAgy => stops(Cli::Agy),
        }
    }
}

// The serialized name is the one name a key has, in lines, notice names and the API alike.
impl fmt::Display for ErrorKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match serde_json::to_value(self) {
            Ok(Value::String(name)) => f.write_str(&name),
            _ => Err(fmt::Error),
        }
    }
}

impl FromStr for ErrorKey {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ErrorKey::deserialize(Value::String(s.to_owned()))
            .map_err(|_| format!("no error is named {s}"))
    }
}

/// A way to GitHub that failed; each must answer again before GitHub's error clears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    /// Its API.
    Api,
    /// git, to the repository's `origin`.
    Git,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    Started,
    Cleared,
}

/// The shared identity and record type of an error line. Each reader keeps its own transition and
/// presentation state after these boundary fields are decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ErrorLine<'a> {
    pub key: ErrorKey,
    pub since: &'a str,
    pub kind: ErrorLineKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorLineKind {
    Failure { start: bool },
    Cleared,
    Notice { phase: Option<Phase> },
}

/// Reads the occurrence identity and row type shared by error restoration and the Events page.
pub(crate) fn error_line(line: &Value) -> Option<ErrorLine<'_>> {
    let failure = line.get("failure")?;
    let key = failure.get("key")?.as_str()?.parse().ok()?;
    let since = failure.get("since")?.as_str()?;
    let kind = match line.get("event").and_then(Value::as_str) {
        Some("error-notice") => ErrorLineKind::Notice {
            phase: line
                .get("phase")
                .and_then(|value| Phase::deserialize(value).ok()),
        },
        Some("error-cleared") => ErrorLineKind::Cleared,
        _ => ErrorLineKind::Failure {
            start: failure.get("start").and_then(Value::as_bool) == Some(true),
        },
    };
    Some(ErrorLine { key, since, kind })
}

/// An error going on: from its start line to its cleared line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    /// The start line's time: the occurrence's identity with its key.
    pub since: String,
    /// Its failures so far, the first included.
    pub count: u32,
    /// The latest failure's time.
    pub last: String,
    /// The issue the first failure concerned.
    pub first_issue: Option<String>,
    /// What the latest failure said of itself.
    pub cause: String,
    /// The filter command the latest failure ran, as recorded.
    pub command: Option<String>,
    /// The tracker the first failure concerned.
    pub tracker: Option<TrackerKind>,
    /// Why the latest failure of a service out of reach did not answer.
    pub why: Option<Unanswered>,
    /// The ways to GitHub recorded failing.
    pub via: BTreeSet<Via>,
}

/// A notice that waits to be posted, with the line that tells what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    pub key: ErrorKey,
    pub since: String,
    pub phase: Phase,
    pub line: Value,
}

impl Waiting {
    /// Whether it is the M-08 of a pause an agent CLI's error caused, which the owner hears of
    /// whether error notices are on or off.
    pub fn pauses(&self) -> bool {
        self.phase == Phase::Started && self.key.cli().is_some()
    }
}

/// The errors going on and the notices waiting, as the lines of `events.jsonl` leave them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Errors {
    open: BTreeMap<ErrorKey, Occurrence>,
    waiting: Vec<Waiting>,
    /// The pause reasons of agent CLI errors whose start has no `paused` line after it.
    unpaused: Vec<String>,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

impl Errors {
    pub fn from_lines(lines: &[Value]) -> Errors {
        let mut errors = Errors::default();
        for line in lines {
            errors.apply(line);
        }
        errors
    }

    /// The errors as `events.jsonl` records them now.
    pub fn read(store: &Store) -> Result<Errors, DaemonError> {
        Ok(Errors::from_lines(&records::lines(store, EVENTS)?))
    }

    /// Advances the state by one line of `events.jsonl`; a line that is not an error's is ignored.
    pub fn apply(&mut self, line: &Value) {
        if text(line, "event").as_deref() == Some("paused") {
            let reason = text(line, "reason");
            if let Some(at) = self
                .unpaused
                .iter()
                .position(|r| Some(r) == reason.as_ref())
            {
                self.unpaused.remove(at);
            }
            return;
        }
        let Some(parsed) = error_line(line) else {
            return;
        };
        let key = parsed.key;
        let since = parsed.since.to_owned();
        let Some(failure) = line.get("failure") else {
            return;
        };
        // The transition the line records, which waits for its notice when the line says so.
        let transition = match parsed.kind {
            ErrorLineKind::Notice { phase } => {
                self.waiting
                    .retain(|w| !(w.key == key && w.since == since && Some(w.phase) == phase));
                None
            }
            ErrorLineKind::Cleared => {
                if self.open.get(&key).is_some_and(|o| o.since == since) {
                    self.open.remove(&key);
                }
                Some(Phase::Cleared)
            }
            ErrorLineKind::Failure { start: true } => {
                // The start commits its pause, whatever later clears the occurrence.
                if key.cli().is_some()
                    && let Some(reason) = text(failure, "reason")
                {
                    self.unpaused.push(reason);
                }
                self.open.insert(
                    key,
                    Occurrence {
                        since: since.clone(),
                        count: 1,
                        last: text(line, "at").unwrap_or_else(|| since.clone()),
                        first_issue: text(line, "issue"),
                        cause: text(failure, "cause").unwrap_or_default(),
                        command: text(line, "command"),
                        tracker: line
                            .get("tracker")
                            .and_then(|t| TrackerKind::deserialize(t).ok()),
                        why: why_of(line),
                        via: via_of(failure),
                    },
                );
                Some(Phase::Started)
            }
            ErrorLineKind::Failure { start: false } => {
                // A repeat whose start was never appended is not this occurrence's.
                if let Some(o) = self.open.get_mut(&key).filter(|o| o.since == since) {
                    o.count += 1;
                    if let Some(at) = text(line, "at") {
                        o.last = at;
                    }
                    if let Some(cause) = text(failure, "cause") {
                        o.cause = cause;
                    }
                    o.command = text(line, "command").or(o.command.take());
                    o.why = why_of(line).or(o.why);
                    o.via.extend(via_of(failure));
                }
                None
            }
        };
        if let Some(phase) = transition
            && matches!(
                text(failure, "notice").as_deref(),
                Some("waiting" | "pause")
            )
        {
            self.waiting.push(Waiting {
                key,
                since,
                phase,
                line: line.clone(),
            });
        }
    }

    /// The latest failure of `key`'s error going on, as `(since, count)`: what a later failure
    /// or a clear changes.
    pub(crate) fn latest_failure(&self, key: ErrorKey) -> Option<(String, u32)> {
        self.open.get(&key).map(|o| (o.since.clone(), o.count))
    }

    pub fn open(&self) -> &BTreeMap<ErrorKey, Occurrence> {
        &self.open
    }

    /// The notices still to post, in the order their lines were appended.
    pub fn waiting(&self) -> &[Waiting] {
        &self.waiting
    }

    /// The pauses agent CLI errors committed and no `paused` line records yet.
    pub fn unpaused(&self) -> &[String] {
        &self.unpaused
    }

    /// The services out of reach, since their first failure and why the latest failed: what Now
    /// shows, from the same record as Events.
    pub fn unreachable(&self) -> BTreeMap<Service, Failing> {
        self.open
            .iter()
            .filter_map(|(key, o)| {
                let service = match key {
                    ErrorKey::GithubUnreachable => Service::Github,
                    ErrorKey::TrackerUnreachable => Service::Tracker,
                    ErrorKey::TrackerRefused
                    | ErrorKey::CliClaude
                    | ErrorKey::CliCodex
                    | ErrorKey::CliOpencode
                    | ErrorKey::CliAgy
                    | ErrorKey::Filter => return None,
                };
                Some((
                    service,
                    Failing {
                        since: o.since.clone(),
                        why: o.why?,
                    },
                ))
            })
            .collect()
    }
}

fn why_of(line: &Value) -> Option<Unanswered> {
    line.get("why")
        .and_then(|w| Unanswered::deserialize(w).ok())
}

fn via_of(failure: &Value) -> BTreeSet<Via> {
    failure
        .get("via")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| Via::deserialize(v).ok())
        .collect()
}

/// What a failure to answer says of itself: the answer's status when there was one.
pub(crate) fn unanswered_cause(why: Unanswered, status: Option<u16>) -> String {
    match (status, why) {
        (Some(status), _) => format!("HTTP {status}"),
        (None, Unanswered::RateLimited) => "rate limited".into(),
        (None, Unanswered::NoConnection | Unanswered::ServerError) => "no answer".into(),
    }
}

/// Why a request out of reach failed, and its cause, when the error is one.
pub(crate) fn out_of_reach(e: &HttpError) -> Option<(Unanswered, String)> {
    match e {
        HttpError::Transient { why, status, .. } => Some((*why, unanswered_cause(*why, *status))),
        HttpError::Status { .. } | HttpError::Decode(_) => None,
    }
}

/// The cause of a refusal: the status it answered with, else what it said.
pub(crate) fn refused_cause(e: &HttpError) -> String {
    match e {
        HttpError::Status { status, .. } => format!("HTTP {status}"),
        HttpError::Transient { .. } | HttpError::Decode(_) => e.to_string(),
    }
}

/// `text` cut to at most `TEXT_MAX` bytes, at a character boundary.
pub(crate) fn cut(text: &str) -> String {
    let mut end = text.len().min(TEXT_MAX);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default().to_owned()
}

/// `value` with every string masked with `secrets`, and each text a failure records (`bound`)
/// cut to its limit after masking, so a cut never leaves part of a credential.
fn bounded(value: Value, secrets: &[&str], bound: bool) -> Value {
    match value {
        Value::String(s) => {
            let masked = crate::download::mask(&s, secrets);
            Value::String(if bound { cut(&masked) } else { masked })
        }
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|i| bounded(i, secrets, false))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| {
                    let bound = matches!(k.as_str(), "cause" | "error" | "command" | "output");
                    (k, bounded(v, secrets, bound))
                })
                .collect(),
        ),
        plain @ (Value::Null | Value::Bool(_) | Value::Number(_)) => plain,
    }
}

/// What the daemon keeps of errors while it runs.
#[derive(Debug, Default)]
pub(crate) struct Live {
    /// The errors going on and the notices waiting, as `events.jsonl` records them.
    pub state: Errors,
    /// Every way to GitHub that failed answered this pass, and nothing has failed as out of
    /// reach since; GitHub's error clears at the pass's end while it holds.
    pub github_clear: bool,
}

/// One failure of an error: the event that records it, and what tells its repeats apart.
pub(crate) struct Failure {
    /// The failure's own event, `event` included.
    pub event: Value,
    pub cause: String,
    pub via: Option<Via>,
    /// The pause an agent CLI's error causes, for its start.
    pub reason: Option<String>,
}

impl Daemon {
    /// Records a failure of `key`: a start when it is not going on, else a repeat. The state
    /// advances only once the line is appended, so a failed append leaves the next failure to
    /// start it.
    pub(crate) fn failed(&mut self, key: ErrorKey, failure: Failure) -> Result<(), DaemonError> {
        if key == ErrorKey::GithubUnreachable {
            self.errors.github_clear = false;
        }
        let mut note = Map::from_iter([("key".to_owned(), json!(key.to_string()))]);
        if let Some(o) = self.errors.state.open.get(&key) {
            note.insert("since".into(), json!(o.since));
        } else {
            note.insert("since".into(), json!(jiff::Timestamp::now().to_string()));
            note.insert("start".into(), json!(true));
            note.insert(
                "notice".into(),
                json!(self.notice_state(key.cli().is_some())),
            );
            if let Some(reason) = failure.reason {
                note.insert("reason".into(), json!(reason));
            }
        }
        note.insert("cause".into(), json!(failure.cause));
        if let Some(via) = failure.via {
            note.insert("via".into(), json!([via]));
        }
        let mut line = failure.event;
        if let Some(obj) = line.as_object_mut() {
            obj.insert("failure".into(), Value::Object(note));
        }
        self.record_error_line(&line)
    }

    /// Records that `key` answered again: its error, when one goes on, clears with `clear`'s
    /// fields on the line.
    pub(crate) fn succeeded(&mut self, key: ErrorKey, clear: &Value) -> Result<(), DaemonError> {
        let Some(o) = self.errors.state.open.get(&key) else {
            return Ok(());
        };
        let mut line = json!({
            "event": "error-cleared",
            "failure": {"key": key.to_string(), "since": o.since, "notice": self.notice_state(false)},
            "count": o.count,
        });
        if let (Some(obj), Some(fields)) = (line.as_object_mut(), clear.as_object()) {
            obj.extend(fields.clone());
        }
        self.record_error_line(&line)
    }

    /// Whether a transition recorded now waits for its notice; `pauses` when the transition
    /// pauses the factory. Without Slack no notice is due, whatever the other rules say. An agent
    /// CLI's error pauses the factory, and the owner hears of a pause even with notices off.
    fn notice_state(&self, pauses: bool) -> &'static str {
        if self.services.channel.is_none() {
            "not-due"
        } else if pauses {
            "pause"
        } else if self.config.notices.errors {
            "waiting"
        } else {
            "off"
        }
    }

    /// Appends an error's line, masked and cut, and only then advances the state.
    fn record_error_line(&mut self, line: &Value) -> Result<(), DaemonError> {
        let line = self.bounded(line.clone());
        let appended = records::append_event(&self.store, &line)?;
        self.errors.state.apply(&appended);
        // The pause this start commits is told by the start's own notice, not announced again.
        if appended.pointer("/failure/notice") == Some(&json!("pause")) {
            self.pause_announced = true;
        }
        Ok(())
    }

    /// Pauses the factory for each agent CLI error whose start is recorded and whose pause is
    /// not: one interrupted, or whose halt file or `paused` line could not be written. Runs before
    /// anything launches in a pass, so nothing launches under a committed pause.
    pub(crate) fn pause_for_cli_errors(&mut self) -> Result<(), DaemonError> {
        for reason in self.errors.state.unpaused.clone() {
            self.pause(&reason, None)?;
            self.pause_announced = true;
        }
        Ok(())
    }

    fn bounded(&self, value: Value) -> Value {
        let secrets: Vec<&str> = self.services.secrets.iter().map(String::as_str).collect();
        bounded(value, &secrets, false)
    }

    /// Ends GitHub's error when this pass's probes all answered and nothing failed as out of
    /// reach after them; the last part of a pass.
    pub(crate) fn clear_github(&mut self) -> Result<(), DaemonError> {
        if std::mem::take(&mut self.errors.github_clear) {
            self.succeeded(ErrorKey::GithubUnreachable, &json!({}))?;
        }
        Ok(())
    }

    /// Records the names of the errors going on, in `ErrorKey` order, for the session's status
    /// line; the last part of a pass, so the record holds every start and clear the pass made.
    pub(crate) fn write_errors_now(&self) -> Result<(), DaemonError> {
        let names: Vec<String> = self
            .errors
            .state
            .open
            .iter()
            .map(|(key, o)| key.name(o.tracker.unwrap_or(self.config.tracker.kind).name()))
            .collect();
        self.store.write_record(ERRORS_NOW, &names)?;
        Ok(())
    }

    /// Builds the state from `events.jsonl`, then takes in what an earlier version recorded of
    /// the services failing to answer.
    pub(crate) fn recover_errors(&mut self) -> Result<(), DaemonError> {
        self.errors.state = Errors::read(&self.store)?;
        self.import_unanswered()
    }

    /// Turns each service in `services-unanswered.json` into the start of its error, with the
    /// same first-failure time and reason, then deletes the file. A service already going on is
    /// skipped, so an import interrupted before the delete writes no second start.
    pub(crate) fn import_unanswered(&mut self) -> Result<(), DaemonError> {
        let Some(failing) = self
            .store
            .read_record::<BTreeMap<Service, Failing>>(UNANSWERED)?
        else {
            return Ok(());
        };
        for (service, f) in failing {
            let (key, via) = match service {
                // The old record did not say which way failed, so both must answer again.
                Service::Github => (ErrorKey::GithubUnreachable, json!([Via::Api, Via::Git])),
                Service::Tracker => (ErrorKey::TrackerUnreachable, json!([])),
            };
            if self.errors.state.open.contains_key(&key) {
                continue;
            }
            let line = json!({
                "event": "service-unreachable",
                "why": f.why,
                "failure": {
                    "key": key.to_string(), "since": f.since,
                    "cause": unanswered_cause(f.why, None), "via": via,
                    "start": true, "notice": self.notice_state(false), "imported": true,
                },
            });
            self.record_error_line(&line)?;
        }
        let path = self.store.root().join(UNANSWERED);
        std::fs::remove_file(&path).map_err(StoreError::io(&path))?;
        Ok(())
    }

    /// Attempts each waiting notice once, in the order it was recorded, or drops it while notices
    /// are off, or settles it unattempted as not due while Slack is not chosen. A notice Slack did not confirm is recorded `failed` and not posted again; the
    /// notices after it are still attempted. A clear goes in the thread of its start's message, as
    /// `ERROR_STARTS` keeps it, and that message then shows the error ended.
    pub(crate) fn deliver_error_notices(&mut self) -> Result<(), DaemonError> {
        // While Slack is chosen and no place is in force (the configuration names a place the
        // services were not built for), the notices wait, unattempted, for its services. While
        // Slack is not chosen, the loop below settles them.
        let in_force = self.place_in_force().cloned();
        if self.services.channel.is_some() && in_force.is_none() {
            return Ok(());
        }
        let mut starts: ErrorStarts = self.store.read_isolated(ERROR_STARTS)?.unwrap_or_default();
        let mut on_disk = starts.clone();
        for waiting in self.errors.state.waiting.clone() {
            let id = start_id(waiting.key, &waiting.since);
            let failure = json!({"key": waiting.key.to_string(), "since": waiting.since});
            let (Some(channel), Some(place)) = (self.services.channel.clone(), in_force.as_ref())
            else {
                self.record_notice(&json!({
                    "event": "error-notice", "failure": failure,
                    "phase": waiting.phase, "outcome": "not-due",
                    "at": jiff::Timestamp::now().to_string(),
                }))?;
                continue;
            };
            if !self.config.notices.errors && !waiting.pauses() {
                self.record_notice(&json!({
                    "event": "error-notice", "failure": failure,
                    "phase": waiting.phase, "outcome": "dropped",
                    "at": jiff::Timestamp::now().to_string(),
                }))?;
                continue;
            }
            // A start in a former place is left as it is: its clear goes at the top level of the
            // place in force.
            let thread = match waiting.phase {
                Phase::Started => None,
                Phase::Cleared => starts.get(&id).filter(|s| s.place == *place).cloned(),
            };
            let posted = channel.post_notice(&self.notice_of(&waiting, thread.clone(), place));
            // The start shows its error ended once its clear was attempted, told or not.
            let ended = thread.as_ref().map(|start| channel.mark_ended(start));
            // Kept before the outcome line, whose append may fail; its own failure is reported
            // after that line, so the notice is not attempted again.
            let mut keeping = Ok(());
            match &posted {
                Ok(message) => {
                    if waiting.phase == Phase::Started {
                        starts.insert(id.clone(), message.clone());
                        keeping = self.store.write_isolated(ERROR_STARTS, &starts).map(drop);
                        on_disk = starts.clone();
                    }
                    self.record_notice(&json!({
                        "event": "error-notice", "failure": failure,
                        "phase": waiting.phase, "outcome": "told",
                        "at": crate::owner::delivered_at(&message.ts)
                            .unwrap_or_else(jiff::Timestamp::now)
                            .to_string(),
                    }))?;
                }
                Err(_) => self.record_notice(&json!({
                    "event": "error-notice", "failure": failure,
                    "phase": waiting.phase, "outcome": "failed",
                    "at": jiff::Timestamp::now().to_string(),
                }))?,
            }
            keeping?;
            let notice = |phase: &str| format!("{id}/{phase}");
            if let Err(e) = posted {
                let phase = match waiting.phase {
                    Phase::Started => "started",
                    Phase::Cleared => "cleared",
                };
                self.channel_error(&notice(phase), &e.0)?;
            }
            if let Some(Err(e)) = ended {
                self.channel_error(&notice("cleared"), &e.0)?;
            }
        }
        // A start's message is kept only while its error goes on or its clear waits.
        let state = &self.errors.state;
        starts.retain(|id, _| {
            state
                .open
                .iter()
                .any(|(key, o)| *id == start_id(*key, &o.since))
                || state
                    .waiting
                    .iter()
                    .any(|w| w.phase == Phase::Cleared && *id == start_id(w.key, &w.since))
        });
        if starts != on_disk {
            self.store.write_isolated(ERROR_STARTS, &starts)?;
        }
        Ok(())
    }

    /// Logs that Slack did not take what was sent for `notice`, its text masked and cut.
    fn channel_error(&self, notice: &str, error: &str) -> Result<(), DaemonError> {
        self.event(&json!({
            "event": "channel-error", "notice": notice, "error": self.masked_cut(error),
        }))
    }

    /// `text` masked, then cut to the length a failure's text is kept at, so a cut never leaves
    /// part of a credential and a notice built from it stays one message.
    fn masked_cut(&self, text: &str) -> String {
        let secrets: Vec<&str> = self.services.secrets.iter().map(String::as_str).collect();
        cut(&crate::download::mask(text, &secrets))
    }

    /// Applies a notice's outcome, then appends it with its own `at`. The attempt has already
    /// happened, so the notice stops waiting in this run even when the append fails.
    fn record_notice(&mut self, line: &Value) -> Result<(), DaemonError> {
        self.errors.state.apply(line);
        self.store.append_event(line)?;
        Ok(())
    }

    /// The message a waiting notice posts, built from its line and masked.
    fn notice_of(&self, waiting: &Waiting, thread: Option<MessageRef>, place: &Place) -> Notice {
        let line = &waiting.line;
        let tracker = line
            .get("tracker")
            .and_then(|t| TrackerKind::deserialize(t).ok())
            .unwrap_or(self.config.tracker.kind)
            .name();
        let (kind, text) = match waiting.phase {
            Phase::Started => self.started_text(waiting, tracker, place),
            Phase::Cleared => {
                let cleared = match waiting.key {
                    ErrorKey::GithubUnreachable => "GitHub answers again".to_owned(),
                    ErrorKey::TrackerUnreachable => format!("{tracker} answers again"),
                    ErrorKey::TrackerRefused => format!("{tracker} accepts the connection again"),
                    ErrorKey::CliClaude
                    | ErrorKey::CliCodex
                    | ErrorKey::CliOpencode
                    | ErrorKey::CliAgy => format!(
                        "{} starts again",
                        waiting.key.cli().map(Cli::name).unwrap_or_default()
                    ),
                    ErrorKey::Filter if line.get("removed") == Some(&json!(true)) => {
                        "the issue filter was removed".to_owned()
                    }
                    ErrorKey::Filter => "the issue filter works again".to_owned(),
                };
                let times = match line.get("count").and_then(Value::as_u64).unwrap_or(1) {
                    1 => "once".to_owned(),
                    n => format!("{n} times"),
                };
                (
                    NoticeKind::ErrorCleared,
                    format!(
                        "**Cleared: {cleared}.** It failed {times} from {}.",
                        local_time(&waiting.since)
                    ),
                )
            }
        };
        let secrets: Vec<&str> = self.services.secrets.iter().map(String::as_str).collect();
        Notice {
            kind,
            issue: None,
            text: crate::download::mask(&text, &secrets),
            preview: false,
            marker: None,
            thread,
            origin: None,
        }
    }

    /// An error's start notice: M-13, or for an agent CLI the M-08 of the pause it caused.
    fn started_text(
        &self,
        waiting: &Waiting,
        tracker: &str,
        place: &Place,
    ) -> (NoticeKind, String) {
        let line = &waiting.line;
        let cause = line
            .pointer("/failure/cause")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let unreachable = |interval: &str| {
            let what = match text(line, "operation") {
                Some(operation) => {
                    let operation = match text(line, "issue") {
                        Some(key) => operation.replacen("its ", &format!("{key}'s "), 1),
                        None => operation,
                    };
                    format!("It failed while {operation}: {cause}.")
                }
                None => format!(
                    "It has not answered since {}: {cause}.",
                    local_time(&waiting.since)
                ),
            };
            (what, format!("The factory tries again{interval}."))
        };
        let (what, meanwhile) = match waiting.key {
            ErrorKey::GithubUnreachable => unreachable(""),
            ErrorKey::TrackerUnreachable => unreachable(" every minute"),
            ErrorKey::TrackerRefused => (
                format!("{tracker} refused the connection ({cause})."),
                "No new issue or change is read from it until it is fixed.".to_owned(),
            ),
            ErrorKey::Filter => {
                let command = text(line, "command").unwrap_or_default();
                let error = text(line, "error").unwrap_or_default();
                let issue = text(line, "issue").unwrap_or_default();
                let output = text(line, "output")
                    .filter(|o| !o.is_empty())
                    .map(|o| format!(" (`{o}`)"))
                    .unwrap_or_default();
                (
                    format!("`{command}` {error} on {issue}{output}."),
                    "Issues go on as without a filter until it works.".to_owned(),
                )
            }
            ErrorKey::CliClaude | ErrorKey::CliCodex | ErrorKey::CliOpencode | ErrorKey::CliAgy => {
                let reason = line
                    .pointer("/failure/reason")
                    .and_then(Value::as_str)
                    .unwrap_or(cause);
                // Cut where the M-08 is built, so a reason recorded by any version posts as one
                // message.
                return (
                    NoticeKind::Paused,
                    crate::owner::pause_text(&self.masked_cut(reason), place),
                );
            }
        };
        let name = waiting.key.name(tracker);
        let events_link = self
            .paths
            .dashboard
            .as_ref()
            .map(|dashboard| format!("\n[See it on Events]({dashboard}/events)"))
            .unwrap_or_default();
        (
            NoticeKind::ErrorStarted,
            format!(
                "**Error: {name}.** {what}\n{meanwhile} You will hear once more when it clears.{events_link}"
            ),
        )
    }
}

/// An RFC 3339 time on this computer's clock: "13:41" today, else "Nov 26, 13:41".
fn local_time(time: &str) -> String {
    let Ok(at) = time.parse::<jiff::Timestamp>() else {
        return time.to_owned();
    };
    let zone = jiff::tz::TimeZone::system();
    let at = at.to_zoned_datetime(zone.clone());
    if at.date() == jiff::Timestamp::now().to_zoned_datetime(zone).date() {
        at.strftime("%H:%M").to_string()
    } else {
        at.strftime("%b %-d, %H:%M").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Arc;

    use ovenspring_integrations::channel::{Channel, Unconnected};

    /// A daemon on a fresh state directory, with `ways` chosen, Error notices `notices`, and
    /// `channel` as the services' channel (none exactly when Slack is not chosen).
    fn daemon(notices: bool, channel: Option<Arc<dyn Channel>>) -> (tempfile::TempDir, Daemon) {
        let temp = tempfile::tempdir().unwrap();
        let owner = match channel {
            Some(_) => {
                "[owner]\nways = [\"slack\"]\n[slack]\nchannel = \"C0123456789\"\nowners = [\"U0123456789\"]\n"
            }
            None => "[owner]\nways = [\"session\"]\n",
        };
        let text = format!(
            "[roles.lead]\ncli = \"codex\"\n[roles.executor]\ncli = \"codex\"\n\
             [roles.reviewer]\ncli = \"codex\"\n[roles.analyzer]\ncli = \"codex\"\n\
             [tracker]\nkind = \"github\"\n[notices]\nerrors = {notices}\n{owner}"
        );
        let daemon = Daemon::new(crate::Parts {
            paths: crate::Paths {
                repo: temp.path().join("repo"),
                ovenspring: "ovenspring".into(),
                agent_path: Vec::new(),
                home: temp.path().join("home"),
                codex_home: temp.path().join("codex"),
                dashboard: None,
            },
            factory: None,
            config: ovenspring_core::config::Config::parse(&text, "config.toml").unwrap(),
            store: Store::open(temp.path().join("state")).unwrap(),
            codex_user: ovenspring_agents::backend::CodexUserConfig::default(),
            services: crate::Services {
                github: None,
                channel,
                tracker: None,
                secrets: Vec::new(),
            },
            timing: crate::Timing::default(),
            delete_folder: Arc::new(|_: &std::path::Path| Ok(())),
        });
        (temp, daemon)
    }

    #[test]
    fn without_slack_no_notice_is_due_before_the_pause_and_notices_rules() {
        let unconnected = || Some(Arc::new(Unconnected) as Arc<dyn Channel>);
        let cases = [
            (None, true, true, "not-due"),
            (None, true, false, "not-due"),
            (None, false, true, "not-due"),
            (None, false, false, "not-due"),
            (unconnected(), true, true, "pause"),
            (unconnected(), false, true, "pause"),
            (unconnected(), true, false, "waiting"),
            (unconnected(), false, false, "off"),
        ];
        for (channel, notices, pauses, expected) in cases {
            let slack = channel.is_some();
            let (_temp, daemon) = daemon(notices, channel);
            assert_eq!(
                daemon.notice_state(pauses),
                expected,
                "slack {slack}, notices {notices}, pauses {pauses}"
            );
        }
    }

    #[test]
    fn without_slack_a_waiting_notice_is_settled_not_due_unattempted_whatever_notices_say() {
        for notices in [true, false] {
            let (_temp, mut daemon) = daemon(notices, None);
            daemon.errors.state.apply(&json!({
                "event": "service-unreachable",
                "failure": {"key": "github-unreachable", "since": "2026-12-04T03:00:00Z",
                            "start": true, "notice": "waiting", "cause": "no answer"},
            }));
            assert_eq!(daemon.errors.state.waiting.len(), 1);

            daemon.deliver_error_notices().unwrap();

            assert!(daemon.errors.state.waiting.is_empty(), "notices {notices}");
            let events = std::fs::read_to_string(daemon.store.root().join("events.jsonl")).unwrap();
            let lines: Vec<Value> = events
                .lines()
                .map(|l| serde_json::from_str(l).unwrap())
                .collect();
            assert_eq!(lines.len(), 1, "notices {notices}: {events}");
            assert_eq!(lines[0]["event"], "error-notice");
            assert_eq!(lines[0]["phase"], "started");
            assert_eq!(lines[0]["outcome"], "not-due");
            assert_eq!(
                lines[0]["failure"],
                json!({"key": "github-unreachable", "since": "2026-12-04T03:00:00Z"})
            );
        }
    }

    #[test]
    fn every_key_reads_back_from_its_name() {
        let names = [
            (ErrorKey::GithubUnreachable, "github-unreachable"),
            (ErrorKey::TrackerUnreachable, "tracker-unreachable"),
            (ErrorKey::TrackerRefused, "tracker-refused"),
            (ErrorKey::CliClaude, "cli-claude"),
            (ErrorKey::CliCodex, "cli-codex"),
            (ErrorKey::CliOpencode, "cli-opencode"),
            (ErrorKey::CliAgy, "cli-agy"),
            (ErrorKey::Filter, "filter"),
        ];
        for (key, name) in names {
            assert_eq!(key.to_string(), name);
            assert_eq!(name.parse::<ErrorKey>(), Ok(key));
        }
        assert!("cli-claude-x".parse::<ErrorKey>().is_err());
    }

    #[test]
    fn every_key_has_its_owner_facing_name() {
        let names = [
            (ErrorKey::GithubUnreachable, "can't reach GitHub"),
            (ErrorKey::TrackerUnreachable, "can't reach Linear"),
            (ErrorKey::TrackerRefused, "Linear refuses the connection"),
            (ErrorKey::CliClaude, "Claude Code stops with an error"),
            (ErrorKey::CliCodex, "Codex stops with an error"),
            (ErrorKey::CliOpencode, "OpenCode stops with an error"),
            (ErrorKey::CliAgy, "Antigravity stops with an error"),
            (ErrorKey::Filter, "the issue filter fails"),
        ];
        for (key, name) in names {
            assert_eq!(key.name("Linear"), name);
        }
    }

    fn errors_now(daemon: &Daemon) -> Value {
        serde_json::from_str(
            &std::fs::read_to_string(daemon.store.root().join(ERRORS_NOW)).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn the_errors_going_on_are_recorded_by_name_in_key_order_and_as_none_once_they_clear() {
        let (_temp, mut daemon) = daemon(true, None);
        daemon.write_errors_now().unwrap();
        assert_eq!(errors_now(&daemon), json!([]));

        // Started in the reverse of their key order; the tracker's from its line, else the
        // configured one (GitHub Issues).
        let starts = [
            json!({"failure": {"key": "filter", "since": "2026-12-04T03:00:00Z", "start": true}}),
            json!({"failure": {"key": "cli-codex", "since": "2026-12-04T03:01:00Z", "start": true}}),
            json!({"failure": {"key": "tracker-refused", "since": "2026-12-04T03:02:00Z",
                               "start": true}}),
            json!({"tracker": "linear",
                   "failure": {"key": "tracker-unreachable", "since": "2026-12-04T03:03:00Z",
                               "start": true}}),
        ];
        for line in &starts {
            daemon.errors.state.apply(line);
        }
        daemon.write_errors_now().unwrap();
        assert_eq!(
            errors_now(&daemon),
            json!([
                "can't reach Linear",
                "GitHub Issues refuses the connection",
                "Codex stops with an error",
                "the issue filter fails",
            ])
        );

        for (key, since) in [
            ("filter", "2026-12-04T03:00:00Z"),
            ("cli-codex", "2026-12-04T03:01:00Z"),
            ("tracker-refused", "2026-12-04T03:02:00Z"),
            ("tracker-unreachable", "2026-12-04T03:03:00Z"),
        ] {
            daemon
                .errors
                .state
                .apply(&json!({"event": "error-cleared", "failure": {"key": key, "since": since}}));
        }
        daemon.write_errors_now().unwrap();
        assert_eq!(errors_now(&daemon), json!([]));
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        let text = format!("{}é", "a".repeat(TEXT_MAX - 1));
        assert_eq!(cut(&text), "a".repeat(TEXT_MAX - 1));
    }

    #[test]
    fn an_answer_with_an_error_status_is_its_cause() {
        assert_eq!(
            unanswered_cause(Unanswered::ServerError, Some(502)),
            "HTTP 502"
        );
        assert_eq!(
            unanswered_cause(Unanswered::RateLimited, None),
            "rate limited"
        );
        assert_eq!(
            unanswered_cause(Unanswered::NoConnection, None),
            "no answer"
        );
    }
}
