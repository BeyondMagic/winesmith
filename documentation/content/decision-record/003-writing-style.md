---
icon: lucide/pen-tool
---

# 003: Writing Style

- **Type:** Social
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** Who are we writing this documentation for, and what writing rules govern all project texts?

## Context

Documentation loses value when it buries technical decisions behind inconsistent terms, repeated inline explanations, or formulaic AI filler. Every page in `winesmith` exists to convey exact specifications, schemas, and operational constraints with minimal reading effort.

## Requirements and Restrictions

- **Target Audience:** Linux software developers adopting `winesmith`, external Rust contributors, CI/CD maintainers, and supervised coding agents.
- **Language:** All repository documentation, Decision Records, Feature Records, glossary entries, and CLI help text MUST be written in English.
- **Normative Precision:** Specifications MUST distinguish hard requirements from optional behaviors using standard RFC 2119 keywords.
- **No Inline Over-Explanation:** Domain terms MUST be defined once in the [Glossary](../glossary.md) instead of repeated mid-paragraph.
- **Human Voice:** Prose MUST follow the repository `humanizer` rules with zero formulaic padding.

## Alternatives

- **Bilingual Documentation (English + Portuguese):** Helpful for Portuguese-speaking contributors, yet doubles maintenance cost and causes pages to drift out of sync.
- **Unconstrained Prose:** Allows inconsistent tone, synonym cycling, and ambiguous obligations ("should try to" instead of `MUST` / `SHOULD`).

## Decision

All documentation and specifications in this repository MUST follow these rules:

1. **English Primary Language:** Write all committed documentation, code comments, error messages, and CLI help in clear technical English.
2. **Normative Keywords:** Interpret `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, and `OPTIONAL` per [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119.txt).
3. **Glossary-First Terminology:** Define recurring Wine, toolchain, and software engineering terms once in [`documentation/content/glossary.md`](../glossary.md) (`### Term`) or inline via `<!-- zensical-glossary: Term -->` so `zensical-glossary` generates tooltips automatically.
4. **Humanizer Compliance:**
   - Use straight quotes and apostrophes only; never use em dashes or double hyphens in prose.
   - State points directly without contrastive reframing ("it's not X, it's Y"), negative parallelism ("not only... but also"), copula avoidance ("serves as"), or superficial `-ing` tails.
   - Never fabricate statistics, benchmarks, or anecdotes.

## Consequences

### Positives

- Specifications stay concise, consistent, and unambiguous across human authors and AI-assisted contributions.
- Centralizing definitions in the [Glossary](../glossary.md) keeps technical prose short while still explaining unfamiliar terms through tooltips.

### Negatives

- Contributors and agents must run a quality pass against the `humanizer` rules and `zensical build --clean` before committing documentation edits.
