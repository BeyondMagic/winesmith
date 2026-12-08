use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::cli::ShellArgs;
use crate::commands::exec::{RuntimeOptions, prepare_runtime};
use crate::config::CliOverrides;
use crate::easter::{InteractiveSurface, maybe_emit_interactive};
use crate::error::Result;
use crate::exec::{ExecOptions, WineCommandBody, run_in_wine};

/// Executes `winesmith shell` to launch an interactive Wine `cmd.exe` with the prefix environment loaded.
pub fn run(
    manifest_path: Option<PathBuf>,
    args: &ShellArgs,
    verbose: bool,
    quiet: bool,
) -> Result<()> {
    let runtime = prepare_runtime(
        manifest_path,
        CliOverrides::from(&args.overrides),
        &[],
        RuntimeOptions {
            verbose,
            quiet,
            ..RuntimeOptions::default()
        },
    )?;

    let title = format!(
        "winesmith ({} - {} {})",
        runtime.prefix.location.name, runtime.config.windows.version, runtime.config.windows.arch
    );

    let exec_opts = ExecOptions {
        config: &runtime.config,
        runner: &runtime.runner,
        prefix: &runtime.prefix,
        cwd: &runtime.cwd,
        display: runtime.config.windows.display,
        extra_env: BTreeMap::new(),
        extra_path_entries: Vec::new(),
        translate_paths: false,
        verbose,
        quiet,
    };

    maybe_emit_interactive(InteractiveSurface::Shell, quiet);
    run_in_wine(&exec_opts, &WineCommandBody::InteractiveShell { title })
}
