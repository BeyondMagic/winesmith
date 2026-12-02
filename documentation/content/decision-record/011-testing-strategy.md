---
icon: lucide/flask-conical
---

# 011: Testing Strategy

- **Type:** Operational
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** How are automated and manual tests organized across unit, integration, and end-to-end boundaries, and what coverage and CI rules govern verification?

## Context

Running live Wine prefixes and downloading 100 MB toolchains on every pull request would make CI slow and brittle, whereas unit tests alone miss CLI contract regressions, lockfile errors, or invalid Nushell completion scripts. Splitting verification into fast offline unit and hermetically mocked integration suites, paired with targeted live Wine end-to-end tests, gives rapid feedback without sacrificing real-world confidence.

## Test Pyramid and Tier Organization

| Tier | Scope and Purpose | Execution Target | Location |
| :--- | :--- | :--- | :--- |
| **Unit Tests (White-Box)** | Config layering, target merging, lockfile SHA-256 verification, MiniJinja templates, `winpath(...)`, safe `exec` path translation (preserving Windows `/flags`), task DAG cycle detection, OS mismatch rules. | Under 2 seconds offline. | Co-located `#[cfg(test)]` modules in `src/` and `tests/unit/`. |
| **Integration Tests (Black-Box)** | Compiled `winesmith` binary invoked via `assert_cmd` against temporary directories, fake runner scripts, local loopback HTTP servers (SHA-256 verification and cache hits), `forbid_running` guards, `--locked`, `--json` schemas, and live `nu` syntax parsing of `winesmith completions nu`. | Under 15 seconds offline. | `tests/integration/`. |
| **End-to-End Tests (Live Wine)** | Real Kron4ek Wine 10 `staging-amd64-wow64` download/cache, `win7`/`win10`/`win11` prefix creation, headless execution, built-in recipes (`.NET`, Python, Inno Setup, NSIS), and `CoopCourier` parity (`setup`, `build`, `test`). | Minutes (marked `#[ignore]`). | `tests/e2e/`. |

## White-Box and Black-Box Testing Boundaries

### White-Box Testing

- **Scope:** Internal parsing, precedence merging, path canonicalization, wrapper script quoting, lockfile serialization, and DAG topological sorting.
- **Application:** Co-located Rust unit tests in `src/` and `tests/unit/` exploring edge cases (spaces in paths, Windows `/p:Prop=Val` flags, cyclic `depends`, corrupted `winesmith-state.json`).

### Black-Box Testing

- **Scope:** Public CLI flags, exit codes, stdout/stderr separation under `--json`, generated `winesmith.lock`, and Nushell script validity (`nu --commands "source <generated>"`).
- **Application:** `tests/integration/` invoking the compiled `winesmith` binary without reaching into private module internals.

## Requirements and Restrictions

- **Coverage Target:** Core non-Wine modules (`config`, `exec/paths`, `tasks`, `recipe/generic` resolution, `commands/completions`) MUST target at least **80% line coverage**, measured via `cargo-llvm-cov`.
- **PR Mandatory Gates:** Unit tests (`src/`, `tests/unit/`) and hermetically mocked integration tests (`tests/integration/`) MUST pass on every pull request with zero skipped assertions.
- **Live Wine E2E Policy:** Live Wine tests under `tests/e2e/` MUST be annotated `#[ignore]` and run locally before releases or via manual/scheduled CI workflow dispatch (`cargo test -- --ignored`).
- **Flakiness Policy:** Non-deterministic tests MUST NOT be merged into `master`; flaky tests are quarantined or fixed immediately.
- **Regression Mandate:** Every defect fix MUST include an automated regression test reproducing the original failure.

### Manual Exploratory Acceptance

Before tagging `v1.0.0`, validate `CoopCourier/winesmith.toml` end-to-end on a real Linux host (`winesmith setup`, `winesmith run build`, `winesmith run test`) and verify interactive tab completions and `@structured` piping inside Nushell `0.117+`.

## Alternatives

- **Live Wine E2E on Every PR:** Catches upstream Kron4ek or Wine regressions immediately, yet adds network flakiness and multi-minute latency to every small refactor PR.
- **No Coverage Target:** Avoids artificial tests, yet lets critical path-escaping and lockfile error branches go untested over time.

## Decision

Adopt the three-tier Rust test pyramid above: mandatory fast unit and hermetically mocked integration tests (including live `nu` syntax checks of generated completions) on every PR, `#[ignore]` live Wine end-to-end tests in `tests/e2e/` for releases and scheduled runs, and an 80% minimum coverage target on core logic via `cargo-llvm-cov`.

## Consequences

### Positives

- Pull request checks finish quickly and deterministically with zero external network dependency.
- Black-box CLI and Nushell syntax tests prevent silent regressions in `--json` schemas and `extern --strict` signatures.

### Negatives

- Requires maintaining clean trait seams and fake runner fixtures for integration tests.
- Upstream Wine or toolchain download URL changes are caught during scheduled/release E2E runs rather than on every PR.
