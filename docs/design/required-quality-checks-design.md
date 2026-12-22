# Required quality checks before commit and review

## Overview

When required proof is missing, Oven Spring keeps the edits in the issue worktree and sends the interrupted step to the lead. Once recovery succeeds, that step runs again. A pass lets the daemon commit and continue where the work left off.

## Background and Context

### Prerequisite Documents

- [Issue design and implementation](../prd/issue-design-and-implementation-prd.md), AC-020 requires checks to pass on the work before commit. [Review](../prd/code-and-pull-request-review-prd.md), AC-021–024 retains separate reviews and comment handling.
- [Recovery](../prd/factory-recovery-prd.md), AC-036, 039, 062–064 and 083–087 governs exceptions, restarts, owner intervention and escalation. [Product-wide requirements](../prd/oven-spring-product-wide-prd.md) governs autonomy, English, credential isolation and upgrade scope.
- [Merge gate](../prd/merge-gate-prd.md), AC-026 and 082, and [base bring-in](base-bring-in-design.md) keep remote checks and branch selection independent.
- [Factory core](factory-core-design.md), Steps and Commits, supplies the workflow corrected below. [PR comment quality](pr-comment-quality-design.md), Selected Design, [correction under way](correction-under-way-design.md) and [escalation](escalation-design.md) govern coverage, continuation and retry counts.
- [ADR-0001](../adr/ADR-0001-rust-single-binary.md), [ADR-0005](../adr/ADR-0005-file-board-and-state-outside-repository.md), [ADR-0006](../adr/ADR-0006-agent-launch-permissions-and-guard.md) and [ADR-0007](../adr/ADR-0007-daemon-owns-external-writes.md) keep transitions in Rust, evidence in the file board, launch permissions bounded and external writes with the daemon.

### Requirement Convergence

- **Outcome** — A change delayed by an unavailable check reaches commit and code review only after required checks pass on that change (GH-238, Medium).
- **Non-Goals** — None stated.
- **Left open by the owner** — None.

### Standards and Assumptions

#### Applicable Standards

- [x] [explicit] Use the status definitions in `factory/steps/quality.md`, Status Determination Criteria, and the action contract in `factory/steps/exception.md`, Way forward.
- [x] [implicit] Core chooses actions and the daemon saves and executes them. Confirmed yes in `crates/core/src/flow.rs` (commit_then, step_failed) and `crates/daemon/src/issues.rs` (apply_with).

#### Assumed Behaviors

- [x] Confirmed yes by static trace. Both successful procedure execution and manual resolution reach resume_issue in `crates/daemon/src/recovery.rs` and `stops.rs`. In flow.rs, resume with AwaitingRecovery and no saved operation invokes retry through carry_out. Keeping the step cause suffices for direct recovery.
- [x] Confirmed yes in issues.rs, item archival and refs_of. The exception can read the previous item and its output independently of the Git message.

