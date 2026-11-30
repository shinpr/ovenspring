//! What each issue step receives: the input entries its source agent declares, as `field: value`
//! lines extracted mechanically from the records, and the review handoffs the sources define:
//! `prior_feedback` for a check that rechecks, `correction_findings` for the author or executor
//! that judges and corrects.

use std::fmt::Write as _;
use std::path::Path;

use ovenspring_core::flow::{ChangeRequestCheck, Corrected, Filing, IssueState};
use ovenspring_core::output::{
    CheckResult, CorrectionOwner, Disposition, FindingDisposition, PrototypeOutput, Review,
    StepOutput, output_key,
};
use ovenspring_core::step::{Check, Document, Step};
use serde_json::{Value, json};

use crate::issues::{Change, IssueRecord, PriorRun, implementation_started};

/// An input entry: a value written in place, or a JSON handoff written to a file the entry names.
pub(crate) enum Entry {
    Text(String),
    Json(Value),
}

/// The findings key of the pull request comments the lead judges.
pub(crate) const COMMENTS: &str = "comments";

/// The output key of the executor's judgment of the test review's findings. A test review can
/// check the correction of the review round or of the pull request comments, so its judgment is
/// kept apart from the correction's, under `review-response`: the round's recheck, the quality run
/// after the correction and the comment replies read the correction's judgment after it.
pub(crate) const TEST_REVIEW_JUDGMENT: &str = "test-review-judgment";

/// The output key of the once-only check of a pull request comment correction that applied a
/// change a reviewer requested. Kept apart from the review round's `code-review`.
pub(crate) const COMMENTS_CHECK: &str = "comments-check";

/// The output key of the executor's judgment of what that check maintained. Kept apart from the
/// batch's judgment under `review-response`, which the comment replies, the quality run's scope
/// and the check's `prior_feedback` read.
pub(crate) const COMMENTS_CHECK_JUDGMENT: &str = "comments-check-judgment";

/// Whether the once-only check of the comment correction has been filed.
fn comments_checked(flow: &IssueState) -> bool {
    flow.change_request_check == Some(ChangeRequestCheck::Filed)
}

/// The output key a finished step's output is kept under, given the flow it finished in.
pub(crate) fn kept_under(flow: &IssueState, step: Step, unit: Option<usize>) -> String {
    match (step, flow.corrected()) {
        (Step::ReviewResponse, Some(Corrected::Check(Check::TestReview))) => {
            TEST_REVIEW_JUDGMENT.to_owned()
        }
        (Step::CodeReview, Some(Corrected::PrComments)) => COMMENTS_CHECK.to_owned(),
        (Step::ReviewResponse, Some(Corrected::PrComments)) if comments_checked(flow) => {
            COMMENTS_CHECK_JUDGMENT.to_owned()
        }
        _ => output_key(step, unit),
    }
}

/// The keys under which a check's source reports its findings.
pub(crate) const FINDING_KEYS: [&str; 4] = ["findings", "issues", "discrepancies", "qualityIssues"];

/// A check output's findings, when it reports new ones rather than a correction re-review.
pub(crate) fn findings_of(output: &Value) -> Option<Vec<Value>> {
    if output
        .get("prior_feedback_reconciliation")
        .and_then(Value::as_array)
        .is_some_and(|r| !r.is_empty())
    {
        return None;
    }
    FINDING_KEYS
        .iter()
        .find_map(|k| output.get(*k).and_then(Value::as_array))
        .filter(|f| !f.is_empty())
        .cloned()
}

fn text(v: impl Into<String>) -> Entry {
    Entry::Text(v.into())
}

/// The path an output or document is at, for an entry.
fn output(record: &IssueRecord, step: Step) -> Option<Entry> {
    record.outputs.get(step.as_str()).cloned().map(Entry::Text)
}

/// The prototype the owner approved: its HTML file and reference strength.
fn prototype(record: &IssueRecord) -> Option<PrototypeOutput> {
    match record.output(Step::Prototype) {
        Some(StepOutput::Prototype(p)) => Some(p),
        _ => None,
    }
}

fn document(record: &IssueRecord, step: Step) -> Option<String> {
    match record.output(step) {
        Some(StepOutput::Document(d)) => d
            .path
            .or_else(|| (!d.paths.is_empty()).then(|| d.paths.join(", "))),
        _ => None,
    }
}

/// The source the design and its reviews take the requirements from: the approved PRD, or the
/// requirements output with its convergence record.
fn requirement_context(record: &IssueRecord) -> Option<Entry> {
    if record.flow.documents.prd_approved {
        document(record, Step::Prd).map(text)
    } else {
        output(record, Step::Requirements)
    }
}

/// The step a check's findings are handed to: the author of the document it reviewed, or the
/// executor (the test review, the review round, the pull request's comments).
fn receiver(key: &str) -> Step {
    key.parse::<Step>()
        .ok()
        .and_then(Step::check)
        .and_then(Check::document)
        .map_or(Step::ReviewResponse, Document::step)
}

/// The output key of the receiver's judgment of the findings kept under `key`.
fn judgment_key(key: &str) -> String {
    if key == Step::TestReview.as_str() {
        TEST_REVIEW_JUDGMENT.to_owned()
    } else {
        receiver(key).to_string()
    }
}

