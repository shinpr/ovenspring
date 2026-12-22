//! Issues on the board: each issue's record, the facts its finished items produce, and the
//! actions `flow::next` returns, carried out one fact at a time.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, TryLockError};

use ovenspring_core::config::Role;
use ovenspring_core::flow::{
    self, Action, Cause, CommitPoint, Fact, Filing, IssueState, OwnersWord, Stage, Work,
};
use ovenspring_core::item::{Front, Item, Status};
use ovenspring_core::output::{
    Disposition, DocumentStatus, ExecutorStatus, PrepareOutput, QualityStatus, Scale, StepOutput,
};
use ovenspring_core::plan;
use ovenspring_core::step::{Document, Step};
use ovenspring_store::{StoreError, item_name};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::handoff::{CommentCorrectionPurpose, comment_correction_purpose};
use crate::history::prototype_path;
use crate::worktree::{git, git_as_with_reflog_action, merge_is_open};
use crate::{Daemon, DaemonError};

/// An ended run of the issue's build or review, as the board archive keeps it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PriorRun {
    pub step: Step,
    /// The archived item.
    pub item: PathBuf,
    pub status: Status,
    pub out: String,
}

/// The steps whose earlier runs a replacement plan is written from.
const PRIOR_RUN_STEPS: [Step; 6] = [
    Step::Implement,
    Step::TestReview,
    Step::Quality,
    Step::ReviewResponse,
    Step::CodeReview,
    Step::SecurityReview,
];

/// Whether the issue's implementation has started: an `implement` run of it has ended, done or
/// not. A plan written after that replaces one whose work the worktree may already hold.
pub(crate) fn implementation_started(prior_runs: &[PriorRun]) -> bool {
    prior_runs.iter().any(|r| r.step == Step::Implement)
}

/// Source output paths in disposition order. PR comments have no check output.
pub type Answered = Vec<Option<String>>;

/// The request and its dispatch progress survive polling and daemon restarts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CiRerun {
    pub job: u64,
    pub dispatch: Dispatch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Dispatch {
    Pending,
    Sending,
    Sent { run: u64, name: String },
}

/// What the daemon keeps about an issue: the flow's state and what the daemon's own actions need.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IssueRecord {
    pub flow: IssueState,
    pub title: String,
    /// The issue on the tracker.
    #[serde(default)]
    pub url: Option<String>,
    pub depends_on: Vec<String>,
    /// The latest output of each step, by step.
    pub outputs: BTreeMap<String, String>,
    /// The item that last ended, for the lead's `exception`.
    pub last_item: Option<String>,
    pub pushed_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci_rerun: Option<CiRerun>,
    /// When `pushed_sha` was pushed (RFC 3339).
    pub pushed_at: Option<String>,
    pub pr_url: Option<String>,
    /// When the pull request last entered the wait for the owner's merge through the merge gate
    /// (RFC 3339): which ready-to-merge message is the current wait's. A resume from a stop keeps
    /// it, so the wait keeps its message and its reminders.
    #[serde(default)]
    pub ready_since: Option<String>,
    /// Keys of pull request comments already given to an agent.
    pub comments_seen: BTreeSet<String>,
    /// The latest `sources/comments/` file.
    pub comments_source: Option<String>,
    /// Each person's Request changes review a batch accepted, by its review id, as it read when
    /// accepted: the text a later batch's line comments rely on, whatever GitHub holds now.
    #[serde(default)]
    pub change_requests: BTreeMap<u64, ovenspring_integrations::github::Comment>,
    /// The replies owed to the judged comments, each kept until it is posted or its failure is
    /// recorded.
    #[serde(default)]
    pub replies: Vec<DueReply>,
    /// When the wait for review bots began (RFC 3339).
    pub bots_since: Option<String>,
    /// The owner's answers, as source files the next item names.
    pub answers: Vec<String>,
    /// The sprint that put the issue on the board, or that it was carried into while held.
    pub sprint: Option<String>,
    /// When this run began (RFC 3339); kept across a held carry-over. A record begun before it was
    /// kept has none, read as the earliest time.
    #[serde(default)]
    pub begun_at: String,
    /// When its work ended, merged, dropped or held (RFC 3339); cleared when it is taken up again.
    #[serde(default)]
    pub ended_at: Option<String>,
    /// The review units of a large change: task indexes, from `decompose`'s task files.
    #[serde(default)]
    pub units: Vec<Vec<usize>>,
    /// The worktree's tree before the first task, then after each `implement` (with the task it
    /// carried out) and each `review-response` (with none): a task's changed files, and a
    /// correction's, are the difference from the tree before it.
    #[serde(default)]
    pub trees: Vec<(Option<usize>, String)>,
    /// The latest `implement` or `review-response` change: what a test review after it reviews.
    #[serde(default)]
    pub change: Option<Change>,
    /// The `changeSummary` of each implementation since the last commit, for its message.
    #[serde(default)]
    pub summaries: Vec<String>,
    /// The factory's latest commit on the issue branch.
    pub last_commit: Option<String>,
    /// The worktree's tree when this run's last quality run passed, fixes included: a comment
    /// correction leaving the worktree at this tree needs no quality run of its own. `None` until
    /// a run passes, or when the tree could not be recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passing_tree: Option<String>,
    /// What the repository said when it last refused the factory's commit or push.
    #[serde(default)]
    pub refusal: Option<String>,
    /// The commit operation whose Git, record and event writes may have been interrupted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_commit: Option<PendingCommit>,
    /// The findings each check last reported, by output key, as its source wrote them: what
    /// `prior_feedback` and `correction_findings` carry.
    #[serde(default)]
    pub findings: BTreeMap<String, Vec<serde_json::Value>>,
    /// What each accepted judgment's dispositions answer, by the judgment's output.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub answered: BTreeMap<String, Answered>,
    /// The daemon operation that stopped the issue, while it is stopped.
    #[serde(default)]
    pub stopped: Option<crate::stops::StopRecord>,
    /// What a failed recovery procedure printed, as a source the lead's next `exception` reads.
    #[serde(default)]
    pub recovery_log: Option<String>,
    /// The design-phase session the next run of its step resumes.
    #[serde(default)]
    pub resume: Option<Resume>,
    /// The owner's words that sent a step back, for the request of its next item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction: Option<Correction>,
    /// Why the owner canceled the issue, as the tracker is told.
    #[serde(default)]
    pub canceled: Option<String>,
    /// What the issue used on disk is still to be released: set by the save that ends the issue.
    /// The release ends by moving the record into its sprint's history, false there. A record
    /// that ended before releases existed has none.
    #[serde(default)]
    pub release_due: bool,
}

/// What happens to a checkout's local branch when the checkout is removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LocalBranch {
    /// Its commits are all where they are needed (merged, or nothing to keep), judged at `tip`:
    /// it is deleted only while it still points there.
    Delete { tip: String },
    /// It holds work that would otherwise be lost, or that may be taken up again.
    Keep,
}

/// What a merged pull request holds, both commits present locally.
struct Merge {
    /// The head GitHub merged: the bound for deleting the local branch.
    head: String,
    /// The commit the merge produced on the base, with the merged copy of every file.
    commit: String,
}

/// The worktree's trees around an executor's change. A tree that could not be recorded is `None`,
/// so the change's test review is given no trees rather than another executor's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    /// From the executor's launch until it completes (a blocked executor's retry continues it):
    /// the tree when its launch was placed, moved past what a merge from the branch brought in.
    Open { before: Option<String> },
    /// The completed change: its start and the tree when it ended.
    Ended { trees: Option<(String, String)> },
}

/// A reply owed to a judged pull request comment. An applied comment is answered with the first
/// commit made after its judgment, once a push carries it; a declined one, with its reason.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DueReply {
    pub comment: String,
    pub disposition: Disposition,
    pub reason: String,
    #[serde(default)]
    pub commit: Option<String>,
}

/// A design-phase launch's session, for the next run of the same step to resume: the preparation
/// turn's, or the work turn's that asked the owner. `session` is `None` when its launch recorded
/// none, and the next run starts fresh; `question` is the preparation's message when it asks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resume {
    pub step: Step,
    pub session: Option<String>,
    pub question: Option<String>,
}

/// The owner's message that sent a step back. The issue's answers keep it as a source for every
/// later item; the step's next item also states it in its request, as the reason it runs again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Correction {
    pub step: Step,
    pub unit: Option<usize>,
    /// The owner's message as they wrote it.
    pub words: String,
}

/// A commit operation is persisted before Git runs and kept until its flow fact is applied. Its
/// unique reflog action identifies the exact commit if the process stops before recording it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingCommit {
    pub after: CommitPoint,
    pub reflog_action: String,
}

impl IssueRecord {
    /// A new run of `key` in `sprint`, begun now.
    pub fn new(key: &str, title: &str, depends_on: Vec<String>, sprint: &str) -> IssueRecord {
        IssueRecord {
            flow: IssueState::new(key),
            title: title.into(),
            url: None,
            depends_on,
            outputs: BTreeMap::new(),
            last_item: None,
            pushed_sha: None,
            ci_rerun: None,
            pushed_at: None,
            pr_url: None,
            ready_since: None,
            comments_seen: BTreeSet::new(),
            comments_source: None,
            change_requests: BTreeMap::new(),
            replies: Vec::new(),
            bots_since: None,
            answers: Vec::new(),
            sprint: Some(sprint.to_owned()),
            begun_at: jiff::Timestamp::now().to_string(),
            ended_at: None,
            units: Vec::new(),
            trees: Vec::new(),
            summaries: Vec::new(),
            last_commit: None,
            passing_tree: None,
            refusal: None,
            pending_commit: None,
            findings: BTreeMap::new(),
            answered: BTreeMap::new(),
            stopped: None,
            recovery_log: None,
            resume: None,
            correction: None,
            canceled: None,
            release_due: false,
            change: None,
        }
    }

    /// Whether a launch of `step` is in the design phase's dialogue: a lead's, before the issue's
    /// execution starts (test design, the plan, or a small issue's implementation). `exception`
    /// is the escalation route of both phases, not a step of the design.
    pub fn in_dialogue(&self, step: Step) -> bool {
        step.role() == Role::Lead
            && step != Step::Exception
            && ![Step::TestDesign, Step::WorkPlan, Step::Implement]
                .iter()
                .any(|s| self.outputs.contains_key(s.as_str()))
    }

    pub fn key(&self) -> &str {
        &self.flow.key
    }

    /// Whether both records describe the same run as listed in the same sprint.
    pub(crate) fn same_sprint_run(&self, other: &Self) -> bool {
        self.key() == other.key() && self.sprint == other.sprint && self.begun_at == other.begun_at
    }

    /// When this run began; `None` for a record begun before runs kept their beginning, read as
    /// the earliest time.
    pub(crate) fn began(&self) -> Result<Option<jiff::Timestamp>, DaemonError> {
        if self.begun_at.is_empty() {
            return Ok(None);
        }
        self.begun_at.parse().map(Some).map_err(|e| {
            StoreError::Corrupt {
                path: record_path(self.key()),
                message: format!("begun_at {:?}: {e}", self.begun_at),
            }
            .into()
        })
    }

    pub fn branch(&self) -> String {
        crate::worktree::branch_for(self.key())
    }

    /// Where the Design Doc is, as the design step reported it.
    pub fn design_path(&self) -> Option<String> {
        match self.output(Step::Design) {
            Some(StepOutput::Document(d)) => d.path,
            _ => None,
        }
    }

    /// The PRD paths the latest output of `step` names: the PRDs the issue writes or updates
    /// (`prd`), or the existing PRDs to update (`requirements`).
    pub fn prd_paths(&self, step: Step) -> Vec<String> {
        self.output(step).map_or_else(Vec::new, |output| {
            let paths = output.prd_paths(step).into_iter();
            paths.map(str::to_owned).collect()
        })
    }

    /// The paths of the documents the latest output of the author `step` reports.
    pub(crate) fn document_paths(&self, step: Step) -> Vec<String> {
        if step == Step::Prd {
            return self.prd_paths(step);
        }
        match self.output(step) {
            Some(StepOutput::Document(d)) => d.path.map_or(d.paths, |path| vec![path]),
            _ => vec![],
        }
    }

    /// Owes a reply to each accepted comment the latest `review-response` judged. A disposition
    /// naming no comment of the accepted batch gets none.
    pub(crate) fn owe_replies(&mut self) {
        let Some(StepOutput::Executor(judged)) = self.output(Step::ReviewResponse) else {
            return;
        };
        let accepted = self
            .findings
            .get(crate::handoff::COMMENTS)
            .map(Vec::as_slice)
            .unwrap_or_default();
        self.replies = judged
            .dispositions
            .into_iter()
            .filter(|d| {
                accepted
                    .iter()
                    .any(|f| f.get("id").and_then(serde_json::Value::as_str) == Some(&d.id))
            })
            .map(|d| DueReply {
                comment: d.id,
                disposition: d.disposition,
                reason: d.reason,
                commit: None,
            })
            .collect();
    }

    /// A commit point was passed with `commit` at the branch's head: the first commit after a
    /// comment's judgment is the one that applied it.
    fn committed(&mut self, commit: Option<&str>) {
        for reply in &mut self.replies {
            if reply.disposition == Disposition::Apply && reply.commit.is_none() {
                reply.commit = commit.map(str::to_owned);
            }
        }
    }

    pub fn output(&self, step: Step) -> Option<StepOutput> {
        self.output_at(step, step.as_str())
    }

