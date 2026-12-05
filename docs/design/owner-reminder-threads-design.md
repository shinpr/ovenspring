# Owner Reminders in the Asking Message's Thread Design Document

## Overview

While something waits on the owner, the factory currently posts "Still waiting for you:" as a new top-level channel message every hour. This design records every wait with the Slack message that asked the owner. That message's Slack timestamp is its delivery time. The record covers a decision of any kind and an issue's pull request ready to merge. The hourly reminder and the dashboard's list of waits both read the same listing of those records, the recorded message included. Each wait is reminded on its own hourly cadence, counted from its delivery, with a reply in its own message's thread. Nothing is posted at the top level (PRD AC-068, success criterion 5; GH-51).

## Background and Context

### Prerequisite ADRs

- `docs/adr/ADR-0004-slack-socket-mode-channel.md`: the owner channel is Slack behind the `Channel` trait. This design uses the existing `Channel::reply` and `Channel::post_notice` (with its existing `NoticeMarker`). The only trait-level change is removing `NoticeKind::Reminder`.
- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: state is JSON files outside the repository, and trusted factory records live in the isolated directory. The message a reminder replies to is read only from the isolated directory.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: only the daemon posts to Slack. Reminders and ready notices stay daemon actions.

### Requirement Convergence

- **Outcome**: N/A — covered by PRD `docs/prd/owner-decisions-in-slack-prd.md` (AC-068, Success Criteria 5).
- **Non-Goals**: N/A — covered by PRD. The owner's answer adds one exclusion: updating the ready-to-merge message when its pull request merges or closes is not part of this issue. The owner was told it stays out unless they ask for it, and they did not ask (`sources/answers/GH-51-spec-35.md`, point 2). A reminder mentions no one ("No mention needed.", same answer).
- **Left open by the owner**: None.

### Standards and Assumptions

#### Applicable Standards
- [x] Records under the store are serde JSON. A field added to an existing record carries `#[serde(default)]`, so records written before it still load `[implicit]`. Evidence: `crates/daemon/src/issues.rs` (`IssueRecord`). Confirmed: Yes.
- [x] Times in records are RFC 3339 strings written from `jiff::Timestamp::now().to_string()` and parsed back with `jiff` (`jiff` has no serde feature here) `[implicit]`. Evidence: `IssueRecord.pushed_at`, `bots_since`; `crates/daemon/Cargo.toml`. Confirmed: Yes.
- [x] When Slack took a message is read from its `ts` in whole Unix seconds `[implicit]`. Evidence: `crates/daemon/src/errors.rs` `time_of_ts`, used for an error notice's "told" time. Confirmed: Yes.
- [x] Records the daemon trusts for an external write live in the isolated directory, written with `Store::write_isolated` `[explicit]`. Evidence: ADR-0005; `crates/store/src/lib.rs` (`isolated`: "decisions, approvals, recovery procedures"); `crates/daemon/src/lib.rs` launch protects the isolated directory and exposes `state`. Confirmed: Yes.
- [x] No wildcard arms on closed enums (`NoticeKind`, `Stage`, `DecisionKind`), so removing a variant shows at every match `[implicit]`. Evidence: `owner.rs` `request_approval`, `document_of`. Confirmed: Yes.

#### Assumed Behaviors
- [x] `Channel::reply(thread, text)` posts a plain reply in the thread with no mention and no broadcast. Evidence: `crates/integrations/src/channel/slack.rs` (`reply`, `post_replies`: `chat.postMessage` with `thread_ts`, no `reply_broadcast`). Design effect: none. The selected design relies on it as is. Confirmed: Yes.
- [x] The factory's own replies in a thread are not read back as owner replies. Evidence: `slack.rs` drops events carrying `bot_id`. Design effect: a reminder in a decision's thread cannot answer that decision. Confirmed: Yes.
- [x] A notice posted with a `NoticeMarker` is posted only when the channel has no message carrying that marker yet. A retry after Slack accepted it but the answer was lost returns that same message, with its original `ts`. Evidence: `slack.rs` `post_notice`, `marked_message`; `crates/integrations/tests/slack_contract.rs` `a_marked_notice_already_in_the_channel_is_not_posted_again` and `a_marked_notice_is_looked_for_on_every_history_page`. Error notices no longer carry a marker (`docs/design/error-clear-in-thread-design.md`, Selected Design, step 2), so M-06 is its one user. The lookup reads only the channel configured when the retry runs (events-and-error-notices design, Selected Design, Delivery step 1). Design effect: the ready-to-merge notice reuses it, so one wait gets one M-06 in the configured channel across a lost answer or a restart. When Slack accepted an unrecorded post and the owner changes the channel before the retry, the retry posts M-06 in the new channel and records that message, and the old channel keeps its copy. The owner accepted this outcome for marked notices and asked for no mechanism for it (`sources/answers/GH-9-spec-16.md`), so none is added here. Confirmed: Yes.
- [x] `Issues::apply` saves the new stage before it logs the transition and runs the actions (`issues.rs` `apply`). Design effect: the identity of a new ready-to-merge wait is written in that same save. Confirmed: Yes.
- [x] `remind_owner` runs before the halt check, and `deliver_decisions` runs after it (`lib.rs` `tick`). Design effect: reminders keep going while the factory is paused. Delivery and its retry stay after the halt check, as decision delivery does today. Confirmed: Yes.

#### Quality Assurance Mechanisms
- [x] `cargo clippy -D warnings`. Enforces: lints, no wildcard arms. Config: `lefthook.yml`, `clippy.toml`. Covers: all Rust crates. Status: `adopted`.
- [x] `cargo test --workspace`. Enforces: integration tests with `RecordingChannel`, `SlackStub` and `Timing` overrides. Config: `lefthook.yml`. Covers: `crates/cli/tests/*`, unit tests. Status: `adopted`.
- [x] `cargo fmt --check`, `cargo machete`, `cargo deny`. Config: `lefthook.yml`. Covers: project-wide. Status: `adopted`.
- [x] ts-rs generated `dashboard/src/api/types.gen.ts` and biome. Status: `noted` (the public `Waiting` type and its values do not change, so nothing regenerates).

### Problem to Solve

