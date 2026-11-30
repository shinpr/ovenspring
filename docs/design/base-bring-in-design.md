# Bring the base in only when the pull request opens or GitHub will not merge it as it stands — Design Document

## Overview

The factory brings the base branch into an issue branch, or into the working agreements' branch, only in two cases: the push that opens the pull request, and a push the merge gate asks for. The gate asks for one only when GitHub itself gives one of two answers about the pull request: it conflicts with the branch it targets (`mergeable = false`), or it is out of date with that branch (`mergeStateStatus = BEHIND`). The branch brought in is the one GitHub measured against, which is the pull request's own target (`base.ref`). Every other push carries only the branch's own head from `origin`: after a CI fix, a review or comment correction, a conflict resolution, or a refused push. GitHub's `BLOCKED` names no cause, so the factory waits on it and brings nothing in. The gate and the merge call stop requiring the branch to contain the base and leave that to GitHub. So when another pull request merges and GitHub still lets a waiting pull request merge as it stands, that pull request merges with the commit that already has its checks, reviews and owner approval.

## Background and Context

### Prerequisite ADRs

- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the daemon, not an agent, pushes and merges. This design keeps every push and merge in the daemon.
- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: the issue record lives in the state directory. The one added field is in the issue's flow state, which is saved in that record (`crates/core/src/flow.rs` `IssueState`).

### External Resources Used

No project-tier record exists (`docs/project-context/external-resources.md` is absent). The feature uses the existing GitHub connection through `crates/integrations/src/github.rs`:

| Resource (project-tier label) | Feature-specific identifier | Notes |
|-------------------------------|-----------------------------|-------|
| GitHub GraphQL API | `PullRequest.mergeStateStatus` (enum `MergeStateStatus`), already queried in `GitHubApi::standing` | Adds reading the value `BEHIND`, defined as "The head ref is out of date." (https://docs.github.com/en/graphql/reference/pulls, MergeStateStatus) |
| GitHub REST API | `GET /repos/{owner}/{repo}/pulls?state=open&head=…` | Replaces `state=all` in the branch lookup (I003) |
| GitHub REST API | `GET /repos/{owner}/{repo}/pulls/{n}` fields `mergeable`, `base.ref`; `PUT /repos/{owner}/{repo}/pulls/{n}/merge` with `sha` | Already read into `Pull.mergeable` and `Pull.base`. Now `Pull.base` also chooses which branch to bring in. The merge endpoint answers 405 "if merge cannot be performed" and 409 "if sha was provided and pull request head did not match" (https://docs.github.com/en/rest/pulls/pulls#merge-a-pull-request). An open pull request's base can be changed (https://docs.github.com/en/rest/pulls/pulls#update-a-pull-request) |

### Requirement Convergence

- **Outcome**: N/A — covered by PRD `docs/prd/merge-gate-prd.md` (AC-082). The owner approved it in `sources/answers/GH-83-prd-54.md` ("Approved, with no message.").
- **Non-Goals**: N/A — covered by PRD `docs/prd/merge-gate-prd.md` (Future / Out of Scope)
- **Left open by the owner**: None

### Standards and Assumptions

#### Applicable Standards

- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings` (pedantic warn, unsafe forbidden), `cargo test --workspace`, `cargo deny check`, `cargo machete` `[explicit]` - Source: `.github/workflows/ci.yml`, `Cargo.toml`, `clippy.toml`
- [x] State written by earlier versions needs no migration and no compatibility `[explicit]` - Source: `docs/prd/oven-spring-product-wide-prd.md` § Future / Out of Scope (the owner's words on GH-81)
- [x] A field this version omits from a saved record when it holds its default needs that default when the record is read back `[implicit]` - Evidence: `crates/core/src/flow.rs` `IssueState.base_due` is skipped when `false` (`skip_serializing_if`), and `SavedIssueState.base_due` carries `#[serde(default)]` - Confirmed: Yes
- [x] Integration tests drive the daemon against `FakeGitHub` and fake agents, and a comment above each test quotes the behavior and the AC `[implicit]` - Evidence: `crates/cli/tests/merge_gate_int.rs`, `crates/cli/tests/outside_change_int.rs`, `crates/cli/tests/sprint_int.rs` - Confirmed: Yes
- [x] An item request that the code builds can read GitHub `[implicit]` - Evidence: `crates/daemon/src/issues.rs` `fix_ci_request` reads the failed checks through `failed_checks` → `GitHub::checks` - Confirmed: Yes

#### Assumed Behaviors

- [x] GitHub reports a conflict between a pull request and the branch it targets through REST `mergeable = false` once that is computed, and `null` while it is computing - Evidence: `crates/daemon/src/pulls.rs` `gate_view` (`pull.mergeable` `None` skips the poll); `crates/cli/tests/support/fake_github.rs` `pull` (merge-tree) - Design effect: the conflict half of AC-082 needs no new read - Confirmed: Yes
- [x] GitHub refuses a merge it does not allow with 405, and a merge whose `sha` is not the head with 409. The client maps 405, 409 and 422 to `MergeOutcome::Refused` - Evidence: REST docs above; `crates/integrations/src/github.rs` `merge` - Design effect: a refused merge never merges, and the next poll decides again - Confirmed: Yes
- [x] `mergeable` and `mergeStateStatus` describe the pull request against its own `base.ref`, and `GET /pulls/{n}` names that branch - Evidence: GitHub REST "Get a pull request" (`base.ref`, `mergeable`); `crates/integrations/src/github.rs` `RawPull::into_pull` (`base`); `crates/integrations/tests/github_contract.rs:104` asserts it; `crates/daemon/src/issues.rs:1722` already prefers `pull.base` over `config.repo.base_branch` for a merged pull request - Design effect: the push brings in `origin/<pull.base>`, so the merge addresses GitHub's answer even after someone changes the target (I001) - Confirmed: Yes
- [x] GitHub reports `BEHIND` for a head that is out of date under the base's up-to-date rule. Without that rule it does not report `BEHIND`. Under the rule, a head that another rule also blocks is reported as `BLOCKED` - Evidence (I001, read-only observation on public repositories, 2026-11-30): `rust-lang/cargo` (ruleset `strict_required_status_checks_policy: false`) reports `CLEAN` for open pull requests 55 and 118 commits behind `master` (#17715, #17772). `github/docs` (ruleset strict `true`) reports `BEHIND` for heads 1641–4779 commits behind, and `BLOCKED` for heads 13–497 commits behind whose required checks all passed and that still lacked a required review (#47081, #46209). The GraphQL docs define `BEHIND` only as "The head ref is out of date." Limitation: this is an observation of two repositories, and GitHub does not document whether `BLOCKED` or `BEHIND` wins - Design effect: `BEHIND` is a reason-specific answer, so it returns the issue to push. `BLOCKED` names no cause, so the gate waits on it as it does today. Once the other blocker clears, GitHub's answer for a stale head becomes `BEHIND` and the gate acts on it. Risks keeps the possibility that `BLOCKED` is reported for a head blocked by nothing but the up-to-date rule - Confirmed: Yes (observed)

#### Quality Assurance Mechanisms

- [x] cargo fmt / clippy `-D warnings` / test / deny / machete — Enforces: format, lint, tests, dependency policy, unused dependencies — Config: `.github/workflows/ci.yml` — Covers: project-wide — Status: `adopted`. Clippy and the exhaustive matches flag any match on `MergeState` or `Fact::PushConflict` that lacks the new shape.
- [x] Exact-commit merge (AC-026) — Enforces: only the head the gate judged is merged (head re-read and the `sha` parameter) — Source: `crates/daemon/src/pulls.rs` `Daemon::merge` — Covers: `crates/daemon/src/pulls.rs` — Status: `adopted` (kept unchanged)
- [x] The merge call is made only when GitHub reports the merge allowed (`MergeState::Allowed`) — Enforces: the factory never relies on an admin token bypassing a rule GitHub reports — Source: `crates/core/src/gate.rs` `decide` (`github_blocks` is checked before `Merge`) — Covers: `crates/core/src/gate.rs` — Status: `adopted` (kept unchanged; `BEHIND` and `BLOCKED` never reach the merge call)

### Problem to Solve

Each time another issue merges, every pull request waiting to merge is pushed again with the base merged in. CI and the review bots run again, reviewers are asked again, and an owner's merge approval bound to the old head is asked for again (issue GH-83). AC-082 allows bringing in the base only when the pull request opens and when GitHub reports that it cannot merge as it stands because of a conflict or the up-to-date rule.

### Current Challenges

- `Daemon::push` calls `bring_in`, which merges `origin/<base>` before every push (`crates/daemon/src/pulls.rs`). `push_agreements` does the same for the agreements branch (`crates/daemon/src/sprint.rs`).
- The gate returns `Return::Push` whenever the branch does not contain the configured base's head (`View.contains_base`, computed with `git merge-base --is-ancestor` in `gate_view`), whatever GitHub reports.
- `Daemon::merge` re-reads the base head and returns the issue to push when the base moved, without asking GitHub.
- `GitHubApi::standing` maps `BEHIND` to `MergeState::Allowed`, so GitHub's out-of-date answer is discarded.
- `Step::MergeBase`'s request tells the executor to merge both `origin/<branch>` and `origin/<configured base>` (`crates/daemon/src/issues.rs`), whatever the conflicting push merged.

### Requirements

#### Functional Requirements

- AC-082 (`docs/prd/merge-gate-prd.md`): the base is brought in only before the pull request opens and when GitHub reports a conflict or an out-of-date head. Pending checks, pending reviews and a moved head go on through their own paths. This applies to issue branches and to the agreements branch.
- AC-026 is preserved: the factory merges only the exact commit whose required checks passed, with every required approval and owner approval present.
- AC-063 is preserved: the next push carries a person's commits pushed to the branch (`docs/design/factory-core-design.md`).

#### Non-Functional Requirements

- **Merge determinism**: only the exact checked commit is merged - Source: PRD Non-Functional Requirements > Reliability (AC-026)
- **Restart safety**: a stop between any two writes leaves no request for the base that some later push GitHub did not ask for could act on - Source: AC-082 with the existing restart reconciliation (`crates/daemon/src/issues.rs`, `Stage::Pushing` → `push`)

## Acceptance Criteria (AC) - EARS Format

### Bringing in the base (AC-082)

- [ ] **When** the factory pushes an issue branch that has no open pull request on GitHub, the system shall bring the branch's head on `origin` and the configured base into the worktree before the push; **if** bringing them in conflicts, **then** it shall file `merge-base` naming both.
- [ ] **When** the factory pushes an issue branch after an earlier push opened its pull request but stopped before the issue record saved the pull request's number (including the replacement after `PullClosed`), the system shall find that open pull request and bring in only the branch's head on `origin`.
- [ ] **When** the merge gate finds that GitHub reports the pull request conflicting with its target (`mergeable = false`) or out of date (`mergeStateStatus = BEHIND`), the system shall return the issue to push, and that push shall bring in the branch the pull request targets on GitHub (`base.ref`); **if** bringing it in conflicts, **then** it shall file `merge-base` naming that branch and the issue branch.
- [ ] **When** the pull request's target on GitHub is not the configured base and GitHub reports a conflict or `BEHIND`, the system shall bring in the target GitHub names and not the configured base.
- [ ] **When** GitHub reports the merge blocked (`mergeStateStatus = BLOCKED`), the system shall not bring the base in, whether or not the head contains it; the issue waits as blocked on GitHub, as it does today.
- [ ] **When** the factory pushes an issue branch whose pull request is open and the gate has not asked for the base (after a CI fix, a review or comment correction, a conflict resolution, or a refused push), the system shall bring only the branch's head on `origin` into the worktree, so a moved base is not merged and a person's pushed commits are still carried; **if** that conflicts, **then** it shall file `merge-base` naming only `origin/<branch>`.
- [ ] **When** another pull request merges and GitHub still reports a waiting pull request mergeable and allowed, the system shall merge that pull request's existing head without pushing it again, so CI and review are not asked again and an owner approval given on that head is used.
- [ ] **If** GitHub refuses the merge call, **then** the system shall not merge, and the gate shall decide again from GitHub's next report; a head that moved since the gate looked is judged again at the next poll (AC-026).
- [ ] **When** the factory opens the working agreements' pull request, the system shall bring the configured base into its branch before pushing; **when** the merge gate returns that pull request to push, it shall bring in the target GitHub names for it; **when** a retry finds the agreements branch's pull request already open, it shall bring in only the branch's head on `origin`.

## Existing Codebase Analysis

### Implementation Path Mapping

| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/integrations/src/github.rs` (`MergeState`, `GitHubApi::standing`, `pull_for_branch`) | Maps `mergeStateStatus` to a new `Behind` value; the branch lookup returns only an open pull request |
| Existing | `crates/core/src/gate.rs` (`View`, `Return::Push` doc, `decide`, tests) | `behind` replaces `contains_base`; row 1 reads only GitHub's answers |
| Existing | `crates/core/src/flow.rs` (`IssueState`, `SavedIssueState`, `Fact::PushConflict`, `gate`, `Fact::Pushed`) | Owns `base_due` |
| Existing | `crates/daemon/src/pulls.rs` (`push`, `bring_in`, `gate_view`, `merge`) | The push resolves the open pull request first and chooses the refs from it; `gate_view` stops computing ancestry; `merge` drops the base re-read |
| Existing | `crates/daemon/src/issues.rs` (`Step::MergeBase` request) | Names the refs the conflicting push merged |
| Existing | `crates/daemon/src/sprint.rs` (`open_agreements_pr`, `push_agreements`, `poll_agreements_pr`) | Resolves the open agreements pull request before choosing the refs |
| Existing | `crates/cli/tests/support/fake_github.rs` | Gains an up-to-date mode and a way to change a pull request's target |
| Existing | `crates/cli/tests/merge_gate_int.rs`, `crates/cli/tests/outside_change_int.rs`, `crates/cli/tests/sprint_int.rs`, `crates/integrations/tests/github_contract.rs` | Tests rewritten or added as listed in Test Boundaries |
| Existing | `docs/design/factory-core-design.md` | Synchronized with this design at design time (Fact Disposition Table) |

### Integration Points

- **Integration Target**: the merge gate's decision (`gate::decide`) → `Fact::Gate(Wait::Return(Return::Push))` → flow `gate`, which sets `Stage::Pushing` and `base_due` in one state → `Action::Push` → `Daemon::push`.
- **Invocation Method**: `Daemon::push` reads `record.flow.base_due` and the open pull request's `base`. Restart reconciliation in `Stage::Pushing` (`crates/daemon/src/issues.rs`) calls the same `push`, so it reads the same saved state and the same GitHub answer.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/daemon/src/pulls.rs:Daemon::push` | Brings the base in before every push. It looks up the existing pull request only after pushing, and when `record.flow.pr` is set it reads only that number |
| `crates/daemon/src/pulls.rs:bring_in`, `merge_from_origin` | `merge_from_origin` takes an explicit list of refs and returns `false` on any conflict. It is reused with `[branch]` or `[target, branch]` |
| `crates/daemon/src/lib.rs:bring_in_pushed` | Existing shape for bringing in the head only: `merge_from_origin(cwd, gh, &[branch])` |
| `crates/daemon/src/pulls.rs:gate_view`, `merge` | Produce `contains_base` and the base re-read. `gate_view` also fetches the base for the held-category diff, which stays |
| `crates/daemon/src/pulls.rs:poll_pull_request` | Handles new comments before `run_gate` in gate stages. That is why the request for the base must exist only in the transition into `Pushing` (I004) |
| `crates/daemon/src/issues.rs:apply_with`, `act` | One save per fact. The gate's fact from `Action::RunGate` is applied inside the same loop, so state set by the flow transition is saved together with the stage |
| `crates/daemon/src/issues.rs:fix_ci_request`, `:1722` | A request that reads GitHub; the merged-pull-request path already uses `pull.base.unwrap_or(config.repo.base_branch)` |
| `crates/core/src/flow.rs` (`gate`, `retry`, `Fact::PushConflict`, `Fact::Pushed`) | Every route to `Action::Push`. `PushConflict` leads to `Step::MergeBase`. `retry(PullClosed)` keeps the closed pull request's number |
| `crates/integrations/src/github.rs:pull_for_branch`, `RawPull::into_pull` | The lookup uses `state=all` and takes the first result, which is the branch's newest pull request of any state, so a newer closed one hides an older reopened one (I003). Both callers (`Daemon::push`, `open_agreements_pr`) use the result only when it is open. `into_pull` fills `base` for every pull request it parses |
| `crates/daemon/src/sprint.rs:open_agreements_pr`, `poll_agreements_pr`, `push_agreements` | The agreements branch is pushed before the pull request is looked up. `poll_agreements_pr` reads `gh.pull(pr)` before its gate, and retries the opening while `agreements_pr` is unset |
| `crates/cli/src/setup_checks.rs:93` | The remaining caller of `GitHub::branch_head`; the trait method stays |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/daemon/src/pulls.rs:Daemon::push | Base brought in on every push | transform | The push first resolves the branch's open pull request. With none open (an opening), it brings in `[configured base, branch]`. With one open and `flow.base_due` set, it brings in `[pull.base or configured base, branch]`. Otherwise it brings in `[branch]` only, which keeps a person's commits (AC-063) and lets the push fast-forward. A conflict returns `Fact::PushConflict { base }`, where `base` says whether a base was among the refs, and `merge-base`'s request names exactly those refs (I002). | crates/daemon/src/pulls.rs:186-273, :287-310; crates/daemon/src/issues.rs:958-962 |
| crates/core/src/gate.rs:decide (contains_base) | The gate predicts staleness from git ancestry | transform | Row 1 becomes GitHub's answer alone: `!mergeable \|\| behind`. `View.contains_base` and its ancestry check are removed (I001). | crates/core/src/gate.rs:18, :77; crates/daemon/src/pulls.rs:743-753 |
| crates/daemon/src/pulls.rs:Daemon::merge (base re-read) | Pre-merge base re-read | remove | The `branch_head` read and the ancestry check go. The head re-read and the `sha` parameter stay (AC-026). A merge GitHub refuses is `Refused` → `Ok(None)`, and the next poll reads GitHub's report. | crates/daemon/src/pulls.rs:808-822 |
| crates/integrations/src/github.rs:GitHubApi::standing | GitHub's out-of-date answer is not read | transform | `BEHIND` maps to a new `MergeState::Behind`. `BLOCKED` → `Blocked`, `UNKNOWN` → `Computing`, and every other value → `Allowed`, as now. | crates/integrations/src/github.rs:500-504, :104-114; crates/integrations/tests/github_contract.rs:250-262 |
| crates/daemon/src/sprint.rs:open_agreements_pr | The agreements opening pushes before looking up the pull request | transform | The open pull request for the branch is resolved before the push, and the base is brought in only when none is open (I003). | crates/daemon/src/sprint.rs:549-610, :698-710 |
| crates/integrations/src/github.rs:pull_for_branch | The branch lookup returns the newest pull request of any state | transform | Becomes `open_pull_for_branch` with `state=open`, so a reopened older pull request is found even though a newer one is closed (I003). Both callers already discard a result that is not open. | crates/integrations/src/github.rs:416-424; crates/daemon/src/pulls.rs:227-232; crates/daemon/src/sprint.rs:607-608 |
| docs/design/factory-core-design.md (AC-026 push and gate, Gate `View`, `GitHub` trait, Commits, Issue states, Merge gate steps 1/2/4, Integration Verification Points) | The design specified the behavior AC-082 replaces | transform | Rewritten in this design change (design sync Conflict-001–005): `View` has `behind` and no `contains_base`; the trait names `open_pull_for_branch`; pushes bring in a base only at the opening or after the gate's return for GitHub's conflict or `BEHIND`; the gate and merge call no longer require the base; the two-issue and intervention scenarios follow AC-082. The implementation needs no further edit there. | docs/design/factory-core-design.md § Acceptance Criteria > Issue, § Main Components (Gate; GitHub and tracker clients), § Commits, § Issue states, § Merge gate, § Integration Verification Points |
| crates/cli/tests/merge_gate_int.rs (base-move tests) | Tests that assert the replaced behavior | transform | Rewritten to the AC-082 behavior, as listed in Test Boundaries. | crates/cli/tests/merge_gate_int.rs:70-138, :152-209 |
| crates/daemon/src/pulls.rs:poll_pull_request (ReadyForOwner) | merge.by = owner | preserve | `ReadyForOwner` is not gated again: the owner merges or updates the branch on GitHub. Before that point, the gate's `Return::Push` follows GitHub's answer in either setting, because AC-082 applies to every issue branch. | crates/daemon/src/pulls.rs:357-380 |
| crates/daemon/src/pulls.rs:gate_view, failed_checks (rules read for `config.repo.base_branch`; held diff) | Required checks and held categories of a pull request whose target changed | preserve rules; held diff follows the target | Required-check rules are unchanged by AC-082. The held diff is taken from the target GitHub names (`target_of`), in the gate and in the owner's approval request, because once a retargeted pull request is supported the configured-base diff omits what merging into that target changes (AC-014, AC-028). | crates/daemon/src/pulls.rs `gate_view`, `changed_paths`; crates/daemon/src/owner.rs `merge_request_content` |

## Design

### Change Impact Map

```yaml
Change Target: when the base is brought into an issue or agreements branch, and which base
Direct Impact:
  - crates/integrations/src/github.rs: MergeState::Behind; standing maps "BEHIND"; MergeState::Allowed doc; pull_for_branch -> open_pull_for_branch (state=open)
  - crates/core/src/gate.rs: View.behind added, View.contains_base removed; decide's first condition; Return::Push doc; unit-test rows
  - crates/core/src/flow.rs: IssueState.base_due (+ SavedIssueState default); Fact::PushConflict { base: bool }; gate() sets base_due on Return::Push; PushConflict sets base_due = base; Pushed clears it
  - crates/daemon/src/pulls.rs: push (resolves the open pull request before bring-in; chooses refs from it and base_due; PushConflict carries base); a helper naming the target to bring in (open pull request's base, else the configured base), shared by push and the MergeBase request; bring_in takes the target or none; gate_view (behind from standing; ancestry check removed); merge (no base re-read)
  - crates/daemon/src/issues.rs: Step::MergeBase request names origin/<branch>, plus origin/<target> only when flow.base_due
  - crates/daemon/src/sprint.rs: open_agreements_pr resolves the open pull request before push_agreements; push_agreements takes the target or none (gate return: pull.base or the configured base)
Indirect Impact:
  - Gate event text: "Return(Push)" appears only for GitHub's conflict or out-of-date answer
  - crates/cli/tests/support/fake_github.rs: an up-to-date mode (standing reports Behind for a head lacking its target's head, and merge refuses it); a way to change a pull request's target; pull_for_branch renamed, returns only an open pull request
  - crates/integrations/tests/github_contract.rs: branch-lookup and mergeStateStatus rows
  - docs/design/factory-core-design.md: already synchronized with this design (Fact Disposition Table)
No Ripple Effect:
  - lib.rs bring_in_pushed (head only, before agent steps)
  - owner approvals (owner.rs: bound to sha), held categories (the three-dot diff stays correct for a branch that is behind)
  - branch_rules and BranchRules (unchanged; only required check names are read)
  - factory/ instructions (no file says which refs merge-base merges)
  - merge.by = owner after ReadyForOwner
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `MergeState { Blocked, Computing, Allowed }` | `MergeState { Blocked, Computing, Behind, Allowed }` | Yes | Every match is updated (`gate_view`, `FakeGitHub`); internal crate API |
| `gate::View { contains_base, … }` | `gate::View { behind, … }` | Yes | Internal; `gate_view` is the only producer |
| `GitHub::pull_for_branch` (newest, any state) | `GitHub::open_pull_for_branch` (open only) | Yes | Two callers, and both already keep only an open result; `FakeGitHub` updated |
| `Fact::PushConflict` | `Fact::PushConflict { base: bool }` | Yes | Internal; `Daemon::push` is the only producer; facts are not persisted |
| `IssueState` | `IssueState.base_due: bool` | No | Omitted from the saved record when `false`; `SavedIssueState` reads a missing field as `false` (`#[serde(default)]`) |
| `Daemon::bring_in(worktree, branch)` | `Daemon::bring_in(worktree, branch, target: Option<&str>)` | Yes | Two callers: `push`, `push_agreements` |
| `push_agreements(worktree, branch)` | `push_agreements(worktree, branch, target: Option<&str>)` | Yes | Two callers: `open_agreements_pr`, and the agreements gate |

### Selected Design

**Who decides that the base is brought in, and which base.** Each of the two moments AC-082 names is decided where its facts are known:

1. *Opening.* `Daemon::push` resolves the branch's open pull request before bringing anything in. That is `record.flow.pr` when GitHub reports it open, and otherwise `gh.open_pull_for_branch(branch)`, which asks GitHub only for the branch's open pull requests (`state=open`). Reading the branch as well as the recorded number finds a pull request that an interrupted push opened, including the replacement after `PullClosed`, whose closed number `retry` keeps. Asking only for open ones also finds an older pull request that was reopened after a newer one closed, which a newest-of-any-state lookup hides (I003). If no pull request is open, this push opens one against the configured base, so it brings in `origin/<configured base>`. After the push, the resolved pull request is used as it is today (update its body, or open one when none is open). The read moves; no read is added.
2. *GitHub will not merge as it stands.* The gate's `Return::Push` becomes `Fact::Gate`. Flow `gate` sets `Stage::Pushing` and `base_due = true` in the one state that `apply_with` saves (I004). When `flow.base_due` is set, `push` brings in the branch the open pull request targets on GitHub, `pull.base`, falling back to the configured base when GitHub names none. `Fact::Pushed` clears `base_due` in the same transition that leaves `Pushing`.

Every other push brings in `[branch]` only (the `bring_in_pushed` shape). That keeps a person's pushed commits and lets the push fast-forward.

The base brought in is GitHub's `base.ref` because GitHub computes `mergeable` and `BEHIND` against that branch (Assumed Behaviors). If someone changes the target on GitHub, merging the configured base would leave GitHub's answer unchanged and send the issue back to push again. Merging the target GitHub names resolves the answer the gate acted on. The pull request has already been read at that point, and `issues.rs:1722` already prefers `pull.base` this way, so this adds no read and no state. One helper names the target: the open pull request's `base`, else the configured base. The push and the `merge-base` request both use it.

**Conflicts.** A push whose bring-in conflicts returns `Fact::PushConflict { base }`, where `base` says whether a target was among the refs. Flow sets `base_due = base` with the transition to `Step::MergeBase`. `merge-base`'s request names `origin/<branch>` when the branch exists on `origin` (an opening's branch was never pushed), and names `origin/<target>` from the same helper only when `base_due` is set. The helper reads the open pull request as `fix_ci_request` reads checks. When none is open (an opening that conflicted), it names the configured base, the same branch the push merged. So a correction that conflicts with a person's pushed commit is resolved without the base. The next push after `merge-base` brings in the same refs (merging the base again is then a no-op) and clears `base_due` (I002).

**Gate.** `View.behind` is `standing.merge == MergeState::Behind`. `View.contains_base` and its `merge-base --is-ancestor` check are removed, because no row reads them. `gate_view` fetches the pull request's target (`target_of`) and takes the held-category diff from it; the merge call proceeds only while the pull request still names that target and head. Fetches name each branch as `refs/heads/<name>` into `refs/remotes/origin/<name>`, and merges and diffs use that full ref, so no same-named tag or local branch is taken for it. Order:

1. `!mergeable || behind` → `Return::Push`: GitHub reports a conflict with the target or an out-of-date head.
2. checks → `Ci`.
3. reviews → `Approvals`.
4. `github_blocks` → `GitHubBlocks`.
5. owner setting → `ReadyForOwner`.
6. held minus approved → `HoldForOwner`.
7. else `Merge(head)`.

`Behind` sets `github_blocks = false`, because it has its own return. `BLOCKED` names no cause, so the factory does not read it as staleness: a block of any kind waits at row 4 and nothing is brought in (I001). In the observed reports, GitHub gave `BLOCKED` for a stale head only while another blocker such as a required review was present, and gave `BEHIND` otherwise. When that other blocker clears, the next poll reads `BEHIND` and row 1 returns the issue to push. A pending check while GitHub reports `BEHIND` also returns at row 1, so CI does not keep running on a head GitHub will not merge. `Return::Push`'s doc becomes: GitHub reports a conflict with the pull request's target or an out-of-date head; push again, bringing that target in.

A head that GitHub reports `Allowed` merges as it stands, whether or not it contains the base. That is how a waiting pull request keeps its checks, reviews and owner approval after another one merges. Only `Allowed` reaches the merge call, so a token with admin rights never merges past a rule GitHub reports.

**Merge call.** `Daemon::merge` re-reads only the pull request's head (if it moved: `Ok(None)`, judged at the next poll), then merges with `sha`. If GitHub refuses, it records a `merge-refused` event and returns `Ok(None)`. The next poll reads GitHub's new report, and `BEHIND` or a conflict returns the issue to push.

**Agreements.** `open_agreements_pr` resolves the agreements branch's open pull request (`open_pull_for_branch`) before pushing. It calls `push_agreements(.., Some(configured base))` when none is open, and `push_agreements(.., None)` otherwise, so a retry after an interrupted creation pushes only the branch's own head and then records the pull request it found. On the agreements gate's `Return::Push`, `poll_agreements_pr` calls `push_agreements(.., Some(pull.base or configured base))` using the `pull` it already read. The agreements gate otherwise changes only through `decide` and `merge` above. A conflict still stops the sprint for the lead, as today.

**Added design surface**

- **Addition**: `IssueState.base_due: bool` (owned by the flow, persisted with the issue record)
- **Current evidence**: AC-082 brings in the base on the gate's return that GitHub's answer caused, and not on other pushes. `Action::Push` and `Stage::Pushing` carry no reason (`flow.rs`). Restart reconciliation re-runs `push` from the record in `Stage::Pushing` (`issues.rs`). `merge-base`'s request must know whether the conflicting push merged a base (I002).
- **Lower-surface insufficiency**: (a) Asking GitHub again inside `push` (no state) fails while GitHub is recomputing (`mergeable = null` / `UNKNOWN`, which happens right after a base moves). The push would then push the unchanged head, ask reviewers again, and loop through `Ci` back to the gate until GitHub answers. (b) Bringing the base in inside `run_gate` before emitting the fact needs a new flow path for a conflict found outside `Stage::Pushing`, because `Fact::PushConflict` is accepted only there. (c) A reason carried on `Action::Push` does not survive a restart in `pushing`. (d) A daemon-side record field written apart from the flow transition can be orphaned by a stop between the two writes (I004).
- **Subtraction result**: without it, one of three things happens. The gate's `Return::Push` produces a push that does not bring the base in, and the gate returns it again (AC-082's second moment unmet). Or every push brings the base in (AC-082 violated). Or `merge-base` merges the base during a correction (AC-082 violated).