/// The judgments `step` recorded, in its output kept under `key`, for the findings it was handed.
fn judgments(record: &IssueRecord, step: Step, key: &str) -> Vec<FindingDisposition> {
    match record.output_at(step, key) {
        Some(StepOutput::Document(d)) => d.dispositions,
        Some(StepOutput::Executor(e)) => e.dispositions,
        _ => vec![],
    }
}

/// The judgments of `key`'s findings by the step they were handed to.
fn dispositions_for(record: &IssueRecord, key: &str) -> Vec<FindingDisposition> {
    judgments(record, receiver(key), &judgment_key(key))
        .into_iter()
        .filter(|d| belongs_to(d, key))
        .collect()
}

/// Whether `d` judges a finding of the check kept under `key`. Code reviews of one round number
/// their findings alike, so a disposition that names its review belongs to that review alone.
fn belongs_to(d: &FindingDisposition, key: &str) -> bool {
    let review = Review::try_from(key.to_owned()).ok();
    review.is_none() || d.review.is_none() || d.review == review
}

/// The findings handed to `step` that it leaves without a disposition.
pub(crate) fn undisposed(
    record: &IssueRecord,
    step: Step,
    dispositions: &[FindingDisposition],
) -> Vec<String> {
    handed(record, step)
        .into_iter()
        .filter_map(|(key, f)| {
            let id = f.get("id").and_then(Value::as_str)?.to_owned();
            (!dispositions
                .iter()
                .any(|d| d.id == id && belongs_to(d, &key)))
            .then(|| format!("{key} {id}"))
        })
        .collect()
}

fn finding(record: &IssueRecord, key: &str, id: &str) -> Value {
    record
        .findings
        .get(key)
        .and_then(|f| {
            f.iter()
                .find(|x| x.get("id").and_then(Value::as_str) == Some(id))
        })
        .cloned()
        .unwrap_or_else(|| json!({"id": id}))
}

/// `prior_feedback` for a check that rechecks after a correction: one entry per judgment the
/// receiver of its findings recorded, the original finding carried in `evidence`.
fn prior_feedback(record: &IssueRecord, key: &str) -> Value {
    let outstanding = maintained_findings(record, key);
    // An exception can correct the document itself. Its output records the lead's
    // decision; an exception from an earlier round is unrelated to this correction.
    let correction = latest_exception(record).map_or_else(|| correction_ref(record), str::to_owned);
    let entries: Vec<Value> = dispositions_for(record, key)
        .iter()
        .filter_map(|d| {
            let original = match &outstanding {
                Some(findings) => findings
                    .iter()
                    .find(|f| f["id"].as_str() == Some(&d.id))?
                    .clone(),
                None => finding(record, key, &d.id),
            };
            Some(feedback_entry(d, &original, &correction))
        })
        .collect();
    if [Step::DesignVerify, Step::DesignSync]
        .iter()
        .any(|s| s.as_str() == key)
    {
        // A bounded verifier receives its previous complete result with the dispositions.
        return json!({
            "previous_result": record.outputs.get(key),
            "dispositions": entries,
            "correction": correction_ref(record),
        });
    }
    Value::Array(entries)
}

/// One `prior_feedback` entry: the receiver's judgment of a finding, with the finding and the
/// correction to check it against.
fn feedback_entry(d: &FindingDisposition, finding: &Value, correction: &str) -> Value {
    json!({
        "id": d.id,
        "disposition": d.disposition.as_str(),
        "reason": d.reason,
        "evidence": {
            "finding": finding,
            "correction": correction,
        },
    })
}

/// `prior_feedback` for the once-only check of a comment correction: one entry per comment the
/// batch's judgment applied that belongs to a person's Request changes review.
fn change_request_feedback(record: &IssueRecord, correction: &str) -> Value {
    let entries: Vec<Value> = dispositions_for(record, COMMENTS)
        .iter()
        .filter(|d| d.disposition == Disposition::Apply)
        .filter_map(|d| {
            let original = finding(record, COMMENTS, &d.id);
            original
                .get("change_request")
                .and_then(Value::as_str)
                .is_some()
                .then(|| feedback_entry(d, &original, correction))
        })
        .collect();
    Value::Array(entries)
}

/// The correction's diff, for a check that reviews only what the correction changed.
fn change_diff((before, after): &(String, String)) -> String {
    format!(
        "the correction's change: git diff {before} {after}, between the worktree trees recorded when the executor started and ended it"
    )
}

fn latest_exception(record: &IssueRecord) -> Option<&str> {
    let item = Path::new(record.last_item.as_ref()?);
    let exception = record.outputs.get(Step::Exception.as_str())?;
    (item.file_stem() == Path::new(exception).file_stem()).then_some(exception.as_str())
}

fn correction_ref(record: &IssueRecord) -> String {
    match &record.last_commit {
        Some(sha) => format!("the changes since commit {sha}"),
        None => "the changes in the worktree".into(),
    }
}

/// The checks whose findings `step` answers, by output key: the current correction's, or with no
/// correction open, the check of the document `step` writes that carries a maintained finding.
fn corrected_checks(record: &IssueRecord, step: Step) -> Vec<String> {
    let flow = &record.flow;
    match flow.corrected() {
        Some(Corrected::Round) => flow
            .round
            .findings
            .union(&flow.round.maintained)
            .map(|r| String::from(*r))
            .collect(),
        Some(Corrected::PrComments) if comments_checked(flow) => vec![COMMENTS_CHECK.to_owned()],
        Some(Corrected::PrComments) => vec![COMMENTS.to_owned()],
        Some(Corrected::Check(check)) => vec![check.step().to_string()],
        None => flow
            .carried_check(step)
            .map(|check| check.step().to_string())
            .into_iter()
            .collect(),
    }
}

