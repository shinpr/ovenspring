# PRD: Filter incoming issues

## Overview

### One-line Summary

Decide which tracker issues the factory takes in: only issues no person holds, further narrowed by an owner-configured command.

### Background

Owners decide in their own tracker which issues the factory works on. An assignment says a person has an issue in hand, so the factory takes up an open issue only while it is free or assigned to the factory, and never takes an issue away from a person (source: GH-82). When a tracker accepts issues from anyone, the owner can also decide which issues enter the factory using their own criteria.

## User Stories

### Use Cases

7. A person on the owner's team assigns themselves to an open issue on GitHub Issues or Linear. The factory does not take that issue in, so no sprint proposal includes it and no agent works on it alongside or instead of that person. An issue left unassigned, or assigned only to the account the factory acts as, is not kept out by its assignment. When a person assigns themselves to an issue the factory has already proposed or started, the factory keeps working on it and leaves that person's assignment in place (source: GH-82 and the owner's answer).
8. The repository's tracker accepts issues from anyone. The owner sets a filter command that judges each incoming issue by the owner's own criteria; an issue it drops is removed from intake, so no agent or sprint proposal receives it from then on, and each drop is recorded with its reason, which the owner reads on the dashboard's events page; when the command fails, the owner hears once that the error started and once that it cleared, unless they have turned error notices off.

## Functional Requirements

All requirements below are `desired-future`.

### MVP Requirements

- [ ] **Tracker issue filter**
  - AC-072: When the owner sets a filter command in the dashboard's Settings (stored as `[tracker] filter` in `.ovenspring/config.toml`), then intake publishes only the candidates it admits; without a filter, intake admits every candidate. The command runs through `sh -c` with the root of the owner's working tree (the repository checkout the owner works in) as its working directory, so a relative path is relative to the repository, and receives one issue on stdin as JSON: `key`, `title`, `body`, `url`, `labels`, `author`, and `comments`, each with `author` and `body`, from either tracker. Exit 0 admits the issue. Exit 2 drops it: its snapshot and its entry in the factory's open issues are removed, so no agent reads it from then on, it is not counted as open and it prompts no proposal, and an event records its key, URL and the first line of the command's stdout as the reason. Any other exit, a command that cannot start, or a run longer than 60 seconds (fixed, not configurable) is a failure: the issue goes on as without a filter, and an event records its key and what failed. Nothing about a drop or a failure is posted to the tracker, and nothing about a drop is posted to Slack; the owner reads drops and failures on the events page (AC-076), and a failure is an error that reaches the owner as an error notice while notices are on (AC-077, AC-078).
  - AC-073: The filter command runs on new or changed candidate content; an unchanged issue, admitted or dropped, does not run it again on the next poll. When the owner first sets the filter or changes the command, every open candidate is checked once, unchanged ones included; the factory keeps working meanwhile, and a candidate the command has not judged yet is handled as without a filter, so an agent can read it before a later drop removes it from intake. While it runs, the factory remembers each dropped issue's key and a hash of its text; it forgets a key the tracker no longer reports open, so an issue reported open again is checked again. After a restart, each dropped issue is checked once more.
  - AC-074: An issue stops being a candidate when the lead includes it in a sprint proposal: from then on, while the factory works on it, the work uses the content the lead selected, and later tracker edits neither change it nor run the filter command. An issue that a revised proposal leaves out returns to intake like any other open issue: AC-080 decides whether it is a candidate, and the filter command (AC-072) whether it is admitted. The factory's working record of an issue lasts only while the factory works on it: it is gone once the issue's work ends, merged or dropped, whether or not the issue is ever reopened. From then on, intake handles the issue as any other open issue, following the tracker: while the tracker reports it open, whether the owner reopened it or it is still reported open after its work ended, it is a candidate when no person holds it (AC-080), and the filter command (AC-072) decides whether it is admitted. What the dashboard shows of past work (AC-079) and the issue's committed work stay (source: GH-81 and the owner's answer on its sprint proposal: "an issue's local record lasts only while the factory works on it, so intake follows the tracker").
  - AC-075: The guide states the filter command's contract (AC-072) and gives a short example wrapper.

