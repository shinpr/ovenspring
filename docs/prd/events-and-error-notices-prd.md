# PRD: Read dashboard events and receive error notices

## Overview

### One-line Summary

Review recorded factory events and hear when an error starts and when it clears while notices are on.

### Background

The owner can see what the factory did and tell whether something went wrong without opening the factory's files.

## User Stories

### User Stories

```
As an owner
I want to read on the dashboard what the factory did, and to hear about an error once when it starts and once when it clears
So that I know whether something went wrong without opening the factory's files
```

### Use Cases

9. Something in the factory starts failing and keeps failing. With error notices on, the owner hears in Slack once that the error started, nothing more while it repeats, and once that it cleared, and an owner working in their coding agent session can tell there that the error is going on until it clears; the events page shows what the factory did meanwhile. An owner who does not want these notices turns them off in Settings and still reads every event on the events page.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Dashboard events and error notices**
  - AC-076: The dashboard has a page that lists the factory's recorded events, newest first. Each entry shows when it happened, what happened, and the issue or sprint it concerns when it concerns one, so the owner can tell what the factory did without opening its files. The filter command's drops, with key, URL and reason, and its failures, with key and what failed, appear there (AC-072).
  - AC-077: While error notices are on (AC-078), the owner learns of each error in the ways they chose to talk with the factory, both when they chose both. In Slack, when an error starts, the owner is told once that it started; however often it repeats while it lasts, they are told nothing more about it; when it clears, they are told once that it cleared (source: GH-9; Slack only: the owner's answer on GH-140). In their coding agent session, the session shows, for as long as an error is going on, that it is going on, and stops showing it once it clears, with no separate start or clear message (AC-102 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements); source: GH-142). A failure of the filter command is such an error. Which other events count as errors is settled by the design (source: GH-9, "Left to the design"). The events page (AC-076) lists every error in every choice, and lists under Errors now each error going on.
  - AC-078: The owner turns error notices (AC-077) on or off in the dashboard's Settings, like the other settings, whichever way they chose to talk with the factory (AC-098 in [Install and set up](install-and-set-up-prd.md#mvp-requirements)); they are on by default. Turning them off stops the Slack notices and the session's showing of errors (AC-102), and only those: the events page (AC-076) still shows every event, and a pause the factory makes itself is still told (AC-037 in [Pause, resume, and recover work](factory-recovery-prd.md#mvp-requirements); AC-103 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements)) (source: the owner's answer on GH-9; the session: GH-142 and the owner's answer on it).

## Success Criteria

### Qualitative Metrics

4. The owner can read what the factory did from the dashboard, and, while error notices are on (AC-077), hears in Slack about an error once when it starts and once when it clears when they chose Slack, and sees in their coding agent session that it is going on until it clears when they chose the session, both when they chose both, instead of finding it in a file or not at all; an owner who turns notices off receives no error notice and still reads every event on the events page (source: GH-9 and the owner's answer on it; the session: GH-142).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Filter drops and failures shown on the events page](issue-intake-filter-prd.md#mvp-requirements)
- [Dashboard accessibility and local access](dashboard-progress-prd.md#mvp-requirements)
- [Errors and pauses in the coding agent session](owner-decisions-in-slack-prd.md#mvp-requirements)
