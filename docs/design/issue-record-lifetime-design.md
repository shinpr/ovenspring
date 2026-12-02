# Issue Record Lifetime Design Document

## Overview

The factory's working record of an issue (`issues/<key>.json`) now lasts only while the factory works on the issue. The release that already runs once an issue's work ends, merged or dropped, moves the record out of `issues/` and into the history of the sprint the issue was in (`history/<sprint>/<key>.json`). The issue's snapshot as that run selected it (`sources/issues/<key>.md`) goes before the record says the work ended, so no proposal written after that reads the earlier run's content. Once the record has left `issues/`, intake no longer counts the issue, so an issue the tracker reports open after its work ended, including one the owner reopened, is a candidate like any other open issue, judged and published from its current content. The dashboard, the sprint flow and the facts step read ended issues from the sprint's history. One sprint's history therefore keeps what that sprint did with an issue, even when a later sprint works on the same issue again.

Because one key can now have several runs, everything that used to find an issue's work by key alone is tied to a run. Launches, events and decisions carry the sprint they happened in. The record carries when its run began (`begun_at`). A live action (cancel, Slack Preview, a reply in the thread of a factory message) names the run it was offered for and reaches only that run while it is the working record. A key is begun again only once its earlier run's release has finished and none of the files a run reads by path is left, and only from a snapshot intake wrote after that run. A planned key whose earlier run ended before the sprint began, with no such snapshot, begins nothing and is filed in the new sprint as it ended.

## Background and Context

### Prerequisite ADRs

- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: runtime state lives in the per-repository state directory. The sprint history (`history/`) is one more directory in that layout. It takes over the kept prototype copy that `prototypes/` holds today.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the daemon carries out the effects of a transition. The move into history is part of the daemon's release step, so no agent gains a permission. `history/` is not among the directories agents may write (`crates/daemon/src/lib.rs:803`).

### Requirement Convergence

- **Outcome**: N/A, covered by PRDs `docs/prd/issue-intake-filter-prd.md` (AC-074, Success Criterion 6) and `docs/prd/dashboard-progress-prd.md` (AC-079).
- **Non-Goals**: N/A, covered by PRD `docs/prd/oven-spring-product-wide-prd.md` (Future / Out of Scope: "Migrating, or staying compatible with, state written by earlier versions").
- **Left open by the owner**: None. The owner approved the PRD with no message (`sources/answers/GH-81-prd-46.md`).
- **Owner's authorization for a factory file**: asked whether this issue's work may change the facts step's Inputs (`factory/steps/facts.md`) so that it reads ended issues' records from the sprint's history, the owner answered: "Yes, go ahead with the change. But the proposed wording is wrong, so leave it out of the design doc." (`sources/answers/GH-81-spec-47.md`). The design therefore authorizes the change and states only what the step must make the agent read (Selected Design §8). It gives no wording.

The issue's own words bind the shape: "What the factory keeps locally about an issue lasts only while the factory works on it. Whether an open issue is taken in follows the tracker." "The dashboard still shows what ended sprints and their issues did." "State written by earlier versions needs no migration and no compatibility."

### Standards and Assumptions

