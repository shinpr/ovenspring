# Oven Spring UI Specification

## Overview

The owner meets Oven Spring through the ways they chose to talk with it and through a local dashboard. The ways are Slack, their own Claude Code or Codex session through Oven Spring's MCP server and status line, or both (AC-098). Each way is where the owner acts: every decision that is theirs reaches them in each chosen way and is answered there. In Slack, the lead also talks with them, and they pause and resume the factory. On the dashboard they set the factory up, keep the product goal in view, see how the work stands, follow the agents, change settings, and download records. Each function lives on either the ways or the dashboard; the terminal is used only to install, start and stop. This specification fixes the dashboard's and Slack's structure, states and visual contract. The session's requests and status line follow AC-094 and AC-095 and have no screen here.

Five principles decide every dashboard screen below.

1. **The goal is always in view.** The factory chooses issues, judges how far to take each, and proposes every sprint against the product goal; it is the product's core value. The goal sits in the same band under the header on every screen.
2. **Two layers, two ways of writing.** Now is glanced at many times a day: position, a fixed set of short words and numbers, no sentences. Every other screen is read: sentences that name who acts.
3. **Groups are visible.** Distances step up and never overlap (inside an item, between items, heading to list, between subgroups, between groups, between page regions); hairlines only between items of a list; headings step up in size; group content starts 8px in from its heading.
4. **One signal per state; marks only with their word.** Colour and marks carry meaning only next to the word they mark and only where attention is needed: ● with what is the owner's (and with Setup's "Checking…"), ▲ with a problem the lead is handling. No legend anywhere.
5. **Decisions are never made in the dashboard.** Each one is made in a way the owner chose: it links to its Slack message when it has one, and otherwise names where it is answered; commands say where to run them (AC-049).

### Requirement Context

