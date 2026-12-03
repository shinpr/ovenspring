# PRD: Decide and talk with the factory in Slack and in the owner's coding agent session

## Overview

### One-line Summary

Receive decisions in Slack, answer or approve them in place, and follow reminders in the thread where the factory asked; or, with the feature on, notice them in a Claude Code or Codex session's status line and read, answer or approve them there through Oven Spring's MCP server.

### Background

The owner can answer decisions that only they can make while unrelated work continues.

When an owner is working in their own coding agent session and the factory needs their answer or approval, the request does not reach that session, and the owner has to go to Slack to read and respond to it (source: GH-108).

## User Stories

### User Stories

```
As an owner
I want every decision that is mine to reach me in Slack
So that the factory keeps working while I only answer what it cannot settle
```

```
As an owner working in my own Claude Code or Codex session
I want to notice there when the factory waits on me, and read and answer or approve its request there
So that I do not have to go to Slack to do it
```

### Use Cases

2. Mid-sprint, the lead finds that no source decides a product behavior. The owner receives one question in Slack, answers in the thread, and the issue continues; other issues never waited.
3. A pull request touches the database schema. The owner receives a merge request in Slack, starts a preview of the issue's worktree, checks the behavior, and approves; the factory merges the exact commit that passed.
4. The owner is working in a Claude Code session in the factory's repository, with Oven Spring's MCP server and status line registered there. A spec question arrives; the status line shows that the factory waits on them. The owner reads the question through the MCP server and answers it in the session; the issue continues, the Slack message shows the question answered, and no more reminders arrive in its thread (source: GH-108).

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Owner decisions, previews, and conversation**
  - AC-029: Every decision that belongs to the owner reaches them as a Slack message they can answer in place: sprint approval, a spec question, a design that adds an external connection or changes infrastructure, CI, schema or an external contract, a prototype of a new screen, a PRD, a held merge, and the sprint review.
  - AC-030: When a decision is pending, only the work that depends on it waits.
  - AC-031: A merge request in Slack lets the owner start the issue's preview and receive its local address in the thread, and approve or hold. A prototype approval links to the prototype in the dashboard and says how far the implementation will follow it.
  - AC-032: An approval counts only when given in Slack by an owner (AC-012), or, while answering through MCP is on (AC-092), in an MCP elicitation form (AC-097). The factory records who approved what and when: for an approval in Slack, the Slack user and a link to the message; for one through MCP, that it was given through MCP (source for MCP: the owner's answer on GH-108).
  - AC-033: The owner can talk with the lead in a Slack thread about any subject, and the lead is the only agent that speaks to the owner.
  - AC-035: The Slack integration is one implementation of a channel interface, so another channel can replace it without changing the factory's rules, roles or steps.

- [ ] **Remind the owner in the decision thread**
  - AC-068: The factory records each thing that waits on the owner, namely any decision delivered to them (a question, an approval or a recovery, for example) and an issue's pull request ready for them to merge, together with the Slack message that asked them and when that message was delivered. The hourly reminder and the dashboard's list of what waits on the owner both read that same record. Once an hour while a wait lasts, counted from that delivery, the factory reminds the owner with a reply in that message's thread and mentions no one. No reminder is posted as a message of its own in the channel. The working agreements' pull request gets no reminder, because the sprint review thread already links it. When the owner still does not answer, the work that needs the answer keeps waiting (source: GH-51 and the owner's answer on it). An answer given through MCP ends the wait as an answer in Slack does (AC-096).

- [ ] **Notice, read and answer requests in the owner's coding agent session** (source: GH-108 and the owner's answers on it)
  - AC-092: The owner can turn answering through MCP on or off in Settings. Until they turn it on, no request can be read, answered or approved through Oven Spring's MCP server, and the status line shows no request.
  - AC-093: The owner registers Oven Spring's MCP server and its status line in their own Claude Code and Codex; Oven Spring leaves the owner's CLI configuration untouched. The registration sets the directory the server or the status-line command runs in, and that directory sets the repository: each shows and answers the requests of that one repository's Oven Spring only. Both connect to that repository's running Oven Spring; they neither start nor stop it, and closing the session leaves it running. The guide shows the owner how to register both on each CLI.
  - AC-094: While answering through MCP is on and something waits on the owner (AC-068), the status line of a registered Claude Code or Codex session shows it, and both CLIs show the same content. Claude Code shows it through an `ovenspring` command its status-line setting runs; Codex shows it through Oven Spring's MCP server as its status-line provider. The status line updates on its own while the session sits idle, so a request that arrives while the owner sends nothing to the session still appears; the guide's Claude Code registration sets the status line to rerun on an interval (`refreshInterval`). The status line reads the same record as the reminders and the dashboard, so once a wait ends, wherever it was answered, the status line no longer shows it.
  - AC-095: Through Oven Spring's MCP server the owner reads each request that waits on them with what its Slack message gives them, and responds with what that message offers: an answer, approval or hold, a request for something else, marking a stopped step resolved after fixing it themselves (AC-064), cancelling the issue (AC-067), and, for a merge request, starting the issue's preview and receiving its local address (AC-031). A pull request ready for the owner to merge (AC-027) is read there and merged as before.
  - AC-096: A response given through MCP has the same effect as the same response in Slack. A response that settles the request ends its wait: the work that waited goes on, the Slack message shows the request resolved, and reminders for it stop (AC-068). Starting a preview leaves the merge approval waiting, holding a merge keeps the pull request unmerged until the sprint review, and cancelling ends the issue (AC-067). Slack keeps working as before; the owner can still answer any request there.
  - AC-097: An approval through MCP, a merge approval included, is given in an MCP elicitation form and counts once answering through MCP is on (AC-032). Every answer to that form is treated as the owner's, including one a hook in the owner's CLI gives.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Replaceable connectors other than the Slack channel | future | Only the Slack interaction sits behind an interface for now. |
| Reaching a preview from another machine | out-of-scope | A preview's address is local to the factory's machine; remote access needs a tunnel the owner sets up outside the product. |
| Claude Code channels | out-of-scope | The owner chose the status line instead (owner's answer on GH-108). |
| MCP Events | out-of-scope | Neither Claude Code nor Codex supports them for Oven Spring's server (owner's answer on GH-108). |
| Telling an elicitation answer given by a hook apart from one given by the owner | out-of-scope | "Oven Spring treats every elicitation answer as the owner's, even one a hook gave ... and builds nothing to tell them apart" (owner's answer on GH-108). |
| Showing or answering the requests of several repositories in one session | out-of-scope | "Oven Spring builds nothing that combines several repositories" (owner's answer on GH-108). |

## Non-Functional Requirements

### Security

- Approvals in Slack carry the identity Slack asserts for the approver (AC-032). Approvals through MCP carry no identity: whatever answers the elicitation form in a registered session is taken as the owner (AC-097), which is why the owner turns the feature on themselves (AC-092).
- No factory agent launch reaches Oven Spring's MCP server, so no agent can answer or approve a request through it (AC-064).

## Success Criteria

### Qualitative Metrics

5. While a decision or an issue's pull request ready to merge waits on the owner, no reminder messages appear at the top level of the channel. Each reminder sits in the thread of the message that asked the owner, so the owner finds it under the question, approval or ready-to-merge notice it is about (source: GH-51).
6. An owner with Oven Spring's MCP server and status line registered in Claude Code or Codex, and the feature on, notices in the status line when the factory waits on them and reads and answers or approves the request in that session without opening Slack; the Slack message then shows it resolved (source: GH-108).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Set up Slack credentials and owners](install-and-set-up-prd.md#mvp-requirements)
- [Keep agents away from decisions and approvals](factory-recovery-prd.md#mvp-requirements)
- [Define when a pull request waits for the owner](merge-gate-prd.md#mvp-requirements)
- [See work waiting on the owner in the dashboard](dashboard-progress-prd.md#mvp-requirements)
