# Reusing a passing quality check for pull request comments

## Overview

When the executor finds an applied comment already addressed, Oven Spring can finish the batch without launching another quality agent. The daemon compares the complete Git content with the last successful check for this issue run. The workflow still checks human change requests and delivers thread replies.

## Background and Context

### Prerequisite Documents

- `docs/prd/oven-spring-product-wide-prd.md` governs trusted input, English and the upgrade boundary. `docs/prd/issue-design-and-implementation-prd.md` AC-019–020 requires reviewed design and checked work.
- `docs/prd/code-and-pull-request-review-prd.md` AC-021–025 governs judgment, replies and approvals. `docs/prd/merge-gate-prd.md` AC-026 and AC-082 keep CI and merge eligibility tied to the actual head.
- `docs/prd/factory-recovery-prd.md` AC-036, AC-039 and AC-063 govern retries and external changes. `docs/prd/dashboard-progress-prd.md` AC-044 covers issue progress.
- `docs/adr/ADR-0001-rust-single-binary.md`, `docs/adr/ADR-0005-file-board-and-state-outside-repository.md` and `docs/adr/ADR-0007-daemon-owns-external-writes.md` keep transitions in Rust, records outside the worktree and GitHub access with the daemon.
- `docs/design/issue-record-lifetime-design.md` defines run ownership. The three workflow designs cited in the Change Impact Map supply the correction and commit rules.

### Requirement Convergence

- **Outcome** — Developers avoid waiting for repeat quality checks on unchanged work when a pull request comment was already addressed before the last successful quality check (GH-211, Medium).
- **Non-Goals** — None stated.
- **Left open by the owner** — None.

### Standards and Assumptions

#### Applicable Standards

- [x] [explicit] Only a full pass establishes coverage. See `factory/steps/quality.md`, Status Determination Criteria, and `factory/steps/fix-ci.md`, Task.
- [x] [implicit] Persist the transition before performing its actions. See `crates/daemon/src/issues.rs`, apply_with. Confirmed: Yes.

#### Assumed Behaviors

- [x] TreeIndex::tree copies the current index, stages all changes in the copy and returns trimmed write-tree output. This observes new unignored files and tracked files under ignore rules without changing the real index. Evidence in `crates/daemon/src/issues.rs`, TreeIndex::git and tree. This supplies both comparison operands. Confirmed: Yes.
- [x] The empty commit path calls committed with HEAD and still returns Committed. See Replies and review requests. This permits the same continuation for either outcome. Confirmed: Yes.

#### Quality Assurance Mechanisms

- [ ] `lefthook.yml` and `.github/workflows/ci.yml` offline-gate — adopted for Rust. Use cargo fmt --check, cargo clippy --workspace --all-targets --all-features -- -D warnings and cargo test --workspace. Release build and dependency checks remain in CI.
- [ ] AC-020 and AC-022 — adopted for the issue flow. Prove coverage before skipping and observe thread delivery after push.

### Problem to Solve

An apply judgment can trigger another quality launch even when the passing work already contains the fix.

### Current Challenges

A final response without edits can follow a real edit earlier in the batch. A commit can follow incomplete verification. See Evidence of successful coverage and Independent reasons for quality.

### Requirements

#### Functional Requirements

Skip the repeat quality launch for an already addressed comment when the work remains covered. Keep judgment, required review, publication and replies intact.

#### Non-Functional Requirements

Use exact Git tree equality for the content the daemon would commit, scoped to one issue run across restarts (AC-020, AC-039). Missing evidence leaves the normal checks in force.

## Acceptance Criteria (AC) - EARS Format

### Already addressed comments

- [ ] **When** a judged batch applies an already addressed comment and the full work still matches the last successful quality check, the system shall finish any required change-request review and proceed to push and thread replies without another comment quality run.
- [ ] **If** the batch would require quality and any work differs or successful coverage cannot be established, **then** the system shall run quality before committing, even when the last response made no edits.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|---|---|---|
| Existing | crates/daemon/src/issues.rs | Persist passing content and observe the current tree |
| Existing | crates/core/src/flow.rs | Select the continuation before dispatch |
| Existing | crates/core/src/phase.rs | Describe the conditional route |
| Existing | crates/cli/tests/issue_flow_int.rs | Exercise launch order, progress and replies |

### Integration Points

- **Integration Target** — The accepted completion in apply_with, between after_done and save_issue.
- **Invocation Method** — Supply content equality to core for a comment completion. Dispatch only the returned actions.

### Code Inspection Evidence