Each wait's reminder belongs under the message the owner has not answered. Today the reminder is one bundled top-level message. GH-34's question produced 11 top-level reminders in a row (GH-51).

### Current Challenges

- The ready-to-merge wait has no record. `notify_ready` drops the `MessageRef` that `post_notice` returns, so there is no thread to reply in. A failed post is never retried.
- `remind_owner` reads a decision's delivery time from the file's mtime, and any later write moves it. The decision's `message.ts` already records when Slack took it, but nothing reads it.
- A ready-to-merge wait's start is derived by scanning `events.jsonl`.
- One in-memory gate (`next_reminder_check`) posts every due wait together, at most once per interval.

### Requirements

#### Functional Requirements

- Record each wait together with the Slack message that asked the owner and that message's delivery time. A wait is a delivered decision of any kind, or an issue's pull request ready for the owner to merge.
- The reminder and the dashboard's list of waits read that same record.
- Once an hour while a wait lasts, counted from its delivery, reply in that message's thread. The reply mentions no one.
- Post no reminder at the top level of the channel.
- The working agreements' pull request gets no reminder.

#### Non-Functional Requirements

- **Reminder cadence**: a wait's `k`-th reminder becomes due at `delivered + k × interval` (`interval` = `timing.remind`, one hour). The daemon checks on each tick. A check posts at most one reply per wait, and only when at least one of that wait's due times falls after the previous check and no later than this one. There is no deadline beyond "the first check at or after the due time": a tick is a sleep after synchronous work (`crates/cli/src/daemon_cmd.rs`), so it bounds nothing. Source: AC-068 "once an hour while a wait lasts, counted from that delivery". Missed checks and failures are covered by the next two lines.
- **Missed checks and downtime**: if several due times fall between two checks (a slow tick), one reply covers them. Due times that fall while the daemon is not running produce no reply, and the next due time after start produces one. Source: selected in Design Convergence as the lowest level that keeps one reminder per hour while the daemon runs. Today's in-memory gate also resets on start.
- **Failed reply**: a reply Slack refuses is logged and not retried. The next due time produces the next reply. Source: selected in Design Convergence. A retry would post a late reminder for an hour the next one covers anyway.

## Acceptance Criteria (AC) - EARS Format

### Reminder in the asking message's thread (AC-068)

- [ ] **While** a delivered decision waits on the owner, the system shall reply "Still waiting for you." in that decision message's thread at the first check at or after each `delivered + k × interval` (`k` ≥ 1). It shall post no reply before `delivered + interval`.
- [ ] **While** an issue's pull request is ready for the owner to merge and its ready-to-merge message is recorded, the system shall reply "Still waiting for you." in that message's thread on the same cadence, counted from that message's delivery.
- [ ] **While** two waits were delivered at different times, the system shall remind each on its own cadence, each in its own thread.
- [ ] **While** the factory is paused, the system shall keep reminding waits on the same cadence.
- [ ] **While** a wait's recorded message is in a place other than the Slack place in force (a former channel or direct message; `docs/design/slack-direct-message-design.md`, Moving waits), the system shall post no reminder for it. Once the wait is posted in the place in force, its reminders go to that message's thread, counted from its `ts`.
- [ ] The system shall post no reminder as a message of its own in the channel, and no reminder shall mention anyone.
- [ ] **While** the working agreements' pull request waits to merge, the system shall post no reminder for it.

### The record of a wait

