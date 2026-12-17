# Save in a dashboard prototype Design Document

## Overview

GH-217 restores the prototype’s own Save action in the dashboard. Allow local form handling in both sandboxes while keeping the prototype isolated and blocking form submissions to URLs.

### Referenced UI Spec

[Dashboard owner journey](../ui-spec/dashboard-owner-journey-ui-spec.md), P2 Decision material, continues to govern the titled frame, focus, selected run and answer destinations.

## Background and Context

### Prerequisite Documents

Paths are relative to `docs/`.

| Source | Commitment |
|---|---|
| `prd/oven-spring-product-wide-prd.md` § Goal loop, AC-050 and Security | Inspect material locally, answer in the chosen channel, preserve English UI and credential boundaries |
| `prd/dashboard-owner-journey-prd.md` AC-113, AC-119 and `prd/dashboard-progress-prd.md` AC-048, AC-055 | Working in-page prototype, sandbox, accessibility and local dashboard isolation |
| `prd/owner-decisions-in-slack-prd.md` AC-029, AC-031 | The existing notice opens the material. Save cannot approve it. |
| `adr/ADR-0001-rust-single-binary.md`, `adr/ADR-0002-embedded-web-dashboard.md`, `adr/ADR-0003-binary-distribution.md`, `adr/ADR-0005-file-board-and-state-outside-repository.md` | Keep the embedded React dashboard, local Rust endpoint, distribution and file layout |
| `design/issue-record-lifetime-design.md` § Selected Design | Keep sprint selection and retained copies |
| `design/dashboard-owner-journey-design.md` and `design/issue-cleanup-design.md` § Security Considerations, `design/owner-interface-design.md` prototype GET row | Keep path containment, opaque origin and `nosniff` for live and retained copies. |

### Requirement Convergence

- **Outcome** — Turn on a setting and click Save in the dashboard preview. The dialog closes and the prototype shows the setting on just as when opened directly.
- **Non-Goals** — None stated.
- **Left open by the owner** — None.

### Standards and Assumptions

#### Applicable Standards

- [x] `[explicit]` Self-contained HTML simulates actions locally. See `factory/steps/prototype.md` § Output and Owner evaluation.
- [x] `[implicit]` The same response policy applies across run lifetimes. Confirmed by the three HTTP checks under Verification Strategy.

#### Assumed Behaviors

