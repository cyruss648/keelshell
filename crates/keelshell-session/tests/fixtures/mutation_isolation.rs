//! Shared mutation admission exercised through actual owned TCP/SFTP handlers.
use super::*;
use keelshell_session::sftp::{RegularFileSnapshot, SftpSession, TransferHandle};
use std::future::Future;
use std::path::Path;
use std::sync::atomic::AtomicBool;

async fn wait_for(predicate: impl Fn() -> bool) -> Result<(), Box<dyn Error>> {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !predicate() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await?;
    Ok(())
}

async fn terminal(handle: &mut TransferHandle) -> Result<TransferEvent, Box<dyn Error>> {
    tokio::time::timeout(Duration::from_secs(7), async {
        while let Some(event) = handle.recv().await {
            if matches!(
                event,
                TransferEvent::Completed { .. }
                    | TransferEvent::Cancelled { .. }
                    | TransferEvent::Failed { .. }
                    | TransferEvent::Uncertain { .. }
            ) {
                return Ok(event);
            }
        }
        Err::<_, Box<dyn Error>>("transfer ended without a terminal receipt".into())
    })
    .await?
}

async fn isolation<T>(
    operation: impl Future<Output = Result<T, SessionError>>,
    quarantined: bool,
    name: &str,
) -> Result<(), Box<dyn Error>> {
    // Admission rejection is immediate. Waiting for the held WRITE would mask
    // a bypass, and its eventual fixture fallback must never satisfy this test.
    let result = tokio::time::timeout(Duration::from_secs(3), operation).await?;
    match result {
        Err(SessionError::MutationBusy) if !quarantined => Ok(()),
        Err(SessionError::MutationQuarantined) if quarantined => Ok(()),
        Err(error) => panic!("{name}: expected shared isolation, got {error:?}"),
        Ok(_) => panic!("{name}: conflicting operation was admitted"),
    }
}

async fn all_public_mutators_are_isolated(
    sftp: &SftpSession,
    baseline: &RegularFileSnapshot,
    parent: &keelshell_session::sftp::RemoteEntry,
    source: &Path,
    download: &Path,
    quarantined: bool,
) -> Result<(), Box<dyn Error>> {
    let path = baseline.entry.path.as_str();
    isolation(sftp.write(path, b"bypass"), quarantined, "write").await?;
    isolation(sftp.upload(source, path), quarantined, "upload").await?;
    isolation(
        sftp.write_atomic(path, b"bypass"),
        quarantined,
        "write_atomic",
    )
    .await?;
    isolation(
        sftp.upload_atomic(source, path),
        quarantined,
        "upload_atomic",
    )
    .await?;
    isolation(
        sftp.write_regular_reviewed(baseline, b"bypass"),
        quarantined,
        "write_regular_reviewed",
    )
    .await?;
    let authorized = || true;
    isolation(
        sftp.write_regular_reviewed_authorized(baseline, b"bypass", &authorized),
        quarantined,
        "authorized reviewed writer",
    )
    .await?;
    isolation(
        sftp.download(path, download),
        quarantined,
        "download source",
    )
    .await?;
    isolation(sftp.mkdir(path), quarantined, "mkdir").await?;
    isolation(sftp.rename(path, "/moved"), quarantined, "rename source").await?;
    isolation(
        sftp.rename("/candidate", path),
        quarantined,
        "rename destination",
    )
    .await?;
    isolation(sftp.remove(path), quarantined, "remove").await?;
    isolation(sftp.rmdir(path), quarantined, "rmdir").await?;
    isolation(
        sftp.set_permissions_reviewed(&baseline.entry, 0o600),
        quarantined,
        "file permissions",
    )
    .await?;
    isolation(sftp.rmdir(&parent.path), quarantined, "parent rmdir").await?;
    isolation(
        sftp.set_permissions_reviewed(parent, 0o755),
        quarantined,
        "parent permissions",
    )
    .await?;
    assert!(!download.exists(), "blocked download created local output");
    assert_eq!(sftp.canonicalize(path).await?, path);
    assert_eq!(sftp.read(path, 64 * 1024).await?, baseline.content);
    let observed = sftp.read_regular_snapshot(path, 64 * 1024).await?;
    assert_eq!(observed.content, baseline.content);
    assert_eq!(observed.entry.permissions, baseline.entry.permissions);
    assert_eq!(observed.entry.modified, baseline.entry.modified);
    assert_eq!(sftp.read("/candidate", 100).await?, b"candidate stays");
    assert!(sftp.inspect_entry("/moved").await?.is_none());
    assert!(
        sftp.list(&parent.path)
            .await?
            .iter()
            .any(|entry| entry.path == path)
    );
    Ok(())
}

