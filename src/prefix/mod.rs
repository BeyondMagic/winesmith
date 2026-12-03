pub mod init;
pub mod mounts;
pub mod state;

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use fs4::fs_std::FileExt;
use serde::Serialize;

use crate::config::lockfile::compute_sha256_bytes;
use crate::config::schema::{
    PrefixMode, RegistryEntry, ResolvedConfig, RunnerKind, ToolchainsSection, WindowsArch,
    WindowsVersion,
};
use crate::error::{Result, WinesmithError};
use crate::prefix::init::{
    apply_dll_overrides, apply_registry_entries, apply_windows_version, boot_prefix,
    read_registered_windows_version, suppress_crash_dialogs,
};
use crate::prefix::mounts::{sync_mounts, sync_symlinks};
use crate::prefix::state::{DesiredPrefixSpec, PrefixState, STATE_FILENAME};
use crate::runner::{ResolvedRunnerBinary, RunnerLayout};

const LOCK_FILENAME: &str = ".winesmith.lock";

/// XDG base directory holding managed Wine/Proton prefixes.
#[derive(Debug, Clone)]
pub struct PrefixPaths {
    pub prefixes_dir: PathBuf,
}

impl PrefixPaths {
    /// Resolves `$XDG_DATA_HOME/winesmith/prefixes`.
    pub fn from_xdg() -> Result<Self> {
        let dirs = ProjectDirs::from("", "", "winesmith").ok_or_else(|| WinesmithError::Io {
            action: "resolving XDG prefix data directory".to_string(),
            path: PathBuf::from("~"),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "could not determine home directory",
            ),
        })?;
        Ok(Self {
            prefixes_dir: dirs.data_dir().join("prefixes"),
        })
    }

    /// Constructs explicit managed prefixes directory (useful for hermetic tests).
    pub fn new(prefixes_dir: PathBuf) -> Self {
        Self { prefixes_dir }
    }
}

/// Resolved filesystem coordinates for a prefix before provisioning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrefixLocation {
    pub name: String,
    pub mode: PrefixMode,
    pub dir: PathBuf,
    pub is_custom_dir: bool,
}

/// RAII advisory file lock guard on `<prefix>/.winesmith.lock`.
#[derive(Debug)]
pub struct PrefixLock {
    file: File,
    path: PathBuf,
}

impl PrefixLock {
    /// Acquires an exclusive advisory lock, blocking with a stderr notice if contended.
    pub fn acquire_exclusive(prefix_dir: &Path, quiet: bool) -> Result<Self> {
        let (mut file, lock_path) = open_lock_file(prefix_dir)?;

        let acquired_immediately = FileExt::try_lock_exclusive(&file).unwrap_or(false);
        if !acquired_immediately {
            if !quiet {
                eprintln!(
                    "Waiting for exclusive prefix lock on `{}`...",
                    prefix_dir.display()
                );
            }
            FileExt::lock_exclusive(&file).map_err(|source| WinesmithError::Io {
                action: "acquiring exclusive prefix lock".to_string(),
                path: lock_path.clone(),
                source,
            })?;
        }

        let _ = file.set_len(0);
        let _ = writeln!(file, "pid={}", std::process::id());
        let _ = file.flush();

        Ok(Self {
            file,
            path: lock_path,
        })
    }

    /// Acquires a shared advisory lock allowing concurrent read-only executions.
    pub fn acquire_shared(prefix_dir: &Path, quiet: bool) -> Result<Self> {
        let (file, lock_path) = open_lock_file(prefix_dir)?;

        let acquired_immediately = FileExt::try_lock_shared(&file).unwrap_or(false);
        if !acquired_immediately {
            if !quiet {
                eprintln!(
                    "Waiting for active prefix setup to finish on `{}`...",
                    prefix_dir.display()
                );
            }
            FileExt::lock_shared(&file).map_err(|source| WinesmithError::Io {
                action: "acquiring shared prefix lock".to_string(),
                path: lock_path.clone(),
                source,
            })?;
        }

        Ok(Self {
            file,
            path: lock_path,
        })
    }

    /// Returns the path of the underlying lock file.
    pub fn lock_path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrefixLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}

fn open_lock_file(prefix_dir: &Path) -> Result<(File, PathBuf)> {
    fs::create_dir_all(prefix_dir).map_err(|source| WinesmithError::Io {
        action: "creating prefix directory for lock file".to_string(),
        path: prefix_dir.to_path_buf(),
        source,
    })?;
    let lock_path = prefix_dir.join(LOCK_FILENAME);
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|source| WinesmithError::Io {
            action: "opening prefix lock file".to_string(),
            path: lock_path.clone(),
            source,
        })?;
    Ok((file, lock_path))
}

