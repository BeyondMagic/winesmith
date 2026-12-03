use std::path::Path;
use std::process::{Command, Stdio};

use crate::config::schema::WindowsArch;
use crate::runner::{ResolvedRunnerBinary, RunnerLayout};

/// Starts or extends a persistent `wineserver -p<persist_secs>` daemon for Wine runners
/// so consecutive invocations skip cold wineserver boot overhead.
///
/// This is best-effort: Proton manages its own server lifecycle, and `persist_secs == 0` disables it.
pub fn ensure_persistent_wineserver(
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
    persist_secs: u32,
) {
    if persist_secs == 0 {
        return;
    }
    let RunnerLayout::Wine { wineserver_bin, .. } = &runner.layout else {
        return;
    };

    let _ = Command::new(wineserver_bin)
        .arg(format!("-p{persist_secs}"))
        .env("WINEPREFIX", prefix_dir)
        .env("WINEARCH", arch.as_str())
        .env("WINEDEBUG", "-all")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Terminates any lingering `wineserver` associated with `prefix_dir`.
pub fn kill_wineserver(runner: &ResolvedRunnerBinary, prefix_dir: &Path, arch: WindowsArch) {
    let RunnerLayout::Wine { wineserver_bin, .. } = &runner.layout else {
        return;
    };

    let _ = Command::new(wineserver_bin)
        .arg("-k")
        .env("WINEPREFIX", prefix_dir)
        .env("WINEARCH", arch.as_str())
        .env("WINEDEBUG", "-all")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
