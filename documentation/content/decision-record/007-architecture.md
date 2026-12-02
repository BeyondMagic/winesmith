---
icon: lucide/network
---

# 007: Architecture

- **Type:** Architecture
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** How is `winesmith` decomposed into Rust modules, external boundaries, configuration layers, and diagrams?

## Context

`winesmith` replaces single-project Wine shell scripts with a single compiled Linux binary. The architecture must isolate volatile external boundaries (HTTP downloads, Wine/Proton process execution, filesystem mounts, host process tables, and Nushell completion generation) behind clean Rust modules so core configuration, templating, DAG resolution, and path translation can be verified offline in milliseconds.

## Required Visualizations

### 1. UML Use-Case Diagram

```mermaid
--8<-- "decision-record/use-case.mmd"
```

### 2. Data-Flow Diagram (DFD)

```mermaid
--8<-- "decision-record/data-flow.mmd"
```

## Requirements and Restrictions

- **Tech Stack and Runtime:** Synchronous Rust (Edition 2024 / stable toolchain) compiled to a single static binary (`clap` for CLI parsing, `serde` + `toml` for manifests and lockfiles, `minijinja` for templates, `thiserror` + `miette` for typed source-span diagnostics, `ureq` with pure-Rust `rustls` and `sha2` for verified downloads, OS advisory file locks for prefix safety, and pure-Rust `tar`/`zip`/`flate2`/`lzma` extractors for clean static `musl` builds).
- **Directory Layout:** Idiomatic Cargo layout under `src/`, with tests split across `src/` / `tests/unit/`, `tests/integration/`, and `tests/e2e/`.
- **XDG Directory Boundaries:**
  - User config: `$XDG_CONFIG_HOME/winesmith/config.toml`
  - Download cache: `$XDG_CACHE_HOME/winesmith/downloads/`
  - Runners and prefixes: `$XDG_DATA_HOME/winesmith/runners/` and `$XDG_DATA_HOME/winesmith/prefixes/`
  - Nushell autoload target: `$XDG_CONFIG_HOME/nushell/autoload/winesmith.nu`
- **External Boundaries:** Spawns Wine/Proton child processes, optional `xvfb-run` and `winetricks`, Linux host shells (`sh -c`) for host task steps, and HTTPS endpoints for Kron4ek, GE-Proton, `.NET`, Python, Inno Setup, NSIS, and user-declared custom URLs.

## Alternatives

- **Nushell Script Collection:** Minimal rewrite of `neorune.nu`, rejected because every target Linux machine and CI runner would need Nushell installed just to build a Windows project.
- **Go Binary:** Viable static binary alternative; Rust was selected for stronger algebraic typing across TOML schemas and runner/recipe states, zero-cost error handling, and tight POSIX subprocess/signal control.
- **Monolithic Single-File CLI:** Faster initial prototype, rejected because mixing HTTP downloads, Wine invocation, recipe logic, and config parsing makes offline unit testing impractical.

## Decision

Organize `winesmith` as a layered modular Rust library (`src/lib.rs`) paired with a thin CLI entrypoint (`src/main.rs`):

