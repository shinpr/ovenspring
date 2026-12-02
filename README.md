# Oven Spring

Oven Spring is a software factory for your repository. Give it a product goal and the issues already in your tracker, and it proposes a sprint in Slack. Approve it or tell it what to change. Its coding agents then take each issue from requirements through review and merge.

Issues stay as their requesters wrote them. You don't write specs, split the work into tasks or assign it. When something needs a person, such as product behavior nothing in the repository decides or a prototype of a new screen, the question reaches you in Slack.

Only the work that depends on a decision waits for it. In the middle of this sprint, a prototype waits for the owner's approval while one issue is in review and another waits for CI:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/now-dark.png">
  <img src="assets/now-light.png" width="800" alt="The dashboard's Now screen: the product goal, a sprint with 2 of 7 issues ended, a prototype waiting for the owner's approval, two issues in progress, two waiting to start and two done">
</picture>

Oven Spring can merge the exact commit that passed your checks and approvals, or tell you in Slack when a pull request is ready for you to merge. Your CI, branch rules, review bots and reviewers apply to its pull requests as they do to anyone's. It is one executable that runs on your machine, with Linear or GitHub Issues and the agent CLI you already use: Claude Code, Codex, OpenCode or Antigravity.

## How a sprint runs

The lead, the agent that plans the work and talks to you, proposes a sprint from the goal and the open issues: one purpose, the issues it needs in dependency order, and the key results that will show whether the purpose was reached. You approve it in Slack, or reply and the lead revises it.

<img src="assets/slack-sprint-proposal.png" width="800" alt="A sprint proposal in Slack: the goal, the sprint's purpose, three measures of success and three issues in order, approved by the owner">

<details>
<summary>The proposal's thread gives the lead's reasons, down to the files it checked</summary>

<img src="assets/slack-sprint-proposal-thread.png" width="580" alt="The proposal's thread: why this purpose, with the code each issue traces to; why the measures hold however the issues are fixed; and the order of the issues">

</details>

Issues then run in parallel, each on its own branch and worktree. Small changes go straight to implementation. Larger ones get a design, and it is reviewed before any code is written. After implementation, separate code and security reviews run, and for each finding the agent that wrote the code records what it fixed or why it declined the change.

When every issue has ended, the sprint review reaches you in Slack. It judges each key result with its evidence and proposes changes to the working agreements every agent reads, and to the factory's knowledge of your codebase. You reply with what you think, or close the sprint. If the review changes the working agreements or the knowledge, closing the sprint opens a pull request with those changes. Once it merges, the agents read the revised versions in the next sprint, and its proposal follows.

## What you decide

The product goal is a few sentences on the dashboard, rewritten whenever priorities change. Every agent run receives it with the current sprint's purpose, and the lead plans each sprint from it.

Beyond the goal, these decisions reach you in Slack:

- the sprint the lead proposes, and its result at the end
- product behavior that nothing in the repository decides
- a design that adds an external connection or changes infrastructure, CI, the database schema, or a contract used outside the repository
- a prototype of a new screen
- the PRDs an issue writes or updates, when it contains several independently valuable outcomes or changes behavior existing PRDs state
- the merge of a change in a category you hold for yourself
- a recovery step that needs more than the agents are allowed to do

## When work merges

Agents don't decide when their own work merges. If you let Oven Spring merge, a gate does, and besides the approvals GitHub requires, it waits for yours in Slack on a change to the database schema, infrastructure, CI, external connections or contracts, or any other kind you name. A guard stops the agents' commands that push, merge, approve, or match the commands you deny. [Safeguards](docs/GUIDE.md#safeguards) in the guide has the details.

The gate trusts the base branch's required checks and adds none of its own. If they include no end-to-end tests, a regression that no other check covers can merge. [Before you start](docs/GUIDE.md#before-you-start) lists what to prepare.

## Requirements

- macOS or Linux, on arm64 or x86_64
- `git` 2.46 or later, and a repository hosted on GitHub
- Linear or GitHub Issues
- A Slack workspace where you can create an app
- Claude Code, Codex, OpenCode or Antigravity, installed and signed in on the same machine
- Whatever the repository needs to build, test and run
- Checks the base branch requires, end-to-end tests among them ([Before you start](docs/GUIDE.md#before-you-start))

## Install

```sh
curl -fsSL https://github.com/shinpr/ovenspring/releases/latest/download/install.sh | sh
```

The script verifies the download against the release's checksums and puts `ovenspring` in `~/.local/bin`. Run it again to update. Each repository picks up the new version after `ovenspring stop` and `ovenspring start`, with nothing to change in the repository. The dashboard's header tells you when a newer release is out, and when one you installed still waits for that restart. It checks GitHub for new releases once a day.

## Start

From inside the repository:

```sh
ovenspring start
```

The dashboard opens in your browser on its setup page. There you connect GitHub, your issues and Slack, choose the agent CLI, let the lead find how the product runs, and write the goal. The first sprint proposal then arrives in Slack. [Setting up](docs/GUIDE.md#setting-up) in the guide goes through each step, the Slack app included.

After setup you work through Slack and the dashboard. The terminal is only for `ovenspring start`, which also reopens the dashboard when the factory is already running, and `ovenspring stop`.

## Cost

Agent usage is billed by your CLIs' providers, as it is when you use them yourself. The dashboard shows what every run cost at API prices, from the tokens it used, with totals for each issue and sprint. The measure is the same on every CLI and whatever plan you pay on, so you can weigh what a sprint delivered against what it took. [Choosing agents for each role](docs/GUIDE.md#choosing-agents-for-each-role) covers where a cheaper model fits.

## What it adds to your repository

- `.ovenspring/config.toml`, written by setup and edited from the dashboard's Settings
- the working agreements and the factory's knowledge, in `.ovenspring/agreements/` and `.ovenspring/knowledge/` unless you choose other folders, which reach the base branch through the pull request each sprint review opens
- the design documents of the issues that needed them, merged with their code

Credentials, decisions, logs and the factory's state stay outside the repository.

## Why I built it

I wanted to hand the development process to agents. If people keep the design, they become the bottleneck. Agents that implement with no process around them leave code that gets harder to maintain with every change.

So Oven Spring runs the whole process, from requirements to merge, and fits into the way a team already works: its repository, its issues and its review rules. The product's direction stays with the people who own it.

## Documentation

- [Guide](docs/GUIDE.md): setup step by step, what reaches you in Slack, how merging works, safeguards, and configuration.
- The thinking behind the design: [Strict Boundaries, Free Path: How I Design a Software Factory](https://www.norsica.jp/blog/how-i-design-a-software-factory).

## License

MIT
