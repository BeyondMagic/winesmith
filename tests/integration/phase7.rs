use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;
use winesmith::error::exit_codes;
use winesmith::runner::is_executable_file;

fn write_executable(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();
}

fn run_cli(cwd: &Path, tmp: &Path, args: &[&str]) -> std::process::Output {
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .current_dir(cwd)
        .env("XDG_DATA_HOME", tmp.join("xdg-data"))
        .env("XDG_CACHE_HOME", tmp.join("xdg-cache"))
        .env("XDG_CONFIG_HOME", tmp.join("xdg-config"))
        .args(args)
        .output()
        .unwrap()
}

fn find_host_nu() -> Option<std::path::PathBuf> {
    let path_env = std::env::var_os("PATH")?;
    std::env::split_paths(&path_env)
        .map(|d| d.join("nu"))
        .find(|p| is_executable_file(p))
}

#[test]
fn cli_init_scaffolds_templates_protects_overwrite_and_updates_gitignore() {
    let tmp = TempDir::new().unwrap();

    // 1. Directory with existing .gitignore
    let repo_with_git = tmp.path().join("my-dotnet-mod");
    fs::create_dir_all(&repo_with_git).unwrap();
    fs::write(repo_with_git.join(".gitignore"), "target/\n").unwrap();

    let out = run_cli(
        &repo_with_git,
        tmp.path(),
        &["init", "--template", "dotnet"],
    );
    assert!(
        out.status.success(),
        "init stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let manifest = fs::read_to_string(repo_with_git.join("winesmith.toml")).unwrap();
    assert!(manifest.contains("name = \"my-dotnet-mod\""));
    assert!(manifest.contains("[toolchains.dotnet]"));
    let gitignore = fs::read_to_string(repo_with_git.join(".gitignore")).unwrap();
    assert!(
        gitignore
            .lines()
            .any(|l| l.trim() == "winesmith.local.toml")
    );

    // 2. Refuses overwrite without --force (exit code 2)
    let conflict = run_cli(&repo_with_git, tmp.path(), &["init"]);
    assert_eq!(
        conflict.status.code(),
        Some(i32::from(exit_codes::CONFIG_OR_CLI))
    );

    // 3. Overwrites with --force and does NOT duplicate .gitignore entry
    let forced = run_cli(
        &repo_with_git,
        tmp.path(),
        &["init", "--template", "packaging", "--force"],
    );
    assert!(forced.status.success());
    let manifest2 = fs::read_to_string(repo_with_git.join("winesmith.toml")).unwrap();
    assert!(manifest2.contains("[toolchains.inno]"));
    let gitignore2 = fs::read_to_string(repo_with_git.join(".gitignore")).unwrap();
    assert_eq!(
        gitignore2
            .lines()
            .filter(|l| l.trim() == "winesmith.local.toml")
            .count(),
        1
    );

    // 4. Directory without .gitignore does not create an unsolicited .gitignore
    let repo_no_git = tmp.path().join("py-tool");
    fs::create_dir_all(&repo_no_git).unwrap();
    let py_out = run_cli(&repo_no_git, tmp.path(), &["init", "--template", "python"]);
    assert!(py_out.status.success());
    assert!(repo_no_git.join("winesmith.toml").is_file());
    assert!(!repo_no_git.join(".gitignore").exists());
}

#[test]
fn cli_doctor_json_reports_ok_and_fail_statuses_with_correct_exit_codes() {
    let tmp = TempDir::new().unwrap();
    let empty_dir = tmp.path().join("no-manifest");
    fs::create_dir_all(&empty_dir).unwrap();

    // 1. Outside a project directory: exits 0 with valid JSON (`ok: true`)
    let host_out = run_cli(&empty_dir, tmp.path(), &["doctor", "--json"]);
    assert!(
        host_out.status.success(),
        "doctor host stderr: {}",
        String::from_utf8_lossy(&host_out.stderr)
    );
    let host_json: serde_json::Value = serde_json::from_slice(&host_out.stdout).unwrap();
    assert_eq!(host_json["ok"], true);
    assert!(host_json["manifest_path"].is_null());

    // 2. Inside a healthy project with a fake Wine runner and provisioned prefix
    let repo = tmp.path().join("healthy-proj");
    fs::create_dir_all(&repo).unwrap();
    let fake_wine = tmp.path().join("fake-wine");
    write_executable(
        &fake_wine.join("bin/wine"),
        "#!/bin/sh\nmkdir -p \"$WINEPREFIX/drive_c\" \"$WINEPREFIX/dosdevices\"\nexit 0\n",
    );
    write_executable(&fake_wine.join("bin/wineserver"), "#!/bin/sh\nexit 0\n");

    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "doctor-demo"

[windows]
version = "win10"
arch = "win64"

[runner]
kind = "system"
path = "{}"
"#,
            fake_wine.display()
        ),
    )
    .unwrap();

    let setup_out = run_cli(&repo, tmp.path(), &["setup"]);
    assert!(setup_out.status.success());

    let healthy_out = run_cli(&repo, tmp.path(), &["doctor", "--json"]);
    assert!(
        healthy_out.status.success(),
        "healthy doctor stdout: {}",
        String::from_utf8_lossy(&healthy_out.stdout)
    );
    let healthy_json: serde_json::Value = serde_json::from_slice(&healthy_out.stdout).unwrap();
    assert_eq!(healthy_json["ok"], true);

    // 3. Broken symlink target + missing runner causes exit 1 with clean structured JSON (`ok: false`)
    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "doctor-demo"

