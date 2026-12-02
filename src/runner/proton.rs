use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use directories::BaseDirs;
use serde::Serialize;

use crate::config::schema::RunnerKind;
use crate::error::{Result, WinesmithError};
use crate::runner::{ResolvedRunnerBinary, RunnerLayout, is_executable_file};

/// Default GitHub Releases base URL for GloriousEggroll GE-Proton builds.
pub const GE_PROTON_RELEASES_BASE_URL: &str =
    "https://github.com/GloriousEggroll/proton-ge-custom/releases/download";

/// A locally discovered Steam Proton or GE-Proton installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LocalProtonInstall {
    pub name: String,
    pub kind: RunnerKind,
    pub root_dir: PathBuf,
    pub proton_bin: PathBuf,
    pub steam_root: PathBuf,
}

/// Candidate download coordinates for a GE-Proton release tag.
///
/// Modern GE-Proton releases (`GE-Proton11+`) include an `-x86_64` suffix while earlier
/// releases (`GE-Proton9` / `GE-Proton10`) omit the architecture suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeProtonCandidate {
    pub asset_name: String,
    pub archive_url: String,
    pub checksum_name: String,
    pub checksum_url: String,
}

/// Returns ordered candidate URLs (arch-suffixed first, then unsuffixed fallback) for `tag`.
pub fn ge_proton_candidates(tag: &str, base_url: &str) -> Result<Vec<GeProtonCandidate>> {
    let trimmed_tag = tag.trim();
    if trimmed_tag.is_empty()
        || trimmed_tag.contains('/')
        || trimmed_tag.contains('\\')
        || trimmed_tag.contains("..")
    {
        return Err(WinesmithError::InvalidCliArg {
            arg: tag.to_string(),
            reason: "invalid GE-Proton release tag".to_string(),
            help: Some(
                "Example: `ge-proton:GE-Proton11-16` or `ge-proton:GE-Proton9-20`.".to_string(),
            ),
        });
    }

    let base = base_url.trim_end_matches('/');
    let mut candidates = Vec::with_capacity(2);

    // Modern GE-Proton11+ naming: GE-Proton11-16-x86_64.tar.gz
    if !trimmed_tag.ends_with("-x86_64") {
        let asset_arch = format!("{trimmed_tag}-x86_64.tar.gz");
        let sum_arch = format!("{trimmed_tag}-x86_64.sha512sum");
        candidates.push(GeProtonCandidate {
            archive_url: format!("{base}/{trimmed_tag}/{asset_arch}"),
            checksum_url: format!("{base}/{trimmed_tag}/{sum_arch}"),
            asset_name: asset_arch,
            checksum_name: sum_arch,
        });
    }

    // Classic GE-Proton9/10 naming (or explicit tag already ending in -x86_64)
    let asset_plain = format!("{trimmed_tag}.tar.gz");
    let sum_plain = format!("{trimmed_tag}.sha512sum");
    candidates.push(GeProtonCandidate {
        archive_url: format!("{base}/{trimmed_tag}/{asset_plain}"),
        checksum_url: format!("{base}/{trimmed_tag}/{sum_plain}"),
        asset_name: asset_plain,
        checksum_name: sum_plain,
    });

    Ok(candidates)
}

/// Parses Steam's `libraryfolders.vdf` (both modern `"path"` and legacy numeric entries,
/// single-line or multi-line) and returns every unique Steam library root directory listed.
pub fn parse_libraryfolders_vdf(content: &str) -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    let mut seen = BTreeSet::new();

    for line in content.lines() {
        let tokens = extract_quoted_tokens(line);
        let mut idx = 0;
        while idx + 1 < tokens.len() {
            let key = tokens[idx].as_str();
            let val = tokens[idx + 1].as_str();

            // Modern Steam VDF: `"path" "/path/to/SteamLibrary"`
            // Legacy Steam VDF: `"1" "/path/to/SteamLibrary"`
            let is_path_entry = key.eq_ignore_ascii_case("path")
                || (idx == 0 && key.bytes().all(|b| b.is_ascii_digit()) && val.starts_with('/'));

            if is_path_entry && !val.is_empty() {
                let unescaped = val.replace("\\\\", "\\");
                if seen.insert(unescaped.clone()) {
                    libraries.push(PathBuf::from(unescaped));
                }
                idx += 2;
            } else {
                idx += 1;
            }
        }
    }

    libraries
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'/') {
            break;
        }
        if c == '"' {
            let mut buf = String::new();
            while let Some(inner) = chars.next() {
                if inner == '\\' {
                    if let Some(escaped) = chars.next() {
                        buf.push(escaped);
                    }
                } else if inner == '"' {
                    break;
                } else {
                    buf.push(inner);
                }
            }
            tokens.push(buf);
        }
    }
    tokens
}

