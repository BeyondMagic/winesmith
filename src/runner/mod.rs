pub mod download;
pub mod kron4ek;
pub mod proton;
pub mod system;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::config::lockfile::{LockedRunner, Lockfile};
use crate::config::schema::{DEFAULT_KRON4EK_VERSION, ResolvedRunner, RunnerKind, RunnerSection};
use crate::error::{Result, WinesmithError};
use crate::runner::download::{
    ArchiveFormat, DownloadClient, DownloadRequest, extract_archive_atomic, parse_checksum_manifest,
};
use crate::runner::kron4ek::{KRON4EK_RELEASES_BASE_URL, Kron4ekSpec};
use crate::runner::proton::{
    GE_PROTON_RELEASES_BASE_URL, LocalProtonInstall, candidate_steam_roots, discover_local_protons,
    ge_proton_candidates, to_resolved_proton,
};

const RUNNER_META_FILENAME: &str = "winesmith-runner.json";

/// XDG directories for cached runner archives and extracted portable runners.
#[derive(Debug, Clone)]
pub struct RunnerPaths {
    pub cache_dir: PathBuf,
    pub runners_dir: PathBuf,
}

impl RunnerPaths {
    /// Resolves default XDG data and cache paths (`~/.cache/winesmith/downloads` and
    /// `~/.local/share/winesmith/runners`).
    pub fn from_xdg() -> Result<Self> {
        let dirs = ProjectDirs::from("", "", "winesmith").ok_or_else(|| WinesmithError::Io {
            action: "resolving XDG directories".to_string(),
            path: PathBuf::from("~"),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "could not determine home directory",
            ),
        })?;
        Ok(Self {
            cache_dir: dirs.cache_dir().join("downloads"),
            runners_dir: dirs.data_dir().join("runners"),
        })
    }

    /// Constructs explicit cache and runners directories (useful for hermetic tests).
    pub fn new(cache_dir: PathBuf, runners_dir: PathBuf) -> Self {
        Self {
            cache_dir,
            runners_dir,
        }
    }
}

/// Concrete executable layout distinguishing vanilla/Kron4ek Wine from Steam/GE Proton.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum RunnerLayout {
    Wine {
        wine_bin: PathBuf,
        wineserver_bin: PathBuf,
        winecfg_bin: Option<PathBuf>,
        arch_wow64: bool,
    },
    Proton {
        proton_bin: PathBuf,
        steam_compat_client: PathBuf,
        wine_bin: Option<PathBuf>,
    },
}

/// Fully resolved Wine or Proton runner ready for prefix boot and command execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedRunnerBinary {
    pub id: String,
    pub kind: RunnerKind,
    pub version: String,
    pub root_dir: PathBuf,
    pub layout: RunnerLayout,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

impl ResolvedRunnerBinary {
    /// Returns the normalized `drive_c` directory inside `prefix_dir` (`pfx/drive_c` for Proton).
    pub fn drive_c_path(&self, prefix_dir: &Path) -> PathBuf {
        match self.layout {
            RunnerLayout::Wine { .. } => prefix_dir.join("drive_c"),
            RunnerLayout::Proton { .. } => prefix_dir.join("pfx").join("drive_c"),
        }
    }

    /// Returns the normalized `dosdevices` directory inside `prefix_dir`.
    pub fn dosdevices_path(&self, prefix_dir: &Path) -> PathBuf {
        match self.layout {
            RunnerLayout::Wine { .. } => prefix_dir.join("dosdevices"),
            RunnerLayout::Proton { .. } => prefix_dir.join("pfx").join("dosdevices"),
        }
    }

    /// Returns a `LockedRunner` entry when this runner was downloaded from a verifiable URL.
    pub fn to_locked_runner(&self) -> Option<LockedRunner> {
        let (url, sha256) = (self.source_url.as_ref()?, self.sha256.as_ref()?);
        Some(LockedRunner {
            kind: self.kind,
            version: self.version.clone(),
            url: url.clone(),
            sha256: sha256.clone(),
        })
    }
}

/// Persisted metadata stored at `<runners_dir>/<id>/winesmith-runner.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerMetadata {
    pub id: String,
    pub kind: RunnerKind,
    pub version: String,
    pub source_url: String,
    pub sha256: String,
    pub is_wow64: bool,
}

/// Summary of locally detected host runners returned by `winesmith runner detect`.
#[derive(Debug, Clone, Serialize)]
pub struct DetectedRunners {
    pub system_wine: Option<ResolvedRunnerBinary>,
    pub local_protons: Vec<LocalProtonInstall>,
}

