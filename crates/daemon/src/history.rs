//! What happened, read back from the records: each launch with its end, one issue in depth and the
//! sprints that ended.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use ovenspring_core::config::{Cli, Role};
use ovenspring_core::flow::Fact;
use ovenspring_core::item::{Item, Status};
use ovenspring_core::output::{
    CheckResult, Decision, Disposition, DocumentOutput, ExecutorOutput, KeyResult, Reconciliation,
    Review, Scale, ScopeCheckOutput, StepOutput,
};
use ovenspring_core::phase::Phase;
use ovenspring_core::sprint::{SprintStage, SprintState};
use ovenspring_core::step::Step;
use ovenspring_integrations::channel::{DecisionKind, Place};
use ovenspring_store::{Store, StoreError};
use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::DaemonError;
use crate::issues::IssueRecord;
use crate::overview::{Around, Ending, Held, Position, Request, Section, Times, position, waits};
use crate::owner::{AnswerKind, By, DecisionRecord, DecisionStatus};
use crate::records::{self, FactEvent, LaunchLine};
use crate::work::Spend;

/// One launch: its start, and its end once it ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Launch {
    pub(crate) item: String,
    pub(crate) attempt: u32,
    pub(crate) step: Step,
    pub(crate) phase: Option<Phase>,
    pub(crate) role: Role,
    pub(crate) issue: Option<String>,
    pub(crate) sprint: Option<String>,
    pub(crate) cli: Cli,
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    pub(crate) started_at: String,
    pub(crate) ended_at: Option<String>,
    /// Why it failed, when it did.
    pub(crate) failure: Option<String>,
    pub(crate) cost_usd: Option<f64>,
    /// A design-phase step's preparation turn.
    pub(crate) prepare: bool,
}

/// Every launch in `launches.jsonl`, oldest first, each with its end when it ended.
fn launches(store: &Store) -> Result<Vec<Launch>, DaemonError> {
    Ok(join_launches(records::launch_lines(store)?))
}

pub(crate) fn join_launches(lines: Vec<LaunchLine>) -> Vec<Launch> {
    let mut out: Vec<Launch> = Vec::new();
    for line in lines {
        match line {
            LaunchLine::Start(start) => out.push(Launch {
                item: start.item,
                attempt: start.attempt,
                step: start.step,
                phase: start.phase,
                role: start.role,
                issue: start.issue,
                sprint: start.sprint,
                cli: start.cli,
                model: start.model,
                effort: start.effort,
                started_at: start.at,
                ended_at: None,
                failure: None,
                cost_usd: None,
                prepare: start.prepare,
            }),
            LaunchLine::End(end) => {
                if let Some(l) = out
                    .iter_mut()
                    .rev()
                    .find(|l| l.item == end.item && l.attempt == end.attempt)
                {
                    l.ended_at = Some(end.at);
                    l.failure = end.failure;
                    l.cost_usd = end.cost_usd;
                    // The model that ran, where the role left it to the CLI.
                    if end.model.is_some() {
                        l.model = end.model;
                    }
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetail {
    pub key: String,
    /// The sprint whose run of the issue this is.
    pub sprint: Option<String>,
    /// The run is the issue's working record, so live actions reach it; a run that ended, or a
    /// held run's copy in the sprint it was carried out of, is past work.
    pub live: bool,
    /// When the run began, naming it to the actions offered on its page.
    pub begun_at: String,
    pub title: String,
    pub tracker: Option<String>,
    pub pull_request: Option<String>,
    /// The issue has a prototype to open.
    pub prototype: bool,
    pub now: Position,
    /// What the owner is asked about this run of the issue, while they are.
    pub decision: Option<Request>,
    pub scale: Option<Scale>,
    /// What the scale was judged from: the requirements' cost drivers.
    pub scale_evidence: Vec<String>,
    /// The outcome the issue is to reach, from its requirements.
    pub outcome: Option<String>,
    pub non_goals: Vec<String>,
    pub path: Vec<PhaseSpan>,
    pub findings: Vec<FindingLine>,
    /// Why the owner canceled it, in their words; empty when they gave none.
    pub canceled: Option<String>,
    /// Why it ended without merging, in the recorded words.
    pub ending_reason: Option<String>,
    /// The owner's answers to this run's decisions, in the order given.
    pub answers: Vec<AnsweredDecision>,
    /// The documents and prototype this run's steps wrote, as recorded, each once, in launch
    /// order.
    pub documents: Vec<String>,
    /// A launched item or its output could not be read: what is shown is what could.
    pub history_incomplete: bool,
    #[ts(type = "number")]
    pub launches: usize,
    pub cost_usd: f64,
    /// Ended launches whose CLI reported no cost.
    #[ts(type = "number")]
    pub uncosted: usize,
}

/// A decision of the run the owner answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AnsweredDecision {
    /// What the owner was asked, up to the decision's details.
    pub question: String,
    pub kind: AnswerKind,
    /// The owner's words, when the answer had any.
    pub text: Option<String>,
    pub at: String,
    pub via: AnsweredVia,
}

/// Where the owner answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum AnsweredVia {
    Slack,
    Mcp,
}

/// One of the five phases on the issue's path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PhaseSpan {
    pub phase: Phase,
    pub state: PhaseState,
    /// The first launch in the phase.
    pub started_at: Option<String>,
    /// The last launch in the phase to end.
    pub ended_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum PhaseState {
    Done,
    Now,
    Ahead,
    Skipped,
}

/// One review finding and how it was answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FindingLine {
    pub source: FindingSource,
    pub text: String,
    /// None while unanswered.
    pub disposition: Option<Disposition>,
    pub answer: Option<String>,
}

/// Who raised a finding: one of the factory's reviews, or a person's comment on the pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum FindingSource {
    Review { review: Step, round: u32 },
    Comment { author: String },
}

/// Every item file, archived and active: what [`items_of`] picks one run's items from, read once
/// for all the issues a page shows.
pub(crate) fn item_files(store: &Store) -> Result<Vec<PathBuf>, DaemonError> {
    Ok(store
        .archived_items()?
        .into_iter()
        .chain(store.active_items()?)
        .collect())
}

/// The items of one run of the issue among `files` (see [`item_files`]), in the order they first
/// launched: those its `launches` name, so another run's items are left out. An item's name only
/// orders to the second, and several are filed within one.
pub(crate) fn items_of(
    store: &Store,
    key: &str,
    launches: &[&Launch],
    files: &[PathBuf],
) -> Result<Vec<(String, Item)>, DaemonError> {
    let names: Vec<&str> = launches.iter().map(|l| l.item.as_str()).collect();
    let paths = files
        .iter()
        .filter(|path| names.contains(&ovenspring_store::item_name(path).as_str()))
        .cloned();
    Ok(in_launch_order(store, key, paths, &names)?
        .into_iter()
        .map(|(path, item)| (ovenspring_store::item_name(&path), item))
        .collect())
}

/// The issue's ended items, at their archived paths, in the order they first launched. With
/// `since`, only the items whose first launch started at or after it: the working record's
/// `begun_at` leaves out the key's earlier runs.
pub(crate) fn ended_items_of(
    store: &Store,
    key: &str,
    since: Option<jiff::Timestamp>,
) -> Result<Vec<(PathBuf, Item)>, DaemonError> {
    let lines = records::launch_lines(store)?;
    let mut names: Vec<&str> = Vec::new();
    let mut earlier: BTreeSet<&str> = BTreeSet::new();
    for line in &lines {
        let LaunchLine::Start(start) = line else {
            continue;
        };
        let name = start.item.as_str();
        if names.contains(&name) || earlier.contains(name) {
            continue;
        }
        let before = since.is_some_and(|since| {
            start
                .at
                .parse::<jiff::Timestamp>()
                .is_ok_and(|at| at < since)
        });
        if before {
            earlier.insert(name);
        } else {
            names.push(name);
        }
    }
    // With `since`, only what the run launched is its own: an item an earlier run archived before
    // any launch was recorded names no run.
    let paths = store.archived_items()?.into_iter().filter(|path| {
        since.is_none() || names.contains(&ovenspring_store::item_name(path).as_str())
    });
    in_launch_order(store, key, paths, &names)
}

/// The items at `paths` that belong to the issue, ordered by their first launch in `launched`.
fn in_launch_order(
    store: &Store,
    key: &str,
    paths: impl IntoIterator<Item = PathBuf>,
    launched: &[&str],
) -> Result<Vec<(PathBuf, Item)>, DaemonError> {
    let mut out = Vec::new();
    for path in paths {
        let name = ovenspring_store::item_name(&path);
        if !name.contains(key) {
            continue;
        }
        let item = store.read_item(&path)?;
        if item.front.issue.as_deref() == Some(key) {
            out.push((path, item));
        }
    }
    let first = |path: &Path| {
        let name = ovenspring_store::item_name(path);
        let position = launched.iter().position(|l| *l == name);
        (position.unwrap_or(usize::MAX), name)
    };
    out.sort_by_key(|(path, _)| first(path));
    Ok(out)
}

pub(crate) fn output_of(item: &Item) -> Option<StepOutput> {
    report_of(item).map(|r| r.output)
}

/// An item's validated output, with the text its typed form leaves out.
struct Report {
    raw: Value,
    output: StepOutput,
}

fn report_of(item: &Item) -> Option<Report> {
    let raw = raw_of(item)?;
    let output = StepOutput::parse(item.front.step, raw.clone()).ok()?;
    Some(Report { raw, output })
}

pub(crate) fn raw_of(item: &Item) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(&item.front.out).ok()?).ok()
}

fn text_at(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| v.get(*k).and_then(Value::as_str))
        .map(String::from)
}

struct Raised {
    id: String,
    /// The output of the check that raised it; none for a comment.
    source: Option<String>,
    review: Option<Review>,
    line: FindingLine,
    /// Handed back for judgment by a re-review that maintained it, and not answered since.
    reopened: bool,
}

/// Only accepted outputs contribute to history, and each finding shows the latest answer to it.
/// A finding a correction re-review maintained is answered again from that re-review's output,
/// which does not raise it anew: the answer goes to the finding the re-review checked.
fn findings(
    items: &[(String, Item)],
    comments: &[Value],
    answered: &BTreeMap<String, Vec<Option<String>>>,
) -> Vec<FindingLine> {
    let mut out: Vec<Raised> = Vec::new();
    // The outputs of correction re-reviews, with the check that wrote each.
    let mut rechecks: BTreeMap<&str, (Step, Option<Review>)> = BTreeMap::new();
    for (_, item) in items {
        if item.front.status != Status::Done {
            continue;
        }
        let round = item.front.round.unwrap_or(1);
        let Some(raw) = raw_of(item) else {
            continue;
        };
        if let Some(judged) = raw
            .get("dispositions")
            .and_then(Value::as_array)
            .filter(|d| !d.is_empty())
        {
            let recorded = answered.get(&item.front.out);
            for (at, d) in judged.iter().enumerate() {
                let Some(id) = d.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let disposition = d
                    .get("disposition")
                    .and_then(|v| serde_json::from_value(v.clone()).ok());
                let answer = text_at(d, &["reason"]);
                let row = if let Some(sources) = recorded {
                    sources
                        .get(at)
                        .and_then(Option::as_deref)
                        .and_then(|source| recorded_line(&out, &rechecks, id, source))
                } else {
                    let named = d
                        .get("review")
                        .and_then(|v| serde_json::from_value(v.clone()).ok());
                    reopened_line(&out, id, named, item.front.step)
                        .or_else(|| unrecorded_line(&out, id, named, item.front.step))
                };
                if let Some(r) = row.and_then(|at| out.get_mut(at)) {
                    r.line.disposition = disposition;
                    r.line.answer = answer;
                    r.reopened = false;
                } else if !out.iter().any(|r| r.id == id)
                    && let Some(c) = comments
                        .iter()
                        .find(|c| c.get("id").and_then(Value::as_str) == Some(id))
                {
                    out.push(Raised {
                        id: id.to_owned(),
                        source: None,
                        review: None,
                        line: FindingLine {
                            source: FindingSource::Comment {
                                author: text_at(c, &["author"]).unwrap_or_default(),
                            },
                            text: text_at(c, &["description"]).unwrap_or_default(),
                            disposition,
                            answer,
                        },
                        reopened: false,
                    });
                }
            }
            continue;
        }
        if output_of(item).and_then(|o| o.check_result()).is_none() {
            continue;
        }
        let review = Review::of(item.front.step, item.front.unit);
        if crate::handoff::is_recheck(&raw) {
            rechecks.insert(&item.front.out, (item.front.step, review));
            reopen(&mut out, &raw, item.front.step, review);
        }
        for key in crate::handoff::FINDING_KEYS {
            for f in raw.get(key).and_then(Value::as_array).into_iter().flatten() {
                let what = text_at(f, &["description", "claim"]).unwrap_or_default();
                let fix = text_at(f, &["suggestion", "correction"]).unwrap_or_default();
                out.push(Raised {
                    id: text_at(f, &["id"]).unwrap_or_default(),
                    source: Some(item.front.out.clone()),
                    review,
                    line: FindingLine {
                        source: FindingSource::Review {
                            review: item.front.step,
                            round,
                        },
                        text: format!("{what} {fix}").trim().to_owned(),
                        disposition: None,
                        answer: None,
                    },
                    reopened: false,
                });
            }
        }
    }
    out.into_iter().map(|r| r.line).collect()
}

