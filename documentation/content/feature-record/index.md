---
icon: lucide/layers
---

# Feature List

Subsystem specifications, interaction flows, configuration schemas, and technical constraints for `winesmith` are documented here.

## User flow architecture

The flow diagram below traces how CLI invocations pass from setup or ad-hoc entry points into runner selection, toolchain installation, task execution, and Nushell queries:

```mermaid
--8<-- "feature-record/user-flow.mmd"
```

## Features

The table below tracks each feature specification and its implementation state:

| ID  | Date       | Feature                                                       | Status        |
| :-- | :--------- | :------------------------------------------------------------ | :------------ |
| 000 | 2026-10-18 | [Template](000-template.md)                                   | **Accepted**  |
| 001 | 2026-12-02 | [Runner and Prefix Management](001-runner-and-prefix.md)      | **Developed** |
| 002 | 2026-12-02 | [Toolchain Recipes and Lockfile](002-toolchain-recipes.md)    | **Developed** |
| 003 | 2026-12-02 | [Hybrid Task Runner and Execution](003-hybrid-task-runner.md) | **Developed** |
| 004 | 2026-12-02 | [Nushell Integration](004-nushell-integration.md)             | **Developed** |

## Status definitions

Feature records advance through six lifecycle states:

- `Planned` identifies an unedited template copy before project details are authored.
- `Proposed` indicates a draft feature specification awaiting approval.
- `Accepted` marks an approved specification scheduled or under active implementation.
- `Developed` marks a feature that is implemented, tested, and active in the CLI.
- `Rejected` identifies a proposed capability that was excluded from scope.
- `Deprecated` marks an older feature replaced by newer behavior.
