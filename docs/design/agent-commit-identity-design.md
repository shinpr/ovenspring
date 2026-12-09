# Agent commit identity Design Document

## Overview

A commit Git creates during an agent's step, such as the executor merging the latest base into its pull request, carries the GitHub account the factory is connected to, as the daemon's own commits already do:

- Each launch's environment carries the four `GIT_AUTHOR_*`/`GIT_COMMITTER_*` variables built from the connected account. They outrank the owner's `user.*`.
- The account is part of the recorded connection: `github-identity/<fingerprint>.json` holds the `login` and `id` GitHub answered for the token with that SHA-256 fingerprint. A token's account never changes, so each token has its own file, and writing one token's file never removes another's. Connect and Settings › General write it when they save a GitHub credential, since their check already calls `GET /user`. A launch reads the file of the token in force, so starting a launch makes no GitHub request. A restart, a refreshed service, or a save that does not change the token in force keeps it.
- The daemon calls `GET /user` only when the selected token has no matching record: a `gh` token switched since the last save, or the first start after this change. On success it writes the record. A failed read is logged and tried at the next GitHub poll. It never pauses the factory or stops pull-request observation.
- Only in that residual window (no matching record, `GET /user` not yet answered) do launches wait, so no step commits as the owner.

## Background and Context

### Prerequisite Documents

- [docs/design/github-git-identity-design.md](github-git-identity-design.md):
  - the connected account (`GitHub::viewer()`, `Account::email()`);
  - the four identity variables of the daemon's own commits (`worktree::git_as`);
  - the rule for a connection change. § Selected Design, the paragraph beginning "The account and the token come from the `GitHub` service", says "A credential change already rebuilds services, so the next Git command uses the new account". § Migration Strategy says "existing commits and refs are untouched".

  This design extends that rule from the daemon's commits to every commit Git creates in an agent's step. The implementation corrects that document's Implementation item 3 and its Design Boundaries, Intentional limitations (Implementation Order, step 4).
- [docs/design/factory-core-design.md](factory-core-design.md), § Commits: the factory-wide commit identity rule. The implementation corrects its agent-commit sentences. § Observation, exceptions and recovery (AC-062 to AC-064) is unchanged.
- [ADR-0006](../adr/ADR-0006-agent-launch-permissions-and-guard.md): agents run as the owner's user. The guard denies `git commit` and `git push`, but allows `merge`, `cherry-pick`, `revert` and `rebase`. Unchanged.
- [docs/prd/factory-recovery-prd.md](../prd/factory-recovery-prd.md) AC-062 and AC-063: a failure of one GitHub request must not halt unrelated progress. This design adds no settled failure and no pause.
- No PRD states commit attribution (requirements output `20261209-181035-requirements-GH-165.json`, costEvidence).

### External Resources Used

| Resource (project-tier label) | Feature-specific identifier | Notes |
|---|---|---|
| GitHub connection | REST `GET /user`, fields `id` and `login` | The existing viewer request, as in github-git-identity-design.md |

### Requirement Convergence

- **Outcome**: A commit an Oven Spring agent creates while working on an issue, such as merging the latest main into its pull request, is attributed on GitHub to the GitHub account the factory is connected to, not to the owner's personal account. Sources: the requirements output, `convergence.outcome`; GH-165 Problem; the sprint purpose.
- **Non-Goals**: None stated.
- **Left open by the owner**: None.

The lead's redesign decision (`outputs/20261209-210944-exception-GH-165.json`) sets the attribution rule and three constraints, kept as written there (`outputs/20261209-212404-exception-GH-165.json`, requirement 1). They are the factory's means, not owner decisions:

- **Rule**: a commit takes the account connected when it is created. For an agent's commit, that is the account set in its step's environment at launch. A connection change applies to the commits created after it (GH-34 rule above).
- **C1**: a commit Git creates during any agent step, the lead's included, never falls back to the owner's `user.*`.
- **C2**: starting a launch makes no new GitHub request that can fail the launch. Stop and recovery behave as on `origin/main`.
- **C3**: a failed account read leaves unrelated pull-request observation and launches as they are on `origin/main` (factory-recovery-prd.md AC-062 and AC-063). The account is kept while the GitHub credential is unchanged, and a refresh for Slack or the tracker does not drop it. A merge the owner asks for still happens once the account is known.

### Standards and Assumptions

#### Applicable Standards

- [x] Rust workspace checks `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` `[explicit]`. Source: `.github/workflows` CI and `Cargo.toml` workspace lints.
- [x] Integration tests that drive a `Daemon` with `FakeGitHub` and the scripted fake agent, and dashboard tests that drive Settings with fake checks `[implicit]`. Evidence: `crates/cli/tests/github_account_int.rs`, `crates/cli/tests/support/fake_github.rs`, `crates/cli/tests/support/fake-agent`, `crates/cli/tests/dashboard_int.rs` (`recorded_connection`). Confirmed: Yes.

#### Assumed Behaviors

- [x] `GIT_AUTHOR_NAME/EMAIL` and `GIT_COMMITTER_NAME/EMAIL` in the environment outrank `user.*` from every config scope, including `git -c` on the command line.
  - Evidence: git-commit(1) "COMMIT INFORMATION". The branch's passing test `a_merge_an_agent_makes_in_its_step_carries_the_token_account` also shows it: its fake agent runs `git -c user.name=agent …` (`fake-agent:80`).
  - Design effect: the recorded account's variables decide the agent's commits.
  - Confirmed: Yes.
