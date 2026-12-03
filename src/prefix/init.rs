use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::schema::{RegistryEntry, WindowsArch, WindowsVersion};
use crate::error::{Result, WinesmithError};
use crate::runner::{ResolvedRunnerBinary, RunnerLayout};

/// Default `WINEDLLOVERRIDES` applied during prefix boot to disable Mono and Gecko prompts.
pub const BOOT_DLL_OVERRIDES: &str = "mscoree,mshtml=";

/// Formats declarative DLL override pairs into Wine's `dll=mode;...` environment syntax.
pub fn format_dll_overrides(overrides: &BTreeMap<String, String>) -> String {
    overrides
        .iter()
        .filter(|(k, _)| !k.trim().is_empty())
        .map(|(dll, mode)| format!("{}={}", dll.trim(), mode.trim()))
        .collect::<Vec<_>>()
        .join(";")
}

/// Initializes a new Wine or Proton prefix headlessly with Mono and Gecko suppressed.
pub fn boot_prefix(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
) -> Result<()> {
    fs::create_dir_all(prefix_dir).map_err(|source| WinesmithError::Io {
        action: "creating prefix directory".to_string(),
        path: prefix_dir.to_path_buf(),
        source,
    })?;

    match &runner.layout {
        RunnerLayout::Wine { .. } => {
            run_headless_runner_step(
                runner,
                prefix_dir,
                arch,
                "boot",
                &["wineboot", "--init"],
                true,
            )?;
            wait_for_wineserver(runner, prefix_dir, arch)?;
        }
        RunnerLayout::Proton { .. } => {
            run_headless_runner_step(
                runner,
                prefix_dir,
                arch,
                "boot",
                &["cmd.exe", "/c", "echo", "winesmith-prefix-init"],
                true,
            )?;
        }
    }

    Ok(())
}

/// Applies the target Windows version (`win7`, `win10`, `win11`) via `winecfg -v`
/// and reinforces `HKCU\Software\Wine\Version` via `reg.exe`.
pub fn apply_windows_version(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
    version: WindowsVersion,
) -> Result<()> {
    let ver = version.as_str();
    run_headless_runner_step(
        runner,
        prefix_dir,
        arch,
        "set Windows version (winecfg)",
        &["winecfg", "-v", ver],
        false,
    )?;

    // Also enforce HKCU\Software\Wine Version so user.reg deterministically records the target
    run_headless_runner_step(
        runner,
        prefix_dir,
        arch,
        "verify Windows version in registry",
        &[
            "reg.exe",
            "add",
            r"HKCU\Software\Wine",
            "/v",
            "Version",
            "/t",
            "REG_SZ",
            "/d",
            ver,
            "/f",
        ],
        false,
    )?;

    wait_for_wineserver(runner, prefix_dir, arch)?;
    Ok(())
}

/// Disables Wine GUI crash dialogs (`HKCU\Software\Wine\WineDbg\ShowCrashDialog = 0`).
pub fn suppress_crash_dialogs(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
) -> Result<()> {
    run_headless_runner_step(
        runner,
        prefix_dir,
        arch,
        "disable Wine crash dialogs",
        &[
            "reg.exe",
            "add",
            r"HKCU\Software\Wine\WineDbg",
            "/v",
            "ShowCrashDialog",
            "/t",
            "REG_DWORD",
            "/d",
            "0",
            "/f",
        ],
        false,
    )?;
    wait_for_wineserver(runner, prefix_dir, arch)?;
    Ok(())
}

/// Persists declarative DLL overrides under `HKCU\Software\Wine\DllOverrides`.
pub fn apply_dll_overrides(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
    overrides: &BTreeMap<String, String>,
) -> Result<()> {
    if overrides.is_empty() {
        return Ok(());
    }

    for (dll, mode) in overrides {
        run_headless_runner_step(
            runner,
            prefix_dir,
            arch,
            &format!("set DLL override `{dll}`"),
            &[
                "reg.exe",
                "add",
                r"HKCU\Software\Wine\DllOverrides",
                "/v",
                dll.trim(),
                "/t",
                "REG_SZ",
                "/d",
                mode.trim(),
                "/f",
            ],
            false,
        )?;
    }

    wait_for_wineserver(runner, prefix_dir, arch)?;
    Ok(())
}

/// Applies declarative Windows registry entries via `reg.exe add`.
pub fn apply_registry_entries(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
    entries: &[RegistryEntry],
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }

    for entry in entries {
        run_headless_runner_step(
            runner,
            prefix_dir,
            arch,
            &format!("apply registry `{}` ({})", entry.key, entry.value),
            &[
                "reg.exe",
                "add",
                &entry.key,
                "/v",
                &entry.value,
                "/t",
                &entry.kind,
                "/d",
                &entry.data,
                "/f",
            ],
            false,
        )?;
    }

    wait_for_wineserver(runner, prefix_dir, arch)?;
    Ok(())
}

