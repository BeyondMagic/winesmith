use std::fs;

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

fn winesmith_cmd() -> Command {
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
}

#[test]
fn help_lists_core_subcommands_and_exits_zero() {
    winesmith_cmd()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("setup"))
        .stdout(predicate::str::contains("run"))
        .stdout(predicate::str::contains("exec"))
        .stdout(predicate::str::contains("completions"))
        .stdout(predicate::str::contains("doctor"));
}

#[test]
fn config_json_outputs_valid_merged_json() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        r#"
[project]
name = "cli-test"
[windows]
version = "win10"
[vars]
config = "Debug"
[targets.win7-legacy]
windows = { version = "win7", arch = "win32" }
"#,
    )
    .unwrap();
    fs::write(
        tmp.path().join("winesmith.local.toml"),
        "[vars]\nlocal_flag = \"yes\"\n",
    )
    .unwrap();

    let output = winesmith_cmd()
        .current_dir(tmp.path())
        .env("WINESMITH_VAR_FROM_ENV", "hello")
        .args([
            "config",
            "--target",
            "win7-legacy",
            "--var",
            "config=Release",
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let parsed: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(parsed["project_name"], "cli-test");
    assert_eq!(parsed["target"], "win7-legacy");
    assert_eq!(parsed["windows"]["version"], "win7");
    assert_eq!(parsed["windows"]["arch"], "win32");
    assert_eq!(parsed["vars"]["config"], "Release");
    assert_eq!(parsed["vars"]["local_flag"], "yes");
    assert_eq!(parsed["vars"]["from_env"], "hello");
}

#[test]
fn tasks_json_outputs_declared_tasks() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        r#"
[tasks.build]
description = "Compile binary"
run = "dotnet build"

[tasks.install]
description = "Copy output"
depends = ["build"]
forbid_running = ["(?i)Game\\.exe"]
host = "cp a b"
"#,
    )
    .unwrap();

    let output = winesmith_cmd()
        .current_dir(tmp.path())
        .args(["tasks", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let rows: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let arr = rows.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["name"], "build");
    assert_eq!(arr[0]["has_guards"], false);
    assert_eq!(arr[1]["name"], "install");
    assert_eq!(arr[1]["has_guards"], true);
}

#[test]
fn invalid_toml_exits_with_code_2_and_reports_file() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        "[windows]\nversion = \"win95\"\n",
    )
    .unwrap();

    winesmith_cmd()
        .current_dir(tmp.path())
        .arg("config")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("winesmith.toml"));
}

#[test]
fn missing_manifest_exits_with_code_2() {
    let tmp = TempDir::new().unwrap();
    winesmith_cmd()
        .current_dir(tmp.path())
        .arg("config")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("winesmith.toml"));
}

#[test]
fn version_flag_outputs_package_version_and_short_flags_are_rejected() {
    winesmith_cmd()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("winesmith"));

    winesmith_cmd().arg("-h").assert().failure();
    winesmith_cmd().arg("-V").assert().failure();
}
