# PRD: Track factory progress on the dashboard

## Overview

### One-line Summary

Check whether the factory can keep running unattended and trace a result back to the agent configuration that produced it.

### Background

The [owner journey](oven-spring-product-wide-prd.md#owner-journey) gives the dashboard two rhythms. Most visits end after a glance. When a result needs investigation, the owner follows the evidence into settings. The [information and navigation design](../ui-spec/dashboard-information-design.md) defines what takes priority and where each path leads.

## User Stories

### User Stories

```
As an owner
I want to see at a glance whether the factory is working, whether anything waits on me, and how far the sprint has come
So that I can trust it without following every step
```

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Sprint, issue, and agent launch details**
  - AC-043: When the owner opens the dashboard, the first screen shows the product goal, states whether the factory is working or paused (with the cause) and whether anything waits on the owner, shows the current sprint’s purpose and progress toward its outcome at a glance, and lists the sprint's issues with one state each.
  - AC-044: From an issue, the owner can see its outcome and non-goals, its progress, its review findings and how each was answered, links to its pull request and tracker issue, and its launches and cost.
  - AC-045: The owner can list the factory's launches filtered by sprint and issue, and open each one's model, duration, cost and log.
  - AC-111: From an issue the owner can inspect what an agent was asked and what it did in a run, identify its role, CLI, model and effort, and go directly to that role’s settings to tune future work.
  - AC-079: After an issue's work in the factory ends, the dashboard still shows what ended sprints and their issues did: each ended sprint's issues with their titles and outcomes, its launches and cost, the issue each event concerns, named by its title in the events page's issue filter and linked from the event to the issue's page, the sprint's and the issue's downloadable records (AC-046), and the ended issue's page (AC-044). When a reopened issue is worked again in a later sprint, each sprint still shows what it did with that issue (source: GH-81).
  - AC-049: Owner decisions are not made in the dashboard; they are made in Slack or in the owner's coding agent session, as the owner chose (AC-029). Where a pending decision has a Slack message, the dashboard links to it. Rewriting the product goal (AC-056), canceling an issue (AC-067) and changing settings are not such decisions.

- [ ] **Dashboard themes and local access**
  - AC-048: The dashboard offers light, dark, and system themes, and every text and control meets WCAG 2.2 AA in both themes.
  - AC-055: The dashboard is reachable only from the machine it runs on, and another site's page open in the owner's browser can neither read nor change it.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Native desktop UI | out-of-scope | The dashboard stays a web UI embedded in the binary. |
| Making owner decisions in the dashboard | out-of-scope | Decisions are made in Slack or the owner's coding agent session; the dashboard shows state, settings and logs. |

## Non-Functional Requirements

### Performance

- The dashboard reflects a change in the factory's state within one poll interval of the daemon (selected: the requirements leave it unset; a glance must not show stale state for longer than the factory's own reaction time).

### Security

- The dashboard is local and answers only requests addressed to this machine (AC-055).

### Accessibility

- Compliance standard: WCAG 2.2 Level AA (source: the owner).
- Target assistive technologies: keyboard operation and screen readers.
- Known constraints: none.

## Success Criteria

### UI Quality Metrics

1. An accessibility check of every dashboard screen in both themes reports no WCAG 2.2 AA failure.

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Set and use the product goal](sprint-management-prd.md#mvp-requirements)
- [Reply to decisions in Slack or the coding agent session](owner-decisions-in-slack-prd.md#mvp-requirements)
- [Read events and manage error notices](events-and-error-notices-prd.md#mvp-requirements)
- [Download run records](record-export-prd.md#mvp-requirements)
- [Dashboard and Slack UI specification](../ui-spec/oven-spring-ui-spec.md)
