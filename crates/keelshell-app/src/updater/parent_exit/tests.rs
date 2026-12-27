//! Only libtest copies of this test run. The helper path is a protocol identity.
use super::{
    OWNER, authorize, identity, launch, launch_with_timeout, read_ready, read_until_exit,
    retire_unapproved, wait,
};
use std::{
    env,
    fs::File,
    io::{self, Write},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const ROLE: &str = "KEELSHELL_TEST_PARENT_EXIT_ROLE";
const HELPER: &str = "KEELSHELL_TEST_PARENT_EXIT_HELPER";
const LIMIT: Duration = Duration::from_secs(15);

#[test]
fn only_an_exact_frame_followed_by_eof_releases_the_waiter() -> io::Result<()> {
    let expected = "test-helper";
    for invalid in [
        "",
        "test-",
        "test-heLper",
        "test-helper\n",
        "test-helper-extra",
    ] {
        assert!(!read_until_exit(
            invalid.as_bytes(),
            io::sink(),
            expected,
            LIMIT
        ));
    }
    assert!(read_until_exit(
        expected.as_bytes(),
        io::sink(),
        expected,
        LIMIT
    ));
    let (input, mut owner) = io::pipe()?;
    owner.write_all(expected.as_bytes())?;
    assert!(!read_until_exit(
        input,
        io::sink(),
        expected,
        Duration::from_millis(100)
    ));
    drop(owner);
    Ok(())
}

#[test]
fn readiness_is_a_fixed_length_response_without_a_prefix() -> io::Result<()> {
    let expected = "test-helper";
    read_ready(expected.as_bytes(), expected, LIMIT)?;
    for input in ["", "test-he", "another-name", " test-helper", "test-heLper"] {
        let kind = if input.len() < expected.len() {
            io::ErrorKind::UnexpectedEof
        } else {
            io::ErrorKind::InvalidData
        };
        assert_eq!(
            read_ready(input.as_bytes(), expected, LIMIT)
                .err()
                .map(|e| e.kind()),
            Some(kind)
        );
    }
    let (input, held) = io::pipe()?;
    let result = read_ready(input, expected, Duration::from_millis(75));
    drop(held);
    assert_eq!(
        result.err().map(|e| e.kind()),
        Some(io::ErrorKind::TimedOut)
    );
    Ok(())
}

#[test]
fn cannot_proceed_when_announcing_readiness_fails() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }
    assert!(!read_until_exit(&b"helper"[..], Broken, "helper", LIMIT));
}

#[test]
fn an_exited_child_cannot_be_authorized_even_with_a_matching_reply() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let mut child = actor("exit", directory.path())?
        .stdin(Stdio::piped())
        .spawn()?;
    if let Err(error) = until(Instant::now() + LIMIT, || Ok(child.try_wait()?.is_some())) {
        retire_unapproved(&mut child)?;
        return Err(error);
    }
    assert_eq!(
        authorize(&mut child, "helper").err().map(|e| e.kind()),
        Some(io::ErrorKind::BrokenPipe)
    );
    Ok(())
}

#[test]
fn missing_wrong_and_timed_out_children_do_not_acquire_the_writer() -> io::Result<()> {
    let directory = tempfile::tempdir()?;
    let root = std::path::absolute(directory.path())?;
    let helper = helper_path(&root);
    for (role, timeout, expected) in [
        ("exit", LIMIT, io::ErrorKind::UnexpectedEof),
        ("wrong", LIMIT, io::ErrorKind::InvalidData),
        ("silent", Duration::from_millis(75), io::ErrorKind::TimedOut),
    ] {
        let mut command = actor(role, &root)?;
        let result = launch_with_timeout(&mut command, &helper, timeout);
        assert_eq!(result.err().map(|e| e.kind()), Some(expected), "{role}");
        assert!(OWNER.try_lock().is_ok_and(|slot| slot.is_none()));
    }
    directory.close()
}

#[test]
fn a_missing_or_foreign_owner_never_authorizes_launch() -> io::Result<()> {
    let root = env::current_dir()?;
    let id = uuid::Uuid::new_v4();
    let suffix = env::consts::EXE_SUFFIX;
    for invalid in [
        "keelshell-app".to_owned(),
        format!("keelshell-update-helper-0-{id}{suffix}"),
        format!("keelshell-update-helper-1-bad{suffix}"),
    ] {
        assert!(identity(&root.join(invalid)).is_none());
    }
    let foreign = std::process::id().saturating_sub(1);
    let helper = root.join(format!("keelshell-update-helper-{foreign}-{id}{suffix}"));
    let mut command = Command::new(root.join("nonexistent-installer-test-image"));
    assert_eq!(
        launch(&mut command, &helper).err().map(|e| e.kind()),
        Some(io::ErrorKind::InvalidInput)
    );
    Ok(())
}

