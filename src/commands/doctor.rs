use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::cli::DoctorArgs;
use crate::commands::exec::{collect_custom_prefix_tweaks, render_config_symlinks};
use crate::config::lockfile::Lockfile;
use crate::config::schema::{DisplayMode, ResolvedConfig, RunnerKind};
use crate::config::{CliOverrides, LoadOptions, load};
use crate::easter::{InteractiveSurface, maybe_emit_interactive};
use crate::error::{Result, WinesmithError};
use crate::prefix::init::read_registered_windows_version;
use crate::prefix::state::{DesiredPrefixSpec, PrefixState};
use crate::prefix::{PrefixManager, expected_runner_id};
use crate::recipe::check_os_compatibility;
use crate::runner::{RunnerManager, is_executable_file};

/// Severity status of an individual doctor check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

/// Availability record for a host utility checked by `winesmith doctor`.
#[derive(Debug, Clone, Serialize)]
pub struct HostToolStatus {
    pub name: String,
    pub found: bool,
    pub path: Option<PathBuf>,
    pub required: bool,
    pub status: CheckStatus,
}

/// Individual diagnostic item in a `DoctorReport`.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorCheck {
    pub id: String,
    pub category: String,
    pub status: CheckStatus,
    pub message: String,
    pub hint: Option<String>,
}

/// Full structured payload emitted by `winesmith doctor --json`.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub ok: bool,
    pub manifest_path: Option<PathBuf>,
    pub target: Option<String>,
    pub host_tools: Vec<HostToolStatus>,
    pub checks: Vec<DoctorCheck>,
}

/// Executes `winesmith doctor [--target <name>] [--json]`.
pub fn run(manifest_path: Option<&Path>, args: &DoctorArgs, quiet: bool) -> Result<()> {
    let report = collect_report(manifest_path, args.target.as_deref())?;

    if args.json {
        let json = serde_json::to_string_pretty(&report).map_err(|err| WinesmithError::Io {
            action: "serializing doctor JSON".to_string(),
            path: PathBuf::from("<stdout>"),
            source: std::io::Error::other(err.to_string()),
        })?;
        println!("{json}");
    } else if !quiet {
        print_human_report(&report);
        maybe_emit_interactive(InteractiveSurface::Doctor, quiet);
    }

    if report.ok {
        Ok(())
    } else {
        Err(WinesmithError::ChildExit { code: 1 })
    }
}

/// Collects all host, runner, manifest, prefix, symlink, toolchain, and lockfile diagnostics.
pub fn collect_report(manifest_path: Option<&Path>, target: Option<&str>) -> Result<DoctorReport> {
    let mut checks = Vec::new();

    let cli = CliOverrides {
        target: target.map(ToOwned::to_owned),
        ..CliOverrides::default()
    };
    let load_opts = LoadOptions::from_process(manifest_path.map(Path::to_path_buf), cli)?;

    let loaded_config = match load(&load_opts) {
        Ok(cfg) => {
            checks.push(DoctorCheck {
                id: "manifest.load".to_string(),
                category: "manifest".to_string(),
                status: CheckStatus::Ok,
                message: format!(
                    "Loaded manifest `{}` (project `{}`)",
                    cfg.manifest_path.display(),
                    cfg.project_name
                ),
                hint: None,
            });
            Some(cfg)
        }
        Err(WinesmithError::ManifestNotFound { .. })
            if manifest_path.is_none() && target.is_none() =>
        {
            checks.push(DoctorCheck {
                id: "manifest.load".to_string(),
                category: "manifest".to_string(),
                status: CheckStatus::Ok,
                message: "No winesmith.toml in current directory (auditing host environment only)"
                    .to_string(),
                hint: Some(
                    "Run `winesmith init` inside a project to create a manifest.".to_string(),
                ),
            });
            None
        }
        Err(err) => {
            checks.push(DoctorCheck {
                id: "manifest.load".to_string(),
                category: "manifest".to_string(),
                status: CheckStatus::Fail,
                message: err.to_string(),
                hint: Some(
                    "Fix the manifest or target specification and re-run `winesmith doctor`."
                        .to_string(),
                ),
            });
            None
        }
    };

    let host_tools = audit_host_tools(loaded_config.as_ref(), &mut checks);
    let steam_root = loaded_config.as_ref().and_then(|c| c.steam_root.clone());
    let resolved_runner_id = audit_runners(loaded_config.as_ref(), steam_root, &mut checks)?;

    if let Some(cfg) = &loaded_config {
        audit_lockfile(cfg, &mut checks);
        audit_os_compat(cfg, &mut checks);
        audit_prefix(cfg, resolved_runner_id.as_deref(), &mut checks)?;
    }

    let ok = !checks.iter().any(|c| c.status == CheckStatus::Fail);
    Ok(DoctorReport {
        ok,
        manifest_path: loaded_config.as_ref().map(|c| c.manifest_path.clone()),
        target: loaded_config.as_ref().and_then(|c| c.target.clone()),
        host_tools,
        checks,
    })
}

