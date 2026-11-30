# Cleanup When an Issue's Work Ends Design Document

## Overview

Once the factory's work on an issue ends, merged or dropped, the daemon removes what it used for that issue on the owner's disk: the checkout `worktrees/<key>`, the app folder `apps/<key>`, and, for a merged issue, the local branch once the merge holds every commit on it. The release is owed from the moment the ending is saved: `Daemon::apply`, which every ending passes, writes the obligation in that save, and the release step that follows the board repair (`reconcile`) on every pass, and that also runs in a pass the pause cuts short, carries it out after the ending's own actions have run, including after a restart. A release never holds up the daemon's pass: the checkout and app folder are moved aside in one rename and their files are deleted off the loop. The sprint's working-agreements checkout is removed when the sprint ends. The dashboard's prototype link for an ended issue keeps working from the committed prototype, kept as a copy before the checkout goes.

## Background and Context

### Prerequisite ADRs

- `docs/adr/ADR-0005-file-board-and-state-outside-repository.md`: runtime state lives in the per-repository state directory. Checkouts, app folders and the kept prototype copy all stay there. This design adds one field to the issue record. The kept prototype copy lives in the sprint history, `history/<sprint>/<key>.html`, which `docs/design/issue-record-lifetime-design.md` adds to the layout.
- `docs/adr/ADR-0007-daemon-owns-external-writes.md`: the daemon carries out the side effects of a transition. Cleanup is one more daemon-side effect, so agents gain no new permission.

### Requirement Convergence

No PRD exists. The record is `outputs/20261129-114808-requirements-GH-40.json` (convergence), and the owner's words are in `sources/answers/GH-40-spec-36.md`.

- **Outcome**: Once the factory's work on an issue ends, whatever ended it, nothing that issue used stays on the owner's disk. Disk use no longer grows with the number of issues finished.
- **Non-Goals**: Removing the checkouts already left behind by issues that finished before this change. Owner's answer 1: "No. Leave them as they are… the change needs no step of its own for them."
- **Left open by the owner**: None.

The owner's binding words on the shape: "Do the cleanup you proposed when the factory's work on an issue ends, whatever ended it, rather than for each way an issue can end. Handling each way on its own will miss one sooner or later. Clean up what you used." On issues that end without a merge: "Yes, as you proposed", meaning the checkout goes, the local branch stays, and only changes that were never committed are lost. The proposal the owner answered also said the prototype link of a merged issue "would read the merged copy instead" (Scope as I read it).

### Standards and Assumptions

#### Applicable Standards
- [x] Rust workspace checks: `cargo fmt`, `cargo clippy`, `cargo test` `[explicit]`. Source: `Cargo.toml`, CI workflow.
- [x] Daemon side effects are best effort and their failures go to the event log as `<kind>-error` lines with an owner field (`issue` or `sprint`) `[implicit]`. Evidence: `crates/daemon/src/issues.rs:1409-1421` (`app-stop-error`), `issues.rs:547-562` (`github-error` with `(field, name)`). Confirmed: Yes.
- [x] Work the daemon owes on an issue is kept on its record until done, and `reconcile_issue` repairs what a restart or a failed step left undone `[implicit]`. Evidence: `IssueRecord.replies` ("kept until it is posted or its failure is recorded", `issues.rs:75-78`); `reconcile_issue` retries `Pushing` and `Committing` (`issues.rs:1383-1406`), called every pass (`lib.rs:552`). Confirmed: Yes.
- [x] Each event kind the daemon writes has a sentence in `dashboard/src/lib/vocabulary.ts`, and an unknown kind falls back to a generic sentence `[implicit]`. Evidence: `vocabulary.ts:989-992`, `docs/design/events-and-error-notices-design.md` row for event kinds. Confirmed: Yes.

