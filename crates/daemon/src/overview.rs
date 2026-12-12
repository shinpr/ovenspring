//! The overview the dashboard's Now shows: the factory's one state, the running sprint, what waits
//! for the owner, and where each issue of the sprint is. Every value is a code; the dashboard
//! words it.

use ovenspring_core::config::{Config, MergeBy, SlackPlace, TrackerKind, Way};
use ovenspring_core::flow::{Cause, IssueState, Stage};
use ovenspring_core::output::{Decision, StepOutput};
use ovenspring_core::phase::{Activity, Following, Phase};
use ovenspring_core::sprint::{SprintStage, SprintState};
use ovenspring_core::step::Step;
use ovenspring_integrations::channel::{DecisionKind, MessageRef, Place};
use ovenspring_store::Store;
use serde::Serialize;
use ts_rs::TS;

use crate::DaemonError;
use crate::history::Launch;
use crate::issues::IssueRecord;
use crate::owner::{DecisionRecord, DecisionStatus, ReadyNotices};
use crate::prerequisites::Missing;
use crate::records::{self, FactEvent, LaunchLine, Service};
use crate::work::{Repetition, Spend, ending_reason, phase_started, running_since};

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub goal: String,
    pub status: Status,
    pub sprint: Option<SprintLine>,
    /// Every decision waiting on the owner, sprint decisions first, then by issue.
    pub decisions: Vec<Request>,
    /// The running sprint's issues, by key.
    pub issues: Vec<IssueRow>,
    /// Where the issues come from, as the configuration names it.
    pub tracker: Option<TrackerKind>,
    /// The open tracker issues the factory last read.
    #[ts(type = "number")]
    pub open_issues: usize,
    pub last_sprint_ended_at: Option<String>,
    /// Where the lead told the owner that no open issue serves the goal, while that is the state.
    pub told_waiting: Option<records::Told>,
    /// The working agreements' pull request, while the sprint waits for it to merge.
    pub agreements: Option<String>,
    /// What the owner types after `@` to mention the factory in Slack.
    pub mention: String,
    /// The ways the owner chose to talk with the factory, or `null` while the configuration file
    /// cannot be used: the running factory may then follow an earlier choice the file no longer
    /// shows.
    pub ways: Option<Vec<Way>>,
    /// Where in Slack the factory talks with the owner, while Slack is chosen.
    pub slack_place: Option<SlackPlace>,
    /// The usable configuration names a command that starts the product, so a merge request can
    /// offer a preview; false while the configuration cannot be used.
    pub preview_enabled: bool,
}

/// The factory's one state: the first of these that holds, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Paused,
    Prerequisites,
    Unreachable,
    SettingsNotApplied,
    Proposing,
    WaitingForIssues,
    ProposalWithOwner,
    /// A sprint step could not finish and the lead is finding the way forward.
    SprintProblem,
    /// A sprint step waits for the owner's answer.
    SprintWithOwner,
    Reviewing,
    ReviewWithOwner,
    ApplyingAgreements,
    Working,
}

