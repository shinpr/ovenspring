# Build test review attribution Design Document

## Overview

After a replan, Build will label repeated test reviews from an earlier plan while keeping their rounds and corrections visible. The daemon already knows when the current plan took effect. Carry that distinction through the overview to the existing sprint work row.

### Referenced UI Spec

Keep the Repeated work row and issue navigation in `docs/ui-spec/dashboard-owner-journey-ui-spec.md` (AC-126) and the Now priorities in `docs/ui-spec/dashboard-information-design.md`.

## Background and Context

### Prerequisite Documents

- `docs/prd/oven-spring-product-wide-prd.md`, Catch up and AC-050. Use English text in the existing overview.
- `docs/prd/dashboard-progress-prd.md`, AC-043, AC-048 and AC-055. Keep one state per issue, accessible text in both themes and local access.
- `docs/prd/dashboard-owner-journey-prd.md`, AC-114 and AC-126, and `docs/design/dashboard-owner-journey-design.md`, phase repetition at line 239. Keep phase history across launches and attribute corrections to their checks.
- `docs/design/replacement-work-plan-design.md`, Requirement Convergence. Use run records alone. Task files can be overwritten.
- `docs/adr/ADR-0001-rust-single-binary.md`, `docs/adr/ADR-0002-embedded-web-dashboard.md` and `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`. Ship the Rust producer and React consumer together and derive the display from existing files.

### Requirement Convergence

- **Outcome** — After Oven Spring replans an issue, developers can tell which test reviews in Build belong to the current plan.
- **Non-Goals** — None stated.
- **Left open by the owner** — None.

### Standards and Assumptions

#### Applicable Standards

- [x] [explicit] Generate dashboard types from Rust via `crates/server/src/types.rs`. Follow the camelCase serialization of `Repetition` in `crates/daemon/src/work.rs`.
- [x] [implicit] Keep wording in `dashboard/src/lib/work.ts`, shared by Now and the running sprint record through `dashboard/src/components/SprintWork/SprintWork.tsx`. Confirmed: Yes (`NowView.tsx`, `SprintRecord.tsx`).

#### Assumed Behaviors

- [x] The overview passes implementation launches to the projection and the loaded fact events to Installed::of. history.rs:installation currently reduces qualifying Planned times to their maximum. Confirmed: Yes (`crates/daemon/src/overview.rs:issue_row` and `work.rs:a_task_file_reused_by_a_replan_keeps_the_earlier_reviews_off_the_new_task`). This allows classification before grouping without additional reads.

#### Quality Assurance Mechanisms

- [x] Adopted — `.github/workflows/ci.yml` offline gate for Rust formatting, Clippy, tests, build and dependency checks. The server type test checks the committed client contract.
- [x] Adopted — `dashboard/package.json` check:all for Biome, formatting, unused code, token and type checks, production build, Vitest and Playwright. Use the focused checks below for attribution.
- [x] Adopted — AC-126 governs retained phase evidence in the daemon and sprint row.

### Problem to Solve

GH-210 reports that repeated “task unknown” entries make earlier reviews look current after replanning.

### Current Challenges

The distinction disappears at **Earlier plan versus unknown task** in the table below. A path can be reused and the browser cannot infer plan membership from a missing number.

### Requirements

#### Functional Requirements

Distinguish earlier test reviews from current work in Build while retaining repeated reviews and corrections.

#### Non-Functional Requirements

Keep the existing one-poll update bound from `dashboard-progress-prd.md` (Performance). Use text in the existing row so the distinction is available without color or interaction.

## Acceptance Criteria (AC) - EARS Format

### Build after replanning

- [ ] **When** Build shows repeated test reviews across a plan replacement, the system shall identify earlier reviews as belonging to an earlier plan and retain known current-plan task numbers, even for reused paths. Each repeated series shall keep its observed round and supported corrections even after another replacement makes both uses of a path earlier work.
- [ ] **If** neither an earlier plan nor a task number can be established, **then** the system shall keep the repeated test review visible as “task unknown”.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|---|---|---|
| Existing | `crates/daemon/src/history.rs`, `crates/daemon/src/work.rs` | Establish launch relation and project review series |
| Existing | `crates/daemon/src/overview.rs`, `crates/server/src/api.rs`, `crates/server/src/types.rs` | Supply scope, serve JSON and generate types |
| Existing | `dashboard/src/api/types.gen.ts`, `dashboard/src/lib/work.ts` | Consume attribution in the check label |
| Existing | `dashboard/src/fixtures/journey.ts`, `dashboard/src/lib/work.test.ts`, `dashboard/e2e/owner-journey.fixture.e2e.test.ts` | Typed examples and visible results |

