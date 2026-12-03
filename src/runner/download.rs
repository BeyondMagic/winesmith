use std::fs::{self, File};
use std::io::{BufReader, IsTerminal, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use flate2::read::GzDecoder;
use indicatif::{ProgressBar, ProgressStyle};
use lzma_rust2::XzReader;
use sha2::{Digest, Sha256, Sha512};
use tar::Archive;
use zip::ZipArchive;

use crate::config::lockfile::validate_sha256_format;
use crate::error::{Result, WinesmithError};

/// Supported archive formats for pure-Rust runner and toolchain extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    TarXz,
    TarGz,
    Zip,
    SevenZ,
}

impl ArchiveFormat {
    /// Infers archive format from a filename or URL path suffix.
    pub fn from_name(name: &str) -> Option<Self> {
        let clean = name.split(['?', '#']).next().unwrap_or(name);
        let lower = clean.to_ascii_lowercase();
        let ext = Path::new(clean).extension();
        if lower.ends_with(".tar.xz") || ext.is_some_and(|e| e.eq_ignore_ascii_case("txz")) {
            Some(Self::TarXz)
        } else if lower.ends_with(".tar.gz") || ext.is_some_and(|e| e.eq_ignore_ascii_case("tgz")) {
            Some(Self::TarGz)
        } else if ext
            .is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("nupkg"))
        {
            Some(Self::Zip)
        } else if ext.is_some_and(|e| e.eq_ignore_ascii_case("7z")) {
            Some(Self::SevenZ)
        } else {
            None
        }
    }
}

/// Parameters for a cached, checksum-verified download.
#[derive(Debug, Clone)]
pub struct DownloadRequest<'a> {
    pub label: &'a str,
    pub url: &'a str,
    pub cache_filename: &'a str,
    pub expected_sha256: Option<&'a str>,
    pub expected_sha512: Option<&'a str>,
}

/// Result of a verified download or cache hit.
#[derive(Debug, Clone)]
pub struct CachedDownload {
    pub path: PathBuf,
    pub sha256: String,
    pub sha512: String,
    pub from_cache: bool,
}

/// Synchronous HTTPS download client backed by `ureq` + pure-Rust `rustls`.
#[derive(Debug, Clone)]
pub struct DownloadClient {
    agent: ureq::Agent,
    quiet: bool,
}

