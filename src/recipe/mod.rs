pub mod dotnet;
pub mod generic;
pub mod packagers;
pub mod python;

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::config::lockfile::{LockedArtifact, Lockfile, compute_sha256_bytes};
use crate::config::schema::{
    DotnetToolchain, InnoToolchain, NsisToolchain, PythonToolchain, ResolvedConfig, TaskStep,
    ToolchainsSection, WindowsArch, WindowsVersion,
};
use crate::config::template::TemplateEngine;
use crate::error::{Result, WinesmithError};
use crate::exec::{ExecOptions, WineCommandBody, run_in_wine_unlocked};
use crate::prefix::{PrefixLock, PreparedPrefix};
use crate::runner::ResolvedRunnerBinary;
use crate::runner::download::{CachedDownload, DownloadClient, DownloadRequest};

/// Configurable upstream base URLs for built-in toolchain recipes (overridable in tests).
#[derive(Debug, Clone)]
pub struct RecipeEndpoints {
    pub dotnet_base_url: String,
    pub python_nuget_base_url: String,
    pub inno_base_url: String,
    pub nsis_base_url: String,
}

impl Default for RecipeEndpoints {
    fn default() -> Self {
        Self {
            dotnet_base_url: dotnet::DOTNET_BASE_URL.to_string(),
            python_nuget_base_url: python::PYTHON_NUGET_BASE_URL.to_string(),
            inno_base_url: packagers::INNO_BASE_URL.to_string(),
            nsis_base_url: packagers::NSIS_BASE_URL.to_string(),
        }
    }
}

/// Warning emitted when a configured toolchain version is known to require a newer Windows OS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompatibilityWarning {
    pub recipe: String,
    pub version: String,
    pub windows: WindowsVersion,
    pub message: String,
}

/// Summary returned after `provision_all` finishes.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ProvisionSummary {
    pub installed: Vec<String>,
    pub skipped: Vec<String>,
    pub warnings: Vec<CompatibilityWarning>,
    pub lockfile_changed: bool,
}

/// Mutable execution context shared across all toolchain recipes during a provisioning pass.
pub struct RecipeContext<'a> {
    pub config: &'a ResolvedConfig,
    pub runner: &'a ResolvedRunnerBinary,
    pub prefix: &'a mut PreparedPrefix,
    pub cache_dir: PathBuf,
    pub lockfile: Option<&'a mut Lockfile>,
    pub locked: bool,
    pub reinstall: bool,
    pub endpoints: RecipeEndpoints,
    pub verbose: bool,
    pub quiet: bool,
}

/// Audits configured toolchains against `windows` and reports known Windows-version mismatches.
pub fn check_os_compatibility(
    windows: WindowsVersion,
    toolchains: &ToolchainsSection,
) -> Vec<CompatibilityWarning> {
    let mut warnings = Vec::new();
    if windows != WindowsVersion::Win7 {
        return warnings;
    }

    if let Some(d) = &toolchains.dotnet
        && let Some((major, _)) = parse_major_minor(&d.version)
        && major >= 7
    {
        warnings.push(CompatibilityWarning {
            recipe: "dotnet".to_string(),
            version: d.version.clone(),
            windows,
            message: format!(
                ".NET SDK {} targets Windows 10+ APIs and may fail under `win7` (last Windows 7 release is .NET 6).",
                d.version
            ),
        });
    }

    if let Some(p) = &toolchains.python
        && let Some((major, minor)) = parse_major_minor(&p.version)
        && (major > 3 || (major == 3 && minor >= 9))
    {
        warnings.push(CompatibilityWarning {
            recipe: "python".to_string(),
            version: p.version.clone(),
            windows,
            message: format!(
                "Python {} dropped Windows 7 support (last Windows 7 release is Python 3.8.10).",
                p.version
            ),
        });
    }

    if let Some(i) = &toolchains.inno
        && let Some((major, _)) = parse_major_minor(&i.version)
        && major >= 7
    {
        warnings.push(CompatibilityWarning {
            recipe: "inno".to_string(),
            version: i.version.clone(),
            windows,
            message: format!(
                "Inno Setup {} requires Windows 10+; use Inno Setup 6.x when targeting `win7`.",
                i.version
            ),
        });
    }

    warnings
}

