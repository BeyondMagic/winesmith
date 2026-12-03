use std::collections::BTreeMap;
use std::fs;

use tempfile::TempDir;
use winesmith::cli::Cli;
use winesmith::config::schema::{TaskSpec, TaskStep};
use winesmith::config::{CliOverrides, LoadOptions, load};
use winesmith::error::{WinesmithError, exit_codes};
use winesmith::tasks::guards::check_forbid_running_in;
use winesmith::tasks::{dag_requires_wine, resolve_task_dag};

fn assert_no_short_flags_recursive(cmd: &clap::Command, path: &str) {
    for arg in cmd.get_arguments() {
        assert!(
            arg.get_short().is_none(),
            "short flag `-{}` found on `{path}` argument `{}`",
            arg.get_short().unwrap(),
            arg.get_id()
        );
    }
    for sub in cmd.get_subcommands() {
        let sub_path = format!("{path} {}", sub.get_name());
        assert_no_short_flags_recursive(sub, &sub_path);
    }
}

#[test]
fn cli_enforces_strict_long_flags_only_across_entire_command_tree() {
    let cmd = Cli::build_command();
    assert_no_short_flags_recursive(&cmd, "winesmith");

    // Short flags must be rejected everywhere
    for bad in [
        vec!["winesmith", "-h"],
        vec!["winesmith", "-V"],
        vec!["winesmith", "-v", "tasks"],
        vec!["winesmith", "-q", "tasks"],
        vec!["winesmith", "setup", "-t", "win10"],
        vec!["winesmith", "run", "build", "-D", "config=Release"],
        vec!["winesmith", "tasks", "-t", "win10"],
        vec!["winesmith", "doctor", "-h"],
    ] {
        assert!(
            Cli::try_parse_strict(&bad).is_err(),
            "expected short-flag invocation `{bad:?}` to be rejected"
        );
    }

    // Long flags must parse cleanly
    let parsed = Cli::try_parse_strict([
        "winesmith",
        "--verbose",
        "run",
        "build",
        "--target",
        "win10",
        "--var",
        "a=1",
        "--locked",
        "config=Release",
    ])
    .unwrap();
    assert!(parsed.verbose);
}

#[test]
fn resolve_task_dag_orders_diamonds_once_and_rejects_unknown_and_cycles() {
    let mut tasks = BTreeMap::new();
    tasks.insert(
        "codegen".to_string(),
        TaskSpec {
            host: Some("echo gen".to_string()),
            ..TaskSpec::default()
        },
    );
    tasks.insert(
        "build".to_string(),
        TaskSpec {
            depends: vec!["codegen".to_string()],
            run: Some("dotnet build".to_string()),
            ..TaskSpec::default()
        },
    );
    tasks.insert(
        "test".to_string(),
        TaskSpec {
            depends: vec!["codegen".to_string()],
            run: Some("dotnet test".to_string()),
            ..TaskSpec::default()
        },
    );
    tasks.insert(
        "ci".to_string(),
        TaskSpec {
            depends: vec!["build".to_string(), "test".to_string()],
            ..TaskSpec::default()
        },
    );

    let order = resolve_task_dag(&tasks, "ci").unwrap();
    assert_eq!(order, vec!["codegen", "build", "test", "ci"]);

    // Unknown root task
    let err = resolve_task_dag(&tasks, "missing").unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::CONFIG_OR_CLI);
    match err {
        WinesmithError::UnknownTask { task, help } => {
            assert_eq!(task, "missing");
            assert!(help.contains("build"));
        }
        other => panic!("expected UnknownTask, got {other:?}"),
    }

    // Cycle detection with exact path
    let mut cyclic = BTreeMap::new();
    cyclic.insert(
        "a".to_string(),
        TaskSpec {
            depends: vec!["b".to_string()],
            host: Some("true".to_string()),
            ..TaskSpec::default()
        },
    );
    cyclic.insert(
        "b".to_string(),
        TaskSpec {
            depends: vec!["c".to_string()],
            host: Some("true".to_string()),
            ..TaskSpec::default()
        },
    );
    cyclic.insert(
        "c".to_string(),
        TaskSpec {
            depends: vec!["a".to_string()],
            host: Some("true".to_string()),
            ..TaskSpec::default()
        },
    );
    let cyc_err = resolve_task_dag(&cyclic, "a").unwrap_err();
    assert_eq!(cyc_err.exit_code(), exit_codes::CONFIG_OR_CLI);
    assert!(cyc_err.to_string().contains("a -> b -> c -> a"));
}

