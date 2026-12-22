# Ports for parallel issues Design Document

## Overview

Give each issue an ordered set of TCP ports for each execution mode in use. Commands that run against the product share its set. Reserve the numbers before handing them to repository code, including when tests start every server. Keep the first number as `PORT`.

## Background and Context

### Prerequisite Documents

Paths below are relative to `docs/`.

- `prd/sprint-management-prd.md` AC-016, AC-129–131 and Success Criteria govern concurrency, setup and compatibility. The owner’s GH-241 answer (202) counts all simultaneous servers and assigns use of the values to repository code.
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

- [x] The CLI waits on the command and reloads the owner’s config each invocation. Evidence — `crates/cli/src/app_cmd.rs:run`, `crates/daemon/src/app.rs:App::run`. A local guard covers the wait. Confirmed Yes.
- [x] A foreground product retains its exclusive lock through stdin after its starter exits. Evidence — `App::launch`, `crates/cli/tests/app_int.rs:an_agent_runs_its_check_against_its_own_issues_app`, `crates/daemon/tests/app.rs:starting_a_running_app_again_keeps_its_port_and_runs_setup_once`. Keep that transfer. Confirmed Yes.
- [x] The current file API distinguishes shared and exclusive holders through conflicting lock attempts. Evidence — `App::claim`, `lock_held` and the inherited shared lock test in `app.rs`. Probe command users with an exclusive attempt. Confirmed Yes.

#### Quality Assurance Mechanisms

- [x] Adopted — `crates/server/src/types.rs` exports and compares `dashboard/src/api/types.gen.ts`. Regenerate with `OVENSPRING_WRITE_TYPES=1 cargo test -p ovenspring-server`, then verify without the variable.
- [x] Adopted — `lefthook.yml`, `.github/workflows/ci.yml` and `dashboard/package.json` cover Rust formatting, strict Clippy, workspace tests and release build, dashboard checks including Biome, unused exports, types, build, Vitest and Playwright. No gate changes.

### Problem to Solve

The Parallel test servers and Claim lifetime rows below expose the gap. A free socket at selection time says nothing about another issue preparing to bind it. A product may also keep running after the selecting command exits.

### Requirements

#### Functional Requirements

Supply all simultaneous servers, suggest and edit the count in the existing flow, and keep single-port projects usable unchanged (AC-129–131).

#### Non-Functional Requirements

Preserve concurrent execution up to available capacity (sprint PRD Scalability). Serialize selection only. Keep the existing same-user, local TCP scope of `PortClaims`.

## Acceptance Criteria (AC) - EARS Format

- [ ] **While** two issues overlap, each shall get its configured number of distinct ports and reach its own servers on every supplied value, including tests alone and product plus tests (AC-129).
- [ ] **If** a complete set cannot be supplied, **then** the invocation shall report failure before starting any dependent process (AC-129).
- [ ] **When** setup finds evidence of simultaneous servers, it shall offer their count in either run mode. **If** the evidence is insufficient, **then** setup shall allow continuation with one without a port decision (AC-130).
- [ ] **When** the owner saves a valid override in setup or Settings, new commands and new product starts shall receive that count without disrupting existing consumers (AC-130).
- [ ] **When** a project omits the count, its existing single-`PORT` commands, readiness and eligible preview shall work unchanged (AC-131).

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|---|---|---|
| Existing | `crates/core/src/{config,output}.rs` | Count, range and validation |
| Existing | `crates/daemon/src/{app,product_run}.rs` | Allocation, consumption and discovery |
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
| crates/daemon/src/app.rs:PortClaims::assign | Claim lifetime | transform | Retain claims during setup, product or command use across roots | crates/daemon/src/app.rs:255-316, crates/daemon/tests/app.rs:92 |
| crates/daemon/src/app.rs:App::start | Reuse and errors | preserve | Reuse ready product, keep liveness, stop, cleanup, deadline and failure output | crates/daemon/src/app.rs:123-222, 239-251 |
| crates/daemon/src/owner.rs:preview | Primary port | preserve | First number remains the single check and preview address | crates/daemon/src/owner.rs:1298-1345, crates/daemon/src/product_run.rs:61-80 |
| crates/daemon/src/product_run.rs:commands_of | Suggestion independent of startup | transform | Carry evidence-based count even without a start check | crates/daemon/src/product_run.rs:84-96, 145-180, factory/steps/run-commands.md:11-49 |
| dashboard/src/components/RunChoice/RunChoice.tsx:runRequest | Editing both modes | transform | Both drafts and both request variants carry the count | dashboard/src/components/RunChoice/RunChoice.tsx:8-37, 80-135, dashboard/src/app/settings/ProductTask.tsx:15-64, dashboard/src/app/setup/RunView.tsx:190-216 |
| crates/server/src/setup.rs:settle_app | Count changes | transform | Compare commands separately and apply count to new consumers | crates/server/src/settings.rs:732-747, crates/server/src/setup.rs:590-615, crates/daemon/src/app.rs:133-150 |

