use std::collections::BTreeMap;
use std::fs;

use tempfile::TempDir;
use winesmith::config::{CliOverrides, LoadOptions, load};
use winesmith::error::{WinesmithError, exit_codes};

fn load_inline(
    toml_content: &str,
) -> winesmith::error::Result<winesmith::config::schema::ResolvedConfig> {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("winesmith.toml"), toml_content).unwrap();
    load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
}

#[test]
fn rejects_unknown_manifest_fields_with_toml_span() {
    let err = load_inline("[windows]\nverison = \"win10\"\n").unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::CONFIG_OR_CLI);
    match err {
        WinesmithError::TomlParse(inner) => {
            assert!(inner.span.is_some());
            assert!(inner.reason.contains("unknown field"));
        }
        other => panic!("expected TomlParse, got {other:?}"),
    }
}

#[test]
fn rejects_reserved_and_invalid_drive_mounts() {
    for bad in ["c = \".\"", "z = \".\"", "ab = \".\"", "w = \"\""] {
        let err = load_inline(&format!("[mounts]\n{bad}\n")).unwrap_err();
        assert_eq!(err.exit_code(), exit_codes::CONFIG_OR_CLI);
        assert!(matches!(err, WinesmithError::ManifestValidation(_)));
    }
}

#[test]
fn rejects_unsafe_symlink_destinations() {
    for bad in ["/etc/passwd", "../escape", "users/../outside"] {
        let err = load_inline(&format!("[symlinks]\n\"{bad}\" = \"/tmp/x\"\n")).unwrap_err();
        assert_eq!(err.exit_code(), exit_codes::CONFIG_OR_CLI);
        assert!(matches!(err, WinesmithError::ManifestValidation(_)));
    }
}

#[test]
fn rejects_malformed_inline_sha256() {
    let err = load_inline(
        r#"
[toolchains.dotnet]
version = "10.0.403"
sha256 = "not-a-valid-sha"
"#,
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);
    assert!(matches!(err, WinesmithError::InvalidSha256 { .. }));
}

#[test]
fn rejects_custom_toolchain_without_extract_or_installer_args() {
    let err = load_inline(
        r#"
[toolchains.custom.bad_sdk]
url = "https://example.com/sdk.zip"
"#,
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::CONFIG_OR_CLI);
    assert!(matches!(err, WinesmithError::ManifestValidation(_)));
}

#[test]
fn rejects_invalid_task_definitions_and_dependency_cycles() {
    // Missing command
    let empty_err = load_inline("[tasks.broken]\ndescription = \"nothing\"\n").unwrap_err();
    assert!(matches!(empty_err, WinesmithError::ManifestValidation(_)));

    // Mixing run and host
    let mixed_err =
        load_inline("[tasks.mixed]\nrun = \"echo a\"\nhost = \"echo b\"\n").unwrap_err();
    assert!(matches!(mixed_err, WinesmithError::ManifestValidation(_)));

    // Unknown dependency
    let unknown_dep =
        load_inline("[tasks.pkg]\ndepends = [\"missing\"]\nrun = \"iscc a.iss\"\n").unwrap_err();
    assert!(matches!(unknown_dep, WinesmithError::ManifestValidation(_)));

    // Multi-hop cycle: a -> b -> c -> a
    let cycle_err = load_inline(
        r#"
[tasks.a]
depends = ["b"]
run = "echo a"
[tasks.b]
depends = ["c"]
run = "echo b"
[tasks.c]
depends = ["a"]
run = "echo c"
"#,
    )
    .unwrap_err();
    assert!(matches!(cycle_err, WinesmithError::ManifestValidation(_)));
}
