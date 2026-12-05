# Owner replies during work

## Overview

An owner can reply in Slack where the factory describes its work. An open question receives its answer directly. In a discussion, the lead can explain what a message means or decide which assignment needs the owner's correction. The daemon delivers the correction and tells the owner what happened.

## Background and Context

A Preparation message tells the owner what an agent is about to do. The agent starts work immediately. If the owner spots a mistaken premise, the reply needs to reach the assignment before its result becomes input to another step. The owner can also ask for an explanation. In that case the same launch can finish its work.

A Ready to merge notice presents a different situation. The implementation has passed its checks and the factory is waiting for a merge on GitHub. If the owner requests a change, the lead needs to identify the work to revisit. The notice itself has no question to answer.

### Governing sources

- The [Slack message catalog](../ui-spec/oven-spring-ui-spec.md) defines the actions available on each message. The [owner interface](owner-interface-design.md) defines owner authentication and decision handling.
- The [factory core](factory-core-design.md) defines assignments, approvals, issue stages and the merge gate. The [factory rules](../../factory/rules.md) distinguish the owner's words from the lead's interpretation.
- [ADR-0004](../adr/ADR-0004-slack-socket-mode-channel.md) places Slack transport behind Channel. [ADR-0005](../adr/ADR-0005-file-board-and-state-outside-repository.md) defines the durable board and state. [ADR-0006](../adr/ADR-0006-agent-launch-permissions-and-guard.md) governs launch access. [ADR-0007](../adr/ADR-0007-daemon-owns-external-writes.md) assigns external writes to the daemon.

## Acceptance Criteria

- **When** an owner replies to an open decision that takes text, the waiting issue or sprint step receives the reply once. Approval still requires the appropriate button.
- **When** the owner asks about a Preparation message, the lead answers in its thread. The original assignment can finish and its result can advance.
- **When** the factory receives a correction in that thread before accepting the assignment's result, subsequent work receives the owner's correction and uses the corrected result.
- **When** the owner requests a change at a merge wait, the selected work receives the correction, superseded approvals cannot merge the change, and the thread identifies the action taken.
- **When** an owner discusses an agent message, a settled decision or a merge wait, the exchange can continue in its thread without a mention. A general mention can also ask about or correct an issue.
- **If** the work changes while the lead is answering, a second owner writes, or delivery fails, **then** a judgment can act only on the message and work it covers. A response reporting an action agrees with the daemon's recorded outcome.

## Existing Codebase Analysis

| Boundary | Evidence and design implication |
|---|---|
| Slack and decisions | In `crates/daemon/src/owner.rs`, decision records hold the question, subject, delivered message and status. Ready notices record the current wait's message. Preparation and the no-issues proposal in `sprint.rs` are notices. Their subject is known at posting time. |
| Conversation and board | In `crates/daemon/src/conversation.rs`, each lead turn has a board item. The daemon can launch this independently of issue work. Its input can identify the work described by the root and the owner message being judged. |
| Issue assignments | In `crates/daemon/src/issues.rs`, `file_step` supplies the issue and its answers to an assignment. Design-phase sessions support resumption on a subsequent launch. A replacement can also read the filing and worktree afresh. |
| Flow and execution | In `crates/core/src/flow.rs`, `calls_for` identifies the work due in a stage, and plan/design redirection carries the applicable correction-round continuation. In `crates/daemon/src/lib.rs`, the daemon reads owner events before consuming finished board items. |
| Status | The overview includes open decisions and manual GitHub merge waits. It provides evidence for progress questions. Action receipts use the result recorded by the daemon. |

## Design

### Receiving a reply

The daemon authorizes the Slack user and resolves the configured channel and thread root. The message timestamp and author identify the individual reply. Commands retain their mention syntax and buttons retain their decision-specific effects. In a direct message with the app, a command may also be sent without the mention and a top-level message without it is read as a mention; thread replies are routed by the table below either way (`docs/design/slack-direct-message-design.md`, Slack adapter, Parsing).

