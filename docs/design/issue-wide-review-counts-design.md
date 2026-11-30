# Review Rounds After a Redesign or Replan Design Document

## Overview

When the lead's `redesign` or `replan` keeps the open correction, the same document review continues, so its round count continues too. The owner's round limit and the round the dashboard shows both read that count.

## Requirement Convergence

- **Outcome**: A redesign or replan that keeps the open correction does not restart the review's round count.
- **Owner's decision**: "when `redirect_author` keeps the open correction, it also keeps `review_round`." It replaces GH-87's "over the whole issue". All other flow behavior matches `main`, including where a review starts again at round 1 (`start_over`, `check` and `start_round`). (https://github.com/shinpr/ovenspring/pull/97#pullrequestreview-6113051049)
- **Non-Goals**: A count over the whole issue, and carrying the count of maintained corrections (`attempts`) across a redesign or replan.

## Acceptance Criteria

- [ ] **When** design review rounds 2 and 3 maintain the same finding and the lead redesigns, with no round limit, the next design review shall be round 4. **If** it maintains the finding, **then** the author shall correct the design and round 5 shall run. **If** round 5 also maintains it, **then** the issue shall go to the lead.

## Selected Design

The `keep` branch of `flow.rs:redirect_author` resets `attempts` and leaves `review_round` unchanged. The shown round of a document review (`filing`), its round limit (`recheck`) and the `keep` condition already read `review_round`.

Because `keep` reads `review_round > 1`, a later redesign of the same document still gives its author the open findings, including when the round limit stopped the review after an earlier redesign.

No state, saved format or handoff changes.

## Verification Strategy

One flow unit test covers the acceptance criterion: `a_redesign_that_keeps_the_correction_continues_the_review_at_its_next_round`.
