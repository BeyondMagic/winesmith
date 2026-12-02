---
icon: lucide/git-merge
---

# 012: CI/CD and Tooling

- **Type:** Operational
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** What formatting rules, static analysis checks, continuous integration gates, and release pipelines enforce project standards?

## Context

Consistent automated gates prevent formatting debates, compiler warnings, broken documentation links, and unverified release archives from entering `master`. Both Rust code and Zensical documentation must pass identical checks locally and in GitHub Actions.

## Static Analysis and Code Formatting

### Automated Formatting

- **Rust Formatter:** `rustfmt` (`cargo fmt --all -- --check`) MUST run with repository defaults (`rustfmt.toml` if customized). Style arguments are settled strictly by `rustfmt`.
- **Documentation Formatting:** Markdown pages MUST follow [003: Writing Style](./003-writing-style.md) and compile with zero warnings under `zensical build --clean`.

### Static Analysis and Linters

- **Rust Linter:** `clippy` MUST run in strict zero-warning mode: `cargo clippy --all-targets -- -D warnings`.
- **Type Safety:** Enforced natively by `rustc` with zero compiler warnings allowed across library, binary, and test targets.

## Multi-Stage Quality Gate Pipeline

GitHub Actions (`.github/workflows/ci.yml`) executes the following quality gates on every push and pull request targeting `master` or `main`:

```mermaid
flowchart LR
    Fmt["1. cargo fmt --check"] --> Clippy["2. cargo clippy -D warnings"]
    Clippy --> Test["3. cargo test (unit + integration + nu check)"]
    Test --> Build["4. cargo build --release"]
    Build --> Docs["5. zensical build --clean"]
```

1. **Format Verification:** Confirm all Rust files match `rustfmt` without diffs.
2. **Static Analysis:** Fail on any `clippy` or `rustc` warning across all targets.
3. **Automated Tests:** Run all unit and integration tests (including Nushell script syntax validation when `nu` is available).
4. **Release Compilation:** Verify the optimized Linux binary builds cleanly.
5. **Documentation Validation:** Regenerate metrics snippets and run `zensical build --clean` with zero warnings.

## Release and Continuous Delivery Pipeline

Tagging a Semantic Version (`v*`, for example `v0.1.0`) triggers `.github/workflows/release.yml`, which:

1. Builds optimized Linux binaries for both `x86_64-unknown-linux-gnu` and static `x86_64-unknown-linux-musl`.
2. Packages each binary alongside `LICENSE`, `COPYING.EXCEPTION`, and `README.md` into `.tar.gz` archives.
3. Computes per-archive `.sha256` files and a combined `SHA256SUMS.txt`.
4. Publishes all archives and checksums to GitHub Releases with generated release notes.

Documentation deploys automatically to GitHub Pages on push to `master` via `.github/workflows/docs.yml`, and weekly project metrics refresh via `.github/workflows/metrics.yml`.

## Branch Protection and Local Parity

- **Protected Branch:** `master` MUST require green CI checks (`validate-docs` and `validate-code`) before merging.
- **Commit Convention:** Commits MUST adhere to [Conventional Commits](../glossary.md#conventional-commits).
- **Local Parity:** Contributors and agents run the same gates locally via `.vscode/tasks.json` or direct shell commands (`cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test` and `cd documentation && zensical build --clean`).

## Alternatives

- **CI Only (Defer Binary Releases):** Faster initial workflow setup, yet forces Linux users without a Rust toolchain to compile `winesmith` from source instead of downloading a single static binary.
- **Full `crates.io` + AUR Publishing from Day One:** Adds external registry credentials and package maintenance before `winesmith`'s CLI surface stabilizes; deferred to post-v1 milestones.

## Decision

Enforce strict zero-warning Rust and Zensical quality gates in `.github/workflows/ci.yml`, keep GitHub Pages (`docs.yml`) and PSM metrics (`metrics.yml`) automated, and automate Linux `x86_64` (`gnu` and static `musl`) GitHub Releases with SHA-256 checksums via `.github/workflows/release.yml` on `v*` tags.

## Consequences

### Positives

- Every commit on `master` is guaranteed formatted, warning-free, tested, and documentation-clean.
- End users can install static Linux binaries with verifiable SHA-256 digests directly from GitHub Releases without installing Cargo.

### Negatives

- Maintaining a static `musl` target requires choosing pure-Rust TLS (`rustls`) and archive crates rather than dynamically linked OpenSSL or system C libraries.