#### Assumed Behaviors
- [x] `git worktree remove --force <path>` deletes a worktree that contains untracked and modified files and unregisters it. Plain `remove` refuses in that case. Evidence: git-worktree(1) "--force". Design effect: without `--force` no space would be freed. Confirmed: Yes.
- [x] `git worktree remove --force <path>` also removes the registration of a worktree whose directory is already gone, without touching other registrations, and `git branch -D` then succeeds. While the registration stays, `git branch -D` refuses the branch. Evidence: review finding I005 (reproduced in a disposable repository with Git 2.54.0); git-worktree(1) `remove`. Design effect: a checkout moved aside by rename is still unregistered by `git worktree remove --force` on its original path (`worktree::unregister`), and a stale registration is cleared the same way. Confirmed: Yes (reviewer's reproduction; a local re-run was not possible in this step).
- [x] `git branch -D` deletes a branch that git does not see as merged. The factory prefers squash merges (`crates/integrations/src/github.rs:951-953`), so `-d` would refuse. Confirmed: Yes.
- [x] git refuses to delete a branch that is checked out in a worktree, so the checkout must go before the branch. Evidence: git-branch(1). Confirmed: Yes.
- [x] A merged pull request's `head_sha` (`Pull.head_sha`, `github.rs:54-63`) is the head GitHub merged. The gate merges only that head (`merge(number, sha)` refuses another, `github.rs:578`, fake `fake_github.rs:638-641`). GitHub keeps `refs/pull/<n>/head` at it after the branch is deleted. Evidence: GitHub REST "Get a pull request" (`head.sha`); GitHub docs "Checking out pull requests locally" (`pull/ID/head`). Design effect: the merged head is the bound for deleting the local branch. Confirmed: Yes.
- [x] The merged copy of a file is in the commit the merge produced on the base, not in the pull request's head: with non-overlapping edits to the prototype on both branches, a squash merge's resulting base commit and the head hold different bytes. GitHub names that commit `merge_commit_sha` once the pull request is merged; it is reachable from the base branch. Evidence: review finding I001 (disposable squash-merge reproduction); GitHub REST "Get a pull request" (`merge_commit_sha`). `Pull` does not carry it today (`github.rs:54-63, 689-700`). Design effect: the prototype copy of a merged issue is read from `merge_commit_sha`. Confirmed: Yes.
- [x] `worktree::git` returns stdout trimmed (`crates/daemon/src/worktree.rs:20-22` through `run`), so a file read through it loses its final newline. Evidence: review finding I001. Design effect: the prototype copy is read through a byte-preserving blob read, not `git`. Confirmed: Yes.
- [x] `git worktree list --porcelain` prints one path per line, so a registered path that contains a newline spans two lines; `-z` ends each field with NUL and keeps the full path. `OVENSPRING_STATE_HOME` accepts any path from the environment (`crates/store/src/lib.rs:50-57, 86-89`). Evidence: review finding I005 (Git 2.54.0 reproduction); git-worktree(1) `-z`. Design effect: `worktree::unregister` reads the NUL-delimited list. Confirmed: Yes.
- [x] An approved recovery procedure is a child process the daemon does not kill when it exits, so it can still be running after a restart. Evidence: `recovery.rs:166-191` (spawned and awaited on a thread; nothing stops it on exit); `take_unfinished_recoveries`' own note "it may have finished, failed partway, or still be running" (`recovery.rs:253-255`); review finding I003. Design effect: a restart cannot take a marker as failed on the marker alone. Confirmed: Yes.
- [x] A lock on, or anything else passed through, the procedure's inherited stdout, stderr or stdin does not show that the procedure still runs: a foreground script can `exec >file 2>&1` and keep working in the checkout while the lock is free. Evidence: review finding I003, round 4 (disposable probe: `try_lock` returned `Ok` while the redirected script still wrote in the checkout). Design effect: liveness is read from the procedure's process, not from a descriptor it can redirect. Confirmed: Yes (reviewer's probe).
- [x] `exec` keeps the process ID, and redirections do not change it (POSIX `exec` family: the new process image keeps the process ID; the shell's `exec` with only redirections replaces no process). The procedure therefore keeps the pid it was spawned with for as long as it runs, however it redirects its streams. Design effect: the procedure is identified by its pid. Confirmed: Yes.
- [x] Today's direct spawn of the copied procedure (`Command::new(script)`, `recovery.rs:170-184`) fails with "Exec format error" for a file without an interpreter line, and that reason goes to the log. A shell `exec` of the same file runs it under `sh` instead (POSIX: on ENOEXEC the shell executes the file as a shell script). Evidence: review finding Conflict-002 (disposable probe). Design effect: the gate below may `exec` the procedure only after the daemon has checked that its first two bytes are `#!`; a file without them is not handed to any shell. Confirmed: Yes (reviewer's probe).
- [x] The POSIX `read` utility exits non-zero at end of file. A shell gate `read _ || exit 125` whose stdin is a pipe whose only writer is the daemon proceeds only when the daemon writes a line, and exits without running anything when the daemon dies first (its write end closes; Rust std creates pipes close-on-exec, so the child holds no write end). Checked locally: with an empty stdin the gate exited 125 without running the next command. Design effect: the procedure cannot run before its pid and start time are saved (review finding I003, round 2). Confirmed: Yes.
- [x] `ps -o lstart= -p <pid>` prints the process's start time and fails for a pid that does not exist (ps(1) on macOS and procps). Its format follows the locale, and it prints the start in local time (`localtime` in macOS ps, `localtime_r` in procps; review finding I003), so the daemon runs it with `TZ=UTC0` and `LC_ALL=C` set on that ps command's own environment, on both sides. The saved string then depends only on the process's start instant, not on the daemon's environment. A reused pid belongs to a process with another start time. Checked locally: a live pid printed its start time; a nonexistent pid exited 1; `env TZ=UTC0 LC_ALL=C ps -o lstart= -p <pid>` printed the same string whether the caller's TZ was UTC or Asia/Tokyo, while the read with only `LC_ALL=C` printed 03:29 and 12:29 for the same process. Design effect: pid plus start time names the procedure's process, and a reused pid is not taken for it. Confirmed: Yes.
- [x] The daemon acts on a changed item within 5 seconds, and the loop that reads the board runs every half second (`docs/design/factory-core-design.md` Non-Functional Requirements, Architecture Overview). `Daemon::tick` reads finished items before `reconcile` and must return from `reconcile` before the next pass (`crates/daemon/src/lib.rs:519-561`). Design effect: the release does no work in the pass whose time grows with the checkout's size, and does not wait on the `previews` lock. Confirmed: Yes.
- [x] `rename(2)` within one filesystem moves a directory in constant time, whatever it holds, and open files in it stay valid. `worktrees/`, `apps/` and the new `removing/` are all directories of the same state root (`crates/store/src/lib.rs:129-136`). Design effect: a checkout or app folder leaves its path in one rename inside the pass; deleting its files can then run off the loop. Confirmed: Yes.
- [ ] How long deleting a multi-GB checkout takes on the owner's machine. Not measured. Design effect: none. The deletion runs off the loop, so its duration only changes when the space is back, not how fast the daemon acts.

#### Quality Assurance Mechanisms
- [x] `cargo test --workspace`. Enforces: unit tests and `crates/cli/tests/*_int.rs` integration tests that use real git worktrees and FakeGitHub. Covers: `crates/**`. Status: `adopted`.
- [x] `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check`. Covers: `crates/**`. Status: `adopted`.
- [x] flow.rs action-list unit tests. Enforces: the exact actions of each ending. Config: `crates/core/src/flow.rs` tests. Status: `adopted` (they change, see Interface Change Matrix).
- [x] Dashboard lint, type check and unit tests (`dashboard/package.json`). Covers: `dashboard/src/lib/vocabulary.ts`. Status: `adopted`.

### Problem to Solve

Every finished issue keeps its checkout, with all the build output, dependencies and caches agents produced, under the state directory. Today that is 2.5 to 8.3 GB per issue and about 41 GB in all (`du` on `state/worktrees`, `sources/answers/GH-40-spec-36.md` § 1). The owner has no reason to look there.

### Current Challenges

- No code path removes a worktree. `worktree::prune` only forgets ones whose directory is already gone (`crates/daemon/src/worktree.rs:424-426`).
- Each ending emits its own action list: merge goes to `notify_dependents` (`issues.rs:515-531`), the requirements close to `[CloseOnTracker, NotifyDependents]` (`flow.rs:1081-1084`), and cancel or the lead's drop to `drop_issue` (`flow.rs:1976-1984`). The app is stopped in two of them and not in the requirements close.
- The only shared ending hook in `apply` is keyed on `is_finished()`, which includes Held. It fires on entering Held (work still under way) and misses Held → Merged and Held → Dropped (`issues.rs:368-371`).
- `apply` saves the new stage before its hooks run, and `end_work` can return an error (`issues.rs:358-371, 390-401`). Once saved as ended, the issue's pull request is no longer read (`pulls.rs:430-433`), so nothing replays the ending.
- Two kinds of work run in an issue's checkout off the daemon loop: a Preview start (`owner.rs:796-836`, serialized by `previews`) and an approved recovery procedure (`recovery.rs:134-192`, marked in `running-recoveries/`). Neither is among `end_work`'s launches.
- The prototype page is read from the checkout (`crates/daemon/src/history.rs:441-462`).

### Requirements

#### Functional Requirements

- FR-1: When an issue's work ends (it enters Merged or Dropped from any other stage, Held included), the daemon stops the issue's app and removes `apps/<key>` and `worktrees/<key>`. This is owed from the save that ends the issue and is carried out by one function every ending reaches, until it has run.
- FR-2: On Merged, the local branch `ovenspring/<key>` is deleted when the merged head contains its tip. Otherwise, and on Dropped, it is kept.
- FR-3: When the sprint ends, `worktrees/agreements-<id>` and its local branch are removed.
- FR-4: `worktrees/base` and the checkouts of Held issues stay. Issues that ended before this change are not touched.
- FR-5: The dashboard's prototype link for an ended issue keeps opening its committed prototype: the merged one for a merged issue, the one on the kept branch for a dropped issue.

#### Non-Functional Requirements

- **Failure visibility**: a cleanup step that fails is recorded once as an event naming its issue or sprint, and the rest of the ending still happens. A release that ran is not retried. Source: selected in Design Convergence, following the existing best-effort pattern (`app-stop-error`). A release that did not run (the daemon stopped, an earlier ending step failed, it waited on a recovery or a Preview start, or GitHub was out of reach) stays owed and runs on a later pass, as does a release whose history entry could not be written (`docs/design/issue-record-lifetime-design.md`), since the working record is removed only after that write. GitHub out of reach goes through the pass's existing `settle`, which retries it and shows GitHub unreachable. Any other failure to read the merge (a refused read, no merge commit, a refused fetch) does not hold the release: it runs with the branch kept and the prototype from the branch, and a `cleanup-error` says what could not be read. The ended issue is never stopped. `settle`'s stop path does not apply to an ended record (`flow.rs:909`; `issues.rs:365-367` clears `stopped` when the flow has nothing to resume).
- **Daemon responsiveness**: the existing contract stands: the daemon acts on a changed item within 5 seconds (`docs/design/factory-core-design.md` Non-Functional Requirements). The release adds to the pass only steps whose time does not grow with the checkout: one rename per folder, git calls that touch only the registration and the branch, and at most one GitHub read and one fetch on merge. Deleting the files runs off the loop. A release that finds a Preview start holding the `previews` lock does not wait for it and runs on a later pass. The app stop keeps its existing bound (up to 10 s, `app.rs:290-304`), which the ending already paid before this change (`notify_dependents`, `drop_issue`).

## Acceptance Criteria (AC) - EARS Format

### Issue ending

- [ ] **When** an issue's pull request is merged, by the factory's gate or by the owner on GitHub, from any stage Held included, the system shall leave no `worktrees/<key>`, no `apps/<key>` and no `refs/heads/ovenspring/<key>` in the repository. `git worktree list` shall no longer list the checkout, and `worktrees/base` shall be unchanged.
- [ ] **If** the owner merges on GitHub a pull request head that does not contain the local branch's tip (the factory had committed again and not pushed), **then** the system shall remove the checkout, keep `refs/heads/ovenspring/<key>` at that tip, and record a `cleanup-error` naming the issue and the kept branch.
- [ ] **When** an issue is dropped (the owner's cancel, a requirements close or the lead's drop, from any stage Held included), the system shall leave no `worktrees/<key>` and no `apps/<key>`. `refs/heads/ovenspring/<key>` shall remain at its last commit.
- [ ] **If** an ending issue's checkout directory is already gone but still registered, **then** the system shall remove that registration (and on merge delete the branch), and leave other worktree registrations unchanged.
- [ ] **While** an issue is Held, the system shall keep its `worktrees/<key>`.
- [ ] **If** a cleanup step fails, **then** the system shall record a `cleanup-error` event naming the issue (or sprint) with the error, and still carry out the remaining cleanup steps and the ending's other actions.
- [ ] **If** the daemon stops, or `end_work` fails, after an ending is saved and before its release has run, **then** the system shall carry out the release on a later pass. An issue that ended before this change shall keep its checkout.
- [ ] **If** GitHub is out of reach when a merged issue is released, **then** the system shall still have closed the issue on the tracker and deleted its GitHub branch, shall keep the checkout and the release owed, and shall release it on the first pass where GitHub answers. The issue stays Merged and is not stopped.
- [ ] **If** GitHub answers but the merge cannot be read (the pull request read is refused, it names no merge commit, or the fetch is refused), **then** the system shall release the checkout and the app folder, keep `refs/heads/ovenspring/<key>`, keep the prototype from the branch tip, record one `cleanup-error` naming the issue and what could not be read, and leave the issue Merged and not stopped.
- [ ] **When** an issue ends, the pass that releases it shall return without deleting the checkout's files: `worktrees/<key>` and `apps/<key>` are gone from their paths when the release returns, and their files are deleted off the loop. **While** a release is owed, a changed board item for another issue shall be taken up within 5 seconds, also when the deletion is slow or a Preview start holds the `previews` lock.

### Work under way in the checkout

- [ ] **While** an approved recovery procedure for the issue is running, including one still running after the daemon restarted, the system shall keep `worktrees/<key>`, and shall release it on the first pass after the procedure ends.
- [ ] **When** the daemon starts while a procedure is still marked under way, the system shall take it as failed with an unknown result on the first pass and not run it again, as today, whether or not it still runs. One still running stays recorded only to hold its issue's release, and is not reported again when it ends.
- [ ] **If** an approved procedure's first line does not name an interpreter (`#!`), **then** the system shall run none of it, not under `sh` either, write why it could not start to its log, and take it as failed, as Factory Core states.
- [ ] **If** the owner presses Preview for an ended issue, **then** the system shall reply that the issue has ended, and shall not create `apps/<key>` or start an app. This holds for a press accepted before the ending whose start had not yet begun, also while the release waits on a recovery.

### Sprint ending

- [ ] **When** a sprint ends after its agreements pull request merged, the system shall leave no `worktrees/agreements-<id>` and no `refs/heads/ovenspring/agreements-<id>`.
- [ ] **When** a sprint ends without an agreements pull request, the system shall end it with no `cleanup-error`.

### Prototype after the end

- [ ] **When** the prototype of a merged issue is requested (`GET /api/v1/issues/<key>/prototype`), the system shall serve the file byte for byte as it is in the commit the merge produced on the base (`merge_commit_sha`), including an edit the base had and the head did not and the file's final newline, even when the checkout held different bytes at the end, with the existing sandbox headers.
- [ ] **When** the prototype of a dropped issue is requested, the system shall serve the file as committed on the kept branch. **If** the prototype was never committed, **then** the system shall answer 404 "This issue has no prototype.".
- [ ] **While** an issue's checkout exists, the system shall serve the prototype from the checkout as today, and a prototype path leading out of it shall still not be served.

## Existing Codebase Analysis

### Implementation Path Mapping
| Type | Path | Description |
|------|------|-------------|
| Existing | `crates/core/src/flow.rs` | `Stage::is_finished`; `drop_issue` action list with `Action::StopApp` |
| Existing | `crates/daemon/src/issues.rs` | `IssueRecord`; `Daemon::apply` ending save; `reconcile`; `notify_dependents` (merged: tracker, remote branch, `stop_app`); `stop_app` |
| Existing | `crates/daemon/src/worktree.rs` | `ensure`, `ensure_detached`, `prune`, `branch_for`, `git`, `git_remote` |
| Existing | `crates/daemon/src/app.rs` | `App::stop`, `App::dir` |
| Existing | `crates/daemon/src/recovery.rs` | `run_recovery`, `running-recoveries/` markers, `take_recoveries` |
| Existing | `crates/daemon/src/sprint.rs` | `end_sprint` |
| Existing | `crates/daemon/src/history.rs` | `prototype_html` |
| Existing | `crates/daemon/src/owner.rs` | `preview` |
| Existing | `crates/store/src/lib.rs` | `Store::open` layout, `Store::worktree` |
| Existing | `crates/cli/tests/support/fake_github.rs` | FakeGitHub remote and pulls |
| Existing | `dashboard/src/lib/vocabulary.ts` | event sentences |
| Existing | `docs/design/factory-core-design.md` | § Worktrees and apps |
| New | none | no new file; functions are added beside their owners |

### Integration Points
- **Integration Target**: `Daemon::apply` (every issue transition). **Invocation Method**: the save that enters Merged or Dropped sets `release_due`. Before that save, `apply` removes the run's snapshot `sources/issues/<key>.md`; when the removal fails it returns `Err` with nothing saved, and the ending fact comes again on a later pass (`docs/design/issue-record-lifetime-design.md` § Selected Design 1).
- **Integration Target**: `Daemon::reconcile` (every pass, every record, after the pull requests and cancels are taken in). **Invocation Method**: a record with `release_due` gets `end_work` then `release_issue`. Only GitHub out of reach and a failure to write the history entry come back as `Err`; `reconcile` gives it to `settle` under its own operation ("releasing what it used on disk"), which retries it.
- **Integration Target**: `Daemon::end_sprint` (the only sprint ending, `crates/core/src/sprint.rs:226-237`). **Invocation Method**: called directly after the ended sprint record is written.

### Code Inspection Evidence

| File/Function | Relevance |
|---------------|-----------|
| `crates/daemon/src/issues.rs:355-381 apply` | Sees `from` and the new stage for every fact of every ending: the one ending point. Saves before its hooks; any `?` error after the save skips the fact event and the ending's actions (`act`), and nothing replays them for an ended record (`pulls.rs:426-436`) |
| `crates/daemon/src/issues.rs:390-401 end_work` | Stops the issue's launches; idempotent over active items. Also called from stop and resume (`stops.rs:216, 248`), so cleanup cannot live there |
| `crates/daemon/src/issues.rs:1367-1406 reconcile / reconcile_issue` | Per-pass repair over every record, each settled per issue; the place an owed release is carried out |
| `crates/daemon/src/pulls.rs:426-436 observe_pull` | Reads the PR (with `head_sha`) until the issue has ended; never again after |
| `crates/core/src/flow.rs:1976-1993 drop_issue / canceled` | The only producer of `Action::StopApp` |
| `crates/daemon/src/issues.rs:511-531 notify_dependents` | Merged branch calls `stop_app` |
| `crates/daemon/src/app.rs:47-65, 123-148, 173-188, 216-229, 290-304` | `apps/<key>` layout; `start` creates it; stop waits up to 10 s then kills the process group, whose cwd is the worktree. `issues.rs:1409-1421 stop_app` wraps it and logs `app-stop-error` |
| `crates/daemon/src/owner.rs:796-836 preview` | Starts an app on a thread after taking the `previews` lock, without checking the stage; `App::port`/`env` create `apps/<key>` |
| `crates/daemon/src/recovery.rs:134-192, 197-260` | Recovery runs in the issue's worktree on a thread; `running-recoveries/<decision>.json` names the issue until `take_recoveries` removes it. On the first pass after a restart, `take_unfinished_recoveries` takes every marker as failed, though the procedure may still run |
| `crates/daemon/src/app.rs:276-286 alive` | Existing liveness check of a pid through `ps -o stat=` (a zombie does not count); the identity check of a recovery procedure sits beside it |
| `crates/daemon/src/stops.rs:55-160 settle`, `stops.rs:170-183 unreachable` | Per-issue failure handling: unreachable service retried; other failures stop the issue on the second pass in a row. `unreachable` is the existing judgment of "service out of reach" for GitHub API and git errors |
| `crates/core/src/flow.rs:909`, `crates/daemon/src/issues.rs:365-367` | `Fact::Stopped` is ignored for a finished stage, and `apply` clears `stopped` when the flow has nothing to resume, so `settle` cannot stop an ended issue |
| `crates/daemon/src/lib.rs:489-561 tick`, `lib.rs:423-450 recover` | One pass reads finished items before `reconcile` and returns from it before the next pass; `recover` resumes stopped issues before the first `tick` takes leftover recovery markers |
| `crates/daemon/src/worktree.rs:349-389 ensure` | Rebuilds a checkout from a kept `refs/heads/ovenspring/<key>` |
| `crates/daemon/src/sprint.rs:479-488, 645-652, 686-689, 772-787` | Agreements checkout created by `ensure`; both merge observations reach `end_sprint` |
| `crates/daemon/src/history.rs:441-462 prototype_html` | Reads the prototype from the checkout, with a containment check |
| `crates/daemon/src/owner.rs:580-608 supersede_open_decisions` | Supersedes open decisions at the end. A Preview button on a non-decision message (the ready message) can still be pressed |
| `crates/daemon/src/records.rs:246`, `pulls.rs:431`, `flow.rs:897, 1940, 1989` | Each repeats `matches!(stage, Merged \| Dropped)`, the same "ended" set this design names |

### Fact Disposition Table

| Fact ID | Focus Area | Disposition | Rationale | Evidence |
|---------|------------|-------------|-----------|----------|
| crates/daemon/src/issues.rs:Daemon::apply | The one place every issue ending already passes | transform | The save that enters {Merged, Dropped} from any other stage (Held included) also sets `record.release_due = true`. Before that save, the removal of the run's snapshot (`docs/design/issue-record-lifetime-design.md`) is the one prerequisite: when it fails, `apply` returns `Err` without saving, so neither the ending nor its actions happen, and the ending fact comes again on a later pass. After a successful save, its `is_finished` hook (`end_work`, `supersede_open_decisions`), the fact event and the ending's actions (tracker close, GitHub branch deletion, dependents) run as today. `reconcile`, later in the same pass and on every pass after, runs `end_work` and `release_issue` for each due record, so no new fallible operation stands between the ending save and the ending's actions. Entering Held sets nothing. Records ended before this change have no `release_due` and are never released. | crates/daemon/src/issues.rs:355-381, 1383-1406; crates/core/src/flow.rs:235-237, 922-929, 1940-1943, 1985-1993; crates/cli/tests/outside_change_int.rs:327 |
| crates/daemon/src/worktree.rs:ensure | Checkout lifecycle: created, never removed; recreated on demand | transform | `ensure` is preserved. A checkout leaves `worktrees/<name>` by one rename into `removing/` (`Daemon::discard`, its files deleted off the loop). `worktree::unregister` (`git worktree remove --force` on the original path, now a registration without a directory; no-op when not registered) and `worktree::delete_branch` (`update-ref -d` against the tip the release judged, so a commit made since is kept; refused while another worktree has the branch checked out) are added beside `ensure` and run in `paths.repo`. Unregistering precedes branch deletion. A kept branch still lets `ensure` rebuild the checkout at the now free path, while the old files may still be deleting. | crates/daemon/src/worktree.rs:349-389, 424-426; crates/daemon/src/lib.rs:603-611, 650; review finding I005 |
| crates/daemon/src/issues.rs:close_pull | Dropped issue's branch is kept for re-take-up | preserve | The local and remote branches of a dropped issue stay. Only the checkout and app folder go (owner's answer 2). | crates/daemon/src/issues.rs:582-583; crates/core/src/flow.rs:1974-1975; crates/daemon/src/issues.rs:339-347; crates/daemon/src/sprint.rs:433-441 |
| crates/daemon/src/history.rs:prototype_html | Dashboard prototype page of a finished issue | transform | Before the checkout is removed, `release_issue` writes the prototype file's exact bytes as committed in the ending's commit (the merge's resulting commit `merge_commit_sha`, or the kept branch tip) to `history/<sprint>/<key>.html`, the copy of the run in that sprint (`docs/design/issue-record-lifetime-design.md`). `prototype_html` serves the contained checkout file for the working record while the checkout exists, as today, and otherwise that run's copy. | crates/daemon/src/history.rs:441-462; crates/server/src/api.rs:190-203; factory/steps/prototype.md:34; crates/daemon/src/issues.rs:1259 (commit uses `git add -A`); crates/integrations/src/github.rs:54-63, 579-582, 951-955; crates/cli/tests/dashboard_int.rs:1775 |
| crates/daemon/src/sprint.rs:end_sprint | Agreements checkout ending | transform | `end_sprint` calls `remove_checkout(("sprint", id), "agreements-<id>", LocalBranch::Delete { tip })` with the branch's current tip (`Keep` when there is no branch), which is a no-op when the sprint never created the checkout. | crates/daemon/src/sprint.rs:479-488, 645-652, 686-689, 772-787; crates/core/src/sprint.rs:226-237 |
| crates/daemon/src/owner.rs:preview | Owner's Slack preview reads the worktree and recreates apps/<issue> | transform | `preview` refuses an issue whose stage has ended, through the existing `preview_refused` reply. Its worker, once it holds the `previews` lock, reads the issue's record and starts nothing when its stage has ended or the record is gone. The ending is saved before any release, so a worker that takes the lock after that save starts nothing, whether the release ran, waits on a recovery, or has not run yet. `release_issue` takes the same lock with `try_lock` while it stops the app and moves the folders aside; when a start holds it, the release returns still due and runs on a later pass, so a start that took the lock before the ending finishes first and is then stopped, and the pass never waits on a start. The Preview contract in `docs/design/owner-interface-design.md` is qualified accordingly (Change Impact Map). | crates/daemon/src/owner.rs:561, 793-836; crates/daemon/src/app.rs:69-96, 123-148; crates/daemon/src/owner.rs:506-517, 596-608; docs/prd/owner-decisions-in-slack-prd.md AC-031 |
| crates/daemon/src/recovery.rs:run_recovery | Approved recovery runs in the issue checkout off the loop | transform | `run_recovery` writes the `running-recoveries/` marker as today. It then reads the copied procedure's first two bytes: when they are not `#!`, it writes "<file>: cannot start: its first line does not name an interpreter" to the log, runs nothing, and reports the procedure as failed, as a start failure is today. Otherwise it spawns the procedure behind a gate: `sh -c 'read _ \|\| exit 125; exec "$0"' <script>` with a piped stdin, the log as stdout and stderr, in the checkout. It saves the child's pid and its start time (`ps -o lstart=` run with `TZ=UTC0` and `LC_ALL=C` in its own environment) in the marker, and only then writes one line to the gate and closes the pipe, so the script runs, as written by its interpreter line, only once its identity is saved; `exec` keeps that pid however the script redirects its streams. On the first pass after a start, `take_unfinished_recoveries` takes every unreported marker as failed with an unknown result, as today and as Factory Core states. A marker whose pid still runs with the saved start time is not deleted: it is rewritten with `reported: true`. Each later pass deletes the `reported` markers whose process has ended, and reports nothing for them. `release_issue` waits while any marker names the issue: it returns with the release still due, and the first pass after the marker is gone releases. | crates/daemon/src/recovery.rs:24-27, 134-192, 197-260; crates/daemon/src/app.rs:276-286; docs/design/factory-core-design.md § Exceptions, recovery and resilience (Recovery procedures); review findings I003 round 4, Conflict-002, Conflict-004 |

## Design

### Change Impact Map

```yaml
Change Target: the end of an issue's work and of a sprint
Direct Impact:
  - crates/core/src/flow.rs: Stage::has_ended added; Action::StopApp removed from drop_issue and the enum; the repeated Merged|Dropped matches use has_ended; action-list tests updated
  - crates/daemon/src/issues.rs: IssueRecord.release_due; apply sets it in the ending save; reconcile carries out a due release (end_work, release_issue), settling only GitHub out of reach; release_issue and remove_checkout added; notify_dependents loses stop_app; the StopApp arm goes
  - crates/daemon/src/stops.rs: `unreachable` becomes pub(crate) so release_issue can tell GitHub out of reach from a refused read
  - crates/daemon/src/worktree.rs: unregister (by NUL-delimited registration), delete_branch, read_blob (byte-preserving) added
  - crates/daemon/src/issues.rs (beside remove_checkout): Daemon::discard (rename into removing/, delete off the loop), the channel the pass drains for deletion failures, and the restart sweep of removing/
  - crates/daemon/src/recovery.rs: Running gains pid, start time and reported (serde default); run_recovery refuses a procedure whose first bytes are not `#!`, spawns the others behind a stdin gate, saves pid and start time, then opens the gate; after a restart every unreported marker is taken as failed as today, and one whose process still runs is kept as reported until its process ends; a query whether a marker names an issue
  - crates/daemon/src/app.rs: a start-time read of a pid (`ps -o lstart=` with `TZ=UTC0` and `LC_ALL=C` set on the ps command) beside `alive`
  - crates/daemon/src/lib.rs: tick takes in finished deletions; start sweeps removing/
  - crates/integrations/src/github.rs: Pull.merge_commit_sha parsed from the pull request
  - crates/daemon/src/sprint.rs: end_sprint removes the agreements checkout
  - crates/daemon/src/history.rs: prototype_html reads the checkout first, then the kept copy; the path rule is shared with release_issue
  - crates/daemon/src/owner.rs: preview refuses an ended issue; its worker starts nothing when the checkout is gone
  - crates/daemon/src/records.rs, crates/daemon/src/pulls.rs: Merged|Dropped matches use has_ended
  - crates/store/src/lib.rs: "removing" in the layout; the kept prototype at `history/<sprint>/<key>.html` (`docs/design/issue-record-lifetime-design.md`)
  - crates/cli/tests/support/fake_github.rs: writes refs/pull/<n>/head in its remote when a pull's head is set; records the commit its merge creates as merge_commit_sha
  - dashboard/src/lib/vocabulary.ts: sentence for cleanup-error
  - docs/design/factory-core-design.md: § Worktrees and apps states the end of a checkout (released by the daemon when the issue ends, its files deleted off the loop); Main Components › Step flow drops `StopApp` from the `Action` list; Selected Design › Issue states, the dropped line says the daemon's release stops the app and removes the checkout and app folder, the branch kept; § Recovery procedures adds that a procedure found still running at start is reported as today and still holds its issue's release until its process ends
  - docs/design/owner-interface-design.md: Acceptance Criteria › Channel (AC-031 line), Data Flow (Preview line) and Main Components › Channel: Preview starts the app for an issue whose work has not ended; for an ended issue, including a press queued before the end, it replies that the issue has ended and starts nothing
Indirect Impact:
  - The pass in which an issue ends now includes, in reconcile, renames of its folders, git calls on the registration and branch, and on merge one GitHub read of the pull request and one fetch; the file deletion runs off the loop
  - Integration tests that inspect an ended issue's worktree must read from origin or the kept branch instead
No Ripple Effect:
  - SprintState shape; IssueRecord keeps every existing field (release_due is additive, default false)
  - The ending actions ClosePull, CloseOnTracker, NotifyDependents and the remote branch deletion
  - worktrees/base, Held issues, stop/resume of an issue (end_work unchanged)
  - Slack error notices (cleanup-error is a logged event like app-stop-error, not a tracked failure)
```

### Interface Change Matrix

| Existing | New | Conversion Required | Compatibility Method |
|----------|-----|--------------------|--------------------|
| `Action::StopApp` in `drop_issue` | removed from `drop_issue` and the enum; `release_issue` stops the app for every ending | No | Internal enum; flow.rs tests at the cancel and drop cases drop `StopApp` from their expected lists; Factory Core's `Action` list is updated with it |
| `notify_dependents` Merged: `stop_app(key)` | removed (done by `release_issue`) | No | Internal |
| `matches!(stage, Merged \| Dropped)` (6 sites) | `stage.has_ended()` | No | Same truth table |
| `IssueRecord` JSON | adds `release_due: bool` | No | `#[serde(default)]`: existing records read as `false`, so issues ended before this change are never released |
| `Pull` | adds `merge_commit_sha: Option<String>` | No | Internal struct; `None` while unmerged or when GitHub omits it; FakeGitHub and other constructors set it |
| `prototype_html(store, key)` reads the worktree | `prototype_html(store, key, sprint)` (`docs/design/issue-record-lifetime-design.md`); contained worktree file when the run is the working record and the checkout exists, else `history/<sprint>/<key>.html` | Yes | Same `Option<String>`; the server passes the optional `sprint` query |
| — | `worktree::unregister(repo, store, name)`, `worktree::delete_branch(repo, name)`, `worktree::read_blob(repo, commit, path)` | No | New functions |
| — | `Daemon::discard(owner, path)`; `<state>/removing/` | No | New method and state directory; leftovers deleted again at start |
| recovery marker `Running { issue }` | adds `pid`, `started`, `reported` | No | `#[serde(default)]`: an older marker reads as no pid, not reported, and is taken as failed on the first pass, as today |
| — | event `cleanup-error {issue \| sprint, error}` | No | Additive event kind with a vocabulary sentence |

### Architecture Overview

The daemon remains the only owner of side effects (ADR-0007). An issue's resources are released in one daemon function, `release_issue`. The obligation is written on the issue record in the same save that ends the issue, so it survives anything that happens after that save. `apply`, which sees every stage change, only writes it; `reconcile`, which already repairs per-issue work on every pass, carries it out, after the ending's own actions have run. The sprint flow reuses the checkout part (`remove_checkout`) at its single ending. Inside the pass, a release only moves folders aside and changes git's registration and branches; `discard` deletes the moved files on a thread, and the pass takes in their result the way it takes in finished launches and recoveries.

### Data Flow

```
Fact → flow::next → record saved (entering Merged/Dropped: release_due = true)
  ├─ is_finished entered (unchanged): end_work (stop launches, archive items), supersede_open_decisions
  ├─ fact event (unchanged)
  └─ actions (unchanged: ClosePull, CloseOnTracker, NotifyDependents: tracker close, GitHub branch deletion …)

each pass, reconcile, for a record with release_due:
  settle(key, "releasing what it used on disk", end_work(key) then release_issue(key))   // Err only when GitHub is out of reach
  release_issue(key):
     0. a running-recoveries marker names key → return Ok (still due)
        previews.try_lock() held by a Preview start → return Ok (still due)
        Merged: pull = github.pull(pr): merge_commit_sha (prototype source), head_sha (branch bound)
                git_remote fetch origin <base> refs/pull/<n>/head
                out of reach (stops::unreachable) → return Err, nothing removed, still due
                refused, or no merge_commit_sha → cleanup-error naming what could not be read;
                         prototype source = kept branch tip, branch = Keep
        Dropped: kept = refs/heads/ovenspring/<key> (if it exists)
     holding the previews lock:
     1. stop_app(key) (existing; up to 10 s), then discard(("issue", key), apps/<key>)
     2. keep prototype: worktree::read_blob(<merge_commit_sha | kept>, <prototype path>) → history/<sprint>/<key>.html (exact bytes; directory created first)
     3. remove_checkout(("issue", key), key, branch decision)
          discard(("issue", key), worktrees/<key>)   (when the directory exists; a failed rename stops here: checkout, registration and branch stay)
          worktree::unregister → git worktree remove --force worktrees/<key> (when registered per `list --porcelain -z`; the directory is already gone)
          Merged and tip ⊆ head_sha: worktree::delete_branch → git update-ref -d refs/heads/ovenspring/<key> <tip>
          Merged and tip ⊄ head_sha: branch kept, cleanup-error naming it
     each failing step → event cleanup-error {issue: key, error}; next step still runs
     4. remove plans/<key>.md, plans/tasks/<key>-task-*.md, sources/comments/<key>-*.md (a failure: cleanup-error, next step still runs)
     5. write history/<sprint>/<key>.json (release_due = false)   // a failed write: Err, still due, settled under the same operation
        then remove issues/<key>.json (issue-record-lifetime-design)

discard((field, name), path):
     rename path → removing/<folder name>.<unique suffix>    (one rename, same state root)
     thread: fs::remove_dir_all(moved path) → removals channel {field, name, path, error?}
each pass, at its start: take in finished removals; a failed one → cleanup-error {field: name, error}
daemon start: each entry left in removing/ is deleted again on a thread (a stop mid-deletion)

end_sprint → ended record written → remove_checkout(("sprint", id), "agreements-<id>", Delete) → next sprint begins

GET /api/v1/issues/<key>/prototype[?sprint=<id>] → prototype_html → the working record's contained worktree file if the checkout exists, else history/<sprint>/<key>.html of the run shown
```

### Integration Points List

| Integration Point | Location | Old Implementation | New Implementation | Switching Method | Verification Method |
|-------------------|----------|-------------------|-------------------|------------------|-------------------|
| Issue ending | `Daemon::apply` | none for resources; app stopped per ending | `release_due` set in the ending save | field in the save | merge, held-merge and cancel integration tests assert disk state after one `tick` |
| Owed release | `Daemon::reconcile` | none | `end_work` + `release_issue` for a due record; GitHub out of reach under its own `settle` | direct call | interrupted-release, GitHub-out-of-reach and refused-read integration tests |
| File deletion | `Daemon::discard`, `tick` | none | rename into `removing/`, delete on a thread, result taken in at the next pass | direct call | a release returns with the paths gone while a held-open deletion still runs; a failed deletion logs `cleanup-error` |
| Sprint ending | `Daemon::end_sprint` | none | `remove_checkout` for `agreements-<id>` | direct call | sprint integration tests with and without agreements |
| Prototype read | `history::prototype_html` | worktree file | worktree file, then kept copy | read order | prototype integration tests after a merge and a cancel |
| Preview | `owner::preview` | starts from worktree | refuses an ended issue; worker checks the record's stage under the lock | early return | preview tests on an ended issue and on a press accepted before the end |
| Recovery marker | `recovery::run_recovery`, `take_unfinished_recoveries`, `take_recoveries` | marker holds only the issue; every marker taken as failed after a restart | a procedure without `#!` is refused before any spawn; the marker also holds the procedure's pid and start time, saved before the gate lets the script run; after a restart every marker is still taken as failed on the first pass, and one whose process still runs stays, marked reported, until it ends | `#!` check, stdin gate, then pid and start time | restart tests: the daemon stops before the gate opens, and while a script that redirected its streams still runs; a procedure without an interpreter line runs nothing |

### Main Components

#### `Stage::has_ended` (`crates/core/src/flow.rs`)
- **Responsibility**: names the set {Merged, Dropped}: the issue's work is over and does not resume. `is_finished` stays as it is (it includes Held, for counting and `end_work`).
- **Interface**: `pub fn has_ended(&self) -> bool`.

#### `IssueRecord.release_due` (`crates/daemon/src/issues.rs`)
- **Responsibility**: the release this issue is owed. Set only by `apply`, in the save whose transition enters {Merged, Dropped} from a stage outside it. Read by `reconcile`. `release_issue` ends, once its steps have run, by writing the record with `release_due` false to `history/<sprint>/<key>.json` and then removing `issues/<key>.json` (`docs/design/issue-record-lifetime-design.md`).
- **Interface**: `#[serde(default)] pub release_due: bool`.

#### `Daemon::release_issue` (`crates/daemon/src/issues.rs`)
- **Responsibility**: release everything the factory used for one ended issue, in dependency order: app, prototype copy, checkout, and the branch when the merge holds it.
- **Interface**: `fn release_issue(&mut self, key: &str) -> Result<(), DaemonError>`, called only from `reconcile`. It returns `Ok` without changing anything while a recovery marker names the issue or a Preview start holds the `previews` lock (`try_lock`). It returns `Err` (release still due) only when a merged issue's pull request read or fetch fails with GitHub out of reach, as `stops::unreachable` judges it, or when writing the history entry fails (the working record then stays, due, and the release runs again); `reconcile` passes that error to `settle` under the operation "releasing what it used on disk", separate from the existing filing/commit/push repair, which retries it and shows GitHub unreachable. A refused read, a pull request without `merge_commit_sha`, or a refused fetch does not hold the release: one `cleanup-error` names what could not be read, the branch is kept, and the prototype is copied from the kept branch tip. Otherwise every cleanup step runs, each cleanup step's failure becomes a `cleanup-error`, and the record moves into the sprint's history, which ends the release. No path through it stops the issue: an ended record cannot be stopped (`flow.rs:909`).
- **Dependencies**: `recovery`'s marker query, `GitHub::pull`, `git_remote` fetch, `stops::unreachable`, `stop_app`, `discard`, the prototype path rule, `worktree::read_blob`, `remove_checkout`, the `previews` lock.

#### `Daemon::remove_checkout` (`crates/daemon/src/issues.rs`, used by `sprint.rs`)
- **Responsibility**: remove a named checkout under `worktrees/` (moved aside by `discard`, then unregistered), and its local branch when asked, logging failures under their owner. When the rename fails, it stops there: the checkout keeps its directory, registration and branch, and one `cleanup-error` names it.
- **Interface**: `pub(crate) fn remove_checkout(&self, (field, name): (&str, &str), checkout: &str, branch: LocalBranch)` with `enum LocalBranch { Delete { tip }, Keep }`. The owner pair follows `delete_branch`'s `(field, name)` convention. `release_issue` passes `Delete` only for a merged issue whose branch tip the merged head contains (`git merge-base --is-ancestor <tip> <merged>`); a missing branch is `Keep` with nothing to do.

#### `Daemon::discard` (`crates/daemon/src/issues.rs`)
- **Responsibility**: take a folder off its path inside the pass and free its space off the loop. It renames the folder to a fresh name under `<state>/removing/` (the folder's name with a suffix that makes it unique, so a checkout rebuilt at the same path by `ensure` never meets the old files), then spawns a thread that runs `fs::remove_dir_all` on the moved folder and sends `{field, name, path, error}` on the daemon's removals channel. `tick` takes in that channel first, beside finished launches, and writes one `cleanup-error` per failed deletion. At daemon start, each entry left in `removing/` (a stop mid-deletion) is deleted again the same way, its failure logged with the path and no owner field.
- **Interface**: `pub(crate) fn discard(&self, (field, name): (&str, &str), path: &Path) -> Result<(), std::io::Error>`; `Ok` when the path does not exist; `Err` only when the rename fails.

#### `worktree::unregister` / `worktree::delete_branch` (`crates/daemon/src/worktree.rs`)
- **Responsibility**: the git operations, in `paths.repo`.
- **Interface**: `pub fn unregister(repo: &Path, store: &Store, name: &str) -> Result<(), GitError>`: when `git worktree list --porcelain -z` has a `worktree <path>` field (fields split on NUL, so a path with a newline stays whole) equal to `store.worktree(name)` (compared after canonicalizing the existing `worktrees/` parent and joining the name), run `git worktree remove --force <path>`, which only removes the registration since the directory is already gone; otherwise `Ok(())`. It never runs `git worktree prune`. `pub fn delete_branch(repo: &Path, name: &str, tip: &str) -> Result<(), GitError>`: an error, the branch kept, when a registered worktree has `refs/heads/<branch_for(name)>` checked out; otherwise `git update-ref -d refs/heads/<branch> <tip>`, which deletes the branch only while it still points at `tip` and is an error otherwise. `pub fn branch_tip(repo, name) -> Option<String>` reads the tip the caller judges. `pub fn read_blob(repo: &Path, commit: &str, path: &str) -> Result<Option<Vec<u8>>, GitError>`: runs `git cat-file blob <commit>:<path>` and returns its stdout untouched (no trimming, no UTF-8 conversion); `None` when the commit does not hold the path.

#### Recovery markers (`crates/daemon/src/recovery.rs`)
- **Responsibility**: `Running` gains `pid: Option<u32>`, `started: Option<String>` and `reported: bool` (all `#[serde(default)]`). `run_recovery` refuses a copied procedure whose first two bytes are not `#!` (reason in the log, taken as failed, nothing spawned). It spawns the others behind the stdin gate, writes the child's pid and start time (`ps -o lstart=` with `TZ=UTC0` and `LC_ALL=C` on the ps command, the read beside `app::alive`) into the marker, and only then opens the gate. A marker without a pid therefore means nothing ran. `take_unfinished_recoveries` (first pass after a start) takes every marker without `reported` as failed with an unknown result, as today, queuing the result with whether its process may still run. When `take_recoveries` takes that result in, the marker is deleted, except one whose process may still run, which is rewritten with `reported: true` instead; a marker already gone is no error. `take_recoveries`, on every pass, deletes each `reported` marker whose process has ended, with no event and no fact. A process may still run when `ps` shows its pid with the saved start time, or when `ps` cannot say (it fails other than for a missing pid); it has ended when no process has the pid, only an unreaped exited one (a zombie) has it, or the pid has another start time. A `reported` marker is never reported again, also after a further restart. Markers this run writes are never `reported`, so the per-pass scan never touches them. A query `recovery_names(key)` tells `release_issue` whether any marker names the issue.

#### Preview worker (`crates/daemon/src/owner.rs`)
- **Responsibility**: after taking the `previews` lock and before `App::start`, read the issue's record (`Store` reads from the state path the worker already holds); when the record is gone or its stage `has_ended()`, reply "<key> has ended, so there is nothing to preview" and start nothing. The ending's save precedes every release, and `release_issue` stops the app and moves the folders aside only while holding the same lock (taken with `try_lock`; a held lock defers the release to a later pass), so a worker either took the lock before the ending (its start finishes, and a later release stops that app) or sees the ended stage, also while the release still waits on a recovery.

#### Kept prototype (`crates/store/src/lib.rs`, `crates/daemon/src/history.rs`)
- **Responsibility**: the copy is `history/<sprint>/<key>.html` (`records::history_prototype`, `docs/design/issue-record-lifetime-design.md`), one per run and sprint, so two sprints' runs of one key each keep their own; a held run carried into a later sprint keeps one in the sprint it leaves. `history` gets a shared path rule: the prototype output's path must be relative with no `..` component. For the checkout it is also canonicalized and must stay inside it (today's rule). `release_issue` writes `read_blob(<commit>, <path>)` to the copy byte for byte, where `<commit>` is the merge's resulting commit `merge_commit_sha` (Merged) or the kept branch tip (Dropped). No commit, no prototype output, or a path absent in that commit means no copy, and the issue answers 404 after the checkout goes.

### Selected Design

**One ending point that survives the save.** The save in `Daemon::apply` that enters {Merged, Dropped} from any other stage also sets `release_due`. The only other change to `apply` comes before that save: the run's snapshot is removed, and a failed removal returns `Err` with nothing saved, so the ending fact comes again and nothing after the save is skipped (`docs/design/issue-record-lifetime-design.md` § Selected Design 1). Its hook, fact event and the ending's actions (tracker close, GitHub branch deletion, dependents) run as today, so the release adds no fallible operation before them: an `Err` in `apply` after the save skips the actions, and nothing replays them for an ended record (`pulls.rs:426-436`, review finding I002). `reconcile`, which runs later in every pass (`lib.rs` `tick`, after the pull requests and cancels are taken in), runs `end_work` (idempotent; it stops the issue's launches, whose cwd is the checkout) and `release_issue` for each due record, so an issue is normally released in the pass that ended it. Every way an issue ends (gate merge, owner's merge on GitHub, cancel, requirements close, lead's drop) goes through `apply`'s save, so no ending needs wiring of its own. This is the owner's "one point, whatever ended it". Because the obligation is in the record written by the ending itself, anything after that save (an `end_work` error, a failed decision supersession, the daemon stopping) leaves it due for the next `reconcile`. Only GitHub out of reach and a failed history write go through `settle`, under their own operation, so they are retried without counting against the issue's other repairs. A history write must succeed before the working record is removed, or the ended issue would lose both. Every other failure is a `cleanup-error` and the release goes on, because `settle`'s second-failure stop cannot apply to an ended record: `Fact::Stopped` is ignored for a finished stage (`flow.rs:909`) and `apply` clears `stopped` when nothing can resume (`issues.rs:365-367`), so a persistent failure routed there would repeat on every pass with no outcome (review finding Conflict-005). This follows the repository's pattern for owed work (`IssueRecord.replies`, the `Pushing`/`Committing` repair). Records that ended before this change carry no flag, so they stay untouched (non-goal). Doing the release before the save was rejected: an ending that came from an owner command (cancel) is not replayed, so a stop between release and save would leave a running issue without its checkout.

`release_issue` stops the app first, since its process group runs in the checkout. That makes the two existing stop sites, `Action::StopApp` in `drop_issue` and `stop_app` in `notify_dependents`' merged branch, second implementations of the same responsibility, so both are removed. The requirements close, which never stopped the app, is now covered as well.

**Work running in the checkout off the loop.** An approved recovery runs a script in the checkout and is tracked by its `running-recoveries/` marker. `release_issue` waits (returns with the release still due) while a marker names the issue; when the procedure ends, `take_recoveries` removes the marker, and the next pass releases. The procedure is not killed when the daemon exits, so after a restart a marker alone cannot say whether it still runs (review finding I003). The evidence must be something the script cannot give up while it runs. Its inherited streams are not: a lock on the log it writes is freed by a foreground `exec >file 2>&1` while the script keeps working (I003, round 4). Its process is: `exec` keeps the pid, whatever it redirects. So the marker records the procedure's pid and start time, and the procedure cannot run before they are saved: `run_recovery` spawns it behind a stdin gate (`sh -c 'read _ || exit 125; exec "$0"' <script>`), saves the child's pid and `ps -o lstart=` start time in the marker (the ps command runs with `TZ=UTC0` and `LC_ALL=C`, here and in every later comparison, so a daemon restarted under another timezone or locale reads the same string for the same process), and then writes one line to the gate. If the daemon stops before that line, the gate reads end of file and exits, so a marker without a pid means nothing ran (I003, round 2). A pid that later names another process does not match the saved start time. The gate's shell must not change how the procedure is executed. A shell's `exec` runs a file without an interpreter line as a shell script, while today's direct spawn fails it with "Exec format error" (review finding Conflict-002). So before spawning, `run_recovery` checks that the copied file begins with `#!`. A file that does not is refused with the reason in its log and runs nothing, as Factory Core states ("executed as it is (its first line names its interpreter) … or why it could not start"). Every file the gate execs names its interpreter, and the kernel runs it by that line.

What a restart reports does not change: Factory Core states that a procedure still marked under way when the factory starts is taken as failed with an unknown result and not run again, and that each stopped issue runs its stopped operation again on start (`docs/design/factory-core-design.md` § Recovery procedures; `lib.rs:423-450`). The first pass still does exactly that for every marker. The only difference is what happens to the marker file: one whose process still runs with its saved start time stays, marked `reported`, and is deleted, silently, on the first pass after its process ends. It does one thing: `release_issue` sees a marker naming the issue and keeps the checkout. So an ended issue's checkout is not deleted under a procedure still working in it, and an issue or sprint still awaiting the procedure is handled at start as today (review finding Conflict-004). Every marker the first scan finds was left by an earlier run: `tick` takes recoveries before it takes in the owner's answers, which start procedures (`lib.rs:497`; `owner.rs:724, 739`). Later scans read only `reported` markers, which this run never writes for its own procedures, so no procedure is reported twice. Killing the procedure instead was rejected: the owner approved it, and some procedures cannot run twice or stop partway safely. A process group was rejected as the signal: a procedure that leaves a background service running would hold its group forever, so its marker would never go after a restart.

A Preview start is serialized by the `previews` lock. `release_issue` takes that lock with `try_lock` while it stops the app and moves the folders aside, and the worker checks the issue's stage under the lock. The ending is saved before any release, so a press accepted before the ending either holds the lock first (the release returns still due without waiting, and a later pass stops that app) or finds the stage ended, including while the release waits on a recovery. A press after the ending is refused up front by the stage. Preview exists to check an issue before its merge is approved (PRD AC-031). After the ending, its checkout is what the owner asked to have removed ("Clean up what you used", `sources/answers/GH-40-spec-36.md`), so the ready-to-merge notice's Preview button, which stays in Slack history, answers that the issue has ended. `docs/design/owner-interface-design.md` is updated to say so (review finding Conflict-003).

**Which commit the merge holds.** On Merged, `release_issue` reads the pull request once and takes two commits from it. `merge_commit_sha` is the commit the merge produced on the base: it holds the merged copy of every file, including edits the base had that the head did not, so it is the prototype's source. `head_sha` is the head GitHub merged: for the gate merge it is the checked sha the merge was bound to, and for the owner's merge it may be a head the daemon never saw; it is the bound for the local branch. One `git_remote` fetch of `origin <base>` and `refs/pull/<n>/head` (which GitHub keeps after the branch is deleted) makes both present locally. The branch is deleted only when `head_sha` contains its tip, which holds after a squash merge too, since the tip is the head that was merged. When the owner merged an older head while the factory held a newer local commit, the branch is kept at that commit and a `cleanup-error` names it, so the committed work stays recoverable and the owner sees why the branch remains. If GitHub is out of reach, nothing is removed and the release stays due until it answers. If GitHub answers but refuses the read, names no merge commit, or the fetch is refused, waiting would not change the answer, so the release runs without these commits: the branch is kept (it holds every committed change, so nothing is lost), the prototype is copied from the branch tip, and one `cleanup-error` says the merged copy could not be read.

**Prototype page.** Removing the checkout would turn the link into a 404. The page is kept from the committed source of each ending, as the proposal the owner answered put it ("read the merged copy"): the merge's resulting commit for a merged issue, and the kept branch tip for a dropped one. The file is read as raw bytes (`read_blob`), because the existing `git` helper trims its output and would drop the final newline. The copy is needed for a merged issue, because the record names no merge commit and the local `origin/<base>` moves on, so the page could not be found again on demand without another GitHub read per request. A dropped issue uses the same copy, so there is one read path. A prototype that was never committed is not kept, which follows the owner's acceptance that uncommitted work of a dropped issue is lost. `prototype_html` reads the checkout first, so a dropped issue taken up again (its checkout rebuilt by `ensure`) serves its live prototype rather than the copy.

**The pass keeps its 5 seconds.** Factory Core promises that the daemon acts on a changed item within 5 seconds, and one pass must return from `reconcile` before the next reads the board. Deleting a multi-GB checkout takes time that grows with its size, so it cannot run in the pass (review finding Conflict-001). `discard` renames the folder into `<state>/removing/`, which takes constant time on the same filesystem, and deletes it on a thread. The git calls that follow touch only the registration and the branch. The finished deletion comes back through a channel the pass drains, as finished launches do (`lib.rs` `watch`), so its failure is still a `cleanup-error`, and a deletion cut short by a stop is finished at the next start. Running the whole release on a thread was rejected: it would run git in the owner's repository alongside the pass's own git calls, and branch deletion must follow the unregistering. The release also never waits on the `previews` lock. A release that ran is not retried. Its failures are logged once, so a stuck checkout does not log an error on every pass.

Refactor included: the repeated `matches!(stage, Merged | Dropped)` sites (`flow.rs:897, 1940, 1989`, `records.rs:246`, `pulls.rs:431`) use `has_ended()`. The set is then defined once, so the ending guard and the places that treat an issue as over cannot drift apart.

Added design surface:

- **Addition**: persisted field `IssueRecord.release_due`.
  - **Current evidence**: FR-1 (the release happens for every ending) with the save-before-hooks order of `apply` and the fallible `end_work` (`issues.rs:358-371, 390-401`); the release runs in `reconcile` after the ending's actions, so it must be carried from the save to there (review finding I002 of both rounds). Non-goal: issues ended before the change stay.
  - **Lower-surface insufficiency**: deriving "owed" from an ended stage plus an existing checkout would also release the checkouts left before this change, against the owner's answer 1. Releasing before the save loses a cancel between release and save.
  - **Subtraction result**: without it, an ending interrupted after its save leaves gigabytes behind with no trace, and FR-1 is unmet for that issue.
- **Addition**: persisted prototype copy, now `history/<sprint>/<key>.html` (`docs/design/issue-record-lifetime-design.md`).
  - **Current evidence**: requirement FR-5; the checkout is removed by FR-1.
  - **Lower-surface insufficiency**: reading from git on demand needs the merge commit, which no record names and the local `origin/<base>` only holds while fetched; serving it would add a GitHub read and a fetch per request (Assumed Behaviors; `github.rs:951-953`).
  - **Subtraction result**: without it, FR-5 is unmet for every merged issue. The prototype endpoint returns 404.
- **Addition**: `Stage::has_ended`.
  - **Current evidence**: the guard must exclude Held, which `is_finished` includes (`flow.rs:235-237, 926-929`). The same set is already spelled out at five sites.
  - **Lower-surface insufficiency**: an inline `matches!` at the guard would be a sixth copy of the set.
  - **Subtraction result**: removing it leaves the ending set duplicated across the daemon and core. Removing it does not break the outcome; it stays to keep the set defined once (coding principles, Structure for Local Edits).
- **Addition**: `LocalBranch` enum.
  - **Current evidence**: FR-2 (merged deletes when contained, otherwise keeps) and FR-3 (agreements deletes).
  - **Lower-surface insufficiency**: a bare `bool` reads ambiguously at the call sites.
  - **Subtraction result**: FR-2 needs the choice. The enum is its explicit form.
- **Addition**: `Pull.merge_commit_sha`.
  - **Current evidence**: FR-5 and the owner-answered proposal's "read the merged copy"; the merged copy is in the merge's resulting commit, not the head (review finding I001).
  - **Lower-surface insufficiency**: `head_sha` holds different bytes when the base changed the file; `origin/<base>` after the fetch may already hold later commits.
  - **Subtraction result**: the copy would show the head's bytes, not the merged ones, and FR-5 is unmet whenever the base edited the prototype.
- **Addition**: the procedure's pid, start time and `reported` flag in its `running-recoveries/` marker, the stdin gate that holds the script until they are saved, and the `#!` check before the gate.
  - **Current evidence**: FR-1 must not delete a checkout a running procedure uses; after a restart the marker is removed while the procedure may still run (review finding I003; `recovery.rs:239-260`). A redirected script frees any lock on its streams while it runs (I003, round 4). Factory Core's restart report stays as it is (Conflict-004).
  - **Lower-surface insufficiency**: the marker alone cannot tell a finished procedure from a running one after a restart. Waiting forever on every leftover marker would never release. Killing the procedure undoes the owner's approval. A lock on an inherited descriptor is freed by redirection. A pid without the start time can name a reused process. A process group never empties while a background service the procedure started runs. A pid without the gate misses a stop between the spawn and the save (I003, round 2). A gate without the `#!` check runs a file with no interpreter line under `sh` (Conflict-002). Spawning directly, without the gate, reopens the first.
  - **Subtraction result**: without the pid, a restart during a procedure lets the release delete the checkout under it. Without the gate, a stop between the spawn and the save leaves a running procedure with a pid-less marker, and the release deletes the checkout under it. Without the `#!` check, a procedure with no interpreter line runs under `sh` instead of failing. Without the start time, a reused pid can hold a release indefinitely. Without `reported`, a kept marker is either reported again on each pass or deleted, and then the release no longer waits.
- **Addition**: `Daemon::discard`, `<state>/removing/`, and the removals channel.
  - **Current evidence**: Factory Core's 5-second contract and the pass order (`lib.rs:489-561`); checkouts of 2.5 to 8.3 GB (`sources/answers/GH-40-spec-36.md` § 1); review finding Conflict-001.
  - **Lower-surface insufficiency**: inline deletion blocks the pass for a time that grows with the checkout. Running the release on a thread puts git in the owner's repository next to the pass's git calls, and the branch deletion depends on the unregistering. A thread without a channel cannot report its failure through the pass's event writer.
  - **Subtraction result**: without the rename, deleting the files blocks the pass and breaks the 5-second contract. Without `removing/` as a known place, a deletion cut short by a stop leaves files nothing finds again. Without the channel, a failed deletion leaves gigabytes with no `cleanup-error`.
- **Addition**: event kind `cleanup-error`.
  - **Current evidence**: a removal can fail (unknown in analysis), a merged branch can be kept (FR-2), and a release that ran is not retried.
  - **Lower-surface insufficiency**: an existing kind would mislabel the cause (`app-stop-error` names the app; `github-error` names GitHub).
  - **Subtraction result**: a failed removal or a kept branch would leave gigabytes or unmerged commits on disk with no trace for the owner.

### Data Contracts

#### `release_issue`
```yaml
Contract: Daemon::release_issue(key) -> Result<(), DaemonError>
Input:
  Preconditions: the record's stage has ended and release_due is true; end_work ran for the issue
Output:
  Waits: a running-recoveries marker names key, or a Preview start holds the previews lock → Ok, nothing changed, release_due stays true
  Error: stage Merged and the pull request read or the fetch fails with GitHub out of reach (stops::unreachable) → Err (settled by reconcile: retried, GitHub shown unreachable), nothing removed, release_due stays true
  Error: writing history/<sprint>/<key>.json fails → Err (settled by reconcile), issues/<key>.json kept with release_due true; the release runs again on a later pass
  Degraded: stage Merged and the read is refused, names no merge_commit_sha, or the fetch is refused → one cleanup-error naming what could not be read; the steps run with the kept branch tip as the prototype source and the branch kept
  Guarantees (otherwise), for each step that succeeded:
    - apps/<key> absent; no app process for key
    - history/<sprint>/<key>.html holds exactly the bytes of the prototype output's file in merge_commit_sha (Merged) or the kept branch tip (Dropped, or Merged degraded), when the issue has a prototype output and that commit holds the file
    - worktrees/<key> absent and not listed by git worktree list; its files under removing/, deleted off the loop
    - no wait in the pass grows with the size of the checkout or the app folder
    - Merged and tip contained in head_sha: refs/heads/ovenspring/<key> absent
    - Merged and tip not contained: that ref unchanged, one cleanup-error naming it
    - Dropped: that ref unchanged
    - history/<sprint>/<key>.json holds the record with release_due false, then issues/<key>.json is absent
  On Error (per step): one event {"event":"cleanup-error","issue":key,"error":<message>}; the remaining steps run
Invariants:
  - worktrees/base, other issues' checkouts and other worktree registrations are not touched; git worktree prune is not run
  - nothing is released for a transition into Held, or for a record without release_due
  - a Preview start for key never overlaps steps 1-3 (previews lock), none starts after the ending's save, and the release never waits on the lock
  - the issue's stage stays Merged or Dropped and the issue is never stopped by the release
  - called only from reconcile, never before the ending's actions in apply
```

#### `remove_checkout`
```yaml
Contract: Daemon::remove_checkout((field, name), checkout, branch)
Input:
  Preconditions: checkout is a name under worktrees/ other than worktree::BASE
Output:
  Guarantees: worktrees/<checkout> absent and unregistered (no-op if it neither exists nor is registered); with LocalBranch::Delete, refs/heads/ovenspring/<checkout> absent (no-op if it never existed)
  On Error: {"event":"cleanup-error", <field>: <name>, "error": <message>} per failed git call
```

#### Prototype endpoint
```yaml
Contract: GET /api/v1/issues/<key>/prototype?sprint=<id> (sprint optional: without it, the working record, else the latest run)
Output:
  200 text/html with the existing sandbox headers: for the working record, the contained checkout file while worktrees/<key> exists, else history/<sprint>/<key>.html of the run shown
  404 "This issue has no prototype.": no prototype output, or neither file exists, or the path escapes the checkout
```

### Field Propagation Map

| Field | Boundary | Status | Serialized Format | Consumer Parse Rule | Detail |
|-------|----------|--------|-------------------|---------------------|--------|
| `release_due` | daemon → `records/issues/<key>.json` → daemon | new | JSON boolean, absent in older records | `#[serde(default)]` → `false` | written only by `apply` (true) and `release_issue` (false, in the history entry it writes before removing the working record) |
| recovery marker `pid`, `started`, `reported` | daemon → `<isolated>/running-recoveries/<decision>.json` → daemon after a restart | new | JSON number, string (`ps -o lstart=` with `TZ=UTC0` and `LC_ALL=C` on the ps command) and boolean; `pid`/`started` absent in markers written before this change, before the gate opened, or for a procedure refused by the `#!` check | `#[serde(default)]` → `None` / `false`: an unreported marker is taken as failed on the first pass, as today | `pid`/`started` written once, after the spawn and before the gate opens; `reported` written only by `take_recoveries`, when it takes in the unknown result of a marker whose process may still run; read by `take_unfinished_recoveries`, `take_recoveries` and `release_issue` (names the issue) |
| `removing/<entry>` | daemon → `<state>/removing/` → deletion thread, or the next start | new | a moved folder, named after the folder with a unique suffix | none (deleted, never read) | exists only between a release and its deletion |
| `cleanup-error` line | daemon → `events.jsonl` → server events read → dashboard | new | `{"event":"cleanup-error","issue":"<key>","error":"<text>"}` or `{"event":"cleanup-error","sprint":"<id>","error":"<text>"}` | attribution by `issue` / `sprint` as for other events; `vocabulary.ts` `'cleanup-error': failedWith('Could not remove what it used on your disk: ')` | the error text is git's or the filesystem's message, or "kept ovenspring/<key>: it holds commits the merge did not include" (paths under the state directory; no credential) |
| prototype path | `PrototypeOutput.path` → path rule | preserved | repository-relative path in the step output | relative, no `..`; for the checkout also canonicalized inside it | read from the checkout as today, or from `<commit>:<path>` for the copy |
| merged head | GitHub `pull.head.sha` → `release_issue` | read, not stored | 40-hex sha | must name a commit locally after the fetch of `refs/pull/<n>/head` | used for the branch containment check, then dropped |
| merge commit | GitHub `pull.merge_commit_sha` → `Pull.merge_commit_sha` → `release_issue` | new, not stored | 40-hex sha or null | `Option<String>`; `None` on a merged pull → release `Err`, still due | must name a commit locally after the fetch of `origin <base>`; source of the prototype copy |
| prototype bytes | `git cat-file blob` stdout → `history/<sprint>/<key>.html` → endpoint body | new copy | raw bytes | written and served unchanged | no trimming or re-encoding |

### State Transitions and Invariants

```yaml
State Transitions:
  any stage except Merged/Dropped (Held included) → MergedOnGitHub / gate merge → Merged : release_due = true → release (branch deleted when contained)
  any stage except Merged/Dropped (Held included) → Canceled / requirements close / lead drop → Dropped : release_due = true → release (branch kept)
  HeldForOwner → OwnerHeld → Held : no release
  Held → TakenUp → Gate : checkout still present
Release (on an ended record):
  due → (recovery running) → due
  due → (Preview start holds the previews lock) → due
  due → (GitHub out of reach, Merged) → due (settle: retried, GitHub shown unreachable; never stops the issue)
  due → (read refused or no merge commit, Merged) → steps ran with branch kept and prototype from the branch, cleanup-error → not due
  due → (history write fails) → due (settle: retried; the working record stays)
  due → (steps ran, failures logged, history entry written) → working record removed; the record is in history/<sprint>/
Sprint:
  ApplyingAgreements → AgreementsMerged → EndSprint : agreements checkout and branch removed
  AwaitingReviewApproval → Approved (no agreements) → EndSprint : nothing to remove
System Invariants:
  - an ended issue that is not release_due has no running app and no checkout, unless a cleanup-error was recorded for it or it ended before this change
  - worktrees/base is never removed by cleanup
```

### Error Handling

| Error Category | Example | Detection | Recovery Strategy | User Impact |
|---------------|---------|-----------|-------------------|-------------|
| Infrastructure | daemon stops, or `end_work` / decision supersession fails, after the ending is saved | `release_due` still true | `release_owed` runs `end_work` and `release_issue` on a later pass | none beyond the delay |
| External | GitHub out of reach when a merged issue is released | `HttpError` / `GitError` judged by `stops::unreachable` | `Err` through `settle` under "releasing what it used on disk"; the ending's tracker close and GitHub branch deletion already ran in `apply`; release stays due | checkout stays until GitHub answers; the overview shows GitHub unreachable as for every other operation |
| External | GitHub refuses the pull request read, gives no `merge_commit_sha`, or the fetch is refused | `HttpError` / `GitError` not out of reach, or `None` | log `cleanup-error` naming what could not be read; release with the branch kept and the prototype from the branch tip | the checkout goes; the branch stays; the prototype page shows the branch's copy |
| Infrastructure | renaming a folder into `removing/` fails (permissions) | io error | log `cleanup-error`; for the checkout, stop there (directory, registration and branch stay) | The Events page shows "Could not remove what it used on your disk: …"; the owner can delete the folder |
| Infrastructure | deleting a moved folder fails (permissions, files the owner holds) | io error on the deletion thread, taken in by the next pass | log `cleanup-error` with the path; the next start tries again | as above, naming the folder under `removing/` |
| Infrastructure | `git worktree remove --force` on the registration or `git branch -D` fails | `GitError` | log `cleanup-error`, continue | as above |
| Infrastructure | app stop fails | `AppError` | log `cleanup-error`, continue | as above |
| Infrastructure | prototype copy fails | io / git error | log `cleanup-error`, continue with removal | the prototype link returns 404 for that issue |
| Business | merged head does not contain the local branch tip | `merge-base --is-ancestor` fails | keep the branch, log `cleanup-error` naming it | the owner sees the branch holds commits the merge did not include |
| Business | recovery running for the issue, also across a restart | `running-recoveries/` marker (kept, `reported`, after a restart while its pid runs with the saved start time) | wait; release on the pass after it ends | checkout stays while the procedure runs; the restart's unknown-result report comes on the first pass, as today |
| Business | approved procedure without an interpreter line | its first two bytes are not `#!` | nothing spawned; reason in the log; taken as failed, as a start failure is today | the lead receives the failure with the log |
| Business | Preview pressed for an ended issue, or its worker finds the issue ended | stage `has_ended()` in `preview` and again in the worker under the lock | `preview_refused` / reply "<key> has ended, so there is nothing to preview" | a reply in the thread; no app starts |

## Implementation Plan

### Implementation Approach

**Selected Approach**: Vertical slice. The issue ending path (flag, release, git removal, reconcile) is first and proves the outcome end to end. Then the merged-head branch decision and prototype copy, the work running in the checkout, the sprint ending, and the vocabulary.
**Selection Reason**: the riskiest premise is that one owed release, set in `apply`'s save and carried out by `reconcile`, releases every ending, including an interrupted one, while sparing Held and earlier endings and leaving the ending's actions untouched. One slice through `apply` and `reconcile` with real worktrees shows it.

### Technical Dependencies and Implementation Order

1. **`Stage::has_ended`, `worktree::unregister` (NUL-delimited registration)/`delete_branch`/`read_blob`, `Daemon::discard` with `removing/`, its channel and the start sweep**
   - Technical Reason: the primitives the release uses.
   - Prerequisites: none.
2. **`release_due`, `release_issue` + `remove_checkout`, the flag in `apply`'s save, the release in `reconcile` (GitHub out of reach under its own settle, other failures as `cleanup-error`); `try_lock` on `previews`; remove `Action::StopApp` and the merged `stop_app`; flow.rs tests**
   - Technical Reason: delivers FR-1, FR-4 and the dropped half of FR-2 within the 5-second contract. Earliest verification: the merge and held-merge tests assert the disk state, the interrupted-release test proves the obligation survives the save, and the slow-deletion test proves the pass does not wait.
   - Prerequisites: 1.
3. **Merged commits: `Pull.merge_commit_sha`, pull read, fetch of `origin <base>` and `refs/pull/<n>/head`, containment check for the branch; kept prototype (the history copy path, path rule, byte copy from `merge_commit_sha` or the kept tip, read order in `prototype_html`); FakeGitHub `refs/pull/<n>/head` and `merge_commit_sha`**
   - Technical Reason: FR-2 and FR-5. It must land with or before any release reaches users, since release removes the source.
   - Prerequisites: 2.
4. **Recovery wait; the `#!` check, the stdin gate, the pid and start time in the marker, and the `reported` rule after a restart; the worker's stage check under the Preview lock; `preview` stage guard**
   - Prerequisites: 2.
5. **`end_sprint` agreements removal; `cleanup-error` vocabulary; the `factory-core-design.md` and `owner-interface-design.md` updates in the Change Impact Map**
   - Prerequisites: `remove_checkout` (2).

### Migration Strategy

None. A `running-recoveries/` marker written before this change has no pid and is taken as failed and deleted on the first pass, as today. Checkouts of issues that ended before this change are left alone (non-goal): their records read `release_due` as `false`, and the flag is set only by a new transition. A Dropped record whose kept branch is later reused by `ensure` rebuilds its checkout as today.

## Security Considerations

- **Authentication & Authorization**: no new entry point. Preview keeps its owner check and gains a stage check.
- **Input Validation**: the prototype path comes from a step output. It is used only as a relative path with no `..` component, as `<commit>:<path>` for the copy, and canonicalized inside the checkout for the live read (today's rule). The copy is served with the existing `sandbox allow-scripts` CSP. Removal targets come from `Store::worktree(name)` with names the daemon itself builds (issue keys, `agreements-<id>`), never `BASE`. The merged head and the merge commit are shas from GitHub, passed to git as an argument, never through a shell.
- **Sensitive Data Handling**: `cleanup-error` carries git or io messages about state-directory paths. The fetch uses the existing `git_remote` credentials, which are not logged. Event masking applies as for other events.

## Test Boundaries

### Mock Boundary Decisions

| Component/Dependency | Mock? | Rationale |
|---------------------|-------|-----------|
| git (worktrees, branches) | No | The claim is about real worktrees and refs; existing integration tests use real git |
| GitHub | Yes (FakeGitHub) | existing adapter; merge and close are external. It gains `refs/pull/<n>/head` in its remote so an external head can be fetched |
| App process | No / unset | tests run with or without `app.start` as the existing harness does; `apps/<key>` presence is asserted |

### Data Layer Testing Strategy

N/A: no database. The state directory is asserted directly in the integration tests.

### Integration Verification Points

- `crates/cli/tests/issue_flow_int.rs` `one_issue_runs_from_requirements_to_the_merge_of_its_checked_sha`: after the merge, no `worktrees/ACME-123`, no `apps/ACME-123`, no `refs/heads/ovenspring/ACME-123` in the repo, `git worktree list` without it, `worktrees/base` still present if it was, and the record not `release_due`, and, once a following `tick` has taken in the deletion, `removing/` empty. Assertions that read the merged result keep reading origin.
- `crates/cli/tests/outside_change_int.rs` `a_held_pull_request_the_owner_merges_takes_the_merged_path`: the checkout exists while Held, and after the merge it is gone and the branch deleted.
- External merge of an older head: the factory commits again locally (not pushed) and FakeGitHub merges the pushed head. Checkout gone, `refs/heads/ovenspring/<key>` at the local commit, one `cleanup-error` naming the branch. A sibling where the owner pushed a new head with a changed prototype on FakeGitHub and merged it before the next poll: `GET /prototype` returns the merged bytes, not the checkout's. A sibling where the base branch edited another part of the prototype before the merge: the body equals `git cat-file blob <merge_commit_sha>:<path>` byte for byte (base edit and final newline present).
- A cancel driven through the daemon (the existing cancel harness in `crates/cli/tests/dashboard_int.rs` or `issue_flow_int.rs`): checkout and app folder gone, `refs/heads/ovenspring/<key>` at its last commit. With the prototype committed and then edited uncommitted in the checkout, `GET /prototype` returns the committed bytes; with the prototype never committed, it returns 404.
- Interrupted release: a record saved as Merged (or Dropped) with `release_due` and its checkout present, as a stop after the save leaves it, is released by one `tick`. A record ended without `release_due` (an earlier ending) keeps its checkout through the same `tick`.
- GitHub out of reach at release: FakeGitHub answers pull reads with a 5xx after the merge is observed. The tracker close and the remote branch deletion still happened, the checkout stays, the record stays due and Merged with no `stopped`, and no `exception` item is filed over several `tick`s; once reads succeed, the next `tick` releases.
- Refused read at release: FakeGitHub answers the pull request read with a 404 (and, in a sibling, a merged pull without `merge_commit_sha`) after the merge is observed. One `tick` releases: checkout and app folder gone, `refs/heads/ovenspring/<key>` kept, the prototype served from the branch tip, one `cleanup-error` naming the issue, the record Merged, not due and not stopped.
- Pass not held: a release whose moved checkout holds a directory the deletion thread cannot finish quickly (a test-controlled deletion hook, or a large generated tree) returns with `worktrees/<key>` gone while the deletion still runs, and an item changed on the board for another issue in the same moment is taken up by the next pass. A Preview worker holding the `previews` lock (test-held) makes the release return still due without waiting; after the lock is free the next `tick` releases.
- Stale registration: the checkout directory deleted before a merge. After it, `git worktree list` no longer lists it, the branch is deleted, and an unrelated registered worktree is still listed. A `worktree.rs` unit test does the same with a state path containing a newline.
- Failure: with a directory inside the checkout made non-writable so that deleting it fails, a merge or cancel still removes `worktrees/<key>` from its path and `apps/<key>`, still runs the ending's actions (FakeGitHub sees the close or remote branch deletion), the record is no longer due, and the `tick` that takes in the deletion logs one `cleanup-error` naming the issue and the folder under `removing/`. A plain directory git does not know at `worktrees/<key>` is moved aside and deleted with no error.
- Recovery overlap: a `running-recoveries/` marker naming the issue when it ends. The checkout stays and the record stays due; after the marker is taken, the next `tick` releases. Restart while the procedure runs: a daemon running with `TZ=UTC` approves a recovery for the issue whose script first runs `exec >other.log 2>&1`, then writes in the checkout and waits on a file the test controls. The daemon is stopped after the spawn, and the issue is canceled. A new daemon running with `TZ=Asia/Tokyo` takes the procedure as failed with an unknown result on its first `tick` (one `recovery-ended` event, the log note, `RecoveryFailed` applied), then keeps on each `tick` the marker (now `reported`) and the checkout while the script runs, with no second report. After the test lets the script finish, the next `tick` deletes the marker without an event and the following one releases. The same restart on an issue still stopped and awaiting the procedure (not canceled): on start the issue's stopped operation runs again and the first `tick` files `exception` with the unknown result, as `crates/cli/tests/resilience_int.rs` `a_procedure_still_running_when_the_factory_stops_returns_to_the_lead_unknown` expects today, which keeps passing unchanged. Restart before the gate: a daemon stopped between the spawn and the gate's line (a test hook, or a marker without a pid next to a gate process killed with the daemon) leaves no script output in the checkout, and the first pass takes the marker as failed. A marker whose pid now names another process (the saved start time differs) is taken as failed and deleted on the first pass. A `recovery.rs` test approves a procedure without an interpreter line whose body would create a file: no file appears, the log holds the reason, and it is taken as failed.
- Preview: a press on an ended issue gets the "has ended" reply and `apps/<key>` does not exist (`crates/daemon/src/owner.rs` tests or the Slack fake harness). A press accepted before the ending whose worker waits on the `previews` lock, with the release held back by a recovery marker: the worker replies that the issue has ended and `apps/<key>` does not exist.
- `crates/cli/tests/sprint_int.rs`: a sprint with agreements ends with no `worktrees/agreements-<id>` and no local branch; one without agreements ends with no `cleanup-error`.
- `crates/cli/tests/dashboard_int.rs` `a_prototype_is_served_sandboxed_from_its_issue_worktree_only`: still passes while the checkout exists, and the escaping path is still refused.
- `crates/core/src/flow.rs` unit tests: the cancel and drop endings expect `[ClosePull, CloseOnTracker, NotifyDependents]`. A unit test of `has_ended` over the stages Merged, Dropped, Held and one running stage.

## Verification Strategy

### Correctness Proof Method

- **Correctness definition**: after any ending of an issue processed by this change, interrupted or not, the state directory and the owner's repository hold no checkout, app folder or (on a merge that holds it) local branch for it. Held, base and earlier endings are untouched, committed work not in the merge stays on a branch, and the prototype link serves the committed prototype of the ending.
- **Verification method**: integration tests on real git worktrees assert filesystem, registration and ref state after each ending path that crosses a distinct case (merge, held→merge, drop, interrupted, older-head merge, stale registration), and the prototype body against the committed bytes.
- **Verification timing**: after step 2 for the issue paths; after step 3 for the branch decision and the prototype; after step 4 for preview and recovery.

### Early Verification Point

- **First verification target**: the merge, held-merge and interrupted-release tests, with the flag set in `apply`'s save and the release in `reconcile`.
- **Success criteria**: the checkout is gone in all three, present while Held, and an earlier-ended record without the flag keeps its checkout.
- **Failure response**: if some ending does not pass through `apply`'s save, or the checkout is needed after the transition, revisit the hook position before building the remaining steps.

### Output Comparison

- **Comparison input**: the prototype file as it is in `merge_commit_sha` (Merged, with a base-side edit the head lacks, ending in a newline) or the branch tip (Dropped), made to differ from the bytes in the checkout at the end.
- **Expected output fields**: the body of `GET /api/v1/issues/<key>/prototype` after the end, plus its three headers.
- **Diff method**: byte equality of the body with `git cat-file blob <commit>:<path>` read untrimmed; byte inequality with the checkout's last bytes and, for Merged, with the head's bytes; header equality.
- **Transformation pipeline coverage**: N/A (no data transformation pipelines in the analysis).

## Design Boundaries

- **Intentional limitations**: checkouts of issues that ended before this change stay (owner's answer 1). A release that ran is not retried; its failures are logged once. Uncommitted changes in a dropped issue's checkout are lost, its uncommitted prototype included (owner's answer 2). The remote branch of a dropped issue stays, as today.
- **Existing extension points used**: `Daemon::apply`'s save; `reconcile` and `settle` (current consumers: step filing, push and commit repair); `stops::unreachable`; the pass's channels for off-loop results (`exits`, `recoveries`); the `previews` lock; `running-recoveries/` markers; `end_sprint` (current consumer: next sprint begin); `delete_branch`'s `(field, name)` owner convention.

## Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A procedure begins with `#!` but names an interpreter the kernel refuses with ENOEXEC (for example another script, where nested interpreters are not run) | Low: the gate's shell would run the procedure's text under `sh` instead of failing | Very low: the lead writes procedures for standard interpreters, and the owner approves the text with its first line shown | Accepted. Closing it needs a non-shell gate that calls `execve` itself, which adds a helper binary or `unsafe` code the repository has none of |
| The daemon stops while a deletion runs | Low: the files stay under `removing/` until the next start | Low | The start sweep deletes them again |
| A recovery procedure's script ends while a background process it started keeps working in the checkout | Medium: the checkout of an issue that has already ended can be removed under that process | Low | The same boundary holds without a restart today: the procedure is reported as ended when its script exits (`status()`). Procedures are scripts the lead writes for an approved recovery to run in the foreground |
| A launch or the owner's shell holds files in the checkout, so removal fails | Low: the space stays until the owner deletes it | Low | `end_work`, `stop_app` and the recovery wait stop or wait for the factory's processes first; on macOS and Linux an open file does not stop the rename or the deletion; a failure is visible as `cleanup-error` |

## References

- Issue: `sources/issues/GH-40.md`; owner's answer: `sources/answers/GH-40-spec-36.md`
- Requirements: `outputs/20261129-114808-requirements-GH-40.json`; codebase analysis: `outputs/20261129-114941-codebase-analysis-GH-40.json`
- Review findings: `sources/handoffs/20261129-120407-design-GH-40-correction_findings.json` (I001–I005); `sources/handoffs/20261129-121147-design-GH-40-correction_findings.json` (I001, I002, I003, I005); `sources/handoffs/20261129-121940-design-GH-40-correction_findings.json` (I003); `sources/handoffs/20261129-122412-design-GH-40-correction_findings.json` (I003, round 4); `sources/handoffs/20261129-123535-design-GH-40-correction_findings.json` (Conflict-001 to Conflict-006, against `factory-core-design.md` and `owner-interface-design.md`); lead's redesign `outputs/20261129-121754-exception-GH-40.json`
- `docs/design/factory-core-design.md` § Worktrees and apps
- `docs/design/events-and-error-notices-design.md` (event vocabulary)
- git-worktree(1) (`-z`), git-branch(1), git-cat-file(1); GitHub REST "Get a pull request" (`head.sha`, `merge_commit_sha`); GitHub docs "Checking out pull requests locally"