- [x] The launch environment (`CommandSpec.env`) reaches the agent CLI's process and the shell commands it runs.
  - Evidence: `crates/agents/src/backend.rs:126` (`OVENSPRING_LAUNCH`), which `ovenspring item set` reads in agent shell commands (`crates/store/src/lib.rs:29,119`). Also the test above. Every launch goes through `Daemon::launch` and its one `spawn` (`crates/daemon/src/lib.rs`, `.envs(spec.env)`).
  - Design effect: the variables reach every agent step.
  - Confirmed: Yes.
- [x] The Connect and Settings › General check and the daemon select the token by the same rule, and the check answers `GET /user` for that token.
  - Evidence: `crates/cli/src/setup_checks.rs` `github_api` and `Checks::github` call `github::selected_token(token)` and then `api.viewer()`. The daemon's `crates/cli/src/daemon_cmd.rs` `github_api` calls `selected_token(configured)`. `GitHub::git_remote()` returns the token the service was built with and makes no request (`crates/integrations/src/github.rs`, `GitRemote { url, token }`).
  - Design effect: a record keyed by the fingerprint of `git_remote().token` matches exactly when the daemon uses the token the check answered for. A `gh` token resolved differently at a later daemon start does not match, so the daemon reads it.
  - Confirmed: Yes.
- [x] On the launch path before the agent runs, the daemon calls `viewer()` only when it must create a merge commit itself.
  - Evidence: `Daemon::bring_in_pushed` (`lib.rs`) merges only the pull request's own branch through `pulls::merge_from_origin`, which skips `viewer()` for a ref already contained in `HEAD` (`pulls.rs` `merge_from_origin`).
  - Design effect: with the account recorded, a step on a pull request whose branch is contained launches while `GET /user` fails, as on `origin/main`.
  - Confirmed: Yes.

#### Quality Assurance Mechanisms

- [x] `cargo clippy` with workspace lints. Enforces: lint cleanliness of the changed crates. Config: `Cargo.toml`. Covers: project-wide. Status: `adopted`.
- [x] `cargo test -p ovenspring-cli --test github_account_int`. Enforces: attribution of agent commits. Covers: `crates/cli/tests/github_account_int.rs`. Status: `adopted`.

### Problem to Solve

The executor's merge of `main` into the pull request in #161 (`d2a65cf`) lists the owner's personal account as author and committer. The agent ran `git merge` as the owner's user, and Git took the owner's `user.*`. The daemon then pushed that commit as it was (`pulls.rs` `push`).

### Current Challenges

Every earlier draft treated the account as runtime state: read `GET /user` at each launch, or read it at the daemon's poll and keep it in memory. Either way the account was unknown after every restart and every credential refresh, so each draft had to decide what the whole factory does while `GET /user` fails. Each answer broke something on `origin/main`: a failed launch broke stop and recovery, an empty identity lost the owner's requested merge, and a factory-wide hold blocked an unrelated lead and a refusal pause stopped pull-request observation (design review `20261209-212256`, I002). The cause was where the account comes from and how long it lives (exception `20261209-212404`).

### Requirements

#### Functional Requirements

- FR-1: While GitHub is connected and the account recorded for the selected token is known, every launch's environment carries it as `GIT_AUTHOR_NAME/EMAIL` and `GIT_COMMITTER_NAME/EMAIL`. A commit Git creates fresh in the step has the account as author and committer. A replayed commit (cherry-pick, rebase) keeps its source's author, as Git records it, and has the account as committer. Code review `20261209-190423` accepted the replay-author rule (F001, settled).
- FR-2: Saving a GitHub credential through Connect or Settings › General records the account its check read, under the token's fingerprint. A restart, or services rebuilt with the same token, keeps using it without a GitHub request. A save never removes the account of another token, so the token in force keeps its account whatever token the save checked and whether or not the save installs a credential.
- FR-3: Starting a launch makes no GitHub request (C2). Without a GitHub connection, no step of an issue under way (one the daemon holds a record of) launches: a commit made then would reach GitHub at the issue's first push after reconnecting, with no account to carry (C1; code review `code-review/1` F001). The item stays open and launches once GitHub is connected and its token has a record. Other items launch as on `origin/main` with no identity variables; nothing pushes their checkout.
- FR-4: At its GitHub poll, the daemon reads `GET /user` only while the selected token has no matching record, and writes the record on success. A failed read records an event and is tried at the next poll. It settles nothing, opens no outage and pauses nothing.
- FR-5: A credential change uses the new token's account. A step keeps the identity it launched with (GH-34 rule).
- FR-6: While GitHub is connected and the selected token has no matching record, no step launches. The item stays open and launches on the first pass after the record is written (C1). This is the residual window (Design Boundaries).

#### Non-Functional Requirements

- **GitHub request volume**: none per launch and none per restart while the token matches the record. One `GET /user` per token the factory was not saved with, then one per GitHub poll interval only while that read fails.
- **Delay**: in the residual window, held launches start on the pass whose poll reads the account.

