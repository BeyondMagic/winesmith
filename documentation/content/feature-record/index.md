---
icon: lucide/layers
---

<!-- markdownlint-disable MD033 -->

# Feature List

Subsystem specifications, interaction flows, configuration schemas, and technical constraints for `winesmith` are documented here.

## User flow architecture

The flow diagram below traces how CLI invocations pass from setup or ad-hoc entry points into runner selection, toolchain installation, task execution, and Nushell queries:

```mermaid
--8<-- "feature-record/user-flow.mmd"
```

## Features

The table below tracks each feature specification and its implementation state:

| ID  | Date       | Feature                                                       | Status                                              |
| :-- | :--------- | :------------------------------------------------------------ | :-------------------------------------------------- |
| 000 | 2026-10-18 | [Template](000-template.md)                                   | <span class="label status accepted">Accepted</span>   |
| 001 | 2026-12-02 | [Runner and Prefix Management](001-runner-and-prefix.md)      | <span class="label status developed">Developed</span> |
| 002 | 2026-12-02 | [Toolchain Recipes and Lockfile](002-toolchain-recipes.md)    | <span class="label status developed">Developed</span> |
| 003 | 2026-12-02 | [Hybrid Task Runner and Execution](003-hybrid-task-runner.md) | <span class="label status developed">Developed</span> |
| 004 | 2026-12-02 | [Nushell Integration](004-nushell-integration.md)             | <span class="label status developed">Developed</span> |

## Legend

Feature records advance through six lifecycle states:

- <span class="label status planned">Planned</span> identifies an unedited template copy before project details are authored.
- <span class="label status proposed">Proposed</span> indicates a draft feature specification awaiting approval.
- <span class="label status accepted">Accepted</span> marks an approved specification scheduled or under active implementation.
- <span class="label status developed">Developed</span> marks a feature that is implemented, tested, and active in the CLI.
- <span class="label status rejected">Rejected</span> identifies a proposed capability that was excluded from scope.
- <span class="label status deprecated">Deprecated</span> marks an older feature replaced by newer behavior.
