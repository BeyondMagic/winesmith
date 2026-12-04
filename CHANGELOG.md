# Changelog

All notable changes to `winesmith` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

The items below record initial repository setup and all completed milestones:

- Scaffolded repository documentation, metrics workflows, and CI gates from `BeyondMagic/template` (`v0.1.0`), adding Decision Records `001` through `012`, Feature Records `001` through `004`, and the glossary.
- Added the Rust crate, `LICENSE` (`AGPL-3.0-or-later`), `COPYING.EXCEPTION`, `miette` diagnostics, `clap` commands, six-layer `winesmith.toml` loading, `winesmith.lock` hashing, MiniJinja + `winpath(...)` templates, `config`, and `tasks`.
- Added Kron4ek Wine 10, system Wine, Steam `libraryfolders.vdf` Proton discovery, and `ge-proton` runner provisioning with pure-Rust `.tar.xz` and `.tar.gz` unpacking and `winesmith runner <list|install|rm|detect>`.
- Added shared and isolated prefix lifecycles with `fs4` locks, `win7`/`win10`/`win11` boot, dialog suppression, `winesmith-state.json` drift checks, mounts, symlinks, DLL overrides, registry entries, and `winesmith env <list|inspect|path|rm|prune>`.
- Added per-invocation CRLF `.cmd` wrappers (`WrapperGuard`), `display = "none" | "xvfb" | "host"` adapters, safe path translation preserving Windows `/flags`, persistent `wineserver`, signal forwarding, exit-code propagation, `exec`, and `shell`.
- Added pure-Rust `.zip`, `.nupkg`, and `.7z` extraction, `file://` downloads, built-in `.NET SDK`, Python, Inno Setup, and NSIS recipes, custom recipes, `winetricks`, `win7` warnings, and `winesmith setup`.
- Added the hybrid task runner (`depends` sorting, `/proc` regex `forbid_running` guards, Wine/Host steps, `KEY=VALUE` overrides, host-only runtime skipping, fail-fast `--all-targets`) and strict long-flags-only CLI parsing.
- Added `winesmith init` templates, `winesmith doctor` JSON audits, and Nushell `0.117+` completions (`completions nu`, `completions install nu`, and `__complete`) checked against live `nu`.
- Added ignored live-Wine end-to-end tests in `tests/e2e/live_wine.rs`, finished `README.md`, and migrated `CoopCourier` onto `winesmith.toml` and `winesmith.lock`.
- Synced `labels.css`, `tables.css` (`.md-grid` at `72rem`), status/type/requirement pill labels and legends across Decision and Feature Records, and the CI template revision sync check from upstream `template`.
