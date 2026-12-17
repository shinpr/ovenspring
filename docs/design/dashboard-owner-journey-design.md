# Dashboard owner journey Design Document

## Overview

Now lets the owner compare the work behind the sprint purpose after time away. The local dashboard follows outstanding requests to where the owner acts and follows a particular attempt through its session to the settings that control future runs.

### Referenced UI Spec

[Dashboard owner journey](../ui-spec/dashboard-owner-journey-ui-spec.md) governs component responsibilities, states, interactions, focus and visual acceptance. Follow its Prototype Management exceptions when translating [the attachment](../ui-spec/assets/dashboard-owner-journey/prototype.html). [Information and navigation design](../ui-spec/dashboard-information-design.md) sections 2–5 govern emphasis and journeys.

## Background and Context

### Prerequisite Documents

Paths below are relative to `docs/`. The new UI Spec replaces post-setup presentation under `ui-spec/oven-spring-ui-spec.md` § Dashboard redesign.

| Source | Constraint retained |
|---|---|
| `prd/oven-spring-product-wide-prd.md`, `prd/dashboard-owner-journey-prd.md`, `prd/dashboard-progress-prd.md` | English, owner journey, AC-112–128, AC-043–045, 048–049, 055, 079, 111 |
| `prd/factory-recovery-prd.md`, `prd/owner-decisions-in-slack-prd.md`, `prd/sprint-management-prd.md` | Pause, cancel, exceptions, escalation, authority and destinations, proposal, goal, review and storage |
| `prd/events-and-error-notices-prd.md`, `prd/record-export-prd.md`, `prd/issue-intake-filter-prd.md` | Event attribution, notices, masked scope downloads, filter and depth |
| `prd/install-and-set-up-prd.md`, `prd/agent-configuration-prd.md`, `prd/merge-gate-prd.md` | Setup gate, checks and credentials, version, role and shared capabilities, merge and review rules |
| `prd/issue-design-and-implementation-prd.md`, `prd/code-and-pull-request-review-prd.md` | Read existing stages, decisions, checks and dispositions without changing the work |
| `adr/ADR-0001-rust-single-binary.md`, `adr/ADR-0002-embedded-web-dashboard.md`, `adr/ADR-0003-binary-distribution.md`, `adr/ADR-0005-file-board-and-state-outside-repository.md` | Embedded React/TypeScript, Vite, Storybook, local Rust server, existing release and file model |
| `adr/ADR-0004-slack-socket-mode-channel.md`, `adr/ADR-0006-agent-launch-permissions-and-guard.md`, `adr/ADR-0007-daemon-owns-external-writes.md`, `adr/ADR-0008-owner-session-status-line-and-mcp-server.md`, `adr/ADR-0009-approvals-through-mcp-elicitation.md` | Preserve communication, guard, write and approval boundaries |
| `design/owner-interface-design.md`, `design/factory-core-design.md`, `design/issue-record-lifetime-design.md`, `design/events-and-error-notices-design.md`, `design/distribution-design.md` | Local operations, occurrence selection, event folding and version disclosure |
| `design/correction-under-way-design.md`, `design/review-feedback-progress-design.md`, `design/escalation-design.md`, `design/owner-reminder-threads-design.md`, `design/session-errors-and-pause-design.md` | Activity, feedback and counters, delivered waits, pause and notices |
| `design/talk-with-the-factory-design.md`, `design/slack-direct-message-design.md`, `design/owner-session-mcp-design.md`, `design/agreements-on-this-machine-design.md`, `design/person-reviews-form-design.md` | Connection recovery, places, session offers, storage and repeated field behavior |
| `design/github-git-identity-design.md`, `design/agent-commit-identity-design.md`, `design/antigravity-cli-design.md`, `design/issue-filter-design.md`, `design/issue-tree-intake-design.md` | Checked remote and account, launch warnings, intake settings |

For the post-setup dashboard, the following decisions supersede the corresponding instructions and test expectations in the earlier designs above. Keep their other guarantees (AC-113).

| Earlier design under `docs/design/` | Replacement contract |
|---|---|
| `owner-interface-design.md` (Dashboard app), `events-and-error-notices-design.md` (navigation and Activity) | The Field Propagation Map and UI Spec Transition Conditions replace the Connections default and separate history links. Records is current on both timeline routes (AC-112, 123). |
| `events-and-error-notices-design.md` (Events read, GET events and browser requests) | Records timeline replaces single-subject attribution, the launch lookup failure response, event-only filter options and browser paging by sequence. The events endpoint still serves events alone and supports the existing query parameters. |
| `issue-record-lifetime-design.md` (issue page AC and `IssueDetail.sprint`) | F2 replaces the issue-to-prototype link. P4 lists the recorded path when available. Only the notice opens P2, which retains the selected copy and links to that occurrence on P4 (AC-119, 122). |
| `agreements-on-this-machine-design.md`, `person-reviews-form-design.md`, `issue-tree-intake-design.md` | Under Settings tasks, the browser replaces `general` with `storage` for folder policy and `merging` for review kinds. Depth moves from `tracker` to `connections` (AC-125, 128). |
| `talk-with-the-factory-design.md`, `slack-direct-message-design.md`, `session-errors-and-pause-design.md`, `events-and-error-notices-design.md` | Communication owns ways and Slack settings. Error notices move from Connections to Communication for every choice of ways. One `communication` request replaces the separate `ways`, `slack` and `notices` browser saves. Legacy sections remain available to existing callers. |

### External Resources Used

None. The prototype, tokens, schemas and service substitutes are local. Live services supply no design inputs.

### Requirement Convergence

