# Errors and pauses in the owner's coding agent session Design Document

## Overview

An owner who works with Oven Spring only through their Claude Code or Codex session can now see there, in the status line they already registered, when an error is going on (while error notices are on) and when the factory is paused, with its cause. They can also pause and resume the factory there through two new MCP tools, `pause` and `resume`. Both tools go through the request files the session already uses and reach the same `Daemon::pause` / `Daemon::resume` that Slack's `!pause` / `!resume` call (GH-142).

## Background and Context

### Prerequisite Documents

- docs/prd/owner-decisions-in-slack-prd.md: AC-092 (nothing is shown or done through the session while it is not chosen), AC-094 (the status line, shown without asking), AC-102 (errors in the session while notices are on), AC-103 (a pause the factory makes itself, its cause, and that it can be resumed there, with notices on or off), AC-104 (pause and resume through MCP, with the same effect as `!pause` / `!resume`), and the Non-Functional row saying pausing and resuming through MCP carry no identity and need no form.
- docs/prd/factory-recovery-prd.md: AC-034 (pause and resume in each way chosen) and AC-037 (each way tells the cause and how to resume there, whether notices are on or off).
- docs/prd/events-and-error-notices-prd.md: AC-076 (the events page says what happened), AC-077 (the session shows an error while it lasts, with no start or clear message; the events page lists under Errors now each error going on), AC-078 (with notices off, the session shows no errors, but a pause is still told).
- docs/prd/install-and-set-up-prd.md: AC-099 (a session-only owner learns of errors and pauses, and pauses and resumes, in the session).
- docs/adr/ADR-0008-owner-session-status-line-and-mcp-server.md: the status line is the surface that shows things without being asked. Both CLIs show the same content. The Codex resource never returns an error. The session process only reads records and writes requests, and the daemon applies them.
- docs/adr/ADR-0007-daemon-owns-external-writes.md: the daemon is the only process that writes state and talks to Slack.
- docs/design/owner-session-mcp-design.md: the session server, the status-line command, the request/result files and the `open` gate. This design changes its status-line contract, its tool list and its request body. Its passages on these (the AC "Turning it on" and status-line rows, Data Flow, Main Components, the applying step, Addition 4, and the Data Contracts for the request file, `tools/list`, the status resource and `ovenspring status-line`) are updated to point here.
- docs/design/events-and-error-notices-design.md: `Errors` derived from `events.jsonl`, and the Errors now set. Its Connections row disposition is updated: visibility and texts by way follow this design, and its prototype wording governs the Slack-only row.
- docs/design/talk-with-the-factory-design.md: `Config::chooses(Way)`, and the ways on Overview and SetupState that the dashboard reads. Its Connections row visibility, its ways-save verification and its Intentional limitations are updated to point here for the Error notices row and for what a session-only owner gets.
- docs/design/distribution-design.md: its `ovenspring status-line` command row is updated to point to Status content.

### External Resources Used

N/A. The only external contracts are the Claude Code `statusLine` command and the Codex status-line provider, both recorded in ADR-0008. This change keeps their shapes: the command's printed output, and one `application/json` text content holding a JSON string or `null`. What each CLI does with the text's rows and width is under Assumed Behaviors.

### Requirement Convergence

- **Outcome**: N/A, covered by the PRDs above (owner-decisions-in-slack-prd.md, "Tell errors and pauses, and pause and resume the factory, in the owner's coding agent session").
- **Non-Goals**: N/A, covered by those PRDs' Future / Out of Scope sections: talking with the lead about any subject, and reminders in a request's thread, stay in Slack.
- **Left open by the owner**: None. The owner's answers settle the three open points. A self-pause is shown with notices on or off: "Yes, always, as Slack does today. There is no reason for the session to differ from Slack here." (GH-142-spec-119). The session shows any pause, including one the owner made in Slack or in the session, until the factory resumes: "Show any pause." (GH-142-spec-121). The status line prints the same rows in every CLI layout, and a layout that shows fewer rows gets no arrangement of its own: "Print the same lines whatever the layout. What Codex's one-line layout cuts is Codex's behavior, so it needs no arrangement of its own." (GH-142-spec-122).

### Standards and Assumptions

#### Applicable Standards
- [x] The session process reads records and writes requests; only the daemon applies them `[explicit]` - Source: ADR-0008 Architecture Impact 1; `crates/daemon/src/session.rs` module doc
- [x] The status resource answers every read with valid JSON, never with an error `[explicit]` - Source: ADR-0008 Decision; `crates/cli/src/session_cmd.rs` `read_resource`
- [x] `ovenspring mcp` refuses to start inside a factory launch `[explicit]` - Source: `crates/cli/src/session_cmd.rs` `mcp`; `crates/agents/src/mcp.rs`
- [x] A response from the session is recorded with `via: "mcp"` and one from Slack with `user` `[implicit]` - Evidence: `crates/daemon/src/owner.rs` `ByFields` - Confirmed: Yes
- [x] The dashboard takes its words for each way from `dashboard/src/lib/ways.ts` `[explicit]` - Source: the file's header comment

#### Assumed Behaviors
- [x] Session requests are applied before the tick's halt check, so `resume` works while the factory is paused - Evidence: `crates/daemon/src/lib.rs` `tick_with_config_reload` (`take_session_responses` runs before `if self.halt_file().exists()`) - Design effect: none needed - Confirmed: Yes
- [x] `take_session_responses` runs before `announce_pause` in the same tick, so a pause from the session marks `pause_announced` before M-08 could post, as `!pause` does - Evidence: same function, call order - Confirmed: Yes
- [x] `records::pause_reason(&Store)` is public and needs no daemon state - Evidence: `crates/daemon/src/records.rs`; `overview` already calls it from the server - Confirmed: Yes
- [x] The daemon holds the errors going on in memory (`Live.state`, rebuilt by `recover_errors` at start and advanced by every error line it appends), so it can write them each tick without reading `events.jsonl` - Evidence: `crates/daemon/src/errors.rs` `Live`, `recover_errors`, `record_error_line`; `crates/daemon/src/lib.rs` `pause` - Design effect: the session reads a small record the daemon writes instead of replaying `events.jsonl` (Selected Design 3) - Confirmed: Yes
- [x] Claude Code shows each printed line as its own row, and cuts a line with `…` unless it is at least 4 columns narrower than the terminal, so a 100-column terminal shows 96 columns - Evidence: code.claude.com/docs/en/statusline ("Multiple lines", "Size output to the terminal") - Design effect: the status text is at most two rows of at most 96 characters (Selected Design 2) - Confirmed: Yes
- [x] Codex renders a `\n` in the resource's string as a new row, gives the status line its measured height capped at 2 rows by default (2 to 4 with a separate status line), and clips a row wider than its area with `…`. In the non-separated footer, a reserved hint row (Plan mode) is subtracted from that cap, so only row 1 shows there - Evidence: openai/codex rust-v0.173.0 `codex-rs/tui/src/ui_tree/render/text.rs` (`InlineText::push_leaf`), `codex-rs/tui/src/bottom_pane/chat_composer/composer_layout.rs` (`FooterLayout::new`, `allocate`, `status_budget`, https://github.com/openai/codex/blob/rust-v0.173.0/codex-rs/tui/src/bottom_pane/chat_composer/composer_layout.rs#L28-L54), `codex-rs/tui/src/ui_tree/render.rs` (`layout`), `status_surface_tests.rs` `status_rows_respect_host_budget_and_yield_to_the_draft` (https://github.com/openai/codex/blob/rust-v0.173.0/codex-rs/tui/src/bottom_pane/chat_composer/status_surface_tests.rs#L225-L273) - Design effect: the status text is the same two rows in every layout. In Codex's one-row layout the reason row is not shown, and that is Codex's behavior, which gets no arrangement of its own (the owner, GH-142-spec-122; review finding I003) - Confirmed: Yes
- [x] Pause reasons are masked before they reach the halt file - Evidence: `Daemon::pause` (`download::mask`) - Design effect: the session shows the halt file's text as it is - Confirmed: Yes

