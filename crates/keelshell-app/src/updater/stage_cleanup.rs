//! A directory name alone does not confer ownership of an abandoned stage.
//! Only the blocking staging worker and the deferred cleanup task do I/O.
use super::{ManifestSnapshot, UpdateError, ensure_no_update_recovery};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};
use tokio::runtime::Handle;

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

#[derive(Debug)]
struct Directory(File);

impl Directory {
    fn create(path: &Path) -> Result<Self, UpdateError> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(false);
        #[cfg(unix)]
        builder.mode(0o700);
        builder.create(path).map_err(|_| UpdateError::Storage)?;
        // If pinning fails, leave the uncertain entry untouched.
        Self::pin(path)
    }

    fn pin(path: &Path) -> Result<Self, UpdateError> {
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        // BACKUP_SEMANTICS | OPEN_REPARSE_POINT. Allow child writes, but
        // deny deletion and rename of this directory while it is reserved.
        options
            .custom_flags(0x0200_0000 | 0x0020_0000)
            .share_mode(0x1 | 0x2);
        let directory = Self(options.open(path).map_err(|_| UpdateError::Storage)?);
        directory.check(path)?;
        Ok(directory)
    }

    fn check(&self, path: &Path) -> Result<(), UpdateError> {
        let pinned = self.0.metadata().map_err(|_| UpdateError::Storage)?;
        let named = fs::symlink_metadata(path).map_err(|_| UpdateError::Storage)?;
        if !pinned.is_dir() || !named.is_dir() {
            return Err(UpdateError::Invalid);
        }
        #[cfg(unix)]
        if (pinned.dev(), pinned.ino()) != (named.dev(), named.ino()) {
            return Err(UpdateError::Invalid);
        }
        #[cfg(windows)]
        if (pinned.file_attributes() | named.file_attributes()) & 0x400 != 0 {
            return Err(UpdateError::Invalid);
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Ownership {
    directory: Directory,
    payload: Option<Directory>,
    reviewed: Option<String>,
    archive: Option<(PathBuf, String)>,
}

impl Ownership {
    fn check(&self, root: &Path) -> Result<(), UpdateError> {
        self.directory.check(root)?;
        let payload = root.join("payload");
        if let Some(directory) = &self.payload {
            directory.check(&payload)?;
            if let Some(expected) = &self.reviewed {
                ManifestSnapshot::reviewed(&payload, expected)?;
            }
            ensure_no_update_recovery(&payload)?;
        } else if !fs::symlink_metadata(&payload)
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
        {
            // The worker never successfully acquired this payload.
            return Err(UpdateError::Storage);
        }
        if let Some((path, digest)) = &self.archive
            && (!fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
                || super::hex_file_digest(path)? != *digest)
        {
            return Err(UpdateError::Invalid);
        }
        ensure_no_update_recovery(root)
    }
}

/// A pending window review does not own the stage. If another download
/// replaces it, the new path cannot inherit the original directory lease.
#[derive(Clone)]
pub(super) struct StageProof(Weak<Ownership>);

impl StageProof {
    pub(super) fn check_directories(&self, payload: &Path) -> Result<(), UpdateError> {
        let ownership = self.0.upgrade().ok_or(UpdateError::Invalid)?;
        let root = payload.parent().ok_or(UpdateError::Invalid)?;
        ownership.directory.check(root)?;
        ensure_no_update_recovery(root)?;
        ownership
            .payload
            .as_ref()
            .ok_or(UpdateError::Invalid)?
            .check(payload)
    }
}

#[derive(Debug)]
pub(super) struct StageCleanup {
    pub(super) root: PathBuf,
    pub(super) armed: bool,
    executor: Handle,
    ownership: Option<Arc<Ownership>>,
}

impl StageCleanup {
    pub(super) fn create(root: PathBuf, executor: Handle) -> Result<Self, UpdateError> {
        if !root.is_absolute() {
            return Err(UpdateError::Storage);
        }
        let directory = Directory::create(&root)?;
        Ok(Self::new(root, directory, executor))
    }

    #[cfg(test)]
    pub(super) fn fixture(root: PathBuf, executor: Handle) -> Result<Self, UpdateError> {
        let directory = Directory::pin(&root)?;
        let mut guard = Self::new(root, directory, executor);
        let path = guard.root.join("payload");
        if path.exists() {
            let ownership = guard
                .ownership
                .as_mut()
                .and_then(Arc::get_mut)
                .ok_or(UpdateError::Invalid)?;
            ownership.payload = Some(Directory::pin(&path)?);
            ownership.reviewed = Some(ManifestSnapshot::read(&path)?.digest);
        }
        Ok(guard)
    }

    fn new(root: PathBuf, directory: Directory, executor: Handle) -> Self {
        Self {
            root,
            armed: true,
            executor,
            ownership: Some(Arc::new(Ownership {
                directory,
                payload: None,
                reviewed: None,
                archive: None,
            })),
        }
    }

    pub(super) fn bind_archive(&mut self, path: &Path, digest: &str) -> Result<(), UpdateError> {
        let ownership = self
            .ownership
            .as_mut()
            .and_then(Arc::get_mut)
            .ok_or(UpdateError::Storage)?;
        if path.parent() != Some(&self.root) || ownership.archive.is_some() {
            return Err(UpdateError::Invalid);
        }
        ownership.archive = Some((path.to_owned(), digest.to_owned()));
        Ok(())
    }

    pub(super) fn proof(&self) -> Option<StageProof> {
        self.ownership
            .as_ref()
            .map(|lease| StageProof(Arc::downgrade(lease)))
    }

    pub(super) fn create_payload(&mut self) -> Result<PathBuf, UpdateError> {
        let ownership = self
            .ownership
            .as_mut()
            .and_then(Arc::get_mut)
            .ok_or(UpdateError::Storage)?;
        ownership.directory.check(&self.root)?;
        let path = self.root.join("payload");
        ownership.payload = Some(Directory::create(&path)?);
        Ok(path)
    }

    pub(super) fn bind_manifest(&mut self, digest: &str) -> Result<(), UpdateError> {
        let ownership = self
            .ownership
            .as_mut()
            .and_then(Arc::get_mut)
            .ok_or(UpdateError::Storage)?;
        if ownership.payload.is_none() || ownership.reviewed.is_some() {
            return Err(UpdateError::Invalid);
        }
        ownership.reviewed = Some(digest.to_owned());
        Ok(())
    }

    pub(super) fn ready_to_handoff(&self, payload: &Path, digest: &str) -> Result<(), UpdateError> {
        let ownership = self.ownership.as_ref().ok_or(UpdateError::Storage)?;
        if !self.armed
            || payload != self.root.join("payload")
            || ownership.reviewed.as_deref() != Some(digest)
        {
            return Err(UpdateError::Invalid);
        }
        ownership.check(&self.root)
    }

    pub(super) fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for StageCleanup {
    fn drop(&mut self) {
        if self.armed
            && let Some(ownership) = self.ownership.take()
        {
            let root = self.root.clone();
            drop(self.executor.spawn_blocking(move || {
                if ownership.check(&root).is_err() {
                    return;
                }
                // Windows needs the no-delete leases released first. As with
                // helper launch, the enclosing temporary directory is trusted.
                #[cfg(windows)]
                drop(ownership);
                let _ = fs::remove_dir_all(root);
            }));
        }
    }
}

/// Re-establish directory ownership in the new process. These handles span
/// installation and rollback, and must be released before removing the tree.
pub(super) struct HelperStage {
    root: Directory,
    payload: Directory,
}

impl HelperStage {
    pub(super) fn acquire(payload: &Path) -> Result<Self, UpdateError> {
        let root = payload.parent().ok_or(UpdateError::Invalid)?;
        if !super::expected_staging_root(payload) {
            return Err(UpdateError::Invalid);
        }
        ensure_no_update_recovery(root)?;
        Ok(Self {
            root: Directory::pin(root)?,
            payload: Directory::pin(payload)?,
        })
    }

    pub(super) fn release(self, payload: &Path, digest: &str) -> Result<(), UpdateError> {
        let root = payload.parent().ok_or(UpdateError::Invalid)?;
        self.root.check(root)?;
        self.payload.check(payload)?;
        ensure_no_update_recovery(root)?;
        ManifestSnapshot::reviewed(payload, digest)?;
        Ok(())
    }
}
