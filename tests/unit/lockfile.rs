use std::fs;

use tempfile::TempDir;
use winesmith::config::lockfile::{
    LOCK_VERSION, LockedArtifact, LockedRunner, Lockfile, compute_sha256_bytes,
    verify_sha256_bytes, verify_sha256_file,
};
use winesmith::config::schema::{RunnerKind, WindowsArch};
use winesmith::error::{WinesmithError, exit_codes};

#[test]
fn lockfile_roundtrip_sorts_artifacts_deterministically() {
    let tmp = TempDir::new().unwrap();
    let lock_path = tmp.path().join("winesmith.lock");

    let sha_a = compute_sha256_bytes(b"artifact-a");
    let sha_b = compute_sha256_bytes(b"artifact-b");
    let sha_r = compute_sha256_bytes(b"runner-bin");

    let mut lock = Lockfile::new();
    lock.upsert_runner(LockedRunner {
        kind: RunnerKind::Kron4ek,
        version: "10.0-staging-amd64-wow64".to_string(),
        url: "https://example.com/wine.tar.xz".to_string(),
        sha256: sha_r.clone(),
    })
    .unwrap();

    // Insert in reverse order to verify deterministic sorting on save
    lock.upsert_artifact(LockedArtifact {
        recipe: "python".to_string(),
        version: "3.12.7".to_string(),
        arch: WindowsArch::Win64,
        url: "https://example.com/python.zip".to_string(),
        sha256: sha_b.clone(),
    })
    .unwrap();
    lock.upsert_artifact(LockedArtifact {
        recipe: "dotnet".to_string(),
        version: "10.0.403".to_string(),
        arch: WindowsArch::Win64,
        url: "https://example.com/dotnet.zip".to_string(),
        sha256: sha_a.clone(),
    })
    .unwrap();

    lock.save(&lock_path).unwrap();
    let reloaded = Lockfile::load(&lock_path).unwrap();

    assert_eq!(reloaded.lock_version, LOCK_VERSION);
    assert_eq!(reloaded.artifacts.len(), 2);
    assert_eq!(reloaded.artifacts[0].recipe, "dotnet");
    assert_eq!(reloaded.artifacts[1].recipe, "python");
    assert_eq!(
        reloaded
            .require_runner(RunnerKind::Kron4ek, "10.0-staging-amd64-wow64")
            .unwrap()
            .sha256,
        sha_r
    );
    assert_eq!(
        reloaded
            .require_artifact("dotnet", "10.0.403", WindowsArch::Win64)
            .unwrap()
            .sha256,
        sha_a
    );
}

#[test]
fn locked_mode_detects_missing_lockfile_and_mismatches() {
    let tmp = TempDir::new().unwrap();
    let missing = tmp.path().join("winesmith.lock");
    let err = Lockfile::load_required(&missing).unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);
    assert!(matches!(err, WinesmithError::LockfileMissing { .. }));

    let mut lock = Lockfile::new();
    lock.upsert_runner(LockedRunner {
        kind: RunnerKind::Kron4ek,
        version: "10.0-staging-amd64-wow64".to_string(),
        url: "https://example.com/wine.tar.xz".to_string(),
        sha256: compute_sha256_bytes(b"runner"),
    })
    .unwrap();

    let runner_err = lock
        .require_runner(RunnerKind::Kron4ek, "11.0-staging-amd64-wow64")
        .unwrap_err();
    assert_eq!(runner_err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);
    assert!(matches!(
        runner_err,
        WinesmithError::LockfileMismatch { .. }
    ));

    let art_err = lock
        .require_artifact("inno", "6.3.3", WindowsArch::Win64)
        .unwrap_err();
    assert_eq!(art_err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);
    assert!(matches!(art_err, WinesmithError::LockfileMismatch { .. }));
}

#[test]
fn sha256_verification_checks_bytes_and_files_case_insensitively() {
    let payload = b"winesmith-test-payload";
    let digest = compute_sha256_bytes(payload);
    let uppercase_digest = digest.to_ascii_uppercase();

    verify_sha256_bytes("payload", payload, &uppercase_digest).unwrap();

    let tmp = TempDir::new().unwrap();
    let file_path = tmp.path().join("archive.zip");
    fs::write(&file_path, payload).unwrap();
    verify_sha256_file("archive.zip", &file_path, &digest).unwrap();

    let wrong = compute_sha256_bytes(b"tampered");
    let err = verify_sha256_file("archive.zip", &file_path, &wrong).unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);
    assert!(matches!(err, WinesmithError::ChecksumMismatch { .. }));
}

#[test]
fn rejects_unsupported_lock_version() {
    let tmp = TempDir::new().unwrap();
    let lock_path = tmp.path().join("winesmith.lock");
    fs::write(&lock_path, "lock_version = 99\n").unwrap();

    let err = Lockfile::load(&lock_path).unwrap_err();
    assert_eq!(err.exit_code(), exit_codes::LOCKFILE_OR_INTEGRITY);
    assert!(matches!(err, WinesmithError::LockfileMismatch { .. }));
}
