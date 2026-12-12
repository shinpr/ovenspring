# Dashboard owner journey UI Specification

## Overview

After time away, owners can compare work against the sprint purpose, spot repeated effort and find requests they missed. They can investigate a run in context and change how its role works next time.

### Requirement Context

- [Dashboard owner journey](../prd/dashboard-owner-journey-prd.md), AC-112 through AC-128, covers P1–P8 of the [information and navigation design](dashboard-information-design.md#3-pages). Its weights and flows F1–F6 govern attention and navigation.
- [Factory recovery](../prd/factory-recovery-prd.md) governs pause and exception feedback on P1, P2 and P4, issue cancellation on P4 and limits on P8. Retry, restart (AC-039), reconciliation after outside changes (AC-063), escalation counts and recovery execution stay with the factory. Only their recorded effects and available destinations appear here.
- [Dashboard progress](../prd/dashboard-progress-prd.md) and the [existing UI specification](oven-spring-ui-spec.md#dashboard-redesign) preserve operations, local access, themes and accessibility. Setup, Slack messages and the coding agent session keep their own contracts.

### Design Source

| Source | Path |
|---|---|
| Prototype | [Dashboard owner journey](assets/dashboard-owner-journey/prototype.html) |

## Prototype Management

The prototype is an attachment. This specification and the Design Doc govern implementation.

- **Attachment path** — `docs/ui-spec/assets/dashboard-owner-journey/prototype.html`
- **Compliance premise** — Keep the Oven Spring wordmark, dashboard tokens and accessible controls. Follow the prototype's layout, spacing, labels, explanations and actions for the states below, with the exceptions recorded here.
- **How it is followed** — Fixed headings, control names, hints, role duties and status phrases come from the corresponding prototype functions. Substitute the actual facts identified below for all examples. Omit the prototype bar, page and state selectors, samples, requirement notes, simulated failures, fake credentials, copy confirmations and demonstration data. The hash router and sample identifiers illustrate destinations only. Use the product's validation, operations and error messages. Keep explanations beside the choice whose consequences they describe.

## External Resources Used

None. The attachment, components and tokens are local. Outbound links use destinations recorded by the product.

## Screen List and Transitions

### Screen List

| Screen ID | Screen Name | Description | Entry Condition |
|---|---|---|---|
| P1 | Now | Factory state and sprint work, AC-043, AC-114–118, AC-126–127 | Setup complete, root or Now |
| P2 | Decision material | Working prototype and answer destinations, AC-119 | Prototype notice, including earlier Slack links |
| P3 | Goal | Rewrite the product goal, AC-056, AC-112 | Goal or Rewrite |
| P4 | Issue | Outcome, position, supporting record and cancellation, AC-117–118, AC-122, AC-126–127 | Known issue |
| P5 | Run | Session and configuration, AC-111, AC-120–121 | Selected launch |
| P6 | Sprint record | Work and review evidence, AC-115, AC-124 | Selected current or past sprint |
| P7 | Records | Sprints, Events and runs, AC-123–124 | Records or existing history links |
| P8 | Settings | Configure the factory by task, AC-121, AC-125, AC-128 | Settings, task link or run role |

### Transition Conditions

| Source | Destination | Trigger | Guard Condition |
|---|---|---|---|
| Any dashboard entry | Existing setup | Open before setup completes | Setup gate still applies |
| P1–P8 | P1 / P7 Sprints / P8 Agent roles | Wordmark or Now / Records / Settings | Setup complete |
| P1–P8 | P3 → origin | Goal text or Rewrite, then Save goal or Cancel | Remember originating view including record, task, tab and filters. Return on success or cancel, using Now for direct entry without an origin |
| P1, P4, P7 | P6 | Sprint record, review evidence link, sprint reference or purpose | Record exists, including a review awaiting closure |
| Notice | P2 | Open `/issues/{key}/prototype` | Working occurrence, otherwise latest. Explicit `?sprint` selects only that copy |
| P1, P2, P5, P6, P7 | P4 | Issue link | Known key. Carry the recorded sprint when known so reopening never substitutes another occurrence |
| P4, P7 | P5 | Run link | Selected launch ID, including repeated attempts |
| P5 ↔ P8 | Selected role ↔ original run | Edit role settings / source run link | Use the launch's role and identity, even after visiting other role tabs |
| P1, P4, P7 | P8 | Fix prerequisite, inspect concurrency or follow event remedy | Open the task containing that setting |
| P7 | P7 | Sprints / Events and runs | Existing `/sprints` and sprint anchors resolve to list or named record. `/events` and `/activity` open the timeline with supplied filters |
| P1, P2, P4 | Slack, session or GitHub | Follow request or review work | Only available destinations below. Session guidance names where to act |

## Component Decomposition

### Component Tree

```text
DashboardShell
  P1 Now → SprintWork → RequestContext
         → RequestContext for waits without a row
  P2 DecisionMaterial → RequestContext
  P3 GoalEditor
  P4 IssueRecord → RequestContext, RunList, RecordDownload, CancelIssue
  P5 RunRecord
  P6 SprintRecord → SprintWork, RecordDownload
  P7 Records → Sprint index or Timeline → RecordDownload
  P8 SettingsWorkspace
     AgentRoles / SharedAccess / PaceLimits / MergeReview
     ProductPreviews / MemoryStorage / Connections / Communication
     Connections and Communication share Credential
```

Each heading describes a responsibility. The current overview supplies factory status, sprint, positions, waits and chosen ways. Use the selected sprint plan, review, issue history, decisions, events and launches for detail. Settings controls start from saved configuration and discovered choices. Only explicit edits change their drafts. The shell's read states apply to each polled view. All task editors inherit the workspace's save, refusal and cancel states. Dates and clocks use local time. Links require real targets. Missing optional references leave plain identifying text or no action. External links open a new tab.

### Component: DashboardShell

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Gated | Setup incomplete | Existing setup header and flow | Finish setup | AC-113 |
| Ready | After setup | Wordmark, reported repository and running version, Main navigation, Theme. Full linked product goal and Rewrite before main content. Mark Now on P1, Records on P6–P7 and Settings on P8 | Navigate without hiding the goal | AC-112, AC-071 |
| Update | Version reports newer release or installed binary | Retain update disclosure, release notes, install command and restart consequences for release, restart only for installed update | Expand or collapse instructions | AppHeader, AC-071 |
| Reading | Initial read or target changes | Clear previous target, withhold unknown facts | Read immediately | usePoll, AC-113 |
| Failed / stale | Read fails | Name unavailable view on initial failure. On later failure keep same-target content marked with last contact. On Now retain restart guidance and replace live assurance | Retry on poll, clear warning on recovery | Contact, FactoryStatus |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-112, AC-056 | When a destination is activated | Follow link | Open the guarded target above and update the page title | Current → destination | Keep missing-record feedback specific to target |
| AC-048, AC-071 | When a header control changes | Choose System, Light or Dark, or toggle update | Apply and remember theme per browser or reveal the matching steps | Selection or expansion changes | Omit unknown version facts |
| AC-113, dashboard performance | While visible and when returning | None | Refresh live state within one daemon poll interval using the existing visible five-second poll and return refresh | Read → current or stale | Reject late answers for replaced targets, preserve focus and drafts |

### Component: Now

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Working | Active sprint | State line, start date, reported sprint cost and record link above purpose heading. Show only nonzero work counts and SprintWork. Add “Nothing needs you” only with no waits | Inspect work without empty request, error or phase sections | AC-114, AC-116 |
| Paused | Owner or factory pause | Strong cause if supplied, what must be fixed first and that nothing new starts until resumed. Keep purpose, requests and held work visible | For chosen ways show session resume, channel `@<bot> !resume` or DM `!resume` even with notices off | AC-034, AC-037, AC-114 |
| Partly on hold / unreachable / settings not applied | Status reports prerequisite, service or configuration failure | Identify each missing prerequisite and fix, affected service and recovery, or configuration error and continued use of last usable settings | Link corresponding settings where applicable | AC-060, FactoryStatus |
| No running sprint | Proposing first or next sprint, waiting for suitable issues, or seeking approval | State as heading without purpose. Use tracker and open count to distinguish no issues from none serving goal. For approval show proposed purpose and proposed work | Follow proposal request | AC-114, AC-117 |
| Sprint exception / owner wait | Lead handling problem or sprint needs owner | Show interruption and what can resume. Keep unrelated work visible | Show RequestContext for owner action only | AC-036, AC-062, AC-064 |
| Review / applying agreements | Review in progress, awaiting owner or applying changes | Show reported review activity or agreement step. At review decision show what closure holds and “Key results and evidence” | Open P6 or follow request | AC-117, AC-124 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-114, AC-118 | When status or waits change | None | Follow the factory's reported status precedence. Render every outstanding wait once, inline with its issue or beside the sprint if unmatched, even during a stop | Prior overview → new overview | Keep stale warning on failed refresh |
| AC-114, AC-124 | When inspecting progress or remedy | Activate record or setting | Open named sprint or relevant task | P1 → P6 or P8 | No speculative destination |

### Component: SprintWork

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Overview | Sprint issues available | One row per issue in stable key order with key, title, current work or ending, In phase and Issue cost. Count in progress or on hold, waiting for you, waiting to start, merged and ended without merging separately | Open P4 | AC-114–116 |
| Active / on hold | Issue position | Show phase, activity, task number of total where known, exception or feedback when relevant. Replace active language with On hold when suspended. Keep phase context | Link available review PR | AC-114, AC-127 |
| Repeated work | Recorded reviews and corrections in phase | Show actual round and corrections for that work. Keep elapsed phase span from first start distinct from current run duration. Preserve repetition through a new run. Count neither parallel reviewers, retries nor preparation as corrections | Inspect runs and findings on P4 | AC-126 |
| Owner wait | Matching request | Waiting for you, phase and inline RequestContext | Follow action | AC-117–118 |
| Queued | Waiting to start | Name outstanding prerequisites, lost dependency needing the lead, or capacity and occupying issues as recorded | Keep capacity distinct from dependency | AC-062, AC-114 |
| Ended | Recorded ending | Merged, closed, dropped, canceled or held for review with recorded date and available reason. No active timer | Open that occurrence | AC-079, AC-114 |
| Time and cost | Across P1 and P4–P7 | Show elapsed phase time when known. Show a run clock only for a uniquely identified current launch on active work. Use a dash for inapplicable values. Sum reported USD at API prices for the named scope, including real zero. Show Pending for unpriced running work and Unreported for unpriced ended work, both if mixed, beside any subtotal. No runs gives a dash | Compare like scopes | AC-120, AC-124, AC-126 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-126, AC-127 | When an issue advances, pauses or waits | None | Update that row, counts and timing without regrouping | Same issue → new position | Omit unsupported round or time claims |
| AC-122 | When the owner investigates | Follow key or title | Open the same sprint issue | P1 or P6 → P4 | Shell read states |

### Component: RequestContext

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Issue decision | Pending question, approval, stop, recovery or escalation | Concise actual ask from decision text and kind, issue identity and held step or work. Name distinct still-waiting direct and indirect dependents from this sprint's plan. Use a chain only for a chain, list branches separately | Follow chosen conversation | AC-117, AC-062, AC-064, AC-085 |
| Sprint decision | Approval or review | Approval holds all proposed keys and available titles. Review holds closing this sprint and proposing the next. Other sprint stops name their recorded cause and needed action | Review via chosen ways | AC-117 |
| GitHub action | Owner merge or agreement PR approval / merge | Name the action, affected work and PR, with base when known. Keep matching ready notice separate from PR. A held merge decision still uses chosen answer channels | Open GitHub to review, approve there when required or merge | AC-118, AC-127, overview::merge_agreements |
| Delivery | Pending or unsent | Link matching Slack message when present. Label it as an answer only while Slack is chosen. Use Slack text for delivery without a link. Identify chosen session even without Slack. Show unsent state when Slack alone has yet to deliver. Unknown ways imply no answer instructions | Suppress superseded place links during redelivery | AC-049, AC-068, AC-109, decisionStatus |
| Preview | Runnable copy and preview offered | Link eligible Slack merge request or ready notice and identify eligible session merge request. A ready-only PR supplies no session preview action | Start there. Tests alone omit preview | AC-031, AC-066, AC-095, AC-127 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-117–119, AC-127 | While a wait is open | Follow message or PR, or use session | Keep conversation and decisions at the destination. Show no dashboard answer, approval, preview start or resume controls | Wait remains until resolved | Retain older and undelivered waits without invented links |
| AC-085, AC-086, AC-118 | When a wait resolves or its place changes | None | Update only affected requests and destinations from current facts | Pending → resolved or redirected | A preview alone leaves the decision pending |

### Component: DecisionMaterial

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Current approval | Selected issue occurrence has pending prototype approval | Issue key and title, approval question, prominent available answer ways, quiet held work and dependent keys above titled working frame | Inspect material and follow RequestContext | AC-119 |
| Earlier notice | Selected copy has no matching approval | Identify issue and prototype without live request language | Inspect copy or open P4 | AC-119, PrototypePage |
| Missing copy | Material unavailable | Identify unavailable prototype, preserve issue context | Follow known issue | AC-113 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-113, AC-119 | When a notice opens | Follow posted link | Resolve copy by transition table. Allow frame scripts within existing sandbox and response policy, isolated from dashboard origin and credentials | Notice → P2 | Never substitute another explicit sprint or another decision |
| AC-119 | When examining the issue | Follow issue | Keep selected occurrence | P2 → P4 | No link back to P2 from dashboard pages |

### Component: GoalEditor

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Initial / blank / unchanged | Current goal or trimmed draft | Labeled textarea and effect of saving. Subsequent runs receive the new goal, current purpose and issues stay, next proposal uses it | Disable Save goal with reason until nonblank and changed | AC-056, GoalView |
| Changed / saving | Valid edit or submission | Save goal and Cancel, saving feedback during request | Prevent repeat submission | AC-112 |
| Refused | Save fails | Keep draft and explain refusal | Correct and retry or cancel | AC-113 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-056, F3 | When a changed goal is saved | Submit | Refresh the linked goal and return to origin | Editing → saving → origin | Remain on refusal |
| AC-112, F3 | When canceled before saving | Cancel | Leave saved goal unchanged | Editing → origin | None |

### Component: IssueRecord

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Identified | Selected occurrence | Quiet key, sprint start link, tracker and PR links when available. Lead with outcome, then non-goals and position or ending using SprintWork vocabulary. Use title while outcome absent | Open sprint, tracker or PR | AC-044, AC-122 |
| Waiting | Live matching request | Place RequestContext beside the issue's position | Follow applicable action | AC-117, AC-127 |
| History | Recorded work | Runs with total beside phase history. Show reached phases and recorded start and end times, leaving ongoing spans open. Keep findings, answered decisions and documents on demand where present | Expand each independently | AC-122, AC-126 |
| Expanded | Disclosure open | Show decisions with actual question, answer, time and channel when recorded. Show finding count, source, round, finding, disposition and response or still unanswered. List document paths from recorded outputs, without claiming a live copy. Show recorded cancellation words where present | Collapse without changing selection | AC-044, AC-079, AC-122 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-079, AC-122 | When the occurrence changes | Navigate or receive refresh | Scope position, requests, history and runs together to the new work | Old → selected occurrence | Keep unavailable history distinct from an empty record |
| AC-122 | When an owner opens detail | Toggle disclosure or follow reference | Reveal the selected evidence or open the indicated record | Closed ↔ open or P4 → destination | Preserve readable sections on missing evidence |

### Component: RunList

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Available | Runs for this occurrence | Newest first with step, task or round when recorded, role, start, duration or running state and cost. Distinguish preparation from execution and keep retries identifiable | Open specific attempt | AC-120, AC-126 |
| Empty | No runs recorded | Omit empty run rows | Keep other issue material available | AC-122 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-120 | When a run is selected | Follow step | Open its session | P4 → P5 | Use selected run's read state |

### Component: CancelIssue

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Eligible | Live unfinished or live held issue | Quiet “Cancel this issue…” after record and download. Hide for archived or other ended work | Open or close without losing input for same occurrence | AC-067, IssueView.canStop |
| Expanded | Disclosure open | Explain work stops, PR closes, branch stays and tracker records cancellation. Optional reason names actual tracker. Final action names issue key | Submit deliberately | AC-067 |
| Sending / accepted | Request in flight or acknowledged | Disable repeat action even across disclosure toggles. Confirm acceptance then show recorded cancellation on refresh | Wait for update | CancelPanel |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-067 | When cancellation is confirmed | Submit optional words | Address the displayed occurrence and show acknowledgment | Expanded → sending → accepted | On failure retain words and permit retry |
| AC-067, AC-079 | When work is replaced | None | Close and clear old form and submission state | Previous → new eligibility | A stale submission cannot cancel replacement work |

### Component: RunRecord

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Loading / unreadable | Selected ID pending or failed | Reading the run or specific read failure | Retry with poll | AC-113, RunPanel |
| Running / ended | Launch available | Issue key and title if applicable, step heading with recorded context, Running or actual result and failure reason. Beside Session show role · This run, recorded CLI, model that ran when reported, otherwise requested model or default, effort or default, start, duration and cost | Inspect session | AC-120 |
| Session | Messages available | Ordered agent messages through latest, including all retained messages after completion. Render Markdown with raw HTML disabled. Full log opens actual CLI output in a new tab. Omit sample tool rows, reconstructed prompts and invented result summaries | Read full log | AC-045, AC-120, RunPanel |
| Empty | No messages | Distinguish nothing said yet from ended without messages | Keep full log link | RunPanel |
| Future runs | Same role's saved settings readable | Compare saved CLI, model and effort with recorded values. Name changed fields and current values, show defaults explicitly and claim equality only for comparable values. No historical inference for skills, instructions or MCP | Edit that role | AC-121 |
| Comparison unavailable | Settings unreadable | State comparison unavailable beside intact run facts | Keep role destination | AC-113, AC-121 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-120 | While the selected run updates | Read or open Full log | Preserve reading position, update messages and result for this ID | Running → ended | Report unavailable data separately |
| AC-121 | When tuning future work | Follow Edit role settings | Open the recorded role with source step, issue if present and start time linked back | P5 → P8 | Settings load failure stays explicit |

### Component: SprintRecord

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Active | Started, no review judgment | Purpose, status, start, run count and cost, planned key results verbatim in order and SprintWork. Keep existing cost by role, run counts, CLIs and API pricing explanation available with cost | Inspect issue | AC-115, AC-124, SprintsView |
| Reviewed | Review supplied, including awaiting closure | Show each written result with recorded Met or Not met and Evidence disclosure. Show actual dates only, cost, Issues and endings and Working agreements disclosures | Inspect evidence, scoped issues and changes | AC-041, AC-124 |
| Detail open | Disclosure selected | Matching evidence text, issue rows with titles and endings, or recorded changed agreement files. Distinguish proposed changes from applied ones and confirmed none from unavailable data | Open P4 from issue rows | AC-079, AC-124 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-115, AC-124 | When review judgments become available | None | Replace unjudged presentation with review and evidence on this sprint | Active → reviewed | Ending issues alone never supplies a judgment |
| AC-124 | When investigating a result | Toggle evidence or issue list | Reveal selected material in one action, reach runs through P4 | Closed ↔ open | Keep missing evidence explicit |

### Component: Records

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Sprints | Default Records destination | Records heading, Sprints and Events and runs links. Current then past sprints newest first with purpose link, start, status and cost. Show met count only for reviewed sprints | Open P6 | AC-115, AC-124 |
| Empty | No sprint records | Say none recorded | Timeline still reachable | AC-113 |
| Events and runs | Timeline selected | Keep same heading and navigation with current selection | Filter Timeline | AC-123 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-123, AC-124 | When a view or sprint is selected | Follow navigation or purpose | Show chosen history or record | P7 ↔ timeline or P7 → P6 | Keep read failures distinct from empty history |

### Component: Timeline

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| All | Initial entry without explicit filters | Errors now above filters when present. One newest-first list grouped by local day, using event time and run start. Each row shows clock, type, available issue and sprint references and message | Select Sprint, Issue or existing Show filter | AC-076, AC-123 |
| Run / event | Recorded entry | Run links show step, role, status or duration and cost. Events retain event sentence, error start, repeats, clearance, notice delivery and time, filter drops with key, reason and URL, failures with key and cause | Link known issues and listed sprints, identify others in text. Use purpose or start for sprint name | AC-045, AC-076, AC-079 |
| Errors now | Open errors independent of filters and notices | Preserve cause, since, first issue, repeats, latest occurrence, fix and notices-off setting link. Unknown while unreadable | Follow remedy | AC-077, ErrorsNow |
| Filtered | Any selection | List options across the whole history. All sprints or recorded sprint by start, All issues or key plus known title. Everything includes runs. Preserve errors and clearances or intake drops and failures as event-only Show choices. Show scoped download when selected | Change or clear independently | AC-123, EventFilters |
| Older / exhausted | More matching entries or end reached | Show older records while available. Retain already revealed rows on refresh | Load next matches | AC-113, EventsView |
| Empty / failed | No records, no matches or unreadable source | Distinct feedback for each. Identify incomplete list when one source fails | Change filters or retry on refresh | AC-113, AC-123 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-123 | When a filter changes | Select value | Apply combined criteria over complete history before paging. Use recorded attribution only. Keep unscoped events in unfiltered history. Preserve filter focus | Current → newest matching page | Never infer a past sprint from the current issue alone |
| AC-123 | When older records are requested | Activate Show older | Extend ordered list without duplicates or lost matches | Partial → extended | Keep loaded entries on failure |
| AC-120, AC-123 | When inspecting a row | Follow issue, run or sprint | Open selected identity, retain investigation filters on return | P7 → P4, P5 or P6 | No fabricated record links |

### Component: RecordDownload

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Ready | P4 issue, P6 sprint or P7 scope selected | Quiet download labeled with exact key or sprint and JSONL. With both filters use the prototype's issue preference and label the full issue across sprints | Request existing masked export | AC-046, AC-047 |
| Preparing / failed | Download pending or rejected | Preparing with action disabled, then ready or visible failure | Retry after failure | DownloadPanel |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-046, AC-047, AC-123 | When a download is requested | Activate scope | Download that scope's complete masked audit file independently of visible rows and other filters | Ready → preparing → ready | Show failure with retry |

### Component: SettingsWorkspace

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Loading / unavailable | Enter P8 | Wait for settings and skill inventory. Report failure, including configuration read reason. If readable with a problem, show the problem above editable controls | Correct unusable values and save | SettingsPage, SettingsView |
| Ready | Data loaded | Task navigation in component tree order using the full task names below. Start on Agent roles unless targeted. Show the task heading, timing and directly editable saved values, with fixed rules and consequences beside choices. For **Pace and limits** and **Merge and review**, replace the prototype’s “From the next run” heading hint with timing beside the affected controls below, visible before saving | Save changes and Cancel disabled while unchanged except checks available independently | AC-125, AC-128 |
| Edited | Draft differs from saved scope | Compact Unsaved changes and sticky actions for current task. Use Check and save for connection or changed startup checks, Save changes otherwise and the role labels below. No persistent previous-values list | Reverting edits clears dirty indicators | AC-128 |
| Checking / saving | Submit | Show Checking… or Saving… and prevent conflicting submissions | Wait for result | AC-113 |
| Refused / failed | Invalid field, failed check or write error | Identify offending task and field or request failure. Reveal hidden invalid inputs including another role or credential replacement. Keep drafts. Failed validation or checks preserve every saved value in scope | Focus first invalid field or general failure, correct and retry | AC-128 |
| Saved / canceled | Confirmed success or Cancel | Show returned values or restore saved values, clear that scope's errors and dirty marks. Confirm outcome near actions | Keep selected task and role | AC-125, AC-128 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-125, AC-128 | When controls change | Edit, select or toggle | Update choices, consequences and applicable fields immediately, keeping focus on triggering control | Clean ↔ edited | Hidden inapplicable fields cannot block saving |
| AC-128 | When submitting a task | Save or Check and save | Validate together, save only that scope and refresh affected facts. Allow existing connection rechecks without an edit | Ready or edited → busy → saved | No partial save on refusal, including across grouped connections |
| AC-125 | When canceling edits | Cancel | Restore only this task, including all roles if on Agent roles | Edited → clean | No write |
| AC-125, AC-128 | When switching Settings tasks | Follow task link | Preserve role drafts across Access as below. Otherwise discard departed unsaved task edits and name discarded scope in status, including pending role edits if leaving the pair | Selected task → new task | Never announce preserved edits as discarded |

### Component: AgentRoles

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Selected | Agent roles entry | Run backlink when applicable. Above selector show saved permission mode and shared MCP names or None with Access for all roles link. Compare Lead, Executor, Reviewer and Analyzer by draft model, CLI and effort including defaults. Default selection Lead unless addressed. Show selected duty | Select role or consult access | AC-121, AC-125 |
| Editing | One or more changed roles | Edited on each changed tab and “Save 1 role” or “Save N roles”, “Cancel all” from every tab. Clean label “Save roles”. Applies from each changed role's next run | Workspace owns all role drafts through role and Access navigation | AC-007, AC-125 |
| CLI choices | Draft CLI | Model text with CLI default when blank. Claude Code and Codex offer default, low, medium, high, xhigh and max. Antigravity ends at xhigh and warns about personal hooks, skills, MCP servers, plugins and built-in skills. OpenCode uses provider/model and free-text provider variant | Show default effort when empty | AC-051, AC-091, RoleEditor |
| Repository skills / Instructions | Selected CLI | Checkboxes for discovered names and descriptions from .claude/skills for Claude Code, .agents/skills for Codex and Antigravity, both for OpenCode. Show searched folders and empty result. Explain addition to factory skills and prompt suffix | Choose zero or more and edit multiline instructions | AC-008, AC-009 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-125 | When changing role | Activate role link | Retain all draft fields, comparison, source run and markers. Focus selected link | Role → role | No save |
| AC-128 | When changing CLI | Choose radio | Warn before change, clear model and effort, retain compatible selections and instructions, name removed skills including draft selections | Old CLI → updated choices | Report unavailable skills at their role |
| AC-125 | When consulting Access | Follow shared link or task navigation, then Agent roles | Mark pending edits on return link. Restore selected tab, drafts and run origin even after Access save or cancel. Reflect saved access | Roles → Access → roles | Access failure also preserves roles |
| AC-125, AC-128 | When editing several roles | Save changed roles or Cancel all | Apply or discard together, independent of access | Edited → clean | On any refused role select it, retain all drafts and leave all roles unsaved |

### Component: SharedAccess

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Permission mode | Access for all roles | Auto default uses CLI checks. Bypass warns before save about skipped checks, deletion, history changes and command risks. Keep effective restrictions visible | Select one for every role from next run | AC-052, AC-054, AC-058 |
| MCP servers | Discovered and configured servers | Show name, discovery source and reported reach, including GitHub push or approval, Linear issue changes and Slack posting risks. Explain Antigravity additions | Select zero or many | AgentsSettings, AC-052 |
| Empty / missing | No definitions or selected server gone | Name searched sources when empty. Keep missing selections visible with launch failure warning | Restore definition or uncheck missing server | AgentsSettings |
| Denied commands | Guard settings | Fixed always-denied list from settings, separate editable patterns one per line. Explain wildcard, chain checks and production credential risk | Edit additional patterns | AC-054, sections.tsx Denied |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-125, AC-128 | When access changes | Choose mode, toggle servers or edit patterns | Update shared draft and warning. Save or Cancel affects access alone | Saved → draft → workspace outcome | Identify invalid selection without losing role edits |

### Component: PaceLimits

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Parallel work | Pace and limits | Required Issues at once. After settings reload, the factory uses the new limit the next time it schedules queued issues. Work underway continues and counts toward the limit. More parallel work uses agent plans faster | Edit concurrency | AC-128, sections.tsx Safety, `crates/daemon/src/sprint.rs` schedule |
| Round limits | Review rounds and CI fixes | Separate optional counts, blank unlimited by default. Reaching a limit brings in the lead | Edit independently | AC-036, AC-087 |
| Escalation | Send-back threshold | Separate optional count, blank off by default. At the threshold the lead asks the owner before sending the same work back, even at a simultaneous round limit | Edit threshold | AC-083–087 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-083, AC-084, AC-086, AC-087 | When counts change | Enter whole numbers of at least one or clear optional fields | Explain per-document, task and finished-change counts, including CI fixes with finished change. Owner-requested corrections are excluded. Answering escalation resets issue counts | Draft → workspace outcome | Identify invalid or missing required number |

### Component: MergeReview

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Who merges | Merge and review | You means ready notice and manual GitHub merge. Factory merges the exact passing commit after approvals. Required checks and approvals apply in both modes. The next merge check after settings reload uses the new choice, so switching to Factory can allow an already open pull request to merge, including one for working agreements. Required base branch names issue start and merge target | Check branch on GitHub before saving | AC-010, AC-011, AC-026–027, AC-128, `crates/daemon/src/pulls.rs` merge_by and `sprint.rs` poll_agreements_pr |
| Changes a person reviews | Zero or more kinds | Name, Changes covered and Remove together per kind. Matching kinds named in ready notice for You, owner approval of commit for Factory | Add review kind or remove any entry | AC-069 |
| Factory approvals | Merge policy | Distinguish fixed holds on factory configuration, agreements, knowledge and repository agent instructions in either mode from factory approval categories declared in design. Manual mode leaves all merges to owner | Expand additional path patterns | AC-014, AC-028 |
| Additional paths / Review bots | Saved rules or draft | Count categories with nonblank patterns out of five. Schema, external connections, infrastructure, CI and external contracts use one pattern per line with prototype examples and within-folder versus across-folder wildcards. Bot accounts one per line alongside write-access reviewers | Edit even with manual merge selected | sections.tsx HeldRow, Merging |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-069, AC-128 | When switching merger or editing rules | Select merger, toggle paths or enter values | Update matching consequences and category count, preserve entries | Current → edited | Reveal refused paths |
| AC-069 | When kinds change | Add or Remove | Focus new Name after Add. After removal focus next Name, previous Name or Add in that order | List → updated list | Keep errors attached to surviving entries |
| AC-069, AC-128 | When submitting kinds | Save task | Trim, ignore entirely blank entries and allow removing all | Draft → workspace outcome | Reject missing half or repeated trimmed name at that entry |

### Component: ProductPreviews

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Commands | Product and previews, Start the product | A separate running copy per issue. Optional Prepare before each start, required Start on $PORT and optional readiness URL using $PORT. Explain changed commands are tried once and apply from next start | Preview guidance follows eligible Slack or session flow | AC-066, AC-127 |
| Nothing to run | Tests alone | Hide command inputs and explain no preview | Saving clears startup commands | RunChoice, setup.rs settle_app |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-066, AC-128 | When changing startup | Choose mode, edit and save | Show applicable inputs. Check changed commands by starting one copy | Draft → checking → saved | Refuse blank start, show startup failure and last output when available, retain saved commands |

### Component: MemoryStorage

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| In the repository | Agreements and knowledge, default | One storage choice for both. Show required tracked working agreements and knowledge folders with purposes. Explain sprint-close pull request | Edit both paths | sections.tsx KeptRow, FolderRow |
| Only on this machine | Local storage | Hide and retain repository paths. Factory chooses local location. Existing files stay in place on either switch | Return to repository to edit paths | AC-125, P8 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-128 | When storage changes | Select location | Update visibility and describe where future changes go before saving | Repository ↔ machine | Show refused path at field |

### Component: Credential

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Held | Saved credential | Identify service and last four characters only | Replace explicitly | AC-013, SecretSetting |
| New / replacing | None held, replacement selected or new token needed | Password field with source instructions, mandatory when connection needs a new secret. Keep saved credential available for optional replacement | Enter without showing saved contents | AC-012, AC-128 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-113, AC-128 | When managing a saved secret | Replace or Keep saved credential | Focus new input or clear proposed replacement and return focus to Replace | Held ↔ replacing | Reopen refused field with associated reason. Never echo a secret in feedback |

### Component: Connections

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| GitHub | GitHub and issue tracker | Actual origin repository and last checked acting login where known, signed-in gh or saved token. Explain author and approval consequence | Offer Use a GitHub token or replace saved token | AC-012, GitHubRow |
| GitHub Issues / Linear | Tracker choice | Repository issues or Linear unstarted and started issues for one team (such as Todo and In Progress). Linear reveals required team key and new or retained API key with lookup guidance | Change tracker and see where progress is recorded | AC-012, TrackerRow |
| Intake | Either tracker | Filter command, blank admits all candidates. Rejected issues never reach agents. Required sub-issue depth defaults to one top issue per task, greater depths take smaller pieces on next tracker read | Edit filter and depth | AC-072, AC-089 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-125, AC-128 | When tracker changes | Select tracker | Keep intake controls. Hide Linear fields on GitHub Issues and exclude unused Linear drafts | GitHub Issues ↔ Linear | Require whole depth ≥1 and applicable credentials |
| AC-012, AC-128 | When checking connections | Check and save | Show updated account and connection facts only after checks succeed | Draft → checked | A failed tracker check leaves GitHub and tracker values intact |

### Component: Communication

#### State x Display Matrix

| State | Trigger | Display | Interaction / Recovery | Source |
|---|---|---|---|---|
| Ways | Communication | Equal Slack and Coding agent session checkboxes. Slack includes reminders and lead conversations. With both, decisions reach both and either can answer. Neither selected shows prompt to select a way | Choose at least one | AC-098, AC-099 |
| Session | Selected | Claude Code or Codex registration guidance for MCP and status line, versioned guide link when known. Anyone responding through repository MCP counts as owner. Approvals record MCP only | No named session owner input | AC-100, WaysChoice |
| Slack off / returning | Deselected or saved connection reselected | Hide Slack fields while off, retain saved connection and members. On return show retained details and upcoming check. Distinguish active connection last checked at save | Recheck on enabling | AC-098, WaysEditor |
| New Slack | No saved connection | Place-specific manifest, create app, enable Socket Mode, create app-level token with connections:write and install. Require bot token and app-level token. Keep member ID and token lookup help | Copy manifest and check complete details | AC-107, SlackPart |
| Channel | Channel selected | Invite app first, require channel ID. First connection takes owner's member ID, then one or more owner IDs one per line. Only listed members answer, approve or pause. Warn about removing own access | Edit members | AC-012, AC-105 |
| Direct message | DM selected | Exactly one member ID and no channel input. Retain previous channel for switching back. With several former owners require explicit choice and warn others lose access | Edit recipient | AC-106, AC-108 |
| Moving | Change Slack place | Show new manifest, replacement, removal and reinstall steps, prompt for new bot token. Explain pending requests move and former posts stop before saving | Keep app token unless replaced | AC-109, SlackFields |
| Error notices | Any communication choice | Independent Send error notices checkbox, on by default. Explain Slack start and clearance once each and session ongoing errors for selected ways. Off leaves all errors in Records and self-pause notices intact | Change immediately on save | AC-037, AC-077–078 |

#### Interaction Definition

| Criterion ID / Reference | EARS Condition | User Action | System Response | State Transition | Error Handling |
|---|---|---|---|---|---|
| AC-098, AC-105, AC-128 | When ways or place change | Toggle way or choose place | Recompute fields, access, notice effects and required checks. Exclude inactive Slack edits | Draft → revised draft | Reject missing ways, invalid member count or missing details |
| AC-107 | When setting up or moving Slack | Copy manifest | Copy actual manifest for selected place and announce completion | Ready → copied | Report failure without claiming success |
| AC-113, AC-128 | When new Slack details are complete | Pause typing, blur or Check again | Show checking then current check result only. Check applicable connection before saving | Checking → valid or refused | Discard stale results and offer retry |
| AC-078, AC-109, AC-128 | When saving communication | Submit task | Apply chosen ways, access and notices immediately on success | Draft → saved | Preserve previous choices and credentials on refusal |


## Design Tokens and Component Map

### Environment Constraints

Preserve current Chrome, Safari and Firefox support on macOS and Linux, System, Light and Dark themes and English UI. Keep the local-only web dashboard and existing cross-site protections (AC-055). Use the repository's bundled fonts.

#### Responsive Behavior

| Breakpoint | Width | Key Changes |
|---|---|---|
| Wide | ≥960 CSS px | Four aligned work columns, issue history and run context alongside primary content, Settings task navigation beside editor |
| Intermediate | 760–959 | Stack split views and wrap task navigation above editor. Pair issue and position with explicitly labeled phase time and cost, request below |
| Narrow | ≤759 | Full goal below label and Rewrite, two roles across, stacked field pairs, repeated description under its own Name and Remove, event message below metadata, stacked phase and result details |
| Compact | ≤600 | CLI choices in two columns where they fit |

### Existing Component Reuse Map

Paths relative to `dashboard/src/`. Component directories below refer to their same-named TSX file. Extend the dashboard surface while preserving shared setup behavior.

| UI Element | Decision | Existing Component | Notes |
|---|---|---|---|
| DashboardShell | Extend | `app/App.tsx`, `app/Shell.tsx`, `components/AppHeader`, `components/GoalBand` | Three links, goal prominence, new record destinations and return context |
| Identity, contact and links | Reuse | `components/Wordmark`, `components/Contact`, `components/ExternalLink`, `api/usePoll.ts`, `theme.ts` | Existing behavior |
| Now | Extend | `app/now/NowView.tsx`, `components/FactoryStatus` | Purpose leads, status remains visible alongside requests |
| SprintWork | Extend | `components/Glance/Glance.tsx`, `lib/vocabulary.ts`, `lib/time.ts` | Combine position variants into one stable row with time, repetition and cost shared with P6 |
| RequestContext | Extend | DecisionRow in `components/Glance/Glance.tsx`, `lib/ways.ts`, `lib/resume.tsx` | Add impact and separate conversation, preview and PR destinations |
| DecisionMaterial | Extend | `app/issue/PrototypePage.tsx` | Match request and copy, keep sandbox |
| GoalEditor | Extend | `app/goal/GoalPage.tsx`, `app/goal/GoalView.tsx` | Restore origin on success |
| IssueRecord | Extend | `app/issue/IssuePage.tsx`, `app/issue/IssueView.tsx` | Lead with value, add scoped disclosures |
| RunList | Extend | `components/RunLine` | Link actual run and show comparable costs |
| CancelIssue | Extend | `components/CancelPanel` | Name the key on the final action and place after record with existing occurrence guard |
| RunRecord | Extend | `app/RunDrawer.tsx`, `components/RunPanel` | Full page with complete retained messages and role comparison in place of modal |
| SprintRecord and Records index | Extend | `app/sprints/SprintsView.tsx` | Separate selection and detail, include live review |
| Timeline | Extend | `app/events/EventsPage.tsx`, `app/events/EventsView.tsx`, `app/events/EventLine.tsx`, `app/events/EventFilters.tsx`, `app/activity/ActivityPage.tsx` | Combine run selection and paged event history, keep `app/events/ErrorsNow.tsx` |
| RecordDownload | Extend | `components/DownloadPanel`, `lib/download.ts` | Direct named scope with existing export and feedback |
| SettingsWorkspace | Extend | `app/settings/SettingsPage.tsx`, `app/settings/SettingsView.tsx`, `lib/settings.ts` | Replace single open row with task forms. Route fixes by setting, including branch to Merge and review, guard to Access and notices to Communication |
| Form controls | Reuse | `components/Field`, `components/Choices`, `components/Button`, `components/Warning` | Native labeled controls, errors and warnings |
| AgentRoles | Extend | `components/RoleEditor` | Edit selected workspace draft and compare across tabs |
| SharedAccess | Extend | `components/AgentsSettings`, Denied in `app/settings/sections.tsx` | One shared editor outside role controls |
| PaceLimits, MemoryStorage | Extend | Safety, KeptRow and FolderRow in `app/settings/sections.tsx` | Separate tasks with conditional inputs |
| MergeReview | Extend | Merging in `app/settings/sections.tsx`, `app/settings/PersonReviewsRow.tsx` | Group rules and repeated fields, preserve validation and focus |
| ProductPreviews | Extend | `components/RunChoice`, Product in `app/settings/sections.tsx` | Compare modes, adapt preview guidance |
| Credential | Reuse | `app/settings/SecretSetting.tsx` | Masked replacement and refusal focus |
| Connections | Extend | GitHubRow and TrackerRow in `app/settings/sections.tsx` | Joint check and save |
| Communication | Extend | `components/WaysChoice`, `app/setup/SlackPart.tsx`, SlackFields, OwnersRow and ErrorNoticesRow in `app/settings/sections.tsx` | Reuse place-specific checks and manifests inside direct Settings editor |

### Design Tokens

Use [dashboard tokens](../../dashboard/tokens/tokens.json) for values in both themes. The attachment governs presentation within this scale.

#### Color Roles

| Role | Token | Usage |
|---|---|---|
| Surfaces | `--color-bg`, `--color-raised` | Page, goal and fields |
| Text | `--color-text`, `--color-text-muted` | Primary facts and supporting facts |
| Action | `--color-accent`, `--color-on-accent` | Links, owner attention, focus and primary actions |
| Status | `--color-ok`, `--color-fail` | Positive states, stops and failures with text |
| Boundaries | `--color-line`, `--color-field-border` | Decorative separators and identifiable controls respectively |

#### Typography Hierarchy

Use `--font-sans` (Hanken Grotesk) with `--text-page-title`, `--text-lead`, `--text-body` and `--text-small`. Give the goal its prominent attachment treatment. Use tabular numerals for comparisons and `--font-mono` (IBM Plex Mono) with `--text-mono` for identifiers, paths and commands.

#### Spacing Scale

Use `--space-1` through `--space-7` for inline, field, row, section and column gaps. Align related facts across rows.

#### Elevation (Depth)

Keep surfaces flat with rules between groups. Give sticky save actions an opaque background.

#### Border Radius Scale

Use `--radius-control` for fields and buttons.

## Visual Acceptance

### Golden States

1. **Catch up** — In the attachment's normal state find GH-208 at round three after two corrections, 2 h 6 min in phase and 6 min in its run. Compare a merge, another ending, unreported cost and pending cost without an outcome score, forecast or health rating.
2. **Requests and interruption** — Switch to a question and a merge. GH-204 names GH-206 and GH-207 without duplicate issue rows. GH-208 leads to its PR. On pause the same work stays in place with a prominent remedy and accurate hold language. A proposal names proposed work. A review opens actual judgments and evidence before closure.
3. **Material and goal** — Open an earlier prototype notice, operate its frame, check available answer paths and verify unrelated requests stay absent. Rewrite the goal from filtered Records and return with filters intact.
4. **Investigate** — Follow a reopened issue in each sprint to its own history. Compare running and completed sessions. From r-301 land on Reviewer, from r-288 on Executor. The run stays distinguishable from future settings after editing.
5. **Tune** — Change two roles including skills and instructions. Visit Access with empty or missing servers, save or cancel there, then return to the selected role with both drafts and original run link. Reject a change on another tab, correct it and save together. Repeat with Cancel all.
6. **Edit by task** — Compare unlimited rounds with escalation off, wrap multiple review descriptions and remove the middle one. Switch startup and storage modes, GitHub Issues and Linear, channel and DM. Check field alignment and refusal focus with failed startup, GitHub and Slack checks. Saved values remain unchanged on refusal.

### Layout Constraints

Keep content within `--width-content`. Use the attachment's distinct compositions for overview, reading and editing. Allow long goals, titles, paths, model names and descriptions to wrap so decisive differences stay visible. Keep actions associated with their row at zoom and narrow widths. Contain overflow in long logs and the sandbox, without horizontal scrolling of the page. Avoid repeated cards, colored edge bars and layered progress bars.

## Accessibility Requirements

Meet WCAG 2.2 AA on P1–P8 in both themes (AC-048, AC-113). Check rendered journeys with keyboard and screen reader, including reflow at 320 CSS px, long values and refused submissions. Ensure minimum target size or sufficient spacing, visible focus and no focused control obscured by sticky actions.

### Keyboard Navigation

| Component | Tab Order | Key Binding | Behavior |
|---|---|---|---|
| Shell | Brand, update, main navigation, theme, goal, page | Tab / Shift+Tab, Enter, arrows in select | Focus main on page change, preserve focus during refresh |
| Requests, records and disclosures | Reading order within issue or record | Enter on links, Enter or Space on buttons and summaries | Toggle details locally. Permit keyboard entry to and exit from prototype frame |
| Timeline | Filters, download, entries, older action | Arrows, Enter, Space | Keep filter focus. Keep older action focused or move to first added row if action disappears |
| Settings | Task links, source and access links, role links, applicable fields, actions | Enter on links, arrows in radios and selects, Space on checks | Role links use native navigation. Focus selected CLI on role entry, selected role link on tab switch. Preserve focus through conditional updates |
| Forms | Labels and controls in reading order | Enter submits forms, textarea Enter adds newline, Space activates buttons | Honor Add, Remove, Replace and refusal targets above. Focus confirmation after task save or cancel |

### Screen Reader

| Component | Role | Accessible Name | Live Region |
|---|---|---|---|
| Shell | Named navigation, goal region, main with one primary heading | Main, Product goal, current page title, current link marked | Polite state and stale changes, alert on initial failure |
| Work and decisions | Labeled rows with associated fields and links | Key and title, phase, run time, issue cost and request associated even when column headings hide | Announce state changes once, omit clock ticks |
| Material and external links | Titled iframe, links | Prototype of selected issue, external destination with new-tab cue | None |
| Records and runs | Named sections, ordered messages, day lists, disclosures | Contextual run, sprint and evidence names, exposed expansion state | Announce filter results politely, keep polling lists quiet |
| Editors | Named forms, fieldsets, native controls and links | Settings and Roles navigation, current and Edited state, numbered review kind and Remove, explicit labels and associated hints and errors | Mark invalid fields. Announce checking, copy, save, discard, download and cancellation status politely, alert on submission failure |

### Contrast Requirements

| Element | Foreground | Background | Ratio Target |
|---|---|---|---|
| Normal text including hints, links and statuses | Text, muted, accent, ok or fail | Page and raised | ≥4.5:1 |
| Primary action | On-accent | Accent | ≥4.5:1 |
| Large text, active control boundaries and focus | Relevant text, field border or focus indicator | Adjacent surface | ≥3:1 |

Use words, shape or underline alongside color for selection, links, holds, errors and unsaved changes. Decorative marks stay hidden from assistive technology.