/// The finding an answer recorded as answering the check output `source` settles: the one that
/// output raised, or, when it is a correction re-review's, the answered finding it rechecked.
fn recorded_line(
    out: &[Raised],
    rechecks: &BTreeMap<&str, (Step, Option<Review>)>,
    id: &str,
    source: &str,
) -> Option<usize> {
    match rechecks.get(source) {
        Some(&(check, review)) => out.iter().rposition(|r| {
            r.id == id && r.line.disposition.is_some() && rechecked_by(r, check, review)
        }),
        None => out
            .iter()
            .rposition(|r| r.id == id && r.source.as_deref() == Some(source)),
    }
}

/// Marks each answered finding the re-review `output` by `check` (as `review`) handed back for
/// judgment, so a later answer recorded without its source can still reach it.
fn reopen(out: &mut [Raised], output: &Value, check: Step, review: Option<Review>) {
    for id in crate::handoff::maintained(output).filter_map(|m| text_at(m, &["id"])) {
        if let Some(r) = out
            .iter_mut()
            .rfind(|r| r.id == id && r.line.disposition.is_some() && rechecked_by(r, check, review))
        {
            r.reopened = true;
        }
    }
}

/// Whether a re-review by `check` (as `review`) rechecks the finding `r`: one its own check raised,
/// or a pull request comment, which only the once-only check of a comment correction rechecks.
fn rechecked_by(r: &Raised, check: Step, review: Option<Review>) -> bool {
    r.review == review
        && match raised_in(&r.line) {
            Some((raiser, _)) => raiser == check,
            None => check == Step::CodeReview && review.is_none(),
        }
}

/// Older records lack source paths. A finding a re-review handed back for judgment takes the
/// answer when it is the only such finding of this ID the judge receives (of the named review).
fn reopened_line(out: &[Raised], id: &str, named: Option<Review>, judge: Step) -> Option<usize> {
    let mut reopened = out.iter().enumerate().filter(|(_, r)| {
        r.id == id
            && r.reopened
            && (named.is_none() || r.review == named)
            && raised_in(&r.line).map_or(Step::ReviewResponse, |(check, _)| {
                crate::handoff::receiver(check.as_str())
            }) == judge
    });
    let (only, _) = reopened.next()?;
    reopened.next().is_none().then_some(only)
}

/// Older records lack source paths. Resolve an unnamed finding only when its ID is
/// unique in the receiving agent's latest matching round.
fn unrecorded_line(out: &[Raised], id: &str, named: Option<Review>, judge: Step) -> Option<usize> {
    let handed = |r: &Raised| {
        r.id == id
            && raised_in(&r.line)
                .is_some_and(|(check, _)| crate::handoff::receiver(check.as_str()) == judge)
    };
    let at = if named.is_some() {
        out.iter().rposition(|r| handed(r) && r.review == named)?
    } else {
        let round = raised_in(&out.iter().rfind(|r| handed(r))?.line).map(|(_, round)| round);
        let mut in_round = out
            .iter()
            .enumerate()
            .filter(|(_, r)| handed(r) && raised_in(&r.line).map(|(_, n)| n) == round)
            .map(|(at, _)| at);
        let only = in_round.next()?;
        in_round.next().is_none().then_some(only)?
    };
    out.get(at)?.line.disposition.is_none().then_some(at)
}

fn raised_in(line: &FindingLine) -> Option<(Step, u32)> {
    match line.source {
        FindingSource::Review { review, round } => Some((review, round)),
        FindingSource::Comment { .. } => None,
    }
}

/// The five phases as this issue takes them: done before its current phase, ahead after it, and
/// skipped when its scale or its end left a phase out.
fn path(record: &IssueRecord, now: &Position, launches: &[Launch]) -> Vec<PhaseSpan> {
    let scale = record.flow.scale;
    let current = now.phase.filter(|_| now.section != Section::Done);
    Phase::ALL
        .into_iter()
        .map(|phase| {
            let runs: Vec<&Launch> = launches.iter().filter(|l| l.phase == Some(phase)).collect();
            let ran = !runs.is_empty();
            let taken = phase.taken_at(scale);
            let state = match (current, now.ended) {
                (Some(c), _) if c == phase => PhaseState::Now,
                (Some(c), _) if phase < c => {
                    if ran || taken {
                        PhaseState::Done
                    } else {
                        PhaseState::Skipped
                    }
                }
                (Some(_), _) | (None, None) => {
                    if taken {
                        PhaseState::Ahead
                    } else {
                        PhaseState::Skipped
                    }
                }
                (None, Some(Ending::Merged)) if ran || taken => PhaseState::Done,
                (None, Some(Ending::Held)) if phase == Phase::Merge => PhaseState::Ahead,
                (None, Some(_)) if ran => PhaseState::Done,
                (None, Some(_)) => PhaseState::Skipped,
            };
            // The phase under way has not ended, whichever of its runs did.
            let ended_at = if matches!(state, PhaseState::Now) {
                None
            } else {
                runs.iter().filter_map(|l| l.ended_at.clone()).max()
            };
            PhaseSpan {
                phase,
                state,
                started_at: crate::work::phase_started(runs.iter().copied(), phase),
                ended_at,
            }
        })
        .collect()
}

/// One run of the issue (`sprint`, as [`records::run`] chooses it) in depth, from that run's
/// launches only. `saved` is the Slack place the configuration names (`crate::slack_place`): a
/// decision whose message is elsewhere shows as not delivered.
pub fn issue_detail(
    store: &Store,
    key: &str,
    sprint: Option<&str>,
    saved: Option<&Place>,
) -> Result<Option<IssueDetail>, DaemonError> {
    let Some(record) = records::run(store, key, sprint)? else {
        return Ok(None);
    };
    let live = records::issue(store, key)?.is_some_and(|w| w.same_sprint_run(&record));
    let all = records::issues(store)?;
    let sprint_issues = match record.sprint.as_deref() {
        Some(id) => records::sprint_issues(store, id)?,
        None => Vec::new(),
    };
    let pending: Vec<DecisionRecord> = records::decisions(store)?
        .into_iter()
        .filter(|d| matches!(d.status, DecisionStatus::Unsent | DecisionStatus::Pending))
        .collect();
    let lines = records::launch_lines(store)?;
    let now = position(
        &record,
        &Around {
            issues: &all,
            sprint_issues: &sprint_issues,
            pending: &pending,
            paused: records::pause_reason(store)?.is_some(),
            times: Times::from_lines(records::fact_events(store)?, &lines),
        },
    );
    let launches: Vec<Launch> = join_launches(lines)
        .into_iter()
        .filter(|l| l.issue.as_deref() == Some(key) && l.sprint == record.sprint)
        .collect();
    let scoped: Vec<&Launch> = launches.iter().collect();
    let items = items_of(store, key, &scoped, &item_files(store)?)?;
    // What the owner is asked is about the working record: never on a past run's page.
    let decision = if live {
        let current = records::sprint(store)?;
        let same = current
            .as_ref()
            .is_some_and(|s| record.sprint.as_deref() == Some(s.id.as_str()));
        let held = Held {
            pending: &pending,
            issues: &all,
            sprint: current.as_ref(),
            sprint_issues: if same { &sprint_issues } else { &[] },
        };
        live_request(store, &record, &held, saved)?
    } else {
        None
    };
    let requirements = Requirements::of(&items);
    Ok(Some(IssueDetail {
        key: key.to_owned(),
        sprint: record.sprint.clone(),
        live,
        begun_at: record.begun_at.clone(),
        title: record.title.clone(),
        tracker: record.url.clone(),
        pull_request: record.pr_url.clone(),
        // A past run's prototype is only its kept copy, which a release can fail to keep.
        prototype: record.output(Step::Prototype).is_some()
            && (live || kept_prototype(store, &record).is_some()),
        decision,
        canceled: record.canceled.clone(),
        ending_reason: crate::work::ending_reason(&record),
        answers: answers(store, &record)?,
        documents: documents(&items),
        history_incomplete: incomplete(&launches, &items),
        scale: record.flow.scale,
        scale_evidence: requirements.scale_evidence,
        outcome: requirements.outcome,
        non_goals: requirements.non_goals,
        path: path(&record, &now, &launches),
        now,
        findings: findings(
            &items,
            record
                .findings
                .get("comments")
                .map_or(&[][..], Vec::as_slice),
            &record.answered,
        ),
        launches: launches.len(),
        cost_usd: launches.iter().filter_map(|l| l.cost_usd).sum(),
        uncosted: launches
            .iter()
            .filter(|l| l.ended_at.is_some() && l.cost_usd.is_none())
            .count(),
    }))
}

/// The request waiting on the owner in `record`'s run, which is the working one: a wait of
/// another sprint's run of the key is not its own.
fn live_request(
    store: &Store,
    record: &IssueRecord,
    held: &Held<'_>,
    saved: Option<&Place>,
) -> Result<Option<Request>, DaemonError> {
    let shown = waits(
        held.pending,
        std::slice::from_ref(record),
        &records::ready_notices(store)?,
        crate::overview::ShownAs {
            purpose: None,
            saved,
        },
    );
    Ok(crate::overview::requests(store, shown, held)?
        .into_iter()
        .find(|r| r.waiting.issue.as_deref() == Some(record.key()) && r.sprint == record.sprint))
}

/// What the run's latest requirements say the issue is for, leaves out, and why it is the size
/// it is.
struct Requirements {
    scale_evidence: Vec<String>,
    outcome: Option<String>,
    non_goals: Vec<String>,
}

impl Requirements {
    fn of(items: &[(String, Item)]) -> Self {
        let raw = items
            .iter()
            .rev()
            .find(|(_, i)| i.front.step == Step::Requirements)
            .and_then(|(_, i)| raw_of(i));
        let convergence = raw.as_ref().and_then(|r| r.get("convergence"));
        Self {
            scale_evidence: raw
                .as_ref()
                .and_then(|r| r.pointer("/costEvidence/drivers"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|d| text_at(d, &["fact"]))
                .collect(),
            outcome: convergence.and_then(|c| text_at(c, &["outcome"])),
            non_goals: convergence
                .and_then(|c| c.get("nonGoals"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|g| {
                    g.as_str()
                        .map(String::from)
                        .or_else(|| text_at(g, &["text"]))
                })
                .collect(),
        }
    }
}

/// The owner's answers to the decisions of `record`'s run, in the order they were given.
fn answers(store: &Store, record: &IssueRecord) -> Result<Vec<AnsweredDecision>, DaemonError> {
    let mut out: Vec<AnsweredDecision> = records::decisions(store)?
        .into_iter()
        .filter(|d| {
            d.status == DecisionStatus::Answered
                && d.issue.as_deref() == Some(record.key())
                && d.sprint == record.sprint
        })
        .filter_map(|d| {
            let answer = d.answer?;
            // A recovery's question is its summary: the procedure it ran is never served.
            let text = if matches!(d.kind, DecisionKind::Recovery) {
                crate::recovery::summary(&d.text)
            } else {
                &d.text
            };
            let (asked, _) = crate::owner::split_details(text);
            Some(AnsweredDecision {
                question: if asked.is_empty() {
                    d.title
                } else {
                    asked.to_owned()
                },
                kind: answer.kind,
                text: answer.text.filter(|t| !t.trim().is_empty()),
                via: match answer.by {
                    By::Slack(_) => AnsweredVia::Slack,
                    By::Mcp => AnsweredVia::Mcp,
                },
                at: answer.at,
            })
        })
        .collect();
    out.sort_by(|a, b| a.at.cmp(&b.at));
    Ok(out)
}

/// The paths the run's completed steps recorded for their documents and prototype, each once,
/// in launch order. Preparation turns write none.
fn documents(items: &[(String, Item)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, item) in items {
        if item.front.status != Status::Done || item.front.prepare {
            continue;
        }
        let paths = match output_of(item) {
            Some(StepOutput::Document(d)) => d.path.into_iter().chain(d.paths).collect(),
            Some(StepOutput::Prototype(p)) => vec![p.path],
            _ => Vec::new(),
        };
        for path in paths {
            if !out.contains(&path) {
                out.push(path);
            }
        }
    }
    out
}

/// Whether some of the run's history is missing: a launched item that cannot be found, or a
/// completed one whose output cannot be read.
fn incomplete(launches: &[Launch], items: &[(String, Item)]) -> bool {
    launches
        .iter()
        .any(|l| !items.iter().any(|(name, _)| *name == l.item))
        || items
            .iter()
            .any(|(_, item)| item.front.status == Status::Done && raw_of(item).is_none())
}

/// The prototype of one run of the issue (`sprint`, as [`records::run`] chooses it), the HTML file
/// its `prototype` output names. The working record's is read inside the issue's worktree while
/// there is one; otherwise, and for a run in history, it is the copy kept in that run's sprint
/// history. `None` while there is none or the file is gone. A path leading out of the worktree is
/// not read.
pub fn prototype_html(
    store: &Store,
    key: &str,
    sprint: Option<&str>,
) -> Result<Option<String>, DaemonError> {
    let Some(record) = records::run(store, key, sprint)? else {
        return Ok(None);
    };
    let Some(path) = prototype_path(&record) else {
        return Ok(None);
    };
    let working = records::issue(store, key)?.is_some_and(|w| w.sprint == record.sprint);
    if !working {
        return Ok(kept_prototype(store, &record));
    }
    let checkout = store.worktree(key);
    if let Some(html) = read_inside(&checkout, &path) {
        return Ok(Some(html));
    }
    // Read only once the checkout is gone, a release possibly having moved it during the read:
    // the copy is kept before the checkout leaves its path.
    if fs::symlink_metadata(&checkout).is_ok() {
        return Ok(None);
    }
    Ok(kept_prototype(store, &record))
}

/// Where the copy of `record`'s prototype is kept in its sprint's history.
fn kept_prototype_path(store: &Store, record: &IssueRecord) -> Option<PathBuf> {
    let id = record.sprint.as_deref()?;
    Some(
        store
            .root()
            .join(records::history_prototype(id, record.key())),
    )
}

/// The kept copy of `record`'s prototype as it is served, so a page offers the copy only when
/// it can be read: the copy holds the committed bytes, which need not be UTF-8 text.
fn kept_prototype(store: &Store, record: &IssueRecord) -> Option<String> {
    fs::read_to_string(kept_prototype_path(store, record)?).ok()
}

/// The file at `path` inside `dir`, when there is one and it does not lead out of `dir`.
fn read_inside(dir: &Path, path: &str) -> Option<String> {
    let dir = dir.canonicalize().ok()?;
    let file = dir.join(path).canonicalize().ok()?;
    file.starts_with(&dir)
        .then(|| fs::read_to_string(file).ok())
        .flatten()
}

/// Where the issue's `prototype` output puts its file, relative to the repository's root, with
/// `/` between its parts; `None` when there is no output or its path is absolute or climbs with
/// `..`.
pub(crate) fn prototype_path(record: &IssueRecord) -> Option<String> {
    let Some(StepOutput::Prototype(p)) = record.output(Step::Prototype) else {
        return None;
    };
    let mut parts = Vec::new();
    for part in Path::new(&p.path).components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?.to_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// A sprint as its record reads: the current one or one that ended.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EndedSprint {
    pub id: String,
    pub purpose: String,
    pub started_at: Option<String>,
    /// Unset while the sprint is current.
    pub ended_at: Option<String>,
    /// The key results as the plan wrote them, in its order.
    pub planned: Vec<String>,
    /// Whether the review's judgments are supplied: once it is with the owner, and after.
    pub reviewed: bool,
    /// The review's judgments, each with its own text and evidence; empty until `reviewed`.
    pub key_results: Vec<KeyResult>,
    /// The working-agreement files the review changes.
    pub agreements: Vec<String>,
    pub agreement_state: AgreementState,
    /// The sprint's issues whose run in it ended, each with how it ended.
    pub issues: Vec<SprintIssue>,
    #[ts(type = "number")]
    pub launches: usize,
    pub cost_usd: f64,
    /// Running launches with no price yet.
    #[ts(type = "number")]
    pub pending: usize,
    /// Ended launches whose CLI reported no cost.
    #[ts(type = "number")]
    pub uncosted: usize,
}

/// What became of the working-agreement changes a review proposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum AgreementState {
    /// The review proposes them; the owner's approval or their pull request has yet to settle it.
    Proposed,
    Applied,
    Dropped,
    /// The review changes no working agreement.
    None,
    /// No review is supplied, or nothing recorded says what became of its changes.
    Unknown,
}

/// One issue of a sprint: how its run in that sprint ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SprintIssue {
    pub key: String,
    pub title: String,
    pub ending: Ending,
}

