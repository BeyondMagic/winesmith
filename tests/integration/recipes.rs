use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use tempfile::TempDir;
use winesmith::config::lockfile::{Lockfile, compute_sha256_bytes};
use winesmith::config::schema::RunnerKind;
use winesmith::config::{CliOverrides, LoadOptions, load};
use winesmith::error::{WinesmithError, exit_codes};
use winesmith::prefix::{PrefixManager, ProvisionRequest};
use winesmith::recipe::{RecipeContext, RecipeEndpoints, provision_all};
use winesmith::runner::{ResolvedRunnerBinary, RunnerLayout};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

struct MockHttpServer {
    base_url: String,
    hits: Arc<AtomicUsize>,
}

impl MockHttpServer {
    fn start(routes: HashMap<String, Vec<u8>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let routes = Arc::new(routes);
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&hits);

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                loop {
                    let mut header = String::new();
                    match reader.read_line(&mut header) {
                        Ok(0) | Err(_) => break,
                        Ok(_) if header == "\r\n" || header == "\n" => break,
                        Ok(_) => {}
                    }
                }

                let req_path = request_line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                hits_clone.fetch_add(1, Ordering::SeqCst);

                let mut writer = stream;
                if let Some(body) = routes.get(&req_path) {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = writer.write_all(header.as_bytes());
                    let _ = writer.write_all(body);
                } else {
                    let _ = writer.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found",
                    );
                }
                let _ = writer.flush();
            }
        });

        Self {
            base_url: format!("http://{addr}"),
            hits,
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

fn build_zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, bytes) in entries {
            writer.start_file(*name, opts).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }
    buf.into_inner()
}

fn write_executable(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();
}

/// Fake Wine runner that captures every `.cmd` script executed by `winesmith`, simulates
/// Inno Setup creating `C:\tools\inno\ISCC.exe`, and triggers a one-time fallback for
/// `dotnet tool install -g existing-tool` -> `dotnet tool update -g existing-tool`.
fn make_recipe_fake_wine(dir: &Path, cap: &Path) -> ResolvedRunnerBinary {
    let wine_bin = dir.join("bin/wine");
    let wineserver_bin = dir.join("bin/wineserver");

    let wine_script = format!(
        r#"#!/bin/sh
set -eu
mkdir -p "$WINEPREFIX/drive_c" "$WINEPREFIX/dosdevices" "{cap}"
printf 'WINE|%s\n' "$*" >> "{cap}/calls.log"
if [ "$1" = "cmd.exe" ] && [ -n "${{3:-}}" ]; then
  rel=$(printf '%s' "$3" | sed 's|^C:\\||; s|\\|/|g')
  if [ -f "$WINEPREFIX/drive_c/$rel" ]; then
    printf '===WRAPPER===\n' >> "{cap}/wrappers.log"
    cat "$WINEPREFIX/drive_c/$rel" >> "{cap}/wrappers.log"
    printf '\n' >> "{cap}/wrappers.log"
    if grep -q 'innosetup-' "$WINEPREFIX/drive_c/$rel"; then
      mkdir -p "$WINEPREFIX/drive_c/tools/inno"
      printf 'fake-iscc' > "$WINEPREFIX/drive_c/tools/inno/ISCC.exe"
    fi
    if grep -q 'dotnet tool install -g existing-tool' "$WINEPREFIX/drive_c/$rel"; then
      exit 1
    fi
  fi
fi
exit 0
"#,
        cap = cap.display()
    );

    let server_script = format!(
        r#"#!/bin/sh
mkdir -p "{cap}"
printf 'WINESERVER|%s\n' "$*" >> "{cap}/calls.log"
exit 0
"#,
        cap = cap.display()
    );

    write_executable(&wine_bin, &wine_script);
    write_executable(&wineserver_bin, &server_script);

    ResolvedRunnerBinary {
        id: "kron4ek-10.0-staging-amd64-wow64".to_string(),
        kind: RunnerKind::Kron4ek,
        version: "10.0-staging-amd64-wow64".to_string(),
        root_dir: dir.to_path_buf(),
        layout: RunnerLayout::Wine {
            wine_bin,
            wineserver_bin,
            winecfg_bin: None,
            arch_wow64: true,
        },
        source_url: None,
        sha256: None,
    }
}

