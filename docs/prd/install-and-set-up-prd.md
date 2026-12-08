# PRD: Install, set up, and update Oven Spring

## Overview

### One-line Summary

Install one executable, connect a repository to its tracker, choose whether the owner talks with the factory through Slack, in a channel or in a direct message with its Slack app, their coding agent session, or both, and update the factory by replacing the executable.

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
2. An owner who has no Slack app for the factory runs the binary in a repository, connects the tracker, and chooses their coding agent session as the only way they talk with the factory. Setup finishes without asking for any Slack credential, the factory starts without reporting Slack as missing, and the sprint proposal waits for them in the session's status line, where they read and approve it (source: GH-140).
3. An owner whose team splits issues into sub-issues chooses during setup how deep the factory follows that split. Setup saves that depth before the first sprint proposal, as the depth intake uses until the owner changes it, and the owner needs no step after setup for the first proposal to draw on the pieces of work at that depth rather than on each top-level issue as one piece. A later change in Settings takes effect as AC-089 in [Filter incoming issues](issue-intake-filter-prd.md#mvp-requirements) states (source: GH-133).
4. An owner who wants to talk with the factory in Slack, but not in a channel, chooses a direct message with the factory's Slack app at setup, with themselves as the one Slack owner. The Slack app they install asks for the permissions direct messages need and no channel permission. The sprint proposal arrives in that direct message, where they approve it, and from then on they do there everything an owner does in the channel (source: GH-146 and the owner's answer on it).

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Install and enable**
  - AC-001: Given a supported machine, when the owner installs Oven Spring, then one executable is all that is installed, and running it needs no other runtime than the agent CLIs, `git` and the tools the target repository itself needs.
  - AC-002: When the owner starts Oven Spring in a repository for the first time, then the dashboard opens on its setup; the repository gains only the factory's configuration and the files the owner chooses to commit. The factory's skills exist only in the worktrees the factory creates and never enter a commit.
  - AC-059: Once started, the owner works with the factory only through the dashboard and the ways they chose to talk with it (AC-098): Slack, Oven Spring's MCP server and status line in their own Claude Code or Codex session ([Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements)), or both; the terminal is used only to install, start and stop it.
  - AC-060: During setup, and whenever a prerequisite is missing (the GitHub or tracker connection, and the Slack connection when the owner chose Slack), the dashboard shows what is missing and how to fix it. Agent CLIs are set up by the owner, who uses them already; one that cannot run stops the factory with the CLI's own error, as any launch failure does (AC-034).
  - AC-065: During setup the owner chooses the agent CLI every role starts on; none is chosen beforehand.
  - AC-066: Setup settles how the product runs before the factory starts: the lead finds the commands in the repository and the factory starts the product once with them; the owner keeps them, changes them (checked the same way), or records that there is nothing to run. With nothing to run, agents check with tests only and a merge request offers no preview.

- [ ] **Choose how the owner talks with the factory** (source: GH-140 and the owner's answer on it)
  - AC-098: At setup the owner chooses how they talk with the factory: through Slack, through their coding agent session, or through both. Settings shows the same choice, with Slack and the session presented as equal ways to talk with the factory, and the owner changes it there. Setup and Settings accept a choice only when at least one of the two is chosen. Setup asks for the Slack credentials, the channel or direct message (AC-105) and owners only when Slack is chosen.
  - AC-099: With only the coding agent session chosen, the factory starts and runs without Slack: it does not report Slack as a missing prerequisite or show the factory on hold for it, and every request that waits on the owner reaches the session ([Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements), AC-029). This owner can tell in the session when an error is going on while error notices are on, learns there that the factory paused itself and why, and pauses and resumes the factory there (AC-102 to AC-104 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements); source: GH-142). Talking with the lead about any subject and reminders in a request's thread stay in Slack, so this owner goes without them (see Future / Out of Scope). In every choice the events page lists every error (AC-076 and AC-077 in [Events and error notices](events-and-error-notices-prd.md#mvp-requirements)).
  - AC-100: Settings shows the people the factory answers for each way the owner chose, not as Slack members only: in Slack, the Slack users who are owners (AC-012), exactly one while a direct message is chosen (AC-106); in the coding agent session, no named person: while the session is chosen, whoever responds through Oven Spring's MCP server for this repository is taken as the owner, because the server cannot tell who responds, and an approval given there is recorded only as given through MCP (AC-032 and AC-097 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements)).

