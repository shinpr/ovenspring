# Talking with the Factory in a Slack Direct Message Design Document

## Overview

While Slack is chosen, the owner chooses where in Slack the factory talks with them: in one channel, as today, or in a direct message between them and the factory's Slack app (GH-146). One new key, `[slack] place`, records the choice. The Slack adapter stays the only code that talks with Slack. It is built for one place: the configured channel, or the direct message it opens with the one Slack owner. Every message reference it returns records the place it is in, so the daemon and the dashboard tell a former place's message from the current one by comparing that record with the saved place, without asking Slack. Each place has its own app manifest. The channel's manifest asks for exactly the scopes FR-3 lists. The direct message's manifest asks only for what a direct message needs. When the place or the direct message's member changes, the daemon posts each waiting message again in the new place, retrying on each pass, paused or not, until Slack takes it. From then on nothing more is posted in the former place, and the dashboard offers no former message as where to answer.

### Referenced UI Spec

- UI Spec path: `docs/ui-spec/oven-spring-ui-spec.md`. Its GH-146 passages govern: SlackPlaceChoice, Setup's Slack part by place, SlackRow (summary, editor, update block, applies note), DmPerson, OwnersRow with a direct message, WaysRow's Slack part, FactoryStatus Paused, Run the product's stopped state, Slack Messages (M-08, Commands, Moving between places), and visual checks 24 to 28. The prototype `docs/ui-spec/assets/slack-direct-message/prototype.html` was approved by the owner (`GH-146-prototype-131`), with the options' notes in the owner's words (`GH-146-prototype-130`). It shows how these screens look.
- Component structure, states, focus and wording come from the UI Spec and are not restated here. This document fixes what each screen reads, the API it calls, and the server, daemon and Slack adapter behavior behind them.

## Background and Context

### Prerequisite Documents

- `docs/prd/install-and-set-up-prd.md`: AC-105 (a channel or a direct message, chosen at setup and in Settings, with no channel asked for a direct message), AC-106 (exactly one Slack owner while a direct message is chosen), AC-107 (the listed permissions for a channel; for a direct message, every permission it needs and only those), AC-098, AC-100, AC-012, AC-060, AC-013 (credentials stay out of the repository).
- `docs/prd/owner-decisions-in-slack-prd.md`: AC-108 (everything done in the channel works the same in the direct message, and nothing is posted in any channel), AC-109 (what waits moves to the new place; nothing more in the former place), AC-029, AC-031, AC-032, AC-033, AC-068, AC-096.
- `docs/prd/oven-spring-product-wide-prd.md`: Slack in a channel or a direct message; the permissions are those AC-107 states.
- `docs/prd/factory-recovery-prd.md`: AC-034 (`!pause [reason]`, `!resume`, and M-08 when the factory pauses itself), AC-037.
- `docs/prd/events-and-error-notices-prd.md`: AC-077 (error notices reach the place the owner chose).
- `docs/adr/ADR-0004-slack-socket-mode-channel.md`: the `Channel` trait stays the daemon's only view of Slack, and Socket Mode stays the transport. A direct message is a conversation the same adapter talks in, so the ADR stays valid unchanged.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: only the daemon writes to Slack. The server's setup and Settings checks only read and open, as they do today.
- Merged designs this design changes, revised in this design step so they state what this design says and refer here for its contracts:
  - `docs/design/owner-reminder-threads-design.md`: no reminder to a wait whose message is in a former place; `post_ready_notice` posts again when the recorded M-06 is in a former place, with the repost's marker id; `ReadyNotice.message` is the shared `MessageRef`; `waits`' `delivered` applies the saved place.
  - `docs/design/owner-interface-design.md`: Receiving in a direct message; `DecisionRecord.message` is the shared `MessageRef`; a message in a former place is not marked resolved or superseded; `GET /setup` (`slackManifests`, `slackPlace`); `POST /setup/check` (`place`, the `bot_token` refusal key).
  - `docs/design/distribution-design.md` (Configuration): `[slack] place`, `channel` required only with a channel, exactly one owner with a direct message.
  - `docs/design/talk-with-the-factory-design.md`: the `services_for` pending rule, the `[slack]` shape, `SetupRequest.slack` and the manifests, the Settings `slack` and `ways` refusal keys and `SlackSection` with `place`.
  - `docs/design/error-clear-in-thread-design.md` and `docs/design/events-and-error-notices-design.md`: the clear threads and the ✅ is attempted only for a start in the place in force; the wait for rebuilt services applies only while Slack is chosen, after the Slack-not-chosen settlement.
  - `docs/design/owner-replies-design.md`: commands and top-level messages without a mention in a direct message; thread routing unchanged.
  - `docs/design/session-errors-and-pause-design.md`: the resume wording by place on Now, Run the product and M-08.
  - `docs/design/owner-session-mcp-design.md`: an MCP answer marks the Slack message only in the place in force.

### External Resources Used

`docs/project-context/external-resources.md` is absent, so the Slack Web API and Events API are referenced directly. Only the identifiers below are used.