| Thread root | Recipient |
|---|---|
| Open issue or sprint decision that takes text | The step waiting on that exact decision, through its ordinary answer transition. |
| Preparation, a no-issues proposal, a settled decision, a button-only merge request, or Ready to merge | A conversation turn with the post as context. Text under a merge request can discuss the work. Its approval button still applies only to the displayed head. |
| An established conversation or an explicit general mention | A conversation turn. An explicit mention can start a discussion without a known subject. |
| Other roots, including error and pause notices | Their ordinary controls apply. A plain reply alone has no work effect. A reminder posted in a thread inherits the root's route. |

For decisions, resolve the Slack decision reference against this factory's record and verify the delivered root when recorded. For notices that invite discussion, carry the repository, notice kind and issue or sprint subject in the root's Slack metadata alongside any delivery marker. Validate the posting bot and factory identity. This allows a reply after restart or after a newer Ready notice replaces an earlier wait. Stored conversation and delivered message references can also establish the root. A post lacking verifiable origin can be discussed through a mention. Root text and its posting time supply context.

### The lead's turn

The daemon files one turn per new owner message, in thread order. It supplies the identified message, attributed history, the root's subject, and readable evidence for the work under discussion. This includes the assignment's inputs and stage, applicable revision targets, and references to questions that accept an answer. General progress questions use the overview. The root supplies the subject of the post. For an issue, the subject is the run of the issue the root was posted for: when a later run of the same key has begun since, the thread's subject is the earlier run, which has ended, the turn reads that run's record, and it is not shown the later run's assignments or the questions it asks (`docs/design/issue-record-lifetime-design.md`). The owner reaches the later run from its own messages or with a mention. The owner can explicitly refer to another issue in the reply or in a general mention. If the evidence leaves the intended subject unclear, the lead asks the owner in the thread.

The conversation launch runs from the base checkout and writes its own item and output. The daemon makes the necessary work evidence readable without granting write access to the issue checkout or access to isolated decisions. The new binding source records the identified owner's words and authorship. Any earlier statement needed to interpret them remains attributed context.

The conversation output has the following mutually exclusive JSON shapes. Each reference stands for a value the daemon made available for this turn. The parser rejects unknown fields and combinations.

| Output | Effect |
|---|---|
| `{"reply":"<text>"}` | Post an explanation or clarification question. |
| `{"action":"answer","decision":"<decision>"}` | Give the words to the specified open decision that takes text. |
| `{"action":"correct","issue":"<issue>","assignment":"<assignment>"}` | Give the words to the assignment that can incorporate them. |
| `{"action":"correct","issue":"<issue>","work":"replan"}` | Return the issue to the work-plan author. |
| `{"action":"correct","issue":"<issue>","work":"redesign"}` | Return the issue to the design author. |

### Applying the judgment

For a discussion rooted in an issue, receipt of the message establishes when that issue's result may advance. The daemon persists the pending turn before consuming finished items. Agents already working on that issue may finish. While the judgment is pending, the daemon defers accepting their results, committing or pushing superseded work, and acting on a merge approval or automatic merge for the issue. The conversation and other issues can run. An explanation releases the result for normal processing.

Before applying an action, the daemon checks the target against the observation supplied to the turn: the decision identity and status, the assignment including its attempt, or the PR head and wait. For a general mention the subject may first become known from the lead's output. If work moved in the meantime, the daemon obtains a judgment on the current work before acting. A closed decision cannot redirect an answer to a different question. A merge already performed on GitHub takes precedence.

