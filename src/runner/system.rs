use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::schema::RunnerKind;
use crate::error::{Result, WinesmithError};
use crate::runner::{ResolvedRunnerBinary, RunnerLayout, is_executable_file};

/// Resolves a system Wine installation either from an explicit local path (`wine:/path`)
/// or by scanning `path_env` (`PATH`).
pub fn resolve(
    explicit_path: Option<&Path>,
    path_env: Option<&OsStr>,
) -> Result<ResolvedRunnerBinary> {
    if let Some(target) = explicit_path {
        return resolve_explicit_path(target);
    }

    let search_dirs: Vec<PathBuf> = path_env
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();

    let wine_bin = find_in_dirs(&search_dirs, "wine")
        .or_else(|| find_in_dirs(&search_dirs, "wine64"))
        .ok_or_else(|| WinesmithError::RunnerNotFound {
            spec: "system".to_string(),
            help: "Install Wine on your host or omit `runner = \"system\"` to use the default portable Kron4ek Wine runner.".to_string(),
        })?;

    let bin_dir = wine_bin
        .parent()
        .map_or_else(|| PathBuf::from("/usr/bin"), Path::to_path_buf);

    let wineserver_bin =
        sibling_or_search(&bin_dir, &search_dirs, "wineserver").ok_or_else(|| {
            WinesmithError::RunnerNotFound {
                spec: "system".to_string(),
                help: format!(
                    "Found `{}` but could not locate `wineserver` alongside it or in PATH.",
                    wine_bin.display()
                ),
            }
        })?;

    let winecfg_bin = sibling_or_search(&bin_dir, &search_dirs, "winecfg");
    let version = probe_wine_version(&wine_bin).unwrap_or_else(|| "system".to_string());
    let root_dir = bin_dir
        .parent()
        .map_or_else(|| bin_dir.clone(), Path::to_path_buf);

    Ok(ResolvedRunnerBinary {
        id: "system".to_string(),
        kind: RunnerKind::System,
        version,
        root_dir,
        layout: RunnerLayout::Wine {
            wine_bin,
            wineserver_bin,
            winecfg_bin,
            arch_wow64: false,
        },
        source_url: None,
        sha256: None,
    })
}

fn resolve_explicit_path(target: &Path) -> Result<ResolvedRunnerBinary> {
    let (wine_bin, bin_dir) = if target.is_dir() {
        let candidate_bin = if target.join("bin").is_dir() {
            target.join("bin")
        } else {
            target.to_path_buf()
        };
        let wine = [candidate_bin.join("wine"), candidate_bin.join("wine64")]
            .into_iter()
            .find(|p| is_executable_file(p))
            .ok_or_else(|| WinesmithError::RunnerNotFound {
                spec: format!("wine:{}", target.display()),
                help: format!(
                    "No executable `wine` or `wine64` found under `{}`.",
                    candidate_bin.display()
                ),
            })?;
        (wine, candidate_bin)
    } else if is_executable_file(target) {
        let dir = target
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        (target.to_path_buf(), dir)
    } else {
        return Err(WinesmithError::RunnerNotFound {
            spec: format!("wine:{}", target.display()),
            help: "Pass a path to a `wine` executable or a Wine installation prefix containing `bin/wine`.".to_string(),
        });
    };

    let wineserver_bin = bin_dir.join("wineserver");
    if !is_executable_file(&wineserver_bin) {
        return Err(WinesmithError::RunnerNotFound {
            spec: format!("wine:{}", target.display()),
            help: format!(
                "Expected executable `wineserver` at `{}`.",
                wineserver_bin.display()
            ),
        });
    }

    let winecfg_bin = Some(bin_dir.join("winecfg")).filter(|p| is_executable_file(p));
    let version = probe_wine_version(&wine_bin).unwrap_or_else(|| "custom".to_string());
    let root_dir = bin_dir
        .parent()
        .map_or_else(|| bin_dir.clone(), Path::to_path_buf);

    Ok(ResolvedRunnerBinary {
        id: format!("wine-{}", sanitize_id(&target.display().to_string())),
        kind: RunnerKind::System,
        version,
        root_dir,
        layout: RunnerLayout::Wine {
            wine_bin,
            wineserver_bin,
            winecfg_bin,
            arch_wow64: false,
        },
        source_url: None,
        sha256: None,
    })
}

fn find_in_dirs(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    dirs.iter()
        .map(|d| d.join(name))
        .find(|p| is_executable_file(p))
}

fn sibling_or_search(bin_dir: &Path, dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    let sibling = bin_dir.join(name);
    if is_executable_file(&sibling) {
        Some(sibling)
    } else {
        find_in_dirs(dirs, name)
    }
}

fn probe_wine_version(wine_bin: &Path) -> Option<String> {
    let output = Command::new(wine_bin).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}
