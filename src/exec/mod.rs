pub mod display;
pub mod paths;
pub mod wineserver;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use crate::config::schema::{DisplayMode, ResolvedConfig, WindowsArch};
use crate::error::{Result, WinesmithError};
use crate::exec::display::{apply_display_env, plan_display_command};
use crate::exec::paths::{
    escape_batch_value, join_cmd_line, resolve_wine_cwd, translate_exec_args,
};
use crate::exec::wineserver::ensure_persistent_wineserver;
use crate::prefix::init::format_dll_overrides;
use crate::prefix::state::PrefixState;
use crate::prefix::{PrefixLock, PreparedPrefix};
use crate::runner::{ResolvedRunnerBinary, RunnerLayout};

static WRAPPER_SEQ: AtomicU64 = AtomicU64::new(1);
static SIGNAL_HANDLER_INIT: OnceLock<()> = OnceLock::new();
static ACTIVE_NON_INTERACTIVE_PID: AtomicU32 = AtomicU32::new(0);
static SIGNAL_INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// RAII handle for a unique per-invocation `.cmd` wrapper inside `C:\winesmith\tmp\`.
/// Removes the temporary script automatically when dropped, even on error or signal exit.
#[derive(Debug)]
pub struct WrapperGuard {
    pub host_path: PathBuf,
    pub wine_path: String,
}

impl WrapperGuard {
    /// Creates a unique batch wrapper under `<drive_c>/winesmith/tmp/` and writes `contents`.
    pub fn create(drive_c: &Path, prefix: &str, contents: &str) -> Result<Self> {
        let tmp_dir = drive_c.join("winesmith").join("tmp");
        fs::create_dir_all(&tmp_dir).map_err(|source| WinesmithError::Io {
            action: "creating winesmith temporary wrapper directory".to_string(),
            path: tmp_dir.clone(),
            source,
        })?;

        let pid = std::process::id();
        let seq = WRAPPER_SEQ.fetch_add(1, Ordering::Relaxed);
        let filename = format!("{prefix}-{pid}-{seq}.cmd");
        let host_path = tmp_dir.join(&filename);
        let wine_path = format!(r"C:\winesmith\tmp\{filename}");

        fs::write(&host_path, contents).map_err(|source| WinesmithError::Io {
            action: "writing temporary .cmd wrapper".to_string(),
            path: host_path.clone(),
            source,
        })?;

        Ok(Self {
            host_path,
            wine_path,
        })
    }
}

impl Drop for WrapperGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.host_path);
    }
}

/// Command payload to execute inside a generated Windows `.cmd` wrapper.
#[derive(Debug, Clone)]
pub enum WineCommandBody {
    /// Raw shell command line rendered from a `[tasks]` template (already contains quoting/pipes).
    RawCommand(String),
    /// Structured argument vector (from `winesmith exec -- <argv...>`).
    Argv(Vec<String>),
    /// Interactive `cmd.exe /k` shell session.
    InteractiveShell { title: String },
}

/// Parameters controlling a single Wine/Proton execution.
#[derive(Debug, Clone)]
pub struct ExecOptions<'a> {
    pub config: &'a ResolvedConfig,
    pub runner: &'a ResolvedRunnerBinary,
    pub prefix: &'a PreparedPrefix,
    pub cwd: &'a Path,
    pub display: DisplayMode,
    pub extra_env: BTreeMap<String, String>,
    pub extra_path_entries: Vec<String>,
    pub translate_paths: bool,
    pub verbose: bool,
    pub quiet: bool,
}

/// Collects merged Windows `PATH` segments and environment variables from `PrefixState`,
/// project `[env]`, and per-invocation overrides.
pub fn merge_windows_env(
    state: &PrefixState,
    config_env: &BTreeMap<String, String>,
    extra_env: &BTreeMap<String, String>,
    extra_path_entries: &[String],
) -> (Vec<String>, BTreeMap<String, String>) {
    let mut path_entries = Vec::new();
    let mut env = BTreeMap::new();

    for recipe in state.recipes.values() {
        for p in &recipe.path_entries {
            if !p.is_empty() && !path_entries.contains(p) {
                path_entries.push(p.clone());
            }
        }
        for (k, v) in &recipe.env_vars {
            env.insert(k.clone(), v.clone());
        }
    }

    for p in extra_path_entries {
        if !p.is_empty() && !path_entries.contains(p) {
            path_entries.push(p.clone());
        }
    }

    for (k, v) in config_env {
        env.insert(k.clone(), v.clone());
    }
    for (k, v) in extra_env {
        env.insert(k.clone(), v.clone());
    }

    (path_entries, env)
}

