# Ports for parallel issues Design Document

## Overview

When an issue starts, Oven Spring reserves one ordered set of available TCP ports until the issue ends. The product and tests share that set even across restarts and gaps between commands. The first number remains `PORT`.

## Background and Context

### Prerequisite Documents

Paths below are relative to `docs/`.

- `prd/sprint-management-prd.md` AC-016, AC-129–131 and Success Criteria govern concurrency, setup and compatibility. The owner’s GH-241 answer (202) counts all simultaneous servers and assigns use of the values to repository code. Answer 204 fixes ownership at issue start, limits isolation to concurrent Oven Spring issues and leaves socket binding to repository processes.
- `prd/factory-recovery-prd.md` AC-039 and Non-Functional Requirements cover daemon and machine restart. An issue still owns its unbound ports after either restart.
- `prd/install-and-set-up-prd.md` AC-059, AC-066 and `memory/knowledge/config-key-in-issue-is-storage.md` place the choice in setup and Settings. Keep the command check and tests-only choice.
- `prd/oven-spring-product-wide-prd.md` Owner journey, AC-050, Security and Future / Out of Scope govern English copy, settings, credentials and upgrade scope. Preserve local accessible forms under `prd/dashboard-progress-prd.md` AC-048/055, `ui-spec/dashboard-owner-journey-ui-spec.md` Product and previews and `design/dashboard-owner-journey-design.md`.
- Preserve the single preview in `prd/dashboard-owner-journey-prd.md` AC-127 and `prd/owner-decisions-in-slack-prd.md` AC-031/095/108.
- Keep the Rust binary, embedded React dashboard and runtime files outside the checkout under `adr/ADR-0001-rust-single-binary.md`, `adr/ADR-0002-embedded-web-dashboard.md` and `adr/ADR-0005-file-board-and-state-outside-repository.md`.
- Extend `design/factory-core-design.md` Worktrees and apps, `design/distribution-design.md` Configuration file and `design/owner-interface-design.md` setup API with the fields below. Preserve release ordering and test process cleanup from `design/issue-cleanup-design.md`, `design/issue-record-lifetime-design.md` and `design/test-app-cleanup-design.md`.

### External Resources Used

None. No project resource catalog is present. Local checkout, filesystem and loopback suffice.

### Requirement Convergence

- **Outcome** — N/A — covered by PRD `docs/prd/sprint-management-prd.md`.
- **Non-Goals** — N/A — covered by PRD `docs/prd/sprint-management-prd.md`. No additional GH-241 exclusions stated.
- **Left open by the owner** — None.

### Standards and Assumptions

#### Applicable Standards

- [x] Strict configuration, step output and tagged requests [explicit] — `crates/core/src/{config,output}.rs`, `crates/server/src/setup.rs`.
- [x] Reuse numeric Field, string draft, validation and task feedback [implicit] — `dashboard/src/app/settings/{PaceTask,TaskForm}.tsx`. Confirmed Yes.

#### Assumed Behaviors

- [x] The working issue record spans the required lifetime. `crates/daemon/src/sprint.rs:schedule, carry_over` separates queueing from execution and retains held work. `crates/daemon/src/issues.rs:apply_with, release_issue` saves before actions and removes the record after cleanup. `crates/store/src/lib.rs:write_json, write_atomic` publishes by rename. Save the allocation with the starting stage. Confirmed Yes.
- [x] A foreground product retains its exclusive lock through stdin after its starter exits. Evidence — `App::launch`, `crates/cli/tests/app_int.rs:an_agent_runs_its_check_against_its_own_issues_app`, `crates/daemon/tests/app.rs:starting_a_running_app_again_keeps_its_port_and_runs_setup_once`. Keep that transfer. Confirmed Yes.

#### Quality Assurance Mechanisms

