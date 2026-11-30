# Every PRD an issue writes or updates goes through — Design Document

## Overview

An issue that writes or updates PRDs can now name several: the requirements step lists every existing PRD the change alters, the PRD step writes the new PRD (Large) and updates every listed PRD in one run, and the daemon keeps the issue's PRD batch as every PRD any PRD output of the issue has reported plus every listed PRD, so no rerun can drop one. The owner's one PRD approval is posted only with every file of the batch readable inside the issue's worktree under `docs/prd/`, its files are shared into its thread together in one Slack call, and it is answerable only on a message that shows every file: the request is held unanswerable from before it is posted until its files are shared, and a request left incomplete (a failed post or share, or a daemon restart) is closed in place and sent again as a new decision, so a press on any incomplete message, one posted before a stop recorded it included, approves nothing, and a reply there is taken as a discussion with the lead, as under a settled decision; the design approval and every other decision keep today's delivery; every step after approval, the direct Small implementation included, receives every path of the batch. The step files that receive them state that the applicable requirements of every listed PRD are in scope, and so are those of any other PRD in the repository that governs the changed behavior although the issue did not change it (such as the product-wide PRD). Issues that write or update no PRD keep today's behavior.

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

- [x] A rerun of a step replaces its earlier output, so what the latest PRD output names is what review, approval and every handoff see - Evidence: `crates/daemon/src/issues.rs:1103`, `IssueRecord.output` (`issues.rs:309-318`) - Design effect: the batch is not the latest output alone: the daemon keeps every path any PRD output of the issue reported, and every `prdUpdates` path, in the issue record (Selected Design § 4); a correction's recheck reconciles only its filed findings (`factory/steps/prd-review.md` § Output), so it cannot be relied on to notice a dropped PRD - Confirmed: Yes
- [x] A PRD rerun happens after review findings (correction, `Operation Mode` `update`) and after an owner's reply to the PRD approval (`Fact::OwnerReplied` runs `Approve::Prd.step()`, a non-correcting run whose output is reviewed afresh before the approval is asked again) - Evidence: `crates/core/src/flow.rs:969-974, 1363`, `crates/daemon/src/owner.rs:62`, `crates/daemon/src/handoff.rs` `Ctx::mode` - Design effect: both reruns receive the batch as `Existing PRDs` and report it (§§ 4-5) - Confirmed: Yes
- [x] An approved PRD on a Small issue routes directly to `implement`, whose handoff (`executor_scope`, no tasks, no Design Doc) gives `direct_scope` (requirements output) and `governing_sources` (the issue text) and no PRD - Evidence: `crates/core/src/flow.rs:1777-1783`, `crates/daemon/src/handoff.rs:376-399` - Design effect: that branch adds the batch to `governing_sources` (§ 9) - Confirmed: Yes
- [x] An open decision is `Pending` or `Unsent`, and both accept a press and a reply (`reply_reaches`, `open_decision`); `deliver_waits` sends each `Unsent` decision on every daemon pass; eight sites test `Pending | Unsent` as "open" (`owner.rs:53, 378, 740, 786`, `history.rs:412`, `overview.rs:280`, `sprint.rs:276`, `corrections.rs:670`) - Evidence: those lines, `owner.rs:268-305, 348-353` - Design effect: a PRD approval is held, from before it is posted until its documents are shared, in a status that is open but not answerable, `Attaching`, which `deliver_waits` closes in place and sends again under a new ID (§ 8) - Confirmed: Yes
- [x] A press and a thread reply reach a decision by its ID alone: Slack carries the decision ID as the button's value (`ChannelEvent::Action { decision: value }`) and as the thread root's decision, and the daemon reads that decision record (`open_decision`, `on_reply`); decision IDs are numbered by `new_decision` (`{about}-{kind}-{n}`) - Evidence: `crates/integrations/src/channel/slack.rs` `event_of`, `crates/daemon/src/owner.rs` `new_decision`, `open_decision`, `on_action`, `on_reply` - Design effect: an ID is answerable only if every message carrying it showed every document; a resend therefore gets a new ID, and the incomplete message's ID stays superseded (§ 8) - Confirmed: Yes
- [x] A thread reply under a decision `reply_reaches` does not take (settled, or answered only with its buttons) opens a conversation turn with the lead (`on_reply`, `crates/daemon/src/owner.rs:1065-1103`; `docs/design/owner-replies-design.md` § Acceptance Criteria, thread-root table); a correction there reaches the author of the artifact awaiting approval and retires that wait - Design effect: a reply under an `Attaching` or superseded-incomplete PRD approval takes that existing route; it answers no decision, so it approves nothing (§ 8) - Confirmed: Yes
- [x] The Slack app's required bot scopes include `files:write`, checked with the others - Evidence: `crates/integrations/src/channel/slack.rs:362`, `docs/design/owner-interface-design.md:25` - Design effect: a lasting attach failure is a setup fault the existing scope check reports; a resent approval mostly meets transient failures - Confirmed: Yes
- [x] `Channel::attach` takes one file; Slack's implementation uploads its bytes (`files.getUploadURLExternal`, then a POST to the returned address, which shows nothing in Slack) and shares it with one `files.completeUploadExternal` call whose `files` is an array; three implementations exist (`Slack`, `Unconnected`, `RecordingChannel`, which records `Sent::Attached`) - Evidence: `crates/integrations/src/channel/mod.rs:201, 228-250`, `crates/integrations/src/channel/slack.rs:1012-1047`, `crates/cli/tests/support/recording.rs:133` - Design effect: `attach` takes every file of the request and shares them in one call, so a thread shows the whole batch or none of it from this call (§ 8) - Confirmed: Yes
- [x] Decision IDs are numbered from the count of decision records (`new_decision`: `isolated_names("decisions").len() + 1`), and decision records are isolated (`save_decision` → `write_isolated`) - Evidence: `crates/daemon/src/owner.rs:217-241` - Design effect: no decision record is ever removed, so a new ID never repeats an earlier one (§ 8) - Confirmed: Yes
- [x] The daemon's pass runs about every half second and calls `deliver_waits` on each (`crates/cli/src/daemon_cmd.rs:281`, `crates/daemon/src/lib.rs:645`); while Slack has no tokens, `Unconnected::post_decision` fails and the prerequisites tell the owner "Decisions wait, unsent, until it is." (`crates/daemon/src/prerequisites.rs:77-82`) - Design effect: a resend under a new ID spends one record per attempt, so a PRD approval is not posted while Slack is not connected, and resends wait `Timing::resend_wait` after a failed delivery (§ 8) - Confirmed: Yes
- [x] Every handoff consumer of the PRD output reads it through `handoff::document(record, Step::Prd)`: `requirement_context`, the PRD review's `target`, the PRD step's previous-PRD entry, analysis `prd_path`, work-plan `prd`, `governing_documents`; the approval reads it separately in `owner::document_of` - Evidence: `crates/daemon/src/handoff.rs:98-115, 425-436, 474-501, 554, 750-767`, `crates/daemon/src/owner.rs:314-344` - Design effect: both read one definition of the batch, `IssueRecord::prds()` (§ 4) - Confirmed: Yes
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
- `owner::document_of` reads only `path` (`owner.rs:322-323`), and a read failure still posts the approval without its file; an attach failure leaves the approval answerable (`owner.rs:280-305`).
- The PRD paths an agent reports are read and attached with `worktree_of(key).join(path)` and no containment check (`owner.rs:334-335`); the output check confirms only that they are filled (`output.rs:1191-1211`).
- An approved PRD on a Small issue goes to `implement` without the PRD in its handoff (`handoff.rs:388-394`), and `code-review.md:17` and `security-review.md:31` describe `governingDocuments` as Design Docs or a Work Plan.
- Ten step files describe `requirement_context` (and `prd_path`, `prd`) as one PRD path.