[windows]
version = "win10"
arch = "win64"

[runner]
kind = "system"
path = "{}"

[symlinks]
"users/dev/MissingLink" = "/nonexistent/winesmith-doctor-target"
"#,
            fake_wine.display()
        ),
    )
    .unwrap();

    let broken_out = run_cli(&repo, tmp.path(), &["doctor", "--json"]);
    assert_eq!(broken_out.status.code(), Some(1));
    assert!(
        broken_out.stderr.is_empty(),
        "doctor --json must keep stderr clean on failures"
    );
    let broken_json: serde_json::Value = serde_json::from_slice(&broken_out.stdout).unwrap();
    assert_eq!(broken_json["ok"], false);
    assert!(
        broken_json["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["status"] == "fail" && c["category"] == "symlinks")
    );
}

#[test]
fn cli_complete_returns_fast_json_inside_and_outside_projects() {
    let tmp = TempDir::new().unwrap();
    let empty_dir = tmp.path().join("outside");
    fs::create_dir_all(&empty_dir).unwrap();

    // Outside any manifest: returns `[]` with exit code 0
    for kind in ["tasks", "task-vars", "targets"] {
        let out = run_cli(&empty_dir, tmp.path(), &["__complete", kind]);
        assert!(out.status.success());
        let arr: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(arr, serde_json::json!([]));
    }

    // Inside a project with tasks, vars, targets, and a provisioned prefix
    let repo = tmp.path().join("project");
    fs::create_dir_all(&repo).unwrap();
    let fake_wine = tmp.path().join("fake-wine");
    write_executable(
        &fake_wine.join("bin/wine"),
        "#!/bin/sh\nmkdir -p \"$WINEPREFIX/drive_c\" \"$WINEPREFIX/dosdevices\"\nexit 0\n",
    );
    write_executable(&fake_wine.join("bin/wineserver"), "#!/bin/sh\nexit 0\n");

    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "comp-demo"

[runner]
kind = "system"
path = "{}"

[prefix]
mode = "shared"
name = "comp-prefix"

[vars]
config = "Release"

[targets.win7-x86]
windows = {{ version = "win7", arch = "win32" }}

[tasks.build]
description = "Compile release binary"
host = "echo ok"
"#,
            fake_wine.display()
        ),
    )
    .unwrap();

    assert!(run_cli(&repo, tmp.path(), &["setup"]).status.success());

    let tasks: serde_json::Value =
        serde_json::from_slice(&run_cli(&repo, tmp.path(), &["__complete", "tasks"]).stdout)
            .unwrap();
    assert_eq!(tasks[0]["value"], "build");
    assert_eq!(tasks[0]["description"], "Compile release binary");

    let vars: serde_json::Value =
        serde_json::from_slice(&run_cli(&repo, tmp.path(), &["__complete", "task-vars"]).stdout)
            .unwrap();
    assert_eq!(vars[0]["value"], "config=");

    let targets: serde_json::Value =
        serde_json::from_slice(&run_cli(&repo, tmp.path(), &["__complete", "targets"]).stdout)
            .unwrap();
    assert_eq!(targets[0]["value"], "win7-x86");
    assert!(targets[0]["description"].as_str().unwrap().contains("win7"));

    let envs: serde_json::Value =
        serde_json::from_slice(&run_cli(&repo, tmp.path(), &["__complete", "envs"]).stdout)
            .unwrap();
    assert!(
        envs.as_array()
            .unwrap()
            .iter()
            .any(|e| e["value"] == "comp-prefix")
    );

    let toolchains: serde_json::Value =
        serde_json::from_slice(&run_cli(&repo, tmp.path(), &["__complete", "toolchains"]).stdout)
            .unwrap();
    assert_eq!(toolchains.as_array().unwrap().len(), 4);
}

