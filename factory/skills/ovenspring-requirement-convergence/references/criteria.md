# Convergence Criteria

Judgment rules for the four convergence fields. Read when eliciting or evaluating them.

## outcome

One observable result the change must produce, not a feature list.

Drop a candidate that does not serve the requested outcome.

## requirements[] — layer separation

| Layer | Meaning | Buildable now |
|-------|---------|---------------|
| `current-state` | Behavior that already exists | No — these are facts, not work |
| `desired-future` | The change the user is asking for | Yes |

Evaluation requests, speculative ideas, and prescribed mechanisms stay in active request context as candidates. `requirements[]` and durable requirement/design documents receive only candidates explicitly promoted by the user to `desired-future`; an accepted ADR may retain evaluated options as decision history.

Flattening current state, desired future, and candidates into one requirement list makes a bloated plan look coherent because every item then reads as equally required. A symptom explains why the requested outcome matters. Once that outcome removes the symptom, do not turn the same wording into a further guarantee for circumstances in which the change cannot deliver it. Ask only if delivering the outcome itself requires the owner to choose.

An item is build-relevant when the repository change can satisfy it. A precondition held outside that change, such as legal or policy review, contract execution, release execution, or organizational approval, enters `requirements[]` only when the user's wording raises it. The owner's part (Factory Rules, When the owner decides) enters the hearing whether or not their wording raises it.

## nonGoals[]

Record the user's stated exclusions. Silence about other cases adds no decision.

## cost

Estimate rough lifecycle cost from affected responsibilities, contract consumers, reusable behavior, state/migration needs and existing verification support. Inspect enough representative behavior to decide whether an apparent reuse or structural match actually serves the requirement. Use analyzer evidence when supplied. Stop before implementation-level investigation once further detail cannot change scope, cost band or the user decision.

Record `cost` as one evidence-supported band and its remaining unknowns. When an unresolved condition could raise the band, state that condition and the higher-band consequence in the existing cost evidence so scope confirmation exposes the trade-off. A flow declares `cost` out of scope only where its own steps say so.

## Interpreting cost

Use `low-reversible` for an easily removed change, `medium` when reversal touches other work, and `high-irreversible` for a public contract, persistent data shape or dependency swap. The band describes the implementation's lifetime burden. It neither establishes a user need nor settles a product choice. When the remaining choice changes the value users receive, use the governing outcome and the owner's words; take an unresolved trade-off to the owner. Resolve technical choices from repository evidence within that boundary.

## Solution-in-disguise test

When a request names a mechanism rather than an outcome ("add a cache layer", "introduce a queue"), first determine whether selecting that mechanism is required to confirm the current outcome or scope. If it is, compare only the materially distinct repository-supported routes needed for that decision and include the named mechanism as one candidate. If it is not, retain the mechanism as an unelected candidate and continue without generating alternatives.
