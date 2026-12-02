---
icon: lucide/scale
---

# 002: License Selection

- **Type:** Strategy
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** Under what license terms will this project's source code, documentation, and build outputs be governed?

## Context

A software project without a license defaults to exclusive copyright, blocking lawful use, modification, and redistribution. Because `winesmith` orchestrates compilers, emits temporary `.cmd` wrappers, writes `winesmith.lock`, and generates Nushell completion scripts, users need clear legal assurance that building proprietary or permissively licensed software with `winesmith` does not place their build outputs under copyleft.

## Requirements and Restrictions

- **Copyleft for Tool Modifications:** Modifications to `winesmith` itself, including modified versions exposed through a network build service, MUST remain open-source under strong copyleft terms.
- **Unrestricted Build Outputs:** Compiling, testing, or packaging software with `winesmith` MUST NOT impose AGPL-3.0 obligations on the compiled Windows binaries, installers, source repositories, lockfiles, wrapper scripts, or generated shell completions.
- **Dependency Compatibility:** All Rust crate dependencies MUST be compatible with `AGPL-3.0-or-later` (standard `MIT`, `Apache-2.0`, `BSD`, `ISC`, or `MPL-2.0` crates).

## Alternatives

- **MIT / Apache-2.0 (Permissive):** High adoption and simple terms, yet allows third parties to fork `winesmith` into closed-source commercial build platforms without contributing fixes back.
- **GPL-3.0-or-later (Strong Copyleft):** Keeps distributed binaries open-source, yet does not close the hosted network-service loophole covered by AGPL.
- **Plain AGPL-3.0-or-later (Without Exception):** Protects the tool and hosted services, yet creates uncertainty for developers worried that generated wrapper scripts or build artifacts might be treated as derivative works.

## Decision

Distribute `winesmith` under `AGPL-3.0-or-later` (`LICENSE`) paired with a Compilation Output Exception (`COPYING.EXCEPTION`) granted as an Additional Permission under Section 7 of GNU AGPLv3, modeled after the GCC Runtime Library Exception and Bison Exception:

1. Running `winesmith` to build, test, or package any project does NOT cause the project's source code, compiled binaries, libraries, or Windows installers to fall under AGPL-3.0.
2. Machine-generated artifacts emitted by `winesmith` during normal operation (temporary `.cmd` wrapper scripts, `winesmith.lock`, `winesmith-state.json`, and `winesmith completions nu` scripts) MAY be used, modified, and redistributed under any license terms.
3. Modifications to `winesmith` source code, recipes, or hosted network wrappers remain strictly governed by `AGPL-3.0-or-later`.

Documentation in `documentation/` is covered under the same repository license unless explicitly noted otherwise.

## Consequences

### Positives

- Developers using any license (open-source or proprietary) can safely adopt `winesmith` as a build tool without legal ambiguity over build artifacts.
- Improvements made to `winesmith` itself, including hosted CI or SaaS wrappers, stay open to the community.

### Negatives

- Contributors must accept `AGPL-3.0-or-later` plus the Section 7 exception, and any future license change requires consent from all copyright holders.
- Corporate legal teams unfamiliar with Section 7 compilation exceptions may take extra review time compared to MIT.
