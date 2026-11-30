# Replacement Work Plan After Execution Began Design Document

## Overview

When an issue goes back to design or planning after its implementation has started, the lead writes a replacement Work Plan. This plan holds only the changes and checks the revised design still needs, judged against the current worktree and the issue's earlier run results. The factory runs only that plan's tasks, starting with its first. An empty plan goes straight to the quality run. The final review covers every change the issue made before and after the redesign. Unverified implementation stays out of the design commit until quality passes. A design correction made inside a pending review round still returns to that round's rechecks, as today; replacement planning follows only a design that returns to the build. The record of what ran before stays in the run records the factory already keeps.

## Background and Context

### Prerequisite ADRs

None. `docs/adr/` holds no ADR that governs task planning, the issue flow or review scoping.

### Requirement Convergence

The requirements output `state/outputs/20261128-203930-requirements-GH-41.json` (§ convergence) is the convergence record. No PRD exists.

- **Outcome**: When an issue returns to design during implementation, the factory continues from the first change or check the revised design still needs. Work that still satisfies the revised design triggers no executor run. The final review covers the issue's changes from before and after the redesign.
- **Non-Goals**: None stated. Changing how the lead decides to redesign stays outside the outcome.
- **Left open by the owner**: None.
- **The owner's decision**: `state/sources/answers/GH-41-spec-29.md` answers "run record only". The previous plan's execution history is the record the factory already keeps: board items (active and archived), `events.jsonl`, `launches.jsonl` and each step's output. Old plan text and task files are not versioned. The issue page's task-name lookup gets no plan-version lookup. As the question to the owner described, runs from before the replacement show no task name rather than a wrong one.
- **Adjacent candidate**: The requirements left the lead's `replan` exception action (a plan-only rewrite during implementation) unconfirmed. This design covers it only because it shares the same mechanism. The signal is "an implementation run of the issue exists", not "a redesign happened". It adds no surface for `replan`.

### Standards and Assumptions

#### Applicable Standards

- [x] Factory step definitions, their skill references, and the wording of item inputs the code writes for agents are "changes to the instructions Oven Spring gives its agents". A person reviews them before merge. `[explicit]` - Source: the owner's list of changes a person reviews; `factory/`
- [x] The factory commits work only after the repository's quality checks pass on it. `[explicit]` - Source: `docs/prd/issue-design-and-implementation-prd.md` AC-020; `docs/design/factory-core-design.md` AC-020
- [x] Persisted `IssueState` and `IssueRecord` load through serde defaults. A new field needs a default. `[explicit]` - Source: `crates/core/src/flow.rs` (`SavedIssueState`), `crates/daemon/src/issues.rs` (`IssueRecord`). This design adds no persisted field.
- [x] The flow is a pure state machine stepped by facts. The daemon translates finished items into facts (`after_done`). `[implicit]` - Evidence: `crates/core/src/flow.rs` (`item_ended`), `crates/daemon/src/issues.rs` (`after_done`, `planned`) - Confirmed: Yes

#### Assumed Behaviors

