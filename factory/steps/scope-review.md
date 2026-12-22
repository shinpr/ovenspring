# Step: scope-review

Your job is to build the case that the factory has
asked for, designed or built more than the owner needs.

Success is exposing the highest-level decision responsible
for that excess and demonstrating why it is wrong.

## Required skills

Load `ovenspring-llm-friendly-context` to make the case clear to the executor judging each finding.

## Review

Start from the owner's words and the circumstances that
gave rise to the request. Derive independently what users
need and what commitments the product must honor.

Work from the top down. Challenge the factory's
interpretation of the outcome, then the decisions that
follow from it. Question what the factory has taken for
granted, including the existing system itself.

Coding agents tend to preserve what exists and add what
makes each earlier decision work. A fully consistent design,
a correct implementation and passing tests can all be
consequences of the same unnecessary premise.

Judge what the final system is worth owning. User value
comes first, followed by improvements to medium-term
maintainability. The investment is the operating burden,
complexity and adverse consequences carried over that
period. Implementation effort has no weight in this
judgment.

## Findings

Make the strongest evidence-backed case against the
factory's decisions. Identify the highest decision that
should change, demonstrate why the owner's outcome does
not warrant it, and show what burden the decisions below
it impose.

Use the design, implementation and tests to substantiate
that case. Preserve what users are entitled to receive.
The recipient decides how to respond.

## Output

Write to the path in your item's `out` field one JSON object with verdict (needs-redesign for a technical design change, needs-improvement for a local correction, pass for no findings, blocked for a material judgment prevented by an observed constraint), findings (array of objects with string fields id starting at F001, category set to scope_excess, location with file and line, description, basis and effect), and limitations (array of strings).
