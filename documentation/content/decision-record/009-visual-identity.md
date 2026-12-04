---
icon: lucide/palette
---

<!-- markdownlint-disable MD033 -->

# 009: Visual Identity and UI Design System

- **Type:** <span class="label type design">Design</span>
- **Status:** <span class="label status rejected">Rejected</span>
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** Does `winesmith` require a visual identity, logo lockup, color palette, and UI design system?

## Context

The repository template includes a placeholder Decision Record for graphical applications that maintain icons, themes, and component tokens. Under [`AGENTS.md`](https://github.com/BeyondMagic/winesmith/blob/master/AGENTS.md), inapplicable template records are reviewed and marked `Rejected` instead of remaining unfinished.

## Requirements and restrictions

Terminal output and documentation rely on minimal standard styling:

- `winesmith` is a Linux CLI tool with no graphical application window or widget toolkit.
- CLI diagnostics read `NO_COLOR`, keep `stdout` plain when piped or under `--json`, and send concise status lines to `stderr`.
- The Zensical site uses the template palette and typography stylesheets without custom SVG brand lockups.

## Alternatives

Creating a custom color palette and SVG logo suite adds design and stylesheet maintenance for a headless CLI utility. Leaving the record in `Planned` status violates template hygiene by retaining unfinished placeholder tags.

## Decision

Mark **009: Visual Identity and UI Design System** as `Rejected`. Terminal formatting, `--json` output separation, `--verbose`, and `--quiet` behavior are specified in [010: UX Paradigm and Interaction Flows](./010-ux-paradigm.md).

## Consequences

### Positives

Maintainers avoid designing logos, icons, and dark/light CSS themes unrelated to CLI build reliability. Documentation focuses directly on schemas, commands, and architecture.

### Negatives

Adding a companion GUI or marketing homepage in a future major release will require a new Decision Record superseding this rejection.