### Integration Points

`issue_row` calls `repetition` with items in first-launch order for the issue, sprint and current phase. The overview poll supplies the result to `SprintWork.Row` through `standing`.

### Code Inspection Evidence

| File/Function | Relevance |
|---|---|
| `crates/core/src/phase.rs:142-143` | Returns to Build share the phase across Design work |
| `crates/daemon/src/history.rs:installation` | Selects latest parseable Planned for this key since run start, excluding later sprints when both IDs exist |
| `crates/daemon/src/issues.rs:task_request` | Canonical request used by task_of for the first matching path |
| `dashboard/src/app/issue/IssueView.tsx:225` | Supplies empty repetition, outside this display |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| crates/daemon/src/work.rs:Unit | Earlier plan versus unknown task | transform | Split the request fallback so a proven earlier implementation stays separate from unmatched work even with identical text. | crates/daemon/src/work.rs:89-105,144-154,204-210,526-645; crates/daemon/src/issues.rs:1028-1034 |
| crates/daemon/src/history.rs:Installed::after | Evidence for plan membership | transform | Expose strict precedence separately while keeping current-list eligibility and uncertain cases intact. | crates/daemon/src/history.rs:1315-1373,1449-1469; crates/daemon/src/overview.rs:368,498-500; crates/daemon/src/records.rs:143-148 |
| crates/daemon/src/work.rs:repetition | Series identity and counts | transform | Scope earlier request equality to one plan interval. Keep request equality for unmatched work, grouping by check group and unit, same-unit lower-round restart, combined code/security group and linked correction counts. | crates/daemon/src/work.rs:155-210,392-524; docs/design/dashboard-owner-journey-design.md:239 |
| dashboard/src/lib/work.ts:repetitionWords | Visible Build detail | transform | Label earlier series even when alone. Keep current-list numbers after advancement, unknown wording, and the filter of round above one or positive corrections. | dashboard/src/lib/work.ts:49-90,146-183; dashboard/src/lib/work.test.ts:73-111 |

## Design

### Change Impact Map

- Direct changes cover history, work projection and tests, generated types, wording and dashboard test data in Implementation Path Mapping.
- The existing overview carries one additional Boolean per series. Both live sprint views inherit the wording.
- Planning, prompts, run detail, stored records, waiting and ended rows, timing and costs stay unchanged.

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| Installed::after | Three-way launch classification | Replace the work caller | Preserve Run history's strict after rule |
| Repetition | Add earlierPlan | Regenerate types and update literals | Keep every existing field and ship both sides together |

### Architecture Overview

The daemon determines attribution once per implementation. The browser owns only the words.

### Data Flow

Scoped launches + installation times → implementation unit → test review series → overview JSON → checkWords → Build detail.

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|---|---|---|---|---|---|
| Implementation attribution | work.rs | Eligibility Boolean | Classified unit | Replace branch | Reused-path regression |
| Overview to row | work.ts | Nullable number | Number and earlierPlan | Regenerate and consume together | Type parity and Now fixture |

### Main Components

#### Daemon

`history::Installed` owns time evidence. `work::repetition` combines it with the implementation request and `IssueRecord`, retaining the unit through projection.

#### Dashboard

`checkWords(Repetition)` uses the generated type and STEP_NAME. `repetitionWords` supplies the label and count text to active and held rows.

### Selected Design

Deliver one vertical change. Apply **Evidence for plan membership** to the first matching launch of each implementation in the existing pass. In history, share the parsed start comparison with Installation::view so its after flag still means strictly later. Replace the work-facing Boolean with three results as below. Keep Unrecorded eligible without manufacturing a timestamp.

