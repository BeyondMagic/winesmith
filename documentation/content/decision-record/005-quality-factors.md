---
icon: lucide/gauge
---

# 005: Quality Factors

- **Type:** Architecture
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** Which software quality attributes take priority when making architectural and implementation trade-offs?

## Context

No architecture maximizes every quality attribute simultaneously. Downloading a pinned portable Wine build consumes more initial bandwidth than reusing system Wine, yet prevents breakage across Linux distributions. Ranking the primary quality factors establishes objective tie-breakers for architecture and code reviews.

## Reference Catalog of Quality Factors

- **Effectiveness:** Plan compliance and low execution failure rate.
- **Evolvability / Extensibility / Modifiability:** Modularity and simplicity when adding new runners or toolchain recipes.
- **Human Engineering & Manageability:** CLI clarity, Nushell discoverability, and low maintenance effort for project configs.
- **Productivity:** Runtime speed, caching, and low Wine invocation overhead.
- **Safety:** Integrity verification, concurrency safety, and protection against destructive host or game-file locks.
- **Satisfaction:** User confidence that builds behave consistently across machines.
- **Supportability:** Easy installation, zero multilib dependency, and clean diagnostics across Linux distributions.
- **Survivability:** Deterministic behavior inside Wine and clean recovery from interrupted runs or drift.
- **Understandability:** Clear module boundaries and direct error messages.
- **Verifiability:** Fast automated testability without needing live Wine for every check.

## Requirements and Restrictions

- Select 5 ranked primary quality factors governing design trade-offs.
- Define measurable operational baselines for the top factors:
  - Runner and toolchain downloads MUST verify SHA-256 checksums before extraction when pinned in `winesmith.lock` or inline config.
  - Default execution MUST run on a pure 64-bit Linux host with zero 32-bit multilib system packages installed (via Kron4ek `staging-amd64-wow64`).
  - Prefix mutations MUST hold an exclusive advisory lock and record applied state in `winesmith-state.json` so interrupted setups recover cleanly on re-run.
  - CLI startup and `__complete` responses MUST finish in under 50 ms on warm filesystem caches so Nushell tab completion feels instant.

## Alternatives

- **DX and Speed First (Productivity > Safety):** Skipping lockfile verification or reusing unpinned host Wine accelerates first run, at the cost of silent build breakage after distro updates.
- **Unranked Quality Goals:** Treating all attributes equally deadlocks design decisions whenever portability, speed, and strict verification conflict.

## Decision

Rank the primary quality factors for `winesmith` from highest (1) to lowest (5):

1. **Survivability:** Deterministic Wine prefix boot, headless execution by default, isolated per-invocation `.cmd` wrappers, and idempotent drift reconciliation.
2. **Supportability:** Single static Rust binary and pinned WoW64 Wine defaults that work across Arch, Debian, Ubuntu, Fedora, and headless CI containers without distro Wine drift or 32-bit multilib setup.
3. **Safety:** Mandatory SHA-256 lockfile verification under `--locked`, exclusive advisory locks on prefix mutation, and `forbid_running` host process guards.
4. **Human Engineering & Manageability:** Clean `winesmith.toml` layering, progressive disclosure from zero-config `exec` to multi-target matrices, and first-class Nushell completions with `@structured` output.
5. **Evolvability:** Trait-based runner backends and declarative recipe primitives so adding new Wine runners or Windows toolchains requires minimal code changes.

**Intentionally Deprioritized Attributes:**

- Extreme binary size minification (clarity of diagnostics and bundled TLS/archive support outweigh shaving a few megabytes off the Linux binary).
- Interactive graphical desktop features (launching GUI Windows apps is secondary to headless compilation and packaging).

## Consequences

### Positives

- Clear tie-breaker order: when speed conflicts with determinism or safety, determinism and safety win.
- Portable WoW64 defaults and `winesmith.lock` eliminate the most common class of Wine build failures across developer machines and CI.

### Negatives

- First-time `winesmith setup` downloads a portable Wine archive (~60 to 100 MB) unless the user opts into `system` or `proton`.
- Advisory locking and per-invocation wrappers add modest implementation complexity compared to naive shell calls.
