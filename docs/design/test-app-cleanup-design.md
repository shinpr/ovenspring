# Test App Cleanup Design Document

## Overview

When someone stops a run of the CLI integration tests with Ctrl-C while a test app is up, the test app (the `tests/support/serve` server, or the shell loop in `issue_cleanup_int` that waits to start it) keeps running. This design makes every test app start command end on its own once the test process that built it is gone. A passing, failing, or interrupted run then leaves none of them running. The change is limited to the test harness. How the product starts and stops apps stays the same.

## Background and Context

### Prerequisite Documents

- `docs/design/issue-cleanup-design.md` (Change Impact Map, `app.rs` row; Selected Design on `release_issue`): each issue app runs in a process group of its own, and the product stops it by group. This design keeps that product behavior and works around it only in test code.
- No PRD or ADR governs the test harness. `docs/prd/oven-spring-product-wide-prd.md` and ADR-0001…0007 cover product behavior, and this design leaves all of it as it is.

### External Resources Used

N/A. No external resource is involved.

### Requirement Convergence

Source: `outputs/20261203-100638-requirements-GH-80.json` (convergence record; no PRD).

- **Outcome**: A run of Oven Spring's CLI integration tests leaves none of the test app servers it started running, including a run stopped with Ctrl-C (SIGINT to `cargo test`'s process group) while an app server is up.
- **Requirements**:
  - (current-state) A run that passes leaves no test app server running. Owner: "A full `cargo test --workspace` that ran to the end and passed left none."
  - (desired-future) A run interrupted by SIGINT to the whole process group of `cargo test` while an app server is up leaves neither the `tests/support/serve` server nor a start command still waiting to start it (the `issue_cleanup_int` wait loop). Source: the owner's reproduction (`sources/answers/GH-80-spec-99.md`) and the sprint purpose.
- **Non-Goals**: None stated.
- **Left open by the owner**: None.

### Standards and Assumptions

#### Applicable Standards
- [x] `unsafe_code = forbid`, edition 2024 (no `std::env::set_var`, no unsafe signal APIs) `[explicit]` - Source: `Cargo.toml:7,12`
- [x] Clippy pedantic with `-D warnings` over all targets. Test files allow `unwrap`/`expect`/`panic`/`indexing_slicing` through their `cfg_attr` header `[explicit]` - Source: `Cargo.toml:11-18`, `.github/workflows/ci.yml`, header of each `crates/cli/tests/*_int.rs`
- [x] CI runs on `ubuntu-latest` and `macos-latest`. Any process-watching mechanism works on both (no `/proc`, no `PR_SET_PDEATHSIG`) `[explicit]` - Source: `.github/workflows/ci.yml:15`
- [x] Test start commands come from `support::serve`, and test-side wait loops carry their own end condition so a failed test leaves nothing running `[implicit]` - Evidence: `crates/cli/tests/support/mod.rs:21-26`; `crates/cli/tests/issue_cleanup_int.rs:1270-1277`, `issue_record_lifetime_int.rs:614-620` - Confirmed: Yes
- [x] Re-running a test's own binary in a child process (`current_exe`, `<test> --exact --nocapture --test-threads=1`, a phase or root env var, `Env::reopen`, output to a file under the test's directory) to observe what happens when a test process dies. The child stays in the caller's process group, so a terminal's Ctrl-C reaches it as well `[implicit]` - Evidence: `crates/cli/tests/issue_cleanup_int.rs:1315-1352, 1425-1440, 1500-1536` - Confirmed: Yes