const ORDER: [State; 13] = [
    State::Paused,
    State::Prerequisites,
    State::Unreachable,
    State::SettingsNotApplied,
    State::Proposing,
    State::WaitingForIssues,
    State::ProposalWithOwner,
    State::SprintProblem,
    State::SprintWithOwner,
    State::Reviewing,
    State::ReviewWithOwner,
    State::ApplyingAgreements,
    State::Working,
];

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: State,
    /// Why the factory paused, when it did.
    pub reason: Option<String>,
    pub prerequisites: Vec<Missing>,
    /// A service failing to answer and since when.
    pub unreachable: Option<Unreachable>,
    /// Why `.ovenspring/config.toml` cannot be used, while it cannot.
    pub config_error: Option<String>,
    /// Which part of the sprint review runs, while it does.
    pub review_part: Option<ReviewPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Unreachable {
    pub service: Service,
    pub since: String,
    #[ts(type = r#""no-connection" | "server-error" | "rate-limited""#)]
    pub why: ovenspring_integrations::http::Unanswered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewPart {
    /// The analyzer gathers the sprint's facts.
    Facts,
    /// The lead writes the review.
    Review,
    /// The reviewer checks the proposed working agreements.
    Agreements,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SprintLine {
    pub id: String,
    pub purpose: String,
    pub started_at: Option<String>,
    /// Issues that ended: merged, closed, dropped or held.
    #[ts(type = "number")]
    pub done: usize,
    #[ts(type = "number")]
    pub total: usize,
    /// Every launch recorded for the sprint, its issues' and its own.
    pub spend: Spend,
}

/// What the owner is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Ask {
    AnswerQuestion,
    ApprovePrd,
    ApprovePrototype,
    ApproveDesign,
    ApproveMerge,
    /// `merge.by = owner`: the pull request is ready for the owner to merge.
    MergeOnGithub,
    /// The pull request the factory merges waits for the owner's approving review on GitHub.
    ApproveOnGithub,
    ApproveRecovery,
    ResolveStop,
    ApproveSprintProposal,
    /// The review is with the owner: read it, reply, or close the sprint.
    CloseSprint,
}

impl From<DecisionKind> for Ask {
    fn from(kind: DecisionKind) -> Ask {
        match kind {
            DecisionKind::Sprint => Ask::ApproveSprintProposal,
            DecisionKind::Review => Ask::CloseSprint,
            DecisionKind::Spec => Ask::AnswerQuestion,
            DecisionKind::Design => Ask::ApproveDesign,
            DecisionKind::Prototype => Ask::ApprovePrototype,
            DecisionKind::Prd => Ask::ApprovePrd,
            DecisionKind::Merge => Ask::ApproveMerge,
            DecisionKind::Recovery => Ask::ApproveRecovery,
            DecisionKind::Stopped => Ask::ResolveStop,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    pub issue: Option<String>,
    pub ask: Ask,
    /// The issue's title, or the decision's for a sprint decision.
    pub title: String,
    /// Where the owner acts: the Slack message once delivered, or the pull request to merge.
    pub link: Option<String>,
    pub delivered: bool,
}

/// A wait on the owner as the dashboard shows it: the wait, the sprint it belongs to, what it
/// asks in the decision's own words, and the work its answer holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    #[serde(flatten)]
    pub waiting: Waiting,
    /// The sprint whose work waits: the decision's, the ready issue's run's, or the sprint
    /// applying its agreements.
    pub sprint: Option<String>,
    /// The decision's text up to its details, as the owner was asked it.
    pub summary: Option<String>,
    /// For a question: the step that asked it.
    pub asked_by: Option<Step>,
    /// The sprint's issues waiting on this issue directly, by key.
    pub direct: Vec<String>,
    /// The sprint's issues waiting on it through other waiting issues, by key.
    pub indirect: Vec<String>,
    /// For a sprint approval: the proposed issues in plan order.
    pub proposed: Vec<Proposed>,
    /// For a pull request ready for the owner's merge: the Slack message telling the owner, when
    /// it was delivered for this wait in the saved place.
    pub ready_message: Option<String>,
}

/// An issue a sprint proposal names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Proposed {
    pub key: String,
    /// The title intake admitted or the held run carries; `null` when neither is at hand.
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IssueRow {
    pub key: String,
    pub title: String,
    pub now: Position,
    pub pull_request: Option<String>,
    /// When the first launch of the current phase started; none once the issue ended.
    pub phase_started_at: Option<String>,
    /// When the one launch doing the current work started, while it runs and the factory is not
    /// paused.
    pub running_since: Option<String>,
    /// The checks of the current phase and the corrections of their findings.
    pub repetition: Vec<Repetition>,
    /// The launches of this run of the issue.
    pub spend: Spend,
    /// Why it ended without merging, in the recorded words.
    pub ending_reason: Option<String>,
}

/// Where an issue is: its section, and by section its phase and activity, why it has not
/// started, or how it ended.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub section: Section,
    pub phase: Option<Phase>,
    pub activity: Option<Activity>,
    /// The task being implemented, when the change has task files.
    pub task: Option<TaskCount>,
    /// What follows the running step, when the issue's state decides it (in progress only).
    pub next: Option<Following>,
    /// What the lead is finding a way past.
    pub problem: Option<Cause>,
    /// The reviews whose findings the lead is addressing.
    pub feedback: Vec<Step>,
    /// In progress while the factory is paused.
    pub on_hold: bool,
    /// When the issue entered its current activity (in progress only).
    pub since: Option<String>,
    pub wait: Option<Wait>,
    pub ended: Option<Ending>,
    pub ended_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Section {
    You,
    InProgress,
    WaitingToStart,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaskCount {
    #[ts(type = "number")]
    pub number: usize,
    #[ts(type = "number")]
    pub of: usize,
}

/// Why an issue waits to start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "reason",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Wait {
    /// Issues it depends on are not merged yet. `lost` names one that ended without merging:
    /// the lead has to find the way past it.
    After {
        keys: Vec<String>,
        lost: Option<String>,
    },
    /// As many issues as the limit allows are under way.
    Place { held_by: Vec<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Ending {
    Merged,
    /// The lead closed it at its requirements, with evidence that it was already done.
    Closed,
    /// The lead dropped it from a problem it could not get past.
    Dropped,
    /// The owner canceled it.
    Canceled,
    /// Held for the sprint review.
    Held,
}

/// The overview as the dashboard shows it, reading the repository's settings file: its error is
/// what the owner fixes, while the running factory keeps the settings it last read without one.
pub fn of_repo(store: &Store, repo: &std::path::Path) -> Result<Overview, DaemonError> {
    let config_error = Config::load(repo).err().map(|e| e.to_string());
    let config = Config::read(repo).ok();
    overview(store, config_error, config.as_ref())
}

/// What the overview reads besides the store: why the configuration file cannot be used, which
/// only the caller that loads it knows.
pub fn overview(
    store: &Store,
    config_error: Option<String>,
    config: Option<&Config>,
) -> Result<Overview, DaemonError> {
    let tracker = config.map(|c| c.tracker.kind);
    let usable = config.filter(|_| config_error.is_none());
    let ways = usable.map(|c| c.owner.ways.iter().copied().collect());
    let goal = records::goal(store)?;
    let sprint = records::sprint(store)?;
    let all = records::issues(store)?;
    let ready = records::ready_notices(store)?;
    let saved = config.and_then(crate::slack_place);
    let pending: Vec<DecisionRecord> = records::decisions(store)?
        .into_iter()
        .filter(|d| matches!(d.status, DecisionStatus::Unsent | DecisionStatus::Pending))
        .collect();
    let stage = sprint.as_ref().map(|s| &s.stage);
    let status = status(store, stage, config_error)?;
    // A sprint runs from the owner's approval of its proposal; before that it has no issues and
    // no purpose to show as running.
    let running = sprint.as_ref().filter(|s| s.started_at.is_some());
    let purpose = sprint
        .as_ref()
        .and_then(|s| s.plan.as_ref())
        .map(|p| p.purpose.as_str());
    // The running sprint's issues, those whose work already ended included.
    let mine: Vec<IssueRecord> = match running {
        Some(s) => records::sprint_issues(store, &s.id)?,
        _ => Vec::new(),
    };
    let lines = records::launch_lines(store)?;
    let around = Around {
        issues: &all,
        sprint_issues: &mine,
        pending: &pending,
        paused: status.reason.is_some(),
        times: Times::from_lines(records::fact_events(store)?, &lines),
    };
    let launches = crate::history::join_launches(lines);
    let told_waiting = if status.state == State::WaitingForIssues {
        records::told_waiting(store)?
    } else {
        None
    };
    let files = if mine.is_empty() {
        Vec::new()
    } else {
        crate::history::item_files(store)?
    };
    let work = Work {
        store,
        launches: &launches,
        files: &files,
    };
    let mut issues: Vec<IssueRow> = mine
        .iter()
        .map(|r| issue_row(&work, r, &around))
        .collect::<Result<_, _>>()?;
    issues.sort_by(|a, b| a.key.cmp(&b.key));
    let shown = waits(
        &pending,
        &all,
        &ready,
        ShownAs {
            purpose,
            saved: saved.as_ref(),
        },
    );
    let decisions = merge_agreements(store, sprint.as_ref(), config)?
        .into_iter()
        .map(|waiting| Request {
            sprint: sprint.as_ref().map(|s| s.id.clone()),
            ..Request::of(waiting)
        })
        .chain(requests(
            store,
            shown,
            &Held {
                pending: &pending,
                issues: &all,
                sprint: sprint.as_ref(),
                sprint_issues: &mine,
            },
        )?)
        .collect();
    Ok(Overview {
        goal,
        status,
        sprint: running.map(|s| SprintLine::of(s, &mine, &launches)),
        decisions,
        issues,
        tracker,
        open_issues: open_issues(store),
        last_sprint_ended_at: last_sprint_ended_at(store)?,
        told_waiting,
        agreements: applying_where_reviewed(store, sprint.as_ref(), config)?
            .and_then(|s| s.agreements_url.clone()),
        mention: crate::prerequisites::mention(store)?,
        ways,
        slack_place: config.and_then(Config::chosen_slack).map(|s| s.place),
        preview_enabled: usable.is_some_and(|c| c.app.start.is_some()),
    })
}

/// When the latest of the sprints that ended did, read from their records alone: the overview
/// polls, and a sprint's record list reads its launches, issues and events.
fn last_sprint_ended_at(store: &Store) -> Result<Option<String>, DaemonError> {
    let mut last = None;
    for id in store.record_names("sprints")? {
        if let Some(s) = store.read_record::<SprintState>(&Store::sprint_record(&id))? {
            last = last.max(s.ended_at);
        }
    }
    Ok(last)
}

impl SprintLine {
    /// The running sprint `s`, its issues `mine` and what all their `launches` cost.
    fn of(s: &SprintState, mine: &[IssueRecord], launches: &[Launch]) -> Self {
        Self {
            id: s.id.clone(),
            purpose: s
                .plan
                .as_ref()
                .map(|p| p.purpose.clone())
                .unwrap_or_default(),
            started_at: s.started_at.clone(),
            done: mine.iter().filter(|r| r.flow.stage.is_finished()).count(),
            total: mine.len(),
            spend: Spend::of(
                launches
                    .iter()
                    .filter(|l| l.sprint.as_deref() == Some(s.id.as_str())),
            ),
        }
    }
}

/// What the rows of the running sprint read their work from: every launch and every item file,
/// read once for all the rows.
struct Work<'a> {
    store: &'a Store,
    launches: &'a [Launch],
    files: &'a [std::path::PathBuf],
}

/// One issue of the running sprint: where it is, and the work its run did.
fn issue_row(
    work: &Work<'_>,
    record: &IssueRecord,
    around: &Around<'_>,
) -> Result<IssueRow, DaemonError> {
    let now = position(record, around);
    let own: Vec<&Launch> = work
        .launches
        .iter()
        .filter(|l| l.issue.as_deref() == Some(record.key()) && l.sprint == record.sprint)
        .collect();
    let repetition = match now.phase {
        Some(phase) => {
            let in_phase: Vec<&Launch> = own
                .iter()
                .copied()
                .filter(|l| l.phase == Some(phase))
                .collect();
            let items = crate::history::items_of(work.store, record.key(), &in_phase, work.files)?;
            let installed =
                crate::history::Installed::of(record, work.launches, Some(&around.times.events))?;
            crate::work::repetition(record, &in_phase, &items, &installed)
        }
        None => Vec::new(),
    };
    Ok(IssueRow {
        key: record.key().to_owned(),
        title: record.title.clone(),
        pull_request: record.pr_url.clone(),
        phase_started_at: now
            .phase
            .and_then(|phase| phase_started(own.iter().copied(), phase)),
        running_since: running_since(record, &now, &own),
        repetition,
        spend: Spend::of(own.iter().copied()),
        ending_reason: ending_reason(record),
        now,
    })
}

/// What the requests read besides their waits: the open decisions, the working records, and the
/// current sprint with its issues, whose recorded dependencies say what waits on an answer.
pub(crate) struct Held<'a> {
    pub(crate) pending: &'a [DecisionRecord],
    pub(crate) issues: &'a [IssueRecord],
    pub(crate) sprint: Option<&'a ovenspring_core::sprint::SprintState>,
    /// The current sprint's issues, those whose work ended included.
    pub(crate) sprint_issues: &'a [IssueRecord],
}

impl Request {
    /// A wait with nothing known about what it holds.
    fn of(waiting: Waiting) -> Request {
        Request {
            waiting,
            sprint: None,
            summary: None,
            asked_by: None,
            direct: Vec::new(),
            indirect: Vec::new(),
            proposed: Vec::new(),
            ready_message: None,
        }
    }
}

/// Each wait as the dashboard shows it: the sprint it belongs to, the decision's ask, and what
/// its answer holds.
pub(crate) fn requests(
    store: &Store,
    waits: Vec<OwnerWait>,
    held: &Held<'_>,
) -> Result<Vec<Request>, DaemonError> {
    let current = held.sprint.map(|s| s.id.as_str());
    let mut out = Vec::new();
    for w in waits {
        let decision = w
            .decision
            .as_deref()
            .and_then(|id| held.pending.iter().find(|d| d.id == id));
        let working = |key: &str| held.issues.iter().find(|r| r.key() == key);
        let sprint = match (decision, w.shown.issue.as_deref()) {
            (Some(d), _) if d.sprint.is_some() => d.sprint.clone(),
            (_, Some(key)) => working(key).and_then(|r| r.sprint.clone()),
            (_, None) => current.map(str::to_owned),
        };
        let (direct, indirect) = match (w.shown.issue.as_deref(), sprint.as_deref()) {
            (Some(key), Some(id)) if Some(id) == current => {
                let plan = held.sprint.and_then(|s| s.plan.as_ref());
                dependents(key, held.sprint_issues, plan.map_or(&[][..], |p| &p.issues))
            }
            (Some(key), Some(id)) => dependents(key, &records::sprint_issues(store, id)?, &[]),
            _ => (Vec::new(), Vec::new()),
        };
        let proposed = match held.sprint {
            Some(s)
                if w.shown.ask == Ask::ApproveSprintProposal
                    && sprint.as_deref() == Some(s.id.as_str()) =>
            {
                proposed(store, s)?
            }
            _ => Vec::new(),
        };
        out.push(Request {
            sprint,
            summary: decision.and_then(|d| summary_of(&d.text)),
            asked_by: decision.and_then(|d| d.asked_by),
            direct,
            indirect,
            proposed,
            ready_message: if decision.is_none() && w.shown.issue.is_some() && w.shown.delivered {
                w.message.and_then(|m| m.permalink)
            } else {
                None
            },
            waiting: w.shown,
        });
    }
    Ok(out)
}

/// The first paragraph of a decision's text before its details: what the owner is asked.
fn summary_of(text: &str) -> Option<String> {
    let (summary, _) = crate::owner::split_details(text);
    summary
        .split("\n\n")
        .map(str::trim)
        .find(|p| !p.is_empty())
        .map(str::to_owned)
}

/// The issues still waiting on `root`, from the sprint's recorded dependencies: those depending
/// on it directly, and those depending on it through other waiting issues. An issue in `records`
/// reads its record; a planned issue not yet put on the board reads its plan entry. Issues that
/// finished wait on nothing. Each set is in key order, each key once.
fn dependents(
    root: &str,
    records: &[IssueRecord],
    plan: &[ovenspring_core::output::PlannedIssue],
) -> (Vec<String>, Vec<String>) {
    let mut edges: Vec<(&str, &[String])> = records
        .iter()
        .filter(|r| !r.flow.stage.is_finished())
        .map(|r| (r.key(), r.depends_on.as_slice()))
        .collect();
    for p in plan {
        if !records.iter().any(|r| r.key() == p.key) {
            edges.push((p.key.as_str(), p.depends_on.as_slice()));
        }
    }
    let on = |key: &str| -> Vec<String> {
        edges
            .iter()
            .filter(|(_, deps)| deps.iter().any(|d| d == key))
            .map(|(k, _)| (*k).to_owned())
            .collect()
    };
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    seen.insert(root.to_owned());
    let mut direct: Vec<String> = on(root);
    direct.retain(|k| seen.insert(k.clone()));
    direct.sort();
    let mut indirect = Vec::new();
    let mut frontier = direct.clone();
    while let Some(key) = frontier.pop() {
        for k in on(&key) {
            if seen.insert(k.clone()) {
                indirect.push(k.clone());
                frontier.push(k);
            }
        }
    }
    indirect.sort();
    (direct, indirect)
}

/// The issues sprint `s` proposes, in plan order, each with the title intake admitted or its held
/// run carries.
fn proposed(
    store: &Store,
    s: &ovenspring_core::sprint::SprintState,
) -> Result<Vec<Proposed>, DaemonError> {
    let Some(plan) = s.plan.as_ref() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for p in &plan.issues {
        let title = match records::issue(store, &p.key)? {
            Some(r) => Some(r.title),
            None => std::fs::read_to_string(store.source(&format!("issues/{}.md", p.key)))
                .ok()
                .and_then(|text| {
                    ovenspring_integrations::tracker::TrackerIssue::heading(&p.key, &text)
                })
                .map(|(title, _)| title),
        };
        out.push(Proposed {
            key: p.key.clone(),
            title,
        });
    }
    Ok(out)
}

/// The factory's one state, with what explains it.
fn status(
    store: &Store,
    stage: Option<&SprintStage>,
    config_error: Option<String>,
) -> Result<Status, DaemonError> {
    let reason = records::pause_reason(store)?;
    let prerequisites = crate::prerequisites::missing(store)?;
    let unreachable = crate::errors::Errors::read(store)?
        .unreachable()
        .into_iter()
        .next()
        .map(|(service, f)| Unreachable {
            service,
            since: f.since,
            why: f.why,
        });
    Ok(Status {
        state: first_holding(|state| match state {
            State::Paused => reason.is_some(),
            State::Prerequisites => !prerequisites.is_empty(),
            State::Unreachable => unreachable.is_some(),
            State::SettingsNotApplied => config_error.is_some(),
            State::Proposing => stage.is_none_or(|s| *s == SprintStage::Proposing),
            State::WaitingForIssues => stage == Some(&SprintStage::WaitingForIssues),
            State::ProposalWithOwner => stage == Some(&SprintStage::AwaitingApproval),
            State::SprintProblem => stage == Some(&SprintStage::Exception),
            State::SprintWithOwner => {
                matches!(stage, Some(SprintStage::Asking { .. }))
            }
            State::Reviewing => review_part(stage).is_some(),
            State::ReviewWithOwner => stage == Some(&SprintStage::AwaitingReviewApproval),
            State::ApplyingAgreements => stage == Some(&SprintStage::ApplyingAgreements),
            State::Working => true,
        }),
        reason,
        prerequisites,
        unreachable,
        config_error,
        review_part: review_part(stage),
    })
}

/// The sprint applying its review's changes where they were prepared and checked: only then is
/// its pull request the owner's to act on. Read on every call, so a switch of where the files are
/// kept hides it at once, also while the factory is paused. Without a readable configuration the
/// files count as kept in the repository, their default.
fn applying_where_reviewed<'a>(
    store: &Store,
    sprint: Option<&'a ovenspring_core::sprint::SprintState>,
    config: Option<&Config>,
) -> Result<Option<&'a ovenspring_core::sprint::SprintState>, DaemonError> {
    let Some(s) = sprint.filter(|s| s.stage == SprintStage::ApplyingAgreements) else {
        return Ok(None);
    };
    let in_repository = config.is_none_or(|c| c.agreements.in_repository);
    let applies = records::review_record(store, &s.id)?.applies(in_repository);
    Ok(applies.then_some(s))
}

