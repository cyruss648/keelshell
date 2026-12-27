//! The parent owns the helper's pathname until launch completes. Unix can
//! unlink the pinned image after readiness, before the child receives EOF.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

/// Run on a blocking worker. The callback must synchronously spawn this
/// exact executable and wait for its readiness before reporting success.
/// After acknowledgement the child must not reopen the image by name.
pub(super) fn with_helper_image<T>(
    current_exe: &Path,
    launch: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    let helper = helper_path(&std::env::temp_dir());
    stage(current_exe, &helper, copy_image, launch)
}

fn helper_path(parent: &Path) -> PathBuf {
    parent.join(format!(
        "keelshell-update-helper-{}-{}{}",
        std::process::id(),
        uuid::Uuid::new_v4(),
        std::env::consts::EXE_SUFFIX,
    ))
}

fn copy_image(input: &mut impl Read, output: &mut impl Write) -> io::Result<u64> {
    let copied = io::copy(input, output)?;
    output.flush()?;
    Ok(copied)
}

struct OwnedImage<'a> {
    path: &'a Path,
    // Only a successful create_new arms cleanup. The live handle also pins the
    // inode on Unix and denies deletion/rename on Windows during staging.
    lease: Option<File>,
}

#[cfg(unix)]
fn same_object(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    right.is_file() && left.dev() == right.dev() && left.ino() == right.ino()
}

impl Drop for OwnedImage<'_> {
    fn drop(&mut self) {
        let Some(lease) = self.lease.take() else {
            return;
        };
        #[cfg(unix)]
        {
            let (Ok(original), Ok(named)) = (lease.metadata(), fs::symlink_metadata(self.path))
            else {
                return;
            };
            // The reader still pins the inode here. A renamed, replaced or
            // newly aliased image no longer has unambiguous ownership.
            if !same_object(&original, &named) || original.nlink() != 1 || named.nlink() != 1 {
                return;
            }
        }
        // Unix has no portable compare-and-unlink operation. As with launch
        // by name, the enclosing temporary directory must be trusted. Windows
        // reaches this path only before handoff and must first release its lock.
        #[cfg(not(unix))]
        drop(lease);
        let _ = fs::remove_file(self.path);
    }
}

