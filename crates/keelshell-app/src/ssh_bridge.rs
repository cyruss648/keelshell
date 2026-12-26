//! Bridge an SSH shell to the native terminal without blocking GPUI.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::time::Duration;

use gpui_kit::{App, AppContext, Entity};
use keelshell_session::{
    ConnectionEnd, ConnectionState, SessionEvent, ShellEnd, SshSession, SshShell,
};
use tokio::runtime::Runtime;
use tokio::sync::watch;

use crate::terminal::{
    TerminalCommand, TerminalView, TransportGate, TransportState, spawn_transport_worker,
};

#[path = "ssh_bridge_zmodem.rs"]
mod zmodem;
use zmodem::Protocol;

/// Open one SSH terminal entity. The connection is shared with independent SFTP
/// and terminal consumers; closing this view closes only its shell channel.
pub fn open(
    session: SshSession,
    runtime: Arc<Runtime>,
    title: String,
    target: String,
    font_size: f32,
    history: usize,
    cx: &mut App,
) -> Entity<TerminalView> {
    let (output, incoming) = mpsc::sync_channel(128);
    let (outgoing, commands) = mpsc::sync_channel(128);
    let cancelled = Arc::new(AtomicBool::new(false));
    let transport_closed = Arc::new(TransportGate::default());
    let worker_stop = cancelled.clone();
    let worker_closed = transport_closed.clone();
    let protocol = Protocol::new(session.clone(), target.clone());
    let safety = protocol.safety.clone();
    let (lifecycle, state) = watch::channel(TransportState::Starting);
    let worker_lifecycle = lifecycle.clone();
    let mut startup_error = None;
    let started = spawn_transport_worker("keelshell-ssh-shell", cancelled.clone(), move || {
        runtime.block_on(run_with_protocol(
            session,
            commands,
            output,
            worker_stop,
            worker_closed,
            worker_lifecycle,
            protocol,
        ))
    });
    if let Err(error) = started {
        startup_error = Some(error.to_string());
        cancelled.store(true, Ordering::Release);
        publish_end(
            &transport_closed,
            &lifecycle,
            ShellEnd::ConnectionClosed(ConnectionEnd::Unknown),
        );
    }
    cx.new(|cx| {
        let mut view = TerminalView::from_transport(
            title, font_size, history, incoming, outgoing, cancelled, cx,
        );
        view.attach_transport_target(target);
        view.attach_transport_closed(transport_closed);
        view.attach_zmodem_safety(safety);
        view.attach_lifecycle(state);
        if let Some(error) = startup_error {
            view.attach_transport_start_error(error);
        }
        view
    })
}

#[cfg(test)]
async fn run(
    session: SshSession,
    commands: Receiver<TerminalCommand>,
    output: SyncSender<SessionEvent>,
    cancelled: Arc<AtomicBool>,
    lifecycle: watch::Sender<TransportState>,
) -> Result<(), String> {
    let protocol = Protocol::new(session.clone(), "controlled SSH fixture".into());
    let transport_closed = Arc::new(TransportGate::default());
    run_with_protocol(
        session,
        commands,
        output,
        cancelled,
        transport_closed,
        lifecycle,
        protocol,
    )
    .await
}