struct BuiltinFixture {
    server: MockHttpServer,
    dotnet_sha: String,
    python_sha: String,
    inno_sha: String,
    nsis_sha: String,
}

fn start_builtin_fixture_server() -> BuiltinFixture {
    let dotnet_zip = build_zip_bytes(&[("dotnet.exe", b"fake-dotnet-sdk")]);
    let python_nupkg = build_zip_bytes(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("python.nuspec", b"<package/>"),
        ("tools/python.exe", b"fake-python"),
        ("tools/Lib/os.py", b"# stdlib"),
    ]);
    let inno_exe = b"MZ-fake-inno-installer".to_vec();
    let nsis_zip = build_zip_bytes(&[("nsis-3.10/makensis.exe", b"fake-makensis")]);

    let dotnet_sha = compute_sha256_bytes(&dotnet_zip);
    let python_sha = compute_sha256_bytes(&python_nupkg);
    let inno_sha = compute_sha256_bytes(&inno_exe);
    let nsis_sha = compute_sha256_bytes(&nsis_zip);

    let server = MockHttpServer::start(HashMap::from([
        (
            "/dotnet/Sdk/10.0.403/dotnet-sdk-10.0.403-win-x64.zip".to_string(),
            dotnet_zip,
        ),
        (
            "/nuget/python/3.12.7/python.3.12.7.nupkg".to_string(),
            python_nupkg,
        ),
        ("/inno/is-6_7_4/innosetup-6.7.4.exe".to_string(), inno_exe),
        ("/nsis/3.10/nsis-3.10.zip".to_string(), nsis_zip),
    ]));

    BuiltinFixture {
        server,
        dotnet_sha,
        python_sha,
        inno_sha,
        nsis_sha,
    }
}

fn assert_builtin_provision_outputs(
    prepared: &winesmith::prefix::PreparedPrefix,
    cap: &Path,
    hook_marker: &Path,
    lockfile: &Lockfile,
    arch: winesmith::config::schema::WindowsArch,
    fixture: &BuiltinFixture,
) {
    assert!(prepared.drive_c.join("dotnet/dotnet.exe").is_file());
    assert!(prepared.drive_c.join("python/python.exe").is_file());
    assert!(prepared.drive_c.join("python/Lib/os.py").is_file());
    assert!(!prepared.drive_c.join("python/python.nuspec").exists());
    assert!(prepared.drive_c.join("tools/inno/ISCC.exe").is_file());
    assert!(prepared.drive_c.join("tools/nsis/makensis.exe").is_file());
    assert_eq!(
        fs::read_to_string(hook_marker).unwrap(),
        prepared.drive_c.display().to_string()
    );

    let wrappers = fs::read_to_string(cap.join("wrappers.log")).unwrap();
    assert!(wrappers.contains("dotnet new install NeoRune.Templates"));
    assert!(wrappers.contains("dotnet tool install -g fresh-tool"));
    assert!(wrappers.contains("dotnet tool install -g existing-tool"));
    assert!(wrappers.contains("dotnet tool update -g existing-tool"));
    assert!(wrappers.contains("python.exe -m ensurepip --upgrade"));
    assert!(wrappers.contains("python.exe -m pip install --no-warn-script-location pyinstaller"));
    assert!(
        wrappers.contains(
            r#"/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER "/DIR=C:\tools\inno""#
        )
    );

    let dotnet_st = prepared.state.recipes.get("dotnet").unwrap();
    assert_eq!(
        dotnet_st.sha256.as_deref(),
        Some(fixture.dotnet_sha.as_str())
    );
    assert_eq!(
        dotnet_st.env_vars.get("DOTNET_ROOT").map(String::as_str),
        Some(r"C:\dotnet")
    );
    assert!(dotnet_st.env_vars.contains_key("NUGET_PACKAGES"));

    let python_st = prepared.state.recipes.get("python").unwrap();
    assert_eq!(
        python_st.sha256.as_deref(),
        Some(fixture.python_sha.as_str())
    );
    assert_eq!(
        python_st.env_vars.get("PYTHONUTF8").map(String::as_str),
        Some("1")
    );
    assert!(python_st.env_vars.contains_key("PIP_CACHE_DIR"));
    assert_eq!(
        python_st.path_entries,
        vec![r"C:\python".to_string(), r"C:\python\Scripts".to_string()]
    );

    assert_eq!(lockfile.artifacts.len(), 4);
    assert_eq!(
        lockfile
            .require_artifact("dotnet", "10.0.403", arch)
            .unwrap()
            .sha256,
        fixture.dotnet_sha
    );
    assert_eq!(
        lockfile
            .require_artifact("python", "3.12.7", arch)
            .unwrap()
            .sha256,
        fixture.python_sha
    );
    assert_eq!(
        lockfile
            .require_artifact("inno", "6.7.4", arch)
            .unwrap()
            .sha256,
        fixture.inno_sha
    );
    assert_eq!(
        lockfile
            .require_artifact("nsis", "3.10", arch)
            .unwrap()
            .sha256,
        fixture.nsis_sha
    );
}

