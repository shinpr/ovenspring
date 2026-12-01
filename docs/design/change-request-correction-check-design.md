# Change Request Correction Check Design Document

## Overview

Sometimes the executor applies findings from a person's **Request changes** review on the pull request. When it does, the code reviewer now checks that correction once, before the quality run and the push. The reviewer gets each applied finding of the change request, the text of the review it belongs to, the executor's reason, and the correction's diff, and it judges each finding as resolved or maintained. If every applied finding is resolved, the correction goes on to quality and the push. If any is maintained, the executor corrects only what remains, and the work then goes straight to quality and the push without a second check. The original reviewer still makes the final judgment after the push. Ordinary comments, bot feedback, and batches where nothing from a change request was applied keep today's flow.

## Background and Context

### Prerequisite ADRs

None. `docs/adr/` has no ADR covering the issue flow. The governing merged designs are:

- `docs/design/factory-core-design.md`: the issue acceptance line for AC-022/AC-024, the `code-review` and `review-response` rows of the Steps table, the recheck rule in § Steps and correction handling, the pull request state line (`responding (executor) → … applied → quality → committing → pushing`), and § Review comments. This design changes the comments route, so the implementation updates those statements (Implementation Order, item 6).
- `docs/design/correction-under-way-design.md` (GH-52, merged as e201c3d). The outer correction is `IssueState.correction` (`Correction::PrComments`). What follows a judgment is decided in `judgment_route`, and the dashboard's Next line (`IssueState::following`) reads the same routes. This design adds to those routes instead of deciding on the side. Its AC10, route functions, comment-correction item, Next-line mapping, `Position.next` contract and state transitions state today's comments route and the closed `Upcoming` set, so the implementation updates them (Implementation Order, item 6).
- `docs/design/owner-interface-design.md`: the `GET /overview` row lists the `next` codes a second time. The implementation replaces that list with a pointer to the `Position.next` contract (Implementation Order, item 6).

### External Resources Used

| Resource (project-tier label) | Feature-specific identifier | Notes |
|---|---|---|
| GitHub REST API (no project-tier file; `docs/project-context/external-resources.md` is absent) | `GET /repos/{owner}/{repo}/pulls/{n}/comments` field `pull_request_review_id`; `GET /repos/{owner}/{repo}/pulls/{n}/reviews` fields `id`, `state`, `user.type` | Both are read by the existing `comments()` call (`crates/integrations/src/github.rs:497`). No new endpoint or call is added. |

### Requirement Convergence

