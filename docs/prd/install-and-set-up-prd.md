# PRD: Install, set up, and update Oven Spring

## Overview

### One-line Summary

Install one executable, connect a repository to its tracker and Slack, and update the factory by replacing the executable.

### Background

The owner can delegate a sprint of issues without building or maintaining the factory.

## User Stories

### User Stories

```
As an owner
I want to install one binary and enable the factory in a repository
So that I can delegate a sprint of issues without building or maintaining the factory myself
```

### Use Cases

1. The owner installs the binary, runs it in a repository, connects the tracker and Slack, and starts the factory. The lead proposes a sprint in Slack; the owner approves it; issues run in parallel and merge as they pass.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Install and enable**
  - AC-001: Given a supported machine, when the owner installs Oven Spring, then one executable is all that is installed, and running it needs no other runtime than the agent CLIs, `git` and the tools the target repository itself needs.
  - AC-002: When the owner starts Oven Spring in a repository for the first time, then the dashboard opens on its setup; the repository gains only the factory's configuration and the files the owner chooses to commit. The factory's skills exist only in the worktrees the factory creates and never enter a commit.
  - AC-059: Once started, the owner works with the factory only through Slack and the dashboard, and, once they turn it on, through Oven Spring's MCP server and status line in their own Claude Code or Codex session (AC-092 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements)); the terminal is used only to install, start and stop it.
  - AC-060: During setup, and whenever a prerequisite is missing (the GitHub, tracker or Slack connection), the dashboard shows what is missing and how to fix it. Agent CLIs are set up by the owner, who uses them already; one that cannot run stops the factory with the CLI's own error, as any launch failure does (AC-034).
  - AC-065: During setup the owner chooses the agent CLI every role starts on; none is chosen beforehand.
  - AC-066: Setup settles how the product runs before the factory starts: the lead finds the commands in the repository and the factory starts the product once with them; the owner keeps them, changes them (checked the same way), or records that there is nothing to run. With nothing to run, agents check with tests only and a merge request offers no preview.

- [ ] **Tracker, Slack, and credentials**
  - AC-012: The owner can set the tracker (Linear or GitHub Issues) and its credentials, the Slack credentials and channel, and the Slack users who are owners: in Slack the factory responds only to them and counts only their approvals. Approvals through MCP count as AC-032 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements) describes (source: the owner's answer on GH-108).
  - AC-013: Credentials are stored outside the repository, and settings stored in the repository contain no credential.

- [ ] **Update the executable**
  - AC-004: The owner updates Oven Spring by replacing the executable; from the next start, every repository runs on the new version's rules, role files, step files and skills, with nothing to change in the repositories.
  - AC-071: The dashboard shows which version of Oven Spring the repository runs. When a newer release is out, or a newer executable is installed and waits for a restart, it says so and how to move to it: the install command and the restart, or the restart alone.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Jira and other trackers | future | Linear is required and GitHub Issues is enough as the second; Jira fits poorly. |
| Windows as a host | out-of-scope | The guard hooks, worktree processes and agent CLIs are targeted at macOS and Linux first. |

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Choose how agents run](agent-configuration-prd.md#mvp-requirements)
- [Set the product goal and start a sprint](sprint-management-prd.md#mvp-requirements)
- [Configure the base branch and who merges](merge-gate-prd.md#mvp-requirements)
- [Recover when an agent CLI cannot run](factory-recovery-prd.md#mvp-requirements)
