use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use winesmith::config::schema::{DisplayMode, PrefixMode, RunnerKind, WindowsArch, WindowsVersion};
use winesmith::config::{CliOverrides, LoadOptions, load_or_adhoc};
use winesmith::error::WinesmithError;
use winesmith::exec::display::plan_display_command;
use winesmith::exec::paths::{quote_cmd_arg, resolve_wine_cwd, translate_exec_args};
use winesmith::exec::{WineCommandBody, WrapperGuard, merge_windows_env, render_wrapper_script};
use winesmith::prefix::state::{DesiredPrefixSpec, InstalledRecipeState, PrefixState};

#[test]
fn safe_exec_path_translation_preserves_windows_flags_and_translates_paths() {
    let tmp = TempDir::new().unwrap();
    let cwd = tmp.path();
    fs::create_dir_all(cwd.join("src")).unwrap();
    fs::write(cwd.join("src/App.csproj"), "<Project/>").unwrap();

    let mut mounts = BTreeMap::new();
    mounts.insert('w', cwd.to_path_buf());

    let args: Vec<String> = [
        "dotnet",
        "build",
        "./src/App.csproj",
        "src/App.csproj",
        "-c",
        "Release",
        "/p:Configuration=Release",
        "/p:OutDir=./dist",
        "/DSource=./src",
        "/VERYSILENT",
        "--url=https://example.com/a/b",
        r"C:\dotnet\sdk",
    ]
    .into_iter()
    .map(ToOwned::to_owned)
    .collect();

    let translated = translate_exec_args(&args, cwd, &mounts, true);
    assert_eq!(translated[0], "dotnet");
    assert_eq!(translated[1], "build");
    assert_eq!(translated[2], r"W:\src\App.csproj");
    assert_eq!(translated[3], r"W:\src\App.csproj");
    assert_eq!(translated[4], "-c");
    assert_eq!(translated[5], "Release");
    assert_eq!(translated[6], "/p:Configuration=Release");
    assert_eq!(translated[7], r"/p:OutDir=W:\dist");
    assert_eq!(translated[8], r"/DSource=W:\src");
    assert_eq!(translated[9], "/VERYSILENT");
    assert_eq!(translated[10], "--url=https://example.com/a/b");
    assert_eq!(translated[11], r"C:\dotnet\sdk");

    // Command head starting with `./` is translated too (e.g. `./dist/app.exe`)
    let local_bin = vec!["./dist/app.exe".to_string(), "/c".to_string()];
    let translated_bin = translate_exec_args(&local_bin, cwd, &mounts, true);
    assert_eq!(translated_bin[0], r"W:\dist\app.exe");
    assert_eq!(translated_bin[1], "/c");

    // Disabled translation (`--no-translate-paths`) passes everything verbatim
    assert_eq!(translate_exec_args(&args, cwd, &mounts, false), args);
}

#[test]
fn resolves_wine_cwd_to_mounted_drive_or_z_fallback() {
    let mut mounts = BTreeMap::new();
    mounts.insert('w', PathBuf::from("/home/dev/proj"));

    assert_eq!(
        resolve_wine_cwd(Path::new("/home/dev/proj/sub"), &mounts),
        r"W:\sub"
    );
    assert_eq!(
        resolve_wine_cwd(Path::new("/tmp/other"), &mounts),
        r"Z:\tmp\other"
    );
}

#[test]
fn quotes_cmd_args_and_escapes_batch_percent_signs() {
    assert_eq!(quote_cmd_arg("simple"), "simple");
    assert_eq!(quote_cmd_arg(""), "\"\"");
    assert_eq!(quote_cmd_arg("hello world"), "\"hello world\"");
    assert_eq!(quote_cmd_arg("/p:A=B"), "\"/p:A=B\"");
    assert_eq!(quote_cmd_arg("100%"), "100%%");
    assert_eq!(quote_cmd_arg("say \"hi\""), "\"say \\\"hi\\\"\"");
}

#[test]
fn plans_headless_host_and_xvfb_display_modes() {
    let wine = Path::new("/opt/wine/bin/wine");
    let args = vec![
        OsString::from("cmd.exe"),
        OsString::from("/c"),
        OsString::from("ver"),
    ];

    let none_plan = plan_display_command(wine, &args, DisplayMode::None, None).unwrap();
    assert!(none_plan.clear_host_display);
    assert_eq!(none_plan.program, wine);

    let host_plan = plan_display_command(wine, &args, DisplayMode::Host, None).unwrap();
    assert!(!host_plan.clear_host_display);
    assert_eq!(host_plan.program, wine);

    // Missing xvfb-run returns DisplayError
    let missing = plan_display_command(
        wine,
        &args,
        DisplayMode::Xvfb,
        Some(&OsString::from("/nonexistent")),
    );
    assert!(matches!(missing, Err(WinesmithError::DisplayError { .. })));

    // Existing xvfb-run wraps the runner invocation with `-a --`
    let tmp = TempDir::new().unwrap();
    let fake_xvfb = tmp.path().join("xvfb-run");
    fs::write(&fake_xvfb, "#!/bin/sh\nexit 0\n").unwrap();
    let mut perms = fs::metadata(&fake_xvfb).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&fake_xvfb, perms).unwrap();

    let xvfb_plan =
        plan_display_command(wine, &args, DisplayMode::Xvfb, Some(tmp.path().as_os_str())).unwrap();
    assert_eq!(xvfb_plan.program, fake_xvfb);
    assert_eq!(xvfb_plan.args[0], "-a");
    assert_eq!(xvfb_plan.args[1], "--");
    assert_eq!(xvfb_plan.args[2], wine.as_os_str());
}