`MergeState::Behind` and `View.behind` read GitHub's existing answer, as the PRD constraint "Whether a pull request can merge as it stands … is GitHub's answer" requires. `Fact::PushConflict { base }` carries the push's own decision to the state that owns it. Choosing the target from `pull.base` reuses a value already read. None of these adds a decision of the factory's own.

### Data Contracts

#### Daemon::push

```yaml
Contract: Daemon::push(key) -> Result<Option<Fact>, DaemonError>
Input:
  Preconditions: issue in Stage::Pushing; worktree holds the committed work
Output:
  Guarantees:
    - resolves the open pull request (record.flow.pr if open, else open_pull_for_branch) before bringing anything in
    - with no open pull request, brings in origin/<config.repo.base_branch>
    - with an open pull request and record.flow.base_due, brings in origin/<pull.base, or config.repo.base_branch when GitHub names none>
    - otherwise brings in no base
    - always brings in origin/<branch> when the branch exists on origin
    - on success records pushed_sha, pushed_at, and pr (the resolved or newly opened one); returns Fact::Pushed (flow clears base_due)
  On Error: conflict -> merge aborted, event push-conflict, Fact::PushConflict { base: <whether a base was among the refs> }; refused push -> Fact::PushRefused (base_due kept); other errors propagate as today
Invariants:
  - a push never brings in a base for an open pull request unless flow.base_due is set
  - a base brought in for an open pull request is the branch GitHub names as its target
```