/// Summary row for an installed portable runner returned by `winesmith runner list`.
#[derive(Debug, Clone, Serialize)]
pub struct InstalledRunnerInfo {
    pub id: String,
    pub kind: RunnerKind,
    pub version: String,
    pub path: PathBuf,
    pub sha256: Option<String>,
    pub source_url: Option<String>,
}

/// Orchestrates portable runner downloads, verification, caching, listing, and local detection.
#[derive(Debug, Clone)]
pub struct RunnerManager {
    pub paths: RunnerPaths,
    pub steam_root: Option<PathBuf>,
    pub kron4ek_base_url: String,
    pub ge_proton_base_url: String,
    pub path_env: Option<OsString>,
    pub quiet: bool,
}

impl RunnerManager {
    /// Creates a `RunnerManager` using host XDG directories and live `PATH`.
    pub fn from_host(steam_root: Option<PathBuf>, quiet: bool) -> Result<Self> {
        Ok(Self {
            paths: RunnerPaths::from_xdg()?,
            steam_root,
            kron4ek_base_url: KRON4EK_RELEASES_BASE_URL.to_string(),
            ge_proton_base_url: GE_PROTON_RELEASES_BASE_URL.to_string(),
            path_env: std::env::var_os("PATH"),
            quiet,
        })
    }

    /// Resolves (and downloads if portable and absent) the runner described by `spec`.
    pub fn resolve(
        &self,
        spec: &ResolvedRunner,
        lockfile: Option<&Lockfile>,
        locked: bool,
    ) -> Result<ResolvedRunnerBinary> {
        match spec.kind {
            RunnerKind::Kron4ek => self.resolve_kron4ek(spec.version.as_deref(), lockfile, locked),
            RunnerKind::System => system::resolve(spec.path.as_deref(), self.path_env.as_deref()),
            RunnerKind::Proton => {
                let roots = candidate_steam_roots(self.steam_root.as_deref());
                proton::resolve_local(spec.path.as_deref(), spec.version.as_deref(), &roots)
            }
            RunnerKind::GeProton => {
                self.resolve_ge_proton(spec.version.as_deref(), lockfile, locked)
            }
        }
    }

    /// Installs a portable runner from a CLI spec string (e.g. `kron4ek:10.0-staging-amd64-wow64`).
    pub fn install_spec(
        &self,
        raw_spec: &str,
        lockfile: Option<&Lockfile>,
        locked: bool,
    ) -> Result<ResolvedRunnerBinary> {
        let parsed = RunnerSection::parse_spec(raw_spec)?;
        let kind = parsed.kind.unwrap_or(RunnerKind::Kron4ek);
        let version = match kind {
            RunnerKind::Kron4ek => Some(
                parsed
                    .version
                    .unwrap_or_else(|| DEFAULT_KRON4EK_VERSION.to_string()),
            ),
            RunnerKind::GeProton => {
                if parsed.version.is_none() {
                    return Err(WinesmithError::InvalidCliArg {
                        arg: raw_spec.to_string(),
                        reason: "`ge-proton` install requires an explicit release tag".to_string(),
                        help: Some(
                            "Example: `winesmith runner install ge-proton:GE-Proton11-16`"
                                .to_string(),
                        ),
                    });
                }
                parsed.version
            }
            RunnerKind::System | RunnerKind::Proton => {
                return Err(WinesmithError::InvalidCliArg {
                    arg: raw_spec.to_string(),
                    reason: format!("runner kind `{kind}` is resolved locally and cannot be downloaded via `runner install`"),
                    help: Some(
                        "Use `winesmith runner detect` for local Wine/Proton, or install a `kron4ek:<tag>` / `ge-proton:<tag>` runner."
                            .to_string(),
                    ),
                });
            }
        };

        let resolved = ResolvedRunner {
            kind,
            version,
            path: parsed.path,
        };
        self.resolve(&resolved, lockfile, locked)
    }