/// Renders the CRLF Windows batch script for either an `exec`/`run` invocation or interactive `shell`.
pub fn render_wrapper_script(
    wine_cwd: &str,
    path_entries: &[String],
    env_vars: &BTreeMap<String, String>,
    body: &WineCommandBody,
) -> String {
    let mut lines = Vec::new();
    lines.push("@echo off".to_string());

    if !matches!(body, WineCommandBody::InteractiveShell { .. }) {
        lines.push("setlocal".to_string());
    }

    if !path_entries.is_empty() {
        let joined_path = path_entries.join(";");
        lines.push(format!(
            "set \"PATH={};%PATH%\"",
            escape_batch_value(&joined_path)
        ));
    }

    for (k, v) in env_vars {
        if k.eq_ignore_ascii_case("PATH") {
            lines.push(format!("set \"PATH={};%PATH%\"", escape_batch_value(v)));
        } else {
            lines.push(format!("set \"{k}={}\"", escape_batch_value(v)));
        }
    }

    lines.push(format!("cd /d \"{}\"", escape_batch_value(wine_cwd)));

    match body {
        WineCommandBody::RawCommand(cmd_str) => {
            lines.push(cmd_str.clone());
            lines.push("exit /b %ERRORLEVEL%".to_string());
        }
        WineCommandBody::Argv(argv) => {
            lines.push(join_cmd_line(argv));
            lines.push("exit /b %ERRORLEVEL%".to_string());
        }
        WineCommandBody::InteractiveShell { title } => {
            lines.push(format!("title {}", escape_batch_value(title)));
            lines.push(format!(
                "echo [winesmith] {} ready in {}",
                escape_batch_value(title),
                escape_batch_value(wine_cwd)
            ));
        }
    }

    let mut content = lines.join("\r\n");
    content.push_str("\r\n");
    content
}

/// Executes a command or launches an interactive shell inside Wine/Proton under a shared prefix lock.
pub fn run_in_wine(opts: &ExecOptions<'_>, body: &WineCommandBody) -> Result<()> {
    let _shared_lock = PrefixLock::acquire_shared(&opts.prefix.location.dir, opts.quiet)?;
    run_in_wine_unlocked(opts, body)
}