/// The still-open applied findings when the last result was a reconciliation.
fn maintained_findings(record: &IssueRecord, key: &str) -> Option<Vec<Value>> {
    let maintained: Vec<Value> = record
        .raw_output(key)
        .and_then(|o| o.get("prior_feedback_reconciliation").cloned())
        .and_then(|r| r.as_array().cloned())
        .unwrap_or_default();
    if maintained.is_empty() {
        return None;
    }
    Some(
        maintained
            .into_iter()
            .filter(|m| m.get("status").and_then(Value::as_str) == Some("maintained"))
            .filter(|m| m.get("prior_disposition").and_then(Value::as_str) == Some("apply"))
            .map(|m| json!({"id": m.get("id"), "remaining": m.get("evidence")}))
            .collect(),
    )
}

/// The findings handed to `step`, which judges them, each as its check returned it, by output
/// key: a check's new findings, or the findings its correction re-review maintained with the
/// reconciliation entry. A round's findings name their review, since its code reviews number
/// their findings alike.
pub(crate) fn handed(record: &IssueRecord, step: Step) -> Vec<(String, Value)> {
    let round = record.flow.corrected() == Some(Corrected::Round);
    let mut out = Vec::new();
    for key in corrected_checks(record, step) {
        let found = maintained_findings(record, &key)
            .unwrap_or_else(|| record.findings.get(&key).cloned().unwrap_or_default());
        for mut f in found {
            if round && let Some(obj) = f.as_object_mut() {
                obj.insert("review".into(), json!(key));
            }
            out.push((key.clone(), f));
        }
    }
    out
}

/// The findings the executor applied in `review-response` and kept for `owner`, each as its check
/// returned it with the executor's judgment: the quality run's correction scope, or the Design
/// Doc's author's share of a round.
fn executor_applied(record: &IssueRecord, owner: CorrectionOwner) -> Value {
    let corrected = record.flow.corrected();
    let keys: Vec<String> = record.findings.keys().cloned().collect();
    let out: Vec<Value> = judgments(record, Step::ReviewResponse, Step::ReviewResponse.as_str())
        .into_iter()
        .filter(|d| d.disposition == Disposition::Apply)
        .filter(|d| d.owner.unwrap_or(CorrectionOwner::Executor) == owner)
        .map(|d| {
            let key = match (d.review, corrected) {
                (Some(review), _) => Some(String::from(review)),
                (None, Some(Corrected::PrComments)) => Some(COMMENTS.to_owned()),
                (None, Some(Corrected::Round)) => keys
                    .iter()
                    .find(|k| {
                        Review::try_from((*k).clone()).is_ok()
                            && record.findings.get(*k).is_some_and(|found| {
                                found
                                    .iter()
                                    .any(|f| f.get("id").and_then(Value::as_str) == Some(&d.id))
                            })
                    })
                    .cloned(),
                (None, Some(Corrected::Check(check))) => Some(check.step().to_string()),
                (None, None) => None,
            };
            let mut f = key.map_or_else(|| json!({"id": d.id}), |k| finding(record, &k, &d.id));
            if let Some(obj) = f.as_object_mut() {
                obj.insert(
                    "executor".into(),
                    json!({"disposition": "apply", "reason": d.reason}),
                );
            }
            f
        })
        .collect();
    Value::Array(out)
}

/// `correction_findings`: the findings `step` judges and corrects.
fn correction_findings(record: &IssueRecord, step: Step) -> Value {
    Value::Array(handed(record, step).into_iter().map(|(_, f)| f).collect())
}

/// The work an executor's scope is: the task file, or a small issue's direct scope.
fn executor_scope(
    record: &IssueRecord,
    filing: &Filing,
    issue: &str,
) -> Vec<(&'static str, Entry)> {
    if let Some(task) = filing.task.and_then(|t| record.flow.tasks.get(t)) {
        return vec![("task_file", text(task.path.clone()))];
    }
    // A plan with no task left: its work is in the worktree, governed by the recorded documents.
    if record.flow.tasks.is_empty() && document(record, Step::Design).is_some() {
        return vec![("governing_sources", governing_documents(record, issue))];
    }
    if record.flow.tasks.is_empty() {
        let mut v = vec![];
        if let Some(r) = output(record, Step::Requirements) {
            v.push(("direct_scope", r));
        }
        v.push(("governing_sources", text(issue.to_owned())));
        return v;
    }
    let mut sources: Vec<String> = document(record, Step::WorkPlan).into_iter().collect();
    sources.extend(record.flow.tasks.iter().map(|t| t.path.clone()));
    vec![("governing_sources", text(sources.join(", ")))]
}

/// `priorExecution`: the earlier runs a replacement plan is written from, once implementation
/// has started.
fn prior_execution(runs: &[PriorRun]) -> Option<Entry> {
    if !implementation_started(runs) {
        return None;
    }
    let mut t = String::from(
        "Implementation of this issue began under an earlier Work Plan; the worktree holds its \
         work, committed or not. Earlier runs, oldest first:",
    );
    for run in runs {
        let _ = write!(
            t,
            "\n{} {}: item {}, output {}",
            run.step,
            run.status.as_str(),
            run.item.display(),
            run.out
        );
    }
    Some(text(t))
}

