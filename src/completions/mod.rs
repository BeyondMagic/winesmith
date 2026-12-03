use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use directories::BaseDirs;
use serde::Serialize;

use crate::cli::CompleteKind;
use crate::config::{CliOverrides, LoadOptions, load};
use crate::error::{Result, WinesmithError};
use crate::prefix::PrefixManager;
use crate::runner::RunnerManager;

/// Single completion item consumed directly by Nushell custom completers (`{ value, description }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompletionItem {
    pub value: String,
    pub description: String,
}

/// Resolves the default Nushell autoload file path (`$XDG_CONFIG_HOME/nushell/autoload/winesmith.nu`
/// or `~/.config/nushell/autoload/winesmith.nu`).
pub fn default_nushell_autoload_path() -> Result<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.trim().is_empty()
    {
        return Ok(PathBuf::from(xdg.trim())
            .join("nushell")
            .join("autoload")
            .join("winesmith.nu"));
    }

    let base = BaseDirs::new().ok_or_else(|| WinesmithError::Io {
        action: "resolving Nushell autoload directory".to_string(),
        path: PathBuf::from("~/.config/nushell/autoload/winesmith.nu"),
        source: std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "could not determine user home directory",
        ),
    })?;

    Ok(base
        .home_dir()
        .join(".config")
        .join("nushell")
        .join("autoload")
        .join("winesmith.nu"))
}

/// Computes local, zero-network completion candidates for `winesmith __complete <kind>`.
/// Never fails when invoked outside a project directory; returns an empty list instead.
pub fn complete_candidates(
    kind: CompleteKind,
    manifest_path: Option<&Path>,
) -> Vec<CompletionItem> {
    match kind {
        CompleteKind::Tasks => complete_tasks(manifest_path),
        CompleteKind::TaskVars => complete_task_vars(manifest_path),
        CompleteKind::Targets => complete_targets(manifest_path),
        CompleteKind::Envs => complete_envs(),
        CompleteKind::Runners => complete_runners(manifest_path),
        CompleteKind::Toolchains => complete_toolchains(),
    }
}

fn load_nearest_config(
    manifest_path: Option<&Path>,
) -> Option<crate::config::schema::ResolvedConfig> {
    let opts = LoadOptions::from_process(
        manifest_path.map(Path::to_path_buf),
        CliOverrides::default(),
    )
    .ok()?;
    load(&opts).ok()
}

fn complete_tasks(manifest_path: Option<&Path>) -> Vec<CompletionItem> {
    let Some(cfg) = load_nearest_config(manifest_path) else {
        return Vec::new();
    };
    cfg.tasks
        .iter()
        .map(|(name, spec)| {
            let description = spec
                .description
                .clone()
                .filter(|d| !d.trim().is_empty())
                .unwrap_or_else(|| {
                    let count = spec.normalized_steps().len();
                    format!("Execute {count} task step(s).")
                });
            CompletionItem {
                value: name.clone(),
                description,
            }
        })
        .collect()
}