- [x] Every ended item, whatever its status (done, blocked, failed), is moved to the board archive with its front matter (`step`, `issue`, `status`, `out`). Its output file stays at `out`. `IssueRecord.outputs` keeps only the latest *done* output per step. - Evidence: `crates/daemon/src/issues.rs` `take_finished` (`archive_item` before the `Status::Done` branch that inserts into `outputs`); `crates/daemon/src/history.rs` `items_of` reads the same archive - Design effect: the archive, not `outputs`, is the source for "implementation started" and for the earlier results the lead reads (I002, I003) - Confirmed: Yes
- [x] A blocked or failed `implement` can leave edits in the worktree, and the lead's `exception` can answer `redesign`. - Evidence: `crates/cli/tests/issue_flow_int.rs` (`a_retried_tasks_test_review_lists_both_attempts…` fixture: an edit and `status: blocked`); `crates/core/src/flow.rs` `after_exception` `Redesign` - Confirmed: Yes
- [x] Implementation edits stay uncommitted until the `Quality` commit point. The `DesignSync` commit point runs `git add -A`, so a redesign during implementation commits those edits under "add the design" before quality. - Evidence: `crates/core/src/flow.rs` `check_cleared` (`Check::DesignSync => commit_then`), `after_commit`; `crates/daemon/src/issues.rs` `commit` (`git add -A`) - Design effect: the `DesignSync` commit is limited to the Design Doc directory (I004) - Confirmed: Yes
- [x] The `DesignSync` commit is followed by the pending round's rechecks when `correction == Some(Round)`, before the approval and `TestDesign` branches. A lead `Redesign` keeps the round's correction when the open check is the Design Doc's (`redirect_author`); a `Redesign` from a failed build step has no open Design Doc check and clears `correction`. - Evidence: e201c3d `crates/core/src/flow.rs:1239` (`after_commit`), `:1688` (`redirect_author`); `docs/design/correction-under-way-design.md` AC4 - Design effect: replacement planning is the continuation only of a design that returns to the build; the round's route is unchanged (Conflict-001) - Confirmed: Yes
- [x] A refused commit runs `quality` with the repository's output, and the same commit point is retried after it passes (`s.refused` holds the point until a commit is made). The quality-fixer may correct a file outside the Design Doc directory, for example a whole-repository hook that reports a source file. - Evidence: e201c3d `crates/core/src/flow.rs:1023-1031` (`done`, Quality pass → `commit_then(refused point)`), `:1216` (`refused`), `:1233` (`after_commit` clears it); `crates/daemon/src/issues.rs` `IssueRecord.flow`; `crates/cli/tests/issue_flow_int.rs` `refusing_hook` (the fix is `lint-fixed` at the repository root) - Design effect: a DesignSync commit retried after a refusal commits the whole worktree (Conflict-002) - Confirmed: Yes
- [x] An entry staged before a commit point (for example an executor's own `git add src/x.rs`) is consumed by an unscoped `git commit`, even when only a pathspec was passed to `git add`. `git commit -- <pathspec>` (`--only`, the default with paths) commits the working-tree contents of the named paths only, "disregarding any contents that have been staged for other paths"; those entries stay staged. A path given to `git commit` must be known to the index, so new files under it are added first. - Evidence: review finding I004 (a disposable index kept `src/pending.rs` staged next to `docs/design/issue.md` after `git add -A -- docs/design`); `git-commit(1)` § `--only` and § `<pathspec>`; e201c3d `crates/daemon/src/issues.rs:1160–1176` (`git commit -q -m` with no pathspec). A local probe of the scoped commit was refused by the factory's commit guard, so integration test (a) observes it first. - Design effect: the DesignSync commit names the Design Doc directory both when staging and when committing (I004) - Confirmed: Yes (documentation; observed by test (a))
- [x] Decompose writes ordinal task files (`{plans}/tasks/{key}-task-NN.md`) before the daemon reads them, and `planned()` can still refuse them (`task-files-unreadable` → `Fact::Stuck`). A pending or refused decompose can therefore have overwritten a task file of the installed list without installing anything. - Evidence: `factory/steps/decompose.md` § Preserve task boundaries; e201c3d `crates/daemon/src/issues.rs:1035–1048`; `crates/daemon/src/history.rs:785–803` (`heading_of` reads the live file) - Design effect: an implement row's task name is shown only while no decompose of the issue has launched after the installing one (I007) - Confirmed: Yes
- [x] `after_done` sends every `decompose` document output to `planned()`, whatever its status. `DocumentOutput.paths` defaults to `[]` when absent. Today a blocked decompose fails only because the flow refuses an empty task list. - Evidence: `crates/daemon/src/issues.rs` `after_done`; `crates/core/src/output.rs` `DocumentOutput`, `check_document`; `crates/core/src/flow.rs` `document_done` (blocked → `step_failed`, question → `ask`) - Design effect: only a completed decompose without a question reaches `planned()`, and a completed decompose must name `paths` explicitly (I005) - Confirmed: Yes
- [x] `task_route`/`next_task_or_redo` advance from a finished task (`task + 1`). They are not an entry point for a new list. - Evidence: `crates/core/src/flow.rs` `task_route` - Design effect: `Fact::Planned` dispatches task 0 or `quality` directly (I001) - Confirmed: Yes
- [x] A `Planned` fact is written to `events.jsonl` with its time each time the daemon applies one. - Evidence: `crates/daemon/src/records.rs` `FactEvent`, `fact_events`; `state/events.jsonl` (GH-9 `Planned` at 2026-11-27T04:36:09Z and 06:10:22Z) - Design effect: history ties task metadata to the decompose that installed the current list (I007) - Confirmed: Yes
- [x] A stub-driven `implement` with an empty task list is filed without a task ("Implement {key} within its requirements."). - Evidence: `crates/core/src/flow.rs` `Fact::Stubs` arm; `crates/daemon/src/issues.rs` request text for `Step::Implement` - Confirmed: Yes

#### Quality Assurance Mechanisms

- [x] `cargo test` — Enforces: flow unit tests, daemon unit tests, CLI integration tests — Config: workspace `Cargo.toml` — Covers: `crates/**` — Status: `adopted`
- [x] Repository's configured lint/format checks on Rust code — Enforces: static checks — Covers: `crates/**` — Status: `adopted`
- [x] Factory step text — Enforces: nothing automated — Covers: `factory/steps/*.md`, `factory/skills/**` — Status: `noted (verified by the person who reviews instruction changes, with the walkthrough in Verification Strategy, and by flow tests of the outputs those steps produce)`

### Problem to Solve

During GH-9, the replacement Work Plan marked P1-T1..T3 complete (`state/plans/GH-9.md`). Even so, the factory filed an `implement` run for each of them (`state/events.jsonl`, GH-9, 2026-11-27 06:10–06:13Z) before the first required change. The owner waits for, and pays for, executor runs that change nothing.

### Current Challenges

1. `factory/steps/work-plan.md` defines an update only for pre-execution plans and says to "preserve completed task state". Nothing tells the lead to plan from the worktree and the earlier run results, or to leave out work that holds. The work-plan input names no earlier result.
2. `decompose` writes one task file per plan task, whatever its checkbox says, and the flow runs every task file.
3. An empty task list is a decompose failure (`flow.rs` `Fact::Planned`). When implementation is already complete, the issue stops instead of going on to its checks.
4. A large change reviewed in units sees only the files its replacement tasks changed. `planned()` resets the per-task trees, so work from before the redesign reaches no unit.
5. After a replacement, the issue page shows the new plan's task names on runs from before it, because task files reuse the same paths.
6. The flow resets `task` but not `redo`/`redoing` when a new plan arrives. A redesign during a quality-driven redo would point the next implement at an old index in the new task list.
7. A redesign during implementation commits the unverified implementation edits with the design (`git add -A` at `DesignSync`).

### Requirements

#### Functional Requirements

- FR1: After implementation has started, the lead writes the replacement Work Plan from the current worktree, the governing documents and the issue's earlier run results. The plan's tasks hold only the changes and checks still needed. For a previously completed task the revised design affects, a task holds only the change or verification it now needs.
- FR2: The factory starts with the first task of the replacement plan. Work that holds triggers no `implement` run.
- FR3: When the replacement plan has no task, the issue goes to `quality` without an `implement` run.
- FR4: The final review covers the issue's changes before and after the replacement.
- FR5: Earlier runs stay visible as records. They show no task name or count from a plan that did not carry them.

#### Non-Functional Requirements

- **Compatibility**: Existing `state.json` issue records load unchanged, and a first plan dispatches, reviews and records history as today. Source: repository contract (`SavedIssueState`, AC-020 for first plans).
- **Commit contract**: Implementation is committed only after quality passes, also across a redesign. Source: PRD AC-020.

## Acceptance Criteria (AC) - EARS Format

### Replacement plan execution

- [ ] **AC-1** **When** decompose of a Work Plan written after implementation started yields task files, the system shall file `implement` first for the first task file in dependency order, then each following task file. It shall file no `implement` for any task of the previous plan. A redo the previous plan's quality run left pending is dropped. A first plan's dispatch order is unchanged. (FR2)
- [ ] **AC-2** **When** decompose of a Work Plan written after implementation started completes with `"paths": []`, the system shall file `quality` next, with no `implement` before it. After quality passes, it shall commit and start the review round as for any finished build. (FR3)
- [ ] **AC-3** **If** decompose completes with `"paths": []` and the issue's current run has no `implement` run, **then** the system shall file `exception` for `decompose`, as today. **If** a decompose output is blocked, **then** the system shall file `exception` for `decompose`. **If** a completed decompose output has no `paths` field, **then** the system shall treat it as an invalid output. (Compatibility)
- [ ] **AC-4** **When** `work-plan` is filed for an issue whose current run has an `implement` run, its input shall carry `priorExecution`, listing every earlier `implement`, `test-review`, `quality`, `review-response`, `code-review` and `security-review` item of that run, done or not, blocked and failed attempts included, with its status, archived item path and output path. **If** the current run has no `implement` run, **then** the input shall carry no `priorExecution`, also when an earlier run of the same key implemented work. A run is the issue's working record from its `begun_at`; a held issue carried into a later sprint stays one run (`docs/design/issue-record-lifetime-design.md`). (FR1)
- [ ] **AC-5** **While** a large change's plan was written after the current run's implementation started, the system shall file one `code-review` whose `implementationFiles` is "the change from origin/<base>", and its full review shall be an initial review: neither it nor the round's `security-review` receives `prior_feedback`, `previous_review` or `change_to_review` from an earlier round's output. A carried reconciliation filed before that full review (round reviews that maintained an applied finding before the send-back, `docs/design/issue-wide-review-counts-design.md`) receives `prior_feedback`. The committed branch shall then hold the files changed before and after the replacement. (FR4)
- [ ] **AC-6** **When** an `implement` or `quality` item filed with an empty task list runs after a Design Doc is recorded, its `governing_sources` shall name the issue's recorded PRD, Design Doc and Work Plan. (FR3)
- [ ] **AC-7** **When** an issue's runs are listed, the system shall show a decompose run's task count only for the decompose item that installed its run's current task list. It shall show an implement run's task reference only for a launch that started after its run's installation, and the task's name only while no later decompose of the key has launched and the run is the working record. A run is the one the launch belongs to (`docs/design/issue-record-lifetime-design.md`): a later run of the same key changes neither the task numbers nor the counts shown for an earlier run, and a run that has ended shows no task names, since its task files are removed at its release. An issue with no recorded `Planned` fact lists as today. (FR5)
- [ ] **AC-8** The `work-plan`, `plan-review` and `decompose` step definitions and the plan template shall state the replacement-plan rules in Selected Design § Step definitions. (FR1)
- [ ] **AC-9** **When** the `DesignSync` commit point is passed, the system shall commit only changes under the recorded Design Doc's directory. Implementation edits present in the worktree, unstaged or already staged, stay uncommitted until the `Quality` commit point, which commits them. **If** the repository refused that commit and the `quality` run that follows passes, **then** the retried commit shall commit the whole worktree, the quality run's corrections outside the Design Doc directory included, before the rechecks of a pending round or the next build step. (Commit contract)
- [ ] **AC-10** **When** the `DesignSync` commit of a Design Doc correction is made while a review round is pending (`correction == Some(Round)`), the system shall continue to that round's rechecks, with no `work-plan` filed, also after a lead `Redesign` of a blocked design review or design sync. **When** it is made after a lead `Redesign` of a blocked build step (`implement`, `test-review`, `quality`), the system shall continue through the design approval when one is required, then `test-design` and `work-plan`, and the plan is a replacement plan. (FR2; `docs/design/correction-under-way-design.md` AC4)

## Existing Codebase Analysis

Line references are to `origin/main` at e201c3d (GH-52 merged), to which the issue branch was fast-forwarded.

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/flow.rs` `item_ended` `Fact::Planned` | Empty tasks → decompose failure; sets `tasks`, `units`, `task`; runs `Implement` |
| Existing | `crates/core/src/output.rs` `StepOutput::parse` / `check_document` | Refuses a completed document with no path or paths; `paths` defaults to `[]` |
| Existing | `crates/daemon/src/issues.rs` `take_finished`, `after_done`, `planned`, `commit`, `file_step` | Archives ended items; reads task files, computes units, resets trees; commits with `git add -A`; builds the handoff `Ctx` |
| Existing | `crates/daemon/src/handoff.rs` `Ctx::author` (`Document::WorkPlan`), `executor_scope`, `code_review` | Work-plan inputs; executor/quality scope; review units |
| Existing | `crates/daemon/src/history.rs` `row`, `detail` | Task reference of implement/decompose rows |
| Existing | `factory/steps/work-plan.md`, `plan-review.md`, `decompose.md` | Step definitions |
| Existing | `factory/skills/ovenspring-documentation-criteria/references/plan-template.md` | Plan structure |
| Existing | `docs/design/factory-core-design.md` | AC-020, step table, § The review round |
| New | `docs/design/replacement-work-plan-design.md` | This document |

### Integration Points

- **Integration Target**: the flow's `Fact::Planned` transition. **Invocation Method**: the daemon's `planned()` returns `Fact::Planned` or `Fact::Stuck { step: Decompose }`.
- **Integration Target**: the agents of `work-plan`, `plan-review` and `decompose`. **Invocation Method**: item inputs written by `handoff.rs`, plus the step definitions under `factory/steps/`.
- **Integration Target**: the `DesignSync` commit. **Invocation Method**: `Action::Commit { after: DesignSync }` → `Daemon::commit`.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/core/src/flow.rs:after_exception` | `Redesign` keeps `tasks/task/redo/redoing`. `Replan` clears them (removed by this design). Both reach `WorkPlan → PlanReview → Decompose → Planned` |
| `crates/core/src/flow.rs:task_route`, `next_task_or_redo` | Advance from a finished task; route to `Quality` when none is left |
| `crates/core/src/flow.rs:document_done` | Blocked document → `step_failed`; question → `ask` |
| `crates/daemon/src/issues.rs:take_finished` | Archives every ended item; records `outputs` only for done ones |
| `crates/daemon/src/issues.rs:task_files` | Trees keyed by index into the current `flow.tasks` |
| `crates/daemon/src/issues.rs:commit` | `git add -A` and an unscoped `git commit` at every commit point |
| `crates/daemon/src/handoff.rs:code_review` | `units.len() <= 1` → whole change from `origin/<base>` |
| `crates/daemon/src/handoff.rs:governing_documents` | PRD, Design Doc and Work Plan, or the issue and requirements when none |
| `crates/daemon/src/history.rs:items_of` | Existing read of the issue's archived and active items |
| `crates/cli/tests/issue_flow_int.rs:a_review_return_receives_only_the_outstanding_finding`, `assert_each_unit_reviews_its_tasks`, `a_large_issue_has_its_prd_approved_and_its_change_reviewed_by_unit` | Scripted exception actions and unit review checks to extend |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/core/src/flow.rs:item_ended Fact::Planned | Empty task list is a decompose failure | transform | The flow accepts an empty list and runs `Quality`. A non-empty list runs `Implement` on task 0, as today. The first-plan failure moves to the daemon, which knows whether implementation has run (AC-1, AC-2, AC-3). | crates/core/src/flow.rs:943-951 |
| factory/steps/work-plan.md:Update Mode | Work Plan after execution | transform | The step defines the replacement plan: plan from the worktree and the runs in `priorExecution` that bear on whether each obligation is already satisfied, only remaining tasks, an `Already Satisfied` record, no carried `[x]` tasks (AC-4, AC-8). | factory/steps/work-plan.md:91, :109; crates/daemon/src/handoff.rs:373-379 |
| factory/steps/decompose.md:§2 | Every plan task becomes an executor run | preserve | Decompose stays a 1:1 transform. Because the replacement plan lists only remaining work, 1:1 runs only remaining work. It only gains the zero-task output (AC-8). | factory/steps/decompose.md:40, :82; crates/core/src/plan.rs:read_task; state/events.jsonl GH-9 2026-11-27T06:10:22Z Planned → implement items 06:10–06:13Z |
| crates/daemon/src/issues.rs:planned | Per-task trees reset at every Planned | transform | Trees are still reset. A plan written after implementation started gets no review units, so its review is the whole change from `origin/<base>`, which includes pre-replacement work (AC-5). | crates/daemon/src/issues.rs:1061; handoff.rs:538-546 |
| crates/core/src/flow.rs:after_exception Redesign, Replan | Redesign leaves old task state; Replan clears it | transform | `Fact::Planned` resets `redo` and `redoing` with `task`, so both routes start the replacement at its first task (AC-1). `Replan`'s own clearing of `tasks`, `redo`, `redoing` and `task` is removed: `Planned` does it, and the installed list stays in `flow.tasks` until the next `Planned` on both routes, which history reads (AC-7). | crates/core/src/flow.rs:1667-1670 vs 1659-1665; crates/daemon/src/history.rs:781 |
| crates/daemon/src/history.rs:781-797 | Execution history of the previous plan | transform | Per the owner's "run record only": no plan versioning. Task metadata is shown only on runs of the decompose that installed the current list, found from the `Planned` fact. A task name read from a file that a later decompose may have rewritten is omitted (AC-7). | crates/daemon/src/history.rs:781-797, :800 heading_of; crates/daemon/src/records.rs fact_events |
| crates/core/src/flow.rs:IssueState | Persisted issue state | preserve | No field is added. The signal is derived from the board archive. | crates/core/src/flow.rs:303-330, SavedIssueState 334-405 |
| docs/design/factory-core-design.md:103 (AC-020) | Documented flow contract | transform | Updated with this design (Conflict-003, Conflict-004): AC-020, the step table's `decompose` and `quality` rows, § The review round, § Commits and § Issue states carry the replacement-plan cases. | docs/design/factory-core-design.md:103, :403, :406, :417, :423, :448-450 |
| crates/core/src/flow.rs:after_commit DesignSync | A pending round resumes after the design commit | preserve | The `correction == Some(Round)` arm stays first; a round's Design Doc correction never reaches `WorkPlan` (AC-10). | crates/core/src/flow.rs:1239; docs/design/correction-under-way-design.md AC4 |

## Design

### Change Impact Map

```yaml
Change Target: planning and running work after implementation has started
Direct Impact:
  - crates/core/src/flow.rs: Fact::Planned arm (reset task/redo/redoing; empty list → Quality, else Implement on task 0); Replan no longer clears the task state
  - crates/core/src/output.rs: a completed decompose names `paths` explicitly and may list none
  - crates/daemon/src/issues.rs: Daemon::prior_runs(); after_done routes only completed decompose to planned(); planned() first-plan guard and unit choice; commit() stages and commits only the Design Doc directory at DesignSync; file_step passes prior runs to Ctx
  - crates/daemon/src/handoff.rs: Ctx.prior_runs; work-plan input priorExecution; executor_scope with empty tasks and recorded documents; review_scope treats a round's first reviews as initial reviews
  - crates/daemon/src/history.rs: task metadata only for runs of the current plan's installation
  - factory/steps/work-plan.md, plan-review.md, decompose.md; plan-template.md
  - docs/design/factory-core-design.md
Indirect Impact:
  - Quality items with an empty task list receive the governing documents as scope
  - First designs commit only their Design Doc directory at DesignSync (other uncommitted or staged files are taken at the next commit point)
No Ripple Effect:
  - First plans: dispatch order, task files, units, trees and review scoping
  - Small-scale issues (no Design Doc): executor scope unchanged
  - IssueState / IssueRecord / state.json format
  - Owner-facing gates, approvals and the dashboard's rendering code
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| decompose output `{"status":"completed","paths":[…≥1]}` | also `{"status":"completed","paths":[]}`; a completed decompose without `paths` is refused | No | Decompose's own rule; every other document step keeps "names what it wrote" |
| work-plan inputs | plus `priorExecution` when the issue has an `implement` run | No | Entry absent for first plans |
| `Fact::Planned { tasks: [] }` → exception | → `quality` | No | Daemon turns a first-plan empty decompose into `Fact::Stuck`, keeping today's outcome |
| DesignSync commit: `git add -A`, `git commit` | `git add -A -- :(literal)<dir>`, `git commit -- :(literal)<dir>` (Design Doc directory); unscoped when retrying after a refusal's `quality` passed | No | Other commit points unchanged; entries staged outside `<dir>` stay staged for them |
| design output names the Design Doc by `path` or `paths` | a completed design names it by `path`, relative to the repository root with no `.`, `..` or root component | No | The step file and every existing sample already give a relative `path`; a refused output is rewritten by its author |

### Selected Design

**One signal, from the run records.** `Daemon::prior_runs(key)` reads the board archive (`store.archived_items()`, the same source as `history::items_of`). It returns the ended items of the issue's current run (items whose first launch started at or after the working record's `begun_at`, `docs/design/issue-record-lifetime-design.md`) whose step is `implement`, `test-review`, `quality`, `review-response`, `code-review` or `security-review`, oldest first, each as `PriorRun { step, item, status, out }`. The issue has *started implementation* when one of them is an `implement`, whatever its status. A plan written then is a *replacement plan*. This covers `redesign` and `replan` alike, includes an attempt that ended blocked or failed, and adds no persisted state. `IssueRecord.outputs` is not used for this, because it records only done items.

**Step definitions (judgment stays with the lead).**

- `factory/steps/work-plan.md`:
  - Add input `priorExecution`.
  - Add a section *Replacement plan*, which applies when `priorExecution` is present:
    - Read the current worktree (`git status` and `git diff origin/<base>`, which include uncommitted edits, and the files), the Design Doc as revised, and the runs in `priorExecution` that bear on whether each obligation is already satisfied. Each run's archived item names the task it ran; its output, when it exists, holds what it changed and the checks it ran with their results. For a run with no output, its archived item and the worktree are its record, and it supplies no verification result.
    - For each Design Doc obligation, find the earlier result that proves it, whichever run recorded it. A later run of the same step does not make an earlier result stale. A result still applies when the files it verified are unchanged in the worktree since it ran, and the revised design states the obligation and its check as before. Run the verification the design names only where no applicable result proves the obligation.
    - Write a task only for an obligation not yet satisfied. For a previously completed task that the revised design affects, write a task that holds only what changed: the code change, or only the verification when the code still holds but its required check changed.
    - List every obligation already satisfied under `Already Satisfied`, with its evidence: the files, and the run's output path or the command and its result.
    - Write no completed (`[x]`) task: every task in a replacement plan is work to run. A plan whose obligations are all satisfied has zero tasks.
  - Update Mode: "Update only pre-execution plans" becomes: update mode rewrites a plan under review (preserve unaffected state). After execution began, follow *Replacement plan*.
  - Self-validation: "Together the tasks cover the complete implementation scope" becomes "the tasks, and in a replacement plan the `Already Satisfied` entries, together cover…".
  - § 5 Compose and write the plan: the sentence "Preserve completed task state during an update unless the requested change invalidates it" is removed; Update Mode carries the rule for a plan under review, and *Replacement plan* the rule after execution began.
- `plan-template.md`: an `## Already Satisfied` section, used only in a replacement plan, with rows of `Design Doc section/AC → evidence (files; run output path or command and result)`. The Completion Criteria line "Every Design Doc obligation that is repository work is covered by at least one task" becomes "… is covered by a task, or in a replacement plan by an `Already Satisfied` entry", so a replacement plan with zero tasks can meet every criterion.
- `factory/steps/plan-review.md` § Work Plan checks (input `priorExecution`, as the author received it; a run with no output supplies no verification result):
  - An obligation counts as covered by a task, or in a replacement plan by an `Already Satisfied` entry whose evidence holds in the worktree.
  - Read the worktree and the cited evidence, consulting other runs when they could change whether a task is still needed.
  - Raise an issue for an entry whose evidence does not hold, for a task whose outcome the worktree and an applicable earlier result already prove, and for a task that redoes a completed task's unaffected work.
- `factory/steps/decompose.md`: a Work Plan with no tasks yields no task file, and its output is `{"status": "completed", "paths": []}`. `Already Satisfied` entries are not tasks.

**Flow.** In `item_ended` `Fact::Planned`, set `tasks`, `units`, `task = 0`, `redo.clear()` and `redoing = false`. Then `run(s, Step::Quality)` when `tasks` is empty, else `run(s, Step::Implement)`. The new list is dispatched directly, not through `next_task_or_redo`, which advances from a finished task. The `step_failed(Decompose)` branch for an empty list is removed from the flow. In `after_exception`, `Replan` no longer clears `tasks`, `redo`, `redoing` and `task` (it still redirects the author and runs `WorkPlan`); `Fact::Planned` resets them, as after a `Redesign`. Until then nothing reads them: the issue is in planning, not in `Implement` or `Quality`.

**Daemon.**

- `output.rs`:
  - For `Step::Decompose`, a completed output without a question must carry a `paths` array (it may be empty). `shape` checks the raw value for the key before deserializing, because `paths` defaults to `[]`. The error is "paths: a completed decompose lists its task files, [] for a plan with no task".
  - `check_document`'s "names what it wrote" rule does not apply to `decompose`. Every other document step keeps it.
- `issues.rs`:
  - `after_done`: `(Step::Decompose, Document(d))` goes to `planned()` only when `d.status == Completed` and `d.question.is_none()`. Otherwise the `Fact::Done` is returned unchanged, and `document_done` handles it (blocked → `step_failed`, question → `ask`).
  - `planned()`:
    - Empty `paths` and no `implement` in `prior_runs` → event `task-files-unreadable` with error "decompose wrote no task file for a first plan", then `Fact::Stuck { Decompose }`. This keeps AC-3.
    - `units`: `plan::review_units(&deps)` only when the scale is large and the issue has not started implementation. Otherwise `vec![]`.
    - Trees and `change` reset as today.
  - `commit()`: at `CommitPoint::DesignSync`, scope the whole commit to `<dir>`, the parent directory of `record.design_path()`. The Design Doc author may also update other Design Docs a sync conflict names, and those live in the same directory.
    - Stage with `git add -A -- <dir>`, so new files under `<dir>` are known to the index.
    - The nothing-to-commit check reads `git diff --cached --name-only -- <dir>`, so an entry staged elsewhere does not make an empty design commit.
    - Commit with `git commit -q -m <message> -- <dir>`. Entries already staged outside `<dir>` (an executor may have run `git add`) are left staged and uncommitted; the `Quality` commit point's `git add -A` and unscoped commit take them.
    - When `record.flow.refused` is `Some` (the commit is retried after the refusal's `quality` passed), the DesignSync commit is unscoped like every other point: `quality` has passed on the whole worktree, and its correction can lie outside `<dir>` (a hook that checks the whole repository). Scoping it would leave that correction out of HEAD while a pending round's rechecks and the push go on. A lead `redesign` or `replan` after the refusal's `quality` blocks clears `refused` in the flow (`after_exception`), so the refusal stands only while its own correction is under way.
    - When `record.design_path()` gives no path (the design output is unreadable, or an output accepted before `path` was required names only `paths`), nothing is staged or committed: event `design-unscoped`, then `Fact::DesignUnscoped`, on which the flow files `design` again so it names the Design Doc's path.
    - Every other commit point keeps `git add -A` and the unscoped commit.
  - `file_step`: pass `prior_runs(key)` into `Ctx` for `work-plan` filings.
- `handoff.rs`:
  - `Ctx` gains `prior_runs: &[PriorRun]`.
  - `Document::WorkPlan` entries gain `("priorExecution", …)` when one prior run is an `implement`. The text opens with "Implementation of this issue began under an earlier Work Plan; the worktree holds its work, committed or not. Earlier runs, oldest first:". One line per run follows: `<step> <status>: item <archived item path>, output <out path>`.
  - The `plan-review` (WorkPlan) entries carry the same `priorExecution`, so the reviewer can check `Already Satisfied` evidence and redundant tasks against the earlier runs; `file_step` reads `prior_runs(key)` for `plan-review` filings too.
  - `executor_scope` with empty tasks: when a Design Doc is recorded, return `governing_sources = governing_documents(record, issue)`. Otherwise keep the small-scale `direct_scope` and issue entries.
  - `review_scope`: a `code-review` or `security-review` is an initial review when `IssueState::first_review(step)` holds: the round's full review (`round.number <= 1`; `start_round` opens every round at 1, rechecks are 2 and later) and not the carried reconciliation (`round.reconciling`) that comes first when round reviews owe one, as a test review's first run already is: no `prior_feedback`, `previous_review` or `change_to_review`. The filing's round is the issue-wide count and does not decide it. The carried reconciliation receives `prior_feedback` from the existing path. Its key (`code-review/1`, `security-review`) can still hold an earlier round's output and the receiver's dispositions, for example when the lead redesigned after a blocked `quality` during that round's correction; those stay in `outputs` and the run record. Rechecks of the new round read the new round's own outputs (AC-5).
- `history.rs`:
  - From `records::fact_events`, take the time `T` of the latest `Planned` fact of the launch's run: at or after that run's `begun_at`, with an event `sprint` not later than the run's sprint (`docs/design/issue-record-lifetime-design.md`, `launch_context`).
  - The *installing decompose* is the run's last decompose item whose launch started before `T`.
  - In `detail`, `d.tasks` (decompose) is set only for that item's rows. `d.task` (implement) is set only for a launch that started after `T`. Its number and count come from the installed list (`flow.tasks` of the run's record), which does not change until the next `Planned` (neither `Redesign` nor `Replan` clears it).
  - `d.task.name` (`heading_of`, read from the live file) is set only while the run is the working record and no decompose item of the issue has a launch that started after the installing decompose's launch. A later decompose, pending or refused, may have rewritten the ordinal file at that path, so the name can no longer be established from it and is omitted rather than shown wrong. Number and count stay.
  - With no `Planned` fact for the issue, rows are shown as today.

**Added design surface**

- **Addition**: `prior_runs` (read from the archive) and the `priorExecution` input on `work-plan`
  - **Current evidence**: the issue: "the lead should plan from the current worktree and existing verification results". `outputs` keeps one done result per step, so an older still-valid result and blocked attempts are invisible (I002, I003). `mode=update` is also sent for pre-execution corrections (`handoff.rs` `Ctx::mode`), so it cannot tell the lead that execution began.
  - **Lower-surface insufficiency**: Deriving the signal from `outputs` misclassifies a plan after a blocked first attempt as a first plan. Pointing the lead at `outputs` hides per-task results that a later run of the same step overwrote.
  - **Subtraction result**: FR1 and AC-3/AC-4 become unmet. The lead cannot tell a replacement from a plan-review correction or find a prior result, and a valid empty plan after a blocked attempt goes to exception.
- **Addition**: `Already Satisfied` plan section
  - **Current evidence**: plan-review's coverage check would flag every satisfied obligation as missing. The plan-review rule asks for evidence it can check.
  - **Lower-surface insufficiency**: `[x]` tasks reach decompose and run (GH-9).
  - **Subtraction result**: FR2 fails (completed tasks are re-run), or the review rejects every replacement plan.
- **Addition**: decompose's explicit-`paths` rule
  - **Current evidence**: `paths` defaults to `[]`, so an omitted field would read as "no task left" once empty lists route to quality (I005).
  - **Lower-surface insufficiency**: Keeping the shared non-empty rule refuses the zero-task result FR3 needs.
  - **Subtraction result**: A malformed decompose skips all remaining work (FR2/FR3 boundary).
- **Addition**: DesignSync staging limited to the Design Doc directory
  - **Current evidence**: PRD AC-020; `commit()` stages the whole worktree, which during a replacement holds unverified implementation (I004).
  - **Lower-surface insufficiency**: Committing the edits later is impossible once `git add -A` takes them at DesignSync. Keeping them out of the worktree would hide them from the lead, who must plan from them.
  - **Subtraction result**: The commit contract is broken on every redesign during implementation.
- **Addition**: history's installation check
  - **Current evidence**: the owner's "run record only" answer, given on the stated basis that earlier runs show no task name rather than a wrong one (I007).
  - **Lower-surface insufficiency**: Today's path match against reused task paths and the live task count give wrong names and counts. Treating any later decompose launch as a replacement would also drop number and count, which stay valid after a failed retry; only the name, read from a file the retry may have rewritten, is dropped. Keeping each run's own name would need a per-launch copy of the heading, new persisted state the owner's answer did not ask for.
  - **Subtraction result**: FR5 fails.

### Data Contracts

#### decompose output

```yaml
Contract: decompose output (StepOutput::Document)
Input: the Work Plan path
Output:
  Type: {"status":"completed","paths":[<task file>...]}; `paths` required for a completed decompose, may be []
  Guarantees: one path per Work Plan task; [] only for a plan with zero tasks
  On Error:
    - completed without `paths` → invalid output (as for any refused output)
    - blocked → exception for decompose (flow document_done)
    - [] for an issue with no implement run → Fact::Stuck {Decompose} (daemon)
```

#### work-plan input `priorExecution`

```yaml
Contract: work-plan and plan-review item input entry
Input: Daemon::prior_runs(key) (board archive)
Output:
  Type: text; present only when an implement item of the issue has ended
  Guarantees: one line per ended implement, test-review, quality, review-response, code-review, security-review item, oldest first, with status, archived item path and output path
Invariants:
  - absent for every plan written before the first implement item ended
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `paths` | decompose output JSON → daemon `planned()` | preserved | JSON array of strings, may be `[]`, required when completed | `shape` checks presence for `decompose`; `DocumentOutput.paths` | Only completed, question-free outputs reach `planned()`. Empty + no implement run → Stuck |
| `status` | decompose output JSON → `after_done` | preserved | `"completed"` / `"blocked"` | `DocumentStatus` | Blocked stays a `Fact::Done` for `document_done` |
| `priorExecution` | archive → daemon → work-plan item body | new | Item input entry text (as for other text entries) | read by the lead per `work-plan.md` | — |

### State Transitions and Invariants

```yaml
State Transitions:
  running(Decompose) → Planned{tasks≥1} → running(Implement) on task 0; redo=[], redoing=false
  running(Decompose) → Planned{tasks=0} → running(Quality)
  running(Decompose) → Stuck{Decompose} (daemon: [] and no implement run) → Exception
  running(Decompose) → Done{blocked document} → Exception (unchanged document_done)
  DesignSync clear → commit(Design Doc directory only; whole worktree when retried after a refusal's quality) → then, as e201c3d after_commit orders it:
    correction == Round (the round's Design Doc correction, also after a Redesign that kept it) → recheck_round (unchanged; no WorkPlan)
    otherwise (first design, or a Redesign from a blocked build step, which cleared correction) → (approvals) awaiting-approval → TestDesign → WorkPlan → … → Planned (replacement plan when an implement item has ended)
  DesignSync commit refused → Quality (fix) → pass → commit (whole worktree) → the same continuation
System Invariants:
  - After Planned, task, redo and redoing refer only to the new task list
  - Units > 1 only for a large first plan
  - Implementation edits are committed only at a point a passing quality run precedes: the Quality commit point, later points, or a DesignSync commit retried after its refusal's quality passed
  - A pending round's Design Doc correction resumes the round; WorkPlan follows a DesignSync commit only when correction is None
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Business logic | First-plan decompose wrote no task file | `planned()`: empty paths, no implement run | `Fact::Stuck` → exception (as today), event logged | Lead takes it, as today |
| Invalid output | Completed decompose without `paths` | `StepOutput::parse` | Refused output, handled like any invalid output | Agent corrects or exception |
| Business logic | Blocked decompose during a replacement | `after_done` passes `Fact::Done` through | `document_done` → `step_failed` → exception | Lead takes it |
| Commit refused | A hook refuses the scoped DesignSync commit and `quality` corrects a file outside the Design Doc directory | `Fact::CommitFailed { DesignSync }` (existing) | `quality` → pass → whole-worktree commit → the same continuation | None; the fix is in HEAD before rechecks or push |
| Business logic | Replacement plan omitted needed work | plan-review check, then code-review against the Design Doc | needs_revision / review round | Corrected before merge |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice. Each behavior below is observable through the issue-flow integration harness on its own.
**Selection Reason**: The empty-plan route and the replacement execution share the same flow/daemon change. The step texts are independent of the code.

### Technical Dependencies and Implementation Order

1. **Flow and daemon route (AC-1, AC-2, AC-3, AC-6, AC-9, AC-10)**: `prior_runs()`, `output.rs` decompose rule, `after_done` status gate, `planned()` guard, `Fact::Planned` arm, `executor_scope`, `commit()` DesignSync staging.
   - Technical Reason: this is the riskiest premise, that a redesign after a blocked attempt reaches quality and then the round with no implement, and with the implementation still uncommitted at the design commit. Everything else assumes it.
   - Prerequisites: none. The issue branch was fast-forwarded to `origin/main` e201c3d in this design step.
2. **Review scope (AC-5)**: unit choice in `planned()`; `review_scope`'s initial review for a round's first reviews. Depends on 1.
3. **Work-plan input and step definitions (AC-4, AC-8)**: `Ctx.prior_runs`, `priorExecution`, `work-plan.md`, `plan-review.md`, `decompose.md`, `plan-template.md`. Depends on 1 (`prior_runs`).
4. **History (AC-7)**: `history.rs`. Independent of 2–3. `docs/design/factory-core-design.md` was updated with this design (AC-020, the `decompose` and `quality` rows, § The review round, § Commits, § Issue states); the implementation keeps the code in agreement with it.

### Migration Strategy

No data migration. An issue already mid-flight that has an ended `implement` item in the archive gets the replacement behavior on its next plan. First plans are unchanged.

## Security Considerations

- **Authentication & Authorization**: N/A. No new entry point.
- **Input Validation**: Decompose output paths are still each validated (`every("paths", …)`) and read as worktree files by `planned()`. Only the non-empty rule changes, and only for `decompose`, which now must name `paths` explicitly. The DesignSync pathspec comes from the recorded design output, which `check_document` already validated as a non-empty path.
- **Sensitive Data Handling**: N/A. `priorExecution` carries state-directory paths of items and outputs already given to agents.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Agent CLIs | Yes (scripted agents in `crates/cli/tests/support`) | Existing harness: outputs, worktree edits, item statuses and exception actions are scripted |
| Git worktree, state store, flow | No | The behavior under test is their interaction |

### Data Layer Testing Strategy

N/A. No database. The persisted state format is unchanged.

### Integration Verification Points

- Large issue, redesign after a done task and a blocked task, replacement with two independent tasks (AC-1, AC-4, AC-5, AC-9, AC-10)
- Medium issue whose DesignSync commit a hook refuses until `quality` writes a file at the repository root (AC-9 retry)
- A round's Design Doc correction, its design sync blocked and redirected with `Redesign` (AC-10, round side; flow unit test)
- Medium issue, redesign after a blocked first attempt, empty replacement → quality → commit → one review (AC-2, AC-4, AC-6)
- First plan with `paths: []`, blocked decompose and completed decompose without `paths` (AC-3)

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: After implementation has started, the items the daemon files after a decompose are exactly the replacement plan's tasks from its first, or `quality` when there are none. The design commit holds no implementation. The review covers the whole change. First plans file exactly what they file today.
- **Verification method**:
  - Integration tests in `crates/cli/tests/issue_flow_int.rs`:
    - (a) Large issue whose first plan has two independent task files (two review units). Task 1's `implement` edits `src/before_a` and is done, and its `test-review` passes. Task 2's `implement` edits `src/before_b`, also creates `src/staged_e` and stages it with `git add`, and ends its item `blocked` → `exception` with `{"action":"redesign"}` → design … DesignSync → work-plan → plan-review → `decompose` writing two independent task files that each edit one new file (`src/after_c`, `src/after_d`). Assert:
      - The `DesignSync` commit's files are only under `docs/design/`. At that point `src/before_*` are still uncommitted, and `src/staged_e` is still staged and uncommitted.
      - The work-plan item's `priorExecution` lists task 1's `implement` (done), its `test-review` and task 2's `implement` (blocked), each with an output path. The first plan's work-plan carries none.
      - After the decompose, implement items are exactly the two new task files, the first in dependency order first.
      - Quality → one `code-review` with "the change from origin/<base>" (no unit split), and `git diff origin/<base>..HEAD --name-only` at that review lists `src/before_a`, `src/before_b`, `src/staged_e`, `src/after_c` and `src/after_d`. The quality commit holds the `src/` files, `src/staged_e` included.
    - (b) Medium issue whose only first-plan `implement` edits a file and ends `blocked` → `redesign` → `decompose` `{"status":"completed","paths":[]}`. Assert `priorExecution` is present, `quality` is filed with no implement after the decompose, its `governing_sources` names the Design Doc, and the round starts after the quality commit.
    - (c) First plan: `decompose` with `paths: []` → exception for decompose. During a replacement: a blocked decompose → exception for decompose, not quality.
    - (d) Medium issue with `refusing_hook(&env, "pre-commit")` and a script whose `quality` writes `lint-fixed` at the repository root. Its first commit is the DesignSync commit, which the hook refuses. Assert: `quality` receives the hook's output; the commit made after it holds both the Design Doc and `lint-fixed`; `test-design` follows.
    - In (a), the DesignSync commit after the `redesign` is followed by `test-design` and `work-plan` (AC-10, build side).
  - Flow unit tests in `flow.rs` for AC-10, round side: a state with `correction = Some(Round)` whose design sync is blocked → exception `redesign` → design → its checks clear → commit → the round's rechecks are filed and no `work-plan`. (The existing GH-52 tests for `ReturnToRound` cover the plain case.)
  - Flow unit tests in `flow.rs`:
    - `Planned` with one task → `Implement`, `task == 0`. With three tasks → `Implement`, `task == 0`. With zero tasks → `Quality`.
    - `Planned` after a state with `redo=[2], redoing=true` → implement task 0, with `redo` empty and `redoing == false`.
    - `replan` from an exception with an installed list of two tasks → `work-plan`, with `tasks` still that list; the following `Planned` replaces it.
  - `handoff.rs` unit test (AC-5): a record whose `code-review/1` output has findings and whose `review-response` output disposes them. A `code-review` unit 1 filed for the round's full review (`first_review`: `round.number` 1, not reconciling) gets no `prior_feedback`, `previous_review` or `change_to_review`; the same filing in the round's recheck (`round.number` 2), or in a carried reconciliation (`round.reconciling`), gets `prior_feedback` with those dispositions.
  - `output.rs` unit tests: `{"status":"completed","paths":[]}` is accepted for `decompose`; `{"status":"completed"}` is refused for `decompose`; an empty-paths completed output is refused for `work-plan`.
  - History unit tests (`launch_rows_of` pattern), with fact events:
    - Plan installed at T, an implement launched before T and one after T: only the later one has its task.
    - A decompose that failed (no `Planned`) after T, and one pending: neither shows a task count, and the installing decompose keeps its count and its implement rows keep their task number and count.
    - Plan installed at T, an implement of task 1 launched after T, then a later decompose launch (one case refused, one pending) rewrites task 1's file with a different heading: the implement row shows task 1 of N and no name, never the new heading. Without the later decompose launch, the row shows its own heading.
    - No `Planned` fact: rows as today.
  - Instruction walkthrough, for the person who reviews instruction changes: an issue with earlier tasks A and B. A's `test-review` passed. B's later `implement` and `quality` overwrote the latest pointers without rerunning A's check. The redesign changes only B's required check. Reading `work-plan.md` and `plan-review.md` must lead to a plan that lists A under `Already Satisfied`, citing A's `test-review` output from `priorExecution`, with one task holding only B's changed verification. plan-review must reject a plan that re-implements A or B.
- **Verification timing**: (a) first, as the early verification.

### Early Verification Point

- **First verification target**: integration test (a), up to the DesignSync commit and the first implement after the replacement decompose.
- **Success criteria**: the design commit holds only `docs/design/` files, with the already-staged `src/staged_e` still staged, the blocked attempt makes the next plan a replacement (`priorExecution` present), and the first new task file is filed first with no implement of the previous plan.
- **Failure response**: If the scoped commit cannot keep the edits out, staged ones included (for example the design path is not under the worktree), or the archive does not hold the blocked item, return to this design's Selected Design § Daemon before building steps 2–4.

### Output Comparison

- **Comparison input**: the existing integration tests for first plans (`a_large_issue_has_its_prd_approved_and_its_change_reviewed_by_unit`, `assert_each_unit_reviews_its_tasks`, planned-task tests) and the existing design-commit assertions.
- **Expected output fields**: filed items' order, task files, unit `implementationFiles`, commit contents.
- **Diff method**: existing assertions pass unchanged.
- **Transformation pipeline coverage**: `task_files` → unit files is unchanged for first plans. For replacement plans the unit path is not taken (whole change).

## Design Boundaries

- **Intentional limitations**:
  - The previous plan's text and task files are not kept (owner: "run record only"). An earlier run's archived item names a task file path whose content may since have been replaced. After a later decompose launch, current-plan implement rows lose their task name until the next installation.
  - Review of a large replacement plan is not split into units. Unit task indexes cannot describe pre-replacement work, and the whole-change review is the existing path that covers it.
  - A DesignSync commit retried after a refusal commits whatever the worktree holds once `quality` passed, including a blocked attempt's edits during a redesign. Those edits have passed the repository's checks; the replacement plan and the whole-change review still judge them against the revised design.
  - Small-scale issues (no plan) are untouched.
- **Existing extension points used**: `governing_documents` (current consumer: `code_review`, `FixCi`/`MergeBase` entries); `Fact::Stuck { Decompose }` (current consumer: unreadable task files); `document_done` blocked/question handling; the board archive and `fact_events` (current consumers: `history.rs`).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A broken replacement decompose returns `paths: []` for a plan that has tasks, and the remaining work is skipped | Medium | Low | Quality and the review round check the change against the Design Doc and Work Plan; code-review's findings send the work back |
| The lead's `Already Satisfied` evidence is wrong or cites a stale result | Medium | Low | plan-review verifies each entry in the worktree; the review round covers the whole change |
| An executor's pending edit to a file under the Design Doc directory is committed at DesignSync | Low | Low | Only documentation is affected, and it is committed as the design author's own documents are: at DesignSync, after the design checks that read the directory as the worktree holds it, under the repository's commit hooks. The lead still sees it in `git diff origin/<base>`; quality runs before push, and the review covers the whole change |

## References

- Issue: `state/sources/issues/GH-41.md`
- Owner's answer: `state/sources/answers/GH-41-spec-29.md`
- Requirements: `state/outputs/20261128-203930-requirements-GH-41.json`
- Codebase analysis: `state/outputs/20261128-204048-codebase-analysis-GH-41.json`
- Review findings judged: `state/sources/handoffs/20261128-210005-design-GH-41-correction_findings.json` (I001–I007, all applied); `state/sources/handoffs/20261128-210759-design-GH-41-correction_findings.json` (I004, I007 returns, applied); `state/sources/handoffs/20261128-211252-design-GH-41-correction_findings.json` (Conflict-001–004, all applied); work-plan review `state/sources/handoffs/20261128-212257-work-plan-GH-41-correction_findings.json` (I001, I002, I005 applied here; I003 declined; I004 in the test skeleton)
- `docs/design/correction-under-way-design.md` (AC4, State Transitions)
- `git-commit(1)` § `--only`, § `<pathspec>`
- `docs/prd/issue-design-and-implementation-prd.md` (AC-020); `docs/design/factory-core-design.md` (AC-020, AC-021, § The review round)
