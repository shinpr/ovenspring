# Escalation Design Document

## Overview

The owner can set `Escalation`: the number of send-backs at which the same work is escalated to them. The issue flow counts send-backs for each document, each task and the finished change. The send-back that reaches the number is not carried out. The lead tells the owner in Slack where the issue stands and asks how to proceed, and the issue waits for the answer.

## Background and Context

### Prerequisite ADRs

- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: the counts and the hold are part of the issue record, outside the repository.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the lead writes the question in its output and the daemon posts it.

The merged designs this changes are listed under Implementation Order, item 5.

### Requirement Convergence

- **Outcome**: N/A — covered by PRD `docs/prd/factory-recovery-prd.md` (AC-083 to AC-087, Success Criteria 8)
- **Non-Goals**: N/A — covered by the same PRD, which records none. AC-087 keeps Round limits' own counts and their route to the lead.
- **Left open by the owner**: None

The owner's words are in `sources/answers/GH-88-spec-65.md` (the setting's name, and escalation when the count reaches the number, both the first time and after a restart) and `GH-88-prd-68.md` (an answer may come from another thread). These readings of AC-084 are the factory's, not the owner's words:

| Case | Reading |
|---|---|
| A batch of pull request comments | Counts once for the finished change when it contains a configured bot's comment. A batch of people's comments only does not count. |
| The change-request check maintains a finding | Counts for the finished change, because the factory's own review sends it back. The person's request itself does not count. |
| The lead acts after the owner's words reached it, an approval of earlier work or a reply to its request included | Not counted, because AC-084 excludes corrections the owner asks for. Only the answer to an escalation restarts the counts (AC-086). |
| A recovery the owner approved, or marked resolved, runs the step again | Not counted. The owner decided it. If Resolved on a stop returns the failure to the lead, the lead's next action follows the ordinary rule. |
| Incomplete tasks from quality, refused commits or pushes, push conflicts, `DesignUnscoped` | Not counted. AC-084 does not list them. |
| The lead retries after a daemon operation stopped the issue | Counted when the saved stage runs a step: `Running`, `Asking`, or `Reviewing` with reviews to run. The stop ended that step's work and the retry runs it again. A step whose start failed counts too, like any step that could not finish. Other saved stages go on with an operation or a wait, and are not counted. |
| The lead retries a refused push, a closed pull request, or an issue whose dependency was lost | Not counted. The first two run an operation, not a step; the last starts an issue that had not begun. |
| `Escalation` is off, turned on or lowered | AC-083 turns off only the escalation, and AC-084 counts whatever the setting is, so send-backs still count while it is off. Only a new task list (AC-084) and the answer (AC-086) restart counts, so a changed number applies to them as they are. AC-085 acts on a send-back, so the change itself asks nothing and the next send-back is held. The comparison is "at least": an exact match would never escalate work already past the number. |
| A small issue without task files | Its implementation is the finished change. |

### Standards and Assumptions

#### Applicable Standards

- [x] Flow decisions have no I/O; the daemon saves the state before it carries out the actions `[explicit]` - Source: `crates/core/src/flow.rs` module doc, `crates/daemon/src/issues.rs:apply_with`
- [x] Branches on a closed set handle every value `[explicit]` - Source: `ovenspring-coding-principles`, Function Organization; followed by the `Stage`, `Fact` and `Step` matches in `flow.rs`
- [x] New saved fields have defaults in `SavedIssueState`, and new `Cause` values leave older tags unchanged `[implicit]` - Evidence: `base_due`, `Cause::Unsettled` - Confirmed: Yes
- [x] Dashboard text tells the owner what is happening and what to do next `[explicit]` - Source: `dashboard/CLAUDE.md`

#### Assumed Behaviors

- [x] Running a document's author with its check still open gives it that check's findings, and running `review-response` with the round or comments still open gives it theirs. - Evidence: `handoff.rs:corrected_checks`, `handed`; the findings are saved before the fact is applied (`issues.rs:take_finished`) - Design effect: if false, the held findings would have to be saved separately - Confirmed: Yes
- [x] `last_item` is set before an ended item's fact is applied, and an exception output is replaced only by an accepted one. So `handoff.rs:latest_exception` returns an output only when it came from the item that just ended. - Evidence: `issues.rs:take_finished` - Design effect: if false, `ask_owner` would need another way to recognize the current question - Confirmed: Yes
- [x] The owner's answers are in the refs of every later item, so the receiver can decline findings the owner accepts as they are. - Evidence: `issues.rs:file_step`; `judgment_route` (`Cleared`, `Converged`) - Design effect: if false, going on without a correction would need its own lead action - Confirmed: Yes
- [x] A daemon operation can stop an issue while its question is open, because pull requests are read in every stage that has not ended. - Evidence: `pulls.rs:observe_pull`, `stops.rs:settle_for`, `flow.rs:stopped` - Design effect: the reply to a stop notice must be told apart from the answer to the question - Confirmed: Yes

#### Quality Assurance Mechanisms

- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`, `cargo build --release`, `cargo deny check`, `cargo machete` — Enforces: formatting, lints, behavior, build and dependencies — Config: `.github/workflows/ci.yml` — Covers: Rust — Status: `adopted`
- [x] `check:all` and the story interaction tests — Enforces: static checks, build, unit tests, fixture E2E and stories — Config: `dashboard/package.json` — Covers: `dashboard/` — Status: `adopted`
- [x] Generated types match — Enforces: `dashboard/src/api/types.gen.ts` agrees with the Rust types — Source: `crates/server/src/types.rs` (regenerate with `OVENSPRING_WRITE_TYPES=1 cargo test -p ovenspring-server`) — Covers: `Limits`, `Cause` — Status: `adopted`

### Problem to Solve

The work on an issue can keep going back and forth without the owner hearing of it. Existing counters restart on ordinary transitions or cover only one kind of return. The lead can retry, replan or redesign any number of times. A lead question alone cannot hold a send-back either: today's flow accepts any action on each lead run, and a restart moves a `LeadAsking` issue on when it has a saved `resume`.

### Requirements

#### Functional Requirements

AC-083 to AC-087 of `docs/prd/factory-recovery-prd.md`.

#### Non-Functional Requirements

- **Durability**: counts and the hold survive a restart, and work under way is not counted again - Source: AC-039
- **Compatibility**: existing configurations and issue records load; issues under way start with zero counts - Source: AC-039; no source promises counts from before this change

## Acceptance Criteria (AC) - EARS Format

### The setting (AC-083)

- [ ] **When** the owner saves `Escalation` as a whole number of 1 or more, or empty, the system shall store it without changing the other limits, and apply it to later send-backs without a restart. **If** it is 0, **then** Settings shall show the reason under the field and save nothing.
- [ ] **While** `Escalation` is off, the system shall count send-backs and escalate none. **When** the next send-back makes a count at least the number then set, the system shall escalate it.

### Counting (AC-084)

- [ ] **When** findings, a maintained applied finding or a CI failure send work back, the system shall add one to that work's count: once for a whole review round, and once for a comment batch that contains a bot's comment.
- [ ] **When** the lead, without the owner's words, replans, redesigns or retries a step, the system shall add one to the count of the plan, the design or the step's work (Work mapping). A retry that returns to a saved stage counts when that stage runs a step, and not when it only goes on with an operation or a wait.
- [ ] The system shall not count people's comments, the owner's revisions and replies, lead actions that follow the owner's words, recoveries, refilings, or the returns excluded under Requirement Convergence.
- [ ] **When** a new task list is installed, the system shall start its tasks from zero and keep every other count. No retry, replan, redesign or new review round shall restart a count.

### The hold (AC-085, AC-087)

- [ ] **When** a send-back reaches the number, including at 1, the system shall not carry it out, and shall file `exception` for the lead to tell the owner where the issue stands and ask how to proceed. Whatever action that run returns, or if it cannot finish, the issue shall wait for the owner. Other issues shall continue.
- [ ] **While** an escalation is unanswered, a restart, a stopped operation, Resolved or a reply to a stop notice shall not carry out the held send-back. Cancel and a merge on GitHub shall still end the issue.
- [ ] **When** the lead asks, the system shall post the question its current run wrote. **If** that run wrote none, **then** the message shall name the work, its count and the send-back that is waiting, say why the work was to be sent back and, for a lead action, what the lead chose and the reason it gave then, whatever a later run returned, and ask how to proceed.
- [ ] **When** an escalation starts, the system shall close the issue's older questions. While it is unanswered, approving or replying to an earlier request shall neither answer it nor stop its question from being posted.
- [ ] **When** the owner approves or replies to the request for an approval wait saved in `resume`, the system shall apply that decision to the saved wait while the issue stays where it is. **When** the issue later returns there, it shall go on from that decision without asking again. A decision on another document or prototype shall not change the saved wait.
- [ ] **If** the daemon stops, or saving the question fails, after the wait is saved and before the question is, **then** the system shall create and send the question without carrying out the send-back. A question already saved shall be kept.
- [ ] **When** a CI failure passes the CI fix limit and reaches `Escalation`, the system shall ask the owner. **If** it passes only the CI fix limit, **then** the issue shall go to the lead as today, and only the lead's later send-back shall count.

### The answer (AC-086)

- [ ] **When** the owner answers the escalation's question, in its thread or through a conversation, the system shall set all of the issue's counts to zero and file `exception` with the answer. No other reply shall restart them.
- [ ] **When** the lead then acts, the system shall carry out the action without counting it. `retry` after a held result shall run the receiver that result would have gone to, with its findings. If only `Escalation` was reached, it shall leave the CI fix count unchanged.
- [ ] **While** the lead is following the answer, a restart or Resolved on a stop shall keep the issue with the lead, or with the owner if the lead has asked again or proposed a recovery.
- [ ] **When** the same work is sent back again after the answer, its count shall start from zero: at 3, the third send-back is escalated.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/flow.rs` | Send-backs, lead actions, answers, stops and saved state |
| Existing | `crates/core/src/{step,phase,config}.rs` | `Document` as a saved key; the new cause's phase; `Limits` and its validation |
| Existing | `crates/daemon/src/{issues,owner,corrections,stops,pulls,handoff}.rs` | The lead's request, questions and replies, owner words, resuming, bot comments |
| Existing | `factory/steps/exception.md` | What the lead does with an escalation |
| Existing | `dashboard/src/app/settings/sections.tsx`, `dashboard/src/lib/vocabulary.ts`, `dashboard/src/api/types.gen.ts` | The setting, its name in activity, the cause's words, generated types |
| Existing | The documents in Implementation Order, item 5 | Published behavior |

No new source file is needed.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `flow.rs:checked`, `correct`, `correction_reviewed`, `round_progress`, `judge_comments`, `pull_request` | Every result that sends work back runs its receiver from here |
| `flow.rs:after_exception`, `retry`, `redirect_author`, `resume` | Lead actions. `resume` also calls `after_exception(Retry)` after a recovery, and `start_over` can clear the state that identifies the work |
| `flow.rs:answered`; `owner.rs:reply_reaches`, `answer_by_reply`; `corrections.rs:answer_with` | Both answer routes share `reply_reaches`. Today an answer and a reply to a stop or recovery make the same fact |
| `corrections.rs:replace_item` | Gives the owner's words to a lead run under way without a flow fact |
| `stops.rs:resume_issue`, `resume_stopped` | End work and close questions before the flow decides whether the issue moves |
| `owner.rs:ask_owner` | Can reuse the question of an earlier exception output, and posts nothing while any `Spec` decision of the issue is open |
| `owner.rs:on_action` | Approving a PRD, prototype or design makes `OwnerAnswered` in any stage, after closing the request. No stage applies it to a wait saved in `resume`, so returning there finds no open request. A text reply (`OwnerReplied`) has the same gap |
| `stops.rs:stop_issue`; `flow.rs:return_to`, `calls_for` | A stop archives the issue's open items and leaves its questions open. Returning to `Running`, `Asking` or `Reviewing` runs steps again |
| `issues.rs:apply_with`, `reconcile_issue`; `owner.rs:deliver_waits` | The stage is saved before its actions run. Nothing creates a question that was never saved |
| `issues.rs:take_finished`; `handoff.rs:handed` | Every ended item replaces `last_item`, but only an accepted output replaces the saved one. The handed findings stay readable until their receiver runs |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/core/src/flow.rs:send-back-paths | Every transition that runs work again, against AC-084's wording | transform | The listed results and lead actions are counted. Owner, people and excluded returns keep their routes uncounted. | crates/core/src/flow.rs:969-975, 1034-1041, 1299-1311, 1323, 1403-1451, 1733-1758, 1826-1863, 1901-1968, 1971-1976, 1991-1998 |
| crates/core/src/flow.rs:work-identity | Which document, task or finished change a send-back belongs to | transform | `work_of` maps every step, using the open check and task, before any state is cleared. | crates/core/src/flow.rs:355-390, 497-513, 734-752, 1020-1033, 1218-1220; crates/core/src/step.rs:Check::document, Step::document |
| crates/core/src/flow.rs:Fact::Planned | When tasks are replaced | transform | Installing a task list also clears the task counts; its other behavior stays. | crates/core/src/flow.rs:1020-1033; flow test a_replan_keeps_the_installed_task_list_until_the_new_one_is_planned |
| crates/core/src/flow.rs:existing-counters | The existing counters that AC-087 keeps separate | preserve | They keep their resets and uses. Escalation has separate counts, and `SentBack` avoids the CI reset. | crates/core/src/flow.rs:916-921, 1420-1423, 1475, 1611-1617, 1647, 1747-1749, 1761-1764, 1870-1898, 1957-1962 |
| crates/core/src/flow.rs:limit-timing | Where Escalation and existing stops can meet | transform | Review limits and kept-twice stops keep their order. A CI failure that reaches both limits awaits the owner. A held round still records its end. | crates/core/src/flow.rs:1418-1426, 1471-1480, 1646-1656, 1746-1758, 1991-1998; GH-88-spec-65.md point 5 and '3 and 4' |
| crates/core/src/flow.rs:held-send-back-continuation | What the lead can run when the answer is to go ahead | transform | Retrying `SentBack` runs the receiver with its findings and leaves the CI count alone. Other causes retry as today. | crates/core/src/flow.rs:1826-1968; temporary flow test at HEAD, default Limits |
| crates/core/src/flow.rs:hold-and-answer-identity | What distinguishes an escalation and its answer | transform | `owners_word` tells waiting from answered. `OwnerSpoke` separates other replies from answers, questions from before the hold are closed, and `OwnerApproved` and `OwnerReplied` change only the wait they name. | crates/core/src/flow.rs:1768-1775, 1818-1824; crates/daemon/src/owner.rs:52-67, 383-428 |
| crates/core/src/flow.rs:actions-during-hold | Actions that could move held work before an answer | transform | Every lead action while `Awaited` becomes a question. Cancel and an outside merge still end the issue. | crates/core/src/flow.rs:1054, 1826-1863, 2066-2080; crates/daemon/src/issues.rs:1055-1120 |
| crates/daemon/src/stops.rs:resume-during-hold | Daemon restart, operation stops and recovery while held | transform | A restart or Resolved cannot skip the escalation or its answer. Other issues resume as today. | crates/core/src/flow.rs:816-890; crates/daemon/src/stops.rs:resume_issue, resume_stopped; crates/daemon/src/recovery.rs:take_recoveries, resolved; temporary flow test at HEAD; crates/cli/tests/resilience_int.rs:655-725 |
| crates/daemon/src/owner.rs:ask_owner | The escalation message and choice of question | transform | Only the current lead run's question is used, and older questions are closed when the hold starts. A missing question is created on a later pass. The escalation fallback says what is held and why. | crates/daemon/src/owner.rs:383-428; crates/daemon/src/issues.rs:2000-2041; factory/steps/exception.md; docs/ui-spec/oven-spring-ui-spec.md M-02 |
| crates/daemon/src/corrections.rs:conversation-answer | Answers outside the question's thread | transform | Conversation answers to a question still use `OwnerAnswered`. Words added to the lead's running item make `OwnerSpoke`, which does not answer the escalation. | crates/daemon/src/corrections.rs:354-400, 547-575, 578-637; GH-88-prd-68.md |
| crates/core/src/config.rs:Limits | The Escalation setting and changes to it | transform | Adds an optional value of 1 or more. Round limits' values and replacing the whole `Limits` on save stay. | crates/core/src/config.rs:364-384, 558; crates/server/src/settings.rs:317; dashboard/src/app/settings/sections.tsx:775-850; crates/daemon/src/lib.rs:373-390 |
| crates/daemon/src/overview.rs:position | What the dashboard shows during the lead's work and the owner's wait | transform | A held result shows "Escalation reached" while the lead has it. The owner's wait and other causes show as today. | crates/daemon/src/overview.rs:593-661; crates/core/src/phase.rs:271-281, 414-434; dashboard/src/lib/vocabulary.ts:83-165 |
| docs/GUIDE.md:limits-and-questions | Published limits, question reasons and lead actions | transform | The listed documents and lead instructions describe Escalation. Round limits keep their published behavior. | docs/GUIDE.md (Question row, 'When something goes wrong', 'Reviews or CI fixes keep repeating'); dashboard/src/app/settings/sections.tsx:830-831; docs/design/factory-core-design.md:108, 424; docs/design/distribution-design.md [limits]; docs/ui-spec/oven-spring-ui-spec.md:419, 496; docs/ui-spec/assets/dashboard/index.html:1045, 1076; factory/steps/exception.md |

