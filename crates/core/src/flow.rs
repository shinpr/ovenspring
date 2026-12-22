//! The issue flow: given an issue's state and one new fact, the next state and the actions the
//! daemon carries out. No I/O and no judgment: every judgment is an agent's, and arrives here as
//! the validated output of its step.
//!
//! The steps and their order are the sources' implementation workflow by Structural Scale:
//! routing that an output fixes is decided here, judgment is a lead launch.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ts_rs::TS;

use crate::config::Role;
use crate::output::{
    self, Approval, CheckResult, Decision, Disposition, DocumentStatus, ExceptionAction,
    ExecutorStatus, FindingDisposition, QualityStatus, Review, Scale, StepOutput,
};
pub use crate::step::Step;
use crate::step::{Check, Document};

/// A task file `decompose` wrote, in the order its dependencies allow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedTask {
    pub path: String,
}

/// Where an issue is. A waiting stage has no item on the board; every other stage has the items
/// `calls_for` names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "stage", rename_all = "kebab-case")]
pub enum Stage {
    Queued,
    /// The item of `step` is open or doing.
    Running {
        step: Step,
    },
    /// Waiting for the owner's answer; `step` runs again with the answer.
    Asking {
        step: Step,
    },
    /// The lead asked the owner about `cause`; it takes the cause again with the answer.
    LeadAsking {
        cause: Cause,
        resume: Option<Box<Stage>>,
    },
    /// A daemon operation stopped the issue while the lead or the owner already had `cause`, so
    /// the lead cannot take the stop: waiting for the owner to resolve it.
    Stopped {
        cause: Cause,
        resume: Option<Box<Stage>>,
    },
    /// Waiting for the owner on the lead's recovery procedure for `cause`.
    AwaitingRecovery {
        cause: Cause,
        resume: Option<Box<Stage>>,
    },
    /// Waiting for the owner to approve the PRD, the prototype or what a reviewed design adds.
    AwaitingApproval {
        of: Approve,
    },
    /// The post-implementation review round: its pending reviews run in parallel.
    Reviewing,
    /// The daemon commits the work that passed `after`; what follows waits for the commit.
    Committing {
        after: CommitPoint,
    },
    Pushing,
    Ci,
    WaitingBots,
    WaitingReview,
    Gate,
    /// The gate holds the merge until the owner approves categories for this head.
    HeldForOwner,
    /// Waiting for the owner to merge (`merge.by = owner`).
    ReadyForOwner,
    /// Everything the factory checks holds, but GitHub still stops the merge.
    BlockedOnGitHub,
    /// Held for the owner at the end of the sprint.
    Held,
    Merged,
    Dropped,
    /// The lead is finding a way past `cause`. `resume` is the state a stopped daemon operation
    /// returns to, kept while the lead or the owner has the issue.
    Exception {
        cause: Cause,
        resume: Option<Box<Stage>>,
    },
}

/// What the owner approves before the issue goes on. Serialized by the step that wrote it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Approve {
    Prd,
    Prototype,
    Design,
}

impl Approve {
    /// The step that writes what is approved, run again with the owner's reply.
    pub fn step(self) -> Step {
        match self {
            Approve::Prd => Step::Prd,
            Approve::Prototype => Step::Prototype,
            Approve::Design => Step::Design,
        }
    }
}

/// Where a commit falls in the flow: after the work that passed a document's checks or a quality
/// run, or before a push the repository refused, once the quality run has corrected what it
/// reported. Serialized by the name of the step whose work passed, or `push`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommitPoint {
    PrdReview,
    UiSpecReview,
    AdrReview,
    DesignSync,
    Quality,
    FixCi,
    MergeBase,
    Push,
}

impl CommitPoint {
    /// The step whose work passed; none for a push.
    pub fn step(self) -> Option<Step> {
        match self {
            CommitPoint::PrdReview => Some(Step::PrdReview),
            CommitPoint::UiSpecReview => Some(Step::UiSpecReview),
            CommitPoint::AdrReview => Some(Step::AdrReview),
            CommitPoint::DesignSync => Some(Step::DesignSync),
            CommitPoint::Quality => Some(Step::Quality),
            CommitPoint::FixCi => Some(Step::FixCi),
            CommitPoint::MergeBase => Some(Step::MergeBase),
            CommitPoint::Push => None,
        }
    }

    /// The document whose passed check the commit follows; none for work `quality` checks.
    pub fn document(self) -> Option<Document> {
        self.step().and_then(Step::check).and_then(Check::document)
    }

    fn after_quality(step: Step) -> Option<CommitPoint> {
        match step {
            Step::Quality => Some(CommitPoint::Quality),
            Step::FixCi => Some(CommitPoint::FixCi),
            Step::MergeBase => Some(CommitPoint::MergeBase),
            Step::Requirements
            | Step::Prd
            | Step::PrdReview
            | Step::CodebaseAnalysis
            | Step::ScopeCheck
            | Step::Prototype
            | Step::UiAnalysis
            | Step::UiSpec
            | Step::UiSpecReview
            | Step::Adr
            | Step::AdrReview
            | Step::Design
            | Step::DesignVerify
            | Step::DesignReview
            | Step::DesignSync
            | Step::TestDesign
            | Step::WorkPlan
            | Step::PlanReview
            | Step::Decompose
            | Step::Implement
            | Step::TestReview
            | Step::CodeReview
            | Step::SecurityReview
            | Step::ScopeReview
            | Step::RerunCheck
            | Step::ReviewResponse
            | Step::Exception
            | Step::SprintPlan
            | Step::Facts
            | Step::SprintReview
            | Step::AgreementsCheck
            | Step::Conversation
            | Step::RunCommands => None,
        }
    }
}

impl fmt::Display for CommitPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CommitPoint::PrdReview => "prd-review",
            CommitPoint::UiSpecReview => "ui-spec-review",
            CommitPoint::AdrReview => "adr-review",
            CommitPoint::DesignSync => "design-sync",
            CommitPoint::Quality => "quality",
            CommitPoint::FixCi => "fix-ci",
            CommitPoint::MergeBase => "merge-base",
            CommitPoint::Push => "push",
        })
    }
}

/// What the lead's `exception` finds a way past.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "cause", rename_all = "kebab-case")]
pub enum Cause {
    /// A step could not finish.
    Step { step: Step },
    /// Reviews still had findings when their loop ended: an applied finding maintained twice, or
    /// the owner's round limit.
    Unsettled { step: Step },
    /// Sending work back to `step` reached Escalation, so the step was held.
    SentBack { step: Step },
    /// An issue this one depends on was held or dropped.
    DependencyLost,
    /// Someone closed the pull request without merging it.
    PullClosed,
    /// The repository refused the push, and the quality runs could not correct it.
    Push,
    /// A daemon operation failed on two passes in a row; the issue returns to the state it
    /// stopped in.
    Operation { operation: String },
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cause::Step { step } | Cause::Unsettled { step } | Cause::SentBack { step } => {
                step.fmt(f)
            }
            Cause::DependencyLost => f.write_str("an issue it depends on"),
            Cause::PullClosed => f.write_str("its pull request"),
            Cause::Push => f.write_str("the push"),
            Cause::Operation { operation } => f.write_str(operation),
        }
    }
}

impl Stage {
    pub fn running(step: Step) -> Stage {
        Stage::Running { step }
    }

    /// What the lead or the owner has the issue for, with the state a stopped daemon operation
    /// returns to; none in every other stage.
    fn problem(&self) -> Option<(&Cause, Option<&Stage>)> {
        match self {
            Stage::Exception { cause, resume }
            | Stage::LeadAsking { cause, resume }
            | Stage::Stopped { cause, resume }
            | Stage::AwaitingRecovery { cause, resume } => Some((cause, resume.as_deref())),
            Stage::Queued
            | Stage::Running { .. }
            | Stage::Asking { .. }
            | Stage::AwaitingApproval { .. }
            | Stage::Reviewing
            | Stage::Committing { .. }
            | Stage::Pushing
            | Stage::Ci
            | Stage::WaitingBots
            | Stage::WaitingReview
            | Stage::Gate
            | Stage::BlockedOnGitHub
            | Stage::HeldForOwner
            | Stage::ReadyForOwner
            | Stage::Held
            | Stage::Merged
            | Stage::Dropped => None,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.has_ended() || *self == Stage::Held
    }

    /// The issue's work is over and does not resume: unlike `Held`, nothing it used is needed again.
    pub fn has_ended(&self) -> bool {
        matches!(self, Stage::Merged | Stage::Dropped)
    }

    /// Whether the owner's words can send the issue back to earlier work ([`Fact::OwnerRevised`]):
    /// its work is under way or waits, and neither the lead nor the owner has it for another
    /// cause. An issue that has not started or is finished has nothing to revise.
    pub fn is_revisable(&self) -> bool {
        match self {
            Stage::Running { .. }
            | Stage::Asking { .. }
            | Stage::AwaitingApproval { .. }
            | Stage::Reviewing
            | Stage::Committing { .. }
            | Stage::Pushing
            | Stage::Ci
            | Stage::WaitingBots
            | Stage::WaitingReview
            | Stage::Gate
            | Stage::BlockedOnGitHub
            | Stage::HeldForOwner
            | Stage::ReadyForOwner => true,
            Stage::Queued
            | Stage::Exception { .. }
            | Stage::LeadAsking { .. }
            | Stage::Stopped { .. }
            | Stage::AwaitingRecovery { .. }
            | Stage::Held
            | Stage::Merged
            | Stage::Dropped => false,
        }
    }
}

/// The correction raised after the build: it decides what follows its quality run, and is kept
/// while a check inside it corrects its own findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Correction {
    /// The post-implementation review round: its reviews recheck the correction.
    Round,
    /// Accepted pull request comments: the correction is pushed and the comments answered.
    PrComments,
}

/// The once-only review of a pull request comment correction that applies a change a person
/// requested in a Request changes review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChangeRequestCheck {
    /// The batch holds these change-request findings: applying one files the check.
    Owed(BTreeSet<String>),
    /// The check is filed: what follows it goes to the quality run, without another check.
    Filed,
}

/// Comments accepted from the pull request as one batch to judge.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewComments {
    /// The finding ids of the batch's comments that belong to a person's Request changes review.
    pub change_requests: BTreeSet<String>,
    /// The batch holds a configured bot's comment, so it counts as a review that sends work back.
    pub from_bot: bool,
}

/// A piece of work whose send-backs are counted together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Work {
    Document(Document),
    /// A planned task (index into `tasks`).
    Task(usize),
    /// The finished change, its CI fixes included.
    Change,
}

/// How many times each piece of work was sent back since the last answer to an escalation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SendBacks {
    documents: BTreeMap<Document, u32>,
    tasks: BTreeMap<usize, u32>,
    change: u32,
}

impl SendBacks {
    pub fn of(&self, work: Work) -> u32 {
        match work {
            Work::Document(document) => self.documents.get(&document).copied().unwrap_or(0),
            Work::Task(task) => self.tasks.get(&task).copied().unwrap_or(0),
            Work::Change => self.change,
        }
    }

    /// Adds one to the work's count and returns the new count.
    fn add(&mut self, work: Work) -> u32 {
        let count = match work {
            Work::Document(document) => self.documents.entry(document).or_default(),
            Work::Task(task) => self.tasks.entry(task).or_default(),
            Work::Change => &mut self.change,
        };
        *count += 1;
        *count
    }
}

/// The owner's part in what the lead does next. `None` in every stage in which neither the lead
/// nor the owner has the issue for a cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum OwnersWord {
    /// The lead's send-backs are counted.
    #[default]
    None,
    /// This work's send-back is held until the owner answers.
    Awaited { work: Work },
    /// The owner answered: what the lead does next is not counted.
    Given,
}

/// Whose findings the step under way receives: the open check's, or else the outer correction's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corrected {
    Check(Check),
    Round,
    PrComments,
}

/// The post-implementation review round.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Round {
    /// The round's number: 1, then one more for each recheck after a correction.
    pub number: u32,
    /// Reviews filed and not yet ended.
    pub pending: BTreeSet<Review>,
    /// Code reviews waiting for one of the three parallel places.
    pub queued: Vec<Review>,
    /// Whether `rerun-check` is filed and not yet ended.
    pub rerun_check: bool,
    /// Reviews that ended with new findings.
    pub findings: BTreeSet<Review>,
    /// Reviews whose correction re-review maintained an applied finding.
    pub maintained: BTreeSet<Review>,
    /// Reviews whose last result passed; retained unless `rerun-check` names them.
    pub passed: BTreeSet<Review>,
    /// Reviews that own a finding under correction: they recheck after it.
    pub correcting: BTreeSet<Review>,
    /// Replacing a review judgment can undo changes even when every new disposition is decline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub revising_judgment: bool,
    /// Finish an author handoff already scheduled by a pre-upgrade review round.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub author_follows: bool,
    /// A step of the round that could not finish: a review, or `rerun-check`.
    pub stuck: Option<Step>,
    /// Consecutive corrections whose applied finding a re-review maintained.
    #[serde(default)]
    pub kept: u32,
}

/// Keep the route an issue entered across upgrades, retries and owner replies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum UiOrder {
    #[default]
    PrototypeFirst,
    AnalysisFirst,
}

/// The documents an issue's scope calls for, beyond the Design Doc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Documents {
    /// The scope check found a UI Spec applies.
    pub ui_spec: bool,
    #[serde(default)]
    ui_order: UiOrder,
    /// The scope check found decision points the owner answered, for an ADR batch.
    pub adr: bool,
    /// The owner approved this issue's PRD.
    pub prd_approved: bool,
}

/// What the daemon keeps about an issue between facts. Reading it also accepts the correction
/// fields earlier versions wrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct IssueState {
    pub key: String,
    pub stage: Stage,
    pub scale: Option<Scale>,
    pub documents: Documents,
    pub approvals: Vec<Approval>,
    pub tasks: Vec<PlannedTask>,
    /// The task being implemented (index into `tasks`).
    pub task: usize,
    /// Tasks the quality run found incomplete, to implement again before it reruns.
    pub redo: Vec<usize>,
    /// Implementing `redo`: the quality run follows the last of them.
    pub redoing: bool,
    /// Number of post-implementation review units (1 unless a large change is split).
    pub units: usize,
    /// The correction raised after the build, kept while a check inside it corrects its own
    /// findings; it decides what follows its quality run.
    pub correction: Option<Correction>,
    /// The comment correction's change-request check; set only under `Correction::PrComments`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_request_check: Option<ChangeRequestCheck>,
    /// The check whose findings are being corrected (a document check or `test-review`).
    pub check: Option<Check>,
    /// Consecutive corrections of `check` whose applied finding its re-review maintained.
    pub attempts: u32,
    /// A refused commit or push being corrected: the commit point it returns to, and how many
    /// quality runs it has had.
    pub refused: Option<(CommitPoint, u32)>,
    /// Survives starting over from requirements or design, unlike the review round.
    #[serde(default)]
    pub scope_reviewed: bool,
    pub round: Round,
    pub review_round: u32,
    pub fix_ci_round: u32,
    pub pr: Option<u64>,
    /// The next push brings in the pull request's target: the gate returned the issue for
    /// GitHub's conflict or out-of-date answer, or a push that brought a base in conflicted.
    /// Cleared by the next successful push.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub base_due: bool,
    #[serde(default)]
    pub send_backs: SendBacks,
    #[serde(default)]
    pub owners_word: OwnersWord,
}

/// Whose findings an earlier version's correction belonged to. A document check's and a test
/// review's are the open `check`.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SavedOrigin {
    Document,
    TestReview,
    Round,
    PrComments,
}

/// What followed an earlier version's converged test review.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SavedAfter {
    NextTask,
    /// The quality run of a whole correction.
    Correction(SavedOrigin),
    /// The round's rechecks, once its corrected Design Doc passed its own checks.
    ReturnToRound,
}

impl SavedOrigin {
    fn correction(&self) -> Option<Correction> {
        match self {
            SavedOrigin::Round => Some(Correction::Round),
            SavedOrigin::PrComments => Some(Correction::PrComments),
            SavedOrigin::Document | SavedOrigin::TestReview => None,
        }
    }
}

impl Serialize for IssueState {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // The derived form, generated by `remote = "Self"`.
        IssueState::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for IssueState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<IssueState, D::Error> {
        let mut fields = serde_json::Map::deserialize(deserializer)?;
        let mut legacy = |key: &str| fields.remove(key).unwrap_or_default();
        let (origin, after) = (legacy("origin"), legacy("after"));
        let read = |e: serde_json::Error| D::Error::custom(e);
        let origin: Option<SavedOrigin> = serde_json::from_value(origin).map_err(read)?;
        let after: Option<SavedAfter> = serde_json::from_value(after).map_err(read)?;
        let mut state = IssueState::deserialize(serde_json::Value::Object(fields)).map_err(read)?;
        let after = match after {
            Some(SavedAfter::Correction(origin)) => origin.correction(),
            Some(SavedAfter::ReturnToRound) => Some(Correction::Round),
            Some(SavedAfter::NextTask) | None => None,
        };
        state.correction = after
            .or_else(|| origin.as_ref().and_then(SavedOrigin::correction))
            .or(state.correction);
        Ok(state)
    }
}

impl IssueState {
    /// The reviewed change is being judged, checked before its commit, or has reached delivery.
    /// A correction cannot retire another task, a new comment batch, or an unfinished review.
    pub fn can_revise_round_judgment(&self) -> bool {
        match self.corrected() {
            Some(Corrected::Round) => {
                !self.redoing
                    && matches!(
                        self.stage,
                        Stage::Running {
                            step: Step::Quality | Step::ReviewResponse
                        } | Stage::Committing {
                            after: CommitPoint::Quality
                        }
                    )
            }
            None => matches!(
                self.stage,
                Stage::Pushing
                    | Stage::Ci
                    | Stage::WaitingBots
                    | Stage::WaitingReview
                    | Stage::Gate
                    | Stage::HeldForOwner
                    | Stage::ReadyForOwner
            ),
            _ => false,
        }
    }

    /// Whether the once-only review of a PR comment correction has been filed.
    pub fn change_request_check_filed(&self) -> bool {
        self.change_request_check == Some(ChangeRequestCheck::Filed)
    }

    /// An author runs again for applied findings, or a check rechecks after a correction.
    pub fn correcting(&self) -> bool {
        self.check.is_some() || self.correction.is_some()
    }

    /// Whose findings the step under way receives: the open check's first, then the outer
    /// correction's.
    pub fn corrected(&self) -> Option<Corrected> {
        match (self.check, self.correction) {
            (Some(check), _) => Some(Corrected::Check(check)),
            (None, Some(Correction::Round)) => Some(Corrected::Round),
            (None, Some(Correction::PrComments)) => Some(Corrected::PrComments),
            (None, None) => None,
        }
    }

    /// The planned task a test review checks: the current one, unless the review covers a whole
    /// correction (only an earlier version filed those, outside any redone task).
    pub fn test_review_task(&self) -> Option<usize> {
        let one_task = self.correction.is_none() || self.redoing;
        self.tasks
            .get(self.task)
            .filter(|_| one_task)
            .map(|_| self.task)
    }

    pub fn new(key: &str) -> IssueState {
        IssueState {
            key: key.into(),
            stage: Stage::Queued,
            scale: None,
            documents: Documents::default(),
            approvals: vec![],
            tasks: vec![],
            task: 0,
            redo: vec![],
            redoing: false,
            units: 1,
            correction: None,
            change_request_check: None,
            check: None,
            attempts: 0,
            refused: None,
            scope_reviewed: false,
            round: Round::default(),
            review_round: 0,
            fix_ci_round: 0,
            pr: None,
            base_due: false,
            send_backs: SendBacks::default(),
            owners_word: OwnersWord::None,
        }
    }

    /// The state a stopped daemon operation returns to, while the lead or the owner has the issue.
    pub fn resume(&self) -> Option<&Stage> {
        self.stage.problem().and_then(|(_, resume)| resume)
    }
}

/// Something that happened to an issue.
#[derive(Debug, Clone, PartialEq)]
pub enum Fact {
    /// Every issue this one depends on is merged.
    DependenciesMerged,
    /// An issue this one depends on was held or dropped.
    DependencyLost {
        dependency: String,
    },
    /// A step's item ended `done` with this validated output; `unit` names a code review's unit.
    Done {
        step: Step,
        unit: Option<usize>,
        output: StepOutput,
    },
    /// `decompose` is done: its task files in dependency order and the review units the daemon
    /// built from their `Dependencies` (each unit lists task indexes; empty for one unit).
    Planned {
        tasks: Vec<PlannedTask>,
        units: Vec<Vec<usize>>,
    },
    /// The quality run found incomplete implementation owned by these tasks (empty for the
    /// direct scope).
    Stubs {
        tasks: Vec<usize>,
    },
    /// A design-phase step's preparation turn ended: `asks` when its message asks the owner
    /// something the work needs answered; otherwise its work turn follows at once.
    Prepared {
        step: Step,
        asks: bool,
    },
    /// A step's item ended `blocked`, or its process died twice.
    Stuck {
        step: Step,
        unit: Option<usize>,
    },
    /// The owner answered the question or approved the request this issue waits on.
    OwnerAnswered,
    /// The owner replied to the PRD, design or prototype they were asked to approve, instead of
    /// approving it.
    OwnerReplied,
    /// The owner held the merge the gate asked them to approve, for the sprint review.
    OwnerHeld,
    /// The owner's words need earlier work of the issue revised: `author`, the step that wrote it
    /// (a document's, or a small issue's implementation), starts over, and what follows it runs
    /// again through the ordinary checks and the merge gate.
    OwnerRevised {
        author: Step,
    },
    /// The owner corrected the executor's judgment of these reviews' findings.
    ReviseJudgment {
        reviews: BTreeSet<Review>,
    },
    /// A sprint the owner approved takes the held issue up again.
    TakenUp,
    /// The factory pushed the issue branch at this commit (and opened or updated the pull request).
    Pushed,
    ChecksPassed,
    ChecksFailed,
    /// The wait for review bots ended, with the comments it accepted.
    BotWaitEnded {
        comments: Option<NewComments>,
    },
    /// New accepted comments arrived on the pull request.
    CommentsArrived(NewComments),
    /// Why the gate does not merge the current head (see `gate`).
    Gate(crate::gate::Wait),
    /// The pull request is merged: the daemon merged it, or GitHub reports it merged.
    MergedOnGitHub,
    /// The daemon committed the work that passed `after`, or found nothing to commit.
    Committed {
        after: CommitPoint,
    },
    /// The repository refused the commit of the work that passed `after` (a hook, most often).
    CommitFailed {
        after: CommitPoint,
    },
    /// A document's commit found no files to scope it to: the author's output it rereads is
    /// unreadable, or names no file inside the repository. Nothing was staged.
    DocumentUnscoped,
    /// The push reached `origin` and was refused (a hook, or the remote).
    PushRefused,
    /// Bringing the branch's current head, and the base when one was due, into the worktree before
    /// a push conflicted.
    PushConflict {
        /// A base was among what conflicted, so the resolution brings it in too.
        base: bool,
    },
    /// Someone closed the pull request without merging it.
    PullClosed,
    /// The same daemon operation failed for this issue on two passes in a row.
    Stopped {
        operation: String,
    },
    /// What stopped the issue was cleared (the owner resolved it, a recovery ran, the daemon
    /// restarted): it returns to the state it stopped in.
    Resume,
    /// The recovery procedure the owner approved exited with an error.
    RecoveryFailed,
    /// The owner canceled the issue: whatever it was doing, it ends here.
    Canceled,
}

impl Fact {
    /// Stable spelling used to find plan installations in recorded history.
    pub const PLANNED_NAME: &'static str = "Planned";

