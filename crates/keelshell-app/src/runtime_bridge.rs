//! Tokio runs network futures; only GPUI's executor wakes foreground tasks.

use std::{future::Future, sync::mpsc, time::Duration};

use gpui_kit::BackgroundExecutor;
use keelshell_ai::{
    LocalAskProgressReceiver, LocalAskStage, LocalAskTextEvent, ProviderStreamEvent,
};
use tokio::runtime::Runtime;
use tokio::sync::mpsc as tokio_mpsc;

/// Deliver one completion without registering a GPUI waker on a Tokio task.
/// Dropping the receiver stops polling; the caller owns request cancellation.
pub(crate) fn spawn<T: Send + 'static>(
    runtime: &Runtime,
    executor: BackgroundExecutor,
    operation: impl Future<Output = T> + Send + 'static,
) -> impl Future<Output = Result<T, mpsc::RecvError>> + 'static {
    let (sender, receiver) = mpsc::sync_channel(1);
    runtime.spawn(async move {
        // There is exactly one result and one slot. A closed receiver means
        // the UI cancelled its wait; never block a Tokio worker on delivery.
        let _ = sender.try_send(operation.await);
    });
    async move {
        loop {
            match receiver.try_recv() {
                Ok(result) => return Ok(result),
                Err(mpsc::TryRecvError::Disconnected) => return Err(mpsc::RecvError),
                Err(mpsc::TryRecvError::Empty) => {
                    // A foreign worker must not wake GPUI's deterministic test
                    // scheduler. Keep wakeups within its own executor instead.
                    executor.timer(Duration::from_millis(16)).await;
                }
            }
        }
    }
}

pub(crate) enum LocalAskEvent<T> {
    Stage(LocalAskStage),
    Text(LocalAskTextEvent),
    Complete(T),
}

/// Bounded foreground-owned channel for provider response deltas. The provider
/// worker awaits its `send` operation, preserving every delta under backpressure.
pub(crate) struct ProviderStreamBridge {
    executor: BackgroundExecutor,
    events: tokio_mpsc::Receiver<ProviderStreamEvent>,
}

pub(crate) fn provider_stream_channel(
    executor: BackgroundExecutor,
) -> (
    tokio_mpsc::Sender<ProviderStreamEvent>,
    ProviderStreamBridge,
) {
    let (sender, events) = tokio_mpsc::channel(32);
    (sender, ProviderStreamBridge { executor, events })
}

impl ProviderStreamBridge {
    pub(crate) async fn next(&mut self) -> Option<ProviderStreamEvent> {
        loop {
            match self.events.try_recv() {
                Ok(event) => return Some(event),
                Err(tokio_mpsc::error::TryRecvError::Disconnected) => return None,
                Err(tokio_mpsc::error::TryRecvError::Empty) => {
                    self.executor.timer(Duration::from_millis(16)).await;
                }
            }
        }
    }
}

/// Foreground polling owns both receivers. Only its GPUI timer registers a waker;
/// neither lifecycle observations nor the Tokio result can wake the UI directly.
pub(crate) struct LocalAskBridge<T> {
    executor: BackgroundExecutor,
    progress: LocalAskProgressReceiver,
    result: mpsc::Receiver<T>,
    pending: Option<Result<T, mpsc::RecvError>>,
}

pub(crate) fn spawn_local_ask<T: Send + 'static>(
    runtime: &Runtime,
    executor: BackgroundExecutor,
    progress: LocalAskProgressReceiver,
    operation: impl Future<Output = T> + Send + 'static,
) -> LocalAskBridge<T> {
    let (sender, result) = mpsc::sync_channel(1);
    runtime.spawn(async move {
        let _ = sender.try_send(operation.await);
    });
    LocalAskBridge {
        executor,
        progress,
        result,
        pending: None,
    }
}

impl<T> LocalAskBridge<T> {
    pub(crate) async fn next(&mut self) -> Result<LocalAskEvent<T>, mpsc::RecvError> {
        loop {
            // Observe producer completion *before* testing the queues. Otherwise
            // its last send can race an empty check and be skipped forever.
            if self.pending.is_none() {
                self.pending = match self.result.try_recv() {
                    Ok(result) => Some(Ok(result)),
                    Err(mpsc::TryRecvError::Disconnected) => Some(Err(mpsc::RecvError)),
                    Err(mpsc::TryRecvError::Empty) => None,
                };
            }
            if let Ok(stage) = self.progress.try_recv() {
                return Ok(LocalAskEvent::Stage(stage));
            }
            if let Ok(event) = self.progress.try_recv_text() {
                return Ok(LocalAskEvent::Text(event));
            }
            if let Some(result) = self.pending.take() {
                return result.map(LocalAskEvent::Complete);
            }
            self.executor.timer(Duration::from_millis(16)).await;
        }
    }
}