## Design

### Change Impact Map

```yaml
Change Target: send-backs in the issue flow
Direct Impact:
  - flow.rs: counts, the hold, OwnersWord, Cause::SentBack, Fact::OwnerSpoke, Fact::OwnerApproved, the request OwnerReplied names, NewComments.from_bot, Limits.escalation
  - daemon: exception request, question selection, closing and creation, reply and approval facts, resume guards, bot comment flag
  - dashboard/src/lib/vocabulary.ts: `FACT` names OwnerSpoke "You replied in Slack." and OwnerApproved "You approved in Slack."
  - config, Settings, generated types, exception instructions and published documents
Indirect Impact:
  - issue records gain two defaulted fields; issue records and event lines can hold the new cause
  - a reply to a stop or recovery closes a question still open on the issue, since the lead takes the failure again
  - an approval, or a reply to its request, changes a matching wait saved in resume and no longer sends the issue to the lead
  - no lead question can reuse an earlier exception's question
  - any lead question that was never saved is created on a later pass
No Ripple Effect:
  - review_round, round.number, attempts and kept; their limits and resets
  - sprint flow and sprint exceptions
  - decision kinds, stages, ExceptionOutput, the merge gate
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `flow::Limits`, `config::Limits` | Both gain `escalation: Option<u32>` | Yes: `flow_limits` and test literals | The config key is optional and left out when unset |
| `IssueState` | Gains `send_backs`, `owners_word` | Yes: `SavedIssueState`, its conversion and `IssueState::new` | `#[serde(default)]` on both saved fields |
| `Cause` | Gains `SentBack { step }` | Yes: `Display`, `retry`, `redirect_author`, `phase.rs:stopped_phase`, `exception_request`, `problemWords` | A new tag; existing tags are unchanged |
| A reply to a recovery or stop makes `Fact::OwnerAnswered` | It makes `Fact::OwnerSpoke` | Yes: `reply_reaches` and the `Fact` matches | `Fact` is not saved; event lines save only its name |
| Approving a PRD, prototype or design makes `Fact::OwnerAnswered`; a reply to its request makes `Fact::OwnerReplied` | `Fact::OwnerApproved { of }` and `Fact::OwnerReplied { of }` | Yes: `on_action`, `reply_reaches`, the `Fact` matches and tests | `Fact` is not saved; the dashboard keeps its words for older event lines |
| `NewComments { change_requests }` | Gains `from_bot: bool` | Yes: `new_comments` and test literals | Not saved |
| `after_exception(s, action)` | `after_exception(s, output: &ExceptionOutput, limits)` decides whether to act; `carry_out(s, action)` is today's body | Yes: `done` calls the first, `resume` the second | Internal |
| `checked`, `correct`, `correction_reviewed`, `reviewed`, `rerun_checked`, `round_progress`, `judge_comments` | Take `limits` | Yes: their callers | Internal |

### Data Flow

```
findings | CI failure | comments with a bot's ─▶ send_back(receiver) ─▶ count the receiver's work
   below the number, or off ─▶ run(receiver)
   reached ─▶ owners_word = Awaited{work, nothing held from the lead}; Exception{SentBack{receiver}} ─▶ exception item

lead action ─▶ after_exception
   Awaited          ─▶ LeadAsking, whatever the action
   None             ─▶ count the action's work, if any: reached ─▶ Awaited{work, action and note}; same cause and resume ─▶ new exception item
                                                       otherwise ─▶ carry_out
   Given | Answered ─▶ carry_out, not counted

start of a hold ─▶ open Spec decisions superseded ─▶ record saved
LeadAsking without an open question ─▶ reconcile_issue ─▶ ask_owner

answer to a question ─▶ OwnerAnswered ─▶ Awaited: counts = 0, Answered | None: Given ─▶ exception item
other words to the lead ─▶ OwnerSpoke ─▶ None: Given | otherwise unchanged
approval or reply to its request ─▶ OwnerApproved | OwnerReplied {of}
   ─▶ the current or saved wait for `of` goes on; the issue's own stage changes only for a current wait; None: Given
```

### Selected Design

#### 1. Work and counts (`flow.rs`)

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

`SendBacks::of(work)` reads a count, and `add(work)` increments it and returns the new value. `Fact::Planned` clears only `tasks`, where it installs the new list. The escalation's answer replaces the whole value with its default. Nothing else lowers a count. `Document` gains `PartialOrd`, `Ord` and kebab-case serialization.

**Work mapping.** `work_of(s, step) -> Option<Work>` is the only mapping, with an exhaustive match on `Step`. It is read before a transition clears any state.

| Step | Work |
|---|---|
| A document's author or one of its checks | That document |
| `requirements` | The PRD |
| `codebase-analysis`, `scope-check` | The design |
| `prototype`, `ui-analysis` | The UI Spec |
| `test-design`, `decompose` | The plan |
| `implement` | The current task; the finished change without task files |
| `test-review`, and `review-response` while the test review is open | `test_review_task()`; otherwise the finished change |
| `quality` | The work of the refused commit's step (`refused`) if that step is not `quality`; otherwise the finished change |
| `code-review`, `security-review`, `rerun-check`, any other `review-response`, `fix-ci`, `merge-base` | The finished change |
| `exception`, and the sprint's and conversation's steps | None |