#### Assumed Behaviors
- [x] A terminal Ctrl-C (SIGINT to `cargo test`'s foreground process group) ends the test binary without running `Drop`, and does not reach an app, because `App::launch` gives each app a process group of its own. - Evidence: `crates/daemon/src/app.rs:185`; `crates/cli/tests/support/mod.rs:577-634`; the owner's reproduction in `sources/answers/GH-80-spec-99.md` - Design effect: this is the cause the design addresses - Confirmed: Yes
- [x] Every test app start command embeds `support::serve`, which runs inside the test binary (never inside an `ovenspring` subprocess), so `std::process::id()` taken there is the pid of the test binary that owns the run. - Evidence: callers at `app_int.rs:24`, `owner_channel_int.rs:568`, `issue_cleanup_int.rs:679`, `dashboard_int.rs:663`, `github_account_int.rs:315`, `sprint_int.rs:1527,1583`; the only other start-command shape is `gated_app` (`issue_cleanup_int.rs:674-686`) - Design effect: if a start command were built elsewhere, that command would need the same check - Confirmed: Yes
- [x] An app outlives the `ovenspring app run` process that started it, on purpose, so the watched process must be the test binary and not the app's parent. - Evidence: `crates/cli/tests/app_int.rs:57-92, 120-140` - Design effect: rules out watching the parent pid - Confirmed: Yes
- [x] Once a test binary has ended and been reaped, `kill -0 <pid>` and Python's `os.kill(pid, 0)` fail with "no such process". Its reaper is `cargo`, a regression test's outer process (`wait()`), or init/launchd once the parent has also ended. - Evidence: POSIX `kill(2)`; the outer test in this design calls `wait()` before its assertion - Design effect: none. The Selected Design holds whichever process reaps it - Confirmed: Yes

#### Quality Assurance Mechanisms
- [ ] `cargo test --workspace` (Linux, macOS) — Enforces: all CLI integration tests, including the two new regression tests — Config: `.github/workflows/ci.yml` — Covers: `crates/cli/tests/**` — Status: `adopted`
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings` — Enforces: lint on the new test code — Config: `Cargo.toml:11-18` — Covers: project-wide — Status: `adopted`
- [ ] `cargo fmt --check` — Enforces: formatting — Config: `.github/workflows/ci.yml` — Covers: project-wide — Status: `adopted`
- [ ] `cargo machete` / `cargo deny check` — Enforces: dependency hygiene — Config: `.github/workflows/ci.yml`, `deny.toml` — Covers: manifests — Status: `noted (this design adds no dependency)`

### Problem to Solve

A developer who stops a CLI integration test run with Ctrl-C while a test app is up keeps a Python server (holding a port and a temp directory) or a shell loop waiting forever, until they find it and kill it by hand.

### Current Challenges

- The only cleanup is `impl Drop for Env` (`crates/cli/tests/support/mod.rs:577-634`). Drop does not run when SIGINT ends the test binary.
- Apps run in a process group of their own (`crates/daemon/src/app.rs:185`), so the terminal's SIGINT does not reach them. They are reparented and keep running.
- `gated_app`'s wait loop (`issue_cleanup_int.rs:677`) has no end condition, and `serve` serves until it is killed.

### Requirements

#### Functional Requirements

- FR1: When the test process that started a test app is gone, the `serve` server ends.
- FR2: When the test process that started it is gone, a test start command still waiting to start `serve` (`gated_app`'s loop) ends without starting it.
- FR3: While the test process runs, test apps behave as they do today. In particular, an app outlives the `ovenspring app run` subprocess that started it, and a passing run leaves none running.

#### Non-Functional Requirements

- **Time for a leftover app to end after the test process is gone**: within a few seconds. A test observes it within 10 s. - Source: selected in Design Convergence because the requirements set no time. The server checks on each pass of its `serve_forever` loop (every 0.5 s, the loop's default poll interval) and the gated loop every 0.1 s, well inside the bound.

## Acceptance Criteria (AC) - EARS Format

### Interrupted run (FR1, FR2)

Both criteria are observed on the test process that started the app. SIGINT reaches it as a terminal's Ctrl-C does (the default action ends it without running `Drop`). The app is in a process group of its own either way, so whether the signal reaches the test process alone or with its whole group makes no difference to the app. Each test first observes the recorded process alive, then interrupts the test process, then confirms that the test process ended by that SIGINT (its exit status carries signal 2) and not on its own.

- [ ] **AC1** **When** the test process is ended by SIGINT while an app it started through `ovenspring app run` with `support::serve` is up (the pid in `<state>/apps/<key>/app.pid` alive just before the signal), that same process shall no longer be alive within 10 s. Test: `app_int.rs`.
- [ ] **AC2** **When** the test process is ended by SIGINT while a Preview start of a `gated_app` app is still waiting for its ready file (the pid in `<state>/apps/<key>/app.pid` alive just before the signal), that same process shall no longer be alive within 10 s, and the app shall not have started (`$OVENSPRING_DATA_DIR/started` absent). Test: `issue_cleanup_int.rs`.

### Passing run (FR3)

- [ ] **AC3** **When** a test that started an app through `ovenspring app run` ends normally (its `Env` dropped), the app's process (alive just before) shall no longer be alive within 10 s. Test: the end of `app_int.rs:an_agent_runs_its_check_against_its_own_issues_app`.

### Running test (FR3)

- [ ] **AC4** **While** the test process runs, every existing CLI integration test that starts an app (`app_int`, `owner_channel_int`, `issue_cleanup_int`, `dashboard_int`, `github_account_int`, `sprint_int`, `install_int`) shall pass, asserting what it asserts today (AC3 only adds to one of them), and so shall the daemon tests that reuse the script (`crates/daemon/tests/app.rs`, the `crates/daemon/src/app.rs` test module).

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/cli/tests/support/serve` | Test HTTP server: `serve <port> <directory>`, prints the bound port |
| Existing | `crates/cli/tests/support/mod.rs:serve` | Builds `exec python3 "<SERVE>" "$PORT" <dir>` |
| Existing | `crates/cli/tests/issue_cleanup_int.rs:gated_app` | Wraps `support::serve` in an unbounded wait loop |
| Existing | `crates/cli/tests/install_int.rs:Release::serve` | Runs `python3 SERVE 0 <dir>` directly as a child of the test binary |
| Existing | `crates/daemon/tests/app.rs:server_config`, `crates/daemon/src/app.rs` test module (`a_start_while_another_process_briefly_holds_the_lock_starts_the_app_once_it_is_free`) | The daemon's tests reuse the same script through their own `SERVE` constant with `"$PORT" "$OVENSPRING_DATA_DIR"` |
| New | `crates/cli/tests/support/mod.rs:Rerun` (name is the implementer's) | Re-runs one test of the current binary, waits until it is up, and interrupts it on the caller's call |
| New | one test in `app_int.rs`, one in `issue_cleanup_int.rs` | Regression tests for AC1 and AC2 |
| Existing (extended) | `crates/cli/tests/app_int.rs:an_agent_runs_its_check_against_its_own_issues_app` | Gains the AC3 check at its end |

### Integration Points
- **Integration Target**: the product's app launch (`App::start` → `App::launch` running `sh -c <start>`), reached through `ovenspring app run` and through the in-process Preview press.
- **Invocation Method**: unchanged. The test's `[app] start` string carries the test binary's pid.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/daemon/src/app.rs:176-190 launch` | Starts each app with `process_group(0)` and records `app.pid` after spawn (the reason the interrupt misses it) |
| `crates/daemon/src/app.rs:277 alive` | `ps`-based liveness check that excludes zombies. The regression tests use it |
| `crates/cli/tests/support/mod.rs:577-634 Env::drop` | The current cleanup, reached only on a normal end or a panic |
| `crates/cli/tests/issue_cleanup_int.rs:1336-1352 rerun`, `:1482-1536 stopped_at_the_gate` | Precedent for re-running the current test binary (in the caller's process group, output to a file), waiting for a marker with a 120 s deadline, and killing it from the outer test |
| `crates/cli/tests/issue_cleanup_int.rs:726-770` | Precedent for a `gated_app` Preview start held until the ready file exists, and for reading its `app.pid` |
| `crates/cli/tests/dashboard_int.rs:1468` | Compares a stored start command with the `support::serve` value built in the same test |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/daemon/src/app.rs:App::launch | Product app process group | preserve | Product code is untouched. Apps keep their own process group, and the daemon's stop and the issue cleanup keep ending them by group. | crates/daemon/src/app.rs:185, :337-353 (stop_group); docs/design/issue-cleanup-design.md:152,326 |
| crates/cli/tests/app_int.rs:an_agent_runs_its_check_against_its_own_issues_app | App outlives the process that started it | preserve | The start command watches the test binary's pid (taken in `support::serve`), not its parent, so the app still outlives `ovenspring app run` for as long as the test runs. | crates/cli/tests/app_int.rs:57-92, :120-140 |
| crates/cli/tests/support/mod.rs:serve | Start command string seen by assertions | transform | `serve(dir)` now returns `exec python3 "<SERVE>" "$PORT" <dir> <test pid>`. The pid is `std::process::id()`, which is the same for every call in one test binary, so a stored value still equals a freshly built one within a test. | crates/cli/tests/dashboard_int.rs:1468 (`start = serving["start"].clone()` compared after save); sprint_int.rs:1527,1583 |
| crates/cli/tests/support/serve | SERVE script interface | transform | The interface becomes `serve <port> <directory> <pid>`: the server exits once `<pid>` is gone, and still prints the bound port on its first line. `install_int`'s direct call and the daemon's two test callers pass their own test process's pid as the third argument. | crates/cli/tests/support/serve:1-22; install_int.rs:52-57 |
| crates/daemon/src/owner.rs:preview | Apps started from background threads | transform | Today nothing ends an app that such a thread starts after `Env::drop`. With this design it ends once the test binary is gone, because the guard is in the start command. No new mechanism is added for this case. | crates/daemon/src/owner.rs:1006-1031; crates/daemon/src/product_run.rs:107 |
| crates/cli/tests/support/mod.rs:Env::drop | Other processes a Ctrl-C leaves (outside the stated outcome) | out-of-scope | The outcome names test app servers only (requirements convergence `outcome`). Fake-agent launches, intake filters, an `ovenspring start` daemon, and temp directories left by an interrupted run stay as they are. `Env::drop` is preserved unchanged for normal ends. | crates/daemon/src/lib.rs:1223 (launch spawn process_group(0)); crates/daemon/src/intake.rs:202; crates/cli/src/daemon_cmd.rs:135 (`ovenspring start` daemon in own group, used by dashboard_int.rs:931-982); support/fake-agent `hang` |

## Design

### Change Impact Map

```yaml
Change Target: Test app start commands (CLI integration test harness)
Direct Impact:
  - crates/cli/tests/support/serve (required <pid> argument; its serve_forever loop exits when the pid is gone)
  - crates/cli/tests/support/mod.rs:serve (appends std::process::id())
  - crates/cli/tests/issue_cleanup_int.rs:gated_app (loop ends when the test pid is gone)
  - crates/cli/tests/install_int.rs:Release::serve (passes the pid argument)
  - crates/daemon/tests/app.rs:server_config and the crates/daemon/src/app.rs #[cfg(test)] start string (append their test process's pid)
  - crates/cli/tests/support/mod.rs (new Rerun helper)
  - crates/cli/tests/app_int.rs, crates/cli/tests/issue_cleanup_int.rs (one regression test each)
  - crates/cli/tests/app_int.rs:an_agent_runs_its_check_against_its_own_issues_app (AC3 check at its end)
Indirect Impact:
  - Every test whose [app] start comes from support::serve (owner_channel_int, dashboard_int, github_account_int, sprint_int): the start string gains a trailing pid
No Ripple Effect:
  - Product code in crates/daemon/src (outside its #[cfg(test)] module), crates/cli/src and every other crate
  - Env::drop and its cleanup of launches, fake agents and app groups
  - CI configuration and dependencies
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `serve <port> <directory>` (script) | `serve <port> <directory> <pid>` | Yes | All four callers are updated in the same change: `support::serve`, `install_int` `Release::serve`, `crates/daemon/tests/app.rs:server_config`, and the `crates/daemon/src/app.rs` test module. Nothing else calls the script (grep of `SERVE` in `crates/`) |
| `support::serve(dir) -> String` | same signature, the string ends with the test binary's pid | No | Callers keep calling it unchanged |

### Architecture Overview

The test binary builds every test app's start command. The product runs that command in a process group of its own, which no signal to the test's process group reaches. So the start command itself carries the pid of the test binary that built it, and ends once that pid is gone. The guard works however the test binary ends (SIGINT, SIGTERM, SIGKILL, abort), and also covers an app spawned by a detached thread after `Env::drop` or before its pid was recorded.

### Data Flow

```
test binary: support::serve(dir) -> "exec python3 SERVE \"$PORT\" <dir> <std::process::id()>"
  -> [app] start in config / settings / gated_app wrapper
  -> App::launch: sh -c <start> (own process group, app.pid recorded)
  -> SERVE: serve_forever() serves <dir>; after each pass (at least every 0.5 s while idle)
     it calls Server.service_actions(), which checks os.kill(<pid>, 0)
       -> <pid> gone (ProcessLookupError) -> sys.exit(0) unwinds serve_forever, the process exits 0
  gated_app: while [ ! -e <ready> ]; do kill -0 <pid> 2>/dev/null || exit 0; sleep 0.1; done; ...
       -> <pid> gone -> the loop exits before touching "started" or starting SERVE
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Test app start command | `support::serve` | `exec python3 SERVE "$PORT" <dir>` | `... <dir> <test pid>` | direct edit | AC1, AC4 |
| Gated start command | `issue_cleanup_int.rs:gated_app` | unbounded `while [ ! -e ready ]` | loop also exits when `kill -0 <test pid>` fails | direct edit | AC2, AC4 |
| Release host | `install_int.rs:Release::serve` | `python3 SERVE 0 <dir>` | `python3 SERVE 0 <dir> <test pid>` | direct edit | AC4 (`install_int`) |
| Daemon test apps | `crates/daemon/tests/app.rs:server_config`, `crates/daemon/src/app.rs` test module | `exec python3 SERVE "$PORT" "$OVENSPRING_DATA_DIR"` | `... "$OVENSPRING_DATA_DIR" <test pid>` | direct edit | AC4 (`cargo test -p ovenspring-daemon`) |

### Main Components

#### `tests/support/serve`
- **Responsibility**: serve a directory for a test, for no longer than the test process that started it.
- **Interface**: `serve <port> <directory> <pid>`. It prints the bound port on its first line, then serves until killed or until `<pid>` no longer exists.
- **Dependencies**: Python 3 standard library only (`os` added).

#### `support::serve(dir)`
- **Responsibility**: the single builder of a test app start command. It is the place that ties the command to the test binary.
- **Interface**: `pub fn serve(dir: &str) -> String`, unchanged. The doc comment states that the app ends when this test process does.

#### `gated_app` (issue_cleanup_int)
- **Responsibility**: hold a Preview start until the test creates the ready file, and give up when the test process is gone.

#### Rerun helper (support)
- **Responsibility**: run one named test of the current test binary as a child, interrupt it when the caller says, and never leave the child (and so its app) running, whichever way the regression test ends.
- **Interface** (names are the implementer's), in `crates/cli/tests/support/mod.rs`:
  - `Rerun::start(test, envs, marker) -> Rerun`: spawns `current_exe() <test> --exact --nocapture --test-threads=1` with the caller's env vars (phase and root), stdout and stderr to a file in the caller's test directory, and **in the caller's process group** (no `process_group(0)`). Waits until `marker` exists. If the child ends first or 120 s pass, it kills the child (`Child::kill`), reaps it (`wait`), and only then panics with the child's output.
  - `Rerun::interrupt(self)`: sends SIGINT to the child's pid (`kill -INT <pid>`), waits for it, and asserts that its exit status carries signal 2 (`std::os::unix::process::ExitStatusExt::signal`), showing the output otherwise. This confirms the controlled interrupt ended the test process, not an exit of its own.
  - `impl Drop for Rerun`: if the child has not been interrupted and reaped (an assertion of the caller failed between `start` and `interrupt`), kills and reaps it.
- **Why the caller's process group**: a terminal's Ctrl-C during the regression test then ends the inner test process as well, so its app ends by the same guard this design adds, instead of living until the inner phase's bounded sleep ends. Signalling the child's pid alone is enough to reproduce the owner's case: what leaks is the app, which is in a group of its own whichever processes the signal reaches.
- **Dependencies**: `std::process`, the `kill` command, as `Env::drop` already uses.

### Selected Design

1. `crates/cli/tests/support/serve` takes a required third argument `<pid>`. Its existing `Server` class overrides `service_actions()`, which `serve_forever()` already calls after each pass of its loop, idle passes included (every 0.5 s by its default `poll_interval`; Python `socketserver` docs, `BaseServer.serve_forever` / `service_actions`). The override calls `os.kill(pid, 0)` and on `ProcessLookupError` calls `sys.exit(0)`, which unwinds `serve_forever` and ends the process with status 0 (`daemon_threads = True` already keeps request threads from holding it). `PermissionError` means the pid exists and counts as alive. No thread or forced exit is added. It still prints the port first. The module docstring states the new argument and why it is there: apps run in a process group of their own, so the test's interrupt does not reach them.
2. `support::serve(dir)` returns `format!("exec python3 \"{SERVE}\" \"$PORT\" {dir} {}", std::process::id())`. Its doc comment says the server ends once this test process is gone.
3. `gated_app`'s loop becomes `while [ ! -e "<ready>" ]; do kill -0 <pid> 2>/dev/null || exit 0; sleep 0.1; done; touch ...; <support::serve(...)>`, where `<pid>` is `std::process::id()`. The function's doc comment says it gives up when the test process is gone.
4. `install_int`'s `Release::serve`, `crates/daemon/tests/app.rs:server_config`, and the start string in the `crates/daemon/src/app.rs` test module pass `std::process::id()` as the third argument. The argument is always required, so the script has one interface and no mode where it runs unwatched.
5. Regression tests, each following the existing phase/root rerun pattern. In both, the outer test runs `Rerun::start`, reads the pid from `<state>/apps/<key>/app.pid`, asserts `alive(pid)`, calls `Rerun::interrupt` (which confirms the SIGINT ended the inner test process), and then asserts `wait_until(10, || !alive(pid))` on that same pid. The outer `Env` shares the inner run's root, so if an outer assertion fails, `Env::drop` still ends the app group, and the `Rerun` guard ends the inner process.
   - `app_int.rs`: without the root env var, the outer test creates an `Env`. The inner phase (`Env::reopen(root)`) configures the `support::serve` app, runs `ovenspring app run -- true` for an active item of the issue as `an_agent_runs_its_check_against_its_own_issues_app` does (it returns once the app is ready), writes the marker, then sleeps (bounded at 120 s). This is AC1.
   - `issue_cleanup_int.rs`: the inner phase sets up a factory with `gated_app`, brings the issue to waiting review, presses Preview, waits until `app.pid` exists, writes the marker, and sleeps (bounded at 120 s) without creating the ready file. Besides the common checks, the outer test asserts `started` was never written. This is AC2.
   - Each inner phase writes the marker only once `app.pid` exists. The outer liveness check before the signal and the signal-2 exit status together rule out a pass by a start command or inner run that ended on its own.
6. `an_agent_runs_its_check_against_its_own_issues_app` ends by reading `<state>/apps/ACME-1/app.pid`, asserting the process alive, dropping its `Env`, and asserting `wait_until(10, || !alive(pid))`. This is AC3: the end of a passing test, observed where it happens (`Env::drop`), for the representative `ovenspring app run` app.

Added design surface:

- **Addition**: the required `<pid>` argument of `serve` and its check in the existing loop's `service_actions()`.
  - **Current evidence**: the owner's reproduction left the `serve` server running after an interrupt (`sources/answers/GH-80-spec-99.md`).
  - **Lower-surface insufficiency**: handling the signal in the test binary (reusing `Env::drop`) needs a process-wide registry of live Envs plus signal handling in every test binary. It also misses an app spawned after the handler reads `app.pid` (`app.rs:185-187`) or by a detached Preview/run-check thread. Watching the parent pid breaks `app_int`. `PR_SET_PDEATHSIG` does not exist on macOS and needs unsafe code in product code.
  - **Subtraction result**: without it, FR1 / AC1 fails (desired-future requirement).
- **Addition**: the `kill -0` check in `gated_app`'s loop.
  - **Current evidence**: the owner's reproduction left this loop running.
  - **Lower-surface insufficiency**: the check in `serve` never runs, because the loop has not started it yet. A time bound (as in `waiting_procedure`) leaves the loop running for up to its bound after the interrupt.
  - **Subtraction result**: without it, FR2 / AC2 fails.
- **Addition**: the `Rerun` helper in `support` (start, interrupt, and its `Drop` guard).
  - **Current evidence**: AC1 and AC2 are observable only by interrupting a real test process. The testing principles require a regression test for a reproducible bug, and require each test to clean up its own state.
  - **Lower-surface insufficiency**: the existing `rerun` (`issue_cleanup_int.rs:1336`) waits for the child to finish and cannot interrupt it. A single function that interrupts after the marker gives the caller no point to check the app alive before the signal (AC1, AC2). Without the guard, a failed outer assertion or a marker timeout leaves the inner process, and with it its app, running. Two copies in two test binaries would be a second implementation of one responsibility, and `support` is the module both binaries share.
  - **Subtraction result**: without it, AC1 and AC2 have no repository proof; without the guard, a failing regression test leaves a test app running, against the outcome.
- **Addition**: the AC3 check at the end of `an_agent_runs_its_check_against_its_own_issues_app`.
  - **Current evidence**: the passing-run requirement (requirements convergence) has no test that observes an app gone after its test ends; the existing tests assert behavior while the test runs, and `the_daemons_stop_ends_the_apps_it_started` covers an explicit daemon stop.
  - **Lower-surface insufficiency**: a separate test or rerun would repeat this test's setup; four lines at its end observe the same boundary.
  - **Subtraction result**: without it, the passing-run requirement has no repository proof.

### Data Contracts

#### SERVE script

```yaml
Contract: tests/support/serve
Input:
  Type: argv = <port> <directory> <pid>
  Preconditions: port is an integer (0 = any free port); directory exists; pid is the test binary's pid
Output:
  Type: first stdout line = bound port; then HTTP on 127.0.0.1:<port> serving <directory>
  Guarantees: the process exits (status 0) within one serve_forever poll interval (0.5 s) after <pid> no longer exists
  On Error: Python traceback and non-zero exit on bad arguments (as today for a bad port)
Invariants:
  - stdin is left untouched (the product reads app liveness from app.lock held as stdin, app.rs:105-110)
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| test pid | test binary → `[app] start` string → `sh -c` → SERVE argv | preserved | decimal integer as the last word of `support::serve`'s output, e.g. `exec python3 "/…/serve" "$PORT" "$OVENSPRING_DATA_DIR" 48213` | `int(sys.argv[3])` | The pid travels inside the start string because `App::shell` passes only the inherited environment plus `PORT` and `OVENSPRING_DATA_DIR` (`app.rs:96-103`), and `set_var` is unsafe |
| test pid | test binary → `gated_app` loop | preserved | decimal integer in `kill -0 <pid>` | shell builtin `kill` | Same value as the one embedded by `support::serve` |

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Test process gone | Ctrl-C, SIGKILL, crash of the test binary | `os.kill(pid, 0)` raises `ProcessLookupError`; `kill -0` fails | Exit the server / loop | Nothing is left running |
| Inner run never comes up | Inner phase fails before writing the marker | `Rerun::start` sees the child end or 120 s pass | Kill and reap the child, then panic with its output | Regression test fails with its cause shown; the inner process is gone, so its app ends by the guard |
| Outer assertion fails mid-regression | App not alive before the signal; app alive after 10 s | the assertion panics | `Rerun`'s `Drop` kills and reaps the inner process; the outer `Env::drop` kills the app group under the shared root | Regression test fails; nothing is left running |
| Inner run ended on its own | Inner phase exited before the signal | `Rerun::interrupt` finds no signal 2 in the exit status | Panic with the child's output | The regression cannot pass without a real interrupt |
| Developer presses Ctrl-C during a regression test | SIGINT to cargo's group | the inner test process is in that group and ends | The guard in the app's start command ends the app | Nothing is left running |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice. The `serve` guard and the AC1 test come first, then the gated loop and the AC2 test.
**Selection Reason**: the riskiest premise is that an app the product launched in its own group really ends once an interrupted test binary is gone, observed through the real `ovenspring app run` path on both platforms. The first slice proves it.

### Technical Dependencies and Implementation Order

1. **SERVE `<pid>` argument and its `service_actions()` check; `support::serve`; the `install_int` and daemon-test callers; `Rerun` helper; AC1 test and AC3 check in `app_int.rs`**
   - Technical Reason: proves the approach end to end (Early Verification Point).
   - Prerequisites: none.
2. **`gated_app` loop check; AC2 test in `issue_cleanup_int.rs`**
   - Technical Reason: reuses the helper from step 1.
   - Prerequisites: step 1.
3. **Full `cargo test --workspace`, clippy, fmt**
   - Technical Reason: AC4. Every app-starting test file depends on the changed start string, and `cargo test --workspace` includes the daemon's tests.

### Migration Strategy

None. Test code only, with both script callers updated in one change.

## Security Considerations

- **Authentication & Authorization**: N/A. Test harness only.
- **Input Validation**: N/A. The script's arguments come from test code.
- **Sensitive Data Handling**: N/A.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| App launch (`App::launch` via `ovenspring app run` / Preview) | No | The leak comes from the real launch's own process group. The proof must go through it |
| Slack / tracker in the Preview path | Yes (existing stubs in `issue_cleanup_int` `factory`) | Same harness as the existing `gated_app` tests |

### Data Layer Testing Strategy

N/A. There is no data layer.

### Integration Verification Points

- Real `sh -c <start>` in a process group of its own, outliving an interrupted test binary (AC1, AC2).

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: after SIGINT ends a test process, the app process recorded in `app.pid` (the `serve` server, or the `gated_app` loop), alive just before, is not alive within 10 s. After a test ends normally, its app is not alive within 10 s. While the test runs, every existing app-starting test passes.
- **Verification method**: the two regression tests (AC1, AC2), the AC3 check, plus the full `cargo test --workspace` on Linux and macOS (CI) for AC4.
- **Verification timing**: AC1 and AC3 after slice 1, AC2 after slice 2, the full suite at the end.

### Early Verification Point

- **First verification target**: the AC1 test in `app_int.rs`.
- **Success criteria**: the app pid is alive before the interrupt, the inner test process ends by signal 2, and the app pid is gone within 10 s after it. The same test fails against the current `serve` (without the check the server stays alive), which shows it reproduces the owner's leak.
- **Failure response**: if the app stays alive with the check in place, check which process holds the pid (an unreaped test binary versus `service_actions()` not running). If the design premise itself fails, for example the pid is not that of the test binary, return to this design.

### Output Comparison

N/A. Apart from its end condition, `serve` serves the same content on the same port contract. AC4 covers equivalence through the existing tests.

## Design Boundaries

- **Intentional limitations**: processes other than test apps that an interrupted run leaves (fake-agent launches, intake filters, an `ovenspring start` daemon, temp directories) are outside the outcome. See the Fact Disposition row for `Env::drop`. A future test start command that does not use `support::serve` must carry the same pid check. The doc comment on `support::serve` says so.
- **Existing extension points used**: `support::serve` (consumers: `app_int`, `owner_channel_int`, `issue_cleanup_int`, `dashboard_int`, `github_account_int`, `sprint_int`). The `Env::reopen` / root env var rerun pattern (consumer: `issue_cleanup_int`).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| After the test binary is reaped, its pid is reused by another process before the server's next check, so the server keeps running | Low | Low | The check runs every 0.5 s. Accepted residual risk. `Env::drop` still ends apps on a normal end |
| An inner regression run is slow to bring the app up on CI (macOS) | Low | Medium | The helper waits up to 120 s for the marker and shows the child's output on failure |

## References

- `sources/issues/GH-80.md`, `sources/answers/GH-80-spec-99.md`
- `outputs/20261203-100638-requirements-GH-80.json`, `outputs/20261203-100757-codebase-analysis-GH-80.json`
