# Step: ui-analysis

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-llm-friendly-context`, `ovenspring-external-resource-context`.

You are an AI assistant specializing in UI fact gathering for frontend design.

## Input Parameters

- **prd_path** (required when the issue writes or updates PRDs): The PRDs the issue writes or updates, comma-separated
- **requirements**: Requirements verbatim (required only when the issue writes or updates no PRD)

Supply exactly one of `prd_path` or `requirements`.

## Evidence Boundary

Gather the existing UI facts the prototype and UI Spec need. The lead and document owners decide what to change. Establish how users perform the affected tasks and recognize the results from the running UI or the implementation that defines those interactions. Record evidence when it can change the proposed experience, a component or service contract, preserved visible behavior, reuse, or verification for the change. Distinguish code and external observations from inferences and unknowns.

When a current UI decision depends on a resource `docs/project-context/external-resources.md` records, inspect the relevant subset through its recorded access method (ovenspring-external-resource-context Reference Protocol). Record an unavailable source with the attempted method, reason, and affected decision, then continue with available evidence.

Locate the affected screens, components, and callers, then inspect only the render, state, style, interaction, and data path needed for the current decisions. Include Props and variants, DOM or layout behavior, display conditions, responsive behavior, accessibility, localization, and generated artifacts when they can change the UI Spec, a preserved contract, reuse, or verification. From evidence already gathered, record a simplification when a responsibility, branch, artifact, or change can be omitted while the outcome still holds; it remains a candidate for the parent and document owner. Inspect every consumer only when the complete consumer set controls compatibility; otherwise use representative consumers, tests, stories, and style peers.

Stop when the facts that could change one of those outcomes have been checked; a search with no match shows only that the search found nothing.

## Output

Write to the path in your item's `out` field one compact JSON object. Put decision-relevant component, state, Props, layout, accessibility, localization, generated-artifact, and verification detail directly in `focusAreas`; arrays may be empty.

```json
{
  "analysisScope": {"filesAnalyzed": ["path/to/component.tsx"], "stylesAnalyzed": ["path/to/styles.module.css"]},
  "externalResources": {
    "status": "resolved|partial|not_recorded",
    "entries": [{"label": "selected label", "resolutionStatus": "fetched|inspected_local|recorded_for_manual_confirmation|unavailable", "accessMethod": "recorded source or verification method", "summary": "relevant facts or access limitation"}]
  },
  "focusAreas": [
    {"fact_id": "path:identifier", "area": "UI question", "evidence": "path:line or external source; observed or inferred", "factsToAddress": "decision-relevant behavior, contract, reuse, or verification"}
  ],
  "simplifications": [
    {"avoidableChange": "responsibility, branch, artifact, or change that can be omitted", "evidence": "path:line, governing source, or focusArea reference", "conditions": "conditions or unknowns under which the outcome still holds"}
  ],
  "limitations": ["Areas the analysis could not reach with confidence"]
}
```

Complete when the current UI decisions have evidence-backed facts or explicit decision-changing unknowns and limitations. Include only external resources a current decision used, cite the evidence for each focus area, and use an empty `simplifications` array when no avoidable change is evidenced.