- [ ] **When** Slack accepts a decision or a ready-to-merge message, the wait's record in the isolated directory holds that message. Its delivery time is the message's Slack `ts`.
- [ ] **When** an issue enters `ReadyForOwner` through the merge gate while Slack is among the owner's chosen ways, the system shall post one ready-to-merge message for that entry. While Slack is not chosen, no message is posted or recorded and the wait reaches the owner through the session (`docs/design/talk-with-the-factory-design.md`, Daemon Slack gate); delivery of an entry with no recorded message resumes when Slack is chosen again. In the configured channel, this holds when the post failed, when Slack's answer was lost, and when the daemon stopped before or after posting. While no message is recorded for the entry, the wait gets no reminder.
- [ ] **When** the owner changes the Slack channel after Slack accepted an entry's ready-to-merge message and before it was recorded, the system shall post that entry's message in the new channel, record it, and count the cadence from its `ts`. The old channel keeps its copy.
- [ ] **When** an issue returns to `ReadyForOwner` from a stop, the system shall keep the entry's existing message and cadence.
- [ ] **When** the dashboard lists what waits on the owner (`GET /overview` `decisions[]`, `GET /issues/{key}` `decision`), the system shall read the same listing the reminder reads, wait records included. `delivered` is true exactly when that listing holds the wait's asking message, which is also the message the reminder replies to, and, while Slack is chosen, that message is in the saved Slack place (`docs/design/slack-direct-message-design.md`, GET /overview and the issue page); a message in a former place gives `delivered: false` and no Slack link, while the record stays for the move and the reminder. Decision values stay as today. A ready-to-merge pull request keeps `ask: merge-on-github` and `link` = its pull request, and its `delivered` is true only when its current entry's ready-to-merge message is recorded.

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/daemon/src/owner.rs` | `send_decision`, `deliver_decisions`, `notify_ready`, `remind_owner` |
| Existing | `crates/daemon/src/issues.rs` | `IssueRecord`, `apply` (saves the stage before actions), `act` runs `Action::NotifyReadyForOwner` |
| Existing | `crates/daemon/src/overview.rs` | `waiting`, `Waiting`, `merge_agreements` |
| Existing | `crates/daemon/src/history.rs` | `IssueDetail.decision` via `waiting` |
| Existing | `crates/daemon/src/lib.rs` | `Daemon` fields (`next_reminder_check`), `tick` order |
| Existing | `crates/daemon/src/errors.rs` | `time_of_ts` (moved to shared use) |
| Existing | `crates/integrations/src/channel/mod.rs` | `NoticeKind::Reminder` (removed), `NoticeMarker` (reused) |
| Existing | `crates/cli/tests/support/recording.rs` | `RecordingChannel` `ts` becomes a real Unix time |
| Existing | `crates/cli/tests/issue_flow_int.rs`, `merge_gate_int.rs`, `dashboard_int.rs` | Tests transformed or extended |
| Existing | `docs/design/owner-interface-design.md`, `docs/ui-spec/oven-spring-ui-spec.md`, `docs/design/events-and-error-notices-design.md` | Product documents that described the bundled reminder; the two design documents are updated with this design, the UI Spec in implementation |
| New | `<isolated>/ready.json` | Each issue's latest ready-to-merge message, keyed by issue key |

### Integration Points
- **Integration Target**: the Slack channel through `Channel::reply` (reminders) and `Channel::post_notice` with a `NoticeMarker` (ready-to-merge message).
- **Invocation Method**: `Daemon::tick` calls `remind_owner` before the halt check, as today, and `deliver_waits` after it, where `deliver_decisions` runs today. `Issues::apply` records a new ready-to-merge wait in the save that moves the stage.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `owner.rs:send_decision` | Sets `Pending` plus `message` (with Slack's `ts`) in the isolated decision record on a successful post. That `ts` is the delivery time. |
| `owner.rs:deliver_decisions` | Retries `Unsent` decisions every tick. It grows into `deliver_waits`. |
| `owner.rs:notify_ready` | Posts M-06 and discards the `MessageRef`. |
| `owner.rs:remind_owner` | Bundled top-level reminder, mtime and fact-event ages, global gate. Replaced. |
| `overview.rs:waiting` | Single producer of the wait list for the dashboard, the issue detail and the reminder. |
| `issues.rs:apply` | Saves the record before the fact event and the actions. `supersede_open_decisions` on a finished stage. It never touches the ready-to-merge wait. |
| `core/flow.rs:gate`, `return_to` | Entering `ReadyForOwner` through the gate emits `NotifyReadyForOwner`. A resume restores the stage with no action. |
| `slack.rs:post_notice`, `marked_message`; `errors.rs:notice_of`, `time_of_ts` | Marker-based recovery of an accepted post, and the told time from `ts`. |
| `records.rs:issues`, `issues.rs:IssueRecord::key`, `store:read_isolated` | `key()` is `flow.key` from the agent-writable record body, and the daemon reads and saves an issue by its key. `issues` refuses as corrupt a record whose key is not its file name, so a key it returns names that record's own file. `read_isolated` joins the given relative path as is, so no isolated path is built from an issue key (I003). |
| `cli/tests/support/recording.rs` | `Sent::Reply { thread, text }` observes thread replies. `ts` is `"{n}.000"` today. |
| `cli/tests/support/slack_stub.rs` | `ts` = `"{unix seconds}.{seq}"`. `fail` and `lose_answer` model a refused post and a lost answer. |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/daemon/src/owner.rs:remind_owner | Reminder delivery shape and cadence | transform | The bundled top-level notice and the global gate are replaced. Each wait with a recorded message gets at most one thread reply per check, when one of its due times falls in that check's window (see Non-Functional Requirements, State Transitions). The integration test, the design doc AC line and UI Spec M-12 are rewritten to match. | owner.rs:967-1042; lib.rs:190-191,290,512; crates/cli/tests/issue_flow_int.rs:851-936; docs/design/owner-interface-design.md:80; docs/ui-spec/oven-spring-ui-spec.md:508 (M-12) |
| crates/daemon/src/owner.rs:notify_ready | Ready-to-merge wait has no record | transform | The wait's identity is `IssueRecord.ready_since`, written in the save that enters the stage. Its message is the issue's entry in `<isolated>/ready.json`. The post carries a `NoticeMarker` for that identity, so a retry never posts twice. A failed post is retried by `deliver_waits`. The wait start no longer comes from `events.jsonl`. | owner.rs:481-521 (post_notice result discarded at 516-518); overview.rs:474-485; owner.rs:998-1012; issues.rs:355-386 |
| crates/core/src/flow.rs:ReadyForOwner re-entry | When a ready-to-merge wait starts again | transform | Each entry through the gate (`NotifyReadyForOwner`) gets a new `ready_since`, so it gets a new M-06 and its own cadence. A resume from a stop keeps `ready_since`, so reminders continue in the same thread from the original delivery. The age no longer restarts on resume. | flow.rs:1919-1928, 2014-2016 (each gate entry emits NotifyReadyForOwner), flow.rs:837-843 return_to (resume restores the stage with no action), merge_gate_int.rs:486 (one ReadyToMerge notice per entry) |
| crates/daemon/src/owner.rs:supersede_open_decisions | Ending waits updates their Slack message | preserve | Decisions keep their supersede and `mark_resolved` behavior. The ready-to-merge wait is not a `DecisionRecord`, so merging or closing does not update its message, as the owner's answer excludes (GH-51-spec-35.md point 2). The wait ends when the stage leaves `ReadyForOwner`. | owner.rs:580-609; issues.rs:368-371; owner.rs:620-636 |
| crates/daemon/src/owner.rs:remind_owner wait start for decisions | Delivery time taken from file mtime | transform | A decision's delivery time is its recorded `message.ts`, which Slack stamped when it accepted the post. Every `Pending` record already holds it, including those written before this change. Upgraded decisions keep their original cadence with no migration, and `remind_owner` reads them before the halt check, so a pause does not stop them. The mtime read is removed. | owner.rs:189-193 (message saved with status Pending), owner.rs:985-994; errors.rs:739-746 (`time_of_ts`); lib.rs:512-516 |
| crates/daemon/src/overview.rs:waiting | Dashboard wait list contract (GET /overview decisions[], GET /issues/{key} decision) | transform | The public `Waiting` shape stays. Every value stays except `delivered` for `merge-on-github`: it was `pr_url.is_some()`, and it becomes "the current entry's ready-to-merge message is recorded". Then the dashboard and the reminder read the same wait record (AC-068, I004). The dashboard renders `link`, not `delivered`, so nothing it shows changes. `merge_agreements` stays dashboard-only. | overview.rs:169-177, 442-489; history.rs:398; docs/design/owner-interface-design.md:227; dashboard/src/components/Glance/Glance.tsx:67-75 (renders `link` only); `grep delivered dashboard/src` finds only stories and fixtures |

## Design

### Change Impact Map

```yaml
Change Target: what waits on the owner, and the hourly reminder
Direct Impact:
  - crates/daemon/src/owner.rs: ReadyNotice records (isolated ready.json); deliver_decisions -> deliver_waits; notify_ready -> post_ready_notice with a marker; remind_owner rewritten; reminder_due (pure)
  - crates/daemon/src/issues.rs: IssueRecord.ready_since; apply sets it with the stage when the actions include NotifyReadyForOwner
  - crates/daemon/src/overview.rs: waiting -> waits(pending, issues, ready, purpose) returning Wait { shown, message }
  - crates/daemon/src/records.rs: ready_notices(store) reads ready.json
  - crates/daemon/src/history.rs, overview.rs overview(): read ready_notices, pass them to waits, take `.shown`
  - crates/daemon/src/errors.rs: time_of_ts shared as a parse returning Option<Timestamp> (errors.rs keeps its now fallback at its call)
  - crates/daemon/src/lib.rs: next_reminder_check -> last_reminder_check; tick calls deliver_waits
  - crates/integrations/src/channel/mod.rs: NoticeKind::Reminder removed
  - crates/cli/tests/support/recording.rs: ts = "{unix seconds}.{seq:06}", as SlackStub