#[tokio::test]
async fn every_public_mutator_obeys_active_and_unknown_queue_isolation_until_exact_consent()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = Arc::new(session.sftp().await?);
    sftp.mkdir("/protected").await?;
    sftp.write("/protected/file", b"reviewed original").await?;
    sftp.write("/candidate", b"candidate stays").await?;
    let baseline = sftp
        .read_regular_snapshot("/protected/file", 64 * 1024)
        .await?;
    let parent = sftp
        .inspect_entry("/protected")
        .await?
        .ok_or("missing fixture parent")?;
    let local = tempfile::tempdir()?;
    let source = local.path().join("source");
    let download = local.path().join("blocked-download");
    tokio::fs::write(&source, vec![0x51; 256 * 1024]).await?;
    let spec = TransferSpec::upload(&source, "/protected/file");
    let queue = sftp.clone().transfer_queue();
    queue.set_parallelism(2)?;
    let hold = server
        .filesystem
        .hold_atomic_upload_after_first("/protected/file")?;
    let mut running = queue.enqueue_atomic_upload(spec.clone()).await?;
    wait_for(|| hold.entered() == 1).await?;
    let before = server.filesystem.transfer_writes_started();
    all_public_mutators_are_isolated(&sftp, &baseline, &parent, &source, &download, false).await?;
    let sync_spec = TransferSpec::upload(local.path(), "/protected");
    let authorized = || true;
    isolation(
        sftp.reserve_directory_sync(&sync_spec, &authorized),
        false,
        "directory sync root against active child",
    )
    .await?;
    assert_eq!(server.filesystem.transfer_writes_started(), before);
    assert_eq!(hold.entered(), 1);
    sftp.write_atomic("/spare", b"independent active write")
        .await?;
    assert_eq!(sftp.read("/spare", 100).await?, b"independent active write");
    running.cancel();
    assert!(matches!(
        terminal(&mut running).await?,
        TransferEvent::Uncertain { bytes: 32768, .. }
    ));
    let before = server.filesystem.transfer_writes_started();
    all_public_mutators_are_isolated(&sftp, &baseline, &parent, &source, &download, true).await?;
    isolation(
        sftp.reserve_directory_sync(&sync_spec, &authorized),
        true,
        "directory sync root against unknown child",
    )
    .await?;
    assert_eq!(server.filesystem.transfer_writes_started(), before);
    sftp.write_atomic("/spare", b"independent unknown write")
        .await?;
    assert_eq!(
        sftp.read("/spare", 100).await?,
        b"independent unknown write"
    );
    assert!(!hold.expired());
    hold.release();
    queue.close().await?;
    sftp.close().await?;
    let fresh = Arc::new(session.sftp().await?);
    let review = fresh.inspect_transfer_quarantine(&spec).await?;
    assert!(
        review
            .entries()
            .iter()
            .any(|entry| entry.destination == "/protected/file" && entry.reservation_id > 0)
    );
    assert!(
        fresh
            .acknowledge_transfer_quarantine(&review, &AtomicBool::new(true))
            .await
            .is_err()
    );
    isolation(
        fresh.write_regular_reviewed(&baseline, b"approved after consent"),
        true,
        "revoked risk consent",
    )
    .await?;
    fresh
        .acknowledge_transfer_quarantine(&review, &AtomicBool::new(false))
        .await?;
    assert!(
        fresh
            .acknowledge_transfer_quarantine(&review, &AtomicBool::new(false))
            .await
            .is_err(),
        "exact consent is single-use"
    );
    fresh
        .write_regular_reviewed(&baseline, b"approved after consent")
        .await?;
    assert_eq!(
        fresh.read_regular("/protected/file", 64 * 1024).await?,
        b"approved after consent"
    );
    fresh.close().await?;
    session.close().await?;
    Ok(())
}