- [x] Confirmed in [Git merge, Options and True Merge](https://git-scm.com/docs/git-merge). Together `--no-ff --no-commit` prevent a fast-forward or automatic commit. A conflict leaves HEAD in place and MERGE_HEAD names the incoming parent. A subsequent commit records the merge even when the resolution keeps our tree.
- [x] Confirmed in `crates/daemon/src/worktree.rs` ensure, `lib.rs` bring_in_pushed and `pulls.rs` merge_from_origin. Launch reuses the worktree, but another attempted merge can run `merge --abort` on failure. Protect a pending resolution before that call, and leave open the merge a push hands to the executor.

#### Quality Assurance Mechanisms

- [x] Adopted from `lefthook.yml` and `.github/workflows/ci.yml` — Rust formatting, workspace Clippy across targets and features with warnings denied, and workspace tests cover the shared enum, removed callers and workflow. CI also builds the release binary on Linux and macOS. Keep Git fixture repositories independent of inherited Git directory, worktree and index variables as in the pre-push hook.

### Problem to Solve

The quality match groups missing proof with success. Once the daemon acts on that decision, a reviewer can discover the gap only after commit. A recovery aimed at that review repeats the review while the check remains outstanding.

### Requirements

#### Functional Requirements

1. Withhold commit and the dependent review while required proof is missing, including a retry that still cannot run the checks.
2. On recovery after repair, rerun the interrupted check before review without a second decision for the same interruption.

#### Non-Functional Requirements

Preserve work and the retry destination across a same-version daemon restart (AC-039). Keep recovery authority isolated (AC-064).

## Acceptance Criteria (AC) - EARS Format

- [ ] **While** required verification of a change remains incomplete, the system shall retain the edits (including authored conflict resolutions) uncommitted even across a return to document work, keep them out of review and bring the interruption to the lead.
- [ ] **When** recovery resumes after repair, the system shall retry the interrupted check and, on a pass, commit the work and continue to its intended destination without another recovery decision for that interruption.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|---|---|---|
| Existing | `crates/core/src/flow.rs` | Change quality routing and transition tests |
| Existing | `crates/daemon/src/issues.rs`, `crates/core/src/output.rs` | Scope document commits, finish checked merges and remove obsolete trailer construction and formatting |
| Existing | `crates/daemon/src/lib.rs`, `crates/daemon/src/issues.rs` | Protect pending merges at launch and reduce the generated MergeBase request to the executor's task |
| Existing | `crates/cli/tests/outside_change_int.rs`, `base_bring_in_int.rs`, `sprint_int.rs` in the same directory | Exercise the pending merge contract in scripted launches |
| Existing | `crates/agents/tests/outputs.rs`, `crates/cli/tests/issue_flow_int.rs` | Replace trailer and premature push expectations |
| Existing | `docs/design/factory-core-design.md`, `docs/design/pr-comment-quality-design.md` | Factory core reflects this design. During implementation remove the obsolete claim about committing after incomplete verification from PR comment quality, Current Challenges |

### Code Inspection Evidence

| File/Function | Relevance |
|---|---|
| `crates/core/src/output.rs` StepOutput::parse, `crates/daemon/src/issues.rs` done_fact | Accepted step output reaches the shared status match |
| `crates/core/src/flow.rs` retry, after_commit | Step failures repeat the step. Review failures can file rechecks. The commit point selects the continuation |
| `crates/daemon/src/issues.rs` commit, record_passing_tree | A saved commit action can stage the whole tree or advance with nothing staged. Coverage is recorded separately |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| crates/core/src/flow.rs:StepOutput::Quality | Permission to advance | transform | Only pass can authorize a commit from a quality result. Every form of missing proof goes to the lead. | crates/core/src/flow.rs:1352-1367,2788; docs/design/factory-core-design.md:405,427 |
| crates/core/src/step.rs:text_file | Other producers | transform | MergeBase leaves resolution pending for the daemon. Keep the push's ref selection, the other requests and CI job reruns. | crates/core/src/step.rs:98; crates/daemon/src/issues.rs:1061-1071; factory/steps/fix-ci.md:9-16 |
| crates/core/src/flow.rs:refused | Preserve the interrupted operation | preserve | Retry keeps the original commit point, refusal evidence and count. Redirection clears the refusal as today. | crates/core/src/flow.rs:1555-1565,2156-2163; crates/daemon/src/handoff.rs:682-705; crates/daemon/src/issues.rs:1613-1629 |
| crates/core/src/flow.rs:step_failed | Recovery and escalation | preserve | Keep the producing step as the cause so recovery reruns it. Preserve escalation and round accounting. | crates/core/src/flow.rs:1009,1056-1063,2108-2141,2178-2185,2270-2303; crates/daemon/src/issues.rs:2354 |
| crates/daemon/src/issues.rs:record_passing_tree | Reuse of verified work | preserve | Only qualifying passes replace coverage. Keep exact-tree reuse for eligible comment work. | crates/daemon/src/issues.rs:1508-1534; crates/core/src/flow.rs:1775-1780; docs/design/pr-comment-quality-design.md:137 |
| crates/daemon/src/issues.rs:commit_message | Published limitations and retained evidence | transform | Keep both evidence arrays in the output. Remove publication of limitations because the attempt cannot authorize a commit. | crates/daemon/src/issues.rs:2285-2309; crates/agents/tests/outputs.rs:420-448; docs/design/factory-core-design.md:427 |

## Design

### Change Impact Map

Direct changes are in Implementation Path Mapping. The exception now precedes any dependent review, recheck or push. The MergeBase item request changes. Accepted UI Spec and ADR outputs must now name paths inside the repository, as PRD and design outputs already do. Step files, other output schemas, recovery procedures, owner controls, Git identity and CI configuration stay unchanged.

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| StepOutput::Quality | Same typed result, stricter permission to commit | No | Preserve accepted JSON and raw evidence |
| DesignUnscoped | Generalize to DocumentUnscoped | Internal Fact only | Derive author from the waiting commit point, preserve design-unscoped event |
| QualityOutput::limitations() | Remove internal trailer formatter | Remove callers | Its consumers are commit_message and the formatting assertion in agents/tests/outputs.rs. Keep the parsed fields |

### Architecture Overview

Core owns permission to advance. The daemon archives evidence, persists the transition and performs its actions. A completed board item can report missing proof.

### Data Flow

Agent JSON → done_fact → matching running step in core → saved exception and lead item → recovery → same step → pass → saved commit action → matching Committed → continuation.

### Integration Points List

| Integration Point | Location and Invocation | Old Implementation | New Implementation | Switching Method | Verification Method |
|---|---|---|---|---|---|
| Result | issues.rs apply_with invokes core | Permission to advance | Stop on incomplete | Exhaustive match | Core actions |
| Resolution | stops.rs resume_issue applies Resume | Retry saved cause | Same, with producing step | Existing recovery | Filed steps and Git history |
| Document selection | issues.rs commit after check_cleared | Only DesignSync scoped | Scope each initial document commit | Literal Git paths | Inspect rescope commit and index |
| Conflict | pulls.rs push, lib.rs place_for, issues.rs commit | Push undoes the merge, launch may finish it | Push leaves it open, launch keeps it, daemon finishes after pass | Worktree MERGE_HEAD | Inspect the merge state at launch, then parents and resolution before push |
| Commit | issues.rs commit calls commit_message | Published limitations and retained evidence | Subject and summaries only | Remove output lookup for trailers | Git message and archived output |

### Main Components

- **Core** consumes the parsed result and current IssueState and returns the next state and actions through the existing flow transition.
- **Daemon** uses the board and Git worktree to execute those actions. Recovery calls the same transition entry point.

### Selected Design

1. In the shared StepOutput::Quality match move VerificationIncomplete alongside Blocked into `step_failed(s, step)`. Use status alone for missing prerequisites, insufficient evidence and failures owned elsewhere. Only Pass evaluates the refused point or CommitPoint::after_quality and calls commit_then. Preserve ordinary Quality stub dispatch through Fact::Stubs and the failed-step route for other stubs.
2. Keep the archived output available to the lead. Use the existing recovery and escalation rules. A direct lead retry remains subject to configured escalation. A successful recovery invokes the existing retry directly. Reissue the producing request, including failed checks for FixCi. Keep FixCi's retry counter reset. Its distinct rerun result with a positive jobId still returns to CI without a commit.
3. Preserve the interrupted operation through retry, including correction, round, base_due and any refusal. A missing result consumes no further Git refusal attempt. Keep the two corrective runs on successive refusals, the existing reset on replan, redesign or rescope, and the original destination after commit. Only the retry after a passing corrective quality run may include whole-tree fixes in a document commit.
4. Leave coverage recording and comment selection intact (Reuse of verified work). Remove the step selection, stored output read and trailer loop at the end of commit_message, its outdated comment and the now unused limitations formatter. Keep normal subjects and summary bullets. A previous incomplete output must never supply trailers to a later authorized commit.

#### Document commits after redirection

`flow.rs` carry_out and start_over can return a dirty worktree to requirements and then any document check. In `issues.rs` commit, after pending attempt reconciliation, extend the existing DesignSync path selection to all initial document points (no refusal).

| Point | Scope from the reviewed author's latest output |
|---|---|
| PrdReview | Every `IssueRecord::prd_paths(Step::Prd)` entry, including updates |
| AdrReview | The full ADR batch from Step::Adr |
| UiSpecReview | The UI Spec and its supplied prototype when present (`history.rs` prototype_path) |
| DesignSync | Keep the recorded Design Doc directory for sync edits and the file itself for a root-level doc, per [replacement work plan](replacement-work-plan-design.md), AC-9 |

Use the same document inputs as `handoff.rs` document, before display joining. Require a nonempty file selection within the worktree. Absolute paths, parent traversal and empty names are refused when the author finishes, as they already are for PRDs and the Design Doc, so the author corrects them in the same run. Reject directories and missing files before deriving scope. If required scope is unavailable, stage nothing and generalize the existing DesignUnscoped return to rerun the corresponding author via commit_ended. Preserve DesignSync's single path requirement. Apply the same literal selection to add, cached diff **and commit** so previously staged implementation files stay out. Keep the ordinary empty scoped diff continuation. Preserve existing Git refusal handling.

#### Conflict resolutions

1. The push selects the refs and starts each merge. One that Git cannot complete stays open in the worktree with its conflict, and the push files MergeBase for it, so HEAD, MERGE_HEAD and the index are the handoff. A merge Git refuses to start leaves none open. It is a failed push, which reaches the lead through the existing stop, never MergeBase. The MergeBase request states only the task: resolve the conflicts, preserve existing fixes, stage the resolution and leave the merge open. `factory/steps/quality.md` owns the checks and result statuses. A launch that meets a conflict while bringing in pushed commits, and an agreements push, still undo their own merge.
2. Detect pending merges from the current worktree's Git metadata (`worktree.rs` merge_is_open resolves `git rev-parse --git-path MERGE_HEAD` relative to that worktree and uses fallible existence checking). Propagate inspection errors. In `lib.rs` bring_in_pushed skip pre-launch merging while pending, including exception, retry and corrective quality launches. On rescope during a pending merge, a partial document commit cannot finish independently. Leave the documents alongside the resolution for the next whole-tree quality pass. Return the existing no-op Committed continuation for initial document points without staging, clearing pending work or attributing replies to HEAD. Keep document reviews and approvals.
3. After a pass, `issues.rs` commit uses ordinary whole-tree staging and the existing identity, hooks and PendingCommit reconciliation. With MERGE_HEAD, perform the commit even when the cached diff is empty. This also applies to quality after refusal. A resolution taking our side still requires the other parent. A refusal keeps the pending merge for the existing corrective run. After MergeBase commits, push rechecks the branch and any due base as usual. Another conflict gets its own checked resolution before push. A push that starts while a merge is still open, as after the pull request is closed during MergeBase, counts as a conflict and leaves that merge as it is. Only a successful push clears base_due.

**Added design surface** — The document path selection prevents a passing review from sweeping in pending work. Three Git decisions (push, launch and commit) protect the pending merge until a pass. Git already retains its parent and the staged resolution across restarts. No additional saved workflow field is needed.

### Data Contracts

The daemon accepts a completed item's JSON through StepOutput::parse for Quality, MergeBase or FixCi. A matching running step consumes Fact::Done. Missing or invalid required status and malformed arrays follow unreadable-output handling. A valid incomplete result remains inspectable even with no detail arrays. It authorizes only the exception filing at this transition.

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|---|---|---|---|---|---|
| path, paths | Document output → Git argv | preserved | JSON string and string array (default []) | `output.rs` DocumentOutput. Combine both for PRDs, use path or otherwise paths for ADR and UI Spec. PrototypeOutput has a string path | Pass each selected path as a separate `:(literal)<path>` argument following one `--` |
| status | Output file → QualityStatus | preserved | JSON string `pass`, `verification_incomplete`, `blocked` or `stub_detected` | Serde snake_case enum after FixCi rerun dispatch | Permission to advance |
| missingPrerequisites, separateResponsibilityFailures, incompleteImplementations | Output → QualityOutput | preserved | JSON arrays, omitted defaults to [] | Serde camelCase to vectors of JSON values | Keep description and affectedTests, command, file, evidence and owningBoundary in raw output. Stubs retain their task mapping |
| last_item, out | Issue record → exception refs → archived item | preserved | JSON path string in last_item, front matter path in out | refs_of includes the archived item, lead follows out | Later attempts can replace latest output pointers |
| flow.stage | Issue record → resumed flow | preserved | `{"stage":"exception","cause":{"cause":"step","step":"quality"},"resume":null}` | Tagged Stage and Cause, kebab-case Step | Recover changes stage to `awaiting-recovery`. Producer can also be `merge-base` or `fix-ci` |
| flow.refused, passing_tree | Issue record → retry and coverage | preserved | null or [kebab-case commit point string, count], optional Git tree ID string | Serde optional tuple and optional string, absent tree means unknown | Neither is replaced by an incomplete result |

### State Transitions and Invariants

- Running(S) + incomplete → Exception(S, no saved operation), filing only the lead item. Recover → AwaitingRecovery with that cause → Resume → Running(S). Another incomplete result repeats the stop.
- Rescope → Requirements → reviewed document point leaves pending implementation outside the document commit. With a pending merge the document waits too. The new implementation route still requires quality before code review.
- MergeBase incomplete → same exception path with HEAD, MERGE_HEAD and resolution retained → retry checks that resolution → pass authorizes daemon merge commit.
- Pass → Committing(original point). Only matching Committed advances, including a successful no-op. After a quality pass an empty diff with a pending merge requires the merge commit described above. Quality starts the review round, returns a round correction to design or rechecks, or pushes a comment correction. FixCi, MergeBase and Push continue to push. Document points retain their own approval or next-step routing.
- A matching running Quality or MergeBase pass entering Committing replaces passing_tree before commit in the same transition save. Failure to capture clears it. FixCi supplies no coverage. Only eligible comment completions with two present equal trees and no refusal may skip their repeat check.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| Required proof missing | Service unavailable | Incomplete status | Lead inspects archived cause and retries or arranges recovery | Edits wait, unrelated work continues |
| Failed item or invalid output | Unknown status | Failed/blocked item or unreadable output | Existing Stuck handling | No permission to commit |
| Recovery fails | Procedure unsuccessful | RecoveryFailed | Existing lead path with recovery log | Work remains held |

### Existing Data and Work at Upgrade

The record shape stays unchanged. Newly consumed results use the new decision. Same-version restarts resume the saved cause or authorized operation. Earlier versions' saved Committing stages can still execute directly in issues.rs reconciliation and saved review causes still target review. There is no retroactive reclassification or undo of previous commits. Product-wide Future / Out of Scope excludes compatibility and migration of earlier state.

## Security Considerations

Keep agent output as typed data. Use worktree-relative literal file arguments and retain existing launch permissions and daemon ownership of remote writes. Evidence text grants no command or Git authority and stays out of commit trailers. Preserve the isolated procedure and decision store, existing authorization for execution and credential protections. No new entry point or logging is needed.

## Test Boundaries

### Mock Boundary Decisions

Use scripted agent outputs and the existing fake external services in issue_flow_int. Keep parsing, daemon dispatch, core transitions, board files, recovery resolution and local Git real.

### Data Layer Testing Strategy

Use the temporary issue record and worktree from the CLI fixture. Read IssueRecord (issues.rs), archived output and Git independently. A mocked commit cannot show whether edits stayed uncommitted.

### Integration Verification Points

Replace the incomplete-to-first-push scenario in issue_flow_int with a stop and recovery using quality_fixing_the_refunds. Drive to the recovery wait with a scripted lead recover action. Resolve once through the daemon's manual resolution path. Observe the sequence in Output Comparison. Keep the existing unchanged and changed comment controls and core coverage cases, including missing coverage and refusal.

## Verification Strategy

### Correctness Proof Method

One vertical slice at L2. Use core tests for producer and continuation branches, including a refused operation and repeated incomplete retry. Change the medium successful flow fixture to pass. In agents/tests/outputs.rs replace the trailer expectation with direct assertions on the two parsed evidence arrays. Use the CLI scenario for actual persistence and ordering.

### Early Verification Point

First exercise the open-PR conflict in Output Comparison. If launching the exception loses the staged resolution, HEAD moves before pass, or the checked merge cannot finish, revisit merge ownership and launch preparation before extending the fixtures. For ordinary quality drive the core transition from running quality with status alone set to verification_incomplete. Expect only the exception filing, then Recover and Resume to file quality directly. The current commit action exposes the defect. If a commit remains possible or the retry targets review, revisit cause selection and dispatch before relying on the integration path.

### Output Comparison

- Use the same first quality result editing `src/ACME-160.ts` to `refunds\n`. Compare HEAD immediately before quality with HEAD while waiting. Previously the fixture reached push with no coverage. Expect unchanged HEAD, the edit still on disk, absent passing_tree, an exception reference leading to the incomplete output and no intervening implementation commit, review filing or push. Earlier document commits are independent.
- In issue_flow_int redirect the incomplete attempt through lead rescope, Large requirements and cleared PRD review with a staged implementation edit and an unstaged one. Compare the PRD commit to its parent. Only the reported changed PRDs belong in the diff. Inspect index and worktree for both pending edits before the next quality run. Retain the DesignSync missing-path and refused-commit controls.
- Adapt the open-PR conflict in base_bring_in_int to leave a distinctive staged resolution and return incomplete. At the first launch, before the agent acts, compare HEAD to the pre-resolution SHA, MERGE_HEAD to the incoming SHA and the unmerged paths to the conflicting file. The agent stages only the resolution. Before recovery and at retry entry compare HEAD to the pre-resolution SHA, MERGE_HEAD to the incoming SHA and both index and file to the chosen resolution. Exercise pre-launch protection with a new nonconflicting branch push during the wait. Resolve once and pass without restarting the merge. Inspect the daemon's merge-base commit for both parents in order and the resolution, then verify the push includes the new branch head. No intervening push or launch commit is allowed.
- Use the opening conflict in outside_change_int with its existing ours resolution to prove an empty cached diff still produces a merge after pass. Scripted MergeBase Git actions stage a resolution and start no merge. A merge Git refuses to start reaches the lead with no MergeBase filed. Scripted agents prove Git and dispatch behavior, leaving live model adherence unmeasured.
- After one resolution compare ordered issue events for a second quality filing, passing output, implementation commit then code and security review filings. Expect no second recovery request. Check the committed file and compare passing_tree to that commit's Git tree before remote merges. The temporary index captures all content staged by add -A including fixes. Keep exact equality checks for unchanged comment work and renewed quality for changed or unknown content.
- With the existing agent fixture, expect “No test database” and the affected test array, plus the lint command, file, evidence and owning boundary as supplied. The former join of test names and formatting of owner and command into Verification-Limitation and Verification-Affected pairs disappears. Check the normal commit message carries no such trailers.

## Design Boundaries

AC-020 covers work the factory authors, including conflict resolutions. Preserve automatic incorporation of outside commits without authored fixes, independent document review and required CI on the pushed head. The existing agent trust model applies to the generated request and reported status.

## References

- [GH-238](https://github.com/shinpr/ovenspring/issues/238)
- `factory/steps/quality.md`, `factory/steps/fix-ci.md`, `factory/steps/exception.md`
