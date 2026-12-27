//! Existing-file review safeguards through real isolated SSH/SFTP packets.
use super::*;

#[tokio::test]
async fn reviewed_file_replaces_exact_bytes_preserves_mode_and_cleans_staging()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = session.sftp().await?;
    sftp.write("/reviewed.txt", "before中文\n".as_bytes())
        .await?;
    let baseline = sftp
        .read_regular_snapshot("/reviewed.txt", 64 * 1024)
        .await?;
    let replacement = "after中文\nno final newline";
    sftp.write_regular_reviewed(&baseline, replacement.as_bytes())
        .await?;
    assert_eq!(
        sftp.read_regular("/reviewed.txt", 64 * 1024).await?,
        replacement.as_bytes()
    );
    assert_eq!(
        sftp.inspect_entry("/reviewed.txt")
            .await?
            .ok_or_else(|| std::io::Error::other("reviewed fixture file disappeared"))?
            .permissions,
        baseline.entry.permissions
    );
    assert_eq!(sftp.list("/").await?.len(), 1);
    sftp.close().await?;
    session.close().await?;
    Ok(())
}

#[tokio::test]
async fn reviewed_file_refuses_stale_content_and_metadata_before_staging()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = session.sftp().await?;
    sftp.write("/reviewed.txt", b"before").await?;
    let baseline = sftp
        .read_regular_snapshot("/reviewed.txt", 64 * 1024)
        .await?;
    sftp.write("/reviewed.txt", b"change").await?;
    assert!(
        sftp.write_regular_reviewed(&baseline, b"replacement")
            .await
            .is_err()
    );
    assert_eq!(server.filesystem.atomic_writes_started(), 0);
    assert_eq!(
        sftp.read_regular("/reviewed.txt", 64 * 1024).await?,
        b"change"
    );
    server
        .filesystem
        .set_file_mtime("/reviewed.txt", 1710000000)
        .map_err(std::io::Error::other)?;
    let timed = sftp
        .read_regular_snapshot("/reviewed.txt", 64 * 1024)
        .await?;
    assert_eq!(timed.entry.modified, Some(1710000000));
    server
        .filesystem
        .set_file_mtime("/reviewed.txt", 1710000001)
        .map_err(std::io::Error::other)?;
    assert!(
        sftp.write_regular_reviewed(&timed, b"replacement")
            .await
            .is_err()
    );
    assert_eq!(server.filesystem.atomic_writes_started(), 0);
    let baseline = sftp
        .read_regular_snapshot("/reviewed.txt", 64 * 1024)
        .await?;
    sftp.set_permissions_reviewed(&baseline.entry, 0o640)
        .await?;
    assert!(
        sftp.write_regular_reviewed(&baseline, b"replacement")
            .await
            .is_err()
    );
    assert_eq!(server.filesystem.atomic_writes_started(), 0);
    sftp.close().await?;
    session.close().await?;
    Ok(())
}

#[tokio::test]
async fn reviewed_file_requires_existing_regular_complete_bounded_snapshot_and_atomic_capability()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = session.sftp().await?;
    assert!(
        sftp.read_regular_snapshot("/missing", 64 * 1024)
            .await
            .is_err()
    );
    sftp.mkdir("/directory").await?;
    assert!(
        sftp.read_regular_snapshot("/directory", 64 * 1024)
            .await
            .is_err()
    );
    server
        .filesystem
        .insert_symlink("/link")
        .map_err(std::io::Error::other)?;
    assert!(
        sftp.read_regular_snapshot("/link", 64 * 1024)
            .await
            .is_err()
    );
    sftp.write("/reviewed.txt", b"before").await?;
    let baseline = sftp
        .read_regular_snapshot("/reviewed.txt", 64 * 1024)
        .await?;
    assert!(
        sftp.write_regular_reviewed(&baseline, &vec![b'x'; 64 * 1024 + 1])
            .await
            .is_err()
    );
    server.filesystem.set_atomic_unsupported(true);
    let before = server.filesystem.mutation_requests();
    assert!(matches!(
        sftp.write_regular_reviewed_detailed(&baseline, b"replacement", &|| true)
            .await,
        Err(keelshell_session::sftp::ReviewedWriteError::PosixRenameUnavailable)
    ));
    assert!(matches!(
        sftp.write_regular_reviewed(&baseline, b"replacement").await,
        Err(SessionError::Unsupported(_))
    ));
    assert_eq!(server.filesystem.mutation_requests(), before);
    assert_eq!(
        sftp.read_regular("/reviewed.txt", 64 * 1024).await?,
        b"before"
    );
    assert_eq!(server.filesystem.atomic_writes_started(), 0);
    sftp.close().await?;
    session.close().await?;
    drop(server);
    reject_posix_rename_version_two().await
}

