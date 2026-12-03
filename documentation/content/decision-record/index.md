---
icon: lucide/milestone
---

# Decision Record

All architectural, product, operational, legal, and interface decisions for `winesmith` are collected below with their constraints and considered alternatives.

## Recorded decisions

The table below lists every Decision Record in the repository along with its classification and current approval status:

| ID  | Date       | Decision                                           | Type         | Status   |
| :-- | :--------- | :------------------------------------------------- | :----------- | :------- |
| 000 | 2026-10-03 | [Template](./000-template.md)                      | -            | Accepted |
| 001 | 2026-12-02 | [Project Idea and Scope](./001-idea.md)            | Product      | Accepted |
| 002 | 2026-12-02 | [License Selection](./002-license.md)              | Strategy     | Accepted |
| 003 | 2026-12-02 | [Writing Style](./003-writing-style.md)            | Social       | Accepted |
| 004 | 2026-12-02 | [Project Name](./004-name.md)                      | Product      | Accepted |
| 005 | 2026-12-02 | [Quality Factors](./005-quality-factors.md)        | Architecture | Accepted |
| 006 | 2026-12-02 | [Requirements](./006-requirements.md)              | Product      | Accepted |
| 007 | 2026-12-02 | [Architecture](./007-architecture.md)              | Architecture | Accepted |
| 008 | 2026-12-02 | [AI Usage Policy](./008-ai-usage.md)               | Social       | Accepted |
| 009 | 2026-12-02 | [Visual Identity and UI](./009-visual-identity.md) | Design       | Rejected |
| 010 | 2026-12-02 | [UX Paradigm and Flows](./010-ux-paradigm.md)      | Design       | Accepted |
| 011 | 2026-12-02 | [Testing Strategy](./011-testing-strategy.md)      | Operational  | Accepted |
| 012 | 2026-12-02 | [CI/CD and Tooling](./012-ci-cd-and-tooling.md)    | Operational  | Accepted |

## Status definitions

Each record carries one of the five lifecycle states listed below:

- `Planned` marks an unedited template copy before project-specific decisions are recorded.
- `Proposed` indicates an active draft under review that has not been approved yet.
- `Accepted` marks an approved decision that governs design and implementation.
- `Rejected` identifies a requirement or domain area that was evaluated and excluded from scope.
- `Deprecated` marks a previously accepted decision that a newer record has replaced.

## Type classifications

Records are grouped into seven categories based on the kind of constraint they establish:

- `Architecture` covers system boundaries, module decomposition, diagrams, and quality trade-offs.
- `Social` defines writing conventions, AI supervision policies, and contributor workflows.
- `Design` specifies terminal interaction patterns, visual assets, and shell usability.
- `Product` records project purpose, naming, scope boundaries, requirements, and roadmap phases.
- `Security` addresses compliance policies, integrity verification, and operational risk limits.
- `Operational` covers testing pyramids, CI checks, and binary release automation.
- `Strategy` covers software licensing, artifact exclusions, and ecosystem distribution.
