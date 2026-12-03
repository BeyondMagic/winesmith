use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use directories::BaseDirs;

use crate::config::schema::{DotnetToolchain, WindowsArch};
use crate::config::template::to_wine_path;
use crate::error::{Result, WinesmithError};
use crate::prefix::state::InstalledRecipeState;
use crate::recipe::{
    ArtifactRequest, RecipeContext, check_recipe_up_to_date, download_recipe_artifact,
    record_completed_hook, run_post_install_hooks, run_recipe_wine_argv,
};
use crate::runner::download::{ArchiveFormat, extract_archive_into};

/// Official Microsoft .NET SDK direct download base URL.
pub const DOTNET_BASE_URL: &str = "https://builds.dotnet.microsoft.com/dotnet";

/// Builds the official Microsoft `.NET SDK` Windows zip URL for `version` and `arch`.
pub fn dotnet_download_url(base_url: &str, version: &str, arch: WindowsArch) -> String {
    let trimmed = base_url.trim_end_matches('/');
    let arch_slug = match arch {
        WindowsArch::Win64 => "x64",
        WindowsArch::Win32 => "x86",
    };
    format!("{trimmed}/Sdk/{version}/dotnet-sdk-{version}-win-{arch_slug}.zip")
}

/// Provisions the built-in `.NET SDK` recipe into `C:\dotnet`, installs templates/tools, and runs hooks.
pub fn provision(
    ctx: &mut RecipeContext<'_>,
    spec: &DotnetToolchain,
    lockfile_changed: &mut bool,
) -> Result<bool> {
    let arch = ctx.config.windows.arch;
    let arch_slug = match arch {
        WindowsArch::Win64 => "x64",
        WindowsArch::Win32 => "x86",
    };
    let default_url = dotnet_download_url(&ctx.endpoints.dotnet_base_url, &spec.version, arch);
    let cache_filename = format!("dotnet-sdk-{}-win-{arch_slug}.zip", spec.version);
    let dotnet_dir = ctx.prefix.drive_c.join("dotnet");

    let req = ArtifactRequest {
        recipe_key: "dotnet",
        version: &spec.version,
        arch,
        default_url: &default_url,
        cache_filename: &cache_filename,
        inline_sha256: spec.sha256.as_deref(),
    };

    let already_installed = check_recipe_up_to_date(
        ctx,
        &req,
        dotnet_dir.join("dotnet.exe").is_file(),
        None,
        lockfile_changed,
    )?;

    let mut installed_now = false;
    if !already_installed {
        let (url, cached) = download_recipe_artifact(ctx, &req, lockfile_changed)?;
        extract_archive_into(&cached.path, ArchiveFormat::Zip, &dotnet_dir, false)?;

        let mut env_vars = BTreeMap::from([
            ("DOTNET_ROOT".to_string(), r"C:\dotnet".to_string()),
            ("DOTNET_CLI_TELEMETRY_OPTOUT".to_string(), "1".to_string()),
            ("DOTNET_NOLOGO".to_string(), "1".to_string()),
            (
                "DOTNET_SKIP_FIRST_TIME_EXPERIENCE".to_string(),
                "1".to_string(),
            ),
        ]);

        if spec.shared_nuget_cache
            && let Some(nuget_wine_path) = resolve_host_nuget_wine_path(&ctx.config.mounts)
        {
            env_vars.insert("NUGET_PACKAGES".to_string(), nuget_wine_path);
        }

        let mut path_entries = vec![r"C:\dotnet".to_string()];
        if ctx.prefix.state.runner_is_proton {
            path_entries.push(r"C:\users\steamuser\.dotnet\tools".to_string());
        } else {
            path_entries.push(r"%USERPROFILE%\.dotnet\tools".to_string());
        }

        ctx.prefix.state.recipes.insert(
            "dotnet".to_string(),
            InstalledRecipeState {
                name: "dotnet".to_string(),
                version: spec.version.clone(),
                sha256: Some(cached.sha256),
                url: Some(url),
                path_entries,
                env_vars,
            },
        );
        ctx.prefix.state.save(&ctx.prefix.location.dir)?;
        installed_now = true;
    }

    installed_now |= install_templates(ctx, &spec.templates)?;
    installed_now |= install_global_tools(ctx, &spec.tools)?;
    installed_now |= run_post_install_hooks(ctx, "dotnet", &spec.post_install)?;
    Ok(installed_now)
}

fn install_templates(ctx: &mut RecipeContext<'_>, templates: &[String]) -> Result<bool> {
    let mut changed = false;
    for tpl in templates {
        let sig = format!("dotnet:template:{tpl}");
        if !ctx.reinstall && ctx.prefix.state.completed_hooks.contains(&sig) {
            continue;
        }
        run_recipe_wine_argv(
            ctx,
            vec![
                "dotnet".to_string(),
                "new".to_string(),
                "install".to_string(),
                tpl.clone(),
            ],
        )
        .map_err(|err| WinesmithError::RecipeError {
            recipe: "dotnet".to_string(),
            reason: format!("failed installing dotnet template `{tpl}`: {err}"),
            help: None,
        })?;
        record_completed_hook(ctx, sig)?;
        changed = true;
    }
    Ok(changed)
}

fn install_global_tools(ctx: &mut RecipeContext<'_>, tools: &[String]) -> Result<bool> {
    let mut changed = false;
    for tool in tools {
        let sig = format!("dotnet:tool:{tool}");
        if !ctx.reinstall && ctx.prefix.state.completed_hooks.contains(&sig) {
            continue;
        }
        let install_res = run_recipe_wine_argv(
            ctx,
            vec![
                "dotnet".to_string(),
                "tool".to_string(),
                "install".to_string(),
                "-g".to_string(),
                tool.clone(),
            ],
        );
        if install_res.is_err() {
            run_recipe_wine_argv(
                ctx,
                vec![
                    "dotnet".to_string(),
                    "tool".to_string(),
                    "update".to_string(),
                    "-g".to_string(),
                    tool.clone(),
                ],
            )
            .map_err(|err| WinesmithError::RecipeError {
                recipe: "dotnet".to_string(),
                reason: format!("failed installing or updating dotnet global tool `{tool}`: {err}"),
                help: None,
            })?;
        }
        record_completed_hook(ctx, sig)?;
        changed = true;
    }
    Ok(changed)
}

fn resolve_host_nuget_wine_path(mounts: &BTreeMap<char, std::path::PathBuf>) -> Option<String> {
    let base = BaseDirs::new()?;
    let nuget_dir = base.home_dir().join(".nuget").join("packages");
    let _ = fs::create_dir_all(&nuget_dir);
    Some(to_wine_path(
        &nuget_dir.to_string_lossy(),
        Path::new("/"),
        mounts,
    ))
}