async fn reject_posix_rename_version_two() -> Result<(), Box<dyn Error>> {
    // A separate server and SSH session cannot reuse the missing-extension
    // flag. Seed directly so even the first mutating request would be visible.
    let server = serve().await?;
    let path = "/reviewed-v2.txt";
    let original = b"unchanged v2";
    server.filesystem.replace_external_file(path, original)?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = session.sftp().await?;
    let baseline = sftp.read_regular_snapshot(path, 64 * 1024).await?;
    assert_eq!(baseline.content, original);
    assert_eq!(server.filesystem.mutation_requests(), 0);

    // Only new channels now advertise v2. The writer must check its own
    // VERSION packet even though the original SFTP session negotiated v1.
    let mut replies = server.filesystem.advertise_posix_rename_v2()?;
    let result = sftp
        .write_regular_reviewed_detailed(&baseline, b"replacement", &|| true)
        .await;
    assert!(matches!(
        result,
        Err(keelshell_session::sftp::ReviewedWriteError::PosixRenameUnavailable)
    ));
    assert_eq!(replies.try_recv()?.as_deref(), Some("2"));
    while let Ok(advertised) = replies.try_recv() {
        assert_eq!(advertised.as_deref(), Some("2"));
    }
    assert_eq!(server.filesystem.mutation_requests(), 0);
    assert_eq!(sftp.read_regular(path, 64 * 1024).await?, original);
    let entries = sftp.list("/").await?;
    assert_eq!(entries.len(), 1, "no temporary file should exist");
    assert_eq!(entries[0].path, path);
    sftp.close().await?;
    session.close().await?;
    assert_eq!(server.filesystem.atomic_writes_started(), 0);
    assert_eq!(server.filesystem.mutation_requests(), 0);
    Ok(())
}

#[tokio::test]
async fn reviewed_file_rechecks_external_change_and_refuses_conflicting_application_writer()
-> Result<(), Box<dyn Error>> {
    let server = serve().await?;
    let session = SshSession::connect(options(&server)).await?;
    let sftp = session.sftp().await?;
    sftp.write("/reviewed.txt", b"before").await?;
    let baseline = sftp
        .read_regular_snapshot("/reviewed.txt", 64 * 1024)
        .await?;
    let gate = server
        .filesystem
        .hold_atomic_writes_after_first()
        .map_err(std::io::Error::other)?;
    let replacement = vec![b'x'; 64 * 1024];
    let writer = sftp.write_regular_reviewed(&baseline, &replacement);
    let concurrent = async {
        tokio::time::timeout(Duration::from_secs(5), async {
            while gate.entered() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await?;
        let other = session.sftp().await?;
        assert!(matches!(
            other.write("/reviewed.txt", b"application bypass").await,
            Err(SessionError::MutationBusy)
        ));
        server
            .filesystem
            .replace_external_file("/reviewed.txt", b"concurrent")?;
        other.close().await?;
        gate.release();
        Ok::<(), Box<dyn Error>>(())
    };
    let (written, concurrent) = tokio::join!(writer, concurrent);
    concurrent?;
    assert!(written.is_err());
    assert_eq!(
        sftp.read_regular("/reviewed.txt", 64 * 1024).await?,
        b"concurrent"
    );
    sftp.close().await?;
    // The temporary guard owns asynchronous cleanup, so observe it boundedly.
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let verification = session.sftp().await?;
            let entries = verification.list("/").await?;
            verification.close().await?;
            if entries.len() == 1 {
                break;
            }
            tokio::task::yield_now().await;
        }
        Ok::<(), keelshell_session::SessionError>(())
    })
    .await??;
    session.close().await?;
    Ok(())
}
