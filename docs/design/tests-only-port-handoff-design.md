# Switching a running issue to tests only

## Overview

Saving “There is nothing to run” retires this repository’s running issue products before the new setting becomes visible. The next `ovenspring app run` can use the same first port for its own server, even from an agent that cannot signal the old product.

### Referenced UI Spec

`docs/ui-spec/dashboard-information-design.md` P8 Settings and the product-wide PRD, Owner journey stage 6, require showing affected work, timing and risk beside the draft choice.

## Background and Context

### Prerequisite Documents

Paths in this list are relative to `docs/`.

- `prd/install-and-set-up-prd.md` AC-059/066 and `prd/sprint-management-prd.md` AC-129–131 govern the dashboard choice, tests alone and issue-exclusive ports. Keep the allocation lifetime and slot order in `design/issue-ports-design.md` and `GUIDE.md` under Ports per issue.
- `prd/oven-spring-product-wide-prd.md` Owner journey, AC-050, Security and Future / Out of Scope govern Settings, English messages, credentials and upgrades. Preserve the existing local form and response under `prd/dashboard-progress-prd.md` AC-048/055, `design/dashboard-owner-journey-design.md` and `design/owner-interface-design.md`.
- Preserve preview and pending decisions under `prd/dashboard-owner-journey-prd.md` AC-127, `prd/owner-decisions-in-slack-prd.md` AC-031/095/096/108 and `design/owner-session-mcp-design.md`. Preserve recovery under `prd/factory-recovery-prd.md` AC-039 and cleanup under `design/issue-cleanup-design.md`, `design/issue-record-lifetime-design.md` and `design/test-app-cleanup-design.md`.
- Keep the Rust executable, embedded dashboard, external state directory and project-scoped launches of `adr/ADR-0001-rust-single-binary.md`, `adr/ADR-0002-embedded-web-dashboard.md`, `adr/ADR-0005-file-board-and-state-outside-repository.md` and `adr/ADR-0006-agent-launch-permissions-and-guard.md` (agent configuration PRD AC-051–054). Extend Worktrees and apps in `design/factory-core-design.md`.

### External Resources Used

None. Local files, processes and loopback suffice. No project resource catalog is present.

### Requirement Convergence

Source GH-243, Problem, and `outputs/20261223-001822-requirements-GH-243.json`, convergence.

- **Outcome** — After the Settings switch while a product is running, tests on that issue’s next command bind its existing `PORT` and receive their own response without manual stop or issue restart.
- **Non-Goals** — None stated.
- **Left open by the owner** — None.

### Standards and Assumptions

#### Applicable Standards

- [x] [explicit] Keep safe Rust and workspace lints (`Cargo.toml`). Keep the existing Settings request and `ApiErrors` shapes (`crates/server/src/api.rs`).
- [x] [implicit] Scope file locks to an open handle. Confirmed Yes by `crates/daemon/src/app.rs` (`PortPool::lock` locks a directory and `lock_held` probes shared access).

#### Assumed Behaviors

- [x] Confirmed Yes. The supported foreground product retains stdin and its process group across CLI exit. See Managed process identity and shutdown and `crates/cli/tests/app_int.rs:an_agent_runs_its_check_against_its_own_issues_app`. Use the existing ownership protocol.
- [x] Confirmed Yes. Settings runs in the resident process with access to the store and daemon crate (`crates/cli/src/daemon_cmd.rs`, `crates/server/src/lib.rs:Context`, `crates/server/Cargo.toml`). This puts shutdown on the same side of the agent sandbox as daemon cleanup.

#### Quality Assurance Mechanisms

- [x] Adopted. `.github/workflows/ci.yml` offline gate covers Rust formatting, strict all-target workspace Clippy and workspace tests on Ubuntu and on main pushes on macOS. Use portable file locks and the existing CLI fixtures.
- [x] Adopted. The dashboard’s Vitest browser projects run story interactions in Chromium in both themes (`dashboard/package.json`, `dashboard/vite.config.ts`). Extend the Product and previews interaction.

### Problem to Solve

Visibility of a mode change and First port available to tests currently diverge. Clearing the start command suppresses startup but leaves the previous listener answering. The next command can fail to bind or test the wrong process.

### Requirements

