# PRD: Review changes and respond to findings

## Overview

### One-line Summary

Review factory changes, judge and answer findings, and obtain approvals when branch rules require them.

### Background

Reviewers with repository write access can influence the change through their review comments.

## User Stories

### User Stories

```
As a reviewer
I want my review comments on a factory pull request to be answered the way the factory answers any reviewer
So that my judgment counts and a required approval can be obtained
```

### Use Cases

4. The repository requires one approving review. A teammate reviews, requests changes, the factory answers each comment, pushes, asks for a re-review, and merges once approved.
5. The repository requires one approving review. A teammate leaves a comment review without approving; the factory answers it and pushes, asks the teammate to review again, and merges once approved.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Review and respond to findings**
  - AC-021: Code review and security review run as separate launches for every issue. Each finding, from a reviewer or a bot, reaches the step that wrote what it reviews as it was raised, and that step judges it before anything is changed: what leaving it costs against what answering it adds, preferring no change, removal or reuse; only what it applies is changed, and a finding whose answer would change the outcome reaches the owner.
  - AC-022: When a pull request receives review comments from a bot or from an account with write access to the repository, then each comment is judged the same way as an internal finding, except that a finding a bot itself rates optional is declined without further judgment, and each is answered in its thread with the commit that applied it or the fact that settles its decline.
  - AC-023: Comments from accounts without write access and not configured as review bots receive no response and cause no change.
  - AC-024: When the branch rules require approving reviews, then the factory waits for them without blocking other issues, asks reviewers who requested changes to review again after the factory pushes, and requests approval again when a push dismissed an earlier one. While a required approval is still missing after a push, it also asks to review again each reviewer with write access, other than a bot, whose latest review is a comment and who has no approval still standing.
  - AC-025: When a finding's resolution would change the issue's outcome, its non-goals, or what the owner decided, then it reaches the owner instead of being applied or declined.

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Use required approvals at merge](merge-gate-prd.md#mvp-requirements)
- [Escalate decisions to the owner](owner-decisions-in-slack-prd.md#mvp-requirements)