/// Returns candidate Linux Steam root directories, prioritizing an explicit `steam_root` override.
pub fn candidate_steam_roots(explicit_steam_root: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(sr) = explicit_steam_root {
        roots.push(sr.to_path_buf());
    }
    if let Some(base) = BaseDirs::new() {
        let home = base.home_dir();
        roots.push(home.join(".steam/root"));
        roots.push(home.join(".steam/steam"));
        roots.push(home.join(".local/share/Steam"));
        roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
    }
    roots
}

/// Discovers all local Steam Proton and `compatibilitytools.d` (GE-Proton) installations
/// across the supplied `steam_roots` and every library referenced in `libraryfolders.vdf`.
pub fn discover_local_protons(steam_roots: &[PathBuf]) -> Vec<LocalProtonInstall> {
    let mut seen_roots = BTreeSet::new();
    let mut seen_installs = BTreeSet::new();
    let mut installs = Vec::new();

    for raw_root in steam_roots {
        if !raw_root.is_dir() {
            continue;
        }
        let canon_root = fs::canonicalize(raw_root).unwrap_or_else(|_| raw_root.clone());
        if !seen_roots.insert(canon_root.clone()) {
            continue;
        }

        // 1. Scan `<steam_root>/compatibilitytools.d/*` (local GE-Proton / custom tools)
        scan_proton_dir(
            &canon_root.join("compatibilitytools.d"),
            &canon_root,
            &mut seen_installs,
            &mut installs,
        );

        // 2. Collect Steam library paths from libraryfolders.vdf + steam_root itself
        let mut libraries = vec![canon_root.clone()];
        let vdf_candidates = [
            canon_root.join("steamapps/libraryfolders.vdf"),
            canon_root.join("config/libraryfolders.vdf"),
        ];
        for vdf_path in vdf_candidates {
            if let Ok(content) = fs::read_to_string(&vdf_path) {
                for lib in parse_libraryfolders_vdf(&content) {
                    if lib.is_dir() {
                        let canon_lib = fs::canonicalize(&lib).unwrap_or(lib);
                        if !libraries.contains(&canon_lib) {
                            libraries.push(canon_lib);
                        }
                    }
                }
            }
        }

        for lib in libraries {
            scan_proton_dir(
                &lib.join("steamapps/common"),
                &canon_root,
                &mut seen_installs,
                &mut installs,
            );
        }
    }

    installs.sort_by(|a, b| a.name.cmp(&b.name));
    installs
}

fn scan_proton_dir(
    dir: &Path,
    steam_root: &Path,
    seen_installs: &mut BTreeSet<PathBuf>,
    out: &mut Vec<LocalProtonInstall>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let proton_bin = path.join("proton");
        if !is_executable_file(&proton_bin) {
            continue;
        }
        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen_installs.insert(canon.clone()) {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Proton")
            .to_string();
        let kind = if name.to_ascii_lowercase().contains("ge-proton") {
            RunnerKind::GeProton
        } else {
            RunnerKind::Proton
        };
        out.push(LocalProtonInstall {
            name,
            kind,
            root_dir: canon,
            proton_bin,
            steam_root: steam_root.to_path_buf(),
        });
    }
}