fn audit_host_tools(
    config: Option<&ResolvedConfig>,
    checks: &mut Vec<DoctorCheck>,
) -> Vec<HostToolStatus> {
    let needs_xvfb = config.is_some_and(|c| {
        c.windows.display == DisplayMode::Xvfb
            || c.tasks
                .values()
                .any(|t| t.display == Some(DisplayMode::Xvfb))
    });
    let needs_winetricks = config.is_some_and(|c| {
        !c.toolchains.winetricks.is_empty()
            || c.toolchains
                .custom
                .values()
                .any(|custom| !custom.winetricks.is_empty())
    });

    let specs = [
        (
            "xvfb-run",
            needs_xvfb,
            "Install `xorg-server-xvfb` or `xvfb` to enable `display = \"xvfb\"`.",
        ),
        (
            "winetricks",
            needs_winetricks,
            "Install `winetricks` from your package manager if your manifest declares winetricks verbs.",
        ),
        (
            "nu",
            false,
            "Install Nushell 0.117+ to use `winesmith completions install nu`.",
        ),
    ];

    let mut tools = Vec::new();
    for (name, required, install_hint) in specs {
        let path = find_in_path(name);
        let found = path.is_some();
        let status = if found {
            CheckStatus::Ok
        } else if required {
            CheckStatus::Fail
        } else {
            CheckStatus::Warn
        };

        let message = match &path {
            Some(p) => format!("Found host tool `{name}` at {}", p.display()),
            None if required => format!("Required host tool `{name}` not found in PATH"),
            None => format!("Optional host tool `{name}` not found in PATH"),
        };

        checks.push(DoctorCheck {
            id: format!("host.{name}"),
            category: "host".to_string(),
            status,
            message,
            hint: (!found).then(|| install_hint.to_string()),
        });
        tools.push(HostToolStatus {
            name: name.to_string(),
            found,
            path,
            required,
            status,
        });
    }
    tools
}