fn complete_task_vars(manifest_path: Option<&Path>) -> Vec<CompletionItem> {
    let Some(cfg) = load_nearest_config(manifest_path) else {
        return Vec::new();
    };
    cfg.vars
        .iter()
        .map(|(key, val)| {
            let rendered = match val {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            CompletionItem {
                value: format!("{key}="),
                description: format!("Override variable. Default: {rendered}."),
            }
        })
        .collect()
}

fn complete_targets(manifest_path: Option<&Path>) -> Vec<CompletionItem> {
    let Some(base_cfg) = load_nearest_config(manifest_path) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for target_name in &base_cfg.available_targets {
        let cli = CliOverrides {
            target: Some(target_name.clone()),
            ..CliOverrides::default()
        };
        let description = LoadOptions::from_process(manifest_path.map(Path::to_path_buf), cli)
            .ok()
            .and_then(|o| load(&o).ok())
            .map_or_else(
                || "Declared target profile.".to_string(),
                |resolved| {
                    format!(
                        "Windows {} ({}) target profile.",
                        resolved.windows.version, resolved.windows.arch
                    )
                },
            );
        items.push(CompletionItem {
            value: target_name.clone(),
            description,
        });
    }
    items
}

fn complete_envs() -> Vec<CompletionItem> {
    let Ok(mgr) = PrefixManager::from_host(true) else {
        return Vec::new();
    };
    let Ok(items) = mgr.list() else {
        return Vec::new();
    };
    items
        .into_iter()
        .map(|item| {
            let win = item
                .windows
                .map_or_else(|| "unknown".to_string(), |w| w.to_string());
            let arch = item
                .arch
                .map_or_else(|| "unknown".to_string(), |a| a.to_string());
            let health = if item.healthy {
                "healthy"
            } else {
                "incomplete"
            };
            CompletionItem {
                value: item.name,
                description: format!("Managed prefix ({win} {arch}, {health})."),
            }
        })
        .collect()
}

fn complete_runners(manifest_path: Option<&Path>) -> Vec<CompletionItem> {
    let steam_root = load_nearest_config(manifest_path).and_then(|c| c.steam_root);
    let Ok(mgr) = RunnerManager::from_host(steam_root, true) else {
        return Vec::new();
    };

    let mut seen = BTreeSet::new();
    let mut items = Vec::new();

    if let Ok(installed) = mgr.list_installed() {
        for r in installed {
            if seen.insert(r.id.clone()) {
                items.push(CompletionItem {
                    value: r.id,
                    description: format!("Installed portable {} runner.", r.kind),
                });
            }
        }
    }

    let detected = mgr.detect_local();
    if let Some(sys) = detected.system_wine
        && seen.insert("system".to_string())
    {
        items.push(CompletionItem {
            value: "system".to_string(),
            description: format!("System Wine ({}).", sys.version),
        });
    }

    for proton in detected.local_protons {
        let spec = format!("{}:{}", proton.kind, proton.name);
        if seen.insert(spec.clone()) {
            items.push(CompletionItem {
                value: spec,
                description: format!("Detected local {} installation.", proton.kind),
            });
        }
    }

    let default_kron4ek = format!("kron4ek:{}", crate::config::schema::DEFAULT_KRON4EK_VERSION);
    if seen.insert(default_kron4ek.clone()) {
        items.push(CompletionItem {
            value: default_kron4ek,
            description: "Default portable Kron4ek Wine 10 WoW64 runner.".to_string(),
        });
    }

    items
}

fn complete_toolchains() -> Vec<CompletionItem> {
    vec![
        CompletionItem {
            value: "dotnet@".to_string(),
            description: "Microsoft .NET SDK for Windows (example: dotnet@10.0.403).".to_string(),
        },
        CompletionItem {
            value: "python@".to_string(),
            description: "Portable Python for Windows via NuGet (example: python@3.12.7)."
                .to_string(),
        },
        CompletionItem {
            value: "inno@".to_string(),
            description: "Inno Setup Windows installer compiler (example: inno@6.7.4).".to_string(),
        },
        CompletionItem {
            value: "nsis@".to_string(),
            description: "NSIS portable installer compiler (example: nsis@3.10).".to_string(),
        },
    ]
}

/// Generates the complete Nushell 0.117+ integration script (`extern --strict`, `@structured`,
/// `def --wrapped`, and dynamic `__complete` custom completers).
pub fn generate_nushell_script() -> String {
    NUSHELL_INTEGRATION_SCRIPT.to_string()
}

const NUSHELL_INTEGRATION_SCRIPT: &str = r#"# First-class Nushell 0.117+ completions and structured output integration for winesmith.
# Generated by `winesmith completions nu`.

# Return project task names and descriptions for tab completion.
def "nu-complete winesmith tasks" []: nothing -> table {
    ^winesmith __complete tasks | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

# Return project variable override prefixes for tab completion.
def "nu-complete winesmith task-vars" []: nothing -> table {
    ^winesmith __complete task-vars | complete | if $in.exit_code == 0 { $in.stdout | from json } else { [] }
}

# Return project target profile names for tab completion.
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

# Return supported Wine display mode names.
def "nu-complete winesmith displays" []: nothing -> list<string> {
    ["none" "xvfb" "host"]
}

# Return supported starter manifest template names.
def "nu-complete winesmith init-templates" []: nothing -> list<string> {
    ["minimal" "dotnet" "python" "packaging"]
}

# Return supported shell completion targets.
def "nu-complete winesmith completion-shells" []: nothing -> list<string> {
    ["nu"]
}

# Compile and package Windows 7, 10, and 11 software on Linux via Wine and Proton.
extern --strict "winesmith" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
    --version # Show version information. Default: false.
]: nothing -> nothing

# Create a starter winesmith.toml manifest in the current directory.
extern --strict "winesmith init" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --template: string@"nu-complete winesmith init-templates" # Starter template to write. Default: "minimal".
    --force # Overwrite an existing manifest file. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> nothing

# Provision the runner, prefix directory, mounts, symlinks, toolchains, and lockfile.
extern --strict "winesmith setup" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets" # Target profile to provision.
    --runner: string@"nu-complete winesmith runners" # Runner identifier to use.
    --win: string@"nu-complete winesmith win-versions" # Windows version to configure.
    --arch: string@"nu-complete winesmith arches" # Windows architecture to configure.
    --display: string@"nu-complete winesmith displays" # Display mode for Wine execution. Default: "none".
    --gui # Forward host display variables to Wine. Default: false.
    --var: string@"nu-complete winesmith task-vars" # Template variable override in key=value form.
    --all-targets # Provision every declared target profile. Default: false.
    --locked # Fail when winesmith.lock is missing or outdated. Default: false.
    --reinstall # Rebuild prefix settings and reinstall toolchains. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> nothing

# Run a declared Wine or Linux host task from the project manifest.
def --wrapped "winesmith run" [
    task?: string@"nu-complete winesmith tasks" # Task name declared in winesmith.toml.
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets" # Target profile to execute.
    --runner: string@"nu-complete winesmith runners" # Runner identifier to use.
    --win: string@"nu-complete winesmith win-versions" # Windows version to configure.
    --arch: string@"nu-complete winesmith arches" # Windows architecture to configure.
    --display: string@"nu-complete winesmith displays" # Display mode for Wine execution. Default: "none".
    --gui # Forward host display variables to Wine. Default: false.
    --all-targets # Execute the task across every declared target profile. Default: false.
    --locked # Fail when winesmith.lock is missing or outdated. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    ...rest: string@"nu-complete winesmith task-vars" # Variable overrides in key=value form and extra flags.
]: nothing -> nothing {
    mut args = []
    if $manifest_path != null { $args = ($args | append ["--manifest-path" $manifest_path]) }
    if $target != null { $args = ($args | append ["--target" $target]) }
    if $runner != null { $args = ($args | append ["--runner" $runner]) }
    if $win != null { $args = ($args | append ["--win" $win]) }
    if $arch != null { $args = ($args | append ["--arch" $arch]) }
    if $display != null { $args = ($args | append ["--display" $display]) }
    if $gui { $args = ($args | append "--gui") }
    if $all_targets { $args = ($args | append "--all-targets") }
    if $locked { $args = ($args | append "--locked") }
    if $verbose { $args = ($args | append "--verbose") }
    if $quiet { $args = ($args | append "--quiet") }
    if $task != null { $args = ($args | append $task) }
    ^winesmith run ...$args ...$rest
}

# Execute a Windows command inside Wine with optional ad-hoc overrides.
def --wrapped "winesmith exec" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets" # Target profile from winesmith.toml.
    --runner: string@"nu-complete winesmith runners" # Runner identifier to use.
    --win: string@"nu-complete winesmith win-versions" # Windows version for the prefix.
    --arch: string@"nu-complete winesmith arches" # Windows architecture for the prefix.
    --display: string@"nu-complete winesmith displays" # Display mode for Wine execution. Default: "none".
    --gui # Forward host display variables to Wine. Default: false.
    --toolchain: string@"nu-complete winesmith toolchains" # Ad-hoc toolchain specification in recipe@version form.
    --no-translate-paths # Disable automatic Linux-to-Windows path translation. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    ...rest # Extra flags and Windows command arguments after --.
]: nothing -> nothing {
    mut args = []
    if $manifest_path != null { $args = ($args | append ["--manifest-path" $manifest_path]) }
    if $target != null { $args = ($args | append ["--target" $target]) }
    if $runner != null { $args = ($args | append ["--runner" $runner]) }
    if $win != null { $args = ($args | append ["--win" $win]) }
    if $arch != null { $args = ($args | append ["--arch" $arch]) }
    if $display != null { $args = ($args | append ["--display" $display]) }
    if $gui { $args = ($args | append "--gui") }
    if $toolchain != null { $args = ($args | append ["--toolchain" $toolchain]) }
    if $no_translate_paths { $args = ($args | append "--no-translate-paths") }
    if $verbose { $args = ($args | append "--verbose") }
    if $quiet { $args = ($args | append "--quiet") }
    ^winesmith exec ...$args ...$rest
}