- **Outcome** — N/A — covered by [dashboard owner journey PRD](../prd/dashboard-owner-journey-prd.md#success-criteria).
- **Non-Goals** — N/A — covered by [the same PRD](../prd/dashboard-owner-journey-prd.md#future--out-of-scope).
- **Left open by the owner** — None. GH-192 answers spec-162 and prototype-168 define progress as evidence of work. Spec-164 retains one MCP list. Prototype-169 through 171 preserve capabilities, joint role editing and independent shared access.

### Standards and Assumptions

#### Applicable Standards

- [x] [explicit] ADR-0002 and the UI Spec § Environment Constraints and Accessibility Requirements govern the embedded browser surface.
- [x] [implicit] Rust owns JSON types, generated into the matching bundled client. Confirmed in `crates/server/src/types.rs` and `dashboard/src/api/client.ts`.
- [x] [implicit] Route components own reads and view components receive data and actions. Confirmed in `dashboard/src/app/{issue/IssuePage,events/EventsPage,settings/SettingsPage}.tsx`.

#### Assumed Behaviors

- [x] Confirmed yes. `records.rs:stamp_run` records the sprint where available. `LaunchStart` and `DecisionRecord` carry nullable sprint IDs. Exact joins are possible and gaps stay unassigned.
- [x] Confirmed yes. `crates/core/src/flow.rs:filing,recheck,recheck_round,judged` separate review numbers from applied corrections. A recheck can follow an unreported check. Count evidenced corrections separately.
- [x] Confirmed yes. `crates/server/src/lib.rs:Shared`, `settings.rs:save_pair` and `setup.rs:save_connection,write_config` already serialize writers and separate service checks from file changes. Grouping can happen before persistence.
- [x] Confirmed yes. `dashboard/.storybook/preview.tsx` configures axe failures for the rendered theme. The earlier analysis's absence of a standalone checker does not require a new dependency.

#### Quality Assurance Mechanisms

- [x] Adopted for dashboard sources and stories — `dashboard/package.json` check:all, Biome, Knip, generated token check, tsc, Vite, Vitest and Playwright. Use `dashboard/playwright.config.ts` and `dashboard/e2e/support.ts` for fixture journeys.
- [x] Adopted for Rust — formatting, strict Clippy, workspace tests including type equality and HTTP integration, release build and dependency checks per `lefthook.yml` and `.github/workflows/ci.yml`. Retain staged secret scanning. No pipeline change.

### Problem to Solve

A quiet channel and a busy factory can look alike. The owner needs to see repeated effort, unfinished work and dependencies, then inspect the right attempt and change future behavior without losing edits.

### Current Challenges

The overview lacks phase history and spend. A single event subject loses an explicit sprint on issue events. An editor can save a single role or a broad general section, while the new tasks cross those boundaries.

### Requirements

#### Functional Requirements

Deliver the UI Spec's P1–P8 and flows F1–F6, preserving the operations in the prerequisite documents. Keep decisions and resume in chosen channels, code review on GitHub and preview initiation at eligible requests.

#### Non-Functional Requirements

Use the dashboard PRD's one-poll freshness and local access, the product-wide credential restrictions and the UI Spec's browser, responsive and WCAG 2.2 AA requirements. Existing history is the limit on precision.

## Acceptance Criteria (AC) - EARS Format

- [ ] **While** setup is complete, the shell shall show the full linked goal and three destinations on every page. **When** goal editing succeeds or is canceled, it shall restore the originating view (AC-056, 112–113).
- [ ] **While** sprint work changes, Now shall keep each issue in one stable position, show actual endings, review repetition, phase time and reported or missing cost, and explain stops and remedies without empty request sections (AC-114–116, 126).
- [ ] **When** a request waits, the applicable pages shall identify its actual ask, held work and available destinations, including older waits and indirect dependencies. **When** a prototype notice opens, it shall show only that occurrence's sandboxed material and applicable request (AC-117–119, 127).
- [ ] **When** an issue is reopened, each occurrence shall retain its own evidence and runs. Only eligible live work shall accept cancellation (AC-067, 079, 122).
- [ ] **When** an attempt opens from either list, its retained exchange and recorded configuration shall lead directly to its role and back to that attempt (AC-120–121).
- [ ] **When** a sprint reaches owner review, its record shall expose the judgments and evidence before closure. Earlier work shall show written targets without scores (AC-115, 124).
- [ ] **When** Records opens or filters change, the timeline shall order matching events and launches across the selected history, initially all sprints, keeping open errors and complete named downloads available (AC-046–047, 076–078, 123).
- [ ] **When** owners edit settings, applicable choices and consequences shall follow the draft. Access shall preserve all role edits. Save and Cancel shall affect only their named task, including all edited roles together. **If** any check refuses, **then** all saved values shall remain intact and the offending input shall be reachable with drafts retained (AC-083, 125, 128).

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Responsibility |
|---|---|---|
| Existing | `crates/daemon/src/{overview,history,events,sprint}.rs` | Derive work, review, request, record and event views. Share lost-dependency detection |
| Existing | `crates/server/src/{api,settings,setup,types}.rs` | Serve projections, check and save tasks, generate declarations |
| Existing | `dashboard/src/{api,app,components,lib}` | Follow UI Spec § Existing Component Reuse Map, replace modal and single-open-row state, adapt styles, fixtures and stories together |
| Existing | `docs/GUIDE.md`, `crates/server/src/setup.rs`, `crates/daemon/src/session.rs` | Correct affected owner-facing directions to Settings and Records, retaining command and session semantics |
| Existing | `dashboard/e2e/`, `crates/cli/tests/` and adjacent Rust tests | Move preserved proofs with their features |

### Integration Points

The embedded app calls `/api/v1` through `client.ts`. Axum reads daemon projections or invokes the locked settings writer. The daemon continues to read its own files. No dashboard process talks directly to a provider.

### Code Inspection Evidence

| File/function | Relevance |
|---|---|
| `crates/daemon/src/records.rs:run,sprint,sprint_issues` | Working and historical selection, isolated review override |
| `crates/daemon/src/history.rs:items_of,findings,path,join_launches` | Scoped outputs, reconciliation, phase and attempt identity |
| `crates/daemon/src/owner.rs:split_details`, `session.rs:offers` | Summary and available responses |
| `crates/daemon/src/events.rs:Subjects::of,Listed::served` | Issue precedence currently drops sprint from the structured subject |
| `crates/server/src/settings.rs:apply_general,apply_ways,save` | Storage, branch and GitHub overlap. Ways accepts Slack details only on enablement |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| crates/daemon/src/owner.rs:prototype_text | Dashboard links already posted in Slack | preserve | Resolve all posted paths, including the original copy selector. | crates/daemon/src/owner.rs:1385 ({base}/issues/{key}/prototype), crates/daemon/src/errors.rs:870 ({dashboard}/events), crates/daemon/src/owner.rs:1566 ({base}/) |
| dashboard/src/app/activity/ActivityPage.tsx:sprint default | Run list sprint filter default | transform | Start across all sprints. | dashboard/src/app/activity/ActivityPage.tsx:24 |
| crates/core/src/config.rs:AgentsConfig.mcp | MCP servers are shared, not per role | preserve | Show shared servers above role controls. | crates/core/src/config.rs:313-320 (AgentsConfig.mcp), 324-339 (RoleConfig: cli, model, effort, skills, append) |
| crates/daemon/src/records.rs:LaunchStart | Configuration a run used vs current settings | transform | Compare only recorded fields with saved values. | crates/daemon/src/records.rs:68-90 (LaunchStart), 93-110 (LaunchEnd.model) |
| crates/daemon/src/history.rs:launch_detail messages | What the run page can show as 'asked' and 'did' | transform | Show all retained messages and identify the step and issue. | crates/daemon/src/history.rs:1332-1346; crates/agents/src/backend.rs:806 read_stream; dashboard/src/components/RunPanel/RunPanel.tsx:66-90 |
| crates/daemon/src/overview.rs:Overview.status | Working/stopped state and stops that need the owner (AC-114, AC-043) | preserve | Keep status precedence and each fix. | crates/daemon/src/overview.rs:52-103; dashboard/src/components/FactoryStatus/FactoryStatus.tsx:365 |
| dashboard/src/components/Glance/Glance.tsx:GlanceSection | Empty sections on the hub (AC-116) | transform | Omit absent work and request blocks. | dashboard/src/components/Glance/Glance.tsx:27-40; dashboard/src/app/now/NowView.tsx:56-81 |
| dashboard/src/lib/settings.ts:SETTINGS_SECTIONS | Settings page names referenced elsewhere | transform | Route each remedy to its task. | dashboard/src/lib/settings.ts:4-31; crates/server/src/setup.rs:619 ('save Settings › General'); crates/daemon/src/session.rs:22 ('in Settings, under How you talk with the factory'); docs/GUIDE.md:49 (Settings › General); docs/prd/factory-recovery-prd.md AC-083 (Settings › Pace and limits) |
| crates/daemon/src/history.rs:IssueDetail | Issue page content not served today (AC-122) | transform | Add scoped answers and document paths. | crates/daemon/src/history.rs:101-134; crates/daemon/src/owner.rs:~280 DecisionRecord {kind, issue, sprint, status, answer}; crates/daemon/src/issues.rs:148 answered |
| crates/daemon/src/overview.rs:Overview.sprint (running) and history.rs:ended_sprints | Sprint record for a running or reviewed sprint (AC-115, AC-124) | transform | Expose written results and live review. | crates/daemon/src/overview.rs:126-135, 336-346; crates/core/src/output.rs:621-629 (SprintPlanOutput.key_results: Vec<String>), 638-642 (KeyResult {text, met, evidence}), 709-718; crates/core/src/sprint.rs:51-78 (SprintState); dashboard/src/app/sprints/SprintsView.tsx:72-88 |
| dashboard/src/app/Shell.tsx:Shell | P1–P8 navigation | transform | Replace five destinations with three after setup. | Observed in dashboard/src/app/Shell.tsx:30–93, dashboard/src/app/App.tsx:16–31, dashboard/src/components/AppHeader/AppHeader.tsx:12–19,70–130, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:300–333, docs/prd/install-and-set-up-prd.md:61 |
| dashboard/src/app/goal/GoalPage.tsx:GoalPage | P3 return path | transform | Restore origin after save and cancel. | Observed in dashboard/src/components/GoalBand/GoalBand.tsx:6–15, dashboard/src/app/goal/GoalPage.tsx:14–29, dashboard/src/app/goal/GoalView.tsx:15–76, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:522–528,1035–1051,1093–1106 |
| dashboard/src/api/usePoll.ts:usePoll | Freshness and recovery | preserve | Keep keyed refresh, focus and stale feedback. | Observed in dashboard/src/api/usePoll.ts:24–81, dashboard/src/app/now/NowPage.tsx:9–23, dashboard/src/components/FactoryStatus/FactoryStatus.tsx:251–375, dashboard/src/lib/resume.tsx:7–17, crates/daemon/src/overview.rs:374–413 |
| dashboard/src/app/now/NowView.tsx:NowView | P1 and active P6 progress | transform | Share one stable work list. | Observed in dashboard/src/app/now/NowView.tsx:22–87, crates/daemon/src/overview.rs:288–357,656–735,760–771, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:472–511,609–624 |
| dashboard/src/app/issue/IssueView.tsx:cost | AC-126 phase and cost evidence | transform | Derive elapsed time, corrections and incomplete pricing. | Observed in crates/daemon/src/overview.rs:621–640, crates/daemon/src/history.rs:479–516,552–556,1133–1154,1270–1299, dashboard/src/app/issue/IssueView.tsx:328–342, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:369–373,464–488 |
| dashboard/src/lib/ways.ts:decisionStatus | P1/P2/P4 ask and impact | transform | Add actual ask and sprint-local impact. | Observed in dashboard/src/lib/ways.ts:75–107, crates/daemon/src/overview.rs:491–584, crates/daemon/src/owner.rs:281–310,535–544, crates/core/src/output.rs:614–628, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:433–455,489–511 |
| dashboard/src/api/types.gen.ts:Waiting | AC-127 destinations | transform | Separate PR, conversation and preview. | Observed in dashboard/src/api/types.gen.ts:304–341,964–973, crates/daemon/src/overview.rs:563–580, crates/daemon/src/owner.rs:899–913, crates/daemon/src/session.rs:72–81,154–181, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:450–455,790–798 |
| dashboard/src/app/issue/PrototypePage.tsx:PrototypePage | P2 legacy notice and sandbox | transform | Keep notice selection and sandbox, remove internal entry. | Observed in dashboard/src/app/issue/PrototypePage.tsx:50–85, dashboard/src/app/issue/IssueView.tsx:389–433, crates/daemon/src/owner.rs:1383–1391, crates/daemon/src/records.rs:442–469, crates/server/src/api.rs:222–242, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:512–521 |
| dashboard/src/app/issue/IssuePage.tsx:IssuePage | P4 history and cancellation | transform | Add scoped history, retain guarded cancel. | Observed in dashboard/src/app/issue/IssuePage.tsx:11–39, dashboard/src/app/issue/IssueView.tsx:219–336,378–448, crates/daemon/src/history.rs:522–620, crates/daemon/src/owner.rs:281–310,394–430, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:554–586 |
| dashboard/src/components/RunPanel/RunPanel.tsx:Said | P5 session and tuning | transform | Open one attempt and compare its role. | Observed in dashboard/src/app/RunDrawer.tsx:5–10, dashboard/src/components/RunPanel/RunPanel.tsx:19–126, crates/daemon/src/history.rs:797–813,1302–1345, crates/agents/src/backend.rs:786–855, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:379–385,587–608 |
| dashboard/src/app/sprints/SprintsView.tsx:Ended | P6 review boundary | transform | Expose evidence at owner review. | Observed in dashboard/src/api/types.gen.ts:856–861, crates/core/src/sprint.rs:51–56, crates/daemon/src/history.rs:737–791, dashboard/src/app/sprints/SprintsView.tsx:49–114, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:411–413,609–624 |
| dashboard/src/app/events/EventsPage.tsx:EventsPage | P7 merged chronology | transform | Combine filtered events and launches. | Observed in dashboard/src/app/activity/ActivityPage.tsx:17–54, dashboard/src/app/events/EventsPage.tsx:16–91, dashboard/src/app/events/EventsView.tsx:44–120, crates/daemon/src/events.rs:187–266,314–343, crates/daemon/src/history.rs:797–813,1270–1299, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:626–662 |
| dashboard/src/api/client.ts:download | Records export | preserve | Keep full masked single-scope export. | Observed in dashboard/src/api/client.ts:132–143, crates/server/src/api.rs:371–403, docs/prd/record-export-prd.md:34–35, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:540–545,648–653 |
| dashboard/src/app/settings/SettingsView.tsx:SettingsView | P8 editing scope | transform | Keep role edits through Access. | Observed in dashboard/src/app/settings/SettingsView.tsx:51–115, dashboard/src/app/settings/SettingsPage.tsx:14–58, dashboard/src/lib/settings.ts:4–31, dashboard/src/app/events/EventLine.tsx:36–67, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:665–669,848–876,887–912,1025–1079 |
| dashboard/src/api/client.ts:SettingsBodies | AC-125/128 write boundary | transform | Check each complete save before writing. | Observed in dashboard/src/api/client.ts:36–50,105–114, crates/server/src/settings.rs:382–516, dashboard/src/app/settings/sections.tsx:79–92,944–1012,1160–1345, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:963–1024 |
| dashboard/src/components/RoleEditor/RoleEditor.tsx:RoleEditor | Roles and shared access | transform | Separate shared controls and preserve CLI rules. | Observed in dashboard/src/components/RoleEditor/RoleEditor.tsx:22–47,201–317, dashboard/src/components/AgentsSettings/AgentsSettings.tsx:25–152, dashboard/src/app/settings/sections.tsx:1301–1331, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:756–783 |
| dashboard/src/app/settings/PersonReviewsRow.tsx:KindGroup | Merge and review | transform | Preserve checks and group repeated fields. | Observed in dashboard/src/app/settings/PersonReviewsRow.tsx:14–133,150–188, dashboard/src/app/settings/sections.tsx:1128–1297, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:735–755,945–962 |
| dashboard/src/app/settings/sections.tsx:Safety | Pace, storage and startup | transform | Keep independent limits and conditional fields. | Observed in dashboard/src/app/settings/sections.tsx:967–1040,1335–1512, dashboard/src/components/RunChoice/RunChoice.tsx:25–120, crates/server/src/settings.rs:459–477, docs/prd/factory-recovery-prd.md:32–36, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:784–806 |
| dashboard/src/app/settings/sections.tsx:Connections | Connections and Communication | transform | Separate tasks and preserve checked secrets. | Observed in dashboard/src/app/settings/sections.tsx:101–214,309–346,766–815, dashboard/src/app/settings/SecretSetting.tsx:29–85, crates/server/src/settings.rs:382–409,554–621, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:807–842, docs/prd/install-and-set-up-prd.md:45–52 |
| dashboard/src/app/App.module.css:page | Layout and accessibility | transform | Apply responsive compositions with accessible labels. | Observed in dashboard/src/app/App.module.css:1–26, dashboard/src/styles/index.ts:1–6, dashboard/src/styles/base.css:7–47, docs/ui-spec/assets/dashboard-owner-journey/prototype.html:8–14,42–61,100–133,153–214,217–256, docs/prd/oven-spring-product-wide-prd.md:79 |
| dashboard/src/api/types.gen.ts:generation | Verification boundaries | preserve | Retain type generation, stories and real persistence proof. | Observed in crates/server/src/types.rs:1–3,97–105, dashboard/tokens/build.ts:1–12, dashboard/.storybook/preview.tsx:7–29, dashboard/e2e/support.ts:1–55, dashboard/e2e/issue-runs.fixture.e2e.test.ts:43–164, dashboard/e2e/events.fixture.e2e.test.ts:124–241,518–570, dashboard/e2e/settings.fixture.e2e.test.ts:299–361 |

## Design

### Change Impact Map

- **Direct** — Replace post-setup composition and navigation, extend the existing read models and settings sections, update generated types, owner directions and their tests. Retire superseded Activity and drawer presentation and unused row wrappers after migrating callers, stories and behavior checks. Retain shared setup controls.
- **Indirect** — Additional scoped history reads on overview polls and combined filters on Records. Preserve service reload, reminder threads, session requests, posted URLs and export.
- **Unaffected** — Setup flow, decision authority, launch inputs, factory instructions, scheduling, merge checks, file formats, CI and distribution.

### Interface Change Matrix

| Existing | New | Conversion required | Compatibility |
|---|---|---|---|
| Overview, IssueDetail, LaunchRow, EndedSprint, EventsPage | Enriched fields below | Regenerate TypeScript and fixtures | Preserve existing fields and event query behavior |
| Single-section PUT | Additional task sections on same handler | Client submits one task | Keep existing section bodies for open clients and integration callers, including General with omitted storage choice |
| Five navigation links, run dialog | Three destinations and addressable records | Remap links together | Preserve posted paths, anchors and explicit filters |

### Architecture Overview

Keep domain joins in the daemon alongside the existing readers. The server controls local access, redaction and mutations. React owns display order, navigation and temporary edits. Use vertical journeys, starting with a multi-role save through the real writer, then the attempt-to-role path, current work and its requests, sprint and issue history, timeline and remaining task forms. Carry shell, visual and access checks with each journey.

### Data Flow

`Store → records → overview/history/events → api.rs → generated types + client.ts → keyed page → UI Spec views`

`Settings + Skills → task draft → one typed PUT → candidate config and credentials → checks → existing writers → returned Settings → overview refresh and normal daemon reload`

### Integration Points List

| Point | Location | Old | New | Switch | Proof |
|---|---|---|---|---|---|
| Shell | App, Shell, AppHeader | Five areas | Three destinations and origin return | Route table | Browser entry and Back |
| Work | overview, history, Glance | Grouped positions | Shared work rows and requests | Replace Now and active record render | Scoped record tests and P1/P6 |
| History | IssuePage, RunPanel, SprintsView | Partial history and dialog | Linked occurrences and sessions | Route identities | Reopened issue and retry |
| Timeline | events, EventsPage | Separate lists | One filtered chronology | Both old entry paths | Older rows across polls |
| Tasks | settings, SettingsPage | Individual row saves | One checked task | SettingsBodies mapping | Persisted files and routed forms |

### Main Components

- **Shell and pages** use the UI Spec Component Tree and Existing Component Reuse Map. Keep one main landmark. Apply the stated title, current links, focus and status announcements on route changes. Preserve focus through background refresh. In CSS modules use the existing tokens, bundled fonts and breakpoints, including explicit time and cost labels when headers disappear.
- **SprintWork and RequestContext** receive data from Overview and the selected issue. Use FactoryStatus, vocabulary, time, ways and resume for wording. Keep the review record, task forms and session reading layouts distinct per the attachment.
- **Records** owns the two destinations, filter state and visible window. Issue and run pages own the selected identity. DownloadPanel uses the server attachment.
- **SettingsPage** owns the returned Settings, skills and drafts spanning roles and Access. Task forms own other drafts. Adapt RoleEditor to controlled values, retaining setup consumers' behavior. Keep one validation and persistence owner in settings.rs.

### Selected Design

| Addition | Current evidence | Lower-surface insufficiency | Subtraction result |
|---|---|---|---|
| Scoped work and request projections | Position.since is activity time. Wait::After points upstream. OwnerWait contains delivery metadata | A row cannot infer reverse waits, phase spans, real corrections, or a ready notice from the PR URL | AC-117, 126 and 127 lose impact and evidence |
| History fields and routed details | IssueDetail lacks answers and documents. EndedSprint misses a live review. LaunchRow omits sprint | A latest-issue lookup or end count can substitute later work or imply a judgment | AC-079, 120–124 fail |
| Joint timeline window and dual attribution | Subjects::of chooses one subject. Events page by sequence and launches sort by end | Interleaving first pages hides matches and misorders starts | AC-123 loses older or cross-sprint work |
| Task-scoped requests and shared role draft owner | Single-role body, General overlaps three tasks, row state unmounts | Sequential saves persist before later checks. Local tab state dies on navigation | AC-125 and 128 lose drafts or leave a partial change |

### Data Contracts

All HTTP paths below are under `/api/v1` unless identified as browser routes. Types are JSON. A suffix `?` on a value type means nullable. Retain current serde spelling for reused types. Add served types to the Rust TS dependency graph and register request roots in `types.rs`. Preserve existing client checks and accept only the declared shapes and discriminants for new data. Keep unknown or unavailable facts distinct from a known empty set.

#### Work, requests and timing

Extend `overview.rs` at the dashboard projection after `waits` and `merge_agreements`. Keep OwnerWait and the session/reminder consumers intact. Preserve issue_detail’s saved-place argument for existing Rust callers. Only Overview needs the startup flag. Add fields to the displayed Waiting via a flattened dashboard wrapper. Reuse that projection for issue detail, passing the same saved-place and usable-config context from api.rs.

| Output | Added JSON | Source and rule |
|---|---|---|
| Overview | `previewEnabled:boolean` | Valid config with app.start set. Unknown configuration offers no preview |
| Overview.decisions[] and IssueDetail.decision | `{sprint:string?,summary:string?,askedBy:Step?,direct:string[],indirect:string[],proposed:{key:string,title:string?}[],readyMessage:string?}` alongside Waiting | Match decision by OwnerWait.decision ID. Use decision sprint, or ready issue/current agreement sprint. Use owner::split_details summary, first meaningful ask if long, with kind and title fallback. Use compact action wording for fixed approvals. Keep recovery commands and conversation out of the overview |
| IssueRow | `pullRequest:string?, phaseStartedAt:string?, runningSince:string?, repetition:{step:Step,task:number?,round:number?,corrections:number?}[], spend:Spend, endingReason:string?` | Same-sprint record, scoped launch and item facts. Use cancellation words, recorded close rationale or exception drop note where applicable |
| SprintLine | `spend:Spend` | All launches bearing this sprint, including sprint-only work |
| Spend | `{launches:number,costUsd:number,pending:number,uncosted:number}` | Counts of all, sum of reported prices before rounding, unpriced running and unpriced ended respectively. Zero priced runs means omit subtotal. Zero launches means dash |
| Position.wait | Existing after/keys plus `lost:string?` on after, or existing place/heldBy | Reuse sprint::lost_dependency and unmerged_dependencies. Show lost work needing the lead, otherwise named prerequisites. A free slot with no occupant is simply waiting to start |

Match rows on issue **and** sprint. Keep every unmatched request beside the sprint, including during pause or before start. Project only live matching waits into P4 and only approve-prototype for P2. For multiple matching waits use the full matching Overview.decisions list on live P4, retaining the singular matching detail for initial context without duplication. Resolve P2 against the matching prototype wait even if another kind appears first. Never project another occurrence's pending state into position.

For each issue wait, name its own work from askedBy or current phase and ask. Starting at its key, traverse reverse edges of the sprint's recorded dependencies through still-waiting work. Use IssueRecord.depends_on for installed rows and the same plan's in-plan dependencies for work awaiting installation. Exclude finished, released dependencies and unrelated capacity waits. Visit each key once, direct before indirect, exclude the root, sort each set by key. Render separate direct and indirect lists so forks and diamonds stay accurate. For proposals use plan order, admitted snapshot headings as in sprint.rs:start_planned or held titles, key alone if unavailable. Review holds closure and the next proposal. Agreement PRs use merge_agreements and gate the next sprint. Show base only when recorded for that PR. The current IssueRecord has pr_url and no base snapshot, so omit it here.

Keep Waiting.link as the decision permalink or GitHub target as today. For ready work use the separate OwnerWait.message permalink only when delivered for the matching ready_since and saved place. Apply decisionStatus with current ways, including recorded conversation when Slack is off, unsent Slack, DM, session-only and unknown ways. An eligible Slack merge decision or ready notice leads to its thread for preview when startup is configured. Describe Preview conditionally in an existing message since its original button set is not recorded. Session preview requires a chosen session and the merge decision eligible under session::offers. A ready-only PR has no session action. Display PR links independently of waits.

Use history::join_launches on the launch lines already read for Times, scoped by sprint and key. Share the phase minimum with history::path. Compute elapsed wall time from first recorded launch in the current phase through now, even across pauses, labeled as phase span. Leave ongoing end open. Show a separate running clock only on active, unsuspended work with one matching open attempt for the current activity (flow::calls_for, phase, step and unit where relevant). Suppress timers on endings. A paused row retains phase context and On hold wording. Keep all 13 status branches and existing contact remedies.

For repetition use the current phase's scoped items in launch order, once per item across attempts. Read front.round for the actual check round, including round one. Group code/security units of one post-build round together (use code-review for the combined label, security-review if only that check ran). Separate other checks by step and test reviews by task. Use the active task index or the matching implementation task from the same installation, otherwise null. Start a new series on a new work unit or fresh check after convergence. Use the current flow's open check/round and recorded review-round-ended boundaries to distinguish rechecks from a replacement plan. Keep repeated series visible through a new launch in that phase. Name the work when several series repeat. Count one correction per completed receiver item with applied dispositions linked to that series by IssueRecord.answered output references, following recheck sources as history::findings does. Several applied findings in one response count once. Exclude preparation, retries, parallel reviews, unreported checks, declined-only judgments and PR comments from that count. Show the observed round independently, never derive corrections by subtracting one. Omit unsupported counts on ambiguous attribution. Do not read all archived items once per issue. Group scoped launches once and resolve only relevant items by name.

#### Issue, run and sprint records

- P4 extends IssueDetail with `answers:{question:string,kind:"approve"|"hold"|"reply"|"resolved"|"cancel",text:string?,at:string,via:"slack"|"mcp"}[]`, `documents:string[]`, `historyIncomplete:boolean` and `endingReason:string?`. Select Answered decisions with an answer and equal issue and sprint, in answer order. Use actual decision text and answer action plus words, By variant and timestamp. Read completed non-prepare items via items_of and output_of, preserving all DocumentOutput.path and paths and PrototypeOutput.path, distinct in launch order. Display recorded identifiers as text. Missing expected material marks incomplete, without discarding readable sections. Keep existing scoped findings and reconciliation. Include reached phases with launches even after a return to an earlier phase. Use title until requirements supply outcome. Keep the optional cancellation reason and guarded live-held exception.
- Add `sprint:string?` and `issueTitle:string?` to LaunchRow and thus flattened LaunchDetail. Use launch_context only when the record matches the recorded sprint. Leave the title unavailable for an unassigned launch. Keep attempt ID, preparation, round and supported task details under the Records timeline rules below. P4 lists all scoped attempts by descending start. P5 uses join_launches model precedence and read_stream messages in order even after completion. Keep raw log and failure. Compare displayed CLI, model and effort with Settings.config.roles[role]. Show defaults for absent choices and distinguish an observed model from an unspecified future default. Compare model and effort only within the same CLI. Avoid claiming a shared default guarantees the same runtime model. No reconstructed prompt, tool stream or historical skills.
- Use `GET /sprints?current=true` to return the current started sprint first, then archived sprints descending by ID, once each. Parse current as an optional boolean, default false. Keep the original unqualified GET and history::ended_sprints archived-only for internal callers including overview.lastSprintEndedAt. Share its projection with the HTTP list. Extend EndedSprint with `planned:string[],reviewed:boolean,agreementState:"proposed"|"applied"|"dropped"|"none"|"unknown",pending:number`. Preserve purpose, dates, issues with recorded endings, launches, costUsd, uncosted, keyResults and agreements. Current unfinished rows come from matching Overview. Use the same Spend calculation. P6 keeps role totals, counts and CLI breakdown from scoped launches. Distinguish known zero from missing prices everywhere.
- Use plan.key_results verbatim. Expose review.key_results only for a supplied owner-facing review (AwaitingReviewApproval, ApplyingAgreements, a stop resuming either, or archived). Use records::sprint and the matching posted or closed review snapshot when present. A reply returning to Reviewing can leave a stale review in SprintState. Exclude it while revising or checking. Render each judgment with its own text and evidence. Keep unmatched written targets visible with unavailable evidence, never pair by index alone. Show agreement filenames from that review. Empty reviewed changes mean none. Distinguish proposals from application using same-sprint sprint-fact AgreementsMerged or AgreementsDropped and agreements-applied or agreements-dropped events in daemon/sprint.rs. Without evidence after closure use unknown. Missing review data never implies failure or success.

#### Records timeline

Extend events.rs Subjects to retain launch item issue and sprint together. Preserve existing issue classification, including sprint-only keys. Fill EventLine.sprint independently from explicit sprint, sprint subject or consistent recorded item attribution, never from today's working issue. Preserve known/listed, masking, error folding, notice state and filter semantics.

In `Subjects::read` isolate failure of `records::launch_lines` alone. With readable events return HTTP 200 with `unreadable:false` and `attributionIncomplete:true`, retain explicit subjects and Errors now, and report incomplete attribution on P7. Leave item-only subjects unknown. Set the new boolean to false otherwise, including when unreadable events prevent attribution altogether. Keep `api.rs:get_events` refusals for invalid queries (400) and other internal failures including credential, issue or sprint reads (500 ApiErrors).

In `crates/daemon/src/history.rs`, both `launch_rows` and `launch_detail` currently propagate a `records::fact_events` error before serving the attempt. Read those facts once per request and carry read failure separately through `launch_context` to `row`. On failure skip installation lookup and use a TaskView with installed, after and named all false. This yields `detail.task:null` and `detail.tasks:null` in both responses, preserving the launch, matched issue, item and output facts and the selected run's session. An empty successful read (including a missing file per `records.rs:lines`) keeps the existing `TaskView::UNRECORDED` behavior, which can use today's task list. Only degrade the event lookup. Keep launch read errors and unknown attempt handling intact.

On first entry and refresh, treat `EventsPage.unreadable:true` as an event source failure even on HTTP 200. P7 names the gap, marks Errors now unknown and shows matching runs in Everything. Keep P7 and P5 usable while the overview or sprint list request fails. Omit unavailable task details without inferring a task from current work. Resume normal attribution on the next successful read.

Use the existing full-window query `GET /events?from=0` (add `show=errors` or `show=filter` for those event-only choices) and unfiltered `GET /launches` for the complete launch inventory. EventsQuery uses an inclusive sequence lower bound. Both readers already examine the whole log. This selects full local transfer on the timeline only and avoids a second paging protocol. Use EventsPage.issues across show filters, launch keys with issueTitle, and sprint records plus attributed IDs for options. Keep unlisted IDs as text. Apply both selected IDs by equality before windowing. Omit launches from event-only results. Errors now remains outside all filters.

Sort descending by event at or launch startedAt as instants, then events before runs, descending seq or launch ID to break ties. Group by local day. Retain undated facts after dated ones with time unavailable. Identify rows by source and seq or ID. Initially show 15 matches, then 50 older per activation as in events.rs. Keep the oldest revealed identity as inclusive boundary on refresh, expanding for arrivals. Keep same-filter last successful data for a failed source with visible stale warning. Filter changes reset the window only. Focus Show older or the first newly revealed row at exhaustion.

#### Settings tasks

Use one PUT per save. Extend `SettingsSection` and `SettingsBodies` for grouped tasks. Keep limits and app. Share application of fields, validation and the commit path with existing section handlers. Parse strictly with serde, reject unknown fields, and keep the old sections' validation, refusal keys and check triggers. The following are the complete task bodies. Each property is required unless explicitly optional.

| Browser task slug → PUT section | JSON object | Application |
|---|---|---|
| agents → role-edits | `{roles:RoleSection[]}` | Nonempty, distinct changed roles only. Each entry is `{role,cli,model,effort,skills,append}` as today. Use typed roles and CLIs, trim optional strings to null, trim append, validate every skill with Config.check |
| access → access | `{agents:{permissions:"auto"\|"bypass",mcp:string[]},guard:{deny:string[]}}` | Apply both shared settings only. Preserve selected missing servers until unchecked. Keep alwaysDenied read-only |
| safety → limits | `{issues_at_once:number,review_rounds:number?,fix_ci_rounds:number?,escalation:number?}` | Whole positive counts, blank optionals become null. Keep existing file defaults and counter semantics |
| merging → merging | `{baseBranch:string,mergeBy:"owner"\|"factory",held:Record<string,string[]>,personReviews:Record<string,string>,bots:string[]}` | Map to repo.base_branch, merge.by, held category paths, person_reviews and review.bots. Check candidate base with GitHub. No storage or token fields |
| product → app | RunRequest `{runs:"nothing"}` or `{runs:"commands",setup:string?,start:string,ready:string?}` | Existing settle_app, including checked remote, command comparison, single startup and cleanup |
| storage → storage | `{agreementsInRepository:false}` or `{agreementsInRepository:true,agreementsPath:string,knowledgePath:string}` | Change agreements.in_repository. Only repository mode writes both normalized paths. Keep saved paths otherwise. No file movement |
| connections → connections | `{github:{githubToken:string?}?,tracker:TrackerSection?}` | TrackerSection is `{kind:"github"\|"linear",team:string?,filter:string?,depth:number,apiKey:string?}`. Send each edited group and null for the untouched group. Require at least one group. For GitHub Issues clear team, ignore inactive key and retain held Linear credential |
| communication → communication | `{ways:Way[],slack:SlackSection?,notices:{errors:boolean}}` | Nonempty set of slack and/or session. SlackSection is `{place:"channel"\|"direct-message",channel:string?,owners:string[],botToken:string?,appToken:string?}`. Send details for enablement, edits or explicit recheck. Null keeps saved details, required null when off. Enabling requires details and a check even on return. A notices-only or session-only change with unchanged Slack sends null and avoids Slack I/O |

Use the UI Spec § AgentRoles through Communication for option lists, dependencies, source folders, consequences and timing. Preserve CLI-specific warnings, effort choices and existing defaults. On CLI switch clear model and effort, intersect draft skills with the new inventory and list losses, retain instructions. Missing current choices stay identifiable. Compare selection sets without ordering artifacts. Normalize multiline lists with settings::lines, omit empty held categories. Before constructing personReviews trim entries, omit fully blank pairs, reject partial or duplicate names and keep stable row IDs for errors and focus. Retain Config checks on reserved names. Preserve existing agent permission warnings, escalation precedence and manual-merge explanations even where a choice hides other fields.

Keep replacement tokens in password inputs only. Blank or null retains held credentials, absent GitHub token uses signed-in gh as today. Slack off preserves details and owners. DM keeps the previously saved channel for return, excludes draft channel changes and requires exactly one chosen owner. Channel requires an ID and owner list. Use setup.slackManifests and SlackPart for new Slack, retaining the current place-specific replacement and reinstall guidance. Explicitly separate stored, chosen and checked status. An advisory check never commits. Do the authoritative check on save.

Under api.rs:put_settings's blocking worker and connection writer lock, read current config and credentials once as the baseline. Apply only the task to candidate values. Validate shape, fields and repository, then run all applicable checks with that candidate. Keep Config.check's keyed errors and surface any other failure. No persistent write, including identity or pending marker, precedes the last successful check. This also lets a missing skill on tab two refuse both role edits.

Use write_config's single rename for config. Keep save_pair for Slack and tracker and its pending and restoration logic.

Connections preserves the separate checks in `settings.rs:save,check_connection` within one form. A replacement token edits GitHub. Changes to tracker choice, team, active key, filter or depth belong to the tracker group. With no edits, offer a recheck for each connection using its saved values. Send `{"github":{"githubToken":null},"tracker":null}` for GitHub recheck or the saved tracker fields with null apiKey and null github for tracker recheck. With edits, Check and save submits all changed groups together. Validate and apply only submitted groups against the locked baseline. The server selects checks and writes from those groups.

- GitHub alone checks the saved base with candidate credentials and calls `setup::save_connection`. Leave config and tracker pending state untouched. An unavailable Linear service cannot block token repair.
- Tracker alone runs the tracker check and `save_pair` for Tracker. As in `crates/cli/src/setup_checks.rs:Checks::tracker`, Linear needs only its key and team. GitHub Issues uses the held GitHub credential to list issues. Neither runs the GitHub base check or updates GitHub identity or destination.
- Both groups run the GitHub check first and the tracker check with candidate credentials second, before any write. For this combined save reuse setup::save_connection's ordering by extracting the checked identity and old-account removal before credential replacement and recording the new checked connection after successful pair persistence. Execute save_pair exactly once with the complete candidate credentials including GitHub, restoring previous credentials on config failure. Hold the same lock throughout. If the destination record cannot be restored or written, leave it absent so fetch requires a successful recheck. Keep the tracker pending if its pair is uncertain.

Clear only the verified connection's pending flag. Preserve GitHub check and record behavior on branch saves. Do not clear a pending connection on unrelated saves. Successful writes return settings::state. Storage or transport failure after writing can leave an uncertain outcome. Report the failure and reread saved state before claiming success or retrying, keeping drafts distinct from returned values. The no-write guarantee covers validation and refused checks. No new cross-file transaction format.

### Field Propagation Map

| Field | Boundary | Status | Serialized format | Consumer parse rule | Detail |
|---|---|---|---|---|---|
| issue and sprint | P1/P2/P5/P6/P7 → P4, notice → P2 | preserved | `/issues/{key}[?sprint={id}]`, `/issues/{key}/prototype[?sprint={id}]` | Encode each path segment, use URLSearchParams for query, pass explicit sprint to records::run | Absent selects working then latest. Invalid explicit ID cannot select another copy. Pin frame and issue link to resolved sprint when known |
| sprint record | P1/P4/P7 → P6 | transformed | `/sprints#sprint-{id}` | Decode suffix once, match list ID | Bare /sprints is Records index. Unknown record has specific feedback |
| timeline | links → P7 | transformed | `/events?sprint={id}&issue={key}&show=errors` | Optional independent parameters. show in all/errors/filter, absent means all. Normalize the old sprint=all to absent. /activity resolves to same view with query retained | Validate against options, never silently replace a supplied identity with the current sprint |
| attempt | P4/P7 ↔ P5 | transformed | `/runs/{id}`, id is `<item>.<attempt>` | Treat as opaque encoded segment. Server matches id_of before reading log | Direct entry and Back use same identity |
| role and source | P5 → P8 | transformed | `/settings/agents?role=reviewer&run={id}` | Validate role against lead/executor/reviewer/analyzer. Derive initial role from actual launch. Preserve selected role on subsequent tab changes | Carry both parameters through /settings/access and return. Read source step, issue and start from launch, not arbitrary URL text |
| task | fixes → Settings | transformed | `/settings/{slug}` from task table | SETTINGS_SECTIONS validates slugs, /settings defaults to agents and Lead | Map general GitHub prerequisite and tracker to connections, branch/review to merging, guard/agents to access, roles to agents, limits to safety, app to product, notices/slack/ways to communication. Update hardcoded remedy links too |
| origin | shell → /goal → shell | transformed | Router location state `{from:string}` holding app pathname, search and hash | Restore only recognized internal routes, exclude /goal itself and external targets | Default / on direct entry. Preserve record, role, source and filters |
| time, money and work | daemon → JSON → views | transformed | RFC 3339 strings, USD numbers or null, arrays and fields in Data Contracts | Parse instants, format local dates and durations. Compare numeric zero explicitly | Reuse generated kebab-case codes, camelCase view fields. No formatted time or money in state files |
| task edits | form → PUT → files | transformed | Task table, JSON with exact field casing | Strict per-section request type then existing Config and credential serializers | Roles map by name into roles, agents and guard stay shared, ways go to owner.ways, notices to notices.errors. Credentials stay outside TOML |
| refusal | API → form | preserved | `{"errors":{"roles.reviewer.skills":"…"}}` or another field, section or request key | Map config keys to owning task and input. Use setup::slack_refusal_key with SlackForm::Ways for grouped Slack, general for GitHub, tracker or api_key for tracker, request for general failure | Reveal replacement inputs and hidden role before focusing. A problem outside this task names the affected task and remedy |

### State Transitions and Invariants

- Setup incomplete → existing setup. Ready → shell with wordmark, goal, version/update disclosure, theme and Now, Records, Settings. Keep current location through refresh. Use the UI Spec Transition Conditions for all links including notice-only P2.
- Proposed → started → owner review → applying or archived follows recorded sprint identity. A stop overlays the underlying work. A poll replacing an occurrence clears its disclosures, cancellation state and obsolete messages. Reconcile current and archived responses by ID, showing read feedback during handover.
- Clean → edited → checking/saving → returned saved values or refused draft. Derive Edited and counts from differences. Disable conflicting actions in flight. Cancel restores only this scope. Save or cancel focuses confirmation. Discard departed task edits with named feedback except preserved role drafts. No persistent previous-values list.

### UI Error State Design

| Component | Loading | Empty | Error | Partial |
|---|---|---|---|---|
| Shell and P1 | Withhold live claims | Report actual idle state | Contact and restart guidance | Mark last contact, suppress assurance |
| P2–P6 | Clear on target change | Use UI Spec missing material, empty session or absent history states | Specific record failure, retry reads | Keep readable evidence when comparison, runs or review detail unavailable |
| P7 | Read sources independently | Distinguish no history and no matches | Unreadable events make Errors now unknown | Name missing source and retain readable matches even on first entry |
| P8 | Wait for settings and skills | Explain empty inventories | Show configuration or save reason, keep drafts | Editable returned problem above controls |

### Client State Design

| Category | State | Owner | Sync | Reset |
|---|---|---|---|---|
| Live | Overview, version, selected detail, timeline sources | usePoll per target | Immediate, visible 5 s, on return, refresh after writes. Ignore superseded responses | Key change clears old data. Same-target failure retains stale data |
| Navigation | Selected record, filters, role, source | Router | Field map above | Direct entry defaults. Preserve filters on Back |
| Local | Timeline boundary, disclosures, cancellation | Selected view | Stable identities, pending cancellation survives toggles | Reset on filter or occurrence change as applicable |
| Temporary | Goal, ordinary task drafts | Editor | Load saved values on entry, preserve edits across refusal | Save, Cancel or departure |
| Temporary | All role drafts, selected tab, source | Stable SettingsPage above task switch | Keep through both links to Access, including failed save. Refresh baseline from returned Settings without rebasing away edited roles | Successful role save or Cancel all clears edits. Leaving pair clears them with notice |
| Sensitive | Replacement credentials, advisory checks | Active form only | Ignore stale check results on change or unmount | Keep saved credential, cancel, successful save or departure clears replacement |

### UI Action - API Contract Mapping

| UI action | Endpoint | Request | Response | Error contract |
|---|---|---|---|---|
| Enter shell, Now | GET /setup, /overview, /version | None | SetupState, Overview, VersionState | Shell states above |
| Inspect issue or material | GET /issues/{key}, /issues/{key}/prototype | Optional sprint | IssueDetail or sandboxed HTML | 404 missing, retain issue context |
| Edit goal | PUT /goal | `{text:string}` trimmed changed, nonblank | `{goal:string}`, refresh overview | 400 text, keep draft |
| Cancel live work | POST /issues/{key}/cancel | `{words:string,begunAt:string}` | 202, wait for poll | 409 stale or ended, keep words only for same occurrence |
| Inspect records | GET /sprints?current=true, /launches, /events | Timeline contract or launches by sprint and optional issue | Sprint array, LaunchRow[], EventsPage | Independent source states. Filter returned runs to actual occurrence including null |
| Inspect run | GET /launches/{id}, /launches/{id}/log, /settings | None | LaunchDetail, plain text, Settings | 404 missing run, comparison failure independent |
| Download | GET /export | URL-encoded scope `issue:GH-204` or `sprint:{id}` | Named masked JSONL | 400 invalid scope, retry failure. Both filters select full issue across sprints |
| Enter or save task | GET /settings and /skills, PUT /settings/{section} | Task table | Settings, Skills on entry | 400 keyed refusal, 409 unconfigured, 500 read/write failure |
| Check new Slack | POST /setup/check | SetupCheck with section slack, botToken, appToken, place, channel and owner | `{found:string}` | 400 keyed result. Retry on blur, pause in typing or Check again |

### Error Handling

| Category | Example | Detection | Recovery | Owner impact |
|---|---|---|---|---|
| Missing evidence | Removed output | Missing scoped item or unreadable output | Mark incomplete. Retain available material | No fabricated judgment |
| Read interruption | Later poll fails | usePoll or unreadable flag | Retry on normal refresh | Last contact replaces live confidence |
| Refusal | Invalid second role or tracker | ApiErrors | Correct and resubmit whole task | No earlier edit persisted |
| Write uncertainty | Connection record write failed | Failed or lost response | Preserve writer safeguards and reread as above | No false success or silent retry |

### Existing Data and Work at Upgrade

Read unchanged files and live work through existing selectors. No migration, restart of work, new stored progress or backfill. Preserve existing prototype URLs, setup and legacy section bodies including omitted agreementsInRepository. Missing historical facts remain unavailable. The product-wide PRD excludes general cross-version state compatibility.

## Security Considerations

- **Authentication and authorization** — Keep the existing loopback listener, host::require local Host allowlist, same-origin client and JSON-only writes without cross-site permission. No new remote endpoint, decision write, grant, agent capability or preview launcher. The daemon owns service writes and existing approval checks.
- **Input** — Resolve typed IDs through store lookups. Never use browser values or listed documents as filesystem paths. Keep prototype_html containment and `nosniff`. Apply the [prototype iframe sandbox and HTTP CSP](prototype-save-design.md#selected-design). Render stored text as text, agent Markdown with raw HTML disabled and safe links, no automatic external resource loading. Restrict outbound links to actual HTTP(S) destinations via ExternalLink. Preserve plain-text log serving.
- **Sensitive data** — Use the current held-credential and token masking in download::mask on newly exposed free text including questions, answers, titles, paths and summaries before serialization. Preserve event and export masking. If secrets cannot be read, withhold unmasked material. Project only the fields specified above from isolated records. Never return procedure files, identity secrets or replacement inputs. In api.rs read held values as get_events does and mask projected free text before Json. Keep password fields out of URLs, persistent browser storage, logs and diagnostic messages. Return sanitized refusals, including parse failures.

## Test Boundaries

### Mock Boundary Decisions

| Boundary | Mock? | Proof |
|---|---|---|
| Provider checks | Yes | Existing SetupChecks substitutes in settings.rs and setup.rs control refusal order without real accounts |
| Store, config, credentials, HTTP | No | Temporary repository and isolated store, real serialization and handler for grouped writes, route access and sandbox headers |
| Browser network | Yes in fixture E2E | Existing Playwright handlers exercise actual router, state ownership, visible outcomes and outgoing payloads. File persistence belongs to server tests |

### Data Layer Testing Strategy

Use the real file readers and writers with isolated fixtures. Schemas are Config in `crates/core/src/config.rs`, SprintState and output types in `crates/core/src/{sprint,output}.rs`, IssueRecord, DecisionRecord, FactEvent and LaunchLine in `crates/daemon/src/{issues,owner,records}.rs` and Credentials in `crates/store/src/credentials.rs`. Exercise active and archived items, JSONL start/end pairs, isolated decisions and config reload. Compare credentials inside tests without printing them. Browser mocks cannot prove writer ordering or scoped history selection.

### Integration Verification Points

- Keep existing overview reminder tests and issue lifetime, cancellation and prototype selection tests. Use Rust read-model cases for branch rules, mixed prices, corrections and review visibility. In `crates/cli/tests/dashboard_int.rs` retain local Host rejection, JSON writes, scoped URLs, prototype headers and masked downloads. Check generated response names against the browser fixtures.
- In a temporary store with readable launches, a matching current task and a readable log, make `events.jsonl` a directory to force a read error. Exercise the real `launch_rows` and `launch_detail` readers. Compare attempt ID, role, result and cost with the readable case, retain the selected session and require null task reference and decompose count on their respective attempts. Restore readable facts and verify attribution returns. In the timeline fixture start with unreadable events and no cache, verify the incomplete list and unknown Errors now, then open the retained run.
- Check outgoing Connections groups for isolated edits, explicit rechecks and a combined edit in the settings fixture. Exercise the task writer with both groups, a failing final check, changed credentials and pending flags. Verify config, credentials, pending flags, checked account and identity remain unchanged on refusal. Verify successful joint reload, interrupted pair safeguards, notices-only save during Slack failure, and startup refusal. Keep legacy sections covered by dashboard_int and launch_int.
- Migrate the header, now, issue-runs, activity, events, ways, slack-place, settings and text-width fixtures to the replacement contracts in Prerequisite Documents and the six UI Spec Golden States. Keep setup regressions. Check bare Settings opens Lead, both timeline routes mark Records current and the prototype fixture enters by notice URL after checking P4 has no prototype link. Use the Settings tasks table for outgoing requests in fixtures and stories, retaining field checks and verifying hidden storage paths survive reload.
- With readable events and unreadable launches, check GET events still serves both explicit issue and sprint on one line and flags incomplete attribution. Verify an item-only line regains its subjects after recovery. In the reverse failure fixture above, select a launch key in Issue before opening the retained run.

## Verification Strategy

### Correctness Proof Method

At each journey, run focused Rust tests in `ovenspring-daemon` or `ovenspring-server`, the applicable `cargo test -p ovenspring --test dashboard_int` cases and the affected fixture tests from dashboard after `pnpm run build` with `pnpm exec playwright test` and the relevant file (L2). Regenerate with `OVENSPRING_WRITE_TYPES=1 cargo test -p ovenspring-server`, then run the equality test without the variable. For integration run `pnpm run check:all` in dashboard and the existing CI offline gate in order, including `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`, `cargo build --release`, `python3 .github/scripts/check-dependencies.py` and `cargo machete`. Build alone is L3.

For L1, exercise the rendered Golden States against the local attachment with the same representative data, aligning by task and applying the specification's exceptions. Verify stable order and emphasis, a full long goal, real run backlink and conditional editing at wide, intermediate, narrow and compact sizes including 320 CSS px. Check repeated entries with wrapped descriptions, removal and refusal focus above sticky actions. Exercise keyboard and screen reader journeys per the UI Spec § Accessibility Requirements, including announcements, frame exit and no repeated clock announcements. Render P1–P8 in both themes for the configured Storybook axe checks, verify contrast, target spacing, reflow and visible focus manually, and check System theme switching. Record any unexercised environment explicitly. Use the worktree app runner for application checks.

### Early Verification Point

First prove that editing Reviewer and Executor together survives a visit to Access and a refusal on the inactive role. In a temporary configured repository send one role-edits PUT with an allowed change first and an unavailable skill second. Require 400 under that role's skills key and unchanged saved roles. Correct the skill, resubmit, and reread both roles plus unchanged shared settings. Pair this with the routed browser journey that saves Access independently, returns to the selected role with both edits, reveals the refused tab, then saves or cancels both. If any partial value persists or navigation drops a draft, revisit the writer or workspace owner before building the other grouped forms.

### Output Comparison

Use the same stored inputs before and after for preserved behavior and independent expected values for additions. Compare parsed fields and browser targets, allowing the specified presentation changes.

| Identical input | Expected result and comparison |
|---|---|
| Pending GH-204 question with saved-place permalink L, GH-206 depending on 204 and GH-207 on 206, unrelated capacity wait | Compare waits → title/ask/link/delivered → reminder message and dashboard. Keep issue title, answer-question, L and true. Add direct GH-206 and indirect GH-207 once, exclude capacity. Move place and require null/false until redelivery. Ready work retains PR target and only its current notice |
| Proposed A and B, then review awaiting closure | Approval names A and B with no running row required. Review names closure and next proposal. P6 shows planned words before review, then recorded Met or Not met with its evidence. Ended issues alone leave judgment absent |
| GH-208 at 12:06, first phase start 10:00, sole current run 12:00, third review with two applied receiver items and parallel earlier checks | Assert 2 h 6 min versus 6 min, round 3 and two corrections. An extra retry or preparation changes spend where priced, never correction count. Prices 0, 1.25, running null and ended null yield 1.25 plus Pending and Unreported. Pause retains position and removes active clock |
| Same key with working B and kept A containing distinguishable HTML | Compare notice URL → records::run → prototype_html → frame content and headers. Bare selects B, explicit A only A, bare after release latest, absent explicit copy 404. A never shows B's decision or cancels B |
| Attempts x.1 and x.2 plus a separate run y.1 by another role, two retained messages on completed x.1 | From issue and timeline verify x.1 log, both messages in order, its role and saved comparison, then that role and return to x.1. Refuse settings read and retain run facts |
| Event with issue and sprint A, same issue later in B, launch starting before event but ending later, unscoped event and older match past first window | Verify both occurrences in default history, launch after the newer event in display order, intersection selects A only, older match retained through arrival, Errors now independent. Compare masked issue download across both sprints with the same server export |
| Linear key replacement with GitHub checks refusing, then GitHub token replacement with Linear refusing, each from the same baseline as its legacy save | Through the real writer with SetupChecks substitutes, verify only the requested check runs and the replacement survives reload. Compare Linear repair with Tracker, keeping GitHub token, checked destination and identity intact. Compare GitHub repair with General, keeping tracker config, credential and pending flag intact |
| Same saved configuration and accepted edits through existing sections and their new tasks | Compare parsed config, credential endings, checked login and unchanged unrelated fields. Exercise switching CLI, multiple skills and MCP servers, escalation versus round limits, review entry deletion, storage round trip, commands versus tests, Linear and DM refusals. Verify saved values after Cancel and after each rejected check |

## Design Boundaries

The extension points are the existing dashboard readers, generated types, task writer, routes and component map. P1 uses recorded work and P6 exposes review evidence. The owner judges progress. Keep setup, file contracts, service protocols, authority, agent prompts and launch records intact. Historical documents are recorded paths. Draft retention spans the specified in-app navigation, with no reload persistence.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|---|---|---|---|
| Incomplete historical attribution or missing outputs | Misleading history | Medium | Exact joins and unavailable states. Test reopened keys, missing materials and unmatched results |
| Full timeline transfer and additional scoped reads delay visible refresh on long histories | Stale work | Medium | Check a multi-window history during visible polling and after return. Keep detailed reads scoped to the consuming page and measure before optimizing |

## References

- [Dashboard owner journey UI Spec](../ui-spec/dashboard-owner-journey-ui-spec.md#visual-acceptance) and [owner journey](../prd/oven-spring-product-wide-prd.md#owner-journey)
- [Dashboard server](../../crates/server/src/api.rs), [dashboard client](../../dashboard/src/api/client.ts) and [CI checks](../../.github/workflows/ci.yml)