#### Functional Requirements

Make the first port usable by tests on the first invocation after save. Explain the interruption risk before save. Keep configured reuse, preview eligibility under the last valid settings (`docs/GUIDE.md`, Configuration), and each issue’s full allocation through count changes.

#### Non-Functional Requirements

Use normal launch permissions. Coordinate only the change of mode with product starts. Other issues must still be able to start concurrently (sprint PRD AC-016).

## Acceptance Criteria (AC) - EARS Format

- [ ] **When** the owner saves Nothing while an issue’s product is serving, the first subsequent authorized command on that issue shall be able to bind its original `PORT` and fetch its own server’s response without intervention.
- [ ] **If** the managed product still holds its port, **then** Settings shall withhold the tests-only change so a command cannot see a successful handoff prematurely.
- [ ] **While** the owner drafts a switch from configured commands to Nothing, Settings shall explain before save that stopping running copies across issues can interrupt checks and previews even if saving later fails.
- [ ] **If** a configuration edit is rejected, **then** previews shall retain the last accepted eligibility, including refusal of a queued start after saving Nothing.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|---|---|---|
| Existing | crates/server/src/settings.rs | Order the transition around commit |
| Existing | crates/daemon/src/app.rs | Coordinate starts, stop issue products and verify release |
| Existing | crates/cli/src/app_cmd.rs | Resolve configuration and prepare the command under shared access |
| Existing | crates/daemon/src/lib.rs, crates/daemon/src/owner.rs | Retain accepted preview eligibility across rejected edits and check it at execution |
| Existing | crates/server/src/lib.rs, crates/cli/src/daemon_cmd.rs | Share the resident’s configuration tracking with Settings |
| Existing | crates/server/src/test_support.rs, crates/cli/tests/support/dashboard.rs | Supply the same tracking handle in fixtures |
| Existing | dashboard/src/app/settings/ProductTask.tsx, dashboard/src/app/settings/SettingsView.stories.tsx | Explain and verify the effect of the draft switch |
| Existing | crates/cli/tests/app_int.rs, crates/cli/tests/issue_cleanup_int.rs, crates/daemon/tests/app.rs | Prove the switch and adapt command construction |

### Code Inspection Evidence

| File/Function | Relevance |
|---|---|
| crates/daemon/src/records.rs:issue, issues, live_issue | File key checks and ended-stage filtering |
| crates/server/src/setup.rs:settle_app, write_config | Candidate validation and file publication |
| crates/daemon/src/app.rs:claim, launch, unoccupied | PID ordering, process group and existing loopback release check |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| `crates/server/src/api.rs:put_settings` | Visibility of a mode change | transform | Keep writer serialization, validation and error mapping. Publish Nothing only after release, visible immediately to independent readers. | crates/server/src/api.rs:561-590, crates/server/src/setup.rs:736-743, crates/cli/src/daemon_cmd.rs:300-316, crates/cli/src/app_cmd.rs:44-70 |
| `crates/daemon/src/app.rs:App::run` | First port available to tests | transform | Keep startup and reuse when configured, launch authorization, status and all allocated values. Tests alone can bind the first slot immediately. | crates/daemon/src/app.rs:98-132,305-317, docs/GUIDE.md:124-144, crates/cli/tests/app_int.rs:310-391 |
| `crates/daemon/src/app.rs:App::stop` | Managed process identity and shutdown | transform | Keep lock and recorded group ownership. Verify completion for the switch and exclude starts during release. | crates/daemon/src/app.rs:143-185,229-259,287-300,545-554,601-615, crates/daemon/src/lib.rs:1029 |
| `crates/daemon/src/owner.rs:start_preview` | Other product starters | transform | Recheck the last accepted mode in a queued preview before startup. Keep the decision check and separate setup claims. | crates/daemon/src/owner.rs:1283-1338, crates/daemon/src/product_run.rs:61-70, crates/daemon/src/app.rs:190-205 |
| `crates/daemon/src/app.rs:stop_group` | Shared cleanup scope | preserve | Keep general shutdown, issue release, intake and launch cleanup on their existing paths. | crates/daemon/src/lib.rs:501-521,568,595,1217, crates/daemon/src/issues.rs:2239-2247, crates/daemon/src/intake.rs:235-267,677 |

