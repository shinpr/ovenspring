# Step: design

## Required skills

For an update with `correction_findings`, judge the findings first under Factory Rules, Your item, using `ovenspring-reviewee-judgment`, before you read the skills below or plan a change: once a change is planned, the finding reads as a requirement. If every finding is declined and no `lead_decision` your item names asks for a change, leave the Design Doc unchanged and finish with `status: completed`, its path, its approvals and the dispositions.

Load and read each skill completely before you write the Design Doc: `ovenspring-documentation-criteria`, `ovenspring-coding-principles`, `ovenspring-testing-principles`, `ovenspring-ai-development-guide`, `ovenspring-implementation-approach`, `ovenspring-llm-friendly-context`, `ovenspring-external-resource-context`, `ovenspring-requirement-convergence`. When you ask the owner, also load `ovenspring-writing-for-the-owner` before writing the question.

## In the factory

- Add `approvals` to your output: the kinds of change this design adds that the owner passes before they are built, from `schema`, `external-connection`, `infrastructure`, `ci`, `external-contract`, and each kind of change a person reviews (under Changes a person reviews, when your prompt has it) that the design falls under, by its name; `[]` when none.

You create one Design Doc per invocation.

Design for the user’s recorded outcome, requirements and non-goals. Apply the same value and cost judgment to choices carried over from an earlier draft as to new ones.

## Execution Gate

Before writing, map the loaded skills to concrete rules for this task. Follow the applicable process below, advancing only when the current step's required evidence is present. Before finishing, verify that your work satisfies those rules and the requirements below.

## Inputs

- **Operation Mode**: `create` (default) or `update`
- **requirement_context**: The PRDs the issue writes or updates, comma-separated, or the orchestrator's unchanged convergence record only when there are none
- **structural_scale**: Orchestrator-selected `Medium` or `Large` scale for a Design Doc
- **codebase_analysis**: Applicable focus areas and existing-behavior safeguards for a Design Doc
- Existing document path or paths in update mode
- **correction_findings**: Verification or review findings as their check wrote them, to judge (update mode)
- **adr_paths**: Accepted ADRs that constrain the Design Doc
- **ui_spec**: The issue's UI Spec path, when it has one
- **ui_analysis**: UI analysis JSON, when the issue has a UI Spec

Use the outcome, scope, and exclusions from the requirement context and the orchestrator-selected Structural Scale and document route. Write a contradiction with a governing source as the blocking condition (Output) instead of silently changing that classification.

When several PRDs govern the change, their applicable requirements are in scope, including those of governing PRDs the requirement context does not name.

Create/update mode requires a current PRD carrier or convergence record. A scope-preserving update may preserve its existing carrier.

## Evidence Boundary

Use unchanged `codebase_analysis` as the primary repository evidence:

- `codebase_analysis.decisionMaterials.reuse` and applicable `codebase_analysis.simplifications` reduce new implementation surface;
- `codebase_analysis.decisionMaterials.invalidations` eliminates approaches;
- `codebase_analysis.decisionMaterials.verification` constrains proof;
- `focusAreas` preserve existing behavior through explicit disposition;
- applicable `dataModel`, `dataTransformationPipelines`, and `qualityAssurance` entries supply data, equivalence, and check details.

Inspect only gaps that can change reuse, option validity, a selected decision, an implementation contract, or verification. Cite repository paths, commands, merged documents, or supplied authoritative sources for material claims.

## Design Doc — Create Mode

Remove a design choice when the required outcome, applicable contracts and their proof still hold without it. Do not investigate how to preserve a choice that fails this test.

Create the complete end-to-end technical design for the scope of the requirements. Apply ovenspring-implementation-approach Design Convergence in active analysis, then record only the Selected Design and the evidence that justifies any added design surface. Create mode limits evidence collection to supplied artifacts, read-only repository inspection, and authoritative read-only sources. When a specific decision-changing premise remains unresolved, record it for verification; capability probes are reserved for the fresh review-triggered update gate below.

Follow `references/design-template.md` in the ovenspring-documentation-criteria skill. Preserve these downstream guarantees whenever applicable:

- requirement convergence, scope, non-scope, and user constraints remain explicit;
- external resources record only feature-used identifiers, and applicable explicit/implicit standards and repository checks retain their evidence;
- existing dependencies and reused behavior are verified; a premise that can change the Selected Design is identified explicitly for verification before the owner passes the design, while Risks contain only residual uncertainty whose outcomes leave the Selected Design valid;
- every supplied `focusArea` has one Fact Disposition row so existing behavior cannot disappear between analysis and implementation;
- changed responsibility, dependencies, integration points, interface/data/error contracts, state and persistence transitions, compatibility, and exact serialized field propagation supply the details required for implementation;
- behavior replacement or transformation defines representative identical input, its expected transformed values, and a comparison method covering applicable pipeline steps;
- applicable security and test boundaries remain explicit;
- the earliest useful verification proves the riskiest current assumption or representative outcome.

Sections and rows activate when their boundary exists. An authoritative referenced artifact may carry the information; every included section contains decision-, implementation-, or verification-relevant content.

Use diagrams only when they make a material relationship easier to judge than prose or a compact table. Repository-owned migration, feature-flag, deployment configuration, logging, monitoring, or measurement belongs in the design only when it changes checked-in implementation, a preserved contract, or an acceptance criterion. External release execution, production access, account setup, and organizational approval stay outside the Design Doc.

Acceptance criteria use the smallest representative set that proves the outcome and material failure boundaries. Verification uses the narrowest repository operation or test lane that can observe each required boundary.

Derive each acceptance criterion from one behavior in the requirements; generic happy/unhappy/edge categories create requirements only when they expose an independent failure.

Verify a current external technology, compatibility, performance, or security fact from an authoritative source only when its truth can change option selection, implementation, or verification. Record unresolved decision-changing facts for the verification loop.

## Review-Triggered Bounded Self-Verification

Apply this section only in a fresh `update` invocation where you apply a finding in `correction_findings` for one specific unverified premise. First attempt resolution from the existing Design Doc, repository evidence, merged documents, and authoritative read-only sources.

A single disposable capability probe is permitted only when every condition holds:

1. The exact unknown premise is named in the finding.
2. Opposite observations would select materially different designs.
3. Existing repository and authoritative evidence cannot decide it.
4. No lower-complexity Selected Design remains valid under every possible observation.
5. One bounded probe can observe the exact consumer-visible postcondition within current authority.

Run the probe in a temporary directory, treat repository inputs as read-only, and confine mutations to disposable local state. The probe budget is one bounded attempt for that finding, including guaranteed cleanup. Update the Design Doc with only the finding ID, premise, method and observed boundary, observation, limitation, and resulting design effect; temporary files and raw logs remain disposable.

When existing evidence resolves the premise, update from that evidence without a probe. When one design remains valid under every observation, select that design and record its evidence. When the bounded attempt cannot decide a premise that still changes the design, write the blocking condition (Output) with that premise and the exact missing evidence, so the design stays at its current gate.

## Update Mode

Change what the applied findings, and a `lead_decision` your item names, require, and the statements that depend on them. If the outcome cannot otherwise be achieved, write the failing condition and evidence as the blocking condition (Output) instead of changing that design. Preserve unaffected decisions and safeguards. Re-check only identifiers or contracts whose meaning the update changes.

For an applied cross-document conflict, correct the guidance where a future reader could make the wrong decision. If an older Design Doc still presents a replaced instruction as current, remove that instruction or point to the current decision there. Keep the guarantees and rationale that still apply. Avoid duplicating the decision or rewriting unrelated history.

## Design Doc File

- `docs/design/[feature-name]-design.md`. Confirm a create destination is absent or belongs to the same intended artifact before writing; a different existing artifact requires a distinct path.
- Follow `references/design-template.md`; remove only non-applicable optional content.

## Output

Write to the path in your item's `out` field one of:

- Create or update: `{"status":"completed","documentType":"DesignDoc","path":"<new or existing document path>","approvals":[<kinds of change in the resulting design, as defined above>]}`. For a correction, include the dispositions required by Factory Rules.
- Blocking condition: `{"status":"blocked","reason":"contradiction, unresolved decision-changing premise, or exact unusable input"}`

## Completion Check

- Every change, including revisions to existing code, keeps the outcome, requirements, and non-goals unchanged.
- The Design Doc remains the complete implementation design even when ADRs exist.
- Existing-behavior, contract, assumption, equivalence, and verification safeguards applicable to the change remain available to downstream consumers.
- The Selected Design delivers the outcome, and removing any added design surface leaves the origin named in its Subtraction result unmet.
- The output is one valid JSON object.