#### Quality Assurance Mechanisms
- [ ] cargo fmt, gitleaks, biome — Enforces: formatting, no secrets — Config: `lefthook.yml` (pre-commit) — Covers: changed Rust and dashboard files — Status: `adopted`
- [ ] cargo clippy `-D warnings`, cargo test --workspace — Enforces: lints, unit and integration tests (including the spawned `ovenspring mcp`) — Config: `lefthook.yml` (pre-push), `.github/workflows/ci.yml` — Covers: `crates/daemon`, `crates/cli` — Status: `adopted`
- [ ] dashboard `pnpm run check:all` — Enforces: lint, types, knip, Storybook play tests, vocabulary unit tests — Config: `dashboard/package.json` — Covers: `FactoryStatus`, `RunView`, `lib/vocabulary.ts` — Status: `adopted`
- [ ] Lint-suppression hook — Enforces: flags suppressions — Config: `.agents/hooks/lint-suppression.sh` — Covers: project-wide — Status: `adopted`
- [ ] ts-rs type generation — Status: `noted (no Rust type the dashboard reads changes)`

### Problem to Solve

An owner who works only in their coding agent session cannot tell there that an error is going on or that the factory paused itself, and cannot pause or resume the factory without Slack (GH-142).

### Current Challenges

- `session::status_line(waits)` takes only the count of waits; the status line is blank when nothing waits.
- The MCP server has three tools, all tied to a decision. `SessionRequest` requires a `decision`.
- The pause and resume of an owner are reachable only from `owner.rs` `on_command` (Slack).
- The dashboard and the guide say resuming is Slack's: a session-only owner sees no way to resume.

### Requirements

#### Functional Requirements

- The status line (the Claude Code command and the Codex resource, with the same content) shows any pause, with its cause and that it can be resumed from the session. It does this with notices on or off, whoever paused the factory (AC-103; GH-142-spec-121).
- The status line shows each error going on (the Errors now set) while error notices are on, and none while they are off (AC-102, AC-078).
- Both appear even when nothing waits on the owner, and disappear once the error clears or the factory resumes.
- The `pause` (with an optional reason) and `resume` tools have the same effect as `!pause [reason]` and `!resume` (AC-104).
- While the session is not chosen, none of this is shown or done (AC-092).

#### Non-Functional Requirements

- **Freshness**: the status line is as fresh as the CLI re-runs it: Claude Code's `refreshInterval`, Codex's one-second read. A pause or resume returns once the daemon's next tick applies it. Source: ADR-0008 (the level selected there); nothing in the PRDs sets a higher one.
- **Time per status read**: a `resources/read` of the status resource answers within Codex's one-second read deadline (owner-session-mcp-design.md, Status line AC; Codex `statusline_reader.rs`, which stops polling on a timeout). The reads this design adds take the same time however long the factory has run: the halt file, and `errors-now.json`, which holds at most one name per `ErrorKey`. A status read never reads `events.jsonl`, which grows without rotation (events-and-error-notices-design.md, Risks and Mitigation). The other reads (the repository, the config and the waits) are today's path, which owner-session-mcp-design.md sets and this design leaves unchanged.
- **Shape of the status text**: at most two rows, each at most 96 characters, with no control characters. Within a row, a part's fixed words come before its free text (error names, the pause reason). A 100-column terminal therefore shows, in Claude Code and in Codex's default layout, that the factory is paused and can be resumed there, the number of waits and errors, and the start of the cause. Claude Code shows 96 columns of a 100-column terminal; Codex shows 2 rows by default and rejects more than 16 KiB of text (Assumed Behaviors; `codex-rs/tui/src/ui_tree.rs` `MAX_TEXT_BYTES`). A Codex layout that shows only row 1 shows what row 1 holds; the text is the same in every layout (GH-142-spec-122).
- **No identity for pause/resume through MCP**, and no form. Source: owner-decisions-in-slack-prd.md Non-Functional.

## Acceptance Criteria (AC) - EARS Format

### Errors in the session (AC-102, AC-078)

- [ ] **While** the session is chosen, error notices are on, and the daemon's errors going on (the same set as Errors now) hold an error, `ovenspring status-line` shall print a first row that contains `1 error going on: <name>` (or `<n> errors going on: <name>, <name>`, in `ErrorKey` order), and the status resource shall return the same text as a JSON string. This holds even when nothing waits.
- [ ] **When** that error clears, the status read after the daemon's next tick shall no longer contain the error part. With nothing else to show, the output is an empty line and `null`.
- [ ] **If** error notices are off, **then** the status line shall contain no error part while errors are going on.

### Pauses in the session (AC-103; GH-142-spec-121)

- [ ] **While** the session is chosen and the factory is paused (the halt file exists), whatever paused it (an agent CLI's failure, a pass-owned operation failing twice, `!pause`, or the session's `pause`), and whether error notices are on or off, the status line's first row shall begin `Oven Spring: paused (resume it here)`. Unless the reason is the owner's default `paused by the owner`, a second row shall say `Paused because <reason>`.
- [ ] **When** the factory resumes, the next status read shall contain no pause part.

### Every part within what the CLI shows (AC-094, AC-102, AC-103; ADR-0008)

- [ ] **While** the factory is paused by an agent CLI's failure, its error is going on with notices on, and 2 requests wait, the status line and the resource shall hold exactly two rows: `Oven Spring: paused (resume it here) · 2 requests wait for you · 1 error going on: Claude Code stops with an error` cut to 96 characters, then `Paused because <reason>`. Within the first 96 columns of its row, each of these shall appear in full: `paused (resume it here)`, `2 requests wait for you`, `1 error going on`, and for the representative reason `the agent on GH-1 (design) stopped with an error: usage limit reached`, the whole reason.
- [ ] **If** the reason holds line breaks and runs past what fits, **then** in `<reason>` every control character, line breaks included, becomes a space, runs of whitespace become one space, and a row longer than 96 characters keeps its first 95 and ends with `…`. The text holds no more than two rows. The full reason stays on the dashboard's Now.
- [ ] **If** one source of the status cannot be read (the halt file, `errors-now.json`, or the records the waits come from), **then** the status shall still show the parts whose sources were read, and be empty / `null` only when no part is left. For example, with the halt file present and `errors-now.json` unreadable, it still shows the pause.
- [ ] **While** an error is going on with notices on, the status line shall show it even when `events.jsonl` cannot be read, because a status read does not read `events.jsonl`.