/// The working agreements' pull request, when it waits on the owner: to merge it under
/// `merge.by = owner`, or to approve it where GitHub requires a review before the factory merges.
/// Nothing waits on the owner until the pull request is open; opening it is the factory's.
pub(crate) fn merge_agreements(
    store: &Store,
    sprint: Option<&ovenspring_core::sprint::SprintState>,
    config: Option<&Config>,
) -> Result<Option<Waiting>, DaemonError> {
    let applying = applying_where_reviewed(store, sprint, config)?;
    Ok(applying.zip(config).and_then(|(s, config)| {
        let link = s.agreements_url.clone()?;
        let ask = match config.merge.by {
            MergeBy::Owner => Ask::MergeOnGithub,
            MergeBy::Factory if s.agreements_need_approval => Ask::ApproveOnGithub,
            MergeBy::Factory => return None,
        };
        Some(Waiting {
            issue: None,
            ask,
            title: "Working agreements and knowledge".into(),
            link: Some(link),
            delivered: true,
        })
    }))
}

fn open_issues(store: &Store) -> usize {
    std::fs::read_dir(store.root().join("sources/issues")).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
            .count()
    })
}

fn first_holding(holds: impl Fn(State) -> bool) -> State {
    ORDER
        .into_iter()
        .find(|state| holds(*state))
        .unwrap_or(State::Working)
}