Indirect Impact:
  - issue records gain an optional field (serde default); the isolated directory gains ready.json
  - GET /overview, GET /issues/{key}: merge-on-github `delivered` follows the recorded message (not rendered by the dashboard)
  - events.jsonl `reminded` line keeps its shape {event, waiting: n}; n counts thread replies posted in that check
No Ripple Effect:
  - Channel trait methods, Slack adapter, decision buttons and answers, supersede/resolve paths
  - DecisionRecord JSON
  - Public API types (Waiting, Overview, IssueDetail), and the dashboard
  - core flow (flow.rs) and its actions
  - Error notices (M-13/M-14) and their delivery
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `overview::waiting(pending, issues, purpose) -> Vec<Waiting>` | `overview::waits(pending, issues, ready, purpose) -> Vec<Wait>` | Yes | Crate-internal. Dashboard callers read `records::ready_notices` and use `wait.shown`. |
| `Daemon::deliver_decisions()` | `Daemon::deliver_waits()` | Yes | Crate-internal. Same tick position. |
| `Daemon::notify_ready(key)` | `Daemon::post_ready_notice(key)` | Yes | `Action::NotifyReadyForOwner` calls it |
| `NoticeKind::Reminder` | removed | Yes | Only users: `owner.rs` and `issue_flow_int.rs` |
| `IssueRecord` JSON | adds `ready_since` | No | `#[serde(default)]`. An older `ReadyForOwner` issue gets it from `deliver_waits` (Migration Strategy). |
| — | `<isolated>/ready.json` (`ReadyNotices`) | No | New file. Absent means no message recorded for any issue. |

### Data Flow

```
send_decision ok                -> <isolated>/decisions/<id>.json {status: Pending, message{channel, ts, …}}   (unchanged)
apply: enter ReadyForOwner via gate -> state/issues/<key> {stage: ReadyForOwner, ready_since: S}   (one save)
post_ready_notice ok (marker S) -> <isolated>/ready.json {"<key>": {since: S, message}}   (one entry per issue)
                                     |
   overview::waits(pending decisions, issues, ready notices, purpose)
     each Wait { shown: Waiting, message: Option<MessageRef> }
       decision: message = record.message when Pending
       merge:    message = ready["<key>"].message when its since == the issue's ready_since
       shown.delivered = message.is_some()
              /                                             \
 Wait.shown (Waiting) -> GET /overview,              Wait.message -> remind_owner:
                         GET /issues/{key}             delivered = delivered_at(message)
                                                       reminder_due(delivered, now, last_check, interval)
                                                       -> Channel::reply(message, "Still waiting for you.")
```

The reply's destination always comes from a record in the isolated directory, read whole. No path is built from an issue key read from `state/issues`, and that record supplies only which entry is current (`ready_since`), never a channel or `ts` (I003). The dashboard's `delivered` and the reminder's destination are the same `Wait.message` (I004).

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Reminder post | `remind_owner` | `post_notice(Notice{kind: Reminder})`, one top-level message | `Channel::reply(message, REMINDER)` per due wait | Direct replacement | `issue_flow_int.rs` transformed test: `Sent::Reply{thread}` equals the question's ts |
| Ready-to-merge record | `post_ready_notice` | Result of `post_notice` discarded | Saved as the issue's entry in `<isolated>/ready.json` | Direct replacement | `merge_gate_int.rs`: the record's `message.ts` equals the posted M-06's ts, and the reminder replies there |
| Ready-to-merge retry, recovery, upgrade | `deliver_waits` | None | While Slack is chosen, posts M-06 (marked) for a `ReadyForOwner` issue whose recorded message is absent or for another `since`; while it is not, makes no Slack call (`docs/design/talk-with-the-factory-design.md`) | Tick step | SlackStub tests (Integration Verification Points 3–4) |
| Dashboard list | `overview()`, `history::issue` | `waiting(...)` | `waits(..., ready_notices, ...)` `.shown` | Direct replacement | `dashboard_int.rs` overview and issue detail tests (Integration Verification Point 5) |

### Main Components

#### Wait record
- **Responsibility**: Each wait's record: which message asked the owner, and through its `ts`, when Slack accepted it.
- Decision: the existing `DecisionRecord` in `<isolated>/decisions/<id>.json`. It is a delivered wait when `status == Pending`. Its `message` is the asking message. No field is added.
- Ready to merge: `IssueRecord.ready_since: Option<String>` (RFC 3339) identifies the current wait. It is written in the same save that moves the stage into `ReadyForOwner` through the gate. `ReadyNotice { since: String, message: MessageRef }` holds the message posted for that wait. All of them live in one isolated file, `<isolated>/ready.json`, a JSON object from issue key to `ReadyNotice` (`ReadyNotices = BTreeMap<String, ReadyNotice>`). An entry belongs to the current wait only when its key equals the issue's key, `since == ready_since`, and `flow.stage == ReadyForOwner`. The issue key is only a map key, so no file path is ever built from it. `records::ready_notices(store)` reads the file, and an absent file is an empty map.