fn write_builtin_suite_manifest(repo: &Path, hook_marker: &Path) {
    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "recipe-suite"

[windows]
version = "win10"
arch = "win64"

[toolchains.dotnet]
version = "10.0.403"
templates = ["NeoRune.Templates"]
tools = ["fresh-tool", "existing-tool"]
post_install = [
  {{ host = "printf '%s' '{{{{ prefix_drive_c }}}}' > '{}'" }}
]

[toolchains.python]
version = "3.12.7"
packages = ["pyinstaller"]

[toolchains.inno]
version = "6.7.4"

[toolchains.nsis]
version = "3.10"
"#,
            hook_marker.display()
        ),
    )
    .unwrap();
}

#[test]
fn builtin_recipes_dotnet_python_inno_nsis_provision_idempotently_and_record_lockfile() {
    let fixture = start_builtin_fixture_server();
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let hook_marker = tmp.path().join("post-install-marker.txt");
    write_builtin_suite_manifest(&repo, &hook_marker);

    let cfg = load(&LoadOptions {
        cwd: repo,
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap();

    let cap = tmp.path().join("cap");
    let runner = make_recipe_fake_wine(&tmp.path().join("fake-wine"), &cap);
    let prefix_mgr = PrefixManager::new(tmp.path().join("prefixes"), true);
    let mut prepared = prefix_mgr
        .ensure_ready(&ProvisionRequest {
            config: &cfg,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            registry: Vec::new(),
            reinstall: false,
        })
        .unwrap();

    let endpoints = RecipeEndpoints {
        dotnet_base_url: format!("{}/dotnet", fixture.server.base_url),
        python_nuget_base_url: format!("{}/nuget", fixture.server.base_url),
        inno_base_url: format!("{}/inno", fixture.server.base_url),
        nsis_base_url: format!("{}/nsis", fixture.server.base_url),
    };
    let cache_dir = tmp.path().join("cache/downloads");
    let mut lockfile = Lockfile::new();

    // Pass 1: fresh installation of all 4 built-in recipes
    let summary1 = provision_all(&mut RecipeContext {
        config: &cfg,
        runner: &runner,
        prefix: &mut prepared,
        cache_dir: cache_dir.clone(),
        lockfile: Some(&mut lockfile),
        locked: false,
        reinstall: false,
        endpoints: endpoints.clone(),
        verbose: false,
        quiet: true,
    })
    .unwrap();

    assert_eq!(summary1.installed, vec!["dotnet", "python", "inno", "nsis"]);
    assert_eq!(summary1.skipped, Vec::<String>::new());
    assert_eq!(summary1.warnings, vec![]);
    assert!(summary1.lockfile_changed);
    assert_eq!(fixture.server.hits(), 4);

    assert_builtin_provision_outputs(
        &prepared,
        &cap,
        &hook_marker,
        &lockfile,
        cfg.windows.arch,
        &fixture,
    );

    // Pass 2: idempotent locked run skips everything with zero extra HTTP requests
    let summary2 = provision_all(&mut RecipeContext {
        config: &cfg,
        runner: &runner,
        prefix: &mut prepared,
        cache_dir: cache_dir.clone(),
        lockfile: Some(&mut lockfile),
        locked: true,
        reinstall: false,
        endpoints: endpoints.clone(),
        verbose: false,
        quiet: true,
    })
    .unwrap();
    assert_eq!(summary2.installed, Vec::<String>::new());
    assert_eq!(summary2.skipped, vec!["dotnet", "python", "inno", "nsis"]);
    assert_eq!(fixture.server.hits(), 4);

    // Pass 3: locked mode with mismatched lockfile SHA-256 rejects even on a warm prefix
    lockfile.artifacts[0].sha256 = "0".repeat(64);
    let err = provision_all(&mut RecipeContext {
        config: &cfg,
        runner: &runner,
        prefix: &mut prepared,
        cache_dir,
        lockfile: Some(&mut lockfile),
        locked: true,
        reinstall: false,
        endpoints,
        verbose: false,
        quiet: true,
    })
    .unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);
}

fn write_custom_recipe_fixtures(root: &Path, repo: &Path) {
    let zip_path = root.join("my-sdk.zip");
    fs::write(
        &zip_path,
        build_zip_bytes(&[("bin/sdktool.exe", b"fake-sdktool")]),
    )
    .unwrap();
    let zip_sha = compute_sha256_bytes(&fs::read(&zip_path).unwrap());

    let sevenz_src = root.join("sevenz-src");
    fs::create_dir_all(&sevenz_src).unwrap();
    fs::write(sevenz_src.join("packer.exe"), b"fake-7z-packer").unwrap();
    let sevenz_path = root.join("packer.7z");
    sevenz_rust2::compress_to_path(&sevenz_src, &sevenz_path).unwrap();

    let msi_path = root.join("runtime.msi");
    fs::write(&msi_path, b"fake-msi-payload").unwrap();

    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "custom-suite"

[windows]
version = "win11"

[toolchains.custom.sdk_zip]
url = "file://{zip}"
sha256 = "{zip_sha}"
extract_to = "C:\\tools\\sdk"
path = ["C:\\tools\\sdk\\bin"]
env = {{ MY_SDK = "C:\\tools\\sdk" }}
dll_overrides = {{ mscoree = "d" }}
registry = [
  {{ key = "HKCU\\Software\\MySdk", value = "Enabled", kind = "REG_DWORD", data = "1" }}
]
post_install = [
  {{ wine = "sdktool.exe --init" }}
]

[toolchains.custom.sdk_7z]
url = "file://{sevenz}"
extract_to = "C:\\tools\\sdk7z"
path = ["C:\\tools\\sdk7z"]

[toolchains.custom.msi_tool]
url = "file://{msi}"
installer_args = ["/qn", "/norestart"]
"#,
            zip = zip_path.display(),
            sevenz = sevenz_path.display(),
            msi = msi_path.display()
        ),
    )
    .unwrap();
}