- [x] Adopted — `crates/server/src/types.rs` exports and compares `dashboard/src/api/types.gen.ts`. Regenerate with `OVENSPRING_WRITE_TYPES=1 cargo test -p ovenspring-server`, then verify without the variable.
- [x] Adopted — `lefthook.yml`, `.github/workflows/ci.yml` and `dashboard/package.json` cover Rust formatting, strict Clippy, workspace tests and release build, dashboard checks including Biome, unused exports, types, build, Vitest and Playwright. No gate changes.

### Problem to Solve

The Parallel test servers and Claim lifetime rows below expose the gap. A free socket at selection time says nothing about another issue preparing to bind it. Even when no process is running, a later command in that issue needs the same set.

### Requirements

#### Functional Requirements

Supply all simultaneous servers, suggest and edit the count in the existing flow, and keep single-port projects usable unchanged (AC-129–131).

#### Non-Functional Requirements

Preserve concurrent execution up to available capacity (sprint PRD Scalability). Only selection and publication serialize across issues. Keep the existing same-user, local TCP scope of `PortClaims`.

## Acceptance Criteria (AC) - EARS Format

- [ ] **While** two issues overlap, each shall get its configured number of distinct ports and reach its own servers on every supplied value, including tests alone and product plus tests (AC-129).
- [ ] **If** a complete set cannot be supplied, **then** Oven Spring shall report failure before starting the issue or running a setup check with a partial set (AC-129).
- [ ] **When** setup finds evidence of simultaneous servers, it shall offer their count in either run mode. **If** the evidence is insufficient, **then** setup shall allow continuation with one without a port decision (AC-130).
- [ ] **When** the owner saves a valid override in setup or Settings, only issues started subsequently shall receive the new count. Every command and product restart in an existing issue shall keep its original allocation (AC-130, answer 204).
- [ ] **When** a project omits the count, its existing single-`PORT` commands, readiness and eligible preview shall work unchanged (AC-131).

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|---|---|---|
| Existing | `crates/core/src/{config,output}.rs` | Count, range and validation |
| Existing | `crates/daemon/Cargo.toml`, `Cargo.lock` | Safe account lookup for shared claim storage |
| Existing | `crates/daemon/src/{issues,app,product_run}.rs` | Issue start, allocation, consumption and discovery |
| Existing | `crates/server/src/{setup,settings,types}.rs` | Request, save and generated contract |
| Existing | `dashboard/src/components/RunChoice/RunChoice.tsx`, `dashboard/src/app/{setup/RunView,settings/ProductTask}.tsx`, `dashboard/src/api/types.gen.ts` | Shared input and form wiring |
| Existing | `docs/GUIDE.md` | Setup and configuration examples, including how tests split the list and use a different index per simultaneous server |

### Code Inspection Evidence

| File/Function | Relevance |
|---|---|
| `crates/cli/src/app_cmd.rs:check_launch, load_app_config` | Validates the caller and resolves the config independently of the issue branch |
| `crates/daemon/src/app.rs:claim, running, is_free` | Product election, PID safety and wildcard listener detection |
| `crates/daemon/src/product_run.rs:find_product_run`, `crates/agents/src/prompt.rs` | Generated item can extend the discovery request alongside the embedded step |
| `dashboard/src/lib/count.ts:count` | Rejects fractional input before rounding, accepts zero so needs a positivity check |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---|---|---|---|---|
| crates/daemon/src/app.rs:App::env | Parallel test servers | transform | Replace unchecked scalar lookup with one reserved set for either path | crates/daemon/src/app.rs:71-103, 224-237 |
| crates/daemon/src/app.rs:PortClaims::assign | Claim lifetime | transform | Exclude every reserved number across roots until issue release, including before any bind | crates/daemon/src/app.rs:255-316, crates/daemon/tests/app.rs:92 |
| crates/daemon/src/app.rs:App::start | Reuse and errors | preserve | Reuse ready product, keep liveness, stop, cleanup, deadline and failure output | crates/daemon/src/app.rs:123-222, 239-251 |
| crates/daemon/src/owner.rs:preview | Primary port | preserve | First number remains the single check and preview address | crates/daemon/src/owner.rs:1298-1345, crates/daemon/src/product_run.rs:61-80 |
| crates/daemon/src/product_run.rs:commands_of | Suggestion independent of startup | transform | Carry evidence-based count even without a start check | crates/daemon/src/product_run.rs:84-96, 145-180, factory/steps/run-commands.md:11-49 |
| dashboard/src/components/RunChoice/RunChoice.tsx:runRequest | Editing both modes | transform | Both drafts and both request variants carry the count | dashboard/src/components/RunChoice/RunChoice.tsx:8-37, 80-135, dashboard/src/app/settings/ProductTask.tsx:15-64, dashboard/src/app/setup/RunView.tsx:190-216 |
| crates/server/src/setup.rs:settle_app | Count changes | transform | Compare commands separately and read the count at issue start | crates/server/src/settings.rs:732-747, crates/server/src/setup.rs:590-615, crates/daemon/src/app.rs:133-150 |