## Design

### Change Impact Map

The Settings writer waits for in-progress starts and group shutdown on a switch. CLI and preview startup can wait for this save. Product and previews shows the risk before the owner submits the change. No change to port selection, setup checks, issue release, agent instructions, dashboard controls or external interfaces.

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| App::run(command, wait) | App::prepare_command(command, wait) returning Result<Command, AppError> | Yes | Move status() to the CLI after releasing shared access. Adapt daemon app tests, including inline refusal tests. Keep argument handling, worktree, env and exit mapping. |
| Context and Daemon configuration tracking | One cloneable, repository-local handle shared at resident startup | Yes | Supply the handle at Context construction and attach it to the daemon before its first pass. Standalone daemons initialize their own from Parts.config. |
| App::stop | Unchanged | No | Compose with release verification only in the switch path |

### Architecture Overview

The repository’s existing `<state>/apps` directory supplies one stable lock target across processes. Shared access covers selecting the saved mode through issue startup. Exclusive access covers retiring products through config rename. The per-product stdin lock continues to identify a running product.

### Data Flow

Validated Settings candidate → exclusive access → live working records → managed group shutdown and release check → existing commit → shared reader loads owner config → live allocation → test child.

### Integration Points List

| Integration point | Location and invocation | Old implementation | New implementation | Switching method | Verification |
|---|---|---|---|---|---|
| Settings | settings::save before commit | Publish immediately | Retire under exclusive access | Config transition | HTTP save and process exit |
| Command | app_cmd::run after check_launch | Load then run | Guard load and preparation | Shared directory lock | First child binds and serves |
| Preview | owner::start_preview worker | Captured app config | Check last accepted mode before start | Same shared lock | Rejected edit and queued preview refusal |

### Main Components

`daemon::app` owns opening the apps directory (create if absent), returning a shared locked File for starters and an exclusive locked File after successful retirement for Settings. Both functions use the store root. The server owns validation and publication. The CLI and preview worker own the lifetime of their shared handles.

### Selected Design

1. **Order starts against publication.** The writer mutex alone misses both independent readers in Visibility of a mode change and Other product starters. Use shared file locking before CLI `load_app_config` through preparation, including readiness. Drop the handle before executing the command. Never pass that handle as stdin. In the preview worker take shared access after the preview mutex and existing ended check. Read the accepted preview eligibility described below. If disabled, start nothing and send the existing absent-start refusal to the Slack thread or MCP caller (`settled: false`). Leave any pending merge decision open. Otherwise hold shared access through `App::start` with the captured commands. Keep the initial refusal and reply destinations. Release before replying. Concurrent starters still share access.
2. **Retire before publishing.** In `save` after all validation, only when the previous app has a start and the candidate sets `nothing_to_run`, acquire exclusive access and hold through `commit` and the eligibility update below, dropping before `state`. Use `try_lock` with existing `POLL` and `READY_WAIT` as a bounded wait for startup because setup can run indefinitely. Propagate other lock errors immediately. Settings never acquires the preview mutex. A starter either completes before enumeration or reads the published choice afterward. This also excludes the ordinary claim-before-PID interval during a switch.
3. **Limit retirement to managed issue products.** Iterate `records::issues(store)` under the writer, skipping ended stages and unstarted records with empty ports. Use the working key and existing App paths with the previous app config and issue worktree. Never scan setup or select processes by socket. Skip unlocked products. For a held lock use the existing recorded group stop, retaining the PID file. Refuse invalid group IDs (require a decimal PID greater than one within signed PID range before signaling). Missing or malformed identity while still held fails the switch. If a product exited during inspection, recheck the lock before treating missing identity as a failure.
4. **Verify release.** The group helper ignores signal results and waits only for the leader before its final KILL (Managed process identity and shutdown). After a managed stop wait for both the exclusive stdin lock to clear and the original primary to pass the existing connect-and-bind check. Share the bounded `unoccupied` polling logic (`LET_GO`, 20 ms interval), requiring both observations on the handoff path. A remaining holder can bind again even if the socket is briefly free. A released lock alone cannot prove a bind. Do not probe or interfere with ordinary tests-only commands. Propagate failure before rename. Keep `stop_group` and unrelated cleanup semantics intact.