/// Parses ad-hoc `--toolchain <recipe>@<version>` CLI arguments into `ToolchainsSection`.
pub fn apply_adhoc_toolchains(specs: &[String], toolchains: &mut ToolchainsSection) -> Result<()> {
    for raw in specs {
        let Some((name, ver)) = raw.split_once('@') else {
            return Err(WinesmithError::InvalidCliArg {
                arg: raw.clone(),
                reason: "expected `<recipe>@<version>` format".to_string(),
                help: Some(
                    "Examples: `dotnet@10.0.403`, `python@3.12.7`, `inno@6.7.4`, `nsis@3.10`."
                        .to_string(),
                ),
            });
        };
        let recipe = name.trim().to_ascii_lowercase();
        let version = ver.trim();
        if version.is_empty() {
            return Err(WinesmithError::InvalidCliArg {
                arg: raw.clone(),
                reason: "toolchain version cannot be empty".to_string(),
                help: None,
            });
        }

        match recipe.as_str() {
            "dotnet" => {
                toolchains.dotnet = Some(DotnetToolchain {
                    version: version.to_string(),
                    shared_nuget_cache: true,
                    tools: Vec::new(),
                    templates: Vec::new(),
                    sha256: None,
                    post_install: Vec::new(),
                });
            }
            "python" => {
                toolchains.python = Some(PythonToolchain {
                    version: version.to_string(),
                    shared_pip_cache: true,
                    packages: Vec::new(),
                    sha256: None,
                    post_install: Vec::new(),
                });
            }
            "inno" => {
                toolchains.inno = Some(InnoToolchain {
                    version: version.to_string(),
                    sha256: None,
                    post_install: Vec::new(),
                });
            }
            "nsis" => {
                toolchains.nsis = Some(NsisToolchain {
                    version: version.to_string(),
                    sha256: None,
                    post_install: Vec::new(),
                });
            }
            other => {
                return Err(WinesmithError::InvalidCliArg {
                    arg: raw.clone(),
                    reason: format!("unknown built-in toolchain recipe `{other}`"),
                    help: Some(
                        "Built-in recipes: `dotnet`, `python`, `inno`, `nsis`. Custom recipes are declared under `[toolchains.custom.*]` in `winesmith.toml`."
                            .to_string(),
                    ),
                });
            }
        }
    }
    Ok(())
}

/// Provisions all configured toolchains, winetricks verbs, and custom recipes idempotently
/// under an exclusive prefix lock.
pub fn provision_all(ctx: &mut RecipeContext<'_>) -> Result<ProvisionSummary> {
    let mut summary = ProvisionSummary {
        warnings: check_os_compatibility(ctx.config.windows.version, &ctx.config.toolchains),
        ..ProvisionSummary::default()
    };

    if !ctx.quiet {
        for warn in &summary.warnings {
            eprintln!("warning [{}]: {}", warn.recipe, warn.message);
        }
    }

    let _exclusive = PrefixLock::acquire_exclusive(&ctx.prefix.location.dir, ctx.quiet)?;

    // Global winetricks verbs
    if !ctx.config.toolchains.winetricks.is_empty() {
        generic::run_winetricks_verbs(ctx, "toolchains", &ctx.config.toolchains.winetricks)?;
    }

    if let Some(spec) = &ctx.config.toolchains.dotnet {
        let changed = dotnet::provision(ctx, spec, &mut summary.lockfile_changed)?;
        record_outcome(&mut summary, "dotnet", changed);
    }

    if let Some(spec) = &ctx.config.toolchains.python {
        let changed = python::provision(ctx, spec, &mut summary.lockfile_changed)?;
        record_outcome(&mut summary, "python", changed);
    }

    if let Some(spec) = &ctx.config.toolchains.inno {
        let changed = packagers::provision_inno(ctx, spec, &mut summary.lockfile_changed)?;
        record_outcome(&mut summary, "inno", changed);
    }

    if let Some(spec) = &ctx.config.toolchains.nsis {
        let changed = packagers::provision_nsis(ctx, spec, &mut summary.lockfile_changed)?;
        record_outcome(&mut summary, "nsis", changed);
    }

    for (name, spec) in &ctx.config.toolchains.custom {
        let changed = generic::provision_custom(ctx, name, spec, &mut summary.lockfile_changed)?;
        record_outcome(&mut summary, &format!("custom.{name}"), changed);
    }

    Ok(summary)
}

