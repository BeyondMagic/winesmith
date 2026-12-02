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