/// The documents an implementation is reviewed against.
fn governing_documents(record: &IssueRecord, issue: &str) -> Entry {
    let docs: Vec<String> = [Step::Prd, Step::Design, Step::WorkPlan]
        .into_iter()
        .filter_map(|s| document(record, s))
        .collect();
    if docs.is_empty() {
        let mut v = vec![issue.to_owned()];
        v.extend(record.outputs.get(Step::Requirements.as_str()).cloned());
        return text(v.join(", "));
    }
    text(docs.join(", "))
}

/// What the input entries of one item are drawn from.
pub(crate) struct Ctx<'a> {
    pub record: &'a IssueRecord,
    pub filing: &'a Filing,
    /// The issue as written (its source file).
    pub issue: &'a str,
    pub base: &'a str,
    pub worktree: &'a Path,
    /// The issue's ended build and review runs, oldest first (given to `work-plan`).
    pub prior_runs: &'a [PriorRun],
}

type Entries = Vec<(&'static str, Option<Entry>)>;

impl Ctx<'_> {
    fn mode(&self) -> Entry {
        text(if document(self.record, self.filing.step).is_some() {
            "update"
        } else {
            "create"
        })
    }

    fn author_findings(&self) -> Option<Entry> {
        let r = self.record;
        let step = self.filing.step;
        (r.flow.correcting() || r.flow.carried_check(step).is_some()).then(|| {
            Entry::Json(if r.flow.corrected() == Some(Corrected::Round) {
                executor_applied(r, CorrectionOwner::Author)
            } else {
                correction_findings(r, step)
            })
        })
    }

    /// document-reviewer's entries.
    fn review(&self, doc_type: &str, step: Step) -> Entries {
        let r = self.record;
        vec![
            ("doc_type", Some(text(doc_type))),
            ("target", document(r, step).map(text)),
            ("requirements_verbatim", Some(text(self.issue))),
            ("requirement_context", requirement_context(r)),
            ("codebase_analysis", output(r, Step::CodebaseAnalysis)),
            ("ui_analysis", output(r, Step::UiAnalysis)),
            // A replacement plan's review checks its `Already Satisfied` evidence and its tasks
            // against the same earlier runs the plan was written from.
            ("priorExecution", prior_execution(self.prior_runs)),
        ]
    }

    fn author(&self, written: Document) -> Entries {
        let r = self.record;
        let step = written.step();
        match written {
            Document::Prd => vec![
                ("Operation Mode", Some(self.mode())),
                (
                    "Requirements Analysis Results",
                    output(r, Step::Requirements),
                ),
                ("Convergence Result", output(r, Step::Requirements)),
                ("Existing PRD", document(r, Step::Prd).map(text)),
                ("correction_findings", self.author_findings()),
            ],
            Document::UiSpec => vec![
                ("requirement_context", requirement_context(r)),
                ("ui_analysis", output(r, Step::UiAnalysis)),
                ("codebase_analysis", output(r, Step::CodebaseAnalysis)),
                ("prototype_path", prototype(r).map(|p| text(p.path))),
                (
                    "prototype_reference_strength",
                    prototype(r).map(|p| text(p.reference_strength.as_str())),
                ),
                ("correction_findings", self.author_findings()),
            ],
            Document::Adr | Document::Design => vec![
                ("Operation Mode", Some(self.mode())),
                ("requirement_context", requirement_context(r)),
                (
                    "structural_scale",
                    r.flow.scale.map(|s| text(format!("{s:?}"))),
                ),
                ("codebase_analysis", output(r, Step::CodebaseAnalysis)),
                (
                    "decision_points",
                    (step == Step::Adr)
                        .then(|| output(r, Step::ScopeCheck))
                        .flatten(),
                ),
                (
                    "ui_spec",
                    (step == Step::Design)
                        .then(|| document(r, Step::UiSpec))
                        .flatten()
                        .map(text),
                ),
                (
                    "ui_analysis",
                    (step == Step::Design)
                        .then(|| output(r, Step::UiAnalysis))
                        .flatten(),
                ),
                (
                    "adr_paths",
                    (step == Step::Design)
                        .then(|| document(r, Step::Adr))
                        .flatten()
                        .map(text),
                ),
                ("existing_document", document(r, step).map(text)),
                ("correction_findings", self.author_findings()),
            ],
            Document::WorkPlan => vec![
                ("mode", Some(self.mode())),
                ("designDoc", document(r, Step::Design).map(text)),
                ("uiSpec", document(r, Step::UiSpec).map(text)),
                ("prd", document(r, Step::Prd).map(text)),
                ("adr", document(r, Step::Adr).map(text)),
                ("testSkeletons", output(r, Step::TestDesign)),
                ("priorExecution", prior_execution(self.prior_runs)),
                ("correction_findings", self.author_findings()),
            ],
        }
    }

    /// task-executor's and quality-fixer's entries.
    fn executor(&self) -> Entries {
        let r = self.record;
        let step = self.filing.step;
        let mut v: Entries = executor_scope(r, self.filing, self.issue)
            .into_iter()
            .map(|(k, e)| (k, Some(e)))
            .collect();
        let stubs = matches!(r.output(Step::Quality), Some(StepOutput::Quality(q))
            if q.status == ovenspring_core::output::QualityStatus::StubDetected);
        if step == Step::Implement && stubs {
            v.push(("incompleteImplementations", output(r, Step::Quality)));
        }
        if let Some(refusal) = &r.refusal
            && step == Step::Quality
            && r.flow.refused.is_some()
        {
            // What the repository's checks reported when they refused the commit or push.
            v.push((
                "correction_findings",
                Some(Entry::Json(json!([{
                    "id": "refused",
                    "source": "the repository's git hooks or remote",
                    "description": refusal,
                }]))),
            ));
        } else if step == Step::ReviewResponse {
            v.push((
                "correction_findings",
                Some(Entry::Json(correction_findings(r, step))),
            ));
        } else if step == Step::Quality && r.flow.correction.is_some() {
            v.push((
                "correction_findings",
                Some(Entry::Json(executor_applied(r, CorrectionOwner::Executor))),
            ));
        }
        v
    }

    /// code-reviewer's and security-reviewer's entries: a large change's unit, or the whole change.
    fn code_review(&self) -> Entries {
        let r = self.record;
        let mut v: Entries = vec![(
            "governingDocuments",
            Some(governing_documents(r, self.issue)),
        )];
        if self.filing.step == Step::CodeReview && r.flow.corrected() == Some(Corrected::PrComments)
        {
            // The once-only check of a comment correction reviews only the correction. Without
            // its recorded trees the entry is left out and the daemon fails the check whatever it
            // reports: the worktree cannot tell the executor's changes from others.
            let diff = self.correction_trees().map(|trees| change_diff(&trees));
            let feedback = change_request_feedback(r, diff.as_deref().unwrap_or_default());
            v.push(("implementationFiles", diff.map(text)));
            v.push(("prior_feedback", Some(Entry::Json(feedback))));
            return v;
        }
        let unit = self
            .filing
            .unit
            .filter(|_| r.units.len() > 1)
            .and_then(|u| r.units.get(u.saturating_sub(1)));
        let Some(tasks) = unit else {
            v.push((
                "implementationFiles",
                Some(text(format!("the change from origin/{}", self.base))),
            ));
            return v;
        };
        let changed = r.task_files(self.worktree);
        let mut files = std::collections::BTreeSet::new();
        let mut scope: Vec<String> = document(r, Step::WorkPlan).into_iter().collect();
        for t in tasks {
            scope.extend(r.flow.tasks.get(*t).map(|x| x.path.clone()));
            files.extend(changed.get(t).into_iter().flatten().cloned());
        }
        v.push(("Work Plan and task scope", Some(text(scope.join(", ")))));
        v.push((
            "implementationFiles",
            Some(text(files.into_iter().collect::<Vec<_>>().join(", "))),
        ));
        v
    }

    /// integration-test-reviewer's entries.
    fn test_review(&self) -> Entries {
        let r = self.record;
        let (base, head, changed) = match self.correction_trees() {
            Some((before, after)) => {
                let changed = changed_between(self.worktree, &before, &after);
                (before, Some(after), changed)
            }
            None => (self.fallback_base(), None, vec![]),
        };
        vec![
            (
                "changedFiles",
                (!changed.is_empty()).then(|| text(changed.join(", "))),
            ),
            ("diffBase", Some(text(base))),
            ("diffHead", head.map(text)),
            (
                "taskFile",
                self.filing
                    .task
                    .and_then(|t| r.flow.tasks.get(t))
                    .map(|t| text(t.path.clone())),
            ),
            ("skeletonFiles", output(r, Step::TestDesign)),
        ]
    }

    fn fallback_base(&self) -> String {
        fallback_base(self.record, self.base)
    }

    fn correction_trees(&self) -> Option<(String, String)> {
        correction_trees(self.record, self.base)
    }

    /// Use the previous judgment of this subject even when routing the correction restarted a stage.
    fn review_scope(&self, v: &mut Entries) {
        let step = self.filing.step;
        let r = self.record;
        // A first review has a new subject: a task, or the change as built. An earlier output kept
        // under the same key judged earlier work.
        if r.flow.first_review(step) {
            return;
        }
        if step == Step::CodeReview && r.flow.corrected() == Some(Corrected::PrComments) {
            return; // The comment correction's check is given its feedback by `code_review`.
        }
        let key = output_key(step, self.filing.unit);
        let Some(previous) = r.outputs.get(&key) else {
            return;
        };
        let result = r
            .raw_output(&key)
            .and_then(|raw| StepOutput::parse(step, raw).ok())
            .and_then(|out| out.check_result());
        match result {
            Some(CheckResult::Findings | CheckResult::MaintainedApply) => {
                let feedback = prior_feedback(r, &key);
                if !feedback.as_array().is_some_and(Vec::is_empty) {
                    v.push(("prior_feedback", Some(Entry::Json(feedback))));
                    return;
                }
            }
            Some(CheckResult::Clear) => {}
            Some(CheckResult::Blocked) | None => return,
        }
        v.push(("previous_review", Some(text(previous))));
        v.push(("change_to_review", r.last_item.clone().map(text)));
        if let Some(review) = Review::of(step, self.filing.unit)
            && let Some(StepOutput::RerunCheck(decision)) = r.output(Step::RerunCheck)
            && let Some(affected) = decision.rerun.iter().find(|entry| entry.review == review)
            && r.last_item.as_ref().and_then(|p| Path::new(p).file_stem())
                == r.outputs
                    .get(Step::RerunCheck.as_str())
                    .and_then(|p| Path::new(p).file_stem())
        {
            v.push((
                "affected_files",
                Some(Entry::Json(json!(affected.implementation_files))),
            ));
        }
    }

    /// The input entries of the item's step, in its source's terms. Steps that are the
    /// orchestrator's or the factory's own take their sources from the item's references instead.
    pub(crate) fn inputs(&self) -> Vec<(&'static str, Entry)> {
        let r = self.record;
        let mut v: Entries = match self.filing.step {
            Step::Prd | Step::UiSpec | Step::Adr | Step::Design | Step::WorkPlan => self
                .filing
                .step
                .document()
                .map_or_else(Vec::new, |written| self.author(written)),
            Step::PrdReview => self.review("PRD", Step::Prd),
            Step::UiSpecReview => self.review("UISpec", Step::UiSpec),
            Step::AdrReview => self.review("ADRBatch", Step::Adr),
            Step::PlanReview => self.review("WorkPlan", Step::WorkPlan),
            Step::DesignReview => self.review("DesignDoc", Step::Design),
            Step::CodebaseAnalysis | Step::UiAnalysis => vec![
                (
                    "prd_path",
                    r.flow
                        .documents
                        .prd_approved
                        .then(|| document(r, Step::Prd))
                        .flatten()
                        .map(text),
                ),
                (
                    "requirements",
                    (!r.flow.documents.prd_approved)
                        .then(|| output(r, Step::Requirements))
                        .flatten(),
                ),
                (
                    "prototype_path",
                    (self.filing.step == Step::UiAnalysis)
                        .then(|| prototype(r).map(|p| text(p.path)))
                        .flatten(),
                ),
            ],
            Step::DesignVerify => vec![
                ("doc_type", Some(text("design-doc"))),
                ("document_path", document(r, Step::Design).map(text)),
            ],
            Step::DesignSync => vec![("source_design", document(r, Step::Design).map(text))],
            Step::TestDesign => vec![
                ("design_docs", document(r, Step::Design).map(text)),
                ("ui_spec", document(r, Step::UiSpec).map(text)),
                ("requirement_context", requirement_context(r)),
            ],
            Step::Decompose => vec![("Work Plan", document(r, Step::WorkPlan).map(text))],
            Step::Implement | Step::ReviewResponse | Step::Quality => self.executor(),
            Step::TestReview => self.test_review(),
            Step::CodeReview | Step::SecurityReview => self.code_review(),
            Step::FixCi | Step::MergeBase => {
                vec![(
                    "governingDocuments",
                    Some(governing_documents(r, self.issue)),
                )]
            }
            // The orchestrator's and the factory's own steps take their sources from the item's
            // references.
            Step::Requirements
            | Step::ScopeCheck
            | Step::Prototype
            | Step::RerunCheck
            | Step::Exception
            | Step::SprintPlan
            | Step::Facts
            | Step::SprintReview
            | Step::AgreementsCheck
            | Step::Conversation
            | Step::RunCommands => vec![],
        };
        if self.filing.step.is_check() {
            self.review_scope(&mut v);
        } else if self.filing.step.document().is_some()
            && let Some(decision) = latest_exception(r)
        {
            v.push(("lead_decision", Some(text(decision))));
        }
        v.into_iter()
            .filter_map(|(k, e)| e.map(|e| (k, e)))
            .collect()
    }
}