    /// The output of `step` kept under the output `key`.
    pub fn output_at(&self, step: Step, key: &str) -> Option<StepOutput> {
        let path = self.outputs.get(key)?;
        let value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
        StepOutput::parse(step, value).ok()
    }

    /// The latest output of `key` as its agent wrote it.
    pub fn raw_output(&self, key: &str) -> Option<serde_json::Value> {
        let path = self.outputs.get(key)?;
        serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
    }

    /// The files each task changed, from the trees recorded around it.
    pub(crate) fn task_files(&self, worktree: &Path) -> BTreeMap<usize, BTreeSet<String>> {
        let mut files: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        for pair in self.trees.windows(2) {
            let [(_, before), (Some(task), after)] = pair else {
                continue;
            };
            let changed = git(
                worktree,
                &["diff-tree", "-r", "-z", "--name-only", before, after],
            )
            .unwrap_or_default();
            files.entry(*task).or_default().extend(
                changed
                    .split('\0')
                    .filter(|f| !f.is_empty())
                    .map(String::from),
            );
        }
        files
    }
}

/// Steps that are the orchestrator's or the factory's own judgment: they read the issue's records.
const JUDGING: [Step; 7] = [
    Step::Requirements,
    Step::ScopeCheck,
    Step::RerunCheck,
    Step::Exception,
    Step::Prototype,
    Step::FixCi,
    Step::MergeBase,
];

pub(crate) fn record_path(key: &str) -> String {
    format!("issues/{key}.json")
}

/// The `.md` files in `dir` named `<prefix><rest>.md` where `rest` passes `fits`; none when `dir`
/// does not exist.
fn files_named(
    dir: &Path,
    prefix: &str,
    fits: impl Fn(&str) -> bool,
) -> std::io::Result<Vec<PathBuf>> {
    own_folder(dir)?;
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let rest = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix(prefix))
            .and_then(|n| n.strip_suffix(".md"));
        if rest.is_some_and(&fits) {
            out.push(path);
        }
    }
    Ok(out)
}