fn record_outcome(summary: &mut ProvisionSummary, label: &str, installed_now: bool) {
    if installed_now {
        summary.installed.push(label.to_string());
    } else {
        summary.skipped.push(label.to_string());
    }
}

/// Request parameters for fetching and lockfile-verifying a recipe artifact.
pub(crate) struct ArtifactRequest<'a> {
    pub recipe_key: &'a str,
    pub version: &'a str,
    pub arch: WindowsArch,
    pub default_url: &'a str,
    pub cache_filename: &'a str,
    pub inline_sha256: Option<&'a str>,
}

/// Checks whether a recipe is already satisfied in the prefix while enforcing `--locked` lockfile
/// presence/consistency and keeping `winesmith.lock` up to date on unlocked runs.
pub(crate) fn check_recipe_up_to_date(
    ctx: &mut RecipeContext<'_>,
    req: &ArtifactRequest<'_>,
    sentinel_present: bool,
    match_url: Option<&str>,
    lockfile_changed: &mut bool,
) -> Result<bool> {
    let locked_entry = resolve_locked_artifact(ctx, req)?;
    let expected_sha = locked_entry
        .as_ref()
        .map(|l| l.sha256.as_str())
        .or(req.inline_sha256);

    if ctx.reinstall || !sentinel_present {
        return Ok(false);
    }

    let Some(installed) = ctx.prefix.state.recipes.get(req.recipe_key) else {
        return Ok(false);
    };

    let version_matches = match match_url {
        Some(url) => installed.url.as_deref() == Some(url),
        None => installed.version == req.version,
    };
    let sha_matches = expected_sha.is_none_or(|exp| {
        installed
            .sha256
            .as_deref()
            .is_some_and(|cur| cur.eq_ignore_ascii_case(exp.trim()))
    });

    if !(version_matches && sha_matches) {
        return Ok(false);
    }

    // Ensure `winesmith.lock` records the already-installed artifact when unlocked
    if !ctx.locked
        && let Some(lock) = ctx.lockfile.as_deref_mut()
        && let (Some(url), Some(sha256)) = (installed.url.clone(), installed.sha256.clone())
    {
        let art = LockedArtifact {
            recipe: req.recipe_key.to_string(),
            version: req.version.to_string(),
            arch: req.arch,
            url,
            sha256,
        };
        let already_matches = lock
            .require_artifact(req.recipe_key, req.version, req.arch)
            .is_ok_and(|existing| existing == &art);
        if !already_matches {
            lock.upsert_artifact(art)?;
            *lockfile_changed = true;
        }
    }

    Ok(true)
}

