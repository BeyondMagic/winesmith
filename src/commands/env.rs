use std::path::PathBuf;

use crate::cli::{EnvArgs, EnvCommand};
use crate::config::{CliOverrides, LoadOptions, load};
use crate::error::{Result, WinesmithError};
use crate::prefix::{PrefixManager, expected_runner_id};

/// Executes `winesmith env <list|inspect|path|rm|prune>`.
pub fn run(manifest_path: Option<PathBuf>, args: &EnvArgs, quiet: bool) -> Result<()> {
    let manager = PrefixManager::from_host(quiet)?;

    match &args.action {
        EnvCommand::List { json } => run_list(&manager, *json),
        EnvCommand::Inspect { name, json } => run_inspect(&manager, name, *json),
        EnvCommand::Path { name } => run_path(&manager, manifest_path, name.as_deref()),
        EnvCommand::Rm { name } => run_remove(&manager, name, quiet),
        EnvCommand::Prune { dry_run } => run_prune(&manager, *dry_run, quiet),
    }
}

fn run_list(manager: &PrefixManager, json: bool) -> Result<()> {
    let items = manager.list()?;
    if json {
        let out = serde_json::to_string_pretty(&items).map_err(|err| WinesmithError::Io {
            action: "serializing prefix list JSON".to_string(),
            path: manager.paths.prefixes_dir.clone(),
            source: std::io::Error::other(err.to_string()),
        })?;
        println!("{out}");
        return Ok(());
    }

    if items.is_empty() {
        println!(
            "No managed prefixes found in {}.",
            manager.paths.prefixes_dir.display()
        );
        return Ok(());
    }

    for item in &items {
        let win = item
            .windows
            .map_or_else(|| "?".to_string(), |w| w.to_string());
        let arch = item.arch.map_or_else(|| "?".to_string(), |a| a.to_string());
        let status = if item.healthy { "ok" } else { "incomplete" };
        println!(
            "{:<32} {:<6} {:<6} {:<10} {}",
            item.name,
            win,
            arch,
            status,
            item.path.display()
        );
    }
    Ok(())
}

fn run_inspect(manager: &PrefixManager, name: &str, json: bool) -> Result<()> {
    let info = manager.inspect(name)?;
    if json {
        let out = serde_json::to_string_pretty(&info).map_err(|err| WinesmithError::Io {
            action: "serializing prefix inspect JSON".to_string(),
            path: info.path.clone(),
            source: std::io::Error::other(err.to_string()),
        })?;
        println!("{out}");
        return Ok(());
    }

    println!("Prefix:    {}", info.name);
    println!("Path:      {}", info.path.display());
    println!(
        "Health:    {}",
        if info.healthy {
            "healthy"
        } else {
            "incomplete"
        }
    );
    if let Some(reg_ver) = &info.registered_windows_version {
        println!("Registry:  {reg_ver}");
    }
    if let Some(st) = &info.state {
        println!("Mode:      {}", st.mode);
        println!("Runner:    {} ({})", st.runner_id, st.runner_kind);
        println!("Windows:   {} ({})", st.windows_version, st.windows_arch);
        if let Some(proj) = &st.project_root {
            println!("Project:   {}", proj.display());
        }
        if !st.mounts.is_empty() {
            let mounts: Vec<String> = st
                .mounts
                .iter()
                .map(|(d, p)| format!("{}:={}", d.to_ascii_uppercase(), p.display()))
                .collect();
            println!("Mounts:    {}", mounts.join(", "));
        }
        if !st.recipes.is_empty() {
            let names: Vec<String> = st.recipes.keys().cloned().collect();
            println!("Recipes:   {}", names.join(", "));
        }
    }
    Ok(())
}

fn run_path(
    manager: &PrefixManager,
    manifest_path: Option<PathBuf>,
    name: Option<&str>,
) -> Result<()> {
    if let Some(prefix_name) = name {
        let info = manager.inspect(prefix_name)?;
        println!("{}", info.path.display());
        return Ok(());
    }

    let options = LoadOptions::from_process(manifest_path, CliOverrides::default())?;
    let resolved = load(&options)?;
    let runner_id = expected_runner_id(
        resolved.runner.kind,
        resolved.runner.version.as_deref(),
        resolved.runner.path.as_deref(),
    );
    let loc = manager.resolve_location(&resolved, &runner_id);
    println!("{}", loc.dir.display());
    Ok(())
}

fn run_remove(manager: &PrefixManager, name: &str, quiet: bool) -> Result<()> {
    let removed = manager.remove(name)?;
    if !quiet {
        println!("Removed prefix directory {}", removed.display());
    }
    Ok(())
}

fn run_prune(manager: &PrefixManager, dry_run: bool, quiet: bool) -> Result<()> {
    let candidates = manager.prune(dry_run)?;
    if quiet {
        return Ok(());
    }
    if candidates.is_empty() {
        println!("No prunable prefixes found.");
        return Ok(());
    }
    for cand in &candidates {
        let verb = if cand.removed {
            "Removed"
        } else {
            "Would remove"
        };
        println!("{verb} `{}` ({})", cand.name, cand.reason);
    }
    Ok(())
}