## Design

### Change Impact Map

Direct changes follow Implementation Path Mapping. Update affected Rust literals, generated consumers, dashboard fixtures and stories. Indirect consumers include setup checks, CLI tests, Slack and session previews. Keep launch authorization, item routing, process groups, repository scripts, data paths and preview eligibility unchanged.

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|---|---|---|---|
| App::port and env allocate on read | Private reservation supplies environment | Yes | Remove independent allocation. Replace test-only port calls with observed start or recorded values |
| App::start and run | Same public signatures | No | Start returns primary, run returns child status |
| RunCommandsOutput, AppConfig and RunRequest | Add port_count | Yes | Missing means one, keep both runs tags |

### Architecture Overview

`App` owns the issue environment. Product startup and command execution both use it. The dashboard controls quantity, Oven Spring chooses numbers and the repository assigns server roles to positions.

### Data Flow

Repository evidence → lead answer → setup draft → saved app config ← Settings. Config → issue reservation → setup, foreground product and command environments. Primary → readiness, check result and preview.

### Integration Points List

| Integration Point | Location and Invocation | Old Implementation | New Implementation | Switching Method | Verification Method |
|---|---|---|---|---|---|
| Discovery | find_product_run files item | Startup only | Include test evidence | Extend generated body | Inspect request and consume answer |
| Owner save | Both PUTs call settle_app | Command choice | Choice and count | Extend shared field and conversion | Submit and reload |
| Execution | App::run and App::start | Separate scalar reads | Same reservation operation | Replace reads in place | Overlap real processes |

### Main Components

- Core owns the count default and permitted range. Move `APP_PORTS` to core config and re-export from daemon app for existing consumers including `crates/cli/tests/dashboard_int.rs`. Derive capacity from the range.
- ProductRun transports discovery, RunChoice edits it, and settle_app validates before checks or writes.
- PortClaims coordinates across roots. App owns lifetime, launch and environment construction.

### Selected Design

**Discovery and configuration.** Add one `port_count` because the repository alone may leave concurrency unclear and the owner can change it. Extend the generated run-commands item body in `product_run.rs` to explicitly supplement the step’s output example and environment description. Ask for the peak simultaneous product and test listeners from scripts, test fixtures, manifests, Compose or CI, counting a shared server once and taking the maximum across sequential suites. Include the count for any runs answer when supported, citing the evidence in reason. Omit it when unclear. Explain the list below for commands that need multiple ports. Keep the existing read-only discovery pass and `factory/` unchanged.

Carry the effective count through `found` independently of `commands_of`. Use it in the initial commands check, including resumed checks. Keep unknown editable and unanswered as unknown with one. Compare normalized setup/start/ready with the successfully checked commands in setup or current commands in Settings. A count-only edit needs no fetch or product launch. For new, changed or previously failed commands, check with the submitted count before writing. Nothing clears commands and skips the check. A running issue product keeps its ports until it exits. Count alone never settles setup.

**Reservation.** Use the same allocator and per-user pool for both modes. Choose the reservation directory from the invocation’s loaded config. With a start command, use `apps/<issue>/` for the product and commands against it. Without one, use `apps/<issue>/tests/` for port state only. Settings can clear the start command while the product still holds its primary and may yet bind other slots (Count changes). Separate directories let the two modes overlap in either order without sharing any slots or stopping existing work. Keep the same issue data directory.

Each reservation directory has an ordered list in `port` and a shared `commands.lock`. Each number’s claim points to that directory’s canonical `app.lock`, which serves only as an owner identifier for tests alone. Product lock ownership drives readiness and PID-based stop, so commands need their own lifetime signal. A single shared command file covers overlapping callers without PID records or explicit release messages.