/// Ready-to-use prefix handle returned after `PrefixManager::ensure_ready`.
#[derive(Debug, Clone)]
pub struct PreparedPrefix {
    pub location: PrefixLocation,
    pub drive_c: PathBuf,
    pub dosdevices: PathBuf,
    pub state: PrefixState,
    pub was_created: bool,
    pub was_reconciled: bool,
}

/// Summary row for `winesmith env list [--json]`.
#[derive(Debug, Clone, Serialize)]
pub struct PrefixSummary {
    pub name: String,
    pub path: PathBuf,
    pub mode: Option<PrefixMode>,
    pub runner: Option<String>,
    pub windows: Option<WindowsVersion>,
    pub arch: Option<WindowsArch>,
    pub healthy: bool,
    pub recipes: Vec<String>,
}

/// Detailed payload for `winesmith env inspect <name> [--json]`.
#[derive(Debug, Clone, Serialize)]
pub struct PrefixInspectInfo {
    pub name: String,
    pub path: PathBuf,
    pub healthy: bool,
    pub registered_windows_version: Option<String>,
    pub state: Option<PrefixState>,
}

/// Candidate directory identified by `winesmith env prune`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PruneCandidate {
    pub name: String,
    pub path: PathBuf,
    pub reason: String,
    pub removed: bool,
}

/// Parameters required to provision or reconcile a Wine/Proton prefix.
#[derive(Debug, Clone)]
pub struct ProvisionRequest<'a> {
    pub config: &'a ResolvedConfig,
    pub runner: &'a ResolvedRunnerBinary,
    pub symlinks: BTreeMap<String, PathBuf>,
    pub dll_overrides: BTreeMap<String, String>,
    pub registry: Vec<RegistryEntry>,
    pub reinstall: bool,
}

/// Manages hybrid prefix addressing, locking, provisioning, drift reconciliation, and cleanup.
#[derive(Debug, Clone)]
pub struct PrefixManager {
    pub paths: PrefixPaths,
    pub quiet: bool,
}

impl PrefixManager {
    /// Creates a `PrefixManager` backed by host XDG data directories.
    pub fn from_host(quiet: bool) -> Result<Self> {
        Ok(Self {
            paths: PrefixPaths::from_xdg()?,
            quiet,
        })
    }

    /// Creates a `PrefixManager` with an explicit prefixes root (for hermetic tests).
    pub fn new(prefixes_dir: PathBuf, quiet: bool) -> Self {
        Self {
            paths: PrefixPaths::new(prefixes_dir),
            quiet,
        }
    }

    /// Computes the deterministic directory path for `config` + `runner` under hybrid scoping.
    pub fn resolve_location(&self, config: &ResolvedConfig, runner_id: &str) -> PrefixLocation {
        if let Some(explicit_dir) = &config.prefix.dir {
            let name = explicit_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("custom-prefix")
                .to_string();
            return PrefixLocation {
                name,
                mode: config.prefix.mode,
                dir: explicit_dir.clone(),
                is_custom_dir: true,
            };
        }

        match config.prefix.mode {
            PrefixMode::Shared => {
                let name = if let Some(explicit_name) = &config.prefix.name {
                    sanitize_name(explicit_name)
                } else {
                    let hash = compute_spec_hash(
                        runner_id,
                        config.windows.version,
                        config.windows.arch,
                        &config.toolchains,
                    );
                    format!("{}-{}-{hash}", config.windows.version, config.windows.arch)
                };
                PrefixLocation {
                    dir: self.paths.prefixes_dir.join(&name),
                    name,
                    mode: PrefixMode::Shared,
                    is_custom_dir: false,
                }
            }
            PrefixMode::Isolated => {
                let proj_slug = sanitize_name(&config.project_name);
                let target_suffix = config
                    .target
                    .as_deref()
                    .map(|t| format!("-{}", sanitize_name(t)))
                    .unwrap_or_default();
                let path_hash =
                    &compute_sha256_bytes(config.project_root.to_string_lossy().as_bytes())[..10];
                let name = format!("project-{proj_slug}{target_suffix}-{path_hash}");
                PrefixLocation {
                    dir: self.paths.prefixes_dir.join(&name),
                    name,
                    mode: PrefixMode::Isolated,
                    is_custom_dir: false,
                }
            }
        }
    }

