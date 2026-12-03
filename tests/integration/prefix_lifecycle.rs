use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tempfile::TempDir;
use winesmith::config::schema::{RegistryEntry, RunnerKind, WindowsArch, WindowsVersion};
use winesmith::config::{CliOverrides, LoadOptions, load};
use winesmith::error::{WinesmithError, exit_codes};
use winesmith::prefix::state::PrefixState;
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

fn make_fake_wine_runner(dir: &Path, log_file: &Path) -> ResolvedRunnerBinary {
    let wine_bin = dir.join("bin/wine");
    let wineserver_bin = dir.join("bin/wineserver");

    let wine_script = format!(
        r#"#!/bin/sh
set -eu
echo "WINE|$WINEPREFIX|$WINEARCH|$WINEDLLOVERRIDES|${{DISPLAY:-UNSET}}|${{WAYLAND_DISPLAY:-UNSET}}|$*" >> "{log}"
mkdir -p "$WINEPREFIX/drive_c" "$WINEPREFIX/dosdevices"
if [ "$1" = "winecfg" ] && [ "$2" = "-v" ]; then
  printf 'WINE REGISTRY Version 2\n\n[Software\\\\Wine] 1\n"Version"="%s"\n' "$3" > "$WINEPREFIX/user.reg"
fi
exit 0
"#,
        log = log_file.display()
    );
    let server_script = format!(
        r#"#!/bin/sh
echo "WINESERVER|$WINEPREFIX|$*" >> "{log}"
exit 0
"#,
        log = log_file.display()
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

fn make_fake_proton_runner(dir: &Path, steam_root: &Path, log_file: &Path) -> ResolvedRunnerBinary {
    let proton_bin = dir.join("proton");
    let script = format!(
        r#"#!/bin/sh
set -eu
echo "PROTON|$STEAM_COMPAT_DATA_PATH|$STEAM_COMPAT_CLIENT_INSTALL_PATH|$WINEDLLOVERRIDES|$*" >> "{log}"
mkdir -p "$STEAM_COMPAT_DATA_PATH/pfx/drive_c" "$STEAM_COMPAT_DATA_PATH/pfx/dosdevices"
if [ "$2" = "winecfg" ] && [ "$3" = "-v" ]; then
  printf 'WINE REGISTRY Version 2\n\n[Software\\\\Wine] 1\n"Version"="%s"\n' "$4" > "$STEAM_COMPAT_DATA_PATH/pfx/user.reg"
fi
exit 0
"#,
        log = log_file.display()
    );
    write_fake_script(&proton_bin, &script);

    ResolvedRunnerBinary {
        id: "proton-Proton-9.0".to_string(),
        kind: RunnerKind::Proton,
        version: "Proton 9.0".to_string(),
        root_dir: dir.to_path_buf(),
        layout: RunnerLayout::Proton {
            proton_bin,
            steam_compat_client: steam_root.to_path_buf(),
            wine_bin: None,
        },
        source_url: None,
        sha256: None,
    }
}

fn setup_demo_repo(
    tmp: &TempDir,
) -> (
    std::path::PathBuf,
    winesmith::config::schema::ResolvedConfig,
) {
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(
        repo.join("winesmith.toml"),
        r#"
[project]
name = "demo"
[windows]
version = "win10"
arch = "win64"
[prefix]
mode = "shared"
name = "demo-env"
[mounts]
w = "."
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
    (repo, cfg)
}

#[test]
fn prefix_lifecycle_boots_idempotently_and_reconciles_safe_drift() {
    let tmp = TempDir::new().unwrap();
    let (repo, cfg) = setup_demo_repo(&tmp);
    let log_file = tmp.path().join("calls.log");
    let runner = make_fake_wine_runner(&tmp.path().join("fake-wine"), &log_file);
    let manager = PrefixManager::new(tmp.path().join("prefixes"), true);

    let mut dlls = BTreeMap::new();
    dlls.insert("msvcp140".to_string(), "native,builtin".to_string());
    let reg = vec![RegistryEntry {
        key: r"HKCU\Software\Demo".to_string(),
        value: "Key".to_string(),
        kind: "REG_SZ".to_string(),
        data: "Val".to_string(),
    }];

    // 1. Fresh boot
    let first = manager
        .ensure_ready(&ProvisionRequest {
            config: &cfg,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: dlls.clone(),
            registry: reg.clone(),
            reinstall: false,
        })
        .unwrap();
    assert!(first.was_created);
    assert!(!first.was_reconciled);
    assert_eq!(fs::read_link(first.dosdevices.join("w:")).unwrap(), repo);

    let log_after_first = fs::read_to_string(&log_file).unwrap();
    assert!(log_after_first.contains("mscoree,mshtml=|UNSET|UNSET|wineboot --init"));
    assert!(log_after_first.contains("winecfg -v win10"));
    assert!(log_after_first.contains("ShowCrashDialog"));
    assert!(log_after_first.contains("DllOverrides"));
    assert!(log_after_first.contains(r"HKCU\Software\Demo"));

    // 2. Second identical run is a pure no-op (zero extra runner calls)
    let calls_before_noop = log_after_first.lines().count();
    let second = manager
        .ensure_ready(&ProvisionRequest {
            config: &cfg,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: dlls.clone(),
            registry: reg.clone(),
            reinstall: false,
        })
        .unwrap();
    assert!(!second.was_created);
    assert!(!second.was_reconciled);
    assert_eq!(
        fs::read_to_string(&log_file).unwrap().lines().count(),
        calls_before_noop
    );

    // 3. Safe drift (win10 -> win11) reconciles in place without re-booting
    let mut cfg_win11 = cfg;
    cfg_win11.windows.version = WindowsVersion::Win11;
    let third = manager
        .ensure_ready(&ProvisionRequest {
            config: &cfg_win11,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: dlls,
            registry: reg,
            reinstall: false,
        })
        .unwrap();
    assert!(!third.was_created);
    assert!(third.was_reconciled);
    assert_eq!(third.state.windows_version, WindowsVersion::Win11);
    let info = manager.inspect("demo-env").unwrap();
    assert_eq!(info.registered_windows_version.as_deref(), Some("win11"));
    assert!(info.healthy);
}

#[test]
fn prefix_lifecycle_blocks_breaking_drift_until_reinstall() {
    let tmp = TempDir::new().unwrap();
    let (_repo, cfg) = setup_demo_repo(&tmp);
    let log_file = tmp.path().join("calls.log");
    let runner = make_fake_wine_runner(&tmp.path().join("fake-wine"), &log_file);
    let manager = PrefixManager::new(tmp.path().join("prefixes"), true);

    manager
        .ensure_ready(&ProvisionRequest {
            config: &cfg,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            registry: Vec::new(),
            reinstall: false,
        })
        .unwrap();

    // Breaking drift (win64 -> win32) fails cleanly unless --reinstall is set
    let mut cfg_win32 = cfg;
    cfg_win32.windows.arch = WindowsArch::Win32;
    let drift_err = manager
        .ensure_ready(&ProvisionRequest {
            config: &cfg_win32,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            registry: Vec::new(),
            reinstall: false,
        })
        .unwrap_err();
    assert_eq!(drift_err.exit_code(), exit_codes::CONFIG_OR_CLI);
    assert!(matches!(drift_err, WinesmithError::PrefixDrift { .. }));

    // With reinstall = true, prefix rebuilds cleanly to win32
    let rebuilt = manager
        .ensure_ready(&ProvisionRequest {
            config: &cfg_win32,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            registry: Vec::new(),
            reinstall: true,
        })
        .unwrap();
    assert!(rebuilt.was_created);
    assert_eq!(rebuilt.state.windows_arch, WindowsArch::Win32);
}

#[test]
fn proton_prefix_boots_under_pfx_subdirectory_and_env_prune_respects_rules() {
    let tmp = TempDir::new().unwrap();
    let steam_root = tmp.path().join("steam");
    let log_file = tmp.path().join("proton.log");
    let proton = make_fake_proton_runner(&tmp.path().join("proton9"), &steam_root, &log_file);
    let manager = PrefixManager::new(tmp.path().join("prefixes"), true);

    // Isolated project whose directory we later delete to verify `env prune`
    let ephemeral_repo = tmp.path().join("ephemeral-repo");
    fs::create_dir_all(&ephemeral_repo).unwrap();
    fs::write(
        ephemeral_repo.join("winesmith.toml"),
        "[project]\nname = \"ephemeral\"\n[prefix]\nmode = \"isolated\"\n",
    )
    .unwrap();
    let cfg_iso = load(&LoadOptions {
        cwd: ephemeral_repo.clone(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap();

    let prepared = manager
        .ensure_ready(&ProvisionRequest {
            config: &cfg_iso,
            runner: &proton,
            symlinks: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            registry: Vec::new(),
            reinstall: false,
        })
        .unwrap();
    assert!(prepared.drive_c.ends_with("pfx/drive_c"));
    assert!(prepared.drive_c.is_dir());

    // Add a healthy shared prefix (MUST NEVER be pruned) and a broken dir (MUST be pruned)
    let healthy_shared = tmp.path().join("prefixes/healthy-shared");
    fs::create_dir_all(healthy_shared.join("drive_c")).unwrap();
    let mut shared_state = prepared.state.clone();
    shared_state.name = "healthy-shared".to_string();
    shared_state.mode = winesmith::config::schema::PrefixMode::Shared;
    shared_state.runner_is_proton = false;
    shared_state.project_root = None;
    shared_state.save(&healthy_shared).unwrap();

    let broken_dir = tmp.path().join("prefixes/incomplete-broken");
    fs::create_dir_all(&broken_dir).unwrap();

    // Delete the isolated project folder
    fs::remove_dir_all(&ephemeral_repo).unwrap();

    // Dry run identifies both broken and orphaned isolated prefix without deleting
    let dry = manager.prune(true).unwrap();
    assert_eq!(dry.len(), 2);
    assert!(dry.iter().all(|c| !c.removed));
    assert!(broken_dir.exists());
    assert!(prepared.location.dir.exists());

    // Actual prune deletes both while preserving healthy-shared
    let pruned = manager.prune(false).unwrap();
    assert_eq!(pruned.len(), 2);
    assert!(pruned.iter().all(|c| c.removed));
    assert!(!broken_dir.exists());
    assert!(!prepared.location.dir.exists());
    assert!(healthy_shared.exists());
    assert!(PrefixState::load(&healthy_shared).unwrap().is_some());
}

#[test]
fn cli_env_subcommands_list_inspect_path_prune_and_rm() {
    let tmp = TempDir::new().unwrap();
    let data_home = tmp.path().join("data");
    let prefixes_dir = data_home.join("winesmith/prefixes");
    let demo_dir = prefixes_dir.join("demo-win10");
    fs::create_dir_all(demo_dir.join("drive_c")).unwrap();

    let state = PrefixState::from_desired(&winesmith::prefix::state::DesiredPrefixSpec {
        name: "demo-win10".to_string(),
        mode: winesmith::config::schema::PrefixMode::Shared,
        project_root: None,
        runner_id: "kron4ek-10.0-staging-amd64-wow64".to_string(),
        runner_kind: RunnerKind::Kron4ek,
        runner_is_proton: false,
        windows_version: WindowsVersion::Win10,
        windows_arch: WindowsArch::Win64,
        mounts: BTreeMap::new(),
        symlinks: BTreeMap::new(),
        dll_overrides: BTreeMap::new(),
        registry: Vec::new(),
    });
    state.save(&demo_dir).unwrap();

    // env list --json
    let list_out = assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .env("XDG_DATA_HOME", &data_home)
        .args(["env", "list", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let list_json: serde_json::Value = serde_json::from_slice(&list_out).unwrap();
    assert_eq!(list_json.as_array().unwrap().len(), 1);
    assert_eq!(list_json[0]["name"], "demo-win10");
    assert_eq!(list_json[0]["healthy"], true);

    // env inspect demo-win10 --json
    let inspect_out = assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .env("XDG_DATA_HOME", &data_home)
        .args(["env", "inspect", "demo-win10", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let inspect_json: serde_json::Value = serde_json::from_slice(&inspect_out).unwrap();
    assert_eq!(inspect_json["name"], "demo-win10");
    assert_eq!(inspect_json["state"]["windows_version"], "win10");

    // env path demo-win10
    let path_out = assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .env("XDG_DATA_HOME", &data_home)
        .args(["env", "path", "demo-win10"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    assert_eq!(
        String::from_utf8(path_out).unwrap().trim(),
        demo_dir.display().to_string()
    );

    // env rm demo-win10
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .env("XDG_DATA_HOME", &data_home)
        .args(["env", "rm", "demo-win10"])
        .assert()
        .success();
    assert!(!demo_dir.exists());
}
