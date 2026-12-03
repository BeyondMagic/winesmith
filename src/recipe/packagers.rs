use std::collections::BTreeMap;
use std::path::Path;

use crate::config::schema::{InnoToolchain, NsisToolchain, WindowsArch};
use crate::config::template::to_wine_path;
use crate::error::{Result, WinesmithError};
use crate::prefix::state::InstalledRecipeState;
use crate::recipe::{
    ArtifactRequest, RecipeContext, check_recipe_up_to_date, download_recipe_artifact,
    run_post_install_hooks, run_recipe_wine_argv,
};
use crate::runner::download::{ArchiveFormat, extract_archive_into};

/// Official Inno Setup GitHub Releases base URL (`jrsoftware/issrc`).
pub const INNO_BASE_URL: &str = "https://github.com/jrsoftware/issrc/releases/download";

/// Official NSIS 3 portable zip base URL on SourceForge.
pub const NSIS_BASE_URL: &str = "https://downloads.sourceforge.net/project/nsis/NSIS%203";

/// Builds the official Inno Setup installer URL for `version` and `arch`.
///
/// Inno Setup 7+ publishes separate `-x64.exe` and `-x86.exe` installers; Inno Setup 6.x omits the arch suffix.
pub fn inno_download_url(base_url: &str, version: &str, arch: WindowsArch) -> String {
    let trimmed = base_url.trim_end_matches('/');
    let clean_ver = version.trim();
    let tag_ver = clean_ver.replace('.', "_");
    let major = clean_ver
        .split('.')
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(6);

    let asset = if major >= 7 {
        let suffix = match arch {
            WindowsArch::Win64 => "-x64",
            WindowsArch::Win32 => "-x86",
        };
        format!("innosetup-{clean_ver}{suffix}.exe")
    } else {
        format!("innosetup-{clean_ver}.exe")
    };

    format!("{trimmed}/is-{tag_ver}/{asset}")
}

/// Builds the official NSIS portable zip download URL for `version`.
pub fn nsis_download_url(base_url: &str, version: &str) -> String {
    let trimmed = base_url.trim_end_matches('/');
    let clean_ver = version.trim();
    format!("{trimmed}/{clean_ver}/nsis-{clean_ver}.zip")
}

/// Provisions Inno Setup silently into `C:\tools\inno` and exposes `ISCC.exe` on `PATH`.
pub fn provision_inno(
    ctx: &mut RecipeContext<'_>,
    spec: &InnoToolchain,
    lockfile_changed: &mut bool,
) -> Result<bool> {
    let arch = ctx.config.windows.arch;
    let default_url = inno_download_url(&ctx.endpoints.inno_base_url, &spec.version, arch);
    let cache_filename = default_url
        .rsplit('/')
        .next()
        .unwrap_or("innosetup.exe")
        .to_string();
    let inno_dir = ctx.prefix.drive_c.join("tools").join("inno");

    let req = ArtifactRequest {
        recipe_key: "inno",
        version: &spec.version,
        arch,
        default_url: &default_url,
        cache_filename: &cache_filename,
        inline_sha256: spec.sha256.as_deref(),
    };

    let already_installed = check_recipe_up_to_date(
        ctx,
        &req,
        inno_dir.join("ISCC.exe").is_file(),
        None,
        lockfile_changed,
    )?;

    let mut installed_now = false;
    if !already_installed {
        let (url, cached) = download_recipe_artifact(ctx, &req, lockfile_changed)?;

        let installer_wine = to_wine_path(
            &cached.path.to_string_lossy(),
            Path::new("/"),
            &ctx.config.mounts,
        );

        run_recipe_wine_argv(
            ctx,
            vec![
                installer_wine,
                "/VERYSILENT".to_string(),
                "/SUPPRESSMSGBOXES".to_string(),
                "/NORESTART".to_string(),
                "/CURRENTUSER".to_string(),
                r"/DIR=C:\tools\inno".to_string(),
            ],
        )
        .map_err(|err| WinesmithError::RecipeError {
            recipe: "inno".to_string(),
            reason: format!("silent Inno Setup installation failed: {err}"),
            help: Some(
                "If Inno Setup requires a display handle on your runner, retry with `display = \"xvfb\"`."
                    .to_string(),
            ),
        })?;

        ctx.prefix.state.recipes.insert(
            "inno".to_string(),
            InstalledRecipeState {
                name: "inno".to_string(),
                version: spec.version.clone(),
                sha256: Some(cached.sha256),
                url: Some(url),
                path_entries: vec![r"C:\tools\inno".to_string()],
                env_vars: BTreeMap::new(),
            },
        );
        ctx.prefix.state.save(&ctx.prefix.location.dir)?;
        installed_now = true;
    }

    installed_now |= run_post_install_hooks(ctx, "inno", &spec.post_install)?;
    Ok(installed_now)
}

/// Provisions portable NSIS zip into `C:\tools\nsis` and exposes `makensis.exe` on `PATH`.
pub fn provision_nsis(
    ctx: &mut RecipeContext<'_>,
    spec: &NsisToolchain,
    lockfile_changed: &mut bool,
) -> Result<bool> {
    let arch = ctx.config.windows.arch;
    let default_url = nsis_download_url(&ctx.endpoints.nsis_base_url, &spec.version);
    let cache_filename = format!("nsis-{}.zip", spec.version.trim());
    let nsis_dir = ctx.prefix.drive_c.join("tools").join("nsis");

    let req = ArtifactRequest {
        recipe_key: "nsis",
        version: &spec.version,
        arch,
        default_url: &default_url,
        cache_filename: &cache_filename,
        inline_sha256: spec.sha256.as_deref(),
    };

    let already_installed = check_recipe_up_to_date(
        ctx,
        &req,
        nsis_dir.join("makensis.exe").is_file(),
        None,
        lockfile_changed,
    )?;

    let mut installed_now = false;
    if !already_installed {
        let (url, cached) = download_recipe_artifact(ctx, &req, lockfile_changed)?;
        extract_archive_into(&cached.path, ArchiveFormat::Zip, &nsis_dir, true)?;

        ctx.prefix.state.recipes.insert(
            "nsis".to_string(),
            InstalledRecipeState {
                name: "nsis".to_string(),
                version: spec.version.clone(),
                sha256: Some(cached.sha256),
                url: Some(url),
                path_entries: vec![r"C:\tools\nsis".to_string()],
                env_vars: BTreeMap::new(),
            },
        );
        ctx.prefix.state.save(&ctx.prefix.location.dir)?;
        installed_now = true;
    }

    installed_now |= run_post_install_hooks(ctx, "nsis", &spec.post_install)?;
    Ok(installed_now)
}
