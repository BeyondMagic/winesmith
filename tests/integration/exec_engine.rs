use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tempfile::TempDir;
use winesmith::config::schema::{DisplayMode, RunnerKind};
use winesmith::config::{CliOverrides, LoadOptions, load};
use winesmith::error::WinesmithError;
use winesmith::exec::{ExecOptions, WineCommandBody, run_in_wine};
use winesmith::prefix::{PrefixManager, ProvisionRequest};
use winesmith::runner::{ResolvedRunnerBinary, RunnerLayout};

fn write_fake_script(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();
}

/// Fake Wine runner that captures every invocation + the contents of the generated `.cmd`
/// script before returning a configurable exit code (`FAKE_EXIT_CODE`, default `0`).
fn make_capturing_wine_runner(dir: &Path, capture_dir: &Path) -> ResolvedRunnerBinary {
    let wine_bin = dir.join("bin/wine");
    let wineserver_bin = dir.join("bin/wineserver");

    let wine_script = format!(
        r#"#!/bin/sh
set -eu
mkdir -p "$WINEPREFIX/drive_c" "$WINEPREFIX/dosdevices" "{cap}"
printf 'WINE|%s|%s|%s|%s\n' "${{DISPLAY:-UNSET}}" "${{WAYLAND_DISPLAY:-UNSET}}" "${{WINEDLLOVERRIDES:-NONE}}" "$*" >> "{cap}/calls.log"
if [ "$1" = "cmd.exe" ] && [ -n "${{3:-}}" ]; then
  # Map C:\winesmith\tmp\foo.cmd -> $WINEPREFIX/drive_c/winesmith/tmp/foo.cmd
  rel=$(printf '%s' "$3" | sed 's|^C:\\||; s|\\|/|g')
  if [ -f "$WINEPREFIX/drive_c/$rel" ]; then
    cp "$WINEPREFIX/drive_c/$rel" "{cap}/last-wrapper.cmd"
  fi
  exit "${{FAKE_EXIT_CODE:-0}}"
fi
exit 0
"#,
        cap = capture_dir.display()
    );

    let server_script = format!(
        r#"#!/bin/sh
mkdir -p "{cap}"
echo "WINESERVER|$*" >> "{cap}/calls.log"
exit 0
"#,
        cap = capture_dir.display()
    );

    write_fake_script(&wine_bin, &wine_script);
    write_fake_script(&wineserver_bin, &server_script);

    ResolvedRunnerBinary {
        id: "kron4ek-10.0-staging-amd64-wow64".to_string(),
        kind: RunnerKind::Kron4ek,
        version: "10.0-staging-amd64-wow64".to_string(),
        root_dir: dir.to_path_buf(),
        layout: RunnerLayout::Wine {
            wine_bin,
            wineserver_bin,
            winecfg_bin: None,
            arch_wow64: true,
        },
        source_url: None,
        sha256: None,
    }
}

