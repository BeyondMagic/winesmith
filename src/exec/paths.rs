use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::config::template::{expand_tilde, to_wine_path};

/// Translates `cwd` into its Windows path (`W:\...` if inside a configured `[mounts]` drive,
/// otherwise `Z:\...`) for `cd /d` inside `.cmd` execution wrappers.
pub fn resolve_wine_cwd(cwd: &Path, mounts: &BTreeMap<char, PathBuf>) -> String {
    to_wine_path(&cwd.to_string_lossy(), cwd, mounts)
}

/// Safely translates Linux paths inside `winesmith exec` arguments into Wine paths
/// without mutating Windows `/flag` switches or non-path values.
pub fn translate_exec_args(
    args: &[String],
    cwd: &Path,
    mounts: &BTreeMap<char, PathBuf>,
    enabled: bool,
) -> Vec<String> {
    if !enabled {
        return args.to_vec();
    }

    args.iter()
        .enumerate()
        .map(|(idx, arg)| translate_single_arg(arg, idx == 0, cwd, mounts))
        .collect()
}

fn translate_single_arg(
    arg: &str,
    is_command_head: bool,
    cwd: &Path,
    mounts: &BTreeMap<char, PathBuf>,
) -> String {
    if arg.is_empty() || is_windows_drive_path(arg) || is_url(arg) {
        return arg.to_string();
    }

    // For command head (argv[0]), only translate explicit local paths (`./`, `../`, `~/`, or existing path with `/`)
    if is_command_head {
        if is_explicit_local_prefix(arg) || (arg.contains('/') && local_path_exists(arg, cwd)) {
            return to_wine_path(arg, cwd, mounts);
        }
        return arg.to_string();
    }

    // Check `key=value` flags (e.g. `--out=./dist`, `/DSource=./src`, `/p:OutDir=./build`)
    if let Some((lhs, rhs)) = arg.split_once('=')
        && !lhs.is_empty()
        && !rhs.is_empty()
        && !is_windows_drive_path(rhs)
        && !is_url(rhs)
        && should_translate_rhs(rhs, cwd)
    {
        let translated = to_wine_path(rhs, cwd, mounts);
        return format!("{lhs}={translated}");
    }

    // Standalone path check (preserving Windows `/flag` switches like `/c`, `/p:Config=Release`, `/VERYSILENT`)
    if should_translate_standalone(arg, cwd) {
        return to_wine_path(arg, cwd, mounts);
    }

    arg.to_string()
}

fn should_translate_standalone(arg: &str, cwd: &Path) -> bool {
    if is_explicit_local_prefix(arg) {
        return true;
    }
    if arg.starts_with('/') {
        // Only translate leading-slash arguments if they actually exist on the Linux filesystem
        return Path::new(arg).exists();
    }
    if arg.contains('/') {
        return cwd.join(arg).exists();
    }
    false
}

fn should_translate_rhs(rhs: &str, cwd: &Path) -> bool {
    if is_explicit_local_prefix(rhs) {
        return true;
    }
    if rhs.contains('/') {
        return local_path_exists(rhs, cwd);
    }
    false
}

fn is_explicit_local_prefix(s: &str) -> bool {
    s.starts_with("./") || s.starts_with("../") || s.starts_with("~/")
}

fn local_path_exists(candidate: &str, cwd: &Path) -> bool {
    let expanded = expand_tilde(candidate);
    if expanded.is_absolute() {
        expanded.exists()
    } else {
        cwd.join(expanded).exists()
    }
}

fn is_windows_drive_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn is_url(s: &str) -> bool {
    s.starts_with("http://")
        || s.starts_with("https://")
        || s.starts_with("file://")
        || s.starts_with("ftp://")
}

/// Quotes a single argument safely for execution inside a Windows `.cmd` batch file.
pub fn quote_cmd_arg(arg: &str) -> String {
    // Double `%` so `cmd.exe` does not expand literal percent signs as batch variables
    let escaped_pct = arg.replace('%', "%%");
    if escaped_pct.is_empty() {
        return "\"\"".to_string();
    }

    let needs_quotes = escaped_pct.bytes().any(|b| {
        b.is_ascii_whitespace()
            || matches!(
                b,
                b'"' | b'&' | b'|' | b'<' | b'>' | b'^' | b'(' | b')' | b';' | b',' | b'=' | b'!'
            )
    });

    if !needs_quotes {
        return escaped_pct;
    }

    let mut out = String::with_capacity(escaped_pct.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in escaped_pct.chars() {
        if ch == '\\' {
            backslashes += 1;
            out.push('\\');
        } else if ch == '"' {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push_str("\\\"");
        } else {
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..backslashes {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Formats an argument vector into a single Windows `.cmd` command line.
pub fn join_cmd_line(args: &[String]) -> String {
    args.iter()
        .map(|a| quote_cmd_arg(a))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Escapes `%` in a batch `set "KEY=VAL"` value so literal percent characters survive `cmd.exe`.
pub fn escape_batch_value(val: &str) -> String {
    val.replace('%', "%%")
}
