//! The factory's records as the daemon and the dashboard server both read them: the goal, the
//! sprint, the issues and the decisions, over the state directory.

use std::collections::BTreeMap;
use std::fs;

use ovenspring_core::config::{Cli, Permissions, Role};
use ovenspring_core::flow::Stage;
use ovenspring_core::phase::Phase;
use ovenspring_core::sprint::{ReviewRecord, SprintStage, SprintState};
use ovenspring_core::step::Step;
use ovenspring_store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::json;
use ts_rs::TS;

use crate::DaemonError;
use crate::issues::IssueRecord;
use crate::owner::{DecisionRecord, READY_NOTICES, ReadyNotices};
use ovenspring_integrations::http::Unanswered;

pub(crate) const SPRINT: &str = "sprint.json";

/// The current sprint's `ReviewRecord`, in the isolated directory.
const SPRINT_REVIEW: &str = "sprint-review.json";

pub(crate) const LAUNCHES: &str = "launches.jsonl";

/// A service the factory calls that can fail to answer for a while.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Service {
    Github,
    Tracker,
}

const TOLD_WAITING: &str = "told-waiting.json";

/// Where and when the lead told the owner that no open issue serves the goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Told {
    pub at: String,
    /// The Slack message, when Slack gave its address.
    pub link: Option<String>,
}

pub fn told_waiting(store: &Store) -> Result<Option<Told>, DaemonError> {
    Ok(store.read_record::<Option<Told>>(TOLD_WAITING)?.flatten())
}

/// Keeps where the owner was told, or forgets it when the message could not be sent, so an
/// earlier message is never offered for a later wait.
pub(crate) fn set_told_waiting(store: &Store, told: Option<&Told>) -> Result<(), DaemonError> {
    store.write_record(TOLD_WAITING, &told)?;
    Ok(())
}

/// A service failing to answer: since its first failure (RFC 3339), and why the latest failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failing {
    pub since: String,
    pub why: Unanswered,
}

/// A launch's start, its first line in `launches.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaunchStart {
    pub at: String,
    pub role: Role,
    pub item: String,
    pub step: Step,
    /// The issue's phase when the launch started; a correction's phase is known only then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
    pub issue: Option<String>,
    /// The sprint of a sprint item, or of the run of the issue an issue item works on.
    pub sprint: Option<String>,
    pub cli: Cli,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permissions: Permissions,
    pub attempt: u32,
    pub pid: u32,
    pub log: String,
    /// The launch is a design-phase step's preparation turn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prepare: bool,
}

/// A launch's end, its second line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaunchEnd {
    pub at: String,
    pub item: String,
    /// Always true: what tells an end from a start.
    pub ended: bool,
    pub code: Option<i32>,
    pub attempt: u32,
    /// How it failed (`transient: ...`, `fatal: ...`), when it did.
    pub failure: Option<String>,
    pub error_kind: Option<String>,
    pub session: Option<String>,
    pub usage: Usage,
    /// The model that ran, as the CLI or its session record names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LaunchLine {
    End(LaunchEnd),
    Start(LaunchStart),
}

/// A change of an issue's state, as `events.jsonl` keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename = "fact")]
pub struct FactEvent {
    pub issue: String,
    pub fact: String,
    pub from: Stage,
    pub to: Stage,
    /// The sprint of the run it changed; `event` stamps it from the working record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprint: Option<String>,
    /// When it happened; `event` stamps it as it is written.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub at: String,
}

/// Every issue state change in `events.jsonl`, oldest first.
pub(crate) fn fact_events(store: &Store) -> Result<Vec<FactEvent>, DaemonError> {
    Ok(lines(store, "events.jsonl")?
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect())
}

/// Appends a launch's start or end to `launches.jsonl`.
pub(crate) fn append_launch(store: &Store, line: &LaunchLine) -> Result<(), DaemonError> {
    Ok(store.append_launch(&json!(line))?)
}

/// Every line of `launches.jsonl`, oldest first.
pub(crate) fn launch_lines(store: &Store) -> Result<Vec<LaunchLine>, DaemonError> {
    Ok(lines(store, LAUNCHES)?
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect())
}

