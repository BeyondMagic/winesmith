---
icon: lucide/list-checks
---

# 006: Requirements

- **Type:** Product
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** What functional and non-functional requirements MUST the system satisfy, in what priority order, and with what categorical dependencies?

## Context

This record defines the complete functional and non-functional baseline for `winesmith` before Rust implementation begins. Functional requirements are grouped into nine enumerated categories ordered from highest priority first, with explicit categorical dependencies and status tracking. Individual workflows are detailed in [Feature Records](../feature-record/index.md).

## Category Dependency Graph

```mermaid
--8<-- "decision-record/category-dependencies.mmd"
```

## Functional Requirements

Each category and requirement below is ordered from most important first using the **infinitive verb + object** convention.

### 1. Configuration, Manifest and Lockfile Management

**Dependencies:** None

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 1.1 | Parse `winesmith.toml` project manifest; | Pending |
| 1.2 | Merge layered config sources in precedence order (defaults, user config, project manifest, `winesmith.local.toml`, `WINESMITH_*` env, CLI overrides); | Pending |
| 1.3 | Validate manifest schema and emit actionable diagnostics with file location; | Pending |
| 1.4 | Resolve default `[windows]` settings and named `[targets.<name>]` overrides; | Pending |
| 1.5 | Render MiniJinja template expressions and `winpath(...)` helpers in variables, paths, and commands; | Pending |
| 1.6 | Generate and update `winesmith.lock` with exact resolved URLs and SHA-256 digests; | Pending |
| 1.7 | Enforce exact lockfile resolution and checksums under `--locked` mode; | Pending |
| 1.8 | Verify inline `sha256` digests declared in manifests or custom recipes; | Pending |

### 2. Wine and Proton Runner Provisioning

**Dependencies:** Category 1

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 2.1 | Resolve default pinned portable Kron4ek Wine 10 stable (`staging-amd64-wow64`) runner when unspecified; | Pending |
| 2.2 | Download and verify portable runner archives into `$XDG_CACHE_HOME/winesmith/downloads`; | Pending |
| 2.3 | Extract and index installed portable runners under `$XDG_DATA_HOME/winesmith/runners`; | Pending |
| 2.4 | Resolve `system` Wine installations (`wine`, `wine64`, `wineserver`, `winecfg`) from host `PATH`; | Pending |
| 2.5 | Discover local Steam Proton and GE-Proton builds from standard Steam directories and `libraryfolders.vdf`; | Pending |
| 2.6 | Download and extract pinned `ge-proton:<tag>` runners when configured; | Pending |
| 2.7 | Support explicit local runner paths (`proton:/path`, `wine:/path`); | Pending |
| 2.8 | Support traditional multiarch `staging-amd64` / `amd64` Kron4ek builds when legacy `win32` compatibility is requested; | Pending |

### 3. Windows Prefix Lifecycle and Isolation

**Dependencies:** Category 1, Category 2

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 3.1 | Compute prefix directory path using hybrid scoping (shared named or spec-hashed prefixes under `$XDG_DATA_HOME/winesmith/prefixes`, or per-project isolated prefix); | Pending |
| 3.2 | Acquire exclusive advisory file lock before creating or mutating a prefix; | Pending |
| 3.3 | Initialize Wine or Proton prefix with configured architecture (`win64` or `win32`); | Pending |
| 3.4 | Apply target Windows version (`win7`, `win10`, or `win11`) via `winecfg -v` and registry verification; | Pending |
| 3.5 | Suppress Wine Mono, Wine Gecko, and GUI crash dialogs during prefix boot and execution; | Pending |
| 3.6 | Persist prefix metadata (`runner`, `windows`, `arch`, installed recipes, completed hooks) in `winesmith-state.json`; | Pending |
| 3.7 | Detect prefix configuration drift and reconcile idempotently on `setup`; | Pending |
| 3.8 | Create configured Windows drive letter mounts under `dosdevices/`; | Pending |
| 3.9 | Create configured host-to-prefix symlinks inside `drive_c`; | Pending |
| 3.10 | Apply declarative DLL overrides (`WINEDLLOVERRIDES`) and registry entries; | Pending |
| 3.11 | Remove managed prefix directories cleanly on `distclean` or `env rm`; | Pending |

### 4. Command Execution, Headless Control and Path Translation