fn review_part(stage: Option<&SprintStage>) -> Option<ReviewPart> {
    match stage? {
        SprintStage::Collecting => Some(ReviewPart::Facts),
        SprintStage::Reviewing => Some(ReviewPart::Review),
        SprintStage::CheckingAgreements => Some(ReviewPart::Agreements),
        SprintStage::Proposing
        | SprintStage::AwaitingApproval
        | SprintStage::Running
        | SprintStage::AwaitingReviewApproval
        | SprintStage::ApplyingAgreements
        | SprintStage::WaitingForIssues
        | SprintStage::Exception
        | SprintStage::Asking { .. } => None,
    }
}

/// A wait on the owner as the dashboard shows it, with the message that asked the owner: the
/// thread its reminders go to, and through its `ts`, when the wait began.
pub(crate) struct OwnerWait {
    pub(crate) shown: Waiting,
    pub(crate) message: Option<MessageRef>,
    /// The decision that asks; none for a pull request ready for the owner to merge on GitHub.
    pub(crate) decision: Option<String>,
}

/// How a reader of [`waits`] shows them. The daemon's own reads, which move and remind each wait
/// by its recorded message, take the default.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ShownAs<'a> {
    /// The purpose the sprint proposes or reached for, which names a decision about the sprint.
    pub(crate) purpose: Option<&'a str>,
    /// The Slack place the configuration names, while Slack is chosen (`crate::slack_place`): a
    /// message in another place is shown as not delivered and not linked, from the moment the
    /// place is saved, since the daemon posts that wait again in the saved place.
    pub(crate) saved: Option<&'a Place>,
}

