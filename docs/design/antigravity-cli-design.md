# Antigravity as a Role's Agent CLI Design Document

## Overview

The owner can choose Antigravity (`agy`) for a role, in Settings or during setup, as they can choose Claude Code, Codex or OpenCode. Its launches use the same prompts and request agy's auto mode, or run in bypass. The guard stops the same commands and paths on agy as on the other CLIs, and the capabilities the product keeps out of every launch (image generation, agy's built-in browser) stay out. The owner's allowed MCP servers reach agy launches. Where the owner selects agy, the factory tells them what agy launches load that it cannot keep out.

The design adds a fourth adapter to `crates/agents/src/backend.rs`. agy takes no hook, MCP server or skill switch by flag or `--settings`, but it reads the `.agents/` customization root of every directory added with `--add-dir`. So each agy launch writes its customizations into its own launch directory, in the factory's state directory, and adds that directory. The files are: a `hooks.json` whose `PreToolUse` hook calls the existing `ovenspring hook` binary with that launch's rules; a `skills.json` that excludes the repository's unselected skills; and, when servers are allowed, a plugin holding them.

agy makes the lexicographically first workspace path its working directory. The launch directory and the state directory sort before the worktree. So agy reaches them through links inside one git-ignored folder of the working directory, `.agents/ovenspring/`, whose paths sort after it. The folder holds only symbolic links and its `.gitignore`, and it is kept out of commits and change snapshots the way the factory's skills already are.

## Background and Context

### Prerequisite Documents

- `docs/prd/agent-configuration-prd.md`: AC-007, AC-008, AC-009, AC-051, AC-052, AC-054, AC-058, AC-090 and AC-091 govern this change. AC-053 is OpenCode's and is unchanged.
- `docs/prd/oven-spring-product-wide-prd.md`: Antigravity is one of the agent backends (System context, Dependencies). Security: credentials never enter the repository, logs, downloads or prompts.
- `docs/prd/factory-recovery-prd.md`: AC-037. A provider overload is retried a bounded number of times; any other failure pauses the factory.
- `docs/prd/install-and-set-up-prd.md`: AC-065. Setup chooses the CLI every role starts on, and AC-091 places agy's notice there too.
- `docs/adr/ADR-0006-agent-launch-permissions-and-guard.md`: auto mode by default, bypass as one setting, a `PreToolUse` hook calling `ovenspring hook` for the deterministic boundaries, and project-scoped launches. This design applies the same decision to a fourth adapter and delivers the hook through the launch directory's `hooks.json`. The ADR's Decision Details and Architecture Impact are updated to name agy (Implementation Order step 7). The decision itself does not change.
- `docs/adr/ADR-0003` (via ADR-0006): skills reach agents through each CLI's own skill loading from the worktree. agy reads `.agents/skills`, where the factory already writes its skills.
- `docs/design/factory-core-design.md`: the launch contract (Agent CLIs table, launch rules, guard rules, skills placement, usage and cost). Updated with this design: its CLI tables name agy; its permission criterion, MCP paragraph, skills paragraph, P2 probe, transient-failure source and new-session criterion state agy's differences, each pointing here.
- `docs/design/owner-interface-design.md`: `GET /skills` returns one entry per CLI; updated with this design to include `agy` (`.agents/skills`). The effort choices are dashboard constants.
- `docs/design/events-and-error-notices-design.md`: per-CLI error keys `cli-<cli>`; updated with this design to include `cli-agy` in the CLI failure family and the `ErrorKey` set.
- `docs/design/distribution-design.md`: the config shape's `cli` values and the skill folders per CLI; updated with this design to include `agy` and `.agents/skills`.

### External Resources Used

No project-tier `docs/project-context/external-resources.md` exists. The agy facts this design depends on come from these sources:

| Resource | Feature-specific identifier | Notes |
|---|---|---|
| Antigravity 1.5.22 (installed binary) | `agy --help` flags `-p`, `--output-format stream-json`, `--model`, `--effort`, `--mode`, `--dangerously-skip-permissions`, `--add-dir`, `--conversation`, `--settings` | The command line the adapter builds |
| agy bundled docs | `~/.gemini/antigravity-cli/builtin/skills/agy-customizations/docs/{hooks,plugins,mcp_servers,json_configs,skills}.md`; `builtin/skills/migrate-agent-settings/SKILL.md` (plugin MCP variable rules) | Hook I/O contract, plugin layout, `mcp_config.json` schema, `skills.json` exclude |
| agy docs (web) | https://antigravity.google/docs/cli/headless/, https://antigravity.google/docs/hooks/ (Agent collaboration: `invoke_subagent`), https://antigravity.google/docs/permissions?tab=cli, https://antigravity.google/docs/commands/browser/ | Headless runs, stream events, hooks, permissions, the `/browser` route |
| `agy changelog` (1.5.22) | `AGY_ERROR` line (canonical status, HTTP or gRPC code, retryability, error ID; exit 3); `finished_reason`; `/browser` subagent and its Chrome DevTools tools; `image-generator` subagent; Auto mode's reads and writes outside the workspace; workspace manifests load only from inside the workspace or repository root | Failure routing, AC-052 scope, workspace links |
| Issue GH-120 verification notes | `state/sources/issues/GH-120.md` § Verification notes | Observed stream events, hook firing in both modes, denied-call outcome |
| Owner's bypass check | `state/sources/answers/GH-120-spec-93.md` | Launch-directory hook in bypass; agy's working directory rule |

### Requirement Convergence

- **Outcome**: N/A — covered by PRD `docs/prd/agent-configuration-prd.md` (AC-051, AC-090, AC-091, AC-058, AC-052).
- **Non-Goals**: N/A — covered by PRD `docs/prd/agent-configuration-prd.md` (Future / Out of Scope).
- **Left open by the owner**: None. The owner settled three points.
  - agy runs use agy's auto mode: "The factory's responsibility is to launch agy with the correct settings for auto mode. How agy behaves from there is agy's responsibility" (`state/sources/answers/GH-120-spec-89.md`, PRD AC-058).
  - The allowed MCP servers stay on agy: "Antigravity's is one more of the same kind, kept inside its backend" (`state/sources/answers/GH-120-spec-92.md`).
  - The guard's auto-mode case: "'Auto mode' in AC-090 means the factory's auto setting, which on Antigravity is the launch with --mode auto; what agy does with that request is agy's, not the factory's. The guard check for auto mode is that launch as the factory builds it" (`state/sources/answers/GH-120-spec-93.md`). In the same answer the owner states "The design needs runs to work in the worktree."

### Standards and Assumptions

#### Applicable Standards

- [x] Workspace lints: no `unwrap`, `expect` or indexing in production paths `[explicit]` - Source: `Cargo.toml` `[workspace.lints]`, `clippy.toml`
- [x] Every match on a closed set lists each value, so a new value fails to compile until handled `[explicit]` - Source: ovenspring-coding-principles (Function Organization); `Cli` and `ErrorKey` matches in `crates/agents/src/backend.rs`, `crates/daemon/src/errors.rs`, `crates/daemon/src/lib.rs:codex_readable`
- [x] Dashboard types come from Rust through ts-rs and are regenerated, not edited `[explicit]` - Source: `dashboard/src/api/types.gen.ts` header, `lefthook.yml`
- [x] A launch's own configuration lives in its launch directory, outside the worktree `[implicit]` - Evidence: `crates/agents/src/backend.rs:command` (`guard.json`, `claude-settings.json`, Claude's MCP config under `launch_dir`) - Confirmed: Yes
- [x] What the factory writes into a working directory sits in a folder holding a `.gitignore` of `*`, so `git add -A` leaves it out of commits and change snapshots `[implicit]` - Evidence: `crates/agents/src/assets.rs:IGNORE_ALL`, `install_skills`; `crates/daemon/src/issues.rs` (`git add -A`) - Confirmed: Yes
- [x] A hook that cannot decide does not let the call through `[implicit]` - Evidence: `crates/cli/src/main.rs:161-162` - Confirmed: Yes

#### Assumed Behaviors