/// Where a change an earlier version launched is taken to start: the last commit, or the base.
fn fallback_base(record: &IssueRecord, base: &str) -> String {
    record
        .last_commit
        .clone()
        .unwrap_or_else(|| format!("origin/{base}"))
}

/// The trees the executor's latest change started and ended at (see `recorded_change`).
pub(crate) fn correction_trees(record: &IssueRecord, base: &str) -> Option<(String, String)> {
    recorded_change(record, &fallback_base(record, base))
}

/// The trees a test review compares: the recorded change's start and end, or, for a change an
/// earlier version launched, the last two recorded trees (`fallback` before the only one). A
/// change still open, or one whose start or end could not be recorded, gives none: the recorded
/// trees would describe an earlier executor's work.
fn recorded_change(record: &IssueRecord, fallback: &str) -> Option<(String, String)> {
    match &record.change {
        Some(Change::Ended { trees }) => trees.clone(),
        Some(Change::Open { .. }) => None,
        None => match record.trees.as_slice() {
            [.., (_, before), (_, after)] => Some((before.clone(), after.clone())),
            [(_, after)] => Some((fallback.to_owned(), after.clone())),
            [] => None,
        },
    }
}

/// The paths that differ between two trees.
fn changed_between(worktree: &Path, before: &str, after: &str) -> Vec<String> {
    crate::worktree::git(
        worktree,
        &["diff-tree", "-r", "-z", "--name-only", before, after],
    )
    .unwrap_or_default()
    .split('\0')
    .filter(|f| !f.is_empty())
    .map(String::from)
    .collect()
}

