# PRD: Decide and talk with the factory in Slack and in the owner's coding agent session

## Overview

### One-line Summary

Receive decisions in Slack, in a channel or in a direct message with the factory's Slack app, answer or approve them in place, and follow reminders in the thread where the factory asked; or notice them in a Claude Code or Codex session's status line and read, answer or approve them there through Oven Spring's MCP server; or both, as the owner chose. In the session, also tell when an error is going on or the factory paused itself, and pause or resume the factory there.

### Background

The owner can answer decisions that only they can make while unrelated work continues.

When an owner is working in their own coding agent session and the factory needs their answer or approval, the request does not reach that session, and the owner has to go to Slack to read and respond to it (source: GH-108).

An owner must connect Slack even when they want to talk with the factory only through their coding agent session, and Settings presents Slack as the connection every owner has, with the session as a switch beneath it (source: GH-140).

An owner working in their coding agent session cannot tell there when an error is going on while error notices are on, and to pause or resume the factory they must mention the bot in Slack with `!pause` or `!resume` (source: GH-142).

An owner who wants to talk with the factory in a direct message with its Slack app, instead of in a Slack channel, the same way they do in the channel, cannot (source: GH-146).

When the owner attaches an image to their reply in Slack, the factory receives only the text, and the image is lost without the owner being told. When the owner replies in Slack with only an image, what they were asked is taken as answered with an empty reply (source: GH-163).

## User Stories

### User Stories

```
As an owner
I want every decision that is mine to reach me in Slack
So that the factory keeps working while I only answer what it cannot settle
```

```
As an owner who talks with the factory in Slack
I want to talk with it in a direct message with its Slack app instead of a channel, the same way I do in the channel
So that it does not take up a channel I share with others
```

```
As an owner working in my own Claude Code or Codex session
I want to notice there when the factory waits on me, and read and answer or approve its request there
So that I do not have to go to Slack to do it
```

```
As an owner who talks with the factory only through my coding agent session
I want every decision that is mine to reach me there, without a Slack app
So that I can run the factory the way I already work
```

```
As an owner working in my coding agent session
I want to tell there when an error is going on or the factory paused itself, and to pause and resume the factory there
So that I keep the factory running without Slack
```

### Use Cases