In `history.rs:installation`, retain the qualifying Planned timestamps in chronological order inside Installation. Use the last timestamp for current-list eligibility, installing decompose selection and Run history as today. For an implementation strictly before that last timestamp, return the first Planned time strictly after its start as the end of its plan interval. This works even when the initial installation is missing. Keep the interval end private to daemon grouping.

| Evidence | Result | Unit |
|---|---|---|
| Start strictly before latest installation | Earlier(interval end) | Earlier(interval end, request body), regardless of path |
| Start strictly after latest installation or Unrecorded | Eligible | Task(one-based task_of match) or Unmatched(request body) |
| Start equal to latest installation or unreadable against a recorded installation, Unknown, or missing launch | Indeterminate | Unmatched(request body) |

Only test reviews inherit the latest implementation. Leave the unit absent without one. Apply **Series identity and counts** to these keys. Project the number only for Task and set earlierPlan only for Earlier. Update the Rust task comment to describe any matched task of the current list.

For **Visible Build detail**, use “Test review from an earlier plan” for a test review with null task and earlierPlan strictly true. Keep “Test review of task N” for a number and “Test review, task unknown” for other nulls. Leave all other steps alone.

| Addition | Current evidence | Lower-surface insufficiency | Subtraction result |
|---|---|---|---|
| Separate earlier and unmatched units | Evidence for plan membership and Earlier plan versus unknown task | Failed eligibility includes uncertain launches. A shared request key can replace an earlier series before formatting. | GH-210 becomes ambiguous or AC-126 loses repetition. |
| Interval end in the earlier unit | Replacement tasks can reuse ordinal paths (replacement-work-plan-design.md AC-1 and Assumed Behaviors) | With only the latest installation, identical earlier requests share a unit and a lower round deletes its predecessor. | AC-126 loses a repeated review and its corrections after two replans. |
| earlierPlan and its text | Both unnumbered cases reach the row as null | Existing fields cannot distinguish the two. | Developers still see identical unknown labels after replanning. |

### Data Contracts

#### Phase projection

Input is the record, phase launches and items, and Installed from the overview. Skip preparation, use existing parsed records and match the request containing `Carry out the task in {path}.` only when eligible. Output is ordered Repetition entries, empty without a phase. Unknown attribution preserves the observed series. No request text crosses the boundary.

### Field Propagation Map

All fields travel in `issues[].repetition[]` via `get_overview` and `dashboard/src/api/client.ts` JSON decoding into the generated Overview.

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|---|---|---|---|---|---|
| step | daemon → dashboard | preserved | JSON string, e.g. "test-review" | Compare Step literal | Gate test wording |
| task | daemon → dashboard | preserved | positive integer or null | Use number when present | Current list only |
| earlier_plan → earlierPlan | daemon → dashboard | added | JSON true or false, required | Only literal true with null task on test-review selects earlier wording | False includes unknown and other checks |
| round | daemon → dashboard | preserved | integer or null | null reads as 1 | Actual check round |
| corrections | daemon → dashboard | preserved | integer or null | Show positive counts only | Unknown stays null |

### State Transitions and Invariants

Recompute on every read. A new Planned fact closes the previous plan interval when Build is read again. Already closed intervals keep their original end. A fresh task starts its own series without erasing earlier work. Within a unit retain the maximum round until a lower round restarts it. Count a done response with any apply once per series intersecting its answered outputs. Retries, parallel reviews and multiple findings add no extra correction.

### UI Error State Design

| Component / Screen | Loading | Empty | Error | Partial |
|---|---|---|---|---|
| Now / live sprint | Existing Contact | No repeated detail | Preserve last read with lost-contact indication or Contact before first success | Show supported rounds without unknown counts |

### Client State Design

| State Category | State | Management Method | Sync Strategy | Reset/Clear Behavior |
|---|---|---|---|---|
| Server | Overview | Shell.tsx usePoll | Replace with successful poll | Derive labels anew per row |

### UI Action - API Contract Mapping

