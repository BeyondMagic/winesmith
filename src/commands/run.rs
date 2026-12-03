use std::path::{Path, PathBuf};

use crate::cli::RunArgs;
use crate::commands::exec::{RuntimeOptions, prepare_runtime_for_config};
use crate::config::schema::{ResolvedConfig, RunnerKind};
use crate::config::{CliOverrides, LoadOptions, load};
use crate::error::Result;
use crate::prefix::PrefixManager;
use crate::tasks::{
    TaskRunOptions, TaskRuntime, dag_requires_wine, execute_task_dag, resolve_task_dag,
};

/// Executes `winesmith run <task> [--target <name> | --all-targets] [--locked] [KEY=VALUE ...]`.
pub fn run(manifest_path: Option<&Path>, args: &RunArgs, verbose: bool, quiet: bool) -> Result<()> {
    let mut base_cli = CliOverrides::from(&args.overrides);
    base_cli.vars.extend(args.task_vars.iter().cloned());

    let initial_opts =
        LoadOptions::from_process(manifest_path.map(Path::to_path_buf), base_cli.clone())?;
    let initial_cfg = load(&initial_opts)?;

    let targets_to_run: Vec<Option<String>> =
        if args.all_targets && !initial_cfg.available_targets.is_empty() {
            initial_cfg
                .available_targets
                .iter()
                .cloned()
                .map(Some)
                .collect()
        } else {
            vec![args.overrides.target.clone()]
        };

    let multi_target = targets_to_run.len() > 1;
    let task_opts = TaskRunOptions { verbose, quiet };

    for target in targets_to_run {
        let mut target_cli = base_cli.clone();
        target_cli.target.clone_from(&target);

        let opts = LoadOptions::from_process(manifest_path.map(Path::to_path_buf), target_cli)?;
        let cwd = opts.cwd.clone();
        let cfg = load(&opts)?;

        // Validate and topologically order the DAG before provisioning any Wine runtime
        let order = resolve_task_dag(&cfg.tasks, &args.task)?;

        if multi_target && !quiet {
            let label = target.as_deref().unwrap_or("default");
            eprintln!(
                "[winesmith] Target `{label}` ({} {}): running `{}`",
                cfg.windows.version, cfg.windows.arch, args.task
            );
        }

        if dag_requires_wine(&cfg.tasks, &order) {
            let runtime = prepare_runtime_for_config(
                cfg,
                cwd,
                RuntimeOptions {
                    locked: args.locked,
                    reinstall: false,
                    verbose,
                    quiet,
                },
            )?;
            execute_task_dag(
                &runtime.config,
                &TaskRuntime::Wine(&runtime),
                &order,
                task_opts,
            )?;
        } else {
            let (prefix_dir, prefix_drive_c) = lexical_prefix_paths(&cfg, quiet)?;
            let runtime = TaskRuntime::HostOnly {
                prefix_dir,
                prefix_drive_c,
            };
            execute_task_dag(&cfg, &runtime, &order, task_opts)?;
        }
    }

    Ok(())
}

/// Computes deterministic prefix paths lexically for pure-host task graphs without downloading
/// a runner or creating a Wine prefix on disk.
fn lexical_prefix_paths(config: &ResolvedConfig, quiet: bool) -> Result<(PathBuf, PathBuf)> {
    let prefix_mgr = PrefixManager::from_host(quiet)?;
    let runner_hint = match (&config.runner.version, &config.runner.path) {
        (Some(ver), _) => format!("{}-{ver}", config.runner.kind),
        (None, Some(path)) => format!("{}-{}", config.runner.kind, path.display()),
        (None, None) => config.runner.kind.to_string(),
    };
    let loc = prefix_mgr.resolve_location(config, &runner_hint);
    let drive_c = match config.runner.kind {
        RunnerKind::Proton | RunnerKind::GeProton => loc.dir.join("pfx").join("drive_c"),
        RunnerKind::Kron4ek | RunnerKind::System => loc.dir.join("drive_c"),
    };
    Ok((loc.dir, drive_c))
}
