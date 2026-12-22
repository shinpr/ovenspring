# Oven Spring guide

As the owner, you set the product goal and decide which work to hand over. The factory brings you decisions in Slack, in your Claude Code or Codex session, or both. If you use a Slack channel, you can add other owners in **Settings › Communication**. Any one of you can answer.

[Install Oven Spring](../README.md#install) if you haven't already. If it's running and you want to catch up, go to [the dashboard](#the-dashboard).

## Before you start

If you let the factory merge, a pull request can reach your base branch without anyone reading the diff. Check what your repository requires before you hand over that decision.

**End-to-end tests among the required checks.** The merge gate waits for the checks the base branch requires and adds none of its own. Without end-to-end tests, the gate cannot catch a regression that none of the other checks cover, such as a change that breaks how a page, its API and the database work together. If the base branch requires no checks at all, the gate has nothing to wait for. Set up CI with end-to-end tests as a required check before the first sprint.

**Production credentials kept off the machine.** The [guard](#the-guard) stops honest mistakes, such as an agent running a deploy command you denied. It cannot stop an agent that finds another way to reach production, so keep production credentials where the factory's machine can't use them.

**Write down what the product must keep true.** Agents weigh every change, test and review finding by the harm a failure would do to the people who use the product, in the order the repository's agent instructions file (`AGENTS.md` or `CLAUDE.md`) gives. Without one, they weigh by direct harm to users. A short section is enough:

```markdown
## What This Product Must Keep True

Weigh every change, test, and review by the harm a failure does to the people who
use it, in this order:

1. Exposure: nobody sees what they must not, nobody acts as someone else, and
   nothing that authenticates appears in logs or responses.
2. Stored data: what people saved is not lost, or overwritten by anyone but its
   owner.
3. What others rely on: links, APIs and integrations already in use keep working.
4. Daily use and appearance.
```

**Keep your existing gates.** Branch rules, required approvals, review bots and command-blocking hooks all apply to the factory's pull requests. The factory waits for required approvals and [checks for review bots](#how-an-issue-travels). It weighs review comments on GitHub the same way it weighs its own findings.

The factory runs on your machine, one background process per repository, and works while that machine is awake. After a reboot, run `ovenspring start` again in the repository and the work picks up where it stopped.

## Setting up

Run `ovenspring start` in the repository. The dashboard opens on setup, which has three steps: Connect, Run the product, and Set the goal. Closing the page loses nothing you saved, and the next `ovenspring start` opens the first step not yet done.

On a remote machine, `ovenspring start` prints the dashboard's address instead of opening it. The dashboard listens on `127.0.0.1` only, so reach it through an SSH tunnel.

### Connect

Connect has four blocks: GitHub, Issues, How you talk with the factory, and Agents. GitHub, Issues and Slack, while you choose it, are checked against the real service as you fill them in, and a ✗ shows what the service answered. After fixing something outside the page, such as inviting the Slack app to a channel, press **Check again**.

**GitHub.** The base branch (where issue branches start and merge), who merges (the factory, or you), and a token. Leave the token empty to use the token from your `gh` login (`gh auth login`).

- The repository's `origin` must be a GitHub HTTPS address, `https://github.com/owner/name`, with no password in it. The factory's Git commands fetch and push with the token over HTTPS only, never with your credential helper or SSH key. With an SSH address (`git@github.com:owner/name`) or a password in the URL, Connect and Settings › GitHub and issue tracker refuse to save and say which it is (a password shown as `***`), keeping the connection saved before. If `origin` changes to such an address while the factory runs, each of its Git commands is refused and the work stops with an exception naming the URL. To fix it, set `origin` to the repository's HTTPS address, press **Check GitHub again** in Settings › GitHub and issue tracker, then run `ovenspring stop` and `ovenspring start` so the factory connects to that address.
- A classic token needs the `repo` and `workflow` scopes. Without `workflow`, the factory can't push an issue that changes `.github/workflows`.
- A fine-grained token needs, on this repository: **Contents**, **Pull requests** and **Issues** with read and write, **Checks** and **Commit statuses** with read, and **Workflows** with read and write. **Administration** with read is optional: with it the factory also reads classic branch protection, and without it GitHub's own merge check still holds back a pull request the protection blocks. Rerunning a diagnosed GitHub Actions job requires **Actions** with read and write.
- The token's account opens the pull requests, pushes the branches, and is the author and committer of the factory's commits, with its GitHub noreply email address. If your branch rules require an approval from someone other than the author, use a token of an account that doesn't approve, such as a machine account. Otherwise nobody can give the approval the rule needs.

**Issues.** GitHub Issues (the repository's own) or Linear (a team key and an API key).

- A Linear API key needs read and write access to the team: the factory moves issues between states, assigns them and comments on them.
- With Linear, the factory reads the team's issues in unstarted and started states, such as Todo and In Progress. Issues in Backlog or Triage are not read, so move an issue to Todo when it is ready for the factory.
- The factory takes an open issue only while nobody is assigned to it, or only the factory's own account is: the token's account on GitHub Issues, the API key's user on Linear. An issue assigned to anyone else, even alongside the factory's account, is left to that person. No agent reads it and no sprint includes it until their assignment is removed. On Linear this applies in started states too, so an unassigned issue in In Progress, a reopened one included, can be taken. The lead takes into a sprint only the issues the sprint's purpose needs.
- When your team splits an issue into sub-issues, the factory takes each piece of that work once, as the team split it, counting an issue with no parent as level 1 and each sub-issue one level below its parent. The **Sub-issue depth** setting says how far down it goes, and it is 1 until you choose another, so each top issue is taken as one piece of work and its sub-issues are left alone. With a larger depth, the factory takes the issues that have no sub-issues, open or closed, down to that level, and an issue at that level even when the team split it further. Whatever the depth, nothing below a closed issue, a Linear issue in Backlog or Triage, or an issue in another repository or Linear team is taken. The issues above the ones it takes are left alone: the factory never closes or changes them. You choose it during setup, in Connect's Issues block, so the first sprint proposal already follows it, and change it later in Settings, under GitHub and issue tracker. It is stored as `[tracker] depth` in `.ovenspring/config.toml`, and a changed depth, like a change to the tree in the tracker, applies from the factory's next read of the tracker, without a restart. An issue the lead has already put in a sprint proposal stays in it.
- When the factory starts an issue on GitHub, it adds its account to the assignees and removes no one. On Linear, it moves the issue to the team's first started state, such as In Progress, and checks the assignee again: an unassigned issue is assigned to the API key's user, and anyone already assigned stays. Linear allows one assignee, so a person who takes the issue in the moment between that check and the update can be replaced. Otherwise, if a person assigns themselves to an issue the lead has already put in a sprint proposal, or one the factory has started, the factory keeps working on it and their assignment stays.
- Dependencies come from the tracker: Linear's "blocked by" relations, and GitHub's blocked-by relationships between issues. An issue waits until the issues it depends on have merged.

**How you talk with the factory.** Choose Slack, your coding agent session, or both. Your decisions reach you in each, and you can answer in either. You can change the choice later in Settings, under Communication.

- **Slack**: where in Slack the factory talks with you, the app, its two tokens, the channel (in a channel only) and your member ID below are asked for only while Slack is chosen.
- **Your coding agent session**: register Oven Spring's MCP server and status line in your CLI, as [Answering from your coding agent session](#answering-from-your-coding-agent-session) shows. An approval given there counts as yours.

If you chose only your coding agent session, skip to [Agents](#agents). Slack uses Socket Mode, so you don't need a public address.

#### Slack in a channel or a direct message

First choose where in Slack the factory talks with you:

- **In a channel**: others in the channel can read along. You can let several Slack members answer, in Settings under Communication.
- **In a direct message with the app**: only you and the app see it. The factory talks with exactly one Slack member there, and no channel is asked for. Everything works as in a channel: decisions with their buttons, reminders, attached documents, error notices and Preview.

Each place has its own app manifest, and the setup page's **copy the manifest** copies the one for the place you chose. The app asks Slack only for what that place needs:

- **A channel's manifest** asks for reading and posting in channels: `app_mentions:read`, `channels:history`, `groups:history`, `chat:write`, `files:read`, `files:write`, `reactions:write` and `users:read`, with the `app_mention`, `message.channels` and `message.groups` events.
- **A direct message's manifest** asks for no channel permission: `chat:write` (posting), `files:read` (reading images you attach), `files:write` (attaching documents), `im:history` (reading the direct message), `im:write` (opening it), `reactions:write` (the ✅ on a cleared error) and `users:read` (your name and the app's), with the `message.im` event and the app's Messages tab writable.

To create the app:

1. Copy the manifest from the setup page and create a Slack app from it (Create New App, From an app manifest).
2. Install the app to the workspace, and copy the bot token (`xoxb-`) from OAuth & Permissions.
3. Under Basic Information, generate an app-level token (`xapp-`) with the `connections:write` scope.
4. In a channel only: copy the ID of the channel the factory should use (in the channel's details), and invite the app there with `/invite @Oven Spring`. A private channel works too.
5. Copy your member ID from your Slack profile.

The check then tells you what it found:

- "The app is not in channel …" means the invitation in step 4 is missing.
- "The app cannot message you directly. …" means the app was not created or updated from the direct message's manifest, or cannot open a direct message with that member. Paste the direct message's manifest into the app and install it again.
- "This token still has the app's channel permissions. …" means the bot token was issued while the app had the channel's manifest. Slack keeps the permissions it gave an app until the app is removed from the workspace, so remove it, install it again, and enter the new bot token.

**Moving between them.** Change the place in Settings, under Communication. The app's permissions follow its manifest, so update the app first, as the form says:

1. Copy the manifest for the new place from the form.
2. In your Slack app's settings at [api.slack.com/apps](https://api.slack.com/apps), open App Manifest, paste it over the old one and save.
3. Remove the app from your workspace: in Slack, open Tools & settings → Manage apps, choose the app and remove it. Reinstalling alone only adds permissions; removing it drops the ones it no longer needs.
4. Install it again from your app's settings (Install App), and copy the new bot token.
5. Enter the new bot token there and press **Check and save**. The app-level token stays the same.

The form checks the new place before saving, and keeps your entries when the check refuses. Once saved, every decision and ready-to-merge message still waiting for you is posted again in the new place, with its buttons, and you answer it there. Nothing more is posted in the former place; what is already there stays. A conversation with the lead started there is not moved: start it again in the new place. Changing the one member of a direct message moves what waits to the direct message with that member the same way.

#### Agents

Choose Claude Code, Codex, OpenCode or Antigravity. Every role starts on that CLI, and you can give each role a different one later in Settings. The CLI runs as it is set up on this machine, so install it and sign in before you continue. Setup doesn't test it: a run that fails pauses the factory and shows the CLI's error.

### Run the product

If the repository is a library or a command-line tool, or the product can't run on this machine (it needs credentials for a shared staging service, for example), choose **There is nothing to run**. Agents then check their work with tests only, and merge requests offer no preview.

Otherwise each issue gets a separate copy of the product in its worktree. Agents check their work against it, and you open it with **Preview** before approving a held merge. In this step the lead reads the repository (its README, package manifests, compose files, CI workflows) and proposes three commands and the [number of ports](#ports-per-issue) each issue needs, and the factory starts the product once with them to make sure they work. This takes a few minutes, and closing the page doesn't stop it.

| Command | What it does |
|---|---|
| Setup | Prepares a fresh worktree, for example by installing dependencies |
| Start | Starts the product, listening on the port in `$PORT` |
| Ready | A URL that responds once the product is ready, such as `http://localhost:$PORT/health` |

Each issue gets its own ports and data folder (`OVENSPRING_DATA_DIR`), so several issues can run their copies side by side. A product that keeps its local database or files in a fixed place will collide with itself. Point that place at `OVENSPRING_DATA_DIR`.

#### Ports per issue

Whether the product runs or there is nothing to run, each issue gets its own ports, so tests of several issues can start servers at the same time without meeting each other's. **Ports per issue** is how many each one gets. Count every port that the product and its tests listen on at the same time. The lead suggests a number when the repository shows it; otherwise it is 1, which is all a product with a single `PORT` needs.

Setup, Start and the agents' test commands all receive the issue's ports:

| Variable | Holds |
|---|---|
| `PORT` | The first port. The product listens here, and Ready and Preview use it |
| `OVENSPRING_PORTS` | All of the issue's ports, separated by commas, such as `20001,20004,20007` |

The factory reserves the ports; your scripts and tests decide which server uses which. Split the list and give each server that runs at the same time its own position. With three ports, a product, an API stub and a mail stub that run together can be started like this:

```sh
IFS=, read -r web api mail <<EOF
$OVENSPRING_PORTS
EOF
pnpm dev --port "$web"                      # the product: Start, where $web is $PORT
node test/api-stub.js --port "$api" &       # started by the tests
node test/mail-stub.js --port "$mail" &     # started by the tests
```

In JavaScript, `process.env.OVENSPRING_PORTS.split(',').map(Number)` gives the same list. When there is nothing to run, the tests can use every position, the first included.

An issue keeps the ports it got when it started until it ends, also when the product restarts. You can change the number later in **Settings › Product and previews**; it applies to issues that start after you save it. The factory keeps its own issues apart. It can't stop another program on this machine from taking one of the ports.

If the check fails, the page shows which command failed and its last output. Edit the commands and try again. You can change them later in **Settings › Product and previews**.

If the lead's agent fails here, the factory pauses and the page shows the CLI's error. Fix the cause (usually signing in to the CLI), then resume: mention the bot in Slack with `!resume`, or send `!resume` in your direct message with it ([commands](#talking-to-the-lead)), or call `resume` from [your coding agent session](#answering-from-your-coding-agent-session), in the ways you chose. The lead then reads the repository again.

### Set the goal

Write where the product is heading, in a few sentences. The lead plans every sprint from it, so describe the state you want the product or its users to reach. A list of tasks gives the lead nothing to choose by. For example: "Shop owners can run a sale without asking us: they set the discount, the dates and the products themselves, and customers see the right price everywhere."

**Start** saves the goal and opens Now. The lead then proposes the first sprint, and the proposal reaches you in each way you chose. Work starts when you approve it. You can rewrite the goal any time from the band at the top of every dashboard screen. The next proposal uses the new text, and the running sprint carries on.

### Before you approve the first sprint

Check **Settings › Merge and review** against the way your team works. If you already use review bots, enter their GitHub accounts under **Review bots**. Under **Changes a person reviews**, describe changes you want to see before they merge. You can let the factory merge routine changes and [keep approval of the rest](#when-the-factory-merges).

If you want to start with one issue at a time, set **Issues at once** to 1 under **Pace and limits**. You can raise it later. Each issue runs in its own worktree, but the agents share your provider's usage limits.

## A sprint from your side

1. The lead proposes a sprint, and the proposal reaches you in each way you chose: the goal it serves, one purpose, the issues it needs in dependency order, and the key results that will show whether the purpose was reached. Approve it, or reply and the lead revises it. When no open issue fits, Now shows that the factory waits for an issue, and with Slack chosen the lead tells you there what is missing. The lead proposes again once an issue appears.
2. Issues run in parallel, up to three at once by default. While they run, your decisions reach you in each way you chose, and only the work that depends on a decision waits for it.
3. Each issue ends in one of four ways:
   - **Merged.**
   - **Closed, already done.** The code already did what the issue asks, and the lead closed it with the evidence.
   - **Dropped.** The lead judged the issue can't go on, from an [exception](#when-something-goes-wrong). It posts the reason on the tracker and marks the issue canceled.
   - **Held for the review.** You pressed **Hold** on its merge request. The pull request stays open, and a later sprint can take the issue up, which puts it back at the merge gate and asks for your approval again.
4. When every issue has ended, the lead tells you which key results were met and gives the evidence. The review lists what merged, what was held or dropped and any proposed changes to working agreements and knowledge. Reply with what you think or choose **Close sprint**.

A reply about how the factory works revises the review. A reply about what to build next reaches the next proposal.

**Close sprint** ends this sprint. You approve the next proposal separately. If the review changes the working agreements or knowledge, closing the sprint approves those changes too.

### Working agreements and knowledge

In **Settings › Agreements and knowledge**, choose where the factory keeps both.

- **In the repository (default)**. Closing the sprint opens a pull request only if the review changes a file. With `merge.by = "factory"`, the factory merges it once the gate clears. With `merge.by = "owner"`, you get a link to merge it on GitHub. The next proposal follows the merge. The folders must be tracked by Git. To keep `.ovenspring/` out of Git, choose tracked folders elsewhere in the repository and ignore `.ovenspring/`.
- **Only on this machine**. Closing the sprint applies the changes locally without a pull request. The factory can propose the next sprint immediately.

Switching locations leaves existing files in place. The factory reads from the new location on its next run.

**Working agreements** tell agents how to work in this repository. Every run reads the shared file and the file for its role. For example, the executor might need to run checks in a particular order.

```markdown
<!-- .ovenspring/agreements/executor.md -->
- Run `pnpm typecheck` before the test suite: in this repository a type error
  surfaces as unrelated test failures first.
```

**Knowledge** records facts that affect a decision and are missing from the code, tests and documents. Agents read the relevant notes before making that decision. A shop's search index might run on a schedule managed outside the repository.

```markdown
<!-- .ovenspring/knowledge/search-index.md -->
# Search sees product edits only after the nightly rebuild

The hosting service rebuilds the production index at 02:00 UTC. A product
edited after that keeps its old listing until the next rebuild.

Confirmed by the owner during the catalog sprint.
```

At sprint review, the lead checks whether each entry still helps. If a fix in the repository would cost less than repeating a workaround, the lead recommends the fix and keeps only what agents would still need to know afterward.

### What reaches you

The table names each message as Slack shows it, with its buttons. A decision that waits on you, and a pull request ready for you to merge, reach you in each way you chose: [your coding agent session](#answering-from-your-coding-agent-session) lists them and takes the same answers. Paused messages come in Slack, and the status line in your coding agent session shows the pause and its cause. Preparation and Reminder messages come only in Slack.

| Message | When | How you answer |
|---|---|---|
| Sprint proposal | No sprint is running | **Approve**, or reply |
| Question | A decision only you can make, such as product behavior that nothing in the repository decides, or work that has reached the [Escalation](#when-something-goes-wrong) number you set | Reply in the thread, or **Cancel issue** |
| PRD approval | An issue contains several independently valuable outcomes, or changes behavior existing PRDs state; every PRD it writes or updates is attached | **Approve**, or reply |
| Prototype approval | The lead has a screen for you to try. Open the prototype on the dashboard and check the actions you use | **Approve**, or reply |
| Design approval | A design adds an external connection or changes infrastructure, CI, the schema or an external contract; the design is attached | **Approve**, or reply |
| Merge request | A pull request touches a held category or a change a person reviews | **Preview**, **Approve merge**, **Hold**, or reply to talk it over |
| Ready to merge | You merge (`merge.by = "owner"`) and a pull request is ready | **Preview**, then merge on GitHub, or reply to talk it over |
| Recovery | The way forward needs a command the agents may not run | **Approve**, **Resolved**, **Cancel issue**, or reply |
| Stopped | An issue or the sprint stopped, and the lead could not be started to find the way forward | **Resolved** once it is fixed, or **Cancel issue** |
| Paused | The factory paused itself | `!resume`, or `resume` in your coding agent session |
| Preparation | A design step found something you should know or prepare, and the work goes on | Nothing, or reply to ask or correct |
| Sprint review | Every issue of the sprint has ended | **Close sprint**, or reply |
| Reminder | Once an hour for items that have waited at least an hour | Follow its links |

**Preview** starts the issue's copy of the product and replies with its local address, so you can check the behavior without reading the diff. **Approve merge** approves that exact commit; if the branch changes afterwards, the factory asks again. **Hold** keeps the pull request unmerged until the sprint review.

A recovery shows the procedure exactly as it will run, what it changes, and whether it can be undone. **Approve** runs that procedure and nothing else. If you fixed the problem yourself, press **Resolved** instead. A reply asks the lead for another way.

### Talking to the lead

In Slack, mention the bot in the channel to talk with the lead. It answers in the thread. You can also reply without a mention under any of its messages except pause and error notices. A reply to something still waiting on you is your answer to it, except under a merge request or a ready-to-merge message, where you talk it over with the lead.

The lead takes your messages in order, one at a time. When one corrects work under way, the running step starts over with your words, or the issue goes back to an earlier step. While the lead decides, the issue you are talking about doesn't move on or merge, so nothing builds on what you are correcting. The factory then says in the thread what it did, or why it couldn't. You still approve and merge as each message says, with its buttons or on GitHub.

The lead is the only agent that speaks to you. Commands work the same way, as a mention followed by the command, and the answer comes in the thread:

- `@Oven Spring !pause [reason]`: agents already at work finish their step, and nothing new starts.
- `@Oven Spring !resume`: work starts again.
- `@Oven Spring !dashboard`: the dashboard's address.

Use the bot's name as your workspace shows it: the name on the factory's messages in the channel.

In a direct message with the app, every message is to the app, so it needs no mention: send `!pause [reason]`, `!resume` or `!dashboard` as they are (a mention before them works too), and a message that is not a command starts a conversation with the lead. Replies in a thread there work as they do in a channel.

### Answering from your coding agent session

With your coding agent session chosen under How you talk with the factory (in Connect, or in Settings under Communication), you see and answer what waits on you from your own coding agent session. Register two commands in your CLI's own configuration.

- `ovenspring status-line` shows in the status line what waits on you (`Oven Spring: 2 requests wait for you`), whether the factory is paused (`paused (resume it here)`, with `Paused because <reason>` on a second line unless you paused it without a reason), and, while error notices are on, the errors going on (`1 error going on: can't reach GitHub`). With nothing to show, it is empty.
- `ovenspring mcp` is an MCP server that lists what waits on you, shows a request in full with its documents, and responds to it as its Slack message does. An approval opens a form, and only a checked **Approve** counts. Its `pause` (with an optional reason) and `resume` tools pause and resume the factory as `!pause` and `!resume` do.

Each registration answers for the repository its command runs in. While Oven Spring is not running there, the status line is empty and the tools say so; neither starts it.

**Claude Code**, in `~/.claude/settings.json`. Claude Code takes one status-line command, so if you already have one, run both from a script of your own.

```json
{
  "statusLine": {
    "type": "command",
    "command": "cd '/path/to/your/repository' && ovenspring status-line",
    "refreshInterval": 10
  }
}
```

```sh
claude mcp add --scope user ovenspring -- sh -c "cd '/path/to/your/repository' && exec ovenspring mcp"
```

**Codex**, in `~/.codex/config.toml`. The status line uses Codex's experimental status-line provider.

```toml
[features]
tui_extensions_statusline = true

[mcp_servers.ovenspring]
command = "ovenspring"
args = ["mcp"]
cwd = "/path/to/your/repository"
tool_timeout_sec = 3600            # a preview's respond call waits until its app answers

[tui]
status_line_provider = { server = "ovenspring", tool = "waiting" }   # server: the [mcp_servers] name
```

A response given there has the same effect as one in Slack, and closes the request's Slack message when it has one. Factory runs never receive this server.

### The dashboard

When Slack goes quiet or you've been away, open **Now**. The product goal stays above every page after setup. Select **Rewrite** to change it. Saving or canceling returns you to the page you came from with your filters intact.

**Can I leave it running?** Check the factory status and the sprint purpose first. If the factory is paused, Now tells you why and how to resume. If a question is waiting, the issue shows what your answer would unblock, including work that depends on another waiting issue. Follow **Answer in Slack** to the original message or answer in [your coding agent session](#answering-from-your-coding-agent-session), whichever you set up. You can try a prototype on the dashboard before you answer.

**Why is this taking so long?** Compare the time in the current phase with the time on the current run. In the [README example](../README.md#oven-spring), a six-minute run is part of a review that has taken over two hours. Two corrections have already sent it to a third round. Open the issue to see what the reviewer found and how the executor responded. The issue page also shows the intended result, what's out of scope and the runs behind it. You can cancel the issue there.

**Would a different model help?** Open a run from the issue or from **Records › Events and runs**. Read the session alongside **This run**, which shows the configuration recorded at the time. Compare it with **Future runs**. For a code review, **Edit reviewer settings** takes you straight to Reviewer. After saving, follow **Back to the run** to check what changed. The original run keeps its recorded settings.

**What did the sprint deliver?** Open **Sprint record** from Now or find an earlier sprint in **Records › Sprints**. During the sprint, Now shows how the work is progressing. At review, the lead judges each key result and gives the evidence. A merged pull request alone can't tell you how the change worked for your users.

**Events and runs** lists activity newest first. Filter by sprint and issue together, show only errors, or check which issues the tracker filter dropped. The old Activity and Events addresses open this list. See [Records and downloads](#records-and-downloads) to take the history with you.

Costs use reported tokens at API prices. A total marked **pending** can grow as runs finish. **Unreported** means some usage couldn't be priced, so the total covers only the runs with a known cost.

Bookmark the dashboard. Its address stays the same across restarts while the port stays free. To find it again, ask the Slack bot for `!dashboard` or run `ovenspring start` in the repository.

## How an issue travels

The lead reads the original issue, identifies the intended result and records where each requirement came from and what falls outside the issue. It then judges the issue's scale from the code. If the code already does what the issue asks, the lead closes the issue with that evidence.

| Scale | When | What runs |
|---|---|---|
| Small | The change and its reach are clear from the code | Implementation, then review |
| Medium | The change needs a design | The lead writes a design, a reviewer checks it against the issue, the relevant code and existing designs, the lead plans tasks, and the executor implements them one at a time, each ending in a check that proves it |
| Large | The issue contains several independently valuable outcomes | A PRD that you approve, then the same as Medium |

Design documents merge with the code in one pull request. The factory asks you to approve a design when the change requires it. When implementation reveals a mistake in the design, both are corrected.

The factory commits the implementation once it passes the repository's quality checks.

After implementation, separate agents review the code and check security. The executor judges each finding against the issue and records what it fixed or why it declined the change. A finding that calls for a design change goes back to the author. Comments on the pull request get the same treatment when they come from an account with write access to the repository or from a review bot listed in Settings. Each gets a reply in its thread, with the commit that applied it or the reason it was declined. Comments from anyone else get no response and change nothing.

When you list any review bot in Settings, the factory waits after CI passes for the two bots it can track, Claude Code Review and Codex. It waits up to 30 minutes for one that is running. One that shows no sign of running within 3 minutes counts as not installed for that push. With no bot listed, there is no wait.

## When the factory merges

With `merge.by = "factory"`, the gate merges one pull request at a time, and only when all of these hold for its current head commit:

- every check reported on that commit finished and succeeded, including every required one
- the branch contains the base branch's head
- GitHub reports no required approval missing, and no reviewer's latest review requests changes
- GitHub doesn't report the merge as blocked
- you approved that exact commit for each held category it touches and each change a person reviews that it falls under

**Held categories** are changes you approve before they merge: `schema`, `external-connection`, `infrastructure`, `ci` and `external-contract`. A change falls into one when its design declared it, or when a changed path matches the patterns you set for that category in Settings. A change under `.ovenspring/` at the repository root, in the agreements or knowledge folder, or to an `AGENTS.md` or `CLAUDE.md` at any depth, is always held. For the pull request a sprint review opens, [Close sprint](#a-sprint-from-your-side) is that approval.

**Changes a person reviews** cover what paths can't name. Under Merge and review in Settings, give each kind a name and a description in your words, for example the name `payments` and the description `changes to how prices, discounts or refunds are calculated`. The design and the code review judge which kinds a change falls under, and such a change waits for your approval of its commit as a held one does.

With `merge.by = "owner"`, the factory never merges. It tells you when a pull request is ready, in each way you chose, naming each change a person reviews that it falls under, and continues once you merge it on GitHub.

## When something goes wrong

When an issue or the sprint can't go on, the lead handles it, and you hear about it when it needs you. Unrelated work keeps going.

A step that fails, is blocked, or reaches a round limit you set becomes an **exception**. The lead looks for the cause, then runs the step again, sends the issue back to an earlier step, drops it, or asks you.

- **The provider is overloaded.** The run is retried a few times.
- **Any other agent CLI failure**, such as a usage limit or an expired sign-in. A failure like this usually repeats on the next run, so the factory pauses itself and says why on Now, and in each way you chose. Fix the cause, then resume with `!resume` in Slack or `resume` in your coding agent session.
- **The way forward needs a command agents may not run.** The lead writes a recovery procedure and you decide on it in the ways you chose ([Recovery](#what-reaches-you)).
- **You act outside the factory.** Merging or closing a pull request yourself, pushing to its branch, or repairing the environment is fine. The factory reads the current state and continues from there.
- **You want an issue gone.** Cancel it from its page on the dashboard, or with **Cancel issue** on a question, recovery or stop about it, in Slack or your coding agent session. The factory stops its work, closes the pull request but keeps the branch, and records the cancellation on the tracker, with your words when you cancel from the dashboard.
- **The same work keeps being sent back.** There is no limit by default. Under Pace and limits in Settings, **Round limits** sets how many rounds of reviews or CI fixes can run before the next one becomes an exception. To be asked yourself, set **Escalation**. At 3, when a review, a CI failure or the lead would send the same document, task or finished change back a third time, the lead asks you how to proceed and the issue waits for your answer. Corrections you or other people ask for don't count. After you answer, all of the issue's counts start again from zero.

`ovenspring stop` ends the agents at work and the issues' running copies of the product. On the next `ovenspring start`, the steps that were running run again, and an implementation step first checks whether its work is already done.

## Safeguards

### Agent configuration and tool access

Each run uses the repository's configuration for its CLI. On Claude Code, Codex and OpenCode, your user-level skills are left out, and so are connectors that act in your name, image generation, computer use and your browser. Claude Code and Codex also leave out your plugins. OpenCode loads them as it does in your own sessions, so install there only plugins you would let run unattended. Antigravity runs also use your own hooks, skills, MCP servers and plugins, and its built-in skills. Its image generation and built-in browser are kept out of every run.

When Video Understanding is available, Codex can review screen recordings to see how an interaction unfolds. It may upload the recording, so give it only project footage you can share.

In **Settings › Access for all roles**, list the MCP servers you want to share with every role. The factory finds it in the repository's `.mcp.json`, your `~/.claude.json` or your Codex configuration, and gives it to every run on every CLI. Antigravity also loads its own configured servers, even when they are absent from that list. For a web product, a browser server such as chrome-devtools lets the agents look at the pages they change while they test and review them.

### The guard

On Claude Code, Codex and Antigravity, a hook stops an agent the factory started from:

- running `git commit` or `git push` (the factory commits and pushes)
- merging, approving, or calling the GitHub API to do either
- running a command that matches your denied commands in Settings, such as `terraform apply *` or `kubectl * --context *prod*`
- touching the files where the factory keeps decisions, approvals, recovery procedures and credentials

The hook matches commands as written. It catches honest mistakes, and it is not a boundary against an agent that tries another way, which is why production credentials belong elsewhere. It applies only to agents the factory started, so your sessions in the same repository are unaffected.

OpenCode runs no hook. The factory sets its permissions to deny the same commands and paths.

### Permission mode

Permission mode applies to all roles. The default is **Auto**, which checks risky actions on CLIs that support it. When it refuses one a step needs, the lead finds another way or asks you.

**Bypass** skips the permission checks of Claude Code, Codex and Antigravity for every run. Agents can then delete files, rewrite history in their worktree, and run any command your denied commands don't name. The guard still stops pushes, merges, approvals and your denied commands. OpenCode runs the same in either mode.

### Dashboard access

The dashboard listens on `127.0.0.1` only, and answers only requests addressed to `127.0.0.1` or `localhost`, so a page on another site can't reach it through your browser. An SSH port forward still works.

### Tracker issue filter

When anyone can open issues in your tracker, the filter keeps the issues your own command rejects away from every agent. The factory runs the command on each open issue it can take (nobody else is assigned to it and the sub-issue rule takes it in) that the lead has not yet put in a sprint proposal, and only the issues it admits reach the agents.

Set the command in Settings, under GitHub and issue tracker, and leave the field empty for no filter. It is stored as `[tracker] filter` in `.ovenspring/config.toml`.

This example uses `jq` and admits only issues with the `factory-ready` label. Save it as `.ovenspring/filter-issue.sh`, make it executable with `chmod +x .ovenspring/filter-issue.sh`, and enter `./.ovenspring/filter-issue.sh` as the command:

```sh
#!/bin/sh
jq -e '(.labels | index("factory-ready")) != null' >/dev/null
status=$?
case "$status" in
  0) exit 0 ;;
  1) printf '%s\n' 'missing required label: factory-ready'; exit 2 ;;
  *) exit 1 ;;
esac
```

If `jq` is missing or the input cannot be read, the script exits 1 and the issue goes on as if no filter were set.

The factory runs the command once for each new or changed issue. It skips unchanged issues. It runs it through `sh -c` from the repository root, in the factory's environment, and sends one UTF-8 JSON object without a trailing newline on stdin:

```json
{"key":"...", "title":"...", "body":"...", "url":"...", "labels":["..."], "author":"...", "comments":[{"author":"...", "body":"..."}]}
```

`author` is the GitHub login or Linear full name; it is empty when the tracker provides none. Each comment has `author` and `body`.

The exit code decides what happens to the issue:

- Exit 0 admits it.
- Exit 2 drops it. The first line of stdout is the reason.
- Anything else is a failure: another exit code, a command that cannot start, or a run longer than 60 seconds.

A failure means the issue goes on as if no filter were set, so a broken or missing command lets every issue through. A failure event records the issue key and what failed. The command's stderr is discarded. If the command is still running after 60 seconds or when the factory stops, the factory stops its whole process group.

For a drop, the factory records the issue key, URL and reason in `events.jsonl`. It replaces its own tokens and keys, and anything in a common token format, with `[masked]`. Agents read this event log when they collect sprint facts, so write a reason that names the rule the issue failed without quoting the issue's text, as the example's reason does.

After you set or change the command, issues it has not judged yet stay visible to agents until it does, and the factory checks every open issue once, even one that has not changed.

Once the lead puts an issue in a sprint proposal, the factory keeps the version the lead read and stops checking it. If a revised proposal leaves the issue out, it is checked again.

## Configuration

Setup writes `.ovenspring/config.toml`, and Settings edits it. The factory reads the file from your checkout, so you can also edit it directly, and Settings tells you when a change takes effect. Committing it is optional; the factory works the same either way, and committing lets your team see the settings. Unknown keys are errors: the factory keeps running on the last valid file, and Settings shows what is wrong with the new one.

```toml
[repo]
base_branch = "main"

[merge]
by = "factory"                     # factory | owner

[held]                             # paths that hold a change for you, beyond what designs declare
schema = { paths = ["db/migrations/**"] }
ci = { paths = [".github/workflows/**"] }

[person_reviews]                   # changes a person reviews, in your words
payments = "changes to how prices, discounts or refunds are calculated"

[agents]
permissions = "auto"               # auto | bypass
mcp = ["playwright"]

[roles.lead]
cli = "claude"                     # claude | codex | opencode | agy
model = "claude-opus-5-5"          # the CLI's default when unset
effort = "high"
skills = ["storefront-domain"]
append = "Prices are stored in cents."

[roles.executor]
cli = "codex"

[roles.reviewer]
cli = "codex"

[roles.analyzer]
cli = "codex"

[tracker]
kind = "linear"                    # linear | github
team = "ACME"
filter = "./.ovenspring/filter-issue.sh"

[owner]
ways = ["slack", "session"]        # slack, session, or both

[slack]                            # required only while Slack is chosen
place = "channel"                  # channel (default) | direct-message
channel = "C0123456789"            # required with a channel; kept but unread with a direct message
owners = ["U0123456789"]           # exactly one with a direct message

[app]
setup = "pnpm install --frozen-lockfile"
start = "pnpm dev --port $PORT"
ready = "http://localhost:$PORT/health"
# nothing_to_run = true            # instead of the three above
port_count = 3                     # ports each issue gets, from when it starts; 1 when unset

[guard]
deny = ["terraform apply *"]

[review]
bots = ["review-helper[bot]"]

[limits]
issues_at_once = 3
# review_rounds = 3                # no limit when unset
# fix_ci_rounds = 3
# escalation = 3                   # off when unset

[agreements]
in_repository = true               # false keeps both agreements and knowledge on this machine
path = ".ovenspring/agreements"

[knowledge]
path = ".ovenspring/knowledge"
```

### Choosing agents for each role

| Role | Does |
|---|---|
| lead | Plans sprints, defines requirements, writes designs and prototypes, plans tasks, handles exceptions, writes the sprint review, talks to you |
| executor | Implements tasks with their tests, judges review findings, fixes CI and resolves merge conflicts |
| reviewer | Reviews documents, code and security, and checks the sprint review |
| analyzer | Collects the facts a sprint review needs, without judging them |

Open **Settings › Agent roles** and choose a role. You can change several roles, switch between their tabs and save them together. **Access for all roles** has its own save for permission mode, MCP servers and denied commands. You can visit it and return without losing role edits. Save before moving to any other settings page.

You can choose a cheaper model for the executor. In my runs, implementation took longer. If you're weighing that tradeoff, check the time and cost of the whole issue, including corrections. If you worry that design and implementation share the same blind spots, try a different model for the reviewer. Each changed role picks up its settings on its next run.

A role can also load skills from the repository, in the folder its CLI reads (`.claude/skills` for Claude Code, `.agents/skills` for Codex and Antigravity, either for OpenCode), on top of the factory's skills. The factory's skills exist only in its worktrees and never enter a commit. Additional instructions are appended to the end of every prompt of the role.

## Records and downloads

Each sprint in Records, each issue's page, and Events and runs narrowed to a sprint or an issue download the records of that sprint or issue as one JSON Lines file. With both chosen, the download holds the whole issue across its sprints. The file holds every record in time order, one per line. It covers each agent run with its usage and cost, state changes, decisions and approvals, including who answered in Slack, each step's result, commits and merges, and goal changes. Hand it to an agent to analyze where the time went, or keep it as an audit trail. Configured credentials and values in common token formats are masked.

## Where things live

| What | Where |
|---|---|
| The executable | `~/.local/bin/ovenspring` |
| Configuration | `.ovenspring/config.toml` in the repository |
| Working agreements | `.ovenspring/agreements/` or your chosen folder in the repository, or local state with **Only on this machine** |
| Knowledge | `.ovenspring/knowledge/` or your chosen folder in the repository, or local state with **Only on this machine** |
| Issue branches | `ovenspring/<issue key>` |
| Credentials | `~/.config/ovenspring/credentials/` (`$XDG_CONFIG_HOME` when set), readable by you only |
| State, worktrees and logs | `~/Library/Application Support/ovenspring/repos/` on macOS, `~/.local/state/ovenspring/repos/` on Linux (`$XDG_STATE_HOME` when set) |
| The factory process's log | `daemon.log` in the repository's state folder |

## Removing Oven Spring

To stop using it in one repository:

1. Run `ovenspring stop` there.
2. Delete its credentials file and state folder. Both are named after the repository's folder and a hash of its path, such as `storefront-3fa29c01b2d4`: `storefront-3fa29c01b2d4.toml` under the credentials location and `storefront-3fa29c01b2d4/` under the state location above.
3. Run `git worktree prune` in the repository, so git forgets the worktrees that lived in the state folder.
4. Close any open pull requests from `ovenspring/` branches you don't want, and delete those branches, locally and on GitHub.
5. Delete `.ovenspring/` if you no longer want the configuration, agreements or knowledge, and the agreements and knowledge folders too if you set others.

To remove it from the machine, do that for each repository, then delete `~/.local/bin/ovenspring`. You can also remove the Slack app from your workspace.