    /// Boots a new prefix or idempotently reconciles an existing prefix under an exclusive lock.
    pub fn ensure_ready(&self, req: &ProvisionRequest<'_>) -> Result<PreparedPrefix> {
        let location = self.resolve_location(req.config, &req.runner.id);
        let is_proton = matches!(req.runner.layout, RunnerLayout::Proton { .. });
        let drive_c = req.runner.drive_c_path(&location.dir);
        let dosdevices = req.runner.dosdevices_path(&location.dir);

        let desired = DesiredPrefixSpec {
            name: location.name.clone(),
            mode: location.mode,
            project_root: (location.mode == PrefixMode::Isolated)
                .then(|| req.config.project_root.clone()),
            runner_id: req.runner.id.clone(),
            runner_kind: req.runner.kind,
            runner_is_proton: is_proton,
            windows_version: req.config.windows.version,
            windows_arch: req.config.windows.arch,
            mounts: req.config.mounts.clone(),
            symlinks: req.symlinks.clone(),
            dll_overrides: req.dll_overrides.clone(),
            registry: req.registry.clone(),
        };

        let _guard = PrefixLock::acquire_exclusive(&location.dir, self.quiet)?;

        if req.reinstall {
            clean_prefix_contents(&location.dir)?;
        }

        let existing_state = PrefixState::load(&location.dir)?;
        let prefix_exists = drive_c.is_dir() && existing_state.is_some();

        if let Some(mut state) = existing_state
            && prefix_exists
        {
            let drift = state.detect_drift(&desired);
            if let Some(reason) = drift.breaking_reason {
                return Err(WinesmithError::PrefixDrift {
                    name: location.name,
                    reason,
                    help: "Run `winesmith setup --reinstall` to rebuild this prefix cleanly, or remove it with `winesmith env rm <name>`.".to_string(),
                });
            }

            if drift.is_clean() {
                return Ok(PreparedPrefix {
                    location,
                    drive_c,
                    dosdevices,
                    state,
                    was_created: false,
                    was_reconciled: false,
                });
            }

            self.reconcile_in_place(
                req,
                &location.dir,
                &drive_c,
                &dosdevices,
                &mut state,
                &desired,
                &drift,
            )?;
            return Ok(PreparedPrefix {
                location,
                drive_c,
                dosdevices,
                state,
                was_created: false,
                was_reconciled: true,
            });
        }

        // Fresh boot (or recovery of incomplete prefix missing state.json/drive_c)
        let state = self.provision_fresh(req, &location.dir, &drive_c, &dosdevices, &desired)?;
        Ok(PreparedPrefix {
            location,
            drive_c,
            dosdevices,
            state,
            was_created: true,
            was_reconciled: false,
        })
    }

    fn provision_fresh(
        &self,
        req: &ProvisionRequest<'_>,
        prefix_dir: &Path,
        drive_c: &Path,
        dosdevices: &Path,
        desired: &DesiredPrefixSpec,
    ) -> Result<PrefixState> {
        let arch = req.config.windows.arch;
        boot_prefix(req.runner, prefix_dir, arch)?;
        apply_windows_version(req.runner, prefix_dir, arch, req.config.windows.version)?;
        suppress_crash_dialogs(req.runner, prefix_dir, arch)?;
        sync_mounts(dosdevices, &desired.mounts, &BTreeMap::new())?;
        let applied_symlinks = sync_symlinks(drive_c, &desired.symlinks, &BTreeMap::new())?;
        apply_dll_overrides(req.runner, prefix_dir, arch, &desired.dll_overrides)?;
        apply_registry_entries(req.runner, prefix_dir, arch, &desired.registry)?;

        let mut state = PrefixState::from_desired(desired);
        state.symlinks = applied_symlinks;
        state.save(prefix_dir)?;
        let _ = self.quiet;
        Ok(state)
    }

    #[allow(clippy::too_many_arguments)]
    fn reconcile_in_place(
        &self,
        req: &ProvisionRequest<'_>,
        prefix_dir: &Path,
        drive_c: &Path,
        dosdevices: &Path,
        state: &mut PrefixState,
        desired: &DesiredPrefixSpec,
        drift: &state::DriftReport,
    ) -> Result<()> {
        let arch = req.config.windows.arch;
        if drift.windows_version_changed {
            apply_windows_version(req.runner, prefix_dir, arch, desired.windows_version)?;
        }
        if drift.crash_dialog_needs_suppression {
            suppress_crash_dialogs(req.runner, prefix_dir, arch)?;
        }
        if drift.mounts_changed {
            sync_mounts(dosdevices, &desired.mounts, &state.mounts)?;
        }
        let applied_symlinks = if drift.symlinks_changed {
            sync_symlinks(drive_c, &desired.symlinks, &state.symlinks)?
        } else {
            state.symlinks.clone()
        };
        if drift.dll_overrides_changed {
            apply_dll_overrides(req.runner, prefix_dir, arch, &desired.dll_overrides)?;
        }
        if drift.registry_changed {
            apply_registry_entries(req.runner, prefix_dir, arch, &desired.registry)?;
        }

        state.apply_reconciled(desired);
        state.symlinks = applied_symlinks;
        state.save(prefix_dir)?;
        let _ = self.quiet;
        Ok(())
    }