async fn run_with_protocol(
    session: SshSession,
    commands: Receiver<TerminalCommand>,
    output: SyncSender<SessionEvent>,
    cancelled: Arc<AtomicBool>,
    transport_closed: Arc<TransportGate>,
    lifecycle: watch::Sender<TransportState>,
    mut protocol: Protocol,
) -> Result<(), String> {
    let startup = tokio::select! {
        _ = cancellation(&cancelled) => {
            publish_end(&transport_closed, &lifecycle, ShellEnd::Cancelled);
            return Ok(());
        },
        result = session.start_shell(30, 100) => result,
    };
    let mut shell = match startup {
        Ok(shell) => shell,
        Err(error) => {
            publish_end(&transport_closed, &lifecycle, connection_end(&session));
            let message = error.to_string();
            let _ = output.try_send(SessionEvent::Error(message.clone()));
            return Err(message);
        }
    };
    lifecycle.send_replace(TransportState::Ready);
    let signals = TransportSignals {
        transport_closed: transport_closed.as_ref(),
        lifecycle: &lifecycle,
    };
    let mut result = pump(
        &mut shell,
        &session,
        &mut protocol,
        &commands,
        &output,
        &cancelled,
        &signals,
    )
    .await;
    let protocol_result = protocol.fail();
    let reason = shell.completion().unwrap_or_else(|| {
        if cancelled.load(Ordering::Acquire) {
            ShellEnd::Cancelled
        } else {
            connection_end(&session)
        }
    });
    publish_end(&transport_closed, &lifecycle, reason);
    // Channel cleanup and retained terminal output share a bounded deadline,
    // independent of cancellation. Failure recovery can append ordinary bytes
    // after pump has stopped; retain ownership until delivery or explicit error.
    let until = tokio::time::Instant::now() + Duration::from_secs(2);
    let cleanup = tokio::time::timeout_at(until, shell.close())
        .await
        .map_err(|_| "SSH_SHELL_CLEANUP_TIMEOUT".to_owned())
        .and_then(|result| result.map_err(|error| error.to_string()));
    let output_cleanup = flush_cleanup_output(&mut protocol, &output, until).await;
    protocol.transport_closed();
    for outcome in [protocol_result, cleanup, output_cleanup] {
        if let Err(error) = outcome {
            result = Err(match result {
                Ok(()) => error,
                Err(primary) => format!("{primary}; {error}"),
            });
        }
    }
    result
}

async fn flush_cleanup_output(
    protocol: &mut Protocol,
    output: &SyncSender<SessionEvent>,
    until: tokio::time::Instant,
) -> Result<(), String> {
    while let Some(event) = protocol.output.pop_front() {
        match output.try_send(event) {
            Ok(()) => {}
            Err(TrySendError::Full(event)) => {
                protocol.output.push_front(event);
                if tokio::time::Instant::now() >= until {
                    return Err("SSH_SHELL_OUTPUT_CLEANUP_TIMEOUT".into());
                }
                tokio::time::sleep_until(
                    until.min(tokio::time::Instant::now() + Duration::from_millis(4)),
                )
                .await;
            }
            Err(TrySendError::Disconnected(_)) => {
                return Err("SSH_SHELL_OUTPUT_CLEANUP_DISCONNECTED".into());
            }
        }
    }
    Ok(())
}

