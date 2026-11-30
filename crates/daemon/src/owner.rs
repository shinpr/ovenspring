//! What the factory asks the owner and what the owner answers. A decision is recorded before it is
//! sent and resolved once, by id.

use std::collections::{BTreeMap, BTreeSet};

use ovenspring_core::flow::{Approve, Fact, Stage};
use ovenspring_core::output::{Approval, ReferenceStrength, StepOutput};
use ovenspring_core::sprint::SprintFact;
use ovenspring_core::step::Step;
use ovenspring_integrations::channel::{
    Button, ChannelEvent, DecisionKind, DecisionRequest, MessageRef, Notice, NoticeKind,
    NoticeMarker, Origin, Subject,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::File;
use std::sync::{Arc, PoisonError};

use crate::app::{App, READY_WAIT};
use crate::conversation::Said;
use crate::issues::IssueRecord;
use crate::{Daemon, DaemonError};
use ovenspring_store::{Store, StoreError};

/// What a preview of an ended issue answers after the issue's key.
const NOTHING_TO_PREVIEW: &str = "has ended, so there is nothing to preview";

/// Whether an issue has no work left to preview: its record is gone or its stage ended.
fn ended(record: Option<&IssueRecord>) -> bool {
    record.is_none_or(|r| r.flow.stage.has_ended())
}

/// Whether the issue whose button the message `pressed` holds has no work left to preview: the
/// run the button was posted for has ended, also when a later run of the key works now.
fn pressed_run_ended(store: &Store, key: &str, pressed: &MessageRef) -> Result<bool, DaemonError> {
    Ok(ended(
        crate::records::run_at(store, key, delivered_at(&pressed.ts))?
            .as_ref()
            .map(|(_, r)| r),
    ))
}

/// Who a text answer to a decision reaches.
pub(crate) enum ReplyTo {
    /// The sprint's flow, for a decision about no issue.
    Sprint,
    /// The issue's flow, with the fact the answer makes.
    Issue { key: String, fact: Fact },
}

/// Who a text answer to decision `d` reaches; none when it is no longer open or takes only its
/// buttons.
pub(crate) fn reply_reaches(d: &DecisionRecord) -> Option<ReplyTo> {
    if !d.status.is_answerable() {
        return None;
    }
    let Some(key) = d.issue.clone() else {
        return Some(ReplyTo::Sprint);
    };
    let fact = match d.kind {
        // A reply to a recovery request or a stop goes to the lead with the reply.
        DecisionKind::Spec | DecisionKind::Recovery | DecisionKind::Stopped => Fact::OwnerAnswered,
        DecisionKind::Design | DecisionKind::Prototype | DecisionKind::Prd => Fact::OwnerReplied,
        // A merge request is decided with its buttons; the sprint's decisions are about no issue.
        DecisionKind::Merge | DecisionKind::Sprint | DecisionKind::Review => return None,
    };
    Some(ReplyTo::Issue { key, fact })
}

/// An owner's text answer to a decision: the Slack message it came from, when it came from one.
pub(crate) struct TextAnswer<'a> {
    pub text: &'a str,
    pub user: &'a str,
    pub message: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DecisionStatus {
    Unsent,
    /// A PRD approval whose post has been attempted and whose files are not yet all shared, or
    /// whose buttons are not yet shown: open, but never answered, since its message may not show
    /// every document.
    Attaching,
    Pending,
    Answered,
    Superseded,
}

impl DecisionStatus {
    /// Whether the decision is still outstanding: not answered and not superseded.
    pub fn is_open(self) -> bool {
        match self {
            DecisionStatus::Unsent | DecisionStatus::Attaching | DecisionStatus::Pending => true,
            DecisionStatus::Answered | DecisionStatus::Superseded => false,
        }
    }

    /// Whether a press or a reply may answer the decision.
    pub fn is_answerable(self) -> bool {
        match self {
            DecisionStatus::Unsent | DecisionStatus::Pending => true,
            DecisionStatus::Attaching | DecisionStatus::Answered | DecisionStatus::Superseded => {
                false
            }
        }
    }
}

/// What a decision superseded because its subject was settled another way says on its message.
pub(crate) const SETTLED_ANOTHER_WAY: &str = "Settled another way; nothing is needed here.";

/// What a PRD approval whose documents were not all shared says on its message, once it is sent
/// again under a new ID.
const SENT_AGAIN: &str = "The documents could not all be attached; this request is sent again.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnswerKind {
    Approve,
    Hold,
    Reply,
    Resolved,
    /// The owner ended the issue the decision is about.
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub kind: AnswerKind,
    pub text: Option<String>,
    pub user: String,
    pub at: String,
    /// The owner's Slack message a text answer came from: what tells that message's effect
    /// applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub id: String,
    pub kind: DecisionKind,
    pub issue: Option<String>,
    /// The sprint a decision belongs to: the current sprint for a decision about no issue, the
    /// sprint of the issue's run for an issue decision. A decision about the sprint is one with no
    /// issue.
    #[serde(default)]
    pub sprint: Option<String>,
    pub sha: Option<String>,
    pub categories: Vec<Approval>,
    pub title: String,
    pub text: String,
    pub status: DecisionStatus,
    pub message: Option<MessageRef>,
    pub answer: Option<Answer>,
    /// For a recovery: the procedure's file under `<isolated>/recoveries/`, as the owner is shown it.
    #[serde(default)]
    pub procedure: Option<String>,
    /// For a question: the step that asked it.
    #[serde(default)]
    pub asked_by: Option<Step>,
    /// For a sprint proposal: what the plan it posts proposes, fixed when the decision is made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<Proposal>,
}

/// A sprint proposal's summary: how many issues the plan proposes and its purpose, masked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub issues: usize,
    pub purpose: String,
}

/// An owner's approval of a decision, kept for the audit trail and the gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub decision: String,
    pub kind: DecisionKind,
    pub issue: Option<String>,
    pub sha: Option<String>,
    pub categories: Vec<Approval>,
    pub user: String,
    pub at: String,
    /// The approved message.
    pub permalink: Option<String>,
}

/// The `decision` line of a decision Slack accepted: its identity, its sprint, and a sprint
/// proposal's summary.
fn posted_line(d: &DecisionRecord) -> serde_json::Value {
    let mut line = serde_json::Map::new();
    line.insert("event".into(), json!("decision"));
    line.insert("id".into(), json!(d.id));
    line.insert("kind".into(), json!(d.kind));
    line.insert("issue".into(), json!(d.issue));
    if let Some(sprint) = d.sprint.as_deref().filter(|s| !s.is_empty()) {
        line.insert("sprint".into(), json!(sprint));
    }
    line.insert("posted".into(), json!(true));
    if let Some(proposal) = &d.proposal {
        line.insert("proposal".into(), json!(proposal));
    }
    serde_json::Value::Object(line)
}

