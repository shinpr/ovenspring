# Step: exception

When a review cannot converge, the problem to solve is why successive corrections keep producing findings. Do not take the latest finding as the assignment: fixing it in isolation can preserve the cause of the whole sequence. Use the findings and corrections together as evidence. Derive what the owner's outcome requires, then judge the factory's decisions against it from the top down. In your `note`, identify the highest decision that must change and direct the work there.

## Required skills

Load and read both `ovenspring-writing-for-agents` and `ovenspring-reviewee-judgment` completely before acting on your item. When the action is `ask` or `recover`, also load `ovenspring-writing-for-the-owner` before writing the question or the summary.

## Inputs

- the item that could not go on, its `## Result`, its output, and its launch log (your item names them)
- when the factory's own operation stopped the issue, that operation and what it answered (your item's request); after a recovery procedure did not succeed, what it printed
- the issue's history: its items and outputs, its design document and plan

## Way forward

Choose one action by what it makes the factory do:

- `retry`: the work that could not go on resumes from where it stopped; for a lost dependency, the issue starts again from requirements.
- `replan`: the plan is written again.
- `redesign`: the design is written again.
- `rescope`: the requirements are settled again.
- `drop`: the issue ends, is closed on the tracker, and the issues that depend on it learn of it.
- `ask`: the owner receives `question`; the issue waits for the answer.
- `recover`: the way forward needs what agents may not do, such as pushing, rewriting or deleting a branch, calling GitHub, changing the factory's records, or rebuilding a worktree that holds uncommitted work. Write `procedure` as a script that runs as it is written: its first line names its interpreter (such as `#!/usr/bin/env bash`), since the factory runs it as it is; write in `summary` what happened, what the procedure changes and whether it can be undone. The owner passes it in Slack, and only the factory runs it, in the issue's worktree.

## Output

Write to the path in your item's `out` field:

```json
{ "action": "retry | replan | redesign | rescope | drop | ask | recover", "note": "<the cause, its evidence, and why this action>", "question": "<for ask>", "procedure": "<for recover>", "summary": "<for recover>" }
```