#[cfg(test)]
mod tests {
    use ovenspring_core::flow::{Correction, Round};
    use ovenspring_core::output::Review;
    use serde_json::json;

    use ovenspring_core::config::Role;
    use ovenspring_core::flow::Filing;
    use ovenspring_core::step::Step;

    use super::{Ctx, Entry, handed, recorded_change};
    use crate::issues::{Change, IssueRecord};

    /// A round's findings as `review-response` receives them: one entry per finding of each
    /// review, an ID two reviews both use counted for each, and an applied finding a re-review
    /// maintained handed again as still open.
    #[test]
    fn a_round_hands_each_reviews_findings_and_each_maintained_applied_finding() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("security-review.json");
        std::fs::write(
            &output,
            json!({"status": "pass", "findings": [], "prior_feedback_reconciliation": [
                {"id": "F009", "prior_disposition": "apply", "status": "maintained", "evidence": "still open"},
                {"id": "F010", "prior_disposition": "apply", "status": "resolved", "evidence": "fixed"},
                {"id": "F011", "prior_disposition": "decline", "status": "maintained", "evidence": "e"}
            ]})
            .to_string(),
        )
        .unwrap();
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        record.flow.correction = Some(Correction::Round);
        record.flow.round.findings = [
            Review::CodeReview { unit: 1 },
            Review::CodeReview { unit: 2 },
        ]
        .into();
        record.flow.round.maintained = [Review::SecurityReview].into();
        record.findings.insert(
            "code-review/1".into(),
            vec![json!({"id": "F001"}), json!({"id": "F002"})],
        );
        record
            .findings
            .insert("code-review/2".into(), vec![json!({"id": "F001"})]);
        record
            .outputs
            .insert("security-review".into(), output.display().to_string());