The rows for preparation steps name the document the step prepares.

#### 2. Results that send work back

```rust
/// Adds a send-back to the work's count. When it reaches Escalation, the owner's answer is awaited.
fn count_send_back(
    s: &mut IssueState,
    work: Work,
    held: Option<HeldAction>,
    limits: Limits,
) -> bool {
    let count = s.send_backs.add(work);
    let reached = limits.escalation.is_some_and(|n| count >= n);
    if reached {
        s.owners_word = OwnersWord::Awaited { work, held };
    }
    reached
}

/// Sends work back to `step`, or holds it for the owner.
fn send_back(s: &mut IssueState, step: Step, limits: Limits) -> Vec<Action> {
    if work_of(s, step).is_some_and(|work| count_send_back(s, work, None, limits)) {
        return exception(s, Cause::SentBack { step });
    }
    run(s, step)
}
```

`send_back` replaces `run` at exactly these places:

- `correct`, which handles document checks, design sync and test review, for findings and for a first maintained result;
- the `MaintainedApply` arm of `correction_reviewed`;
- both returns to `review-response` in `round_progress`;
- `judge_comments`, only when `comments.from_bot` is true. `new_comments` sets it when any accepted comment has `author_is_bot`; `accept` admits only configured bots;
- `ChecksFailed` within the CI fix limit.

The surrounding bookkeeping stays as it is: the check, correction, round, `attempts`, `kept` and `fix_ci_round` are set before the hold. The hold therefore keeps what the receiver needs, and running the receiver later does not repeat it. `RecordReviewRound` still goes with the result, because the round has ended and its findings are known even if their correction waits. It is not emitted again when the receiver runs. A finding kept twice, or a review past its Round limit, still goes to the lead without being counted; the lead's later send-back is.

When `ChecksFailed` passes the CI fix limit, no fix would run, so the limit alone counts nothing. If one more count would reach `Escalation`, `count_send_back` runs. Either way the cause stays `Step { fix-ci }`, so the lead's retry restarts the CI count as it does today.

#### 3. The lead's actions and the owner's words

```rust
/// What the owner has said about what the lead or the owner has.
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum OwnersWord {
    /// Nothing: the lead's send-backs are counted.
    #[default]
    None,
    /// The owner's words reached the lead: what it does next is not counted.
    Given,
    /// This work's send-back is held until the owner answers the escalation.
    /// `held` is the lead's, or none when a result's send-back is held.
    Awaited { work: Work, held: Option<HeldAction> },
    /// The owner answered the escalation: the lead follows the answer, not counted.
    Answered,
}

/// A lead action held at Escalation, with the reason the lead gave for it.
pub struct HeldAction {
    action: ExceptionAction,
    note: String,
}
```

The value applies only in `Exception`, `LeadAsking`, `Stopped` and `AwaitingRecovery`. At its end, `next` sets it to `None` in every other stage. This one rule covers carried-out actions, cancel, merge and resuming, so no exit needs its own cleanup. `OwnersWord::escalated()` is true for `Awaited` and `Answered`.

`after_exception` reads the value before any action changes state:

- **`Awaited`**: every action goes through `lead_asks`, including `drop` and `recover`. A lead run that could not finish already does.
- **`None`**: `Replan` counts for the plan and `Redesign` for the design. The call to `count_send_back` passes `HeldAction` with the output's `action` and `note`, so the reason is saved with the hold and a later run cannot replace it. `Retry` counts for the work of the step it runs: with a saved `resume`, `rerun_step` gives that step; without one, it is the step the cause names (`Step`, `Unsettled` or `SentBack`). When there is no step, and for other actions, nothing counts. If the count reaches the number, the action is not applied: `to_lead` files a new lead run with the same cause and `resume`. No continuation is saved, because after the answer the lead chooses again from the same state. Otherwise `carry_out` applies the action.
- **`Given` or `Answered`**: `carry_out`, without counting.

```rust
/// The step that returning to the saved `stage` runs again, if any.
fn rerun_step(s: &IssueState, stage: &Stage) -> Option<Step> {
    let mut returned = s.clone();
    return_to(&mut returned, stage.clone());
    calls_for(&returned).first().map(|filing| filing.step)
}
```

It reads what `return_to` and `calls_for` would do on a copy, so no second list of stages has to agree with them. All of `Reviewing`'s steps belong to the finished change, so the first one gives the work, and the retry counts once.

`carry_out` is today's `after_exception` body, including clearing `refused` on replan and redesign. `resume` calls it directly after a recovery, so that rerun is neither counted nor held.

**The continuation.** `Cause::SentBack { step }` names the receiver a held result would have gone to:

- `retry` gets its own arm, `run(s, step)`, so it never reaches the `fix-ci` reset. This also runs `review-response` for a held round, where retrying `Unsettled { code-review }` would leave nothing to run.
- `redirect_author` treats `SentBack { target.step() }` like `Step { target.step() }`. A redesign or replan of a document with held findings keeps its open check, so the author receives them.
- `stopped_phase` and `Display` treat it like `Step`.

If the owner accepts held findings as they are, the lead retries. The receiver reads the answer in its refs and can decline the findings, and the existing judgment routes go on from there. A CI failure has no such route, because the merge gate still needs the checks to pass.

**Answers.** In `LeadAsking`, `Stopped` and `AwaitingRecovery`, `answered` updates the value and then calls `to_lead` as today. Its `AwaitingApproval` arm moves unchanged to `approved(s, of)` (below). `Awaited` becomes `Answered` and the counts restart; `None` becomes `Given`; other values stay. Doing this in `Stopped` too means the question can still be answered if an operation stops the issue while it is open.

`Fact::OwnerSpoke` covers the owner's replies to a stop or recovery, and words added to the lead's item. It changes `None` to `Given` in the four stages and nothing in others. In `LeadAsking`, `Stopped` and `AwaitingRecovery` it also calls `to_lead`, as a reply to a stop or recovery does today. It never answers an escalation. It has two sources:

- `reply_reaches`, for a `Recovery` or `Stopped` decision. `Spec` still makes `OwnerAnswered`, so answers from the thread and from a conversation behave the same. Before applying `OwnerSpoke`, `answer_by_reply` supersedes the issue's open `Spec` decisions: the lead takes the failure again and asks a new question, and an old one could otherwise be answered while no stage takes the answer. It does this only when the reply's source is not yet among the issue's answers, so finishing the same reply after a restart cannot close the new question.
- `replace_item`, when it adds words to the `exception` item of an issue in `Exception`. The words and the fact are saved together with `apply_with`. Other items keep using `update_issue`. Words that arrive before the escalation's question is posted reach the lead, but the question is still asked.

**Which question an answer belongs to.** While `Awaited`, an open `Spec` decision is always the current escalation's question, and `OwnerAnswered` comes only from a reply to it:

- When `next` makes an issue `Awaited` that was not, `apply_with` supersedes the issue's open `Spec` decisions before it saves the record. By then the issue is no longer waiting for those questions: one could be left by a step that was stopped while asking, or by an earlier lead question. A hold never starts from an answer, so this cannot close the question being answered. If the daemon stops before the save, the issue goes on from its saved stage, as after any stop before a save. `supersede_questions` does this both here and for `OwnerSpoke`, and leaves approvals open, because a retry can return to their wait.
- During the hold, only `ask_owner` in `LeadAsking` opens a `Spec` decision. Every way back to the lead without an answer (`OwnerSpoke`, or Resolved on a stop) supersedes it first.
- An approval, or a text reply to its request, makes a fact of its own (below), so it cannot answer the escalation.

