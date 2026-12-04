---
icon: lucide/milestone
---

<!-- markdownlint-disable MD033 -->

# Decision Record

All architectural, product, operational, legal, and interface decisions for `winesmith` are collected below with their constraints and considered alternatives.

## Recorded decisions

The table below lists every Decision Record in the repository along with its classification and current approval status:

| ID  | Date       | Decision                                           | Type                                                      | Status                                            |
| :-- | :--------- | :------------------------------------------------- | :-------------------------------------------------------- | :------------------------------------------------ |
| 000 | 2026-10-03 | [Template](./000-template.md)                      | -                                                         | <span class="label status accepted">Accepted</span> |
| 001 | 2026-12-02 | [Project Idea and Scope](./001-idea.md)            | <span class="label type product">Product</span>           | <span class="label status accepted">Accepted</span> |
| 002 | 2026-12-02 | [License Selection](./002-license.md)              | <span class="label type strategy">Strategy</span>         | <span class="label status accepted">Accepted</span> |
| 003 | 2026-12-02 | [Writing Style](./003-writing-style.md)            | <span class="label type social">Social</span>             | <span class="label status accepted">Accepted</span> |
| 004 | 2026-12-02 | [Project Name](./004-name.md)                      | <span class="label type product">Product</span>           | <span class="label status accepted">Accepted</span> |
| 005 | 2026-12-02 | [Quality Factors](./005-quality-factors.md)        | <span class="label type architecture">Architecture</span> | <span class="label status accepted">Accepted</span> |
| 006 | 2026-12-02 | [Requirements](./006-requirements.md)              | <span class="label type product">Product</span>           | <span class="label status accepted">Accepted</span> |
| 007 | 2026-12-02 | [Architecture](./007-architecture.md)              | <span class="label type architecture">Architecture</span> | <span class="label status accepted">Accepted</span> |
| 008 | 2026-12-02 | [AI Usage Policy](./008-ai-usage.md)               | <span class="label type social">Social</span>             | <span class="label status accepted">Accepted</span> |
| 009 | 2026-12-02 | [Visual Identity and UI](./009-visual-identity.md) | <span class="label type design">Design</span>             | <span class="label status rejected">Rejected</span> |
| 010 | 2026-12-02 | [UX Paradigm and Flows](./010-ux-paradigm.md)      | <span class="label type design">Design</span>             | <span class="label status accepted">Accepted</span> |
| 011 | 2026-12-02 | [Testing Strategy](./011-testing-strategy.md)      | <span class="label type operational">Operational</span>   | <span class="label status accepted">Accepted</span> |
| 012 | 2026-12-02 | [CI/CD and Tooling](./012-ci-cd-and-tooling.md)    | <span class="label type operational">Operational</span>   | <span class="label status accepted">Accepted</span> |

## Legend

### Status

Each record carries one of the five lifecycle states listed below:

- <span class="label status planned">Planned</span> marks an unedited template copy before project-specific decisions are recorded.
- <span class="label status proposed">Proposed</span> indicates an active draft under review that has not been approved yet.
- <span class="label status accepted">Accepted</span> marks an approved decision that governs design and implementation.
- <span class="label status rejected">Rejected</span> identifies a requirement or domain area that was evaluated and excluded from scope.
- <span class="label status deprecated">Deprecated</span> marks a previously accepted decision that a newer record has replaced.

### Type

Records are grouped into seven categories based on the kind of constraint they establish:

- <span class="label type architecture">Architecture</span> covers system boundaries, module decomposition, diagrams, and quality trade-offs.
- <span class="label type social">Social</span> defines writing conventions, AI supervision policies, and contributor workflows.
- <span class="label type design">Design</span> specifies terminal interaction patterns, visual assets, and shell usability.
- <span class="label type product">Product</span> records project purpose, naming, scope boundaries, requirements, and roadmap phases.
- <span class="label type security">Security</span> addresses compliance policies, integrity verification, and operational risk limits.
- <span class="label type operational">Operational</span> covers testing pyramids, CI checks, and binary release automation.
- <span class="label type strategy">Strategy</span> covers software licensing, artifact exclusions, and ecosystem distribution.
