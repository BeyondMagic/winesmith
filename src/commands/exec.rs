use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::cli::ExecArgs;
use crate::config::lockfile::Lockfile;
use crate::config::schema::{RegistryEntry, ResolvedConfig};
use crate::config::template::{TemplateEngine, expand_tilde};
use crate::config::{CliOverrides, LoadOptions, load_or_adhoc};
use crate::error::Result;
use crate::exec::{ExecOptions, WineCommandBody, run_in_wine};
use crate::prefix::{PrefixManager, PreparedPrefix, ProvisionRequest};
use crate::recipe::{RecipeContext, RecipeEndpoints, apply_adhoc_toolchains, provision_all};
use crate::runner::{ResolvedRunnerBinary, RunnerManager};

/// Fully prepared runtime context (resolved config, runner binary, and ready prefix).
pub struct PreparedRuntime {
    pub config: ResolvedConfig,
    pub runner: ResolvedRunnerBinary,
    pub prefix: PreparedPrefix,
    pub cwd: PathBuf,
}

/// Options controlling lazy runtime provisioning before `exec`, `shell`, or `run`.
#[derive(Debug, Default, Clone, Copy)]
pub struct RuntimeOptions {
    pub locked: bool,
    pub reinstall: bool,
    pub verbose: bool,
    pub quiet: bool,
}

/// Resolves config (manifest or ad-hoc), runner, and lazily ensures the target prefix and
/// any ad-hoc/configured toolchains are ready.
pub fn prepare_runtime(
    manifest_path: Option<PathBuf>,
    overrides: CliOverrides,
    extra_toolchains: &[String],
    opts: RuntimeOptions,
) -> Result<PreparedRuntime> {
    let options = LoadOptions::from_process(manifest_path, overrides)?;
    let cwd = options.cwd.clone();
    let mut config = load_or_adhoc(&options)?;

    if !extra_toolchains.is_empty() {
        apply_adhoc_toolchains(extra_toolchains, &mut config.toolchains)?;
    }

    prepare_runtime_for_config(config, cwd, opts)
}

/// Provisions runner, prefix, mounts, symlinks, and configured toolchains for an already-loaded `ResolvedConfig`.
pub fn prepare_runtime_for_config(
    config: ResolvedConfig,
    cwd: PathBuf,
    opts: RuntimeOptions,
) -> Result<PreparedRuntime> {
    let mut lockfile = if opts.locked {
        Some(Lockfile::load_required(&config.lockfile_path)?)
    } else if config.lockfile_path.is_file() {
        Some(Lockfile::load(&config.lockfile_path)?)
    } else {
        None
    };

    let runner_mgr = RunnerManager::from_host(config.steam_root.clone(), opts.quiet)?;
    let runner = runner_mgr.resolve(&config.runner, lockfile.as_ref(), opts.locked)?;

    let symlinks = render_config_symlinks(&config)?;
    let (dll_overrides, registry) = collect_custom_prefix_tweaks(&config);

    let prefix_mgr = PrefixManager::from_host(opts.quiet)?;
    let mut prefix = prefix_mgr.ensure_ready(&ProvisionRequest {
        config: &config,
        runner: &runner,
        symlinks,
        dll_overrides,
        registry,
        reinstall: opts.reinstall,
    })?;

    if !opts.quiet {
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

    if has_any_toolchains(&config) {
        let mut ctx = RecipeContext {
            config: &config,
            runner: &runner,
            prefix: &mut prefix,
            cache_dir: runner_mgr.paths.cache_dir.clone(),
            lockfile: lockfile.as_mut(),
            locked: opts.locked,
            reinstall: opts.reinstall,
            endpoints: RecipeEndpoints::default(),
            verbose: opts.verbose,
            quiet: opts.quiet,
        };
        provision_all(&mut ctx)?;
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
    let runtime = prepare_runtime(
        manifest_path,
        CliOverrides::from(&args.overrides),
        &args.toolchains,
        RuntimeOptions {
            verbose,
            quiet,
            ..RuntimeOptions::default()
        },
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

fn has_any_toolchains(config: &ResolvedConfig) -> bool {
    let tc = &config.toolchains;
    tc.dotnet.is_some()
        || tc.python.is_some()
        || tc.inno.is_some()
        || tc.nsis.is_some()
        || !tc.winetricks.is_empty()
        || !tc.custom.is_empty()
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
