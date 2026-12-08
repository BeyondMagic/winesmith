use std::path::Path;

use crate::cli::SetupArgs;
use crate::commands::exec::{collect_custom_prefix_tweaks, render_config_symlinks};
use crate::config::lockfile::Lockfile;
use crate::config::{CliOverrides, LoadOptions, load};
use crate::easter::{InteractiveSurface, maybe_emit_interactive};
use crate::error::Result;
use crate::prefix::{PrefixManager, ProvisionRequest};
use crate::recipe::{RecipeContext, RecipeEndpoints, provision_all};
use crate::runner::RunnerManager;

/// Executes `winesmith setup [--target <name> | --all-targets] [--locked] [--reinstall]`.
pub fn run(
    manifest_path: Option<&Path>,
    args: &SetupArgs,
    verbose: bool,
    quiet: bool,
) -> Result<()> {
    let base_cli = CliOverrides::from(&args.overrides);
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

    let lockfile_path = initial_cfg.lockfile_path.clone();
    let lockfile_existed = lockfile_path.is_file();
    let mut lockfile = if args.locked {
        Lockfile::load_required(&lockfile_path)?
    } else if lockfile_existed {
        Lockfile::load(&lockfile_path)?
    } else {
        Lockfile::new()
    };
    let mut lockfile_dirty = false;

    for target in targets_to_run {
        let mut target_cli = base_cli.clone();
        target_cli.target.clone_from(&target);
        let opts = LoadOptions::from_process(manifest_path.map(Path::to_path_buf), target_cli)?;
        let cfg = load(&opts)?;

        let runner_mgr = RunnerManager::from_host(cfg.steam_root.clone(), quiet)?;
        let runner = runner_mgr.resolve(&cfg.runner, Some(&lockfile), args.locked)?;

        if !args.locked
            && let Some(locked_runner) = runner.to_locked_runner()
            && lockfile.runner.as_ref() != Some(&locked_runner)
        {
            lockfile.upsert_runner(locked_runner)?;
            lockfile_dirty = true;
        }

        let symlinks = render_config_symlinks(&cfg)?;
        let (dll_overrides, registry) = collect_custom_prefix_tweaks(&cfg);
        let prefix_mgr = PrefixManager::from_host(quiet)?;
        let mut prefix = prefix_mgr.ensure_ready(&ProvisionRequest {
            config: &cfg,
            runner: &runner,
            symlinks,
            dll_overrides,
            registry,
            reinstall: args.reinstall,
        })?;

        let summary = {
            let mut ctx = RecipeContext {
                config: &cfg,
                runner: &runner,
                prefix: &mut prefix,
                cache_dir: runner_mgr.paths.cache_dir.clone(),
                lockfile: Some(&mut lockfile),
                locked: args.locked,
                reinstall: args.reinstall,
                endpoints: RecipeEndpoints::default(),
                verbose,
                quiet,
            };
            provision_all(&mut ctx)?
        };
        if summary.lockfile_changed {
            lockfile_dirty = true;
        }

        if !quiet {
            let target_label = target.as_deref().unwrap_or("default");
            println!(
                "Setup complete [{target_label}]: prefix `{}` ({} {}), runner `{}`",
                prefix.location.name, cfg.windows.version, cfg.windows.arch, runner.id
            );
            if !summary.installed.is_empty() {
                println!("  Installed: {}", summary.installed.join(", "));
            }
            if !summary.skipped.is_empty() {
                println!("  Up to date: {}", summary.skipped.join(", "));
            }
        }
    }

    let has_entries = lockfile.runner.is_some() || !lockfile.artifacts.is_empty();
    if !args.locked && (lockfile_dirty || (!lockfile_existed && has_entries)) {
        lockfile.save(&lockfile_path)?;
        if !quiet {
            println!("Updated lockfile: {}", lockfile_path.display());
        }
    }

    maybe_emit_interactive(InteractiveSurface::Setup, quiet);
    Ok(())
}
