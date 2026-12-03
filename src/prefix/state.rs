use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::schema::{PrefixMode, RegistryEntry, RunnerKind, WindowsArch, WindowsVersion};
use crate::error::{Result, WinesmithError};

/// Current schema version for `winesmith-state.json`.
pub const STATE_VERSION: u32 = 1;

/// Filename stored at the root of each managed prefix directory.
pub const STATE_FILENAME: &str = "winesmith-state.json";

/// Recorded metadata for a single provisioned toolchain recipe inside a prefix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledRecipeState {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub path_entries: Vec<String>,
    #[serde(default)]
    pub env_vars: BTreeMap<String, String>,
}

/// Desired declarative prefix configuration compared against persisted state for drift checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesiredPrefixSpec {
    pub name: String,
    pub mode: PrefixMode,
    pub project_root: Option<PathBuf>,
    pub runner_id: String,
    pub runner_kind: RunnerKind,
    pub runner_is_proton: bool,
    pub windows_version: WindowsVersion,
    pub windows_arch: WindowsArch,
    pub mounts: BTreeMap<char, PathBuf>,
    pub symlinks: BTreeMap<String, PathBuf>,
    pub dll_overrides: BTreeMap<String, String>,
    pub registry: Vec<RegistryEntry>,
}

/// Persisted state saved inside `<prefix>/winesmith-state.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrefixState {
    pub state_version: u32,
    pub name: String,
    pub mode: PrefixMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_root: Option<PathBuf>,
    pub runner_id: String,
    pub runner_kind: RunnerKind,
    pub runner_is_proton: bool,
    pub windows_version: WindowsVersion,
    pub windows_arch: WindowsArch,
    #[serde(default)]
    pub crash_dialog_suppressed: bool,
    #[serde(default)]
    pub mounts: BTreeMap<char, PathBuf>,
    #[serde(default)]
    pub symlinks: BTreeMap<String, PathBuf>,
    #[serde(default)]
    pub dll_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub registry: Vec<RegistryEntry>,
    #[serde(default)]
    pub recipes: BTreeMap<String, InstalledRecipeState>,
    #[serde(default)]
    pub completed_hooks: Vec<String>,
}

/// Result of comparing persisted `PrefixState` against a `DesiredPrefixSpec`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftReport {
    pub breaking_reason: Option<String>,
    pub runner_updated: bool,
    pub windows_version_changed: bool,
    pub crash_dialog_needs_suppression: bool,
    pub mounts_changed: bool,
    pub symlinks_changed: bool,
    pub dll_overrides_changed: bool,
    pub registry_changed: bool,
}

impl DriftReport {
    /// Returns true if no reconciliation steps are required.
    pub fn is_clean(&self) -> bool {
        self.breaking_reason.is_none()
            && !self.runner_updated
            && !self.windows_version_changed
            && !self.crash_dialog_needs_suppression
            && !self.mounts_changed
            && !self.symlinks_changed
            && !self.dll_overrides_changed
            && !self.registry_changed
    }
}

impl PrefixState {
    /// Constructs a fresh `PrefixState` from a `DesiredPrefixSpec`.
    pub fn from_desired(spec: &DesiredPrefixSpec) -> Self {
        Self {
            state_version: STATE_VERSION,
            name: spec.name.clone(),
            mode: spec.mode,
            project_root: spec.project_root.clone(),
            runner_id: spec.runner_id.clone(),
            runner_kind: spec.runner_kind,
            runner_is_proton: spec.runner_is_proton,
            windows_version: spec.windows_version,
            windows_arch: spec.windows_arch,
            crash_dialog_suppressed: true,
            mounts: spec.mounts.clone(),
            symlinks: spec.symlinks.clone(),
            dll_overrides: spec.dll_overrides.clone(),
            registry: spec.registry.clone(),
            recipes: BTreeMap::new(),
            completed_hooks: Vec::new(),
        }
    }

