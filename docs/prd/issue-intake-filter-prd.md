# PRD: Filter incoming issues

## Overview

### One-line Summary

Use an owner-configured command to decide which tracker issues the factory admits to intake.

### Background

When a tracker accepts issues from anyone, the owner can decide which issues enter the factory using their own criteria.

## User Stories

### Use Cases

8. The repository's tracker accepts issues from anyone. The owner sets a filter command that judges each incoming issue by the owner's own criteria; an issue it drops is removed from intake, so no agent or sprint proposal receives it from then on, and each drop is recorded with its reason, which the owner reads on the dashboard's events page; when the command fails, the owner hears once that the error started and once that it cleared, unless they have turned error notices off.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Tracker issue filter**
  - AC-072: When the owner sets a filter command in the dashboard's Settings (stored as `[tracker] filter` in `.ovenspring/config.toml`), then intake publishes only the candidates it admits; without a filter, intake admits every candidate. The command runs through `sh -c` with the root of the owner's working tree (the repository checkout the owner works in) as its working directory, so a relative path is relative to the repository, and receives one issue on stdin as JSON: `key`, `title`, `body`, `url`, `labels`, `author`, and `comments`, each with `author` and `body`, from either tracker. Exit 0 admits the issue. Exit 2 drops it: its snapshot and its entry in the factory's open issues are removed, so no agent reads it from then on, it is not counted as open and it prompts no proposal, and an event records its key, URL and the first line of the command's stdout as the reason. Any other exit, a command that cannot start, or a run longer than 60 seconds (fixed, not configurable) is a failure: the issue goes on as without a filter, and an event records its key and what failed. Nothing about a drop or a failure is posted to the tracker, and nothing about a drop is posted to Slack; the owner reads drops and failures on the events page (AC-076), and a failure is an error that reaches the owner as an error notice while notices are on (AC-077, AC-078).
  - AC-073: The filter command runs on new or changed candidate content; an unchanged issue, admitted or dropped, does not run it again on the next poll. When the owner first sets the filter or changes the command, every open candidate is checked once, unchanged ones included; the factory keeps working meanwhile, and a candidate the command has not judged yet is handled as without a filter, so an agent can read it before a later drop removes it from intake. While it runs, the factory remembers each dropped issue's key and a hash of its text; it forgets a key the tracker no longer reports open, so an issue reported open again is checked again. After a restart, each dropped issue is checked once more.
  - AC-074: An issue stops being a candidate when the lead includes it in a sprint proposal: from then on the work uses the content the lead selected, and later tracker edits neither change it nor run the filter command. An issue that a revised proposal leaves out is a candidate again.
  - AC-075: The guide states the filter command's contract (AC-072) and gives a short example wrapper.

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Holding the filter's dropped issues across restarts, and coping with a very large number of open issues | future | The tracker poll, which reads every open issue each time, gives way first; both are considered together when it does. |
| Stopping intake when the filter command fails | out-of-scope | A failure lets the issue go on as without a filter and records an event (AC-072). |
| Filtering beyond intake: changing sprint planning or selection, handling work already in progress, or withdrawing material an agent already read | out-of-scope | The filter acts on intake only, which ends for an issue when the lead proposes it (AC-074). |

## Success Criteria

### Qualitative Metrics

3. An owner whose tracker accepts text from anyone stops the issues their own filter command rejects before any agent reads them, apart from issues read while a newly set or changed command has yet to judge them (AC-073), while issues the command admits or cannot judge keep flowing as without a filter.

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Use admitted issues in sprint proposals](sprint-management-prd.md#mvp-requirements)
- [Read filter drops and failures and receive error notices](events-and-error-notices-prd.md#mvp-requirements)

### Glossary

- **Intake**: how the factory takes in open tracker issues for agents to read; a **candidate** is an open issue that no sprint proposal includes yet (AC-074).
- **Filter command**: the owner's own command that admits or drops each candidate; a dropped candidate is removed from intake (AC-072).