        let handed: Vec<(String, String)> = handed(&record, Step::ReviewResponse)
            .into_iter()
            .map(|(key, f)| (key, f["id"].as_str().unwrap().to_owned()))
            .collect();
        assert_eq!(
            handed,
            [
                ("code-review/1", "F001"),
                ("code-review/1", "F002"),
                ("code-review/2", "F001"),
                ("security-review", "F009"),
            ]
            .map(|(k, id)| (k.to_owned(), id.to_owned()))
        );
    }

    // Behavior: an earlier task's trees are recorded; the next executor's change is still open,
    //     or ended with its start or end unrecorded -> its test review is given no trees, not the
    //     earlier task's. A record without a change (launched by an earlier version) falls back to
    //     the last two trees.
    #[test]
    fn only_a_change_ended_with_both_trees_gives_trees_and_a_record_without_one_falls_back() {
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        record.trees = vec![(Some(0), "t0".into()), (Some(0), "t1".into())];
        assert_eq!(
            recorded_change(&record, "base"),
            Some(("t0".to_owned(), "t1".to_owned()))
        );

        for unrecorded in [
            Change::Open {
                before: Some("t1".into()),
            },
            Change::Open { before: None },
            Change::Ended { trees: None },
        ] {
            record.change = Some(unrecorded);
            assert_eq!(recorded_change(&record, "base"), None);
        }

        record.change = Some(Change::Ended {
            trees: Some(("t1".into(), "t2".into())),
        });
        assert_eq!(
            recorded_change(&record, "base"),
            Some(("t1".to_owned(), "t2".to_owned()))
        );
    }

    // AC: GH-41 (replacement-work-plan design AC-5): a round's first code review reviews the
    //     change as built, even when its output key holds an earlier round's findings and their
    //     dispositions; a recheck of that round still receives them.
    #[test]
    fn a_rounds_first_code_review_is_initial_and_its_recheck_gets_the_dispositions() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, value: serde_json::Value| {
            let path = dir.path().join(name);
            std::fs::write(&path, value.to_string()).unwrap();
            path.display().to_string()
        };
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        let review = write(
            "code-review.json",
            json!({"verdict": "needs-improvement",
                   "findings": [{"id": "F001", "location": "a.ts:1"}]}),
        );
        let response = write(
            "review-response.json",
            json!({"status": "completed", "taskName": "t", "changeSummary": "Escape commas",
                   "requiresTestReview": false,
                   "dispositions": [{"id": "F001", "disposition": "apply", "reason": "a.ts:1 breaks AC-1",
                                     "review": "code-review/1"}]}),
        );
        record.outputs.insert("code-review/1".into(), review);
        record.outputs.insert("review-response".into(), response);
        record
            .findings
            .insert("code-review/1".into(), vec![json!({"id": "F001"})]);
        // The build's first run of its round, then its recheck after a correction.
        let inputs = |record: &IssueRecord| {
            let filing = Filing {
                step: Step::CodeReview,
                role: Role::Reviewer,
                round: Some(record.flow.round.number),
                unit: Some(1),
                task: None,
            };
            Ctx {
                record,
                filing: &filing,
                issue: "issues/ACME-1.md",
                base: "main",
                worktree: dir.path(),
                prior_runs: &[],
            }
            .inputs()
        };

        record.flow.round.number = 1;
        let first: Vec<&str> = inputs(&record)
            .into_iter()
            .map(|(field, _)| field)
            .collect();
        assert_eq!(first, ["governingDocuments", "implementationFiles"]);

        record.flow.round.number = 2;
        let feedback = inputs(&record)
            .into_iter()
            .find_map(|(field, entry)| match (field, entry) {
                ("prior_feedback", Entry::Json(v)) => Some(v),
                _ => None,
            })
            .expect("a recheck receives prior_feedback");
        assert_eq!(feedback[0]["id"], "F001");
        assert_eq!(feedback[0]["disposition"], "apply");
    }

    // AC: GH-87 Maintained-twice stop "When the round's re-review maintains applied finding A
    //     once and the work is sent back …" and "When that reconciliation resolves A …": after a
    //     rebuild, the round's carried reconciliation receives A with the executor's disposition,
    //     and the full round that follows reviews the rebuilt change without it, whatever round
    //     number either carries.
    #[test]
    fn a_rebuilt_changes_carried_reconciliation_gets_the_dispositions_and_its_full_round_none() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, value: serde_json::Value| {
            let path = dir.path().join(name);
            std::fs::write(&path, value.to_string()).unwrap();
            path.display().to_string()
        };
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        // The run that maintained F001 before the send-back, and the executor's last judgment.
        let review = write(
            "code-review.json",
            json!({"verdict": "pass", "findings": [], "limitations": [],
                   "prior_feedback_reconciliation": [{"id": "F001", "prior_disposition": "apply",
                                                      "status": "maintained", "evidence": "e"}]}),
        );
        let response = write(
            "review-response.json",
            json!({"status": "completed", "taskName": "t", "changeSummary": "Escape commas",
                   "requiresTestReview": false,
                   "dispositions": [{"id": "F001", "disposition": "apply", "reason": "a.ts:1 breaks AC-1",
                                     "review": "code-review/1"}]}),
        );
        record.outputs.insert("code-review/1".into(), review);
        record.outputs.insert("review-response".into(), response);
        record
            .findings
            .insert("code-review/1".into(), vec![json!({"id": "F001"})]);
        record.flow.correction = Some(Correction::Round);
        let inputs = |record: &IssueRecord, round: u32| {
            let filing = Filing {
                step: Step::CodeReview,
                role: Role::Reviewer,
                round: Some(round),
                unit: Some(1),
                task: None,
            };
            Ctx {
                record,
                filing: &filing,
                issue: "issues/ACME-1.md",
                base: "main",
                worktree: dir.path(),
                prior_runs: &[],
            }
            .inputs()
        };

        record.flow.round = Round {
            reconciling: true,
            ..Round::default()
        };
        assert!(!record.flow.first_review(Step::CodeReview));
        let feedback = inputs(&record, 3)
            .into_iter()
            .find_map(|(field, entry)| match (field, entry) {
                ("prior_feedback", Entry::Json(v)) => Some(v),
                _ => None,
            })
            .expect("the carried reconciliation receives prior_feedback");
        assert_eq!(feedback.as_array().map(Vec::len), Some(1));
        assert_eq!(feedback[0]["id"], "F001");
        assert_eq!(feedback[0]["disposition"], "apply");
        assert_eq!(feedback[0]["reason"], "a.ts:1 breaks AC-1");

        record.flow.round = Round {
            number: 1,
            ..Round::default()
        };
        assert!(record.flow.first_review(Step::CodeReview));
        let full: Vec<&str> = inputs(&record, 4)
            .into_iter()
            .map(|(field, _)| field)
            .collect();
        assert_eq!(full, ["governingDocuments", "implementationFiles"]);
    }

    // AC: GH-87 Maintained-twice stop "When a small issue's test review maintains applied finding
    //     A once and the owner revises the implementation …": the test review's carried
    //     reconciliation receives A with the executor's judgment kept apart under
    //     `test-review-judgment`, and the full review that follows it receives none.
    #[test]
    fn a_test_reviews_carried_reconciliation_gets_the_executors_judgment_and_its_full_review_none()
    {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, value: serde_json::Value| {
            let path = dir.path().join(name);
            std::fs::write(&path, value.to_string()).unwrap();
            path.display().to_string()
        };
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        // The recheck that maintained T001 before the owner's revision, and the executor's last
        // judgment of it; the rerun implementation wrote neither.
        let review = write(
            "test-review.json",
            json!({"status": "pass", "testFiles": [], "reviewBasis": "skeleton",
                   "prior_feedback_reconciliation": [{"id": "T001", "prior_disposition": "apply",
                                                      "status": "maintained", "evidence": "e"}]}),
        );
        let judgment = write(
            "test-review-judgment.json",
            json!({"status": "completed", "taskName": "t", "changeSummary": "Assert the CSV header",
                   "requiresTestReview": false,
                   "dispositions": [{"id": "T001", "disposition": "apply",
                                     "reason": "the test never reads the header"}]}),
        );
        record.outputs.insert("test-review".into(), review);
        record
            .outputs
            .insert("test-review-judgment".into(), judgment);
        record
            .findings
            .insert("test-review".into(), vec![json!({"id": "T001"})]);
        record.flow.check = Some(ovenspring_core::step::Check::TestReview);
        record.flow.review_round = 1;
        let inputs = |record: &IssueRecord, round: u32| {
            let filing = Filing {
                step: Step::TestReview,
                role: Role::Reviewer,
                round: Some(round),
                unit: None,
                task: None,
            };
            Ctx {
                record,
                filing: &filing,
                issue: "issues/ACME-1.md",
                base: "main",
                worktree: dir.path(),
                prior_runs: &[],
            }
            .inputs()
        };

        record.flow.test_review_carried = true;
        let feedback = inputs(&record, 3)
            .into_iter()
            .find_map(|(field, entry)| match (field, entry) {
                ("prior_feedback", Entry::Json(v)) => Some(v),
                _ => None,
            })
            .expect("the carried reconciliation receives prior_feedback");
        assert_eq!(feedback.as_array().map(Vec::len), Some(1));
        assert_eq!(feedback[0]["id"], "T001");
        assert_eq!(feedback[0]["disposition"], "apply");
        assert_eq!(feedback[0]["reason"], "the test never reads the header");

        record.flow.test_review_carried = false;
        let full: Vec<&str> = inputs(&record, 4)
            .into_iter()
            .map(|(field, _)| field)
            .collect();
        assert!(
            !full
                .iter()
                .any(|f| ["prior_feedback", "previous_review", "change_to_review"].contains(f)),
            "the full review is handed an earlier judgment: {full:?}"
        );
    }
}