## Acceptance Criteria (AC) - EARS Format

- [ ] **AC-1**: **When** an agent merges the base during its step while GitHub is connected and the account is recorded for the token, the system shall publish that merge with the connected account as author and committer, even though the agent's Git configuration names another person. The merge shall have the same tree and the same ordered parents as the same merge made without the change. Proof: `a_merge_an_agent_makes_in_its_step_carries_the_token_account`, with the Output Comparison.
- [ ] **AC-2**: **While** `GET /user` is out of reach after the daemon restarts with the token it recorded, the system shall launch steps with the recorded account. The owner's requested merge shall be published with that account as author and committer, with no second request from the owner. A pull request of another issue that the owner closes meanwhile shall reach its lead's `exception` launch. No GitHub outage shall be recorded for the read and the factory shall not pause.
- [ ] **AC-3**: **When** the services are replaced with a GitHub service of the same token while `GET /user` is refused, the next launch shall carry the recorded account. **When** they are replaced with a different token, the next launch shall carry the account the new token reads.
- [ ] **AC-4**: **If** GitHub refuses the token after an issue began, **then** the issue shall stop and the lead's `exception` launch shall start, as on `origin/main`. Proof: `a_token_github_refuses_stops_the_issue_instead_of_retrying_as_unreachable`, restored to its `origin/main` assertions, plus one assertion that the `exception` launch starts.
- [ ] **AC-5**: **If** GitHub refuses `GET /user` (401) on several polls in a row while the selected token has no matching record, **then** the factory shall not pause and shall keep reading pull requests: a pull request of another issue that the owner closes after the refusal has repeated shall be recorded as on `origin/main` while the refusal continues. No step shall launch, and each failed read shall record a `github-account-unread` event. **When** `GET /user` answers, the held step shall launch with the account.
- [ ] **AC-6**: **When** the owner saves a GitHub token in Settings › General, the system shall record the account the check read in `github-identity/<that token's fingerprint>.json`, and the record of an earlier token shall remain.
- [ ] **AC-7**: **While** the daemon runs with token A recorded and `GET /user` is out of reach while every other GitHub call answers, **when** a save records the account of another token B and A stays in force, the next launch shall start and carry A's account. This covers a Settings › General save while `gh` now resolves B, and a save whose credential write fails after its record.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/daemon/src/worktree.rs:identity_env` | Branch addition, kept. |
| New | `crates/daemon/src/token_account.rs` | `TokenAccount`: the record type, its write under the token's fingerprint and the lookup for a token. |
| Existing | `crates/daemon/src/lib.rs:pass_parts`, GitHub poll block | Gains `read_account` before `poll_pull_requests`. |
| Existing | `crates/daemon/src/lib.rs:launch_open`, `launch`, `command_for` | `launch_open` resolves the account once per pass and passes it down. `command_for` takes it, with no request and no `Result`. |
| Existing | `crates/daemon/src/lib.rs:launch_open` (`launching the lead`), `crates/daemon/src/sprint.rs` | Reverted to `origin/main`. |
| Existing | `crates/server/src/setup.rs` (`SetupChecks::github`, `check_github`, `save_connection`), `crates/server/src/settings.rs` (`check_connection`, the save) | The check result carries the `TokenAccount`; the save writes it. |
| Existing | `crates/cli/src/setup_checks.rs:Checks::github` | Builds the `TokenAccount` from `api.git_remote()` and the `viewer()` account it already reads. |
| Existing | `crates/cli/tests/github_account_int.rs`, `support/fake-agent`, `support/fake_github.rs`, `crates/cli/tests/dashboard_int.rs`, the server's fake checks | Tests adjusted, added or removed per Implementation Order. |

### Integration Points