| File/Function | Relevance |
|---|---|
| crates/daemon/src/handoff.rs, comment_correction_purpose and kept_under | Distinguish batch, check and gap from nested work and preserve their separate outputs |
| crates/core/src/flow.rs, run and commit_then | Each sets the stage and constructs an action. Neither performs I/O |
| crates/daemon/src/pulls.rs, push | Owns remote reconciliation, re-review requests and replies |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| crates/core/src/flow.rs:judgment_route | Which runs repeat | transform | Make comment quality conditional after direct apply, clear review or gap judgment. Keep the single human request check, escalation and absence of direct test review. | crates/core/src/flow.rs:1643-1649,1727-1766; docs/design/factory-core-design.md:113,413-417; docs/design/correction-under-way-design.md:87 |
| crates/daemon/src/issues.rs:tree_of | Evidence of successful coverage | transform | Compare against content after a pass, including quality fixes. Executor snapshots and last_commit have independent lifetimes. | crates/daemon/src/issues.rs:123-135,1355-1375,1601-1611,1661-1687; crates/daemon/src/lib.rs:844-873; docs/design/factory-core-design.md:435 |
| crates/core/src/flow.rs:refused | Independent reasons for quality | preserve | Keep stub redo, task test review, refusal evidence, retry point and two-run limit. Incomplete verification grants no pass. | crates/core/src/flow.rs:1237,1317-1331,1517-1529; crates/daemon/src/handoff.rs:677-706; factory/steps/quality.md:77-87 |
| crates/daemon/src/pulls.rs:answer_comments | Replies and review requests | preserve | Keep first commit assignment, mixed-batch push requirement, re-review, push bookkeeping, CI and per-thread failure handling. | crates/daemon/src/issues.rs:340-374,676-678; crates/daemon/src/pulls.rs:265-291,785-816; docs/prd/code-and-pull-request-review-prd.md:36-38 |
| crates/core/src/phase.rs:following | Issue page Next line | transform | Use the existing conditional correction wording during the request check. Redone tasks still predict quality. | crates/core/src/phase.rs:325-348; dashboard/src/lib/vocabulary.ts:503-506; docs/design/correction-under-way-design.md:97 |

## Design

### Change Impact Map

- **Direct impact** — Implementation Path Mapping. [Correction Under Way](correction-under-way-design.md) now refers here for AC10, the comment flow and transitions, and the running check’s Next line (Selected Design 3 and 7). During implementation qualify the unconditional comment routes in `docs/design/factory-core-design.md` (acceptance, Steps, PR flow and Review comments) and `docs/design/change-request-correction-check-design.md` (FR2–3, FR8 and corresponding routes and expectations). Point those paths here for the quality decision.
- **Indirect impact** — The issue record gains one optional field. The event history reflects the actual transition.
- **No ripple effect** — Agent instructions, outputs, dashboard types, GitHub adapter, hook configuration and merge rules stay unchanged.

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| IssueRecord | Optional passing_tree | No | Absent means unknown |
| flow::next | Core entry next_with_comment_coverage carries `covered` to the comment routes; next is that entry with `covered` false | No | Existing callers of next keep its signature and behavior |

### Architecture Overview

The daemon owns evidence. Core owns the decision and returns one transition. A matching tree only discharges a quality launch due to a comment.

### Data Flow

Accepted pass → issue record → current comment completion and tree comparison → core transition → saved stage → commit or ordinary filing → push and replies.

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|---|---|---|---|---|---|
| Passing result | apply_with | Records stage | Also records tree | Accepted full pass | Reload record |
| Comment completion | flow.rs | Which runs repeat | Use coverage | Before action dispatch | Filed events |
| Issue progress | following | Issue page Next line | Conditional wording | Filed request check | Overview issue row JSON |

### Main Components

#### Daemon

IssueRecord and apply_with connect validated facts, Git snapshots and the file store. The daemon continues to use commit and push for published replies.

#### Core

The transition consumes the existing state, fact and limits plus transient evidence. It uses the existing judgment and review decisions and commit_then. Phase projection depends only on the saved state.

### Selected Design

1. In apply_with, when a matching running Quality or MergeBase step completes with QualityStatus::Pass and advances to Committing, replace passing_tree with tree_of(key) in the same save. Both run `factory/steps/quality.md`. Capture after any fixes and before commit or remote merges. A failed capture replaces old evidence with None. FixCi verifies a targeted repair or job retry. It cannot establish coverage. Other outcomes leave the last successful tree unchanged and follow their existing paths.
2. For Fact::Done use comment_correction_purpose on the pre-transition state and completed step. Only BatchJudgment, ChangeRequestCheck and ChangeRequestResponse qualify. Compare the saved tree with a fresh tree_of(key) when evidence exists. Use two present equal IDs, never equality of absent options. Recompute at check completion even if the prior executor saw matching content.
3. In core, next_with_comment_coverage(state, fact, limits, covered) passes `covered` to the routes where a PR comment correction selects its continuation: the judgment that goes to quality, the owed-check judgment that applies only ordinary findings, and the clear change-request check. Each of these selects the quality run once; when covered with no refusal pending, it selects commit_then with CommitPoint::Quality in its place. Every other state update of the route stays, including joined approvals and clearing an owed check when only ordinary findings applied. No intermediate stage, synthetic pass or quality output is saved.
4. Thus an applied human request still enters the check first. Maintained findings still go through send_back. The final judgment, including decline of a gap, uses the whole current tree. Initial all-declined still answers and runs the gate immediately. See Which runs repeat and Independent reasons for quality.
5. Continue through after_commit and push as in Replies and review requests. Keep HEAD on an empty commit, re-request reviews as applicable and return through Pushed to CI. For Issue page Next line use Upcoming::CorrectionThenReplies during the filed check.