### Pausing and resuming from the session (AC-104)

- [ ] **When** the owner calls `pause` (with `reason` or without), the daemon's next tick shall write the halt file with the masked reason (`paused by the owner` when none is given or it is blank) and append `{"event":"paused","reason":…,"via":"mcp"}`. It shall start no new launch while paused and post no M-08 in Slack. The call shall return `Paused. Agents already at work finish their step; nothing new starts until you resume.`
- [ ] **When** the owner calls `resume`, the daemon's next tick shall remove the halt file and append `{"event":"resumed","via":"mcp"}` when it was paused. The factory shall start launches again. The call shall return `Resumed.` This holds whether the factory paused itself, or the owner paused it from Slack or from the session.
- [ ] **While** Slack is chosen too, `!pause` and `!resume` shall keep their effect, their Slack replies and the lines they record today (`paused` with `user`, `resumed` with no owner field).
- [ ] The tool list shall advertise an input schema whose `type` is `object` for every tool, `resume`'s included.

### Not chosen (AC-092)

- [ ] **While** the session is not chosen, `pause` and `resume` shall return the `session::OFF` refusal and change nothing, and the status line shall be empty / `null` even while the factory is paused or an error is going on. A `pause` or `resume` request that reaches the daemon after the setting was turned off shall be answered with `session::OFF` and change nothing.

### Dashboard and events page (AC-034, AC-037, AC-076)

- [ ] **While** the factory is paused, Now shall say `Nothing new starts until you resume.` when any way is chosen. It shall show the Slack resume line while Slack is chosen and `Resume it from your coding agent session` while the session is chosen; both when both are chosen.
- [ ] **When** the lead's agent fails during setup, the Run step shall name each chosen way to resume, as above.
- [ ] The events page shall read a `paused` line with `via: "mcp"` as a pause from the coding agent session, and a `resumed` line with `via: "mcp"` as a resume from it. It shall never say "in Slack" for them.

### Error notices in Settings (AC-078, AC-102)

- [ ] **While** any way is chosen, Settings › Connections shall show the Error notices row after Slack's place and before Who the factory answers, so a session-only owner turns notices on or off there. Its what-line and its radio hints name what notices do in each chosen way, as Main Components › Error notices row gives them; with only Slack chosen they are today's texts.
- [ ] **When** a session-only owner changes Error notices and saves, the page shall send `PUT /settings/notices` with the chosen `errors`, and the row shall read the saved value.

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | crates/daemon/src/session.rs | `status_line`, `SessionRequest`, `apply_session_request` |
| Existing | crates/cli/src/session_cmd.rs | `status_text`, `tools`, `call_tool`, `respond` |
| Existing | crates/daemon/src/lib.rs | `Daemon::pause`, `Daemon::resume` |
| Existing | crates/daemon/src/owner.rs | `on_command`, `By` / `ByFields`, `pause_text` (unchanged) |
| Existing | crates/daemon/src/errors.rs | `ErrorKey`, `started_text` |
| Existing | crates/daemon/src/stops.rs | `pause(…, None)` (signature follows) |
| Existing | dashboard/src/components/FactoryStatus/FactoryStatus.tsx, dashboard/src/app/setup/RunView.tsx, dashboard/src/lib/ways.ts, dashboard/src/lib/vocabulary.ts | Words for the pause, resuming, and pause/resume lines |
| Existing | docs/GUIDE.md | Lines 96, 145, 158, 185-186, 279 |
| Existing | crates/cli/tests/owner_session_int.rs | Spawned-binary tests |

### Integration Points (Include even for new implementations)
- **Integration Target**: the daemon's tick (`take_session_responses`). **Invocation Method**: a request file under the isolated `session/requests`, as `respond` uses today.
- **Integration Target**: Claude Code `statusLine` / Codex status resource. **Invocation Method**: unchanged: `ovenspring status-line` and `resources/read ui://ovenspring/status`.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| crates/daemon/src/owner.rs:on_command | Today's `!pause` / `!resume`: default reason, `pause_announced`, reply |
| crates/daemon/src/owner.rs:announce_pause | M-08 posts only when `!pause_announced` |
| crates/daemon/src/lib.rs:pause/resume | Halt file and `paused` / `resumed` lines |
| crates/daemon/src/errors.rs:Errors::read/open, notice_of/started_text | Errors now; the names Slack uses for each error |
| crates/daemon/src/events.rs:errors_now | The page's Errors now = `Errors::open()` |
| crates/daemon/src/session.rs:take_session_responses/apply_session_request | Request transport, OFF re-check |
| dashboard/src/lib/vocabulary.ts:paused, SENTENCE.resumed | Today's events-page wording assumes Slack |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| dashboard/src/components/FactoryStatus/FactoryStatus.tsx:said | Dashboard Now paused wording for a session-only owner | transform | The session can now resume, so Now names each chosen way to resume: Slack's line kept as is with a channel, and with a direct message "Resume with `!resume` in your direct message with <bot name>" (`docs/design/slack-direct-message-design.md`, Owner-facing words; UI Spec FactoryStatus Paused), plus `Resume it from your coding agent session` while the session is chosen. The story `PausedWithTheSessionOnly` asserts the session line and still no `!resume`. | dashboard/src/components/FactoryStatus/FactoryStatus.tsx:229-245; dashboard/src/app/now/NowView.stories.tsx:381-391 |
| dashboard/src/app/setup/RunView.tsx:Stopped + crates/server/src/setup.rs:run_state | Setup Run step paused wording | transform | `Stopped` takes the ways (already passed to `RunView`) instead of `mention \| null` alone, and names each chosen way to resume, Slack's by its saved place as Now does (`SetupState.slack_place`; `docs/design/slack-direct-message-design.md`, Owner-facing words). `SetupRun` is unchanged. The guide line 96 names both ways. | dashboard/src/app/setup/RunView.tsx:137-147; crates/server/src/setup.rs:260-263,332-345; dashboard/src/app/setup/RunView.stories.tsx:150-162 |
| crates/daemon/src/owner.rs:pause_text | M-08 resume instruction | preserve | AC-037 "in each way they chose": Slack's M-08 tells how to resume in Slack, and the session's status line tells it in the session. The M-08 text and the CLI-error start notice are unchanged with a channel; with a direct message, both M-08 writers (`pause_text` and the CLI-error start notice) say "send me `!resume`" in place of "mention me with `!resume`" (`docs/design/slack-direct-message-design.md`, Owner-facing words; UI Spec M-08). | crates/daemon/src/owner.rs:1508-1513; crates/daemon/src/errors.rs:816-826 |
| crates/daemon/src/session.rs:status_line | Status line content contract (shared by Claude Code command and Codex resource) | transform | Input becomes `StatusParts { paused, errors, waits }`, each part read on its own so one unreadable source hides only its part. The output is at most two rows, or none when there is nothing to show, so both renderings and the never-error resource are kept. A status with only waits is unchanged (`Oven Spring: 1 request waits for you`). | crates/daemon/src/session.rs:status_line; crates/cli/tests/owner_session_int.rs:128-186; docs/GUIDE.md:185 |
| crates/cli/src/session_cmd.rs:tools | MCP tool list | transform | Adds `pause` and `resume` after `respond`. `waiting` keeps its name, output and statusline `_meta`, so the Codex registration `tool = "waiting"` stays valid. The tool-list test lists five tools. | crates/cli/src/session_cmd.rs:tools; crates/cli/tests/owner_session_int.rs:150-152 |
| crates/daemon/src/owner.rs:on_command + crates/daemon/src/lib.rs:pause/resume | Owner-pause vs self-pause distinction | transform | The session shows any pause (GH-142-spec-121), so the status line reads only the halt file. Who paused is recorded only for the events page (AC-076): `pause` and `resume` take an `Option<&By>` stored through `ByFields`. Slack passes what it records today (`Some(By::Slack(user))` to `pause`, `None` to `resume`), so its lines are unchanged; the session passes `Some(&By::Mcp)` (`via: "mcp"`). | crates/daemon/src/lib.rs:1156-1172; crates/daemon/src/owner.rs:1398-1420,1475-1505 |
| crates/daemon/src/errors.rs:Errors::open | Which errors the session shows | preserve | Every key in `Errors::open()`, CLI errors included, the same set as Errors now. A CLI error that paused the factory therefore shows both the pause and, while notices are on, the error. | crates/daemon/src/events.rs:601-618; docs/prd/owner-decisions-in-slack-prd.md AC-102 |
| crates/daemon/src/session.rs:OFF / apply_session_request | Session-not-chosen refusal | preserve | `open` (MCP side) and the daemon's fresh `Config::read` check run before every request kind, `pause` and `resume` included. | crates/daemon/src/session.rs:21,333-336; crates/cli/src/session_cmd.rs:open |
| dashboard/src/app/settings/sections.tsx:ErrorNoticesRow, Connections | Error notices control for a session-only owner (AC-078) | transform | The setting now also governs what the session shows, so the row shows whichever way is chosen, not only while Slack is. Its texts name each chosen way; with only Slack chosen they are unchanged, so the owner's GH-9 words stay as written. The saved value and its `PUT /settings/notices` are unchanged. The tests that expected the row to go are changed to expect it: the `ConnectionsSessionOnly` story and the ways e2e "removes Slack" test; the UI Spec statements that tie the row to Slack are updated | dashboard/src/app/settings/sections.tsx:493-535,745-755; dashboard/src/app/settings/SettingsView.stories.tsx:728-746; dashboard/e2e/ways.fixture.e2e.test.ts:86-115; docs/ui-spec/oven-spring-ui-spec.md:387,455,464,529 |
| docs/GUIDE.md | Owner guide statements that become false | transform | :96 and :279 name both ways to resume; :145 says Paused messages come in Slack and the session's status line shows the pause; :158 adds the session's `resume` tool; :185 describes the parts of the status line; :186 adds `pause` / `resume`. | docs/GUIDE.md:96,145,158,175,185-186,279 |