fn audit_runners(
    config: Option<&ResolvedConfig>,
    steam_root: Option<PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<Option<String>> {
    let mgr = RunnerManager::from_host(steam_root, true)?;
    let installed = mgr.list_installed()?;
    let detected = mgr.detect_local();

    checks.push(DoctorCheck {
        id: "runner.inventory".to_string(),
        category: "runner".to_string(),
        status: CheckStatus::Ok,
        message: format!(
            "Portable runners installed: {}; system Wine: {}; Steam/GE Proton detected: {}",
            installed.len(),
            detected
                .system_wine
                .as_ref()
                .map_or("none", |w| w.version.as_str()),
            detected.local_protons.len()
        ),
        hint: None,
    });

    let Some(cfg) = config else {
        return Ok(None);
    };

    let runner_id = expected_runner_id(
        cfg.runner.kind,
        cfg.runner.version.as_deref(),
        cfg.runner.path.as_deref(),
    );

    match cfg.runner.kind {
        RunnerKind::Kron4ek | RunnerKind::GeProton => {
            let cached = installed.iter().any(|r| r.id == runner_id);
            checks.push(DoctorCheck {
                id: "runner.configured".to_string(),
                category: "runner".to_string(),
                status: if cached {
                    CheckStatus::Ok
                } else {
                    CheckStatus::Warn
                },
                message: if cached {
                    format!("Configured portable runner `{runner_id}` is cached locally")
                } else {
                    format!("Configured portable runner `{runner_id}` is not downloaded yet")
                },
                hint: (!cached).then(|| {
                    "Run `winesmith setup` to download and verify the configured runner."
                        .to_string()
                }),
            });
            Ok(Some(runner_id))
        }
        RunnerKind::System | RunnerKind::Proton => match mgr.resolve(&cfg.runner, None, false) {
            Ok(resolved) => {
                let id = resolved.id.clone();
                checks.push(DoctorCheck {
                    id: "runner.configured".to_string(),
                    category: "runner".to_string(),
                    status: CheckStatus::Ok,
                    message: format!(
                        "Resolved configured runner `{id}` at {}",
                        resolved.root_dir.display()
                    ),
                    hint: None,
                });
                Ok(Some(id))
            }
            Err(err) => {
                checks.push(DoctorCheck {
                    id: "runner.configured".to_string(),
                    category: "runner".to_string(),
                    status: CheckStatus::Fail,
                    message: format!("Configured runner unavailable: {err}"),
                    hint: Some("Check `[runner]` path/version or install the runner.".to_string()),
                });
                Ok(Some(runner_id))
            }
        },
    }
}

fn audit_lockfile(config: &ResolvedConfig, checks: &mut Vec<DoctorCheck>) {
    if !config.lockfile_path.is_file() {
        checks.push(DoctorCheck {
            id: "lockfile.status".to_string(),
            category: "lockfile".to_string(),
            status: CheckStatus::Warn,
            message: format!("No lockfile found at `{}`", config.lockfile_path.display()),
            hint: Some(
                "Run `winesmith setup` to generate `winesmith.lock` for reproducible builds."
                    .to_string(),
            ),
        });
        return;
    }

    match Lockfile::load(&config.lockfile_path) {
        Ok(lock) => {
            checks.push(DoctorCheck {
                id: "lockfile.status".to_string(),
                category: "lockfile".to_string(),
                status: CheckStatus::Ok,
                message: format!(
                    "Loaded `{}` (runner pinned: {}, artifacts: {})",
                    config.lockfile_path.display(),
                    lock.runner.is_some(),
                    lock.artifacts.len()
                ),
                hint: None,
            });
        }
        Err(err) => {
            checks.push(DoctorCheck {
                id: "lockfile.status".to_string(),
                category: "lockfile".to_string(),
                status: CheckStatus::Fail,
                message: format!("Lockfile error: {err}"),
                hint: Some("Regenerate `winesmith.lock` with `winesmith setup`.".to_string()),
            });
        }
    }
}

fn audit_os_compat(config: &ResolvedConfig, checks: &mut Vec<DoctorCheck>) {
    for warn in check_os_compatibility(config.windows.version, &config.toolchains) {
        checks.push(DoctorCheck {
            id: format!("compat.{}", warn.recipe),
            category: "toolchains".to_string(),
            status: CheckStatus::Warn,
            message: warn.message,
            hint: None,
        });
    }
}

fn audit_prefix(
    config: &ResolvedConfig,
    resolved_runner_id: Option<&str>,
    checks: &mut Vec<DoctorCheck>,
) -> Result<()> {
    let prefix_mgr = PrefixManager::from_host(true)?;
    let runner_id = resolved_runner_id.map_or_else(
        || {
            expected_runner_id(
                config.runner.kind,
                config.runner.version.as_deref(),
                config.runner.path.as_deref(),
            )
        },
        ToOwned::to_owned,
    );
    let loc = prefix_mgr.resolve_location(config, &runner_id);
    let symlinks = render_config_symlinks(config)?;

    if !loc.dir.exists() {
        checks.push(DoctorCheck {
            id: "prefix.exists".to_string(),
            category: "prefix".to_string(),
            status: CheckStatus::Warn,
            message: format!(
                "Target prefix `{}` is not initialized yet ({})",
                loc.name,
                loc.dir.display()
            ),
            hint: Some("Run `winesmith setup` to initialize the prefix.".to_string()),
        });
        audit_host_paths_for_mounts_and_symlinks(config, &symlinks, checks);
        return Ok(());
    }

    let state = match PrefixState::load(&loc.dir) {
        Ok(Some(st)) => st,
        Ok(None) => {
            checks.push(DoctorCheck {
                id: "prefix.state".to_string(),
                category: "prefix".to_string(),
                status: CheckStatus::Fail,
                message: format!(
                    "Prefix directory `{}` exists but is missing `winesmith-state.json`",
                    loc.dir.display()
                ),
                hint: Some(
                    "Run `winesmith setup --reinstall` to rebuild prefix metadata.".to_string(),
                ),
            });
            return Ok(());
        }
        Err(err) => {
            checks.push(DoctorCheck {
                id: "prefix.state".to_string(),
                category: "prefix".to_string(),
                status: CheckStatus::Fail,
                message: err.to_string(),
                hint: Some("Run `winesmith setup --reinstall` to recreate the prefix.".to_string()),
            });
            return Ok(());
        }
    };

    audit_prefix_drift(config, &loc.name, &runner_id, &state, &symlinks, checks);

    if let Some(ver) = read_registered_windows_version(&loc.dir, state.runner_is_proton) {
        checks.push(DoctorCheck {
            id: "prefix.registry".to_string(),
            category: "prefix".to_string(),
            status: CheckStatus::Ok,
            message: format!("Registry Windows version: `{ver}`"),
            hint: None,
        });
    }

    audit_mounts_and_symlinks(config, &loc.dir, &state, &symlinks, checks);
    audit_installed_toolchains(config, &state, checks);
    Ok(())
}

fn audit_prefix_drift(
    config: &ResolvedConfig,
    prefix_name: &str,
    runner_id: &str,
    state: &PrefixState,
    symlinks: &std::collections::BTreeMap<String, PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) {
    let (dll_overrides, registry) = collect_custom_prefix_tweaks(config);
    let desired = DesiredPrefixSpec {
        name: prefix_name.to_string(),
        mode: config.prefix.mode,
        runner_id: runner_id.to_string(),
        runner_kind: config.runner.kind,
        runner_is_proton: matches!(
            config.runner.kind,
            RunnerKind::Proton | RunnerKind::GeProton
        ),
        windows_version: config.windows.version,
        windows_arch: config.windows.arch,
        project_root: (config.prefix.mode == crate::config::schema::PrefixMode::Isolated)
            .then(|| config.project_root.clone()),
        mounts: config.mounts.clone(),
        symlinks: symlinks.clone(),
        dll_overrides,
        registry,
    };

    let drift = state.detect_drift(&desired);
    if let Some(reason) = drift.breaking_reason {
        checks.push(DoctorCheck {
            id: "prefix.drift".to_string(),
            category: "prefix".to_string(),
            status: CheckStatus::Fail,
            message: format!("Breaking drift on prefix `{prefix_name}`: {reason}"),
            hint: Some("Run `winesmith setup --reinstall` to rebuild the prefix.".to_string()),
        });
    } else if !drift.is_clean() {
        checks.push(DoctorCheck {
            id: "prefix.drift".to_string(),
            category: "prefix".to_string(),
            status: CheckStatus::Warn,
            message: format!("Prefix `{prefix_name}` has pending non-breaking updates"),
            hint: Some(
                "Run `winesmith setup` to reconcile mounts, symlinks, or version.".to_string(),
            ),
        });
    } else {
        checks.push(DoctorCheck {
            id: "prefix.drift".to_string(),
            category: "prefix".to_string(),
            status: CheckStatus::Ok,
            message: format!(
                "Prefix `{prefix_name}` matches manifest ({} {})",
                config.windows.version, config.windows.arch
            ),
            hint: None,
        });
    }
}

fn audit_host_paths_for_mounts_and_symlinks(
    config: &ResolvedConfig,
    symlinks: &std::collections::BTreeMap<String, PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) {
    for (drive, host_path) in &config.mounts {
        if !host_path.exists() {
            checks.push(DoctorCheck {
                id: format!("mount.{drive}"),
                category: "mounts".to_string(),
                status: CheckStatus::Fail,
                message: format!(
                    "Mount drive `{}:` target directory `{}` does not exist",
                    drive.to_ascii_uppercase(),
                    host_path.display()
                ),
                hint: Some("Create the missing mount directory or update `[mounts]`.".to_string()),
            });
        }
    }

    for (rel_dest, host_target) in symlinks {
        if !host_target.as_os_str().is_empty() && !host_target.exists() {
            checks.push(DoctorCheck {
                id: format!("symlink.{rel_dest}"),
                category: "symlinks".to_string(),
                status: CheckStatus::Fail,
                message: format!(
                    "Symlink target `{}` for `C:\\{rel_dest}` does not exist",
                    host_target.display()
                ),
                hint: Some(
                    "Verify `[symlinks]` paths or `winesmith.local.toml` variables.".to_string(),
                ),
            });
        }
    }
}

fn audit_mounts_and_symlinks(
    config: &ResolvedConfig,
    prefix_dir: &Path,
    state: &PrefixState,
    symlinks: &std::collections::BTreeMap<String, PathBuf>,
    checks: &mut Vec<DoctorCheck>,
) {
    for (drive, host_path) in &config.mounts {
        if !host_path.exists() {
            checks.push(DoctorCheck {
                id: format!("mount.{drive}"),
                category: "mounts".to_string(),
                status: CheckStatus::Fail,
                message: format!(
                    "Mount drive `{}:` target directory `{}` does not exist",
                    drive.to_ascii_uppercase(),
                    host_path.display()
                ),
                hint: Some("Create the missing mount directory or update `[mounts]`.".to_string()),
            });
        }
    }

    let drive_c = if state.runner_is_proton {
        prefix_dir.join("pfx").join("drive_c")
    } else {
        prefix_dir.join("drive_c")
    };

    for (rel_dest, host_target) in symlinks {
        if host_target.as_os_str().is_empty() {
            continue;
        }
        let link_path = drive_c.join(rel_dest.replace('\\', "/"));
        if !host_target.exists() {
            checks.push(DoctorCheck {
                id: format!("symlink.{rel_dest}"),
                category: "symlinks".to_string(),
                status: CheckStatus::Fail,
                message: format!(
                    "Symlink target `{}` for `C:\\{rel_dest}` does not exist",
                    host_target.display()
                ),
                hint: Some(
                    "Verify `[symlinks]` paths or `winesmith.local.toml` variables.".to_string(),
                ),
            });
        } else if !link_path.exists() {
            checks.push(DoctorCheck {
                id: format!("symlink.{rel_dest}"),
                category: "symlinks".to_string(),
                status: CheckStatus::Warn,
                message: format!("Symlink `C:\\{rel_dest}` is not created yet"),
                hint: Some("Run `winesmith setup` to synchronize symlinks.".to_string()),
            });
        }
    }
}

fn audit_installed_toolchains(
    config: &ResolvedConfig,
    state: &PrefixState,
    checks: &mut Vec<DoctorCheck>,
) {
    let mut expected = Vec::new();
    if let Some(d) = &config.toolchains.dotnet {
        expected.push(("dotnet".to_string(), d.version.clone()));
    }
    if let Some(p) = &config.toolchains.python {
        expected.push(("python".to_string(), p.version.clone()));
    }
    if let Some(i) = &config.toolchains.inno {
        expected.push(("inno".to_string(), i.version.clone()));
    }
    if let Some(n) = &config.toolchains.nsis {
        expected.push(("nsis".to_string(), n.version.clone()));
    }
    for name in config.toolchains.custom.keys() {
        expected.push((format!("custom.{name}"), String::new()));
    }

    for (key, ver) in expected {
        match state.recipes.get(&key) {
            Some(installed) if ver.is_empty() || installed.version == ver => {
                checks.push(DoctorCheck {
                    id: format!("toolchain.{key}"),
                    category: "toolchains".to_string(),
                    status: CheckStatus::Ok,
                    message: format!("Toolchain `{key}` ({}) is installed", installed.version),
                    hint: None,
                });
            }
            Some(installed) => {
                checks.push(DoctorCheck {
                    id: format!("toolchain.{key}"),
                    category: "toolchains".to_string(),
                    status: CheckStatus::Warn,
                    message: format!(
                        "Toolchain `{key}` version mismatch (installed `{}`, manifest `{ver}`)",
                        installed.version
                    ),
                    hint: Some("Run `winesmith setup` to update the toolchain.".to_string()),
                });
            }
            None => {
                checks.push(DoctorCheck {
                    id: format!("toolchain.{key}"),
                    category: "toolchains".to_string(),
                    status: CheckStatus::Warn,
                    message: format!("Toolchain `{key}` is declared but not yet installed"),
                    hint: Some(
                        "Run `winesmith setup` to provision configured toolchains.".to_string(),
                    ),
                });
            }
        }
    }
}

fn print_human_report(report: &DoctorReport) {
    for check in &report.checks {
        let badge = match check.status {
            CheckStatus::Ok => "[OK]  ",
            CheckStatus::Warn => "[WARN]",
            CheckStatus::Fail => "[FAIL]",
        };
        println!("{badge} {:<12} {}", check.category, check.message);
        if let Some(hint) = &check.hint {
            println!("       hint: {hint}");
        }
    }

    if report.ok {
        println!("\nDoctor summary: all critical checks passed.");
    } else {
        println!("\nDoctor summary: one or more critical checks failed.");
    }
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH")?;
    std::env::split_paths(&path_env)
        .map(|dir| dir.join(binary))
        .find(|cand| is_executable_file(cand))
}
