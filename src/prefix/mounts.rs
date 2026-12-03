use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Component, Path, PathBuf};

use crate::error::{Result, WinesmithError};

/// Reconciles Windows drive-letter symlinks inside `<prefix>/dosdevices/`.
///
/// Reserved Wine drives (`c:` and `z:`) are never modified or removed.
pub fn sync_mounts(
    dosdevices_dir: &Path,
    desired: &BTreeMap<char, PathBuf>,
    previous: &BTreeMap<char, PathBuf>,
) -> Result<()> {
    fs::create_dir_all(dosdevices_dir).map_err(|source| WinesmithError::Io {
        action: "creating dosdevices directory".to_string(),
        path: dosdevices_dir.to_path_buf(),
        source,
    })?;

    // Unlink previously managed drive letters that were removed from config
    for &old_drive in previous.keys() {
        let lower = old_drive.to_ascii_lowercase();
        if matches!(lower, 'c' | 'z') || desired.contains_key(&lower) {
            continue;
        }
        let link_path = dosdevices_dir.join(format!("{lower}:"));
        if is_symlink(&link_path) {
            fs::remove_file(&link_path).map_err(|source| WinesmithError::Io {
                action: "removing stale drive mount".to_string(),
                path: link_path,
                source,
            })?;
        }
    }

    for (&drive, host_target) in desired {
        let lower = drive.to_ascii_lowercase();
        if !lower.is_ascii_lowercase() || matches!(lower, 'c' | 'z') {
            return Err(WinesmithError::PrefixProvision {
                prefix: dosdevices_dir.to_path_buf(),
                reason: format!("refusing to mount reserved or invalid drive `{drive}:`"),
                help: Some(
                    "Use a drive letter from `a` to `y`, excluding `c` and `z`.".to_string(),
                ),
            });
        }

        let link_path = dosdevices_dir.join(format!("{lower}:"));
        ensure_symlink(&link_path, host_target)?;
    }

    Ok(())
}

/// Reconciles host-to-prefix symlinks inside `drive_c`.
///
/// Empty host targets are skipped cleanly so projects with optional machine-local variables
/// (such as `game_compat_data = ""`) do not break prefix setup.
pub fn sync_symlinks(
    drive_c_dir: &Path,
    desired: &BTreeMap<String, PathBuf>,
    previous: &BTreeMap<String, PathBuf>,
) -> Result<BTreeMap<String, PathBuf>> {
    fs::create_dir_all(drive_c_dir).map_err(|source| WinesmithError::Io {
        action: "ensuring drive_c directory exists".to_string(),
        path: drive_c_dir.to_path_buf(),
        source,
    })?;

    // Remove previously managed symlinks that are no longer desired
    for old_rel in previous.keys() {
        if desired.contains_key(old_rel) {
            continue;
        }
        if let Ok(dest) = safe_join_drive_c(drive_c_dir, old_rel)
            && is_symlink(&dest)
        {
            fs::remove_file(&dest).map_err(|source| WinesmithError::Io {
                action: "removing stale drive_c symlink".to_string(),
                path: dest,
                source,
            })?;
        }
    }

    let mut applied = BTreeMap::new();
    for (rel_dest, host_src) in desired {
        if host_src.as_os_str().is_empty() {
            continue;
        }
        let dest = safe_join_drive_c(drive_c_dir, rel_dest)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|source| WinesmithError::Io {
                action: "creating parent directory for drive_c symlink".to_string(),
                path: parent.to_path_buf(),
                source,
            })?;
        }
        ensure_symlink(&dest, host_src)?;
        applied.insert(rel_dest.clone(), host_src.clone());
    }

    Ok(applied)
}

fn safe_join_drive_c(drive_c_dir: &Path, rel: &str) -> Result<PathBuf> {
    let normalized = rel.replace('\\', "/");
    let rel_path = Path::new(&normalized);
    if normalized.trim().is_empty() {
        return Err(WinesmithError::PrefixProvision {
            prefix: drive_c_dir.to_path_buf(),
            reason: "symlink destination inside drive_c cannot be empty".to_string(),
            help: None,
        });
    }

    for comp in rel_path.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(WinesmithError::PrefixProvision {
                    prefix: drive_c_dir.to_path_buf(),
                    reason: format!("unsafe symlink destination `{rel}` escapes drive_c boundary"),
                    help: Some(
                        "Use a relative path under drive_c without `..` components.".to_string(),
                    ),
                });
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }

    Ok(drive_c_dir.join(rel_path))
}

fn ensure_symlink(link_path: &Path, target: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(link_path) {
        if meta.file_type().is_symlink() {
            if let Ok(existing_target) = fs::read_link(link_path)
                && existing_target == target
            {
                return Ok(());
            }
            fs::remove_file(link_path).map_err(|source| WinesmithError::Io {
                action: "replacing existing symlink".to_string(),
                path: link_path.to_path_buf(),
                source,
            })?;
        } else {
            return Err(WinesmithError::PrefixProvision {
                prefix: link_path.to_path_buf(),
                reason: format!(
                    "cannot create symlink at `{}` because a regular file or directory already exists there",
                    link_path.display()
                ),
                help: Some(
                    "Remove the conflicting path manually or run `winesmith setup --reinstall`."
                        .to_string(),
                ),
            });
        }
    }

    symlink(target, link_path).map_err(|source| WinesmithError::Io {
        action: format!("creating symlink to `{}`", target.display()),
        path: link_path.to_path_buf(),
        source,
    })
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}
