//! Track background AI operations and their local workers across panel lifetimes.

use std::sync::{
    Arc,
    atomic::{AtomicU64, AtomicUsize, Ordering},
};

/// Per-owner activity shared between AI requests, settings and action handlers.
/// Each reservation counts once, including after its foreground observer exits.
/// The counter never carries prompts, replies or execution permissions.
#[derive(Clone, Default)]
pub struct AiTaskTracker(Arc<Activity>);

#[derive(Default)]
struct Activity {
    pending: AtomicUsize,
    revision: AtomicU64,
}

// Owned by the Tokio operation, never by the foreground observer. Dropping
// this guard ends the wait for work, without asserting that cleanup succeeded.
struct AiTaskGuard(Arc<Activity>);

tokio::task_local! {
    // Only explicitly submitted local work inherits this lifetime. Other
    // requests on the same executor thread cannot observe this reservation.
    static OWNER: Arc<AiTaskGuard>;
}

impl Drop for AiTaskGuard {
    fn drop(&mut self) {
        self.0.pending.fetch_sub(1, Ordering::Release);
    }
}

// An unpolled async block can drop captured variables in capture order.
// Keep the operation first even if the executor drops the entire reservation
// before polling it. Once polled, the awaited future drops before the guard.
struct Reservation<F> {
    operation: F,
    guard: Arc<AiTaskGuard>,
}

impl<F: Future> Reservation<F> {
    async fn run(self) -> F::Output {
        OWNER.scope(self.guard.clone(), self.operation).await
    }
}

// Save the originating runtime and reservation while the request is being
// polled. Drop can run outside its task-local scope, even on a different thread.
pub(crate) struct CleanupScope {
    handle: tokio::runtime::Handle,
    owner: Option<Arc<AiTaskGuard>>,
}

impl CleanupScope {
    pub(crate) fn capture() -> Option<Self> {
        Some(Self {
            handle: tokio::runtime::Handle::try_current().ok()?,
            owner: OWNER.try_with(Arc::clone).ok(),
        })
    }

    pub(crate) fn spawn(self, operation: impl Future<Output = ()> + Send + 'static) {
        // Continue the same reservation, including any blocking close worker.
        // Do not create a second user request or advance the review sequence.
        if let Some(guard) = self.owner {
            drop(self.handle.spawn(Reservation { operation, guard }.run()));
        } else {
            drop(self.handle.spawn(operation));
        }
    }
}

// Keep a detached worker's input and its unclaimed result covered. Rust drops
// struct fields in declaration order, so even a result containing open files
// is destroyed before the last reservation can become idle.
struct Worker<T> {
    value: T,
    owner: Option<Arc<AiTaskGuard>>,
}

impl<F> Worker<F> {
    fn run<T>(self) -> Worker<T>
    where
        F: FnOnce() -> T,
    {
        Worker {
            value: (self.value)(),
            owner: self.owner,
        }
    }
}

pub(crate) fn spawn_blocking<T: Send + 'static>(
    operation: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Result<T, tokio::task::JoinError>> {
    let worker = Worker {
        value: operation,
        owner: OWNER.try_with(Arc::clone).ok(),
    };
    let job = tokio::task::spawn_blocking(move || worker.run());
    async move { job.await.map(|result| result.value) }
}

impl AiTaskTracker {
    /// Reserve before dispatch, including the interval before Tokio first polls
    /// the future. Closing the editor or resending can retire several observers
    /// while their operations still reap children and remove temporary data.
    /// A cancelled directory check can return before its local filesystem
    /// worker. The reservation lasts until the worker and any late result drop.
    /// Arbitrary tasks spawned by callers do not inherit this reservation.
    pub fn track<F: Future>(&self, operation: F) -> impl Future<Output = F::Output> + use<F> {
        self.0.pending.fetch_add(1, Ordering::Relaxed);
        // Reservations and consent checks share the foreground thread. A
        // worker can finish between checks, so the count alone is insufficient.
        self.0.revision.fetch_add(1, Ordering::Release);
        Reservation {
            operation,
            guard: Arc::new(AiTaskGuard(self.0.clone())),
        }
        .run()
    }

