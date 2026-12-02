use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use tempfile::TempDir;
use winesmith::config::schema::{
    DEFAULT_KRON4EK_VERSION, DEFAULT_WINESERVER_PERSIST_SECS, DisplayMode, PrefixMode, RunnerKind,
    RunnerSection, WindowsArch, WindowsVersion,
};
use winesmith::config::{CliOverrides, LoadOptions, discover_manifest, load};
use winesmith::error::{WinesmithError, exit_codes};

#[test]
fn minimal_manifest_uses_documented_defaults() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        "[project]\nname = \"demo\"\n",
    )
    .unwrap();

    let cfg = load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap();

    assert_eq!(cfg.project_name, "demo");
    assert_eq!(cfg.windows.version, WindowsVersion::Win10);
    assert_eq!(cfg.windows.arch, WindowsArch::Win64);
    assert_eq!(cfg.windows.display, DisplayMode::None);
    assert_eq!(
        cfg.windows.wineserver_persist_secs,
        DEFAULT_WINESERVER_PERSIST_SECS
    );
    assert_eq!(cfg.runner.kind, RunnerKind::Kron4ek);
    assert_eq!(cfg.runner.version.as_deref(), Some(DEFAULT_KRON4EK_VERSION));
    assert_eq!(cfg.prefix.mode, PrefixMode::Shared);
    assert!(cfg.local_manifest_path.is_none());
}

#[test]
fn six_layer_precedence_merges_in_strict_order() {
    let tmp = TempDir::new().unwrap();
    let user_cfg = tmp.path().join("user-config.toml");
    let project_dir = tmp.path().join("repo");
    fs::create_dir_all(&project_dir).unwrap();

    // Layer 2: user global config
    fs::write(
        &user_cfg,
        r#"
steam_root = "/opt/steam"
[windows]
version = "win7"
display = "xvfb"
[runner]
kind = "system"
[env]
FROM_USER = "1"
SHARED = "user"
[vars]
config = "UserDefault"
game_dir = "/user/game"
"#,
    )
    .unwrap();

    // Layer 3: project manifest
    fs::write(
        project_dir.join("winesmith.toml"),
        r#"
[project]
name = "layered"
[windows]
version = "win10"
[env]
SHARED = "project"
[vars]
config = "Debug"
game_dir = ""
[targets.win11-ci]
windows = { version = "win11", arch = "win64" }
vars = { config = "CI" }
"#,
    )
    .unwrap();

    // Layer 4: local gitignored override
    fs::write(
        project_dir.join("winesmith.local.toml"),
        r#"
[vars]
game_dir = "/local/ssd/game"
local_only = true
[env]
SHARED = "local"
"#,
    )
    .unwrap();

    // Layer 5: WINESMITH_* env vars
    let mut env_vars = BTreeMap::new();
    env_vars.insert("WINESMITH_DISPLAY".to_string(), "none".to_string());
    env_vars.insert("WINESMITH_VAR_CONFIG".to_string(), "EnvConfig".to_string());

    // Layer 6: CLI overrides
    let cli = CliOverrides {
        target: Some("win11-ci".to_string()),
        runner: Some("proton:Proton 9.0".to_string()),
        win: None,
        arch: Some(WindowsArch::Win32),
        display: None,
        gui: true,
        vars: vec!["config=Release".to_string(), "profile=true".to_string()],
    };

    let cfg = load(&LoadOptions {
        cwd: project_dir.clone(),
        manifest_path: None,
        user_config_path: Some(user_cfg),
        env_vars,
        cli,
    })
    .unwrap();

    assert_eq!(cfg.steam_root, Some(PathBuf::from("/opt/steam")));
    assert_eq!(cfg.windows.version, WindowsVersion::Win11); // from target
    assert_eq!(cfg.windows.arch, WindowsArch::Win32); // CLI over target
    assert_eq!(cfg.windows.display, DisplayMode::Host); // --gui over env & user
    assert_eq!(cfg.runner.kind, RunnerKind::Proton); // CLI over user system
    assert_eq!(cfg.runner.version.as_deref(), Some("Proton 9.0"));
    assert_eq!(cfg.env.get("FROM_USER").map(String::as_str), Some("1"));
    assert_eq!(cfg.env.get("SHARED").map(String::as_str), Some("local"));
    assert_eq!(
        cfg.vars.get("game_dir"),
        Some(&serde_json::json!("/local/ssd/game"))
    );
    assert_eq!(cfg.vars.get("local_only"), Some(&serde_json::json!(true)));
    assert_eq!(cfg.vars.get("config"), Some(&serde_json::json!("Release")));
    assert_eq!(cfg.vars.get("profile"), Some(&serde_json::json!(true)));
    assert!(cfg.local_manifest_path.is_some());
}

