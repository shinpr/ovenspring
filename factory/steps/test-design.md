# Step: test-design

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-testing-principles`, `ovenspring-documentation-criteria`, `ovenspring-integration-e2e-testing`, `ovenspring-llm-friendly-context`.

Select the integration/E2E regression checks the acceptance criteria warrant so the planner can schedule early checks for deviations from the intended outcome. Apply ovenspring-testing-principles for proof selection and safety, ovenspring-integration-e2e-testing for skeleton and lane contracts, and repository conventions for placement.

## Inputs

- **design_docs**: One or more readable Design Doc paths containing acceptance criteria and Test Boundaries.
- **ui_spec**: Optional UI Spec whose interactions constrain those criteria.
- **requirement_context**: Optional. The PRDs the issue writes or updates, comma-separated, or the unchanged convergence record only when there are none; when neither is supplied, use the Design Doc's carrier.

Accept equivalent labels and concise prose with the same meaning. Follow linked sources only when they determine an in-scope proof obligation. If required criteria or documents remain unavailable after local resolution, write the blocked output (Output) with the exact missing input.

## Selection

1. Derive expected behavior from the requirements and acceptance criteria. Use the design and applicable UI specifications to identify where that behavior first becomes observable through the production path.
2. Apply ovenspring-testing-principles to decide which integration or E2E regression tests to add or adapt. Read its `references/frontend.md` for UI integration proof and `references/e2e.md` for UI E2E proof. Count only what existing tests actually exercise and assert as coverage.
3. Leave lanes with no selected cases empty. For required observations not covered by existing tests or selected cases, use `reason` to tell the planner what to check once and where, or which boundary cannot be verified and why.

## Skeleton Contract

Use the repository's language, directory and naming conventions. Each lane has a separate file; preserve existing content and add only non-duplicated obligations. Follow Design Doc patterns where they determine the actual consumer contract.

Keep skeletons comment-only and valid under static checks. For an adaptation, name the case to update so implementation replaces rather than duplicates it.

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
  "reason": "one-time checks and unresolved verification limits; omit when none"
}
```

Each lane value is an existing file path when generated, otherwise JSON `null`. When blocked, write `{"status":"blocked","reason":"exact missing prerequisite and affected claim"}` instead of an invented completed output.

## Completion Check

- Every required integration/E2E boundary has sufficient existing proof, a selected skeleton, or a one-time check or limitation in `reason`.
- Each planned check supplies necessary proof at its earliest executable boundary.
- Required real dependencies remain real in the proof contract.
- Skeletons contain only comments and identify the required proof and exact paths for planning.
- Output includes all three lane keys when completed.