```text
winesmith/
├── Cargo.toml
├── LICENSE                      # GNU AGPL v3.0
├── COPYING.EXCEPTION            # Compilation Output Exception (Section 7)
├── src/
│   ├── main.rs                  # Entrypoint, exit code mapping, logging setup
│   ├── lib.rs                   # Library root exposing modules for integration tests
│   ├── error.rs                 # Typed WinesmithError, miette spans, and exit codes
│   ├── cli.rs                   # clap CLI definitions (manifest, ad-hoc, hidden __complete)
│   ├── config/
│   │   ├── mod.rs               # Layered config loader (defaults -> user -> project -> local -> env -> cli)
│   │   ├── schema.rs            # Serde structs for winesmith.toml and target merging
│   │   ├── lockfile.rs          # winesmith.lock read/write and --locked enforcement
│   │   └── template.rs          # MiniJinja renderer and winpath(...) filters
│   ├── runner/
│   │   ├── mod.rs               # Runner trait and factory/resolver
│   │   ├── kron4ek.rs           # Default portable Kron4ek Wine 10 staging-amd64-wow64 resolver
│   │   ├── system.rs            # Host PATH system Wine resolver
│   │   ├── proton.rs            # Steam Proton and GE-Proton discovery (libraryfolders.vdf) and download
│   │   └── download.rs          # HTTPS client, progress bar, SHA-256 verification, XDG cache
│   ├── prefix/
│   │   ├── mod.rs               # Hybrid prefix path resolver (shared vs isolated) and advisory file lock
│   │   ├── init.rs              # Prefix boot, winecfg -v (win7/win10/win11), Mono/Gecko/crash suppression
│   │   ├── mounts.rs            # dosdevices/ drive mounts and drive_c symlinks
│   │   └── state.rs             # winesmith-state.json persistence and drift detection
│   ├── exec/
│   │   ├── mod.rs               # Per-invocation .cmd wrapper generator, env merge, signal/exit forwarding
│   │   ├── display.rs           # Headless ("none"), xvfb-run ("xvfb"), and host ("host") adapters
│   │   ├── paths.rs             # Linux <-> Windows path conversion and safe exec arg translator
│   │   └── wineserver.rs        # Optional persistent wineserver management
│   ├── recipe/
│   │   ├── mod.rs               # Recipe trait, orchestrator, and OS compatibility warnings
│   │   ├── generic.rs           # Generic download/extract/msi/exe/dll-override/registry/winetricks/hooks
│   │   ├── dotnet.rs            # .NET SDK, shared NuGet cache, global tools, and templates
│   │   ├── python.rs            # Windows Python, pip bootstrap, PIP_CACHE_DIR, and packages
│   │   └── packagers.rs         # Inno Setup (ISCC.exe) and NSIS (makensis.exe)
│   ├── tasks/
│   │   ├── mod.rs               # Task DAG resolver, Wine + Host step executor, matrix runner
│   │   └── guards.rs            # Host process inspection for forbid_running
│   └── commands/
│       ├── init.rs
│       ├── setup.rs
│       ├── run.rs
│       ├── exec.rs
│       ├── shell.rs
│       ├── doctor.rs
│       ├── env.rs
│       ├── runner.rs
│       ├── config.rs
│       ├── tasks.rs
│       ├── completions.rs       # Nushell script emitter and autoload installer
│       └── complete.rs          # Hidden fast __complete JSON provider
└── tests/
    ├── unit/
    ├── integration/
    └── e2e/
```

### Configuration Layering Precedence

From lowest to highest precedence:

1. Built-in defaults (`kron4ek` Wine 10 `staging-amd64-wow64`, `win10`, `win64`, `display = "none"`, shared prefix)
2. User global config (`~/.config/winesmith/config.toml`)
3. Project manifest (`winesmith.toml`)
4. Gitignored local overrides (`winesmith.local.toml`)
5. Environment variables (`WINESMITH_*`)
6. Command-line flags and task `key=val` arguments

### CLI Command Surface

| Command | Role | Nushell Mode |
| :--- | :--- | :--- |
| `winesmith init` | Scaffold starter `winesmith.toml` | `extern --strict` |
| `winesmith setup` | Provision runner, prefix, mounts, toolchains, and lockfile | `extern --strict` |
| `winesmith run <task> [key=val ...]` | Execute declared Wine/Host tasks and dependencies | `def --wrapped` |
| `winesmith exec [flags] -- <cmd...>` | Execute project or zero-config ad-hoc Windows command | `def --wrapped` |
| `winesmith shell` | Launch interactive Wine `cmd.exe` with loaded environment | `extern --strict` |
| `winesmith doctor [--json]` | Audit host tools, runners, prefix registry, and toolchains | `extern --strict` + `@structured` |
| `winesmith env <subcmd> [--json]` | List, inspect, locate, remove, or prune prefixes | `extern --strict` + `@structured` |
| `winesmith runner <subcmd> [--json]` | List, install, remove, or detect runners | `extern --strict` + `@structured` |
| `winesmith config [--json]` | Display resolved effective configuration | `extern --strict` + `@structured` |
| `winesmith tasks [--json]` | List declared tasks and descriptions | `extern --strict` + `@structured` |
| `winesmith completions nu` | Emit Nushell integration script | `extern --strict` |
| `winesmith completions install nu` | Install Nushell script into user autoload directory | `extern --strict` |
| `winesmith __complete <kind>` | Hidden fast JSON candidate provider for Nushell completers | Hidden |

## Consequences

### Positives

- Separating pure logic (`config`, `paths`, `tasks` DAG) from OS/Wine adapters (`runner`, `prefix`, `exec`) lets unit and integration tests run hermetically without launching Wine.
- Exposing all subsystems through `src/lib.rs` allows clean black-box and white-box testing under `tests/`.

### Negatives

- Adding new runners or toolchain recipes requires keeping the Rust CLI flags, hidden `__complete` provider, and emitted Nushell signatures in sync (enforced by automated tests).