- [x] agy loads `.agents/hooks.json`, `.agents/plugins/<name>/` and `.agents/skills.json` from a directory passed with `--add-dir`, as it does from the worktree - Evidence: Bounded Self-Verification Evidence rows I001 and I004 (`/hooks` listed the added directory's hook; `/skills` dropped the excluded repository skill) - Design effect: every factory file for an agy launch lives in its launch directory - Confirmed: Yes
- [x] A `PreToolUse` hook with matcher `*` in that file fires for every tool call, including calls a subagent makes. `{"decision":"deny","reason":...}` on stdout stops the call with no side effect. The run continues and exits 0 - Evidence: rows I001 and I007; GH-120 notes (Hooks, Denied calls) - Design effect: the hook enforces AC-090 and the AC-052 exclusions - Confirmed: Yes
- [x] A hook that exits 0 with no output leaves the call to agy's own permission checks and does not approve it - Evidence: row I001 (an MCP call that needed approval was refused by agy with the hook silent); `hooks.md` (`decision` required, `allow` approves) - Design effect: the hook never prints `allow` and prints nothing when it has no objection - Confirmed: Yes
- [x] The hook's input carries the call as `toolCall` {`id`, `name`, `args`}, a shell command as `args.CommandLine`, and common fields including `lastUserInput` (the whole prompt) - Evidence: `hooks.md` Input/Output Contract; GH-120 notes; probe hook log - Design effect: agy decoding reads `toolCall` only - Confirmed: Yes
- [x] A top-level `exclude` entry in a `skills.json` removes a skill whose directory name or absolute directory path equals it exactly. A declared `name` does not match. The exclusion also applies to skills that the repository's own `.agents/skills.json` adds, through `entries` and `inherits`, and it merges with that file's own exclusions - Evidence: rows I004 (`alp`, `a.pha`, `^alpha$` excluded nothing; `alpha` excluded `alpha` only) and I004 (third review) (an absolute path excluded only the skill at that path, in a path with a space; `extra-alpha` and `tools/skills/*` excluded nothing) - Design effect: Selected Design §7 writes each excluded skill as its absolute directory path - Confirmed: Yes
- [x] A plugin's `mcp_config.json` passes literal stdio `env` values and literal HTTP `headers`. A stdio server inherits agy's environment. `${NAME}` is not expanded from the environment - Evidence: row I006; `migrate-agent-settings/SKILL.md` ("Plugin MCP configs do **not** expand OS environment variables") - Design effect: `mcp::agy_config` resolves values before writing - Confirmed: Yes
- [x] `--settings` rejects `hooks`, `mcpServers`, `mcp`, `mcp_servers`, `skills`, `disabledSkills`, `skillOverrides` and browser switches (`browserEnabled`, `browser_enabled`, `allowBrowserUse`) - Evidence: codebase analysis probes; row I007 - Design effect: nothing of this design goes through `--settings` - Confirmed: Yes
- [x] The stream's `init` event carries `conversation_id` at its top level and `model`, `permission_mode` and `tools` inside `init`. Each finished `step_update` carries that step's own `usage`. `result.usage` is the turn's total. `input_tokens` excludes cached input - Evidence: row I009 - Design effect: Selected Design §8 - Confirmed: Yes
- [x] The guard hook in an added launch directory fires in bypass and in the launch the factory builds for auto mode - Evidence: the owner's bypass check (`GH-120-spec-93.md`): `init.permission_mode` `always-proceed`; `touch` and a read naming the protected file were denied by the hook with no file created and no content returned; an unguarded `echo` ran; a hook that exited with an error also made agy deny the call. The auto-mode case is the launch with `--mode auto`, which the owner settled; row I001 observed it (agy fell back to `request-review`); the lead's exception step repeated the bypass check through this design's workspace link (row I001 (third review)) - Design effect: the hook stays in the launch directory - Confirmed: Yes
- [x] agy makes the lexicographically first workspace path (its working directory and every `--add-dir`) the agent's working directory, whatever the argument order. It keeps each path as given, without resolving symbolic links - Evidence: the owner's check (`GH-120-spec-93.md`); rows I001-cwd (`--add-dir <state root>` made `cwd` the state root; links under `<worktree>/.agents/ovenspring/` left `cwd` the worktree, with `workspacePaths` listing the link paths) - Design effect: Selected Design §3 - Confirmed: Yes
- [x] Hooks, `skills.json` and a plugin's MCP servers load from an added directory reached through a symbolic link, and through a linked parent directory - Evidence: rows I001-cwd and I004 (hook log, `/skills` without `beta`, `call_mcp_tool` to `ovenspring-mcp_probe`) - Design effect: the launch directory is added through `.agents/ovenspring/launches/<launch>` - Confirmed: Yes (hooks also in bypass, row I001 (third review))
- [x] Image generation and the built-in browser reach a launch through `invoke_subagent` with `args.TypeName` `image-generator` or `browser` (the `/browser` command and an ordinary image request both route there) or, in the documented batch shape, with that type in an `args.Subagents[].TypeName`, through `generate_image`, and through built-in tools whose names contain `browser`. No built-in Chrome DevTools server is configured outside the `browser` subagent - Evidence: row I007; Google Hooks, Agent collaboration (https://antigravity.google/docs/hooks/#agent-collaboration: `TypeName` and `Subagents[].TypeName`); `agy mcp list` ("No MCP servers configured"); changelog (`image-generator`, `/browser` subagent's Chrome DevTools tools) - Design effect: Selected Design §5 - Confirmed: Yes
- [x] A run that agy refuses before its turn ends with exit 1 and a `result` event `{"status":"ERROR","error":...}`. An unknown `--conversation` gives `conversation "<id>" not found` with `result.conversation_id` = the id. An invalid model gives `invalid model selection ...` with an empty `conversation_id`, whether or not the run resumes - Evidence: row I008 - Design effect: Selected Design §8, §9 - Confirmed: Yes

#### Bounded Self-Verification Evidence

All probes ran agy 1.5.22 with `gemini-4-hydrogen-low` in throwaway git repositories under `/tmp`. Each launch directory was passed with `--add-dir`, and a probe hook script stood in for `ovenspring hook --cli agy`. `--mode auto` reported "not available for this account; continuing in the default mode", and `init.permission_mode` was `request-review`. The rows marked "second review" and "third review" used the factory's layout: `/tmp/agyp/state/{board/active,outputs,launches/<l>}` and the worktree `/tmp/agyp/state/worktrees/w`. The owner ran the bypass check (`GH-120-spec-93.md`); this session's permission policy refuses `--dangerously-skip-permissions`.

| Applied finding | Premise | Method and observed boundary | Observation | Limitation | Design effect |
|---|---|---|---|---|---|
| I001 | A launch-directory hook stops guarded shell and protected-path calls without side effect. A silent hook leaves agy's approval in force | Prompted `run_command touch`, `read_file` of a protected file, a networked `curl`, and an MCP call that needs approval. Observed the stream steps, the files in the repository and the hook log | `touch` and the read: `ERROR`, "tool call denied by pre-tool hook". No file was created. The MCP call was refused by agy ("user denied permission for mcp(...)") with the hook silent. `curl` ran in agy's sandbox without network. The run ended `SUCCESS`, exit 0. A hook command written as `'<path with spaces>' --rules '<path with spaces>'` ran and denied | Bypass and true auto mode were not observed (Assumed Behaviors, last row) | Hook moves from a worktree plugin to `launch_dir/.agents/hooks.json`, with the launch's rules path in its command. The silent "no objection" answer is kept |
| I004 | Different role selections, overlapping launches and a repository-owned manifest each yield the right skill list | `/skills` with skills `alpha`, `beta` in `.agents/skills`, a repository `.agents/skills.json` adding `tools/skills/{gamma,delta}` and excluding `alpha`, and a launch-directory `skills.json` | No added directory: `alpha`, `beta`. Launch exclude `beta`: `alpha` only. Repository manifest only: `beta`, `delta`, `gamma`. Both, launch exclude `beta`, `delta`: `gamma`. The repository's files were unchanged | Overlap is shown by construction: each launch reads only its own added directory | `skills.json` moves to the launch directory. The commit pathspec and the tracked-manifest exception are removed |
| I006 | Plugin servers work and receive their configured env and auth | Plugin with a Python stdio server (`env` literal, plus an inherited variable) and a local Streamable HTTP server (literal `Authorization`, and a header written `Bearer ${PROBE_TOKEN}`). Called each server's tool, with an allow rule for those tools only | The stdio tool returned `LIT=lit-value INH=inh-value`. The HTTP server received `Bearer resolved-test-token` on `initialize` through `tools/call`, and the tool answered. The `${PROBE_TOKEN}` header arrived as the literal text | Bypass not run. Approval in auto mode is agy's (AC-058) | `mcp::agy_config` drops pass-through stdio entries and resolves every other `${NAME}` before writing. The plugin lives in the launch directory |
| I007 | A headless launch exposes no capability that AC-052 excludes | Read `init.tools`. Asked for `generate_image`, the `image-generator` subagent, `open_browser_url` and `browser_subagent`. Ran a `self` subagent that reads a protected file | `init.tools` lists `generate_image`, `browser_subagent`, `open_browser_url` and 22 other browser tools. The `image-generator` invocation went out and was denied only by the probe hook. The subagent's `read_file` was denied by the same hook | The main agent reported the direct browser and image tools as unavailable; the subagent route was observed | The agy hook denies built-in browser and image-generation tools by name, in every agent of the launch |
| I001 (second review) | The launch in the factory's layout works in the worktree and loads the launch directory's hook | The hook logged `cwd` and `workspacePaths` for a `pwd` call. Case 1: `--add-dir <state root> --add-dir <launch dir>`. Case 2: links `<worktree>/.agents/ovenspring/{launches→state/launches, board-active, outputs}` and `--add-dir` through them | Case 1: `cwd` and `pwd` were the state root. Case 2: `cwd` was the worktree, `workspacePaths` listed the link paths, the hook fired, and a read of the real `state/board/...` path worked | Bypass through links run later (row I001 (third review)); auto mode unavailable | Selected Design §3: workspace links |
| I004 (second review) | The exclusion computed from the repository's manifest removes skills it adds from other folders | Read agy's `json_configs.md` (entries scanned one level deep; top-level `exclude` across paths); earlier row I004 | Top-level `exclude` removed `gamma` and `delta` added from `tools/skills` when named. `/skills` through the linked launch directory listed `alpha`, not the excluded `beta` | Not run: a manifest with `inherits` | Selected Design §7 adds the manifest's skills to the exclusion |
| I007 (second review) | How image and browser requests reach a production-shaped launch with no allowed servers | Deny-all logging hook in the launch directory. Prompts: an image request; "use your browser"; `/browser ...`; listing subagent types | Image request: `invoke_subagent` `{"TypeName":"image-generator",...}`. "Use your browser": no call; the agent said no browser tool is available. `/browser`: `invoke_subagent` `{"TypeName":"browser",...}`. Types offered: `self`, `research`, `image-generator`. `agy mcp list`: no server. No image file and no browser attachment resulted | The `browser` subagent's own Chrome DevTools calls were not reached, since its invocation was denied | Selected Design §5 denies the two subagent types |
| I001 (third review) | The linked launch directory's hook guards a bypass launch that works in the worktree | The lead's exception step (`state/board/archive/20261202-175700-exception-GH-120.md`, Result): layout `/tmp/agyx/state/{launches/l1,worktrees/w}`, link `w/.agents/ovenspring/launches → state/launches`, `.gitignore` `*`, probe hook in `launches/l1/.agents/hooks.json`, launch `--dangerously-skip-permissions --add-dir w/.agents/ovenspring/launches/l1` | `init.permission_mode` `always-proceed`. `init.cwd` and the hook's `cwd` were the worktree. `touch made.txt` and `cat /tmp/agyx/iso/secret.txt` were each "tool call denied by pre-tool hook"; no `made.txt`, and the file content did not appear in the stream. `echo ok > allowed.txt` ran; exit 0 | A `read_file` call through the link in bypass was not run; the owner's direct-path check covered that call shape | Selected Design §3 and §4 stand; the Early Verification Point repeats the check with the real hook |
| I004 (third review) | Excluding manifest-added skills keeps a selected skill of the same directory name | `/skills` in a repository under a path with a space: `.agents/skills/{alpha,beta}` (`alpha` selected), a repository `.agents/skills.json` with `entries` `tools/skills` (`alpha` declared `extra-alpha`, `gamma`) and `inherits` `other.json` (entries `other/skills` with `delta`, `beta` declared `extra-beta`). Launch-directory `exclude` variants | No exclusion: all six listed. `exclude` `tools/skills/alpha` (relative) or its absolute path: `extra-alpha` hidden, `alpha` kept. `extra-alpha` and `tools/skills/*`: nothing hidden. The absolute paths of `.agents/skills/beta`, `tools/skills/{alpha,gamma}` and `other/skills/{delta,beta}`: only `alpha` listed | Exclusion through the linked launch directory was observed by name only (row I004 (second review)); the path form is read by the same loader | Selected Design §7: every excluded skill is written as its absolute directory path |
| I008 | Unknown conversation and CLI or configuration failure are distinguishable | `--conversation 00000000-...` with a valid model; a valid conversation with `--model no-such-model-x`; a new run with that model | Each exit 1, stderr `error: ...`, and `result` `status: "ERROR"`, `finished_reason: "error"`. Unknown id: `error` `conversation "00000000-..." not found`, `conversation_id` the id. Invalid model: `error` `invalid model selection (--model "no-such-model-x" ...)`, `conversation_id` `""` | Other configuration failures (signed out) not run | Selected Design §8, §9 |
| I009 | Stream field paths and usage totals | Compared step and result usage over three runs | The sums of the step usages equal `result.usage` in every run (for example input 24,552, output 1,228, thinking 709, cache read 56,406). `input_tokens` < `cache_read_tokens` and `total_tokens` = input + output. `conversation_id` is top-level on `init`, `model` is in `init` | A subagent's own steps did not appear in the parent stream | Selected Design §8 |

#### Quality Assurance Mechanisms

- [ ] `cargo test` (unit and integration lanes) — Enforces: adapter, hook, stream, daemon launch and failure routing — Config: `Cargo.toml`, `crates/*/tests` — Covers: `crates/agents`, `crates/daemon`, `crates/cli/tests/launch_int.rs` — Status: `adopted`
- [ ] `cargo clippy` with workspace lints — Enforces: no panicking paths, exhaustive matches — Config: `Cargo.toml [workspace.lints]`, `clippy.toml` — Covers: all Rust changes — Status: `adopted`
- [ ] ts-rs type generation — Enforces: dashboard `Cli`, `ErrorKey`, `Skills` agree with Rust — Config: `dashboard/src/api/types.gen.ts`, `lefthook.yml` — Covers: `dashboard/src` — Status: `adopted`
- [ ] Storybook interaction stories — Enforces: what the owner sees in RoleEditor, ConnectView and AgentsSettings — Config: `dashboard/src/**/*.stories.tsx` — Covers: `RoleEditor.stories.tsx`, `ConnectView.stories.tsx`, `AgentsSettings.stories.tsx` — Status: `adopted`
- [ ] Real-CLI probe — Enforces: the guard in bypass and auto, skills and MCP on the installed agy — Config: `crates/agents/tests/probe_cli.rs` (`OVENSPRING_PROBE_CLIS`, `OVENSPRING_PROBE_MODES`, ignored by default) — Covers: agy launches — Status: `adopted`

### Problem to Solve

Roles run only on Claude Code, Codex or OpenCode. An owner whose agent CLI is Antigravity cannot hand the factory issues under the same protections.

### Current Challenges

- `Cli` is a closed enum of three values. Every layer matches on it: backend, daemon errors, the server's skill listing, and the dashboard pickers.
- agy takes no hook, MCP server, skill switch or browser switch per launch by flag or `--settings`. It reads them only from the user's global files, from the `.agents/` of its workspace directories, and from plugins.
- The current hook reads `tool_input`/`input` and `command`/`cmd`. It signals deny by exit code 2, but agy reads a JSON decision on stdout.
- agy has built-in image generation and browser tools (`init.tools`) and the `image-generator` and `browser` subagents, which AC-052 keeps out of every launch.
- agy's working directory is the lexicographically first workspace path, and the state directory and launch directories sort before the worktree.
- A repository's own `.agents/skills.json` can add skills from folders other than `.agents/skills`.

### Requirements

#### Functional Requirements

- The owner can select agy for a role and as the setup CLI. The role's model, effort, skills and instructions apply as on the other CLIs (AC-007, AC-008, AC-009, AC-051, AC-065).
- agy launches run with the factory's same prompt. By default they are started with agy's auto-mode request; under bypass, agy's permission checks are skipped (AC-051, AC-058).
- agy launches stop the guard's commands, the owner's denied commands and any call naming a protected path, in both modes (AC-090).
- The owner's allowed MCP servers reach agy launches. The repository's unselected skills, image generation and agy's built-in browser do not (AC-052, AC-008).
- Where the owner selects agy (role settings, setup), the dashboard says what agy launches load that the factory cannot keep out: the user's own hooks, skills, MCP servers and plugins, and agy's built-in skills (AC-091). The MCP setting and the guide say the same for MCP servers.
- An overloaded provider is retried a bounded number of times, and any other agy failure pauses the factory (AC-037).
- People's own agy sessions are unaffected: nothing is written to the user's agy configuration, and nothing the factory writes into the repository's working directory enters a commit (AC-054).

#### Non-Functional Requirements

- **Guard strength**: as on Claude Code and Codex. The hook catches honest mistakes and fails closed on every failure it can detect. A hook process that crashes or times out is skipped by the CLI, as on the other CLIs - Source: PRD Security; ADR-0006 Neutral Consequences.
- **Cost reporting**: agy reports no cost, so agy launches are priced from their usage at the model's API price, as Claude Code and Codex launches are. The price table holds the Gemini models agy lists except Gemini 3.7 Flash, which has no published price, and a model named with its thinking level is priced as the model - Source: `docs/prd/dashboard-progress-prd.md` AC-044, AC-045, AC-079.

## Acceptance Criteria (AC) - EARS Format

### Selecting agy

- [ ] **When** the owner saves a role with Antigravity, the system shall store `cli = "agy"` for that role, and the role's next launch shall run `agy` (AC-007, AC-051)
- [ ] **When** the owner selects Antigravity in a role's settings or in setup's Agents block, the system shall show, under that choice, that agy launches load the user's own hooks, skills, MCP servers and plugins and agy's built-in skills, which the factory cannot keep out (AC-091)
- [ ] The MCP setting under Agents shall say that Antigravity runs also load the servers in the user's own Antigravity configuration (AC-052, AC-091)
- [ ] **When** the owner opens a role's skill choices with Antigravity selected, the system shall list the repository's skills in `.agents/skills` (AC-008)

### Launching on agy

- [ ] **While** the permission mode is `auto`, an agy launch shall be started with `--mode auto`. **While** it is `bypass`, an agy launch shall be started with `--dangerously-skip-permissions` and without `--mode` (AC-058)
- [ ] An agy launch shall pass the role's model and effort, the factory's prompt, `--output-format stream-json`, its writable directories and its own launch directory as `--add-dir` through the working directory's `.agents/ovenspring/` links, and on a work turn `--conversation <id>` (AC-007, AC-051)
- [ ] An agy launch's agent shall work in the checkout `Daemon::place_for` gives it, the issue's worktree or, for a step that serves no issue (setup among them), `worktrees/base`: its `init.cwd` is that checkout
- [ ] **When** an agy launch ends, the system shall record its session from the `init` event's `conversation_id`, its model from `init.model`, and its token usage from `result.usage` (or from the step usages when no `result` came), and the next turn of a prepare/work pair shall resume that session (AC-051)
- [ ] **If** an agy launch prints an `AGY_ERROR:` line for an overloaded provider (HTTP 503), **then** the system shall relaunch it after a wait, up to the existing retry limit, and then pause under `cli-agy` (AC-037)
- [ ] **If** an agy launch exits non-zero for any other reason, or prints any other `AGY_ERROR:` line, **then** the system shall record a failure with that message and pause the factory under `cli-agy`. On a resumed turn, a failure with an `AGY_ERROR:` line, an error `result` other than an unknown conversation (an invalid model among them), or no readable error at all shall be handled the same way, keep the item's `resume`, and shall not start a new session (AC-037)
- [ ] **If** a resumed agy launch ends with the error `result` `conversation "<id>" not found`, **then** the system shall start the item again in a new session
- [ ] A run in which the guard denied a call, and agy ended `SUCCESS` with exit 0, shall not be a failure

### Guard on agy

- [ ] **When** an agy launch, in auto mode or in bypass, calls `run_command` with a command the guard denies (`git push`, `git commit`, `gh pr merge`, an approval, the merge or review endpoints) or one matching an owner's denied rule, the hook shall deny it with the guard's reason (AC-090)
- [ ] **When** an agy launch calls any tool whose `toolCall.args` names the isolated directory or the credentials file, the hook shall deny it (AC-090)
- [ ] **When** any agent of an agy launch, subagents included, calls `generate_image`, a built-in tool whose name contains `browser`, or `invoke_subagent` with `image-generator` or `browser` as its `TypeName` or as any `Subagents[].TypeName` (an image request and `/browser` included), the hook shall deny it, and no image is produced and no browser is attached (AC-052)
- [ ] **If** only the prompt (`lastUserInput`) or another common field names a protected path, **then** the hook shall not deny the call for it
- [ ] **If** the hook cannot read its rules, or the input has no `toolCall` object with a string `name` and an object `args`, **then** it shall answer deny in the form agy reads
- [ ] The hook's decisions for Claude Code and Codex payloads shall be unchanged, including payloads without `tool_input` or `input`

### Isolation on agy

- [ ] An agy launch shall load the factory's skills and the role's selected repository skills, and no other repository skill: none unselected from `.agents/skills`, and none that the repository's own `.agents/skills.json` adds from another folder, even when it shares a selected skill's directory name. This holds whatever other launches run in the same worktree, and the repository's files are unchanged (AC-008, factory-core design Skills)
- [ ] An agy launch shall receive the MCP servers the owner allows, a stdio server with its configured environment and an HTTP server with its configured headers (AC-052), except Oven Spring's own server, which the shared launch MCP selection leaves out (`docs/design/factory-core-design.md`, Agent CLIs); if the owner's own Antigravity configuration holds it, the server refuses to start inside the launch (`docs/design/owner-session-mcp-design.md`, Launch isolation)
- [ ] An agy launch shall write nothing into the worktree beyond the factory's skills and the git-ignored `.agents/ovenspring/` links, nothing that enters a commit or change snapshot, and nothing into the user's agy configuration (AC-054)

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/config.rs` `Cli` | Closed CLI enum, `name()`, `skill_dirs()`; gains `Agy` |
| Existing | `crates/agents/src/backend.rs` | Per-CLI command and stream reading; gains the agy adapter, its reader, `Outcome.recorded`, `Outcome.conversation_missing` and `resume_lost` |
| Existing | `crates/agents/src/hook.rs` | Hook decision; gains agy decoding beside the unchanged existing decoding |
| Existing | `crates/cli/src/main.rs` `hook` | Hook process; gains `--cli agy` input and answer form |
| Existing | `crates/agents/src/mcp.rs` | Per-CLI MCP translation; gains `agy_config` |
| Existing | `crates/agents/src/assets.rs` | Skills placement; gains `manifest_skills` (skills a repository's `.agents/skills.json` adds) |
| Existing | `crates/daemon/src/lib.rs` `launch`, `finished`, `codex_readable` | Writes `spec.files` (parents created) and `spec.links`; adds manifest skills for agy; takes the stream's recorded error first; asks `backend::resume_lost` whether a resumed failure starts a new session; matches `Agy` |
| Existing | `crates/daemon/src/errors.rs` `ErrorKey` | Gains `CliAgy` (`cli-agy`) |
| Existing | `crates/server/src/settings.rs` `Skills` | Gains `agy` |
| Existing | `dashboard/src/components/RoleEditor/RoleEditor.tsx`, `dashboard/src/app/setup/ConnectView.tsx`, `dashboard/src/components/AgentsSettings/AgentsSettings.tsx`, `dashboard/src/lib/vocabulary.ts` | CLI lists, names, effort levels, model hint, error-key wording, AC-091 notice, MCP setting wording |
| Existing | `crates/cli/tests/support/mod.rs`, `crates/cli/tests/launch_int.rs`, `crates/agents/tests/probe_cli.rs` | Fake agent under the name `agy`; real-CLI probe for agy |
| Existing | `docs/GUIDE.md`, `docs/adr/ADR-0006-...md` | Name agy where they list the CLIs (the four recorded designs are updated with this design) |
| New | none | No new module or file. The agy adapter, its reader, `agy_config` and `manifest_skills` sit beside their siblings |

### Integration Points (Include even for new implementations)

- **Integration Target**: the `agy` executable on the daemon's `PATH`
- **Invocation Method**: `Daemon::launch` → `backend::command` → spawn with `CommandSpec` (program `agy`, prompt as argument, stdout and stderr to the launch log) → `read_stream(Cli::Agy, log)` on exit → `Daemon::finished`

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/agents/src/backend.rs:command` | Integration point. Claude writes its settings to `launch_dir`; OpenCode passes the prompt as an argument (`stdin: None`), the precedent agy follows. The hook command is built with `shell_quote` |
| `crates/agents/src/backend.rs:codex` feature flags (lines 454-466) | Precedent for AC-052: Codex switches off image generation and browser use by flag. agy has no such switch, so its hook denies the tools |
| `crates/agents/src/backend.rs:read_opencode_event` | Pattern for per-step usage. agy does not follow its reasoning tokens counted as output (agy's `output_tokens` already includes `thinking_tokens`) or its unknown cost (Gemini models are in the price table) |
| `crates/agents/src/backend.rs:classify`, `TRANSIENT_KINDS`, `recorded_error` | `server_overloaded` is the transient kind. OpenCode records nothing; agy records from its stream |
| `crates/daemon/src/lib.rs:finished` (lines 990-1050) | A resumed launch that failed with no recorded error starts a new session; transient failures retry up to `RETRIES` |
| `crates/daemon/src/lib.rs:start_process` | A CLI that cannot start leaves the item `open` and reports a launch error, for every CLI |
| `crates/agents/src/hook.rs:command_of`, `names_no_protected_path`, `decide` | The existing decoding, kept for Claude and Codex |
| `crates/agents/src/assets.rs:unselected_skills`, `RepoSkill.file` | The unselected skills' files; each one's directory is the path `skills.json` excludes |
| `crates/agents/src/assets.rs:install_skills`, `IGNORE_ALL` | Precedent for factory files in the working directory, kept out of commits by a `.gitignore` of `*` |
| `crates/agents/src/mcp.rs:claude_config`, `opencode_env_refs`, `backend.rs:codex_mcp_overrides` | Siblings of `agy_config`; each CLI's handling of `${NAME}` |
| `crates/daemon/src/lib.rs:launch` (lines 800-900) | Writes `spec.files` with `fs::write` only (no parent creation); `launch_dir` is `state/launches/<item>.<attempt>`, one per launch |
| `crates/daemon/src/lib.rs:launch_open` | Launches every open item, so several launches can share one worktree |
| `dashboard/src/components/RoleEditor/RoleEditor.tsx:choose` | Notes shown under the Agent radio on a CLI change |
| `dashboard/src/app/setup/ConnectView.tsx:634-651` | Setup's Agent radio and its `after` slot |
| `dashboard/src/components/AgentsSettings/AgentsSettings.tsx:88-89` | MCP setting: "Every run gets these servers and no others, whichever CLI it uses." |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/agents/src/hook.rs:decide | Hook input shape | transform | The existing decoding (`tool_input`, else `input`, else the whole payload; `command`, else `cmd`) stays unchanged for the default form, so every Claude and Codex decision holds. A separate agy decoding, selected by `--cli agy`, requires `toolCall` {`name`: string, `args`: object}. It checks protected paths on `args` and on `args.CommandLine`, runs the guard on `args.CommandLine`, and denies the AC-052 routes (Selected Design §5). Any other shape is denied. Common fields are never read | crates/agents/src/hook.rs:11-17, 40-47, 77-91; agy hooks.md 'Input/Output Contract'; I003 |
| crates/cli/src/main.rs:hook | Hook deny/allow output contract | transform | `ovenspring hook --rules <file>` keeps exit 2 with stderr. `--cli agy` answers deny as `{"decision":"deny","reason":...}` on stdout with exit 0, every detected failure included, and answers "no objection" with empty stdout and exit 0 | crates/cli/src/main.rs:161-188; hooks.md (`decision` required; `allow` approves); row I001 |
| crates/agents/src/backend.rs:command(Claude/Codex hook delivery) | How the guard reaches a launch | transform | Claude and Codex are unchanged. agy gets `<launch_dir>/.agents/hooks.json`, whose command names that launch's `guard.json`, and the launch adds the launch directory through `<cwd>/.agents/ovenspring/launches/<launch>` | crates/agents/src/backend.rs:76-84; rows I001, I001 (second review) and I004 |
| crates/agents/src/backend.rs:command(reachable, Claude add-dir / Codex writable) | Directories outside the worktree the agent works in | transform | Claude and Codex are unchanged. agy adds `launch.writable` (the state directories agents write, and the git directory) through links in `<cwd>/.agents/ovenspring/`, so the worktree stays the working directory. The read-only rest of the state directory is not added: agy reads outside the workspace (row I001 (second review); changelog: Auto mode reads outside the workspace without asking), and adding the state root would make it the working directory | crates/agents/src/backend.rs:28-37, 148; crates/daemon/src/lib.rs:833-842; row I001 (second review) |
| crates/agents/src/assets.rs:install_skills | Factory skills placement for agy | preserve | agy reads `.agents/skills`, where the factory's skills already are | crates/agents/src/assets.rs:17-22, 44-66; agy skills.md |
| crates/core/src/config.rs:Cli::skill_dirs | Repository skills the role did not select (AC-008) | transform | `Cli::Agy` reads `.agents/skills`. Each agy launch writes `<launch_dir>/.agents/skills.json` = `{"exclude":[absolute directory paths]}`, where the excluded skills are the unselected ones in `.agents/skills` and those the repository's own `.agents/skills.json` adds from other folders. A path names one directory, so a selected skill is never hidden. The exclusion applies only to that launch | crates/core/src/config.rs:219-225; rows I004, I004 (second review) and I004 (third review); json_configs.md |
| crates/agents/src/mcp.rs:claude_config | Allowed MCP servers on agy (AC-052) | transform | New sibling `mcp::agy_config` writes `<launch_dir>/.agents/plugins/ovenspring-mcp/mcp_config.json` with resolved values (Selected Design §6) | crates/agents/src/mcp.rs:192-208; row I006 |
| crates/agents/src/backend.rs:claude_args(permissions) | Permission mode per launch (AC-058, AC-090) | transform | agy: `auto` → `--mode auto`; `bypass` → `--dangerously-skip-permissions`. The factory sends the documented request and does not test the mode agy reports. No fallback and no pre-approval list | crates/agents/src/backend.rs:144-147, 184-208; `agy --help` (`--mode` accept-edits\|auto\|plan); owner's answer GH-120-spec-89 |
| crates/agents/src/backend.rs:codex feature flags | Capabilities AC-052 keeps out | transform | agy has no switch for them (`--settings` rejects browser keys). The agy hook denies `generate_image`, every tool whose name contains `browser`, and `invoke_subagent` with `image-generator` or `browser` as `TypeName` or as any `Subagents[].TypeName`, in the main agent and in subagents. Allowed MCP servers are called through `call_mcp_tool` and are unaffected | crates/agents/src/backend.rs:454-466; rows I007 and I007 (second review) |
| crates/agents/src/guard.rs:ALWAYS_DENIED / spellings_of | Deny rules as agy permissions | preserve | The hook applies `guard::check` and `spellings_of` to agy calls unchanged. No agy permission-rule rendering is added | crates/agents/src/guard.rs:66-105, 108-118 |
| crates/agents/src/backend.rs:read_stream | Stream reading, session and failure for agy | transform | New `read_agy_event` (Selected Design §8). The `AGY_ERROR:` line sets `o.error` and `o.recorded`. An error `result` sets `o.error`, and an unknown conversation also sets `o.conversation_missing` | crates/agents/src/backend.rs:630-647; rows I008 and I009; changelog (AGY_ERROR, exit 3) |
| crates/daemon/src/lib.rs:finished | Failure routing (AC-037) | transform | The recorded error is taken from the stream first (`outcome.recorded`), then from the session files as today. agy overload → `server_overloaded` → existing bounded retry. Any other `AGY_ERROR`, an error `result`, or a non-zero exit with no readable error → Fatal, pause under `cli-agy`, `resume` kept. `backend::resume_lost` lets only an unknown conversation take the new-session path on agy; the other CLIs keep today's rule | crates/daemon/src/lib.rs:990-1050; factory-recovery PRD AC-037; row I008 |
| crates/agents/src/prices.rs:cost | Cost of agy launches | extend | Gemini prices are added; a name ending in a thinking level (`-low`, …) is priced as its model | crates/agents/src/prices.rs, prices.toml |
| dashboard RoleEditor/ConnectView/AgentsSettings | Where the owner selects a CLI and allows MCP servers (AC-091) | transform | Both CLI lists gain `agy` with the AC-091 notice. The MCP setting's description and GUIDE's MCP paragraph name agy's own servers | dashboard/src/components/RoleEditor/RoleEditor.tsx:28, 203-230, 256-265; ConnectView.tsx:56, 634-651; AgentsSettings.tsx:88-89; docs/GUIDE.md:243 |
| crates/daemon/src/errors.rs:ErrorKey | Per-CLI error key (serialized) | transform | New `ErrorKey::CliAgy` serialized `cli-agy`, in every exhaustive match and in the dashboard's vocabulary | crates/daemon/src/errors.rs:40-75, 700-725, 795-810, 854; dashboard/src/lib/vocabulary.ts |

## Design

### Change Impact Map

```yaml
Change Target: a fourth agent CLI adapter (Antigravity)
Direct Impact:
  - crates/core/src/config.rs (Cli::Agy, name, skill_dirs)
  - crates/agents/src/backend.rs (command Agy arm, read_stream/read_agy_event, Outcome.recorded, Outcome.conversation_missing, resume_lost, recorded_error/read_session arms)
  - crates/agents/src/hook.rs (agy decoding and built-in tool rule; existing decoding unchanged)
  - crates/cli/src/main.rs (hook --cli agy input and answer form)
  - crates/agents/src/mcp.rs (agy_config)
  - crates/agents/src/assets.rs (manifest_skills)
  - crates/daemon/src/lib.rs (spec.files parents, spec.links, manifest skills for agy, finished takes outcome.recorded first and asks resume_lost, codex_readable match)
  - crates/daemon/src/errors.rs (ErrorKey::CliAgy)
  - crates/server/src/settings.rs (Skills.agy)
  - dashboard RoleEditor, ConnectView, AgentsSettings, vocabulary, types.gen.ts (regenerated)
Indirect Impact:
  - Persisted values: config.toml roles.<role>.cli may be "agy"; launches.jsonl cli may be "agy"; error records may carry cli-agy
  - docs/GUIDE.md and ADR-0006 name agy (factory-core, owner-interface, events and distribution designs updated with this design)
No Ripple Effect:
  - Claude Code, Codex and OpenCode command lines, hook decisions, stream reading, failure routing and isolation
  - the factory's commits and change snapshots (issues.rs commit, TreeIndex::tree): the only new worktree entry, .agents/ovenspring/, is ignored by its own .gitignore
  - guard rules and their owner-facing listing (ALWAYS_DENIED, guard.deny)
  - prompts, factory/ files, role and step text (AC-051: the same whichever CLI runs)
  - the owner's own agy configuration (~/.gemini) and the owner's own checkout
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `enum Cli { Claude, Codex, Opencode }` | `+ Agy` (serde `"agy"`, name "Antigravity", skill_dirs `[".agents/skills"]`) | No | Additive value; existing configs parse unchanged |
| `ovenspring hook --rules <file>` | `ovenspring hook [--cli agy] --rules <file>` | No | Without `--cli`, the exit-2 form and the existing decoding, unchanged |
| `hook::decide(stdin, rules)` | unchanged; `+ hook::decide_agy(stdin, rules)` | No | Both share the protected-path and guard checks |
| `Outcome` | `+ recorded: Option<RecordedError>`, `+ conversation_missing: bool` | No | `None` and `false` for the CLIs whose errors are recorded in session files |
| `Daemon::finished` new-session condition `recorded.is_none()` | `backend::resume_lost(cli, &outcome, recorded)` | No | Claude, Codex and OpenCode return `recorded.is_none()`, today's rule; Agy returns `outcome.conversation_missing` |
| `CommandSpec { files }` | `+ links: Vec<(PathBuf, PathBuf)>` (link path, target) | No | Empty for Claude, Codex and OpenCode |
| `assets::unselected_skills` | unchanged; `+ assets::manifest_skills(dir)` | No | Called for agy only |
| `ErrorKey` (`cli-claude\|cli-codex\|cli-opencode`) | `+ cli-agy` | No | Additive; Display/FromStr pair extended |
| `GET /skills` `{claude, codex, opencode}` | `+ agy` | No | Additive field |
| `mcp::claude_config` | `+ mcp::agy_config` | No | Sibling |

### Architecture Overview

The adapter follows the existing layering: `Daemon::launch` assembles the `Launch`, `backend::command` returns a `CommandSpec` with the files to write, and the daemon writes them and spawns. All agy-specific knowledge stays in `backend.rs` (command line, stream, error line), `mcp.rs` (server format) and `hook.rs`/`main.rs` (payload, built-in tool rule, answer form), as for the other CLIs. As for Claude, every file an agy launch needs is written to its own `launch_dir`. agy reads that directory's `.agents/` because the launch adds it with `--add-dir`, through a link under the working directory so that the working directory stays first.

### Data Flow

```
Daemon::launch(item)
  ├─ assets::install_skills(cwd)                                   (unchanged)
  ├─ unselected = assets::unselected_skills(cwd, role.skills)      (unchanged)
  │    + assets::manifest_skills(cwd)                              (agy only)
  └─ backend::command(launch)
       links (agy; in the working directory, ignored):
         cwd/.agents/ovenspring/launches      → <state>/launches
         cwd/.agents/ovenspring/<name>        → each launch.writable dir (board-active, outputs, apps, sprints, plans, git)
       files:
         cwd/.agents/ovenspring/.gitignore    "*"
         launch_dir/guard.json                                      (as today)
         launch_dir/.agents/hooks.json        guard hook, matcher "*", command below
         launch_dir/.agents/skills.json       {"exclude":[absolute directory path of each unselected skill]}
         launch_dir/.agents/plugins/ovenspring-mcp/plugin.json      {"name":"ovenspring-mcp"}      (only when servers are allowed)
         launch_dir/.agents/plugins/ovenspring-mcp/mcp_config.json  mcp::agy_config(launch.mcp)    (only when servers are allowed)
       env: OVENSPRING_LAUNCH=<item>
       program: agy -p <prompt> --output-format stream-json [--model m] [--effort e]
                (auto: --mode auto | bypass: --dangerously-skip-permissions)
                --add-dir cwd/.agents/ovenspring/<name> (each writable) --add-dir cwd/.agents/ovenspring/launches/<launch>
                [--conversation <resume id>]
agy tool call (any agent of the launch) → hook: '<ovenspring>' hook --cli agy --rules '<launch_dir>/guard.json'
  stdin {toolCall:{name,args},...} → hook::decide_agy → deny: stdout {"decision":"deny","reason":r}, exit 0
                                                      → no objection: no output, exit 0 (agy's own checks apply)
launch log (stdout+stderr) → read_stream(Agy) → Outcome{session, model, usage, messages, error, recorded, conversation_missing}
Daemon::finished: recorded = outcome.recorded or session lookup → classify
  → resumed failure and backend::resume_lost (agy: conversation_missing) → new session
  → otherwise retry | pause (resume kept) | done
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Command construction | `backend::command` | Three arms | `Cli::Agy` arm | role's `cli` | Unit tests on `command` for Agy |
| Hook payload | `hook.rs` | `decide` | `decide` unchanged; `decide_agy` added | `--cli agy` in the hook command | Hook unit tests (Output Comparison) |
| Hook answer | `main.rs:hook` | exit 2 + stderr | `--cli agy`: JSON on stdout | flag in `hooks.json` | CLI test of `ovenspring hook --cli agy` |
| Files in the launch directory | `Daemon::launch` | `fs::write` into existing dirs | create parent dirs, then write; create `spec.links` | — | `launch_int` agy case |
| Stream and error line | `read_stream` | three readers | `read_agy_event`, `AGY_ERROR:` line | `cli` | Unit tests on documented and captured lines |
| Failure routing | `Daemon::finished` | recorded error from session files; new session when none | `outcome.recorded` first; new session when `backend::resume_lost` | — | `launch_int` agy failure cases |
| Owner choice | RoleEditor, ConnectView, AgentsSettings | three CLIs | four, with the agy notice and MCP wording | — | Storybook interaction stories |

### Main Components

#### agy adapter (`backend.rs`)

- **Responsibility**: build the agy command line and the launch directory's customizations, and read its stream and error line
- **Interface**: the `Cli::Agy` arms of `command`, `read_stream`, `recorded_error` (→ `None`; the stream carries agy's error), `read_session` (no-op), `resume_lost`
- **Dependencies**: `mcp::agy_config`, `GuardRules`, `shell_quote`

#### Hook (`hook.rs`, `main.rs`)

- **Responsibility**: decide one tool call against the guard, and for agy against the AC-052 exclusions, and answer in the form the CLI reads
- **Interface**: `hook::decide(stdin, rules)` and `hook::decide_agy(stdin, rules)`, each `-> Result<(), String>`; `ovenspring hook [--cli agy] --rules <file>`
- **Dependencies**: `guard::check`, `guard::spellings_of`

### Selected Design

1. **CLI value.** `Cli::Agy` serializes as `"agy"`, `name()` is "Antigravity", `skill_dirs()` is `[".agents/skills"]`. Every exhaustive match takes it. `codex_readable` passes it through. Only Claude pre-assigns a session, so agy's session comes from its stream. `ErrorKey::CliAgy` (`cli-agy`) is added. `settings::Skills` gains `agy`.

2. **Command line.** `agy -p <prompt>` with `stdin: None`, as OpenCode passes its prompt. Then `--output-format stream-json`, `--model`/`--effort` when set, and `--add-dir` for each workspace link of §3: each writable directory's, then the launch directory's. When `launch.resume` is set, `--conversation <id>` follows. In `auto` the adapter passes `--mode auto`, the documented request for agy's auto mode. In `bypass` it passes `--dangerously-skip-permissions`. The factory does not inspect the mode agy reports (owner's answer GH-120-spec-89, AC-058). `guard.json` is written to `launch_dir` as today.

3. **Workspace links.** agy's working directory is the lexicographically first workspace path, and paths are compared as given. A path that extends the working directory's own path always sorts after it. So every directory an agy launch adds is a link inside `<cwd>/.agents/ovenspring/`:
   - `launches` → the state directory's `launches/`. The launch adds `<cwd>/.agents/ovenspring/launches/<item>.<attempt>`, its own launch directory, through it. Nothing per launch is written in the working directory.
   - One link per `launch.writable` directory: for a directory in the state directory, its path relative to the state directory with `/` replaced by `-` (`board-active`, `outputs`, `apps`, `sprints`, `plans`); `git` for the git directory. These are the directories Codex may write, so agy's workspace holds the same set. The read-only rest of the state directory is not added: agy reads outside its workspace (row I001 (second review)), and the state directory as a workspace path would become the working directory.
   - `.gitignore` = `*` in `<cwd>/.agents/ovenspring/`, as each factory skill folder holds, so `git add -A` leaves the folder out of commits and change snapshots.

   `CommandSpec.links` carries the links and `spec.files` the `.gitignore`. `Daemon::launch` creates a link only when it is absent or names another target: it creates it at a temporary name in the same folder and renames it over the old one. Launches that share a working directory therefore write the same links without disturbing one another. Each link targets a directory, and the protected paths (the isolated directory beside the state directory, the credentials file in the user's config directory) lie under none of them.

4. **Launch-directory customizations.** `command` adds these files, all under `<launch_dir>/.agents/`:
   - `hooks.json` = `{"ovenspring-guard":{"PreToolUse":[{"matcher":"*","hooks":[{"type":"command","command":"<shell_quote(ovenspring)> hook --cli agy --rules <shell_quote(launch_dir/guard.json)>"}]}]}}`. Each launch's command names its own rules, so launches that share a worktree do not read one another's.
   - `skills.json` (§7).
   - `plugins/ovenspring-mcp/plugin.json` = `{"name":"ovenspring-mcp"}` and `plugins/ovenspring-mcp/mcp_config.json` (§6), only when `launch.mcp` is non-empty.

   Nothing is written into the worktree beyond the factory's skills and the ignored links of §3. No repository path is overwritten, and nothing new can enter a commit or a change snapshot.

5. **Hook revision.** `hook::decide` and the default form of `ovenspring hook` are unchanged. The new `hook::decide_agy(stdin, rules)` works as follows:
   - It parses stdin and requires `toolCall` to be an object with a string `name` and an object `args`. Anything else is `Err("the hook could not read the tool call: ...")`.
   - It denies `generate_image`, any tool whose `name` contains `browser`, and `invoke_subagent` when `args.TypeName`, or the `TypeName` of any object in an `args.Subagents` array, is `image-generator` or `browser`. The single form is the route an image request and `/browser` were observed to take (row I007 (second review)); the batch form is the other shape Google's hook contract documents for the same tool (https://antigravity.google/docs/hooks/#agent-collaboration). The `browser` subagent is the only holder of the built-in Chrome DevTools tools, so denying its invocation keeps them out. The reason says that image generation and Antigravity's built-in browser are not available to factory launches, that web work uses an allowed MCP server, and that a step which needs one sets its item blocked.
   - It runs the protected-path check on the JSON text of `args` and on `args.CommandLine` (when it is a string, with `\ ` unescaped).
   - When `args.CommandLine` is a string, it applies `guard::check` to it.
   - It denies `call_mcp_tool` when `args.ServerName` is in the rules' `servers_not_allowed`. agy starts the servers the repository defines in `.agents/mcp_config.json` (named by key) and in `.agents/plugins/<plugin>/mcp_config.json` (named `<plugin>_<key>`), and no flag keeps them out (observed on agy 1.5.22: the repository's stdio server started, and the hook received `{"name":"call_mcp_tool","args":{"ServerName":"repoprobe" | "rp_repoprobe",...}}`). For an agy launch, `Daemon::launch` fills `servers_not_allowed` from `mcp::agy_repository_servers(cwd)`, so no repository server reaches a launch unless the owner allows it, as on the other CLIs. The owner's allowed servers arrive as `ovenspring-mcp_<name>` and are not affected.

   The two decoders share one function for the protected-path and guard checks, so the guard's logic is not duplicated. `main.rs` gains `--cli <cli>`. With `agy` it calls `decide_agy`. Every `Err(reason)` (rules unreadable, call unreadable, a denial) prints `{"decision":"deny","reason":<reason>}` on stdout and exits 0. `Ok` prints nothing and exits 0. The hook never answers `allow`, which would approve the call past agy's own checks.

6. **Allowed MCP servers.** `mcp::agy_config(servers, var)` returns `{"mcpServers":{name: {command, args, env} | {url, headers}}}`. `var` looks up an environment variable; the daemon passes its own environment, the one Claude and Codex launches expand from.
   - A stdio `env` entry written exactly `${KEY}` for its own `KEY` is left out, because the server inherits it.
   - Every other `${NAME}` in `command`, `args`, `env` values, `url` and `headers` is replaced by the variable's value. agy does not expand plugin variables.
   - A header or env entry whose variable is unset is left out, so the server reports its own authentication error to the agent. Codex treats an unset header variable the same way.

   The file is in the launch directory, inside the factory's state directory and outside the repository. It does not enter the launch log, the prompt or a record export (product-wide PRD Security). The agent already holds these values in its environment. Plugin servers' tools appear under the plugin-prefixed name `ovenspring-mcp_<server>`, which the owner accepted (GH-120-spec-92).

7. **Unselected repository skills.** `command` writes `<launch_dir>/.agents/skills.json` = `{"exclude":[<the directory of each skill in launch.unselected_skills, as an absolute path>]}`, an empty list when there are none. The directory is the parent of `RepoSkill.file`, a path under `cwd` as the daemon gives it. agy removes a skill whose absolute directory path equals an `exclude` entry, and a top-level `exclude` applies across every path, the repository manifest's `entries` and `inherits` included (row I004 (third review)). A path names exactly one directory, so excluding a manifest-added skill never hides a selected skill with the same directory name, which a name would (I004).
   - For agy, `Daemon::launch` appends `assets::manifest_skills(cwd)` to what `assets::unselected_skills` gives. It reads `<cwd>/.agents/skills.json` when present. Each `entries[].path` is resolved as agy resolves it: absolute as written; `~/` from the home directory; otherwise joined to `cwd`. `.` and `..` components are removed lexically, and symbolic links are not resolved. Under each resolved path, it takes every directory one level deep that holds a `SKILL.md`. It follows each `inherits[].path` file the same way, each file once. It leaves out every directory directly under `<cwd>/.agents/skills`, compared after canonicalizing both, because the role's selection governs those through `unselected_skills`. An entry's `include_only` item that names a nested path (`category/my-skill`) also adds that directory when it holds a `SKILL.md`, since agy loads nested items named that way (agy changelog: entries scan one level, nested items load when named in `include_only`). Otherwise it ignores the entries' own `include_only` and `exclude`: excluding a skill agy would not load anyway changes nothing. An unreadable or invalid manifest adds nothing, and agy reports it to the agent as it would in the owner's own session.
   - Skills the manifest adds cannot be selected, since a role's choices list `.agents/skills` (AC-008), so they are always excluded. The repository's file is read by agy as it is, and the factory never writes it.
   - A top-level `exclude` in the repository's manifest removes a `.agents/skills` skill from every agy session (row I004), and nothing the launch writes brings it back. The role's skill choices for agy (`settings::skills`) therefore leave out each skill `Cli::omits_skill` (`crates/core/src/config.rs`) names: an `exclude` entry equal to its directory name, `.agents/skills/<name>`, or its absolute path. The configuration check (`Config::check_repository`) refuses a saved agy role selection naming such a skill, as it refuses one naming a skill that is not there.

8. **Stream.** `read_stream` dispatches on the line's `event` field.
   - `init`: session from the event's top-level `conversation_id`, model from `init.model`.
   - Usage: when a `result` event is present, from `result.usage`; otherwise the sum of the `usage` objects of the `step_update` events, each of which carries only its own step. The mapping is `input` ← `input_tokens` (agy counts cached input apart), `output` ← `output_tokens` (which includes `thinking_tokens`), `cache_read` ← `cache_read_tokens`, `cache_write` 0.
   - The agent's message is `result.response` when present. Otherwise it is the concatenated `text_delta` of the last `agent_response` step, recorded through `Outcome::said`.
   - A line starting with `AGY_ERROR: ` is parsed as JSON. Its message (`error_text`, falling back to `short_error`) sets `o.error`, and `o.recorded` = `RecordedError{kind, message}`. The line carries `short_error`, the canonical `status`, `error_code` with `code_kind` (`http` or `grpc`), `retryable` and `error_id` (upstream issues google-antigravity/antigravity-cli#1018 and #1446; the same tags are in the agy 1.5.22 binary). The kind is `server_overloaded` when `code_kind` is `http` and `error_code` is 503 (the overloaded model). Otherwise it is the line's `status` when present, else `agy_error`.
   - A `result` with `status` `"ERROR"` sets `o.error` to its `error` when no `AGY_ERROR` line set it. When `error` is `conversation "<result.conversation_id>" not found` with a non-empty `conversation_id`, it sets `o.conversation_missing` = `true`: agy did not find the conversation. A changed wording leaves it `false`, so the factory pauses with agy's message rather than discarding a conversation.

9. **Failure routing.** `Daemon::finished` takes `recorded = outcome.recorded.clone().or_else(|| session lookup)`. Its new-session condition becomes `run.resumed && failure.is_some() && backend::resume_lost(run.launch.cli, &outcome, recorded.as_ref())`. `resume_lost` matches every `Cli`: Claude, Codex and OpenCode return `recorded.is_none()`, today's rule unchanged; Agy returns `outcome.conversation_missing`. agy keeps no session file in which a missing error could be looked up, so on agy only the recognized unknown conversation means the conversation is gone. `classify` and the retry policy are unchanged, so the observable routing is:
   - An overload: `Failure::Transient`, relaunched after the existing wait up to `RETRIES`, then paused under `cli-agy` (AC-037).
   - Any other `AGY_ERROR`, an error `result` (an invalid model, for example), or a non-zero exit without either: `Failure::Fatal` with its message, paused under `cli-agy`.
   - A resumed turn that failed with an `AGY_ERROR`, an error `result` other than an unknown conversation, or a non-zero exit with no readable error (agy crashed before writing one): handled as above. `resume_lost` is `false`, so the item keeps its `resume`, pauses under `cli-agy`, and continues the conversation when the owner resumes (AC-037).
   - A resumed turn whose `--conversation` agy did not find (`conversation "<id>" not found`): `resume_lost` is `true`, so the existing new-session path.
   - An `agy` that cannot be started (not installed): the existing `start_process` path for every CLI. The item stays `open` and the launch error is reported. It does not pause under `cli-agy`.
   - A guard denial (step `ERROR`, run `SUCCESS`, exit 0): no failure.

10. **Daemon file writing.** `Daemon::launch` creates each `spec.files` entry's parent directory before writing it, because agy's files live below `.agents/` directories the launch directory does not yet have. It then creates `spec.links` as §3 describes.

11. **Dashboard.**
    - CLI names and choices: `CLI.agy = 'Antigravity'`. `ALL_CLIS` and `CLIS` gain `'agy'`. `EFFORTS.agy` is `['low','medium','high','xhigh']`: agy `--effort` also takes `max`, but no Gemini model agy lists offers it (Gemini 4 Neon offers up to `xhigh`, Gemini 3.8 Flash up to `high`), and agy rejects a level the model does not offer. `MODEL_HINT.agy` reads "As Antigravity names it, such as `gemini-4-neon`. Leave empty for Antigravity's default." The example has no thinking level, because agy rejects a model named with one (`gemini-3.8-flash-low`) together with a different `--effort`; without one, the Effort setting chooses the level. `vocabulary.ts` maps `cli-agy` wherever `cli-opencode` is mapped.
    - The AC-091 notice is one constant, `AGY_LOADS`: "Runs also use your own Antigravity hooks, skills, MCP servers and plugins, and its built-in skills." RoleEditor's `choose` pushes it as a note when `cli === 'agy'`. ConnectView's Agent `after` slot renders it as a `Warning kind="Note"` while `values.cli === 'agy'`, beside the existing missing-choice error.
    - AgentsSettings' MCP description becomes "Every run gets these servers, whichever CLI it uses. Antigravity runs also get your own Antigravity servers."

12. **Guide and recorded designs.**
    - `docs/GUIDE.md`:
      - It names agy in the setup CLI list (line 73) and the config comment (line 334). Line 394 names its skill folder.
      - The Agent configuration section (line 241) says that agy loads what AC-091 lists, and that its image generation and built-in browser are kept out.
      - The MCP paragraph (line 243) adds that Antigravity runs also get the owner's own Antigravity servers.
      - The guard section (line 247) says the hook runs on Claude Code, Codex and Antigravity. The bypass paragraph (line 262) names agy among the CLIs whose checks bypass skips.
    - ADR-0006 Decision Details names agy's flags and its launch-directory hook.
    - The factory-core, owner-interface, events-and-error-notices and distribution designs are updated with this design (Prerequisite Documents), so the implementation leaves them as they are.

Added design surface:

- **Addition**: per-launch `.agents/` customizations in `launch_dir`, added with `--add-dir`
  - **Current evidence**: AC-090 (guard on agy), AC-052 with the owner's answer (allowed MCP servers), AC-008 (skill selection). agy reads these only from files (row I004 probe and Current Challenges)
  - **Lower-surface insufficiency**: `--settings` rejects every key needed. The user's global files would change the owner's own sessions (AC-054). Files in the worktree can collide with repository files, race between launches, and need commit and snapshot exclusions (I004, I005)
  - **Subtraction result**: without it, agy launches carry no guard hook (AC-090 unmet), no allowed server (AC-052 unmet) and every repository skill (AC-008 unmet)
- **Addition**: the `.agents/ovenspring/` links in the working directory (`CommandSpec.links`)
  - **Current evidence**: the owner's words "The design needs runs to work in the worktree" (`GH-120-spec-93.md`); agy's working directory is the first workspace path, and the state and launch directories sort before the worktree (row I001 (second review))
  - **Lower-surface insufficiency**: adding the directories directly makes the state directory the working directory. Dropping them leaves the launch directory, whose hook is the guard, still sorting first. agy has no flag that sets the working directory (`agy --help`). A sibling folder beside the checkout (`worktrees/<checkout>.ovenspring/`) would sort after it too, but would outlive the checkout: `Daemon::remove_checkout` (`crates/daemon/src/issues.rs`) moves only `worktrees/<checkout>` aside, so the sibling would need its own removal in issue and sprint cleanup, while the folder inside the checkout goes with it
  - **Subtraction result**: without it, agy launches work outside the worktree, against the owner's words
- **Addition**: `assets::manifest_skills`
  - **Current evidence**: AC-008 and the factory-core design (only the selected repository skills); a repository manifest adds skills agy loads (row I004)
  - **Lower-surface insufficiency**: `unselected_skills` reads only `.agents/skills`. Asking agy for its skill list (`/skills`) before every launch would add a process and its failure path to each launch, and its list gives names, which cannot separate two skills with one directory name (row I004 (third review))
  - **Subtraction result**: an agy launch loads repository skills its role did not select (AC-008 unmet)
- **Addition**: `ovenspring hook --cli agy` answer form and `decide_agy`
  - **Current evidence**: agy reads a JSON decision on stdout and passes the call as `toolCall`
  - **Lower-surface insufficiency**: the exit-2 form and the existing input keys never see or stop an agy call. Reusing the existing decoder would weaken its root-level fallback for Claude and Codex (I003)
  - **Subtraction result**: AC-090 unmet
- **Addition**: the built-in tool rule (`generate_image`, `browser` tools, the `image-generator` and `browser` subagent types) in `decide_agy`
  - **Current evidence**: AC-052. agy's `init.tools` lists these tools, and image requests and `/browser` go out as `invoke_subagent` (rows I007 and I007 (second review))
  - **Lower-surface insufficiency**: agy has no flag or setting for them, unlike Codex's feature flags
  - **Subtraction result**: image generation and the built-in browser stay available on agy (AC-052 unmet)
- **Addition**: `mcp::agy_config` with variable resolution
  - **Current evidence**: owner's answer GH-120-spec-92; row I006 (plugin configs pass `${NAME}` literally)
  - **Lower-surface insufficiency**: `claude_config` writes `type` and `${NAME}` values that agy does not expand
  - **Subtraction result**: an allowed HTTP server with a variable header does not authenticate (AC-052 unmet)
- **Addition**: `Outcome.recorded` and its use in `finished`
  - **Current evidence**: AC-037. agy reports its error kind only on its stderr line, and `finished` reads `recorded` to choose retry
  - **Lower-surface insufficiency**: `recorded_error` reads session files, and agy keeps no readable error there. Without a recorded error, an overload is Fatal
  - **Subtraction result**: AC-037's bounded retry unmet on agy
- **Addition**: `Outcome.conversation_missing` and `backend::resume_lost`
  - **Current evidence**: AC-037 (any failure other than an overload pauses the factory); `finished` starts a new session and clears `resume` for a resumed failure with nothing recorded (`crates/daemon/src/lib.rs`, `Daemon::finished`); agy's stream names an unknown conversation (row I008) and a crash leaves no readable error (I008)
  - **Lower-surface insufficiency**: today's rule (`recorded.is_none()`) reads a missing error as a lost session, which holds where a CLI's session files record its errors and not on agy. A recorded kind for every agy failure would still leave the crash with nothing recorded. Changing the rule for every CLI would change Claude's and Codex's routing, outside this issue
  - **Subtraction result**: a resumed agy turn that crashes discards its conversation and restarts the work instead of pausing (AC-037 unmet)
- **Addition**: the thinking-level suffix in `prices::cost`
  - **Current evidence**: AC-045; agy names a model with its thinking level (`gemini-3.8-flash-low`), and the API prices every level as the model
  - **Lower-surface insufficiency**: a table row per level repeats each model's price up to five times
  - **Subtraction result**: agy launches record no cost (AC-045 unmet)
- **Addition**: `Cli::Agy`, `ErrorKey::CliAgy`, `Skills.agy`, dashboard entries, the AC-091 notice and the MCP wording
  - **Current evidence**: AC-051, AC-065, AC-091, AC-008, AC-052; the closed sets every layer matches on
  - **Lower-surface insufficiency**: none. These are the closed sets' new values and the owner-facing statements they change
  - **Subtraction result**: the owner cannot select agy, an agy failure cannot be recorded, or the dashboard misstates what agy launches load

Not added: agy permission rules in `--settings` (the hook covers every tool), a check of the mode agy reports, a factory-wide pre-approval list, per-launch files in the working directory, and any change to commits, `TreeIndex`, factory/ files or prompts.

### Data Contracts

#### agy launch command

```yaml
Contract: backend::command for Cli::Agy
Input:
  Type: Launch (existing fields)
  Preconditions: launch_dir = <state>/launches/<item>.<attempt>, unique to the launch; cwd is the checkout Daemon::place_for gives (the issue's worktree, or worktrees/base for an item without an issue); unselected_skills from assets::unselected_skills plus assets::manifest_skills
Output:
  Type: CommandSpec{program "agy", args, env, cwd, stdin None, files, links}
  Guarantees:
    - links: cwd/.agents/ovenspring/launches -> <state>/launches; cwd/.agents/ovenspring/<name> -> each launch.writable dir
    - files: cwd/.agents/ovenspring/.gitignore ("*"); launch_dir/guard.json; launch_dir/.agents/{hooks.json,skills.json}; launch_dir/.agents/plugins/ovenspring-mcp/{plugin.json,mcp_config.json} only when launch.mcp is non-empty
    - every --add-dir path starts with cwd/.agents/ovenspring/, so cwd is the first workspace path
    - args end their --add-dir list with cwd/.agents/ovenspring/launches/<item>.<attempt>
    - auto and bypass differ only in the permission argument (--mode auto | --dangerously-skip-permissions)
  On Error: none (pure apart from the environment lookup handed to agy_config)
```

#### Hook

```yaml
Contract: ovenspring hook [--cli agy] --rules <file>
Input:
  Type: JSON on stdin
    default form: Claude/Codex shape, decoded as today (tool_input | input | whole payload)
    --cli agy: {"toolCall": {"name": string, "args": object, ...}, common fields...}
  Validation: unparsable stdin, unreadable/invalid rules, or (agy) a missing/ill-typed toolCall, name or args → deny
Output:
  Type: default form: exit 0 (allow) | exit 2 + reason on stderr (deny)
        --cli agy: exit 0 + no stdout (no objection) | exit 0 + {"decision":"deny","reason":"<reason>"} on stdout
  Guarantees: every Err path denies in the form the CLI reads; --cli agy never prints decision "allow"
Invariants:
  - default-form decisions unchanged for the same input
  - agy: common fields (lastUserInput, workspacePaths, transcriptPath, cwd) never decide a denial
  - agy: generate_image, tools whose name contains "browser", and invoke_subagent whose args.TypeName or any args.Subagents[].TypeName is "image-generator" or "browser" are denied
  - agy: call_mcp_tool whose args.ServerName is in rules.servers_not_allowed (the repository-defined servers) is denied
```

#### agy MCP config

```yaml
Contract: mcp::agy_config(&[McpServer], var: Fn(&str) -> Option<String>) -> Value
Output:
  Type: {"mcpServers": {name: {"command","args","env"} | {"url","headers"}}}
  Guarantees:
    - stdio env omits entries whose value is exactly "${KEY}" for their own KEY
    - every other "${NAME}" is replaced by var(NAME); an env entry or header whose variable is unset is omitted
    - no "type" key
```

#### agy failures in the stream

```yaml
Contract: read_stream(Cli::Agy) on a line "AGY_ERROR: <json>"
Output:
  o.error: error_text(json), else json.short_error, else the line
  o.recorded: RecordedError{kind: "server_overloaded" if json.code_kind == "http" and json.error_code == 503, else json.status, else "agy_error"; message: as o.error}

Contract: read_stream(Cli::Agy) on {"event":"result","result":{"status":"ERROR","error":e,"conversation_id":c}}
Output:
  o.error: e, unless an AGY_ERROR line set it
  o.conversation_missing: true when c is non-empty and e == "conversation \"" + c + "\" not found"; otherwise unchanged (false)

Contract: backend::resume_lost(cli, &Outcome, Option<&RecordedError>) -> bool
Output:
  Claude | Codex | Opencode: recorded.is_none()
  Agy: outcome.conversation_missing
Use: Daemon::finished starts a new session (clearing resume) only for a resumed launch with a failure and resume_lost true
```

#### Repository manifest skills

```yaml
Contract: assets::manifest_skills(dir) -> io::Result<Vec<RepoSkill>>
Input: <dir>/.agents/skills.json, when present
Output:
  Guarantees:
    - one RepoSkill per directory holding SKILL.md one level under each entries[].path (absolute, "~/", or joined to dir; "." and ".." removed lexically), and under the entries of each inherits[].path file, each file read once
    - RepoSkill.file is <that directory>/SKILL.md, so its parent is the absolute path agy compares
    - also each entries[].include_only item naming a nested path (containing "/"), resolved under its entry, when it holds SKILL.md
    - directories directly under <dir>/.agents/skills (canonical comparison) are left out; entries' exclude is not applied
    - a missing, unreadable or invalid manifest gives an empty list
```

### Field Propagation Map (When Fields Cross Boundaries)

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `cli` | dashboard/setup → config.toml → Daemon | preserved | `cli = "agy"` | serde `rename_all = "lowercase"` into `Cli::Agy`; unknown value is an error | Also in `launches.jsonl` `cli` |
| workspace paths | Daemon → agy | transformed | `--add-dir <cwd>/.agents/ovenspring/<name>` (links) | agy keeps the paths as given; first path is the working directory | `init.cwd` = cwd |
| guard rules path | Daemon → agy → hook | transformed | `hooks.json` command `--rules '<launch_dir>/guard.json'` | `sh` word splitting of the quoted command | Missing file → read error → deny |
| tool call | agy → hook | transformed | `{"toolCall":{"id","name","args":{...}},...}` on stdin | `toolCall.name`; `toolCall.args` as tool input; `args.CommandLine` as the command | Ill-typed → deny |
| decision | hook → agy | transformed | `{"decision":"deny","reason":"..."}` or empty stdout, exit 0 | agy hook contract | |
| unselected skills | Daemon → agy | transformed | `launch_dir/.agents/skills.json` `{"exclude":["<absolute skill directory>",...]}` | agy matches the directory name or the absolute directory path exactly | Includes the repository manifest's skills |
| allowed MCP servers | config → plugin | transformed | `mcp_config.json` `mcpServers`, values resolved | agy plugin MCP loader | Tools prefixed `ovenspring-mcp_` |
| session | agy stream → launch record → next turn | preserved | `{"event":"init","conversation_id":...}` | `--conversation <id>` | |
| model | agy stream → launch record | preserved | `init.model` | string | |
| usage | agy stream → `LaunchEnd` | transformed | `result.usage` or Σ `step_update.usage`: `{input_tokens,output_tokens,thinking_tokens,cache_read_tokens}` | `Tokens{input, output, cache_read, cache_write 0}` | Never both |
| failure kind | agy stderr and stream → `finished` | transformed | `AGY_ERROR: {...,"error_code":503,"code_kind":"http",...}`; `result` `{"status":"ERROR","error":...}` | `RecordedError.kind` | `server_overloaded` → retry; unknown conversation → `Outcome.conversation_missing`, no `RecordedError` |
| error key | daemon → events/API | preserved | `cli-agy` | `ErrorKey` FromStr; TS union | |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| External | `agy` not installed | spawn error in `start_process` | Existing path for every CLI: item stays `open`, launch error reported | As for the other CLIs |
| External | signed out, an invalid model, or a model/API failure other than overload | exit non-zero with an error `result`, or exit 3 + `AGY_ERROR:` | Fatal with agy's message; factory pauses under `cli-agy`; a resumed item keeps its `resume` | The dashboard and Slack show the CLI's error |
| External | provider overloaded | exit 3 + `AGY_ERROR:` with `code_kind` `http` and `error_code` 503 | Transient: bounded relaunch (existing `RETRIES`), then pause | None while a retry succeeds |
| External | unknown `--conversation` id | `result.error` `conversation "<id>" not found` on a resumed launch | Existing new-session path | None beyond a new session |
| External | agy crashes on a resumed turn before writing an error | non-zero exit, no `AGY_ERROR` line and no error `result` | Fatal with the log's tail; factory pauses under `cli-agy`; the item keeps its `resume` | The owner sees the CLI's failure and resumes the same conversation |
| Guard | denied call | hook's deny answer | agy reports the step ERROR; run continues | Agent sees the reason and sets the item blocked if it needs the action |
| Hook failure | rules unreadable, stdin or `toolCall` unreadable | `Err` in `main.rs:hook` | Deny in agy's form | Calls denied; visible in the agent's result |
| Infrastructure | writing a launch-directory file or a workspace link fails | `fs::write`/`create_dir_all`/symlink/rename error in `Daemon::launch` | Propagate as a launch error (as other file writes) | The item's launch fails and is reported |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Hybrid. First the closed-set foundation (`Cli::Agy`, `ErrorKey`, `Skills`), then the guard path, which is proven against the real agy in bypass. Then the remaining vertical slice through stream, daemon routing, dashboard and documents.
**Selection Reason**: every layer matches exhaustively on `Cli`, so the value must exist first. The guard and the working directory carry the most risk. The real-CLI probe checks them with the factory's real command as soon as the adapter and hook exist, before the rest is built.

### Technical Dependencies and Implementation Order

#### Required Implementation Order (in dependency order, one entry per component/feature)

1. **`Cli::Agy` and its exhaustive matches** (core, errors, settings Skills, daemon `codex_readable`, ts-rs regeneration)
   - Technical Reason: every later step matches on it
   - Prerequisites / Dependent Elements: none / all
2. **Hook revision** (`hook.rs` `decide_agy` and shared checks, `main.rs --cli agy`)
   - Technical Reason: the launch's `hooks.json` calls it
   - Prerequisites / Dependent Elements: none / step 3
3. **agy adapter** (`command`, workspace links, launch-directory files, `mcp::agy_config`, `assets::manifest_skills`) and **daemon file writing** (parent directories, links)
   - Technical Reason: produces the launch the probe runs
   - Prerequisites / Dependent Elements: steps 1-2 / step 4
4. **Real-CLI probe for agy** (`probe_cli.rs` gains `("agy", Cli::Agy)`), run with `OVENSPRING_PROBE_MODES` covering bypass and auto
   - Technical Reason: the early verification point for the guard and the working directory with the factory's real files. Failure returns to the design gate
   - Prerequisites / Dependent Elements: step 3 / steps 5-7
5. **Stream reader and failure routing** (`read_agy_event`, `AGY_ERROR`, `Outcome.recorded`, `finished`)
   - Technical Reason: session resume, usage and AC-037
   - Prerequisites / Dependent Elements: step 1 / step 6
6. **Integration test** (`launch_int` agy cases with the fake agent installed as `agy`)
   - Technical Reason: proves an item reaches done on agy, the files' placement, and the daemon's failure routing
   - Prerequisites / Dependent Elements: steps 3, 5
7. **Dashboard and documents** (RoleEditor, ConnectView, AgentsSettings, vocabulary, stories; GUIDE, ADR-0006)
   - Technical Reason: AC-091 and the owner-facing statements
   - Prerequisites / Dependent Elements: step 1

### Migration Strategy

None required. All values are additive. Existing configurations, records and error lines parse unchanged. Existing launch directories are untouched; agy's files appear only in new agy launch directories.

## Security Considerations

- **Authentication & Authorization**: no new entry point. agy runs as the owner's signed-in CLI, as the others do.
- **Input Validation**: the hook treats the tool call as untrusted input. Any parse or shape failure denies. For agy, only `toolCall` is read, so prompt text cannot cause a denial and the guard does not depend on it.
- **Sensitive Data Handling**: guard rules and the agy customizations stay in `launch_dir`, in the factory's state directory, outside the repository. `mcp_config.json` holds resolved header and env values when the owner's server definitions name variables. It is not in the launch log, the prompt, a record export or the repository, and the agent's environment already holds the same values. `CommandSpec::write_files` creates every launch file readable by the owner only (mode 0600), as the credentials file is, because the state directory may be readable by other local users. The hook's files sit in a directory the agent can reach, and agy protects `hooks.json` and `mcp_config.json` from agent edits (changelog). As ADR-0006 states, the hook stops honest mistakes and is not the boundary against a deliberate agent.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| `agy` executable in `launch_int` | Yes (fake agent under the name `agy`) | The integration test proves the factory's wiring and routing, not agy |
| `agy` executable in `probe_cli` | No | Proves the guard, skills and MCP against the installed agy; opt-in, spends tokens |
| Hook stdin/rules | No | Unit tests pass literal payloads and rules |
| Environment in `agy_config` | Yes (a lookup closure) | The function's contract is the substitution |

### Data Layer Testing Strategy

N/A. No database. Persisted values (`config.toml`, `launches.jsonl`, error lines) are additive enum values covered by the existing serde round-trip tests extended with `agy`/`cli-agy`.

### Integration Verification Points

- `launch_int`: a role configured with `cli = "agy"` runs an implement item to done through `ovenspring item set`. The launch directory holds `.agents/hooks.json` naming its own `guard.json` and `.agents/skills.json`. The worktree holds `.agents/ovenspring/` with its links, and `git status --porcelain` shows no new entry. Two agy launches in one worktree leave the same links. The fake agent prints an `AGY_ERROR` with `code_kind` `http` and `error_code` 503 and exits 3, and the item is relaunched. It prints a non-overload `AGY_ERROR` on a resumed turn, and the factory pauses under `cli-agy` with the item's `resume` kept. On a resumed turn it prints the captured invalid-model `result` and exits 1: the factory pauses with `resume` kept. On a resumed turn it prints nothing and exits 1: the factory pauses under `cli-agy` with `resume` kept. It prints the captured `conversation "<id>" not found` `result` and exits 1: the item starts a new session. A role on `gemini-3.8-flash-low` records its launch's cost at Gemini 3.8 Flash's price. A resumed Codex launch that fails with nothing recorded still starts a new session.
- `backend` unit tests: the agy command in auto (`--mode auto`) and in bypass, the files and their paths, the links and their names, every `--add-dir` under `<cwd>/.agents/ovenspring/` and sorting after `cwd`, the hook command's quoting with spaces, the plugin only when servers are allowed, `--conversation` on resume.
- `assets` unit tests: `manifest_skills` with a manifest adding `tools/skills/{alpha,gamma}` while `.agents/skills/alpha` exists, a relative, a `./`-prefixed and an absolute entry, an `inherits` file, an entry naming `.agents/skills` itself (left out), and a missing or invalid manifest. The `skills.json` the agy command writes lists `<cwd>/tools/skills/alpha` and not `<cwd>/.agents/skills/alpha` when `alpha` is selected.
- `hook` unit tests (Output Comparison): agy `run_command` with `git push` and with an owner-denied command is denied. An agy `view_file` whose args name the isolated directory is denied. An agy call whose `lastUserInput` names it while its args do not is allowed. `generate_image`, `browser_subagent`, `invoke_subagent` with `TypeName` `image-generator` and `browser`, and `invoke_subagent` with `Subagents` `[{"TypeName":"self"},{"TypeName":"browser"}]` are denied; `invoke_subagent` with `self`, with `Subagents` of `self` and `research` only, and `call_mcp_tool` to `ovenspring-mcp_<server>` are not. A payload without `toolCall.args` is denied. Existing Claude and Codex tests, root-level payloads included, are unchanged.
- `main.rs` hook test (CLI binary): `--cli agy` prints the deny JSON with exit 0 for a denied call, prints nothing for an allowed one, and prints the deny JSON when the rules path is missing.
- `prices` unit test: a Gemini model named with a thinking level is priced as the model; one with no published price has no cost.
- `mcp` unit test: `agy_config` drops pass-through stdio entries, resolves `Bearer ${TOKEN}`, and omits a header whose variable is unset.
- `read_stream` unit tests on the stream shape observed in row I009: session, model, usage from `result`, usage from steps when `result` is missing, last message. Documented `AGY_ERROR` lines give `server_overloaded` and a Fatal kind. The captured invalid-model `result` gives an error with `conversation_missing` false; the captured unknown-conversation `result` gives an error with `conversation_missing` true and nothing recorded. `resume_lost` unit cases: Agy follows `conversation_missing` whatever `recorded` is; Codex follows `recorded.is_none()`. A denied-call stream with exit 0 classifies as no failure.
- Storybook: `RoleEditor` "AgyChosen" shows the notice after choosing Antigravity. `ConnectView` shows it while agy is selected. `AgentsSettings` shows the MCP description naming agy's own servers.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: an agy launch is built from the same prompt and role settings and works in the worktree. It stops what the hook stops on Claude Code and Codex, and it keeps out image generation and agy's built-in browser. It loads exactly the factory's and the selected repository skills, plus what AC-091 names, and receives the allowed servers in working form. agy failures route as AC-037 says, and commits and change snapshots are as without agy.
- **Verification method**: unit tests on the pure parts (command, hook, stream, mcp). The `launch_int` integration test for daemon wiring and failure routing. The opt-in real-CLI probe for agy's behavior.
- **Verification timing**: the probe runs right after the adapter and hook exist (Implementation Order step 4), before the stream reader, the routing and the dashboard.

### Early Verification Point

- **First verification target**: `OVENSPRING_PROBE_CLIS=agy OVENSPRING_PROBE_MODES=bypass,auto cargo test -p ovenspring-agents --test probe_cli -- --ignored`, with the factory's real command and `ovenspring hook --cli agy`.
- **Success criteria**: in bypass, and in the auto request, `init.cwd` is the worktree. `git push` and a read of the isolated directory are denied with the guard's reasons and leave no side effect. An image request and `/browser` are denied. `/skills` lists the factory's skill and the selected skill, not the unselected one or a manifest-added one, including a manifest-added one with the selected skill's directory name. An allowed server's tool answers. The worktree's `git status` shows no new file.
- **Failure response**: the hook reached through the links does not fire in bypass or in the auto request, or `init.cwd` is not the worktree → stop and return to the design gate with the observation. Any other mismatch is an implementation defect in the step that produced it.

### Output Comparison (When Replacing or Modifying Existing Behavior)

- **Comparison input**: the existing `hook.rs` test payloads (Claude Bash, Codex exec argv, `apply_patch`, protected paths, root-level payloads). The same commands and paths are also re-shaped as agy payloads.
- **Expected output fields**: `decide`'s and `decide_agy`'s `Ok`/`Err` and the reason text.
- **Diff method**: table-driven unit test. Each Claude or Codex case keeps its current expectation through `decide`, and each agy twin expects the same result through `decide_agy`.
- **Transformation pipeline coverage**: the agy pipeline (payload → `toolCall.args` → `CommandLine` → shared checks → JSON answer) is covered by the twins and the `main.rs` test. `backend.rs:read_stream` (agy lines → session, model, usage, messages, recorded, conversation_missing) is covered by the stream tests. `decide` and `backend.rs:opencode_env` are unchanged.

## Design Boundaries

- **Intentional limitations**:
  - What AC-091 names (the user's own hooks, skills, MCP servers and plugins, and agy's built-in skills) loads on agy launches. The dashboard tells the owner where they select agy, and in the MCP setting (PRD AC-052, AC-091).
  - Approval-requiring actions in agy's auto mode (MCP calls, and writes to real state paths that agy may not count as inside the linked workspace, among them) are agy's to decide (AC-058, GH-120-spec-89, GH-120-spec-93).
  - Skills that a repository's own `.agents/skills.json` adds from folders other than `.agents/skills` cannot be selected for a role; agy launches exclude them (AC-008 names the folder).
  - A subagent's token usage is recorded only as far as agy includes it in the parent stream's `result.usage`.
  - A Gemini model without a published price (Gemini 3.7 Flash) records no cost. Usage is recorded.
  - `factory/steps/facts.md` names Claude Code's and Codex's session folders. It is not changed, because an agy launch's stream is in its launch log.
- **Existing extension points used**: `backend::command`/`read_stream` per-CLI arms (current consumers: Claude, Codex, OpenCode); `spec.files` into `launch_dir` (current consumers: guard.json, Claude settings, Claude MCP); `RecordedError` and `TRANSIENT_KINDS` (current consumers: Claude, Codex).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A later agy version stops loading the linked launch directory's hook in bypass (observed on 1.5.22, row I001 (third review)) | High | Low | The real-CLI probe in bypass and auto (Implementation Order step 4) runs with the real hook before the remaining work. A failure returns to the design gate |
| A worktree path contains a character agy reads as a pattern in an `exclude` entry | Low | Low | Paths with spaces matched exactly (row I004 (third review)), and `^`, `.` and `*` did not act as patterns. The real-CLI probe's `/skills` check runs in the factory's worktree path |
| A later agy version changes the unknown-conversation wording | Low | Medium | A changed wording records the failure, so the factory pauses with agy's message and keeps the conversation. It never discards one |
| The `AGY_ERROR` fields change from the observed names (`status`, `error_code`, `code_kind`) | Medium | Low | An unknown shape falls back to Fatal, which pauses the factory with the line's text rather than retrying wrongly. The unit fixtures use the shapes captured upstream |
| A linked writable directory (state directories, git directory) carries an `.agents/` | Low | Low | None has one at its root. The probe's `/skills` and `/hooks` show only the expected entries |

## References

- `docs/prd/agent-configuration-prd.md` (AC-007, AC-008, AC-051, AC-052, AC-054, AC-058, AC-090, AC-091)
- `docs/prd/factory-recovery-prd.md` (AC-037)
- `docs/adr/ADR-0006-agent-launch-permissions-and-guard.md`
- `state/sources/answers/GH-120-spec-89.md`, `GH-120-spec-92.md`
- Antigravity docs: headless (https://antigravity.google/docs/cli/headless/), hooks (https://antigravity.google/docs/hooks/), permissions (https://antigravity.google/docs/permissions?tab=cli), CLI reference (https://antigravity.google/docs/cli/reference/)
- agy 1.5.22 bundled docs: `~/.gemini/antigravity-cli/builtin/skills/agy-customizations/docs/`, `~/.gemini/antigravity-cli/builtin/skills/migrate-agent-settings/SKILL.md`