1. Enter through one reservation operation for both public calls. Create the reservation directory and lock files without replacing their inodes. Under the existing private per-user directory lock, determine prior activity **before** acquiring this caller’s guard. For each owner, first try a nonblocking exclusive lock on a separate open of `commands.lock`. Contention establishes activity immediately. Only if commands are idle, probe `app.lock` with the existing shared probe. The directory lock prevents new command guards during the scan. Any starter that has already released its guard must have transferred ownership to the product for that product to remain live. Sampling the product first could miss this handoff entirely. Drop successful probes immediately. Missing means idle for that lock, contention means held. Propagate own I/O failures. Cache the decision per canonical owner during this scan.
2. Keep every claim of an active owner, including self. Self means the selected reservation directory only. Exclude all active claims of the other mode even for the same issue. Treat inaccessible foreign owners as occupied. Prune only idle owners. For an idle reservation, prefer saved in-range values still available, then scan 20000–32767 once, excluding claims and prior picks and applying the existing bind plus connect check. For active self, read and verify the ordered list against own claims. Never probe away a live slot. Append free values if the requested count grew. For a decrease give the new caller the requested prefix and retain the full reservation until idle. This preserves all positions seen by older processes without restarting a preview or tracking individual slot users.
3. Select the complete set before publishing. Create new links under the directory lock, then replace the list by same-directory temporary write and rename when changed. On error remove only links added by this attempt and propagate failure. A later scan can prune idle leftovers. An extra own link absent from a valid active list stays unavailable until idle. Missing claims for an active list or an unreadable active list fail closed.
4. Acquire a fresh shared command guard under the directory lock for **every** reservation, including direct starts through readiness. Release the directory lock before setup, waits or child execution. Keep the guard and immutable prefix together in the caller through command completion or start return. Use that snapshot for all environment construction. The guard bridges selection and product election even if the previous product exits.
5. For configured starts, run the existing exclusive app.lock election with the snapshot. Only the winner runs setup and transfers app.lock to the product as stdin. Contenders retry a briefly unavailable lock and reuse only a live, answering product. Check liveness before accepting readiness. Never start a product for tests alone. After the starter returns, the product lock keeps the claims live independently. Command guards drop on return including errors. Stop and cleanup retain the Reuse and errors behavior.

**Environment.** Add a single ordered list variable because a scalar cannot convey the additional numbers. Noncontiguous picks can use available capacity without requiring adjacent free ports. The list includes the primary so repository code can iterate it in either mode. Document splitting on commas, using index zero for the product when running against it and subsequent indices for additional simultaneous servers. With tests alone all positions including index zero are available to tests, even after switching away from a still-running product.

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
| Assignment | PortClaims → port in the selected reservation directory | transformed | One decimal number per line, LF terminated | Parse ordered distinct in-range u16 values | One remains scalar-compatible |
| Claims | /tmp/ovenspring-ports-<uid>/<decimal> → owner | preserved | Absolute symlink to the selected directory’s canonical app.lock | Probe sibling commands.lock first as in Reservation step 1 | Identical keys in separate roots remain distinct |
| OVENSPRING_PORTS | App → setup, start and command | transformed | `20001,20004,20007` or `20001` | Split ASCII commas, parse decimal numbers in order | Override inherited value |
| PORT | Same children, readiness and preview | preserved | `20001` | First value as decimal, literal $PORT replacement for URL, otherwise TCP loopback | Check and preview return only the primary |

### State Transitions and Invariants

Per reservation directory, idle → reserved before setup or execution → command and/or product active → idle when both locks are free. The next selection reclaims idle links and rechecks saved numbers. During continuous use the reserved list can only grow. No two active owners share a number. Switching modes selects the other directory immediately. Each set becomes reclaimable independently. Existing consumers keep their environment across saves. A running product sees count changes at its next start.

### UI Error State Design

| Component / Screen | Loading | Empty | Error | Partial |
|---|---|---|---|---|
| RunView | Keep discovery and check progress | Default count to 1 | Show count refusal at Field, retain start/check/request channels | Unknown still seeds count |
| ProductTask | Use saving feedback for count alone, checking for changed commands | Seed effective config | Route app.port_count through task field focus | Retain edits on refusal |

### Client State Design

Keep a string in RunDraft. Render one labeled “Ports per issue” Field outside the radio options with numeric input mode, explaining simultaneous product and test servers, the list and primary. In Settings explain when changes apply. Preserve edits across mode switches. Seed once per found answer or saved config, reset through existing cancel and successful save. Keep existing command edit tracking separate from count changes. Include count in Settings dirty comparison even for invalid drafts. Use `count(text, false)` and reject blank, invalid or zero locally. Route over-capacity errors from the server to the same field. Keep the draft accessible in both themes and keyboard order.

### UI Action - API Contract Mapping

Continue and Save use the respective PUTs in Field Propagation Map. Preserve setup progression and Settings refresh on success. Only announce a start check when one is required. On refusal keep the saved configuration and show the field or check failure.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---|---|---|---|---|
| Count | 0 or above capacity | Core validation | Reject before check or save, use app.port_count for form errors | Correct the count |
| Allocation | Insufficient free values or file failure | Reservation | Return AppError with requested count and range on exhaustion, preserve I/O cause | No partial launch |
| Startup | Setup fails, process exits or misses readiness | Existing setup, liveness and 60 s wait | Preserve output tails and check failure, release caller guard | No dependent command or failed save committed |

### Existing Data and Work at Upgrade

