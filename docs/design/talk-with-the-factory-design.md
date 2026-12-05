# How the Owner Talks with the Factory Design Document

## Overview

The owner chooses, at setup and in Settings, whether they talk with the factory through Slack, through their coding agent session, or through both. One configuration key, `[owner] ways`, records the choice. Every part that today assumes Slack reads that key: the configuration check, setup and Settings saves, the daemon's Slack wiring and the posts it starts, the session gate, and the dashboard's lines. With only the session chosen, the factory runs without Slack, reports no Slack prerequisite, and every request that waits on the owner reaches the session through the records the session already reads.

### Referenced UI Spec

- UI Spec path: `docs/ui-spec/oven-spring-ui-spec.md`. Its GH-140 passages govern: WaysChoice, WaysRow, OwnersRow, Connect, Set the goal, FactoryStatus, GlanceRow Decision status, IssueNow, S-06, ErrorsNow, EventLine and the Vocabulary `<reach>`/`<answer>` table. The prototype `docs/ui-spec/assets/talk-with-the-factory/prototype.html` (approved by the owner, `GH-140-prototype-115`) shows how they look.
- Component structure, states, focus and wording come from the UI Spec and are not restated here. This document fixes the data each screen reads, the API it calls, and the server and daemon behavior behind them.

## Background and Context

### Prerequisite Documents

- `docs/prd/install-and-set-up-prd.md`: AC-098 (the choice, at least one way, Slack fields asked for only when Slack is chosen), AC-099 (session-only runs without Slack), AC-100 (who the factory answers, for each way), AC-012, AC-059, AC-060.
- `docs/prd/owner-decisions-in-slack-prd.md`: AC-029 (decisions reach each chosen way), AC-032, AC-033, AC-068 (a wait whose Slack message is not delivered still waits and is answerable through MCP), AC-092 (the session as a chosen way), AC-093 to AC-097.
- `docs/prd/oven-spring-product-wide-prd.md`: Slack only when chosen; the product-wide constraints.
- `docs/prd/merge-gate-prd.md`: AC-027 (the ready pull request reaches each chosen way).
- `docs/prd/dashboard-progress-prd.md`: AC-043, AC-049 (a pending decision with a Slack message links to it).
- `docs/prd/sprint-management-prd.md`: AC-015 (the proposal reaches each chosen way; the Slack waiting notice only when Slack is chosen), AC-041.
- `docs/prd/factory-recovery-prd.md`: AC-034, AC-037 (pause and resume stay in Slack; the dashboard shows the pause), AC-085.
- `docs/prd/events-and-error-notices-prd.md`: AC-076, AC-077 (error notices reach only an owner who chose Slack), AC-078.
- `docs/prd/issue-intake-filter-prd.md`: AC-072. Only the wording of its links changed; nothing in this design changes intake.
- `docs/adr/ADR-0004-slack-socket-mode-channel.md`: the `Channel` trait stays the Slack interface. Without Slack chosen, the daemon's services hold no channel; `Unconnected` stays the channel of Slack chosen without tokens.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: only the daemon writes to Slack, so the Slack gate is in the daemon.
- `docs/adr/ADR-0008-owner-session-status-line-and-mcp-server.md`, `docs/adr/ADR-0009-approvals-through-mcp-elicitation.md`: the session reads waits and answers through request files. Approvals there carry no identity. Both are unchanged.
- Merged designs updated with this design so they state what it changes (already edited on this branch):
  - `docs/design/owner-session-mcp-design.md`: the session gate reads the chosen ways; the session lists the working agreements pull request; the approval-form refusal and the Slack mark follow the chosen ways; the Config contract.
  - `docs/design/distribution-design.md` (Configuration): `[owner] ways`, `[slack]` required only while Slack is chosen, the legacy `[owner_session]` read.
  - `docs/design/owner-interface-design.md`: `PUT /setup`, `GET /setup`, `GET /overview`, the `ways` Settings section, delivery and approvals by the chosen ways.
  - `docs/design/events-and-error-notices-design.md` and `docs/design/error-clear-in-thread-design.md`: the `not-due` marker, outcome and `notDue` state, Slack's choice before the delivery rules, the Error notices row's visibility.
  - `docs/design/owner-reminder-threads-design.md`: ready-to-merge delivery only while Slack is chosen.

### Requirement Convergence

- **Outcome**: N/A, covered by the PRDs above (install-and-set-up PRD, Success Criteria 1).
- **Non-Goals**: N/A, covered by the PRDs above (Future / Out of Scope in install-and-set-up, owner-decisions and factory-recovery). The owner's words: "The scope is making it configurable. Filling the gaps with Slack is not in scope for this issue." (`GH-140-spec-109`), and the same for every other gap with Slack (`GH-140-spec-112`, `GH-140-prototype-113` item 4).
- **Left open by the owner**: None.

### Standards and Assumptions

#### Applicable Standards
- [x] Rust: `cargo fmt`, `clippy -D warnings`, `cargo test --workspace`, `cargo deny`, `cargo machete` `[explicit]` - Source: `lefthook.yml`
- [x] Dashboard: `pnpm run check:all` (biome, knip, tsc, vitest, Storybook play tests, Playwright e2e) `[explicit]` - Source: `dashboard/package.json`, `lefthook.yml`
- [x] API types are generated from Rust (`OVENSPRING_WRITE_TYPES=1`), and a test fails while `dashboard/src/api/types.gen.ts` differs `[explicit]` - Source: `crates/server/src/types.rs`
- [x] Configuration rejects unknown keys (`deny_unknown_fields`), and every load and save runs `Config::check_shape` `[implicit]` - Evidence: `crates/core/src/config.rs:16-50,485-525,559-590` - Confirmed: Yes
- [x] Settings saves one section at a time; a connection section is checked before saving and is held pending until both files are written (`save_pair`) `[implicit]` - Evidence: `crates/server/src/settings.rs:340-450` - Confirmed: Yes
- [x] A settings change is recorded as `config-reloaded` with one entry per changed path; a boolean or number carries its value, anything else only its path `[implicit]` - Evidence: `crates/daemon/src/lib.rs:385-403,1265-1294`; `dashboard/src/lib/vocabulary.ts:850-900` - Confirmed: Yes

#### Assumed Behaviors
- [x] Without Slack tokens, the daemon already runs on `Unconnected`. Decisions stay `Unsent` and the session lists, reads and answers them. - Evidence: `crates/cli/src/daemon_cmd.rs:441-450,527-540`; `crates/daemon/src/overview.rs:458-526`; `crates/daemon/src/session.rs:101-148`; `docs/design/owner-session-mcp-design.md` Fact Disposition `overview::waits` - Design effect: the session needs no new delivery path for decisions and ready pull requests - Confirmed: Yes
- [x] The working agreements pull request is not in `overview::waits`: the dashboard prepends it through `merge_agreements`, and `session::requests` reads `waits` only, so today it reaches the owner only through the dashboard and the Slack reply in the sprint review's thread. - Evidence: `crates/daemon/src/overview.rs` (`overview`, `merge_agreements`, `waits`); `crates/daemon/src/session.rs` (`requests`) - Design effect: `session::requests` lists it too (Session requests), so it reaches a session-only owner (AC-014, AC-029 held merge, AC-099) - Confirmed: Yes
- [x] `resolve` calls `mark_resolved` only for a decision with a Slack message, so an answer through MCP to a decision with no Slack message settles it without one (AC-096); with no channel the call is skipped. - Evidence: `crates/daemon/src/owner.rs:957-971` - Confirmed: Yes
- [x] The daemon rebuilds its services when `connection_inputs` changes (`refresh`), so a changed choice of Slack applies without a restart once Slack is part of those inputs. - Evidence: `crates/cli/src/daemon_cmd.rs:356-378,491-505` - Confirmed: Yes
- [x] A Slack-unreachable error is recorded only from a Slack call, so with Slack not chosen no "Can't reach Slack" state arises. - Evidence: `crates/daemon/src/overview.rs:361-371` reads `Errors::unreachable`, which only failed service calls fill - Confirmed: Yes
- [x] An array value in `config_changes` is recorded as `{"setting": "<path>"}` and worded "<label> was changed.", which is the sentence the UI Spec asks for. - Evidence: `crates/daemon/src/lib.rs:1288-1293`; `dashboard/src/lib/vocabulary.ts:885-895` - Confirmed: Yes

#### Quality Assurance Mechanisms
- [x] cargo fmt / clippy / test / deny / machete — Enforces: Rust style, lints, behavior — Config: `lefthook.yml` — Covers: `crates/**` — Status: `adopted`
- [x] TS type generation check — Enforces: the wire types match Rust — Config: `crates/server/src/types.rs` — Covers: `dashboard/src/api/types.gen.ts` — Status: `adopted`
- [x] `pnpm run check:all` — Enforces: dashboard lint, unused code, types, unit, Storybook play and Playwright tests — Config: `dashboard/package.json` — Covers: `dashboard/**` — Status: `adopted`
- [x] The daemon alone writes to Slack — Enforces: the Slack gate lives in the daemon — Source: `docs/adr/ADR-0007-daemon-owns-external-writes.md` — Covers: `crates/daemon/src/**` — Status: `adopted`

### Problem to Solve

An owner must connect Slack even when they want to talk with the factory only through their coding agent session. Settings presents Slack as the connection every owner has, with the session as an on/off switch beneath it, and lists the people the factory answers as Slack members only (GH-140).

### Current Challenges

- `[slack]` is required in `.ovenspring/config.toml`, and `check_shape` refuses a configuration without valid Slack ids (`crates/core/src/config.rs:34,566-590`).
- Setup's save requires the Slack block and a passing live Slack check (`crates/server/src/setup.rs:25-31,405`).
- Without Slack tokens, the daemon reports "Slack is not connected." as a prerequisite, which puts the factory "Partly on hold" (`crates/daemon/src/prerequisites.rs:77-83`). Each 500 ms tick it also re-posts every unsent decision and the pause notice, and each failure appends a `channel-error` event (`crates/daemon/src/owner.rs:540-548,1418-1446`).
- The session is gated by a separate switch, `[owner_session] mcp` (`crates/cli/src/session_cmd.rs:94`, `crates/daemon/src/session.rs:311`).
- Dashboard lines say decisions reach the owner and are answered in Slack (UI analysis focus areas).