#[tokio::test]
async fn dropping_direct_reviewed_write_at_actual_pending_write_quarantines_other_connections()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = Arc::new(session.sftp().await?);
    sftp.write("/direct", b"old direct target").await?;
    let baseline = sftp.read_regular_snapshot("/direct", 64 * 1024).await?;
    let replacement = vec![0x62; 64 * 1024];
    let hold = server
        .filesystem
        .hold_atomic_upload_after_first("/direct")?;
    let mut writer = Box::pin(sftp.write_regular_reviewed(&baseline, &replacement));
    tokio::select! {
        result = &mut writer => panic!("writer finished before its pending WRITE: {result:?}"),
        result = wait_for(|| hold.entered() == 1) => result?,
    }
    assert_eq!(
        sftp.read_regular("/direct", 64 * 1024).await?,
        baseline.content
    );
    assert_eq!(
        server.filesystem.transfer_writes_started(),
        3,
        "seed plus first and held second WRITE reached the server"
    );
    drop(writer);
    let other_session = SshSession::connect(options(&server)).await?;
    let other = other_session.sftp().await?;
    isolation(
        other.write_atomic("/direct", b"bypass"),
        true,
        "cross-connection direct unknown",
    )
    .await?;
    other
        .write_atomic("/direct-independent", b"allowed")
        .await?;
    assert_eq!(
        other.read_regular("/direct", 64 * 1024).await?,
        baseline.content
    );
    let local = tempfile::tempdir()?;
    let spec = TransferSpec::upload(local.path().join("review-source"), "/direct");
    let pending_review = other.inspect_transfer_quarantine(&spec).await?;
    assert!(
        pending_review
            .entries()
            .iter()
            .any(|entry| entry.destination == "/direct")
    );
    assert!(!hold.expired());
    hold.release();
    sftp.close().await?;
    // Owned staging cleanup may change an observed temporary pathname. Consent
    // must use fresh exact observations after that cleanup completion boundary.
    let review = other.inspect_transfer_quarantine(&spec).await?;
    other
        .acknowledge_transfer_quarantine(&review, &AtomicBool::new(false))
        .await?;
    other
        .write_regular_reviewed(&baseline, b"explicitly accepted followup")
        .await?;
    assert_eq!(
        other.read_regular("/direct", 64 * 1024).await?,
        b"explicitly accepted followup"
    );
    other.close().await?;
    other_session.close().await?;
    session.close().await?;
    Ok(())
}

#[tokio::test]
async fn direct_reviewed_raw_status_rejection_preserves_target_and_needs_no_risk_consent()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = session.sftp().await?;
    sftp.write("/rejected-direct", b"preserved direct target")
        .await?;
    let baseline = sftp
        .read_regular_snapshot("/rejected-direct", 64 * 1024)
        .await?;
    server.filesystem.set_atomic_write_failure(true);
    let bytes = vec![0x35; 64 * 1024];
    assert!(
        matches!(
            sftp.write_regular_reviewed(&baseline, &bytes).await,
            Err(SessionError::Sftp(_))
        ),
        "an acknowledged STATUS failure is a definite transport rejection"
    );
    assert_eq!(server.filesystem.atomic_writes_started(), 2);
    assert_eq!(
        sftp.read_regular("/rejected-direct", 64 * 1024).await?,
        baseline.content
    );
    sftp.close().await?;
    let fresh = session.sftp().await?;
    let root = tempfile::tempdir()?;
    let spec = TransferSpec::upload(root.path().join("source"), "/rejected-direct");
    assert!(fresh.inspect_transfer_quarantine(&spec).await.is_err());
    server.filesystem.set_atomic_write_failure(false);
    fresh.write_regular_reviewed(&baseline, &bytes).await?;
    assert_eq!(
        fresh.read_regular("/rejected-direct", 64 * 1024).await?,
        bytes
    );
    fresh.close().await?;
    session.close().await?;
    Ok(())
}

