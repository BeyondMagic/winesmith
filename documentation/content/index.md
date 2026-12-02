---
icon: lucide/book-open
---

# Introduction

`winesmith` is a standalone Rust command-line tool for Linux developers and CI runners who need to compile, test, and package Windows 7, 10, and 11 software inside Wine or Proton without maintaining a virtual machine.

It automates pinned portable runner downloads, reproducible Wine prefix creation, declarative toolchain recipes (`.NET SDK`, Windows Python, Inno Setup, NSIS, and custom installers), hybrid Wine and Linux host tasks declared in `winesmith.toml`, and native Nushell completions with structured output.

## Documentation Layout

The documentation is divided into four areas:

- **[Glossary](./glossary.md):** Definitions for domain, Wine, build-tooling, and governance terminology rendered automatically as tooltips across pages.
- **[Decision Record](./decision-record/index.md):** Product, architectural, legal, operational, and UX decisions recording context, constraints, alternatives, and consequences.
- **[Feature Record](./feature-record/index.md):** Specifications, interaction flows, schemas, and implementation constraints for each core subsystem.
- **[Metrics & Results](./management/metrics.md):** Quantitative measurement framework following ISO/IEC 15939 and PSM for commit velocity, code churn, and task distribution.

## Engineering Workflow

1. **Explicit Decisions First:** Capture architecture choices, runner defaults, requirements, and licensing in a [Decision Record](./decision-record/index.md) before writing subsystem code.
2. **Normative Language:** Specifications use [RFC 2119](./glossary.md#rfc-2119) keywords (`MUST`, `SHOULD`, `MAY`) to distinguish mandatory invariants from optional behaviors.
3. **Verified Changes:** Every documentation update MUST pass `zensical build --clean` with zero warnings, and every code change MUST satisfy Rust formatting, `clippy -D warnings`, and test gates before merging.

## Local Documentation Preview

Run the Zensical preview server from `documentation/`:

```sh
cd documentation
zensical serve
```

Build static HTML into `documentation/site/`:

```sh
cd documentation
zensical build --clean
```
