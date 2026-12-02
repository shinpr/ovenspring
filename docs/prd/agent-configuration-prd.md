# PRD: Configure and restrict agent launches

## Overview

### One-line Summary

Choose the CLI, model, effort, skills, and instructions for each role, and control the permissions agents run with.

### Background

The owner configures each role to fit the repository and its cost constraints.

## User Stories

### User Stories

```
As an owner
I want to choose, per role, the agent CLI, model, effort, extra skills and additional instructions
So that the factory fits my repository and my cost constraints
```

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Role settings**
  - AC-007: The owner can set, for each role (lead, executor, reviewer, analyzer), the agent CLI, model and effort, and the change applies from that role's next launch.
  - AC-008: The owner can select, for each role, skills found in the repository folder that role's CLI reads (`.claude/skills` for Claude Code, `.agents/skills` for Codex and Antigravity CLI, either for OpenCode), and a launch of that role loads them in addition to the factory's own skills.
  - AC-009: The owner can set, for each role, additional instructions, and a launch of that role receives them at the end of its prompt.

- [ ] **Agent backends and launch permissions**
  - AC-051: Each role can run on Claude Code, Codex, OpenCode or Antigravity CLI (`agy`), and the factory's rules, role files and step files are the same whichever runs it.
  - AC-052: Every launch runs project-scoped: the user-level skills and MCP servers of the CLI, its plugins on Claude Code and Codex, and connectors that act in the user's name, are not available to it, apart from those the configuration selects: the MCP servers the owner allows (such as a browser for web work) reach every launch on every CLI, while connectors, image generation, computer use, browser use on the user's desktop and the user's own browser stay unavailable. On Antigravity CLI, what AC-091 names loads as well, and whatever those hooks, skills, MCP servers and plugins give a launch (a browser included) is not kept out; the MCP servers the owner allows still reach its launches.
  - AC-053: When the owner selects OpenCode for a role, OpenCode's own permissions stop the same commands the guard hooks stop on the other CLIs (the guard's and the owner's denied ones), written in the form its installed version reads; the guide, not the dashboard, explains this difference.
  - AC-090: When the owner selects Antigravity CLI for a role, that role's launches stop the same commands and paths the guard stops on the other CLIs (the guard's own and the ones the owner denies), whether the factory runs in auto mode or in bypass (AC-058).
  - AC-091: When the owner selects Antigravity CLI for a role, whether in a role's settings or as the CLI every role starts on during setup (AC-065 in [Install and set up](install-and-set-up-prd.md#mvp-requirements)), the factory tells them, where they select it, what it cannot keep out of those launches: the user's own hooks, skills, MCP servers and plugins, and Antigravity CLI's built-in skills.
  - AC-058: Every launch runs in its CLI's auto mode by default. On Antigravity CLI, the factory launches it with the settings that request its auto mode, and how Antigravity CLI behaves from there is Antigravity CLI's responsibility, not the factory's; the owner can set the factory to bypass the CLI's permission checks at their own responsibility, and the dashboard warns what that removes.
  - AC-054: On Claude Code and Codex, an agent the factory launched is stopped by a hook when it tries to commit, push, merge, record an approval, reach the factory's protected files, or run a command the owner denied, such as one touching production (the factory commits and pushes itself); people's own sessions in the same repository are unaffected. Where a CLI does not run hooks in bypass mode, the warning shown when the owner selects bypass says so.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Guard hooks for OpenCode | out-of-scope | OpenCode runs no hooks; its own permissions deny the same commands instead, and the guide explains the difference (AC-053). |
| Keeping the owner's OpenCode plugins out of launches | out-of-scope | OpenCode has no switch for them, and moving its configuration directory would move git's and gh's as well; the plugins are ones the owner installed, and the guide says they load. |

## Non-Functional Requirements

### Security

- Production credentials are kept away from the factory's machine; hooks catch honest mistakes and are not the boundary against production (source: the design article).

## Technical Considerations

### Constraints

- By default agents run in each CLI's auto mode, within the permissions the organization already allows an agent; skipping a CLI's permission checks is the owner's explicit choice for every launch (AC-058).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [GH-120: Let the owner run roles on Antigravity CLI](https://github.com/shinpr/ovenspring/issues/120)
- [Choose the starting agent CLI during setup](install-and-set-up-prd.md#mvp-requirements)
