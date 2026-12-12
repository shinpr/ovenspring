# PRD: Oven Spring product-wide requirements

## Overview

### One-line Summary

Oven Spring is a single binary that brings a software factory into an existing repository. Coding agents take selected issues from requirements through design, implementation, review, CI and merge.

### Background

Three commitments guide every product decision.

1. **Deliver outcomes toward a goal.** The owner sets where the product is heading. Every agent receives that goal first. It guides issue selection, how far to take each issue and choices the evidence leaves open. The lead selects only issues that advance the goal and groups those that deliver one outcome into a sprint. Other issues wait. This gives the owner a unit they can deploy and judge by its real effect, lets the team run independent work in parallel while respecting dependencies and avoiding collisions, and focuses the owner's attention on one judgment per sprint. The goal stays fully visible ahead of the content on every dashboard screen after setup, even when long. The owner rewrites it directly as priorities change.
2. **Let the factory run on its own.** The team sets boundaries and the evidence each step owes. Agents choose how to work within them. The lead handles exceptions, including redesigning an issue. An owner's answer becomes a premise for later work, so prescribing a solution midstream can propagate unnecessary work and maintenance cost. The owner describes problems in issues and answers only the decisions that require a person. Keep them informed. Keep outstanding requests easy to find alongside the work they hold. Bring a stop that needs the owner to the fore until they can resume.
3. **Fit the team's way of working and keep improving that fit.** The factory adapts to the repository. After setup and whenever practices change, the owner sets who merges, what requires approval or human review, where agreements and knowledge live and how agents use repository skills. When results disappoint or models change, they trace the work to the responsible role and tune its configuration. Settings remain a primary destination throughout the life of the repository.

## User Stories

### Primary Users

- **Owner** — Technically experienced and accountable for product direction and outcomes. They delegate implementation and code review. Only owners use the local dashboard. They choose Slack (channel or direct message), their own Claude Code or Codex session through MCP, or both for decisions. Routine terminal use is limited to installing, starting and stopping the factory.
- **Requester**: anyone who writes issues in the tracker. Interacts with the factory only through the issues they write and, when they hold write access, through review comments on its pull requests.
- **Reviewer**: a person with write access who reviews a factory pull request on GitHub, by choice or because a branch rule requires an approval.

### Owner journey

Slack handles most day-to-day interaction. The dashboard lets the owner recover the overall picture without replaying that conversation. In the goal loop, the owner sets direction and judges what the sprint delivered. In the improvement loop, they use the evidence from a run to tune how the factory works. A star marks stages where the dashboard plays a central role.

#### Goal loop

| Stage | Trigger and frequency | Where | What the owner needs to know | What the owner does |
|---|---|---|---|---|
| ★ 1. Catch up | Slack has gone quiet or the owner returns after time away | Dashboard → Now | What the sprint is for in light of the goal, whether the factory is running, what finished and how, what remains, what is repeating, where time and cost went and what still needs an answer | Decides whether to leave it running, investigate an issue or follow a missed request |
| ★ 2. Decide | A notice or a pending request found on Now | Slack or the coding agent session. A notice can open a prototype on the dashboard | Which decision holds which work, why it needs the owner, the options and the recommendation | Follows the request to the conversation, reviews code on GitHub or checks behavior in an available preview, then answers in the chosen way |
| 3. Resume after a pause | A notice. Usage limits can pause the factory repeatedly | Notice; resume in Slack or the session | That it stopped, why, when it can resume, and where to resume it | Waits, then resumes. Error notices follow the [chosen channels and settings](events-and-error-notices-prd.md) |
| 4. Approve a sprint; judge its outcome | Once per sprint each | Slack or the session; the dashboard keeps the history | For approval: the goal, the purpose, the key results, the bundled issues and why. For judgment: how the review assessed each key result, with evidence; changes to the working agreements | Approves; later replies, closes the sprint, or rewrites the goal (stage 5). May deploy the sprint and judge its real result |
| ★ 5. Rewrite the goal | The order of priorities changes, or a sprint's outcome shows the direction should change | Dashboard | What changes when it is saved: the running sprint keeps its purpose; the next proposal moves toward the new goal | Rewrites it |

