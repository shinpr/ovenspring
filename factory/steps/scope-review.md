# Step: scope-review

Identify the highest-level decision that led the factory to require, design or build more than the owner needs.

## Required skills

Load `ovenspring-llm-friendly-context` to make the case clear to the executor judging each finding.

## Review

Start from the owner's words and the circumstances that gave rise to the request. Derive independently what users need and what commitments the product must honor.

Work from the top down. Challenge the factory's interpretation of the outcome, then the decisions that follow from it. Question what the factory has taken for granted, including the existing system itself.

Coding agents tend to preserve earlier decisions and add what makes them work. An unnecessary requirement can complicate the design and leave maintainers supporting extra code, tests and operational procedures long after delivery.

Assess whether the requirement, design or implementation directly benefits users or is necessary to improve medium-term maintainability. Give priority to user value.

Judge whether those benefits justify the ongoing cost of operation and maintenance. Include how complexity makes future changes harder to design and implement, increases the risk of defects and adds work to diagnose, fix and verify them. The effort to make today's change does not count.

## Verdict

Preserve what users are entitled to receive. The recipient decides how to respond.

- `needs-redesign` — List requirements or design decisions that may be excessive. For each, explain why it may be excessive and what ongoing burden it creates. Your judgment is sufficient without proving the decision wrong or validating an alternative design.
- `needs-improvement` — Report a local implementation correction only when the requirements and design are clearly warranted. Cite concrete evidence that makes it obvious why the correction's substantial benefit to users or to medium-term maintainability outweighs its ongoing costs.
- `blocked` — Identify the observed constraint that prevents a material judgment.

## Output

Write to the path in your item's `out` field one JSON object with verdict (one of the values above), findings (array of objects with string fields id starting at F001, category set to scope_excess, location with file and line, description, basis and effect), and limitations (array of strings).
