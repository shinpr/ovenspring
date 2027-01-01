# Step: test-review

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-testing-principles`, `ovenspring-integration-e2e-testing`.

## In the factory

- Your item names `changedFiles`, every file the task or correction changed from `diffBase` to `diffHead`. The factory derived this list; review the integration and E2E test files among them (`changedTestFiles`), identified by the generated file paths or the repository's test conventions.

Decide whether the changed tests give subsequent work reliable evidence of the behavior this task must deliver.

## Execution Gate

Before acting, map the preloaded skills to concrete rules for this task. Follow the applicable process below, advancing only when the current step's required evidence is present. Before finishing, verify that your work satisfies those rules and the requirements below.

## Preparation

Before reviewing, read these files; they hold review criteria beyond the preloaded skills:

- `references/frontend.md` in the ovenspring-testing-principles skill
- `references/e2e.md` in the ovenspring-testing-principles skill

## Input Parameters

- **diffBase**: Git tree or revision the reviewed change started from
- **diffHead**: Git tree of the worktree when the change ended
- **skeletonFiles** (optional): Test-design output listing the files with planned cases
- **taskFile** (optional): Task file containing governing sources, Operation Verification Methods, and optional Verification Focus for the changed tests
- **prior_feedback** (optional): Array of `{ id, disposition, reason?, evidence }` with the executor's judgment of each finding

## Findings Boundary

Report one stable ID per material gap in what the changed tests prove. Style, naming, organization and additional cases matter only when they affect the validity, clarity or reproducibility of that proof.

## Verification Process

### 1. Review Scope and Evidence

Read changed tests at `diffHead` (`git show <diffHead>:<path>`) and compare with `diffBase` for prior tests, skeletons and deletions. Establish the behavior due at this stage from the issue, applicable acceptance criteria and existing contracts. Use the task and skeletons to identify the planned proof.

#### 1-1. Select Review Path

Without `prior_feedback`, continue to Step 2 within the Review scope of your item.

When `prior_feedback` is present, complete the correction re-review here:
1. Reconcile every received item against the required behavior and current tests.
2. Mark an applied finding `resolved` when the tests distinguish the reported failure from permitted behavior and the correction preserves valid proof at the changed boundary. Otherwise, mark it `maintained` and state what the evidence leaves open.
3. Mark a declined item `withdrawn` only when current evidence no longer supports it; otherwise mark that item `maintained` with current evidence.
4. Emit one `{ id, prior_disposition, status, evidence }` entry in `prior_feedback_reconciliation` per received ID.
5. Derive status only from these reconciliation entries and write the output.

### 2. Proof Sufficiency

What material violation would pass, or what concrete result allowed by the contract would the changed tests reject? Report material gaps the available tests leave open, including omissions in the plan. Account for planned observations, any Verification Focus primary failure and coverage remaining after deletions.

### 3. Proof Integrity

- Exercise the claimed production boundary with only permitted external dependencies mocked. Apply Capability Probe Postconditions and Route Parity where applicable.
- For state changes and preservation, establish observable state before and after the action.
- Require executable assertions that distinguish correct behavior from the failure independently of the implementation. Intentional absence can be the expected result.
- Check that bounded fixtures and assertions hold independently of shared state, data volume, timing, randomness and execution order.

## Output

Write to the path in your item's `out` field one JSON object matching the schema below. For correction re-review, it carries only `status`, `testFiles`, and `prior_feedback_reconciliation`; initial-review issues are not repeated.

```json
{
  "status": "pass|needs_revision|blocked",
  "testFiles": ["[path]"],
  "qualityIssues": [
    { "id": "T001", "testName": "[test name]", "issueType": "basis_mismatch|aaa_violation|independence_violation|mock_boundary|proof_insufficient|route_parity|readability", "severity": "high|medium|low", "description": "[specific issue]", "expectedClaim": "[required behavior on the exercised path]", "actualImplementation": "[what the implementation actually does]" }
  ]
}
```

## Status Determination

- `pass`: No material proof gap remains.
- `needs_revision`: Required proof is missing or unreliable, or an assertion rejects a permitted result (`basis_mismatch`).
- `blocked`: Either Git input is unavailable, no integration or E2E test changed, or the required behavior cannot be established.
