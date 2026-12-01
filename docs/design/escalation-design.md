# Escalation Design Document

## Overview

The owner can set `Escalation`: the number of send-backs at which the same work is escalated to them. The issue flow counts send-backs for each document, each task and the finished change. The send-back that reaches the number is not carried out. The lead tells the owner in Slack where the issue stands and asks how to proceed, and the issue waits for the answer.

## Background and Context

### Prerequisite ADRs

- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: the counts and the hold are part of the issue record.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the lead writes the question and the daemon posts it.

### Requirement Convergence

- **Outcome**: N/A — covered by PRD `docs/prd/factory-recovery-prd.md` (AC-083 to AC-087, Success Criteria 8)
- **Non-Goals**: the PRD records none. For this design, the owner said: "Remove all edge-case handling from the design." (`sources/answers/GH-88-design-70.md`)
- **Left open by the owner**: None

The factory reads AC-084 as follows; these are not the owner's words:

- A batch of pull request comments counts once when it contains a configured bot's comment, because that is a review. A batch of people's comments only is not counted.
- What the lead does after the owner answers its question, replies to a stop or recovery, or approves a recovery follows the owner's words and is not counted.
- When a daemon operation stopped the issue, the lead's retry runs that operation again and is not counted.
- Send-backs are counted while `Escalation` is off. A send-back is held when its count is at least the number set at that time.

### Standards and Assumptions

#### Applicable Standards

