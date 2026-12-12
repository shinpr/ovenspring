# PRD: Dashboard built around the owner's journey

## Overview

### One-line Summary

After quiet in Slack or time away, owners can judge whether to leave the factory running, follow outstanding requests and investigate or tune the work from evidence.

### Background

The owner's words (GH-192):

- "When I open the dashboard between other tasks, I can see how many issues have ended, but I cannot consistently tell at a glance how far the sprint has progressed toward its outcome or whether I can leave the factory running."
- "When a decision is waiting for me, I have to piece together what depends on my answer from other issue rows."
- "When I investigate a disappointing result, I cannot follow a run directly to the settings for the role that produced it."

The redesign covers "the dashboard as a whole after setup", following the [owner journey](oven-spring-product-wide-prd.md#owner-journey) and the [dashboard information and navigation design](../ui-spec/dashboard-information-design.md). Today the hub shows the sprint's purpose and how many of its issues have ended; decisions are listed with their issue only; a run shows its model, effort and log, with no way to its role's settings.

On progress while a sprint runs, the owner answered (GH-192): "While a sprint is running, I want to see at a glance what outcome we are working toward, how the work to deliver it is progressing, and whether I can leave the factory running. The actual outcome depends on what happens after the work reaches users, which is beyond what the factory can observe. Progress during a sprint means progress of the work toward the intended outcome. Key results are assessed at the sprint review. Follow the information and navigation design for what belongs on the hub and what belongs in the sprint record."

The owner clarified after trying the prototype that Slack handles routine interaction. Quiet periods and returning after an absence make it hard to distinguish progress from repeated work or find missed requests. The dashboard restores that context and explains what the factory’s settings do.

## User Stories

### Primary Users

The owner: the developer who runs Oven Spring on their repository and hands it issues.

### User Stories

```
As an owner
I want to see what changed, what keeps repeating and what still needs me
So that I can decide whether to leave the factory alone or investigate without reading every Slack message
```

### Use Cases

1. Slack has gone quiet. The owner sees one issue moving through implementation and another returning to review after multiple corrections. They compare elapsed time and cost and open the latter issue to inspect the runs (stages 1 and 7).
2. Returning after time away, the owner finds an earlier question and a merge alongside the rest of the sprint. They see the impact of each, follow the question to its conversation and the pull request to GitHub, and use a preview when offered (stage 2).
3. A result disappoints. The owner opens the issue, then the run that produced it, reads what the agent was asked (the step and the issue) and what it did, with which configuration, and goes straight to that role's settings to change it (stage 7).
4. Before changing how reviews work, the owner checks the saved policy and sees when the lead would step in and when the owner would be asked (stage 6).

## Functional Requirements

All requirements below are `desired-future`. The [information and navigation design](../ui-spec/dashboard-information-design.md) governs which page answers which question, what each page shows and how much attention each item gets (its sections 2 to 4), and the paths between pages (its section 5). The acceptance criteria below state the observable results the owner's words ask for.

### MVP Requirements

- [ ] **Every page after setup follows the owner journey**
  - AC-112: Every dashboard page after setup is one of the pages in section 3 of the information and navigation design (the hub, decision material, goal, issue, run, sprint record, records, settings), shows what section 4 gives it, and carries the product goal, linked to the goal page, and the same navigation with three destinations: the hub, the records (sprint records, and events and runs) and settings.
  - AC-113: The capabilities the feature PRDs give the dashboard keep working after the redesign: their validation, permissions, failure recovery, local-only access (AC-055), sandboxed prototypes, themes and WCAG 2.2 AA (AC-048). Setup is unchanged.

- [ ] **Tell at a glance whether the sprint's work is on its way** (the owner's answer on GH-192)
  - AC-114: Now keeps the product goal, sprint purpose and factory state prominent. Across working, waiting and paused states the owner can find the same issue and compare its position in a consistent overview. Each issue appears once with its current activity and phase, hold, request, wait to start and cause, or ending and how it ended. A stop requiring the owner shows why, when and where to resume (AC-043).
  - AC-126: On Now the owner can compare where time and reported cost went across sprint issues. When review and correction repeat within a phase, the owner can see the repetition and time in that phase even if the latest run just started, then follow the issue to the relevant runs and findings. Use existing records. Distinguish pending or unreported cost from zero.
  - AC-115: While a sprint runs, neither the hub nor the sprint record shows a measure or a judgment for a key result, only the key results as written (AC-124); key results are judged at the sprint review (AC-041).
  - AC-116: When nothing waits on the owner and the factory is working, the hub asks nothing of the owner: it shows no decision area, no error area and no section for a state the sprint is not in.

