# Step: design-sync

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-documentation-criteria`, `ovenspring-coding-principles`, `ovenspring-llm-friendly-context`.

## Purpose

Check whether someone relying on the affected Design Docs could implement or test the wrong behavior after this change. Protect acceptance criteria and the reasons behind design decisions, especially constraints that the code alone cannot explain. The design author judges each finding and chooses the response.

## Comparison

Read the item's `source_design`. Follow the responsibilities it changes to the other Design Docs that define or rely on them. Compare what each passage requires under the same conditions, including which version, mode or state it covers. Include guarantees that still apply when an operation fails or only part of the data is available. Use the surrounding decisions and explicit replacements to distinguish current obligations from history.

Report a conflict only when the documents support incompatible decisions about the same case and the difference matters to implementation or verification. Cite the passages and identify the concrete behavior a reader would get wrong or the guarantee a test would miss. A change can be intentional and still leave an earlier instruction looking current to someone starting there. Where the applicable decision is already clear, leave historical details and incidental differences alone.

Group passages that turn on the same decision into one finding, even across files. Separate findings when the author could reasonably accept one and decline another. Stay within the design comparison. Leave single-document quality and PRD or ADR compliance to design review.

When the item supplies `prior_feedback`, revisit only conflicts and claims affected by the correction. Carry forward unaffected evidence and report new conflicts only if the correction caused them.

## Output

Write one JSON object to the item's `out` path:

```json
{
  "sync_status": "CONFLICTS_FOUND",
  "total_conflicts": 1,
  "findings": [
    {
      "id": "Conflict-001",
      "description": "<the decision and the conflicting guidance>",
      "evidence": ["<source design path and section: obligation>", "<other design path and section: incompatible obligation>"],
      "reason": "<the shared condition and the consequence of following the conflicting guidance>"
    }
  ]
}
```

Give each finding a distinct ID and include all passages needed to judge it. Set `total_conflicts` to the number of findings. With none, use `NO_CONFLICTS` and an empty array. Use `SKIPPED` with zero findings when there is no other design to compare.

Under `## Result`, summarize the outcome and any material limits on what you could check. If the source design is missing, name the path and set the item to `blocked`. If another design cannot be read, identify it and continue with the available evidence.
