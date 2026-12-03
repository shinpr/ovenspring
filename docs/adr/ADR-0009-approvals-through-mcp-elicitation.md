# ADR-0009 Count approvals given in an MCP elicitation form once the owner turns answering through MCP on

## Status

Accepted

`Accepted` records the currently selected means, not an obligation to retain it. When later evidence supports a smaller sufficient choice, update or supersede this decision while the outcome, desired-future requirements, and non-goals remain true.

## Context

Until now an approval counted only when an owner gave it in Slack. The factory records the identity Slack asserts for the presser, with a link to the message (ADR-0004, Context and Positive Consequences; AC-032). Approvals cover designs, sprint proposals, recovery procedures and held merges (AC-016, AC-028, AC-061, AC-064). The factory keeps them where no factory agent can reach them (AC-064, ADR-0006).

GH-108 lets the owner answer the factory's requests from their own coding agent session through Oven Spring's MCP server (ADR-0008). That server cannot tell the owner apart from the agent in the session, or from another program on the owner's machine that connects to it. An MCP elicitation form asks the user directly, but a hook can answer it too: Claude Code's Elicitation hook can answer for the user. A form can also be accepted without being shown: under an auto-approving policy, Codex 0.173.0 answers a form that asks for no field with "accept" and empty content (`codex-rs/codex-mcp/src/elicitation.rs`, `can_auto_accept_elicitation` and its caller, at `rust-v0.173.0`). The issue suggests that "the owner turning this on in Oven Spring's settings can be enough to trust responses through MCP, including approvals."

## Decision Point

- **Question**: Which approvals given outside Slack count, and with what identity?
- **Why a decision exists**: Approvals could stay Slack-only, with MCP answering questions only. Or approvals given through MCP could count once the owner turns the feature on. The choice moves the trust boundary ADR-0004 set and changes the approval record's shape.
- **Scope boundary**: AC-032, AC-092, AC-097 in docs/prd/owner-decisions-in-slack-prd.md; AC-012 in docs/prd/install-and-set-up-prd.md; AC-064 in docs/prd/factory-recovery-prd.md; ADR-0004.

## Decision

### Decision Details

| Item | Content |
|------|---------|
| **Decision** | While answering through MCP is on in Settings, an approval given in an MCP elicitation form counts, a merge approval included. The form asks for an explicit affirmative value, and only an answer that carries it is an approval; an "accept" without that value, such as one a CLI returns without showing the form, approves nothing. Oven Spring treats every answer to that form as the owner's, even one a hook gives (a hook supplies the same affirmative value), and builds nothing to tell them apart. The approval record says the approval was given through MCP instead of naming a Slack user. While the setting is off, no request can be read, answered or approved through MCP. Approvals in Slack keep the identity Slack asserts. |
| **Why this** | The owner's own trust decision, turning the setting on, replaces identity, so every approval can be given in the session without a trip to Slack. |
| **Known unknowns** | N/A |
| **Reconsider when** | The owner needs to know who gave an MCP approval, or to keep agents in their own session from approving. Or an MCP client gives elicitation answers an identity Oven Spring can check. |

## Rationale

The owner chose to count approvals given in an MCP elicitation form once the setting is on, merge approvals included, and to treat every elicitation answer as theirs (owner's answer on GH-108). Without this, the session could answer questions but every approval would still need a trip to Slack. The cost is that an MCP approval records no identity, and an agent or hook in the owner's registered session can approve without the owner reading the request.

### Options Considered

| Option | Product value from the requirements | Repository fit | Total complexity | Maintainability | Material trade-offs | Reversibility |
|--------|-------------------------|----------------|------------------|-----------------|---------------------|---------------|
| Approvals stay in Slack only; MCP answers questions | Reading every request and answering questions in the session; each approval still needs Slack | Keeps ADR-0004's boundary and the Slack-user approval record | The approval paths split by response kind | No change to the approval record | Each approval takes a trip to Slack, which GH-108 sets out to remove | Cheap |
| An MCP elicitation approval counts once the setting is on | Every response, approvals included, given in the session (AC-095 to AC-097) | Uses the Settings toggle pattern (`NoticesConfig` in `crates/core/src/config.rs`); the approval record and owner check take an MCP source beside the Slack user | One setting; one more approval source in the record; one affirmative field in the approval form | One approval path for every response kind | Approvals through MCP carry no identity; an agent or hook in a registered session can approve | Cheap: turn the setting off, or remove the MCP source |

**Selected**: An approval given in an MCP elicitation form counts once answering through MCP is on in Settings, a merge approval included, and every answer to that form is treated as the owner's (owner's answer on GH-108).

## Consequences

### Positive Consequences

- The owner approves designs, sprint proposals, recovery procedures and held merges in their session, with no trip to Slack.

### Negative Consequences

- An approval through MCP names no person. The record says only that it was given through MCP.
- An agent or a hook in the owner's registered session can give an approval that counts. The owner accepts this by turning the setting on.

### Neutral Consequences

- This revises ADR-0004's trust boundary: an approval counts when the presser is a Slack owner (AC-012) or when it was given in an MCP elicitation form while the setting is on. Everything else in ADR-0004 is unchanged.
- Factory agent launches still never reach Oven Spring's MCP server, so no agent the factory runs can answer or approve (AC-064, ADR-0006).

## Architecture Impact

1. Changes: the owner check and the approval record take an MCP source beside the Slack user. A new Settings toggle gates reading, answering and approving through MCP.
2. New dependencies: none beyond ADR-0008's MCP server.
3. Constraints: no MCP response is accepted while the setting is off. An approval is recorded only from a form answer that carries the form's affirmative value, never from the accept action alone. No code tries to tell a hook's elicitation answer from the owner's.

## Related Information

- ADR-0004 (its approval trust boundary is revised here), ADR-0006, ADR-0007, ADR-0008
- docs/prd/owner-decisions-in-slack-prd.md AC-032, AC-092, AC-097; docs/prd/install-and-set-up-prd.md AC-012; docs/prd/factory-recovery-prd.md AC-064
- Issue GH-108 and the owner's answers on it