fn resolve_locked_artifact(
    ctx: &RecipeContext<'_>,
    req: &ArtifactRequest<'_>,
) -> Result<Option<LockedArtifact>> {
    let locked_entry = if ctx.locked {
        let lock = ctx
            .lockfile
            .as_deref()
            .ok_or_else(|| WinesmithError::LockfileMissing {
                path: ctx.config.lockfile_path.clone(),
            })?;
        Some(
            lock.require_artifact(req.recipe_key, req.version, req.arch)?
                .clone(),
        )
    } else {
        ctx.lockfile
            .as_deref()
            .and_then(|l| {
                l.require_artifact(req.recipe_key, req.version, req.arch)
                    .ok()
            })
            .cloned()
    };

    if let (Some(le), Some(inline)) = (&locked_entry, req.inline_sha256)
        && !le.sha256.eq_ignore_ascii_case(inline.trim())
    {
        return Err(WinesmithError::LockfileMismatch {
            subject: format!("{}@{} ({})", req.recipe_key, req.version, req.arch),
            reason: format!(
                "manifest inline sha256 `{}` conflicts with winesmith.lock `{}`",
                inline.trim(),
                le.sha256
            ),
        });
    }

    Ok(locked_entry)
}

/// Downloads and SHA-256-verifies a recipe artifact while enforcing `--locked` and updating `winesmith.lock`.
pub(crate) fn download_recipe_artifact(
    ctx: &mut RecipeContext<'_>,
    req: &ArtifactRequest<'_>,
    lockfile_changed: &mut bool,
) -> Result<(String, CachedDownload)> {
    let locked_entry = resolve_locked_artifact(ctx, req)?;

    let url = locked_entry
        .as_ref()
        .map_or_else(|| req.default_url.to_string(), |l| l.url.clone());
    let expected_sha256 = locked_entry
        .as_ref()
        .map(|l| l.sha256.as_str())
        .or(req.inline_sha256);

    let client = DownloadClient::new(ctx.quiet);
    let cached = client.download_cached(
        &ctx.cache_dir,
        &DownloadRequest {
            label: req.cache_filename,
            url: &url,
            cache_filename: req.cache_filename,
            expected_sha256,
            expected_sha512: None,
        },
    )?;

    if !ctx.locked
        && let Some(lock) = ctx.lockfile.as_deref_mut()
    {
        let new_art = LockedArtifact {
            recipe: req.recipe_key.to_string(),
            version: req.version.to_string(),
            arch: req.arch,
            url: url.clone(),
            sha256: cached.sha256.clone(),
        };
        let already_matches = lock
            .require_artifact(req.recipe_key, req.version, req.arch)
            .is_ok_and(|existing| existing == &new_art);
        if !already_matches {
            lock.upsert_artifact(new_art)?;
            *lockfile_changed = true;
        }
    }

    Ok((url, cached))
}

/// Records a completed idempotency marker in `PrefixState` (deduplicated) and persists it to disk.
pub(crate) fn record_completed_hook(ctx: &mut RecipeContext<'_>, sig: String) -> Result<()> {
    if !ctx.prefix.state.completed_hooks.contains(&sig) {
        ctx.prefix.state.completed_hooks.push(sig);
    }
    ctx.prefix.state.save(&ctx.prefix.location.dir)
}

/// Runs a Windows command inside the prefix while the caller already holds the exclusive prefix lock.
pub(crate) fn run_recipe_wine_argv(ctx: &RecipeContext<'_>, argv: Vec<String>) -> Result<()> {
    let opts = ExecOptions {
        config: ctx.config,
        runner: ctx.runner,
        prefix: ctx.prefix,
        cwd: &ctx.config.project_root,
        display: ctx.config.windows.display,
        extra_env: BTreeMap::new(),
        extra_path_entries: Vec::new(),
        translate_paths: false,
        verbose: ctx.verbose,
        quiet: ctx.quiet,
    };
    run_in_wine_unlocked(&opts, &WineCommandBody::Argv(argv))
}

/// Runs a raw Windows batch command string inside the prefix while holding the exclusive lock.
pub(crate) fn run_recipe_wine_raw(ctx: &RecipeContext<'_>, raw_cmd: String) -> Result<()> {
    let opts = ExecOptions {
        config: ctx.config,
        runner: ctx.runner,
        prefix: ctx.prefix,
        cwd: &ctx.config.project_root,
        display: ctx.config.windows.display,
        extra_env: BTreeMap::new(),
        extra_path_entries: Vec::new(),
        translate_paths: false,
        verbose: ctx.verbose,
        quiet: ctx.quiet,
    };
    run_in_wine_unlocked(&opts, &WineCommandBody::RawCommand(raw_cmd))
}