#### Applicable Standards
- [x] Rust workspace checks: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`, `cargo test --workspace` `[explicit]`. Source: `lefthook.yml`.
- [x] Dashboard checks (Biome, TypeScript, Vitest) and regenerated ts-rs types `[explicit]`. Source: `lefthook.yml`; `dashboard/src/api/types.gen.ts`.
- [x] The daemon is the only writer of state records, and a record whose key does not match its file name is corrupt `[implicit]`. Evidence: `crates/daemon/src/records.rs:281-294`. Confirmed: Yes.
- [x] A release that cannot finish returns early and stays due on the record for a later pass `[implicit]`. Evidence: `crates/daemon/src/issues.rs:1439-1516`. Confirmed: Yes.
- [x] Every issue on the board has `record.sprint` set: `start_sprint_issues` is the only caller of `begin_issue` `[implicit]`. Evidence: `crates/daemon/src/sprint.rs:405-447`. Confirmed: Yes. Today it sets the sprint in a save after `begin_issue`, which has already logged `issue-begun`. With this design, `begin_issue` takes the sprint and `IssueRecord::new` sets it, so the record has its sprint from its first save (Selected Design §11).
- [x] `DecisionRecord.sprint` is set today only on decisions about no issue, and two readers depend on that: `resume_sprint` supersedes the open Spec, Recovery and Stopped decisions whose `sprint` is the resumed sprint (`crates/daemon/src/sprint.rs:270-279`), and `file_sprint_step` gives an agent the answers of the decisions whose `sprint` is the current sprint (`crates/daemon/src/sprint.rs:140-147`) `[implicit]`. The other readers filter by `issue` or by the sprint-only kind `Review` (`owner.rs:1051`, `sprint.rs:577, 766`). Confirmed: Yes.
- [x] An ended issue's failure in `settle` is not stopped: `flow.rs` takes `Fact::Stopped` only for an unfinished stage, and `apply_with` clears `stopped` when the flow has nothing to resume. An `Err` from the release repeats an `operation-failed` event on every pass with no stop for the owner (`docs/design/issue-cleanup-design.md` § Failure visibility; `crates/daemon/src/stops.rs:85-150`) `[implicit]`. Confirmed: Yes.

#### Assumed Behaviors
- [x] Nothing reads an issue's working record after `release_issue` finishes. The ending's actions (`close_on_tracker`, `notify_dependents`, `close_pull`) and the fact event run inside `apply_with`, before `release_owed`. Evidence: `crates/daemon/src/issues.rs:391-440`, `1439-1516`; tick order in `crates/daemon/src/lib.rs:585-640`. Design effect: if false, the move would have to wait for that reader. Confirmed: Yes.
- [x] Nothing reads an issue's snapshot (`sources/issues/<key>.md`) once its work has ended. Its readers are intake (`intake.rs:341-410, 467`, `forget_closed_sources`), `start_sprint_issues` for the title and URL of a key being begun (`sprint.rs:420`), the path named in an issue item's refs (`issues.rs:694-698`; no item is filed after the ending save, and `end_work` archives open ones), the overview's open count (`overview.rs:420-427`) and the sprint-plan step (`factory/steps/sprint-plan.md:12`). The views of past work (`history.rs`, `download.rs`, `events.rs`), `corrections.rs` and `factory/steps/facts.md` do not read it. Design effect: if a reader of an ended run needed it, the run's content would have to be retired another way. Confirmed: Yes.
- [x] Code paths that look up a missing issue record already treat it as "nothing to do": `consume_finished` (`issues.rs:918`), `apply_with` (`issues.rs:401`), `launch` settle (`lib.rs:663`), `bring_in_pushed` (`lib.rs:717`), `stop_issue`/`resume_issue` (`stops.rs:213, 238`), owner `ended` (`owner.rs:28-30`). Design effect: a late item or event for an issue whose record has moved is ignored, as one for an ended issue is today. Confirmed: Yes.
- [x] Sprint ids sort in time order (`%Y%m%d-%H%M%S`, `crates/daemon/src/sprint.rs:780`), and a sprint that put an issue on the board has started, so it is either the current sprint (`sprint.json`) or an ended one (`sprints/<id>.json`). Design effect: every history entry's sprint is found by listing those two sources, so no directory listing API is added. Confirmed: Yes.

#### Quality Assurance Mechanisms
- [x] cargo fmt / clippy `-D warnings` / cargo test — Enforces: format, lint, behavior — Config: `lefthook.yml` — Covers: project-wide — Status: `adopted`
- [x] ts-rs generated types checked against `dashboard/src/api/types.gen.ts` — Enforces: API types match the dashboard — Config: `crates/server/src/types.rs` — Covers: `EndedSprint`, `IssueDetail`, `SprintIssue` — Status: `adopted`
- [x] Dashboard Biome, `tsc`, Vitest and stories — Enforces: dashboard correctness — Config: `lefthook.yml`, `dashboard/package.json` — Covers: `dashboard/src/app/sprints`, `dashboard/src/app/issue`, `dashboard/src/api/client.ts` — Status: `adopted`

### Problem to Solve

The issue record does two jobs at once: it is the working state of an issue the factory is handling, and it is the only local history of an issue that has ended. Because the record is never removed, intake still counts an ended issue as one the factory is handling. When the owner reopens a dropped issue, the factory never takes it in again, and nothing shows that the reopen had no effect.

### Current Challenges

- `Daemon::selected` (`crates/daemon/src/intake.rs:596-602`) is true for any key with a record, whatever its stage.
- `begin_issue` (`issues.rs:369-381`) returns early when a record exists. A re-proposed issue would never start: `start_sprint_issues` would relabel the ended record with the new sprint, and it would count as settled at once.
- The history views, sprint settlement, same-sprint dependencies and two agent steps find ended issues only through `issues/`. They identify an issue by its key alone, and they tie issue launches to a sprint only through `record.sprint`, because issue launches are logged with `sprint: null`.

### Requirements

#### Functional Requirements

- The working record is gone once the issue's work ends, merged or dropped (AC-074).
- An issue whose work ended is a candidate whenever the tracker reports it open once its working record is gone, under the same rules as any other open issue (no person holds it, AC-080; the tree rule takes it in, AC-088), whether it was reopened or never closed (AC-074, SC-6). No proposal reads the content the earlier run selected (AC-015, AC-072, AC-074).
- The dashboard still shows past work: each ended sprint's issues with their titles and outcomes, its launches and cost; event issue titles and links; the sprint and issue downloads; the ended issue's page. A sprint that worked on an issue later worked again still shows what it did with that issue (AC-079).
- The issue's committed work stays (AC-074, AC-067). A dropped issue's branch is kept, and so is a merged issue's branch when the merge did not hold its tip or could not be read (`docs/design/issue-cleanup-design.md` § Issue ending). A later run takes the work up from a kept branch, and starts from the base when no branch was kept.
- A later run of a key is a run of its own (AC-074, AC-079). It gets a first plan's checks until its own implementation starts. Its decisions and live actions do not reach an earlier run's page, and an earlier run's controls do not reach it.

#### Non-Functional Requirements

- **Consistency of the move**: a crash at any point leaves either the working record (the release is still due) or the history entry, and never loses both. Source: AC-079 (history must stay). Selected level: write the history entry, then remove the working record; the release is safe to repeat.

## Acceptance Criteria (AC) - EARS Format

### Record lifetime and candidacy (AC-074, SC-6)

- [ ] **When** an issue's work ends, merged or dropped, and its release runs to the end, the system shall have no `issues/<key>.json` and shall have `history/<sprint>/<key>.json` holding the record as it ended
- [ ] **If** the release returns early (a recovery procedure is under way, a preview start holds the lock, or GitHub is out of reach), **then** the working record shall stay in `issues/` with the release still due, and a later pass shall move it
- [ ] **When** an issue's work ends, merged or dropped, the system shall remove its snapshot `sources/issues/<key>.md` before it saves the record in the ended stage, so no record that says Merged or Dropped has its run's content, whether or not the release finishes on that pass. **If** the removal fails, **then** the record shall keep its previous stage, and the ending shall be applied on the first pass after the file can be removed. A merge of a held issue leaves it Held until then. A requirements `close` or an exception `drop` runs its step again. An owner's cancel is applied again while the record keeps their words. The second failure in a row stops an issue whose stage can stop
- [ ] **When** the tracker reports open an issue whose work ended and whose working record has left `issues/`, whether reopened or never closed, the system shall handle it as any other open issue under the intake rules (`docs/design/issue-filter-design.md` § Intake): it is a candidate when no person holds it (AC-080) and the tree rule takes it in (AC-088, `docs/design/issue-tree-intake-design.md`). As a candidate, its snapshot is written from the current tracker content and published when the filter admits it, when no filter is configured, or while its judgment is provisional. A verdict whose input is unchanged is reused, and a dropping verdict removes the snapshot and logs `filter-dropped`. This holds whether or not the sprint it ended in is still running
- [ ] **When** an issue merged and closed in a sprint is later reported open again with a filter configured, no person holds it (AC-080) and the tree rule takes it in (AC-088), the filter command shall run on it, and on an admitting verdict its snapshot shall be published and the next `tracker-issues` event shall list its key
- [ ] **While** a key has a working record, or is in the current sprint's plan with no record of the current sprint (neither a working record of that sprint nor a history entry of it), the system shall treat it as selected (no snapshot write, no filter run). A closed issue keeps its snapshot while its working record has not finished or while it is proposed with no record of the current sprint, as today
- [ ] **When** a proposal begins (the sprint enters Proposing) while an issue whose work ended is reported open with changed content and its verdict is still pending, whether its release has finished or is still due, the planner shall find no snapshot of the key under `sources/issues/`, so no proposal of that sprint includes the earlier run's content. Once its record has left `issues/`, the key is judged on its current content, during the proposal included, and its snapshot is published once proposing ends, as for an issue opened during a proposal
- [ ] **When** an approved proposal includes an issue whose work ended in an earlier sprint and whose snapshot intake wrote after that run's release, the system shall begin a new working record for it in the new sprint from that snapshot, starting from the kept branch when one exists. **While** the earlier run's release is still due, the earlier record shall keep its sprint, and its history entry shall be written under that sprint
- [ ] **When** an approved proposal includes a key that has no working record and no snapshot under `sources/issues/` and has a history entry (a held run the plan carried forward that the owner merged or canceled before approval, whether during the planner's run or after `PlanDone`, or an ended run brought back while its release was still due), the system shall begin no run for it, write no snapshot, and write its latest history entry, relabeled with the new sprint, under `history/<new sprint>/`, so the new sprint lists it with its earlier outcome and settles. This holds when the tracker reports the issue open with changed content that the filter would drop
- [ ] **When** sprint issues are put on the board again while an issue of this sprint has already ended and been moved to history, the system shall not begin it again
- [ ] **When** an issue's release runs, the system shall remove its Work Plan (`plans/<key>.md`), its task files (`plans/tasks/<key>-task-*.md`) and its pull request comment sources (`sources/comments/<key>-*.md`). **If** a removal fails, **then** the system shall record one `cleanup-error` naming the issue and the path, and the release shall still move the record to history
- [ ] **When** a key is about to be begun and any of those files of the key is still present, the system shall remove them before creating the working record. **If** a removal fails, **then** the key shall not be begun on that pass; the failure shall be settled as an operation of the sprint, so a second failure in a row stops the sprint for the owner, and the key is begun on the first pass after the files are removable
- [ ] **When** a later run of a key writes its first Work Plan, the system shall treat it as a first plan (an empty `decompose` is stuck, and a large change gets its review units, with no `priorExecution`), even when an earlier run's `implement` ended, done or failed
- [ ] The facts step (`factory/steps/facts.md`) shall direct the agent to the sprint's issues' records where they are after this change: in `history/<sprint id>/` for an issue whose work ended in the sprint or that was carried out of it, and under `issues/` for one still worked on or held. The owner authorized this change and left its wording out of this design (Requirement Convergence). `factory/steps/sprint-plan.md` and the sprint-plan item's refs are unchanged

### Sprint flow (existing behavior through history)

- [ ] **When** every planned issue of the running sprint has ended or is held, the system shall settle the sprint (`IssuesSettled`), whether or not ended issues have been moved to history
- [ ] **When** an issue merges and its record moves to history, a queued issue of the same sprint that depends on it shall start

### Past work on the dashboard (AC-079)

- [ ] **When** the owner opens Sprints, each ended sprint shall list its issues with key, title and outcome (merged, closed, dropped, canceled, held), each linking to that issue's page for that sprint, plus the sprint's launches and cost
- [ ] **When** an issue held for a sprint's review is carried into a later sprint, the earlier sprint shall still list it as held
- [ ] **When** an issue dropped in sprint A is worked again in sprint B, sprint A shall list it as dropped with sprint A's launches and cost, and sprint B shall list it with sprint B's outcome, launches and cost
- [ ] **When** the owner opens `/issues/{key}?sprint={id}`, the page shall show that sprint's run of the issue: its title, outcome, path, requirements (outcome, non-goals, scale evidence), findings, prototype, launches and cost, all from that sprint's launches. **When** no sprint is given, the page shall show the working record when there is one, else the latest sprint's run
- [ ] **While** sprint B works on a key that sprint A worked on before, A's page and the Activity rows and drawer of A's launches shall show A's requirements, findings and task context, and a pending decision shall appear only on B's page. A task number and count shall come from A's own latest installation and A's task list, so a launch of A shows none from B, and a launch of A before A's latest installation shows none, as `docs/design/replacement-work-plan-design.md` AC-7 states. A task's name shall be shown only while the run is the working record and its file still holds what the installation wrote (AC-7); a run that ended shows no task names, since its task files are removed at release
- [ ] **When** a page shows a history entry (a run that ended, or a held run's copy in the sprint it was carried out of), the page shall offer no cancel. **When** the owner submits a cancel from a page loaded for one run of a key after that run ended or another run of the key began, the system shall refuse it with "<key> has already ended" and leave the current run unchanged, also when the request was accepted before the other run began and taken up after it. **When** the owner presses a Slack Preview button posted before the key's working record began, the reply shall say "<key> has ended, so there is nothing to preview", and no app shall start
- [ ] **When** a run's page advertises a prototype, `/issues/{key}/prototype?sprint={id}` shall serve that run's copy, including the first copy kept in a sprint's new history directory and a held run's copy kept at carry-over
- [ ] The events page shall name every issue that has a working record or a history entry by its title in the issue filter, and shall link those issues' events to the issue's page
- [ ] **When** the owner downloads a sprint's records, the download shall include the launches, events, decisions and approvals of that sprint, and none of another sprint's run of the same key. Its `issue-begun` events and the `cleanup-error` events of its issues' releases, an off-the-loop deletion failure included, shall be in it. **When** the owner downloads an issue's records, the download shall include every run of the key
- [ ] **If** the owner asks to cancel an issue whose work ended, **then** the system shall refuse with "<key> has already ended"
- [ ] **When** the owner replies without a mention under a factory message about a key, and that message was posted before the key's working record began, the lead's turn shall see the key as the earlier run, which has ended, and shall not list the current run's assignments. No correction from that turn shall reach the current run
- [ ] **When** a stopped sprint is resumed, the system shall supersede only the open Spec, Recovery and Stopped decisions about the sprint, as today, and leave open the issue decisions made in that sprint. The items the factory files for a sprint step shall name the answers of the sprint's own decisions only, as today

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | crates/daemon/src/issues.rs | `IssueRecord`, `save_issue`, `begin_issue`, `apply_with`, `release_owed`/`release_issue`, `keep_prototype` |
| Existing | crates/daemon/src/records.rs | Record readers: `issue`, `issues`, `request_cancel`; history readers added here |
| Existing | crates/daemon/src/intake.rs | `selected` |
| Existing | crates/daemon/src/sprint.rs | `start_sprint_issues`, `schedule`, `plan_settled`, `unmerged_dependencies`, `file_sprint_step` refs |
| Existing | crates/daemon/src/lib.rs | Launch start line (`LaunchStart.sprint`) |
| Existing | crates/daemon/src/history.rs | `issue_detail`, `prototype_html`, `ended_sprints`, `launch_rows`, `launch_detail`, `items_of` |
| Existing | crates/daemon/src/overview.rs | `overview` (running sprint's issues), `position` (ended time), `wait` |
| Existing | crates/daemon/src/events.rs | `Subjects::read` (titles) |
| Existing | crates/daemon/src/download.rs | `download` sprint scope |
| Existing | crates/daemon/src/corrections.rs | `expose` (the thread's own ended issue) |
| Existing | crates/daemon/src/owner.rs | `new_decision` (sprint of an issue decision), `preview` (a press from an earlier run) |
| Existing | crates/daemon/src/issues.rs, crates/daemon/src/handoff.rs | `prior_runs`, `implementation_started`, `planned`, `prior_execution` (replacement plan routing) |
| Existing | crates/daemon/src/records.rs:append_event | The one writer of `events.jsonl` lines |
| Existing | crates/store/src/lib.rs | `Store::prototype` replaced by the history path |
| Existing | crates/server/src/api.rs | `GET /issues/{key}`, `GET /issues/{key}/prototype` gain `?sprint=` |
| Existing | dashboard/src/app/sprints/SprintsView.tsx, dashboard/src/app/issue/IssuePage.tsx, IssueView.tsx, PrototypePage.tsx, dashboard/src/api/client.ts | Ended sprint issue list; per-sprint issue page; cancel offered only on the working record's page |
| Existing | factory/steps/facts.md | Where ended issues' records are (`factory/steps/sprint-plan.md` stays unchanged) |
| Existing | docs/design/issue-filter-design.md, issue-cleanup-design.md, factory-core-design.md, owner-interface-design.md, replacement-work-plan-design.md, owner-replies-design.md | Statements that the record is permanent, that any record makes an issue selected, and that an issue's work is found by key alone; updated with this design (Selected Design §12) |
| New | `<state>/history/<sprint>/<key>.json`, `<state>/history/<sprint>/<key>.html` | An issue's record and kept prototype as they stood when the issue left that sprint |

### Integration Points
- **Integration Target**: `release_issue` (runs once per ending, after the ending's actions, retried until it finishes). **Invocation Method**: its last step, which today clears `release_due`, moves the record into history.
- **Integration Target**: `start_sprint_issues`, at a held issue's carry-over (`Fact::TakenUp`). **Invocation Method**: a copy of the held record, and of its prototype, goes into the earlier sprint's history before the record is relabeled. An ended record of another sprint is skipped there until its release has filed it.
- **Integration Target**: dashboard API and agent item refs. **Invocation Method**: readers call the history functions in `records.rs`.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| crates/daemon/src/intake.rs:596 `selected` | Cause of the symptom |
| crates/daemon/src/issues.rs:369 `begin_issue`, 391 `apply_with`, 1439-1592 `release_owed`/`release_issue`/`keep_prototype` | Record creation, ending save, release |
| crates/daemon/src/sprint.rs:405-475, 815-846 | Sprint start, scheduling, settlement, dependencies |
| crates/daemon/src/history.rs:179-197, 360-468, 519-585, 995-1092 | History views |
| crates/daemon/src/overview.rs:276-330, 591-633, 665-708 | Running sprint view, ended time, waits |
| crates/daemon/src/events.rs:262-330; download.rs:134-160 | Events titles; downloads |
| crates/daemon/src/records.rs:240-304; corrections.rs:262-268 | Cancel refusal; conversation exposure |
| crates/daemon/src/lib.rs:845-865 | Launch start line |
| crates/daemon/src/pulls.rs:578-585 | Comment source numbering restarts with a new record (`comments_seen.len() + 1`) |
| crates/daemon/src/intake.rs:341-410, 445-497, 568-594 | `intake_pass` (verdict reuse, publication, `tracker-issues` only when the published list changes), `start_next_filter_run`, `forget_closed_sources` |
| crates/daemon/src/issues.rs:47, 1135-1197; handoff.rs:400-415; history.rs:182-196 | Replacement plan routing reads every archived item of the key |
| crates/daemon/src/history.rs:165-220, 826-852, 995-1100 | `items_of` keeps every item of the key; `installations` keeps each key's latest `Planned`; `launch_rows`/`launch_detail` look the record up by key |
| crates/daemon/src/owner.rs:28-30, 198-230, 939-990; crates/integrations/src/channel/slack.rs:263-291, 786 | Preview checks the key's current record; the button's value is the key; issue decisions have no sprint |
| crates/daemon/src/download.rs:134-185 | Sprint scope selects lines by its issue keys |
| crates/daemon/src/stops.rs:55-90 | A failed issue operation is retried, and stops the issue on a second failure in a row |
| dashboard/src/app/issue/IssueView.tsx:332-333 | Cancel offered for `ended === null` or `held` |
| crates/store/src/lib.rs:213, 260-300 | `prototype`, `sprint_record`, `remove_record`, `record_names` |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/daemon/src/intake.rs:Daemon::selected | Selection rule (AC-074) | transform | Selected = a working record exists, or `records::proposed_unbegun(key)`: the key is in the current sprint's plan and has no record of the current sprint (no working record with that sprint, no history entry of it). `forget_closed_sources` replaces its "in the plan with no record" condition with `proposed_unbegun` and keeps its unfinished-record condition. The key leaves selection when its record leaves `issues/`, the point AC-074 names ("gone once the issue's work ends ... From then on ... follows the tracker"); its run's snapshot is already gone then (removed by the ending save, Selected Design §1). So a snapshot present after that is one intake wrote from current content, and in Proposing a key with none is judged and published once proposing ends (`intake.rs:347, 467-470`), like an issue opened during a proposal (review I002). An ended issue is a candidate whenever the tracker reports it open, no person holds it (AC-080) and the tree rule takes it in (AC-088, `docs/design/issue-tree-intake-design.md`), including while its sprint still runs; otherwise it is excluded as any other issue those rules exclude. A Held issue keeps its working record and stays selected. Filter, snapshot, verdict reuse and `tracker-issues` logic are unchanged | crates/daemon/src/intake.rs:341-410, 445-497, 568-602; docs/design/issue-filter-design.md:102, 170; crates/cli/tests/intake_int.rs:98-105 |
| crates/daemon/src/intake.rs:poll_tracker started filter | Linear 'started' ownership test depends on the record | preserve | A Linear issue in a started state with no working record is treated as someone else's, as the tracker shows it. AC-074 says candidacy "follows the tracker as for any other issue". The factory sets an ended issue to Done or Canceled on the tracker, which leaves the started state | crates/daemon/src/intake.rs:283-286; crates/integrations/src/tracker/mod.rs:21-23, 108-112; crates/integrations/src/tracker/linear.rs:271, 313 |
| crates/daemon/src/sprint.rs:plan_settled / unmerged_dependencies / under_way | Sprint flow reads ended records | transform | `plan_settled` and `unmerged_dependencies` read `records::sprint_issues(store, sprint)`: the working records of that sprint plus its history entries. `unmerged_dependencies` reads the issues of the dependent's own sprint, since dependencies are limited to keys of the same plan. `under_way` keeps reading working records. `start_sprint_issues` skips a key that is already in this sprint, whether as a working record or a history entry. It also skips, for this pass, a key whose working record belongs to another sprint and has ended (its release is still due): the record keeps its sprint, so the release files it in that sprint's history, and a later pass (`reconcile_sprint` runs it every pass after `release_owed`) takes the key up. A key with no working record begins a run only from a snapshot; with no snapshot and a history entry, its run ended before the sprint began, and its latest entry is filed under this sprint instead (Selected Design §4) | crates/daemon/src/sprint.rs:215-224, 405-447, 815-846; crates/daemon/src/lib.rs:634-638 |
| crates/daemon/src/issues.rs:IssueRecord.release_due | The release obligation lives on the record | transform | `release_issue` ends by writing the record (with `release_due = false`) to `history/<sprint>/<key>.json` and then removing `issues/<key>.json`, in place of clearing the flag. An early return leaves the working record due, as today. A crash between the write and the removal leaves the record due, and the next pass repeats the release, which is safe to repeat | crates/daemon/src/issues.rs:128-131, 411-415, 1439-1516; docs/design/issue-cleanup-design.md:139, 169, 219, 229 |
| crates/daemon/src/history.rs:ended_sprints | Ended sprints list (AC-079) | transform | Each ended sprint's issues come from `sprint_issues(id)` as `issues: Vec<SprintIssue {key, title, ending}>`, replacing the `merged`/`dropped`/`held` key lists. Launches and cost come from `launch.sprint == id` only: issue launches now carry their sprint (Data Contracts, LaunchStart), and the record-based fallback is removed. The carry-over copy keeps a held issue in the earlier sprint | crates/daemon/src/history.rs:519-585; crates/cli/tests/dashboard_int.rs:1261 |
| crates/daemon/src/history.rs:issue_detail / prototype_html | Ended issue's page (AC-044, AC-079) | transform | `issue_detail(store, key, sprint)` and `prototype_html(store, key, sprint)` read `records::run(store, key, sprint)`. The page's launches are the key's launches with `launch.sprint == record.sprint`, and its items (`items_of`) are only the items those launches name, so requirements and findings are that run's. A pending decision or ready notice is matched only when the run shown is the working record. `IssueDetail` gains `sprint` and `live` (the run shown is the working record). For a history entry, the prototype is read from `history/<sprint>/<key>.html`, and `prototype` is reported only while that copy exists. A working record reads the checkout first, then that copy | crates/daemon/src/history.rs:360-448, 450-468; crates/server/src/api.rs:29-31, 177; dashboard/src/app/App.tsx:23-24 |
| crates/daemon/src/events.rs:Subjects::read | Events page issue titles and links (AC-076, AC-079) | transform | Titles come from working records plus every history entry, with the newest run's title winning. `known` holds for any key with either. Links stay `/issues/{key}`, which shows the latest run | crates/daemon/src/events.rs:262-330 |
| crates/daemon/src/download.rs:download | Sprint and issue downloadable records (AC-046, AC-079) | transform | Sprint scope: every line whose `sprint` is the id. Launch lines carry it (LaunchStart). Issue events carry it: `append_event` stamps the working record's sprint on a line that names an issue and has none, `begin_issue` writes `issue-begun` after the record exists with its sprint, and the off-the-loop deletion of a release carries the released record's sprint into its `cleanup-error` (Selected Design §11). Issue decisions carry it (`new_decision`). Approvals and items follow the decisions and launches selected. The issue-key arm of the sprint scope is removed. Issue scope is unchanged: every line naming the key, across its runs | crates/daemon/src/download.rs:134-185; crates/daemon/src/records.rs:175-190; crates/daemon/src/owner.rs:198-230; crates/daemon/src/issues.rs:369-381; crates/daemon/src/lib.rs:464-494; crates/daemon/src/issues.rs:1647 |
| crates/daemon/src/overview.rs:overview / launch_rows | Overview and Activity filters | transform | The running sprint's issue list and its done/total counts read `sprint_issues(running.id)`, so issues that already ended still count. `wait` passes the record's sprint issues to `unmerged_dependencies`. Activity's sprint filter is `launch.sprint == id`. A launch's issue context, in the list and the drawer alike, is one function `launch_context(launch)`: the record `records::run(store, key, launch.sprint)` and that run's own installation, the key's latest `Planned` fact at or after the record's `begun_at` whose event `sprint` is not later than the record's sprint. The installation and the task list are then both the run's latest, as `Installation::view` and `detail` assume today for the key (review I005). A launch of the run before that installation gets no task number, as AC-7 of `docs/design/replacement-work-plan-design.md` states. Task names keep the existing rule (named only while no later decompose launched); a run that ended has no task files, so its names are omitted. `waits` matches decisions and ready notices only to working records | crates/daemon/src/overview.rs:276-330, 464; crates/daemon/src/history.rs:793-975, 995-1100 |
| factory/steps/facts.md:11; factory/steps/sprint-plan.md:12, § Plan; crates/daemon/src/sprint.rs:127-131 | Agents read ended records | transform | facts.md § Inputs reads each issue's record under `issues/`, where an ended issue's record no longer is. The owner authorized changing it so that the agent reads the records of the sprint's ended and carried-out issues in `history/<sprint id>/`, and left the wording out of this design (`sources/answers/GH-81-spec-47.md`). The facts item's refs already name the state directory, which holds `history/`. sprint-plan.md is unchanged: it reads open issues from `sources/issues/`, where an ended issue has no snapshot until its record has left `issues/` and intake has published its current content, so its rule "An issue the factory already holds or dropped (its record says so) returns only through the owner's reply" never meets a candidate of this kind, and a reopened issue is an ordinary candidate. Its refs keep `<state>/issues` without `history`. The code comment on those refs ("Issues the factory already holds or dropped are on record here.") is reworded to say that the issues the factory works on or holds are on record there | factory/steps/facts.md:11; factory/steps/sprint-plan.md:12; crates/daemon/src/sprint.rs:127-131 |
| crates/daemon/src/worktree.rs:ensure; crates/daemon/src/pulls.rs:push | Second run of a key on git and GitHub | preserve | A later run of a key checks out `refs/heads/ovenspring/<key>` whenever the release kept it (`ensure` reuses an existing branch, `worktree.rs:353-391`): always for a dropped issue, and for a merged issue whose merged head did not contain the local tip or whose merge could not be read (`docs/design/issue-cleanup-design.md` § Issue ending). That keeps the issue's committed work, unmerged commits included (AC-067, AC-074; factory-core-design "When a checkout ends"). A merged issue whose branch the release deleted starts from the base, which holds its merge (Conflict-004). A closed or merged earlier pull request is not Open, so a new one is opened. `prior_runs` counts only the current run's items (launched at or after `record.begun_at`), so a new run's first plan gets the first-plan checks until its own `implement` ends; earlier runs' commits stay in the kept branch or the base | crates/daemon/src/worktree.rs:349-393; crates/daemon/src/issues.rs:631-643, 1495-1513; crates/daemon/src/pulls.rs:226-245; crates/integrations/src/github.rs:416-423 |
| per-key state files | Other local files keyed by issue key | transform | The release removes `plans/<key>.md`, `plans/tasks/<key>-task-*.md` and `sources/comments/<key>-*.md`: what the factory kept locally to work on the issue. A failed removal is one `cleanup-error`, and the release goes on and moves the record, the pattern of every other release step (`docs/design/issue-cleanup-design.md` § Failure visibility). These are also the paths a next run of the key reads, so `begin_issue` removes any that are left before it creates the record. Its failure is settled as a sprint operation (`settle_sprint`), which stops the sprint for the owner on a second failure in a row; the release's `Err` path cannot stop an ended issue (review I008). `trees/<key>.index` is already temporary. `sources/issues/<key>.md` is removed before the save that ends the run, and that save does not happen while it remains (Selected Design §1); `begin_issue` does not remove it, since a new run begins from the snapshot intake wrote after the earlier run. `prototypes/<key>.html` becomes `history/<sprint>/<key>.html`. `worktrees/<key>` and `apps/<key>` are released as today | crates/store/src/lib.rs:210-218; crates/daemon/src/issues.rs:1233-1240, 1439-1516; crates/daemon/src/stops.rs:53-150; crates/core/src/flow.rs:909 |
| crates/daemon/src/records.rs:request_cancel, take_cancel_requests; issues.rs:take_cancels; owner.rs:ended; corrections.rs:expose | Readers that already tolerate or distinguish a missing record; the cancel request | transform | The cancel names its run: the dashboard sends the `begunAt` of the run its page shows, and the queued `CancelRequest` keeps it. `request_cancel` refuses with "<key> has already ended" when only history holds the key or the working record's `begun_at` differs, and "<key> is not an issue of this factory" when neither holds it. `cancel_issue` checks the same match when it takes the request up, so a request written for A before B began does not cancel B (review I006). The dashboard offers cancel only when `IssueDetail.live`. `owner::ended` is preserved (a missing record counts as ended). A Preview press counts as ended also when the pressed message's `ts` is earlier than the working record's `begun_at`: the button belongs to an earlier run. `expose` shows a thread's own issue as the run its root was posted for: the working record when the root is not earlier than its `begun_at`, else the latest history entry whose `begun_at` is not later than the root, which has ended, so the turn tells the owner it ended and no correction from that thread reaches a later run (Candidate-001) | crates/daemon/src/records.rs:232-275; crates/daemon/src/issues.rs:614-629; crates/server/src/api.rs:158-174; dashboard/src/app/issue/IssuePage.tsx:30; dashboard/src/api/usePoll.ts; crates/daemon/src/owner.rs:28-30, 709, 943, 968; crates/daemon/src/corrections.rs:262-268 |

## Design

### Change Impact Map

```yaml
Change Target: lifetime of the issue record and where ended issues are read from
Direct Impact:
  - crates/daemon/src/issues.rs (apply_with removes the run's snapshot before the save that enters an ended stage, and returns Err without saving when it cannot; IssueRecord.ended_at replaces merged_at; IssueRecord.begun_at; save_issue; begin_issue takes the sprint and clears a key's leftover run files; release_issue removes run files (cleanup-error on failure) then moves the record; keep_prototype target and directory; prior_runs scoped to the run; take_cancels/cancel_issue match the request's run, and take_cancels settles each key; take_cancels re-applies Fact::Canceled while record.canceled is set and the stage has not ended, paused or not; cancel_issue leaves an ended run as it ended; release_owed supersedes the run's open decisions before the release)
  - crates/daemon/src/records.rs (history_path, keep_in_history, sprint_issues, run, proposed_unbegun, known_issues; request_cancel and CancelRequest.begun_at; append_event stamps an issue line's sprint)
  - crates/daemon/src/intake.rs (selected, forget_closed_sources)
  - crates/daemon/src/sprint.rs (start_sprint_issues skips this sprint's keys and ended records of another sprint, begins a key without a working record only from a snapshot and files one whose run ended before the sprint, carry-over copy; schedule/plan_settled/unmerged_dependencies; resume_sprint and file_sprint_step select sprint decisions by `issue == None`; the comment on the sprint-plan refs)
  - crates/daemon/src/lib.rs (LaunchStart.sprint for issue items; delete_off_the_loop carries the event fields of its owner, the sprint included)
  - crates/daemon/src/owner.rs (new_decision sets an issue decision's sprint; preview refuses a press from an earlier run)
  - crates/daemon/src/history.rs (issue_detail, items_of, installations, launch_rows/launch_detail through launch_context, prototype_html, ended_sprints), overview.rs, events.rs, download.rs, corrections.rs (expose by the run the thread root was posted for), conversation.rs (passes the root's ts)
  - crates/store/src/lib.rs (Store::prototype removed in favour of the history path)
  - crates/server/src/api.rs (?sprint= on the issue and prototype routes; the cancel body names the run)
  - dashboard: SprintsView, IssuePage, IssueView (cancel only when live, sent with the shown run's begunAt), PrototypePage, client.ts, types.gen.ts, stories/fixtures
  - factory/steps/facts.md (§ Inputs; the owner authorized the change and left its wording to the work)
  - docs/design/issue-filter-design.md, issue-cleanup-design.md, factory-core-design.md, owner-interface-design.md, replacement-work-plan-design.md, owner-replies-design.md (updated with this design, Selected Design §12)
Indirect Impact:
  - State layout: issues/ holds only issues being worked on; history/<sprint>/ is added; prototypes/ is no longer written
  - launches.jsonl: issue launches carry their sprint
  - events.jsonl and decisions: issue lines and issue decisions carry their sprint
No Ripple Effect:
  - Issue flow transitions (crates/core/src/flow.rs), the ending's tracker and GitHub actions, intake's filter, snapshot and verdict logic, how owner decisions are answered, Slack delivery and button values
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `IssueRecord.merged_at` | `IssueRecord.ended_at` | Yes | None (no compatibility, owner's words). Set when a save enters a finished stage, cleared when a save leaves one |
| `history::issue_detail(store, key)` | `issue_detail(store, key, sprint: Option<&str>)` | Yes | The server passes the `sprint` query parameter |
| `history::prototype_html(store, key)` | `prototype_html(store, key, sprint: Option<&str>)` | Yes | Same |
| `EndedSprint {merged, dropped, held}` | `EndedSprint {issues: Vec<SprintIssue>}` | Yes | Dashboard derives counts from `issues` |
| `IssueDetail` | adds `sprint: Option<String>` | No | Additive |
| `Store::prototype(key)` | `records::history_prototype(sprint, key)` path | Yes | Single writer and single reader change together |
| `LaunchStart.sprint` (null for issue launches) | the issue's `record.sprint` | No | Same field |
| — | `IssueRecord.begun_at: String` (RFC 3339) | No | Set by `IssueRecord::new`; kept across a held carry-over. An old record has `""` (serde default), read as the earliest time |
| `DecisionRecord.sprint` (None for issue decisions) | the issue record's `sprint` when the decision is made | No | Same field; its doc comment widens to every decision. The two readers that mean "a decision about the sprint" (`resume_sprint`, `file_sprint_step`) add `issue.is_none()` |
| `begin_issue(key, title, depends_on)` | `begin_issue(key, title, depends_on, sprint)`; `IssueRecord::new` takes the sprint | Yes | One caller (`start_sprint_issues`) |
| `CancelRequest {words, at}` (daemon); `{words}` (server body) | adds `begun_at: String` (the run the page showed); body `{words, begunAt}` | Yes | Dashboard and server ship together; a request without it is refused by the body's schema |
| `IssueDetail` | adds `begunAt: string` | No | Additive; the cancel sends it back |
| `delete_off_the_loop(owner: Option<(String, String)>, path)` | `delete_off_the_loop(owner: Map<String, Value>, path)` | Yes | The release passes `issue` and `sprint`; the startup sweep passes none |
| events.jsonl issue lines (no sprint) | `sprint` added by `append_event` from the issue's working record when the line names an issue and has none | No | Additive field; readers ignore unknown fields |
| — | `IssueDetail.live: bool` | No | Additive |
| `corrections::expose(subject)` | `expose(subject, root_ts, said_ts)` | Yes | One caller (`conversation::file_turn`) passes `Conversation.thread` and the `ts` of the message the turn judges |
| `history::launch_rows` / `launch_detail` record and installation lookups by key | `launch_context(store, launch, all)` | Yes | Both call sites change together |

### Data Flow

```
ending fact (MergedOnGitHub, requirements close, exception drop, Canceled)
  → apply_with: remove sources/issues/<key>.md (the run's snapshot)
       a failure: Err, nothing saved; the record keeps its stage and the fact comes again
       (observe_pull every pass; reconcile refiles the step; reconcile re-applies Canceled while record.canceled is set)
  → ending save (release_due = true, ended_at set)
  → ending actions (tracker close, notify_dependents, close_pull, fact event)
  → release_owed → release_issue
       stop app, discard apps/<key>,
       keep prototype → history/<sprint>/<key>.html (directory created first),
       remove checkout,
       remove plans/<key>.md, plans/tasks/<key>-task-*.md, sources/comments/<key>-*.md
         (a failure is one cleanup-error naming the issue and path; the release goes on)
       write history/<sprint>/<key>.json (release_due = false)  ← history entry
       remove issues/<key>.json                                 ← working record gone
  → intake: selected(key) false from here on → judged on current content → snapshot written
       when admitted (in Proposing: judged now, published once proposing ends) → candidate
  → readers: sprint_issues(sprint) / run(key, sprint) / known_issues()
  → next approved proposal with <key>: start_sprint_issues → begin_issue(key, …, B)
       remove the key's leftover run files (a failure: Err, settled by settle_sprint; a second in a row stops the sprint)
       → new record (begun_at = now, sprint = B) → issue-begun (stamped B)

start_sprint_issues, each planned <key> of sprint B (one decision per pass, Selected Design §4):
  record of B (working or history/B)               → skip, already in B
  working record Held of sprint A                  → held carry-over (below)
  working record of sprint A, ended (release due)  → skip this pass; release_owed files it in history/A
  no working record, snapshot present              → begin_issue in B from the snapshot (fresh run)
  no working record, no snapshot, history entry    → run ended before B: write run(key, None) relabeled B
                                                     to history/B; no run, no snapshot; B counts it settled
  no record anywhere, no snapshot                  → begin_issue with the key as title (as today)

held carry-over (start_sprint_issues, record.stage == Held, record.sprint = A, new sprint B):
  keep prototype → history/A/<key>.html (from the branch tip, as an unmerged release reads it)
  → write history/A/<key>.json (the held record) → relabel record.sprint = B → Fact::TakenUp

run attribution (every line written while a working record exists):
  launch start line sprint = record.sprint; event line sprint = record.sprint (append_event);
  decision sprint = record.sprint (new_decision); approvals follow their decision
  off-the-loop deletion of a release: its cleanup-error carries the released record's issue and sprint

cancel: page shows run R (begunAt) → POST {words, begunAt} → request_cancel: working record's begun_at == begunAt, else "has already ended"
  → cancels/<key>.json {words, at, begun_at} → take_cancels → cancel_issue: same match, else the request is dropped
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| End of release | `issues.rs:release_issue` | `update_issue(release_due = false)` | `keep_in_history(record with release_due = false)` then `remove_record(issues/<key>.json)` | Direct replacement | issue_cleanup_int: record absent, history present, including after a release that waited |
| Candidacy | `intake.rs:selected`, `forget_closed_sources` | plan ∨ any record; keep a closed snapshot for a planned key without a record | working record ∨ `proposed_unbegun`; `forget_closed_sources` uses `proposed_unbegun` for its plan condition | Direct replacement | intake_int: merged and closed, reported open again → fresh filter run → admitted → snapshot and `tracker-issues`; a proposal begun with the verdict pending finds no snapshot of the key |
| Run's snapshot | `issues.rs:apply_with` (ending save) | kept until the tracker stops reporting the issue open | removed before the ending save; a failed removal returns `Err` and leaves the record unsaved | Added call | issue_cleanup_int / intake_int: snapshot absent once the record says Merged or Dropped, also while the release is held; with removal failing, a merged held issue stays Held, and is merged on the first pass after the file is removable |
| Owner's cancel retried | `issues.rs:take_cancels` | a cancel whose apply failed is lost; one key's failure ends the loop | `take_cancels`, which runs while the factory is paused too, first applies `Fact::Canceled` again to each working record whose `canceled` is set and whose stage has not ended, then takes the new requests; it settles each key | Added call | issue_cleanup_int: with removal failing, a cancel leaves the issue in its stage with `canceled` set, and drops it on the first pass after the file is removable |
| Sprint membership | `sprint.rs:start_sprint_issues`, `plan_settled`, `unmerged_dependencies`; `overview.rs` | working records with `sprint == id` | `records::sprint_issues(store, id)`; an ended record of another sprint is skipped until released; a key with no working record and no snapshot but a history entry is filed under the sprint as it ended | Direct replacement | sprint_int: settle and dependent start after release; no re-begin; a key approved in B while A's release is held is filed under A, then filed under B as it ended; a carried held run merged before approval begins nothing and B settles |
| Held carry-over | `sprint.rs:start_sprint_issues` | relabel only | `keep_in_history` for the old sprint, then relabel | Added call | sprint_int / dashboard_int: earlier sprint still lists it as held |
| Launch sprint | `lib.rs` launch start | `item.front.sprint` | `item.front.sprint`, or the issue record's `sprint` for an issue item | Direct replacement | dashboard_int: `/launches?sprint=` and ended sprint cost include issue launches |
| Event and decision sprint | `records::append_event`, `owner::new_decision`, `issues::begin_issue`, `lib::delete_off_the_loop` | issue lines and issue decisions without sprint | the working record's sprint; `issue-begun` after the record has its sprint; an off-the-loop `cleanup-error` with the released record's sprint | Direct replacement | dashboard_int / export test: two sprints' exports of one key hold only their own `issue-begun`, decisions, approvals, fact events and release `cleanup-error`s |
| Sprint decisions | `sprint.rs:resume_sprint`, `file_sprint_step` | `d.sprint == id` | `d.issue.is_none() && d.sprint == id` | Direct replacement | sprint_int: a resumed sprint leaves an issue's pending decision of that sprint open |
| Run files | `issues.rs:release_issue`, `begin_issue` | not removed | release: removal, `cleanup-error` on failure; begin: removal of leftovers, `Err` on failure | Added calls of one function | issue_cleanup_int / sprint_int with an unremovable file |
| Cancel | `records::request_cancel`, `issues::cancel_issue`, `server::post_cancel`, `IssuePage` | key only | key and the run's `begun_at`, matched at request and at take-up | Direct replacement | dashboard_int: a cancel naming A's `begunAt` while B works is refused and B continues |
| Run of a plan | `issues.rs:prior_runs` | every archived item of the key | items whose launch started at or after `record.begun_at` | Direct replacement | issue flow test: a second run after a failed `implement` gets the first-plan checks |
| Thread of an earlier run | `corrections.rs:expose` | the thread's issue from the working record by key | the run the root was posted for: the working record when the root is not earlier than its `begun_at`, else the latest history entry begun before the root | Direct replacement | owner_channel_int: a plain reply under A's Ready notice while B works gets a reply that A ended, files no correction, and leaves B's items unchanged |
| Earlier run's Preview | `owner.rs:preview` (both checks) | key's current record ended | also: press `ts` earlier than the working record's `begun_at` | Direct replacement | owner/slack test: a Preview from A's message while B works replies "has ended" and starts no app |

### Main Components

#### Sprint history (records.rs)

- **Responsibility**: The one place that knows where an issue's record is, both while it is worked on and in the history of each sprint it was in.
- **Interface**:
  - `history_path(sprint, key) -> "history/<sprint>/<key>.json"`; `history_prototype(sprint, key) -> "history/<sprint>/<key>.html"`
  - `keep_in_history(store, &IssueRecord) -> Result<()>`: writes the record at `history_path(record.sprint, key)`. A record with no sprint is an error (`StoreError::Corrupt`, the invariant in Standards).
  - `sprint_issues(store, sprint) -> Result<Vec<IssueRecord>>`: working records with `sprint == id`, plus history entries of `sprint` whose key has no such working record.
  - `run(store, key, sprint: Option<&str>) -> Result<Option<IssueRecord>>`: with a sprint, that sprint's record of the key, working first; without one, the working record, else the entry of the latest sprint holding one. The sprint must be a known sprint id (the current one or one under `sprints/`). Any other value yields `None`.
  - `proposed_unbegun(store, key) -> Result<bool>`: the key is in the current sprint's plan, and has neither a working record of the current sprint nor a history entry of it. Intake's `selected` and `forget_closed_sources` both use it.
  - `known_issues(store) -> Result<BTreeMap<key, title>>`: working records and history entries, with the latest run's title winning.
  - Sprint ids come from `record_names("sprints")` plus the current `sprint.json`.
- **Dependencies**: `Store::read_record`, `write_record`, `remove_record`, `record_names`; `records::issue`, `records::issues`, `records::sprint`.

#### Release (issues.rs)

- **Responsibility**: unchanged ordering. Its end now also removes the working state the issue had locally and moves the record into history.
- **Interface**: `release_issue(key)`. `keep_prototype(record, commit)` creates `history/<sprint>/` and writes to `history_prototype(record.sprint, key)`; the carry-over calls it too. The "taken up again" removal of a stale copy goes away, since each sprint has its own copy. `remove_run_snapshot(key)` removes `sources/issues/<key>.md` (a missing file counts as removed). `apply_with` calls it before the save that enters an ended stage, and when it fails, returns `Err` without saving. `remove_run_files(key)` removes the run files; `release_issue` logs its failure as a `cleanup-error` and goes on, and `begin_issue(key, title, depends_on, sprint)` calls it first and returns `Err` on its failure.

### Selected Design

1. **The record's end is the release's end.** `release_issue` keeps its steps and order. In place of `update_issue(release_due = false)`, it removes `plans/<key>.md`, `plans/tasks/<key>-task-*.md` and `sources/comments/<key>-*.md` with one function, `remove_run_files(key)`. A missing file counts as removed. A failed removal is one `cleanup-error` naming the issue and the path, and the release goes on, as its other steps do (`docs/design/issue-cleanup-design.md` § Failure visibility). An `Err` here would not reach the owner: `settle` cannot stop an ended issue, so it would only repeat `operation-failed` on every pass and hold the record (review I008). It then writes the record with `release_due = false` to `history/<sprint>/<key>.json`, and removes `issues/<key>.json` with `Store::remove_record`. Its early returns keep the record working and due. Old records that ended before `release_due` existed stay in `issues/` untouched (no compatibility).
   **The run's snapshot goes before the record says the run ended.** `sources/issues/<key>.md` holds the content the run selected, frozen while the key was selected. In `apply_with`, when `flow::next` moves the record from a stage that has not ended into one that has (the save that sets `release_due`), `remove_run_snapshot(key)` runs before that save. A missing file counts as removed. When the removal fails, `apply_with` returns `Err` without saving: the record keeps its previous stage, and the ending fact's source applies it again on a later pass (below). As a result, a record that says Merged or Dropped never has its run's snapshot. A record whose snapshot remains still says what it said before the fact. Nothing after the save reads the file (Assumed Behaviors). Intake writes no snapshot of the key while its working record exists (§2), so the removal cannot remove content that intake wrote after the run. A Held issue keeps its snapshot, since its run continues in the next sprint.
   **Every ending fact comes again after a failed apply.** An issue ends only through `Fact::MergedOnGitHub`, the requirements step's `close` and the exception step's `drop` (both taken from a finished item), and `Fact::Canceled` (`crates/core/src/flow.rs`: `requirements_done`, `drop_issue`, `canceled`, the `MergedOnGitHub` arm). No action inside the `apply_with` queue produces an ending fact except `RunGate`, which returns `MergedOnGitHub` after the factory merges.
   - `MergedOnGitHub`: `observe_pull` reads the pull request on every pass for every stage that has not ended, Held included (`crates/daemon/src/pulls.rs`, "A held issue's pull request stays open"). A merge that could not be applied, whether the owner's or the gate's, is therefore delivered again on the next pass. Each failure is an `operation-failed` of "reading its pull request". The second in a row stops an issue whose stage can stop. A Held issue cannot stop (`flow.rs` takes `Fact::Stopped` only for an unfinished stage), so its failure repeats as `operation-failed` on every pass, and it stays Held, which the planner excludes.
   - Requirements `close` and exception `drop`: `take_finished` archives the item before it applies the fact. The stage then still calls for the step, so `reconcile` files it again on the same pass (`issues.rs:reconcile_issue`) and its agent runs again. The second failure in a row of "taking in its finished step" stops the issue for the lead and the owner (`stops.rs:settle_for`). No change is needed here. The run can reach another decision, as any run of a step can.
   - `Canceled`: the owner's cancel is taken once. A dashboard request's file is removed when it is read (`records::take_cancel_requests`), and a Slack cancel resolves its decision first (`owner.rs:cancel_from`), so neither delivers it again. `cancel_issue` already saves the owner's words in `record.canceled` before it applies the fact, and that saved field is what makes the cancel durable. `take_cancels` applies `Fact::Canceled` again, at the start of each pass's cancels, to a working record whose `canceled` is set and whose stage has not ended, and `reconcile_issue` files nothing for such a record. `take_cancels` runs while the factory is paused, as a cancel and its release do (`docs/design/factory-core-design.md` § Worktrees and apps), so a repaired snapshot path lets a paused factory finish the cancel. A failure there is settled as "canceling it", so the second one in a row stops an issue whose stage can stop, and the owner is told. `cancel_issue` does nothing for a run that has already ended, so a cancel accepted while the run was live and taken after an independent drop leaves the drop as it was. `take_cancels` settles each key's `cancel_issue` with `settle(key, "canceling it", …)` instead of `?`, because `take_cancel_requests` has already removed every request file and one key's failure must not drop the others.
   **A run begins with none of an earlier run's files.** These paths are the ones a next run of the key reads, so `begin_issue` calls `remove_run_files(key)` before it creates the record. On failure it returns `Err` and creates nothing. `start_sprint_issues` settles each key's begin with `settle_sprint("beginning <key>", …)`, so the failure is logged, the other keys still begin, the key is tried again on the next pass, and a second failure in a row stops the sprint for the owner with its existing stop decision and resume.
2. **Candidacy follows the tracker once the record is gone.** `selected(key)` is true when a working record exists, or `records::proposed_unbegun(key)` (in the current sprint's plan, with no working record of the current sprint and no history entry of it). `forget_closed_sources` replaces its "in the plan with no record" condition with `proposed_unbegun`, so a sprint member that ended no longer counts as proposed. The key leaves selection when the release removes its record from `issues/`, which is where AC-074 starts candidacy. The run's snapshot is gone by then (§1), so from the ending save on the planner finds no snapshot of the key under `sources/issues/` until intake writes one from the tracker's current content: outside Proposing on the next pass, after reusing a current verdict or running the filter; in Proposing, the judgment runs (no snapshot exists, `intake.rs:467-470`) and publication waits until proposing ends (`intake.rs:347`), as for an issue opened during a proposal. A proposal that begins while the verdict is pending, or while the release is still due, therefore cannot select the earlier run's content: the snapshot was gone before any record said the run ended (§1), and no rule excludes a freshly published candidate (review I002). When a proposal of the current sprint names the key, it is selected as every proposed issue is, and the new run begins from that snapshot. Nothing else in intake changes: an ended issue meets the filter, verdict reuse, publication and `tracker-issues` rules as any open issue does.
3. **One sprint-membership reader.** `records::sprint_issues` replaces every "working records with `sprint == id`" filter: `start_sprint_issues` (skip a key already in this sprint), `plan_settled`, `unmerged_dependencies` (called with the dependent's sprint issues from `schedule` and `overview::wait`), the overview's running sprint list and counts, and `ended_sprints`. `schedule` also tells a Queued issue `Fact::DependencyLost` when one of its sprint issues it depends on has finished without merging (dropped, or held for the review), on every pass. A dependent can be begun after its dependency ended, when §4 files a held run that ended before approval in the new sprint, so the ending's `NotifyDependents` cannot be the one that tells it; the action keeps only the merged issue's tracker close and remote branch deletion.
4. **A plan entry continues a held run or begins a fresh one; a run that ended before the sprint begins nothing.** A planned key means one of two things at approval. It continues a run when the key has a working Held record (the carry-over below). It begins a fresh run only from a snapshot intake admitted after the earlier run's release. A plan that names a held key means "carry that run forward" (`factory/steps/sprint-plan.md` § Plan), and that run can end before approval: the owner merges its pull request or cancels it while the planner reads, or after `PlanDone` while the proposal waits. A plan can also name an ended run the owner's reply brought back while its release was still due. `start_sprint_issues` decides each planned key of sprint B on each pass:

   | State of the key | Action |
   |------------------|--------|
   | A record of B, working or in `history/B/` | Skip: it is already in B |
   | A working Held record of another sprint | Carry it over (below) |
   | A working record of another sprint that has ended (`has_ended`, release still due) | Skip this pass and leave the record as it is, so `release_issue` files it under its own sprint. `reconcile_sprint` calls `start_sprint_issues` on every pass after `release_owed` |
   | No working record, `sources/issues/<key>.md` present | `begin_issue` in B, title and URL from that snapshot |
   | No working record, no snapshot, a history entry | The run ended before B began. Write `run(key, None)` with `sprint = B` to `history/B/<key>.json` (`keep_in_history`). Begin no run, write no snapshot |
   | No record anywhere, no snapshot | `begin_issue` with the key as title and no URL, as today |

   Why "no working record, no snapshot, a history entry" identifies a run that ended before the sprint: only intake writes `sources/issues/<key>.md` (`intake.rs:362, 365, 383`; the daemon's other `write_source` callers write answers, handoffs, conversations, recoveries and comment sources), and it writes none for a selected key. A held key is selected through its working record until the release removes it, and through `proposed_unbegun` from then on, because B's plan names it and B holds no record of it. The run's snapshot was removed before its ending save (§1). `forget_closed_sources` only removes files. So from the run's ending until B files the key, no snapshot of it can exist. A fresh-run snapshot exists only for a key whose record had left `issues/` before the plan was written, when intake judged it on current content, and `proposed_unbegun` keeps it from then on. A key that never ran keeps the snapshot it was proposed from (`forget_closed_sources` keeps a proposed key's file, and the filter never judges a selected key).

   The filed entry makes B hold a record of the key, so the existing rules handle the rest with no new reader: `sprint_issues(B)` holds it as merged or dropped, so `plan_settled` counts it settled and B's ended sprint lists it with its earlier outcome; `start_sprint_issues` skips it from then on; `proposed_unbegun` turns false, so intake judges the open issue on current content as any candidate (AC-074). B's page of the key shows the outcome with none of B's launches, since B launched none. This keeps today's outcome, where `begin_issue` returns early for an existing record and `start_sprint_issues` relabels the ended record to B (`issues.rs:375-377`, `sprint.rs:437-440`). A planner that read the old text of a held run that ended during its read can return the key. At approval the key lands in the fifth row and starts nothing, so the text it read never becomes a run's content.
   **Held carry-over keeps the earlier sprint's view.** When the existing record is Held and belongs to another sprint, `keep_prototype(record, branch tip)` and `keep_in_history(record)` run before the record is relabeled. That writes the earlier sprint's copy as held, with its prototype as the branch held it. A failed prototype copy is a `cleanup-error`, as at release.
5. **Launches carry their sprint.** The launch start line writes `sprint: item.front.sprint.or(record.sprint)` for an issue item. Activity's sprint filter and `ended_sprints` attribute by `launch.sprint` only, and the issue page filters its launches by `launch.sprint == record.sprint`. `Front.sprint` of issue items is not changed, so `consume_finished` routing is untouched.
6. **One page per issue per sprint.** `GET /issues/{key}` and `/issues/{key}/prototype` take an optional `sprint` query parameter, and `IssueDetail.sprint` names the sprint shown. The dashboard's ended sprint lists each issue (key, title, outcome) with a link to `/issues/{key}?sprint={id}`. `IssuePage` and `PrototypePage` pass the `sprint` search parameter to the API and fetch the runs with `{issue, sprint: issue.sprint}`. Links without a sprint (events, Now, breadcrumbs) show the working record, else the latest run.
7. **When a run ended is on the record.** `IssueRecord.merged_at` becomes `ended_at`, set by `save_issue` when the stage is finished and none is set, and cleared when the stage is not finished. The save that enters Merged or Dropped sets it anew (`apply_with` clears it before that save), so a run held earlier shows when it merged or was dropped, not when it was held. `position.ended_at` reads it for every ending, so an old run's page does not take its time from a later run's events.
8. **The facts step reads history.** The owner authorized this issue's work to change `factory/steps/facts.md` § Inputs so that the agent reads the records of the sprint's issues whose work ended in it, or that were carried out of it, in `history/<sprint id>/`, and the record of an issue still worked on or held under `issues/`. The owner also said the wording proposed for it was wrong and asked that the design not give one (`sources/answers/GH-81-spec-47.md`). The executor writes it, and a person reviews it before merge (`changes to the instructions Oven Spring gives its agents`). The facts item's refs already name the state directory, so no ref changes.
   **The sprint-plan step is unchanged.** It takes open issues from `sources/issues/` (`factory/steps/sprint-plan.md:12`). An ended issue has no snapshot there from before its ending save until its record has left `issues/` and intake has published its current content (§§1–2), so its rule "An issue the factory already holds or dropped (its record says so) returns only through the owner's reply" never meets a candidate whose work ended: by the time the planner can see the issue, no record says so. A reopened or still-open ended issue is then an ordinary candidate, read from its current content. The sprint-plan refs keep `<state>/issues` and gain no `history`. Only the code comment on those refs in `sprint.rs` ("Issues the factory already holds or dropped are on record here.") is reworded: the issues the factory works on or holds are on record there.
9. **Small readers and live actions.** `IssueDetail.live` is true only when the run shown is the working record, and `IssueView` offers cancel only when `live` (and, as today, the run has not ended or is held). A page's response can outlive its run (`usePoll` keeps the last response), so the cancel names the run it was offered for: `IssueDetail.begunAt` is the shown record's `begun_at`, `IssuePage` sends it in the cancel body `{words, begunAt}`, and `CancelRequest` keeps it as `begun_at`. `request_cancel` says "has already ended" for a key that only history holds or whose working record's `begun_at` differs from the request's, and `cancel_issue` drops a taken-up request whose `begun_at` differs from the working record's, so a form left open for A never cancels B (review I006). A held carry-over keeps `begun_at`, so a cancel from the run's live page still reaches it after it moves to the next sprint. Both checks in `owner::preview` (on the press, and in the worker after the lock) also count the issue as ended when the pressed message's `ts` is earlier than the working record's `begun_at`, so a button from an earlier run replies "has ended" and starts nothing. `corrections::expose` takes the thread root's Slack `ts` (`Conversation.thread`, the time the root was posted) with the subject, and shows the thread's own issue as the run that root was posted for. The working record is that run when the root is not earlier than its `begun_at`. Otherwise, or when there is no working record, it is the key's latest history entry whose `begun_at` is not later than the root, and that run has ended. The thread's view of the key is then that ended run, with that run's record (its history entry) as the record the turn reads, and neither the later run of the key nor a question it asks is among that turn's targets. `docs/design/owner-replies-design.md` makes the root supply the subject, and it gives an ended subject no eligible assignment. Under that rule, a plain reply under A's Ready notice is about A, and the lead tells the owner A ended. It cannot correct B on words written about A (Candidate-001). The owner reaches B's work from B's own messages or with a mention, which exposes every issue that has not ended, B included. A turn is never shown a run that began after the message it judges, nor a question that run asks, so a mention judged again after its run ended does not reach the run that replaced it. Explicit redirection to other issues is unchanged. The issue a turn is shown carries its run's `begun_at`, so the check against the observed target tells two runs of one key apart, and the kept action (`Effect`) names that `begun_at` with its issue: each time it is carried out, a retry after a failure included, it acts only while the working record has that `begun_at` and has not ended (an ended record can wait for its release), and otherwise the thread is told "<key> has ended, so nothing was changed." The same rule as the Preview button applies: a message posted for one run acts only on that run. An ending that stopped before it superseded the run's open decisions has them superseded by its release (`release_owed`), so no decision of an ended run is open once another run of the key can begin. `Subjects::read` uses `known_issues`.
10. **Each run reads only its own work.** `IssueRecord.begun_at` is set by `IssueRecord::new` and kept across a carry-over. `prior_runs` keeps only the ended items whose first launch started at or after `begun_at`, so `implementation_started`, `planned` and `priorExecution` see only the current run. `issue_detail` builds `items_of` from the run's launches only (items no such launch names are left out), and matches pending decisions and ready notices only when `live`. `launch_rows` and `launch_detail` both take a launch's issue context from `launch_context`: the record `run(key, launch.sprint)` and that run's installation, the key's latest `Planned` fact at or after the record's `begun_at` whose event `sprint` is not later than the record's sprint (sprint ids sort in time). The task list `detail` reads is that record's `flow.tasks`, the list the run's latest installation wrote, so the installation and the task list come from the same run, as they come from the same key today. `Installation::view` and `detail` are otherwise unchanged: a launch of the run before its latest installation gets no task number, and a task's name is read from its file only while no later decompose of the key launched. A run that ended shows no task names, while its release is still pending as well as after it removed the task files, as the existing rule omits a name it cannot vouch for (review I005).
11. **The sprint's audit trail is the lines that name it.** `append_event` adds `sprint` from the working record to a line that names an `issue` and has no `sprint`. Two writers set it themselves because no working record of their run exists when they write: `begin_issue` takes the sprint, `IssueRecord::new` sets it before the first save, and `issue-begun` is written after that save (today `start_sprint_issues` sets the sprint in a later save); the release's off-the-loop deletion gets the released record's `issue` and `sprint` as its owner fields, so its `cleanup-error` names A's sprint after A's record has left or while B holds the key (review I009). `new_decision` sets an issue decision's `sprint` to the record's sprint. `DecisionRecord.sprint` then no longer means "a decision about the sprint" alone, so the two readers that mean that add `issue.is_none()`: `resume_sprint` supersedes only the open Spec, Recovery and Stopped decisions about the sprint, and `file_sprint_step` gives an agent the answers of the sprint's own decisions only. Both behave as today. The other readers already filter by `issue` or by the sprint-only kind `Review`. The sprint download keeps the lines, launches and decisions whose `sprint` is the id, the approvals of those decisions, and the items of those launches. It no longer selects by issue key, so another sprint's run of the same key stays out. The issue download keeps selecting by key, so it holds every run.
12. **Documents.** The merged designs that stated what this change makes untrue are updated with this design, so each states the rule it owns as this design changes it:
   - `docs/design/issue-cleanup-design.md`: the release ends by writing the history entry and then removing the working record; a failed history write keeps the release due under `settle` (Conflict-001). The snapshot removal comes before the ending save. A failure there saves nothing, and the ending fact comes again, so the ending's actions still follow only a successful save (Conflict-002). The prototype copy is `history/<sprint>/<key>.html`, served for a run chosen by the `sprint` query (Conflict-003).
   - `docs/design/factory-core-design.md`: the state layout and § Worktrees and apps, for `issues/` (working records only), `history/` and the release's end (Conflict-001).
   - `docs/design/issue-filter-design.md`: selection by working record or `proposed_unbegun`, with the closed-snapshot keep condition that goes with it (Conflict-005). The Proposing freeze holds for intake. The ending transition's snapshot removal is the stated exception (Conflict-006).
   - `docs/design/owner-interface-design.md`: the cancel body `{words, begunAt}` and its refusal of another run (Conflict-007), `GET /sprints` with `issues[]` and sprint-qualified links (Conflict-008), the `sprint` of an issue decision (Conflict-009), and the `sprint` query on the issue and prototype routes.
   - `docs/design/replacement-work-plan-design.md`: plan routing and `priorExecution` scoped to the current run (Conflict-010), and Activity's installation rule scoped to the launch's run (Conflict-011).
   - `docs/design/owner-replies-design.md`: a thread's issue subject is the run its root was posted for (Candidate-001).

   The executor keeps them consistent with what the implementation settles.

Added design surface:

- **Addition**: persistent `history/<sprint>/<key>.json` (and `.html`)
  - **Current evidence**: AC-074 (the working record is gone at the end) with AC-079 (past work still shown, per sprint for a reopened issue).
  - **Lower-surface insufficiency**: keeping ended records in `issues/` contradicts AC-074, and `begin_issue` could not start a second run. A slim per-sprint outcome list in `SprintState` would not carry the ended issue's page (scale, path, outputs for the closed/canceled distinction, comment findings, prototype path), which reads the whole record. `sprints/` is agent-writable.
  - **Subtraction result**: without it, AC-079 (ended issue page, sprint lists, settlement of a sprint whose issues ended) fails.
- **Addition**: the carry-over copy for a held issue
  - **Current evidence**: AC-079, "each ended sprint's issues with their titles and outcomes". Today a carried held issue drops out of its earlier sprint.
  - **Lower-surface insufficiency**: deriving held issues from the plan would need a title and outcome source that no longer exists once the record has moved on.
  - **Subtraction result**: the earlier sprint no longer lists the issue it held. Without its prototype copy, that sprint's page would advertise a prototype it cannot serve once the checkout is gone, or read a later sprint's checkout.
- **Addition**: `sprint` query parameter and `IssueDetail.sprint`
  - **Current evidence**: AC-079, "each sprint still shows what it did with that issue". The page is addressed by key alone.
  - **Lower-surface insufficiency**: one page per key would mix two runs' launches, findings and outcome.
  - **Subtraction result**: a reopened issue's earlier run has no page.
- **Addition**: `SprintIssue` list on `EndedSprint`
  - **Current evidence**: AC-079, "issues with their titles and outcomes". Today the sprint shows counts only.
  - **Lower-surface insufficiency**: counts carry no titles.
  - **Subtraction result**: AC-079's title and outcome listing is unmet.
- **Addition**: `IssueRecord.begun_at`
  - **Current evidence**: AC-074 (committed work stays, the reopened issue is worked as a new run) and AC-079 with the existing first-plan rules (`docs/design/replacement-work-plan-design.md`). An earlier run's archived `implement` turns a new run's first plan into a replacement plan, an earlier run's Slack Preview button names only the key, and the dashboard's cancel names only the key while a page's last response can outlive its run (review I006).
  - **Lower-surface insufficiency**: `record.sprint` changes at a held carry-over, which stays one run with one checkout, so it cannot tell the run's items from an earlier run's. Item names and the launch log carry no run.
  - **Subtraction result**: a reopened issue's first plan skips its review units and accepts an empty decompose, an old Preview button starts the new run's app, and a cancel form left open for an earlier run cancels the current one.
- **Addition**: `sprint` on issue event lines and issue decisions
  - **Current evidence**: AC-046 and AC-079: each sprint's download is its audit trail, state changes and approvals included. Events and decisions name only the key.
  - **Lower-surface insufficiency**: selecting by key takes both runs. A time window per run needs the run's boundaries in every reader and still splits a held carry-over wrongly. Stamping happens in the one event writer (`append_event`) and the one decision constructor (`new_decision`), and it lets the sprint download drop its key-based selection.
  - **Subtraction result**: sprint A's download holds sprint B's state changes, decisions and approvals of the same key.
- **Addition**: `IssueDetail.begunAt` and `begun_at` in the cancel request
  - **Current evidence**: AC-067 (the owner cancels the issue they act on) with AC-074 (a key has several runs). `usePoll` keeps the last response, and the request names only the key (review I006).
  - **Lower-surface insufficiency**: gating the control on `live` checks only the response the page holds. The sprint does not identify the run across a held carry-over.
  - **Subtraction result**: a form left open for A cancels B.
- **Addition**: `remove_run_files` at begin
  - **Current evidence**: the next run reads these paths (Fact Disposition, per-key state files), and a release that cannot remove them has no owner stop (review I008).
  - **Lower-surface insufficiency**: failing the release repeats an error on every pass with no stop and holds the record in `issues/`. Removing only at begin leaves the files after the work ends, against "what the factory keeps locally about an issue lasts only while the factory works on it" (GH-81).
  - **Subtraction result**: a key whose file removal failed at release begins with an earlier run's plan, tasks or comments.
- **Addition**: removal of the run's snapshot before the save that ends the run, with that save refused while the file remains
  - **Current evidence**: AC-074 says work uses the content the lead selected only while the factory works on the issue, and candidacy follows the tracker afterwards. AC-015 and AC-072 say a proposal uses the content intake admits. In Proposing, intake neither rewrites nor judges a key whose snapshot exists (`intake.rs:347, 467-470`), so a kept snapshot hands the planner the earlier run's content (review I002).
  - **Lower-surface insufficiency**: Changing which keys are selected does not touch the file (review I002, rounds 2 and 3). Removing it only at release leaves it readable while a release is due. Excluding the key through the planner's record rule withholds a freshly admitted candidate, and it needs a factory-file change the owner did not authorize. Removing it after the ending save opens a state where the run's content sits beside a record that no longer says held, and a planner already running can read that pair (review I002, round 5). Guards downstream of that state cannot reach a running planner. With the removal before the save, no file holds that pair. A planner that read the text before the save can still return the key, and §4 begins no run for it, since it has no snapshot at approval.
  - **Subtraction result**: a proposal that begins while a changed issue's verdict is pending selects the content the earlier run selected, and `PlanDone` freezes it.
- **Addition**: `take_cancels` re-applies `Fact::Canceled` while `record.canceled` is set and the stage has not ended, and settles each key
  - **Current evidence**: the owner's cancel (AC-067) is taken once: the request file is removed when it is read, and the Slack decision is resolved first (Selected Design §1, Every ending fact comes again). The snapshot removal makes an ending's apply able to fail without saving.
  - **Lower-surface insufficiency**: the other ending facts already come again (`observe_pull`, `reconcile` refiling the step). The cancel has no source that delivers it again, but its words are already saved on the record before the apply, so retrying from that field adds no state.
  - **Subtraction result**: an owner's cancel whose snapshot removal failed is lost, and the issue keeps working while it says canceled. One failing key also drops the other cancels taken on the same pass.
- **Addition**: filing a planned key whose run ended before the sprint under the new sprint (`keep_in_history` of `run(key, None)` relabeled), in place of beginning it
  - **Current evidence**: AC-015, AC-072 and AC-074 (a run begins only from content intake admitted for it), and the owner can carry a held run forward that then ends before approval (`factory/steps/sprint-plan.md` § Plan; review I002). Today such a key begins no run and counts as finished in the new sprint (`issues.rs:375-377`, `sprint.rs:437-440`, `plan_settled`).
  - **Lower-surface insufficiency**: beginning it falls back to the key with no URL and starts a run on no admitted content (I002). Skipping it without a record leaves `plan_settled` unmet, so the new sprint never settles, and leaves the key selected through `proposed_unbegun` for the rest of the sprint. A separate "ended before the sprint" predicate in `plan_settled`, `proposed_unbegun` and the sprint views would repeat in three readers what one history entry gives the existing reader `sprint_issues`.
  - **Subtraction result**: the new sprint either starts a run without an admitted snapshot or never settles.
- **Addition**: `IssueDetail.live`
  - **Current evidence**: AC-067 (cancel an issue that has not ended) with AC-079 (a held run's page in its earlier sprint shows held). The dashboard offers cancel for held, and the request names only the key.
  - **Lower-surface insufficiency**: the page cannot tell a history entry from the working record by its `now`, which shows held in both.
  - **Subtraction result**: an earlier sprint's held page offers a cancel that stops the current run.
- **Addition**: `ended_at` (replaces `merged_at`, net zero fields).
  - **Current evidence**: the ended time on a run's page. The event-log lookup by key returns the latest run's time.
  - **Subtraction result**: an earlier run's page shows the later run's end time.

### Data Contracts

#### History entry
```yaml
Contract: history/<sprint>/<key>.json
Input:
  Type: IssueRecord (same schema as issues/<key>.json)
  Preconditions: record.sprint is Some(sprint); the record has ended (merged, dropped) or is held and being carried out of <sprint>
Output:
  Guarantees: file name is the record's key; release_due is false
  On Error: write failure is returned from release_issue as an Err and settled (release stays due); a record without a sprint is Corrupt
Invariants:
  - Written only by the daemon (keep_in_history)
  - At most one working record per key; history entries per key are one per sprint
```

#### Dashboard API
```yaml
Contract: GET /api/v1/issues/{key}?sprint=<id>, GET /api/v1/issues/{key}/prototype?sprint=<id>
Input:
  Preconditions: sprint optional; when given, must equal a known sprint id, else 404 "No such issue."
Output:
  Type: IssueDetail (+ sprint: string | null, live: boolean, begunAt: string) / HTML
  Guarantees: the detail describes the run of record.sprint; launches, cost, path, requirements and findings come from that sprint's launches of the key; decision is set only when live; prototype is set for a history entry only while its copy exists, and the prototype route serves that copy
Contract: POST /api/v1/issues/{key}/cancel
Input:
  Body: { words: string, begunAt: string }  (begunAt: the begun_at of the run the page showed)
Output:
  Guarantees: 202 only when the working record's begun_at equals begunAt and it has not ended; else 409 "<key> has already ended" (or "<key> is not an issue of this factory"). The queued request keeps begun_at, and the daemon acts on it only while it still matches; the dashboard offers it only when live
Contract: GET /api/v1/sprints
Output:
  Type: EndedSprint { ..., issues: SprintIssue[] } with SprintIssue { key, title, ending: Ending }
```

#### LaunchStart
```yaml
Contract: launches.jsonl start line
Output:
  Guarantees: an issue item's line has sprint = the issue record's sprint at launch; a sprint item's line is unchanged
```

#### Run attribution of events and decisions
```yaml
Contract: events.jsonl line, decisions/<id>.json
Output:
  Guarantees: an event line naming an issue that has a working record carries "sprint": record.sprint unless the writer set one; issue-begun carries the sprint the record begins in; a release's off-the-loop cleanup-error carries the released record's sprint; an issue decision's sprint is record.sprint when it is made
  Consumers: the sprint download selects by sprint; the issue download selects by issue; resume_sprint and file_sprint_step select decisions with issue == None and sprint == id; FactEvent and other readers ignore the added field
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| record.sprint | IssueRecord → history path | transformed | directory name `history/<sprint>/` | `record_names("history/<id>")` for a known sprint id | Sprint ids are `%Y%m%d-%H%M%S` |
| record.sprint | IssueRecord → LaunchStart.sprint | preserved | JSON string | `l.sprint.as_deref() == Some(id)` | New for issue launches |
| record.sprint | IssueRecord → event line `sprint`, DecisionRecord.sprint | preserved | JSON string | `text_of(v, "sprint") == id`; `d.sprint == id` | New for issue lines and issue decisions |
| record.begun_at | IssueRecord → `prior_runs`, Preview check, run installation | preserved | RFC 3339 string | parsed with `jiff::Timestamp`; compared with a launch's `started_at`, a `Planned` event's `at` and a Slack `ts` (seconds since the epoch) | `""` reads as the earliest time |
| record.begun_at | IssueRecord → `IssueDetail.begunAt` → cancel body `begunAt` → `CancelRequest.begun_at` | preserved | the same string, compared byte for byte | equal to the working record's `begun_at`, else refused or dropped | |
| IssueDetail.live | API → dashboard | preserved | JSON boolean | gates the cancel control | |
| sprint | dashboard URL → API query | preserved | `?sprint=<id>` | matched against known sprint ids; unknown is 404 | Dashboard reads it with `useSearchParams` |
| IssueDetail.sprint | API → dashboard | preserved | JSON string or null | used for the runs fetch and the prototype link | |
| record.title, stage, canceled, Requirements output | history entry → SprintIssue | transformed | `{key, title, ending}` | `Ending` from the existing `ending(record)` | Title from the selected snapshot at sprint start (issue-filter-design.md:106) |

### State Transitions and Invariants

```yaml
State Definition:
  - Working: issues/<key>.json exists; the key is selected; sources/issues/<key>.md is the run's selected content (or absent)
  - Ended, release due: working record in Merged/Dropped with release_due = true; the key is selected; no snapshot
  - History: history/<sprint>/<key>.json exists, no working record; the key is not selected unless proposed_unbegun; any snapshot was written by intake after the run
State Transitions:
  Working → ending fact → run's snapshot removed → ending save → Ended, release due
  Working → ending fact → snapshot removal fails → Err, nothing saved → Working in its previous stage (the fact comes again; the second failure in a row stops a stage that can stop)
  Ended, release due → release_issue finishes → History
  Ended, release due → release returns early → Ended, release due (retried every pass)
  Ended, release due → a run-file removal fails → cleanup-error, the release goes on → History
  Ended, release due (sprint A) + approved in sprint B → unchanged; start_sprint_issues skips it until History
  History (no snapshot) + planned in approved sprint B → history/B entry with the earlier outcome; no run; B counts it settled; the key leaves selection
  Working (Held, sprint A) + planned in B + merged or canceled before approval → Ended, release due → History (A) → history/B entry as it ended; no run
  History → tracker reports open → judged on current content (in Proposing: published once proposing ends) → candidate → approved proposal → leftover run files removed → Working (new record, new sprint, new begun_at)
  History + approved proposal → leftover run-file removal fails → unchanged; settle_sprint logs it, the next pass retries, a second failure in a row stops the sprint
  Working (Held, sprint A) → carried into sprint B → Working (sprint B) + History entry in A
System Invariants:
  - selected(key) is true exactly for a key with a working record, or one in the current sprint's plan with no record of the current sprint
  - A snapshot of an ended key under sources/issues/ was written by intake after its run ended; no proposal reads content a run selected once that run has ended
  - A run begins only from a snapshot intake wrote after the key's earlier run (or, for a key that never ran, from the snapshot it was proposed from); a planned key with no working record, no snapshot and a history entry is filed under the sprint as it ended and begins nothing
  - A record that says Merged or Dropped never has its run's snapshot; a record whose run's snapshot remains says what it said before its ending fact
  - sprint_issues(id) contains each planned issue of the running sprint once begun, whether working or in History
  - A working record's sprint changes only at a held carry-over; an ended record is filed under the sprint it ended in
  - A key's runs do not overlap: a new working record begins only after the earlier one left issues/ and none of the key's run files is left
  - A cancel acts only on the run whose begun_at it names
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Infrastructure | history write fails | `write_record` Err in release_issue | Returned and settled as today's release failure; the record stays due and the release is retried | The issue is not a candidate and no new run of it begins until the move succeeds; the owner sees `operation-failed` on the events page |
| Infrastructure | removing the run's snapshot fails | io Err in `remove_run_snapshot` | `apply_with` returns `Err` before the ending save; the record keeps its stage. The fact comes again: `observe_pull` re-reads the merge on every pass, `reconcile` refiles a `requirements` or `exception` step, and `take_cancels` re-applies `Fact::Canceled` while `record.canceled` is set, paused or not. Each failure is an `operation-failed` of its caller's operation, and the second in a row stops an issue whose stage can stop | No proposal reads the ended run's content. The issue ends on the first pass after the file can be removed. The owner is told when the issue stops. A Held issue cannot stop, so a merge that cannot be applied shows only as repeated `operation-failed` events, and the issue stays Held |
| Infrastructure | removing a plan, task or comment file fails at release | io Err in `remove_run_files` | One `cleanup-error` naming the issue and path; the release goes on and moves the record | The file is left until the key is begun again; the owner sees the error on the events page |
| Infrastructure | removing a leftover run file fails at begin | io Err in `begin_issue` | `settle_sprint("beginning <key>")`: logged, retried next pass, a second failure in a row stops the sprint (existing stop decision and resume) | The key is not begun until the file is removable; the owner is asked through the sprint's stop |
| Validation | cancel for a run that is not the working record | `begun_at` mismatch in `request_cancel` or `cancel_issue` | 409 "<key> has already ended"; a queued one is dropped | The current run continues |
| Infrastructure | keeping the prototype copy fails (release or carry-over) | io Err | `cleanup-error` event, the step goes on (existing pattern) | That sprint's page shows no prototype (`prototype` is reported only while the copy exists) |
| Invariant | record without a sprint at release | `keep_in_history` | `StoreError::Corrupt` surfaces through settle | Visible in events; not reachable through the daemon (Standards) |
| Validation | unknown `sprint` query | `run` returns None | 404 | "No such issue." |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice, risk first.
**Selection Reason**: The riskiest premise is that moving the record at release leaves the sprint flow working (settlement, dependencies, no re-begin) and makes intake take the issue in. That slice is observable through daemon integration tests before any dashboard work. The dashboard slice depends on the history readers and the launch sprint.

### Technical Dependencies and Implementation Order

1. **History store and release move** (`records.rs` history functions and `proposed_unbegun`, the snapshot removal before the ending save in `apply_with`, the cancel retry and the per-key settle in `take_cancels`, `release_issue`, `keep_prototype` with its directory, `remove_run_files` at release and at begin, `begin_issue` with its sprint, `ended_at`, `begun_at`)
   - Technical Reason: every other change reads what this writes.
   - Prerequisites: none.
2. **Intake and sprint flow** (`selected`, `forget_closed_sources`, `sprint_issues` in `start_sprint_issues` with the skip of an ended record of another sprint, the filing of a key whose run ended before the sprint, and the begin settled per key, `plan_settled`, `unmerged_dependencies`, held carry-over copy with its prototype, launch sprint, event and decision sprint with the off-the-loop deletion's owner fields, `resume_sprint` and `file_sprint_step` selecting sprint decisions, `prior_runs` scoped to the run)
   - Technical Reason: the GH-81 outcome (reopen is taken in) and the regression risk (sprint never settles) live here.
   - Prerequisites: 1.
3. **History readers and API** (`ended_sprints`, `issue_detail` with `items_of`, `live` and `begunAt`, `prototype_html`, `launch_context` with the run's installation for `launch_rows` and `launch_detail`, `overview`, `Subjects`, `download` by sprint, `request_cancel` and `cancel_issue` matching the run, `preview`, `expose`, server `?sprint=` and the cancel body)
   - Prerequisites: 1, 2 (launch, event and decision sprint).
4. **Dashboard** (types, SprintsView issue list, IssuePage/PrototypePage sprint parameter, IssueView cancel only when `live`, `cancelIssue` sending `begunAt`, client, stories/fixtures)
   - Prerequisites: 3.
5. **Agent step and documents** (facts.md § Inputs as Selected Design §8 states it, the comment on the sprint-plan refs; the merged designs listed in Selected Design §12 were updated with this design, and any statement the implementation changes is corrected there)
   - Prerequisites: 1. The owner authorized the facts.md change and left its wording to the work (`sources/answers/GH-81-spec-47.md`). It is a `changes to the instructions Oven Spring gives its agents` change, so a person reviews it before merge.

### Migration Strategy

None. The owner's words: "State written by earlier versions needs no migration and no compatibility." Records that ended before this change stay in `issues/` and keep their issue selected. Issue launches, events and decisions logged before it have no sprint, and they drop out of per-sprint counts and sprint downloads. Records begun before it have no `begun_at`, read as the earliest time.

## Security Considerations

- **Authentication & Authorization**: N/A. No new entry point. The dashboard's existing local access rules apply to the added query parameter.
- **Input Validation**: The `sprint` query parameter selects a file path. `run` accepts only a value equal to a known sprint id (current or under `sprints/`), so no path traversal is possible. `key` is handled as today (`records::issue` file-name check).
- **Sensitive Data Handling**: History entries hold the same data as today's kept records. Downloads keep their existing secret masking.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Tracker (GitHub/Linear) | Yes (`RecordingTracker`) | External I/O; reopen is simulated by reporting the issue open again |
| GitHub API | Yes (existing fakes) | External I/O |
| git, state directory, daemon tick | No | The record move, file removals and branch reuse are the behavior under test |

### Data Layer Testing Strategy

- **Schema dependencies**: `IssueRecord` (`crates/daemon/src/issues.rs`), `SprintState` (`crates/core/src/sprint.rs`), `LaunchStart` (`crates/daemon/src/records.rs`).
- **Test data approach**: integration tests drive `Daemon::tick` on a temporary state directory, as the existing `crates/cli/tests/*_int.rs` do.
- **Mock limitations acknowledged**: none beyond the tracker and GitHub fakes.

### Integration Verification Points

- `crates/cli/tests/issue_cleanup_int.rs`: after drop, cancel, requirements close and merge, `issues/<key>.json` is absent and `history/<sprint>/<key>.json` and `.html` are present, the `.html` in a sprint whose `history/<sprint>/` did not exist before, and `GET /issues/{key}/prototype?sprint=` serves it; a release that waited (left by a stop, preview lock) moves the record on a later pass; plan, task and comment files are gone; the issue's `sources/issues/<key>.md` is absent once the record says Merged or Dropped, also when the release waits. With that removal made to fail (a non-empty directory in the file's place), the record keeps its stage in each ending case, and each attempt records `operation-failed`. For a cancel, the record keeps `canceled`, and the issue is dropped on the first pass after the path is removable. For a merge, the merge is applied on that pass. For a requirements `close`, the step is filed again. A second cancel in the same pass's request set is still applied; with a comment source made unremovable, the release records one `cleanup-error` naming the issue and that path and still moves the record to history; existing assertions on `prototypes/` move to the history path.
- `crates/cli/tests/intake_int.rs`: replace the "any record" selection tests. With a filter command that records each run and admits: an issue merged and closed in a running sprint has no snapshot once its record says Merged, even though the running sprint's plan names it; released, then reported open again, it gets a fresh filter run, its snapshot from the current body, and a `tracker-issues` event listing it. A key in the plan without a record stays selected. The I002 case: an issue dropped in sprint A, still reported open, its body then changed while the filter command blocks (verdict pending); end sprint A so that the next sprint enters Proposing and its sprint-plan item is filed. Run it once with A's release finished and once with it held (a recovery under way). In both, when the sprint-plan item is filed, `sources/issues/<key>.md` is absent and the published open list omits the key, so the planner cannot select A's content. With the release finished, the filter's admitting verdict on the changed body leaves the snapshot unpublished until proposing ends, and then the snapshot holds the changed body; with the release held, no filter run starts for the key until the release finishes. After a proposal names the key, its snapshot is no longer rewritten. A third case: a held issue's snapshot removal made to fail and its pull request merged. The record stays Held and `operation-failed` is recorded on each pass. On the first pass after the path is removable, the merge applies.
- `crates/cli/tests/sprint_int.rs`: the sprint settles after its issues are released; a dependent of a merged same-sprint issue starts; re-running `start_sprint_issues` does not re-begin a released issue; a dropped issue reopened and approved in the next sprint gets a new record (`issue-begun`) on the kept branch; with A's release held (a recovery under way) and the key approved in sprint B, the record keeps sprint A, the release files it under `history/A/`, and the next pass files it under `history/B/` as it ended with no `issue-begun`; the reviewer's I002 case, with a filter command that drops the changed body: a held issue of sprint A is carried into B's plan, its pull request is merged by the owner after `PlanDone` and before approval (and, in a second run, during the planner's run, while the sprint-plan item is doing), the release finishes, and the tracker reports the issue open with changed content; on approval, no `issue-begun` is logged, `issues/<key>.json` and `sources/issues/<key>.md` stay absent, no filter run starts for the key before B files it, `history/B/<key>.json` says Merged, and B reaches `IssuesSettled` once its other issues end; after that, the key is judged by the filter on its current content, which drops it; a held issue carried over stays listed as held in the earlier sprint, with its prototype copy. With a run file of the key left and made unremovable, an approved key is not begun, `operation-failed` names the sprint, the other keys begin, and a second failing pass stops the sprint; once the file is removable and the sprint resumed, the key begins with none of the earlier run's plan, task or comment files. A resumed sprint leaves an issue's pending Spec decision of that sprint open, and the sprint-plan item names no answer of an issue decision.
- `crates/cli/tests/issue_flow_int.rs`, next to the replacement-plan tests (`priorExecution`): a key whose earlier run's `implement` failed is begun again; its first `decompose` with no task file is stuck, a large first plan gets review units, and its `work-plan` item has no `priorExecution`.
- `crates/cli/tests/dashboard_int.rs` (plus the events and export tests): `/sprints` lists issues with titles and endings, and launches and cost include issue launches; for a key worked in A and then B with distinct requirements outputs and findings and a pending decision for B, `/issues/{key}?sprint=A` shows A's outcome and findings, no decision and `live: false`, `/issues/{key}?sprint=B` shows B's with the decision and `live: true`, and `/launches` rows and the drawer of A's launches carry A's record; with A having installed a replacement plan that reuses a task path, A's launch before the replacement shows no task number, A's launch after it shows the replacement's number and count, no launch of A shows B's, and A's task names are absent once A has ended; `/issues/{key}` returns the latest run; an unknown sprint is 404; the events issue filter names ended issues; the exports of A and B each hold only their own launches, `issue-begun`, fact events, decisions, approvals and release `cleanup-error`s (an off-the-loop deletion failure of A logged while B works included), and the issue export holds both; cancel of an ended issue says "has already ended"; a cancel posted with A's `begunAt` while B works is refused with "has already ended", and one queued for A whose take-up comes after B began leaves B running.
- `crates/cli/tests/owner_channel_int.rs`: with a key merged in sprint A, reopened and begun in sprint B, a plain reply under A's Ready to merge notice files a turn whose targets show the key Merged with no assignments; a lead output that corrects the key is reported as ended and files nothing, and B's items are unchanged. A reply under B's own notice still lists B's assignments.
- Slack Preview, next to the existing preview tests (`crates/cli/tests/issue_cleanup_int.rs`, `owner_channel_int.rs`): a press on a message posted before the working record's `begun_at` replies "<key> has ended, so there is nothing to preview" and starts no app.
- Dashboard Vitest/stories for `SprintsView` (issue list with links) and `IssuePage`/`IssueView` (sprint parameter; no cancel when `live` is false, cancel on a live held run, the cancel request carrying the shown run's `begunAt`).
- `factory/steps/facts.md` § Inputs directs the agent to `history/<sprint id>/` for ended and carried-out issues and to `issues/` for one still worked on or held, checked in the person's review of the file; `factory/steps/sprint-plan.md` is unchanged.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: after an issue's work ends and its release finishes, no working record exists and intake treats the open issue as a candidate. Every view of past work shows the same issues, titles, outcomes, launches and cost per sprint as before for an issue worked in one sprint, and a separate, complete view per sprint for an issue worked in two.
- **Verification method**: daemon integration tests through `Daemon::tick` and the dashboard API, comparing responses with literal expected values.
- **Verification timing**: after slice 2 for the flow, after slice 3 for the views.

### Early Verification Point

- **First verification target**: one sprint with two issues, B depending on A, and a filter command that records each run and admits. A merges, its tracker issue closes, and it is released; B starts; B is dropped and released; the sprint settles; A is reported open again on the next poll.
- **Success criteria**: `issues/` empty, `history/<sprint>/{A,B}.json` present, `IssuesSettled` reached, A's snapshot gone once its record says Merged, then a new filter run recorded for A, A's snapshot present and a `tracker-issues` event whose `open` lists A.
- **Failure response**: if any working-record reader still needs the record after release, return to the Selected Design (move point or the reader's source) before building the views.

### Output Comparison

- **Comparison input**: the existing `dashboard_int.rs` fixture `ended_sprints_come_back_newest_first_with_their_results`, and the issue page tests, run against state produced by the new release.
- **Expected output fields**: ended sprint id, purpose, key results, agreements, per-outcome issue keys (now from `issues[].ending`), launches, cost, uncosted; issue page title, tracker, pullRequest, canceled, scale, path states, findings, launches, cost.
- **Diff method**: JSON field comparison with the expected literals in the existing tests (outcome key lists are compared through `issues`).
- **Transformation pipeline coverage**: snapshot → `TrackerIssue::heading` → `begin_issue` title → history entry → `SprintIssue.title` and `IssueDetail.title` carry the same title and URL.

## Design Boundaries

- **Intentional limitations**:
  - Records that ended before this change stay in `issues/` and keep their issue out of intake (no compatibility, the owner's words).
  - The issue download (`issue:<key>`) covers every run of the key. Intake's events about a key with no working record (`filter-dropped`, filter errors) carry no sprint, so they appear in the issue download and not in a sprint's.
  - A key whose record ended before this change (no `release_due`) is never released, so a proposal of it is skipped at sprint start and does not begin (no compatibility, the owner's words).
  - A held carry-over is one run across two sprints: `prior_runs`, the Preview check and the cancel see it whole, while the pages and downloads split it by sprint.
  - Activity shows no task names for a run that has ended: its task files are removed at release, and AC-079 lists launches and cost, not task names. Task numbers and counts stay.
  - An issue whose release is still due is not a candidate: its record has not left `issues/` (AC-074 starts candidacy there), and no planner reads a snapshot of it: it was removed before the record said the run ended. It becomes a candidate on the first intake pass after its release finishes.
  - A held run the plan carries forward that ends before approval, merged or canceled by the owner, or an ended run brought back by the owner's reply while its release was still due, begins no run in the new sprint; the sprint lists it with its earlier outcome (Selected Design §4), as today. Once filed, the issue is judged on its current content like any candidate, so a reopened one can be proposed again.
  - Candidacy of a Linear issue left in a started state follows the tracker (someone else's), as AC-074 says.
  - A thread under an earlier run's message reaches only that run. The owner corrects a later run of the same key from that run's own messages or with a mention. While a turn in the earlier run's thread is under way, the key's finished work still waits, as for any turn about the key. The hold matches by key, and it lasts one turn.
- **Existing extension points used**: `release_issue` (the move), `Store::remove_record`, `records::issue`/`issues`, `start_sprint_issues`.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A working-record reader missed in this design needs an ended record (for example a test helper or a server route) | Medium | Low | Early verification point; `rg "records::issue|self.issue\(|self.issues\("` reviewed against the Fact Disposition rows during implementation |
| The snapshot cannot be removed for a Held issue whose pull request the owner merged | Low | Very low | The issue stays Held, which the planner excludes, and the merge is applied on the first pass after the file is removable. A Held issue cannot stop, so the failure shows as `operation-failed` on each pass rather than as a stop |
| An agent reading `issues/` for ended issues in a step not listed here | Low | Low | `rg "issues/" factory/` shows only sprint-plan.md and facts.md (checked at design time); sprint-plan.md needs no change (Selected Design §8) |
| A key-only reader of items, events or decisions missed here mixes two runs | Medium | Low | `rg "issue.as_deref\(\) == Some|\.issue == |items_of|fact_events"` in `crates/daemon/src` reviewed against Selected Design §§10–11 during implementation; the two-run dashboard_int fixture |

## References

- `docs/prd/issue-intake-filter-prd.md` AC-074, SC-6; `docs/prd/dashboard-progress-prd.md` AC-044, AC-079; `docs/prd/record-export-prd.md` AC-046; `docs/prd/factory-recovery-prd.md` AC-067
- `docs/design/issue-cleanup-design.md`, `docs/design/issue-filter-design.md`, `docs/design/factory-core-design.md`, `docs/design/replacement-work-plan-design.md`, `docs/design/owner-interface-design.md`, `docs/design/owner-replies-design.md` (updated with this design, Selected Design §12)
- Review findings I001–I009 (`state/sources/handoffs/20261130-010022-design-GH-81-correction_findings.json`) and their remaining questions (`state/sources/handoffs/20261130-070141-design-GH-81-correction_findings.json`, `state/sources/handoffs/20261130-071226-design-GH-81-correction_findings.json`, `state/sources/handoffs/20261130-071815-design-GH-81-correction_findings.json`, `state/sources/handoffs/20261130-073101-design-GH-81-correction_findings.json`, `state/sources/handoffs/20261130-073609-design-GH-81-correction_findings.json`)
- Cross-document findings Conflict-001 to Conflict-011 and Candidate-001 (`state/sources/handoffs/20261130-074426-design-GH-81-correction_findings.json`)
- The owner's answer on the facts step: `state/sources/answers/GH-81-spec-47.md`
- Codebase analysis: `state/outputs/20261130-003959-codebase-analysis-GH-81.json`