/// The ready-to-merge message Slack accepted for an issue's wait: the thread its reminders go to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyNotice {
    /// The issue's `ready_since` the message was posted for; another one is a later wait's.
    pub since: String,
    pub message: MessageRef,
}

/// Each issue's latest [`ReadyNotice`], by issue key, kept whole in one isolated file: a reminder's
/// thread is read only from what the daemon wrote, and no path is built from an issue's key.
pub type ReadyNotices = BTreeMap<String, ReadyNotice>;

pub(crate) const READY_NOTICES: &str = "ready.json";

pub(crate) fn decision_path(id: &str) -> String {
    format!("decisions/{id}.json")
}

/// Where the approval of decision `id` is kept, under the isolated directory.
pub(crate) fn approval_path(id: &str) -> String {
    format!("approvals/{id}.json")
}

/// `event`, naming the issue and the sprint of decision `d` it is about, so the records of both
/// hold it.
fn about(d: &DecisionRecord, mut event: serde_json::Value) -> serde_json::Value {
    if let Some(fields) = event.as_object_mut() {
        if let Some(issue) = &d.issue {
            fields.insert("issue".into(), json!(issue));
        }
        if let Some(sprint) = &d.sprint {
            fields.insert("sprint".into(), json!(sprint));
        }
    }
    event
}

impl Daemon {
    pub fn decisions(&self) -> Result<Vec<DecisionRecord>, DaemonError> {
        crate::records::decisions(&self.store)
    }

    fn save_decision(&self, d: &DecisionRecord) -> Result<(), DaemonError> {
        self.store.write_isolated(&decision_path(&d.id), d)?;
        Ok(())
    }

    /// A new decision of `kind` about `issue`, or about the sprint, numbered and titled; the
    /// caller gives its text, and `decide` sends it.
    pub(crate) fn new_decision(
        &self,
        kind: DecisionKind,
        issue: Option<&str>,
        title: String,
    ) -> Result<DecisionRecord, DaemonError> {
        let n = self.store.isolated_names("decisions")?.len() + 1;
        let sprint = match issue {
            Some(key) => self.issue(key)?.and_then(|r| r.sprint),
            None => Some(self.sprint()?.map(|s| s.id).unwrap_or_default()),
        };
        let about = match (issue, &sprint) {
            (Some(key), _) => key.to_owned(),
            (None, s) => format!("sprint-{}", s.as_deref().unwrap_or_default()),
        };
        // The kind as the records name it.
        let kind_name = json!(kind);
        let id = format!("{about}-{}-{n}", kind_name.as_str().unwrap_or_default());
        Ok(DecisionRecord {
            id,
            kind,
            issue: issue.map(str::to_owned),
            sprint,
            sha: None,
            categories: vec![],
            title,
            text: String::new(),
            status: DecisionStatus::Unsent,
            message: None,
            answer: None,
            procedure: None,
            asked_by: None,
            proposal: None,
        })
    }

    /// Records a new decision and sends it; a send that fails is retried by `deliver_waits`.
    pub(crate) fn decide(&self, d: DecisionRecord) -> Result<(), DaemonError> {
        self.save_decision(&d)?;
        self.send_decision(d)
    }

    /// What Slack is asked to post for `d`: its conclusion and points, without its details.
    fn request_of(&self, d: &DecisionRecord) -> DecisionRequest {
        DecisionRequest {
            id: d.id.clone(),
            kind: d.kind,
            issue: d.issue.clone(),
            sha: d.sha.clone(),
            title: d.title.clone(),
            text: split_details(&d.text).0.to_owned(),
            preview: self.config.app.start.is_some(),
        }
    }

    /// Posts the decision with its conclusion and points; its details, from the first heading on,
    /// follow as a reply in its thread, where the owner opens them when a point needs them.
    fn send_decision(&self, mut d: DecisionRecord) -> Result<(), DaemonError> {
        if d.kind == DecisionKind::Prd {
            return self.send_prd_approval(d);
        }
        let details = split_details(&d.text).1;
        match self.services.channel.post_decision(&self.request_of(&d)) {
            Ok(m) => {
                d.status = DecisionStatus::Pending;
                d.message = Some(m.clone());
                self.save_decision(&d)?;
                // The follow-ups run even when this line cannot be appended; its error is
                // returned after them.
                let posted = self.event(&posted_line(&d));
                if !details.is_empty()
                    && let Err(e) = self.services.channel.reply(&m, details)
                {
                    self.event(&json!({"event": "channel-error", "decision": d.id, "error": e.0}))?;
                }
                let attached = match self.document_of(&d) {
                    Ok(files) if files.is_empty() => Ok(()),
                    Ok(files) => self.services.channel.attach(&m, &files).map_err(|e| e.0),
                    Err(e) => Err(e.to_string()),
                };
                if let Err(e) = attached {
                    self.event(&json!({"event": "channel-error", "decision": d.id, "error": e}))?;
                }
                posted
            }
            Err(e) => {
                self.event(&json!({"event": "channel-error", "decision": d.id, "error": e.0}))
            }
        }
    }

    /// Sends a PRD approval so that its ID is answerable only on a message showing every PRD of
    /// the batch: nothing is posted until each file reads or while Slack is not connected, and the
    /// decision is held `Attaching` from before its post until one `attach` call shares every file
    /// and its buttons are shown. A press says only which decision it answers, not when it was
    /// made, so the buttons appear after the share: none can be pressed before it and read after.
    /// A failure of the post, the share or showing the buttons leaves it `Attaching`, which
    /// `deliver_waits` sends again under a new ID once `resend_wait` has passed.
    fn send_prd_approval(&self, mut d: DecisionRecord) -> Result<(), DaemonError> {
        let channel = &self.services.channel;
        if !channel.connected() {
            return Ok(());
        }
        let files = match self.document_of(&d) {
            Ok(files) => files,
            Err(e) => {
                return self.event(
                    &json!({"event": "channel-error", "decision": d.id, "error": e.to_string()}),
                );
            }
        };
        // Saved before the post, so a message Slack posts with this ID, also one the daemon never
        // learns of, can never be answered unless its files are shared.
        d.status = DecisionStatus::Attaching;
        self.save_decision(&d)?;
        let id = d.id.clone();
        let failed = |e: String| -> Result<(), DaemonError> {
            self.next_resend
                .set(Some(std::time::Instant::now() + self.timing.resend_wait));
            self.event(&json!({"event": "channel-error", "decision": id, "error": e}))
        };
        let request = self.request_of(&d);
        let m = match channel.post_without_buttons(&request) {
            Ok(m) => m,
            Err(e) => return failed(e.0),
        };
        d.message = Some(m.clone());
        self.save_decision(&d)?;
        let details = split_details(&d.text).1;
        if !details.is_empty()
            && let Err(e) = channel.reply(&m, details)
        {
            self.event(&json!({"event": "channel-error", "decision": d.id, "error": e.0}))?;
        }
        if !files.is_empty()
            && let Err(e) = channel.attach(&m, &files)
        {
            return failed(e.0);
        }
        if let Err(e) = channel.show_buttons(&m, &request) {
            return failed(e.0);
        }
        d.status = DecisionStatus::Pending;
        self.save_decision(&d)?;
        self.event(&posted_line(&d))
    }