/// Reads the Windows version currently configured in a prefix's `user.reg` or `system.reg`
/// without spawning Wine.
pub fn read_registered_windows_version(prefix_dir: &Path, is_proton: bool) -> Option<String> {
    let reg_root = if is_proton {
        prefix_dir.join("pfx")
    } else {
        prefix_dir.to_path_buf()
    };

    if let Ok(user_reg) = fs::read_to_string(reg_root.join("user.reg"))
        && let Some(ver) = parse_reg_value(&user_reg, "[Software\\\\Wine]", "Version")
    {
        return Some(ver);
    }

    if let Ok(system_reg) = fs::read_to_string(reg_root.join("system.reg"))
        && let Some(build) = parse_reg_value(
            &system_reg,
            "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion]",
            "CurrentBuildNumber",
        )
    {
        return Some(classify_build_number(&build));
    }

    None
}

fn parse_reg_value(content: &str, section_prefix: &str, value_name: &str) -> Option<String> {
    let target_section = section_prefix.to_ascii_lowercase();
    let target_key = format!("\"{}\"=", value_name.to_ascii_lowercase());
    let mut in_section = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_section = line.to_ascii_lowercase().starts_with(&target_section);
            continue;
        }
        if !in_section {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with(&target_key) {
            let (_, rhs) = line.split_once('=')?;
            let unquoted = rhs.trim().trim_matches('"');
            if !unquoted.is_empty() {
                return Some(unquoted.to_string());
            }
        }
    }

    None
}

fn classify_build_number(build: &str) -> String {
    match build.trim().parse::<u32>() {
        Ok(n) if n >= 22000 => "win11".to_string(),
        Ok(n) if n >= 10240 => "win10".to_string(),
        Ok(7600..=7601) => "win7".to_string(),
        _ => format!("build-{build}"),
    }
}

fn run_headless_runner_step(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
    step_label: &str,
    windows_args: &[&str],
    is_initial_boot: bool,
) -> Result<()> {
    let mut cmd = build_headless_command(runner, prefix_dir, arch, windows_args, is_initial_boot);
    let output = cmd.output().map_err(|source| WinesmithError::Io {
        action: format!("invoking runner for `{step_label}`"),
        path: runner_exec_path(runner),
        source,
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("exited with status {}", output.status)
        };
        return Err(WinesmithError::PrefixProvision {
            prefix: prefix_dir.to_path_buf(),
            reason: format!("failed during `{step_label}`: {detail}"),
            help: Some(
                "Run with `--verbose` or check `winesmith doctor` to inspect the runner and prefix."
                    .to_string(),
            ),
        });
    }

    Ok(())
}

fn build_headless_command(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
    windows_args: &[&str],
    is_initial_boot: bool,
) -> Command {
    let mut cmd = match &runner.layout {
        RunnerLayout::Wine { wine_bin, .. } => {
            let mut c = Command::new(wine_bin);
            c.env("WINEPREFIX", prefix_dir)
                .env("WINEARCH", arch.as_str())
                .args(windows_args);
            c
        }
        RunnerLayout::Proton {
            proton_bin,
            steam_compat_client,
            ..
        } => {
            let verb = if is_initial_boot {
                "run"
            } else {
                "runinprefix"
            };
            let mut c = Command::new(proton_bin);
            c.env("STEAM_COMPAT_CLIENT_INSTALL_PATH", steam_compat_client)
                .env("STEAM_COMPAT_DATA_PATH", prefix_dir)
                .env("PROTON_LOG", "0")
                .env("PROTON_NO_FSYNC", "1")
                .env("WINEFSYNC", "0")
                .env("WINEESYNC", "0")
                .arg(verb)
                .args(windows_args);
            c
        }
    };

    cmd.env("WINEDEBUG", "-all")
        .env("WINEDLLOVERRIDES", BOOT_DLL_OVERRIDES)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    cmd
}

fn wait_for_wineserver(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
) -> Result<()> {
    let RunnerLayout::Wine { wineserver_bin, .. } = &runner.layout else {
        return Ok(());
    };

    let status = Command::new(wineserver_bin)
        .arg("-w")
        .env("WINEPREFIX", prefix_dir)
        .env("WINEARCH", arch.as_str())
        .env("WINEDEBUG", "-all")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|source| WinesmithError::Io {
            action: "waiting for wineserver registry flush".to_string(),
            path: wineserver_bin.clone(),
            source,
        })?;

    if !status.success() {
        return Err(WinesmithError::PrefixProvision {
            prefix: prefix_dir.to_path_buf(),
            reason: format!("`wineserver -w` exited with status {status}"),
            help: None,
        });
    }

    Ok(())
}

fn runner_exec_path(runner: &ResolvedRunnerBinary) -> PathBuf {
    match &runner.layout {
        RunnerLayout::Wine { wine_bin, .. } => wine_bin.clone(),
        RunnerLayout::Proton { proton_bin, .. } => proton_bin.clone(),
    }
}