    /// The event-log name, retained across changes to the Rust representation.
    pub fn name(&self) -> &'static str {
        match self {
            Self::DependenciesMerged => "DependenciesMerged",
            Self::DependencyLost { .. } => "DependencyLost",
            Self::Done { .. } => "Done",
            Self::Planned { .. } => Self::PLANNED_NAME,
            Self::Stubs { .. } => "Stubs",
            Self::Prepared { .. } => "Prepared",
            Self::Stuck { .. } => "Stuck",
            Self::OwnerAnswered => "OwnerAnswered",
            Self::OwnerReplied => "OwnerReplied",
            Self::OwnerHeld => "OwnerHeld",
            Self::ReviseJudgment { .. } => "ReviseJudgment",
            Self::OwnerRevised { .. } => "OwnerRevised",
            Self::TakenUp => "TakenUp",
            Self::Pushed => "Pushed",
            Self::ChecksPassed => "ChecksPassed",
            Self::ChecksFailed => "ChecksFailed",
            Self::BotWaitEnded { .. } => "BotWaitEnded",
            Self::CommentsArrived(..) => "CommentsArrived",
            Self::Gate(..) => "Gate",
            Self::MergedOnGitHub => "MergedOnGitHub",
            Self::Committed { .. } => "Committed",
            Self::CommitFailed { .. } => "CommitFailed",
            Self::DocumentUnscoped => "DocumentUnscoped",
            Self::PushRefused => "PushRefused",
            Self::PushConflict { .. } => "PushConflict",
            Self::PullClosed => "PullClosed",
            Self::Stopped { .. } => "Stopped",
            Self::Resume => "Resume",
            Self::RecoveryFailed => "RecoveryFailed",
            Self::Canceled => "Canceled",
        }
    }
}

/// An item the daemon files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filing {
    pub step: Step,
    pub role: Role,
    /// The check's round, for a review or verification (a recheck is round 2 and later).
    pub round: Option<u32>,
    /// A code review's unit.
    pub unit: Option<usize>,
    /// The task file `implement` carries out; `None` for the direct scope.
    pub task: Option<usize>,
}

/// What the daemon does next.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    File(Filing),
    /// Commit the worktree: the work before it passed its review or quality check. `after` names
    /// that step.
    Commit {
        after: CommitPoint,
    },
    Push,
    /// Put this question to the owner and wait (the lead's output carries the text).
    AskOwner,
    /// Ask the owner to approve the PRD, the prototype, what the design adds, or a held merge.
    RequestApproval,
    WaitForBots,
    /// Reply in the threads of comments judged without applying any. A push answers a batch that
    /// applied some, once it carries the commit that applied them.
    AnswerComments,
    RunGate,
    /// Tell the owner the pull request is ready to merge.
    NotifyReadyForOwner,
    /// Comment the lead's evidence on the tracker issue and close it.
    CloseOnTracker,
    /// Close the issue's pull request, when it has one; its branch stays.
    ClosePull,
    /// Assign the issue to the factory's account and mark it started on the tracker.
    StartOnTracker,
    /// Wake the issues that depend on this one.
    NotifyDependents,
    /// The issue stopped and the lead cannot take it: tell the owner what stopped it.
    ReportStopped,
    /// Ask the owner to approve the lead's recovery procedure.
    RequestRecovery,
    /// Record that review round `number` completed: its findings go to correction, or it
    /// converged.
    RecordReviewRound {
        number: u32,
    },
}

/// The limits that change the flow; `None` means no limit (the default).
#[derive(Debug, Clone, Copy, Default)]
pub struct Limits {
    pub review_rounds: Option<u32>,
    pub fix_ci_rounds: Option<u32>,
    /// The number of send-backs at which the same work is escalated to the owner.
    pub escalation: Option<u32>,
}

/// What an item's end is judged with besides the state: the owner's limits, and whether the worktree
/// is the tree the last passing quality run of this issue run passed (`covered`).
#[derive(Debug, Clone, Copy)]
struct Given {
    limits: Limits,
    covered: bool,
}

/// Code reviews of one issue that run at once (Post-Implementation Review Units).
const PARALLEL_CODE_REVIEWS: usize = 3;

/// The item `step` runs as in this state: its check round and task.
pub fn filing(s: &IssueState, step: Step, unit: Option<usize>) -> Filing {
    let task = if step == Step::Implement {
        s.tasks.get(s.task).map(|_| s.task)
    } else if step == Step::TestReview {
        s.test_review_task()
    } else {
        None
    };
    Filing {
        step,
        role: step.role(),
        round: if matches!(
            step,
            Step::CodeReview | Step::SecurityReview | Step::ScopeReview
        ) {
            Some(s.round.number.max(1))
        } else {
            step.is_check().then_some(s.review_round.max(1))
        },
        unit,
        task,
    }
}

/// The items an issue in this state must have open or doing: what the daemon files again when one
/// is missing.
pub fn calls_for(s: &IssueState) -> Vec<Filing> {
    match &s.stage {
        Stage::Running { step } => vec![filing(s, *step, None)],
        Stage::Exception { .. } => vec![filing(s, Step::Exception, None)],
        Stage::Reviewing => {
            let mut items: Vec<Filing> = s
                .round
                .pending
                .iter()
                .map(|r| filing(s, r.step(), r.unit()))
                .collect();
            if s.round.rerun_check {
                items.push(filing(s, Step::RerunCheck, None));
            }
            items
        }
        Stage::Queued
        | Stage::Asking { .. }
        | Stage::LeadAsking { .. }
        | Stage::Stopped { .. }
        | Stage::AwaitingRecovery { .. }
        | Stage::AwaitingApproval { .. }
        | Stage::Committing { .. }
        | Stage::Pushing
        | Stage::Ci
        | Stage::WaitingBots
        | Stage::WaitingReview
        | Stage::Gate
        | Stage::BlockedOnGitHub
        | Stage::HeldForOwner
        | Stage::ReadyForOwner
        | Stage::Held
        | Stage::Merged
        | Stage::Dropped => vec![],
    }
}

fn run(s: &mut IssueState, step: Step) -> Vec<Action> {
    s.stage = Stage::running(step);
    vec![Action::File(filing(s, step, None))]
}

/// The piece of work `step` is part of; none for a step that is not an issue's own work.
fn work_of(s: &IssueState, step: Step) -> Option<Work> {
    let task = || {
        s.tasks
            .get(s.task)
            .map_or(Work::Change, |_| Work::Task(s.task))
    };
    Some(match step {
        Step::Requirements | Step::Prd | Step::PrdReview => Work::Document(Document::Prd),
        Step::Prototype | Step::UiAnalysis | Step::UiSpec | Step::UiSpecReview => {
            Work::Document(Document::UiSpec)
        }
        Step::Adr | Step::AdrReview => Work::Document(Document::Adr),
        Step::CodebaseAnalysis
        | Step::ScopeCheck
        | Step::Design
        | Step::DesignVerify
        | Step::DesignReview
        | Step::DesignSync => Work::Document(Document::Design),
        Step::TestDesign | Step::WorkPlan | Step::PlanReview | Step::Decompose => {
            Work::Document(Document::WorkPlan)
        }
        Step::Implement | Step::TestReview => task(),
        Step::ReviewResponse if s.check == Some(Check::TestReview) => task(),
        Step::ReviewResponse
        | Step::CodeReview
        | Step::SecurityReview
        | Step::ScopeReview
        | Step::RerunCheck
        | Step::Quality
        | Step::FixCi
        | Step::MergeBase => Work::Change,
        Step::Exception
        | Step::SprintPlan
        | Step::Facts
        | Step::SprintReview
        | Step::AgreementsCheck
        | Step::Conversation
        | Step::RunCommands => return None,
    })
}

/// Adds a send-back to the work's count. When it reaches Escalation, the owner's answer is
/// awaited.
fn reaches_escalation(s: &mut IssueState, work: Work, limits: Limits) -> bool {
    let count = s.send_backs.add(work);
    let reached = limits.escalation.is_some_and(|n| count >= n);
    if reached {
        s.owners_word = OwnersWord::Awaited { work };
    }
    reached
}

/// Sends work back to `step`, or holds it for the owner.
fn send_back(s: &mut IssueState, step: Step, limits: Limits) -> Vec<Action> {
    if work_of(s, step).is_some_and(|work| reaches_escalation(s, work, limits)) {
        return exception(s, Cause::SentBack { step });
    }
    run(s, step)
}

fn exception(s: &mut IssueState, cause: Cause) -> Vec<Action> {
    to_lead(s, cause, None)
}

fn to_lead(s: &mut IssueState, cause: Cause, resume: Option<Box<Stage>>) -> Vec<Action> {
    s.stage = Stage::Exception { cause, resume };
    vec![Action::File(filing(s, Step::Exception, None))]
}

/// The lead finds the cause of what `step` could not finish.
fn step_failed(s: &mut IssueState, step: Step) -> Vec<Action> {
    exception(s, Cause::Step { step })
}

/// A daemon operation stopped the issue: the lead takes it, with the state kept to return to. When
/// the lead or the owner already has the issue, the owner is told instead and the issue waits for
/// them.
fn stopped(s: &mut IssueState, operation: &str) -> Vec<Action> {
    let operation = Cause::Operation {
        operation: operation.into(),
    };
    let (cause, resume) = match s.stage.clone() {
        Stage::Exception { cause, resume }
        | Stage::LeadAsking { cause, resume }
        | Stage::AwaitingRecovery { cause, resume } => (cause, resume),
        Stage::Stopped { .. } => return vec![Action::ReportStopped],
        // The step's own question waits on the owner: the stop goes to them with it.
        asking @ Stage::Asking { .. } => (operation, Some(Box::new(asking))),
        stage @ (Stage::Queued
        | Stage::Running { .. }
        | Stage::AwaitingApproval { .. }
        | Stage::Reviewing
        | Stage::Committing { .. }
        | Stage::Pushing
        | Stage::Ci
        | Stage::WaitingBots
        | Stage::WaitingReview
        | Stage::Gate
        | Stage::BlockedOnGitHub
        | Stage::HeldForOwner
        | Stage::ReadyForOwner
        | Stage::Held
        | Stage::Merged
        | Stage::Dropped) => return to_lead(s, operation, Some(Box::new(stage))),
    };
    s.stage = Stage::Stopped { cause, resume };
    vec![Action::ReportStopped]
}

/// What stopped the issue was cleared. A stopped daemon operation returns to the state it stopped
/// in; a recovered failure runs again, as `retry` would run it; a stop the owner resolved returns
/// the failure to the lead.
fn resume(s: &mut IssueState) -> Vec<Action> {
    if let Some(stage) = s.resume().cloned() {
        return return_to(s, stage);
    }
    match s.stage.clone() {
        Stage::AwaitingRecovery { cause, .. } => {
            s.stage = Stage::Exception {
                cause,
                resume: None,
            };
            carry_out(s, ExceptionAction::Retry)
        }
        Stage::Stopped { cause, .. } => exception(s, cause),
        Stage::Queued
        | Stage::Running { .. }
        | Stage::Asking { .. }
        | Stage::LeadAsking { .. }
        | Stage::AwaitingApproval { .. }
        | Stage::Reviewing
        | Stage::Committing { .. }
        | Stage::Pushing
        | Stage::Ci
        | Stage::WaitingBots
        | Stage::WaitingReview
        | Stage::Gate
        | Stage::BlockedOnGitHub
        | Stage::HeldForOwner
        | Stage::ReadyForOwner
        | Stage::Held
        | Stage::Merged
        | Stage::Dropped
        | Stage::Exception { .. } => vec![],
    }
}

/// The issue returns to the state a stopped operation left. A step's question was superseded
/// when the issue resumed: the step runs again and asks again.
fn return_to(s: &mut IssueState, stage: Stage) -> Vec<Action> {
    if let Stage::Asking { step } = stage {
        return run(s, step);
    }
    s.stage = stage;
    vec![]
}

/// A design-phase step's preparation ended: the owner answers first when it asked, otherwise the
/// work turn follows.
fn prepared(s: &mut IssueState, step: Step, asks: bool) -> Vec<Action> {
    if s.stage != Stage::running(step) {
        return vec![];
    }
    if asks { ask(s, step) } else { run(s, step) }
}

fn ask(s: &mut IssueState, step: Step) -> Vec<Action> {
    s.stage = Stage::Asking { step };
    vec![Action::AskOwner]
}

fn await_approval(s: &mut IssueState, of: Approve) -> Vec<Action> {
    s.stage = Stage::AwaitingApproval { of };
    vec![Action::RequestApproval]
}

/// The first round of a check.
fn check(s: &mut IssueState, check: Check) -> Vec<Action> {
    s.review_round = 1;
    s.attempts = 0;
    s.check = Some(check);
    run(s, check.step())
}

/// The next state and actions for one fact, with nothing known of the worktree: see
/// [`next_with_comment_coverage`].
pub fn next(state: &IssueState, fact: &Fact, limits: Limits) -> (IssueState, Vec<Action>) {
    next_with_comment_coverage(state, fact, limits, false)
}

/// The next state and actions for one fact. Facts that do not apply to the current stage change
/// nothing; the daemon logs them. `covered` says the whole worktree is the tree the last passing
/// quality run of this issue run passed (false when that is unknown): a pull request comment
/// correction that ends there commits its work instead of running quality again.
pub fn next_with_comment_coverage(
    state: &IssueState,
    fact: &Fact,
    limits: Limits,
    covered: bool,
) -> (IssueState, Vec<Action>) {
    let mut s = state.clone();
    let actions = match fact {
        Fact::Canceled => canceled(&mut s),
        Fact::DependenciesMerged if s.stage == Stage::Queued => {
            let mut actions = vec![Action::StartOnTracker];
            actions.extend(run(&mut s, Step::Requirements));
            actions
        }
        Fact::DependencyLost { .. } if s.stage == Stage::Queued => {
            exception(&mut s, Cause::DependencyLost)
        }
        Fact::Done { .. } | Fact::Planned { .. } | Fact::Stubs { .. } | Fact::Stuck { .. } => {
            item_ended(&mut s, fact, Given { limits, covered })
        }
        Fact::Committed { .. } | Fact::CommitFailed { .. } | Fact::DocumentUnscoped => {
            commit_ended(&mut s, fact, limits)
        }
        Fact::PushRefused if s.stage == Stage::Pushing => refused(&mut s, CommitPoint::Push),
        Fact::PushConflict { base } if s.stage == Stage::Pushing => {
            s.base_due = *base;
            run(&mut s, Step::MergeBase)
        }
        // Once the lead or the owner has the closed pull request, the next look changes nothing.
        // A held issue's pull request stays open; a close by anyone reaches the lead like any other.
        Fact::PullClosed
            if !s.stage.has_ended()
                && !matches!(
                    s.stage,
                    Stage::Exception { .. }
                        | Stage::Asking { .. }
                        | Stage::LeadAsking { .. }
                        | Stage::Stopped { .. }
                        | Stage::AwaitingRecovery { .. }
                ) =>
        {
            exception(&mut s, Cause::PullClosed)
        }
        Fact::Stopped { operation } if !s.stage.is_finished() => stopped(&mut s, operation),
        Fact::Resume => resume(&mut s),
        Fact::RecoveryFailed => recovery_failed(&mut s),
        Fact::OwnerAnswered => answered(&mut s),
        Fact::Prepared { step, asks } => prepared(&mut s, *step, *asks),
        // The author takes the reply into the document or prototype it asked approval for.
        Fact::OwnerReplied => {
            if let Stage::AwaitingApproval { of } = s.stage {
                run(&mut s, of.step())
            } else {
                vec![]
            }
        }
        Fact::ReviseJudgment { reviews } => {
            if !s.can_revise_round_judgment() || reviews.is_empty() {
                return (s, vec![]);
            }
            let number = s.round.number.max(1);
            start_over(&mut s);
            s.refused = None;
            s.correction = Some(Correction::Round);
            s.round.number = number;
            s.round.revising_judgment = true;
            s.round.findings.clone_from(reviews);
            s.round.passed = (1..=s.units.max(1))
                .map(|unit| Review::CodeReview { unit })
                .chain([Review::SecurityReview])
                .filter(|r| !reviews.contains(r))
                .collect();
            run(&mut s, Step::ReviewResponse)
        }
        Fact::OwnerRevised { author } => owner_revised(&mut s, *author),
        Fact::OwnerHeld if s.stage == Stage::HeldForOwner => {
            s.stage = Stage::Held;
            vec![Action::NotifyDependents]
        }
        Fact::TakenUp if s.stage == Stage::Held => {
            s.stage = Stage::Gate;
            vec![Action::RunGate]
        }
        Fact::DependenciesMerged
        | Fact::DependencyLost { .. }
        | Fact::OwnerHeld
        | Fact::TakenUp
        | Fact::Pushed
        | Fact::ChecksPassed
        | Fact::ChecksFailed
        | Fact::BotWaitEnded { .. }
        | Fact::CommentsArrived(_)
        | Fact::Gate(_)
        | Fact::MergedOnGitHub
        | Fact::PushRefused
        | Fact::PushConflict { .. }
        | Fact::PullClosed
        | Fact::Stopped { .. } => pull_request(&mut s, fact, limits),
    };
    if s.stage.problem().is_none() {
        s.owners_word = OwnersWord::None;
    }
    (s, actions)
}

/// An item of the issue ended: its output, the task files `decompose` wrote, the stubs the quality
/// run found, or a step that could not finish.
fn item_ended(s: &mut IssueState, fact: &Fact, given: Given) -> Vec<Action> {
    let reviewing = s.stage == Stage::Reviewing;
    let in_exception = matches!(s.stage, Stage::Exception { .. });
    match fact {
        Fact::Done { step, unit, output } if reviewing => match (step, Review::of(*step, *unit)) {
            (Step::RerunCheck, _) => rerun_checked(s, output, given.limits),
            (_, Some(review)) => reviewed(s, review, output, given.limits),
            _ => vec![],
        },
        Fact::Done { step, output, .. }
            if s.stage == Stage::running(*step) || (in_exception && *step == Step::Exception) =>
        {
            done(s, *step, output, given)
        }
        Fact::Planned { tasks, units } if s.stage == Stage::running(Step::Decompose) => {
            // A new list starts at its first task; nothing of the previous list is redone. An
            // empty list is a plan whose work the worktree already holds: its checks follow.
            s.tasks.clone_from(tasks);
            s.units = units.len().max(1);
            s.send_backs.tasks.clear();
            s.task = 0;
            s.redo.clear();
            s.redoing = false;
            if s.tasks.is_empty() {
                run(s, Step::Quality)
            } else {
                run(s, Step::Implement)
            }
        }
        Fact::Stubs { tasks } if s.stage == Stage::running(Step::Quality) => {
            if s.tasks.is_empty() {
                return run(s, Step::Implement);
            }
            s.redo = tasks.iter().rev().copied().collect();
            s.redoing = true;
            next_task_or_redo(s)
        }
        Fact::Stuck { step, unit } if reviewing => {
            if let Some(review) = Review::of(*step, *unit) {
                s.round.pending.remove(&review);
                s.round.correcting.insert(review);
            } else if *step == Step::RerunCheck {
                s.round.rerun_check = false;
                s.round.stuck = Some(*step);
            }
            s.round.stuck.get_or_insert(*step);
            round_progress(s, given.limits)
        }
        // The lead could not find a way forward either: the way out is the owner's.
        Fact::Stuck { .. } if in_exception => lead_asks(s),
        Fact::Stuck { step, .. } if s.stage == Stage::running(*step) => step_failed(s, *step),
        Fact::Done { .. }
        | Fact::Planned { .. }
        | Fact::Stubs { .. }
        | Fact::Stuck { .. }
        | Fact::DependenciesMerged
        | Fact::DependencyLost { .. }
        | Fact::OwnerAnswered
        | Fact::Prepared { .. }
        | Fact::OwnerReplied
        | Fact::ReviseJudgment { .. }
        | Fact::OwnerRevised { .. }
        | Fact::OwnerHeld
        | Fact::TakenUp
        | Fact::Pushed
        | Fact::ChecksPassed
        | Fact::ChecksFailed
        | Fact::BotWaitEnded { .. }
        | Fact::CommentsArrived(_)
        | Fact::Gate(_)
        | Fact::MergedOnGitHub
        | Fact::Committed { .. }
        | Fact::CommitFailed { .. }
        | Fact::DocumentUnscoped
        | Fact::PushRefused
        | Fact::PushConflict { .. }
        | Fact::PullClosed
        | Fact::Stopped { .. }
        | Fact::Resume
        | Fact::RecoveryFailed
        | Fact::Canceled => vec![],
    }
}

fn done(s: &mut IssueState, step: Step, output: &StepOutput, given: Given) -> Vec<Action> {
    if let Some(result) = output.check_result() {
        return match step.check() {
            Some(check) => checked(s, check, result, given.limits),
            None if step == Step::CodeReview && s.change_request_check_filed() => {
                join_approvals(s, output);
                correction_reviewed(s, result, given)
            }
            None => vec![],
        };
    }
    match output {
        StepOutput::Requirements(r) => requirements_done(s, r),
        StepOutput::ScopeCheck(c) => scope_checked(s, c),
        StepOutput::Document(d) => document_done(s, step, d, given),
        StepOutput::Analysis(_) if step == Step::CodebaseAnalysis => run(s, Step::ScopeCheck),
        StepOutput::Analysis(_) if s.documents.ui_order == UiOrder::AnalysisFirst => {
            run(s, Step::Prototype)
        }
        StepOutput::Analysis(_) => run(s, Step::UiSpec),
        StepOutput::Prototype(_) => await_approval(s, Approve::Prototype),
        StepOutput::TestDesign(t) if t.status == DocumentStatus::Blocked => step_failed(s, step),
        StepOutput::TestDesign(_) => run(s, Step::WorkPlan),
        StepOutput::Executor(e) => executed(s, step, e, given),
        StepOutput::RetryCiJob(_) => {
            s.stage = Stage::Ci;
            vec![]
        }
        StepOutput::Quality(q) => match q.status {
            // Its owning tasks arrive as `Fact::Stubs`.
            QualityStatus::StubDetected if step == Step::Quality => vec![],
            // Work whose required proof is missing is not committed: the lead has the check run again.
            QualityStatus::Blocked
            | QualityStatus::StubDetected
            | QualityStatus::VerificationIncomplete => step_failed(s, step),
            QualityStatus::Pass => {
                // The refusal it corrected: commit again, or push again after committing.
                match s
                    .refused
                    .map(|(after, _)| after)
                    .or(CommitPoint::after_quality(step))
                {
                    Some(after) => commit_then(s, after),
                    None => vec![],
                }
            }
        },
        StepOutput::Exception(e) => after_exception(s, e.action, given.limits),
        StepOutput::DocumentReview(_)
        | StepOutput::Verifier(_)
        | StepOutput::DesignSync(_)
        | StepOutput::TestReview(_)
        | StepOutput::CodeReview(_)
        | StepOutput::SecurityReview(_)
        | StepOutput::ScopeReview(_)
        | StepOutput::RerunCheck(_)
        | StepOutput::AgreementsCheck(_)
        | StepOutput::SprintPlan(_)
        | StepOutput::Facts(_)
        | StepOutput::SprintReview(_)
        | StepOutput::Conversation(_)
        | StepOutput::RunCommands(_) => vec![],
    }
}

fn requirements_done(s: &mut IssueState, r: &crate::output::RequirementsOutput) -> Vec<Action> {
    match r.decision {
        Decision::Ask => ask(s, Step::Requirements),
        Decision::Close => {
            s.stage = Stage::Dropped;
            vec![Action::CloseOnTracker, Action::NotifyDependents]
        }
        Decision::Proceed => {
            s.scale = Some(r.structural_scale);
            match r.structural_scale {
                Scale::Large => run(s, Step::Prd),
                // A change that alters what existing PRDs state updates them first.
                Scale::Small | Scale::Medium | Scale::Unresolved if !r.prd_updates.is_empty() => {
                    run(s, Step::Prd)
                }
                Scale::Small => run(s, Step::Implement),
                Scale::Medium | Scale::Unresolved => run(s, Step::CodebaseAnalysis),
            }
        }
    }
}

fn scope_checked(s: &mut IssueState, c: &crate::output::ScopeCheckOutput) -> Vec<Action> {
    if c.decision == Decision::Ask {
        return ask(s, Step::ScopeCheck);
    }
    let before = s.scale.replace(c.structural_scale);
    s.documents.ui_spec = c.ui_spec;
    s.documents.adr = !c.adr_decision_points.is_empty();
    match c.structural_scale {
        Scale::Small => run(s, Step::Implement),
        // The issue's own PRD is written only at Large: an approval from a smaller scale covers
        // only the PRDs it updated, so the owner is asked again with the new PRD among them.
        Scale::Large if before != Some(Scale::Large) || !s.documents.prd_approved => {
            s.documents.prd_approved = false;
            run(s, Step::Prd)
        }
        Scale::Medium | Scale::Large | Scale::Unresolved => before_design(s),
    }
}

fn document_done(
    s: &mut IssueState,
    step: Step,
    d: &crate::output::DocumentOutput,
    given: Given,
) -> Vec<Action> {
    if d.status == DocumentStatus::Blocked {
        return step_failed(s, step);
    }
    if d.question.is_some() {
        return ask(s, step);
    }
    if step == Step::Design {
        s.approvals.clone_from(&d.approvals);
    }
    // An author run again for applied findings: the check that raised them rechecks.
    if s.correcting() {
        return judged(s, &d.dispositions, given);
    }
    // `decompose` writes no document: it ends through `Fact::Planned`, built from its task files.
    match step.document() {
        Some(document) => check(s, document.first_check()),
        None => vec![],
    }
}

