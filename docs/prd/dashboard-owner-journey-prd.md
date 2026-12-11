# PRD: Dashboard built around the owner's journey

## Overview

### One-line Summary

Rebuild every dashboard page after setup so the owner can tell at a glance whether the sprint's work is on its way and they can leave the factory running, see what depends on a decision waiting for them, and follow a run to the settings of the role that produced it.

### Background

The owner's words (GH-192):

- "When I open the dashboard between other tasks, I can see how many issues have ended, but I cannot consistently tell at a glance how far the sprint has progressed toward its outcome or whether I can leave the factory running."
- "When a decision is waiting for me, I have to piece together what depends on my answer from other issue rows."
- "When I investigate a disappointing result, I cannot follow a run directly to the settings for the role that produced it."

The redesign covers "the dashboard as a whole after setup", following the [owner journey](oven-spring-product-wide-prd.md#owner-journey) and the [dashboard information and navigation design](../ui-spec/dashboard-information-design.md). Today the hub shows the sprint's purpose and how many of its issues have ended; decisions are listed with their issue only; a run shows its model, effort and log, with no way to its role's settings.

On progress while a sprint runs, the owner answered (GH-192): "While a sprint is running, I want to see at a glance what outcome we are working toward, how the work to deliver it is progressing, and whether I can leave the factory running. The actual outcome depends on what happens after the work reaches users, which is beyond what the factory can observe. Progress during a sprint means progress of the work toward the intended outcome. Key results are assessed at the sprint review. Follow the information and navigation design for what belongs on the hub and what belongs in the sprint record."

## User Stories

### Primary Users

The owner: the developer who runs Oven Spring on their repository and hands it issues.

### User Stories

```
As an owner
I want the dashboard to answer, on each page, the question I opened it with
So that a glance tells me I can leave the factory running, a decision shows me what waits on it, and a poor result leads me to the setting that produced it
```

### Use Cases

1. Between other tasks, the owner opens the dashboard, sees the outcome the sprint works toward, where each of its issues stands and that nothing needs them, and leaves without clicking (owner journey stage 1).
2. A decision is waiting. On the hub or the issue's page, the owner sees what is asked, which issue it concerns, what waits on the answer and where to answer it; from the notice, they open the decision material, then answer in Slack or their session (stage 2).
3. A result disappoints. The owner opens the issue, then the run that produced it, reads what the agent was asked (the step and the issue) and what it did, with which configuration, and goes straight to that role's settings to change it (stage 7).

## Functional Requirements

All requirements below are `desired-future`. The [information and navigation design](../ui-spec/dashboard-information-design.md) governs which page answers which question, what each page shows and how much attention each item gets (its sections 2 to 4), and the paths between pages (its section 5). The acceptance criteria below state the observable results the owner's words ask for.

### MVP Requirements

- [ ] **Every page after setup follows the owner journey**
  - AC-112: Every dashboard page after setup is one of the pages in section 3 of the information and navigation design (the hub, decision material, goal, issue, run, sprint record, records, settings), shows what section 4 gives it, and carries the product goal, linked to the goal page, and the same navigation with three destinations: the hub, the records (sprint records, and events and runs) and settings.
  - AC-113: The capabilities the feature PRDs give the dashboard keep working after the redesign: their validation, permissions, failure recovery, local-only access (AC-055), sandboxed prototypes, themes and WCAG 2.2 AA (AC-048). Setup is unchanged.

- [ ] **Tell at a glance whether the sprint's work is on its way** (the owner's answer on GH-192)
  - AC-114: While a sprint runs, the hub shows the sprint's purpose, as the outcome the work is toward, and each of the sprint's issues by who has it now: waiting on the owner, being worked on (with its phase), waiting to start (with what it waits on), or ended (with how it ended). The hub also states whether the factory is working or stopped, and a stop that needs the owner says why, when the factory can resume and where to resume it (AC-043).
  - AC-115: While a sprint runs, neither the hub nor the sprint record shows a measure or a judgment for a key result, only the key results as written (AC-124); key results are judged at the sprint review (AC-041).
  - AC-116: When nothing waits on the owner and the factory is working, the hub asks nothing of the owner: it shows no decision area, no error area and no section for a state the sprint is not in.