Both reply routes use the same decision record, so an answer from another thread releases the hold too. The flow and the decision need no question id.

**Approvals and replies to their requests.** The cause of a lost decision is that it closes the request without changing the wait it was about. Both facts name that wait, from the decision's kind (`Prd`, `Prototype` or `Design`): `on_action` applies `OwnerApproved { of }`, and `reply_reaches` gives `OwnerReplied { of }`. Neither checks `owners_word`. Both go through one function:

```rust
/// Applies the owner's decision to the wait for `of`: the issue's own, or the one it returns to.
fn decide_wait(
    s: &mut IssueState,
    of: Approve,
    go_on: fn(&mut IssueState, Approve) -> Vec<Action>,
) -> Vec<Action>
```

- If the stage is `AwaitingApproval { of }`, it returns `go_on`'s actions, as today.
- If `resume` is that wait, it runs `go_on` with the wait as the stage, saves the resulting stage in `resume`, and puts the lead's or owner's stage back. Other changes, such as `prd_approved`, stay. It drops the actions: each `go_on` only runs one step, which `calls_for` files when the issue returns to `Running`.
- Otherwise the wait is not changed. The kind must match, so approving an earlier PRD cannot approve a design.

`go_on` is `approved` for an approval. For a reply it runs `of.step()`, so the author receives the reply from the answers. In the lead's and owner's four stages, both facts also change `None` to `Given`, whether or not a wait matches. They never change `Awaited` or `Answered`, the counts or the current stage, and never file the lead. The escalation and its question therefore stay open. After its answer, `retry` goes on from the saved decision and is not counted. If the lead redesigns or replans instead, the saved stage is discarded as today.

This applies with or without a hold: an approval given while the lead has a stopped issue is lost the same way today. In `LeadAsking`, `Stopped` and `AwaitingRecovery`, the issue therefore stays where it is, where today an approval sends it to the lead.

#### 4. Restarts and stops

- `resume_stopped` skips an issue whose `owners_word.escalated()`. Its saved stage, question, recovery request or lead item stays, and `reconcile` refiles a missing lead item.
- `reconcile_issue` calls `ask_owner` for an issue in `LeadAsking`, after its check for issues held by a conversation turn. `apply_with` saves the stage before it carries out `AskOwner`, so a restart or a failed write between the two can leave no decision to send. `ask_owner` returns when a question is already open, so only a missing one is created, from the saved record. `deliver_waits` then sends it if Slack did not accept it. Creating it again uses the same text, because `last_item` and the outputs do not change in `LeadAsking`. If creating it keeps failing, the issue stops as for any operation, and the hold stays.
- `IssueState::resumes()` replaces the conditions at the top of `resume_issue`. It is true in `Stopped` and `AwaitingRecovery`, and in `Exception` or `LeadAsking` with a saved `resume` unless escalated. When it is false, nothing is ended or superseded. This also covers Resolved pressed on an old stop notice.
- In `flow::resume`, an escalated issue in `Stopped` returns to the lead with its cause and `resume`. In `Exception` or `LeadAsking` it does not move. `AwaitingRecovery` follows today's path; under an escalation it is reachable only after the answer.

If Resolved returns an `Awaited` issue to the lead, its old question is superseded as today, and the lead asks again. `stopped`, `recovery_failed` and `to_lead` keep the value.

#### 5. What the lead and owner read (`issues.rs`, `owner.rs`, `exception.md`)

`escalated(record) -> Option<String>` describes the hold while `Awaited`, from saved data alone. The request and the fallback question share it:

- **What is held**: the issue, the work (document name, task file or finished change), its count, and that this send-back reached `Escalation` and was not carried out. For a result, it names the step that would have run (the step in the cause, `SentBack` or `fix-ci`); for a lead action, the saved `held.action`.
- **Why**: for `SentBack` to any step but `fix-ci`, each finding in `handoff::handed(record)`: its `description` or `claim`, what `remaining` says when a check maintained it, or its id when it has none of these. For a CI failure (no `held`, and a cause that names `fix-ci`), that CI failed on the pushed commit, with the pull request's URL. For a lead action, the saved `held.note` is the lead's reason for it, and `what_stopped(cause)` describes the cause saved in the stage: it is today's `match` on the cause in `exception_request`, with the closed pull request's text added. For a stopped operation, `record.stopped`'s error follows while it names that operation; a later stop during the hold replaces the record and must not be shown as the reason. `exception_request` keeps its own stop branch when nothing is escalated.

A later run's action and note are not part of this text: that action was not carried out and is not the one held.

The findings and `held.note` go under headings after the facts, so Slack shows the facts first and those details in the thread (`split_details`).

- **`exception_request` while `Awaited`**, before its other branches: that text, then "Tell the owner where the issue stands and ask how to proceed: choose `ask`." When the cause's step is `fix-ci`, the request also names the failed checks, using the lookup taken out of `fix_ci_request`.
- **`exception_request` while `Answered`**: the request for its cause, plus "The owner answered the escalation; the answer is in your refs. Follow it." For `SentBack { step }`, it says that `retry` runs `step` with what was sent back. Without an escalation, requests are unchanged.
- **`exception.md`**: the opening adds a send-back held at Escalation. Way forward says that when the item asks for an escalation question, the lead chooses `ask` and says in `question` what was sent back, why it has not settled, what the held send-back would do, and what the owner can choose; the flow carries out no other action before the answer. Once the item says the owner has answered, the lead follows the answer, and `retry` runs the held step. These sentences apply only when the item says so, so sprint exceptions are unchanged.
- **`ask_owner`**: for `LeadAsking`, it uses an exception output's `question` only when `latest_exception(record)` finds that output. Without one, and with `escalated(record)`, the fallback puts "Reply with how to proceed." between that text's facts and its first heading, and adds the last item's Result, when there is one, under a last heading that says it is what the lead's latest run recorded. Without `escalated(record)`, today's fallback stays. Questions from other steps are unchanged.

#### 6. The setting and dashboard

- `[limits] escalation` is optional. `check_shape` rejects 0 under `limits.escalation` with "Enter 1 or more, or leave it empty to turn it off." Values the Round limits accept do not change.
- Settings › Safety and limits gets an `Escalation` row after Round limits. Its description is "When the same work has been sent back this many times, the lead asks you how to proceed, and the issue waits for your answer." Its summary is the number or "off". The number field's hint is "1 or more. Empty to turn it off."
- The row uses `count(value, true)`. Invalid text and the server's refusal of 0 both appear under the field as `limits.escalation`, as for Issues at once. `saveLimits` keeps the other limits.
- `SETTING` names `limits.escalation` `Escalation`, and `problemWords` returns "Escalation reached" for `sent-back`. A held lead action keeps its original cause's words while the lead writes the question. `LeadAsking` already appears as waiting for the owner.

#### Added design surface

- **Addition**: the `Escalation` setting
  - **Current evidence**: AC-083; "Add a new setting and design it with its own dedicated behavior" (`GH-88-spec-64.md`)
  - **Lower-surface insufficiency**: Round limits keep their own meaning (AC-087)
  - **Subtraction result**: the owner cannot set the number (AC-083)
- **Addition**: `send_backs` (saved) and `Work`
  - **Current evidence**: AC-084 to AC-086
  - **Lower-surface insufficiency**: existing counters restart or cover other returns; event lines do not record the work or the lead's action; item filings also include first runs and repairs
  - **Subtraction result**: separate counts that survive retries, redesigns and restarts are lost (AC-084, AC-039)