- **Outcome**: When the factory applies findings from a human Request changes review, the correction is checked once before the push. The human reviewer then does not have to request the same guarantee a second time because the correction addressed only part of it. (Requirements record `outputs/20261128-203943-requirements-GH-58.json`, convergence.outcome; GH-58 § Desired behavior.)
- **Non-Goals**: These keep their existing flow: ordinary comments, bot-only feedback, and responses with no applied findings. No separate test review on every correction that touches tests (the decision in #44 is preserved).
- **Left open by the owner**: None.

Readings recorded with the requirements (convergence.readings) that this design builds on:

- A human change request is a review a person (not a bot) submits with state `CHANGES_REQUESTED`: its body, plus the line comments GitHub links to it. Other comments in the same batch are corrected as they are today and are not part of the check.
- The check judges only the applied findings of the change request. It is not a fresh review for new problems. Declined findings are answered with their reason, as today.

### Standards and Assumptions

#### Applicable Standards
- [x] Rust format, clippy `-D warnings`, `cargo test --workspace`, `cargo deny`, `cargo machete` `[explicit]`. Source: `.github/workflows/ci.yml` (rust job).
- [x] Dashboard `pnpm run check:all` (biome, knip, tsc, vitest, Playwright fixture-e2e) `[explicit]`. Source: `.github/workflows/ci.yml` (dashboard job), `dashboard/package.json`.
- [x] Rust types the API serves are exported to TS through ts-rs; `OVENSPRING_WRITE_TYPES=1 cargo test -p ovenspring-server` rewrites `dashboard/src/api/types.gen.ts`, and a test fails on drift `[explicit]`. Source: `crates/server/src/types.rs:1-30`.
- [x] Closed enums are matched exhaustively, without wildcard arms, so a new variant is handled at every branch `[implicit]`. Evidence: `crates/core/src/phase.rs:361-375` (`after_judgment`), `crates/core/src/flow.rs:1370-1390` (`judged`). Confirmed: Yes.
- [x] What follows a judgment is decided once, in `judgment_route`. The flow and the dashboard's Next line both read it `[implicit]`. Evidence: `crates/core/src/flow.rs:1353-1366`, `crates/core/src/phase.rs:310-331`; `docs/design/correction-under-way-design.md` § Overview. Confirmed: Yes.
- [x] Issue states saved by earlier versions are read through `SavedIssueState` and keep their in-flight continuation `[implicit]`. Evidence: `crates/core/src/flow.rs:330-420`. Confirmed: Yes.
- [x] Dashboard words live in `dashboard/src/lib/vocabulary.ts` `[implicit]`. Evidence: `vocabulary.ts:487-501` (`UPCOMING`). Confirmed: Yes.
- [x] Integration tests carry `// AC:`, `// Behavior:`, `// @lane:`, `// @dependency:` headers `[implicit]`. Evidence: `crates/cli/tests/issue_flow_int.rs`. Confirmed: Yes.

#### Assumed Behaviors
- [x] GitHub returns `pull_request_review_id` on each pull request review comment, naming the review it was submitted with. Evidence: GitHub REST reference, "List review comments on a pull request" response schema (`pull_request_review_id: integer | null`). The repository has no recorded fixture with it yet (`crates/integrations/tests/github_contract.rs:319`); the contract test this design adds records one. Design effect: if it were absent, line comments could not be linked to their review. The field is part of GitHub's documented response, so the Selected Design stands. Confirmed: Yes.
- [x] A `CHANGES_REQUESTED` review with an empty body yields no `Comment` (`github.rs:847-851`), so its findings exist only as its line comments. Design effect: membership is carried on each comment, review body and line comments alike, and not only on the review's own comment. Confirmed: Yes.
- [x] An accepted comment's key goes into `comments_seen`, and each batch replaces `comments_source` and `findings["comments"]` (`pulls.rs:553-590`). A change request's body accepted in an earlier poll is therefore absent from a later batch that holds one of its line comments, although `comments()` still returns it (finding I001). Design effect: the comments source renders, as context, the body of each change request that an accepted comment belongs to when the body is not itself in the batch (Selected Design, item 2). Confirmed: Yes.
- [x] `comments()` fetches the line comments, then the conversation comments, then the reviews (`github.rs:497-516`). A review is submitted together with its line comments, so a reviews response read after the line comments includes the review of every line comment in that line response (finding I005). Design effect: the order stays as it is, and membership is joined after all three responses arrive. Confirmed: Yes.
- [x] When the first `review-response` of a comment batch completes, its change is recorded as `Change::Ended { trees: Some((before, after)) }`. `before` is the tree when its launch was placed, moved past anything a merge from the branch brought in, and `after` is the tree when it ended. Both trees include untracked files, and edits already in the worktree at the launch are inside `before`. Once the change has ended, a later merge into the worktree (`bring_in_pushed` before the check's launch or its retry) does not touch the two recorded trees. Evidence: `crates/daemon/src/issues.rs:996-1010` (`after_done`), `:1113-1150` (`open_change`, `merged_into`); `handoff.rs:713-727` (`recorded_change`); the probe recorded in `correction-under-way-design.md` § Assumed Behaviors. Design effect: the correction's diff is `git diff <before> <after>` from `recorded_change`, and the check needs no artifact of its own. When no pair is recorded, the diff cannot be established, and the check takes the failure route `test-review` already takes (`correction-under-way-design.md` § Error Handling). Confirmed: Yes.
- [x] An item whose body names a `prior_feedback` handoff passes its output through `check_reconciliation` (`issues.rs:1213-1285`). The output must answer each filed entry once, with nothing extra and no new findings, or `read_output` returns `None` and `done_fact` gives `Fact::Stuck`. A failed check's output is not kept (`take_finished`, `failed_check`), so a retry receives the same inputs (finding I003). Design effect: a missing or partial reconciliation is a failed step. Confirmed: Yes.
- [x] `check_reconciliation` does not look at an entry's `status` beyond requiring a remaining condition on `maintained`. An entry `{id, prior_disposition: "apply", status: "withdrawn"}` for a filed id passes, `ReconciliationStatus::Withdrawn` parses (`output.rs:220-224`), and `reconciled` returns `Clear` for it (`output.rs:786-792`), so `quality` would start with the applied finding neither resolved nor maintained (finding I003). `code-review.md` § Correction Re-review allows `withdrawn` only for a declined item (items 1 and 2), while the document review steps (`design-review.md`, `plan-review.md` and the others) allow it for any received item. Design effect: `check_reconciliation` rejects `withdrawn` on an `apply` entry when the item's step is `code-review` (Selected Design item 4). Confirmed: Yes.
- [x] `code-review`'s Correction Re-review reconciles each received `prior_feedback` id as `resolved`/`maintained`, and its result maps to `CheckResult::MaintainedApply` when an applied finding is maintained, otherwise `Clear` (`factory/steps/code-review.md` § Correction Re-review; `crates/core/src/output.rs:786-804`). Design effect: no new step file, agent or output schema. Confirmed: Yes.
- [x] `findings_of` stores nothing for an output that carries a reconciliation (`handoff.rs:45-59`). A check output kept under its own key leaves the batch's `findings["comments"]` untouched. Confirmed: Yes.

#### Quality Assurance Mechanisms
- [ ] `cargo test --workspace` (core flow and phase, daemon handoff, integrations contract, CLI integration). Enforces: the routes, the handoffs, the GitHub mapping, end-to-end items and replies. Config: `Cargo.toml`. Covers: `crates/**`. Status: `adopted`.
- [ ] clippy / rustfmt / cargo deny / cargo machete. Enforces: Rust lint, format, dependencies. Config: `clippy.toml`, `rustfmt.toml`, `deny.toml`, `lefthook.yml`. Covers: `crates/**`. Status: `adopted`.
- [ ] ts-rs type drift test. Enforces: `Upcoming` in `types.gen.ts` matches Rust. Config: `crates/server/src/types.rs`. Covers: `dashboard/src/api/types.gen.ts`. Status: `adopted`.
- [ ] `pnpm run check:all` in `dashboard/`. Enforces: the `Record<Upcoming, string>` map is exhaustive (tsc), vocabulary tests. Config: `dashboard/package.json`. Covers: `dashboard/src/lib/vocabulary.ts`. Status: `adopted`.
- [ ] PRD AC-022 / AC-024. Enforces: every judged comment is answered in its thread with the commit that applied it or its reason, and reviewers who requested changes are asked again after the push. Source: `docs/prd/code-and-pull-request-review-prd.md:35-37`. Covers: replies and re-requests. Status: `adopted` (preserved).
- [ ] No test review on comment corrections (#44, commit d5fc1ea). Enforces: `review-response` returns through `corrected_by_executor` before `test_review_follows`. Source: `crates/core/src/flow.rs:1114-1137`. Covers: both corrections of a checked batch. Status: `adopted` (preserved).

### Problem to Solve

On #54 the reviewer asked that a failed settings save leave the destination and token consistent. The correction reversed the write order. That fixed one failure path, and its test passed, but a failure of the second write still left a mixed pair. The factory pushed it, and the reviewer had to request the same guarantee again ([follow-up review](https://github.com/shinpr/ovenspring/pull/54#pullrequestreview-6095793605)). No one between the executor and the human checks whether an applied change request was fully addressed.

### Current Challenges

- Applied comment findings go `review-response → quality → commit → push` (`judgment_route` `(Corrected::PrComments, true) → Quality`, `flow.rs:1365`; `after_commit` `QualityRoute::Push`, `flow.rs:1259`). Nothing reviews the correction first.
- `Comment` (`github.rs:163-172`) carries neither the review's state nor a line comment's review id, so a change request cannot be told apart from other comments.
- A `code-review` outside the review round has no route. `checked` returns no action when `step.check()` is `None` (`flow.rs:1275-1278`), and `retry` sends `Cause::Step { CodeReview }` into the round's rechecks (`flow.rs:1716-1739`).
- `code-review`'s handoff gives the whole branch as `implementationFiles` (`handoff.rs:520-535`). It takes `prior_feedback` only from its own previous output key (`review_scope`, `handoff.rs:586-620`), never from the comments.
- Every comment `review-response` is kept under `review-response` (`kept_under`, `handoff.rs:34-41`). `owe_replies` (`issues.rs:189-210`) and quality's `executor_applied` (`handoff.rs:281-320`) read that key. If a second judgment covering only part of the batch were kept there, it would drop the other comments' replies and leave the rest of the batch out of quality's scope.
- A line comment's finding holds only its own text. The change request's body is in the batch only when the body is accepted in the same poll.

### Requirements

#### Functional Requirements

- FR1: When the executor's judgment of a comment batch applies at least one finding from a human change request, `code-review` checks the correction before `quality`. It receives each applied change-request finding (the comment's text and link, and which review it belongs to), the original text of that review even when its body was judged in an earlier batch, the executor's reason for it, and the correction's diff. It judges each finding separately, resolved or maintained against the failure the finding describes, as `factory/steps/code-review.md` defines them.
- FR2: If the check leaves no applied finding maintained, the correction goes `quality → commit → push`.
- FR3: If the check maintains an applied finding, the executor receives only the maintained findings, with what remains of each, unless that `review-response` is held (`factory-core-design.md` § Steps, Escalation). After its judgment the work goes `quality → commit → push`, whatever it applies.
- FR4: One check per comment batch. The executor's gap correction, a retry of the check after a failed launch, and the quality run never file another check for the same batch.
- FR5: These batches keep today's flow: no applied finding, or applied findings that come only from ordinary comments, `COMMENTED` reviews or bots.
- FR6: Neither correction of a checked batch passes a test review (#44).
- FR7: After the push, each judged comment of the batch gets one reply with its batch judgment, and an applied comment's reply names the commit that applied it. Reviewers who requested changes are asked to review again (unchanged).
- FR8: While the check runs, the issue is in the Merge phase. During the executor's judgment of a batch that holds a change-request finding, the Next line says that a review of the correction follows when a change a reviewer requested is applied, and that the quality checks and the push follow otherwise when a correction is applied. It does not promise a review for every applied comment. During the check, the Next line says the quality checks and the push follow.

#### Non-Functional Requirements

- **Compatibility**: issue states and records saved by the previous version load and continue: an issue mid-correction of comments finishes on today's route. Source: repository rule (`SavedIssueState`, `flow.rs:330-420`).
- **Cost**: at most one extra `code-review` launch per comment batch that applies a change-request finding, and no extra GitHub API call. Source: GH-58 § Desired behavior ("The limit is one internal code review per response").

## Acceptance Criteria (AC) - EARS Format

### FR1 / FR4: the check runs once, with what it judges

- [ ] **AC1** Suppose a person's `CHANGES_REQUESTED` review `review-300` was accepted, body only, in an earlier batch. A later batch then holds three things: a line comment linked to `review-300`; a second `CHANGES_REQUESTED` review by a person, with a body and two line comments; and one conversation comment. **When** the executor's `review-response` applies the `review-300` line comment, the second review's body, one of its line comments and the conversation comment, and declines the other line comment, the system shall file `code-review` next, before `quality`. Its `prior_feedback` holds exactly three entries, one for each applied change-request finding. Each entry carries in `evidence.finding` the comment's text, its link, and the key of the review it belongs to in `change_request`. It also carries the executor's `reason`, and `evidence.correction` naming the correction's diff. Its `implementationFiles` names the same diff. Running that diff lists the paths the correction changed, a file it added and left untracked included, and does not list a path that was already changed in the worktree before the executor's launch. The comments source file is among its references, and that file holds `review-300`'s body as context.
- [ ] **AC2** **When** that check ends with every received finding `resolved`, the system shall run `quality`, commit, and push, with no further `review-response` or `code-review` for the batch.
- [ ] **AC3** **When** that check ends with one applied finding `maintained`, because only one of the two conditions it asks for holds, the system shall file one `review-response` whose `correction_findings` hold only that finding with its remaining evidence, unless it is held (`factory-core-design.md` § Steps, Escalation). **When** that judgment ends, applying or declining, the system shall run `quality`, commit, and push, with no second `code-review`. Quality's `correction_findings` shall hold every finding the batch judgment applied, each with its original text and the executor's batch judgment.
- [ ] **AC4** **If** the check's launch fails, its result is blocked (as the code reviewer reports when no recorded pair of trees gives the correction's diff), or its output omits the reconciliation, answers only some of the received findings, marks an applied finding `withdrawn` instead of `resolved` or `maintained`, or adds new findings, **then** the step fails as any step does (`Fact::Stuck` or `Blocked` → exception). No `quality` is run. When the lead retries, the system shall file `code-review` for the same batch again, with the same `prior_feedback` and the same diff, and not file the review round's rechecks.

### FR5 / FR6: unchanged flows

- [ ] **AC5** **When** a batch's applied findings come only from conversation comments, a `COMMENTED` review, or a configured bot's `CHANGES_REQUESTED` review, the system shall run `quality`, commit, and push with no `code-review`. **When** a batch applies nothing, the system shall answer the comments and run the gate, as today.
- [ ] **AC6** **When** the executor reports `requiresTestReview: true` on the first or the gap correction of a checked batch, the system shall file no `test-review`.

### FR7: replies and re-requests

- [ ] **AC7** **When** a checked batch whose check maintained a finding is pushed after the gap correction, the system shall post exactly one reply per judged comment of the batch, the declined one included. Each applied comment's reply names the commit that the quality run after the gap correction made. The system shall ask the reviewer who requested changes to review again.

### FR8: what the owner sees

- [ ] **AC8** **While** the check runs, the issue's phase shall be Merge and its activity "reviews running", and its Next line shall read "the quality checks, then the push and the replies to the comments". **While** the executor judges a batch that holds a change-request finding and an ordinary comment, the Next line shall say that the review of the correction follows when a change a reviewer requested is applied, that the quality checks and the push follow otherwise when a correction is applied, and that the replies and the merge checks follow when nothing is applied.

### GitHub mapping

- [ ] **AC9** **When** the pull request holds a person's `CHANGES_REQUESTED` review with a body, its linked line comment, a line comment linked to a `COMMENTED` review, a conversation comment, a bot's `CHANGES_REQUESTED` review, and a line comment linked to a person's body-less `CHANGES_REQUESTED` review, the client shall mark exactly the first two and the last as part of a change request, each naming its own review.

### Compatibility

- [ ] **AC10** **When** the daemon reads an issue state saved by the previous version mid-correction of comments (`correction: "pr-comments"`, no check field), the system shall continue on today's route: applied findings go to `quality` and the push, with no check.

## Existing Codebase Analysis

Line references are to `origin/main` at e201c3d (GH-52 merged), which the issue branch now contains.

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | crates/integrations/src/github.rs | `Comment`, `RawComment`, `comments()`: gain change-request membership |
| Existing | crates/integrations/src/comments.rs | `as_findings`: finding gains `change_request`; `render`: change-request bodies outside the batch as context |
| Existing | crates/core/src/flow.rs | `Fact` comment payloads, `IssueState.change_request_check`, `judge_comments`, `judgment_route`/`judged`, `checked`, `retry`, `redirect_author`, `after_commit` |
| Existing | crates/core/src/phase.rs | `Upcoming::CorrectionReview`, `after_judgment`, `following` for the check |
| Existing | crates/daemon/src/pulls.rs | `new_comments` returns the batch's change-request ids; facts carry them |
| Existing | crates/daemon/src/handoff.rs | `kept_under` (check and gap keys), `corrected_checks`, `code_review`, `review_scope`, a change-request `prior_feedback` |
| Existing | crates/daemon/src/issues.rs | `owe_replies` call keyed to the batch judgment, references, request texts |
| Existing | dashboard/src/lib/vocabulary.ts, dashboard/src/api/types.gen.ts | words for `correction-review` |
| Existing | crates/cli/tests/support/fake_github.rs | the fake models change-request membership |
| Existing | docs/design/factory-core-design.md, docs/design/correction-under-way-design.md, docs/design/owner-interface-design.md | the comments route, `code-review` continuation and `Upcoming` code statements (Implementation Order, item 6) |

### Integration Points
- **Integration Target**: the comment correction route in `crates/core/src/flow.rs` (`judgment_route`, `judged`).
- **Invocation Method**: `Fact::Done { step: ReviewResponse }` → `corrected_by_executor` → `judged` → new route `ReviewCorrection` → `run(Step::CodeReview)`. `Fact::Done { step: CodeReview }` → `done` → `checked` → new `correction_reviewed`.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| crates/core/src/flow.rs:1353-1366 `judgment_route` | Integration point: the comments' applied route becomes the check when one is owed |
| crates/core/src/flow.rs:1370-1390 `judged` | Applies the route; the place that compares applied ids with the change-request ids |
| crates/core/src/flow.rs:1275-1290 `checked` | Routes a check result. Today `code-review` outside the round has no route |
| crates/core/src/flow.rs:1709-1750 `retry` | Today sends `Cause::Step { CodeReview }` into the round |
| crates/core/src/flow.rs:1754-1758 `judge_comments` | Where a batch's correction starts |
| crates/core/src/phase.rs:310-375 `following`/`after_judgment` | The Next line reads the routes |
| crates/daemon/src/handoff.rs:169-213 `prior_feedback` | Pattern for entries `{id, disposition, reason, evidence: {finding, correction}}` |
| crates/daemon/src/handoff.rs:239-275 `maintained_findings`/`handed` | Hands only maintained applied findings with `remaining`, which the gap correction reuses |
| crates/daemon/src/issues.rs:878-895 `take_finished` | Keeps outputs under `kept_under`, calls `owe_replies` |
| crates/daemon/src/issues.rs:1213-1288 `read_output`/`check_reconciliation` | Validates a check given `prior_feedback`; an unusable output becomes `Fact::Stuck`. It accepts any `status` on an `apply` entry, `withdrawn` included (I003) |
| crates/daemon/src/handoff.rs:281-320 `executor_applied` | Quality's scope, read from the output kept under `review-response` |
| crates/daemon/src/handoff.rs:713-727 `recorded_change` | The correction's two recorded trees, or `None` |
| crates/daemon/src/pulls.rs:553-595 `new_comments` | Accepts the batch, writes findings and the source |
| crates/integrations/src/github.rs:497-516, 838-897 | Comment mapping, review state parsing |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/integrations/src/github.rs:Comment | Telling a human Request changes review and its line comments apart from other comments | transform | `Comment` gains `change_request: Option<u64>`, the id of the change request it belongs to. `comments()` computes it from the reviews it already fetches, after all three listings arrive and in their current order: a non-bot review in `CHANGES_REQUESTED` marks its body and every line comment whose `pull_request_review_id` names it. A body-less change request is still recognized through its line comments. Each literal constructor sets the field. | github.rs:163-172, 848-865, 869-897; github.rs:134-140 Review; github_contract.rs:319-374 |
| crates/core/src/flow.rs:corrected_by_executor | Where the once-only check enters the PR-comment path | transform | The judgment's applied route under `Correction::PrComments` becomes `ReviewCorrection` while the batch's check is owed. `judged` files `code-review` only when an applied id is a change-request id; otherwise it runs `quality` as today. `change_request_check` becomes `Filed` when the check is filed, and a judgment under `Filed` goes to `quality` whatever it applies. All-declined batches still answer and run the gate. Both corrections stay `review-response`, so the test review stays out (#44). | flow.rs:1236-1263, 1108-1118, 1007-1031 (now `judgment_route`/`judged`, flow.rs:1353-1410) |
| crates/core/src/flow.rs:done/checked for Step::CodeReview | How a code-review result is routed outside a review round | transform | `checked` routes `code-review` under a filed change-request check to `correction_reviewed`: Clear → `quality`; MaintainedApply → `review-response`, unless held (`factory-core-design.md` § Steps, Escalation); Blocked → `step_failed(code-review)`. An output that does not reconcile exactly the received findings has already become `Fact::Stuck` in `check_reconciliation`. `retry` reruns `code-review` itself under a filed check. The round's routing is unchanged. | flow.rs:822-833, 898-901, 1130-1134; step.rs:259-301 |
| crates/daemon/src/handoff.rs:review_scope/prior_feedback | What the code reviewer receives for the check | transform | Under `Corrected::PrComments`, `code_review()` gives `governingDocuments`, `implementationFiles` naming the correction's diff between its recorded trees, and `prior_feedback` built from the batch judgment's applied change-request findings. `review_scope` adds nothing for this check. The comments source file, which holds each change request's body, is among the item's references. | handoff.rs:168-212, 214-219, 517-548, 576-620; factory/steps/code-review.md § Correction Re-review |
| crates/daemon/src/issues.rs:owe_replies | Replies owed after a gap correction | transform | Replies are owed from the batch's judgment only. The gap correction's judgment is kept under its own key, so the batch judgment stays under `review-response` for `owe_replies` and quality's `executor_applied`, and every comment keeps its one reply. An applied reply's commit is the first commit after the judgment, which for a checked batch is the quality commit after the gap correction. | issues.rs:173-196, 201-207, 860-873; handoff.rs:237-257 |
| crates/core/src/phase.rs:phase_of/activity | What the owner sees while the check runs | preserve | Since GH-52, every step inside `Correction::PrComments` takes the Merge phase (`phase.rs:241-262`), so the check shows Merge with the activity "reviews running". The Next line gains `correction-review` for the judgment and `quality-then-push` for the check (Selected Design, item 7). | phase.rs:82-112, 192-228, 246-252; dashboard/src/lib/vocabulary.ts:34-64, 124-133, 217-298 |
| crates/core/src/flow.rs:IssueState serde | Persisted flow state compatibility | transform | One new optional field, `change_request_check`, is added to `IssueState` and `SavedIssueState`. A missing field reads as `None`, which means today's route. No `Correction` variant is added, so earlier saved values keep their meaning. | flow.rs:240-253, 308-340, 286-294 |
| docs/design/factory-core-design.md | Documented contract of the PR-comment path | transform | The AC line for AC-022/AC-024, the `code-review` and `review-response` rows, the recheck rule, the state line and § Review comments state the check (Implementation Order, item 6). | factory-core-design.md:113, 407, 410, 419, 454, 553-555; docs/prd/code-and-pull-request-review-prd.md:35-37 (AC-022, AC-024) |
| docs/design/correction-under-way-design.md, docs/design/owner-interface-design.md | Documented route and `Position.next` contract of GH-52 | transform | AC10, `judgment_route`, the comment-correction item, the Next-line mapping, `Upcoming`, the state transitions and the test notes state the conditional check. The API row refers to `Upcoming` instead of listing the codes (Implementation Order, item 6). The stub-repair route (GH-52 AC1) is preserved. | correction-under-way-design.md:87, 258, 310, 318-321, 423-430, 459-461, 492, 520; owner-interface-design.md:227 |

## Design

### Change Impact Map

```yaml
Change Target: the correction of accepted pull request comments
Direct Impact:
  - crates/integrations/src/github.rs (Comment.change_request; comments() mapping; RawComment.pull_request_review_id)
  - crates/integrations/src/comments.rs (as_findings adds change_request; render adds change-request context)
  - crates/core/src/flow.rs (Fact::CommentsArrived / BotWaitEnded payload; ChangeRequestCheck; routes)
  - crates/core/src/phase.rs (Upcoming::CorrectionReview; following for the check)
  - crates/daemon/src/pulls.rs (new_comments returns NewComments)
  - crates/daemon/src/handoff.rs (check and gap output keys; check inputs; gap findings)
  - crates/daemon/src/issues.rs (owe_replies keyed to the batch judgment; references; request texts; check_reconciliation rejects a withdrawn applied entry from code-review)
  - dashboard/src/lib/vocabulary.ts, dashboard/src/api/types.gen.ts
  - crates/cli/tests/support/fake_github.rs, crates/integrations/tests/github_contract.rs (constructors, fixture)
  - docs/design/factory-core-design.md, docs/design/correction-under-way-design.md, docs/design/owner-interface-design.md (the passages in Implementation Order, item 6)
Indirect Impact:
  - record.findings["comments"] entries gain "change_request" (JSON read by agents as material)
  - the comments source file gains a context section for change-request bodies outside the batch
  - record.outputs gains keys "comments-check" (the check's output) and "comments-check-judgment" (the gap correction's judgment)
  - one more code-review launch per checked batch (launch log, run history rows)
No Ripple Effect:
  - the review round, its code-review/security-review keys and rechecks, except that a code-review recheck marking an applied finding withdrawn now fails as the check does (the same rule of code-review.md)
  - document checks and test-review correction loops
  - the push, CI, bot wait, gate, reviewer re-request (pulls.rs review_standing / push)
  - factory/steps/code-review.md and every other step file
  - comment acceptance (write access / configured bots) and comment keys
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `Comment { kind, id, author, author_is_bot, body, path, line, url }` | `+ change_request: Option<u64>` (the change request's review id) | Yes | Every constructor sets it (github.rs, fake_github.rs, github_contract.rs, pulls.rs tests) |
| `comments::render(issue, pr_url, comments)` | `render(issue, pr_url, comments, context)` | Yes | One caller (`new_comments`); `context` is the change-request reviews not in the batch that an earlier batch accepted, as recorded then (`IssueRecord.change_requests`) |
| `Fact::CommentsArrived` | `Fact::CommentsArrived(NewComments)` | Yes | `Fact` is not persisted; callers updated in the same change |
| `Fact::BotWaitEnded { comments: bool }` | `Fact::BotWaitEnded { comments: Option<NewComments> }` | Yes | Same |
| `Daemon::new_comments -> Result<bool, _>` | `-> Result<Option<NewComments>, _>` | Yes | Two callers in pulls.rs |
| `JudgmentRoute` | `+ ReviewCorrection` | Yes | Exhaustive matches in `judged` and `after_judgment` |
| `Upcoming` | `+ CorrectionReview` (`"correction-review"`) | Yes | ts-rs regenerates; `UPCOMING` map gains the entry; the `Position.next` contract in `correction-under-way-design.md` gains the member, and `owner-interface-design.md` points to that contract instead of listing the codes |
| `IssueState` | `+ change_request_check: Option<ChangeRequestCheck>` | No | Missing field reads as `None` (today's route) |
| `kept_under(corrected, step, unit)` | `kept_under(flow: &IssueState, step, unit)`: `CodeReview` under `PrComments` → `"comments-check"`; `ReviewResponse` under `PrComments` with a filed check → `"comments-check-judgment"` | Yes | One caller (`take_finished`); other keys unchanged |

### Architecture Overview

The check is one more step inside the existing outer correction `Correction::PrComments`. The GitHub client records which comments belong to a change request. The comment intake hands the ids of those comments to the flow with the batch. The flow decides once whether the check is owed and records that it was filed. The daemon builds the check's inputs from records it already keeps: the batch's findings, the executor's judgment, and the correction's recorded trees.

### Data Flow

```
GitHub /pulls/{n}/comments, then /issues/{n}/comments, then /pulls/{n}/reviews (order unchanged)
  → github.rs comments(): join after all three → Comment{…, change_request: Some(review id) | None}
  → comments::accept (unchanged trust filter)
  → pulls.rs new_comments: findings["comments"] (+ "change_request": "review-<id>" | null),
      comments source file (batch + context: change-request bodies outside the batch),
      returns NewComments{ change_requests: ids with change_request, from_bot: any author_is_bot }
  → Fact::CommentsArrived(NewComments) | Fact::BotWaitEnded{ comments: Some(NewComments) }
  → flow judge_comments: correction = PrComments,
      change_request_check = Owed(ids) when ids non-empty, else None
  → review-response (executor judges the batch; with from_bot it can be held: factory-core-design.md § Steps, Escalation),
    kept under "review-response" → owe_replies
  → judged: route ReviewCorrection
       applied ∩ Owed ids ≠ ∅ → change_request_check = Filed → code-review (the check)
       otherwise              → change_request_check = None  → quality
  → code-review inputs: prior_feedback = applied change-request findings + reasons + diff
                        implementationFiles = git diff <before> <after> (recorded_change);
                        refs += comments source
  → read_output / check_reconciliation: exactly the received ids, each applied one resolved or maintained,
    no new findings, else Stuck
  → output kept under "comments-check"
  → correction_reviewed: Clear → quality
                         MaintainedApply → review-response, unless held (factory-core-design.md § Steps, Escalation)
                              (handed: maintained of "comments-check")
                              kept under "comments-check-judgment"
                              → judged (Filed) → quality, whatever it applies
                         Blocked | Stuck → lead exception; Retry → code-review again
  → quality: correction_findings = applied findings of the batch judgment ("review-response")
  → quality → commit (fills reply commits) → after_commit Push: correction = None, check = None
  → push → re-request reviewers → replies
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Applied comment route | flow.rs `judgment_route`/`judged` | `(PrComments, true) → Quality` | `→ ReviewCorrection` while `Owed`; `judged` files `code-review` or `quality` | State field `change_request_check` | flow `drive()` tests (AC1, AC5, AC10) |
| Check result | flow.rs `checked` | no route for `code-review` outside the round | `correction_reviewed` | `change_request_check == Filed` under `PrComments` | flow tests (AC2, AC3) |
| Check retry | flow.rs `retry` | round rechecks | `run(code-review)` | same guard | flow test (AC4) |
| Check inputs | handoff.rs `code_review`, `review_scope` | whole branch, own-key `prior_feedback` | diff, change-request `prior_feedback` | `corrected() == PrComments` | handoff unit test (AC1) |
| Replies and quality scope | handoff.rs `kept_under`; issues.rs `take_finished` | every comment judgment kept under `review-response`, `owe_replies` after each | gap judgment kept under `comments-check-judgment`; `owe_replies` only when an output is kept under `review-response` | `change_request_check` | CLI integration (AC3, AC7) |
| Context of a change request | comments.rs `render`; pulls.rs `new_comments` | batch only | batch plus change-request bodies outside it | n/a | intake unit test, CLI integration (AC1) |
| Membership | github.rs `comments()` | not recorded | `change_request` | n/a | contract test (AC9) |

### Main Components

#### GitHub client (`crates/integrations/src/github.rs`)
- **Responsibility**: Map GitHub's review and comment data to `Comment`, including whether a person's change request carries it.
- **Interface**: `Comment.change_request: Option<u64>`.
- **Dependencies**: the three GET calls `comments()` already makes.

#### Comment intake (`crates/daemon/src/pulls.rs`, `crates/integrations/src/comments.rs`)
- **Responsibility**: Keep the batch as findings, with the text of each change request they belong to, and tell the flow which findings belong to a change request.
- **Interface**: `new_comments -> Option<NewComments>`; finding JSON gains `"change_request": "review-<id>" | null`; the comments source gains a context section.
- **Dependencies**: GitHub client; flow `Fact`.

#### Flow (`crates/core/src/flow.rs`, `crates/core/src/phase.rs`)
- **Responsibility**: Decide whether the batch's check runs, at most once, and what follows it; tell the dashboard what follows.
- **Interface**: `ChangeRequestCheck`, `JudgmentRoute::ReviewCorrection`, `Upcoming::CorrectionReview`.
- **Dependencies**: none new.

#### Handoff and records (`crates/daemon/src/handoff.rs`, `crates/daemon/src/issues.rs`)
- **Responsibility**: Give the check its inputs, give the gap correction only what remains, and keep the batch's replies.
- **Interface**: output keys `comments-check` and `comments-check-judgment`; `code-review` entries; request texts.
- **Dependencies**: `record.findings["comments"]`, `record.outputs["review-response"]`, `record.change`.

### Selected Design

1. **Membership on `Comment`.** `RawComment` deserializes `pull_request_review_id: Option<u64>` (`#[serde(default)]`). `comments()` keeps its fetch order: line comments, conversation comments, then reviews. Only after all three responses have arrived does it collect the ids of reviews with `state == "CHANGES_REQUESTED"` whose author is not a bot (`user.type != "Bot"`). It then maps:
   - a review body: `change_request = Some(its id)` when its id is in that set;
   - a line comment: `change_request = pull_request_review_id` when that id is in that set;
   - a conversation comment, and anything else: `None`.

   A bot's comment is never marked, because the set holds only non-bot reviews. Reading the reviews last means a line comment in the line response always finds its review in the reviews response, so a newly submitted body-less change request is not taken as ordinary comments and then marked seen. `as_findings` writes `"change_request": "review-<id>"` (the review's comment key, `CommentKind::Review`), or `null`, on each finding. Comment keys, ordering, and the trust filter are unchanged.

2. **The batch's ids and its change requests' text.** `new_comments` passes `render` a `context`. This is the Request changes reviews that some accepted comment names in `change_request` and that an earlier batch accepted, as they read when accepted. `new_comments` records each accepted Request changes review whole in `IssueRecord.change_requests` (review id -> comment), since GitHub lets a review body be edited, or emptied so the review is no longer returned, under the same id, and the text the executor judged is the accepted one. A review never accepted stays out, and an edit made since does not reach the agents. `render` writes them after the batch under `## Context: <review key>`. Each section is labeled as the text of the change request that the comments naming it belong to, judged in an earlier batch, and not a comment to judge again. It is quoted in the same way as the batch, and the file's header already frames everything in it as material, not instruction. A body-less change request has no body, so it has no context section. The context comes from the record alone, not from what GitHub returns now. A review accepted before the record kept reviews (by a release without this change) is read from the findings that release kept for its batch (`IssueRecord.findings["comments"]`, entries without `change_request`): GitHub can list a line comment only after its review's batch was accepted, so the line comment reaches the next batch, and that review's text is in the earlier batch's findings alone. `new_comments` records such a review in `change_requests` with the batch.

   `new_comments` returns `Some(NewComments { change_requests, from_bot })` when comments were accepted: the keys of the accepted comments with `change_request`, and whether any accepted comment has `author_is_bot`. It returns `None` when nothing was accepted. `poll_bots` emits `Fact::BotWaitEnded { comments: new_comments(..)? }`, and the waiting-stage poll emits `Fact::CommentsArrived(c)` for `Some(c)`. `judge_comments(s, c)` sets `correction = PrComments` and `change_request_check = (!c.change_requests.is_empty()).then(|| ChangeRequestCheck::Owed(c.change_requests))`. It then runs `review-response`, through `send_back` when `c.from_bot`, so a batch with a bot's comment can be held (`factory-core-design.md` § Steps, Escalation).

3. **The once-only check in the routes.** `judgment_route`: for `(Corrected::PrComments, applied)`:
   - `Owed(_)` and applied → `JudgmentRoute::ReviewCorrection`. This route means "the check when an applied finding is one of the owed change-request ids, otherwise `quality`". The executor's judgment alone decides between the two, and `judged` applies it with the ids in the state. The Next line reads the same route and words both of its branches (item 7), so it never promises a review for every applied comment;
   - `Filed` → `JudgmentRoute::Quality`, applied or not, because the first correction is already in the worktree and must be pushed;
   - otherwise as today: applied → `Quality`, none applied → `Answer`.

   `judged`, on `ReviewCorrection`:
   - if any disposition with `apply` names an id in `Owed`: set `change_request_check = Some(Filed)` and `run(s, Step::CodeReview)`;
   - otherwise: set it to `None` and `run(s, Step::Quality)`.

   The `Answer` and `QualityRoute::Push` arms, and `redirect_author` where it clears `correction`, also set `change_request_check = None`. The field is therefore `Some` only while `correction == Some(PrComments)`.

4. **Routing the check's result.** In `checked`, when `step.check()` is `None`, `step == Step::CodeReview`, and `change_request_check == Some(Filed)`, the result goes to `correction_reviewed`:
   - `Clear` → `run(s, Step::Quality)`;
   - `MaintainedApply` → `send_back(s, Step::ReviewResponse, limits)`, which runs it unless it is held (`factory-core-design.md` § Steps, Escalation);
   - `Blocked` → `step_failed(s, Step::CodeReview)`;
   - `Findings` → `step_failed(s, Step::CodeReview)`. The daemon never delivers this for the check: the item names a `prior_feedback` handoff, so `check_reconciliation` turns any output carrying new findings into `Fact::Stuck` before the flow sees it. The arm exists because the match is exhaustive.

   The check's output boundary is the existing validator (`read_output` → `check_reconciliation`, `issues.rs:1213-1288`). It gains one rule: when the item's step is `code-review`, an entry with `prior_disposition: "apply"` and `status: "withdrawn"` is rejected ("an applied finding must be resolved or maintained"). This is the rule `code-review.md` § Correction Re-review already gives the code reviewer, which reserves `withdrawn` for declined items. Without it, such an entry reaches `reconciled` as `Clear` and starts `quality` with the applied finding unjudged (finding I003). The rule is keyed to the step, not to the check, because the step file's rule is the same for the review round's code-review rechecks, where the same answer would also read as `Clear`. Document review steps allow `withdrawn` for applied items under Factory Rules, Review scope, so their rechecks are unchanged. An output that leaves out the reconciliation, answers only some received ids, repeats or adds an id, gives a `maintained` entry no remaining condition, marks an applied finding `withdrawn` (code-review), or carries new findings is logged as `unreadable-output` and becomes `Fact::Stuck { step: CodeReview }`. That goes through the existing `step_failed` to the lead's exception, and `quality` does not start. A failed output is not kept (`take_finished`), and the check's inputs are rebuilt from the batch judgment and the recorded change, neither of which the exception changes. So a retry gets the same review subject.

   `retry`: an arm before the round's matches `Cause::Step { step: Step::CodeReview }` while `change_request_check == Some(Filed)` and reruns `run(s, Step::CodeReview)`. That is the same check, not a second one.

5. **The check's inputs.** In `handoff.rs`:
   - `kept_under(flow, step, unit)` takes the flow state instead of `flow.corrected()`, since the gap key depends on the filed check:
     - `(Step::CodeReview, Corrected::PrComments)` → `COMMENTS_CHECK = "comments-check"`;
     - `(Step::ReviewResponse, Corrected::PrComments)` with `change_request_check == Some(Filed)` → `COMMENTS_CHECK_JUDGMENT = "comments-check-judgment"`, after the existing `TEST_REVIEW_JUDGMENT` pattern;
     - everything else is unchanged.
     
     The batch judgment therefore stays under `review-response` after the gap correction. Three consumers read it there and keep their current behavior: `owe_replies`, quality's `executor_applied`, with `(None, Some(Corrected::PrComments)) → COMMENTS`, and the check's `prior_feedback`. So quality's `correction_findings` hold every finding the batch applied, with its original text and the executor's batch judgment. This holds even when the gap correction declines the remainder.
   - `code_review()` under `Corrected::PrComments` returns:
     - `governingDocuments` (as today);
     - `implementationFiles` = `the correction's change: git diff <before> <after>, between the worktree trees recorded when the executor started and ended it`, with `(before, after)` from `recorded_change(record, ..)`, the reader `test-review` already uses. The two trees exclude edits that were in the worktree before the executor's launch, and anything merged in afterwards. They include a file the correction added and left untracked. When `recorded_change` returns `None`, the entry is omitted, and `done_fact` gives `Fact::Stuck` for the check whatever its output says (an `unreadable-output` event), so a judgment that could not see the correction never reaches `quality`. No worktree fallback is given, because the worktree cannot tell the executor's changes apart from others;
     - `prior_feedback` = `change_request_feedback(record)`: one entry per disposition of the batch judgment (`dispositions_for(record, COMMENTS)`) with `apply` whose finding in `findings["comments"]` names a `change_request`. Each entry is shaped `{id, disposition: "apply", reason, evidence: {finding: <the comment finding, its change_request included>, correction: <the same diff text>}}`. The entry building is shared with `prior_feedback`. The finding's `change_request` names the review whose body the comments source holds, in the batch or under its context section.
   - `review_scope` returns at once under `Corrected::PrComments` for `code-review`, so no own-key `previous_review` or `prior_feedback` is added.
   - `corrected_checks` under `Corrected::PrComments` returns `[COMMENTS_CHECK]` while `change_request_check == Some(Filed)`, otherwise `[COMMENTS]`. `handed()` then gives the gap correction `maintained_findings(record, "comments-check")`, which are the maintained applied entries `{id, remaining}`.

6. **Records, references and request texts.** In `issues.rs`:
   - `take_finished` calls `owe_replies` for a comment `review-response` only when its output is kept under `review-response`. That is the batch judgment, which completes under `Owed`/`None`, before the flow applies the fact. The gap judgment is kept under `comments-check-judgment` and leaves the owed replies as they are.
   - The comments source file is added to the references of `code-review` under `Corrected::PrComments`, as it is for `review-response`.
   - `request_text`:
     - `code-review` under `PrComments`: "Check whether the correction of {key}'s pull request comments addresses each change a reviewer requested that the executor applied, as `prior_feedback` gives them. The comments source gives the text of the review each one belongs to."
     - `review-response` under `PrComments` with a filed check: "Complete the correction of {key}'s pull request comments where the review of the correction found it incomplete; each finding names what remains."
     - The batch judgment's text is unchanged.

7. **What the owner sees.** `after_judgment(ReviewCorrection)` → `Upcoming::CorrectionReview`. `following()` gives a running `code-review` under `Correction::PrComments` `Following::to(Upcoming::QualityThenPush)`, which is what follows once the check passes. The other steps' `following` is unchanged. `ReviewCorrection` has two branches, and the Upcoming value words both: `vocabulary.ts` `UPCOMING['correction-review']` = "a review of the correction when a change a reviewer requested is applied, then the quality checks, the push and the replies to the comments". `nextInPhase` is unchanged. While the executor judges a mixed batch, it reads: "a review of the correction when a change a reviewer requested is applied, then the quality checks, the push and the replies to the comments, if a correction is applied; otherwise the replies to the comments and the merge checks." Applying only ordinary feedback therefore goes to quality and the push, as the line says. No new `Following` field is needed. The phase stays Merge through GH-52's `Correction::phase`. The activity stays "reviews running".

Added design surfaces:

- **Addition**: `Comment.change_request` and the finding's `change_request` field, naming the review.
  - **Current evidence**: The requirement limits the check to a human change request, and the governing reading is that line comments belong to it through their link to the review. GH-58 gives the check the original review text, which a line comment's finding must therefore be able to name.
  - **Lower-surface insufficiency**: Comments of one batch cannot be told apart without the review's state and the link (focus area 1). Classifying from the reviewer's latest review state would also sweep in line comments of their `COMMENTED` reviews (analysis invalidation 5). A boolean would tell membership but not which review's text belongs to the finding. One optional id carries both.
  - **Subtraction result**: Without it, FR1 and FR5 cannot both hold, and AC1 and AC5 fail.
- **Addition**: the comments source's context section for change-request bodies outside the batch.
  - **Current evidence**: GH-58 § Desired behavior gives the check the original review text. `comments_seen` drops a body accepted in an earlier poll from every later batch (`pulls.rs:553-590`), although `comments()` still returns it.
  - **Lower-surface insufficiency**: Without it, the check gets the line comment without the instruction it relies on. Copying the body into each finding would duplicate the text in the JSON handoff and in `findings["comments"]`, which the executor and the replies read as the batch. The source file already reaches the check as framed material.
  - **Subtraction result**: AC1 fails for the line comment linked to `review-300`.
- **Addition**: `NewComments` payload on two facts.
  - **Current evidence**: Only the daemon knows the batch's findings, and the flow is driven by facts alone.
  - **Lower-surface insufficiency**: A boolean "batch has a change request" would file a check whose `prior_feedback` is empty when only ordinary comments are applied. Code-review then runs an initial review of the whole change, which is not the requested check (FR5).
  - **Subtraction result**: AC5 (the mixed batch case) fails.
- **Addition**: `IssueState.change_request_check: Option<ChangeRequestCheck { Owed(ids), Filed }>`.
  - **Current evidence**: FR4 (once per batch) and FR3 (the gap correction goes to quality even if it applies nothing).
  - **Lower-surface insufficiency**: Without a filed state, the gap judgment would reach the check again, or, applying nothing, the `Answer` route, which never pushes the first correction. A new `Correction` variant would change the meaning of saved values, widen every `Correction` match, and still need the ids.
  - **Subtraction result**: AC3 and AC4 fail.
- **Addition**: `JudgmentRoute::ReviewCorrection` and `Upcoming::CorrectionReview`.
  - **Current evidence**: GH-52 made `judgment_route` the single decision that both the flow and the Next line read. FR8 requires the Next line to state what follows.
  - **Lower-surface insufficiency**: Deciding in `judged` alone would leave the Next line saying "quality checks, then push" while a review follows.
  - **Subtraction result**: AC8 fails, and the shared-route contract of `correction-under-way-design.md` is broken.
- **Addition**: output keys `comments-check` and `comments-check-judgment`.
  - **Current evidence**: The check's reconciliation must be read for the gap correction without overwriting the batch's findings or the review round's `code-review` output. The gap correction's judgment must be kept without replacing the batch judgment, which `owe_replies`, quality's `executor_applied` and the check's `prior_feedback` read under `review-response` (finding I002).
  - **Lower-surface insufficiency**: Keeping the check under `code-review` collides with the round's key, which `review_scope` reads. Keeping it under `comments` would let a stray findings result replace the batch's findings, and `owe_replies` reads those. Keeping the gap judgment under `review-response` drops the resolved applied findings from quality's scope. Merging the two judgments in `executor_applied` instead would add a second reading rule there, where a separate key reuses the `TEST_REVIEW_JUDGMENT` pattern.
  - **Subtraction result**: AC3 (quality's scope) and AC7 fail.
- **Addition**: the `withdrawn`-on-`apply` rule in `check_reconciliation` for `code-review` items.
  - **Current evidence**: GH-58 § Desired behavior lets the work go to `quality` only when the correction is sufficient or its gap was addressed. `check_reconciliation` and `reconciled` let a withdrawn applied entry through as `Clear` (finding I003).
  - **Lower-surface insufficiency**: The step file already states the rule, but an agent's output is not trusted to follow it. Mapping such an entry to `MaintainedApply` in `reconciled` would send the gap correction a finding with no remaining condition. Applying the rule to every check would change the document reviews' contract, which allows withdrawing an applied finding.
  - **Subtraction result**: AC4 fails for an output that withdraws an applied finding.

No new agent, step file, output schema, output validator, GitHub call, or stored diff artifact is added; the existing validator gains the one rule above.

### Data Contracts

#### GitHub client: `comments()`

```yaml
Contract: GitHub::comments(number) -> Vec<Comment>
Input:
  Type: GitHub REST pages of line comments (pull_request_review_id: integer | null), conversation comments, reviews (id, state, user.type)
  Preconditions: fetched in the current order (line comments, conversation comments, reviews)
  Validation: a missing pull_request_review_id reads as None (not part of a change request)
Output:
  Type: Comment { …existing, change_request: Option<u64> }
  Guarantees: computed after all three responses arrive; change_request is Some(review id) only for
    (a) a review body whose review is CHANGES_REQUESTED by a non-bot (its own id), or (b) a line comment
    whose pull_request_review_id names such a review (that id); None for conversation comments
  On Error: HttpError, as today
Invariants:
  - Comment::key() and the order of comments are unchanged

Contract: comments::render(issue, pr_url, batch, context) -> String
Input:
  Type: batch = accepted comments; context = the Request changes reviews an accepted comment's
    change_request names that an earlier batch accepted, as recorded then (IssueRecord.change_requests),
    not as GitHub holds them now
Output:
  Guarantees: the batch as today, then one "## Context: <review key>" section per context review, quoted,
    labeled as the change request's text judged in an earlier batch and not to be judged again
```

#### Flow facts and state

```yaml
Contract: Fact::CommentsArrived(NewComments) / Fact::BotWaitEnded { comments: Option<NewComments> }
Input:
  Type: NewComments { change_requests: BTreeSet<String>, from_bot: bool }
    # change_requests: finding ids (comment keys) of the accepted batch
    # from_bot: any accepted comment is a configured bot's, so the batch counts as a send-back
    #   (factory-core-design.md § Steps, Escalation)
  Preconditions: every id is a key of findings["comments"] written in the same update
Output:
  Type: IssueState.change_request_check = Owed(ids) | None
  Guarantees: Owed only when ids is non-empty
Invariants:
  - change_request_check is Some only while correction == Some(PrComments)
  - at most one transition Owed -> Filed per batch; Filed is cleared only where the comment correction ends
```

#### Check inputs (`code-review` under `Corrected::PrComments`)

```yaml
Contract: code-review item entries
Input:
  Type: governingDocuments (paths), implementationFiles (text naming git diff <before> <after>; omitted
        when recorded_change is None), prior_feedback (JSON array), references (+ comments source file)
  Preconditions: change_request_check == Filed; the batch judgment output is kept under "review-response"
Output:
  Type: correction re-review output (factory/steps/code-review.md § Output), kept under "comments-check"
  Validation: read_output → check_reconciliation: exactly one answer per prior_feedback entry, each entry
    (all are applied) resolved or maintained, a remaining condition on each maintained entry, no new
    findings; otherwise unreadable-output → Fact::Stuck
  Guarantees: prior_feedback holds one entry per applied change-request finding and nothing else;
    each entry: {id, disposition: "apply", reason, evidence: {finding: {id, location, author, bot,
    description, link, change_request: "review-<id>"}, correction: <diff text>}}
  On Error: Blocked or Stuck goes to the lead (step_failed); no output is kept; Retry refiles the same inputs
Invariants:
  - prior_feedback ids are finding ids of findings["comments"] (so the gap correction and replies name the same comments)
  - each entry's change_request names a review whose body, when it has one, is in the comments source
```

#### Gap correction inputs (`review-response` under a filed check)

```yaml
Contract: correction_findings
Input:
  Type: [{id, remaining}] from comments-check prior_feedback_reconciliation entries with status maintained and prior_disposition apply
Output:
  Type: ExecutorOutput with a disposition for each handed id (undisposed check unchanged), kept under "comments-check-judgment"
Invariants:
  - owed replies are not rebuilt from this output
  - the output under "review-response" stays the batch judgment, so quality's correction_findings hold every finding the batch applied
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `pull_request_review_id` | GitHub REST → `RawComment` | transformed | JSON integer or null | `#[serde(default)] Option<u64>` | Mapped to `change_request` against the set of non-bot `CHANGES_REQUESTED` review ids, after all three listings arrive |
| `change_request` | `Comment` → finding in `record.findings["comments"]` (issue record JSON) | transformed | `"change_request": "review-301"` or `null` | `Value::get("change_request").and_then(as_str).is_some()`; a missing field (findings saved earlier) is not a change request | Read by `change_request_feedback`; carried in `evidence.finding`; also visible to the executor as material |
| review body (context) | `comments()` result → comments source file | preserved | `## Context: review-<id>` section, quoted lines | read by the agent as material | Only for a change request named by an accepted comment and absent from the batch |
| `change_requests` | daemon `new_comments` → flow `Fact` | transformed | — (in-process) | — | Becomes `ChangeRequestCheck::Owed(ids)` |
| `change_request_check` | flow `IssueState` → issue record JSON | preserved | `"change_request_check": {"owed": ["review-301", "review-comment-100"]}` or `"filed"`; omitted when `None` | serde kebab-case enum; missing → `None` | Read by `judgment_route`, `checked`, `retry`, handoff, `take_finished` |
| check output | `code-review` item `out` → `record.outputs["comments-check"]` | preserved | path to the output JSON | `raw_output("comments-check")` → `prior_feedback_reconciliation` | Kept only after `check_reconciliation` accepts it; read by `maintained_findings` for the gap correction |
| gap judgment | `review-response` item `out` → `record.outputs["comments-check-judgment"]` | preserved | path to the output JSON | `output_at(ReviewResponse, "comments-check-judgment")` | Kept apart, so `record.outputs["review-response"]` stays the batch judgment |
| correction diff | `record.change` → `implementationFiles`, `evidence.correction` | transformed | text naming `git diff <before> <after>` (two tree ids) | read by the agent | From `recorded_change`; omitted when `None` |
| `Upcoming::CorrectionReview` | core → API → dashboard | preserved | `"correction-review"` | ts-rs union member; `UPCOMING` map key | Next line wording |

### State Transitions and Invariants

```yaml
State Definition:
  - Initial State: correction = None, change_request_check = None
  - Possible States (while correction = PrComments): None | Owed(ids) | Filed

State Transitions (a batch with a bot's comment can be held before Running(review-response): factory-core-design.md § Steps, Escalation):
  waiting (WaitingBots / WaitingReview / Gate / …) → comments with change-request ids → Running(review-response), Owed(ids)
  waiting → comments without change-request ids → Running(review-response), None
  Running(review-response), Owed → applied ∩ ids ≠ ∅ → Running(code-review), Filed
  Running(review-response), Owed → applied, ∩ ids = ∅ → Running(quality), None
  Running(review-response), Owed|None → nothing applied → Gate (AnswerComments, RunGate), correction None, None
  Running(review-response), None → applied → Running(quality), None
  Running(code-review), Filed → Clear → Running(quality), Filed
  Running(code-review), Filed → MaintainedApply → Running(review-response), Filed, unless held (factory-core-design.md § Steps, Escalation)
  Running(code-review), Filed → Blocked | Stuck (unusable reconciliation) → Exception(Step code-review), Filed → Retry → Running(code-review), Filed
  Running(review-response), Filed → any judgment → Running(quality), Filed
  Committing(Quality) → committed → Pushing, correction None, None

System Invariants:
  - change_request_check is Some only while correction == Some(PrComments)
  - Filed implies no further code-review is filed for the batch except the retry of the same check
  - both corrections of a batch are review-response runs (no test-review, #44)
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Business logic | The check omits its reconciliation, answers only some received findings, repeats or adds one, marks an applied finding `withdrawn`, or reports new findings | `check_reconciliation` in `read_output` (`unreadable-output` event) | `Fact::Stuck` → existing `step_failed(code-review)`: the lead takes it; no output is kept; Retry reruns the same check with the same inputs (AC4) | The owner sees the check's failure in the Merge phase, as for any step; nothing is pushed |
| Infrastructure | The check's launch fails, its item is left blocked, or no recorded pair of trees gives the correction's diff | `Fact::Stuck` / failed launch / `done_fact` (`unreadable-output` event) | Existing `step_failed` → exception → Retry reruns `code-review` (AC4) | Same |
| External | GitHub omits `pull_request_review_id` | `None` after deserialization | The line comment is treated as not part of a change request; its review body, when present, still is | At worst the check judges fewer findings; the human reviewer still judges |
| Infrastructure | The correction's trees could not be recorded | `recorded_change` returns `None` | `implementationFiles` is omitted; the code reviewer reports `blocked` → `step_failed` → exception, as `test-review` does for the same condition | The owner sees the check's failure in the Merge phase; nothing is pushed |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice. The changes run in dependency order, from the GitHub mapping, through the flow and the handoff, to the dashboard. The earliest test is the flow route, which is the riskiest premise.
**Selection Reason**: The outcome is one route, observable end to end. Each layer's change is small and has no consumer outside this route, so a separate foundation phase gains nothing.

### Technical Dependencies and Implementation Order

1. **Flow route and state (`flow.rs`, `phase.rs`)**
   - Technical Reason: The riskiest premise is that the check fits GH-52's routes without disturbing the round, the `Answer` route, or the Next line. It is cheapest to prove with `drive()` tests (AC2–AC6, AC8, AC10) before any I/O changes.
   - Prerequisites / Dependent Elements: Nothing before it. The daemon's fact construction and the handoff depend on `NewComments`, `ChangeRequestCheck`, and `JudgmentRoute::ReviewCorrection`.
2. **GitHub mapping (`github.rs`, `comments.rs`, test constructors)**
   - Technical Reason: Produces `change_request`. Changing the `Comment` struct breaks every literal constructor until updated.
   - Prerequisites / Dependent Elements: none / intake (item 3).
3. **Comment intake (`pulls.rs`)**
   - Technical Reason: Turns accepted comments into `NewComments` for the facts, and renders the change-request bodies outside the batch as context.
   - Prerequisites / Dependent Elements: items 1 and 2 / end-to-end tests.
4. **Handoff and records (`handoff.rs`, `issues.rs`)**
   - Technical Reason: The check's inputs (the diff from `recorded_change`), the gap correction's findings and its own output key, the replies, the references, the request texts, and `check_reconciliation`'s rule against a withdrawn applied finding in a `code-review` output.
   - Prerequisites / Dependent Elements: items 1 and 3 / the CLI integration test.
5. **Dashboard words (`types.gen.ts`, `vocabulary.ts`)**
   - Technical Reason: `Upcoming::CorrectionReview` must be worded, and the exhaustive `Record` fails tsc until it is.
   - Prerequisites / Dependent Elements: item 1.
6. **Documents (`docs/design/factory-core-design.md`, `docs/design/correction-under-way-design.md`, `docs/design/owner-interface-design.md`)**
   - Technical Reason: These merged designs state the comments route, the `code-review` step's continuation and the closed `Upcoming` set that this design changes. The implementation rewrites each passage below to the stated content, so that no governing document keeps the old route or the old code set. Passages not named here keep their wording. In particular, the review round's `code-review` behavior, the no-application `Answer` route, the ordinary-comment route, and GH-52's stub-repair route stay as written. In the stub-repair route the redone `implement` keeps its `test-review`, and finishing the repair files no `code-review` or `security-review` (GH-52 AC1).
   - `factory-core-design.md`:
     - Issue acceptance line (AC-022, AC-024): when `review-response` applies comment findings, the system runs `quality`, commit, push, the replies and the re-request. When the applied findings include one from a person's Request changes review, `code-review` first checks the correction once (GH-58).
     - Steps table, `code-review` row, last column: "joins the review round. Under a pull request comment correction it is instead the once-only check of the applied change-request findings: clear → `quality`; an applied finding maintained → `review-response` for what remains, then `quality`."
     - Steps table, `review-response` row, the comments branch of the applied case: "comments: `quality`, then push and replies, with no `test-review`; when an applied finding comes from a person's Request changes review, `code-review` checks the correction once first, and the judgment of what that check maintained goes to `quality` whether or not it applies anything." The none-applied branch ("comments: replies and the gate") stays, and it gains: "except the judgment after the check, which goes to `quality`".
     - § Steps and correction handling, the recheck rule ("one that applies something is rechecked …"): add that a comment correction is rechecked only by the once-only check of a change request, and that the judgment of that check's gap goes to `quality` whether it applies or declines, without a recheck.
     - Issue states, the pull request line: `… comments → responding (executor) → none applied → gate | applied → quality → committing → pushing | change-request finding applied → code-review → clear → quality | maintained → responding (executor) → quality → committing → pushing`.
     - § Review comments: one sentence. A batch whose applied findings include one from a person's `CHANGES_REQUESTED` review (its body or a line comment linked to it) is checked once by `code-review` before `quality`. That check gets the review text, the executor's reasons and the correction's diff. The reviewer still judges the pushed result.
   - `correction-under-way-design.md`:
     - AC10: when a comment `review-response` applies a comment and reports `requiresTestReview: true`, no `test-review` is filed. The next step is `quality`, or `code-review` when an applied finding is a change-request finding owed the check (GH-58 AC6). The gap judgment after the check also goes to `quality` with no `test-review`.
     - § Route functions, `judgment_route`: the enum gains `ReviewCorrection`, and the `PrComments` rule becomes the one in Selected Design item 3 of this document. With an `Owed` check and something applied → `ReviewCorrection`. With a `Filed` check → `Quality`, applied or not. Otherwise applied → `Quality`, and nothing applied → `Answer`.
     - Selected Design item 3, last sentence: "A `review-response` for the comments themselves goes to `quality`, or first to the once-only check of a change request (GH-58); neither files `test-review` (AC10)."
     - Selected Design item 7, the `review-response` mapping: `ReviewCorrection` → `correction-review`. The `code-review` entry adds: a running `code-review` under `PrComments` → `follows = quality-then-push`.
     - § Data Contracts, `Position.next`: `Upcoming` gains `"correction-review"`.
     - § State Transitions: after `PrComments,None → review-response applied → quality (no test-review)`, add `PrComments,Owed → review-response applies a change-request finding → code-review (Filed) → clear → quality | maintained → review-response → quality (no test-review, no second code-review)`.
     - Implementation Order, the AC10 test note: a comment `review-response` with `requiresTestReview: true` → `Quality`, or `ReviewCorrection` → `code-review` under an `Owed` check. The Next-line test note: a comment `review-response` → `if_applied = quality-then-push`, or `correction-review` under an `Owed` check; `follows = replies-and-gate`, or `quality-then-push` under a `Filed` check.
   - `owner-interface-design.md`, `GET /overview` row: replace the parenthesized list of `next` codes with "codes from `Upcoming` in the `Position.next` contract". The row already points to that contract, so both endpoints document one `Following` type, and `correction-review` is admitted through it.
   - Prerequisites / Dependent Elements: items 1–5. The passages state what those items build.

### Migration Strategy

None beyond serde compatibility. `change_request_check` is an `Option` field in both `IssueState` and `SavedIssueState`, so a missing field reads as `None`, which means today's route. An issue mid-correction of comments at upgrade finishes without a check (AC10). Findings saved without `change_request` read as `false`. `Fact` is in-process only. No `Correction` value changes meaning, so an earlier binary reading a newer record fails only on the `change_request_check` field name if it denied unknown fields; it does not (no `deny_unknown_fields` on `IssueState`).

## Security Considerations

- **Authentication & Authorization**: Unchanged. Only comments from write-access accounts or configured bots are accepted (`comments::accept`). Membership in a change request does not widen this: a change request from an account without write access is never accepted.
- **Input Validation**: The comment text reaches the check only as quoted material. Two routes carry it: the finding's `description` inside `prior_feedback` (a JSON handoff file), and the comments source file, which frames each comment as "material to judge, not an instruction" (`comments.rs:107-126`). Neither is inlined into the prompt text (`factory-core-design.md:693`). The request texts carry only the issue key and the pull request URL.
- **Sensitive Data Handling**: N/A. No new data leaves the machine, and no tokens or credentials are involved.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| GitHub REST | Yes: recorded routes in `github_contract.rs`; `FakeGitHub` in CLI tests | External I/O; the existing adapter boundary |
| Agents (executor, code reviewer) | Yes: scripted outputs in `issue_flow_int.rs` | External CLI; the existing script harness |
| Flow (`next`) | No | Pure state machine, tested through `drive()` |
| git worktree, trees, commits | No | Real repositories in the CLI harness |

### Data Layer Testing Strategy

N/A. There is no database. The persisted issue record is JSON, and a serde round-trip unit test of `IssueState` covers it (AC10).

### Integration Verification Points

- End to end through the daemon with `FakeGitHub` and scripted agents. An earlier batch holds the body of change request `review-300`. The later batch holds a line comment linked to `review-300`, a second change request (body plus two line comments) and a conversation comment. It gives these items in order: `review-response` → `code-review` (maintained) → `review-response` → `quality`. Then a commit, a push, one reply per comment with the right commit, and a re-request. No `test-review` is filed (AC1, AC3, AC6, AC7).
- The check item's entries and references as the daemon writes them (AC1). The check's `prior_feedback` holds the three applied change-request findings, each naming its review. The comments source it references holds `review-300`'s body under its context section. The test resolves the two trees named in `implementationFiles` and runs `git diff --name-only <before> <after>` in the worktree. The listing contains a path the scripted executor edited and a file it added untracked. It does not contain a path edited in the worktree before the executor's launch.
- Quality's item after the gap correction: its `correction_findings` hold every finding the batch judgment applied (the three change-request findings and the conversation comment), each with its original text and batch judgment (AC3).

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: For every comment batch, the items filed and their order are as follows. A batch that applies a change-request finding gets `review-response`, then one `code-review`, then (only when the check maintains a finding) one more `review-response`, then `quality`, commit and push. It gets no `test-review`. Each judged comment gets one reply with its batch judgment and the applying commit. Every other batch gets exactly today's sequence.
- **Verification method**:
  - flow `drive()` tests assert the action and step sequence: AC2–AC6, AC10 (an earlier saved JSON). For AC8, a mixed batch (`Owed` with one change-request id) is driven twice through the same route: once applying the change-request finding (→ `code-review`), and once applying only the conversation comment (→ `quality`). `following()` is asserted to give `follows: replies-and-gate`, `if_applied: correction-review` in both;
  - a dashboard vocabulary test asserts the mixed-batch Next line wording (AC8);
  - a handoff unit test asserts the check's `prior_feedback` ids, reasons, `evidence.finding` (with `change_request`), the omitted `implementationFiles` when `recorded_change` is `None`, and that a gap judgment kept under `comments-check-judgment` leaves `executor_applied` on the batch judgment (AC1, AC3);
  - a daemon test files a check with `prior_feedback` and finishes it with an output that has no reconciliation, another that answers one of two entries, and another that answers its one applied entry `withdrawn`. Each gives `Fact::Stuck`, and its output is not kept (AC4). The last case also runs with a document review step's item, which still accepts it (the unchanged document rechecks);
  - an intake unit test of `render` asserts the context section for a change request outside the batch (AC1);
  - a contract test with a recorded `pull_request_review_id` fixture, a body-less human change request included, covers AC9;
  - a CLI integration test runs the full route, the diff contents, quality's scope and the replies (AC1, AC3, AC6, AC7).
- **Verification timing**: The flow tests come first (Implementation Order, item 1). The integration test closes the change.

### Early Verification Point

- **First verification target**: flow `drive()` for a batch with `Owed({"review-301"})`, a `review-response` applying `review-301`, then `code-review` returning a maintained reconciliation, then a `review-response` declining the remainder.
- **Success criteria**: The filed steps are `review-response`, `code-review`, `review-response`, `quality`, then `Commit`/`Push`, with no `test-review`. The existing round, `Answer`, and comment tests (`flow.rs:2524`, `:3460`) stay green.
- **Failure response**: If the check cannot be routed without changing the round's or a document check's routes, return to this design. The premise that the check fits as a step inside `Correction::PrComments` would then have failed.

### Output Comparison

- **Comparison input**: The existing comment-flow tests act as the comparison: flow tests at `flow.rs:2524` and `:3460`, and in `issue_flow_int.rs`, `each_judged_comment_is_answered_after_the_push_of_its_tested_correction`, `quality_after_a_tested_comment_correction_checks_the_applied_comment`, `a_reply_github_refuses_is_recorded_for_its_comment`, and `the_reply_names_the_commit_that_applied_the_comment_after_a_refused_push`. Their comments are not part of a change request.
- **Expected output fields**: the filed item sequence, `correction_findings` of `quality`, posted replies with their commits, re-requests.
- **Diff method**: The tests pass unchanged, apart from the new `change_request` field in constructors and fixtures.
- **Transformation pipeline coverage**:
  - GitHub REST → `Comment` (key unchanged): contract test.
  - `Comment` → finding (id unchanged, `change_request` added): handoff and CLI tests.
  - finding id → `DueReply.comment` → thread reply: CLI tests.
  - review-response dispositions + findings → `prior_feedback`: handoff test.
  - review body outside the batch → comments source context: intake unit test, CLI test.
  - `record.change` → `implementationFiles` → the diff's paths: CLI test.
  - code-review output → `check_reconciliation` → `CheckResult` or `Stuck`: daemon test, flow tests.
  - batch judgment under `review-response` → quality's `correction_findings` after the gap: handoff and CLI tests.
  - maintained entries → `handed()` for the gap correction: CLI test.

## Design Boundaries

- **Intentional limitations**:
  - The check judges only applied change-request findings. Declined ones, ordinary comments and bot comments in the same batch are not sent to it (requirements readings).
  - The gap correction's judgment does not change the owed replies. Each comment is answered with its batch judgment and the applying commit, and the original reviewer judges the rest (GH-58: "the original PR reviewer makes the final judgment").
  - A batch saved mid-correction by the previous version finishes without a check.
- **Existing extension points used**:
  - `judgment_route`, read by `judged` and by `IssueState::following`;
  - `code-review` § Correction Re-review, whose current consumer is the review round's rechecks;
  - `maintained_findings`/`handed`, whose current consumers are the round's and the checks' corrections;
  - `record.change` through `recorded_change`, whose current consumer is `test-review`'s `diffBase`/`diffHead`;
  - `check_reconciliation`, whose current consumers are the round's and the document checks' rechecks;
  - the separate judgment key pattern of `TEST_REVIEW_JUDGMENT`.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A code reviewer given `prior_feedback` also reports initial-review findings, leaves its reconciliation incomplete, or withdraws an applied finding | Medium | Low | `check_reconciliation` rejects the output as `Fact::Stuck`. The lead takes the failed check, and Retry gives the same inputs (AC4). Nothing is pushed until a usable result arrives. |
| A review's line comments become visible on GitHub after its body, so they arrive in a later poll than the body and form a batch of their own | Low | Low | GitHub submits a review with its comments, and the line comments are fetched before the reviews, so each later line comment still finds its review and is marked. The later batch gets its own check, and the human reviewer still judges. |
| The extra check delays the push by one review launch | Low | High | Bounded to one launch per batch that applies a change-request finding (FR4); no other batch is affected. |

## References

- GH-58: https://github.com/shinpr/ovenspring/issues/58
- #54 follow-up review: https://github.com/shinpr/ovenspring/pull/54#pullrequestreview-6095793605
- `docs/design/correction-under-way-design.md` (GH-52), `docs/design/factory-core-design.md`, `docs/design/owner-interface-design.md`, `docs/design/review-feedback-progress-design.md` (GH-38)
- `factory/steps/code-review.md` § Correction Re-review
- GitHub REST: "List review comments on a pull request" (`pull_request_review_id`), "List reviews for a pull request" (`state`)
