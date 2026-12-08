use std::path::PathBuf;

use clap::{Arg, ArgAction, Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};

use crate::config::schema::{DisplayMode, WindowsArch, WindowsVersion};

/// Compile and package Windows 7, 10, and 11 software on Linux via Wine and Proton.
#[derive(Debug, Parser)]
#[command(
    name = "winesmith",
    version,
    about = "Compile and package Windows 7/10/11 software on Linux via Wine and Proton",
    propagate_version = true,
    disable_help_flag = true,
    disable_version_flag = true
)]
pub struct Cli {
    /// Path to a specific winesmith.toml manifest (defaults to searching upward from cwd)
    #[arg(long, global = true, value_name = "FILE", env = "WINESMITH_MANIFEST")]
    pub manifest_path: Option<PathBuf>,

    /// Enable verbose diagnostics on stderr
    #[arg(long, global = true, conflicts_with = "quiet")]
    pub verbose: bool,

    /// Suppress non-essential status output
    #[arg(long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,

    #[command(subcommand)]
    pub command: Command,
}

/// Outcome of strict CLI argument parsing, separating immediate exits from runnable commands.
#[derive(Debug)]
pub enum ParseOutcome {
    Command(Cli),
    VersionRequested,
    ErrorReported(u8),
}

impl Cli {
    /// Builds the `clap::Command` tree with strict long-flags-only enforcement (no single-dash flags).
    pub fn build_command() -> clap::Command {
        let root = Self::command()
            .arg(
                Arg::new("help")
                    .long("help")
                    .global(true)
                    .action(ArgAction::Help)
                    .help("Show help information."),
            )
            .arg(
                Arg::new("version")
                    .long("version")
                    .action(ArgAction::Version)
                    .help("Show version information."),
            );
        enforce_long_flags_only(root)
    }

    /// Parses process arguments using the long-flags-only command tree.
    pub fn parse_strict() -> Self {
        let matches = Self::build_command().get_matches();
        Self::from_arg_matches(&matches).unwrap_or_else(|err| err.exit())
    }

    /// Parses process arguments while routing `--version` and nostalgic `--win` hints cleanly.
    pub fn parse_strict_outcome() -> ParseOutcome {
        let quiet_requested = args_before_double_dash_has_quiet(std::env::args_os());
        match Self::build_command().try_get_matches() {
            Ok(matches) => {
                let cli = Self::from_arg_matches(&matches).unwrap_or_else(|err| err.exit());
                ParseOutcome::Command(cli)
            }
            Err(err) if err.kind() == clap::error::ErrorKind::DisplayVersion => {
                ParseOutcome::VersionRequested
            }
            Err(err) => {
                let nostalgic = extract_nostalgic_win_from_clap(&err);
                let code = u8::try_from(err.exit_code()).unwrap_or(2);
                let _ = err.print();
                if let Some(val) = nostalgic {
                    crate::easter::maybe_emit_nostalgic_hint(&val, quiet_requested);
                }
                ParseOutcome::ErrorReported(code)
            }
        }
    }

    /// Parses explicit arguments using the long-flags-only command tree (for tests).
    pub fn try_parse_strict<I, T>(itr: I) -> std::result::Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let matches = Self::build_command().try_get_matches_from(itr)?;
        Self::from_arg_matches(&matches)
    }
}

fn args_before_double_dash_has_quiet<I, T>(args: I) -> bool
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString>,
{
    for arg in args {
        let os = arg.into();
        if os == "--" {
            break;
        }
        if os == "--quiet" {
            return true;
        }
    }
    false
}

/// Extracts an invalid `--win` value from a `clap::Error` when present.
pub fn extract_nostalgic_win_from_clap(err: &clap::Error) -> Option<String> {
    use clap::error::{ContextKind, ContextValue, ErrorKind};

    if err.kind() != ErrorKind::InvalidValue {
        return None;
    }
    let is_win_arg = matches!(
        err.get(ContextKind::InvalidArg),
        Some(ContextValue::String(arg)) if arg == "--win" || arg.starts_with("--win ")
    );
    if !is_win_arg {
        return None;
    }
    match err.get(ContextKind::InvalidValue) {
        Some(ContextValue::String(val)) => Some(val.clone()),
        _ => None,
    }
}

