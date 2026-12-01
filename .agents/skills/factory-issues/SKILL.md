---
name: factory-issues
description: Writes Oven Spring issues that state only the problem, leaving the cause and how to the factory. Use when drafting, filing, or editing an Oven Spring issue.
---

# Factory Issues

- **Problem**: what goes wrong or is not possible for someone using Oven Spring
- **Cause**: why the problem happens
- **How**: what to change to solve the problem

Write only the problem the user raised, even if they also state a cause or how. Use exactly this format, with one bullet per problem:

```markdown
Title: <the problem>

## Problem

- When <what someone using Oven Spring does or sees>, <what goes wrong or is not possible>.
```

The factory is already self-contained: it finds the cause and decides the how from the code, its documents, and the owner's answers. The smallest issue is the most reliable: the problem in the format above is the complete issue. This supersedes general guidance to give LLMs enough context, because the factory builds anything added, even a wrong cause or how, as the owner's decision, which rules out simpler fixes and grows the implementation.