#[test]
fn exec_engine_runs_isolated_wrapper_persists_wineserver_forwards_exit_and_cleans_up() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src/App.csproj"), "<Project/>").unwrap();
    fs::write(
        repo.join("winesmith.toml"),
        r#"
[project]
name = "exec-demo"
[windows]
version = "win10"
display = "none"
wineserver_persist_secs = 45
[prefix]
mode = "shared"
name = "exec-env"
[mounts]
w = "."
[env]
MY_BUILD_VAR = "hello"
"#,
    )
    .unwrap();

    let cfg = load(&LoadOptions {
        cwd: repo.clone(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap();

    let cap = tmp.path().join("capture");
    let runner = make_capturing_wine_runner(&tmp.path().join("fake-wine"), &cap);
    let prefix_mgr = PrefixManager::new(tmp.path().join("prefixes"), true);
    let prepared = prefix_mgr
        .ensure_ready(&ProvisionRequest {
            config: &cfg,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            registry: Vec::new(),
            reinstall: false,
        })
        .unwrap();

    let opts = ExecOptions {
        config: &cfg,
        runner: &runner,
        prefix: &prepared,
        cwd: &repo,
        display: DisplayMode::None,
        extra_env: BTreeMap::new(),
        extra_path_entries: vec![r"C:\dotnet".to_string()],
        translate_paths: true,
        verbose: false,
        quiet: true,
    };

    // 1. Successful execution
    run_in_wine(
        &opts,
        &WineCommandBody::Argv(vec![
            "dotnet".to_string(),
            "build".to_string(),
            "./src/App.csproj".to_string(),
            "/p:Config=Release".to_string(),
        ]),
    )
    .unwrap();

    let log = fs::read_to_string(cap.join("calls.log")).unwrap();
    assert!(log.contains("WINESERVER|-p45"));
    assert!(log.contains("WINE|UNSET|UNSET|NONE|cmd.exe /c C:\\winesmith\\tmp\\run-"));

    let wrapper_text = fs::read_to_string(cap.join("last-wrapper.cmd")).unwrap();
    assert!(wrapper_text.contains("set \"PATH=C:\\dotnet;%PATH%\""));
    assert!(wrapper_text.contains("set \"MY_BUILD_VAR=hello\""));
    assert!(wrapper_text.contains("cd /d \"W:\\\""));
    assert!(wrapper_text.contains(r#"dotnet build W:\src\App.csproj "/p:Config=Release""#));

    // Verify temporary `.cmd` wrapper was removed by WrapperGuard::drop
    let tmp_dir = prepared.drive_c.join("winesmith/tmp");
    let leftover: Vec<_> = fs::read_dir(&tmp_dir).unwrap().flatten().collect();
    assert!(leftover.is_empty());

    // 2. Interactive shell runs with `/k` and also cleans up wrapper on exit
    run_in_wine(
        &opts,
        &WineCommandBody::InteractiveShell {
            title: "winesmith (exec-env)".to_string(),
        },
    )
    .unwrap();
    let log2 = fs::read_to_string(cap.join("calls.log")).unwrap();
    assert!(log2.contains("cmd.exe /k C:\\winesmith\\tmp\\shell-"));
    let leftover_shell: Vec<_> = fs::read_dir(&tmp_dir).unwrap().flatten().collect();
    assert!(leftover_shell.is_empty());
}

#[test]
fn cli_adhoc_exec_and_shell_provision_lazily_and_propagate_exit_codes() {
    let tmp = TempDir::new().unwrap();
    let workdir = tmp.path().join("no-manifest-dir");
    fs::create_dir_all(&workdir).unwrap();
    fs::write(workdir.join("input.txt"), "data").unwrap();

    let cap = tmp.path().join("cli-cap");
    let fake_wine_dir = tmp.path().join("fake-wine");
    let _runner = make_capturing_wine_runner(&fake_wine_dir, &cap);
    let data_home = tmp.path().join("data");
    let runner_arg = format!("wine:{}", fake_wine_dir.display());

    // Zero-config ad-hoc `winesmith exec` succeeds and translates `./input.txt`
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .current_dir(&workdir)
        .env("XDG_DATA_HOME", &data_home)
        .args([
            "--quiet",
            "exec",
            "--win",
            "win7",
            "--runner",
            &runner_arg,
            "--",
            "mytool.exe",
            "./input.txt",
            "/p:Flag=1",
        ])
        .assert()
        .success();

    let captured_cmd = fs::read_to_string(cap.join("last-wrapper.cmd")).unwrap();
    assert!(captured_cmd.contains("mytool.exe"));
    assert!(captured_cmd.contains(r"\input.txt"));
    assert!(captured_cmd.contains("\"/p:Flag=1\""));

    // Propagates exact non-zero child exit code (e.g. 42)
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .current_dir(&workdir)
        .env("XDG_DATA_HOME", &data_home)
        .env("FAKE_EXIT_CODE", "42")
        .args([
            "--quiet",
            "exec",
            "--win",
            "win7",
            "--runner",
            &runner_arg,
            "--",
            "failing.exe",
        ])
        .assert()
        .code(42);

    // Ad-hoc `winesmith shell` runs `cmd.exe /k` cleanly
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .current_dir(&workdir)
        .env("XDG_DATA_HOME", &data_home)
        .args(["--quiet", "shell", "--win", "win7", "--runner", &runner_arg])
        .assert()
        .success();

    // Ensure ChildExit maps directly to its exit code in Rust too
    let child_err = WinesmithError::ChildExit { code: 42 };
    assert_eq!(child_err.exit_code(), 42);
}
