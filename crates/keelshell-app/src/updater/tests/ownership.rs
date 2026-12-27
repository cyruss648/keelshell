//! All parent-side cleanup decisions are made on a blocking worker.
use super::super::{ManifestSnapshot, StageCleanup, UpdateError, stage_download};
use super::test_release;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, mpsc},
    time::Duration,
};
use tokio::runtime::{Builder, Runtime};

const LIMIT: Duration = Duration::from_secs(5);
const MANIFEST: &[u8] = br#"{"version":"99.0.0"}"#;

fn runtime() -> Runtime {
    Builder::new_current_thread()
        .max_blocking_threads(1)
        .build()
        .expect("cleanup executor")
}

fn drain(runtime: &Runtime) {
    // Single blocking worker. Queued cleanups must run before this barrier.
    let (tx, rx) = mpsc::channel();
    drop(runtime.spawn_blocking(move || {
        let _ = tx.send(());
    }));
    rx.recv_timeout(LIMIT).expect("cleanup barrier");
}

fn approved(root: &Path, runtime: &Runtime) -> (StageCleanup, PathBuf, String) {
    let mut guard =
        StageCleanup::create(root.to_owned(), runtime.handle().clone()).expect("private root");
    let payload = guard.create_payload().expect("private payload");
    fs::write(payload.join("package-manifest.json"), MANIFEST).expect("manifest");
    let digest = ManifestSnapshot::read(&payload).expect("snapshot").digest;
    guard.bind_manifest(&digest).expect("bind approved bytes");
    guard.ready_to_handoff(&payload, &digest).expect("ready");
    (guard, payload, digest)
}

#[test]
fn cancelled_or_colliding_download_never_acquires_an_existing_root() {
    let runtime = runtime();
    let parent = tempfile::tempdir().expect("private parent");
    let root = parent.path().join("collision");
    fs::create_dir(&root).expect("other owner");
    let sentinel = root.join("other");
    fs::write(&sentinel, b"existing").expect("other bytes");
    for (cancelled, expected) in [
        (true, UpdateError::Cancelled),
        (false, UpdateError::Storage),
    ] {
        let error = stage_download(
            root.clone(),
            test_release("x86_64-pc-windows-msvc"),
            b"invalid archive",
            super::super::hex_digest(&Sha256::digest(b"invalid archive")),
            &AtomicBool::new(cancelled),
            runtime.handle().clone(),
        )
        .err();
        assert_eq!(error, Some(expected));
        drain(&runtime);
        assert_eq!(fs::read(&sentinel).expect("preserved"), b"existing");
    }
    let partial = parent.path().join("partial");
    assert!(
        stage_download(
            partial.clone(),
            test_release("x86_64-pc-windows-msvc"),
            b"invalid archive",
            super::super::hex_digest(&Sha256::digest(b"invalid archive")),
            &AtomicBool::new(false),
            runtime.handle().clone(),
        )
        .is_err()
    );
    drain(&runtime);
    assert!(!partial.exists(), "incomplete owned download");
}

#[test]
fn cleanup_retains_an_unclaimed_payload_and_unrecognized_manifest() {
    let runtime = runtime();
    let parent = tempfile::tempdir().expect("private parent");
    let root = parent.path().join("incomplete");
    let mut guard = StageCleanup::create(root.clone(), runtime.handle().clone()).expect("root");
    let foreign = root.join("payload");
    fs::create_dir(&foreign).expect("unowned payload");
    assert!(guard.create_payload().is_err());
    drop(guard);
    drain(&runtime);
    assert!(foreign.is_dir());

    for (name, replacement) in [
        ("changed", Some(b"replacement".as_slice())),
        ("missing", None),
    ] {
        let (guard, payload, digest) = approved(&parent.path().join(name), &runtime);
        let manifest = payload.join("package-manifest.json");
        if let Some(bytes) = replacement {
            fs::write(&manifest, bytes).expect("replacement");
        } else {
            fs::remove_file(&manifest).expect("missing manifest");
        }
        assert!(guard.ready_to_handoff(&payload, &digest).is_err());
        drop(guard);
        drain(&runtime);
        assert!(payload.is_dir());
        assert_eq!(fs::read(manifest).ok().as_deref(), replacement);
    }

    let root = parent.path().join("unchanged");
    let (guard, _, _) = approved(&root, &runtime);
    drop(guard);
    drain(&runtime);
    assert!(!root.exists());
}

