# PRD: Oven Spring product-wide requirements

## Overview

### One-line Summary

Oven Spring is a software factory: a single binary that takes the issues a team writes in its tracker through requirements, design, implementation, review, CI and merge with coding agents, while the owner decides only what only a person can decide, through Slack, in a channel or a direct message with its Slack app, in their own Claude Code or Codex session through Oven Spring's MCP server, or both, as they choose.

### Background

Coding agents can now carry an issue from its requester's words to a merged pull request, but most setups keep a person in every loop: someone writes the spec, cuts tasks, reviews each pull request and decides each merge. Each of those checks can be replaced by a mechanism that fixes the boundaries and the evidence a step owes, while the path between them is left to the agents (source: "Strict Boundaries, Free Path: How I Design a Software Factory", References).

What separates this from a pipeline that executes tickets is the product goal. The owner sets where the product is heading; with that goal in view at every step, the factory chooses the issues that move toward it, judges how far to take each one, and settles what no source decides on its own. The goal is therefore the most important thing the factory shows and the first thing every agent receives.

Oven Spring is built from that published design so that it can be brought into any repository from outside, configured per repository, and kept current as it evolves.

## User Stories

### Primary Users

- **Owner**: the person who points the factory at a repository, sets its product goal, answers the decisions only a person can make, and judges each sprint. Technical, but delegates the work and does not review code.
- **Requester**: anyone who writes issues in the tracker. Interacts with the factory only through the issues they write and, when they hold write access, through review comments on its pull requests.
- **Reviewer**: a person with write access who reviews a factory pull request on GitHub, by choice or because a branch rule requires an approval.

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

None sourced for v0.1.0.

### Qualitative Metrics

1. The owner runs complete sprints on several repositories with real issues and judges the result fit to release as v0.1.0.
2. During those sprints, decisions reach the owner only when they are the owner's to make, and the owner does not need to read code to approve merges.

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
- **Sprint**: one purpose, the issues it needs, and the key results that show it reached; judged by the owner at its end.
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