    /// Lists all extracted portable runners stored under `self.paths.runners_dir`.
    pub fn list_installed(&self) -> Result<Vec<InstalledRunnerInfo>> {
        if !self.paths.runners_dir.is_dir() {
            return Ok(Vec::new());
        }

        let mut list = Vec::new();
        let entries =
            fs::read_dir(&self.paths.runners_dir).map_err(|source| WinesmithError::Io {
                action: "listing installed runners".to_string(),
                path: self.paths.runners_dir.clone(),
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

            let meta_path = path.join(RUNNER_META_FILENAME);
            if let Ok(raw) = fs::read_to_string(&meta_path)
                && let Ok(meta) = serde_json::from_str::<RunnerMetadata>(&raw)
            {
                list.push(InstalledRunnerInfo {
                    id: meta.id,
                    kind: meta.kind,
                    version: meta.version,
                    path,
                    sha256: Some(meta.sha256),
                    source_url: Some(meta.source_url),
                });
                continue;
            }

            // Fallback for manually placed directories without metadata JSON
            let (kind, version) = infer_kind_and_version(name);
            list.push(InstalledRunnerInfo {
                id: name.to_string(),
                kind,
                version,
                path,
                sha256: None,
                source_url: None,
            });
        }

        list.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(list)
    }

    /// Removes an installed portable runner by ID (e.g. `kron4ek-10.0-staging-amd64-wow64`)
    /// or spec (`kron4ek:10.0-staging-amd64-wow64`).
    pub fn remove(&self, id_or_spec: &str) -> Result<PathBuf> {
        let candidate_id = normalize_runner_id(id_or_spec);
        let direct = self.paths.runners_dir.join(id_or_spec.trim());
        let target = if direct.is_dir() {
            direct
        } else {
            self.paths.runners_dir.join(&candidate_id)
        };

        if !target.is_dir() {
            return Err(WinesmithError::RunnerNotFound {
                spec: id_or_spec.to_string(),
                help: "Run `winesmith runner list` to see installed portable runner IDs."
                    .to_string(),
            });
        }

        fs::remove_dir_all(&target).map_err(|source| WinesmithError::Io {
            action: "removing portable runner directory".to_string(),
            path: target.clone(),
            source,
        })?;

        Ok(target)
    }

    /// Detects host system Wine and all local Steam Proton / `compatibilitytools.d` installs.
    pub fn detect_local(&self) -> DetectedRunners {
        let system_wine = system::resolve(None, self.path_env.as_deref()).ok();
        let roots = candidate_steam_roots(self.steam_root.as_deref());
        let local_protons = discover_local_protons(&roots);
        DetectedRunners {
            system_wine,
            local_protons,
        }
    }

    fn resolve_kron4ek(
        &self,
        raw_version: Option<&str>,
        lockfile: Option<&Lockfile>,
        locked: bool,
    ) -> Result<ResolvedRunnerBinary> {
        let spec = Kron4ekSpec::parse(raw_version)?;
        let locked_entry = if locked {
            let lock = lockfile.ok_or_else(|| WinesmithError::LockfileMissing {
                path: PathBuf::from("winesmith.lock"),
            })?;
            Some(lock.require_runner(RunnerKind::Kron4ek, &spec.canonical_version)?)
        } else {
            lockfile.and_then(|l| {
                l.require_runner(RunnerKind::Kron4ek, &spec.canonical_version)
                    .ok()
            })
        };

        let runner_dir = self.paths.runners_dir.join(spec.runner_id());
        if let Some(existing_dir) = kron4ek::find_existing_dir(&self.paths.runners_dir, &spec) {
            let meta = read_runner_meta(&existing_dir);
            let meta_matches_lock = match (locked_entry, &meta) {
                (Some(le), Some(m)) => m.sha256.eq_ignore_ascii_case(&le.sha256),
                (Some(_), None) => !locked,
                (None, _) => true,
            };
            if meta_matches_lock {
                let layout = kron4ek::locate_binaries(&existing_dir, spec.is_wow64)?;
                return Ok(ResolvedRunnerBinary {
                    id: spec.runner_id(),
                    kind: RunnerKind::Kron4ek,
                    version: spec.canonical_version,
                    root_dir: existing_dir,
                    layout,
                    source_url: meta
                        .as_ref()
                        .map(|m| m.source_url.clone())
                        .or_else(|| locked_entry.map(|l| l.url.clone())),
                    sha256: meta
                        .as_ref()
                        .map(|m| m.sha256.clone())
                        .or_else(|| locked_entry.map(|l| l.sha256.clone())),
                });
            }
        }

        let client = DownloadClient::new(self.quiet);
        let url = locked_entry.map_or_else(
            || spec.archive_url(&self.kron4ek_base_url),
            |l| l.url.clone(),
        );

        let expected_sha256 = if let Some(le) = locked_entry {
            Some(le.sha256.clone())
        } else {
            self.fetch_kron4ek_upstream_sha256(&client, &spec)?
        };

        let cached = client.download_cached(
            &self.paths.cache_dir,
            &DownloadRequest {
                label: &spec.asset_name,
                url: &url,
                cache_filename: &spec.asset_name,
                expected_sha256: expected_sha256.as_deref(),
                expected_sha512: None,
            },
        )?;

        extract_archive_atomic(&cached.path, ArchiveFormat::TarXz, &runner_dir)?;
        let layout = kron4ek::locate_binaries(&runner_dir, spec.is_wow64)?;

        write_runner_meta(
            &runner_dir,
            &RunnerMetadata {
                id: spec.runner_id(),
                kind: RunnerKind::Kron4ek,
                version: spec.canonical_version.clone(),
                source_url: url.clone(),
                sha256: cached.sha256.clone(),
                is_wow64: spec.is_wow64,
            },
        )?;

        Ok(ResolvedRunnerBinary {
            id: spec.runner_id(),
            kind: RunnerKind::Kron4ek,
            version: spec.canonical_version,
            root_dir: runner_dir,
            layout,
            source_url: Some(url),
            sha256: Some(cached.sha256),
        })
    }

    fn fetch_kron4ek_upstream_sha256(
        &self,
        client: &DownloadClient,
        spec: &Kron4ekSpec,
    ) -> Result<Option<String>> {
        let sum_url = spec.checksum_url(&self.kron4ek_base_url);
        if let Some(sum_text) = client.fetch_text_optional(&sum_url)? {
            let parsed = parse_checksum_manifest(&sum_text, &spec.asset_name);
            if parsed.is_none() && !self.quiet {
                eprintln!(
                    "warning: upstream `{sum_url}` did not list `{}`; proceeding without upstream SHA-256 check",
                    spec.asset_name
                );
            }
            Ok(parsed)
        } else {
            if !self.quiet {
                eprintln!(
                    "warning: upstream checksum file `{sum_url}` not found (404); proceeding without upstream SHA-256 check"
                );
            }
            Ok(None)
        }
    }

    fn resolve_ge_proton(
        &self,
        raw_version: Option<&str>,
        lockfile: Option<&Lockfile>,
        locked: bool,
    ) -> Result<ResolvedRunnerBinary> {
        let Some(tag) = raw_version.map(str::trim).filter(|s| !s.is_empty()) else {
            return Err(WinesmithError::InvalidCliArg {
                arg: "runner.version".to_string(),
                reason: "`ge-proton` runner requires an explicit release tag".to_string(),
                help: Some("Example: `version = \"GE-Proton11-16\"`".to_string()),
            });
        };

        let locked_entry = if locked {
            let lock = lockfile.ok_or_else(|| WinesmithError::LockfileMissing {
                path: PathBuf::from("winesmith.lock"),
            })?;
            Some(lock.require_runner(RunnerKind::GeProton, tag)?)
        } else {
            lockfile.and_then(|l| l.require_runner(RunnerKind::GeProton, tag).ok())
        };

        let runner_id = format!("ge-proton-{tag}");
        let runner_dir = self.paths.runners_dir.join(&runner_id);
        let steam_compat_client = candidate_steam_roots(self.steam_root.as_deref())
            .into_iter()
            .find(|p| p.is_dir())
            .unwrap_or_else(|| runner_dir.clone());

        if runner_dir.is_dir() && is_executable_file(&runner_dir.join("proton")) {
            let meta = read_runner_meta(&runner_dir);
            let meta_matches_lock = match (locked_entry, &meta) {
                (Some(le), Some(m)) => m.sha256.eq_ignore_ascii_case(&le.sha256),
                (Some(_), None) => !locked,
                (None, _) => true,
            };
            if meta_matches_lock {
                return Ok(to_resolved_proton(
                    tag,
                    RunnerKind::GeProton,
                    runner_dir.clone(),
                    runner_dir.join("proton"),
                    steam_compat_client,
                    meta.as_ref()
                        .map(|m| m.source_url.clone())
                        .or_else(|| locked_entry.map(|l| l.url.clone())),
                    meta.as_ref()
                        .map(|m| m.sha256.clone())
                        .or_else(|| locked_entry.map(|l| l.sha256.clone())),
                ));
            }
        }

        let client = DownloadClient::new(self.quiet);
        let (url, cached) = if let Some(le) = locked_entry {
            let cache_name = le
                .url
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("ge-proton.tar.gz");
            let cached = client.download_cached(
                &self.paths.cache_dir,
                &DownloadRequest {
                    label: cache_name,
                    url: &le.url,
                    cache_filename: cache_name,
                    expected_sha256: Some(&le.sha256),
                    expected_sha512: None,
                },
            )?;
            (le.url.clone(), cached)
        } else {
            self.download_ge_proton_unlocked(&client, tag)?
        };

        extract_archive_atomic(&cached.path, ArchiveFormat::TarGz, &runner_dir)?;
        let proton_bin = runner_dir.join("proton");
        if !is_executable_file(&proton_bin) {
            return Err(WinesmithError::RunnerNotFound {
                spec: format!("ge-proton:{tag}"),
                help: format!(
                    "Extracted GE-Proton archive at `{}` did not contain an executable `proton` script.",
                    runner_dir.display()
                ),
            });
        }

        write_runner_meta(
            &runner_dir,
            &RunnerMetadata {
                id: runner_id,
                kind: RunnerKind::GeProton,
                version: tag.to_string(),
                source_url: url.clone(),
                sha256: cached.sha256.clone(),
                is_wow64: false,
            },
        )?;

        Ok(to_resolved_proton(
            tag,
            RunnerKind::GeProton,
            runner_dir,
            proton_bin,
            steam_compat_client,
            Some(url),
            Some(cached.sha256),
        ))
    }

    fn download_ge_proton_unlocked(
        &self,
        client: &DownloadClient,
        tag: &str,
    ) -> Result<(String, download::CachedDownload)> {
        let candidates = ge_proton_candidates(tag, &self.ge_proton_base_url)?;
        let mut last_err = None;

        for candidate in &candidates {
            let expected_sha512 = match client.fetch_text_optional(&candidate.checksum_url) {
                Ok(Some(text)) => {
                    let parsed = parse_checksum_manifest(&text, &candidate.asset_name);
                    if parsed.is_none() && !self.quiet {
                        eprintln!(
                            "warning: upstream `{}` did not list `{}`; proceeding without upstream SHA-512 check",
                            candidate.checksum_url, candidate.asset_name
                        );
                    }
                    parsed
                }
                Ok(None) => None,
                Err(err) => {
                    last_err = Some(err);
                    continue;
                }
            };

            match client.download_cached(
                &self.paths.cache_dir,
                &DownloadRequest {
                    label: &candidate.asset_name,
                    url: &candidate.archive_url,
                    cache_filename: &candidate.asset_name,
                    expected_sha256: None,
                    expected_sha512: expected_sha512.as_deref(),
                },
            ) {
                Ok(cached) => return Ok((candidate.archive_url.clone(), cached)),
                Err(err @ WinesmithError::ChecksumMismatch { .. }) => return Err(err),
                Err(err) => last_err = Some(err),
            }
        }

        Err(last_err.unwrap_or_else(|| WinesmithError::RunnerNotFound {
            spec: format!("ge-proton:{tag}"),
            help: "Verify the GE-Proton release tag exists on GloriousEggroll/proton-ge-custom."
                .to_string(),
        }))
    }
}

/// Returns true when `path` is a regular file with any Unix execute bit set.
pub fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
}