/// Whether `dir` is a folder itself, or absent: a link standing at its path, which an agent can
/// put under `plans/`, would lead the daemon's deletions outside the state directory.
fn own_folder(dir: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(std::io::Error::other(
            "it is not a folder: something else stands at its path",
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Removes the file `name` from the folder `dir`. An agent can put a link at `dir`'s path at any
/// moment, so the folder is opened without following a link, and the file is removed through
/// that open folder: no later swap can lead the removal outside it.
fn remove_in_own_folder(dir: &Path, name: &std::ffi::OsStr) -> std::io::Result<()> {
    use rustix::fs::{AtFlags, CWD, Mode, OFlags, openat, unlinkat};
    let folder = openat(
        CWD,
        dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    unlinkat(&folder, name, AtFlags::empty())?;
    Ok(())
}

impl Daemon {
    pub fn issue(&self, key: &str) -> Result<Option<IssueRecord>, DaemonError> {
        crate::records::issue(&self.store, key)
    }

    /// The issue's record, which the caller knows exists.
    pub(crate) fn record_of(&self, key: &str) -> Result<IssueRecord, DaemonError> {
        self.issue(key)?
            .ok_or_else(|| DaemonError::NoRecord(key.to_owned()))
    }

    pub fn issues(&self) -> Result<Vec<IssueRecord>, DaemonError> {
        crate::records::issues(&self.store)
    }

    /// Saves the record; one whose work has just finished gets its end time, and one taken up
    /// again loses it.
    pub(crate) fn save_issue(&self, record: &IssueRecord) -> Result<(), DaemonError> {
        let mut record = record.clone();
        if !record.flow.stage.is_finished() {
            record.ended_at = None;
        } else if record.ended_at.is_none() {
            record.ended_at = Some(jiff::Timestamp::now().to_string());
        }
        self.store
            .write_record(&record_path(record.key()), &record)?;
        Ok(())
    }

    /// Puts a new run of an issue on the board, `record` as [`IssueRecord::new`] makes it in its
    /// sprint. It starts once every issue it depends on is merged and fewer than
    /// `limits.issues_at_once` are under way.
    /// An earlier run's Work Plan, task files and comment sources are removed first; while one
    /// cannot be, nothing is begun and the first such failure is the `Err`.
    pub fn begin_issue(&mut self, record: &IssueRecord) -> Result<(), DaemonError> {
        let key = record.key();
        if self.issue(key)?.is_some() {
            return Ok(());
        }
        if let Some(failure) = self.remove_run_files(key).into_iter().next() {
            return Err(failure.into());
        }
        self.save_issue(record)?;
        self.event(&json!({"event": "issue-begun", "issue": key}))
    }

    /// Applies one fact to an issue and carries out the actions it returns, including the facts
    /// those actions produce, until none is left.
    pub fn apply(&mut self, key: &str, fact: Fact) -> Result<(), DaemonError> {
        self.apply_with(key, fact, |_| {})
    }

    /// [`Daemon::apply`], with `also` changing the record in the save that records the fact's
    /// change of stage: what must be true exactly when the fact took effect.
    pub(crate) fn apply_with(
        &mut self,
        key: &str,
        fact: Fact,
        also: impl FnOnce(&mut IssueRecord),
    ) -> Result<(), DaemonError> {
        let mut also = Some(also);
        let mut queue = VecDeque::from([fact]);
        while let Some(fact) = queue.pop_front() {
            let Some(mut record) = self.issue(key)? else {
                return Ok(());
            };
            let covered = self.covered_by_passing_quality(&record, &fact);
            let (state, actions) =
                flow::next_with_comment_coverage(&record.flow, &fact, self.flow_limits(), covered);
            let from = record.flow.stage.clone();
            self.record_passing_tree(&mut record, &fact, &state.stage);
            if let Fact::Done {
                step: Step::FixCi,
                output: StepOutput::RetryCiJob(job),
                ..
            } = &fact
                && from == Stage::running(Step::FixCi)
                && state.stage == Stage::Ci
            {
                record.ci_rerun = Some(CiRerun {
                    job: *job,
                    dispatch: Dispatch::Pending,
                });
            }
            // A session belongs to unfinished work. Only an answer to that work's
            // question carries it across a stage change into the next filing.
            if from != state.stage
                && !matches!((&from, &fact), (Stage::Asking { .. }, Fact::OwnerAnswered))
            {
                record.resume = None;
            }
            record.flow = state;
            if let Some(change) = also.take() {
                change(&mut record);
            }
            if matches!(
                (&from, &fact),
                (Stage::Committing { after: waiting }, Fact::Committed { after: made })
                    if waiting == made
            ) && record.pending_commit.as_ref().is_some()
            {
                record.pending_commit = None;
            }
            if record.flow.resume().is_none() {
                record.stopped = None;
            }
            // Owed from the save itself, so whatever happens after it, `reconcile` releases.
            if record.flow.stage.has_ended() && !from.has_ended() {
                // No record that says the run ended keeps the content the run selected, so no
                // proposal written after this save reads it. Until it can go, nothing is saved,
                // and the ending fact comes again.
                self.remove_snapshot(key)?;
                record.release_due = true;
                // The run's end is this ending's time, not the time it was held before it.
                record.ended_at = None;
            }
            // Saved with the stage, so a stop before the post cannot pass off the previous
            // entry's message as this one's.
            if actions.contains(&Action::NotifyReadyForOwner) {
                record.ready_since = Some(jiff::Timestamp::now().to_string());
            }
            self.save_issue(&record)?;
            if record.flow.stage.is_finished() && !from.is_finished() {
                self.end_work(key)?;
                self.supersede_open_decisions(key)?;
            }
            self.event(&json!(crate::records::FactEvent {
                issue: key.to_owned(),
                fact: fact.name().to_owned(),
                from,
                to: record.flow.stage.clone(),
                sprint: None,
                at: String::new(),
            }))?;
            for action in actions {
                if let Some(next) = self.act(key, &action)? {
                    queue.push_back(next);
                }
            }
        }
        Ok(())
    }

    /// An issue that ended while work for it was open (merged or dropped by someone, or with a
    /// step under way): its launches stop and its items are archived.
    pub(crate) fn end_work(&mut self, key: &str) -> Result<(), DaemonError> {
        for path in self.store.active_items()? {
            if self.store.read_item(&path)?.front.issue.as_deref() != Some(key) {
                continue;
            }
            let name = item_name(&path);
            self.stop_launch(&name)?;
            self.store.archive_item(&path)?;
            self.event(&json!({"event": "item-ended-with-issue", "issue": key, "item": name}))?;
        }
        Ok(())
    }

    fn flow_limits(&self) -> flow::Limits {
        flow::Limits {
            review_rounds: self.config.limits.review_rounds,
            fix_ci_rounds: self.config.limits.fix_ci_rounds,
            escalation: self.config.limits.escalation,
        }
    }

    fn act(&mut self, key: &str, action: &Action) -> Result<Option<Fact>, DaemonError> {
        match action {
            Action::File(filing) => {
                self.file_step(key, filing)?;
                Ok(None)
            }
            Action::Commit { after } => self.commit(key, *after).map(Some),
            Action::ClosePull => {
                self.close_pull(key)?;
                Ok(None)
            }
            Action::Push => self.push(key),
            Action::AskOwner => {
                self.ask_owner(key)?;
                Ok(None)
            }
            Action::RequestApproval => {
                self.request_approval(key)?;
                Ok(None)
            }
            Action::WaitForBots => {
                self.update_issue(key, |r| {
                    r.bots_since = Some(jiff::Timestamp::now().to_string());
                })?;
                Ok(None)
            }
            Action::AnswerComments => {
                self.answer_comments(key, false)?;
                Ok(None)
            }
            Action::RunGate => self.run_gate(key),
            Action::NotifyReadyForOwner => {
                self.post_ready_notice(key)?;
                Ok(None)
            }
            Action::CloseOnTracker => {
                self.close_on_tracker(key)?;
                Ok(None)
            }
            Action::StartOnTracker => {
                if let Some(tracker) = &self.services.tracker {
                    match tracker.client.start(key) {
                        Ok(()) => self.event(&json!({"event": "started-on-tracker", "issue": key}))?,
                        Err(e) => self.event(
                            &json!({"event": "tracker-error", "issue": key, "error": e.to_string()}),
                        )?,
                    }
                }
                Ok(None)
            }
            Action::NotifyDependents => {
                self.notify_dependents(key)?;
                Ok(None)
            }
            Action::ReportStopped => {
                self.report_stopped_for(Some(key))?;
                Ok(None)
            }
            Action::RequestRecovery => {
                self.request_recovery_for(Some(key))?;
                Ok(None)
            }
            Action::RecordReviewRound { number } => {
                self.record_review_round(key, *number)?;
                Ok(None)
            }
        }
    }

    /// The line that review round `number` ended, with the count of findings it hands to
    /// correction: each entry `review-response` receives, none when the round converged.
    fn record_review_round(&self, key: &str, number: u32) -> Result<(), DaemonError> {
        let record = self.record_of(key)?;
        let findings = if record.flow.correction == Some(ovenspring_core::flow::Correction::Round) {
            crate::handoff::handed(&record).len()
        } else {
            0
        };
        self.event(&json!({
            "event": "review-round-ended", "issue": key, "round": number, "findings": findings,
        }))
    }

    pub(crate) fn update_issue(
        &self,
        key: &str,
        change: impl FnOnce(&mut IssueRecord),
    ) -> Result<IssueRecord, DaemonError> {
        let mut record = self.record_of(key)?;
        change(&mut record);
        self.save_issue(&record)?;
        Ok(record)
    }

    /// After an issue ends: a merged one is closed on the tracker and its GitHub branch deleted.
    /// The issues waiting on it act from `schedule`: those a merge unblocks start within
    /// `limits.issues_at_once`, and those waiting on one that will not merge learn of it.
    fn notify_dependents(&mut self, key: &str) -> Result<(), DaemonError> {
        let Some(me) = self.issue(key)? else {
            return Ok(());
        };
        if me.flow.stage == Stage::Merged {
            if let Some(tracker) = &self.services.tracker {
                match tracker
                    .client
                    .set_state(key, ovenspring_integrations::tracker::TrackerState::Done)
                {
                    Ok(()) => self.event(&json!({"event": "closed-on-tracker", "issue": key,
                                                 "state": "done", "tracker": tracker.kind}))?,
                    Err(e) => self.event(
                        &json!({"event": "tracker-error", "issue": key, "error": e.to_string()}),
                    )?,
                }
            }
            self.delete_branch(("issue", key), &me.branch())?;
        }
        Ok(())
    }

    /// Deletes a merged branch from GitHub; one the repository already deleted is left as it is.
    /// A failure is logged under its owner: `("issue", key)` or `("sprint", id)`.
    pub(crate) fn delete_branch(
        &self,
        (field, name): (&str, &str),
        branch: &str,
    ) -> Result<(), DaemonError> {
        let Some(gh) = &self.services.github else {
            return Ok(());
        };
        match gh.delete_branch(branch) {
            Ok(()) => self.event(&json!({"event": "branch-deleted", "branch": branch})),
            Err(e) if matches!(e.status(), Some(404 | 422)) => Ok(()),
            Err(e) => {
                self.event(&json!({"event": "github-error", field: name, "error": e.to_string()}))
            }
        }
    }

    /// Cancels each issue the owner asked the dashboard to cancel. Each request is taken once, so
    /// one issue's failure leaves the others' cancels standing; a cancel whose ending could not
    /// apply is applied again from its saved words on each later pass, paused or not.
    pub(crate) fn take_cancels(&mut self) -> Result<(), DaemonError> {
        // First the cancels taken on earlier passes, so one that fails just below is tried again
        // only on a later pass. Here rather than in `reconcile`, so a cancel still applies while
        // the factory is paused.
        for record in self.issues()? {
            if record.canceled.is_some() && !record.flow.stage.has_ended() {
                let applied = self.apply(record.key(), Fact::Canceled);
                self.settle(record.key(), "canceling it", applied)?;
            }
        }
        for (key, request) in crate::records::take_cancel_requests(&self.store)? {
            // A request for a run that another run of the key has since replaced is dropped: the
            // page it came from showed a run that has ended.
            let canceled = match self.issue(&key) {
                Ok(Some(r)) if r.begun_at != request.begun_at => continue,
                Ok(_) => self.cancel_issue(&key, &request.words),
                Err(e) => Err(e),
            };
            self.settle(&key, "canceling it", canceled)?;
        }
        Ok(())
    }

    /// The owner's cancel ends the issue wherever it is; the tracker is told their words.
    /// An issue whose work already ended keeps the ending it had: a cancel reaches only work that
    /// has not ended.
    pub(crate) fn cancel_issue(&mut self, key: &str, words: &str) -> Result<(), DaemonError> {
        if self.issue(key)?.is_none_or(|r| r.flow.stage.has_ended()) {
            return Ok(());
        }
        self.update_issue(key, |r| r.canceled = Some(words.to_owned()))?;
        self.event(&json!({"event": "canceled", "issue": key}))?;
        self.apply(key, Fact::Canceled)
    }

    /// Closes the issue's pull request without merging it, keeping its branch for whoever takes
    /// the work up again.
    fn close_pull(&self, key: &str) -> Result<(), DaemonError> {
        let (Some(gh), Some(pr)) = (&self.services.github, self.record_of(key)?.flow.pr) else {
            return Ok(());
        };
        match gh.close_pull(pr) {
            Ok(()) => self.event(&json!({"event": "pull-closed", "issue": key, "pr": pr})),
            Err(e) => {
                self.event(&json!({"event": "github-error", "issue": key, "error": e.to_string()}))
            }
        }
    }

    fn close_on_tracker(&self, key: &str) -> Result<(), DaemonError> {
        let Some(record) = self.issue(key)? else {
            return Ok(());
        };
        let evidence = if let Some(words) = &record.canceled {
            if words.is_empty() {
                "Canceled by the owner.".to_owned()
            } else {
                format!("Canceled by the owner: {words}")
            }
        } else {
            match (
                record.output(Step::Exception),
                record.output(Step::Requirements),
            ) {
                (Some(StepOutput::Exception(e)), _)
                    if record.flow.stage == Stage::Dropped
                        && record.outputs.contains_key(Step::Exception.as_str()) =>
                {
                    e.note
                }
                (_, Some(StepOutput::Requirements(r))) => {
                    r.evidence.unwrap_or(r.convergence.outcome)
                }
                _ => "Closed by the factory.".into(),
            }
        };
        let Some(tracker) = &self.services.tracker else {
            return self.event(&json!({"event": "close-on-tracker", "issue": key, "note": "no tracker configured"}));
        };
        let result = tracker.client.comment(key, &evidence).and_then(|()| {
            tracker.client.set_state(
                key,
                ovenspring_integrations::tracker::TrackerState::Canceled,
            )
        });
        match result {
            Ok(()) => self.event(&json!({"event": "closed-on-tracker", "issue": key,
                                         "state": "canceled", "tracker": tracker.kind})),
            Err(e) => {
                self.event(&json!({"event": "tracker-error", "issue": key, "error": e.to_string()}))
            }
        }
    }

    pub(crate) fn file_step(&self, key: &str, filing: &Filing) -> Result<PathBuf, DaemonError> {
        let step = filing.step;
        let record = self.record_of(key)?;
        let name = self.new_item_name(&format!("{step}-{key}"));
        let issue = self
            .store
            .source(&format!("issues/{key}.md"))
            .display()
            .to_string();
        let refs = refs_of(&record, step, &issue);
        let resumed = record.resume.as_ref().filter(|r| r.step == step);
        let prepare = resumed.is_none() && record.in_dialogue(step);
        let resume = resumed.and_then(|r| r.session.clone());
        let worktree = self.worktree_of(key);
        let mut request = self.request_text(&record, filing)?;
        let prior_runs = if matches!(step, Step::WorkPlan | Step::PlanReview) {
            self.prior_runs(key)?
        } else {
            vec![]
        };
        let entries = crate::handoff::Ctx {
            record: &record,
            filing,
            issue: &issue,
            base: &self.config.repo.base_branch,
            worktree: &worktree,
            prior_runs: &prior_runs,
        }
        .inputs();
        if !entries.is_empty() {
            request.push('\n');
        }
        for (field, entry) in entries {
            let value = match entry {
                crate::handoff::Entry::Text(t) => t,
                crate::handoff::Entry::Json(v) => self.write_source(
                    &format!(
                        "handoffs/{name}-{}.json",
                        field.to_lowercase().replace(' ', "-")
                    ),
                    serde_json::to_string_pretty(&v).unwrap_or_default(),
                )?,
            };
            let _ = write!(request, "\n{field}: {value}");
        }
        let corrected = record
            .correction
            .as_ref()
            .filter(|c| (c.step, c.unit) == (step, filing.unit));
        if step == Step::ReviewResponse && record.flow.round.revising_judgment {
            request.push_str("\nBring the finding dispositions and the current worktree into agreement with the owner's correction. Undo changes supported only by a superseded judgment and preserve changes independently required.");
        }
        if let Some(correction) = corrected {
            request.push_str("\n\n");
            request.push_str(&correction_text(&correction.words));
        }
        let item = Item {
            front: Front {
                step,
                to: filing.role,
                status: Status::Open,
                issue: Some(key.into()),
                sprint: None,
                round: filing.round,
                unit: filing.unit,
                refs,
                out: self.store.output_path(&name).display().to_string(),
                prepare,
                resume,
            },
            body: format!("{request}\n\n## Result\n"),
        };
        let path = self.store.file_item(&name, &item)?;
        // Keep the saved session until the work item is on disk. If the record write fails or the
        // daemon stops between these writes, reconciliation sees the item and consumes it there.
        if record.resume.is_some() {
            self.update_issue(key, |r| r.resume = None)?;
        }
        let filed = if prepare {
            json!({"event": "filed", "issue": key, "item": name, "step": step, "turn": "prepare"})
        } else {
            json!({"event": "filed", "issue": key, "item": name, "step": step})
        };
        self.event(&filed)?;
        Ok(path)
    }

    /// A name for a new item about `what`: the local time it is filed, then `what`, made unique
    /// on the board and in the archive.
    pub(crate) fn new_item_name(&self, what: &str) -> String {
        let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S");
        self.store.unused_item_name(&format!("{stamp}-{what}"))
    }

    /// The request an item carries: what to do, in one or two sentences, with what the step
    /// needs that no source file holds.
    fn request_text(&self, record: &IssueRecord, filing: &Filing) -> Result<String, DaemonError> {
        let key = record.key();
        let round = filing
            .round
            .map(|r| format!(" (round {r})"))
            .unwrap_or_default();
        let plans = self.store.root().join("plans").display().to_string();
        let correcting = record.flow.correcting();
        let document = filing.step.document().map(Document::name);
        if let (true, Some(document)) = (correcting, document) {
            return Ok(format!(
                "Judge the findings on the {document} of {key}, and update it (update mode) for those you apply."
            ));
        }
        if let Some(request) = comment_correction_request(record, filing.step) {
            return Ok(request);
        }
        Ok(match filing.step {
            Step::Requirements => format!("Settle the requirements of {key}: {}.", record.title),
            Step::Prd => prd_request(
                key,
                record.flow.scale,
                &record.prd_paths(Step::Requirements),
            ),
            Step::PrdReview => format!("Review the PRD of {key}{round}."),
            Step::CodebaseAnalysis => format!("Analyze the code {key} concerns."),
            Step::ScopeCheck => format!("Settle {key}'s scope with its codebase analysis."),
            Step::Prototype => format!("Build the prototype of the experience affected by {key}."),
            Step::UiAnalysis => {
                format!("Gather the existing UI facts for {key}'s prototype and UI Spec.")
            }
            Step::UiSpec => format!("Write the UI Spec of {key}."),
            Step::UiSpecReview => format!("Review the UI Spec of {key}{round}."),
            Step::Adr => format!("Record the technical decisions the owner answered for {key}."),
            Step::AdrReview => format!("Review the ADRs of {key}{round}."),
            Step::Design => format!("Write the Design Doc of {key}."),
            Step::DesignVerify => {
                format!("Verify the Design Doc of {key} against the code{round}.")
            }
            Step::DesignReview => format!("Review the Design Doc of {key}{round}."),
            Step::DesignSync => format!(
                "Check the Design Doc of {key} against the repository's other Design Docs{round}."
            ),
            Step::TestDesign => format!("Generate the test skeletons of {key}."),
            Step::WorkPlan => format!("Write the Work Plan of {key} in {plans}/{key}.md."),
            Step::PlanReview => format!("Review the Work Plan of {key}{round}."),
            Step::Decompose => {
                format!("Decompose the Work Plan of {key} into task files in {plans}/tasks/.")
            }
            Step::Implement => match filing.task.and_then(|t| record.flow.tasks.get(t)) {
                Some(task) => task_request(&task.path),
                None => format!("Implement {key} within its requirements."),
            },
            Step::TestReview => format!(
                "Review the changes {key}'s change made to integration and E2E tests{round}."
            ),
            Step::Quality => {
                format!("Run the quality checks on {key}'s change and fix what fails.")
            }
            Step::CodeReview => match filing.unit.filter(|_| record.units.len() > 1) {
                Some(u) => format!("Review unit {u} of {key}'s change{round}."),
                None => format!("Review the code of {key}{round}."),
            },
            Step::SecurityReview => format!("Review the security of {key}'s change{round}."),
            Step::RerunCheck => format!(
                "Judge whether {key}'s correction changed the evidence the reviews that passed relied on."
            ),
            Step::ReviewResponse => {
                format!("Judge the findings on {key} and complete each correction you apply.")
            }
            Step::FixCi => self.fix_ci_request(record)?,
            Step::MergeBase => self.merge_base_request(record)?,
            Step::Exception => {
                let failed = if held_step(record) == Some(Step::FixCi) {
                    self.failed_on_pushed_head(record)?
                } else {
                    vec![]
                };
                exception_request(record, &failed)
            }
            // The sprint's and the conversation's steps are filed for no issue.
            Step::SprintPlan
            | Step::Facts
            | Step::SprintReview
            | Step::AgreementsCheck
            | Step::Conversation
            | Step::RunCommands => format!("Run {} for {key}.", filing.step),
        })
    }

    /// What the conflicting push merged, for `merge-base` to bring in: the branch's head on
    /// `origin` once the branch is there, and the pull request's target only when the push
    /// brought a base in.
    fn merge_base_refs(&self, record: &IssueRecord) -> Result<Vec<String>, DaemonError> {
        let branch = record.branch();
        let mut refs = Vec::new();
        if self.on_origin(&self.worktree_of(record.key()), &branch)? {
            refs.push(format!("origin/{branch}"));
        }
        if record.flow.base_due {
            let open = self.open_pull_of(record)?;
            refs.push(format!("origin/{}", self.target_of(open.as_ref())));
        }
        Ok(refs)
    }

    /// The checks that failed on the pushed head.
    fn failed_on_pushed_head(&self, record: &IssueRecord) -> Result<Vec<String>, DaemonError> {
        Ok(match &record.pushed_sha {
            Some(sha) => self.failed_checks(sha)?.unwrap_or_default(),
            None => vec![],
        })
    }

    /// merge-base's request, naming what the conflicting push merged. The executor leaves its merge
    /// open, so an unchecked resolution is never a commit.
    fn merge_base_request(&self, record: &IssueRecord) -> Result<String, DaemonError> {
        let key = record.key();
        let refs = self.merge_base_refs(record)?;
        let them = if refs.len() == 1 { "it" } else { "them" };
        Ok(format!(
            "First bring {} into {key}'s branch: merging {them} before the push conflicted. \
             Work on one merge in this run. If a merge is already open in the worktree (`MERGE_HEAD` exists), resume it and keep the fixes already there. \
             Otherwise start a merge of only the first ref named above that `HEAD` does not contain, with `git merge --no-ff --no-commit <ref>`. \
             Resolve each conflict within the issue's outcome and stage the resolution, then run the checks on that worktree. \
             Whatever the result, leave the merge open: the daemon commits it once the checks pass and has any ref still missing brought in after that. \
             Do not commit, continue or abort it, and do not start a second one. \
             If `HEAD` already contains every ref, check the worktree as it is. If the merge cannot be started, report `blocked`.",
            refs.iter()
                .map(|r| format!("`{r}`"))
                .collect::<Vec<_>>()
                .join(" and ")
        ))
    }

    /// fix-ci's request, naming the checks that failed on the pushed head.
    fn fix_ci_request(&self, record: &IssueRecord) -> Result<String, DaemonError> {
        let key = record.key();
        let failed = self.failed_on_pushed_head(record)?;
        let at = record.pushed_sha.as_deref().unwrap_or("its head");
        let which = if failed.is_empty() {
            String::new()
        } else {
            format!("; these failed: {}", failed.join(", "))
        };
        Ok(format!(
            "Diagnose the checks on {key}'s branch at {at}{which}."
        ))
    }

    /// Turns each finished issue item into its fact, archiving the item first. An issue whose
    /// thread has a turn under way keeps its finished items until the turn settles: the owner's
    /// message may supersede them.
    pub(crate) fn consume_finished(&mut self) -> Result<(), DaemonError> {
        let held = self.issues_held_by_turns()?;
        for path in self.store.active_items()? {
            let name = item_name(&path);
            // Taking in an earlier item can retire others: an owner's correction in a conversation
            // replaces the items it supersedes.
            if self.running.contains_key(&name) || !path.exists() {
                continue;
            }
            let item = self.store.read_item(&path)?;
            let Some(key) = item.front.issue.clone() else {
                if item.front.step == Step::Conversation {
                    self.consume_conversation_item(&path, &item)?;
                } else if item.front.step == Step::RunCommands {
                    self.consume_run_commands_item(&path, &item)?;
                } else if item.front.sprint.is_some()
                    && matches!(
                        item.front.status,
                        Status::Done | Status::Blocked | Status::Failed
                    )
                {
                    self.consume_sprint_item(&path, &item)?;
                }
                continue;
            };
            if matches!(item.front.status, Status::Open | Status::Doing) || held.contains(&key) {
                continue;
            }
            let Some(record) = self.issue(&key)? else {
                // An item filed outside the flow (by hand or a probe) ends where it is.
                continue;
            };
            let taken = self.take_finished(&path, &item, &record);
            self.settle(&key, "taking in its finished step", taken)?;
        }
        Ok(())
    }

    fn take_finished(
        &mut self,
        path: &Path,
        item: &Item,
        record: &IssueRecord,
    ) -> Result<(), DaemonError> {
        let key = record.key();
        if item.front.prepare {
            return self.take_prepared(path, item, key);
        }
        // Keep the correction in the request through preparation and the work it introduces.
        if record
            .correction
            .as_ref()
            .is_some_and(|c| (c.step, c.unit) == (item.front.step, item.front.unit))
        {
            self.update_issue(key, |r| r.correction = None)?;
        }
        let key = key.to_owned();
        let unit = item.front.unit;
        let (fact, answered) = match item.front.status {
            Status::Done => self.done_fact(&key, item)?,
            Status::Blocked | Status::Failed => (
                Fact::Stuck {
                    step: item.front.step,
                    unit,
                },
                None,
            ),
            Status::Open | Status::Doing => return Ok(()),
        };
        // An output the factory did not accept fails its item, so the run reads as failed.
        if item.front.status == Status::Done && matches!(fact, Fact::Stuck { .. }) {
            self.fail(
                path,
                "the factory did not accept the output; the unreadable-output event gives why",
            )?;
        }
        let archived = self.store.archive_item(path)?;
        let step = item.front.step;
        self.update_issue(&key, |r| {
            r.last_item = Some(archived.display().to_string());
            // The archive retains failed attempts. Only an output the factory accepted, and for
            // a check a usable result, replaces the evidence a retry receives or owes replies.
            let accepted = matches!(&fact, Fact::Done {output, ..}
                if !step.is_check()
                    || output.check_result() != Some(ovenspring_core::output::CheckResult::Blocked));
            if accepted {
                let key = crate::handoff::kept_under(&r.flow, step, unit);
                let found = fs::read_to_string(&item.front.out)
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .and_then(|v| crate::handoff::findings_of(&v));
                if let Some(found) = found {
                    r.findings.insert(key.clone(), found);
                }
                if let Some(sources) = answered {
                    r.answered.insert(item.front.out.clone(), sources);
                }
                // Replies are owed from the batch's judgment only; the judgment of what the
                // correction's check maintained is kept under its own key.
                let batch_judgment = comment_correction_purpose(
                    &r.flow,
                    step,
                ) == Some(CommentCorrectionPurpose::BatchJudgment);
                r.outputs.insert(key, item.front.out.clone());
                if batch_judgment {
                    r.owe_replies();
                }
            }
        })?;
        let fact = self.after_done(&key, fact)?;
        if !record.in_dialogue(step) {
            return self.apply(&key, fact);
        }
        let session = self.session_of(&item_name(path))?;
        self.apply_with(&key, fact, |r| {
            if r.flow.stage == (Stage::Asking { step }) {
                r.resume = Some(Resume {
                    step,
                    session,
                    question: None,
                });
            }
        })
    }

    /// A preparation turn ended: its message reaches the owner (as a question that waits, or as
    /// word that does not), and its session is kept for the work turn.
    fn take_prepared(&mut self, path: &Path, item: &Item, key: &str) -> Result<(), DaemonError> {
        let step = item.front.step;
        let prepared = prepared(item);
        let session = self.session_of(&item_name(path))?;
        let archived = self.store.archive_item(path)?.display().to_string();
        let Some(prepared) = prepared else {
            self.update_issue(key, |r| r.last_item = Some(archived))?;
            return self.apply(
                key,
                Fact::Stuck {
                    step,
                    unit: item.front.unit,
                },
            );
        };
        let asks = prepared.question;
        if let (Some(message), false) = (&prepared.message, asks) {
            self.tell_owner(key, message)?;
        }
        self.apply_with(key, Fact::Prepared { step, asks }, |r| {
            r.last_item = Some(archived);
            r.resume = Some(Resume {
                step,
                session,
                question: prepared.message.filter(|_| asks),
            });
        })
    }

    /// The session the latest launch of `item` recorded.
    fn session_of(&self, item: &str) -> Result<Option<String>, DaemonError> {
        Ok(crate::records::launch_lines(&self.store)?
            .into_iter()
            .rev()
            .find_map(|line| match line {
                crate::records::LaunchLine::End(end) if end.item == item => end.session,
                crate::records::LaunchLine::End(_) | crate::records::LaunchLine::Start(_) => None,
            }))
    }

    fn done_fact(&self, key: &str, item: &Item) -> Result<(Fact, Option<Answered>), DaemonError> {
        let step = item.front.step;
        let unit = item.front.unit;
        let stuck = Ok((Fact::Stuck { step, unit }, None));
        let Some(output) = self.read_output(item)? else {
            return stuck;
        };
        let record = self.record_of(key)?;
        // The change-request check judges the correction's recorded diff; without it, a judgment
        // of the correction cannot be told from one of the worktree.
        if comment_correction_purpose(&record.flow, step)
            == Some(CommentCorrectionPurpose::ChangeRequestCheck)
            && crate::handoff::correction_trees(&record, &self.config.repo.base_branch).is_none()
        {
            let error = "the correction's diff was not recorded, so its check had nothing to judge";
            self.event(&json!({"event": "unreadable-output", "step": step, "error": error}))?;
            return stuck;
        }
        // Only a finished judgment must name every finding: an escalation or a question is not one.
        let finished = if let StepOutput::Executor(e) = &output {
            step == Step::ReviewResponse && e.status == ExecutorStatus::Completed
        } else if let StepOutput::Document(d) = &output {
            d.question.is_none() && d.status == DocumentStatus::Completed
        } else {
            false
        };
        let mut answered = None;
        if finished && (step == Step::ReviewResponse || record.flow.correcting()) {
            match crate::handoff::answered(&record, output.dispositions()) {
                Ok(keys) => {
                    let sources = keys
                        .into_iter()
                        .map(|key| key.and_then(|k| record.outputs.get(&k).cloned()));
                    answered = Some(sources.collect());
                }
                Err(problems) => {
                    let error = problems.join(", ");
                    self.event(
                        &json!({"event": "unreadable-output", "step": step, "error": error}),
                    )?;
                    return stuck;
                }
            }
        }
        Ok((Fact::Done { step, unit, output }, answered))
    }

    /// What the daemon learns from a finished item beyond its output: an implementation's tree and
    /// summary, the task files `decompose` wrote, the tasks that own the quality run's stubs.
    fn after_done(&self, key: &str, fact: Fact) -> Result<Fact, DaemonError> {
        let Fact::Done { step, output, .. } = &fact else {
            return Ok(fact);
        };
        match (step, output) {
            (Step::Implement | Step::ReviewResponse, StepOutput::Executor(e)) => {
                let tree = self.tree_of(key);
                let task = (*step == Step::Implement)
                    .then(|| self.issue(key).ok().flatten())
                    .flatten()
                    .filter(|r| !r.flow.tasks.is_empty())
                    .map(|r| r.flow.task);
                self.update_issue(key, |r| {
                    r.summaries.extend(e.change_summary.iter().cloned());
                    // A correction's tree too, so a test review after it is given what it changed.
                    // An incomplete result keeps the change open: its retry continues the change.
                    if let Some(Change::Open { before }) = &r.change
                        && e.status == ExecutorStatus::Completed
                    {
                        // A disposition-only revision of an already reviewed tree needs no
                        // additional quality run. An interrupted attempt can leave uncommitted
                        // work, so equality with the launch tree alone is insufficient.
                        if r.flow.round.revising_judgment
                            && let (Some(before), Some(after), Some(commit)) =
                                (before, &tree, &r.last_commit)
                            && before == after
                            && git(
                                &self.worktree_of(key),
                                &["rev-parse", &format!("{commit}^{{tree}}")],
                            )
                            .is_ok_and(|t| t.trim() == after)
                        {
                            r.flow.round.revising_judgment = false;
                        }
                        r.change = Some(Change::Ended {
                            trees: before.clone().zip(tree.clone()),
                        });
                    }
                    if let Some(tree) = tree {
                        r.trees.push((task, tree));
                    }
                })?;
                Ok(fact)
            }
            // A blocked decompose, or one with a question, is the flow's to route as a document.
            (Step::Decompose, StepOutput::Document(d))
                if d.status == DocumentStatus::Completed && d.question.is_none() =>
            {
                let paths: Vec<String> = d.paths.iter().chain(d.path.iter()).cloned().collect();
                self.planned(key, &paths)
            }
            (Step::Quality, StepOutput::Quality(q)) if q.status == QualityStatus::StubDetected => {
                Ok(self.stubs(key, &q.incomplete_implementations)?)
            }
            _ => Ok(fact),
        }
    }

    /// `decompose`'s task files in dependency order, with the review units of a large first plan.
    /// A plan written after implementation started may have no task: the worktree holds its work.
    /// It is reviewed as one change, since its task files cannot describe the earlier work.
    fn planned(&self, key: &str, paths: &[String]) -> Result<Fact, DaemonError> {
        let started = implementation_started(&self.prior_runs(key)?);
        if paths.is_empty() && !started {
            self.event(&json!({"event": "task-files-unreadable", "issue": key,
                               "error": "decompose wrote no task file for a first plan"}))?;
            return Ok(Fact::Stuck {
                step: Step::Decompose,
                unit: None,
            });
        }
        let worktree = self.worktree_of(key);
        let read = |p: &String| -> Result<(String, plan::TaskMeta), String> {
            let path = worktree.join(p).display().to_string();
            let text = fs::read_to_string(&path).map_err(|e| format!("{p}: {e}"))?;
            Ok((
                path,
                plan::read_task(&text).map_err(|e| format!("{p}: {e}"))?,
            ))
        };
        let ordered = paths
            .iter()
            .map(read)
            .collect::<Result<Vec<_>, String>>()
            .and_then(|tasks| plan::order(&tasks));
        let (tasks, deps) = match ordered {
            Ok(o) => o,
            Err(e) => {
                self.event(&json!({"event": "task-files-unreadable", "issue": key, "error": e}))?;
                return Ok(Fact::Stuck {
                    step: Step::Decompose,
                    unit: None,
                });
            }
        };
        let large = self
            .issue(key)?
            .is_some_and(|r| r.flow.scale == Some(Scale::Large));
        let units = if large && !started {
            plan::review_units(&deps)
        } else {
            vec![]
        };
        let tree = self.tree_of(key);
        self.update_issue(key, |r| {
            r.units.clone_from(&units);
            r.trees = tree.map(|t| vec![(None, t)]).unwrap_or_default();
            r.change = None;
        })?;
        Ok(Fact::Planned { tasks, units })
    }

    /// The ended `implement`, test review, quality and review runs of the issue's working record,
    /// oldest first: an earlier run of the key, which ended before this one began, has none here.
    pub(crate) fn prior_runs(&self, key: &str) -> Result<Vec<PriorRun>, DaemonError> {
        let since = match self.issue(key)? {
            Some(record) => record.began()?,
            None => None,
        };
        Ok(crate::history::ended_items_of(&self.store, key, since)?
            .into_iter()
            .filter(|(_, item)| PRIOR_RUN_STEPS.contains(&item.front.step))
            .map(|(item, i)| PriorRun {
                step: i.front.step,
                item,
                status: i.front.status,
                out: i.front.out,
            })
            .collect())
    }

    /// The tasks whose recorded changes hold the files the quality run found incomplete; the last
    /// task when no recorded change does.
    fn stubs(&self, key: &str, incomplete: &[serde_json::Value]) -> Result<Fact, DaemonError> {
        let Some(record) = self.issue(key)? else {
            return Ok(Fact::Stubs { tasks: vec![] });
        };
        if record.flow.tasks.is_empty() {
            return Ok(Fact::Stubs { tasks: vec![] });
        }
        let changed = record.task_files(&self.worktree_of(key));
        let mut tasks = BTreeSet::new();
        for i in incomplete {
            let file = i.get("file").and_then(serde_json::Value::as_str);
            let owner = file.and_then(|f| {
                changed
                    .iter()
                    .rev()
                    .find(|(_, files)| files.contains(f))
                    .map(|(t, _)| *t)
            });
            tasks.insert(owner.unwrap_or(record.flow.tasks.len() - 1));
        }
        Ok(Fact::Stubs {
            tasks: tasks.into_iter().collect(),
        })
    }

    /// Whether `fact` completes a step of a pull request comment correction while the worktree is
    /// exactly the tree this run's last quality run passed. Unknown evidence is no coverage.
    fn covered_by_passing_quality(&self, record: &IssueRecord, fact: &Fact) -> bool {
        let Fact::Done { step, .. } = fact else {
            return false;
        };
        let Some(passing) = &record.passing_tree else {
            return false;
        };
        comment_correction_purpose(&record.flow, *step).is_some()
            && self.tree_of(record.key()).as_ref() == Some(passing)
    }

    /// Records the worktree's tree as the one quality last passed when `fact` is a full pass of the
    /// running quality or `merge-base` that moves the issue to `to`, its commit: the work as it
    /// stands before that commit, fixes included. A tree that cannot be read leaves none.
    fn record_passing_tree(&self, record: &mut IssueRecord, fact: &Fact, to: &Stage) {
        if let Fact::Done {
            step: step @ (Step::Quality | Step::MergeBase),
            output: StepOutput::Quality(quality),
            ..
        } = fact
            && quality.status == QualityStatus::Pass
            && record.flow.stage == Stage::running(*step)
            && matches!(to, Stage::Committing { .. })
        {
            record.passing_tree = self.tree_of(record.key());
        }
    }

    /// The worktree's tree as it stands, without committing: every file `git add -A` would take.
    fn tree_of(&self, key: &str) -> Option<String> {
        self.tree_index(key)?.tree()
    }

    /// The issue's worktree with the temporary index its trees are written through.
    fn tree_index(&self, key: &str) -> Option<TreeIndex> {
        let index = self.store.root().join(format!("trees/{key}.index"));
        fs::create_dir_all(index.parent()?).ok()?;
        Some(TreeIndex {
            worktree: self.worktree_of(key),
            index,
        })
    }

    /// An executor's launch on the issue opens its change at the worktree as placed, unless an
    /// earlier attempt's change is still open.
    pub(crate) fn open_change(&self, key: &str) -> Result<(), DaemonError> {
        let Some(record) = self.issue(key)? else {
            return Ok(()); // An item filed outside the issue flow has no change to record.
        };
        if matches!(record.change, Some(Change::Open { .. })) {
            return Ok(());
        }
        let before = self.tree_of(key);
        self.update_issue(key, |r| r.change = Some(Change::Open { before }))
            .map(drop)
    }

    /// Runs `merge`, a merge from the branch into the issue's worktree. While a change is open,
    /// what the merge brought in is moved into the change's start, so it is not listed as the
    /// change's own. When the trees around the merge or the moved start cannot be recorded, the
    /// change loses its start: the old one would list what the merge brought in.
    pub(crate) fn merged_into(
        &self,
        key: &str,
        merge: impl FnOnce() -> Result<bool, DaemonError>,
    ) -> Result<bool, DaemonError> {
        let Some(Change::Open {
            before: Some(start),
        }) = self.issue(key)?.and_then(|r| r.change)
        else {
            return merge();
        };
        let pre = self.tree_of(key);
        let merged = merge()?;
        let post = self.tree_of(key);
        let before = match (pre, post) {
            (Some(pre), Some(post)) if pre == post => return Ok(merged),
            (Some(pre), Some(post)) => self
                .tree_index(key)
                .and_then(|trees| trees.moved_start(&start, &pre, &post)),
            _ => None,
        };
        self.update_issue(key, |r| r.change = Some(Change::Open { before }))?;
        Ok(merged)
    }

    /// Commits the worktree at one of the flow's fixed points, with a message composed from the
    /// outputs that led to it: `Committed`, also when there is nothing to commit or a
    /// document waits for an open merge, `DocumentUnscoped` when a document's commit has no files
    /// to scope it to, or `CommitFailed` with what the repository said kept for the quality run
    /// that corrects it.
    fn commit(&self, key: &str, after: CommitPoint) -> Result<Fact, DaemonError> {
        let committed = Fact::Committed { after };
        let Some(record) = self.issue(key)? else {
            return Ok(committed);
        };
        let worktree = self.worktree_of(key);
        let pending = record
            .pending_commit
            .as_ref()
            .filter(|pending| pending.after == after);
        if let Some(pending) = pending
            && let Some(sha) = Self::commit_from_attempt(pending, &worktree)?
        {
            return self.finish_commit(&record, pending.after, &sha);
        }
        let merging = merge_is_open(&worktree)?;
        // Unrelated edits, including staged ones, wait for quality. A retry after quality
        // may commit the whole worktree because quality checked all of it.
        let document = after.document().filter(|_| record.flow.refused.is_none());
        let files = match document {
            None => vec![],
            // Git commits an open merge only whole, and its resolution waits for quality: the
            // document waits with it.
            Some(_) if merging => return Ok(committed),
            Some(document) => {
                let Some(files) = document_scope(&record, document, &worktree) else {
                    self.event(&json!({"event": "design-unscoped", "issue": key}))?;
                    return Ok(Fact::DocumentUnscoped);
                };
                files
            }
        };
        let scope: Vec<&str> = (!files.is_empty())
            .then_some("--")
            .into_iter()
            .chain(files.iter().map(String::as_str))
            .collect();
        let staged = git(&worktree, &[&["add", "-A"][..], &scope].concat()).and_then(|_| {
            git(
                &worktree,
                &[&["diff", "--cached", "--name-only"][..], &scope].concat(),
            )
        });
        let staged = match staged {
            Ok(staged) => staged,
            Err(e) => {
                self.update_issue(key, |r| r.pending_commit = None)?;
                self.refused(key, "commit", &e.to_string())?;
                return Ok(Fact::CommitFailed { after });
            }
        };
        // An open merge is committed even when its resolution keeps our side whole: the commit
        // records the other parent.
        if staged.is_empty() && !merging {
            // The branch head, which a merge brought in before a push may have moved past
            // the factory's last commit.
            let head = git(&worktree, &["rev-parse", "HEAD"]).ok();
            self.update_issue(key, |r| {
                r.pending_commit = None;
                r.committed(head.as_deref());
            })?;
            self.event(
                &json!({"event": "nothing-to-commit", "issue": key, "after": after.to_string()}),
            )?;
            return Ok(committed);
        }
        let account = self.github()?.viewer()?;
        let message = commit_message(&record, after);
        let before = git(&worktree, &["rev-parse", "HEAD"])?;
        let pending = record
            .pending_commit
            .as_ref()
            .filter(|pending| pending.after == after)
            .cloned()
            .unwrap_or_else(|| PendingCommit {
                after,
                reflog_action: format!(
                    "ovenspring commit {key} {} {before} {}",
                    after,
                    jiff::Timestamp::now().as_nanosecond()
                ),
            });
        self.update_issue(key, |r| r.pending_commit = Some(pending.clone()))?;
        let commit = [
            &[
                "-c",
                "core.logAllRefUpdates=true",
                "commit",
                "-q",
                "-m",
                message.as_str(),
            ][..],
            &scope,
        ]
        .concat();
        let made =
            git_as_with_reflog_action(&worktree, &account, &commit, Some(&pending.reflog_action))
                .and_then(|_| git(&worktree, &["rev-parse", "HEAD"]));
        match made {
            Ok(sha) => self.finish_commit(&record, after, &sha),
            Err(e) => {
                if let Some(sha) = Self::commit_from_attempt(&pending, &worktree)? {
                    return self.finish_commit(&record, after, &sha);
                }
                self.update_issue(key, |r| r.pending_commit = None)?;
                self.refused(key, "commit", &e.to_string())?;
                Ok(Fact::CommitFailed { after })
            }
        }
    }

    /// Publish the Git result to the issue and then to history. Only a restart between these
    /// writes needs to check whether the event already reached disk.
    fn finish_commit(
        &self,
        record: &IssueRecord,
        after: CommitPoint,
        sha: &str,
    ) -> Result<Fact, DaemonError> {
        let key = record.key();
        let point = after.to_string();
        if record.last_commit.as_deref() == Some(sha) {
            let recorded = crate::records::lines(&self.store, "events.jsonl")?
                .iter()
                .any(|line| {
                    line["event"] == "committed"
                        && line["after"] == point
                        && line["issue"] == key
                        && line["sha"] == sha
                });
            if recorded {
                return Ok(Fact::Committed { after });
            }
        } else {
            self.update_issue(key, |r| {
                r.summaries.clear();
                r.last_commit = Some(sha.to_owned());
                r.refusal = None;
                r.committed(Some(sha));
            })?;
        }
        self.event(&json!({"event": "committed", "issue": key, "after": point, "sha": sha}))?;
        Ok(Fact::Committed { after })
    }

    /// Identifies the commit made by a persisted attempt through the operation-specific reflog
    /// action written by the factory's Git command.
    fn commit_from_attempt(
        pending: &PendingCommit,
        worktree: &Path,
    ) -> Result<Option<String>, DaemonError> {
        let reflog = git(worktree, &["reflog", "--format=%H%x00%gs", "HEAD"])?;
        let prefix = format!("{}: ", pending.reflog_action);
        for entry in reflog.lines() {
            let Some((sha, subject)) = entry.split_once('\0') else {
                continue;
            };
            if !sha.is_empty() && subject.starts_with(&prefix) {
                return Ok(Some(sha.to_owned()));
            }
        }
        Ok(None)
    }

    /// Keeps what the repository said when it refused the factory's `what` (commit or push).
    pub(crate) fn refused(&self, key: &str, what: &str, error: &str) -> Result<(), DaemonError> {
        self.event(&json!({"event": format!("{what}-refused"), "issue": key, "error": error}))?;
        self.update_issue(key, |r| {
            r.refusal = Some(format!(
                "The repository refused the factory's {what}:\n{error}"
            ));
        })?;
        Ok(())
    }

    /// A finished item's output parsed for its step; `None` once the reason it could not be read
    /// is logged as an `unreadable-output` event.
    pub(crate) fn read_output(&self, item: &Item) -> Result<Option<StepOutput>, DaemonError> {
        let step = item.front.step;
        let parsed = fs::read_to_string(&item.front.out)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
            .and_then(|raw: serde_json::Value| {
                let output = StepOutput::parse(step, raw.clone())?;
                if step.is_check()
                    && output.check_result() != Some(ovenspring_core::output::CheckResult::Blocked)
                {
                    self.check_reconciliation(item, &raw)?;
                }
                self.store
                    .check_prds(item.front.issue.as_deref(), step, &output)
                    .map_err(|e| e.to_string())?;
                Ok(output)
            });
        match parsed {
            Ok(output) => Ok(Some(output)),
            Err(e) => {
                self.event(&json!({"event": "unreadable-output", "step": step, "error": e}))?;
                Ok(None)
            }
        }
    }

    /// A scoped recheck answers exactly its filed questions. Failure to answer preserves
    /// the previous judgment for recovery instead of accepting a new review as its answer.
    fn check_reconciliation(&self, item: &Item, raw: &serde_json::Value) -> Result<(), String> {
        if !item
            .body
            .lines()
            .take_while(|line| *line != "## Result")
            .any(|line| line.starts_with("prior_feedback: "))
        {
            return Ok(());
        }
        let name = item_name(Path::new(&item.front.out));
        let file = self
            .store
            .source(&format!("handoffs/{name}-prior_feedback.json"));
        let expected: serde_json::Value =
            serde_json::from_slice(&fs::read(file).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        // Cross-document sync and legacy verification carry their own conflict report schema.
        let Some(entries) = expected.as_array() else {
            return Ok(());
        };
        answers_each_filed_finding(item.front.step, entries, raw)
    }

    /// Repairs any issue missing an item its state calls for (after a restart, a failed write, or
    /// an action that could not complete), and retries pushes that did not happen.
    pub(crate) fn reconcile(&mut self) -> Result<(), DaemonError> {
        let mut present: BTreeSet<(String, Step, Option<usize>)> = BTreeSet::new();
        for path in self.store.active_items()? {
            let front = self.store.read_item(&path)?.front;
            if let Some(issue) = front.issue {
                present.insert((issue, front.step, front.unit));
            }
        }
        let held = self.issues_held_by_turns()?;
        for record in self.issues()? {
            let key = record.key().to_owned();
            let repaired = self.reconcile_issue(&record, &present, held.contains(&key));
            self.settle(&key, "filing its step, committing or pushing", repaired)?;
        }
        Ok(())
    }

    /// Carries out each release an ending saved as owed, including one a stop interrupted.
    pub(crate) fn release_owed(&mut self) -> Result<(), DaemonError> {
        for record in self.issues()? {
            if !record.release_due {
                continue;
            }
            let key = record.key();
            // The issue's launches work in its checkout, so they stop before it goes.
            // Its open decisions go too, in case the ending stopped before it superseded them:
            // none of this run's decisions may still be pending once another run can begin.
            let released = self
                .end_work(key)
                .and_then(|()| self.supersede_open_decisions(key))
                .and_then(|()| self.release_issue(key));
            self.settle(key, "releasing what it used on disk", released)?;
        }
        Ok(())
    }

    /// Defer cleanup while recovery or preview owns the checkout, or GitHub cannot confirm
    /// the merged head. Once cleanup starts, log individual failures and continue.
    fn release_issue(&self, key: &str) -> Result<(), DaemonError> {
        if self.recovery_names(key)? {
            return Ok(());
        }
        let previews = Arc::clone(&self.previews);
        let _no_preview_starts = match previews.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::WouldBlock) => return Ok(()),
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
        };
        let record = self
            .issue(key)?
            .ok_or_else(|| DaemonError::NoRecord(key.to_owned()))?;
        let merge = if record.flow.stage == Stage::Merged {
            self.read_merge(&record)?
        } else {
            None
        };
        let tip = crate::worktree::branch_tip(&self.paths.repo, key);
        let owner = ("issue", key);
        if let Err(e) = self.stop_app(key) {
            self.cleanup_error(owner, &format!("stopping its app: {e}"))?;
        }
        let apps = self.store.root().join("apps").join(key);
        if let Err(e) = self.discard(owner, &apps) {
            self.cleanup_error(owner, &format!("moving {} aside: {e}", apps.display()))?;
        }
        let committed = merge.as_ref().map(|m| m.commit.as_str()).or(tip.as_deref());
        if let Err(e) = self.keep_prototype(&record, committed) {
            self.cleanup_error(owner, &format!("keeping its prototype: {e}"))?;
        }
        let branch = match (&merge, &tip) {
            (Some(merge), Some(tip))
                if git(
                    &self.paths.repo,
                    &["merge-base", "--is-ancestor", tip, &merge.head],
                )
                .is_ok() =>
            {
                LocalBranch::Delete { tip: tip.clone() }
            }
            (Some(_), Some(_)) => {
                self.cleanup_error(
                    owner,
                    &format!(
                        "kept {}: it holds commits the merge did not include",
                        record.branch()
                    ),
                )?;
                LocalBranch::Keep
            }
            _ => LocalBranch::Keep,
        };
        self.remove_checkout(owner, key, branch)?;
        for failure in self.remove_run_files(key) {
            self.cleanup_error(owner, &failure.to_string())?;
        }
        // History first: a crash between the two leaves the working record, still due, and the
        // release runs again.
        let mut released = self.record_of(key)?;
        released.release_due = false;
        crate::records::keep_in_history(&self.store, &released)?;
        self.store.remove_record(&record_path(key))?;
        Ok(())
    }

    /// Removes the issue's snapshot, `sources/issues/<key>.md`, with the tracker images stored for
    /// it in `sources/issues/<key>/`; what is already gone counts as removed.
    pub(crate) fn remove_snapshot(&self, key: &str) -> Result<(), DaemonError> {
        let snapshot = self.store.source(&format!("issues/{key}.md"));
        let images = self.store.source(&format!("issues/{key}"));
        for (path, removed) in [
            (&snapshot, fs::remove_file(&snapshot)),
            (&images, fs::remove_dir_all(&images)),
        ] {
            match removed {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(StoreError::io(path)(e).into());
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Removes the files the factory kept to work on the issue, which a next run of its key would
    /// read: its Work Plan, its task files and its pull request comment sources. A missing file
    /// counts as removed. Returns each file that could not be removed, and each folder that could
    /// not be read, with why.
    fn remove_run_files(&self, key: &str) -> Vec<StoreError> {
        let root = self.store.root();
        let mut paths = vec![root.join("plans").join(format!("{key}.md"))];
        let mut failures = Vec::new();
        let numbered = |rest: &str| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit());
        let tasks = root.join("plans").join("tasks");
        let comments = self.store.source("comments");
        for (dir, found) in [
            (
                &tasks,
                files_named(&tasks, &format!("{key}-task-"), |_| true),
            ),
            (
                &comments,
                files_named(&comments, &format!("{key}-"), numbered),
            ),
        ] {
            match found {
                Ok(found) => paths.extend(found),
                Err(e) => failures.push(StoreError::io(dir)(e)),
            }
        }
        for path in paths {
            let removed = match (path.parent(), path.file_name()) {
                (Some(dir), Some(name)) => remove_in_own_folder(dir, name),
                _ => fs::remove_file(&path),
            };
            match removed {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    failures.push(StoreError::io(&path)(e));
                }
                _ => {}
            }
        }
        failures
    }

    /// The head GitHub merged and the commit the merge produced on the base, both fetched. `Err`
    /// only when GitHub is out of reach. When it answers but the merge cannot be read, one
    /// `cleanup-error` says so and the answer is `None`: the branch is then kept.
    fn read_merge(&self, record: &IssueRecord) -> Result<Option<Merge>, DaemonError> {
        let unreadable = |why: &str| -> Result<Option<Merge>, DaemonError> {
            self.cleanup_error(
                ("issue", record.key()),
                &format!(
                    "kept {}: could not read what the merge holds: {why}",
                    record.branch()
                ),
            )?;
            Ok(None)
        };
        // Out of reach is waited out; any other answer would not change by waiting.
        let judged = |e: DaemonError| match self.unreachable(&e) {
            Some(_) => Err(e),
            None => Ok(e.to_string()),
        };
        let Some(number) = record.flow.pr else {
            return unreadable("no pull request is recorded");
        };
        let gh = match self.github() {
            Ok(gh) => gh,
            Err(e) => return unreadable(&e.to_string()),
        };
        let pull = match gh.pull(number) {
            Ok(pull) => pull,
            Err(e) => return unreadable(&judged(e.into())?),
        };
        let Some(commit) = pull.merge_commit_sha else {
            return unreadable(&format!("pull request #{number} names no merge commit"));
        };
        let base = pull
            .base
            .unwrap_or_else(|| self.config.repo.base_branch.clone());
        // GitHub keeps the merged head under the pull request after the branch is deleted.
        if let Err(e) = crate::worktree::git_remote(
            &self.paths.repo,
            &gh.git_remote(),
            &[
                "fetch",
                "-q",
                "origin",
                &base,
                &format!("refs/pull/{number}/head"),
            ],
        ) {
            return unreadable(&judged(e.into())?);
        }
        Ok(Some(Merge {
            head: pull.head_sha,
            commit,
        }))
    }

    /// Writes the issue's prototype file, byte for byte as `commit` holds it, to
    /// `history/<sprint>/<key>.html`, which the prototype page of that sprint's run reads once the
    /// checkout is gone. With no commit, no prototype output or no such file in it, no copy is
    /// kept.
    pub(crate) fn keep_prototype(
        &self,
        record: &IssueRecord,
        commit: Option<&str>,
    ) -> Result<(), String> {
        let Some(sprint) = record.sprint.as_deref() else {
            return Err("it names no sprint to keep it in".into());
        };
        let kept = self
            .store
            .root()
            .join(crate::records::history_prototype(sprint, record.key()));
        let bytes = match (commit, crate::history::prototype_path(record)) {
            (Some(commit), Some(path)) => {
                crate::worktree::read_blob(&self.paths.repo, commit, &path)
                    .map_err(|e| e.to_string())?
            }
            _ => None,
        };
        let Some(bytes) = bytes else {
            return Ok(());
        };
        kept.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&kept, bytes))
            .map_err(|e| format!("{}: {e}", kept.display()))
    }

    /// Takes the checkout `worktrees/<checkout>` off its path and out of git's registrations, and
    /// deletes its local branch when `branch` says so. When it cannot be moved, it stays
    /// registered with all it holds, and its branch stays. Failures are logged under their owner:
    /// `("issue", key)` or `("sprint", id)`.
    pub(crate) fn remove_checkout(
        &self,
        owner: (&str, &str),
        checkout: &str,
        branch: LocalBranch,
    ) -> Result<(), DaemonError> {
        let path = self.store.worktree(checkout);
        if let Err(e) = self.discard(owner, &path) {
            return self.cleanup_error(owner, &format!("moving {} aside: {e}", path.display()));
        }
        if let Err(e) = crate::worktree::unregister(&self.paths.repo, &self.store, checkout) {
            self.cleanup_error(owner, &e.to_string())?;
        }
        match branch {
            LocalBranch::Delete { tip } => {
                if let Err(e) = crate::worktree::delete_branch(&self.paths.repo, checkout, &tip) {
                    self.cleanup_error(owner, &e.to_string())?;
                }
            }
            LocalBranch::Keep => {}
        }
        Ok(())
    }

    /// Moves the folder at `path` into `removing/` in one rename, so it leaves its path at once
    /// whatever it holds, and deletes it there on its own thread; a failed deletion comes back
    /// to the pass as a `cleanup-error` under `(field, name)`. Nothing to do when `path` is absent.
    pub(crate) fn discard(&self, (field, name): (&str, &str), path: &Path) -> std::io::Result<()> {
        let Some(folder) = path.file_name() else {
            return Ok(());
        };
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
            Ok(_) => {}
        }
        let removing = self.store.removing();
        // A new name each time, so a folder created again at `path` never meets the old files.
        let stamp = jiff::Timestamp::now().as_nanosecond();
        let mut moved = removing.join(format!("{}.{stamp}", folder.to_string_lossy()));
        let mut n = 0;
        while fs::symlink_metadata(&moved).is_ok() {
            n += 1;
            moved = removing.join(format!("{}.{stamp}.{n}", folder.to_string_lossy()));
        }
        fs::rename(path, &moved)?;
        // The run is named now: by the time the deletion fails, the record may have left
        // `issues/` or another run of the key may hold it.
        let mut owner = serde_json::Map::new();
        owner.insert(field.to_owned(), json!(name));
        crate::records::stamp_run(&self.store, &mut owner);
        self.delete_off_the_loop(owner, moved);
        Ok(())
    }

    /// `{"event":"cleanup-error", <field>: <name>, "error": ...}`.
    pub(crate) fn cleanup_error(
        &self,
        (field, name): (&str, &str),
        error: &str,
    ) -> Result<(), DaemonError> {
        self.event(&json!({"event": "cleanup-error", field: name, "error": error}))
    }

    /// Files what the issue's stage calls for and is missing, and finishes a commit or push a stop
    /// interrupted; not the commit or push of an issue whose thread has a turn under way
    /// (`held`), which the owner's message may supersede.
    fn reconcile_issue(
        &mut self,
        record: &IssueRecord,
        present: &BTreeSet<(String, Step, Option<usize>)>,
        held: bool,
    ) -> Result<(), DaemonError> {
        let key = record.key().to_owned();
        // Canceled, with the ending still to apply: `take_cancels` applies it, and nothing more
        // is filed for the issue.
        if record.canceled.is_some() && !record.flow.stage.has_ended() {
            return Ok(());
        }
        let mut resume_pending = record.resume.is_some();
        for filing in flow::calls_for(&record.flow) {
            if present.contains(&(key.clone(), filing.step, filing.unit)) {
                if resume_pending {
                    self.update_issue(&key, |current| current.resume = None)?;
                    resume_pending = false;
                }
                continue;
            }
            self.file_step(&key, &filing)?;
            resume_pending = false;
            self.event(&json!({"event": "reconciled", "issue": key, "step": filing.step}))?;
        }
        if held {
            return Ok(());
        }
        match &record.flow.stage {
            Stage::Pushing => {
                if let Some(fact) = self.push(&key)? {
                    self.apply(&key, fact)?;
                }
            }
            Stage::Committing { after } => {
                let fact = self.commit(&key, *after)?;
                self.apply(&key, fact)?;
            }
            Stage::Queued
            | Stage::Running { .. }
            | Stage::Asking { .. }
            | Stage::LeadAsking { .. }
            | Stage::Stopped { .. }
            | Stage::AwaitingRecovery { .. }
            | Stage::AwaitingApproval { .. }
            | Stage::Reviewing
            | Stage::Ci
            | Stage::WaitingBots
            | Stage::WaitingReview
            | Stage::Gate
            | Stage::HeldForOwner
            | Stage::ReadyForOwner
            | Stage::BlockedOnGitHub
            | Stage::Held
            | Stage::Merged
            | Stage::Dropped
            | Stage::Exception { .. } => {}
        }
        Ok(())
    }

    /// Stops the issue's app; each caller records a failure as what it was doing.
    pub(crate) fn stop_app(&self, key: &str) -> Result<(), crate::app::AppError> {
        let worktree = self.store.worktree(key);
        let app = crate::app::App {
            state: self.store.root(),
            issue: key,
            worktree: &worktree,
            config: &self.config.app,
        };
        app.stop().map(|_| ())
    }

    pub(crate) fn worktree_of(&self, key: &str) -> PathBuf {
        self.store.worktree(key)
    }

    /// The open issues as the tracker last reported them.
    pub fn open_issues(&self) -> &[ovenspring_integrations::tracker::TrackerIssue] {
        &self.open_issues
    }

    /// Writes `sources/<rel>` whole: the content is staged in `sources/staging/`, which no step
    /// reads, and renamed over the target, so a reader finds the old or the new content and a
    /// failed write leaves nothing beside the target.
    pub(crate) fn write_source(
        &self,
        rel: &str,
        content: impl AsRef<[u8]>,
    ) -> Result<String, DaemonError> {
        let path: &Path = &self.store.source(rel);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(StoreError::io(dir))?;
        }
        let staging = self.store.source("staging");
        fs::create_dir_all(&staging).map_err(StoreError::io(&staging))?;
        // One name: every source is written on the loop, one write at a time.
        let staged = staging.join("source");
        fs::write(&staged, content).map_err(StoreError::io(&staged))?;
        if let Err(e) = fs::rename(&staged, path) {
            let _ = fs::remove_file(&staged);
            return Err(StoreError::io(path)(e).into());
        }
        Ok(path.display().to_string())
    }
}

