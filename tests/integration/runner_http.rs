use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use flate2::Compression;
use flate2::write::GzEncoder;
use lzma_rust2::{XzOptions, XzWriter};
use sha2::{Digest, Sha512};
use tar::{Builder, Header};
use tempfile::TempDir;
use winesmith::config::lockfile::{LockedRunner, Lockfile, compute_sha256_bytes};
use winesmith::config::schema::{ResolvedRunner, RunnerKind};
use winesmith::error::{WinesmithError, exit_codes};
use winesmith::runner::{RunnerLayout, RunnerManager, RunnerPaths};

struct MockHttpServer {
    base_url: String,
    hits: Arc<AtomicUsize>,
}

impl MockHttpServer {
    fn start(routes: HashMap<String, Vec<u8>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let routes = Arc::new(routes);
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&hits);

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                // Drain remaining headers
                loop {
                    let mut header = String::new();
                    match reader.read_line(&mut header) {
                        Ok(0) | Err(_) => break,
                        Ok(_) if header == "\r\n" || header == "\n" => break,
                        Ok(_) => {}
                    }
                }

                let req_path = request_line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                hits_clone.fetch_add(1, Ordering::SeqCst);

                let mut writer = stream;
                if let Some(body) = routes.get(&req_path) {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = writer.write_all(header.as_bytes());
                    let _ = writer.write_all(body);
                } else {
                    let _ = writer.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found",
                    );
                }
                let _ = writer.flush();
            }
        });

        Self {
            base_url: format!("http://{addr}"),
            hits,
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

fn build_synthetic_kron4ek_xz(root_dir_name: &str) -> Vec<u8> {
    let mut compressed = Vec::new();
    let encoder = XzWriter::new(&mut compressed, XzOptions::default()).unwrap();
    let mut tar = Builder::new(encoder);
    for (rel, body) in [
        ("bin/wine", "#!/bin/sh\necho wine-10.0\n"),
        ("bin/wineserver", "#!/bin/sh\nexit 0\n"),
        ("bin/winecfg", "#!/bin/sh\nexit 0\n"),
    ] {
        let mut header = Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(
            &mut header,
            format!("{root_dir_name}/{rel}"),
            body.as_bytes(),
        )
        .unwrap();
    }
    let encoder = tar.into_inner().unwrap();
    encoder.finish().unwrap();
    compressed
}

fn build_synthetic_ge_proton_gz(root_dir_name: &str) -> Vec<u8> {
    let mut compressed = Vec::new();
    let encoder = GzEncoder::new(&mut compressed, Compression::fast());
    let mut tar = Builder::new(encoder);
    for (rel, body) in [
        ("proton", "#!/bin/sh\nexit 0\n"),
        ("files/bin/wine", "#!/bin/sh\necho proton-wine\n"),
    ] {
        let mut header = Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(
            &mut header,
            format!("{root_dir_name}/{rel}"),
            body.as_bytes(),
        )
        .unwrap();
    }
    let encoder = tar.into_inner().unwrap();
    encoder.finish().unwrap();
    compressed
}

fn sha512_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha512::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

#[test]
fn kron4ek_downloads_verifies_caches_lists_and_removes() {
    let archive = build_synthetic_kron4ek_xz("wine-10.0-staging-amd64-wow64");
    let sha256 = compute_sha256_bytes(&archive);
    let checksums = format!("{sha256}  wine-10.0-staging-amd64-wow64.tar.xz\n");

    let mut routes = HashMap::new();
    routes.insert(
        "/10.0/wine-10.0-staging-amd64-wow64.tar.xz".to_string(),
        archive,
    );
    routes.insert("/10.0/sha256sums.txt".to_string(), checksums.into_bytes());
    let server = MockHttpServer::start(routes);

    let tmp = TempDir::new().unwrap();
    let manager = RunnerManager {
        paths: RunnerPaths::new(tmp.path().join("cache"), tmp.path().join("runners")),
        steam_root: None,
        kron4ek_base_url: server.base_url.clone(),
        ge_proton_base_url: server.base_url.clone(),
        path_env: None,
        quiet: true,
    };

    let spec = ResolvedRunner {
        kind: RunnerKind::Kron4ek,
        version: Some("10.0-staging-amd64-wow64".to_string()),
        path: None,
    };

    let first = manager.resolve(&spec, None, false).unwrap();
    assert_eq!(first.id, "kron4ek-10.0-staging-amd64-wow64");
    assert_eq!(first.sha256.as_deref(), Some(sha256.as_str()));
    assert!(matches!(
        first.layout,
        RunnerLayout::Wine {
            arch_wow64: true,
            ..
        }
    ));
    let hits_after_first = server.hits();
    assert_eq!(hits_after_first, 2); // sha256sums.txt + archive

    // Second resolve uses already-extracted directory with zero network calls
    let second = manager.resolve(&spec, None, false).unwrap();
    assert_eq!(second.root_dir, first.root_dir);
    assert_eq!(server.hits(), hits_after_first);

    // Runner list & remove work cleanly
    let listed = manager.list_installed().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "kron4ek-10.0-staging-amd64-wow64");

    manager.remove("kron4ek:10.0-staging-amd64-wow64").unwrap();
    assert!(manager.list_installed().unwrap().is_empty());

    // Re-resolving after runner removal reuses cached verified archive (only fetches sha256sums.txt)
    let third = manager.resolve(&spec, None, false).unwrap();
    assert_eq!(third.sha256.as_deref(), Some(sha256.as_str()));
    assert_eq!(server.hits(), hits_after_first + 1);
}