impl DownloadClient {
    /// Creates a configured download client with sensible connect and transfer timeouts.
    pub fn new(quiet: bool) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .user_agent(format!("winesmith/{}", env!("CARGO_PKG_VERSION")))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        Self { agent, quiet }
    }

    /// Fetches a small UTF-8 text resource (such as `sha256sums.txt`), returning `Ok(None)` on 404.
    pub fn fetch_text_optional(&self, url: &str) -> Result<Option<String>> {
        match self.agent.get(url).call() {
            Ok(mut resp) => {
                let text = resp.body_mut().read_to_string().map_err(|err| {
                    WinesmithError::HttpRequest {
                        url: url.to_string(),
                        reason: err.to_string(),
                    }
                })?;
                Ok(Some(text))
            }
            Err(ureq::Error::StatusCode(404)) => Ok(None),
            Err(err) => Err(WinesmithError::HttpRequest {
                url: url.to_string(),
                reason: err.to_string(),
            }),
        }
    }

    /// Downloads `req.url` into `cache_dir/req.cache_filename` (reusing verified cache hits),
    /// validating any provided SHA-256 and/or SHA-512 checksums before finalizing atomically.
    pub fn download_cached(
        &self,
        cache_dir: &Path,
        req: &DownloadRequest<'_>,
    ) -> Result<CachedDownload> {
        if let Some(sha256) = req.expected_sha256 {
            validate_sha256_format(req.label, sha256)?;
        }
        if let Some(sha512) = req.expected_sha512 {
            validate_sha512_format(req.label, sha512)?;
        }

        fs::create_dir_all(cache_dir).map_err(|source| WinesmithError::Io {
            action: "creating download cache directory".to_string(),
            path: cache_dir.to_path_buf(),
            source,
        })?;

        let dest = cache_dir.join(req.cache_filename);
        if dest.is_file() {
            let (sha256, sha512) = compute_file_digests(&dest)?;
            if digests_match(&sha256, &sha512, req.expected_sha256, req.expected_sha512) {
                return Ok(CachedDownload {
                    path: dest,
                    sha256,
                    sha512,
                    from_cache: true,
                });
            }
            // Cached file is stale or corrupted; remove and fetch cleanly
            let _ = fs::remove_file(&dest);
        }

        let part_path = cache_dir.join(format!(
            "{}.part-{}",
            req.cache_filename,
            std::process::id()
        ));
        let download_res = self.stream_to_part(req, &part_path);
        let (sha256, sha512) = match download_res {
            Ok(digests) => digests,
            Err(err) => {
                let _ = fs::remove_file(&part_path);
                return Err(err);
            }
        };

        if let Some(expected) = req.expected_sha256 {
            let expected_norm = expected.trim().to_ascii_lowercase();
            if sha256 != expected_norm {
                let _ = fs::remove_file(&part_path);
                return Err(WinesmithError::ChecksumMismatch {
                    subject: req.label.to_string(),
                    expected: expected_norm,
                    actual: sha256,
                });
            }
        }

        if let Some(expected) = req.expected_sha512 {
            let expected_norm = expected.trim().to_ascii_lowercase();
            if sha512 != expected_norm {
                let _ = fs::remove_file(&part_path);
                return Err(WinesmithError::ChecksumMismatch {
                    subject: format!("{} (SHA-512)", req.label),
                    expected: expected_norm,
                    actual: sha512,
                });
            }
        }

        fs::rename(&part_path, &dest).map_err(|source| {
            let _ = fs::remove_file(&part_path);
            WinesmithError::Io {
                action: "finalizing cached download".to_string(),
                path: dest.clone(),
                source,
            }
        })?;

        Ok(CachedDownload {
            path: dest,
            sha256,
            sha512,
            from_cache: false,
        })
    }

    fn stream_to_part(
        &self,
        req: &DownloadRequest<'_>,
        part_path: &Path,
    ) -> Result<(String, String)> {
        if let Some(local_raw) = req.url.strip_prefix("file://") {
            return copy_local_to_part(Path::new(local_raw), part_path);
        }

        let resp = self
            .agent
            .get(req.url)
            .call()
            .map_err(|err| WinesmithError::HttpRequest {
                url: req.url.to_string(),
                reason: err.to_string(),
            })?;

        let total_len = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());

        let pb = create_progress_bar(self.quiet, req.label, total_len);
        let mut reader = resp.into_body().into_reader();
        let mut out = File::create(part_path).map_err(|source| WinesmithError::Io {
            action: "creating temporary download file".to_string(),
            path: part_path.to_path_buf(),
            source,
        })?;

        let mut sha256 = Sha256::new();
        let mut sha512 = Sha512::new();
        let mut buf = vec![0u8; 64 * 1024];

        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|err| WinesmithError::HttpRequest {
                    url: req.url.to_string(),
                    reason: format!("stream read interrupted: {err}"),
                })?;
            if n == 0 {
                break;
            }
            let slice = &buf[..n];
            out.write_all(slice).map_err(|source| WinesmithError::Io {
                action: "writing downloaded bytes".to_string(),
                path: part_path.to_path_buf(),
                source,
            })?;
            sha256.update(slice);
            sha512.update(slice);
            pb.inc(n as u64);
        }

        out.flush().map_err(|source| WinesmithError::Io {
            action: "flushing downloaded file".to_string(),
            path: part_path.to_path_buf(),
            source,
        })?;
        pb.finish_and_clear();

        Ok((
            hex::encode(sha256.finalize()),
            hex::encode(sha512.finalize()),
        ))
    }
}

fn create_progress_bar(quiet: bool, label: &str, total_len: Option<u64>) -> ProgressBar {
    if quiet || !std::io::stderr().is_terminal() {
        return ProgressBar::hidden();
    }

    let pb = if let Some(len) = total_len {
        let bar = ProgressBar::new(len);
        if let Ok(style) = ProgressStyle::with_template(
            "{msg} [{bar:28.cyan/blue}] {bytes}/{total_bytes} ({bytes_per_sec})",
        ) {
            bar.set_style(style.progress_chars("=>-"));
        }
        bar
    } else {
        let spinner = ProgressBar::new_spinner();
        if let Ok(style) = ProgressStyle::with_template("{spinner} {msg} {bytes}") {
            spinner.set_style(style);
        }
        spinner
    };
    pb.set_message(format!("Downloading {label}"));
    pb
}

fn validate_sha512_format(subject: &str, digest: &str) -> Result<()> {
    let trimmed = digest.trim();
    if trimmed.len() == 128 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(WinesmithError::ChecksumMismatch {
            subject: format!("{subject} (SHA-512 format)"),
            expected: "128-character hexadecimal SHA-512 digest".to_string(),
            actual: digest.to_string(),
        })
    }
}

