# winesmith

Compile, test, and package Windows 7, 10, and 11 software on Linux inside reproducible Wine and Proton environments without a virtual machine.

`winesmith` is a standalone Rust CLI that downloads pinned portable Wine runners, manages isolated or shared Windows prefixes, installs Windows toolchains and packagers declaratively, runs hybrid Wine and Linux host build tasks from `winesmith.toml`, and integrates natively with Nushell `0.117+`.

## Key Features

- **Zero-VM Portable Runners:** Downloads and SHA-256-verifies pinned Kron4ek Wine 10 WoW64 builds (`10.0-staging-amd64-wow64`) by default with zero 32-bit host multilib packages, or uses host `system` Wine, Steam `proton` (via `libraryfolders.vdf`), `ge-proton`, or explicit paths (`wine:/path`, `proton:/path`).
- **Reproducible Windows 7, 10, and 11 Prefixes:** Supports shared named/spec-hashed prefixes under `$XDG_DATA_HOME/winesmith/prefixes` or isolated per-project prefixes, guarded by advisory file locks, headless Mono/Gecko/crash-dialog suppression, `dosdevices/` drive mounts, `drive_c` symlinks, DLL overrides, registry keys, and automatic drift reconciliation.
- **Built-in and Generic Toolchain Recipes:** Provisions `.NET SDK`, portable Windows `Python` (NuGet `.nupkg` + `pip`), `Inno Setup`, `NSIS`, optional `winetricks` verbs, and arbitrary `[toolchains.custom.*]` `.zip`/`.tar.xz`/`.tar.gz`/`.7z`/`.msi`/`.exe` packages with SHA-256 verification and `win7` compatibility warnings.
- **Hybrid Wine and Host Task Runner:** Resolves `depends` DAGs with cycle detection, mixes Wine and Linux host steps with MiniJinja templates (`{{ winpath(...) }}`, `{{ prefix_drive_c }}`, conditionals), accepts positional `KEY=VALUE` CLI overrides, runs `/proc` regex `forbid_running` process guards, skips Wine boot on pure-host tasks, and supports `--all-targets` matrix execution.
- **First-Class Nushell `0.117+` Integration:** Emits `extern --strict` signatures with explicit `input -> output` types, `@structured [--json] { from json }` automatic table/record decoding on all query commands, `def --wrapped` passthrough for `run` and `exec`, and local sub-50 ms dynamic completions (`__complete`).
- **Strict Long-Flags-Only CLI:** Every command and generated Nushell signature uses explicit long flags (`--target`, `--locked`, `--verbose`, `--quiet`, `--help`) for readable scripts and zero short-flag ambiguity.

## Installation

Build and install from source (requires Rust 1.85+):

```sh
git clone https://github.com/BeyondMagic/winesmith.git
cd winesmith
cargo install --path .
```

Verify installation and audit your host environment:

```sh
winesmith --version
winesmith doctor
```

## Quick Start

### 1. Zero-Config Ad-Hoc Execution

Run a Windows command immediately without creating a `winesmith.toml`:

```sh
winesmith exec --win win7 -- cmd /c ver
winesmith exec --win win10 --toolchain python@3.12.7 -- python.exe --version
```

### 2. Project Setup and Tasks

Scaffold a starter manifest (`minimal`, `dotnet`, `python`, or `packaging`), provision the environment, and run tasks:

```sh
winesmith init --template dotnet
winesmith setup
winesmith run build config=Release
winesmith run test
winesmith shell
```

## Configuration (`winesmith.toml`)

`winesmith` merges configuration across six layers (lowest to highest priority):

1. Built-in defaults (`win10`, `win64`, `display = "none"`, `kron4ek:10.0-staging-amd64-wow64`, `prefix.mode = "shared"`)
2. User global config (`~/.config/winesmith/config.toml`, including optional `steam_root`)
3. Project manifest (`winesmith.toml`, discovered upward from the current directory)
4. Gitignored local overrides (`winesmith.local.toml`)
5. Environment variables (`WINESMITH_RUNNER`, `WINESMITH_WIN`, `WINESMITH_ARCH`, `WINESMITH_DISPLAY`, `WINESMITH_PREFIX`, `WINESMITH_STEAM_ROOT`, `WINESMITH_VAR_<NAME>`)
6. CLI flags (`--target`, `--runner`, `--win`, `--arch`, `--display`, `--gui`, `--var KEY=VALUE`, and positional `KEY=VALUE` on `run`)

### Example Manifest