/// Resolves an explicit local Proton path (`proton:/path`) or selects a matching install
/// from discovered Steam Proton installations.
pub fn resolve_local(
    explicit_path: Option<&Path>,
    requested_version: Option<&str>,
    steam_roots: &[PathBuf],
) -> Result<ResolvedRunnerBinary> {
    if let Some(target) = explicit_path {
        let (root_dir, proton_bin) = if target.is_dir() {
            (target.to_path_buf(), target.join("proton"))
        } else {
            let parent = target
                .parent()
                .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
            (parent, target.to_path_buf())
        };

        if !is_executable_file(&proton_bin) {
            return Err(WinesmithError::RunnerNotFound {
                spec: format!("proton:{}", target.display()),
                help: format!(
                    "Expected executable `proton` script at `{}`.",
                    proton_bin.display()
                ),
            });
        }

        let steam_compat_client = steam_roots
            .iter()
            .find(|p| p.is_dir())
            .cloned()
            .unwrap_or_else(|| root_dir.clone());
        let name = root_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("custom-proton")
            .to_string();

        return Ok(to_resolved_proton(
            &name,
            RunnerKind::Proton,
            root_dir,
            proton_bin,
            steam_compat_client,
            None,
            None,
        ));
    }

    let discovered = discover_local_protons(steam_roots);
    if discovered.is_empty() {
        return Err(WinesmithError::RunnerNotFound {
            spec: requested_version.map_or_else(
                || "proton".to_string(),
                |v| format!("proton:{v}"),
            ),
            help: "No local Steam Proton installations found. Set `steam_root` in `~/.config/winesmith/config.toml`, pass `proton:/path/to/proton`, or use `kron4ek`.".to_string(),
        });
    }

    let chosen = match requested_version.map(str::trim).filter(|s| !s.is_empty()) {
        Some(wanted) => select_matching_proton(&discovered, wanted).ok_or_else(|| {
            let names: Vec<&str> = discovered.iter().map(|i| i.name.as_str()).collect();
            WinesmithError::RunnerNotFound {
                spec: format!("proton:{wanted}"),
                help: format!("Detected Proton builds: {}", names.join(", ")),
            }
        })?,
        None => discovered
            .iter()
            .rfind(|i| i.name.starts_with("Proton"))
            .unwrap_or(&discovered[0]),
    };

    Ok(to_resolved_proton(
        &chosen.name,
        chosen.kind,
        chosen.root_dir.clone(),
        chosen.proton_bin.clone(),
        chosen.steam_root.clone(),
        None,
        None,
    ))
}

fn select_matching_proton<'a>(
    installs: &'a [LocalProtonInstall],
    wanted: &str,
) -> Option<&'a LocalProtonInstall> {
    let lower = wanted.to_ascii_lowercase();
    // 1. Exact case-insensitive match
    if let Some(exact) = installs
        .iter()
        .find(|i| i.name.to_ascii_lowercase() == lower)
    {
        return Some(exact);
    }
    // 2. Prefix match (e.g. `Proton 9.0` -> `Proton 9.0 (Beta)`)
    if let Some(prefixed) = installs
        .iter()
        .find(|i| i.name.to_ascii_lowercase().starts_with(&lower))
    {
        return Some(prefixed);
    }
    // 3. Substring match (e.g. `9.0` -> `Proton 9.0 (Beta)`)
    installs
        .iter()
        .find(|i| i.name.to_ascii_lowercase().contains(&lower))
}

/// Locates the `proton` executable (and bundled `files/bin/wine` if present) inside an extracted GE-Proton directory.
pub fn to_resolved_proton(
    name: &str,
    kind: RunnerKind,
    root_dir: PathBuf,
    proton_bin: PathBuf,
    steam_compat_client: PathBuf,
    source_url: Option<String>,
    sha256: Option<String>,
) -> ResolvedRunnerBinary {
    let bundled_wine = [
        root_dir.join("files/bin/wine"),
        root_dir.join("files/bin/wine64"),
        root_dir.join("dist/bin/wine"),
    ]
    .into_iter()
    .find(|p| is_executable_file(p));

    let id_prefix = match kind {
        RunnerKind::GeProton => "ge-proton",
        _ => "proton",
    };
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();

    ResolvedRunnerBinary {
        id: format!("{id_prefix}-{}", slug.trim_matches('-')),
        kind,
        version: name.to_string(),
        root_dir,
        layout: RunnerLayout::Proton {
            proton_bin,
            steam_compat_client,
            wine_bin: bundled_wine,
        },
        source_url,
        sha256,
    }
}