- **Addition**: `owners_word` (saved)
  - **Current evidence**: AC-084 (corrections the owner asks for), AC-085 (the wait), AC-086 (the answer and carrying it out)
  - **Lower-surface insufficiency**: stage and cause are the same before and after an answer. Instructions alone cannot stop other lead actions or a restart. A cause cannot hold the value, because a held lead action needs its original cause. The saved exception output cannot stand for the held action and its reason, because a later accepted output replaces it. Putting it in four stage variants would repeat it at each place they are built
  - **Subtraction result**: without `Awaited`, the held send-back can run before the answer. Without `held`, the fallback cannot name the held action or give its reason once a later lead run returns another one (AC-085). Without `Answered`, carrying out the answer counts, and a restart can skip it. Without `Given`, a correction the owner asked for counts. `Given` and `Answered` stay separate because a restart still resumes a stopped operation after an ordinary answer
- **Addition**: `Cause::SentBack { step }` (saved)
  - **Current evidence**: AC-086 (carry out the answer), AC-087 (Round limits keep their counts)
  - **Lower-surface insufficiency**: `Step { fix-ci }` is also the cause when a fix could not finish or passed its limit, and retrying those restarts the CI count. A saved `resume` would be run by a restart
  - **Subtraction result**: going ahead after an escalation restarts the CI fix count (AC-087)
- **Addition**: `Fact::OwnerSpoke` (not saved)
  - **Current evidence**: AC-086 restarts the counts only for an escalation's answer; a stop notice and the question can be open together; AC-084 excludes corrections the owner asks for
  - **Lower-surface insufficiency**: in `Stopped`, `OwnerAnswered` cannot show which message was answered, and adding words to the lead's item makes no fact
  - **Subtraction result**: a reply about a stop releases the held send-back, or an answer given while stopped is missed (AC-085, AC-086)
- **Addition**: `Fact::OwnerApproved { of }`, and `of` in `OwnerReplied` (not saved)
  - **Current evidence**: AC-085 (the escalation waits for its own answer) and AC-062 (the factory never stops silently); a closed request cannot be decided again
  - **Lower-surface insufficiency**: `OwnerAnswered` answers the escalation. Skipping it during a hold loses the approval. Asking again when the issue returns would make the owner repeat a decision. Without `of`, a decision on an older request could change another document's wait
  - **Subtraction result**: an approval or reply either releases the hold or leaves the issue waiting with no open request (AC-062, AC-085)
- **Addition**: `NewComments.from_bot` (not saved)
  - **Current evidence**: AC-084 counts review findings but not people's corrections; AC-022 judges both kinds of comment
  - **Lower-surface insufficiency**: the existing payload names only change-request findings, and the flow reads no records
  - **Subtraction result**: either bot findings are missed or people's corrections count (AC-084)

### Data Contracts

#### Saved issue state

```yaml
Contract: IssueState.send_backs, IssueState.owners_word, Cause::SentBack
Input:
  Type: |
    send_backs: {"documents": {"design": 2}, "tasks": {"0": 1}, "change": 0}
    owners_word: {"state": "none" | "given" | "answered"} or {"state": "awaited", "work": <Work>, "held": {"action": "retry" | "replan" | "redesign", "note": "..."} or null}
    Work: {"document": "design"} | {"task": 0} | "change"
    Cause: {"cause": "sent-back", "step": "review-response"}
  Preconditions: none; both fields may be absent
  Validation: serde. Absent fields load as zero counts and "none"
Output:
  Type: the same, saved by apply_with in the write that saves the stage
  Guarantees: a count and its hold, or an answer's source, the restart of the counts and the new stage, are saved together
  On Error: as for any issue record
Invariants:
  - owners_word is none outside Exception, LeadAsking, Stopped and AwaitingRecovery
  - while it is awaited, no fact files work other than the lead's exception
  - while it is awaited, an open Spec decision is this escalation's question, and only a reply to it makes OwnerAnswered
  - OwnerApproved and OwnerReplied change only a wait for the same `of`, current or in resume; from resume, they file nothing
  - only Planned (tasks only) and the answer to an awaited escalation lower a count
```

#### The setting

```yaml
Contract: "[limits] escalation, also in the Settings limits body"
Input:
  Type: optional whole number; null or absent turns it off
  Preconditions: 1 or more when set
  Validation: Config::check_shape, on load and on save
Output:
  Type: flow::Limits.escalation, read for every fact
  Guarantees: the other limits are unchanged; a running daemon uses the new value from the next fact
  On Error: the save is refused under limits.escalation; a running daemon refuses an invalid edited file and keeps its settings, as today
Invariants:
  - changing it neither starts nor answers an escalation
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `escalation` | Settings → server → `config.toml` → flow | preserved | JSON number or `null`; TOML `escalation = 3`, left out when off | `Option<u32>`, then `check_shape` | `flow_limits` copies it |
| `send_backs`, `owners_word` | flow → issue record → flow | preserved | Saved issue state above | `SavedIssueState` with defaults | Integer task keys are JSON strings |
| `Cause::SentBack.step` | flow → issue record and event lines → overview API → dashboard | preserved | `{"cause":"sent-back","step":"fix-ci"}` | The tagged `Cause`, then the generated type | `problemWords` uses only the tag |
| `from_bot` | accepted comments → `NewComments` → flow | transformed | — | — | True when any accepted comment has `author_is_bot` |

### State Transitions and Invariants

```yaml
State Definition:
  - Initial State: zero counts, owners_word none
  - Possible States: none, given, awaited {work, held}, answered

State Transitions:
  any working stage + none → a result's send-back reaches the number → exception {sent-back} + awaited
  ci + none → a failure passes the CI fix limit and reaches the number → exception {step fix-ci} + awaited
  exception + none → the lead's send-back reaches the number → exception (same cause and resume) + awaited
  exception + awaited → any lead action, or the run cannot finish → lead-asking + awaited
  lead-asking | stopped + awaited → OwnerAnswered → exception + answered, counts zero
  lead-asking | stopped | awaiting-recovery + none → OwnerAnswered → exception + given
  exception + none → OwnerSpoke → exception + given
  lead-asking | stopped | awaiting-recovery → OwnerSpoke → exception; none becomes given, other values stay
  exception | lead-asking | awaiting-recovery → Stopped → stopped, value kept
  stopped + awaited | answered → Resolved → exception, value kept
  exception + given | answered → retry, replan, redesign or drop → the action's stage + none, not counted
  exception + given | answered → ask → lead-asking, or recover → awaiting-recovery, value kept
  awaiting-recovery → the procedure succeeds or Resolved → as today, not counted
  the four lead and owner stages → restart → awaited or answered stays; otherwise as today
  awaiting-approval {of} → OwnerApproved {of} | OwnerReplied {of} → the next step | the author, as today
  the four lead and owner stages → OwnerApproved | OwnerReplied → same stage; a matching wait in resume becomes the next step | the author; none becomes given, other values stay
  lead-asking with no open question → next pass → the question is created, stage and value kept
  any not ended → canceled or merged on GitHub → ended + none

