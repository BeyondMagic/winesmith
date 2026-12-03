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

### Command Signature and Style Rules

All `winesmith` CLI options and every command, `extern`, and completer emitted by `winesmith completions nu` MUST obey these formatting and clarity rules:

1. **Explicit Type Signatures:** Every Nushell command and `extern` MUST declare an `input -> output` type signature. Write `nothing` when no value is consumed or returned, write the concrete return type (`table`, `record`, `list<string>`, `string`), and use `any` only when the output type cannot be known ahead of time.
2. **One Argument Per Line:** Place each parameter and flag on its own line with its type after `:` and an inline `#` comment on the same line explaining its purpose without repeating the parameter name.
3. **Long Flags Only:** Declare flags exclusively in two-dash long form (`--all`, `--force`, `--target`, `--verbose`, `--quiet`, `--help`). Single-dash short flags (`-a`, `-f`, `-t`, `-v`, `-q`, `-h`) MUST NOT be declared in the Rust CLI or in generated Nushell signatures.
4. **Clear, Consistent Vocabulary:** Use plain words with one meaning consistently across every command (for example, write "directory" rather than "dir", and "file to read" rather than "source").
5. **Comment Shape:** Put one space between the argument and `#`, begin with a capital letter, end with a period, keep the comment on a single line, and append `Default: <value>.` at the end when a default exists.

### Emitted Nushell Pattern (`winesmith completions nu`)

```nu
# Return project task names and descriptions for tab completion.
def "nu-complete winesmith tasks" []: nothing -> table {
    ^winesmith __complete tasks | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

# Return project target names for tab completion.
def "nu-complete winesmith targets" []: nothing -> table {
    ^winesmith __complete targets | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

# Return managed prefix names for tab completion.
def "nu-complete winesmith envs" []: nothing -> table {
    ^winesmith __complete envs | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

# Return installed and detected runner identifiers for tab completion.
def "nu-complete winesmith runners" []: nothing -> table {
    ^winesmith __complete runners | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

# Return built-in toolchain prefixes for tab completion.
def "nu-complete winesmith toolchains" []: nothing -> table {
    ^winesmith __complete toolchains | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

# Return supported Windows version names.
def "nu-complete winesmith win-versions" []: nothing -> list<string> {
    ["win7" "win10" "win11"]
}

# Return supported Windows architecture names.
def "nu-complete winesmith arches" []: nothing -> list<string> {
    ["win64" "win32"]
}

# Return supported display modes.
def "nu-complete winesmith displays" []: nothing -> list<string> {
    ["none" "xvfb" "host"]
}

# List all managed Wine prefixes.
@structured [--json] { from json }
extern --strict "winesmith env list" [
    --manifest-path: path   # Manifest file to read. Default: nearest winesmith.toml.
    --json                  # Emit structured JSON output. Default: false.
    --verbose               # Print detailed diagnostic logs to stderr. Default: false.
    --quiet                 # Suppress non-essential status messages. Default: false.
    --help                  # Show help information. Default: false.
]: nothing -> table

# List declared tasks from the project manifest.
@structured [--json] { from json }
extern --strict "winesmith tasks" [
    --manifest-path: path                                 # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets"      # Target profile to inspect.
    --json                                                # Emit structured JSON output. Default: false.
    --verbose                                             # Print detailed diagnostic logs to stderr. Default: false.
    --quiet                                               # Suppress non-essential status messages. Default: false.
    --help                                                # Show help information. Default: false.
]: nothing -> table

# Provision the runner, prefix, mounts, symlinks, toolchains, and lockfile.
extern --strict "winesmith setup" [
    --manifest-path: path                                 # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets"      # Target profile to provision.
    --all-targets                                         # Provision every declared target profile. Default: false.
    --locked                                              # Fail if the lockfile is missing or outdated. Default: false.
    --reinstall                                           # Rebuild prefix settings and reinstall toolchains. Default: false.
    --verbose                                             # Print detailed diagnostic logs to stderr. Default: false.
    --quiet                                               # Suppress non-essential status messages. Default: false.
    --help                                                # Show help information. Default: false.
]: nothing -> nothing

# Run a declared Wine or Linux host task from the project manifest.
def --wrapped "winesmith run" [
    task: string@"nu-complete winesmith tasks"            # Task name declared in winesmith.toml.
    ...rest                                               # Variable overrides in key=value form and extra flags.
]: nothing -> nothing {
    ^winesmith run $task ...$rest
}

# Execute a Windows command inside Wine with optional ad-hoc overrides.
def --wrapped "winesmith exec" [
    --target: string@"nu-complete winesmith targets"      # Target profile from winesmith.toml.
    --win: string@"nu-complete winesmith win-versions"    # Windows version for the prefix.
    --arch: string@"nu-complete winesmith arches"         # Windows architecture for the prefix.
    --display: string@"nu-complete winesmith displays"    # Display mode for Wine execution. Default: "none".
    --gui                                                 # Forward host display variables. Default: false.
    ...rest                                               # Extra flags and Windows command arguments after --.
]: nothing -> nothing {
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