#### `delivered_at(message: &MessageRef) -> Option<jiff::Timestamp>`
- The whole seconds of `message.ts`, parsed as `errors.rs` `time_of_ts` does today. That function becomes this shared parse, and `errors.rs` keeps its `now` fallback at its call site. `None` when `ts` does not parse.

#### `Issues::apply` (issues.rs)
- Before `save_issue`, when the actions include `Action::NotifyReadyForOwner`, set `record.ready_since = Some(now)`. No other transition touches it. A resume from a stop emits no action and keeps it.

#### `overview::waits`
- **Responsibility**: The single reading of all waits, wait records included, for the dashboard and the reminder.
- **Interface**: `pub(crate) struct Wait { pub shown: Waiting, pub message: Option<MessageRef> }`. `pub(crate) fn waits(pending: &[DecisionRecord], issues: &[IssueRecord], ready: &ReadyNotices, purpose: Option<&str>) -> Vec<Wait>`. It is pure. `message` is the decision's `message` when `status == Pending`. For a `ReadyForOwner` issue, it is `ready[key].message` when that entry's `since` equals the issue's `ready_since`. Otherwise it is `None`. `shown` is built as `waiting` builds it today, except `shown.delivered = message.is_some()`. For a decision, this is the same as today (`Pending` ⇔ message recorded).
- **Dependencies**: decision records, issue records, ready notices. `merge_agreements` stays outside it, so the agreements pull request is never reminded.

#### `Daemon::deliver_waits` (owner.rs)
- **Responsibility**: Get every wait delivered and recorded while Slack is chosen. While it is not, the daemon holds no channel: steps 1 and 3 make no Slack call, decisions stay `Unsent` and ready entries unrecorded, and both are delivered once Slack is chosen again (`docs/design/talk-with-the-factory-design.md`, Daemon Slack gate). Each tick after the halt check:
  1. Each `Unsent` decision: `send_decision`, as `deliver_decisions` does today.
  2. Each issue in `ReadyForOwner` whose `ready_since` is `None` (written before this change): set it to now and save. Then go on to step 3.
  3. Each issue in `ReadyForOwner` whose entry in `ready.json` is absent or has another `since`: `post_ready_notice(key)`.

#### `Daemon::post_ready_notice(key)` (owner.rs)
- **Responsibility**: Post M-06 for the current wait. The text, preview and person-review lines stay as today. The notice carries `marker: Some(NoticeMarker { id: "ready:{key}@{ready_since}", recorded: <ready_since in Unix seconds> })`. When `ready.json` already holds this `since` for `key` with its message in the place in force, it does nothing. When that entry's message is in a former Slack place (its `place` is not the place in force), it posts again instead, as `docs/design/slack-direct-message-design.md`, Moving waits, says. On `Ok(m)`, it reads `ready.json`, sets the `key` entry to `ReadyNotice { since: ready_since, message: m }`, and writes the file back with `write_isolated` (atomic). Only the daemon writes it, from its single tick loop. On `Err`, it appends `{"event": "channel-error", "issue": key, "error": ...}` as today, and `deliver_waits` retries on a later tick.
- `Action::NotifyReadyForOwner` calls it, so each gate entry is posted at once, as today.
- A lost answer or a stop after Slack accepted the post: the retry finds the marked message in the configured channel and records it with its original `ts`, so the cadence counts from the first post. When the owner changed the channel before the retry, the marker lookup does not see the old channel, so the retry posts in the new channel and records that message, whose `ts` sets the cadence. The old channel keeps its copy (`sources/answers/GH-9-spec-16.md`). A stop between the stage save and the post: `ready_since` is already new, so the old entry (another `since`) is not used, and `deliver_waits` posts this wait's message.

#### `Daemon::remind_owner` (owner.rs)
- **Responsibility**: Each tick (before the halt check, as today), read Pending decisions, issues and ready notices, then `waits(...)`. Skip a wait whose `message` is `None`, whose `ts` does not parse, or whose `message.place` is not the place in force (`Daemon::place_in_force`; a wait whose repost failed keeps its former message and gets no reminder there). When `reminder_due(delivered_at(message), now, self.last_reminder_check, self.timing.remind)` holds, call `Channel::reply(message, REMINDER)`. A failed reply appends `{"event": "channel-error", "thread": message.ts, "error": ...}` and is not retried. After the loop, set `self.last_reminder_check` to the later of itself and `now`, so a clock set back does not cover a due time again. The tick checks at `jiff::Timestamp::now()`; the check time is a parameter so integration tests choose it. When at least one reply was posted, append `{"event": "reminded", "waiting": n}`.
- `const REMINDER: &str = "Still waiting for you.";`. It mentions no one.

#### `reminder_due` (owner.rs, pure)
- `fn reminder_due(delivered: Timestamp, now: Timestamp, last_check: Timestamp, interval: Duration) -> bool`. Let `k = floor((now - delivered) / interval)`. It returns true when `k >= 1` and `delivered + k·interval > last_check`. Several due times between two checks yield one reply.

### Selected Design

A decision's wait record is its existing isolated decision record, and its delivery time is its message's Slack `ts`. A ready-to-merge wait is identified by `IssueRecord.ready_since`, which is written with the stage. Its message is the issue's entry in the isolated `ready.json`, posted under a marker for that identity. `overview::waits` is the single reading of both, and it pairs each wait with its recorded message. The dashboard's `delivered` and the reminder's thread both come from that pairing. The reminder iterates `waits` and replies in its thread when one of its due times falls in the current check's window. Delivery and its retry for both kinds sit in one tick step, `deliver_waits`. The bundled notice, `NoticeKind::Reminder`, the mtime read, the fact-event scan and the `next_reminder_check` gate are removed.

Added design surface:

- **Addition**: `IssueRecord.ready_since` (persistent field)
  - **Current evidence**: AC-068 counts a ready-to-merge wait from its message's delivery, and each gate entry is a new wait with its own M-06 (merge_gate_int.rs:486). A stop and resume is the same wait (flow.rs `return_to`).
  - **Lower-surface insufficiency**: `apply` saves the stage before the fact event and the actions. An identity written by the action or read from `events.jsonl` can be missing after a stop between them, and then the previous entry's message would pass as the current one. The PR head sha does not change when a comment round ends with no commit.
  - **Subtraction result**: without it, an interrupted gate entry can reuse the previous entry's thread and cadence, or post twice (I002).