| Resource (project-tier label) | Feature-specific identifier | Notes |
|-------------------------------|-----------------------------|-------|
| Slack Web API | `conversations.open` (`users=<member>`, answer `channel.id`), `conversations.history` and `conversations.replies` on the `D…` ID, `files.completeUploadExternal` (`channel_id` = `D…`), the `x-oauth-scopes` response header | Bot scopes `im:write` and `im:history`. Header: https://docs.slack.dev/authentication/installing-with-oauth. `chat.postMessage` requires `chat:write` (https://docs.slack.dev/reference/methods/chat.postMessage) |
| Slack Events API | `message.im` | Scope `im:history`. A direct message is never sent as `app_mention` (https://docs.slack.dev/reference/events/app_mention) |
| Slack app manifest | `features.app_home.messages_tab_enabled`, `features.app_home.messages_tab_read_only_enabled` | https://docs.slack.dev/reference/app-manifest |

### Requirement Convergence

- **Outcome**: N/A — covered by PRD `docs/prd/install-and-set-up-prd.md` (Success Criteria 3) and `docs/prd/owner-decisions-in-slack-prd.md` (Success Criteria 9).
- **Non-Goals**: N/A — covered by the PRDs above (Future / Out of Scope). The owner's answer settles who the factory talks with: "(a) One owner." (`GH-146-spec-127`).
- **Left open by the owner**: None.

### Standards and Assumptions

#### Applicable Standards
- [x] Rust: `cargo fmt`, `clippy -D warnings`, `cargo test --workspace`, `cargo deny`, `cargo machete` `[explicit]` - Source: `lefthook.yml`
- [x] Dashboard: `pnpm run check:all` (biome, knip, tsc, vitest, Storybook play tests, Playwright e2e) `[explicit]` - Source: `dashboard/package.json`, `lefthook.yml`
- [x] API types are generated from Rust (`OVENSPRING_WRITE_TYPES=1`), and a test fails while `dashboard/src/api/types.gen.ts` differs `[explicit]` - Source: `crates/server/src/types.rs`
- [x] Configuration rejects unknown keys (`deny_unknown_fields`), and every load and save runs `Config::check_shape` `[implicit]` - Evidence: `crates/core/src/config.rs:366-372, 625-645, 740-766` - Confirmed: Yes
- [x] A settings change is recorded as `config-reloaded` with each changed path. A path with no label of its own is worded by its table's label (`slack` → "Slack was changed."), as the UI Spec asks for the place's key `[implicit]` - Evidence: `crates/daemon/src/lib.rs:1285-1325`; `dashboard/src/lib/vocabulary.ts` (`SETTING`, `settingLabel`) - Confirmed: Yes
- [x] Slack specifics stay in the adapter. The daemon depends only on `Channel` `[explicit]` - Source: ADR-0004

#### Assumed Behaviors
- [x] Slack does not send `app_mention` for a message in a direct message with the app, whether it mentions the bot or not. Such a message arrives only as `message.im`. - Evidence: https://docs.slack.dev/reference/events/app_mention ("Messages sent to your app in direct message conversations are not dispatched via `app_mention` … Subscribe to `message.im` events") - Design effect: the adapter reads every `message` in the direct message as addressed to the app (Slack adapter), and the direct message's manifest needs no `app_mentions:read` - Confirmed: Yes
- [x] `message.im` and reading a direct message's history need `im:history`. `conversations.open` with one user ID needs `im:write` and returns the direct message's ID at `channel.id`. - Evidence: https://docs.slack.dev/reference/events/message.im; https://docs.slack.dev/reference/methods/conversations.history; https://docs.slack.dev/reference/methods/conversations.open - Confirmed: Yes
- [x] Every Web API answer carries `x-oauth-scopes`: the scopes the calling token holds now. Installing again adds scopes but never removes any from an existing token: "There is no way to remove scopes from an existing token without revoking it entirely", and uninstalling revokes it. - Evidence: https://docs.slack.dev/authentication/installing-with-oauth; `crates/integrations/src/http.rs:37-50` (`Response.headers`, `Response::header`) - Design effect: from one `auth.test` answer, the direct message's check finds both the channel scopes a token still holds (UI Spec's ✗ line under the bot token) and any scope of the direct message's manifest it lacks, such as `chat:write`, with no extra API call. Opening or reading the direct message does not need `chat:write`, `files:write` or `reactions:write`, so only this comparison proves them - Confirmed: Yes
- [x] Every write the adapter makes (`chat.postMessage`, `chat.getPermalink`, `chat.update`, `reactions.add`, `conversations.history`/`replies`, `files.completeUploadExternal`) takes a conversation ID, which may be a direct message's `D…`. The scopes the direct message's manifest grants cover them. - Evidence: `crates/integrations/src/channel/slack.rs` (`post`, `root_of`, `marked_message`, `attach`, `mark_resolved`, `mark_ended`); the method pages on docs.slack.dev list `chat:write`, `reactions:write`, `files:write`, `im:history` for a direct message - Confirmed: Yes
- [ ] With `messages_tab_enabled: true` and `messages_tab_read_only_enabled: false`, the owner can write to the app in its Messages tab. The manifest reference describes the second key ambiguously ("whether or not the users can send messages to your app in the Messages tab"). - Evidence: https://docs.slack.dev/reference/app-manifest - Design effect: if `true` turns out to be the value that allows writing, only that literal in the direct message's manifest changes. The Selected Design remains valid - Confirmed: No (Risks)
- [x] The daemon rebuilds its services when `connection_inputs` changes, and drops the old adapter, which closes its Socket Mode connection. - Evidence: `crates/cli/src/daemon_cmd.rs:405-470, 491-505`; `crates/integrations/src/channel/slack.rs` (`Drop for Slack`) - Confirmed: Yes
- [x] `send_decision` posts a decision with its details reply and attachments, and on success saves it as `Pending` with its new message. When the post fails it saves nothing, so the record stays as it was. `post_ready_notice` posts M-06 unless `ready.json` holds an entry for the issue's `ready_since`, writes the entry only on success, and finds a message carrying its marker only in the conversation the adapter talks in. - Evidence: `crates/daemon/src/owner.rs:524-566` (the `Err` arm logs and saves nothing), `crates/daemon/src/owner.rs:813-862`; `crates/integrations/src/channel/slack.rs` (`post_notice`, `marked_message`) - Design effect: a move reposts through both without first clearing the wait's message. A failed repost leaves the former message recorded, so the next pass finds the wait still in a former place and retries it (Moving waits) - Confirmed: Yes
- [x] `overview::waits` is the one reading of what waits on the owner. It projects `delivered` and `link` from each wait's recorded message. A ready notice counts only while the issue is at `ReadyForOwner` and the entry's `since` matches its `ready_since`. The overview, the issue page (`history::issue_detail`), the session (`session.rs`) and `remind_owner` all read it. - Evidence: `crates/daemon/src/overview.rs:468-540`; `crates/daemon/src/history.rs:573`; `crates/daemon/src/session.rs:142`; `crates/daemon/src/owner.rs:1480` - Design effect: moving waits reads the same projection, and the place filter for the dashboard goes into it once - Confirmed: Yes
- [x] During an unfinished Slack settings save (the pending marker is set), `services_for` keeps the previous adapter and its target while the configuration is already the new one. It does so in production only in this state, because `refresh` reloads the configuration and rebuilds the services together before every pass, and the daemon loop runs `refresh` and the pass under one hold of the dashboard's writer lock, so no pass runs while a save is writing. - Evidence: `crates/cli/src/daemon_cmd.rs:405-470` (the `pending.slack()` arms), `crates/cli/src/daemon_cmd.rs:356-377` (`refresh`), `crates/cli/src/daemon_cmd.rs:263-273` (the loop); `crates/server/src/settings.rs:504-520` - Design effect: the previous adapter is kept only when it is for the place the configuration names (Daemon services) - Confirmed: Yes

#### Quality Assurance Mechanisms
- [x] cargo fmt / clippy / test / deny / machete — Enforces: Rust style, lints, behavior — Config: `lefthook.yml` — Covers: `crates/**` — Status: `adopted`
- [x] Adapter contract tests with Socket Mode envelopes and a recorded transport — Enforces: what Slack's events become, and which calls the adapter makes — Config: `crates/integrations/tests/slack_contract.rs` — Covers: `crates/integrations/src/channel/slack.rs` — Status: `adopted`
- [x] Daemon integration tests through `SlackStub` — Enforces: posting, presses, replies, reminders per conversation — Config: `crates/cli/tests/support/slack_stub.rs`, `crates/cli/tests/owner_channel_int.rs` — Covers: `crates/daemon/src/owner.rs`, `crates/daemon/src/conversation.rs`, `crates/daemon/src/errors.rs` — Status: `adopted`
- [x] ts-rs generated types — Enforces: dashboard types match the Rust API — Config: `crates/server/src/types.rs` — Covers: `SlackConfig`, `SetupState`, `SetupRequest`, Settings sections, `Overview` — Status: `adopted`
- [x] Dashboard Storybook play tests and fixture e2e — Enforces: UI Spec states and wording — Config: `dashboard/.storybook/vitest.setup.ts`, `dashboard/e2e` — Covers: `dashboard/src/app/setup/**`, `dashboard/src/app/settings/**`, `dashboard/src/components/FactoryStatus/**` — Status: `adopted`

### Problem to Solve

An owner who wants to talk with the factory in Slack without a channel others share cannot. Today the factory talks only in one channel, and the app asks for channel permissions (GH-146).

### Current Challenges

- The Slack adapter is built for one channel ID, and drops every event from any other conversation. It reads commands and top-level talk only from `app_mention`, which Slack never sends for a direct message (`slack.rs` `message_event`).
- There is one manifest, with channel scopes and events (`slack.rs` `app_manifest`).
- `[slack] channel` is required and must start with C or G. Owners may be any non-empty list (`config.rs` `check_slack`).
- Setup's and Settings' check reads the channel's history, and its texts name a channel (`slack.rs` `check_setup`).
- After a change of channel, a delivered wait keeps its former message. It is reminded there, and replies and presses there are no longer received (`owner.rs` `remind_owner`; `slack.rs` channel filter).

### Requirements

#### Functional Requirements

- FR-1 (AC-105): `[slack] place` records a channel or a direct message. Setup and Settings set it. With a direct message, no channel is asked for or required.
- FR-2 (AC-106): with a direct message, the configuration is accepted only with exactly one owner. The factory talks with that member.
- FR-3 (AC-107): the manifest Setup and Settings copy depends on the place. The channel's asks for exactly these scopes: `app_mentions:read`, `channels:history`, `groups:history`, `chat:write`, `files:write`, `users:read`, `reactions:write`, `files:read`. The direct message's asks for its scopes and events only, with no channel scope.
- FR-4 (AC-060, AC-107): the check before setup and each Slack save checks the chosen place. With a direct message it checks the bot token, that the token holds every scope of the direct message's manifest and no channel scope beyond it, the member, that the app can open the direct message with them, and the app-level token. Each refusal shows where the UI Spec puts it (Server setup and Settings, Refusal keys).
- FR-5 (AC-108): with a direct message, every decision, notice, reply, reminder, attachment, button and command works there as in the channel. Nothing is posted in any channel. A command needs no mention there. Any other top-level message reaches the lead.
- FR-6 (AC-109): when the place the factory talks in changes, each wait whose message is in another place is posted again in the current one and reminded there, retried on every pass until Slack takes it, paused or not. Nothing more is written to a former place, including while a settings save is unfinished. While Slack is chosen, the dashboard counts a wait whose message is in another place as not delivered and does not link it.
- FR-7 (AC-034, AC-108): M-08, FactoryStatus and Run the product's stopped state tell how to resume in the place's form.

#### Non-Functional Requirements

- **Compatibility**: a configuration written by 0.7.2 loads as a channel and behaves exactly as today. Source: GH-146 Preferences, AC-107.
- **Timeliness of a move**: a wait is posted again in the new place on the first daemon pass after the services are rebuilt for it, and again on each later pass while Slack refuses it. The dashboard does not depend on that timing: from the moment the new place is saved, it reads a former place's message as not delivered (UI Spec, Moving between places). Source: selected in Design Convergence; the requirements set no time, and the pass is the existing cadence for every Slack write.

## Acceptance Criteria (AC) - EARS Format

### Configuration

- [ ] **If** `.ovenspring/config.toml` has `[slack]` with `channel` and `owners` and no `place` (as 0.7.2 writes it), **then** the system shall load it as a channel and build the adapter for that channel. (AC-107)
- [ ] **If** Slack is chosen with `place = "direct-message"` and other than exactly one owner, **then** the configuration check shall refuse it under `slack.owners`. (AC-106)
- [ ] **If** Slack is chosen with `place = "direct-message"` and no `channel`, **then** the configuration check shall accept it. With `place = "channel"` and no `channel`, it shall refuse it under `slack.channel` with "Enter the Slack channel ID.". (AC-105)

### Manifests and check

- [ ] The channel's manifest shall ask for exactly the bot scopes FR-3 lists, with 0.7.2's events, interactivity and Socket Mode settings. (AC-107)
- [ ] The direct message's manifest shall ask exactly for the bot scopes `chat:write`, `files:read`, `files:write`, `im:history`, `im:write`, `reactions:write`, `users:read` and the bot event `message.im`, with interactivity and Socket Mode on and the Messages tab writable. It shall ask for no `channels:*`, `groups:*` or `app_mentions:read`. (AC-107)
- [ ] **When** the direct message's check runs with a bot token whose `x-oauth-scopes` holds a scope of the channel's manifest that the direct message's does not ask for, the system shall refuse it under the bot token with the UI Spec's "This token still has the app's channel permissions. …". (AC-107)
- [ ] **When** the direct message's check runs with a bot token whose `x-oauth-scopes` lacks a scope the direct message's manifest asks for (for example a token that can open and read the direct message but has no `chat:write`), or when it cannot open the direct message with the member, the system shall refuse before saving with "The app cannot message you directly. Paste the manifest for a direct message into the app and reinstall it.". **When** every step passes, it shall answer "Connected as <bot name>. It talks with <member name> in a direct message.". (AC-060, AC-107)
- [ ] **If** the direct message's check refuses the member or the direct message, **then** Setup shall show it on the check's result line, and SlackRow's DmPerson, WaysRow's DmPerson and OwnersRow's one-member field shall show it under that field. **If** it refuses the token's channel scopes, **then** Setup's Slack part, WaysRow's Slack part (a new connection's check, or a save) and SlackRow shall show it under the bot token, and OwnersRow, which has no token field, on its status line with the member draft kept. **If** SlackRow's save refuses the app-level token, with either place, a switch from a direct message to a channel included, **then** it shall show under the app-level token field. With a channel, every other refusal shall show where it does today. (AC-060, AC-106, AC-107)

### In the direct message

- [ ] **While** a direct message is chosen, the system shall post decisions, notices, reminders and attachments in the direct message's conversation and in no other. (AC-108)
- [ ] **When** the owner sends `!pause <reason>` or `@<bot> !pause <reason>` in the direct message, the system shall pause and answer in that message's thread. `!resume` shall work the same way. (AC-108, AC-034)
- [ ] **When** the owner sends a top-level message in the direct message that is not a command, the system shall start a conversation with the lead, as a mention does in a channel. A reply in a thread there shall be routed by its root as a reply in the channel is (`docs/design/owner-replies-design.md`, Receiving a reply): in a decision's thread it shall answer the decision, and a plain reply under an error or pause notice shall have no work effect, while one that mentions the bot shall start a conversation. (AC-108, AC-033)
- [ ] **When** the owner presses a decision's button in the direct message, the system shall count it as an owner's press. (AC-108, AC-032)
- [ ] **When** the owner presses Preview on a merge request or a ready notice in the direct message, the system shall start the issue's app and answer in that message's thread. (AC-108, AC-031)
- [ ] **When** a design or a PRD approval is posted in the direct message, the system shall upload its documents into that message's thread in the direct message. (AC-108; UI Spec M-03, M-11)
- [ ] **While** a direct message is chosen and error notices are on, an error's start shall be posted in the direct message, and its clear shall be posted in the start's thread, after which the start gets the ✅. (AC-108, AC-077)
- [ ] **While** a direct message is chosen and the factory pauses itself, M-08 shall say "send me `!resume`". FactoryStatus and Run the product's stopped state shall say "Resume with `!resume` in your direct message with <bot name>". (AC-108, AC-034)

### Moving between places

- [ ] **When** the place in force changes (place, channel, or the direct message's member) while a decision is pending with its message elsewhere, the system shall post the decision again in the new place, with its buttons, details and attachments. Its reminders shall go to the new message's thread. (AC-109)
- [ ] **When** the same change happens while an issue is at `ReadyForOwner` and its M-06 for its current `ready_since` is elsewhere, the system shall post M-06 again in the new place. An issue no longer at `ReadyForOwner`, or a `ready.json` entry for an earlier `ready_since`, shall get no M-06. (AC-109, AC-068)
- [ ] **If** Slack refuses such a repost while the factory is paused, **then** the system shall post it again on the next pass without the factory being resumed, and the wait shall count as not delivered until Slack takes it. (AC-109, AC-068)
- [ ] **After** such a change, the system shall post, update or react to nothing in the former place: no reminder, reply, lead turn, resolution, ✅ or error clear. (AC-109)
- [ ] **While** a settings save of another place is unfinished (the new configuration is written and its pending marker is still set), the system shall write nothing to the former place, and each wait shall keep its former message recorded, so it moves once the services for the new place are built. (AC-108, AC-109)
- [ ] **While** Slack is chosen, the overview and the issue page shall give a wait whose message is in a place other than the saved one `delivered: false` and no Slack link, from the moment the new place is saved. A merge's link to its pull request shall stay. **While** Slack is not chosen, they shall show the recorded message as today. (AC-109, AC-049; UI Spec GlanceRow, Decision status)
- [ ] **If** Slack is removed and added back with the same place and member or channel, **then** the system shall move nothing. (AC-109)

### Setup and Settings

- [ ] **When** the owner completes Connect with a direct message, the system shall save `place = "direct-message"`, the one member, no channel, and the tokens. (AC-105, AC-106)
- [ ] **When** the owner saves the Slack row with another place, the system shall check the drafted place before saving and keep the draft on refusal. (AC-105, AC-060)

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/config.rs` | `SlackConfig`, `check_slack`, `chosen_slack` |
| Existing | `crates/integrations/src/channel/mod.rs` | `Channel` trait, `MessageRef`, `Unconnected` |
| Existing | `crates/integrations/src/channel/slack.rs` | The adapter: manifest, parsing, posting, catch-up, check |
| Existing | `crates/cli/src/daemon_cmd.rs` | `connection_inputs`, `services_for`, `channel_for` |
| Existing | `crates/cli/src/setup_checks.rs` | `Checks::slack` |
| Existing | `crates/daemon/src/lib.rs` | `services_channel`, `replace_services*`, `pass_parts` |
| Existing | `crates/daemon/src/owner.rs` | `send_decision`, `deliver_waits`, `post_ready_notice`, `remind_owner`, `pause_text` |
| Existing | `crates/daemon/src/errors.rs` | `deliver_error_notices` |
| Existing | `crates/daemon/src/conversation.rs` | `deliver` |
| Existing | `crates/daemon/src/overview.rs` | `Overview`, `waits` (the one reading of what waits) |
| Existing | `crates/daemon/src/history.rs`, `crates/daemon/src/session.rs` | `issue_detail` and the session's requests, which read `waits` |
| Existing | `crates/server/src/setup.rs` | `SlackSetup`, `SetupCheck::Slack`, `check`, `save`, `SetupState`, `config_of` |
| Existing | `crates/server/src/settings.rs` | `SlackSection`, `apply_slack`, `check_connection`, `slack_field` |
| Existing | `dashboard/src/app/setup/SlackPart.tsx`, `dashboard/src/app/setup/SetupPage.tsx`, `dashboard/src/app/setup/RunView.tsx` | Setup's Slack part, manifest, stopped state |
| Existing | `dashboard/src/app/settings/sections.tsx`, `dashboard/src/app/settings/SettingsPage.tsx` | SlackRow, OwnersRow, WaysRow |
| Existing | `dashboard/src/components/FactoryStatus/FactoryStatus.tsx` | Paused resume line |
| Existing | `docs/GUIDE.md` | Slack setup topics the UI Spec lists (Guide topics) |
| New | `docs/design/slack-direct-message-design.md` | This document |

### Integration Points
- **Integration Target**: the Slack adapter, built by the daemon (`channel_for`) and by the setup checks (`Checks::slack`).
- **Invocation Method**: `Slack::new(transport, bot_token, Place)`. The daemon calls `Channel` methods as today. Every `MessageRef` carries its `place`.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `slack.rs:message_event` | Drops a `message` that mentions the bot, and reads commands only from `app_mention`. Changed for the direct message |
| `slack.rs:parse_envelope`, `block_actions`, `run_socket` | Filter every event by the one conversation ID. Reused with the direct message's `D…` |
| `slack.rs:catch_up` | Rewrites mentioning history messages to `app_mention`. In a direct message the same parse rule as live applies |
| `slack.rs:post_notice` | Already threads only when the thread is in its conversation. The pattern extends to every write |
| `slack.rs:check_setup` | The check's steps. Extended by place |
| `daemon_cmd.rs:services_for`, `channel_for` | Rebuild on a change of place, reused with `Place`. The `pending.slack()` arm keeps the previous adapter whatever its target: narrowed to the same place (I004) |
| `errors.rs:deliver_error_notices` | Compares the services' channel with the configuration's and waits, unattempted, while they differ. Becomes the daemon-wide `place_in_force` |
| `owner.rs:send_decision`, `post_ready_notice` | Reused as the repost path for moved waits |
| `owner.rs:remind_owner` | Replies to whatever message a wait records. Reminds only messages in the place in force |
| `overview.rs:waits`; `history.rs:issue_detail`; `session.rs` | `delivered`/`link` come from the recorded message with no place input. Gains the saved place |
| `setup.rs:check`, `save` | Map every `SlackRefusal` to `"slack"`, dropping its part. Keep it for the Refusal keys |
| `settings.rs:CheckRefusal::filed_under`, `slack_field` | `slack` files every Slack refusal under `"slack"`, `ways` by part. Extended by place |
| `conversation.rs:deliver` | Replies in the conversation's recorded thread on every pass until delivered |
| `http.rs:Response::header` | Reads `x-oauth-scopes` |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/integrations/src/channel/slack.rs:app_manifest | The Slack app manifest (AC-107) | transform | Becomes `channel_manifest()`, its scopes tested equal to FR-3's list (GH-163 adds `files:read` to 0.7.2's), plus `direct_message_manifest()`. `SetupState.slack_manifest` becomes `slack_manifests` with both | crates/integrations/src/channel/slack.rs:350-366; `git show v0.7.2:crates/integrations/src/channel/slack.rs` lines 350-364 are identical; crates/integrations/tests/slack_contract.rs:1182 the_app_manifest_asks_for_socket_mode_buttons_and_the_scopes_the_channel_uses |
| crates/integrations/src/channel/slack.rs:message_event | Commands and mentions are recognised only from `app_mention` events | transform | In a channel, unchanged. In a direct message, a `message` that mentions the bot is read as `app_mention` is today, `!name` without the mention is a command, a top-level non-command is `Raw::Mention`, and a thread reply without the mention is `Raw::Message`, routed by its root as in a channel (Slack adapter, Parsing) | crates/integrations/src/channel/slack.rs:118-160 (a `message` that mentions the bot is dropped at line 129); catch_up rewrites mentioning messages to `app_mention` at 1236 |
| crates/integrations/src/channel/slack.rs:parse_envelope | Channel filter on every received event | preserve | The filter stays on one conversation ID. For a direct message that is the `D…` ID the adapter opened, so the former place's events are dropped, as AC-109 wants | crates/integrations/src/channel/slack.rs:122 (`str_at(e, "channel")? != channel`), 191 (block_actions `/channel/id`), run_socket 1416 |
| crates/core/src/config.rs:check_slack | Config validation of the channel and owners (AC-105, AC-106) | transform | `place` added with default `channel`, and `channel` made optional. With a channel: C/G channel required, as today. With a direct message: exactly one owner, channel not read | crates/core/src/config.rs:637-645, 740-766; tests a_slack_user_id_in_the_channel_field_is_rejected (906), slack_chosen_without_its_details_is_refused_and_with_them_is_checked (1177) |
| crates/daemon/src/owner.rs:remind_owner | Waits after a change of conversation (AC-109) | transform | `move_waits` reposts each wait whose recorded message is in another place, before reminders run, paused or not. `remind_owner` then reminds only messages in the place in force. The GH-9 "old channel keeps its copy" behavior is replaced | crates/daemon/src/owner.rs:569-586 (deliver_waits posts only Unsent decisions), 1466-1500 (remind_owner replies to `wait.message`); crates/integrations/src/channel/mod.rs:6 MessageRef carries `channel`; docs/design/owner-reminder-threads-design.md:33 and 292 (old channel keeps its copy for marked notices, accepted for GH-9) |
| crates/daemon/src/conversation.rs:Conversation.channel | Lead conversations record their conversation ID | preserve | Conversations are not moved (UI Spec, Moving between places). The record gains its thread's `place` (absent → the channel it names). `deliver` sends turns only while that place is in force. Otherwise they stay undelivered, unposted and unlogged | crates/daemon/src/conversation.rs:47, 169, 260, 329 |
| crates/integrations/src/channel/slack.rs:check_setup | Setup/Settings connection check wording and calls | transform | With a channel: unchanged calls and texts. With a direct message: auth.test with its `x-oauth-scopes` compared with both manifests, users.info, conversations.open, apps.connections.open, with the UI Spec's texts | crates/integrations/src/channel/slack.rs:472-540; crates/integrations/tests/slack_contract.rs:1229, 1286 |
| dashboard/src/app/setup/SlackPart.tsx:SlackPart | Owner-facing setup and Settings text and fields (AC-098, AC-100, AC-105, AC-106) | transform | Follows the place as the UI Spec says (SlackPlaceChoice, fields, how-to, hints, DmPerson, OwnersRow single field) | dashboard/src/app/setup/SlackPart.tsx:228, 247-283, 332-345; dashboard/src/app/settings/sections.tsx:301 SlackFields, 387 SlackRow, 446 OwnersRow, 660-700 WaysEditor; docs/ui-spec/oven-spring-ui-spec.md:515-516, 525, 629, 793; docs/GUIDE.md:73 |
| crates/daemon/src/owner.rs:refuse_press | Non-owners' presses are told privately | preserve | Unchanged. In a direct message only the owner and the app share it, so the path is not reached there | crates/daemon/src/owner.rs:1021-1031; slack.rs tell 1093 (chat.postEphemeral with self.channel) |
| prototype.html:PLACES/placeChoice | Where-in-Slack choice (AC-105) in Setup and Settings | transform | SlackPlaceChoice is `RadioGroup` with the owner's notes, writing `place` | docs/ui-spec/assets/slack-direct-message/prototype.html placeChoice(), PLACES; owner's answers GH-146-prototype-130 (hint text) and -131 (approved); observed |
| dashboard/src/app/setup/SlackPart.tsx:SlackPart (UI) | Setup Connect: Slack fields and how-to by place | transform | `SLACK_NEEDED` and `slackCheck` by place: three values with a direct message. `PUT /setup` sends `place` and `channel: null` | SlackPart.tsx SLACK_NEEDED (four fields incl. channel), slackCheck() requires all four, SlackHowTo() step 4 'Invite the app to the channel the factory will use.'; prototype fieldsFor(), slackHow(); observed |
| crates/integrations/src/channel/slack.rs:app_manifest (UI) | Manifest copied (AC-107) | transform | `SetupState.slackManifests.{channel,directMessage}`. The copy step copies the one for the place shown | slack.rs:350-367 one manifest …; dashboard/src/api/types.gen.ts SetupState.slackManifest: string (single); SettingsPage.tsx:45 and SetupPage.tsx:22 pass it; observed |
| slack.rs:check_setup (UI) | Slack check result line by place (AC-060) | transform | New `SlackPart::DirectMessage` (missing scopes, or the direct message cannot be opened) and `SlackPart::ChannelScopes` (leftover channel scopes). Setup's check and save keep the part, and each route files it by the Refusal keys table (Server setup and Settings): on the check's line or under the bot token (Setup and WaysRow's new connection, through `useChecks`), and in Settings under the token or member field the row has, otherwise on its status line | slack.rs:472-531 …; prototype checkResult(); observed |
| dashboard/src/app/settings/sections.tsx:SlackRow | Settings Slack row: summary and editor by place | transform | Reads `SlackConfig.place`, saves `SlackSection.place`. The drafted place selects the manifest in the update block | sections.tsx SlackRow (summary 'Channel <C>', editor SlackFields with Channel ID + two SecretSettings, saves `slack` with channel); prototype slackSummary(), slackEditor(); observed |
| prototype.html:dmPerson | Choosing a DM with several saved owners (AC-106) | transform | As the UI Spec's DmPerson: one member field saved as `owners: [member]` in the same Slack save. The server rejects any other count | prototype dmPerson(), saveSlack(); PRD AC-106; owner's answer spec-127 '(a) One owner.'; observed |
| sections.tsx:OwnersRow | Who the factory answers with a DM chosen (AC-100, AC-106) | transform | With a direct message, saves the `slack` section with the one member and the saved place. The check runs as for every Slack save | sections.tsx OwnersRow/MembersField (multi-line textarea 'Slack member IDs, one per line'); prototype ownersSummary(), ownersEditor(); observed |
| sections.tsx:WaysRow/addingOf | Adding Slack back in Settings (not in the prototype) | transform | `WaysSection.slack` is the same `SlackSection` with `place`. The UI follows the UI Spec's WaysRow rows | sections.tsx waysDraft/addingOf/waysBody/WaysEditor …; UI spec S-05 WaysRow table lines 512-526; observed |
| crates/core/src/config.rs:check_slack (UI) | Saved-shape contract behind the forms | transform | See the `check_slack` row above. Field keys stay `slack.channel` and `slack.owners`, so the dashboard's field mapping holds | config.rs:637-643 …; types.gen.ts SlackConfig{channel, owners}, SlackSection{channel, owners, botToken, appToken}, SlackSetup{botToken, appToken, channel, owner}; observed |
| FactoryStatus.tsx:243/RunView.tsx:154 | Resume wording on the dashboard while a DM is chosen | transform | `Overview.slackPlace` and `SetupState.slackPlace` select the line. M-08's text takes the place | FactoryStatus.tsx:243 'Resume with @<mention> !resume in Slack'; RunView.tsx:154 same; …; observed (code) / inferred (DM form) |
| docs/ui-spec/oven-spring-ui-spec.md:channel-wording | Existing UI Spec passages that name the channel | preserve | The UI Spec already carries the place-dependent wording (commit 7b2d7f1). `docs/GUIDE.md` is updated as its Guide topics say | oven-spring-ui-spec.md lines 76, 516, 518, 525, 629, 671, 677, PRD AC-068 'channel or direct message'; observed |
| tests:slack-place | Verification surface | preserve | Used as Test Boundaries lists | dashboard/src/app/setup/ConnectView.stories.tsx …, crates/integrations/tests/slack_contract.rs, dashboard/src/fixtures/settings.ts:23; UI spec visual checks list; observed |

## Design

### Change Impact Map

```yaml
Change Target: Where in Slack the factory talks with the owner
Direct Impact:
  - crates/core/src/config.rs (SlackPlace, SlackConfig.place, SlackConfig.channel optional, check_slack)
  - crates/integrations/src/channel/mod.rs (Place; MessageRef.place)
  - crates/integrations/src/channel/slack.rs (Place, manifests, message_event, check_setup, write guard, run_socket opening, SlackPart)
  - crates/cli/src/daemon_cmd.rs (ConnectionInputs and services keyed by Place; the pending arm; channel_for)
  - crates/cli/src/setup_checks.rs (Checks::slack builds the Place from SlackSetup)
  - crates/daemon/src/lib.rs (slack_place, services_channel: Option<Place>, place_in_force, move pass in pass_parts)
  - crates/daemon/src/owner.rs (move_waits, remind_owner and post_ready_notice by place, pause_text by place)
  - crates/daemon/src/errors.rs (place_in_force; ✅ only on a start in force)
  - crates/daemon/src/conversation.rs (Conversation.place; deliver only in force)
  - crates/daemon/src/overview.rs (Overview.slack_place; waits takes the saved place)
  - crates/daemon/src/history.rs, crates/daemon/src/session.rs (pass the saved place to waits)
  - crates/server/src/setup.rs (SlackSetup and SetupCheck::Slack with place, channel optional; refusal keys; SetupState.slack_manifests, slack_place; config_of)
  - crates/server/src/settings.rs (SlackSection.place, channel optional; apply_slack; check_connection; refusal keys)
  - crates/server/src/api.rs (issue detail reads the configuration for the saved place)
  - dashboard/src/api/types.gen.ts (generated)
  - dashboard/src/app/setup/**, dashboard/src/app/settings/**, dashboard/src/components/FactoryStatus/** (UI Spec)
  - docs/GUIDE.md; the merged designs named in Prerequisite Documents
Indirect Impact:
  - .ovenspring/config.toml gains `place` on the next save (read as "channel" when absent)
  - Decision records, ready.json, conversations and error-starts: a message written from now on carries `place`; one written before reads as the channel it names
No Ripple Effect:
  - The MCP server's tools and the session status line (they read the same records and projection)
  - Tracker, GitHub, agents, the board, intake
  - The channel place's manifest, check calls and texts, and every Slack message's content (except M-08's resume clause in a direct message)
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `SlackConfig { channel: String, owners }` | `SlackConfig { place: SlackPlace, channel: Option<String>, owners }` | Yes | `place` defaults to `channel`. A 0.7.2 file reads unchanged |
| `MessageRef { channel, ts, permalink }` | adds `place: Place` | Yes | Deserializing a record without `place` gives `Place::Channel(channel)`, so a 0.7.2 record compares equal to the same message read from Slack now. Always serialized |
| `Slack::new(transport, bot, channel: String)` | `Slack::new(transport, bot, Place)` | Yes | Callers in `daemon_cmd.rs`, `setup_checks.rs` and the test stub pass `Place::Channel(id)` for today's behavior |
| `slack::app_manifest()` | `slack::channel_manifest()`, `slack::direct_message_manifest()` | Yes | The channel's value is unchanged |
| `parse_envelope(text, channel, bot_user)` | `parse_envelope(text, conversation_id, direct: bool, bot_user)` | Yes | `direct = false` keeps today's parse |
| `SlackPart { BotToken, AppToken, Channel, Member }` | adds `DirectMessage`, `ChannelScopes` | Yes | Every match on it is exhaustive |
| `SetupCheck::Slack { bot_token, app_token, channel: String, owner }` | `{ bot_token, app_token, place: SlackPlace, channel: Option<String>, owner }` | Yes | `place` defaults to `channel`. The dashboard sends `place` in the same change |
| `setup::check`/`save` Slack errors: always `"slack"` | keyed by the Refusal keys table | Yes | With a channel every Setup key is `"slack"`, as today |
| `SetupState.slack_manifest: String` | `SetupState.slack_manifests: SlackManifests { channel, direct_message }`, `SetupState.slack_place: Option<SlackPlace>` | Yes | Dashboard updated in the same change (generated types) |
| `SlackSetup { channel: String, … }`, `SlackSection { channel: String, … }` | `place: SlackPlace` (default `channel`), `channel: Option<String>` | Yes | Same |
| `CheckRefusal::filed_under(section)` | `filed_under(section, place)` | Yes | Internal. With a channel it answers today's keys, except `AppToken` in Settings `slack`, which is `app_token` in both places (Refusal keys) |
| `Overview` | adds `slack_place: Option<SlackPlace>` | No | Additive |
| `overview::waits(pending, issues, ready, purpose)` | adds `saved: Option<&Place>` | Yes | Internal. `None` (Slack not chosen) projects as today |
| `history::issue_detail(store, key, sprint)` | adds `saved: Option<&Place>` | Yes | Internal; `api.rs` reads it from the configuration |
| `Daemon.services_channel: Option<String>`, `ConnectionInputs.slack_channel: Option<String>`, `ActiveServices.channel_target` | `Option<Place>` | Yes | Internal |
| `pause_text(reason)` | `pause_text(reason, place)` | Yes | Internal |

### Architecture Overview

Nothing moves between layers. Config stores the choice. `slack_place(&Config)` derives one `Place` from it: `Channel(C…)` or `DirectMessage(U…)`. The daemon builds the adapter for that place. The adapter turns it into the Slack conversation ID it reads and writes: the channel's own, or the direct message's, opened with `conversations.open`. Every `MessageRef` the adapter returns carries its `place`, and records keep it. So "is this message in the current place" is `m.place == current`, answered from records alone. The daemon answers it with the place its services are in force for, and the dashboard with the saved place. Slack IDs stay in the adapter (ADR-0004), and the `D…` ID is never needed outside it.

### Data Flow

```
config.toml [slack] place/channel/owners ──slack_place()──▶ Place
   Channel(C…) | DirectMessage(U…)
        │ connection_inputs → services_for → channel_for
        ▼
Slack adapter (one Place): conversation id = C… | conversations.open(users=U…).channel.id = D…
   (opened once, shared with the Socket Mode thread; retried with the connection's backoff)
        │ parse_envelope(…, id, direct, bot) → Raw → event_of → ChannelEvent (MessageRefs carry place)
        │ post/reply/attach/mark_* → only for MessageRefs with its own place (write guard)
        ▼
daemon pass (place_in_force = services' place when it equals slack_place(config)):
   move_waits (message.place ≠ in force → repost) → … → remind_owner (= in force only) → … → deliver_waits
server: overview / issue detail → waits(…, saved = slack_place(config)) → delivered/link only for messages in the saved place
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Adapter construction | `daemon_cmd.rs:channel_for`, `services_for` | `Slack::new(…, channel)`; previous adapter kept during any pending Slack save | `Slack::new(…, place)`; previous adapter kept only for the same place | `connection_inputs` or the pending marker changes → services rebuilt | `daemon_cmd.rs` unit tests on `services_for` |
| Setup/Settings check | `setup_checks.rs:Checks::slack`; `setup.rs:check`/`save`; `settings.rs:filed_under` | channel check; refusals under `"slack"` | check by `Place`; Refusal keys | `SlackSetup.place` | `slack_contract.rs` check tests by place; server tests with `RecordedSlackChecks` refusing each part |
| Event intake | `slack.rs:run_socket`, `catch_up` | filter on channel, `app_mention` | filter on the opened ID; direct parse rule | `Place` kind | `slack_contract.rs` envelope tests with `message.im` |
| Messages in force | `owner.rs` move pass, `remind_owner`, `post_ready_notice`; `errors.rs`; `conversation.rs`; `overview.rs:waits` | none | `MessageRef.place` compared with the place in force (daemon) or saved (dashboard) | the saved place changes | `owner_channel_int.rs` with `SlackStub` on two conversations; overview and issue-detail tests |

### Main Components

#### Config (`crates/core/src/config.rs`)

- **Responsibility**: store and check where in Slack the factory talks.
- **Interface**: `SlackPlace { Channel, DirectMessage }`, serialized `"channel"`/`"direct-message"`, `Default = Channel`, TS-exported. `SlackConfig { place, channel: Option<String>, owners }`. `check_slack` by place: with a channel, `channel` must be present and C/G (absent → `slack.channel` "Enter the Slack channel ID."; malformed → today's message). With a direct message, `owners` must hold exactly one valid member ID (none → `slack.owners` "Enter a Slack member ID."; several → `slack.owners` "A direct message is with one Slack member; keep only one."). `channel` is not checked then.
- **Dependencies**: none new.

#### Slack adapter (`crates/integrations/src/channel/slack.rs`, `mod.rs`)

- **Responsibility**: talk with Slack in exactly one place.
- **Interface**:
  - `pub enum Place { Channel(String), DirectMessage(String /* the member's ID */) }` in `channel/mod.rs`, `Clone + PartialEq + Eq + Debug + Serialize + Deserialize`, serialized `{"channel": "C…"}` / `{"directMessage": "U…"}`. `MessageRef` gains `place: Place`. A record without it deserializes to `Place::Channel(channel)`, through a private helper struct (`#[serde(from = …)]`).
  - `Slack::new`/`with_api` take a `Place`. The Slack conversation ID is held in a shared once-set cell. For `Channel(id)` it is `id` at once. For `DirectMessage(member)` it is filled by the first successful `conversations.open` (`users=member`, `channel.id`), from either the Web API side or `run_socket`. `run_socket` opens it before `apps.connections.open`, so a failure is retried with the connection's existing backoff and reported through `trouble` after three failures. Every Web API call that names the conversation uses this ID. When it cannot be opened, the call returns `ChannelError` and the daemon retries it on its own later passes, as for any failed post. Every `MessageRef` the adapter builds (`at`, posts, events) carries its own `Place`.
  - Write guard: `reply`, `attach`, `mark_resolved` and `mark_ended` first require `m.place` to equal the adapter's place. Otherwise they return `ChannelError("… is in a place the factory no longer talks in")`. `post_notice` threads only into a thread with its place, and posts at the top level otherwise, as it does today by conversation ID. The guard needs no Slack call, so it holds while the direct message cannot be opened.
  - Parsing: `parse_envelope(text, id, direct, bot_user)`. With `direct = false`, unchanged. With `direct = true`, a `message` (subtypes as today, bots and edits dropped, other conversations dropped) is read as follows. The direct message's manifest asks for no `app_mentions:read`, so `message.im` is the only event, and a direct message substitutes for the mention only where the UI Spec's Slack Messages, Commands, says so (commands, and top-level text):
    - text starting with `!name args` is `Raw::Command`, whatever follows, a mention of the bot included (UI Spec, Commands: a message that starts with the command is one);
    - otherwise, text that mentions the bot is read exactly as `app_mention` is today (`!name args` after a leading mention is `Raw::Command`; any other text is `Raw::Mention`), so an explicit mention keeps its channel meaning in every thread;
    - otherwise, top-level text (no `thread_ts`) is `Raw::Mention`, so it starts a lead conversation, as a mention does in a channel;
    - otherwise (a reply in a thread without the mention) it is `Raw::Message`, as a channel's thread reply is today, so the thread routing of `docs/design/owner-replies-design.md`, Receiving a reply, holds unchanged: a reply in an open decision's thread answers it, one under a settled decision, a merge request, a Ready notice, a Preparation message, a no-issues proposal or an established conversation reaches the lead, and a plain reply under an error or pause notice has no work effect.

    The channel's rule that reads mentions only from `app_mention` (`docs/design/owner-interface-design.md`, Receiving) holds with `direct = false`; with `direct = true` the mention is read from `message`. `block_actions` (Approve, Hold, Preview) are filtered on the same ID and read as today. `catch_up` takes the same `direct` flag and applies the same rule, since it calls `message_event`. In direct mode, `message_event` reads a history message it rewrote to `app_mention` exactly as a `message`.
  - Manifests: `channel_manifest()` is today's `app_manifest()` value, with the bot scopes FR-3 lists. `direct_message_manifest()` has the same `display_information`, `bot_user`, interactivity, Socket Mode and org/rotation settings. It adds `features.app_home { home_tab_enabled: false, messages_tab_enabled: true, messages_tab_read_only_enabled: false }`, bot scopes `["chat:write", "files:read", "files:write", "im:history", "im:write", "reactions:write", "users:read"]`, and bot events `["message.im"]`.
  - Check by place. `Channel(id)`: today's steps and texts. `DirectMessage(member)`:
    1. `auth.test`: refused → `BotToken` "Slack refused the bot token (…)". Then, from that answer's `x-oauth-scopes` (comma-separated, trimmed), both computed from the two manifests and not listed again:
       - a scope of `direct_message_manifest()` the token lacks → `DirectMessage` "The app cannot message you directly. Paste the manifest for a direct message into the app and reinstall it.";
       - otherwise, a scope of `channel_manifest()` that `direct_message_manifest()` does not ask for → `ChannelScopes` with the UI Spec's "This token still has the app's channel permissions. …".

       Missing scopes come first: pasting the direct message's manifest and reinstalling is the step that precedes removing the app, as SlackRow's update block orders them. A token without the header is refused as lacking every scope, since the scopes cannot be shown to be held.
    2. `users.info(member)`: refused → `Member` "Slack has no member <ID> (…)".
    3. `conversations.open(users=member)`: refused → `DirectMessage` with the step 1 text. The scopes in step 1 already cover reading (`im:history`), so the direct message's history is not read.
    4. `apps.connections.open`: as today, `AppToken`.
    5. ✓ "Connected as <bot name>. It talks with <member name> in a direct message." The bot name comes from `users.info` on `auth.test`'s `user_id` (`bot_name`). The member name is today's `real_name`/`name`.

    The check needs the auth.test response headers, so it sends that request through the transport directly, as it does `apps.connections.open` today.
- **Dependencies**: Slack Web API, Socket Mode (unchanged transport).

#### Daemon services (`crates/cli/src/daemon_cmd.rs`, `crates/daemon/src/lib.rs`)

- **Responsibility**: build the adapter for the place in force, and keep Slack activity to the place the configuration names.
- **Interface**:
  - `ovenspring_daemon::slack_place(&Config) -> Option<Place>` returns `Channel(channel)` or `DirectMessage(owners[0])` from `chosen_slack()`. It is the single derivation, used by `connection_inputs`, `Daemon::new`, `replace_services`, `place_in_force`, and the server's overview and issue page. `ConnectionInputs.slack_channel`, `ActiveServices.channel_target` and `Daemon.services_channel` hold `Option<Place>`. Changing the place, channel or direct-message member changes it, so the existing rebuild runs. `channel_for(place, tokens, store)` builds `Slack::new(Ureq, bot, place)`.
  - `services_for` has three states, in this order, and this section owns them (`docs/design/talk-with-the-factory-design.md`, Daemon Slack gate, refers here):
    1. Slack not chosen (`slack: None`), whatever the pending marker says: no channel (`services.channel == None`) and target `None`, as today. Every Slack-not-chosen rule of the Daemon Slack gate applies, error notices settled `not-due` included.
    2. Slack chosen and its save pending: the previous adapter is kept only when its `channel_target` equals the configured place. Otherwise, with or without a previous adapter, it builds `Unconnected` with target `None`. Today's pending arm, which kept the previous channel whatever its target, becomes these two. An `Unconnected` service writes nothing anywhere, and target `None` differs from the configuration, so nothing is in force: no wait moves, no reminder runs, and error notices wait unattempted. Decisions created meanwhile stay `Unsent` (a post to `Unconnected` fails as today). Each wait keeps its former message recorded. When the marker clears, `refresh` sees the pending state change, builds the adapter for the new place, and the next pass moves the waits.
    3. Otherwise, `channel_for` as today.
  - `Daemon::place_in_force(&self) -> Option<&Place>`: `services_channel` when it equals `slack_place(&self.config)`, otherwise `None`. It replaces the channel comparison in `deliver_error_notices`, after that function's Slack-not-chosen rule, which comes first (Conversations and error clears).
  - The daemon loop runs `refresh` and the pass under one hold of the dashboard's writer lock. While a save holds it (its check included), no pass runs, so no pass uses settings the save is replacing, and the next iteration applies what it wrote.
- **Dependencies**: config, adapter.

#### Moving waits (`crates/daemon/src/owner.rs`, `crates/daemon/src/lib.rs`)

- **Responsibility**: AC-109.
- **Interface**: `move_waits()` runs in `pass_parts` right after `clear_filter` and before `deliver_error_notices`, so it runs before the halt check (also while paused) and before `remind_owner`. It does nothing while `place_in_force()` is `None`. With `Some(p)`, it reads `overview::waits(&pending, &issues, &ready, None)`, the same projection `remind_owner` and the dashboard read. That projection holds only `Pending` decisions and issues at `ReadyForOwner` whose `ready.json` entry matches their `ready_since`. For each wait whose `message.place != p`:
  - a decision: `send_decision(record)` with the record as it is (`Pending`, former message). Success saves it `Pending` with the new message. Failure logs `channel-error` and saves nothing, so the former message stays recorded.
  - a ready notice: `post_ready_notice(key)`. Today it returns early whenever an entry for the issue's `ready_since` exists. It now returns early then unless `place_in_force()` is `Some(p)` and the entry's message's place is not `p`. So it posts when the entry's message is in a former place, and replaces the entry only on success. A failure leaves the former entry. The repost's marker id is `ready:{key}@{ready_since}/{former ts}`, the `ts` of the recorded message it replaces, and its `recorded` is that `ts`'s seconds. The former entry stays until Slack takes the repost, so a retry after a lost answer or a stop builds the same id and finds the accepted copy instead of posting twice. A copy left in a place by an earlier post of the same wait has another id, so a return to that place (channel A → direct message → channel A) posts again in it, as the UI Spec's Moving between places says, instead of reusing the old copy. The first post keeps today's id, `ready:{key}@{ready_since}` (`docs/design/owner-reminder-threads-design.md`, ReadyNotices invariants).

  A wait whose repost failed is still in a former place on the next pass, so `move_waits` posts it again then, whether or not the factory is paused, until Slack takes it. No marker is removed before a send, and no other step needs to retry it. A completed issue's retained `ready.json` entry, or one for an earlier `ready_since`, is not in the projection, so it never causes a post. `remind_owner` reminds only waits whose `message.place` equals `place_in_force()`, so no reminder reaches a former place and none fails there. The posts logged as `posted` record the move. No event kind is added.
- **Dependencies**: `place_in_force`, `overview::waits`, `send_decision`, `post_ready_notice`.

#### Conversations and error clears (`crates/daemon/src/conversation.rs`, `crates/daemon/src/errors.rs`)

- `Conversation` (the lead conversation record) gains `place: Place`, read as `Place::Channel(channel)` when absent, and set from the event's `MessageRef` when the conversation starts. `deliver` builds its thread `MessageRef` with that place. When the place is not `place_in_force()`, it saves the conversation with its turns undelivered and returns, posting nothing and logging nothing. They are sent only if that place is ever in force again.
- `errors.rs:deliver_error_notices`, in this order: while Slack is not chosen (`services.channel == None`), every waiting notice, M-08 included, is settled `not-due` without an attempt, as today (`docs/design/events-and-error-notices-design.md`, Delivery). Only while Slack is chosen does it wait while `place_in_force()` is `None`, as today's channel comparison does, so a notice queued before Slack was removed is never sent after Slack is added back. A clear whose start's `place` is not in force is posted once at the top level of the place in force (`post_notice` threads only within its place). `mark_ended` is called only on a start in force, so a start in a former place gets no reaction attempt and no ✅ (`docs/design/error-clear-in-thread-design.md`, Selected Design, steps 5–6).
- `owner.rs:resolve` (an answer from Slack or through MCP) and a supersede mark a decision's recorded message only when its place is `place_in_force()`. A message in a former place is not marked and nothing is logged for it; the answer, its `By` attribution, the approval and the facts are written as today (`docs/design/owner-session-mcp-design.md`, Selected Design, step 5).
- Every other reply (`tell_preview_replies`, the sprint's agreements reply, answers to commands) replies to a `MessageRef` read from an event or a record, so the write guard refuses one in a former place, and it is logged as a `channel-error` as today.

#### Owner-facing words and the dashboard's waits (`crates/daemon/src/owner.rs`, `overview.rs`, `history.rs`, `session.rs`, `crates/server/src/setup.rs`, `api.rs`)

- `pause_text(reason, place)`: "To start again, mention me with `!resume`." with a channel, "To start again, send me `!resume`." with a direct message (UI Spec M-08). Both M-08 writers call it with the place in force: `announce_pause` (`owner.rs`) and the CLI-error start notice (`errors.rs`, `notice_of`). The answer to an owner's `!pause` keeps its text: a mention works in a direct message too (UI Spec Commands).
- `Overview.slack_place` and `SetupState.slack_place`: `chosen_slack().map(|s| s.place)`. The dashboard's resume lines read them.
- `overview::waits(pending, issues, ready, purpose, saved: Option<&Place>)`: `OwnerWait.message` stays the recorded message, which the daemon moves and reminds. The shown `delivered` and the decision's Slack `link` come from that message only when `saved` is `None` or equals `message.place`. Otherwise the wait shows `delivered: false` and no Slack link. A merge on GitHub keeps its pull-request link, since that link is not a Slack message. `saved` is `slack_place(config)`: `None` while Slack is not chosen, so a request keeps the message it was asked in after Slack is removed (UI Spec GlanceRow, Decision status). `overview()` passes it from its `config`. `api.rs`'s issue route reads the configuration as `of_repo` does and passes it to `history::issue_detail`. `session.rs` passes it from its config. The daemon's own reads (`move_waits`, `remind_owner`) pass `None` and use only `message`.
- Because the record carries its place, this holds from the moment the new place is saved, before the daemon moves anything, and while a direct message cannot be opened. No `D…` ID is needed.

#### Server setup and Settings (`crates/server/src/setup.rs`, `crates/server/src/settings.rs`, `crates/cli/src/setup_checks.rs`)

- `SlackSetup { bot_token, app_token, place, channel: Option<String>, owner }`. `SetupCheck::Slack` has the same fields, flattened under `"section": "slack"` as today. `config_of` writes `SlackConfig { place, channel: channel.trimmed when place is Channel else None, owners: [owner] }`. `Checks::slack` builds the `Place` from `SlackSetup`: `Channel(channel)` or `DirectMessage(owner)`. A channel place with no channel is refused under `slack` with "Enter the Slack channel ID." before contacting Slack; the dashboard never sends one, since `SLACK_NEEDED` asks for it first.
- `SlackSection { place, channel: Option<String>, owners, bot_token, app_token }`. `apply_slack` writes `place`, `channel` (trimmed, `None` when empty) and `owners`. The dashboard sends the saved channel back unchanged while a direct message is drafted, so the saved channel is kept for a later switch back (UI Spec SlackRow). OwnersRow saves through the same `slack` section with the saved place and channel.
- `check_connection` (`Connection::Slack`) builds `SlackSetup` from the drafted `place`, `channel` and `owners.first()`.
- `SetupState.slack_manifests = SlackManifests { channel, direct_message }`, both pretty JSON.
- **Refusal keys.** `setup::check` and `setup::save` keep the `SlackRefusal`'s part instead of dropping it, and `CheckRefusal::filed_under` takes the drafted place. Each refusal is answered under one key:

  | Refusal (`SlackPart`) | Setup: `POST /setup/check`, `PUT /setup` | Settings `slack` (SlackRow; OwnersRow) | Settings `ways` (WaysRow adding Slack) |
  |---|---|---|---|
  | `BotToken` (token refused) | `slack` | `slack` | `bot_token` |
  | `ChannelScopes` | `bot_token` | `bot_token` | `bot_token` |
  | `AppToken` | `slack` | `app_token` | `app_token` |
  | `Channel` | `slack` | `slack` | `slack.channel` |
  | `Member`, with a channel | `slack` | `slack` | `slack.owners` |
  | `Member` or `DirectMessage`, with a direct message | `slack` | `slack.owners` | `slack.owners` |

  With a channel, every key is today's except one: `AppToken` in Settings `slack` is answered under `app_token` whatever the place, because the UI Spec puts SlackRow's app-level token refusal under its own field (Component: SlackRow, update block), and today's `slack` key would put it on the status line. A switch from a direct message back to a channel therefore shows it under the field too. OwnersRow has no app-level token field, so there it still shows on the status line, as today. Setup has no DmPerson: its member and direct-message refusals stay on the check's result line, where the UI Spec puts the ✗ line and "Check again". The dashboard renders each key where the UI Spec puts it:

  - **`POST /setup/check`** runs from Setup (`ConnectView.tsx` `useChecks`) and from WaysRow's new connection (`sections.tsx` `WaysEditor` `useChecks`), both through the shared `useChecks` (`dashboard/src/app/setup/SlackPart.tsx`), which today reads only `errors[section]`. `useChecks` answers a refusal with `errors[section]`, else `errors.bot_token`, and keeps which key it was in its `Result` (`field: 'bot_token'` or none). `SlackPart` shows a failed result with `field: 'bot_token'` under the bot token field (`errors.botToken`) instead of on the ✗ line, so both callers show it there (UI Spec, Setup's Slack part). A failed result with no field stays on the ✗ line, as today.
  - **`PUT /setup`**: Setup's `bot_token` reason goes to the same bot token field.
  - **Settings `slack`, SlackRow**: `SlackFields` already renders `bot_token` and `app_token` under the two token fields (`sections.tsx` `SlackFields`, as WaysRow's kept connection uses it). SlackRow's `fields` list gains `bot_token`, `app_token` and, with a direct message drafted, `slack.owners`, so each shows under its field and is focused (UI Spec SlackRow: the app-level token's refusal under its own field).
  - **Settings `slack`, OwnersRow**: its `fields` stay `['slack.owners']`; `slack.owners` shows under the members field or the one-member field. A token refusal of the saved connection (`slack`, `bot_token`, `app_token`) names no field the row has, so SettingRow shows it on the status line above the buttons with the form open and the member draft kept (`components/SettingRow/SettingRow.tsx`, the reasons outside `fields`; UI Spec, Setup's Slack part: "A refusal that names no field shows … on the status line above the buttons in Settings"). The owner replaces the token in SlackRow, above it, and saves the member again.
  - **Settings `ways`, WaysRow**: `WAYS_FIELD` already maps `bot_token`, `app_token`, `slack.channel` and `slack.owners` to the new connection's fields, and the kept connection renders them through `SlackFields` and DmPerson.
  - Any other key shows on the status line above the buttons.

#### Dashboard (`dashboard/src/**`)

As the UI Spec's GH-146 passages say, built on the contracts below. The place drafted selects the manifest copied (`slackManifests.channel` or `.directMessage`), the fields, what is sent, and the Refusal keys a form renders under its fields. GlanceRow, S-02 and S-06 read `delivered` and `link` from the overview and the issue page, which already apply the saved place.

### Selected Design

The selected path keeps one adapter and one place at a time. The direct message is another conversation ID behind the existing `Channel` trait. Every write to Slack already names a conversation, and every read already filters on one.

Added design surface:

- **Addition**: `[slack] place` (persistent setting, user decision).
  - **Current evidence**: AC-105 (the owner chooses, in setup and Settings).
  - **Lower-surface insufficiency**: deriving the place from an absent `channel` cannot keep a saved channel while a direct message is chosen. The UI Spec's SlackRow holds the saved channel for a switch back.
  - **Subtraction result**: AC-105's choice could not be stored, or SlackRow's saved-channel behavior would be lost.
- **Addition**: `Place` in the adapter, with the direct message opened lazily by `conversations.open` (implementation path, cached state).
  - **Current evidence**: AC-105 asks no channel for a direct message, so the `D…` ID comes from Slack.
  - **Lower-surface insufficiency**: storing the `D…` ID in config writes a second fact derived from `owners[0]`, which a hand edit or an owner change leaves stale. Opening it once at daemon start would leave the factory unconnected after a network failure at start.
  - **Subtraction result**: without it, the adapter has no conversation to read or write for a direct message (AC-108).
- **Addition**: `MessageRef.place` (a field on persisted records).
  - **Current evidence**: AC-109 and the UI Spec's Moving between places. The daemon must tell a former place's message from one in force, and the dashboard must stop offering it from the moment the new place is saved. For a direct message, neither can map a `D…` ID to a member without Slack.
  - **Lower-surface insufficiency**: asking the adapter (a trait method) works only in the daemon, fails while the direct message cannot be opened, and leaves the server, which has no adapter, unable to answer. A cache of the `D…` ID per member is new state that can be stale or absent exactly when the dashboard needs it.
  - **Subtraction result**: waits would not move, reminders and lead turns would reach the former place, and the dashboard would link a former thread until the first pass (AC-109).
- **Addition**: the adapter's write guard.
  - **Current evidence**: AC-109 "The factory posts nothing more in the former place". The writers are `remind_owner`, `mark_resolved` after an MCP answer, `conversation::deliver`, error clears, and replies to events.
  - **Lower-surface insufficiency**: per-caller checks alone leave any future caller unchecked, and replies to a former place's event have no other check.
  - **Subtraction result**: a reply could reach the former place (AC-109).
- **Addition**: `place_in_force`, and narrowing `services_for`'s pending arm to the same place.
  - **Current evidence**: AC-108 and AC-109 during an unfinished settings save, where today the previous adapter for the former place is kept while the configuration names the new one (`daemon_cmd.rs` `services_for`).
  - **Lower-surface insufficiency**: the write guard allows the previous adapter's writes to its own place, and new posts (decisions, notices) carry no `MessageRef` to guard.
  - **Subtraction result**: reminders, new decisions and notices would post in the former place while the saved configuration names the direct message.
- **Addition**: `move_waits` pass.
  - **Current evidence**: AC-109 (each waiting thing reaches the new place, with reminders there) and AC-068 (a failed post leaves the wait not delivered, and it is delivered later).
  - **Lower-surface insufficiency**: `deliver_waits` runs only while not paused and does not see `Pending` decisions or recorded ready notices.
  - **Subtraction result**: waits would stay in the former place, or a paused owner would get nothing in the new place (AC-109).
- **Addition**: the `saved` place in `overview::waits`.
  - **Current evidence**: UI Spec GlanceRow, Decision status, and Moving between places (AC-049, AC-109).
  - **Lower-surface insufficiency**: filtering in each caller would repeat the rule in the overview, the issue page and the session.
  - **Subtraction result**: the dashboard would send the owner to a thread that no longer takes their answer.
- **Addition**: `direct_message_manifest()`, and `SetupState.slack_manifests` with two values.
  - **Current evidence**: AC-107.
  - **Lower-surface insufficiency**: one manifest cannot both hold the channel's scopes and be free of them.
  - **Subtraction result**: AC-107 is unmet.
- **Addition**: the direct message's check steps, with the scope comparison and `SlackPart::DirectMessage`/`ChannelScopes`, and the Refusal keys.
  - **Current evidence**: AC-060 (the check), AC-107, and the UI Spec's ✓ and ✗ lines and where DmPerson, OwnersRow and Setup show a refusal.
  - **Lower-surface insufficiency**: today's check reads a channel, which a direct message has none of. Opening the direct message does not prove `chat:write`, `files:write` or `reactions:write`. A single `BotToken` part cannot put the leftover-scope refusal under the bot token while a refused token stays where it is today. `useChecks` reads only `errors[section]`, so without keeping the `bot_token` key in its result the live check in Setup and WaysRow's new connection would show the leftover-scope refusal as "The check could not run."
  - **Subtraction result**: setup or Settings would report "Connected" for a token that cannot post, or show a member or token refusal away from the field to correct (AC-060, AC-106, AC-107).
- **Addition**: `Overview.slack_place`, `SetupState.slack_place`, and `pause_text`'s place.
  - **Current evidence**: UI Spec FactoryStatus Paused, Run the product's stopped state, M-08.
  - **Lower-surface insufficiency**: the screens have no other source of the place.
  - **Subtraction result**: a direct-message owner would be told to mention the bot, contrary to the UI Spec's Commands.

Rejected during convergence (not built): a second adapter for direct messages, an owner-per-direct-message fan-out (the owner chose one owner), an ephemeral path for the direct message (only the owner and the app share it), a new event kind for a move, moving lead conversations (the UI Spec says they are not moved), and a `Channel::talks_in` query (replaced by `MessageRef.place`).

### Data Contracts

#### Configuration file (`.ovenspring/config.toml`)

```yaml
Contract: "[slack]"
Input:
  Type: |
    [slack]
    place = "channel" | "direct-message"   # optional; absent = "channel"
    channel = "C…"                         # required with "channel"; optional and unread with "direct-message"
    owners = ["U…", …]                     # with "direct-message": exactly one
  Preconditions: read only while Slack is chosen (chosen_slack)
  Validation: check_slack as in Main Components > Config
Output:
  Type: SlackConfig { place: SlackPlace, channel: Option<String>, owners: Vec<String> }
  Guarantees: a 0.7.2 file loads as place = Channel with its channel and owners
  On Error: ConfigError::Invalid under slack.channel or slack.owners
Invariants:
  - With "direct-message", the factory talks with owners[0] only, and it is the only Slack owner (AC-106)
```

#### Recorded messages (`MessageRef` in decision records, `ready.json`, conversations, `error-starts.json`)

```yaml
Type: { channel: "C…" | "D…", ts, permalink, place: {"channel": "C…"} | {"directMessage": "U…"} }
Read: a record without place reads as place = {"channel": <its channel>}
Written: always with place
Invariant: place is the Place of the adapter that posted or received the message
```

#### Slack adapter

```yaml
Contract: Slack::new(transport, bot_token, Place) + Channel
Input:
  Type: Place::Channel(String) | Place::DirectMessage(String /* member */)
  Preconditions: tokens held (otherwise the daemon builds Unconnected, as today)
Output:
  Guarantees:
    - Every MessageRef it returns has channel = its conversation ID (C… or D…) and place = its Place
    - It reads events only from that conversation, and replies, attaches and marks only MessageRefs with its Place
  On Error: ChannelError (conversation not openable now; a MessageRef in another place; Slack refusals as today)
Invariants:
  - With Place::Channel, the calls, parse results and texts equal today's
```

#### GET /setup (`SetupState`)

```yaml
Output:
  slackManifests: { channel: string, directMessage: string }   # replaces slackManifest
  slackPlace: "channel" | "direct-message" | null              # null while Slack is not chosen or the config does not read
```

#### POST /setup/check (`SetupCheck`, Slack)

```yaml
Input:
  { section: "slack", botToken, appToken, place: "channel" | "direct-message", channel: string | null, owner }
  # place absent = "channel"; with "direct-message" channel is null and unread
Output: { found: "<the ✓ line>" }
On Error: 400 { errors: { <Refusal key>: why } }   # "bot_token" for ChannelScopes, otherwise "slack" (Refusal keys)
# useChecks (Setup, and WaysRow's new connection) reads errors.slack into the ✗ line as today, and errors.bot_token into the bot token field
```

#### PUT /setup (`SetupRequest.slack`)

```yaml
Input:
  slack: { botToken, appToken, place: "channel" | "direct-message", channel: string | null, owner }
  Validation: SLACK_NEEDED by place on the client; Config::check (slack.channel / slack.owners) and Checks::slack on the server
On Error: Config::check keys as today; Checks::slack refusals by the Refusal keys ("bot_token" or "slack")
```

#### PUT settings section `slack` and the `slack` part of `ways` (`SlackSection`)

```yaml
Input:
  { place, channel: string | null, owners: string[], botToken: string | null, appToken: string | null }
  Preconditions: with "direct-message", owners holds the one member (DmPerson or OwnersRow)
On Error:
  config keys slack.channel / slack.owners as today; check refusals by the Refusal keys for the section and drafted place
```

#### GET /overview (`Overview`) and the issue page (`IssueDetail.decision`)

```yaml
Output:
  slackPlace: "channel" | "direct-message" | null    # overview only
  each wait (Waiting):
    delivered: the recorded message exists and (Slack is not chosen, or its place == slack_place(config))
    link: for a decision, the recorded message's permalink under the same condition, else null
          for a merge on GitHub, the pull request URL, unchanged
```

#### Manifests

```yaml
channel_manifest(): the 0.7.2 value (crates/integrations/src/channel/slack.rs app_manifest at v0.7.2) with oauth_config.scopes.bot exactly FR-3's list: [app_mentions:read, channels:history, groups:history, chat:write, files:write, users:read, reactions:write, files:read]
direct_message_manifest():
  features: { bot_user: as channel, app_home: { home_tab_enabled: false, messages_tab_enabled: true, messages_tab_read_only_enabled: false } }
  oauth_config.scopes.bot: [chat:write, files:read, files:write, im:history, im:write, reactions:write, users:read]
  settings: { event_subscriptions.bot_events: [message.im], interactivity on, socket_mode_enabled true, org_deploy_enabled false, token_rotation_enabled false }
```

Why each scope is needed: `chat:write` posts. `files:read` downloads an image the owner attaches to a reply (GH-163, `docs/design/slack-reply-images-design.md`). `files:write` attaches documents (M-03, M-11). `im:history` covers `message.im`, catch-up, root lookup, marked-notice search and `mark_resolved`'s read. `im:write` opens the direct message. `reactions:write` adds the ✅ (M-14). `users:read` reads the bot's and the member's names. The check compares the token's scopes with this list (Slack adapter, Check by place).

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| place | dashboard → server (setup check, setup, settings) | preserved | JSON `"channel"` / `"direct-message"` | serde `SlackPlace`, `#[serde(default)]` → Channel | ts-rs type |
| place | server → config.toml | preserved | TOML `place = "direct-message"` | serde `SlackPlace`, absent → Channel | always written on save |
| channel | dashboard → server → config.toml | transformed | JSON string or null; TOML key omitted when None | `Option<String>`, empty → None | kept while a direct message is chosen when the dashboard sends it back |
| owners[0] | config → daemon → adapter | transformed | — | `slack_place` → `Place::DirectMessage(member)` | the adapter opens `D…` from it |
| MessageRef.place | adapter → decision records, ready.json, conversations, error-starts | added | JSON `{"channel": "C…"}` / `{"directMessage": "U…"}` | serde `Place`; absent → `Channel(<channel>)` | compared with `place_in_force` (daemon) and `slack_place(config)` (server) |
| MessageRef.channel | same | preserved | JSON string `C…`/`D…` | unchanged | the conversation ID the adapter writes to |
| refusal key | server → dashboard (setup, settings) | transformed | JSON `errors` key | Refusal keys table | `bot_token`, `slack.owners` newly used where the table says |
| place | config → Overview / SetupState → dashboard | preserved | JSON `slackPlace` | selects the resume line | null without Slack |

### State Transitions and Invariants

```yaml
State Definition:
  - A wait's delivery: Unsent (no message) | Pending (message in place X)
  - A ready notice: absent | recorded (message in place X, for a ready_since)
  - Services: for place P (in force when P == slack_place(config)) | Unconnected for no place (pending save of another place)
State Transitions:
  Pending(X), in force Y ≠ X → send_decision → Pending(Y) | Pending(X) on failure, retried next pass, paused or not
  recorded(X, since = ready_since, stage ReadyForOwner), in force Y ≠ X → post_ready_notice → recorded(Y) | recorded(X) on failure, retried next pass
  recorded(X) for an issue not at ReadyForOwner or another ready_since → unchanged, never posted
  Conversation(turns undelivered, X), in force Y ≠ X → unchanged, not posted
  Services(P), config saved with Q ≠ P and marker set → Unconnected(no place) → marker cleared → Services(Q) → waits move
System Invariants:
  - The adapter replies to, attaches to and marks only messages with its own place
  - At most one place is in force; it exists only when the services were built for slack_place(config)
  - While Slack is chosen, the dashboard counts a wait delivered only when its message's place is the saved one
  - With a direct message, exactly one Slack owner
```

### UI Error State Design

| Component / Screen | Loading | Empty | Error | Partial |
|-------------------|---------|-------|-------|---------|
| Setup's Slack part | "Checking…" as today | the place's missing-field messages | the check's ✗ line, or under the bot token for `bot_token` (Refusal keys) | — |
| WaysRow's new connection | "Checking…" as today | the place's missing-field messages | the check's ✗ line, or under the bot token for `bot_token` (Refusal keys) | — |
| SlackRow / OwnersRow / WaysRow | SettingRow "Checking…" | field errors by place | under the field the key names (`bot_token`, `app_token`, `slack.owners` at DmPerson or the one-member field) where the row has that field, otherwise on the status line above the buttons with the draft kept | — |
| GlanceRow, S-02, S-06 | as today | as today | as today | a wait in a former place shows as not delivered (UI Spec) |

### Client State Design

| State Category | State | Management Method | Sync Strategy | Reset/Clear Behavior |
|---------------|-------|-------------------|---------------|----------------------|
| Server state | `slackManifests`, `slackPlace`, Settings `slack`, waits' `delivered`/`link` | existing setup/settings/overview/issue fetches | as today | — |
| Temporary state | drafted place, DmPerson member, Channel ID kept while hidden | the existing form drafts | sent on Check and save | Cancel returns to the saved values |

### UI Action - API Contract Mapping

| UI Action | API Endpoint | Request | Response | Error Contract |
|-----------|-------------|---------|----------|----------------|
| Continue (Connect) | `PUT /setup` | `slack: { place, channel, owner, botToken, appToken }` | setup state | config keys as today; `bot_token` → the bot token field; `slack` → the ✗ line |
| Check (Connect) | `POST /setup/check` | `{ section: "slack", place, channel, owner, botToken, appToken }` | the ✓ line | `bot_token` → the bot token field; `slack` → the ✗ line with "Check again" |
| Check and save (SlackRow) | settings `slack` | `SlackSection` with `place` | settings | `slack.channel`, `bot_token`, `app_token`, `slack.owners` (DmPerson) under their fields; `slack` on the status line |
| Save (OwnersRow) | settings `slack` | `SlackSection` with the saved place and channel | settings | `slack.owners` under the members field or the one-member field; `slack`, `bot_token` and `app_token` on the status line, the member draft kept |
| Check (WaysRow adding Slack, new connection) | `POST /setup/check` | `{ section: "slack", place, channel, owner, botToken, appToken }` | the ✓ line | `bot_token` → the bot token field; `slack` → the ✗ line with "Check again" |
| Save (WaysRow adding Slack) | settings `ways` | `WaysSection.slack` with `place` | settings | as today, plus `bot_token` for `ChannelScopes` and `slack.owners` (DmPerson) for `DirectMessage` |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| External | `conversations.open` fails in the daemon | `ChannelError` from a write; `run_socket` error | Writes fail and are retried on later passes as today. The socket retries with backoff. Waits keep their messages; the dashboard is unaffected, since it reads places from records | After three socket failures, the existing "Your answers and presses in Slack do not reach the factory." prerequisite |
| External | a repost of a moved wait is refused | `send_decision` / `post_ready_notice` error | the former message stays recorded; `move_waits` posts it again on each pass, paused or not | the wait shows as not delivered until Slack takes it (AC-068) |
| External | a write to a former place | write guard; `place_in_force` | refused, or not attempted | none: nothing is posted there (AC-109) |
| Internal | settings save of another place unfinished | `services_for` pending arm | `Unconnected` for no place until the marker clears | nothing posted anywhere meanwhile; waits move once the new services exist |
| Validation | direct message with several owners | `check_slack` | refused under `slack.owners` | the field's message |
| External | token lacks a scope the direct message needs | `x-oauth-scopes` in the check | refused as `DirectMessage` | the UI Spec's ✗ line, or under the member field in Settings |
| External | token still holds channel scopes | `x-oauth-scopes` in the check | refused as `ChannelScopes` | under the bot token |
| External | app cannot open the direct message | check step 3 | refused as `DirectMessage` | as above |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice, with the riskiest part first. The adapter's direct-message conversation, parsing and manifests come first, proven through contract tests. Config and the daemon wiring follow, so a hand-written direct-message config already works end to end. Then come moving waits, then setup/Settings/dashboard and docs.
**Selection Reason**: the adapter's behavior in a direct message is the premise everything else rests on. Proving it first, with Slack's documented envelopes, costs one module and settles it before any screen depends on it.

### Technical Dependencies and Implementation Order

1. **Adapter (`slack.rs`, `mod.rs`)**: `Place`, `MessageRef.place` with its legacy read, opening, write guard, direct parse rule, the two manifests, the check by place with the scope comparison and the new `SlackPart`s.
   - Technical Reason: everything else builds on it.
   - Prerequisites / Dependent Elements: none / all below.
2. **Config (`config.rs`)**: `SlackPlace`, optional `channel`, `check_slack`.
   - Technical Reason: the daemon and server read it.
   - Prerequisites / Dependent Elements: none / 3, 5.
3. **Daemon wiring (`daemon_cmd.rs`, `lib.rs`, `errors.rs`, `setup_checks.rs`)**: `slack_place`, `Option<Place>` comparisons, `place_in_force`, the narrowed pending arm of `services_for`, `channel_for`.
   - Technical Reason: a direct-message config runs end to end after this.
   - Prerequisites / Dependent Elements: 1, 2 / 4.
4. **Moving waits, the dashboard's waits and words (`owner.rs`, `conversation.rs`, `errors.rs`, `overview.rs`, `history.rs`, `session.rs`)**: `move_waits`, `post_ready_notice`'s early return, `remind_owner` by place, conversation and ✅ checks, `waits`' saved place, `pause_text`, `Overview.slack_place`.
   - Technical Reason: AC-109 and M-08 need the wiring.
   - Prerequisites / Dependent Elements: 3 / 6.
5. **Server (`setup.rs`, `settings.rs`, `api.rs`)**: request and state contracts (`SetupCheck::Slack` included), `config_of`, `apply_slack`, `check_connection`, the Refusal keys, the issue route's saved place. Generate `types.gen.ts`.
   - Technical Reason: the dashboard reads the generated types.
   - Prerequisites / Dependent Elements: 1, 2 / 6.
6. **Dashboard and docs**: the UI Spec's GH-146 passages and stories/e2e. `docs/GUIDE.md` Guide topics. The merged designs listed in Prerequisite Documents.
   - Technical Reason: last consumer.
   - Prerequisites / Dependent Elements: 4, 5 / none.

### Migration Strategy

No migration step. A 0.7.2 `[slack]` reads as a channel. The next save writes `place = "channel"`, which changes no value, so `config_changes` records nothing for it. A record written before this change has a `MessageRef` without `place`, which reads as the channel it names. That is where 0.7.2 posted it, so it stays in force while that channel is saved and moves when another place is saved. Records are rewritten with `place` only when they are next saved.

## Security Considerations

- **Authentication & Authorization**: in Slack, only `owners` are answered and counted (AC-012, AC-032). With a direct message that is the one member. The adapter reads only the direct message with that member, so no one else's messages reach the factory. The server endpoints keep the dashboard's existing local access rule.
- **Input Validation**: `place` is a closed serde enum. Member and channel IDs keep `is_slack_id`. Slack events keep the existing filters on bot messages, edits and other conversations.
- **Sensitive Data Handling**: tokens stay in held credentials (AC-013). `x-oauth-scopes` holds scope names only. The check's texts name no token. `D…` IDs are not stored in config. `MessageRef.place` holds a channel or member ID, which records already hold as `channel` and `owners`.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Slack Web API and Socket Mode | Yes (recorded transport in `slack_contract.rs`; `SlackStub` in cli tests) | external I/O, and no live workspace in the repository |
| Slack adapter in daemon tests | No | the real adapter over `SlackStub`, so conversation IDs, the guard and parsing are exercised |
| Config, daemon, server | No | the behavior under test |
| Server's Slack check in settings tests | Yes (`RecordedSlackChecks`) | the check is proven in the adapter's contract tests |

`SlackStub` gains `conversations.open` (answering a fixed `D…` per member), an `x-oauth-scopes` header on `auth.test`, per-conversation records of posts, replies, uploads and reactions, and a switch that refuses the next N posts. These are what the moved-wait and direct-message tests observe.

### Data Layer Testing Strategy

N/A. There is no database. The records touched (decisions, `ready.json`, conversations, `error-starts.json`) keep their shape, and the daemon tests read them from a temporary store.

### Integration Verification Points

Each lists its file and what it observes. The existing channel tests stay unchanged.

- **Direct message end to end** (`crates/cli/tests/owner_channel_int.rs`, through `SlackStub` and the real adapter): a decision posted in `D…`, approved by a press there, reminded in its thread. `!pause reason` without a mention pauses, and a top-level message starts a lead conversation.
- **Preview in the direct message**: `slack_contract.rs` feeds a `block_actions` envelope for Preview from `D…` and asserts `ChannelEvent::Preview`. `owner_channel_int.rs` presses Preview on an M-06 in `D…` and asserts the preview reply (`tell_preview_replies`) in that message's thread in `D…` (AC-031, AC-108).
- **Attachments in the direct message**: `slack_contract.rs` calls `attach` on a `D…` message and asserts `files.completeUploadExternal` with `channel_id` = `D…` and its `thread_ts`. `owner_channel_int.rs` posts a design approval with its Design Doc and asserts the upload in `D…`, in the decision's thread (UI Spec M-03, M-11).
- **Error notices in the direct message** (`owner_channel_int.rs`): an error start is posted in `D…`, its clear is a reply in the start's thread in `D…`, and `reactions.add` adds ✅ to the start in `D…` (AC-077, M-13, M-14).
- **A switch** from channel `C…` to the direct message, and from one member to another: a pending decision and an M-06 are posted again in the new place. The next due reminder goes to the new thread. A lead conversation's undelivered turn, an MCP resolution and an error clear post nothing in `C…` (`SlackStub` per-conversation records).
- **A switch while paused with the first repost refused** (`owner_channel_int.rs`): the halt file is present, `SlackStub` refuses the first post in `D…`. After one pass the decision is still recorded with its `C…` message and nothing is in `C…`. After the next pass, without resuming, it is posted in `D…` and recorded there (AC-068, AC-109).
- **Ready-notice eligibility** (`owner_channel_int.rs`): `ready.json` holds an entry in `C…` for an issue that has since merged, and another for an earlier `ready_since` of an issue at `ReadyForOwner` with a newer one. After a switch, neither produces a post. A matching entry for an issue at `ReadyForOwner` does (AC-068, AC-109).
- **An unfinished save of another place** (`crates/cli/src/daemon_cmd.rs` tests on `services_for`/`refresh`, and an `owner_channel_int.rs` pass): the configuration names the direct message, the pending marker is set, and the previous `C…` adapter is held. `services_for` gives `Unconnected` with no place. A pass with a due reminder and a new decision posts nothing in `C…`, and the waits keep their `C…` messages. Clearing the marker and refreshing builds the `D…` adapter, and the next pass moves the waits (AC-108, AC-109).
- **The dashboard's waits** (`crates/daemon/src/overview.rs` and `history.rs` unit tests on a temporary store): with a decision `Pending` in `C…` and a merge wait with its M-06 in `C…`, and the configuration saved with the direct message, the overview and the issue page give `delivered: false` and no Slack link, while the merge keeps its pull request link. With the saved place equal to the message's, they give the link. With Slack removed, they give the recorded message as today. A record without `place` reads as its channel (AC-049, AC-109).
- **The direct message's check** (`slack_contract.rs`): an `auth.test` whose `x-oauth-scopes` lacks `chat:write` (with `im:history` and `im:write`, so opening would pass) is refused as `DirectMessage` before any further call. One holding `channels:history` is refused as `ChannelScopes`. A full set passes to the ✓ line (AC-060, AC-107).
- **Refusal keys** (`crates/server/src/setup.rs` and `settings.rs` tests with `RecordedSlackChecks` refusing each part): `POST /setup/check` with the direct message's payload (`place`, `channel: null`) reaches the check, and each refusal is answered under the key in the Refusal keys table for setup, `slack` and `ways`, by place. With a channel, every key equals today's except `AppToken` in Settings `slack`, which is `app_token` in both places; a SlackRow save switching from a direct message to a channel with the app-level token refused is answered under `app_token` (AC-060, AC-106, AC-107).
- **Dashboard** (Storybook play tests): Setup's check and WaysRow's new connection's check show a `bot_token` refusal under the bot token field and a `slack` refusal on the ✗ line (one test owns this through `useChecks`/`SlackPart`, the other caller keeps one representative case); SlackRow shows `app_token` under the app-level token field; OwnersRow shows `bot_token` on the status line with the member draft kept; SlackRow, WaysRow and OwnersRow show `slack.owners` under DmPerson or the one-member field with focus on it (UI Spec visual checks 24 to 28).
- Removing Slack and adding it back with the same place posts nothing again.
- `services_for` rebuilds when only the place or the direct-message member changes (`daemon_cmd.rs` tests).

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: with a channel, Slack calls, parse results, manifest, refusal keys and texts equal today's, except the app-level token's refusal in Settings `slack`, answered under `app_token` (Refusal keys). With a direct message, each AC-108 action (commands, talk, approval, Preview, attachments, reminders, error notices) yields the same `ChannelEvent` or post as its channel counterpart, in the direct message's conversation only. After a change of place, AC-109's postconditions hold for every wait the owner-wait projection holds, while paused and through a refused repost, and the dashboard reads a former place's message as not delivered from the save on.
- **Verification method**: adapter contract tests (the channel manifest's scopes equal to FR-3's list, the exact direct-message manifest, envelope → `Raw`, check steps by place). Daemon integration tests through `SlackStub` (Integration Verification Points). Config and server unit tests. Dashboard stories and e2e for the UI Spec's visual checks 24 to 28.
- **Verification timing**: adapter tests with step 1. The end-to-end direct message and the unfinished save after step 3. Moving and the dashboard's waits after step 4. Refusal keys after step 5.

### Early Verification Point

- **First verification target**: the adapter built for `Place::DirectMessage` over `SlackStub`, fed Slack's documented `message.im` envelopes (`channel_type: "im"`, `channel: "D…"`) for `!pause x`, `<@BOT> !resume`, top-level text, a reply in a decision's thread, and a plain reply in an M-08's thread.
- **Success criteria**: `Command{pause,"x"}`, `Command{resume}`, `Said{mentioned: true}`, `Reply{decision}`, and for the M-08 reply the same event a channel's plain reply there gives (no work effect). Posts go to `D…` after one `conversations.open`, and a reply to a `C…` thread is refused.
- **Failure response**: if Slack's documented event shape cannot carry these (for example, no `channel` in `message.im`), return to this design's parsing and conversation sections before building config or screens on them.

### Output Comparison

- **Comparison input**: the existing channel envelopes and calls in `crates/integrations/tests/slack_contract.rs` and `crates/cli/tests/owner_channel_int.rs`, run with `Place::Channel(C…)`.
- **Expected output fields**: `Raw` and `ChannelEvent` values, Web API methods and bodies, the manifest JSON, the check texts.
- **Diff method**: the existing assertions pass unchanged. The channel manifest is compared field by field with the 0.7.2 literal, except its bot scopes, which equal FR-3's list.
- **Transformation pipeline coverage**: Socket Mode frame or history message → `message_event` (filters, mention, command) → `Raw` → `event_of` → `ChannelEvent`. The channel path is covered by the unchanged tests, and the direct path by the new envelope tests above.

## Design Boundaries

- **Intentional limitations**:
  - Lead conversations started in a former place are not moved. Their undelivered turns stay unposted (UI Spec, Moving between places).
  - Messages already in a former place are left as they are: no resolution, no ✅ (UI Spec).
  - Switching back from a direct message to a channel checks the channel as today. Direct-message scopes a token keeps are not refused, since the UI Spec keeps the channel's check as it is.
  - A direct message talks with exactly one member. No group direct message, and no message to each owner (the owner's answer, "(a) One owner.").
- **Existing extension points used**: the `Channel` trait (consumer: the daemon), `services_for` rebuild (consumer: `Daemon::replace_services_for_channel`), `send_decision`/`post_ready_notice` (consumer: `move_waits`), and `overview::waits` (consumers: `move_waits`, `remind_owner`, the overview, the issue page, the session).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| `messages_tab_read_only_enabled: false` might not be the value that lets the owner write to the app (the manifest reference describes it ambiguously) | Medium: the owner could not send commands or talk with the lead in the direct message | Low | The value is one literal in `direct_message_manifest()`, asserted by its test. Confirm it when the app is first created from the manifest (GUIDE's direct-message setup), and flip the literal if Slack shows the Messages tab read-only |
| Slack's `message.im` payload differs from the documented one used in the contract tests | Medium | Low | The early verification point uses the documented shape. `catch_up` reads through the same parser, so a live mismatch shows in both paths and is fixed in one function |

## References

- Slack: https://docs.slack.dev/reference/events/app_mention, https://docs.slack.dev/reference/events/message.im, https://docs.slack.dev/reference/methods/conversations.open, https://docs.slack.dev/reference/methods/conversations.history, https://docs.slack.dev/authentication/installing-with-oauth, https://docs.slack.dev/reference/app-manifest
- Owner's answers: `GH-146-spec-127` ("(a) One owner."), `GH-146-prd-129`, `GH-146-prototype-130`, `GH-146-prototype-131`
