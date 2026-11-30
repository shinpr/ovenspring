# Issue-Wide Review Counts Design Document

## Overview

Sending work back to its author (the lead's `redesign` or `replan`, or the owner's words revising earlier work) no longer restarts a review's counts. Each document check and the code/security review round keep their round count for the whole issue. The owner's `limits.review_rounds` compares against that count, and the round written on each filed item (which the dashboard shows) is that count. A finding a review has already maintained keeps that maintained correction across a send-back. The review reconciles the finding against the rewritten or rebuilt work before anything else, so a second maintain of the same finding stops the issue. Findings a review raises for the first time on rebuilt work start their own maintained count. A test review's count belongs to one task. It continues when the owner revises that same task (a small issue's implementation). The next task, a redone task and a replacement plan's tasks are new work with their own counts.

## Background and Context

### Prerequisite ADRs

None. No ADR governs the issue flow's counters.

### Requirement Convergence

- **Outcome**: Sending work back to its author does not restart its review counts: the review round limit and the maintained-twice stop count over the whole issue, and the round the dashboard shows reflects that count (GH-87, requirements record `convergence.outcome`).
- **Non-Goals**: None stated.
- **Left open by the owner**: None.

The issue's cause, in the owner's words (GH-87 § Problem): "Each redesign gives the same finding a fresh allowance." The requirements record's interpretation, which this design builds on: counts are kept per review over the whole issue, not summed across different reviews. Moving to the next task's test review is not a send-back, and that review starts its own count. An owner revision (`owner_revised`) is a send-back. The lead's `retry` of an unsettled review is not a send-back and keeps its current behavior.

### Standards and Assumptions

