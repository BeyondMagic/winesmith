use std::fs;
use std::path::Path;

use regex::Regex;

use crate::error::{Result, WinesmithError};

/// Evaluates `forbid_running` host process regex patterns against `/proc`, aborting with exit code 4
/// if any matching process is currently active.
pub fn check_forbid_running(patterns: &[String]) -> Result<()> {
    check_forbid_running_in(Path::new("/proc"), std::process::id(), patterns)
}

/// Evaluates `forbid_running` regex patterns against a given procfs root (overridable for unit tests).
pub fn check_forbid_running_in(proc_root: &Path, self_pid: u32, patterns: &[String]) -> Result<()> {
    if patterns.is_empty() {
        return Ok(());
    }

    let compiled: Vec<Regex> = patterns
        .iter()
        .map(|pat| {
            Regex::new(pat).map_err(|err| WinesmithError::InvalidCliArg {
                arg: pat.clone(),
                reason: format!("invalid `forbid_running` regex: {err}"),
                help: Some("Provide a valid Rust regular expression pattern.".to_string()),
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let entries = fs::read_dir(proc_root).map_err(|source| WinesmithError::Io {
        action: "scanning running processes".to_string(),
        path: proc_root.to_path_buf(),
        source,
    })?;

    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid_str) = name.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == self_pid {
            continue;
        }

        let proc_dir = entry.path();
        let cmdline = read_proc_cmdline(&proc_dir);
        let comm = read_proc_comm(&proc_dir);

        for regex in &compiled {
            let matched = (!cmdline.is_empty() && regex.is_match(&cmdline))
                || (!comm.is_empty() && regex.is_match(&comm));
            if matched {
                let raw_label = if cmdline.is_empty() { &comm } else { &cmdline };
                let label = truncate_label(raw_label, 200);
                return Err(WinesmithError::ProcessGuardBlocked {
                    process: format!("{label} (pid {pid})"),
                });
            }
        }
    }

    Ok(())
}

fn read_proc_cmdline(proc_dir: &Path) -> String {
    let Ok(bytes) = fs::read(proc_dir.join("cmdline")) else {
        return String::new();
    };
    if bytes.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = bytes
        .split(|&b| b == 0)
        .filter(|slice| !slice.is_empty())
        .map(|slice| String::from_utf8_lossy(slice).into_owned())
        .collect();
    parts.join(" ")
}

fn read_proc_comm(proc_dir: &Path) -> String {
    fs::read_to_string(proc_dir.join("comm"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn truncate_label(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}