/// The sprints that ended, newest first.
pub fn ended_sprints(store: &Store) -> Result<Vec<EndedSprint>, DaemonError> {
    let launches = launches(store)?;
    let settled = settled_agreements(store);
    let mut out = Vec::new();
    for id in store.record_names("sprints")? {
        let Some(s) = store.read_record::<SprintState>(&Store::sprint_record(&id))? else {
            continue;
        };
        out.push(sprint_record(
            store,
            s,
            Kept::Archived(&settled),
            &launches,
        )?);
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(out)
}

/// The current sprint once it started, then the sprints that ended, newest first, each once.
pub fn sprints(store: &Store) -> Result<Vec<EndedSprint>, DaemonError> {
    let mut out = ended_sprints(store)?;
    let current = records::sprint(store)?
        .filter(|s| s.started_at.is_some())
        // Between its archiving and the next sprint's start, its archived record is the one.
        .filter(|s| !out.iter().any(|e| e.id == s.id));
    if let Some(s) = current {
        out.insert(
            0,
            sprint_record(store, s, Kept::Current, &launches(store)?)?,
        );
    }
    Ok(out)
}

/// Where a sprint's record is kept, and for an archived one what the events say became of the
/// review's changes: `None` when the events cannot be read.
#[derive(Clone, Copy)]
enum Kept<'a> {
    Current,
    Archived(&'a Option<BTreeMap<String, AgreementState>>),
}

/// What became of each sprint's agreement changes, by sprint, as its last recorded settling says;
/// `None`, logged, when the events cannot be read.
fn settled_agreements(store: &Store) -> Option<BTreeMap<String, AgreementState>> {
    let lines = records::lines(store, "events.jsonl")
        .inspect_err(|e| eprintln!("ovenspring: sprints without their agreements' fate: {e}"))
        .ok()?;
    let mut out = BTreeMap::new();
    for v in lines {
        let Some(sprint) = v.get("sprint").and_then(Value::as_str) else {
            continue;
        };
        let fact = (v.get("event").and_then(Value::as_str) == Some("sprint-fact"))
            .then(|| v.get("fact").and_then(Value::as_str))
            .flatten();
        let state = match (v.get("event").and_then(Value::as_str), fact) {
            (Some("agreements-applied"), _) | (_, Some("AgreementsMerged")) => {
                AgreementState::Applied
            }
            (Some("agreements-dropped"), _) | (_, Some("AgreementsDropped")) => {
                AgreementState::Dropped
            }
            _ => continue,
        };
        out.insert(sprint.to_owned(), state);
    }
    Some(out)
}

/// Whether the review in a sprint's record is the one the owner was given: while it waits on
/// the owner or its changes are applied, and while a stop holds either. A reply sends the sprint
/// back to the lead's review, and the review left in its record is then stale.
fn review_supplied(stage: &SprintStage, resume: Option<&SprintStage>) -> bool {
    match stage {
        SprintStage::AwaitingReviewApproval | SprintStage::ApplyingAgreements => true,
        SprintStage::Exception | SprintStage::Asking { .. } => {
            resume.is_some_and(|r| review_supplied(r, None))
        }
        SprintStage::Proposing
        | SprintStage::AwaitingApproval
        | SprintStage::Running
        | SprintStage::Collecting
        | SprintStage::Reviewing
        | SprintStage::CheckingAgreements
        | SprintStage::WaitingForIssues => false,
    }
}

fn sprint_record(
    store: &Store,
    s: SprintState,
    kept: Kept<'_>,
    launches: &[Launch],
) -> Result<EndedSprint, DaemonError> {
    let issues = records::sprint_issues(store, &s.id)?
        .into_iter()
        .filter_map(|r| {
            Some(SprintIssue {
                ending: crate::overview::ending(&r)?,
                key: r.key().to_owned(),
                title: r.title,
            })
        })
        .collect();
    let spend = Spend::of(
        launches
            .iter()
            .filter(|l| l.sprint.as_deref() == Some(s.id.as_str())),
    );
    let review = match kept {
        Kept::Archived(_) => s.review.as_ref(),
        Kept::Current => s
            .review
            .as_ref()
            .filter(|_| review_supplied(&s.stage, s.resume.as_deref())),
    };
    let agreement_state = match (review, kept) {
        (None, _) => AgreementState::Unknown,
        (Some(r), _) if r.agreements.is_empty() => AgreementState::None,
        // Applying or dropping them ends the sprint, so the current sprint's are still proposed.
        (Some(_), Kept::Current) => AgreementState::Proposed,
        (Some(_), Kept::Archived(settled)) => settled
            .as_ref()
            .and_then(|by| by.get(&s.id).copied())
            .unwrap_or(AgreementState::Unknown),
    };
    Ok(EndedSprint {
        purpose: s
            .plan
            .as_ref()
            .map(|p| p.purpose.clone())
            .unwrap_or_default(),
        planned: s
            .plan
            .as_ref()
            .map(|p| p.key_results.clone())
            .unwrap_or_default(),
        reviewed: review.is_some(),
        key_results: review.map(|r| r.key_results.clone()).unwrap_or_default(),
        agreements: review
            .map(|r| {
                r.agreements
                    .iter()
                    .map(|a| a.file.as_str().to_owned())
                    .collect()
            })
            .unwrap_or_default(),
        agreement_state,
        started_at: s.started_at,
        ended_at: s.ended_at,
        issues,
        launches: spend.launches,
        cost_usd: spend.cost_usd,
        pending: spend.pending,
        uncosted: spend.uncosted,
        id: s.id,
    })
}

/// One launch as Records and the issue page list it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRow {
    /// `<item>.<attempt>`, the launch's log name.
    pub id: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub issue: Option<String>,
    /// The sprint the launch recorded; `None` for a launch that recorded none.
    pub sprint: Option<String>,
    /// The title of the issue's run in that sprint; `None` without a recorded sprint, so another
    /// run of the key never names it.
    pub issue_title: Option<String>,
    pub role: Role,
    pub step: Step,
    /// The issue's phase when it started.
    pub phase: Option<Phase>,
    pub cli: Cli,
    pub result: RunResult,
    /// None while it runs, and when its CLI reports no cost.
    pub cost_usd: Option<f64>,
    /// What a design-phase step's preparation turn came to; `None` for every other run.
    pub preparation: Option<Preparation>,
    pub detail: RunDetail,
}

/// What a preparation turn came to, read from its item as the daemon took it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Preparation {
    /// Running, failed, or ended without an output that says.
    Unsettled,
    /// It found nothing the owner must answer or know.
    NothingToAsk,
    /// It told the owner something, and the work went on without waiting.
    Told,
    /// It asked the owner a question the work waits on.
    Asked,
}

/// What a preparation run came to: read from its item, as the daemon took it, once the run reads
/// as done.
fn preparation(l: &Launch, result: RunResult, item: Option<&Item>) -> Option<Preparation> {
    if !l.prepare {
        return None;
    }
    let came = item
        .filter(|_| result == RunResult::Done)
        .and_then(crate::issues::prepared)
        .map(|p| match (p.message, p.question) {
            (_, true) => Preparation::Asked,
            (Some(_), false) => Preparation::Told,
            (None, false) => Preparation::NothingToAsk,
        });
    Some(came.unwrap_or(Preparation::Unsettled))
}

/// What a run's item and output add to its line, as far as they are known.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RunDetail {
    /// The review round, from the second on.
    pub round: Option<u32>,
    /// What a check found.
    pub found: Option<usize>,
    /// What a blocked review recorded about why; `None` for any other result, and when it recorded
    /// nothing or its text is withheld.
    pub blocked_reason: Option<String>,
    /// What the step a check's findings were handed to applied and declined.
    pub applied: Option<usize>,
    pub declined: Option<usize>,
    /// The findings a step under way is judging.
    pub judging: Option<usize>,
    /// The scale the requirements judged.
    pub scale: Option<Scale>,
    /// The requirements found the issue needs no change, and closed it.
    pub closed: bool,
    /// The tasks a decompose wrote.
    pub tasks: Option<usize>,
    /// The task an implement carried out.
    pub task: Option<TaskRef>,
    /// The documents a scope check chose, in the order they are written; none for a small change.
    pub documents: Option<Vec<DocumentKind>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum DocumentKind {
    Prototype,
    UiSpec,
    Adr,
    DesignDoc,
}

/// The documents a scope check's answer leads to: a small change goes straight to building; a UI
/// Spec comes with its prototype; decision points the owner answered add an ADR.
fn chosen(c: &ScopeCheckOutput) -> Vec<DocumentKind> {
    if c.structural_scale == Scale::Small {
        return Vec::new();
    }
    let mut out = Vec::new();
    if c.ui_spec {
        out.extend([DocumentKind::Prototype, DocumentKind::UiSpec]);
    }
    if !c.adr_decision_points.is_empty() {
        out.push(DocumentKind::Adr);
    }
    out.push(DocumentKind::DesignDoc);
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct TaskRef {
    pub number: usize,
    pub of: usize,
    /// The task file's heading.
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum RunResult {
    Running,
    Done,
    /// A check that found nothing.
    Pass,
    /// A check that found something to answer.
    Findings,
    /// A review that could not be completed, whatever it found.
    Blocked,
    Failed,
    /// Failed on an overloaded provider and ran again.
    Retried,
}

/// One launch in full: how it ran and what the agent said.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LaunchDetail {
    #[serde(flatten)]
    pub row: LaunchRow,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Why it failed, as the CLI reported it.
    pub failure: Option<String>,
    /// What the agent said, in order, read from its output so far.
    pub messages: Vec<String>,
}

fn id_of(l: &Launch) -> String {
    format!("{}.{}", l.item, l.attempt)
}

fn item_named(store: &Store, name: &str) -> Option<Item> {
    store.find_item(name).and_then(|p| store.read_item(&p).ok())
}

/// Whether a reviewer ended its item with a block: by stopping the item, or by its verdict.
fn review_blocked(item: &Item, report: Option<&Report>) -> bool {
    item.front.step.role() == Role::Reviewer
        && match item.front.status {
            Status::Blocked => true,
            Status::Done => {
                report.and_then(|r| r.output.check_result()) == Some(CheckResult::Blocked)
            }
            Status::Open | Status::Doing | Status::Failed => false,
        }
}

fn result_of(l: &Launch, retried: bool, item: Option<&Item>, report: Option<&Report>) -> RunResult {
    if l.ended_at.is_none() {
        return RunResult::Running;
    }
    // The daemon acts on a preparation's item alone, whatever its CLI reported at the end: done
    // when it took the item, failed when it sent the step down its failure path.
    if l.prepare
        && let Some(i) = item
    {
        return if crate::issues::prepared(i).is_some() {
            RunResult::Done
        } else {
            RunResult::Failed
        };
    }
    // A reviewer can finish its item before its CLI fails, and the factory acts on that verdict.
    if item.is_some_and(|i| review_blocked(i, report)) {
        return RunResult::Blocked;
    }
    if l.failure.is_some() {
        return if retried {
            RunResult::Retried
        } else {
            RunResult::Failed
        };
    }
    // An agent that exited without finishing its item failed it, though its CLI reported none.
    if item.is_some_and(|i| i.front.status == Status::Failed) {
        return RunResult::Failed;
    }
    // A check's launch shows what it found, read from its output.
    match report.map(|r| &r.output) {
        Some(StepOutput::AgreementsCheck(c)) if c.findings.is_empty() => RunResult::Pass,
        Some(StepOutput::AgreementsCheck(_)) => RunResult::Findings,
        output => match output.and_then(StepOutput::check_result) {
            Some(CheckResult::Clear) => RunResult::Pass,
            Some(CheckResult::Findings | CheckResult::MaintainedApply) => RunResult::Findings,
            Some(CheckResult::Blocked) => RunResult::Blocked,
            None => RunResult::Done,
        },
    }
}

/// `text` without its surrounding whitespace, unless nothing is left.
fn nonblank(text: &str) -> Option<&str> {
    Some(text.trim()).filter(|t| !t.is_empty())
}

/// What the agent wrote under its item's standalone `## Result` heading.
fn result_notes(item: &Item) -> Option<String> {
    let mut lines = item.body.lines();
    lines.find(|line| *line == "## Result")?;
    nonblank(&lines.collect::<Vec<_>>().join("\n")).map(str::to_owned)
}

/// The nonblank strings of `raw`'s array `key`, each read from its entry by `text`.
fn texts<'a>(raw: &'a Value, key: &str, text: fn(&'a Value) -> Option<&'a str>) -> Vec<&'a str> {
    raw.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(text)
        .filter_map(nonblank)
        .collect()
}

