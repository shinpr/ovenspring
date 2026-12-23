# Blocked reviews in run history

## Overview

A developer opening an issue, Records or a run can see that a review was blocked and read the reviewer’s explanation in the summary. History keeps the verdict independent of both the finding count and the availability of safe text.

## Background and Context

### Prerequisite Documents

- `docs/prd/oven-spring-product-wide-prd.md` (Improvement loop, AC-050, Security) and `docs/prd/dashboard-progress-prd.md` (AC-044–045, 048, 055, 079, 111) govern English wording, accessible local history, credentials and access to past runs.
- `docs/prd/dashboard-owner-journey-prd.md` AC-120–123 and `docs/ui-spec/dashboard-owner-journey-ui-spec.md` P4, P5 and P7 keep run links, results, session and configuration in their existing places.
- Under `docs/design/`, use the launch row shared by both GET endpoints in `owner-interface-design.md` (Dashboard server). Keep the launch context and timeline in `dashboard-owner-journey-design.md`, the sprint attribution in `issue-record-lifetime-design.md` §10 and the review round in `factory-core-design.md`.
- Under `docs/adr/`, ADR-0001, ADR-0002 and ADR-0005 keep the Rust binary, embedded React client and file board. Only the paired local reader and renderer change.

### External Resources Used

None. The repository contains the API producer, generated declarations and browser fixtures.

### Requirement Convergence

- **Outcome** — Developers reading dashboard run history can tell when a review was blocked and why (GH-239 and its Medium requirements record, convergence).
- **Non-Goals** — None stated.
- **Left open by the owner** — None.

### Standards and Assumptions

#### Applicable Standards

- [x] English, accessible in both themes, with an explicit textual result [explicit] — AC-050 and AC-048 above.
- [x] Derive presentation from one shared row [implicit] — Summary consumers below. Confirmed: Yes.

#### Assumed Behaviors

- [x] Both launch readers build the same row and detail flattens it (`crates/daemon/src/history.rs`, row, launch_rows, launch_detail, LaunchDetail). One change reaches both responses. Confirmed: Yes.
- [x] A blocked judgment survives reconciliation in `crates/core/src/output.rs` (found). Reuse that decision. Confirmed: Yes.

#### Quality Assurance Mechanisms

- [x] Adopted — `.github/workflows/ci.yml` offline gate for Rust formatting, Clippy, tests and build, including `crates/server/src/types.rs` generated declaration parity.
- [x] Adopted — dashboard job and `dashboard/package.json` check:all cover Biome, unused code, tokens, types, production build, Vitest and Playwright. The browser fixture lane uses the built bundle (`dashboard/playwright.config.ts`).

### Problem to Solve

GH-239 reports “0 findings” where the review could not finish. See Verdict and count for the information loss.

### Requirements

#### Functional Requirements

Show the block and recorded explanation directly on the issue, in Records and on the run page at any finding count. Make an unavailable reason explicit.

#### Non-Functional Requirements

Keep each result attributable to its attempt, with the same free-text protection as the issue title. Preserve run navigation, duration, cost and session access (AC-120–123).

## Acceptance Criteria (AC) - EARS Format

- [ ] **When** a review reports a block, the system shall identify it as blocked and show its recorded explanation in all three run summaries, including for zero findings and for a recheck with findings.
- [ ] **If** the explanation is missing or withheld, **then** each summary shall still identify the block and state that the reason is unavailable.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Change |
|---|---|---|
| Existing | `crates/daemon/src/history.rs` | Project verdict and review text together |
| Existing | `crates/server/src/api.rs`, `dashboard/src/api/types.gen.ts` | Mask and regenerate the shared response |
| Existing | `dashboard/src/lib/vocabulary.ts`, `dashboard/src/fixtures/issue.ts` | Format the result and default the nullable field |
| Existing | `dashboard/src/components/RunPanel/RunPanel.tsx` | Label a concurrent CLI failure separately from the review explanation |
| Existing | RunLine, RunPanel and Events CSS modules beside Summary consumers | Wrap long paths in results |
| Existing | History tests, `crates/cli/tests/dashboard_int.rs`, `dashboard/src/lib/vocabulary.test.ts`, `dashboard/e2e/owner-journey.fixture.e2e.test.ts` | Verification below |

### Code Inspection Evidence