/// Executes declarative `post_install` Wine or Host steps idempotently, tracking completed hooks in `PrefixState`.
/// Returns `true` if at least one hook executed during this call.
pub(crate) fn run_post_install_hooks(
    ctx: &mut RecipeContext<'_>,
    recipe_key: &str,
    hooks: &[TaskStep],
) -> Result<bool> {
    if hooks.is_empty() {
        return Ok(false);
    }

    let mut ran_any = false;
    let engine = TemplateEngine::from_config(ctx.config, Some(&ctx.prefix.drive_c));
    for (idx, step) in hooks.iter().enumerate() {
        let (kind_tag, template_str) = match step {
            TaskStep::Wine { wine } => ("wine", wine.as_str()),
            TaskStep::Host { host } => ("host", host.as_str()),
        };

        let rendered = engine.render(
            &format!("toolchains.{recipe_key}.post_install[{idx}]"),
            template_str,
        )?;
        let hook_sig = format!(
            "{recipe_key}:{kind_tag}:{}",
            &compute_sha256_bytes(rendered.as_bytes())[..16]
        );

        if !ctx.reinstall && ctx.prefix.state.completed_hooks.contains(&hook_sig) {
            continue;
        }

        match step {
            TaskStep::Wine { .. } => {
                run_recipe_wine_raw(ctx, rendered).map_err(|err| WinesmithError::RecipeError {
                    recipe: recipe_key.to_string(),
                    reason: format!("Wine post_install hook #{idx} failed: {err}"),
                    help: None,
                })?;
            }
            TaskStep::Host { .. } => {
                run_host_shell(&ctx.config.project_root, &rendered).map_err(|err| {
                    WinesmithError::RecipeError {
                        recipe: recipe_key.to_string(),
                        reason: format!("host post_install hook #{idx} failed: {err}"),
                        help: None,
                    }
                })?;
            }
        }

        record_completed_hook(ctx, hook_sig)?;
        ran_any = true;
    }

    Ok(ran_any)
}

/// Runs a Linux host shell command via `/bin/sh -eu -c` in `cwd`.
pub fn run_host_shell(cwd: &Path, command: &str) -> Result<()> {
    let status = Command::new("/bin/sh")
        .args(["-eu", "-c", command])
        .current_dir(cwd)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|source| WinesmithError::Io {
            action: "executing host shell command".to_string(),
            path: PathBuf::from("/bin/sh"),
            source,
        })?;

    if status.success() {
        Ok(())
    } else {
        let code = u8::try_from(status.code().unwrap_or(1).clamp(1, 255)).unwrap_or(1);
        Err(WinesmithError::ChildExit { code })
    }
}

/// Maps a Windows `C:\...` path safely onto `<drive_c>/...`, rejecting `..` and non-`C:` paths.
pub fn map_drive_c_path(drive_c: &Path, win_path: &str) -> Result<PathBuf> {
    let norm = win_path.trim().replace('\\', "/");
    let rest = norm
        .strip_prefix("C:/")
        .or_else(|| norm.strip_prefix("c:/"))
        .ok_or_else(|| WinesmithError::RecipeError {
            recipe: "path".to_string(),
            reason: format!("destination `{win_path}` must start with `C:\\`"),
            help: Some("Example: `extract_to = \"C:\\\\tools\\\\my-sdk\"`".to_string()),
        })?;

    let rel = Path::new(rest);
    for comp in rel.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(WinesmithError::RecipeError {
                    recipe: "path".to_string(),
                    reason: format!("destination `{win_path}` contains unsafe path components"),
                    help: None,
                });
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }

    Ok(drive_c.join(rel))
}

fn parse_major_minor(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.trim().split(['.', '-']);
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    Some((major, minor))
}