fn executed(
    s: &mut IssueState,
    step: Step,
    e: &crate::output::ExecutorOutput,
    given: Given,
) -> Vec<Action> {
    if e.status != ExecutorStatus::Completed {
        return step_failed(s, step);
    }
    if step == Step::ReviewResponse {
        return corrected_by_executor(s, e, given);
    }
    if test_review_follows(s, e) {
        return check(s, Check::TestReview);
    }
    next_task_or_redo(s)
}

/// Whether the executor's work passes the test review: when it asks for one, outside a review
/// round. A round's reviews recheck the tests of its correction themselves, the completion of
/// what that correction left incomplete included.
fn test_review_follows(s: &IssueState, e: &crate::output::ExecutorOutput) -> bool {
    e.requires_test_review && s.correction != Some(Correction::Round)
}

/// After the scope check, or after the PRD's analysis: the UI Spec, ADR and design documents.
fn before_design(s: &mut IssueState) -> Vec<Action> {
    if s.documents.ui_spec {
        s.documents.ui_order = UiOrder::AnalysisFirst;
        run(s, Step::UiAnalysis)
    } else if s.documents.adr {
        run(s, Step::Adr)
    } else {
        run(s, Step::Design)
    }
}

/// What follows an implementation task, or the test review of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskRoute {
    /// The task to implement next: the next task the quality run sent back, or the next planned
    /// one.
    Implement(usize),
    Quality,
}

pub(crate) fn task_route(s: &IssueState) -> TaskRoute {
    if let Some(&task) = s.redo.last() {
        TaskRoute::Implement(task)
    } else if !s.redoing && s.task + 1 < s.tasks.len() {
        TaskRoute::Implement(s.task + 1)
    } else {
        TaskRoute::Quality
    }
}

fn next_task_or_redo(s: &mut IssueState) -> Vec<Action> {
    match task_route(s) {
        TaskRoute::Implement(task) => {
            s.redo.pop();
            s.task = task;
            run(s, Step::Implement)
        }
        TaskRoute::Quality => {
            if s.redoing {
                s.redoing = false;
                s.task = s.tasks.len().saturating_sub(1);
            }
            run(s, Step::Quality)
        }
    }
}

/// What follows the commit after a passing quality run, by the correction under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QualityRoute {
    /// The Design Doc's correction a pre-upgrade round scheduled, then the round's rechecks.
    Design,
    /// The round's reviews recheck its correction.
    Rechecks,
    /// The pull request comments' correction is pushed, and the comments answered.
    Push,
    /// The build is complete: the review round.
    Round,
}

pub(crate) fn quality_route(s: &IssueState) -> QualityRoute {
    match s.correction {
        Some(Correction::Round) if s.round.author_follows => QualityRoute::Design,
        Some(Correction::Round) => QualityRoute::Rechecks,
        Some(Correction::PrComments) => QualityRoute::Push,
        None => QualityRoute::Round,
    }
}

/// Commits the work that passed `after`; what follows runs once the commit is made.
fn commit_then(s: &mut IssueState, after: CommitPoint) -> Vec<Action> {
    s.stage = Stage::Committing { after };
    vec![Action::Commit { after }]
}

/// A refused commit or push: the quality run corrects what the repository's checks reported, at
/// most twice in a row before the lead takes it.
fn refused(s: &mut IssueState, after: CommitPoint) -> Vec<Action> {
    let runs = s.refused.as_ref().map_or(0, |(_, n)| *n) + 1;
    if runs > 2 {
        s.refused = None;
        return match after.step() {
            Some(step) => step_failed(s, step),
            None => exception(s, Cause::Push),
        };
    }
    s.refused = Some((after, runs));
    run(s, Step::Quality)
}

/// The commit the issue waits on ended: committed, refused by the repository, or not made for
/// want of the files a document's commit is scoped to.
fn commit_ended(s: &mut IssueState, fact: &Fact, limits: Limits) -> Vec<Action> {
    let Stage::Committing { after } = s.stage else {
        return vec![];
    };
    match fact {
        Fact::Committed { after: made } if *made == after => after_commit(s, after, limits),
        Fact::CommitFailed { after: failed } if *failed == after => refused(s, after),
        // Committing unscoped would take implementation into the document's commit before its
        // quality run: the author writes the output that names the document again.
        Fact::DocumentUnscoped => after
            .document()
            .map_or_else(Vec::new, |document| run(s, document.step())),
        Fact::Committed { .. }
        | Fact::CommitFailed { .. }
        | Fact::DependenciesMerged
        | Fact::DependencyLost { .. }
        | Fact::Done { .. }
        | Fact::Planned { .. }
        | Fact::Stubs { .. }
        | Fact::Prepared { .. }
        | Fact::Stuck { .. }
        | Fact::OwnerAnswered
        | Fact::OwnerReplied
        | Fact::ReviseJudgment { .. }
        | Fact::OwnerRevised { .. }
        | Fact::OwnerHeld
        | Fact::TakenUp
        | Fact::Pushed
        | Fact::ChecksPassed
        | Fact::ChecksFailed
        | Fact::BotWaitEnded { .. }
        | Fact::CommentsArrived(_)
        | Fact::Gate(_)
        | Fact::MergedOnGitHub
        | Fact::PushRefused
        | Fact::PushConflict { .. }
        | Fact::PullClosed
        | Fact::Stopped { .. }
        | Fact::Resume
        | Fact::RecoveryFailed
        | Fact::Canceled => vec![],
    }
}

/// What follows the commit of the work that passed `after`.
fn after_commit(s: &mut IssueState, after: CommitPoint, limits: Limits) -> Vec<Action> {
    // A refused commit is over once a commit is made; a refused push, once a push is.
    if after != CommitPoint::Push {
        s.refused = None;
    }
    match after {
        CommitPoint::PrdReview => await_approval(s, Approve::Prd),
        CommitPoint::UiSpecReview if s.documents.adr => run(s, Step::Adr),
        CommitPoint::UiSpecReview | CommitPoint::AdrReview => run(s, Step::Design),
        // The round's corrected Design Doc passed its own checks: the round goes on.
        CommitPoint::DesignSync if s.correction == Some(Correction::Round) => {
            recheck_round(s, limits)
        }
        // A category a person reviews before it merges asks nothing of the design.
        CommitPoint::DesignSync
            if !s
                .approvals
                .iter()
                .any(Approval::is_approved_with_the_design) =>
        {
            run(s, Step::TestDesign)
        }
        CommitPoint::DesignSync => await_approval(s, Approve::Design),
        CommitPoint::Quality => match quality_route(s) {
            QualityRoute::Design => {
                s.round.author_follows = false;
                run(s, Step::Design)
            }
            QualityRoute::Rechecks => recheck_round(s, limits),
            QualityRoute::Push => {
                s.correction = None;
                s.change_request_check = None;
                s.stage = Stage::Pushing;
                vec![Action::Push]
            }
            QualityRoute::Round => start_round(s),
        },
        CommitPoint::FixCi | CommitPoint::MergeBase | CommitPoint::Push => {
            s.stage = Stage::Pushing;
            vec![Action::Push]
        }
    }
}

/// A check's result. Findings, and a maintained applied finding, go to the step that wrote what
/// the check reviewed; a clear check moves on.
fn checked(s: &mut IssueState, check: Check, result: CheckResult, limits: Limits) -> Vec<Action> {
    match result {
        CheckResult::Blocked => step_failed(s, check.step()),
        CheckResult::Findings => correct(s, check, limits),
        CheckResult::MaintainedApply => {
            s.attempts += 1;
            if s.attempts >= 2 {
                return exception(s, Cause::Unsettled { step: check.step() });
            }
            correct(s, check, limits)
        }
        CheckResult::Clear => check_cleared(s, check),
    }
}

/// The result of the comment correction's change-request check: a clear check goes on to the
/// correction's quality run, and a maintained applied finding to the executor, whose judgment of it
/// goes to that quality run whatever it applies.
fn correction_reviewed(s: &mut IssueState, result: CheckResult, given: Given) -> Vec<Action> {
    match result {
        CheckResult::Clear => comment_correction_quality(s, given.covered),
        CheckResult::MaintainedApply => send_back(s, Step::ReviewResponse, given.limits),
        // A check given prior feedback that reports new findings is unreadable before it gets here.
        CheckResult::Blocked | CheckResult::Findings => step_failed(s, Step::CodeReview),
    }
}

/// The receiver of the current check's findings, who judges and corrects them: the document's
/// author, run again in update mode, or the executor.
fn correct(s: &mut IssueState, check: Check, limits: Limits) -> Vec<Action> {
    send_back(
        s,
        check
            .document()
            .map_or(Step::ReviewResponse, Document::step),
        limits,
    )
}

/// The step after a check that found nothing more to correct.
fn check_cleared(s: &mut IssueState, cleared: Check) -> Vec<Action> {
    s.check = None;
    s.attempts = 0;
    match cleared {
        // A document is committed once its checks pass.
        Check::PrdReview => commit_then(s, CommitPoint::PrdReview),
        Check::UiSpecReview => commit_then(s, CommitPoint::UiSpecReview),
        Check::AdrReview => commit_then(s, CommitPoint::AdrReview),
        Check::DesignSync => commit_then(s, CommitPoint::DesignSync),
        // DesignVerify is retained for issues saved by earlier versions.
        Check::DesignReview | Check::DesignVerify => check(s, Check::DesignSync),
        Check::PlanReview => run(s, Step::Decompose),
        Check::TestReview => next_task_or_redo(s),
    }
}

/// The current check again, as a correction re-review, unless the owner's round limit is reached.
fn recheck(s: &mut IssueState, limits: Limits) -> Vec<Action> {
    let Some(check) = s.check else {
        return vec![];
    };
    s.review_round += 1;
    if limits.review_rounds.is_some_and(|l| s.review_round > l) {
        return exception(s, Cause::Unsettled { step: check.step() });
    }
    run(s, check.step())
}

/// What follows a receiver's judgment of the findings it was handed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JudgmentRoute {
    /// The open check reviews the correction again.
    Recheck(Check),
    /// The open check is complete: design sync ends with the author's judgment, and a check
    /// whose findings were all declined has nothing to revisit.
    Cleared(Check),
    /// The quality run of the outer correction.
    Quality,
    /// The round's corrected Design Doc passes its own checks before the round goes on.
    DesignChecks,
    /// The round's reviews recheck.
    Rechecks,
    /// Nothing of the round is applied: it converged.
    Converged,
    /// Nothing of the comments is applied: they are answered, and the gate runs.
    Answer,
    /// The comments' correction applies something while their change-request check is owed: the
    /// check when an applied finding is a change-request finding, otherwise the quality run.
    ReviewCorrection,
}

/// What follows the receiver's judgment of the findings it was handed, which are those of
/// [`IssueState::corrected`]; none when nothing is being corrected.
pub(crate) fn judgment_route(s: &IssueState, applied: bool) -> Option<JudgmentRoute> {
    let author = matches!(s.stage, Stage::Running { step } if step.document().is_some());
    Some(match (s.corrected()?, applied) {
        (Corrected::Check(Check::DesignSync), _) => JudgmentRoute::Cleared(Check::DesignSync),
        (Corrected::Check(check), false) => JudgmentRoute::Cleared(check),
        (Corrected::Check(check), true) => JudgmentRoute::Recheck(check),
        (Corrected::Round, true) if author => JudgmentRoute::DesignChecks,
        (Corrected::Round, false) if author => JudgmentRoute::Rechecks,
        (Corrected::Round, false) => JudgmentRoute::Converged,
        (Corrected::Round, true) => JudgmentRoute::Quality,
        (Corrected::PrComments, applied) => match (&s.change_request_check, applied) {
            // A checked correction is in the worktree: it is pushed whatever the gap's judgment.
            (Some(ChangeRequestCheck::Filed), _) | (None, true) => JudgmentRoute::Quality,
            (Some(ChangeRequestCheck::Owed(_)), true) => JudgmentRoute::ReviewCorrection,
            (Some(ChangeRequestCheck::Owed(_)) | None, false) => JudgmentRoute::Answer,
        },
    })
}

/// The quality run of a pull request comment correction; when the worktree is still the tree the
/// last passing quality run passed (`covered`), the work is committed as it stands instead. A
/// refusal under correction still gets its own quality run.
fn comment_correction_quality(s: &mut IssueState, covered: bool) -> Vec<Action> {
    if covered && s.refused.is_none() {
        commit_then(s, CommitPoint::Quality)
    } else {
        run(s, Step::Quality)
    }
}

/// Applies the route of the receiver's judgment.
fn judged(s: &mut IssueState, dispositions: &[FindingDisposition], given: Given) -> Vec<Action> {
    // A receiver that judged none of the open check's findings was handed none: the check's run
    // could not report (a blocked first review the lead sent back), so its review is still owed.
    let unreported = matches!(s.corrected(), Some(Corrected::Check(_))) && dispositions.is_empty();
    let Some(route) = judgment_route(s, unreported || output::applies(dispositions)) else {
        return vec![];
    };
    match route {
        JudgmentRoute::Recheck(_) => recheck(s, given.limits),
        JudgmentRoute::Cleared(check) => check_cleared(s, check),
        JudgmentRoute::Quality if s.correction == Some(Correction::PrComments) => {
            comment_correction_quality(s, given.covered)
        }
        // Whoever raised the findings reviews the correction again, its tests included.
        JudgmentRoute::Quality => run(s, Step::Quality),
        JudgmentRoute::DesignChecks => check(s, Check::DesignReview),
        JudgmentRoute::Rechecks => recheck_round(s, given.limits),
        JudgmentRoute::Converged => round_converged(s),
        JudgmentRoute::ReviewCorrection => {
            if applies_change_request(s, dispositions) {
                s.change_request_check = Some(ChangeRequestCheck::Filed);
                run(s, Step::CodeReview)
            } else {
                s.change_request_check = None;
                comment_correction_quality(s, given.covered)
            }
        }
        JudgmentRoute::Answer => {
            s.correction = None;
            s.change_request_check = None;
            s.stage = Stage::Gate;
            vec![Action::AnswerComments, Action::RunGate]
        }
    }
}

/// Whether the judgment applies a finding owed the change-request check.
fn applies_change_request(s: &IssueState, dispositions: &[FindingDisposition]) -> bool {
    let Some(ChangeRequestCheck::Owed(ids)) = &s.change_request_check else {
        return false;
    };
    dispositions
        .iter()
        .any(|d| d.disposition == Disposition::Apply && ids.contains(&d.id))
}

fn corrected_by_executor(
    s: &mut IssueState,
    e: &crate::output::ExecutorOutput,
    given: Given,
) -> Vec<Action> {
    if s.check.is_none() && s.correction.is_some() {
        // An executor launched before the upgrade could leave edits for the document author.
        // Refile its original findings before clearing them or acknowledging PR comments.
        if output::author_applies(&e.dispositions) {
            return run(s, Step::ReviewResponse);
        }
        if s.correction == Some(Correction::Round) {
            if std::mem::take(&mut s.round.revising_judgment) {
                s.round.correcting = std::mem::take(&mut s.round.findings);
                s.round.maintained.clear();
                return run(s, Step::Quality);
            }
            s.round.correcting = owning_reviews(&s.round, &e.dispositions);
            s.round.findings.clear();
            s.round.maintained.clear();
        }
    }
    judged(s, &e.dispositions, given)
}

/// The round's reviews that raised a finding the executor applied: they recheck after it. A
/// disposition that names no review belongs to every review that raised a finding.
fn owning_reviews(round: &Round, dispositions: &[FindingDisposition]) -> BTreeSet<Review> {
    let raised: BTreeSet<Review> = round.findings.union(&round.maintained).copied().collect();
    let mut owning = BTreeSet::new();
    for d in dispositions
        .iter()
        .filter(|d| d.disposition == Disposition::Apply)
    {
        match d.review {
            Some(review) => {
                owning.insert(review);
            }
            None => owning.extend(raised.iter().copied()),
        }
    }
    owning
}

/// Review each code unit, security, and (once per issue) the scope of the whole change.
fn start_round(s: &mut IssueState) -> Vec<Action> {
    s.correction = Some(Correction::Round);
    s.round = Round {
        number: 1,
        ..Round::default()
    };
    let reviews: Vec<Review> = (1..=s.units.max(1))
        .map(|unit| Review::CodeReview { unit })
        .chain([Review::SecurityReview])
        .chain((!s.scope_reviewed).then_some(Review::ScopeReview))
        .collect();
    file_reviews(s, reviews)
}

fn file_reviews(s: &mut IssueState, reviews: Vec<Review>) -> Vec<Action> {
    s.stage = Stage::Reviewing;
    let mut actions = Vec::new();
    for review in reviews {
        let running_code = s
            .round
            .pending
            .iter()
            .filter(|r| matches!(r, Review::CodeReview { .. }))
            .count();
        if matches!(review, Review::CodeReview { .. }) && running_code >= PARALLEL_CODE_REVIEWS {
            s.round.queued.push(review);
        } else {
            s.round.pending.insert(review);
            actions.push(Action::File(filing(s, review.step(), review.unit())));
        }
    }
    actions
}

/// After a round's correction passed `quality`: the reviews that own a corrected finding recheck,
/// and `rerun-check` runs when a passed review is retained.
fn recheck_round(s: &mut IssueState, limits: Limits) -> Vec<Action> {
    // Scope challenges the original premise once. Only code and security can recheck a fix.
    if s.round.correcting.remove(&Review::ScopeReview)
        && s.round.correcting.is_empty()
        && s.round.passed.is_empty()
    {
        return round_converged(s);
    }
    s.round.number += 1;
    s.round.rerun_check = !s.round.passed.is_empty();
    if limits.review_rounds.is_some_and(|l| s.round.number > l) {
        return exception(
            s,
            Cause::Unsettled {
                step: Step::CodeReview,
            },
        );
    }
    file_rechecks(s)
}

fn file_rechecks(s: &mut IssueState) -> Vec<Action> {
    let reviews = std::mem::take(&mut s.round.correcting)
        .into_iter()
        .collect();
    let mut actions = file_reviews(s, reviews);
    if s.round.rerun_check {
        actions.push(Action::File(filing(s, Step::RerunCheck, None)));
    }
    actions
}

fn reviewed(
    s: &mut IssueState,
    review: Review,
    output: &StepOutput,
    limits: Limits,
) -> Vec<Action> {
    if !s.round.pending.remove(&review) {
        return vec![];
    }
    join_approvals(s, output);
    let result = output.check_result();
    if review == Review::ScopeReview
        && matches!(result, Some(CheckResult::Clear | CheckResult::Findings))
    {
        s.scope_reviewed = true;
    }
    match result {
        Some(CheckResult::Clear) => {
            if review != Review::ScopeReview {
                s.round.passed.insert(review);
            }
        }
        Some(CheckResult::Findings) => {
            s.round.passed.remove(&review);
            s.round.findings.insert(review);
        }
        Some(CheckResult::MaintainedApply) => {
            s.round.maintained.insert(review);
        }
        Some(CheckResult::Blocked) | None => {
            s.round.correcting.insert(review);
            s.round.stuck.get_or_insert(review.step());
        }
    }
    let mut actions = Vec::new();
    if matches!(review, Review::CodeReview { .. }) && !s.round.queued.is_empty() {
        let waiting = s.round.queued.remove(0);
        actions.extend(file_reviews(s, vec![waiting]));
    }
    actions.extend(round_progress(s, limits));
    actions
}

/// What a code review shows a change falls under joins what its design declared, for the gate.
fn join_approvals(s: &mut IssueState, output: &StepOutput) {
    if let StepOutput::CodeReview(r) = output {
        for a in &r.approvals {
            if !s.approvals.contains(a) {
                s.approvals.push(a.clone());
            }
        }
    }
}

fn rerun_checked(s: &mut IssueState, output: &StepOutput, limits: Limits) -> Vec<Action> {
    if !s.round.rerun_check {
        return vec![];
    }
    s.round.rerun_check = false;
    let StepOutput::RerunCheck(r) = output else {
        return vec![];
    };
    let reviews: Vec<Review> = r
        .rerun
        .iter()
        .map(|rerun| rerun.review)
        .filter(|review| s.round.passed.remove(review))
        .collect();
    let mut actions = file_reviews(s, reviews);
    actions.extend(round_progress(s, limits));
    actions
}

/// When every review of the round has ended: findings, and a maintained applied finding, to the
/// executor, or the round is complete.
fn round_progress(s: &mut IssueState, limits: Limits) -> Vec<Action> {
    if !s.round.pending.is_empty() || !s.round.queued.is_empty() || s.round.rerun_check {
        return vec![];
    }
    if let Some(step) = s.round.stuck.take() {
        return step_failed(s, step);
    }
    let ended = Action::RecordReviewRound {
        number: s.round.number.max(1),
    };
    if !s.round.findings.is_empty() {
        return [vec![ended], send_back(s, Step::ReviewResponse, limits)].concat();
    }
    if !s.round.maintained.is_empty() {
        s.round.kept += 1;
        if s.round.kept >= 2 {
            return exception(
                s,
                Cause::Unsettled {
                    step: Step::CodeReview,
                },
            );
        }
        return [vec![ended], send_back(s, Step::ReviewResponse, limits)].concat();
    }
    [vec![ended], round_converged(s)].concat()
}

fn round_converged(s: &mut IssueState) -> Vec<Action> {
    s.correction = None;
    s.round = Round::default();
    s.stage = Stage::Pushing;
    vec![Action::Push]
}

fn answered(s: &mut IssueState) -> Vec<Action> {
    match s.stage.clone() {
        // The owner's answer to the lead's question, or their reply to a recovery request or a
        // stop: the lead takes the same failure again, with the answer.
        Stage::LeadAsking { cause, resume }
        | Stage::AwaitingRecovery { cause, resume }
        | Stage::Stopped { cause, resume } => {
            if matches!(s.owners_word, OwnersWord::Awaited { .. }) {
                s.send_backs = SendBacks::default();
            }
            s.owners_word = OwnersWord::Given;
            to_lead(s, cause, resume)
        }
        Stage::Asking { step } => run(s, step),
        Stage::AwaitingApproval { of } => match of {
            Approve::Prd => {
                s.documents.prd_approved = true;
                if s.scale == Some(Scale::Small) {
                    run(s, Step::Implement)
                } else {
                    run(s, Step::CodebaseAnalysis)
                }
            }
            Approve::Prototype if s.documents.ui_order == UiOrder::AnalysisFirst => {
                run(s, Step::UiSpec)
            }
            Approve::Prototype => run(s, Step::UiAnalysis),
            // The categories the design declared stay held: the gate asks the owner again for the
            // commit it would merge.
            Approve::Design => run(s, Step::TestDesign),
        },
        Stage::Queued
        | Stage::Running { .. }
        | Stage::Reviewing
        | Stage::Committing { .. }
        | Stage::Pushing
        | Stage::Ci
        | Stage::WaitingBots
        | Stage::WaitingReview
        | Stage::Gate
        | Stage::BlockedOnGitHub
        | Stage::HeldForOwner
        | Stage::ReadyForOwner
        | Stage::Held
        | Stage::Merged
        | Stage::Dropped
        | Stage::Exception { .. } => vec![],
    }
}

fn recovery_failed(s: &mut IssueState) -> Vec<Action> {
    if let Stage::AwaitingRecovery { cause, resume } = s.stage.clone() {
        return to_lead(s, cause, resume);
    }
    vec![]
}

/// The lead's question, or a lead that could not run: the owner answers, and the lead takes the
/// cause again.
fn lead_asks(s: &mut IssueState) -> Vec<Action> {
    let Stage::Exception { cause, resume } = s.stage.clone() else {
        return vec![];
    };
    s.stage = Stage::LeadAsking { cause, resume };
    vec![Action::AskOwner]
}