/// The pending decisions, with each issue ready for the owner to merge on GitHub, which has no
/// decision of its own. This is the one reading of what waits on the owner: the dashboard shows
/// it and the reminder replies to its messages, so with the default [`ShownAs`] a wait is
/// `delivered` exactly when it has a message to remind in.
pub(crate) fn waits(
    pending: &[DecisionRecord],
    issues: &[IssueRecord],
    ready: &ReadyNotices,
    shown_as: ShownAs<'_>,
) -> Vec<OwnerWait> {
    let ShownAs { purpose, saved } = shown_as;
    let title_of = |key: &str| {
        issues
            .iter()
            .find(|r| r.key() == key)
            .map(|r| r.title.clone())
    };
    let in_saved = |m: &MessageRef| saved.is_none_or(|p| *p == m.place);
    let wait = |shown: Waiting, message: Option<MessageRef>, decision: Option<String>| OwnerWait {
        shown: Waiting {
            delivered: message.as_ref().is_some_and(in_saved),
            ..shown
        },
        message,
        decision,
    };
    let mut out: Vec<OwnerWait> = pending
        .iter()
        .map(|d| {
            let message = d
                .message
                .clone()
                .filter(|_| d.status == DecisionStatus::Pending);
            let shown = Waiting {
                issue: d.issue.clone(),
                ask: d.kind.into(),
                title: d
                    .issue
                    .as_deref()
                    .and_then(title_of)
                    .or_else(|| purpose.map(str::to_owned))
                    .unwrap_or_else(|| d.title.clone()),
                link: message
                    .as_ref()
                    .filter(|m| in_saved(m))
                    .and_then(|m| m.permalink.clone()),
                delivered: false,
            };
            wait(shown, message, Some(d.id.clone()))
        })
        .chain(
            issues
                .iter()
                .filter(|r| r.flow.stage == Stage::ReadyForOwner)
                .map(|r| {
                    let shown = Waiting {
                        issue: Some(r.key().to_owned()),
                        ask: Ask::MergeOnGithub,
                        title: r.title.clone(),
                        link: r.pr_url.clone(),
                        delivered: false,
                    };
                    // An earlier entry's message is not this wait's.
                    let message = ready
                        .get(r.key())
                        .filter(|n| r.ready_since.as_ref() == Some(&n.since))
                        .map(|n| n.message.clone());
                    wait(shown, message, None)
                }),
        )
        .collect();
    out.sort_by(|a, b| a.shown.issue.cmp(&b.shown.issue));
    out
}

/// When each issue entered its current stage, and when its launches started.
pub(crate) struct Times {
    events: Vec<FactEvent>,
    launches: Vec<(String, Step, String)>,
}

