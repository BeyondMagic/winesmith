use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use crate::cli::{InitArgs, InitTemplate};
use crate::config::{LOCAL_MANIFEST_FILENAME, MANIFEST_FILENAME};
use crate::easter::{InteractiveSurface, maybe_emit_interactive};
use crate::error::{Result, WinesmithError};

/// Executes `winesmith init [--template minimal|dotnet|python|packaging] [--force]`.
pub fn run(args: &InitArgs, quiet: bool) -> Result<()> {
    let cwd = std::env::current_dir().map_err(|source| WinesmithError::Io {
        action: "reading current working directory".to_string(),
        path: std::path::PathBuf::from("."),
        source,
    })?;

    init_in_dir(&cwd, args, quiet)?;
    maybe_emit_interactive(InteractiveSurface::Init, quiet);
    Ok(())
}

/// Scaffolds `winesmith.toml` inside `dir` and updates `.gitignore` if present.
pub fn init_in_dir(dir: &Path, args: &InitArgs, quiet: bool) -> Result<()> {
    let manifest_path = dir.join(MANIFEST_FILENAME);
    if manifest_path.exists() && !args.force {
        return Err(WinesmithError::InvalidCliArg {
            arg: manifest_path.display().to_string(),
            reason: format!("`{MANIFEST_FILENAME}` already exists in this directory"),
            help: Some("Pass `--force` to overwrite the existing manifest.".to_string()),
        });
    }

    let project_name = infer_project_name(dir);
    let content = render_template(args.template, &project_name);

    fs::write(&manifest_path, content).map_err(|source| WinesmithError::Io {
        action: "writing starter manifest".to_string(),
        path: manifest_path.clone(),
        source,
    })?;

    let gitignore_updated = maybe_update_gitignore(dir)?;

    if !quiet {
        println!(
            "Created {} (template: {}, project: {})",
            manifest_path.display(),
            template_name(args.template),
            project_name
        );
        if gitignore_updated {
            println!("Added `{LOCAL_MANIFEST_FILENAME}` to .gitignore");
        } else if !dir.join(".gitignore").is_file() {
            println!(
                "Tip: add `{LOCAL_MANIFEST_FILENAME}` to your .gitignore for machine-local overrides."
            );
        }
    }

    Ok(())
}

/// Renders a valid starter `winesmith.toml` for the requested `InitTemplate`.
pub fn render_template(template: InitTemplate, project_name: &str) -> String {
    let safe_name = project_name.replace('"', "");
    let raw = match template {
        InitTemplate::Minimal => TEMPLATE_MINIMAL,
        InitTemplate::Dotnet => TEMPLATE_DOTNET,
        InitTemplate::Python => TEMPLATE_PYTHON,
        InitTemplate::Packaging => TEMPLATE_PACKAGING,
    };
    raw.replace("__PROJECT_NAME__", &safe_name)
}

const TEMPLATE_MINIMAL: &str = r#"# Starter winesmith manifest (minimal).
# Machine-local overrides can be placed in winesmith.local.toml (gitignored).

[project]
name = "__PROJECT_NAME__"

[windows]
version = "win10"
arch = "win64"
display = "none"

[runner]
kind = "kron4ek"
version = "10.0-staging-amd64-wow64"

[prefix]
mode = "shared"

[mounts]
w = "."

[tasks.version]
description = "Print Windows version reported by Wine"
run = "cmd /c ver"

[tasks.clean]
description = "Remove local build directory"
host = "rm -rf dist"
"#;

const TEMPLATE_DOTNET: &str = r#"# Starter winesmith manifest (.NET Windows SDK).
# Machine-local overrides can be placed in winesmith.local.toml (gitignored).

[project]
name = "__PROJECT_NAME__"

[windows]
version = "win10"
arch = "win64"
display = "none"

[runner]
kind = "kron4ek"
version = "10.0-staging-amd64-wow64"

[prefix]
mode = "shared"

[mounts]
w = "."

[vars]
config = "Release"
project = "__PROJECT_NAME__.csproj"

[toolchains.dotnet]
version = "8.0.415"
shared_nuget_cache = true