System Invariants:
  - While awaited, only an answer to the question, a cancel or an outside merge releases the issue.
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Business logic | The lead returns another action, or cannot finish, while `Awaited` | `after_exception`, `Fact::Stuck` | `lead_asks`; no other action is carried out | The owner gets the question, or the fallback with what is held and why |
| Infrastructure | The lead cannot start | Two failed launches, `Fact::Stopped` | The existing stop notice; Resolved returns the issue to the lead | The owner learns what failed; the escalation still waits |
| Infrastructure | The daemon stops, or saving fails, after the wait is saved and before the question is | `LeadAsking` with no open question, in `reconcile_issue` | `ask_owner` creates it | The question arrives after the next pass; the hold stays |
| External | Slack does not accept the question | `post_decision` fails | The unsent decision is sent again, as today | The issue waits and the question arrives later |
| External | The failed checks cannot be read for the lead's request | Filing the exception fails | The existing reconcile and operation-stop handling, as for `fix-ci` | The escalation waits; a failure that stops the issue reaches the owner as today |
| Validation | `escalation = 0` | `check_shape` | The save or reload is refused | Settings shows the reason under the field |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Hybrid: the flow first, then one vertical slice through the daemon, then the setting.
**Selection Reason**: every other part relies on the hold, which is the riskiest premise and can be tested in the flow alone. The daemon slice then proves the question, answer and restart. The setting can be verified separately once the flow reads the limit.

### Technical Dependencies and Implementation Order

1. **Flow: counts, hold and answers**
   - Technical Reason: these decide whether the hold works, without Slack or Settings.
   - Prerequisites / Dependent Elements: includes `flow::Limits.escalation`, saved state, `Cause::SentBack` in core, `OwnerSpoke`, `OwnerApproved`, `OwnerReplied { of }` and `resumes()`. Items 2 and 3 depend on it. To keep the workspace building and approvals working, the same change adds the new approval and reply facts in `on_action` and `reply_reaches`, the exhaustive arms, test literals, generated `Cause` type and `problemWords`.
2. **Daemon and the lead's instructions**
   - Technical Reason: the hold needs the right question, reply facts and resume guards before it can be turned on.
   - Prerequisites / Dependent Elements: item 1. Covers `exception_request`, `escalated`, `what_stopped`, `ask_owner`, `supersede_questions`, `apply_with`, `reconcile_issue`, `reply_reaches`, `answer_by_reply`, `on_action`, `replace_item`, the `OwnerSpoke` and `OwnerApproved` words in `FACT`, `resume_issue`, `resume_stopped`, `new_comments` and `factory/steps/exception.md`.
3. **Configuration**
   - Technical Reason: the daemon integration tests turn the behavior on through `config.toml`.
   - Prerequisites / Dependent Elements: item 1. Adds `config::Limits.escalation`, its validation, `flow_limits` and the generated `Limits` type. It ships in the same pull request as item 2.
4. **Settings row**
   - Technical Reason: it uses the generated type and the server's refusal.
   - Prerequisites / Dependent Elements: item 3. Includes the row, its story and the name in `SETTING`.
5. **Documents whose statements change**
   - Technical Reason: they describe the delivered behavior.
   - Prerequisites / Dependent Elements: items 1 to 4.
   - `docs/GUIDE.md`: the Question row, "When something goes wrong" (including repeating reviews or CI fixes), and the example configuration.
   - `docs/design/factory-core-design.md`: the acceptance criteria for limits, stops and recovery; the exception actions and findings paragraphs in Steps; Issue states; and Resolved, replies, questions and restarts under Exceptions, recovery and resilience. The restart rule must say which escalated issues stay where they are, and that a missing lead question is created. Steps states the hold once, for every counted send-back by a result or the lead, as an exception to the direct routes in the step table and Issue states. When a held result's receiver runs, it gets the same findings. The acceptance criteria that state a direct route, including AC-021 and AC-022, and Review comments refer to that rule; Review comments says that only a batch with a bot's comment can be held.
   - `docs/design/distribution-design.md`: `[limits]` and its validation.
   - `docs/design/owner-interface-design.md`: `OwnerSpoke` and `OwnerApproved` in the fact list, and `OwnerApproved` in the Approve data flow. Under Decisions and approvals: when the start of a hold or a reply supersedes an open question, how an approval or a reply to its request changes a saved wait, and that a missing lead question is created on a later pass.
   - `docs/design/owner-replies-design.md`: words given to an existing exception do not answer an escalation; a reply to its open question does, from either route.
   - `docs/design/change-request-correction-check-design.md`: `NewComments.from_bot`, and holding a maintained check result.
   - `docs/design/correction-under-way-design.md`: where AC1, Comment correction and the state transitions send findings or a maintained finding to `review-response`, a reference to Factory Core's hold. The rechecks, push and replies stay as they are.
   - `docs/design/issue-cleanup-design.md`: where Work running in the checkout off the loop and the recovery test repeat the rule that a stopped operation runs again on start, a reference to Factory Core's exception for escalated issues. Reporting an unknown recovery result and keeping the checkout do not depend on that rule. The existing test stays the case without an escalation.
   - `docs/design/github-git-identity-design.md`: in the connection guard's row of Error Handling, the same reference for running the operation again. The guard and the need to restore `origin` stay as they are.
   - `docs/design/events-and-error-notices-design.md`: Review round, whose findings may be held before `review-response`.
   - `docs/design/review-feedback-progress-design.md`: the `sent-back` cause and its words.
   - `docs/ui-spec/oven-spring-ui-spec.md` and `docs/ui-spec/assets/dashboard/index.html`: the Safety and limits row. In the UI Spec, also the problem words and the M-02 reason.

### Migration Strategy

No migration step is needed. Older issue records load with zero counts and `none`; no past send-backs are reconstructed. Configurations without the key keep `Escalation` off. A version without this change rejects a configuration that contains `escalation`, and cannot read an issue record whose cause is `sent-back`. Supporting a downgrade is not a requirement.

## Security Considerations

- **Authentication & Authorization**: no new entry point. The existing channel checks that a reply comes from an owner, and conversation answers use the same decision checks. An agent's output cannot answer an escalation.
- **Input Validation**: configuration validation checks the number for both Settings and file edits. `from_bot` comes only from comments `accept` admitted.
- **Sensitive Data Handling**: no new sensitive data. Counts and step names are saved in the issue record, and the lead's question uses the existing Slack path.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| `flow::next` and issue state | No | They are the behavior under test |
| Board, issue store and decisions | No | The daemon tests use the real ones to prove saving and restart |
| Slack, GitHub and agent CLI | Yes | Use the existing `RecordingChannel`, fake GitHub and scripted agents |
| Settings save in the story | Yes | Use the existing `save` mock; a Rust test proves the server's validation |

### Data Layer Testing Strategy

- **Schema dependencies**: `IssueState` and `SavedIssueState` in `crates/core/src/flow.rs`; `Limits` in `crates/core/src/config.rs`
- **Test data approach**: serialized issue records from before and after this change, and the existing `MINIMAL` configuration
- **Mock limitations acknowledged**: none for saved data; the tests use the real serialization

### Integration Verification Points

Each item is the single owner of its claim. Cases in one item may be rows of one table-driven test.

**Flow tests (`flow.rs`)**

