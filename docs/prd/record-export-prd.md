# PRD: Export sprint and issue records

## Overview

### One-line Summary

Download records for a sprint or issue in a form an agent can read and that serves as an audit trail.

### Background

The owner can analyze a sprint or account for it.

## User Stories

### User Stories

```
As an owner
I want to download what the factory did in a form an agent can read and in a form fit for audit
So that I can analyze a sprint or account for it
```

### Use Cases

7. The owner downloads the sprint's records and gives them to an agent to analyze where time went.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Record export and credential masking**
  - AC-046: The owner can download a sprint's or an issue's records in one form that an agent can read and that serves as an audit trail: launches, state changes, approvals with the approving Slack user, or with the mark that they were given through MCP, commits and merges.
  - AC-047: Every downloaded format masks the credentials the factory holds and values in common token formats.

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Inspect agent launches and issue progress in the dashboard](dashboard-progress-prd.md#mvp-requirements)