**Preview eligibility.** `crates/core/src/config.rs:Config::load` validates the whole file. Requiring it in the worker would disable previews on unrelated invalid edits. The captured commands alone could revive a product if Nothing was saved and the file then became invalid before the worker ran. Settings and the daemon run in one resident and serialize writes and reloads (`crates/cli/src/daemon_cmd.rs:Resident::turn`). Expose only the accepted start availability to workers.

- Extend the daemon’s existing `config_text` tracking into a cloneable handle around an `Arc<Mutex<…>>` containing the last compared text and a boolean for whether an accepted start exists. Keep text private to the daemon. Create one handle per resident, pass a clone in server `Context`, and initialize eligibility from the running factory’s loaded config when attaching the handle. No worker exists before the factory opens.
- On successful App commit, before releasing exclusive access on a switch, set eligibility from `candidate.config.app.start.is_some()` and invalidate the compared text. This makes a later edit back to the exact pre-save text visible even if no pass observed the save. A failed commit leaves both untouched. A subsequent response error cannot undo publication.
- In `Daemon::reload_config` keep the existing text comparison and refusal event. Update eligibility on each accepted load, including equal config. Rejected text stays cached for duplicate suppression and leaves eligibility unchanged. Use the mutex only for short field accesses, never across file locking, I/O or startup. Workers read only the boolean under shared apps access.

**Settings notice.** In `ProductTask` use the existing explanatory paragraph beside `RunChoice` when the saved `app.start` is present and `draft.runs` is `nothing`. Show “Saving stops running copies of the product across all active issues. This can interrupt checks and previews even if the save later fails.” Derive visibility on render so cancel, switching back or a successful save removes it. Keep the command explanation in its current branch. Setup and count-only edits in tests-only mode have no such shutdown. Leave the shared choice and save flow unchanged.

### Data Contracts

Settings takes a validated `RunRequest::Nothing` and returns the existing `Settings` snapshot. The daemon retirement operation takes the repository Store and previous app config, returning the exclusive handle or an error identifying the operation and affected issue. Reuse the same allocation validation as `App::ports` for a managed product. The CLI still rejects absent or invalid live allocations with `NoPorts` and store failures with `Record`.

### Field Propagation Map

| Field | Boundary | Status | Serialized format | Consumer parse rule | Detail |
|---|---|---|---|---|---|
| runs, port_count | HTTP → settle_app | preserved | `{"runs":"nothing","port_count":4}` | Tagged Nothing and integer checked by check_port_count | No command check |
| app | owner config → readers | transformed | TOML `[app]` with `nothing_to_run = true`, `port_count = 4`, setup/start/ready absent | Config::load validates AppConfig, omitted count defaults to 1 | Applies count to future issues |
| app.pid | recorded shell → stop | preserved | Decimal `$$` followed by newline | Trim and parse group leader under held lock | Never use an unlocked leftover |
| ports | working JSON → App | preserved | `"ports":[20001]` | Nonempty strictly ascending u16 values in APP_PORTS for execution | Never rewrite |
| PORT, OVENSPRING_PORTS | App → child | preserved | `20001`, `20001` | Decimal first, comma-separated decimals in record order | Same first slot |
| OVENSPRING_DATA_DIR | App → child | preserved | `<state>/apps/<key>/data` | Literal path | Create if absent |

### State Transitions and Invariants

Configured and running → validated switch → stopped with reservation intact → Nothing published → tests alone. A rejected switch keeps the previous config. Products already stopped can start on demand under it. Preserve all data directories and claims. A configured command already executing may lose its product on the switch. Its process is outside the product group and is never targeted.

### UI Action - API Contract Mapping

| UI action | API endpoint | Request | Response | Error contract |
|---|---|---|---|---|
| Save Nothing | PUT /api/v1/settings/app | Field map above | 200 Settings with config.app | Existing ApiErrors.errors by field or request |

### Error Handling