### Requirements

#### Functional Requirements

- The choice of ways (Slack, session, both; at least one) is made at setup and changed in Settings (AC-092, AC-098).
- Setup asks for, checks and saves Slack only when Slack is chosen (AC-012, AC-098).
- Removing Slack in Settings keeps its channel, tokens, members and the Error notices setting. Adding it back asks for nothing new and checks the kept connection (UI Spec WaysRow).
- With Slack not chosen, the daemon reports no Slack prerequisite, makes no Slack call (none it starts itself, and none on a Slack thread recorded while Slack was chosen), and records no `channel-error` (AC-099).
- With the session not chosen, the MCP server and the daemon refuse session requests and the status line is empty (AC-092). With it chosen, the session behaves as today (AC-094 to AC-097).
- Error notices are attempted only while Slack is chosen. A start or clear recorded while Slack is not chosen has no notice due, whatever the Error notices setting, and the Events page shows no told line for it (AC-077, UI Spec Events "No notice").
- The dashboard reads the chosen ways and words its lines as the UI Spec says (AC-029, AC-049, AC-099, AC-100).
- Configurations saved before the choice existed keep their meaning: Slack chosen, and the session chosen when `[owner_session] mcp = true` (UI Spec WaysRow; AC-092).

#### Non-Functional Requirements

- **Compatibility**: every configuration file that loads today loads with the same meaning - Source: UI Spec WaysRow ("A configuration saved before this choice existed shows Slack chosen, and the session chosen when it was turned on").
- **Applying a change**: a saved choice applies at once, without a restart, as other connection saves do - Source: UI Spec WaysRow ("Applies at once.").

## Acceptance Criteria (AC) - EARS Format

### Configuration

- [ ] **When** a configuration file has no `[owner]` table, the system shall load it with Slack chosen, plus the session when `[owner_session] mcp = true` (AC-092, AC-098).
- [ ] **If** `[owner] ways` is empty, **then** the configuration check shall refuse it under `owner.ways` with "Choose Slack, your coding agent session, or both." (AC-098).
- [ ] **While** Slack is not chosen, the configuration check shall accept the configuration with no `[slack]` table, or with a kept `[slack]` table that it does not validate. **While** Slack is chosen, it shall validate `[slack]` as today and refuse its absence (AC-012, AC-098).

### Setup

- [ ] **When** the owner saves Connect with only the session chosen, the system shall write `[owner] ways = ["session"]`, no `[slack]` table and no Slack tokens, without running the Slack check (AC-098).
- [ ] **When** the owner saves Connect with Slack chosen, the system shall check Slack and write `[slack]` and its tokens as today, with `[owner] ways` holding the chosen ways (AC-012, AC-098).
- [ ] **If** the Connect save holds no way, or holds Slack details without Slack chosen, or Slack chosen without details, **then** the system shall refuse it and save nothing (AC-098).

### Settings

- [ ] **When** the owner saves the ways section without newly adding Slack, the system shall write only `[owner] ways`, check no connection, and keep `[slack]`, the Slack tokens and `[notices]` (AC-098; UI Spec WaysRow).
- [ ] **When** the owner saves the ways section adding Slack, the system shall apply the Slack fields sent with it, check the Slack connection with the kept or entered tokens, and save only when the check passes (AC-012, AC-060, AC-098).
- [ ] **If** the Slack check refuses a value while Slack is added in the ways section, **then** the system shall file the reason under that value's field (`bot_token`, `app_token`, `slack.channel` or `slack.owners`), save nothing, and WaysRow shall show it under that field, a refused saved token's field open as on Replace, with the draft kept (UI Spec WaysRow "Refused by the check or the server", Visual Acceptance 21).
- [ ] **When** a changed choice is saved, the system shall record `config-reloaded` with the change `{"setting": "owner.ways"}`, which the Events page words "Settings changed: How you talk with the factory was changed." (UI Spec Vocabulary, Events).

### Running with the session only

- [ ] **While** only the session is chosen, the daemon shall report no Slack prerequisite, so the factory state is not "Partly on hold" for Slack (AC-060, AC-099).
- [ ] **While** only the session is chosen, the daemon shall leave a new decision `Unsent`, attempt no Slack post for it, a ready pull request, a preparation word, a pause, a waiting-for-issues word or a reminder, and append no `channel-error` event for them (AC-099).
- [ ] **When** Slack is removed while the daemon runs with a lead's reply to a Slack conversation not yet delivered and a sprint review asked in Slack, the daemon shall make no Slack call on those threads, including when the agreements pull request opens, and append no `channel-error` (AC-099).
- [ ] **When** only the session is chosen and a decision waits, the owner shall read and approve it through `ovenspring mcp`, and the issue shall continue with no Slack message posted (AC-029, AC-095, AC-096; owner-decisions PRD scenario 5).
- [ ] **While** the working agreements pull request waits on the owner (merge by the owner, or an approving review GitHub requires), `waiting` shall list it titled "Working agreements and knowledge" with its link, and the status line shall count it, whatever the ways, only while the review applies to the place the files are kept in force (`review_applies`), so a switch hides it at once, also while paused ([Working Agreements and Knowledge Kept Only on This Machine](agreements-on-this-machine-design.md)); the reminder shall still skip it (AC-014, AC-029, AC-068, AC-099, AC-105).
- [ ] **While** Slack is not chosen, an error start or clear shall be recorded with no notice due, whether Error notices is on or off, and a notice still waiting from before Slack was removed shall be settled without an attempt; the Events page shall show no told line for either (AC-077, AC-099; UI Spec Events "No notice").

### Session gate

- [ ] **While** the session is not chosen, `ovenspring mcp` and the daemon shall refuse session requests with the session-off text, change no record, and the status line shall print nothing (AC-092).

### Dashboard