## Design

### Change Impact Map

```yaml
Change Target: the owner's session (status line, MCP tools) and the owner's pause/resume
Direct Impact:
  - crates/daemon/src/session.rs: StatusParts, status_line(StatusParts), status(store, config), SessionRequest enum, apply_session_request
  - crates/cli/src/session_cmd.rs: status_text calls session::status; tools pause/resume; shared submit-and-wait
  - crates/daemon/src/owner.rs: pause_for_owner / resume_for_owner; on_command uses them; OWNER_PAUSE const
  - crates/daemon/src/lib.rs: pause(reason, Option<&By>), resume(Option<&By>)
  - crates/daemon/src/stops.rs, lib.rs CLI-failure path: pause(…, None) unchanged in meaning
  - crates/daemon/src/errors.rs: ErrorKey::name(tracker); started_text takes its name from it; Daemon::write_errors_now (errors-now.json)
  - crates/daemon/src/lib.rs tick_with_config_reload: write_errors_now before the halt check
  - dashboard: FactoryStatus, RunView, ways.ts (sessionChosen), vocabulary.ts (paused/resumed via mcp), settings/sections.tsx (ErrorNoticesRow shown for every choice, its texts per way)
  - docs/GUIDE.md, docs/design/owner-session-mcp-design.md (status-line, tool-list and request-body statements), docs/design/distribution-design.md (`status-line` row), docs/design/talk-with-the-factory-design.md and docs/design/events-and-error-notices-design.md (Error notices row visibility; session-only limitations), docs/ui-spec/oven-spring-ui-spec.md (ErrorNoticesRow and Connections visibility, the Events "Notices off" condition's reason)
Indirect Impact:
  - events.jsonl: paused/resumed lines from the session carry `via: "mcp"`; lines from Slack and from the factory are unchanged
  - session request files: tagged by `kind`
  - a new record `errors-now.json` in the state directory, written by the daemon each tick
No Ripple Effect:
  - Slack M-08 text, `!pause`/`!resume` replies, error notices queue and delivery, Errors::apply, overview::status, waiting/read_request/respond behavior, the halt check
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `session::status_line(waits: usize) -> Option<String>` | `session::status_line(&StatusParts) -> Option<String>` plus `session::status(store, config) -> Option<String>` | Yes | Waits-only output identical |
| (none) | `errors-now.json`: the names of the errors going on, written by the daemon | No | New record; absent reads as no errors |
| `SessionRequest { decision, response, text }` | `enum SessionRequest { Respond { decision, response, text }, Pause { reason }, Resume }`, `#[serde(tag = "kind", rename_all = "lowercase")]` | Yes | Request files live seconds; a file in the old shape reads as `Corrupt` and is answered `UNREADABLE` by the existing path |
| `Daemon::pause(reason, owner: Option<&str>)` | `Daemon::pause(reason, by: Option<&By>)` | Yes | Call sites: CLI failure and stops.rs pass `None`; owner pauses pass `Some` |
| `Daemon::resume()` | `Daemon::resume(by: Option<&By>)` | Yes | Callers: `resume_for_owner` (Slack `None`, the session `Some(&By::Mcp)`), resilience_int.rs test (`None`); the line without `by` is today's |
| MCP tools `waiting`, `read_request`, `respond` | + `pause`, `resume` | No | Additive |

### Architecture Overview

Nothing moves between processes. The status line is still built in the session process from records only. Pause and resume still happen only in the daemon. The session reaches them through the existing request/result files.

### Data Flow

