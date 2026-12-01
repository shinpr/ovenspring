# Exception Rescope Design Document

## Overview

The lead can send an issue back to `requirements` from its exception. A step that cannot go on because the owner's answer changed what an earlier step settled can then hand the issue back through the existing `blocked` route.

## Background and Context

### Requirement Convergence

- **Outcome**: when the owner's reply in a question's thread changes what an earlier step settled, the issue can go back without a new mention from the owner.
- **Non-Goals**: None stated
- **Open questions**: None

This fixes a defect against AC-018 and AC-036. No PRD changes.

### Problem to Solve

A reply to an open question goes directly to the step that asked it, because that step can usually go on with the answer. In GH-88, the answer changed what the approved PRD said, so `scope-check` could not go on.

`factory/rules.md` already says to set an item `blocked` when a premise fails and its correction belongs to another owner. `scope-check` considered this, but `replan` and `redesign` go back no further than the plan or the design. It asked the owner to mention the bot instead.

## Acceptance Criteria

- [ ] **When** the lead chooses `rescope` for an issue's exception, the system shall run `requirements` with the owner's answers, and the issue shall go on from its result. No correction, check, review round or refused commit of the earlier work shall carry on.
- [ ] **While** `Escalation` is set and no owner's answer is awaited, the system shall neither count nor hold a `rescope`.

## Design

1. **Action**: `ExceptionAction` gains `Rescope` (`"rescope"`). In `flow.rs:carry_out`, it clears `refused` with `Replan` and `Redesign`, then calls `start_over` and `run(s, Step::Requirements)`. `file_step` already gives `requirements` the owner's answers and the issue's outputs, including the lead's note.
2. **Escalation**: `flow.rs:after_exception` does not count `Rescope`. It takes up requirements the owner changed, and AC-084 excludes corrections the owner asks for. Counting it could hold the owner's own correction, which is not counted when they ask for it in a mention. The flow does not tell these apart from a `rescope` the lead chooses without new words from the owner. While an escalation's answer is awaited, `rescope` becomes the question, like every other action.
3. **Sprint**: `sprint.rs:after_exception` handles `Rescope` like the other issue-only actions. The sprint exception's request names it with them.
4. **`exception.md`**: the output shape lists `rescope`, and the actions add: "`rescope`: the requirements are settled again."

Reply routes, conversations and `factory/rules.md` do not change.

### Added design surface

- **Addition**: `rescope`
  - **Current evidence**: `scope-check` in GH-88 had no way to hand the issue back
  - **Lower-surface insufficiency**: `retry` runs the blocked step again. `replan` and `redesign` start after the requirements. `ask` leaves the owner to send the issue back
  - **Subtraction result**: the lead cannot send a blocked issue back to its requirements (AC-018, AC-036)

## Implementation Plan

One change. It also adds `rescope` to the exception actions in `docs/design/factory-core-design.md`. `docs/GUIDE.md` says that the lead can send an issue back to an earlier step, so it lists no separate action.

## Verification Strategy

- **Flow**: add `rescope` to `the_leads_way_forward_takes_the_issue_to_the_level_it_names`, which owns where each action leads. A separate test starts with a correction, check, review round and refused commit, and checks that none carries on.
- **Escalation**, flow: at 1, `rescope` runs `requirements` with nothing counted. The existing test of every action while the answer is awaited includes `rescope`.
- **Integration**: one test follows GH-88. With an approved PRD, `scope-check` asks, the owner replies in the question's thread, and the step ends `blocked`. The lead chooses `rescope`. `requirements` receives the reply and names the PRD to update, and the owner is asked to approve the updated PRD.
- **Real launches**: with a GH-88-shaped answer, `scope-check` ends `blocked`, and the lead then chooses `rescope`. Scripted agents cannot show these choices.
- The checks in `.github/workflows/ci.yml` pass.