- [ ] The Overview and Setup state shall carry the chosen ways, and each line the UI Spec words by the ways (FactoryStatus, GlanceRow Decision status, IssueNow, S-06, Set the goal, RunView, ErrorsNow, Connections rows) shall read from them (AC-029, AC-049, AC-099, AC-100).
- [ ] **While** the configuration file cannot be used (Overview's `configError` set, or no file), the Overview shall carry `ways: null`, and those lines shall name no way (AC-010 to AC-012; UI Spec FactoryStatus "Settings not applied").
- [ ] **When** the owner saves a changed choice from Settings, the page shall send it to the `ways` section and show the saved response's rows (AC-098).

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/config.rs` | `Config`, `SlackConfig`, `OwnerSessionConfig`, `parse`, `read`, `check_shape` |
| Existing | `crates/server/src/setup.rs` | `SetupRequest`, `save`, `config_of`, `write`, `SetupState` |
| Existing | `crates/server/src/settings.rs` | `SettingsSection`, `save`, `check_connection`, `PendingConnection` |
| Existing | `crates/cli/src/daemon_cmd.rs` | `connection_inputs`, `services_for`, `channel_for` |
| Existing | `crates/cli/src/session_cmd.rs` | `open`, `NO_FORM` |
| Existing | `crates/daemon/src/session.rs` | `OFF`, `apply_session_request`, `requests` |
| Existing | `crates/daemon/src/lib.rs` | `Services.channel`, `services_channel`, `replace_services` |
| Existing | `crates/daemon/src/owner.rs` | `send_decision`, `deliver_waits`, `tell_owner`, `post_ready_notice`, `remind_owner`, `announce_pause`, `resolve`, `is_owner` |
| Existing | `crates/daemon/src/sprint.rs` | `post_waiting`, `tell_agreements_pr` |
| Existing | `crates/daemon/src/conversation.rs` | `deliver`, `settle_conversations` |
| Existing | `crates/daemon/src/prerequisites.rs` | `check_prerequisites` |
| Existing | `crates/daemon/src/errors.rs`, `crates/daemon/src/events.rs` | `failed`, `succeeded`, `notice_state`, `deliver_error_notices`, `Notices::of`, `NoticeState` |
| Existing | `crates/integrations/src/channel/slack.rs`, `crates/server/src/setup.rs` (`SetupChecks::slack`) | `check_setup`: which value the Slack check refused |
| Existing | `crates/daemon/src/overview.rs` | `Overview`, `merge_agreements` (made `pub(crate)`) |
| Existing | `dashboard/src/components/Choices/Choices.tsx` | `CheckGroup` (extended) |
| Existing | `dashboard/src/app/setup/*`, `dashboard/src/app/settings/sections.tsx`, `dashboard/src/components/FactoryStatus`, `dashboard/src/components/Glance`, `dashboard/src/app/issue/*`, `dashboard/src/app/events/*`, `dashboard/src/app/Shell.tsx`, `dashboard/src/lib/vocabulary.ts` | Screens and wording |
| New | `dashboard/src/lib/ways.ts` | The one owner of the `<reach>` and `<answer>` phrases and of the decision status (where a decision is answered, and its Slack link) |
| Existing | `docs/GUIDE.md` | Updated to state the choice |
| Existing | `docs/design/owner-session-mcp-design.md`, `distribution-design.md`, `owner-interface-design.md`, `events-and-error-notices-design.md`, `error-clear-in-thread-design.md`, `owner-reminder-threads-design.md` | Updated with this design (Prerequisite Documents) |

### Integration Points
- **Integration Target**: `.ovenspring/config.toml`, which the server writes and the daemon, the MCP process and the status line read.
- **Invocation Method**: `Config::load` / `Config::read` in each process. The daemon picks up changes through `reload_config` and `refresh`.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/core/src/config.rs:Config::parse, read, check_shape` | The two places a file becomes a `Config`, and the check every save and load runs |
| `crates/cli/src/daemon_cmd.rs:connection_inputs, services_for, channel_for` | The one place the daemon's Slack channel is built |
| `crates/integrations/src/channel/mod.rs:Unconnected` | The channel of Slack chosen without tokens, kept |
| `crates/daemon/src/owner.rs:send_decision, deliver_waits, tell_owner, post_ready_notice, remind_owner, announce_pause` | The posts the daemon starts on its own |
| `crates/daemon/src/sprint.rs:post_waiting` | The waiting-for-issues post |
| `crates/daemon/src/errors.rs:deliver_error_notices` | Error notice attempts and outcomes |
| `crates/daemon/src/events.rs:told, Notices::of, NoticeState` | How notice outcomes reach the Events page |
| `crates/daemon/src/prerequisites.rs:check_prerequisites` | The Slack prerequisite |
| `crates/server/src/settings.rs:save, check_connection` | The section save and connection check pattern |
| `crates/daemon/src/lib.rs:config_changes` | The settings-changed event |
| `dashboard/src/components/Choices/Choices.tsx:CheckGroup, RadioGroup` | `more` under a checked option, already in RadioGroup |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/core/src/config.rs:Config.slack | Persisted configuration contract and backward compatibility | transform | `[owner] ways` becomes the single record of the choice. `[slack]` becomes optional and is validated only while Slack is chosen. `[owner_session]` is read only to derive the ways of a file without `[owner]`, and is never written again. Existing files load with today's meaning. `distribution-design.md` Configuration states the new rules | crates/core/src/config.rs:34,358-364,386-395,566-590; docs/design/distribution-design.md:216-223,316 |
| crates/integrations/src/channel/mod.rs:Unconnected | Daemon behavior with no Slack tokens (today's 'Slack missing' path, which becomes the normal state for a session-only owner) | transform | With Slack not chosen, the daemon's services hold no channel (`Services.channel: None`; kept tokens are not used), so every Slack call site, including the retries on threads recorded while Slack was chosen (`conversation::deliver`, `tell_agreements_pr`), handles the absence where it calls and attempts nothing. `Unconnected` stays the channel of Slack chosen but not connected, with today's retry and `channel-error` behavior | crates/cli/src/daemon_cmd.rs:527-559; crates/integrations/src/channel/mod.rs:239-296; crates/daemon/src/owner.rs:540-548,1418-1446; crates/daemon/src/conversation.rs:323-379; crates/daemon/src/sprint.rs:639-683; crates/daemon/src/lib.rs:81-87,617-677; dashboard/src/lib/vocabulary.ts:979 |
| crates/daemon/src/prerequisites.rs:check_prerequisites | Slack reported missing / factory partly on hold | transform | The Slack branches (not connected, trouble) run only while Slack is chosen. The tracker and GitHub branches are unchanged | crates/daemon/src/prerequisites.rs:77-93; crates/daemon/src/overview.rs:372-376; dashboard/src/components/FactoryStatus/FactoryStatus.tsx:59-92,239-240 |
| crates/daemon/src/owner.rs:tell_owner | Messages that reach only Slack (non-decision notices) | transform | Preparation, ReadyToMerge, WaitingForIssues, Paused and error notices are posted only while Slack is chosen. Without Slack: no post, no `channel-error`, and `tell_owner` records no `told` event, because nothing was told. The ready pull request still reaches the session through `overview::waits`, and the agreements pull request through `session::requests` (Session requests). Bringing the other notices to a session-only owner is out of scope (owner's answers `GH-140-spec-109`, `GH-140-spec-112`) | crates/daemon/src/owner.rs:760-775,781-830,1418-1446; crates/daemon/src/sprint.rs:331-355; crates/daemon/src/errors.rs:598-683; crates/daemon/src/issues.rs:1217-1219 |
| crates/cli/src/session_cmd.rs:open | Session gate | transform | Both gates read `config.chooses(Way::Session)`. The OFF text names the new setting. NO_FORM names Slack only while Slack is chosen | crates/cli/src/session_cmd.rs:85-97,39; crates/daemon/src/session.rs:20-21,306-313; crates/cli/tests/owner_session_int.rs:439,1958 |
| crates/server/src/setup.rs:SetupRequest | Setup Connect contract (API + UI) | transform | `SetupRequest` gains `ways`, and `slack` becomes `SlackSetup \| null`, present exactly when Slack is chosen. The Slack check runs and tokens are written only then. `SetupState` gains `ways` for Set the goal and Run the product. The Slack manifests are always sent, because the dashboard shows the one for the place drafted once Slack is checked (`slackManifests {channel, directMessage}` in place of `slackManifest`; `docs/design/slack-direct-message-design.md`, Data Contracts, GET /setup) | crates/server/src/setup.rs:25-53,381-418,524-575; dashboard/src/app/setup/ConnectView.tsx:55-56,71-77,345-382,440-466,598-633; dashboard/e2e/setup.fixture.e2e.test.ts:33-46; docs/ui-spec/oven-spring-ui-spec.md:537-561 |
| dashboard/src/app/settings/sections.tsx:Connections | Settings presentation (AC-098, AC-100) | transform | The OwnerSession section and row are replaced by the `ways` section and WaysRow. The Slack row shows only while Slack is chosen. The Error notices row shows for every choice, with texts by way (`docs/design/session-errors-and-pause-design.md`, Main Components, Error notices row). OwnersRow follows UI Spec OwnersRow. The e2e row assertion and the `OwnerSession` story are updated to the new rows | dashboard/src/app/settings/sections.tsx:255-338,340-378,383-427,429-466,468-479; crates/server/src/settings.rs:369-385,403-405; dashboard/e2e/events.fixture.e2e.test.ts:320-333; docs/ui-spec/oven-spring-ui-spec.md:424,449-465 |
| dashboard Slack-specific copy | User-facing text that assumes Slack | transform | Each line follows the UI Spec's wording by ways, through `lib/ways.ts`. The Paused panel and RunView drop the resume line without Slack (resume stays Slack's, factory-recovery PRD out of scope). GUIDE describes the choice | dashboard/src/components/FactoryStatus/FactoryStatus.tsx:53-56,108-122,222-238,262-311; dashboard/src/components/Glance/Glance.tsx:66-82; dashboard/src/app/issue/IssueView.tsx:138-144; dashboard/src/app/setup/GoalStepView.tsx:34-35; dashboard/src/app/setup/RunView.tsx:120-136; dashboard/src/app/settings/sections.tsx:684,705,714; dashboard/src/app/merging.ts:13; dashboard/src/components/RoleEditor/RoleEditor.tsx:12; docs/GUIDE.md:45-97,101-102,138,219,263,272-275 |
| crates/daemon/src/errors.rs:deliver_error_notices | Error notices for session-only owner | transform | Whether a notice is due is decided where today's `off` is: when the start or clear line is written (`failed`, `succeeded`, `notice_state`). While Slack is not chosen the line carries `"notice": "not-due"`, CLI-pause starts and notices switched off included, and is never queued. A notice queued before Slack was removed is settled by the drain with outcome `not-due`, unattempted. `NoticeState` gains `NotDue`, and EventLine shows no told line for it. The channel comparison becomes `Option` equality on the chosen Slack channel | crates/daemon/src/errors.rs:186-190,221-300,458-529,598-612; crates/daemon/src/events.rs:147-156,579-589; crates/daemon/src/lib.rs:307,367 |
| sources/answers/GH-140-prototype-113.md,-114.md,-115.md:owner-wording | Wording the owner fixed for the ways choice | preserve | Used verbatim as the UI Spec WaysChoice gives it; the removed note does not return | Owner answers 113 (items 1, 3, 4) and 114 (item 2); prototype.html:178,186,187 carries them; prototype approved in 115. Observed. |
| prototype.html:waysChoice | The ways choice control (shared by Setup and Settings) | transform | One `WaysChoice` component, used by Connect and WaysRow | prototype.html:174-192. Observed. |
| dashboard/src/components/Choices/Choices.tsx:CheckGroup | Reuse for the ways checkboxes | transform | CheckGroup gains `more` under a checked option, and the group hint and error as the fieldset's `aria-describedby`. RoleEditor and AgentsSettings render as before | Choices.tsx:93-121 (CheckGroup) vs 62-91 (RadioGroup); CheckGroup is used by RoleEditor.tsx:292 and AgentsSettings.tsx:117. Observed. |
| dashboard/src/app/setup/ConnectView.tsx:blocks | Setup Connect: blocks, checks and the missing list | transform | The Slack block becomes the ways block. The Slack check and missing entries apply only while Slack is checked. `onSave` sends `ways` and `slack` (null unless chosen) | ConnectView.tsx:52-56 (BLOCK_LIST includes 'slack' unconditionally), 126-192 (useChecks checks every block once complete), 201-218 and 440-451 (blocking/missing over all blocks), 457-468 (onSave always sends `slack`), 598-633 (Slack block). Observed. |
| dashboard/src/app/setup/ConnectView.tsx:SlackHowTo | Slack copy inside Setup | transform | SlackHowTo and the Slack fields are reused under the Slack option in Connect and in WaysRow, worded as the UI Spec Connect row says | ConnectView.tsx:349-351; :629; prototype.html:164,203. Observed. |
| dashboard/src/api/types.gen.ts:SetupRequest,SetupCheck,SetupState,Config | Wire contract the screens read and write | transform | Regenerated from Rust with the contracts below (Data Contracts) | types.gen.ts:686 SetupRequest.slack; :84 Config.slack and owner_session; :667 SettingsSection; SetupState (:700-730); Overview (:435-460); crates/core/src/config.rs:3, :566-590. Observed. |
| dashboard/src/app/setup/GoalStepView.tsx:intro | Setup: Set the goal | transform | Reads `SetupState.ways` and uses `<reach>` from `lib/ways.ts` | GoalStepView.tsx:33-36; prototype.html:259-271. Observed. |
| dashboard/src/app/settings/sections.tsx:Connections | Settings Connections rows and order | transform | Same as the Connections row above | sections.tsx:468-479; prototype.html:324-342; e2e/events.fixture.e2e.test.ts:323-335. Observed. |
| prototype.html:waysEditor,saveWays | Settings: changing the ways | transform | WaysRow builds the `ways` section body (Data Contracts). SettingRow gains a per-save `checks` (the label follows the draft) | prototype.html:295-315, 344-365, 470-476. Observed. |
| dashboard/src/app/settings/sections.tsx:SlackRow,OwnersRow,ErrorNoticesRow | Rows whose wording follows the choice | transform | Visibility, what-lines and the OwnersRow summary follow `config.owner.ways`. The editors are unchanged | sections.tsx:264, :348, :389; prototype.html:334-337, 317-322. Observed. |
| dashboard/src/components/FactoryStatus/FactoryStatus.tsx:said | Now status lines that name Slack | transform | Reads `overview.ways`, with `<reach>`/`<answer>` from `lib/ways.ts` | FactoryStatus.tsx:53-57, :61, :110, :233, :262, :286, :292, :298, :304, :311; prototype.html:369-405. Observed. |
| dashboard/src/components/Glance/Glance.tsx:DecisionRow | Now: Waiting for you row | transform | The UI Spec Decision status table, from `waiting.link`, `waiting.delivered` and `overview.ways`, computed in `lib/ways.ts` | Glance.tsx:67-82; Waiting type types.gen.ts:879-888; prototype.html:395-399. Observed. |
| dashboard/src/app/issue/IssueView.tsx:NowLine,PrototypePage | Issue page and prototype page decision links | transform | Same decision status, from the Shell's overview `ways` | IssueView.tsx:134-145; PrototypePage.tsx:35-39. Observed. |
| dashboard/src/app/settings/sections.tsx:Merging,Product | Other Settings copy that names Slack | transform | Worded as UI Spec Settings (Merging, Running the product) says | sections.tsx ~684, ~705, ~714, ~986; SettingsView.tsx:32. Observed. |
| dashboard/src/app/events/ErrorsNow.tsx:note | Events page notices note | transform | The note shows only while Slack is chosen and notices are off | ErrorsNow.tsx:56-60; prototype.html:336. Observed. |
| dashboard/src/app/Shell.tsx:version | Running version for the guide link | transform | ShellContext gains `version`. Connect and WaysRow build the guide link from it, and show plain text while it is unknown | Shell.tsx:35, :67, :88; App.tsx:19-21. Observed. |
| dashboard/src/lib/vocabulary.ts:SETTING,events | Event sentences and setting labels | transform | Adds `'owner.ways': 'How you talk with the factory'`. Keeps `'owner_session.mcp'` so recorded events still read. Slack event sentences stay as they are | vocabulary.ts:850-870; vocabulary.test.ts:281-283; vocabulary.ts:724-732, 959-979. Observed. |
| docs/ui-spec/oven-spring-ui-spec.md:sections | UI Spec passages that state Slack-only | preserve | Already updated by the UI Spec step (commit d54a58b) | ui-spec:5, :13, :18, :72, :86, :108, :240-249, :270, :282, :424. Observed. |
| docs/GUIDE.md:174-176 | Guide target of the setup link | transform | The heading and anchor stay. Its first line and Connect describe the How you talk with the factory choice; Configuration shows `[owner] ways` | GUIDE.md:174, :176, :37-41. Observed. |
| verification:stories-e2e | Verification surfaces | transform | Updated and extended as Test Boundaries lists | e2e/setup.fixture.e2e.test.ts:15-17,39; e2e/events.fixture.e2e.test.ts:323-335; ConnectView.stories.tsx, GoalStepView.stories.tsx. Observed. |

## Design

### Change Impact Map

```yaml
Change Target: how the owner's ways to talk with the factory are recorded and followed
Direct Impact:
  - crates/core/src/config.rs (OwnerConfig, Way, Config.slack optional, owner_session removed, from_text, check_shape)
  - crates/server/src/setup.rs (SetupRequest.ways, slack optional, save, config_of, write, SetupState.ways)
  - crates/server/src/settings.rs (SettingsSection::Ways replaces OwnerSession; WaysSection; check_connection; pending Slack; refusal filed by the refused value)
  - crates/integrations/src/channel/slack.rs (check_setup names the refused value), crates/server/src/setup.rs (SetupChecks::slack error type) and its implementations
  - crates/cli/src/daemon_cmd.rs (connection_inputs and services_for: no channel when Slack is not chosen)
  - crates/cli/src/session_cmd.rs, crates/daemon/src/session.rs (gate, OFF, NO_FORM; requests lists the agreements pull request)
  - crates/daemon/src/{lib,owner,sprint,conversation,prerequisites,errors,events,overview}.rs (Services.channel optional at every Slack call site; not-due notice; Overview.ways)
  - dashboard: Choices, SettingRow, ConnectView, GoalStepView, RunView, sections.tsx, SettingsView, FactoryStatus, Glance, IssueView, PrototypePage, ErrorsNow, EventLine, Shell, vocabulary, lib/ways.ts (new), merging.ts, RoleEditor
Indirect Impact:
  - dashboard/src/api/types.gen.ts (regenerated)
  - Existing configuration files are written in the new form on their next Settings save
  - docs/GUIDE.md
No Ripple Effect:
  - Slack message formats, Slack event handling, conversations, reminders' wording, pause and resume commands
  - The MCP tools' requests and responses and request files; `waiting` and the status line change only by the agreements entry
  - Tracker, GitHub, intake, sprints, launches, merge gate logic
  - Agent prompts and factory/ files
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `Config.slack: SlackConfig` | `Config.slack: Option<SlackConfig>` + `Config::chosen_slack() -> Option<&SlackConfig>` | Yes | Files without `[owner]` always have `[slack]` and load as Slack chosen |
| `Config.owner_session: OwnerSessionConfig` | `Config.owner: OwnerConfig { ways: BTreeSet<Way> }` + `Config::chooses(Way) -> bool` | Yes | `Config::from_text` derives `ways` from `[owner_session] mcp` when `[owner]` is absent |
| `SetupRequest.slack: SlackSetup` | `SetupRequest { ways: Vec<Way>, slack: Option<SlackSetup>, … }` | Yes | The dashboard is the only client and ships in the same binary |
| `SettingsSection::OwnerSession` (`owner-session`) | `SettingsSection::Ways` (`ways`) with `WaysSection` | Yes | Same binary; the old section name is removed |
| `SetupState` | `+ ways: Option<Vec<Way>>` | No | Added field |
| `Overview` | `+ ways: Option<Vec<Way>>` | No | Added field |
| `Services.channel: Arc<dyn Channel>` | `Services.channel: Option<Arc<dyn Channel>>` (`None` exactly when Slack is not chosen) | Yes | Internal to the daemon and `daemon_cmd`; the compiler names every call site |
| `SetupChecks::slack -> Result<String, String>`, `Slack::check_setup -> Result<String, String>` | `-> Result<String, SlackRefusal>`, `SlackRefusal { part: SlackPart, why: String }`, `SlackPart { BotToken, AppToken, Channel, Member }` | Yes | Setup save, `POST /setup/check` and the `slack` settings section use `why` under their keys as today; their wire output is unchanged |
| `NoticeState::{Told,Waiting,Failed,Off}` | `+ NotDue` (line marker `"notice": "not-due"`, drain outcome `"not-due"`) | No | Records without it read as before |
| `session::OFF`, `NO_FORM` | Reworded; NO_FORM by the chosen ways | No | Text only |
| `session::requests` (`waiting`, status line) | `+` the agreements `SessionWait` (no id, no responses) first while it waits on the owner | No | Same `SessionWait` shape; an entry without an id already exists for a ready pull request |

### Architecture Overview

`.ovenspring/config.toml` holds the choice in one key. The server writes it (setup, Settings). Every process reads it through `Config`, which offers two questions: `chooses(Way)` and `chosen_slack()`. A consumer of Slack details asks `chosen_slack()`, so an unchosen, kept `[slack]` is never used by accident. The daemon builds its Slack channel only from `chosen_slack()`: while Slack is not chosen its services hold no channel at all (`Services.channel: None`). Every Slack call in the daemon goes through that field, so each call site handles the absence where it calls, and none can reach Slack: the posts the daemon starts itself, the retries on threads recorded while Slack was chosen (a conversation's undelivered turns, the agreements pull request's reply in the sprint review's thread), the marks on earlier messages, and replies to Slack events, which cannot arrive. The session's records and gate are unchanged except that the gate reads `chooses(Way::Session)`. The dashboard reads the ways from `Overview`, `SetupState` and `Config`, and words its lines through one module, `lib/ways.ts`.

### Data Flow

```
Setup Connect ──PUT /setup {ways, slack|null}──► setup::save ──► config.toml [owner] ways (+ [slack], tokens when Slack chosen)
Settings WaysRow ──PUT settings/ways {ways, slack|null}──► settings::save ──► [owner] ways (+ [slack], tokens when Slack added)
config.toml ──Config::from_text (derive ways for old files)──► Config
   ├─ daemon: connection_inputs(chosen_slack) ─► Services.channel = Some(Slack client | Unconnected) | None
   │          every Slack call site handles None; prerequisites; error lines marked not-due at record
   │          overview::waits (unchanged)
   ├─ ovenspring mcp / status-line: gate chooses(Session) ─► session::requests (merge_agreements + overview::waits, as overview() reads them)
   └─ server: overview::of_repo (Config::load ok → ways, else null) ─► Overview{…, ways}; SetupState{…, ways}, Config (Settings)
Dashboard: overview.ways / setup.ways / config.owner.ways ─► lib/ways.ts ─► FactoryStatus, GlanceRow, IssueNow, PrototypePage, GoalStepView, RunView, Connections rows, ErrorsNow
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Config load | `Config::parse`, `Config::read` | `toml::from_str` into `Config` | `Config::from_text`: parse the TOML table, derive `[owner]` from `[owner_session]` when `[owner]` is absent, remove `[owner_session]` in that case, then deserialize | Single function used by both | config.rs unit tests on legacy and new files |
| Daemon Slack channel | `connection_inputs`, `services_for` | Slack client when tokens held, else `Unconnected` | `None` while `chosen_slack()` is `None`; otherwise as today | `refresh` sees changed inputs and rebuilds the services in the same pass as the reload | daemon_cmd unit test: a configuration with Slack not chosen and tokens held yields `Services.channel == None`, both with no pending marker and with `pending.slack()` set and previous services holding a channel |
| Every Slack call | owner.rs, sprint.rs, conversation.rs, errors.rs, prerequisites.rs, session.rs (preview `tell`) | `services.channel.<call>`; on failure `channel-error` | The call is made only on `Some(channel)`; `None` takes the outcome Main Components lists | `replace_services` | In-process daemon tests reading `events.jsonl`, `decisions`, `conversations` and `prerequisites.json` |
| Session gate | `session_cmd::open`, `session::apply_session_request` | `owner_session.mcp` | `chooses(Way::Session)` | Config read per call | `owner_session_int.rs` |
| Settings ways section | `settings::save` | `owner-session` section | `ways` section | Section name | settings.rs unit tests |

### Main Components

#### Config (`crates/core/src/config.rs`)

- **Responsibility**: the one record of which ways are chosen and of the Slack details. It refuses a configuration with no way, or with Slack chosen and no valid Slack details.
- **Interface**: `Way { Slack, Session }` (serde `"slack"`, `"session"`; ordered Slack first). `OwnerConfig { ways: BTreeSet<Way> }`. `Config.owner: OwnerConfig` (required after `from_text`). `Config.slack: Option<SlackConfig>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`). `Config::chooses(&self, Way) -> bool`. `Config::chosen_slack(&self) -> Option<&SlackConfig>` (Some only when Slack is chosen and details exist). `OwnerSessionConfig` and `Config.owner_session` are removed. The module doc names `owner.ways` as having no default in a new file, with the legacy derivation.
- **Dependencies**: `toml` (already used).

#### Setup save (`crates/server/src/setup.rs`)

- **Responsibility**: Connect's save of the chosen ways, and of Slack only when chosen.
- **Interface**: see Data Contracts. `config_of` writes `owner.ways` from the request, and `slack: request.slack.map(…)`. `save` runs `context.checks.slack` only for `Some(slack)`. `write` writes Slack tokens only for `Some(slack)` (otherwise `credentials::Slack::default()`). `SetupState.ways` is `Config::read(..).ok().map(|c| c.owner.ways)` once a configuration exists.
- **Dependencies**: Config.

#### Settings ways section (`crates/server/src/settings.rs`)

- **Responsibility**: changing the choice. A newly added Slack is applied, checked and held pending like the Slack section.
- **Interface**: `SettingsSection::Ways` (`"ways"`), body `WaysSection` (Data Contracts). When Slack is not in the saved ways and is in the request, it applies `WaysSection.slack` as `SettingsSection::Slack` applies its body: it creates `[slack]` when absent, keeps held tokens for empty token fields, runs the Slack check, and uses `PendingConnection::Slack`. A refusal of that check is filed under the field of the value it names, by the drafted place, as the Settings `ways` column of `docs/design/slack-direct-message-design.md`, Server setup and Settings, Refusal keys, says (`BotToken` and `ChannelScopes` → `bot_token`, `AppToken` → `app_token`, `Channel` → `slack.channel`, `Member` and `DirectMessage` → `slack.owners`), so WaysRow can open that field. In every other case `slack` must be null, only `owner.ways` changes, and no connection is checked. The `slack` section files its refusals by the Settings `slack` column of the same table: under `"slack"` as before, except `ChannelScopes` under `bot_token`, `AppToken` under `app_token`, and, with a direct message, `Member` and `DirectMessage` under `slack.owners`.
- **Slack check** (`Slack::check_setup`, `SetupChecks::slack`): each failing step names the value it tested: `auth.test` → `BotToken`, `conversations.history` → `Channel`, `users.info` → `Member`, `apps.connections.open` (its transport failure included) → `AppToken`. The `why` texts are today's.
- **Dependencies**: Config, `check_connection`, `save_pair`.

#### Daemon Slack gate (`crates/daemon/src/*`, `crates/cli/src/daemon_cmd.rs`)

- **Responsibility**: no Slack activity while Slack is not chosen. Today's behavior while it is chosen.
- **Interface**: `connection_inputs` builds `slack: Option<SlackConnection>` from `chosen_slack()`. `services_for` builds `Services.channel: Option<Arc<dyn Channel>>`: `None` for `slack: None`, whatever the pending marker says, since a channel the owner did not choose is never used and the marker only guards which Slack pair to use; else, while a Slack save is pending (`pending.slack()`, including the `PendingConnections::all()` read-failure fallback), the previous services' channel is kept only when its target equals the configured Slack place, and otherwise, with or without a previous channel, `Unconnected` with target `None` is built, so nothing is posted in a place the configuration has left (`docs/design/slack-direct-message-design.md`, Daemon services, which owns this pending rule); else `channel_for` as today (`Unconnected` without tokens). The `slack: None` branch comes first because a Ways save that removes Slack writes only the configuration (no `save_pair`), so a marker left by an interrupted Slack save survives it; the marker stays as it is and is cleared by the next Slack save, as today. The previous services' secrets stay in the mask set while the marker is set, as today. The channel target (`Daemon.services_channel`) follows the same order: `None` for `slack: None`, and `None` for a pending save to another place. `Daemon.services_channel: Option<Place>`. The one fact "Slack is not chosen" is `services.channel == None` inside the daemon; no call site reads the configuration for it. A pending save to another place is `services.channel == Some(Unconnected)` with no place in force (`Daemon::place_in_force` is `None`): Slack is chosen and its services wait for the new place. On `None`:
  - `send_decision` / `deliver_waits`: the decision stays `Unsent`, with no event. `decide` still saves it, so `waits` lists it.
  - `post_ready_notice`: after `ready_since` is set, nothing is posted or recorded.
  - `tell_owner`: no post and no `told` event.
  - `announce_pause`: `pause_announced = halted`, no post.
  - `post_waiting`: `set_told_waiting(None)`, no post.
  - `remind_owner`: no replies.
  - `conversation::deliver` (from `settle_conversations` and `consume_conversation_item`): undelivered turns stay undelivered and saved, with no event; they are sent if Slack is chosen again, as a turn Slack did not confirm is today.
  - `sprint::tell_agreements_pr`: no reply. The agreements pull request reaches the session through `session::requests` (Session requests) and the dashboard through `merge_agreements` (UI Spec Waiting for you, "Working agreements and knowledge").
  - `resolve` (`mark_resolved` on a decision's earlier message): skipped; the decision is answered as today.
  - `take_channel_events`: no events. Replies to events (`refuse_press`, commands, previews told in a thread) therefore do not arise; a preview told to the session is unchanged.
  - `deliver_error_notices`: this comes before the notices switch and every other delivery rule, on the first pass after a restart too: each waiting notice (one queued before Slack was removed, M-08 included) is recorded with outcome `"not-due"`, unattempted; no `mark_ended`.
  - Error lines: `notice_state()` returns `"not-due"` first while the channel is `None`, before the `notices.errors` choice; `failed` uses it for agent CLI starts too, in place of `"pause"`. Such a line is never queued (`Errors::apply` queues only `waiting` and `pause`); the CLI error's pause is still committed by its `unpaused` entry, and `announce_pause` keeps `pause_announced` in step.
  - `check_prerequisites`: the Slack branches are skipped.
  - `is_owner`: reads `chosen_slack()`'s owners.
- **Dependencies**: Config. `Channel` and `Unconnected` are unchanged.

#### Session gate (`crates/cli/src/session_cmd.rs`, `crates/daemon/src/session.rs`)

- **Responsibility**: refuse session requests while the session is not chosen.
- **Interface**: `open` and `apply_session_request` check `config.chooses(Way::Session)`. `session::OFF` reads "Your coding agent session is not chosen in Settings, under How you talk with the factory; nothing was done.". The approval-form refusal reads "This CLI cannot show the approval form, so nothing was approved; approve in Slack." while Slack is chosen, and "This CLI cannot show the approval form, so nothing was approved; approve in a coding agent CLI that shows it." otherwise. The wording is the factory's; neither text is owner-fixed. The approval itself still counts only through an accepted form (ADR-0009).

#### Session requests (`crates/daemon/src/session.rs`, `crates/daemon/src/overview.rs`)

- **Responsibility**: the session lists every request that waits on the owner, the working agreements pull request included (AC-014, AC-029 held merge, AC-099).
- **Interface**: `overview::merge_agreements` becomes `pub(crate)` and gains one rule: it returns nothing until the agreements pull request is open (the sprint records `agreements_url`), since opening it is the factory's, and only while `review_applies(config.agreements.in_repository)` holds, so a switch of where the agreements and knowledge are kept hides it at once, also while paused ([Working Agreements and Knowledge Kept Only on This Machine](agreements-on-this-machine-design.md)). So the entry reaches neither the session nor the dashboard's Waiting for you before then, and once it does, its `link` is that pull request and `delivered` is true. `session::requests` reads the sprint it already reads and lists `merge_agreements(sprint, Some(config))` first, then the `waits` entries, as `overview()` orders `decisions`. The agreements entry is a `SessionWait` with `id: None`, `issue: None`, `ask` `mergeOnGithub` or `approveOnGithub`, `title` "Working agreements and knowledge", `link` and `delivered` as `merge_agreements` gives them, `responses: []`, and `text` the UI Spec's FactoryStatus line for its ask: "Merge the working agreements and knowledge on GitHub. The next sprint is proposed once they are merged." or "Approve the working agreements and knowledge on GitHub. The factory then merges them and proposes the next sprint.". `read_request` and `respond` are unchanged: an entry without an id is read from `waiting` and acted on in GitHub, as a ready pull request is. `overview::waits` is unchanged, so `remind_owner` still skips the agreements pull request (AC-068).

#### Dashboard (`dashboard/src/**`)

- **Responsibility**: the screens the UI Spec specifies.
- **Interface**: `lib/ways.ts` exports `reach(ways)`, `answer(ways)`, and `decisionStatus(ways, waiting)`, each taking `Way[] | null`. `decisionStatus` returns the UI Spec Decision status parts: the action, whether it links, the link target (message or pull request), the muted place text, and a trailing "Slack message ↗" link. For `null` (the configuration cannot be used) no way is named: `reach` and `answer` return no phrase (the sentence reads without it, e.g. "The proposal will reach you."), and `decisionStatus` gives no place text, with "Open the pull request ↗" for Merge on GitHub and "Slack message ↗" when a message link is recorded, both of which the UI Spec draws from the wait rather than the ways. GlanceRow, IssueNow, PrototypePage, FactoryStatus, GoalStepView and RunView use these. `CheckGroup` gains `more` and the described-by hint and error. `SettingRow` takes `checks` per save (a value or a function of the draft). `WaysChoice` is a new component in `app/setup` or `components` (by its two users). `ShellContext` gains `version`.

### Selected Design

The choice is one key, `[owner] ways`, a set of `slack` and `session`. Slack's details stay in `[slack]`, optional and validated only while Slack is chosen. A file without `[owner]` is read with the ways it meant before (Slack, plus the session when `[owner_session] mcp = true`). The loader drops `[owner_session]` in that case, so the next save writes the new form. Setup and Settings write the ways. Slack is checked and written only when it is chosen, or added back in Settings. The daemon builds a Slack client only from the chosen Slack. While Slack is not chosen its services hold no channel, so no Slack call is made from any site, it reports no Slack prerequisite, and error lines are written with no notice due. Requests reach a session-only owner through the existing `overview::waits` record, the MCP server and the status line, and the working agreements pull request through `merge_agreements`, which the session now lists as the dashboard does. Their gate reads the session's place in the ways. The dashboard reads the ways from Overview (from the configuration the server loads, null while it cannot be used), SetupState and Config and words each line through `lib/ways.ts`. The Slack check names the value it refused, so WaysRow opens that field.

- **Addition**: `[owner] ways` (one persistent key, a closed set) replacing `[owner_session] mcp`
  - **Current evidence**: AC-098 (choose Slack, session, or both; at least one); UI Spec WaysRow (removing Slack keeps its connection; a saved change is one event "How you talk with the factory was changed.").
  - **Lower-surface insufficiency**: Using the presence of `[slack]` as "Slack chosen" cannot keep a removed connection, which the UI Spec requires. Keeping `owner_session.mcp` and adding a Slack flag puts one fact in two tables: the at-least-one rule spans both, and the event becomes two boolean lines ("… is now on/off") instead of the specified sentence.
  - **Subtraction result**: Without it, a session-only choice and a kept-but-removed Slack cannot both be stored (AC-098, UI Spec WaysRow).
- **Addition**: legacy derivation in `Config::from_text`
  - **Current evidence**: existing repositories hold `[slack]` and optionally `[owner_session]`; `deny_unknown_fields`; UI Spec WaysRow (old configurations show their meaning).
  - **Lower-surface insufficiency**: A serde default cannot read a sibling table. Keeping `owner_session` in the model keeps the duplicate fact.
  - **Subtraction result**: Without it, every existing configuration fails to load or loses the session choice (Compatibility requirement).
- **Addition**: `SettingsSection::Ways` / `WaysSection` (replaces `OwnerSession`)
  - **Current evidence**: AC-098 (changed in Settings); UI Spec WaysRow (adding Slack checks the connection in the same save).
  - **Lower-surface insufficiency**: The `slack` section cannot change the ways, and the `owner-session` section held only the session flag.
  - **Subtraction result**: The choice could not be changed in Settings (AC-098).
- **Addition**: `NoticeState::NotDue`, from the line marker `"notice": "not-due"` and the drain outcome `"not-due"`
  - **Current evidence**: UI Spec Events "No notice" (no told line for a start or clear while Slack was not chosen); AC-077, AC-099.
  - **Lower-surface insufficiency**: `Off` renders "Not told: error notices are off.", which is false for a session-only owner whose notices switch is on, and gives a told line the UI Spec omits when it is off. `Failed` and `Waiting` are false too. The marker reuses the existing place `off` is recorded (the line's `failure.notice`, read by `Notices::of`), so a line never queued needs no outcome line. The drain outcome exists only for a notice queued while Slack was chosen and still waiting when it was removed: left waiting it would show "Waiting" and be posted, stale, if Slack is chosen again; `dropped` reads as notices off.
  - **Subtraction result**: The Events page would state a false reason or a told line the UI Spec omits, or a pending notice forever (UI Spec Events).
- **Addition**: `SlackRefusal { part, why }` from the Slack check
  - **Current evidence**: UI Spec WaysRow "Refused by the check or the server" and Visual Acceptance 21 (the refused token's field opens).
  - **Lower-surface insufficiency**: `check_connection` files the check's text under the section name, and the token is named only inside the text; matching the text would bind the field to wording `slack.rs` owns. Only the check knows which step failed.
  - **Subtraction result**: A revoked saved token would be refused under the buttons with its field closed, so the owner cannot enter the new one there (UI Spec WaysRow).
- **Addition**: `Overview.ways`, `SetupState.ways`
  - **Current evidence**: UI Spec FactoryStatus, GlanceRow Decision status, IssueNow, S-06, Set the goal, RunView all word by the chosen ways; FactoryStatus reads only Overview, and Setup reads only SetupState.
  - **Lower-surface insufficiency**: The settings API's Config is not loaded on Now, issue or setup pages. Deriving the ways from other Overview fields is impossible: an undelivered wait looks the same with or without Slack chosen. `overview::of_repo` already loads the configuration for `configError` and reads it for `tracker`, so the field needs no new state: it is the loaded file's ways, and `null` while the file cannot be used, when the running daemon may still follow a different, earlier choice the server cannot see.
  - **Subtraction result**: Those lines cannot be worded as specified (AC-029, AC-049, AC-099).
- **Addition**: `Services.channel` becomes optional
  - **Current evidence**: AC-099 (no Slack activity without Slack); `conversation::deliver` and `tell_agreements_pr` call Slack on threads recorded earlier, outside any list of self-started posts (finding I001).
  - **Lower-surface insufficiency**: Gating listed call sites on the configuration leaves each other or later call site free to reach `Unconnected` and append `channel-error`. With the absence in the field's type, the compiler requires every call site to handle it.
  - **Subtraction result**: A session-only owner gets a `channel-error` each pass for a stored reply, and a reply attempt for each agreements pull request (AC-099).
- **Addition**: `dashboard/src/lib/ways.ts`
  - **Current evidence**: UI Spec Component table: "the `<reach>` and `<answer>` phrases have one owner, shared by FactoryStatus and Set the goal". GlanceRow, IssueNow and S-06 share the Decision status rule.
  - **Lower-surface insufficiency**: Inlining the phrases in six components writes one rule six times.
  - **Subtraction result**: The UI Spec's single-owner requirement is unmet.
- **Addition**: `ShellContext.version`, a per-save `SettingRow.checks`, `CheckGroup` `more` and described-by
  - **Current evidence**: UI Spec WaysChoice (guide link with the running version), WaysRow (Save or Check and save by the draft), Component table (CheckGroup extend, SettingRow per save).
  - **Lower-surface insufficiency**: These extend existing owners instead of adding parallel components.
  - **Subtraction result**: The specified link, button and accessibility cannot be rendered.

- **Addition**: the agreements entry in `session::requests`
  - **Current evidence**: AC-099 (every request that waits on the owner reaches the session), AC-029 (a held merge is a decision), AC-014 (the agreements pull request is held for the owner); without Slack, `tell_agreements_pr` makes no reply and `session::requests` reads `waits` only.
  - **Lower-surface insufficiency**: Adding it to `overview::waits` would make `remind_owner` remind it, which AC-068 excludes. Reusing `merge_agreements` adds one call and one rule: nothing waits on the owner until the agreements pull request is open, which also keeps the entry out of the dashboard's Waiting for you until then.
  - **Subtraction result**: A session-only owner is never told the agreements pull request waits, and the next sprint is not proposed until they find it on the dashboard (AC-099).

No new Channel implementation, delivery path, record, or session tool is added: the absent channel, `overview::waits`, `merge_agreements` and the existing MCP tools carry the session-only case.

### Data Contracts

#### Configuration file

```yaml
Contract: .ovenspring/config.toml
Input:
  Type: TOML
  Shape (new): |
    [owner]
    ways = ["slack", "session"]   # one or both; written in this order
    [slack]                       # present when Slack is or was chosen; its keys: docs/design/slack-direct-message-design.md, Data Contracts, Configuration file
    place = "channel"             # absent = "channel"
    channel = "C0123456789"
    owners = ["U0123456789"]
  Preconditions: a file with [owner] has no [owner_session] (unknown key → parse error, as today for any unknown key)
  Validation (check_shape):
    - owner.ways empty → Invalid key "owner.ways", "Choose Slack, your coding agent session, or both."
    - Slack chosen, [slack] absent → Invalid key "slack.channel", "Enter the Slack channel ID."
    - Slack chosen → the slack.channel / slack.owners rules by slack.place (docs/design/slack-direct-message-design.md, Main Components, Config)
    - Slack not chosen → [slack], when present, is not validated
Output:
  Type: Config with owner.ways and slack: Option<SlackConfig>
  On Error: ConfigError::Parse / Invalid as today
Invariants:
  - A file without [owner] means ways = {slack} ∪ ({session} if [owner_session] mcp = true)
  - to_toml never writes [owner_session]
```

#### PUT /setup (`SetupRequest`)

```yaml
Contract: SetupRequest (camelCase, deny_unknown_fields)
Input:
  Type: { cli, tracker, repo, github, ways: Way[], slack: SlackSetup | null }   # SlackSetup = { botToken, appToken, place, channel, owner } (docs/design/slack-direct-message-design.md, Data Contracts, PUT /setup)
  Preconditions: ways non-empty; slack non-null exactly when ways contains "slack"
  Validation: ways empty → Invalid {"owner.ways": "Choose Slack, your coding agent session, or both."} (from check_shape);
              slack null while "slack" chosen → Invalid {"slack": "Enter the Slack details."};
              slack given while "slack" not chosen → Invalid {"slack": "Slack is not chosen."}
Output:
  Type: SetupState
  Guarantees: Slack check run and Slack tokens written only when slack is non-null
  On Error: SetupRefused::Invalid (keys as above, or the check's section name; for the Slack check, `bot_token` for ChannelScopes, otherwise `slack`, as docs/design/slack-direct-message-design.md, Refusal keys, says) — nothing written
```

#### PUT settings section `ways` (`WaysSection`)

```yaml
Contract: WaysSection (camelCase, deny_unknown_fields)
Input:
  Type: { ways: Way[], slack: SlackSection | null }   # SlackSection = { place, channel, owners, botToken?, appToken? }, the one shape the slack section takes too (docs/design/slack-direct-message-design.md, Data Contracts, PUT settings section slack)
  Preconditions: slack non-null exactly when "slack" is in ways and not in the saved ways
  Validation: as setup for ways and slack presence; then check_shape; then the Slack check when slack non-null
Output:
  Type: the saved settings response, as other sections
  Guarantees: without slack, only owner.ways changes and no connection is checked; with slack, [slack] and tokens are applied, checked, and saved through save_pair(PendingConnection::Slack)
  On Error: Refusal::Invalid (HTTP 400 {"errors": {...}}) — nothing saved, keyed:
    - "owner.ways": no way chosen
    - "bot_token" / "app_token": token missing ("Enter the bot token.") or refused by the check (SlackRefusal.part BotToken or ChannelScopes / AppToken)
    - "slack.channel": invalid (check_shape) or refused by the check (part Channel)
    - "slack.owners": invalid (check_shape) or refused by the check (part Member, e.g. "Slack has no member U0… (user_not_found).", or, with a direct message, part DirectMessage)
    - "slack": slack present or absent against the rule above
Invariants:
  - Removing Slack leaves [slack], Slack tokens and [notices] as they were
  - A check refusal names exactly one field; the dashboard shows it there (a saved token's field opened as on Replace) and keeps the draft
```

#### Overview and SetupState

```yaml
Contract: Overview, SetupState
Output:
  Overview.ways: Way[] | null       # producer: overview::of_repo in the server (api.rs get_overview). The ways of
                                    # Config::load(repo) when it succeeds; null when it fails (configError set, or no file).
                                    # overview() takes them from its `config` only while its `config_error` is None.
  SetupState.ways: Way[] | null     # null until Connect has saved a configuration
Invariants:
  - Waiting.link and Waiting.delivered keep their meaning; the dashboard combines them with ways (UI Spec Decision status)
  - ways null: the dashboard names no way (lib/ways.ts); configError, status and the other fields behave as today
  - The file the server loads is the one the daemon applies on its next reload; while it cannot be used the daemon keeps an earlier choice the server cannot see, so null is served rather than the file's choice
```

#### Error notice outcome

```yaml
Contract: events.jsonl error start / clear lines (failure.notice) and {"event": "error-notice", "failure", "phase", "outcome", "at"}
Output:
  failure.notice (start or clear line): "waiting" | "off" | "pause" | "not-due"   # "not-due" new: written while Slack is not chosen, never queued
  outcome (error-notice line): "told" | "failed" | "dropped" | "not-due"        # "not-due" new: a notice queued before Slack was removed, settled unattempted
  NoticeState: Told | Waiting | Failed | Off | NotDue     # NotDue from either "not-due"
Invariants:
  - A told record still wins over the others for the same start or clear
  - While Slack is not chosen, "not-due" is written whatever notices.errors says
  - The EventLine shows no told line for NotDue
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| ways | Dashboard → PUT /setup | preserved | JSON array of `"slack"`, `"session"` | serde into `Vec<Way>`; unknown value → request refused | Copied into `owner.ways` (set) |
| ways | Dashboard → PUT settings/ways | preserved | same | same | Replaces `owner.ways` |
| owner.ways | server → config.toml | transformed | `[owner]\nways = ["slack", "session"]` (BTreeSet order) | `Config::from_text`; absent `[owner]` → derived | Read by the daemon, the MCP process, the status line and the server |
| owner_session.mcp | config.toml (old files) → Config | dropped | `[owner_session]\nmcp = true` | Read only when `[owner]` is absent; folded into `owner.ways` | Never written again |
| slack | Dashboard → setup/settings | preserved | `SlackSetup` / `SlackSection` JSON or `null` | Required iff Slack is chosen (setup) or newly added (settings) | Becomes `[slack]` and Slack tokens |
| Overview.ways | server (`overview::of_repo`) → dashboard | preserved | JSON array, or `null` while the configuration cannot be used | TS `Array<Way> \| null` | `lib/ways.ts` |
| SlackRefusal.part | Slack check → settings `ways` refusal | transformed | Refusal key `bot_token`, `app_token`, `slack.channel` or `slack.owners`, value `why` | WaysRow maps the key to its field | Setup and the `slack` section keep `why` under their existing keys |
| SetupState.ways | server → dashboard | preserved | JSON array or `null` | TS `Array<Way> \| null` | GoalStepView, RunView |
| `not-due` | daemon → events.jsonl → events page | preserved | `"failure": {"notice": "not-due", …}` on the start or clear line; `"outcome": "not-due"` on an `error-notice` line | `Notices::of`: the marker as it reads `off` today; the outcome through `events::told` → `Recorded::NotDue`; both → `NoticeState::NotDue` (`{"state":"notDue"}`) | EventLine omits the told line |
| config-reloaded `owner.ways` | daemon → events page | preserved | `{"setting": "owner.ways"}` | `SETTING['owner.ways']` | "How you talk with the factory was changed." |

### State Transitions and Invariants

```yaml
State Definition:
  - Initial State: no configuration (setup); after Connect, ways as chosen
  - Possible States: {slack}, {session}, {slack, session}; [slack] kept or absent while Slack is not chosen
State Transitions:
  {slack} → remove Slack, add session (Save) → {session}, [slack] and tokens kept; on the next refresh the daemon's services hold no channel. Records left from Slack (undelivered conversation turns, decision messages, the sprint review's message, waiting error notices) stay; no Slack call is made on them, and waiting error notices are settled not-due
  {session} → add Slack with kept connection (Check and save, check passes) → {slack, session} or {slack}; Unsent decisions are delivered to Slack by deliver_waits
  {session} → add Slack with no connection (four fields, Check and save) → Slack chosen
  any → none chosen → refused, state unchanged
System Invariants:
  - At least one way is chosen in every saved configuration
  - Slack details are used only through chosen_slack()
  - While Slack is not chosen, the daemon's services hold no channel, so it makes no Slack call from any site and appends no channel-error; a preview started from Slack replies through the channel in force when it finishes
  - A Slack listener started after Slack is chosen again, in a running daemon or at its start, reads only what the channel received from then on, so nothing sent in Slack while it was not chosen answers or commands anything
  - Every wait stays in overview::waits whatever the ways; the session lists it, and the agreements pull request while it waits on the owner, while the session is chosen
```

### UI Error State Design

| Component / Screen | Loading | Empty | Error | Partial |
|-------------------|---------|-------|-------|---------|
| WaysChoice (Connect, WaysRow) | Slack check "Checking…" as today | None chosen: both unchecked | UI Spec WaysChoice / WaysRow refusals. WaysRow maps `owner.ways` to the fieldset, `bot_token` / `app_token` to that token's field (opened as on Replace when it is a saved one), `slack.channel` to the channel field, `slack.owners` to the members field, and any other key under the buttons; the draft is kept | — |
| Lines worded by the ways (FactoryStatus, DecisionRow, IssueNow, PrototypePage) | — | — | — | `overview.ways` null: no way named (Dashboard interface) |
| Guide link | — | — | — | Version unknown: plain text (UI Spec WaysChoice) |

### Client State Design

| State Category | State | Management Method | Sync Strategy | Reset/Clear Behavior |
|---------------|-------|-------------------|---------------|----------------------|
| Server state | `overview.ways`, `setup.ways`, `config.owner.ways` | Existing polls (`usePoll`) and the settings load | Polling, as today | — |
| Temporary state | WaysRow draft (ways, Slack fields) | SettingRow's form state | Saved on Save / Check and save | Cancel discards the draft |

### UI Action - API Contract Mapping

| UI Action | API Endpoint | Request | Response | Error Contract |
|-----------|-------------|---------|----------|----------------|
| Connect Continue | `PUT /setup` | `SetupRequest` with `ways`, `slack` or null | `SetupState` | Invalid map keyed by `owner.ways`, `slack`, field keys, check sections → missing list |
| Slack check while typing (Connect, WaysRow without connection) | `POST /setup/check` `{section: "slack", …}` with `place` (`docs/design/slack-direct-message-design.md`, Data Contracts, POST /setup/check) | the block with `place` and a nullable channel | `SetupFound` | `errors.slack` on the ✗ line; `errors.bot_token` under the bot token field |
| WaysRow Save / Check and save | `PUT /settings/ways` | `WaysSection` | saved settings; the page shows the rows from `config.owner.ways` of the response | Invalid map → field or buttons by key (UI Error State Design) |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Validation | No way chosen | `check_shape` / request validation | Refuse, save nothing | UI Spec error "Choose Slack, your coding agent session, or both." |
| Validation | Slack chosen without details | Request validation, `check_shape` | Refuse | Field messages |
| External | Slack check fails when Slack is added | `context.checks.slack` | Refuse; draft kept | Reason under the field or buttons |
| Configuration | A hand-edited file with both `[owner]` and `[owner_session]` | Unknown key on parse | `config-refused` as today; the last configuration stays in force | The dashboard shows the parse error as today |
| Infrastructure | Slack chosen but tokens missing | `connected() == false` | Today's prerequisite and retry | "Slack is not connected." as today |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Hybrid. The configuration foundation and the daemon's session-only behavior come first, as one vertical slice proven by an in-process daemon test. Then setup and Settings saves, then the dashboard screens.
**Selection Reason**: Every surface reads `Config`. The riskiest premise is that a session-only daemon runs clean and the session answers its decisions. That slice can be proven before any UI work.

### Technical Dependencies and Implementation Order

1. **Config: `Way`, `OwnerConfig`, optional `slack`, `from_text`, `check_shape`, `chooses`, `chosen_slack`**
   - Technical Reason: every other change reads it.
   - Prerequisites / Dependent Elements: none / all below.
2. **Daemon and CLI: `connection_inputs`, optional `Services.channel` and its call sites, prerequisites, `not-due`, `Overview.ways` (`of_repo`), the session gate and texts**
   - Technical Reason: proves AC-099 and the session-only path end to end (Early Verification Point).
   - Prerequisites / Dependent Elements: 1 / dashboard reads `Overview.ways` and `NotDue`.
3. **Server and Slack check: `SetupRequest`, `SetupState.ways`, `SettingsSection::Ways`, `SlackRefusal`, regenerated types**
   - Technical Reason: the dashboard's contracts.
   - Prerequisites / Dependent Elements: 1 / 4.
4. **Dashboard: CheckGroup and SettingRow extensions, WaysChoice, Connect, WaysRow and the Connections rows, `lib/ways.ts` and the lines that use it, ErrorsNow and EventLine, vocabulary, Shell version**
   - Technical Reason: the UI Spec screens.
   - Prerequisites / Dependent Elements: 2, 3.
5. **Documents: `docs/GUIDE.md` (Connect, Answering from your coding agent session, Configuration)**. The dependent design documents were updated with this design (Prerequisite Documents); an implementation that departs from them updates them too
   - Technical Reason: these documents must state what the code does.
   - Prerequisites / Dependent Elements: 1 to 4.

### Migration Strategy

No file is rewritten on upgrade. `Config::from_text` reads a file without `[owner]` with the ways it meant before. The first Settings save writes `[owner] ways` and drops `[owner_session]`. Credentials are unchanged. A downgrade after such a save would refuse the file (unknown `[owner]`). That follows from `deny_unknown_fields`, as any added key does, and is not mitigated.

## Security Considerations

- **Authentication & Authorization**: Who may approve is unchanged. Slack approvals check `chosen_slack()`'s owners. MCP approvals count only while the session is chosen, and only the owner, through the dashboard, chooses it (owner-decisions PRD Security note; ADR-0009). The gate is re-read per request, so removing the session takes effect at the next call, as it does today.
- **Input Validation**: `ways` is a closed enum and serde refuses other values. Slack details are validated by `check_shape` and the live check only when used.
- **Sensitive Data Handling**: Kept Slack tokens stay in the credentials file, are still added to the daemon's mask set (`services_for` secrets), and are never shown beyond "Saved, ending in" as today.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Slack API | Yes (existing stub channel / `SetupChecks` stub) | External I/O; the existing test adapters |
| Tracker, GitHub | Yes (existing stubs) | External I/O |
| Config, daemon tick, overview, session records | No | The behavior under test |
| `ovenspring mcp` process | No (spawned binary, existing harness) | Proves the gate at the owner's boundary |

### Data Layer Testing Strategy

- **Schema dependencies**: `.ovenspring/config.toml` (`crates/core/src/config.rs`), credentials (`crates/store/src/credentials.rs`), `events.jsonl` error-notice lines (`crates/daemon/src/events.rs`).
- **Test data approach**: TOML fixtures in config.rs tests (existing `MINIMAL`, plus a legacy file with `[owner_session] mcp = true` and a session-only file). The in-process daemon harness in `crates/cli/tests/support/mod.rs`.
- **Mock limitations acknowledged**: a live Slack workspace is not exercised. Slack-chosen behavior is proven through the existing stub channel, as today.

### Integration Verification Points

- Session-only daemon: no Slack prerequisite, no `channel-error`, decision `Unsent`, approved through MCP, and the issue continues (`crates/cli/tests/owner_session_int.rs`, in-process with `[owner] ways = ["session"]` and `Services.channel: None`).
- Slack removed from a running daemon with saved Slack state: start with Slack chosen and the existing stub channel, a conversation holding an undelivered turn, and a sprint review decision with a message; then reload a configuration with `ways = ["session"]` and replace the services as `refresh` builds them (`None`); run several passes and open the agreements pull request. The stub records no call, `events.jsonl` has no `channel-error`, and the turn is still saved undelivered (in-process daemon test, `crates/cli/tests/`). The `None` the services hold is proven by the `daemon_cmd` unit test on `connection_inputs`/`services_for`, which also builds the services for `ways = ["session"]` with `PendingConnections { slack: true, .. }` and previous `ActiveServices` holding a stub channel (an interrupted Slack save followed by a Ways save removing Slack) and asserts `Services.channel` is `None` (finding I001).
- Agreements pull request through the session: a sprint in `ApplyingAgreements` with `merge.by = owner` and a recorded `agreements_url`, `ways = ["session"]`; `waiting` lists the "Working agreements and knowledge" entry with that link and the merge text, the status line reads "Oven Spring: 1 request waits for you", and `remind_owner` posts nothing for it (`crates/daemon/src/session.rs` unit test on `requests`; `owner_session_int.rs`).
- Session not chosen: refusal and an empty status line (existing tests at `owner_session_int.rs:439,1958`, rewritten to the new key, plus one legacy-file case).
- Both chosen: Slack presses and replies work as before (existing `owner_session_int.rs:2118`).
- Setup save without Slack: config and credentials as specified, Slack check not called (`crates/server/src/setup.rs` tests); the Playwright setup e2e request body.
- Settings ways save, server: remove Slack keeps `[slack]`/tokens/`[notices]`; add Slack runs the check and holds pending; a check stub refusing with `part: AppToken` gives `{"app_token": <why>}` and saves nothing (`crates/server/src/settings.rs` tests). Each `check_setup` step's part (`crates/integrations/src/channel/slack.rs` tests on the existing transport stub).
- Settings ways save, page (production entry point): extend the Connections flow in `dashboard/e2e/events.fixture.e2e.test.ts` (whose row-order assertion becomes the new rows). From `/settings/connections`, Change "How you talk with the factory", uncheck Slack, check the session, Save: the sent request is `PUT /settings/ways` with `{"ways": ["session"], "slack": null}`; the fixture's `saveSettings` keeps the saved ways in the settings it answers, as it does for notices; the page then shows the session summary line, no Slack row, and the Error notices row with its session texts (`docs/design/session-errors-and-pause-design.md`). Refusal: with the fixture refusing `ways` with `{"bot_token": "Slack refused the bot token (invalid_auth)."}`, adding Slack back with the kept connection and Check and save shows the reason under the bot token field, opened, with the draft kept.
- Error notices while Slack is not chosen: a start and a clear recorded with Error notices on and with it off carry `notice: "not-due"`, are never attempted, and a notice queued before the removal is settled `not-due`; all read `NotDue` (`crates/cli/tests/errors_int.rs`); EventLine shows no told line for `NotDue` (EventsView story).
- `Overview.ways`: `of_repo` on a repository whose file loads gives its ways; on one `Config::load` refuses gives `null` with `configError` set (`crates/daemon/src/overview.rs` tests). `lib/ways.ts` unit tests for `null`.
- Dashboard screens: UI Spec golden states 18 to 23 as Storybook stories with play assertions on the wording.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: With Slack alone chosen, every observable behavior and every line reads as today. With the session alone, the AC above hold. With both, Slack behaves as today and the session as today. Existing configuration files load with today's meaning.
- **Verification method**: Rust unit and in-process integration tests at the boundaries in Integration Verification Points. Storybook play tests and Playwright e2e for the screens. The existing Slack-path tests stay green unchanged, apart from test fixtures that construct `Config`.
- **Verification timing**: after step 2 (Early Verification Point), then per step.

### Early Verification Point

- **First verification target**: an in-process daemon with `[owner] ways = ["session"]` and no channel. A sprint proposal (or a held merge) is decided, read and approved through the spawned `ovenspring mcp`. Then the transition test above: Slack removed from a daemon that holds Slack threads.
- **Success criteria**: `prerequisites.json` names no Slack item. `events.jsonl` has no `channel-error` across ticks. The decision stays `Unsent` until approved, then the sprint or issue continues. In the transition, the stub channel records no call.
- **Failure response**: a Slack call on these paths cannot compile without handling `None`; if one is observed, the services were built with a channel while Slack was not chosen, so correct `connection_inputs`/`services_for`. If a wait does not reach the session, return to this design, because the premise that `merge_agreements` and `overview::waits` together carry every wait failed.

### Output Comparison

- **Comparison input**: the existing configuration fixtures (`MINIMAL` with `[slack]`, and the same with `[owner_session] mcp = true`) and the existing Slack-path integration tests.
- **Expected output fields**: the loaded `Config` other than the new `owner` (ways `{slack}` / `{slack, session}`). `config_of` output for a Slack setup request equals today's, plus `[owner] ways = ["slack"]`. Credentials written are identical.
- **Diff method**: field-by-field assertions in unit tests. The existing Slack integration tests pass unchanged.
- **Transformation pipeline coverage**: `setup::config_of`: trimmed Slack channel and owner → `SlackConfig` (unchanged when Slack is chosen). The default for the session is replaced by the request's `ways`. `Config::check` and the TOML write are covered by the setup save tests.

## Design Boundaries

- **Intentional limitations**: Talking with the lead, reminders and the preparation word stay in Slack, and so do Slack's error and pause messages. A session-only owner goes without them (owner's answers `GH-140-spec-109`, `GH-140-spec-112`; PRD Future / Out of Scope). Pausing, resuming, a pause with its cause, and the errors going on while notices are on reach a session-only owner in the session since GH-142 (`docs/design/session-errors-and-pause-design.md`). Slack's notices and their `not-due` rule below are unchanged. Messages already delivered to Slack keep their links on the dashboard after Slack is removed (UI Spec Decision status).
- **Existing extension points used**: `Channel`/`Unconnected` (the daemon's channel, now optional), `overview::waits` (read by the dashboard, the reminders and the session), `overview::merge_agreements` (read by the dashboard and the session), the settings section pattern (`settings::save`, `check_connection`, `save_pair`), `CheckGroup`/`RadioGroup` (`more`), `SettingRow` (`checks`).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A test builds services with a channel and a configuration without Slack, so it proves a state production never builds | Low | Low | Session-only test fixtures set `Services.channel: None`; the `daemon_cmd` unit test proves production builds `None` |
| Test fixtures that build `Config` literally (`crates/server/src/test_support.rs`, `crates/cli/tests/support/mod.rs`, `crates/daemon/src/lib.rs`, `crates/cli/src/daemon_cmd.rs`) diverge from the new fields | Low | Medium | The compiler flags each one; fixtures set `owner.ways = {slack}` to keep today's Slack-path behavior |

## References

- `docs/ui-spec/oven-spring-ui-spec.md` and `docs/ui-spec/assets/talk-with-the-factory/prototype.html`
- Owner's answers: `sources/answers/GH-140-spec-109.md`, `GH-140-spec-112.md`, `GH-140-prd-111.md`, `GH-140-prototype-113.md`, `-114.md`, `-115.md`