    /// Lists all managed prefixes under `self.paths.prefixes_dir`.
    pub fn list(&self) -> Result<Vec<PrefixSummary>> {
        if !self.paths.prefixes_dir.is_dir() {
            return Ok(Vec::new());
        }

        let mut out = Vec::new();
        let entries =
            fs::read_dir(&self.paths.prefixes_dir).map_err(|source| WinesmithError::Io {
                action: "listing managed prefixes".to_string(),
                path: self.paths.prefixes_dir.clone(),
                source,
            })?;

        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !path.is_dir() || name.starts_with('.') {
                continue;
            }

            let state = PrefixState::load(&path).ok().flatten();
            let healthy = is_prefix_healthy(&path, state.as_ref());
            let summary = match state {
                Some(st) => PrefixSummary {
                    name: name.to_string(),
                    path,
                    mode: Some(st.mode),
                    runner: Some(st.runner_id),
                    windows: Some(st.windows_version),
                    arch: Some(st.windows_arch),
                    healthy,
                    recipes: st.recipes.keys().cloned().collect(),
                },
                None => PrefixSummary {
                    name: name.to_string(),
                    path,
                    mode: None,
                    runner: None,
                    windows: None,
                    arch: None,
                    healthy: false,
                    recipes: Vec::new(),
                },
            };
            out.push(summary);
        }

        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Inspects detailed metadata and registry Windows version for a named managed prefix.
    pub fn inspect(&self, name: &str) -> Result<PrefixInspectInfo> {
        let dir = self.find_managed_dir(name)?;
        let state = PrefixState::load(&dir)?;
        let healthy = is_prefix_healthy(&dir, state.as_ref());
        let is_proton = state
            .as_ref()
            .map_or_else(|| dir.join("pfx").is_dir(), |s| s.runner_is_proton);
        let registered_windows_version = read_registered_windows_version(&dir, is_proton);

        Ok(PrefixInspectInfo {
            name: name.to_string(),
            path: dir,
            healthy,
            registered_windows_version,
            state,
        })
    }

    /// Removes a managed prefix directory after acquiring an exclusive lock.
    pub fn remove(&self, name: &str) -> Result<PathBuf> {
        let dir = self.find_managed_dir(name)?;
        let lock = PrefixLock::acquire_exclusive(&dir, self.quiet)?;
        drop(lock);
        fs::remove_dir_all(&dir).map_err(|source| WinesmithError::Io {
            action: "removing managed prefix directory".to_string(),
            path: dir.clone(),
            source,
        })?;
        Ok(dir)
    }

    /// Removes incomplete/corrupted prefixes and isolated prefixes whose `project_root` no longer exists.
    pub fn prune(&self, dry_run: bool) -> Result<Vec<PruneCandidate>> {
        if !self.paths.prefixes_dir.is_dir() {
            return Ok(Vec::new());
        }

        let mut candidates = Vec::new();
        let entries =
            fs::read_dir(&self.paths.prefixes_dir).map_err(|source| WinesmithError::Io {
                action: "scanning prefixes for prune".to_string(),
                path: self.paths.prefixes_dir.clone(),
                source,
            })?;

        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !path.is_dir() || name.starts_with('.') {
                continue;
            }

            let reason = match PrefixState::load(&path) {
                Err(_) => Some(format!("corrupted `{STATE_FILENAME}`")),
                Ok(None) => Some(format!("incomplete prefix (missing `{STATE_FILENAME}`)")),
                Ok(Some(st)) if !is_prefix_healthy(&path, Some(&st)) => {
                    Some("incomplete prefix (missing `drive_c`)".to_string())
                }
                Ok(Some(st)) if st.mode == PrefixMode::Isolated => match &st.project_root {
                    Some(proj) if !proj.exists() => Some(format!(
                        "isolated prefix for deleted project `{}`",
                        proj.display()
                    )),
                    _ => None,
                },
                Ok(Some(_)) => None,
            };

            if let Some(reason) = reason {
                let removed = if dry_run {
                    false
                } else {
                    let lock = PrefixLock::acquire_exclusive(&path, self.quiet)?;
                    drop(lock);
                    fs::remove_dir_all(&path).map_err(|source| WinesmithError::Io {
                        action: "pruning prefix directory".to_string(),
                        path: path.clone(),
                        source,
                    })?;
                    true
                };

                candidates.push(PruneCandidate {
                    name: name.to_string(),
                    path,
                    reason,
                    removed,
                });
            }
        }