impl Times {
    pub(crate) fn from_lines(events: Vec<FactEvent>, lines: &[LaunchLine]) -> Times {
        let launches = lines
            .iter()
            .filter_map(|l| match l {
                LaunchLine::Start(s) => Some((s.issue.clone()?, s.step, s.at.clone())),
                LaunchLine::End(_) => None,
            })
            .collect();
        Times { events, launches }
    }

    /// When the issue last changed stage.
    fn entered(&self, key: &str) -> Option<&str> {
        self.events
            .iter()
            .rev()
            .find(|e| e.issue == key && e.from != e.to)
            .map(|e| e.at.as_str())
    }

    /// When the issue entered what it is doing now: for a running step, its latest launch.
    fn since(&self, key: &str, state: &IssueState) -> Option<String> {
        let entered = self.entered(key);
        let step = if let Stage::Running { step } = state.stage {
            Some(step)
        } else if matches!(state.stage, Stage::Exception { .. }) {
            Some(Step::Exception)
        } else {
            None
        };
        let launched = step.and_then(|step| {
            self.launches
                .iter()
                .rev()
                .find(|(k, s, _)| k == key && *s == step)
                .map(|(_, _, at)| at.as_str())
        });
        // RFC 3339 times in one zone order as text.
        launched.max(entered).map(str::to_owned)
    }
}

/// What placing an issue reads besides its own record.
pub(crate) struct Around<'a> {
    /// Every working record, for the places a queued issue waits on.
    pub(crate) issues: &'a [IssueRecord],
    /// The issues of the placed record's sprint, those whose work ended included, for the
    /// dependencies a queued issue waits on.
    pub(crate) sprint_issues: &'a [IssueRecord],
    pub(crate) pending: &'a [DecisionRecord],
    pub(crate) paused: bool,
    pub(crate) times: Times,
}

/// Where `record` is.
pub(crate) fn position(record: &IssueRecord, around: &Around<'_>) -> Position {
    let Around {
        issues: all,
        sprint_issues,
        pending,
        paused,
        times,
    } = around;
    let paused = *paused;
    let key = record.key();
    let flow = &record.flow;
    let asked = pending.iter().any(|d| d.issue.as_deref() == Some(key));
    let section = section(&flow.stage, asked);
    let in_progress = section == Section::InProgress;
    let ended = ending(record);
    Position {
        section,
        phase: flow.phase().filter(|_| section != Section::Done),
        activity: flow.activity().filter(|_| in_progress),
        task: flow
            .task_of()
            .filter(|_| in_progress)
            .map(|(number, of)| TaskCount { number, of }),
        next: flow.following().filter(|_| in_progress),
        problem: if let Stage::Exception { cause, .. } = &flow.stage
            && in_progress
        {
            Some(cause.clone())
        } else {
            None
        },
        feedback: if in_progress { flow.feedback() } else { vec![] },
        on_hold: paused && in_progress,
        since: in_progress.then(|| times.since(key, flow)).flatten(),
        wait: (section == Section::WaitingToStart).then(|| wait(record, all, sprint_issues)),
        // The run's own end, so an earlier run's page never takes a later run's time.
        ended_at: ended.and(record.ended_at.clone()),
        ended,
    }
}

fn section(stage: &Stage, asked: bool) -> Section {
    match stage {
        Stage::Merged | Stage::Dropped | Stage::Held => Section::Done,
        Stage::Queued => Section::WaitingToStart,
        Stage::Asking { .. }
        | Stage::LeadAsking { .. }
        | Stage::Stopped { .. }
        | Stage::AwaitingRecovery { .. }
        | Stage::AwaitingApproval { .. }
        | Stage::HeldForOwner
        | Stage::ReadyForOwner => Section::You,
        Stage::Running { .. }
        | Stage::Reviewing
        | Stage::Committing { .. }
        | Stage::Pushing
        | Stage::Ci
        | Stage::WaitingBots
        | Stage::WaitingReview
        | Stage::Gate
        | Stage::BlockedOnGitHub
        | Stage::Exception { .. } => {
            if asked {
                Section::You
            } else {
                Section::InProgress
            }
        }
    }
}

/// How the record's run ended; `None` while it has not.
pub(crate) fn ending(record: &IssueRecord) -> Option<Ending> {
    Some(match record.flow.stage {
        Stage::Merged => Ending::Merged,
        Stage::Held => Ending::Held,
        Stage::Dropped if record.canceled.is_some() => Ending::Canceled,
        Stage::Dropped => match record.output(Step::Requirements) {
            Some(StepOutput::Requirements(r)) if r.decision == Decision::Close => Ending::Closed,
            _ => Ending::Dropped,
        },
        Stage::Queued
        | Stage::Running { .. }
        | Stage::Asking { .. }
        | Stage::LeadAsking { .. }
        | Stage::Stopped { .. }
        | Stage::AwaitingRecovery { .. }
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
        | Stage::Exception { .. } => return None,
    })
}