#[tokio::test]
async fn authorization_revoked_during_actual_metadata_preflight_creates_no_write_or_quarantine()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = session.sftp().await?;
    sftp.write("/authorized", b"reviewed authority target")
        .await?;
    let baseline = sftp.read_regular_snapshot("/authorized", 64 * 1024).await?;
    let held = server.filesystem.hold_metadata_path("/authorized")?;
    let revoked = AtomicBool::new(false);
    let authorized = || !revoked.load(Ordering::Acquire);
    let before = server.filesystem.transfer_writes_started();
    let mut writer = Box::pin(sftp.write_regular_reviewed_authorized(
        &baseline,
        b"must stay unsent",
        &authorized,
    ));
    tokio::select! {
        result = &mut writer => panic!("writer finished before metadata barrier: {result:?}"),
        result = wait_for(|| held.entered() == 1) => result?,
    }
    revoked.store(true, Ordering::Release);
    assert!(!held.expired());
    held.release();
    assert!(matches!(writer.await, Err(SessionError::Closed)));
    assert_eq!(server.filesystem.transfer_writes_started(), before);
    assert_eq!(server.filesystem.atomic_writes_started(), 0);
    assert_eq!(
        sftp.read_regular("/authorized", 64 * 1024).await?,
        baseline.content
    );
    let local = tempfile::tempdir()?;
    let spec = TransferSpec::upload(local.path().join("source"), "/authorized");
    assert!(sftp.inspect_transfer_quarantine(&spec).await.is_err());
    revoked.store(false, Ordering::Release);
    sftp.write_regular_reviewed_authorized(&baseline, b"fresh authorized write", &authorized)
        .await?;
    assert_eq!(
        sftp.read_regular("/authorized", 64 * 1024).await?,
        b"fresh authorized write"
    );
    sftp.close().await?;
    session.close().await?;
    Ok(())
}

#[tokio::test]
async fn authorized_writer_revoked_and_dropped_during_pending_write_retains_unknown_isolation()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = session.sftp().await?;
    sftp.write("/revoked-pending", b"original pending target")
        .await?;
    let baseline = sftp
        .read_regular_snapshot("/revoked-pending", 64 * 1024)
        .await?;
    let hold = server
        .filesystem
        .hold_atomic_upload_after_first("/revoked-pending")?;
    let revoked = AtomicBool::new(false);
    let authorized = || !revoked.load(Ordering::Acquire);
    let replacement = vec![0x72; 64 * 1024];
    let mut writer =
        Box::pin(sftp.write_regular_reviewed_authorized(&baseline, &replacement, &authorized));
    tokio::select! {
        result = &mut writer => panic!("writer finished before pending WRITE: {result:?}"),
        result = wait_for(|| hold.entered() == 1) => result?,
    }
    revoked.store(true, Ordering::Release);
    // This mirrors the caller's lease-revoked select dropping the transport
    // future. Local cancellation cannot establish the held remote reply.
    drop(writer);
    isolation(
        sftp.write_regular_reviewed(&baseline, b"bypass"),
        true,
        "revoked pending WRITE",
    )
    .await?;
    assert_eq!(
        sftp.read_regular("/revoked-pending", 64 * 1024).await?,
        baseline.content
    );
    let local = tempfile::tempdir()?;
    let spec = TransferSpec::upload(local.path().join("source"), "/revoked-pending");
    assert!(
        sftp.inspect_transfer_quarantine(&spec)
            .await?
            .entries()
            .iter()
            .any(|entry| entry.destination == "/revoked-pending")
    );
    assert!(!hold.expired());
    hold.release();
    sftp.close().await?;
    session.close().await?;
    Ok(())
}

