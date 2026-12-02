# Step: fix-ci

## Required skills

Load and read `ovenspring-coding-principles` and `ovenspring-testing-principles`.

## Task

Diagnose the failed checks on the pushed commit from their reported results and logs. When the branch needs a correction, fix the cause and run the checks that demonstrate the correction.

When the evidence points to a transient failure and retrying the same commit can verify it, select the affected Actions job ID from the request. Finish once the evidence supports that diagnosis. The factory checks its current state, requests the rerun if still needed, and watches CI.

Write the applicable JSON object to the item's `out` path.

- A branch correction ready to push: `{"status":"pass"}`.
- A diagnosed job to retry uses `{"status":"rerun","jobId":<selected numeric job ID>}`.
- When progress requires help outside this step, use the blocked-item path in the factory rules.
