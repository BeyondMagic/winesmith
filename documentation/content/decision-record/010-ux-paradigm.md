---
icon: lucide/workflow
---

# 010: UX Paradigm and Interaction Flows

- **Type:** Design
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** What CLI and shell interaction paradigm governs user workflows, feedback, and error recovery in `winesmith`?

## Context

Command-line build tools fail when simple tasks require heavy boilerplate or when complex setups collapse into opaque shell invocations. `winesmith` serves two distinct modes: quick one-off Windows compilation commands from any directory and repeatable multi-target project pipelines driven by `winesmith.toml` and Nushell.

## Comparative Paradigm Trade-off Matrix

| Criterion | Strict Manifest-Only CLI | Environment-Manager-First CLI | Hybrid Progressive Disclosure (Chosen) |
| :--- | :--- | :--- | :--- |
| **Mental Model** | Every command requires editing a config file first. | Users manually create, activate, and switch named Wine environments before running builds. | One-off `exec` works with zero config; projects scale naturally into `winesmith.toml` and named targets. |
| **Learning Curve** | Moderate upfront friction for quick tests. | Moderate; requires learning lifecycle state commands early. | Low entry barrier; advanced flags (`--target`, `--all-targets`, `--locked`) appear only when needed. |
| **Throughput Ceiling** | High inside configured repos, low for ad-hoc tasks. | Moderate; extra activate/deactivate steps between projects. | High across both ad-hoc commands and project tasks, accelerated by dynamic Nushell completions. |
| **Error Tolerance** | High once configured. | Medium; easy to run a build inside the wrong active environment. | High; explicit target selection, advisory prefix locks, `--locked`, and `forbid_running` guards. |

## Requirements and Restrictions

### Interaction Philosophy

- **Primary Paradigm:** Hybrid [Progressive Disclosure](../glossary.md#progressive-disclosure) on the command line:
  1. Level 1 (Zero-Config Ad-Hoc): `winesmith exec --win win7 --toolchain python@3.8.10 -- python --version`.
  2. Level 2 (Single-Target Project): `winesmith init`, `winesmith setup`, `winesmith run build`, `winesmith shell`.
  3. Level 3 (Multi-Target Matrix and CI): `[targets.win7-x86]` / `[targets.win11-x64]`, `--all-targets`, `winesmith.lock` with `--locked`.
- **Primary Input Modality:** Linux terminal CLI with first-class [Nushell](../glossary.md#nushell) integration (`extern --strict` for fixed commands, `@structured [--json] { from json }` for query tables, `def --wrapped` for `exec` and `run`, and fast dynamic completions).

### Feedback and Ergonomics

- **Output Separation:** Human-readable status, download progress bars, and Wine/recipe diagnostics MUST write to `stderr` whenever `--json` is active so `stdout` carries clean machine-readable JSON.
- **Color and Verbosity:** Respect the `NO_COLOR` environment variable and non-TTY detection; expose `--quiet` and `--verbose` (plus `WINEDEBUG` passthrough) consistently across subcommands.
- **Error Recovery and Guards:**
  - Refuse destructive or conflicting actions proactively (`forbid_running` host process regex checks before install tasks, `--locked` check on lockfile drift).
  - Return exact child Windows process exit codes on `exec` and `run`, and distinct non-zero exit codes for config, lockfile, guard, and download failures.
  - Provide `winesmith doctor` to diagnose missing tools, drifted prefix states, or OS/toolchain mismatches in one command.

### Traceability to Feature Records

Detailed interaction flows for each subsystem are documented in [Feature Records](../feature-record/index.md):

- [001: Runner and Prefix Management](../feature-record/001-runner-and-prefix.md)
- [002: Toolchain Recipes and Lockfile](../feature-record/002-toolchain-recipes.md)
- [003: Hybrid Task Runner and Execution](../feature-record/003-hybrid-task-runner.md)
- [004: Nushell Integration](../feature-record/004-nushell-integration.md)

## Alternatives

- **Strict Manifest-Only CLI:** Simplifies flag parsing, yet forces developers to create temporary `winesmith.toml` files just to run a quick Windows test or package check.
- **Global Active Environment (`use` / `activate`):** Mirrors `conda` or `pyenv`, yet creates ambient shell state that causes subtle bugs when switching between terminal tabs or running CI jobs.

## Decision

Adopt a **CLI Progressive Disclosure** interaction paradigm backed by stateless per-command target resolution, strict stdout/stderr separation under `--json`, proactive safety guards (`forbid_running`, `--locked`, prefix locks), and native Nushell completions and structured output.

## Consequences

### Positives

- New users can run a Windows compiler in one command without authoring configuration files first.
- Nushell users get parse-time flag checking, dynamic project task completions, and pipeable structured tables (`winesmith env list | where windows == "win7"`).

### Negatives

- Maintaining parity between manifest fields, ad-hoc `exec` CLI flags, and Nushell completion signatures requires automated verification tests.
