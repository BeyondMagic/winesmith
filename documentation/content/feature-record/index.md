---
icon: lucide/layers
---

# Feature List

Specifications, interaction flows, schemas, and implementation constraints for `winesmith` subsystems are documented here.

## User Flow Architecture

The diagram below traces how users move from entry points through runner provisioning, toolchain setup, hybrid task execution, and Nushell integration:

```mermaid
--8<-- "feature-record/user-flow.mmd"
```

## Features

| ID  | Date       | Feature                                                               | Status       |
| :-- | :--------- | :-------------------------------------------------------------------- | :----------- |
| 000 | 2026-10-18 | [Template](000-template.md)                                           | **Accepted** |
| 001 | 2026-12-02 | [Runner and Prefix Management](001-runner-and-prefix.md)              | **Accepted** |
| 002 | 2026-12-02 | [Toolchain Recipes and Lockfile](002-toolchain-recipes.md)            | **Accepted** |
| 003 | 2026-12-02 | [Hybrid Task Runner and Execution](003-hybrid-task-runner.md)         | **Accepted** |
| 004 | 2026-12-02 | [Nushell Integration](004-nushell-integration.md)                     | **Accepted** |

## Legend

- **Planned**: template of a feature record before project-specific changes;
- **Proposed**: the feature is under discussion and has not been approved yet;
- **Accepted**: the feature is approved and scheduled or actively being built;
- **Developed**: the feature is built and in active use;
- **Rejected**: the feature was considered but decided against;
- **Deprecated**: the feature was once in use but is no longer supported or recommended.