/// When the factory last recorded something, in Unix microseconds: where reading what the owner
/// sent while it was not running starts.
pub fn last_activity(store: &Store) -> Option<i64> {
    lines(store, "events.jsonl")
        .ok()?
        .last()
        .and_then(|e| e.get("at")?.as_str()?.parse::<jiff::Timestamp>().ok())
        .map(jiff::Timestamp::as_microsecond)
}

/// Appends `value` to `events.jsonl` with the time it happened.
pub fn event(store: &Store, value: &serde_json::Value) -> Result<(), DaemonError> {
    append_event(store, value).map(drop)
}

/// As [`event`], returning the line as appended, its time included. A line that names an issue
/// and no sprint is stamped with the sprint of the issue's working record, so it belongs to that
/// run of the key.
pub(crate) fn append_event(
    store: &Store,
    value: &serde_json::Value,
) -> Result<serde_json::Value, DaemonError> {
    let mut v = value.clone();
    if let Some(obj) = v.as_object_mut() {
        stamp_run(store, obj);
        obj.insert("at".into(), json!(jiff::Timestamp::now().to_string()));
    }
    store.append_event(&v)?;
    Ok(v)
}

/// Adds to event fields that name an issue and no sprint the sprint of the issue's working record.
/// A record that cannot be read leaves them unstamped rather than unwritten: the line may be the
/// one that reports that failure.
pub(crate) fn stamp_run(store: &Store, fields: &mut serde_json::Map<String, serde_json::Value>) {
    if fields.contains_key("sprint") {
        return;
    }
    let sprint = fields
        .get("issue")
        .and_then(serde_json::Value::as_str)
        .and_then(|key| issue(store, key).ok().flatten())
        .and_then(|r| r.sprint);
    if let Some(sprint) = sprint {
        fields.insert("sprint".into(), json!(sprint));
    }
}

