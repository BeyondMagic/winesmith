---
icon: lucide/bot
---

# 008: AI Usage Policy

- **Type:** Social
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** Under what conditions may generative AI tools and coding agents be used to contribute to this repository?

## Context

Generative AI tools and coding agents accelerate scaffolding, documentation, refactoring, and test authoring. Unsupervised output introduces subtle bugs, bloated prose, unverified claims, and review burden for maintainers. Clear accountability rules ensure AI assistance improves output without weakening engineering standards.

## Requirements and Restrictions

- **Human Accountability:** Every contribution MUST have a human author who understands, verifies, and takes full responsibility for every line submitted.
- **Transparency:** AI tool usage and model or provider details MUST be disclosed in pull requests or commit trailers.
- **Quality Parity:** AI-assisted code and documentation MUST meet the same review, testing, and [writing style](./003-writing-style.md) standards as manually written work.

## Alternatives

- **Prohibit All AI Tools:** Forfeits real productivity gains in requirements interviews, Rust boilerplate, and documentation maintenance.
- **Unrestricted AI Usage:** Allows unreviewed automated dumps that degrade codebase coherence and consume maintainer review time.

## Decision

Generative AI tools are permitted under the following conditions:

- AI tool usage MUST be declared in the pull request description or commit trailers.
- The specific tool and model or provider SHOULD be named.
- AI tools MUST operate under the supervision of a human contributor accountable for the submission.
- Contributors MUST NOT act as a [meat-proxy](../glossary.md#meat-proxy) by relaying unverified outputs or review responses.
- AI-assisted changes MUST pass all local quality gates before submission.

### Agent Session Checklist

Before completing work in this repository, coding agents MUST:

1. Follow [`AGENTS.md`](https://github.com/BeyondMagic/winesmith/blob/master/AGENTS.md), including `humanizer` writing rules and `zensical-glossary` conventions.
2. Consult relevant [Decision Records](./index.md) and [Feature Records](../feature-record/index.md) before changing architecture or CLI contracts.
3. Verify documentation builds with `zensical build --clean` (zero warnings) and Rust code with `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.

## Consequences

### Positives

- Maintainers can rely on contributors understanding and standing behind every submitted change.
- Coding agents operate under explicit, testable repository conventions.

### Negatives

- Contributors must allocate review time to audit, trim, and test AI-generated code and documentation before committing.
