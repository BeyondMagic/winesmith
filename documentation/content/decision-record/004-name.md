---
icon: lucide/tag
---

<!-- markdownlint-disable MD033 -->

# 004: Project Name

- **Type:** <span class="label type product">Product</span>
- **Status:** <span class="label status accepted">Accepted</span>
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** What name and identifier represent the project across repositories, packages, and CLI commands?

## Context

The chosen project identifier appears in every shell invocation, the Cargo crate name, configuration files (`winesmith.toml`, `winesmith.lock`), environment variables, and the repository URL. Selecting a short, distinct name upfront avoids breaking user scripts and CI configurations later.

## Requirements and restrictions

Three constraints guided the selection of the canonical name:

- The command name MUST be a short single lowercase word that is fast to type in a terminal.
- The name SHOULD convey both Wine and software compilation cleanly.
- The identifier MUST NOT collide with active Windows, Wine, or Linux build utilities on GitHub or Rust package registries.

## Alternatives

Several metalworking and winemaking candidates were evaluated and discarded:

- `wineforge` pairs Wine with software forging cleanly, yet multiple existing Windows and Wine utilities on GitHub already use `wineforge` or `WinForge`.
- `wineanvil` has no GitHub collision, though the adjacent vowel clusters make it slightly awkward to pronounce and type.
- `winekiln` is eight characters long and unclaimed, yet a kiln suggests firing ceramics rather than compiling binaries.
- `winefoundry` describes a build factory accurately, though eleven characters makes repeated CLI typing tedious.
- `winepress`, `winebox`, and `vintner` emphasize winemaking or generic containerization rather than compiling and packaging Windows code.

## Decision

Adopt `winesmith` as the canonical project name across all code and documentation surfaces:

- Display and crate name is `winesmith`, hosted under `BeyondMagic/winesmith`.
- Configuration and state filenames use `winesmith.toml`, `winesmith.local.toml`, `winesmith.lock`, and `winesmith-state.json`.
- Process environment overrides use the `WINESMITH_*` prefix.

## Consequences

### Positives

Users type a nine-character single-word CLI command with no competing software project on GitHub. The suffix `-smith` communicates building and crafting Windows artifacts inside Wine.

### Negatives

Because Winesmith also exists as an English surname, web searches for the bare word outside Linux or Wine contexts return unrelated biographical results.
