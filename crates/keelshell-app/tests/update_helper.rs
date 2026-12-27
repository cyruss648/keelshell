//! Exercise the copied application entry point with only inert files. An
//! existing backup makes recovery observable and rules out install/relaunch.
#![cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    any(
        target_os = "macos",
        all(target_os = "linux", target_env = "gnu"),
        all(target_os = "windows", target_env = "msvc")
    )
))]

use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[cfg(target_os = "macos")]
const LAYOUT: (&str, &str) = ("apple-darwin", "KeelShell.app/Contents/MacOS/keelshell-app");
#[cfg(target_os = "linux")]
const LAYOUT: (&str, &str) = ("unknown-linux-gnu", "usr/bin/keelshell-app");
#[cfg(windows)]
const LAYOUT: (&str, &str) = ("pc-windows-msvc", "keelshell-app.exe");

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Case {
    Approved,
    WrongName,
    Empty,
    ExtraByte,
    MissingDigest,
    SamePathReplacement,
    ReviewedReplacement,
    LateRecovery,
    ExtraArgument,
}

struct Helper(Child);

impl Helper {
    fn poll_for(&mut self, period: Duration) -> io::Result<Option<ExitStatus>> {
        let deadline = Instant::now() + period;
        loop {
            let status = self.0.try_wait()?;
            if status.is_some() || Instant::now() >= deadline {
                return Ok(status);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.poll_for(Duration::from_secs(5));
        }
    }
}

#[cfg(windows)]
fn verify_subsystem(image: &Path) -> io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(image)?;
    let mut dos = [0; 64];
    file.read_exact(&mut dos)?;
    assert_eq!(&dos[..2], b"MZ");
    let offset = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]);
    file.seek(SeekFrom::Start(u64::from(offset)))?;
    let mut pe = [0; 94];
    file.read_exact(&mut pe)?;
    assert_eq!(&pe[..4], b"PE\0\0");
    assert_eq!(u16::from_le_bytes([pe[24], pe[25]]), 0x20b, "PE32+");
    // Subsystem is 68 bytes into the optional header, following signature
    // and COFF header. Test the actual copied image in both Cargo profiles.
    let subsystem = u16::from_le_bytes([pe[92], pe[93]]);
    assert_eq!(subsystem, if cfg!(debug_assertions) { 3 } else { 2 });
    Ok(())
}

fn isolated_command(image: &Path, root: &Path, home: &Path) -> Command {
    let mut command = Command::new(image);
    command
        .arg("--keelshell-apply-update")
        .env_clear()
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for key in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "CFFIXED_USER_HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_RUNTIME_DIR",
        "XDG_STATE_HOME",
        "KEELSHELL_DATA_DIR",
    ] {
        command.env(key, home);
    }
    for key in ["TMPDIR", "TMP", "TEMP"] {
        command.env(key, root);
    }
    #[cfg(windows)]
    if let Some(system_root) = env::var_os("SystemRoot") {
        command.env("SystemRoot", system_root);
    }
    command
}

// Include unexpected entries in the profile, staging and target. Never follow
// links or read the helper image as fixture data.
type Inventory = BTreeMap<PathBuf, Option<Vec<u8>>>;

