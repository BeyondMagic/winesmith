# winesmith

Compile and package Windows 7, 10, and 11 software on Linux inside reproducible Wine and Proton environments without a virtual machine.

## Overview

`winesmith` is a standalone Rust CLI that downloads pinned Wine runners, manages isolated or shared Windows prefixes, provisions Windows SDKs and packagers declaratively, runs hybrid Wine and Linux host build tasks from `winesmith.toml`, and integrates with Nushell through strict signatures, structured output, and dynamic completions.

## Repository Structure

- [`.template.json`](./.template.json): Template version manifest tracking upstream scaffolding and managed paths.
- [`CHANGELOG.md`](./CHANGELOG.md): Release and milestone history following Keep a Changelog.
- [`AGENTS.md`](./AGENTS.md): Engineering rules, writing conventions, glossary usage, and local verification checks for contributors and coding agents.
- [`documentation/`](./documentation/): Zensical site containing the [Glossary](./documentation/content/glossary.md), [Decision Records](./documentation/content/decision-record/index.md), and [Feature Records](./documentation/content/feature-record/index.md).
- `src/`: Rust source code for the `winesmith` binary and library crates.
- `tests/`: Automated unit, integration, and end-to-end test suites.

## Local Documentation Preview

```sh
cd documentation
zensical serve          # Live preview at http://localhost:8000
zensical build --clean  # Static build into documentation/site/ (0 warnings)
```

## License

`winesmith` is licensed under `AGPL-3.0-or-later` with a Compilation Output Exception (see [ADR-002](./documentation/content/decision-record/002-license.md)). Binaries, installers, wrapper scripts, lockfiles, and shell completion files produced by running `winesmith` are not covered by AGPL-3.0.