**Dependencies:** Category 2, Category 3

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 4.1 | Generate unique per-invocation `.cmd` wrapper scripts inside `C:\winesmith\tmp\` and remove them on exit; | Pending |
| 4.2 | Inject merged Windows `PATH` and environment variables into every Wine invocation; | Pending |
| 4.3 | Enforce headless execution by default (`display = "none"`); | Pending |
| 4.4 | Wrap execution with `xvfb-run -a` when `display = "xvfb"` is requested; | Pending |
| 4.5 | Forward host `DISPLAY` and `WAYLAND_DISPLAY` when `display = "host"` or `--gui` is requested; | Pending |
| 4.6 | Translate Linux paths to Wine `Z:\` or configured drive-letter paths via `winpath(...)`; | Pending |
| 4.7 | Translate existing local path arguments in `exec` safely without altering Windows `/flag` switches; | Pending |
| 4.8 | Propagate stdin, stdout, stderr, POSIX signals, and exact Windows process exit codes; | Pending |
| 4.9 | Maintain optional persistent `wineserver` (`wineserver -p`) to eliminate cold-start latency across multi-step builds; | Pending |
| 4.10 | Launch interactive Wine shell (`cmd.exe` with loaded environment) via `winesmith shell`; | Pending |

### 5. Toolchain Recipes and Dependency Provisioning

**Dependencies:** Category 1, Category 3, Category 4

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 5.1 | Execute generic custom recipe primitives (download, verify SHA-256, extract `.zip`/`.tar.xz`/`.tar.gz`/`.7z`, run silent `.msi`/`.exe`, register `PATH`/`env`, apply DLL overrides/registry, run Wine or Host `post_install` hooks); | Pending |
| 5.2 | Provision built-in `.NET SDK` recipe (`win-x64`/`win-x86`, `DOTNET_ROOT`, shared host `NUGET_PACKAGES`, global `dotnet tool` installs, `dotnet new` templates); | Pending |
| 5.3 | Provision built-in `Python for Windows` recipe (portable Windows Python, `pip` bootstrap, shared `PIP_CACHE_DIR`, declarative `packages` list); | Pending |
| 5.4 | Provision built-in `Inno Setup` recipe (silent install/unpack and `ISCC.exe` `PATH` registration); | Pending |
| 5.5 | Provision built-in `NSIS` recipe (portable zip extraction and `makensis.exe` `PATH` registration); | Pending |
| 5.6 | Execute optional `winetricks` verbs when declared in a manifest or recipe; | Pending |
| 5.7 | Warn on known Windows-version incompatibilities (for example, `.NET 8+` or `Python 3.9+` targeting `win7`); | Pending |
| 5.8 | Cache all downloaded SDK installers and archives in `$XDG_CACHE_HOME/winesmith/downloads`; | Pending |

### 6. Hybrid Task Runner and Process Guards

**Dependencies:** Category 1, Category 4, Category 5

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 6.1 | Execute single-step and multi-step `[tasks.<name>]` mixing Wine steps and Linux Host steps; | Pending |
| 6.2 | Resolve and run task dependency DAGs (`depends`) with cycle detection; | Pending |
| 6.3 | Override task variables from CLI arguments (`winesmith run build config=Release`); | Pending |
| 6.4 | Evaluate `forbid_running` host process regex guards before starting guarded tasks; | Pending |
| 6.5 | Execute tasks across a single target (`--target <name>`) or full matrix (`--all-targets`); | Pending |
| 6.6 | Execute zero-config ad-hoc Wine commands (`winesmith exec --win win7 --toolchain python@3.8 -- ...`); | Pending |

### 7. Diagnostics, Scaffolding and CLI Ergonomics

**Dependencies:** Category 1, Category 2, Category 3, Category 5, Category 6

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 7.1 | Audit host tools, runners, prefix integrity, Windows registry version, mounts, and toolchains via `winesmith doctor`; | Pending |
| 7.2 | Support `--json` structured output across all query subcommands (`env list`, `env inspect`, `runner list`, `runner detect`, `tasks`, `config`, `doctor`); | Pending |
| 7.3 | Scaffold starter `winesmith.toml` templates (`dotnet`, `python`, `packaging`, `minimal`) via `winesmith init`; | Pending |
| 7.4 | List, inspect, and prune managed prefixes and downloaded runners via `winesmith env` and `winesmith runner`; | Pending |
| 7.5 | Print effective merged configuration and resolved paths via `winesmith config`; | Pending |
| 7.6 | Control diagnostic verbosity via `--verbose`, `--quiet`, and `WINEDEBUG` passthrough; | Pending |

### 8. Nushell Completions and Structured Shell Integration

**Dependencies:** Category 1, Category 2, Category 3, Category 5, Category 6, Category 7

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 8.1 | Generate complete Nushell integration script via `winesmith completions nu`; | Pending |
| 8.2 | Emit `extern --strict` signatures with flag descriptions and enum completions for all fixed-flag subcommands; | Pending |
| 8.3 | Annotate query subcommands (`env list`, `env inspect`, `runner list`, `runner detect`, `tasks`, `config`, `doctor`) with `@structured [--json] { from json }`; | Pending |
| 8.4 | Emit `def --wrapped` wrappers for `winesmith exec` and `winesmith run` to forward arbitrary Windows flags, `--` operands, and `key=val` overrides; | Pending |
| 8.5 | Expose hidden fast `winesmith __complete <kind>` subcommand returning JSON `{value, description}` candidate lists; | Pending |
| 8.6 | Bind dynamic Nushell custom completers for project tasks, task variables, targets, managed prefixes, installed runners, and built-in toolchains; | Pending |
| 8.7 | Install generated script into Nushell user autoload directory (`~/.config/nushell/autoload/winesmith.nu`) via `winesmith completions install nu`; | Pending |
| 8.8 | Validate generated Nushell script syntax and completer parsing against `nu` in automated tests; | Pending |

### 9. Licensing, Packaging and End-to-End Validation

**Dependencies:** Category 1, Category 2, Category 3, Category 4, Category 5, Category 6, Category 7, Category 8

| ID | Requirement | Status |
| :--- | :--- | :--- |
| 9.1 | Author `LICENSE` (`AGPL-3.0-or-later`) and `COPYING.EXCEPTION` (Compilation Output Exception); | Pending |
| 9.2 | Write unit tests covering config layering, path translation, template rendering, lockfile hashing, task DAG resolution, and Nushell script generation; | Pending |
| 9.3 | Write integration tests verifying Wine prefix creation (`win7`/`win10`/`win11`), headless execution, and toolchain recipes; | Pending |
| 9.4 | Validate real-world parity by authoring a `winesmith.toml` for `CoopCourier` and running `setup`, `build`, and `test` end-to-end; | Pending |
| 9.5 | Document installation, TOML schema, recipes, Nushell setup, and CI usage in `README.md`; | Pending |

## Non-Functional Requirements

- **NFR-01 (Portability):** The compiled `winesmith` binary MUST execute on standard 64-bit Linux distributions (`x86_64-unknown-linux-gnu` and static `x86_64-unknown-linux-musl`) with zero runtime dependency on Nushell, Python, or 32-bit host multilib libraries when using the default WoW64 runner.
- **NFR-02 (Integrity):** Every downloaded runner or toolchain artifact pinned in `winesmith.lock` or manifest `sha256` MUST be verified before extraction; hash mismatches MUST abort with a non-zero exit code and delete the corrupted file.
- **NFR-03 (Concurrency Safety):** Concurrent `winesmith` invocations targeting the same shared prefix MUST NOT corrupt prefix initialization (guarded by advisory file locks) or clobber wrapper scripts (guarded by unique per-invocation `.cmd` filenames).
- **NFR-04 (Completion Latency):** Hidden `winesmith __complete <kind>` invocations MUST execute locally without network calls or Wine startup, targeting under 50 ms on warm filesystem caches.
- **NFR-05 (Headless Reliability):** Default builds (`display = "none"`) MUST succeed on SSH sessions and CI containers where neither `DISPLAY` nor `WAYLAND_DISPLAY` is set.
- **NFR-06 (Deterministic Output):** Query subcommands invoked with `--json` MUST emit valid JSON to stdout and route all diagnostic logs strictly to stderr.

## Implementation Roadmap

| Phase | Milestone | Dependencies | Status |
| :--- | :--- | :--- | :--- |
| Phase 1 | Scaffold Rust crate, `LICENSE`, `COPYING.EXCEPTION`, CLI skeleton, and layered `winesmith.toml` / `winesmith.lock` parser with unit tests | None | Pending |
| Phase 2 | Implement Runner abstraction (`kron4ek` Wine 10 `staging-amd64-wow64` default, SHA-256 download cache, `system`, `proton` with `libraryfolders.vdf`, `ge-proton`) | Phase 1 | Pending |
| Phase 3 | Implement Prefix lifecycle (`win7`/`win10`/`win11`, `win64`/`win32`, file locks, Mono/Gecko/crash suppression, `winesmith-state.json`, mounts, symlinks) | Phase 1, Phase 2 | Pending |
| Phase 4 | Implement Execution engine (per-invocation `.cmd` wrappers, headless/`xvfb`/`host` display, safe path translation, `wineserver` persistence, `exec`, `shell`) | Phase 2, Phase 3 | Pending |
| Phase 5 | Implement Generic custom recipe engine plus built-in `.NET SDK`, `Python`, `Inno Setup`, and `NSIS` recipes and OS mismatch warnings | Phase 1, Phase 3, Phase 4 | Pending |
| Phase 6 | Implement Hybrid Task Runner (`depends` DAG, Wine and Host steps, `forbid_running` guards, `--target` / `--all-targets` matrix, ad-hoc `exec`) | Phase 1, Phase 4, Phase 5 | Pending |
| Phase 7 | Implement `doctor`, `init`, `env`, `runner`, `config`, `tasks` (`--json`) and `completions nu` / `completions install nu` / `__complete` verified against `nu` | Phase 1 to Phase 6 | Pending |
| Phase 8 | Validate end-to-end with live Wine tests, `CoopCourier/winesmith.toml` (`setup`, `build`, `test`), and finalized `README.md` | Phase 1 to Phase 7 | Pending |

## Alternatives

- **Unstructured Backlog Only:** Tracking capabilities solely in ad-hoc issue tickets hides categorical dependencies, weakens RFC 2119 traceability, and lets scope expand without review.

## Decision

Adopt the nine prioritized functional requirement categories, six non-functional invariants, and eight-phase roadmap above as the authoritative v1 specification for `winesmith`. Update the `Status` column in each table as milestones complete.

## Consequences

### Positives

- Every module, test, and Feature Record traces directly to a numbered requirement ID (`1.1` through `9.5`) and non-functional invariant (`NFR-01` through `NFR-06`).
- Explicit categorical dependencies prevent building higher-level task or completion layers before core config, runner, and prefix contracts stabilize.

### Negatives

- Requirement tables and status flags must be kept synchronized with code progress during implementation.
