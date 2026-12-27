//! Isolated placement tests. No executable is launched and no live installation is opened.

use super::{UpdateError, UpdateFile, copy_bounded, copy_new_file, hex_digest, place};
use sha2::{Digest, Sha256};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    fs::{self, File},
    io::{self, Seek, Write},
    path::PathBuf,
};

const TEMPORARY: &str = ".keelshell-update-fixture";
const REVIEWED: &[u8] = b"reviewed-content-v1";

struct Fixture {
    root: tempfile::TempDir,
    source: PathBuf,
    destination: PathBuf,
    file: UpdateFile,
}

impl Fixture {
    fn new() -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        let directory = std::path::absolute(root.path())?;
        let source = directory.join("payload");
        let destination = directory.join("app");
        fs::write(&source, REVIEWED)?;
        let file = UpdateFile {
            relative: PathBuf::from("app"),
            digest: hex_digest(&Sha256::digest(REVIEWED)),
            executable: false,
        };
        Ok(Self {
            root,
            source,
            destination,
            file,
        })
    }

    fn temporary(&self) -> PathBuf {
        self.root.path().join(TEMPORARY)
    }

    fn copy(&self) -> Result<(), UpdateError> {
        copy_new_file(&self.source, &self.destination, &self.file)
    }

    fn copy_with(
        &self,
        copy: impl FnOnce(&mut File, &mut File, u64) -> Result<(), UpdateError>,
    ) -> Result<(), UpdateError> {
        place(&self.source, &self.destination, &self.file, TEMPORARY, copy)
    }

    fn unpublished(&self) -> io::Result<()> {
        assert!(!self.destination.try_exists()?);
        assert!(!self.temporary().try_exists()?);
        Ok(())
    }
}

#[test]
fn only_complete_reviewed_bytes_are_published() -> io::Result<()> {
    let mut fixture = Fixture::new()?;
    let body = vec![0x5a; 2 * 64 * 1024 + 5];
    fs::write(&fixture.source, &body)?;
    fixture.file.digest = hex_digest(&Sha256::digest(&body));
    assert_eq!(fixture.copy(), Ok(()));
    assert_eq!(fs::read(&fixture.destination)?, body);
    assert_eq!(fs::read(&fixture.source)?, body);
    assert_eq!(fs::read_dir(fixture.root.path())?.count(), 2);
    Ok(())
}

#[test]
fn replacement_after_review_fails_checksum_and_leaves_no_copy() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let original = fixture.root.path().join("reviewed");
    fs::rename(&fixture.source, &original)?;
    fs::write(&fixture.source, b"reviewed-content-v2")?;
    assert_eq!(fixture.copy(), Err(UpdateError::Checksum));
    fixture.unpublished()?;
    assert_eq!(fs::read(&original)?, REVIEWED);
    assert_eq!(fs::read(&fixture.source)?, b"reviewed-content-v2");
    assert_eq!(fs::read_dir(fixture.root.path())?.count(), 2);
    Ok(())
}

#[test]
fn output_corruption_is_rejected_even_when_the_source_is_unchanged() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let result = fixture.copy_with(|input, output, length| {
        copy_bounded(input, output, length)?;
        output.rewind().map_err(|_| UpdateError::Storage)?;
        output.write_all(b"x").map_err(|_| UpdateError::Storage)
    });
    assert_eq!(result, Err(UpdateError::Checksum));
    fixture.unpublished()?;
    assert_eq!(fs::read(&fixture.source)?, REVIEWED);
    Ok(())
}

#[test]
fn copy_never_writes_beyond_the_opened_length_or_accepts_a_short_read() -> io::Result<()> {
    let fixture = Fixture::new()?;
    for length in [3, REVIEWED.len() as u64 + 1] {
        let mut input = File::open(&fixture.source)?;
        let mut output = tempfile::tempfile_in(fixture.root.path())?;
        assert_eq!(
            copy_bounded(&mut input, &mut output, length),
            Err(UpdateError::Checksum)
        );
        assert_eq!(output.metadata()?.len(), length.min(REVIEWED.len() as u64));
    }
    Ok(())
}

#[test]
fn an_oversized_length_is_rejected_before_any_byte_is_written() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let mut input = File::open(&fixture.source)?;
    let mut output = tempfile::tempfile_in(fixture.root.path())?;
    assert_eq!(
        copy_bounded(&mut input, &mut output, super::MAX_FILE_BYTES + 1),
        Err(UpdateError::TooLarge)
    );
    assert_eq!(output.metadata()?.len(), 0);
    assert_eq!(input.stream_position()?, 0);
    Ok(())
}

