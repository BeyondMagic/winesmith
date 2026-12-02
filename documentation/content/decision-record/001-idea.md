---
icon: lucide/lightbulb
---

# 001: Project Idea and Scope

- **Type:** Product
- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s) / Deciders:** João V. Farias
- **Question:** What problem does this project solve, for whom, and what is explicitly in or out of scope?

## Context

Linux developers who build Windows software, game mods with Windows-only SDKs, Python frozen binaries, or Windows `.exe` installers often maintain a heavy Windows virtual machine solely to run compilers and packagers. Ad-hoc shell scripts wrapping Wine or Proton work for a single repository (such as the `neorune.nu` and `Makefile` setup built for `CoopCourier`), yet they hardcode local paths, drift across Linux distributions with inconsistent Wine packages, and repeat fragile boilerplate for every new project.

`winesmith` generalizes that pattern into a single standalone Linux command-line tool that creates reproducible Wine and Proton build environments targeting Windows 7, 10, and 11 without requiring a virtual machine.

## Requirements and Restrictions

- **Target Users:** Linux software developers, game modders using Windows-only compilers, and headless Linux CI pipelines producing Windows artifacts.
- **In Scope:**
  - Pinned portable Kron4ek Wine 10 `staging-amd64-wow64` runner provisioning by default, plus pluggable system Wine, Steam Proton, and GE-Proton backends.
  - Hybrid Wine prefix management (shared named or spec-hashed prefixes plus opt-in per-project isolation) targeting `win7`, `win10`, and `win11` on `win64` or `win32`.
  - Declarative `winesmith.toml` project manifests, gitignored `winesmith.local.toml` overrides, and SHA-256 `winesmith.lock` pinning.
  - Built-in toolchain recipes for `.NET SDK`, Windows Python, Inno Setup, and NSIS, alongside generic custom installer primitives and optional `winetricks` support.
  - Hybrid Wine and Linux host task runner with MiniJinja templates, safe `winpath(...)` translation, multi-Windows target matrices, `forbid_running` process guards, and ad-hoc zero-config `exec`.
  - First-class Nushell completions (`extern --strict`, `@structured`, `def --wrapped`, and dynamic project-aware completers).
- **Out of Scope:**
  - Desktop GUI application or game launcher functionality (handled by Lutris or Bottles).
  - Running `winesmith` natively on macOS or Windows hosts.
  - Generating or maintaining project `Makefile` files automatically.
  - Replacing native cross-compilers where a clean native Linux toolchain already suffices.
- **Environment / Platform:** 64-bit Linux hosts (`x86_64-unknown-linux-gnu` and static `x86_64-unknown-linux-musl`), supporting both desktop terminals and headless CI servers.

## Alternatives

- **Windows Virtual Machines (QEMU/KVM, VirtualBox):** Full Windows kernel fidelity, at the cost of tens of gigabytes of disk, high RAM overhead, slow boot times, license friction, and poor CI portability.
- **Bottles / Lutris / Winetricks Scripts:** Designed around interactive desktop apps and gaming rather than declarative manifests, lockfiles, headless CLI execution, or multi-target build matrices.
- **Per-Repository Nushell + Makefile Scripts:** Fast to prototype for a single project, yet requires installing Nushell on every build machine and duplicates prefix initialization, quoting, and path-translation logic across repositories.

## Decision

Build `winesmith` as a standalone Rust CLI targeting Linux hosts that compiles, tests, and packages Windows 7, 10, and 11 software inside declarative, lockfile-pinned Wine and Proton environments. All project configuration lives in `winesmith.toml`, leaving optional `Makefile` wrappers to individual users.

## Consequences

### Positives

- Linux developers and CI runners build Windows binaries and installers without maintaining a Windows VM or distro-specific multilib Wine setups.
- Repositories drop hundreds of lines of custom Wine glue scripts in favor of a short, portable `winesmith.toml`.

### Negatives

- Software relying on kernel-mode Windows drivers or unimplemented Win32 APIs remains outside Wine's capabilities and still requires a real Windows host or VM.
- Maintaining built-in recipes requires tracking upstream download URL formats for `.NET`, Python, Inno Setup, NSIS, and Kron4ek releases.