fn digests_match(
    actual_sha256: &str,
    actual_sha512: &str,
    expected_sha256: Option<&str>,
    expected_sha512: Option<&str>,
) -> bool {
    if let Some(exp256) = expected_sha256
        && actual_sha256 != exp256.trim().to_ascii_lowercase()
    {
        return false;
    }
    if let Some(exp512) = expected_sha512
        && actual_sha512 != exp512.trim().to_ascii_lowercase()
    {
        return false;
    }
    true
}

/// Computes both lowercase SHA-256 and SHA-512 hex digests of a file in a single streaming pass.
pub fn compute_file_digests(path: &Path) -> Result<(String, String)> {
    let file = File::open(path).map_err(|source| WinesmithError::Io {
        action: "opening cached file for digest check".to_string(),
        path: path.to_path_buf(),
        source,
    })?;
    let mut reader = BufReader::new(file);
    let mut sha256 = Sha256::new();
    let mut sha512 = Sha512::new();
    let mut buf = vec![0u8; 64 * 1024];

    loop {
        let n = reader.read(&mut buf).map_err(|source| WinesmithError::Io {
            action: "reading cached file for digest check".to_string(),
            path: path.to_path_buf(),
            source,
        })?;
        if n == 0 {
            break;
        }
        sha256.update(&buf[..n]);
        sha512.update(&buf[..n]);
    }

    Ok((
        hex::encode(sha256.finalize()),
        hex::encode(sha512.finalize()),
    ))
}

/// Parses standard GNU `sha256sums.txt` or `.sha512sum` files for a matching filename entry.
pub fn parse_checksum_manifest(content: &str, target_filename: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(raw_name) = parts.next() else {
            continue;
        };
        let cleaned = raw_name.trim_start_matches('*').trim_start_matches("./");
        if cleaned == target_filename
            || Path::new(cleaned).file_name().and_then(|n| n.to_str()) == Some(target_filename)
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Atomically extracts a `.tar.xz`, `.tar.gz`, `.zip`, or `.7z` archive into `dest_dir`
/// using pure Rust, rejecting path traversal and stripping a single wrapper root folder.
pub fn extract_archive_atomic(
    archive_path: &Path,
    format: ArchiveFormat,
    dest_dir: &Path,
) -> Result<()> {
    extract_archive_into(archive_path, format, dest_dir, true)
}

/// Atomically extracts an archive into `dest_dir`, optionally stripping a single top-level directory.
pub fn extract_archive_into(
    archive_path: &Path,
    format: ArchiveFormat,
    dest_dir: &Path,
    strip_single_root: bool,
) -> Result<()> {
    let parent = dest_dir.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| WinesmithError::Io {
        action: "creating destination parent directory".to_string(),
        path: parent.to_path_buf(),
        source,
    })?;

    let dest_name = dest_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("extract");
    let staging = parent.join(format!(".extracting-{dest_name}-{}", std::process::id()));
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    fs::create_dir_all(&staging).map_err(|source| WinesmithError::Io {
        action: "creating archive staging directory".to_string(),
        path: staging.clone(),
        source,
    })?;

    let unpack_res = unpack_to_staging(archive_path, format, &staging);
    if let Err(err) = unpack_res {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }

    let promote_source = if strip_single_root {
        single_top_level_dir(&staging)?
    } else {
        None
    };

    if dest_dir.exists() {
        fs::remove_dir_all(dest_dir).map_err(|source| {
            let _ = fs::remove_dir_all(&staging);
            WinesmithError::Io {
                action: "replacing existing extracted directory".to_string(),
                path: dest_dir.to_path_buf(),
                source,
            }
        })?;
    }

    let rename_src = promote_source.as_deref().unwrap_or(&staging);
    fs::rename(rename_src, dest_dir).map_err(|source| {
        let _ = fs::remove_dir_all(&staging);
        WinesmithError::Io {
            action: "moving extracted directory into place".to_string(),
            path: dest_dir.to_path_buf(),
            source,
        }
    })?;

    if promote_source.is_some() {
        let _ = fs::remove_dir_all(&staging);
    }

    Ok(())
}

