---
icon: lucide/milestone
---

# Decision Record

Technical, architectural, product, operational, legal, and UX decisions for `winesmith`, along with the constraints and reasoning behind them, are documented here.

## Recorded Decisions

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

## Legend

### Status

- **Planned**: template of a decision record before project-specific changes;
- **Proposed**: the decision is under discussion and has not been finalized yet;
- **Accepted**: the decision has been made and guides implementation;
- **Rejected**: the decision was evaluated or found inapplicable and was not adopted;
- **Deprecated**: the decision was once accepted and is no longer active.

### Type

- **Architecture**: decisions covering system boundaries, module layout, diagrams, or quality trade-offs;
- **Social**: decisions covering writing conventions, AI supervision rules, or contributor standards;
- **Design**: decisions covering visual identity, interaction paradigms, or shell UX;
- **Product**: decisions covering project purpose, naming, scope, requirements, or roadmap;
- **Security**: decisions covering compliance, verification policies, or risk boundaries;
- **Operational**: decisions covering testing pyramids, CI/CD pipelines, or release packaging;
- **Strategy**: decisions covering licensing, distribution, or ecosystem positioning.