| File/function | Relevance |
|---|---|
| `crates/daemon/src/lib.rs` finished and `crates/daemon/src/issues.rs` take_finished, done_fact | A reviewer can finish the item before its CLI exits. The daemon records a launch failure without changing the finished item and still consumes its verdict. |
| `crates/core/src/step.rs` role | Identifies reviewer assignments independently of whether an output exists |
| `crates/daemon/src/history.rs` raw_of, output_of, left_open | Read the named output, validate by step and retain maintained applied findings |
| `crates/daemon/src/issues.rs` check_reconciliation and `crates/daemon/src/download.rs` item_record | Standalone Result heading separates the request from report prose |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| crates/daemon/src/history.rs:result_of | Verdict and count | transform | Replace the clear/non-clear reduction. Blocked security can count two and ordinary code findings can count zero. Preserve pass and reconciliation semantics. | crates/core/src/output.rs:831-840,1121-1153 and crates/daemon/src/history.rs:1266-1278,2648-2656 |
| crates/daemon/src/issues.rs:read_output | Provenance of the reason | transform | Show both done reviews reporting a block and blocked reviewer items. Earlier usable findings retained for recovery can describe different work. Keep CLI failure separate. | crates/daemon/src/issues.rs:1212-1247,1796-1811 and crates/daemon/src/history.rs:1623-1656 |
| crates/core/src/output.rs:StepOutput::parse | Recorded explanation | transform | Use step-specific raw text omitted by typed outputs and distinguish general Result notes from explicit limitations. | factory/steps/code-review.md:71-86, factory/steps/scope-review.md:29, factory/steps/security-review.md:115-140, factory/steps/test-review.md:67-82, factory/rules.md:75 |
| crates/server/src/api.rs:mask_launch | Withheld explanation | transform | Extend title masking to review text. Credential read failure withholds text while keeping the verdict. | crates/server/src/api.rs:331-350,393-420 and crates/daemon/src/download.rs:103-120 |
| dashboard/src/lib/vocabulary.ts:runSentence | Summary consumers | transform | Both lists append the outcome after the link. The run page capitalizes it and separately displays CLI failure. Keep those conventions. | dashboard/src/components/RunLine/RunLine.tsx:20-34, dashboard/src/app/events/TimelineRow.tsx:50-62, dashboard/src/components/RunPanel/RunPanel.tsx:88-103 |

## Design

### Change Impact Map

Direct changes follow Implementation Path Mapping. Both launch responses gain the same detail field. Issue progress, review recovery, approvals, prompts, stored outputs, downloads and log rendering stay unchanged.

### Interface Change Matrix

| Existing | New | Conversion required | Compatibility method |
|---|---|---|---|
| RunResult | Add Blocked | Yes | Regenerate the union and cover all three vocabulary switches together |
| RunDetail | Add blocked_reason as Option<String> | Yes | Default to None and update both empty detail fixtures to null |

### Architecture Overview

Use one vertical slice through history, serving and the existing sentence formatter. The dashboard reads the result on the same poll as the rest of the launch.

### Data Flow

Launch ID → eligible board item and its output → row with result and detail → masked list or flattened detail → shared sentence → three plain-text summaries.

### Integration Points List

| Integration point | Invocation | Old | New | Switch | Verification |
|---|---|---|---|---|---|
| History | Both readers call row | Boolean check | Explicit result and report | Replace mapping | Stored attempts |
| HTTP | Both handlers call mask_launch | Title | Title and reason | Extend helper | Compare JSON |
| Dashboard | Summary consumers call runSentence and resultTone | Count alone for blocks | Block and explanation | Regenerated types | Browser journey |

### Main Components

History owns attribution and interpretation of typed verdicts. The server owns withholding and masking through its existing credentials reader. Vocabulary owns English result wording and tone for all three callers.

### Selected Design

