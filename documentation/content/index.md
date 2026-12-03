---
icon: lucide/book-open
---

# Introduction

`winesmith` is a standalone Rust CLI for Linux developers and CI runners that compiles, tests, and packages Windows 7, 10, and 11 software inside Wine or Proton without a virtual machine.

`winesmith` downloads pinned portable Wine runners, initializes reproducible Windows prefixes, and installs Windows toolchains from declarative specs. It executes hybrid Wine and Linux host tasks from `winesmith.toml` and provides native Nushell signatures, `@structured` output, and dynamic completions.

## Documentation layout

The site organizes project knowledge across four sections:

- The [Glossary](./glossary.md) centralizes Wine, build-system, and engineering definitions used for automatic tooltips across pages.
- The [Decision Record](./decision-record/index.md) captures product, architectural, legal, operational, and UX decisions alongside constraints and considered alternatives.
- The [Feature Record](./feature-record/index.md) details interaction flows, schemas, and implementation constraints for each subsystem.
- [Metrics & Results](./management/metrics.md) tracks commit velocity, code churn, and issue assignments per ISO/IEC 15939 and PSM.

## Engineering workflow

Three working practices keep specifications and code aligned:

1. Record architecture choices, runner defaults, requirements, and licensing in a [Decision Record](./decision-record/index.md) before writing subsystem code.
2. Interpret capitalized requirement keywords (`MUST`, `SHOULD`, `MAY`) per [RFC 2119](./glossary.md#rfc-2119) so mandatory invariants stay distinct from optional behavior.
3. Verify every change before merging with `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`, and `zensical build --clean`.

## Local documentation preview

Serve the documentation locally with live reload from `documentation/`:

```sh
cd documentation
zensical serve
```

Compile the static HTML output into `documentation/site/`:

```sh
cd documentation
zensical build --clean
```