fn stage<T>(
    current_exe: &Path,
    helper: &Path,
    copy: impl FnOnce(&mut File, &mut File) -> io::Result<u64>,
    launch: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    if !current_exe.is_absolute() || !helper.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let named = fs::symlink_metadata(current_exe)?;
    if !named.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut source = File::open(current_exe)?;
    let original = source.metadata()?;
    if !original.is_file() || original.len() == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    #[cfg(unix)]
    if !same_object(&original, &named) || original.mode() & 0o111 == 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    #[cfg(windows)]
    options.share_mode(0x1); // FILE_SHARE_READ only.
    let mut image = OwnedImage {
        path: helper,
        lease: Some(options.open(helper)?),
    };
    let writer = image
        .lease
        .as_mut()
        .ok_or_else(|| io::Error::other("missing helper image"))?;
    let copied = copy(&mut source, writer)?;
    if copied != original.len() || writer.metadata()?.len() != copied {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    #[cfg(unix)]
    writer.set_permissions(fs::Permissions::from_mode(0o500))?;
    writer.sync_all()?;

    // A writable descriptor can prevent exec on Linux. Hand over to a
    // read-only descriptor before dropping the writer, never reopening blind.
    let mut reader = OpenOptions::new();
    reader.read(true);
    #[cfg(windows)]
    reader.share_mode(0x1 | 0x2); // Admit the still-live writer, never DELETE.
    #[cfg(unix)]
    if !same_object(&writer.metadata()?, &fs::symlink_metadata(helper)?) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let pinned = reader.open(helper)?;
    #[cfg(unix)]
    if !same_object(&writer.metadata()?, &pinned.metadata()?) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    image.lease = Some(pinned);
    #[cfg(windows)]
    {
        // The writer has retired. Deny competing writers as well as deletion.
        image.lease = Some(reader.share_mode(0x1).open(helper)?);
    }
    let result = launch(helper)?;
    // Unix keeps the running image alive without a directory entry. Drop
    // still owns the original reader, even if the child later rejects its
    // handoff frame or times out. Do not turn a failed unlink into a retry.
    #[cfg(not(unix))]
    {
        // Windows may lock the mapped image until process exit. Never queue
        // a later name-based delete that could target a replacement file.
        image.lease = None;
    }
    drop(image);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    const CONTENTS: &[u8] = b"isolated helper fixture, not a program";

    fn fixture() -> io::Result<(tempfile::TempDir, PathBuf, PathBuf)> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("original");
        fs::write(&source, CONTENTS)?;
        #[cfg(unix)]
        fs::set_permissions(&source, fs::Permissions::from_mode(0o755))?;
        let helper = helper_path(root.path());
        Ok((root, source, helper))
    }

    fn intact(source: &Path) -> io::Result<()> {
        assert_eq!(fs::read(source)?, CONTENTS);
        #[cfg(unix)]
        assert_eq!(fs::metadata(source)?.mode() & 0o7777, 0o755);
        Ok(())
    }

    fn unexpected_launch(_: &Path) -> io::Result<()> {
        panic!("launch attempted before the image was complete")
    }

    // Inject short writes into the same copy routine used for the real image.
    struct Sink<'a> {
        inner: &'a mut File,
        limit: usize,
        fault: Option<ErrorKind>,
        interrupted: bool,
    }

    impl Write for Sink<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                return Err(ErrorKind::Interrupted.into());
            }
            if self.limit == 0 {
                return match self.fault {
                    Some(kind) => Err(kind.into()),
                    None => Ok(0),
                };
            }
            let n = self
                .inner
                .write(&bytes[..bytes.len().min(3).min(self.limit)])?;
            self.limit -= n;
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.inner.flush()
        }
    }

    #[test]
    fn interrupted_and_short_writes_finish_before_handoff() -> io::Result<()> {
        let (_root, source, helper) = fixture()?;
        let prefix = format!("keelshell-update-helper-{}-", std::process::id());
        let name = helper.file_name().and_then(|name| name.to_str());
        let id = name
            .and_then(|name| name.strip_prefix(&prefix))
            .and_then(|name| name.strip_suffix(std::env::consts::EXE_SUFFIX))
            .and_then(|id| uuid::Uuid::parse_str(id).ok());
        assert!(id.is_some_and(|id| id.get_version_num() == 4));
        let value = stage(
            &source,
            &helper,
            |input, output| {
                #[cfg(unix)]
                assert_eq!(output.metadata()?.mode() & 0o7177, 0);
                let mut sink = Sink {
                    inner: output,
                    limit: CONTENTS.len(),
                    fault: None,
                    interrupted: false,
                };
                let count = copy_image(input, &mut sink)?;
                assert!(sink.interrupted && sink.limit == 0);
                Ok(count)
            },
            |file| {
                assert_eq!(file, helper);
                assert_eq!(fs::read(file)?, CONTENTS);
                #[cfg(unix)]
                assert_eq!(fs::metadata(file)?.mode() & 0o7777, 0o500);
                Ok(17)
            },
        )?;
        assert_eq!(value, 17);
        #[cfg(unix)]
        assert_eq!(
            fs::symlink_metadata(&helper).err().map(|e| e.kind()),
            Some(ErrorKind::NotFound)
        );
        #[cfg(not(unix))]
        {
            assert_eq!(fs::read(&helper)?, CONTENTS);
            fs::remove_file(helper)?;
        }
        intact(&source)
    }

    #[cfg(unix)]
    #[test]
    fn handed_off_image_loses_only_its_name_while_a_reader_is_live() -> io::Result<()> {
        let (_root, source, helper) = fixture()?;
        // Model the running image without executing the synthetic bytes.
        let mut reader = stage(&source, &helper, copy_image, |file| {
            let reader = File::open(file)?;
            assert_eq!(reader.metadata()?.nlink(), 1);
            Ok(reader)
        })?;
        assert_eq!(
            fs::symlink_metadata(&helper).err().map(|e| e.kind()),
            Some(ErrorKind::NotFound)
        );
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        assert_eq!(bytes, CONTENTS);
        intact(&source)
    }

    #[cfg(unix)]
    #[test]
    fn successful_launch_keeps_a_rebound_regular_name_and_the_original_reader() -> io::Result<()> {
        let (root, source, helper) = fixture()?;
        let moved = root.path().join("moved");
        let reader = stage(&source, &helper, copy_image, |file| {
            let reader = File::open(file)?;
            let original = reader.metadata()?;
            fs::rename(file, &moved)?;
            // Same content and mode, another inode. Name or digest alone
            // cannot establish that this is the image we staged.
            fs::write(file, CONTENTS)?;
            fs::set_permissions(file, fs::Permissions::from_mode(0o500))?;
            assert!(!same_object(&original, &fs::symlink_metadata(file)?));
            Ok(reader)
        })?;
        assert!(same_object(
            &reader.metadata()?,
            &fs::symlink_metadata(&moved)?
        ));
        assert!(!same_object(
            &reader.metadata()?,
            &fs::symlink_metadata(&helper)?
        ));
        assert_eq!(fs::read(&helper)?, CONTENTS);
        assert_eq!(fs::read(moved)?, CONTENTS);
        intact(&source)
    }

    #[cfg(unix)]
    #[test]
    fn successful_launch_never_deletes_a_link_back_to_the_moved_image() -> io::Result<()> {
        let (root, source, helper) = fixture()?;
        let moved = root.path().join("moved");
        stage(&source, &helper, copy_image, |file| {
            fs::rename(file, &moved)?;
            std::os::unix::fs::symlink(&moved, file)
        })?;
        assert_eq!(fs::read_link(&helper)?, moved);
        assert_eq!(fs::read(moved)?, CONTENTS);
        intact(&source)
    }

    #[cfg(unix)]
    #[test]
    fn successful_launch_retains_a_copy_with_an_extra_hard_link() -> io::Result<()> {
        let (root, source, helper) = fixture()?;
        let alias = root.path().join("alias");
        stage(&source, &helper, copy_image, |file| {
            fs::hard_link(file, &alias)
        })?;
        assert_eq!(fs::symlink_metadata(&helper)?.nlink(), 2);
        assert_eq!(fs::read(&helper)?, CONTENTS);
        assert_eq!(fs::read(alias)?, CONTENTS);
        intact(&source)
    }

    #[test]
    fn partial_io_error_and_zero_write_remove_only_our_copy() -> io::Result<()> {
        for fault in [Some(ErrorKind::PermissionDenied), None] {
            let (_root, source, helper) = fixture()?;
            let result = stage(
                &source,
                &helper,
                |input, output| {
                    let mut sink = Sink {
                        inner: output,
                        limit: 7,
                        fault,
                        interrupted: false,
                    };
                    let result = copy_image(input, &mut sink);
                    assert_eq!(sink.inner.metadata()?.len(), 7);
                    result
                },
                unexpected_launch,
            );
            assert_eq!(
                result.err().map(|error| error.kind()),
                Some(fault.unwrap_or(ErrorKind::WriteZero))
            );
            assert!(!helper.try_exists()?);
            intact(&source)?;
        }
        Ok(())
    }

    #[test]
    fn incomplete_copy_cannot_launch_even_after_a_successful_write() -> io::Result<()> {
        let (_root, source, helper) = fixture()?;
        let result = stage(
            &source,
            &helper,
            |input, output| copy_image(&mut input.take(7), output),
            unexpected_launch,
        );
        assert_eq!(
            result.err().map(|err| err.kind()),
            Some(ErrorKind::UnexpectedEof)
        );
        assert!(!helper.try_exists()?);
        intact(&source)
    }

    #[test]
    fn failed_launch_keeps_source_and_reclaims_complete_copy() -> io::Result<()> {
        let (_root, source, helper) = fixture()?;
        let result: io::Result<()> = stage(&source, &helper, copy_image, |file| {
            assert_eq!(fs::read(file)?, CONTENTS);
            Err(ErrorKind::PermissionDenied.into())
        });
        assert_eq!(
            result.err().map(|err| err.kind()),
            Some(ErrorKind::PermissionDenied)
        );
        assert!(!helper.try_exists()?);
        intact(&source)
    }

    #[test]
    fn occupied_name_and_original_are_never_replaced_or_removed() -> io::Result<()> {
        let (_root, source, helper) = fixture()?;
        fs::write(&helper, b"previous occupant")?;
        for existing in [&helper, &source] {
            let result = stage(&source, existing, copy_image, unexpected_launch);
            assert_eq!(
                result.err().map(|err| err.kind()),
                Some(ErrorKind::AlreadyExists)
            );
            assert_eq!(fs::read(&helper)?, b"previous occupant");
            intact(&source)?;
        }
        Ok(())
    }

    #[test]
    fn launch_unwind_also_reclaims_the_untransferred_image() -> io::Result<()> {
        let (_root, source, helper) = fixture()?;
        let result = std::panic::catch_unwind(|| {
            stage(&source, &helper, copy_image, |_| -> io::Result<()> {
                panic!("synthetic launch interruption")
            })
        });
        assert!(result.is_err());
        assert!(!helper.try_exists()?);
        intact(&source)
    }

    #[cfg(unix)]
    #[test]
    fn occupied_link_is_neither_followed_nor_removed() -> io::Result<()> {
        let (_root, source, helper) = fixture()?;
        std::os::unix::fs::symlink(&source, &helper)?;
        let result = stage(&source, &helper, copy_image, unexpected_launch);
        assert_eq!(
            result.err().map(|err| err.kind()),
            Some(ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read_link(helper)?, source);
        intact(&source)
    }

    #[cfg(unix)]
    #[test]
    fn rebound_name_is_neither_launched_nor_unlinked() -> io::Result<()> {
        let (root, source, helper) = fixture()?;
        let moved = root.path().join("moved");
        let result = stage(
            &source,
            &helper,
            |input, output| {
                let copied = copy_image(input, output)?;
                fs::rename(&helper, &moved)?;
                fs::write(&helper, b"another owner")?;
                Ok(copied)
            },
            unexpected_launch,
        );
        assert!(result.is_err());
        assert_eq!(fs::read(helper)?, b"another owner");
        assert_eq!(fs::read(moved)?, CONTENTS);
        intact(&source)
    }

    #[cfg(windows)]
    #[test]
    fn staging_and_launch_deny_rename_and_concurrent_writes() -> io::Result<()> {
        let (root, source, helper) = fixture()?;
        let moved = root.path().join("moved");
        let check = |file: &Path| {
            assert!(fs::rename(file, &moved).is_err());
            assert!(OpenOptions::new().write(true).open(file).is_err());
        };
        let result: io::Result<()> = stage(
            &source,
            &helper,
            |input, output| {
                check(&helper);
                copy_image(input, output)
            },
            |file| {
                check(file);
                Err(ErrorKind::PermissionDenied.into())
            },
        );
        assert!(result.is_err());
        assert!(!helper.try_exists()? && !moved.try_exists()?);
        intact(&source)
    }
}
