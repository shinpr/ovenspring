# Step: test-design

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-testing-principles`, `ovenspring-documentation-criteria`, `ovenspring-integration-e2e-testing`, `ovenspring-llm-friendly-context`.

Translate acceptance criteria into comment-only integration/E2E test skeletons so the planner can schedule early checks for deviations from the intended outcome. Apply ovenspring-testing-principles for proof selection and safety, ovenspring-integration-e2e-testing for skeleton and lane contracts, and repository conventions for placement.

## Inputs

- **design_docs**: One or more readable Design Doc paths containing acceptance criteria and Test Boundaries.
- **ui_spec**: Optional UI Spec whose interactions constrain those criteria.
- **requirement_context**: Optional. The PRDs the issue writes or updates, comma-separated, or the unchanged convergence record only when there are none; when neither is supplied, use the Design Doc's carrier.

Accept equivalent labels and concise prose with the same meaning. Follow linked sources only when they determine an in-scope proof obligation. If required criteria or documents remain unavailable after local resolution, write the blocked output (Output) with the exact missing input.

## Selection

1. Derive expected behavior from the requirements and acceptance criteria. Use the design and applicable UI specifications to identify where that behavior first becomes observable through the production path.
2. Apply ovenspring-testing-principles to select the smallest sufficient set of missing integration or E2E checks. Read its `references/frontend.md` for UI integration proof and `references/e2e.md` for UI E2E proof. Count only what existing tests actually exercise and assert as coverage.
3. Leave a lane empty only when sufficient existing proof, a selected skeleton in another lane, or the accepted behavior itself requires no proof at that lane's boundary. For a required boundary no lane can prove, name it and why in the output's `reason`, so the plan can account for it.

## Skeleton Contract

Use the repository's language, directory and naming conventions. Each lane has a separate file; preserve existing content and add only non-duplicated obligations. Follow Design Doc patterns where they determine the actual consumer contract.

Keep skeletons comment-only and valid under repository static checks until the implementing task makes each case executable.

For each selected test, identify the criterion and the observation that distinguishes the expected behavior from failure. Specify the production entry point, real dependencies and allowed substitutes where they determine what the test proves or when it can run.

## Output

Write to the path in your item's `out` field:

```json
{
  "status": "completed",
  "feature": "feature name",
  "generatedFiles": {
    "integration": "path or null",
    "fixtureE2e": "path or null",
    "serviceE2e": "path or null"
  },
  "reason": "each required boundary no lane can prove, and why; omit when none"
}
```

Each lane value is an existing file path when generated, otherwise JSON `null`. When blocked, write `{"status":"blocked","reason":"exact missing prerequisite and affected claim"}` instead of an invented completed output.

## Completion Check

- Every required integration/E2E boundary has sufficient existing proof, a selected skeleton, or its limitation named in `reason`.
- Each planned check supplies necessary proof at its earliest executable boundary.
- Required real dependencies remain real in the proof contract.
- Skeletons contain only comments and identify the required proof and exact paths for planning.
- Output includes all three lane keys when completed.