- **Integration Target**: `backend::command(&launch, &codex_user)` → `CommandSpec.env` → the agent's process.
- **Invocation Method**: `launch_open` resolves `Option<Account>` from `token_account::recorded`, `Daemon::launch` passes it to `command_for`, which extends `spec.env` with `worktree::identity_env`.
- **Record writers**: `setup::save_connection` (server, on a saved credential) and `Daemon::read_account` (on a successful poll read). Both call `TokenAccount::record`.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/daemon/src/lib.rs:pass_parts` | The GitHub poll block runs on the first pass and every `timing.github_poll` (30 s), before `launch_open` in the same pass. `poll_agreements` there already logs its failure as an event instead of settling it; `read_account` follows that pattern. |
| `crates/daemon/src/pulls.rs:poll_pull_requests` | Returns before reading pull requests only while an Api outage is open and `viewer()` fails. `read_account` opens no outage, so it cannot stop the pull-request reads. |
| `crates/server/src/setup.rs:GitHubConnection` (`github-account.json`) | The record of a passed check, for Settings to show and for the dashboard's base fetch, whose `remote` decides where the token may be sent. It is written only by the server's save sequence. A daemon write there would create or replace that destination, so the account-for-token record is a separate file the daemon owns. |
| `crates/cli/src/setup_checks.rs:Checks::github` | Already calls `viewer()` and holds the API with its token, so it can build the record at no extra request. |
| `crates/daemon/Cargo.toml` | `sha2` and `ts-rs` are already dependencies; `ovenspring_store::hex` hex-encodes a digest (`intake.rs`, `owner.rs`). |
| `crates/agents/src/guard.rs` | Agents cannot `commit` or `push`. They create commits through `merge`, `cherry-pick`, `revert` and `rebase`. |

### Fact Disposition Table

No `codebase_analysis.focusAreas` was supplied. The existing behaviors this change touches are dispositioned below.

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| F-daemon-commits | The daemon's own commits as the account | preserve | Their `viewer()` calls and failure handling are unchanged. | `issues.rs`, `pulls.rs:merge_from_origin`, `sprint.rs` |
| F-launch | Launch, launch failure, stop/recovery, sprint lifecycle | preserve | Restored to `origin/main`. A launch makes no request and cannot fail on the account. | `origin/main:crates/daemon/src/lib.rs`, `sprint.rs` |
| F-launch-timing | When an open item launches | preserve, except the residual window | Launches as on `origin/main` whenever the token has a record. Held only while it has none and `GET /user` has not answered. | `launch_open` |
| F-poll | Pull-request polling, outage notices, pause | preserve | The read logs an event and settles nothing. | `pulls.rs:poll_pull_requests`, `stops.rs:settle_for` |
| F-connection-record | `github-account.json` and Settings' "Signed in as" | preserve | Untouched; the account-for-token record is a separate file. | `setup.rs:record_connection`, `settings.rs` |
| F-agent-commits | Identity of commits Git creates in an agent's step | change | Always the recorded account while GitHub is connected. | `worktree::identity_env`, `command_for` |
| F-running-step | A step running when the connection changes | preserve | It keeps the identity it launched with (GH-34 rule). | github-git-identity-design.md § Selected Design |
| F-no-github | No GitHub connection | change | No step of an issue under way launches until GitHub is connected and its token has a record (FR-3). Other items are unchanged. | `pulls.rs:github` |
| F-open-pr-lead | The lead's launch on an open PR fails in `merge_from_origin` → `viewer()` under a refused token | out-of-scope | Exists on `origin/main` and is outside GH-165 (exception decision `20261209-204424`). | `pulls.rs:1172` |
| F-env-filter | A CLI policy that strips subprocess variables (Codex `shell_environment_policy`) | out-of-scope | Settled decline F002 (code review `20261209-190423`, withdrawn). | `crates/agents/src/backend.rs:386` |

## Design

### Change Impact Map

```yaml
Change Target: the identity of commits Git creates during an agent's step
Direct Impact:
  - crates/daemon/src/token_account.rs: new record type, write and match
  - crates/daemon/src/worktree.rs: identity_env kept
  - crates/daemon/src/lib.rs: read_account in the GitHub poll block; launch_open resolves the account and holds only without a record; command_for takes it
  - crates/daemon/src/lib.rs launch_open (otherwise) and crates/daemon/src/sprint.rs: reverted to origin/main
  - crates/server/src/setup.rs, settings.rs; crates/cli/src/setup_checks.rs: the check carries the TokenAccount, the save writes it
  - tests: github_account_int.rs, support/fake-agent, support/fake_github.rs, dashboard_int.rs, the server's fake checks
  - docs/design/github-git-identity-design.md, docs/design/factory-core-design.md (§ Commits)
Indirect Impact:
  - One GET /user per token the factory was not saved with
  - Launches wait only in the residual window
No Ripple Effect:
  - The daemon's own commits and pushes, the guard, prompts and agent instructions, outage notices, pause, stop settlement, exception and recovery flows, the sprint lifecycle, github-account.json and Settings' account display
