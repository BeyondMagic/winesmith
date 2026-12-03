use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use tempfile::TempDir;
use winesmith::config::schema::{
    DotnetToolchain, InnoToolchain, PythonToolchain, ToolchainsSection, WindowsArch, WindowsVersion,
};
use winesmith::error::WinesmithError;
use winesmith::recipe::dotnet::dotnet_download_url;
use winesmith::recipe::packagers::{inno_download_url, nsis_download_url};
use winesmith::recipe::python::python_nuget_url;
use winesmith::recipe::{apply_adhoc_toolchains, check_os_compatibility, map_drive_c_path};
use winesmith::runner::download::{ArchiveFormat, extract_archive_into, extract_zip_subdir};
use zip::CompressionMethod;
use zip::write::{SimpleFileOptions, ZipWriter};

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = File::create(path).unwrap();
    let mut writer = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in entries {
        writer.start_file(*name, opts).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn builtin_recipe_url_builders_cover_versions_and_architectures() {
    assert_eq!(
        dotnet_download_url(
            "https://example.test/dotnet/",
            "10.0.403",
            WindowsArch::Win64
        ),
        "https://example.test/dotnet/Sdk/10.0.403/dotnet-sdk-10.0.403-win-x64.zip"
    );
    assert_eq!(
        dotnet_download_url("https://example.test/dotnet", "8.0.415", WindowsArch::Win32),
        "https://example.test/dotnet/Sdk/8.0.415/dotnet-sdk-8.0.415-win-x86.zip"
    );

    assert_eq!(
        python_nuget_url("https://nuget.test/v3/", "3.12.7", WindowsArch::Win64),
        "https://nuget.test/v3/python/3.12.7/python.3.12.7.nupkg"
    );
    assert_eq!(
        python_nuget_url("https://nuget.test/v3", "3.8.10", WindowsArch::Win32),
        "https://nuget.test/v3/pythonx86/3.8.10/pythonx86.3.8.10.nupkg"
    );

    // Inno 6 omits arch suffix; Inno 7+ appends -x64 or -x86
    assert_eq!(
        inno_download_url("https://gh.test/dl/", "6.7.4", WindowsArch::Win64),
        "https://gh.test/dl/is-6_7_4/innosetup-6.7.4.exe"
    );
    assert_eq!(
        inno_download_url("https://gh.test/dl", "7.1.0", WindowsArch::Win64),
        "https://gh.test/dl/is-7_1_0/innosetup-7.1.0-x64.exe"
    );
    assert_eq!(
        inno_download_url("https://gh.test/dl", "7.1.0", WindowsArch::Win32),
        "https://gh.test/dl/is-7_1_0/innosetup-7.1.0-x86.exe"
    );

    assert_eq!(
        nsis_download_url("https://sf.test/nsis/", "3.10"),
        "https://sf.test/nsis/3.10/nsis-3.10.zip"
    );
}

#[test]
fn os_compatibility_warns_for_win7_mismatches_and_stays_silent_for_supported_versions() {
    let modern = ToolchainsSection {
        dotnet: Some(DotnetToolchain {
            version: "10.0.403".to_string(),
            shared_nuget_cache: true,
            tools: Vec::new(),
            templates: Vec::new(),
            sha256: None,
            post_install: Vec::new(),
        }),
        python: Some(PythonToolchain {
            version: "3.12.7".to_string(),
            shared_pip_cache: true,
            packages: Vec::new(),
            sha256: None,
            post_install: Vec::new(),
        }),
        inno: Some(InnoToolchain {
            version: "7.0.0".to_string(),
            sha256: None,
            post_install: Vec::new(),
        }),
        ..ToolchainsSection::default()
    };

    let win7_warnings = check_os_compatibility(WindowsVersion::Win7, &modern);
    assert_eq!(win7_warnings.len(), 3);
    assert_eq!(win7_warnings[0].recipe, "dotnet");
    assert_eq!(win7_warnings[1].recipe, "python");
    assert_eq!(win7_warnings[2].recipe, "inno");

    assert_eq!(
        check_os_compatibility(WindowsVersion::Win10, &modern),
        vec![]
    );
    assert_eq!(
        check_os_compatibility(WindowsVersion::Win11, &modern),
        vec![]
    );

    let win7_compatible = ToolchainsSection {
        dotnet: Some(DotnetToolchain {
            version: "6.0.428".to_string(),
            shared_nuget_cache: true,
            tools: Vec::new(),
            templates: Vec::new(),
            sha256: None,
            post_install: Vec::new(),
        }),
        python: Some(PythonToolchain {
            version: "3.8.10".to_string(),
            shared_pip_cache: true,
            packages: Vec::new(),
            sha256: None,
            post_install: Vec::new(),
        }),
        inno: Some(InnoToolchain {
            version: "6.7.4".to_string(),
            sha256: None,
            post_install: Vec::new(),
        }),
        ..ToolchainsSection::default()
    };
    assert_eq!(
        check_os_compatibility(WindowsVersion::Win7, &win7_compatible),
        vec![]
    );
}

#[test]
fn apply_adhoc_toolchains_parses_builtins_and_rejects_invalid_specs() {
    let mut tc = ToolchainsSection::default();
    let specs = vec![
        "dotnet@10.0.403".to_string(),
        "python@3.12.7".to_string(),
        "inno@6.7.4".to_string(),
        "nsis@3.10".to_string(),
    ];
    apply_adhoc_toolchains(&specs, &mut tc).unwrap();
    assert_eq!(tc.dotnet.as_ref().unwrap().version, "10.0.403");
    assert_eq!(tc.python.as_ref().unwrap().version, "3.12.7");
    assert_eq!(tc.inno.as_ref().unwrap().version, "6.7.4");
    assert_eq!(tc.nsis.as_ref().unwrap().version, "3.10");

    let mut bad = ToolchainsSection::default();
    assert!(matches!(
        apply_adhoc_toolchains(&["dotnet".to_string()], &mut bad),
        Err(WinesmithError::InvalidCliArg { .. })
    ));
    assert!(matches!(
        apply_adhoc_toolchains(&["dotnet@".to_string()], &mut bad),
        Err(WinesmithError::InvalidCliArg { .. })
    ));
    assert!(matches!(
        apply_adhoc_toolchains(&["unknown@1.0".to_string()], &mut bad),
        Err(WinesmithError::InvalidCliArg { .. })
    ));
}

#[test]
fn map_drive_c_path_validates_c_drive_and_rejects_traversal() {
    let drive_c = Path::new("/tmp/prefix/drive_c");
    assert_eq!(
        map_drive_c_path(drive_c, r"C:\tools\my-sdk").unwrap(),
        drive_c.join("tools/my-sdk")
    );
    assert_eq!(
        map_drive_c_path(drive_c, "c:/dotnet").unwrap(),
        drive_c.join("dotnet")
    );

    assert!(map_drive_c_path(drive_c, r"D:\tools\sdk").is_err());
    assert!(map_drive_c_path(drive_c, r"C:\tools\..\..\escape").is_err());
    assert!(map_drive_c_path(drive_c, "tools/sdk").is_err());
}

#[test]
fn archive_format_detection_covers_tar_zip_nupkg_and_7z() {
    assert_eq!(
        ArchiveFormat::from_name("wine-10.0.tar.xz"),
        Some(ArchiveFormat::TarXz)
    );
    assert_eq!(
        ArchiveFormat::from_name("GE-Proton.tar.gz?download=1"),
        Some(ArchiveFormat::TarGz)
    );
    assert_eq!(
        ArchiveFormat::from_name("bundle.TGZ#frag"),
        Some(ArchiveFormat::TarGz)
    );
    assert_eq!(
        ArchiveFormat::from_name("dotnet-sdk.zip"),
        Some(ArchiveFormat::Zip)
    );
    assert_eq!(
        ArchiveFormat::from_name("python.3.12.7.nupkg"),
        Some(ArchiveFormat::Zip)
    );
    assert_eq!(
        ArchiveFormat::from_name("toolchain.7z"),
        Some(ArchiveFormat::SevenZ)
    );
    assert_eq!(ArchiveFormat::from_name("innosetup-6.7.4.exe"), None);
}

#[test]
fn zip_extraction_supports_strip_root_subdir_and_rejects_zip_slip() {
    let tmp = TempDir::new().unwrap();

    // 1. Flat zip (strip_single_root = false)
    let flat_zip = tmp.path().join("flat.zip");
    write_zip(
        &flat_zip,
        &[
            ("dotnet.exe", b"mz-dotnet"),
            ("sdk/10.0/MSBuild.dll", b"dll"),
        ],
    );
    let flat_dest = tmp.path().join("flat-out");
    extract_archive_into(&flat_zip, ArchiveFormat::Zip, &flat_dest, false).unwrap();
    assert_eq!(
        fs::read(flat_dest.join("dotnet.exe")).unwrap(),
        b"mz-dotnet"
    );
    assert_eq!(
        fs::read(flat_dest.join("sdk/10.0/MSBuild.dll")).unwrap(),
        b"dll"
    );

    // 2. Wrapped zip (strip_single_root = true, like NSIS)
    let wrapped_zip = tmp.path().join("nsis.zip");
    write_zip(
        &wrapped_zip,
        &[
            ("nsis-3.10/makensis.exe", b"mz-nsis"),
            ("nsis-3.10/Include/MUI2.nsh", b"mui"),
        ],
    );
    let nsis_dest = tmp.path().join("nsis-out");
    extract_archive_into(&wrapped_zip, ArchiveFormat::Zip, &nsis_dest, true).unwrap();
    assert_eq!(
        fs::read(nsis_dest.join("makensis.exe")).unwrap(),
        b"mz-nsis"
    );
    assert_eq!(
        fs::read(nsis_dest.join("Include/MUI2.nsh")).unwrap(),
        b"mui"
    );

    // 3. NuGet `.nupkg` subdir extraction (`tools/`)
    let nupkg = tmp.path().join("python.3.12.7.nupkg");
    write_zip(
        &nupkg,
        &[
            ("[Content_Types].xml", b"<Types/>"),
            ("python.nuspec", b"<package/>"),
            ("tools/python.exe", b"mz-py"),
            ("tools/Lib/site.py", b"# site"),
        ],
    );
    let py_dest = tmp.path().join("py-out");
    extract_zip_subdir(&nupkg, "tools", &py_dest).unwrap();
    assert_eq!(fs::read(py_dest.join("python.exe")).unwrap(), b"mz-py");
    assert_eq!(fs::read(py_dest.join("Lib/site.py")).unwrap(), b"# site");
    assert!(!py_dest.join("python.nuspec").exists());

    // 4. Zip-Slip rejection
    let evil_zip = tmp.path().join("evil.zip");
    write_zip(&evil_zip, &[("../escaped.txt", b"pwned")]);
    let evil_dest = tmp.path().join("evil-out");
    let err = extract_archive_into(&evil_zip, ArchiveFormat::Zip, &evil_dest, false).unwrap_err();
    assert!(matches!(err, WinesmithError::ArchiveExtract { .. }));
    assert!(!tmp.path().join("escaped.txt").exists());
}

#[test]
fn sevenz_roundtrip_extracts_pure_rust_7z_archive() {
    let tmp = TempDir::new().unwrap();
    let src_dir = tmp.path().join("src");
    fs::create_dir_all(src_dir.join("bin")).unwrap();
    fs::write(src_dir.join("bin/tool.exe"), b"mz-7z-tool").unwrap();
    fs::write(src_dir.join("VERSION"), b"1.2.3").unwrap();

    let archive = tmp.path().join("sdk.7z");
    sevenz_rust2::compress_to_path(&src_dir, &archive).unwrap();

    let dest = tmp.path().join("out");
    extract_archive_into(&archive, ArchiveFormat::SevenZ, &dest, false).unwrap();
    assert_eq!(fs::read(dest.join("bin/tool.exe")).unwrap(), b"mz-7z-tool");
    assert_eq!(fs::read(dest.join("VERSION")).unwrap(), b"1.2.3");
}
