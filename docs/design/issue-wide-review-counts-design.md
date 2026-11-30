# Issue-Wide Review Counts Design Document

## Overview

Sending work back to its author (the lead's `redesign` or `replan`, or the owner's words revising earlier work) no longer restarts a review's round count. Each document check and the code/security review round count their rounds over the whole issue. `limits.review_rounds` is compared with that count, and the round on each filed item, which the dashboard shows, is that count. A test review's count belongs to one task.

The stop for an applied finding maintained twice is unchanged, including when its count resets.

## Background and Context

### Prerequisite ADRs

None. No ADR governs the issue flow's counters.

### Requirement Convergence

- **Outcome**: Sending work back to its author does not restart its review round count. The review round limit counts over the whole issue, and the dashboard shows that count (GH-87).
- **Owner's decision on the maintained-twice stop**: "Carry only the review round count across a send-back. The maintained-twice stop works as it does on `main`, including when its count resets." It replaces what GH-87 says about that stop. "Apart from the round number and the round limit, what each step receives and which step runs next match `main`." (https://github.com/shinpr/ovenspring/pull/97#pullrequestreview-6112616957)
- **Non-Goals**: Carrying the maintained count across a send-back, by the same decision.
- **Left open by the owner**: None.

Counts are kept per review and are not summed across different reviews. Moving to the next task's test review is not a send-back, and that review starts its own count. The lead's `retry` is not a send-back.

### Standards and Assumptions

#### Applicable Standards
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`, `cargo test --workspace` `[explicit]`. Source: `.github/workflows/ci.yml`.
- [x] `flow::next` is a pure function of `IssueState`, `Fact` and `Limits`, so a count that steers a stop lives in `IssueState` `[implicit]`. Evidence: `crates/core/src/flow.rs:next`.
- [x] State written by earlier versions needs no migration and no compatibility `[explicit]`. Source: `docs/prd/oven-spring-product-wide-prd.md` § Future / Out of Scope.
- [x] The owner's round limit lets a review's first run through, zero included, and stops its next counted run `[explicit]`. Evidence: `a_document_review_past_the_owners_round_limit_goes_to_the_lead` (`flow.rs`).
- [x] Design sync is not under the round limit, because it never re-reviews `[explicit]`. Source: `docs/design/review-feedback-progress-design.md` FR1.

### Problem to Solve

A send-back and the next entry into a check or round reset `review_round` and `Round.number`. The owner's round limit therefore never bounds an issue, and the dashboard shows a re-review after a redesign as a first review.

Those two counters also say whether a review is the first of its subject (`handoff::review_scope`) and whether a check was rechecking (`redirect_author`). Other checks run between a send-back and the return to the same review, so a single scalar cannot hold each review's count.

### Requirements

- FR1: A send-back (`redesign`, `replan`, `owner_revised`) leaves each counted review's round count unchanged. The counted reviews are every document check except design sync, each test review (per task), and the code/security round.
- FR2: Each new round advances its review's count. The issue's first run of a review always runs. When `limits.review_rounds` is `Some(l)` and a later round would make the count exceed `l`, the issue goes to the lead (`Cause::Unsettled`) and the count does not advance.
- FR3: The round on each filed item of a counted review, and the number of the `review-round-ended` event, is that count. When the lead retries a run the limit refused, it is filed as the next round.
- FR4: A test review's count ends when that review clears and when a plan's tasks are replaced. The owner's revision of a small issue's implementation while its test review or that review's correction is open continues the count.
- FR5: Apart from the round number and the round limit, what each step receives and which step runs next are unchanged.

## Acceptance Criteria (AC) - EARS Format

### Round limit

- [ ] **When** `limits.review_rounds` refuses a document check's recheck and the lead's `redesign` (or `replan`, for the plan review) sends the document back, the check's next run shall be refused too, filing `exception` with `Cause::Unsettled { step: <that check> }`.
- [ ] **When** the limit refuses the code/security round's recheck, the lead sends the work back and the rebuild's quality run passes, the flow shall file `exception` with `Cause::Unsettled { step: code-review }`. `Position.feedback` shall name the reviews that run would have filed.
- [ ] **If** `limits.review_rounds` is `Some(0)`, **then** each review's first run on the issue shall run, and its next round shall file `exception` instead.
- [ ] **When** the round's Design Doc correction reaches design sync with `limits.review_rounds = Some(1)`, design sync shall run.
- [ ] **If** no limit is set, **then** a review shall continue its count without a round-limit stop.

### Maintained-twice stop

- [ ] **When** design review rounds 2 and 3 maintain the same finding and the lead redesigns, with no round limit, the next design review shall be round 4. **If** it maintains the finding, **then** the author shall correct the design and round 5 shall run. **If** round 5 also maintains it, **then** the issue shall go to the lead.

### Shown round

- [ ] **When** a review runs as a new round after a send-back, its item shall carry its previous count plus one. A design review sent back after rounds 1 and 2 is filed as round 3.
- [ ] **When** the code/security round ran and the work is sent back, then after the rebuild's quality run passes, the flow shall file every review as the round's next issue-wide number, with no `prior_feedback`, `previous_review` or `change_to_review`.
- [ ] **When**, with `limits.review_rounds = Some(1)`, a design review runs round 1, its recheck is refused, the lead redesigns, the next run is refused and the lead retries, the design review shall be filed as round 2.
- [ ] **When** the lead's `retry` answers a round stopped by a maintained finding, the refiled reviews shall keep the round's number.

### Test reviews

- [ ] **When** a replacement plan's task or the next task reaches its test review, it shall be filed as round 1 with no `prior_feedback`, whatever rounds earlier tasks used.
- [ ] **When** the owner revises a small issue's implementation while its test review or that review's correction is open, a test review the rerun asks for shall be filed as the next round with no `prior_feedback`. A rerun that asks for none shall go to quality.

## Design

### Change Impact Map

```yaml
Change Target: the issue flow's review round counts (crates/core/src/flow.rs)
Direct Impact:
  - IssueState and SavedIssueState: new review_counts
  - check, recheck, start_round, recheck_round, check_cleared, retry, filing, round_progress's event number, the Fact::Planned arm
  - IssueState::first_review (new), used by handoff::review_scope
