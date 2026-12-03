# PRD: Pause, resume, and recover work

## Overview

### One-line Summary

Pause or resume the factory, recover blocked work, or cancel an issue.

### Background

The factory tells the owner when getting unstuck needs their decision. Unrelated work keeps going.

## User Stories

### Use Cases

5. An agent CLI reaches its usage limit. The factory pauses, tells the owner why in Slack, and resumes when the owner mentions the bot with `!resume`. The owner can also pause it from Slack when the work is not going as intended. Pausing and resuming are Slack's: an owner who chose only their coding agent session sees the pause and its cause on the dashboard (AC-043) and has no way to resume it from the session (see Future / Out of Scope; source: the owner's answer on GH-140).

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Pause, resume, and retry**
  - AC-034: When the owner chose Slack, they can pause and resume the factory from Slack, and learn there why the factory paused itself.
  - AC-036: When a step fails, is blocked, or reaches a review or CI round limit the owner set (none by default), then it reaches the lead as an exception, and the owner hears of it only when the way out is the owner's decision.
  - AC-037: When an agent CLI fails because its provider is overloaded, the factory retries it a bounded number of times; any other failure pauses the factory, the dashboard shows the pause and its cause (AC-043 in [Dashboard progress](dashboard-progress-prd.md#mvp-requirements)), and, when the owner chose Slack, the owner is told in Slack the cause and how to resume (AC-034). An owner who chose only their coding agent session has no way to resume (see Future / Out of Scope).
  - AC-039: When the factory restarts, steps that were running run again, and an implementation step first checks whether its done condition already holds; the factory keeps track of the pull requests it opened.

- [ ] **Escalate work that keeps being sent back** (source: the owner's answers on GH-88)
  - AC-083: The owner can set `Escalation` under Settings › Safety and limits, separately from Round limits: the number of send-backs at which the same work is escalated to them. It takes a whole number of 1 or more and is off until the owner sets it; while it is off, nothing is escalated because of it.
  - AC-084: Within an issue, each document (such as the design or the plan), each task, and the finished change, including its CI fixes, has its own count. A count goes up when a review's findings or a CI failure send that work back, or when the lead has it redone or a step on it run again. Corrections the owner or other people ask for are not counted. The lead's retry, replan or redesign never restarts a count. When a new plan replaces the tasks, the new tasks start from zero; the replan adds to the plan's count, and a redesign adds to the design's, even when a code review led to it.
  - AC-085: When a send-back makes a count reach the `Escalation` number, then that send-back is not carried out: the lead tells the owner where the issue stands and asks how to proceed, in each way they chose to talk with the factory (AC-029), and the issue waits for the owner's answer while unrelated work continues. For example, at 3, the third send-back is escalated. The lead can still ask the owner earlier.
  - AC-086: When the owner answers an escalation, then the lead follows the answer and all of that issue's counts start again from zero. Carrying out the answer is not counted. The same number applies after the restart: at 3, the third send-back of the same work after it is escalated.
  - AC-087: Round limits keep their own counts, and reaching one still goes to the lead (AC-036). If the lead then sends the work back, that send-back is counted (AC-084). When a round limit and the `Escalation` number are reached at once, the owner is asked (AC-085).

- [ ] **Recover or cancel blocked work**
  - AC-062: The factory never stops silently. When an issue or the sprint cannot go on, the lead takes it as an exception and finds the way forward; when the way out is the owner's, the owner learns what happened and what would resume it. While one issue or the sprint is stopped, every unrelated piece of work keeps going.
  - AC-063: Whatever a person does outside the factory, such as merging or closing a pull request, pushing to its branch or repairing the environment, the factory reads the current state of the repository and the pull request, and continues the normal flow from there.
  - AC-064: When the way out needs a command outside what agents may run, the lead writes a recovery procedure and the owner approves it in Slack or through MCP (AC-032), asks for another, or marks the problem resolved after fixing it themselves. Only the factory runs an approved procedure, exactly as the owner saw it; agents cannot reach the procedures, the decisions or the approvals, nor Oven Spring's MCP server, through which the owner answers and approves.
  - AC-067: The owner can cancel an issue that has not ended, from its page on the dashboard, from any Slack message on which it waits for them (a question, a recovery, a stop), or from that request through MCP (AC-095). The factory stops the issue's work, closes its pull request and keeps its branch, records it canceled on the tracker, with the owner's words when they gave them on the dashboard, and the issues that depend on it reach the lead as any lost dependency does.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Pausing and resuming the factory for an owner who uses only the coding agent session | out-of-scope | "The scope is making it configurable. Filling the gaps with Slack is not in scope for this issue." (owner's answer on GH-140) |

## Non-Functional Requirements

### Reliability

- No work is lost across a restart of the daemon or the machine (AC-039).

### Security

- What the factory trusts and runs (decisions, approvals, recovery procedures) is kept where agents' launches are not given access, and the launch hook denies any agent action that names it (AC-064). No launch reaches Oven Spring's MCP server, whether as an MCP server given to it or by starting it itself (AC-064).

## Success Criteria

### Qualitative Metrics

8. With `Escalation` set, when the number of send-backs of the same work reaches it, the owner hears of it in Slack or their coding agent session, as they chose, and the issue waits for their answer before that send-back is carried out, both the first time and after the count restarts (AC-085, AC-086; source: the owner's answers on GH-88).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Answer the factory in Slack or the coding agent session](owner-decisions-in-slack-prd.md#mvp-requirements)
- [See paused and waiting work on the dashboard](dashboard-progress-prd.md#mvp-requirements)
- [Read errors and their clearance](events-and-error-notices-prd.md#mvp-requirements)
