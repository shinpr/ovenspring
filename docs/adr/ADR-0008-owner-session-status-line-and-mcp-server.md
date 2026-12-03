# ADR-0008 Reach the owner's coding agent session through its status line and Oven Spring's MCP server

## Status

Accepted

`Accepted` records the currently selected means, not an obligation to retain it. When later evidence supports a smaller sufficient choice, update or supersede this decision while the outcome, desired-future requirements, and non-goals remain true.

## Context

Until now an owner who is working in their own coding agent session must go to Slack whenever the factory waits on them (GH-108). The owner should notice a waiting request in that session, then read it and answer or approve it there (AC-092 to AC-096). Slack keeps working as before (AC-096). The owner works in Claude Code and Codex. Oven Spring runs as one background process per repository (docs/GUIDE.md), and that process alone holds credentials and writes to Slack (ADR-0007).

The issue suggests MCP Events for the notice. As of GH-108's requirements, neither Claude Code nor Codex supports Events for a third-party server: Claude Code 2.1.335 has none, and Codex 0.173.0 subscribes to events only from its own hosted `codex_apps` server (`codex-rs/codex-mcp/src/resource_client.rs`). Claude Code channels can push into a running session, but they are a research preview. A server outside Anthropic's allowlist needs `--dangerously-load-development-channels`, and channels are not available on every provider or plan (code.claude.com/docs/en/channels). Both CLIs can show a status line that updates while the session sits idle:

- Claude Code runs the command in its `statusLine` setting through a shell and reruns it every `refreshInterval` seconds (code.claude.com/docs/en/statusline). An MCP server cannot feed it.
- Codex has an experimental status-line provider: an MCP tool whose `_meta["openai/ui"].entrypoints` holds one `{"type": "statusline", "resourceUri": "ui://..."}`. The TUI reads that resource every second and expects one `application/json` text content holding a UI tree. A read that fails, or returns anything else, ends the polling for the rest of the session (`statusline_reader.rs`, the polling loop; `statusline_reader/resource.rs`, `decode_tree`). The provider is turned on by `[features] tui_extensions_statusline` and `tui.status_line_provider = { server, tool }`, both in user config (`codex-rs/tui/src/statusline_provider/descriptor.rs`, `codex-rs/tui/src/chatwidget/statusline_reader.rs`, `codex-rs/tui/src/chatwidget/statusline_reader/resource.rs`, `codex-rs/config/src/config_layer_source.rs`, at `rust-v0.173.0`).

## Decision Point

- **Question**: How does an owner's own coding agent session get, read and answer the factory's requests?
- **Why a decision exists**: MCP Events, Claude Code channels, and CLI status lines combined with an MCP server for reading and answering are each credible ways to bring a waiting request into the session. They differ in which CLIs show the request today, in what depends on preview or experimental CLI contracts, and in what Oven Spring must ship and keep working.
- **Scope boundary**: AC-092, AC-093, AC-094, AC-095, AC-096 in docs/prd/owner-decisions-in-slack-prd.md; AC-059 in docs/prd/install-and-set-up-prd.md; ADR-0007.

## Decision

### Decision Details

| Item | Content |
|------|---------|
| **Decision** | The owner notices a waiting request in the status line of Claude Code or Codex, and reads and answers it through Oven Spring's stdio MCP server. In Claude Code the status line is an `ovenspring` command that the `statusLine` setting runs and `refreshInterval` reruns. In Codex it comes from Oven Spring's MCP server, acting as the experimental status-line provider: a tool with a `statusline` entrypoint and a `ui://` resource that holds a JSON UI tree. Both show the same content. When nothing is shown (nothing waits, answering through MCP is off, or the repository's Oven Spring is not running), the command prints an empty line and the resource returns a valid blank UI tree, never an error or an empty response, so Codex keeps reading it and shows the next wait. The owner registers the server and the status line in their own CLIs, and Oven Spring leaves CLI configuration untouched. The directory each registration runs in decides the one repository it serves. The server and the command connect to that repository's running Oven Spring and neither start nor stop it. MCP Events and Claude Code channels are not used. |
| **Why this** | It is the only option that gives both CLIs a request the owner did not ask for, using mechanisms those CLIs ship now. Reading and answering use plain MCP tools, which every CLI supports. |
| **Known unknowns** | Codex's status-line provider is experimental and can change, so the shape of its entrypoint, resource and UI tree may need follow-up work. |
| **Reconsider when** | Claude Code and Codex support MCP Events, or a standard push to the session, for third-party servers; Codex changes or removes its status-line provider; Claude Code's `statusLine` stops running a shell command. |

## Rationale

The owner chose status lines plus Oven Spring's MCP server for both Claude Code and Codex (owner's answer on GH-108). Of the options, only this one shows a waiting request today in both CLIs the owner uses. It costs a status-line command for Claude Code and a provider for Codex that relies on an experimental contract.