| Work at the time of application | How a correction takes effect |
|---|---|
| Queued issue | Attach the words to the first assignment. Normal scheduling determines when it runs. |
| Active assignment that can make the correction | Save the owner source, stop affected launches and retire their superseded results. Refile the assignment with its role, unit, round and continuation. A work turn following Preparation resumes as a work turn. Preserve the worktree and use the same assignment's session if valid. A late exit cannot complete the replacement. |
| Artifact under review or awaiting approval | Direct the correction to the author of the affected artifact. Retire the wait or review whose input is superseded. Independent accepted results remain valid where their inputs still hold. A separate question on the issue stays open unless the selected revision supersedes it. |
| Commit, push, CI, GitHub review or merge wait | The lead selects an applicable author from the work the issue actually has. A Small issue can return to its implementation assignment. Plan or design revision uses the corresponding flow transition. Revised work goes through the normal checks and merge gate. Approval, when required, binds to its resulting head. |
| Existing exception or recovery | Its lead can take the words with the original cause. A changed recovery procedure requires fresh approval. |
| Held for sprint review | Retain applicable words for the held issue and report the hold. |
| Merged or dropped | Report that the issue has ended. |

The assignment reference for queued work denotes the first filing. For a held issue it denotes the work retained for sprint review. An ended issue has no eligible assignment.

For an action, the daemon replies in the original thread after it knows the outcome: which question was answered, which work received the correction, or why it could not be applied. Delivery to an assignment does not establish that the requested product change is complete.

### Persistence and failure

The conversation record holds the owner message, the selected action and the observed target until the outcome is settled. The source message identity also identifies its answer reference. The issue transition or decision answer records that identity in the same write as its effect. Board reconciliation uses this record to finish any outstanding filing before allowing affected work to advance. Two pending turns concerning one issue are applied in daemon order. The second must still match its observation.

If the judging launch fails, record its failure, release the work for that turn and report that the factory could not answer. If applying a correction fails partway, keep superseded work from advancing while the daemon reconciles the saved action. Report the operation failure through normal issue error handling. Store the applied result separately from Slack delivery. Retrying a receipt cannot reapply a correction, and an ambiguous Slack send remains unconfirmed.

## Implementation Plan

The Slack adapter and decision store establish the source message and its subject. The conversation output and issue flow depend on those identities to select and validate a target. The board, decision and issue records establish the result from which the daemon produces the Slack receipt. Existing reply-only conversations and stored decisions retain their meanings.

## Security Considerations

Only configured owners can answer decisions or direct work. Treat root text, history and agent output as untrusted input. Resolve target references against the factory records and work exposed for the turn before constructing paths or changing state. Text can request a correction. Approval, merging and running a recovery procedure remain subject to their own authorization.

## Test Boundaries and Verification Strategy

| Boundary | Observable proof |
|---|---|
| Slack adapter contract | With a cold root cache, recover an eligible notice's origin. A different repository using the same bot and an operational notice cannot supply that origin. |
| Daemon, board and store | Give two independent runs the same Preparation message. An explanation leaves the original launch's result usable. For a correction, finish the original launch during judgment. The replacement receives the correct words and subsequent work consumes only its result. |
| Decision and thread identity | Answer a specific question across threads and change the open question while the lead is considering the reply. Deliver another owner's message during that turn. Observe the exact decision, source, author and separate handling of the later message. |
| Merge wait and receipt | Deliver a change request at a manual merge wait. Inspect the receiving assignment and same-thread receipt. Where a Slack approval exists, verify that a superseded approval cannot merge revised work. If the issue has ended or the action fails, the response must match that outcome. |
| Restart | Interrupt an action between source persistence, applying its effect and delivering its receipt. After restart observe one effective answer or replacement and a recoverable receipt. |
| Flow rules | Exercise assignment eligibility and revision continuations at the flow boundary. Existing decision and merge tests own the authorization cases. |

The integration tests use the real daemon, board, issue store and flow, with controlled Slack and agent outputs. They establish what the factory does for each judgment. For the lead's interpretation, give it two independent turns with the same Preparation message: a request for explanation and a correction to the stated premise. The first should produce a thread answer and the second should identify the affected work.