- [x] **Confirmed Yes for submit-driven Save.** The [HTML form submission algorithm](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-algorithm) checks sandbox restrictions before dispatching submit. [CSP form-action](https://www.w3.org/TR/CSP3/#directive-form-action) checks navigation separately. The GH-217 analysis comparison (References) saw the dialog stay open and output Off with either scripts-only restriction. Changing both as below produced closed and On in Chromium with an opaque origin. This establishes a representative failure. The issue does not identify the original handler.

#### Quality Assurance Mechanisms

- [x] Adopted for dashboard TSX and fixtures — Biome, unused code, tokens, types, build, Vitest and Chromium via `dashboard/package.json` check:all and `dashboard/playwright.config.ts`.
- [x] Adopted for Rust handler and integration tests — rustfmt, Clippy and Cargo tests from `.github/workflows/ci.yml` offline gate. Existing release and dependency checks remain in CI.
- [x] Adopted for served HTML — AC-113 and AC-119 isolation and interaction checks below.

### Problem to Solve

The owner reports that the same setting saves directly but stays off in the dashboard.

### Current Challenges

**Local Save interaction** has two independent restrictions. The existing browser fixture omits one and tests focus on a button, which can work even when submit never fires.

### Requirements

#### Functional Requirements

Let the selected prototype complete its own Save interaction in place.

#### Non-Functional Requirements

Preserve sandbox isolation, local access, keyboard access and approval separation under AC-048, AC-055, AC-113 and AC-119.

## Acceptance Criteria (AC) - EARS Format

### Save in the selected prototype

- [ ] **When** the owner enables a setting and clicks Save in the dashboard preview, the dialog shall close and the prototype shall show the enabled setting.
- [ ] **While** the prototype runs, it shall remain isolated from dashboard data and approval actions, with native form navigation blocked.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|---|---|---|
| Existing | `dashboard/src/app/issue/PrototypePage.tsx`, `crates/server/src/api.rs` | Frame and HTML response |
| Existing | `dashboard/e2e/support.ts`, `dashboard/e2e/owner-journey.fixture.e2e.test.ts` | Fixture response and interaction |
| Existing | `crates/cli/tests/{dashboard_int,issue_cleanup_int,issue_record_lifetime_int}.rs` | Real response assertions |

### Integration Points

The browser loads the selected run through the frame’s GET and applies both policies to that document.

### Code Inspection Evidence

| File/Function | Relevance |
|---|---|
| `crates/daemon/src/records.rs:run`, `crates/daemon/src/history.rs:prototype_html` | Resolve occurrence and contained HTML independently of presentation |
| `dashboard/e2e/support.ts:prototypeOf` | Route fulfillment accepts headers on a successful HTML response |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| dashboard/src/app/issue/PrototypePage.tsx:PrototypePage | Local Save interaction | transform | Enable local submit handlers in both policies. Approval stays outside. | dashboard/src/app/issue/PrototypePage.tsx:69-74, crates/server/src/api.rs:252-260, board/active/20261217-132400-codebase-analysis-GH-217.md § Result |
| crates/server/src/api.rs:get_prototype | Isolation and direct HTTP access | transform | Keep opaque origin and deny form destinations on the response even without a parent. | crates/server/src/api.rs:244-260, crates/server/src/host.rs:1-5, docs/design/owner-interface-design.md:244, docs/design/dashboard-owner-journey-design.md:364, docs/design/issue-cleanup-design.md:485 |
| crates/daemon/src/issues.rs:keep_prototype | Existing copies | preserve | Keep availability, selection and content for both submit and click handlers. | crates/daemon/src/issues.rs:2041-2069, crates/daemon/src/history.rs:631-632, docs/ui-spec/assets/dashboard/index.html:1345, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:1081-1095 |

## Design

### Change Impact Map

- Direct impact covers the two policies and their checks in Implementation Path Mapping.
- Indirect impact covers direct visits to the prototype endpoint and retained HTML on its next load.
- Run resolution, factory instructions, dashboard settings and approval delivery stay unchanged.

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| Scripts-only frame and GET response | Policies below | No | Same URL, status, media type and body |

### Architecture Overview

The dashboard selects the document. The server constrains it even on direct access. The document owns the simulated interaction.

### Data Flow

Issue detail → resolved run URL → run lookup → validated live path or retained HTML → sandboxed document → local Save result.

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|---|---|---|---|---|---|
| Embed | PrototypePage | Scripts only | Local forms and scripts | iframe attribute | Chromium |
| Serve | get_prototype | Scripts only | Local forms and scripts with no form destinations | Response CSP | Rust HTTP assertions and browser fixture |

### Main Components

- **PrototypePage** depends on polled IssueDetail and renders the selected iframe or missing message. RequestContext continues to show where to answer.
- **get_prototype** depends on history::prototype_html and supplies the response policy for every successful read.

### Selected Design

For **Local Save interaction**, set the iframe sandbox to `allow-scripts allow-forms`. For **Isolation and direct HTTP access**, send the following enforcing header on every successful prototype HTML response, whether live or retained.

```http
Content-Security-Policy: sandbox allow-scripts allow-forms; form-action 'none'
```

Both permissions must change for the browser to dispatch submit. The added form-action restriction preserves the previous block on native form destinations once forms are enabled. The prototype’s handler can cancel submission, apply the value and close its dialog. Keep the frame sandbox across document changes and the response sandbox independent of embedding. **Existing copies** need no injected code, parent messaging or new storage.

### Data Contracts

#### GET /api/v1/issues/{key}/prototype

Input is a key and optional sprint. Resolve a named known sprint only, otherwise use the working run then latest history when the parameter is absent. Read the prototype output’s relative path within the canonical checkout, rejecting absolute paths, parent traversal and escapes. Use the retained UTF-8 copy for history or a gone checkout. Return unchanged HTML with 200, `text/html; charset=utf-8`, the policy above and `X-Content-Type-Options: nosniff`. See Error Handling for failures.

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|---|---|---|---|---|---|
| prototype | IssueDetail → frame | preserved | JSON boolean | Render frame only on true | Historical availability also requires readable copy |
| key | Detail → GET | preserved | JSON string → encodeURIComponent(key) in path | Axum Path<String> decodes segment | Record lookup |
| sprint | Detail → GET | preserved | JSON string → `?sprint=` via URLSearchParams, omit for null | Query<RunQuery> decodes optional string | Use resolved run |
| sandbox | React → browser | transformed | Space-separated tokens above | Browser applies iframe restrictions | Local Save interaction |
| Content-Security-Policy | GET → browser | transformed | Exact header above | Browser enforces both directives and any frame restrictions | Isolation and direct HTTP access |

### State Transitions and Invariants

Dialog open, saved value Off → toggle draft On → Save dispatches submit → dialog closed, saved value On. The draft alone cannot establish success. The approval and dashboard configuration never change through this interaction.

### UI Error State Design

| Component / Screen | Loading | Empty | Error | Partial |
|---|---|---|---|---|
| P2 | Existing Contact | Missing-copy message | Contact for failed detail poll | Keep available detail and existing approval resolution |

### Client State Design

| State Category | State | Management Method | Sync Strategy | Reset/Clear Behavior |
|---|---|---|---|---|
| Server | Issue detail | usePoll | Key and sprint | Existing run lifecycle |
| Local | Draft and saved value | Prototype script | In document | Prototype controls initialization on load |

### UI Action - API Contract Mapping

| UI Action | API Endpoint | Request | Response | Error Contract |
|---|---|---|---|---|
| Open preview | Prototype GET above | Selected run | HTML | Existing HTTP failures |
| Save | None | Local submit | Prototype updates | Existing form validation |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| Unavailable | Unknown run or escaping path | No HTML | Keep 404 | No substitute copy |
| Internal | Daemon error | Err | Existing generic 500 | Preview unavailable |
| Policy | Uncanceled submit to URL | Browser CSP check | Block navigation | Document stays in place |

### Existing Data and Work at Upgrade

Read live and retained copies through the same path on load. No record or HTML conversion. Already loaded documents acquire the policies on reload.

## Security Considerations

Keep the local Host check, JSON write requirement and absence of preflight grants in `crates/server/src/host.rs`. Treat the HTML as untrusted. Neither sandbox grants same-origin access, popups or top navigation. Keep path validation at the reader. Form-action restricts native form destinations only. No credentials, draft values or new diagnostics cross into the dashboard.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---|---|---|
| Dashboard HTTP in Playwright | Yes | Add the exact successful response CSP to prototypeOf. Exercise real routing, frame and browser enforcement. |
| Rust HTTP and storage | No | Existing temporary worktrees and history prove actual headers, selection and containment missing from the fixture. |

### Data Layer Testing Strategy

Reuse IssueDetail in `crates/daemon/src/history.rs` and existing live and retained test files. No database schema changes.

### Integration Verification Points

Check the browser interaction once under both policies and the real response across copy lifetimes.

## Verification Strategy

### Correctness Proof Method

One vertical change covers frame and response. In `dashboard/` build with `pnpm run build` then run `pnpm run e2e owner-journey.fixture.e2e.test.ts` (L1 browser interaction). At the root run `cargo test -p ovenspring --test dashboard_int --test issue_cleanup_int --test issue_record_lifetime_int` (L2 HTTP). Update the three policy expectations to the literal in Selected Design.

### Early Verification Point

Use the owner journey’s selected Copy B with Try it opening a labeled checkbox dialog. Retain keyboard and Copy A checks. Only the form submit handler cancels navigation, copies the checkbox value to a separate visible output and closes the dialog. Verify Off before Save, then closed and On after clicking Save. Expect failure with the old restrictions and success with both changes.

Check `self.origin` in the frame equals the string `"null"`. For an uncanceled form aimed at a local test URL, observe an enforcing `securitypolicyviolation` for `form-action` and no destination request. Register observers before submission. If Save fails or isolation is lost, revisit the policy before proceeding.

### Output Comparison

Use identical fixture HTML and actions across the policy change. Compare dialog visibility and output text against the earlier Chromium result. For identical key and optional sprint, compare HTTP status, body and headers to the existing fixture literals from checkout, release and history. Only CSP changes on success. Retain nosniff checks and 404s for traversal and unknown sprint.

## Design Boundaries

The existing iframe and HTML endpoint support local simulation. GH-217 supplies no requirement for persistence across reloads or an actual settings write.

## References

- [GH-217](https://github.com/shinpr/ovenspring/issues/217) § Problem.
- Factory state `outputs/20261217-132235-requirements-GH-217.json` § convergence and `outputs/20261217-132400-codebase-analysis-GH-217.json` § focusAreas. The comparison cited under Local Save interaction is archived at `board/archive/20261217-132400-codebase-analysis-GH-217.md` § Result.