/// What a blocked review recorded about why. Only a field its step defines for the reason is shown
/// unlabeled; notes and findings keep their labels, since they need not name the cause.
fn blocked_reason(item: &Item, report: Option<&Report>) -> Option<String> {
    let blocked = report.filter(|r| r.output.check_result() == Some(CheckResult::Blocked));
    let (reasons, findings) = match blocked.map(|r| (&r.output, &r.raw)) {
        Some((StepOutput::CodeReview(_) | StepOutput::ScopeReview(_), raw)) => {
            (texts(raw, "limitations", Value::as_str), Vec::new())
        }
        Some((StepOutput::SecurityReview(_), raw)) => (
            raw.get("summary")
                .and_then(Value::as_str)
                .and_then(nonblank)
                .into_iter()
                .collect(),
            texts(raw, "findings", |f| f.get("description")?.as_str()),
        ),
        _ => (Vec::new(), Vec::new()),
    };
    let stopped = item.front.status == Status::Blocked;
    let notes = result_notes(item).filter(|_| stopped || reasons.is_empty());

    let mut said: BTreeSet<&str> = BTreeSet::new();
    let mut parts = Vec::new();
    if reasons.is_empty() && (notes.is_some() || !findings.is_empty()) {
        parts.push("no separate reason recorded".to_owned());
    }
    if let Some(notes) = &notes {
        said.insert(notes);
        parts.push(format!("Review notes — {notes}"));
    }
    for reason in reasons {
        if said.insert(reason) {
            parts.push(reason.to_owned());
        }
    }
    for finding in findings {
        if said.insert(finding) {
            parts.push(format!("Finding: {finding}"));
        }
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The findings handed to the step under way: a check's, the round's reviews', or the pull
/// request's new comments. None when none were handed: an author sent back after a check that
/// could not report is writing its document, not judging.
fn judging(record: &IssueRecord) -> Option<usize> {
    if !record.flow.correcting() {
        return None;
    }
    Some(crate::handoff::handed(record).len()).filter(|n| *n > 0)
}

/// The findings a check left open: what it raised and, on a re-review, the applied findings it
/// maintained.
fn left_open(raised: usize, recheck: &[Reconciliation]) -> usize {
    raised + recheck.iter().filter(|r| r.maintains_applied()).count()
}

/// The decompose that installed an issue's current task list, read from its latest `Planned` fact.
pub(crate) struct Installation {
    at: jiff::Timestamp,
    /// The run's installations before `at`, oldest first: where each earlier plan ended.
    earlier: Vec<jiff::Timestamp>,
    /// The start of the launch of the issue's last decompose before `at`, when one is recorded.
    decompose: Option<(String, jiff::Timestamp)>,
}

/// Where a run stands to its issue's installed task list.
#[derive(Debug, Clone, Copy)]
struct TaskView {
    /// It is the decompose that installed the list: its count is the list's.
    installed: bool,
    /// It launched after the installation: its task's number and count are the list's.
    after: bool,
    /// Its task's file still holds what the installation wrote, so its heading is the task's name.
    named: bool,
}

impl TaskView {
    /// With no installation recorded, every run reads the current list.
    const UNRECORDED: TaskView = TaskView {
        installed: true,
        after: true,
        named: true,
    };
    /// With the fact log unreadable, no run can be placed against the current list.
    const UNKNOWN: TaskView = TaskView {
        installed: false,
        after: false,
        named: false,
    };
}

/// What a run's task list is read against.
#[derive(Default)]
pub(crate) enum Installed {
    /// The fact log could not be read, so whether the list is the run's is unknown.
    Unknown,
    /// No installation recorded: every run reads the current list.
    #[default]
    Unrecorded,
    At(Installation),
}

impl Installed {
    /// What `record`'s run reads its task list against; `facts` is `None` when the fact log
    /// could not be read.
    pub(crate) fn of(
        record: &IssueRecord,
        all: &[Launch],
        facts: Option<&[FactEvent]>,
    ) -> Result<Installed, DaemonError> {
        Ok(match facts {
            None => Installed::Unknown,
            Some(facts) => installation(record, all, facts, record.began()?)
                .map_or(Installed::Unrecorded, Installed::At),
        })
    }

    /// Where `l` launched relative to the run's current task list.
    pub(crate) fn place(&self, l: &Launch) -> Placement {
        match self {
            Installed::Unknown => Placement::Indeterminate,
            Installed::Unrecorded => Placement::Current,
            Installed::At(installation) => installation.place(l),
        }
    }

    fn view(&self, l: &Launch, all: &[Launch]) -> TaskView {
        match self {
            Installed::Unknown => TaskView::UNKNOWN,
            Installed::Unrecorded => TaskView::UNRECORDED,
            Installed::At(installation) => installation.view(l, all),
        }
    }
}

/// Where a launch stands to its run's current task list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placement {
    /// It launched before the current list was installed, under a plan replaced at this time.
    Earlier(jiff::Timestamp),
    /// It launched after the current list was installed, or none was recorded: the task its
    /// request names is one of the current list.
    Current,
    /// Its start cannot be placed: unreadable, at the installation itself, or the fact log
    /// could not be read.
    Indeterminate,
}

fn started(l: &Launch) -> Option<jiff::Timestamp> {
    l.started_at.parse().ok()
}

/// The latest installation of `record`'s run: its latest `Planned` fact at or after the run
/// began, from a sprint no later than the run's (sprint ids sort in time), so a later run of the
/// key, or the sprint a held run was carried into, installs nothing for it. `None` when the run
/// recorded none.
fn installation(
    record: &IssueRecord,
    all: &[Launch],
    facts: &[FactEvent],
    begun: Option<jiff::Timestamp>,
) -> Option<Installation> {
    let key = record.key();
    let since_begun = |at: &jiff::Timestamp| begun.is_none_or(|b| *at >= b);
    let in_run_sprint = |e: &FactEvent| match (e.sprint.as_deref(), record.sprint.as_deref()) {
        (Some(fact), Some(run)) => fact <= run,
        _ => true,
    };
    let mut planned: Vec<jiff::Timestamp> = facts
        .iter()
        .filter(|e| e.issue == key && e.fact == Fact::PLANNED_NAME && in_run_sprint(e))
        .filter_map(|e| e.at.parse::<jiff::Timestamp>().ok())
        .filter(since_begun)
        .collect();
    planned.sort();
    let at = planned.pop()?;
    let decompose = all
        .iter()
        .rev()
        .filter(|l| l.step == Step::Decompose && l.issue.as_deref() == Some(key))
        .filter_map(|l| Some((l.item.clone(), started(l)?)))
        .find(|(_, start)| *start < at && since_begun(start));
    Some(Installation {
        at,
        earlier: planned,
        decompose,
    })
}

/// What a launch reads of its issue: the run it belongs to, `run(key, launch.sprint)`, and that
/// run's installation, so the record and the task list come from the same run.
#[derive(Default)]
struct LaunchContext {
    record: Option<IssueRecord>,
    installed: Installed,
    /// The run is the working record and has not ended.
    working: bool,
}

/// `facts` is `None` when the fact log could not be read: the run's issue is still read, without
/// its task attribution.
fn launch_context(
    store: &Store,
    l: &Launch,
    all: &[Launch],
    facts: Option<&[FactEvent]>,
) -> Result<LaunchContext, DaemonError> {
    let Some(key) = l.issue.as_deref() else {
        return Ok(LaunchContext::default());
    };
    let Some(record) = records::run(store, key, l.sprint.as_deref())? else {
        return Ok(LaunchContext::default());
    };
    let installed = Installed::of(&record, all, facts)?;
    let working = records::live_issue(store, key)?.is_some_and(|w| w.same_sprint_run(&record));
    Ok(LaunchContext {
        record: Some(record),
        installed,
        working,
    })
}

impl LaunchContext {
    fn issue(&self) -> IssueContext<'_> {
        IssueContext {
            record: self.record.as_ref(),
            installed: &self.installed,
            working: self.working,
        }
    }
}

impl Installation {
    /// A task's name is read from its file now, which any decompose launched after the
    /// installing one may have rewritten, whether or not it installed anything; from then on the
    /// name is omitted rather than shown wrong.
    fn view(&self, l: &Launch, all: &[Launch]) -> TaskView {
        let after = self.place(l) == Placement::Current;
        let since = self.decompose.as_ref().map_or(self.at, |(_, start)| *start);
        let rewritten = all.iter().any(|o| {
            o.step == Step::Decompose
                && o.issue == l.issue
                && started(o).is_some_and(|start| start > since)
        });
        TaskView {
            installed: self
                .decompose
                .as_ref()
                .is_some_and(|(item, _)| *item == l.item),
            after,
            named: after && !rewritten,
        }
    }

    /// A launch before the installation ran under the plan the next installation after its
    /// start replaced.
    fn place(&self, l: &Launch) -> Placement {
        let Some(start) = started(l) else {
            return Placement::Indeterminate;
        };
        match start.cmp(&self.at) {
            std::cmp::Ordering::Greater => Placement::Current,
            std::cmp::Ordering::Equal => Placement::Indeterminate,
            std::cmp::Ordering::Less => Placement::Earlier(
                self.earlier
                    .iter()
                    .copied()
                    .find(|end| *end > start)
                    .unwrap_or(self.at),
            ),
        }
    }
}

/// What a run's row reads of its issue.
#[derive(Clone, Copy)]
struct IssueContext<'a> {
    record: Option<&'a IssueRecord>,
    installed: &'a Installed,
    working: bool,
}

/// What an item's latest launch came to; its earlier ones read none of it, since the item's status
/// and output describe the latest alone.
#[derive(Clone, Copy)]
struct Current<'a> {
    result: RunResult,
    report: Option<&'a Report>,
}

fn detail(
    item: Option<&Item>,
    record: Option<&IssueRecord>,
    view: TaskView,
    current: Option<Current<'_>>,
) -> RunDetail {
    let Some(item) = item else {
        return RunDetail::default();
    };
    let mut d = RunDetail {
        round: item.front.round.filter(|r| *r > 1),
        ..RunDetail::default()
    };
    let receiving = item.front.step == Step::ReviewResponse
        || (item.front.step.document().is_some() && record.is_some_and(|r| r.flow.correcting()));
    if current.is_some_and(|c| c.result == RunResult::Running)
        && receiving
        && matches!(item.front.status, Status::Open | Status::Doing)
    {
        d.judging = record.and_then(judging);
    }
    let tasks = record.map_or(&[][..], |r| r.flow.tasks.as_slice());
    if item.front.step == Step::Implement && view.after {
        d.task = tasks
            .iter()
            .enumerate()
            .find(|(_, t)| item.body.contains(&t.path))
            .map(|(i, t)| TaskRef {
                number: i + 1,
                of: tasks.len(),
                name: view.named.then(|| heading_of(&t.path)).flatten(),
            });
    }
    let Some(Current { result, report }) = current else {
        return d;
    };
    match result {
        RunResult::Running | RunResult::Failed | RunResult::Retried => return d,
        RunResult::Blocked => d.blocked_reason = blocked_reason(item, report),
        RunResult::Done | RunResult::Pass | RunResult::Findings => {}
    }
    if item.front.step == Step::Decompose && view.installed && !tasks.is_empty() {
        d.tasks = Some(tasks.len());
    }
    match report.map(|r| &r.output) {
        Some(StepOutput::DocumentReview(r)) => {
            d.found = Some(left_open(r.issues.len(), &r.prior_feedback_reconciliation));
        }
        Some(StepOutput::TestReview(r)) => {
            d.found = Some(left_open(
                r.quality_issues.len(),
                &r.prior_feedback_reconciliation,
            ));
        }
        Some(StepOutput::CodeReview(r)) => {
            d.found = Some(left_open(
                r.findings.len(),
                &r.prior_feedback_reconciliation,
            ));
        }
        Some(StepOutput::ScopeReview(r)) => d.found = Some(r.findings.len()),
        Some(StepOutput::SecurityReview(r)) => {
            d.found = Some(left_open(
                r.findings.len(),
                &r.prior_feedback_reconciliation,
            ));
        }
        Some(StepOutput::AgreementsCheck(c)) => d.found = Some(c.findings.len()),
        Some(
            StepOutput::Executor(ExecutorOutput { dispositions, .. })
            | StepOutput::Document(DocumentOutput { dispositions, .. }),
        ) if !dispositions.is_empty() => {
            let applied = dispositions
                .iter()
                .filter(|f| f.disposition == Disposition::Apply)
                .count();
            d.applied = Some(applied);
            d.declined = Some(dispositions.len() - applied);
        }
        Some(StepOutput::Requirements(r)) => {
            d.closed = r.decision == Decision::Close;
            d.scale = Some(r.structural_scale);
        }
        Some(StepOutput::ScopeCheck(c)) if c.decision != Decision::Ask => {
            d.documents = Some(chosen(c));
        }
        _ => {}
    }
    d
}

