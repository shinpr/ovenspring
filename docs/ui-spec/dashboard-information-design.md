# Dashboard information and navigation design

The [owner journey](../prd/oven-spring-product-wide-prd.md#owner-journey) determines what each page answers, what deserves attention and where the owner goes next. Stage numbers refer to that journey. The [dashboard PRD](../prd/dashboard-progress-prd.md) and related feature PRDs define the capabilities to preserve. The [UI Spec](oven-spring-ui-spec.md) defines presentation. Page names here describe tasks. They leave routes, components and labels open.

## 1. Principles

Start with the owner's task. The most frequent visit is a glance between other work. Give that visit the hub. Give each deeper task its own place, reachable when needed. A notice can take the owner straight to decision material. Bring a fact forward only when the owner needs to act.

## 2. Weight scale

Each item has one weight in a given state. Weight describes the attention it deserves. The UI designer chooses how to express it.

| Weight | Given to |
|---|---|
| **Fixed** | The goal, on every page except setup, ahead of the content |
| **Strong** | Only what needs the owner now: a decision waiting on them (including a merge), where to answer on P2, or a stop until they resume the factory |
| **Normal** | The answer to the page's one question (section 3) |
| **Quiet** | Facts that support the answer: times, counts, costs, identifiers; actions the owner takes rarely |
| **On demand** | Detail, one step away behind a link or an expansion |
| **Absent** | What no stage uses on the page: placeholders for situations that are not happening ("nothing is wrong"), internal records on the hub, controls no stage gives the owner |

## 3. Pages

| Page | Role | Stage | The question it answers | Entered from |
|---|---|---|---|---|
| P1 Hub | Hub | 1 | Can I leave it running? | Opening the dashboard; the navigation |
| P2 Decision material | Spoke | 2 | What am I deciding, and does this material settle it? | The notice's link only |
| P3 Goal | Spoke | 5 | What changes if I rewrite the goal? | The goal on every page after setup |
| P4 Issue | Record | 1 (on demand), 7, 8 | What value does this issue deliver, and where does it stand or how did it go? | P1, P2, P6, P7 |
| P5 Run | Record | 7 | What was this agent asked, what did it do, and with which configuration? | P4, P7 |
| P6 Sprint record | Record | 4 (history), 7 | Did the sprint reach its outcome? | The navigation; P1 |
| P7 Records | Record | 7 | What happened, over time? | The navigation |
| P8 Settings | Spoke | 6, 7 | How does the factory fit our way of working, and how is each agent configured? | The navigation; P5 |
| P9 Setup | Once | 8 | What is still needed before the factory can start? | The first start |

Answering a decision, resuming after a pause, approving a sprint and judging its outcome (stages 2 to 4) happen in Slack or the session. The dashboard shows their state and points to the chosen channel or session, linking the Slack message whenever available (AC-049); controls that answer on the dashboard would make a second place to answer and serve no stage.

## 4. Information design by page

### P1 Hub (stage 1)

In the normal state, reading it takes seconds and asks nothing of the owner.

- **Strong, only while true**: each decision waiting on the owner (what is asked, which issue it concerns when applicable, and where to answer it); a pull request waiting for the owner to merge (AC-068), with its destination. Show a stop that needs the owner (why, when it can resume, where to resume).
- **Normal**: whether the factory is working; the sprint's purpose and progress toward that outcome; each issue of the sprint by who has it now: waiting on the owner, being worked on (and in which phase), waiting to start (and on what), ended (and how).
- **Quiet**: elapsed times, counts.
- **On demand**: an issue (P4), the sprint's record (P6).
- **Absent**: internal events, run lists, costs, setting values, an empty "errors" area, sections for states the sprint is not in.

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

- **Strong, only while true**: the decision waiting on the owner, and where to answer it.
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

Give the settings for the current task normal weight. Group them by what the owner is doing. State a shared default once.

1. **Fit to your way of working** (stage 6): who merges and the base branch; changes always held for the owner; kinds of change a person reviews; review bots; commands the agents may not run; how the product runs; where the working agreements and knowledge are kept; how strongly the repository's skills are read.
2. **Agents** (stage 7): per role, the CLI, model and effort, extra skills, additional instructions, MCP servers. The page can open at one role.
3. **Pace and limits**: issues at once, round limits, escalation.
4. **Connections and how you talk with the factory**: GitHub, the tracker, Slack or the session, who the factory answers, error notices. Set at setup and rarely changed.

### P9 Setup (stage 8)

The [setup requirements](../prd/install-and-set-up-prd.md) and the existing setup specification govern first start through setting the initial goal. The owner then enters P1.

## 5. Navigation

Every page except setup carries the goal (a link to P3) and the same navigation with three destinations: the hub, the records (P6 and P7), and settings.

The paths the journey uses:

| Flow | Stage | Path |
|---|---|---|
| F1 Glance | 1 | Open the dashboard → P1 answers → leave. No click is needed in the normal state |
| F2 Decide | 2 | Notice → P2 → answer in Slack or the session. From P1 or P4: the waiting decision → where it is answered |
| F3 Rewrite the goal | 5 | Goal on any page after setup → P3 → save → back where the owner was |
| F4 Fit | 6 | Navigation → P8, group 1 |
| F5 Dig and tune | 7 | P1, P6 or P7 → P4 → P5 → P8 at the role that produced the run |
| F6 Look back | 4 | Navigation → P6 → P4 |

The notice is the only entry to P2. From P6, investigate a run through its issue. Keep navigation focused on these paths and the actions required by the feature PRDs.