```
status read (Claude Code command / Codex resource)
  session_cmd::status_text(repo)
    open(repo)                       -- lock held, session chosen, else blank
    session::status(store, config)           -- each read on its own; a failed read leaves its part out
      paused = records::pause_reason(store).ok().flatten()
      errors = config.notices.errors ? store.read_record::<Vec<String>>("errors-now.json").ok().flatten().unwrap_or_default() : []
      waits  = session::requests(store, config).map(len).unwrap_or(0)
      status_line(&StatusParts{paused, errors, waits})
  → stdout rows | JSON string (rows joined by "\n") or null

daemon tick (before the halt check, so it runs while paused)
  write_errors_now: errors.state.open() keys → ErrorKey::name(occurrence tracker | config.tracker.kind) → errors-now.json

pause / resume tool
  session_cmd: open(repo) → submit(SessionRequest::Pause{reason} | Resume) → poll result
  daemon tick: take_session_responses → apply_session_request
    Config::read: session not chosen → OFF
    Pause  → pause_for_owner(reason, &By::Mcp) → pause(reason, Some(&By::Mcp)); pause_announced = true
    Resume → resume_for_owner(Some(&By::Mcp)) → resume(Some(&By::Mcp)); pause_announced = false
  → SessionResult{settled: true, text}
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Status content | `session_cmd::status_text` | `status_line(requests.len())`, blank on any read error | `session::status(store, config)`, a failed source leaving only its part out | Direct call | Spawned `status-line` / `resources/read` tests |
| Owner pause/resume | `owner.rs:on_command` | Inline `pause`/`resume` + `pause_announced` | `pause_for_owner` / `resume_for_owner` | Direct call | Existing Slack command tests keep passing |
| Session request apply | `session.rs:apply_session_request` | Decision responses only | `match` on `SessionRequest` | Enum | Spawned `pause`/`resume` → tick tests |

### Main Components

#### `session::status` / `status_line` (crates/daemon/src/session.rs)

- **Responsibility**: the one status content for both CLIs.
- **Interface**: `pub struct StatusParts { pub paused: Option<String>, pub errors: Vec<String>, pub waits: usize }`; `pub fn status_line(parts: &StatusParts) -> Option<String>` (pure: the rows, the order, the separators, the reason made one line, and each row bounded); `pub fn status(store: &Store, config: &Config) -> Option<String>` (reads each part on its own; a read that fails leaves its part out, as Selected Design 4 says). `status_text` becomes `open(repo)` then `Ok(session::status(&store, &config))`. The `status-line` command prints the rows each on its own line; the resource returns them joined by `\n` as one JSON string.
- **Rows as shown**: `const ROW_CHARS: usize = 96`, the columns Claude Code shows of a 100-column terminal. In the reason, every `char::is_control` becomes a space, whitespace runs become one space, and the ends are trimmed. A row over 96 characters keeps its first 95 and ends with `…`. Counting is by `char`, so a cut never splits a character.
- **Dependencies**: `records::pause_reason`, `Store::read_record` (`errors-now.json`), `requests`.

#### Owner pause/resume (crates/daemon/src/owner.rs)

- **Responsibility**: what an owner's pause or resume does, wherever it comes from: the default reason, the record of who did it, and keeping M-08 for self-pauses only.
- **Interface**: `pub(crate) const OWNER_PAUSE: &str = "paused by the owner"`; `pub(crate) fn pause_for_owner(&mut self, reason: Option<&str>, by: &By) -> Result<(), DaemonError>` (a blank or absent reason becomes `OWNER_PAUSE`; sets `pause_announced = true`); `pub(crate) fn resume_for_owner(&mut self, by: Option<&By>) -> Result<(), DaemonError>` (sets `pause_announced = false`). `on_command` passes the trimmed args (empty → `None`) and `By::Slack(user)` to `pause_for_owner`, and `None` to `resume_for_owner`, so Slack's lines stay as today; the session passes `&By::Mcp` and `Some(&By::Mcp)`. Its later `pause_announced = halt exists` line stays for `!dashboard`.

#### Session tools (crates/cli/src/session_cmd.rs)

- **Responsibility**: `pause` and `resume` through the existing gate and transport.
- **Interface**: `pause` with input schema `{"type":"object","properties":{"reason":{"type":"string"}}}` and description "Pause the factory, as `!pause` in Slack does: agents already at work finish their step and nothing new starts until you resume. `reason` is optional. Returns once the factory is paused."; `resume` with input schema `{"type":"object","properties":{}}` (as `waiting` advertises today; the call itself takes no arguments) and description "Resume the factory, however it was paused. Returns once it has resumed." Both: `open()` → `session::submit` → wait for the result. The result-wait loop of `respond` becomes one `async fn wait_for(store, name)` shared by the three tools.

#### Error notices row (dashboard/src/app/settings/sections.tsx)

- **Responsibility**: the owner's one switch for error notices, whichever way they chose (AC-078).
- **Interface**: `Connections` renders `ErrorNoticesRow` for every choice, in the same place (after Slack's row, before Who the factory answers). The row takes `config.owner.ways` and builds its texts from the chosen ways, Slack's sentence first:

| Text | Slack chosen | Session chosen |
|------|--------------|----------------|
| what-line | `A message in Slack when an error starts and when it clears.` | `Your coding agent session shows each error while it lasts.` |
| On hint | `One message when an error starts and one when it clears, however often it repeats in between.` | `Your coding agent session shows each error while it lasts.` |
| Off hint | `No messages about errors.` | `Your coding agent session shows no errors.` |

  With both chosen, each text is the Slack sentence, a space, then the session sentence. The Off hint then ends with ` The Events page still shows every error.` in every choice. With only Slack chosen every text is today's, the owner's GH-9 words as written. The summary, the radios, Save and `save('notices', { errors })` are unchanged.

#### `ErrorKey::name` (crates/daemon/src/errors.rs)

- **Responsibility**: the owner-facing name of each error, shared by the Slack start notice and the session.
- **Interface**: `pub fn name(self, tracker: &str) -> String`, an exhaustive match: GitHub `can't reach GitHub`; tracker unreachable `can't reach <tracker>`; refused `<tracker> refuses the connection`; filter `the issue filter fails`; `Cli*` `<Cli::name()> stops with an error`. `started_text` takes its `name` from it, so the Slack text is unchanged. The tracker comes from the occurrence's `tracker`, else `config.tracker.kind` (the rule `notice_of` uses).

#### `Daemon::write_errors_now` (crates/daemon/src/errors.rs)

- **Responsibility**: give the session the errors going on without a replay of `events.jsonl`.
- **Interface**: `pub(crate) fn write_errors_now(&self) -> Result<(), DaemonError>` writes `errors-now.json` (`pub const ERRORS_NOW: &str = "errors-now.json"`) through `Store::write_record`: the names of `self.errors.state.open()` in `ErrorKey` order, `[]` when none. `tick_with_config_reload` calls it once per tick as the tick's last part, on the paused path (before it returns at the halt check) and on the running path (after `clear_github`), through `settle_part("recording the errors going on", r)`, so the record holds every start and clear the tick recorded, `clear_github`'s and the tracker poll's included, and matches Errors now as of that tick. The write is atomic, so a reader sees the previous or the new list. A failed write is reported like any tick part, and the next tick writes again. The file is written whatever the notices setting is; the session applies `config.notices.errors`.

### Selected Design

1. The status line is the only place the session shows errors and pauses, and it carries the cause itself. The owner asked for the state to be shown without asking (AC-102, AC-103), and the status line is the surface ADR-0008 selected for that. No read tool is added: the line holds the cause and how to resume, and Errors now stays on the events page.
2. The status is at most two rows, each cut to 96 characters, because both CLIs show what fits in 96 columns of a 100-column terminal and only then clip with `…`. Claude Code shows 96 columns and one row per printed line; Codex shows 2 rows by default (Assumed Behaviors). The first row is `Oven Spring: ` followed by the parts present, separated by ` · `: `paused (resume it here)`, the waits, then the errors. The second row, only while paused for a reason other than `OWNER_PAUSE`, is `Paused because <reason>`. The fixed words come first in each row and the free text last: error names at the end of row 1, and the reason on a row of its own. A cut therefore loses only the end of an error's name or of the reason. With the most the first row can hold before the names, `paused (resume it here) · 99 requests wait for you · 9 errors going on`, the error count ends at column 83. The reason gets 81 columns, so the representative reason of an agent CLI's failure, `the agent on GH-1 (design) stopped with an error: usage limit reached` (69 characters), is shown whole. Representative status:
   ```
   Oven Spring: paused (resume it here) · 2 requests wait for you · 1 error going on: Claude Code …
   Paused because the agent on GH-1 (design) stopped with an error: usage limit reached
   ```
   The same rows are printed whatever the CLI's layout. Codex's one-row layout (Plan mode with the non-separated footer) shows only row 1, so there the reason is not shown; the owner settled that this is Codex's behavior and gets no arrangement of its own (GH-142-spec-122). The full reason is on the dashboard's Now, and the error names are under Errors now on the events page. A single line was rejected: with the reason last, the cause starts past column 96 (review finding I003). With the reason first, a long reason pushes the waits and errors out of view.
3. The session reads the errors going on from `errors-now.json`, which the daemon writes each tick from the state it already holds (Main Components, `Daemon::write_errors_now`). It does not replay `events.jsonl`, because that file grows without rotation and a status read must answer within Codex's one second however long the factory has run (review finding I004). The record holds names only, at most one per `ErrorKey`, so the session needs neither the replay nor the tracker rule. The session reads only while the daemon holds its lock (`open`), so the record it reads is the running daemon's. An error that starts or clears is shown or removed at the next tick, the same latency as a pause or resume from the session.
4. Each part is read on its own, and a read that fails leaves only its part out; the status is blank / `null` only when no part is left. The three sources are separate files that fail separately (`records::pause_reason` reads the halt file, `errors-now.json` holds the errors, and `requests` reads the decision and issue records), and each part is true on its own. So an unreadable errors record does not hide a pause and how to resume it, nor a wait that was shown before this change. The Codex resource still never errors (ADR-0008), as today.
5. `pause` and `resume` reuse the request/result files and the daemon's OFF re-check. `SessionRequest` becomes an enum tagged by `kind`, so a factory-level request carries no decision id.
6. `pause_for_owner` / `resume_for_owner` give Slack and the session one owner of the owner's pause semantics, so the session's pause has the same effect as `!pause` by construction, M-08 suppression included.
7. `paused` / `resumed` lines from the session record `via: "mcp"` through `ByFields`. Without this, the events page would show a pause from the session as "You sent `!pause` in Slack" (default reason) or as a self-pause (with a reason). Slack's lines are unchanged: `paused` keeps its `user`, and `resumed` keeps no owner field, since the events page tells a Slack resume from a session resume by `via` alone.
8. The dashboard names each chosen way to resume. Slack's M-08 and command replies are unchanged.

Added design surface:

- **Addition**: MCP tools `pause` and `resume`.
  - **Current evidence**: AC-104.
  - **Lower-surface insufficiency**: `respond` is tied to a decision and an open wait. A factory that is not paused has no entry to respond to.
  - **Subtraction result**: AC-104 is unmet.
- **Addition**: `SessionRequest` variants `Pause` / `Resume`.
  - **Current evidence**: ADR-0008 Architecture Impact 1 (only the daemon applies), AC-104.
  - **Lower-surface insufficiency**: writing the halt file from the session process skips masking and the `paused` line (codebase analysis invalidation). The struct requires `decision`.
  - **Subtraction result**: there is no transport for AC-104 within the process boundary.
- **Addition**: `via: "mcp"` on `paused` / `resumed` lines.
  - **Current evidence**: AC-076 (the events page says what happened); `vocabulary.ts` `paused` / `resumed` say Slack whenever no `user` is present.
  - **Lower-surface insufficiency**: deriving "session" from the absence of `user` is indistinguishable from a self-pause.
  - **Subtraction result**: the events page states a false origin for every session pause and resume.
- **Addition**: `StatusParts` and `ErrorKey::name`.
  - **Current evidence**: AC-102, AC-103 (shown as waits are shown).
  - **Lower-surface insufficiency**: `status_line(usize)` cannot express a pause or errors. The name is shared with `started_text` (Slack) and `write_errors_now` (the session) instead of written twice.
  - **Subtraction result**: AC-102 and AC-103 are unmet.
- **Addition**: two rows, the reason made one line, and each row bounded (`ROW_CHARS`).
  - **Current evidence**: AC-094, AC-102 and AC-103 (the waits, the errors, and the pause with its cause are all shown); Claude Code shows 96 columns of a 100-column terminal and Codex 2 rows by default (Assumed Behaviors); self-pause reasons carry an agent CLI's or an operation's own message, which can hold line breaks and has no length bound (`crates/daemon/src/lib.rs` launch failure, `crates/daemon/src/stops.rs` Pass), as `!pause <reason>` can; Codex rejects more than 16 KiB of text.
  - **Lower-surface insufficiency**: one line cannot hold the fixed parts and the cause within 96 columns (Selected Design 2). Without the row bound, a long reason makes Codex wrap or reject the text, and a line break adds rows past Codex's 2.
  - **Subtraction result**: the cause or the waits fall outside what the CLI shows, or Codex rejects the resource.
- **Addition**: the record `errors-now.json` and `Daemon::write_errors_now`.
  - **Current evidence**: Codex's one-second read deadline, after which it stops polling (ADR-0008; `statusline_reader.rs`); `events.jsonl` grows without rotation (events-and-error-notices-design.md, Risks and Mitigation); review finding I004.
  - **Lower-surface insufficiency**: replaying `events.jsonl` on each read costs time in proportion to the history, so the deadline is eventually missed. A tail read cannot tell an error that started long ago and is still going on. The `ovenspring status-line` command is a new process on each run, so it cannot keep a replay between reads.
  - **Subtraction result**: on a long-running repository, Codex's status line stops updating, and with it AC-094, AC-102 and AC-103 in Codex.
- **Addition**: `pause_for_owner` / `resume_for_owner`.
  - **Current evidence**: AC-104 "the same effect as `!pause` / `!resume`".
  - **Lower-surface insufficiency**: the default reason and the `pause_announced` rule would otherwise be written in both `on_command` and the session apply.
  - **Subtraction result**: a duplicate owner of the same rule (coding principles: Structure for Local Edits).

### Data Contracts

#### Status content

```yaml
Contract: session::status(store, config) -> Option<String>
Input:
  Preconditions: called only after session_cmd::open succeeded (daemon lock held, session chosen)