#[tokio::test]
async fn rejected_write_with_unacknowledged_owned_cleanup_is_unknown_not_failed()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = Arc::new(session.sftp().await?);
    sftp.write("/cleanup-original", b"original").await?;
    let local = tempfile::tempdir()?;
    let source = local.path().join("source");
    tokio::fs::write(&source, vec![0x79; 128 * 1024]).await?;
    let queue = sftp.clone().transfer_queue();
    let held_write = server
        .filesystem
        .hold_atomic_upload_after_first("/cleanup-original")?;
    let mut transfer = queue
        .enqueue_atomic_upload(TransferSpec::upload(&source, "/cleanup-original"))
        .await?;
    wait_for(|| held_write.entered() == 1).await?;
    let temporary = sftp
        .list("/")
        .await?
        .into_iter()
        .find(|entry| entry.path.contains(".cleanup-original.keelshell-"))
        .ok_or("missing owned temporary")?
        .path;
    let cleanup = server.filesystem.hold_remove_path(&temporary)?;
    server.filesystem.set_atomic_write_failure(true);
    held_write.release();
    wait_for(|| cleanup.entered() == 1).await?;
    isolation(
        sftp.write_atomic("/cleanup-original", b"bypass"),
        false,
        "owned cleanup retains active final",
    )
    .await?;
    sftp.write_atomic("/cleanup-spare", b"independent").await?;
    assert!(matches!(
        terminal(&mut transfer).await?,
        TransferEvent::Uncertain { bytes: 32768, .. }
    ));
    assert!(!cleanup.expired());
    isolation(
        sftp.write_atomic("/cleanup-original", b"bypass"),
        true,
        "cleanup unknown final",
    )
    .await?;
    let review = sftp
        .inspect_remote_mutation_quarantine("/cleanup-original")
        .await?;
    assert_eq!(review.entries().len(), 2);
    assert!(
        review
            .entries()
            .iter()
            .any(|entry| entry.destination == temporary)
    );
    assert_eq!(sftp.read("/cleanup-original", 100).await?, b"original");
    cleanup.release();
    queue.close().await?;
    sftp.close().await?;
    let fresh = session.sftp().await?;
    isolation(
        fresh.write_atomic("/cleanup-original", b"late cleanup bypass"),
        true,
        "late cleanup cannot clear IDs",
    )
    .await?;
    assert_eq!(
        fresh
            .inspect_remote_mutation_quarantine("/cleanup-original")
            .await?
            .entries()
            .iter()
            .map(|entry| entry.reservation_id)
            .collect::<Vec<_>>(),
        review
            .entries()
            .iter()
            .map(|entry| entry.reservation_id)
            .collect::<Vec<_>>()
    );
    fresh.close().await?;
    session.close().await?;
    Ok(())
}

#[tokio::test]
async fn closing_sftp_owner_cancels_its_queue_without_replay_or_false_remote_rollback()
-> Result<(), Box<dyn Error>> {
    for pending_write in [false, true] {
        let server = serve().await?;
        let session = SshSession::connect(options(&server)).await?;
        let sftp = Arc::new(session.sftp().await?);
        sftp.write("/owner-close", b"original").await?;
        let local = tempfile::tempdir()?;
        let source = local.path().join("source");
        tokio::fs::write(&source, vec![0x7a; 128 * 1024]).await?;
        let spec = TransferSpec::upload(&source, "/owner-close");
        let queue = sftp.clone().transfer_queue();
        let held = server
            .filesystem
            .hold_atomic_upload_after_first("/owner-close")?;
        let mut transfer = queue.enqueue_atomic_upload(spec.clone()).await?;
        if pending_write {
            wait_for(|| held.entered() == 1).await?;
        } else {
            transfer.pause();
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    if matches!(
                        transfer.recv().await,
                        Some(TransferEvent::Paused { transferred: 0, .. })
                    ) {
                        break;
                    }
                }
            })
            .await?;
        }
        sftp.close().await?;
        assert!(matches!(
            queue.enqueue_atomic_upload(spec).await,
            Err(SessionError::Closed)
        ));
        if pending_write {
            assert!(matches!(
                terminal(&mut transfer).await?,
                TransferEvent::Uncertain { bytes: 32768, .. }
            ));
        } else {
            assert!(matches!(
                terminal(&mut transfer).await?,
                TransferEvent::Cancelled { bytes: 0, .. }
            ));
        }
        assert!(!held.expired());
        held.release();
        queue.close().await?;
        let fresh = session.sftp().await?;
        assert_eq!(fresh.read("/owner-close", 100).await?, b"original");
        if pending_write {
            isolation(
                fresh.write_atomic("/owner-close", b"no rollback claim"),
                true,
                "closed owner unknown",
            )
            .await?;
        } else {
            fresh
                .write_atomic("/owner-close", b"fresh separately admitted")
                .await?;
        }
        fresh.write_atomic("/owner-spare", b"usable").await?;
        assert!(!session.is_closed());
        fresh.close().await?;
        session.close().await?;
    }
    Ok(())
}