/// The lines of a JSON Lines file under the state directory; none before its first line. A line
/// cut short by a crash mid-write is the only one that does not parse; it is skipped. Each line is
/// decoded on its own, so a cut inside a multibyte character loses only that line.
pub(crate) fn lines(store: &Store, file: &str) -> Result<Vec<serde_json::Value>, DaemonError> {
    let path = store.root().join(file);
    match fs::read(&path) {
        Ok(bytes) => Ok(bytes
            .split(|b| *b == b'\n')
            .filter_map(|l| serde_json::from_slice(l).ok())
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(StoreError::io(&path)(e).into()),
    }
}

/// The product goal, trimmed; empty until the owner sets one.
pub fn goal(store: &Store) -> Result<String, DaemonError> {
    let path = store.root().join("goal.md");
    match fs::read_to_string(&path) {
        Ok(text) => Ok(text.trim().to_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(StoreError::io(&path)(e).into()),
    }
}

/// Sets the product goal; the change is logged with the old and the new text. The text
/// is trimmed and must not be empty. A sprint waiting for an issue that does not know the goal it
/// was proposed toward (saved by a release that did not record it) is given the old goal first,
/// so the rewrite is seen as one however late the daemon's next pass comes.
pub fn set_goal(store: &Store, text: &str) -> Result<(), DaemonError> {
    let new = text.trim();
    if new.is_empty() {
        return Err(DaemonError::Invalid("a goal cannot be empty".into()));
    }
    let old = goal(store)?;
    if let Some(mut waiting) = sprint(store)?
        && waiting.stage == SprintStage::WaitingForIssues
        && waiting.proposed_toward.is_none()
    {
        waiting.proposed_toward = Some(old.clone());
        store.write_record(SPRINT, &waiting)?;
    }
    store.write_text("goal.md", &format!("{new}\n"))?;
    event(store, &json!({"event": "goal-set", "old": old, "new": new}))
}

/// The owner's request, from the dashboard, to cancel an issue; the daemon takes it in on its next
/// pass. It lives in the isolated directory, which no agent can reach, so only the owner cancels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelRequest {
    pub words: String,
    pub at: String,
    /// The `begun_at` of the run the owner's page showed: the request reaches only that run.
    pub begun_at: String,
}

const CANCELS: &str = "cancels";

/// Asks the daemon to cancel the run of `key` that began at `begun_at`, which must be the working
/// record and must not have ended. A page can outlive its run, so a cancel for a run that ended or
/// that another run of the key replaced is refused as ended.
pub fn request_cancel(
    store: &Store,
    key: &str,
    words: &str,
    begun_at: &str,
) -> Result<(), DaemonError> {
    let live = match issue(store, key)? {
        Some(record) => record.begun_at == begun_at && !record.flow.stage.has_ended(),
        None if run(store, key, None)?.is_some() => false,
        None => {
            return Err(DaemonError::Invalid(format!(
                "{key} is not an issue of this factory"
            )));
        }
    };
    if !live {
        return Err(DaemonError::Invalid(format!("{key} has already ended")));
    }
    store.write_isolated(
        &format!("{CANCELS}/{key}.json"),
        &CancelRequest {
            words: words.trim().to_owned(),
            at: jiff::Timestamp::now().to_string(),
            begun_at: begun_at.to_owned(),
        },
    )?;
    Ok(())
}

/// The cancel requests waiting for the daemon, each removed as it is returned.
pub(crate) fn take_cancel_requests(
    store: &Store,
) -> Result<Vec<(String, CancelRequest)>, DaemonError> {
    let mut out = Vec::new();
    for key in store.isolated_names(CANCELS)? {
        let rel = format!("{CANCELS}/{key}.json");
        if let Some(request) = store.read_isolated::<CancelRequest>(&rel)? {
            out.push((key, request));
        }
        let path = store.isolated().join(&rel);
        fs::remove_file(&path).map_err(StoreError::io(&path))?;
    }
    Ok(out)
}

/// The current sprint, with its review as the daemon validated it. `sprint.json` is open to
/// launches, so its copy of the review is only what they read; a sprint reviewed before the daemon
/// kept the review keeps the copy it has. Its id names the sprint's files and folders, so a record
/// whose id is not one plain name is corrupt: acting on it would reach other files.
pub fn sprint(store: &Store) -> Result<Option<SprintState>, DaemonError> {
    let Some(mut s) = store.read_record::<SprintState>(SPRINT)? else {
        return Ok(None);
    };
    let mut parts = std::path::Path::new(&s.id).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    ) {
        return Err(StoreError::Corrupt {
            path: store.root().join(SPRINT).display().to_string(),
            message: format!("its id {:?} is not a plain name", s.id),
        }
        .into());
    }
    if let Some(review) = review_record(store, &s.id)?.review {
        s.review = Some(review);
    }
    Ok(Some(s))
}

/// What the daemon fixed about sprint `id`'s review.
pub(crate) fn review_record(store: &Store, id: &str) -> Result<ReviewRecord, DaemonError> {
    Ok(ReviewRecord::of(id, store.read_isolated(SPRINT_REVIEW)?))
}

pub(crate) fn save_review_record(store: &Store, record: &ReviewRecord) -> Result<(), DaemonError> {
    store.write_isolated(SPRINT_REVIEW, record)?;
    Ok(())
}

/// The issue's working record: one the factory works on or holds. It is saved under its own key,
/// and callers act on a record by its key, so a record whose key is not its file name is corrupt:
/// acting on it would reach another file.
pub fn issue(store: &Store, key: &str) -> Result<Option<IssueRecord>, DaemonError> {
    read_issue(store, &crate::issues::record_path(key), key)
}

/// The working record of `key` while its run goes on. A run that has ended is no longer worked
/// on, though its record stays the working record until its release finishes.
pub fn live_issue(store: &Store, key: &str) -> Result<Option<IssueRecord>, DaemonError> {
    Ok(issue(store, key)?.filter(|r| !r.flow.stage.has_ended()))
}

/// The record of `key` at `path`, refused as corrupt when its key is not `key`.
fn read_issue(store: &Store, path: &str, key: &str) -> Result<Option<IssueRecord>, DaemonError> {
    let record: Option<IssueRecord> = store.read_record(path)?;
    if let Some(r) = &record
        && r.key() != key
    {
        return Err(StoreError::Corrupt {
            path: store.root().join(path).display().to_string(),
            message: format!("its key {:?} is not its file name", r.key()),
        }
        .into());
    }
    Ok(record)
}