#[test]
fn renders_crlf_wrapper_scripts_and_merges_recipe_env() {
    let mut state = PrefixState::from_desired(&DesiredPrefixSpec {
        name: "test".to_string(),
        mode: PrefixMode::Shared,
        project_root: None,
        runner_id: "kron4ek".to_string(),
        runner_kind: RunnerKind::Kron4ek,
        runner_is_proton: false,
        windows_version: WindowsVersion::Win10,
        windows_arch: WindowsArch::Win64,
        mounts: BTreeMap::new(),
        symlinks: BTreeMap::new(),
        dll_overrides: BTreeMap::new(),
        registry: Vec::new(),
    });
    state.recipes.insert(
        "dotnet".to_string(),
        InstalledRecipeState {
            name: "dotnet".to_string(),
            version: "10.0.403".to_string(),
            sha256: None,
            url: None,
            path_entries: vec![r"C:\dotnet".to_string()],
            env_vars: BTreeMap::from([("DOTNET_ROOT".to_string(), r"C:\dotnet".to_string())]),
        },
    );

    let cfg_env = BTreeMap::from([("CUSTOM_PCT".to_string(), "50%".to_string())]);
    let (paths, env) = merge_windows_env(&state, &cfg_env, &BTreeMap::new(), &[]);
    assert_eq!(paths, vec![r"C:\dotnet"]);
    assert_eq!(
        env.get("DOTNET_ROOT").map(String::as_str),
        Some(r"C:\dotnet")
    );

    let script = render_wrapper_script(
        r"W:\src",
        &paths,
        &env,
        &WineCommandBody::Argv(vec!["dotnet".to_string(), "--version".to_string()]),
    );
    assert!(script.contains("@echo off\r\nsetlocal\r\n"));
    assert!(script.contains("set \"PATH=C:\\dotnet;%PATH%\"\r\n"));
    assert!(script.contains("set \"CUSTOM_PCT=50%%\"\r\n"));
    assert!(script.contains("cd /d \"W:\\src\"\r\n"));
    assert!(script.contains("dotnet --version\r\nexit /b %ERRORLEVEL%\r\n"));

    let shell_script = render_wrapper_script(
        r"W:\src",
        &paths,
        &env,
        &WineCommandBody::InteractiveShell {
            title: "winesmith shell".to_string(),
        },
    );
    assert!(!shell_script.contains("setlocal"));
    assert!(shell_script.contains("title winesmith shell\r\n"));
}

#[test]
fn wrapper_guard_generates_unique_files_and_cleans_up_on_drop() {
    let tmp = TempDir::new().unwrap();
    let drive_c = tmp.path().join("drive_c");

    let (p1, p2) = {
        let g1 = WrapperGuard::create(&drive_c, "run", "@echo off\r\n").unwrap();
        let g2 = WrapperGuard::create(&drive_c, "run", "@echo off\r\n").unwrap();
        assert_ne!(g1.host_path, g2.host_path);
        assert_ne!(g1.wine_path, g2.wine_path);
        assert!(g1.host_path.is_file());
        assert!(g2.host_path.is_file());
        (g1.host_path.clone(), g2.host_path.clone())
    };

    assert!(!p1.exists());
    assert!(!p2.exists());
}

#[test]
fn load_or_adhoc_works_without_manifest_and_rejects_target() {
    let tmp = TempDir::new().unwrap();
    let cfg = load_or_adhoc(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides {
            win: Some(WindowsVersion::Win7),
            arch: Some(WindowsArch::Win32),
            gui: true,
            ..CliOverrides::default()
        },
    })
    .unwrap();
    assert_eq!(cfg.windows.version, WindowsVersion::Win7);
    assert_eq!(cfg.windows.arch, WindowsArch::Win32);
    assert_eq!(cfg.windows.display, DisplayMode::Host);

    let err = load_or_adhoc(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides {
            target: Some("win11".to_string()),
            ..CliOverrides::default()
        },
    })
    .unwrap_err();
    assert!(matches!(err, WinesmithError::UnknownTarget { .. }));
}