#[tokio::test]
async fn unexpected_rename_packet_retains_unknown_even_after_observed_publication()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = Arc::new(session.sftp().await?);
    sftp.write("/wrong-reply", b"original").await?;
    server.filesystem.set_unexpected_atomic_reply(true);
    assert!(matches!(
        sftp.write_atomic("/wrong-reply", b"published but no STATUS")
            .await,
        Err(SessionError::MutationUncertain)
    ));
    assert_eq!(
        sftp.read("/wrong-reply", 100).await?,
        b"published but no STATUS"
    );
    server.filesystem.set_unexpected_atomic_reply(false);
    isolation(
        sftp.write_atomic("/wrong-reply", b"automatic follow-up"),
        true,
        "unexpected rename reply",
    )
    .await?;
    let review = sftp
        .inspect_remote_mutation_quarantine("/wrong-reply")
        .await?;
    assert_eq!(review.entries().len(), 2);
    sftp.write_atomic("/wrong-reply-spare", b"independent")
        .await?;
    sftp.acknowledge_transfer_quarantine(&review, &AtomicBool::new(false))
        .await?;
    sftp.write_atomic("/wrong-reply", b"new separately reviewed write")
        .await?;
    sftp.close().await?;
    session.close().await?;
    Ok(())
}

// Only ssh_loopback imports this module. The shared packet handler itself is
// compiled into several independent test binaries.
mod incoming_mutations {
    use crate::sftp_fixture::Filesystem;
    use russh_sftp::protocol::{FileAttributes, OpenFlags, StatusCode};
    use russh_sftp::server::Handler;

    async fn counted<T>(
        observer: &Filesystem,
        request: impl Future<Output = Result<T, StatusCode>>,
    ) -> Result<T, StatusCode> {
        let before = observer.mutation_requests();
        let result = request.await;
        assert_eq!(observer.mutation_requests(), before + 1);
        result
    }