#[test]
fn switching_runner_kind_clears_stale_kron4ek_default_version() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        "[runner]\nkind = \"system\"\n",
    )
    .unwrap();

    let cfg = load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap();

    assert_eq!(cfg.runner.kind, RunnerKind::System);
    assert!(cfg.runner.version.is_none());
}

#[test]
fn discovers_manifest_upward_from_nested_directory() {
    let tmp = TempDir::new().unwrap();
    let nested = tmp.path().join("src").join("deep").join("module");
    fs::create_dir_all(&nested).unwrap();
    let manifest = tmp.path().join("winesmith.toml");
    fs::write(&manifest, "[project]\nname = \"upward\"\n").unwrap();

    assert_eq!(discover_manifest(&nested), Some(manifest));
}

#[test]
fn unknown_target_returns_config_error_with_available_targets() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        "[targets.win7-x86]\nwindows = { version = \"win7\", arch = \"win32\" }\n",
    )
    .unwrap();

    let err = load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides {
            target: Some("win98".to_string()),
            ..CliOverrides::default()
        },
    })
    .unwrap_err();

    assert_eq!(err.exit_code(), exit_codes::CONFIG_OR_CLI);
    match err {
        WinesmithError::UnknownTarget { target, help } => {
            assert_eq!(target, "win98");
            assert!(help.contains("win7-x86"));
        }
        other => panic!("expected UnknownTarget, got {other:?}"),
    }
}

#[test]
fn parses_coop_courier_parity_manifest() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        r#"
[project]
name = "CoopCourier"

[windows]
version = "win10"
arch = "win64"
display = "none"

[runner]
kind = "proton"
version = "Proton 9.0"

[prefix]
mode = "shared"
name = "neorune-net10"

[vars]
config = "Debug"
mod_name = "CoopCourier"
project = "source/CoopCourier.csproj"
game_dir = ""
game_compat_data = ""

[symlinks]
"users/steamuser/AppData/Local/Dungeons2/Saved/SaveGames" = "{{ game_compat_data }}/pfx/drive_c/users/steamuser/AppData/Local/Dungeons2/Saved/SaveGames"

[toolchains.dotnet]
version = "10.0.403"
shared_nuget_cache = true
templates = ["NeoRune.Templates"]
tools = ["NeoRune.Tool"]
post_install = [
  { host = "python3 scripts/patch-neorune.py {{ prefix_drive_c }}/users/steamuser/.dotnet/tools/.store/neorune.tool/1.0.0/neorune.tool/1.0.0/tools/net10.0/any/neorune.dll" }
]

[tasks.build]
description = "Build CoopCourier mod inside Wine"
run = "dotnet build {{ winpath(project) }} -c {{ config }} -p:NeoRuneInstall=false{% if profile %} -p:NeoRuneProfile=true{% endif %}"

[tasks.test]
description = "Run NeoRune test suite"
run = "neorune test --project {{ winpath(project) }}"

[tasks.install]
description = "Install compiled .pak files"
forbid_running = ["(?i)Dungeons.*\\.exe"]
host = "cp -r source/bin/NeoRune/Pak/. '{{ game_dir }}'"

[tasks.clean]
description = "Clean local build outputs"
host = "rm -rf source/bin source/obj"
"#,
    )
    .unwrap();

    let cfg = load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap();

    assert_eq!(cfg.project_name, "CoopCourier");
    assert_eq!(cfg.runner.kind, RunnerKind::Proton);
    assert_eq!(cfg.prefix.name.as_deref(), Some("neorune-net10"));
    assert_eq!(cfg.tasks.len(), 4);
    assert_eq!(cfg.toolchains.dotnet.as_ref().unwrap().version, "10.0.403");
}

#[test]
fn runner_spec_parser_handles_all_backends() {
    let k = RunnerSection::parse_spec("kron4ek:10.0-staging-amd64-wow64").unwrap();
    assert_eq!(k.kind, Some(RunnerKind::Kron4ek));
    assert_eq!(k.version.as_deref(), Some("10.0-staging-amd64-wow64"));

    let p_path = RunnerSection::parse_spec("proton:/opt/proton-9").unwrap();
    assert_eq!(p_path.kind, Some(RunnerKind::Proton));
    assert_eq!(p_path.path, Some(PathBuf::from("/opt/proton-9")));

    let w_path = RunnerSection::parse_spec("wine:/usr/bin/wine").unwrap();
    assert_eq!(w_path.kind, Some(RunnerKind::System));
    assert_eq!(w_path.path, Some(PathBuf::from("/usr/bin/wine")));

    let ge = RunnerSection::parse_spec("ge-proton:GE-Proton9-20").unwrap();
    assert_eq!(ge.kind, Some(RunnerKind::GeProton));
    assert_eq!(ge.version.as_deref(), Some("GE-Proton9-20"));

    assert!(RunnerSection::parse_spec("unknown:1.0").is_err());
    assert!(RunnerSection::parse_spec("wine:").is_err());
}
