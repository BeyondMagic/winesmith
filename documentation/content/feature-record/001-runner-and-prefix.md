---
icon: lucide/box
---

# 001: Runner and Prefix Management

- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s):** João V. Farias
- **Traces to:** [ADR-006 Categories 2 and 3](../decision-record/006-requirements.md)

## Context

Linux distributions ship wildly different Wine versions and often omit 32-bit multilib libraries, causing Windows build scripts to fail unpredictably across machines and CI images. This feature standardizes Wine and Proton runner acquisition alongside reproducible Windows 7, 10, and 11 prefix lifecycle management.

## Benchmark

- **Bottles / Lutris:** Good GUI runner downloaders, yet tied to desktop workflows without lockfile pinning, headless CLI ergonomics, or spec-hashed prefix sharing.
- **rustup / uv:** Fast, XDG-compliant local toolchain caches with pinned versions and zero host-package assumptions. `winesmith` adopts this pattern for Wine runners and prefixes.

## Interaction Flow

1. Resolve `[runner]`, `[windows]`, and `[prefix]` settings from merged configuration layers.
2. If `[runner]` is omitted, default to the pinned portable Kron4ek Wine 10 stable `staging-amd64-wow64` release.
3. For portable runners (`kron4ek`, `ge-proton`), check `$XDG_DATA_HOME/winesmith/runners/`; if absent, download into `$XDG_CACHE_HOME/winesmith/downloads/`, verify SHA-256 against `winesmith.lock` (or inline hash), and extract.
4. For `system` or `proton`, resolve binaries from host `PATH`, explicit path overrides, or Steam `libraryfolders.vdf`.
5. Compute prefix path under `$XDG_DATA_HOME/winesmith/prefixes/`:
   - `mode = "shared"`: keyed by explicit `[prefix].name` or deterministic hash of `(runner, windows.version, windows.arch, toolchains)`.
   - `mode = "isolated"`: scoped to the current project path hash.
6. Acquire an exclusive advisory lock on `<prefix>/.winesmith.lock`.
7. Boot the prefix with `WINEDLLOVERRIDES="mscoree,mshtml="` to suppress Mono and Gecko dialogs, apply `winecfg -v <win7|win10|win11>`, disable crash dialogs (`HKCU\Software\Wine\WineDbg\ShowCrashDialog = 0`), create `dosdevices/` drive mounts and `drive_c` symlinks, and write `winesmith-state.json`.
8. On subsequent runs, compare desired state against `winesmith-state.json` and reconcile drift idempotently.

## Visual Design

```mermaid
stateDiagram-v2
    [*] --> ResolveRunner
    ResolveRunner --> DownloadVerify: Portable missing
    ResolveRunner --> AcquireLock: Runner ready
    DownloadVerify --> AcquireLock: SHA-256 verified
    AcquireLock --> BootPrefix: Prefix missing
    AcquireLock --> CheckDrift: state.json exists
    BootPrefix --> ConfigureWindows: Apply win7/win10/win11 + suppress dialogs
    CheckDrift --> ConfigureWindows: Drift detected
    CheckDrift --> Ready: State matches
    ConfigureWindows --> ApplyMounts: Mount drives & symlinks
    ApplyMounts --> WriteState
    WriteState --> Ready
    Ready --> [*]
```

## Implementation

### Manifest Fields

```toml
[windows]
version = "win10"                    # "win7" | "win10" | "win11"
arch = "win64"                       # "win64" | "win32"
display = "none"                     # "none" | "xvfb" | "host"
wineserver_persist_secs = 30

[runner]
kind = "kron4ek"                     # "kron4ek" | "system" | "proton" | "ge-proton"
version = "10.0-staging-amd64-wow64" # or "staging-amd64" for legacy multilib win32

[prefix]
mode = "shared"                      # "shared" | "isolated"
# name = "neorune-net10"

[mounts]
w = "."

[symlinks]
"users/steamuser/AppData/Local/App/Saved" = "/path/on/host/Saved"
```

### Edge Cases and Constraints

- Proton stores `drive_c` under `<prefix>/pfx/drive_c` and requires `STEAM_COMPAT_CLIENT_INSTALL_PATH` and `STEAM_COMPAT_DATA_PATH`; the `Runner` trait MUST normalize `drive_c` and user profile paths across vanilla Wine and Proton.
- Pure `amd64-wow64` builds run 32-bit Windows apps inside a 64-bit prefix without host 32-bit multilib libraries. When a project explicitly requires legacy `WINEARCH=win32` behavior, users MAY select `staging-amd64` (multiarch) or `system` Wine.
- Interrupted downloads MUST write to a `.part` temporary file and rename atomically only after SHA-256 validation succeeds.
