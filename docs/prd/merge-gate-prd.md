# PRD: Approve and merge pull requests

## Overview

### One-line Summary

Choose who merges and hold changes that require owner approval. When the factory merges, it uses the exact commit whose required checks passed.

### Background

A wrong merge cannot be taken back, so the merge gate acts on the exact commit that passed. Bringing the base into a branch makes a new commit, and that commit goes through CI and review again and, for an issue whose change needs one, the owner's merge approval again; so the factory brings the base in only when the work needs it (AC-082).

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Base branch and merge settings**
  - AC-010: The owner can set the base branch that issue branches start from and merge into.
  - AC-011: The owner can set who merges: `factory` (the factory merges once every condition holds) or `owner` (the factory stops when the pull request is ready to merge and the owner merges).

- [ ] **Required checks, approvals, and holds**
  - AC-026: When the merge setting is `factory`, the factory merges only the exact commit whose required checks passed, every required approval is present, and every owner approval the change needs is recorded; otherwise the issue goes back to the step that can make it hold.
  - AC-082: The factory brings the base into an issue's branch, or into the branch of the working agreements' pull request, only before it opens the pull request and when GitHub reports that the pull request cannot merge as it stands for a reason bringing in the base addresses: a conflict with the base, or the repository's rule that the branch be up to date with the base. GitHub decides whether a pull request can merge; the factory acts on GitHub's answer instead of predicting it. Pending checks or reviews, and a head that moved, go on through their own paths without bringing in the base. So when another pull request merges and GitHub still lets a waiting pull request merge as it stands, that pull request is not pushed again, CI and review are not asked again for it, and an owner's merge approval already given on its commit stays valid.
  - AC-027: When the merge setting is `owner`, the factory never merges; it tells the owner that the pull request is ready, in each way they chose to talk with the factory (AC-029, AC-095), and it continues the issue as merged once the owner merges it.
  - AC-028: When a pull request touches a category held for the owner (schema changes, external connections, infrastructure or CI changes, changes to contracts consumed outside the repository, and the files of AC-014), then in the `factory` setting the merge waits for the owner's approval, given in Slack or through MCP (AC-032).
  - AC-014: When a pull request changes the factory's configuration, working agreements, knowledge or the repository's agent instructions file, then the merge gate holds it for the owner in either merge setting.
  - AC-069: The owner names kinds of change a person reviews, each described in their own words (for example, payments). The design and the code review judge which a change falls under. When the factory merges, such a change waits for the owner's approval of its commit, as a held category does; when people merge, the ready-to-merge message names each kind with its words. Neither asks to approve the design.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| A merge setting between `factory` and `owner` | out-of-scope | Branch rules already express required approvals; a third setting adds nothing. |

## Non-Functional Requirements

### Reliability

- A wrong merge cannot be taken back, so the merge gate is deterministic and acts only on the exact commit whose checks passed (AC-026).

## Technical Considerations

### Constraints

- The checks the base branch requires are the repository's standard for merging; the factory adds none of its own.
- Whether a pull request can merge as it stands, including whether it must be up to date with the base, is GitHub's answer under the repository's branch rules; the factory adds no such condition of its own (AC-082).

### Risks and Mitigation

| Risk | Impact | Probability | Mitigation |
|------|--------|-------------|------------|
| A wrong merge reaches the base branch | High | Low | Deterministic gate on the exact commit; held categories; owner merge setting |

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Preview a held merge and approve it in Slack or through MCP](owner-decisions-in-slack-prd.md#mvp-requirements)
- [Get approvals through pull request review](code-and-pull-request-review-prd.md#mvp-requirements)

### Glossary

- **Merge gate**: the deterministic check that merges a pull request or holds it.
- **Held category**: a kind of change the owner must approve before the factory merges it.