- **Addition**: `<isolated>/ready.json` (`ReadyNotices`: issue key → `ReadyNotice { since, message }`)
  - **Current evidence**: AC-068 records the ready-to-merge pull request's asking message, and the reminder replies in its thread. A Slack destination read for an external write must come from the isolated store (ADR-0005, ADR-0007; coding principles, Input and Output Boundaries).
  - **Lower-surface insufficiency**: a field on `IssueRecord` sits in `state`, which agents can write, including supported bypass launches. Making the ready-to-merge wait a `DecisionRecord` of a new kind was rejected. A reply in its thread would then be routed as an answer to a decision. Finishing the issue would `mark_resolved` the message, which the owner excluded (GH-51-spec-35.md point 2). Every exhaustive `DecisionKind` match, the Slack decision blocks and `on_action` would gain a kind that has no answer.
  - **Lower-surface insufficiency (file layout)**: one file per issue (`ready/<key>.json`) would build a path from `flow.key`, which comes from the agent-writable record body (`records.rs` `issues`, `IssueRecord::key`). `read_isolated`/`write_isolated` join that path unchecked, so the file layout would need a key-confinement rule of its own. One file read and written whole needs no path from agent data and no validation rule.
  - **Subtraction result**: without it, there is no trusted thread to reply in for the ready-to-merge wait (AC-068, I003).
- **Addition**: a `NoticeMarker` on M-06 (reuse of the existing mechanism)
  - **Current evidence**: a lost answer after Slack accepted the post is a supported failure (`SlackStub::lose_answer`; errors_int.rs).
  - **Lower-surface insufficiency**: none lower. It is the existing mechanism, and it also returns the original `ts`, so the cadence needs no stored time.
  - **Subtraction result**: a retry after a lost answer posts a second top-level M-06 for one wait (I002).
- **Addition**: retrying a failed ready-to-merge post (`deliver_waits` steps 2–3)
  - **Current evidence**: today a failed M-06 is still covered by the top-level reminder, which links the pull request. With thread-only reminders, a failed M-06 would leave the owner never told and never reminded.
  - **Lower-surface insufficiency**: the same step serves the upgrade case and the stop-before-post case, so no separate migration exists.
  - **Subtraction result**: a wait whose post failed, was interrupted, or predates this change gets no message and no reminder, failing AC-068.
- **Addition**: `Daemon.last_reminder_check: jiff::Timestamp` (in-memory, replaces `next_reminder_check`)
  - **Current evidence**: AC-068 counts each wait's hours from its own delivery.
  - **Lower-surface insufficiency**: a single global gate posts all waits together (codebase analysis invalidation 2). A per-wait counter, in memory or persisted, holds more state than one timestamp.
  - **Subtraction result**: without it, each tick in a due hour would reply again, breaking "once an hour".
- **Addition**: `Wait { shown, message }`
  - **Current evidence**: AC-068 "the hourly reminder and the dashboard's list … both read that same record".
  - **Lower-surface insufficiency**: adding the thread to the public `Waiting` would change the API contract. A second function that lists waits for the reminder would be a second reading of the same records. Pairing the message inside `waits`, not in the reminder, keeps the dashboard and the reminder on the same record (I004).
  - **Subtraction result**: the reminder and the dashboard would read different listings, failing AC-068.

Removed from the previous revision: `DecisionRecord.delivered_at`, its backfill, and `Delivery.at`. The message `ts` already records the delivery time, including for records written before this change (I001).

### Data Contracts

#### Wait record

```yaml
Contract: DecisionRecord (<isolated>/decisions/<id>.json): unchanged
  delivered wait: status == Pending; asking message = message; delivered = delivered_at(message)
Contract: IssueRecord (state/issues), adds
  ready_since: Option<String>  # RFC 3339; set in the save that enters ReadyForOwner through the gate
Contract: ReadyNotices (<isolated>/ready.json), new
  JSON object: issue key -> ReadyNotice
  ReadyNotice.since: String    # the ready_since it was posted for
  ReadyNotice.message: MessageRef (docs/design/slack-direct-message-design.md, Data Contracts, Recorded messages: {channel, ts, permalink, place}; an entry without place reads as the channel it names)
Invariants:
  - Every reply destination is read from <isolated>; no isolated path is built from issue data; state/issues selects only which ReadyNotice is current
  - A ready-to-merge wait is reminded only when stage == ReadyForOwner and ReadyNotice.since == ready_since
  - One marker id per (key, ready_since) for the first post, and one per (key, ready_since, former message ts) for a repost that moves the wait (docs/design/slack-direct-message-design.md, Moving waits): a place holds at most one M-06 for one post of a wait, and a return to a former place posts again instead of finding the copy left there. After an unrecorded post and a place change, the old place keeps its copy and the recorded message is the one in the new place
```

#### `overview::waits`

