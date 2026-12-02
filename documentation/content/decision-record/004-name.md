---
icon: lucide/tag
---

# 004: Project Name

- **Type:** Product
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** What name and identifier will represent the project across repositories, package registries, and CLI commands?

## Context

The project name becomes the primary CLI binary typed on every build command, the Rust crate name, the manifest filename prefix (`winesmith.toml`, `winesmith.lock`), and the repository slug. Picking a short, memorable, collision-free identifier early prevents painful renames once users wire it into scripts and CI workflows.

## Requirements and Restrictions

- **Brevity and Typing Ergonomics:** Short single-word lowercase command that is fast to type in a shell.
- **Immediate Meaning:** Signals both Wine and software compilation/forging.
- **No Active Software Collisions:** MUST NOT collide with existing popular Windows, Wine, or Linux developer tools on GitHub or package registries.

## Alternatives

- **`wineforge`:** Strong descriptive fit ("forge builds in Wine"), rejected because multiple existing open-source Windows/Wine utilities already share the `wineforge` / `WinForge` name.
- **`wineanvil`:** Clear industrial metaphor with no GitHub collision, slightly heavier to pronounce than `winesmith`.
- **`winekiln`:** Short (8 characters) and unused, less immediately intuitive for software compilation than `smith`.
- **`winefoundry`:** Accurate synonym for a build factory, rejected for being longer (11 characters) to type repeatedly as a CLI command.
- **`winepress` / `winebox` / `vintner`:** Considered during naming exploration; `winepress` and `vintner` leaned toward winemaking imagery rather than compilation, and `winebox` sounded closer to a generic VM/container wrapper.

## Decision

Adopt **`winesmith`** as the canonical name across all surfaces:

- **Display Name:** `winesmith`
- **Repository Slug:** `BeyondMagic/winesmith`
- **CLI Binary & Rust Crate:** `winesmith`
- **Manifest & Lockfile Names:** `winesmith.toml`, `winesmith.local.toml`, `winesmith.lock`
- **Environment Variable Prefix:** `WINESMITH_*`

## Consequences

### Positives

- Unambiguous, nine-character single-word CLI command with no conflicting software projects on GitHub.
- Directly communicates the purpose of crafting and compiling Windows builds inside Wine.

### Negatives

- Shares a surname with unrelated individuals outside software tooling, which does not impact package namespaces or developer search results when paired with Linux/Wine terms.