Missing count works without editing configuration or repeating settled setup. A previous in-range decimal in the issue root remains a one-entry hint for product starts. Tests alone can start with no saved hint. Preserve product lock and primary behavior. The product-wide PRD excludes a general earlier-state migration. No mixed-binary coordination protocol is added.

## Security Considerations

Keep active-item and worktree authorization, owner checkout config resolution, local dashboard write checks and private UID-owned claim directory validation. Use validated numbers only for claim names and environment values. Inspect foreign targets only for liveness, unlink stale entries only inside the private claim directory. Never log environment contents or credentials. Keep agent discovery limited to repository evidence and existing command checks.

## Test Boundaries

### Mock Boundary Decisions

Use real files, process locks, loopback, CLI launch checks and repository config. Use existing dashboard network handlers for form interactions and scripted agent answers for transport. Neither proves live discovery accuracy.

### Data Layer Testing Strategy

No database. Use temporary state roots and real TOML and JSON round trips against the core and server definitions above.

### Integration Verification Points

- `crates/cli/tests/app_int.rs` owns parallel server identity. Keep its single-port, authorization, exit and teardown coverage.
- `crates/daemon/tests/app.rs` and `app.rs` own lifecycle. Extend the gated setup case across roots with the same key. Force a competing saved pick for an unbound secondary slot after product exit with command live. Also pause a direct start after reservation and before election. Seed the competitor’s saved pick with the starter’s unbound secondary. Pause the competing scan after its first probe of this owner returns and releases any probe lock, let the starter win election, serve the primary and return, then resume selection. The competitor must skip the unbound secondary and the next command against the live product must recover that same slot. Verify reuse after release, stable prefix across count changes, occupied idle replacement and failure before launch on insufficient capacity using a constrained selection fixture. Preserve inherited-lock retry and wildcard checks.
- `crates/agents/tests/outputs.rs` and `crates/cli/tests/sprint_int.rs` cover output validation and persisted discovery including nothing, commands and missing count. Inspect the actual generated request alongside the embedded step against a repository with two simultaneous test servers and one with ambiguous evidence. Expect two and omission respectively.
- `RunView.stories.tsx` and `SettingsView.stories.tsx` exercise suggested and default counts, editing across modes, refusal and submitted payloads. `crates/cli/tests/dashboard_int.rs` verifies save and reload, count-only save without fetch, failed check preserving config and effective child count. With a product serving its primary and a second slot still unbound, save Nothing with count two. Run `app run` for that issue and bind both supplied values, including `PORT` at index zero. Require two distinct values outside the product’s entire set and verify the original product still answers on its primary. Retain channel, DM and session preview tests with default count.

## Verification Strategy

### Correctness Proof Method

L1 through the CLI with real listeners, L2 for lifecycle, discovery, dashboard and configuration boundaries, L3 for build and generated contract consistency. Use bounded barriers and cleanup on failure, including the existing test PID watcher for foreground product fixtures.

### Early Verification Point

First implement the config-to-command path. Run two active issues with `nothing_to_run = true` and count two. Gate both children after reading the environment and before either binds. Require four distinct values, release both, bind every value and fetch distinct issue-and-slot responses while both remain active. Repeat with a foreground product serving the primary and tests serving the extra port. A collision, wrong response or serialized wait invalidates the reservation design. Correct it before relying on the dashboard wiring.

### Output Comparison

| Comparison input | Expected output fields | Diff method and pipeline coverage |
|---|---|---|
| Same legacy command config and free saved 20001 | PORT=20001, list=20001, same data path, readiness URL and preview primary | Compare child captures, probe and preview against the seeded value in an isolated fixture. In shared tests compare against the actual allocated primary. Repeat start keeps PID and setup runs once |
| Same discovery with no count, blank optional commands | Draft 1, saved effective 1, blank fields absent, one supplied value | Compare found, draft, request, parsed TOML and child environment field by field |
| Same mode throughout, discovery 2, owner edits to 3 then Settings to 2 | 2 suggested, 3 saved and supplied, next command gets first 2, live users retain prior values | Compare both PUTs, reloads, setup/start captures and command lists by position |

## Design Boundaries

The repository maps positions to services and manages test servers within its command. Oven Spring coordinates its own issues under the same user, including separate repository roots. It cannot prevent an unrelated program from binding a number after a probe. No extra readiness URLs, preview endpoints, setup steps or background allocator.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|---|---|---|---|
| Discovery mistakes sequential suites for concurrent servers | Excess or insufficient ports | Repository-dependent | Ask for evidence of overlap and expose the editable count in setup and Settings |
| A smaller count leaves previously supplied numbers reserved while a product lives | Less capacity for other issues | Only after a decrease during use | Protect existing consumers, reclaim on idle and report exhaustion explicitly |
