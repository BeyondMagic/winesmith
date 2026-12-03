use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use tempfile::TempDir;
use winesmith::config::schema::{
    PrefixMode, RegistryEntry, RunnerKind, WindowsArch, WindowsVersion,
};
use winesmith::config::{CliOverrides, LoadOptions, load};
use winesmith::error::WinesmithError;
use winesmith::prefix::init::{format_dll_overrides, read_registered_windows_version};
use winesmith::prefix::mounts::{sync_mounts, sync_symlinks};
use winesmith::prefix::state::{DesiredPrefixSpec, PrefixState};
use winesmith::prefix::{PrefixLock, PrefixManager};

fn load_manifest_in(dir: &TempDir, content: &str) -> winesmith::config::schema::ResolvedConfig {
    fs::write(dir.path().join("winesmith.toml"), content).unwrap();
    load(&LoadOptions {
        cwd: dir.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap()
}

#[test]
fn hybrid_prefix_scoping_shares_by_spec_and_isolates_by_project() {
    let prefixes_root = TempDir::new().unwrap();
    let mgr = PrefixManager::new(prefixes_root.path().to_path_buf(), true);

    // Two distinct repositories with identical shared spec produce the exact same prefix dir
    let repo_a = TempDir::new().unwrap();
    let repo_b = TempDir::new().unwrap();
    let shared_toml =
        "[windows]\nversion = \"win10\"\n[toolchains.dotnet]\nversion = \"10.0.403\"\n";
    let cfg_a = load_manifest_in(&repo_a, shared_toml);
    let cfg_b = load_manifest_in(&repo_b, shared_toml);

    let loc_a = mgr.resolve_location(&cfg_a, "kron4ek-10.0-staging-amd64-wow64");
    let loc_b = mgr.resolve_location(&cfg_b, "kron4ek-10.0-staging-amd64-wow64");
    assert_eq!(loc_a.dir, loc_b.dir);
    assert_eq!(loc_a.mode, PrefixMode::Shared);

    // Explicit shared name overrides spec hash
    let named_repo = TempDir::new().unwrap();
    let cfg_named = load_manifest_in(
        &named_repo,
        "[prefix]\nmode = \"shared\"\nname = \"neorune-net10\"\n",
    );
    let loc_named = mgr.resolve_location(&cfg_named, "proton-9.0");
    assert_eq!(loc_named.name, "neorune-net10");
    assert_eq!(loc_named.dir, prefixes_root.path().join("neorune-net10"));

    // Isolated projects never share a prefix
    let iso_a = TempDir::new().unwrap();
    let iso_b = TempDir::new().unwrap();
    let cfg_iso_a = load_manifest_in(
        &iso_a,
        "[project]\nname = \"app\"\n[prefix]\nmode = \"isolated\"\n",
    );
    let cfg_iso_b = load_manifest_in(
        &iso_b,
        "[project]\nname = \"app\"\n[prefix]\nmode = \"isolated\"\n",
    );
    let loc_iso_a = mgr.resolve_location(&cfg_iso_a, "kron4ek-10.0");
    let loc_iso_b = mgr.resolve_location(&cfg_iso_b, "kron4ek-10.0");
    assert_ne!(loc_iso_a.dir, loc_iso_b.dir);
    assert_eq!(loc_iso_a.mode, PrefixMode::Isolated);
}

#[test]
fn state_drift_distinguishes_safe_in_place_from_breaking_structural_changes() {
    let base = DesiredPrefixSpec {
        name: "win10-shared".to_string(),
        mode: PrefixMode::Shared,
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
    };
    let state = PrefixState::from_desired(&base);
    assert!(state.detect_drift(&base).is_clean());

    // Safe in-place drift: win10 -> win11 + new registry entry
    let mut safe_update = base.clone();
    safe_update.windows_version = WindowsVersion::Win11;
    safe_update.registry.push(RegistryEntry {
        key: r"HKCU\Software\Example".to_string(),
        value: "Enabled".to_string(),
        kind: "REG_DWORD".to_string(),
        data: "1".to_string(),
    });
    let safe_drift = state.detect_drift(&safe_update);
    assert!(safe_drift.breaking_reason.is_none());
    assert!(safe_drift.windows_version_changed);
    assert!(safe_drift.registry_changed);

    // Breaking drift: win64 -> win32
    let mut arch_flip = base.clone();
    arch_flip.windows_arch = WindowsArch::Win32;
    assert!(state.detect_drift(&arch_flip).breaking_reason.is_some());

    // Breaking drift: Wine -> Proton layout
    let mut layout_flip = base;
    layout_flip.runner_is_proton = true;
    assert!(state.detect_drift(&layout_flip).breaking_reason.is_some());
}

#[test]
fn sync_mounts_creates_updates_and_removes_non_reserved_drives() {
    let tmp = TempDir::new().unwrap();
    let dosdevices = tmp.path().join("dosdevices");
    fs::create_dir_all(&dosdevices).unwrap();
    // Pre-seed reserved drives c: and z:
    std::os::unix::fs::symlink("../drive_c", dosdevices.join("c:")).unwrap();
    std::os::unix::fs::symlink("/", dosdevices.join("z:")).unwrap();

    let host_a = tmp.path().join("host-a");
    let host_b = tmp.path().join("host-b");
    fs::create_dir_all(&host_a).unwrap();
    fs::create_dir_all(&host_b).unwrap();

    let mut desired1 = BTreeMap::new();
    desired1.insert('w', host_a.clone());
    desired1.insert('x', host_b.clone());
    sync_mounts(&dosdevices, &desired1, &BTreeMap::new()).unwrap();
    assert_eq!(fs::read_link(dosdevices.join("w:")).unwrap(), host_a);
    assert_eq!(fs::read_link(dosdevices.join("x:")).unwrap(), host_b);

    // Update w: target and drop x:
    let mut desired2 = BTreeMap::new();
    desired2.insert('w', host_b.clone());
    sync_mounts(&dosdevices, &desired2, &desired1).unwrap();
    assert_eq!(fs::read_link(dosdevices.join("w:")).unwrap(), host_b);
    assert!(!dosdevices.join("x:").exists());
    // Reserved c: and z: remain untouched
    assert!(fs::symlink_metadata(dosdevices.join("c:")).is_ok());
    assert!(fs::symlink_metadata(dosdevices.join("z:")).is_ok());
}

#[test]
fn sync_symlinks_handles_empty_targets_traversal_and_conflicts() {
    let tmp = TempDir::new().unwrap();
    let drive_c = tmp.path().join("drive_c");
    let host_saves = tmp.path().join("saves");
    fs::create_dir_all(&host_saves).unwrap();

    let mut desired = BTreeMap::new();
    desired.insert("users/dev/Saves".to_string(), host_saves.clone());
    desired.insert("users/dev/OptionalEmpty".to_string(), PathBuf::new());

    let applied = sync_symlinks(&drive_c, &desired, &BTreeMap::new()).unwrap();
    assert_eq!(applied.len(), 1);
    assert_eq!(
        fs::read_link(drive_c.join("users/dev/Saves")).unwrap(),
        host_saves
    );
    assert!(!drive_c.join("users/dev/OptionalEmpty").exists());

    // Refuse traversal escaping drive_c
    let mut bad = BTreeMap::new();
    bad.insert("../escape".to_string(), host_saves.clone());
    let err = sync_symlinks(&drive_c, &bad, &BTreeMap::new()).unwrap_err();
    assert!(matches!(err, WinesmithError::PrefixProvision { .. }));

    // Refuse overwriting a real non-symlink file
    let real_file = drive_c.join("users/dev/RealFile");
    fs::write(&real_file, b"keep-me").unwrap();
    let mut conflict = BTreeMap::new();
    conflict.insert("users/dev/RealFile".to_string(), host_saves);
    let conflict_err = sync_symlinks(&drive_c, &conflict, &BTreeMap::new()).unwrap_err();
    assert!(matches!(
        conflict_err,
        WinesmithError::PrefixProvision { .. }
    ));
}

#[test]
fn parses_windows_version_from_user_reg_and_system_reg_fallback() {
    let tmp = TempDir::new().unwrap();
    let wine_pfx = tmp.path().join("wine-pfx");
    fs::create_dir_all(&wine_pfx).unwrap();
    fs::write(
        wine_pfx.join("user.reg"),
        "WINE REGISTRY Version 2\n\n[Software\\\\Wine] 1700000000\n\"Version\"=\"win11\"\n",
    )
    .unwrap();
    assert_eq!(
        read_registered_windows_version(&wine_pfx, false).as_deref(),
        Some("win11")
    );

    let proton_pfx = tmp.path().join("proton-pfx");
    fs::create_dir_all(proton_pfx.join("pfx")).unwrap();
    fs::write(
        proton_pfx.join("pfx/system.reg"),
        "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion] 1700000000\n\"CurrentBuildNumber\"=\"7601\"\n",
    )
    .unwrap();
    assert_eq!(
        read_registered_windows_version(&proton_pfx, true).as_deref(),
        Some("win7")
    );
}

#[test]
fn formats_dll_overrides_deterministically() {
    let mut map = BTreeMap::new();
    map.insert("msvcp140".to_string(), "native,builtin".to_string());
    map.insert("d3dcompiler_47".to_string(), "native".to_string());
    assert_eq!(
        format_dll_overrides(&map),
        "d3dcompiler_47=native;msvcp140=native,builtin"
    );
}

#[test]
fn advisory_prefix_lock_allows_shared_and_serializes_exclusive() {
    let tmp = TempDir::new().unwrap();
    let pfx = tmp.path().join("locked-pfx");

    // Two concurrent shared locks succeed without blocking
    let s1 = PrefixLock::acquire_shared(&pfx, true).unwrap();
    let s2 = PrefixLock::acquire_shared(&pfx, true).unwrap();
    assert!(s1.lock_path().is_file());
    drop(s1);
    drop(s2);

    // Exclusive lock blocks a second thread until dropped
    let exclusive = PrefixLock::acquire_exclusive(&pfx, true).unwrap();
    let acquired_second = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&acquired_second);
    let pfx_clone = pfx.clone();

    let handle = thread::spawn(move || {
        let _guard = PrefixLock::acquire_exclusive(&pfx_clone, true).unwrap();
        flag.store(true, Ordering::SeqCst);
    });

    thread::sleep(Duration::from_millis(40));
    assert!(!acquired_second.load(Ordering::SeqCst));
    drop(exclusive);

    handle.join().unwrap();
    assert!(acquired_second.load(Ordering::SeqCst));
}