### Requirements

#### Functional Requirements

- FR-1: The requirements step can name every existing PRD whose stated behavior the change alters, at any scale (owner: "all are written or updated").
- FR-2: The PRD step writes the new PRD (Large) and updates every named PRD; every named PRD stays in the issue's PRD batch on every run (owner: "all are written or updated").
- FR-3: The PRD review reviews the whole batch, and the owner's PRD approval can be answered only once every file of the batch is attached (owner: "all reach me for approval").
- FR-4: After approval, every step that receives requirement or governing sources receives every path of the batch, the direct Small implementation and the code and security reviews included (owner: "all are passed on to the steps after approval").
- FR-5: The handoff to those steps states that the applicable requirements of every listed PRD are in scope, and so are those of any other repository PRD that governs the changed behavior although the issue did not change it (GH-86 Expected outcome: "When several PRDs govern a change, the initial handoff makes clear that their applicable requirements are in scope"; the owner chose, in `GH-86-spec-59`, the option "the design of those issues is told every applicable PRD is in scope, not just the one it was handed").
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
- [ ] **When** a PRD output omits a path of `prdUpdates` or a path an earlier PRD output of the issue reported (such as a Large issue's new PRD on a correction), the batch every consumer reads shall still contain it.

### Approving every PRD (FR-3)

- [ ] **When** the PRD approval request is posted for an issue whose batch has two PRDs, the system shall attach both files in the request's thread.
- [ ] **While** a posted PRD approval's files are not shared (the post or the share failed, or the daemon stopped after the request was posted and before the share, the stop before its message was recorded included), a press on it shall do nothing, and a later daemon pass (the first after a restart, otherwise once `resend_wait` has passed) shall mark it resolved with the resend note when its message is recorded and post the request again, with every file, as a new decision whose ID no earlier decision had; a press on the incomplete message, also one handled after the new request is posted or answered, shall do nothing, and a reply under it shall answer no decision (it opens a discussion with the lead, as under a settled decision).
- [ ] **When** a PRD approval is posted, its message shall show no buttons until its files are shared, so a press made before the share cannot approve it.
- [ ] **When** a PRD approval is saved `pending` after its files are shared, the system shall append its posted `decision` event then, and not for an attempt left `attaching`.
- [ ] The design approval (M-03) and every decision other than a PRD approval shall be delivered as today: saved `pending` on a successful post, with the design approval's one file attached after it and a failed read or upload logged.
- [ ] **When** the request's files are shared, the system shall share every file of the batch in one `files.completeUploadExternal` call, after uploading each file's bytes.
- [ ] **If** a file of the batch cannot be read or fails the containment check when the PRD approval is to be sent, **then** the system shall post nothing, record a `channel-error` event naming the path, and keep the request unsent.

### Passing every PRD on (FR-4, FR-5, FR-6)

- [ ] **While** the PRD is approved, the `requirement_context` entry handed to design shall name every path of the batch, comma-separated; **if** the issue has no approved PRD, **then** it shall be the requirements output, as today.
- [ ] **While** the PRD of a Small issue is approved, the first `implement` item's `governing_sources` shall name the issue and every path of the batch; a Small issue with no PRD keeps `direct_scope` and `governing_sources` as today.
- [ ] The step files that receive `requirement_context`, `prd_path`, `prd`, `governing_sources` or `governingDocuments` shall state that it may list several approved PRDs, that the applicable requirements of every listed PRD are in scope, and that so are those of any other repository PRD governing the changed behavior although the issue did not change it (checked by the document review; it is wording, not runtime behavior).

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/output.rs` | `RequirementsOutput.prd_update`; `DocumentOutput.path/paths` |
| Existing | `crates/core/src/flow.rs` | `requirements_done` routes on `prd_update` |
| Existing | `crates/daemon/src/issues.rs` | `request_text` `Step::Prd` |
| Existing | `crates/daemon/src/issues.rs` | `IssueRecord.prds` field and `prds()` beside `design_path()`; extended where an accepted output is recorded (`issues.rs:1086-1103`) |
| Existing | `crates/daemon/src/handoff.rs` | `document` for `Step::Prd`, `requirement_context`, `executor_scope`, `Ctx::author` `Document::Prd` |
| Existing | `crates/daemon/src/owner.rs` | `DecisionStatus` (`Attaching`, `is_open`, `is_answerable`), `send_decision`, `deliver_waits`, `document_of`, the PRD approval text |
| Existing | `crates/daemon/src/{history,overview,sprint,corrections}.rs` | the `Pending \| Unsent` open checks become `is_open()` |
| Existing | `crates/store/src/lib.rs` | `agent_set` output check; `Store::open_prd` |
| Existing | `crates/integrations/src/channel/{mod,slack}.rs` | `Channel::attach` takes every file of a request; Slack shares them in one `files.completeUploadExternal` |
| Existing | `crates/daemon/src/lib.rs` | `Timing::resend_wait`; the daemon's next-resend instant beside `not_before` |
| Existing | `crates/cli/tests/support/recording.rs` | `attach` records each file; switches that make `post_decision` or `attach` fail, or `connected()` false |
| Existing | `factory/steps/{requirements,prd,prd-review,design,design-review,adr,adr-review,ui-spec,ui-spec-review,plan-review,test-design,work-plan,codebase-analysis,ui-analysis,implement,code-review,security-review}.md` | Input/output wording |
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
| `crates/daemon/src/owner.rs:752-770` `supersede`, `:348-353` `deliver_waits` | marking a posted message resolved; the pass that resends what is not delivered |
| `crates/daemon/src/owner.rs:53, 786` | the two answerability checks; `Unsent` is answerable today |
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
| crates/daemon/src/handoff.rs:document | path vs paths precedence | preserve | The `path`-else-`paths` rule stays for every document output; the PRD step reports only `paths`, as the ADR batch does. For `Step::Prd`, `document` returns `IssueRecord::prds()` joined with ", ". | crates/daemon/src/handoff.rs:98-105; factory/steps/adr.md:60-68 |
| crates/daemon/src/owner.rs:document_of | Owner approval shows the PRD | transform | The PRD approval reads every file of `prds()` through `Store::open_prd` before it is posted, and shares them all in its thread in one `attach` call; the request is unanswerable from before it is posted until that share, and one left incomplete (post or share failure, or restart) is superseded in place and posted again as a new decision. The text says each PRD the issue writes or updates is attached. Still one decision (`Approve::Prd`). The design approval (M-03) keeps today's delivery: posted, saved `Pending`, then its one file attached, a failed read or upload logged. | crates/daemon/src/owner.rs:268-344, 451-456; docs/ui-spec/oven-spring-ui-spec.md:499 (M-11: "the PRD attached in the thread"); crates/cli/tests/issue_flow_int.rs:1298-1338 (asserts the attachment `ACME-130-prd.md`) |
| crates/daemon/src/handoff.rs:executor_scope | Direct Small implementation sources | transform | The no-task, no-Design-Doc branch adds every path of `prds()` to `governing_sources` after the issue while the PRD is approved; `direct_scope` unchanged. | crates/daemon/src/handoff.rs:388-394; crates/core/src/flow.rs:1777-1783 |
| factory/steps/{code-review,security-review}.md:governingDocuments | Reviews of the implementation receive the approved PRDs | transform | Code unchanged (`governing_documents` already includes `document(Prd)`); the Inputs line names the approved PRDs among the governing documents. | crates/daemon/src/handoff.rs:425-436; factory/steps/code-review.md:17; factory/steps/security-review.md:31 |
| crates/daemon/src/handoff.rs:requirement_context | Requirement source handed after approval | transform | The value stays `document(Prd)` (now every path of the batch, comma-separated) or the requirements output. The step files' Inputs line states that it may list several PRDs, that the applicable requirements of every listed PRD are in scope, and that so are those of any other repository PRD governing the changed behavior. | crates/daemon/src/handoff.rs:107-115, 479, 503, 515, 783; factory/steps/{design,design-review,adr,adr-review,ui-spec,ui-spec-review,prd-review,plan-review}.md Inputs ("Exact PRD path, or the orchestrator's unchanged convergence record only when there is no PRD"); factory/steps/test-design.md:13 |
| crates/daemon/src/handoff.rs:Ctx::inputs CodebaseAnalysis/UiAnalysis | Analysis steps receive the PRD | transform | Code unchanged; `prd_path` in `codebase-analysis.md` and `ui-analysis.md` is described as the approved PRD paths, comma-separated, each one's applicable requirements in scope. | crates/daemon/src/handoff.rs:752-767; factory/steps/codebase-analysis.md:17-20; factory/steps/ui-analysis.md:11-15 |
| factory/steps/prd-review.md:Inputs | PRD review of several PRDs | transform | One review run reviews every PRD of the batch together; `target` is "The issue's PRD paths, comma-separated", as `adr-review.md` words its batch; on a Large issue the review checks that the batch holds the issue's new PRD. | factory/steps/prd-review.md:9,17 ("one PRD per invocation", target "Exact artifact path for one document"); factory/steps/adr-review.md:16 (ADR batch target "comma-separated") |
| docs/prd/issue-design-and-implementation-prd.md:AC-061 | Recorded product contract for PRD updates | transform | AC-061 says the PRDs an issue writes or updates (one or several) are written or updated, reviewed and approved together, and handed to the work after approval; factory-core-design line 98 and the step table name `prdUpdates` and several PRDs. | docs/prd/issue-design-and-implementation-prd.md:18; docs/design/factory-core-design.md:98, 388-390, 420, 450 |

## Design

### Change Impact Map

```yaml
Change Target: the PRD route of the issue flow
Direct Impact:
  - crates/core/src/output.rs: RequirementsOutput.prd_updates
  - crates/core/src/flow.rs: requirements_done routing condition
  - crates/daemon/src/issues.rs: IssueRecord.prds (kept batch) and prds(); request_text Step::Prd
  - crates/daemon/src/handoff.rs: document() for Step::Prd; executor_scope direct branch; "Existing PRDs" entry label
  - crates/daemon/src/owner.rs: DecisionStatus::Attaching with is_open/is_answerable; send_decision, for a PRD approval, reads before posting, posts only while Slack is connected, saves it Attaching before posting, and saves Pending (then writes the posted decision event) only after its files are shared; deliver_waits supersedes an Attaching decision in place (resend note on its message when it has one) and sends a copy under a new ID, at most once per resend_wait after a failed delivery; supersede takes its note; document_of returns every file; PRD approval text
  - crates/daemon/src/lib.rs: Timing::resend_wait; the next-resend instant on the daemon
  - crates/integrations/src/channel/{mod,slack}.rs: Channel::attach takes every file and shares them in one call
  - crates/daemon/src/{history,overview,sprint,corrections}.rs: open checks call is_open()
  - crates/store/src/lib.rs: Store::open_prd; agent_set checks PRD paths of the requirements and PRD outputs
  - crates/cli/tests/support/recording.rs: attach records each file; post and attach failure switches
  - factory/steps/*.md listed in Implementation Path Mapping: wording
  - docs: AC-061, UI Spec line 491 and M-11, GUIDE.md:143; design documents sharing these contracts, updated with this design (§ 11): factory-core, owner-interface, owner-replies, owner-reminder-threads, events-and-error-notices, replacement-work-plan
Indirect Impact:
  - Every handoff built from document(Step::Prd): values now include every path of the batch
  - A single-PRD approval: the same PRD approval delivery with its one file
  - overview::waits and the dashboard: an Attaching decision is listed open and undelivered (its message is not the asking message); no reminder
  - A reply under an incomplete PRD approval: the existing conversation route for a decision that takes no text answer
No Ripple Effect:
  - Issues with no PRD: route, requirement_context (requirements output), executor_scope and governing_documents unchanged
  - Other document outputs: the path-else-paths rule of handoff::document (ADR batch, Design Doc, UI Spec, Work Plan)
  - Flow states and approvals: one Approve::Prd gate, prd_approved flag
  - The design approval (M-03) and every other decision kind: delivery, events and reminders as today
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `RequirementsOutput.prd_update: Option<String>` (`prdUpdate`) | `prd_updates: Vec<String>` (`prdUpdates`, `#[serde(default)]`) | Yes | None (earlier state needs no compatibility) |
| `handoff::document(r, Step::Prd)`: the PRD output's `path` else `paths` | `r.prds().join(", ")` | No | Identical for an issue whose PRD output names its one PRD and whose `prdUpdates` is empty or that PRD |
| `Channel` | adds `post_without_buttons(&self, d)` and `show_buttons(&self, m, d)`, for a PRD approval | Yes (three implementations) | `post_decision` unchanged |
| `IssueRecord` (no batch) | `prds: Vec<String>`, `prd_updates: Vec<String>` (`#[serde(default)]`) | No | None (earlier state needs no compatibility) |
| `DecisionStatus { Unsent, Pending, Answered, Superseded }` | adds `Attaching` (`"attaching"`); `is_open()` = Unsent, Attaching, Pending; `is_answerable()` = Unsent, Pending | No | Decision files written before have no `attaching` value |
| `owner::document_of -> Option<(String, String)>` | `-> Vec<(String, String)>` | No (private) | — |
| `Channel::attach(&self, thread, name, content)` | `attach(&self, thread, files: &[(String, String)])` (name, content per file; every file shared in one call) | Yes (three implementations) | Slack: one upload per file, then one `files.completeUploadExternal` with every file; `Unconnected` errors as today; `RecordingChannel` records one `Sent::Attached` per file, so existing assertions hold |
| `Timing` | adds `resend_wait: Duration` (300 s; tests set it short) | No | — |
| `Daemon::supersede(&self, d)` (fixed note) | `supersede(&self, d, note: &str)` | No (crate-private) | existing callers pass today's note |
| Step-file Inputs `requirement_context`: "Exact PRD path, ..." | text in § 10 | No | — |
| PRD step output `path` | `paths` (every PRD, every run) | No | `path` still parsed; a PRD output's `path` and `paths` both enter the batch |

### Selected Design

The ADR batch pattern applied to PRDs: one PRD step run, one PRD review run, one approval, `paths` in the output. The batch is defined once, by the daemon, so that the PRDs the requirements step named cannot fall out of it.

1. **Requirements** (`factory/steps/requirements.md:14,93`): `prdUpdates`: the paths of the existing PRDs in the repository whose stated behavior the change alters, at any scale, so each is updated and passed by the owner before the work goes on; omit it otherwise. A Large issue also writes its new PRD.
2. **Flow** (`flow.rs:requirements_done`): `Scale::Small | Scale::Medium | Scale::Unresolved if !r.prd_updates.is_empty() => run(s, Step::Prd)`. Large unchanged. The issue's own PRD is written only at Large, so when the scope check first finds an issue Large (`scope_checked`: its scale was not Large before, or it has no approved PRD), it clears `prd_approved` and runs `prd`, also when the owner approved the issue's updates at a smaller scale: the owner then approves the new PRD and the updates together. The PRD request takes its scale from the flow, and the PRD review's request says the issue is Large, since the requirements output keeps the earlier scale.
3. **PRD request** (`issues.rs:request_text`, `Step::Prd`), with `list = prd_updates.join(", ")`:
   - Large, empty: `Write the PRD of {key}.` (unchanged)
   - Large, non-empty: `Write the PRD of {key}, and update these existing PRDs for what {key} changes in the behavior they state: {list}.`
   - Small/Medium/Unresolved, non-empty: `Update these existing PRDs for what {key} changes in the behavior they state: {list}.`
   The correction request (`Judge the findings on the PRD of {key}, and update it (update mode) ...`) is unchanged; the step file carries the multi-PRD rule.
4. **The batch** (`issues.rs`): `IssueRecord.prds: Vec<String>` (`#[serde(default)]`), kept in the issue record. Where an accepted output is recorded (`issues.rs:1086-1103`), an accepted PRD output appends each of its paths (`path` and `paths`, the ones § 7 checks), then each `prdUpdates` path, that the list does not already hold. `IssueRecord.prd_updates` keeps the `prdUpdates` of the accepted requirements output, and the PRD request and the batch read it there, never from the output file, which its agent can still rewrite. `StepOutput::prd_paths` is the one definition of the paths an output names, for the check and the record. Nothing removes a path, so a rerun that omits a PRD, the Large issue's new PRD or an updated one, leaves it in the batch. `IssueRecord::prds(&self) -> &[String]` returns it, beside `design_path()`; it is empty while the issue has no accepted PRD output. Every PRD consumer reads it: `handoff::document(r, Step::Prd)` returns it joined with ", " (so `requirement_context`, the review's `target`, `Existing PRDs`, `prd_path`, `prd` and `governing_documents` follow), and the approval attaches its files. The PRD step's inputs rename `Existing PRD` to `Existing PRDs`; its value is the batch, given on every rerun: a correction (Operation Mode `update` with `correction_findings`) and a rerun after the owner's reply to the approval (Operation Mode `update`, the reply reaching the run as it does today). The first run has no entry and Operation Mode `create`, as today.
5. **PRD step** (`factory/steps/prd.md`): one run writes the issue's new PRD (Large) and updates each PRD the request names; an existing PRD is always changed as § Update Mode Operation describes (version and change history). Every run, both reruns included, reports every PRD of the issue: `{"status": "completed", "documentType": "PRD", "paths": ["<every PRD this issue writes or updates>"]}`, each a path inside `docs/prd/`. `Existing PRDs` input: "the issue's PRD batch, comma-separated (reruns): report each of them again in `paths`".
6. **PRD review** (`factory/steps/prd-review.md`): "You review the PRDs one issue writes or updates, together, in one invocation."; `target`: "The issue's PRD paths, comma-separated". Add to the review order: on a Large issue, the batch holds the issue's new PRD as well as the updated ones; its absence is a completeness finding. This check applies to a first output; after that, every path reported once and every `prdUpdates` path stays in `target` by construction (§ 4), so a recheck that reconciles only its findings cannot pass a reduced batch. Code unchanged (`target` is `document(r, Step::Prd)`).
7. **PRD path containment** (`crates/store/src/lib.rs`): `Store::open_prd(&self, issue: &str, path: &str) -> Result<File, StoreError>` canonicalizes `worktree(issue).join(path)` (following symbolic links) and returns it only when it is a file whose canonical path starts with `canonicalize(worktree(issue)).join("docs/prd")`: the canonical worktree joined with the literal `docs/prd`, never `docs/prd` canonicalized on its own, so a `docs/prd` that is itself a link out of the worktree refuses every file through it; otherwise `Refused` naming the path. It returns the file open, not its path: the canonical path, which holds no link, is opened one folder at a time from the worktree, following no link, so a file or folder an agent swaps after the path was resolved is refused and the bytes read are those of the file that was checked. `Store::check_prds` applies it to every path of an output. Three callers, one rule:
   - `agent_set`, when a finished item's output is a completed PRD output (each of its paths) or a proceeding requirements output (each `prdUpdates` path): a failure refuses `ovenspring item set`, so the agent corrects it in the same session.
   - `Daemon::read_output`, on the copy of the output the daemon accepts, since its agent can rewrite it after `item set`: a failure is an `unreadable-output` event and the step is stuck, so no path the daemon did not check reaches the issue record or a handoff.
   - `owner::document_of`, for each file of `prds()`, reading the open file: a path that reaches outside `docs/prd/` is never read or attached.
8. **Approval** (`owner.rs`):
   - `document_of` returns `Result<Vec<(String, String)>, _>`: for `DecisionKind::Prd`, every file of `prds()` through `open_prd`; for `DecisionKind::Design`, `design_path()` as today; other kinds empty.
   - `DecisionStatus` gains `Attaching`: a PRD approval whose post has been attempted and whose files are not yet shared. Two methods carry the rule the eight `Pending | Unsent` sites spell out today, each an exhaustive `match`: `is_open()` (`Unsent | Attaching | Pending`) for the sites that ask whether the decision is outstanding (`pending_for`, `supersede_open_decisions`, `history.rs:412`, `overview.rs:280`, `sprint.rs:276`, `corrections.rs:670`), and `is_answerable()` (`Unsent | Pending`) for the two that accept a press or reply (`reply_reaches`, `open_decision`). An `Attaching` request is therefore never answered, and never duplicated by `request_approval`. Because `reply_reaches` gives it no recipient, a thread reply under it takes the existing route for a decision that takes no text answer: a conversation turn with the lead (`on_reply`; owner-replies design), which answers no decision; a correction it carries reaches the PRD's author and retires the wait, and the approval is asked again after the rerun. `overview::waits` receives it among the open decisions and lists it undelivered: its recorded message, when it has one, is not an asking message, so it is not reminded (owner-reminder-threads design).
   - For a PRD approval, `send_decision` calls `document_of` **before** `post_decision`. An error posts nothing: it records a `channel-error` event naming the path and leaves the decision `Unsent`, which `deliver_waits` tries again on the next pass, as it does today when Slack is unreachable.
   - **Attachment in one call.** `Channel::attach(&self, thread, files: &[(String, String)])` takes every file of the request. Slack's implementation first uploads each file's bytes (`files.getUploadURLExternal`, then the POST to its address; an uploaded file shows nothing in Slack until it is shared), then shares them all into the thread with one `files.completeUploadExternal` whose `files` array lists every file. An error anywhere returns the error and shares nothing from this call. A thread therefore does not show part of a batch through a failed upload, and `Attaching -> Pending` follows that one call. `Unconnected` errors as today; `RecordingChannel` records one `Sent::Attached` per file.
   - A design approval and every other decision keep today's path: post, save `Pending` with the message, write the posted `decision` event, then the details reply and, for a design approval, its one file through `attach`, a failed read or upload logged as a `channel-error` event while the request stands (owner-interface design, Slack message builders).
   - A PRD approval is posted only while `channel.connected()`; otherwise `send_decision` posts nothing and leaves it `Unsent`, as the prerequisites already tell the owner ("Decisions wait, unsent, until it is."). While connected, it is saved `Attaching` (no message) **before** `post_decision` is called (I004): from the first post attempt on, its ID is never answerable through that post, whatever reaches the disk afterwards. A post error leaves it `Attaching` with a `channel-error` event. After posting, it saves the message on the `Attaching` decision, posts the details reply (as today), calls `attach` once with every file, then `show_buttons`, and saves it `Pending` only when both succeed. The post is `post_without_buttons`: a press carries only the decision ID, and Slack queues it while the daemon uploads, so a press made before the share and read after the `Pending` save could not be told from a later one; with the buttons shown only after the share, there is none. `show_buttons` updates the message (`chat.update`) to the one `post_decision` sends. A share or update error records a `channel-error` event and leaves the decision `Attaching`. A daemon stopped anywhere between the `Attaching` save and the `Pending` save leaves `Attaching` on disk, with or without its message: a request Slack posted before the message was saved has an ID that is `Attaching`, then `Superseded` (below), never `Unsent` or `Pending`. A decision ID therefore becomes `Pending` only on the one message it was posted with, and only once that message shows every document. The posted `decision` event (events-and-error-notices design, Sprint proposal and decision delivery) is written right after that `Pending` save, so it marks the delivery the owner can answer; an attempt left `Attaching` writes only its `channel-error` event, and its copy writes the posted event when it reaches `Pending`. A post or share error of a PRD approval also sets the daemon's next-resend instant to now plus `Timing::resend_wait`.
   - `deliver_waits` handles each `Attaching` decision before the `Unsent` ones, once the next-resend instant has passed or none is set (as after a start, so a restarted daemon resends on its first pass): unless another open decision of the same kind and issue exists (one saved before a stop, below), it saves a copy with a new ID from `new_decision` (kind, issue, title, text, sha and categories kept; `Unsent`, no message). Then it closes the incomplete decision in place: it marks it `Superseded` through `supersede`, which now takes its note. With a recorded message, `supersede` marks that message resolved with `The documents could not all be attached; this request is sent again.` (an error on the message is a `channel-error` event, as today); without one (the post failed, or the daemon stopped before the message was saved), it edits nothing in Slack, as there is no message of ours to edit, and only saves the status. No decision record is ever removed, so the count `new_decision` numbers from never goes down and the copy's ID cannot repeat an earlier one. The `Unsent` loop then sends the copy, which goes `Attaching` before its post as above. The copy is saved before the incomplete decision is closed, so a stop between them leaves an open decision for the issue and the next pass only closes; the existing-copy check keeps that pass from saving a second one. The issue stays `AwaitingApproval` throughout.
   - A press on an incomplete message carries its old ID, which is `Attaching` or `Superseded`, never answerable again, whenever it is handled: before the resend, after it, or after the new request was answered. A reply there answers no decision either (the conversation route above). Only a message whose post attempt began after its ID was saved `Attaching`, and whose files were then shared, carries an ID that becomes `Pending`. A message Slack posted before a stop recorded it stays in the channel unresolved, with buttons that do nothing; the new request follows it.
   - PRD approval text: `The requirements of this issue are written down and reviewed; each PRD it writes or updates is attached in this thread. Approve them for the work to go on, or reply with what to change.`
9. **Executor sources** (`handoff.rs:executor_scope`). A planned issue's item filed without a task (review findings, quality) has the Work Plan and its task files as `governing_sources`, followed by every path of `prds()` while `prd_approved`. Direct Small implementation (the no-task branch without a Design Doc): while `prd_approved`, `governing_sources` is the issue followed by every path of `prds()`, comma-separated; otherwise the issue, as today. `direct_scope` unchanged. The quality step's direct-scope inputs come from the same branch.
10. **Handoff wording** (FR-5). The Inputs line in `design.md`, `design-review.md`, `adr.md`, `adr-review.md`, `ui-spec.md`, `ui-spec-review.md`, `prd-review.md`, `plan-review.md`:
   `- **requirement_context**: The issue's approved PRDs, comma-separated: the PRDs it writes or updates, approved together. The applicable requirements of every listed PRD are in scope, not only those of the first, and so are those of any other PRD under docs/prd/ that governs the behavior this issue changes although the issue did not change it (such as the product-wide PRD). The orchestrator's unchanged convergence record only when there is no approved PRD.` (`ui-spec.md` keeps its "(required)"; `test-design.md` keeps "Optional" and gets the same sentences; `prd-review.md` receives the convergence record, as the PRD is not yet approved, and gets the same line.)
   `codebase-analysis.md` and `ui-analysis.md` `prd_path`, `work-plan.md` `prd`: the issue's approved PRD paths, comma-separated, with the same in-scope sentence.
   `implement.md` `governing_sources`: "Authoritative requirement or artifact paths and unchanged governing values, the issue's approved PRDs among them when it has them: the applicable requirements of every listed PRD are in scope".
   `code-review.md` `governingDocuments`: "The issue's approved PRDs when it has them, and one or more Design Docs, or the resolved Work Plan when the caller has no Design Doc, as a list of document paths"; `security-review.md` `governingDocuments`: "Pass the approved PRDs when present, and Design Docs when present; otherwise pass the resolved Work Plan."
11. **Product documents**: AC-061 states that the PRDs an issue writes or updates are written or updated, reviewed and approved together, and passed on to the work after approval; UI Spec line 491 and M-11 say every PRD the issue writes or updates is attached in the thread, and that the request is sent again when a file could not be attached; `docs/GUIDE.md:143` the same; `docs/design/factory-core-design.md:98` names `prdUpdates` and "those PRDs", and the step table's `prd` row says the output reports every PRD in `paths`.
    Design documents that share these contracts are updated in this change so each states the same rule (design-sync of this design): `factory-core-design.md` (AC-061 line, `requirements` and `prd` step rows, the step summary and issue transitions route any scale with `prdUpdates` to `prd`); `owner-interface-design.md` (Channel AC, the re-post fact, the decision record's `attaching` status and the PRD exception to same-ID re-posting, `Channel::attach` over every file, the M-11/M-03 attachment prose, the plain-ID button value in the Field Propagation Map, the PRD approval transitions); `owner-replies-design.md` (a PRD approval whose files are not all shared is in the conversation row of the thread-root table); `owner-reminder-threads-design.md` (`overview::waits` takes every open decision, `Attaching` listed undelivered and not reminded); `events-and-error-notices-design.md` (a PRD approval's posted `decision` event follows its `Pending` save after the share); `replacement-work-plan-design.md` (AC-6 names every recorded PRD; the Small direct branch names the issue and every approved PRD).

Added design surface:

- **Addition**: `IssueRecord.prds`, the kept batch, and `prds()`.
  - **Current evidence**: the approval must attach every PRD (owner: "all reach me for approval") and every handoff must pass every PRD (owner: "all are passed on"); a rerun's output replaces the earlier one (`issues.rs:1103`), so the latest output alone can drop a PRD after a correction or the owner's reply, the Large issue's new PRD included, which no `prdUpdates` path names.
  - **Lower-surface insufficiency**: reading the latest output's paths, alone or with `prdUpdates`, leaves the new PRD to the agent's report on each run, which the PRD review's rerun (reconciliation only, `prd-review.md` § Output) cannot check; refusing a reduced output at `item set` would need the store to read the daemon's issue record and the earlier output. Keeping the paths in the record that already keeps the outputs needs neither.
  - **Subtraction result**: without it, a PRD correction that omits the new or an updated PRD sends the owner, and every step after approval, a partial batch; FR-2 to FR-4 fail (owner's answer).
- **Addition**: `prdUpdates` as an array, allowed at every scale (replaces, not adds, a field).
  - **Current evidence**: FR-1; a Large issue has no field to name the existing PRDs it alters.
  - **Lower-surface insufficiency**: a single path cannot name a feature PRD and the product-wide PRD; leaving naming to the PRD step does not route Small/Medium to it (`flow.rs:1147`).
  - **Subtraction result**: an issue altering two PRDs updates one; "all are written or updated" fails.
- **Addition**: `Store::open_prd` and its three calls.
  - **Current evidence**: agent-chosen paths now select several files the daemon reads and posts to Slack; ADR-0007 requires validated step output for the daemon's external writes, and `ovenspring-coding-principles` § Input and Output Boundaries requires that model output selecting a target cannot exceed the operation's scope.
  - **Lower-surface insufficiency**: a check only at the read boundary would leave an issue whose path fails with an approval that is never sent; a check only at `item set` would not cover a link changed after the step finished. One function serves both.
  - **Subtraction result**: a reported path such as `../../.env` or a link out of `docs/prd/` is read and attached to Slack.
- **Addition**: for a PRD approval only, read-before-post in `send_decision`, `Channel::attach` over every file in one share, and `DecisionStatus::Attaching` with `is_open()`/`is_answerable()` and its in-place supersede and resend under a new ID in `deliver_waits`.
  - **Current evidence**: the owner approves what is attached (UI Spec M-11); today a read failure posts the request without files and the decision is saved `Pending` before any attachment (`owner.rs:280-305`), so an attach failure, or a daemon stopped between two uploads, leaves an answerable request showing part of the batch; on restart `deliver_waits` retries only `Unsent` (`owner.rs:350`) and `open_decision` accepts `Pending` (`owner.rs:786`).
  - **Lower-surface insufficiency**: a `channel-error` event alone neither tells the owner at the decision nor resends anything. Keeping the posted decision `Unsent` until attached does not close it, because `Unsent` is answerable (`owner.rs:53, 786`); answerability needs a state of its own. Resending under the same ID leaves a press queued on the incomplete message able to approve once the resent one is `Pending` (presses carry only the ID); a new ID per post closes that with the existing `new_decision` and `supersede`. Saving `Attaching` only after the post leaves the window in which Slack has posted and the disk still says `Unsent`, which a press or the same-ID retry turns into an approval of a message with no files (I004); saving it before the post removes the window without another state. Sharing every file in one `completeUploadExternal` call (the call `attach` already makes, with more entries in its `files` array) keeps a failed upload from showing a partial batch; it does not cover the window between the post and the share, which `Attaching` covers, so both stay. Removing a closed decision record instead of superseding it lowers the count `new_decision` numbers from, so a later copy reuses an ID and overwrites the open copy (I004); superseding in place needs only the existing status.
  - **Scope**: the design approval (M-03) is outside it: it attaches one Design Doc on every issue, including issues with no PRD, which the owner excluded (`GH-86-spec-59`), so it keeps today's delivery.
  - **Subtraction result**: without the state, an interrupted or failed upload leaves the owner able to approve a partial batch; without the single share, a failed second upload shows the owner a thread with part of the batch; "all reach me for approval" fails.
- **Addition**: the `connected()` gate on posting a PRD approval, and `Timing::resend_wait` with the daemon's next-resend instant (in memory, beside `not_before`).
  - **Current evidence**: each resend spends a decision record (no record is removed), and the pass runs about every half second (`daemon_cmd.rs:281`); a post to an unconnected Slack always fails (`mod.rs:228-250`), and a Slack outage fails every post.
  - **Lower-surface insufficiency**: without them, every pass while Slack is unconnected or unreachable saves one more superseded decision per waiting approval, about two a second. The gate keeps the existing promise that decisions wait unsent while Slack is not connected; the wait bounds an outage to one record per waiting approval per `resend_wait`. An in-memory instant needs no persisted field: a restart resends at once, which is what the restart case needs.
  - **Subtraction result**: without the gate, a factory set up before Slack fills the decisions directory while it waits; without the wait, so does an outage.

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

#### The PRD batch

```yaml
Contract: IssueRecord::prds(&self) -> Vec<String>
Input: IssueRecord.prds, extended from each accepted PRD output (path and paths) and IssueRecord.prd_updates
Output:
  Type: Vec<String>
  Guarantees: empty without an accepted PRD output; otherwise every path any accepted PRD output of the issue reported, in first-reported order, then each prdUpdates path not among them
Invariants:
  - a path enters the batch once and is never removed; a later output that omits it leaves it in place
  - one PRD output path and no prdUpdates yields [that path] (today's value)
```

#### PRD path containment

```yaml
Contract: Store::open_prd(&self, issue, path) -> Result<File, StoreError>
Output:
  Guarantees: Ok (the open file) only for an existing file, opened from its canonical path following no link, whose canonical path (symbolic links followed) starts with canonicalize(worktree(issue)).join("docs/prd"), so it is inside the worktree even when docs/prd is a link
  Errors: Refused naming the path otherwise
```

#### Decision delivery

```yaml
Contract: DecisionStatus (serde lowercase) unsent -> attaching -> pending -> answered | superseded
Transitions:
  - unsent -> attaching: a PRD approval, while Slack is connected, saved before post_decision is called; the message is added to it when the post succeeds
  - unsent stays unsent: a PRD approval while Slack is not connected, or one whose documents cannot be read (nothing posted)
  - unsent -> pending: every other decision, the design approval included, after post_decision succeeded (as today; the design approval's file is attached after it, a failure logged)
  - attaching -> pending: the one attach call sharing every document succeeded, then the message's buttons were shown; the posted decision event is appended after this save
  - attaching -> superseded: deliver_waits, once the next-resend instant has passed or none is set, after a copy with a new ID is saved unsent (or one already exists); with a recorded message, that message is marked resolved with the resend note; without one, nothing is edited in Slack
  - any open -> superseded: supersede, as today
Invariants:
  - no decision record is removed, so new_decision never repeats an ID
  - is_answerable() is false for attaching: a press on it does nothing; reply_reaches gives a reply under it no recipient, so the reply takes the conversation route (owner-replies design) and answers nothing
  - a PRD approval is never unsent or pending while a post of it may exist without every document: an ID becomes pending only through its first and only post attempt, begun after it was saved attaching, once that post's documents are shared; a superseded ID is never answerable again
  - is_open() is true for attaching: request_approval adds no second decision, and the issue's open-decision views (overview::waits) list it undelivered, with no reminder
```

```yaml
Contract: Channel::attach(&self, thread: &MessageRef, files: &[(String, String)]) -> Result<(), ChannelError>
Input: every (file name, content) the request shows, in prds() order; the design approval passes its one file
Output:
  Guarantees (Slack): each file's bytes are uploaded first (getUploadURLExternal, POST), then one files.completeUploadExternal shares every file into the thread; an upload error shares nothing
  Errors: ChannelError naming the failed call
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `prdUpdates` | requirements output → flow, PRD request, batch | transformed (was `prdUpdate`) | JSON array of strings | serde `Vec<String>`, default `[]` | joined with ", " in the request sentence; appended to the batch |
| `paths` (PRD output) | PRD output → issue record → handoffs | preserved | JSON array of strings | appended to `IssueRecord.prds`; `prds()` then `join(", ")` into the entry text | `requirement_context`, `target`, `Existing PRDs`, `prd_path`, `prd`, `governingDocuments`, `governing_sources` (direct Small) |
| `paths` (PRD output) | PRD output → Slack approval thread | transformed | one file per path, shared together in one `attach` call | `open_prd`, then file name and content | in `prds()` order; the request is answerable only after the share, else superseded in place and resent under a new ID |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Validation | a PRD or `prdUpdates` path is missing or reaches outside `docs/prd/` | `open_prd` in `agent_set` | `item set` refuses, naming the path; the agent corrects it in its session | none |
| Validation / Infrastructure | a file of the batch is missing or fails containment when the approval is sent | `open_prd` or `read_to_string` in `document_of` | nothing posted; `channel-error` event naming the path; decision stays `Unsent`, retried each pass | the owner receives no partial request; the event shows the cause |
| External | Slack refuses an upload or the share | `attach` returns an error | `channel-error` event; nothing from that call is shared; the decision stays `Attaching`; once `resend_wait` has passed, a pass supersedes it in place (resend note on its message) and posts a copy under a new ID with every file | a press on the incomplete request does nothing, also after the resend, and a reply there answers no decision; the owner answers the complete one |
| Infrastructure | the daemon stops between posting and the share | `Attaching` on disk at restart | the first `deliver_waits` pass supersedes and resends as above; a copy saved before a stop is reused | as above |
| External / Infrastructure | the post fails, or the daemon stops after Slack posted and before the message was saved | `Attaching` with no message | `channel-error` event (post failure); once `resend_wait` has passed (at once after a restart), a pass saves a copy under a new ID, marks the old decision `Superseded` without a Slack edit, then sends the copy | a press on a message posted before the stop finds a superseded decision and does nothing, and a reply there answers no decision; that message stays unresolved above the new request |
| External | Slack is not connected | `connected()` is false | a PRD approval is not posted and stays `Unsent`; the prerequisites tell the owner, as today | the request is posted once Slack is connected |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice, one unit. Contracts, routing, request, approval, handoff and wording only deliver the outcome together; the riskiest part (every consumer seeing the whole batch) is proven by one integration test across them.

### Technical Dependencies and Implementation Order

1. **Core contracts** (`output.rs` `prd_updates`; `flow.rs` routing; flow test moved to the array and a Medium case with two PRDs)
   - Technical Reason: the daemon, the store check and samples read these types.
   - Prerequisites: none.
2. **Store** (`Store::open_prd`; `agent_set` check for PRD and requirements outputs)
   - Prerequisites: 1.
3. **Daemon** (`IssueRecord.prds` and `prds()`, `handoff::document` for `Step::Prd`, `executor_scope`, `Existing PRDs` label, `request_text`, `DecisionStatus::Attaching` with `is_open`/`is_answerable` at the eight sites, `send_decision`/`deliver_waits`/`document_of`, `Channel::attach` over every file with its Slack, `Unconnected` and `RecordingChannel` implementations, `Timing::resend_wait`, approval text)
   - Prerequisites: 1, 2.
4. **Step files and samples** (`factory/steps/*.md` wording; `crates/agents/tests/outputs.rs`: requirements accepts a `prdUpdates` array, refuses a string; PRD accepts `paths` with two entries)
   - Prerequisites: 1 (sample parsing).
5. **Product documents** (AC-061, UI Spec 491/M-11, GUIDE.md:143; the six design documents § 11 names already state the rule with this design)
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
| Slack | Yes (`RecordingChannel`, with switches that make `post_decision` or `attach` fail, or `connected()` false) | external I/O; records each attached file |
| Agents | Yes (scripted fake agents) | external process; the outputs are the contract under test |
| Flow, handoff, owner, store, issue record | No | the behavior under test |

### Data Layer Testing Strategy

N/A: outputs are JSON files in the state directory, parsed by serde; covered by the output samples and the integration tests.

### Integration Verification Points

- Large issue (`crates/cli/tests/issue_flow_int.rs`, extending `a_large_issue_has_its_prd_approved_and_its_change_reviewed_by_unit` or a sibling), with `prdUpdates` naming the product-wide PRD: the first scripted PRD output reports both paths, the PRD review returns a finding, and the correction's output reports only the product-wide PRD (it drops the new one); assert the review's recheck `target` and the approval both carry the two PRDs (two `Sent::Attached`), and the design item's `requirement_context` names both.
- Small issue with `prdUpdates`: after the approval, the `implement` item's `governing_sources` names the issue and both updated PRDs. A planned issue's correction: a unit test of `executor_scope` (its tasks, then every approved PRD).
- Late Large: a flow unit test in which an unresolved or medium issue's updates are approved, the scope check finds it Large, and `prd` runs and is approved again before design.
- A requirements output rewritten after `item set` to name a path outside `docs/prd/` is an `unreadable-output`, and no `prd` item is filed. `open_without_links` unit test: a file or folder swapped for a link on a resolved path is refused.
- A PRD approval is posted without buttons, and the message is updated to show them only after the share (the SlackStub request order, and an adapter test).
- Share failure: with the `RecordingChannel` switch making the first `attach` call fail, the thread records no `Sent::Attached`, and a press of Approve on the posted request leaves the issue `AwaitingApproval`; the next pass after `resend_wait` (set short in the test timing) marks it resolved with the resend note and posts the request again with both files under a new decision ID. A press of Approve carrying the first ID, handled after the resend, still leaves the issue `AwaitingApproval` (the I004 race); a press carrying the new ID proceeds.
- Unrecorded post (I004): a PRD decision file saved `attaching` with no message, and a press of Approve carrying its ID queued as a channel event before the pass (the daemon stopped after Slack posted it): the press leaves the issue `AwaitingApproval`, the pass marks that record `superseded` (the file remains) and sends one new decision with both files, and a later press with the old ID still does nothing.
- Repeated post failure (I004): with the `RecordingChannel` post-failure switch on for two resends, then off, the decision records of the issue keep distinct IDs (no file is overwritten or removed), and once posting works one `Pending` decision with both files exists; without the wait passing, a second pass saves no further copy.
- Unconnected: with a channel whose `connected()` is false, a PRD approval stays `unsent` across passes and no further decision record is saved.
- Restart: a decision file saved `attaching` with a message (as a daemon stopped before the share leaves it) is refused a press, and the first `deliver_waits` pass of a started daemon supersedes it and sends one new decision with both files; with an `Unsent` copy of the same kind and issue already saved beside it (a stop after the copy), the pass sends that copy and saves no second one.
- Single-file approvals: the existing PRD and design approval tests pass unchanged (one `Sent::Attached`, `ACME-130-prd.md`); a design approval whose `attach` fails is still `Pending` and answerable, as today.
- Reply and event on an incomplete PRD approval: with the first `attach` failing, an owner reply in the request's thread produces no `OwnerReplied` fact and leaves the decision unanswered (the conversation route receives it), and `events.jsonl` holds a `channel-error` and no `decision` line for that ID; the resent decision writes one `decision` line once `Pending`. The dashboard's `GET /overview` lists the `Attaching` decision with `delivered: false`.
- Slack `attach` (`crates/integrations/src/channel/slack.rs` tests with the recording transport): two files make two `files.getUploadURLExternal` calls, two uploads and one `files.completeUploadExternal` whose `files` lists both; a failed second upload makes no `completeUploadExternal` call.
- `Store::open_prd` unit tests: a file in `docs/prd/` is accepted; `../x.md`, a missing file, a link from `docs/prd/` to a file outside it, and a file reached through a `docs/prd` that is itself a link to a directory outside the worktree are refused. One `agent_set` test: a PRD output with an outside path is refused.
- `request_text`: a unit test (in `issues.rs`) for Large with updates and Medium with two updates. `prds()`: unit tests for an output that omits a `prdUpdates` path and for a later output that omits a path an earlier one reported.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: every PRD path an issue's requirements and PRD outputs name is in the batch that reaches the PRD review target, the approval thread (all attached or the request resent) and every post-approval handoff, the direct Small implementation included; no file outside `docs/prd/` is read; issues without a PRD receive what they receive today.
- **Verification method**: flow unit tests, output samples, `open_prd`, `prds()` and `request_text` unit tests, and the integration tests above through the daemon; the step-file wording is checked by the design/plan reviews against FR-5.
- **Verification timing**: the Large integration test after step 3.

### Early Verification Point

- **First verification target**: the Large integration test where the PRD output reports two paths and its correction drops the new PRD.
- **Success criteria**: two `Sent::Attached` on each PRD approval and a design `requirement_context` naming both paths.
- **Failure response**: a consumer that still sees one PRD reads the output outside `prds()`; route it through `prds()` rather than adding a per-consumer rule. If the batch itself lost the path, the append in the output-recording code is not reached for that run; fix it there.

### Output Comparison

- **Comparison input**: the existing tests' outputs (a PRD output with only `path`; ADR outputs with only `paths` or only `path`; issues without a PRD).
- **Expected output fields**: entry texts of `requirement_context`, `target`, `prd_path`, `prd`, `governingDocuments`, `governing_sources`; the single attachment `ACME-130-prd.md`.
- **Diff method**: the existing assertions in `crates/cli/tests/issue_flow_int.rs` and `crates/daemon/src/handoff.rs` tests pass unchanged.
- **Transformation pipeline coverage**: `prd output JSON + prdUpdates -> IssueRecord.prds -> prds() -> join(", ") -> entry text`; an issue without a PRD keeps the requirements output path; an issue with one PRD and no `prdUpdates` keeps that path.

## Design Boundaries

- **Intentional limitations**: issues that write or update no PRD are unchanged and are not handed PRDs (non-goal). On the PRD route, the handoff lists the PRDs the issue writes or updates, which the owner approved; other PRDs that govern the change are not listed but are stated in scope by the step files, and the receiving step reads them from `docs/prd/` (FR-5). After approval, `requirement_context` remains the PRDs only, as today.
- **Existing extension points used**: `DocumentOutput.paths` (consumers: ADR batch, now PRD); `Channel::attach` (consumers: PRD and design approvals; now every file in one share; the design approval passes one); `deliver_waits` (resend of an incomplete approval under a new ID, with `supersede` closing the incomplete one in place, editing its message only when it has one); `Timing` (`resend_wait`).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| An agent writes the old `prdUpdate` string field; serde ignores it and the PRD is not updated | Medium | Low | `requirements.md` names only `prdUpdates`; the output samples refuse a string `prdUpdates` |
| A Slack outage or a lasting share failure keeps resending: one superseded decision record per waiting approval, and with a share failure one resolved message, per `resend_wait` | Low | Low | `files:write` is a required scope the Slack connection checks (`slack.rs:362`); each failure is a `channel-error` event naming its cause; an unconnected Slack spends none |
| `files.completeUploadExternal` shares only some files of its array before failing | Low | Low | the call returns an error, so the decision stays `Attaching` and is superseded and resent; no ID of a partial thread becomes answerable |

## References

- GH-86 and the owner's answer `sources/answers/GH-86-spec-59.md`
- `docs/design/factory-core-design.md` § Steps
- `docs/prd/issue-design-and-implementation-prd.md` AC-061
- `docs/ui-spec/oven-spring-ui-spec.md` M-11
