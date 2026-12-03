use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::lockfile::compute_sha256_bytes;
use crate::config::schema::CustomToolchain;
use crate::config::template::to_wine_path;
use crate::error::{Result, WinesmithError};
use crate::prefix::init::{apply_dll_overrides, apply_registry_entries};
use crate::prefix::state::InstalledRecipeState;
use crate::recipe::{
    ArtifactRequest, RecipeContext, check_recipe_up_to_date, download_recipe_artifact,
    map_drive_c_path, record_completed_hook, run_post_install_hooks, run_recipe_wine_argv,
};
use crate::runner::download::{ArchiveFormat, extract_archive_into};
use crate::runner::{RunnerLayout, is_executable_file};

/// Provisions a user-declared `[toolchains.custom.<name>]` recipe primitive.
pub fn provision_custom(
    ctx: &mut RecipeContext<'_>,
    name: &str,
    spec: &CustomToolchain,
    lockfile_changed: &mut bool,
) -> Result<bool> {
    let recipe_key = format!("custom.{name}");
    let arch = ctx.config.windows.arch;
    let url_hash = &compute_sha256_bytes(spec.url.as_bytes())[..12];
    let filename = infer_download_filename(&spec.url, name, url_hash);

    let req = ArtifactRequest {
        recipe_key: &recipe_key,
        version: url_hash,
        arch,
        default_url: &spec.url,
        cache_filename: &filename,
        inline_sha256: spec.sha256.as_deref(),
    };

    let sentinel_present = match &spec.extract_to {
        Some(target) => map_drive_c_path(&ctx.prefix.drive_c, target)?.exists(),
        None => true,
    };

    let already_installed = check_recipe_up_to_date(
        ctx,
        &req,
        sentinel_present,
        Some(&spec.url),
        lockfile_changed,
    )?;

    let mut installed_now = false;
    if !already_installed {
        let (url, cached) = download_recipe_artifact(ctx, &req, lockfile_changed)?;
        install_custom_payload(ctx, &recipe_key, spec, &filename, &cached.path)?;
        apply_custom_prefix_tweaks(ctx, spec, arch)?;

        ctx.prefix.state.recipes.insert(
            recipe_key.clone(),
            InstalledRecipeState {
                name: recipe_key.clone(),
                version: url_hash.to_string(),
                sha256: Some(cached.sha256),
                url: Some(url),
                path_entries: spec.path.clone(),
                env_vars: spec.env.clone(),
            },
        );
        ctx.prefix.state.save(&ctx.prefix.location.dir)?;
        installed_now = true;
    } else if let Some(st) = ctx.prefix.state.recipes.get_mut(&recipe_key)
        && (st.path_entries != spec.path || st.env_vars != spec.env)
    {
        st.path_entries.clone_from(&spec.path);
        st.env_vars.clone_from(&spec.env);
        ctx.prefix.state.save(&ctx.prefix.location.dir)?;
    }

    if !spec.winetricks.is_empty() {
        run_winetricks_verbs(ctx, &recipe_key, &spec.winetricks)?;
    }

    installed_now |= run_post_install_hooks(ctx, &recipe_key, &spec.post_install)?;
    Ok(installed_now)
}

fn install_custom_payload(
    ctx: &RecipeContext<'_>,
    recipe_key: &str,
    spec: &CustomToolchain,
    filename: &str,
    cached_path: &Path,
) -> Result<()> {
    if let Some(extract_target) = &spec.extract_to {
        let format = ArchiveFormat::from_name(filename).ok_or_else(|| {
            WinesmithError::RecipeError {
                recipe: recipe_key.to_string(),
                reason: format!(
                    "unsupported archive extension for `{filename}` (expected `.zip`, `.tar.xz`, `.tar.gz`, or `.7z`)"
                ),
                help: None,
            }
        })?;
        let host_dest = map_drive_c_path(&ctx.prefix.drive_c, extract_target)?;
        return extract_archive_into(cached_path, format, &host_dest, false);
    }

    let installer_wine = to_wine_path(
        &cached_path.to_string_lossy(),
        Path::new("/"),
        &ctx.config.mounts,
    );
    let is_msi = Path::new(filename)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("msi"));

    let mut argv = if is_msi {
        vec!["msiexec".to_string(), "/i".to_string(), installer_wine]
    } else {
        vec![installer_wine]
    };
    argv.extend(spec.installer_args.iter().cloned());

    run_recipe_wine_argv(ctx, argv).map_err(|err| WinesmithError::RecipeError {
        recipe: recipe_key.to_string(),
        reason: format!("silent installer failed: {err}"),
        help: None,
    })
}

