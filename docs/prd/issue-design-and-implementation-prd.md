# PRD: Set requirements, design, and implement an issue

## Overview

### One-line Summary

Settle what an issue must accomplish, follow the workflow for its scale, and prove the implementation with executable checks.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Issue requirements and design**
  - AC-018: For each issue, the lead reads the issue as its requirement, settles one observable outcome, the non-goals, and each requirement with its source, and judges its scale from repository evidence before anything is designed; when the code already delivers the outcome, the lead closes the issue with the evidence. Each scale runs the implementation workflow the factory's sources define for it: a small change goes to implementation without design documents.
  - AC-019: An issue that needs design has its design verified against the code and reviewed before code is written, and its design documents and the implementation reach the base branch in the same pull request.
  - AC-061: When an issue holds several independently valuable outcomes, the lead writes a PRD only from what the issue says and the owner's answers to its questions, the reviewer reviews it, and the owner approves it, in Slack or through MCP (AC-032 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements)), before design starts. When an issue of any scale alters behavior existing PRDs state, each of those PRDs is updated the same way, so no PRD is left stating what the product no longer does. All the PRDs an issue writes or updates are reviewed together and approved together, in one request that shows every one of them, before the work goes on, and every one of them is passed on to the work after approval.

- [ ] **Implementation checks**
  - AC-020: Each implementation task ends in an executable check whose result proves the task, and the factory commits work only after the repository's quality checks pass on it.

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Review the implemented change](code-and-pull-request-review-prd.md#mvp-requirements)
- [Approve product decisions in Slack](owner-decisions-in-slack-prd.md#mvp-requirements)