1. **Results**: at 1 and 3, the Nth return of a document check, a design sync, a task's test review, a parallel review round, a change-request check, a CI failure and a batch with a bot's comment is held. Each ends in `SentBack` with only the lead filed, plus `RecordReviewRound` for the round. A people-only batch and the excluded returns add nothing. With the setting off, counts grow and the receiver runs; turning it on holds the next return.
2. **Lead actions**: retry, replan and redesign each reach the number without changing the check, correction, round, refusal, cause or `resume`. With a saved `resume`, retrying `Running` or `Asking` for a document's author counts for that document and is held at the number; after the answer, the same retry runs it. `Reviewing` counts once for the finished change. A saved `Pushing` or `Ci` adds nothing, and neither do the excluded retries or a successful recovery. A table covers each row of Work mapping.
3. **Hold**: start from an escalated result, and from an escalated redesign of a stopped operation with a saved `resume`. Every `ExceptionAction` and a stuck lead lead to `LeadAsking`. `Resume`, `Stopped` then `Resume`, and `Stopped` then `OwnerSpoke` never run the held work or the saved stage. `Canceled` and `MergedOnGitHub` end the issue and clear the value. For each `Approve` value, saved as the wait in `resume`, a matching `OwnerApproved` or `OwnerReplied` in each of the four stages keeps the stage, `Awaited` and the counts, files nothing, and saves the next step or the author. A different `of` leaves `resume` unchanged. The same facts with `None` give `Given`, and the lead's retry then runs the saved step without counting it.
4. **Answer**: `OwnerAnswered` in `LeadAsking` and in `Stopped` resets every count. Retry then runs each held receiver with its check or correction still open. Redesign, another question and a recovery are not counted. `Resume` does not move an issue in `Exception` or `LeadAsking` off the answer. The third later return is held at 3. After an ordinary answer, or `OwnerSpoke` during `Exception`, the next lead action is not counted, existing counts stay, and later lead actions count again.
5. **Counts kept**: replan, redesign, owner revision and a new review round keep the counts. `Planned` clears only the task counts.
6. **Round limits**: a CI failure that passes only its limit goes to the lead without counting, and the lead's retry then counts. When both are reached, the owner is awaited, and a retry after the answer restarts the CI count as today. When only `Escalation` is reached, that retry leaves the CI count unchanged. Existing Round limit and kept-twice tests pass with the setting off.
7. **Saved state**: an older record loads with the defaults. Document and integer task counts, every `OwnersWord` and `SentBack` survive a JSON round trip.

**Daemon tests**

8. **Question, answer and restart** (`issue_flow_int.rs`): an earlier exception asked a question. A later redesign reaches `Escalation`, and the lead runs again. Only its new question is posted, its request names the work and count, and no design item is filed. Another issue merges meanwhile. After a restart the same question is open. The answer reaches the lead's next item, and the redesign then runs.
9. **Stopped issue** (`resilience_int.rs`): with an escalation and a saved `resume`, a restart and Resolved run no held work. A reply to a stop notice closes the old question and files the lead without answering the escalation. A conversation answer to the new question does answer it. Another restart, before the lead acts on the answer, leaves the lead's item in place. The existing restart test still passes for an ordinary question.
10. **Older decisions** (`owner.rs` tests): start with an open step question, an open earlier lead question and an open PRD, prototype or design approval, then start a hold. The older questions are closed, the approval stays open, and the new question is posted. Approving during the hold, in `LeadAsking` and in `Stopped`, records the approval and leaves the hold, its question and the counts as they are. In one case, the operation had stopped the issue in the design approval wait: after that approval, the escalation's answer and the lead's `retry`, `test-design` is filed, with no second request and nothing counted. A text reply in place of the approval files `design` with the reply in its refs. A reply to a closed question changes nothing. A reply to the current question releases the hold from its thread and, in a separate case, through a conversation. Finishing an already applied stop reply again does not close the new question.
11. **Missing question** (`resilience_int.rs`): restart from a saved `Awaited` issue in `LeadAsking` with no decision. One question is created and posted, and no held work runs. With a saved `Unsent` or `Pending` question, no second one is created; the unsent one is sent.
12. **Text and inputs** (daemon unit tests): the awaiting and answered requests, including the failed checks for `fix-ci`; the fallback when the current lead run wrote no question but an earlier one did. In a stopped-operation case, the first lead run chose redesign and the second could not report: the message names the operation and its error, redesign and the first run's note. If the second instead returned drop with another note and no question, the message still gives redesign and the first run's note as what is held and why, and leaves out drop's note. For held findings, new and maintained, and for a CI failure, it gives the reason and the step, and leaves out an unrelated older exception's note. Also: `from_bot` for bot-only, people-only and mixed batches. An owner's correction to a running exception records its words and `Given` together and refiles one item.

**Setting tests**

13. **Config and server**: an absent value and 1 load, and 0 is refused under `limits.escalation`. A Settings save keeps the other limits, and a later fact uses the changed value without a restart.
14. **Settings story**: the row shows "off", saves 3 and empty with the other limits, and shows a refusal of 0 under its field.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: each counted send-back adds one to the right work. The one that reaches the number does not run before the owner answers. The answer restarts every count and can be carried out without being counted. With `Escalation` off, existing routes and Round limits behave as before, apart from the changes listed under Output Comparison.
- **Verification method**: the tests above, the existing Rust and dashboard tests, and the repository checks under Quality Assurance Mechanisms.
- **Verification timing**: flow tests with item 1, daemon and configuration tests with items 2 and 3, the story with item 4, and all checks before review.

### Early Verification Point

- **First verification target**: flow tests 3 and 4, including the escalated redesign with a saved `resume`, before any daemon work.
- **Success criteria**: before the answer, no tested fact runs the held work or the saved stage, and cancel and merge still end the issue. After the answer, every held receiver can run without being counted.
- **Failure response**: if `owners_word` cannot close a route without per-stage exceptions, stop before item 2 and revise where the hold is stored.

### Output Comparison (When Replacing or Modifying Existing Behavior)

- **Comparison input**: the fact sequences in the existing flow tests, with `escalation: None`; the existing daemon question, recovery and restart scenarios.
- **Expected output fields**: the same stage, cause, actions and existing counters. For example, with both limits unset, the first `ChecksFailed` from `Ci` still gives `Running { fix-ci }`, files `fix-ci` and sets `fix_ci_round` to 1; only `send_backs.change` is new. Four behaviors change on purpose: a lead run that wrote no question does not reuse an older one; a reply to a stop or recovery supersedes an open question; a lead question that was never saved is created on a later pass; and an approval or a reply to its request changes the matching wait, current or saved, without sending the issue to the lead.
- **Diff method**: keep the existing assertions, changing only constructors and replacing `OwnerAnswered` with `OwnerSpoke` where a test stands for a reply to a stop or recovery, and with `OwnerApproved { of }` where it stands for an approval. Assert the four changes in tests 3 and 9 to 12.
- **Transformation pipeline coverage**: N/A — the codebase analysis lists no transformation pipeline.

## Design Boundaries

- **Intentional limitations**:
  - The excluded returns and retries under Requirement Convergence do not count. The refused-push retry stays uncounted because AC-084 names lead actions that redo the work or rerun a step, and this one retries an operation. No recorded loop of it supports widening that list.
  - Counts appear in the lead's question, not in a dashboard counter or history. No acceptance criterion needs either.
  - `on_action` still closes a request before it applies the approval, for a current or a saved wait. A stop between the two can lose the approval, as it can today. This change does not make that gap larger.
  - A finding later declined still counts, because the count goes up when the work is sent back.
- **Existing extension points used**: `LeadAsking`, `Spec` decisions and both answer routes carry the escalation question; `Action::File` files the lead.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A review bot's comment without a problem is accepted and judged like its findings, so it adds a send-back | Low: the owner may be asked earlier than the real findings would cause | Medium | The question says what was sent back, so the owner can tell the lead to continue. The flow does not guess findings from comment text. If this causes needless questions, fix it where comments are accepted |
| The lead's question explains the situation poorly | Medium: the owner needs a follow-up before deciding | Low | The request names the work and count, the instructions say what to explain, and code review checks both texts. The wait does not depend on the wording |

## References

- `docs/prd/factory-recovery-prd.md`: AC-036, AC-062 to AC-064, AC-067, AC-083 to AC-087
- `docs/prd/owner-decisions-in-slack-prd.md`: AC-030, AC-033
- `docs/design/factory-core-design.md`, `docs/design/owner-interface-design.md`, `docs/design/owner-replies-design.md`
