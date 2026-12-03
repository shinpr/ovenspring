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

9. Something in the factory starts failing and keeps failing. With error notices on, the owner hears once that the error started, nothing more while it repeats, and once that it cleared; the events page shows what the factory did meanwhile. An owner who does not want these notices turns them off in Settings and still reads every event on the events page.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Dashboard events and error notices**
  - AC-076: The dashboard has a page that lists the factory's recorded events, newest first. Each entry shows when it happened, what happened, and the issue or sprint it concerns when it concerns one, so the owner can tell what the factory did without opening its files. The filter command's drops, with key, URL and reason, and its failures, with key and what failed, appear there (AC-072).
  - AC-077: While error notices are on (AC-078), when an error starts, the owner is told once that it started; however often it repeats while it lasts, they are told nothing more about it; when it clears, they are told once that it cleared. A failure of the filter command is such an error. Which other events count as errors is settled by the design (source: GH-9, "Left to the design"). The notice reaches the owner in Slack, so an owner who chose Slack, alone or with their coding agent session, is told there, and an owner who chose only their coding agent session receives no error notice; the events page (AC-076) still lists every error (source: the owner's answer on GH-140).
  - AC-078: The owner turns error notices (AC-077) on or off in the dashboard's Settings, like the other settings; they are on by default. Turning them off stops only the notices: the events page (AC-076) still shows every event (source: the owner's answer on GH-9).

## Success Criteria

### Qualitative Metrics

4. The owner can read what the factory did from the dashboard, and, while error notices are on and the notice can reach them (AC-077), hears about an error once when it starts and once when it clears, instead of finding it in a file or not at all; an owner who turns notices off receives no error notice and still reads every event on the events page (source: GH-9 and the owner's answer on it).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Filter drops and failures shown on the events page](issue-intake-filter-prd.md#mvp-requirements)
- [Dashboard accessibility and local access](dashboard-progress-prd.md#mvp-requirements)