### Options Considered

The options are compared at the lowest freshness that still delivers AC-094: the status line updates on its own while the session is idle, at the rate the CLI reruns it (Claude Code's `refreshInterval`, Codex's one-second read).

| Option | Product value from the requirements | Repository fit | Total complexity | Maintainability | Material trade-offs | Reversibility |
|--------|-------------------------|----------------|------------------|-----------------|---------------------|---------------|
| MCP Events | Reading and answering through tools (AC-095, AC-096); no notice in either CLI today, so AC-094 goes unmet | MCP server is new; the waiting record exists (AC-068) | MCP server plus an Events implementation against protocol revision 2026-07-28 | Follows a standard, which is still in beta | No unprompted notice until the CLIs add support | Cheap; the tools stay |
| Claude Code channels | Notice in Claude Code only; Codex gets none | MCP server is new | MCP server plus a channel implementation | Depends on a research preview whose flag and protocol may change | The owner starts Claude Code with `--dangerously-load-development-channels`; not available on Bedrock, Vertex or Foundry, and Team or Enterprise organizations must turn it on | Cheap; the tools stay |
| Status lines plus Oven Spring's MCP server | Notice in both CLIs (AC-094); reading and answering through tools (AC-095, AC-096) | MCP server is new; the CLI already finds the repository and its running process (`crates/cli/src/daemon_cmd.rs`, `crates/cli/src/main.rs:repository_root`) | MCP server, an `ovenspring` status command, a Codex status-line resource; registration steps in the guide | One status content shared by both renderings; Codex's part follows an experimental contract, and its resource answers every read with a valid tree, a blank one included | Codex needs a feature flag in user config; a Claude Code user with a status line already combines the two by hand | Cheap; either status line can be removed without touching the tools |

**Selected**: Status lines plus Oven Spring's MCP server, for both Claude Code and Codex (owner's answers on GH-108).

## Consequences

### Positive Consequences

- A request that arrives while the owner is idle in either CLI appears in the session, with no development flag and no wait for CLI support.
- The tools that read and answer requests work in any MCP-capable CLI, including ones without a status line.

### Negative Consequences

- Codex's status line depends on an experimental provider and may need follow-up work when it changes.
- The owner edits their own CLI configuration to register the server and the status line, following the guide.

### Neutral Consequences

- Each registration serves one repository. To see the requests of another repository, the owner registers a server and status line set to that repository's directory.
- If the repository's Oven Spring is not running, the status line is blank and the server's tools have nothing to read; neither starts it.

## Architecture Impact

1. Changes: the `ovenspring` CLI gets a stdio MCP server and a status-line command. Both read what waits on the owner from the same record the reminders and dashboard read (AC-068). The status-line command only displays. The MCP server alone passes the owner's responses to the repository's running Oven Spring, which stays the only process that writes to Slack and the tracker (ADR-0007).
2. New dependencies: an MCP server implementation in the CLI. The design doc chooses it.
3. Constraints: Oven Spring writes no file in the owner's CLI configuration. Factory agent launches never get this server (AC-064, ADR-0006).

## Related Information

- ADR-0004, ADR-0006, ADR-0007, ADR-0009
- docs/prd/owner-decisions-in-slack-prd.md AC-092 to AC-097
- Issue GH-108 and the owner's answers on it
- MCP Events: https://modelcontextprotocol.io/extensions/events/overview
- Claude Code status line: https://code.claude.com/docs/en/statusline
- Claude Code channels: https://code.claude.com/docs/en/channels