#[test]
fn an_occupied_temporary_name_never_arms_cleanup() -> io::Result<()> {
    let fixture = Fixture::new()?;
    fs::write(fixture.temporary(), b"unrelated temporary")?;
    let result = fixture.copy_with(|_, _, _| panic!("occupied temporary name was reused"));
    assert_eq!(result, Err(UpdateError::Busy));
    assert!(!fixture.destination.try_exists()?);
    assert_eq!(fs::read(fixture.temporary())?, b"unrelated temporary");
    assert_eq!(fs::read(&fixture.source)?, REVIEWED);
    assert_eq!(fs::read_dir(fixture.root.path())?.count(), 2);
    Ok(())
}

#[test]
fn a_partial_write_failure_cleans_only_the_created_temporary() -> io::Result<()> {
    let fixture = Fixture::new()?;
    fs::write(&fixture.destination, b"existing destination")?;
    let result = fixture.copy_with(|_, output, _| {
        output
            .write_all(b"prefix")
            .map_err(|_| UpdateError::Storage)?;
        Err(UpdateError::Storage)
    });
    assert_eq!(result, Err(UpdateError::Storage));
    assert!(!fixture.temporary().try_exists()?);
    assert_eq!(fs::read(&fixture.destination)?, b"existing destination");
    assert_eq!(fs::read(&fixture.source)?, REVIEWED);
    Ok(())
}

#[test]
fn existing_or_concurrently_created_destination_is_never_overwritten() -> io::Result<()> {
    for before in [true, false] {
        let fixture = Fixture::new()?;
        if before {
            fs::write(&fixture.destination, b"other owner")?;
        }
        let result = fixture.copy_with(|input, output, length| {
            copy_bounded(input, output, length)?;
            if !before {
                fs::write(&fixture.destination, b"other owner")
                    .map_err(|_| UpdateError::Storage)?;
            }
            Ok(())
        });
        assert_eq!(result, Err(UpdateError::Busy));
        assert_eq!(fs::read(&fixture.destination)?, b"other owner");
        assert!(!fixture.temporary().try_exists()?);
        assert_eq!(fs::read_dir(fixture.root.path())?.count(), 2);
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn executable_requires_owner_access_before_and_after_copy() -> io::Result<()> {
    let mut fixture = Fixture::new()?;
    fixture.file.executable = true;
    for mode in [0o600, 0o611] {
        fs::set_permissions(&fixture.source, fs::Permissions::from_mode(mode))?;
        assert_eq!(fixture.copy(), Err(UpdateError::Invalid));
        fixture.unpublished()?;
    }
    fs::set_permissions(&fixture.source, fs::Permissions::from_mode(0o751))?;
    let result = fixture.copy_with(|input, output, length| {
        copy_bounded(input, output, length)?;
        input
            .set_permissions(fs::Permissions::from_mode(0o611))
            .map_err(|_| UpdateError::Storage)
    });
    assert_eq!(result, Err(UpdateError::Invalid));
    fixture.unpublished()?;
    fs::set_permissions(&fixture.source, fs::Permissions::from_mode(0o751))?;
    assert_eq!(fixture.copy(), Ok(()));
    assert_eq!(
        fs::metadata(&fixture.destination)?.permissions().mode() & 0o7777,
        0o751
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_rebound_temporary_name_is_neither_published_nor_removed() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let moved = fixture.root.path().join("moved");
    let result = fixture.copy_with(|input, output, length| {
        copy_bounded(input, output, length)?;
        fs::rename(fixture.temporary(), &moved).map_err(|_| UpdateError::Storage)?;
        fs::write(fixture.temporary(), b"other owner").map_err(|_| UpdateError::Storage)
    });
    assert_eq!(result, Err(UpdateError::Install));
    assert!(!fixture.destination.try_exists()?);
    assert_eq!(fs::read(&moved)?, REVIEWED);
    assert_eq!(fs::read(fixture.temporary())?, b"other owner");
    Ok(())
}

#[cfg(unix)]
#[test]
fn source_and_destination_symlinks_are_not_followed_or_replaced() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let original = fixture.root.path().join("original");
    fs::rename(&fixture.source, &original)?;
    std::os::unix::fs::symlink(&original, &fixture.source)?;
    assert_eq!(fixture.copy(), Err(UpdateError::Invalid));
    fixture.unpublished()?;
    assert_eq!(fs::read_link(&fixture.source)?, original);
    fs::remove_file(&fixture.source)?;
    fs::rename(&original, &fixture.source)?;
    std::os::unix::fs::symlink(&fixture.source, &fixture.destination)?;
    assert_eq!(fixture.copy(), Err(UpdateError::Busy));
    assert_eq!(fs::read_link(&fixture.destination)?, fixture.source);
    assert_eq!(fs::read(&fixture.source)?, REVIEWED);
    assert_eq!(fs::read_dir(fixture.root.path())?.count(), 2);
    Ok(())
}
