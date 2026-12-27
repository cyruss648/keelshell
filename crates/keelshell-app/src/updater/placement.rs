//! Stage and verify the bytes that will actually be published by the updater.

use super::{MAX_FILE_BYTES, UpdateError, UpdateFile, hex_digest, validate_executable_mode};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::Path,
};

#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

#[cfg(test)]
mod copy_tests;

pub(super) fn copy_new_file(
    source: &Path,
    destination: &Path,
    file: &UpdateFile,
) -> Result<(), UpdateError> {
    let name = format!(
        ".keelshell-update-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    );
    place(source, destination, file, &name, copy_bounded)
}

fn creation_error(error: io::Error) -> UpdateError {
    if error.kind() == io::ErrorKind::AlreadyExists {
        UpdateError::Busy
    } else {
        UpdateError::Storage
    }
}

fn place(
    source: &Path,
    destination: &Path,
    file: &UpdateFile,
    name: &str,
    copy: impl FnOnce(&mut File, &mut File, u64) -> Result<(), UpdateError>,
) -> Result<(), UpdateError> {
    let parent = destination.parent().ok_or(UpdateError::Install)?;
    if !source.is_absolute() || !parent.is_absolute() || destination.file_name().is_none() {
        return Err(UpdateError::Install);
    }
    let named = fs::symlink_metadata(source).map_err(|_| UpdateError::Invalid)?;
    if !named.is_file() {
        return Err(UpdateError::Invalid);
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    // FILE_SHARE_READ and FILE_FLAG_OPEN_REPARSE_POINT. Keep the source
    // closed to writers and replacement while validating the open handle.
    options.share_mode(0x1).custom_flags(0x0020_0000);
    let mut input = options.open(source).map_err(|_| UpdateError::Storage)?;
    let opened = input.metadata().map_err(|_| UpdateError::Storage)?;
    if !opened.is_file() {
        return Err(UpdateError::Invalid);
    }
    #[cfg(windows)]
    if opened.file_attributes() & 0x400 != 0 {
        return Err(UpdateError::Invalid);
    }
    #[cfg(unix)]
    if opened.dev() != named.dev() || opened.ino() != named.ino() {
        return Err(UpdateError::Invalid);
    }
    validate_executable_mode(&opened, file.executable)?;

    // The UUID already makes the component unique. An occupied name must
    // fail the exclusive create without ever arming cleanup for that path.
    let mut temporary = tempfile::Builder::new()
        .prefix(name)
        .rand_bytes(0)
        .tempfile_in(parent)
        .map_err(creation_error)?;
    let output = temporary.as_file_mut();
    let result = (|| {
        copy(&mut input, output, opened.len())?;
        verify_written(output, opened.len(), &file.digest)?;
        let final_source = input.metadata().map_err(|_| UpdateError::Storage)?;
        if final_source.len() != opened.len() {
            return Err(UpdateError::Checksum);
        }
        validate_executable_mode(&final_source, file.executable)?;
        #[cfg(unix)]
        {
            let mode = opened.mode() & 0o777;
            if mode != (final_source.mode() & 0o777) {
                return Err(UpdateError::Invalid);
            }
            output
                .set_permissions(fs::Permissions::from_mode(mode))
                .map_err(|_| UpdateError::Storage)?;
        }
        output.sync_all().map_err(|_| UpdateError::Storage)
    })();

    #[cfg(unix)]
    if !still_owned(&temporary) {
        // Neither publish nor unlink a rebound directory entry. As for
        // launch, the enclosing installation directory must be trusted.
        let _ = temporary.keep();
        return Err(UpdateError::Install);
    }
    result?;
    // A different file may have appeared after the installer took its
    // backup. Publishing must never silently replace that file.
    temporary
        .persist_noclobber(destination)
        .map_err(|failure| creation_error(failure.error))?;
    Ok(())
}

#[cfg(unix)]
fn still_owned(temporary: &tempfile::NamedTempFile) -> bool {
    let (Ok(original), Ok(named)) = (
        temporary.as_file().metadata(),
        fs::symlink_metadata(temporary.path()),
    ) else {
        return false;
    };
    named.is_file()
        && original.nlink() == 1
        && named.nlink() == 1
        && original.dev() == named.dev()
        && original.ino() == named.ino()
}

fn copy_bounded(input: &mut File, output: &mut File, length: u64) -> Result<(), UpdateError> {
    if length > MAX_FILE_BYTES {
        return Err(UpdateError::TooLarge);
    }
    let copied = io::copy(&mut Read::by_ref(input).take(length), output)
        .map_err(|_| UpdateError::Storage)?;
    // Never write the extra byte of a source that grew after metadata().
    if copied != length || input.read(&mut [0]).map_err(|_| UpdateError::Storage)? != 0 {
        return Err(UpdateError::Checksum);
    }
    Ok(())
}

fn verify_written(output: &mut File, length: u64, expected: &str) -> Result<(), UpdateError> {
    output.flush().map_err(|_| UpdateError::Storage)?;
    output.rewind().map_err(|_| UpdateError::Storage)?;
    let mut digest = Sha256::new();
    let mut remaining = Read::by_ref(output).take(length);
    let mut buffer = [0_u8; 64 * 1024];
    while remaining.limit() > 0 {
        let read = remaining
            .read(&mut buffer)
            .map_err(|_| UpdateError::Storage)?;
        if read == 0 {
            return Err(UpdateError::Checksum);
        }
        digest.update(&buffer[..read]);
    }
    if output.metadata().map_err(|_| UpdateError::Storage)?.len() != length
        || hex_digest(&digest.finalize()) != expected
    {
        return Err(UpdateError::Checksum);
    }
    Ok(())
}
