# Images in the owner's Slack replies reach the agents Design Document

## Overview

Today, when the owner replies in Slack with an image, the factory reads only the text. The image is lost, and a reply that is only an image answers the question with nothing. With this design the Slack adapter lists the images a received message carries that every supported agent CLI can open: Slack-hosted PNG, JPEG, GIF or WebP files of at most 20 MiB. When the daemon takes in an owner's message that lists images, after the owner check and its decision to take the message, it requests those images one at a time. Each request downloads the file's `url_private` with a read that stops at 20 MiB. An answer is accepted by its leading bytes (a PNG, JPEG, GIF or WebP signature), not by its `content-type`. The daemon stores each accepted image under `sources/`, and the message gets a markdown image reference with each stored file's local path added to its text. Every route that already carries the owner's text to agents then carries the image too: answers to questions, conversations with the lead, and the owner's words passed on to an issue. An image that fails to download is logged as one `channel-error` when its message is taken in, as other Slack failures are, and the message goes on without it. A message that listed images, has no text, and kept none of them is not taken in; a message without images is handled exactly as today, a bare mention of the bot included. How the daemon reads owners' messages again after a restart is unchanged, and nothing is added to keep a received message across a stop: the owner settled that losing one is an edge case to skip (`GH-163-design-146`). Both Slack manifests also ask for `files:read`.

## Background and Context

### Prerequisite Documents