#[test]
fn custom_recipes_support_file_zip_7z_msi_registry_dll_overrides_hooks_and_locked_mode() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    write_custom_recipe_fixtures(tmp.path(), &repo);

    let cfg = load(&LoadOptions {
        cwd: repo,
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap();

    let cap = tmp.path().join("cap");
    let runner = make_recipe_fake_wine(&tmp.path().join("fake-wine"), &cap);
    let prefix_mgr = PrefixManager::new(tmp.path().join("prefixes"), true);
    let mut prepared = prefix_mgr
        .ensure_ready(&ProvisionRequest {
            config: &cfg,
            runner: &runner,
            symlinks: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            registry: Vec::new(),
            reinstall: false,
        })
        .unwrap();

    let cache_dir = tmp.path().join("cache/downloads");

    // Locked mode with empty lockfile must fail cleanly with exit code 3
    let mut empty_lock = Lockfile::new();
    let locked_err = provision_all(&mut RecipeContext {
        config: &cfg,
        runner: &runner,
        prefix: &mut prepared,
        cache_dir: cache_dir.clone(),
        lockfile: Some(&mut empty_lock),
        locked: true,
        reinstall: false,
        endpoints: RecipeEndpoints::default(),
        verbose: false,
        quiet: true,
    })
    .unwrap_err();
    assert!(matches!(
        locked_err,
        WinesmithError::LockfileMismatch { .. }
    ));
    assert_eq!(locked_err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);

    // Unlocked provisioning succeeds, extracts zip + 7z, runs msiexec, applies reg/dll/hook
    let mut lockfile = Lockfile::new();
    let summary = provision_all(&mut RecipeContext {
        config: &cfg,
        runner: &runner,
        prefix: &mut prepared,
        cache_dir,
        lockfile: Some(&mut lockfile),
        locked: false,
        reinstall: false,
        endpoints: RecipeEndpoints::default(),
        verbose: false,
        quiet: true,
    })
    .unwrap();

    assert_eq!(
        summary.installed,
        vec!["custom.msi_tool", "custom.sdk_7z", "custom.sdk_zip"]
    );
    assert!(prepared.drive_c.join("tools/sdk/bin/sdktool.exe").is_file());
    assert!(prepared.drive_c.join("tools/sdk7z/packer.exe").is_file());
    assert_eq!(
        prepared
            .state
            .dll_overrides
            .get("mscoree")
            .map(String::as_str),
        Some("d")
    );
    assert_eq!(prepared.state.registry.len(), 1);
    assert_eq!(lockfile.artifacts.len(), 3);

    let wrappers = fs::read_to_string(cap.join("wrappers.log")).unwrap();
    assert!(wrappers.contains("msiexec /i"));
    assert!(wrappers.contains("/qn /norestart"));
    assert!(wrappers.contains("sdktool.exe --init"));
}

fn run_winesmith_cli(
    repo: &Path,
    tmp: &Path,
    test_path: &str,
    args: &[&str],
) -> std::process::Output {
    let out = assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .current_dir(repo)
        .env("XDG_DATA_HOME", tmp.join("xdg-data"))
        .env("XDG_CACHE_HOME", tmp.join("xdg-cache"))
        .env("XDG_CONFIG_HOME", tmp.join("xdg-config"))
        .env("PATH", test_path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "winesmith {args:?} stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

#[test]
fn cli_setup_and_winetricks_and_exec_lazy_provisioning() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    let fake_bin = tmp.path().join("fake-host-bin");
    let cap = tmp.path().join("cap");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&cap).unwrap();

    let runner = make_recipe_fake_wine(&tmp.path().join("fake-wine"), &cap);
    let winetricks_log = cap.join("winetricks.log");
    write_executable(
        &fake_bin.join("winetricks"),
        &format!(
            r#"#!/bin/sh
printf 'TRICKS|%s|%s|%s|%s\n' "$WINEPREFIX" "${{WINE:-NONE}}" "${{WINESERVER:-NONE}}" "$*" >> "{}"
exit 0
"#,
            winetricks_log.display()
        ),
    );

    let sdk_zip = tmp.path().join("demo-sdk.zip");
    fs::write(
        &sdk_zip,
        build_zip_bytes(&[("demo.exe", b"fake-demo-tool")]),
    )
    .unwrap();

    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "cli-setup-demo"

[windows]
version = "win10"

[runner]
kind = "system"
path = "{runner_dir}"

[toolchains]
winetricks = ["vcrun2022"]

[toolchains.custom.demo]
url = "file://{zip}"
extract_to = "C:\\tools\\demo"
path = ["C:\\tools\\demo"]
env = {{ DEMO_SDK_READY = "yes" }}
"#,
            runner_dir = runner.root_dir.display(),
            zip = sdk_zip.display(),
        ),
    )
    .unwrap();

    let inherited_path = std::env::var("PATH").unwrap_or_default();
    let test_path = format!("{}:{inherited_path}", fake_bin.display());

    // 1. `winesmith setup` creates prefix, runs winetricks, installs custom recipe, writes winesmith.lock
    let out1 = run_winesmith_cli(&repo, tmp.path(), &test_path, &["setup"]);
    let stdout1 = String::from_utf8_lossy(&out1.stdout);
    assert!(stdout1.contains("Setup complete"));
    assert!(stdout1.contains("custom.demo"));
    assert!(repo.join("winesmith.lock").is_file());

    let tricks_lines = fs::read_to_string(&winetricks_log).unwrap();
    assert_eq!(tricks_lines.lines().count(), 1);
    assert!(tricks_lines.contains("-q vcrun2022"));
    assert!(!tricks_lines.contains("|NONE|"));

    // 2. `winesmith setup --locked` succeeds idempotently and skips winetricks + custom.demo
    let out2 = run_winesmith_cli(&repo, tmp.path(), &test_path, &["setup", "--locked"]);
    assert!(String::from_utf8_lossy(&out2.stdout).contains("Up to date: custom.demo"));
    assert_eq!(
        fs::read_to_string(&winetricks_log).unwrap().lines().count(),
        1
    );

    // 3. `winesmith exec` inherits custom recipe env vars and PATH entries inside the wrapper .cmd
    run_winesmith_cli(
        &repo,
        tmp.path(),
        &test_path,
        &["exec", "--", "demo.exe", "--version"],
    );
    let wrappers = fs::read_to_string(cap.join("wrappers.log")).unwrap();
    assert!(wrappers.contains("set \"DEMO_SDK_READY=yes\""));
    assert!(wrappers.contains(r"C:\tools\demo"));
    assert!(wrappers.contains("demo.exe --version"));
}

