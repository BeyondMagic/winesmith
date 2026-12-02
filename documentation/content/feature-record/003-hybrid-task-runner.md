---
icon: lucide/play
---

# 003: Hybrid Task Runner and Execution

- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s):** João V. Farias
- **Traces to:** [ADR-006 Categories 4 and 6](../decision-record/006-requirements.md)

## Context

Compiling Windows software on Linux rarely consists of a single Wine command. Real workflows combine Wine compilation steps (`dotnet build`, `pyinstaller`, `iscc`), Linux host actions (copying artifacts, applying patches, deleting build folders), process safety checks (preventing mod installation while a game process holds file locks), and multi-OS builds across Windows 7, 10, and 11. This feature defines the execution engine, path translator, hybrid task runner, and zero-config ad-hoc `exec` flow.

## Benchmark

- **just / Taskfile / GNU Make:** Strong host task runners, yet unaware of Wine prefixes, `.cmd` quoting hazards, `Z:\` vs. mounted drive-letter paths, headless display suppression, or persistent `wineserver` lifecycles.
- **CoopCourier (`scripts/neorune.nu` + `Makefile`):** Direct real-world ancestor of `winesmith`; proved the need for hybrid Wine/Host steps, `forbid_running` process guards, symlinks, and template variables, while revealing race conditions from reusing a single `.bat` file.

## Interaction Flow

1. Parse requested command (`winesmith run <task> [key=val ...]`, `winesmith exec ... -- <cmd...>`, or `winesmith shell`).
2. Resolve active targets: default `[windows]`, named `--target <name>`, or all declared targets via `--all-targets`.
3. For `run`, topologically sort the `depends` graph (aborting with clear cycle diagnostics if cyclic) and render MiniJinja templates (`{{ var }}`, `{{ winpath(path) }}`, `{% if ... %}`).
4. Evaluate `forbid_running` host process regex patterns before executing guarded steps; abort with a clear diagnostic if any matching process is active.
5. For Wine steps:
   - Select display adapter (`display = "none"` unsets `DISPLAY`/`WAYLAND_DISPLAY`, `"xvfb"` wraps with `xvfb-run -a`, `"host"` / `--gui` forwards host display).
   - Write a unique per-invocation wrapper `C:\winesmith\tmp\run-<pid>-<seq>.cmd` setting merged Windows `PATH` and `[env]`, run it via the active runner, and remove the wrapper file on exit.
   - Optionally keep `wineserver -p<secs>` alive to avoid cold restarts between consecutive steps.
   - Forward stdin, stdout, stderr, POSIX signals, and exact child exit codes.
6. For Linux Host steps (`host = "..."`), execute via `/bin/sh -euo pipefail -c` with resolved template variables and prefix paths in environment.

## Visual Design

```mermaid
sequenceDiagram
    actor User
    participant CLI as winesmith
    participant Guard as Process Guard
    participant Wine as Runner (Wine / Proton)
    participant Host as Linux Host Shell

    User->>CLI: winesmith run install config=Release
    CLI->>CLI: Resolve depends DAG & render MiniJinja + winpath()
    CLI->>Wine: Execute build step via unique C:\winesmith\tmp\run-PID-1.cmd
    Wine-->>CLI: Exit code 0
    CLI->>Guard: Check forbid_running regexes
    Guard-->>CLI: No conflicting process
    CLI->>Host: Execute install host step
    Host-->>CLI: Exit code 0
    CLI-->>User: Exit code 0
```

## Implementation

### Safe Path Translation Rules

- `winpath("relative/or/abs/path")` canonicalizes the Linux path. If the path falls under a configured `[mounts]` drive (for example `w = "."`), it emits `W:\...`; otherwise it emits `Z:\...`.
- In `winesmith exec`, arguments starting with `/` that do NOT correspond to an existing Linux filesystem path (such as `/p:Configuration=Release`, `/DVersion=1.0`, `/c`) MUST NEVER be rewritten to `Z:\...`. Only arguments matching an existing local path (or explicit `./`, `../`, `~/`) are eligible when safe path translation is active.

### Real-World Parity Manifest (`CoopCourier/winesmith.toml`)

```toml
[project]
name = "CoopCourier"

[windows]
version = "win10"
arch = "win64"
display = "none"

[runner]
kind = "proton"
version = "Proton 9.0"

[prefix]
mode = "shared"
name = "neorune-net10"

[vars]
config = "Debug"
mod_name = "CoopCourier"
project = "source/CoopCourier.csproj"
game_dir = ""
game_compat_data = ""

[symlinks]
"users/steamuser/AppData/Local/Dungeons2/Saved/SaveGames" = "{{ game_compat_data }}/pfx/drive_c/users/steamuser/AppData/Local/Dungeons2/Saved/SaveGames"

[toolchains.dotnet]
version = "10.0.403"
shared_nuget_cache = true
templates = ["NeoRune.Templates"]
tools = ["NeoRune.Tool"]
post_install = [
  { host = "python3 scripts/patch-neorune.py {{ prefix_drive_c }}/users/steamuser/.dotnet/tools/.store/neorune.tool/1.0.0/neorune.tool/1.0.0/tools/net10.0/any/neorune.dll" }
]

[tasks.build]
description = "Build CoopCourier mod inside Wine"
run = "dotnet build {{ winpath(project) }} -c {{ config }} -p:NeoRuneInstall=false -p:AllowMissingPrunePackageData=true{% if profile %} -p:NeoRuneProfile=true{% endif %}"

[tasks.test]
description = "Run NeoRune test suite"
run = "neorune test --project {{ winpath(project) }}"

[tasks.install]
description = "Install compiled .pak files into Minecraft Dungeons II ~mods"
forbid_running = ["(?i)Dungeons.*\\.exe"]
host = "mkdir -p '{{ game_dir }}/Dungeons/Content/Paks/~mods/{{ mod_name }}' && cp -r source/bin/NeoRune/Pak/. '{{ game_dir }}/Dungeons/Content/Paks/~mods/{{ mod_name }}'"

[tasks.clean]
description = "Remove local build outputs"
host = "rm -rf source/bin source/obj"
```

### Edge Cases and Constraints

- Zero-config ad-hoc invocations (`winesmith exec --win win7 --arch win32 --toolchain python@3.8.10 -- python --version`) synthesize an ephemeral target spec in memory and reuse the spec-hashed shared prefix without requiring `winesmith.toml`.
- Wrapper `.cmd` cleanup MUST run in a drop guard even on `SIGINT`/`SIGTERM` or non-zero exit codes so `C:\winesmith\tmp\` does not leak stale batch files.