/// Executes a command inside Wine/Proton assuming the caller already holds a prefix lock
/// (used internally by toolchain recipes executing under an exclusive mutation lock).
pub fn run_in_wine_unlocked(opts: &ExecOptions<'_>, body: &WineCommandBody) -> Result<()> {
    install_signal_handler();

    ensure_persistent_wineserver(
        opts.runner,
        &opts.prefix.location.dir,
        opts.config.windows.arch,
        opts.config.windows.wineserver_persist_secs,
    );

    let effective_body = match body {
        WineCommandBody::Argv(argv) => {
            let translated =
                translate_exec_args(argv, opts.cwd, &opts.config.mounts, opts.translate_paths);
            WineCommandBody::Argv(translated)
        }
        other => other.clone(),
    };

    let wine_cwd = resolve_wine_cwd(opts.cwd, &opts.config.mounts);
    let (path_entries, merged_env) = merge_windows_env(
        &opts.prefix.state,
        &opts.config.env,
        &opts.extra_env,
        &opts.extra_path_entries,
    );
    let script = render_wrapper_script(&wine_cwd, &path_entries, &merged_env, &effective_body);

    let is_interactive = matches!(effective_body, WineCommandBody::InteractiveShell { .. });
    let prefix_tag = if is_interactive { "shell" } else { "run" };
    let wrapper = WrapperGuard::create(&opts.prefix.drive_c, prefix_tag, &script)?;

    let cmd_flag = if is_interactive { "/k" } else { "/c" };
    let (runner_prog, runner_args) =
        build_runner_invocation(opts.runner, cmd_flag, &wrapper.wine_path);

    let host_path_env = std::env::var_os("PATH");
    let display_plan = plan_display_command(
        &runner_prog,
        &runner_args,
        opts.display,
        host_path_env.as_deref(),
    )?;

    let mut command = Command::new(&display_plan.program);
    command.args(&display_plan.args);
    apply_runner_env(
        &mut command,
        opts.runner,
        &opts.prefix.location.dir,
        opts.config.windows.arch,
        &opts.prefix.state.dll_overrides,
        opts.verbose,
    );
    apply_display_env(&mut command, &display_plan);

    command
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    SIGNAL_INTERRUPTED.store(false, Ordering::SeqCst);
    let mut child = command.spawn().map_err(|source| WinesmithError::Io {
        action: "spawning Wine execution process".to_string(),
        path: display_plan.program.clone(),
        source,
    })?;

    if !is_interactive {
        ACTIVE_NON_INTERACTIVE_PID.store(child.id(), Ordering::SeqCst);
    }

    let wait_res = child.wait();
    ACTIVE_NON_INTERACTIVE_PID.store(0, Ordering::SeqCst);

    // Explicitly drop wrapper after child exits (also runs automatically on early errors)
    drop(wrapper);

    let status = wait_res.map_err(|source| WinesmithError::Io {
        action: "waiting for Wine child process".to_string(),
        path: display_plan.program,
        source,
    })?;

    if status.success() {
        return Ok(());
    }

    let exit_code = if let Some(code) = status.code() {
        u8::try_from(code.clamp(1, 255)).unwrap_or(1)
    } else if let Some(sig) = status.signal() {
        u8::try_from(128i32.saturating_add(sig).clamp(1, 255)).unwrap_or(130)
    } else if SIGNAL_INTERRUPTED.load(Ordering::SeqCst) {
        130
    } else {
        1
    };

    Err(WinesmithError::ChildExit { code: exit_code })
}

fn build_runner_invocation(
    runner: &ResolvedRunnerBinary,
    cmd_flag: &str,
    wrapper_wine_path: &str,
) -> (PathBuf, Vec<OsString>) {
    match &runner.layout {
        RunnerLayout::Wine { wine_bin, .. } => (
            wine_bin.clone(),
            vec![
                OsString::from("cmd.exe"),
                OsString::from(cmd_flag),
                OsString::from(wrapper_wine_path),
            ],
        ),
        RunnerLayout::Proton { proton_bin, .. } => (
            proton_bin.clone(),
            vec![
                OsString::from("runinprefix"),
                OsString::from("cmd.exe"),
                OsString::from(cmd_flag),
                OsString::from(wrapper_wine_path),
            ],
        ),
    }
}

fn apply_runner_env(
    command: &mut Command,
    runner: &ResolvedRunnerBinary,
    prefix_dir: &Path,
    arch: WindowsArch,
    dll_overrides: &BTreeMap<String, String>,
    verbose: bool,
) {
    match &runner.layout {
        RunnerLayout::Wine { .. } => {
            command
                .env("WINEPREFIX", prefix_dir)
                .env("WINEARCH", arch.as_str());
        }
        RunnerLayout::Proton {
            steam_compat_client,
            ..
        } => {
            command
                .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", steam_compat_client)
                .env("STEAM_COMPAT_DATA_PATH", prefix_dir)
                .env("PROTON_LOG", "0")
                .env("PROTON_NO_FSYNC", "1")
                .env("WINEFSYNC", "0")
                .env("WINEESYNC", "0");
        }
    }

    // Respect user-supplied WINEDEBUG if present; default to quiet `-all` unless `--verbose`
    if std::env::var_os("WINEDEBUG").is_none() && !verbose {
        command.env("WINEDEBUG", "-all");
    }

    if !dll_overrides.is_empty() {
        let formatted = format_dll_overrides(dll_overrides);
        if !formatted.is_empty() {
            command.env("WINEDLLOVERRIDES", formatted);
        }
    }
}

fn install_signal_handler() {
    SIGNAL_HANDLER_INIT.get_or_init(|| {
        let _ = ctrlc::set_handler(|| {
            SIGNAL_INTERRUPTED.store(true, Ordering::SeqCst);
            let pid = ACTIVE_NON_INTERACTIVE_PID.load(Ordering::SeqCst);
            if pid != 0 {
                let _ = Command::new("kill")
                    .args(["-TERM", &pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        });
    });
}
