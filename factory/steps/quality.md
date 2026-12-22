# Step: quality, merge-base

You own getting the worktree through the repository’s required quality checks and proving the requested outcome. Fix failures at their source, including pre-existing defects that prevent a required check from reliably establishing its result. Preserve the agreed behavior, exclusions and strength of the checks. Leave unrelated improvements alone.

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-coding-principles`, `ovenspring-testing-principles`, `ovenspring-ai-development-guide`, `ovenspring-external-resource-context`.

## Establish completeness

Read the request and supplied sources (`governing_sources`, `direct_scope`, or `governingDocuments` for merge-base). When supplied, `correction_findings` identifies the accepted corrections and their evidence. For merge-base, perform the requested merge and resolve conflicts first.

Before running checks, compare the worktree, including uncommitted changes, with the required outcome. If required behavior is missing or only a placeholder, report what remains to implement as `stub_detected`, even when there is no corresponding changed file. Judge actual behavior. A TODO or a legitimate default alone does not establish a gap.

## Verify and repair

Determine the applicable checks from the repository’s manifests, configuration and quality policy. Run them in the repository’s prescribed order where specified. Verify the outcome against the supplied success conditions, including the tasks’ Operation Verification Methods. Consult referenced external resources through `ovenspring-external-resource-context`.

A test proves behavior only when an assertion exercising it actually runs. Apply the testing skill’s Capability Probe Postconditions to prerequisite probes. For a failing UI E2E test, read `references/e2e.md` in `ovenspring-testing-principles` before choosing the repair.

Diagnose failures, apply the smallest sufficient correction and rerun the affected checks on the final worktree. A passing retry alone leaves a demonstrated intermittent failure unresolved. When a necessary correction or verification is beyond your authority or capabilities, complete the unaffected work and report the remaining obstacle to the lead.

## Output

Write one JSON object to your item's `out` path. Choose the result that describes the work.

### pass

All required checks pass and the required proof is complete. List only checks actually run. For each fix give its `type`, `category`, `description` and `filesCount`. Use an empty array when no fix was needed.

```json
{
  "status": "pass",
  "summary": "Overall quality check completed. All checks passed.",
  "checksPerformed": {
    "<actual-check-name>": { "status": "passed", "commands": ["<actual-command>"] }
  },
  "fixesApplied": []
}
```

### stub_detected

Use `null` for a file or location that does not exist.

```json
{
  "status": "stub_detected",
  "reason": "Required outcome is not fully implemented",
  "incompleteImplementations": [
    {
      "file": "path/to/file",
      "location": "method or function name",
      "description": "The required outcome that remains incomplete"
    }
  ]
}
```

### blocked

Explain what prevents completion, which checks or requirements are affected, and what must change to proceed. Identify any decision or authorization that belongs to the owner under Factory Rules.

```json
{
  "status": "blocked",
  "reason": "The remaining obstacle and its effect",
  "evidence": ["What you observed, tried and verified"],
  "needed": "The prerequisite, decision or authorization needed to finish"
}
```