- Feature PRDs: [setup](../prd/install-and-set-up-prd.md), [agent configuration](../prd/agent-configuration-prd.md), [issue intake](../prd/issue-intake-filter-prd.md), [sprint management](../prd/sprint-management-prd.md), [merging](../prd/merge-gate-prd.md), [owner decisions in Slack](../prd/owner-decisions-in-slack-prd.md), [recovery](../prd/factory-recovery-prd.md), [dashboard progress](../prd/dashboard-progress-prd.md), [record export](../prd/record-export-prd.md), [events and error notices](../prd/events-and-error-notices-prd.md), and [product-wide requirements](../prd/oven-spring-product-wide-prd.md#functional-requirements)
- Feature scope: AC-029 to AC-035 (Slack), AC-002, AC-043 to AC-050, AC-053, AC-056, AC-057, AC-059 and AC-060 (dashboard, setup and goal), AC-076 to AC-078 (the Events page, error notices and their switch), AC-098 to AC-100 (how the owner talks with the factory: Slack, the coding agent session, or both; GH-140), AC-105 to AC-109 (in Slack, a channel or a direct message with the factory's Slack app; GH-146), how the owner enters the kinds of change in AC-069 (GH-18), and the owner-facing parts of AC-007 to AC-012, AC-027, AC-031, AC-037, AC-052, AC-058 and AC-072 (the issue filter's drops and failures).

### Design Source

| Source | Path | Version |
|--------|------|---------|
| Prototype code | `docs/ui-spec/assets/dashboard/index.html` (one page) | The layout and wording reference; this document governs where they differ |
| Prototype code | `docs/ui-spec/assets/events/prototype.html` (one page) | The Events page (S-08), the Error notices row in Settings, and the wording of the Slack error notices (M-13, M-14); approved by the owner (GH-9) |
| Prototype code | `docs/ui-spec/assets/person-reviews/prototype.html` (one page) | The Changes a person reviews row in Settings and its form; approved by the owner (GH-18) |
| Prototype code | `docs/ui-spec/assets/talk-with-the-factory/prototype.html` (one page) | The How you talk with the factory choice in Setup (S-00 Connect) and Settings (S-05 Connections), the Connections rows around it, Set the goal's intro, and the Now lines that named Slack; approved by the owner (GH-140) |
| Prototype code | `docs/ui-spec/assets/slack-direct-message/prototype.html` (one page) | Where in Slack the factory talks with the owner, in Setup (S-00 Connect) and Settings (S-05 Connections: the Slack row and Who the factory answers); approved by the owner (GH-146), with the two options' notes in the owner's words |

## Prototype Management

- **Attachment path**: `docs/ui-spec/assets/dashboard/`; and `docs/ui-spec/assets/events/prototype.html` for S-08, the Error notices row of S-05 Connections and the wording of M-13 and M-14. Where the two prototypes overlap (the header, the goal band, the Settings page around the new row), the events prototype decides only what it adds: the Events link in the navigation and the Error notices row. `docs/ui-spec/assets/person-reviews/prototype.html` is for the Changes a person reviews row of S-05 Merging, and decides only that row and its form. `docs/ui-spec/assets/talk-with-the-factory/prototype.html` is for WaysChoice in S-00 Connect and S-05 Connections, the Connections rows' order, visibility and what-lines, Set the goal's intro, and the FactoryStatus and GlanceRow lines it shows; it decides only those. `docs/ui-spec/assets/slack-direct-message/prototype.html` is for SlackPlaceChoice, Slack's part of S-00 Connect, the Slack row and its DmPerson, and OwnersRow while a direct message is chosen; it decides only those, and WaysRow's Slack part follows its rules for Setup and the Slack row (SlackRow).
- **Version identification**: file date; later changes to the dashboard's look update the file first.
- **Compliance premise**: the dashboard's tokens (`dashboard/tokens/tokens.json`); no external design system.
- **Sample content**: data, names and numbers are fictional.
- **Not part of the product**: the prototype's top control bar (factory situation, Explain each element), its explanation notes and its "How this was designed" page. In the events prototype: its control bar, its "Why this is here" notes, the pages that read "Unchanged by this issue", and the chrome of its "The Slack notices" page (whose message texts are the wording of M-13 and M-14). In the person-reviews prototype: its control bar, its sample kinds, the pages that read "Unchanged by this issue", the Settings page around the row (its other rows are incomplete and cannot be changed there), and its key handler for Enter (the product's form submits natively). In the talk-with-the-factory prototype: its control bar (page, ways, state, theme), its sample data (`#factory`, Oven Spring, Mia Lindqvist, `C07FACTORY`, the member IDs, ACME-141, the counts), the parts that read "Unchanged by this issue", its footnotes under Connections and Now, and the "Saved. Setup goes on to Run the product." line, which stands in for going on to Run the product. In the slack-direct-message prototype: its control bar (page, saved now, Slack's check, theme), its sample data (`#factory`, Oven Spring, Mia Lindqvist, `C07FACTORY`, the member IDs), the parts that read "Unchanged by this issue", the same "Saved. Setup goes on to Run the product." line, the editor of Who the factory answers with a channel chosen (unchanged, shown there only as a note), and its channel check result, "Connected to #factory as Oven Spring. You are Mia Lindqvist.", which is sample text: the channel's result line stays as it is today.
- **Relationship to canonical spec**: the prototype decides structure, layout, spacing and the words on screen; where this document paraphrases on-screen copy, the prototype's wording applies. This document decides behavior, states, triggers and data, and wins where the two differ on those.

The Slack surface has no prototype; its messages are specified in Slack Messages below.

## External Resources Used

| Resource (project-tier label) | Feature-specific identifier | Notes |
|-------------------------------|-----------------------------|-------|
| Design Origin | `docs/ui-spec/assets/dashboard/index.html` | This specification's prototype |
| Design Origin | `docs/ui-spec/assets/events/prototype.html` (`#/events`, `#/settings/connections` row `row-notices`, `#/slack`) | The Events page, the Error notices row, the Slack error notices (GH-9) |
| Design Origin | `docs/ui-spec/assets/person-reviews/prototype.html` (`personReviews()`, `kindGroup()`; the states under Show) | The Changes a person reviews row and its form (GH-18) |
| Design Origin | `docs/ui-spec/assets/talk-with-the-factory/prototype.html` (`waysChoice()`, `connect()`, `goal()`, `connections()`, `waysEditor()`, `now()`) | How you talk with the factory in Setup and Settings, and the lines that follow the choice (GH-140) |
| Design Origin | `docs/ui-spec/assets/slack-direct-message/prototype.html` (`placeChoice()`, `slackHow()`, `fieldsFor()`, `checkResult()`, `connect()`, `slackSummary()`, `slackEditor()`, `dmPerson()`, `ownersSummary()`, `ownersEditor()`) | A channel or a direct message in Setup and Settings (GH-146) |
| API schema | Slack platform docs: app distribution, "Scopes"; installing with OAuth, appending scopes | Slack keeps a removed scope on an existing token until the token is revoked or the app is uninstalled, and reinstalling only adds scopes (SlackRow's update block; SlackPlaceChoice's check) |
| Design System | None; tokens in `dashboard/tokens/tokens.json` | Fonts: Hanken Grotesk, IBM Plex Mono (SIL OFL), bundled in the binary |
| Visual Verification Environment | Storybook: stories for the golden states and the main component states in this document; for GH-9, the Events golden states 9 to 15 below; for GH-18, golden states 16 and 17; for GH-140, golden states 18 to 23; for GH-146, golden states 24 to 28 | `dashboard/` |

## AC Traceability (Prototype)

| Criterion ID | Criterion Summary | Screen / State | Prototype Reference | Adoption Decision |
|-------|-----------|----------------|------------------------|-------------------|
| AC-043 | First screen: goal, working or paused (with cause), waiting on the owner, sprint progress, issue states | G-01, S-01 every situation | `#/now` | Adopted |
| AC-044 | Issue: outcome and non-goals, progress, findings, links, launches and cost | S-02 | `#/issue/<key>` | Adopted |
| AC-045 | Launches filtered by sprint and issue; model, duration, cost and log | S-04, D-01 | `#/activity`, run panel | Adopted |
| AC-046, AC-047 | One download per sprint or issue, masked | S-02, S-03 DownloadPanel | "Download this … records" | Adopted |
| AC-048 | Light, dark and system themes, WCAG 2.2 AA | All | Theme in the header | Adopted |
| AC-071 | The version the repository runs; a newer one and how to move to it | All, AppHeader | - (added after the prototype) | Adopted |
| AC-049 | A decision with a Slack message links to it; otherwise it names where it is answered | S-01 Waiting for you, S-02 Now, S-06 | ● actions; talk-with-the-factory prototype `now()` state "A decision waits for you" | Adopted; the link follows the recorded message link, not the ways chosen now, and where it is answered follows the ways chosen now (GlanceRow, Decision status); S-02 and S-06 follow GlanceRow's rule, not prototyped |
| AC-067 | The owner cancels an issue that has not ended | S-02 CancelPanel; M-02, M-09 Cancel issue | "Cancel issue…" | Adopted |
| AC-050 | English everywhere | All | All | Adopted |
| AC-053 | OpenCode note | S-05 Agents, RoleEditor | OpenCode choice | Adopted |
| AC-052, AC-058 | Permission mode and MCP servers, with their warnings | S-05 Agents | Permission mode, MCP rows | Adopted |
| AC-056 | Goal in the same place on every screen; rewritten from there | G-01, S-07 | Goal band, `#/goal` | Adopted |
| AC-007 to AC-012 | Role, connection and merge settings | S-05 | `#/settings/*` | Adopted |
| AC-002, AC-060, AC-065, AC-066 | Setup: Connect, Run the product, Set the goal; missing prerequisites | S-00; S-01 status | situations "First start …", "Two prerequisites missing" | Adopted |
| AC-101, AC-089 | The sub-issue depth chosen at setup, before the first sprint proposal, and changed later in Settings | S-00 Connect Issues, S-05 Connections Issue tracker | - (added after the prototype) | Adopted; Setup uses Settings' field, hint and refusals |
| AC-031 | Prototype page | S-06 | `#/prototype/<key>` | Adopted |
| AC-076 | A page of recorded events, newest first; each with when, what, and its issue or sprint | S-08, EventLine | events prototype `#/events`, `line()` | Adopted |
| AC-072, AC-076 | The issue filter's drops (key, URL, reason) and failures (key, what failed) readable there | S-08, EventLine, EventFilters "The issue filter's drops and failures" | `#/events` lines ACME-150, ACME-151, ACME-153 | Adopted; the drop's link is named after the recorded URL's tracker; a key with no factory record is not linked to S-02; a filter failure on another issue gets its own line instead of folding into the first |
| AC-077 | One notice when an error starts and one when it clears, however often it repeats | M-13, M-14; S-08 ErrorsNow and the folded start line | `#/slack`; `#/events` Errors now | Adopted; notices go to Slack only, each message is posted once and one Slack did not accept is not posted again (Slack Messages, Delivery), M-14 is a reply in its start's thread and the start then gets a ✅ reaction, an error that pauses the factory is told by M-08 alone, M-14 drops the prototype's "judged now" sentence, and Errors now on S-08 shows what is going on |
| AC-078 | Error notices on or off in Settings, on by default; off stops only the notices | S-05 Connections, ErrorNoticesRow; S-08 notices-off state | `#/settings/connections` `row-notices`; situation "Error notices turned off" | Adopted |
| AC-092, AC-098 | Slack, the coding agent session, or both, chosen at setup and changed in Settings as equal ways; at least one | S-00 Connect, S-05 Connections; WaysChoice, WaysRow | talk-with-the-factory prototype `waysChoice()`, `connect()`, `waysEditor()` | Adopted; WaysRow replaces the Coding agent session on/off row |
| AC-012, AC-060, AC-098 | Slack's credentials, channel and owner asked for and checked only when Slack is chosen | S-00 Connect, S-05 Connections | `connect()`, `setupMissing()`, `waysEditor()` | Adopted; the channel only while a channel is chosen (AC-105) |
| AC-105 | Where in Slack: a channel or a direct message with the Slack app, chosen at setup and changed in Settings; no channel asked for with a direct message | S-00 Connect, S-05 Connections; SlackPlaceChoice, Setup's Slack part, SlackRow, WaysRow | slack-direct-message prototype `placeChoice()`, `fieldsFor()`, `slackHow()`, `slackEditor()` | Adopted; WaysRow's Slack part, not prototyped, follows Setup's and SlackRow's rules |
| AC-106 | Exactly one Slack owner while a direct message is chosen | S-00 Connect, S-05 Connections; DmPerson, OwnersRow | `dmPerson()`, `ownersSummary()`, `ownersEditor()` | Adopted, except DmPerson: one member field taken with the tokens being saved, not the prototype's sentence or choice among saved members (see DmPerson) |
| AC-107 | The manifest the owner copies asks for the permissions of the place chosen: 0.7.2's for a channel, a direct message's only for a direct message | S-00 Connect, S-05 Connections (SlackRow's update block, WaysRow) | `slackHow()`, `copyManifest()`, `slackEditor()` update block | Adopted; the permissions in each manifest are the Design Doc's |
| AC-060 | Slack's check, by the place | S-00 Connect, S-05 Connections | `checkResult()` | Adopted for a direct message; for a channel the line stays as it is today (the prototype's channel line is sample text) |
| AC-108 | In the direct message the owner does everything they do in the channel; nothing is posted in any channel | Slack Messages; FactoryStatus Paused, Run the product's stopped state | - (not prototyped) | Adopted; commands and talking with the lead in a direct message need no mention (Slack Messages, Commands) |
| AC-109 | Changing between a channel and a direct message moves what waits to the new place; nothing more is posted in the former one | SlackRow's applies note; WaysRow adding Slack back; OwnersRow's direct-message member; GlanceRow's Decision status; Slack Messages, Moving between places | `slackEditor()` applies note | Adopted; the move applies on every save that leaves a waiting message in a former place, and the dashboard offers no former message as where to answer |
| AC-099 | With only the session chosen, nothing on the dashboard asks for Slack or says the owner is told there | S-00, S-01 FactoryStatus, GlanceRow, S-02, S-05, S-06, S-08 | `now()`, `connections()` | Adopted; the screens the prototype does not show follow its rule: a line that names Slack names the chosen ways, or drops the Slack part |
| AC-100 | Who the factory answers, for each chosen way | S-05 Connections, OwnersRow | `answersSummary()` | Adopted |
| AC-015, AC-029 | The first proposal reaches the owner in each chosen way | S-00 Set the goal; S-01 FactoryStatus | `goal()`, `where()`; `now()` states "Proposing", "The proposal waits for you" | Adopted |
| AC-076 | Settings changes shown as events | S-08, EventLine | `#/events` "Settings changed: …" | Adopted |
| AC-069 | The owner's kinds, each with its name and words, and what happens to such a change under each merge setting | S-05 Merging, PersonReviewsRow closed | person-reviews prototype `personReviews()`; Show "Two kinds saved", "No kinds saved"; Who merges | Adopted |
| GH-18, entering a kind | The owner adds a kind without entering its name and description as one colon-separated line | S-05 Merging, PersonReviewsRow form | person-reviews prototype `kindGroup()`; Show "Adding the first kind", "Changing the saved kinds" | Adopted; the group is a native one named by its title, with the same rendering |
| GH-18, a missing part | When a kind's name or description is missing, Settings says which | S-05 Merging, PersonReviewsRow refused | person-reviews prototype `check()`; Show "A name missing, and a description missing" | Adopted |
| AC-069, distinct names | No two kinds have the same name | S-05 Merging, PersonReviewsRow refused | person-reviews prototype `check()`; Show "Two kinds with the same name" | Adopted |
| S-05, an unsaved change | Leaving with an unsaved change says it was not saved | S-05, the notice above the section | person-reviews prototype `goTo()`; Show "Left Merging with an unsaved change" | Adopted |

## Screen List and Transitions

### Screen List

| Screen ID | Screen Name | Layer | Description | Entry Condition |
|-----------|------------|-------|-------------|-----------------|
| S-00 | Setup | Read | Three steps: Connect (GitHub, issues, how you talk with the factory, the agent), Run the product, Set the goal | Setup is not finished: no configuration, how the product runs not settled, or no goal |
| G-01 | Goal band | - | The product goal and Rewrite, on every screen under the header | Set up |
| S-01 | Now | Glance | The factory's state, the sprint line, Waiting for you, In progress, Waiting to start, Done | Root; header "Now" |
| S-02 | Issue | Read, cancel | Cancel issue… (header), Now, Path, What it is, Review findings, Runs and cost | An issue key or title anywhere |
| S-03 | Sprints | Read | This sprint (purpose, done count, cost so far by role, download); ended sprints | Header "Sprints" |
| S-04 | Activity | Read | Every agent run, newest first: Under way, Earlier by hour; filter by sprint and issue | Header "Activity"; "See them in Activity" |
| D-01 | Run panel | Read | One run: agent, model, effort, start, duration, result, why it failed, cost; what the agent said; the raw log | An activity on S-01; "follow" or "open run" on S-02 and S-04 |
| S-05 | Settings | Read | Connections, Agents, Merging, Safety and limits, Running the product, Messages | Header "Settings"; a prerequisite's link |
| S-06 | Prototype | Read | The issue's prototype, sandboxed | M-04's link; "Prototype" on S-02 |
| S-07 | Goal | Read | What changes when the goal is saved; the new goal | "Rewrite…" in G-01 |
| S-08 | Events | Read | Errors now; What the factory did: every recorded event, newest first, under day headings, narrowed by Show and Issue | Header "Events"; "See it on Events" in M-13; "Events" in the Error notices row |

### Transition Conditions

| Source | Destination | Trigger | Guard Condition |
|--------|------------|---------|-----------------|
| Start | S-00 | `ovenspring start` opens the dashboard | Setup is not finished; it opens on the first step not done |
| S-00 | S-01 | "Start" on Set the goal | The goal is saved |
| Any | S-01, S-04, S-08, S-03, S-05 | Header link | Set up |
| Any | S-07 | Goal band link | Set up |
| S-01 | S-02 | Issue key or title | - |
| S-01 | D-01 | The activity of an issue whose step has a run | A run is under way |
| S-01 | Slack | A Waiting for you action, or "Slack message ↗" with the session only | The wait has a recorded link to its Slack message, whatever ways are chosen now |
| S-01 | GitHub | "Merge on GitHub" or "Approve on GitHub" | `merge.by = owner`, ready; or GitHub requires the owner's approving review on the agreements pull request |
| S-01 | S-05 section | A prerequisite's link | The prerequisite names a setting |
| S-02 | S-04 filtered by the issue | "See them in Activity" | - |
| S-02 | S-06 | "Prototype" | The issue has a prototype |
| S-07 | S-01 | Save | The text changed and is not empty |
| S-08 | S-02 | An issue key in an event line or in Errors now | The factory has a record of the issue (otherwise the key is not a link) |
| S-08 | S-03 at the sprint | "Sprint" in an event line | The event concerns a sprint and no issue; S-03 scrolls to that sprint |
| S-08 | S-05 Connections | "Turn them on in Settings" (Errors now), a link in an error's what-to-do line | Slack is chosen and notices are off; the error's fix is a setting |
| S-08 | Tracker | "Linear issue ↗" / "GitHub issue ↗" / "Tracker issue ↗" on a drop line | The drop recorded a URL |
| S-05 Connections | S-08 | "Events" in the Error notices row's summary | Error notices are off |
| Slack M-13 | S-08 | "See it on Events" | - |

## Vocabulary (glance layer)

The dashboard owns these words; the API returns codes (owner-interface design). A word appears only in its column's meaning.

### Phases

Five, the same for every issue: **Requirements**, **Design**, **Build**, **Review**, **Merge**. A step belongs to the phase of the work it advances; a correction (an author run again in update mode, `review-response`, `quality` after a correction) belongs to the phase of the check whose findings it answers (a document check: Requirements or Design; `test-review`: Build; the review round: Review; pull request comments: Merge). An exception keeps the phase it stopped in. A small issue's Design is "skipped".

### Activities (three words or fewer)

| Phase | Activities |
|-------|------------|
| Requirements | Reading the issue · Writing the PRD · Reviewing the PRD |
| Design | Reading the code · Choosing documents · Making a prototype · Reading the screens · Writing the UI Spec · Reviewing the UI Spec · Recording decisions · Reviewing decisions · Writing the design · Checking the design · Reviewing the design · Comparing designs · Writing test plans · Planning · Reviewing the plan · Splitting tasks |
| Build | Task n of m (Implementing for a small issue) · Reviewing tests · Quality checks · Committing |
| Review | Reviews running · Judging findings · Rechecking |
| Merge | Pushing · Waiting for CI · Fixing CI · Resolving a conflict · Waiting for bots · Waiting for a GitHub review · Blocked by GitHub · Checking merge |
| Any | Addressing <review> feedback (the lead's exception after reviews ended with findings outstanding, in normal styling; the reviews as they read in running text, such as "Addressing design review feedback", "Addressing security review feedback", "Addressing code and security review feedback") · ▲ Problem: <cause> (the lead's exception for anything that could not go on; cause: "<step name> stopped", such as "Code review stopped", "Escalation reached", "dependency dropped", "PR closed", "push refused", "<operation> failing") · On hold (paused) |

### Waiting for you (actions)

Answer a question · Approve PRD · Approve prototype · Approve design · Approve merge · Merge on GitHub · Approve on GitHub · Approve recovery · Resolve a stop · Approve sprint proposal · Close the sprint.

### Waiting to start (reasons)

"After <KEY> merges" (the first dependency not merged; "After <KEY> and n more merge" for several) · "When an issue in progress ends" (Issues at once in Settings is reached).

### Done (outcomes)

Merged · Closed: already done (the lead closed it with evidence) · Dropped (the lead dropped it from an exception) · Canceled by you (the owner canceled it) · Held for the review.

### Time

A duration ("3 min", "2 h 5 min") is how long an issue has been in its current activity. A clock time ("12:48") is when it ended, with its date ("Nov 20, 21:00") when that was on an earlier day, since a sprint spans days. Waiting for you and Waiting to start show no time.

On S-08, events are grouped under a day heading: "Today, Nov 27", "Yesterday, Nov 26", then "Nov 25" for earlier days of this year and "Dec 30, 2025" for an earlier year. A line shows only its clock time, since the heading gives the day. A time in a line's second line or in Errors now ("last at", "since") is a clock time when it falls on the same day as the line's heading (for Errors now: today), and the date and clock ("Nov 26, 23:58") otherwise. All times are the browser's local time.

### Events (read layer)

The server returns each event's kind and fields; the dashboard words them (`dashboard/src/lib/vocabulary.ts`), as it does for the glance layer. Each event is one sentence in the past tense or the present state it left, naming who acted when it was not the factory ("You approved …", "Linear refused …", "Claude Code could not …"). The events prototype's lines are the wording for their kinds: pushed, merged, closed on the tracker, asked in Slack, review round ended, filter dropped, sprint proposed and approved, started, paused and resumed, settings changed, and the error and clear lines below. Closed on the tracker says what the event records: "Marked done on <Tracker>." when it records that the issue was marked done and on which tracker, "Canceled on <Tracker>." when it records a cancellation, and "Closed on the tracker." when it records neither (the factory sets Done for a merged issue and Canceled for one it closes otherwise, under one event kind; `crates/daemon/src/issues.rs`, `notify_dependents` and the close-on-tracker path). Every other kind recorded in `events.jsonl` gets a sentence written the same way in the vocabulary. The sentences that say "in Slack" stay as they are: each describes something that happened in Slack. A settings change names the key that stores how the owner talks with the factory by the label "How you talk with the factory": "Settings changed: How you talk with the factory was changed." A kind with no sentence there shows its code with hyphens as spaces and its first letter capitalized ("Replay reset."), so no recorded line is dropped or blank. Quoted words (a reason, a sprint's purpose, the owner's words) are in curly quotes; commands, paths and the output they printed are in the mono face. Every text shown is masked as the download masks it (AC-047).

**Errors.** An error is an operation that failed. It starts at its first failure and clears when the same operation next succeeds, or when the owner removes what was failing (removing the issue filter command clears the filter's error, since the factory no longer runs it); the failures between are its repeats. Each error has a name, its start sentence, its clear sentence, and one line of what to do while it lasts. The events prototype fixes four:

| Error | Name (Errors now, M-13) | Start line | Clear line | What to do |
|-------|-------------------------|-----------|------------|------------|
| A service does not answer (GitHub, the tracker) | Can't reach <service> | "Could not reach <service> while <what it was doing>: <cause>. The factory tries again<interval>." | "<Service> answers again." | "Nothing to do unless it lasts. The factory tries again<interval>." |
| The tracker refuses the connection | <Tracker> refuses the connection | "<Tracker> refused the connection (<cause>). No new issue or change is read from it until it is fixed." | "<Tracker> accepts the connection again." | "Check the tracker's key or token in Settings." with Settings linked to the Issue tracker row |
| The agent CLI cannot start a run | <CLI> cannot start a run | "<CLI> could not start a run: <its error as it wrote it>." | "<CLI> starts again." | "Fix it in a terminal on this computer, as the error says." |
| The issue filter fails | The issue filter fails | "The issue filter could not judge <KEY>: <command> <what failed> (<its output>). The issue goes on as without a filter." | "The issue filter works again."; when the owner removed the command, "The issue filter was removed." | "Issues go on as without a filter until it works. Fix <command> or change it in Settings." with Settings linked |

<interval> is " every minute" for the tracker, whose reachability is recorded only by its read once a minute (`Timing.tracker_poll` in `crates/daemon/src/lib.rs`; `crates/daemon/src/intake.rs`), and empty for GitHub ("The factory tries again."), since a GitHub failure can come from the 30-second read of pull requests or from repairing the board on every daemon pass (`crates/daemon/src/lib.rs`, `tick`; `crates/daemon/src/stops.rs`, `settle_for`), which repeat at different intervals. This overrides the events prototype's "every 30 seconds". No start line promises an effect the factory does not hold to: a tracker that refuses new reads does not stop a sprint proposal built from issues read earlier, so its line says only that nothing new is read.

The issue filter's failure is always an error (AC-072, AC-077); its drop never is. Which other failures are errors is settled by the Design Doc; each it adds gets the same four texts in the vocabulary. The name on S-01's "Can't reach <service>" title and the same error's name and "since" time on S-08 come from the same record, so the two pages never disagree.

## Component Decomposition

### Component Tree

```
App
  +-- AppHeader (wordmark, version and its update notice, repository, navigation Now · Activity · Events · Sprints · Settings, theme)
  +-- GoalBand (G-01)
  +-- Page
      +-- Setup (S-00) > SetupSteps; Connect > ConnectionBlock GitHub, Issues (ConnectionResult), Block "How you talk with the factory" > WaysChoice (under Slack: SlackPlaceChoice, Slack's how-to, its fields by the place, ConnectionResult), AgentChoice; RunTheProduct; SetGoal
      +-- Now (S-01)
      |   +-- FactoryStatus (page title; prerequisite list when missing)
      |   +-- SprintLine
      |   +-- GlanceSection "Waiting for you" > GlanceRow
      |   +-- GlanceSection "In progress" > GlanceRow (activity opens D-01)
      |   +-- GlanceSection "Waiting to start" > GlanceRow
      |   +-- GlanceSection "Done" > GlanceRow
      +-- Issue (S-02)
      |   +-- IssueHeader (breadcrumb, title, "Cancel issue…", links), CancelPanel when opened, IssueNow
      |   +-- Group "Path" > PhaseItem > RunLine
      |   +-- Group "What it is" (outcome, not in it, size)
      |   +-- Group "Review findings" (summary such as "3 findings: 2 applied, 1 being judged.", expandable list; each finding names its source: a review and its round, or "<author> on the pull request" for a comment)
      |   +-- Group "Runs and cost" ("n runs, m running." with the cost by CLI and an Activity link; "No runs yet." alone when none; DownloadPanel)
      +-- Sprints (S-03): Group "This sprint" (SprintCost, DownloadPanel), Group "Ended sprints" > SprintRow
      +-- Activity (S-04): ActivityFilters, Group "Under way", Group "Earlier" > HourGroup > RunLine
      +-- Events (S-08): Contact, page title and intro, ErrorsNow > ErrorItem, Group "What the factory did" > EventFilters, DayGroup > EventLine, "Show older events"
      +-- RunPanel (D-01)
      +-- Settings (S-05): SettingsNav, Group per section > SettingRow / RoleBlock (RoleEditor); Connections > WaysRow (WaysChoice; Slack's part with SlackPlaceChoice), SlackRow (SlackPlaceChoice, the update block, Channel ID or DmPerson), ErrorNoticesRow, OwnersRow; Merging > PersonReviewsRow
      +-- Prototype (S-06), Goal (S-07)
```

### Component: AppHeader, version and update

The version is about the executable, not the repository, so it shows from the first screen, Setup included. It sits right after the wordmark, small and in `color-text-muted`, so it reads as Oven Spring's version. The notice follows it as a link-style button in `color-accent`. The repository's name comes after them, set apart by a rule in `color-line`, so the version is not read as the repository's.

| State | Trigger | Display | Interaction / Recovery | Evidence |
|-------|---------|---------|------------------------|----------|
| Current | `update` is null | "v0.1.0" | - | AC-071 |
| Available | A newer release is out and not installed | "v0.1.0", then "v0.2.0 is out" | The button opens the steps in a row of its own under the header's line: "Oven Spring 0.2.0 is out." with "What's new" (the release page, external); "To update, run this in a terminal:" and the install command in a block; "Run `ovenspring stop` and then `ovenspring start` in the folder of each repository that runs Oven Spring. Stopping ends the runs under way. They start again when the factory starts." Pressing it again closes them | AC-071, AC-004 |
| Restart | A version other than the running one is installed | "v0.1.0", then "Restart to run v0.2.0" | The button opens: "Oven Spring 0.2.0 is installed, but this repository still runs 0.1.0." and the restart sentences, for this repository's folder | AC-071, AC-004 |
| Unknown | The daemon has not answered | Nothing after the wordmark | - | - |

Nothing restarts or installs from the dashboard: a restart ends the runs under way, so the owner chooses when.

### Component: GoalBand

| State | Trigger | Display | Interaction / Recovery | Evidence |
|-------|---------|---------|------------------------|----------|
| Set | A goal exists | `color-raised` band under the header: "Goal" label (small, muted), the goal (lead), "Rewrite…" at the right | Rewrite → S-07 | AC-056 |
| Setup | Setup is not finished | Band absent; the goal is set as setup's last step | - | AC-002 |

### Component: GoalPage (S-07)

| State | Trigger | Display | Interaction / Recovery | Evidence |
|-------|---------|---------|------------------------|----------|
| Rewrite | A goal exists | Title "Rewrite the product goal"; group "What changes when you save": every run from then on receives it, including the running sprint's; the running sprint keeps its purpose and issues; the next sprint is proposed toward it; group "New goal": help line, textarea with the current text, "Save the new goal" (disabled until the text changes and is not empty), Cancel, a note saying why Save is disabled | Save stores it, returns to S-01, the band shows it | AC-056, AC-057 |
| Save failed | The API refused | The reason under the field; the text kept | Retry | AC-056 |

### Component: FactoryStatus

The page title of S-01 (page-title size, so the first line does not move between screens). Exactly one state, in this order; a halting state's title is in `color-fail`, a state waiting only on the owner in `color-accent`. Lines under the title are lead size; instructions appear only when something is the owner's to fix.

Lines that say where something reaches the owner, or where they answer it, follow the ways they chose (AC-029, AC-099; talk-with-the-factory prototype `where()` and `now()`):

| Placeholder | Slack only | Coding agent session only | Both |
|-------------|-----------|---------------------------|------|
| `<reach>` (it reaches you …) | in Slack | in your coding agent session | in Slack and in your coding agent session |
| `<answer>` (you answer, read or are asked …) | in Slack | in your coding agent session | in Slack or in your coding agent session |

With Slack chosen alone, every line reads as it does today.

| State | Trigger | Title | Lines | Evidence |
|-------|---------|-------|-------|----------|
| Lost contact | The dashboard's poll fails | The dashboard lost contact with the factory | Last contact <clock>. Everything below is as it was then. If the factory stopped, run `ovenspring start` in a terminal in this repository's folder. It opens a new dashboard tab | AC-043 |
| Paused | `HALT` exists | Paused | The cause and "Nothing new starts until you resume."; then a resume line for each chosen way, ending "once its cause is fixed." when there is a cause and "." when there is none: while Slack is chosen with a channel, "Resume with `@<bot name> !resume` in Slack", the bot's name as Slack shows it (the app manifest's name until Slack has said it); while Slack is chosen with a direct message, "Resume with `!resume` in your direct message with <bot name>", the same name; while the session is chosen, "Resume it from your coding agent session". With no way known: the cause and "Nothing new starts while the factory is paused.", with no resume line | AC-034, AC-037, AC-043 |
| Prerequisites missing | One or more | Partly on hold | "Steps that need these wait; everything else goes on." then one item per prerequisite: what (bold), how to fix and where (muted), a link to the setting that fixes it. Slack is a prerequisite only while it is chosen, so with only the session chosen this state never names Slack | AC-060, AC-099 |
| Service out of reach | GitHub, the tracker, or Slack while it is chosen, failing to answer | Can't reach <service> | Since <clock>; the factory tries again every 30 seconds; what waits; nothing to do unless it lasts | AC-062 |
| Settings not applied | `.ovenspring/config.toml` cannot be used while the factory runs | Settings not applied | The key and the reason; the factory goes on with the settings it last read without an error; change it in Settings or fix the file | AC-010 to AC-012 |
| Proposing | `sprint-plan` running | Proposing the first sprint (none ended yet) / Proposing the next sprint | The lead is choosing issues from the goal and the open issues on the tracker (their count); "The proposal will reach you `<reach>`." | AC-015, AC-029 |
| Waiting for an issue | The proposal held no issue | Waiting for an issue that serves the goal | "None of the <n> open issues on <tracker> moves the product toward the goal; the lead told you in Slack what is missing" (linked to its message when there is one) while Slack is chosen; without Slack, the sentence ends after "the goal." (prototype `now()` state "Waiting for an issue"); a new sprint is proposed once an issue opens or the owner rewrites the goal | AC-015, AC-099 |
| Proposal or review with the owner | Awaiting approval | Waiting for you | "No sprint runs until you answer the proposal `<answer>`." (proposal) / "Read the sprint review `<answer>`. Reply with what you think of the result, or close the sprint." | AC-016, AC-041 |
| A sprint step stopped | The lead is finding a way past a sprint step that could not finish | The lead is handling a problem with the sprint | "Nothing new starts until it is past. You are asked `<answer>` if the lead needs you." | AC-037, AC-029 |
| A sprint step waits for you | The owner is asked about a sprint step | Waiting for you | "The sprint goes on when you answer `<answer>`." | AC-037, AC-029 |
| Reviewing the sprint | Collecting facts, writing the review, checking agreements | Reviewing the sprint | Which of the three is under way; "The review then reaches you `<reach>`." ("The review reaches you `<reach>`." before the first of them) | AC-041 |
| Applying agreements | The agreements pull request is open, the factory merges, and GitHub requires no approving review | Merging the working agreements | They merge once their checks pass, and the next sprint is proposed then. Nothing is needed from you; "See the pull request ↗" | AC-042 |
| Agreements awaiting approval | The agreements pull request is open, the factory merges, and GitHub requires an approving review | Waiting for you | "Approve the working agreements and knowledge on GitHub. The factory then merges them and proposes the next sprint."; the pull request is an Approve on GitHub row under Waiting for you | AC-042 |
| Agreements with the owner | The agreements pull request is open and the owner merges (`merge.by = owner`) | Waiting for you | "Merge the working agreements and knowledge on GitHub. The next sprint is proposed once they are merged."; the pull request is a Merge on GitHub row under Waiting for you | AC-042 |
| Working | Otherwise | Working | "n issues in progress." — or, titled "Waiting for you" (accent), "Everything under way waits on you." when none is in progress and decisions wait | AC-043 |

A change of state is announced through a polite live region.

### Component: SprintLine

| State | Trigger | Display | Evidence |
|-------|---------|---------|----------|
| Running | A sprint runs | "Sprint" (muted), the purpose, "· n of m ended" (bold); m is every issue of the sprint, n those merged, closed, dropped, canceled or held | AC-043 |
| None | No sprint runs | "No sprint has run yet." before the first sprint; after one, "No sprint running. The last sprint ended <date, time>." and a link to Sprints. The In progress, Waiting to start and Done sections appear only while a sprint runs | - |

### Component: GlanceRow

One grid for every section of S-01: key (mono, muted) · title · phase · status · meta. Each issue appears in exactly one section. Rows are ordered by key within a section.

| Section | Phase | Status | Meta | Interaction | Evidence |
|---------|-------|--------|------|-------------|----------|
| Waiting for you | - | As in Decision status below; sprint decisions have no key and are titled by the sprint's purpose; the agreements pull request the owner merges is titled "Working agreements and knowledge" | - | Key and title → S-02 | AC-029, AC-030, AC-049 |
| In progress | Phase word (muted) | Activity; "Addressing <review> feedback" in normal styling while the lead addresses outstanding review findings; ▲ Problem: <cause> in `color-fail`; On hold (paused) muted | Duration | Activity with a running run → D-01 (for "Addressing <review> feedback", the lead's running run only; none before it starts); key and title → S-02 | AC-043 |
| Waiting to start | - | Reason (muted), a dependency's key links to it | - | → S-02 | AC-030 |
| Done | - | Outcome (Merged in text colour, the others muted) | Clock time, with the date for an earlier day | → S-02 | AC-041 |

**Decision status** (Waiting for you; talk-with-the-factory prototype `now()`, its decision row, which this table replaces where they differ). Two things decide it, each on its own: whether the wait has a recorded link to its Slack message (the wait's `link`; a message can be delivered without one), whatever ways are chosen now, since a request keeps the message it was asked in after Slack is removed (AC-049, AC-068); and where the owner answers, from the ways chosen now, since an answer in Slack counts only while Slack is chosen (AC-032, AC-096). A link to the message names where it leads; it says to answer in Slack only while Slack is chosen. While Slack is chosen, a message delivered in a place other than the one saved now counts as not delivered here, in IssueNow and on S-06, until the wait's message in the current place is delivered (Slack Messages, Moving between places; AC-049, AC-109).

| Ways chosen now | The wait | Status |
|-----------------|----------|--------|
| Any | Merge on GitHub, Approve on GitHub | "● <action> ↗" (accent), opening the pull request in a new tab |
| Slack only | Message link recorded | "● <action> ↗" (accent), opening the message in a new tab |
| Slack only | Delivered, no link recorded | "● <action>" (accent, not a link), then " · in Slack" (muted) |
| Slack only | Not delivered | "<action> · not in Slack yet" (muted) |
| Both | Message link recorded | "● <action> ↗" (accent, opening the message), then " · or in your coding agent session" (muted) |
| Both | Delivered, no link recorded | "● <action>" (accent, not a link), then " · in Slack or in your coding agent session" (muted) |
| Both | Not delivered | "● <action>" (accent, not a link), then " · in your coding agent session" (muted) |
| Coding agent session only | Message link recorded | "● <action>" (accent, not a link), then " · in your coding agent session" (muted), then " · Slack message ↗" (muted link, opening the message in a new tab) |
| Coding agent session only | No link recorded | "● <action>" (accent, not a link), then " · in your coding agent session" (muted) |

Empty sections: "Nothing is in progress." and "No issue has ended yet."; Waiting for you and Waiting to start are omitted when empty. At widths below 960px a row is key and title on the first line, then phase · status · meta under the title; five columns leave a title too little room there.

### Component: IssueNow (S-02)

| State | Display | Evidence |
|-------|---------|----------|
| In progress | "<Who> <activity sentence> · for <duration>" and "follow" when a run is under way; "GitHub won't merge it yet." and "See why on the pull request ↗" while GitHub blocks the merge; "Lead is addressing <review> feedback · for <duration>" and "follow" while the lead addresses outstanding review findings in its running run, or "Addressing <review> feedback · for <duration>" with no one named and no "follow" before that run starts (normal styling); "The lead is handling a problem: <cause>" (`color-fail`) during any other exception; "· on hold while the factory is paused" while paused | AC-044 |
| Waiting for you | "Waiting for you: <action>", then by the same two things as GlanceRow's Decision status: "Open the pull request ↗" for Merge on GitHub. While Slack is chosen: "Answer in Slack ↗" when a message link is recorded, or "Answer in Slack." (muted) when the message was delivered with no link, either followed by " · or in your coding agent session" (muted) when both are chosen; with no message delivered, "Answer in your coding agent session." (muted) when both are chosen, and nothing more with Slack only. With the session only: "Answer in your coding agent session." (muted), followed by " · Slack message ↗" (muted link) when a message link is recorded | AC-049, AC-029, AC-032 |
| Waiting to start | The reason: "Starts after <KEY> merges." ("Starts after <KEY> and <KEY> merge." for several), or "Starts when <KEY> (or one of <KEYS>) ends, because Settings limits how many issues run at once." with Settings linked | AC-030 |
| Done | "<Outcome> at <clock>.", with ": <the owner's words>" when the owner canceled it with words | AC-041 |

### Component: CancelPanel (S-02)

Opened by "Cancel issue…", a plain button at the end of the title's line (under the title, at its start, below 760px), shown while the issue has not ended, or ended held. It cancels the whole issue, so it sits with the page's header, away from the links (which only lead elsewhere) and from routine actions such as follow and the download. The panel opens under the header, aligned with the button and about 62 characters wide (the field fills it), before the issue's Now line; only its final button, "Cancel the issue", is drawn in `color-fail`. Closing it keeps what was typed and a request already sent, so reopening it before the page shows the issue ended does not send it again. On an issue that ended, the button is not shown: nothing is left to stop, and the Now line says how it ended.

| State | Display | Evidence |
|-------|---------|----------|
| Open | "The factory stops work on it, closes its pull request (the branch stays) and marks it canceled on <tracker>.", the field "Why (optional)" with "Shown on <tracker>.", and "Cancel the issue" | AC-067 |
| Sent | "Canceled. The work stops within seconds." beside the disabled button; the page shows the issue as Canceled by you on the next poll | AC-067 |
| Failed | "Canceling failed. Try again." | AC-067 |

### Component: PhaseItem

| State | Display | Evidence |
|-------|---------|----------|
| Done | Phase name (subgroup size), "done · <start>–<end>", "n runs" collapsed | AC-044 |
| Now | Phase name (accent), "now · from <clock>", its runs listed oldest first (RunLine), the running one last with "follow", then a muted "Next: <what follows in the phase>"; what the issue is doing and for how long is said once, above the path | AC-044 |
| Ahead | Phase name, "ahead", one sentence of what the phase holds (also for an issue waiting to start; why it waits is said once, above the path) | AC-044 |
| Skipped | Phase name, "skipped", why (a small change goes straight to building; "Not needed: you canceled the issue." after a cancel; not needed after a close) | AC-018 |

A phase lists each step once: a design-phase step's preparation turn (whether to ask the owner anything first) is left out once it ended normally, while its span still counts it. One running or failed stays listed, to be followed or opened. "n runs" in Runs and cost counts every run.

### Component: RunLine

The time (mono): `<start>–<end>` on S-02; on S-04 the end time (`<start>–` while running) and the issue's key · "<Role> <what it did>", "· for <duration>" while running, and "→ <result>" (`color-ok` for pass, `color-fail` for a failure, muted otherwise) · "open run" (or "follow" while running).

A preparation turn reads by what it came to, before the step it prepares: "Lead asked you a question before reading the code", "found nothing to ask you before…", "told you something before…"; "is checking whether to ask you anything before…" while it runs, and "checked whether to ask you anything before…" when it failed.

### Component: RunPanel (D-01)

| State | Trigger | Display | Evidence |
|-------|---------|---------|----------|
| Running | The run has not ended | Agent · model · effort; started; running for; "Known when it ends" for cost; "What the agent has said so far": its messages in order | AC-045 |
| Ended | The run ended | Agent · model · effort; started; took; result; cost, or "Not known"; "What the agent said last" | AC-045 |
| Failed | The run failed | Result in `color-fail`; "Why": the failure as the CLI reported it and what the factory did (ran it again, paused) | AC-037 |
| Any | - | "Open the full log ↗": the raw output in a new tab | AC-045 |
| Could not be read | The API failed | "This run could not be read." | - |

Escape and the Close button close the panel; focus moves into the panel when it opens.

### Component: ActivityFilters and lists (S-04)

Sprint: this sprint, each ended sprint, All sprints. Issue: All issues, then the selected sprint's issues, for this sprint or an ended one. "Under way": runs not ended. "Earlier": ended runs, newest first, under an hour heading ("14:00"). Empty: "Nothing is running for this filter." / "Nothing has happened yet." Only agent runs are listed.

### Component: Contact

Shared by every page that polls (S-02, S-04, S-08 and the others that use it). Its lost-contact line is two sentences, as the events prototype words it and as Copy on Screen asks: "The dashboard lost contact with the factory. This page is as it was at <clock>." The not-yet-read line is unchanged. Now keeps its own FactoryStatus wording.

### Component: EventsPage (S-08)

Page title "Events", then the muted intro "Everything the factory recorded, newest first." Two groups follow: "Errors now" (ErrorsNow), then "What the factory did" (EventFilters and the list). The page lists every line of `events.jsonl` except an error's repeats, which are folded: a repeat that concerns the same issue (or no issue) and records the same cause as an earlier line of the same error raises that line's count and last time instead of adding a line. A repeat on another issue, or with another cause, gets its own line, so every failure's time, issue key and cause stays readable and the Issue filter finds it (AC-072, AC-076, AC-078). An error has one start line, its first failure; its other lines are Error repeat lines (EventLine). Agent runs stay on S-04 and are not listed here. The page polls like S-04 and keeps the last answer when the factory does not answer.

| State | Trigger | Display | Interaction / Recovery | Evidence |
|-------|---------|---------|------------------------|----------|
| Listed | Events exist and some match the filters | Lines under day headings, newest first; the first 15 matching lines, then "Show older events" when more match | "Show older events" shows the next 50 older matching lines; a changed filter shows the first 15 again | AC-076; events prototype `viewEvents` |
| All shown | Every matching line is shown and no filter narrows the list | "That is everything the factory has recorded." after the last line | - | events prototype |
| Filtered to nothing | Events exist and none matches | "No event matches this filter." | Change a filter | events prototype |
| Nothing recorded | `events.jsonl` is missing or empty | "Nothing has been recorded yet."; ErrorsNow "Nothing is wrong now." | - | events prototype situation "Nothing recorded yet" |
| Unreadable | The server answered that it could not read the events | "The events could not be read. The dashboard tries again in a few seconds." in place of the list; ErrorsNow "Not known while the events cannot be read." | The next poll reads again | events prototype situation "The events could not be read" |
| Lost contact | The poll fails after an earlier answer | Contact's lost-contact line above the title; the page as last read | The next poll that answers removes the line | events prototype situation "Dashboard lost contact"; Contact |
| Not read yet | The poll fails before any answer | Contact's not-yet-read line ("These events could not be read: …"); nothing else under the title | The next poll that answers shows the page | Contact |

New lines that arrive while the page is open appear at the top under their day; the lines already shown stay shown.

### Component: ErrorsNow

Group heading "Errors now". It lists every error that has started and not cleared, oldest start first, whatever the filters say.

| State | Trigger | Display | Interaction / Recovery | Evidence |
|-------|---------|---------|------------------------|----------|
| Errors going on | One or more errors have not cleared | One item each: the error's name (`color-fail`, weight 600), then muted "since <time>, first on <KEY>. <n> times, last at <time>." ("first on <KEY>" only when the first failure concerned an issue; "<n> times, last at <time>." only when n > 1); under it, the error's what-to-do line (small) | The key → S-02 when the factory has a record of the issue (plain text otherwise, as in EventLine); a Settings link → S-05 Connections | AC-077; events prototype `OPEN` |
| Nothing wrong | No error is open | "Nothing is wrong now." | - | events prototype |
| Notices off | Slack is chosen and error notices are off (the note speaks of Slack's messages, so it is not shown without Slack; the session's status line then shows no errors, and the Error notices row in Connections turns them back on) | Above the items or the empty line: "Error notices are off, so Slack tells you nothing about these." and "Turn them on in Settings" (→ S-05 Connections) | Link | AC-078, AC-099; events prototype situation "Error notices turned off" |
| Unknown | The events cannot be read | "Not known while the events cannot be read." | - | events prototype |

### Component: EventFilters

Two labelled selects kept in the URL's query, reusing how Activity (S-04) keeps and reads its filters. Their layout and spacing are the events prototype's `.filters`: the two controls side by side, each label beside its select, wrapping onto a second row when they do not fit (gaps 10px between rows and 16px between controls); not Activity's label-and-control grid. They narrow the list only; ErrorsNow is not narrowed.

- **Show**: "Everything" (default); "Errors and when they cleared" (Error started, Error repeat and Error cleared lines); "The issue filter's drops and failures" (drop lines, and the issue filter's Error started, Error repeat and Error cleared lines), so every recorded filter failure stays listed with its key and cause (AC-072, AC-076).
- **Issue**: "All issues" (default), then each issue key that appears in the events, the one with the latest line first, with its title after it; the bare key when the title is not known. A line matches when it concerns that issue.

### Component: EventLine

One grid per line: clock (mono, muted) · subject · sentence. The subject is:

- the issue key linking to S-02 when the factory has a record of that issue; the key as plain text (mono) when it has none, as for an issue the filter dropped before the factory ever took it in, since S-02 has nothing to show for it (`crates/server/src/api.rs`, `get_issue` answers 404);
- "Sprint" when the event concerns a sprint and no issue. Its accessible name and tooltip are "Sprint: <the sprint's purpose>" when the sprint's record holds a purpose, and "Sprint begun <date, clock>" otherwise, the time read from the sprint's ID, which is when it was begun (`crates/daemon/src/sprint.rs`, `maybe_begin_sprint`), so a `sprint-begun` line recorded before any purpose exists still names its sprint and two sprint lines tell their sprints apart. When S-03 lists the sprint, the subject links to that sprint's own place there (`/sprints#sprint-<id>`: the "This sprint" group for the current sprint, the sprint's SprintRow for an ended one), scrolled into view; S-03 gives each sprint it lists that anchor. A sprint S-03 does not list (one not yet approved, `crates/daemon/src/overview.rs`) is plain text, not a link, as for an issue key with no factory record, since no page shows it; being plain text, it shows its name ("Sprint: <purpose>" or "Sprint begun <date, clock>") as its visible text, wrapping inside the subject column, rather than only in a tooltip, so every owner reads which sprint it is without hovering or focusing it (AC-048, AC-076);
- blank when the event concerns the whole factory. An event concerns an issue or a sprint when it records one, directly or through the work item it names; the Design Doc settles how each kind is attributed.

| State | Trigger | Display | Evidence |
|-------|---------|---------|----------|
| Plain | Any event that is not an error's start or clear | The event's sentence (Vocabulary, Events) | AC-076 |
| Error started | The first failure of an error | "Error" (`color-fail`, weight 600), then the start sentence. Second line (muted): "Happened <n> times so far, last at <time>." while it is open, "Happened <n> times, last at <time>." once cleared, only when n > 1; then whether the owner was told | AC-077 |
| Error repeat | A failure of an open error on another issue, or with another cause, than its earlier lines | "Error" as above, then the start sentence with this failure's issue key and cause. Second line: the count as above when n > 1, then "Same error as at <time of its start line>, so no new message." | AC-072, AC-077 |
| Error cleared | The operation next succeeded | "Cleared" (`color-ok`, weight 600), then the clear sentence; second line: whether the owner was told | AC-077 |
| Told | A start or clear line whose message Slack accepted (M-13, M-14, or M-08 for an error that paused the factory) | "You were told in Slack."; "You were told in Slack at <time>." when it was accepted later than the line | AC-077 |
| Not told yet | Slack is chosen, notices are on, and the message has not been posted yet | "Not told yet." | AC-077; Slack Messages, delivery |
| Slack did not confirm | Slack refused the message, or its answer was lost; the message is not posted again | "Not told: Slack did not confirm the message." | AC-077; Slack Messages, delivery |
| Not told, notices off | A start or clear line while notices were off, or notices were turned off while its message waited | "Not told: error notices are off." | AC-078 |
| No notice | A start or clear line while Slack was not chosen | No told line: no notice was due, so nothing is said about one | AC-077, AC-099 |
| Drop | The issue filter dropped an issue | "The issue filter dropped <KEY>: “<reason>”"; second line: a link that opens the recorded URL in a new tab, named after that URL's tracker ("Linear issue ↗" for a linear.app address, "GitHub issue ↗" for a github.com address, "Tracker issue ↗" otherwise), so a drop recorded before a tracker switch still names what it opens | AC-072 |

The Error and Cleared words carry the meaning; colour only adds to them. Below 620px the grid is clock · one column, and the subject sits above the sentence.

### Interaction Definition (S-08)

| Criterion ID | EARS Condition | User Action | System Response | State Transition | Error Handling |
|-------|---------------|-------------|-----------------|-----------------|----------------|
| AC-076 | When the owner opens Events | Header "Events" | The newest 15 lines under day headings, ErrorsNow above | - → Listed / Nothing recorded | Unreadable or Lost contact as above |
| AC-076 | When more lines match than are shown | "Show older events" | The next 50 older matching lines appear below | Listed → Listed / All shown | - |
| AC-072, AC-076 | When the owner chooses "The issue filter's drops and failures" | Show select | Only drops, every filter failure line (start and repeat) and their clears are listed; the URL keeps the choice | Listed → Listed / Filtered to nothing | - |
| AC-076 | When the owner chooses an issue | Issue select | Only lines concerning it are listed | Listed → Listed / Filtered to nothing | - |
| AC-077 | While an error lasts | - | A repeat raises the count and last time on its line (same issue and cause) or adds an Error repeat line (another issue or cause); ErrorsNow's count and last time rise either way; no message is sent | - | - |
| AC-077, AC-072 | When the owner removes the failing filter command | Settings | A Cleared line "The issue filter was removed." appears; the error leaves ErrorsNow; its earlier lines stay | Errors going on → Nothing wrong when it was the last | - |
| AC-077 | When the error clears | - | A Cleared line appears at the top; the error leaves ErrorsNow | Errors going on → Nothing wrong when it was the last | - |

### Component: DownloadPanel

| State | Trigger | Display | Evidence |
|-------|---------|---------|----------|
| Collapsed | Default | "▸ Download this sprint's / this issue's records" | AC-046 |
| Open | Activate | What the file is (one JSONL file of every record, for an agent or an audit, secrets masked) and "Download (.jsonl)" | AC-046, AC-047 |
| Preparing | Download | "Preparing…", button disabled | AC-046 |
| Failed | The export failed | "The download failed. Try again." | AC-046 |

### Component: SprintCost

"Cost so far, by role": one line per role that ran: "<n> runs on <CLI> · $<sum>" or "no known cost"; then "Costs are at API prices, from the tokens each run used, whatever plan you pay for the CLIs on."

### Component: SprintRow (ended)

Summary: "▸ <date range>", the purpose, "<n> of <m> key results met". Open: each key result Met / Not met (ok / fail colour) with its evidence; the counts merged, dropped and held; working agreements changed; runs and cost with what it covers; DownloadPanel.

### Component: SettingRow

Label (bold) with one line of what it changes (muted) · the whole current value (wraps) · "Change". Editing opens the form below the row, at the item edge: each field with what to enter and where to get it; Save ("Check and save" where the backend checks the connection) and Cancel; when it applies. One row edits at a time; leaving with an unsaved change discards it and says so. A refused save shows the reason under the field.

| Section | Rows |
|---------|------|
| Connections | GitHub (repository, acting account, "Connected when last saved"); Issue tracker (Linear team or GitHub Issues; Filter command, empty for no filter, summarized as "Issues filtered by <command>" or "No filter command"; Sub-issue depth, a whole number, 1 until set, hinted "1 takes each top issue as one piece of work. A larger number takes the sub-issues your team split it into, down to that level; anything split deeper is taken at that level. 1 or more.", summarized as "Top issues only; their sub-issues are left alone" at 1 or "Sub-issues taken down to level <N>" above it; a value that is not a whole number from 1 to 4294967295 is refused under the field with "Enter a whole number from 1 to 4294967295.", and 0 with "Enter 1 or more."); How you talk with the factory (WaysRow); Slack (SlackRow), shown only while Slack is chosen; Error notices (ErrorNoticesRow), shown for every choice; Who the factory answers (OwnersRow). In that order (talk-with-the-factory prototype `connections()`). A saved token or key shows as "Saved, ending in" its last four characters, with Replace; its field opens only on Replace, with "Keep the saved one" to go back. A saved GitHub token is replaced, not removed |
| Agents | Roles (RoleBlock per role); Permission mode (Auto default, Bypass with its warning); MCP servers agents may use (where each is defined; a server that reaches GitHub, the tracker or Slack warns); Working agreements folder and Knowledge folder (each a folder in the repository git tracks, `.ovenspring/agreements` and `.ovenspring/knowledge` by default; AC-070) |
| Merging | Base branch; Who merges (the hint of "You": "The factory tells you when a pull request is ready.", in the form and in the closed row, since it reaches the owner in each chosen way, AC-027); Always held for you (fixed, no Change; what-line "Whatever you set below, these wait for your approval before the factory merges.", AC-029); Changes a person reviews (PersonReviewsRow; AC-069); Review bots; Also held when a pull request changes these files (one row per category: Schema changes, External connections, Infrastructure, CI changes, External contracts), last, so its heading groups only its rows |
| Safety and limits | Denied commands (the always-denied list shown above the owner's); Issues at once; Round limits (review rounds, CI fixes; "no limit"); Escalation (the number, or "off"; its line under the name: "The lead asks you when the same work is sent back this many times."; the field's hint: "1 or more. Empty to turn it off."; AC-083) |
| Running the product | The section's intro names what the copies are for without Slack: "Each issue runs its own copy of the product, for agents to check their changes and for the preview you can start before approving a merge. Each copy gets its own port (`$PORT`) and data folder." (AC-031, AC-095). The row "Commands": "Prepare: / Start: / Ready when this answers:" or "Nothing to run." with the reason; Change offers the same choice as setup, and "Check and save" starts the product once before saving |
| Messages | (Not built in this release: see Open Items) |

### Component: ErrorNoticesRow

A SettingRow in Connections, after Slack's place and before Who the factory answers, shown for every choice of ways, since the setting governs both Slack's notices and the errors the coding agent session shows (AC-078, AC-099, AC-102). Its saved value is kept whichever ways are chosen. Label "Error notices". Change opens a RadioGroup with its legend "Error notices" visible. Each text names what notices do in each chosen way, Slack's sentence first; with both chosen, the Slack sentence, a space, then the session sentence:

| Text | Slack chosen | Session chosen |
|------|--------------|----------------|
| what-line | "A message in Slack when an error starts and when it clears." | "Your coding agent session shows each error while it lasts." |
| **On** (default) hint | "One message when an error starts and one when it clears, however often it repeats in between." | "Your coding agent session shows each error while it lasts." |
| **Off** hint | "No messages about errors." | "Your coding agent session shows no errors." |

The Off hint then ends with " The Events page still shows every error." With only Slack chosen the texts are the owner's own words (`sources/answers/GH-9-prototype-14.md`), used as written. The buttons are Save and Cancel, with "Applies at once." Saving checks no connection, so the owner can turn notices off while Slack itself fails.

| State | Trigger | Display | Interaction / Recovery | Evidence |
|-------|---------|---------|------------------------|----------|
| On | The setting is on or was never set | "**On**" | Change | AC-078 |
| Off | The setting is off | "**Off**. Errors still show on Events." with "Events" linking to S-08 | Change; the link | AC-078 |
| Editing | Change | The RadioGroup with the current value checked; focus on the checked radio | Save stores it and closes the form; Cancel closes it unchanged | AC-078; SettingRow |
| Save refused | The server refused | The reason under the radios; the choice kept | Save again | SettingRow |

Turning notices off or on is recorded as an event: "Settings changed: Error notices are now off." / "… now on."

### Component: WaysChoice

How the owner talks with the factory, as one choice of two equal ways, at least one of them (AC-092, AC-098). Setup's Connect and Settings' WaysRow use the same control (talk-with-the-factory prototype `waysChoice()`). It is a fieldset with the legend "How you talk with the factory" (visually hidden in Setup, where the block's heading already names it; visible in Settings), described by its hint and, after a refused submit, by its error. The words are the owner's own (`sources/answers/GH-140-prototype-113.md`, `-114.md`) and are used as written:

- Hint: "Choose one or both. Your decisions reach you in each, and you can answer in either."
- **Slack**, with its note "Decisions arrive as messages you answer in place."
- **Your coding agent session**, with its note "Read, answer and approve in your coding agent session. Its status line shows when the factory is waiting for you."
- Under the checked session: "Register Oven Spring’s MCP server and status line in your CLI. See Answering from your coding agent session." The link opens `https://github.com/shinpr/ovenspring/blob/v<running version>/docs/GUIDE.md#answering-from-your-coding-agent-session` in a new tab, `<running version>` being the version AppHeader shows, so the guide's steps match the binary that runs. Until the dashboard knows the running version (AppHeader's Unknown state), "Answering from your coding agent session" is plain text, not a link.
- Under the checked Slack: what the place asks for (Setup: Slack's how-to, fields and check result; Settings: WaysRow's Slack part).
- Error, under the options: "Choose Slack, your coding agent session, or both."

The options are checkboxes, Slack first. What follows an option shows directly beneath it, and only while it is checked.

| State | Trigger | Display | Interaction / Recovery | Source |
|-------|---------|---------|------------------------|--------|
| None chosen | Setup opens with no saved choice, or the owner unchecks both | Both unchecked; nothing under them | Check one | AC-098; prototype `setup.ways` |
| Slack chosen | Slack checked | Slack's part under it | Uncheck; fill in Slack's part | AC-012, AC-098 |
| Session chosen | Session checked | The registration line under it | Uncheck; the guide link | AC-093, AC-098 |
| Both chosen | Both checked | Both parts, each under its own option | Uncheck either | AC-098 |
| Refused, none chosen | Continue or Save with both unchecked | The error under the options, linked to the fieldset as its description | Check one; the error goes at the next submit | AC-098 |

Checking or unchecking keeps focus on that checkbox.

### Component: WaysRow

A SettingRow in Connections, after Issue tracker and before Slack. It replaces the "Coding agent session" on/off row: the session is now one of the two ways. Label "How you talk with the factory", what-line "Every decision that is yours reaches you in each way you choose." The summary has one line per chosen way: "**Slack**", and "**Your coding agent session**". A configuration saved before this choice existed shows Slack chosen, and the session chosen when it was turned on (AC-092).

Change opens WaysChoice with the saved ways checked and focuses its first checkbox. What shows under a checked Slack, and the buttons, depend on the draft (prototype `waysEditor()`):

| Draft | Under Slack | Buttons and note |
|-------|-------------|------------------|
| Slack stays as saved (kept, or still unchosen), whatever happens to the session | Nothing; the Slack row changes the connection | Save, Cancel, "Applies at once." |
| Slack added, with a connection kept from when it was last chosen | "The Slack connection you used before is kept, with its members. It is checked again when you save." Then the Slack row's fields with their saved values, as its editor shows them: SlackPlaceChoice with the saved place, the bot token and the app-level token each "Saved, ending in" its last four characters with Replace (the field opens on Replace, with "Keep the saved one"), and by the drafted place: with a channel, the channel ID and the saved Slack members as OwnersRow's members editor shows them ("Slack member IDs, one per line", with its hint); with a direct message, DmPerson (the one-member field) holding the saved member when one is saved. Choosing a place other than the saved one shows SlackRow's update block for it, and the bot token field opens as on Replace for the new token the block asks for. Saved as they are, nothing new is asked for; a value the check refuses is replaced here, because OwnersRow's Change is not shown until Slack is saved as chosen. A member the check refuses is replaced in the members field with a channel, and in DmPerson with a direct message, where any member can be entered | Check and save, Cancel, "Checked before saving. Applies at once." |
| Slack added, with no saved connection | Slack's part as in Setup's Connect: SlackPlaceChoice (a channel first), the how-to and the fields for the place chosen (bot token, app-level token, channel ID with a channel, your Slack member ID), with its check result line | Check and save, Cancel, "Checked before saving. Applies at once." |

Removing Slack keeps its place, channel, tokens, members and the Error notices setting, so adding it back asks for nothing new. Adding it back with a place or direct-message member other than where a waiting message was delivered moves that wait as Slack Messages, Moving between places, describes; while that is the case, the buttons' note is followed by SlackRow's moving sentence. "Check and save" checks the Slack connection before saving, with SettingRow's "Checking…" while it runs.

| State | Trigger | Display | Interaction / Recovery | Source |
|-------|---------|---------|------------------------|--------|
| Closed | Default | The summary lines | Change | AC-098 |
| Editing | Change | WaysChoice with the saved ways; the table above | Save or Check and save stores it, closes the form and focuses Change; Cancel closes it unchanged and focuses Change | AC-098; SettingRow |
| Refused, none chosen | Save with neither way | WaysChoice's error; focus on the first checkbox | Check one, save again | AC-098 |
| Refused, Slack fields missing | Check and save with an empty Slack field | Each empty field's message under it ("Enter the bot token.", "Enter the app-level token.", "Enter the channel ID." with a channel, "Enter your Slack member ID." in the new connection, "Enter a Slack member ID." in DmPerson); focus on the first invalid field | Fill it in, save again | AC-012, AC-105, AC-106; prototype `saveWays()` |
| Refused by the check or the server | Slack's check failed, or the server refused | The reason under the field it names, or under the buttons, as SettingRow shows a refusal; the draft kept. With a kept connection, a refused token's field opens as on Replace, so the owner enters the new one there; a member the check refuses ("Slack has no member <ID> (…)") shows under the members field or DmPerson, and is corrected there as the table above says. Nothing is saved: the ways stay as they were | Fix it, save again | AC-012, AC-060, AC-098, AC-106; SettingRow |

Saving a changed choice is recorded as an event: "Settings changed: How you talk with the factory was changed." (the Settings label of the key the Design Doc stores the choice under, in Vocabulary, Events).

The Connections rows that follow the choice:

- **Slack** shows only while Slack is chosen. See SlackRow.
- **Error notices** shows for every choice; its texts follow the chosen ways (see ErrorNoticesRow).
- **Who the factory answers**: see OwnersRow.

### Component: SlackPlaceChoice

Where in Slack the factory talks with the owner: in one channel, or in a direct message between the owner and the factory's Slack app (AC-105). Setup's Slack part, SlackRow's editor and WaysRow's Slack part use the same control, first in Slack's part, above the how-to and the fields (slack-direct-message prototype `placeChoice()`). It is a RadioGroup with its legend visible, "Where in Slack the factory talks with you", and the hint "The Slack app asks only for the permissions this choice needs." The options' notes are the owner's own words (`sources/answers/GH-146-prototype-130.md`), used as written:

- **In a channel**, with its note "Others in the channel can read along."
- **In a direct message with the app**, with its note "Only you and the app see it. The factory talks with one Slack member there."

| State | Trigger | Display | Interaction / Recovery | Source |
|-------|---------|---------|------------------------|--------|
| Channel | Setup opens; or a channel is saved, which includes every configuration saved before this choice existed | "In a channel" checked; Slack's part shows the channel's how-to and fields | Choose the other option | AC-105, AC-107; GH-146 Preferences (0.7.2 setups stay as they are) |
| Direct message | The owner chooses it, or it is saved | "In a direct message with the app" checked; Slack's part shows the direct message's how-to and fields | Choose the other option | AC-105 |

Choosing an option keeps focus on its radio while the part under it changes. A choice needs no error state: one option is always checked.

What follows the place, in every place that shows Slack's part:

| Element | In a channel | In a direct message | Source |
|---------|--------------|---------------------|--------|
| The how-to's first step | "… paste this app's manifest for a channel: copy the manifest" | "… paste this app's manifest for a direct message: copy the manifest" | AC-107; `slackHow()` |
| What "copy the manifest" copies | The channel's manifest, the permissions of Oven Spring 0.7.2 exactly | The direct message's manifest, its permissions and no channel permission | AC-107 |
| The how-to's last step | "Invite the app to the channel the factory will use." | None | AC-105; `slackHow()` |
| Channel ID field | Shown, as today | Not shown, and nothing about it is listed as missing | AC-105; `fieldsFor()` |
| "Your Slack member ID" hint | "Your profile → ⋯ → Copy member ID (starts with U). Only you can approve in Slack until you add others in Settings." (as today) | "Your profile → ⋯ → Copy member ID (starts with U). The factory talks with you in a direct message with the app." | AC-106; prototype `FIELDS.owner.hint` |
| The check, once its values are in | Bot token, app-level token, channel ID and member ID | Bot token, app-level token and member ID | AC-060, AC-105 |
| The check's ✓ line | As today | "Connected as **<bot name>**. It talks with **<the member's name>** in a direct message." (the names Slack gives) | AC-060; `checkResult()` |
| The check's ✗ line when the app cannot reach the place (not invited to the channel; no permission for a direct message) | As today ("The app is not in channel <C>; invite it there.") | "The app cannot message you directly. Paste the manifest for a direct message into the app and reinstall it." with "Check again" | AC-060, AC-107; `checkResult()` |
| The check's ✗ line when the bot token still holds a channel permission the direct message's manifest does not ask for | None: the channel's check is as today | Under the bot token: "This token still has the app's channel permissions. Slack keeps them until the app is removed: remove the app from your workspace, install it again and enter the new bot token." | AC-107; Slack keeps a removed scope on an existing token until it is revoked or the app is uninstalled (Slack's app distribution docs, "Scopes") |

The check's other refusals (a token, the member, the app-level token) read and show where they do today. A refusal that names no field shows on the check's result line in Setup, and on the status line above the buttons in Settings. The manifest's "Copied." confirmation is the one Setup has today (a polite live region beside the link).

### Component: SlackRow

The Slack SettingRow in Connections, shown only while Slack is chosen. What-line "Where decisions reach you in Slack, and where you talk with the lead." (slack-direct-message prototype `slackSummary()`, `slackEditor()`).

Summary lines: "Channel `<channel ID>`" with a channel, or "Direct message with `<member ID>`" with a direct message; then "Bot token and app-level token set" (or "A token is missing") and "Connected when last saved", as today.

Change opens the editor: SlackPlaceChoice with the saved place; while the drafted place differs from the saved one, the update block; then the Channel ID field (hint "At the bottom of the channel's details (starts with C). Invite the app to the channel first.", holding the saved channel when one is saved, otherwise empty) with a channel, or DmPerson with a direct message; then the two token fields, unchanged. The buttons are "Check and save" and Cancel, with the note "Checked before saving. Applies at once.", followed while the place changes by "What waits for you moves to <the new place>, and nothing more is posted in <the former place>.", where a place is "the channel" or "the direct message" (AC-109).

The update block, for the place drafted (AC-107): "**Update the Slack app first.** It needs the permissions for a direct message:" (or "for a channel:"), then the steps "Copy this app's manifest for a direct message: copy the manifest" (or "for a channel"), "In your Slack app's settings, open App Manifest, paste it over the old one and save.", "Remove the app from your workspace, then install it again. Slack keeps the permissions it gave the app until it is removed.", and "Enter the new bot token below. The app-level token stays the same." While the block shows, the bot token field opens as on Replace, so it asks for the new token. The app-level token keeps its saved value, and a refusal of it shows under its own field as it does today. The guide says where Slack removes and installs the app (Guide topics).

| State | Trigger | Display | Interaction / Recovery | Source |
|-------|---------|---------|------------------------|--------|
| Closed, channel | A channel saved | The summary with "Channel `<ID>`" | Change | AC-105 |
| Closed, direct message | A direct message saved | The summary with "Direct message with `<member ID>`" | Change | AC-105, AC-106 |
| Editing, place unchanged | Change | The editor for the saved place, no update block, the applies note alone; focus on the checked radio | Check and save, Cancel | SettingRow |
| Editing, place changes | The owner chooses the other place | The update block, the fields for the drafted place, and the applies note with its moving sentence | Copy the manifest; Check and save; Cancel | AC-107, AC-109 |
| Refused, channel missing | Check and save with a channel and an empty Channel ID | "Enter the channel ID." under the field; focus on it | Fill it in, save again | AC-105 |
| Refused, member missing | Check and save with a direct message and DmPerson empty | DmPerson's error; focus on it | Enter one, save again | AC-106 |
| Refused by the check or the server | Slack's check failed (the app not yet updated for the place among them), or the server refused | The reason under the field it names, or on the status line above the buttons; the draft kept | Fix it (update the manifest, remove and install the app again, enter the new bot token; or enter another member in DmPerson), save again in the same form. Nothing is saved: the place, the member and the tokens stay as they were | AC-060, AC-107; SettingRow |
| Saved | The check passed | The form closes and Change is focused; the summary shows the new place; with a direct message, Who the factory answers shows only the member DmPerson held | - | AC-105, AC-106, AC-109 |

Saving is recorded as a settings change, named by the Settings label of the key the Design Doc stores the place under (Vocabulary, Events): under `slack`, "Settings changed: Slack was changed."; a key of its own gets a label naming the place ("Where in Slack the factory talks with you"). With a direct message and several members before, Who the factory answers' change is recorded as well.

### Component: DmPerson

Who the factory talks with in the direct message, wherever Slack's part is edited with a direct message drafted: SlackRow's editor and WaysRow's kept connection. It is exactly one Slack owner (AC-106; the owner's answer in `sources/answers/GH-146-spec-127.md`, "(a) One owner."). It is one field, "Slack member ID": OwnersRow's one-member field, which takes the member together with the tokens being saved. The owner can then enter a member Slack accepts using the bot token they have just entered. Updating the app for a direct message removes the app, and with it the saved token, so Who the factory answers, which checks the saved token, cannot take the member then (`crates/server/src/settings.rs`, `save` and `check_connection`). This departs from the prototype's `dmPerson()`, which shows the saved member as a sentence, or a choice among several saved members, and sends the owner to Who the factory answers to change it.

The field's hint: "The one person the factory talks with in the direct message (starts with U). Only this member is answered in Slack and can approve there." When Who the factory answers holds several members, the hint adds "Who the factory answers now holds `<ID>`, `<ID>`; saving keeps only this one." (the IDs mono).

| State | Trigger | Display | Interaction / Recovery | Source |
|-------|---------|---------|------------------------|--------|
| One member saved | Who the factory answers holds one member | The field holding that member | Keep it, or enter another | AC-106 |
| Several members saved | It holds more than one (only possible with a channel saved) | The field empty; the hint names the saved members | Enter one of them, or another member; saving keeps only that member | AC-106 |
| Refused, member missing | Check and save with the field empty | "Enter a Slack member ID." under the field; focus on it | Enter one, save again | AC-106 |
| Refused by the check | Slack has no such member, or the app cannot message them directly | The reason ("Slack has no member <ID> (…)", or why the app cannot message that member) under the field; the whole draft kept, the tokens just entered included; focus on the field | Enter another member, save again in the same form | AC-060, AC-106 |

Saved, the member is the one Who the factory answers holds, as SlackRow's Saved state says. When the check refuses the member, nothing is saved: the place, the members and the tokens stay as they were.

### Component: OwnersRow

A SettingRow in Connections, last, labelled "Who the factory answers". It shows the people the factory answers for each way chosen (AC-100; prototype `answersSummary()`):

| Ways chosen | What-line | Summary |
|-------------|-----------|---------|
| Slack with a channel (alone or with the session) | "Only these Slack members can approve, answer and pause in Slack." | "In Slack: <member IDs>" (mono, comma-separated), and with the session also chosen, the session line below |
| Slack with a direct message (alone or with the session) | "The one Slack member who can approve, answer and pause in Slack." | "In Slack: <member ID>, in a direct message" (the ID mono), and with the session also chosen, the session line below |
| Coding agent session only | "Who can answer and approve for you." | The session line |

The session line: "In your coding agent session: whoever answers through Oven Spring's MCP server in this repository. It cannot tell who that is, so an approval there is recorded as given through MCP."

Change shows only while Slack is chosen; the session has no one to set. With a channel it opens the Slack members editor as today. With a direct message it opens one field, "Slack member ID", holding the saved member, with the hint "The one person the factory talks with in the direct message (starts with U). To let several people answer, choose a channel in the Slack row." (prototype `ownersEditor()`); Save and Cancel, "Applies at once."; an empty field is refused with "Enter a Slack member ID." under it, focus on it (AC-106). A different member is checked with Slack before it is saved, as every Slack save is (`crates/server/src/settings.rs`, `save`), with SettingRow's "Checking…". When the check refuses it, the reason ("Slack has no member <ID> (…)", or why the app cannot message that member) shows under the field, the draft is kept with focus on the field, and the saved member stays the one the factory talks with until a member the check accepts is saved (AC-012, AC-060). Saving another member moves what waits to the direct message with that member, as SlackRow's change of place does (AC-109): the former member's direct message is no longer where the factory talks.

### Component: PersonReviewsRow

A SettingRow in Merging, between Always held for you and Review bots, labelled "Changes a person reviews". The person-reviews prototype's `personReviews()` and `kindGroup()` give the row's and the form's layout and words.

**Closed row.** The line under the name says "Each waits for your approval before the factory merges it." when the factory merges, and "The ready-to-merge message names each, so you know where to look." when the owner merges. The summary has one line per saved kind: its name in bold, a colon, then its description in body type. The name and description are the two saved values, never joined and split at a colon, so a name may contain one. Line breaks in a description are saved, and show as spaces in the summary. Kinds keep the order in which Settings lists the saved values today (by name). With none saved it says "None" (muted).

**Form.** One group per kind, then "Add a kind of change", then SettingRow's Save, Cancel and "Applies from the next run." Each group shows:

- Its title, "Kind <n>", its position in the form; the kinds after a removed one are renumbered.
- "Remove" on the title's line.
- **Name**: one line of text, with the hint "A short name, such as payments."
- **Description**: two rows of text at first, where Enter adds a line break, with the hint "The changes it covers, such as how customers are charged or refunded."

Both fields hold the kind's saved values, or nothing in a kind just added, and use the body face.

#### State x Display Matrix (PersonReviewsRow)

| State | Trigger | Display | Interaction / Recovery | Evidence |
|-------|---------|---------|------------------------|----------|
| Kinds saved | One or more are saved | The closed row with its kinds | Change | AC-069; prototype "Two kinds saved" |
| None saved | None is saved | The closed row with "None" | Change | Prototype "No kinds saved" |
| Editing, first kind | Change with none saved | One blank group, "Kind 1" | Type, Add, Remove, Save, Cancel | GH-18; prototype "Adding the first kind" |
| Editing, saved kinds | Change with kinds saved | One group per saved kind, filled in | Type, Add, Remove, Save, Cancel | GH-18; prototype "Changing the saved kinds" |
| No groups left | The last group is removed | "Add a kind of change", then Save and Cancel | Add; Save saves no kinds; Cancel keeps the saved ones | Prototype `remove()`, `save()` |
| Refused | Save with a refusal in the table below | Every refusal at once, each under its own field; a kind can have one under Name and one under Description | Correct the kind or remove it, then save again | GH-18; prototype `check()` and its two refused states |
| Refused for another reason | The save fails for a reason that is not in the table, including any refusal from the server | The reason under the buttons, announced as an alert, with the form kept as entered | Save again | SettingRow |
| Left with an unsaved change | Another Settings section is opened while the form has an unsaved change | Above that section: "Your unsaved change to Changes a person reviews was not saved." | Open the row again | SettingRow; prototype "Left Merging with an unsaved change" |

#### Refusals (PersonReviewsRow)

Save trims each name and description and skips a kind with both blank, as a blank line is skipped today. Clearing both fields of a saved kind therefore removes it. The rest are checked in form order. Name shows the first reason that applies, in this order; Description is checked separately.

| Field | When | Text under the field |
|-------|------|----------------------|
| Name | It is blank and the description is not | "The name is missing. Enter a name for this kind of change." |
| Name | An earlier kind in the form has exactly this name; case counts | "Another kind already has this name. Enter a different name." |
| Description | It is blank and the name is not | "The description is missing. Describe which changes this kind covers." |

When a save is refused, none of its changes are saved. A refusal stays with its kind when other kinds are added or removed. It goes away when its kind is removed, without moving to another kind or under the buttons. Otherwise it stays, even while its field is edited, until the next save replaces it or the form closes.

#### Interaction Definition (PersonReviewsRow)

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|-------|---------------|-------------|-----------------|-----------------|----------------|
| GH-18, entering a kind | When the owner opens the form | Change | The form starts from the saved kinds, or one blank kind; focus goes to the first kind's Name | Closed → Editing | - |
| GH-18, entering a kind | When the owner adds a kind | "Add a kind of change" | A blank group is added last; focus goes to its Name. Adding alone is not an unsaved change | Editing, Refused or No groups left → the form with one more group | Refusals already shown stay |
| AC-069 | When the owner removes a kind | Remove | The group goes away. Focus goes to the Name of the kind that took its place, else of the one before it, else to "Add a kind of change". Removing a kind with text in either field is an unsaved change; removing a blank one is not, and leaves an earlier unsaved change as it was. The saved kinds change only on Save | The form with one group fewer, or No groups left | Only the removed kind's refusals go away |
| GH-18, entering a kind | When the owner saves and nothing is refused | Save, or Enter in Name | The names and descriptions are saved as separate values and replace the saved kinds; the form closes and focus goes to Change | Editing, Refused or No groups left → Kinds saved or None saved | Refused for another reason |
| GH-18, a missing part; AC-069, distinct names | When the owner saves and a kind is refused | Save, or Enter in Name | Every refusal shows and focus goes to the first invalid field in form order, on each refused save | Editing or Refused → Refused | As in Refusals above |
| GH-18, a missing part | While refusals show, when the owner types in any field | Typing | Focus stays in that field, so everything typed goes there, even when an earlier field is invalid. Typing is an unsaved change | Refused → Refused | - |
| S-05, an unsaved change | When the owner cancels | Cancel | The changes are dropped without a notice; the form closes and focus goes to Change | Editing, Refused or No groups left → Closed | - |
| S-05, an unsaved change | When the owner opens another Settings section while the form is open | A link in the Settings navigation | The changes are dropped; the notice shows only when there was an unsaved change | Form open → another section | - |

### Component: RoleBlock and RoleEditor

Summary: role name, what the role does (the lead's: "Proposes sprints, plans each issue, writes the documents, judges findings and talks with you.", true in each way the owner chooses), then Agent, Model, Effort, Skills from this repository, Additional instructions (two lines, clamped).

| CLI | Model | Effort |
|-----|-------|--------|
| Claude Code | Text, "Leave empty for Claude Code's default" | Select: Claude Code's default, low, medium, high, xhigh, max (`claude --effort`) |
| Codex | Text, "Leave empty for Codex's default" | Select: the model's default, low, medium, high, xhigh, max (the levels every Codex model offers) |
| OpenCode | Text, `provider/model` | Text: the provider's variant (such as high, max, minimal) |
| Antigravity | Text, "As Antigravity names it, such as gemini-4-neon. Leave empty for Antigravity's default" | Select: Antigravity's default, low, medium, high, xhigh (`agy --effort`, up to the highest level its Gemini models offer) |

| State | Trigger | Display | Evidence |
|-------|---------|---------|----------|
| CLI changed | Another agent chosen | "Note: the model and effort set for <old> do not apply to <new>, so they are cleared." | AC-007 |
| Skill not loadable | A selected skill is not in the new CLI's skill directory | "Note: <skill> is not in <dir>, where <CLI> loads skills, so it is unselected." | AC-008 |
| No skills | The directory holds none | "No skills there yet." | AC-008 |

### Component: Setup (S-00)

Title "Set up Oven Spring for <repository>" and the steps 1 Connect, 2 Run the product, 3 Set the goal (done ones ticked). The goal band and the header navigation are absent. Setup opens on the first step not done, from what is saved: no configuration → Connect; how the product runs not settled → Run the product; no goal → Set the goal. Closing the page loses nothing saved.

**Connect.** Blocks GitHub, Issues, How you talk with the factory, and Agents, in that order, one Continue (talk-with-the-factory prototype `connect()`).

| Block | Fields | Checked | Evidence |
|-------|--------|---------|----------|
| GitHub | Base branch (`main`), Who merges (the factory / you), GitHub token (optional; else the signed-in `gh`) | When the page opens, and again once a changed value is complete; the result names the repository, the acting account and that the base branch exists | AC-002 |
| Issues | GitHub Issues (default) or Linear (team key, API key); then Sub-issue depth (`1`), with the hint and refusals of Settings' Issue tracker row (S-05 Connections); a refused depth is listed above Continue as "Issues: Sub-issue depth: <the refusal>", its link focusing the field | When the page opens for GitHub Issues; for Linear once both are entered; the depth is not part of the check | AC-002, AC-101 |
| How you talk with the factory | WaysChoice, both unchecked at first. Under a checked Slack: SlackPlaceChoice, a channel checked at first; "Create the app once:" and how to create the app from the place's manifest (copy the manifest); bot token, app-level token, channel ID (with a channel only), your Slack member ID (its hint by the place); its check result line. Everything under Slack follows the place as SlackPlaceChoice says. Under a checked session: the registration line | Slack only while it is chosen, once the place's fields are entered (four with a channel, three with a direct message); the session is not checked | AC-002, AC-012, AC-098, AC-105, AC-106, AC-107 |
| Agents | Claude Code, Codex, OpenCode, Antigravity; none chosen. With Antigravity selected, the note under the choices: "Runs also use your own Antigravity hooks, skills, MCP servers and plugins, and its built-in skills." (as today; the talk-with-the-factory prototype's Agents fieldset omits it, and this row governs) | Not checked: the agent runs as set up on this computer, and a run that fails stops the factory with its own error | AC-051, AC-060, AC-065, AC-091 |

A block is checked by connecting with its values (debounced while typing, at once on leaving a field); the newest result wins. The result shows under the block, on a line kept even while there is none, so a check starting as a field is left moves nothing below it: ✓ and what was found, or ✗ with what the service answered and "Check again" (for a fix made outside the page, such as inviting the app). Values are not checked by their form. Tokens and keys are password fields with a Show/Hide toggle. Continue lists what is missing above it (empty fields, a choice of agent, a check that failed), each linked to its block and leaving the list once fixed. For the ways block the entries read "How you talk with the factory: choose Slack, your coding agent session, or both." when neither is chosen, and "Slack: <the field's message>" for each empty Slack field of the place chosen while Slack is chosen; their link focuses the block's first empty text field, or else its first checkbox. Unchecking Slack takes its entries, its check and its failure off the list; checks still answering are waited for, the button reading "Checking…". When nothing is missing it saves the configuration (every role on the chosen agent, the chosen ways, and with Slack the place, with the member as the one Slack owner) and the credentials, and goes to Run the product. Without Slack chosen, nothing of Slack is saved.

**Run the product.** What it is for: each issue's own copy of the product, which agents check against and the owner previews before approving a held merge.

| State | Trigger | Display | Interaction | Evidence |
|-------|---------|---------|-------------|----------|
| Reading | The lead's `run-commands` step runs | Progress: "The lead is reading the repository", then "Start it once to check"; "What the lead has said so far" (its messages, in order); it takes minutes, and closing the page does not stop it | None | AC-066 |
| Checking | The lead found commands; the factory starts the product once | Progress on the second line with the command running and the ready address awaited | None | AC-066 |
| Started | The check answered | "It runs with these commands" chosen, with ✓ "Started on port <n> and answered after <duration>", the three commands editable; "There is nothing to run" | Continue saves them; an edit is checked again by starting it, the button reading "Checking…" | AC-066 |
| Did not start | The check failed, or the lead could not tell how it starts | "It runs with these commands" chosen, with ✗, where it failed and the last output (or the lead's reading); the commands editable (empty when the lead found none) | Continue starts it again with the commands as they stand | AC-066 |
| Nothing to run | The lead found nothing to run | "There is nothing to run" chosen, with the lead's reading quoted and what it means (tests only, no preview); "It runs with these commands" to enter them | Continue records it | AC-066 |
| The lead's agent stopped | Its launch failed | "The lead's agent stopped with an error." and the agent's own error as it wrote it; the factory is paused; when it can run, resume with `@<bot name> !resume` in Slack (while Slack is chosen with a channel), with `!resume` in your direct message with <bot name> (while Slack is chosen with a direct message), or from your coding agent session (while the session is chosen), and the lead reads the repository again. With no way known: "The factory is paused." alone | Each chosen way | AC-034, AC-037, AC-060 |

**Set the goal.** What the goal is for and what Start does: "The goal says where the product is heading. When you start, the lead proposes the first sprint toward it, and the proposal reaches you `<reach>`. Nothing is worked on until you approve it." (`<reach>` as in FactoryStatus, from the ways saved at Connect; prototype `goal()`); Goal (textarea, with an example); Start, which saves it and opens Now. An empty goal shows "Enter the goal."

### Component: Prototype (S-06)

Breadcrumb to the issue; title; while the prototype waits for approval, where it is approved, by the same two things as GlanceRow's Decision status: while Slack is chosen, "Approve or reply in Slack ↗" with "You approve it in Slack." when a message link is recorded ("You approve it in Slack or in your coding agent session." in place of the second sentence when both are chosen), "Approve or reply in Slack." with no link when the message was delivered without one (with " or in your coding agent session" before the period when both are chosen), and, with no message delivered, "Approve or reply in your coding agent session." when both are chosen; with the session only, "Approve or reply in your coding agent session." (no link to answer), followed by "Slack message ↗" when a message link is recorded; the page in a sandboxed frame (AC-031, AC-032, AC-049).

## Slack Messages

While the owner chose Slack, it is a place where they act; without it, nothing below is posted. Everything below is posted in the one place in Slack the owner chose (SlackPlaceChoice): the channel, or the direct message between the owner and the app. With a direct message, nothing is posted in any channel, and every message, thread, button, reminder and attachment below is the same there (AC-108). Every message the factory posts follows the same shape: the conclusion or the question first, in one or two sentences; then each point the owner decides on its own line; then the details, from the first heading on, as a reply in the thread; every PRD the issue writes or updates (M-11) and the Design Doc (M-03) are attached as files. Messages name issues by key and title, never by internal item ids. A sprint proposal and a sprint review open with the product goal they serve (AC-057).

| ID | Message | Content | Actions | After the action |
|----|---------|---------|---------|------------------|
| M-01 | Sprint proposal | Goal; the sprint's purpose; its key results; its issues in dependency order. With no issue to propose: Goal and what is missing, as a notice | Approve, or reply in the thread; for a proposal with no issue, reply to discuss it | Approve starts the proposed sprint. A reply to an open proposal goes to the lead for revision. A reply to a no-issues notice starts a discussion (M-10). The next proposal follows when an issue opens |
| M-02 | Question | The issue; what no source decides (behavior, a requirement the code analysis showed could be smaller, what a PRD needs, a technical decision the factory cannot make alone, a review finding that would change the outcome), or, when a send-back reached Escalation, where the issue stands and how to proceed (AC-085); why it matters; the lead's options and recommendation | Reply in the thread, or Cancel issue | The answer settles the question; the issue continues, and a technical decision is recorded as an ADR. Cancel issue ends the issue (AC-067); a question about the sprint has no Cancel |
| M-03 | Design approval | The issue; what the design adds (external connection, infrastructure, CI, schema, external contract); why; the Design Doc attached in the thread | Approve, or reply | Approval lets the design proceed |
| M-04 | Prototype approval | The issue; that the implementation follows how it looks, except where the UI Spec says otherwise; the link to its prototype page (S-06), on its own line at the end | Approve, or reply | approval lets the UI Spec be written |
| M-11 | PRD approval | The issue; that its requirements are written and reviewed; every PRD the issue writes or updates, attached in the thread, which record the owner's answers with their source | Approve, or reply | Approval covers every attached PRD and lets the work go on; a reply goes to the lead, who revises the PRDs, and every PRD comes back attached to a new request |
| M-05 | Merge request | The issue; the held categories it includes; the pull request | Reply to discuss, Approve merge, Hold, and Preview when the product has start commands; under them, "Hold keeps it unmerged until the sprint review." | Preview replies with the local address; Approve merges the exact commit shown; Hold keeps it for the sprint review |
| M-06 | Ready to merge | (`owner` merge setting) The issue; the pull request; the person-review kinds it touches, with their words. Posted once each time the pull request becomes ready through the merge gate; a resume from a stop keeps the same message. Its thread is where that wait's reminders (M-12) go | Reply to discuss, or Preview when the product has start commands | The factory continues once the owner merges |
| M-07 | Sprint review | Goal; each key result met or not with its evidence; what merged, was held or dropped; changes to working agreements | Close sprint, or reply | A reply about how the factory works goes to the lead, who revises the review; a reply about what to build next also reaches the next proposal. Closing lets the review's agreement and knowledge changes merge and approves nothing else: it ends the sprint and opens their pull request, which merges as the merge setting says (the thread links it and starts with what the owner does: approve it when GitHub requires an approving review, merge it under `merge.by = owner`, or nothing); the next sprint is proposed (M-01) once it has merged, or at once when no agreement changed |
| M-09 | Recovery | The issue or the sprint, and what could not go on; the cause in plain words; what the procedure changes and whether it can be undone; the procedure itself, as it will run | Approve, Resolved, Cancel issue, or reply | Cancel issue ends the issue (AC-067; not on a sprint's recovery); Approve runs exactly the procedure shown, then the factory continues from where it stopped; Resolved tells the factory the owner fixed it, and it continues the same way; a reply goes to the lead, who writes another way forward. When the lead itself could not be launched, the message has no procedure: it names the operation and its error, and offers Resolved, and Cancel issue when it is about an issue |
| M-08 | Paused | What stopped and its cause in plain words, and how to resume; posted when the factory pauses itself (an owner's `!pause` is answered in its own thread). How to resume names the place's command: "mention me with `!resume`" in a channel, "send me `!resume`" in a direct message | Mention the bot with `!resume` in a channel; send `!resume` in a direct message | Resumes |
| - | Preparation | The issue; what the owner should know or prepare before a design-phase step; the step goes on without waiting | Reply, optional | Ask about the message or correct the ongoing work (M-10) |
| M-10 | Conversation | Mention the bot or discuss an agent message or merge wait in its thread; the lead answers questions there | Reply | For a correction the factory reports which work received it or why it could not take effect |
| M-13 | Error started | (Only while error notices are on.) "**Error: <name, lower-cased after the colon>.** <what failed, with the issue key and the cause>" / "<what the factory does meanwhile>. You will hear once more when it clears." / "See it on Events" (the dashboard's S-08 address). Wording: the events prototype's `#/slack` page | None | Sent once when the error starts; its repeats send nothing |
| M-14 | Error cleared | (Only while error notices are on.) "**Cleared: <clear sentence, lower-cased after the colon>.** It failed <n> times from <time>." Nothing more: the events prototype's "Issues it could not judge meanwhile are judged now." is not used, since a judgment that failed is not run again until the issue changes (`crates/daemon/src/intake.rs`, `start_next_filter_run`) | None | Sent once when the error clears: a reply in the thread of the error's M-13, or of M-08 for an error that paused the factory, which then gets a ✅ reaction; top-level when that message was not told in the channel or direct message the factory talks in now |
| M-12 | Reminder | "Still waiting for you.", a reply in the thread of the message that asked: each decision delivered and still open, and each pull request ready for the owner to merge (M-06). Each wait gets one an hour, counted from when Slack took its message; nothing is posted at the top level and no one is mentioned. Reminders continue while the factory is paused; the working agreements' pull request gets none (AC-068) | None | - |

An error notice tells what failed; M-08 tells that the factory stopped and why. When an error's start pauses the factory, M-08 is its one message: it names the error as the cause and how to resume, and no M-13 is posted; the start line reads "You were told in Slack." once M-08 is accepted. Its clear is M-14 while notices are on, placed as the M-14 row says: in M-08's thread when M-08 was told in the place the factory talks in now, after which M-08 gets the ✅ reaction; otherwise at the top level of that place, with no ✅ (Moving between places). The ✅ is the only change to a start message: its text stays as it was posted. Turning error notices off leaves M-08 as it is.

**Delivery.** Each start and each clear is posted once when it happens, in the order the errors started and cleared; later failures of the same error add nothing to it. A message Slack does not accept is not posted again, and neither is one whose answer from Slack was lost. An error that clears before its M-13 was posted keeps it: M-13 is posted first and its M-14 after it, in its thread, so the owner hears once that it started and once that it cleared (AC-077). Turning notices off drops the messages not yet posted, and a clear dropped that way adds no ✅. A Slack app without the `reactions:write` scope still gets every message, only without the ✅. The EventLine's told line says which of these happened.

The factory responds only to the owners set in Settings. Approvals are buttons; only owners' presses count (AC-032), and a press by anyone else is answered privately with why it did not count. In a channel, commands reach the factory only by mentioning the bot with the command right after the mention, as in `@Oven Spring !pause <reason>`; a message that does not mention the bot is never a command. In a direct message, every message is to the app, so a message that starts with the command is one, as in `!pause <reason>`, and the same command after the bot's mention is one too; a top-level message there that is not a command reaches the lead, as a mention does in a channel (M-10) (AC-108). Commands: `!pause` (no new agent starts; agents already at work finish their step), `!resume`, and `!dashboard` (replies with the dashboard's address); the factory answers each in the command's thread. A command sent inside a thread is answered in that thread. A reply in an open decision's thread answers it when that decision takes text. Replies under settled decisions, merge requests, Ready notices, Preparation messages and no-issues proposals reach the lead in the thread (M-10). A mention is optional in those threads. A press by someone other than the owners cannot happen in a direct message, which only the owner and the app share.

**Moving between places** (AC-109). A place is the saved channel, or the direct message with the saved member. The move applies whenever Slack is chosen and a wait's message was delivered in a place other than the one saved now. That happens when the owner saves another place (SlackRow), another member while a direct message is chosen (OwnersRow), or Slack again with a place or member other than where the message went (WaysRow). Removing Slack and adding it back with the same place moves nothing. Each such wait (an open decision, a pull request ready for the owner to merge) is posted again in the current place as the message it was, with its buttons, and is answered there. Its reminders (M-12) go to that new message's thread, counted from when Slack took it. Nothing more is posted in a former place: no reminder, reply, notice or clear. An M-14 whose start (M-13, or M-08) was in a former place is posted at the top level of the current one, and the start gets no ✅. The messages already in a former place stay as they are. A repost Slack does not take leaves the wait not delivered, as AC-068 describes for a failed post. While Slack is chosen, the dashboard (GlanceRow's Decision status, S-02, S-06) treats a wait whose message is in a former place as not delivered: it offers no link to that message and no "in Slack" until the message in the current place is delivered, and then follows that message's link. A conversation with the lead started in the former place is not moved and gets no more replies there; the owner starts it again in the new place.

## Design Tokens and Component Map

### Environment Constraints

- Target browsers: current Chrome, Safari and Firefox on macOS and Linux.
- Theme support: light, dark, and system preference; the choice is remembered per browser.

#### Responsive Behavior

| Breakpoint | Width | Key Changes |
|-----------|-------|-------------|
| Rows | < 960px | GlanceRow stacks phase · status · meta under the title |
| Event lines | < 620px | EventLine stacks the subject above the sentence, beside the clock |
| Narrow | < 760px | 16px side padding; settings navigation becomes a wrapped row; two-column definition lists become one column |
| Default | ≥ 760px | Content column 1200px, centered; 40px page side padding |

### Existing Component Reuse Map

| UI Element | Decision | Existing Component | Notes |
|-----------|----------|-------------------|-------|
| AppHeader, Wordmark | Extend | `components/AppHeader`, `components/Wordmark` | Navigation Now, Activity, Events, Sprints, Settings (an `events` area, current on S-08); the theme in the header |
| Contact | Extend | `components/Contact` | The lost-contact line becomes two sentences on every page |
| EventsPage, ErrorsNow, EventFilters, EventLine | New | Page under `app/events/`, using `api/usePoll`, `components/Contact`, `components/ExternalLink`, and Activity's way of keeping filters in the URL query and its select styling | The filter row's layout and spacing and the event line grid are the page's own CSS from the events prototype, not Activity's `.filters` grid |
| SprintRow, This sprint group | Extend | `app/sprints/SprintsView.tsx` | Each sprint carries the anchor `sprint-<id>` that S-08's "Sprint" link opens |
| ErrorNoticesRow | Reuse | `components/SettingRow`, `components/Choices` (RadioGroup, legend visible) | Same form as Who merges |
| PersonReviewsRow: the row, its fields and buttons | Reuse | `components/SettingRow`, `components/Field` (`controlClass`), `components/Button` (`link` for Remove, plain for Add) | SettingRow's focus after a refusal and its unsaved-change notice must behave as PersonReviewsRow says: SettingRow moves focus once for each refused save, and gives its form's children a way to report a change |
| PersonReviewsRow: the group for one kind | New | - (in `app/settings/`) | No Settings form repeats a group of fields, and only this row needs to. `LinesSetting` stays for the rows with one value per line; its `show` prop goes, as only this row used it |
| WaysChoice | Extend | `components/Choices` (CheckGroup) | CheckGroup gains what RadioGroup has: content under a checked option (`more`). Its group hint and an error become the fieldset's description (`aria-describedby`). Its two users (RoleEditor, AgentsSettings) render as before |
| WaysRow | New | `components/SettingRow` with WaysChoice, in `app/settings/sections.tsx` | Replaces OwnerSessionRow. SettingRow's `checks` is fixed per row, while this row's button is Save or Check and save by the draft, so SettingRow lets a row say per save whether it checks |
| Slack fields and how-to in WaysRow | Reuse | `app/setup/ConnectView.tsx` (`SlackHowTo`, the Slack fields and check) | The same fields and check as Setup's, moved under WaysChoice's Slack option in both places |
| SlackRow, ErrorNoticesRow, OwnersRow | Extend | `app/settings/sections.tsx` | Shown, worded and editable by the chosen ways as Connections says. SlackRow's summary and editor (`SlackFields`) and OwnersRow's what-line, summary and editor also follow the place (SlackRow, OwnersRow) |
| SlackPlaceChoice | Reuse | `components/Choices` (RadioGroup, legend visible, group hint, per-option hint) | Its option hint carries the owner's notes as written; no new component |
| DmPerson | Reuse | `components/Field` (`controlClass`), as OwnersRow's one-member field | The same field as OwnersRow's, with DmPerson's hint |
| Setup's Slack part by place | Extend | `app/setup/SlackPart.tsx` (`SlackHowTo`, `SlackPart`, `SLACK_NEEDED`, `slackCheck`) | The place picks the manifest copied, the invite step, the channel field, the owner hint, and which fields the check waits for; used by Setup and WaysRow's new connection |
| SlackRow's update block | New | - (in `app/settings/sections.tsx`) | Its "copy the manifest" uses the same copy-and-"Copied." behavior as `SlackHowTo`, shared rather than written twice |
| The manifest for each place | Extend | `SetupState.slackManifest` and Settings' Slack app manifest | One manifest per place, so the page copies the one for the place shown; the contract is the Design Doc's |
| FactoryStatus, DecisionRow, IssueNow, PrototypePage, GoalStepView, RunView, ErrorsNow, EventLine | Extend | `components/FactoryStatus`, `components/Glance`, `app/issue/*`, `app/setup/*`, `app/events/*` | Each reads the chosen ways and words its lines as specified above; the `<reach>` and `<answer>` phrases have one owner, shared by FactoryStatus and Set the goal |
| Running version for the guide link | Reuse | `app/Shell.tsx` (`api.version`), the version AppHeader shows | Setup and Settings read the same running version |
| GoalBand | Reuse | `components/GoalBand` | Links to S-07 to rewrite the goal |
| Button, Field, Choices, Warning | Reuse | `components/*` | Selects, radios and checkboxes drawn from tokens (no operating-system defaults) |
| SettingRow, RoleEditor, AgentsSettings | Reuse | `components/*` | Per-CLI model and effort |
| DownloadPanel, ActionPanel | Reuse | `components/*` | On S-02 and S-03 |
| FactoryStatus, SprintLine, GlanceRow, IssueNow, PhaseItem, RunLine, RunPanel, CancelPanel, SprintRow | Reuse | `components/*`, `app/*` | As specified above |

### Design Tokens

#### Color Roles

| Role | Token | Light | Dark | Usage |
|------|-------|-------|------|-------|
| Background Surface | `color-bg` | `#f7f3ec` | `#16110d` | Page |
| Background Surface | `color-raised` | `#fffdf9` | `#1f1813` | Goal band, fields |
| Border | `color-line` | `#e4dccf` | `#30271f` | Hairlines between items |
| Border | `color-field-border` | `#8a7c6b` | `#7a6c5c` | Field and button outlines |
| Text | `color-text` | `#2a1f16` | `#f2e9dc` | Text |
| Text | `color-text-muted` | `#6e6152` | `#ab9d8b` | Labels, keys, phases, secondary lines, the select caret |
| Brand / Accent | `color-accent` | `#9c4416` | `#f0a25a` | Links, ● and what is yours, primary button, focus, checked controls |
| Brand / Accent | `color-on-accent` | `#fffdf9` | `#16110d` | Text on the primary button, the checkbox tick |
| Status | `color-ok` | `#3f6b33` | `#a3c98f` | Pass, applied, met, connected |
| Status | `color-fail` | `#a3301c` | `#f08a72` | ▲ problems, halting states, failed runs, not met, warnings |

The run panel dims the page behind it, and the prototype frame's background is white; no other colour appears.

#### Typography Hierarchy

| Role | Font | Size | Weight | Line Height |
|------|------|------|--------|-------------|
| Page title (every page, including FactoryStatus) | Hanken Grotesk | 30px | 600 | 1.2 |
| Group heading | Hanken Grotesk | 22px | 600 | 1.25 |
| Subgroup heading, phase name | Hanken Grotesk | 17px | 600 | 1.3 |
| Lead (goal, status lines, issue now, sprint line) | Hanken Grotesk | 17px | 400 | 1.55 |
| Body | Hanken Grotesk | 15px | 400 | 1.55 |
| Small | Hanken Grotesk | 14px | 400 / 600 | 1.55 |
| Monospace (keys, models, commands, paths, times) | IBM Plex Mono | 13px | 400 | 1.55 |
| Wordmark | SVG | 18px high | - | - |


#### Spacing Scale

| Token | Value | Usage |
|-------|-------|-------|
| `space-1` | 4px | Inside an item |
| `space-2` | 8px | Inside an item; item side padding; heading to its prose |
| `space-3` | 12px | Between items (with a hairline), form gaps |
| `space-4` | 16px | Column gaps, narrow page padding |
| `space-5` | 24px | Heading to its list; between subgroups |
| `space-6` | 40px | Between groups; page side padding |
| `space-7` | 64px | Between page regions (FactoryStatus to the sprint line) |

#### Elevation and Radius

Flat everywhere. `radius-control` (4px) on fields, buttons and the boxes below. A box (1px `color-line`) surrounds the prototype frame on S-06, the CancelPanel, typed commands (`kbd`) and command output. Selection is one signal: the current page in the navigation is bold text colour; others muted.

The wordmark is the `Wordmark` component, drawn in `color-text`; the favicon is `dashboard/public/icon.svg`.

## Visual Acceptance

### Golden States

1. **S-01 Working, light**: one decision waiting, two in progress, two waiting to start, two done.
2. **S-01 Problem, light**: ▲ Problem on one row, the rest unchanged.
3. **S-01 Paused, dark**.
4. **S-01 Two prerequisites missing**.
5. **S-02 in Review** with the current phase open.
6. **S-04** with the run panel open on a running run.
7. **S-05 Agents** with a role's editor open on Codex.
8. **S-00 Connect** after an empty Continue, and **S-00 Run the product** with the product started.
9. **S-08 Two errors going on, light**: ErrorsNow with two errors; lines with a folded start, a clear, two drops and a filter failure.
10. **S-08 Nothing wrong now**: both errors cleared.
11. **S-08 Error notices off, dark**: the notice line in ErrorsNow; "Not told: error notices are off." on lines after the switch.
12. **S-08 Nothing recorded yet**.
13. **S-08 The events could not be read**.
14. **S-08 Lost contact**.
15. **S-05 Connections** with the Error notices row open.
16. **S-05 Merging, light**: the Changes a person reviews form open on two saved kinds.
17. **S-05 Merging, dark, 320px wide**: that form refused, with the first kind's description and the second kind's name missing. Both errors show under their fields, and focus is on the first kind's Description.
18. **S-00 Connect, light**: Continue with nothing chosen: WaysChoice's error and the missing list, focus on the list.
19. **S-00 Connect**: Slack and the session both chosen, Slack's fields filled and connected, the registration line with its guide link.
20. **S-05 Connections, Slack only**, **session only** and **both**: the rows, their order, what-lines and summaries for each.
21. **S-05 Connections, dark**: WaysRow open, adding Slack with no saved connection (its fields and Check and save), and adding it back with a kept connection (its saved tokens with Replace, its channel ID and its saved member IDs), refused by the check with the refused token's field open, and refused because Slack has no saved member, with the members field there to correct it.
22. **S-01**: Proposing, the proposal waiting, and Waiting for an issue, with only the session chosen.
23. **S-01 Working**: one decision waiting, with Slack only, both, and only the session, each with a message link recorded and without one (Decision status).
24. **S-00 Connect, light**: Slack chosen with a direct message: SlackPlaceChoice, the how-to with no invite step, three fields, and the direct message's ✓ line; and the same with its ✗ line ("The app cannot message you directly. …").
25. **S-00 Connect, dark**: Continue with a direct message chosen and empty fields: the three Slack entries in the missing list, none for a channel.
26. **S-05 Connections, light**: a direct message saved: the Slack row's and Who the factory answers' summaries, and Who the factory answers open on its one-member field.
27. **S-05 Connections, dark**: the Slack row open, moving from a channel with two members to a direct message: the update block, DmPerson empty with the two members in its hint and refused by the check with the new bot token kept, and the applies note with its moving sentence; and moving back to a channel with an empty Channel ID refused.
28. **S-05 Connections**: WaysRow adding Slack back with a kept direct message (SlackPlaceChoice, the saved tokens, DmPerson holding the saved member), and with no saved connection and a direct message chosen (three fields).

### Layout Constraints

- Content column at most 1200px; header and goal band contents align with it.
- The goal band appears under the header on every screen but Setup, with identical content and position.
- Every page starts with its page title at the same position and size.
- No horizontal page scroll at any width from 320px.
- Variable-length values (titles, models, skill names, paths, instructions) wrap inside their own column; column start lines stay aligned.

## Accessibility Requirements

### Keyboard Navigation

| Component | Tab Order | Key Binding | Behavior |
|-----------|-----------|-------------|----------|
| AppHeader | 1 | Enter | Follows the link; theme select; the update button opens or closes its steps (`aria-expanded`, `aria-controls`) |
| GoalBand | 2 | Enter | Rewrite → S-07 |
| GlanceRow | in order | Enter | Key/title → S-02; activity → D-01; action → its Slack message or pull request, when it is a link |
| PhaseItem, SprintRow, DownloadPanel, findings | in order | Enter / Space | Expands or collapses |
| RunPanel | on open | Escape | Closes; focus returns to the page |
| SettingRow | in order | Enter | Change opens the form and focuses its first field |
| EventFilters | Show, then Issue | Arrow keys / Enter | Changes the filter; the list updates without moving focus |
| EventLine, ErrorItem links | in order | Enter | Key → S-02 (only a key the factory has a record of is a link); Sprint → that sprint on S-03 when S-03 lists it, named as EventLine says ("Sprint: <purpose>" or "Sprint begun <date, clock>") to screen readers; a sprint S-03 does not list is not a link and needs no key, since its name is visible text; tracker link → new tab |
| "Show older events" | after the last line | Enter / Space | Shows older lines; focus stays on the button, or moves to the first new line when the button goes away |
| ErrorNoticesRow | in order | Arrow keys, Enter | Arrow keys move between On and Off; Save with Enter |
| WaysChoice | Slack, then the fields under it, then the session, then the guide link | Space | Toggles a way; focus stays on it while its part appears or goes. A missing-list link focuses the block's first empty text field, or else its first checkbox |
| SlackPlaceChoice, DmPerson | in order, before the fields that follow them | Arrow keys (SlackPlaceChoice) | Arrow keys move between SlackPlaceChoice's options; focus stays on the chosen radio while the part below changes. A refused save with DmPerson empty or its member refused focuses DmPerson |
| SlackRow's update block | in order | Enter | "copy the manifest" copies it and says "Copied." |
| WaysRow | in order | Enter | Change focuses the first checkbox; a refused save focuses the first invalid field, or else the first checkbox; Save and Cancel return focus to Change |
| PersonReviewsRow | In each kind: Remove, Name, Description; then Add, Save, Cancel | Enter; Space on buttons | On opening, focus goes to the first Name, after that kind's Remove. Enter in Name saves; in Description it adds a line break; on a button it presses it. Focus after Add, Remove, Save and Cancel is as PersonReviewsRow says |

### Screen Reader

| Component | Role | Accessible Name | Live Region |
|-----------|------|-----------------|-------------|
| GoalBand | region | "Product goal" | none |
| FactoryStatus | status, heading level 1 | its title | polite (on change) |
| GlanceSection | section | its heading | none |
| ● / ▲ marks | hidden | (the word beside each carries the meaning) | none |
| RunPanel | dialog (modal) | the run's sentence | none |
| External links | link | its text and "(opens in a new tab)" | none |
| ErrorsNow, What the factory did | section | its heading | none |
| DayGroup | section | its day heading (h3) | none |
| Event lists | list | - | none (new lines are not announced) |
| Error / Cleared | text | the word itself | none |
| Error notices radios | radiogroup in a fieldset | the visible legend "Error notices" | none |
| WaysChoice | group (a `fieldset`) of checkboxes | "How you talk with the factory" (legend; visually hidden in Setup); described by the hint, and the error while it shows | none (a refused submit moves focus) |
| WaysChoice options | checkbox | "Slack", "Your coding agent session"; each note as its description | none |
| Slack check result | status | its text | polite |
| SlackPlaceChoice | radiogroup in a fieldset | the visible legend "Where in Slack the factory talks with you"; described by its hint | none |
| SlackPlaceChoice options | radio | "In a channel", "In a direct message with the app"; each note as its description | none |
| DmPerson | textbox | "Slack member ID"; described by its hint, and its error while it shows; marked invalid while it has an error | none (a refused save moves focus) |
| "Copied." after copying a manifest | text | - | polite |
| PersonReviewsRow, each kind | group (a `fieldset` named by its title through `aria-labelledby`) | "Kind <n>" | none |
| PersonReviewsRow, Remove | button | "Remove kind <n>" | none |
| PersonReviewsRow, Name and Description | textbox | "Name", "Description"; the hint, then any error, as its description; marked invalid while it has an error | none (a refused save moves focus to the first invalid field) |

### Contrast Requirements

| Element | Foreground | Background | Ratio Target |
|---------|-----------|------------|-------------|
| Body text | `color-text` | `color-bg`, `color-raised` | 4.5:1 (lowest measured 14.5:1 light, 14.5:1 dark) |
| Muted text | `color-text-muted` | `color-bg`, `color-raised` | 4.5:1 (lowest measured 5.4:1 light, 6.6:1 dark) |
| Accent text and links | `color-accent` | `color-bg`, `color-raised` | 4.5:1 (lowest measured 5.8:1 light, 8.3:1 dark) |
| Status text | `color-ok`, `color-fail` | `color-bg`, `color-raised` | 4.5:1 (lowest measured 5.6:1 light, 7.1:1 dark) |
| Primary button text | `color-on-accent` | `color-accent` | 4.5:1 (measured 6.3:1 light, 8.9:1 dark) |
| Field borders | `color-field-border` | `color-bg`, `color-raised` | 3:1 (lowest measured 3.6:1 light, 3.4:1 dark) |

## Copy on Screen

The dashboard's sentences are written for the owner as reader: a sentence stays when it changes what the owner does or understands at that place, or when leaving it out would make the rest misleading or unsafe. How the factory works, and what does not change the owner's choice, goes to the guide (README, GUIDE.md). Sentences are split rather than joined with semicolons. What the owner types (a Slack command, a terminal command) is set apart as typed text; identifiers and paths are in the mono face.

### Explained in the guide, not on screen

These are explained in `docs/GUIDE.md`:

- OpenCode has no hook: its own permissions deny the same commands the guard stops on Claude Code and Codex (pushes, merges, approvals and the owner's denied commands), and the paths the hook protects.
- Under Bypass the guard still holds on every CLI: the hook on Claude Code and Codex, the permissions on OpenCode.
- What the download holds: every record in time order, one per line: runs (with usage and cost), state changes, decisions and approvals with who gave them in Slack, each step's result, commits and merges. Tokens and other secrets are masked.
- How the product's commands are found at setup: the lead reads the repository, and the factory starts the product once to make sure.
- A goal change is kept in the records the downloads hold.
- A service that stops answering after it was connected shows on Now.
- The factory merges the exact commit that passed, once checks, required approvals and the owner's approvals for held changes are in.
- Slack's setup in a channel and in a direct message: which manifest to paste for each, what each asks Slack for, how to move between them (update the app's manifest, remove the app from the workspace and install it again, since Slack keeps the permissions it gave until the app is removed, then enter the new bot token), and where in Slack the app is removed and installed, that a direct message talks with one Slack member, and that commands there need no mention (`docs/GUIDE.md`).
- How to register Oven Spring's MCP server and status line in Claude Code and Codex, in "Answering from your coding agent session", which the registration line links to. The guide's Connect description and that section name the How you talk with the factory choice, not a Slack block or a Coding agent session switch (`docs/GUIDE.md`).

## Open Items

- Messages (S-05) waits on a change to the factory's rules (the language of messages to the owner); the prototype shows it. Until then it is not shown.
