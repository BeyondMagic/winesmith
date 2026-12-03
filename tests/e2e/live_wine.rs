use std::fs;
use std::path::Path;

use tempfile::TempDir;

fn run_winesmith(cwd: &Path, xdg_root: &Path, args: &[&str]) -> std::process::Output {
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .current_dir(cwd)
        .env("XDG_DATA_HOME", xdg_root.join("data"))
        .env("XDG_CACHE_HOME", xdg_root.join("cache"))
        .env("XDG_CONFIG_HOME", xdg_root.join("config"))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .args(args)
        .output()
        .unwrap()
}

/// Verifies live headless Wine prefix provisioning, Windows registry version switching
/// (`win7` -> 6.1.7601 and `win11` -> 10.0.22000), `exec`, and `doctor --json` against host Wine.
#[test]
#[ignore = "requires live host Wine binary; run with `cargo test --test e2e -- --ignored`"]
fn e2e_system_wine_win7_and_win11_headless_execution() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();

    fs::write(
        repo.join("winesmith.toml"),
        r#"
[project]
name = "e2e-ver-test"

[windows]
version = "win10"
arch = "win64"
display = "none"
wineserver_persist_secs = 0

[runner]
kind = "system"

[prefix]
mode = "isolated"

[targets.win7]
windows = { version = "win7", arch = "win64" }

[targets.win11]
windows = { version = "win11", arch = "win64" }
"#,
    )
    .unwrap();

    // 1. Provision & verify Windows 7 (6.1.7601)
    let setup_win7 = run_winesmith(&repo, tmp.path(), &["setup", "--target", "win7"]);
    assert!(
        setup_win7.status.success(),
        "setup win7 stderr: {}",
        String::from_utf8_lossy(&setup_win7.stderr)
    );
    let ver_win7 = run_winesmith(
        &repo,
        tmp.path(),
        &["exec", "--target", "win7", "--", "cmd", "/c", "ver"],
    );
    assert!(
        ver_win7.status.success(),
        "ver win7 stderr: {}",
        String::from_utf8_lossy(&ver_win7.stderr)
    );
    let out_win7 = String::from_utf8_lossy(&ver_win7.stdout);
    assert!(
        out_win7.contains("6.1.7601"),
        "expected Windows 7 version 6.1.7601, got: {out_win7}"
    );

    // 2. Provision & verify Windows 11 (10.0.22000)
    let setup_win11 = run_winesmith(&repo, tmp.path(), &["setup", "--target", "win11"]);
    assert!(
        setup_win11.status.success(),
        "setup win11 stderr: {}",
        String::from_utf8_lossy(&setup_win11.stderr)
    );
    let ver_win11 = run_winesmith(
        &repo,
        tmp.path(),
        &["exec", "--target", "win11", "--", "cmd", "/c", "ver"],
    );
    assert!(
        ver_win11.status.success(),
        "ver win11 stderr: {}",
        String::from_utf8_lossy(&ver_win11.stderr)
    );
    let out_win11 = String::from_utf8_lossy(&ver_win11.stdout);
    assert!(
        out_win11.contains("10.0.22000"),
        "expected Windows 11 version 10.0.22000, got: {out_win11}"
    );

    // 3. `winesmith doctor --target win11 --json` reports ok=true
    let doc = run_winesmith(
        &repo,
        tmp.path(),
        &["doctor", "--target", "win11", "--json"],
    );
    assert!(
        doc.status.success(),
        "doctor stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&doc.stdout),
        String::from_utf8_lossy(&doc.stderr)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&doc.stdout).unwrap();
    assert_eq!(parsed["ok"], true);
}

/// Verifies a real hybrid Wine + Host task DAG using mounted `W:\` drive and `winpath(...)`.
#[test]
#[ignore = "requires live host Wine binary; run with `cargo test --test e2e -- --ignored`"]
fn e2e_hybrid_task_runner_with_live_wine_and_mounts() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src/input.txt"), "hello-from-linux").unwrap();

    fs::write(
        repo.join("winesmith.toml"),
        r#"
[project]
name = "e2e-hybrid"

[windows]
version = "win10"
arch = "win64"
display = "none"
wineserver_persist_secs = 0

[runner]
kind = "system"

[prefix]
mode = "isolated"

[mounts]
w = "."

[vars]
src_file = "src/input.txt"
out_file = "out/wine-copy.txt"

[tasks.prepare]
host = "mkdir -p out"

[tasks.build]
depends = ["prepare"]
steps = [
  { wine = "cmd /c type {{ winpath(src_file) }} > {{ winpath(out_file) }}" },
  { host = "tr -d '\\r\\n' < out/wine-copy.txt > out/verified.txt" }
]
"#,
    )
    .unwrap();

    let out = run_winesmith(&repo, tmp.path(), &["run", "build"]);
    assert!(
        out.status.success(),
        "run build stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        fs::read_to_string(repo.join("out/verified.txt")).unwrap(),
        "hello-from-linux"
    );
}

/// Downloads the pinned default Kron4ek Wine 10 WoW64 runner over HTTPS, verifies checksums,
/// boots a headless `win10` prefix, runs `cmd /c ver`, and validates `--locked` mode.
#[test]
#[ignore = "downloads Kron4ek Wine over network; run with `cargo test --test e2e -- --ignored`"]
fn e2e_kron4ek_portable_download_and_headless_ver() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();

    fs::write(
        repo.join("winesmith.toml"),
        r#"
[project]
name = "e2e-kron4ek"

[windows]
version = "win10"
arch = "win64"
display = "none"
wineserver_persist_secs = 0

[prefix]
mode = "isolated"
"#,
    )
    .unwrap();

    let setup = run_winesmith(&repo, tmp.path(), &["setup"]);
    assert!(
        setup.status.success(),
        "kron4ek setup stderr: {}",
        String::from_utf8_lossy(&setup.stderr)
    );
    assert!(repo.join("winesmith.lock").is_file());

    let locked = run_winesmith(&repo, tmp.path(), &["setup", "--locked"]);
    assert!(
        locked.status.success(),
        "kron4ek locked setup stderr: {}",
        String::from_utf8_lossy(&locked.stderr)
    );

    let ver = run_winesmith(&repo, tmp.path(), &["exec", "--", "cmd", "/c", "ver"]);
    assert!(ver.status.success());
    assert!(String::from_utf8_lossy(&ver.stdout).contains("10.0."));
}