    /// Closes each PRD approval left `Attaching`, once the next-resend instant has passed or none
    /// is set (as after a start), and saves its copy under a new ID for the `Unsent` loop to send.
    /// The copy is saved before the close, so a stop between them leaves the copy, which a later
    /// pass finds instead of saving another.
    fn resend_incomplete(&self) -> Result<(), DaemonError> {
        if self
            .next_resend
            .get()
            .is_some_and(|t| std::time::Instant::now() < t)
        {
            return Ok(());
        }
        let decisions = self.decisions()?;
        for d in decisions
            .iter()
            .filter(|d| d.status == DecisionStatus::Attaching)
        {
            let copied = decisions
                .iter()
                .any(|o| o.kind == d.kind && o.issue == d.issue && o.status.is_answerable());
            if !copied {
                self.save_decision(&DecisionRecord {
                    sha: d.sha.clone(),
                    categories: d.categories.clone(),
                    text: d.text.clone(),
                    ..self.new_decision(d.kind, d.issue.as_deref(), d.title.clone())?
                })?;
            }
            self.supersede(&mut d.clone(), SENT_AGAIN)?;
        }
        Ok(())
    }

    /// The documents a PRD or design approval asks about, each as its file name and content in
    /// the issue's worktree, so the owner reads what they approve: every PRD of the batch, or the
    /// Design Doc. A PRD is read from the file that was confirmed under the worktree's `docs/prd/`.
    fn document_of(&self, d: &DecisionRecord) -> Result<Vec<(String, String)>, DaemonError> {
        let Some(key) = d.issue.as_deref() else {
            return Ok(Vec::new());
        };
        let Some(record) = self.issue(key)? else {
            return Ok(Vec::new());
        };
        let files: Vec<(String, File)> = match d.kind {
            DecisionKind::Prd => record
                .prds()
                .iter()
                .map(|path| Ok((path.clone(), self.store.open_prd(key, path)?)))
                .collect::<Result<_, StoreError>>()?,
            DecisionKind::Design => record
                .design_path()
                .map(|path| {
                    let file = self.worktree_of(key).join(&path);
                    let open = File::open(&file).map_err(StoreError::io(&file))?;
                    Ok::<_, StoreError>((path, open))
                })
                .transpose()?
                .into_iter()
                .collect(),
            DecisionKind::Sprint
            | DecisionKind::Spec
            | DecisionKind::Prototype
            | DecisionKind::Merge
            | DecisionKind::Review
            | DecisionKind::Recovery
            | DecisionKind::Stopped => Vec::new(),
        };
        files
            .into_iter()
            .map(|(path, file)| {
                let content =
                    std::io::read_to_string(file).map_err(StoreError::io(path.as_ref()))?;
                let name = std::path::Path::new(&path)
                    .file_name()
                    .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
                Ok((name, content))
            })
            .collect()
    }

    /// Sends each decision not yet delivered, and posts the ready-to-merge message of each wait
    /// for a merge that has none recorded, so every wait has the message it is reminded in.
    pub(crate) fn deliver_waits(&self) -> Result<(), DaemonError> {
        self.resend_incomplete()?;
        for d in self.decisions()? {
            if d.status == DecisionStatus::Unsent {
                self.send_decision(d)?;
            }
        }
        let ready = crate::records::ready_notices(&self.store)?;
        for r in self.issues()? {
            let recorded = r
                .ready_since
                .as_ref()
                .is_some_and(|since| ready.get(r.key()).is_some_and(|n| n.since == *since));
            if r.flow.stage == Stage::ReadyForOwner && !recorded {
                self.post_ready_notice(r.key())?;
            }
        }
        Ok(())
    }

    fn pending_for(
        &self,
        issue: &str,
        kind: DecisionKind,
    ) -> Result<Vec<DecisionRecord>, DaemonError> {
        Ok(self
            .decisions()?
            .into_iter()
            .filter(|d| d.issue.as_deref() == Some(issue) && d.kind == kind && d.status.is_open())
            .collect())
    }

    pub(crate) fn ask_owner(&self, key: &str) -> Result<(), DaemonError> {
        let record = self.record_of(key)?;
        let step = if let Stage::Asking { step } = &record.flow.stage {
            step
        } else if matches!(record.flow.stage, Stage::LeadAsking { .. }) {
            &Step::Exception
        } else {
            return Ok(());
        };
        if !self.pending_for(key, DecisionKind::Spec)?.is_empty() {
            return Ok(());
        }
        let prepared = record
            .resume
            .as_ref()
            .filter(|r| r.step == *step)
            .and_then(|r| r.question.clone());
        let question = prepared.or_else(|| match record.output(*step) {
            Some(StepOutput::Requirements(r)) => r.question,
            Some(StepOutput::ScopeCheck(c)) => c.question,
            Some(StepOutput::Document(d)) => d.question,
            Some(StepOutput::Exception(e)) => e.question,
            _ => None,
        })
        .unwrap_or_else(|| {
            let result = record
                .last_item
                .as_deref()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .and_then(|item| {
                    item.split_once("## Result")
                        .map(|(_, r)| r.trim().to_owned())
                })
                .filter(|r| !r.is_empty())
                .unwrap_or_else(|| "nothing".into());
            format!(
                "The lead could not find a way forward for {key}. Its last step recorded:\n\n{result}\n\nReply with how to proceed."
            )
        });
        let title = format!("{key}: {}", record.title);
        self.decide(DecisionRecord {
            text: question,
            asked_by: Some(*step),
            ..self.new_decision(DecisionKind::Spec, Some(key), title)?
        })
    }

