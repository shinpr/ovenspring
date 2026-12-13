# Oven Spring

Oven Spring is a software factory that runs on your machine. Connect GitHub Issues or Linear and set a product goal. Oven Spring proposes a sprint by picking open issues that together deliver one result toward that goal. Once you approve it, coding agents take those issues from requirements through review, CI and merge.

Keep writing issues the way you do today. You don't have to turn them into specs, split them into tasks or assign them. When the agents need a product decision, they ask you in Slack, in your own Claude Code or Codex session, or both.

Only the work that depends on your answer waits. Here the factory asks whether overdue invoice reminders should go to the billing contact or the account owner. Two more issues depend on that decision. Meanwhile, one agent is adding a tax breakdown to invoices and another is reviewing the default rate for new customers.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/now-dark.png">
  <img src="assets/now-light.png" width="800" alt="Now shows six billing issues. GH-204 needs an answer in Slack, GH-206 and GH-207 depend on it, and GH-208 is on review round three after two corrections.">
</picture>

When you come back after a few hours, open **Now** to see what happened. The last issue has spent over two hours in review. The current run is only six minutes old, but this is the third round. Open the issue to see what the reviewer found each time. From a run you can read the session, see which model did the work and [change the settings for that role](docs/GUIDE.md#the-dashboard).

## How a sprint runs

One agent, the lead, plans the sprint around your goal and talks to you. Each proposal explains what the sprint should accomplish, which issues belong together and how you'll judge the result. Here's one in Slack. You can approve it or reply with what you'd change.

<img src="assets/slack-sprint-proposal.png" width="800" alt="A sprint proposal in Slack: the goal, the sprint's purpose, three measures of success and three issues in order, approved by the owner">

<details>
<summary>The proposal's thread gives the lead's reasons, down to the files it checked</summary>

<img src="assets/slack-sprint-proposal-thread.png" width="580" alt="The proposal's thread: why this purpose, with the code each issue traces to; why the measures hold however the issues are fixed; and the order of the issues">

</details>

Issues then run in parallel, each on its own branch and worktree. Small changes go straight to implementation. Larger ones get a design, and it is reviewed before any code is written. After implementation, separate code and security reviews run, and for each finding the agent that wrote the code records what it fixed or why it declined the change.

When every issue has ended, the lead reviews each key result against the evidence and tells you what merged, what was held and what was dropped. You can ask for changes or close the sprint. If the lead proposes [working agreements or knowledge](docs/GUIDE.md#working-agreements-and-knowledge), you review those too. You can keep them in the repository or just on this machine.

## What you decide

Every agent gets your product goal and the current sprint's purpose. When priorities change, rewrite the goal at the top of the dashboard. The lead uses it for the next proposal. The sprint in progress keeps its purpose.

You can try a proposed screen on the dashboard before approving it. The lead asks you to approve new or revised product requirements documents. It also brings you designs that affect infrastructure, CI, the database schema, external connections or external contracts. You decide whether to allow a recovery step outside the agents' permissions. The guide lists [each request and how to answer](docs/GUIDE.md#what-reaches-you).

## When work merges

You choose who merges. If you want to merge on GitHub yourself, Oven Spring tells you when the pull request is ready. If you let the factory merge, it waits for your checks, branch rules and required approvals on the exact commit it will merge.

You can reserve particular changes for yourself. Under **Settings › Merge and review**, describe them in your own words, for example, “changes to how we calculate refunds.” The factory asks for your approval before merging a change of that kind. See [what the gate checks](docs/GUIDE.md#when-the-factory-merges) and [which commands the guard blocks](docs/GUIDE.md#the-guard).

The gate adds no checks of its own. Make end-to-end tests a required check on your base branch so they run before a change can merge. [Before you start](docs/GUIDE.md#before-you-start) lists what to prepare.

## Requirements

- macOS or Linux, on arm64 or x86_64
- `git` 2.46 or later, and a GitHub repository with an HTTPS `origin`
- Linear or GitHub Issues
- For decisions, a Slack workspace where you can create an app, a Claude Code or Codex session with [Oven Spring's MCP server](docs/GUIDE.md#answering-from-your-coding-agent-session), or both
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

The dashboard opens in your browser. Connect GitHub and your tracker, choose where to answer questions and select the CLI the agents will use. The lead finds how to run your product, or you can say there's nothing to run. Set the goal and you'll get your first sprint proposal. The [setup guide](docs/GUIDE.md#setting-up) covers each step.

Run `ovenspring start` again to reopen the dashboard. Use `ovenspring stop` to stop the factory for this repository.

## Cost

You pay for agent usage under your existing CLI plans. The dashboard estimates cost at API prices from reported token usage so you can compare runs, issues and sprints across providers. It flags costs still pending or unreported. See [Choosing agents for each role](docs/GUIDE.md#choosing-agents-for-each-role).

## What it adds to your repository

Setup writes `.ovenspring/config.toml`. You can edit it from Settings. When an issue needs a design, the document merges with its code.

Working agreements and knowledge go in `.ovenspring/agreements/` and `.ovenspring/knowledge/` by default. You can change the folders or choose **Only on this machine** in Settings.

Credentials, decision records, logs and the factory's state stay outside the repository.

## Why I built it

I wanted to hand the development process to agents. If people keep the design, they become the bottleneck. Agents that implement with no process around them leave code that gets harder to maintain with every change.

So Oven Spring runs the whole process, from requirements to merge, and fits into the way a team already works: its repository, its issues and its review rules. The product's direction stays with the people who own it.

## Documentation

- [Guide](docs/GUIDE.md): setup step by step, what reaches you in Slack, how merging works, safeguards, and configuration.
- The thinking behind the design: [Strict Boundaries, Free Path: How I Design a Software Factory](https://www.norsica.jp/blog/how-i-design-a-software-factory).

## License

MIT
