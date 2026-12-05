# Error Clear in Its Start's Thread Design Document

## Overview

When an error clears, the factory posts its clear notice (M-14) as a reply in the thread of the message that announced the error. That message is M-13, or M-08 for an error that paused the factory. The factory then adds a ✅ reaction to that message and leaves its text as posted. Each error notice gets one attempt when its delivery comes: the start, the clear and the clear's ✅. No notice is posted again after Slack refuses it or its answer is lost. The owner asked for this (`sources/answers/GH-55-spec-39.md`). So error notices no longer carry the marker that guarded against a repeat. The marker stays for the ready-to-merge notice (M-06), whose one-message guarantee across a lost answer or a restart is a separate contract (`docs/design/owner-reminder-threads-design.md`, AC, The record of a wait). When a start is told, the daemon keeps where its message is in its isolated directory (`error-starts.json`), and that is how the clear finds the thread.

### Referenced UI Spec

- UI Spec path: `docs/ui-spec/oven-spring-ui-spec.md` (Slack Messages: M-08, M-13, M-14 and Delivery; Vocabulary, Events: Told, Waiting for Slack, Not told). This change updates those rows and paragraphs (Implementation Order, step 4).

## Background and Context

### Prerequisite ADRs

- `docs/adr/ADR-0004-slack-socket-mode-channel.md`: the `Channel` trait's operations are the factory's, not Slack's. The trait gains `mark_ended` ("show on a message that the matter it opened is over"), a factory-level operation like the existing `mark_resolved`. It does not gain a Slack-shaped `react` call. Which channel a thread may be used in stays inside the Slack adapter.
- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: error state is derived from `events.jsonl`. The start's message is kept in one record in the isolated directory, `error-starts.json`, where the ready notices' messages are already kept. Agents can write `events.jsonl` (ADR-0006: OpenCode launches receive the state root), and the clear replies to that message and reacts on it with the daemon's token. ADR-0007 has such an outward target come from the daemon, not from a file an agent can write.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the daemon makes every external write. The reply and the reaction are made from the daemon's delivery pass.

### External Resources Used

| Resource (project-tier label) | Feature-specific identifier | Notes |
|-------------------------------|-----------------------------|-------|
| Slack Web API (no project-tier file; `crates/integrations/src/channel/slack.rs` `API`) | `chat.postMessage` (`thread_ts`), `reactions.add` (`channel`, `timestamp`, `name: white_check_mark`); bot scope `reactions:write` | https://docs.slack.dev/reference/methods/chat.postMessage/, https://docs.slack.dev/reference/methods/reactions.add/ |

### Requirement Convergence

Source: the requirements output `20261129-114836-requirements-GH-55.json` (no PRD for this Medium change), and the owner's answers `sources/answers/GH-55-spec-34.md`, `GH-55-spec-38.md` and `GH-55-spec-39.md`, all in the factory's state directory.