    /// Asks the owner to approve what a design adds, a prototype, a held merge of
    /// the current head, or a PRD.
    pub(crate) fn request_approval(&mut self, key: &str) -> Result<(), DaemonError> {
        let record = self.record_of(key)?;
        let (kind, sha, categories, text) = match &record.flow.stage {
            Stage::AwaitingApproval {
                of: Approve::Design,
            } => {
                let before_built: Vec<Approval> = record
                    .flow
                    .approvals
                    .iter()
                    .filter(|a| a.is_approved_with_the_design())
                    .cloned()
                    .collect();
                let text = format!(
                    "This design includes {}, which needs your approval before it is built. The design is attached in this thread.",
                    names(&before_built),
                );
                (DecisionKind::Design, None, before_built, text)
            }
            Stage::AwaitingApproval { of: Approve::Prd } => (
                DecisionKind::Prd,
                None,
                vec![],
                "The requirements of this issue are written down and reviewed; each PRD it writes or updates is attached in this thread. Approve them for the work to go on, or reply with what to change.".to_owned(),
            ),
            Stage::AwaitingApproval {
                of: Approve::Prototype,
            } => (
                DecisionKind::Prototype,
                None,
                vec![],
                self.prototype_text(key, record.output(Step::Prototype)),
            ),
            Stage::HeldForOwner => self.merge_request_content(&record)?,
            Stage::Queued
            | Stage::Running { .. }
            | Stage::Asking { .. }
            | Stage::LeadAsking { .. }
            | Stage::Stopped { .. }
            | Stage::AwaitingRecovery { .. }
            | Stage::Reviewing
            | Stage::Committing { .. }
            | Stage::Pushing
            | Stage::Ci
            | Stage::WaitingBots
            | Stage::WaitingReview
            | Stage::Gate
            | Stage::BlockedOnGitHub
            | Stage::ReadyForOwner
            | Stage::Held
            | Stage::Merged
            | Stage::Dropped
            | Stage::Exception { .. } => return Ok(()),
        };
        let pending = self.pending_for(key, kind)?;
        if pending.iter().any(|d| d.sha == sha) {
            return Ok(());
        }
        for mut old in pending {
            // A new head makes an earlier merge request's basis stale.
            old.status = DecisionStatus::Superseded;
            if let Some(m) = &old.message
                && let Err(e) = self.services.channel.mark_resolved(
                    m,
                    "The branch changed after this was asked; a new request follows.",
                )
            {
                self.event(&json!({"event": "channel-error", "error": e.0}))?;
            }
            self.save_decision(&old)?;
        }
        let title = format!("{key}: {}", record.title);
        self.decide(DecisionRecord {
            sha,
            categories,
            text,
            ..self.new_decision(kind, Some(key), title)?
        })
    }

    fn merge_request_content(
        &self,
        record: &IssueRecord,
    ) -> Result<(DecisionKind, Option<String>, Vec<Approval>, String), DaemonError> {
        let sha = record.pushed_sha.clone();
        let approved = match &sha {
            Some(s) => self.owner_approved(record.key(), s)?,
            None => BTreeSet::new(),
        };
        let head = sha.clone().unwrap_or_else(|| "HEAD".into());
        let declared: BTreeSet<Approval> = record.flow.approvals.iter().cloned().collect();
        // Held against the branch the merge lands in, as the gate holds it.
        let target = self.target_of(self.open_pull_of(record)?.as_ref());
        let changed = crate::pulls::changed_paths(&self.worktree_of(record.key()), &target, &head)?;
        let to_approve: Vec<Approval> = self
            .held_categories(&changed, &declared)
            .difference(&approved)
            .cloned()
            .collect();
        let text = format!(
            "{} is ready to merge. It includes {}, so it waits for your approval. Pull request: {}",
            record.key(),
            names(&to_approve),
            record.pr_url.as_deref().unwrap_or_default()
        );
        Ok((DecisionKind::Merge, sha, to_approve, text))
    }

    /// Categories the owner approved for exactly this commit.
    pub(crate) fn owner_approved(
        &self,
        issue: &str,
        sha: &str,
    ) -> Result<BTreeSet<Approval>, DaemonError> {
        let mut out = BTreeSet::new();
        for id in self.store.isolated_names("approvals")? {
            let Some(a) = self
                .store
                .read_isolated::<ApprovalRecord>(&approval_path(&id))?
            else {
                continue;
            };
            if a.kind == DecisionKind::Merge
                && a.issue.as_deref() == Some(issue)
                && a.sha.as_deref() == Some(sha)
            {
                out.extend(a.categories);
            }
        }
        Ok(out)
    }

    /// Tells the owner what a design-phase step's preparation says they should know or prepare;
    /// the step works on without waiting.
    pub(crate) fn tell_owner(&self, key: &str, message: &str) -> Result<(), DaemonError> {
        let record = self.record_of(key)?;
        let notice = Notice {
            kind: NoticeKind::Preparation,
            issue: Some(key.into()),
            text: format!("{key}: {}\n\n{message}", record.title),
            preview: false,
            marker: None,
            thread: None,
            origin: self.origin(Subject::Issue(key.into())),
        };
        if let Err(e) = self.services.channel.post_notice(&notice) {
            self.event(&json!({"event": "channel-error", "issue": key, "error": e.0}))?;
        }
        self.event(&json!({"event": "told", "issue": key}))
    }

    /// Tells the owner the pull request waits for their merge, once for the issue's current wait,
    /// and records the message as the thread its reminders go to. The post carries the wait's
    /// marker, so a retry after Slack accepted it finds that message instead of posting again. A
    /// wait without a readable `ready_since` (one that predates it) starts now.
    pub(crate) fn post_ready_notice(&self, key: &str) -> Result<(), DaemonError> {
        let mut record = self.record_of(key)?;
        let readable = record
            .ready_since
            .as_deref()
            .and_then(|text| Some((text.parse::<jiff::Timestamp>().ok()?, text.to_owned())));
        let (since, ready_since) = if let Some(found) = readable {
            found
        } else {
            let now = jiff::Timestamp::now();
            let text = now.to_string();
            record = self.update_issue(key, |r| r.ready_since = Some(text.clone()))?;
            (now, text)
        };
        let mut ready = crate::records::ready_notices(&self.store)?;
        if ready.get(key).is_some_and(|n| n.since == ready_since) {
            return Ok(());
        }
        // Whoever merges reviews it anyway; what the owner named says where to look closely.
        let named: Vec<String> = record
            .flow
            .approvals
            .iter()
            .filter_map(|a| match a {
                Approval::Named(name) => Some(match self.config.person_reviews.get(name) {
                    Some(words) => format!("\n- {name}: {words}"),
                    None => format!("\n- {name}"),
                }),
                Approval::Schema
                | Approval::ExternalConnection
                | Approval::Infrastructure
                | Approval::Ci
                | Approval::ExternalContract
                | Approval::FactoryConfiguration => None,
            })
            .collect();
        let look = if named.is_empty() {
            String::new()
        } else {
            format!("\nIt includes what a person reviews:{}", named.concat())
        };
        let notice = Notice {
            kind: NoticeKind::ReadyToMerge,
            issue: Some(key.into()),
            text: format!(
                "{key}: {} is ready to merge: {}{look}",
                record.title,
                record.pr_url.as_deref().unwrap_or_default()
            ),
            preview: self.config.app.start.is_some(),
            thread: None,
            marker: Some(NoticeMarker {
                id: format!("ready:{key}@{ready_since}"),
                recorded: since.as_second(),
            }),
            origin: self.origin(Subject::Issue(key.into())),
        };
        match self.services.channel.post_notice(&notice) {
            Ok(message) => {
                ready.insert(
                    key.to_owned(),
                    ReadyNotice {
                        since: ready_since,
                        message,
                    },
                );
                self.store.write_isolated(READY_NOTICES, &ready)?;
            }
            // `deliver_waits` posts it again on a later tick.
            Err(e) => self.event(&json!({"event": "channel-error", "issue": key, "error": e.0}))?,
        }
        Ok(())
    }

