# Code Review Findings

## Quality Objective

Optimize for maintainability at the responsibility that owns the behavior. A durable code response keeps contracts coherent, dependencies directional, state ownership clear, and future changes localized while preserving required behavior.

## Evidence to Inspect

Inspect only the paths needed to establish the cause and affected boundary:

- the failing or questioned behavior and its callers;
- the responsibility that owns the relevant rule or state;
- public, serialized, persistent, generated, or integration contracts;
- representative repository patterns with the same responsibility;
- the tests that own the affected claims at changed boundaries;
- migration, rollout, and rollback constraints when state or compatibility changes.

Treat a reviewer's patch suggestion as evidence of intent, not repository authority.

## Cause and scope

Judge the cost of the simplest correction that preserves the commitment. If ownership, duplicated policy or conflicting contracts cause the failure, consider removing the mechanism or returning its decision to the existing owner. A local correction is sufficient when the owner is sound and it closes the failure for the supported uses that share the cause.

Weigh what future changes and tests would have to maintain. The reviewer's suggested patch and the size of its diff do not determine that cost.

## Verification Safety

Select proof at the test that owns each affected claim:

- a unit test for a changed rule whose cases one boundary test cannot prove;
- the integration or contract test at the boundary where changed consumer or provider behavior is observable;
- migration checks for persisted or serialized state;
- repository-required static, build, and regression checks.

When current tests cannot protect a preferred structural change, identify the exact unprotected behavior and the proof needed. Keep the preferred response visible, compare the cost of adding that proof, and state what an interim patch leaves harder to maintain. Missing tests constrain safe execution; they do not convert a patch into the best design.

Security, data-loss, and irreversible compatibility risks are hard safety boundaries. Escalate them even when the finding frames them as local cleanup.

