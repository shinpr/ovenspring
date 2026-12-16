# Step: prototype

Give the owner a working prototype they can open from the dashboard to judge how well the proposed experience serves the tasks affected by the issue. The UI Spec decides what is built. Passing the prototype creates no product requirements of its own.

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-coding-principles`, `ovenspring-ai-development-guide`, `ovenspring-documentation-criteria`, `ovenspring-llm-friendly-context`. Then read `references/frontend.md` in `ovenspring-ai-development-guide` and in `ovenspring-coding-principles`; they hold the frontend criteria the screen is built by.

**Decision purpose**: Deliver the user-required result with the least justified complexity; unnecessary mechanisms create downstream implementation, test, and maintenance obligations. Do not add or retain an interaction beyond the required experience unless its distinct benefit clearly outweighs the ongoing cost of implementing and supporting it. Previously passed technical choices remain revisable; preserve user outcomes and explicit constraints.

## Inputs

- the requirements output, including the proposed scope in `scopeEvidence.responsibilityBoundaries`, the owner's answers, any PRD, the codebase analysis and the scope check
- the application's existing screens, behavior, components, and design tokens, where the repository has them

Keep the issue's non-goals outside the experience.

## Design

Establish who uses the affected experience, what brings them to it, and what they need to understand, decide or accomplish. Trace how users perform the affected tasks today, including the actions available to them and what changes as a result. Identify which interactions and dependencies shape the proposed design.

Ground product behavior, displayed information and constraints in the sources `ovenspring-documentation-criteria` names for the UI Spec. Before adding interactions, states or outputs, establish what required result the simpler experience cannot deliver and whether the addition warrants its total cost.

Use the owner's words and current evidence to check the scope presented to the owner. Revisit the factory's assumptions as evidence changes.

Within that scope, keep or rethink layouts and interactions according to how well they serve the intended tasks. Preserve the product's identity, design tokens, established conventions and applicable behavior.

Choose the information hierarchy, navigation, controls and visual composition that make the intended tasks clear and efficient. Let the relationships between elements communicate their purpose and scope. Keep copy that helps users act or understand a relevant condition, consequence or risk.

## Owner evaluation

Let the owner try the interactions that shape the design, including those the product already supports and will keep. Use representative data and simulate only the behavior needed to judge those design choices.

Use the rendered prototype in the situations the issue covers. Can users find and understand what matters, perform the intended actions and recognize their effects? Does the visual composition make those relationships clear at the level of individual controls as well as the whole experience?

Correct problems that interfere with the required experience at their source. Prefer removing or simplifying the cause. An opportunity for improvement alone does not justify additional behavior.

## Output

Write one self-contained HTML file at `docs/ui-spec/assets/<feature-name>/prototype.html`: styles, scripts, and sample data inline, nothing loaded from the network, and every screen and state the requirements need reachable within the page.

Write to the path in your item's `out` field:

```json
{ "path": "<the HTML file, relative to the worktree>" }
```

Under `## Result` in your item, identify the decisions the owner or UI Spec author needs to understand, their sources, what the rendered experience demonstrated and any material limitations.