Output:
  Type: one or two rows joined by "\n", each without control characters and at most 96 characters (a longer row keeps 95 and ends with "…"), or None when no part is present
  Row 1: "Oven Spring: " + [paused (resume it here)] · [<n> request(s) wait(s) for you] · [<n> error(s) going on: <names>]
  Row 2: "Paused because <reason, one line>", only while paused with a reason other than OWNER_PAUSE
  Guarantees: waits-only output is byte-identical to today's; the pause part appears whenever the halt file exists, regardless of notices; the error part appears only while config.notices.errors; row 2 is absent for OWNER_PAUSE
  On Error: none; a source that cannot be read leaves out only its own part
Invariants:
  - Claude Code and Codex show the same text: the command prints each row as a line, and the resource is the rows as one JSON string
  - events.jsonl is not read
```

#### Errors going on (`<state>/errors-now.json`)

```yaml
Contract: errors-now.json
Writer: the daemon only, once per tick as its last part (paused or running), atomically
Type: JSON array of strings, the ErrorKey::name of each key in Errors::open(), in ErrorKey order; [] when none
Reader: session::status, only while the daemon lock is held and the session is chosen
Absent or unreadable: no error part
```

#### Session request (isolated `session/requests/<pid>-<nanos>.json`)

```yaml
Contract: SessionRequest
Input:
  Type: {"kind":"respond","decision":"<id>","response":"approve|hold|resolved|cancel|preview|answer","text"?: "<text>"}
        | {"kind":"pause","reason"?: "<text>"}
        | {"kind":"resume"}
  Validation: serde; a file that does not parse is Corrupt → removed, session-request-invalid event, UNREADABLE result
