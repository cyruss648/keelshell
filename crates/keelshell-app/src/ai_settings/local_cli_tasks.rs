//! Each workspace keeps one count across Ask and the settings panels it opens.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Default)]
pub(crate) struct LocalCliTasks(Arc<AtomicUsize>);

// Owned by the Tokio operation, never by the foreground observer. Dropping
// this guard ends the wait for work, without asserting that cleanup succeeded.
struct LocalCliGuard(Arc<AtomicUsize>);

impl Drop for LocalCliGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

impl LocalCliTasks {
    /// Reserve before dispatch, including the interval before Tokio first polls
    /// the future. Closing the editor or resending can retire several observers
    /// while their operations still reap children and remove temporary data.
    pub(crate) fn track<F: Future>(
        &self,
        operation: F,
    ) -> impl Future<Output = F::Output> + use<F> {
        self.0.fetch_add(1, Ordering::Relaxed);
        let guard = LocalCliGuard(self.0.clone());
        async move {
            let _guard = guard;
            operation.await
        }
    }

    pub(crate) fn pending(&self) -> usize {
        self.0.load(Ordering::Acquire)
    }
}