| UI Action | API Endpoint | Request | Response | Error Contract |
|---|---|---|---|---|
| Open or refresh Now / running sprint | GET /api/v1/overview | No body | Overview with series above | HTTP 500 on record read failure |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| Incomplete evidence | Malformed fact row | records.rs deserialization | Keep skipping invalid rows and classify against remaining evidence | No inferred earlier status from null alone |
| Correction evidence | Unreadable output or missing answered link | applied and answered lookup | No observed apply for unreadable output. Untraced apply makes all correction counts null. | Retain repeated rounds |
| Read failure | Fact log unavailable | overview error | Propagate through api.rs internal | Existing contact state |

### Existing Data and Work at Upgrade

Read ongoing work from the same launches, facts, items and outputs. No migration, replay or old task file lookup. Reverting producer and consumer together restores the former labels.

## Security Considerations

Keep existing local dashboard access checks (AC-055). Use parsed timestamps and existing request matching internally. Only a Boolean is added to JSON. Render fixed text without exposing bodies, paths or credentials.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---|---|---|
| Installation, grouping and correction outputs | No | Use work.rs fixtures with real output reads and Planned facts |
| Browser network | Yes | Existing dashboard/e2e/support.ts serve supplies typed overview data to the production bundle |

### Data Layer Testing Strategy

Use FactEvent in `crates/daemon/src/records.rs` and the existing work.rs launch and item fixtures. No database dependency. Browser fixtures alone cannot prove attribution.

### Integration Verification Points

Check daemon output, generated type parity and the rendered Now row. Reuse the existing AC-126 browser case with earlier and current repeated tests on the GH-205 Build row. Keep GH-208's code review assertion.

## Verification Strategy

### Correctness Proof Method

- L2 — Run `cargo test -p ovenspring-daemon work::tests`. Extend the reused-path and unknown cases. Cover an indeterminate start and an unmatched later request identical to an earlier one. Verify the latter remains separate. Retain the Unrecorded numbering and correction tests.
- L3 — Regenerate with `OVENSPRING_WRITE_TYPES=1 cargo test -p ovenspring-server the_dashboard_s_api_types_are_generated_from_the_rust_types`, then rerun without the variable. Set earlierPlan false on ordinary fixture and test defaults.
- L2 — From dashboard run `pnpm run test src/lib/work.test.ts`. Check lone earlier wording with null corrections and mixed earlier, numbered and unknown labels. Keep fresh uncorrected first rounds hidden.
- L1 — From dashboard run `pnpm run build` (includes type-check), then `pnpm run e2e owner-journey.fixture.e2e.test.ts -g "Now lets the owner compare"`. Assert both earlier and numbered labels in the same Build row via workRow.

### Early Verification Point

First run the reused-path regression with the second replacement below. Require four separate entries including the corrected third round. If a reused path replaces the earlier series or earns a current number before installation, revisit classification and unit equality before changing the UI.

### Output Comparison

Use the same work.rs reused-path fixture before and after. Compare ordered test-review entries field by field. The 11:00 replacement separates the 10:xx implementations from the 12:xx reuse of task 3. Keep (task, round, corrections) at (null, 2, 1), (null, 3, 2), (3, 1, 0), with earlierPlan true, true, false respectively. This checks launch selection, request matching, applied outputs and answered links together. For that projection compare the visible string literally with “Test review from an earlier plan: round 2 after one correction · Test review from an earlier plan: round 3 after two corrections”. Only the two former unknown labels change.

For the second replacement, extend that input with a 13:00 Planned fact and a 14:00 implementation using the identical task 3 request and a fresh uncorrected first review. Compare ordered (task, round, corrections, earlierPlan) entries against (null, 2, 1, true), (null, 3, 2, true), (null, 1, 0, true), (3, 1, 0, false). The 10:xx and 12:xx uses of task 3 now end at 11:00 and 13:00 respectively. The same two repeated reviews remain visible.

## Design Boundaries

The distinction is relative to the latest recorded installation. Preserve **Series identity and counts** across older plans without reconstructing separate historical task lists. The live sprint record shares SprintWork with Now. No separate history view or new interaction is needed.

## References

- GH-210, Problem
- `outputs/20261216-185900-requirements-GH-210.json`, convergence
- `outputs/20261216-190018-codebase-analysis-GH-210.json`, focusAreas and decisionMaterials