#### gate::decide

```yaml
Contract: decide(&View) -> Verdict
Input: View { head_sha, checks_passed, mergeable, behind, reviews, github_blocks, held, owner_approved, merge_by }
Output:
  Guarantees:
    - Wait::Return(Return::Push) iff !mergeable || behind
    - Wait::GitHubBlocks when github_blocks and rows 1-3 pass, whatever the head's ancestry
    - Merge(head_sha) only when every condition holds on head_sha and GitHub reports the merge allowed
Invariants:
  - no row reads git ancestry; staleness is GitHub's BEHIND alone
```

#### Step::MergeBase request

```yaml
Contract: request text for Step::MergeBase
Input: record.flow.base_due, record.branch(), the target helper (open pull request's base, else config.repo.base_branch)
Output: asks the executor to merge origin/<branch> when the branch exists on origin, plus origin/<target> when base_due, and to resolve each conflict within the issue's outcome
On Error: a GitHub read error while naming the target propagates, as fix_ci_request's does
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `mergeStateStatus` | GitHub GraphQL → `Standing.merge` | transformed | JSON string, e.g. `"BEHIND"` | `"BLOCKED"`→Blocked, `"UNKNOWN"`→Computing, `"BEHIND"`→Behind, any other value→Allowed | Only the mapping of `BEHIND` changes |
| `Standing.merge` | `gate_view` → `View` | transformed | — | — | Behind → `behind = true`, `github_blocks = false`; Blocked → `github_blocks = true`; Computing → skip the poll |
| `base.ref` | GitHub REST → `Pull.base` → the target helper → `bring_in` refs and the `merge-base` request | preserved | JSON string; empty or absent → `None` | `None` → `config.repo.base_branch` | Already parsed by `RawPull::into_pull` |
| `base_due` | flow transition → issue record file (`flow.base_due`) → `push`, `MergeBase` request | preserved | JSON boolean inside `flow`; omitted when `false` | missing → `false` (serde default) | Set by `Fact::Gate(Return::Push)` and `Fact::PushConflict { base: true }`; cleared by `Fact::Pushed` |

### State Transitions and Invariants

```yaml
State Definition:
  - flow.base_due: false (initial, and after each successful push) | true (the next push brings in the pull request's target)
State Transitions:
  any gate stage, base_due=false -> Fact::Gate(Return::Push) -> Pushing, base_due=true   (one save)
  Pushing -> Fact::PushConflict { base } -> Running merge-base, base_due=base           (one save)
  Pushing, base_due=true -> Fact::PushRefused -> quality, base_due=true
  Pushing -> Fact::Pushed -> Ci, base_due=false                                         (one save)
System Invariants:
  - base_due is true only from a gate return that GitHub's conflict or BEHIND answer caused, or from a conflict of a push that brought a base in, until the next successful push
  - base_due never changes without the stage transition that authorizes it, so a restart sees either the old stage with the old value or the new stage with the new value
```

Flow stages are unchanged; the push after the gate's return still goes `Pushing → Ci → … → gate`.

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| External | GitHub still computing (`mergeable = null`, `UNKNOWN`) | `gate_view` | Skip the poll (unchanged) | None |
| External | Merge refused (405, or 409 because the head moved) | `MergeOutcome::Refused` | `merge-refused` event; the gate decides again at the next poll | None; the issue returns to push if GitHub then reports `BEHIND` or a conflict |
| External | GitHub reports `BLOCKED` | `gate_view` | Wait as blocked on GitHub (unchanged); nothing is brought in | Unchanged |
| Business logic | Refs conflict when brought in | `merge_from_origin` → `false` | `merge-base` for the executor, naming the refs that conflicted | None |
| External | GitHub read fails while naming the target for `merge-base` | `?` in the request builder | Propagates as `fix_ci_request`'s does; filing is retried | None |
| External | Agreements bring-in conflicts | `push_agreements` → `false` | Sprint stopped for the lead (unchanged) | Unchanged |

## Implementation Plan

### Implementation Approach

**Selected Approach**: a vertical slice: one change set that switches the push, gate, flow state and merge together. Removing the base requirement without the push change, or making the push change alone, leaves either a loop or a violation of AC-082.
**Selection Reason**: the pieces share one behavior, each is small, and the integration tests prove them together.

### Technical Dependencies and Implementation Order

1. **`MergeState::Behind`, `open_pull_for_branch`** (`github.rs`, contract tests). Technical reason: these are the inputs of the gate and the push. Prerequisites: none.
2. **Gate** (`gate.rs`: `View.behind`, `contains_base` removed, `decide`, unit tests). Depends on 1 only through `gate_view`.
3. **Flow** (`IssueState.base_due` + saved default; `Fact::PushConflict { base }`; the `gate`, `PushConflict` and `Pushed` transitions; unit tests). Prerequisites: none.
4. **Daemon** (`push` resolves the open pull request first and chooses refs from it and `flow.base_due`; the target helper; `bring_in` takes the target; `MergeBase` request; `gate_view` reads `behind` and drops the ancestry check; `merge` drops the base re-read; `open_agreements_pr`, `push_agreements` and `poll_agreements_pr`). Depends on 1–3.
5. **FakeGitHub up-to-date mode, retargeting, and integration tests**. Depends on 4.

### Migration Strategy

None. State written by earlier versions needs no migration and no compatibility (`docs/prd/oven-spring-product-wide-prd.md` § Future / Out of Scope). `flow.base_due` is the only field added to the saved state. Its default exists because this version omits the field when it is `false`, not to read records written by an earlier version.

## Security Considerations

- **Authentication & Authorization**: N/A — no new entry point. The same token already reads `mergeStateStatus` and `base.ref`. The merge call stays limited to GitHub's `Allowed` report, so an admin token does not bypass a rule GitHub reports.
- **Input Validation**: `mergeStateStatus` is mapped through a closed match, and unknown values stay `Allowed` as today. `base.ref` is used only as a ref name inside `origin/<name>` passed to `git merge` as an argument, as `issues.rs:1722` already does with `git fetch`.
- **Sensitive Data Handling**: N/A — no new data is logged.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| GitHub | Yes — `FakeGitHub` (integration), recorded HTTP (contract) | External; existing adapters |
| git, origin | No — real bare repositories in tests | Ancestry and merges are the behavior under test |
| Agents | Yes — fake agent scripts | Existing harness |

### Data Layer Testing Strategy

N/A — no database. A unit test in `flow.rs` covers the saved field's default by deserializing a flow state without it.

### Integration Verification Points

`FakeGitHub` gains an up-to-date mode, off by default, which models a repository without the rule as today. When the mode is on, a head that does not contain its pull request's target head gets `MergeState::Behind` from `standing` and a refusal from `merge`. A test can also set `standing` to `Blocked` explicitly, as it can today, and can change a pull request's target branch.

1. (rewrite `merge_gate_int.rs` `second_issue_returns_to_push_and_ci_…`) Mode off: two issues gate on one base. The second carries a held category, and the owner approves its head. The first merges. The second merges with the same head it pushed: one `pushed` event for it, one approval request, and a merge call with that head.
2. (rewrite `a_base_that_moves_after_the_gate_looked_…`) Mode on: a commit lands on the base between the gate's look and the merge call. The merge call is refused. The next poll reads `Behind`, the push brings the base in, and the merged head contains the base commit.
3. (new, `merge_gate_int.rs`) Mode on: after the first issue merges, the second returns to push while checks are still running on its head, and the merged head contains the base commit.
4. (new, `outside_change_int.rs`) After the pull request opened, a conflicting commit lands on the base. The gate sees `mergeable = false`, the push conflicts, `merge-base` runs once with a request naming the base, and the merged head contains the base commit. The existing `a_conflict_with_the_base_at_the_push_…` keeps proving the conflict at the opening.
5. (new, or extend `a_commit_pushed_during_an_agent_step_…`) While a correction runs, the base moves without a conflict and a person pushes to the branch. The next pushed head contains the person's commit and not the base commit.
6. (new, `outside_change_int.rs`, I002) While a correction runs, the base moves without a conflict and a person pushes a commit that edits the same lines. The push conflicts, `merge-base` is filed with a request naming only `origin/<branch>`, the fake agent resolves it, and the pushed head contains the person's commit and not the base commit.
7. (new, `outside_change_int.rs`, I003 issue) The base has moved, and a pull request for the branch is open on `FakeGitHub` while the issue's record names none, or names a newer closed one after `PullClosed` while the older one for the same branch was reopened. The push brings in only the branch head, records the open pull request's number, and opens none.
8. (new, `merge_gate_int.rs`, I001) Mode off, `standing` reports `Blocked` for a head lacking the base, with checks passed and reviews settled: the issue waits as blocked on GitHub, and no push follows. Then `standing` reports `Behind` for the same head: the issue returns to push, and the pushed head contains the base commit.
9. (new, `merge_gate_int.rs`, I001 target) The pull request's target on `FakeGitHub` is changed to a `release` branch, and mode on reports `Behind` against `release`. The push brings in `origin/release` and not the configured base, and the pushed head contains the `release` commit and not a newer configured-base commit.
10. (new, `sprint_int.rs`, I003 agreements) The agreements branch's pull request is open on `FakeGitHub` while the sprint state has no `agreements_pr`, and the base has moved. The retried opening pushes a head without the base commit, opens no second pull request, and records the open one.
11. Contract (`github_contract.rs`): `"BEHIND"` → `MergeState::Behind`. The branch lookup requests `state=open` and returns `None` for an empty list.
12. Unit (`gate.rs`): `behind = true` → `Return::Push`, also with checks pending or an approval missing. `mergeable = false` → `Return::Push`. `github_blocks` with checks passed and reviews settled → `GitHubBlocks`. Nothing blocking → `Merge`.
13. Unit (`flow.rs`, I004/I002): `Fact::Gate(Return::Push)` from each gate stage yields `Pushing` with `base_due = true` in one `next`. `Fact::CommentsArrived` in a gate stage leaves `base_due = false`. `PushConflict { base: false }` yields `merge-base` with `base_due = false`. `Pushed` clears `base_due`. A saved state without the field reads `false`.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: a base is merged into a branch only at the opening push (the configured base), or at a push that follows GitHub's conflict or out-of-date report (the pull request's target as GitHub names it). Otherwise the pushed head is the worktree's commit plus the branch's head on `origin`. Only the exact checked head is merged, and only when GitHub reports the merge allowed.
- **Verification method**: integration tests 1–10 assert pushed heads, filed requests and merge calls against the real origin repository; tests 11–13 pin the mapping, the decision table and the state transitions.
- **Verification timing**: test 1 runs first. It covers the riskiest premise: that a waiting pull request merges unchanged after another merges, with nothing else in the daemon pushing it again. Tests 2, 3, 8 and 9 follow (GitHub's answers and the target), then 4–7 and 10.

### Early Verification Point

- **First verification target**: integration test 1, with the gate and push changes in place.
- **Success criteria**: the second issue's single merge call names the head from its only push.
- **Failure response**: before changing other parts, find which path pushes the issue or returns it again. If a path outside push, gate and merge brings the base in, revise this design.

### Output Comparison

- **Comparison input**: the existing integration scenarios in `outside_change_int.rs` (a person's commit while waiting and during an agent step; a conflict at the opening; a held approval asked again on a new head) and in `sprint_int.rs` (agreements opening and merge).
- **Expected output fields**: merge calls (`merge <pr> <sha>`), filed steps and their request text, `pushed` and `push-conflict` events.
- **Diff method**: the existing assertions pass unchanged, except those listed in Test Boundaries.
- **Transformation pipeline coverage**: `mergeStateStatus` → `MergeState` (contract test) → `View` (gate tests, integration tests 1–3 and 8); `base.ref` → `Pull.base` (existing contract assertion) → bring-in refs (integration test 9).

## Design Boundaries

- **Intentional limitations**:
  - A push that is neither the opening nor requested by the gate does not bring the base in, even if GitHub would report a conflict at that moment. The gate catches it after CI (one extra CI run), which keeps a single decision point.
  - `merge.by = owner` after `ReadyForOwner` is not gated again (unchanged; the owner updates the branch on GitHub).
  - For a pull request whose target someone changed on GitHub, the factory still reads required checks for the configured base (unchanged). Held categories follow the target, as the merge lands there.
- **Existing extension points used**:
  - The `merge_from_origin` ref list (consumers: `bring_in`, `bring_in_pushed`).
  - `Wait::Return(Return::Push)` (consumers: flow `gate`, agreements gate).

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| GitHub reports `BLOCKED` rather than `BEHIND` for a head that nothing but the up-to-date rule blocks. GitHub does not document which status wins, and observation showed `BLOCKED` for stale heads only while another blocker was present | The issue waits visibly as blocked on GitHub instead of bringing in the base. The owner can update the branch on GitHub, and the moved head is gated again | Low | The factory never guesses a cause for `BLOCKED`, as AC-082 requires. Integration test 8 proves that the wait ends at row 1 once GitHub reports `BEHIND` |
| A stale `mergeable = true` right after another merge lets a conflicting pull request reach the merge call | Low — GitHub refuses it, and the next poll sees the conflict | Low | `sha` parameter and `Refused` handling (unchanged) |

## References

- `docs/prd/merge-gate-prd.md` (AC-026, AC-082, Constraints)
- `docs/design/factory-core-design.md` § Merge gate, § Acceptance Criteria > Issue
- GitHub GraphQL `MergeStateStatus`: https://docs.github.com/en/graphql/reference/pulls
- GitHub REST get, update and merge a pull request: https://docs.github.com/en/rest/pulls/pulls
