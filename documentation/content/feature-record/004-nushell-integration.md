---
icon: lucide/terminal
---

# 004: Nushell Integration

- **Status:** Accepted
- **Date:** 2026-12-02
- **Author(s):** João V. Farias
- **Traces to:** [ADR-006 Category 8](../decision-record/006-requirements.md) and [ADR-010](../decision-record/010-ux-paradigm.md)

## Context

Static `clap_complete` scripts only complete fixed subcommand names and flags. They cannot complete project-specific tasks from `winesmith.toml`, target names, or managed prefixes, and they break when Nushell parses arbitrary Windows flags passed to `winesmith exec` or `key=val` arguments passed to `winesmith run`. Modern Nushell (`0.117+`) provides `extern --strict`, `@structured`, `def --wrapped`, and `$nu.user-autoload-dirs`, allowing `winesmith` to feel native inside Nushell.

## Benchmark

- **Generic `clap_complete_nushell`:** Generates basic `extern` signatures, yet lacks dynamic project completers, `@structured` auto-decoding, and `def --wrapped` passthrough handling for arbitrary external flags.
- **Native Nushell 0.117 externs (`@structured`, `--strict`, `def --wrapped`):** Gives parse-time typo checks on fixed commands, clean human tables in interactive terminal output, automatic structured tables when piped, and frictionless argument forwarding for passthrough commands.

## Interaction Flow

1. User runs `winesmith completions install nu` once (or redirects `winesmith completions nu` manually).
2. `winesmith` writes the generated script to `$XDG_CONFIG_HOME/nushell/autoload/winesmith.nu` (default `~/.config/nushell/autoload/winesmith.nu`).
3. When the user types in Nushell:
   - Fixed-flag subcommands (`setup`, `init`, `shell`, `doctor`, `env *`, `runner *`, `config`, `tasks`, `completions`) are checked at parse time by `extern --strict`.
   - Query subcommands (`env list`, `env inspect`, `runner list`, `runner detect`, `tasks`, `config`, `doctor`) print human tables in the terminal, and automatically inject `--json` and decode via `{ from json }` when piped (`winesmith env list | where windows == "win7"`).
   - Passthrough subcommands (`winesmith run` and `winesmith exec`) use `def --wrapped` so Windows `/flag` switches, `--` operands, and `key=val` overrides pass directly to `^winesmith` without parse errors while keeping tab completion.
   - Pressing `TAB` on dynamic arguments calls hidden `winesmith __complete <kind>`, which reads local `winesmith.toml` or XDG stores in under 50 ms and returns JSON `[{value, description}]` records.

## Visual Design

```mermaid
flowchart LR
    Nu["Nushell 0.117+ Session"] -->|autoload| Script["~/.config/nushell/autoload/winesmith.nu"]
    Script -->|Fixed subcommands| Strict["extern --strict"]
    Script -->|Query subcommands| Struct["extern --strict + @structured [--json]"]
    Script -->|exec & run| Wrapped["def --wrapped (...$rest)"]
    Script -->|TAB completion| Hidden["^winesmith __complete <kind>"]
    Hidden --> Local["Local winesmith.toml & XDG stores (<50ms)"]
    Struct -->|Piped| Table["Native Nushell Table / Record"]
    Struct -->|Terminal| Text["Human-Readable Table"]
```

## Implementation

### Emitted Nushell Pattern (`winesmith completions nu`)

```nu
def "nu-complete winesmith tasks" [] {
    ^winesmith __complete tasks | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

def "nu-complete winesmith targets" [] {
    ^winesmith __complete targets | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

def "nu-complete winesmith envs" [] {
    ^winesmith __complete envs | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

def "nu-complete winesmith runners" [] {
    ^winesmith __complete runners | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

def "nu-complete winesmith toolchains" [] {
    ^winesmith __complete toolchains | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

def "nu-complete winesmith win-versions" [] { ["win7" "win10" "win11"] }
def "nu-complete winesmith arches" [] { ["win64" "win32"] }
def "nu-complete winesmith displays" [] { ["none" "xvfb" "host"] }

@structured [--json] { from json }
extern --strict "winesmith env list" [
    --json          # Output JSON
    --help(-h)      # Show help
]: nothing -> table

@structured [--json] { from json }
extern --strict "winesmith tasks" [
    --json          # Output JSON
    --help(-h)      # Show help
]: nothing -> table

extern --strict "winesmith setup" [
    --target(-t): string@"nu-complete winesmith targets"  # Target profile to provision
    --all-targets                                         # Provision all declared targets
    --locked                                              # Enforce winesmith.lock strictly
    --reinstall                                           # Rebuild prefix and reinstall toolchains
    --verbose(-v)                                         # Verbose diagnostics
    --quiet(-q)                                           # Minimal output
    --help(-h)                                            # Show help
]

def --wrapped "winesmith run" [
    task: string@"nu-complete winesmith tasks"            # Task name from winesmith.toml
    ...rest                                               # key=val overrides and flags
] {
    ^winesmith run $task ...$rest
}

def --wrapped "winesmith exec" [
    --target(-t): string@"nu-complete winesmith targets"  # Target profile from winesmith.toml
    --win: string@"nu-complete winesmith win-versions"    # Ad-hoc Windows version
    --arch: string@"nu-complete winesmith arches"         # Ad-hoc architecture
    --display: string@"nu-complete winesmith displays"    # Display mode
    --gui                                                 # Shorthand for --display host
    ...rest                                               # Extra flags and `-- <windows-cmd...>`
] {
    mut args = []
    if $target != null { $args = ($args | append ["--target" $target]) }
    if $win != null { $args = ($args | append ["--win" $win]) }
    if $arch != null { $args = ($args | append ["--arch" $arch]) }
    if $display != null { $args = ($args | append ["--display" $display]) }
    if $gui { $args = ($args | append "--gui") }
    ^winesmith exec ...$args ...$rest
}
```

### Hidden Completion Provider (`winesmith __complete <kind>`)

Supported `<kind>` values:

- `tasks`: Declared tasks from nearest `winesmith.toml` (`value`, `description`).
- `task-vars`: Declared `[vars]` keys formatted as `<key>=` with default value in `description`.
- `targets`: Declared `[targets.*]` names with resolved `(windows.version, windows.arch)` in `description`.
- `envs`: Existing prefix names under `$XDG_DATA_HOME/winesmith/prefixes/`.
- `runners`: Installed runner identifiers under `$XDG_DATA_HOME/winesmith/runners/` plus detected local runners.
- `toolchains`: Built-in recipes (`dotnet@`, `python@`, `inno@`, `nsis@`).

### Edge Cases and Constraints

- `winesmith __complete` MUST never fail noisily when run outside a `winesmith.toml` directory; it returns `[]` with exit code `0`.
- Integration tests MUST execute `nu --commands "source <generated_file>"` whenever `nu` is available on the machine so broken signatures or Nushell syntax regressions fail CI immediately.
- Users can bypass `extern` or `@structured` at any time using Nushell's caret prefix (`^winesmith ...`).
