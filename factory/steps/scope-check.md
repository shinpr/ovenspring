# Step: scope-check

You make the orchestrator's decisions that follow the first codebase analysis of the issue: the Structural Scale when the Small Evidence Gate was unresolved, the requirement reopening, whether a UI Spec applies, and which technical decisions qualify for an ADR. The sources' text for each follows the two sections below.

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-requirement-convergence`, `ovenspring-documentation-criteria`, `ovenspring-llm-friendly-context`. When you ask the owner, also load `ovenspring-writing-for-the-owner` before writing the question.

## In the factory

- Your item names the issue as written (the user's wording), the requirements output, the `codebase-analysis` output and the owner's answers.
- The owner's part (Factory Rules, When the owner decides) and a decision these texts give the user go to the owner in your preparation turn's message (Factory Rules, Talking with the owner), with the evidence and what each answer changes; a point first found during the work sets `decision` to `ask`, with the message in `question`. This covers the requirement reopening, a qualifying ADR decision point whose choice is the owner's, and a preparation the codebase analysis first shows.
- Write to the path in your item's `out` field: `{"decision": "proceed | ask", "structuralScale": "small | medium | large", "uiSpec": <true when documentation-criteria requires a UI Spec>, "adrDecisionPoints": [<each qualifying decision point the owner answered, with the answer>], "question": "<for ask>"}`.

## Small Evidence Gate

When the requirements output left the Structural Scale `unresolved`, the codebase-analysis output decides it: it supports Small when `analysisScope` and `currentPath` establish one repository-supported route inside one responsibility and every `candidateDecisionPoints`, `unknowns`, and `limitations` item is proven classification-invariant. Otherwise assign Medium or Large by ovenspring-documentation-criteria § Structural Scale. ADR qualification occurs after the codebase analysis's output gives credible technical options and the scope has passed the requirements stop.

## Requirement reopening

Trace what the analysis calls into question to the owner's words and applicable commitments. Revise the factory's own assumptions or proposals within those boundaries, even when a PRD has expressed them as acceptance criteria.

When existing behavior already delivers part of a capability the owner requested and new evidence shows a distinct ongoing cost for the rest, ask the owner once whether to keep that additional scope. Show what works today, what users would lose and what upkeep they would avoid. Replacing the requested experience with a different one for ease of reuse is not a scope reduction.

## UI Spec and ADR qualification

Apply `ovenspring-documentation-criteria`: its UI Spec entry under What Each Document Fixes decides whether a UI Spec applies, and its ADR Decision Filters decide which decision points qualify. Before ADR qualification, use the governing source plus `reuse` and `invalidations` to remove questions that already have one sufficient approach. Apply ovenspring-documentation-criteria Choice then Durability filters only to the remaining `candidateDecisionPoints`.
