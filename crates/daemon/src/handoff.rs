//! What each issue step receives: the input entries its source agent declares, as `field: value`
//! lines extracted mechanically from the records, and the review handoffs the sources define:
//! `prior_feedback` for a check that rechecks, `correction_findings` for the author or executor
//! that judges and corrects.

use std::fmt::Write as _;
use std::path::Path;

use ovenspring_core::flow::{Corrected, Filing, IssueState, Stage};
use ovenspring_core::output::{
    CheckResult, CorrectionOwner, Disposition, FindingDisposition, Review, StepOutput, output_key,
};
use ovenspring_core::step::{Check, Document, Step};
use serde_json::{Value, json};

use crate::history::prototype_path;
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

/// The distinct work performed within a pull request comment correction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommentCorrectionPurpose {
    /// Judge the new comment batch and apply or decline its findings.
    BatchJudgment,
    /// Check the correction of the applied findings from a person's change request.
    ChangeRequestCheck,
    /// Complete what that check found incomplete.
    ChangeRequestResponse,
}

/// The purpose derived from the saved flow state and its current step.
pub(crate) fn comment_correction_purpose(
    flow: &IssueState,
    step: Step,
) -> Option<CommentCorrectionPurpose> {
    if !matches!(&flow.stage, Stage::Running { step: current } if *current == step)
        || flow.corrected() != Some(Corrected::PrComments)
    {
        return None;
    }
    let check_filed = flow.change_request_check_filed();
    if step == Step::ReviewResponse {
        Some(if check_filed {
            CommentCorrectionPurpose::ChangeRequestResponse
        } else {
            CommentCorrectionPurpose::BatchJudgment
        })
    } else if step == Step::CodeReview && check_filed {
        Some(CommentCorrectionPurpose::ChangeRequestCheck)
    } else {
        None
    }
}

/// The output key a finished step's output is kept under, given the flow it finished in.
pub(crate) fn kept_under(flow: &IssueState, step: Step, unit: Option<usize>) -> String {
    if (step, flow.corrected())
        == (
            Step::ReviewResponse,
            Some(Corrected::Check(Check::TestReview)),
        )
    {
        return TEST_REVIEW_JUDGMENT.to_owned();
    }
    match comment_correction_purpose(flow, step) {
        Some(CommentCorrectionPurpose::ChangeRequestCheck) => COMMENTS_CHECK.to_owned(),
        Some(CommentCorrectionPurpose::ChangeRequestResponse) => COMMENTS_CHECK_JUDGMENT.to_owned(),
        Some(CommentCorrectionPurpose::BatchJudgment) | None => output_key(step, unit),
    }
}

/// The keys under which a check's source reports its findings.
pub(crate) const FINDING_KEYS: [&str; 4] = ["findings", "issues", "discrepancies", "qualityIssues"];

/// Whether a check output is a correction re-review: one that reconciles the judgments of its
/// earlier findings rather than reporting new ones.
pub(crate) fn is_recheck(output: &Value) -> bool {
    output
        .get("prior_feedback_reconciliation")
        .and_then(Value::as_array)
        .is_some_and(|r| !r.is_empty())
}

