use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use lzma_rust2::{XzOptions, XzWriter};
use tar::{Builder, Header};
use tempfile::TempDir;
use winesmith::config::schema::RunnerKind;
use winesmith::error::WinesmithError;
use winesmith::runner::download::{ArchiveFormat, extract_archive_atomic, parse_checksum_manifest};
use winesmith::runner::kron4ek::Kron4ekSpec;
use winesmith::runner::proton::{
    discover_local_protons, ge_proton_candidates, parse_libraryfolders_vdf, resolve_local,
};
use winesmith::runner::{ResolvedRunnerBinary, RunnerLayout, is_executable_file, system};

fn write_executable(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();
}

#[test]
fn kron4ek_spec_parses_wow64_multiarch_rc_and_shorthand() {
    let def = Kron4ekSpec::parse(None).unwrap();
    assert_eq!(def.release_tag, "10.0");
    assert_eq!(def.variant, "staging-amd64-wow64");
    assert_eq!(def.asset_name, "wine-10.0-staging-amd64-wow64.tar.xz");
    assert!(def.is_wow64);

    let bare = Kron4ekSpec::parse(Some("10.0")).unwrap();
    assert_eq!(bare, def);

    let multiarch = Kron4ekSpec::parse(Some("10.0-staging-amd64")).unwrap();
    assert_eq!(multiarch.release_tag, "10.0");
    assert_eq!(multiarch.variant, "staging-amd64");
    assert!(!multiarch.is_wow64);

    let rc = Kron4ekSpec::parse(Some("10.0-rc1-staging-tkg-amd64-wow64")).unwrap();
    assert_eq!(rc.release_tag, "10.0-rc1");
    assert_eq!(rc.variant, "staging-tkg-amd64-wow64");
    assert!(rc.is_wow64);

    assert!(Kron4ekSpec::parse(Some("../evil")).is_err());
}

#[test]
fn ge_proton_candidates_cover_modern_and_legacy_release_names() {
    let modern = ge_proton_candidates("GE-Proton11-16", "https://example.test/dl").unwrap();
    assert_eq!(modern.len(), 2);
    assert_eq!(modern[0].asset_name, "GE-Proton11-16-x86_64.tar.gz");
    assert_eq!(modern[1].asset_name, "GE-Proton11-16.tar.gz");

    let explicit =
        ge_proton_candidates("GE-Proton11-16-x86_64", "https://example.test/dl").unwrap();
    assert_eq!(explicit.len(), 1);
    assert_eq!(explicit[0].asset_name, "GE-Proton11-16-x86_64.tar.gz");

    assert!(ge_proton_candidates("../bad", "https://example.test").is_err());
}

#[test]
fn parses_gnu_checksum_manifests_with_prefixes_and_comments() {
    let manifest = r"
# Kron4ek release checksums
aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  wine-10.0-staging-amd64-wow64.tar.xz
BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB *./wine-10.0-staging-amd64.tar.xz
";
    assert_eq!(
        parse_checksum_manifest(manifest, "wine-10.0-staging-amd64-wow64.tar.xz").as_deref(),
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(
        parse_checksum_manifest(manifest, "wine-10.0-staging-amd64.tar.xz").as_deref(),
        Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
    );
    assert!(parse_checksum_manifest(manifest, "missing.tar.xz").is_none());
}

#[test]
fn parses_modern_and_legacy_steam_libraryfolders_vdf() {
    let vdf = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"/home/dev/.local/share/Steam"
		"label"		""
	}
	"1"
	{
		"path"		"/mnt/games/SteamLibrary"
	}
	"2"		"/mnt/archive/LegacySteam"
}
"#;
    let libs = parse_libraryfolders_vdf(vdf);
    assert_eq!(
        libs,
        vec![
            PathBuf::from("/home/dev/.local/share/Steam"),
            PathBuf::from("/mnt/games/SteamLibrary"),
            PathBuf::from("/mnt/archive/LegacySteam"),
        ]
    );
}

#[test]
fn discovers_and_matches_steam_proton_and_compatibilitytools() {
    let tmp = TempDir::new().unwrap();
    let steam_root = tmp.path().join("steam");
    let extra_lib = tmp.path().join("extra-library");

    write_executable(
        &steam_root.join("steamapps/common/Proton 9.0 (Beta)/proton"),
        "#!/bin/sh\nexit 0\n",
    );
    write_executable(
        &steam_root.join("compatibilitytools.d/GE-Proton11-7-x86_64/proton"),
        "#!/bin/sh\nexit 0\n",
    );
    write_executable(
        &extra_lib.join("steamapps/common/Proton - Experimental/proton"),
        "#!/bin/sh\nexit 0\n",
    );

    fs::create_dir_all(steam_root.join("steamapps")).unwrap();
    fs::write(
        steam_root.join("steamapps/libraryfolders.vdf"),
        format!(
            "\"libraryfolders\"\n{{\n  \"0\" {{ \"path\" \"{}\" }}\n  \"1\" {{ \"path\" \"{}\" }}\n}}\n",
            steam_root.display(),
            extra_lib.display()
        ),
    )
    .unwrap();

    let found = discover_local_protons(std::slice::from_ref(&steam_root));
    assert_eq!(found.len(), 3);
    assert!(found.iter().any(|p| p.kind == RunnerKind::GeProton));

    // Prefix match `Proton 9.0` -> `Proton 9.0 (Beta)`
    let resolved =
        resolve_local(None, Some("Proton 9.0"), std::slice::from_ref(&steam_root)).unwrap();
    assert_eq!(resolved.version, "Proton 9.0 (Beta)");
    assert_eq!(
        resolved.drive_c_path(Path::new("/tmp/pfx")),
        PathBuf::from("/tmp/pfx/pfx/drive_c")
    );

    // Explicit path `proton:/custom/dir`
    let explicit = resolve_local(
        Some(&steam_root.join("steamapps/common/Proton 9.0 (Beta)")),
        None,
        &[],
    )
    .unwrap();
    assert_eq!(explicit.kind, RunnerKind::Proton);
}