| Addition | Current evidence | Lower-surface insufficiency | Subtraction result |
|---|---|---|---|
| One passing tree per run | Evidence of successful coverage | A later merge can move HEAD and quality can edit after the executor snapshot. Existing output has no tree identity. | Without this link a restart loses the basis for skipping under GH-211 or risks unchecked work under AC-020. |
| Transient equality input and conditional continuation | Which runs repeat | Core cannot observe Git. Direct AnswerComments leaves applied replies waiting for push. | Removing the decision restores GH-211 or loses AC-022 replies. |

### Data Contracts

#### Coverage

Input is a daemon-observed Git tree ID and the last passing ID for this run. Output is a boolean consumed only for this completion. Unknown means false. The comparison never changes dispositions, supplies a commit SHA or authorizes a merge.

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|---|---|---|---|---|---|
| passing_tree | IssueRecord → issues/<key>.json → IssueRecord | added | JSON string under `"passing_tree"` containing trimmed Git tree ID, omitted for None | serde default Option<String>, compare exactly to successful write-tree output | Same record in history/<sprint>/<key>.json, never seed a new run from history |
| covered | daemon → core | added | — | — | In-memory bool |
| replies | judgment → issue file → push | preserved | `{"comment":"review-comment-1","disposition":"apply","reason":"already fixed","commit":null}` in replies array | DueReply, lowercase apply or decline, optional commit string | First commit point fills only missing applied commit values |
| now.next | GET /api/v1/overview issues[] → dashboard | transformed | `{"follows":"correction-then-replies","ifApplied":null}` | Existing Upcoming vocabulary lookup | Running request check stays in Merge |

### State Transitions and Invariants

Start with no passing tree. Retain it across same-run reloads and replace it on each full pass. Covered comment completion → Committing(Quality) → Pushing → Ci. Uncovered completion follows the existing quality route. A refused operation still runs its own quality correction. The saved stage controls recovery.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| Git evidence | Snapshot unavailable | tree_of returns None | Use ordinary quality route | Additional check |
| Storage | Save fails | save_issue error | Propagate before dispatch | Existing recovery |
| Publication | Missing SHA or refused reply | answer_comments | Record reply-failed and remove that entry | Failure visible per comment |

### Existing Data and Work at Upgrade

Initialize passing_tree to None in IssueRecord::new. Missing fields read as None. Let filed work finish. No backfill or migration.

## Security Considerations

Keep new_comments trust filtering and validated dispositions. Only the daemon obtains comparison values from local Git and its issue record. Comment prose cannot select a Git ref or assert coverage. Keep credentials with existing adapters. No new external access or sensitive logging.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---|---|---|
| Git, issue files, daemon, core | No | Exercise real content identity and persistence |
| Agent launches and GitHub | Yes | Script dispositions and observe replies with the existing issue flow harness |

### Data Layer Testing Strategy

Use the temporary issue store and real worktree in issue_flow_int. Reload IssueRecord after a pass and exercise absent evidence. A fabricated boolean alone cannot prove Git or storage wiring.

### Integration Verification Points

Observe quality filings after comments-accepted, the pushed head, replies and subsequent gate progress. Update the checking expectation in the_owner_sees_the_check_of_a_change_request_correction_in_the_merge_phase, retaining merge and reviews-running.

## Verification Strategy

### Correctness Proof Method

Use one vertical slice at L2. Run `cargo test -p ovenspring --test issue_flow_int` and `cargo test -p ovenspring-core`. Use core cases for clear and maintained request routes with and without coverage. Include a real earlier batch edit followed by an edit-free gap judgment to prove the daemon still files quality. Keep existing changed-comment, refusal, stub repair, reply failure and required approval controls. Verify a first incomplete result cannot supply coverage.

### Early Verification Point

First adapt comments_script so the initial quality pass includes the refund fix and the mixed judgment makes no edit. Run the regression before and after implementation. Expect the current extra quality filing to disappear with the same replies and gate progress. If an edited control also skips, or the unchanged case loses an applied reply, revisit evidence capture and the commit continuation before extending the change.

### Output Comparison

Use identical ACME-160 inputs in both runs. Compare ordered filed steps after acceptance through push, from review-response then quality to review-response alone. Read H from the initial pushed event independently of applying_commit. Expect unchanged head H, no new commit, and one marked reply per accepted writer thread. Match the applied ID to “Applied in H.” with H substituted and the declined ID to “Not applied: archived orders widen the outcome”. The reader gets none. Check the original batch IDs and reasons survive nested judgment, commit assignment and dispatch, then leave no due replies.

## Design Boundaries

- **Intentional limitations** — GH-211 concerns the factory quality launch. Push hooks may still run. Tree equality says nothing about required CI on a new SHA. Normal remote reconciliation still applies.
- **Existing extension points used** — apply_with supplies the transition to save_issue and act. following supplies the existing issue detail vocabulary.

## References

- [GH-211](https://github.com/shinpr/ovenspring/issues/211)
- `crates/cli/tests/issue_flow_int.rs`, comments_script, github_commenting_on_acme_160 and checked_batch_script