2. Mid-sprint, the lead finds that no source decides a product behavior. The owner receives one question in Slack, answers in the thread, and the issue continues; other issues never waited.
3. A pull request touches the database schema. The owner receives a merge request in Slack, starts a preview of the issue's worktree, checks the behavior, and approves; the factory merges the exact commit that passed.
4. The owner is working in a Claude Code session in the factory's repository, with Oven Spring's MCP server and status line registered there. A spec question arrives; the status line shows that the factory waits on them. The owner reads the question through the MCP server and answers it in the session; the issue continues, the Slack message shows the question answered, and no more reminders arrive in its thread (source: GH-108).
5. The owner chose only their coding agent session. A design that changes the database schema waits for approval; the status line shows it, and the owner reads and approves it through the MCP server. No Slack message is posted, and the issue continues (source: GH-140).
6. The owner chose only their coding agent session and keeps error notices on. The tracker connection starts failing; the owner can tell in the session that an error is going on, and once it clears the session no longer shows it. Later an agent CLI reaches its usage limit and the factory pauses itself; the session shows that the factory is paused, why, and that it can be resumed there, and it does so with error notices off as well. When the limit resets, the owner resumes the factory from the session, without Slack (source: GH-142 and the owner's answer on it).
7. The owner chose a direct message with the factory's Slack app. A design that adds an external connection waits for approval; the request arrives in the direct message and the owner approves it with its button. An hour later another question there has gone unanswered, and a reminder appears in its thread. The owner then asks the lead about the sprint's progress and pauses the factory with `!pause`, both in the direct message, exactly as they would in the channel (source: GH-146).

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Owner decisions, previews, and conversation**
  - AC-029: Every decision that belongs to the owner reaches them in each way they chose to talk with the factory (AC-098 in [Install and set up](install-and-set-up-prd.md#mvp-requirements)), and they can answer it there: as a Slack message they answer in place when they chose Slack, and as a request in their coding agent session (AC-094, AC-095) when they chose the session. These decisions are sprint approval, a spec question, a design that adds an external connection or changes infrastructure, CI, schema or an external contract, a prototype of a new screen, a PRD, a held merge, and the sprint review.
  - AC-030: When a decision is pending, only the work that depends on it waits.
  - AC-031: A merge request in Slack lets the owner start the issue's preview and receive its local address in the thread, and approve or hold. A prototype approval links to the prototype in the dashboard and says how far the implementation will follow it.
  - AC-032: An approval counts only when given in Slack by an owner (AC-012) while Slack is chosen, or, while the coding agent session is chosen (AC-092), in an MCP elicitation form (AC-097). The factory records who approved what and when: for an approval in Slack, the Slack user and a link to the message; for one through MCP, that it was given through MCP (source for MCP: the owner's answer on GH-108).
  - AC-033: When the owner chose Slack, they can talk with the lead in a Slack thread about any subject. The lead is the only agent that speaks to the owner. Starting a conversation with the lead stays in Slack (see Future / Out of Scope).
  - AC-110: When the owner replies in Slack, in a channel or in a direct message (AC-108), whether answering a question the factory asked them (AC-029) or talking with the lead in a thread (AC-033), each image attached to the reply that the factory can read reaches the agents that read that answer or that conversation, together with the reply's text, without the owner sharing it again. A reply that holds only a readable image answers the question it replies to with that image, not with an empty reply; approvals still count only as AC-032 describes. When the factory cannot read an image attached to the reply, it tells the owner in the same thread that the image did not reach the agents, instead of dropping it silently. A reply with neither text nor a readable image answers nothing: the question keeps waiting on the owner (AC-068) (source: GH-163 and the owner's answer on it).
  - AC-035: The Slack integration is one implementation of a channel interface, so another channel can replace it without changing the factory's rules, roles or steps.

- [ ] **Talk with the factory in a direct message with its Slack app** (source: GH-146 and the owner's answer on it)
  - AC-108: While a direct message is chosen (AC-105 in [Install and set up](install-and-set-up-prd.md#mvp-requirements)), everything the owner does with the factory in the channel works the same in the direct message between them and the factory's Slack app, and the factory posts nothing in any channel: decisions reach them there and are answered in place (AC-029), approvals are given with the message's buttons and count as AC-032 describes, a merge request lets them start the preview there (AC-031), reminders appear in the request's thread (AC-068), they talk with the lead (AC-033), they pause and resume the factory with `!pause [reason]` and `!resume` and learn why the factory paused itself (AC-034 in [Pause, resume, and recover work](factory-recovery-prd.md#mvp-requirements)), and error notices reach them there as they reach the channel (AC-077 in [Events and error notices](events-and-error-notices-prd.md#mvp-requirements)). The factory talks there with the one Slack owner (AC-106).
  - AC-109: When the owner changes in Settings between a channel and a direct message, each thing that still waits on them (AC-068) and was delivered in the former place reaches them in the new place, as AC-029 requires: they answer or approve it there, and its reminders appear in the thread of that new message. The factory posts nothing more in the former place (source: GH-146; AC-029).

- [ ] **Remind the owner in the decision thread**
  - AC-068: The factory records each thing that waits on the owner, namely any decision for them (a question, an approval or a recovery, for example) and an issue's pull request ready for them to merge, together with, once a Slack message asking them has been delivered, that message and when it was delivered. A wait whose Slack message is not delivered, because Slack is not chosen or the post failed, still waits on the owner and can be answered through MCP while the session is chosen (AC-095). The hourly reminder, the dashboard's list of what waits on the owner and the session's status line (AC-094) all read that same record. Reminders are replies in a delivered Slack message's thread, so they reach an owner who chose Slack. Once an hour while a wait lasts, counted from that delivery, the factory reminds the owner with a reply in that message's thread and mentions no one. No reminder is posted as a message of its own in the channel or direct message the factory talks in. The working agreements' pull request gets no reminder, because the sprint review thread already links it. When the owner still does not answer, the work that needs the answer keeps waiting (source: GH-51 and the owner's answer on it). An answer given through MCP ends the wait as an answer in Slack does (AC-096).

- [ ] **Notice, read and answer requests in the owner's coding agent session** (source: GH-108 and the owner's answers on it; the choice of the session: GH-140)
  - AC-092: The owner chooses the coding agent session as a way to talk with the factory, at setup or in Settings, on an equal footing with Slack (AC-098 in [Install and set up](install-and-set-up-prd.md#mvp-requirements)). While the session is not chosen, no request can be read, answered or approved through Oven Spring's MCP server, the factory can be neither paused nor resumed through it (AC-104), and the session shows no request, error or pause (AC-102, AC-103).
  - AC-093: The owner registers Oven Spring's MCP server and its status line in their own Claude Code and Codex; Oven Spring leaves the owner's CLI configuration untouched. The registration sets the directory the server or the status-line command runs in, and that directory sets the repository: each shows and answers the requests of that one repository's Oven Spring only. Both connect to that repository's running Oven Spring; they neither start nor stop it, and closing the session leaves it running. The guide shows the owner how to register both on each CLI.
  - AC-094: While the coding agent session is chosen and something waits on the owner (AC-068), the status line of a registered Claude Code or Codex session shows it, and both CLIs show the same content. Claude Code shows it through an `ovenspring` command its status-line setting runs; Codex shows it through Oven Spring's MCP server as its status-line provider. The status line updates on its own while the session sits idle, so a request that arrives while the owner sends nothing to the session still appears; the guide's Claude Code registration sets the status line to rerun on an interval (`refreshInterval`). The status line reads the same record as the reminders and the dashboard, so once a wait ends, wherever it was answered, the status line no longer shows it.
  - AC-095: Through Oven Spring's MCP server the owner reads each request that waits on them with what a Slack message for it gives them, and responds with what that message offers, whether or not Slack is chosen: an answer, approval or hold, a request for something else, marking a stopped step resolved after fixing it themselves (AC-064), cancelling the issue (AC-067), and, for a merge request, starting the issue's preview and receiving its local address (AC-031). A pull request ready for the owner to merge (AC-027) is read there and merged as before.
  - AC-096: A response given through MCP has the same effect as the same response in Slack. A response that settles the request ends its wait: the work that waited goes on, and, when a Slack message for the request was delivered, that message shows the request resolved and reminders for it stop (AC-068); a request whose Slack message was never delivered is settled without one. Starting a preview leaves the merge approval waiting, holding a merge keeps the pull request unmerged until the sprint review, and cancelling ends the issue (AC-067). When the owner chose both, Slack keeps working as before, and they can still answer any request there.
  - AC-097: An approval through MCP, a merge approval included, is given in an MCP elicitation form and counts while the coding agent session is chosen (AC-032). Every answer to that form is treated as the owner's, including one a hook in the owner's CLI gives.

- [ ] **Tell errors and pauses, and pause and resume the factory, in the owner's coding agent session** (source: GH-142 and the owner's answer on it)
  - AC-102: While the coding agent session is chosen and error notices are on (AC-078 in [Events and error notices](events-and-error-notices-prd.md#mvp-requirements)), a registered session shows, without the owner asking, that an error is going on whenever one is, namely an error the events page lists under Errors now (AC-077): it appears as what waits on the owner appears (AC-094), including while the session sits idle and while nothing waits on the owner. Once it clears, the session no longer shows it. With error notices off, the session shows no error, and the events page still lists every error. This holds whether or not Slack is also chosen.
  - AC-103: While the coding agent session is chosen, when the factory pauses itself, whether an agent CLI's failure (AC-037 in [Pause, resume, and recover work](factory-recovery-prd.md#mvp-requirements)) or another failure paused it, the session shows, without the owner asking and as AC-102 shows an error, that the factory is paused, the cause, and that the owner can resume it there, whether error notices are on or off, as Slack tells an owner who chose it (source: the owner's answer on GH-142, "Yes, always, as Slack does today. There is no reason for the session to differ from Slack here."). Once the factory resumes, the session no longer shows the pause.
  - AC-104: While the coding agent session is chosen, the owner can pause the factory, giving a reason or not, and resume it from the session through Oven Spring's MCP server, without Slack. Pausing and resuming there has the same effect as `!pause [reason]` and `!resume` in Slack (AC-034), whichever way the factory was paused, and when the owner chose both, Slack's commands keep working as before.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Replaceable connectors other than the Slack channel | future | Only the Slack interaction sits behind an interface for now. |
| Reaching a preview from another machine | out-of-scope | A preview's address is local to the factory's machine; remote access needs a tunnel the owner sets up outside the product. |
| Claude Code channels | out-of-scope | The owner chose the status line instead (owner's answer on GH-108). |
| MCP Events | out-of-scope | Neither Claude Code nor Codex supports them for Oven Spring's server (owner's answer on GH-108). |
| Telling an elicitation answer given by a hook apart from one given by the owner | out-of-scope | "Oven Spring treats every elicitation answer as the owner's, even one a hook gave ... and builds nothing to tell them apart" (owner's answer on GH-108). |
| Showing or answering the requests of several repositories in one session | out-of-scope | "Oven Spring builds nothing that combines several repositories" (owner's answer on GH-108). |
| Bringing what only Slack offers to an owner who uses only the coding agent session: talking with the lead about any subject (AC-033) and reminders in a request's thread (AC-068) | out-of-scope | "The scope is making it configurable. Filling the gaps with Slack is not in scope for this issue." (owner's answer on GH-140) |

## Non-Functional Requirements

### Security

- Approvals in Slack carry the identity Slack asserts for the approver (AC-032). Approvals through MCP carry no identity: whatever answers the elicitation form in a registered session is taken as the owner (AC-097), which is why only the owner chooses the session (AC-092). Pausing and resuming through MCP (AC-104) carry no identity either: while the session is chosen, whoever pauses or resumes the factory through a registered session is taken as the owner, while Slack accepts `!pause` and `!resume` only from the Slack users who are owners (AC-012). The elicitation form is required for approvals (AC-097), and pausing and resuming need no form.
- No factory agent launch reaches Oven Spring's MCP server, so no agent can answer or approve a request through it (AC-064).

## Success Criteria

### Qualitative Metrics

5. While a decision or an issue's pull request ready to merge waits on the owner, no reminder messages appear at the top level of the channel or direct message the factory talks in. Each reminder sits in the thread of the message that asked the owner, so the owner finds it under the question, approval or ready-to-merge notice it is about (source: GH-51).
6. An owner with Oven Spring's MCP server and status line registered in Claude Code or Codex, and the feature on, notices in the status line when the factory waits on them and reads and answers or approves the request in that session without opening Slack; when a Slack message for the request was delivered, that message then shows it resolved (source: GH-108).
7. An owner who chose only their coding agent session sets up and runs the factory without a Slack app, and every decision that is theirs reaches them in the session, where they answer or approve it (source: GH-140).
8. An owner working in their coding agent session sees there without asking, while error notices are on, that an error is going on, and, whether notices are on or off, that the factory paused itself, why, and that they can resume it; they pause and resume the factory from the session without mentioning the bot in Slack (source: GH-142 and the owner's answer on it).
9. An owner who chose a direct message with the factory's Slack app receives, answers and approves decisions, follows reminders in their threads, talks with the lead, and pauses and resumes the factory there, as an owner does in the channel, and the factory posts in no Slack channel (source: GH-146).
10. An owner who attaches an image to a Slack reply, whether answering the factory or talking with the lead, does not have to share it again: the agents doing the work see it, a reply with only an image counts as their answer, and when the factory cannot read an image they are told in the thread (source: GH-163).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Choose Slack, the coding agent session, or both, choose a Slack channel or a direct message, and set up Slack credentials and owners](install-and-set-up-prd.md#mvp-requirements)
- [Keep agents away from decisions and approvals; pause and resume the factory](factory-recovery-prd.md#mvp-requirements)
- [Errors now and the error notices switch](events-and-error-notices-prd.md#mvp-requirements)
- [Define when a pull request waits for the owner](merge-gate-prd.md#mvp-requirements)
- [See work waiting on the owner in the dashboard](dashboard-progress-prd.md#mvp-requirements)
