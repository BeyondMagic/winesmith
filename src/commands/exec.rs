use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::cli::ExecArgs;
use crate::config::lockfile::Lockfile;
use crate::config::schema::{RegistryEntry, ResolvedConfig};
use crate::config::template::{TemplateEngine, expand_tilde};
use crate::config::{CliOverrides, LoadOptions, load_or_adhoc};
use crate::error::{Result, WinesmithError};
use crate::exec::{ExecOptions, WineCommandBody, run_in_wine};
use crate::prefix::{PrefixManager, PreparedPrefix, ProvisionRequest};
use crate::runner::{ResolvedRunnerBinary, RunnerManager};

/// Fully prepared runtime context (resolved config, runner binary, and ready prefix).
pub struct PreparedRuntime {
    pub config: ResolvedConfig,
    pub runner: ResolvedRunnerBinary,
    pub prefix: PreparedPrefix,
    pub cwd: PathBuf,
}

/// Resolves config (manifest or ad-hoc), runner, and lazily ensures the target prefix is ready.
pub fn prepare_runtime(
    manifest_path: Option<PathBuf>,
    overrides: CliOverrides,
    locked: bool,
    reinstall: bool,
    quiet: bool,
) -> Result<PreparedRuntime> {
    let options = LoadOptions::from_process(manifest_path, overrides)?;
    let cwd = options.cwd.clone();
    let config = load_or_adhoc(&options)?;

    let lockfile = if locked {
        Some(Lockfile::load_required(&config.lockfile_path)?)
    } else if config.lockfile_path.is_file() {
        Some(Lockfile::load(&config.lockfile_path)?)
    } else {
        None
    };

    let runner_mgr = RunnerManager::from_host(config.steam_root.clone(), quiet)?;
    let runner = runner_mgr.resolve(&config.runner, lockfile.as_ref(), locked)?;

    let symlinks = render_config_symlinks(&config)?;
    let (dll_overrides, registry) = collect_custom_prefix_tweaks(&config);

    let prefix_mgr = PrefixManager::from_host(quiet)?;
    let prefix = prefix_mgr.ensure_ready(&ProvisionRequest {
        config: &config,
        runner: &runner,
        symlinks,
        dll_overrides,
        registry,
        reinstall,
    })?;

    if !quiet {
        if prefix.was_created {
            eprintln!(
                "[winesmith] Initialized prefix `{}` ({} {})",
                prefix.location.name, config.windows.version, config.windows.arch
            );
        } else if prefix.was_reconciled {
            eprintln!(
                "[winesmith] Reconciled prefix `{}` ({} {})",
                prefix.location.name, config.windows.version, config.windows.arch
            );
        }
    }

    Ok(PreparedRuntime {
        config,
        runner,
        prefix,
        cwd,
    })
}

/// Executes `winesmith exec [flags] -- <cmd...>`.
pub fn run(
    manifest_path: Option<PathBuf>,
    args: &ExecArgs,
    verbose: bool,
    quiet: bool,
) -> Result<()> {
    if !args.toolchains.is_empty() {
        return Err(WinesmithError::NotImplemented {
            feature: "exec --toolchain".to_string(),
            phase: "Phase 5".to_string(),
        });
    }

    let runtime = prepare_runtime(
        manifest_path,
        CliOverrides::from(&args.overrides),
        false,
        false,
        quiet,
    )?;

    let exec_opts = ExecOptions {
        config: &runtime.config,
        runner: &runtime.runner,
        prefix: &runtime.prefix,
        cwd: &runtime.cwd,
        display: runtime.config.windows.display,
        extra_env: BTreeMap::new(),
        extra_path_entries: Vec::new(),
        translate_paths: !args.no_translate_paths,
        verbose,
        quiet,
    };

    run_in_wine(&exec_opts, &WineCommandBody::Argv(args.cmd.clone()))
}

/// Renders configured `[symlinks]` values through MiniJinja (skipping empty targets).
pub fn render_config_symlinks(config: &ResolvedConfig) -> Result<BTreeMap<String, PathBuf>> {
    if config.symlinks.is_empty() {
        return Ok(BTreeMap::new());
    }
    let engine = TemplateEngine::from_config(config, None);
    let mut rendered = BTreeMap::new();
    for (dest, raw_src) in &config.symlinks {
        let value = engine.render(&format!("symlinks.{dest}"), raw_src)?;
        let trimmed = value.trim();
        if trimmed.is_empty() {
            rendered.insert(dest.clone(), PathBuf::new());
        } else {
            rendered.insert(dest.clone(), expand_tilde(trimmed));
        }
    }
    Ok(rendered)
}

/// Collects declarative DLL overrides and registry entries from `[toolchains.custom.*]`.
pub fn collect_custom_prefix_tweaks(
    config: &ResolvedConfig,
) -> (BTreeMap<String, String>, Vec<RegistryEntry>) {
    let mut dlls = BTreeMap::new();
    let mut reg = Vec::new();
    for custom in config.toolchains.custom.values() {
        for (k, v) in &custom.dll_overrides {
            dlls.insert(k.clone(), v.clone());
        }
        reg.extend(custom.registry.clone());
    }
    (dlls, reg)
}
