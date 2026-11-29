# PRD: Decide and talk with the factory in Slack

## Overview

### One-line Summary

Receive decisions in Slack, answer or approve them in place, and follow reminders in the thread where the factory asked.

### Background

The owner can answer decisions that only they can make while unrelated work continues.

## User Stories

### User Stories

```
As an owner
I want every decision that is mine to reach me in Slack
So that the factory keeps working while I only answer what it cannot settle
```

### Use Cases

2. Mid-sprint, the lead finds that no source decides a product behavior. The owner receives one question in Slack, answers in the thread, and the issue continues; other issues never waited.
3. A pull request touches the database schema. The owner receives a merge request in Slack, starts a preview of the issue's worktree, checks the behavior, and approves; the factory merges the exact commit that passed.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Owner decisions, previews, and conversation**
  - AC-029: Every decision that belongs to the owner reaches them as a Slack message they can answer in place: sprint approval, a spec question, a design that adds an external connection or changes infrastructure, CI, schema or an external contract, a prototype of a new screen, a PRD, a held merge, and the sprint review.
  - AC-030: When a decision is pending, only the work that depends on it waits.
  - AC-031: A merge request in Slack lets the owner start the issue's preview and receive its local address in the thread, and approve or hold. A prototype approval links to the prototype in the dashboard and says how far the implementation will follow it.
  - AC-032: An approval counts only when given in Slack by an owner (AC-012), and the factory records who approved what and when, with a link to the message.
  - AC-033: The owner can talk with the lead in a Slack thread about any subject, and the lead is the only agent that speaks to the owner.
  - AC-035: The Slack integration is one implementation of a channel interface, so another channel can replace it without changing the factory's rules, roles or steps.

- [ ] **Remind the owner in the decision thread**
  - AC-068: The factory records each thing that waits on the owner, namely any decision delivered to them (a question, an approval or a recovery, for example) and an issue's pull request ready for them to merge, together with the Slack message that asked them and when that message was delivered. The hourly reminder and the dashboard's list of what waits on the owner both read that same record. Once an hour while a wait lasts, counted from that delivery, the factory reminds the owner with a reply in that message's thread and mentions no one. No reminder is posted as a message of its own in the channel. The working agreements' pull request gets no reminder, because the sprint review thread already links it. When the owner still does not answer, the work that needs the answer keeps waiting (source: GH-51 and the owner's answer on it).

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Replaceable connectors other than the Slack channel | future | Only the Slack interaction sits behind an interface for now. |
| Reaching a preview from another machine | out-of-scope | A preview's address is local to the factory's machine; remote access needs a tunnel the owner sets up outside the product. |

## Non-Functional Requirements

### Security

- Approvals carry the identity Slack asserts for the approver (AC-032).

## Success Criteria

### Qualitative Metrics

5. While a decision or an issue's pull request ready to merge waits on the owner, no reminder messages appear at the top level of the channel. Each reminder sits in the thread of the message that asked the owner, so the owner finds it under the question, approval or ready-to-merge notice it is about (source: GH-51).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Set up Slack credentials and owners](install-and-set-up-prd.md#mvp-requirements)
- [Define when a pull request waits for the owner](merge-gate-prd.md#mvp-requirements)
- [See work waiting on the owner in the dashboard](dashboard-progress-prd.md#mvp-requirements)