[tasks.build]
description = "Compile Windows .NET project inside Wine"
run = "dotnet build {{ winpath(project) }} -c {{ config }}"

[tasks.test]
description = "Run .NET unit tests inside Wine"
depends = ["build"]
run = "dotnet test {{ winpath(project) }} -c {{ config }} --no-build"

[tasks.clean]
description = "Remove local bin and obj directories"
host = "rm -rf bin obj"
"#;

const TEMPLATE_PYTHON: &str = r#"# Starter winesmith manifest (portable Windows Python + PyInstaller).
# Machine-local overrides can be placed in winesmith.local.toml (gitignored).

[project]
name = "__PROJECT_NAME__"

[windows]
version = "win10"
arch = "win64"
display = "none"

[runner]
kind = "kron4ek"
version = "10.0-staging-amd64-wow64"

[prefix]
mode = "shared"

[mounts]
w = "."

[vars]
entrypoint = "src/main.py"

[toolchains.python]
version = "3.12.7"
shared_pip_cache = true
packages = ["pyinstaller"]

[tasks.build]
description = "Bundle Windows executable with PyInstaller"
run = "python.exe -m PyInstaller --onefile {{ winpath(entrypoint) }}"

[tasks.clean]
description = "Remove PyInstaller build and dist directories"
host = "rm -rf build dist"
"#;

const TEMPLATE_PACKAGING: &str = r#"# Starter winesmith manifest (Windows installer packaging with Inno Setup and NSIS).
# Machine-local overrides can be placed in winesmith.local.toml (gitignored).

[project]
name = "__PROJECT_NAME__"

[windows]
version = "win10"
arch = "win64"
display = "none"

[runner]
kind = "kron4ek"
version = "10.0-staging-amd64-wow64"

[prefix]
mode = "shared"

[mounts]
w = "."

[vars]
version = "0.1.0"
inno_script = "packaging/installer.iss"
nsis_script = "packaging/installer.nsi"

[toolchains.inno]
version = "6.7.4"

[toolchains.nsis]
version = "3.10"

[tasks.package-inno]
description = "Build Windows installer with Inno Setup"
run = "ISCC.exe /DAppVersion={{ version }} {{ winpath(inno_script) }}"

[tasks.package-nsis]
description = "Build Windows installer with NSIS"
run = "makensis.exe /DAPP_VERSION={{ version }} {{ winpath(nsis_script) }}"

[tasks.clean]
description = "Remove generated installer artifacts"
host = "rm -rf dist Output"
"#;

fn infer_project_name(dir: &Path) -> String {
    dir.file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("my-project")
        .to_string()
}

fn template_name(template: InitTemplate) -> &'static str {
    match template {
        InitTemplate::Minimal => "minimal",
        InitTemplate::Dotnet => "dotnet",
        InitTemplate::Python => "python",
        InitTemplate::Packaging => "packaging",
    }
}

fn maybe_update_gitignore(dir: &Path) -> Result<bool> {
    let gitignore = dir.join(".gitignore");
    if !gitignore.is_file() {
        return Ok(false);
    }

    let existing = fs::read_to_string(&gitignore).map_err(|source| WinesmithError::Io {
        action: "reading .gitignore".to_string(),
        path: gitignore.clone(),
        source,
    })?;

    let already_ignored = existing.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == LOCAL_MANIFEST_FILENAME || trimmed == format!("/{LOCAL_MANIFEST_FILENAME}")
    });
    if already_ignored {
        return Ok(false);
    }

    let mut file = OpenOptions::new()
        .append(true)
        .open(&gitignore)
        .map_err(|source| WinesmithError::Io {
            action: "opening .gitignore for append".to_string(),
            path: gitignore.clone(),
            source,
        })?;

    if !existing.is_empty() && !existing.ends_with('\n') {
        writeln!(file).map_err(|source| WinesmithError::Io {
            action: "appending newline to .gitignore".to_string(),
            path: gitignore.clone(),
            source,
        })?;
    }
    writeln!(file, "{LOCAL_MANIFEST_FILENAME}").map_err(|source| WinesmithError::Io {
        action: "appending winesmith.local.toml to .gitignore".to_string(),
        path: gitignore,
        source,
    })?;

    Ok(true)
}
