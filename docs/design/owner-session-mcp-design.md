# Owner's Coding Agent Session through MCP Design Document

## Overview

An owner who works in their own Claude Code or Codex session sees in its status line when the factory waits on them. They read the request and answer or approve it in that session through Oven Spring's stdio MCP server (`ovenspring mcp`), without opening Slack. Each response goes to the repository's running daemon through a request file in the isolated directory, as the dashboard's cancel already does. The daemon applies it through the same handlers a Slack press or reply uses, so the work continues, the Slack message shows the request resolved, and reminders stop. An approval counts only when it is given in an MCP elicitation form, and only while the owner has turned the feature on in Settings (GH-108; PRD AC-092 to AC-097).

## Background and Context

### Prerequisite Documents

- `docs/prd/owner-decisions-in-slack-prd.md`: this design implements AC-092 to AC-097 and the revised AC-032 and AC-068. It also meets the Security NFR (MCP approvals carry no identity, and no launch reaches the server) and Success Criterion 6. It honors the Out of Scope rows: no channels, no MCP Events, nothing that tells a hook's answer from the owner's, and nothing that combines several repositories.
- `docs/prd/install-and-set-up-prd.md`: AC-059 (the session is one more owner surface once turned on), AC-012 (the Slack owners list governs Slack only), AC-013 (no credential enters the new setting), AC-001 (everything ships in the one `ovenspring` binary).
- `docs/prd/factory-recovery-prd.md`: AC-064 and its Security NFR (no launch reaches Oven Spring's MCP server, whether given to it or started by it), AC-067 (cancel through MCP).
- `docs/prd/merge-gate-prd.md`: AC-028 (a held merge's approval may come through MCP). The gate's `owner_approved` reads approvals by kind, issue and sha, and it stays unchanged.
- `docs/prd/sprint-management-prd.md`, `docs/prd/issue-design-and-implementation-prd.md` (AC-061): sprint, review and PRD approvals through MCP use the same path as every other approval.
- `docs/prd/record-export-prd.md` AC-046: the exported approval carries the MCP mark instead of a Slack user.
- `docs/prd/oven-spring-product-wide-prd.md`: the one-line summary now includes the session. Nothing else in it changes here.
- `docs/adr/ADR-0008-owner-session-status-line-and-mcp-server.md`: status lines plus a stdio MCP server. The registration's directory selects the one repository, Oven Spring writes no CLI configuration, and the server and command neither start nor stop the daemon. Every read of the Codex resource returns a valid tree. ADR-0008 leaves the MCP implementation to this design (Architecture Impact 2): see Selected Design, Addition 4.
- `docs/adr/ADR-0009-approvals-through-mcp-elicitation.md`: approval only through an elicitation form with an explicit affirmative value. The record says "through MCP", and nothing distinguishes a hook's answer.
- `docs/adr/ADR-0004-slack-socket-mode-channel.md` (trust boundary as revised by ADR-0009; the `Channel` trait stays the Slack interface, AC-035), `docs/adr/ADR-0005-file-board-and-state-outside-repository.md` (trusted records in the isolated directory), `docs/adr/ADR-0006-agent-launch-permissions-and-guard.md` (launch isolation and guard), `docs/adr/ADR-0007-daemon-owns-external-writes.md` (only the daemon writes to Slack and the tracker), `docs/adr/ADR-0001-rust-single-binary.md`.
- `docs/design/owner-reminder-threads-design.md`: `overview::waits` is the one reading of what waits on the owner. The status line and the MCP listing read it too.
- `docs/design/events-and-error-notices-design.md`: the Error notices row in Settings, the pattern for the new on/off row.
- Merged designs updated with this design so they state what it changes: `docs/design/owner-interface-design.md` (the responder shapes in answers, approvals and the download; the MCP entry beside Slack, Unsent → Answered through MCP; the `owner-session` Settings section), `docs/design/distribution-design.md` (the two owner-registered subcommands; `[owner_session]` in the configuration contract; `slack.owners` governs Slack), `docs/design/factory-core-design.md` (Oven Spring's server left out of launch MCP selection; approvals through the MCP inbox; the pull request links only exchanges with a recorded Slack permalink), `docs/design/antigravity-cli-design.md` (the agy allowlist criterion refers to that exclusion).

### External Resources Used

| Resource (project-tier label) | Feature-specific identifier | Notes |
|-------------------------------|-----------------------------|-------|
| Claude Code status line | `statusLine` `{type: "command", command, refreshInterval}` (code.claude.com/docs/en/statusline) | The guide's registration; the owner checked it on 2.1.335 (`sources/answers/GH-108-spec-100.md`) |
| Codex status-line provider | `openai/codex` at `rust-v0.173.0`: `codex-rs/tui/src/statusline_provider/descriptor.rs`, `codex-rs/tui/src/chatwidget/statusline_reader.rs`, `.../statusline_reader/resource.rs` (`decode_tree`), `codex-rs/tui/src/ui_tree.rs`, `.../ui_tree/decode.rs` | Entry point shape, one-second read timeout, envelope, `UiTree` JSON (`null` or a node; a bare JSON string is a node) |
| Codex MCP client | `codex-rs/codex-mcp/src/rmcp_client.rs` (`DEFAULT_TOOL_TIMEOUT` 300 s; client elicitation capability), `codex-rs/codex-mcp/src/elicitation.rs` (`can_auto_accept_elicitation`) | Tool-call wait bound; why the approval form asks for a field |
| MCP specification | Protocol revisions `2025-06-18` and `2025-11-25`: `initialize`, `tools/list`, `tools/call`, `resources/list`, `resources/read`, `elicitation/create` (form mode), `notifications/cancelled` | The protocol `ovenspring mcp` speaks, through the SDK below. A form request without `mode` is valid in both revisions: 2025-06-18 defines none, and 2025-11-25 says "servers MAY omit the `mode` field for form mode elicitation requests. Clients MUST treat requests without a `mode` field as form mode" (specification/2025-11-25/client/elicitation, Protocol Messages; schema `ElicitRequestFormParams.mode?`) |
| MCP Rust SDK | crates.io `rmcp` 3.11.0 (github.com/modelcontextprotocol/rust-sdk), features `server`, `transport-io`, `elicitation`, default features off: `ServerHandler` (`list_tools`, `call_tool`, `list_resources`, `read_resource`, `get_info`), `Service::supported_protocol_versions`, `model::Tool.meta`, `Peer::supported_elicitation_modes`, `Peer::send_cancellable_request` with `ServerRequest::CustomRequest`, `RequestHandle` (`rx`, `id`, `cancel`), `ClientResult`, `model::ElicitResult`, `RequestContext.ct` | Framing, initialization, version negotiation, envelopes, request correlation and cancellation (Selected Design, Addition 4) |

There is no `docs/project-context/external-resources.md` in this repository. The identifiers above were read at the cited sources on 2026-12-03. The `rmcp` identifiers were read in the 3.11.0 source (`src/service.rs`, `src/service/server.rs`, `src/model.rs`, `src/model/tool.rs`).

### Requirement Convergence

- **Outcome**: N/A — covered by PRD `docs/prd/owner-decisions-in-slack-prd.md` (AC-092 to AC-097, Success Criterion 6).
- **Non-Goals**: N/A — covered by PRD (`Future / Out of Scope`: Claude Code channels, MCP Events, telling a hook's elicitation answer from the owner's, several repositories in one session).
- **Left open by the owner**: None.

### Standards and Assumptions

#### Applicable Standards
- [x] Records the daemon trusts live in the isolated directory and are written with `Store::write_isolated`, which writes a temporary file and renames it `[explicit]`. Source: ADR-0005; `crates/store/src/lib.rs` (`isolated_dir_for`, `write_json`). Confirmed: Yes.
- [x] Another process hands the daemon an owner request through a file in the isolated directory. The daemon's tick takes and deletes it before the halt check `[implicit]`. Evidence: `crates/daemon/src/records.rs` `request_cancel` / `take_cancel_requests`; `crates/daemon/src/issues.rs` `take_cancels`; `crates/daemon/src/lib.rs` `tick_with_config_reload`. Confirmed: Yes.
- [x] A field added to a persisted record keeps older files loading, and the stored shape of existing values does not change `[implicit]`. Evidence: `#[serde(default)]` on `DecisionRecord.sprint`, `Answer.message`. Confirmed: Yes.
- [x] Config sections are `deny_unknown_fields` with defaults. Settings saves one section at a time `[explicit]`. Source: `crates/core/src/config.rs` (`NoticesConfig`), `crates/server/src/settings.rs` (`SettingsSection::Notices`). Confirmed: Yes.
- [x] No wildcard match arms on closed enums (`DecisionKind`, `Button`, `SettingsSection`), so every match handles each value `[implicit]`. Evidence: `owner.rs` `on_action`, `settings.rs` `name`. Confirmed: Yes.
- [x] Clippy pedantic with `unwrap`/`expect`/`panic`/indexing denied in production code `[explicit]`. Source: `Cargo.toml` `[workspace.lints]`. Confirmed: Yes.

#### Assumed Behaviors
- [x] Codex reads the status-line resource every second with a one-second timeout. A read that fails, times out, or returns anything but exactly one text content (same URI, `application/json`, a valid `UiTree`) ends polling for the session. A `UiTree` is `null` or a node, and a bare JSON string is a node. Evidence: `statusline_reader.rs` (deadline `Duration::from_secs(1)`, loop ends on `Err`), `resource.rs` `decode_tree`, `ui_tree.rs` (`UiTree(Option<UiNode>)`, `#[serde(untagged)] String`), `ui_tree/decode.rs` `from_str`. Design effect: the resource read is its own request task in the SDK, never queued behind a tool call (Selected Design, Addition 4), and nothing displayed is written as `null`. Confirmed: Yes.
- [x] Codex finds the provider from one tool's `_meta["openai/ui"].entrypoints`, which must contain exactly one `{"type": "statusline", "resourceUri": "ui://..."}`. Evidence: `descriptor.rs` `from_tool`. Design effect: the `waiting` tool carries the entry point, and no extra tool is added. Confirmed: Yes.
- [x] Codex 0.173.0 declares the MCP elicitation capability and auto-accepts a form only when its schema has no properties. Its default MCP tool timeout is 300 s. Evidence: `rmcp_client.rs` (`client_elicitation_capability`, `DEFAULT_TOOL_TIMEOUT`), `elicitation.rs` `can_auto_accept_elicitation`. Design effect: the approval form has one required boolean. Each `respond` call has one deadline, 240 s from its receipt, that covers both the form and the wait for the daemon, so it stays under 300 s. Confirmed: Yes.
- [x] `rmcp` 3.11.0 handles each incoming request in its own task. A client's `notifications/cancelled` cancels that request's `RequestContext.ct`. The response to a request the server sent (an elicitation) reaches only the future awaiting that request id, and a response for a request that is no longer pending is dropped. `supported_elicitation_modes` reports form mode for an empty `elicitation` capability or one with `form`, and not for one with only `url`. `Tool` serializes `meta` as `_meta`. The server's `supported_protocol_versions` limits what `initialize` negotiates. Evidence: `src/service.rs` (serve loop: `spawn_service_task` per request, `child_token` per request id, "dropping response for cancelled request"), `src/service/server.rs` (`supported_elicitation_modes`, `negotiate_protocol_version`), `src/model/tool.rs` (`#[serde(rename = "_meta")] meta`). Design effect: Addition 4 and the elicitation contract (Data Contracts, MCP server). Confirmed: Yes.
- [x] In `rmcp` 3.11.0, `Peer::create_elicitation` returns only the answer and hides the form's request id, and its `ElicitRequestParams::FormElicitationParams` always serializes `mode: "form"` (`#[serde(tag = "mode")]`; `LegacyForm` exists only on deserialization). `Peer::send_cancellable_request(request, options)` returns a `RequestHandle` whose fields `rx` (a `oneshot::Receiver<Result<ClientResult, ServiceError>>`), `id` and `peer` are public. `await_response(mut self)` (`src/service.rs:614`) and `cancel(self, reason)` (`:725`) both take the handle by value, so a handle whose `await_response()` future exists can no longer be cancelled. `cancel` sends `notifications/cancelled` with `requestId` = that id, and the serve loop then removes that id's pending responder (`src/service.rs:1547-1553`), so a later answer to it reaches nothing. `ServerRequest` includes `CustomRequest { method, params }`, which sends its method and params as given. The answer arrives as a `ClientResult` (`#[serde(untagged)]`: `CreateMessageResult | ListRootsResult | ElicitResult | EmptyResult | CustomResult`). Evidence: `src/service/server.rs` (`peer_req` macro), `src/service.rs` (`RequestHandle`, `cancel`, `send_cancellable_request`), `src/model.rs` (`ElicitRequestParams`, `ElicitRequestParamsWire`, `CustomRequest`, `ClientResult`, `ElicitResult`). Design effect: the approval form is sent as a `CustomRequest` named `elicitation/create` with params that carry no `mode`, which is valid in both negotiated revisions (External Resources Used, MCP specification). The call keeps the handle, awaits `&mut handle.rx` against its cancellation and its deadline, and calls `handle.cancel` on either (finding I006). It reads the answer by converting whichever `ClientResult` arm arrives to JSON and parsing it as `ElicitResult` (findings I006, I007). Confirmed: Yes.
- [x] Adding `rmcp` 3.11.0 (`server`, `transport-io`, `elicitation`, no default features) to the `ovenspring` binary passes `cargo deny check bans licenses` under `multiple-versions = "deny"`, with no new skip entry. It adds 53 crates to the binary's normal dependency tree (126 → 179). Tokio is already there through `ovenspring-server`. 3.12.1 is refused by the workspace's `global-min-publish-age = "7 days"` (`.cargo/config.toml`). Evidence: a disposable copy of the workspace on 2026-12-03, with `cargo add -p ovenspring rmcp@3.11.0 --no-default-features --features server,transport-io,elicitation`, then `cargo tree -p ovenspring -e normal` before and after, then `cargo deny check bans licenses` (exit 0). The added crates are `url`/`idna`/ICU (for `elicitation`), `schemars`, `chrono`, `futures`, `tokio-util`, `tracing`, `uuid` and `pastey`. Design effect: Addition 4. Confirmed: Yes (finding I009).
- [x] A stdio MCP server that agy starts inherits agy's environment, so `OVENSPRING_LAUNCH` reaches an `ovenspring mcp` that an agy launch starts. Evidence: `docs/design/antigravity-cli-design.md` Standards and Assumptions ("A stdio server inherits agy's environment") and its verification row I006: an agy-started stdio server returned `INH=inh-value` for a variable it was given only through agy's environment. `crates/agents/src/mcp.rs` `agy_config` relies on that inheritance. Probe for finding I001 (agy 1.5.22, 2026-12-03):
  - Method: in a temporary HOME and working directory, `agy mcp add probe <script>` wrote the user-level `~/.gemini/config/mcp_config.json`. Then `OVENSPRING_LAUNCH=probe-launch agy -p … --output-format stream-json` ran. The script recorded its environment and answered `initialize`.
  - Observation: agy started the user-configured server before its sign-in step failed, and the server's environment held `OVENSPRING_LAUNCH=probe-launch`.
  - Limitation: the turn did not run (no sign-in in the temporary HOME), so the observation covers server start-up, which is where `ovenspring mcp` refuses.

  Design effect: the `OVENSPRING_LAUNCH` refusal keeps an agy launch away from a server the owner registered in agy themselves. agy offers no way to exclude such a server from launches (ADR-0006 Decision). No process-ancestry check is needed. Confirmed: Yes (finding I001).
- [x] Claude Code supports MCP elicitation, and its Elicitation hook can answer for the user. Evidence: ADR-0009 Context (owner's answer on GH-108). Design effect: none beyond ADR-0009. A client that does not declare the capability gets a refusal pointing to Slack. Confirmed: Yes.
- [x] Every factory launch carries `OVENSPRING_LAUNCH`, and it reaches the launch's shell commands on every CLI. Evidence: `crates/agents/src/backend.rs` (launch env), `crates/cli/src/main.rs` `item_set` and `crates/cli/src/app_cmd.rs` `check_launch`, which read it from inside launches today. Design effect: `ovenspring mcp` refuses to start inside a launch. Confirmed: Yes.
- [x] A Claude, Codex or OpenCode launch receives only the MCP servers `mcp::resolve` returns: Claude with `--strict-mcp-config`, Codex with every other user server `enabled=false`, OpenCode with defined servers off. An agy launch also loads the owner's own agy servers (ADR-0006 Decision). Evidence: `crates/agents/src/backend.rs` (`claude_args`, `codex_isolation`, `agy_files`), `crates/agents/src/mcp.rs`. Design effect: refusing Oven Spring's server in `resolve` keeps it out of the first three even where the CLI does not pass `OVENSPRING_LAUNCH` to an MCP server's environment. For agy, the `OVENSPRING_LAUNCH` refusal covers it (the agy row above). Confirmed: Yes.

#### Quality Assurance Mechanisms
- [x] `cargo clippy --workspace -D warnings`. Enforces: lints, no wildcard arms. Config: `Cargo.toml`, `lefthook.yml`. Covers: all Rust crates. Status: `adopted`.
- [x] `cargo test --workspace`. Enforces: in-process daemon tests with `SlackStub`, and spawned-binary tests (`support::Env::ovenspring`). Config: `lefthook.yml`. Covers: `crates/cli/tests/*`, unit tests. Status: `adopted`.
- [x] `cargo fmt --check`, `cargo machete`, `cargo deny`. Config: `lefthook.yml`, `deny.toml`. Covers: project-wide. `rmcp` is added to `crates/cli`, and `deny` passes with it (Assumed Behaviors). Status: `adopted`.
- [x] ts-rs regenerated `dashboard/src/api/types.gen.ts`, biome, `pnpm check:all`, Storybook stories. Config: `dashboard/`. Covers: the Settings row and the new config type. Status: `adopted`.
- [x] Spawned `ovenspring mcp` children in tests are ended by closing their stdin and waited on, so the run leaves no process behind (sprint purpose). Covers: the new spawned-binary tests. Status: `adopted`.

### Problem to Solve

When the factory waits on an owner who is working in their own coding agent session, the request does not reach that session. The owner has to go to Slack to read it and respond (GH-108).

### Current Challenges

- Every response path starts from a Slack event, checks the Slack user against `slack.owners` (`owner.rs` `is_owner`), and records that Slack user in the answer, the approval and the message note (`<@user>`).
- A preview's address can only be delivered as a reply in a Slack thread (`owner.rs` `preview`).
- Oven Spring has no MCP server and no status-line command of its own, and nothing keeps such a server away from factory launches.

### Requirements

#### Functional Requirements

- AC-092: a Settings toggle, off until turned on. While it is off, nothing is read, answered or approved through the server, and the status line is blank.
- AC-093: `ovenspring mcp` and `ovenspring status-line` serve the repository of their working directory. They connect to its running daemon and never start or stop it. The guide shows how to register both on each CLI.
- AC-094: the status line shows the waits from `overview::waits`, with the same content in both CLIs, and updates while the session sits idle.
- AC-095: the owner reads each request with what its Slack message gives and responds with what that message offers. This includes preview with its address. A pull request ready to merge is read, and it is merged on GitHub as before.
- AC-096: the same effects as Slack (the work goes on, the Slack message is marked resolved, reminders stop). Slack keeps working.
- AC-097 / AC-032: an approval only from an elicitation form answer that carries the affirmative value. It is recorded as given through MCP.
- AC-064: no factory launch gets or starts the server.

#### Non-Functional Requirements

- **Status freshness**: Claude Code reruns the command every `refreshInterval` seconds (the guide's registration uses 10). Codex reads every second. Each run reads the store on the spot. Source: AC-094; ADR-0008 Options Considered (lowest freshness that delivers AC-094).
- **Codex resource latency**: answered from the store within Codex's one-second deadline, even while a tool call waits on a form or on the daemon. Source: `statusline_reader.rs` deadline; ADR-0008 Decision.
- **Response latency**: a response takes effect on the daemon's next tick that reaches the session step. Each `respond` call has one deadline, 240 s from its receipt, covering the approval form and the wait for the daemon's result. That is under Codex's 300 s default tool timeout. At the deadline the call says exactly what happened (Data Contracts, Request and result files). A session preview starts as Slack's does, whatever time the call has left. When its result comes after the deadline, the call says the preview is still starting, and asking for the preview again returns its address once the app runs (Selected Design, step 4). Source: AC-095. The repository's setup command runs before every start with no time bound (`crates/daemon/src/app.rs` `launch`, `setup`), so no reserve of the call's time can bound a start (finding I005).

## Acceptance Criteria (AC) - EARS Format

### Turning it on (AC-092)

- [ ] **While** `[owner_session] mcp` is off (the default), the system shall answer `waiting`, `read_request` and `respond` with a refusal that names the setting, change no record, print an empty line from `ovenspring status-line`, and return `null` as the status resource's text.
- [ ] **If** a request file reaches the daemon while the setting is off, **then** the daemon shall leave the decision as it was and write a result saying the feature is off.
- [ ] **If** the owner saves the setting off after a request was submitted, and after the daemon's tick loaded its configuration, **then** the daemon shall refuse that request in the same way. The daemon reads `[owner_session] mcp` from `.ovenspring/config.toml` immediately before it applies each request, not from the tick's configuration.
- [ ] **When** the owner saves the Settings row on or off, the system shall write only `[owner_session]` in `.ovenspring/config.toml`, and the next tool call shall follow the saved value.

### One repository, never started (AC-093)

- [ ] **If** the repository's daemon is not running, **then** `ovenspring status-line` shall print an empty line, the resource shall return `null`, each tool shall refuse saying Oven Spring is not running for that repository, and no process shall be started.
- [ ] The system shall resolve the repository from the working directory with `git rev-parse --show-toplevel`, so a server registered in another repository's directory shows only that repository's waits.

### Status line (AC-094)

- [ ] **While** the setting is on and the daemon runs with `n ≥ 1` waits from `overview::waits`, `ovenspring status-line` shall print `Oven Spring: 1 request waits for you` (n = 1) or `Oven Spring: n requests wait for you` (n > 1), and `resources/read` of `ui://ovenspring/status` shall return exactly one text content with that URI, `mimeType` `application/json`, and text equal to that line as a JSON string.
- [ ] **When** a wait ends, wherever it was answered, the next status run shall no longer count it, and with no waits left it shall print an empty line and return `null`.
- [ ] **While** a `respond` call waits on an elicitation form or on the daemon, the server shall still answer `resources/read` within one second.

### Read and respond (AC-095, AC-096)

- [ ] `waiting` shall list each wait with its id, issue, what it asks, title, whether it was delivered, and its Slack or pull request link. It shall also list the responses each decision offers (Data Contracts, Offered responses). A ready-to-merge wait shall carry the text its Slack notice gives: the title, the pull request, and, when the pull request includes kinds of change a person reviews, each kind with its configured review words. It shall also say that the pull request is merged on GitHub.
- [ ] `read_request` with a decision id shall return the decision's title, its full text (the summary and the details the Slack thread holds), each attached PRD or Design Doc with its content, and the responses it offers.
- [ ] **When** the owner answers a question, PRD, design, prototype, sprint, review, recovery or stop with text through `respond`, the system shall have the same effect as a Slack reply: the answer file and issue answers, the fact applied, the decision answered, and the Slack message marked `Answered.`
- [ ] **When** the owner holds a merge, marks a recovery or stop resolved, or cancels the issue through `respond`, the system shall have the same effect as the Slack button. The Slack note shall read `Held for the sprint review through MCP.`, `Resolved through MCP.` or `Issue canceled through MCP.`
- [ ] **When** the owner asks for a merge request's preview through `respond`, the system shall start the issue's preview and return `<key>'s preview: http://localhost:<port>` or the reason it did not start, and the merge request shall stay waiting.
- [ ] **If** the merge decision is no longer open when its preview would start, at dispatch or under the preview lock, **then** no preview shall start. The result shall give the address of the issue's app only when it already runs and answers for the run that decision was made in, and otherwise say there is nothing to preview. No start holds whether the decision was delivered or Unsent, and also when a later run of the same issue works now.
- [ ] **If** a later run of the issue has begun since the merge decision was made, **then** a session preview on that decision shall start nothing and say there is nothing to preview, also while the later run's app runs.
- [ ] **When** a session preview on an open merge decision reaches the preview lock, the daemon shall call `App::start(READY_WAIT)` as Slack's preview does, whatever time the call has left, and write the result when the app answers or fails.
- [ ] **If** a preview's start outlives its `respond` call and the merge is then held in Slack, **then** a later `respond preview` on the same decision shall return the running app's address and start no second app. This holds also for a merge decision written before this change, which has no `begun_at`, when its issue's working record has a nonempty `begun_at`. A working record begun before the record-lifetime change has `begun_at` `""` (`docs/design/issue-record-lifetime-design.md`, Migration Strategy), names no run, and is not backfilled. For its merge decision, a preview while the decision is open starts as above, and one after the decision closed says there is nothing to preview.
- [ ] **If** a `respond` call reaches its deadline and the daemon has not taken its request, **then** the call shall withdraw the request so that it never applies, and say that nothing was done. **If** the daemon has taken it, **then** the call shall say that the response was taken and is being applied, and that `waiting` shows whether the request is settled. For a preview, it shall instead say that the preview is still starting and that asking for the preview again returns its address.
- [ ] **When** a response has settled a decision, reminders for it shall stop and `overview::waits` shall no longer list it.
- [ ] **If** the decision is no longer open or does not offer the response, **then** the system shall change nothing and say so. A preview on a merge decision that is no longer open follows the preview rule above.
- [ ] **While** the setting is on, Slack presses and replies shall work as before and keep their `<@user>` notes and records.

### Approval (AC-097, AC-032, AC-046, AC-028)

- [ ] **When** the owner calls `respond` with `approve`, the server shall send an `elicitation/create` whose schema has one required boolean `approve`. It shall record an approval only for `action: "accept"` with `content.approve == true`.
- [ ] **If** the form answer is `decline`, `cancel`, or `accept` without `approve: true`, or the client did not declare form-mode elicitation (no `elicitation` capability, or one that declares only `url`), **then** the system shall record nothing and say that nothing was approved.
- [ ] **If** the client cancels the `respond` call (`notifications/cancelled`), or the call reaches its deadline, before an affirmative form answer arrives, **then** no request file shall be written. A form answer that arrives later shall approve nothing.
- [ ] **When** an approval through MCP is recorded, `approvals/<id>.json` and the decision's answer shall carry `"via": "mcp"` and no `user`. The Slack message shall read `Approved through MCP.` (`Sprint closed through MCP.` for a review), and the export shall carry the record as stored.
- [ ] **When** a held merge is approved through MCP for the pushed sha, the gate shall merge that exact commit, as it does after a Slack approval.
- [ ] The system shall keep loading approval and decision files written before this change, with their `user` unchanged.

### Launch isolation (AC-064)

- [ ] **If** `ovenspring mcp` starts with `OVENSPRING_LAUNCH` set, **then** it shall exit non-zero with a refusal before reading any record. This includes the guide's Claude form `sh -c "cd <repo> && exec ovenspring mcp"`, through which the variable passes. It is what keeps an agy launch from a server the owner registered in their own agy configuration.
- [ ] `mcp::available` shall not list an MCP server whose stdio command runs `ovenspring mcp`. `mcp::resolve` shall refuse such a server by name, so no launch on any CLI receives it.

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/daemon/src/owner.rs` | Decisions, `on_action`, `answer_by_reply`, `hold`, `cancel_from`, `preview`, `resolve`, `Answer`, `ApprovalRecord` |
| Existing | `crates/daemon/src/recovery.rs` `resolved` | The Resolved press |
| Existing | `crates/daemon/src/corrections.rs` `answer_with` | Lead-relayed owner words (caller of `TextAnswer`) |
| Existing | `crates/daemon/src/overview.rs` `waits`, `OwnerWait` | The one reading of waits |
| Existing | `crates/daemon/src/records.rs` cancel inbox | Pattern for the session inbox |
| Existing | `crates/daemon/src/lib.rs` `tick_with_config_reload` | Tick order |
| Existing | `crates/integrations/src/channel/mod.rs` `Button`; `slack.rs` `decision_blocks` | Which buttons each kind takes |
| Existing | `crates/core/src/config.rs` `Config` | New `owner_session` section |
| Existing | `crates/server/src/settings.rs` `SettingsSection` | New section save |
| Existing | `dashboard/src/app/settings/sections.tsx` `ErrorNoticesRow` | Pattern for the new row |
| Existing | `crates/agents/src/mcp.rs` `available`, `resolve` | Launch MCP sources |
| Existing | `crates/cli/src/main.rs`, `crates/cli/src/daemon_cmd.rs` (`lock_held`) | Subcommands; finding the running daemon |
| New | `crates/daemon/src/session.rs` | Session reading (`requests`, `offers`, request/result files), daemon step `take_session_responses` |
| New | `crates/cli/src/session_cmd.rs` | `ovenspring mcp` (JSON-RPC over stdio) and `ovenspring status-line` |
| New | `crates/cli/tests/owner_session_int.rs` | Spawned-binary protocol tests and in-process daemon effect tests |
| Existing (docs) | `docs/GUIDE.md`, `docs/ui-spec/oven-spring-ui-spec.md` | Registration section; S-05 Connections row |

### Integration Points (Include even for new implementations)
- **Integration Target**: the daemon's owner handlers. **Invocation Method**: the daemon's tick takes `<isolated>/session/requests/*.json` and calls the handlers with `By::Mcp`.
- **Integration Target**: the owner's Claude Code and Codex. **Invocation Method**: they spawn `ovenspring mcp` (stdio JSON-RPC) and `ovenspring status-line` (shell command) in the registered directory.
- **Integration Target**: launch MCP resolution. **Invocation Method**: `mcp::available` / `mcp::resolve` recognize and drop Oven Spring's server.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/daemon/src/owner.rs:on_action` | Approve/Hold/Resolved/Cancel effects reused; owner check moves to the Slack entry |
| `crates/daemon/src/owner.rs:answer_by_reply`, `reply_reaches` | Text answer effect and the rule for which decisions take text, reused unchanged |
| `crates/daemon/src/owner.rs:preview` | Preview start reused; reply target generalized |
| `crates/daemon/src/owner.rs:document_of` | Attached documents. It becomes a store-level function so the MCP process reads the same files |
| `crates/daemon/src/overview.rs:waits` | Single wait reading; gains the decision id |
| `crates/daemon/src/records.rs:request_cancel`, `take_cancel_requests` | Inbox pattern |
| `crates/integrations/src/channel/slack.rs:decision_blocks` | Buttons per kind; the mapping moves to `channel::buttons` |
| `crates/cli/src/daemon_cmd.rs:lock_held` | Running check reused |
| `crates/agents/src/mcp.rs:available`, `resolve` | Launch exclusion point |
| `crates/core/src/config.rs:NoticesConfig`; `dashboard/.../sections.tsx:ErrorNoticesRow` | Toggle pattern |
| `crates/cli/tests/owner_channel_int.rs`, `crates/cli/tests/support/mod.rs` (`Env::ovenspring`, `daemon`) | Test harness for both process boundaries |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/daemon/src/owner.rs:Daemon::is_owner | Who may answer and approve | transform | Slack events keep the `is_owner` check at their entry (`on_action`, `on_reply`, `preview`, `on_command`). A session request skips it and is gated instead by `config.owner_session.mcp` in the daemon (and in the MCP process before any read). Every handler below the entry takes `By` | crates/daemon/src/owner.rs:790-792, 835-838, 1062-1066, 985-988; crates/core/src/config.rs:358-362 |
| crates/daemon/src/owner.rs:ApprovalRecord / Answer | Approval audit record and export | transform | `user: String` becomes `by: By` (Data Contracts, `By`). Slack values serialize exactly as before (`"user": "<id>"`), and MCP values serialize as `"via": "mcp"`. Old files load unchanged. Export serializes the record as stored | crates/daemon/src/owner.rs:98-108, 146-156, 889-901; crates/daemon/src/download.rs:171-176; crates/cli/tests/export_int.rs:290-298 |
| crates/daemon/src/owner.rs:resolve notes | What the Slack message shows when resolved | transform | Notes are built from `By::said()`: `by <@U…>` for Slack (unchanged text) and `through MCP` for the session. `mark_resolved` failure handling is preserved: logged, not retried, a no-op when Unconnected | crates/daemon/src/owner.rs:857-861, 950, 981, 1129; crates/integrations/src/channel/slack.rs:1071-1100 |
| crates/daemon/src/owner.rs:preview | Starting a preview and receiving its address, only for the run the request was made for | transform | The start is shared, and each source keeps its own way of naming its run. A Slack press keeps `pressed_run_ended(store, key, &at)` at entry and under the preview lock. A session preview names its merge decision. At dispatch, and again under the preview lock, it requires that decision to be Pending or Unsent. The issue's working record must also not have ended. An ending supersedes every open decision of the issue (`issues.rs` `supersede_open_decisions` with the stage, `release_owed` "none of this run's decisions may still be pending once another run can begin"). So an open decision belongs to the current run, delivered or Unsent, and needs no Slack timestamp. Every move to a finished stage goes through `apply_with`, which supersedes on it (`issues.rs` `apply_with`, after `save_issue`); `begin_issue` begins a run only when the key has no working record. So a decision found open has the working record as its run, a decision written before this change included, and a session preview's dispatch writes that record's `begun_at` onto an open decision that has none (Selected Design, step 4). When the decision is no longer open, a session preview starts nothing. It returns the address of the issue's app (`App::running_port`) only when the issue's working record has not ended and its `begun_at` equals the decision's `begun_at`, the run the decision was made in. A closed decision stays in `records::decisions` after its run ends, and a later run of the key can start its own app, so the key alone does not name the decision's run (finding I005). A running app belongs to the working record's run, because release stops it under the preview lock before the run's checkout goes (`issues.rs` `release_issue`). The decision's Slack `ts` cannot name its run, because a decision answered through MCP while Unsent has none, so `new_decision` copies the run's `begun_at` onto the decision, as it already copies its `sprint`. This is how the owner reaches a preview whose start outlived its call after the merge was held, as Slack's thread reply reaches them whatever happened to the decision meanwhile. The reply target is `PreviewTo::Thread(MessageRef)` (Slack, unchanged) or `PreviewTo::Session { name, decision }` (result file). The ready-to-merge notice's Preview stays Slack-only: AC-095 gives a ready pull request reading only | crates/daemon/src/owner.rs:29-41, 985-1036; crates/daemon/src/issues.rs:584-588, 1735-1750, 1755-1777; crates/daemon/src/records.rs:442-468; crates/daemon/src/app.rs:110-124, 173-203, 254-258 |
| crates/daemon/src/owner.rs:post_ready_notice | What a ready pull request's Slack notice gives the owner (AC-095 "with what its Slack message gives") | transform | The notice text is the title, the pull request URL, and the named person-review kinds with their `config.person_reviews` words. It moves into one function, `owner::ready_text(record, config)`, which `post_ready_notice` and `session::requests` both call. The Slack text is unchanged | crates/daemon/src/owner.rs:601-657 |
| crates/integrations/src/channel/slack.rs:decision_blocks | What each request offers (AC-095 "what that message offers") | transform | The kind→buttons mapping moves to `channel::buttons(kind, about_issue)`, which `decision_blocks` and `session::offers` both read. Slack labels and blocks are unchanged. Text answers are offered exactly where `reply_reaches` is `Some`. A text reply on a merge request (a lead conversation, AC-033) is not a response through MCP (Design Boundaries) | crates/integrations/src/channel/slack.rs:275-330; crates/daemon/src/owner.rs:53-68 |
| crates/daemon/src/overview.rs:waits / overview | The shared record of what waits on the owner (AC-068, AC-094) | preserve | `waits` stays the one reading and keeps selecting Pending and Unsent decisions plus ReadyForOwner issues. `OwnerWait` gains the decision id. The status line and `waiting` read it as the dashboard does, so an Unsent decision (Slack down) is shown and can be answered. The working agreements pull request stays out, as for reminders | crates/daemon/src/overview.rs:458-526, 330-338, 397-418; crates/daemon/src/owner.rs:1184-1222 |
| crates/agents/src/mcp.rs:available / resolve | Factory launches must never reach Oven Spring's MCP server (PRD factory-recovery AC-064 and its Security NFR) | transform | A stdio definition whose command runs `ovenspring mcp` is omitted from `available` and refused by `resolve`. Unallowed servers stay excluded as today | crates/agents/src/mcp.rs:46-110, 113-137; crates/agents/src/backend.rs:312-330, 640-652; docs/GUIDE.md 'Agent configuration and tool access' |
| crates/agents/src/guard.rs:check_one | A launch starting the MCP server or status command itself, or an agy launch starting the owner's own agy registration of it | transform | `ovenspring mcp` refuses to start when `OVENSPRING_LAUNCH` is set. An agy-started stdio server inherits agy's environment, including one from the owner's user-level agy configuration (Assumed Behaviors, probe for I001), so the refusal also covers an agy launch. The guard gains no rule: it catches honest mistakes, not other spellings (`guard.rs` module doc). `status-line` only displays and is not restricted | crates/agents/src/guard.rs:25-57; crates/agents/src/backend.rs:126; crates/cli/src/main.rs:146-147 |
| crates/server/src/host.rs:require | Dashboard HTTP API trust | preserve | No dashboard endpoint is added. Session responses go through the isolated directory, which the launch hook denies | crates/server/src/host.rs:1-28; crates/server/src/api.rs:24-41, 176-186 |
| crates/core/src/config.rs:Config / crates/server/src/settings.rs:save | Where the on/off toggle (AC-092) can live | transform | New section `[owner_session] mcp = false`, saved as its own Settings section like `notices`. A pull request touching `.ovenspring/` stays held for the owner (AC-014) | crates/core/src/config.rs:18-49, 364-380; crates/server/src/settings.rs:330-400, 526-545; crates/daemon/src/pulls.rs:1051-1060; dashboard/src/app/settings/sections.tsx:382-404 |
| crates/cli/src/main.rs:repository_root | Repository selection by directory (AC-093) | preserve | Both subcommands call `repository_root()` once at start and derive the state directory and isolated directory from it. Running means `daemon.lock` is held (`lock_held`). Neither calls `start` | crates/cli/src/main.rs:213-224; crates/store/src/lib.rs:48-75; crates/cli/src/daemon_cmd.rs:26-90 |
| docs/adr/ADR-0007-daemon-owns-external-writes.md | Only the daemon talks to Slack; Channel trait as the owner-conversation interface | preserve | The MCP process writes only request files. The daemon performs every Slack write (`mark_resolved`). The `Channel` trait is unchanged apart from the shared `buttons` mapping | docs/adr/ADR-0007-daemon-owns-external-writes.md 'Decision Details'; docs/adr/ADR-0004-slack-socket-mode-channel.md 'Decision'; crates/integrations/src/channel/mod.rs:209-238 |

## Design

### Change Impact Map

```yaml
Change Target: owner responses from a coding agent session
Direct Impact:
  - crates/daemon/src/owner.rs (By; handlers take By; Slack entry keeps is_owner; preview target and run check; DecisionRecord.begun_at set in new_decision; document reading as a store function; ready_text shared with post_ready_notice)
  - crates/daemon/src/recovery.rs (resolved takes By)
  - crates/daemon/src/corrections.rs (TextAnswer.by)
  - crates/daemon/src/overview.rs (OwnerWait.decision)
  - crates/daemon/src/session.rs (new)
  - crates/daemon/src/app.rs (App::running_port)
  - crates/daemon/src/lib.rs (tick step after take_channel_events)
  - crates/integrations/src/channel/mod.rs (buttons), slack.rs (decision_blocks reads it)
  - crates/core/src/config.rs (OwnerSessionConfig)
  - crates/server/src/settings.rs (SettingsSection::OwnerSession)
  - dashboard/src/app/settings/sections.tsx (+ story), dashboard/src/api/types.gen.ts (regenerated)
  - crates/agents/src/mcp.rs (exclusion)
  - crates/cli/src/main.rs (subcommands), crates/cli/src/session_cmd.rs (new), daemon_cmd.rs (lock_held visible to the crate)
  - crates/cli/Cargo.toml, Cargo.lock (rmcp 3.11.0; tokio with rt, io-std, time and macros (`select!`) for `ovenspring mcp`)
  - docs/GUIDE.md, docs/ui-spec/oven-spring-ui-spec.md
Indirect Impact:
  - Persisted answers/approvals: new MCP shape; Slack shape unchanged
  - Export (download.rs): carries the MCP mark through the stored record
No Ripple Effect:
  - Merge gate (owner_approved reads kind/issue/sha/categories only)
  - Reminders (remind_owner), deliver_waits, Slack Socket Mode, conversations with the lead
  - Dashboard overview content and HTTP API
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `Daemon::on_action(id, Button, user: &str)` | Slack entry `on_action(id, Button, user)` checks `is_owner`, then `press(id, Button, &By)` | Yes | Slack events call the same entry |
| `hold`, `cancel_from`, `recovery::resolved` `(…, user: &str)` | `(…, by: &By)` | Yes | Internal (`pub(crate)`) |
| `TextAnswer { text, user, message }` | `TextAnswer { text, by: &By, message }` | Yes | `on_reply` and `corrections::answer_with` pass `By::Slack(user)` |
| `preview(key, user, at: MessageRef)` | Slack entry keeps its signature and calls `start_preview(key, &By, PreviewTo)` | Yes | `PreviewTo::Thread(at)` keeps today's replies and its `pressed_run_ended` checks. `PreviewTo::Session { name, decision }` starts only for an open decision; for a closed one it returns the running app's address only while the decision's run is the working record and has not ended, else nothing |
| `DecisionRecord { …, sprint, … }` | `+ begun_at: String` (`#[serde(default)]`), set by `new_decision` from the issue's working record, `""` for a decision about no issue | No | Additive. A decision written before the change reads `""`. A session preview dispatched while it is open writes the working record's `begun_at` onto it (Selected Design, step 4). One still `""` matches no run, so its closed-decision preview says there is nothing to preview |
| `App::running`, `App::ready` (private) | `pub fn running_port(&self) -> Result<Option<u16>, AppError>`: the kept port when the app runs and answers | No | Additive; `start` unchanged |
| `post_ready_notice` builds its text inline | `owner::ready_text(record, config)` | Yes | Same Slack text |
| `Answer.user`, `ApprovalRecord.user: String` | `by: By` | Yes | Serialized shape for Slack unchanged |
| `document_of(&self, d)` | `owner::documents(store, d)` used by the daemon and the MCP process | Yes | Same files, same names |
| `slack::decision_blocks` buttons by kind | `channel::buttons(kind, about_issue)` | Yes | Same buttons, same order |
| `OwnerWait { shown, message }` | `OwnerWait { shown, message, decision: Option<String> }` | No | Additive, crate-internal |
| `Config` | `+ owner_session: OwnerSessionConfig` (default off) | No | `#[serde(default)]` |

### Architecture Overview

```mermaid
flowchart LR
  subgraph Owner session
    CC[Claude Code] -- statusLine every refreshInterval --> SL[ovenspring status-line]
    CC -- stdio --> MCP[ovenspring mcp]
    CX[Codex] -- stdio: tools + ui://ovenspring/status each second --> MCP
  end
  SL -- read --> ST[(state + isolated dir of the cwd's repository)]
  MCP -- read waits, decisions, documents --> ST
  MCP -- write session/requests/<r>.json --> ST
  D[daemon tick: take_session_responses] -- take + delete --> ST
  D -- same handlers as Slack --> H[owner.rs press / answer_by_reply / start_preview]
  H -- mark_resolved --> Slack
  D -- write session/results/<r>.json --> ST
  MCP -- poll result --> ST
```

The MCP process and the status command are readers in the owner's own user. Only the daemon changes decisions, approvals, issues and Slack (ADR-0007).

### Data Flow

```
status-line:   repository_root → lock_held? && config.owner_session.mcp? → session::requests(store) → line | ""
waiting:       same gate → session::requests → JSON text
read_request:  same gate → decision open? → DecisionRecord.text + owner::documents + session::offers
respond:       deadline = receipt + 240 s; same gate → decision open && response ∈ offers (preview: any merge decision; a closed one only reads its own run's app)
               → [approve: form mode supported? → elicitation/create, awaited against the call's ct and deadline
                  → accept && approve=true, call still live]
               → write session/requests/<pid>-<nanos>.json
daemon tick:   take_session_responses: for each request (sorted): read → delete (NotFound: withdrawn, skip)
               → gate (config.toml read now, open, offered)
               → press / answer_by_reply / start_preview with By::Mcp → write session/results/<name>.json
respond:       poll session/results/<name>.json every 200 ms until the deadline → return its text → delete it
               at the deadline: delete own request → Ok: withdrawn, "nothing was done" | NotFound: taken, "being applied" (preview: "still starting")
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Response entry | `lib.rs` tick, after `take_channel_events` | Slack events only | `take_session_responses` also | Tick order (before the halt check, so it works while paused) | In-process daemon test: request file → decision answered, `SlackStub` resolved note |
| Owner check | `owner.rs` Slack entries | `is_owner` in every handler | `is_owner` at Slack entries; config gate at session entry | Call structure | Existing `owner_channel_int.rs` non-owner tests still pass; session test with toggle off |
| Preview reply | `owner.rs` `start_preview` | Slack thread reply | `PreviewTo` | Enum | Session preview test returns the address; existing Slack preview tests pass |
| Buttons per kind | `channel::buttons` | Inline in `decision_blocks` | Shared function | Call | Existing Slack block tests unchanged |
| Launch MCP | `mcp.rs` | Any named server | Oven Spring's server refused | Function | Unit tests in `mcp.rs`; `backend.rs` launch-args test |

### Main Components

#### `ovenspring_daemon::session` (new, daemon crate)

- **Responsibility**: what the session reads and how a session response reaches the daemon. It holds the listing, the offered responses, the request and result files, and the daemon step that applies requests.
- **Interface**: `pub fn requests(store) -> Result<Vec<SessionWait>, DaemonError>`, `pub fn offers(d: &DecisionRecord, preview: bool) -> Vec<Response>`, `pub fn status_line(waits: usize) -> Option<String>`, `pub fn submit(store, &SessionRequest) -> Result<String /*name*/, DaemonError>`, `pub fn take_result(store, name) -> Result<Option<SessionResult>, DaemonError>`, `pub fn withdraw(store, name) -> Result<bool /*true: withdrawn, false: already taken*/, DaemonError>`, `Daemon::take_session_responses(&mut self)`.
- **Dependencies**: `overview::waits`, `records`, `owner` handlers, `channel::buttons`.

#### `ovenspring mcp` (new, `crates/cli/src/session_cmd.rs`)

- **Responsibility**: the three tools, the status resource and the approval form, as an `rmcp` `ServerHandler` served over stdio on a Tokio runtime. The SDK owns framing, initialization, envelopes, request correlation and cancellation.
- **Interface**: Data Contracts, MCP server.
- **Dependencies**: `rmcp`, `tokio`, `serde_json`, `ovenspring_daemon::session`, `ovenspring_core::config::Config`, `daemon_cmd::lock_held`, `repository_root`.

#### `ovenspring status-line` (new, same module)

- **Responsibility**: print one line for Claude Code's `statusLine`.
- **Interface**: no arguments. It ignores stdin, prints the line or an empty line, and always exits 0.

#### Owner handlers (revised, `owner.rs`, `recovery.rs`)

- **Responsibility**: unchanged effects. The responder is a `By` instead of a Slack user string.

### Selected Design

The end-to-end path:

1. **Gate.** Both subcommands resolve the repository with `repository_root()` from their working directory, once at start. On every request (each status run, each tool call, each resource read) they check `daemon_cmd::lock_held(repo)` and `Config::load(repo)?.owner_session.mcp`. If the daemon is not running, the config is unreadable, or the setting is off, they show nothing: an empty line or `null`. The tools refuse with the reason. `ovenspring mcp` refuses to start when `OVENSPRING_LAUNCH` is set.
2. **Reading.** `session::requests` reads `records::decisions`, `records::issues`, `records::ready_notices` and the sprint purpose, and calls `overview::waits` (the same call `overview` makes). It returns each wait with its decision id when it has one. For a ready-to-merge wait, it returns `owner::ready_text(record, &config)`, the text the Slack notice gives. `status_line(n)` makes the line. `read_request` reads the open `DecisionRecord`, `owner::documents(store, d)` (the former `document_of`, made a store-level function with the same file rules), and `session::offers(d, config.app.start.is_some())`.
3. **Responding.** A `respond` call sets its deadline, 240 s from receipt, and checks the response is in `offers`. A `preview` is checked instead for a merge decision with `app.start` set, open or not (step 4). For `approve`, it requires form-mode elicitation support. It then sends the form and awaits the answer, the call's cancellation, or the deadline, whichever comes first. It goes on only on `accept` with `approve: true` while the call is still live (Data Contracts, elicitation). It writes a request file with `session::submit` and waits for the result file until the deadline. If the deadline comes first, it withdraws the request or reports that the daemon has taken it (Data Contracts, Request and result files).
4. **Applying.** `Daemon::take_session_responses` runs right after `take_channel_events`. For each request name, sorted, it reads the file and then deletes it. When the delete finds no file, the MCP process withdrew the request, and it is skipped. Deleting before applying means a failure never applies a request twice. Then the step reads `[owner_session] mcp` from `.ovenspring/config.toml` at that moment, not from the tick's configuration. Settings saves the file by rename, so the read sees either the old or the new file whole. The step also checks the open decision and the offered response, dispatches with `By::Mcp`, and writes the result file. A request applied before an Off save took effect is ordered before that save. One read after the save is refused:
   - `approve`, `hold`, `resolved`, `cancel` → `press(id, Button, &By::Mcp)` (the body of today's `on_action` after the owner check);
   - `answer` → `answer_by_reply(d, reply_reaches(&d)?, &TextAnswer { text, by: &By::Mcp, message: None })`;
   - `preview` → `start_preview(key, &By::Mcp, PreviewTo::Session { name, decision })`. At dispatch, on the daemon thread, when the decision is Pending or Unsent, the issue's working record has not ended and has a nonempty `begun_at`, and the decision's `begun_at` is empty (a decision written before this change), the daemon writes the working record's `begun_at` onto the decision with `save_decision` before the preview thread starts. An open decision's run is its key's working record: every ending supersedes the key's open decisions (`issues.rs` `apply_with`, `release_owed`, `stops.rs` `resume_issue`), and a new run begins only when the key has no working record (`issues.rs` `begin_issue`). The write is on the daemon thread, where `resolve` and `supersede` also write decisions, so a Slack answer applied in the same tick is never overwritten, and the preview thread only reads the decision (finding I005). Its thread takes the preview lock and re-reads the decision. If the decision is still Pending or Unsent and the issue's working record has not ended, it calls `App::start(READY_WAIT)` as Slack's preview does and writes the address or the reason it did not start. Otherwise it starts nothing. It writes the address of the issue's app when the working record has not ended, its `begun_at` equals the decision's `begun_at`, and `App::running_port` finds the app running and answering. In every other case it writes `<key> has no work left to preview.`, also when a later run of the key has its app running (finding I005). The start is not bounded by the call's deadline. The repository's `[app].setup` runs before it with no time bound (`app.rs` `launch`, `setup`), so no reserve of the call's time can bound it (finding I005). When the result comes after the call's deadline, the call has already said the preview is still starting (Data Contracts, Request and result files). Asking again waits behind that start on the preview lock and then returns its address, whether or not the merge decision is still open: `App::start` returns the port of an app that runs and answers, and for a closed decision `running_port` reads it while the decision's run is still the working record. So asking again never starts a second app, and never returns another run's app.
5. **Effects.** These are unchanged because they are the same handlers. `resolve` marks the Slack message with a `By`-built note, reminders stop as the status leaves Pending, the gate reads the approval by sha, and `answers/<id>.md` and facts are written as today.
6. **Launches.** `mcp::available` skips, and `mcp::resolve` refuses, any stdio definition whose command and args, split into words, contain a word whose file name is `ovenspring` followed by the word `mcp`. This covers the guide's Claude form `sh -c "cd <repo> && exec ovenspring mcp"` and the Codex form `command = "ovenspring", args = ["mcp"]`. The owner's own agy servers bypass `resolve` (ADR-0006). An `ovenspring mcp` that agy starts inherits the launch's `OVENSPRING_LAUNCH` and refuses to start (step 1).
7. **Settings and guide.** A Settings row in Connections, after Error notices, saves `[owner_session]`. The UI Spec gets the row, and `docs/GUIDE.md` gets the registration section.

Added design surfaces:

- **Addition 1: setting `[owner_session] mcp` (default `false`) and its Settings row.**
  - Current evidence: AC-092; ADR-0009 (the owner's turning it on replaces identity).
  - Lower-surface insufficiency: no existing setting gates owner responses outside Slack.
  - Subtraction result: without it, approvals through MCP would count with no owner act, which breaks AC-092 and ADR-0009.
- **Addition 2: subcommands `ovenspring mcp` and `ovenspring status-line`.**
  - Current evidence: ADR-0008 Decision; AC-093, AC-094; AC-001 (one binary).
  - Lower-surface insufficiency: Claude Code's status line can only run a command, and MCP cannot feed it. Codex needs an MCP server.
  - Subtraction result: AC-094 and AC-095 are unmet.
- **Addition 3: session inbox `<isolated>/session/requests/` and `<isolated>/session/results/`, and the tick step `take_session_responses`.**
  - Current evidence: AC-096 (same effects), ADR-0007 (only the daemon writes to Slack), the existing cancel inbox pattern.
  - Lower-surface insufficiency: the cancel inbox carries no result back, and a preview's address (AC-095) and refusals must reach the caller. Withdrawal at the deadline needs no further state. Whichever side deletes the request file first decides whether the request applies. A composite `Channel` would push a pull-based local source into the Slack-bound trait (`MessageRef`-carrying events, `post_*` operations with nothing to post). A dashboard HTTP endpoint is invalidated by `host.rs` (any local process, a launch included, could approve).
  - Subtraction result without the results directory: AC-095's preview address cannot be returned. Without the requests directory, AC-096 breaks, or ADR-0007 breaks if the MCP process wrote Slack itself.
- **Addition 4: the MCP server built on the `rmcp` SDK (3.11.0), a new dependency of `crates/cli`.**
  - Current evidence: ADR-0008 Architecture Impact 2 assigns the choice here. The server needs these protocol parts:
    - version negotiation;
    - the `tools/list`, `resources/list` and `resources/read` envelopes;
    - concurrent handling, so that Codex's one-second resource read is never queued behind a form or a daemon wait;
    - a server-initiated request matched to the tool call that sent it, and cancelled by its id;
    - the client's `notifications/cancelled`;
    - the form-mode capability gate.

    The SDK provides each of them (Assumed Behaviors, `rmcp` rows). It also carries a tool's `_meta`, which Codex's status-line entry point needs. What the repository keeps is the handler: three tools, one resource and the approval form.
  - Lower-surface insufficiency: a hand-written server would put framing, negotiation, request correlation, cancellation and the capability rules into this repository, and it would follow each MCP revision itself. The first review of this design found two of those parts wrong in the hand-written contract: the envelopes and the capability gate (finding I007). It also found the correlation and cancellation rules missing (finding I006). The SDK's cost was measured: 53 crates added to the binary, `cargo deny` passing without a new skip, and Tokio already linked through `ovenspring-server`. That is the lower total to maintain.
  - Subtraction result: without a server, AC-095 is unmet. Without the SDK, the protocol lifecycle above becomes code this repository owns.
- **Addition 5: `By` (`Slack(user)` | `Mcp`) in `Answer` and `ApprovalRecord`.**
  - Current evidence: AC-032, AC-046 (record "given through MCP").
  - Lower-surface insufficiency: a sentinel user string such as `"mcp"` would put a value that is not a Slack id into a Slack-id field, and the `<@…>` notes would render it as a mention.
  - Subtraction result: AC-032 and AC-046's MCP mark are unmet.
- **Addition 6: `channel::buttons(kind, about_issue)`.**
  - Current evidence: AC-095 ("responds with what that message offers").
  - Lower-surface insufficiency: a second copy of the kind→buttons mapping would let the session and Slack drift apart.
  - Subtraction result: if the mapping is inlined twice, it is one fact kept in two places (ovenspring-ai-development-guide, commonalization criteria).
- **Addition 7: launch exclusion of Oven Spring's server in `mcp.rs`, plus the `OVENSPRING_LAUNCH` refusal.**
  - Current evidence: AC-064 and its Security NFR, "whether as an MCP server given to it or by starting it itself".
  - Lower-surface insufficiency: the env refusal alone fails where a CLI does not pass `OVENSPRING_LAUNCH` to an MCP server's environment. The `resolve` refusal alone stops neither a launch's shell starting the server nor agy loading the owner's own agy registration of it.
  - Subtraction result: if either is removed, one of the named paths reaches the server.
- **Addition 8: `App::running_port`, `DecisionRecord.begun_at`, and a session preview on a merge decision that is no longer open.**
  - Current evidence: AC-095 (the owner receives the preview's address). `[app].setup` has no time bound before a start (`app.rs` `launch`, `setup`; `docs/GUIDE.md` shows package installation as setup), so a start can outlive the call that asked for it, and the owner can hold the merge in Slack before asking again (finding I005).
  - Lower-surface insufficiency: `App::start` would launch an app for a decision that is no longer open. A store of late results would add a record, a reader and its cleanup. Bounding setup would leave a repository whose setup is slow without any session preview, and Slack's preview would change with it. Reading the app by key alone returns a later run's app for an earlier run's closed decision, against the run-lifetime rule that a live action reaches only the run it was offered for (`docs/design/issue-record-lifetime-design.md`, Selected Design §9; finding I005). The decision's Slack `ts`, which Slack's press uses (`pressed_run_ended`), is absent for a decision answered while Unsent. Its `sprint` does not separate two runs of one key in one sprint, and a held carry-over moves its run to another sprint. So the decision keeps its run's `begun_at`, one field written where `sprint` already is. A decision written before this change has none. Its run is still known while it is open, because an open decision belongs to the working record, so the session preview's dispatch writes it then: a separate pass over every stored decision at start would add a second writer for the same fact, and leaving it `""` loses the address of a preview started on it and then held (finding I005).
  - Subtraction result: without `running_port`, a preview whose start outlived its call, followed by a hold, leaves the owner no way to receive its address through MCP. Without `begun_at`, an earlier run's merge decision returns a later run's preview as its own (AC-095). Without the write at dispatch, a decision written before this change loses its started preview's address once the merge is held (AC-095, finding I005).

Not added:
- a push channel (both CLIs poll);
- a late-result store: a call that outlives its deadline is withdrawn or reported as taken. A preview whose start outlives its call is reached by asking for it again (step 4, Addition 8). Every other taken response's outcome shows in `waiting`;
- a process-ancestry check for agy: agy passes its environment to the servers it starts, user-level ones included (Assumed Behaviors, probe for I001);
- Codex-specific UI (one JSON string node);
- a guard rule;
- elicitation for non-approval responses (ADR-0009 names approvals only);
- cleanup of orphaned result files (Design Boundaries).

### Data Contracts

#### `By`

```yaml
Contract: ovenspring_daemon::owner::By
Rust: enum By { Slack(String /* Slack user id */), Mcp }
Serialized (flattened into Answer and ApprovalRecord):
  Slack: "user": "<Slack user id>"      # unchanged from today
  Mcp:   "via": "mcp"                   # no "user" key
Parse: a record with "user" is Slack; one with "via": "mcp" and no "user" is Mcp; neither is a corrupt record (StoreError::Corrupt via serde error)
Methods:
  said(): "by <@U…>" | "through MCP"   # used in every resolve note
Invariants:
  - A Slack By always carries a non-empty user id; Mcp carries none.
```

Notes built from it: `Approved {said}.`, `Sprint closed {said}.`, `Held for the sprint review {said}.`, `Issue canceled {said}.`, `Resolved {said}.`. `Answered.` is unchanged.

#### Offered responses

```yaml
Contract: session::offers(d, preview) -> Vec<Response>
Response: approve | hold | resolved | cancel | preview | answer
Rule:
  - each Button in channel::buttons(d.kind, d.issue.is_some()) → its response
    (Spec: cancel when about an issue; Merge: approve, hold; Sprint/Prototype/Design/Prd/Review: approve;
     Recovery: approve, resolved, cancel when about an issue; Stopped: resolved, cancel when about an issue)
  - preview when d.kind == Merge and preview (config.app.start is set)
  - answer when owner::reply_reaches(d) is Some
  - nothing when d.status is not Pending or Unsent
```

#### Request and result files

```yaml
Contract: <isolated>/session/requests/<name>.json, written by session::submit (atomic write)
name: "<pid>-<unix nanos>" (digits and one hyphen; made by the MCP process, never from input)
Body:
  decision: string                      # an id read from records::decisions, never a path
  response: "approve"|"hold"|"resolved"|"cancel"|"preview"|"answer"
  text: string                          # present only for "answer"; trimmed, non-empty
Consumer: Daemon::take_session_responses — isolated_names("session/requests"), sorted; reads, then deletes before applying;
  a delete that finds no file means the MCP process withdrew it: skipped, no result written;
  an unparseable file is deleted and logged as {"event":"session-request-invalid","name":…}
Ownership: exactly one side deletes the file. The daemon's delete takes it; the MCP process's delete withdraws it.

Contract: <isolated>/session/results/<name>.json, written by the daemon (or its preview thread)
Body:
  settled: bool     # true when the response took effect (preview: the app started)
  text: string      # what the tool returns, e.g. "Approved.", "“GH-12: …” was already settled; nothing changed.",
                    # "Answering through MCP is off in Settings; nothing was done.", "GH-12's preview: http://localhost:4100"
Consumer: the MCP process that wrote the request polls every 200 ms until the call's deadline (receipt + 240 s), returns text (isError = !settled), deletes the file.
At the deadline with no result, the MCP process deletes its own request file:
  deleted (not taken): "Oven Spring had not taken your response yet; it was withdrawn and nothing was done. Respond again." (isError true)
  not found (taken):   "Oven Spring took your response and is still applying it; `waiting` shows whether the request is settled." (isError true)
                       preview instead: "Oven Spring is still starting <key>'s preview; ask for the preview again to receive its address." (isError true)
                       The start goes on. A later preview request waits behind it on the preview lock and returns the running app's address (Selected Design, step 4).
```

#### MCP server (`ovenspring mcp`)

```yaml
Implementation: rmcp ServerHandler served by rmcp's stdio transport (transport-io) on a Tokio runtime; stderr for diagnostics only.
  The SDK frames messages, answers ping, handles each request in its own task, and matches every response to its request id.
initialize (rmcp negotiate_protocol_version):
  supported_protocol_versions: ["2025-06-18", "2025-11-25"]   # both carry initialize and server-initiated elicitation
  protocolVersion: the client's when supported, else the latest supported ("2025-11-25")
  capabilities: { tools: {}, resources: {} }
  serverInfo: { name: "ovenspring", version: CARGO_PKG_VERSION }
form gate: peer.supported_elicitation_modes() contains Form
  (an "elicitation" capability that is {} or has "form"; not one with only "url"; not an absent one)
tools/list result: { tools: [ … ] }:
  - name: waiting
    description: "What the factory waits on you for in this repository, with each request's id and the responses it takes."
    inputSchema: { type: object, properties: {} }
    _meta: { "openai/ui": { entrypoints: [ { type: "statusline", resourceUri: "ui://ovenspring/status" } ] } }
  - name: read_request
    inputSchema: { type: object, properties: { id: { type: string } }, required: [id] }
  - name: respond
    inputSchema: { type: object,
      properties: { id: {type: string}, response: {enum: [approve, hold, resolved, cancel, preview, answer]}, text: {type: string} },
      required: [id, response] }
tools/call result: { content: [ { type: text, text } ], isError: bool }
  waiting text: JSON array of
    { id: decision id | null, issue, ask (overview `Ask`, serialized as the dashboard API serializes it), title, delivered, link, responses: [Response], text? }
    a ready-to-merge wait has id null, responses [], link = its pull request, and
      text = owner::ready_text(record, config) + "\nMerge it on GitHub."
      ready_text = "<key>: <title> is ready to merge: <pr_url>" + ("\nIt includes what a person reviews:" + "\n- <name>: <words>" | "\n- <name>" per named approval), as the Slack notice
  read_request text: JSON { id, title, text, documents: [ { name, content } ], responses: [Response] }
resources/list result: { resources: [ { uri: "ui://ovenspring/status", name: "status", mimeType: "application/json" } ] }
resources/read (uri == "ui://ovenspring/status") result:
  { contents: [ { uri: "ui://ovenspring/status", mimeType: "application/json", text: <JSON string of the line> | "null" } ] }
  never an error for this URI; any other uri → JSON-RPC error -32002 (rmcp ErrorData::resource_not_found)
elicitation/create (approve only, sent from the respond call's own task as
    peer.send_cancellable_request(ServerRequest::CustomRequest(CustomRequest::new("elicitation/create", Some(params))), PeerRequestOptions::no_options());
    Peer::create_elicitation is not used: it hides the request id and always adds mode):
  params (the same on 2025-06-18 and 2025-11-25; no "mode", which 2025-11-25 reads as form mode):
    { message: "Approve <title>?\n\n<summary>", requestedSchema:
      { type: object, properties: { approve: { type: boolean, title: "Approve", description: "Check to approve. An approval here counts as yours." } },
        required: [approve] } }
  answer: the call keeps the RequestHandle and awaits `&mut handle.rx` (a public field) in one tokio::select! with RequestContext.ct.cancelled() and a sleep until the call's deadline.
    RequestHandle::await_response() is not used: it takes the handle by value, and cancel takes the same handle (rmcp src/service.rs:614, :725).
    The received Result<ClientResult, ServiceError>: an error approves nothing; a ClientResult, whichever arm it is, is serialized to JSON and parsed as rmcp ElicitResult { action, content };
    a result that does not parse approves nothing ("Nothing was approved.")
  correlation: the form is one request the SDK matches to its JSON-RPC id (RequestHandle.id). Only the respond call that sent it awaits that answer,
    and that call carries the one decision id and response it was given. Nothing else reads a form answer.
  live window: from sending the form until the first of: the answer, the call's RequestContext.ct cancelled (client notifications/cancelled), the call's deadline.
    On cancellation or deadline the select! ends the borrow of handle.rx and the call runs handle.cancel(Some(reason)).await, which sends notifications/cancelled
    with that request id so the client can withdraw the form. The serve loop then removes that id's pending responder (src/service.rs:1547-1553), so a later
    answer to the form reaches nothing. The call writes no request file.
  approval only when result.action == "accept", result.content.approve == true, and the call is still live (ct not cancelled, before the deadline) when the request file is written
Refusals (isError true, nothing written): setting off; daemon not running; not a git repository;
  unknown or settled id (a preview on a merge decision excepted, Selected Design step 4); response not offered; empty answer text; client without form-mode elicitation for approve
  ("This CLI cannot show the approval form; approve in Slack."); form declined, cancelled, unchecked, or outlived by its call ("Nothing was approved.")
```

#### `ovenspring status-line`

```yaml
Output: one line on stdout followed by "\n"; exit 0 in every case
Line: "Oven Spring: 1 request waits for you" | "Oven Spring: <n> requests wait for you" | "" (nothing to show, off, not running, not a repository, unreadable state)
```

#### Config

```yaml
Contract: .ovenspring/config.toml
[owner_session]
mcp = false        # default when the section is absent; deny_unknown_fields
Settings: SettingsSection::OwnerSession ("owner-session"), body { mcp: bool }, no connection check, saved without touching other sections
```

### Field Propagation Map (When Fields Cross Boundaries)

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| decision | MCP process → request file → daemon | preserved | JSON string, a `DecisionRecord.id` | `open_decision(id)`. Absent or settled → refusal result | The MCP process takes it only from `records::decisions` |
| response | MCP → request file → daemon | preserved | lowercase string from the closed set | serde enum. Unknown → invalid file | Re-checked against `offers` by the daemon |
| text | Tool input → request file → `answers/<id>.md`, `Answer.text` | preserved | JSON string, trimmed | non-empty required | Same path as a Slack reply's text |
| by | Daemon → `Answer` / `ApprovalRecord` → export | transformed | `"user":"<id>"` or `"via":"mcp"` | `By` deserializer | Export writes the record as stored. `ApprovalRecord.permalink` stays optional: absent for an approval through MCP on an Unsent decision. The record contract in `docs/design/owner-interface-design.md` (Decisions and approvals; Data Contracts, Approval) names both shapes |
| decision begun_at | Working record → `DecisionRecord` (`new_decision`; for a decision written before this change, the session preview's dispatch while it is open) → session preview check | preserved | RFC 3339 string, as `IssueRecord.begun_at`; `""` when absent | string equality with the working record's `begun_at`; `""` matches no run, also when the working record's own `begun_at` is `""` (begun before the record-lifetime change, `docs/design/issue-record-lifetime-design.md`, Migration Strategy) | A held carry-over keeps its record's `begun_at`, so its decision still names it after moving to the next sprint |
| result text | Daemon → result file → tool result | preserved | JSON `{settled, text}` | serde | Deleted after it is read |
| mcp toggle | Settings → config.toml → MCP process / daemon | preserved | TOML bool | `Config::load` | The MCP process reads it on each call. The daemon reads it from the file immediately before applying each request, never from the tick's configuration |
| status line | session::status_line → stdout / resource text | transformed | plain line / JSON string or `null` | Codex `UiTree::from_str` | Same text in both |

### State Transitions and Invariants (When Applicable)

```yaml
State Definition:
  - Request file: absent → written (MCP) → taken (daemon deletes) → result written → result read (MCP deletes)
                  written → withdrawn (MCP deletes at its deadline; the daemon then skips it)
  - Approval form: sent → answered (accept + approve:true while live → request written | anything else → nothing)
                   sent → abandoned (call cancelled or deadline → form cancelled, a later answer dropped)
  - Decision: unchanged state machine (Unsent | Pending → Answered | Superseded)
State Transitions:
  Pending|Unsent → session approve/hold/resolved/cancel/answer → Answered (same as Slack)
  Pending|Unsent(Merge) → session preview → unchanged
  Answered|Superseded(Merge) → session preview → unchanged; the running app's address when the working record is the decision's run (same begun_at, not ended), else nothing to preview
  Answered|Superseded → any session response → unchanged, refusal result
System Invariants:
  - No session response changes a record while [owner_session] mcp is false: the daemon reads it from config.toml as it applies each request.
  - An approval through MCP exists only after an accept carrying approve == true, answered while its respond call was live.
  - A session preview starts an app only while its merge decision is open, and so only for the run that decision belongs to. For a closed decision it only reads the app of the decision's own run: the working record has not ended and has the decision's `begun_at`.
  - A request file is applied or withdrawn, never both.
  - Only the daemon writes decisions, approvals, issues and Slack.
  - A request file is applied at most once (deleted before it is applied).
```

### UI Error State Design (when feature includes frontend)

| Component / Screen | Loading | Empty | Error | Partial |
|-------------------|---------|-------|-------|---------|
| S-05 Connections, `OwnerSessionRow` | As other rows | n/a | The save refusal shown by `SettingRow`, as other rows | n/a |

The row follows `ErrorNoticesRow`: name "Coding agent session"; applies "Applies at once."; what "Read, answer and approve the factory's requests in your own Claude Code or Codex session, through Oven Spring's MCP server. An approval given there counts, whoever answers its form."; summary **On** / **Off**; RadioGroup on/off, Off selected until the owner turns it on. A Storybook story is added beside `ErrorNotices`.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Gate | Setting off, daemon not running, not a repository, config unreadable | Each call | Refuse; status blank | Tool says why; status line empty |
| Business logic | Settled id, response not offered, empty text | MCP pre-check and daemon re-check | Refusal result, no change | Tool says why |
| Elicitation | Decline/cancel/unchecked/no form-mode capability/call cancelled or past its deadline | Form result, `RequestContext.ct`, deadline | Nothing written; the form request is cancelled | "Nothing was approved." |
| Timeout | No result by the call's deadline | MCP poll | Withdraw the request if not taken; otherwise report it taken | Tool says which, and how to see the outcome |
| Infrastructure | Request file unparseable | Daemon take step | Delete, log `session-request-invalid` | Tool reaches its deadline and says the response was taken and `waiting` shows the outcome |
| Infrastructure | Handler failure (store error) | `settle_part` as other tick parts | Result "did not take effect: <error>"; the failure goes through the tick's existing reporting | Tool shows the error |
| External | `mark_resolved` fails | As today | Logged `channel-error`, not retried | Slack message keeps buttons; decision answered |
| Protocol | Malformed JSON-RPC message | rmcp transport | Handled by the SDK | CLI shows the error |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Hybrid. First a protocol slice that proves the riskiest external contracts on the MCP side: the Codex status resource, the approval form, and a resource read while the form is open. Then vertical value slices: responses applied end to end, approval records, launch exclusion, Settings and guide.
**Selection Reason**: the CLI contracts (Codex's one-second read, its envelope, elicitation through the SDK) are the premises that would send the design back. The daemon handlers are reused and low-risk.

### Technical Dependencies and Implementation Order

1. **Config toggle + `session::requests` / `status_line` + `ovenspring status-line` + the `rmcp` server with `waiting`, `read_request`, the status resource, and the MCP side of `respond` (validation against `offers`, the form gate, the approval form with its live window, `session::submit`, the result wait with withdrawal at the deadline)**
   - Technical Reason: the earliest proof of AC-092/093/094, the Codex envelope, and the form round trip up to the request file (Early Verification Point).
   - Prerequisites / Dependent Elements: `OwnerWait.decision`, `owner::documents`, `owner::ready_text`, `channel::buttons`, `lock_held` visible in the crate.
2. **`By` + handler revisions + `take_session_responses` (read, delete or skip a withdrawn request, gate from config.toml, dispatch) + the session preview's decision check under the lock, `DecisionRecord.begun_at` set in `new_decision` and, for an open decision without it, at the session preview's dispatch, and `App::running_port` for a closed decision of the working run**
   - Technical Reason: AC-096 effects through the existing handlers.
   - Prerequisites: 1.
3. **Approval through `press` with `By::Mcp` + approval record + export + gate merge**
   - Technical Reason: AC-097, AC-032, AC-046, AC-028.
   - Prerequisites: 2.
4. **Launch exclusion (`mcp.rs`, `OVENSPRING_LAUNCH` refusal)**
   - Technical Reason: AC-064. It is independent of 2–3 but must land in the same pull request.
5. **Settings row (server section, dashboard row, story, types), UI Spec row, GUIDE registration section**
   - Prerequisites: 1.

### Migration Strategy

No migration is needed. Existing decision and approval files keep `"user"` and load as `By::Slack`. An existing decision has no `begun_at` and reads `""`. A session preview dispatched while it is open writes the working record's nonempty `begun_at` onto it before the start, so a later preview on it after a hold returns the started app's address as for a new decision (Selected Design, step 4). One closed before any session preview on it keeps `""`, which matches no run, and its session preview says there is nothing to preview; a Slack preview on it replied in its thread as today. A working record begun before the record-lifetime change keeps `begun_at` `""`, as that design leaves it (no backfill). Its decisions then carry `""` too, so a session preview on one of them starts only while the decision is open and says there is nothing to preview once it closed. A config without `[owner_session]` reads as off. A binary older than this change rejects a config with `[owner_session]` (`deny_unknown_fields`), as for every section added before.

## Security Considerations

- **Authentication & Authorization**: Slack responses keep `is_owner`. A session response is authorized by the owner's setting (ADR-0009), which the daemon reads from config.toml as it applies each request, and by reaching the isolated directory. Only the owner's own user can do that, and launches are denied it by the launch hook (protected paths). The MCP process runs as the owner. No launch can start it, whether through its own shell or through agy loading the owner's own agy servers (`OVENSPRING_LAUNCH` refusal, inherited by agy's stdio servers). No launch can be given it (`mcp::resolve`). An agent or hook in the owner's registered session can respond. The owner accepts this by turning the feature on (ADR-0009 Negative Consequences), and nothing tries to tell them apart.
- **Input Validation**: tool inputs are validated in the MCP process: the id is one of the decisions read from the store, the response is in the closed set and in `offers`, and the answer text is non-empty. The daemon validates again. No path is built from input: request names are made from the pid and time. The approval requires the form's affirmative field, so a client's silent accept approves nothing.
- **Sensitive Data Handling**: the server reads what the Slack message already shows the owner (decision text, attached PRD/Design Doc). It never reads credentials and has no network access. Result texts carry no credentials. The preview address is local.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| Slack (`Channel`) | Yes (`SlackStub`) | External I/O; the resolved note and attach are observed on the stub |
| GitHub (gate merge) | Yes (`FakeGitHub`, existing) | External I/O |
| Claude Code / Codex | Yes, a test JSON-RPC client over the spawned binary's stdio | The CLIs cannot run in tests; the test sends their documented messages and checks the envelope `decode_tree` requires |
| Daemon handlers, store, config | No | Behavior under test |
| Running daemon | Test holds `daemon.lock` and runs `Daemon::tick` in-process, against the same state directory as the spawned `ovenspring mcp` | Same lock contract as `lock_held`. The tick is the daemon's production composition |

### Data Layer Testing Strategy

- **Schema dependencies**: `DecisionRecord`, `Answer`, `ApprovalRecord` (`crates/daemon/src/owner.rs`); `OwnerSessionConfig` (`crates/core/src/config.rs`); request/result files (`crates/daemon/src/session.rs`).
- **Test data approach**: records written through the daemon in temp state (`support::Env`). An approval JSON in today's shape (`export_int.rs` fixture) is loaded to prove compatibility.
- **Mock limitations acknowledged**: no live CLI renders the form or the status line.

### Integration Verification Points

- Spawned `ovenspring mcp`: handshake, the `tools/list` result object whose `waiting` tool carries the entry point, the `resources/list` result object, the `resources/read` envelope with `null` and with a line, toggle-off refusals, and the `OVENSPRING_LAUNCH` refusal, both direct and through `sh -c "cd <repo> && exec …"`. A client declaring `elicitation: {url: {}}` only is refused for `approve`.
- Spawned `ovenspring mcp` with an open `respond approve` waiting on its form: a `resources/read` sent meanwhile is answered within 1 s. The `elicitation/create` the client receives has no `mode` field, under both a `2025-06-18` and a `2025-11-25` handshake. After the test client sends `notifications/cancelled` for the call, the client receives `notifications/cancelled` whose `requestId` is the form's id; it then answers the form with accept and `approve: true`, and no request file exists.
- Stdio to daemon, one composition: spawned `ovenspring mcp`, with the test holding `daemon.lock` and ticking an in-process daemon with `SlackStub` and `FakeGitHub` on the same state.
  - On a Pending Merge decision for sha S, `respond approve`, the form answered with accept and `approve: true`, and a tick return "Approved.". `approvals/<id>.json` carries `"via": "mcp"` and sha S, the stub shows `Approved through MCP.`, and a following gate pass merges S.
  - On a Pending Design decision, the form answered with `decline` returns "Nothing was approved.". No request file is written, and after a tick there is no approval and the decision is still Pending.
- In-process daemon + request files: each other response's effect on records and the `SlackStub` note (Output Comparison).
  - The preview result address.
  - A preview whose merge decision is superseded before the worker takes the lock starts no app, and the result says there is nothing to preview.
  - A preview request on a merge decision held after its app started returns that app's address and starts no second app (`app.pid` unchanged). The same request with no app running starts nothing and says there is nothing to preview.
  - The same on a Pending merge decision stored without `begun_at` (a file in the shape written before this change) while the working record has a nonempty `begun_at`: after the first preview request's tick the decision file carries the working record's `begun_at`; the merge is held through the `SlackStub`; a second preview request returns the running app's address and `app.pid` is unchanged (finding I005).
  - A preview request on run A's held merge decision, after A ended and run B of the same key began and started its app, returns "<key> has no work left to preview." and starts no app, and B's `app.pid` is unchanged (finding I005).
  - With a working record whose `begun_at` is `""`: a preview request on its open merge decision starts the app and leaves the decision's `begun_at` `""`; after a hold, a second preview request says there is nothing to preview and starts no app (Conflict-007).
  - A request whose file the MCP side deleted is not applied.
  - With the setting saved Off on disk after the daemon loaded its configuration and before the tick reached the session step, the request is refused.
- `mcp::available`/`resolve` for both registration forms; the existing launch-args test still shows no Oven Spring server.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: a session response produces the same records, facts and Slack update as the same Slack response, with `By::Mcp` in place of the Slack user and notes saying "through MCP". Nothing is readable or changeable while the setting is off. The Codex resource always decodes as a `UiTree`.
- **Verification method**: in-process daemon tests comparing a session response with the Slack press/reply on the same decision kind (Output Comparison). Spawned-binary protocol tests. Unit tests for `offers`, `status_line`, `By` serde, and the `mcp.rs` recognition.
- **Verification timing**: protocol and form tests after step 1. The stdio-to-daemon approval and refusal, and the effect comparisons, after steps 2–3.

### Early Verification Point

- **First verification target**: after step 1, the spawned `ovenspring mcp` (with `daemon.lock` held by the test) answering `resources/read` for `ui://ovenspring/status`, with nothing waiting (`"null"`) and with one Pending Design decision (the JSON string line). Then `respond approve` on that decision sends `elicitation/create`. A second `resources/read` sent while the form is open is answered. Answering the form with accept and `approve: true` writes one request file naming that decision and `approve`. The call then waits for its result, which comes after step 2.
- **Success criteria**: one text content, the same URI, `application/json`, text parsing as `null` or a JSON string. Each read is answered in under 1 s, the one during the open form included. The form's `requestedSchema` has the one required boolean. Exactly one request file exists after the accept, and none after a decline.
- **Failure response**: if reads cannot be answered alongside an open form through the SDK, return to Addition 4 before building responses on it.

### Output Comparison (When Replacing or Modifying Existing Behavior)

- **Comparison input**: two identical decisions of the same kind (Spec text answer; Design approve; Merge approve and hold; Recovery resolved; Stopped cancel). One is answered by a `SlackStub` event, the other by a session request.
- **Expected output fields**: `DecisionRecord.status`, `answer.kind`, `answer.text`, `answers/<id>.md` content, the issue's applied fact or stage, `ApprovalRecord` fields except `by`/`at`, and the resolved note with `<@U…>` swapped for `through MCP`.
- **Diff method**: JSON field-by-field after removing `by`, `at` and `id`.
- **Transformation pipeline coverage**: `send_decision` content → `read_request` (title, full text = summary + details, documents from `owner::documents`). `overview::waits` → `waiting` and `status_line` (the same waits as `overview().decisions` minus the working agreements entry). `on_action (Approve)` → session approve (the same answer source text and facts).

## Design Boundaries

- **Intentional limitations**:
  - A text reply on a merge request starts a conversation with the lead in Slack (AC-033). It is not a response through MCP, because AC-095 lists the merge request's responses as approval, hold and preview.
  - The ready-to-merge notice's Preview button stays in Slack. AC-095 gives a ready pull request reading and merging on GitHub only.
  - One repository per registration, with nothing that combines several repositories (PRD Out of Scope).
  - A result file stays in `session/results/` when the daemon took its request but the MCP call had already reached its deadline, or when the MCP process ended before reading it. Each is a few bytes, read by nobody, and changes no behavior.
  - A call past its deadline tells the owner whether their response was withdrawn or taken. It does not return a taken response's later outcome; `waiting` shows whether the request is settled. A taken preview whose start outlives its call is reached by asking for the preview again (Selected Design, step 4).
  - Hold, resolved, cancel and answer take no form. ADR-0009 requires one for approvals only.
  - A question, recovery or stop answered through MCP while Unsent has no Slack message, so the pull request body does not link it: `pulls.rs` `pull_body` links only decisions with a recorded `message.permalink` (`docs/design/factory-core-design.md`, Issue flow). Its answer stays in the decision record, `answers/<id>.md`, and the download.
- **Existing extension points used**: the `Channel` trait (`mark_resolved`, `reply`), consumed by Slack. The isolated-directory inbox (pattern of `cancels/`). `Config` sections and Settings sections (pattern of `notices`).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| Codex changes its experimental status-line provider (entry point, envelope or tree) | Medium: Codex status line goes blank or shows "Status line failed" | Medium | The contract is confined to `tools/list` meta and `resources/read` in `session_cmd.rs`, with a test for the envelope. ADR-0008 "Reconsider when" |
| The owner keeps the approval form open past the call's 240 s deadline | Low: nothing approved; owner responds again | Low | The form is cancelled by its request id at the deadline and a later answer is dropped. The tool says nothing was approved |
| The daemon's tick is slow (long GitHub or tracker pass) and a response is not taken within the call's deadline | Low: the response is withdrawn, and the owner responds again | Low | Withdrawal at the deadline. A taken response is reported as taken, with `waiting` to see its outcome |
| A later agy release stops passing its environment to the stdio servers it starts | High: an agy launch could reach a server the owner registered in agy | Low | Observed on agy 1.5.22 for user-level and plugin servers (Assumed Behaviors). The guide registers the server only in Claude Code and Codex (AC-093). The factory's own agy plugin servers depend on the same inheritance (`mcp::agy_config`), so a change would also break them visibly |
| `rmcp` changes its API across major versions (3.x is current) | Low: an upgrade needs handler edits | Medium | The SDK surface used is the handler trait, `Tool`, `send_cancellable_request` with `CustomRequest`, `RequestHandle` (`rx`, `id`, `cancel`), `ElicitResult` and `RequestContext`, all confined to `session_cmd.rs`. The spawned-binary protocol tests catch wire regressions |

## References

- Issue GH-108 and the owner's answers: `sources/answers/GH-108-spec-98.md`, `GH-108-spec-100.md`, `GH-108-prd-101.md`
- https://code.claude.com/docs/en/statusline
- https://github.com/openai/codex/tree/rust-v0.173.0/codex-rs/tui/src (statusline_provider, chatwidget/statusline_reader, ui_tree)
- https://github.com/openai/codex/tree/rust-v0.173.0/codex-rs/codex-mcp/src (rmcp_client.rs, elicitation.rs)
- https://modelcontextprotocol.io/specification (2025-06-18, 2025-11-25: tools, resources, elicitation)
- https://github.com/modelcontextprotocol/rust-sdk (`rmcp` 3.11.0 source: `src/service.rs`, `src/service/server.rs`, `src/model.rs`, `src/model/tool.rs`)
- https://modelcontextprotocol.io/specification/2025-11-25/client/elicitation (Protocol Messages: `mode` may be omitted for form mode)
- `docs/design/antigravity-cli-design.md` (row I006: agy stdio servers inherit agy's environment)