## Design

### Change Impact Map

Direct changes follow Implementation Path Mapping. Update affected Rust literals, generated consumers, dashboard fixtures and stories. Indirect consumers include setup checks, CLI tests, Slack and session previews. Keep launch authorization, item routing, process groups, repository scripts, data paths and preview eligibility unchanged.

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| App::port and env allocate on read | Read the working record for the environment | Yes | Remove the scalar file `apps/<issue>/port` and its getter |
| App::start and run | Same public signatures | No | Start returns primary, run returns child status |
| RunCommandsOutput, AppConfig and RunRequest | Add port_count | Yes | Missing means one, keep both runs tags |

### Architecture Overview

The daemon owns the issue allocation. `App` exposes it in the environment. Product startup and command execution both use it. The dashboard controls quantity, Oven Spring chooses numbers and the repository assigns server roles to positions.

### Data Flow

Repository evidence → lead answer → setup draft → saved app config ← Settings. Daemon config at issue start → working issue record → setup, foreground product and command environments. Primary → readiness, check result and preview.

### Integration Points List

| Integration Point | Location and Invocation | Old Implementation | New Implementation | Switching Method | Verification Method |
|---|---|---|---|---|---|
| Discovery | find_product_run files item | Startup only | Include test evidence | Extend generated body | Inspect request and consume answer |
| Owner save | Both PUTs call settle_app | Command choice | Choice and count | Extend shared field and conversion | Submit and reload |
| Issue start | schedule → apply_with | Save stage | Save stage and ports together | Extend IssueRecord | Inspect before first launch and after restart |
| Execution | App::run and App::start | Separate scalar reads | Read saved ports | Remove allocation from both | Overlap real processes |
| Issue end | release_issue | Remove working record after cleanup | Same removal ends reservation | Derive claim validity from record | Confirm reuse after release |

### Main Components

- Core owns the count default and permitted range. Move `APP_PORTS` to core config and re-export from daemon app for existing consumers including `crates/cli/tests/dashboard_int.rs`. Derive capacity from the range.
- ProductRun transports discovery, RunChoice edits it, and settle_app validates before checks or writes.
- PortClaims coordinates selection across roots. IssueRecord owns the result. App owns launch and environment construction.

### Selected Design

**Discovery and configuration.** Add one `port_count` because the repository alone may leave concurrency unclear and the owner can change it. Extend the generated run-commands item body in `product_run.rs` to explicitly supplement the step’s output example and environment description. Ask for the peak simultaneous product and test listeners from scripts, test fixtures, manifests, Compose or CI, counting a shared server once and taking the maximum across sequential suites. Include the count for any runs answer when supported, citing the evidence in reason. Omit it when unclear. Explain the list below for commands that need multiple ports. Keep the existing read-only discovery pass and `factory/` unchanged.

Carry the effective count through `found` independently of `commands_of`. Use it in the initial commands check, including resumed checks. Keep unknown editable and unanswered as unknown with one. Compare normalized setup/start/ready with the successfully checked commands in setup or current commands in Settings. A count-only edit needs no fetch or product launch. For new, changed or previously failed commands, check with the submitted count before writing. Nothing clears commands and skips the check. Count changes take effect at the next issue start, including for issues still queued. Count alone never settles setup.