/// The lead's way forward: the question while the owner's answer is awaited, otherwise carried
/// out. Unless the owner answered, work it sends back is counted, and held when that reaches
/// Escalation.
fn after_exception(s: &mut IssueState, action: ExceptionAction, limits: Limits) -> Vec<Action> {
    match s.owners_word {
        OwnersWord::Awaited { .. } => lead_asks(s),
        OwnersWord::Given => carry_out(s, action),
        OwnersWord::None => {
            let Stage::Exception { cause, resume } = s.stage.clone() else {
                return vec![];
            };
            let work = match action {
                ExceptionAction::Replan => Some(Work::Document(Document::WorkPlan)),
                ExceptionAction::Redesign => Some(Work::Document(Document::Design)),
                // With a state to return to, it runs a daemon operation again, not a step.
                ExceptionAction::Retry if resume.is_none() => match cause {
                    Cause::Step { step } | Cause::Unsettled { step } | Cause::SentBack { step } => {
                        work_of(s, step)
                    }
                    Cause::DependencyLost
                    | Cause::PullClosed
                    | Cause::Push
                    | Cause::Operation { .. } => None,
                },
                // `Rescope` takes up requirements the owner changed: a correction they ask for.
                ExceptionAction::Retry
                | ExceptionAction::Rescope
                | ExceptionAction::Drop
                | ExceptionAction::Ask
                | ExceptionAction::Recover => None,
            };
            if work.is_some_and(|work| reaches_escalation(s, work, limits)) {
                return to_lead(s, cause, resume);
            }
            carry_out(s, action)
        }
    }
}

fn carry_out(s: &mut IssueState, action: ExceptionAction) -> Vec<Action> {
    let Stage::Exception {
        cause: failed,
        resume,
    } = s.stage.clone()
    else {
        return vec![];
    };
    if let (ExceptionAction::Retry, Some(stage)) = (&action, resume.clone()) {
        // The stopped daemon operation runs again from the state it stopped in.
        return return_to(s, *stage);
    }
    // Sending the work back to its plan, design or requirements abandons the refused commit's
    // correction: its quality run never passed, so no later commit is that commit's retry.
    if matches!(
        action,
        ExceptionAction::Replan | ExceptionAction::Redesign | ExceptionAction::Rescope
    ) {
        s.refused = None;
    }
    match action {
        ExceptionAction::Retry => retry(s, &failed),
        ExceptionAction::Replan => {
            redirect_author(s, Document::WorkPlan, &failed);
            run(s, Step::WorkPlan)
        }
        ExceptionAction::Redesign => {
            redirect_author(s, Document::Design, &failed);
            run(s, Step::Design)
        }
        ExceptionAction::Rescope => {
            start_over(s);
            run(s, Step::Requirements)
        }
        ExceptionAction::Drop => drop_issue(s),
        ExceptionAction::Ask => lead_asks(s),
        ExceptionAction::Recover => {
            s.stage = Stage::AwaitingRecovery {
                cause: failed,
                resume,
            };
            vec![Action::RequestRecovery]
        }
    }
}

/// Returning to the author of the open check carries the correction and its continuation when
/// the check is the target's and its correction is under way: the round's Design Doc
/// correction, whose continuation is the round's rechecks; a design sync, whose correction ends
/// with the author's judgment; or findings that had reached the author (the author's step
/// failed, or the check was rechecking). Otherwise the author starts over.
fn redirect_author(s: &mut IssueState, target: Document, failed: &Cause) {
    let check = s.check.filter(|c| c.document() == Some(target));
    let keep = check.is_some_and(|check| {
        s.correction == Some(Correction::Round)
            || check == Check::DesignSync
            || *failed
                == (Cause::Step {
                    step: target.step(),
                })
            || s.review_round > 1
    });
    if keep {
        s.attempts = 0;
        return;
    }
    start_over(s);
}

/// The author starts over: no correction, check or review round of the earlier work carries on.
fn start_over(s: &mut IssueState) {
    s.attempts = 0;
    s.review_round = 0;
    s.correction = None;
    s.change_request_check = None;
    s.check = None;
    s.round = Round::default();
}

/// The owner's words revise earlier work: its author starts over with them, and everything after
/// it runs again. Only a document's author, or the implementation of a small issue, which has no
/// document to revise, writes work the owner's words can send the issue back to.
fn owner_revised(s: &mut IssueState, author: Step) -> Vec<Action> {
    let writes_the_work =
        author.document().is_some() || (author == Step::Implement && s.scale == Some(Scale::Small));
    if !s.stage.is_revisable() || !writes_the_work {
        return vec![];
    }
    // The refused commit's correction is abandoned with the work it would have committed.
    s.refused = None;
    start_over(s);
    run(s, author)
}

fn retry(s: &mut IssueState, failed: &Cause) -> Vec<Action> {
    match failed {
        Cause::DependencyLost => run(s, Step::Requirements),
        // The branch is pushed again, and a new pull request opened for it if it was closed. The
        // closed one is no longer the issue's: kept, it would read closed again before a push
        // interrupted here resumes, sending the issue back to the lead instead of letting the push
        // find the pull request open for the branch.
        Cause::PullClosed => {
            s.pr = None;
            s.stage = Stage::Pushing;
            vec![Action::Push]
        }
        Cause::Push => {
            s.stage = Stage::Pushing;
            vec![Action::Push]
        }
        // The comment correction's check runs again, with the same inputs; it is not the round's.
        Cause::Step {
            step: Step::CodeReview,
        } if s.change_request_check_filed() => run(s, Step::CodeReview),
        // The correction is unfinished; its recheck reuses the stopped round to stay in the limit.
        Cause::Unsettled {
            step: Step::TestReview,
        } if s.attempts >= 2 => {
            s.attempts = 1;
            s.review_round = s.review_round.saturating_sub(1);
            run(s, Step::ReviewResponse)
        }
        Cause::Unsettled {
            step: Step::CodeReview,
        } if s.round.kept >= 2 => {
            s.round.kept = 1;
            s.round.number = s.round.number.saturating_sub(1);
            run(s, Step::ReviewResponse)
        }
        Cause::Step {
            step:
                step @ (Step::RerunCheck | Step::CodeReview | Step::SecurityReview | Step::ScopeReview),
        }
        | Cause::Unsettled {
            step:
                step @ (Step::RerunCheck | Step::CodeReview | Step::SecurityReview | Step::ScopeReview),
        } => {
            s.round.rerun_check |= *step == Step::RerunCheck;
            if s.round.correcting.is_empty() && *step != Step::RerunCheck {
                s.round.correcting = std::mem::take(&mut s.round.maintained);
                // Older snapshots recorded only the failed step; completed siblings keep their results.
                if s.round.correcting.is_empty() {
                    s.round.correcting = (1..=s.units.max(1))
                        .map(|unit| Review::CodeReview { unit })
                        .chain([Review::SecurityReview])
                        .filter(|r| {
                            r.step() == *step
                                && !s.round.passed.contains(r)
                                && !s.round.findings.contains(r)
                        })
                        .collect();
                }
            }
            s.round.kept = 0;
            file_rechecks(s)
        }
        Cause::Step { step } | Cause::Unsettled { step } => {
            if *step == Step::FixCi {
                s.fix_ci_round = 0;
            }
            run(s, *step)
        }
        // What was sent back is still open for the held step, and the CI fix count is kept.
        Cause::SentBack { step } => run(s, *step),
        // An operation stops the issue with the state to return to, which `Retry` resumes.
        Cause::Operation { .. } => vec![],
    }
}

/// New pull request comments go to the executor to judge, each as a finding, like a review's. A
/// batch holding a change a person requested owes the check of its correction.
fn judge_comments(s: &mut IssueState, comments: &NewComments, limits: Limits) -> Vec<Action> {
    s.correction = Some(Correction::PrComments);
    s.change_request_check = (!comments.change_requests.is_empty())
        .then(|| ChangeRequestCheck::Owed(comments.change_requests.clone()));
    if comments.from_bot {
        send_back(s, Step::ReviewResponse, limits)
    } else {
        run(s, Step::ReviewResponse)
    }
}

/// Facts about the pushed branch and its pull request.
fn pull_request(s: &mut IssueState, fact: &Fact, limits: Limits) -> Vec<Action> {
    match fact {
        Fact::Pushed if s.stage == Stage::Pushing => {
            s.refused = None;
            s.base_due = false;
            s.stage = Stage::Ci;
            vec![]
        }
        Fact::ChecksPassed if s.stage == Stage::Ci => {
            s.stage = Stage::WaitingBots;
            vec![Action::WaitForBots]
        }
        Fact::ChecksFailed if s.stage == Stage::Ci => {
            s.fix_ci_round += 1;
            if limits.fix_ci_rounds.is_some_and(|l| s.fix_ci_round > l) {
                // Past its own limit the failure is not sent back, so it counts only when it
                // reaches Escalation too: the owner is asked then.
                let next = s.send_backs.of(Work::Change) + 1;
                if limits.escalation.is_some_and(|n| next >= n) {
                    reaches_escalation(s, Work::Change, limits);
                }
                step_failed(s, Step::FixCi)
            } else {
                send_back(s, Step::FixCi, limits)
            }
        }
        Fact::BotWaitEnded {
            comments: Some(comments),
        } if s.stage == Stage::WaitingBots => judge_comments(s, comments, limits),
        Fact::BotWaitEnded { comments: None } if s.stage == Stage::WaitingBots => {
            s.stage = Stage::Gate;
            vec![Action::RunGate]
        }
        Fact::CommentsArrived(comments)
            if matches!(
                s.stage,
                Stage::WaitingReview
                    | Stage::Gate
                    | Stage::HeldForOwner
                    | Stage::ReadyForOwner
                    | Stage::BlockedOnGitHub
            ) =>
        {
            judge_comments(s, comments, limits)
        }
        Fact::Gate(wait)
            if matches!(
                s.stage,
                Stage::Gate | Stage::WaitingReview | Stage::HeldForOwner | Stage::BlockedOnGitHub
            ) =>
        {
            gate(s, wait)
        }
        // The owner may merge a held issue's pull request themselves.
        Fact::MergedOnGitHub if !s.stage.has_ended() => {
            s.stage = Stage::Merged;
            vec![Action::NotifyDependents]
        }
        Fact::DependenciesMerged
        | Fact::DependencyLost { .. }
        | Fact::Done { .. }
        | Fact::Planned { .. }
        | Fact::Stubs { .. }
        | Fact::Stuck { .. }
        | Fact::OwnerAnswered
        | Fact::Prepared { .. }
        | Fact::OwnerReplied
        | Fact::ReviseJudgment { .. }
        | Fact::OwnerRevised { .. }
        | Fact::OwnerHeld
        | Fact::TakenUp
        | Fact::Pushed
        | Fact::ChecksPassed
        | Fact::ChecksFailed
        | Fact::BotWaitEnded { .. }
        | Fact::CommentsArrived(_)
        | Fact::Gate(_)
        | Fact::MergedOnGitHub
        | Fact::Committed { .. }
        | Fact::CommitFailed { .. }
        | Fact::DocumentUnscoped
        | Fact::PushRefused
        | Fact::PushConflict { .. }
        | Fact::PullClosed
        | Fact::Stopped { .. }
        | Fact::Resume
        | Fact::RecoveryFailed
        | Fact::Canceled => vec![],
    }
}

/// The issue ends without merging: its pull request closes with its branch kept, the tracker
/// records why, and the issues that wait on it learn of it. Its app and checkout go with the
/// release every ending owes.
fn drop_issue(s: &mut IssueState) -> Vec<Action> {
    s.stage = Stage::Dropped;
    vec![
        Action::ClosePull,
        Action::CloseOnTracker,
        Action::NotifyDependents,
    ]
}

/// The owner's cancel ends any issue that has not ended, a held one included.
fn canceled(s: &mut IssueState) -> Vec<Action> {
    if s.stage.has_ended() {
        return vec![];
    }
    drop_issue(s)
}