- [ ] **See what depends on a decision waiting for the owner**
  - AC-117: Each decision waiting on the owner, on the hub and on its issue's page, shows what is asked, which issue it concerns when it concerns one, what waits on the answer, and where to answer it, linking the Slack message when it has one (AC-049). What waits on the answer names the work the decision itself holds (AC-030): for a sprint approval, the proposed sprint's issues (AC-016); for the sprint review, closing the sprint and the next sprint's proposal (AC-041); for a decision on an issue, that issue's own work and the sprint's issues that wait on that issue, directly or through other issues, as the sprint records their dependencies.
  - AC-118: A pull request waiting for the owner to merge appears on the hub with where it is merged (AC-068).
  - AC-119: A link in a notice opens the decision's material: what is being decided, for which issue, the material itself (a prototype works in the page), what waits on the answer, and the ways to answer (the Slack message, or the coding agent session when the owner chose it). The page offers no control that answers the decision. A prototype approval link the factory posted in Slack (AC-031), including one posted before the redesign, keeps opening this page with the prototype the issue's link selects today: the issue's prototype from the sprint now working it, or from its latest sprint when no sprint is working it.

- [ ] **Follow a run to the settings of the role that produced it**
  - AC-120: From an issue's page and from the records, the owner opens a run and sees what the agent was asked (the step and the issue) and what it did (the session exchange), its result, and its role, CLI, model, effort, duration and cost (AC-111).
  - AC-121: The run page tells apart the configuration that run used from the role's current settings, and one link opens settings at that role, where the owner changes its CLI, model, effort, skills, instructions or MCP servers for future runs.

- [ ] **Look back and investigate**
  - AC-122: The issue page leads with the outcome the issue delivers and its non-goals, then where it stands or how it ended; its sprint, tracker issue and pull request, its phases with their times, its answered decisions, its review findings and what was done with each, its documents and its runs with their cost stay reachable from it (AC-044), and the owner can still cancel an issue that has not ended there (AC-067).
  - AC-123: The records page lists events and runs together, newest first, filterable by sprint and by issue, with no sprint filter applied until the owner selects one; an issue leads to its page and a run to its run page, and the records stay downloadable (AC-045, AC-046, AC-076, AC-079).
  - AC-124: The sprint record shows a sprint's purpose and its key results as written; while the sprint runs, its progress (as on the hub); once reviewed, the sprint review's judgment on each key result with its evidence one step away. It also shows the sprint's dates and cost, its issues and how each ended, and the changes it made to the working agreements.

- [ ] **Settings grouped by what the owner is doing**
  - AC-125: Settings are grouped as section 4 (P8) of the information and navigation design gives them: fitting the factory to the team's way of working (who merges and the base branch, changes always held, kinds of change a person reviews, review bots, commands agents may not run, how the product runs, where the working agreements and knowledge are kept, how strongly the repository's skills are read); agents per role; pace and limits (issues at once, round limits, escalation, AC-083); and connections and how the owner talks with the factory. A shared default is stated once.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Redesigning setup | out-of-scope | The issue covers "the dashboard as a whole after setup". |
| Answering owner decisions on the dashboard | out-of-scope | Decisions are made in Slack or the owner's coding agent session (AC-049). |
| A measure or judgment per key result while a sprint runs | out-of-scope | The owner's answer on GH-192: "Progress during a sprint means progress of the work toward the intended outcome. Key results are assessed at the sprint review." |

## Non-Functional Requirements

### Performance

- The dashboard reflects a change in the factory's state within one poll interval of the daemon, as the [dashboard PRD](dashboard-progress-prd.md#performance) states.

### Security

- The dashboard answers only requests from the machine it runs on, and another site's page cannot read or change it (AC-055). Prototypes stay sandboxed.

### Accessibility

- Compliance standard: WCAG 2.2 Level AA in the light and dark themes (AC-048).
- Target assistive technologies: keyboard operation and screen readers.

## Success Criteria

### Qualitative Metrics

1. With the factory working and nothing waiting on the owner, the hub shows, without a click, the outcome the sprint works toward, where each of its issues stands, and that the owner can leave the factory running (AC-114, AC-116).
2. With a decision waiting, the hub shows what waits on its answer, including a decision with no issue such as a sprint approval, without the owner opening any other issue (AC-117).
3. From an issue, the owner reaches one of its runs and, from there, that role's settings in one link each (AC-120, AC-121).

### UI Quality Metrics

1. An accessibility check of every page after setup in both themes reports no WCAG 2.2 AA failure.

## Appendix

### References

- [Owner journey](oven-spring-product-wide-prd.md#owner-journey)
- [Dashboard information and navigation design](../ui-spec/dashboard-information-design.md)
- [Track factory progress on the dashboard](dashboard-progress-prd.md)
- [Pause, resume, and recover work](factory-recovery-prd.md)
- [Answer the factory in Slack or the coding agent session](owner-decisions-in-slack-prd.md)
- [Read events and manage error notices](events-and-error-notices-prd.md)
- [Download run records](record-export-prd.md)
- [Dashboard and Slack UI specification](../ui-spec/oven-spring-ui-spec.md)