```yaml
Input: Pending/Unsent DecisionRecords, IssueRecords, ReadyNotices, sprint purpose
Output: Vec<Wait{shown: Waiting, message: Option<MessageRef>}>, sorted by issue key
Guarantees:
  - Decision: message = record.message only when status == Pending
  - ReadyForOwner issue: message = ready[key].message only when ready[key].since == ready_since
  - shown.delivered == message.is_some() and (saved is None or message.place == saved), where saved is the Slack place saved now, None while Slack is not chosen (docs/design/slack-direct-message-design.md, Owner-facing words and the dashboard's waits); a decision's Slack link follows the same condition; message itself is unchanged; every other shown value is today's Waiting
  - merge_agreements is not part of waits (the dashboard chains it before waits, as today)
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `DecisionRecord.message.ts` | `send_decision` → `decisions/<id>.json` → `waits` → `remind_owner` | preserved, newly read | Slack `ts`, `"<unix seconds>.<digits>"` | `delivered_at`: whole seconds. Unparsable means no reminder. | Sets the decision's cadence |
| `IssueRecord.ready_since` | `apply` → `state/issues/<key>` → `waits` → `post_ready_notice`, `remind_owner` | new | RFC 3339 from `jiff::Timestamp::now()`; absent in older records | string equality with `ReadyNotice.since`; `parse::<jiff::Timestamp>()` for the marker's `recorded` | Identifies the current wait. It never selects a destination. |
| `ReadyNotice.message` | `post_ready_notice` → `<isolated>/ready.json` → `waits` → `remind_owner` → `Channel::reply` | new | `MessageRef` as serialized today | serde `MessageRef` | `ts` is the thread root and the delivery time |
| `ReadyNotice.since` | same | new | RFC 3339 string, copied from `ready_since` | string equality | Binds the message to one wait |
| `Waiting.delivered` | `waits` → `GET /overview`, `GET /issues/{key}` | producer rule changed for `merge-on-github` | JSON bool | dashboard type unchanged | `message.is_some()` for every wait |

### State Transitions and Invariants

```yaml
Ready-to-merge wait:
  gate -> ReadyForOwner (NotifyReadyForOwner): one save {stage, ready_since: now} -> post (marked) -> ready.json[key] = {since, message} | none (retried each tick)
  stop after the save, before the post: deliver_waits posts for the new since; the old ready.json[key] is ignored (another since)
  Slack accepted, answer lost or stop before writing ready.json: the retry finds the marked message in the configured channel and records it with its original ts
  same, and the owner changed the channel before the retry: the retry posts in the new channel and records that message; its ts sets the cadence
  ReadyForOwner -> Stopped -> resume -> ReadyForOwner: ready_since kept; same message, same cadence
  ReadyForOwner -> any other stage: not a wait; ready.json[key] stays until the issue's next entry replaces it
  ReadyForOwner without ready_since (upgrade): deliver_waits sets it, then posts
Reminder clock:
  Daemon::new: last_reminder_check = now (due times during downtime produce nothing)
  each tick: reply for each wait with reminder_due(delivered, now, last_reminder_check, interval); last_reminder_check = max(last_reminder_check, now)
System Invariants:
  - At most one reminder reply per wait per check, and none for a check whose window holds none of its due times
  - No reminder is posted outside a wait's thread
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| External | Slack refuses M-06 | `post_notice` Err | `channel-error` event. `deliver_waits` posts it again on a later tick, with the same marker. | Owner told once Slack accepts it. No reminder meanwhile. |
| External | Slack accepts M-06, the answer is lost | `post_notice` Err | Retry finds the marked message in the configured channel | One M-06 in that channel, cadence from its original `ts`. After a channel change before the retry: M-06 in the new channel is recorded, cadence from its `ts`, old copy stays |
| External | Slack refuses a reminder reply | `reply` Err | `channel-error` event. No retry. | The next due time's reminder follows |
| Data | `ts` unparsable | `delivered_at` None | No reminder for that wait | Only a hand-edited record can hit this |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice. Decisions first, then the ready-to-merge wait.
**Selection Reason**: The decision slice covers `delivered_at`, `waits`, the new `remind_owner` and the per-wait cadence. It proves the riskiest part, per-wait cadence in threads, through the existing question test. The ready-to-merge slice then adds only its identity, its isolated record and its marked delivery on the same reader.

### Technical Dependencies and Implementation Order

1. **`delivered_at` (shared from `errors.rs`), `RecordingChannel` real-time `ts`, `overview::waits` and its callers, `reminder_due`, `remind_owner` rewrite, `last_reminder_check`, remove `NoticeKind::Reminder`, `deliver_decisions` → `deliver_waits`**
   - Technical Reason: delivers AC-068 for decisions. The transformed `issue_flow_int.rs` test is the early verification point.
   - Prerequisites: none.
2. **`IssueRecord.ready_since` set in `apply`; `ReadyNotice`; `post_ready_notice` with marker; `deliver_waits` ready steps; `records::ready_notices`; `waits` pairs merge waits with their entry**
   - Technical Reason: extends the same reader to the ready-to-merge wait.
   - Prerequisites: 1.
3. **Product documents**: UI Spec M-06 and M-12 (`docs/ui-spec/oven-spring-ui-spec.md`). The design documents are already updated with this design: `docs/design/owner-interface-design.md` AC-068 (Channel ACs) and the decision delivery paragraph (Decisions and approvals), and `docs/design/events-and-error-notices-design.md` Design Boundaries (the `post_notice` consumer list no longer names the reminder).
   - Prerequisites: 2.

### Migration Strategy

- A `Pending` decision written before this change already holds `message.ts`, so it keeps its original cadence with no write. `remind_owner` reads it before the halt check, so this holds while the factory is paused.
- An issue already in `ReadyForOwner` has no `ready_since` and no recorded message. After the halt check, `deliver_waits` sets `ready_since` and posts M-06 once. The owner sees the ready-to-merge message again once, and reminders then go in its thread. The original message has no recorded reference to reply to, so this is the only way that wait gets a thread. While the factory stays paused, this re-post waits for the resume, as an `Unsent` decision does today.
- Older records load unchanged through `#[serde(default)]`.

## Security Considerations

- **Authentication & Authorization**: N/A. No new entry point. Answers and buttons are unchanged.
- **Input Validation**: a reminder's destination (`channel`, `ts`) is read only from records the daemon wrote in the isolated directory: the decision record, or `ready.json`, each read whole. No isolated path is built from data in `state/issues`, and an issue record is read, listed or reread before a save, only when its key is its file name, so the daemon's reads and saves by that key stay on that record's file. The agent-writable issue record's key and `ready_since` only select an entry of the daemon's own `ready.json` by equality (I003). Changing it can at most make the daemon post M-06 for an identity of its own, into the configured channel, with a marker. It cannot redirect a reminder to a thread the daemon did not post as a ready-to-merge message, or to another channel.
- **Sensitive Data Handling**: the reminder text is a fixed string. The M-06 text is unchanged by this design; no message the daemon posts to Slack is masked today, and this design adds none.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Slack | Yes: `RecordingChannel` (`Sent::Reply{thread, text}`); `SlackStub` for a refused post and a lost answer | External I/O, through the existing adapters |
| Daemon, store, flow | No | Behavior under test |
| Time | Integration tests call `Daemon::remind_owner(at)` at times they choose, with the one-hour interval, so the ticks' own checks find nothing due; one test ticks with a 2 s interval (`ts` has whole-second resolution) until a reply arrives, to observe the tick running the check while paused; decision records written with an older `message.ts` for a known delivery age; explicit timestamps in `reminder_due` unit tests | Controls cadence |