#[test]
fn dag_requires_wine_distinguishes_host_only_from_hybrid_dags() {
    let mut tasks = BTreeMap::new();
    tasks.insert(
        "clean".to_string(),
        TaskSpec {
            host: Some("rm -rf out".to_string()),
            ..TaskSpec::default()
        },
    );
    tasks.insert(
        "compile".to_string(),
        TaskSpec {
            run: Some("dotnet build".to_string()),
            ..TaskSpec::default()
        },
    );
    tasks.insert(
        "package".to_string(),
        TaskSpec {
            depends: vec!["compile".to_string()],
            host: Some("zip out.zip bin/".to_string()),
            ..TaskSpec::default()
        },
    );
    tasks.insert(
        "hybrid".to_string(),
        TaskSpec {
            steps: vec![
                TaskStep::Host {
                    host: "echo prep".to_string(),
                },
                TaskStep::Wine {
                    wine: "iscc setup.iss".to_string(),
                },
            ],
            ..TaskSpec::default()
        },
    );

    assert!(!dag_requires_wine(&tasks, &["clean".to_string()]));
    assert!(dag_requires_wine(
        &tasks,
        &["compile".to_string(), "package".to_string()]
    ));
    assert!(dag_requires_wine(&tasks, &["hybrid".to_string()]));
}

#[test]
fn forbid_running_scans_procfs_cmdline_and_comm_and_skips_self_pid() {
    let tmp = TempDir::new().unwrap();
    let proc_root = tmp.path();

    // Non-numeric procfs entry must be ignored
    fs::write(proc_root.join("cpuinfo"), "model name : test").unwrap();

    // PID 101: Wine process with Windows .exe in NUL-delimited cmdline
    fs::create_dir_all(proc_root.join("101")).unwrap();
    fs::write(
        proc_root.join("101/cmdline"),
        b"C:\\Games\\Dungeons2\\Dungeons2.exe\0-fullscreen\0",
    )
    .unwrap();
    fs::write(proc_root.join("101/comm"), "Dungeons2.exe\n").unwrap();

    // PID 202: Process matching via comm only
    fs::create_dir_all(proc_root.join("202")).unwrap();
    fs::write(proc_root.join("202/cmdline"), b"").unwrap();
    fs::write(proc_root.join("202/comm"), "MyGameDaemon\n").unwrap();

    // PID 999: Self PID containing matching text must be skipped
    fs::create_dir_all(proc_root.join("999")).unwrap();
    fs::write(
        proc_root.join("999/cmdline"),
        b"winesmith\0run\0--var\0exe=SelfOnly.exe\0",
    )
    .unwrap();

    // Matching PID 101 via case-insensitive cmdline regex -> exit code 4
    let err1 =
        check_forbid_running_in(proc_root, 999, &["(?i)dungeons.*\\.exe".to_string()]).unwrap_err();
    assert_eq!(err1.exit_code(), exit_codes::GUARD_BLOCKED);
    assert!(err1.to_string().contains("Dungeons2.exe"));
    assert!(err1.to_string().contains("pid 101"));

    // Matching PID 202 via comm -> exit code 4
    let err2 =
        check_forbid_running_in(proc_root, 999, &["^MyGameDaemon$".to_string()]).unwrap_err();
    assert_eq!(err2.exit_code(), exit_codes::GUARD_BLOCKED);
    assert!(err2.to_string().contains("MyGameDaemon"));

    // Self PID 999 is skipped
    check_forbid_running_in(proc_root, 999, &["SelfOnly\\.exe".to_string()]).unwrap();

    // Non-matching pattern passes
    check_forbid_running_in(proc_root, 999, &["NonExistentApp\\.exe".to_string()]).unwrap();

    // Invalid regex returns config/CLI error
    let bad = check_forbid_running_in(proc_root, 999, &["[unclosed".to_string()]).unwrap_err();
    assert_eq!(bad.exit_code(), exit_codes::CONFIG_OR_CLI);
}

#[test]
fn manifest_validation_rejects_bad_guard_regex_and_accepts_umbrella_and_local_dep_tasks() {
    let tmp = TempDir::new().unwrap();

    // Invalid forbid_running regex rejected at manifest load time
    fs::write(
        tmp.path().join("winesmith.toml"),
        r#"
[tasks.bad]
forbid_running = ["[unclosed"]
host = "true"
"#,
    )
    .unwrap();
    let err = load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::CONFIG_OR_CLI);
    assert!(matches!(err, WinesmithError::ManifestValidation(_)));

    // Umbrella depends-only task + winesmith.local.toml depending on a project task
    fs::write(
        tmp.path().join("winesmith.toml"),
        r#"
[tasks.build]
run = "dotnet build"

[tasks.all]
depends = ["build"]
"#,
    )
    .unwrap();
    fs::write(
        tmp.path().join("winesmith.local.toml"),
        r#"
[tasks.local_deploy]
depends = ["build"]
host = "echo deployed"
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
    assert_eq!(
        resolve_task_dag(&cfg.tasks, "local_deploy").unwrap(),
        vec!["build", "local_deploy"]
    );
    assert_eq!(
        resolve_task_dag(&cfg.tasks, "all").unwrap(),
        vec!["build", "all"]
    );
}
