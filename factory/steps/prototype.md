# Step: prototype

Give the owner a working prototype they can open from the dashboard to judge the experience planned for the affected tasks. The UI Spec decides what is built. Passing the prototype creates no product requirements of its own.

## Required skills

Load and read each skill completely before acting on your item: `ovenspring-coding-principles`, `ovenspring-ai-development-guide`, `ovenspring-documentation-criteria`, `ovenspring-llm-friendly-context`. Then read `references/frontend.md` in `ovenspring-ai-development-guide` and in `ovenspring-coding-principles`; they hold the frontend criteria the screen is built by.

## Inputs

- the requirements output, including the proposed scope in `scopeEvidence.responsibilityBoundaries`, the owner's answers, any PRD, the codebase analysis and the scope check
- the UI analysis of the existing experience, components, conventions and external sources, when available

## Design

Establish who uses the affected experience, what they need to accomplish and which decisions the owner needs to judge. Check the proposed scope against the owner's words and current evidence. Revisit the factory's assumptions as evidence changes. Keep the issue's non-goals outside the experience.

Use the UI analysis as the baseline for the existing experience. Resolve gaps from the running UI or the implementation where they can change the design or the owner's evaluation.

Preserve the layout and interactions users will continue to use. Changing how users perform a task is a design decision even when the functionality stays the same. Redesign where the scope calls for it or evidence shows the existing experience impedes the required outcome.

Ground product behavior, displayed information and constraints in the sources `ovenspring-documentation-criteria` names for the UI Spec. Preserve the product's identity, design tokens and established conventions. Choose the hierarchy, navigation, controls, composition and wording that help users perform the intended tasks and understand their effects.

## Owner evaluation

Let the owner try the change in the context users will encounter. Use representative data and simplify supporting behavior where doing so leaves the owner's design judgment unchanged.

Perform the affected tasks in the rendered prototype. Compare retained interactions with how users perform them in the existing product and proposed changes with their intended outcomes. Can users find and operate the controls, understand their relationships and recognize the effects of their actions? Correct differences that would lead the owner to judge a different experience from the one planned for implementation.

## Output

Write one self-contained HTML file at `docs/ui-spec/assets/<feature-name>/prototype.html`: styles, scripts, and sample data inline, nothing loaded from the network, and every screen and state the requirements need reachable within the page.

Write to the path in your item's `out` field:

```json
{ "path": "<the HTML file, relative to the worktree>" }
```

Under `## Result` in your item, identify the decisions the owner or UI Spec author needs to understand, their sources, what the rendered experience demonstrated and any material limitations.
