# PRD: Plan, run, and review sprints

## Overview

### One-line Summary

Set a product goal, approve a sprint that serves it, and review the results before closing the sprint.

### Background

The product goal guides which issues the factory chooses and what state of the product or its users the sprint aims to reach.

## User Stories

### Use Cases

6. At the end of the sprint the owner receives the sprint review in Slack, in their coding agent session, or in both, as they chose: key results judged and the retrospective's agreement changes. The owner replies with what they think of the result, or closes the sprint; closing lets the review's agreement and knowledge changes take effect (merge, or, when the owner keeps them only on this machine, apply there) and approves nothing else, the next sprint least of all. The next sprint is proposed on its own, from what the sprint showed and what the owner said about it, and starts when the owner approves that proposal.

### User Journey Diagram

```mermaid
journey
    title Owner journey through one sprint
    section Set up
      Install the binary and start it in a repository: 3: Owner
      Connect tracker, choose Slack, the session or both, choose roles: 3: Owner
    section Sprint
      Approve the proposed sprint in Slack or the session: 4: Owner
      Answer a spec question in Slack or the session: 4: Owner
      Approve a held merge after a preview: 4: Owner
      Glance at the dashboard: 5: Owner
    section Review
      Read the sprint review and close the sprint: 4: Owner
      Download the sprint records: 4: Owner
```

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Set the product goal and plan a sprint**
  - AC-015: When no sprint is running and the product goal is set, then the lead proposes a sprint from the product goal and every open issue intake admits (AC-072): one purpose, stated as the state of the product or its users it reaches, the issues it needs, their dependencies, and key results that judge that state, never the work; what each issue requires is settled in that issue's own steps. The proposal reaches the owner in each way they chose to talk with the factory (AC-029). A proposal with no issue starts no sprint and asks the owner for no decision: the dashboard shows that the factory waits for an issue, and, when the owner chose Slack, a Slack notice tells them what is missing; the lead proposes again once intake admits an open issue, or once the owner rewrites the product goal, then toward the new goal from the open issues intake already admits.
  - AC-056: The product goal is shown in the same place on every dashboard screen after setup, whose last step sets it first, and the owner rewrites it there; the next sprint proposal uses the goal as it stands, and the running sprint continues.
  - AC-057: Every agent launch receives the product goal and the current sprint's purpose, and every message that proposes or reviews a sprint states the product goal it serves.
  - AC-016: When the owner approves a sprint proposal, in Slack or through MCP (AC-032), then the sprint starts and its independent issues run in parallel, each on its own branch and worktree.
  - AC-017: When the owner answers a sprint proposal with anything other than approval, then the lead revises the proposal from that answer.

- [ ] **Run servers for parallel issues without coordinating port numbers** (GH-241)
  - AC-129: Oven Spring supplies each issue's execution environment with the configured number of distinct ports. Each port stays exclusive to that issue while in use. The repository's application and tests use the supplied values to start and reach their servers. This applies whether Oven Spring starts the product or runs tests alone with `ovenspring app run` and `nothing_to_run = true` (AC-066 in [Install and set up](install-and-set-up-prd.md#mvp-requirements)).
  - AC-130: During repository setup, the owner can set how many ports each issue needs, counting all product and test servers that run at the same time. When the repository shows how many are needed, setup suggests that count. Otherwise, setup defaults to one port and can proceed without further input about ports. The owner can change the count later in the dashboard's Settings.
  - AC-131: Existing projects that use a single `PORT` continue to work without additional configuration.

- [ ] **Review and close a sprint**
  - AC-041: When every issue of the sprint has merged, been held for the owner, or been dropped, then the analyzer collects the facts, the lead judges each key result, and reviews the working agreements; the owner receives it as one review in each way they chose to talk with the factory (AC-029). The owner replies or closes the sprint, in Slack or through MCP (AC-095): a reply about how the factory works revises the review's agreement changes, a reply about what to build next reaches the next sprint's proposal, and closing ends the sprint; the next sprint starts as AC-015 describes.
  - AC-042: When the owner closes the sprint, then the changed working agreements reach the base branch before the next sprint starts; when the owner keeps them only on the machine where the factory runs (AC-105), they are in effect there before the next sprint starts.
  - AC-070: The sprint review keeps the factory's knowledge, as it keeps the working agreements: facts about the product, its code or its environment that change how the factory acts there and that the code and documents do not show, learned from the sprint's failures, from what the owner told the factory, and from research. Each sprint it keeps, rewrites or drops each file by what the sprint showed of it (whether the work there read it, whether it held, whether what it describes still exists) and by the owner's reply to the review, and adds only what later work needs. Every launch reads the knowledge that bears on a choice before making it. When the owner keeps them in the repository, its changes reach the base branch through the same pull request as the working agreements, each in the folder the owner set to fit the repository's layout (`.ovenspring/knowledge` and `.ovenspring/agreements` when none is set), and the next sprint is proposed once it merges. When the owner keeps them only on the machine where the factory runs (AC-105), closing the sprint applies both changes there, no pull request is opened and the owner is asked to merge or approve none, and the next sprint is proposed once they are applied.

- [ ] **Keep the working agreements and knowledge only on this machine**
  - AC-105: The owner can turn off keeping the working agreements and knowledge in the repository, as one setting for both, in the dashboard's Settings like the other settings (AC-059 in [Install and set up](install-and-set-up-prd.md#mvp-requirements)); they are kept in the repository until the owner turns it off. While it is off, the factory keeps them only on the machine where it runs, in a place the factory chooses, and writes neither to the repository; every launch reads them from that place, and the sprint review keeps them there (AC-070). When the owner switches the setting, what the other place holds need not be carried over (source: GH-148 and the owner's words: "When the owner turns off keeping them in the repository, the factory decides where they are kept." "When the owner switches this setting, what the other place holds need not be carried over.").

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Carrying over the working agreements and knowledge between the repository and this machine when the owner switches the setting | out-of-scope | The owner's words on GH-148: "When the owner switches this setting, what the other place holds need not be carried over." |

## Non-Functional Requirements

### Scalability

- Issues run in parallel up to the limits the owner configures, each with its own worktree, ports (AC-129) and local data.

## Success Criteria

- Developers can run multiple servers per issue across parallel issues without coordinating port numbers manually. Each issue reliably reaches its own servers, both when Oven Spring starts the product and when tests alone start the servers.

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Install the factory and start a repository](install-and-set-up-prd.md#mvp-requirements)
- [Filter the issues available for a proposal](issue-intake-filter-prd.md#mvp-requirements)
- [Track the sprint from the dashboard](dashboard-progress-prd.md#mvp-requirements)
- [Owner approvals in Slack and through MCP, as the owner chose](owner-decisions-in-slack-prd.md#mvp-requirements)
- [Hold changes to working agreements and knowledge](merge-gate-prd.md#mvp-requirements)

### Glossary

- **Working agreements**: what the team learned about its own work, reviewed at every retrospective.