#[test]
fn cli_completions_install_and_live_nushell_validation() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("nu-proj");
    fs::create_dir_all(&repo).unwrap();
    fs::write(
        repo.join("winesmith.toml"),
        r#"
[project]
name = "nu-live-demo"

[tasks.build]
description = "Build demo"
host = "echo ok"

[tasks.clean]
description = "Clean demo"
host = "echo clean"
"#,
    )
    .unwrap();

    // 1. Default `completions install nu` writes to `$XDG_CONFIG_HOME/nushell/autoload/winesmith.nu`
    let install_out = run_cli(&repo, tmp.path(), &["completions", "install", "nu"]);
    assert!(
        install_out.status.success(),
        "install stderr: {}",
        String::from_utf8_lossy(&install_out.stderr)
    );
    let autoload_file = tmp.path().join("xdg-config/nushell/autoload/winesmith.nu");
    assert!(autoload_file.is_file());

    // 2. Explicit `--path` override writes to custom destination
    let custom_nu = tmp.path().join("custom/winesmith.nu");
    let custom_out = run_cli(
        &repo,
        tmp.path(),
        &[
            "completions",
            "install",
            "nu",
            "--path",
            custom_nu.to_str().unwrap(),
        ],
    );
    assert!(custom_out.status.success());
    assert!(custom_nu.is_file());

    // 3. Live Nushell validation when `nu` is installed on host
    let Some(nu_bin) = find_host_nu() else {
        return;
    };

    let bin_dir = assert_cmd::cargo::cargo_bin!("winesmith")
        .parent()
        .unwrap()
        .to_path_buf();
    let inherited_path = std::env::var("PATH").unwrap_or_default();
    let nu_path = format!("{}:{inherited_path}", bin_dir.display());

    // Source script and exercise `@structured [--json] { from json }` pipelines natively in Nushell
    let nu_script = format!(
        r#"
source '{}'
let t = (winesmith tasks | where name == "build" | length)
let c = (winesmith config | get project_name)
let d = (winesmith doctor | get ok)
let e = (winesmith env list | length)
let r = (winesmith runner list | length)
print $"($t)|($c)|($d)|($e)|($r)"
"#,
        autoload_file.display()
    );
    let nu_out = Command::new(&nu_bin)
        .current_dir(&repo)
        .env("PATH", &nu_path)
        .env("XDG_DATA_HOME", tmp.path().join("xdg-data"))
        .env("XDG_CACHE_HOME", tmp.path().join("xdg-cache"))
        .env("XDG_CONFIG_HOME", tmp.path().join("xdg-config"))
        .args(["--commands", &nu_script])
        .output()
        .unwrap();
    assert!(
        nu_out.status.success(),
        "live nu stderr: {}",
        String::from_utf8_lossy(&nu_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&nu_out.stdout).trim(),
        "1|nu-live-demo|true|0|0"
    );

    // Verify `extern --strict` rejects short flags at Nushell parse time
    let strict_script = format!(
        "source '{}'; winesmith setup -t win10",
        autoload_file.display()
    );
    let strict_out = Command::new(&nu_bin)
        .current_dir(&repo)
        .env("PATH", &nu_path)
        .args(["--commands", &strict_script])
        .output()
        .unwrap();
    assert!(
        !strict_out.status.success(),
        "extern --strict must reject short flag `-t` in Nushell"
    );
}