    /// Loads `winesmith-state.json` from `prefix_dir`, returning `Ok(None)` if absent.
    pub fn load(prefix_dir: &Path) -> Result<Option<Self>> {
        let path = prefix_dir.join(STATE_FILENAME);
        if !path.is_file() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path).map_err(|source| WinesmithError::Io {
            action: "reading prefix state".to_string(),
            path: path.clone(),
            source,
        })?;
        let parsed: Self = serde_json::from_str(&raw).map_err(|err| WinesmithError::PrefixProvision {
            prefix: prefix_dir.to_path_buf(),
            reason: format!("corrupted `{STATE_FILENAME}`: {err}"),
            help: Some("Run `winesmith setup --reinstall` or remove the prefix with `winesmith env rm`.".to_string()),
        })?;
        Ok(Some(parsed))
    }

    /// Atomically persists `winesmith-state.json` into `prefix_dir`.
    pub fn save(&self, prefix_dir: &Path) -> Result<()> {
        fs::create_dir_all(prefix_dir).map_err(|source| WinesmithError::Io {
            action: "creating prefix directory for state file".to_string(),
            path: prefix_dir.to_path_buf(),
            source,
        })?;
        let path = prefix_dir.join(STATE_FILENAME);
        let tmp_path = prefix_dir.join(format!(".{STATE_FILENAME}.tmp-{}", std::process::id()));
        let body = serde_json::to_string_pretty(self).map_err(|err| WinesmithError::Io {
            action: "serializing prefix state".to_string(),
            path: path.clone(),
            source: std::io::Error::other(err.to_string()),
        })?;
        fs::write(&tmp_path, body).map_err(|source| WinesmithError::Io {
            action: "writing temporary prefix state".to_string(),
            path: tmp_path.clone(),
            source,
        })?;
        fs::rename(&tmp_path, &path).map_err(|source| {
            let _ = fs::remove_file(&tmp_path);
            WinesmithError::Io {
                action: "finalizing prefix state".to_string(),
                path,
                source,
            }
        })?;
        Ok(())
    }

    /// Compares this persisted state against `desired`, classifying breaking vs. safe in-place drift.
    pub fn detect_drift(&self, desired: &DesiredPrefixSpec) -> DriftReport {
        let mut breaking = Vec::new();
        if self.windows_arch != desired.windows_arch {
            breaking.push(format!(
                "architecture changed from `{}` to `{}`",
                self.windows_arch, desired.windows_arch
            ));
        }
        if self.runner_is_proton != desired.runner_is_proton {
            let old_layout = if self.runner_is_proton {
                "Proton (`pfx/drive_c`)"
            } else {
                "Wine (`drive_c`)"
            };
            let new_layout = if desired.runner_is_proton {
                "Proton (`pfx/drive_c`)"
            } else {
                "Wine (`drive_c`)"
            };
            breaking.push(format!(
                "runner layout changed from {old_layout} to {new_layout}"
            ));
        }

        DriftReport {
            breaking_reason: if breaking.is_empty() {
                None
            } else {
                Some(breaking.join("; "))
            },
            runner_updated: self.runner_id != desired.runner_id
                || self.runner_kind != desired.runner_kind,
            windows_version_changed: self.windows_version != desired.windows_version,
            crash_dialog_needs_suppression: !self.crash_dialog_suppressed,
            mounts_changed: self.mounts != desired.mounts,
            symlinks_changed: self.symlinks != desired.symlinks,
            dll_overrides_changed: self.dll_overrides != desired.dll_overrides,
            registry_changed: self.registry != desired.registry,
        }
    }

    /// Updates non-breaking fields in place after reconciliation succeeds.
    pub fn apply_reconciled(&mut self, desired: &DesiredPrefixSpec) {
        self.runner_id.clone_from(&desired.runner_id);
        self.runner_kind = desired.runner_kind;
        self.windows_version = desired.windows_version;
        self.crash_dialog_suppressed = true;
        self.mounts.clone_from(&desired.mounts);
        self.symlinks.clone_from(&desired.symlinks);
        self.dll_overrides.clone_from(&desired.dll_overrides);
        self.registry.clone_from(&desired.registry);
        if desired.project_root.is_some() {
            self.project_root.clone_from(&desired.project_root);
        }
    }
}