| Error | Detection | Recovery | Effect |
|---|---|---|---|
| Invalid request | settle_app or candidate check | Reject before retirement | 400, product untouched |
| Coordination, record, stop or release failure | Daemon operation errors | Refusal::Failed through api::internal, keep config and drop locks | 500 with existing generic request error, log safe cause |
| Write failure | commit | Existing failure path, no automatic relaunch | Before rename old config remains. A later state-read failure leaves the published setting intact. |
| Starter lock failure or CLI config failure | Lock error or CLI load error | CLI error or preview failure reply | No start or successful address |
| Invalid configuration edit | Daemon reload rejects the file | Keep last accepted preview eligibility and report through the existing config-refused event | A configured preview can still start. Nothing still prevents startup. |

### Existing Data and Work at Upgrade

Use existing working records, locks and PID files for in-progress issues. No persistent format changes. Earlier-version state migration is outside the product-wide PRD.

## Security Considerations

Preserve local dashboard protections and canonical worktree and active-item checks. Use only file-key-checked records from the repository store. Keep the existing trust in managed foreground processes and agent-writable app files. The lock indicates liveness, not authentication of arbitrary PID contents. Grant no new agent permissions. Return no raw config, PID contents or credentials in failures.

## Test Boundaries

### Mock Boundary Decisions

Use real dashboard routing, file publication, CLI subprocess, process group and loopback. `support::dashboard::Dashboard::start` uses NoChecks for unused connections. Keep `support::serve` parent-exit cleanup.

### Data Layer Testing Strategy

Use `Env`, `begun` and `agent_of` with real AppConfig (`crates/core/src/config.rs`) and IssueRecord (`crates/daemon/src/issues.rs`). Read the original allocation independently via `Env::ports`.

### Integration Verification Points

Exercise the save and command together in `app_int.rs`. For failure, hold an issue app lock with no PID, assert the PUT fails and reload the unchanged configuration.

In `crates/cli/tests/issue_cleanup_int.rs`, use `press_preview`, `gated_app` and `replies_to` with the recording Slack channel on a live issue. This reaches the worker under the daemon’s accepted settings. Preserve the independent session authorization check in `crates/daemon/src/session.rs:apply_session_request`, which reads the file before dispatch. With a valid configured product, introduce an unknown key and run a pass that rejects the edit. Verify the preview returns a working address and leaves the issue in its existing stage.

Exercise the other ordering with Dashboard and the fixture daemon sharing the resident handle. Save Nothing, then introduce an unknown key before the daemon refreshes. Use the still-configured daemon to process a Slack preview on the live issue. This supplies the worker the same captured commands as a queued request. Assert refusal and absence of the start marker. Restore the original configured file and verify previews resume after reload.

In `SettingsView.stories.tsx:ProductAndPreviews` check that the interruption notice appears after selecting Nothing and before clicking Save changes. Verify the affected issues, timing and failure risk are visible. Retain the existing request assertion.

## Verification Strategy

### Correctness Proof Method

L2 integration through production entry points. Retain existing app and dashboard coverage for configured reuse, exit status, unauthorized launches, count validation and parallel isolation. Run affected daemon app and owner preview cases too.

### Early Verification Point

First reproduce GH-243 in one live single-port issue. Fetch the configured product response, save Nothing via Dashboard on that Env, require 200 and observe the recorded product has exited at return. Immediately invoke the same launch once with a test child that binds loopback on PORT and fetches a distinct literal response from that listener. No resident pass, manual stop, delay or command retry. A remaining product, failed bind or wrong response sends the shutdown ordering back for correction. The fixture supplies launch identity without enforcing a sandbox, so checking exit before the second CLI proves the handoff requires no signal from it.

### Output Comparison

Use the same issue, launch and PUT changing count from one to four before and after the fix. Compare recorded ports, both children’s environment strings and the data path field by field against the original record and state root as in Field Propagation Map. The count reloads as four while the live list stays at one. Compare the fetched body against the test server’s literal marker, distinct from the original product. A successful HTTP status alone cannot distinguish them.

## Design Boundaries

The handoff concerns a supported foreground product on a Settings transition. The repository still coordinates simultaneous test servers within one issue. Unrelated local programs can occupy a socket after release (`docs/GUIDE.md`). Direct file edits and recovery of already orphaned processes do not trigger this operation.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|---|---|---|---|
| Slow setup or shutdown delays Settings while the writer is held | Medium | Medium | Bound startup contention and reuse STOP_GRACE per product. Fail before publication on incomplete release. |
