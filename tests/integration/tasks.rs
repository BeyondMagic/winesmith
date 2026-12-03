use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use tempfile::TempDir;
use winesmith::error::exit_codes;

fn write_executable(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();
}

/// Fake Wine runner that captures every executed `.cmd` script and honors `FAKE_EXIT_CODE`.
fn create_fake_wine_dir(dir: &Path, cap: &Path) {
    let wine_bin = dir.join("bin/wine");
    let wineserver_bin = dir.join("bin/wineserver");

    let wine_script = format!(
        r#"#!/bin/sh
set -eu
mkdir -p "$WINEPREFIX/drive_c" "$WINEPREFIX/dosdevices" "{cap}"
if [ "$1" = "cmd.exe" ] && [ -n "${{3:-}}" ]; then
  rel=$(printf '%s' "$3" | sed 's|^C:\\||; s|\\|/|g')
  if [ -f "$WINEPREFIX/drive_c/$rel" ]; then
    printf '===WRAPPER===\n' >> "{cap}/wrappers.log"
    cat "$WINEPREFIX/drive_c/$rel" >> "{cap}/wrappers.log"
    printf '\n' >> "{cap}/wrappers.log"
    if grep -q 'EXIT_42_NOW' "$WINEPREFIX/drive_c/$rel"; then
      exit 42
    fi
  fi
fi
exit 0
"#,
        cap = cap.display()
    );

    let server_script = "#!/bin/sh\nexit 0\n";
    write_executable(&wine_bin, &wine_script);
    write_executable(&wineserver_bin, server_script);
}

