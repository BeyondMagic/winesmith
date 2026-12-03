# Changelog

All notable changes to `winesmith` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Initialized project scaffolding from `BeyondMagic/template` (`v0.1.0`).
- Authored Decision Records `001` through `012` covering scope, AGPL-3.0 licensing with Compilation Output Exception, writing rules, project naming, quality factors, categorized requirements, architecture, AI policy, CLI UX paradigm, testing strategy, and CI/CD tooling.
- Authored initial Feature Records (`001` through `004`) covering runner and prefix management, toolchain recipes, hybrid task runner, and Nushell integration.
- Defined domain terminology in the Zensical project glossary.
- Completed Phase 1: Rust crate (`Cargo.toml`), `LICENSE` (`AGPL-3.0-or-later`), `COPYING.EXCEPTION`, `miette` source-span diagnostics with typed exit codes, full `clap` CLI skeleton, six-layer `winesmith.toml` / `winesmith.local.toml` loader, `winesmith.lock` SHA-256 engine, MiniJinja + `winpath(...)` renderer, working `config` and `tasks` commands, and 27 unit and black-box CLI tests.
- Completed Phase 2: Runner abstraction (`kron4ek` Wine 10 `staging-amd64-wow64` and multiarch variants, `system` Wine, Steam `libraryfolders.vdf` Proton discovery, and `ge-proton` modern/legacy downloads), pure-Rust `.tar.xz`/`.tar.gz` extraction with Tar-Slip protection, streaming SHA-256/SHA-512 verified XDG cache, working `winesmith runner <list|install|rm|detect>` commands, and 13 new unit and loopback HTTP integration tests.
- Completed Phase 3: Hybrid prefix lifecycle (`shared` named/spec-hashed and `isolated` per-project), RAII `fs4` exclusive/shared advisory file locks, headless Wine/Proton boot (`win7`/`win10`/`win11`, `win64`/`win32`, Mono/Gecko and crash dialog suppression), `winesmith-state.json` persistence and safe-vs-breaking drift reconciliation, `dosdevices/` drive mounts, `drive_c` symlinks, declarative DLL overrides and registry entries, `winesmith env <list|inspect|path|rm|prune>` CLI commands, and 11 new unit and fake-runner integration tests.
- Completed Phase 4: Execution engine (`WrapperGuard` unique per-invocation CRLF `.cmd` wrappers with `cd /d`, merged recipe/project `PATH` and `env`, `display = "none" | "xvfb" | "host"` adapters, safe `exec` standalone and `key=value` path translation preserving Windows `/flags`, persistent `wineserver -p`, `ctrlc` signal forwarding and exact child exit code propagation), ad-hoc config loading, working `winesmith exec` and `winesmith shell` commands with lazy prefix provisioning, and 9 new unit and integration tests.
- Completed Phase 5: Toolchain recipe engine (`src/recipe/`) with pure-Rust `.zip`/`.nupkg`/`.7z` extraction (Zip-Slip and traversal guards), built-in `.NET SDK` (`C:\dotnet`, shared `NUGET_PACKAGES`, templates, global tools with update fallback), `Python for Windows` (NuGet `.nupkg` portable extraction, `ensurepip`, shared `PIP_CACHE_DIR`, declarative `packages`), `Inno Setup` (silent install into `C:\tools\inno`), and `NSIS` (portable zip into `C:\tools\nsis`) recipes, generic `[toolchains.custom.*]` primitive (`file://`/`https://`, archives, silent `.msi`/`.exe`, DLL overrides, registry, Wine/Host `post_install` hooks), optional `winetricks` execution, `win7` compatibility warnings, working `winesmith setup [--target | --all-targets] [--locked] [--reinstall]` with `winesmith.lock` updates, lazy `--toolchain` provisioning in `winesmith exec`, and 11 new unit and integration tests.