#[test]
fn cli_setup_all_targets_provisions_matrix_and_records_lockfile() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    let cap = tmp.path().join("cap");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&cap).unwrap();

    let runner = make_recipe_fake_wine(&tmp.path().join("fake-wine"), &cap);
    let sdk_zip = tmp.path().join("matrix-sdk.zip");
    fs::write(&sdk_zip, build_zip_bytes(&[("tool.exe", b"matrix")])).unwrap();

    fs::write(
        repo.join("winesmith.toml"),
        format!(
            r#"
[project]
name = "matrix-demo"

[runner]
kind = "system"
path = "{runner_dir}"

[toolchains.custom.matrix]
url = "file://{zip}"
extract_to = "C:\\tools\\matrix"

[targets.win10_x64]
windows = {{ version = "win10", arch = "win64" }}

[targets.win7_x86]
windows = {{ version = "win7", arch = "win32" }}
"#,
            runner_dir = runner.root_dir.display(),
            zip = sdk_zip.display(),
        ),
    )
    .unwrap();

    let path_env = std::env::var("PATH").unwrap_or_default();
    let out = run_winesmith_cli(&repo, tmp.path(), &path_env, &["setup", "--all-targets"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Setup complete [win10_x64]"));
    assert!(stdout.contains("Setup complete [win7_x86]"));

    let lock = Lockfile::load(&repo.join("winesmith.lock")).unwrap();
    assert_eq!(lock.artifacts.len(), 2);

    // Subsequent `--all-targets --locked` succeeds cleanly
    let out_locked = run_winesmith_cli(
        &repo,
        tmp.path(),
        &path_env,
        &["setup", "--all-targets", "--locked"],
    );
    let stdout_locked = String::from_utf8_lossy(&out_locked.stdout);
    assert!(stdout_locked.contains("Up to date: custom.matrix"));
}
