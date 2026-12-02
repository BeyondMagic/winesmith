use std::path::PathBuf;

use crate::cli::{RunnerArgs, RunnerCommand};
use crate::config::default_user_config_path;
use crate::config::schema::UserConfig;
use crate::config::template::expand_tilde;
use crate::error::{Result, WinesmithError};
use crate::runner::RunnerManager;

/// Executes `winesmith runner <list|install|rm|detect>`.
pub fn run(args: &RunnerArgs, quiet: bool) -> Result<()> {
    let steam_root = resolve_host_steam_root();
    let manager = RunnerManager::from_host(steam_root, quiet)?;

    match &args.action {
        RunnerCommand::List { json } => run_list(&manager, *json),
        RunnerCommand::Install { spec } => run_install(&manager, spec, quiet),
        RunnerCommand::Rm { spec } => run_remove(&manager, spec, quiet),
        RunnerCommand::Detect { json } => run_detect(&manager, *json),
    }
}

fn run_list(manager: &RunnerManager, json: bool) -> Result<()> {
    let installed = manager.list_installed()?;
    if json {
        let out = serde_json::to_string_pretty(&installed).map_err(|err| WinesmithError::Io {
            action: "serializing runner list JSON".to_string(),
            path: manager.paths.runners_dir.clone(),
            source: std::io::Error::other(err.to_string()),
        })?;
        println!("{out}");
        return Ok(());
    }

    if installed.is_empty() {
        println!(
            "No portable runners installed in {}.",
            manager.paths.runners_dir.display()
        );
        return Ok(());
    }

    for item in &installed {
        println!("{:<36} {:<10} {}", item.id, item.kind, item.path.display());
    }
    Ok(())
}

fn run_install(manager: &RunnerManager, spec: &str, quiet: bool) -> Result<()> {
    let installed = manager.install_spec(spec, None, false)?;
    if !quiet {
        println!(
            "Installed runner `{}` ({}) at {}",
            installed.id,
            installed.kind,
            installed.root_dir.display()
        );
        if let Some(sha) = &installed.sha256 {
            println!("SHA-256: {sha}");
        }
    }
    Ok(())
}

fn run_remove(manager: &RunnerManager, spec: &str, quiet: bool) -> Result<()> {
    let removed = manager.remove(spec)?;
    if !quiet {
        println!("Removed runner directory {}", removed.display());
    }
    Ok(())
}

fn run_detect(manager: &RunnerManager, json: bool) -> Result<()> {
    let detected = manager.detect_local();
    if json {
        let out = serde_json::to_string_pretty(&detected).map_err(|err| WinesmithError::Io {
            action: "serializing detected runners JSON".to_string(),
            path: PathBuf::from("<stdout>"),
            source: std::io::Error::other(err.to_string()),
        })?;
        println!("{out}");
        return Ok(());
    }

    match &detected.system_wine {
        Some(wine) => println!(
            "System Wine: {} ({})",
            wine.version,
            wine.root_dir.display()
        ),
        None => println!("System Wine: not found in PATH"),
    }

    if detected.local_protons.is_empty() {
        println!("Local Proton: none detected");
    } else {
        println!(
            "Local Proton installations ({}):",
            detected.local_protons.len()
        );
        for p in &detected.local_protons {
            println!("  - {:<32} [{}] {}", p.name, p.kind, p.root_dir.display());
        }
    }

    Ok(())
}

fn resolve_host_steam_root() -> Option<PathBuf> {
    if let Ok(env_val) = std::env::var("WINESMITH_STEAM_ROOT")
        && !env_val.trim().is_empty()
    {
        return Some(expand_tilde(env_val.trim()));
    }

    let user_cfg_path = default_user_config_path()?;
    let raw = std::fs::read_to_string(user_cfg_path).ok()?;
    let cfg: UserConfig = toml::from_str(&raw).ok()?;
    cfg.steam_root.map(|p| expand_tilde(&p.to_string_lossy()))
}