fn apply_custom_prefix_tweaks(
    ctx: &mut RecipeContext<'_>,
    spec: &CustomToolchain,
    arch: crate::config::schema::WindowsArch,
) -> Result<()> {
    if !spec.dll_overrides.is_empty() {
        apply_dll_overrides(
            ctx.runner,
            &ctx.prefix.location.dir,
            arch,
            &spec.dll_overrides,
        )?;
        for (k, v) in &spec.dll_overrides {
            ctx.prefix.state.dll_overrides.insert(k.clone(), v.clone());
        }
    }

    if !spec.registry.is_empty() {
        apply_registry_entries(ctx.runner, &ctx.prefix.location.dir, arch, &spec.registry)?;
        for entry in &spec.registry {
            if !ctx.prefix.state.registry.contains(entry) {
                ctx.prefix.state.registry.push(entry.clone());
            }
        }
    }

    Ok(())
}

/// Executes optional `winetricks -q <verb>` entries idempotently inside the active prefix.
pub fn run_winetricks_verbs(
    ctx: &mut RecipeContext<'_>,
    owner_label: &str,
    verbs: &[String],
) -> Result<()> {
    let pending: Vec<&String> = verbs
        .iter()
        .filter(|verb| {
            let sig = format!("winetricks:{verb}");
            ctx.reinstall || !ctx.prefix.state.completed_hooks.contains(&sig)
        })
        .collect();

    if pending.is_empty() {
        return Ok(());
    }

    let winetricks_bin = find_winetricks().ok_or_else(|| WinesmithError::RecipeError {
        recipe: owner_label.to_string(),
        reason: "`winetricks` is required by this manifest but was not found in host PATH"
            .to_string(),
        help: Some(
            "Install `winetricks` from your Linux package manager (e.g. `pacman -S winetricks` or `apt install winetricks`)."
                .to_string(),
        ),
    })?;

    let wine_prefix_for_tricks = if ctx.prefix.state.runner_is_proton {
        ctx.prefix.location.dir.join("pfx")
    } else {
        ctx.prefix.location.dir.clone()
    };

    for verb in pending {
        let mut cmd = Command::new(&winetricks_bin);
        cmd.args(["-q", verb])
            .env("WINEPREFIX", &wine_prefix_for_tricks)
            .env("WINEARCH", ctx.config.windows.arch.as_str())
            .env("WINEDEBUG", "-all")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());

        match &ctx.runner.layout {
            RunnerLayout::Wine {
                wine_bin,
                wineserver_bin,
                ..
            } => {
                cmd.env("WINE", wine_bin).env("WINESERVER", wineserver_bin);
            }
            RunnerLayout::Proton {
                wine_bin: Some(wine_bin),
                ..
            } => {
                cmd.env("WINE", wine_bin);
            }
            RunnerLayout::Proton { wine_bin: None, .. } => {}
        }

        let status = cmd.status().map_err(|source| WinesmithError::Io {
            action: format!("invoking winetricks for verb `{verb}`"),
            path: winetricks_bin.clone(),
            source,
        })?;

        if !status.success() {
            return Err(WinesmithError::RecipeError {
                recipe: owner_label.to_string(),
                reason: format!("`winetricks -q {verb}` failed with status {status}"),
                help: None,
            });
        }

        record_completed_hook(ctx, format!("winetricks:{verb}"))?;
    }

    Ok(())
}

fn find_winetricks() -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH")?;
    std::env::split_paths(&path_env)
        .map(|d| d.join("winetricks"))
        .find(|p| is_executable_file(p))
}

fn infer_download_filename(url: &str, name: &str, url_hash: &str) -> String {
    let clean = url.split(['?', '#']).next().unwrap_or(url);
    if let Some(last) = clean.rsplit('/').next()
        && !last.is_empty()
        && last.contains('.')
    {
        return format!("{name}-{url_hash}-{last}");
    }
    format!("{name}-{url_hash}.bin")
}