/// A check output's findings, when it reports new ones rather than a correction re-review.
pub(crate) fn findings_of(output: &Value) -> Option<Vec<Value>> {
    if is_recheck(output) {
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

/// The documents a step's output reports, comma-separated.
fn document(record: &IssueRecord, step: Step) -> Option<String> {
    let documents = if step == Step::Prd {
        record.prd_paths(step)
    } else if let Some(StepOutput::Document(d)) = record.output(step) {
        d.path.map_or(d.paths, |path| vec![path])
    } else {
        return None;
    };
    (!documents.is_empty()).then(|| documents.join(", "))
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
pub(crate) fn receiver(key: &str) -> Step {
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
    record
        .output_at(step, key)
        .map(|o| o.dispositions().to_vec())
        .unwrap_or_default()
}

/// The judgments of `key`'s findings by the step they were handed to.
fn dispositions_for(record: &IssueRecord, key: &str) -> Vec<FindingDisposition> {
    judgments(record, receiver(key), &judgment_key(key))
        .into_iter()
        .filter(|d| belongs_to(record, d, key))
        .collect()
}

/// Whether `d` judges a finding of the check kept under `key`.
fn belongs_to(record: &IssueRecord, d: &FindingDisposition, key: &str) -> bool {
    Review::try_from(key.to_owned()).map_or(true, |review| issuer(record, d) == Some(review))
}

/// Legacy judgments omit the review. An ID shared by several reviews is ambiguous.
fn issuer(record: &IssueRecord, d: &FindingDisposition) -> Option<Review> {
    if d.review.is_some() {
        return d.review;
    }
    let mut raised = record.findings.iter().filter_map(|(key, found)| {
        let review = Review::try_from(key.clone()).ok()?;
        found
            .iter()
            .any(|f| f.get("id").and_then(Value::as_str) == Some(&d.id))
            .then_some(review)
    });
    let first = raised.next()?;
    raised.all(|r| r == first).then_some(first)
}

/// Returns source keys in disposition order. Round findings require a review and ID;
/// outside a round, extra dispositions have no source.
pub(crate) fn answered(
    record: &IssueRecord,
    dispositions: &[FindingDisposition],
) -> Result<Vec<Option<String>>, Vec<String>> {
    let round = record.flow.corrected() == Some(Corrected::Round);
    let handed: Vec<(String, String)> = handed(record)
        .into_iter()
        .filter_map(|(key, f)| Some((key, f.get("id")?.as_str()?.to_owned())))
        .collect();
    let answers = |(key, id): &(String, String), d: &FindingDisposition| {
        d.id == *id && Review::try_from(key.clone()).map_or(true, |r| d.review == Some(r))
    };
    let mut problems: Vec<String> = handed
        .iter()
        .filter_map(
            |finding| match dispositions.iter().filter(|d| answers(finding, d)).count() {
                1 => None,
                0 => Some(format!("no disposition for {} {}", finding.0, finding.1)),
                _ => Some(format!(
                    "several dispositions for {} {}",
                    finding.0, finding.1
                )),
            },
        )
        .collect();
    let keys: Vec<Option<String>> = dispositions
        .iter()
        .map(|d| {
            handed
                .iter()
                .find(|finding| answers(finding, d))
                .map(|(key, _)| key.clone())
        })
        .collect();
    problems.extend(
        dispositions
            .iter()
            .zip(&keys)
            .filter(|(_, key)| round && key.is_none())
            .map(|(d, _)| match d.review {
                Some(review) => format!("no finding {} {} was handed", String::from(review), d.id),
                None => format!("no finding {} was handed", d.id),
            }),
    );
    if problems.is_empty() {
        Ok(keys)
    } else {
        Err(problems)
    }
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
fn prior_feedback(record: &IssueRecord, key: &str, base: &str) -> Value {
    let outstanding = maintained_findings(record, key);
    // An exception can correct the document itself. Its output records the lead's
    // decision; an exception from an earlier round is unrelated to this correction.
    let correction = if let Some(decision) = latest_exception(record) {
        decision.to_owned()
    } else if Review::try_from(key.to_owned()).is_ok() {
        // Quality has already committed the correction. A diff from last_commit would be empty.
        match correction_trees(record, base) {
            Some(trees) => change_diff(&trees),
            None => "Correction trees unavailable. Judge the finding against the current implementation.".into(),
        }
    } else {
        correction_ref(record)
    };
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

/// The checks whose findings the current correction answers, by output key.
fn corrected_checks(record: &IssueRecord) -> Vec<String> {
    let flow = &record.flow;
    match flow.corrected() {
        Some(Corrected::Round) => flow
            .round
            .findings
            .union(&flow.round.maintained)
            .map(|r| String::from(*r))
            .collect(),
        Some(Corrected::PrComments) if flow.change_request_check_filed() => {
            vec![COMMENTS_CHECK.to_owned()]
        }
        Some(Corrected::PrComments) => vec![COMMENTS.to_owned()],
        Some(Corrected::Check(check)) => vec![check.step().to_string()],
        None => vec![],
    }
}

/// The still-open applied findings when the last result was a reconciliation.
fn maintained_findings(record: &IssueRecord, key: &str) -> Option<Vec<Value>> {
    let output = record.raw_output(key)?;
    is_recheck(&output).then(|| {
        let code_review = matches!(
            Review::try_from(key.to_owned()),
            Ok(Review::CodeReview { .. })
        );
        maintained(&output)
            .map(|m| {
                let id = m["id"].as_str().unwrap_or_default();
                if code_review && let Value::Object(mut fields) = finding(record, key, id) {
                    fields.insert("remaining".into(), m["evidence"].clone());
                    return Value::Object(fields);
                }
                json!({"id": id, "remaining": m.get("evidence")})
            })
            .collect()
    })
}

/// A re-review's reconciliation entries for the applied findings it maintained: the findings
/// handed back for judgment.
pub(crate) fn maintained(output: &Value) -> impl Iterator<Item = &Value> {
    output
        .get("prior_feedback_reconciliation")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|m| m.get("status").and_then(Value::as_str) == Some("maintained"))
        .filter(|m| m.get("prior_disposition").and_then(Value::as_str) == Some("apply"))
}

/// The findings handed to the step that judges them, each as its check returned it, by output
/// key: a check's new findings, or the findings its correction re-review maintained with the
/// reconciliation entry. A round's findings name their review, since its code reviews number
/// their findings alike.
pub(crate) fn handed(record: &IssueRecord) -> Vec<(String, Value)> {
    let round = record.flow.corrected() == Some(Corrected::Round);
    let mut out = Vec::new();
    for key in corrected_checks(record) {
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
    let out: Vec<Value> = judgments(record, Step::ReviewResponse, Step::ReviewResponse.as_str())
        .into_iter()
        .filter(|d| d.disposition == Disposition::Apply)
        .filter(|d| d.owner.unwrap_or(CorrectionOwner::Executor) == owner)
        .map(|d| {
            let review = if corrected == Some(Corrected::Round) {
                issuer(record, &d)
            } else {
                d.review
            }
            .map(String::from);
            let key = match (&review, corrected) {
                (Some(review), _) => Some(review.clone()),
                (None, Some(Corrected::PrComments)) => Some(COMMENTS.to_owned()),
                (None, Some(Corrected::Check(check))) => Some(check.step().to_string()),
                (None, Some(Corrected::Round) | None) => None,
            };
            let mut f = key.map_or_else(|| json!({"id": d.id}), |k| finding(record, &k, &d.id));
            if let Some(obj) = f.as_object_mut() {
                if let Some(review) = review {
                    obj.insert("review".into(), json!(review));
                }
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

/// `correction_findings`: the findings a step judges and corrects.
fn correction_findings(record: &IssueRecord) -> Value {
    Value::Array(handed(record).into_iter().map(|(_, f)| f).collect())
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
    let mut v = vec![];
    let mut sources: Vec<String> = if record.flow.tasks.is_empty() {
        v.extend(output(record, Step::Requirements).map(|r| ("direct_scope", r)));
        vec![issue.to_owned()]
    } else {
        let plan = document(record, Step::WorkPlan).into_iter();
        plan.chain(record.flow.tasks.iter().map(|t| t.path.clone()))
            .collect()
    };
    if record.flow.documents.prd_approved {
        sources.extend(record.prd_paths(Step::Prd));
    }
    v.push(("governing_sources", text(sources.join(", "))));
    v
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
        r.flow.correcting().then(|| {
            Entry::Json(if r.flow.corrected() == Some(Corrected::Round) {
                executor_applied(r, CorrectionOwner::Author)
            } else {
                correction_findings(r)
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
                ("Existing PRDs", document(r, Step::Prd).map(text)),
                ("correction_findings", self.author_findings()),
            ],
            Document::UiSpec => vec![
                ("requirement_context", requirement_context(r)),
                ("ui_analysis", output(r, Step::UiAnalysis)),
                ("codebase_analysis", output(r, Step::CodebaseAnalysis)),
                ("prototype_path", prototype_path(r).map(text)),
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
                Some(Entry::Json(correction_findings(r))),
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
        if comment_correction_purpose(&r.flow, self.filing.step)
            == Some(CommentCorrectionPurpose::ChangeRequestCheck)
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
        // A test review's first run has a new subject: a task or a correction. A review round's
        // first reviews review the change as built; an earlier round's output kept under the same
        // key judged an earlier change.
        let initial = matches!(
            step,
            Step::TestReview | Step::CodeReview | Step::SecurityReview
        ) && self.filing.round <= Some(1);
        if initial {
            return;
        }
        if comment_correction_purpose(&r.flow, step)
            == Some(CommentCorrectionPurpose::ChangeRequestCheck)
        {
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
                let feedback = prior_feedback(r, &key, self.base);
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
                        .then(|| prototype_path(r).map(text))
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
        } else if (self.filing.step.document().is_some()
            || self.filing.step == Step::ReviewResponse)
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
    use ovenspring_core::flow::Correction;
    use ovenspring_core::output::Review;
    use serde_json::json;

    use ovenspring_core::config::Role;
    use ovenspring_core::flow::{Filing, PlannedTask};
    use ovenspring_core::step::Step;

    use ovenspring_core::output::{CorrectionOwner, FindingDisposition};

    use super::{
        Ctx, Entry, answered, executor_applied, executor_scope, handed, prior_feedback,
        recorded_change,
    };
    use crate::issues::{Change, IssueRecord};

    /// A round's findings as `review-response` receives them: one entry per finding of each
    /// review, an ID two reviews both use counted for each, and an applied finding a re-review
    /// maintained handed again as still open.
    #[test]
    fn a_round_hands_each_reviews_findings_and_each_maintained_applied_finding() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("code-review-3.json");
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
        record.flow.round.maintained = [Review::CodeReview { unit: 3 }].into();
        record.findings.insert(
            "code-review/1".into(),
            vec![json!({"id": "F001"}), json!({"id": "F002"})],
        );
        record
            .findings
            .insert("code-review/2".into(), vec![json!({"id": "F001"})]);
        record.findings.insert(
            "code-review/3".into(),
            vec![json!({"id": "F009", "basis": "AC-1"})],
        );
        record
            .outputs
            .insert("code-review/3".into(), output.display().to_string());

        let findings = handed(&record);
        assert_eq!(
            findings.last().unwrap().1,
            json!({"id": "F009", "basis": "AC-1", "remaining": "still open", "review": "code-review/3"})
        );
        let handed: Vec<(String, String)> = findings
            .into_iter()
            .map(|(key, f)| (key, f["id"].as_str().unwrap().to_owned()))
            .collect();
        assert_eq!(
            handed,
            [
                ("code-review/1", "F001"),
                ("code-review/1", "F002"),
                ("code-review/2", "F001"),
                ("code-review/3", "F009"),
            ]
            .map(|(k, id)| (k.to_owned(), id.to_owned()))
        );
    }

    #[test]
    fn a_planned_issues_correction_is_given_every_approved_prd() {
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        record.flow.tasks = vec![PlannedTask {
            path: "plans/tasks/ACME-1-task-01.md".into(),
        }];
        let dir = tempfile::tempdir().unwrap();
        let prd = dir.path().join("prd.json");
        let output = json!({"status": "completed", "documentType": "PRD",
            "paths": ["docs/prd/ACME-1-prd.md", "docs/prd/product.md"]});
        std::fs::write(&prd, output.to_string()).unwrap();
        record
            .outputs
            .insert(Step::Prd.to_string(), prd.display().to_string());
        let filing = Filing {
            step: Step::ReviewResponse,
            role: Role::Executor,
            round: None,
            unit: None,
            task: None,
        };
        let sources = |record: &IssueRecord| {
            let scope = executor_scope(record, &filing, "issues/ACME-1.md");
            match scope.as_slice() {
                [("governing_sources", Entry::Text(sources))] => sources.clone(),
                _ => panic!("not only governing_sources"),
            }
        };

        assert_eq!(sources(&record), "plans/tasks/ACME-1-task-01.md");
        record.flow.documents.prd_approved = true;
        assert_eq!(
            sources(&record),
            "plans/tasks/ACME-1-task-01.md, docs/prd/ACME-1-prd.md, docs/prd/product.md"
        );
    }

    #[test]
    fn a_correction_the_leads_retry_hands_back_is_given_the_leads_decision() {
        let dir = tempfile::tempdir().unwrap();
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        record.outputs.insert(
            Step::Exception.to_string(),
            "outputs/20261203-171929-exception-ACME-1.json".into(),
        );
        record.last_item = Some("board/20261203-171929-exception-ACME-1.md".into());
        let filing = Filing {
            step: Step::ReviewResponse,
            role: Role::Executor,
            round: None,
            unit: None,
            task: None,
        };
        let inputs = Ctx {
            record: &record,
            filing: &filing,
            issue: "issues/ACME-1.md",
            base: "main",
            worktree: dir.path(),
            prior_runs: &[],
        }
        .inputs();

        let decision = inputs
            .into_iter()
            .find_map(|(field, entry)| match (field, entry) {
                ("lead_decision", Entry::Text(path)) => Some(path),
                _ => None,
            });
        assert_eq!(
            decision.as_deref(),
            Some("outputs/20261203-171929-exception-ACME-1.json")
        );
    }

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
        record.last_commit = Some("post-quality".into());
        record.change = Some(Change::Ended {
            trees: Some(("before".into(), "after".into())),
        });
        record.outputs.insert("code-review/1".into(), review);
        record.outputs.insert("review-response".into(), response);
        record
            .findings
            .insert("code-review/1".into(), vec![json!({"id": "F001"})]);
        let inputs = |round: u32| {
            let filing = Filing {
                step: Step::CodeReview,
                role: Role::Reviewer,
                round: Some(round),
                unit: Some(1),
                task: None,
            };
            Ctx {
                record: &record,
                filing: &filing,
                issue: "issues/ACME-1.md",
                base: "main",
                worktree: dir.path(),
                prior_runs: &[],
            }
            .inputs()
        };

        let first: Vec<&str> = inputs(1).into_iter().map(|(field, _)| field).collect();
        assert_eq!(first, ["governingDocuments", "implementationFiles"]);

        let feedback = inputs(2)
            .into_iter()
            .find_map(|(field, entry)| match (field, entry) {
                ("prior_feedback", Entry::Json(v)) => Some(v),
                _ => None,
            })
            .expect("a recheck receives prior_feedback");
        assert_eq!(feedback[0]["id"], "F001");
        assert_eq!(feedback[0]["disposition"], "apply");
        assert!(
            feedback[0]["evidence"]["correction"]
                .as_str()
                .unwrap()
                .contains("git diff before after")
        );
    }

    fn two_units_raise_f001(dir: &std::path::Path) -> IssueRecord {
        let mut record = IssueRecord::new("ACME-1", "Export orders", vec![], "20261121-090500");
        record.flow.correction = Some(Correction::Round);
        record.flow.round.findings = [
            Review::CodeReview { unit: 1 },
            Review::CodeReview { unit: 2 },
        ]
        .into();
        record.findings.insert(
            "code-review/1".into(),
            vec![json!({"id": "F001", "description": "Totals drop the tax line."})],
        );
        record.findings.insert(
            "code-review/2".into(),
            vec![json!({"id": "F001", "description": "The export names no currency."})],
        );
        for unit in [1, 2] {
            let path = dir.join(format!("code-review-{unit}.json"));
            std::fs::write(&path, json!({"verdict": "needs-improvement"}).to_string()).unwrap();
            record
                .outputs
                .insert(format!("code-review/{unit}"), path.display().to_string());
        }
        record
    }

    fn save_judgment(
        dir: &std::path::Path,
        record: &mut IssueRecord,
        dispositions: &serde_json::Value,
    ) {
        let path = dir.join("review-response.json");
        std::fs::write(
            &path,
            json!({"status": "completed", "taskName": "t", "changeSummary": "c",
                   "requiresTestReview": false, "dispositions": dispositions})
            .to_string(),
        )
        .unwrap();
        record
            .outputs
            .insert("review-response".into(), path.display().to_string());
    }

    fn dispositions(v: serde_json::Value) -> Vec<FindingDisposition> {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_round_judgment_answers_each_handed_finding_once_by_the_review_it_names() {
        let dir = tempfile::tempdir().unwrap();
        let record = two_units_raise_f001(dir.path());
        let named = json!([
            {"id": "F001", "review": "code-review/2", "disposition": "decline", "reason": "r2"},
            {"id": "F001", "review": "code-review/1", "disposition": "decline", "reason": "r1"}
        ]);
        let mut with_unnamed_apply = named.clone();
        with_unnamed_apply
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "F001", "disposition": "apply", "reason": "r"}));

        assert_eq!(
            answered(&record, &dispositions(named)),
            Ok(vec![
                Some("code-review/2".to_owned()),
                Some("code-review/1".to_owned())
            ])
        );
        assert_eq!(
            answered(&record, &dispositions(with_unnamed_apply)),
            Err(vec!["no finding F001 was handed".to_owned()])
        );
        assert_eq!(
            answered(
                &record,
                &dispositions(json!([{"id": "F001", "disposition": "apply", "reason": "r"}]))
            ),
            Err(vec![
                "no disposition for code-review/1 F001".to_owned(),
                "no disposition for code-review/2 F001".to_owned(),
                "no finding F001 was handed".to_owned()
            ])
        );
    }

    #[test]
    fn each_reviews_finding_reaches_the_next_agents_with_its_own_judgment() {
        let dir = tempfile::tempdir().unwrap();
        let mut record = two_units_raise_f001(dir.path());
        save_judgment(
            dir.path(),
            &mut record,
            &json!([
                {"id": "F001", "review": "code-review/2", "disposition": "decline", "reason": "r2"},
                {"id": "F001", "review": "code-review/1", "disposition": "apply", "reason": "r1"}
            ]),
        );

        assert_eq!(
            executor_applied(&record, CorrectionOwner::Executor),
            json!([{"id": "F001", "description": "Totals drop the tax line.",
                    "review": "code-review/1",
                    "executor": {"disposition": "apply", "reason": "r1"}}])
        );
        let given = |key: &str| {
            prior_feedback(&record, key, "main")
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    (
                        e["disposition"].as_str().unwrap().to_owned(),
                        e["reason"].as_str().unwrap().to_owned(),
                        e["evidence"]["finding"]["description"]
                            .as_str()
                            .unwrap()
                            .to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            given("code-review/1"),
            [(
                "apply".into(),
                "r1".into(),
                "Totals drop the tax line.".into()
            )]
        );
        assert_eq!(
            given("code-review/2"),
            [(
                "decline".into(),
                "r2".into(),
                "The export names no currency.".into()
            )]
        );
    }

    #[test]
    fn a_saved_judgment_naming_no_review_is_given_only_to_the_sole_review_that_raised_its_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut record = two_units_raise_f001(dir.path());
        record
            .findings
            .get_mut("code-review/2")
            .unwrap()
            .push(json!({"id": "F002", "description": "Refunds are exported twice."}));
        save_judgment(
            dir.path(),
            &mut record,
            &json!([
                {"id": "F001", "disposition": "apply", "reason": "r1"},
                {"id": "F002", "disposition": "apply", "reason": "r2"}
            ]),
        );

        assert_eq!(
            executor_applied(&record, CorrectionOwner::Executor),
            json!([
                {"id": "F001", "executor": {"disposition": "apply", "reason": "r1"}},
                {"id": "F002", "description": "Refunds are exported twice.",
                 "review": "code-review/2",
                 "executor": {"disposition": "apply", "reason": "r2"}}
            ])
        );
        assert_eq!(prior_feedback(&record, "code-review/1", "main"), json!([]));
        let unit_2: Vec<serde_json::Value> = prior_feedback(&record, "code-review/2", "main")
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].clone())
            .collect();
        assert_eq!(unit_2, [json!("F002")]);
    }
}