# Launch an interactive Wine cmd.exe shell with the prefix environment loaded.
extern --strict "winesmith shell" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets" # Target profile to load.
    --runner: string@"nu-complete winesmith runners" # Runner identifier to use.
    --win: string@"nu-complete winesmith win-versions" # Windows version to configure.
    --arch: string@"nu-complete winesmith arches" # Windows architecture to configure.
    --display: string@"nu-complete winesmith displays" # Display mode for Wine execution. Default: "none".
    --gui # Forward host display variables to Wine. Default: false.
    --var: string@"nu-complete winesmith task-vars" # Template variable override in key=value form.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> nothing

# Audit host tools, runners, prefix registry, toolchains, and paths.
@structured [--json] { from json }
extern --strict "winesmith doctor" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets" # Target profile to audit.
    --json # Emit structured JSON output. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> record

# List all managed Wine prefix directories.
@structured [--json] { from json }
extern --strict "winesmith env list" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --json # Emit structured JSON output. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> table

# Inspect metadata and installed toolchains for a managed prefix directory.
@structured [--json] { from json }
extern --strict "winesmith env inspect" [
    name: string@"nu-complete winesmith envs" # Managed prefix name to inspect.
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --json # Emit structured JSON output. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> record

# Print the filesystem path to the active or named prefix directory.
extern --strict "winesmith env path" [
    name?: string@"nu-complete winesmith envs" # Optional managed prefix name.
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> string

# Delete a managed prefix directory.
extern --strict "winesmith env rm" [
    name: string@"nu-complete winesmith envs" # Managed prefix name to remove.
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> nothing

# Remove unused or orphaned managed prefix directories.
extern --strict "winesmith env prune" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --dry-run # Preview removals without deleting directories. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> nothing

# List installed portable Wine and Proton runners.
@structured [--json] { from json }
extern --strict "winesmith runner list" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --json # Emit structured JSON output. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> table

# Download and verify a portable Wine or Proton runner.
extern --strict "winesmith runner install" [
    spec: string@"nu-complete winesmith runners" # Runner specification to install.
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> nothing

# Remove an installed portable runner directory.
extern --strict "winesmith runner rm" [
    spec: string@"nu-complete winesmith runners" # Installed runner identifier to remove.
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> nothing

# Detect available system Wine, Steam Proton, and GE-Proton installations.
@structured [--json] { from json }
extern --strict "winesmith runner detect" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --json # Emit structured JSON output. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> record

# Print the resolved effective configuration and paths.
@structured [--json] { from json }
extern --strict "winesmith config" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets" # Target profile to resolve.
    --runner: string@"nu-complete winesmith runners" # Runner identifier to use.
    --win: string@"nu-complete winesmith win-versions" # Windows version to configure.
    --arch: string@"nu-complete winesmith arches" # Windows architecture to configure.
    --display: string@"nu-complete winesmith displays" # Display mode for Wine execution. Default: "none".
    --gui # Forward host display variables to Wine. Default: false.
    --var: string@"nu-complete winesmith task-vars" # Template variable override in key=value form.
    --json # Emit structured JSON output. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> record

# List declared project tasks and descriptions.
@structured [--json] { from json }
extern --strict "winesmith tasks" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --target: string@"nu-complete winesmith targets" # Target profile whose tasks should be listed.
    --json # Emit structured JSON output. Default: false.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> table

# Print the Nushell 0.117+ completion and structured integration script.
extern --strict "winesmith completions nu" [
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> string

# Install the completion script into the Nushell user autoload directory.
extern --strict "winesmith completions install" [
    shell: string@"nu-complete winesmith completion-shells" # Target shell name to install completions for.
    --path: path # Custom output file path to write. Default: ~/.config/nushell/autoload/winesmith.nu.
    --manifest-path: path # Manifest file to read. Default: nearest winesmith.toml.
    --verbose # Print detailed diagnostic logs to stderr. Default: false.
    --quiet # Suppress non-essential status messages. Default: false.
    --help # Show help information. Default: false.
]: nothing -> nothing
"#;