#[test]
fn deferred_cleanup_rechecks_recovery_created_after_drop() {
    let runtime = runtime();
    let parent = tempfile::tempdir().expect("private parent");
    for name in [".backup", "recovery-required.txt"] {
        let (guard, payload, _) = approved(&parent.path().join(name), &runtime);
        let (entered, ready) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        drop(runtime.spawn_blocking(move || {
            let _ = entered.send(());
            let _ = gate.recv_timeout(LIMIT);
        }));
        ready.recv_timeout(LIMIT).expect("blocking worker held");
        drop(guard);
        let marker = payload.join(name);
        let saved = if name == ".backup" {
            fs::create_dir(&marker).expect("new recovery");
            marker.join("only-old-image")
        } else {
            marker
        };
        fs::write(&saved, b"retain").expect("preserved evidence");
        release.send(()).expect("release cleanup");
        drain(&runtime);
        assert_eq!(fs::read(saved).expect("recovery"), b"retain");
    }
}

#[test]
fn directory_identity_survives_renames_or_denies_them() {
    let runtime = runtime();
    for replace_root in [true, false] {
        let parent = tempfile::tempdir().expect("private parent");
        let root = parent.path().join("root");
        let (guard, payload, digest) = approved(&root, &runtime);
        let renamed = parent.path().join("renamed");
        let original = if replace_root { &root } else { &payload };
        #[cfg(unix)]
        {
            fs::rename(original, &renamed).expect("move held directory");
            fs::create_dir_all(&payload).expect("other payload");
            fs::write(payload.join("package-manifest.json"), MANIFEST).expect("identical content");
            assert!(guard.ready_to_handoff(&payload, &digest).is_err());
            drop(guard);
            drain(&runtime);
            assert!(renamed.is_dir());
            assert_eq!(
                fs::read(payload.join("package-manifest.json")).expect("other stage"),
                MANIFEST
            );
        }
        #[cfg(windows)]
        {
            assert!(fs::rename(original, &renamed).is_err());
            guard
                .ready_to_handoff(&payload, &digest)
                .expect("same stage");
            drop(guard);
            drain(&runtime);
            assert!(!root.exists());
        }
    }
}

#[test]
fn an_unrecognized_archive_disables_handoff_and_deletion() {
    let runtime = runtime();
    let parent = tempfile::tempdir().expect("private parent");
    let root = parent.path().join("stage");
    let (mut guard, payload, digest) = approved(&root, &runtime);
    let archive = root.join("package.zip");
    fs::write(&archive, b"reviewed").expect("archive");
    let expected = super::super::hex_file_digest(&archive).expect("digest");
    guard
        .bind_archive(&archive, &expected)
        .expect("archive binding");
    guard
        .ready_to_handoff(&payload, &digest)
        .expect("unchanged stage");
    fs::write(&archive, b"replaced").expect("other contents");
    assert!(guard.ready_to_handoff(&payload, &digest).is_err());
    drop(guard);
    drain(&runtime);
    assert_eq!(fs::read(archive).expect("preserved"), b"replaced");
    assert!(payload.exists());
}

#[test]
fn unsupported_backup_links_and_name_collisions_leave_the_original_in_place() {
    use super::super::retain_original;
    let parent = tempfile::tempdir().expect("private volume");
    let app = parent.path().join("app");
    let backup = parent.path().join("copy");
    fs::write(&app, b"original").expect("original");
    let unsupported = retain_original(&app, &backup, |_, _| {
        Err(std::io::ErrorKind::Unsupported.into())
    });
    assert_eq!(unsupported.err(), Some(UpdateError::Install));
    assert!(!backup.exists());
    assert_eq!(fs::read(&app).expect("original"), b"original");
    fs::write(&backup, b"different owner").expect("preexisting");
    let collision = retain_original(&app, &backup, |from, to| fs::hard_link(from, to));
    assert_eq!(collision.err(), Some(UpdateError::RecoveryRequired));
    assert_eq!(fs::read(backup).expect("other copy"), b"different owner");
    assert_eq!(fs::read(app).expect("original"), b"original");
}

#[test]
fn recovery_appearing_after_approval_prevents_finalization_and_removal() {
    use super::super::{cleanup_staging_root, finish_update_staging, stage_cleanup::HelperStage};
    for marker in ["recovery-required.txt", ".backup"] {
        let (root, payload, _) = super::owned_companion_payload();
        let digest = ManifestSnapshot::read(&payload).expect("snapshot").digest;
        let lease = HelperStage::acquire(&payload).expect("identified stage");
        let note = root.path().join(marker);
        fs::write(&note, b"preserved").expect("new marker");
        assert!(lease.release(&payload, &digest).is_err());
        assert!(HelperStage::acquire(&payload).is_err());
        assert!(!finish_update_staging(&payload, Err(UpdateError::Install)));
        cleanup_staging_root(&payload);
        assert_eq!(fs::read(note).expect("retained"), b"preserved");
    }
}