fn read_runner_meta(dir: &Path) -> Option<RunnerMetadata> {
    let raw = fs::read_to_string(dir.join(RUNNER_META_FILENAME)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_runner_meta(dir: &Path, meta: &RunnerMetadata) -> Result<()> {
    let path = dir.join(RUNNER_META_FILENAME);
    let body = serde_json::to_string_pretty(meta).map_err(|err| WinesmithError::Io {
        action: "serializing runner metadata".to_string(),
        path: path.clone(),
        source: std::io::Error::other(err.to_string()),
    })?;
    fs::write(&path, body).map_err(|source| WinesmithError::Io {
        action: "writing runner metadata".to_string(),
        path,
        source,
    })
}

fn infer_kind_and_version(dir_name: &str) -> (RunnerKind, String) {
    if let Some(rest) = dir_name.strip_prefix("kron4ek-") {
        (RunnerKind::Kron4ek, rest.to_string())
    } else if let Some(rest) = dir_name.strip_prefix("ge-proton-") {
        (RunnerKind::GeProton, rest.to_string())
    } else if let Some(rest) = dir_name.strip_prefix("proton-") {
        (RunnerKind::Proton, rest.to_string())
    } else {
        (RunnerKind::System, dir_name.to_string())
    }
}

fn normalize_runner_id(id_or_spec: &str) -> String {
    let trimmed = id_or_spec.trim();
    if let Some((kind, ver)) = trimmed.split_once(':') {
        let k = kind.trim().to_ascii_lowercase();
        let v = ver.trim();
        if k == "kron4ek"
            && let Ok(parsed) = Kron4ekSpec::parse(Some(v))
        {
            return parsed.runner_id();
        }
        format!("{k}-{v}")
    } else {
        trimmed.to_string()
    }
}