1. Keep row’s higher-attempt test over all launches. Pass only the latest item to result classification. Keep running and preparation checks first. For an ended work attempt, check for a terminal review block (step 3) before classifying CLI failure. Otherwise retain the existing order of CLI failure (Retried for a superseded attempt, Failed otherwise), failed item, then ordinary output. Keep earlier attempts’ existing round and task context while denying them current output, count and reason.
2. When classification or detail needs output, read raw_of once and use StepOutput::parse for the item step. Keep the raw review fields needed below alongside that parse (as in issues.rs read_output). Share this observation with detail so the count and explanation describe the same verdict. Keep existing callers of output_of outside this projection unchanged.
3. For the latest reviewer item (`Step::role() == Role::Reviewer`), return Blocked when its board status is Blocked or when its status is Done and the parsed check_result is Blocked. An explicit board block holds even with missing, invalid or competing output. A failed or unfinished item cannot override a CLI failure with a leftover verdict. When ordinary output classification is reached, match check_result exhaustively — Clear → Pass, Findings and MaintainedApply → Findings, Blocked → Blocked, None → Done. Preserve the agreements check’s empty-list rule and existing behavior for other steps. Only reviewer items gain the board-status rule.
4. Admit Blocked through detail’s terminal result guard. Preserve found from valid output including zero, using left_open for test, code and security and the direct array length for scope. Keep null when unknown. Populate blocked_reason only for Blocked from the review sources below. Keep launch_detail’s independent failure value even when the review blocked. The **new result** is necessary because counts overlap (Verdict and count). The **nullable text** is necessary because the lists lack detail-only messages and the block remains known when text is withheld.
5. Apply the existing mask in mask_launch to row.detail.blocked_reason before either response leaves the server. Regenerate declarations through the server’s OVENSPRING_WRITE_TYPES=1 test mode, then check parity without it.
6. In stepWords use the interrupted form “was reviewing …” for blocked. Keep did’s round suffix. In outcome lead with “blocked”, follow with “ · ” and the supplied text or “reason unavailable”. Keep positive counts as a final pluralized fragment. Omit zero and unknown counts on blocked lines. Use the existing fail tone in resultTone. Preserve all other branches. In RunPanel’s Result, when a blocked run also carries a failure, label the separate paragraph “CLI error” in place of “Why” so it cannot read as the cause of the block. Keep the existing failure wording for other results. Allow overflow-wrap: anywhere on the result-bearing .text, .message and .lead in RunLine.module.css, Events.module.css and RunPanel.module.css respectively. The grids constrain width and the base rule in dashboard/src/styles/base.css covers code elements only. A long unbroken path must stay readable without obscuring adjacent metadata.

### Data Contracts

**Recorded explanation.** For a validated blocked review read the following optional text, retaining source order. Accept only nonblank strings, trim surrounding whitespace and join fragments with “ · ”. Ignore malformed optional members independently of verdict validation.

| Record | Text to show |
|---|---|
| Code or scope | Entries of limitations, which describe the judgments prevented |
| Security | summary plus any distinct findings[].description labeled “Finding” since a committed credential can be recorded there even with a generic summary. Never identify an arbitrary finding as the cause. |
| Test, code recheck or absent structured explanation | Use the reviewer’s Result below |

Use the trimmed body after the standalone `## Result` line as “Review notes — …” when structured explanation is absent. Security findings alone still allow this fallback. Keep their labeled descriptions after the notes. For an item explicitly stopped via board status, use its notes first and retain any distinct structured explanation from a validated blocked output. Keep the full report when using prose so a later explanation survives. Do not infer causality from prose, a finding count, a reconciliation entry or a previous review. Where only general notes or finding descriptions exist, identify the lack of a separate reason (“no separate reason recorded”) alongside that context. No usable text yields null. Keep labels with their text in the one projected string. Never include the request or the entire JSON object.

### Field Propagation Map

| Field | Boundary | Status | Serialized format | Consumer parse rule | Detail |
|---|---|---|---|---|---|
| verdict / status | Output file → history | preserved | JSON string "blocked" under verdict for code/scope or status for test/security | StepOutput::parse then check_result | Independent of board status |
| status, body | Item → history | preserved | Front line `status: blocked`, Markdown Result | Item::parse and standalone heading | Latest reviewer attempt only |
| limitations, summary, findings | Output → history | transformed | JSON array of strings, string, array of objects with description string respectively | Recorded explanation above | Optional |
| result | LaunchRow → both HTTP bodies → vocabulary | transformed | JSON string "blocked" or existing lower-case value | Generated RunResult, explicit switch cases | Top level in either row |
| detail.blockedReason | RunDetail → both HTTP bodies → outcome | transformed | JSON string or null, camelCase | Accept a nonblank string only for blocked, otherwise unavailable | Masked before serialization |
| failure | LaunchEnd → LaunchDetail → RunPanel | preserved | Top-level JSON string or null on run detail only | Display non-null text separately | Never supplies blockedReason |
| detail.found, detail.round | Both HTTP bodies → vocabulary | preserved | JSON integer or null | Existing numeric handling | Round from second onward |

### State Transitions and Invariants

A running review shows Running until the ended launch is read. A block belongs only to that attempt. A later round has its own item. A retry of the same item prevents borrowing its current state for an earlier attempt. Each response is derived afresh without client state or a history write.

### UI Action - API Contract Mapping

