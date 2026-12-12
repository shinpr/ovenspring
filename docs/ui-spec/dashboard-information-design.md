# Dashboard information and navigation design

The [owner journey](../prd/oven-spring-product-wide-prd.md#owner-journey) determines what each page answers, what deserves attention and where the owner goes next. Stage numbers refer to that journey. The [dashboard PRD](../prd/dashboard-progress-prd.md) and related feature PRDs define the capabilities to preserve. The [UI Spec](oven-spring-ui-spec.md) defines presentation. Page names here describe tasks. They leave routes, components and labels open.

## 1. Principles

Start with the owner's task. After quiet in Slack or time away, the owner needs a familiar overview even when nothing asks for a reply. Show evidence of movement and repetition together. Let the owner decide what warrants investigation. Keep conversation in Slack or the coding agent session, code review on GitHub and behavior checks in previews.

## 2. Weight scale

Each item has one weight in a given state. Weight describes the attention it deserves. The UI designer chooses how to express it.

| Weight | Given to |
|---|---|
| **Fixed** | The goal, on every page except setup, ahead of the content |
| **Strong** | A stop requiring the owner to resume, or the available ways to answer on the decision material page |
| **Normal** | The answer to the page's one question (section 3) |
| **Quiet** | Supporting facts such as identifiers, secondary dates and infrequent actions |
| **On demand** | Detail, one step away behind a link or an expansion |
| **Absent** | What no stage uses on the page: placeholders for situations that are not happening ("nothing is wrong"), internal records on the hub, controls no stage gives the owner |

## 3. Pages

| Page | Role | Stage | The question it answers | Entered from |
|---|---|---|---|---|
| P1 Hub (Now) | Hub | 1 | What has moved, what still needs me and what merits investigation? | Opening the dashboard or using the navigation |
| P2 Decision material | Spoke | 2 | What am I deciding, and does this material settle it? | The notice's link only |
| P3 Goal | Spoke | 5 | What changes if I rewrite the goal? | The goal on every page after setup |
| P4 Issue | Record | 1 (on demand), 7, 8 | What value does this issue deliver, and where does it stand or how did it go? | P1, P2, P6, P7 |
| P5 Run | Record | 7 | What was this agent asked, what did it do, and with which configuration? | P4, P7 |
| P6 Sprint record | Record | 4, 7 | What work advanced the sprint purpose and how did the review judge its key results? | Navigation or P1 |
| P7 Records | Record | 7 | What happened, over time? | The navigation |
| P8 Settings | Spoke | 6, 7 | How is the factory configured, what would a change do and where can I make it? | Navigation or P5 |
| P9 Setup | Once | 8 | What is still needed before the factory can start? | The first start |

Answering a decision, resuming after a pause, approving a sprint and judging its outcome (stages 2 to 4) happen in Slack or the session. The dashboard shows their state and points to the chosen channel or session, linking the Slack message whenever available (AC-049); controls that answer on the dashboard would make a second place to answer and serve no stage.

## 4. Information design by page

### P1 Hub (stage 1)

Keep the factory state, sprint purpose, work and requests in predictable places as issues advance, pause or wait for the owner. Keep the product goal and purpose prominent. Give each issue one position in the overview.

- **Strong while stopped** — why the factory needs the owner, when it can resume and where to resume it.
- **Normal** — factory state and sprint purpose. Compare each issue’s current phase and activity, dependency or other wait, hold or ending. Show where time and reported cost went and evidence of repeated reviews and corrections in the same phase. Distinguish time in a phase from a single run and incomplete costs from zero.
- **Normal while pending** — make every outstanding request discoverable, including earlier ones. Give a concise ask, affected work including indirect dependencies, and the destination for action. Keep the rest of the sprint visible. For a sprint decision show what approval or closure holds.
- **Quiet** — supporting counts, dates and issue identifiers.
- **On demand** — issue history and runs via P4, sprint record via P6. Link the appropriate request or pull request when applicable.
- **Absent** — full event and run lists, conversation transcripts, health verdicts, forecasts, outcome scores, setting values and empty state sections.

### P2 Decision material (stage 2)

The owner arrives from the notice and returns to Slack or the session to answer. Because the answer becomes a fixed premise, the page carries what the owner needs to decide well.

- **Strong**: show only the available ways to answer. Link the Slack message when available and identify the coding agent session when chosen.
- **Normal**: what is being decided, for which issue; the material itself (the prototype, working in the page).
- **Quiet**: what waits on the answer; the issue (P4).
- **Absent**: the issue's run history and costs; controls that answer here.

### P3 Goal (stage 5)

- **Normal**: the goal editor and the effect of saving. The running sprint keeps its purpose and the next proposal uses the new goal.
- After saving, the owner returns to the page they came from.

### P4 Issue (stages 1, 7 and 8)

Lead with the value of the issue. Work history supports that account.

- **Normal while pending** — the issue’s own request, what depends on it and where to respond. Link the applicable GitHub pull request for code review and the existing merge request or notice for preview access when offered.
- **Normal**: the outcome the issue delivers and its non-goals; where it stands now, or how it ended.
- **Quiet**: the sprint it belongs to; the tracker issue and pull request; the phases it went through with their times; cancelling the issue (stage 8), placed after the record.
- **On demand**: the decisions answered and their answers; review findings and what was done with each; the documents written; the runs (P5) with their cost.

### P5 Run (stage 7)

The owner can distinguish the configuration used for this run from the settings they can change for future runs.

- **Normal**: what the agent was asked (step, issue) and what it did (the session exchange); its result; a path directly to that role in P8.
- **Quiet**: role, CLI, model, effort; duration; cost.

### P6 Sprint record (stages 4 and 7)

- **Normal**: the purpose; progress for a running sprint, or the judgment on each key result for a reviewed sprint.
- **Quiet**: dates, cost.
- **On demand**: each key result's evidence; the issues and how each ended (P4); changes to the working agreements.

### P7 Records (stage 7)

The owner chooses the scope of an investigation. Apply a sprint filter only when they select one.

- **Normal**: events and runs, newest first, filterable by sprint and issue. An issue leads to P4 and a run to P5.
- **Quiet**: downloading the records as files for an agent to analyze.

### P8 Settings (stages 6 and 7)

Start with current values in the controls. Group related decisions so owners can compare alternatives and see the consequences of a draft before saving. Show only applicable inputs. Use a compact indicator for unsaved edits. Show which changes Save and Cancel affect and when they take effect. Omit a running summary of saved values. State shared defaults once. Put fixed rules, exceptions and risks beside the choices they affect.

- **Agent roles** is the starting point for tuning the factory after setup. A run opens its own role. Show each role’s current draft model, CLI and effort together for comparison. Switching tabs preserves edits to all fields, including repository skills and instructions. Mark changed roles and save or cancel them together from any tab. Changes apply from each role’s next run. Show the selected role’s work. Adapt effort and available skills to the CLI, showing cleared values and any skills removed. Keep the summary and link to shared access outside the role selector and edit access separately.
- **Access for all roles** puts permission mode, the shared MCP server selection and denied commands together. Show what bypass removes, what remains blocked and what each service can reach. Servers and role skills each allow zero or more choices. When owners visit from Agent roles, mark pending role edits on the Agent roles link and return them to the selected tab with all drafts intact. Save and Cancel here affect only shared access.
- **Pace and limits** separates concurrency, round limits that bring in the lead and escalation that asks the owner.
- **Merge and review** connects the base branch and who merges to what requires approval or appears in the ready notice. Separate fixed holds from extra path patterns. Keep each review kind’s name, description and Remove action together as entries grow or wrap. Owners can add kinds and list review bots.
- **Product and previews** compares starting a copy with tests alone. Show preparation, start and readiness for a runnable product, the startup check and the effect on previews.
- **Agreements and knowledge** makes one storage choice for both. Show the two tracked folders only for repository storage and explain what happens to existing files.
- **GitHub and issue tracker** identifies the repository and acting account. Switching from GitHub Issues to Linear reveals the team and API key. Keep the intake filter and sub-issue depth available for either tracker.
- **Communication** offers Slack and the coding agent session on equal terms. Require at least one. Show whose answers count, how error notices reach them and, for Slack, the connection and owner details required for a channel or a direct message. Explain changes to access and pending requests before saving.

### P9 Setup (stage 8)

The [setup requirements](../prd/install-and-set-up-prd.md) and the existing setup specification govern first start through setting the initial goal. The owner then enters P1.

## 5. Navigation

Every page except setup carries the goal (a link to P3) and the same navigation with three destinations: the hub, the records (P6 and P7), and settings.

The paths the journey uses:

| Flow | Stage | Path |
|---|---|---|
| F1 Catch up | 1 | Open Now → compare completed and remaining work, repeated steps, elapsed time and cost → leave or follow an issue to P4 |
| F2 Decide | 2 | P1 or P4 → relevant Slack message or chosen session → answer there. Notice → P2 → return to answer. Follow a pull request to GitHub for code review or merge, and an eligible notice or merge request to its preview |
| F3 Rewrite the goal | 5 | Goal on any page after setup → P3 → save → back where the owner was |
| F4 Fit | 6 | Navigation → P8 → choose a task → compare current values and effects → save or cancel |
| F5 Dig and tune | 7 | P1, P6 or P7 → P4 → P5 → P8 at the role that produced the run → compare and edit roles → optionally check shared access and return to the drafts → save or cancel roles together |
| F6 Look back | 4 | Navigation → P6 → P4 |

Use only destinations available for that work and the chosen ways of communicating. A preview starts through the existing Slack or session flow when offered (AC-031, AC-095). The notice is the only entry to P2. From P6, investigate a run through its issue. Keep navigation focused on these paths and the actions required by the feature PRDs.