/// Extracts only entries under `subdir_prefix` (for example `"tools/"` in a Python `.nupkg`)
/// from a `.zip` archive directly into `dest_dir` with full Zip-Slip protection.
pub fn extract_zip_subdir(archive_path: &Path, subdir_prefix: &str, dest_dir: &Path) -> Result<()> {
    let parent = dest_dir.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| WinesmithError::Io {
        action: "creating destination parent directory".to_string(),
        path: parent.to_path_buf(),
        source,
    })?;

    let dest_name = dest_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("zipsub");
    let staging = parent.join(format!(".extracting-{dest_name}-{}", std::process::id()));
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    fs::create_dir_all(&staging).map_err(|source| WinesmithError::Io {
        action: "creating zip staging directory".to_string(),
        path: staging.clone(),
        source,
    })?;

    let prefix_norm = format!("{}/", subdir_prefix.trim_matches('/'));
    let unpack_res = unpack_zip_filtered(archive_path, Some(&prefix_norm), &staging);
    if let Err(err) = unpack_res {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }

    if dest_dir.exists() {
        fs::remove_dir_all(dest_dir).map_err(|source| {
            let _ = fs::remove_dir_all(&staging);
            WinesmithError::Io {
                action: "replacing existing directory".to_string(),
                path: dest_dir.to_path_buf(),
                source,
            }
        })?;
    }

    fs::rename(&staging, dest_dir).map_err(|source| {
        let _ = fs::remove_dir_all(&staging);
        WinesmithError::Io {
            action: "moving extracted zip subdir into place".to_string(),
            path: dest_dir.to_path_buf(),
            source,
        }
    })?;

    Ok(())
}

fn copy_local_to_part(src: &Path, part_path: &Path) -> Result<(String, String)> {
    let file = File::open(src).map_err(|source| WinesmithError::Io {
        action: "opening local file:// artifact".to_string(),
        path: src.to_path_buf(),
        source,
    })?;
    let mut reader = BufReader::new(file);
    let mut out = File::create(part_path).map_err(|source| WinesmithError::Io {
        action: "creating temporary cached artifact".to_string(),
        path: part_path.to_path_buf(),
        source,
    })?;

    let mut sha256 = Sha256::new();
    let mut sha512 = Sha512::new();
    let mut buf = vec![0u8; 64 * 1024];

    loop {
        let n = reader.read(&mut buf).map_err(|source| WinesmithError::Io {
            action: "reading local file:// artifact".to_string(),
            path: src.to_path_buf(),
            source,
        })?;
        if n == 0 {
            break;
        }
        let slice = &buf[..n];
        out.write_all(slice).map_err(|source| WinesmithError::Io {
            action: "writing cached artifact".to_string(),
            path: part_path.to_path_buf(),
            source,
        })?;
        sha256.update(slice);
        sha512.update(slice);
    }

    out.flush().map_err(|source| WinesmithError::Io {
        action: "flushing cached artifact".to_string(),
        path: part_path.to_path_buf(),
        source,
    })?;

    Ok((
        hex::encode(sha256.finalize()),
        hex::encode(sha512.finalize()),
    ))
}

fn unpack_to_staging(archive_path: &Path, format: ArchiveFormat, staging: &Path) -> Result<()> {
    match format {
        ArchiveFormat::TarXz => {
            let file = File::open(archive_path).map_err(|source| WinesmithError::Io {
                action: "opening archive".to_string(),
                path: archive_path.to_path_buf(),
                source,
            })?;
            let decoder = XzReader::new(BufReader::new(file), true);
            unpack_tar_safely(archive_path, Archive::new(decoder), staging)
        }
        ArchiveFormat::TarGz => {
            let file = File::open(archive_path).map_err(|source| WinesmithError::Io {
                action: "opening archive".to_string(),
                path: archive_path.to_path_buf(),
                source,
            })?;
            let decoder = GzDecoder::new(BufReader::new(file));
            unpack_tar_safely(archive_path, Archive::new(decoder), staging)
        }
        ArchiveFormat::Zip => unpack_zip_filtered(archive_path, None, staging),
        ArchiveFormat::SevenZ => unpack_7z_safely(archive_path, staging),
    }
}