/// Why a queued issue has not started: the issues of its sprint it depends on that are not
/// merged, or else the working issues holding the places.
fn wait(record: &IssueRecord, all: &[IssueRecord], sprint_issues: &[IssueRecord]) -> Wait {
    let keys = crate::sprint::unmerged_dependencies(record, sprint_issues);
    if keys.is_empty() {
        Wait::Place {
            held_by: crate::sprint::under_way(all)
                .map(|r| r.key().to_owned())
                .collect(),
        }
    } else {
        Wait::After {
            lost: crate::sprint::lost_dependency(record, sprint_issues),
            keys,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repository holding `config` as its settings file (none for `None`), and its state.
    fn repo_with(config: Option<&str>) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        if let Some(text) = config {
            let file = dir.path().join(ovenspring_core::config::CONFIG_FILE);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let store = Store::open(dir.path().join("state")).unwrap();
        (dir, store)
    }

    const ROLES_AND_TRACKER: &str = r#"
[roles.lead]
cli = "codex"
[roles.executor]
cli = "codex"
[roles.reviewer]
cli = "codex"
[roles.analyzer]
cli = "codex"
[tracker]
kind = "linear"
team = "ACME"
"#;

    #[test]
    fn a_settings_file_that_loads_gives_the_chosen_ways() {
        let (dir, store) = repo_with(Some(&format!(
            "{ROLES_AND_TRACKER}[owner]\nways = [\"session\"]\n"
        )));

        let overview = of_repo(&store, dir.path()).unwrap();

        assert_eq!(overview.status.config_error, None);
        assert_eq!(overview.ways, Some(vec![Way::Session]));
        assert_eq!(
            serde_json::to_value(&overview).unwrap()["ways"],
            serde_json::json!(["session"])
        );
    }

    #[test]
    fn a_settings_file_the_check_refuses_gives_no_ways() {
        // The file names its ways; only the refused base branch makes it unusable.
        let (dir, store) = repo_with(Some(&format!(
            "{ROLES_AND_TRACKER}[repo]\nbase_branch = \"\"\n[owner]\nways = [\"session\"]\n"
        )));

        let overview = of_repo(&store, dir.path()).unwrap();

        assert!(
            overview
                .status
                .config_error
                .as_deref()
                .is_some_and(|e| e.contains("repo.base_branch")),
            "{:?}",
            overview.status.config_error
        );
        assert_eq!(overview.ways, None);
        assert_eq!(
            serde_json::to_value(&overview).unwrap()["ways"],
            serde_json::Value::Null
        );
    }

    #[test]
    fn no_settings_file_gives_no_ways() {
        let (dir, store) = repo_with(None);

        let overview = of_repo(&store, dir.path()).unwrap();

        assert_eq!(overview.ways, None);
    }

    /// A sprint issue `key` depending on `on`, at `stage`.
    fn planned(key: &str, on: &[&str], stage: Stage) -> IssueRecord {
        let mut r = IssueRecord::new(key, key, on.iter().map(|k| (*k).to_owned()).collect(), "s");
        r.flow.stage = stage;
        r
    }

    #[test]
    fn what_waits_on_an_issue_is_its_direct_dependents_then_the_rest_of_the_chain_once_each() {
        // GH-206 and GH-209 wait on GH-204; GH-207 waits on both (a diamond); GH-210 is planned
        // but not yet on the board and waits on GH-207; GH-205 waits on GH-204 but has merged.
        let records = [
            planned("GH-204", &[], Stage::Asking { step: Step::Design }),
            planned("GH-206", &["GH-204"], Stage::Queued),
            planned("GH-209", &["GH-204"], Stage::Queued),
            planned("GH-207", &["GH-206", "GH-209"], Stage::Queued),
            planned("GH-205", &["GH-204"], Stage::Merged),
            planned("GH-211", &[], Stage::Queued),
        ];
        let plan = [ovenspring_core::output::PlannedIssue {
            key: "GH-210".into(),
            depends_on: vec!["GH-207".into()],
        }];

        assert_eq!(
            dependents("GH-204", &records, &plan),
            (
                vec!["GH-206".to_owned(), "GH-209".to_owned()],
                vec!["GH-207".to_owned(), "GH-210".to_owned()]
            )
        );
        assert_eq!(dependents("GH-211", &records, &plan), (vec![], vec![]));
    }

    #[test]
    fn a_questions_summary_is_its_first_paragraph_before_the_details() {
        assert_eq!(
            summary_of(
                "Should reminders go to customers?\n\nThey could go to you.\n\n## Context\nMore."
            ),
            Some("Should reminders go to customers?".to_owned())
        );
        assert_eq!(summary_of("## Only details"), None);
    }

    #[test]
    fn the_state_is_the_first_that_holds_in_order() {
        let state = |holding: &[State]| first_holding(|s| holding.contains(&s));
        assert_eq!(
            state(&[State::Working, State::Proposing, State::Paused]),
            State::Paused
        );
        assert_eq!(
            state(&[State::Proposing, State::Unreachable]),
            State::Unreachable
        );
        assert_eq!(state(&[]), State::Working);
    }

    #[test]
    fn an_issue_with_a_decision_waits_for_the_owner_whatever_it_runs() {
        assert_eq!(section(&Stage::Ci, false), Section::InProgress);
        assert_eq!(section(&Stage::Ci, true), Section::You);
        assert_eq!(section(&Stage::ReadyForOwner, false), Section::You);
        assert_eq!(section(&Stage::Merged, true), Section::Done);
        assert_eq!(section(&Stage::Queued, false), Section::WaitingToStart);
    }

    fn served(stage: Stage) -> serde_json::Value {
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        record.flow.stage = stage;
        let around = Around {
            issues: &[],
            sprint_issues: &[],
            pending: &[],
            paused: false,
            times: Times {
                events: vec![],
                launches: vec![],
            },
        };
        serde_json::to_value(position(&record, &around)).unwrap()
    }

    /// A decision about ACME-1 waiting in channel `C01` (recorded before places existed, so
    /// without `place`), and ACME-2 waiting for its merge with its ready message in `C01`.
    fn waiting_in_the_channel() -> (Vec<DecisionRecord>, Vec<IssueRecord>, ReadyNotices) {
        let decision: DecisionRecord = serde_json::from_value(serde_json::json!({
            "id": "spec-1", "kind": "spec", "issue": "ACME-1", "sha": null, "categories": [],
            "title": "Archived orders?", "text": "Include archived orders?", "status": "pending",
            "answer": null,
            "message": {"channel": "C01", "ts": "1800000000.000001",
                        "permalink": "https://acme.slack.test/archives/C01/p1800000000000001"}
        }))
        .unwrap();
        let mut asking = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        asking.flow.stage = Stage::Asking {
            step: Step::Requirements,
        };
        let mut ready = IssueRecord::new("ACME-2", "Search", vec![], "20261121-090500");
        ready.flow.stage = Stage::ReadyForOwner;
        ready.pr_url = Some("https://github.test/acme/storefront/pull/7".into());
        ready.ready_since = Some("2026-11-21T09:05:00Z".into());
        let notices: ReadyNotices = serde_json::from_value(serde_json::json!({
            "ACME-2": {"since": "2026-11-21T09:05:00Z",
                       "message": {"channel": "C01", "ts": "1800000001.000001", "permalink": null,
                                   "place": {"channel": "C01"}}}
        }))
        .unwrap();
        (vec![decision], vec![asking, ready], notices)
    }

    fn shown(saved: Option<&Place>) -> Vec<(bool, Option<String>)> {
        let (pending, issues, ready) = waiting_in_the_channel();
        waits(
            &pending,
            &issues,
            &ready,
            ShownAs {
                purpose: None,
                saved,
            },
        )
        .into_iter()
        .map(|w| (w.shown.delivered, w.shown.link))
        .collect()
    }

    const PERMALINK: &str = "https://acme.slack.test/archives/C01/p1800000000000001";
    const PULL: &str = "https://github.test/acme/storefront/pull/7";

    #[test]
    fn a_wait_whose_message_is_in_another_place_than_the_saved_one_is_not_delivered() {
        let saved = Place::DirectMessage("U01".into());

        assert_eq!(
            shown(Some(&saved)),
            [(false, None), (false, Some(PULL.to_owned()))]
        );
    }

    #[test]
    fn a_wait_whose_message_is_in_the_saved_place_is_delivered_with_its_link() {
        let saved = Place::Channel("C01".into());

        assert_eq!(
            shown(Some(&saved)),
            [
                (true, Some(PERMALINK.to_owned())),
                (true, Some(PULL.to_owned()))
            ]
        );
    }

    #[test]
    fn without_slack_a_wait_shows_its_recorded_message() {
        assert_eq!(
            shown(None),
            [
                (true, Some(PERMALINK.to_owned())),
                (true, Some(PULL.to_owned()))
            ]
        );
    }

    #[test]
    fn the_daemon_reads_each_wait_with_the_message_it_moves_and_reminds() {
        let (pending, issues, ready) = waiting_in_the_channel();
        let saved = Place::DirectMessage("U01".into());

        let messages: Vec<Option<MessageRef>> = waits(
            &pending,
            &issues,
            &ready,
            ShownAs {
                purpose: None,
                saved: Some(&saved),
            },
        )
        .into_iter()
        .map(|w| w.message)
        .collect();

        assert_eq!(
            messages
                .iter()
                .map(|m| m.as_ref().map(|m| m.place.clone()))
                .collect::<Vec<_>>(),
            [
                Some(Place::Channel("C01".into())),
                Some(Place::Channel("C01".into()))
            ]
        );
    }

    #[test]
    fn the_overview_names_the_saved_place_while_slack_is_chosen() {
        let (dir, store) = repo_with(Some(&format!(
            "{ROLES_AND_TRACKER}[slack]\nplace = \"direct-message\"\nowners = [\"U01\"]\n"
        )));

        let overview = of_repo(&store, dir.path()).unwrap();

        assert_eq!(
            serde_json::to_value(&overview).unwrap()["slackPlace"],
            "direct-message"
        );
    }

    #[test]
    fn an_unsettled_review_is_served_as_the_lead_addressing_that_reviews_feedback() {
        let unsettled = Cause::Unsettled {
            step: Step::DesignReview,
        };
        let now = served(Stage::Exception {
            cause: unsettled.clone(),
            resume: None,
        });
        assert_eq!(now["section"], "in-progress");
        assert_eq!(
            now["problem"],
            serde_json::json!({"cause": "unsettled", "step": "design-review"})
        );
        assert_eq!(now["feedback"], serde_json::json!(["design-review"]));
        assert_eq!(now["activity"], serde_json::Value::Null);

        let asking = served(Stage::LeadAsking {
            cause: unsettled,
            resume: None,
        });
        assert_eq!(asking["section"], "you");
        assert_eq!(asking["problem"], serde_json::Value::Null);
        assert_eq!(asking["feedback"], serde_json::json!([]));
    }

    /// The overview while the sprint applies a review prepared in `place`, its pull request open
    /// for the owner to merge, with the files kept in the repository or not.
    fn applying_agreements(
        place: ovenspring_core::sprint::ReviewPlace,
        in_repository: bool,
    ) -> Overview {
        let (dir, store) = repo_with(Some(&format!(
            "{ROLES_AND_TRACKER}[merge]\nby = \"owner\"\n[agreements]\nin_repository = {in_repository}\n"
        )));
        let (mut sprint, _) = ovenspring_core::sprint::begin("s1");
        sprint.stage = SprintStage::ApplyingAgreements;
        sprint.agreements_pr = Some(9);
        sprint.agreements_url = Some("https://github.com/acme/app/pull/9".into());
        store.write_record(crate::records::SPRINT, &sprint).unwrap();
        crate::records::save_review_record(
            &store,
            &ovenspring_core::sprint::ReviewRecord {
                place,
                ..ovenspring_core::sprint::ReviewRecord::of("s1", None)
            },
        )
        .unwrap();
        of_repo(&store, dir.path()).unwrap()
    }

    #[test]
    fn the_agreements_pull_request_waits_on_the_owner_only_where_its_review_applies() {
        use ovenspring_core::sprint::ReviewPlace;
        for (place, in_repository, shown) in [
            (ReviewPlace::Repository, true, true),
            (ReviewPlace::Repository, false, false),
            (ReviewPlace::Mixed, true, false),
            (ReviewPlace::Machine, true, false),
        ] {
            let overview = applying_agreements(place, in_repository);

            let case = format!("{place:?}, in_repository = {in_repository}");
            assert_eq!(
                overview.agreements.as_deref(),
                shown.then_some("https://github.com/acme/app/pull/9"),
                "{case}"
            );
            assert_eq!(
                overview
                    .decisions
                    .iter()
                    .any(|w| w.waiting.ask == Ask::MergeOnGithub),
                shown,
                "{case}"
            );
        }
    }
}