pub fn issues(store: &Store) -> Result<Vec<IssueRecord>, DaemonError> {
    let mut out = Vec::new();
    for key in store.record_names("issues")? {
        if let Some(r) = issue(store, &key)? {
            out.push(r);
        }
    }
    Ok(out)
}

/// `history/<sprint>/<key>.json`: the issue's record as it stood when its work ended in `sprint`.
pub(crate) fn history_path(sprint: &str, key: &str) -> String {
    format!("history/{sprint}/{key}.json")
}

/// `history/<sprint>/<key>.html`: the issue's committed prototype as it stood when its work ended
/// in `sprint`, read once its checkout is gone.
pub(crate) fn history_prototype(sprint: &str, key: &str) -> String {
    format!("history/{sprint}/{key}.html")
}

/// Keeps `record` in the history of its sprint. Every issue on the board has its sprint, so a
/// record without one is corrupt.
pub(crate) fn keep_in_history(store: &Store, record: &IssueRecord) -> Result<(), DaemonError> {
    let Some(sprint) = record.sprint.as_deref() else {
        return Err(StoreError::Corrupt {
            path: store
                .root()
                .join(crate::issues::record_path(record.key()))
                .display()
                .to_string(),
            message: "it names no sprint to keep it in".into(),
        }
        .into());
    };
    store.write_record(&history_path(sprint, record.key()), record)?;
    Ok(())
}

/// The ids of the sprints that started an issue's run: the ended ones and the current one,
/// oldest first. Ids sort in time order.
pub(crate) fn sprint_ids(store: &Store) -> Result<Vec<String>, DaemonError> {
    let mut ids = store.record_names("sprints")?;
    if let Some(current) = sprint(store)?
        && !ids.contains(&current.id)
    {
        ids.push(current.id);
    }
    ids.sort();
    Ok(ids)
}

/// The issues of `sprint`: its working records, and the history entries of the issues whose work
/// ended in it or that were carried out of it.
pub fn sprint_issues(store: &Store, sprint: &str) -> Result<Vec<IssueRecord>, DaemonError> {
    let mut out: Vec<IssueRecord> = issues(store)?
        .into_iter()
        .filter(|r| r.sprint.as_deref() == Some(sprint))
        .collect();
    for key in store.record_names(&format!("history/{sprint}"))? {
        if out.iter().any(|r| r.key() == key) {
            continue;
        }
        if let Some(r) = read_issue(store, &history_path(sprint, &key), &key)? {
            out.push(r);
        }
    }
    out.sort_by(|a, b| a.key().cmp(b.key()));
    Ok(out)
}

/// One run of `key`: with a sprint, that sprint's record of it, the working record first; without
/// one, the working record, else the entry of the latest sprint holding one. A sprint that is not
/// a known sprint id holds none, so the value never names a path of its own.
pub fn run(
    store: &Store,
    key: &str,
    sprint: Option<&str>,
) -> Result<Option<IssueRecord>, DaemonError> {
    let working = issue(store, key)?;
    let ids = sprint_ids(store)?;
    let Some(id) = sprint else {
        if working.is_some() {
            return Ok(working);
        }
        for id in ids.iter().rev() {
            if let Some(r) = read_issue(store, &history_path(id, key), key)? {
                return Ok(Some(r));
            }
        }
        return Ok(None);
    };
    if !ids.iter().any(|known| known == id) {
        return Ok(None);
    }
    if let Some(r) = working.filter(|r| r.sprint.as_deref() == Some(id)) {
        return Ok(Some(r));
    }
    read_issue(store, &history_path(id, key), key)
}

/// The run of `key` a message posted at `posted` was about, with the file it is read from: the
/// working record when it began no later than that, else the latest history entry that did. A
/// message posted before the working record began belongs to an earlier run, which has ended.
/// Without a time, the latest run.
pub(crate) fn run_at(
    store: &Store,
    key: &str,
    posted: Option<jiff::Timestamp>,
) -> Result<Option<(String, IssueRecord)>, DaemonError> {
    let working_path = crate::issues::record_path(key);
    let working = issue(store, key)?;
    let begun_by = |r: &IssueRecord| -> Result<bool, DaemonError> {
        let Some(posted) = posted else {
            return Ok(true);
        };
        Ok(r.began()?.is_none_or(|b| b <= posted))
    };
    if let Some(r) = working
        && begun_by(&r)?
    {
        return Ok(Some((working_path, r)));
    }
    for id in sprint_ids(store)?.iter().rev() {
        let path = history_path(id, key);
        if let Some(r) = read_issue(store, &path, key)?
            && begun_by(&r)?
        {
            return Ok(Some((path, r)));
        }
    }
    Ok(None)
}