- [ ] **See what depends on a decision waiting for the owner**
  - AC-117: Each decision waiting on the owner, on the hub and on its issue's page, shows what is asked, which issue it concerns when it concerns one, what waits on the answer, and where to answer it, linking the Slack message when it has one (AC-049). What waits on the answer names the work the decision itself holds (AC-030): for a sprint approval, the proposed sprint's issues (AC-016); for the sprint review, closing the sprint and the next sprint's proposal (AC-041); for a decision on an issue, that issue's own work and the sprint's issues that wait on that issue, directly or through other issues, as the sprint records their dependencies.
  - AC-118: Now keeps outstanding requests discoverable until resolved, including older requests alongside newer ones, without displacing unrelated work or repeating the conversation. A pull request awaiting the owner’s merge links to GitHub (AC-068).
  - AC-127: From the relevant work on Now or the issue, the owner can reach the available conversation, GitHub pull request for code review or merge, and the existing way to start a preview for behavior checks when offered. Respect the chosen channels and preview availability (AC-031, AC-095, AC-066).
  - AC-119: A link in a notice opens the decision's material: what is being decided, for which issue, the material itself (a prototype works in the page), what waits on the answer, and the ways to answer (the Slack message, or the coding agent session when the owner chose it). The page offers no control that answers the decision. A prototype approval link the factory posted in Slack (AC-031), including one posted before the redesign, keeps opening this page with the prototype the issue's link selects today: the issue's prototype from the sprint now working it, or from its latest sprint when no sprint is working it.

- [ ] **Follow a run to the settings of the role that produced it**
  - AC-120: From an issue's page and from the records, the owner opens a run and sees what the agent was asked (the step and the issue) and what it did (the session exchange), its result, and its role, CLI, model, effort, duration and cost (AC-111).
  - AC-121: The run distinguishes its recorded configuration from current settings. One link opens that role’s CLI, model, effort, skills and instructions for future runs. The role view shows the shared MCP servers and permission mode and links directly to their editor for all roles (AC-052, AC-058).

- [ ] **Look back and investigate**
  - AC-122: The issue page leads with the outcome the issue delivers and its non-goals, then where it stands or how it ended; its sprint, tracker issue and pull request, its phases with their times, its answered decisions, its review findings and what was done with each, its documents and its runs with their cost stay reachable from it (AC-044), and the owner can still cancel an issue that has not ended there (AC-067).
  - AC-123: The records page lists events and runs together, newest first, filterable by sprint and by issue, with no sprint filter applied until the owner selects one; an issue leads to its page and a run to its run page, and the records stay downloadable (AC-045, AC-046, AC-076, AC-079).
  - AC-124: The sprint record shows a sprint's purpose and its key results as written; while the sprint runs, its progress (as on the hub); once reviewed, the sprint review's judgment on each key result with its evidence one step away. It also shows the sprint's dates and cost, its issues and how each ended, and the changes it made to the working agreements.

- [ ] **Settings grouped by what the owner is doing**
  - AC-125: Owners can go directly to the task in P8 of the information and navigation design. In Agent roles, owners can compare models and effort, switch tabs without losing edits, see which roles have unsaved changes and save or cancel all role edits together. Owners can open Access for all roles and return to the selected role with every role edit intact. Saving or canceling shared access affects only shared access. In Pace and limits, round limits remain separate from escalation (AC-083). Regrouping preserves all existing settings and their scope.
  - AC-128: Owners edit current values directly. They can distinguish fixed rules from choices, identify unsaved changes and tell which edits Save and Cancel affect without a persistent list of previous values. Each repeated entry keeps its fields and actions together. They can compare alternatives, select multiple values where allowed and see required inputs and available options change with their choices. Explain defaults, risks, affected work and timing where they influence the decision. Cancel or a failed check preserves the saved values. A successful save shows the new values.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| New health assessments, completion forecasts and measurement of actual user outcomes | out-of-scope | The owner judges the recorded work. The factory cannot observe its effect on users. |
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

1. Without opening another page, the owner can distinguish activity in a repeated review cycle from progress to another phase, compare elapsed time and reported costs and see what finished and what remains (AC-114–116, AC-126).
2. With a decision waiting, the hub shows what waits on its answer, including a decision with no issue such as a sprint approval, without the owner opening any other issue (AC-117).
3. From an issue, the owner reaches one of its runs and, from there, that role's settings in one link each (AC-120, AC-121).
4. The owner can distinguish round limits from escalation, change either from its explanation, and identify whether an agent setting affects one role or every role. They can edit two roles, check permissions and available MCP servers, return to both drafts and save or cancel both from either tab without changing shared access. They can select several skills or servers, see what changing CLI removes, supply the details Linear needs and choose between checked startup commands and tests alone (AC-125, AC-128).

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