| UI action | API endpoint | Request | Response | Error contract |
|---|---|---|---|---|
| Read issue or Records | GET /api/v1/launches | Existing issue/sprint filters or full timeline | LaunchRow[] | Existing list errors |
| Open run | GET /api/v1/launches/{id} | Existing attempt ID | Flattened LaunchDetail | Existing missing run 404 |

### Error Handling

Missing or invalid output alone leaves the existing Done default after higher-priority outcomes. Explicit board blocks still use Result. Missing text or unreadable credentials produces “blocked · reason unavailable” without failing the request. Existing loading, empty and request error states stay intact.

### Existing Data and Work at Upgrade

Read active and archived items in place. No migration, log reconstruction or new persisted data. The binary ships both ends of the local contract together.

## Security Considerations

Keep the local server’s existing access checks (AC-055). Treat agent output as untrusted text. Use download::mask through the server helper for held values and recognized tokens, withholding when credentials cannot be read. Keep text out of new logs and error messages. Render as React text with no Markdown, HTML or generated links.

## Test Boundaries

### Mock Boundary Decisions

Use real temporary records, parsing, credentials and HTTP handlers. Stub only the browser’s API using `dashboard/e2e/support.ts` serve. Keep the production router and rendering.

### Data Layer Testing Strategy

Use temporary launch lines (`crates/daemon/src/records.rs`), active or archived Item files (`crates/core/src/item.rs`) and output JSON (`crates/core/src/output.rs`). The existing rerun_count helper forces Findings and cannot prove classification.

### Integration Verification Points

- History tests exercise launch_rows and launch_detail. Cover scope limitations, test Result only, a blocked reviewer item without output, blank report, and the comparison cases below. Keep a blocked non-review step as a control.
- Prove the combined block and CLI failure of the Early Verification Point once, over HTTP, where both endpoints call the history readers.
- Extend the HTTP masking coverage beside free_text_newly_served_with_launches_is_masked. Use synthetic held and token-shaped values in review text. Both endpoints must retain surrounding text with [masked], then return null text and blocked when the credentials file is unreadable.
- In vocabulary.test.ts cover unavailable wording, tone and count handling. Use one fixture journey with the same repeated blocked code review, zero findings and a long path in its limitation on the issue, in Records and on run detail. Include a distinct CLI failure in run detail. Verify all three summaries show the limitation and the run page labels the error separately as “CLI error”. Read the result beside both links, follow to the same run and verify the capitalized result, readable wrapping, session, time and cost.

## Verification Strategy

### Correctness Proof Method

L2 stored projection and HTTP checks establish attribution and safe data. L3 generated parity and dashboard type checks cover contract wiring. L1 fixture-e2e observes the three summaries through the built application.

### Early Verification Point

First exercise the combined block and CLI failure below through both history readers alongside an earlier overloaded attempt of the same item. Require the latest ID alone to expose the block, zero count and limitation, with its CLI failure intact in launch_detail. If either fact is lost or the earlier attempt inherits the review, revisit row eligibility and result precedence before building the UI.

### Output Comparison

For identical stored launches compare old and new result and detail fields by ID, then compare served JSON and rendered wording. Preserve IDs, round, cost and times. Use these literal expectations.

| Input | Previous result and found | Expected result, found and visible outcome |
|---|---|---|
| Done code review, verdict blocked, empty findings, limitations ["Diff unavailable"] | findings, 0 | blocked, 0, “blocked · Diff unavailable” |
| Same done code review with launch failure “Process exited 1” | failed, null | blocked, 0, “blocked · Diff unavailable” in all summaries, plus “CLI error: Process exited 1” on the run page |
| Failed code review item with that CLI failure alone | failed, null | failed, null, “failed” with the existing failure explanation on the run page |
| Security round 2, status blocked, summary “Plan unreadable”, one new finding without description and one maintained apply (history.rs rerun fixture) | findings, 2 | blocked, 2, “blocked · Plan unreadable · 2 findings” with round 2 in action |
| Code needs-improvement with empty findings | findings, 0 | findings, 0, “0 findings” |
| Clear code review | pass, 0 | pass, 0, “pass” |
| Earlier overload retried | retried, null | retried, null, existing provider wording |

## Design Boundaries

Use only records attributable to the launch. The projection cannot recover overwritten evidence. The history readers, mask_launch and runSentence remain the only integration path.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|---|---|---|---|
| Result prose mixes context with an explanation | Readers could mistake a note for the cause | Unknown | Keep the source label and test a multi-paragraph report with the explanation last |
