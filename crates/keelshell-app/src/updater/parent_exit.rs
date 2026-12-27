//! Hand off one update only after the helper reaches the waiting code. An
//! exec return alone is too early to unlink the image on a loading system.

use std::{
    env,
    io::{self, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

// Static storage is deliberate. A task, window or Child can be dropped well
// before process exit. The writer is never cloned, inherited or taken back.
static OWNER: Mutex<Option<ChildStdin>> = Mutex::new(None);
const STARTUP: Duration = Duration::from_secs(10);
const REAP: Duration = Duration::from_secs(2);

fn identity(helper: &Path) -> Option<(u32, &str)> {
    let name = helper.file_name()?.to_str()?;
    let (pid, id) = name
        .strip_suffix(env::consts::EXE_SUFFIX)?
        .strip_prefix("keelshell-update-helper-")?
        .split_once('-')?;
    let pid = pid.parse::<u32>().ok()?;
    let parsed = uuid::Uuid::try_parse(id).ok()?;
    (helper.is_absolute() && pid != 0 && parsed.get_version_num() == 4 && parsed.to_string() == id)
        .then_some((pid, name))
}

pub(super) fn launch(command: &mut Command, helper: &Path) -> io::Result<()> {
    launch_with_timeout(command, helper, STARTUP)
}

fn launch_with_timeout(command: &mut Command, helper: &Path, timeout: Duration) -> io::Result<()> {
    let (_, name) = identity(helper)
        .filter(|(pid, _)| *pid == std::process::id())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut owner = OWNER
        .try_lock()
        .map_err(|_| io::Error::other("installation handoff unavailable"))?;
    if owner.is_some() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }

    command.stdin(Stdio::piped());
    #[cfg(not(test))]
    command.stdout(Stdio::piped());
    // libtest writes progress on stdout. Its role-playing unit-test children
    // use a separate stream so the production parser never skips a prefix.
    #[cfg(test)]
    command.stderr(Stdio::piped());
    let mut child = command.spawn()?;
    #[cfg(not(test))]
    let ready = child.stdout.take();
    #[cfg(test)]
    let ready = child.stderr.take();
    let result = ready
        .ok_or_else(|| io::Error::other("missing helper readiness pipe"))
        .and_then(|pipe| read_ready(pipe, name, timeout))
        .and_then(|()| authorize(&mut child, name));
    match result {
        Ok(writer) => {
            // No fallible operation after the child receives the full frame.
            *owner = Some(writer);
            Ok(())
        }
        Err(error) => {
            retire_unapproved(&mut child)?;
            Err(error)
        }
    }
}

fn read_ready(
    mut input: impl Read + Send + 'static,
    expected: &str,
    timeout: Duration,
) -> io::Result<()> {
    let expected = expected.to_owned();
    // A fixed-size reply avoids waiting for EOF from the still-running helper.
    bounded_io(timeout, move || {
        let mut reply = vec![0; expected.len()];
        input.read_exact(&mut reply)?;
        if reply != expected.as_bytes() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    })
}

fn authorize(child: &mut Child, name: &str) -> io::Result<ChildStdin> {
    if child.try_wait()?.is_some() {
        return Err(io::ErrorKind::BrokenPipe.into());
    }
    let mut writer = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    writer.write_all(name.as_bytes())?;
    Ok(writer)
}

fn retire_unapproved(child: &mut Child) -> io::Result<()> {
    // EOF without a complete authorization frame cannot release the helper.
    drop(child.stdin.take());
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
        let end = Instant::now() + REAP;
        while child.try_wait()?.is_none() {
            if Instant::now() >= end {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    Ok(())
}

/// Send the copy's exact name before reading authorization. Only an exact
/// response followed by parent EOF permits installation or relaunch.
pub(super) fn wait(helper: &Path, timeout: Duration) -> bool {
    let Some((_, expected)) = identity(helper) else {
        return false;
    };
    #[cfg(not(test))]
    let ready = io::stdout();
    #[cfg(test)]
    let ready = io::stderr();
    read_until_exit(io::stdin(), ready, expected, timeout)
}

fn read_until_exit(
    input: impl Read + Send + 'static,
    mut ready: impl Write + Send + 'static,
    expected: &str,
    timeout: Duration,
) -> bool {
    let expected = expected.to_owned();
    bounded_io(timeout, move || {
        ready.write_all(expected.as_bytes())?;
        ready.flush()?;
        drop(ready);
        let mut received = Vec::with_capacity(expected.len() + 1);
        input
            .take((expected.len() + 1) as u64)
            .read_to_end(&mut received)?;
        Ok(received == expected.as_bytes())
    })
    .unwrap_or(false)
}

// A startup timeout retires the unapproved process, releasing its pipe.
// A parent-exit timeout terminates the helper without joining a blocked read.
fn bounded_io<T: Send + 'static>(
    timeout: Duration,
    operation: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    drop(thread::Builder::new().spawn(move || {
        let _ = tx.send(operation());
    })?);
    match rx.recv_timeout(timeout) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(io::ErrorKind::TimedOut.into()),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
    }
}