    /// Number of reservations whose local work has yet to be released.
    /// An idle tracker gives no guarantee about remote effects.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.0.pending.load(Ordering::Acquire)
    }

    /// Reservation sequence for checking that an earlier review is still current.
    /// Callers serialize reservations with reviews on the same foreground thread.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.0.revision.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::{Context, Poll, Waker};

    struct ObserveDrop {
        tasks: AiTaskTracker,
        observed: Arc<AtomicUsize>,
        ready: bool,
    }

    impl Drop for ObserveDrop {
        fn drop(&mut self) {
            self.observed.store(self.tasks.pending(), Ordering::Release);
        }
    }

    impl Future for ObserveDrop {
        type Output = ();

        fn poll(self: std::pin::Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
            if self.ready {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }
    }

    #[test]
    fn reservation_outlives_the_operation_on_every_exit_path() {
        let tasks = AiTaskTracker::default();
        for (step, first_poll) in [None, Some(false), Some(true)].into_iter().enumerate() {
            let observed = Arc::new(AtomicUsize::new(usize::MAX));
            let mut tracked = Box::pin(tasks.track(ObserveDrop {
                tasks: tasks.clone(),
                observed: observed.clone(),
                ready: first_poll == Some(true),
            }));
            assert_eq!(tasks.pending(), 1);
            if let Some(ready) = first_poll {
                let mut cx = Context::from_waker(Waker::noop());
                assert_eq!(tracked.as_mut().poll(&mut cx).is_ready(), ready);
                assert_eq!(tasks.pending(), usize::from(!ready));
            }
            drop(tracked);
            assert_eq!(observed.load(Ordering::Acquire), 1, "path {first_poll:?}");
            assert_eq!(tasks.pending(), 0);
            assert_eq!(tasks.revision(), step as u64 + 1);
        }
    }

    #[tokio::test]
    async fn detached_cleanup_holds_its_own_window_through_blocking_close() {
        use std::{sync::mpsc, time::Duration};

        let original = AiTaskTracker::default();
        let other = AiTaskTracker::default();
        let scope = original.track(async { CleanupScope::capture() }).await;
        let Some(scope) = scope else {
            panic!("missing runtime");
        };
        let (started, observe) = tokio::sync::oneshot::channel();
        let (release, wait) = mpsc::sync_channel(1);
        // Hand off outside the original task-local scope, on the same
        // executor as an unrelated request. The close worker may outlive both.
        other
            .track(async move {
                scope.spawn(async move {
                    drop(spawn_blocking(move || {
                        wait.recv_timeout(Duration::from_secs(10))
                    }));
                    let _ = started.send(());
                });
            })
            .await;
        assert_eq!((original.pending(), other.pending()), (1, 0));
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(3), observe).await,
            Ok(Ok(()))
        ));
        // Current-thread runtime: the detached task has returned by now.
        assert_eq!((original.pending(), other.pending()), (1, 0));
        assert!(release.send(()).is_ok());
        assert!(
            tokio::time::timeout(Duration::from_secs(3), async {
                while original.pending() != 0 {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            })
            .await
            .is_ok()
        );
        assert_eq!((original.revision(), other.revision()), (1, 1));
    }

    #[tokio::test]
    async fn detached_workers_keep_only_their_own_window_busy() {
        use std::{sync::mpsc, time::Duration};

        // Use one executor thread and nest scopes. Submitting the outer worker
        // after the inner scope exercises restoration of the previous owner.
        let outer = AiTaskTracker::default();
        let inner = AiTaskTracker::default();
        let hold_worker = || {
            let (release, wait) = mpsc::sync_channel(1);
            drop(spawn_blocking(move || {
                wait.recv_timeout(Duration::from_secs(10))
            }));
            release
        };
        let (first, second) = outer
            .track(async {
                let first = inner.track(async { hold_worker() }).await;
                (first, hold_worker())
            })
            .await;
        let outside = hold_worker();
        let wait_idle = async |tasks: &AiTaskTracker| {
            let result = tokio::time::timeout(Duration::from_secs(3), async {
                while tasks.pending() != 0 {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            })
            .await;
            assert!(result.is_ok(), "worker still owns the window");
        };
        assert_eq!((outer.pending(), inner.pending()), (1, 1));
        assert!(first.send(()).is_ok(), "release inner worker");
        wait_idle(&inner).await;
        assert_eq!(outer.pending(), 1);
        assert!(second.send(()).is_ok(), "release outer worker");
        wait_idle(&outer).await;
        assert!(outside.send(()).is_ok(), "release unrelated worker");
        assert_eq!((outer.revision(), inner.revision()), (1, 1));
    }
}