#### Improvement loop

| Stage | Trigger and frequency | Where | What the owner needs to know | What the owner does |
|---|---|---|---|---|
| ★ 6. Fit the factory to our way of working | After setup or when checking or changing team practices | Dashboard settings | The current configuration, what each setting means, which work it affects and what a change would do | Checks the team’s policies and changes the relevant setting in place |
| ★ 7. Dig, then tune | Repeated corrections, time or cost worth investigating, a poor result or a model change | Now or records → issue → run → settings | Which steps repeated, what the agent was asked and did, and the role, CLI, model and effort used | Reads the session alongside the configuration and tunes that role’s CLI, model, effort, skills or instructions for future runs. The MCP server list is shared by all roles. Records can also be downloaded for analysis |

Outside the loops, stage 8 covers what happens once or rarely, on the dashboard: the first start (setup), and cancelling an issue that events outside the factory have made unnecessary.

For each owner-facing surface, start with the stage, the owner's question and their next action. These determine what belongs there and how much attention it deserves. Show rare situations when they occur. Use the [dashboard information and navigation design](../ui-spec/dashboard-information-design.md) for the paths and priorities that follow from this journey.

### Scope Boundary Diagram

```mermaid
C4Context
    Boundary(scope, "In Scope") {
        System(factory, "Factory daemon", "board, launcher, merge gate, hooks")
        System(cli, "Command line", "start, stop")
        System(dash, "Local dashboard", "state, settings, logs")
        System(slack, "Slack channel or direct message", "decisions and conversation, when the owner chooses it")
        System(session, "Owner session", "MCP server and status line for decisions, when the owner chooses it")
        System(adapters, "Tracker adapters", "Linear, GitHub Issues")
        System(backends, "Agent backends", "Claude Code, Codex, OpenCode, Antigravity")
        System(prompts, "Factory rules, roles, steps, skills", "shipped in the binary")
    }
    Boundary(out, "Out of Scope") {
        System(jira, "Jira and other trackers")
        System(gpui, "Native desktop UI")
        System(remote, "Remote access to previews")
        System(opguard, "Guard hooks for OpenCode")
    }
```

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Product language**
  - AC-050: Every text in the product, the dashboard and the factory's own Slack messages, is in English.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Migrating, or staying compatible with, state written by earlier versions | out-of-scope | The owner's words on GH-81: "State written by earlier versions needs no migration and no compatibility." |
| Repositories with rules on the text the factory writes (commit messages, pull request titles and bodies) | out-of-scope | The factory writes these itself in fixed forms; supporting such rules spreads the authorship over every committing step. A refused commit or a failed check stops the issue and reaches the owner with a recovery procedure (AC-062 to AC-064). |

## Non-Functional Requirements

### Performance

- Factory overhead is negligible next to agent launches; no throughput target is set.

### Security

- Credentials never enter the repository, logs, downloads, or prompts (AC-013, AC-047).
- External input that can steer an agent is accepted only from the sources the factory trusts for it: issue text the owner's filter command drops is removed from intake, so no agent reads it from then on (AC-072, AC-073), and review comments are answered only from write-access accounts and configured bots (AC-022, AC-023).

### Neutrality

- The product, its documentation and its examples name no organization, product or project other than the tools it integrates with; examples use fictional names.

## Success Criteria

### Quantitative Metrics

No quantitative target is set.

### Qualitative Metrics

1. The owner runs complete sprints on several repositories with real issues and judges whether each sprint achieved its intended outcome. For v0.1.0, the owner judges the result fit to release.
2. During those sprints, decisions reach the owner only when they are the owner's to make, and the owner does not need to read code to approve merges.
3. When the team’s workflow or models change, the owner can adjust the factory and use later runs to judge the result.

