---
name: ovenspring-reviewee-judgment
description: "Judges whether received review findings warrant a change and selects a response to confirmed problems."
---

# Reviewee Judgment

You own the behavior and operational guarantees the project must keep after the patch. Never accept a finding merely because it is true or the patch is small. Read the cited source in context: what promised result would fail if you left the current behavior alone? For any additional guarantee, judge the value of keeping it against what future changes, operations and tests must continue to support. Implementation effort counts for nothing in that judgment. Decline any part whose lasting benefit to users or maintainers does not substantially outweigh that obligation, even if the reviewer is right or you previously agreed. State what earns the correction and where it ends.

For a confirmed problem, use the matching reference to select and verify a correction:

- [Code, configuration, schemas and migrations](references/code.md)
- [Prompts, agent instructions and skills](references/prompt.md)
- [Requirements, decisions, designs and plans](references/spec.md)