- [x] Flow decisions have no I/O; the daemon saves the state before it carries out the actions `[explicit]` - Source: `crates/core/src/flow.rs` module doc, `crates/daemon/src/issues.rs:apply_with`
- [x] Branches on a closed set handle every value `[explicit]` - Source: `ovenspring-coding-principles`, Function Organization
- [x] State written by earlier versions needs no migration and no compatibility, but an issue record the factory kept must not stop it `[explicit]` - Source: `docs/prd/oven-spring-product-wide-prd.md` § Future / Out of Scope (the owner's words on GH-81); the owner's review comment on GH-88 (https://github.com/shinpr/ovenspring/pull/103#discussion_r4749156725)

#### Assumed Behaviors

- [x] Running a document's author with its check still open gives it that check's findings, and running `review-response` gives it the findings of the open check, the round or the comments. - Evidence: `handoff.rs:corrected_checks`, `handed` - Design effect: if false, the held findings would have to be saved separately - Confirmed: Yes
- [x] A restart resumes only issues with a saved `resume`. `exception(s, cause)` saves none, so a restart leaves a held result's send-back waiting. - Evidence: `stops.rs:resume_stopped`, `flow.rs:exception` - Design effect: if false, a restart would need a guard - Confirmed: Yes
- [x] The lead's `exception` item refers to the issue's saved outputs, its last item and the owner's answers. - Evidence: `issues.rs:file_step` - Design effect: if false, the request would have to repeat the findings and the action the lead chose - Confirmed: Yes
- [x] A reply in the question's thread and an answer through a conversation both make `OwnerAnswered`. - Evidence: `owner.rs:reply_reaches`, `corrections.rs:answer_with` - Design effect: if false, the second route would need a change - Confirmed: Yes

#### Quality Assurance Mechanisms

- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`, `cargo build --release`, `cargo deny check`, `cargo machete` — Enforces: formatting, lints, behavior, build and dependencies — Config: `.github/workflows/ci.yml` — Covers: Rust — Status: `adopted`
- [x] `check:all` and the story interaction tests — Enforces: static checks, build, unit tests, fixture E2E and stories — Config: `dashboard/package.json` — Covers: `dashboard/` — Status: `adopted`
- [x] Generated types match — Enforces: `dashboard/src/api/types.gen.ts` agrees with the Rust types — Source: `crates/server/src/types.rs` (regenerate with `OVENSPRING_WRITE_TYPES=1 cargo test -p ovenspring-server`) — Covers: `Limits`, `Cause` — Status: `adopted`

### Problem to Solve

The work on an issue can keep going back and forth without the owner hearing of it. Existing counters restart on ordinary transitions or cover only one kind of return, and the lead can retry, replan or redesign any number of times.

### Requirements

#### Functional Requirements

AC-083 to AC-087 of `docs/prd/factory-recovery-prd.md`.

#### Non-Functional Requirements

- **Durability**: the counts and the wait are saved with the issue - Source: AC-039

## Acceptance Criteria (AC) - EARS Format

### The setting (AC-083)

- [ ] **When** the owner saves `Escalation` as a whole number of 1 or more, or empty, the system shall store it without changing the other limits. **If** it is 0, **then** Settings shall show the reason under the field and save nothing.
- [ ] **While** `Escalation` is off, the system shall escalate nothing because of it.

### Counting (AC-084)

- [ ] **When** a review's findings or a CI failure send work back, the system shall add one to that work's count. A review round counts once.
- [ ] **When** the lead replans, redesigns or retries a step, the system shall add one to the count of the plan, the design or that step's work, unless it is following the owner's words.
- [ ] The system shall not count corrections the owner or other people ask for.
- [ ] **When** a new task list is installed, the system shall start the task counts from zero and keep the others. No retry, replan or redesign shall restart a count.

### The hold and the answer (AC-085 to AC-087)

- [ ] **When** a send-back makes a count reach the number, the system shall not carry it out, and shall file `exception` for the lead to tell the owner where the issue stands and ask how to proceed. Whatever action the lead returns, the issue shall wait for the owner. Other issues shall continue.
- [ ] **When** the owner answers, in the question's thread or through a conversation, the system shall set all of the issue's counts to zero and file `exception` with the answer. What the lead then does shall be carried out without being counted. For a held result, `retry` shall run the step that was held, with what was sent back.
- [ ] **When** the same work is sent back again after the answer, the system shall count from zero: at 3, the third send-back is escalated.
- [ ] **When** a CI failure passes the CI fix limit and reaches `Escalation`, the system shall ask the owner. The cause stays the one the CI fix limit records today, and the lead's `retry` after the answer restarts the CI fix count as today. **If** it passes only the CI fix limit, **then** the issue shall go to the lead as today, and only the lead's later send-back shall be counted.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/{flow,step,phase,config}.rs` | Counts, hold, answer, saved state and the setting |
| Existing | `crates/daemon/src/{issues,pulls}.rs` | The lead's request and refs, `flow_limits`, bot comments |
| Existing | `factory/steps/exception.md` | What the lead does with an escalation |
| Existing | `dashboard/src/app/settings/sections.tsx`, `dashboard/src/lib/vocabulary.ts`, `dashboard/src/api/types.gen.ts` | The setting, the cause's words, generated types |
| Existing | The documents in Implementation Order, item 4 | Published behavior |

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `flow.rs:correct`, `correction_reviewed`, `round_progress`, `judge_comments`, `pull_request` | Where results send work back |
| `flow.rs:after_exception`, `retry`, `resume` | The lead's actions. `resume` also calls `after_exception` after a recovery the owner approved |
| `flow.rs:lead_asks`, `answered`; `owner.rs:ask_owner` | The existing question, wait and return to the lead |
| `issues.rs:exception_request`, `fix_ci_request`, `file_step` | What the lead is told, and how the failed checks are found |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/core/src/flow.rs:send-back-paths | Every transition that runs work again, against AC-084's wording | transform | Review findings, CI failures and the lead's retry, replan and redesign are counted. Every other route stays as it is. | crates/core/src/flow.rs:969-975, 1034-1041, 1299-1311, 1323, 1403-1451, 1733-1758, 1826-1863, 1901-1968, 1971-1976, 1991-1998 |
| crates/core/src/flow.rs:work-identity | Which document, task or finished change a send-back belongs to | transform | `work_of` maps each step to its work. | crates/core/src/flow.rs:355-390, 497-513, 734-752, 1020-1033, 1218-1220; crates/core/src/step.rs:Check::document, Step::document |
| crates/core/src/flow.rs:Fact::Planned | When tasks are replaced | transform | It also clears the task counts. Its other behavior stays. | crates/core/src/flow.rs:1020-1033; flow test a_replan_keeps_the_installed_task_list_until_the_new_one_is_planned |
| crates/core/src/flow.rs:existing-counters | The existing counters that AC-087 keeps separate | preserve | Escalation has its own counts. Retrying `SentBack` leaves the CI fix count as it is; retrying `Step { fix-ci }` restarts it, as today. | crates/core/src/flow.rs:916-921, 1420-1423, 1475, 1611-1617, 1647, 1747-1749, 1761-1764, 1870-1898, 1957-1962 |
| crates/core/src/flow.rs:limit-timing | Where Escalation and existing stops can meet | transform | A CI failure that reaches both limits goes to the owner and keeps `Step { fix-ci }`. Every other Round limit stop stays as it is. | crates/core/src/flow.rs:1418-1426, 1471-1480, 1646-1656, 1746-1758, 1991-1998; GH-88-spec-65.md point 5 and '3 and 4' |
| crates/core/src/flow.rs:held-send-back-continuation | What the lead can run when the answer is to go ahead | transform | Retrying `SentBack` runs the step that was held. When the CI fix limit is also reached, the existing retry of `Step { fix-ci }` does. | crates/core/src/flow.rs:1826-1968; temporary flow test at HEAD, default Limits |
| crates/core/src/flow.rs:hold-and-answer-identity | What distinguishes an escalation and its answer | transform | `owners_word` says whether the owner's answer is awaited or has been given. The existing answer fact moves it on. | crates/core/src/flow.rs:1768-1775, 1818-1824; crates/daemon/src/owner.rs:52-67, 383-428 |
| crates/core/src/flow.rs:actions-during-hold | Actions that could move held work before an answer | transform | While the answer is awaited, every lead action becomes the question. Cancel and a merge on GitHub still end the issue. | crates/core/src/flow.rs:1054, 1826-1863, 2066-2080; crates/daemon/src/issues.rs:1055-1120 |
| crates/daemon/src/stops.rs:resume-during-hold | Daemon restart, operation stops and recovery while held | preserve | Restarts, stops and recoveries keep today's routes. The owner asked for no edge-case handling (`GH-88-design-70.md`). | crates/core/src/flow.rs:816-890; crates/daemon/src/stops.rs:resume_issue, resume_stopped; crates/daemon/src/recovery.rs:take_recoveries, resolved; temporary flow test at HEAD; crates/cli/tests/resilience_int.rs:655-725 |
| crates/daemon/src/owner.rs:ask_owner | The escalation message and choice of question | preserve | It posts the lead's question, or its existing fallback text. | crates/daemon/src/owner.rs:383-428; crates/daemon/src/issues.rs:2000-2041; factory/steps/exception.md; docs/ui-spec/oven-spring-ui-spec.md M-02 |
| crates/daemon/src/corrections.rs:conversation-answer | Answers outside the question's thread | preserve | An answer from another thread already makes the same `OwnerAnswered`. | crates/daemon/src/corrections.rs:354-400, 547-575, 578-637; GH-88-prd-68.md |
| crates/core/src/config.rs:Limits | The Escalation setting and changes to it | transform | Adds an optional value of 1 or more. The other limits stay as they are. | crates/core/src/config.rs:364-384, 558; crates/server/src/settings.rs:317; dashboard/src/app/settings/sections.tsx:775-850; crates/daemon/src/lib.rs:373-390 |
| crates/daemon/src/overview.rs:position | What the dashboard shows during the lead's work and the owner's wait | transform | The new cause shows as "Escalation reached". The owner's wait already shows. | crates/daemon/src/overview.rs:593-661; crates/core/src/phase.rs:271-281, 414-434; dashboard/src/lib/vocabulary.ts:83-165 |
| docs/GUIDE.md:limits-and-questions | Published limits, question reasons and lead actions | transform | The documents in Implementation Order, item 4, describe Escalation. | docs/GUIDE.md (Question row, 'When something goes wrong', 'Reviews or CI fixes keep repeating'); dashboard/src/app/settings/sections.tsx:830-831; docs/design/factory-core-design.md:108, 424; docs/design/distribution-design.md [limits]; docs/ui-spec/oven-spring-ui-spec.md:419, 496; docs/ui-spec/assets/dashboard/index.html:1045, 1076; factory/steps/exception.md |

## Design

### Change Impact Map

```yaml
Change Target: send-backs in the issue flow
Direct Impact:
  - flow.rs: counts, OwnersWord, Cause::SentBack, NewComments.from_bot, Limits.escalation
  - issues.rs and pulls.rs: the lead's request and refs, flow_limits, from_bot
  - config, Settings, generated types, dashboard words, exception.md and published documents
Indirect Impact:
  - issue records gain two fields; issue records and event lines can hold the new cause
No Ripple Effect:
  - Round limits and their counts
  - questions, replies, approvals, restarts, stops and recoveries
  - sprint flow, stages, decision kinds, ExceptionOutput and the merge gate
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `flow::Limits`, `config::Limits` | Both gain `escalation: Option<u32>` | Yes: `flow_limits` and test literals | The config key is optional and left out when unset |
| `IssueState` | Gains `send_backs`, `owners_word` | Yes: `SavedIssueState`, its conversion and `IssueState::new` | `SavedIssueState` reads a missing field as its default (`#[serde(default)]`): zero counts and `none` |
| `Cause` | Gains `SentBack { step }` | Yes: the exhaustive matches, generated type and `problemWords` | Existing tags are unchanged |
| `NewComments { change_requests }` | Gains `from_bot: bool` | Yes: `new_comments` and test literals | Not saved |
| `after_exception(s, action)` | Also takes `limits` and decides whether to act; `carry_out(s, action)` is today's body | Yes: `done` calls the first, `resume` the second | Internal |
| `checked`, `correct`, `correction_reviewed`, `reviewed`, `rerun_checked`, `round_progress`, `judge_comments` | Also take `limits` | Yes: their callers | Internal |

### Data Flow

```
findings | CI failure within its limit | comments with a bot's ─▶ send_back(step) ─▶ count its work
   below the number, or off ─▶ run(step)
   reached ─▶ Awaited{work}; Exception{SentBack{step}} ─▶ exception item

CI failure past the CI fix limit ─▶ Exception{Step{fix-ci}} ─▶ exception item
   one more would reach Escalation: counted, and Awaited{change}

lead action ─▶ after_exception
   Awaited ─▶ LeadAsking ─▶ question in Slack
   Given   ─▶ carry_out, not counted
   None    ─▶ count its work, if any: reached ─▶ Awaited{work}, same cause and resume ─▶ exception item
                                      otherwise ─▶ carry_out

owner's answer ─▶ OwnerAnswered ─▶ Awaited: all counts = 0; then Given ─▶ exception item with the answer
```

### Selected Design

#### 1. Counts (`flow.rs`)

```rust
/// A piece of work whose send-backs are counted together.
pub enum Work { Document(Document), Task(usize), Change }

/// How many times each piece of work was sent back since the last answer to an escalation.
pub struct SendBacks {
    documents: BTreeMap<Document, u32>,
    tasks: BTreeMap<usize, u32>,
    change: u32,
}
```

`of(work)` reads a count. `add(work)` adds one and returns the new count. `Fact::Planned` clears `tasks`, and the answer to an escalation resets every count. Nothing else lowers a count. `Document` gains `PartialOrd`, `Ord` and kebab-case serialization.

`work_of(s, step) -> Option<Work>` is the only mapping, with an exhaustive match on `Step`:

| Step | Work |
|---|---|
| A document's author or one of its checks | That document |
| `requirements` | The PRD |
| `codebase-analysis`, `scope-check` | The design |
| `prototype`, `ui-analysis` | The UI Spec |
| `test-design`, `decompose` | The plan |
| `implement`, `test-review`, and `review-response` while the test review is open | The current task; the finished change when there are no task files |
| Any other `review-response`, `code-review`, `security-review`, `rerun-check`, `quality`, `fix-ci`, `merge-base` | The finished change |
| `exception`, and the sprint's and conversation's steps | None |

#### 2. Results that send work back

```rust
/// Adds a send-back to the work's count. When it reaches Escalation, the owner's answer is awaited.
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
```

`send_back` replaces `run` in:

- `correct`;
- the `MaintainedApply` arm of `correction_reviewed`;
- both returns to `review-response` in `round_progress`, which still emits `RecordReviewRound`;
- `judge_comments`, when `comments.from_bot` is true. `new_comments` sets it when any accepted comment has `author_is_bot`;
- `ChecksFailed` within the CI fix limit.

A failure that passes the CI fix limit still calls `step_failed`, so its cause and its `retry` stay as they are today. It is not counted, unless one more send-back of the finished change would reach `Escalation`. Then `reaches_escalation` is called first, so the owner is asked (AC-087).

The code around these calls does not change, so the check, round or comments stay open for the step that was held.

#### 3. The hold, the question and the answer

```rust
/// The owner's part in what the lead does next.
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum OwnersWord {
    /// None: the lead's send-backs are counted.
    #[default]
    None,
    /// This work's send-back is held until the owner answers.
    Awaited { work: Work },
    /// The owner answered: what the lead does next is not counted.
    Given,
}
```

`next` ends by setting the value to `None` in every stage except `Exception`, `LeadAsking`, `Stopped` and `AwaitingRecovery`.

`after_exception` reads the value first:

- **`Awaited`**: every action goes through `lead_asks`.
- **`Given`**: `carry_out`.
- **`None`**: `Replan` counts for the plan and `Redesign` for the design. `Retry` without a saved `resume` counts for the work of the step its cause names. Nothing else is counted. If the count reaches the number, `to_lead` files the lead again with the same cause and `resume`, and the action is not applied. Otherwise `carry_out` applies it.

`resume` calls `carry_out` after a recovery the owner approved, so it is not counted.

In its arm for `LeadAsking`, `AwaitingRecovery` and `Stopped`, `answered` resets every count if the value is `Awaited`, sets it to `Given`, and calls `to_lead` as today. The existing `LeadAsking` stage, Slack question and reply routes do the rest.

`Cause::SentBack { step }` names the step that was held. `retry` runs that step in an arm of its own, so it does not reset the CI fix count. `stopped_phase` and `Display` treat it like `Step`. After an answer about a held lead action, the lead chooses again from the same cause.

#### 4. What the lead reads

- **While `Awaited`**, `exception_request` starts with this case. It names the issue, the work (the document, the task file or the finished change) and its count, and says that this send-back reached `Escalation` and was not carried out. What was held is the step in `SentBack`. For `Step { fix-ci }` while the finished change is awaited, it is `fix-ci`, whether a CI failure or the lead's retry reached the number. Otherwise, it is the action in the lead's latest output. For `fix-ci`, it also names the failed checks, using the lookup taken out of `fix_ci_request`. It ends: "Tell the owner where the issue stands and ask how to proceed: choose `ask`."
- **For `SentBack` after the answer**, it says that the owner's answer is in the refs and is to be followed, and that `retry` runs the held step with what was sent back. Other causes keep today's request, and the answer is in the refs.
- **Refs**: `file_step` also gives `exception` the comments source while a comment batch is open. It already gives it the saved outputs, the last item and the owner's answers.
- **`exception.md`**: the opening adds a send-back held at Escalation. Nothing else changes: the request above says when to choose `ask`, what to ask, and what `retry` runs after the answer about a held step.

#### 5. The setting and dashboard

- `[limits] escalation` is optional. `check_shape` rejects 0 under `limits.escalation` with "Enter 1 or more, or leave it empty to turn it off."
- Settings › Safety and limits gets an `Escalation` row after Round limits. Its description is "When the same work has been sent back this many times, the lead asks you how to proceed, and the issue waits for your answer." Its summary is the number or "off". The field's hint is "1 or more. Empty to turn it off."
- The row uses the existing `count(value, true)` and `saveLimits`, and shows errors under its field. `SETTING` names `limits.escalation` `Escalation`.
- `problemWords` returns "Escalation reached" for `sent-back`. `LeadAsking` already appears as waiting for the owner.

#### Added design surface

- **Addition**: the `Escalation` setting
  - **Current evidence**: AC-083; "Add a new setting and design it with its own dedicated behavior" (`GH-88-spec-64.md`)
  - **Lower-surface insufficiency**: Round limits keep their own meaning (AC-087)
  - **Subtraction result**: the owner cannot set the number (AC-083)
- **Addition**: `send_backs` (saved) and `Work`
  - **Current evidence**: AC-084
  - **Lower-surface insufficiency**: existing counters restart or cover other returns, and event lines do not record the work
  - **Subtraction result**: each piece of work has no count of its own (AC-084)
- **Addition**: `owners_word` (saved)
  - **Current evidence**: AC-084 to AC-086
  - **Lower-surface insufficiency**: the stage and cause are the same before and after an answer, and instructions alone cannot hold the lead's other actions
  - **Subtraction result**: without `Awaited`, the lead can carry out the send-back before the answer (AC-085). Without `Given`, following the owner's words is counted (AC-084, AC-086)
- **Addition**: `Cause::SentBack { step }` (saved)
  - **Current evidence**: AC-086 (the answer is followed), AC-087 (Round limits keep their counts)
  - **Lower-surface insufficiency**: retrying the review's own cause runs the review again instead of the correction. Retrying `Step { fix-ci }` resets the CI fix count. A restart would carry out a saved `resume`
  - **Subtraction result**: the lead cannot let the held work go on without resetting a Round limit's count (AC-086, AC-087)
- **Addition**: `NewComments.from_bot` (not saved)
  - **Current evidence**: AC-084 counts reviews' findings but not people's corrections
  - **Lower-surface insufficiency**: the existing payload does not say who commented
  - **Subtraction result**: either a review bot's findings are missed or people's corrections are counted (AC-084)

### Data Contracts

#### Saved issue state

```yaml
Contract: IssueState.send_backs, IssueState.owners_word, Cause::SentBack
Input:
  Type: |
    send_backs: {"documents": {"design": 2}, "tasks": {"0": 1}, "change": 0}
    owners_word: {"state": "none" | "given"} or {"state": "awaited", "work": <Work>}
    Work: {"document": "design"} | {"task": 0} | "change"
    Cause: {"cause": "sent-back", "step": "review-response"}
  Preconditions: none; a record saved before this change has neither field, which reads as zero counts and none
  Validation: serde
Output:
  Type: the same, saved by apply_with
  Guarantees: a count, its hold and the stage are saved together
  On Error: as for any issue record
Invariants:
  - owners_word is none outside Exception, LeadAsking, Stopped and AwaitingRecovery
  - only Planned (tasks only) and the answer to an escalation lower a count
```

#### The setting

```yaml
Contract: "[limits] escalation, also in the Settings limits body"
Input:
  Type: optional whole number; null or absent turns it off
  Preconditions: 1 or more when set
  Validation: Config::check_shape
Output:
  Type: flow::Limits.escalation
  Guarantees: the other limits are unchanged
  On Error: refused under limits.escalation
Invariants:
  - changing it neither starts nor answers an escalation
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `escalation` | Settings → server → `config.toml` → flow | preserved | JSON number or `null`; TOML `escalation = 3`, left out when off | `Option<u32>`, then `check_shape` | `flow_limits` copies it |
| `send_backs`, `owners_word` | flow → issue record → flow | preserved | Saved issue state above | `SavedIssueState`; missing → default | Task keys are JSON strings |
| `Cause::SentBack.step` | flow → issue record and event lines → overview API → dashboard | preserved | `{"cause":"sent-back","step":"fix-ci"}` | The tagged `Cause`, then the generated type | `problemWords` uses only the tag |
| `from_bot` | accepted comments → `NewComments` → flow | transformed | — | — | True when any accepted comment has `author_is_bot` |

### State Transitions and Invariants

```yaml
State Definition:
  - Initial State: zero counts, owners_word none
  - Possible States: none, awaited {work}, given

State Transitions:
  working stage + none → a result's send-back reaches the number → exception {sent-back} + awaited
  ci + none → a failure passes the CI fix limit and reaches the number → exception {step fix-ci} + awaited
  exception + none → the lead's send-back reaches the number → exception (same cause and resume) + awaited
  exception + awaited → any lead action → lead-asking + awaited
  lead-asking + awaited → OwnerAnswered → exception + given, counts zero
  lead-asking | stopped | awaiting-recovery + none → OwnerAnswered → exception + given
  exception + given → retry, replan, redesign or drop → the action's stage + none, not counted
  exception + given → ask | recover → lead-asking | awaiting-recovery, still given

System Invariants:
  - while awaited, no lead action is carried out
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Validation | `escalation = 0` | `check_shape` | The save or reload is refused | Settings shows the reason under the field |

Every other failure keeps its existing handling.

## Implementation Plan

### Implementation Approach

**Selected Approach**: Hybrid: the flow first, then one vertical slice through the configuration and the daemon, then the Settings row.
**Selection Reason**: everything else relies on the hold, which can be tested in the flow alone.

### Technical Dependencies and Implementation Order

1. **Flow**
   - Technical Reason: the counts, hold and answer can be proved without Slack or Settings.
   - Prerequisites / Dependent Elements: includes `flow::Limits.escalation`, the saved state and `from_bot`. To keep the workspace building, the same change updates `flow_limits`, `new_comments`, the exhaustive `Cause` matches, the generated `Cause` type and `problemWords`.
2. **Configuration, daemon and the lead's instructions**
   - Technical Reason: the daemon test turns Escalation on in `config.toml`.
   - Prerequisites / Dependent Elements: item 1. Covers `config::Limits.escalation`, its validation and generated type, `flow_limits`, `exception_request`, the failed-checks lookup, `file_step` and `factory/steps/exception.md`.
3. **Settings row**
   - Technical Reason: it uses the generated type and the server's refusal.
   - Prerequisites / Dependent Elements: item 2. Includes the row, its story and the name in `SETTING`.
4. **Documents whose statements change**
   - Technical Reason: they describe the delivered behavior.
   - Prerequisites / Dependent Elements: items 1 to 3.
   - `docs/GUIDE.md`: the Question row, "When something goes wrong" (including repeating reviews or CI fixes), and the example configuration.
   - `docs/design/factory-core-design.md`: Steps states the hold once, for every counted send-back by a result or the lead, as an exception to the direct routes in the step table and Issue states. It also says what `retry` runs after the answer. The acceptance criteria that state a direct route or a limit, including AC-021, AC-022 and AC-036, and Review comments refer to it. Only a comment batch with a bot's comment can be held.
   - `docs/design/distribution-design.md`: `[limits]` and its validation.
   - `docs/design/change-request-correction-check-design.md`: `NewComments.from_bot`, and a reference to the hold where a maintained result goes to `review-response`.
   - `docs/design/correction-under-way-design.md`: the same reference where findings or a maintained finding go to `review-response`.
   - `docs/design/events-and-error-notices-design.md`: Review round, whose findings may be held before `review-response`.
   - `docs/design/review-feedback-progress-design.md`: the `sent-back` cause and its words.
   - `docs/ui-spec/oven-spring-ui-spec.md` and `docs/ui-spec/assets/dashboard/index.html`: the Safety and limits row. In the UI Spec, also the problem words and the M-02 reason.

### Migration Strategy

None. An issue record saved before this change loads with zero counts and `owners_word` none, which are correct for it.

## Security Considerations

- **Authentication & Authorization**: no new entry point. The existing Slack checks decide who can answer.
- **Input Validation**: `check_shape` checks the number for both Settings and file edits.
- **Sensitive Data Handling**: no new sensitive data.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Flow, board, issue store and decisions | No | They are the behavior under test |
| Slack, GitHub and agent CLI | Yes | Use the existing test channel, fake GitHub and scripted agents |
| Settings save in the story | Yes | Use the existing `save` mock; a Rust test proves the server's validation |

### Data Layer Testing Strategy

- **Schema dependencies**: `IssueState` and `SavedIssueState` in `crates/core/src/flow.rs`; `Limits` in `crates/core/src/config.rs`
- **Test data approach**: issue states serialized by the current code, and the existing `MINIMAL` configuration
- **Mock limitations acknowledged**: none; the tests use the real serialization

### Integration Verification Points

Each item is the single owner of its claim.

**Flow tests (`flow.rs`)**

1. **Results**: at 3, the third return is held in `SentBack` with only the lead filed. One table covers a document check, a test review, a review round (which still records its end), a maintained change-request check, a CI failure within its limit and a batch with a bot's comment. A batch of people's comments only adds nothing. With the setting off, counts grow and the step runs.
2. **Lead actions**: retry, replan and redesign each add to their work's count. The one that reaches the number is not applied, and the cause stays.
3. **Hold and answer**: while `Awaited`, every `ExceptionAction` leads to `LeadAsking`. `OwnerAnswered` resets every count. Retry then runs the held step with its check, round or comments still open, and redesign after a held lead action is carried out; neither is counted. The third later return is held again. After the answer to an ordinary lead question, existing counts stay and the lead's next action is not counted.
4. **Counts kept**: replan and redesign keep the counts, and `Planned` clears only the task counts.
5. **Round limits**: a CI failure that passes only its limit goes to the lead without being counted. One that reaches both keeps `Step { fix-ci }` and is `Awaited`, and the retry after the answer restarts the CI fix count and is not counted. When only `Escalation` is reached, the cause is `SentBack`, and that retry leaves the CI fix count unchanged.
6. **Saved state**: counts, `Awaited`, `Given` and `SentBack` survive a JSON round trip.

**Daemon tests**

7. **Question, wait and answer** (`issue_flow_int.rs`): with `escalation = 1`, a design review's findings post the lead's question and file no design item, while another issue merges. After a restart, the issue still waits. The answer reaches the lead's next item, and its retry files the design with the findings. The lead's filed items name the work, its count and the held design, then what retry runs. With `escalation = 1`, the item filed for a CI failure names the check that failed on the pushed head.
8. **Inputs** (daemon unit tests): the awaiting request names the work, its count and what is held where item 7 does not: a task, `Step { fix-ci }` and a held lead action. `exception` gets the comments source for a comment batch. `from_bot` is right for bot and people-only batches.

**Setting tests**

9. **Config and server**: an absent value and 1 load, 0 is refused under `limits.escalation`, and a save keeps the other limits.
10. **Settings story**: the row shows "off", saves 3 and empty, and shows a refusal of 0 under its field.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: each counted send-back adds one to the right work. The one that reaches the number waits for the owner's answer. The answer restarts every count and is carried out without being counted.
- **Verification method**: the tests above, the existing tests, and the checks under Quality Assurance Mechanisms.
- **Verification timing**: each item's tests with that item, and all checks before review.

### Early Verification Point

- **First verification target**: flow test 3, before any daemon work.
- **Success criteria**: no lead action is carried out before the answer. After it, the held step runs without being counted.
- **Failure response**: stop before item 2 and revise where the hold is stored.

### Output Comparison (When Replacing or Modifying Existing Behavior)

- **Comparison input**: the fact sequences in the existing flow tests, with `escalation: None`.
- **Expected output fields**: the same stage, cause, actions and existing counters. For example, with both limits unset, the first `ChecksFailed` from `Ci` still gives `Running { fix-ci }`, files `fix-ci` and sets `fix_ci_round` to 1; only `send_backs.change` is new.
- **Diff method**: keep the existing assertions and change only constructors. The issue records written out as JSON in the tests stay as they are, without the new fields, and prove that a kept record loads.
- **Transformation pipeline coverage**: N/A — the codebase analysis lists no transformation pipeline.

## Design Boundaries

- **Intentional limitations**: as the owner asked (`GH-88-design-70.md`), the design adds no edge-case handling. When an escalation coincides with a stopped operation, a recovery, an earlier open question or approval, or a failed save or lead run, today's behavior applies. This can include work going on, or the counts restarting, before the owner answers the escalation's question.
- **Existing extension points used**: `LeadAsking`, `Spec` decisions and both answer routes carry the question and its answer.

## References

- `docs/prd/factory-recovery-prd.md`: AC-036, AC-039, AC-083 to AC-087
- `docs/design/factory-core-design.md`