fn enforce_long_flags_only(cmd: clap::Command) -> clap::Command {
    cmd.disable_help_flag(true)
        .disable_version_flag(true)
        .mut_subcommands(enforce_long_flags_only)
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Scaffold a starter winesmith.toml manifest
    Init(InitArgs),

    /// Provision runner, Wine prefix, mounts, symlinks, toolchains, and winesmith.lock
    Setup(SetupArgs),

    /// Run a declared Wine or Linux host task from winesmith.toml
    Run(RunArgs),

    /// Execute a command inside Wine (project manifest or zero-config ad-hoc)
    Exec(ExecArgs),

    /// Launch an interactive Wine cmd.exe shell with prefix environment loaded
    Shell(ShellArgs),

    /// Audit host tools, runners, prefix registry, toolchains, and paths
    Doctor(DoctorArgs),

    /// Manage shared and isolated Wine prefixes
    Env(EnvArgs),

    /// Manage and auto-detect Wine and Proton runners
    Runner(RunnerArgs),

    /// Print resolved effective configuration and paths
    Config(ConfigArgs),

    /// List declared project tasks and descriptions
    Tasks(TasksArgs),

    /// Generate or install first-class Nushell completions
    Completions(CompletionsArgs),

    /// Internal fast JSON completion provider for Nushell custom completers
    #[command(name = "__complete", hide = true)]
    Complete(CompleteArgs),

    /// Hidden cellar tasting note
    #[command(hide = true)]
    Vintage,

    /// Hidden celebratory toast
    #[command(hide = true)]
    Toast,

    /// Hidden forge motto
    #[command(hide = true)]
    Anvil,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum InitTemplate {
    Minimal,
    Dotnet,
    Python,
    Packaging,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// Starter manifest template
    #[arg(long, value_enum, default_value_t = InitTemplate::Minimal)]
    pub template: InitTemplate,

    /// Overwrite an existing winesmith.toml
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct TargetOverrideFlags {
    /// Target profile declared under [targets.<name>]
    #[arg(long, value_name = "NAME")]
    pub target: Option<String>,

    /// Override runner spec (e.g. kron4ek:10.0-staging-amd64-wow64, system, proton, ge-proton:<tag>)
    #[arg(long, value_name = "SPEC", env = "WINESMITH_RUNNER")]
    pub runner: Option<String>,

    /// Override Windows version (win7, win10, win11)
    #[arg(long, value_enum, env = "WINESMITH_WIN")]
    pub win: Option<WindowsVersion>,

    /// Override Windows architecture (win64, win32)
    #[arg(long, value_enum, env = "WINESMITH_ARCH")]
    pub arch: Option<WindowsArch>,

    /// Override display mode (none, xvfb, host)
    #[arg(long, value_enum, env = "WINESMITH_DISPLAY")]
    pub display: Option<DisplayMode>,

    /// Shorthand for --display host
    #[arg(long, conflicts_with = "display")]
    pub gui: bool,

    /// Override a template variable (repeatable KEY=VALUE)
    #[arg(long = "var", value_name = "KEY=VALUE")]
    pub vars: Vec<String>,
}

#[derive(Debug, Args)]
pub struct SetupArgs {
    #[command(flatten)]
    pub overrides: TargetOverrideFlags,

    /// Provision every declared target profile
    #[arg(long, conflicts_with = "target")]
    pub all_targets: bool,

    /// Fail if winesmith.lock is missing, outdated, or mismatches checksums
    #[arg(long)]
    pub locked: bool,

    /// Rebuild prefix configuration and reinstall toolchains
    #[arg(long)]
    pub reinstall: bool,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    /// Task name declared under [tasks.<name>]
    pub task: String,

    #[command(flatten)]
    pub overrides: TargetOverrideFlags,

    /// Execute the task across all declared targets
    #[arg(long, conflicts_with = "target")]
    pub all_targets: bool,

    /// Fail if winesmith.lock is missing or out of date
    #[arg(long)]
    pub locked: bool,

    /// Variable overrides in KEY=VALUE form
    #[arg(value_name = "KEY=VALUE")]
    pub task_vars: Vec<String>,
}

#[derive(Debug, Args)]
pub struct ExecArgs {
    #[command(flatten)]
    pub overrides: TargetOverrideFlags,

    /// Ad-hoc toolchain specs (e.g. dotnet@10.0.403, python@3.12.7, inno@6.3.3, nsis@3.10)
    #[arg(long = "toolchain", value_name = "RECIPE@VERSION")]
    pub toolchains: Vec<String>,

    /// Disable automatic safe Linux-to-Windows path translation on command arguments
    #[arg(long)]
    pub no_translate_paths: bool,

    /// Windows command and arguments to run inside Wine
    #[arg(last = true, required = true, value_name = "CMD")]
    pub cmd: Vec<String>,
}

#[derive(Debug, Args)]
pub struct ShellArgs {
    #[command(flatten)]
    pub overrides: TargetOverrideFlags,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Target profile to audit
    #[arg(long, value_name = "NAME")]
    pub target: Option<String>,

    /// Emit structured JSON to stdout
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct EnvArgs {
    #[command(subcommand)]
    pub action: EnvCommand,
}

#[derive(Debug, Subcommand)]
pub enum EnvCommand {
    /// List all managed Wine prefixes
    List {
        /// Emit structured JSON to stdout
        #[arg(long)]
        json: bool,
    },
    /// Inspect metadata and installed toolchains for a prefix
    Inspect {
        /// Prefix name
        name: String,
        /// Emit structured JSON to stdout
        #[arg(long)]
        json: bool,
    },
    /// Print filesystem path to the active or named prefix
    Path {
        /// Optional prefix name
        name: Option<String>,
    },
    /// Delete a managed prefix directory
    Rm {
        /// Prefix name
        name: String,
    },
    /// Remove unused or orphaned prefix directories
    Prune {
        /// Preview removals without deleting files
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Args)]
pub struct RunnerArgs {
    #[command(subcommand)]
    pub action: RunnerCommand,
}

#[derive(Debug, Subcommand)]
pub enum RunnerCommand {
    /// List installed portable runners
    List {
        /// Emit structured JSON to stdout
        #[arg(long)]
        json: bool,
    },
    /// Pre-download and verify a portable runner (e.g. kron4ek:10.0-staging-amd64-wow64)
    Install {
        /// Runner specification
        spec: String,
    },
    /// Remove an installed portable runner
    Rm {
        /// Runner identifier
        spec: String,
    },
    /// Detect available system Wine, Steam Proton, and GE-Proton installations
    Detect {
        /// Emit structured JSON to stdout
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Args)]
pub struct ConfigArgs {
    #[command(flatten)]
    pub overrides: TargetOverrideFlags,

    /// Emit resolved effective configuration as JSON to stdout
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct TasksArgs {
    /// Target profile whose resolved task commands should be shown
    #[arg(long, value_name = "NAME")]
    pub target: Option<String>,

    /// Emit task list as JSON to stdout
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct CompletionsArgs {
    #[command(subcommand)]
    pub action: CompletionsCommand,
}

#[derive(Debug, Subcommand)]
pub enum CompletionsCommand {
    /// Print the Nushell 0.117+ completion and @structured integration script to stdout
    Nu,
    /// Install the Nushell script into ~/.config/nushell/autoload/winesmith.nu
    Install {
        /// Target shell (currently supports `nu`)
        #[arg(value_enum)]
        shell: CompletionShell,
        /// Override destination path
        #[arg(long, value_name = "FILE")]
        path: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    Nu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompleteKind {
    Tasks,
    TaskVars,
    Targets,
    Envs,
    Runners,
    Toolchains,
}

#[derive(Debug, Args)]
pub struct CompleteArgs {
    /// Completion category to query
    #[arg(value_enum)]
    pub kind: CompleteKind,
}