    #[tokio::test]
    async fn read_only_handles_and_metadata_do_not_count() -> Result<(), StatusCode> {
        let observer = Filesystem::default();
        observer
            .replace_external_file("/a", b"fixture")
            .map_err(|_| StatusCode::Failure)?;
        let mut fs = observer.clone();
        fs.realpath(1, "/a".into()).await?;
        fs.lstat(2, "/a".into()).await?;
        let file = fs
            .open(3, "/a".into(), OpenFlags::READ, FileAttributes::empty())
            .await?
            .handle;
        fs.fstat(4, file.clone()).await?;
        fs.read(5, file.clone(), 0, 7).await?;
        fs.close(6, file).await?;
        let directory = fs.opendir(7, "/".into()).await?.handle;
        fs.readdir(8, directory.clone()).await?;
        fs.close(9, directory).await?;
        assert!(
            fs.extended(10, "statvfs@openssh.com".into(), vec![])
                .await
                .is_err()
        );
        assert_eq!(observer.mutation_requests(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn open_alone_can_mutate_even_without_a_write_packet() -> Result<(), StatusCode> {
        let observer = Filesystem::default();
        let mut fs = observer.clone();
        for flags in [
            OpenFlags::CREATE,
            OpenFlags::APPEND,
            OpenFlags::WRITE,
            OpenFlags::TRUNCATE,
        ] {
            if flags.contains(OpenFlags::TRUNCATE) {
                observer
                    .replace_external_file("/a", b"existing")
                    .map_err(|_| StatusCode::Failure)?;
            }
            let file = counted(
                &observer,
                fs.open(1, "/a".into(), flags, FileAttributes::empty()),
            )
            .await?;
            fs.close(2, file.handle).await?;
            assert_eq!(fs.lstat(3, "/a".into()).await?.attrs.size, Some(0));
        }
        assert!(
            counted(
                &observer,
                fs.open(4, "/a".into(), OpenFlags::EXCLUDE, FileAttributes::empty())
            )
            .await
            .is_err()
        );
        assert_eq!(observer.mutation_requests(), 5);
        assert_eq!(observer.transfer_writes_started(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn writes_directory_changes_and_both_renames_count_once() -> Result<(), StatusCode> {
        let observer = Filesystem::default();
        let mut fs = observer.clone();
        let file = counted(
            &observer,
            fs.open(
                1,
                "/a".into(),
                OpenFlags::CREATE | OpenFlags::WRITE,
                FileAttributes::empty(),
            ),
        )
        .await?;
        counted(&observer, fs.write(2, file.handle.clone(), 0, vec![1])).await?;
        fs.close(3, file.handle).await?;
        let mut attrs = FileAttributes::empty();
        attrs.permissions = Some(0o600);
        counted(&observer, fs.setstat(4, "/a".into(), attrs)).await?;
        counted(&observer, fs.rename(5, "/a".into(), "/b".into())).await?;
        let payload = b"\0\0\0\x02/b\0\0\0\x02/c".to_vec();
        counted(
            &observer,
            fs.extended(6, "posix-rename@openssh.com".into(), payload),
        )
        .await?;
        counted(&observer, fs.remove(7, "/c".into())).await?;
        counted(
            &observer,
            fs.mkdir(8, "/dir".into(), FileAttributes::empty()),
        )
        .await?;
        counted(&observer, fs.rmdir(9, "/dir".into())).await?;
        assert_eq!(observer.transfer_writes_started(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn remove_counts_while_held_before_validation() -> Result<(), StatusCode> {
        let observer = Filesystem::default();
        let mut fs = observer.clone();
        let hold = observer
            .hold_remove_path("/missing")
            .map_err(|_| StatusCode::Failure)?;
        let mut request = std::pin::pin!(fs.remove(1, "/missing".into()));
        std::future::poll_fn(|cx| {
            assert!(request.as_mut().poll(cx).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
        assert!(hold.entered() == 1 && !hold.expired());
        assert_eq!(observer.mutation_requests(), 1);
        hold.release();
        assert!(
            request
                .await
                .is_err_and(|code| code == StatusCode::NoSuchFile)
        );
        assert_eq!(observer.mutation_requests(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn invalid_and_unsupported_attempts_count_before_validation() {
        let observer = Filesystem::default();
        let mut fs = observer.clone();
        assert!(
            counted(&observer, fs.write(1, vec![0].into(), 0, vec![]))
                .await
                .is_err()
        );
        assert_eq!(observer.transfer_writes_started(), 0);
        assert!(
            counted(
                &observer,
                fs.fsetstat(2, vec![0].into(), FileAttributes::empty())
            )
            .await
            .is_err()
        );
        assert!(
            counted(&observer, fs.symlink(3, "/s".into(), "/a".into()))
                .await
                .is_err()
        );
        assert!(
            counted(&observer, fs.remove(4, "/missing".into()))
                .await
                .is_err()
        );
        assert!(
            counted(
                &observer,
                fs.extended(5, "posix-rename@openssh.com".into(), vec![])
            )
            .await
            .is_err()
        );
        fs.set_atomic_unsupported(true);
        assert!(
            counted(
                &observer,
                fs.extended(6, "posix-rename@openssh.com".into(), vec![])
            )
            .await
            .is_err()
        );
        assert!(
            counted(
                &observer,
                fs.extended(7, "hardlink@openssh.com".into(), vec![])
            )
            .await
            .is_err()
        );
    }
}