async fn pump(
    shell: &mut SshShell,
    session: &SshSession,
    protocol: &mut Protocol,
    commands: &Receiver<TerminalCommand>,
    output: &SyncSender<SessionEvent>,
    cancelled: &AtomicBool,
    signals: &TransportSignals<'_>,
) -> Result<(), String> {
    let mut completion_seen = false;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        if signals.transport_closed.is_closed() && !completion_seen {
            return Ok(());
        }

        if !completion_seen && let Some(reason) = shell.completion() {
            publish_end(signals.transport_closed, signals.lifecycle, reason);
            completion_seen = true;
        }
        if drain_output(shell, session, protocol, output).await? {
            return Ok(());
        }

        // A lifecycle outcome can precede its ordered terminal event. Drain
        // queued OO/tail first and never let a due timer retire that lease
        // while its unsuccessful or unknown end is already observable.
        if !completion_seen && let Some(reason) = shell.completion() {
            publish_end(signals.transport_closed, signals.lifecycle, reason);
            completion_seen = true;
        }
        if completion_seen {
            tokio::time::sleep(Duration::from_millis(4)).await;
            continue;
        }
        protocol.tick()?;

        while let Some(bytes) = protocol.pop_write() {
            match write_and_drain(
                shell,
                session,
                protocol,
                ShellWrite::Protocol(&bytes),
                output,
                cancelled,
                signals,
            )
            .await?
            {
                WriteOutcome::Written => protocol.write_completed()?,
                WriteOutcome::ShellEnded => {
                    completion_seen = true;
                    break;
                }
                WriteOutcome::Stopped => return Ok(()),
            }
        }
        if completion_seen {
            continue;
        }

        // Merge consecutive resize requests, but preserve their position before
        // the next write. No write is dequeued until this worker can own it.
        let mut resize = None;
        let mut write = None;
        for _ in 0..128 {
            if signals.transport_closed.is_closed() {
                return Ok(());
            }
            match commands.try_recv() {
                Ok(TerminalCommand::Resize(rows, cols)) => resize = Some((rows, cols)),
                Ok(TerminalCommand::Write(bytes)) => {
                    if protocol.input_blocked() {
                        protocol.reject_input()?;
                    } else {
                        write = Some(bytes);
                        break;
                    }
                }
                Ok(TerminalCommand::Zmodem(control)) => {
                    if signals.transport_closed.is_closed() {
                        return Ok(());
                    }
                    tokio::select! {
                        biased;
                        _ = cancellation(cancelled) => return Ok(()),
                        result = protocol.control(session, *control) => result?,
                    }
                    break;
                }
                Ok(TerminalCommand::ResumeInput(id)) => {
                    if signals.transport_closed.is_closed() {
                        return Ok(());
                    }
                    protocol.resume_input(id);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        if let Some((rows, cols)) = resize {
            let mut completion = shell.subscribe_completion();
            tokio::select! {
                biased;
                _ = cancellation(cancelled) => return Ok(()),
                reason = shell_end(&mut completion) => {
                    publish_end(signals.transport_closed, signals.lifecycle, reason);
                    completion_seen = true;
                    continue;
                },
                result = shell.resize(rows, cols) => result.map_err(|error| error.to_string())?,
            }
        }
        if let Some(bytes) = write {
            match write_and_drain(
                shell,
                session,
                protocol,
                ShellWrite::Ordinary(&bytes),
                output,
                cancelled,
                signals,
            )
            .await?
            {
                WriteOutcome::Written => {}
                WriteOutcome::ShellEnded => completion_seen = true,
                WriteOutcome::Stopped => return Ok(()),
            }
        }
        tokio::time::sleep(Duration::from_millis(4)).await;
    }
}

async fn drain_output(
    shell: &mut SshShell,
    session: &SshSession,
    protocol: &mut Protocol,
    output: &SyncSender<SessionEvent>,
) -> Result<bool, String> {
    // One retained event plus two bounded queues provide output backpressure.
    for _ in 0..64 {
        let event = if let Some(event) = protocol.output.pop_front() {
            event
        } else if protocol.wants_input() {
            let Some(event) = shell.try_recv() else {
                break;
            };
            protocol.feed(session, event).await?;
            continue;
        } else {
            break;
        };
        let completed = matches!(event, SessionEvent::Exited { .. });
        let failed = match &event {
            SessionEvent::Error(message) if shell.completion().is_none() => Some(message.clone()),
            _ => None,
        };
        let completed =
            completed || matches!(event, SessionEvent::Error(_)) && shell.completion().is_some();
        match output.try_send(event) {
            Ok(()) => {
                if let Some(error) = failed {
                    return Err(error);
                }
                if completed {
                    return Ok(true);
                }
            }
            Err(TrySendError::Full(event)) => {
                protocol.output.push_front(event);
                #[cfg(test)]
                if let Some(ready) = protocol.output_retained.take() {
                    let _ = ready.send(());
                }
                break;
            }
            Err(TrySendError::Disconnected(_)) => return Ok(true),
        }
    }
    Ok(false)
}

/// Preserve one write future while draining output. A failed or interrupted
/// write can have sent a prefix; it is never restarted or replayed.
#[derive(Clone, Copy)]
enum ShellWrite<'a> {
    Ordinary(&'a [u8]),
    Protocol(&'a [u8]),
}

enum WriteOutcome {
    Written,
    // Completion is independent of the bounded output queue. Keep draining
    // that queue, but never acknowledge this interrupted write as completed.
    ShellEnded,
    Stopped,
}

struct TransportSignals<'a> {
    transport_closed: &'a TransportGate,
    lifecycle: &'a watch::Sender<TransportState>,
}

async fn write_and_drain(
    shell: &mut SshShell,
    session: &SshSession,
    protocol: &mut Protocol,
    write: ShellWrite<'_>,
    output: &SyncSender<SessionEvent>,
    cancelled: &AtomicBool,
    signals: &TransportSignals<'_>,
) -> Result<WriteOutcome, String> {
    if cancelled.load(Ordering::Acquire) || signals.transport_closed.is_closed() {
        return Ok(WriteOutcome::Stopped);
    }
    let (ShellWrite::Ordinary(bytes) | ShellWrite::Protocol(bytes)) = write;
    let writer = shell.writer();
    let writing = async {
        match write {
            ShellWrite::Ordinary(_) => writer.write(bytes).await,
            ShellWrite::Protocol(_) => writer.write_confirmed(bytes).await,
        }
    };
    let mut completion = shell.subscribe_completion();
    tokio::pin!(writing);
    loop {
        tokio::select! {
            biased;
            _ = cancellation(cancelled) => return Ok(WriteOutcome::Stopped),
            reason = shell_end(&mut completion) => {
                publish_end(signals.transport_closed, signals.lifecycle, reason);
                return Ok(WriteOutcome::ShellEnded);
            },
            result = &mut writing => {
                if let Some(reason) = shell.completion() {
                    publish_end(signals.transport_closed, signals.lifecycle, reason);
                    return Ok(WriteOutcome::ShellEnded);
                }
                return result.map(|()| WriteOutcome::Written).map_err(|error| error.to_string());
            },
            _ = tokio::time::sleep(Duration::from_millis(4)) => {
                if drain_output(shell, session, protocol, output).await? {
                    return Ok(WriteOutcome::Stopped);
                }
                if matches!(write, ShellWrite::Ordinary(_)) && protocol.input_blocked() {
                    // A remote peer can begin Zmodem while SSH flow control
                    // suspends an already admitted ordinary write. Stop polling
                    // that future at the ownership boundary: its unknown prefix
                    // cannot be replayed or mixed with protocol negotiation.
                    protocol.interrupt_ordinary_write();
                    return Err("SSH_ZMODEM_INPUT_HANDOFF_INTERRUPTED".into());
                }
            }
        }
    }
}

async fn cancellation(cancelled: &AtomicBool) {
    while !cancelled.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn publish_end(
    transport_closed: &TransportGate,
    lifecycle: &watch::Sender<TransportState>,
    reason: ShellEnd,
) {
    transport_closed.close();
    lifecycle.send_replace(TransportState::Ended(reason));
}

async fn shell_end(completion: &mut watch::Receiver<Option<ShellEnd>>) -> ShellEnd {
    loop {
        if let Some(reason) = completion.borrow_and_update().clone() {
            return reason;
        }
        if completion.changed().await.is_err() {
            return ShellEnd::ConnectionClosed(ConnectionEnd::Unknown);
        }
    }
}

fn connection_end(session: &SshSession) -> ShellEnd {
    ShellEnd::ConnectionClosed(match session.connection_state() {
        ConnectionState::Closed(reason) => reason,
        ConnectionState::Closing => ConnectionEnd::LocalClosed,
        ConnectionState::Connected => ConnectionEnd::Unknown,
    })
}

#[cfg(test)]
#[path = "ssh_bridge_tests.rs"]
mod tests;