- `docs/prd/owner-decisions-in-slack-prd.md`: AC-110 (an image attached to the owner's reply in Slack reaches the agents that read that reply; a reply with only an image is not taken as an empty answer). This design also keeps AC-035: the Slack specifics stay in the adapter, behind the `Channel` trait.
- `docs/prd/install-and-set-up-prd.md`: AC-107 (the channel app asks for exactly the listed scopes, `files:read` among them; the direct-message app asks for every scope direct messages need and only those), AC-012 (in Slack the factory responds only to owners) and Success Criterion 3.
- `docs/prd/oven-spring-product-wide-prd.md`: the Slack permissions are those AC-107 states.
- `docs/prd/factory-recovery-prd.md`, Reliability: "No work is lost across a restart of the daemon or the machine (AC-039)." AC-039 promises that running steps run again and opened pull requests are tracked; it makes no promise about Slack messages the daemon received but had not taken in. This design adds nothing to keep a received message across a stop; the owner: "drop everything added to keep a received message across a stop: losing one is an edge case to skip" (`GH-163-design-146`).
- `docs/design/owner-replies-design.md`, Applying the judgment and Persistence and failure: receipt of an owner's message holds its issue's results, the daemon persists the pending turn before consuming finished items, and a repeated receipt cannot reapply its effect. These apply to a message once the daemon has taken it in and its conversation record is written. This design keeps them: a reply handed over again after its answer was adopted keeps the adopted source (Fact Disposition, `on_reply + answer_by_reply`).
- `docs/design/slack-direct-message-design.md`: FR-3 names the channel's scope list with `files:read`. This design brought its remaining channel-manifest obligations (the 0.7.2 equality in Acceptance Criteria, Slack adapter Manifests, Data Contracts Manifests, Verification Strategy) to that list, and added `files:read` to its direct-message scope list, acceptance criterion and scope reasons. `check_direct_message_scopes` compares the granted scopes with the direct-message manifest. Its former-place boundary (Fact Disposition, `parse_envelope`; AC-109) is kept unchanged: every event is still taken in the pass that receives it.
- `docs/design/owner-interface-design.md`: the table of Slack methods and scopes this design extends.
- `docs/design/error-clear-in-thread-design.md` (Migration Strategy): precedent for adding a scope (`reactions:write`). Existing apps keep working, and each refused call logs one `channel-error`.
- `docs/adr/ADR-0004-slack-socket-mode-channel.md`, `docs/adr/ADR-0007-daemon-owns-external-writes.md`: Slack is reached over Socket Mode and the Web API by the daemon's adapter only. Agents get local files, never tokens.
- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: `sources/` lives in the state directory outside the repository.
- GH-162's `docs/design/tracker-issue-images-design.md` (sprint sibling, on its own branch and not yet merged): `http::Response.body` becomes `Vec<u8>`, and `Ureq::new` sets `RedirectAuthHeaders::Never` explicitly. It also changes `crates/daemon/src/issues.rs:write_source` to take any bytes (`impl AsRef<[u8]>`) and to stage them in `sources/staging/` before renaming them over the target, so a reader sees either no file or the complete one (its Fact Disposition, `write_source`; Interface Change Matrix). GH-162 reads every body with no size limit. This design reuses the byte body, the redirect policy unchanged, and `write_source` as GH-162 changes it; its Slack folder and file names are its own. It adds one optional read limit to `http::Request`, which only the Slack image download sets.

### External Resources Used

| Resource (project-tier label) | Feature-specific identifier | Notes |
|---|---|---|
| Slack Events API (Socket Mode) and history | `message` / `app_mention` events and `conversations.history` / `conversations.replies` messages, each entry of their `files` array | File object fields read: `id`, `mimetype`, `mode`, `size` ("The filesize in bytes"), `url_private`: "The `url_private` property points to a URL with the file contents", whereas `url_private_download` "includes headers to force a browser download" and is present on editable-mode files (https://docs.slack.dev/reference/objects/file-object, access control section). The `file_share` subtype page says files now come with regular messages (https://docs.slack.dev/reference/events/message/file_share) |
| Slack file hosting | `GET <url_private>` with `Authorization: Bearer <bot token>` | "send a `GET` request to the file's `url_private` or `url_private_download` with your token in an `Authorization: Bearer` header. The token needs the `files:read` scope." "confirm that the scheme is `https` and that the host exactly matches a Slack file host your app expects, such as `files.slack.com`" (https://docs.slack.dev/messaging/working-with-files, Downloading files). A published bearer download of a CSV from a channel and from a DM answered `200` with the right bytes but `Content-Type: application/force-download` (https://slack.green/en/blog/slack-file-shared-event, Download the file). So the response's `content-type` does not identify the file |

No project-tier `docs/project-context/external-resources.md` exists.

### Requirement Convergence

- **Outcome**: N/A — covered by PRD `docs/prd/owner-decisions-in-slack-prd.md` (AC-110) and `docs/prd/install-and-set-up-prd.md` (AC-107)
- **Non-Goals**: N/A — covered by the same PRDs. The owner narrowed the work to these two requirements and said: "An image that fails to download is an ordinary error, handled as other Slack API failures are" (`sources/answers/GH-163-prd-140.md`). So the issue's earlier "tell the owner in the thread" is not built.
- **Edge cases**: asked whether images the agents cannot open (other formats, over 20 MiB) should reach them through Slack's preview, the owner answered: "From now on, skip edge cases like being unable to read something yourself." (`sources/answers/GH-163-spec-144.md`). This design therefore builds the ordinary path only: images the agents open as they are, downloaded the documented way. Other formats, oversized files, Slack Connect file stubs and download failures that may pass are not given handling of their own (Design Boundaries).
- **Download timing and restarts**: "Download an owner's images when the daemon takes the message in, and drop everything added to keep a received message across a stop: losing one is an edge case to skip." (`sources/answers/GH-163-design-146.md`).
- **Left open by the owner**: None.

Scope reading settled by the factory: "an image attached to the owner's reply" means a file Slack hosts whose `mimetype` is `image/png`, `image/jpeg`, `image/gif` or `image/webp` and whose `size` is at most 20 MiB, attached to a message from an owner that the factory takes in. That covers decision replies, conversation messages and mentions, in a channel or a direct message, received live or read back after a reconnect. "Reaches the agents" means the agent can view it: the stored file is in a format and size every supported agent CLI shows to the model (Assumed Behaviors).

### Standards and Assumptions

#### Applicable Standards
- [x] Slack HTTP goes through `http::Transport`, built and classified by `send_api` / `check`, with the bot token as `authorization: Bearer` `[implicit]` - Evidence: `crates/integrations/src/channel/slack.rs:send_api`, `crates/integrations/src/http.rs:check` - Confirmed: Yes
- [x] A Slack failure the daemon meets is a `ChannelError(String)`, logged as one `channel-error` event, and the work goes on; the daemon does not retry it `[implicit]` - Evidence: `crates/integrations/src/channel/mod.rs:ChannelError`; `crates/daemon/src/owner.rs` (channel-error writes at 555, 765, 848, 1029, 1306, 1571), `crates/daemon/src/conversation.rs:364` - Confirmed: Yes
- [x] What the channel received is handed to the daemon once and taken in that pass, oldest first `[implicit]` - Evidence: `crates/integrations/src/channel/slack.rs:events`; `crates/daemon/src/owner.rs:take_channel_events` - Confirmed: Yes
- [x] What agents read is written under `<state>/sources/` through `Store::source` / `write_source` `[implicit]` - Evidence: `crates/store/src/lib.rs:source`, `crates/daemon/src/issues.rs:write_source` - Confirmed: Yes

#### Assumed Behaviors
- [x] A message with files reaches the bot as a `message` or `app_mention` event (or as a history/replies message) whose `files` array holds file objects with `id`, `mimetype`, `mode`, `size` and `url_private` - Evidence: Slack file object and `file_share` pages above. `message_event` already accepts no subtype, `thread_broadcast` and `file_share`, so reading `files` regardless of subtype covers both - Design effect: the adapter lists images from the event alone, with no `files.info` call - Confirmed: Yes (from documentation)
- [x] The agent CLIs the factory launches show a local PNG, JPEG, GIF or WebP file of at most 20 MiB to the model when the agent opens its path, and launched agents can open files under `<state>/sources/` - Evidence: Claude Code `Read` ("PNG, JPEG, GIF, and WebP files are returned as visual content", https://code.claude.com/docs/en/tools-reference); OpenCode `read` ("passes PNG, JPEG, GIF, WebP, and PDF files to the model, up to 20 MiB", https://opencode.ai/docs/tools/#read), the smallest documented ceiling; Codex `view_image` and agy as recorded in GH-162's design (Assumed Behaviors); `crates/agents/src/backend.rs:claude_args` (`--add-dir`) - Design effect: only these four types up to 20 MiB are listed (finding I001). Every listed image is stored as Slack serves it, so the accepted inputs are exactly the documented reader inputs - Confirmed: Yes (from documentation; proven at the reader boundary by the L1 check in Verification Strategy)
- [x] An authorized `GET` of a Slack-hosted file's `url_private` answers with the file's own bytes, and its `content-type` may be a non-image type - Evidence: the file object page ("points to a URL with the file contents"; both URLs require the bearer header). An OpenClaw report (https://github.com/openclaw/openclaw/issues/63523) says a direct `curl` of `url_private` with the bot token "works fine". There, a PNG failed only when a redirect lost the `Authorization` header and the target served an HTML sign-in page. The slack.green test above observed `application/force-download` on a correct download - Design effect: the download targets `url_private` and sends the bearer token there once, through the transport as GH-162 configures it (redirects followed without authorization). The answer is accepted only when its body starts with a PNG, JPEG, GIF or WebP signature, and the stored file's extension comes from that signature. The `content-type` header is not read. A sign-in page or any other non-image body is a failed download, never stored. Proof: the adapter contract fixture in Verification Strategy (finding I002) - Confirmed: Yes from documentation and the published observations. Observing a live download needs the owner's Slack credentials, which agents do not read, and the reviewer did not ask for one
- [x] ureq 3.5.2 can bound one response's read: `Body::with_config().limit(n)` "helps prevent memory exhaustion from very large response bodies". A body exactly equal to the limit is allowed, and reading beyond it returns `Error::BodyExceedsLimit`. The limit counts bytes after decoding (`~/.cargo/registry/src/*/ureq-3.5.2/src/body/mod.rs:497-512`) - Design effect: the image download's read stops after 20 MiB whatever Slack's `size` or the response's headers say (finding I005) - Confirmed: Yes (library source)
- [x] An existing `Turn.text` and `Answer.text` can hold longer text without any record change - Evidence: `crates/daemon/src/conversation.rs:Turn` (`text: String`), `crates/daemon/src/owner.rs:Answer` (`text: Option<String>`) - Confirmed: Yes

#### Quality Assurance Mechanisms
- [ ] Rust quality gate — Enforces: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`, `cargo test --workspace` — Config: `.github/workflows/ci.yml`, `lefthook.yml` — Covers: project-wide — Status: `adopted`. No new dependency: `sha2` is already in the daemon.
- [ ] Slack adapter contract tests — Enforces: manifests, envelope parsing, catch-up, `events()`, `check_setup` against recorded responses — Config: `crates/integrations/tests/slack_contract.rs` — Covers: `crates/integrations/src/channel/slack.rs` — Status: `adopted`
- [ ] CLI integration tests with `SlackStub` and the recording channel — Enforces: daemon answers and conversations end to end — Config: `crates/cli/tests/owner_channel_int.rs`, `owner_direct_message_int.rs`, `support/slack_stub.rs`, `support/recording.rs` — Covers: `crates/daemon/src/owner.rs`, `conversation.rs` — Status: `adopted`

### Problem to Solve

When the owner shows the factory something in an image in a Slack reply, the agent reading the reply never sees it. The owner has to share it again another way, and an image-only reply answers the question with an empty text.

### Current Challenges

- `message_event` accepts a message with files but reads only `text`. It never reads the `files` array, so an image-only reply becomes text `""` (`slack.rs:message_event`).
- `answer_by_reply` writes an answer file with an empty Answer section and resolves the decision (`owner.rs:answer_by_reply`, `write_answer`).
- `http::Response.body` is a `String`, so image bytes fail to read (`http.rs`). GH-162 changes it to bytes, read whole with no size limit. A file's listed `size` does not bound what the response actually returns.
- Neither manifest asks for `files:read`, which Slack requires to download a file.

### Requirements

#### Functional Requirements

- FR1 (AC-110): Each image the adapter lists (Slack-hosted, `image/png|jpeg|gif|webp`, `size` at most 20 MiB) on an owner's message the daemon takes in is downloaded from its `url_private` when the daemon takes the message in, after the owner check and the decision to take it (`GH-163-design-146`), and, when the body starts with one of the four image signatures, stored under `<state>/sources/slack/` with the bytes Slack served and the extension of that signature. The text handed on as the owner's message names each stored image's absolute path as a markdown image reference. This covers decision replies, conversation messages and mentions, channel and direct message, live and caught up. The message's text routes the image to the same agents it reaches today: the answer file, the lead's conversation item, and the owner's words given to an issue.
- FR2 (AC-110): A message with an image and no text is handed on with the image reference as its text. A message that listed at least one image, has blank text and stored none of its images is not taken as an answer or a turn. A message that listed no image is handed on exactly as today, whatever its text: a bare mention of the bot, whose text is empty once the mention is stripped, still opens or continues a conversation (`docs/design/owner-replies-design.md`, Conversation entry points; finding I007).
- FR3 (AC-110, owner's answer): A failed download (any `HttpError`, including a body that exceeds 20 MiB, a final answer that is not `2xx`, or a body that does not start with a PNG, JPEG, GIF or WebP signature) is handled as other Slack failures are: one `channel-error` naming the file id and the error, appended while its message is taken, and the message goes on in the same pass without that image.
- FR4 (AC-107): The channel manifest asks for exactly `app_mentions:read`, `channels:history`, `groups:history`, `chat:write`, `files:write`, `users:read`, `reactions:write`, `files:read`. The direct-message manifest adds `files:read` to its scopes.

#### Non-Functional Requirements

- **Image work only for owners' messages**: no Slack file request is made for a message from someone who is not an owner (AC-012), or for an owner's message the daemon does not take in (outside any decision or conversation, or already a turn). Source: finding I005; `GH-163-design-146`.
- **Daemon loop cost**: a file is requested only when Slack's own `size` for it is at most 20 MiB. That only avoids requests that cannot succeed. The memory bound is the read itself: the image download reads at most 20 MiB of body and fails beyond that, whatever the listing, the headers or a redirect target say. Each image is written to disk before the next is requested, so at most one image body (≤ 20 MiB) is in memory. Each request is bounded by the transport's 60 s timeout, which covers the body read. A message's images are downloaded serially while it is taken, so one message with ten images (Slack's per-message maximum) can delay the rest of that pass, the owner's later buttons, commands and replies and the board's changed items included, by up to ten minutes in the worst case. They are handled after the downloads in the same pass. Nothing is held for a later pass. The daemon has no responsiveness target: the owner removed the 5-second one (`GH-163-design-145`). Source: finding I005; the owner's answers (`GH-163-prd-140`, `GH-163-spec-144`) set the failure handling and ask to skip edge cases, so no queue or budget is added.

## Acceptance Criteria (AC) - EARS Format

### Images reach the agents (AC-110)

- [ ] **When** the owner replies with text and one PNG image in an open question's thread, the system shall store the image under `sources/slack/` with bytes equal to the download, and the answer file `sources/answers/<decision>.md` shall hold the owner's text followed by `![image](<absolute path>)`.
- [ ] **When** the owner replies with only an image to an open question, the system shall answer the question with the image reference as the answer text. The Answer section shall not be empty.
- [ ] **When** the owner's message with an image starts or continues a conversation with the lead, the lead's conversation item body shall show the image reference in the message.
- [ ] **When** the lead gives that message to an issue (`owner_source`) or routes it as an answer (`answer_with`), the written source shall carry the same image reference.
- [ ] **When** a message with an image is read back by catch-up after a reconnect, or in a direct message, the system shall handle it as a live channel message (adapter contract: the event lists the file).
- [ ] **When** a stored image is referenced in an answer source the daemon wrote, an agent launched by the factory shall view it (L1 check, Verification Strategy).
- [ ] **If** a file is not one of the four image types, is larger than 20 MiB by its `size`, is not hosted by Slack (`mode: external`), or its `url_private` is not `https` with host exactly `files.slack.com`, **then** the adapter shall not list it, no request shall be made for it, and the message shall be handled as today.
- [ ] **If** a message comes from someone who is not an owner, or the daemon does not take it in, **then** the system shall make no file request for it.
- [ ] **If** a reply with an image is handed over again while its issue's answers already hold its answer source and the decision is still open, **then** the system shall make no file request, keep the answer source and stored image unchanged, and answer the decision (`docs/design/owner-replies-design.md`, one effective answer; review Conflict-005).

### Failures are ordinary Slack failures (owner's answer)

- [ ] **When** Slack answers the bearer `GET` of an ordinary PNG's `url_private` with `200`, the PNG's bytes and `content-type: image/png` or `application/force-download`, the system shall store the image with bytes equal to those served and the extension `.png` (finding I002).
- [ ] **If** the download fails (no answer, an error status, a body over 20 MiB, or a body that does not start with a PNG, JPEG, GIF or WebP signature, such as an HTML sign-in page), **then** the system shall log one `channel-error` naming the file id and the error, and hand the message on in the same pass without that image.
- [ ] **If** an image is listed with `size` at most 20 MiB but its response body is longer than 20 MiB, **then** the download shall stop reading after 20 MiB and fail, one `channel-error` shall be logged, the message's text shall carry no reference to that image and no file shall be stored for it, and a later owner action in the same pass (a reply to another open question) shall be handled (finding I005).
- [ ] **If** every image of a message with no text fails, **then** the system shall not answer the question and shall not file a conversation turn, and the decision shall stay open.
- [ ] **When** the owner sends a message with no files that only mentions the bot, the system shall open or continue the conversation exactly as today (finding I007).

### Permissions (AC-107)

- [ ] (ubiquitous) `channel_manifest()` shall ask for exactly the eight bot scopes FR4 lists, and `direct_message_manifest()` shall ask for `chat:write`, `files:read`, `files:write`, `im:history`, `im:write`, `reactions:write`, `users:read`.
- [ ] **If** a direct-message bot token lacks `files:read`, **then** the setup check shall refuse it with the existing `CANNOT_MESSAGE_DIRECTLY` text, and a token holding exactly the new list shall pass.

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|---|---|---|
| Existing | `crates/integrations/src/http.rs` | `Response.body: Vec<u8>` and `RedirectAuthHeaders::Never` set explicitly (GH-162 step 1, reused unchanged). `Request` gains `limit: Option<u64>`; `Ureq::send` reads the body with `with_config().limit(limit.unwrap_or(u64::MAX))` |
| Existing | `crates/integrations/src/channel/mod.rs` | `ChannelFile { id, url }`; `files: Vec<ChannelFile>` on `ChannelEvent::Reply` and `ChannelEvent::Said`; `Channel::image`; `Image` |
| Existing | `crates/integrations/src/channel/slack.rs` | Lists viewable image files in `message_event` and carries them on `Raw::Message` / `Raw::Mention`; `image` downloads one's `url_private` with the bearer token and a 20 MiB read limit, and accepts it by its leading bytes. Both manifests add `files:read` |
| Existing | `crates/daemon/src/owner.rs`, `conversation.rs` | `on_reply` / `on_said`, once they decide to take an owner's message, request its images through `Channel::image`, write each under `sources/slack/`, append each failed image's `channel-error`, add the references, and skip a message that listed images, has blank text and stored none. `take_channel_events` is unchanged |
| Existing | `crates/daemon/src/issues.rs:write_source` | GH-162's byte-capable `write_source` (staged in `sources/staging/`, then renamed), called unchanged for `slack/<hex16>.<ext>` |
| Existing | `crates/cli/tests/support/recording.rs`, `slack_stub.rs`; `crates/integrations/tests/slack_contract.rs` | Test doubles build `files` and answer `image`. The stub serves a file download and fails a body longer than `request.limit`, as `Ureq` does |
| Existing | Every `http::Request` literal (`server/src/version.rs`, `cli/tests/support/git_http.rs`, `integrations/src/github.rs`, `tracker/linear.rs`, `channel/slack.rs`, `daemon/src/app.rs`) | Adds `limit: None`, keeping today's read |
| Existing | `docs/GUIDE.md` (Slack permission lists) | Name `files:read` |
| Existing (updated with this design) | `docs/design/owner-interface-design.md` (Slack row), `docs/design/slack-direct-message-design.md` (channel manifest obligations; direct-message scopes) | Name `files:read` and the file download; the channel manifest's scopes are FR-3's list |
| Existing (updated with this design) | `docs/design/factory-core-design.md`, `docs/design/issue-cleanup-design.md`, `docs/design/issue-filter-design.md` | The 5-second responsiveness target and its citations are removed, as the owner asked (`GH-163-design-145`); their mechanisms are unchanged |

### Integration Points
- **Integration Target**: `Slack::image` (adapter) and `Daemon::on_reply` / `on_said` (daemon).
- **Invocation Method**: `Channel::events()` and the taking of events as today. When `on_reply` or `on_said` takes an owner's message with `files`, it calls `Channel::image(file)` for each listed file in Slack's order.

### Code Inspection Evidence

| File/Function | Relevance |
|---|---|
| `slack.rs:message_event` | Single parse point for Socket Mode and `catch_up`. Accepts `file_share` today |
| `slack.rs:event_of`, `events` | Hands events over once, oldest first |
| `slack.rs:send_api`, `upload` | Bearer request building; `upload` sends a request to an absolute URL outside `api` |
| `http.rs:check`, `Ureq::new` | Status classification; the transport's redirect behavior |
| `owner.rs:take_channel_events`, `take_channel_event` | Events are taken once; every event is taken and the first error reported after the rest |
| `owner.rs:on_reply`, `reply_reaches`, `answer_by_reply`, `write_answer`; `conversation.rs:on_said` | Owner check, then answer or conversation; `on_said` ignores messages outside a conversation and messages already a turn |
| `conversation.rs:file_turn`, `turn_text`; `corrections.rs:owner_words`, `owner_source`, `answer_with` | Said → `Turn.text` → item body and the issue's owner-words source |
| `slack.rs:check_direct_message_scopes` | Exact-scope check derived from `direct_message_manifest()` |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| crates/integrations/src/channel/slack.rs:channel_manifest | Channel app bot scopes | transform | Adds `files:read`, giving AC-107's eight scopes exactly. The contract test named for 0.7.2 is renamed and asserts that list. The setup page serves the manifest function, so it follows | crates/integrations/src/channel/slack.rs:420-438; crates/integrations/tests/slack_contract.rs:1200-1215 (`the_channels_manifest_is_exactly_the_one_0_7_2_asks_for`) |
| crates/integrations/src/channel/slack.rs:direct_message_manifest + check_direct_message_scopes | Direct message app scopes and the setup check that compares them | transform | Adds `files:read`. The check derives its required set from the manifest, so it requires `files:read` with no code change. `files:read` is in both manifests, so it is never channel-only. The check runs only from setup (`crates/cli/src/setup_checks.rs:slack`), not at daemon start, so an existing direct-message install keeps talking until the owner saves setup again. Then the existing text tells them to paste the manifest and reinstall. The channel check still compares no scopes (preserve) | crates/integrations/src/channel/slack.rs:441-463, 1221-1239; crates/integrations/tests/slack_contract.rs:1222-1240, 2141-2190 |
| existing installs without files:read | Owners already on Slack | preserve | As with `reactions:write`, an existing app keeps working. Only its downloads fail, and each failure logs one `channel-error` (FR3). Text is handed on as today, and an image-only message is not taken (FR2). Reinstalling from the new manifest makes images readable, as the owner was told (`GH-163-spec-139`) | docs/design/error-clear-in-thread-design.md:497 (precedent: reactions:write); owner's answer GH-163-prd-140 ('An image that fails to download is an ordinary error, handled as other Slack API failures are.') |
| crates/daemon/src/owner.rs:answer_by_reply | Image-only reply answering a decision | preserve | Unchanged. It receives text that already holds the image reference; a blank message never reaches it. The owner's MCP session (`session.rs:513`) calls it unchanged | crates/daemon/src/owner.rs:1431-1460, 1242-1250 |
| crates/daemon/src/conversation.rs:Turn + file_turn | Conversation turns with images | preserve | `Turn` and its JSON are unchanged. The image reference is part of `Turn.text`, so `file_turn`, `turn_text`, `owner_words` and `answer_with` carry it with no edit. The image file is under `sources/`, which agents read, and not in the isolated directory | crates/daemon/src/conversation.rs:25-39, 220-290; crates/daemon/src/corrections.rs:268-293 |
| crates/integrations/src/channel/mod.rs:ChannelEvent | Adapter/daemon event contract | transform | `Reply` and `Said` gain `files: Vec<ChannelFile>`. `Channel` gains `image`, with a default that refuses, so channels without files need no code. Events are still taken in the pass that receives them, so the former-place boundary of `slack-direct-message-design.md` (AC-109) holds. Constructors are updated in `slack.rs`, `recording.rs` and `slack_contract.rs` (empty `files` where none) | crates/integrations/src/channel/mod.rs (ChannelEvent::Reply, ChannelEvent::Said, trait Channel); crates/cli/tests/support/recording.rs:88, 121; crates/cli/tests/support/slack_stub.rs |
| crates/integrations/src/http.rs:Response.body + Request | Binary HTTP bodies, shared with GH-162; the read bound | transform | Becomes `Vec<u8>` exactly as GH-162's design specifies, with its explicit `RedirectAuthHeaders::Never` kept. Whichever issue merges second takes the other's change rather than making its own. `Request.limit` is new here. Every other caller, GH-162's image requests included, passes `None` and keeps the unlimited read GH-162 specifies, so their behavior is unchanged. The issue merged second adds `limit: None` to the other's new literals | crates/integrations/src/http.rs:37-43, ~183; GH-162 worktree docs/design/tracker-issue-images-design.md:54, 125, 258, 441 |
| docs/GUIDE.md:79-80 | Setup guide permission list | transform | Both lists name `files:read`. The direct-message list gives its purpose ("reading images you attach") | docs/GUIDE.md:79-80 |
| docs/design/slack-direct-message-design.md, docs/design/owner-interface-design.md | Recorded Slack scope obligations | transform (done in this design step) | The channel manifest was bound to 0.7.2's exact value and the direct-message manifest to six scopes, which AC-107 as the owner settled it (`GH-163-prd-140`) replaces. The channel manifest obligations and verification now refer to FR-3's list; the direct-message list, criterion and scope reasons add `files:read`; the owner-interface Slack row adds `files:read` and the file download. Setup still derives required and channel-only scopes from both manifests, so `files:read` is required in a direct message and never channel-only | docs/design/slack-direct-message-design.md (Overview, Acceptance Criteria, Slack adapter Manifests, Data Contracts Manifests, Verification Strategy); docs/design/owner-interface-design.md External Resources Used |
| crates/daemon/src/records.rs:last_activity + crates/cli/src/daemon_cmd.rs:catch_up_start + crates/integrations/src/channel/slack.rs:events, catch_up | Where a restarted listener starts reading what the owner sent, and how received messages wait to be taken | preserve | Unchanged. Catch-up keeps reading Slack messages newer than the wall-clock time of the last `events.jsonl` line; the inbox stays in memory. Image downloads during the taking of a batch lengthen the window in which records written for earlier messages can pass a later message's Slack time, so a stop then can lose that later message. Nothing is added for it: the owner settled that losing a received message across a stop is an edge case to skip (`GH-163-design-146`) | crates/daemon/src/records.rs:163-190; crates/cli/src/daemon_cmd.rs:603-642; crates/integrations/src/channel/slack.rs:1120-1139, 1415-1442, 1486-1497, 1709-1728; GH-163-design-146 |
| crates/daemon/src/lib.rs:pass_parts + corrections.rs:issues_held_by_turns | An issue's results are held from the receipt of the owner's message in its conversation | preserve | Unchanged: messages are taken in `take_channel_events`, before `consume_finished` and `reconcile`, and the downloads run while a message is taken, so also before them | crates/daemon/src/lib.rs:646-725; crates/daemon/src/corrections.rs:861-872; docs/design/owner-replies-design.md Applying the judgment |
| crates/daemon/src/owner.rs:on_reply + answer_by_reply | A reply handed over again by catch-up after a stop that followed the issue's save of the answer and preceded the decision's save | preserve | One effective answer per reply (`docs/design/owner-replies-design.md`, Acceptance Criteria and Restart). Today a replay rewrites `answers/<id>.md` with the same text. With images it could rewrite the file without an image whose second download failed, changing an answer the issue already holds. So the existing membership check (`record_of(key).answers` contains the answer source's path) moves to the start: when it holds, `on_reply` requests no image and `answer_by_reply` writes no source and appends nothing, and the decision is finalized through `resolve` as today. This is not the received-message loss the owner waived (`GH-163-design-146`): the message was taken and its answer adopted (review Conflict-005). A replay before the issue's save writes the answer as a first receipt does | crates/daemon/src/owner.rs:1391-1460 (on_reply, answer_by_reply), 1241-1250 (write_answer); crates/daemon/src/issues.rs:2171-2178 (write_source returns `store.source(rel)` as the recorded path) |
| crates/integrations/src/channel/slack.rs:mention_event + conversation.rs:on_said | A bare mention of the bot opens a conversation | preserve | `mention_event` strips the mention to an empty text and `on_said` files that turn. The blank check applies only to a message that listed images and stored none, so a fileless bare mention is routed as today | crates/integrations/src/channel/slack.rs:203-215, 1078-1100; crates/daemon/src/conversation.rs:162-200 |
| Daemon responsiveness target (factory-core NFR, cited by issue-cleanup and issue-filter designs) | A changed item acted on within 5 seconds | remove (done in this design step) | The owner asked to remove the target and revise this design without it (`GH-163-design-145`). The statements and the criterion that cite it are removed or reworded without a time bound; the off-loop deletion and filter run they justified stay as built | docs/design/factory-core-design.md Non-Functional Requirements, Architecture Overview; docs/design/issue-cleanup-design.md; docs/design/issue-filter-design.md |

## Design

### Change Impact Map

```yaml
Change Target: owner messages received from Slack
Direct Impact:
  - crates/integrations/src/channel/mod.rs (ChannelFile; ChannelEvent::Reply/Said.files; Channel::image; Image)
  - crates/integrations/src/channel/slack.rs (Raw files, message_event, image, manifests)
  - crates/daemon/src/owner.rs (on_reply: owner_text, which requests and stores the images of a message being taken)
  - crates/daemon/src/conversation.rs (on_said calls owner_text after deciding the message is a turn)
  - crates/daemon/src/owner.rs (answer_by_reply: the issue-answer membership check before the source is written)
  - crates/daemon/src/issues.rs:write_source as GH-162 changes it (bytes, staged in sources/staging/), called unchanged
  - crates/integrations/src/http.rs (Response.body bytes, from GH-162; Request.limit, read with ureq's body limit)
  - every http::Request literal (limit: None)
Indirect Impact:
  - Answer files, Answer.text, Turn.text, conversation item bodies, owner-words sources hold the reference line
  - docs/GUIDE.md, docs/design/owner-interface-design.md permission lists
  - test doubles constructing ChannelEvent / serving Slack
No Ripple Effect:
  - Decision, conversation and answer record schemas (no field added)
  - Routing of replies, mentions and commands; owner check; dedup by ts; order and pass in which events are taken
  - take_channel_events, issues_held_by_turns and the pass order; the catch-up start (last_activity), catch-up's own read (ts > start), the in-process reconnect from `seen`, the in-memory inbox and the held-back message after a failed thread lookup
  - Messages without images: same text, events and order as today
  - The transport's redirect policy (GH-162's Never, unchanged); the read of every response whose request has no limit
  - Owner MCP session answers; Slack posting and uploading
  - Agent prompts and item request wording (the reference is part of the owner's message value)
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| `ChannelEvent::Reply { decision, text, user, thread, ts }` | adds `files: Vec<ChannelFile>` | Yes | Internal crate API. All constructors are updated |
| `ChannelEvent::Said { text, user, thread, ts, mentioned, root }` | adds `files: Vec<ChannelFile>` | Yes | Same |
| `trait Channel` | adds `fn image(&self, file: &ChannelFile) -> Result<Image, ChannelError>`, default `Err(ChannelError("no files in this channel"))` | No | Default method |
| — | `pub struct ChannelFile { id: String, url: String }`; `pub struct Image { content_type: String, bytes: Vec<u8> }`, where `content_type` is `image/png|jpeg|gif|webp` as identified from the bytes' signature, from which the daemon takes the file's extension | No | New types in `channel/mod.rs` |
| `Raw::Message`, `Raw::Mention` | add `files: Vec<ChannelFile>` | Yes | `Raw` is public for contract tests only. Tests are updated |
| `http::Response { body: String }` | `{ body: Vec<u8> }` | Yes | As GH-162 specifies |
| `http::Request { method, url, headers, body, raw }` | adds `limit: Option<u64>`: the most body bytes the transport reads; a longer body is an `HttpError` | Yes | All literals add `limit: None`, which reads as today |

### Data Flow

```
Slack event or history message
  message_event: as today, plus files = ChannelFile { id, url: url_private } for each entry of `files` with
     mode != "external", mimetype image/png|jpeg|gif|webp, size ≤ 20 MiB,
     and url_private https with host exactly files.slack.com
  → Raw::Message | Raw::Mention { …, files }
event_of: as today; Reply and Said carry files (Commands carry none). No file request is made here.

Daemon::take_channel_events: unchanged (events taken once, in order, in the pass that receives them)
on_reply (Reply): not an owner → ignored-reply
                  → answer (reply_reaches) or conversation (on_said with the decision as opening)
                  answer to an issue whose answers already hold sources/answers/<id>.md (a replay after the issue's save)
                     → no image request, no source write; resolve the decision as today
on_said: not an owner → ignored-message; not in a conversation and not opening one → nothing;
         ts already a turn → nothing
         → only here, and before writing anything else for the message: text = owner_text(said)
owner_text, when files is empty: text = Slack text, unchanged (a bare mention's "" included); nothing below runs
owner_text, when files is non-empty, for each file in Slack's order:
        channel.image(file):
           Ok(Image) → write_source("slack/<hex16(sha256(file id))>.<ext>", bytes) (staged in sources/staging/, then renamed)
                       → line "![image](<absolute path>)"
                       (a write io::Error → propagates as DaemonError for this event, as store failures do today)
           Err(e)    → event {"event":"channel-error","file":id,"error":e}
     text = owner text, then "\n\n" (when both are non-empty), then the lines joined by "\n"
     text.trim() empty (no text and no stored image) → the message is not taken (not an answer, not a turn)
  → write_answer → sources/answers/<id>.md (decision answers)
  → Turn.text → file_turn item body; owner_words / answer_with (conversations)

Slack::image(file):
  GET file.url (url_private), Bearer bot token, limit 20 MiB
     (transport as GH-162 sets it: redirects followed without authorization;
      Ureq reads at most 20 MiB of body; a longer body → HttpError, nothing more is read)
     HttpError → ChannelError(message)
     check: non-2xx → ChannelError("HTTP <status>")
     2xx: leading bytes →  89 50 4E 47 0D 0A 1A 0A          → image/png
                           FF D8 FF                         → image/jpeg
                           "GIF87a" | "GIF89a"              → image/gif
                           "RIFF" <4 bytes> "WEBP"          → image/webp
                           anything else                    → ChannelError("not a viewable image")
          → Ok(Image { content_type from the signature, bytes }); the content-type header is not read
```

### Main Components

#### Slack adapter
- **Responsibility**: list the image files of a received message that the agents can open; on request, download one with the bot token.
- **Interface**: `ChannelEvent::{Reply, Said}.files`; `Channel::image(&ChannelFile)`. The download request is built like `send_api` (bearer header) but to the file's absolute `url_private`, as `upload` already sends to an absolute URL, with `limit: Some(20 MiB)`. The image type comes from the body's signature (Data Flow), in one private function beside `image`. Every failure maps to `ChannelError`, as `send_api` does.
- **Dependencies**: `http::Transport` with byte bodies and the per-request read limit.

#### Owner message intake (daemon)
- **Responsibility**: get the images of an owner's message the daemon takes in, publish them where agents read them, and turn them into part of the message text before routing it.
- **Interface**: one private function, `owner_text(&self, said: &Said) -> Result<Option<String>, DaemonError>`, called by `on_reply` before `answer_by_reply` and by `on_said` before the turn is pushed, so after the owner check and the decision to take the message. For an answer to an issue, `on_reply` first runs the issue-answer membership check that `answer_by_reply` already holds (the issue's `answers` contains `store.source("answers/<id>.md")`); when it holds, it skips `owner_text` and `answer_by_reply` skips `write_answer` and the append, keeping the adopted source, and the decision is resolved as today with the Slack text as `Answer.text`. The owner's MCP session reaches the same `answer_by_reply`, so a second answer in that window also keeps the adopted source. With no files it returns the Slack text unchanged. With files it calls `Channel::image` for each file in Slack's order and writes each image before requesting the next, appends each failed image's `channel-error`, propagates a store failure, and returns `None` when the text is blank and no image was stored, which ends the event. `Said` gains `files`.
- **File**: `write_source("slack/<name>", &image.bytes)`, GH-162's byte-capable writer, which owns the staging location. The name is the first 16 hex characters of `sha256(file id)` and the extension of the signature's type (`jpeg` → `jpg`, otherwise the subtype). The same file id always gives the same name, so a message read again before its answer is adopted replaces its file atomically with the new download.

### Selected Design

The adapter, which already owns Slack HTTP and the token, lists a message's images that the agents can open, from the event itself, and downloads one on request: the file's `url_private`, read to at most 20 MiB, accepted when its bytes are a PNG, JPEG, GIF or WebP image. The daemon, which owns `sources/` and decides whether a message is taken in, requests the images of an owner's message when it takes the message in, stores each one as it arrives, and writes each stored image's path into the message's text as a markdown image reference. That text already reaches every agent that reads the owner's reply, so answers, conversation turns, owner-words sources and routed answers carry the image without any change to their records or writers. An image-only message has a non-empty text, so it is an answer. A failed download is an ordinary Slack failure: logged once, the message goes on without it, and a message that listed images but has no text and no stored image is not taken. Messages without images take today's path. How the daemon keeps owners' messages across a restart is left as it is today, and nothing is added for a message received but not taken before a stop (`GH-163-design-146`; Design Boundaries).

Added design surface:

- **Addition**: `files` on `ChannelEvent::Reply` and `ChannelEvent::Said`, and `Channel::image` with `ChannelFile` / `Image`.
  - **Current evidence**: AC-110 needs the image bytes in `sources/`. ADR-0007 and AC-035 keep Slack's token and URLs in the adapter, and only the daemon knows the state directory and whether it takes a message in (AC-012, `on_said`).
  - **Lower-surface insufficiency**: downloading inside `event_of` needs no trait method, but it runs before the owner check and holds every body of a batch until the daemon reads it (finding I005, first review). The daemon requests only after the owner check and its decision to take the message, and writes each image to disk as it arrives.
  - **Subtraction result**: no route for the image to reach `sources/`, so AC-110 is unmet; or file work for non-owners' messages, against AC-012's "responds only to them".
- **Addition**: the listing rule (four types, `size` ≤ 20 MiB, Slack-hosted, `files.slack.com`).
  - **Current evidence**: the documented readers view PNG, JPEG, GIF and WebP, OpenCode up to 20 MiB; Slack accepts other image types and files up to 1 GB. The owner asked to skip cases the agents cannot read (`GH-163-spec-144`). Slack's guidance limits the token to its file host.
  - **Lower-surface insufficiency**: listing every image hands the agent a file its reader may refuse, and spends a request of up to 60 s in the daemon's loop on a file whose read is certain to fail; listing without the host check sends the token wherever an event's URL points.
  - **Subtraction result**: requests that cannot deliver an image block the owner's later actions, or the bot token is sent outside Slack.
- **Addition**: `Request.limit` and the 20 MiB limit on the image download.
  - **Current evidence**: the body is read whole (GH-162 specifies an unlimited read), and Slack's `size` describes the file, not the response. An error page, a redirect target or a misreported file can return more, and the read happens in the daemon's loop, before any check (finding I005).
  - **Lower-surface insufficiency**: checking `size` or the body length after the read leaves the allocation unbounded. A global transport limit would change GH-162's tracker reads and every other caller. A second transport method would duplicate the request path that every `Transport` implementation owns (GH-162's reasoning).
  - **Subtraction result**: one oversized response can exhaust the daemon's memory, stopping the later owner actions it should handle.
- **Addition**: the signature check that accepts a download and names its extension.
  - **Current evidence**: a correct Slack download can carry `application/force-download` (slack.green), and a failed one can be a `200` HTML sign-in page (OpenClaw report) (finding I002).
  - **Lower-surface insufficiency**: trusting `content-type` rejects correct downloads, so an ordinary screenshot is lost and AC-110 fails. Accepting any `2xx` stores a sign-in page as an image the agent cannot view. The signature check both rejects such a body and names the file's extension, so the extension needs no second source.
  - **Subtraction result**: either ordinary images are refused, or non-images are stored and referenced as images.
- **Addition**: the folder `sources/slack/` with deterministic image files.
  - **Current evidence**: agents read only `sources/` (the guard denies the isolated directory), and the file must outlive the event for every later item that reads the answer.
  - **Lower-surface insufficiency**: the folders that exist hold text sources keyed by decision or issue. GH-162's `sources/issues/<key>/` is removed with the issue snapshot, which an answer file outlives.
  - **Subtraction result**: no agent-readable file, so AC-110 is unmet. The files stay as long as the answer files that name them, which are not removed today.

Removed in earlier revisions: Slack thumbnails as a fallback, `files.info` for every image, a separate classification of failures that may pass, the daemon's `waiting` queue, and `RedirectAuthHeaders::SameHost` (findings I001–I005; the owner's `GH-163-spec-144`). Replaced: `url_private_download` by `url_private`, the `content-type` check by the signature check (I002), and the post-read size check by the read limit (I005). Removed after the owner's answer `GH-163-design-146`: everything added to keep a received message across a stop (the intake mark, `channel-taken.json` and its catch-up change, the batch pre-pass and its channel re-reads, FR5 and its restart criteria, the reuse of an already stored image). Images are requested when the message is taken.

The selected design adds these surfaces and nothing else.

### Data Contracts

#### Channel::image

```yaml
Contract: ovenspring_integrations::channel::Channel::image(&ChannelFile)
Input: a ChannelFile from ChannelEvent::{Reply, Said}.files (url: the file's url_private, https://files.slack.com/..., checked at listing)
Output:
  Ok(Image { content_type, bytes }): bytes as downloaded, at most 20 MiB, starting with a PNG, JPEG, GIF or WebP signature;
    content_type is image/png, image/jpeg, image/gif or image/webp, from that signature (the response's content-type header is not read)
  Err(ChannelError(message)): any transport failure, a body over 20 MiB, a non-2xx final answer, or a body with none of the four signatures
Invariants:
  - the bot token is attached only to the listed https://files.slack.com URL, and to the Web API as today; redirects never carry it
  - one call makes at most one download request
  - one call holds at most 20 MiB of body in memory
```

#### Owner message text

```yaml
Contract: the text passed on as an owner's Reply or Said
Input: the event's text and files, after the daemon decided to take the message in
Output:
  Guarantees: equals the Slack text when files is empty; otherwise the Slack text, a blank line when the text is non-empty, then one line "![image](<absolute path>)" per stored image in the order Slack listed them
  Each named path exists with complete bytes (write_source: staged in sources/staging/, then renamed) before the text naming it is written
  A reply whose answer source the issue already holds is not re-read: no image request, the source is kept
  On Error: an image write failure propagates as DaemonError for its message (reported after the other events, as today)
Invariants:
  - with no files, the text is the Slack text, routed as today even when blank (a bare mention)
  - with files, a blank text with no stored image is never routed
  - images are requested only for a message the daemon has decided to take, after the owner check
  - a failed image's channel-error is appended while its message is taken
  - no file request is made for a non-owner's message, a message not taken, or a file not listed
  - events are taken in the same pass and order as today
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|---|---|---|---|---|---|
| `files[]` | Slack event JSON → `Raw.files` → `ChannelEvent.files` | transformed | Slack file object → `ChannelFile { id, url }` | `id`, `mimetype`, `mode`, `size`, `url_private` | Only files passing the listing rule are kept |
| `Image.bytes` | adapter → daemon → file | preserved | bytes | agent CLI image reader by extension | Extension from the signature-derived `content_type`, one of `png`, `jpg`, `gif`, `webp` |
| image path | daemon → owner text → answer file / `Turn.text` / item body / owner-words source | transformed | `![image](<absolute path>)` on its own line | Markdown image destination in angle brackets, so a space in the state path parses (same form as GH-162) | `<` and `>` cannot occur in the path, which the daemon builds from the state root and a hex name |
| download error | adapter → `events.jsonl` | transformed | `{"event":"channel-error","file":"<id>","error":"<masked>"}` | dashboard event list as other `channel-error` lines | Once per failed image of a taken message, while the message is taken |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| External (Slack) | app without `files:read`, no connection, timeout, 403, 5xx, a body over 20 MiB, a sign-in page | `HttpError` (the read limit included), non-2xx, signature check → `ChannelError` | `channel-error` once; message routed in the same pass without that image; a message left blank is not taken | text still reaches the agent; the failed image does not; the dashboard shows the error. An image-only reply leaves the question open, and the owner can reply again |
| Infrastructure | cannot write the image file | `io::Error` | propagates from `take_channel_event` like other store failures | as other store failures today |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Hybrid. The shared foundation (byte `Response`, GH-162's byte `write_source`) comes first, then one vertical slice from Slack event to answer file, then the manifests.
**Selection Reason**: every download depends on byte bodies, and GH-162 introduces the same foundation in parallel.

### Technical Dependencies and Implementation Order

1. **Byte `Response`, `Request.limit`, and GH-162's byte-capable `write_source`**
   - Technical Reason: required to download and store any image within the memory bound.
   - Prerequisites / Dependent Elements: GH-162's step 1 and its `write_source` change. If GH-162 is merged when this work starts, rebase on it and reuse its code unchanged. Otherwise make GH-162's changes as its design specifies (including `RedirectAuthHeaders::Never`, and `write_source(rel, content: impl AsRef<[u8]>)` staging in `sources/staging/` then renaming). The issue merged second takes the other's version during rebase.
2. **Adapter: `files` in `message_event`, `Channel::image`**
   - Technical Reason: the riskiest part (Slack's file shapes and the listing rule), proven by contract tests.
   - Prerequisites: 1.
3. **Daemon: an owner's images requested when the message is taken in, stored and referenced in its text, a blank message with failed images skipped, an adopted answer kept on replay; then the L1 reader check**
   - Technical Reason: delivers AC-110 end to end.
   - Prerequisites: 1, 2.
4. **Manifests, contract tests, GUIDE and owner-interface-design lists**
   - Technical Reason: AC-107. Independent of 2 and 3, but meaningful only with them.

### Migration Strategy

No data migration: no record changes shape and none is added. Existing Slack apps keep working without `files:read`. Their downloads fail and are logged (FR3) until the owner pastes the new manifest and reinstalls. An existing direct-message install is refused by the setup check only when the owner saves setup again, and the existing text tells them to reinstall. Telling upgrading owners to reinstall belongs to the release, outside this repository change, as it was for `reactions:write`.

## Security Considerations

- **Authentication & Authorization**: the bot token is sent only to `https` URLs whose parsed host is exactly `files.slack.com`, checked when the file is listed, and to the Web API as today. Redirects never carry it (GH-162's `RedirectAuthHeaders::Never`, unchanged). `files:read` is the least scope that allows the download. No file request is made for a non-owner's message.
- **Input Validation**: file names never come from Slack. The path is the state root plus a hex hash plus one of four extensions. Only bodies of at most 20 MiB that start with a PNG, JPEG, GIF or WebP signature are stored, and the read never holds more than 20 MiB. The response's `content-type` is not trusted. The reference line contains no Slack-supplied text.
- **Sensitive Data Handling**: `channel-error` errors are masked as today. Image files are the owner's own message content, kept in the state directory that agents already read.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---|---|---|
| Slack file host | Yes (`Recorded` routes in `slack_contract.rs`; `SlackStub` in CLI tests serving a file URL with PNG bytes under `application/force-download`, an HTML body, 403, and a body longer than the request's `limit`, which it fails as `Ureq` does) | Adapter contract and daemon flows without a live workspace |
| Channel in daemon tests | Recording channel building `Reply` and `Said` with `files` and answering `image` per file id (Ok or Err) | Daemon storage and routing are the subject |
| Agent image reader | No (one real launch, L1) | Proves the stored form is viewed at the reader boundary |
| File system | No | The stored files and answer files are the observed outcome |
| HTTP server for the read limit | No double for `Ureq`: a plain-HTTP listener on `127.0.0.1` | The bound lives in the real transport's read, so only the real transport can prove it |

### Data Layer Testing Strategy

N/A. There is no database. Files are observed in a temporary state directory.

### Integration Verification Points

- Image-only and text-plus-image replies to an open question: the answer file content and the stored bytes (channel and direct message).
- A conversation message with an image: the lead's item body shows the reference.
- A failed image on an image-only reply: the decision stays open and one `channel-error` is logged. A failed image with text: the answer holds the text only, in the same pass.
- A message with an image from a non-owner, and an owner's message with an image outside any decision or conversation: no `image` call is recorded.
- A fileless message that only mentions the bot: the conversation opens as today.
- A replay after the issue's save: with the issue's `answers` holding `answers/<id>.md` (stored image referenced) and the decision still open, the same reply handed over again with its image's `image` answering `Err`: no `image` call is recorded, the answer file and the stored image are byte-identical to before, the issue's `answers` hold the source once, and the decision is answered.
- An owner's reply with text and a listed PNG (`size` in range) whose download body exceeds the limit, followed in the same pass by an owner's reply to another open question: one `channel-error` naming the file, the first answer holds the text only, nothing is stored under `sources/slack/`, and the second question is answered.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: for an owner's message the daemon takes in with listed images, the text every existing route writes equals the Slack text plus one `![image](<path>)` line per stored image, each path holds the bytes Slack served, which start with one of four image signatures, and a launched agent views it. No image read holds more than 20 MiB. Messages without images produce exactly today's text, events and order, a bare mention included. No file request is made for a non-owner's message, a message not taken, or a file not listed. Manifests list exactly AC-107's scopes.
- **Verification method**: `slack_contract.rs` for parsing (event, history, direct message; a PNG listed; a HEIC, a PDF, a PNG with `size` over 20 MiB, an external file and a URL on another host not listed), `image`, manifests and the setup check. The `image` fixture reflects Slack's documented and observed behavior: a `message` event whose PNG file object carries both `url_private` and `url_private_download` lists `url_private`; the download request goes to that URL with the bearer header and `limit` 20 MiB; `200` with PNG bytes under `content-type: application/force-download` and under `image/png` each give `Ok` with `image/png` and bytes equal to those served; JPEG, GIF and WebP bytes give their types; `200 text/html` with a sign-in page and 403 give `Err` (finding I002). An `http.rs` test runs `Ureq::send` against a `127.0.0.1` listener: with `limit` n, a body of exactly n bytes is returned whole; a body of n + 1 bytes, sent with and without `content-length`, returns `HttpError`; with no limit, the same body is returned whole (finding I005). CLI integration tests (`owner_channel_int.rs`, `owner_direct_message_int.rs`) for the Integration Verification Points, including the daemon's handling of an over-limit body and the later owner action. Existing suites unchanged, which shows messages without files behave as before.
- **Reader boundary (L1)**: at the end of step 3, once the daemon stores and references images, run the daemon path with the recording channel answering `image` with a PNG of known content, so the daemon stores it and writes the answer source as in production. Then launch the configured agent CLI through the factory's backend (`crates/agents/src/backend.rs`) with a prompt that reads that answer source and describes the image. The agent's description names the known content. Run it for the agent CLI configured on this machine; the other CLIs rest on their documentation (Assumed Behaviors).
- **Verification timing**: per implementation step.

### Early Verification Point

- **First verification target**: the adapter slice (step 2), with the `http.rs` read-limit test from step 1. A recorded `message` event with one PNG file lists it with its `url_private`; the excluded entries above are not listed. `image(file)` with a recorded PNG download under `application/force-download` yields `Ok(Image)` with the bearer header and the limit asserted; a `200 text/html` download yields `Err`.
- **Success criteria**: those contract tests pass.
- **Failure response**: correct the parse, listing rule or signature check in `slack.rs`, or the read limit in `http.rs`, before the daemon step builds on it.

### Output Comparison

- **Comparison input**: the existing Slack contract and CLI owner suites, whose messages carry no files.
- **Expected output fields**: every `ChannelEvent` field, answer file text and item body as today, with `files` empty, the same events taken in the same pass and order, no `image` call, and the same catch-up start (the existing `catch_up_start` test unchanged).
- **Diff method**: the existing assertions, unchanged except for constructing `files: vec![]`.
- **Transformation pipeline coverage**: "Slack JSON → Raw", "Raw → event_of → ChannelEvent", "Reply → answer file", "Said → Turn → item body/owner words". Each is unchanged for file-less messages and extended by the new cases above.

## Design Boundaries

- **Intentional limitations** (the owner: "skip edge cases like being unable to read something yourself", `GH-163-spec-144`):
  - Files that are not PNG, JPEG, GIF or WebP, files over 20 MiB, and files hosted outside Slack are not read.
  - Slack Connect file stubs (entries without a URL) are not read.
  - A download that fails, even one that could pass later, is not retried; the owner can reply again.
  - No thread notice when an image cannot be read. The owner's answer makes it an ordinary error (`channel-error`).
  - Images in the factory's own messages, in non-owners' messages and in messages the daemon does not take in are not requested.
- **Out of scope: keeping a received message across a stop** (the owner: "losing one is an edge case to skip", `GH-163-design-146`; AC-039 covers running steps and opened pull requests, not messages the daemon received but had not taken in):
  - Received messages wait in an in-memory inbox once Slack's delivery is acknowledged (`slack.rs:events`, 1415-1442).
  - The next start's catch-up begins after the wall-clock time of the last `events.jsonl` line (`records.rs:last_activity`; `slack.rs:catch_up`, 1486-1497), so a message received while a pass writes records, and stopped before it is taken, is not read again.
  - A message whose thread lookup fails is held back for a later `events()` while newer events are handed over (`slack.rs:1120-1139, 1419-1440`); a stop before it is taken loses it.
  - Startup catch-up fills the inbox on the socket thread, independently of the first pass (`daemon_cmd.rs:channel_for`), so the first pass can take in an issue's finished item before a re-read message is filed.
  - Image downloads while a batch is taken make that taking take longer, so records written for earlier messages of the batch can pass the Slack time of a later message received and not yet taken; a stop then loses it, and the owner can send it again. A message read again after a stop requests its images again.
- **Out of scope**: images in tracker issues are GH-162's scope. This design shares its transport and file naming.
- **Existing extension points used**: `Channel::events` and `ChannelEvent` (consumers: `owner.rs:take_channel_event`, the recording channel, `slack_contract.rs`); `Channel` default methods.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|---|---|---|---|
| Slack answers the bearer `GET` of `url_private` with a redirect whose target needs the token again (as the OpenClaw report saw on its download path) | High: images do not reach the agents | Low: Slack documents the direct bearer `GET` of `url_private`, and the same report saw a direct `curl` of it succeed | The target's sign-in page has no image signature, so each such image is a `channel-error` naming the file and `not a viewable image`, visible on the dashboard at the first real image; text keeps flowing, and nothing wrong is stored. The design stays valid otherwise |
| GH-162 and GH-163 change `http.rs` and `write_source` in parallel | Medium | High | Step 1 makes GH-162's change as its design states; the second issue to merge takes the first's code and adds `limit: None` to the other's new `Request` literals |

## References

- https://docs.slack.dev/messaging/working-with-files
- https://docs.slack.dev/reference/events/message/file_share
- https://docs.slack.dev/reference/objects/file-object
- https://slack.green/en/blog/slack-file-shared-event
- https://github.com/openclaw/openclaw/issues/63523
- https://code.claude.com/docs/en/tools-reference
- https://opencode.ai/docs/tools/#read