#[test]
fn resolves_system_wine_from_path_and_explicit_directory() {
    let tmp = TempDir::new().unwrap();
    let bin = tmp.path().join("opt-wine/bin");
    write_executable(&bin.join("wine"), "#!/bin/sh\necho wine-10.0\n");
    write_executable(&bin.join("wineserver"), "#!/bin/sh\nexit 0\n");
    write_executable(&bin.join("winecfg"), "#!/bin/sh\nexit 0\n");

    let path_env = OsString::from(bin.as_os_str());
    let from_path = system::resolve(None, Some(&path_env)).unwrap();
    assert_eq!(from_path.kind, RunnerKind::System);
    assert_eq!(from_path.version, "wine-10.0");
    assert_eq!(
        from_path.drive_c_path(Path::new("/tmp/pfx")),
        PathBuf::from("/tmp/pfx/drive_c")
    );
    assert_eq!(
        from_path.dosdevices_path(Path::new("/tmp/pfx")),
        PathBuf::from("/tmp/pfx/dosdevices")
    );

    let from_dir = system::resolve(Some(&tmp.path().join("opt-wine")), None).unwrap();
    assert_eq!(from_dir.version, "wine-10.0");

    let missing = system::resolve(None, Some(&OsString::from("/nonexistent/bin")));
    assert!(matches!(
        missing,
        Err(WinesmithError::RunnerNotFound { .. })
    ));
}

#[test]
fn extracts_tar_xz_and_tar_gz_stripping_root_and_preserving_exec_bits() {
    let tmp = TempDir::new().unwrap();

    // Build real .tar.xz with wrapper directory `wine-10.0/bin/wine`
    let xz_path = tmp.path().join("wine.tar.xz");
    {
        let file = fs::File::create(&xz_path).unwrap();
        let encoder = XzWriter::new(file, XzOptions::default()).unwrap();
        let mut tar = Builder::new(encoder);
        let data = b"#!/bin/sh\necho ok\n";
        let mut header = Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, "wine-10.0/bin/wine", &data[..])
            .unwrap();
        let encoder = tar.into_inner().unwrap();
        encoder.finish().unwrap();
    }

    let wine_dir = tmp.path().join("out-xz");
    extract_archive_atomic(&xz_path, ArchiveFormat::TarXz, &wine_dir).unwrap();
    assert!(is_executable_file(&wine_dir.join("bin/wine")));

    // Build real .tar.gz with wrapper directory `GE-Proton/proton`
    let gz_path = tmp.path().join("proton.tar.gz");
    {
        let file = fs::File::create(&gz_path).unwrap();
        let encoder = GzEncoder::new(file, Compression::fast());
        let mut tar = Builder::new(encoder);
        let data = b"#!/bin/sh\nexit 0\n";
        let mut header = Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, "GE-Proton/proton", &data[..])
            .unwrap();
        let encoder = tar.into_inner().unwrap();
        encoder.finish().unwrap();
    }

    let proton_dir = tmp.path().join("out-gz");
    extract_archive_atomic(&gz_path, ArchiveFormat::TarGz, &proton_dir).unwrap();
    assert!(is_executable_file(&proton_dir.join("proton")));
}

#[test]
fn rejects_tar_slip_parent_traversal_archive_entries() {
    let tmp = TempDir::new().unwrap();
    let malicious_gz = tmp.path().join("evil.tar.gz");
    {
        let file = fs::File::create(&malicious_gz).unwrap();
        let encoder = GzEncoder::new(file, Compression::fast());
        let mut tar = Builder::new(encoder);
        let payload = b"escaped";
        let mut header = Header::new_gnu();
        header.set_size(payload.len() as u64);
        header.set_mode(0o644);
        // Write raw `../escape.txt` directly into the tar header path bytes
        header.as_gnu_mut().unwrap().name[..13].copy_from_slice(b"../escape.txt");
        header.set_cksum();
        tar.append(&header, &payload[..]).unwrap();
        let mut encoder = tar.into_inner().unwrap();
        encoder.flush().unwrap();
        encoder.finish().unwrap();
    }

    let dest = tmp.path().join("safe-dest");
    let err = extract_archive_atomic(&malicious_gz, ArchiveFormat::TarGz, &dest).unwrap_err();
    assert!(matches!(err, WinesmithError::ArchiveExtract { .. }));
    assert!(!tmp.path().join("escape.txt").exists());
}

#[test]
fn normalized_drive_paths_distinguish_wine_and_proton() {
    let wine_runner = ResolvedRunnerBinary {
        id: "kron4ek-10.0".to_string(),
        kind: RunnerKind::Kron4ek,
        version: "10.0-staging-amd64-wow64".to_string(),
        root_dir: PathBuf::from("/runners/kron4ek"),
        layout: RunnerLayout::Wine {
            wine_bin: PathBuf::from("/runners/kron4ek/bin/wine"),
            wineserver_bin: PathBuf::from("/runners/kron4ek/bin/wineserver"),
            winecfg_bin: None,
            arch_wow64: true,
        },
        source_url: None,
        sha256: None,
    };
    assert_eq!(
        wine_runner.drive_c_path(Path::new("/pfx")),
        PathBuf::from("/pfx/drive_c")
    );
    assert_eq!(
        wine_runner.dosdevices_path(Path::new("/pfx")),
        PathBuf::from("/pfx/dosdevices")
    );
}