**Issue start.** `begin_issue` queues work, possibly behind dependencies or the concurrency limit. In `issues.rs:apply_with`, when `sprint.rs:schedule` advances a queued issue through DependenciesMerged or DependencyLost, allocate before saving the new stage. The latter can file an exception launch. Use the validated `self.config.app.port_count` from the scheduling pass (`lib.rs:pass_parts`). Skip canceled work and keep an existing allocation through retries. A stop handling a failed start can report and retry it without launching a product or running tests.

**Selection and publication.** Keep the private per-user directory lock in `app.rs:PortClaims`. Move the directory and its numeric links from temporary storage to `<account-home>/Library/Application Support/ovenspring/ports` on macOS and `<account-home>/.local/state/ovenspring/ports` on Linux. A fresh daemon must see reservations even if temporary storage is empty and the owning daemon has yet to resume. A bind probe cannot see unbound numbers.

Use the platform defaults from `crates/store/src/lib.rs:state_base` with one fixed base per effective UID. Repository state still honors overrides. Independent allocators can have different `HOME`, `XDG_STATE_HOME` and `OVENSPRING_STATE_HOME` values (see also `crates/cli/tests/support/mod.rs`), so derive the absolute account home from [nix User::from_uid](https://docs.rs/nix/0.30.1/nix/unistd/struct.User.html#method.from_uid) using the existing effective UID and the returned `dir`. Add `nix` 0.30.1 with the `user` feature for this safe lookup under the workspace unsafe-code ban. Only the daemon and setup check need pool access. Create missing parents and retain the 0700 directory and ownership checks. Fail allocation on missing account, invalid home or directory error. Never fall back to a separate pool.

1. Under that lock, scan the existing numeric links. An issue link reserves its number if the target working record lists it. Remove links to missing records or numbers absent from the record. Treat unreadable foreign records as occupied. Read only the ports field, once per distinct target per scan. Setup checks use the lock target described below.
2. Walk `APP_PORTS` once in ascending order, skipping reservations and requiring `is_free` (connect and bind, including wildcard listeners; a connection left unanswered for 250 ms counts as occupied). Stop at the requested count. Gaps are allowed. Close probes immediately. Exhaustion publishes nothing.
3. Link each selected number to the canonical working record path, then save `ports` with the starting stage in the existing atomic `save_issue`. Release the directory lock before tracker calls, filings or launches. A failure before rename leaves the queued record unchanged. The next scan discards any unpublished links by the same membership rule. After rename, reconciliation sees the complete allocation even if filing was interrupted.

**Use and release.** Read the working record through `records::live_issue` for the authorized issue. Pass the saved list through start, setup, shell and command environment construction. A fresh CLI config load still resolves launch commands from the owner checkout. It cannot select, resize or replace ports. Issue commands and previews never acquire the selection lock. No command lifetime tracking, per-mode directory, separately saved port file or release operation is needed. The existing end-of-issue removal of the working record makes its numbers reclaimable. History never owns claims.

**Product startup.** `App::launch` writes `app.pid` and `App::stop` removes it. A spontaneous exit releases the inherited stdin lock but can leave that PID behind. Serialize election and PID inspection by exclusively locking the existing `apps/<issue>` directory with the same file locking primitive as PortClaims. This local guard keeps a contender from pairing a previous PID with a new starter’s lock. No agent needs to inspect processes with `ps`.

1. Under the directory guard, if `running()` sees no exclusive product lock, remove the stale PID **before** trying `App::claim`. Ignore only a missing PID file. Only a successful exclusive claim elects a starter. Release the guard with the winner holding `app.lock`. Retry brief lock contention outside the guard within the existing deadline.
2. Only the winner runs setup. Reject an occupied primary with `is_free` before setup and recheck before spawn if setup ran. Keep the issue allocation intact on failure. Under the directory guard, spawn with the inherited lock and publish the child PID before releasing the guard. This prevents a late PID write from crossing a subsequent election. Use the same guard in stop for the live-lock check, PID-based group stop and removal. A missing PID during setup authorizes no signal.
3. Under the guard, a contender seeing an exclusive lock without a published PID retries. With a PID and live lock, probe readiness outside the guard. Before accepting success confirm under the guard that the same PID is still published and the exclusive lock remains held. Retry election on turnover. Keep the launching caller’s liveness check before readiness, exit failure, timeout and log tails. Neither a dependent command nor a preview may proceed on a listener alone. Tests alone skip product startup. Repository processes bind their own sockets.

**Setup and Settings checks.** `product_run.rs:check` runs outside any issue and can overlap issues in another checkout. Keep its stop, start, stop sequence. For this one-shot start, take the pool lock and try the setup directory guard and exclusive app claim in that order, clearing stale PID state as in Product startup. Release the guard after election. A live setup check cannot be reused by another check. Retry contention outside the pool lock within the startup deadline. Once elected, discard old links to this exact setup lock before selection, since the previous check has ended. Select the submitted count from the same pool. Link those numbers to the canonical `apps/setup/app.lock`, using the existing `lock_held` rule for this target. Release the pool lock before setup. Pass the selected list directly through the same launch and readiness path, transferring the app lock as today. A failed check or stop leaves links reclaimable once the lock is free. Return only the primary in RunCheck. No issue record for setup.

**Environment.** A scalar cannot convey several numbers. Document splitting the ordered list on commas and assigning one position per simultaneous listener. Reserve index zero for the product primary when present. Tests alone can use every position. Repository code coordinates roles within the issue.

### Data Contracts

- `port_count` is an unsigned whole number from 1 through 12,768 inclusive. Use one core validation rule for config load, lead output and both request variants before side effects. Use the same default of 1 for serde omission and Rust construction including unanswered discovery. Use u32 on input so out-of-range whole numbers within the dashboard parser’s domain get a field error. Keep the default omitted on AppConfig serialization to avoid adding a setting to existing files. Seed Settings with 1 when absent. Preserve strict unknown-key and runs-specific field rules. A present invalid number is an error.
- Keep `RunCommandsOutput.reason` required.
- Setup and Settings share the strict `RunRequest` bodies in Field Propagation Map. Both accept optional `port_count` on input. Only `runs:"commands"` accepts command fields. It requires a nonblank `start` string and accepts strings for `setup` and `ready`. Either optional field may be omitted or null. Trim commands and convert blank optional values to None. `RunRequest::Nothing` becomes a struct variant carrying the count.
- The reservation accepts a validated count and an issue anchored at its state root. Return exactly that many unique numbers or an error. Keep `OVENSPRING_DATA_DIR`, working directory, inherited command streams, exit status and launch checks.

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|---|---|---|---|---|---|
| port_count | Lead JSON → product-run.json found → GET /api/v1/setup run.found | transformed | `"port_count":3` | Default absent to 1, validate integer range | Same nested snake_case field through all runs values |
| port_count | Both forms → PUT /api/v1/setup/run or /api/v1/settings/app | transformed | `{"runs":"nothing","port_count":2}` or `{"runs":"commands","setup":null,"start":"run","ready":null,"port_count":3}` | Tagged JSON, default absent to 1 | Always send validated number from UI |
| port_count | AppConfig → .ovenspring/config.toml → CLI, daemon and Settings | transformed | `port_count = 3` under [app], JSON `config.app.port_count` number when above one | Same range and default | Keep absent [app] unsettled |
| ports | IssueRecord → `issues/<key>.json` → App | transformed | `"ports":[20001,20004,20007]` | Strictly increasing, nonempty in-range u16 array for execution. Missing defaults to empty before start, omitted when empty | Reject missing or invalid execution allocation. Never compare length to later config |
| Claims | `<account state default>/ovenspring/ports/<decimal>` (Selection and publication) → owner | transformed | Absolute symlink to `issues/<key>.json` or setup `app.lock` | Membership for issues, held exclusive lock for setup | Identical keys in separate roots remain distinct |
| OVENSPRING_PORTS | App → setup, start and command | transformed | `20001,20004,20007` or `20001` | Split ASCII commas, parse decimal numbers in order | Override inherited value |
| PORT | Same children, readiness and preview | preserved | `20001` | First value as decimal, literal $PORT replacement for URL, otherwise TCP loopback | Check and preview return only the primary |

### State Transitions and Invariants

Queued without ports → started with the complete set → unchanged through command exits, app stops, daemon and machine restarts, holds and sprint carry-over → released on working record removal after merge or drop. `flow.rs:Stage::has_ended` distinguishes these endings from Held. Deferred cleanup keeps the reservation until launches and previews have been dealt with. A later run of the same key starts afresh.

### UI Error State Design

| Component / Screen | Loading | Empty | Error | Partial |
|---|---|---|---|---|
| RunView | Keep discovery and check progress | Default count to 1 | Show count refusal at Field, retain start/check/request channels | Unknown still seeds count |
| ProductTask | Use saving feedback for count alone, checking for changed commands | Seed effective config | Route app.port_count through task field focus | Retain edits on refusal |

### Client State Design

Keep a string in RunDraft. Render one labeled “Ports per issue” Field outside the radio options with numeric input mode, explaining simultaneous product and test servers, the list and primary. In Settings say the count applies only to issues that start after the change. Preserve edits across mode switches. Seed once per found answer or saved config, reset through existing cancel and successful save. Keep existing command edit tracking separate from count changes. Include count in Settings dirty comparison even for invalid drafts. Use `count(text, false)` and reject blank, invalid or zero locally. Route over-capacity errors from the server to the same field. Keep the draft accessible in both themes and keyboard order.

### UI Action - API Contract Mapping

Continue and Save use the respective PUTs in Field Propagation Map. Preserve setup progression and Settings refresh on success. Only announce a start check when one is required. On refusal keep the saved configuration and show the field or check failure.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| Count | 0 or above capacity | Core validation | Reject before check or save, use app.port_count for form errors | Correct the count |
| Allocation | Insufficient free values or file failure | Reservation | Report requested count and range on exhaustion, preserve I/O cause. Use schedule’s existing settle path (stops.rs) or RunCheck::Failed | No partial start |
| Startup | Missing allocation, occupied primary, setup failure, exit or timeout | Existing setup, liveness and 60 s wait | Report the cause, preserve output tails and check failure | No dependent command or failed save committed |

### Existing Data and Work at Upgrade

Missing count works without editing configuration or repeating settled setup. Ignore obsolete scalar files. A pre-change working record without ports can be read but cannot run an app command or preview until a new run starts. The product-wide PRD excludes earlier runtime state compatibility. No mixed-binary coordination protocol is added.

## Security Considerations

Keep active-item and worktree authorization, owner checkout config resolution, local dashboard write checks and private UID-owned claim directory validation. Use validated numbers only for claim names and environment values. Read foreign targets only for allocation membership or setup lock status. Unlink stale entries only inside the private claim directory. Never log environment contents or credentials. Keep agent discovery limited to repository evidence and existing command checks.

## Test Boundaries

### Mock Boundary Decisions

Use real files, process locks, loopback, CLI launch checks and repository config. Use existing dashboard network handlers for form interactions and scripted agent answers for transport. Neither proves live discovery accuracy.

### Data Layer Testing Strategy

Use temporary state roots with real TOML and JSON, including `IssueRecord` in `crates/daemon/src/issues.rs` and the store’s atomic record writes. No database.

### Integration Verification Points

- `crates/cli/tests/app_int.rs` owns parallel server identity. Keep its single-port, authorization, exit and teardown coverage.
- Use `crates/cli/tests/sprint_int.rs` and `issue_cleanup_int.rs` for actual scheduling and release. Observe no assignment while queued, unchanged numbers after restart and held carry-over, and reclamation after release. At the allocator boundary in `app.rs`, use a disposable account home and separate scratch and repository directories. In a constrained pool reserve the first two free values for A. Close all allocators and discard the fixture’s temporary storage, retaining only persistent account and repository state. Reopen through the production path builder with the same fixture account home and allocate for the same issue key in a different state root before A resumes or binds. Require disjoint values, then resume A and observe its original pair. Verify the links reside under the account state default independently of environment overrides. Leave the real account pool intact. Exhaustion must leave no partial start. Include a temporary product check competing for that pool.
- In `crates/daemon/tests/app.rs` and `app.rs`, replace the gated product claim test and saved-port replacement cases with the above allocation proof and rejection of an occupied primary. Leave a stale PID after product exit and bind a wildcard listener there. Pause the winner inside election with the directory guard held and the stale PID still present. Drive a second start to contention, then release the winner. Both must reject the conflict without launching, running a dependent command or returning a preview address. Use the same contention boundary to verify that a held startup lock before PID publication cannot authorize reuse. Keep product reuse, failure, stop and inherited-lock retry coverage. Observe contention directly instead of waiting for creation of a port file. Remove tests tied solely to the old scalar getter or process-based issue claims.
- `crates/agents/tests/outputs.rs` and `crates/cli/tests/sprint_int.rs` cover output validation and persisted discovery including nothing, commands and missing count. Inspect the actual generated request alongside the embedded step against a repository with two simultaneous test servers and one with ambiguous evidence. Expect two and omission respectively.
- `RunView.stories.tsx` and `SettingsView.stories.tsx` exercise suggested and default counts, editing across modes, refusal and submitted payloads. `crates/cli/tests/dashboard_int.rs` verifies save and reload, count-only save without fetch, failed check preserving config and effective child count. Retain channel, DM and session preview tests with default count. Update those fixtures and `app_int.rs` to start issues through the daemon and compare with the working record instead of reading the deleted scalar file.

## Verification Strategy

### Correctness Proof Method

L1 through the CLI with real listeners, L2 for lifecycle, discovery, dashboard and configuration boundaries, L3 for build and generated contract consistency. Use bounded barriers and cleanup on failure, including the existing test PID watcher for foreground product fixtures.

### Early Verification Point

First prove the scheduler-to-command path. Start two issues with `nothing_to_run = true` and count two. Before any app call, require two disjoint pairs in their working records. Change the configured count to one. Start a third issue and require a single distinct number. Run the original two issues concurrently through `app run`. Gate both children after reading the environment and before either binds. Require the original four values in recorded order, release both, bind every value and fetch distinct issue-and-slot responses while both remain active. Repeat with a foreground product serving the primary and tests serving the extra port. A changed allocation, collision, wrong response or serialized wait invalidates the reservation design. Correct it before relying on the dashboard wiring.

### Output Comparison

| Comparison input | Expected output fields | Diff method and pipeline coverage |
|---|---|---|
| Same legacy command config with 20001 the first available port | PORT=20001, list=20001, same data path, readiness URL and preview primary | Compare child captures, probe and preview against the seeded value in an isolated fixture. In shared tests compare against the actual allocated primary. Repeat start keeps PID and setup runs once |
| Same discovery with no count, blank optional commands | Draft 1, saved effective 1, blank fields absent, one supplied value | Compare found, draft, request, parsed TOML and child environment field by field |
| Same mode throughout, discovery 2, owner edits to 3 then Settings to 2 | 2 suggested, 3 saved and supplied, existing issue keeps all 3 even on product restart, next issue gets 2 | Compare both PUTs, reloads, setup/start captures and command lists by position |

## Design Boundaries

The repository maps positions to services and manages test servers within its command. Oven Spring coordinates its own issues under the same user, including separate repository roots. It cannot prevent an unrelated program from binding a number after a probe. No extra readiness URLs, preview endpoints, setup steps or background allocator.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|---|---|---|---|
| Discovery mistakes sequential suites for concurrent servers | Excess or insufficient ports | Repository-dependent | Ask for evidence of overlap and expose the editable count in setup and Settings |
| Many held issues occupy the pool | New issues may wait | Depends on configured counts and holds | Surface exhaustion through issue start and release at final cleanup |
