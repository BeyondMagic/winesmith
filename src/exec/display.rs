use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::schema::DisplayMode;
use crate::error::{Result, WinesmithError};
use crate::runner::is_executable_file;

/// Prepared command wrapping an underlying Wine/Proton executable with the active display policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayCommandPlan {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub clear_host_display: bool,
}

/// Resolves the command launcher and display environment policy for `mode`.
pub fn plan_display_command(
    runner_program: &Path,
    runner_args: &[OsString],
    mode: DisplayMode,
    path_env: Option<&OsStr>,
) -> Result<DisplayCommandPlan> {
    match mode {
        DisplayMode::None => Ok(DisplayCommandPlan {
            program: runner_program.to_path_buf(),
            args: runner_args.to_vec(),
            clear_host_display: true,
        }),
        DisplayMode::Host => Ok(DisplayCommandPlan {
            program: runner_program.to_path_buf(),
            args: runner_args.to_vec(),
            clear_host_display: false,
        }),
        DisplayMode::Xvfb => {
            let xvfb_run = find_xvfb_run(path_env).ok_or_else(|| WinesmithError::DisplayError {
                mode: "xvfb".to_string(),
                reason: "could not find `xvfb-run` in host PATH".to_string(),
                help: Some(
                    "Install Xvfb (e.g. `pacman -S xorg-server-xvfb` or `apt install xvfb`), or switch to `display = \"none\"`."
                        .to_string(),
                ),
            })?;

            let mut wrapped_args = Vec::with_capacity(runner_args.len() + 3);
            wrapped_args.push(OsString::from("-a"));
            wrapped_args.push(OsString::from("--"));
            wrapped_args.push(runner_program.as_os_str().to_os_string());
            wrapped_args.extend(runner_args.iter().cloned());

            Ok(DisplayCommandPlan {
                program: xvfb_run,
                args: wrapped_args,
                clear_host_display: false,
            })
        }
    }
}

/// Applies the `clear_host_display` policy onto a `std::process::Command`.
pub fn apply_display_env(cmd: &mut Command, plan: &DisplayCommandPlan) {
    if plan.clear_host_display {
        cmd.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    }
}

fn find_xvfb_run(path_env: Option<&OsStr>) -> Option<PathBuf> {
    let dirs = path_env?;
    std::env::split_paths(dirs)
        .map(|d| d.join("xvfb-run"))
        .find(|p| is_executable_file(p))
}
