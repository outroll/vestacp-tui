use std::future::Future;
use std::sync::Arc;

/// Tracks active background tasks using reference counting.
///
/// This type wraps an `Arc<()>` and provides a safe interface for spawning
/// tracked background tasks. The strong reference count indicates how many
/// background tasks are currently active.
#[derive(Clone, Debug)]
pub struct BackgroundTaskTracker(Arc<()>);

impl BackgroundTaskTracker {
    /// Creates a new background task tracker.
    #[must_use]
    pub fn new() -> Self {
        Self(Arc::new(()))
    }

    /// Returns `true` if there are any active background tasks.
    ///
    /// This checks if the strong count of the underlying `Arc` is greater than 2,
    /// indicating that at least one spawned task is holding a reference.
    #[must_use]
    pub fn has_active_tasks(&self) -> bool {
        Arc::strong_count(&self.0) > 2 // 1 for the State, 1 for the Throbber
    }

    /// Spawns a background task that is automatically tracked.
    ///
    /// The task will be tracked until the returned future completes. This ensures
    /// the throbber UI element knows when background work is in progress.
    ///
    /// # Example
    ///
    /// ```ignore
    /// tracker.spawn(async move {
    ///     // Background work here
    ///     save_to_disk().await
    /// });
    /// ```
    pub fn spawn<F>(&self, future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        let _tracker = Arc::clone(&self.0);
        tokio::spawn(async move {
            // Keep tracker alive until task completes
            #[allow(clippy::used_underscore_binding, clippy::no_effect_underscore_binding)]
            let _guard = _tracker;
            future.await
        })
    }
}

impl Default for BackgroundTaskTracker {
    fn default() -> Self {
        Self::new()
    }
}