Output:
  Type: SessionResult {settled, text}
  Guarantees: pause → settled true, "Paused. Agents already at work finish their step; nothing new starts until you resume."; resume → settled true, "Resumed."; session not chosen → settled false, session::OFF
```

### Field Propagation Map (When Fields Cross Boundaries)

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| reason | `pause` tool args → request file → daemon | transformed | `"reason": "<string>"`, omitted when absent | `Option<String>`; trimmed, empty → `OWNER_PAUSE` in `pause_for_owner` | Masked by `Daemon::pause` before the halt file and line |
| kind | MCP process → daemon | new | `"kind": "respond" \| "pause" \| "resume"` | serde internally tagged enum | |
| via | daemon → `events.jsonl` `paused` / `resumed` | new | `"via": "mcp"` (from `ByFields`) | `vocabulary.ts` `field(f, 'via') === 'mcp'` | Only the session's lines; Slack's `paused` keeps `"user": "<id>"` and its `resumed` stays as today |
| halt file text | daemon → session process | transformed for display | `<masked reason>\n` | `records::pause_reason` trims | Compared with `OWNER_PAUSE`; otherwise made one line in row 2, `Paused because <reason>`, cut with the row to 96 characters. The file is unchanged |
| error names | daemon `Errors::open()` → `errors-now.json` → session | new | `["<name>", …]` | `Vec<String>` | Names only (`ErrorKey::name`); no cause or command, so nothing unmasked |
| status line | `session::status` → stdout / resource | transformed | rows on separate lines / one JSON string with rows joined by `\n`, or `null` | CLI shows it | Same text in both |

### State Transitions and Invariants (When Applicable)

```yaml
State Definition:
  - running (no halt file), paused (halt file with reason)
State Transitions:
  running → pause (session or Slack, by owner) → paused, pause_announced = true (no M-08)
  running → self-pause (CLI failure, pass-owned failure) → paused, M-08 when Slack chosen
  paused  → resume (session or Slack) → running, pause_announced = false
  paused  → pause again → paused with the new reason
System Invariants:
  - The status line shows a pause exactly while the halt file exists and the session is chosen
  - errors-now.json lists the daemon's errors going on as of its latest tick
  - Only the daemon writes or removes the halt file