```toml
[project]
name = "MyWindowsApp"

[windows]
version = "win10"
arch = "win64"
display = "none"
wineserver_persist_secs = 60

[runner]
kind = "kron4ek"
version = "10.0-staging-amd64-wow64"

[prefix]
mode = "shared"
name = "myapp-net8"

[mounts]
w = "."

[vars]
config = "Release"
project = "src/MyApp.csproj"

[toolchains.dotnet]
version = "8.0.415"
shared_nuget_cache = true
tools = ["dotnet-format"]

[toolchains.inno]
version = "6.7.4"

[targets.win7-x86]
windows = { version = "win7", arch = "win32" }

[targets.win11-x64]
windows = { version = "win11", arch = "win64" }

[tasks.build]
description = "Compile Windows application in Wine"
run = "dotnet build {{ winpath(project) }} -c {{ config }}"

[tasks.package]
description = "Build installer and copy output on Linux host"
depends = ["build"]
forbid_running = ["(?i)MyWindowsApp\\.exe"]
steps = [
  { wine = "ISCC.exe /DConfig={{ config }} {{ winpath('packaging/setup.iss') }}" },
  { host = "ls -lh Output/" }
]

[tasks.clean]
description = "Remove local build directories"
host = "rm -rf src/bin src/obj Output"
```

### Built-in and Custom Recipes

- `[toolchains.dotnet]`: Installs Microsoft `.NET SDK` (`win-x64` or `win-x86`) into `C:\dotnet`, configures `DOTNET_ROOT` and shared host `NUGET_PACKAGES`, installs `templates` and global `tools`, and runs `post_install` hooks.
- `[toolchains.python]`: Extracts portable Windows Python from NuGet (`python` or `pythonx86`) into `C:\python`, bootstraps `pip`, sets `PYTHONUTF8=1` and shared `PIP_CACHE_DIR`, and installs `packages`.
- `[toolchains.inno]`: Installs Inno Setup silently into `C:\tools\inno` and exposes `ISCC.exe` on `PATH`.
- `[toolchains.nsis]`: Extracts portable NSIS into `C:\tools\nsis` and exposes `makensis.exe` on `PATH`.
- `[toolchains.custom.<name>]`: Downloads `https://`, `http://`, or `file://` URLs with optional SHA-256 verification, extracts `.zip`/`.tar.xz`/`.tar.gz`/`.7z` to `extract_to` or runs silent `.msi`/`.exe` installers with `installer_args`, registers `path` and `env`, applies `dll_overrides` and `registry` entries, runs optional `winetricks`, and executes Wine or Host `post_install` hooks.

## Nushell `0.117+` Integration

Install the autoload script once:

```nu
winesmith completions install nu
```

This writes `~/.config/nushell/autoload/winesmith.nu` (override with `--path <FILE>`). Restart Nushell or run `source ~/.config/nushell/autoload/winesmith.nu`.

Once loaded:

- Fixed commands (`setup`, `init`, `shell`, `doctor`, `env *`, `runner *`, `config`, `tasks`, `completions`) get parse-time checking via `extern --strict`.
- Query commands automatically emit structured tables or records when piped without typing `--json`:

```nu
winesmith env list | where windows == "win7"
winesmith tasks | select name description
winesmith doctor | get checks | where status != "ok"
winesmith runner detect | get local_protons
```

- `winesmith run` and `winesmith exec` forward arbitrary Windows flags and `KEY=VALUE` overrides via `def --wrapped`, with live tab completion for tasks, task variables, targets, prefixes, runners, and toolchains.

## Reproducible CI Usage

Commit `winesmith.lock` generated by `winesmith setup` and enforce strict checksum verification in CI:

```sh
winesmith setup --all-targets --locked
winesmith run build --all-targets --locked config=Release
winesmith doctor --json
```

### Exit Codes

| Code | Meaning |
| :--- | :--- |
| `0` | Success (or child process exited with `0`). |
| `1` | Runtime error, failed download/extraction, failed `doctor` check, or non-zero child exit code (exact Windows/host exit codes are propagated directly). |
| `2` | Invalid CLI arguments, missing or invalid `winesmith.toml`, unknown target or task, or dependency cycle. |
| `3` | Lockfile missing under `--locked`, lockfile drift, or SHA-256 checksum mismatch. |
| `4` | Blocked by a `forbid_running` host process guard. |

## Development and Testing

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo test --test e2e -- --ignored --nocapture
```

Build the Zensical documentation site:

```sh
cd documentation
zensical build --clean
```

## License

`winesmith` is licensed under `AGPL-3.0-or-later` ([`LICENSE`](./LICENSE)) with a GCC-style Compilation Output Exception ([`COPYING.EXCEPTION`](./COPYING.EXCEPTION); see [ADR-002](./documentation/content/decision-record/002-license.md)). Binaries, installers, lockfiles, wrapper scripts, and shell completion files produced by running `winesmith` are not covered by AGPL-3.0.