        candidates.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(candidates)
    }

    fn find_managed_dir(&self, name: &str) -> Result<PathBuf> {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') || trimmed == ".."
        {
            return Err(WinesmithError::PrefixNotFound {
                name: name.to_string(),
                help: "Run `winesmith env list` to view managed prefix names.".to_string(),
            });
        }
        let dir = self.paths.prefixes_dir.join(trimmed);
        if !dir.is_dir() {
            return Err(WinesmithError::PrefixNotFound {
                name: trimmed.to_string(),
                help: "Run `winesmith env list` to view managed prefix names.".to_string(),
            });
        }
        Ok(dir)
    }
}

fn is_prefix_healthy(dir: &Path, state: Option<&PrefixState>) -> bool {
    let Some(st) = state else {
        return false;
    };
    let drive_c = if st.runner_is_proton {
        dir.join("pfx").join("drive_c")
    } else {
        dir.join("drive_c")
    };
    drive_c.is_dir()
}

/// Removes all entries inside `prefix_dir` except the active `.winesmith.lock` file.
fn clean_prefix_contents(prefix_dir: &Path) -> Result<()> {
    if !prefix_dir.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(prefix_dir).map_err(|source| WinesmithError::Io {
        action: "cleaning prefix directory for reinstall".to_string(),
        path: prefix_dir.to_path_buf(),
        source,
    })?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_name().and_then(|n| n.to_str()) == Some(LOCK_FILENAME) {
            continue;
        }
        if path.is_dir() && !path.is_symlink() {
            fs::remove_dir_all(&path).map_err(|source| WinesmithError::Io {
                action: "removing subdirectory during prefix reinstall".to_string(),
                path,
                source,
            })?;
        } else {
            fs::remove_file(&path).map_err(|source| WinesmithError::Io {
                action: "removing file during prefix reinstall".to_string(),
                path,
                source,
            })?;
        }
    }
    Ok(())
}

fn compute_spec_hash(
    runner_id: &str,
    version: WindowsVersion,
    arch: WindowsArch,
    toolchains: &ToolchainsSection,
) -> String {
    let mut parts = vec![
        format!("runner={runner_id}"),
        format!("win={version}"),
        format!("arch={arch}"),
    ];
    if let Some(d) = &toolchains.dotnet {
        parts.push(format!("dotnet={}", d.version));
    }
    if let Some(p) = &toolchains.python {
        parts.push(format!("python={}", p.version));
    }
    if let Some(i) = &toolchains.inno {
        parts.push(format!("inno={}", i.version));
    }
    if let Some(n) = &toolchains.nsis {
        parts.push(format!("nsis={}", n.version));
    }
    for verb in &toolchains.winetricks {
        parts.push(format!("winetricks={verb}"));
    }
    for (name, custom) in &toolchains.custom {
        parts.push(format!("custom:{name}={}", custom.url));
    }
    let joined = parts.join("|");
    compute_sha256_bytes(joined.as_bytes())[..10].to_string()
}

fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['-', '.']);
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Helper for computing runner identifier string without needing a downloaded binary
/// (used by `winesmith env path` to compute deterministic paths offline).
pub fn expected_runner_id(kind: RunnerKind, version: Option<&str>, path: Option<&Path>) -> String {
    match kind {
        RunnerKind::Kron4ek => crate::runner::kron4ek::Kron4ekSpec::parse(version)
            .map_or_else(|_| "kron4ek-default".to_string(), |s| s.runner_id()),
        RunnerKind::System => match path {
            Some(p) => {
                let sanitized = p
                    .display()
                    .to_string()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>()
                    .trim_matches('-')
                    .to_string();
                format!("wine-{sanitized}")
            }
            None => "system".to_string(),
        },
        RunnerKind::Proton => format!("proton-{}", sanitize_name(version.unwrap_or("auto"))),
        RunnerKind::GeProton => format!("ge-proton-{}", sanitize_name(version.unwrap_or("auto"))),
    }
}