```

### UI Error State Design (when feature includes frontend)

N/A. Only the wording of existing paused states changes. Their loading and error handling are unchanged.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Infrastructure | The halt file, `errors-now.json` or the wait records unreadable during a status read | The part's own read returns `Err` | That part is left out; the others are shown. Blank / `null` only when no part is left | Only what that source says is missing until the next read succeeds; Codex keeps polling |
| Validation | Session not chosen | `open` / daemon `Config::read` | Refuse with `session::OFF` | Tool error text names the setting |
| Infrastructure | Daemon fails writing `errors-now.json` | `Err` from `write_errors_now` | Reported through `settle_part` like any tick part; the next tick writes again | The session shows the previous list until a write succeeds |
| Infrastructure | Daemon fails writing the halt file | `Err` from `apply_session_request` | Existing path: result "The response could not be completed: …", error reported by the tick | Tool returns the error |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice.
**Selection Reason**: The pause and resume tools, together with the pause part of the status line, form one end-to-end unit. It holds the riskiest pieces: the request shape change and having the same effect as `!pause`. Errors in the status line and the dashboard/guide wording follow as independent units.

### Technical Dependencies and Implementation Order

1. **Owner pause/resume helpers, `pause(…, Option<&By>)` / `resume(Option<&By>)` with `ByFields` on the session's lines, `on_command` moved onto the helpers**
   - Technical Reason: the session's apply depends on them. Slack's existing command tests prove nothing changed for Slack.
   - Prerequisites / Dependent Elements: none / 2
2. **`SessionRequest` enum, `apply_session_request` match, `pause` / `resume` tools with the shared result wait, `StatusParts` + `session::status` with the pause part**
   - Technical Reason: the first L1 point. The owner pauses and resumes from the session and sees the pause.
   - Prerequisites / Dependent Elements: 1 / 3
3. **`ErrorKey::name` (with `started_text` using it), `write_errors_now` in the tick, and the error part under `config.notices.errors`**
   - Technical Reason: independent of 2's transport, and builds on 2's `StatusParts`.
   - Prerequisites / Dependent Elements: 2
4. **Dashboard words (`FactoryStatus`, `RunView`, `ways.ts` `sessionChosen`, `vocabulary.ts` `paused` / `resumed` with `via`), the Error notices row for every choice, `docs/GUIDE.md`, the UI Spec statements on that row**
   - Technical Reason: depends only on the line format from 1.
   - Prerequisites / Dependent Elements: 1

### Migration Strategy

None needed. A request file left by an older `ovenspring mcp` during an upgrade reads as `Corrupt` and gets the existing `UNREADABLE` answer. Old `paused` / `resumed` lines keep their meaning.

## Security Considerations

- **Authentication & Authorization**: `pause` / `resume` carry no identity. Whoever uses a registered session while the session is chosen is taken as the owner (PRD Non-Functional). Factory launches cannot reach the tools: `ovenspring mcp` refuses under `LAUNCH_ENV`, and launches are never given the server (ADR-0006, ADR-0008).
- **Input Validation**: `reason` is free text that only becomes the halt file and the line's `reason` after `download::mask`. It is never used as a path. Request names stay process- and time-derived.
- **Sensitive Data Handling**: the status line shows the halt file (masked when written) and error names only. `errors-now.json` holds names only. No causes or commands from `Occurrence` are written or shown, so no unmasked text reaches the session.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| `ovenspring` binary (`mcp`, `status-line`) | No | The claim is what the owner's CLI receives |
| Daemon tick, store, config | No | In-process `Daemon` on the same state, as owner_session_int.rs does |
| Slack | Yes (`SlackStub`) | Only to observe that no M-08 posts and that `!pause` / `!resume` keep working |
| Agent CLIs | Yes (existing resilience fixtures) | Only to produce a CLI-failure self-pause |

### Data Layer Testing Strategy

- **Schema dependencies**: `events.jsonl` (`paused`, `resumed`, error lines), the halt file, `errors-now.json`, `session/requests` and `session/results`.
- **Test data approach**: produce the lines through the real daemon paths: a CLI-failure pause as resilience_int.rs does it, and error start/cleared lines as errors_int.rs does it. Use a test-written line only where that file already does.
- **Mock limitations acknowledged**: none beyond Slack and the agent CLIs.

### Integration Verification Points

- `owner_session_int.rs` (spawned binary + in-process daemon):
  1. `pause` (with and without reason) → tick → halt file, `paused` line with `via: "mcp"`, no launch, no M-08 to `SlackStub` with both chosen, and the call's text. Then `resume` → tick → halt removed, `resumed` with `via`, launches resume. Also `resume` after a CLI-failure self-pause and after a Slack `!pause`.
  2. Status line and resource during a pause, with notices off and with nothing waiting: the expected pause line, then empty / `null` after resume.
  3. Status line and resource with an error going on and notices on and no waits, after a daemon tick: the error part; absent after the clear and the next tick; absent with notices off. Then, with the error still going on, `events.jsonl` is replaced by a directory and the error part is still shown (the status does not read it).
  3a. All parts together: a CLI-failure pause with the representative reason, its error going on with notices on, and two waits. Both `status-line` and the resource give exactly the two rows of AC "Every part within what the CLI shows". The test checks what a 100-column terminal shows: each row is at most 96 characters, and `paused (resume it here)`, `2 requests wait for you`, `1 error going on` and the whole reason each end within column 96. Then a reason with a line break and 300 characters gives two rows, the second cut to 95 characters plus `…`.
  3b. One source unreadable: with the factory paused, notices on and `errors-now.json` replaced by a directory, both give the pause rows.
  4. The existing "off" test extended: `pause` / `resume` refused with `OFF`, and the status blank while paused with errors going on. The existing late-request test extended with a `pause` request.
  5. The existing tool-list assertion: `waiting, read_request, respond, pause, resume`, with only `waiting` carrying the statusline `_meta`, and every tool's `inputSchema.type` equal to `"object"`.
- Unit (beside the code): `session::status_line` for each combination of parts, the `OWNER_PAUSE` case (no row 2), and the row rule (control characters and line breaks in the reason, whitespace runs, a row of exactly 96 characters kept whole, 97 cut to 95 plus `…`, a multibyte character at the cut); `ErrorKey::name` for each key; `write_errors_now` writes the open keys' names in `ErrorKey` order and `[]` when none; `vocabulary.test.ts` for `paused` / `resumed` with `via: "mcp"`, with `user`, and with neither.
- Storybook play: `NowView` paused with session only, Slack only, and both; `RunView` `Stopped` with session only and both; `SettingsView` `ConnectionsSessionOnly` lists the Error notices row and shows the session texts, and `ConnectionsBoth` shows both ways' texts (the Slack-only `ErrorNotices` story is unchanged).
- Dashboard e2e (production page, `dashboard/e2e/ways.fixture.e2e.test.ts`): the "removes Slack" test now expects the Error notices row to stay. From session only, Change Error notices, choose Off and Save: the sent request is `PUT /settings/notices` with `{"errors": false}` and the row reads `Off`.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: the session shows the halt file's state and, while notices are on, the same set as Errors now as of the daemon's latest tick. A pause or resume from the session leaves the same halt file, the same `paused` / `resumed` lines (apart from `via`/`user`) and the same `pause_announced` outcome as `!pause` / `!resume`.
- **Verification method**: spawned-binary integration tests (Integration Verification Points 1-5). The same-effect comparison is run against the Slack command on identical state.
- **Verification timing**: after step 2 for 1, 2, 4 and 5; after step 3 for 3.

### Early Verification Point

- **First verification target**: Integration Verification Point 1 together with 2.
- **Success criteria**: a spawned `ovenspring mcp` pauses and resumes the in-process daemon, and `ovenspring status-line` shows the pause, then nothing.
- **Failure response**: if the tagged request or the shared helpers cannot give the same effect as `!pause`, revisit Selected Design 5-6 before building steps 3-4.

### Output Comparison (When Replacing or Modifying Existing Behavior)

- **Comparison input**: the same state directory with the factory running. Pause with reason `lunch` through `!pause lunch` (`SlackStub`), and separately through the `pause` tool.
- **Expected output fields**: halt file text, the `paused` line's `reason`, the absence of M-08, no launch on the next tick. Then `resume`: halt file absent, `resumed` line present.
- **Diff method**: field-by-field. Only `user` versus `via` differ on `paused`; Slack's `resumed` line has neither, the session's has `via`.
- **Transformation pipeline coverage**: `Daemon::pause` → halt file → `records::pause_reason` (the pause part of the status line). The daemon's `Errors::open()` (the same set `events::errors_now` derives) → `ErrorKey::name` → `errors-now.json` → the error part. Integration Verification Point 3 compares it with the events page's Errors now on the same state.

## Design Boundaries

- **Intentional limitations**: the session shows error names, not their causes. Causes and history stay on the events page (AC-077 asks only that the session shows the error is going on). Slack's M-08 keeps naming only Slack's `!resume`. No pause/resume form, and no identity for it.
- **Existing extension points used**: the session request/result files (consumer: `respond`, now also `pause` and `resume`); `ByFields` (consumers: decision answers, now also `paused` / `resumed`).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A terminal narrower than 100 columns clips row 1 before the errors count, or the reason sooner | Low | Low | The fixed words come first in each row. The waits also show on the dashboard and through `waiting`, and the cause on Now. |
| Codex wraps a row narrower than 96 columns into a second row, or changes its status-line row budget | Medium: the reason row is hidden in Codex | Low | Codex's status-line provider is experimental, and ADR-0008 already marks it for follow-up when it changes. Codex's one-row Plan-mode layout is not a risk here: it is known, and the owner settled it (GH-142-spec-122). |

## Review-Triggered Verification

- **Finding**: I004.
- **Premise**: re-deriving `Errors` from `events.jsonl` on each status read fits within Codex's one-second read deadline on a mature repository's history.
- **Method and observed boundary**: a disposable release-built probe timed `Errors::read` plus `records::pause_reason` on a copy of this repository's `events.jsonl` (996,463 bytes) and on that file repeated ten times.
- **Observation**: 3 to 5 ms for 1 MB, 35 to 49 ms for 10 MB, growing linearly.
- **Limitation**: `events.jsonl` grows without rotation, so no history size bounds the replay.
- **Design effect**: the replay is removed from the status read. The daemon writes the errors going on to `errors-now.json` each tick (Selected Design 3), so the time a status read adds no longer depends on the history.

## References

- GH-142 and the owner's answers GH-142-spec-119, GH-142-spec-121, GH-142-prd-120
- docs/adr/ADR-0008-owner-session-status-line-and-mcp-server.md
