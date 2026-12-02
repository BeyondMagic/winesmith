use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use winesmith::config::template::{TemplateEngine, normalize_lexical, to_wine_path};
use winesmith::config::{CliOverrides, LoadOptions, load};

#[test]
fn translates_paths_to_z_drive_by_default() {
    let root = Path::new("/home/dev/project");
    let mounts = BTreeMap::new();

    assert_eq!(
        to_wine_path("src/App.csproj", root, &mounts),
        r"Z:\home\dev\project\src\App.csproj"
    );
    assert_eq!(
        to_wine_path("src/../dist/out.exe", root, &mounts),
        r"Z:\home\dev\project\dist\out.exe"
    );
    assert_eq!(
        to_wine_path("/opt/sdk/tool.exe", root, &mounts),
        r"Z:\opt\sdk\tool.exe"
    );
}

#[test]
fn translates_paths_using_longest_matching_mount_drive() {
    let root = Path::new("/home/dev/project");
    let mut mounts = BTreeMap::new();
    mounts.insert('w', PathBuf::from("/home/dev/project"));
    mounts.insert('s', PathBuf::from("/home/dev/project/src"));

    // Deepest mount (`s`) wins for files under src/
    assert_eq!(
        to_wine_path("src/App.csproj", root, &mounts),
        r"S:\App.csproj"
    );
    // Project root mount (`w`) matches root and sibling dirs
    assert_eq!(to_wine_path(".", root, &mounts), r"W:\");
    assert_eq!(
        to_wine_path("installer/setup.iss", root, &mounts),
        r"W:\installer\setup.iss"
    );
    // Paths outside all mounts fall back to Z:\
    assert_eq!(
        to_wine_path("/var/tmp/artifact.bin", root, &mounts),
        r"Z:\var\tmp\artifact.bin"
    );
}

#[test]
fn renders_minijinja_templates_with_winpath_and_conditionals() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        r#"
[project]
name = "MyMod"
[mounts]
w = "."
[vars]
config = "Debug"
project = "source/MyMod.csproj"
"#,
    )
    .unwrap();

    // Without `profile` set -> conditional evaluates falsy under SemiStrict
    let cfg_default = load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap();
    let engine = TemplateEngine::from_config(&cfg_default, Some(Path::new("/pfx/drive_c")));

    let rendered = engine
        .render(
            "tasks.build",
            "dotnet build {{ winpath(project) }} -c {{ config }}{% if profile %} -p:Profile=true{% endif %} -- {{ prefix_drive_c }}",
        )
        .unwrap();
    assert_eq!(
        rendered,
        r"dotnet build W:\source\MyMod.csproj -c Debug -- /pfx/drive_c"
    );

    // Direct reference to an undefined variable must still fail under SemiStrict
    let missing_err = engine.render("tasks.typo", "echo {{ nonexistent_var }}");
    assert!(missing_err.is_err());

    // With CLI override `profile=true` & `config=Release`
    let cfg_release = load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides {
            vars: vec!["config=Release".to_string(), "profile=true".to_string()],
            ..CliOverrides::default()
        },
    })
    .unwrap();
    let engine_rel = TemplateEngine::from_config(&cfg_release, None);
    let rendered_rel = engine_rel
        .render(
            "tasks.build",
            "dotnet build {{ winpath(project) }} -c {{ config }}{% if profile %} -p:Profile=true{% endif %}",
        )
        .unwrap();
    assert_eq!(
        rendered_rel,
        r"dotnet build W:\source\MyMod.csproj -c Release -p:Profile=true"
    );
}

#[test]
fn normalize_lexical_collapses_dots_without_disk_access() {
    assert_eq!(
        normalize_lexical(Path::new("/a/b/./c/../d")),
        PathBuf::from("/a/b/d")
    );
}
