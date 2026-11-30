# PRD: Pause, resume, and recover work

## Overview

### One-line Summary

Pause or resume the factory, recover blocked work, or cancel an issue.

### Background

The factory tells the owner when getting unstuck needs their decision. Unrelated work keeps going.

When the owner has the factory work on an issue, the work can keep going back and forth without the owner hearing of it (source: GH-88 as the owner corrected it). Reaching a limit the owner set under Round limits is an escalation to the owner (source: the owner's answers on GH-88).

## User Stories

### Use Cases

5. An agent CLI reaches its usage limit. The factory pauses, tells the owner why in Slack, and resumes when the owner mentions the bot with `!resume`. The owner can also pause it from Slack when the work is not going as intended.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Pause, resume, and retry**
  - AC-034: The owner can pause and resume the factory from Slack, and learns there why the factory paused itself.
  - AC-036: When a step fails or is blocked, then it reaches the lead as an exception, and the owner hears of it only when the way out is the owner's decision. When an issue needs another review round or CI fix that a limit the owner set under Round limits in Settings does not allow (none by default), the way out is always the owner's decision: it reaches them as a decision they can answer in Slack (AC-029, AC-062), and the issue waits for their answer (source: the owner's answers on GH-88).
  - AC-037: When an agent CLI fails because its provider is overloaded, the factory retries it a bounded number of times; any other failure pauses the factory and tells the owner the cause and how to resume.
  - AC-039: When the factory restarts, steps that were running run again, and an implementation step first checks whether its done condition already holds; the factory keeps track of the pull requests it opened.

- [ ] **Recover or cancel blocked work**
  - AC-062: The factory never stops silently. When an issue or the sprint cannot go on, the lead takes it as an exception and finds the way forward; when the way out is the owner's, the owner learns what happened and what would resume it. While one issue or the sprint is stopped, every unrelated piece of work keeps going.
  - AC-063: Whatever a person does outside the factory, such as merging or closing a pull request, pushing to its branch or repairing the environment, the factory reads the current state of the repository and the pull request, and continues the normal flow from there.
  - AC-064: When the way out needs a command outside what agents may run, the lead writes a recovery procedure and the owner approves it in Slack, asks for another, or marks the problem resolved after fixing it themselves. Only the factory runs an approved procedure, exactly as the owner saw it; agents cannot reach the procedures, the decisions or the approvals.
  - AC-067: The owner can cancel an issue that has not ended, from its page on the dashboard or from any Slack message on which it waits for them (a question, a recovery, a stop). The factory stops the issue's work, closes its pull request and keeps its branch, records it canceled on the tracker, with the owner's words when they gave them on the dashboard, and the issues that depend on it reach the lead as any lost dependency does.

## Non-Functional Requirements

### Reliability

- No work is lost across a restart of the daemon or the machine (AC-039).

### Security

- What the factory trusts and runs (decisions, approvals, recovery procedures) is kept where agents' launches are not given access, and the launch hook denies any agent action that names it (AC-064).

## Success Criteria

### Qualitative Metrics

8. When an issue needs another review round or CI fix that the existing Round limits in Settings do not allow, the owner gets a decision they can answer in Slack, and the issue waits for their answer (AC-036; source: the owner's answers on GH-88).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Answer the factory in Slack](owner-decisions-in-slack-prd.md#mvp-requirements)
- [See paused and waiting work on the dashboard](dashboard-progress-prd.md#mvp-requirements)
- [Read errors and their clearance](events-and-error-notices-prd.md#mvp-requirements)
