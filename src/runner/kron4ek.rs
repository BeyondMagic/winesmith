use std::path::{Path, PathBuf};

use crate::config::schema::DEFAULT_KRON4EK_VERSION;
use crate::error::{Result, WinesmithError};
use crate::runner::{RunnerLayout, is_executable_file};

/// Default GitHub Releases base URL for Kron4ek Wine-Builds.
pub const KRON4EK_RELEASES_BASE_URL: &str =
    "https://github.com/Kron4ek/Wine-Builds/releases/download";

/// Known Kron4ek archive variant suffixes ordered longest-first.
const KNOWN_VARIANTS: &[&str] = &[
    "staging-tkg-amd64-wow64",
    "staging-tkg-amd64",
    "staging-tkg-x86",
    "staging-amd64-wow64",
    "staging-amd64",
    "staging-x86",
    "amd64-wow64",
    "amd64",
    "x86",
];

/// Parsed Kron4ek Wine-Builds release coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kron4ekSpec {
    pub canonical_version: String,
    pub release_tag: String,
    pub variant: String,
    pub asset_name: String,
    pub is_wow64: bool,
}

impl Kron4ekSpec {
    /// Parses a version spec like `10.0-staging-amd64-wow64`, `10.0-staging-amd64`,
    /// `10.0-rc1-staging-amd64-wow64`, or shorthand `10.0` (defaults to `staging-amd64-wow64`).
    pub fn parse(raw: Option<&str>) -> Result<Self> {
        let input = raw
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_KRON4EK_VERSION);

        if input.contains('/') || input.contains('\\') || input.contains("..") {
            return Err(WinesmithError::InvalidCliArg {
                arg: input.to_string(),
                reason: "invalid Kron4ek version specifier".to_string(),
                help: Some(format!(
                    "Use a release specifier such as `{DEFAULT_KRON4EK_VERSION}` or `10.0-staging-amd64`."
                )),
            });
        }

        for variant in KNOWN_VARIANTS {
            let suffix = format!("-{variant}");
            if let Some(tag) = input.strip_suffix(&suffix)
                && !tag.is_empty()
            {
                let canonical_version = format!("{tag}-{variant}");
                let asset_name = format!("wine-{canonical_version}.tar.xz");
                return Ok(Self {
                    canonical_version,
                    release_tag: tag.to_string(),
                    variant: (*variant).to_string(),
                    asset_name,
                    is_wow64: variant.ends_with("wow64"),
                });
            }
        }

        // Bare version tag (e.g. `10.0`) defaults to `staging-amd64-wow64`
        let variant = "staging-amd64-wow64";
        let canonical_version = format!("{input}-{variant}");
        let asset_name = format!("wine-{canonical_version}.tar.xz");
        Ok(Self {
            canonical_version,
            release_tag: input.to_string(),
            variant: variant.to_string(),
            asset_name,
            is_wow64: true,
        })
    }

    /// Returns the portable runner directory identifier (e.g. `kron4ek-10.0-staging-amd64-wow64`).
    pub fn runner_id(&self) -> String {
        format!("kron4ek-{}", self.canonical_version)
    }

    /// Constructs the download URL for the `.tar.xz` archive using `base_url`.
    pub fn archive_url(&self, base_url: &str) -> String {
        let trimmed = base_url.trim_end_matches('/');
        format!("{trimmed}/{}/{}", self.release_tag, self.asset_name)
    }

    /// Constructs the download URL for Kron4ek's `sha256sums.txt` manifest.
    pub fn checksum_url(&self, base_url: &str) -> String {
        let trimmed = base_url.trim_end_matches('/');
        format!("{trimmed}/{}/sha256sums.txt", self.release_tag)
    }
}

/// Locates `wine` (or `wine64`), `wineserver`, and `winecfg` inside an extracted Kron4ek directory.
pub fn locate_binaries(root_dir: &Path, is_wow64: bool) -> Result<RunnerLayout> {
    let bin_dir = root_dir.join("bin");
    let wine_bin = [bin_dir.join("wine"), bin_dir.join("wine64")]
        .into_iter()
        .find(|p| is_executable_file(p))
        .ok_or_else(|| WinesmithError::RunnerNotFound {
            spec: root_dir.display().to_string(),
            help: format!(
                "Expected executable `bin/wine` or `bin/wine64` under `{}`.",
                root_dir.display()
            ),
        })?;

    let wineserver_bin = bin_dir.join("wineserver");
    if !is_executable_file(&wineserver_bin) {
        return Err(WinesmithError::RunnerNotFound {
            spec: root_dir.display().to_string(),
            help: format!(
                "Expected executable `bin/wineserver` under `{}`.",
                root_dir.display()
            ),
        });
    }

    let winecfg_bin = Some(bin_dir.join("winecfg")).filter(|p| is_executable_file(p));

    Ok(RunnerLayout::Wine {
        wine_bin,
        wineserver_bin,
        winecfg_bin,
        arch_wow64: is_wow64,
    })
}

/// Resolves an already-extracted Kron4ek runner directory by checking its binaries.
pub fn find_existing_dir(runners_dir: &Path, spec: &Kron4ekSpec) -> Option<PathBuf> {
    let dir = runners_dir.join(spec.runner_id());
    if dir.is_dir() && locate_binaries(&dir, spec.is_wow64).is_ok() {
        Some(dir)
    } else {
        None
    }
}