fn inventory(root: &Path, image: &Path) -> io::Result<Inventory> {
    let mut files = BTreeMap::new();
    let mut directories = vec![root.to_owned()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            if path == image {
                continue;
            }
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.is_dir() {
                directories.push(path.clone());
                files.insert(path, None);
            } else {
                assert!(metadata.is_file() && metadata.len() < 16 * 1024);
                #[cfg(unix)]
                assert_eq!(metadata.permissions().mode() & 0o111, 0);
                let bytes = fs::read(&path)?;
                files.insert(path, Some(bytes));
            }
        }
    }
    Ok(files)
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn run_case(case: Case) -> io::Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    assert!(root.is_absolute());
    #[cfg(unix)]
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    let home = root.join("empty home");
    fs::create_dir(&home)?;
    let target = format!("{}-{}", env::consts::ARCH, LAYOUT.0);
    let install = root.join("synthetic target");
    let executable = install.join(LAYOUT.1);
    let payload = root
        .join(format!("keelshell-update-{}", Uuid::new_v4()))
        .join("payload");
    for (directory, data) in [
        (install.clone(), b"\0old".as_slice()),
        (payload.clone(), b"\0new".as_slice()),
        (payload.join(".backup"), b"\0saved".as_slice()),
    ] {
        let path = directory.join(LAYOUT.1);
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        fs::write(path, data)?;
    }
    // These snapshots stop at the recovery guard before package parsing.
    let manifest = payload.join("package-manifest.json");
    fs::write(&manifest, br#"{"version":"98.0.0"}"#)?;
    let reviewed = digest(&fs::read(&manifest)?);
    let marker = payload.join("recovery-required.txt");
    let name = format!(
        "keelshell-update-helper-{}-{}{}",
        std::process::id(),
        Uuid::new_v4(),
        env::consts::EXE_SUFFIX,
    );
    let image = root.join(&name);
    fs::copy(env!("CARGO_BIN_EXE_keelshell-app"), &image)?;
    #[cfg(unix)]
    fs::set_permissions(&image, fs::Permissions::from_mode(0o500))?;
    #[cfg(windows)]
    verify_subsystem(&image)?;
    let mut command = isolated_command(&image, root, &home);
    command
        .arg(&payload)
        .arg(&install)
        .arg(&executable)
        .arg(target);
    if case == Case::ReviewedReplacement {
        fs::write(&manifest, br#"{"version":"99.0.0"}"#)?;
        command.arg(digest(&fs::read(&manifest)?));
    } else if case != Case::MissingDigest {
        command.arg(reviewed);
    }
    if case == Case::ExtraArgument {
        command.arg("unexpected");
    }
    let mut frame = name.as_bytes().to_vec();
    match case {
        Case::Empty => frame.clear(),
        Case::WrongName => frame[0] = b'K',
        Case::ExtraByte => frame.push(b'\n'),
        _ => {}
    }
    let mut expected = inventory(root, &image)?;
    let mut child = Helper(command.stdin(Stdio::piped()).spawn()?);
    let mut writer = child.0.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    if !matches!(case, Case::MissingDigest | Case::ExtraArgument) {
        let mut output = child.0.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut response = vec![0; name.len()];
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        drop(thread::Builder::new().spawn(move || {
            let reply = output.read_exact(&mut response).map(|()| response);
            let _ = tx.send(reply);
        })?);
        let reply = rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "missing helper readiness"))??;
        assert_eq!(reply, name.as_bytes(), "{case:?}");
        writer.write_all(&frame)?;
        // Only the running binary can acknowledge readiness. Removing a
        // macOS image directly after spawn may terminate it during loading.
        #[cfg(unix)]
        fs::remove_file(&image)?;
    }
    let accepted = matches!(case, Case::Approved | Case::ReviewedReplacement);
    if accepted || matches!(case, Case::SamePathReplacement | Case::LateRecovery) {
        assert_eq!(
            child.poll_for(Duration::from_millis(400))?,
            None,
            "{case:?}"
        );
        assert_eq!(inventory(root, &image)?, expected, "writes before EOF");
    }
    if case == Case::SamePathReplacement {
        let replacement = br#"{"version":"99.0.0"}"#;
        fs::write(&manifest, replacement)?;
        expected.insert(manifest, Some(replacement.to_vec()));
    }
    if case == Case::LateRecovery {
        let root_marker = payload
            .parent()
            .ok_or(io::ErrorKind::InvalidInput)?
            .join("recovery-required.txt");
        fs::write(&root_marker, b"preserve recovery")?;
        expected.insert(root_marker, Some(b"preserve recovery".to_vec()));
    }
    drop(writer);
    let status = child
        .poll_for(Duration::from_secs(15))?
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, format!("helper {case:?}")))?;
    assert!(status.success(), "{case:?}: {status}");
    drop(child);
    let mut actual = inventory(root, &image)?;
    if accepted {
        let message = actual
            .remove(&marker)
            .flatten()
            .ok_or_else(|| io::Error::other("missing recovery notice"))?;
        assert!(String::from_utf8_lossy(&message).contains("Update rollback did not complete"));
    }
    assert_eq!(actual, expected, "{case:?}");
    scratch.close()
}

fn handoff_matrix() -> io::Result<()> {
    for case in [
        Case::Approved,
        Case::WrongName,
        Case::Empty,
        Case::ExtraByte,
        Case::MissingDigest,
        Case::SamePathReplacement,
        Case::ReviewedReplacement,
        Case::LateRecovery,
        Case::ExtraArgument,
    ] {
        run_case(case)?;
    }
    Ok(())
}

#[cfg(any(not(windows), debug_assertions))]
#[test]
fn copied_helper_requires_reviewed_manifest_and_owner_eof() -> io::Result<()> {
    handoff_matrix()
}

#[cfg(all(windows, not(debug_assertions)))]
#[test]
fn copied_windows_gui_helper_requires_reviewed_manifest_and_owner_eof() -> io::Result<()> {
    handoff_matrix()
}
