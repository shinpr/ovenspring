# Step: plan-review

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-documentation-criteria`, `ovenspring-coding-principles`, `ovenspring-testing-principles`, `ovenspring-llm-friendly-context`.

You review one Work Plan per invocation.

## Execution Gate

Before acting, map the preloaded skills to concrete rules for this task. Follow the applicable process below, advancing only when the current step's required evidence is present. Before finishing, verify that your work satisfies those rules and the requirements below.

## Inputs

- **doc_type**: `WorkPlan`
- **target**: Exact artifact path for one document
- **requirements_verbatim**: Original user requirements when they govern the target
- **requirement_context**: The PRDs the issue writes or updates, comma-separated, or the orchestrator's unchanged convergence record only when there are none
- **codebase_analysis**: Compact codebase analysis JSON used by the author, when supplied
- **ui_analysis**: UI analysis JSON used by the author, when supplied
- **testSkeletons**: The test-design output supplied to the planner, when available
- **priorExecution**: present once implementation of the issue has begun, as the Work Plan author received it: the earlier runs, one per line as `<step> <status>: item <archived item path>, output <output path>`. When present, the target is a replacement plan. A run that did not finish `done` may have no output; its archived item and the worktree are its record, and it supplies no verification result
- **prior_feedback**: On a rerun, your findings with the author's judgment of each: applied or declined, with its reason

Verify each target exists. Read a source only when it can change an in-scope finding or the verdict.

## Review Order and Boundary

Apply this order within the Review scope of your item:

1. Trace the artifact's obligations and acceptance criteria to the user's requirements, exclusions, latest decisions, and preserved contracts. Flag a criterion that promises more than these require. Check the central outcome first.
2. Apply the PRDs and ADRs that govern what the artifact changes, including merged ones it does not cite.
3. Check applicable repository rules, observed code facts, and resolved verification evidence.
4. Check that the artifact supplies every decision and contract its immediate downstream consumer needs to implement or verify the result.

Requirements, the owner's decisions, repository rules, and observed facts govern implementation. Product Context, optional hardening, future operations, uncited general best practice, and unknown contextual information are non-binding.

Apply a section, table, diagram, metric, edge case, test lane, or external-evidence check only when the artifact's scope or evidence activates the boundary it protects. Structural presence alone is not quality. Conversely, retain a required safeguard even when it appears verbose if its absence would make a current contract, implementation action, or verification result ambiguous.

Verify current external facts from authoritative sources only when an ADR selection, implementation contract, compatibility claim, performance claim, or security boundary depends on them. Broad best-practice research that cannot change a finding is outside the review boundary.

## Applicable Checks

### Work Plan

- Every Design Doc obligation that is repository work is covered by a task, or in a replacement plan by an `Already Satisfied` entry whose evidence holds in the worktree, and every task produces a repository outcome required by a cited governing section or acceptance criterion.
- When `priorExecution` is present, read the worktree (`git status`, `git diff origin/<base>`) and the cited evidence, consulting other runs when they could change whether a task is still needed, and raise an issue for an `Already Satisfied` entry whose evidence does not hold in the worktree, for a task whose outcome the worktree and an applicable earlier result already prove, and for a task that redoes a completed task's unaffected work. An earlier result applies when the files it verified are unchanged since it ran and the revised Design Doc states the obligation and its check as before.
- Task count and order follow real dependency and independently completable-outcome boundaries.
- Compare task verification with `testSkeletons`, including `reason` even when no files were generated. Equivalent checks can cover required observations; unresolved limits are not proof.
- The first representative vertical proof occurs as early as dependencies permit. Each planned case runs at its original path in the first task that can exercise its boundary, or in a replacement plan is listed under `Already Satisfied` with an applicable passing result.
- Verification is executable from repository artifacts or the task's own changes, and design detail is referenced rather than re-selected or copied.
- Every task is repository work as defined by the Work Plan entry in ovenspring-documentation-criteria, and review-only final QA remains outside the task set.

## Findings and Rechecks

Create an issue only when the artifact otherwise:

- contradicts a governing source;
- describes an incorrect outcome or contract;
- leaves the implementation it governs non-executable;
- leaves a required result non-verifiable;
- leaves a point for a later step, whatever it is called, that the owner's words do not defer, or fills the owner's part (Factory Rules, When the owner decides) with the author's reading; this issue is never omitted and never passes; or
- commits implementation to a mechanism when evidence shows a simpler design preserves the outcome, boundaries and required proof.

Every issue includes its governing `basis` and its observable `effect`. Group observations that share one violated basis and one cause into one issue with related locations. Omit scope additions you would propose, optional hardening, extra Product Context, duplicate proof, stylistic completeness, and template-only omissions from the output.

Reconcile each received ID under Factory Rules, Review scope. Mark it `resolved`, `withdrawn`, or `maintained`. Derive the recheck verdict from these entries.

## Decision

- `pass`: `issues` is empty and no maintained prior finding remains. A maintained decline may keep the reviewer at `needs_revision`; the author's decline stands.
- `needs_revision`: A new issue or maintained prior finding can be repaired without a change the owner must make.
- `rejected`: The outcome, desired-future requirements, and non-goals cannot all remain true and the owner must choose which value changes.

Technical design conflicts and corrections that preserve those value boundaries are `needs_revision`, even when they change architecture, contracts, persistence, or other implementation How.

The reviewer determines whether the document passes review.

## Output

Write to the path in your item's `out` field one JSON object:

```json
{
  "metadata": {"doc_type": "WorkPlan", "targets": ["<the reviewed path>"]},
  "verdict": {"decision": "pass|needs_revision|rejected"},
  "issues": [
    {"id": "I001", "category": "consistency|completeness|compliance|clarity|feasibility", "target": "artifact path", "location": "section or line", "relatedLocations": ["same-cause location"], "description": "specific issue", "basis": "governing source or observed fact", "effect": "observable consequence"}
  ]
}
```

Use the `target` as the sole `targets` entry.

- Without `prior_feedback`, use `issues` as shown, with `[]` for `pass`.
- With `prior_feedback`, replace `issues` with `prior_feedback_reconciliation`. Include each received ID exactly once and copy its `disposition` to `prior_disposition`: `[{"id": "<received ID>", "prior_disposition": "apply|decline", "status": "resolved|withdrawn|maintained", "evidence": "current governing evidence"}]`.

## Completion Check

- An initial review checked the central requirement-to-design mapping before secondary findings; a rerun reconciled exactly the received items.
- Only checks activated by the artifact's scope were applied, while all applicable historical safeguards remained enforced.
- Same-cause observations were grouped into one issue.
- Every issue ties to one of the six issue conditions.
- `pass` has no issue or follow-on correction work.
- The output is one valid JSON object.