`RecordingChannel` stamps `ts` as `"{unix seconds}.{seq:06}"`, as `SlackStub` already does. With today's `"{n}.000"`, every recorded message would date from 1970 and be due at once in every test.

### Data Layer Testing Strategy

N/A. There is no database. Records are JSON files written through the real store in the integration tests.

### Integration Verification Points

1. `issue_flow_int.rs`, transformed from `a_question_that_waits_on_the_owner_is_reminded_in_one_message_per_interval`. The question is reminded once per interval by a `Sent::Reply` whose `thread` is the question's ts, with text "Still waiting for you.". A second Pending decision, written with a `message.ts` half an interval later, is replied to in its own thread on its own cadence. No `Sent::Notice` appears beyond those the flow posted before.
2. Carried-over decision while paused: a Pending decision record written with `message.ts` = start − 1.5 × interval, the halt file present, a new `Daemon`. The first check after start posts no reply, because the due time at `ts + interval` fell before start. The next due time, `ts + 2 × interval` = start + 0.5 × interval, gets exactly one reply in its thread, and there is none before it. The test stops observing before `ts + 3 × interval`. This follows the cadence in State Transitions: the reply comes less than one interval after start (I005).
3. `merge_gate_int.rs`: an issue reaching `ReadyForOwner` records its `ready.json` entry with `since` = the issue's `ready_since` and the ts of the posted M-06. After the interval, a `Sent::Reply` goes to that ts. A stop and resume keeps the record and the thread. A second gate entry posts a new M-06, and reminders go to the new ts.
4. Ready-to-merge delivery with `SlackStub`:
   - a refused post, then accepted: exactly one M-06 is in Slack, and it is recorded.
   - `lose_answer("chat.postMessage", true)` for the first post, then a new `Daemon`: still one M-06, recorded with the ts of the first post.
   - an issue record in `ReadyForOwner` with a new `ready_since` and an older `ready.json` entry for it (the stop between save and post): one new M-06, recorded with the new `since`. No reminder goes to the old ts.
   - an issue record in `ReadyForOwner` without `ready_since` (upgrade): exactly one M-06 over several ticks.
5. `dashboard_int.rs` overview test and the issue detail test: the existing fixture (ACME-162 in `ReadyForOwner` with `pr_url` and no recorded message) is unchanged. The expected JSON is unchanged except ACME-162's `delivered`, which becomes `false`. A second case adds `ready_since` and a matching `ready.json` entry for ACME-162 and expects `delivered: true`. The same `waits` output gives the reminder's thread, checked in point 3.
6. Unit tests for `reminder_due`:
   - `k = 0` → false;
   - first due time after `last_check` → true;
   - due time before `last_check` (restart) → false;
   - three due times between two checks → true once, then false on the next call with `last_check = now`.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: while the daemon runs, each wait whose message is recorded gets one reply in its own thread at the first check at or after each `delivered + k × interval` (`k` ≥ 1), and none before `delivered + interval`. Several due times between two checks give one reply. Due times while the daemon is down give none. A refused reply is not repeated. Nothing is posted at the top level. One gate entry has one M-06 in the configured channel across a refused post, a lost answer and a restart. The dashboard's `decisions` and `decision` values are unchanged for the same records, except that `merge-on-github` `delivered` is true exactly when the wait has the message the reminder replies to.
- **Verification method**: the integration tests above with `RecordingChannel` and `SlackStub`, plus the `reminder_due` unit cases.
- **Verification timing**: after slice 1 (decisions), then after slice 2 (ready to merge).

### Early Verification Point

- **First verification target**: the transformed `issue_flow_int.rs` reminder test and the paused carried-over case, after slice 1.
- **Success criteria**: replies land in each decision's own thread on each one's own cadence counted from its `ts`, also while paused. `NoticeKind::Reminder` no longer exists (it no longer compiles).
- **Failure response**: if replies bunch or repeat within an interval, revisit the `last_reminder_check` rule before building slice 2.

### Output Comparison

- **Comparison input**: the unchanged `write_overview_records` fixture in `dashboard_int.rs`: decisions ACME-149 and ACME-153 Pending with permalinks, ACME-160 Unsent, and issue ACME-162 in `ReadyForOwner` with `pr_url`, no `ready_since` and no `ready.json`. This is the legacy and failed-delivery case.
- **Expected output fields**: `decisions[]` `issue, ask, title, link, delivered`. They are identical to the JSON asserted today except ACME-162's `delivered`, which is `false` (no recorded message). With a matching `ready.json` entry, it is `true`.
- **Diff method**: JSON equality (existing assertion), before and after the change on the same input.
- **Transformation pipeline coverage**:
  - Pending/Unsent decision → `Waiting` is covered by ACME-149/153/160.
  - ReadyForOwner issue → `Waiting` is covered by ACME-162.
  - Sorting by issue key is covered by the order of the asserted array.

## Design Boundaries

- **Intentional limitations**:
  - The ready-to-merge message is not updated when its pull request merges or closes (owner's answer, GH-51-spec-35.md point 2).
  - A refused reminder reply is not retried. Due times that fall while the daemon is down produce nothing.
  - Delivery times have whole-second resolution and come from Slack's clock.
  - A ready-to-merge wait whose message is not yet recorded (a post refused, or an upgraded issue) gets its message only after the halt check, so not while the factory is paused, as an `Unsent` decision today.
- **Existing extension points used**: `Channel::reply` (current consumers: decision details, command answers, conversation), `Channel::post_notice` with `NoticeMarker` (M-06 only; error notices carry none), `Store::write_isolated`, `Daemon::update_issue`.

## References

- `docs/prd/owner-decisions-in-slack-prd.md` AC-068, Success Criteria 5
- GH-51 issue; `sources/answers/GH-51-spec-35.md`; `sources/answers/GH-51-prd-37.md`
- `docs/design/owner-interface-design.md` (Channel ACs, decision delivery, `GET /overview`)
- `docs/ui-spec/oven-spring-ui-spec.md` M-06, M-12
- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`, `docs/adr/ADR-0007-daemon-owns-external-writes.md`