#[test]
fn kron4ek_aborts_on_upstream_checksum_mismatch_and_recovers_corrupt_cache() {
    let archive = build_synthetic_kron4ek_xz("wine-10.0-staging-amd64-wow64");
    let bad_sha = compute_sha256_bytes(b"wrong-bytes");
    let bad_sums = format!("{bad_sha}  wine-10.0-staging-amd64-wow64.tar.xz\n");

    let mut routes = HashMap::new();
    routes.insert(
        "/10.0/wine-10.0-staging-amd64-wow64.tar.xz".to_string(),
        archive.clone(),
    );
    routes.insert("/10.0/sha256sums.txt".to_string(), bad_sums.into_bytes());
    let bad_server = MockHttpServer::start(routes);

    let tmp = TempDir::new().unwrap();
    let bad_manager = RunnerManager {
        paths: RunnerPaths::new(tmp.path().join("cache"), tmp.path().join("runners")),
        steam_root: None,
        kron4ek_base_url: bad_server.base_url.clone(),
        ge_proton_base_url: bad_server.base_url.clone(),
        path_env: None,
        quiet: true,
    };

    let spec = ResolvedRunner {
        kind: RunnerKind::Kron4ek,
        version: Some("10.0-staging-amd64-wow64".to_string()),
        path: None,
    };

    let err = bad_manager.resolve(&spec, None, false).unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);
    assert!(matches!(err, WinesmithError::ChecksumMismatch { .. }));
    assert!(bad_manager.list_installed().unwrap().is_empty());

    // Corrupt cache entry should be discarded and re-downloaded cleanly against good server
    let good_sha = compute_sha256_bytes(&archive);
    let mut good_routes = HashMap::new();
    good_routes.insert(
        "/10.0/wine-10.0-staging-amd64-wow64.tar.xz".to_string(),
        archive,
    );
    let good_server = MockHttpServer::start(good_routes);

    let mut lock = Lockfile::new();
    lock.upsert_runner(LockedRunner {
        kind: RunnerKind::Kron4ek,
        version: "10.0-staging-amd64-wow64".to_string(),
        url: format!(
            "{}/10.0/wine-10.0-staging-amd64-wow64.tar.xz",
            good_server.base_url
        ),
        sha256: good_sha.clone(),
    })
    .unwrap();

    fs::create_dir_all(tmp.path().join("cache")).unwrap();
    fs::write(
        tmp.path()
            .join("cache/wine-10.0-staging-amd64-wow64.tar.xz"),
        b"corrupted-cache-data",
    )
    .unwrap();

    let locked_manager = RunnerManager {
        paths: RunnerPaths::new(tmp.path().join("cache"), tmp.path().join("runners")),
        steam_root: None,
        kron4ek_base_url: good_server.base_url.clone(),
        ge_proton_base_url: good_server.base_url.clone(),
        path_env: None,
        quiet: true,
    };

    let recovered = locked_manager.resolve(&spec, Some(&lock), true).unwrap();
    assert_eq!(recovered.sha256.as_deref(), Some(good_sha.as_str()));
}

#[test]
fn ge_proton_falls_back_to_legacy_asset_name_and_verifies_sha512() {
    let archive = build_synthetic_ge_proton_gz("GE-Proton9-20");
    let sum512 = format!("{}  GE-Proton9-20.tar.gz\n", sha512_hex(&archive));

    let mut routes = HashMap::new();
    // Only serve legacy unsuffixed asset; modern `-x86_64` returns 404
    routes.insert("/GE-Proton9-20/GE-Proton9-20.tar.gz".to_string(), archive);
    routes.insert(
        "/GE-Proton9-20/GE-Proton9-20.sha512sum".to_string(),
        sum512.into_bytes(),
    );
    let server = MockHttpServer::start(routes);

    let tmp = TempDir::new().unwrap();
    let manager = RunnerManager {
        paths: RunnerPaths::new(tmp.path().join("cache"), tmp.path().join("runners")),
        steam_root: None,
        kron4ek_base_url: server.base_url.clone(),
        ge_proton_base_url: server.base_url.clone(),
        path_env: None,
        quiet: true,
    };

    let installed = manager
        .install_spec("ge-proton:GE-Proton9-20", None, false)
        .unwrap();
    assert_eq!(installed.kind, RunnerKind::GeProton);
    assert_eq!(installed.version, "GE-Proton9-20");
    assert!(matches!(
        installed.layout,
        RunnerLayout::Proton {
            wine_bin: Some(_),
            ..
        }
    ));
}

#[test]
fn cli_runner_detect_and_list_emit_valid_json() {
    let tmp = TempDir::new().unwrap();

    let list_out = assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .env("XDG_DATA_HOME", tmp.path().join("data"))
        .env("XDG_CACHE_HOME", tmp.path().join("cache"))
        .args(["runner", "list", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let list_json: serde_json::Value = serde_json::from_slice(&list_out).unwrap();
    assert_eq!(list_json, serde_json::json!([]));

    let detect_out = assert_cmd::cargo::cargo_bin_cmd!("winesmith")
        .args(["runner", "detect", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let detect_json: serde_json::Value = serde_json::from_slice(&detect_out).unwrap();
    assert!(detect_json.get("local_protons").is_some());
    assert!(detect_json.get("system_wine").is_some());
}