/// A task file's first heading, without a leading "Task <n>:".
fn heading_of(path: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let heading = text.lines().find_map(|l| l.strip_prefix("# "))?.trim();
    let name = heading
        .split_once(':')
        .filter(|(before, _)| before.trim_start().starts_with("Task"))
        .map_or(heading, |(_, after)| after.trim());
    Some(name.to_owned())
}

fn row(store: &Store, l: &Launch, all: &[Launch], issue: IssueContext<'_>) -> LaunchRow {
    let item = item_named(store, &l.item);
    let mut view = issue.installed.view(l, all);
    // Only the working run's task files hold what its installation wrote; a run that ended or
    // moved on vouches for none of them, whatever is left at their paths.
    view.named &= issue.working;
    let retried = all
        .iter()
        .any(|o| o.item == l.item && o.attempt > l.attempt);
    // An item's current output and status can only describe its latest launch.
    let current_item = item.as_ref().filter(|_| !retried);
    let report = current_item.and_then(report_of);
    let result = result_of(l, retried, current_item, report.as_ref());
    LaunchRow {
        id: id_of(l),
        started_at: l.started_at.clone(),
        ended_at: l.ended_at.clone(),
        issue: l.issue.clone(),
        sprint: l.sprint.clone(),
        issue_title: issue
            .record
            .filter(|r| l.sprint.is_some() && r.sprint == l.sprint)
            .map(|r| r.title.clone()),
        role: l.role,
        step: l.step,
        phase: l.phase,
        cli: l.cli,
        result,
        cost_usd: l.cost_usd,
        preparation: preparation(l, result, current_item),
        detail: detail(
            item.as_ref(),
            issue.record,
            view,
            (!retried).then_some(Current {
                result,
                report: report.as_ref(),
            }),
        ),
    }
}

/// The fact log, read once for a request; `None`, logged, when it cannot be read, so the launches
/// are still served without their task attribution.
fn readable_facts(store: &Store) -> Option<Vec<FactEvent>> {
    records::fact_events(store)
        .inspect_err(|e| eprintln!("ovenspring: launches without their tasks: {e}"))
        .ok()
}

/// The launches of a sprint (its own items and its issues') or of one issue, newest first.
pub fn launch_rows(
    store: &Store,
    sprint: Option<&str>,
    issue: Option<&str>,
) -> Result<Vec<LaunchRow>, DaemonError> {
    let all = launches(store)?;
    let facts = readable_facts(store);
    // One context per run: the launches of a run share it.
    let mut contexts: BTreeMap<(String, Option<String>), LaunchContext> = BTreeMap::new();
    let mut rows = Vec::new();
    for l in all
        .iter()
        .filter(|l| sprint.is_none_or(|id| l.sprint.as_deref() == Some(id)))
        .filter(|l| issue.is_none_or(|k| l.issue.as_deref() == Some(k)))
    {
        let run = (l.issue.clone().unwrap_or_default(), l.sprint.clone());
        let context = match contexts.entry(run) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(launch_context(store, l, &all, facts.as_deref())?),
        };
        rows.push(row(store, l, &all, context.issue()));
    }
    // Newest first by when each run ended; a running one is newest.
    rows.reverse();
    rows.sort_by(|a, b| match (&a.ended_at, &b.ended_at) {
        (None, None) => b.started_at.cmp(&a.started_at),
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (Some(x), Some(y)) => y.cmp(x),
    });
    Ok(rows)
}

/// The log of the launch `id`, only for a launch the records name.
pub fn launch_log(store: &Store, id: &str) -> Result<Option<String>, DaemonError> {
    let Some(launch) = launches(store)?.into_iter().find(|l| id_of(l) == id) else {
        return Ok(None);
    };
    read_log(store, &launch).map(Some)
}

fn read_log(store: &Store, launch: &Launch) -> Result<String, DaemonError> {
    let path = store
        .root()
        .join("launches")
        .join(format!("{}.log", id_of(launch)));
    match fs::read_to_string(&path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(StoreError::io(&path)(e).into()),
    }
}

/// What the agent said in `item`'s latest launch, in order, while it runs and after.
pub fn latest_messages(store: &Store, item: &str) -> Result<Vec<String>, DaemonError> {
    let Some(l) = launches(store)?.into_iter().rev().find(|l| l.item == item) else {
        return Ok(Vec::new());
    };
    let log = read_log(store, &l)?;
    Ok(ovenspring_agents::backend::read_stream(l.cli, &log).messages)
}

pub fn latest_failure(store: &Store, item: &str) -> Result<Option<String>, DaemonError> {
    Ok(launches(store)?
        .into_iter()
        .rev()
        .find(|l| l.item == item)
        .and_then(|l| l.failure))
}