/// Whether `key` is in the current sprint's plan and has no record of the current sprint, working
/// or in its history: proposed, and not yet begun in this sprint. A member whose work ended in this
/// sprint is no longer proposed, so the tracker decides again whether it is a candidate.
pub(crate) fn proposed_unbegun(store: &Store, key: &str) -> Result<bool, DaemonError> {
    let Some(current) = sprint(store)? else {
        return Ok(false);
    };
    let planned = current
        .plan
        .as_ref()
        .is_some_and(|plan| plan.issues.iter().any(|issue| issue.key == key));
    Ok(planned && run(store, key, Some(&current.id))?.is_none())
}

/// The latest run of every issue the factory has a record of, working or in history.
pub(crate) fn latest_runs(store: &Store) -> Result<BTreeMap<String, IssueRecord>, DaemonError> {
    let mut out = BTreeMap::new();
    for id in sprint_ids(store)? {
        for key in store.record_names(&format!("history/{id}"))? {
            if let Some(r) = read_issue(store, &history_path(&id, &key), &key)? {
                out.insert(key, r);
            }
        }
    }
    for r in issues(store)? {
        out.insert(r.key().to_owned(), r);
    }
    Ok(out)
}

/// The title of every issue the factory has a record of, working or in history, the latest run's
/// title winning.
pub(crate) fn known_issues(store: &Store) -> Result<BTreeMap<String, String>, DaemonError> {
    Ok(latest_runs(store)?
        .into_iter()
        .map(|(key, r)| (key, r.title))
        .collect())
}

pub fn decisions(store: &Store) -> Result<Vec<DecisionRecord>, DaemonError> {
    let mut out = Vec::new();
    for id in store.isolated_names("decisions")? {
        if let Some(d) = store.read_isolated(&crate::owner::decision_path(&id))? {
            out.push(d);
        }
    }
    Ok(out)
}

/// The ready-to-merge message posted for each issue's latest wait; none before the first.
pub(crate) fn ready_notices(store: &Store) -> Result<ReadyNotices, DaemonError> {
    Ok(store.read_isolated(READY_NOTICES)?.unwrap_or_default())
}

/// The reason the factory is paused, when it is.
pub fn pause_reason(store: &Store) -> Result<Option<String>, DaemonError> {
    let path = store.halt_file();
    match fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text.trim().to_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(StoreError::io(&path)(e).into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_torn_inside_a_multibyte_character_is_the_only_line_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("state")).unwrap();
        let torn = &"{\"event\":\"note\",\"text\":\"caf\u{e9}\"}".as_bytes()[..28];
        assert!(std::str::from_utf8(torn).is_err());
        let mut file = b"{\"event\":\"first\"}\n".to_vec();
        file.extend_from_slice(torn);
        fs::write(store.root().join("events.jsonl"), file).unwrap();

        store
            .append_line("events.jsonl", &json!({"event": "after"}))
            .unwrap();

        assert_eq!(
            lines(&store, "events.jsonl").unwrap(),
            [json!({"event": "first"}), json!({"event": "after"})]
        );
    }

    #[test]
    fn an_issue_record_whose_key_is_not_its_file_name_is_corrupt() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("state")).unwrap();
        let record = IssueRecord::new("../../isolated/ready", "Escape", vec![], "20261121-090500");
        store.write_record("issues/ACME-1.json", &record).unwrap();

        let by_key = issue(&store, "ACME-1").unwrap_err();
        let listed = issues(&store).unwrap_err();

        for err in [by_key, listed] {
            assert!(
                matches!(&err, DaemonError::Store(StoreError::Corrupt { path, .. }) if path.ends_with("ACME-1.json")),
                "{err:?}"
            );
        }
    }
}