fn run_cli(repo: &Path, tmp: &Path, args: &[&str]) -> std::process::Output {
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .current_dir(repo)
        .env("XDG_DATA_HOME", tmp.join("xdg-data"))
        .env("XDG_CACHE_HOME", tmp.join("xdg-cache"))
        .env("XDG_CONFIG_HOME", tmp.join("xdg-config"))
        .args(args)
        .output()
        .unwrap()
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn cli_run_executes_hybrid_dag_with_cli_var_overrides_cwd_env_and_winpath() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    let cap = tmp.path().join("cap");
    let fake_wine = tmp.path().join("fake-wine");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src/App.csproj"), "<Project/>").unwrap();
    create_fake_wine_dir(&fake_wine, &cap);

    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "hybrid-demo"

[windows]
version = "win10"
arch = "win64"

[runner]
kind = "system"
path = "{wine}"

[mounts]
w = "."

[vars]
config = "Debug"
profile = false
project = "src/App.csproj"

[tasks.build]
description = "Build in Wine"
cwd = "src"
env = {{ BUILD_CFG = "{{{{ config }}}}" }}
run = "dotnet build {{{{ winpath(project) }}}} -c {{{{ config }}}}{{% if profile %}} -p:Profile=true{{% endif %}}"

[tasks.package]
description = "Multi-step Wine + Host packaging"
depends = ["build"]
env = {{ PKG_STAGE = "final" }}
steps = [
  {{ wine = "iscc.exe setup.iss /DConfig={{{{ config }}}}" }},
  {{ host = "printf '%s|%s|%s' \"$PKG_STAGE\" \"{{{{ config }}}}\" \"$WINESMITH_PREFIX_DRIVE_C\" > packaged.txt" }}
]
"#,
            wine = fake_wine.display()
        ),
    )
    .unwrap();

    let out = run_cli(
        &repo,
        tmp.path(),
        &["run", "package", "config=Release", "profile=true"],
    );
    assert!(
        out.status.success(),
        "run stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let wrappers = fs::read_to_string(cap.join("wrappers.log")).unwrap();
    let build_pos = wrappers
        .find(r"dotnet build W:\src\App.csproj -c Release -p:Profile=true")
        .expect("build command missing from captured wrappers");
    let pkg_pos = wrappers
        .find("iscc.exe setup.iss /DConfig=Release")
        .expect("package wine step missing from captured wrappers");
    assert!(
        build_pos < pkg_pos,
        "dependency `build` must run before `package`"
    );
    assert!(wrappers.contains(r#"set "BUILD_CFG=Release""#));
    assert!(wrappers.contains(r#"cd /d "W:\src""#));

    let packaged = fs::read_to_string(repo.join("packaged.txt")).unwrap();
    assert!(packaged.starts_with("final|Release|"));
    assert!(packaged.contains("drive_c"));
}

#[test]
fn cli_run_host_only_task_skips_runner_download_and_prefix_creation() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(repo.join("build-out")).unwrap();
    fs::write(repo.join("build-out/artifact.bin"), b"old").unwrap();

    // Runner points to a nonexistent kron4ek tag that would fail if runner resolution ran
    fs::write(
        repo.join("winesmith.toml"),
        r#"
[project]
name = "host-only-demo"

[runner]
kind = "kron4ek"
version = "99.99-nonexistent-tag"

[tasks.clean]
description = "Delete build outputs on host"
host = "rm -rf build-out && printf '%s' \"$WINESMITH_PREFIX_DRIVE_C\" > lexical-drive-c.txt"
"#,
    )
    .unwrap();

    let out = run_cli(&repo, tmp.path(), &["run", "clean"]);
    assert!(
        out.status.success(),
        "clean stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(!repo.join("build-out").exists());
    let drive_c_str = fs::read_to_string(repo.join("lexical-drive-c.txt")).unwrap();
    assert!(drive_c_str.ends_with("drive_c"));
    assert!(
        !tmp.path().join("xdg-data/winesmith/prefixes").exists(),
        "pure-host task must not initialize any Wine prefix directory"
    );
}

#[test]
fn cli_run_forbid_running_blocks_with_exit_code_4_while_process_is_active() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();

    let sentinel = format!("winesmith_guard_sentinel_{}", std::process::id());
    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "guard-demo"

[tasks.install]
forbid_running = ["{sentinel}"]
host = "printf 'installed' > ran.txt"
"#
        ),
    )
    .unwrap();

    // Launch a live background process whose executable filename carries the sentinel `.exe`
    let dummy_exe = tmp.path().join(format!("{sentinel}.exe"));
    write_executable(&dummy_exe, "#!/bin/sh\nwhile true; do sleep 1; done\n");
    let child = Command::new(&dummy_exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let guard = ChildGuard(child);

    let blocked = run_cli(&repo, tmp.path(), &["run", "install"]);
    assert_eq!(
        blocked.status.code(),
        Some(i32::from(exit_codes::GUARD_BLOCKED)),
        "expected exit code 4, stderr: {}",
        String::from_utf8_lossy(&blocked.stderr)
    );
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("forbid_running"));
    assert!(
        !repo.join("ran.txt").exists(),
        "guarded task step must not execute when blocked"
    );

    // Stop the conflicting process and verify the task now succeeds
    drop(guard);

    let allowed = run_cli(&repo, tmp.path(), &["run", "install"]);
    assert!(
        allowed.status.success(),
        "allowed stderr: {}",
        String::from_utf8_lossy(&allowed.stderr)
    );
    assert_eq!(
        fs::read_to_string(repo.join("ran.txt")).unwrap(),
        "installed"
    );
}

#[test]
fn cli_run_all_targets_executes_matrix_and_fails_fast_with_exact_exit_code() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    let cap = tmp.path().join("cap");
    let fake_wine = tmp.path().join("fake-wine");
    fs::create_dir_all(&repo).unwrap();
    create_fake_wine_dir(&fake_wine, &cap);

    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "matrix-run-demo"

[runner]
kind = "system"
path = "{wine}"

[targets.t1_win10]
windows = {{ version = "win10", arch = "win64" }}
vars = {{ should_fail = true }}

[targets.t2_win7]
windows = {{ version = "win7", arch = "win32" }}
vars = {{ should_fail = false }}

[tasks.record]
host = "printf '%s:%s:%s\n' \"{{{{ target }}}}\" \"{{{{ windows_version }}}}\" \"{{{{ windows_arch }}}}\" >> matrix.log"

[tasks.failfast]
steps = [
  {{ wine = "{{% if should_fail %}}EXIT_42_NOW{{% else %}}echo ok{{% endif %}}" }},
  {{ host = "printf '%s\n' \"{{{{ target }}}}\" >> failfast.log" }}
]
"#,
            wine = fake_wine.display()
        ),
    )
    .unwrap();

    // 1. Matrix execution runs every declared target in deterministic order
    let out = run_cli(&repo, tmp.path(), &["run", "record", "--all-targets"]);
    assert!(
        out.status.success(),
        "record stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let log = fs::read_to_string(repo.join("matrix.log")).unwrap();
    assert_eq!(log, "t1_win10:win10:win64\nt2_win7:win7:win32\n");

    // 2. Fail-fast stops on target #1 failure and propagates exact exit code 42
    let fail = run_cli(&repo, tmp.path(), &["run", "failfast", "--all-targets"]);
    assert_eq!(fail.status.code(), Some(42));
    assert!(
        !repo.join("failfast.log").exists(),
        "fail-fast must abort before running target #2"
    );
}