pub fn launch_detail(store: &Store, id: &str) -> Result<Option<LaunchDetail>, DaemonError> {
    let all = launches(store)?;
    let Some(l) = all.iter().find(|l| id_of(l) == id) else {
        return Ok(None);
    };
    let log = read_log(store, l)?;
    let facts = readable_facts(store);
    let context = launch_context(store, l, &all, facts.as_deref())?;
    Ok(Some(LaunchDetail {
        row: row(store, l, &all, context.issue()),
        model: l.model.clone(),
        effort: l.effort.clone(),
        failure: l.failure.clone(),
        messages: ovenspring_agents::backend::read_stream(l.cli, &log).messages,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovenspring_core::flow::Stage;

    fn scope(scale: Scale, ui_spec: bool, adr: bool) -> ScopeCheckOutput {
        ScopeCheckOutput {
            decision: Decision::Proceed,
            structural_scale: scale,
            ui_spec,
            adr_decision_points: if adr { vec![Value::Null] } else { vec![] },
            question: None,
        }
    }

    #[test]
    fn a_scope_check_names_the_documents_its_answer_leads_to() {
        use DocumentKind::{Adr, DesignDoc, Prototype, UiSpec};
        assert_eq!(chosen(&scope(Scale::Small, true, true)), vec![]);
        assert_eq!(chosen(&scope(Scale::Medium, false, false)), vec![DesignDoc]);
        assert_eq!(
            chosen(&scope(Scale::Large, true, true)),
            vec![Prototype, UiSpec, Adr, DesignDoc]
        );
    }

    fn with_findings(
        correction: Option<ovenspring_core::flow::Correction>,
        findings: &[(&str, usize)],
    ) -> IssueRecord {
        let mut r = IssueRecord::new("ACME-1", "Title", vec![], "20261121-090500");
        r.flow.correction = correction;
        for (key, n) in findings {
            r.findings.insert((*key).to_owned(), vec![Value::Null; *n]);
        }
        r
    }

    #[test]
    fn a_receiver_under_way_judges_the_findings_of_its_correction() {
        use ovenspring_core::flow::Correction;
        use ovenspring_core::output::Review;
        use ovenspring_core::step::Check;

        // The security review passed this round; its findings from an earlier round are not judged.
        let mut round = with_findings(
            Some(Correction::Round),
            &[
                ("code-review/1", 3),
                ("code-review/2", 1),
                ("security-review", 2),
            ],
        );
        round.flow.round.findings = [
            Review::CodeReview { unit: 1 },
            Review::CodeReview { unit: 2 },
        ]
        .into();
        assert_eq!(judging(&round), Some(4));

        let mut document = with_findings(None, &[("design-review", 2), ("prd-review", 5)]);
        document.flow.check = Some(Check::DesignReview);
        assert_eq!(judging(&document), Some(2));

        let comments = with_findings(
            Some(Correction::PrComments),
            &[("comments", 3), ("code-review/1", 1)],
        );
        assert_eq!(judging(&comments), Some(3));

        // A design sync that could not report sends the design back to its author with nothing
        // to judge.
        let mut unreported = with_findings(None, &[]);
        unreported.flow.check = Some(Check::DesignSync);
        assert_eq!(judging(&unreported), None);
    }

    #[test]
    fn a_comment_reads_as_the_accepted_judgment_not_a_rejected_attempt() {
        use ovenspring_core::item::Front;
        let dir = tempfile::tempdir().unwrap();
        let attempt = |name: &str, status: Status, output: Value| {
            let out = dir.path().join(format!("{name}.json"));
            fs::write(&out, output.to_string()).unwrap();
            let item = Item {
                front: Front {
                    step: Step::ReviewResponse,
                    to: Step::ReviewResponse.role(),
                    status,
                    issue: Some("ACME-1".to_owned()),
                    sprint: None,
                    round: None,
                    unit: None,
                    refs: vec![],
                    out: out.display().to_string(),
                    prepare: false,
                    resume: None,
                },
                body: String::new(),
            };
            (name.to_owned(), item)
        };
        let judged = |disposition: &str, reason: &str| {
            serde_json::json!({"status": "completed", "dispositions": [
                {"id": "review-comment-1", "disposition": disposition, "reason": reason}]})
        };
        let items = [
            attempt(
                "rejected",
                Status::Failed,
                judged("decline", "out of scope"),
            ),
            attempt(
                "accepted",
                Status::Done,
                judged("apply", "the order is reversed"),
            ),
        ];
        let comments = [
            serde_json::json!({"id": "review-comment-1", "author": "lee",
                               "description": "Reverse the write order."}),
        ];

        let lines = findings(&items, &comments, &BTreeMap::new());

        assert_eq!(
            lines,
            [FindingLine {
                source: FindingSource::Comment {
                    author: "lee".to_owned()
                },
                text: "Reverse the write order.".to_owned(),
                disposition: Some(Disposition::Apply),
                answer: Some("the order is reversed".to_owned()),
            }]
        );
    }

    fn finished(dir: &Path, step: Step, unit: Option<usize>, output: &Value) -> (String, Item) {
        let name = unit.map_or_else(|| step.to_string(), |unit| format!("{step}-{unit}"));
        finished_at(&dir.join(format!("{name}.json")), step, unit, output)
    }

    /// A finished item named for its output's file stem.
    fn finished_at(out: &Path, step: Step, unit: Option<usize>, output: &Value) -> (String, Item) {
        let name = out.file_stem().unwrap().to_string_lossy().into_owned();
        fs::write(out, output.to_string()).unwrap();
        let front = ovenspring_core::item::Front {
            step,
            to: step.role(),
            status: Status::Done,
            issue: Some("ACME-1".to_owned()),
            sprint: None,
            round: step.is_check().then_some(1),
            unit,
            refs: vec![],
            out: out.display().to_string(),
            prepare: false,
            resume: None,
        };
        let body = String::new();
        (name, Item { front, body })
    }

    fn judgment(name: &str, dir: &Path, answers: &Value) -> (String, Item) {
        finished_at(
            &dir.join(format!("{name}.json")),
            Step::ReviewResponse,
            None,
            &serde_json::json!({"status": "completed", "taskName": "t", "changeSummary": "c",
                "requiresTestReview": false, "dispositions": answers}),
        )
    }

    fn maintained(id: &str) -> Value {
        serde_json::json!({"verdict": "needs-improvement", "findings": [],
            "prior_feedback_reconciliation": [{"id": id, "status": "maintained",
                "prior_disposition": "apply", "evidence": "still drops it"}]})
    }

    #[test]
    fn a_finding_judged_again_after_its_re_review_shows_the_later_answer() {
        let dir = tempfile::tempdir().unwrap();
        let out = |name: &str| {
            dir.path()
                .join(format!("{name}.json"))
                .display()
                .to_string()
        };
        let items = vec![
            finished_at(
                &dir.path().join("code-review.json"),
                Step::CodeReview,
                Some(1),
                &serde_json::json!({"verdict": "needs-improvement",
                    "findings": [{"id": "F001", "description": "Totals drop the tax line."}]}),
            ),
            judgment(
                "first-judgment",
                dir.path(),
                &serde_json::json!([{"id": "F001", "review": "code-review/1",
                    "disposition": "apply", "reason": "added the tax line"}]),
            ),
            finished_at(
                &dir.path().join("re-review.json"),
                Step::CodeReview,
                Some(1),
                &maintained("F001"),
            ),
            judgment(
                "second-judgment",
                dir.path(),
                &serde_json::json!([{"id": "F001", "review": "code-review/1",
                    "disposition": "decline", "reason": "tax is out of scope"}]),
            ),
        ];
        let answered = BTreeMap::from([
            (out("first-judgment"), vec![Some(out("code-review"))]),
            (out("second-judgment"), vec![Some(out("re-review"))]),
        ]);

        assert_eq!(
            findings(&items, &[], &answered),
            [row(
                Step::CodeReview,
                "Totals drop the tax line.",
                Some(Disposition::Decline),
                Some("tax is out of scope")
            )]
        );
    }

    #[test]
    fn a_comment_judged_again_after_its_correction_check_shows_the_later_answer() {
        let dir = tempfile::tempdir().unwrap();
        let out = |name: &str| {
            dir.path()
                .join(format!("{name}.json"))
                .display()
                .to_string()
        };
        let items = vec![
            judgment(
                "batch-judgment",
                dir.path(),
                &serde_json::json!([{"id": "review-comment-1",
                    "disposition": "apply", "reason": "the order is reversed"}]),
            ),
            finished_at(
                &dir.path().join("comments-check.json"),
                Step::CodeReview,
                None,
                &maintained("review-comment-1"),
            ),
            judgment(
                "check-judgment",
                dir.path(),
                &serde_json::json!([{"id": "review-comment-1",
                    "disposition": "decline", "reason": "the order must stay"}]),
            ),
        ];
        let comments = [
            serde_json::json!({"id": "review-comment-1", "author": "lee",
                               "description": "Reverse the write order."}),
        ];
        let answered = BTreeMap::from([
            (out("batch-judgment"), vec![Some(out("comments"))]),
            (out("check-judgment"), vec![Some(out("comments-check"))]),
        ]);

        assert_eq!(
            findings(&items, &comments, &answered),
            [FindingLine {
                source: FindingSource::Comment {
                    author: "lee".to_owned()
                },
                text: "Reverse the write order.".to_owned(),
                disposition: Some(Disposition::Decline),
                answer: Some("the order must stay".to_owned()),
            }]
        );
    }

    #[test]
    fn an_earlier_versions_judgment_after_a_re_review_shows_the_later_answer() {
        let dir = tempfile::tempdir().unwrap();
        let items = vec![
            finished_at(
                &dir.path().join("code-review.json"),
                Step::CodeReview,
                Some(1),
                &serde_json::json!({"verdict": "needs-improvement",
                    "findings": [{"id": "F001", "description": "Totals drop the tax line."}]}),
            ),
            judgment(
                "first-judgment",
                dir.path(),
                &serde_json::json!([
                    {"id": "F001", "disposition": "apply", "reason": "added the tax line"},
                    {"id": "review-comment-1", "disposition": "apply", "reason": "the order is reversed"}
                ]),
            ),
            finished_at(
                &dir.path().join("re-review.json"),
                Step::CodeReview,
                Some(1),
                &maintained("F001"),
            ),
            finished_at(
                &dir.path().join("comments-check.json"),
                Step::CodeReview,
                None,
                &maintained("review-comment-1"),
            ),
            judgment(
                "second-judgment",
                dir.path(),
                &serde_json::json!([
                    {"id": "F001", "disposition": "decline", "reason": "tax is out of scope"},
                    {"id": "review-comment-1", "disposition": "decline", "reason": "the order must stay"}
                ]),
            ),
        ];
        let comments = [
            serde_json::json!({"id": "review-comment-1", "author": "lee",
                               "description": "Reverse the write order."}),
        ];

        assert_eq!(
            findings(&items, &comments, &BTreeMap::new()),
            [
                row(
                    Step::CodeReview,
                    "Totals drop the tax line.",
                    Some(Disposition::Decline),
                    Some("tax is out of scope")
                ),
                FindingLine {
                    source: FindingSource::Comment {
                        author: "lee".to_owned()
                    },
                    text: "Reverse the write order.".to_owned(),
                    disposition: Some(Disposition::Decline),
                    answer: Some("the order must stay".to_owned()),
                }
            ]
        );
    }

    fn checks_sharing_ids(dir: &Path, round_answers: &Value) -> Vec<(String, Item)> {
        let code_review = |unit: usize, findings: Value| {
            finished(
                dir,
                Step::CodeReview,
                Some(unit),
                &serde_json::json!({"verdict": "needs-improvement", "findings": findings}),
            )
        };
        vec![
            finished(
                dir,
                Step::PrdReview,
                None,
                &serde_json::json!({"verdict": {"decision": "needs_revision"},
                    "issues": [{"id": "F001", "description": "No success measure."}]}),
            ),
            code_review(
                1,
                serde_json::json!([{"id": "F001", "description": "Totals drop the tax line."}]),
            ),
            code_review(
                2,
                serde_json::json!([
                    {"id": "F001", "description": "The export names no currency."},
                    {"id": "F002", "description": "Dates use local time."}
                ]),
            ),
            finished(
                dir,
                Step::ReviewResponse,
                None,
                &serde_json::json!({"status": "completed", "taskName": "t", "changeSummary": "c",
                    "requiresTestReview": false, "dispositions": round_answers}),
            ),
            finished(
                dir,
                Step::DesignReview,
                None,
                &serde_json::json!({"verdict": {"decision": "needs_revision"},
                    "issues": [{"id": "F002", "description": "Refunds are left out."}]}),
            ),
            finished(
                dir,
                Step::Design,
                None,
                &serde_json::json!({"status": "completed", "dispositions": [
                    {"id": "F002", "disposition": "decline", "reason": "outside the outcome"}]}),
            ),
        ]
    }

    fn row(
        step: Step,
        text: &str,
        disposition: Option<Disposition>,
        answer: Option<&str>,
    ) -> FindingLine {
        FindingLine {
            source: FindingSource::Review {
                review: step,
                round: 1,
            },
            text: text.to_owned(),
            disposition,
            answer: answer.map(str::to_owned),
        }
    }

    #[test]
    fn each_judgment_settles_the_finding_recorded_as_the_one_it_answers() {
        let dir = tempfile::tempdir().unwrap();
        let items = checks_sharing_ids(
            dir.path(),
            &serde_json::json!([
                {"id": "F001", "review": "code-review/2", "disposition": "decline", "reason": "r2"},
                {"id": "F001", "review": "code-review/1", "disposition": "apply", "reason": "r1"}
            ]),
        );
        let out = |name: &str| {
            dir.path()
                .join(format!("{name}.json"))
                .display()
                .to_string()
        };
        let answered = BTreeMap::from([
            (
                out("review-response"),
                vec![Some(out("code-review-2")), Some(out("code-review-1"))],
            ),
            (out("design"), vec![Some(out("design-review"))]),
        ]);

        assert_eq!(
            findings(&items, &[], &answered),
            [
                row(Step::PrdReview, "No success measure.", None, None),
                row(
                    Step::CodeReview,
                    "Totals drop the tax line.",
                    Some(Disposition::Apply),
                    Some("r1")
                ),
                row(
                    Step::CodeReview,
                    "The export names no currency.",
                    Some(Disposition::Decline),
                    Some("r2")
                ),
                row(Step::CodeReview, "Dates use local time.", None, None),
                row(
                    Step::DesignReview,
                    "Refunds are left out.",
                    Some(Disposition::Decline),
                    Some("outside the outcome")
                ),
            ]
        );
    }

    #[test]
    fn an_earlier_versions_unnamed_judgment_settles_only_a_finding_it_can_be_traced_to() {
        let dir = tempfile::tempdir().unwrap();
        let named = serde_json::json!(
            {"id": "F001", "review": "code-review/1", "disposition": "apply", "reason": "r1"});
        let unnamed = serde_json::json!({"id": "F001", "disposition": "decline", "reason": "r"});

        for answers in [[&named, &unnamed], [&unnamed, &named]] {
            let items = checks_sharing_ids(dir.path(), &serde_json::json!(answers));
            assert_eq!(
                findings(&items, &[], &BTreeMap::new()),
                [
                    row(Step::PrdReview, "No success measure.", None, None),
                    row(
                        Step::CodeReview,
                        "Totals drop the tax line.",
                        Some(Disposition::Apply),
                        Some("r1")
                    ),
                    row(
                        Step::CodeReview,
                        "The export names no currency.",
                        None,
                        None
                    ),
                    row(Step::CodeReview, "Dates use local time.", None, None),
                    row(
                        Step::DesignReview,
                        "Refunds are left out.",
                        Some(Disposition::Decline),
                        Some("outside the outcome")
                    ),
                ],
                "answers in the order {answers:?}"
            );
        }
    }

    #[test]
    fn a_preparation_turn_reads_as_what_its_output_came_to() {
        use ovenspring_core::item::{Front, Status};
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("state")).unwrap();
        let launch = |prepare: bool| Launch {
            item: "req-ACME-1".to_owned(),
            attempt: 1,
            step: Step::Requirements,
            phase: Some(Phase::Requirements),
            role: Role::Lead,
            issue: Some("ACME-1".to_owned()),
            sprint: None,
            cli: Cli::Claude,
            model: None,
            effort: None,
            started_at: "2026-11-27T09:00:00Z".to_owned(),
            ended_at: Some("2026-11-27T09:05:00Z".to_owned()),
            failure: None,
            cost_usd: None,
            prepare,
        };
        let out = store.output_path("req-ACME-1");
        let item = Item {
            front: Front {
                step: Step::Requirements,
                to: Step::Requirements.role(),
                status: Status::Done,
                issue: Some("ACME-1".to_owned()),
                sprint: None,
                round: None,
                unit: None,
                refs: vec![],
                out: out.display().to_string(),
                prepare: true,
                resume: None,
            },
            body: String::new(),
        };
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        let came_to = |output: &str| {
            fs::write(&out, output).unwrap();
            preparation(&launch(true), RunResult::Done, Some(&item))
        };

        assert_eq!(
            came_to(r#"{"message": "Which plan?", "question": true}"#),
            Some(Preparation::Asked)
        );
        assert_eq!(
            came_to(r#"{"message": "Sign in to Stripe.", "question": false}"#),
            Some(Preparation::Told)
        );
        assert_eq!(
            came_to(r#"{"message": null, "question": false}"#),
            Some(Preparation::NothingToAsk)
        );
        assert_eq!(came_to("{}"), Some(Preparation::Unsettled));
        assert_eq!(
            preparation(&launch(false), RunResult::Done, Some(&item)),
            None
        );
    }

    const ASKED: &str = r#"{"message": "Which plan?", "question": true}"#;
    /// How a launch in `launch_rows_of` stands.
    #[derive(Debug, Clone, Copy)]
    enum End {
        Running,
        Clean,
        CliFailed,
    }

    #[test]
    fn a_preparation_the_daemon_took_reads_as_done_whatever_its_cli_reported() {
        for end in [End::Clean, End::CliFailed] {
            assert_eq!(
                launch_rows_of(true, Status::Done, ASKED, &[end]),
                [(RunResult::Done, Some(Preparation::Asked))],
                "{end:?}"
            );
        }
    }

    #[test]
    fn a_preparation_the_daemon_could_not_take_reads_as_failed() {
        // Failed: the daemon fails an item whose agent exited cleanly while it was still `doing`.
        // Blocked, or done without a readable output: the daemon sends the step down its failure
        // path.
        for (status, output) in [
            (Status::Failed, ASKED),
            (Status::Blocked, ASKED),
            (Status::Done, "{}"),
        ] {
            for end in [End::Clean, End::CliFailed] {
                assert_eq!(
                    launch_rows_of(true, status, output, &[end]),
                    [(RunResult::Failed, Some(Preparation::Unsettled))],
                    "{status:?} with {output}, {end:?}"
                );
            }
        }
    }

    #[test]
    fn a_preparation_running_or_retried_reads_as_unsettled() {
        assert_eq!(
            launch_rows_of(true, Status::Doing, "", &[End::Running]),
            [(RunResult::Running, Some(Preparation::Unsettled))]
        );
        assert_eq!(
            launch_rows_of(true, Status::Done, ASKED, &[End::CliFailed, End::Clean]),
            [
                (RunResult::Done, Some(Preparation::Asked)),
                (RunResult::Retried, Some(Preparation::Unsettled)),
            ]
        );
    }

    #[test]
    fn a_run_whose_agent_exited_without_finishing_its_item_reads_as_failed() {
        assert_eq!(
            launch_rows_of(false, Status::Failed, "", &[End::Clean]),
            [(RunResult::Failed, None)]
        );
    }

    /// The rows, newest first, of one requirements item with `status` and `output`, launched once
    /// per entry of `ends`.
    fn launch_rows_of(
        prepare: bool,
        status: Status,
        output: &str,
        ends: &[End],
    ) -> Vec<(RunResult, Option<Preparation>)> {
        requirements_rows(prepare, status, output, ends)
            .into_iter()
            .map(|r| (r.result, r.preparation))
            .collect()
    }

    fn requirements_rows(
        prepare: bool,
        status: Status,
        output: &str,
        ends: &[End],
    ) -> Vec<LaunchRow> {
        use ovenspring_core::item::Front;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("state")).unwrap();
        let out = store.output_path("req-ACME-1");
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        fs::write(&out, output).unwrap();
        let item = Item {
            front: Front {
                step: Step::Requirements,
                to: Step::Requirements.role(),
                status,
                issue: Some("ACME-1".to_owned()),
                sprint: None,
                round: None,
                unit: None,
                refs: vec![],
                out: out.display().to_string(),
                prepare,
                resume: None,
            },
            body: String::new(),
        };
        store.file_item("req-ACME-1", &item).unwrap();
        record_attempts(&store, "req-ACME-1", &item, ends);
        launch_rows(&store, None, Some("ACME-1")).unwrap()
    }

    fn record_attempts(store: &Store, name: &str, item: &Item, ends: &[End]) {
        use crate::records::{LaunchEnd, LaunchStart, Usage};
        use ovenspring_core::config::Permissions;
        let step = item.front.step;
        for (attempt, end) in (1..).zip(ends) {
            records::append_launch(
                store,
                &LaunchLine::Start(LaunchStart {
                    at: format!("2026-11-27T09:0{attempt}:00Z"),
                    role: step.role(),
                    item: name.to_owned(),
                    step,
                    phase: None,
                    issue: Some("ACME-1".to_owned()),
                    sprint: None,
                    cli: Cli::Claude,
                    model: None,
                    effort: None,
                    permissions: Permissions::Auto,
                    attempt,
                    pid: 1,
                    log: format!("launches/{name}.{attempt}.log"),
                    prepare: item.front.prepare,
                }),
            )
            .unwrap();
            let failure = match end {
                End::Running => continue,
                End::Clean => None,
                End::CliFailed => Some("fatal: the session recorded an error".to_owned()),
            };
            records::append_launch(
                store,
                &LaunchLine::End(LaunchEnd {
                    at: format!("2026-11-27T09:0{attempt}:30Z"),
                    item: name.to_owned(),
                    ended: true,
                    code: Some(i32::from(failure.is_some())),
                    attempt,
                    failure,
                    error_kind: None,
                    session: None,
                    usage: Usage {
                        input: 0,
                        output: 0,
                        cache_read: 0,
                        cache_write: 0,
                    },
                    model: None,
                    cost_usd: None,
                }),
            )
            .unwrap();
        }
    }

    #[test]
    fn only_the_latest_completed_requirements_attempt_reports_its_decision() {
        let output = r#"{"decision":"close","evidence":"Already implemented","structuralScale":"small","convergence":{"outcome":"o"}}"#;
        for first in [End::CliFailed, End::Clean] {
            let rows = requirements_rows(false, Status::Done, output, &[first, End::Clean]);
            let [latest, earlier] = rows.as_slice() else {
                panic!("expected two launches")
            };
            assert_eq!(latest.detail.scale, Some(Scale::Small));
            assert!(latest.detail.closed);
            assert_eq!(earlier.detail.scale, None);
            assert!(!earlier.detail.closed);
        }
    }

    #[test]
    fn only_the_completed_decompose_attempt_reports_the_installed_count() {
        let plan = Plan::new();
        let name = "decompose-ACME-1";
        let item = Plan::item(
            Step::Decompose,
            String::new(),
            true,
            &plan.store.output_path(name),
        );
        plan.store.file_item(name, &item).unwrap();
        record_attempts(&plan.store, name, &item, &[End::CliFailed, End::Clean]);
        plan.planned("2026-11-27T09:02:40Z");
        let rows = launch_rows(&plan.store, None, Some("ACME-1")).unwrap();
        let [latest, earlier] = rows.as_slice() else {
            panic!("expected two launches")
        };
        assert_eq!(
            (latest.result, latest.detail.tasks),
            (RunResult::Done, Some(2))
        );
        assert_eq!(
            (earlier.result, earlier.detail.tasks),
            (RunResult::Retried, None)
        );
    }

    #[test]
    fn an_item_an_agent_is_rewriting_counts_once_in_its_issue() {
        use ovenspring_core::item::{Front, Status};
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("state")).unwrap();
        let item = Item {
            front: Front {
                step: Step::Requirements,
                to: Step::Requirements.role(),
                status: Status::Doing,
                issue: Some("ACME-1".to_owned()),
                sprint: None,
                round: None,
                unit: None,
                refs: vec![],
                out: store.output_path("req-ACME-1").display().to_string(),
                prepare: false,
                resume: None,
            },
            body: "Work on requirements.\n".to_owned(),
        };
        let path = store.file_item("req-ACME-1", &item).unwrap();
        // `ovenspring item set` writes the new text beside the item, then moves it in.
        fs::copy(&path, path.with_extension("tmp")).unwrap();

        let launched = Launch {
            item: "req-ACME-1".to_owned(),
            attempt: 1,
            step: Step::Requirements,
            phase: None,
            role: Step::Requirements.role(),
            issue: Some("ACME-1".to_owned()),
            sprint: None,
            cli: Cli::Claude,
            model: None,
            effort: None,
            started_at: "2026-11-27T09:00:00Z".to_owned(),
            ended_at: None,
            failure: None,
            cost_usd: None,
            prepare: false,
        };

        let items = items_of(&store, "ACME-1", &[&launched], &item_files(&store).unwrap()).unwrap();

        assert_eq!(
            items
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["req-ACME-1"]
        );
    }

    /// An issue's one reviewer item, launched once per entry of `ends`.
    struct Filed<'a> {
        step: Step,
        status: Status,
        round: u32,
        output: Value,
        /// What it wrote under `## Result`.
        notes: &'a str,
        ends: &'a [End],
    }

    /// A first-round review that finished its item with `output` and whose CLI ended cleanly.
    fn finished_review(step: Step, output: Value) -> Filed<'static> {
        Filed {
            step,
            status: Status::Done,
            round: 1,
            output,
            notes: "",
            ends: &[End::Clean],
        }
    }

    /// The item's runs, newest first, as the list and each run's own page both read them.
    fn review_rows(filed: &Filed<'_>) -> Vec<LaunchDetail> {
        use ovenspring_core::item::Front;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("state")).unwrap();
        let name = "review-ACME-1";
        let out = store.output_path(name);
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        fs::write(&out, filed.output.to_string()).unwrap();
        let item = Item {
            front: Front {
                step: filed.step,
                to: filed.step.role(),
                status: filed.status,
                issue: Some("ACME-1".to_owned()),
                sprint: None,
                round: Some(filed.round),
                unit: None,
                refs: vec![],
                out: out.display().to_string(),
                prepare: false,
                resume: None,
            },
            body: format!(
                "The request, whose ## Result is asked for.\n\n## Result\n{}",
                filed.notes
            ),
        };
        store.file_item(name, &item).unwrap();
        record_attempts(&store, name, &item, filed.ends);
        launch_rows(&store, None, Some("ACME-1"))
            .unwrap()
            .into_iter()
            .map(|row| {
                let detail = launch_detail(&store, &row.id).unwrap().unwrap();
                assert_eq!(detail.row, row);
                detail
            })
            .collect()
    }

    /// The one run of a review: its result, what it found and why it was blocked.
    fn reviewed(filed: &Filed<'_>) -> (RunResult, Option<usize>, Option<String>) {
        let rows = review_rows(filed);
        let [run] = rows.as_slice() else {
            panic!("expected one launch")
        };
        let detail = &run.row.detail;
        (run.row.result, detail.found, detail.blocked_reason.clone())
    }

    fn blocked(found: Option<usize>, reason: &str) -> (RunResult, Option<usize>, Option<String>) {
        (RunResult::Blocked, found, Some(reason.to_owned()))
    }

    #[test]
    fn a_blocked_review_whose_cli_failed_is_blocked_on_its_latest_attempt_alone() {
        let rows = review_rows(&Filed {
            ends: &[End::CliFailed, End::CliFailed],
            ..finished_review(
                Step::CodeReview,
                serde_json::json!({"verdict": "blocked", "findings": [],
                    "limitations": ["Diff unavailable"]}),
            )
        });

        let read: Vec<_> = rows
            .iter()
            .map(|r| {
                let d = &r.row.detail;
                (r.row.result, d.found, d.blocked_reason.as_deref())
            })
            .collect();
        assert_eq!(
            read,
            [
                (RunResult::Blocked, Some(0), Some("Diff unavailable")),
                (RunResult::Retried, None, None),
            ]
        );
        for run in &rows {
            assert_eq!(
                run.failure.as_deref(),
                Some("fatal: the session recorded an error")
            );
        }
    }

    #[test]
    fn a_review_that_reported_no_block_keeps_its_result() {
        let json = |v: &str| serde_json::json!({"verdict": v, "findings": []});
        for (status, output, end, expected) in [
            (
                Status::Done,
                json("needs-improvement"),
                End::Clean,
                (RunResult::Findings, Some(0)),
            ),
            (
                Status::Done,
                json("pass"),
                End::Clean,
                (RunResult::Pass, Some(0)),
            ),
            (
                Status::Done,
                json("pass"),
                End::CliFailed,
                (RunResult::Failed, None),
            ),
            (
                Status::Done,
                serde_json::json!({}),
                End::Clean,
                (RunResult::Done, None),
            ),
            // A verdict left behind by an item that did not finish is not its result.
            (
                Status::Failed,
                json("blocked"),
                End::CliFailed,
                (RunResult::Failed, None),
            ),
            (
                Status::Failed,
                json("blocked"),
                End::Clean,
                (RunResult::Failed, None),
            ),
            (
                Status::Doing,
                json("blocked"),
                End::CliFailed,
                (RunResult::Failed, None),
            ),
            (
                Status::Done,
                json("blocked"),
                End::Running,
                (RunResult::Running, None),
            ),
        ] {
            assert_eq!(
                reviewed(&Filed {
                    status,
                    notes: "Notes.",
                    ends: &[end],
                    ..finished_review(Step::CodeReview, output.clone())
                }),
                (expected.0, expected.1, None),
                "{status:?} with {output}, {end:?}"
            );
        }
        // Another role's stopped item is no blocked review.
        assert_eq!(
            launch_rows_of(false, Status::Blocked, "", &[End::Clean]),
            [(RunResult::Done, None)]
        );
    }

    #[test]
    fn a_blocked_review_gives_the_reason_its_step_records() {
        let done = |step, output: Value, notes| {
            reviewed(&Filed {
                notes,
                ..finished_review(step, output)
            })
        };
        assert_eq!(
            done(
                Step::ScopeReview,
                serde_json::json!({"verdict": "blocked", "findings": [{"id": "F001"}],
                    "limitations": [" Plan missing ", "", 7, "Diff unavailable"]}),
                "Unused notes.",
            ),
            blocked(Some(1), "Plan missing · Diff unavailable")
        );
        assert_eq!(
            done(
                Step::SecurityReview,
                serde_json::json!({"status": "blocked", "summary": "Stopped at once",
                    "findings": [{"description": "A key is committed"},
                        {"description": "Stopped at once"}, {"description": 3}]}),
                "Unused notes.",
            ),
            blocked(Some(3), "Stopped at once · Finding: A key is committed")
        );
        assert_eq!(
            done(
                Step::SecurityReview,
                serde_json::json!({"status": "blocked",
                    "findings": [{"description": "A key is committed"}]}),
                "Revoke it first.",
            ),
            blocked(
                Some(1),
                "no separate reason recorded · Review notes — Revoke it first. · \
                 Finding: A key is committed"
            )
        );
    }

    #[test]
    fn a_blocked_review_without_a_recorded_reason_shows_its_whole_notes_as_notes() {
        let noted = |notes| {
            reviewed(&Filed {
                notes,
                ..finished_review(Step::TestReview, serde_json::json!({"status": "blocked"}))
            })
        };
        assert_eq!(
            noted("\nRead both suites.\n\nGit input was unavailable.\n"),
            blocked(
                Some(0),
                "no separate reason recorded · Review notes — Read both suites.\n\n\
                 Git input was unavailable."
            )
        );
        assert_eq!(noted(" \n"), (RunResult::Blocked, Some(0), None));
    }

    #[test]
    fn a_reviewer_that_stopped_its_item_is_blocked_whatever_its_output_says() {
        for (output, expected) in [
            (
                serde_json::json!(null),
                blocked(
                    None,
                    "no separate reason recorded · Review notes — The design is missing.",
                ),
            ),
            (
                serde_json::json!({"verdict": "pass", "findings": [], "limitations": ["Minor"]}),
                blocked(
                    Some(0),
                    "no separate reason recorded · Review notes — The design is missing.",
                ),
            ),
            (
                serde_json::json!({"verdict": "blocked", "findings": [],
                    "limitations": ["The design is missing.", "Diff unavailable"]}),
                blocked(
                    Some(0),
                    "Review notes — The design is missing. · Diff unavailable",
                ),
            ),
        ] {
            assert_eq!(
                reviewed(&Filed {
                    status: Status::Blocked,
                    notes: "The design is missing.",
                    ends: &[End::CliFailed],
                    ..finished_review(Step::CodeReview, output.clone())
                }),
                expected,
                "{output}"
            );
        }
    }

    /// The result, round and count of a second review round.
    fn rerun(step: Step, output: Value) -> (RunResult, Option<u32>, Option<usize>) {
        let rows = review_rows(&Filed {
            round: 2,
            ..finished_review(step, output)
        });
        let [run] = rows.as_slice() else {
            panic!("expected one launch")
        };
        (run.row.result, run.row.detail.round, run.row.detail.found)
    }

    #[test]
    fn a_rerun_counts_the_applied_findings_it_maintained() {
        let prd = serde_json::json!({
            "verdict": {"decision": "needs_revision"},
            "prior_feedback_reconciliation": [
                {"id": "I001", "prior_disposition": "apply", "status": "maintained"},
                {"id": "I002", "prior_disposition": "apply", "status": "resolved"},
                {"id": "I003", "prior_disposition": "decline", "status": "maintained"},
            ],
        });
        assert_eq!(
            rerun(Step::PrdReview, prd),
            (RunResult::Findings, Some(2), Some(1))
        );

        let code = serde_json::json!({
            "verdict": "needs-improvement",
            "prior_feedback_reconciliation": [
                {"id": "F1", "prior_disposition": "apply", "status": "maintained"},
            ],
        });
        assert_eq!(
            rerun(Step::CodeReview, code),
            (RunResult::Findings, Some(2), Some(1))
        );

        let test = serde_json::json!({
            "status": "needs_revision",
            "prior_feedback_reconciliation": [
                {"id": "T1", "prior_disposition": "apply", "status": "maintained"},
            ],
        });
        assert_eq!(
            rerun(Step::TestReview, test),
            (RunResult::Findings, Some(2), Some(1))
        );

        let security = serde_json::json!({
            "status": "blocked",
            "findings": [{"id": "S002", "category": "confirmed_risk"}],
            "prior_feedback_reconciliation": [
                {"id": "S001", "prior_disposition": "apply", "status": "maintained"},
            ],
        });
        assert_eq!(
            rerun(Step::SecurityReview, security),
            (RunResult::Blocked, Some(2), Some(2))
        );
    }

    #[test]
    fn a_rerun_that_settled_everything_counts_no_findings() {
        let prd = serde_json::json!({
            "verdict": {"decision": "pass"},
            "prior_feedback_reconciliation": [
                {"id": "I001", "prior_disposition": "apply", "status": "resolved"},
                {"id": "I002", "prior_disposition": "decline", "status": "withdrawn"},
            ],
        });
        assert_eq!(
            rerun(Step::PrdReview, prd),
            (RunResult::Pass, Some(2), Some(0))
        );
    }

    /// An issue with two task files and its runs, read back through `launch_rows`.
    struct Plan {
        _dir: tempfile::TempDir,
        store: Store,
        tasks: Vec<String>,
    }

    impl Plan {
        /// Task files headed "Task 1: First" and "Task 2: Second", installed in the issue's flow.
        fn new() -> Plan {
            use ovenspring_core::flow::PlannedTask;
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(dir.path().join("state")).unwrap();
            let tasks: Vec<String> = [(1, "First"), (2, "Second")]
                .into_iter()
                .map(|(n, heading)| {
                    let path = dir.path().join(format!("ACME-1-task-0{n}.md"));
                    fs::write(&path, format!("# Task {n}: {heading}\n")).unwrap();
                    path.display().to_string()
                })
                .collect();
            let mut record = IssueRecord::new("ACME-1", "Title", vec![], "20261121-090500");
            // The run began before every launch and fact the tests record.
            record.begun_at = "2026-11-27T08:00:00Z".to_owned();
            record.flow.tasks = tasks
                .iter()
                .map(|path| PlannedTask { path: path.clone() })
                .collect();
            store
                .write_record(&crate::issues::record_path("ACME-1"), &record)
                .unwrap();
            Plan {
                _dir: dir,
                store,
                tasks,
            }
        }

        fn planned(&self, at: &str) {
            self.store
                .append_event(&serde_json::json!({
                    "event": "fact", "issue": "ACME-1", "fact": "Planned",
                    "from": Stage::Running { step: Step::Decompose },
                    "to": Stage::Running { step: Step::Implement },
                    "at": at,
                }))
                .unwrap();
        }

        /// Launches the decompose `name` at `at`; one not `ended` is still running.
        fn decompose(&self, name: &str, at: &str, ended: bool) {
            self.launch(
                name,
                at,
                &Plan::item(
                    Step::Decompose,
                    String::new(),
                    ended,
                    &self.store.output_path(name),
                ),
            );
        }

        /// Launches the implement `name` of task number `task` at `at`, and ends it.
        fn implement(&self, name: &str, at: &str, task: usize) {
            let body = format!("task_file: {}\n", self.tasks[task - 1]);
            self.launch(
                name,
                at,
                &Plan::item(Step::Implement, body, true, &self.store.output_path(name)),
            );
        }

        fn item(step: Step, body: String, ended: bool, out: &Path) -> Item {
            use ovenspring_core::item::Front;
            Item {
                front: Front {
                    step,
                    to: step.role(),
                    status: if ended { Status::Done } else { Status::Doing },
                    issue: Some("ACME-1".to_owned()),
                    sprint: None,
                    round: None,
                    unit: None,
                    refs: vec![],
                    out: out.display().to_string(),
                    prepare: false,
                    resume: None,
                },
                body,
            }
        }

        /// Files `item` as `name` and records its launch at `at`, with its end once it is done.
        fn launch(&self, name: &str, at: &str, item: &Item) {
            use crate::records::{LaunchEnd, LaunchStart, Usage};
            use ovenspring_core::config::Permissions;
            let step = item.front.step;
            let ended = item.front.status == Status::Done;
            self.store.file_item(name, item).unwrap();
            records::append_launch(
                &self.store,
                &LaunchLine::Start(LaunchStart {
                    at: at.to_owned(),
                    role: step.role(),
                    item: name.to_owned(),
                    step,
                    phase: None,
                    issue: Some("ACME-1".to_owned()),
                    sprint: None,
                    cli: Cli::Claude,
                    model: None,
                    effort: None,
                    permissions: Permissions::Auto,
                    attempt: 1,
                    pid: 1,
                    log: format!("launches/{name}.1.log"),
                    prepare: false,
                }),
            )
            .unwrap();
            if !ended {
                return;
            }
            records::append_launch(
                &self.store,
                &LaunchLine::End(LaunchEnd {
                    at: at.to_owned(),
                    item: name.to_owned(),
                    ended: true,
                    code: Some(0),
                    attempt: 1,
                    failure: None,
                    error_kind: None,
                    session: None,
                    usage: Usage {
                        input: 0,
                        output: 0,
                        cache_read: 0,
                        cache_write: 0,
                    },
                    model: None,
                    cost_usd: None,
                }),
            )
            .unwrap();
        }

        /// A later decompose rewrites task 1's file.
        fn rewrite_first_task(&self) {
            fs::write(&self.tasks[0], "# Task 1: Rewritten\n").unwrap();
        }

        /// Ends the issue's work in its sprint, as its release does: the sprint is recorded, and
        /// the record leaves `issues/` for that sprint's history.
        fn release(&self) {
            use ovenspring_core::sprint::{SprintStage, SprintState};
            let record = records::issue(&self.store, "ACME-1").unwrap().unwrap();
            let sprint = record.sprint.clone().unwrap();
            let ended = SprintState {
                id: sprint.clone(),
                stage: SprintStage::Running,
                plan: None,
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
            };
            self.store
                .write_record(&Store::sprint_record(&sprint), &ended)
                .unwrap();
            records::keep_in_history(&self.store, &record).unwrap();
            fs::remove_file(self.store.root().join(crate::issues::record_path("ACME-1"))).unwrap();
        }

        /// Ends the issue's work as merged, its release not yet done: the record and the task
        /// files stay where they are.
        fn end_before_release(&self) {
            let mut record = records::issue(&self.store, "ACME-1").unwrap().unwrap();
            record.flow.stage = Stage::Merged;
            self.store
                .write_record(&crate::issues::record_path("ACME-1"), &record)
                .unwrap();
        }

        /// Each run's task count and task reference, by item.
        fn rows(&self) -> BTreeMap<String, (Option<usize>, Option<TaskRef>)> {
            launch_rows(&self.store, None, Some("ACME-1"))
                .unwrap()
                .into_iter()
                .map(|r| {
                    let item = r.id.trim_end_matches(".1").to_owned();
                    (item, (r.detail.tasks, r.detail.task))
                })
                .collect()
        }
    }

    #[test]
    fn launch_history_accepts_an_absent_run_start_and_reports_a_malformed_one() {
        let plan = Plan::new();
        plan.decompose("decompose-1", "2026-11-27T09:00:00Z", true);
        plan.planned("2026-11-27T09:00:30Z");
        let mut record = records::issue(&plan.store, "ACME-1").unwrap().unwrap();
        let path = crate::issues::record_path(record.key());
        record.begun_at.clear();
        plan.store.write_record(&path, &record).unwrap();
        assert_eq!(plan.rows()["decompose-1"].0, Some(2));

        record.begun_at = "invalid".into();
        plan.store.write_record(&path, &record).unwrap();
        let err = launch_rows(&plan.store, None, Some("ACME-1")).unwrap_err();
        assert!(matches!(
            err,
            DaemonError::Store(StoreError::Corrupt { .. })
        ));
    }

    fn task(number: usize, name: Option<&str>) -> TaskRef {
        TaskRef {
            number,
            of: 2,
            name: name.map(str::to_owned),
        }
    }

    #[test]
    fn after_a_replacement_only_its_decompose_and_implement_show_the_current_list() {
        let plan = Plan::new();
        plan.decompose("decompose-1", "2026-11-27T09:00:00Z", true);
        plan.planned("2026-11-27T09:00:30Z");
        plan.implement("implement-1", "2026-11-27T09:01:00Z", 1);
        plan.decompose("decompose-2", "2026-11-27T09:02:00Z", true);
        plan.planned("2026-11-27T09:02:00.5Z");
        plan.implement("implement-2", "2026-11-27T09:03:00Z", 1);

        let rows = plan.rows();

        assert_eq!(rows["decompose-1"], (None, None));
        assert_eq!(rows["implement-1"], (None, None));
        assert_eq!(rows["decompose-2"], (Some(2), None));
        assert_eq!(rows["implement-2"], (None, Some(task(1, Some("First")))));
    }

    #[test]
    fn a_later_decompose_that_installed_nothing_shows_no_count_and_keeps_the_installed_numbers() {
        let plan = Plan::new();
        plan.decompose("decompose-1", "2026-11-27T09:00:00Z", true);
        plan.planned("2026-11-27T09:00:30Z");
        plan.implement("implement-1", "2026-11-27T09:01:00Z", 2);
        plan.decompose("decompose-2", "2026-11-27T09:02:00Z", true);
        plan.decompose("decompose-3", "2026-11-27T09:03:00Z", false);

        let rows = plan.rows();

        assert_eq!(rows["decompose-1"], (Some(2), None));
        assert_eq!(rows["decompose-2"], (None, None));
        assert_eq!(rows["decompose-3"], (None, None));
        assert_eq!(rows["implement-1"], (None, Some(task(2, None))));
    }

    #[test]
    fn an_implement_shows_no_name_once_a_later_decompose_may_have_rewritten_its_task_file() {
        for ended in [true, false] {
            let plan = Plan::new();
            plan.decompose("decompose-1", "2026-11-27T09:00:00Z", true);
            plan.planned("2026-11-27T09:00:30Z");
            plan.implement("implement-1", "2026-11-27T09:01:00Z", 1);
            plan.decompose("decompose-2", "2026-11-27T09:02:00Z", ended);
            plan.rewrite_first_task();

            let rows = plan.rows();

            assert_eq!(
                rows["implement-1"],
                (None, Some(task(1, None))),
                "ended: {ended}"
            );
        }

        let plan = Plan::new();
        plan.decompose("decompose-1", "2026-11-27T09:00:00Z", true);
        plan.planned("2026-11-27T09:00:30Z");
        plan.implement("implement-1", "2026-11-27T09:01:00Z", 1);

        assert_eq!(
            plan.rows()["implement-1"],
            (None, Some(task(1, Some("First"))))
        );
    }

    #[test]
    fn with_no_installation_recorded_every_run_reads_the_current_list() {
        let plan = Plan::new();
        plan.decompose("decompose-1", "2026-11-27T09:00:00Z", true);
        plan.implement("implement-1", "2026-11-27T09:01:00Z", 2);

        let rows = plan.rows();

        assert_eq!(rows["decompose-1"], (Some(2), None));
        assert_eq!(rows["implement-1"], (None, Some(task(2, Some("Second")))));
    }

    #[test]
    fn a_released_issues_runs_read_its_task_list_from_its_sprint_history_without_task_names() {
        let plan = Plan::new();
        plan.decompose("decompose-1", "2026-11-27T09:00:00Z", true);
        plan.planned("2026-11-27T09:00:30Z");
        plan.implement("implement-1", "2026-11-27T09:01:00Z", 2);
        plan.release();

        let detail = |item: &str| {
            let d = launch_detail(&plan.store, &format!("{item}.1"))
                .unwrap()
                .unwrap()
                .row
                .detail;
            (d.tasks, d.task)
        };

        assert_eq!(detail("decompose-1"), (Some(2), None));
        // The task file is still at its path, as when the release could not remove it.
        assert_eq!(detail("implement-1"), (None, Some(task(2, None))));
        let rows = plan.rows();
        assert_eq!(rows["decompose-1"], (Some(2), None));
        assert_eq!(rows["implement-1"], (None, Some(task(2, None))));
    }

    #[test]
    fn an_ended_run_shows_no_task_names_while_its_release_waits() {
        let plan = Plan::new();
        plan.decompose("decompose-1", "2026-11-27T09:00:00Z", true);
        plan.planned("2026-11-27T09:00:30Z");
        plan.implement("implement-1", "2026-11-27T09:01:00Z", 2);
        plan.end_before_release();

        let detail = launch_detail(&plan.store, "implement-1.1")
            .unwrap()
            .unwrap()
            .row
            .detail;

        assert_eq!((detail.tasks, detail.task), (None, Some(task(2, None))));
        assert_eq!(plan.rows()["implement-1"], (None, Some(task(2, None))));
    }
}
