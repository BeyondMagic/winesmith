use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::config::schema::{PythonToolchain, WindowsArch};
use crate::config::template::to_wine_path;
use crate::error::{Result, WinesmithError};
use crate::prefix::state::InstalledRecipeState;
use crate::recipe::{
    ArtifactRequest, RecipeContext, check_recipe_up_to_date, download_recipe_artifact,
    record_completed_hook, run_post_install_hooks, run_recipe_wine_argv,
};
use crate::runner::download::extract_zip_subdir;

/// Official NuGet v3 flat-container base URL hosting full portable PSF Windows Python packages.
pub const PYTHON_NUGET_BASE_URL: &str = "https://api.nuget.org/v3-flatcontainer";

/// Builds the official NuGet `.nupkg` URL for Windows Python (`python` for win64, `pythonx86` for win32).
pub fn python_nuget_url(base_url: &str, version: &str, arch: WindowsArch) -> String {
    let trimmed = base_url.trim_end_matches('/');
    let pkg = match arch {
        WindowsArch::Win64 => "python",
        WindowsArch::Win32 => "pythonx86",
    };
    let ver_lower = version.trim().to_ascii_lowercase();
    format!("{trimmed}/{pkg}/{ver_lower}/{pkg}.{ver_lower}.nupkg")
}

/// Provisions full portable Windows Python into `C:\python`, bootstraps `pip`, and installs packages.
pub fn provision(
    ctx: &mut RecipeContext<'_>,
    spec: &PythonToolchain,
    lockfile_changed: &mut bool,
) -> Result<bool> {
    let arch = ctx.config.windows.arch;
    let pkg = match arch {
        WindowsArch::Win64 => "python",
        WindowsArch::Win32 => "pythonx86",
    };
    let default_url = python_nuget_url(&ctx.endpoints.python_nuget_base_url, &spec.version, arch);
    let cache_filename = format!("{pkg}.{}.nupkg", spec.version);
    let python_dir = ctx.prefix.drive_c.join("python");

    let req = ArtifactRequest {
        recipe_key: "python",
        version: &spec.version,
        arch,
        default_url: &default_url,
        cache_filename: &cache_filename,
        inline_sha256: spec.sha256.as_deref(),
    };

    let already_installed = check_recipe_up_to_date(
        ctx,
        &req,
        python_dir.join("python.exe").is_file(),
        None,
        lockfile_changed,
    )?;

    let mut installed_now = false;
    if !already_installed {
        let (url, cached) = download_recipe_artifact(ctx, &req, lockfile_changed)?;
        extract_zip_subdir(&cached.path, "tools", &python_dir)?;

        let mut env_vars = BTreeMap::from([("PYTHONUTF8".to_string(), "1".to_string())]);
        if spec.shared_pip_cache {
            let pip_cache = ctx.cache_dir.parent().unwrap_or(&ctx.cache_dir).join("pip");
            let _ = fs::create_dir_all(&pip_cache);
            let pip_wine = to_wine_path(
                &pip_cache.to_string_lossy(),
                Path::new("/"),
                &ctx.config.mounts,
            );
            env_vars.insert("PIP_CACHE_DIR".to_string(), pip_wine);
        }

        ctx.prefix.state.recipes.insert(
            "python".to_string(),
            InstalledRecipeState {
                name: "python".to_string(),
                version: spec.version.clone(),
                sha256: Some(cached.sha256),
                url: Some(url),
                path_entries: vec![r"C:\python".to_string(), r"C:\python\Scripts".to_string()],
                env_vars,
            },
        );
        ctx.prefix.state.save(&ctx.prefix.location.dir)?;

        // Bootstrap pip inside the portable Python installation
        run_recipe_wine_argv(
            ctx,
            vec![
                "python.exe".to_string(),
                "-m".to_string(),
                "ensurepip".to_string(),
                "--upgrade".to_string(),
            ],
        )
        .map_err(|err| WinesmithError::RecipeError {
            recipe: "python".to_string(),
            reason: format!("failed bootstrapping pip via `python.exe -m ensurepip`: {err}"),
            help: None,
        })?;

        installed_now = true;
    }

    if !spec.packages.is_empty() {
        let pkg_key = format!("python:packages:{}", spec.packages.join(","));
        if ctx.reinstall || !ctx.prefix.state.completed_hooks.contains(&pkg_key) {
            let mut argv = vec![
                "python.exe".to_string(),
                "-m".to_string(),
                "pip".to_string(),
                "install".to_string(),
                "--no-warn-script-location".to_string(),
            ];
            argv.extend(spec.packages.iter().cloned());

            run_recipe_wine_argv(ctx, argv).map_err(|err| WinesmithError::RecipeError {
                recipe: "python".to_string(),
                reason: format!("failed installing pip packages: {err}"),
                help: None,
            })?;

            record_completed_hook(ctx, pkg_key)?;
            installed_now = true;
        }
    }

    installed_now |= run_post_install_hooks(ctx, "python", &spec.post_install)?;
    Ok(installed_now)
}
