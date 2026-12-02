---
icon: lucide/package
---

# 002: Toolchain Recipes and Lockfile

- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s):** João V. Farias
- **Traces to:** [ADR-006 Categories 1 and 5](../decision-record/006-requirements.md)

## Context

Installing Windows SDKs inside Wine manually involves finding direct download links, working around interactive MSI/EXE wizards, wiring `PATH` and cache variables, and patching broken tools. This feature provides declarative built-in recipes for common v1 toolchains (`.NET SDK`, Windows Python, Inno Setup, NSIS), a generic installer primitive for arbitrary SDKs, and SHA-256 lockfile pinning via `winesmith.lock`.

## Benchmark

- **Scoop / Chocolatey:** Convenient on native Windows, yet introduces extra PowerShell bootstrap layers inside Wine and breaks offline reproducibility when upstream manifests shift.
- **Cargo / uv lockfiles:** Separate human-readable intent (`winesmith.toml`) from exact pinned URLs and SHA-256 hashes (`winesmith.lock`) enforced in CI with `--locked`.

## Interaction Flow

1. Inspect `[toolchains]` for the active target (merging default toolchains with `[targets.<name>].toolchains` overrides).
2. Check compatibility rules and emit warnings for known OS mismatches (for example, `.NET 8+` or `Python 3.9+` targeting `win7`).
3. Resolve concrete download URLs and expected SHA-256 digests:
   - Under `--locked`, require exact entries in `winesmith.lock` and abort if missing or mismatched.
   - Otherwise, resolve missing entries and write updated URLs and SHA-256 hashes into `winesmith.lock`.
4. For each recipe not yet recorded as current in `winesmith-state.json`:
   - Fetch artifact into `$XDG_CACHE_HOME/winesmith/downloads/` and verify SHA-256.
   - Extract archive (`.zip`, `.tar.xz`, `.tar.gz`, `.7z`) into `drive_c` or run silent `.msi` / `.exe` installation.
   - Register Windows `PATH` segments, environment variables, DLL overrides, and optional `winetricks` verbs.
   - Run recipe-specific steps (such as `dotnet tool install`, `dotnet new install`, `pip install`) and user-defined Wine or Host `post_install` hooks.
   - Record recipe version and digest in `winesmith-state.json`.

## Visual Design

```mermaid
flowchart LR
    Toml["winesmith.toml [toolchains]"] --> Compat["OS Compatibility Check"]
    Lock["winesmith.lock (--locked)"] --> Resolve["Resolve URL + SHA-256"]
    Compat --> Resolve
    Resolve --> Cache["Download & Verify Cache"]
    Cache --> Apply["Extract / Silent Install"]
    Apply --> Env["Register PATH, Env & DLL Overrides"]
    Env --> Hooks["Run Wine / Host post_install Hooks"]
    Hooks --> State["Update winesmith-state.json & winesmith.lock"]
```

## Implementation

### Built-In v1 Recipes

| Recipe | Artifacts and Provisioning | Default Environment and Cache |
| :--- | :--- | :--- |
| `dotnet` | Official `dotnet-sdk-<ver>-win-x64.zip` / `win-x86.zip`, `templates = [...]`, `tools = [...]` | `DOTNET_ROOT=C:\dotnet`, `DOTNET_CLI_TELEMETRY_OPTOUT=1`, optional shared host `NUGET_PACKAGES` (`~/.nuget/packages`) |
| `python` | Portable Windows Python (`win-amd64` / `win32`), `pip` bootstrap, declarative `packages = [...]` | `PATH` includes `C:\python` and `C:\python\Scripts`, shared `PIP_CACHE_DIR` |
| `inno` | Inno Setup unpacked or installed with `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART` | `PATH` includes `ISCC.exe` directory |
| `nsis` | Portable NSIS zip extracted into `C:\tools\nsis` | `PATH` includes `makensis.exe` directory |

### Generic Custom Recipe Schema

```toml
[toolchains.custom.my_sdk]
url = "https://example.com/my-sdk-1.2.zip"
sha256 = "0123456789abcdef..."
extract_to = "C:\\tools\\my-sdk"
# installer_args = ["/VERYSILENT", "/NORESTART"]  # used for .exe/.msi instead of extract_to
path = ["C:\\tools\\my-sdk\\bin"]
env = { MY_SDK_HOME = "C:\\tools\\my-sdk" }
dll_overrides = { "msvcp140" = "native,builtin" }
winetricks = []
post_install = [
  { wine = "my-sdk-tool --init" },
  { host = "python3 scripts/patch.py {{ prefix_drive_c }}/tools/my-sdk/tool.dll" }
]
```

### Lockfile Schema (`winesmith.lock`)

```toml
lock_version = 1

[runner]
kind = "kron4ek"
version = "10.0-staging-amd64-wow64"
url = "https://github.com/Kron4ek/Wine-Builds/releases/download/10.0/wine-10.0-staging-amd64-wow64.tar.xz"
sha256 = "..."

[[artifacts]]
recipe = "dotnet"
version = "10.0.403"
arch = "win64"
url = "https://builds.dotnet.microsoft.com/dotnet/Sdk/10.0.403/dotnet-sdk-10.0.403-win-x64.zip"
sha256 = "..."
```

### Edge Cases and Constraints

- Recipes MUST be idempotent: re-running `winesmith setup` skips already-satisfied recipes unless version, URL, SHA-256, or `--reinstall` changes.
- Custom recipes that omit `sha256` record the downloaded digest in `winesmith.lock` on first `setup` so subsequent `--locked` CI runs fail if upstream mutates the file.