## Technical Considerations

### Dependencies

- Agent CLIs: Claude Code, Codex, OpenCode, Antigravity (whichever the configuration uses).
- `git` and GitHub (repository hosting, pull requests, branch rules, CI status).
- Tracker: Linear or GitHub Issues.
- Slack workspace with an app the owner installs, when the owner chooses Slack (AC-098 in [Install and set up](install-and-set-up-prd.md#mvp-requirements)); the permissions the app asks for are those AC-107 there states for a channel and for a direct message.

### Assumptions

- The agent CLIs keep a non-interactive mode with machine-readable output and a hook or equivalent for Claude Code and Codex.
- Slack Socket Mode remains available, so the factory needs no public endpoint when the owner chooses Slack.
- Linear's and GitHub's APIs expose issue dependencies (Linear relations; GitHub `dependencies/blocked_by`).

### Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| Prompt injection through issues or review comments | High | Medium | Respond only to write-access accounts and configured bots (AC-023); the owner's filter command removes the issues it drops from intake (AC-072, AC-073); guard hooks; no production credentials on the machine |
| Agent CLI changes break launching or output parsing | Medium | Medium | One backend adapter per CLI; failure classification falls back to pausing with the log |

## Undetermined Items

None.

## Appendix

### References

- Strict Boundaries, Free Path: How I Design a Software Factory — https://www.norsica.jp/blog/how-i-design-a-software-factory.md
- When Better Models Make Old Agent Workflows Worse — https://www.norsica.jp/blog/when-better-models-make-old-agent-workflows-worse.md

### Glossary

- **Factory**: the daemon and agents that take issues from the tracker to merged pull requests.
- **Owner**: the person who runs the factory for a repository and holds its decisions.
- **Product goal**: where the product is heading, in a short text the owner rewrites as circumstances change; every sprint serves it.
- **Sprint**: one purpose, the issues it needs, and the key results that show whether it was achieved; judged by the owner at its end.
- **Lead / executor / reviewer / analyzer**: the four roles that do the factory's work.

### Feature PRDs

- **R1 Install and enable** — [install and set up](install-and-set-up-prd.md)
- **R2 Updates** — [install and set up](install-and-set-up-prd.md)
- **R3 Configuration** — [agent configuration](agent-configuration-prd.md), [merge gate](merge-gate-prd.md), [install and set up](install-and-set-up-prd.md)
- **R4 Sprint planning** (source: the factory loop in the design article) — [sprint management](sprint-management-prd.md), [issue intake filter](issue-intake-filter-prd.md)
- **R5 Issue pipeline** (source: the design article's loop) — [issue design and implementation](issue-design-and-implementation-prd.md), [code and pull request review](code-and-pull-request-review-prd.md), [merge gate](merge-gate-prd.md)
- **R6 Decisions and conversation in Slack and the owner's coding agent session** — [owner decisions in slack](owner-decisions-in-slack-prd.md), [factory recovery](factory-recovery-prd.md)
- **R7 Exceptions and resilience** (source: the design article's exceptions and running sections) — [factory recovery](factory-recovery-prd.md), [owner decisions in slack](owner-decisions-in-slack-prd.md), [merge gate](merge-gate-prd.md), [sprint management](sprint-management-prd.md)
- **R8 Sprint review and retrospective** (source: the design article) — [sprint management](sprint-management-prd.md)
- **R9 Dashboard** — [dashboard progress](dashboard-progress-prd.md), [record export](record-export-prd.md), [events and error notices](events-and-error-notices-prd.md)
- **R10 Agent backends** — [agent configuration](agent-configuration-prd.md)
- **R11 Guard boundaries** (source: the design article's deterministic boundaries) — [agent configuration](agent-configuration-prd.md), [dashboard progress](dashboard-progress-prd.md)