- [ ] **Talk in a Slack channel or in a direct message with the Slack app** (source: GH-146 and the owner's answer on it)
  - AC-105: When the owner chose Slack (AC-098), at setup they choose where in Slack the factory talks with them: in one channel, or in a direct message between them and the factory's Slack app. Settings shows the same choice, and the owner changes it there. With a direct message chosen, setup and Settings ask for no channel. In the direct message the owner does everything they do in the channel (AC-108 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements)).
  - AC-106: While a direct message is chosen, the factory talks with exactly one Slack owner: setup and Settings accept the choice only with exactly one Slack user as owner, and that person is the one the factory talks with in the direct message, responds to, and counts approvals from in Slack (AC-012) (source: the owner's answer on GH-146, "(a) One owner.").
  - AC-107: The Slack app the owner installs asks for permissions by where they chose to talk: with a channel chosen, exactly the permissions it asks for in Oven Spring 0.7.2, plus the permission to read files the owner posts (`files:read`); with a direct message chosen, every permission direct messages need, and only those, so no channel permission. With either choice, the permission to read files is what lets an image the owner attaches to a Slack reply reach the agents doing the work (AC-110 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements)) (source: GH-146 Preferences; GH-163 and the owner's answer on it, "Yes, the channel app may also ask for files:read."). An owner whose Slack app was installed without that permission updates the app from the new manifest and reinstalls it before the factory can read their images; until then the factory goes on talking with them, and an image it cannot read is handled as AC-110 describes (source: GH-163).

- [ ] **Tracker, Slack, and credentials**
  - AC-012: The owner can set the tracker (Linear or GitHub Issues) and its credentials, and, when they chose Slack (AC-098), the Slack credentials, the channel or direct message the factory talks in (AC-105), and the Slack users who are owners: in Slack the factory responds only to them and counts only their approvals. Approvals through MCP count as AC-032 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements) describes (source: the owner's answer on GH-108).
  - AC-101: During setup, along with the tracker, the owner chooses the sub-issue depth (a whole number, 1 or more) that decides which issues of a tree of an issue and its sub-issues the factory takes in (AC-088 and AC-089 in [Filter incoming issues](issue-intake-filter-prd.md#mvp-requirements)). Setup offers 1, so an owner who leaves it gets each top-level issue as one piece of work, and refuses a value that is not a whole number of 1 or more. Setup saves the chosen depth before the first sprint proposal, as the depth intake uses until the owner changes it. When the first proposal starts follows AC-015 in [Set the product goal and start a sprint](sprint-management-prd.md#mvp-requirements), and Settings shows the depth for the owner to change later, a change taking effect as AC-089 states (source: GH-133).
  - AC-013: Credentials are stored outside the repository, and settings stored in the repository contain no credential.

- [ ] **Update the executable**
  - AC-004: The owner updates Oven Spring by replacing the executable; from the next start, every repository runs on the new version's rules, role files, step files and skills, with nothing to change in the repositories.
  - AC-071: The dashboard shows which version of Oven Spring the repository runs. When a newer release is out, or a newer executable is installed and waits for a restart, it says so and how to move to it: the install command and the restart, or the restart alone.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Jira and other trackers | future | Linear is required and GitHub Issues is enough as the second; Jira fits poorly. |
| Windows as a host | out-of-scope | The guard hooks, worktree processes and agent CLIs are targeted at macOS and Linux first. |
| Bringing what only Slack offers to an owner who uses only the coding agent session: talking with the lead about any subject and reminders in a request's thread | out-of-scope | "The scope is making it configurable. Filling the gaps with Slack is not in scope for this issue." (owner's answer on GH-140) |

## Success Criteria

### Qualitative Metrics

1. The owner can set up and use Oven Spring with only their coding agent session, with Slack, or with both, and Settings presents these as equal choices (source: GH-140).
2. An owner whose team splits issues into sub-issues sets the sub-issue depth during setup, before the first sprint proposal, with no step after setup needed to set it (source: GH-133).
3. An owner who chose a direct message with the factory's Slack app talks with the factory there without any Slack channel, and the app they install asks only for the permissions direct messages need; an owner who keeps a channel installs an app that asks for the same permissions as in Oven Spring 0.7.2 plus the permission to read files, so that with either choice an image the owner attaches to a reply in Slack can reach the agents (source: GH-146; GH-163).

## Technical Considerations

### Constraints

- The coding agent session works only in Claude Code and Codex (AC-093 in [Decide and talk with the factory](owner-decisions-in-slack-prd.md#mvp-requirements)); an owner whose own CLI is another one talks with the factory through Slack.

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Decide and talk with the factory in Slack, in a channel or a direct message](owner-decisions-in-slack-prd.md#mvp-requirements)
- [Filter incoming issues](issue-intake-filter-prd.md#mvp-requirements)
- [Choose how agents run](agent-configuration-prd.md#mvp-requirements)
- [Set the product goal and start a sprint](sprint-management-prd.md#mvp-requirements)
- [Configure the base branch and who merges](merge-gate-prd.md#mvp-requirements)
- [Recover when an agent CLI cannot run](factory-recovery-prd.md#mvp-requirements)