- [ ] **Issues a person holds stay with that person**
  - AC-080: On GitHub Issues and Linear alike, an open issue is a candidate only while it has no assignee or its only assignee is the factory's own account on that tracker: on GitHub Issues, the account of the token the factory is connected with (the `gh` login's account when Settings leaves the token empty); on Linear, the user the API key belongs to. An issue assigned to anyone else, including one assigned to both the factory's account and a person, is held by that person and is not a candidate: no agent reads it, it is not counted as open, it prompts no proposal, and the filter command is not run on it. This rule decides only which issues are taken in; an issue the factory already works on (AC-074) is handled as AC-081 states. When the factory's account is the owner's personal account, an assignment to the owner does not keep an issue out. On Linear, an issue in an unstarted or started state (such as In Progress) is judged by the same rule rather than kept out by its state, one reopened into a started state included; issues in Backlog or Triage are not read. When a held issue becomes unassigned or assigned only to the factory's account, it is no longer held, and intake handles it as any other open issue. The rule holds until the lead's sprint proposal includes the issue: when the tracker reports a person's assignment before the proposal is made, that proposal does not include the issue, even if the lead read it earlier; an assignment reported after the proposal includes the issue is handled as AC-081 states. The filter command's input (AC-072) does not change. The guide states this rule in place of saying that every open issue is a candidate (source: GH-82).
  - AC-081: The factory never takes an issue away from a person assigned to it. When the factory starts work on an issue on the tracker, it never removes or replaces a person's assignment, on either tracker. When a person assigns themselves to an issue after the lead includes it in a sprint proposal, or after the factory starts work on it, the factory keeps working on the issue as before, may still open its pull request, and leaves that person's assignment in place (source: GH-82 and the owner's answer: "The first option.").

### Future / Out of Scope

| Capability | Disposition | Reason |
|---|---|---|
| Holding the filter's dropped issues across restarts, and coping with a very large number of open issues | future | The tracker poll, which reads every open issue each time, gives way first; both are considered together when it does. |
| Stopping intake when the filter command fails | out-of-scope | A failure lets the issue go on as without a filter and records an event (AC-072). |
| Filtering beyond intake: changing sprint planning or selection, handling work already in progress, or withdrawing material an agent already read | out-of-scope | The filter acts on intake only, which for an issue ends when the lead proposes it and resumes once the factory's work on it ends (AC-074). |

## Success Criteria

### Qualitative Metrics

3. An owner whose tracker accepts text from anyone stops the issues their own filter command rejects before any agent reads them, apart from issues read while a newly set or changed command has yet to judge them (AC-073), while issues the command admits or cannot judge keep flowing as without a filter.
6. Whether an open issue is taken in follows the tracker: once the factory's work on an issue ends, merged or dropped, its working record is gone, and whenever the tracker reports the issue open, reopened by the owner included, it returns to intake like any other open issue: it is a candidate while no person holds it (AC-080), and once the filter command admits it (AC-072) it can reach the next sprint proposal, while the dashboard still shows what ended sprints and their issues did (source: GH-81).
7. A team that uses assignment to say who has an issue in hand sees the factory take up only the open issues that are free or assigned to it, on GitHub Issues and Linear alike, a reopened one included, never sees it take in an issue a person already holds, and never sees it take an issue away from a person; a person who assigns themselves to an issue the factory already holds keeps their assignment (source: GH-82).

## Appendix

### References

- [Oven Spring product-wide requirements](oven-spring-product-wide-prd.md)
- [Use admitted issues in sprint proposals](sprint-management-prd.md#mvp-requirements)
- [Read filter drops and failures and receive error notices](events-and-error-notices-prd.md#mvp-requirements)
- [See ended sprints and issues on the dashboard](dashboard-progress-prd.md#mvp-requirements)

### Glossary

- **Intake**: how the factory takes in open tracker issues for agents to read; a **candidate** is an issue the tracker reports open, that no person holds (it has no assignee or is assigned only to the factory's own account, AC-080), and that the factory is not working on: one no sprint proposal includes, or one whose work in the factory has ended (AC-074).
- **Factory's own account**: the tracker account the factory acts as: on GitHub Issues, the account of the token it is connected with; on Linear, the user the API key belongs to (AC-080).
- **Filter command**: the owner's own command that admits or drops each candidate; a dropped candidate is removed from intake (AC-072).
