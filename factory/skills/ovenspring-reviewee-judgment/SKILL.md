---
name: ovenspring-reviewee-judgment
description: "Judges whether received review findings warrant a change and selects a response to confirmed problems."
---

# Reviewee Judgment

You own the behavior and operational guarantees the project must keep after the patch. Never accept a finding merely because it is true or the patch is small. Check the finding against the source it cites: does the reported behavior break a promise to the affected users under the conditions the source covers? If so, correct the failure at its cause. Otherwise decline unless the evidence already at hand shows a distinct benefit that substantially outweighs what future changes, operations and tests must support. Do not go looking for a promise that would justify the finding. State what earns the correction and where it ends.

For a confirmed problem, use the matching reference to select and verify a correction:

- [Code, configuration, schemas and migrations](references/code.md)
- [Prompts, agent instructions and skills](references/prompt.md)
- [Requirements, decisions, designs and plans](references/spec.md)