Indirect Impact:
  - Saved issue JSON (flow.review_counts)
  - Item front matter `round`, request " (round N)", dashboard "again (round N)", history and review-round-ended
No Ripple Effect:
  - attempts, Round.kept and their resets; send-backs; author and review handoffs; test_review_follows
  - Position derivation, Limits and config, dashboard code, factory/ instructions
```

### Selected Design

1. **Count.** `IssueState.review_counts: BTreeMap<Counted, u32>` holds each review's rounds. `Counted` is `Check(Check)`, serialized as its step name, or `Round`, serialized as `"review-round"`. `Counted::of(check)` matches every check and returns `None` for design sync. An unknown key fails to load.
2. **Limit.** `admit(s, review, limits)` refuses a round when the review has run before and the next number exceeds the limit. Otherwise it advances the count. `check`, `recheck` and `file_round` (shared by `start_round` and `recheck_round`) call it. A refusal files `exception(Unsettled)`. A round refused at its start keeps the reviews it would have filed in `round.correcting`, which `retry` and `Position.feedback` already read.
3. **Retry.** A run the limit refused is filed as the next round, without a limit test. For the round, that is `Unsettled` with `round.correcting` non-empty. For a check, it is `Unsettled` with `attempts < 2`: a maintained stop leaves `attempts` at 2 or more, and its rerun reconciles, so it cannot return new findings that lead to a refused recheck. Every other retry keeps its number. `attempts` and `Round.kept` are handled as before.
4. **Test review.** Its count is removed when the review clears and at `Fact::Planned`.
5. **Shown round.** `filing` and `RecordReviewRound` read the count. Design sync still reads `review_round`, and a code review outside the round (the comment correction's check) is round 1.
6. **First review.** `review_round` and `Round.number` keep their lifecycle. `IssueState::first_review(step)` is `review_round <= 1` for the test review and `round.number <= 1` for the code and security reviews. `review_scope` reads it instead of `filing.round`, so it makes the same choice as before.

**Added design surface:**

- **`review_counts` and `Counted`**: without them, a send-back restarts the count. The existing scalars are shared between checks or replaced with the round, and their other meanings must stay (FR5).
- **`first_review`**: without it, a rebuilt change's first review would be handed the earlier change's feedback, because the filed round is now above 1.

### Data Contracts

```yaml
Contract: IssueState (saved as the issue record's `flow`)
  review_counts: { "<counted>": u32 }   # e.g. {"design-review": 3, "review-round": 2}
  On Error: a key that is not a counted review ("design-sync" included) fails to load
Invariants:
  - no send-back itself changes a count; a replacement plan's tasks then remove the test review's
  - a refused run does not advance its count
  - a counted review's filed round equals its count
```

An absent key reads as 0, and an absent `review_counts` reads as empty.

### Field Propagation Map

| Field | Boundary | Serialized Format |
|-------|----------|-------------------|
| `review_counts[k]` | flow → `Filing.round` → item → dashboard | `round: <n>`; `" (round <n>)"` in the request |
| `review_counts[Round]` | flow → `RecordReviewRound.number` → event | `{"round": n, ...}` |
| `review_round`, `round.number` | flow → `first_review` → `handoff::review_scope` | not serialized in the handoff |

### Error Handling

| Example | Detection | Recovery |
|---|---|---|
| The limit is reached when a review is entered after a send-back | `admit` | `exception(Unsettled)`; the lead takes it, and `retry` files the run as the next round |
| Unknown `review_counts` key | serde `try_from` | The record fails to load, like any malformed record |

## Implementation Plan

**Selected Approach**: Vertical slice. `flow.rs` owns every count. The handoff change depends only on `first_review`.

1. `Counted`, `review_counts`, `admit` and the counting points in `flow.rs`.
2. `first_review` and `handoff::review_scope`.
3. The merged designs that state the replaced rules: `factory-core-design.md`, `review-feedback-progress-design.md`, `owner-interface-design.md`, `correction-under-way-design.md`, `replacement-work-plan-design.md` and `events-and-error-notices-design.md`.

**Migration**: none.

## Security Considerations

N/A. Only internal counter state changes.

## Test Boundaries

- **Flow unit tests** drive fact sequences through send-backs, refusals and retries. They assert the filed steps, rounds and counts, and that the counts are saved and loaded.
- **Handoff unit test**: `review_scope` withholds feedback from the build's first code review and gives it to the recheck.
- **Integration test** (`issue_flow_int.rs`): after a redesign, the rebuilt change's round continues the count in its items and event, and its reviews receive no earlier judgment. The daemon, flow, handoff and git are real; the agents are scripted.

## Verification Strategy

- **Correctness definition**: each counted review's rounds follow FR1 to FR4, and the rest of the flow meets FR5.
- **Early verification point**: the integration test. If a rebuilt change's first review receives earlier feedback, return to `first_review`.
- **Output comparison**: with no send-back, filed steps, rounds and inputs match today's, except that the round's Design Doc correction re-enters design review, whose count continues and is compared with the limit.

## Risks and Mitigation

| Risk | Impact | Mitigation |
|------|--------|------------|
| A review that used up its limit stops at its first run after a redesign | The lead takes an exception sooner | This is the requested behavior. The exception names the review, and `retry` files it as the next round. |

## References

- Issue GH-87, and the owner's review of its pull request: https://github.com/shinpr/ovenspring/pull/97#pullrequestreview-6112616957
- `docs/design/factory-core-design.md`, `docs/design/review-feedback-progress-design.md`, `docs/design/replacement-work-plan-design.md`, `docs/design/correction-under-way-design.md`, `docs/design/events-and-error-notices-design.md`, `docs/design/owner-interface-design.md`