- **Outcome**: When an error clears, the owner reads the clear as a reply in the thread of the message that announced it, and that message carries a ✅, so the channel shows which errors are still going on.
- **Requirements (GH-55 "Wanted", as the owner's answers leave it)**:
  - An error's clear is a reply in the thread of the message that announced the error.
  - Once the error clears, that message carries a ✅ reaction, so the channel shows which errors are resolved. Its text stays as it was posted.
  - If no start message was posted (for example, notices were off when the error started), the clear is still sent.
  - A Slack app without the reaction permission still receives every notice. Only the ✅ is missing.
  - "The factory posts each error notice, start or clear, with a single attempt when it happens. GH-55's line about a lost answer goes with it." (GH-55-spec-39.md, Answer). The owner also said: "I don't need an error notice resent after Slack refuses it, or protected against a repeat when Slack's answer is lost". So GH-55's line "Each start and each clear is still sent once, including when Slack accepts a message but its answer is lost" is withdrawn. The existing error-notice design is revised to match (`docs/design/events-and-error-notices-design.md`, Delivery).
  - "The :white_check_mark: is part of the error notices, not a feature of its own, so the notices switch governs it the same way it governs the rest of the notice." (GH-55-spec-34.md, Answer). So an error that clears while notices are off gets no reply and no ✅. Because the ✅ is part of the notice, it also gets the single attempt.
  - "Keep the :white_check_mark:, as GH-55 says." (GH-55-spec-38.md, Answer). So the message is not edited with a resolved line.
- **Non-Goals**: None stated by the owner. GH-55-spec-34.md, scope item 1, records the reading the owner passed:
  - no setup-page warning for a missing reaction permission;
  - no change to the notices switch;
  - the clear's wording unchanged;
  - the reply not also sent to the channel.
- **Left open by the owner**: None.

### Standards and Assumptions

#### Applicable Standards

- [x] Rust offline quality gate: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`, `cargo test --workspace`, `cargo deny check`, `cargo machete` `[explicit]`. Source: `.github/workflows/ci.yml:33-40`
- [x] Dashboard checks (type check, lint, unit and story tests) for the changed `EventLine` wording `[explicit]`. Source: `.github/workflows/ci.yml` (dashboard job), `dashboard/package.json`
- [x] Error state comes from `events.jsonl` lines alone, and old lines are not rewritten `[explicit]`. Source: `crates/daemon/src/errors.rs:1-5`; `docs/design/events-and-error-notices-design.md` (Design Boundaries)
- [x] Notice text and every failure text logged from Slack are masked with the held credentials `[explicit]`. Source: `crates/daemon/src/errors.rs:582-590,641-647`
- [x] TypeScript types for API shapes are generated from Rust with ts-rs (`dashboard/src/api/types.gen.ts`) `[implicit]`. Evidence: `crates/daemon/src/events.rs:147` (`NoticeState`), `dashboard/src/api/types.gen.ts:402`. Confirmed: Yes

#### Assumed Behaviors

- [x] `chat.postMessage` with `thread_ts` set to a channel message's `ts` posts a reply in that message's thread, and without `reply_broadcast` it is not also shown in the channel. Evidence: chat.postMessage docs (`thread_ts`, `reply_broadcast`); the factory already posts thread replies this way (`slack.rs:645-659` `post_replies`). Confirmed: Yes
- [x] `reactions.add` needs the `reactions:write` bot scope and answers `missing_scope` without it. Evidence: https://docs.slack.dev/reference/methods/reactions.add/ (Required scopes; Errors). Design effect: an app installed before this change gets every notice and no ✅ until the scope is added and the app reinstalled. Confirmed: Yes
- [x] An error notice is one Slack piece, so `post_notice` makes exactly one `chat.postMessage` for it and no follow-up reply. Evidence: `docs/design/events-and-error-notices-design.md` (Standards and Assumptions: notice texts are bounded far below `MARKDOWN_MAX`); `slack.rs` `pieces`. This holds for M-08 too because its pause reason is masked and cut to 300 bytes where the M-08 is built (`errors.rs`, `started_text`), so a reason recorded whole by any version, one waiting at the upgrade included, posts as one piece. Design effect: a threaded clear is one reply. Confirmed: Yes
- [x] A start message is in the channel its recorded `channel` names. The owner can move the factory to another channel later (`slack.channel` in `config.toml`). Evidence: `MessageRef` carries `channel` (`crates/integrations/src/channel/mod.rs:6-11`); `crates/core/src/config.rs:298`. Design effect: the clear is threaded only in the channel in force (Selected Design, step 5). Confirmed: Yes

#### Quality Assurance Mechanisms

- [x] Rust offline quality gate. Enforces: format, lint (`-D warnings`), all workspace tests, deny, machete. Config: `.github/workflows/ci.yml:33-40`. Covers: project-wide. Status: `adopted`
- [x] Slack adapter contract tests over the `Recorded` fake transport. Enforces: the exact Web API requests. Config: `crates/integrations/tests/slack_contract.rs`. Covers: `crates/integrations/src/channel/slack.rs`. Status: `adopted`
- [x] Error integration tests: the daemon over the real Slack adapter on `SlackStub`. Enforces: delivery order, the switch, M-08, `events.jsonl` lines. Config: `crates/cli/tests/errors_int.rs`, `crates/cli/tests/support/slack_stub.rs`. Covers: `crates/daemon/src/errors.rs` with the adapter. Status: `adopted`
- [x] Events endpoint contract test. Enforces: told states in `GET /api/v1/events`. Config: `crates/cli/tests/errors_int.rs` (`the_events_endpoint_lists_…`), `crates/cli/tests/dashboard_int.rs`. Status: `adopted`
- [x] Events stories. Enforces: told-line wording. Config: `dashboard/src/app/events/EventsView.stories.tsx`. Status: `adopted`

### Problem to Solve

An error's start (M-13, or M-08 for a CLI error) and its clear (M-14) are two unrelated top-level messages. With more than one error going on, the owner matches them by wording, and the start message never shows whether its error is still going on.

### Current Challenges

- `Slack::post_notice` posts every error notice at top level (`slack.rs:876-892`). The told line keeps only the time Slack took the message (`errors.rs:571-579`, `time_of_ts`), not its `ts`. So nothing tells the clear which message to reply to.
- Delivery retries a refused notice on every pass and guards each post with a channel-history lookup for its marker (`errors.rs:550-595`; `slack.rs:700-733`). The owner no longer wants either behavior (GH-55-spec-39.md). A history lookup cannot see thread replies, so that guard would also need a thread lookup for a threaded clear. Finding I001 showed that no reliable thread lookup exists without an unverified Slack behavior.
- The manifest lacks `reactions:write` (`slack.rs:355-370`).
- The Events page's "Waiting for Slack" line promises "It is sent once Slack accepts messages again." (`dashboard/src/app/events/EventLine.tsx:83`). That stops being true.

### Requirements

#### Functional Requirements

- FR-1: A clear whose start message was told in the channel in force is posted as a reply in that message's thread. It is not also sent to the channel, and its wording is unchanged.
- FR-2: After that attempt, the start message gets one attempt at a ✅ (`white_check_mark`) reaction. Its text and blocks are not changed.
- FR-3: A clear whose start has no told message in the channel in force is posted at top level, as today.
- FR-4: Each M-13, M-14, M-08 for a CLI error, and ✅ gets one attempt. A refusal or lost answer records the notice as not told and does not hold any other notice. A failed ✅ does not change the clear's told state.
- FR-5: While notices are off, neither the reply nor a ✅ is sent. M-08 is unaffected, as today.
- FR-6: New Slack apps created from the manifest have `reactions:write`.
- FR-7: The Events page tells a notice whose attempt failed apart from one not yet attempted, without promising a resend.

## Acceptance Criteria (AC) - EARS Format

### Clear in the start's thread, with ✅

- [ ] **When** an error whose M-13 was told clears while notices are on, the system shall post one M-14, unchanged in wording, with `thread_ts` equal to that M-13's `ts` and no `reply_broadcast`. It shall then make one `reactions.add` call with `name: white_check_mark` and that M-13's channel and `ts`, and make no `chat.update` on it.
- [ ] **When** an agent CLI error whose M-08 was told clears while notices are on, the system shall post its M-14 in that M-08's thread and add the ✅ to that M-08.
- [ ] **When** an error starts and clears before the next delivery pass, the system shall post the M-13 and then the M-14 in the M-13's thread in that one pass.
- [ ] **If** the error's start has no told message (notices were off, it was dropped, its attempt failed, or it was told by the previous version), **then** the system shall post the M-14 once at top level and make no `reactions.add` call.
- [ ] **If** the start was told in a place other than the one in force (another channel, or a direct message; `docs/design/slack-direct-message-design.md`), **then** the system shall post the M-14 at top level in the place in force and attempt no ✅ on the start.

### Single attempt

- [ ] **If** Slack refuses an M-13, M-14 or M-08, or Slack accepts it but its answer is lost, **then** the system shall append `error-notice` with `outcome: "failed"`, log one `channel-error` naming the notice, and not post that notice again in later passes or after a restart. The notices after it in the same pass shall still be attempted, in order.
- [ ] **If** a notice's outcome line cannot be appended, **then** the system shall not attempt that notice again while the daemon runs. Only after a restart may it be attempted once more, the same as when the daemon stops between Slack taking the post and its outcome line.
- [ ] **If** `reactions.add` fails (no answer, `missing_scope`, or any other error), **then** the system shall log one `channel-error` and not try the ✅ again. The M-14's recorded outcome shall stay as it was, and the notices after it shall still be attempted.
- [ ] **When** an error line's notice attempt failed, the Events page shall show "Not told: Slack did not confirm the message." on that line. **While** its attempt has not been made yet, it shall show "Not told yet."

### Notices switch

- [ ] **While** error notices are off, **when** an error clears (including an agent CLI error whose M-08 was told), the system shall post no reply and make no `reactions.add` call.

### Manifest

- [ ] (ubiquitous) The Slack app manifest shall ask for the bot scope `reactions:write` in addition to its current scopes.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/integrations/src/channel/mod.rs` (`Notice`, `NoticeMarker`, `Channel`, `Unconnected`) | `Notice.thread` added beside `Notice.marker`, which stays for M-06; `Channel::mark_ended` |
| Existing | `crates/integrations/src/channel/slack.rs` (`post_notice`, `marked_message`, `app_manifest`) | Threaded post; the marker lookup stays for marked notices (M-06), and error notices carry no marker; `mark_ended`; scope |
| Existing | `crates/daemon/src/errors.rs` (`Occurrence`, `Waiting`, `Errors::apply`, `Live`, `deliver_error_notices`, `notice_of`) | Single attempt; the start's message kept in `error-starts.json` for its clear; the ✅ attempt |
| Existing | `crates/daemon/src/owner.rs`, `crates/daemon/src/sprint.rs` | `Notice` literals gain `thread: None` |
| Existing | `crates/daemon/src/events.rs` (`told`, `Notices::of`, `NoticeState`) | `Failed` state from `outcome: "failed"` |
| Existing | `dashboard/src/app/events/EventLine.tsx`, `dashboard/src/api/types.gen.ts`, `dashboard/src/fixtures/events.ts`, `dashboard/src/app/events/EventsView.stories.tsx` | Told-line wording for `waiting` and `failed` |
| Existing | `crates/integrations/tests/slack_contract.rs`, `crates/cli/tests/support/slack_stub.rs`, `crates/cli/tests/support/recording.rs`, `crates/cli/tests/errors_int.rs` | Contract and integration cases; stub `reactions.add`; recording channel `mark_ended` |
| Existing | `docs/ui-spec/oven-spring-ui-spec.md` | Placement, delivery and told-line wording |
| Existing | `docs/design/events-and-error-notices-design.md` | Revised in this design step: single attempt, no marker on error notices (GH-55-spec-39.md) |

### Integration Points

- **Integration Target**: `Channel::post_notice` and `Channel::mark_ended` on Slack, called by `Daemon::deliver_error_notices`.
- **Invocation Method**: `post_notice` is called as today. A cleared notice's `Notice.thread` carries its start's `MessageRef`. `mark_ended(<start's MessageRef>)` is called after the clear's attempt.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/daemon/src/errors.rs:550-595` `deliver_error_notices` | Order, drop rule, refusal stop, `refused_notices`, told line. Becomes one attempt per notice |
| `crates/daemon/src/errors.rs:180-260` `Errors::apply` | Folds lines into open errors and waiting notices. Unchanged: the start's message is kept outside `events.jsonl` |
| `crates/daemon/src/errors.rs:604-657` `notice_of` | Builds the `Notice` and its marker. An error notice gets no marker, and `thread` comes in |
| `crates/daemon/src/errors.rs:739-746` `time_of_ts` | Told `at` keeps whole seconds only, so the `ts` itself must be recorded |
| `crates/daemon/src/events.rs:535-575` `told`, `Notices::of` | Told state from `error-notice` lines. Gains `failed` |
| `crates/integrations/src/channel/slack.rs:612-659` `post`, `post_replies` | Thread posting with `thread_ts`. Reused by the threaded clear |
| `crates/integrations/src/channel/slack.rs:700-733,876-892` `marked_message`, `post_notice` | The marker lookup, which error notices no longer use; M-06 still does |
| `crates/integrations/src/channel/mod.rs:166-167,227-229` `mark_resolved` | Precedent for a factory-level "mark" operation on `Channel` |
| `crates/integrations/src/channel/slack.rs:117-123` `message_event` | The factory's own messages (with `bot_id`) are ignored as input |
| `crates/cli/tests/errors_int.rs:212,303,879,1004` | Tests of retry and lost-answer behavior that change with the single attempt |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/daemon/src/errors.rs:deliver_error_notices | Where the clear goes, and its once-only guarantee | transform | The clear goes in its start's thread when the start was told in the channel in force, else top-level. The once-only guarantee across a lost answer is removed by the owner's answer (GH-55-spec-39.md): each notice gets one attempt, so no lookup in history or in the thread is made | crates/daemon/src/errors.rs:550-595; crates/integrations/src/channel/slack.rs:700-733,876-892; crates/cli/tests/support/slack_stub.rs:history_page (filters out messages with thread_ts) |
| crates/daemon/src/errors.rs:Errors::apply | Knowing at delivery time whether the start was posted, and where | transform | When a start's post returns, its `MessageRef` is written to the isolated `error-starts.json` under `<key>@<since>`. Delivery reads it for the clear. A start told by the previous version has no entry, so its clear goes top-level. Old lines are not rewritten | crates/daemon/src/errors.rs:203-209 (error-notice only removes the Waiting), 571-579 (told line keeps at = time_of_ts(ts)), 739-746 (time_of_ts keeps whole seconds only) |
| crates/daemon/src/errors.rs:deliver_error_notices:notices-switch | Notices switch governs reply and ✅ | preserve | The existing drop of a waiting M-14 while off also prevents the reply, and the ✅ is attempted only after a clear's attempt, so a dropped clear gets no ✅. That holds for an M-08 told while on too, as the owner answered | crates/daemon/src/errors.rs:131-137 (Waiting::pauses), 412-418 (cli start notice "pause"), 554-561; sources/answers/GH-55-spec-34.md (Answer) |
| crates/integrations/src/channel/slack.rs:app_manifest | reactions:write scope and existing installs | transform | The manifest adds `reactions:write`. Existing installs get every notice without the ✅. `docs/GUIDE.md` is unchanged: its setup steps create the app from this manifest, which now carries the scope, and the step for an existing app belongs in the release notes of the version that ships it | crates/integrations/src/channel/slack.rs:355-370; crates/integrations/tests/slack_contract.rs:860-880 (asserts the scope list); crates/server/src/setup.rs:308 (setup page serves this manifest); docs/GUIDE.md:59-67 (setup steps; lists no bot scopes) |
| crates/daemon/src/errors.rs:deliver_error_notices:refusal | A failed reaction and the stop-on-refusal rule | transform | The stop-on-refusal rule and the in-memory `refused_notices` set are removed: a refused notice is recorded `failed` and the pass goes on to the next notice. A failed ✅ is logged once and changes no recorded outcome | crates/daemon/src/errors.rs:551-552,582-592; crates/integrations/src/channel/mod.rs:157-159 (ChannelError is a plain String); crates/integrations/src/channel/slack.rs:595-611 (call maps a not-ok answer to "Slack <method>: <error>"), 463-468 (check_setup precedent: e.0.ends_with("not_in_channel")) |
| crates/daemon/src/events.rs:told | Events page told state reads error-notice lines | transform | `told` reads `outcome: "failed"` as a new `Failed` state. `waiting` now means not attempted yet, and its words drop the resend promise. `told` and `off` are unchanged | crates/daemon/src/events.rs:110-155,535-572; docs/ui-spec/oven-spring-ui-spec.md:373 (Told vocabulary) |
| crates/integrations/src/channel/slack.rs:message_event | Threads on Error messages and inbound events | preserve | The factory's reply has `bot_id` and is dropped by the parser. An owner's reply in an Error message's thread stays `ChannelEvent::Said` | crates/integrations/src/channel/slack.rs:117-123 (messages with bot_id are ignored); crates/integrations/src/channel/mod.rs:136-142 (ChannelEvent::Said for replies in threads whose root carries no decision) |
| docs/ui-spec/oven-spring-ui-spec.md:M-13,M-14,Delivery | Documents that state message placement | transform | The UI Spec's M-14 row, the M-08/M-13 paragraph, Delivery, the AC-077 row note and the Told/Waiting vocabulary rows are updated. The events design is revised in this design step. PRD AC-077 and AC-078 hold as written | docs/ui-spec/oven-spring-ui-spec.md:506-512; docs/design/events-and-error-notices-design.md:383-405 (Delivery, Notice text), 114 (AC: while off, no M-13/M-14), 786-799 (Design Boundaries); docs/prd/events-and-error-notices-prd.md:35 (AC-077 says nothing about placement) |

## Design

### Change Impact Map

```yaml
Change Target: error notice delivery (M-13, M-14, M-08 for CLI errors) and the clear's ✅ on Slack
Direct Impact:
  - crates/integrations/src/channel/mod.rs: Notice gains thread beside marker (NoticeMarker stays for M-06); Channel gains mark_ended; Unconnected implements it
  - crates/integrations/src/channel/slack.rs: post_notice threads a notice whose thread is in the channel in force; the marker lookup stays for marked notices; mark_ended (reactions.add); manifest scope
  - crates/daemon/src/errors.rs: deliver_error_notices keeps each told start's message in the isolated error-starts.json and prunes it once its clear no longer waits; one attempt per notice and one ✅ attempt per clear; Live.refused_notices removed; notice_of builds no marker and sets thread
  - crates/daemon/src/lib.rs: the daemon keeps the Slack channel its services were built for (`services_channel`, set by `new` and `replace_services`)
  - crates/daemon/src/owner.rs, sprint.rs: Notice literals use thread: None
  - crates/daemon/src/events.rs: NoticeState::Failed
  - dashboard: types.gen.ts (generated), EventLine.tsx wording, fixtures and stories
  - crates/integrations/tests/slack_contract.rs, crates/cli/tests/support/slack_stub.rs and recording.rs, crates/cli/tests/errors_int.rs
Indirect Impact:
  - Slack placement of M-14 (UI Spec, events design)
  - events.jsonl: error-notice gains outcome failed; channel-error for an error notice names it by notice instead of marker
  - isolated error-starts.json: new
  - Existing Slack apps lack reactions:write until reinstalled (no ✅, notices unaffected)
No Ripple Effect:
  - M-13 and M-08 text, the notices switch and its setting
  - Other notices (ready-to-merge, preparation, reminder, waiting-for-issues, announce_pause): posted as today, top-level
  - Decisions, their metadata and decision_of
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `Notice { kind, issue, text, preview, marker: Option<NoticeMarker> }` | `Notice { kind, issue, text, preview, marker, thread: Option<MessageRef> }` | Yes | Every literal adds `thread: None`; behavior unchanged for them |
| `NoticeMarker { id, recorded }` | Unchanged | No | Error notices pass `marker: None`; M-06 (`owner.rs`, `post_ready_notice`) keeps its marker |
| `Channel` | Plus `fn mark_ended(&self, m: &MessageRef) -> Result<(), ChannelError>` | No | Implemented by `Slack`, `Unconnected` (the "not connected" `Err`, like its other sends) and `RecordingChannel` |
| `error-notice` told line | Unchanged | No | The start's message is kept in `error-starts.json`; a `message` on a line is not read |
| — | isolated `error-starts.json`: `{"<key>@<since>": MessageRef}` | No | New; no entry gives no thread |
| `error-notice` `outcome: "told" \| "dropped"` | Plus `"failed"` | No | `Errors::apply` removes the waiting notice for any outcome, as today; `events.rs` maps it to `Failed` |
| `channel-error {marker, error}` for an error notice | `channel-error {notice, error}` | No | Listed as today ("Slack did not accept a message: …"); the vocabulary reads only `error` |
| `NoticeState = told \| waiting \| off` | Plus `failed` | No | ts-rs regenerates the TS union; `EventLine` words it |
| `app_manifest()` scopes | Plus `reactions:write` | No | Additive |

### Architecture Overview

The daemon's delivery pass keeps its place in `tick` and its order. It walks the waiting notices derived from `events.jsonl`. For each notice it drops it (while off), or makes one attempt and appends one outcome line. When a start is told, delivery keeps where its message is in the isolated `error-starts.json`. The clear reads it there and asks the channel to post in that thread and then mark that message ended. Which channel a thread may be used in, and the Slack calls, stay in the Slack adapter (ADR-0004).

### Data Flow

```
Start told:   isolated error-starts.json["<key>@<since>"] = {channel, ts, permalink}
              then error-notice {failure{key,since}, phase: started, outcome: told, at}
Clear:        error-cleared {failure{key,since,notice: waiting}, count, …}
                └─ Errors::apply: Waiting{key, since, Cleared, line}

deliver_error_notices (each waiting notice, in order):
  notices off and not M-08 -> error-notice {outcome: dropped}                      (no post, no ✅)
  otherwise -> notice_of -> Notice{kind, text (masked), marker: None, thread: error-starts.json["<key>@<since>"] for a clear}
            -> Slack::post_notice
                 thread is Some(t) and t.place == place in force -> chat.postMessage {channel, thread_ts: t.ts, text, blocks}
                 else                                                -> chat.postMessage {channel, text, blocks}   (as today, without metadata)
            Ok(m)  -> for a start, error-starts.json["<key>@<since>"] = m; error-notice {outcome: told, at: <m.ts as RFC 3339>}
            Err(e) -> error-notice {outcome: failed, at: now}; channel-error {notice: "<key>@<since>/<phase>", error: masked e}
            phase Cleared and thread is Some(t) and t.place == place in force -> Channel::mark_ended(t) -> reactions.add {channel: t.channel, timestamp: t.ts, name: white_check_mark}
                 Err(e) -> channel-error {notice: "<key>@<since>/cleared", error: masked e}
  after the walk -> error-starts.json keeps only the entries of open errors and waiting clears
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Single attempt | `errors.rs::deliver_error_notices` | Retry each pass, stop on refusal, marker lookup | One attempt, `failed` outcome, pass continues | Code path | errors_int: refused and lost-answer notices recorded `failed`, not reposted after a restart; a later notice still posted |
| Start's message | `errors.rs::Errors::apply` | Told line keeps `at` only | Told line's `message` kept to the clear | Line field | errors_int: M-14 lands in the start's thread, including start and clear in one pass |
| Threaded post | `slack.rs::post_notice` | Marker lookup, top-level post with metadata | `thread_ts` when `thread` is in the channel in force; no metadata | `Notice.thread` | slack_contract request bodies |
| ✅ | `errors.rs::deliver_error_notices` → `slack.rs::mark_ended` | — | `reactions.add` once after the clear's attempt | an `error-starts.json` entry | slack_contract request; errors_int (ok, missing_scope) |
| Told state | `events.rs::told` → `EventLine.tsx` | told / waiting / off | Plus failed; waiting reworded | `outcome` value | errors_int Events endpoint; EventsView stories |
| Manifest | `slack.rs::app_manifest` | 6 scopes | Plus `reactions:write` | — | slack_contract manifest test |

### Main Components

#### `Notice.thread` (`crates/integrations/src/channel/mod.rs`)

- **Responsibility**: name the message whose thread a notice belongs in.
- **Interface**: `thread: Option<MessageRef>`. Doc comment: "The message whose thread this notice goes in, when the channel still posts where that message is; otherwise the notice is posted on its own."
- **Dependencies**: read only by `Slack::post_notice`.

#### `Channel::mark_ended` (`crates/integrations/src/channel/mod.rs`)

- **Responsibility**: show on a message that the matter it opened is over, leaving its content as posted.
- **Interface**: `fn mark_ended(&self, m: &MessageRef) -> Result<(), ChannelError>`. Doc comment: "Shows on the message that the matter it opened is over, without changing its content."
- **Dependencies**: called only by `deliver_error_notices`.

#### `Slack::post_notice` and `Slack::mark_ended` (`crates/integrations/src/channel/slack.rs`)

- **Responsibility**: `post_notice` posts a notice, in `thread`'s thread when that message is in the channel in force. `mark_ended` adds the ✅ to a message.
- **Interface**: signatures as above; `post_notice` returns the posted message (the reply, in the threaded case).
- **Dependencies**: `chat.postMessage`, `chat.getPermalink`, `reactions.add`.

#### `Errors` and `Daemon::deliver_error_notices` (`crates/daemon/src/errors.rs`)

- **Responsibility**: derive the open errors and waiting notices from `events.jsonl`, including where a told start is, and deliver or drop each waiting notice once, in order.
- **Interface**: `error-starts.json` in the isolated directory, a map from `<key>@<since>` to `MessageRef`, read and written only by `deliver_error_notices`.
- **Dependencies**: `Channel::post_notice`, `Channel::mark_ended`.

### Selected Design

1. **One attempt per notice.** `deliver_error_notices` walks `Errors::waiting` in order. While Slack is not among the owner's chosen ways, this rule comes first: every waiting notice, M-08 included, gets `error-notice {outcome: "not-due"}`, unattempted, and no ✅ is added (`docs/design/talk-with-the-factory-design.md`; `docs/design/events-and-error-notices-design.md`, Delivery); the rest of this step applies while Slack is chosen. While notices are off, a waiting M-13/M-14 gets `error-notice {outcome: "dropped"}`, as today, and a waiting M-08 is still attempted. Every other waiting notice is attempted once:
   - `Ok(message)` appends `error-notice {failure: {key, since}, phase, outcome: "told", at: <message ts as RFC 3339>}`. For a start, the returned `MessageRef` is first written to `error-starts.json` (step 3).
   - `Err(e)` appends `error-notice {failure: {key, since}, phase, outcome: "failed", at: <now>}`. It then logs `channel-error {notice: "<key>@<since>/<phase>", error: <e masked and cut>}`. The pass goes on to the next notice.

   For each notice the order is: the post, then the ✅ for a cleared notice (step 6), then its outcome line, then its `channel-error` lines. `record_notice` applies the outcome line to the daemon's `Errors` first and then appends it, because the attempt has already happened. When the append fails, the error propagates as a store failure, as today (the pass fails, and two failing passes pause the factory). The notice no longer waits in this run, so later passes do not attempt it again. The line is missing from `events.jsonl`, so only the fold rebuilt at a restart finds that notice waiting. It then gets one more attempt: the same residual as a stop between Slack taking the post and its outcome line (Error Handling).

   `Errors::apply` already removes a waiting notice on any `error-notice` line, so nothing waits after its attempt. The `refused` flag and `Live.refused_notices` are removed. Each notice is attempted once, so a refusal is logged once without tracking. The order still holds, because nothing is attempted twice. A notice recorded but not yet attempted when the daemon stops is still waiting in the lines, and it gets its one attempt on the first pass after the restart.
2. **No marker on error notices.** `notice_of` builds no marker, so an error notice is posted without metadata and with no history read. `NoticeMarker`, `Notice.marker` and `Slack::marked_message` stay: the ready-to-merge notice (M-06) keeps one message across a lost answer or a restart with them (`docs/design/owner-reminder-threads-design.md`, AC, The record of a wait), a guarantee the owner's answer on error notices does not change.
3. **The start's message.** When a start's post returns `Ok(message)`, `deliver_error_notices` writes `message` to `error-starts.json` in the isolated directory under `<key>@<since>`, then appends the told line. A failed write is reported after the told line, so the start is not attempted again; its clear then goes top-level. A clear reads its start's entry when its turn comes, so a start told earlier in the same pass is found. After the walk, entries are kept only for an error still open or a clear still waiting, so nothing is left once the clear was attempted or dropped. A start told by the previous version, or one whose attempt failed, was dropped or was off, has no entry, and its clear has no thread.

   The record is not on the told line because agents can write `events.jsonl`: a line naming any message the bot can reach would choose what the daemon replies to and reacts on (ADR-0007).
4. **The clear's notice.** `notice_of` takes the thread from step 3 for a cleared notice, and `None` for a start. The texts are unchanged.
5. **Threaded post.** `Slack::post_notice` builds today's body without metadata. When `n.thread` is `Some(t)` and `t.place` equals the adapter's place (a channel, or the direct message with the saved member; `docs/design/slack-direct-message-design.md`, Slack adapter), it adds `"thread_ts": t.ts`, with no `reply_broadcast`. It then posts through `post`, as today. A start in another place means the owner moved the factory. The clear then goes top-level in the place the owner now reads. A pass can read a configuration naming another place before the daemon's loop rebuilds the services for it (`daemon_cmd.rs`, `run`). While Slack is chosen, `deliver_error_notices` then attempts nothing that pass: while no place is in force (`Daemon::place_in_force` is `None`: the services were built for another place than the configuration names), every notice waits, unattempted, and the next pass, on the rebuilt services, delivers it. So no notice spends its one attempt through the adapter of a place the configuration has left. While Slack is not chosen, the Slack gate's settlement (`not-due`) comes first, as Delivery in `docs/design/events-and-error-notices-design.md` says. The remainder of a text longer than one piece follows in the thread of the message just posted, as today. Error notices are one piece.
6. **The ✅.** After a cleared notice's attempt, whatever its outcome, and before its outcome line is recorded, when its start has a message `t` (step 3) and `t.place` is the place in force, `deliver_error_notices` calls `channel.mark_ended(&t)` once. A start in a former place gets no call and no ✅ (UI Spec, Slack Messages, Moving between places). `Err(e)` logs `channel-error {notice: "<key>@<since>/cleared", error: <e masked and cut>}`. Nothing else is recorded, and the clear's outcome line is not changed. A dropped clear (notices off) makes no call. `Slack::mark_ended` calls `reactions.add` with `channel: m.channel`, `timestamp: m.ts` and `name: "white_check_mark"` through `call`. Any not-ok answer is `Err("Slack reactions.add: <error>")`. `Unconnected::mark_ended` returns its "not connected" `Err`. `RecordingChannel` records the call.
7. **Manifest.** `app_manifest` adds `"reactions:write"`.
8. **Events told state.** In `events.rs`, `told` maps each `error-notice` outcome to `told {at}`, `failed`, `dropped` or `not-due` (`docs/design/talk-with-the-factory-design.md`, Error notice outcome). A told record wins over the others, as today. `Notices::of` returns `NoticeState::Failed` for `failed`. `NoticeState` gains `Failed` (serialized `{"state": "failed"}`). `EventLine` `toldWords` words the states:
   - `failed`: "Not told: Slack did not confirm the message.";
   - `waiting`: "Not told yet.";
   - `told` and `off`: unchanged;
   - `notDue` (a line written, or a notice settled, while Slack was not chosen): no told line.

   "Did not confirm" is true both of a refusal and of a lost answer.
9. **Documents.**
   - `docs/design/events-and-error-notices-design.md`: revised in this design step, as the owner asked (Delivery and the Error notices ACs). Its Delivery, Data Flow and failed-append rules point to this document for the start's message, the placement rule and the in-memory apply.
   - `docs/design/factory-core-design.md` (Exceptions, recovery and resilience): revised in this design step. M-08 is the CLI start's notice, attempted once, with no marker.
   - `docs/design/owner-interface-design.md` (External Resources Used, Slack; Channel interface): revised in this design step. It now lists `reactions.add`, the `reactions:write` scope and `mark_ended`.
   - The UI Spec: updated in Implementation Order, step 4.
   - `docs/GUIDE.md`: unchanged. It describes setup as it is now, and its app comes from the manifest that carries the scope; adding the scope to an existing app goes in the release notes.

Added design surface:

- **Addition**: `Notice.thread` (a public field on the channel layer), beside `Notice.marker`, which M-06 still needs.
  - **Current evidence**: GH-55 "Wanted": the clear is a reply in the thread of the start message.
  - **Lower-surface insufficiency**: `Channel::reply` posts in a thread, but it posts in the thread's channel even after the owner moved the factory. It also leaves the daemon to choose between two channel calls by a channel rule that belongs to the adapter (ADR-0004).
  - **Subtraction result**: the adapter cannot thread the clear, so the GH-55 Wanted line on threading is unmet.
- **Addition**: the isolated record `error-starts.json`.
  - **Current evidence**: the clear needs the start's `ts`, and the told line keeps only whole seconds. The clear's thread and its ✅ are outward writes with the daemon's token (ADR-0007).
  - **Lower-surface insufficiency**: the `message` on the told line, carried by the fold, is smaller. But agents can write `events.jsonl` (ADR-0006), so a forged line would choose the message the bot replies to and reacts on. Finding the start again by a marker in history is the lookup the owner's answer removes for error notices. The isolated directory is where the daemon already keeps the messages it acts on later (ready notices, decisions).
  - **Subtraction result**: either no clear can be threaded, so the GH-55 Wanted line is unmet, or an agent chooses its target.
- **Addition**: `Channel::mark_ended`.
  - **Current evidence**: GH-55 "Wanted": "that message carries a ✅". GH-55-spec-38.md keeps the reaction rather than `mark_resolved`'s edit.
  - **Lower-surface insufficiency**: `mark_resolved` edits the message (`chat.update`), against "Its text stays as it was posted".
  - **Subtraction result**: no ✅, so the GH-55 Wanted line is unmet.
- **Addition**: the `failed` outcome and `NoticeState::Failed`.
  - **Current evidence**: GH-55-spec-39.md (single attempt). The Events page's told line says which of the states happened (UI Spec, Delivery). The current waiting words promise a resend that no longer happens.
  - **Lower-surface insufficiency**: without an outcome line, a refused notice stays waiting and is retried, against the owner's answer. Recording it as `dropped` would show "error notices are off", which is false.
  - **Subtraction result**: either a resend the owner declined, or a told line that misstates what happened.
- **Addition**: manifest scope `reactions:write`.
  - **Current evidence**: `reactions.add` requires it.
  - **Lower-surface insufficiency**: none.
  - **Subtraction result**: no app created from the manifest shows the ✅.

Removed design surface:

- the marker and its history lookup, for error notices;
- the clock margin;
- the stop-on-refusal rule;
- the in-memory refusal set.

### Data Contracts

#### `Slack::post_notice`

```yaml
Contract: Channel::post_notice(&Notice) -> Result<MessageRef, ChannelError>
Input:
  Type: Notice { kind, issue, text, preview, thread: Option<MessageRef> }
  Preconditions: text is masked
Output:
  Type: MessageRef of the posted message (the thread reply when threaded)
  Guarantees:
    - exactly one chat.postMessage for a one-piece text; no history or replies read
    - thread_ts = thread.ts only when thread.place equals the adapter's place (docs/design/slack-direct-message-design.md)
    - no metadata, no reply_broadcast, no reaction, no edit
  On Error: Err when Slack refuses or does not answer; the message may still exist in Slack when the answer was lost
Invariants:
  - With thread = None, the body equals today's body without the metadata field
```

#### `Channel::mark_ended` on Slack

```yaml
Contract: Channel::mark_ended(&MessageRef) -> Result<(), ChannelError>
Input:
  Type: the start message's MessageRef, as kept in error-starts.json
  Preconditions: m.place is the adapter's place; otherwise the adapter's write guard returns ChannelError without calling Slack, and deliver_error_notices does not call it then
Output:
  Guarantees:
    - one reactions.add {channel: m.channel, timestamp: m.ts, name: "white_check_mark"}
    - the message's text and blocks are not modified
  On Error: Err("Slack reactions.add: <error>") on any not-ok answer; Err from the transport on no answer
```

#### `events.jsonl` lines

```yaml
error-notice (told):
  {"event": "error-notice", "failure": {"key": K, "since": S}, "phase": "started" | "cleared",
   "outcome": "told", "at": <RFC 3339 of the message ts>}
error-notice (failed):
  {"event": "error-notice", "failure": {"key": K, "since": S}, "phase": P, "outcome": "failed", "at": <RFC 3339 now>}
error-notice (dropped): unchanged
channel-error (an error notice or its ✅):
  {"event": "channel-error", "notice": "<K>@<S>/<P>", "error": <masked, cut to 300 bytes>}
Readers:
  - Errors::apply: any error-notice removes its waiting notice
  - events.rs told: told | failed | dropped by outcome; listed: skips error-notice lines, lists channel-error lines
```

#### `error-starts.json` (isolated directory)

```yaml
{"<K>@<S>": {"channel": "C…", "ts": "1764400000.123456", "permalink": "https://…" | null}}
Writer and reader: deliver_error_notices only. Entry added when a start is told; kept while its error is open or its clear waits.
```

`channel-error` uses `notice`, not `failure`, because `Errors::apply` reads any line with `failure.key` and `failure.since` as an error's line.

#### Slack requests

```yaml
chat.postMessage (threaded clear): POST {channel: <C>, thread_ts: <start ts>, text, blocks, unfurl_links: false, unfurl_media: false}
chat.postMessage (other error notices): POST {channel: <C>, text, blocks, unfurl_links: false, unfurl_media: false}
reactions.add: POST {channel: <start channel>, timestamp: <start ts>, name: "white_check_mark"}
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| start `message` | `post_notice` → `error-starts.json` → `Notice.thread` | new | `MessageRef` as serde JSON, the shape in `docs/design/slack-direct-message-design.md`, Data Contracts, Recorded messages (`{"channel","ts","permalink","place"}`; an entry without `place` reads as the channel it names); `ts` is Slack's `"<seconds>.<micro>"` string as returned | Read as `BTreeMap<String, MessageRef>`; no entry gives no thread | Never converted to a time |
| `thread.ts` | `Notice.thread` → `chat.postMessage.thread_ts`, `reactions.add.timestamp` | preserved | Slack ts string | Passed verbatim | |
| `thread.channel` | `Notice.thread` → `reactions.add.channel`, `chat.postMessage.channel` | preserved | Slack conversation id (`C…` or `D…`) | Passed verbatim | |
| `thread.place` | `Notice.thread` → `post_notice` thread check; → the ✅ check | new | `Place` as serde JSON | Equality with the place in force | |
| `outcome` | delivery → `error-notice` → `Errors::apply`, `events.rs` | transformed | `"told"` \| `"failed"` \| `"dropped"` \| `"not-due"` | Any value removes the waiting notice; `events.rs` maps `failed` to `Failed` and `not-due` to `NotDue` (`docs/design/talk-with-the-factory-design.md`) | |
| `NoticeState` | `events.rs` → API → dashboard | transformed | `{"state":"told","at"}` \| `{"state":"waiting"}` \| `{"state":"failed"}` \| `{"state":"off"}` \| `{"state":"notDue"}` | ts-rs union; `toldWords` switch is exhaustive; `notDue` gives no told line | |
| `channel-error.notice` | delivery → events.jsonl → Events list | transformed (was `marker`) | `"<key>@<since>/<phase>"` | Not parsed; vocabulary shows `error` | |

### State Transitions and Invariants

```yaml
State Definition (per occurrence key@since and phase):
  - notice waiting -> told | failed | dropped
State Transitions:
  waiting -> post_notice Ok        -> told     (error-notice told, with message)
  waiting -> post_notice Err       -> failed   (error-notice failed; channel-error)
  waiting -> notices off (not M-08)-> dropped  (error-notice dropped)
  cleared notice attempted, thread present -> one mark_ended (no line; channel-error on Err)
System Invariants:
  - each notice has at most one attempt in a run of the daemon, even when its outcome line could not be appended; a restart can attempt once more a notice whose outcome line is missing from events.jsonl
  - notices are attempted in the order their lines were appended
  - no reaction while notices are off
  - a ✅ failure changes no recorded outcome
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| External, posting | No answer, HTTP 429/5xx, `not_in_channel`, Slack not connected | `post_notice` `Err` | `failed` line and one `channel-error`; not retried (owner's answer) | Notice missing; Events line "Not told: Slack did not confirm the message."; the error itself still shows on Events and Now |
| External, lost answer | Slack stored the post, the answer did not arrive | `post_notice` `Err` | Same as above | Message in Slack, Events says not confirmed |
| External, reaction | `missing_scope` (app not reinstalled), no answer, `message_not_found` | `mark_ended` `Err` | One `channel-error`; no retry | Clear in the thread, no ✅ |
| Stop between post and its line | Crash after Slack took the post | Notice still waiting at restart | Attempted once more at restart | A duplicate is possible; accepted by the owner's answer (no protection against a repeat) |
| Outcome append fails | `events.jsonl` not writable when the outcome line is appended | `append_event` `Err` in `record_notice` | The line is already applied to the daemon's `Errors`, so no later pass attempts the notice. The error propagates as a store failure (pass failure handling). After a restart the notice is waiting again and gets one more attempt, as for a stop | Notice not repeated while the daemon runs; Events shows "Not told yet." until a restart attempts it |
| Start not threadable | Start not told, told by the previous version, or in another channel | `thread` `None` or channel differs | Top-level clear | Clear top-level; ✅ only when the start's message is known |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice. One slice delivers the outcome end to end: the channel layer, then the daemon, then the Events wording, then documents. The riskiest part is the start's message reaching its clear, including when the start is told after the clear is recorded. It is proved first on the integration test.
**Selection Reason**: one consumer (`deliver_error_notices`) and one adapter. No foundation is shared with other work.

### Technical Dependencies and Implementation Order

1. **Channel layer** (`mod.rs`, `slack.rs`):
   - `Notice.thread` beside `marker`; error notices carry no marker;
   - `post_notice` threads;
   - `Channel::mark_ended` (Slack, `Unconnected`, `RecordingChannel`);
   - the manifest scope;
   - `Notice` literals in `owner.rs` and `sprint.rs`.

   `slack_contract.rs`: the marked-notice cases stay, for M-06, and these cases are added:
   - a notice with `thread` in the channel posts with `thread_ts`;
   - a notice with `thread` in another channel posts top-level;
   - a notice without `thread` posts today's body without metadata, and no history read;
   - `mark_ended` sends the `reactions.add` body;
   - a `missing_scope` answer is `Err`;
   - the manifest lists `reactions:write`.

   - Technical Reason: everything else calls it.
   - Prerequisites: none.
2. **Daemon** (`errors.rs`, `events.rs`):
   - single attempt;
   - `error-starts.json`;
   - the ✅ call;
   - `channel-error {notice}`;
   - `NoticeState::Failed`.

   `SlackStub`:
   - keep `thread_ts` on posted messages (it already filters threaded messages out of history);
   - record `reactions.add` calls;
   - `fail("reactions.add", true)` answers a Slack error.

   `errors_int.rs`: one case for each AC above, plus one for a refused notice whose `failed` line cannot be appended. Use the read-only `events.jsonl` helper (`errors_int.rs:1490`) for that pass. The case checks that the next pass, with the file writable again, makes no second post. Rewrite the retry and lost-answer tests (`errors_int.rs:212,303,879,1004`) to the single attempt: a refused or lost post is recorded `failed`, is not posted after a restart, and a later notice is still posted. Update the Events endpoint test's told states.
   - Technical Reason: holds the riskiest premise (the fold) and the ordering.
   - Prerequisites: 1.
3. **Dashboard**: regenerate `types.gen.ts`, `EventLine.tsx` `toldWords`, and the fixtures and stories for `waiting` and `failed`.
   - Prerequisites: 2 (generated type).
4. **Documents**:
   - `docs/ui-spec/oven-spring-ui-spec.md`:
     - the M-14 row: "a reply in the thread of the error's M-13, or of M-08 for an error that paused the factory, which then gets a ✅ reaction; top-level when that message was not told in this channel";
     - the M-08/M-13 paragraph;
     - Delivery: each start and clear is posted once when it happens; a message Slack does not accept is not posted again;
     - the AC-077 row's note;
     - the Told vocabulary rows: "Waiting for Slack" becomes "Not told yet." for a notice not attempted yet; a new row, "Slack did not confirm", reads "Not told: Slack did not confirm the message.";
     - a change-history row.
   - Prerequisites: 2 (wording matches behavior).

### Migration Strategy

No data migration, and no old line is rewritten.

- **Errors open across the upgrade**: their starts were told by the previous version, which kept no `error-starts.json` entry. So their clears are posted top-level with no ✅. Errors that start after the upgrade are threaded.
- **Notices waiting at the upgrade** (refused by the previous version): each gets one attempt on the first pass, and is then told or `failed`.
- **Existing `channel-error` lines with `marker`**: listed as today.
- **Existing Slack apps**: they lack `reactions:write`. They get the clears in the thread without the ✅ until reinstalled. Each clear then logs one `channel-error` naming `missing_scope`.

## Security Considerations

- **Authentication & Authorization**: no new entry point. Apps created from the manifest gain the `reactions:write` bot scope. That is the least privilege the ✅ needs, and no other scope is added.
- **Input Validation**: the recorded message comes from Slack's answer and is kept in the isolated directory, which no agent can reach; a `message` on an `events.jsonl` line is not read. Its `channel` and `ts` are passed back to Slack verbatim and never used as a path or command.
- **Sensitive Data Handling**: the notice texts are the existing masked texts. Every `channel-error` carries Slack's error text, masked and cut as today.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Slack Web API | Yes (`Recorded` in contract tests, `SlackStub` in integration tests) | External I/O; the adapter and daemon stay real |
| `events.jsonl` / store | No | Real temp-dir store, as the existing errors_int tests |

### Data Layer Testing Strategy

N/A: no schema. The `events.jsonl` changes (the `failed` outcome, `channel-error.notice`) and `error-starts.json` are covered by the errors_int cases through the real store and by the Events endpoint test.

### Integration Verification Points

Daemon plus the real Slack adapter on `SlackStub`:

- placement in the M-13's thread and the ✅;
- start and clear in one pass;
- the CLI M-08's thread and ✅;
- start off, then the clear top-level with no reaction;
- refused and lost-answer notices recorded `failed`, not reposted after a restart, with the next notice still posted;
- `reactions.add` refused: one `channel-error`, the M-14 still told, the next notice posted;
- notices off at the clear: no reply, no reaction.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: the ACs above hold on the Slack request sequence and on `events.jsonl`. That means:
  - one attempt per notice and per ✅;
  - the M-14 threaded under its told start in the channel in force, else top-level;
  - no reaction while off;
  - no `chat.update` on a start;
  - the Events told states as worded.
- **Verification method**: `slack_contract.rs` request cases (step 1), `errors_int.rs` cases for each AC (step 2), and the EventsView stories (step 3). Then the full gate: `cargo fmt --check`, `cargo clippy … -D warnings`, `cargo test --workspace`, and the dashboard checks.
- **Verification timing**: contract tests at step 1, integration at step 2, stories at step 3, the gate before review.

### Early Verification Point

- **First verification target**: the errors_int case where GitHub fails and then answers before the next delivery pass. Both the start and the clear wait. Then one delivery pass runs on `SlackStub`.
- **Success criteria**: the stub holds the M-13 at top level and the M-14 with `thread_ts` equal to the M-13's `ts`. One `reactions.add` call names that `ts`. `events.jsonl` has a told line for the start and one for the clear, and `error-starts.json` holds nothing once the clear went out.
- **Failure response**: if the start's message cannot reach the clear for this ordering, revisit Selected Design step 3 before wiring the Events wording.

### Output Comparison

- **Comparison input**: the existing errors_int scenarios that do not depend on retries. These are `with_error_notices_turned_off_…` (387), the CLI M-08 tests while notices are off (965), the filter and import tests, and the Events endpoint test (1735).
- **Expected output fields**:
  - M-13 and M-08 text: byte-identical;
  - M-13 and M-08 body: without the `metadata` field;
  - M-14 text: byte-identical, with `thread_ts` when its start was told;
  - `error-notice` lines: same keys and outcomes;
  - Events endpoint JSON: identical except where a state is `failed`.
- **Diff method**: the existing assertions on `SlackStub` calls and `events.jsonl`. The `notices()` helper reads a marker from metadata (`errors_int.rs:124-134`). It is rewritten to identify each error notice by its text and placement.
- **Transformation pipeline coverage**: `notice_of` texts are unchanged and covered by the existing text assertions. The told `at` is Slack's `ts` as RFC 3339 (`owner::delivered_at`, shared with M-06), and the Events endpoint test covers it.

## Design Boundaries

- **Intentional limitations**:
  - No notice is posted again after a refusal or a lost answer. A stop between Slack taking a post and its told line can repeat that notice once at restart. The owner declined both protections (GH-55-spec-39.md).
  - A clear whose start was not told, was told by the previous version, or is in a channel other than the one in force is posted top-level. Only a known start message gets the ✅.
  - No ✅ while notices are off, including on an M-08 told while they were on (GH-55-spec-34.md).
  - No setup-page warning and no Slack-side check for the reaction scope (the scope reading the owner passed in GH-55-spec-34.md). A missing scope shows only as a `channel-error` on Events.
  - The Events page does not show the ✅.
  - The reply is not sent to the channel (`reply_broadcast`), per the scope reading.
- **Existing extension points used**:
  - `Channel::post_notice` (current consumers: `deliver_error_notices`, `announce_pause`, ready-to-merge, preparation, reminder, waiting-for-issues);
  - `Slack::post` with `thread_ts` (current consumer: `post_replies`).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| The start's thread cannot take a reply (an admin locked it), so the clear's one attempt fails | Low | Low | `failed` line and `channel-error` on Events; the error's clear still shows on Events |
| Existing installs never get the ✅ because the owner does not reinstall the app | Low | Medium | Every notice still arrives. The release notes of the version that ships this say how to add the scope, and each clear's `channel-error` names `missing_scope` |

## References

- GH-55 (`sources/issues/GH-55.md`), owner's answers `sources/answers/GH-55-spec-34.md`, `GH-55-spec-38.md`, `GH-55-spec-39.md` (the factory's state directory)
- `docs/design/events-and-error-notices-design.md` (Delivery, Notice text), revised with this design
- `docs/ui-spec/oven-spring-ui-spec.md` (Slack Messages; Vocabulary, Events)
- Slack: https://docs.slack.dev/reference/methods/chat.postMessage/, https://docs.slack.dev/reference/methods/reactions.add/