fn unpack_zip_filtered(
    archive_path: &Path,
    strip_prefix: Option<&str>,
    staging: &Path,
) -> Result<()> {
    let file = File::open(archive_path).map_err(|source| WinesmithError::Io {
        action: "opening zip archive".to_string(),
        path: archive_path.to_path_buf(),
        source,
    })?;
    let mut zip = ZipArchive::new(file).map_err(|err| WinesmithError::ArchiveExtract {
        path: archive_path.to_path_buf(),
        reason: err.to_string(),
    })?;

    let mut extracted_count = 0usize;
    for idx in 0..zip.len() {
        let mut entry = zip
            .by_index(idx)
            .map_err(|err| WinesmithError::ArchiveExtract {
                path: archive_path.to_path_buf(),
                reason: err.to_string(),
            })?;

        let raw_name = entry.name().replace('\\', "/");
        validate_safe_archive_path(archive_path, Path::new(&raw_name))?;

        let rel_str = if let Some(prefix) = strip_prefix {
            let Some(rest) = raw_name.strip_prefix(prefix) else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            rest
        } else {
            raw_name.as_str()
        };

        let out_path = staging.join(rel_str);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|source| WinesmithError::Io {
                action: "creating directory from zip".to_string(),
                path: out_path,
                source,
            })?;
            continue;
        }

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|source| WinesmithError::Io {
                action: "creating parent directory from zip".to_string(),
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let mut out_file = File::create(&out_path).map_err(|source| WinesmithError::Io {
            action: "extracting file from zip".to_string(),
            path: out_path.clone(),
            source,
        })?;
        std::io::copy(&mut entry, &mut out_file).map_err(|err| WinesmithError::ArchiveExtract {
            path: archive_path.to_path_buf(),
            reason: format!("failed writing `{rel_str}`: {err}"),
        })?;

        if let Some(mode) = entry.unix_mode() {
            let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(mode & 0o777));
        }
        extracted_count += 1;
    }

    if strip_prefix.is_some() && extracted_count == 0 {
        return Err(WinesmithError::ArchiveExtract {
            path: archive_path.to_path_buf(),
            reason: format!(
                "archive did not contain any files under `{}`",
                strip_prefix.unwrap_or_default()
            ),
        });
    }

    Ok(())
}

fn unpack_7z_safely(archive_path: &Path, staging: &Path) -> Result<()> {
    let file = File::open(archive_path).map_err(|source| WinesmithError::Io {
        action: "opening 7z archive".to_string(),
        path: archive_path.to_path_buf(),
        source,
    })?;

    sevenz_rust2::decompress_with_extract_fn(file, staging, |entry, reader, dest| {
        let norm_name = entry.name().replace('\\', "/");
        if validate_safe_archive_path(archive_path, Path::new(&norm_name)).is_err()
            || !dest.starts_with(staging)
        {
            return Err(sevenz_rust2::Error::Other(
                format!("unsafe path `{norm_name}` detected in 7z archive").into(),
            ));
        }
        sevenz_rust2::default_entry_extract_fn(entry, reader, dest)
    })
    .map_err(|err| WinesmithError::ArchiveExtract {
        path: archive_path.to_path_buf(),
        reason: err.to_string(),
    })
}

fn unpack_tar_safely<R: Read>(
    archive_path: &Path,
    mut archive: Archive<R>,
    staging: &Path,
) -> Result<()> {
    let entries = archive
        .entries()
        .map_err(|err| WinesmithError::ArchiveExtract {
            path: archive_path.to_path_buf(),
            reason: err.to_string(),
        })?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|err| WinesmithError::ArchiveExtract {
            path: archive_path.to_path_buf(),
            reason: err.to_string(),
        })?;

        let entry_path = entry
            .path()
            .map_err(|err| WinesmithError::ArchiveExtract {
                path: archive_path.to_path_buf(),
                reason: err.to_string(),
            })?
            .into_owned();

        validate_safe_archive_path(archive_path, &entry_path)?;

        let unpacked = entry
            .unpack_in(staging)
            .map_err(|err| WinesmithError::ArchiveExtract {
                path: archive_path.to_path_buf(),
                reason: format!("failed unpacking `{}`: {err}", entry_path.display()),
            })?;

        if !unpacked {
            return Err(WinesmithError::ArchiveExtract {
                path: archive_path.to_path_buf(),
                reason: format!(
                    "rejected unsafe archive entry `{}` escaping extraction directory",
                    entry_path.display()
                ),
            });
        }
    }

    Ok(())
}

fn validate_safe_archive_path(archive_path: &Path, entry_path: &Path) -> Result<()> {
    for comp in entry_path.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(WinesmithError::ArchiveExtract {
                    path: archive_path.to_path_buf(),
                    reason: format!("unsafe path `{}` detected in archive", entry_path.display()),
                });
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }
    Ok(())
}

fn single_top_level_dir(staging: &Path) -> Result<Option<PathBuf>> {
    let mut entries = fs::read_dir(staging).map_err(|source| WinesmithError::Io {
        action: "reading extracted staging directory".to_string(),
        path: staging.to_path_buf(),
        source,
    })?;

    let first = match entries.next() {
        Some(Ok(e)) => e,
        Some(Err(source)) => {
            return Err(WinesmithError::Io {
                action: "iterating extracted staging directory".to_string(),
                path: staging.to_path_buf(),
                source,
            });
        }
        None => return Ok(None),
    };

    if entries.next().is_some() {
        return Ok(None);
    }

    let path = first.path();
    if path.is_dir() {
        Ok(Some(path))
    } else {
        Ok(None)
    }
}