    pub(crate) fn take_channel_events(&mut self) -> Result<(), DaemonError> {
        // The channel hands each event over once: every one is taken in, and the first failure is
        // reported after the rest.
        let mut first_error = None;
        for event in self.services.channel.events() {
            let taken = self.take_channel_event(event);
            if let Err(e) = taken {
                first_error.get_or_insert(e);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    fn take_channel_event(&mut self, event: ChannelEvent) -> Result<(), DaemonError> {
        match event {
            ChannelEvent::Action {
                decision,
                button,
                user,
            } => self.on_action(&decision, button, &user)?,
            ChannelEvent::Reply {
                decision,
                text,
                user,
                thread,
                ts,
            } => self.on_reply(
                &decision,
                &Said {
                    text: &text,
                    user: &user,
                    thread: &thread,
                    ts: &ts,
                    mentioned: false,
                    opening: None,
                },
            )?,
            ChannelEvent::Command {
                name,
                args,
                user,
                at,
            } => {
                self.on_command(&Command {
                    name: &name,
                    args: &args,
                    user: &user,
                    at: at.as_ref(),
                })?;
            }
            ChannelEvent::Preview { issue, user, at } => self.preview(&issue, &user, at)?,
            ChannelEvent::Said {
                text,
                user,
                thread,
                ts,
                mentioned,
                root,
            } => {
                let opening = self.opening(root.as_ref());
                self.on_said(&Said {
                    text: &text,
                    user: &user,
                    thread: &thread,
                    ts: &ts,
                    mentioned,
                    opening: opening.as_ref(),
                })?;
            }
        }
        Ok(())
    }

    /// Decisions about `key` still open when what they asked about was settled another way (the
    /// issue resumed or ended): each is marked superseded and its message says so, so a later press
    /// does nothing. A merge request survives a resume, since the issue returns to wait on it.
    pub(crate) fn supersede_open_decisions(&self, key: &str) -> Result<(), DaemonError> {
        let ended = self.issue(key)?.is_none_or(|r| r.flow.stage.is_finished());
        for mut d in self.decisions()? {
            let about_the_stop = matches!(
                d.kind,
                DecisionKind::Spec | DecisionKind::Recovery | DecisionKind::Stopped
            );
            if !d.status.is_open() || d.issue.as_deref() != Some(key) || !(ended || about_the_stop)
            {
                continue;
            }
            self.supersede(&mut d, SETTLED_ANOTHER_WAY)?;
        }
        Ok(())
    }

    /// Marks an open decision superseded and says `note` on its message, when it has one, so a
    /// later press does nothing.
    pub(crate) fn supersede(&self, d: &mut DecisionRecord, note: &str) -> Result<(), DaemonError> {
        d.status = DecisionStatus::Superseded;
        if let Some(m) = &d.message
            && let Err(e) = self.services.channel.mark_resolved(m, note)
        {
            self.event(&json!({"event": "channel-error", "error": e.0}))?;
        }
        self.save_decision(d)?;
        self.event(&about(
            d,
            json!({"event": "decision-superseded", "id": d.id}),
        ))
    }

    pub(crate) fn is_owner(&self, user: &str) -> bool {
        self.config.slack.owners.iter().any(|u| u == user)
    }

    /// The origin a message the owner may discuss carries: this factory and its subject. None
    /// while the factory has no repository identity to tell its messages by.
    pub(crate) fn origin(&self, subject: Subject) -> Option<Origin> {
        Some(Origin {
            factory: self.factory.clone()?,
            subject,
        })
    }

    fn open_decision(&self, id: &str) -> Result<Option<DecisionRecord>, DaemonError> {
        let d: Option<DecisionRecord> = self.store.read_isolated(&decision_path(id))?;
        Ok(d.filter(|d| d.status.is_answerable()))
    }

    pub(crate) fn resolve(
        &self,
        mut d: DecisionRecord,
        answer: Answer,
        note: &str,
    ) -> Result<DecisionRecord, DaemonError> {
        d.status = DecisionStatus::Answered;
        d.answer = Some(answer);
        self.save_decision(&d)?;
        if let Some(m) = &d.message
            && let Err(e) = self.services.channel.mark_resolved(m, note)
        {
            self.event(&json!({"event": "channel-error", "error": e.0}))?;
        }
        self.event(&about(
            &d,
            json!({"event": "decision-answered", "id": d.id}),
        ))?;
        Ok(d)
    }

    /// Tells someone who is not an owner, privately, why their press did nothing.
    fn refuse_press(&self, user: &str, on: &str) -> Result<(), DaemonError> {
        if let Err(e) = self.services.channel.tell(
            user,
            "Only the owners set in Oven Spring's settings can answer this.",
        ) {
            self.event(&json!({"event": "channel-error", "error": e.0}))?;
        }
        self.event(&json!({"event": "ignored-action", "on": on, "user": user}))
    }

    fn on_action(&mut self, id: &str, button: Button, user: &str) -> Result<(), DaemonError> {
        if !self.is_owner(user) {
            return self.refuse_press(user, id);
        }
        let Some(d) = self.open_decision(id)? else {
            return Ok(());
        };
        match (button, d.kind, d.issue.clone()) {
            (Button::Approve, ..) => {}
            (Button::Hold, DecisionKind::Merge, Some(key)) => return self.hold(d, &key, user),
            (Button::Resolved, DecisionKind::Recovery | DecisionKind::Stopped, key) => {
                return self.resolved(d, key.as_deref(), user);
            }
            (
                Button::Cancel,
                DecisionKind::Spec | DecisionKind::Recovery | DecisionKind::Stopped,
                Some(key),
            ) => return self.cancel_from(d, &key, user),
            _ => {
                return self.event(&about(
                    &d,
                    json!({"event": "decision-action", "decision": id, "action": button.id()}),
                ));
            }
        }
        let at = jiff::Timestamp::now().to_string();
        let said = if d.kind == DecisionKind::Review {
            format!("Sprint closed by <@{user}>.")
        } else {
            format!("Approved by <@{user}>.")
        };
        let d = self.resolve(
            d,
            Answer {
                kind: AnswerKind::Approve,
                text: None,
                user: user.into(),
                at: at.clone(),
                message: None,
            },
            &said,
        )?;
        self.store.write_isolated(
            &approval_path(&d.id),
            &ApprovalRecord {
                decision: d.id.clone(),
                kind: d.kind,
                issue: d.issue.clone(),
                sha: d.sha.clone(),
                categories: d.categories.clone(),
                user: user.into(),
                at,
                permalink: d.message.as_ref().and_then(|m| m.permalink.clone()),
            },
        )?;
        // The step that follows reads the approval where it reads a reply.
        let source = match d.kind {
            DecisionKind::Design
            | DecisionKind::Prototype
            | DecisionKind::Prd
            | DecisionKind::Sprint => Some(self.write_answer(&d, "Approved, with no message.")?),
            DecisionKind::Review => {
                Some(self.write_answer(&d, "Closed the sprint, with no message.")?)
            }
            DecisionKind::Spec
            | DecisionKind::Merge
            | DecisionKind::Recovery
            | DecisionKind::Stopped => None,
        };
        let Some(key) = d.issue.clone() else {
            // A sprint's proposal or review.
            return match d.kind {
                DecisionKind::Sprint | DecisionKind::Review => {
                    self.sprint_fact(&SprintFact::Approved)
                }
                // A blocked sprint step waits for the owner; pressing approve lets it run again.
                DecisionKind::Spec => self.sprint_fact(&SprintFact::Replied),
                DecisionKind::Recovery => self.run_recovery(&d, None),
                DecisionKind::Design
                | DecisionKind::Prototype
                | DecisionKind::Prd
                | DecisionKind::Merge
                | DecisionKind::Stopped => Ok(()),
            };
        };
        if let Some(source) = source {
            self.update_issue(&key, |r| r.answers.push(source))?;
        }
        match d.kind {
            DecisionKind::Design | DecisionKind::Prototype | DecisionKind::Prd => {
                self.apply(&key, Fact::OwnerAnswered)
            }
            DecisionKind::Recovery => self.run_recovery(&d, Some(&key)),
            // The approval is recorded; the pull request poll, which takes in new comments first,
            // runs the gate on the issue's current stage.
            DecisionKind::Merge
            | DecisionKind::Spec
            | DecisionKind::Sprint
            | DecisionKind::Review
            | DecisionKind::Stopped => Ok(()),
        }
    }

    /// Cancel issue on a message the issue waits on the owner with: the message says who
    /// canceled it, and the issue ends.
    fn cancel_from(&mut self, d: DecisionRecord, key: &str, user: &str) -> Result<(), DaemonError> {
        self.resolve(
            d,
            Answer {
                kind: AnswerKind::Cancel,
                text: None,
                user: user.into(),
                at: jiff::Timestamp::now().to_string(),
                message: None,
            },
            &format!("Issue canceled by <@{user}>."),
        )?;
        self.cancel_issue(key, "")
    }

    /// Writes the owner's answer to decision `d` where later items read it, and returns its path.
    fn write_answer(&self, d: &DecisionRecord, answer: &str) -> Result<String, DaemonError> {
        self.write_source(
            &format!("answers/{}.md", d.id),
            &format!(
                "# The owner's answer\n\nQuestion:\n\n{}\n\nAnswer:\n\n{answer}\n",
                d.text
            ),
        )
    }

    /// Keeps a held merge for the sprint review: the issue ends the sprint held,
    /// its pull request open.
    fn hold(&mut self, d: DecisionRecord, key: &str, user: &str) -> Result<(), DaemonError> {
        self.resolve(
            d,
            Answer {
                kind: AnswerKind::Hold,
                text: None,
                user: user.into(),
                at: jiff::Timestamp::now().to_string(),
                message: None,
            },
            &format!("Held for the sprint review by <@{user}>."),
        )?;
        self.apply(key, Fact::OwnerHeld)
    }

    /// Starts the issue's app from its worktree and replies in the pressed message's thread with
    /// its address. The start runs on its own thread so the factory keeps working while
    /// the app sets up; previews start one at a time, so a second press finds the first app.
    /// An ended issue's checkout is released, so there is nothing to start. The worker checks
    /// the stage again once it holds the lock the release also takes, so a press accepted before
    /// the ending starts nothing after it.
    fn preview(&self, key: &str, user: &str, at: MessageRef) -> Result<(), DaemonError> {
        if !self.is_owner(user) {
            return self.refuse_press(user, key);
        }
        if pressed_run_ended(&self.store, key, &at)? {
            return self.preview_refused(key, &at, &format!("{key} {NOTHING_TO_PREVIEW}"));
        }
        if self.config.app.start.is_none() {
            return self.preview_refused(
                key,
                &at,
                "`app.start` is not set in .ovenspring/config.toml",
            );
        }
        let worktree = self.worktree_of(key);
        let config = self.config.app.clone();
        self.event(&json!({"event": "preview", "issue": key, "user": user}))?;
        let store = self.store.clone();
        let channel = Arc::clone(&self.services.channel);
        let one_at_a_time = Arc::clone(&self.previews);
        let key = key.to_owned();
        std::thread::spawn(move || {
            let _turn = one_at_a_time.lock().unwrap_or_else(PoisonError::into_inner);
            let app = App {
                state: store.root(),
                issue: &key,
                worktree: &worktree,
                config: &config,
            };
            let text = match pressed_run_ended(&store, &key, &at) {
                Ok(true) => format!("{key} {NOTHING_TO_PREVIEW}."),
                Err(e) => format!("{key}'s preview did not start: {e}"),
                Ok(false) => match app.start(READY_WAIT) {
                    // Slack links no bare localhost address, so the reply makes it a link.
                    Ok(port) => format!(
                        "{key}'s preview: [http://localhost:{port}](http://localhost:{port})"
                    ),
                    Err(e) => format!(
                        "{key}'s preview did not start: {}. Its log: `{}`",
                        e.to_string().lines().next().unwrap_or_default(),
                        app.log_path().display()
                    ),
                },
            };
            if let Err(e) = channel.reply(&at, &text) {
                eprintln!("ovenspring: {e}");
            }
        });
        Ok(())
    }

    /// M-04: where the owner opens the prototype, and how far the implementation follows it.
    /// The prototype's address stands alone on the last line, so it opens as a link of its own.
    fn prototype_text(&self, key: &str, output: Option<StepOutput>) -> String {
        let place = match &self.paths.dashboard {
            Some(base) => format!("{base}/issues/{key}/prototype"),
            None => "Open it from this issue's page in the dashboard.".to_owned(),
        };
        let Some(StepOutput::Prototype(p)) = output else {
            return format!("A prototype of the new screen is ready to open.\n\n{place}");
        };
        let meaning = match p.reference_strength {
            ReferenceStrength::Binding => {
                "the implementation follows how it looks, except where the UI Spec states otherwise"
            }
            ReferenceStrength::Reference => {
                "it shows the direction; only what the UI Spec records reaches the implementation"
            }
        };
        format!(
            "A prototype of the new screen is ready to open.\nIt is a {} prototype: {meaning}. {}\nApprove it for the UI Spec to be written from it, or reply with what to change.\n\n{place}",
            p.reference_strength.as_str(),
            p.basis.trim(),
        )
    }

    fn preview_refused(&self, key: &str, at: &MessageRef, why: &str) -> Result<(), DaemonError> {
        if let Err(e) = self
            .services
            .channel
            .reply(at, &format!("{key}'s preview cannot start: {why}."))
        {
            self.event(&json!({"event": "channel-error", "error": e.0}))?;
        }
        self.event(&json!({"event": "preview-refused", "issue": key, "why": why}))
    }

    /// A reply in the thread of decision `id`'s message. A reply to an open question or request
    /// that takes text answers it. Under a decision answered only with its buttons, or one already
    /// settled, the owner talks the decision over with the lead in its thread.
    fn on_reply(&mut self, id: &str, said: &Said<'_>) -> Result<(), DaemonError> {
        if !self.is_owner(said.user) {
            return self
                .event(&json!({"event": "ignored-reply", "decision": id, "user": said.user}));
        }
        let Some(d) = self
            .store
            .read_isolated::<DecisionRecord>(&decision_path(id))?
        else {
            return Ok(());
        };
        if let Some(to) = reply_reaches(&d) {
            return self.answer_by_reply(
                d,
                to,
                &TextAnswer {
                    text: said.text,
                    user: said.user,
                    message: Some(said.ts),
                },
            );
        }
        let subject = match (&d.issue, &d.sprint) {
            (Some(key), _) => Subject::Issue(key.clone()),
            (None, sprint) => Subject::Sprint(sprint.clone().unwrap_or_default()),
        };
        let opening = crate::conversation::Opening {
            subject,
            text: format!("{}\n\n{}", d.title, d.text),
        };
        self.on_said(&Said {
            opening: Some(&opening),
            ..*said
        })
    }

    /// Answers the open decision with the owner's text, which reaches whoever waits on it. The
    /// waiting step takes the answer before the decision is recorded answered: a stop between the
    /// two leaves the decision open, and answering it again gives the issue nothing twice, since
    /// the issue's answers already hold its source.
    pub(crate) fn answer_by_reply(
        &mut self,
        d: DecisionRecord,
        to: ReplyTo,
        answer: &TextAnswer<'_>,
    ) -> Result<(), DaemonError> {
        let source = self.write_answer(&d, answer.text)?;
        match to {
            // The proposal, review or blocked step runs again with the reply as a source.
            ReplyTo::Sprint => self.sprint_fact(&SprintFact::Replied)?,
            ReplyTo::Issue { key, fact } => {
                if !self.record_of(&key)?.answers.contains(&source) {
                    self.apply_with(&key, fact, |r| r.answers.push(source))?;
                }
            }
        }
        self.resolve(
            d,
            Answer {
                kind: AnswerKind::Reply,
                text: Some(answer.text.into()),
                user: answer.user.into(),
                at: jiff::Timestamp::now().to_string(),
                message: answer.message.map(str::to_owned),
            },
            "Answered.",
        )
        .map(drop)
    }

    /// `!pause [reason]` and `!resume` from an owner, confirmed in the command's thread; the
    /// channel notice is for the factory pausing itself, so an owner's own change does not post one.
    /// `!dashboard` answers with the dashboard's address, which the owner cannot otherwise find
    /// from Slack.
    fn on_command(&mut self, c: &Command<'_>) -> Result<(), DaemonError> {
        let Command {
            name,
            args,
            user,
            at,
        } = *c;
        if !self.is_owner(user) {
            return self.event(&json!({"event": "ignored-command", "command": name, "user": user}));
        }
        // Recorded before anything else: a start reads Slack from the last record on, so a command
        // taken without one would be taken, and answered, again.
        self.event(&json!({"event": "command", "command": name}))?;
        let answer = match name {
            "pause" => {
                let reason = if args.is_empty() {
                    "paused by the owner"
                } else {
                    args
                };
                self.pause(reason, Some(user))?;
                "Paused. Agents already at work finish their step; nothing new starts until you mention me with `!resume`.".to_owned()
            }
            "resume" => {
                self.resume()?;
                "Resumed.".to_owned()
            }
            "dashboard" => match &self.paths.dashboard {
                // The address ends the line: Slack links punctuation that follows it.
                Some(base) => format!("The dashboard: {base}/"),
                None => "The dashboard is not running.".to_owned(),
            },
            _ => return Ok(()),
        };
        self.pause_announced = self.halt_file().exists();
        if let Some(m) = at
            && let Err(e) = self.services.channel.reply(m, &answer)
        {
            self.event(&json!({"event": "channel-error", "error": e.0}))?;
        }
        Ok(())
    }

    /// Replies in each delivered wait's thread once per `timing.remind` since its message was
    /// delivered, also while the factory is paused; the tick checks at the current time. Each check
    /// covers the time since the latest one, so due times while the daemon was down are not made
    /// up for, a clock set back does not cover a due time again, and a refused reply waits for the
    /// next due time.
    pub fn remind_owner(&mut self, now: jiff::Timestamp) -> Result<(), DaemonError> {
        let pending: Vec<DecisionRecord> = self
            .decisions()?
            .into_iter()
            .filter(|d| d.status == DecisionStatus::Pending)
            .collect();
        let issues = self.issues()?;
        let ready = crate::records::ready_notices(&self.store)?;
        let last_check = self.last_reminder_check;
        self.last_reminder_check = last_check.max(now);
        let mut reminded = 0;
        for wait in crate::overview::waits(&pending, &issues, &ready, None) {
            let Some(message) = wait.message else {
                continue;
            };
            // Reminders count their cadence from the whole second Slack took the message.
            let Some(delivered) = delivered_at(&message.ts)
                .and_then(|at| jiff::Timestamp::from_second(at.as_second()).ok())
            else {
                continue;
            };
            if !reminder_due(delivered, now, last_check, self.timing.remind) {
                continue;
            }
            match self.services.channel.reply(&message, REMINDER) {
                Ok(_) => reminded += 1,
                Err(e) => self.event(
                    &json!({"event": "channel-error", "thread": message.ts, "error": e.0}),
                )?,
            }
        }
        if reminded > 0 {
            self.event(&json!({"event": "reminded", "waiting": reminded}))?;
        }
        Ok(())
    }

    /// Posts M-08 once when the factory has paused itself; an owner's own `!pause` and `!resume`
    /// are confirmed in their thread instead.
    pub(crate) fn announce_pause(&mut self) -> Result<(), DaemonError> {
        let halted = self.halt_file().exists();
        if !halted || self.pause_announced {
            self.pause_announced = halted;
            return Ok(());
        }
        let halt = self.halt_file();
        let reason = std::fs::read_to_string(&halt).map_err(StoreError::io(&halt))?;
        let notice = Notice {
            kind: NoticeKind::Paused,
            issue: None,
            text: pause_text(&reason),
            preview: false,
            marker: None,
            thread: None,
            origin: None,
        };
        match self.services.channel.post_notice(&notice) {
            Ok(_) => {
                self.pause_announced = true;
                Ok(())
            }
            Err(e) => self.event(&json!({"event": "channel-error", "error": e.0})),
        }
    }
}

/// M-08: why the factory paused, and how to start it again.
pub(crate) fn pause_text(reason: &str) -> String {
    format!(
        "Oven Spring paused because {}.\nAgents already at work finish their step; nothing new starts. To start again, mention me with `!resume`.",
        reason.trim()
    )
}

/// A `!command` as the daemon handles it.
#[derive(Clone, Copy)]
struct Command<'a> {
    name: &'a str,
    args: &'a str,
    user: &'a str,
    at: Option<&'a MessageRef>,
}

fn names(approvals: &[Approval]) -> String {
    if approvals.is_empty() {
        return "nothing that needs approval".into();
    }
    approvals
        .iter()
        .map(|a| match a {
            Approval::Schema => "a schema change".to_owned(),
            Approval::ExternalConnection => "a new external connection".to_owned(),
            Approval::Infrastructure => "an infrastructure change".to_owned(),
            Approval::Ci => "a CI change".to_owned(),
            Approval::ExternalContract => "an external contract change".to_owned(),
            Approval::FactoryConfiguration => {
                "a change to the factory's configuration or agent instructions".to_owned()
            }
            Approval::Named(name) => format!("{name}, which a person reviews"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A text for the owner split where its details begin: at the first Markdown heading.
fn split_details(text: &str) -> (&str, &str) {
    let mut at = 0;
    // A `#` line inside a fenced block (a shell comment in a recovery procedure) is no heading.
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        if line.starts_with("```") {
            fenced = !fenced;
        }
        if line.starts_with('#') && !fenced {
            let (summary, details) = text.split_at(at);
            return (summary.trim(), details.trim());
        }
        at += line.len();
    }
    (text.trim(), "")
}

/// A reminder mentions no one: it sits in the thread of the message the owner has not answered.
const REMINDER: &str = "Still waiting for you.";

/// When Slack took the message `ts` names, to the microsecond, from that `ts`
/// (`<seconds>.<microseconds>`): a message and a run begun in the same second still compare in
/// order. `None` when the `ts` is not Slack's form.
pub(crate) fn delivered_at(ts: &str) -> Option<jiff::Timestamp> {
    let (seconds, micros) = ts.split_once('.').unwrap_or((ts, "0"));
    let seconds = seconds.parse::<i64>().ok()?;
    let micros = micros.parse::<i64>().ok()?;
    jiff::Timestamp::from_microsecond(seconds.checked_mul(1_000_000)?.checked_add(micros)?).ok()
}

/// Whether a wait delivered at `delivered` has a reminder due in the check at `now`: one of its
/// due times `delivered + k × interval` (k ≥ 1) falls after `last_check` and no later than `now`.
/// Several due times since the last check make one reminder.
fn reminder_due(
    delivered: jiff::Timestamp,
    now: jiff::Timestamp,
    last_check: jiff::Timestamp,
    interval: std::time::Duration,
) -> bool {
    let Ok(interval) = i128::try_from(interval.as_nanos()) else {
        return false;
    };
    let delivered = delivered.as_nanosecond();
    let Some(intervals) = (now.as_nanosecond() - delivered).checked_div(interval) else {
        return false;
    };
    intervals >= 1 && delivered + intervals * interval > last_check.as_nanosecond()
}

#[cfg(test)]
mod tests {
    use super::{delivered_at, reminder_due, split_details};

    #[test]
    fn a_slack_ts_reads_to_the_microsecond_and_anything_else_reads_as_no_time() {
        assert_eq!(
            delivered_at("1764400000.000123"),
            Some(jiff::Timestamp::from_microsecond(1_764_400_000_000_123).unwrap())
        );
        assert_eq!(delivered_at("not-a-ts"), None);
    }

    const HOUR: std::time::Duration = std::time::Duration::from_secs(3600);

    fn at(seconds: i64) -> jiff::Timestamp {
        jiff::Timestamp::from_second(seconds).unwrap()
    }

    #[test]
    fn no_reminder_is_due_before_one_interval_has_passed() {
        assert!(!reminder_due(at(0), at(3599), at(0), HOUR));
    }

    #[test]
    fn the_first_due_time_after_the_last_check_is_due() {
        assert!(reminder_due(at(0), at(3600), at(3599), HOUR));
        assert!(reminder_due(at(0), at(7230), at(7100), HOUR));
    }

    #[test]
    fn a_due_time_before_the_last_check_is_not_due_again() {
        // The daemon started at 4000, after the first due time; the next is at 7200.
        assert!(!reminder_due(at(0), at(4010), at(4000), HOUR));
        assert!(!reminder_due(at(0), at(3601), at(3600), HOUR));
    }

    #[test]
    fn several_due_times_between_two_checks_are_one_reminder() {
        assert!(reminder_due(at(0), at(3 * 3600 + 10), at(10), HOUR));
        assert!(!reminder_due(
            at(0),
            at(3 * 3600 + 20),
            at(3 * 3600 + 10),
            HOUR
        ));
    }

    #[test]
    fn the_details_start_at_the_first_heading() {
        assert_eq!(
            split_details(
                "Approve the plan.\n\n1. Ship export first.\n\n## 1. Export\nWhy.\n## 2. More\n"
            ),
            (
                "Approve the plan.\n\n1. Ship export first.",
                "## 1. Export\nWhy.\n## 2. More"
            )
        );
        assert_eq!(
            split_details("Only a conclusion.\n"),
            ("Only a conclusion.", "")
        );
        assert_eq!(
            split_details("Run this.\n\n```sh\n# fetch first\ngit fetch\n```\n"),
            ("Run this.\n\n```sh\n# fetch first\ngit fetch\n```", "")
        );
    }
}
