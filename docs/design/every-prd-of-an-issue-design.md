# Every PRD an issue writes or updates goes through — Design Document

## Overview

An issue that writes or updates PRDs can now name several: the requirements step lists every existing PRD the change alters, and the PRD step writes the new PRD (Large), updates every listed PRD, and reports all of them in `paths` on every run. The PRD review, the owner's one PRD approval and every step after approval, the direct Small implementation included, read the PRDs the latest PRD output reports. The approval is delivered like every other decision, with every PRD shared in its thread by one Slack call. The daemon attaches only PRD files inside the issue's worktree under `docs/prd/`. `design.md` states that, when several PRDs govern the change, their applicable requirements are in scope, including those of governing PRDs the requirement context does not name. Issues that write or update no PRD keep today's behavior.

## Background and Context

### Prerequisite ADRs

- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: step outputs live in the issue record in the state directory. The changed fields (`prdUpdates`, the PRD output's `paths`) stay in those outputs.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the daemon posts and attaches in Slack, from validated step output. The extra attachments are made by the daemon in the same place, and every PRD path it reads is validated first (Selected Design § 7).

### External Resources Used

No project-tier record exists (`docs/project-context/external-resources.md` is absent). The feature uses the existing Slack connection only through `Channel::attach` (`crates/integrations/src/channel/mod.rs:201`), which now takes every file of a request: `files.getUploadURLExternal` and the byte upload per file, then one `files.completeUploadExternal` with every file in its `files` array (already called with a one-entry array, `crates/integrations/src/channel/slack.rs:1012-1047`), under the existing `files:write` scope.

### Requirement Convergence

- **Outcome**: For an issue that writes or updates PRDs, every PRD the issue writes or updates goes through, not just one: all are written or updated, all reach the owner for approval, and all are passed on to the steps after approval, with the initial handoff making clear that their applicable requirements are in scope. (Requirements output `20261130-194254-requirements-GH-86.json`; the owner's answer `sources/answers/GH-86-spec-59.md`: "every PRD the issue writes or updates goes through, not just one: all are written or updated, all reach me for approval, and all are passed on to the steps after approval.")
- **Non-Goals**: Issues that neither write nor update a PRD (the owner's answer: "No. Cover only issues that write or update a PRD.")
- **Left open by the owner**: None

### Standards and Assumptions

#### Applicable Standards

- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`, `cargo deny check`, `cargo machete` `[explicit]` - Source: `.github/workflows/ci.yml:35-40`
- [x] State written by earlier versions needs no migration and no compatibility `[explicit]` - Source: `docs/prd/oven-spring-product-wide-prd.md` § Future / Out of Scope (the owner's words on GH-81). So `prdUpdate` (a string) is replaced by `prdUpdates` (an array) with no reader for the old field.
- [x] Each step output is its source agent's result; the factory adds a field only where it consumes it, and says which `[explicit]` - Source: `docs/design/factory-core-design.md` § Steps (line 384). `prdUpdates` is such a factory field, consumed by the flow and the PRD request.
- [x] Every step file's output examples are checked by accept/refuse samples `[implicit]` - Evidence: `crates/agents/tests/outputs.rs` (`spec_samples`, `document`), `crates/agents/build.rs` compiles `factory/` in - Confirmed: Yes
- [x] Integration tests drive the daemon with fake agents and `RecordingChannel`, which records each attachment `[implicit]` - Evidence: `crates/cli/tests/issue_flow_int.rs:1298-1338`, `crates/cli/tests/support/recording.rs:133` - Confirmed: Yes

#### Assumed Behaviors

- [x] A rerun of a step replaces its earlier output, so what the latest PRD output names is what review, approval and every handoff see - Evidence: `IssueRecord.outputs`, `IssueRecord::output` (`crates/daemon/src/issues.rs`) - Design effect: `prd.md` requires every run to report every PRD of the issue; no second record of them is kept (Selected Design § 4) - Confirmed: Yes
- [x] A PRD rerun happens after review findings (correction, `Operation Mode` `update`) and after an owner's reply to the PRD approval (`Fact::OwnerReplied` runs `Approve::Prd.step()`, a non-correcting run whose output is reviewed afresh before the approval is asked again) - Evidence: `crates/core/src/flow.rs:969-974, 1363`, `crates/daemon/src/owner.rs:62`, `crates/daemon/src/handoff.rs` `Ctx::mode` - Design effect: both reruns receive the latest PRD output's paths as `Existing PRDs` (§ 4) - Confirmed: Yes
- [x] An approved PRD on a Small issue routes directly to `implement`, whose handoff (`executor_scope`, no tasks, no Design Doc) gives `direct_scope` (requirements output) and `governing_sources` (the issue text) and no PRD - Evidence: `crates/core/src/flow.rs:1777-1783`, `crates/daemon/src/handoff.rs:376-399` - Design effect: that branch adds the issue's PRDs to `governing_sources` (§ 9) - Confirmed: Yes
- [x] `Channel::attach` takes one file; Slack's implementation uploads its bytes (`files.getUploadURLExternal`, then a POST to the returned address, which shows nothing in Slack) and shares it with one `files.completeUploadExternal` call whose `files` is an array; three implementations exist (`Slack`, `Unconnected`, `RecordingChannel`, which records `Sent::Attached`) - Evidence: `crates/integrations/src/channel/mod.rs:201, 228-250`, `crates/integrations/src/channel/slack.rs:1012-1047`, `crates/cli/tests/support/recording.rs:133` - Design effect: `attach` takes every file of the request and shares them in one call (§ 8) - Confirmed: Yes
- [x] Every handoff consumer of the PRD output reads it through `handoff::document(record, Step::Prd)`: `requirement_context`, the PRD review's `target`, the PRD step's previous-PRD entry, analysis `prd_path`, work-plan `prd`, `governing_documents`; the approval reads it separately in `owner::document_of` - Evidence: `crates/daemon/src/handoff.rs:98-115, 425-436, 474-501, 554, 750-767`, `crates/daemon/src/owner.rs:314-344` - Design effect: both read `IssueRecord::prd_paths` (§ 4) - Confirmed: Yes
- [x] `ovenspring item set` validates a finished step's output in the store before it is accepted, and knows the item's issue and so its worktree - Evidence: `crates/store/src/lib.rs:385-403` (`agent_set`), `Store::worktree` (`lib.rs:209`) - Design effect: PRD paths are checked there, with the same function the approval read uses (§ 7) - Confirmed: Yes

#### Quality Assurance Mechanisms

- [x] cargo fmt / clippy `-D warnings` / test / deny / machete — Enforces: format, lint, tests, dependency policy — Config: `.github/workflows/ci.yml` — Covers: project-wide — Status: `adopted`
- [x] Step output accept/refuse samples — Enforces: the shapes `ovenspring item set` accepts for each step — Config: `crates/agents/tests/outputs.rs` — Covers: `factory/steps/requirements.md`, `factory/steps/prd.md` — Status: `adopted` (samples updated for `prdUpdates` and a PRD output with several `paths`; the PRD sample's `path` becomes `paths`)

### Problem to Solve

Once an issue's PRD is approved, design, ADR, UI Spec, test design and every document review receive one PRD path as `requirement_context`, and the step files call it the "Exact PRD path". When a change is governed by several PRDs (a feature PRD and the product-wide PRD, after the split in #36), presenting one file in that role lets the recipient treat it as the full requirement scope (GH-86). Upstream of that handoff, only one PRD can be named, written and approved.

### Current Challenges

- The requirements output names at most one PRD to update (`RequirementsOutput.prd_update: Option<String>`, `crates/core/src/output.rs:61-64`), only for Small and Medium (`factory/steps/requirements.md:14,93`). A Large issue cannot name an existing PRD it also alters.
- The PRD step reports one `path` (`factory/steps/prd.md` § In the factory), and its review is defined for one document (`factory/steps/prd-review.md` "You review one PRD per invocation").
- The PRD approval attaches only `path` and ignores `paths` (`crates/daemon/src/owner.rs:314-344` `document_of`); its text speaks of one PRD (`owner.rs:451-456`).
- The PRD paths an agent reports are read and attached with `worktree_of(key).join(path)` and no containment check (`owner.rs:334-335`); the output check confirms only that they are filled (`output.rs:1191-1211`).
- An approved PRD on a Small issue goes to `implement` without the PRD in its handoff (`handoff.rs:388-394`), and `code-review.md:17` and `security-review.md:31` describe `governingDocuments` as Design Docs or a Work Plan.
- Ten step files describe `requirement_context` (and `prd_path`, `prd`) as one PRD path.

### Requirements

#### Functional Requirements

- FR-1: The requirements step can name every existing PRD whose stated behavior the change alters, at any scale (owner: "all are written or updated").
- FR-2: The PRD step writes the new PRD (Large) and updates every named PRD, and reports every PRD of the issue on every run (owner: "all are written or updated").
- FR-3: The PRD review reviews every PRD the PRD output reports, and the owner's PRD approval attaches every one of them (owner: "all reach me for approval").
- FR-4: After approval, every step that receives requirement or governing sources receives every PRD the issue writes or updates, the direct Small implementation and the code and security reviews included (owner: "all are passed on to the steps after approval").
- FR-5: The design handoff makes clear that, when several PRDs govern the change, their applicable requirements are in scope (GH-86 Expected outcome).
- FR-6: An issue that writes or updates no PRD keeps today's route and handoffs (non-goal).

#### Non-Functional Requirements

None beyond the repository checks; the requirements set no quality level, and the change adds no runtime path whose cost differs from today's.

## Acceptance Criteria (AC) - EARS Format

### Naming and routing (FR-1, FR-6)

- [ ] **When** a Small or Medium requirements output proceeds with `prdUpdates` naming one or more PRDs, the system shall run `prd`; **if** `prdUpdates` is empty or absent, **then** the system shall run `implement` (Small) or `codebase-analysis` (Medium) as today.
- [ ] **When** the scope check first finds an issue Large, the system shall run `prd` and ask for the owner's approval of its new PRD and its updates, also after its updates were approved at a smaller scale.
- [ ] `ovenspring item set` shall accept a requirements output whose `prdUpdates` is an array of paths, and refuse one whose `prdUpdates` is a string.

### Writing every PRD (FR-2)

- [ ] **When** the PRD item is filed for a Large issue whose `prdUpdates` names PRDs, its request shall ask both to write the issue's PRD and to update each named PRD, naming every path; **when** it is filed for a Small or Medium issue, the request shall name every path to update.
- [ ] `ovenspring item set` shall accept a PRD output that reports several PRDs in `paths`, each an existing file inside the issue worktree's `docs/prd/`; **if** a reported path, or a `prdUpdates` path of a requirements output, is absent or resolves (symbolic links followed, `docs/prd` itself included) outside the issue worktree's `docs/prd/`, **then** it shall refuse the output and name the path.

### Approving every PRD (FR-3)

- [ ] **When** the PRD approval request is posted for an issue whose PRD output reports two PRDs, the system shall attach both files in the request's thread with one `attach` call.
- [ ] **When** a request's files are attached, the system shall upload each file's bytes and then share every file in one `files.completeUploadExternal` call.
- [ ] The PRD approval shall be delivered as every other decision: saved `pending` on a successful post, with its files attached after it and a failed read or upload logged as a `channel-error`. **If** a PRD fails the containment check, **then** it shall not be read or attached.

### Passing every PRD on (FR-4, FR-5, FR-6)

- [ ] **While** the PRD is approved, the `requirement_context` entry handed to design shall name every path the latest PRD output reports, comma-separated; **if** the issue has no approved PRD, **then** it shall be the requirements output, as today.
- [ ] **While** the PRD of a Small issue is approved, the first `implement` item's `governing_sources` shall name the issue and every path the PRD output reports; a Small issue with no PRD keeps `direct_scope` and `governing_sources` as today.
- [ ] `design.md` alone shall state the scope rule (Selected Design § 10); the other step files shall describe only the PRDs they receive and their fallback (checked by the document review; it is wording, not runtime behavior).

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/output.rs` | `RequirementsOutput.prd_update`; `DocumentOutput.path/paths` |
| Existing | `crates/core/src/flow.rs` | `requirements_done` routes on `prd_update` |
| Existing | `crates/daemon/src/issues.rs` | `request_text` `Step::Prd` |
| Existing | `crates/daemon/src/issues.rs` | `IssueRecord::prd_paths` beside `design_path()`; `read_output` checks PRD paths |
| Existing | `crates/daemon/src/handoff.rs` | `document` for `Step::Prd`, `requirement_context`, `executor_scope`, the `FixCi`/`MergeBase` entry name, `Ctx::author` `Document::Prd` |
| Existing | `crates/daemon/src/owner.rs` | `send_decision`, `document_of`, the PRD approval text |
| Existing | `crates/store/src/lib.rs` | `agent_set` output check; `Store::open_prd` |
| Existing | `crates/integrations/src/channel/{mod,slack}.rs` | `Channel::attach` takes every file of a request; Slack shares them in one `files.completeUploadExternal` |
| Existing | `crates/cli/tests/support/recording.rs` | `attach` records every file of a call |
| Existing | `factory/steps/{requirements,prd,prd-review,design,design-review,adr,adr-review,ui-spec,ui-spec-review,plan-review,test-design,work-plan,codebase-analysis,ui-analysis,quality,code-review,security-review}.md` | Input/output wording |
| Existing | `docs/prd/issue-design-and-implementation-prd.md` (AC-061), `docs/ui-spec/oven-spring-ui-spec.md` (line 491, M-11), `docs/design/factory-core-design.md` (line 98, step table), `docs/GUIDE.md:143` | Product documents stating one PRD |
| New | none | |

### Integration Points

- **Integration Target**: the flow's PRD route and the PRD approval in Slack.
- **Invocation Method**: unchanged; the flow reads the requirements output, the daemon files items, builds handoffs and posts decisions as today.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/core/src/output.rs:169-184` `DocumentOutput` | existing multi-path field, reused |
| `crates/daemon/src/handoff.rs:98-105` `document` | single reader of document outputs for every handoff |
| `crates/daemon/src/handoff.rs:376-399` `executor_scope` | direct Small implementation handoff |
| `crates/daemon/src/owner.rs:268-344` | posting, attaching and reading the approved document |
| `crates/store/src/lib.rs:385-403` `agent_set` | where a finished output is checked |
| `factory/steps/adr.md:60-68`, `adr-review.md:16` | existing batch pattern: one step, one review, `paths`, comma-separated `target` |
| `crates/core/src/flow.rs:2471-2499` | flow test of the PRD update route |
| `crates/cli/tests/issue_flow_int.rs:1298-1338` | integration test of the PRD attachment |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/core/src/output.rs:RequirementsOutput.prd_update | Requirements output contract naming PRDs to update | transform | `prd_update: Option<String>` becomes `prd_updates: Vec<String>` (`prdUpdates`, default empty), allowed at every scale; the flow routes Small/Medium/Unresolved to `prd` when it is non-empty; Large always runs `prd`. The flow test and output samples move to the array. | crates/core/src/output.rs:61-64; factory/steps/requirements.md:14,93; crates/core/src/flow.rs:1147-1149; crates/daemon/src/issues.rs:906-912 |
| crates/daemon/src/issues.rs:request_text Step::Prd | PRD request and inputs name the PRD(s) to write or update | transform | The request names every path of `prdUpdates`, and for Large also asks to write the issue's PRD. The previous-PRD entry becomes `Existing PRDs` (all paths of the PRD output, reruns). | crates/daemon/src/issues.rs:906-912; crates/daemon/src/handoff.rs:499 |
| factory/steps/prd.md:Output | PRD step writes and reports one PRD | transform | One run writes the new PRD (Large) and updates each named PRD, and every run, rerun included, reports every PRD of the issue in `paths`. | factory/steps/prd.md:10, 27-33 (Operation Mode create\|update, one Existing PRD) |
| crates/daemon/src/handoff.rs:document | path vs paths precedence | preserve | The `path`-else-`paths` rule stays for every other document output. For `Step::Prd`, `document` returns `IssueRecord::prd_paths(Step::Prd)` joined with ", ". | crates/daemon/src/handoff.rs:98-105; factory/steps/adr.md:60-68 |
| crates/daemon/src/owner.rs:document_of | Owner approval shows the PRD | transform | `document_of` reads every PRD of the latest PRD output through `Store::open_prd`, or the Design Doc, and `send_decision` shares them in one `attach` call. Delivery is otherwise unchanged. Still one decision (`Approve::Prd`). | crates/daemon/src/owner.rs:268-344, 451-456; docs/ui-spec/oven-spring-ui-spec.md:499 (M-11: "the PRD attached in the thread"); crates/cli/tests/issue_flow_int.rs:1298-1338 (asserts the attachment `ACME-130-prd.md`) |
| crates/daemon/src/handoff.rs:executor_scope | Direct Small implementation sources | transform | A planned issue's item without a task, and the no-task, no-Design-Doc branch, add every PRD to `governing_sources` while the PRD is approved; `direct_scope` unchanged. | crates/daemon/src/handoff.rs:388-394; crates/core/src/flow.rs:1777-1783 |
| factory/steps/{code-review,security-review}.md:governingDocuments | Reviews of the implementation receive the approved PRDs | transform | Code unchanged (`governing_documents` already includes `document(Prd)`); the Inputs line names the PRDs the issue writes or updates among the governing documents. | crates/daemon/src/handoff.rs:425-436; factory/steps/code-review.md:17; factory/steps/security-review.md:31 |
| crates/daemon/src/handoff.rs:requirement_context | Requirement source handed after approval | transform | The value stays `document(Prd)` (now every PRD, comma-separated) or the requirements output. The step files' Inputs line describes that value; `design.md` also states the scope rule (§ 10). | crates/daemon/src/handoff.rs:107-115, 479, 503, 515, 783; factory/steps/{design,design-review,adr,adr-review,ui-spec,ui-spec-review,prd-review,plan-review}.md Inputs ("Exact PRD path, or the orchestrator's unchanged convergence record only when there is no PRD"); factory/steps/test-design.md:13 |
| crates/daemon/src/handoff.rs:Ctx::inputs CodebaseAnalysis/UiAnalysis | Analysis steps receive the PRD | transform | Code unchanged; `prd_path` in `codebase-analysis.md` and `ui-analysis.md` is described as the PRDs the issue writes or updates, comma-separated. | crates/daemon/src/handoff.rs:752-767; factory/steps/codebase-analysis.md:17-20; factory/steps/ui-analysis.md:11-15 |
| factory/steps/prd-review.md:Inputs | PRD review of several PRDs | transform | One review run reviews every PRD together; `target` is "The issue's PRD paths, comma-separated", as `adr-review.md` words its batch. | factory/steps/prd-review.md:9,17 ("one PRD per invocation", target "Exact artifact path for one document"); factory/steps/adr-review.md:16 (ADR batch target "comma-separated") |
| docs/prd/issue-design-and-implementation-prd.md:AC-061 | Recorded product contract for PRD updates | transform | AC-061 says the PRDs an issue writes or updates (one or several) are written or updated, reviewed and approved together, and handed to the work after approval; factory-core-design line 98 and the step table name `prdUpdates` and several PRDs. | docs/prd/issue-design-and-implementation-prd.md:18; docs/design/factory-core-design.md:98, 388-390, 420, 450 |

## Design

### Change Impact Map

```yaml
Change Target: the PRD route of the issue flow
Direct Impact:
  - crates/core/src/output.rs: RequirementsOutput.prd_updates
  - crates/core/src/flow.rs: requirements_done routing condition
  - crates/daemon/src/issues.rs: IssueRecord::prd_paths; request_text Step::Prd; read_output checks PRD paths
  - crates/daemon/src/handoff.rs: document() for Step::Prd; executor_scope direct branch; "Existing PRDs" entry label
  - crates/daemon/src/owner.rs: document_of returns every file, shared by one attach call; PRD approval text
  - crates/integrations/src/channel/{mod,slack}.rs: Channel::attach takes every file and shares them in one call
  - crates/store/src/lib.rs: Store::open_prd; agent_set checks PRD paths of the requirements and PRD outputs
  - crates/cli/tests/support/recording.rs: attach records every file of a call
  - factory/steps/*.md listed in Implementation Path Mapping: wording
  - docs: AC-061, UI Spec line 491 and M-11, GUIDE.md:143; factory-core, owner-interface and replacement-work-plan designs (§ 11)
Indirect Impact:
  - Every handoff built from document(Step::Prd): values now include every PRD the output reports
No Ripple Effect:
  - Issues with no PRD: route, requirement_context (requirements output), executor_scope and governing_documents unchanged
  - Other document outputs: the path-else-paths rule of handoff::document (ADR batch, Design Doc, UI Spec, Work Plan)
  - Flow states and approvals: one Approve::Prd gate, prd_approved flag
  - Decision delivery other than the attached files, answers, events and reminders
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `RequirementsOutput.prd_update: Option<String>` (`prdUpdate`) | `prd_updates: Vec<String>` (`prdUpdates`, `#[serde(default)]`) | Yes | None (earlier state needs no compatibility) |
| `handoff::document(r, Step::Prd)`: the PRD output's `path` else `paths` | `r.prd_paths(Step::Prd).join(", ")` | No | Identical for an output that names its one PRD |
| `owner::document_of -> Option<(String, String)>` | `-> Vec<(String, String)>` | No (private) | — |
| `Channel::attach(&self, thread, name, content)` | `attach(&self, thread, files: &[(String, String)])` (name, content per file; every file shared in one call) | Yes (three implementations) | Slack: one upload per file, then one `files.completeUploadExternal` with every file; `Unconnected` errors as today; `RecordingChannel` records one `Sent::Attached` per call, with every file |
| Step-file Inputs `requirement_context`: "Exact PRD path, ..." | text in § 10 | No | — |
| PRD step output `path` | `paths` (every PRD, every run) | No | `path` still parsed; a PRD output's `path` and `paths` both count |

### Selected Design

The ADR batch pattern applied to PRDs: one PRD step run, one PRD review run, one approval, `paths` in the output. The latest PRD output says which PRDs the issue writes or updates, and the requirements output which existing ones to update.

1. **Requirements** (`factory/steps/requirements.md:14,93`): `prdUpdates`: the paths of the existing PRDs in the repository whose stated behavior the change alters, at any scale, so each is updated and passed by the owner before the work goes on; omit it otherwise. A Large issue also writes its new PRD.
2. **Flow** (`flow.rs:requirements_done`): `Scale::Small | Scale::Medium | Scale::Unresolved if !r.prd_updates.is_empty() => run(s, Step::Prd)`. Large unchanged. The issue's own PRD is written only at Large, so when the scope check first finds an issue Large (`scope_checked`: its scale was not Large before, or it has no approved PRD), it clears `prd_approved` and runs `prd`, also when the owner approved the issue's updates at a smaller scale: the owner then approves the new PRD and the updates together. The PRD request takes its scale from the flow, since the requirements output keeps the earlier one.
3. **PRD request** (`issues.rs:request_text`, `Step::Prd`), with `list` the `prdUpdates` of the requirements output, joined with ", ":
   - Large, empty: `Write the PRD of {key}.` (unchanged)
   - Large, non-empty: `Write the PRD of {key}, and update these existing PRDs for what {key} changes in the behavior they state: {list}.`
   - Small/Medium/Unresolved, non-empty: `Update these existing PRDs for what {key} changes in the behavior they state: {list}.`
   The correction request (`Judge the findings on the PRD of {key}, and update it (update mode) ...`) is unchanged; the step file carries the multi-PRD rule.
4. **The issue's PRDs** (`issues.rs`): `IssueRecord::prd_paths(step)`, beside `design_path()`, returns the paths the latest output of `step` names, by `StepOutput::prd_paths`, the definition § 7 also checks: for `prd`, its `path` and `paths`; for `requirements`, its `prdUpdates`. Nothing is kept beside the outputs. `handoff::document(r, Step::Prd)` joins the PRD output's paths with ", " (so `requirement_context`, the review's `target`, `Existing PRDs`, `prd_path`, `prd` and `governing_documents` follow), and the approval attaches their files. The PRD step's input `Existing PRD` becomes `Existing PRDs`, given on every rerun.
5. **PRD step** (`factory/steps/prd.md`): one run writes the issue's new PRD (Large) and updates each PRD the request names; an existing PRD is always changed as § Update Mode Operation describes. The reporting rule is stated once, with the output format: `{"status": "completed", "documentType": "PRD", "paths": ["<every PRD this issue writes or updates>"]}`, each a path under `docs/prd/`, and every run, a rerun included, reports every PRD of the issue. `Existing PRDs` is described only as an input.
6. **PRD review** (`factory/steps/prd-review.md`): "You review the PRDs one issue writes or updates, together, in one invocation."; `target`: "The issue's PRD paths, comma-separated". Code unchanged (`target` is `document(r, Step::Prd)`).
7. **PRD path containment** (`crates/store/src/lib.rs`): `Store::open_prd(&self, issue: &str, path: &str) -> Result<File, StoreError>` canonicalizes `worktree(issue).join(path)` (following symbolic links) and returns it only when it is a file whose canonical path starts with `canonicalize(worktree(issue)).join("docs/prd")`: the canonical worktree joined with the literal `docs/prd`, never `docs/prd` canonicalized on its own, so a `docs/prd` that is itself a link out of the worktree refuses every file through it; otherwise `Refused` naming the path. It returns the file open, not its path: the canonical path, which holds no link, is opened one folder at a time from the worktree, following no link, so a file or folder an agent swaps after the path was resolved is refused and the bytes read are those of the file that was checked. `Store::check_prds` applies it to every path of an output. Three callers, one rule:
   - `agent_set`, when a finished item's output is a completed PRD output (each of its paths) or a proceeding requirements output (each `prdUpdates` path): a failure refuses `ovenspring item set`, so the agent corrects it in the same session.
   - `Daemon::read_output`, when the daemon accepts the output, since its agent can rewrite it after `item set`: a failure is an `unreadable-output` event and the step is stuck. Later reads use the output file, as for every other step, so a rewrite after acceptance is not checked again before a request or handoff names the path; the attachment is, below.
   - `owner::document_of`, for each PRD, reading the open file: a path that reaches outside `docs/prd/` is never read or attached.
8. **Approval** (`owner.rs`): a PRD approval takes the same `send_decision` path as every decision. `document_of` returns `Result<Vec<(String, String)>, _>`: for `DecisionKind::Prd`, every PRD of the latest PRD output through `open_prd`; for `DecisionKind::Design`, `design_path()` as today; other kinds empty. One `Channel::attach(&self, thread, files: &[(String, String)])` call shares them: Slack's implementation uploads each file's bytes (`files.getUploadURLExternal`, then the POST to its address), then shares all of them with one `files.completeUploadExternal`. A failed read or upload is a `channel-error` event and the request stands, as today. PRD approval text: `The requirements of this issue are written down and reviewed; each PRD it writes or updates is attached in this thread. Approve them for the work to go on, or reply with what to change.`
9. **Executor sources** (`handoff.rs:executor_scope`). A planned issue's item filed without a task (review findings, quality) has the Work Plan and its task files as `governing_sources`, followed by every PRD of the issue while `prd_approved`. Direct Small implementation (the no-task branch without a Design Doc): while `prd_approved`, `governing_sources` is the issue followed by every PRD of the issue, comma-separated; otherwise the issue, as today. `direct_scope` unchanged. The quality step's inputs come from the same function. `fix-ci` and `merge-base`, which share `quality.md`, receive `governing_documents` under the same name, `governing_sources`, so that file describes one input for all three.
10. **Handoff wording** (FR-5). `design.md` alone states the scope rule, after the "Use the outcome, scope, and exclusions" paragraph: "When several PRDs govern the change, their applicable requirements are in scope, including those of governing PRDs the requirement context does not name." `ovenspring-documentation-criteria` already defines which PRDs govern a change. Repeating the rule downstream would conflict with `work-plan.md`, where the Selected Design is the complete implementation scope, and widen the missing-behavior check in `quality.md`.
    The other step files describe only the input, "The PRDs the issue writes or updates", and keep their fallbacks: `requirement_context` (`design-review`, `adr`, `adr-review`, `ui-spec`, `ui-spec-review`, `prd-review`, `plan-review`, `test-design`; `design.md` describes it the same way), `prd_path` (`codebase-analysis`, `ui-analysis`), `prd` (`work-plan`) and `governingDocuments` (`code-review`, `security-review`). They do not call the PRDs approved, which agents read as endorsing everything in them. `implement.md` already describes `governing_sources` as authoritative paths and is unchanged. `quality.md` describes it the same way and says when each input is given: `governing_sources` whenever there is no task file, `direct_scope` only when supplied.
11. **Product documents**: AC-061 states that the PRDs an issue writes or updates are written or updated, reviewed and approved together, and passed on to the work after approval; UI Spec line 491 and M-11 say every PRD the issue writes or updates is attached in the thread; `docs/GUIDE.md:143` the same; `docs/design/factory-core-design.md:98` names `prdUpdates` and "those PRDs", and the step table's `prd` row says the output reports every PRD in `paths`.
    Design documents that share these contracts state the same rule: `factory-core-design.md` (AC-061 line, `requirements`, `prd` and `scope-check` step rows, the step summary and issue transitions); `owner-interface-design.md` (`Channel::attach` over every file, the M-11/M-03 attachment prose, the plain-ID button value in the Field Propagation Map); `replacement-work-plan-design.md` (AC-6 names every recorded PRD; the Small direct branch names the issue and every approved PRD).

Added design surface:

- **Addition**: `prdUpdates` as an array, allowed at every scale (replaces, not adds, a field).
  - **Current evidence**: FR-1; a Large issue has no field to name the existing PRDs it alters.
  - **Lower-surface insufficiency**: a single path cannot name a feature PRD and the product-wide PRD; leaving naming to the PRD step does not route Small/Medium to it (`flow.rs:1147`).
  - **Subtraction result**: an issue altering two PRDs updates one; "all are written or updated" fails.
- **Addition**: `Store::open_prd` and its three calls.
  - **Current evidence**: agent-chosen paths now select several files the daemon reads and posts to Slack; ADR-0007 requires validated step output for the daemon's external writes, and `ovenspring-coding-principles` § Input and Output Boundaries requires that model output selecting a target cannot exceed the operation's scope.
  - **Lower-surface insufficiency**: a check only at the read boundary would leave an issue whose path fails with an approval that shows no PRD; a check only at `item set` would not cover a link changed after the step finished. One function serves both.
  - **Subtraction result**: a reported path such as `../../.env` or a link out of `docs/prd/` is read and attached to Slack.
- **Addition**: `Channel::attach` over every file (replaces the one-file call).
  - **Current evidence**: the owner's approval must show every PRD (owner: "all reach me for approval").
  - **Lower-surface insufficiency**: `attach` takes one file, so several PRDs need one share each; `files.completeUploadExternal` already takes an array.
  - **Subtraction result**: the approval shows one PRD, or one thread message per PRD.

### Data Contracts

#### Requirements output

```yaml
Contract: RequirementsOutput.prd_updates (serde "prdUpdates")
Input:
  Type: JSON array of repository-relative PRD paths
  Preconditions: each names an existing PRD under docs/prd/ the change alters; omitted or [] when none
  Validation: serde (a string or a non-array value is refused by `ovenspring item set`); Store::open_prd for each path of a proceeding output
Output:
  Type: Vec<String>, empty by default
  Guarantees: non-empty routes every scale to `prd`
Invariants:
  - an empty list keeps today's Small/Medium route
```

#### The issue's PRD paths

```yaml
Contract: IssueRecord::prd_paths(&self, step: Step) -> Vec<String>
Input: the latest output of step
Output:
  Type: Vec<String>
  Guarantees: prd -> the path and paths of a completed output without a question; requirements -> the prdUpdates of a proceeding output; otherwise empty
Invariants:
  - an output with one PRD path yields [that path] (today's value)
```

#### PRD path containment

```yaml
Contract: Store::open_prd(&self, issue, path) -> Result<File, StoreError>
Output:
  Guarantees: Ok (the open file) only for an existing file, opened from its canonical path following no link, whose canonical path (symbolic links followed) starts with canonicalize(worktree(issue)).join("docs/prd"), so it is inside the worktree even when docs/prd is a link
  Errors: Refused naming the path otherwise
```

#### Attachment

```yaml
Contract: Channel::attach(&self, thread: &MessageRef, files: &[(String, String)]) -> Result<(), ChannelError>
Input: every (file name, content) the request shows, in the PRD output's order; the design approval passes its one file
Output:
  Guarantees (Slack): each file's bytes are uploaded first (getUploadURLExternal, POST), then one files.completeUploadExternal shares every file into the thread; an upload error shares nothing
  Errors: ChannelError naming the failed call
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `prdUpdates` | requirements output → flow, PRD request | transformed (was `prdUpdate`) | JSON array of strings | serde `Vec<String>`, default `[]` | joined with ", " in the request sentence |
| `paths` (PRD output) | PRD output → handoffs | preserved | JSON array of strings | `prd_paths(Step::Prd)`, then `join(", ")` into the entry text | `requirement_context`, `target`, `Existing PRDs`, `prd_path`, `prd`, `governingDocuments`, `governing_sources` |
| `paths` (PRD output) | PRD output → Slack approval thread | transformed | one file per path, shared together in one `attach` call | `open_prd`, then file name and content | in the output's order |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Validation | a PRD or `prdUpdates` path is missing or reaches outside `docs/prd/` | `open_prd` in `agent_set` | `item set` refuses, naming the path; the agent corrects it in its session | none |
| Validation / Infrastructure | a PRD is missing or fails containment when the approval is sent | `open_prd` or `read_to_string` in `document_of` | `channel-error` event; nothing is attached and the request stands | the owner sees the request without its files |
| External | Slack refuses an upload or the share | `attach` returns an error | `channel-error` event; the request stands | as above |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice, one unit. Contracts, routing, request, approval, handoff and wording only deliver the outcome together; the riskiest part (every consumer seeing every PRD) is proven by one integration test across them.

### Technical Dependencies and Implementation Order

1. **Core contracts** (`output.rs` `prd_updates`; `flow.rs` routing; flow test moved to the array and a Medium case with two PRDs)
   - Technical Reason: the daemon, the store check and samples read these types.
   - Prerequisites: none.
2. **Store** (`Store::open_prd`; `agent_set` check for PRD and requirements outputs)
   - Prerequisites: 1.
3. **Daemon and channel** (`IssueRecord::prd_paths`, `handoff::document` for `Step::Prd`, `executor_scope`, `Existing PRDs` label, `request_text`, `document_of`, `Channel::attach` over every file with its Slack, `Unconnected` and `RecordingChannel` implementations, approval text)
   - Prerequisites: 1, 2.
4. **Step files and samples** (`factory/steps/*.md` wording; `crates/agents/tests/outputs.rs`: requirements accepts a `prdUpdates` array, refuses a string; PRD accepts `paths` with two entries)
   - Prerequisites: 1 (sample parsing).
5. **Product documents** (AC-061, UI Spec 491/M-11, GUIDE.md:143; the design documents § 11 names already state the rule with this design)
   - Prerequisites: none; done with 3-4 so the documents state what the code does.

### Migration Strategy

None. `prdUpdate` is replaced; earlier state needs no compatibility (product-wide PRD § Future / Out of Scope).

## Security Considerations

- **Authentication & Authorization**: N/A, no new entry point.
- **Input Validation**: the PRD paths come from agent outputs and select files the daemon reads and posts to Slack. `Store::open_prd` confines every one, after following links, to an existing file under the canonical issue worktree's literal `docs/prd/` (a `docs/prd` link out of the worktree refuses), at `item set`, when the daemon accepts the output, and on the open file each attachment is read from (Selected Design § 7).
- **Sensitive Data Handling**: only PRD files under `docs/prd/` are attached, as a single PRD is today.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Slack | Yes (`RecordingChannel`; the recording transport for the adapter) | external I/O; records each `attach` call with its files |
| Agents | Yes (scripted fake agents) | external process; the outputs are the contract under test |
| Flow, handoff, owner, store, issue record | No | the behavior under test |

### Data Layer Testing Strategy

N/A: outputs are JSON files in the state directory, parsed by serde; covered by the output samples and the integration tests.

### Integration Verification Points

- Large issue (`crates/cli/tests/issue_flow_int.rs`), with `prdUpdates` naming the product-wide PRD: both PRD outputs, the first and the correction after a review finding, report both paths; assert the PRD request, the correction's `Existing PRDs`, the recheck's `target`, one `Sent::Attached` with both files in the approval's thread, and the design item's `requirement_context`.
- Small issue with `prdUpdates`: after the approval, the `implement` item's `governing_sources` names the issue and both updated PRDs. A planned issue's correction: a unit test of `executor_scope` (its tasks, then every approved PRD).
- Late Large: a flow unit test in which an unresolved or medium issue's updates are approved, the scope check finds it Large, and `prd` runs and is approved again before design.
- A requirements output rewritten after `item set` to name a path outside `docs/prd/` is an `unreadable-output`, and no `prd` item is filed. `open_without_links` unit test: a file or folder swapped for a link on a resolved path is refused.
- Single-file approvals: the existing PRD approval test attaches the one file `ACME-130-prd.md`.
- Slack `attach` (`crates/integrations/tests/slack_contract.rs`): two files make two `files.getUploadURLExternal` calls, two uploads and one `files.completeUploadExternal` whose `files` lists both.
- `Store::open_prd` unit tests: a file in `docs/prd/` is accepted; `../x.md`, a missing file, a link from `docs/prd/` to a file outside it, and a file reached through a `docs/prd` that is itself a link to a directory outside the worktree are refused. One `agent_set` test: a PRD output with an outside path is refused.
- `prd_request`: a unit test (in `issues.rs`) for Large with updates, Medium with two updates, and Large with none.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: every PRD path the latest PRD output reports reaches the PRD review target, the approval's one `attach` call and every post-approval handoff, the direct Small implementation included; the daemon attaches no PRD from outside `docs/prd/`; issues without a PRD receive what they receive today.
- **Verification method**: flow unit tests, output samples, `open_prd` and `prd_request` unit tests, and the integration tests above through the daemon; the step-file wording is checked by the design/plan reviews against FR-5.
- **Verification timing**: the Large integration test after step 3.

### Early Verification Point

- **First verification target**: the Large integration test whose PRD outputs report two paths.
- **Success criteria**: one `Sent::Attached` with both files on the PRD approval and a design `requirement_context` naming both paths.
- **Failure response**: a consumer that still sees one PRD reads the output outside `prd_paths`; route it through `prd_paths` rather than adding a per-consumer rule.

### Output Comparison

- **Comparison input**: the existing tests' outputs (a PRD output with only `path`; ADR outputs with only `paths` or only `path`; issues without a PRD).
- **Expected output fields**: entry texts of `requirement_context`, `target`, `prd_path`, `prd`, `governingDocuments`, `governing_sources`; the single attachment `ACME-130-prd.md`.
- **Diff method**: the existing assertions in `crates/cli/tests/issue_flow_int.rs` and `crates/daemon/src/handoff.rs` tests pass unchanged.
- **Transformation pipeline coverage**: `prd output JSON -> prd_paths(Step::Prd) -> join(", ") -> entry text`; an issue without a PRD keeps the requirements output path; an issue with one PRD keeps that path.

## Design Boundaries

- **Intentional limitations**: issues that write or update no PRD are unchanged and are not handed PRDs (non-goal). The handoff lists the PRDs the issue writes or updates; `design.md` puts the applicable requirements of other governing PRDs in scope (FR-5). The daemon does not restore a PRD that a run omits, and a failed attachment does not hold or resend the approval: the owner's outcome requires neither, and no such failure is recorded. After approval, `requirement_context` remains the PRDs only, as today.
- **Existing extension points used**: `DocumentOutput.paths` (consumers: ADR batch, now PRD); `Channel::attach` (consumers: PRD and design approvals; now every file in one share).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| An agent writes the old `prdUpdate` string field; serde ignores it and the PRD is not updated | Medium | Low | `requirements.md` names only `prdUpdates`; the output samples refuse a string `prdUpdates` |

## References

- GH-86 and the owner's answer `sources/answers/GH-86-spec-59.md`
- `docs/design/factory-core-design.md` § Steps
- `docs/prd/issue-design-and-implementation-prd.md` AC-061
- `docs/ui-spec/oven-spring-ui-spec.md` M-11