fn actor(role: &str, root: &Path) -> io::Result<Command> {
    // libtest omits the crate name from the fully qualified test name.
    let (_, name) = concat!(module_path!(), "::waits_for_real_parent_exit")
        .split_once("::")
        .ok_or_else(|| io::Error::other("missing test module"))?;
    let mut command = Command::new(env::current_exe()?);
    command
        .args(["--exact", name, "--test-threads=1"])
        .current_dir(root)
        .env_clear()
        .env(ROLE, role)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for key in [
        "HOME",
        "USERPROFILE",
        "CFFIXED_USER_HOME",
        "TMPDIR",
        "TEMP",
        "TMP",
    ] {
        command.env(key, root);
    }
    #[cfg(windows)]
    if let Some(system_root) = env::var_os("SystemRoot") {
        command.env("SystemRoot", system_root);
    }
    Ok(command)
}

fn until(end: Instant, mut done: impl FnMut() -> io::Result<bool>) -> io::Result<()> {
    while !done()? {
        if Instant::now() >= end {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "parent exit gate"));
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn helper_path(root: &Path) -> std::path::PathBuf {
    root.join(format!(
        "keelshell-update-helper-{}-{}{}",
        std::process::id(),
        uuid::Uuid::new_v4(),
        env::consts::EXE_SUFFIX,
    ))
}

fn owner() -> io::Result<()> {
    let root = env::current_dir()?;
    let helper = helper_path(&root);
    let mut child = actor("waiter", &root)?;
    child.env(HELPER, &helper);
    launch(&mut child, &helper)?;
    drop(child);
    File::create_new("launched")?;
    until(Instant::now() + LIMIT, || Path::new("release").try_exists())
}

fn waiter() -> io::Result<()> {
    let helper = env::var_os(HELPER).ok_or_else(|| io::Error::other("missing helper identity"))?;
    // launch owns the child handle. Bound this isolated process independently
    // even if a regression makes wait ignore its own deadline.
    let failed = env::current_dir()?.join("failed");
    drop(thread::Builder::new().spawn(move || {
        thread::sleep(LIMIT + Duration::from_secs(5));
        let _ = File::create_new(failed);
        std::process::exit(2);
    })?);
    File::create_new("entered")?;
    if !wait(Path::new(&helper), LIMIT) || !Path::new("release").try_exists()? {
        File::create_new("failed")?;
        return Err(io::Error::other("missing or premature parent EOF"));
    }
    // This process is independent after the owner exits. Release its cwd
    // before publishing success so Windows can remove the isolated directory.
    let root = env::current_dir()?;
    env::set_current_dir(root.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    File::create_new(root.join("passed"))?;
    Ok(())
}

fn observe(parent: &mut Child, root: &Path, end: Instant) -> io::Result<()> {
    let mut held = None;
    until(end, || {
        if parent.try_wait()?.is_some()
            || root.join("failed").try_exists()?
            || root.join("passed").try_exists()?
        {
            return Err(io::Error::other("gate completed while parent was held"));
        }
        if !root.join("launched").try_exists()? || !root.join("entered").try_exists()? {
            return Ok(false);
        }
        Ok(held.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(300))
    })?;
    File::create_new(root.join("release"))?;
    until(end, || match parent.try_wait()? {
        Some(status) if status.success() => Ok(true),
        Some(status) => Err(io::Error::other(format!("owner exited with {status}"))),
        None => Ok(false),
    })?;
    until(end, || {
        if root.join("failed").try_exists()? {
            return Err(io::Error::other("waiter rejected the parent exit"));
        }
        root.join("passed").try_exists()
    })
}

#[test]
fn waits_for_real_parent_exit() -> io::Result<()> {
    if let Some(role) = env::var_os(ROLE) {
        return match role.to_str() {
            Some("owner") => owner(),
            Some("waiter") => waiter(),
            Some("exit") => Ok(()),
            Some("silent") => {
                thread::sleep(Duration::from_secs(5));
                Ok(())
            }
            Some("wrong") => {
                let mut output = io::stderr();
                output.write_all(&[b'?'; 96])?;
                output.flush()
            }
            _ => Err(io::Error::other("unknown test role")),
        };
    }
    let directory = tempfile::tempdir()?;
    let root = std::path::absolute(directory.path())?;
    let end = Instant::now() + Duration::from_secs(30);
    let mut parent = actor("owner", &root)?.spawn()?;
    // Keep two seconds of the outer deadline for bounded failure cleanup.
    let result = observe(&mut parent, &root, end - Duration::from_secs(2));
    if result.is_err() {
        if !matches!(parent.try_wait(), Ok(Some(_))) {
            let _ = parent.kill();
            let _ = until(end, || Ok(parent.try_wait()?.is_some()));
        }
        if root.join("entered").exists() {
            let _ = until(end, || {
                Ok(root.join("passed").try_exists()? || root.join("failed").try_exists()?)
            });
        }
    }
    result
}