```

### Selected Design

1. **Record.** `crates/daemon/src/token_account.rs` defines `pub struct TokenAccount { token_sha256: String, account: Account }` (fields private) and `fn fingerprint(token: &str) -> String` = `ovenspring_store::hex(Sha256::digest(token.as_bytes()))`:
   - `TokenAccount::new(remote: GitRemote<'_>, account: &Account) -> Self`, with `token_sha256 = fingerprint(remote.token)`;
   - `TokenAccount::record(&self, store: &Store) -> Result<(), StoreError>`: `store.write_record("github-identity/<token_sha256>.json", …)` with `{"login", "id"}`, atomic like every record;
   - `pub(crate) fn recorded(store: &Store, remote: GitRemote<'_>) -> Option<Account>`: `store.read_record` of `github-identity/<fingerprint(remote.token)>.json`. A missing or unreadable file is `None`, so the daemon reads the account again.

   There is one file per token. A token's account is fixed for the token's life, so a file never goes stale and nothing removes one. A write touches only its own token's file. No save, failed credential write or daemon read can take the account away from the token in force (design review `20261209-213108` I002). Neither writer reads and rewrites a shared file, so the server's save and the daemon's read cannot lose each other's write.
2. **Saved credential.** `SetupChecks::github` returns `Result<CheckedGitHub, String>`, with `pub struct CheckedGitHub { pub connection: GitHubConnection, pub identity: TokenAccount }` in `setup.rs`. `Checks::github` builds `identity` from `api.git_remote()` and the `Account` its `viewer()` call already returns. `check_github` returns `CheckedGitHub`; `check` uses `.connection`; Settings' `check_connection` and the Connect `write` pass it to `save_connection(context, held, checked)`. `save_connection` writes `checked.identity.record(&context.store)` first, then proceeds as today with `checked.connection`. A failed write refuses the save before anything else changes. The save may check a token that does not come into force. A later step of the save can fail. Or `gh` can resolve a token the running daemon does not use, because `RunningFactory::refresh` rebuilds services only when `ConnectionInputs` change (`crates/cli/src/daemon_cmd.rs`). Either way the new file matches nothing in force, and the file of the token in force is untouched.
3. **Read.** In `pass_parts`'s GitHub poll block, before `poll_pull_requests`: `self.read_account()?`, where `read_account(&self) -> Result<(), DaemonError>` does, when `self.services.github` is `Some(g)` and `recorded(&self.store, g.git_remote())` is `None`:
   - `g.viewer()` `Ok(a)` → `TokenAccount::new(g.git_remote(), &a).record(&self.store)`; a write failure is recorded as the event below;
   - `Err(e)` → `self.event(&json!({"event": "github-account-unread", "error": e.to_string()}))`.

   Only a failure to write the event file itself is returned, as with `poll_agreements`. Nothing is settled, no outage opens, and no halt file is written, so `poll_pull_requests` and the rest of the pass run as on `origin/main` (FR-4).
4. **Launch.** `launch_open` resolves the account once before its loop: with `self.services.github` `None`, `None`, and the loop skips every item of an issue under way (FR-3); with `Some(g)`, `recorded(&self.store, g.git_remote())`, and when that is `None`, return `Ok(())` (FR-6). It passes `account.as_ref()` to `self.launch(&path, &item, account)`, which calls `let spec = self.command_for(&launch, account);`. `command_for(&self, launch, account: Option<&Account>) -> backend::CommandSpec` takes `backend::command(launch, &self.codex_user)` and extends `spec.env` with `worktree::identity_env(a)` when `account` is `Some`. No request, no `Result`. Because the account is resolved where the hold is decided, no step of an issue under way can start without it.
5. **Credential change.** Nothing is added. New services carry the new token. It has the file the save just wrote, a file from an earlier time it was in force, or none, and then the next poll reads it (FR-5). A Slack or tracker refresh keeps the token and so its file. `replace_services_for_place` is unchanged from `origin/main`.
6. **Removals.** Restore to `origin/main`:
   - `launch_open` (no `launching the lead` operation), apart from item 4;
   - `crates/daemon/src/sprint.rs` (the `ReportStopped` arm, `resume_sprint`'s own loop, no `end_sprint_items`).

   Remove the tests and helpers only these used:
   - `a_lead_that_cannot_start_on_a_pull_request_the_refused_account_stopped_sends_the_stop_to_the_owner`;
   - `a_lead_that_cannot_start_on_a_sprint_the_refused_account_stopped_sends_one_stop_and_waits_for_resolved`;
   - `check_pending_until_failed`, `stop_decisions`, `LAUNCHING_THE_LEAD`, `launches`, and `launched` when no remaining test uses it.

Added design surface:

- **Addition**: the four variables in the launch environment.
  - **Current evidence**: GH-165 (`d2a65cf`). An agent's commit takes the owner's `user.*`.
  - **Lower-surface insufficiency**: denying `merge` in the guard removes the executor's base-update route (`issues.rs:1043`).
  - **Subtraction result**: an agent's commit reaches GitHub under the owner's account, and the outcome fails.
- **Addition**: `TokenAccount` and `github-identity/<fingerprint>.json`, one file per token, written at the save and at a successful poll read.
  - **Current evidence**: C2 rules out a request at launch. C3 requires launches as on `origin/main` during a failed read, which an account held only in memory cannot give after a restart (design review `20261209-212256` I002; exception `20261209-212404`).
  - **Lower-surface insufficiency**: reusing `github-account.json` needs `id` and the token's fingerprint added and a daemon write to a record whose `remote` authorizes the dashboard's token-bearing fetch. An in-memory account is unknown after every restart, which is the failing premise.
  - **Subtraction result**: without the record, every restart reopens the window in which launches either wait (fails C3) or carry no account (fails C1). With one shared file instead of one per token, a save that checks a token not put in force erases the account of the token in force and reopens the same window (design review `20261209-213108` I002).
- **Addition**: the save writing the record (item 2).
  - **Current evidence**: exception `20261209-212404`, requirement 2: after a saved credential, a launch carries the account with no GitHub request.
  - **Lower-surface insufficiency**: relying on the daemon's poll read leaves the window open after every save.
  - **Subtraction result**: each save leaves the factory one `GET /user` away from launching.
- **Addition**: the read at the poll, and the launch hold in the residual window.
  - **Current evidence**: a token the factory was not saved with (a `gh` token switched outside the factory, or the first start after this change) has no record.
  - **Lower-surface insufficiency**: launching without variables falls back to `user.*` (fails C1); launching with empty variables loses the requested merge (design review `20261209-211606` I002).
  - **Subtraction result**: without the read the factory never leaves the window; without the hold, a step in it commits as the owner.

### Data Contracts

```yaml
Contract: github-identity/<token_sha256>.json (state directory)
Writers: setup::save_connection, Daemon::read_account (both via TokenAccount::record; each writes only its own token's file)
Reader: token_account::recorded
Name: token_sha256 = hex(sha256(token)), 64 lowercase hex chars
Shape: {"login": "<login>", "id": <u64>}
Lookup: the file named by hex(sha256(git_remote().token)); missing or unparsable = absent
Lifetime: never removed; a token's account does not change

Contract: Daemon::command_for(&self, launch, account: Option<&Account>) -> CommandSpec
Output:
  - None (GitHub absent; never a step of an issue under way): backend::command(launch, codex_user) unchanged
  - Some(a): plus GIT_AUTHOR_NAME/GIT_COMMITTER_NAME = login, GIT_AUTHOR_EMAIL/GIT_COMMITTER_EMAIL = {id}+{login}@users.noreply.github.com
Invariants:
  - no I/O, never fails
  - every launch of one pass uses the same account

Contract: Daemon::read_account(&self) -> Result<(), DaemonError>
Precondition: called in the GitHub poll block, before poll_pull_requests
Effect: when GitHub is connected and no record matches the token, viewer(); on Ok, record
Errors: viewer() or record failure -> event "github-account-unread" with the error, Ok(()); only the event write's own failure is returned
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `token_sha256` (file name), `login`, `id` | check / poll → `github-identity/<token_sha256>.json` → `launch_open` | added | file name and JSON, as above | serde; missing file or parse failure = absent | one file per token |
| `GIT_AUTHOR_NAME`, `GIT_COMMITTER_NAME` | daemon → agent process env → Git | added | `login` | Git ident | absent only without GitHub |
| `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_EMAIL` | same | added | `{id}+{login}@users.noreply.github.com` | Git ident; GitHub attributes by email | absent only without GitHub |

### State Transitions and Invariants

| State of the selected token | Event | Next |
|-------|-------|------|
| no matching record | save through Connect/Settings | recorded |
| no matching record | poll reads `Ok(a)` | recorded |
| no matching record | poll read fails (out of reach or refused) | unchanged; event recorded; launches held |
| recorded | restart, or services replaced with the same token | recorded (no request) |
| recorded | services replaced with another token | the new token's state |
| recorded | a save checks another token, which does not come into force | recorded (the other token's file is added; this token's file is untouched) |

Invariants: while GitHub is connected, a launch never starts without the four variables of the account recorded for the token in force. Once a token is recorded, it stays recorded.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| `GET /user` fails while the token is recorded | Transient outage, refused `/user` | not read | none needed | None from this change. |
| `GET /user` fails while the token has no record | `gh` token switched and GitHub out of reach | `viewer()` Err in `read_account` | `github-account-unread` event; read again at the next poll | Steps wait in this window; pull-request observation and the factory run on. |
| Record write fails at the save | Disk error | `TokenAccount::record` Err | The save is refused as the other writes of `save_connection` are | The owner sees the save fail and retries. The token in force keeps its file. |
| Credential write fails after the record | `credentials::write` Err | the save's existing error | The save is refused as today | The new token's file matches nothing in force; the token in force keeps its file and launches go on. |
| Record write fails at the poll | Disk error | `TokenAccount::record` Err | Event; read again at the next poll | As the row above. |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice. First the record, its launch use and AC-1, then AC-2, AC-3, AC-5 and AC-7, then the save (AC-6), then the reverts and the documents.
**Selection Reason**: One responsibility, the identity of an agent's commits. The riskiest premise is that the published agent merge carries the account with unchanged content; the existing attribution fixture observes it end to end. The next riskiest is that a restart with `GET /user` failing launches as on `origin/main`, which AC-2 observes.

### Technical Dependencies and Implementation Order

1. **Record and launch environment** (`token_account.rs`, `worktree.rs`, `lib.rs` items 1, 3, 4), with AC-1.
   - In `a_merge_an_agent_makes_…`, drop the "no step starts while the lookup fails" phase: it sets the all-calls `unreachable`, which records an outage. AC-5 observes the hold instead. Add the Output Comparison.
2. **Tests for AC-2, AC-3, AC-5 and AC-7.**
   - `FakeGitHub` gains `pub viewer_unreachable: AtomicBool`: `viewer()` then returns `HttpError::transient(Unanswered::NoConnection, …)` while every other call answers.
   - `FakeGitHub` gains `pub token: String`, defaulting to `"test-token"`, returned by `git_remote()`.
3. **Saved credential** (item 2), with AC-6. The server's fake checks and `crates/cli/tests/support/dashboard.rs` build a `TokenAccount` from the token they are given.
4. **Reverts** (Selected Design, item 6). Restore `a_token_github_refuses_…` to `origin/main` and add AC-4's assertion.
5. **Documents**:
   - `github-git-identity-design.md`, Implementation item 3: replace the sentences from "An agent launch gets the same four variables…" to the item's end with: "An agent launch carries the same four variables (`Daemon::command_for`), from the account recorded for the token in force (`github-identity/<token fingerprint>.json`), which the Connect and Settings check writes when a credential is saved and the daemon's GitHub poll writes when the token has none. A launch makes no request. While the token has no record, no step launches, so no step commits as the owner's `user.*` ([agent commit identity](agent-commit-identity-design.md))."
   - `github-git-identity-design.md`, Intentional limitations, agent bullet: replace "built from `viewer()` when the launch starts" with "from the account recorded for the token in force; a step keeps the identity it launched with". Keep the remaining sentences.
   - `factory-core-design.md` § Commits: replace "A failed account lookup holds every launch … (AC-062)." with "A launch makes no GitHub request: the account is recorded with the token it was read for, when a credential is saved or, for a token the factory was not saved with, at the daemon's GitHub poll. Only while the token in force has no record do launches wait; a failed read is logged and tried at the next poll, and pauses nothing."

### Migration Strategy

None for existing data. The first start after this change has no `github-identity/` file for its token, so its first GitHub poll reads `GET /user` once and writes it. `github-account.json` is unchanged.

## Security Considerations

- **Authentication & Authorization**: unchanged. The token stays in the daemon and the credentials file. The launch environment carries only the public login and the noreply email.
- **Sensitive Data Handling**: `github-identity/` names each file by the SHA-256 of a token, not the token. A GitHub token is a high-entropy random string, so its digest does not disclose it. The files sit in the state directory, as the other connection records do.
- **Input Validation**: `login` and `id` come from GitHub's authenticated `GET /user` and are passed as environment values, not through a shell.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| GitHub API | Yes (`FakeGitHub`, the server's fake checks) | External I/O. `viewer`, `viewer_unreachable`, `refuse_viewer` and `token` drive the cases. |
| Git, origin, agent process, state directory | No (real `git`, local bare origin, scripted fake agent, real `Store`) | The ACs observe what Git creates and publishes, and the record on disk. |

### Data Layer Testing Strategy

The record is a JSON file through the real `Store`; the tests read it back as stored. No database.

### Integration Verification Points

- **AC-1**: the published agent merge's `%an <%ae> | %cn <%ce>` equals the account in both roles, and the Output Comparison holds.
- **AC-2**: two issues, ACME-123 and ACME-124, each run to an open pull request with the account `factory-bot` (straight scripts; the first poll records it). Then:
  - set `viewer_unreachable` and restart the daemon: drop it and build a new `Daemon` over the same state and the same `FakeGitHub`;
  - the owner requests changes on ACME-123's pull request (`request_changes`) asking to merge the base; its `review-response` step's scripted agent runs AC-1's `git` merge of a commit `commit_to_base_as_person` added;
  - the owner closes ACME-124's pull request (`close_as_owner`).

  With `viewer_unreachable` still set, run passes until ACME-123's `pushed_sha` moves and ACME-124's `exception` launch record exists. Assert:
  - the `review-response` launch record's `env` carries `factory-bot`;
  - the agent's merge (`agents_head`) is an ancestor of the pushed head and its `%an <%ae> | %cn <%ce>` is `ACCOUNT_IN_BOTH_ROLES`;
  - the owner made one request (one `request_changes` call);
  - no `service-unreachable` event, no open `GithubUnreachable` error, no halt file.
- **AC-3**: once a launch has carried `factory-bot`, set `refuse_viewer` and replace the services with a new `FakeGitHub` of the same `remote` and `token` whose `viewer` is `other-bot`. The next launch starts and carries `factory-bot`. Then clear `refuse_viewer` and replace them with one of `token: "other-token"`; the next launch carries `other-bot`.
- **AC-5**: two issues reach open pull requests with `factory-bot` recorded. Delete the `github-identity` directory, set `refuse_viewer`, restart and file an open step for ACME-123 (the owner's change request). Run passes across GitHub polls until at least two `github-account-unread` events exist. Only then close ACME-124's pull request, with `refuse_viewer` still set, and run passes until ACME-124's issue records the closed pull request. While `refuse_viewer` is still set, assert:
  - the `github-account-unread` count grew after the close;
  - no halt file;
  - no launch record for ACME-123's new item, and its status is `open`.

  Then clear `refuse_viewer` and run until ACME-123's item launches; its `env` carries `factory-bot`.
- **AC-6**: in `dashboard_int.rs`, write a record for an earlier token, then save General with another token through Settings with the fake check. `github-identity/<hex SHA-256 of the saved token>.json` holds the fake's `login` and `id`, and the earlier token's file is unchanged.
- **AC-7**: ACME-123 runs to an open pull request with `factory-bot` recorded for the `FakeGitHub` token. Set `viewer_unreachable`. Record `TokenAccount::new(GitRemote { url, token: "other-token" }, &Account { login: "other-bot", … })` into the daemon's store. That is the one identity write a save makes before its credential takes effect (Selected Design item 2). Leave the daemon's services unchanged, as `RunningFactory::refresh` does when `ConnectionInputs` do not change. File an open step for ACME-123 and run passes. Assert: it launches, its `env` carries `factory-bot`, and no `github-account-unread` event was recorded. AC-6 shows that the save makes that write and leaves other tokens' files.
- **AC-4**: as in `origin/main`, plus the `exception` launch record exists.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: while GitHub is connected, every step launches with the account recorded for the token in force, none launches before such a record exists, and no write removes a token's record. The poll, outage handling, pause and recovery behave as on `origin/main`.
- **Verification method**: `cargo test -p ovenspring-cli --test github_account_int`, `cargo test -p ovenspring-cli --test dashboard_int`, then `cargo test --workspace`, `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.
- **Verification timing**: after step 1 (AC-1), after step 2 (AC-2, AC-3, AC-5, AC-7), after step 3 (AC-6), then after step 4 (all).

### Early Verification Point

- **First verification target**: AC-1 with the account recorded by the first poll and no request at launch, then AC-2.
- **Success criteria**: the identity assertion and the Output Comparison pass; in AC-2 both launches start and the merge is published while `GET /user` fails.
- **Failure response**: when the step does not launch on the first pass, the read does not precede `launch_open`; correct the order within `pass_parts`. When the tree or parents differ, the comparison exposes a change outside identity; return to the design with the observed difference. When AC-2's publication waits on a `viewer()` call of the daemon's own (`bring_in`, `merge_from_origin`), record the call site and return to the design: that is the Assumed Behavior on the launch and push paths failing.

### Output Comparison

- **Comparison input**: the agent merge's own first and second parents (`agents_merge^1`, `agents_merge^2`). The test also asserts that:
  - `agents_merge^1` is the issue branch head read in the worktree before the agent is released;
  - `agents_merge^2` is the commit `commit_to_base_as_person` added.

  Both merges therefore start from the same revisions and the same staged work.
- **Baseline**: a temporary clone of `origin` checked out at `agents_merge^1`. There the test runs the agent's own command, `git -c user.name=baseline -c user.email=baseline@example.com merge -q --no-ff --no-edit <agents_merge^2>`, with no identity variables. This is the existing merge path without the change.
- **Expected output fields**:
  - the tree (`<commit>^{tree}`);
  - the ordered parent list (`git log -1 --format=%P`);
  - in the agent merge only, the identity, compared against the literal account.
- **Diff method**: string equality of the baseline's and the agent merge's tree id and parent list.
- **Transformation pipeline coverage**: the one replaced input is the identity source. The tree and the parents cover the merge result, and the identity assertion covers the replaced field.

## Design Boundaries

- **Intentional limitations**:
  - **Residual window.** While GitHub is connected and the token in force has no record, and `GET /user` has not answered, no step launches; pull-request observation and the rest of the pass continue, and each failed read is logged as `github-account-unread`. The window needs both conditions at once. A token has no record only when the factory was not saved with it: a `gh` token that changed between the last save and a daemon start (the daemon resolves `gh`'s token only when it builds services, `daemon_cmd.rs` `github_api`), or the first start after this change. It closes on the first `GET /user` that answers, at most one GitHub poll interval (30 s) after `/user` answers again. Launching in it would publish the owner's identity or lose the requested merge (C1), so a hold scoped to it is the lowest-surface behavior that keeps C1.
  - A step keeps the identity it launched with. A connection change applies to steps launched after it, as the GH-34 rule applies it to the daemon's next command. Round-1 design-review I001, which asked otherwise, is declined (References).
  - The daemon's own commit sites keep their own `viewer()` calls.
  - GitHub's final pull-request merge is created by GitHub's API and is outside this rule.
  - The lead's launch on an open PR under a refused token (`pulls.rs:1172`) behaves as on `origin/main`.
- **Existing extension points used**: `CommandSpec.env` (current consumer: `OVENSPRING_LAUNCH`), `worktree::identity_env` (current consumer: `git_as_with_reflog_action`), `GitHub::git_remote`, `Store::write_record`/`read_record`.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| `GET /user` stays unanswered for long in the residual window while other GitHub calls answer | Steps wait; the owner sees no launch | Very low: the window opens only for an unsaved token, and `/user` shares host and token with the pull-request reads | `github-account-unread` events name the cause. Saving the credential in Settings writes the record and closes the window. |

## References

- GH-165 (`state/sources/issues/GH-165.md`); the requirements output `20261209-181035-requirements-GH-165.json`; the exception decisions `20261209-204424-exception-GH-165.json`, `20261209-210944-exception-GH-165.json` and `20261209-212404-exception-GH-165.json`; code reviews `20261209-190423` and `20261209-204255`; design reviews `20261209-205040`, `20261209-210027`, `20261209-210747`, `20261209-211606`, `20261209-212256` and `20261209-213108`
- Disposition of design-review `20261209-205040` I001, declined. It asked that a step running across a connection change publish under the new account. No owner's words or recorded decision make that commitment. The merged GH-34 rule settles the case: "A credential change already rebuilds services, so the next Git command uses the new account", and "existing commits and refs are untouched" (github-git-identity-design.md § Selected Design, § Migration Strategy).
- Disposition of design-review `20261209-213108` I002, applied. A save replaced the one record before its credential took effect. A failed credential write, or a save that checked a `gh` token the daemon does not use, then erased the account of the token in force. The record is now one file per token, which no other token's write touches. AC-7 observes the next launch under an isolated `GET /user` failure after such a save. AC-5 now closes ACME-124 after repeated refusals and observes the closed pull request while the refusal continues.
- Disposition of design-review I002 (rounds `20261209-211606` and `20261209-212256`), applied. The account is recorded with its token, so a restart or a refused `/user` neither holds launches nor pauses the factory. AC-2 shows the requested merge published and an unrelated closed pull request reaching its lead while `GET /user` fails; AC-5 shows observation continuing while a refused read repeats.
- Settled and carried forward: F001 (replay author), S001 and F002 declines; design-review I004 (Output Comparison) resolved. I003's probe (empty identity refused) no longer bears on the design.
- git-commit(1)