/// What a finished preparation item came to: its output, when its agent set it done with one
/// that parses; `None` sends the step down its failure path. The daemon acts on this alone, and
/// history reads a preparation run by it, so the two cannot disagree.
pub(crate) fn prepared(item: &Item) -> Option<PrepareOutput> {
    if item.front.status != Status::Done {
        return None;
    }
    let text = fs::read_to_string(&item.front.out).ok()?;
    PrepareOutput::parse(serde_json::from_str(&text).ok()?).ok()
}

/// A commit message for one of the flow's fixed points: what passed, and for an implementation
/// the summaries of its changes.
fn commit_message(record: &IssueRecord, after: CommitPoint) -> String {
    let key = record.key();
    let subject = match after {
        CommitPoint::PrdReview => format!("{key}: add the PRD"),
        CommitPoint::UiSpecReview => format!("{key}: add the UI Spec"),
        CommitPoint::AdrReview => format!("{key}: record the technical decisions"),
        CommitPoint::DesignSync => format!("{key}: add the design"),
        CommitPoint::FixCi => format!("{key}: make the checks pass"),
        CommitPoint::MergeBase => format!("{key}: resolve the conflict merging before the push"),
        CommitPoint::Quality | CommitPoint::Push => format!("{key}: {}", record.title),
    };
    let mut message = subject;
    if !record.summaries.is_empty() {
        message.push_str("\n\n");
        message.push_str(
            &record
                .summaries
                .iter()
                .map(|s| format!("- {s}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    message
}

/// The literal pathspecs a document's commit takes: the files its author reported, with the
/// prototype beside the UI Spec, or the Design Doc's directory, where a sync correction can edit
/// the other Design Docs. `None` when the output names no file the worktree holds.
fn document_scope(
    record: &IssueRecord,
    document: Document,
    worktree: &Path,
) -> Option<Vec<String>> {
    let is_file = |path: &String| worktree.join(path).is_file();
    let mut paths = record.document_paths(document.step());
    if paths.is_empty() || !paths.iter().all(is_file) {
        return None;
    }
    match document {
        Document::Design => {
            for path in &mut paths {
                if let Some(dir) = Path::new(path.as_str()).parent()
                    && !dir.as_os_str().is_empty()
                {
                    *path = dir.display().to_string();
                }
            }
        }
        Document::UiSpec => paths.extend(prototype_path(record).filter(is_file)),
        Document::Prd | Document::Adr | Document::WorkPlan => {}
    }
    Some(paths.iter().map(|p| format!(":(literal){p}")).collect())
}

/// The part of a request that says why its item runs again: the owner's message as they wrote
/// it. The issue's answers keep it with the thread it was said in.
fn correction_text(words: &str) -> String {
    let quoted: Vec<String> = words
        .lines()
        .map(|line| {
            if line.is_empty() {
                ">".to_owned()
            } else {
                format!("> {line}")
            }
        })
        .collect();
    format!(
        "## The owner's correction\n\nThis item runs again for what the owner wrote in Slack:\n\n{}",
        quoted.join("\n")
    )
}

/// The records an item for `step` refers to, the issue's source first.
/// An implementation item's request to carry out the task in the file at `path`: what tells
/// which task an implementation was for.
pub(crate) fn task_request(path: &str) -> String {
    format!("Carry out the task in {path}.")
}

fn refs_of(record: &IssueRecord, step: Step, issue: &str) -> Vec<String> {
    let mut refs = vec![issue.to_owned()];
    refs.extend(record.answers.iter().cloned());
    // The orchestrator's and the factory's own steps judge from the issue's records; a source
    // agent's step receives its inputs as entries of its request.
    if JUDGING.contains(&step) {
        refs.extend(record.outputs.values().cloned());
    }
    let corrects_comments = comment_correction_purpose(&record.flow, step).is_some();
    // The lead judges the whole batch, also while a check inside its correction is open.
    let leads_comments =
        step == Step::Exception && record.flow.correction == Some(flow::Correction::PrComments);
    if corrects_comments || leads_comments {
        refs.extend(record.comments_source.iter().cloned());
    }
    if step == Step::Exception {
        refs.extend(record.last_item.iter().cloned());
        refs.extend(record.recovery_log.iter().cloned());
    }
    refs
}

/// The step an escalation holds until the owner answers; none when it holds the lead's action, or
/// nothing is held.
fn held_step(record: &IssueRecord) -> Option<Step> {
    let OwnersWord::Awaited { work } = record.flow.owners_word else {
        return None;
    };
    let Stage::Exception { cause, .. } = &record.flow.stage else {
        return None;
    };
    if let Cause::SentBack { step } = cause {
        return Some(*step);
    }
    // Past the CI fix limit the cause stays the limit's, whether the failure or the lead's retry
    // was held.
    (work == Work::Change && *cause == Cause::Step { step: Step::FixCi }).then_some(Step::FixCi)
}

/// What the lead is asked while the send-back of `work` waits for the owner's answer; `failed`
/// names the failed checks a held `fix-ci` would correct.
fn escalation_request(record: &IssueRecord, work: Work, failed: &[String]) -> String {
    let what = match work {
        Work::Document(document) => format!("the {}", document.name()),
        Work::Task(task) => record.flow.tasks.get(task).map_or_else(
            || format!("task {}", task + 1),
            |planned| format!("the task in {}", planned.path),
        ),
        Work::Change => "the finished change".to_owned(),
    };
    let mut held = match held_step(record) {
        Some(step) => format!("the step `{step}`"),
        None => record
            .raw_output(Step::Exception.as_str())
            .and_then(|output| Some(format!("the lead's `{}`", output.get("action")?.as_str()?)))
            .unwrap_or_else(|| "the lead's latest action".to_owned()),
    };
    if !failed.is_empty() {
        let _ = write!(held, ", for these failed checks: {}", failed.join(", "));
    }
    format!(
        "{}: the count of send-backs of {what} is now {}. This send-back reached Escalation and was not carried out; what was held is {held}. Tell the owner where the issue stands and ask how to proceed: choose `ask`.",
        record.key(),
        record.flow.send_backs.of(work),
    )
}

/// The PRD step's request outside a correction: an issue whose scale is Large writes its PRD, and
/// every scale updates each of `updates`.
fn prd_request(key: &str, scale: Option<Scale>, updates: &[String]) -> String {
    if updates.is_empty() {
        return format!("Write the PRD of {key}.");
    }
    let update = format!(
        "these existing PRDs for what {key} changes in the behavior they state: {}.",
        updates.join(", ")
    );
    if scale == Some(Scale::Large) {
        format!("Write the PRD of {key}, and update {update}")
    } else {
        format!("Update {update}")
    }
}

/// What the lead's `exception` is asked: the failure it takes, in the words that name it.
/// `failed` names the failed checks a held `fix-ci` would correct.
fn exception_request(record: &IssueRecord, failed: &[String]) -> String {
    if let OwnersWord::Awaited { work } = record.flow.owners_word {
        return escalation_request(record, work, failed);
    }
    let key = record.key();
    let failed_recovery = if record.recovery_log.is_some() {
        " The recovery procedure the owner approved did not succeed; what it printed is in your refs."
    } else {
        ""
    };
    let cause = if let Stage::Exception { cause, .. } = &record.flow.stage {
        Some(cause)
    } else {
        None
    };
    if cause == Some(&Cause::PullClosed) {
        return format!(
            "{key}'s pull request {} was closed without being merged, by someone outside the factory. Choose the way forward.",
            record.pr_url.as_deref().unwrap_or_default()
        );
    }
    if let Some(stop) = &record.stopped {
        return format!(
            "{key} stopped: the factory's own operation, {}, failed on two passes in a row with: {}.{failed_recovery} Find the cause and choose the way forward.",
            stop.operation, stop.error
        );
    }
    let what = match cause {
        Some(Cause::DependencyLost) => {
            format!("{key} cannot start as planned: an issue it depends on was held or dropped")
        }
        Some(Cause::Push) => format!(
            "the repository refused the push of {key}'s branch, and the quality runs could not correct what it reported"
        ),
        Some(Cause::SentBack { step }) => {
            return format!(
                "The owner answered {key}'s escalation: follow the answer in your refs. `retry` runs the held step, `{step}`, with what was sent back.{failed_recovery}"
            );
        }
        Some(
            cause @ (Cause::Step { .. }
            | Cause::Unsettled { .. }
            | Cause::Operation { .. }
            | Cause::PullClosed),
        ) => {
            format!("{cause} of {key} could not go on")
        }
        None => format!("a step of {key} could not go on"),
    };
    format!("Find why {what}, and choose the way forward.{failed_recovery}")
}

/// An issue's worktree written through a temporary index, so trees are recorded without touching
/// the worktree's own index.
struct TreeIndex {
    worktree: PathBuf,
    index: PathBuf,
}

impl TreeIndex {
    /// Runs `git` against the temporary index, with `input` on its standard input: its trimmed
    /// output when it succeeds.
    fn git(&self, args: &[&str], input: &str) -> Option<String> {
        use std::io::Write as _;
        use std::process::{Command, Stdio};

        let mut child = Command::new("git")
            .args(args)
            .current_dir(&self.worktree)
            .env("GIT_INDEX_FILE", &self.index)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut stdin = child.stdin.take()?;
        stdin.write_all(input.as_bytes()).ok()?;
        drop(stdin);
        let out = child.wait_with_output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    /// Runs `write` on a fresh temporary index, which is removed afterwards.
    fn written(&self, write: impl FnOnce() -> Option<String>) -> Option<String> {
        let _ = fs::remove_file(&self.index);
        let tree = write();
        let _ = fs::remove_file(&self.index);
        tree
    }

    /// The worktree's tree: what `git add -A` takes into a copy of the worktree's own index, so a
    /// tracked path an ignore rule matches stays in the tree, as Git keeps it tracked.
    fn tree(&self) -> Option<String> {
        self.written(|| {
            let own = self
                .worktree
                .join(git(&self.worktree, &["rev-parse", "--git-path", "index"]).ok()?);
            if own.exists() {
                fs::copy(own, &self.index).ok()?;
            }
            self.git(&["add", "-A"], "")?;
            self.git(&["write-tree"], "")
        })
    }

    /// The start of a change that a merge moved from `pre` to `post` while it was open: `post`,
    /// with each path the change had already changed (between `before` and `pre`) set back to its
    /// version at `before`. What the merge brought in is then part of the start, and the change's
    /// own edits are not. `None` when Git fails.
    fn moved_start(&self, before: &str, pre: &str, post: &str) -> Option<String> {
        self.written(|| {
            self.git(&["read-tree", post], "")?;
            let changed = self.git(&["diff-tree", "-r", "--no-renames", "-z", before, pre], "")?;
            // Each entry is `:<old mode> <new mode> <old blob> <new blob> <status>` and its path;
            // the old mode is 000000 for a path the change added, which removes it.
            let fields: Vec<&str> = changed.split('\0').filter(|f| !f.is_empty()).collect();
            let mut info = String::new();
            for entry in fields.chunks(2) {
                let [meta, path] = entry else {
                    return None;
                };
                let mut meta = meta.trim_start_matches(':').split(' ');
                let (mode, _, blob) = (meta.next()?, meta.next()?, meta.next()?);
                let _ = write!(info, "{mode} {blob}\t{path}\0");
            }
            self.git(&["update-index", "-z", "--index-info"], &info)?;
            self.git(&["write-tree"], "")
        })
    }
}

/// The request of a step in the correction of the pull request's comments: the batch's judgment,
/// the once-only check of what it applied from a reviewer's change request, and the completion of
/// what that check found incomplete. `None` for any other step or correction.
fn comment_correction_request(record: &IssueRecord, step: Step) -> Option<String> {
    let key = record.key();
    match comment_correction_purpose(&record.flow, step)? {
        CommentCorrectionPurpose::ChangeRequestCheck => Some(format!(
            "Check whether the correction of {key}'s pull request comments addresses each change a reviewer requested that the executor applied, as `prior_feedback` gives them. The comments source gives the text of the review each one belongs to."
        )),
        CommentCorrectionPurpose::ChangeRequestResponse => Some(format!(
            "Complete the correction of {key}'s pull request comments where the review of the correction found it incomplete; each finding names what remains."
        )),
        CommentCorrectionPurpose::BatchJudgment => Some(format!(
            "Judge the new comments on {key}'s pull request {}, each as a finding, and correct the implementation for those you apply.",
            record.pr_url.as_deref().unwrap_or_default()
        )),
    }
}

/// Whether a recheck's output answers each of its filed `prior_feedback` entries once, and
/// nothing else: each maintained entry with its remaining condition, and each applied human
/// change request resolved or maintained.
fn answers_each_filed_finding(
    step: Step,
    entries: &[serde_json::Value],
    raw: &serde_json::Value,
) -> Result<(), String> {
    let mut expected: Vec<_> = entries.iter().collect();
    let answers = raw["prior_feedback_reconciliation"]
        .as_array()
        .ok_or("missing reconciliation for prior feedback")?;
    for answer in answers {
        let pair = (&answer["id"], &answer["prior_disposition"]);
        let index = expected
            .iter()
            .position(|entry| (&entry["id"], &entry["disposition"]) == pair)
            .ok_or("unexpected or repeated reconciliation entry")?;
        let filed = expected.swap_remove(index);
        if step == Step::CodeReview
            && filed
                .pointer("/evidence/finding/change_request")
                .is_some_and(serde_json::Value::is_string)
            && answer["prior_disposition"] == "apply"
            && answer["status"] == "withdrawn"
        {
            return Err("an applied finding must be resolved or maintained".into());
        }
        if answer["status"] == "maintained"
            && answer["evidence"]
                .as_str()
                .is_none_or(|e| e.trim().is_empty())
        {
            return Err("maintained finding has no remaining condition".into());
        }
    }
    if !expected.is_empty()
        || crate::handoff::FINDING_KEYS
            .iter()
            .any(|k| raw[*k].as_array().is_some_and(|a| !a.is_empty()))
    {
        return Err("a recheck must answer only and all of its filed findings".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ovenspring_core::flow::{
        Cause, ChangeRequestCheck, Correction, OwnersWord, PlannedTask, SendBacks, Stage, Work,
    };
    use ovenspring_core::output::Scale;
    use ovenspring_core::step::{Check, Document, Step};
    use serde_json::json;

    use super::{
        IssueRecord, TreeIndex, answers_each_filed_finding, comment_correction_request,
        document_scope, exception_request, prd_request, refs_of, remove_in_own_folder,
    };

    /// An issue the lead has for `cause`, with two send-backs of the Design Doc, three of its
    /// first task and four of its finished change.
    fn with_the_lead(cause: Cause, owners_word: OwnersWord) -> IssueRecord {
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        record.flow.stage = Stage::Exception {
            cause,
            resume: None,
        };
        record.flow.tasks = vec![PlannedTask {
            path: "plans/tasks/ACME-1-task-01.md".into(),
        }];
        record.flow.send_backs = serde_json::from_value::<SendBacks>(
            json!({"documents": {"design": 2}, "tasks": {"0": 3}, "change": 4}),
        )
        .unwrap();
        record.flow.owners_word = owners_word;
        record
    }

    #[test]
    fn a_documents_commit_takes_only_the_files_its_author_reports_that_the_worktree_holds() {
        let dir = tempfile::tempdir().unwrap();
        for path in ["docs/a[1].md", "docs/b.md", "docs/page.html", "root.md"] {
            fs::create_dir_all(dir.path().join("docs")).unwrap();
            fs::write(dir.path().join(path), "x").unwrap();
        }
        let scope = |document: Document, output: serde_json::Value| {
            let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
            for (step, output) in [
                (document.step(), output),
                (Step::Prototype, json!({"path": "docs/page.html"})),
            ] {
                let out = dir.path().join(format!("{step}.json"));
                fs::write(&out, output.to_string()).unwrap();
                record
                    .outputs
                    .insert(step.to_string(), out.display().to_string());
            }
            document_scope(&record, document, dir.path())
        };
        let paths = |paths: &[&str]| json!({"status": "completed", "paths": paths});
        let path = |path: &str| json!({"status": "completed", "path": path});
        for (document, output, expected) in [
            (
                Document::Prd,
                paths(&["docs/a[1].md", "docs/b.md"]),
                Some(vec![":(literal)docs/a[1].md", ":(literal)docs/b.md"]),
            ),
            (
                Document::UiSpec,
                path("docs/b.md"),
                Some(vec![":(literal)docs/b.md", ":(literal)docs/page.html"]),
            ),
            (
                Document::Design,
                path("docs/b.md"),
                Some(vec![":(literal)docs"]),
            ),
            (
                Document::Design,
                path("root.md"),
                Some(vec![":(literal)root.md"]),
            ),
            (Document::Adr, paths(&["docs/b.md", "docs/gone.md"]), None),
            (Document::Adr, paths(&["docs"]), None),
            (Document::Adr, paths(&["../b.md"]), None),
        ] {
            let taken = scope(document, output.clone());
            let expected = expected.map(|e| e.into_iter().map(str::to_owned).collect::<Vec<_>>());
            assert_eq!(taken, expected, "{document:?} {output}");
        }
    }

    #[test]
    fn the_request_of_a_held_step_names_the_work_its_count_and_the_step() {
        for (cause, work, named) in [
            (
                Cause::SentBack {
                    step: Step::ReviewResponse,
                },
                Work::Task(0),
                [
                    "plans/tasks/ACME-1-task-01.md is now 3",
                    "`review-response`",
                ],
            ),
            (
                Cause::Step { step: Step::FixCi },
                Work::Change,
                ["the finished change is now 4", "`fix-ci`"],
            ),
        ] {
            let record = with_the_lead(cause, OwnersWord::Awaited { work });
            let request = exception_request(&record, &[]);
            for words in named.into_iter().chain(["ACME-1", "choose `ask`"]) {
                assert!(request.contains(words), "{words}: {request}");
            }
        }
    }

    #[test]
    fn the_request_of_a_held_lead_action_names_the_action() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("exception.json");
        fs::write(&output, r#"{"action": "redesign", "note": "n"}"#).unwrap();
        for step in [Step::CodeReview, Step::FixCi] {
            let mut record = with_the_lead(
                Cause::Step { step },
                OwnersWord::Awaited {
                    work: Work::Document(Document::Design),
                },
            );
            record
                .outputs
                .insert("exception".into(), output.display().to_string());

            let request = exception_request(&record, &[]);
            assert!(request.contains("the Design Doc is now 2"), "{request}");
            assert!(request.contains("the lead's `redesign`"), "{request}");
            assert!(request.contains("choose `ask`"), "{request}");
        }
    }

    #[test]
    fn the_lead_is_given_the_comments_while_their_batch_is_open() {
        let comments = "sources/comments/ACME-1-1.md".to_owned();
        for (correction, check, given) in [
            (Some(Correction::PrComments), None, true),
            (Some(Correction::PrComments), Some(Check::TestReview), true),
            (Some(Correction::Round), None, false),
            (None, None, false),
        ] {
            let mut record = with_the_lead(
                Cause::SentBack {
                    step: Step::ReviewResponse,
                },
                OwnersWord::Awaited { work: Work::Change },
            );
            record.comments_source = Some(comments.clone());
            record.flow.correction = correction;
            record.flow.check = check;
            assert_eq!(
                refs_of(&record, Step::Exception, "issue.md").contains(&comments),
                given,
                "{correction:?} {check:?}"
            );
        }
    }

    #[test]
    fn comment_correction_refs_and_requests_follow_the_saved_step_purpose() {
        let comments = "sources/comments/ACME-1-1.md".to_owned();
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        record.comments_source = Some(comments.clone());
        record.pr_url = Some("https://github.com/acme/orders/pull/1".into());
        record.flow.correction = Some(Correction::PrComments);
        record.flow.change_request_check =
            Some(ChangeRequestCheck::Owed(["review-301".to_owned()].into()));
        record.flow.stage = Stage::running(Step::ReviewResponse);
        assert!(refs_of(&record, Step::ReviewResponse, "issues/ACME-1.md").contains(&comments));
        let batch = comment_correction_request(&record, Step::ReviewResponse).unwrap();
        assert!(batch.contains("Judge the new comments"), "{batch}");
        assert!(batch.contains("/pull/1"), "{batch}");

        record.flow.stage = Stage::running(Step::CodeReview);
        record.flow.change_request_check = Some(ChangeRequestCheck::Filed);
        assert!(refs_of(&record, Step::CodeReview, "issues/ACME-1.md").contains(&comments));
        let check = comment_correction_request(&record, Step::CodeReview).unwrap();
        assert!(check.contains("change a reviewer requested"), "{check}");

        record.flow.stage = Stage::running(Step::ReviewResponse);
        assert!(refs_of(&record, Step::ReviewResponse, "issues/ACME-1.md").contains(&comments));
        let response = comment_correction_request(&record, Step::ReviewResponse).unwrap();
        assert!(response.contains("where the review of the correction found it incomplete"));

        // The ordinary review round after the push has no comment-correction purpose.
        record.flow.correction = None;
        record.flow.change_request_check = None;
        record.flow.stage = Stage::Reviewing;
        assert!(!refs_of(&record, Step::CodeReview, "issues/ACME-1.md").contains(&comments));
        assert_eq!(comment_correction_request(&record, Step::CodeReview), None);
    }

    #[test]
    fn prd_request_text_names_every_prd_to_update() {
        let two = ["docs/prd/export-prd.md", "docs/prd/oven-spring-prd.md"].map(String::from);
        assert_eq!(
            prd_request("ACME-1", Some(Scale::Large), &two),
            "Write the PRD of ACME-1, and update these existing PRDs for what ACME-1 changes in the behavior they state: docs/prd/export-prd.md, docs/prd/oven-spring-prd.md."
        );
        assert_eq!(
            prd_request("ACME-1", Some(Scale::Medium), &two),
            "Update these existing PRDs for what ACME-1 changes in the behavior they state: docs/prd/export-prd.md, docs/prd/oven-spring-prd.md."
        );
        assert_eq!(
            prd_request("ACME-1", Some(Scale::Large), &[]),
            "Write the PRD of ACME-1."
        );
    }

    // The task folder can be swapped for a link after the daemon listed it.
    #[test]
    fn a_removal_through_a_folder_swapped_for_a_link_deletes_nothing_outside() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let name = std::ffi::OsStr::new("ACME-1-task-01.md");
        fs::write(outside.join(name), "# Task 1: Not the factory's\n").unwrap();
        let tasks = dir.path().join("tasks");
        std::os::unix::fs::symlink(&outside, &tasks).unwrap();

        assert!(remove_in_own_folder(&tasks, name).is_err());
        assert!(outside.join(name).exists());
        assert!(remove_in_own_folder(&outside, name).is_ok());
        assert!(!outside.join(name).exists());
    }

    #[test]
    fn a_code_review_can_withdraw_its_own_finding_but_must_check_an_applied_human_request() {
        let filed = [
            json!({"id": "review-301", "disposition": "apply", "evidence": {"finding": {"change_request": "review-301"}}}),
            json!({"id": "review-comment-100", "disposition": "apply"}),
        ];
        let answer = |id: &str, status: &str| json!({"id": id, "prior_disposition": "apply", "status": status, "evidence": "e"});
        let output = |answers: Vec<serde_json::Value>| json!({"status": "pass", "findings": [], "prior_feedback_reconciliation": answers});
        let withdrawn = output(vec![
            answer("review-301", "withdrawn"),
            answer("review-comment-100", "resolved"),
        ]);

        for refused in [
            json!({"status": "pass", "findings": []}),
            output(vec![answer("review-301", "resolved")]),
            withdrawn.clone(),
        ] {
            assert!(answers_each_filed_finding(Step::CodeReview, &filed, &refused).is_err());
        }
        assert_eq!(
            answers_each_filed_finding(
                Step::CodeReview,
                &filed[1..],
                &output(vec![answer("review-comment-100", "withdrawn")])
            ),
            Ok(())
        );
        assert_eq!(
            answers_each_filed_finding(Step::DesignReview, &filed, &withdrawn),
            Ok(())
        );
        let judged = output(vec![
            answer("review-301", "maintained"),
            answer("review-comment-100", "resolved"),
        ]);
        assert_eq!(
            answers_each_filed_finding(Step::CodeReview, &filed, &judged),
            Ok(())
        );
    }

    #[test]
    fn moved_start_keeps_both_attempts_and_leaves_out_what_the_merge_brought_in() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        crate::worktree::git(dir.path(), &["init", "-q", repo.to_str().unwrap()]).unwrap();
        let trees = TreeIndex {
            worktree: repo.clone(),
            index: dir.path().join("trees.index"),
        };
        for file in ["edited", "removed", "keep"] {
            fs::write(repo.join(file), "start\n").unwrap();
        }
        let before = trees.tree().unwrap();

        fs::write(repo.join("edited"), "first attempt\n").unwrap();
        fs::write(repo.join("added"), "first attempt\n").unwrap();
        fs::remove_file(repo.join("removed")).unwrap();
        let pre = trees.tree().unwrap();
        fs::write(repo.join("pushed"), "merged from the branch\n").unwrap();
        let post = trees.tree().unwrap();
        fs::write(repo.join("keep"), "second attempt\n").unwrap();
        let after = trees.tree().unwrap();

        let start = trees.moved_start(&before, &pre, &post).unwrap();
        let listed =
            crate::worktree::git(&repo, &["diff-tree", "-r", "--name-only", &start, &after])
                .unwrap();
        assert_eq!(
            listed.lines().collect::<Vec<_>>(),
            ["added", "edited", "keep", "removed"]
        );
        assert!(!trees.index.exists());
    }
    #[test]
    fn a_tracked_path_an_ignore_rule_matches_stays_in_the_worktrees_tree() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        crate::worktree::git(dir.path(), &["init", "-q", repo.to_str().unwrap()]).unwrap();
        fs::create_dir(repo.join("tests")).unwrap();
        for file in ["tests/untouched_int.rs", "tests/edited_int.rs"] {
            fs::write(repo.join(file), "start\n").unwrap();
        }
        crate::worktree::git(&repo, &["add", "-A"]).unwrap();
        let trees = TreeIndex {
            worktree: repo.clone(),
            index: dir.path().join("trees.index"),
        };
        let before = trees.tree().unwrap();

        fs::write(repo.join(".gitignore"), "tests/*_int.rs\n").unwrap();
        fs::write(repo.join("tests/edited_int.rs"), "edited\n").unwrap();
        let after = trees.tree().unwrap();

        let listed =
            crate::worktree::git(&repo, &["diff-tree", "-r", "--name-only", &before, &after])
                .unwrap();
        assert_eq!(
            listed.lines().collect::<Vec<_>>(),
            [".gitignore", "tests/edited_int.rs"]
        );
    }
}