fn gate(s: &mut IssueState, wait: &crate::gate::Wait) -> Vec<Action> {
    use crate::gate::{Return, Wait as G};
    match wait {
        G::Return(Return::Push) => {
            s.stage = Stage::Pushing;
            s.base_due = true;
            vec![Action::Push]
        }
        G::Return(Return::Ci) => {
            s.stage = Stage::Ci;
            vec![]
        }
        G::Return(Return::Approvals) => {
            s.stage = Stage::WaitingReview;
            vec![]
        }
        G::HoldForOwner(_) => {
            s.stage = Stage::HeldForOwner;
            vec![Action::RequestApproval]
        }
        G::ReadyForOwner => {
            s.stage = Stage::ReadyForOwner;
            vec![Action::NotifyReadyForOwner]
        }
        G::GitHubBlocks => {
            s.stage = Stage::BlockedOnGitHub;
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::{Return, Wait as G};
    use serde_json::{Value, json};

    fn step_named(name: &str) -> Step {
        name.parse().unwrap()
    }

    fn running(name: &str) -> Stage {
        Stage::running(step_named(name))
    }

    fn output(step: &str, value: Value) -> StepOutput {
        StepOutput::parse(step_named(step), value).unwrap()
    }

    fn done(step: &str, value: Value) -> Fact {
        Fact::Done {
            step: step_named(step),
            unit: None,
            output: output(step, value),
        }
    }

    fn reviewed(review: &str, value: Value) -> Fact {
        let r = Review::try_from(review.to_owned()).unwrap();
        Fact::Done {
            step: r.step(),
            unit: r.unit(),
            output: StepOutput::parse(r.step(), value).unwrap(),
        }
    }

    /// The actions as short names: filed steps (a code review with its unit), commits, the rest.
    fn names(actions: &[Action]) -> Vec<String> {
        actions
            .iter()
            .map(|a| match a {
                Action::File(f) => match f.unit {
                    Some(u) => format!("{}/{u}", f.step),
                    None => f.step.to_string(),
                },
                Action::Commit { after } => format!("commit after {after}"),
                Action::RecordReviewRound { number } => format!("round {number} ended"),
                Action::Push
                | Action::AskOwner
                | Action::RequestApproval
                | Action::WaitForBots
                | Action::AnswerComments
                | Action::RunGate
                | Action::NotifyReadyForOwner
                | Action::CloseOnTracker
                | Action::ClosePull
                | Action::StartOnTracker
                | Action::NotifyDependents
                | Action::ReportStopped
                | Action::RequestRecovery => format!("{a:?}"),
            })
            .collect()
    }

    /// The next state and actions for `fact`, with a commit the actions ask for made at once, as
    /// the daemon makes it, and what follows it.
    fn step(s: &IssueState, fact: &Fact, limits: Limits) -> (IssueState, Vec<Action>) {
        let (n, mut actions) = next(s, fact, limits);
        if let Some(Action::Commit { after }) = actions.last().cloned() {
            let (n, more) = next(&n, &Fact::Committed { after }, limits);
            actions.extend(more);
            return (n, actions);
        }
        (n, actions)
    }

    /// Applies each fact in turn and checks the actions it produces.
    fn drive(mut s: IssueState, steps: Vec<(Fact, Vec<&str>)>, limits: Limits) -> IssueState {
        for (i, (fact, expected)) in steps.into_iter().enumerate() {
            let (n, actions) = step(&s, &fact, limits);
            assert_eq!(
                names(&actions),
                expected,
                "fact {i}: {fact:?} at {:?}",
                s.stage
            );
            s = n;
        }
        s
    }

    fn requirements(scale: &str) -> Fact {
        done(
            "requirements",
            json!({
                "scopeEvidence": {"affectedFiles": ["src/export.ts"], "affectedLayers": ["backend"],
                    "executionRoute": {"status": "evident"}},
                "costEvidence": {"drivers": [], "unknowns": []},
                "convergence": {"outcome": "A customer downloads every order as one CSV file.",
                    "requirements": [], "nonGoals": []},
                "structuralScale": scale,
                "decision": "proceed"
            }),
        )
    }

    fn scope_check(scale: &str, ui_spec: bool, adr: bool) -> Fact {
        let points = if adr {
            json!([{"question": "Queue or cron", "answer": "cron"}])
        } else {
            json!([])
        };
        done(
            "scope-check",
            json!({"decision": "proceed", "structuralScale": scale, "uiSpec": ui_spec,
                   "adrDecisionPoints": points}),
        )
    }

    fn document(step: &str) -> Fact {
        done(
            step,
            json!({"status": "completed", "documentType": "DesignDoc", "path": "docs/design/x.md"}),
        )
    }

    fn doc_pass(step: &str) -> Fact {
        done(
            step,
            json!({"metadata": {"doc_type": "DesignDoc"}, "verdict": {"decision": "pass"}, "issues": []}),
        )
    }

    fn doc_issues(step: &str) -> Fact {
        done(
            step,
            json!({"verdict": {"decision": "needs_revision"},
                   "issues": [{"id": "I001", "description": "d", "correction": "c"}]}),
        )
    }

    fn doc_reconciled(step: &str, status: &str) -> Fact {
        done(
            step,
            json!({"verdict": {"decision": "pass"}, "prior_feedback_reconciliation":
                   [{"id": "I001", "prior_disposition": "apply", "status": status, "evidence": "e"}]}),
        )
    }

    fn quality_of(step: &str) -> Fact {
        done(
            step,
            json!({"status": "pass", "summary": "s", "checksPerformed": {}, "fixesApplied": []}),
        )
    }

    fn synced(status: &str) -> Fact {
        done(
            "design-sync",
            json!({"sync_status": status, "total_conflicts": 0}),
        )
    }

    fn implemented(test_review: bool) -> Fact {
        done(
            "implement",
            json!({"status": "completed", "taskName": "t", "changeSummary": "Export orders as CSV",
                   "testsAdded": [], "requiresTestReview": test_review, "newTestsPassed": true}),
        )
    }

    fn quality(status: &str) -> Fact {
        done(
            "quality",
            json!({"status": status, "summary": "s", "checksPerformed": {}, "fixesApplied": []}),
        )
    }

    fn code_pass() -> Value {
        json!({"verdict": "pass", "findings": [], "limitations": []})
    }

    fn code_findings() -> Value {
        json!({"verdict": "needs-improvement", "findings": [{"id": "F001", "location": "a.ts:1"}]})
    }

    fn security_pass() -> Value {
        json!({"status": "pass", "summary": "s", "findings": []})
    }

    fn security_findings() -> Value {
        json!({"status": "needs_revision", "summary": "s", "findings": [{"id": "S001"}]})
    }

    /// The document's author, in update mode, with its judgment of the findings it was handed.
    fn revised(step: &str, dispositions: &Value) -> Fact {
        done(
            step,
            json!({"status": "completed", "documentType": "DesignDoc", "path": "docs/design/x.md",
                   "dispositions": dispositions}),
        )
    }

    /// The executor's `review-response`, with its judgment of the findings it was handed.
    fn answered(dispositions: &Value) -> Fact {
        done(
            "review-response",
            json!({"status": "completed", "taskName": "t", "changeSummary": "Escape commas",
                   "requiresTestReview": false, "dispositions": dispositions}),
        )
    }

    fn apply(id: &str, review: Option<&str>) -> Value {
        let mut d = json!({"id": id, "disposition": "apply", "reason": "a.ts:1 breaks AC-1"});
        if let Some(r) = review {
            d["review"] = json!(r);
        }
        d
    }

    fn decline(id: &str, review: &str) -> Value {
        json!({"id": id, "disposition": "decline", "reason": "optional hardening", "review": review})
    }

    fn planned_tasks(tasks: usize) -> Vec<PlannedTask> {
        (1..=tasks)
            .map(|i| PlannedTask {
                path: format!("tasks/plan-task-{i:02}.md"),
            })
            .collect()
    }

    fn planned(tasks: usize, units: usize) -> Fact {
        Fact::Planned {
            tasks: planned_tasks(tasks),
            units: (0..units).map(|u| vec![u]).collect(),
        }
    }

    fn at(stage: Stage) -> IssueState {
        IssueState {
            stage,
            ..IssueState::new("ACME-1")
        }
    }

    const ROUND: [&str; 4] = [
        "commit after quality",
        "code-review/1",
        "security-review",
        "scope-review",
    ];

    #[test]
    fn a_small_issue_goes_from_requirements_to_implementation_and_parallel_reviews() {
        let s = drive(
            at(Stage::Queued),
            vec![
                (
                    Fact::DependenciesMerged,
                    vec!["StartOnTracker", "requirements"],
                ),
                (requirements("small"), vec!["implement"]),
                (implemented(false), vec!["quality"]),
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("code-review/1", code_pass()), vec![]),
                (
                    reviewed("security-review", security_pass()),
                    vec!["round 1 ended", "Push"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(s.stage, Stage::Pushing);
    }

    #[test]
    fn a_small_issue_whose_evidence_gate_is_unresolved_is_analyzed_and_scoped_first() {
        drive(
            at(running("requirements")),
            vec![
                (requirements("unresolved"), vec!["codebase-analysis"]),
                (
                    done("codebase-analysis", json!({"analysisScope": {}})),
                    vec!["scope-check"],
                ),
                (scope_check("small", false, false), vec!["implement"]),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_medium_issue_runs_design_planning_and_each_task_before_one_quality_run() {
        let s = drive(
            at(running("requirements")),
            vec![
                (requirements("medium"), vec!["codebase-analysis"]),
                (done("codebase-analysis", json!({})), vec!["scope-check"]),
                (scope_check("medium", false, false), vec!["design"]),
                (document("design"), vec!["design-review"]),
                (doc_pass("design-review"), vec!["design-sync"]),
                (
                    synced("SKIPPED"),
                    vec!["commit after design-sync", "test-design"],
                ),
                (
                    done(
                        "test-design",
                        json!({"status": "completed", "feature": "f",
                        "generatedFiles": {"integration": "tests/export.int.test.ts", "fixtureE2e": null, "serviceE2e": null}}),
                    ),
                    vec!["work-plan"],
                ),
                (document("work-plan"), vec!["plan-review"]),
                (doc_pass("plan-review"), vec!["decompose"]),
                (
                    done(
                        "decompose",
                        json!({"status": "completed",
                               "paths": ["tasks/plan-task-01.md", "tasks/plan-task-02.md"]}),
                    ),
                    vec![],
                ),
                (planned(2, 1), vec!["implement"]),
                (implemented(false), vec!["implement"]),
                (implemented(false), vec!["quality"]),
                (quality("pass"), ROUND.to_vec()),
            ],
            Limits::default(),
        );
        assert_eq!(s.task, 1);
    }

    #[test]
    fn a_large_issue_has_its_prd_reviewed_and_approved_before_analysis() {
        let s = drive(
            at(running("requirements")),
            vec![
                (requirements("large"), vec!["prd"]),
                (
                    done(
                        "prd",
                        json!({"status": "completed", "question": "Should archived orders be exported?"}),
                    ),
                    vec!["AskOwner"],
                ),
                (Fact::OwnerAnswered, vec!["prd"]),
                (document("prd"), vec!["prd-review"]),
                (
                    doc_pass("prd-review"),
                    vec!["commit after prd-review", "RequestApproval"],
                ),
                (Fact::OwnerAnswered, vec!["codebase-analysis"]),
                (done("codebase-analysis", json!({})), vec!["scope-check"]),
                (scope_check("large", false, false), vec!["design"]),
            ],
            Limits::default(),
        );
        assert!(s.documents.prd_approved);
    }

    #[test]
    fn a_small_change_to_what_a_prd_states_updates_the_prd_and_waits_for_its_approval() {
        let updating = done(
            "requirements",
            json!({
                "scopeEvidence": {"affectedFiles": ["src/export.ts"], "affectedLayers": ["backend"],
                    "executionRoute": {"status": "evident"}},
                "costEvidence": {"drivers": [], "unknowns": []},
                "convergence": {"outcome": "Exports include archived orders.",
                    "requirements": [], "nonGoals": []},
                "structuralScale": "small",
                "decision": "proceed",
                "prdUpdates": ["docs/prd/export-prd.md"]
            }),
        );
        let s = drive(
            at(running("requirements")),
            vec![
                (updating, vec!["prd"]),
                (document("prd"), vec!["prd-review"]),
                (
                    doc_pass("prd-review"),
                    vec!["commit after prd-review", "RequestApproval"],
                ),
                (Fact::OwnerAnswered, vec!["implement"]),
            ],
            Limits::default(),
        );
        assert!(s.documents.prd_approved);
    }

    #[test]
    fn a_medium_change_to_what_two_prds_state_updates_them_first() {
        let updating = done(
            "requirements",
            json!({
                "scopeEvidence": {"affectedFiles": ["src/export.ts", "src/report.ts"],
                    "affectedLayers": ["backend"], "executionRoute": {"status": "evident"}},
                "costEvidence": {"drivers": [], "unknowns": []},
                "convergence": {"outcome": "Exports and reports include archived orders.",
                    "requirements": [], "nonGoals": []},
                "structuralScale": "medium",
                "decision": "proceed",
                "prdUpdates": ["docs/prd/export-prd.md", "docs/prd/oven-spring-prd.md"]
            }),
        );
        drive(
            at(running("requirements")),
            vec![(updating, vec!["prd"])],
            Limits::default(),
        );
    }

    #[test]
    fn an_issue_first_found_large_after_its_prd_updates_were_approved_has_its_own_prd_approved() {
        let mut updating = serde_json::from_value::<serde_json::Map<_, _>>(json!({
            "scopeEvidence": {}, "costEvidence": {},
            "convergence": {"outcome": "o", "requirements": [], "nonGoals": []},
            "decision": "proceed",
            "prdUpdates": ["docs/prd/export-prd.md"]
        }))
        .unwrap();
        let prd_approved = |then: &'static str| {
            vec![
                (document("prd"), vec!["prd-review"]),
                (
                    doc_pass("prd-review"),
                    vec!["commit after prd-review", "RequestApproval"],
                ),
                (Fact::OwnerAnswered, vec![then]),
                (done("codebase-analysis", json!({})), vec!["scope-check"]),
            ]
        };
        for scale in ["unresolved", "medium"] {
            updating.insert("structuralScale".into(), json!(scale));
            let requirements = done("requirements", serde_json::Value::Object(updating.clone()));
            let mut facts = vec![(requirements, vec!["prd"])];
            facts.extend(prd_approved("codebase-analysis"));
            facts.push((scope_check("large", false, false), vec!["prd"]));
            let s = drive(at(running("requirements")), facts, Limits::default());
            assert!(!s.documents.prd_approved, "{scale}");

            let mut facts = prd_approved("codebase-analysis");
            facts.push((scope_check("large", false, false), vec!["design"]));
            let s = drive(s, facts, Limits::default());
            assert!(s.documents.prd_approved, "{scale}");
        }
    }

    #[test]
    fn a_large_change_is_reviewed_by_unit_three_at_a_time_with_one_security_review() {
        let s = IssueState {
            units: 5,
            ..at(running("quality"))
        };
        let s = drive(
            s,
            vec![
                (
                    quality("pass"),
                    vec![
                        "commit after quality",
                        "code-review/1",
                        "code-review/2",
                        "code-review/3",
                        "security-review",
                        "scope-review",
                    ],
                ),
                (reviewed("scope-review", code_pass()), vec![]),
                (
                    reviewed("code-review/2", code_pass()),
                    vec!["code-review/4"],
                ),
                (reviewed("security-review", security_pass()), vec![]),
                (
                    reviewed("code-review/1", code_pass()),
                    vec!["code-review/5"],
                ),
                (reviewed("code-review/3", code_pass()), vec![]),
                (reviewed("code-review/4", code_pass()), vec![]),
            ],
            Limits::default(),
        );
        let (_, actions) = next(
            &s,
            &reviewed("code-review/5", code_pass()),
            Limits::default(),
        );
        assert_eq!(names(&actions), ["round 1 ended", "Push"]);
    }

    #[test]
    fn an_older_prototype_approval_still_gets_ui_evidence_without_a_second_approval() {
        let mut state = at(Stage::AwaitingApproval {
            of: Approve::Prototype,
        });
        state.documents.ui_spec = true;
        let mut saved = serde_json::to_value(state).unwrap();
        saved["documents"]
            .as_object_mut()
            .unwrap()
            .remove("ui_order");
        drive(
            serde_json::from_value(saved).unwrap(),
            vec![
                (Fact::OwnerAnswered, vec!["ui-analysis"]),
                (done("ui-analysis", json!({})), vec!["ui-spec"]),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_new_screen_and_an_owner_answered_decision_add_the_ui_spec_and_adr_before_design() {
        drive(
            at(running("scope-check")),
            vec![
                (scope_check("medium", true, true), vec!["ui-analysis"]),
                (done("ui-analysis", json!({})), vec!["prototype"]),
                (
                    done(
                        "prototype",
                        json!({"path": "docs/ui-spec/assets/orders/prototype.html"}),
                    ),
                    vec!["RequestApproval"],
                ),
                (Fact::OwnerAnswered, vec!["ui-spec"]),
                (document("ui-spec"), vec!["ui-spec-review"]),
                (
                    doc_pass("ui-spec-review"),
                    vec!["commit after ui-spec-review", "adr"],
                ),
                (document("adr"), vec!["adr-review"]),
                (
                    doc_pass("adr-review"),
                    vec!["commit after adr-review", "design"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_design_that_adds_an_approval_category_waits_for_the_owner_and_keeps_it_held_for_the_merge()
    {
        let s = drive(
            at(running("design")),
            vec![
                (
                    done(
                        "design",
                        json!({"status": "completed", "documentType": "DesignDoc",
                        "path": "docs/design/x.md", "approvals": ["schema"]}),
                    ),
                    vec!["design-review"],
                ),
                (doc_pass("design-review"), vec!["design-sync"]),
                (
                    synced("NO_CONFLICTS"),
                    vec!["commit after design-sync", "RequestApproval"],
                ),
                (Fact::OwnerAnswered, vec!["test-design"]),
            ],
            Limits::default(),
        );
        assert_eq!(s.approvals, vec![Approval::Schema]);
    }

    #[test]
    fn a_kind_a_person_reviews_the_code_review_names_joins_what_the_design_declared() {
        let mut start = at(running("quality"));
        start.approvals = vec![Approval::Schema];
        let s = drive(
            start,
            vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (
                    reviewed(
                        "code-review/1",
                        json!({"verdict": "pass", "findings": [], "approvals": ["payments", "schema"]}),
                    ),
                    vec![],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(
            s.approvals,
            vec![Approval::Schema, Approval::Named("payments".into())]
        );
    }

    #[test]
    fn a_design_that_touches_only_what_a_person_reviews_goes_on_and_keeps_it_held_for_the_merge() {
        let s = drive(
            at(running("design")),
            vec![
                (
                    done(
                        "design",
                        json!({"status": "completed", "documentType": "DesignDoc",
                        "path": "docs/design/x.md", "approvals": ["payments"]}),
                    ),
                    vec!["design-review"],
                ),
                (doc_pass("design-review"), vec!["design-sync"]),
                (
                    synced("NO_CONFLICTS"),
                    vec!["commit after design-sync", "test-design"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(s.approvals, vec![Approval::Named("payments".into())]);
    }

    #[test]
    fn the_executor_judges_the_whole_round_and_only_the_owner_of_an_applied_finding_rechecks() {
        let s = drive(
            at(running("quality")),
            vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("code-review/1", code_findings()), vec![]),
                (
                    reviewed("security-review", security_pass()),
                    vec!["round 1 ended", "review-response"],
                ),
                (
                    answered(&json!([apply("F001", Some("code-review/1"))])),
                    vec!["quality"],
                ),
                // The security review passed and is retained: rerun-check judges the diff.
                (
                    quality("pass"),
                    vec!["commit after quality", "code-review/1", "rerun-check"],
                ),
                (
                    reviewed(
                        "code-review/1",
                        json!({"verdict": "pass", "prior_feedback_reconciliation":
                        [{"id": "F001", "prior_disposition": "apply", "status": "resolved", "evidence": "e"}]}),
                    ),
                    vec![],
                ),
                (
                    done("rerun-check", json!({"rerun": []})),
                    vec!["round 2 ended", "Push"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(s.round, Round::default());
    }

    #[test]
    fn a_scope_only_fix_checks_retained_passes_or_finishes_if_none_remain() {
        for (passed, next_step) in [
            (BTreeSet::from([Review::SecurityReview]), "rerun-check"),
            (BTreeSet::new(), "Push"),
        ] {
            let state = IssueState {
                correction: Some(Correction::Round),
                round: Round {
                    number: 1,
                    correcting: [Review::ScopeReview].into(),
                    passed,
                    ..Round::default()
                },
                ..at(running("quality"))
            };
            drive(
                state,
                vec![(quality("pass"), vec!["commit after quality", next_step])],
                Limits::default(),
            );
        }
    }

    #[test]
    fn findings_from_both_reviews_get_one_correction_and_both_recheck() {
        drive(
            at(running("quality")),
            vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("security-review", security_findings()), vec![]),
                (
                    reviewed("code-review/1", code_findings()),
                    vec!["round 1 ended", "review-response"],
                ),
                (
                    answered(&json!([
                        apply("F001", Some("code-review/1")),
                        apply("S001", Some("security-review"))
                    ])),
                    vec!["quality"],
                ),
                (
                    quality("pass"),
                    vec!["commit after quality", "code-review/1", "security-review"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_review_whose_findings_are_all_declined_is_not_corrected_or_rerun() {
        drive(
            at(running("quality")),
            vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("security-review", security_findings()), vec![]),
                (
                    reviewed("code-review/1", code_findings()),
                    vec!["round 1 ended", "review-response"],
                ),
                (
                    answered(&json!([
                        decline("F001", "code-review/1"),
                        apply("S001", Some("security-review"))
                    ])),
                    vec!["quality"],
                ),
                (
                    quality("pass"),
                    vec!["commit after quality", "security-review"],
                ),
            ],
            Limits::default(),
        );
        let (s, actions) = next(
            &IssueState {
                correction: Some(Correction::Round),
                ..at(running("review-response"))
            },
            &answered(&json!([decline("F001", "code-review/1")])),
            Limits::default(),
        );
        assert_eq!(
            (names(&actions), s.stage),
            (vec!["Push".to_owned()], Stage::Pushing)
        );
    }

    #[test]
    fn a_pre_upgrade_delegation_is_completed_by_the_executor_before_pr_comments_are_answered() {
        drive(
            at(Stage::WaitingReview),
            vec![
                (
                    Fact::CommentsArrived(NewComments::default()),
                    vec!["review-response"],
                ),
                (
                    answered(
                        &json!([{"id": "doc", "disposition": "apply", "owner": "author",
                    "reason": "left for the author"}]),
                    ),
                    vec!["review-response"],
                ),
                (answered(&json!([apply("doc", None)])), vec!["quality"]),
                (quality("pass"), vec!["commit after quality", "Push"]),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn rerun_check_reruns_only_the_passed_reviews_it_names() {
        let s = IssueState {
            correction: Some(Correction::Round),
            stage: Stage::Reviewing,
            round: Round {
                rerun_check: true,
                passed: [Review::SecurityReview].into(),
                ..Round::default()
            },
            ..IssueState::new("ACME-1")
        };
        drive(
            s,
            vec![
                (
                    done(
                        "rerun-check",
                        json!({"rerun": [{"review": "security-review", "implementationFiles": ["src/auth.ts"]}]}),
                    ),
                    vec!["security-review"],
                ),
                (
                    reviewed("security-review", security_pass()),
                    vec!["round 1 ended", "Push"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn an_applied_finding_maintained_through_two_corrections_goes_to_the_lead() {
        let s = drive(
            at(running("design")),
            vec![
                (document("design"), vec!["design-review"]),
                (doc_issues("design-review"), vec!["design"]),
                (
                    revised("design", &json!([apply("I001", None)])),
                    vec!["design-review"],
                ),
                (
                    doc_reconciled("design-review", "maintained"),
                    vec!["design"],
                ),
                (
                    revised("design", &json!([apply("I001", None)])),
                    vec!["design-review"],
                ),
                (
                    doc_reconciled("design-review", "maintained"),
                    vec!["exception"],
                ),
            ],
            Limits::default(),
        );
        assert_unsettled(&s, "design-review", &["design-review"]);
    }

    /// The lead has the issue because reviews still had findings, which `feedback` names.
    fn assert_unsettled(s: &IssueState, step: &str, feedback: &[&str]) {
        assert_eq!(
            s.stage,
            Stage::Exception {
                cause: Cause::Unsettled {
                    step: step_named(step),
                },
                resume: None,
            }
        );
        assert_eq!(
            s.feedback(),
            feedback.iter().map(|f| step_named(f)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_document_review_past_the_owners_round_limit_goes_to_the_lead() {
        let s = drive(
            at(running("design")),
            vec![
                (document("design"), vec!["design-review"]),
                (doc_issues("design-review"), vec!["design"]),
                (
                    revised("design", &json!([apply("I001", None)])),
                    vec!["exception"],
                ),
            ],
            Limits {
                review_rounds: Some(0),
                fix_ci_rounds: None,
                escalation: None,
            },
        );
        assert_unsettled(&s, "design-review", &["design-review"]);
    }

    #[test]
    fn a_blocked_check_still_goes_to_the_lead_as_a_step_that_could_not_finish() {
        let s = drive(
            at(running("decompose")),
            vec![
                (planned(1, 1), vec!["implement"]),
                (implemented(true), vec!["test-review"]),
                (
                    done(
                        "test-review",
                        json!({"status": "blocked", "testFiles": [], "reviewBasis": "skeleton"}),
                    ),
                    vec!["exception"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(
            s.stage,
            Stage::Exception {
                cause: Cause::Step {
                    step: step_named("test-review"),
                },
                resume: None,
            }
        );
        assert_eq!(s.feedback(), []);
    }

    #[test]
    fn an_exception_saved_before_reviews_could_be_unsettled_loads_as_a_step_that_could_not_finish()
    {
        let stage: Stage = serde_json::from_value(json!(
            {"cause": {"cause": "step", "step": "design-review"}, "resume": null, "stage": "exception"}
        ))
        .unwrap();
        assert_eq!(
            stage,
            Stage::Exception {
                cause: Cause::Step {
                    step: Step::DesignReview,
                },
                resume: None,
            }
        );
    }

    #[test]
    fn a_document_check_is_complete_when_its_findings_are_resolved_or_declined() {
        for disposition in ["apply", "decline"] {
            drive(
                at(running("design")),
                vec![
                    (document("design"), vec!["design-review"]),
                    (doc_issues("design-review"), vec!["design"]),
                    (
                        revised("design", &json!([apply("I001", None)])),
                        vec!["design-review"],
                    ),
                    (
                        doc_reconciled("design-review", "resolved"),
                        vec!["design-sync"],
                    ),
                    (synced("CONFLICTS_FOUND"), vec!["design"]),
                    (
                        revised(
                            "design",
                            &json!([{"id": "C001", "disposition": disposition, "reason": "the documents now agree"}]),
                        ),
                        vec!["commit after design-sync", "test-design"],
                    ),
                ],
                Limits::default(),
            );
        }
    }

    #[test]
    fn a_task_that_changed_integration_tests_has_them_reviewed_before_the_next_task() {
        let s = drive(
            at(running("decompose")),
            vec![
                (planned(2, 1), vec!["implement"]),
                (implemented(true), vec!["test-review"]),
                (
                    done(
                        "test-review",
                        json!({"status": "needs_revision", "testFiles": ["a.int.test.ts"],
                        "reviewBasis": "skeleton", "qualityIssues": [{"id": "T001"}]}),
                    ),
                    vec!["review-response"],
                ),
                (answered(&json!([apply("T001", None)])), vec!["test-review"]),
                (
                    done(
                        "test-review",
                        json!({"status": "pass", "testFiles": [], "reviewBasis": "skeleton",
                        "prior_feedback_reconciliation": [{"id": "T001", "prior_disposition": "apply", "status": "resolved", "evidence": "e"}]}),
                    ),
                    vec!["implement"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(s.task, 1);
    }

    #[test]
    fn stubs_send_their_owning_tasks_back_and_the_quality_run_follows_them() {
        drive(
            at(running("decompose")),
            vec![
                (planned(3, 1), vec!["implement"]),
                (implemented(false), vec!["implement"]),
                (implemented(false), vec!["implement"]),
                (implemented(false), vec!["quality"]),
                (quality("stub_detected"), vec![]),
                (Fact::Stubs { tasks: vec![0] }, vec!["implement"]),
                (implemented(false), vec!["quality"]),
            ],
            Limits::default(),
        );
        let (_, actions) = next(
            &at(running("quality")),
            &Fact::Stubs { tasks: vec![] },
            Limits::default(),
        );
        assert_eq!(names(&actions), ["implement"]);
    }

    #[test]
    fn a_new_task_list_starts_at_its_first_task_or_goes_to_quality_when_empty() {
        for (tasks, first) in [
            (1, Step::Implement),
            (3, Step::Implement),
            (0, Step::Quality),
        ] {
            let (s, actions) = step(
                &at(running("decompose")),
                &planned(tasks, 1),
                Limits::default(),
            );
            assert_eq!(
                (names(&actions), s.task, s.tasks.len()),
                (vec![first.to_string()], 0, tasks),
                "{tasks} tasks"
            );
        }

        let mid_redo = IssueState {
            tasks: planned_tasks(3),
            task: 1,
            redo: vec![2],
            redoing: true,
            ..at(running("decompose"))
        };
        let (s, actions) = step(&mid_redo, &planned(2, 1), Limits::default());
        assert_eq!(names(&actions), ["implement"]);
        assert_eq!((s.task, s.redo.clone(), s.redoing), (0, vec![], false));
        let filed = calls_for(&s);
        assert_eq!(filed[0].task, Some(0));
    }

    #[test]
    fn a_replan_keeps_the_installed_task_list_until_the_new_one_is_planned() {
        let s = IssueState {
            tasks: planned_tasks(2),
            task: 1,
            ..at(Stage::Exception {
                cause: Cause::Step {
                    step: Step::Implement,
                },
                resume: None,
            })
        };
        let s = drive(
            s,
            vec![(
                done("exception", json!({"action": "replan", "note": "n"})),
                vec!["work-plan"],
            )],
            Limits::default(),
        );
        assert_eq!(s.tasks, planned_tasks(2));
        let s = drive(
            s,
            vec![
                (document("work-plan"), vec!["plan-review"]),
                (doc_pass("plan-review"), vec!["decompose"]),
                (planned(1, 1), vec!["implement"]),
            ],
            Limits::default(),
        );
        assert_eq!((s.tasks, s.task), (planned_tasks(1), 0));
    }

    #[test]
    fn a_rounds_design_sync_redesigned_by_the_lead_returns_to_the_rechecks_without_a_new_plan() {
        let state = IssueState {
            correction: Some(Correction::Round),
            check: Some(Check::DesignSync),
            review_round: 1,
            tasks: planned_tasks(2),
            task: 1,
            round: Round {
                number: 1,
                correcting: [Review::CodeReview { unit: 1 }].into(),
                ..Round::default()
            },
            ..at(running("design-sync"))
        };
        drive(
            state,
            vec![
                (
                    Fact::Stuck {
                        step: Step::DesignSync,
                        unit: None,
                    },
                    vec!["exception"],
                ),
                (
                    done("exception", json!({"action": "redesign", "note": "n"})),
                    vec!["design"],
                ),
                (
                    revised("design", &json!([apply("C001", None)])),
                    vec!["commit after design-sync", "code-review/1"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn stubs_after_a_round_correction_are_completed_in_review_and_the_rechecks_follow() {
        // A small issue (no task files) and a planned one: the incomplete work is implemented
        // again without a test review, and the quality run leads to the round's rechecks.
        for tasks in [0, 2] {
            let mut s = IssueState {
                tasks: planned_tasks(tasks),
                ..at(running("quality"))
            };
            let steps = vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("code-review/1", code_findings()), vec![]),
                (
                    reviewed("security-review", security_pass()),
                    vec!["round 1 ended", "review-response"],
                ),
                (
                    answered(&json!([apply("F001", Some("code-review/1"))])),
                    vec!["quality"],
                ),
                (quality("stub_detected"), vec![]),
                (Fact::Stubs { tasks: vec![0] }, vec!["implement"]),
                (implemented(true), vec!["quality"]),
                (
                    quality("pass"),
                    vec!["commit after quality", "code-review/1", "rerun-check"],
                ),
            ];
            for (i, (fact, expected)) in steps.into_iter().enumerate() {
                let (n, actions) = step(&s, &fact, Limits::default());
                assert_eq!(
                    names(&actions),
                    expected,
                    "{tasks} tasks, fact {i}: {fact:?}"
                );
                if i >= 3 {
                    assert_eq!(
                        n.phase(),
                        Some(crate::phase::Phase::Review),
                        "{tasks} tasks, fact {i}"
                    );
                }
                s = n;
            }
        }
    }

    #[test]
    fn a_comment_correction_completed_through_a_test_reviewed_task_is_pushed_without_a_review_round()
     {
        let mut s = IssueState {
            tasks: planned_tasks(2),
            task: 1,
            ..at(Stage::WaitingBots)
        };
        let steps = vec![
            (
                Fact::BotWaitEnded {
                    comments: Some(NewComments::default()),
                },
                vec!["review-response"],
            ),
            (
                answered(&json!([apply("review-comment-1", None)])),
                vec!["quality"],
            ),
            (quality("stub_detected"), vec![]),
            (Fact::Stubs { tasks: vec![0] }, vec!["implement"]),
            (implemented(true), vec!["test-review"]),
            (
                done(
                    "test-review",
                    json!({"status": "needs_revision", "testFiles": ["a.int.test.ts"],
                    "reviewBasis": "skeleton", "qualityIssues": [{"id": "T001"}]}),
                ),
                vec!["review-response"],
            ),
            (answered(&json!([apply("T001", None)])), vec!["test-review"]),
            (
                done(
                    "test-review",
                    json!({"status": "pass", "testFiles": [], "reviewBasis": "skeleton",
                    "prior_feedback_reconciliation": [{"id": "T001", "prior_disposition": "apply", "status": "resolved", "evidence": "e"}]}),
                ),
                vec!["quality"],
            ),
            (quality("pass"), vec!["commit after quality", "Push"]),
        ];
        for (i, (fact, expected)) in steps.into_iter().enumerate() {
            let (n, actions) = step(&s, &fact, Limits::default());
            assert_eq!(names(&actions), expected, "fact {i}: {fact:?}");
            if matches!(n.stage, Stage::Running { .. }) {
                assert_eq!(n.phase(), Some(crate::phase::Phase::Merge), "fact {i}");
            }
            s = n;
        }
        assert_eq!(
            (s.stage, s.correction, s.check),
            (Stage::Pushing, None, None)
        );
    }

    /// A state as an earlier version saved it: `origin` and `after` in place of `correction`.
    fn saved_by_an_earlier_version(state: &IssueState, origin: Value, after: Value) -> IssueState {
        let mut saved = serde_json::to_value(state).unwrap();
        let fields = saved.as_object_mut().unwrap();
        fields.remove("correction");
        fields.insert("origin".into(), origin);
        fields.insert("after".into(), after);
        serde_json::from_value(saved).unwrap()
    }

    #[test]
    fn an_issue_saved_by_the_previous_version_loads_with_its_correction_and_check() {
        // Written by hand in the previous version's format, so a field this version adds cannot
        // slip into the record unnoticed.
        let saved = json!({
            "key": "ACME-1",
            "stage": {"stage": "running", "step": "test-review"},
            "scale": null,
            "documents": {"ui_spec": false, "adr": false, "prd_approved": false},
            "approvals": [],
            "tasks": [{"path": "tasks/plan-task-01.md"}],
            "task": 0,
            "redo": [0],
            "redoing": true,
            "units": 1,
            "origin": "test-review",
            "check": "test-review",
            "after": {"correction": "pr-comments"},
            "attempts": 0,
            "refused": null,
            "round": {"number": 1, "pending": [], "queued": [], "rerun_check": false,
                "findings": [], "maintained": [], "passed": [], "correcting": [],
                "stuck": null, "kept": 0},
            "review_round": 1,
            "fix_ci_round": 0,
            "pr": 62
        });
        let read: IssueState = serde_json::from_value(saved).unwrap();
        assert_eq!(
            (
                read.stage,
                read.correction,
                read.check,
                read.redoing,
                read.pr
            ),
            (
                running("test-review"),
                Some(Correction::PrComments),
                Some(Check::TestReview),
                true,
                Some(62)
            )
        );
    }

    #[test]
    fn a_saved_correction_is_read_from_the_fields_an_earlier_version_wrote() {
        let cases = [
            (
                json!("test-review"),
                json!({"correction": "pr-comments"}),
                Some(Correction::PrComments),
            ),
            (
                json!(null),
                json!({"correction": "round"}),
                Some(Correction::Round),
            ),
            (
                json!("document"),
                json!("return-to-round"),
                Some(Correction::Round),
            ),
            (json!("round"), json!(null), Some(Correction::Round)),
            (
                json!("pr-comments"),
                json!(null),
                Some(Correction::PrComments),
            ),
            (json!("document"), json!(null), None),
            (json!("test-review"), json!("next-task"), None),
            (json!(null), json!(null), None),
        ];
        let state = IssueState::new("ACME-1");
        for (origin, after, correction) in cases {
            let read = saved_by_an_earlier_version(&state, origin.clone(), after.clone());
            assert_eq!(
                read.correction, correction,
                "origin {origin}, after {after}"
            );
        }
        for (origin, after, correction) in [
            (
                json!("round"),
                json!({"correction": "pr-comments"}),
                Some(Correction::PrComments),
            ),
            (json!("round"), json!("next-task"), Some(Correction::Round)),
            (
                json!("document"),
                json!("next-task"),
                Some(Correction::PrComments),
            ),
        ] {
            let mut saved = serde_json::to_value(IssueState {
                correction: Some(Correction::PrComments),
                ..state.clone()
            })
            .unwrap();
            let fields = saved.as_object_mut().unwrap();
            fields.insert("origin".into(), origin.clone());
            fields.insert("after".into(), after.clone());
            let read: IssueState = serde_json::from_value(saved).unwrap();
            assert_eq!(
                read.correction, correction,
                "origin {origin}, after {after}"
            );
        }
        let written = serde_json::to_value(IssueState {
            correction: Some(Correction::PrComments),
            ..state
        })
        .unwrap();
        assert_eq!(written["correction"], json!("pr-comments"));
        assert!(written.get("origin").is_none() && written.get("after").is_none());
        let read: IssueState = serde_json::from_value(written).unwrap();
        assert_eq!(read.correction, Some(Correction::PrComments));
    }

    #[test]
    fn a_test_review_names_its_redone_task_and_none_for_an_earlier_versions_whole_correction() {
        let legacy = saved_by_an_earlier_version(
            &IssueState {
                tasks: planned_tasks(2),
                task: 1,
                check: Some(Check::TestReview),
                review_round: 1,
                ..at(running("test-review"))
            },
            json!("test-review"),
            json!({"correction": "pr-comments"}),
        );
        assert_eq!(calls_for(&legacy)[0].task, None);

        let mut s = IssueState {
            tasks: planned_tasks(2),
            task: 1,
            ..at(Stage::WaitingBots)
        };
        for fact in [
            Fact::BotWaitEnded {
                comments: Some(NewComments::default()),
            },
            answered(&json!([apply("review-comment-1", None)])),
            quality("stub_detected"),
            Fact::Stubs { tasks: vec![0] },
        ] {
            s = step(&s, &fact, Limits::default()).0;
        }
        let (_, actions) = step(&s, &implemented(true), Limits::default());
        let filed: Vec<_> = actions
            .iter()
            .filter_map(|a| {
                if let Action::File(f) = a {
                    Some((f.step, f.task))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(filed, vec![(Step::TestReview, Some(0))]);
    }

    #[test]
    fn a_round_design_correction_saved_by_an_earlier_version_returns_to_the_rechecks_after_redesign()
     {
        let state = IssueState {
            check: Some(Check::DesignSync),
            review_round: 1,
            round: Round {
                number: 1,
                correcting: [Review::CodeReview { unit: 1 }].into(),
                ..Round::default()
            },
            ..at(running("design-sync"))
        };
        let saved =
            saved_by_an_earlier_version(&state, json!("document"), json!("return-to-round"));
        drive(
            saved,
            vec![
                (
                    Fact::Stuck {
                        step: Step::DesignSync,
                        unit: None,
                    },
                    vec!["exception"],
                ),
                (
                    done("exception", json!({"action": "redesign", "note": "n"})),
                    vec!["design"],
                ),
                (
                    revised("design", &json!([apply("C001", None)])),
                    vec!["commit after design-sync", "code-review/1"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_round_design_review_blocked_on_its_first_run_reviews_the_redesign_before_the_rechecks() {
        let state = IssueState {
            correction: Some(Correction::Round),
            round: Round {
                number: 1,
                correcting: [Review::CodeReview { unit: 1 }].into(),
                ..Round::default()
            },
            ..at(running("design"))
        };
        drive(
            state,
            vec![
                (
                    revised("design", &json!([apply("C001", None)])),
                    vec!["design-review"],
                ),
                (
                    Fact::Stuck {
                        step: Step::DesignReview,
                        unit: None,
                    },
                    vec!["exception"],
                ),
                (
                    done("exception", json!({"action": "redesign", "note": "n"})),
                    vec!["design"],
                ),
                (revised("design", &json!([])), vec!["design-review"]),
                (doc_pass("design-review"), vec!["design-sync"]),
                (
                    synced("SKIPPED"),
                    vec!["commit after design-sync", "code-review/1"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_design_sync_sent_back_to_the_author_after_corrected_review_findings_is_not_reviewed_again()
    {
        drive(
            at(running("design")),
            vec![
                (document("design"), vec!["design-review"]),
                (doc_issues("design-review"), vec!["design"]),
                (
                    revised("design", &json!([apply("I001", None)])),
                    vec!["design-review"],
                ),
                (
                    doc_reconciled("design-review", "resolved"),
                    vec!["design-sync"],
                ),
                (
                    Fact::Stuck {
                        step: Step::DesignSync,
                        unit: None,
                    },
                    vec!["exception"],
                ),
                (
                    done("exception", json!({"action": "redesign", "note": "n"})),
                    vec!["design"],
                ),
                (
                    revised("design", &json!([apply("C001", None)])),
                    vec!["commit after design-sync", "test-design"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_redesign_keeps_a_design_review_correction_under_way_and_restarts_a_first_review() {
        let blocked = || Fact::Stuck {
            step: Step::DesignReview,
            unit: None,
        };
        let redesign = || done("exception", json!({"action": "redesign", "note": "n"}));
        // The recheck could not run: the author's judgment goes on from the findings it had, so
        // declining them all clears the design review.
        drive(
            at(running("design")),
            vec![
                (document("design"), vec!["design-review"]),
                (doc_issues("design-review"), vec!["design"]),
                (
                    revised("design", &json!([apply("I001", None)])),
                    vec!["design-review"],
                ),
                (blocked(), vec!["exception"]),
                (redesign(), vec!["design"]),
                (
                    revised(
                        "design",
                        &json!([{"id": "I001", "disposition": "decline", "reason": "r"}]),
                    ),
                    vec!["design-sync"],
                ),
            ],
            Limits::default(),
        );
        // The first review could not run: the author starts over, and the design is reviewed.
        let s = drive(
            at(running("design")),
            vec![
                (document("design"), vec!["design-review"]),
                (blocked(), vec!["exception"]),
                (redesign(), vec!["design"]),
            ],
            Limits::default(),
        );
        assert_eq!(s.check, None);
        drive(
            s,
            vec![(document("design"), vec!["design-review"])],
            Limits::default(),
        );
    }

    #[test]
    fn a_review_that_could_not_run_waits_for_the_round_then_goes_to_the_lead_who_may_rerun_it() {
        let s = drive(
            at(running("quality")),
            vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (
                    Fact::Stuck {
                        step: step_named("security-review"),
                        unit: None,
                    },
                    vec![],
                ),
                (reviewed("code-review/1", code_pass()), vec!["exception"]),
            ],
            Limits::default(),
        );
        assert_eq!(
            s.stage,
            Stage::Exception {
                cause: Cause::Step {
                    step: step_named("security-review"),
                },
                resume: None,
            }
        );
        assert_eq!(s.feedback(), []);
        let s = drive(
            s,
            vec![(
                done(
                    "exception",
                    json!({"action": "retry", "note": "the reviewer's CLI was signed out"}),
                ),
                vec!["security-review"],
            )],
            Limits::default(),
        );
        assert_eq!(s.stage, Stage::Reviewing);
    }

    #[test]
    fn the_owners_answer_to_the_leads_question_returns_to_the_lead_for_the_same_failure() {
        let s = drive(
            at(running("implement")),
            vec![
                (
                    Fact::Stuck {
                        step: step_named("implement"),
                        unit: None,
                    },
                    vec!["exception"],
                ),
                (
                    done(
                        "exception",
                        json!({"action": "ask", "note": "n", "question": "May the factory add a dependency?"}),
                    ),
                    vec!["AskOwner"],
                ),
                (Fact::OwnerAnswered, vec!["exception"]),
                (
                    done(
                        "exception",
                        json!({"action": "retry", "note": "the owner allowed it"}),
                    ),
                    vec!["implement"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(s.stage, running("implement"));
    }

    #[test]
    fn a_stopped_operation_goes_to_the_lead_and_retry_returns_to_the_state_it_stopped_in() {
        let s = drive(
            at(Stage::Pushing),
            vec![
                (
                    Fact::Stopped {
                        operation: "pushing".into(),
                    },
                    vec!["exception"],
                ),
                (
                    done(
                        "exception",
                        json!({"action": "ask", "note": "n", "question": "May the factory push?"}),
                    ),
                    vec!["AskOwner"],
                ),
                (Fact::OwnerAnswered, vec!["exception"]),
                (
                    done("exception", json!({"action": "retry", "note": "fixed"})),
                    vec![],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(
            (s.stage.clone(), s.resume().cloned()),
            (Stage::Pushing, None)
        );
    }

    #[test]
    fn only_a_merged_or_dropped_issue_has_ended_while_a_held_one_is_finished_too() {
        let cases = [
            (Stage::Merged, true, true),
            (Stage::Dropped, true, true),
            (Stage::Held, false, true),
            (Stage::running(Step::Implement), false, false),
        ];
        for (stage, ended, finished) in cases {
            assert_eq!(
                (stage.has_ended(), stage.is_finished()),
                (ended, finished),
                "{stage:?}"
            );
        }
    }

    #[test]
    fn the_owners_cancel_ends_an_issue_wherever_it_is_and_leaves_an_ended_one_alone() {
        let ending = vec![
            Action::ClosePull,
            Action::CloseOnTracker,
            Action::NotifyDependents,
        ];
        for stage in [
            Stage::Queued,
            Stage::running(Step::Implement),
            Stage::Ci,
            Stage::HeldForOwner,
            Stage::Held,
        ] {
            let (n, actions) = next(&at(stage.clone()), &Fact::Canceled, Limits::default());
            assert_eq!(
                (n.stage, actions),
                (Stage::Dropped, ending.clone()),
                "{stage:?}"
            );
        }
        for stage in [Stage::Merged, Stage::Dropped] {
            let (n, actions) = next(&at(stage.clone()), &Fact::Canceled, Limits::default());
            assert_eq!((n.stage, actions), (stage, vec![]));
        }
    }

    #[test]
    fn a_stopped_issue_the_lead_drops_forgets_the_state_it_stopped_in() {
        let s = drive(
            at(Stage::Gate),
            vec![
                (
                    Fact::Stopped {
                        operation: "reading its pull request".into(),
                    },
                    vec!["exception"],
                ),
                (
                    done("exception", json!({"action": "drop", "note": "abandoned"})),
                    vec!["ClosePull", "CloseOnTracker", "NotifyDependents"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(
            (s.stage.clone(), s.resume().cloned()),
            (Stage::Dropped, None)
        );
    }

    #[test]
    fn when_the_leads_own_exception_cannot_run_the_owner_is_told_and_resolving_resumes() {
        let s = drive(
            at(Stage::Ci),
            vec![
                (
                    Fact::Stopped {
                        operation: "reading its pull request".into(),
                    },
                    vec!["exception"],
                ),
                (
                    Fact::Stopped {
                        operation: "launching its step".into(),
                    },
                    vec!["ReportStopped"],
                ),
            ],
            Limits::default(),
        );
        assert!(matches!(s.stage, Stage::Stopped { .. }), "{:?}", s.stage);
        let (s, actions) = next(&s, &Fact::Resume, Limits::default());
        assert_eq!(
            (s.stage.clone(), s.resume().cloned(), actions),
            (Stage::Ci, None, vec![])
        );
    }

    fn recover() -> Fact {
        done(
            "exception",
            json!({"action": "recover", "note": "n", "procedure": "git push -f", "summary": "s"}),
        )
    }

    #[test]
    fn a_step_the_lead_recovers_runs_again_once_the_procedure_succeeds_or_is_resolved() {
        let s = drive(
            at(running("implement")),
            vec![
                (
                    Fact::Stuck {
                        step: step_named("implement"),
                        unit: None,
                    },
                    vec!["exception"],
                ),
                (recover(), vec!["RequestRecovery"]),
                (Fact::Resume, vec!["implement"]),
            ],
            Limits::default(),
        );
        assert_eq!(s.stage, running("implement"));
    }

    #[test]
    fn a_check_left_incomplete_commits_nothing_and_runs_again_where_it_stopped_until_it_passes() {
        let limits = Limits::default();
        let mut refused_design = at(running("quality"));
        refused_design.refused = Some((CommitPoint::DesignSync, 2));
        let mut refused_push = at(running("quality"));
        refused_push.refused = Some((CommitPoint::Push, 1));
        let mut round = at(running("quality"));
        round.correction = Some(Correction::Round);
        round.round.author_follows = true;
        let mut comments = at(running("quality"));
        comments.correction = Some(Correction::PrComments);
        let mut merging = at(running("merge-base"));
        merging.base_due = true;
        let cases = [
            ("quality", at(running("quality")), ROUND.to_vec()),
            (
                "quality",
                refused_design,
                vec!["commit after design-sync", "test-design"],
            ),
            ("quality", refused_push, vec!["commit after push", "Push"]),
            ("quality", round, vec!["commit after quality", "design"]),
            ("quality", comments, vec!["commit after quality", "Push"]),
            (
                "merge-base",
                merging,
                vec!["commit after merge-base", "Push"],
            ),
            (
                "fix-ci",
                at(running("fix-ci")),
                vec!["commit after fix-ci", "Push"],
            ),
        ];
        for (check, start, continuation) in cases {
            let incomplete = || done(check, json!({"status": "verification_incomplete"}));
            let retried = drive(
                start.clone(),
                vec![
                    (incomplete(), vec!["exception"]),
                    (recover(), vec!["RequestRecovery"]),
                    (Fact::Resume, vec![check]),
                    (incomplete(), vec!["exception"]),
                    (recover(), vec!["RequestRecovery"]),
                    (Fact::Resume, vec![check]),
                ],
                limits,
            );
            assert_eq!(retried, start);
            drive(retried, vec![(quality_of(check), continuation)], limits);
        }
    }

    #[test]
    fn a_document_commit_with_no_files_to_take_returns_to_the_documents_author() {
        for (after, author) in [
            (CommitPoint::PrdReview, "prd"),
            (CommitPoint::UiSpecReview, "ui-spec"),
            (CommitPoint::AdrReview, "adr"),
            (CommitPoint::DesignSync, "design"),
        ] {
            drive(
                at(Stage::Committing { after }),
                vec![(Fact::DocumentUnscoped, vec![author])],
                Limits::default(),
            );
        }
    }

    #[test]
    fn a_failed_procedure_and_the_owners_reply_go_back_to_the_lead_keeping_the_stopped_state() {
        let s = drive(
            at(Stage::Gate),
            vec![
                (
                    Fact::Stopped {
                        operation: "reading its pull request".into(),
                    },
                    vec!["exception"],
                ),
                (recover(), vec!["RequestRecovery"]),
                (Fact::RecoveryFailed, vec!["exception"]),
                (recover(), vec!["RequestRecovery"]),
                (Fact::OwnerAnswered, vec!["exception"]),
                (recover(), vec!["RequestRecovery"]),
                (Fact::Resume, vec![]),
            ],
            Limits::default(),
        );
        assert_eq!((s.stage.clone(), s.resume().cloned()), (Stage::Gate, None));
    }

    #[test]
    fn a_closed_pull_request_goes_to_the_lead_once_and_retry_opens_another() {
        let s = drive(
            IssueState {
                pr: Some(7),
                ..at(Stage::Ci)
            },
            vec![
                (Fact::PullClosed, vec!["exception"]),
                (Fact::PullClosed, vec![]),
                (
                    done("exception", json!({"action": "retry", "note": "reopen"})),
                    vec!["Push"],
                ),
            ],
            Limits::default(),
        );
        // The push finds or opens the branch's pull request; a restart before it records one
        // reads no closed number first.
        assert_eq!((s.stage, s.pr), (Stage::Pushing, None));
    }

    #[test]
    fn new_pull_request_comments_go_to_the_executor_and_applied_ones_are_corrected_and_pushed() {
        drive(
            at(Stage::WaitingBots),
            vec![
                (
                    Fact::BotWaitEnded {
                        comments: Some(NewComments::default()),
                    },
                    vec!["review-response"],
                ),
                // The commenter reviews the correction's tests: no test review comes between.
                (
                    done(
                        "review-response",
                        json!({"status": "completed", "taskName": "t",
                               "changeSummary": "Escape commas", "testsAdded": ["a.int.test.ts"],
                               "requiresTestReview": true, "newTestsPassed": true,
                               "dispositions": [apply("review-comment-1", None)]}),
                    ),
                    vec!["quality"],
                ),
                (quality("pass"), vec!["commit after quality", "Push"]),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn pull_request_comments_all_declined_are_answered_and_go_to_the_gate() {
        drive(
            at(Stage::WaitingReview),
            vec![
                (
                    Fact::CommentsArrived(NewComments::default()),
                    vec!["review-response"],
                ),
                (
                    answered(&json!([decline("review-comment-1", "code-review/1")])),
                    vec!["AnswerComments", "RunGate"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn rounds_have_no_limit_unless_the_owner_sets_one() {
        let corrected = IssueState {
            correction: Some(Correction::Round),
            round: Round {
                number: 2,
                correcting: [Review::CodeReview { unit: 1 }].into(),
                ..Round::default()
            },
            ..at(running("quality"))
        };
        let (_, actions) = step(&corrected, &quality("pass"), Limits::default());
        assert_eq!(names(&actions), ["commit after quality", "code-review/1"]);
        let (s, actions) = step(
            &corrected,
            &quality("pass"),
            Limits {
                review_rounds: Some(2),
                fix_ci_rounds: None,
                escalation: None,
            },
        );
        assert_eq!(names(&actions), ["commit after quality", "exception"]);
        assert_unsettled(&s, "code-review", &["code-review"]);
    }

    #[test]
    fn a_round_past_the_owners_limit_names_the_reviews_whose_findings_are_under_correction() {
        let limit = Limits {
            review_rounds: Some(2),
            fix_ci_rounds: None,
            escalation: None,
        };
        for (correcting, feedback) in [
            (vec![Review::SecurityReview], vec!["security-review"]),
            (
                vec![
                    Review::CodeReview { unit: 1 },
                    Review::CodeReview { unit: 2 },
                    Review::SecurityReview,
                ],
                vec!["code-review", "security-review"],
            ),
        ] {
            let corrected = IssueState {
                correction: Some(Correction::Round),
                round: Round {
                    number: 2,
                    correcting: correcting.into_iter().collect(),
                    ..Round::default()
                },
                ..at(running("quality"))
            };
            let (s, _) = step(&corrected, &quality("pass"), limit);
            assert_unsettled(&s, "code-review", &feedback);
        }
    }

    #[test]
    fn a_stop_taken_while_the_lead_or_the_owner_had_the_issue_returns_it_to_them_on_resume() {
        let failure = Cause::Step {
            step: step_named("implement"),
        };
        for waiting in [
            Stage::Exception {
                cause: failure.clone(),
                resume: None,
            },
            Stage::LeadAsking {
                cause: failure.clone(),
                resume: None,
            },
            Stage::AwaitingRecovery {
                cause: failure.clone(),
                resume: None,
            },
        ] {
            let s = at(waiting.clone());
            let (s, actions) = next(
                &s,
                &Fact::Stopped {
                    operation: "pushing".into(),
                },
                Limits::default(),
            );
            assert_eq!(names(&actions), ["ReportStopped"], "{waiting:?}");
            let (s, actions) = next(&s, &Fact::Resume, Limits::default());
            assert_eq!(names(&actions), ["exception"], "{waiting:?}");
            assert_eq!(
                s.stage,
                Stage::Exception {
                    cause: failure.clone(),
                    resume: None
                }
            );
        }
        let (s, _) = next(
            &at(Stage::Asking {
                step: step_named("requirements"),
            }),
            &Fact::Stopped {
                operation: "pushing".into(),
            },
            Limits::default(),
        );
        let (s, actions) = next(&s, &Fact::Resume, Limits::default());
        assert_eq!(
            (s.stage, names(&actions)),
            (running("requirements"), vec!["requirements".to_owned()])
        );
    }

    #[test]
    fn a_new_plan_after_a_failed_review_round_goes_through_its_own_checks_to_a_fresh_round() {
        let s = IssueState {
            correction: Some(Correction::Round),
            check: Some(Check::DesignReview),
            round: Round {
                number: 3,
                ..Round::default()
            },
            tasks: vec![PlannedTask {
                path: "t1.md".into(),
            }],
            ..at(Stage::Exception {
                cause: Cause::Step {
                    step: step_named("code-review"),
                },
                resume: None,
            })
        };
        drive(
            s,
            vec![
                (
                    done("exception", json!({"action": "replan", "note": "n"})),
                    vec!["work-plan"],
                ),
                (document("work-plan"), vec!["plan-review"]),
                (doc_pass("plan-review"), vec!["decompose"]),
                (planned(1, 1), vec!["implement"]),
                (implemented(false), vec!["quality"]),
                (quality("pass"), ROUND.to_vec()),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_round_correction_asking_for_a_test_review_goes_to_quality_then_the_rechecks() {
        let s = drive(
            at(running("quality")),
            vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("code-review/1", code_findings()), vec![]),
                (
                    reviewed("security-review", security_pass()),
                    vec!["round 1 ended", "review-response"],
                ),
                (
                    done(
                        "review-response",
                        json!({"status": "completed", "taskName": "t",
                               "changeSummary": "Escape commas", "testsAdded": ["a.int.test.ts"],
                               "requiresTestReview": true, "newTestsPassed": true,
                               "dispositions": [apply("F001", Some("code-review/1"))]}),
                    ),
                    vec!["quality"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(s.phase(), Some(crate::phase::Phase::Review));
        let s = drive(
            s,
            vec![(
                quality("pass"),
                vec!["commit after quality", "code-review/1", "rerun-check"],
            )],
            Limits::default(),
        );
        assert_eq!(s.phase(), Some(crate::phase::Phase::Review));
    }

    #[test]
    fn a_saved_judgment_naming_no_review_rechecks_every_review_that_raised_findings() {
        drive(
            IssueState {
                units: 2,
                ..at(running("quality"))
            },
            vec![
                (
                    quality("pass"),
                    vec![
                        "commit after quality",
                        "code-review/1",
                        "code-review/2",
                        "security-review",
                        "scope-review",
                    ],
                ),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("code-review/1", code_findings()), vec![]),
                (reviewed("code-review/2", code_findings()), vec![]),
                (
                    reviewed("security-review", security_pass()),
                    vec!["round 1 ended", "review-response"],
                ),
                (answered(&json!([apply("F001", None)])), vec!["quality"]),
                (
                    quality("pass"),
                    vec![
                        "commit after quality",
                        "code-review/1",
                        "code-review/2",
                        "rerun-check",
                    ],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_finding_kept_through_two_corrections_goes_to_the_lead() {
        let kept = || {
            reviewed(
                "code-review/1",
                json!({"verdict": "pass", "findings": [], "limitations": [],
                       "prior_feedback_reconciliation":
                       [{"id": "F001", "prior_disposition": "apply", "status": "maintained", "evidence": "e"}]}),
            )
        };
        let corrected = || answered(&json!([apply("F001", Some("code-review/1"))]));
        let s = drive(
            at(running("quality")),
            vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("security-review", security_pass()), vec![]),
                (kept(), vec!["round 1 ended", "review-response"]),
                (corrected(), vec!["quality"]),
                (
                    quality("pass"),
                    vec!["commit after quality", "code-review/1", "rerun-check"],
                ),
                (done("rerun-check", json!({"rerun": []})), vec![]),
                (kept(), vec!["exception"]),
            ],
            Limits::default(),
        );
        assert_unsettled(&s, "code-review", &["code-review"]);
    }

    #[test]
    fn a_security_finding_kept_twice_goes_back_to_the_executor_on_retry() {
        let kept = || {
            reviewed(
                "security-review",
                json!({"status": "pass", "summary": "s", "findings": [],
                       "prior_feedback_reconciliation":
                       [{"id": "S001", "prior_disposition": "apply", "status": "maintained", "evidence": "e"}]}),
            )
        };
        let corrected = || answered(&json!([apply("S001", Some("security-review"))]));
        let s = drive(
            at(running("quality")),
            vec![
                (quality("pass"), ROUND.to_vec()),
                (reviewed("scope-review", code_pass()), vec![]),
                (reviewed("code-review/1", code_pass()), vec![]),
                (kept(), vec!["round 1 ended", "review-response"]),
                (corrected(), vec!["quality"]),
                (
                    quality("pass"),
                    vec!["commit after quality", "security-review", "rerun-check"],
                ),
                (done("rerun-check", json!({"rerun": []})), vec![]),
                (kept(), vec!["exception"]),
            ],
            round_limit(2),
        );
        assert_unsettled(&s, "code-review", &["security-review"]);
        let s = drive(
            s,
            vec![
                (
                    done("exception", json!({"action": "retry", "note": "n"})),
                    vec!["review-response"],
                ),
                (corrected(), vec!["quality"]),
                (
                    quality("pass"),
                    vec!["commit after quality", "security-review", "rerun-check"],
                ),
            ],
            round_limit(2),
        );
        assert_eq!(s.stage, Stage::Reviewing);
    }

    fn round_limit(rounds: u32) -> Limits {
        Limits {
            review_rounds: Some(rounds),
            fix_ci_rounds: None,
            escalation: None,
        }
    }

    fn test_reviewed(result: Value) -> Fact {
        let Value::Object(mut output) = result else {
            panic!("a test review's result is an object");
        };
        output.insert("testFiles".into(), json!(["a.int.test.ts"]));
        output.insert("reviewBasis".into(), json!("skeleton"));
        done("test-review", Value::Object(output))
    }

    fn test_kept() -> Fact {
        test_reviewed(
            json!({"status": "needs_revision", "prior_feedback_reconciliation": [
                {"id": "T001", "prior_disposition": "apply", "status": "maintained", "evidence": "e"}
            ]}),
        )
    }

    #[test]
    fn a_test_finding_kept_twice_goes_back_to_the_executor_on_retry() {
        let s = drive(
            at(running("decompose")),
            vec![
                (planned(1, 1), vec!["implement"]),
                (implemented(true), vec!["test-review"]),
                (
                    test_reviewed(
                        json!({"status": "needs_revision", "qualityIssues": [{"id": "T001"}]}),
                    ),
                    vec!["review-response"],
                ),
                (answered(&json!([apply("T001", None)])), vec!["test-review"]),
                (test_kept(), vec!["review-response"]),
                (answered(&json!([apply("T001", None)])), vec!["test-review"]),
                (test_kept(), vec!["exception"]),
                (lead("retry"), vec!["review-response"]),
                (answered(&json!([apply("T001", None)])), vec!["test-review"]),
            ],
            round_limit(3),
        );
        assert_eq!((s.stage, s.review_round), (running("test-review"), 3));
    }

    #[test]
    fn a_test_correction_stopped_before_its_recheck_is_reviewed_on_retry() {
        drive(
            at(running("decompose")),
            vec![
                (planned(1, 1), vec!["implement"]),
                (implemented(true), vec!["test-review"]),
                (
                    test_reviewed(
                        json!({"status": "needs_revision", "qualityIssues": [{"id": "T001"}]}),
                    ),
                    vec!["review-response"],
                ),
                (answered(&json!([apply("T001", None)])), vec!["exception"]),
                (lead("retry"), vec!["test-review"]),
            ],
            round_limit(1),
        );
    }

    #[test]
    fn a_rerun_check_that_could_not_run_goes_to_the_lead_who_may_retry_the_check() {
        let s = IssueState {
            correction: Some(Correction::Round),
            round: Round {
                number: 2,
                rerun_check: true,
                passed: [Review::SecurityReview].into(),
                ..Round::default()
            },
            ..at(Stage::Reviewing)
        };
        drive(
            s,
            vec![
                (
                    Fact::Stuck {
                        step: Step::RerunCheck,
                        unit: None,
                    },
                    vec!["exception"],
                ),
                (
                    done("exception", json!({"action": "retry", "note": "n"})),
                    vec!["rerun-check"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn ci_fixes_stop_at_the_owners_limit_and_the_leads_retry_starts_the_count_again() {
        let limits = Limits {
            review_rounds: None,
            fix_ci_rounds: Some(1),
            escalation: None,
        };
        drive(
            at(Stage::Ci),
            vec![
                (Fact::ChecksFailed, vec!["fix-ci"]),
                (quality_of("fix-ci"), vec!["commit after fix-ci", "Push"]),
                (Fact::Pushed, vec![]),
                (Fact::ChecksFailed, vec!["exception"]),
                (
                    done("exception", json!({"action": "retry", "note": "n"})),
                    vec!["fix-ci"],
                ),
                (quality_of("fix-ci"), vec!["commit after fix-ci", "Push"]),
                (Fact::Pushed, vec![]),
                (Fact::ChecksFailed, vec!["fix-ci"]),
            ],
            limits,
        );
    }

    #[test]
    fn a_held_issue_merged_or_closed_on_github_takes_the_merged_path_or_goes_to_the_lead() {
        let (s, actions) = next(&at(Stage::Held), &Fact::MergedOnGitHub, Limits::default());
        assert_eq!(
            (s.stage, names(&actions)),
            (Stage::Merged, vec!["NotifyDependents".to_owned()])
        );
        let (s, actions) = next(&at(Stage::Held), &Fact::PullClosed, Limits::default());
        assert_eq!(names(&actions), ["exception"]);
        assert!(matches!(s.stage, Stage::Exception { .. }));
    }

    #[test]
    fn a_held_issue_taken_up_again_goes_back_to_the_gate() {
        let (s, actions) = next(&at(Stage::Held), &Fact::TakenUp, Limits::default());
        assert_eq!(
            (s.stage, names(&actions)),
            (Stage::Gate, vec!["RunGate".to_owned()])
        );
    }

    #[test]
    fn the_items_an_issue_must_have_follow_its_state() {
        let s = IssueState {
            round: Round {
                pending: [Review::CodeReview { unit: 2 }, Review::SecurityReview].into(),
                rerun_check: true,
                ..Round::default()
            },
            ..at(Stage::Reviewing)
        };
        let items: Vec<String> = calls_for(&s)
            .iter()
            .map(|f| {
                format!(
                    "{}{}",
                    f.step,
                    f.unit.map(|u| format!("/{u}")).unwrap_or_default()
                )
            })
            .collect();
        assert_eq!(items, ["code-review/2", "security-review", "rerun-check"]);
        assert_eq!(calls_for(&at(Stage::Ci)), vec![]);
        assert_eq!(
            calls_for(&at(Stage::Exception {
                cause: Cause::Step {
                    step: step_named("design"),
                },
                resume: None,
            }))[0]
                .step,
            Step::Exception
        );
    }

    #[test]
    fn a_closed_issue_is_dropped_on_the_tracker_and_wakes_its_dependents() {
        let (s, actions) = next(
            &at(running("requirements")),
            &done(
                "requirements",
                json!({"decision": "close", "evidence": "src/export.ts:12 already does it",
                "structuralScale": "small", "convergence": {"outcome": "o"}}),
            ),
            Limits::default(),
        );
        assert_eq!(s.stage, Stage::Dropped);
        assert_eq!(
            actions,
            vec![Action::CloseOnTracker, Action::NotifyDependents]
        );
    }

    #[test]
    fn a_lost_dependency_goes_to_the_lead_and_never_drops_the_issue_by_itself() {
        let (s, actions) = next(
            &at(Stage::Queued),
            &Fact::DependencyLost {
                dependency: "ACME-0".into(),
            },
            Limits::default(),
        );
        assert_eq!(names(&actions), ["exception"]);
        let (s, _) = next(
            &s,
            &done("exception", json!({"action": "retry", "note": "n"})),
            Limits::default(),
        );
        assert_eq!(s.stage, running("requirements"));
    }

    #[test]
    fn the_leads_way_forward_takes_the_issue_to_the_level_it_names() {
        let failed = IssueState {
            tasks: vec![PlannedTask { path: "t".into() }],
            ..at(Stage::Exception {
                cause: Cause::Step {
                    step: step_named("implement"),
                },
                resume: None,
            })
        };
        for (action, step) in [
            ("replan", "work-plan"),
            ("redesign", "design"),
            ("rescope", "requirements"),
            ("retry", "implement"),
        ] {
            let (s, _) = next(
                &failed,
                &done("exception", json!({"action": action, "note": "n"})),
                Limits::default(),
            );
            assert_eq!(s.stage, running(step), "{action}");
        }
        let (s, actions) = next(
            &failed,
            &done("exception", json!({"action": "drop", "note": "n"})),
            Limits::default(),
        );
        assert_eq!(s.stage, Stage::Dropped);
        assert_eq!(
            actions,
            vec![
                Action::ClosePull,
                Action::CloseOnTracker,
                Action::NotifyDependents
            ]
        );
    }

    #[test]
    fn a_rescope_carries_on_no_correction_under_way() {
        let s = IssueState {
            correction: Some(Correction::Round),
            check: Some(Check::DesignReview),
            attempts: 1,
            refused: Some((CommitPoint::Quality, 1)),
            round: Round {
                number: 2,
                ..Round::default()
            },
            review_round: 2,
            ..at(Stage::Exception {
                cause: Cause::Step { step: Step::Design },
                resume: None,
            })
        };

        let (n, _) = next(
            &s,
            &done("exception", json!({"action": "rescope", "note": "n"})),
            Limits::default(),
        );

        assert_eq!(
            (n.correction, n.check, n.attempts, n.refused),
            (None, None, 0, None)
        );
        assert_eq!((n.round, n.review_round), (Round::default(), 0));
    }

    #[test]
    fn an_owner_revision_starts_the_chosen_author_over_without_the_correction_under_way() {
        let mut s = at(Stage::Reviewing);
        s.correction = Some(Correction::Round);
        s.round.number = 2;
        s.round.pending.insert(Review::SecurityReview);
        s.refused = Some((CommitPoint::Quality, 1));

        let (n, actions) = next(
            &s,
            &Fact::OwnerRevised {
                author: Step::WorkPlan,
            },
            Limits::default(),
        );

        assert_eq!(names(&actions), ["work-plan"]);
        assert_eq!(n.stage, running("work-plan"));
        assert_eq!(
            (n.correction, n.round, n.refused),
            (None, Round::default(), None)
        );
    }

    #[test]
    fn an_owner_revision_of_a_small_issue_at_the_merge_wait_runs_its_implementation_again() {
        let mut s = at(Stage::ReadyForOwner);
        s.scale = Some(Scale::Small);

        let (n, actions) = next(
            &s,
            &Fact::OwnerRevised {
                author: Step::Implement,
            },
            Limits::default(),
        );

        assert_eq!(names(&actions), ["implement"]);
        assert_eq!(n.stage, running("implement"));
    }

    #[test]
    fn an_owner_revision_moves_nothing_without_revisable_work_or_its_author() {
        let cause = || Cause::Step {
            step: Step::Quality,
        };
        for stage in [
            Stage::Queued,
            Stage::Exception {
                cause: cause(),
                resume: None,
            },
            Stage::LeadAsking {
                cause: cause(),
                resume: None,
            },
            Stage::Stopped {
                cause: cause(),
                resume: None,
            },
            Stage::AwaitingRecovery {
                cause: cause(),
                resume: None,
            },
            Stage::Held,
            Stage::Merged,
            Stage::Dropped,
        ] {
            let (n, actions) = next(
                &at(stage.clone()),
                &Fact::OwnerRevised {
                    author: Step::Design,
                },
                Limits::default(),
            );
            assert_eq!((n.stage, actions), (stage.clone(), vec![]), "{stage:?}");
        }
        let mut medium = at(Stage::Ci);
        medium.scale = Some(Scale::Medium);
        for author in [Step::Implement, Step::CodeReview] {
            let (n, actions) = next(&medium, &Fact::OwnerRevised { author }, Limits::default());
            assert_eq!((n.stage, actions), (Stage::Ci, vec![]), "{author}");
        }
    }

    #[test]
    fn a_reply_to_an_approval_request_goes_back_to_the_author_of_that_document() {
        for of in [Approve::Prd, Approve::Prototype, Approve::Design] {
            let (s, _) = next(
                &at(Stage::AwaitingApproval { of }),
                &Fact::OwnerReplied,
                Limits::default(),
            );
            assert_eq!(s.stage, Stage::running(of.step()));
        }
    }

    #[test]
    fn a_ci_failure_is_fixed_committed_and_pushed_then_waits_for_the_bots_and_the_gate() {
        drive(
            at(Stage::Ci),
            vec![
                (Fact::ChecksFailed, vec!["fix-ci"]),
                (
                    done(
                        "fix-ci",
                        json!({"status": "pass", "summary": "s", "checksPerformed": {}, "fixesApplied": []}),
                    ),
                    vec!["commit after fix-ci", "Push"],
                ),
                (Fact::Pushed, vec![]),
                (Fact::ChecksPassed, vec!["WaitForBots"]),
                (Fact::BotWaitEnded { comments: None }, vec!["RunGate"]),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn each_wait_of_the_gate_takes_the_issue_to_the_stage_that_can_meet_it() {
        let cases = [
            (G::Return(Return::Push), Stage::Pushing),
            (G::Return(Return::Ci), Stage::Ci),
            (G::Return(Return::Approvals), Stage::WaitingReview),
            (
                G::HoldForOwner([Approval::Schema].into()),
                Stage::HeldForOwner,
            ),
            (G::ReadyForOwner, Stage::ReadyForOwner),
        ];
        for (decision, stage) in cases {
            let (n, _) = next(
                &at(Stage::Gate),
                &Fact::Gate(decision.clone()),
                Limits::default(),
            );
            assert_eq!(n.stage, stage, "{decision:?}");
        }
    }

    /// The gate's return for GitHub's conflict or out-of-date answer asks the push for the base in
    /// the same state it moves to `Pushing`, so a restart in `Pushing` still brings the base in.
    #[test]
    fn the_gates_return_to_push_asks_for_the_base_in_the_same_transition() {
        for stage in [
            Stage::Gate,
            Stage::WaitingReview,
            Stage::HeldForOwner,
            Stage::BlockedOnGitHub,
        ] {
            let (n, actions) = next(
                &at(stage.clone()),
                &Fact::Gate(G::Return(Return::Push)),
                Limits::default(),
            );
            assert_eq!(
                (n.stage, n.base_due, actions),
                (Stage::Pushing, true, vec![Action::Push]),
                "{stage:?}"
            );
        }
    }

    #[test]
    fn comments_in_a_gate_stage_do_not_ask_for_the_base() {
        let (n, _) = next(
            &at(Stage::WaitingReview),
            &Fact::CommentsArrived(NewComments::default()),
            Limits::default(),
        );
        assert_eq!(n.stage, running("review-response"));
        assert!(!n.base_due);
    }

    /// `merge-base` brings in what the conflicting push brought in: the base only when it was due.
    #[test]
    fn a_push_conflict_keeps_the_base_due_only_when_the_push_brought_a_base_in() {
        for (base_due, base) in [(false, false), (true, true), (false, true)] {
            let (n, _) = next(
                &IssueState {
                    base_due,
                    ..at(Stage::Pushing)
                },
                &Fact::PushConflict { base },
                Limits::default(),
            );
            assert_eq!(
                (n.stage, n.base_due),
                (running("merge-base"), base),
                "{base_due} {base}"
            );
        }
    }

    #[test]
    fn a_successful_push_clears_the_base_due_and_a_refused_one_keeps_it() {
        let due = IssueState {
            base_due: true,
            ..at(Stage::Pushing)
        };
        let (pushed, _) = next(&due, &Fact::Pushed, Limits::default());
        assert_eq!((pushed.stage, pushed.base_due), (Stage::Ci, false));
        let (refused, _) = next(&due, &Fact::PushRefused, Limits::default());
        assert!(refused.base_due);
    }

    #[test]
    fn a_merge_the_owner_makes_on_github_ends_the_issue() {
        let (n, _) = next(
            &at(Stage::ReadyForOwner),
            &Fact::MergedOnGitHub,
            Limits::default(),
        );
        assert_eq!(n.stage, Stage::Merged);
    }

    // Only the gate moves a merge it holds; the owner's Hold keeps it for the sprint review.
    #[test]
    fn a_held_merge_moves_only_on_the_gate_or_the_owners_hold() {
        let (n, actions) = next(
            &at(Stage::HeldForOwner),
            &Fact::OwnerAnswered,
            Limits::default(),
        );
        assert_eq!((n.stage, actions), (Stage::HeldForOwner, vec![]));
        let (n, actions) = next(
            &at(Stage::HeldForOwner),
            &Fact::OwnerHeld,
            Limits::default(),
        );
        assert_eq!(
            (n.stage, actions),
            (Stage::Held, vec![Action::NotifyDependents])
        );
    }

    #[test]
    fn a_refused_commit_is_corrected_by_the_quality_run_before_anything_follows() {
        let (s, actions) = next(&at(running("quality")), &quality("pass"), Limits::default());
        assert_eq!(names(&actions), ["commit after quality"]);
        // The daemon reports the hook's refusal instead of the commit.
        let (s, actions) = next(
            &s,
            &Fact::CommitFailed {
                after: CommitPoint::Quality,
            },
            Limits::default(),
        );
        assert_eq!(names(&actions), ["quality"]);
        // The corrected work is committed, then the review round starts as it would have.
        drive(
            s,
            vec![(quality("pass"), ROUND.to_vec())],
            Limits::default(),
        );
    }

    #[test]
    fn a_refusal_the_quality_run_cannot_clear_twice_goes_to_the_lead() {
        let mut s = at(Stage::Committing {
            after: CommitPoint::DesignSync,
        });
        for _ in 0..2 {
            let (n, actions) = next(
                &s,
                &Fact::CommitFailed {
                    after: CommitPoint::DesignSync,
                },
                Limits::default(),
            );
            assert_eq!(names(&actions), ["quality"]);
            let (n, actions) = next(&n, &quality("pass"), Limits::default());
            assert_eq!(names(&actions), ["commit after design-sync"]);
            s = n;
        }
        let (s, actions) = next(
            &s,
            &Fact::CommitFailed {
                after: CommitPoint::DesignSync,
            },
            Limits::default(),
        );
        assert_eq!(names(&actions), ["exception"]);
        assert_eq!(
            s.stage,
            Stage::Exception {
                cause: Cause::Step {
                    step: step_named("design-sync"),
                },
                resume: None,
            }
        );
    }

    #[test]
    fn a_redesign_after_a_refusal_quality_could_not_clear_drops_the_refusal_and_a_retry_keeps_it() {
        let refused_then_blocked = |point: CommitPoint| {
            let (s, actions) = next(
                &at(Stage::Committing { after: point }),
                &Fact::CommitFailed { after: point },
                Limits::default(),
            );
            assert_eq!(names(&actions), ["quality"]);
            let (s, actions) = next(&s, &quality("blocked"), Limits::default());
            assert_eq!(names(&actions), ["exception"]);
            s
        };
        for point in [CommitPoint::Quality, CommitPoint::DesignSync] {
            let s = refused_then_blocked(point);
            let (s, actions) = next(
                &s,
                &done("exception", json!({"action": "redesign", "note": "n"})),
                Limits::default(),
            );
            assert_eq!(names(&actions), ["design"], "{point}");
            assert_eq!(s.refused, None, "{point}");
        }

        let s = refused_then_blocked(CommitPoint::DesignSync);
        drive(
            s,
            vec![
                (
                    done("exception", json!({"action": "retry", "note": "n"})),
                    vec!["quality"],
                ),
                (
                    quality("pass"),
                    vec!["commit after design-sync", "test-design"],
                ),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_refused_push_is_corrected_committed_and_pushed_again() {
        let s = at(Stage::Pushing);
        let (s, actions) = next(&s, &Fact::PushRefused, Limits::default());
        assert_eq!(names(&actions), ["quality"]);
        let (s, actions) = step(&s, &quality("pass"), Limits::default());
        assert_eq!(names(&actions), ["commit after push", "Push"]);
        assert_eq!(s.stage, Stage::Pushing);
    }

    // A push the quality runs could not get accepted goes to the lead; its retry pushes again
    // rather than filing a step named after the push.
    #[test]
    fn a_push_refused_past_the_quality_runs_goes_to_the_lead_whose_retry_pushes_again() {
        let s = drive(
            at(Stage::Pushing),
            vec![
                (Fact::PushRefused, vec!["quality"]),
                (quality("pass"), vec!["commit after push", "Push"]),
                (Fact::PushRefused, vec!["quality"]),
                (quality("pass"), vec!["commit after push", "Push"]),
                (Fact::PushRefused, vec!["exception"]),
                (
                    done(
                        "exception",
                        json!({"action": "retry", "note": "the hook is fixed"}),
                    ),
                    vec!["Push"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(s.stage, Stage::Pushing);
    }

    /// A batch of pull request comments; `change_requests` are those a person's Request changes
    /// review holds.
    fn comments_arrived(change_requests: &[&str]) -> Fact {
        Fact::CommentsArrived(NewComments {
            change_requests: change_requests.iter().map(|&id| id.to_owned()).collect(),
            from_bot: false,
        })
    }

    fn judged_comments(dispositions: &Value, test_review: bool) -> Fact {
        done(
            "review-response",
            json!({"status": "completed", "taskName": "t", "changeSummary": "Keep the pair consistent",
                   "requiresTestReview": test_review, "dispositions": dispositions}),
        )
    }

    fn decline_comment(id: &str) -> Value {
        json!({"id": id, "disposition": "decline", "reason": "out of the issue's scope"})
    }

    /// The change-request check's re-review of the applied findings it was handed.
    fn correction_checked(id: &str, status: &str) -> Fact {
        done(
            "code-review",
            json!({"verdict": "pass", "findings": [], "limitations": [],
                   "prior_feedback_reconciliation":
                   [{"id": id, "prior_disposition": "apply", "status": status, "evidence": "e"}]}),
        )
    }

    fn filed_steps(actions: &[Action]) -> Vec<Step> {
        actions
            .iter()
            .filter_map(|a| {
                if let Action::File(f) = a {
                    Some(f.step)
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn an_applied_change_request_is_checked_once_and_its_gap_correction_goes_to_the_push() {
        let s = drive(
            at(Stage::WaitingReview),
            vec![
                (comments_arrived(&["review-301"]), vec!["review-response"]),
                (
                    judged_comments(&json!([apply("review-301", None)]), true),
                    vec!["code-review"],
                ),
                (
                    correction_checked("review-301", "maintained"),
                    vec!["review-response"],
                ),
                (
                    judged_comments(&json!([decline_comment("review-301")]), true),
                    vec!["quality"],
                ),
                (quality("pass"), vec!["commit after quality", "Push"]),
            ],
            Limits::default(),
        );
        assert_eq!(
            (s.stage, s.correction, s.change_request_check),
            (Stage::Pushing, None, None)
        );
    }

    #[test]
    fn a_gap_correction_that_applies_what_remains_goes_to_quality_without_a_second_check() {
        drive(
            at(Stage::Gate),
            vec![
                (comments_arrived(&["review-301"]), vec!["review-response"]),
                (
                    judged_comments(&json!([apply("review-301", None)]), false),
                    vec!["code-review"],
                ),
                (
                    correction_checked("review-301", "maintained"),
                    vec!["review-response"],
                ),
                (
                    judged_comments(&json!([apply("review-301", None)]), false),
                    vec!["quality"],
                ),
                (quality("pass"), vec!["commit after quality", "Push"]),
            ],
            Limits::default(),
        );
    }

    #[test]
    fn a_change_request_check_that_resolves_every_finding_goes_to_quality_and_the_push() {
        drive(
            at(Stage::WaitingBots),
            vec![
                (
                    Fact::BotWaitEnded {
                        comments: Some(NewComments {
                            change_requests: ["review-301".to_owned()].into(),
                            from_bot: false,
                        }),
                    },
                    vec!["review-response"],
                ),
                (
                    judged_comments(&json!([apply("review-301", None)]), false),
                    vec!["code-review"],
                ),
                (
                    correction_checked("review-301", "resolved"),
                    vec!["quality"],
                ),
                (quality("pass"), vec!["commit after quality", "Push"]),
            ],
            Limits::default(),
        );
    }

    /// [`step`] through [`next_with_comment_coverage`].
    fn step_with_coverage(s: &IssueState, fact: &Fact, covered: bool) -> (IssueState, Vec<Action>) {
        let limits = Limits::default();
        let (n, mut actions) = next_with_comment_coverage(s, fact, limits, covered);
        if let Some(Action::Commit { after }) = actions.last().cloned() {
            let (n, more) = next(&n, &Fact::Committed { after }, limits);
            actions.extend(more);
            return (n, actions);
        }
        (n, actions)
    }

    #[test]
    fn a_comment_correction_runs_quality_only_when_the_work_differs_from_what_last_passed_it() {
        let limits = Limits::default();
        let judging = step(&at(Stage::Gate), &comments_arrived(&["review-301"]), limits).0;
        let checking = step(
            &judging,
            &judged_comments(&json!([apply("review-301", None)]), false),
            limits,
        )
        .0;
        let gap = step(
            &checking,
            &correction_checked("review-301", "maintained"),
            limits,
        )
        .0;
        let completions = [
            (
                "an applied conversation comment",
                judging,
                judged_comments(&json!([apply("issue-comment-7", None)]), false),
            ),
            (
                "a clear change-request check",
                checking,
                correction_checked("review-301", "resolved"),
            ),
            (
                "a gap judgment that applies",
                gap.clone(),
                judged_comments(&json!([apply("review-301", None)]), false),
            ),
            (
                "a gap judgment that declines",
                gap,
                judged_comments(&json!([decline_comment("review-301")]), false),
            ),
        ];
        for (completion, s, fact) in completions {
            let (unchecked, actions) = step_with_coverage(&s, &fact, false);
            assert_eq!(names(&actions), ["quality"], "{completion}");
            let mut refusing = s.clone();
            refusing.refused = Some((CommitPoint::Quality, 1));
            let (_, actions) = step_with_coverage(&refusing, &fact, true);
            assert_eq!(names(&actions), ["quality"], "{completion} under a refusal");
            assert_eq!(unchecked, next(&s, &fact, limits).0, "{completion}");
            let (pushed, actions) = step_with_coverage(&s, &fact, true);
            assert_eq!(
                names(&actions),
                ["commit after quality", "Push"],
                "{completion}"
            );
            assert_eq!(
                (pushed.stage, pushed.correction, pushed.change_request_check),
                (Stage::Pushing, None, None),
                "{completion}"
            );
        }
    }

    #[test]
    fn coverage_leaves_the_change_request_check_and_its_correction_in_place() {
        let limits = Limits::default();
        let judging = step(&at(Stage::Gate), &comments_arrived(&["review-301"]), limits).0;
        let applied = judged_comments(&json!([apply("review-301", None)]), false);
        let (checking, actions) = step_with_coverage(&judging, &applied, true);
        assert_eq!(names(&actions), ["code-review"]);
        let maintained = correction_checked("review-301", "maintained");
        let (_, actions) = step_with_coverage(&checking, &maintained, true);
        assert_eq!(names(&actions), ["review-response"]);
    }

    #[test]
    fn a_kind_a_person_reviews_the_change_request_check_names_joins_what_the_design_declared() {
        let mut start = at(Stage::WaitingReview);
        start.approvals = vec![Approval::Schema];
        let s = drive(
            start,
            vec![
                (comments_arrived(&["review-301"]), vec!["review-response"]),
                (
                    judged_comments(&json!([apply("review-301", None)]), false),
                    vec!["code-review"],
                ),
                (
                    done(
                        "code-review",
                        json!({"verdict": "pass", "findings": [], "approvals": ["payments"],
                               "prior_feedback_reconciliation": [{"id": "review-301",
                                   "prior_disposition": "apply", "status": "resolved", "evidence": "e"}]}),
                    ),
                    vec!["quality"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(
            s.approvals,
            vec![Approval::Schema, Approval::Named("payments".into())]
        );
    }

    #[test]
    fn a_failed_change_request_check_goes_to_the_lead_and_its_retry_runs_the_check_again() {
        let filed = drive(
            at(Stage::WaitingReview),
            vec![
                (comments_arrived(&["review-301"]), vec!["review-response"]),
                (
                    judged_comments(&json!([apply("review-301", None)]), false),
                    vec!["code-review"],
                ),
            ],
            Limits::default(),
        );
        let blocked = done(
            "code-review",
            json!({"verdict": "blocked", "findings": [], "limitations": []}),
        );
        let stuck = Fact::Stuck {
            step: Step::CodeReview,
            unit: None,
        };
        for failure in [blocked, stuck] {
            let s = drive(
                filed.clone(),
                vec![
                    (failure, vec!["exception"]),
                    (
                        done("exception", json!({"action": "retry", "note": "n"})),
                        vec!["code-review"],
                    ),
                    (
                        correction_checked("review-301", "resolved"),
                        vec!["quality"],
                    ),
                ],
                Limits::default(),
            );
            assert_eq!(s.round, Round::default());
        }
    }

    #[test]
    fn a_batch_that_applies_no_change_request_keeps_the_comment_route() {
        let mixed = || comments_arrived(&["review-301"]);
        let applies_conversation = drive(
            at(Stage::WaitingReview),
            vec![
                (mixed(), vec!["review-response"]),
                (
                    judged_comments(
                        &json!([
                            decline_comment("review-301"),
                            apply("issue-comment-7", None)
                        ]),
                        false,
                    ),
                    vec!["quality"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(applies_conversation.change_request_check, None);
        drive(
            at(Stage::WaitingReview),
            vec![
                (comments_arrived(&[]), vec!["review-response"]),
                (
                    judged_comments(&json!([apply("issue-comment-7", None)]), false),
                    vec!["quality"],
                ),
            ],
            Limits::default(),
        );
        let answered = drive(
            at(Stage::WaitingReview),
            vec![
                (mixed(), vec!["review-response"]),
                (
                    judged_comments(&json!([decline_comment("review-301")]), false),
                    vec!["AnswerComments", "RunGate"],
                ),
            ],
            Limits::default(),
        );
        assert_eq!(
            (answered.correction, answered.change_request_check),
            (None, None)
        );
    }

    #[test]
    fn the_next_line_of_a_mixed_batch_holds_whichever_comment_is_applied() {
        use crate::phase::{Following, Phase, Upcoming};
        let judging = step(
            &at(Stage::Gate),
            &comments_arrived(&["review-301"]),
            Limits::default(),
        )
        .0;
        assert_eq!(
            judging.following(),
            Some(Following {
                follows: Upcoming::CorrectionThenReplies,
                if_applied: None,
            })
        );
        let (_, conversation) = step(
            &judging,
            &judged_comments(&json!([apply("issue-comment-7", None)]), false),
            Limits::default(),
        );
        assert_eq!(filed_steps(&conversation), vec![Step::Quality]);
        let (checking, request) = step(
            &judging,
            &judged_comments(&json!([apply("review-301", None)]), false),
            Limits::default(),
        );
        assert_eq!(filed_steps(&request), vec![Step::CodeReview]);
        assert_eq!(
            (checking.following(), checking.phase()),
            (
                Some(Following {
                    follows: Upcoming::CorrectionThenReplies,
                    if_applied: None,
                }),
                Some(Phase::Merge)
            )
        );
    }

    #[test]
    fn a_comment_correction_saved_by_the_previous_version_goes_to_quality_without_a_check() {
        let saved = json!({
            "key": "ACME-1",
            "stage": {"stage": "running", "step": "review-response"},
            "scale": null,
            "documents": {"ui_spec": false, "adr": false, "prd_approved": false},
            "approvals": [],
            "tasks": [],
            "task": 0,
            "redo": [],
            "redoing": false,
            "units": 1,
            "correction": "pr-comments",
            "check": null,
            "attempts": 0,
            "refused": null,
            "round": {"number": 1, "pending": [], "queued": [], "rerun_check": false,
                "findings": [], "maintained": [], "passed": [], "correcting": [],
                "stuck": null, "kept": 0},
            "review_round": 0,
            "fix_ci_round": 0,
            "pr": 62
        });
        let read: IssueState = serde_json::from_value(saved).unwrap();
        assert_eq!(read.change_request_check, None);
        assert!(
            !read.base_due,
            "a record without the field asks for no base"
        );
        let written = serde_json::to_value(&read).unwrap();
        assert!(written.get("change_request_check").is_none());
        assert!(written.get("base_due").is_none());
        drive(
            read,
            vec![(
                judged_comments(&json!([apply("review-301", None)]), false),
                vec!["quality"],
            )],
            Limits::default(),
        );
    }

    #[test]
    fn an_owed_change_request_check_is_written_and_read_back() {
        let s = IssueState {
            correction: Some(Correction::PrComments),
            change_request_check: Some(ChangeRequestCheck::Owed(["review-301".to_owned()].into())),
            ..at(running("review-response"))
        };
        let written = serde_json::to_value(&s).unwrap();
        assert_eq!(
            written["change_request_check"],
            json!({"owed": ["review-301"]})
        );
        let read: IssueState = serde_json::from_value(written).unwrap();
        assert_eq!(read, s);
    }

    #[test]
    fn a_base_due_is_written_and_read_back() {
        let s = IssueState {
            base_due: true,
            ..at(Stage::Pushing)
        };
        let written = serde_json::to_value(&s).unwrap();
        assert_eq!(written["base_due"], json!(true));
        let read: IssueState = serde_json::from_value(written).unwrap();
        assert_eq!(read, s);
    }

    fn escalation_at(number: u32) -> Limits {
        Limits {
            escalation: Some(number),
            ..Limits::default()
        }
    }

    fn lead(action: &str) -> Fact {
        let mut output = json!({"action": action, "note": "n"});
        if action == "ask" {
            output["question"] = json!("How do we proceed?");
        }
        if action == "recover" {
            output["procedure"] = json!("git fetch origin");
            output["summary"] = json!("s");
        }
        done("exception", output)
    }

    fn send_backs(documents: &[(Document, u32)], tasks: &[(usize, u32)], change: u32) -> SendBacks {
        SendBacks {
            documents: documents.iter().copied().collect(),
            tasks: tasks.iter().copied().collect(),
            change,
        }
    }

    fn held_for(step: Step) -> Stage {
        Stage::Exception {
            cause: Cause::SentBack { step },
            resume: None,
        }
    }

    /// Each kind of result that sends work back, one fact short of doing so, with the step it
    /// goes to, the work it counts for and the actions it takes besides filing a step.
    fn results_that_send_work_back() -> Vec<(IssueState, Fact, Step, Work, Vec<&'static str>)> {
        vec![
            (
                IssueState {
                    check: Some(Check::DesignReview),
                    review_round: 1,
                    ..at(running("design-review"))
                },
                doc_issues("design-review"),
                Step::Design,
                Work::Document(Document::Design),
                vec![],
            ),
            (
                IssueState {
                    tasks: planned_tasks(2),
                    task: 1,
                    check: Some(Check::TestReview),
                    review_round: 1,
                    ..at(running("test-review"))
                },
                done(
                    "test-review",
                    json!({"status": "needs_revision", "testFiles": ["a.int.test.ts"],
                        "reviewBasis": "skeleton", "qualityIssues": [{"id": "T001"}]}),
                ),
                Step::ReviewResponse,
                Work::Task(1),
                vec![],
            ),
            (
                IssueState {
                    tasks: planned_tasks(2),
                    task: 1,
                    correction: Some(Correction::Round),
                    round: Round {
                        number: 1,
                        pending: [Review::SecurityReview].into(),
                        findings: [Review::CodeReview { unit: 1 }].into(),
                        ..Round::default()
                    },
                    ..at(Stage::Reviewing)
                },
                reviewed("security-review", security_findings()),
                Step::ReviewResponse,
                Work::Change,
                vec!["round 1 ended"],
            ),
            (
                IssueState {
                    correction: Some(Correction::PrComments),
                    change_request_check: Some(ChangeRequestCheck::Filed),
                    ..at(running("code-review"))
                },
                correction_checked("review-301", "maintained"),
                Step::ReviewResponse,
                Work::Change,
                vec![],
            ),
            (
                at(Stage::Ci),
                Fact::ChecksFailed,
                Step::FixCi,
                Work::Change,
                vec![],
            ),
            (
                at(Stage::WaitingBots),
                Fact::BotWaitEnded {
                    comments: Some(NewComments {
                        from_bot: true,
                        ..NewComments::default()
                    }),
                },
                Step::ReviewResponse,
                Work::Change,
                vec![],
            ),
        ]
    }

    /// `before` with other work counted and `fact` the third send-back of `work`: it is held.
    fn held_at_three(before: &IssueState, fact: &Fact, work: Work) -> IssueState {
        let mut counts = send_backs(&[(Document::Prd, 2)], &[(0, 1)], 0);
        counts.add(work);
        counts.add(work);
        let s = IssueState {
            send_backs: counts,
            ..before.clone()
        };
        next(&s, fact, escalation_at(3)).0
    }

    #[test]
    fn every_lead_action_becomes_the_question_while_the_owners_answer_is_awaited() {
        let s = IssueState {
            check: Some(Check::DesignReview),
            send_backs: send_backs(&[(Document::Design, 3)], &[], 0),
            owners_word: OwnersWord::Awaited {
                work: Work::Document(Document::Design),
            },
            ..at(held_for(Step::Design))
        };
        for action in [
            "retry", "replan", "redesign", "rescope", "drop", "ask", "recover",
        ] {
            let (asked, actions) = next(&s, &lead(action), escalation_at(3));
            assert_eq!(names(&actions), ["AskOwner"], "{action}");
            assert_eq!(
                asked,
                IssueState {
                    stage: Stage::LeadAsking {
                        cause: Cause::SentBack { step: Step::Design },
                        resume: None,
                    },
                    ..s.clone()
                },
                "{action}"
            );
        }
    }

    #[test]
    fn the_retry_after_the_answer_runs_the_held_step_uncounted_and_the_third_later_return_is_held()
    {
        for (before, fact, held, work, _) in results_that_send_work_back() {
            let s = drive(
                held_at_three(&before, &fact, work),
                vec![
                    (lead("ask"), vec!["AskOwner"]),
                    (Fact::OwnerAnswered, vec!["exception"]),
                ],
                escalation_at(3),
            );
            assert_eq!(
                (&s.send_backs, s.owners_word),
                (&SendBacks::default(), OwnersWord::Given)
            );

            let (s, actions) = next(&s, &lead("retry"), escalation_at(3));
            assert_eq!(names(&actions), [held.as_str()]);
            let (sent_back, _) = next(&before, &fact, Limits::default());
            assert_eq!(
                s,
                IssueState {
                    send_backs: SendBacks::default(),
                    ..sent_back
                },
                "{held} runs as if never held, and is not counted"
            );

            let mut counts = s.send_backs;
            for expected in [Stage::running(held), Stage::running(held), held_for(held)] {
                let returned = IssueState {
                    send_backs: counts,
                    ..before.clone()
                };
                let (n, _) = next(&returned, &fact, escalation_at(3));
                assert_eq!(n.stage, expected, "{fact:?}");
                counts = n.send_backs;
            }
        }
    }

    #[test]
    fn the_result_that_reaches_escalation_is_held_and_every_earlier_one_runs_its_step() {
        for (before, fact, held, work, ended) in results_that_send_work_back() {
            let mut counts = SendBacks::default();
            for count in 1..=3 {
                let s = IssueState {
                    send_backs: counts,
                    ..before.clone()
                };
                let (off, _) = next(&s, &fact, Limits::default());
                assert_eq!(
                    (off.stage, off.send_backs.of(work)),
                    (Stage::running(held), count),
                    "off: {fact:?}"
                );
                let (n, actions) = next(&s, &fact, escalation_at(3));
                let (stage, word, filed) = if count == 3 {
                    (held_for(held), OwnersWord::Awaited { work }, "exception")
                } else {
                    (Stage::running(held), OwnersWord::None, held.as_str())
                };
                assert_eq!((n.stage, n.owners_word), (stage, word), "{count}: {fact:?}");
                assert_eq!(names(&actions), [ended.clone(), vec![filed]].concat());
                counts = n.send_backs;
            }
        }
    }

    #[test]
    fn a_batch_of_peoples_comments_only_is_neither_counted_nor_held() {
        let (s, actions) = next(
            &at(Stage::WaitingReview),
            &comments_arrived(&["review-301"]),
            escalation_at(1),
        );
        assert_eq!(names(&actions), ["review-response"]);
        assert_eq!(s.send_backs, SendBacks::default());
    }

    #[test]
    fn the_leads_send_back_counts_for_its_work_and_the_one_that_reaches_escalation_is_not_applied()
    {
        let document = Work::Document;
        let cases = [
            ("retry", "requirements", document(Document::Prd)),
            ("retry", "ui-analysis", document(Document::UiSpec)),
            ("retry", "adr-review", document(Document::Adr)),
            ("retry", "scope-check", document(Document::Design)),
            ("retry", "decompose", document(Document::WorkPlan)),
            ("retry", "implement", Work::Task(1)),
            ("retry", "quality", Work::Change),
            ("replan", "implement", document(Document::WorkPlan)),
            ("redesign", "implement", document(Document::Design)),
        ];
        for (action, failed, work) in cases {
            let stage = Stage::Exception {
                cause: Cause::Step {
                    step: step_named(failed),
                },
                resume: None,
            };
            let s = IssueState {
                tasks: planned_tasks(2),
                task: 1,
                ..at(stage.clone())
            };
            let mut counted = SendBacks::default();
            counted.add(work);

            let (below, _) = next(&s, &lead(action), escalation_at(2));
            assert!(
                matches!(below.stage, Stage::Running { .. }),
                "{action} of {failed}"
            );
            assert_eq!(below.send_backs, counted, "{action} of {failed}");

            let (reached, actions) = next(&s, &lead(action), escalation_at(1));
            assert_eq!(names(&actions), ["exception"], "{action} of {failed}");
            assert_eq!(
                reached,
                IssueState {
                    send_backs: counted,
                    owners_word: OwnersWord::Awaited { work },
                    ..s
                },
                "{action} of {failed}"
            );
        }
        let direct = at(Stage::Exception {
            cause: Cause::Step {
                step: Step::Implement,
            },
            resume: None,
        });
        let (s, _) = next(&direct, &lead("retry"), Limits::default());
        assert_eq!(
            s.send_backs,
            send_backs(&[], &[], 1),
            "with no task files, the implementation is the finished change"
        );
    }

    #[test]
    fn a_retry_of_a_stopped_operation_is_neither_counted_nor_held() {
        let s = at(Stage::Exception {
            cause: Cause::Operation {
                operation: "the push".into(),
            },
            resume: Some(Box::new(Stage::Pushing)),
        });
        let (s, _) = next(&s, &lead("retry"), escalation_at(1));
        assert_eq!(
            (s.stage, s.send_backs),
            (Stage::Pushing, SendBacks::default())
        );
    }

    #[test]
    fn a_rescope_is_neither_counted_nor_held() {
        let s = at(Stage::Exception {
            cause: Cause::Step {
                step: Step::ScopeCheck,
            },
            resume: None,
        });
        let (s, _) = next(&s, &lead("rescope"), escalation_at(1));
        assert_eq!(
            (s.stage, s.send_backs),
            (running("requirements"), SendBacks::default())
        );
    }

    #[test]
    fn a_redesign_after_the_answer_to_a_held_lead_action_is_carried_out_without_being_counted() {
        let failed = IssueState {
            send_backs: send_backs(&[(Document::Design, 2)], &[], 1),
            ..at(Stage::Exception {
                cause: Cause::Unsettled {
                    step: Step::DesignReview,
                },
                resume: None,
            })
        };
        let s = drive(
            failed.clone(),
            vec![
                (lead("redesign"), vec!["exception"]),
                (lead("redesign"), vec!["AskOwner"]),
                (Fact::OwnerAnswered, vec!["exception"]),
            ],
            escalation_at(3),
        );
        assert_eq!(s.stage, failed.stage);
        let (s, actions) = next(&s, &lead("redesign"), escalation_at(3));
        assert_eq!(names(&actions), ["design"]);
        assert_eq!(
            (s.send_backs, s.owners_word),
            (SendBacks::default(), OwnersWord::None)
        );
    }

    #[test]
    fn an_answer_to_the_leads_own_question_keeps_the_counts_and_its_next_action_is_not_counted() {
        let counts = send_backs(&[(Document::Design, 2)], &[(0, 1)], 1);
        let s = IssueState {
            send_backs: counts.clone(),
            ..at(Stage::Exception {
                cause: Cause::Step { step: Step::Design },
                resume: None,
            })
        };
        let s = drive(
            s,
            vec![
                (lead("ask"), vec!["AskOwner"]),
                (Fact::OwnerAnswered, vec!["exception"]),
                (lead("retry"), vec!["design"]),
            ],
            escalation_at(3),
        );
        assert_eq!((s.send_backs, s.owners_word), (counts, OwnersWord::None));
    }

    #[test]
    fn a_replan_and_a_redesign_keep_the_counts_and_a_new_task_list_clears_only_the_tasks() {
        let s = IssueState {
            send_backs: send_backs(&[(Document::Design, 1)], &[(0, 2)], 3),
            ..at(Stage::Exception {
                cause: Cause::Step {
                    step: Step::Implement,
                },
                resume: None,
            })
        };
        for (action, documents) in [
            (
                "replan",
                vec![(Document::Design, 1), (Document::WorkPlan, 1)],
            ),
            ("redesign", vec![(Document::Design, 2)]),
        ] {
            let (n, _) = next(&s, &lead(action), Limits::default());
            assert_eq!(
                n.send_backs,
                send_backs(&documents, &[(0, 2)], 3),
                "{action}"
            );
            let decomposing = IssueState {
                stage: running("decompose"),
                ..n
            };
            let (n, _) = next(&decomposing, &planned(1, 1), Limits::default());
            assert_eq!(n.send_backs, send_backs(&documents, &[], 3), "{action}");
        }
    }

    #[test]
    fn a_ci_failure_past_its_limit_goes_to_the_lead_and_is_escalated_only_when_it_reaches_both() {
        let limits = |escalation| Limits {
            fix_ci_rounds: Some(1),
            escalation: Some(escalation),
            ..Limits::default()
        };
        let past_the_limit = Stage::Exception {
            cause: Cause::Step { step: Step::FixCi },
            resume: None,
        };
        let failing = IssueState {
            fix_ci_round: 1,
            send_backs: send_backs(&[], &[], 1),
            ..at(Stage::Ci)
        };

        let (only_its_limit, _) = next(&failing, &Fact::ChecksFailed, limits(3));
        assert_eq!(only_its_limit.stage, past_the_limit);
        assert_eq!(only_its_limit.owners_word, OwnersWord::None);
        assert_eq!(only_its_limit.send_backs.of(Work::Change), 1);

        let (both, _) = next(&failing, &Fact::ChecksFailed, limits(2));
        assert_eq!(both.stage, past_the_limit);
        assert_eq!(both.owners_word, OwnersWord::Awaited { work: Work::Change });
        let after_the_answer = vec![
            (lead("ask"), vec!["AskOwner"]),
            (Fact::OwnerAnswered, vec!["exception"]),
            (lead("retry"), vec!["fix-ci"]),
        ];
        let s = drive(both, after_the_answer.clone(), limits(2));
        assert_eq!((s.fix_ci_round, s.send_backs), (0, SendBacks::default()));

        let within_its_limit = IssueState {
            fix_ci_round: 0,
            ..failing
        };
        let (only_escalation, _) = next(&within_its_limit, &Fact::ChecksFailed, limits(2));
        assert_eq!(only_escalation.stage, held_for(Step::FixCi));
        let s = drive(only_escalation, after_the_answer, limits(2));
        assert_eq!((s.fix_ci_round, s.send_backs), (1, SendBacks::default()));
    }

    #[test]
    fn the_counts_the_hold_and_the_answer_are_written_and_read_back() {
        let words = [
            (
                OwnersWord::Awaited {
                    work: Work::Document(Document::Design),
                },
                json!({"state": "awaited", "work": {"document": "design"}}),
            ),
            (
                OwnersWord::Awaited {
                    work: Work::Task(0),
                },
                json!({"state": "awaited", "work": {"task": 0}}),
            ),
            (
                OwnersWord::Awaited { work: Work::Change },
                json!({"state": "awaited", "work": "change"}),
            ),
            (OwnersWord::Given, json!({"state": "given"})),
        ];
        for (owners_word, word) in words {
            let s = IssueState {
                send_backs: send_backs(&[(Document::Design, 2)], &[(0, 1)], 0),
                owners_word,
                ..at(held_for(Step::ReviewResponse))
            };
            let written = serde_json::to_string(&s).unwrap();
            let read: IssueState = serde_json::from_str(&written).unwrap();
            assert_eq!(read, s);

            let written: Value = serde_json::from_str(&written).unwrap();
            assert_eq!(written["owners_word"], word);
            assert_eq!(
                written["send_backs"],
                json!({"documents": {"design": 2}, "tasks": {"0": 1}, "change": 0})
            );
            assert_eq!(
                written["stage"]["cause"],
                json!({"cause": "sent-back", "step": "review-response"})
            );
        }
    }
}