#### Applicable Standards
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`, `cargo test --workspace` `[explicit]`. Source: `.github/workflows/ci.yml`.
- [x] `flow::next` is a pure function of `IssueState`, `Fact` and `Limits`, so every count that steers a stop lives in `IssueState` `[implicit]`. Evidence: `crates/core/src/flow.rs:next`. Confirmed: Yes.
- [x] A persisted type keyed in JSON is serialized as a string (`Review`: `#[serde(try_from = "String", into = "String")]`, `crates/core/src/output.rs:513-560`) `[implicit]`. Confirmed: Yes.
- [x] State written by earlier versions needs no migration and no compatibility `[explicit]`. Source: `docs/prd/oven-spring-product-wide-prd.md` § Future / Out of Scope (the owner's words on GH-81).
- [x] The owner's round limit lets a review's first run through and stops its next counted run: `check()` never compares, `recheck` compares the incremented round, and `a_document_review_past_the_owners_round_limit_goes_to_the_lead` (`flow.rs:2852`) runs the first design review at `review_rounds: Some(0)` and stops its recheck. The settings accept zero (`dashboard/src/app/settings/sections.tsx`) `[explicit]`. Confirmed: Yes.
- [x] Design sync is not under the round limit because it never re-reviews: its author's judgment ends the check (`judgment_route`: `Corrected::Check(Check::DesignSync)` → `Cleared`), as `docs/design/review-feedback-progress-design.md` FR1 states `[explicit]`. Confirmed: Yes.

#### Assumed Behaviors
- [x] A review identifies "the same finding" only by reconciling it: a run given `prior_feedback` returns one `prior_feedback_reconciliation` entry per received ID, and only such a run can return `MaintainedApply` (`output.rs:found`, `reconciled`). A run without prior feedback reports new findings (`factory/steps/code-review.md` § prior_feedback; `test-review.md`, `security-review.md`). Design effect: a maintained count carries across a send-back only into a run that reconciles the same findings. Confirmed: Yes.
- [x] A document check's run after a send-back reconciles its earlier findings only when its author's latest output judged them. `review_scope` withholds prior feedback only from test, code and security reviews (`handoff.rs:691-694`). Every other check whose last output had findings or a maintained finding receives `prior_feedback` built from that output and the dispositions in its author's latest output (`handoff.rs:705-716`, `prior_feedback` 188-218, `dispositions_for` 146). The lead's `redesign`/`replan` aimed at the open check's own document keeps the correction (`redirect_author` keep branch), so the author judges the findings again. An owner revision (`owner_revised` → `start_over`), or a redesign while a later document's check is open, reruns the author with no open correction: `author_findings` hands it nothing, its output (empty `dispositions`) replaces the one that judged the maintained finding, and the next run of the check gets no `prior_feedback` (plan-review I001). Design effect: an author run with no open correction, whose document's counted check carries a maintained finding, receives that check's maintained findings (Selected Design, carried check). Confirmed: Yes (code).
- [x] A test review continues across a send-back only when the send-back keeps its task. A test review's exception has no document, so `redirect_author` starts over (`flow.rs:1870-1888`). After a redesign or replan, the new plan's `decompose` (`Fact::Planned`, `flow.rs:1020-1032`) replaces `tasks` with new work, and tasks that passed earlier are not rerun (`docs/design/replacement-work-plan-design.md` AC-1; `issue_flow_int.rs:a_redesign_after_a_blocked_task_runs_only_the_replacement_plan_and_reviews_the_whole_change`). The owner's revision of a small issue's implementation is the exception: `owner_revised` accepts `Step::Implement` for `Scale::Small` (`flow.rs:1902-1912`), `Stage::is_revisable` allows it while the test review or its correction runs (`flow.rs:247-271`), and the rerun implementation files the same task's test review again through `executed` with no `Fact::Planned`, but only when it reports `requiresTestReview: true` (`test_review_follows`). A revision that adds no integration or E2E tests reports `false` (`factory/steps/implement.md` § Output) and goes to quality (plan-review I002). Today every entry is filed as round 1 without prior feedback (`review_round <= 1`). Design effect: the test-review count ends when its task's test review clears or a plan's tasks are replaced, not at entry. Confirmed: Yes.
- [x] A test review given `prior_feedback` only reconciles: it writes `prior_feedback_reconciliation` and does not repeat the initial review (`factory/steps/test-review.md` § Step 1, § Output). The executor's judgment of its findings is kept under `test-review-judgment` (`handoff.rs:32`, `judgment_key` 128-134), which the rerun `implement` does not write. Design effect: a test review that carries a maintained finding across the owner's revision reconciles first and then reviews the revised implementation in full, as the round does. Confirmed: Yes (code); the flow test and the handoff unit test in Verification Strategy prove it.
- [x] The executor's judgment of a round's findings stays readable across a send-back and a rebuild. Round findings are judged under the `review-response` output key. Test-review judgments are kept under their own key (`handoff.rs:judgment_key`, `TEST_REVIEW_JUDGMENT`), and the daemon removes no outputs on a send-back. `retry` already rechecks a kept-twice round from the same dispositions (`flow.rs:retry`). Design effect: the reconciliation after a rebuild reuses the existing recheck handoff. Confirmed: Yes (code); the end-to-end handoff is the Early Verification Point.
- [x] After `round_converged`, a fresh round (`start_round`) starts only after a rebuild that follows a send-back. `quality_route` returns `Round` only when `correction` is `None` (`flow.rs:1282-1289`), and after convergence the comment correction routes to `Push`. Confirmed: Yes.
- [x] At an `Unsettled` code-review exception, `Position.feedback` names the reviews in `round.correcting`, or else in `round.maintained` (`crates/core/src/phase.rs:414-433`). `retry` refiles `round.correcting` when it is non-empty, and `round.maintained` otherwise (`flow.rs:retry`). A kept-twice stop leaves `correcting` empty (`file_rechecks` took it). Design effect: a refused round puts the reviews it would have filed in `round.correcting`, and `retry` can tell a refused round from a kept-twice stop. Confirmed: Yes.

#### Quality Assurance Mechanisms
- [ ] Rust offline gate (fmt, clippy `-D warnings`, test, deny, machete). Config: `.github/workflows/ci.yml`. Covers: `crates/core`, `crates/daemon`, `crates/cli` tests. Status: `adopted`.
- [ ] Dashboard checks (`pnpm run check:all`). Status: `noted (no dashboard code changes)`.

### Problem to Solve

When work goes back to its author, `redirect_author` and `start_over` zero `attempts` and `review_round` and replace `round` with `Round::default()`. In addition, `check()` resets `review_round` and `attempts` on every entry, and `start_round` sets `round.number = 1` and `kept = 0`. So after a redesign or replan, every review starts again at round 1 with a fresh maintained allowance. The owner's round limit and the maintained-twice stop never bound the issue, and the dashboard shows a re-review as a first review.

### Current Challenges

- `review_round` and `attempts` are single scalars shared by whichever check is open. Other checks run between a send-back and the return to the same review (design review, then design sync, plan review and test reviews), so one scalar cannot carry a review's count (codebase analysis, invalidations).
- `review_round` and `round.number` also act as signals. `redirect_author` reads `review_round > 1` as "the check was rechecking". `handoff::review_scope` reads `filing.round <= 1` as "first review of a new subject", in which case the review gets no prior feedback. A review given prior feedback writes only its reconciliation, so a rebuilt change must still get a review without prior feedback to be reviewed in full.
- The round's maintained count is per correction loop: a recheck reconciles only the findings its loop started with. After a rebuild, the round's first reviews raise new findings, so a count carried into them alone would join unrelated findings.

### Requirements

#### Functional Requirements

- FR1: A send-back (`redesign`, `replan`, `owner_revised`) leaves each counted review's round count unchanged, and keeps an applied finding's maintained correction against the next run that reconciles that finding.
- FR2: Each run the flow files for a counted review advances that review's issue-wide round count. The counted reviews are every document check except design sync, each test review (per task), and the code/security round. The issue's first run of a review always runs. On a later run, when `limits.review_rounds` is `Some(l)` and the run would make the count exceed `l`, the issue goes to the lead (`Cause::Unsettled`) instead, and the count does not advance. Design sync is neither counted nor stopped.
- FR3: When a review reconciles, after a send-back, an applied finding it had already maintained, and maintains it again, the issue goes to the lead (`Cause::Unsettled`). This holds whatever stage the send-back interrupts: the maintained review's correction, its quality run, or its recheck in flight. After a send-back, the round of a rebuilt change first reconciles the findings that its earlier loop maintained, then reviews the rebuilt change in full. A test review whose task the send-back kept does the same. Findings that full review raises start their own maintained count.
- FR4: The round on each filed review item, and the number of the `review-round-ended` event, is the review's issue-wide round count. When the lead retries a run the limit refused, that run is filed as the next round after the last one filed.
- FR5: A test review's count belongs to one task. It ends when that task's test review clears and when a plan's tasks are replaced. So the next task, a redone task and a replacement plan's task each get a first review, and the owner's revision of a small issue's implementation continues its count.

#### Non-Functional Requirements

None beyond the existing gates. The change adds a small persisted map and one persisted set, and no runtime cost of note.

## Acceptance Criteria (AC) - EARS Format

### Round limit over the whole issue

- [ ] **When** a document check's recheck is refused by `limits.review_rounds` and the lead's `redesign` (or `replan`, for the plan review) sends the document back, the next run of that check after the author's rewrite shall file `exception` with `Cause::Unsettled { step: <that check> }` instead of the check.
- [ ] **When** the code/security round's recheck is refused by `limits.review_rounds`, then the lead sends the work back and the rebuild's quality run passes, the flow shall file `exception` with `Cause::Unsettled { step: code-review }` instead of the round's next run. `Position.feedback` shall name the reviews that run would have filed.
- [ ] **If** `limits.review_rounds` is `Some(0)`, **then** each review's first run on the issue shall run, and its next run (a recheck, or its run after a send-back) shall file `exception` instead.
- [ ] **When** the round's Design Doc correction runs design sync with `limits.review_rounds = Some(1)`, design sync shall run, whatever runs it had before.
- [ ] **If** no limit is set, **then** a review continues its count without any stop (`limits.review_rounds = None`).

### Maintained-twice stop over the whole issue

- [ ] **When** a document check's re-review maintains an applied finding once, the lead sends the document back, and the check's run after the rewrite maintains a received finding, the flow shall file `exception` with `Cause::Unsettled { step: <that check> }`.
- [ ] **When** the round's re-review maintains applied finding A once and the work is sent back, then after the rebuild's quality run passes, the flow shall first file only the reviews that maintained A. Their inputs shall carry `prior_feedback` with A. **If** that run maintains A, **then** the flow shall file `exception` with `Cause::Unsettled { step: code-review }`.
- [ ] **When** that reconciliation resolves A, the flow shall file every review of a fresh round with no `prior_feedback`, `previous_review` or `change_to_review`. **When** that round raises finding B and B's first re-review maintains it, the flow shall file `review-response`, not `exception`.
- [ ] **When** the round's re-review maintains applied finding A once, the executor applies A again, and the owner revises the work while the recheck of A is filed, then after the rebuild's quality run passes the flow shall first file the review that rechecks A, with `prior_feedback` holding A. **If** that run maintains A, **then** the flow shall file `exception` with `Cause::Unsettled { step: code-review }`.
- [ ] **When** the round's first re-review has review R1 maintain applied finding A while review R2 of the same re-review is still running, and the owner revises the work before R2 ends, then after the rebuild's quality run passes the flow shall first file only R1, with `prior_feedback` holding A. **If** that run maintains A, **then** the flow shall file `exception` with `Cause::Unsettled { step: code-review }`.
- [ ] **When** a document check maintains applied finding A once and the owner revises that document while its correction or recheck runs, the author's rerun shall receive A in `correction_findings`, and the check's next run shall carry `prior_feedback` holding A with the author's new disposition. **If** it maintains A, **then** the flow shall file `exception` with `Cause::Unsettled { step: <that check> }`. The same holds when the lead's `redesign` sends the issue to an earlier document while that check is open.
- [ ] **When** a small issue's test review maintains applied finding A once and the owner revises the implementation while the test review's correction or recheck runs, the test review filed after the rerun implementation, whether it reports `requiresTestReview` `true` or `false`, shall carry `round` equal to its previous count plus one and `prior_feedback` holding A. **If** it maintains A, **then** the flow shall file `exception` with `Cause::Unsettled { step: test-review }`. **If** it resolves A, **then** the flow shall file the test review again as the next round with no `prior_feedback`, and its new findings start their own maintained count.

### Shown round

- [ ] **When** a review runs after a send-back, the item filed for it shall carry `round` equal to that review's previous issue-wide count plus one. For example, a design review that ran rounds 1 and 2 and then went back to its author is filed as round 3, and the dashboard shows "again (round 3)".
- [ ] **When** the round's carried reconciliation filed as issue-wide round n resolves A, the flow shall record `review-round-ended` with round n and zero findings, and the full round's end shall carry round n+1.
- [ ] **When**, with `limits.review_rounds = Some(1)`, a design review runs round 1, its recheck is refused, the lead redesigns, the run after the rewrite is refused, and the lead retries, the design review shall be filed as round 2.

### Test reviews and unchanged behavior

- [ ] **When** a replacement plan's first task reaches its test review, with `limits.review_rounds = Some(1)` and the earlier plan's first task's test review having run, the test review shall be filed as round 1 with no `prior_feedback`.
- [ ] **When** the work moves to the next task, that task's test review shall be filed as round 1.
- [ ] **When** the lead's `retry` answers a round stopped by a maintained finding, the round's maintained count shall start again from zero, and the refiled reviews shall not advance the round's count (as today).

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/flow.rs` | `IssueState`, `SavedIssueState`, `Round`, `filing`, `check`, `checked`, `check_cleared`, `recheck`, `start_round`, `recheck_round`, `reviewed`, `round_progress`, `round_converged`, `redirect_author`, `start_over`, `retry` |
| Existing | `crates/daemon/src/handoff.rs` | `review_scope`'s initial rule |
| Existing | `crates/cli/tests/issue_flow_int.rs` | Scripted end-to-end proof of the reconciliation after a rebuild |
| Existing | `docs/design/factory-core-design.md` | AC-021 (104) and AC-036 (108), the review round paragraph (422), the findings paragraph (424), Issue states (455) |
| Existing | `docs/design/review-feedback-progress-design.md` | Unsettled exits, `feedback` meaning and retry parity (FR1, Assumed Behaviors 40-41, AC 77-79 and 87, Main Components 202-206, Selected Design 229-236, Data Contracts › Position, State Transitions 276-284) |
| Existing | `docs/design/owner-interface-design.md` | `GET /overview` `feedback` sentence (230) |
| Existing | `docs/design/correction-under-way-design.md` | Test-review recheck rule (Fact Disposition `review_scope` row 154, flow diagram 220, Selected Design items 2 and 5, lines 304 and 314) |
| Existing | `docs/design/replacement-work-plan-design.md` | AC-5 (89), Selected Design `review_scope` (233), handoff unit test (397) |
| Existing | `docs/design/events-and-error-notices-design.md` | Event details › Review round (407) |

### Integration Points
- **Integration Target**: the daemon's filing (`issues.rs:file`, `request_text`), `handoff::review_scope` and `prior_feedback`, `history.rs:detail`, and `record_review_round`.
- **Invocation Method**: unchanged. They read `Filing.round`, `Action::RecordReviewRound { number }` and `record.flow`.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `flow.rs:filing` (734-751) | Single source of the shown round |
| `flow.rs:check` (916-921), `recheck` (1471-1480), `checked` (1403-1426), `check_cleared` (1454-1468) | Check counts and stops |
| `flow.rs:judgment_route` (1508-1525), `judged` (1527-1560) | Design sync clears on its author's judgment. The round's Design Doc correction re-enters design review (`DesignChecks`) |
| `flow.rs:start_round` (1611-1622), `recheck_round` (1646-1657), `reviewed` (1671-1697), `round_progress` (1733-1758), `round_converged` (1761-1766) | Round counts and stops. `reviewed` accepts each review's result at once; `round_progress` counts a maintain only after every pending or queued review of the round has ended |
| `flow.rs:redirect_author` (1870-1888), `start_over` (1890-1897), `owner_revised` (1902-1912) | Send-backs |
| `flow.rs:retry` (1914-1960) | Lead's retry: `correcting` non-empty is a refused round, empty is a kept-twice stop |
| `output.rs:found`, `reconciled` (883-900) | Only a reconciling run can maintain a finding |
| `handoff.rs:review_scope` (686-735), `prior_feedback` (188-218), `judgment_key` (128-134) | Initial rule; prior feedback from the last output and the receiver's dispositions |
| `phase.rs:feedback` (414-433) | Reviews named at an unsettled round |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/core/src/flow.rs:redirect_author | Send-back on Redesign/Replan | transform | Round counts are not touched. The keep test still reads `review_round > 1` (per-subject, meaning unchanged), and the keep branch still sets `review_round = 0`. Both branches cap maintained counts at one (see Selected Design). `attempts` is removed. Tests stay valid except where they assert a filed round after the send-back. | crates/core/src/flow.rs:1870-1888 |
| crates/core/src/flow.rs:start_over | Author starts over (redesign/replan without carried correction, owner revision) | transform | It still clears the correction, the check, the per-subject `review_round` and the round state of the earlier build. It leaves `IssueState.unreconciled` (the round reviews that owe a reconciliation, recorded when their maintain was accepted) untouched, and sets the `Round` count's `kept` to 1 when that set is non-empty and to 0 otherwise (Counting rules, `start_over` row). So the send-back carries the same reviews whatever stage it interrupts. `a_new_plan_after_a_failed_review_round_goes_through_its_own_checks_to_a_fresh_round` keeps its route, because its round has no maintained count; its filed round becomes the issue-wide count. | crates/core/src/flow.rs:1890-1897, owner_revised 1902-1912 |
| crates/core/src/flow.rs:check | Entry into a check resets its count | transform | Entry still sets the per-subject `review_round = 1` and `check`. For a counted check it admits the run against the issue-wide count (first run never refused). No count is reset at entry. The test review's count ends when its test review clears and at `Fact::Planned` (FR5). An entry that finds the test review's maintained count at 1 starts its carried reconciliation. | crates/core/src/flow.rs:916-921, 1020-1032 |
| crates/core/src/flow.rs:start_round | Fresh review round after a rebuild | transform | With `unreconciled` empty, as today: `round.number = 1` and every review is filed, after the round's run is admitted. With `unreconciled` non-empty, `round.reconciling` is set and only those reviews are filed first, as a recheck. | crates/core/src/flow.rs:1611-1623 |
| crates/daemon/src/handoff.rs:author_findings, corrected_checks | An author run without an open correction gets no findings | transform | With `IssueState::carried_check(step)` set, the author is handed that check's maintained applied findings, as for an open correction. Everything else unchanged. | crates/daemon/src/handoff.rs:313-360, 461-470 |
| crates/daemon/src/issues.rs:done_fact | A completed document output is checked for undisposed findings only for `review-response` or while `flow.correcting()` | transform | Also checks them when `IssueState::carried_check(step)` is set, so an author rerun that leaves a carried finding without a disposition is `Fact::Stuck` (`unreadable-output`, "no disposition for …") and its output does not replace the one that judged it. Everything else unchanged. | crates/daemon/src/issues.rs:1182-1204 |
| crates/core/src/flow.rs:test_review_follows | Test review follows only on `requiresTestReview` | transform | Also follows when the `TestReview` count has `kept >= 1` (outside a round correction). | crates/core/src/flow.rs:1218-1220 |
| crates/daemon/src/handoff.rs:review_scope | Round number also decides whether code/security/test reviews get prior feedback | transform | Initial-ness reads `IssueState::first_review(step)` instead of `filing.round`. A rebuilt change's full round (a replacement plan's included) and a new task's test review stay initial. The carried reconciliations (the round's and the test review's) are not initial and get `prior_feedback` from the existing path. This replaces the `filing.round` rules that `correction-under-way-design.md` (test review: `round > 1`) and `replacement-work-plan-design.md` (code/security: round 1 is initial) state; both are updated (step 4). | crates/daemon/src/handoff.rs:686-735; handoff test a_rounds_first_code_review_is_initial_and_its_recheck_gets_the_dispositions (handoff.rs:966) |
| crates/core/src/flow.rs:filing | Displayed round and request text | transform | `Filing.round` reads the issue-wide count for counted reviews. The dashboard, request text, history and event numbering follow with no code change of their own. | crates/core/src/flow.rs:734-751; crates/daemon/src/issues.rs:~859,~888; crates/daemon/src/history.rs:1016; dashboard/src/lib/vocabulary.ts:385,1046-1050 |
| dashboard/src/app/settings/sections.tsx:831 | Owner-facing limit wording | preserve | "After this many review rounds or CI fixes on one issue…" now matches the behavior. No wording change. | dashboard/src/app/settings/sections.tsx:831; docs/GUIDE.md:234,373; docs/design/distribution-design.md:245 |
| crates/core/src/flow.rs:retry | Lead's Retry resets kept / fix_ci_round | preserve | Retry resets the round's maintained count (except for a run the limit refused, which keeps it) and `fix_ci_round` as today, and routes and selects reviews for `Unsettled { step }` exactly as for `Step { step }`. A refiled kept-twice run, and any retry of `Cause::Step`, does not advance a count, as today. A run the limit refused is filed as the next round, which is the number that run had reserved before this change. So the merged parity rule (`review-feedback-progress-design.md` AC at 87) narrows to routing and review selection (step 4). | crates/core/src/flow.rs:1914-1963; test ci_fixes_stop_at_the_owners_limit_and_the_leads_retry_starts_the_count_again (4127) |

## Design

### Change Impact Map

```yaml
Change Target: the issue flow's review counters (crates/core/src/flow.rs)
Direct Impact:
  - IssueState: new review_counts and test_review_carried; attempts removed; Round.kept removed; IssueState.unreconciled and Round.reconciling added; SavedIssueState follows
  - check, recheck, checked, check_cleared, start_round, recheck_round, reviewed, round_progress, round_converged, redirect_author, start_over, retry, filing, the Fact::Planned arm of next
  - IssueState::first_review (new method); handoff::review_scope uses it
  - IssueState::carried_check (new method); handoff::author_findings and corrected_checks use it, and issues.rs:done_fact's undisposed gate accepts it
  - executed's test_review_follows also follows a carried test-review finding
Indirect Impact:
  - Saved issue JSON shape (flow.review_counts, flow.unreconciled, flow.test_review_carried, flow.round.reconciling; attempts and round.kept gone)
  - Filing.round values, so item front matter `round`, request " (round N)", dashboard "again (round N)", history finding lines and "Review round N ended" all show the issue-wide count
No Ripple Effect:
  - Cause::Unsettled, exception routing, Position.problem/feedback derivation, Limits and config, fix_ci_round, the dashboard code, factory/ instructions and every agent-facing wording (the reconciliation uses the existing recheck handoff)
```

### Selected Design

**What carries a count across a send-back.** The round count of a review continues over the issue (the owner's limit counts review rounds on one issue). A maintained count is evidence about specific findings. It carries only into a run that reconciles those same findings, because only a run given `prior_feedback` can maintain a finding (Assumed Behaviors). This gives three cases:

- A **document check** reconciles its earlier findings on its first run after the rewrite, through the existing handoff. Its round count and maintained count simply continue. That handoff reads the dispositions from the author's latest output, so the author's rewrite must judge the carried findings. When no correction is open (an owner revision, or a redesign while a later document's check was open), the author is handed them as a **carried check**: `IssueState::carried_check(step)` returns the counted check of `step`'s document whose `kept >= 1`, when `check` and `correction` are `None`. `handoff` treats it as the corrected check for `author_findings` and `corrected_checks`, so the author receives that check's maintained applied findings in `correction_findings`, and `issues.rs:done_fact` checks `undisposed` for it as it does under an open correction, so the author must dispose of them. The flow is unchanged: `document_done` sees no open correction and enters the document's first check, which reconciles from those dispositions.
- The **code/security round** of a rebuilt change has to review that change in full, and such a review raises new findings. So each round review records that it owes a reconciliation when its maintain is accepted, and keeps that record until its next accepted result (`unreconciled`). A send-back carries exactly that record, whatever stage it interrupts. After the rebuild, they recheck first, with their prior feedback. A maintain there stops the issue. Once they resolve the applied findings they received, the full round runs, and its new findings start their own count. A code review may not mark an applied finding `withdrawn`: the existing validator turns that answer into `Fact::Stuck` (`docs/design/change-request-correction-check-design.md` § Selected Design, `check_reconciliation`), which goes to the lead and does not start the full round.
- A **test review**'s subject is one task. A redesign or replan replaces the plan's remaining tasks with new work, so its count ends there, and when the task's test review clears (FR5). The owner's revision of a small issue's implementation keeps the task. There the test review is in the round's position: the revised implementation needs a full review, and the maintained finding needs a reconciliation. So it does the same in two runs: it reconciles first (`test_review_carried`), then reviews the revised implementation in full. The reconciliation is owed whatever the revision changed, so `test_review_follows` also files the test review when the `TestReview` count has `kept >= 1`, even when the rerun reports `requiresTestReview: false`.

**State (all in `flow.rs`):**

1. `IssueState.review_counts: BTreeMap<Counted, ReviewCount>`, with `ReviewCount { rounds: u32, kept: u32 }`. `rounds` is the number of runs filed. `kept` is the number of consecutive corrections whose applied finding a reconciliation maintained.
2. `Counted`: `Check(Check)` for every check except `DesignSync`, serialized as the check's step name (`"prd-review"`, `"ui-spec-review"`, `"adr-review"`, `"design-verify"`, `"design-review"`, `"plan-review"`, `"test-review"`), and `Round`, serialized as `"review-round"`. `fn counted(check: Check) -> Option<Counted>` matches every `Check` exhaustively and returns `None` for `DesignSync`. Parsing rejects any other string.
3. `IssueState.unreconciled: BTreeSet<Review>`: the round reviews whose last accepted result maintained an applied finding. `reviewed` inserts a review on `MaintainedApply` and removes it on `Clear` or `Findings`; `Blocked` leaves it; the executor's judgment of the round removes a review whose finding it did not apply. It lives outside `Round` because `start_over` and `round_converged` replace `Round`. It is the only source a send-back reads, so no transient `Round` set (`maintained`, `correcting`, `pending`, `queued`), and no count that `round_progress` has not yet advanced, decides what carries.
   `Round.reconciling: bool`: this build's round is reconciling `unreconciled` before its full round. `start_round` sets it, and `round_progress` clears it when the reconciliation settles.
4. `IssueState.test_review_carried: bool`: the open test review is reconciling a maintained finding carried across a send-back that kept its task, and its full review follows. `Review` names only round reviews (`output.rs:513-519`), so the test review cannot share `unreconciled`.
5. The per-subject counters stay with their current lifecycle and meaning: `review_round` for the open check and `Round.number` for the build's round. They answer only "is this the first review of a new subject?" (handoff) and "was the check rechecking?" (`redirect_author`).
6. Removed: `IssueState.attempts` and `Round.kept`, which `ReviewCount.kept` supersedes.

**Counting helpers:**

- `admit(s, key, limits) -> bool`: if `rounds > 0`, `limits.review_rounds == Some(l)` and `rounds + 1 > l`, it returns `false` and changes nothing. Otherwise `rounds += 1` and it returns `true`. Every run the flow files for a counted review passes through it. A refused run files `exception(Unsettled { step })`.
- `maintained(s, key) -> bool`: `kept += 1` and returns `kept >= 2`.

**Counting rules:**

| Point | Per-subject counter | Issue-wide count |
|---|---|---|
| `check(s, c, limits)` | `check = Some(c)`, `review_round = 1` (as today) | No count is reset. `TestReview` whose count has `kept >= 1` (only a send-back that kept the task leaves it so): `test_review_carried = true`. Counted check: `admit`, or `exception(Unsettled { step: c.step() })` instead of `run`. `DesignSync`: not counted. `check` takes `limits`; `checked`, `check_cleared` and `judged` pass it on. |
| `recheck` | `review_round += 1` (as today, before the limit test) | `admit` replaces the `review_round > l` comparison |
| `executed` (`test_review_follows`) | – | Outside a round correction, the test review follows when the executor reports `requiresTestReview` or the `TestReview` count has `kept >= 1`. |
| `checked`, `MaintainedApply` | – | `maintained`: `true` gives `exception(Unsettled)`, otherwise `correct` |
| `check_cleared` | `check = None` | `kept = 0` (the loop settled). `rounds` kept, except for `TestReview`. `TestReview` with `test_review_carried`: the reconciliation settled, so `test_review_carried = false` and `check(s, TestReview, limits)` files the full review as the next round. `TestReview` otherwise: its task is done, so its count is removed before `next_task_or_redo`. |
| `Fact::Planned` (a plan's tasks replaced) | as today | The `TestReview` count is removed and `test_review_carried = false`. |
| `reviewed` (each round review's accepted result) | as today | `MaintainedApply`: insert the review into `unreconciled`. `Clear` or `Findings`: remove it. `Blocked`: unchanged. |
| `corrected_by_executor` (the executor's judgment of the round) | as today | `unreconciled` keeps only the reviews whose finding the judgment applied (`round.correcting`): a review whose maintained finding was declined owes no reconciliation, so no later send-back carries it without a disposition to reconcile from. |
| `start_round(s, limits)`, `unreconciled` empty | `round = Round { number: 1, .. }` (as today) | `admit(Round)`. If refused, `round.correcting` holds every review of the fresh round, and `exception(Unsettled { step: code-review })` replaces `file_reviews`. |
| `start_round(s, limits)`, `unreconciled` non-empty | `round.number` unchanged, `round.reconciling = true` | `admit(Round)`. `round.correcting = unreconciled` either way. If admitted, `file_rechecks`; if refused, `exception(Unsettled { step: code-review })`. |
| `recheck_round` | `round.number += 1` (as today) | `admit(Round)` replaces the `round.number > l` comparison |
| `round_progress`, maintained | – | `maintained(Round)`: `true` gives `exception`. `RecordReviewRound { number }` takes the `Round` count's `rounds.max(1)`. |
| `round_progress`, nothing left, `round.reconciling` | – | The reconciliation settled (every reconciling review cleared, so `unreconciled` is empty): `RecordReviewRound { number }` with the `Round` count's `rounds` (it ends with no findings, like a converged round, so every filed round number has its end), `Round` `kept = 0`, `round.reconciling = false`, then `start_round` (the full round). `round_progress` takes `limits`. |
| `round_settled` (nothing left to correct: `round_progress`, or the executor declining everything) | with `round.reconciling`: `start_round` (the full round); otherwise `round_converged` (`round = Round::default()`, push) | `Round` `kept = 0`, `unreconciled` cleared. `rounds` kept. A carried reconciliation never pushes: whether its findings resolve or the executor declines them, the rebuilt change's full round follows. |
| `redirect_author`, keep branch (the correction and its round continue) | as today, minus `attempts` | Each `kept` above 1 becomes 1, and the `Round` count's `kept` becomes 1 when `unreconciled` is non-empty (an uncounted maintain counts). `unreconciled`, `rounds` and `test_review_carried` untouched. |
| `start_over` (also `redirect_author`'s other branch) | as today, minus `attempts` | Each check's `kept` above 1 becomes 1. The `Round` count's `kept` becomes 1 when `unreconciled` is non-empty and 0 otherwise: the earlier build's round ends, and only the reviews in `unreconciled` carry into the rebuilt change. `unreconciled`, `rounds` and `test_review_carried` untouched. |
| `retry`, `Unsettled` of a check | `run(step)` as today | `kept >= 2` (a maintained stop): not counted, as today. Otherwise (the limit refused the run): `rounds += 1` with no limit test, then `run`. |
| `retry`, round reviews | as today | For `Unsettled` with `round.correcting` non-empty (a refused run), `rounds += 1` and `kept` unchanged: nothing was maintained, so a carried finding still stops at its next maintain. Otherwise `Round` `kept = 0` (replaces `round.kept = 0`) and the refiled reviews are not counted (as today). |

Capping `kept` at 1 on a send-back keeps the stop's meaning: a carried maintained finding stops the issue at its next maintain, whether the earlier loop had maintained it once or twice. The cap also keeps `kept >= 2` true only at the stop it caused, which is how `retry` tells a check's maintained stop from a refused run. A check counts its maintain when the maintain is accepted (`checked` calls `maintained`), so its `kept` already is the durable record. The round counts a maintain only in `round_progress`, after every review of the re-review has ended, so a send-back can find an accepted maintain that is not counted yet. Setting the `Round` count's `kept` from `unreconciled` counts that maintain at the send-back. A first maintain still uncounted becomes 1. A second maintain still uncounted would have been 2 and is capped to 1. Either way the reconciliation's next maintain makes it 2 and stops the issue, and no maintain gains a fresh allowance. With `unreconciled` empty, no review owes a reconciliation, and the rebuilt change's full round starts its own count at 0. The test review follows the same rule through its own count: its `kept >= 1` at entry starts the reconciliation, and a maintain there stops the issue. Only the lead's `retry` of that stop resets `kept` to zero first, as it does for any round today.

**Shown round:** `filing` returns `Some(review_counts[counted(check)].rounds.max(1))` for a counted check, and `Some(review_round.max(1))` for design sync (always 1, as today). For code/security reviews it returns `Some(review_counts[Round].rounds.max(1))` while `correction == Some(Correction::Round)`. Otherwise it returns `Some(1)`: the comment correction's once-only change-request check, which shows as round 1 today.

**First review of a subject:** `IssueState::first_review(step: Step) -> bool` returns `review_round <= 1 && !test_review_carried` for `TestReview`, and `!round.reconciling && round.number <= 1` for `CodeReview` or `SecurityReview`. `review_scope` replaces its `self.filing.round <= Some(1)` condition with `matches!(step, TestReview | CodeReview | SecurityReview) && r.flow.first_review(step)`. Retained reviews refiled by `rerun-check` keep `round.number > 1` and stay non-initial, as today. The carried reconciliation is never initial. Its last output for each review in `unreconciled` is the last run of it that ended: the run that maintained the finding, or a later recheck of that finding. A later recheck that resolved the finding leaves nothing to reconcile, and the full round reviews the rebuilt change. So `review_scope` hands `prior_feedback` with that finding and the executor's dispositions (`review-response` key), as `retry` does today. The test review's carried reconciliation gets its `prior_feedback` the same way, from the `test-review` output and the `test-review-judgment` dispositions.

**Added design surface:**

- **Addition**: `IssueState::carried_check(step)`, read by `handoff::author_findings`, `corrected_checks` and `issues.rs:done_fact`.
  - **Current evidence**: FR1 and FR3 for document checks under an owner revision or a redesign while a later document's check is open (plan-review I001). The reconciliation's dispositions come from the author's latest output, which an author run without findings replaces.
  - **Lower-surface insufficiency**: keeping the open correction on `owner_revised` covers only the open check's own document, not a later document's check. Reading dispositions from an earlier author output would add a second disposition source the daemon does not keep (outputs are replaced per key). Deriving the carried check from `review_counts` adds no state.
  - **Subtraction result**: without it, an owner revision gives a document check's maintained finding a fresh allowance.

- **Addition**: persisted `IssueState.review_counts` (map `Counted` → `ReviewCount`) and the `Counted` key type.
  - **Current evidence**: FR1, FR2 and FR4. Different checks run between a send-back and the return to the same check, and `Round` is replaced on send-back and on convergence.
  - **Lower-surface insufficiency**: no longer zeroing the scalars either resets the count at the next `check()` entry or sums it across reviews, which the requirements exclude (codebase analysis, invalidations). The flow cannot read item history (`next` takes only `IssueState`).
  - **Subtraction result**: without it, a send-back restarts the counts (the GH-87 outcome is unmet).
- **Addition**: `IssueState.unreconciled` and `Round.reconciling`, and the reconciliation they start after a rebuild.
  - **Current evidence**: FR3 and the owner's words ("the same finding"). A rebuilt change's round raises new findings, so the earlier maintained finding is identified only by a run that reconciles it.
  - **Lower-surface insufficiency**: carrying only `kept` into the full round joins unrelated findings (finding I001). Resetting `kept` gives the same finding a fresh allowance on every redesign. Handing the earlier findings to the full review as `prior_feedback` turns it into a reconciliation that reviews nothing else (`code-review.md` § prior_feedback). The alternative would change the review instructions. The carried recheck reuses the recheck path, its handoff and `retry`'s selection unchanged. Working out at the send-back which reviews owe a reconciliation, from `Round`'s transient sets and the `Round` count's `kept`, misses a maintain that `reviewed` accepted but `round_progress` has not counted yet (finding I001 of the third review). Only a record taken at acceptance holds at every stage. `Round.reconciling` is needed because the reconciliation empties `unreconciled` as it settles, and `round_progress` must then still start the full round.
  - **Subtraction result**: without `unreconciled`, either the stop joins unrelated findings, or a redesign or owner revision gives the same finding a fresh allowance. Without `Round.reconciling`, a settled reconciliation converges the round without the full review of the rebuilt change.
- **Addition**: `IssueState.test_review_carried`, and the test review's reconciliation before its full review.
  - **Current evidence**: FR1, FR3 and FR5 under the owner's revision of a small issue's implementation (`owner_revised`, `Scale::Small`). The same task's test review continues, and the revised implementation needs its full test review.
  - **Lower-surface insufficiency**: restarting the count at entry gives the same finding a fresh allowance and shows round 1 (finding I002 of the second review). Carrying only `kept` into the full review joins unrelated findings. A reconciliation alone leaves the revised implementation without the full test review it gets today. `ReviewCount.kept` cannot tell the reconciliation's clear from a normal recheck's clear, which both follow a maintain. `unreconciled` holds only round reviews.
  - **Subtraction result**: without it, the owner's revision of a small issue gives the test review's maintained finding a fresh allowance, or drops the full test review of the revised implementation.
- **Addition**: `IssueState::first_review(step)`.
  - **Current evidence**: `Filing.round` becomes issue-wide, and `review_scope` would otherwise hand the earlier change's feedback to a rebuild's full review.
  - **Lower-surface insufficiency**: `Filing.round` can no longer carry both meanings.
  - **Subtraction result**: without it, a rebuilt change's full round receives only a reconciliation, and the full review of the new subject is lost.
- **Removed**: `IssueState.attempts` and `Round.kept`, superseded by `ReviewCount.kept`.

### Data Contracts

```yaml
Contract: IssueState (saved as the issue record's `flow`)
Input/Output:
  review_counts: { "<counted>": { "rounds": u32, "kept": u32 } }   # e.g. {"design-review": {"rounds": 3, "kept": 1}, "test-review": {"rounds": 1, "kept": 0}, "review-round": {"rounds": 2, "kept": 1}}
  unreconciled: [ "<review>" ]    # e.g. ["code-review/1"]; round reviews whose last accepted result maintained an applied finding
  round.reconciling: bool          # true only while a rebuilt change's round reconciles unreconciled before its full round
  test_review_carried: bool       # true only while the test review reconciles a finding carried across the owner's revision of its task
  removed: attempts, round.kept
  unchanged: review_round (per-subject run of the open check), round.number (per-build run)
  On Error: a key that is not a known <counted> string ("design-sync" included) fails to load the record (as any malformed record)
Invariants:
  - No send-back changes a count's rounds; a send-back lowers a check's kept only from 2 to 1, and sets the Round count's kept as the rule below states
  - rounds counts filed runs of the review; the test review's count ends when its test review clears outside a carried reconciliation, and at Fact::Planned
  - kept >= 2 only from the maintained stop it caused until that review's next result (a retried run maintains again and stops, or clears)
  - a review is in unreconciled from its accepted MaintainedApply until its next accepted Clear or Findings, an executor judgment that applies none of its findings, or round_settled; no send-back changes unreconciled
  - at a send-back the Round count's kept becomes 1 when unreconciled is non-empty; start_over sets it to 0 otherwise, and redirect_author's keep branch only caps it at 1; only the lead's retry lowers that kept to 0 while unreconciled is non-empty (as retry resets kept today)
  - test_review_carried is true only from a test-review entry with kept >= 1 until that reconciliation clears or Fact::Planned
```

`IssueState::new` starts with an empty map, an empty `unreconciled` and `test_review_carried = false`. An absent key reads as `ReviewCount::default()`. `SavedIssueState` reads an absent `review_counts`, `unreconciled` or `test_review_carried` as empty, as it reads an absent `base_due`, and ignores `attempts` and `round.kept`. `unreconciled` is `#[serde(default, skip_serializing_if = "BTreeSet::is_empty")]`. `Round.reconciling` is `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`, like `Round.author_follows`. `test_review_carried` is `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`, like `Round.author_follows`. Records saved by earlier versions are out of scope (product-wide PRD).

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `review_counts[k].rounds` | flow → `Filing.round` → item front `round` | transformed | `round: <n>` in front matter; `" (round <n>)"` in the request | `Front.round: Option<u32>` (history.rs:724) | Was the per-subject count |
| `Filing.round` | → `history.rs:detail` → dashboard | preserved | `RunDetail.round` when > 1 | vocabulary.ts:385 | Shows the issue-wide count |
| `review_counts[Round].rounds` | flow → `RecordReviewRound.number` → `review-round-ended` event | transformed | `{"round": n, ...}` | vocabulary.ts:1046-1050 | Event numbering continues across a rebuild. Replaces the per-build `Round.number` that `events-and-error-notices-design.md` § Event details › Review round captures; the event's shape and its count of handed findings are unchanged |
| `round.reconciling`, `test_review_carried`, `review_round`, `round.number` | flow → `handoff::review_scope` via `first_review` | transformed | — | — | The carried reconciliations receive `prior_feedback`; a full round, a new task's test review and the full test review after a reconciliation stay initial |

### State Transitions and Invariants

```yaml
State Transitions:
  check open (rounds=n, kept=k) → lead redesign/replan → author rewrites → check entry: admit (stop if n+1 > limit, n unchanged); run reconciles its earlier findings; maintained with k>=1 → exception
  round review R's MaintainedApply accepted (other reviews of the re-review may still run; kept counted or not) → unreconciled={R}
  round (unreconciled={R}) → send-back at any stage → kept=1 → rebuild → quality pass → start_round: reconciling, admit; R rechecks with prior_feedback
    → maintained → kept=2 → exception
    → every received applied finding resolved (a declined one resolved or withdrawn) → unreconciled={}, kept=0, reconciling=false → review-round-ended (0 findings) → start_round: admit; every review filed initial (new findings, own kept)
    → code review marks an applied finding withdrawn → existing validator: Fact::Stuck → exception (Cause::Step), no full round
  round (unreconciled={}) → send-back → kept=0 → rebuild → start_round: admit; full round as today
  test review of task i clears (not reconciling) → count removed → next task j or a redone task → entry: round 1
  test review open → redesign/replan → Fact::Planned → count removed → replacement task's entry: round 1
  small issue: test review (rounds=n, kept=1) → owner revises the implementation → implement reruns → entry: test_review_carried, admit (round n+1), reconciles with prior_feedback
    → maintained → exception
    → resolved/withdrawn → test_review_carried=false, kept=0 → full test review (round n+2, initial; new findings, own kept)
System Invariants:
  - a counted review's shown round equals its issue-wide rounds
  - a maintained count crosses a send-back only into a run that reconciles the same findings
  - the full review of a new subject (rebuilt change, task) gets no prior feedback
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| Business logic | Limit already reached when a review is entered after a send-back | `admit` at the run | `exception(Unsettled)` without advancing the count; the lead takes it (`ask`, `retry`, …) | Owner hears from the lead instead of the issue cycling |
| Business logic | A carried finding maintained after the rebuild | `maintained(Round)` in `round_progress` | `exception(Unsettled { step: code-review })`, `Position.feedback` from `round.maintained` | Same |
| Data | Unknown `review_counts` key in a saved record | serde `try_from` | Load fails, as for any malformed record | None in supported use |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice in one module. Change the state and the counting together in `flow.rs`, and prove them with flow unit tests. Then switch the handoff's initial rule, prove the carried reconciliation end to end through the scripted CLI flow, and update the merged designs that state the replaced rules (step 4).
**Selection Reason**: one responsibility (`flow.rs`) owns every counter, and the handoff change depends only on `first_review`, `round.reconciling` and `test_review_carried`.

### Technical Dependencies and Implementation Order

1. **`Counted`, `ReviewCount`, `review_counts`, `unreconciled`, `Round.reconciling`, `test_review_carried`; removal of `attempts` and `Round.kept`** (`flow.rs`). This is the foundation for every counting point.
2. **`admit`, `maintained`, the counting points and `filing`** (table above). Depends on 1. `check`, `check_cleared`, `start_round` and `round_progress` gain `limits`.
3. **`IssueState::first_review` and `handoff::review_scope`**. Depends on 2, because `Filing.round` changes meaning at that point.
4. **Docs**: update the merged designs that state the replaced rules, keeping everything else in them:
   - `docs/design/factory-core-design.md`: AC-036 (108) and the findings paragraph (424) state four points: each review's rounds run over the whole issue; a maintained finding is reconciled first after a send-back and stops the issue if maintained again; design sync is not counted; and the first run always runs. AC-021 (104), the review round paragraph (422) and Issue states (455): after a build's quality and commit, the round's run is admitted against the limit (refused → `exception`); when reviews owe a reconciliation, only they recheck first, with `prior_feedback`, and the full round follows once they resolve; otherwise every review is filed at once, as today.
   - `docs/design/review-feedback-progress-design.md`: FR1, AC 77-79, Assumed Behaviors 40-41, Main Components 202, Selected Design 229-236 and Data Contracts › Position: `feedback` names the reviews the lead is addressing, which are the reviews with outstanding findings or the reviews whose run the limit refused. That covers a check refused at its entry after a send-back (`[step]`) and a refused round, whose `round.correcting` holds the reviews it would have filed. Structure, ordering, progress styling and follow behavior are unchanged. AC 87, Main Components 206 and State Transitions 281: retry of `Unsettled { step }` takes the same route and selects the same reviews as `Step { step }`. A limit-refused run is filed as the next round; a refiled kept-twice run keeps its number.
   - `docs/design/owner-interface-design.md` `GET /overview` (230): the `feedback` sentence takes the same meaning.
   - `docs/design/correction-under-way-design.md` (154, 220, 304, 314) and `docs/design/replacement-work-plan-design.md` (AC-5 at 89, `review_scope` at 233, handoff unit test at 397): `review_scope` decides initial from `IssueState::first_review`, not `filing.round`. AC-5 applies to the full review of the replacement plan's change. A carried reconciliation filed before it receives `prior_feedback`. AC-5's whole-change coverage, the new-task test review and the correction context and diff inputs are unchanged.
   - `docs/design/events-and-error-notices-design.md` § Event details › Review round (407): `RecordReviewRound.number` is the issue-wide `Round` count, and a settled carried reconciliation also records its end with zero findings.

### Migration Strategy

None. Earlier-version records need no compatibility (product-wide PRD, Future / Out of Scope).

## Security Considerations

N/A. No trust boundary, input or sensitive data changes. Only internal counter state changes.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---|---|---|
| Issue flow | No | `flow::next` is pure; the `drive()`/`at()` harness (`flow.rs` tests, ~2191) runs fact sequences |
| Daemon record for handoff | No (in-memory record, as handoff.rs:966) | `review_scope` reads `record.flow` |
| Agents in the end-to-end flow | Scripted (existing `issue_flow_int.rs` support) | Agent CLIs are the external boundary; the daemon, handoff and flow run real |

### Data Layer Testing Strategy

- **Schema dependencies**: `IssueRecord.flow` JSON (`crates/daemon/src/issues.rs`, `crates/core/src/flow.rs:IssueState`).
- **Test data approach**: a flow test round-trips an `IssueState` through serde with `review_counts` (`"test-review"`, `"review-round"`, a document check key), `unreconciled` and `round.reconciling`. A `"design-sync"` or unknown key fails to load.

### Integration Verification Points

- The carried reconciliation through the real handoff: a new `issue_flow_int.rs` test drives a round whose code review maintains finding A twice (kept-twice stop), then the lead's `redesign`, the rebuild, and the reconciliation. It covers both outcomes. (a) The reconciliation maintains A: the code-review item filed after the rebuild has `prior_feedback` holding A, and the next item is the exception. (b) The reconciliation resolves A: the following code-review items have no `prior_feedback` and the request shows the next round number, a new finding B goes to `review-response`, and B's first maintain files `review-response`, not `exception`.
- A document check carried across an owner revision: an `owner_channel_int.rs` test (the owner's change request through the conversation's `correct` action, as `a_change_asked_under_a_merge_request_sends_a_small_issue_back_and_its_report_follows_once_slack_answers`) has the design review maintain A once and the owner revise the design during its correction. The rerun design's item holds A in `correction_findings`; a rerun output without A's disposition is rejected (`unreadable-output` naming A, the earlier `design` output kept); the next design-review item holds `prior_feedback` with A and the design's new disposition, and its maintain files `exception` (`Unsettled { step: design-review }`).
- Filed item front matter `round` is otherwise covered through `Filing` in flow tests. `issue_flow_int.rs` already proves `Filing.round` reaching the front matter and events (`a_review_round_is_recorded_once_with_the_findings_it_hands_to_correction`, unchanged).

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: across any send-back, every counted review's round count continues. A maintained finding reaches the lead at its next maintain in a run that reconciles it. A finding first raised on rebuilt work starts its own count. The limit lets a review's first run through and stops a later run without advancing the count. Design sync is never stopped. Filed rounds equal the counts. A new subject's full review stays initial, and a test review's count belongs to its task.
- **Verification method**: flow unit tests per AC (fact sequences through `exception` → `redesign`/`replan`/owner revision/`retry`), asserting filed actions (`exception`, the item's round, `RecordReviewRound.number`), `review_counts`, `unreconciled` and `round.reconciling`. Specific cases:
  - the limit at zero for a document check and for the round after a rebuild;
  - design sync under the round's Design Doc correction with limit 1;
  - the refused, redesign, refused, retry sequence for round numbering;
  - a replacement plan whose first task's test review runs as round 1 under limit 1;
  - a round maintained once, then a quality failure, the lead's `redesign` and a rebuild, with both reconciliation outcomes;
  - a round maintained once, the executor's correction, its quality pass and the recheck filed, then `Fact::OwnerRevised` to the design author while `Reviewing`, a rebuild, and a maintain in the reconciliation that files `exception`;
  - the round's first re-review, where code review R1 maintains A while security review R2 is still pending, then `Fact::OwnerRevised` to the design author before R2 ends: assert `unreconciled = {R1}` and the `Round` count's `kept = 1` after the revision. After the rebuild, only R1 is filed, non-initial, and its maintain files `exception`;
  - a small issue whose test review maintains once, then `Fact::OwnerRevised` to `implement` during the executor's correction and again during the recheck, the rerun reporting `requiresTestReview: false`, with both reconciliation outcomes and the filed rounds; after the full review clears, the flow goes to quality (a small issue has no next task; the next task's round 1 is its own case);
  - `IssueState::carried_check` for an owner revision of the design during its review's correction, and for a redesign while the plan review carries a maintained finding (the plan author, not the design author, gets it).

  A handoff unit test covers `first_review` for the round's reconciliation (`round.reconciling`) and the full round, and for the test review's carried reconciliation (`prior_feedback` from `test-review` and `test-review-judgment`) and its full review (none). The `issue_flow_int.rs` test above proves the reconciliation with real review handoffs.
- **Verification timing**: the first slice (steps 1-2) is proven before the handoff change. The end-to-end test follows step 3.

### Early Verification Point

- **First verification target**: the riskiest premise is that the reconciliation after a rebuild receives the carried finding as `prior_feedback` through the existing handoff. That depends on the earlier output and the `review-response` dispositions surviving the replacement plan's runs. Write the `issue_flow_int.rs` test's maintained-again case first, against steps 1-3.
- **Success criteria**: the reconciliation's code-review request carries `prior_feedback` with A's ID and the executor's disposition, and the flow files `exception` after it maintains A.
- **Failure response**: if `prior_feedback` is empty or names other findings, the premise that the existing handoff can reconcile across a rebuild fails. Return to the Selected Design's carried reconciliation before going on; do not patch the handoff around it.

### Output Comparison

- **Comparison input**: the existing flow and handoff tests' fact sequences with no send-back.
- **Expected output fields**: filed steps, `Filing.round`, `RecordReviewRound.number`, `review_scope` entries.
- **Diff method**: unchanged assertions in those tests. Without a send-back, the issue-wide count equals today's per-subject count for document checks, every test review and the first round. Two paths differ by intent. The round's Design Doc correction re-enters design review (`JudgmentRoute::DesignChecks`), whose count continues and is admitted against the limit. Its design sync is still never counted. In a retried refused run, the number is assigned when the run is filed instead of when it is refused, so a single refusal shows the same number as today. Tests that pin a filed round on the design review path update to the continued value.
- **Transformation pipeline coverage**: the `filing` path (front matter, request text, dashboard round) and the `round_progress` path (`review-round-ended`). Both read only the changed value.

## Design Boundaries

- **Intentional limitations**:
  - The lead's `retry` keeps resetting the round's maintained count and does not count a refiled kept-twice run. It is not a send-back (requirements interpretation).
  - A replacement plan's tasks are new work: their test reviews start their own counts and run their first review whatever positions the earlier plan used. Only a reconciliation could show that a replacement task repeats an earlier task's finding, and the test review of new work has none. The code/security round, which reviews the whole change, carries its maintained findings across the replan. The owner's revision of a small issue's implementation keeps the task, so there the test review carries its count.
  - Counts are not summed across different reviews (requirements interpretation).
- **Existing extension points used**: `Limits.review_rounds`, `Cause::Unsettled`, `exception()`, `Filing`, `file_rechecks`, `review_scope`'s prior feedback.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A review whose limit was used up earlier stops at its first run after a redesign | Medium (the lead takes an exception sooner) | Medium | This is the requested behavior (the limit counts over the issue). The lead's exception item names the stopped review, and `retry` files it as the next round. Covered by the AC tests. |
| After a replan that splits the change into a different number of units, a carried code review's unit scope (`implementationFiles`) covers other tasks than the one its finding came from | Low (the reconciler reads the received finding with its location; a wrong `resolved` lets the full round raise it again as a new finding) | Low (split changes only) | The reconciliation is against the current implementation (`code-review.md`); the full round still reviews the whole change. No added mechanism. |

## Review Corrections

| Finding | Disposition | Design effect |
|---------|-------------|---------------|
| I001 | apply | A maintained count crosses a send-back only into a run that reconciles the same findings. Document checks already do. The round carries the reviews that owe a maintained recheck (`round.carried`), and after the rebuild those reviews reconcile first through the existing recheck handoff: a maintain stops, a resolve leads to the full round, whose new findings start their own count. AC and an `issue_flow_int.rs` test cover both outcomes with real handoffs. |
| I002 | apply | Test-review counts are no longer keyed by task position. A test review's count belongs to its task, and a replacement plan's tasks are new work (refined by I002 of the second review). A flow test covers a replacement task at index 0 under limit 1. |
| I003 | apply | `admit` never refuses a review's first run on the issue, so `Some(0)` still lets it run. Design sync is not counted (`counted` returns `None`). AC cover both, and the merged-design update names them. |
| I004 | apply | `rounds` counts filed runs only: a refusal advances nothing. `retry` files a refused run as the next round, telling it from a maintained stop by `round.correcting` (round) or `kept >= 2` (checks, capped at 1 on a send-back). An AC covers refused, redesign, refused, retry. |
| I001 (second review) | apply | `start_over` read only `round.maintained`, `round.correcting` and `round.carried`, which `corrected_by_executor` and `file_rechecks` empty before the recheck runs. It now carries their union with `round.pending` and `round.queued` when the `Round` count's `kept >= 1`, so an owner revision during the recheck carries the review that owes it (Counting rules, `start_over` row). An AC and a flow test cover a revision while `Reviewing`. Superseded by I001 of the third review. |
| I002 (second review) | apply | The premise that a send-back never continues a test review was false for the owner's revision of a small issue's implementation. The test-review count now ends when its test review clears and at `Fact::Planned`, not at entry. An entry with `kept >= 1` reconciles first (`test_review_carried`) and then runs the full review, as the round does. An AC, a flow test and a handoff unit test cover it. |
| I001 (third review) | apply | Cause: the design worked out at send-back time, from `Round`'s transient sets and the `Round` count's `kept`, which reviews owe a reconciliation. `reviewed` accepts a maintain at once, but `round_progress` counts it only after every review of the re-review has ended, so an owner revision in between found `kept = 0` and dropped the review. Correction: a review is recorded in `IssueState.unreconciled` when its maintain is accepted, and stays there until its next accepted result. A send-back carries exactly that record and sets the `Round` count's `kept` to 1 when it is non-empty: an uncounted maintain counts there, and a second one stops at the next maintain. `round.carried` and the `start_over` union are removed; `Round.reconciling` marks the reconciliation. Checks need no change, because `checked` already counts a maintain when it accepts it. An AC and a flow test cover the sequence. The rerun-check risk row is gone, because only reviews that maintained are carried. |
| I001 (plan review) | apply | Cause: the premise that a document check reconciles after any send-back held only when the author's rewrite judged the maintained findings. An owner revision, or a redesign while a later document's check is open, reruns the author without them and its output replaces the dispositions. Correction: `IssueState::carried_check` hands the author the carried check's maintained findings (Selected Design, document check). An AC, flow tests and an `owner_channel_int.rs` test cover it. |
| I002 (plan review) | apply | Cause: the test review after a small issue's rerun follows only `requiresTestReview`. Correction: `test_review_follows` also follows a carried test-review finding. The flow test runs the rerun with `requiresTestReview: false` and ends at quality. |
| I001 (second plan review) | apply | Cause: the carried check was handed to the author, but `done_fact` checks `undisposed` only under `correcting()`, so a rerun with empty dispositions was accepted and replaced the output the reconciliation reads. Correction: `done_fact`'s gate also accepts `carried_check(step)` (Fact Disposition Table). The `owner_channel_int.rs` test covers the rejection. |

| Conflict-001 | apply | `correction-under-way-design.md` still states the test-review recheck rule as `filing.round > 1`, which an issue-wide `round` would break for the full test review after a carried reconciliation. Step 4 updates its row, diagram and Selected Design items 2 and 5 to `first_review`. |
| Conflict-002 | apply | `replacement-work-plan-design.md` AC-5 and its `review_scope` rule read round 1 as initial. Step 4 scopes AC-5 to the full review, points `review_scope` and its handoff test to `first_review`, and distinguishes the carried reconciliation that can come first. The Fact Disposition `review_scope` row names both replaced rules. |
| Conflict-003 | apply | The events design captures the per-build `Round.number`. Step 4 points it to the issue-wide count (Field Propagation Map). The settled reconciliation now also records its end, with zero findings, so every filed round number has one end (Counting rules, `round_progress` row). |
| Conflict-004 | apply | The factory-core review round paragraph, AC-021 and Issue states still file every review at once after quality. Step 4 adds the limit admission and the reconciliation-first order there, along with the AC-036 and findings-paragraph updates. |
| Conflict-005 | apply | A refused full round on a rebuilt change, or a check refused at its entry, has no outstanding finding but sets `feedback`. Step 4 extends the meaning of `feedback` in `review-feedback-progress-design.md` and `owner-interface-design.md` to the reviews whose run the limit refused. Structure, ordering, styling and follow behavior stay the same. This follows the owner's GH-38 answer that the names come from the existing round state. |
| Conflict-006 | apply | Retry parity between `Unsettled` and `Step` holds for routing and review selection, not for the round number. Step 4 narrows the merged parity rule, and the `retry` Fact Disposition row states it. |
| Conflict-007 | apply | The reconciliation's `resolved/withdrawn` exit contradicted the existing validator, which turns a code review's `withdrawn` on an applied finding into `Fact::Stuck`. The Selected Design and State Transitions now let only a resolved applied finding start the full round. The validator is unchanged. |

## References

- Issue GH-87; requirements record `20261130-192800-requirements-GH-87.json`; codebase analysis `20261130-192912-codebase-analysis-GH-87.json`
- `docs/design/factory-core-design.md`, `docs/design/review-feedback-progress-design.md`, `docs/design/replacement-work-plan-design.md`, `docs/design/correction-under-way-design.md`, `docs/design/events-and-error-notices-design.md`, `docs/design/owner-interface-design.md`, `docs/design/change-request-correction-check-design.md`
