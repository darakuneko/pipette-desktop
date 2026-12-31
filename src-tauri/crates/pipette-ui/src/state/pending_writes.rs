// SPDX-License-Identifier: GPL-2.0-or-later
//! The background tasks that write the user's files (saves of layouts,
//! favorites, packs and saved conditions, imports and exports): the quit waits
//! for them, so that one still running as the last window closes is not lost.
//! What the keyboard session writes is waited for with the session.
//!
//! A task is handed to its executor as it is counted: the quit can hold the
//! window's thread while it waits (an end the system asks for), and what is
//! only handed over from that thread would then never run. For the same reason
//! the counted work must not need that thread to end. A file dialog that is
//! open is not counted.

use std::future::Future;
use std::sync::Arc;

use gpui_kit::{App, BackgroundExecutor, Task};
use pipette_services::Services;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::AppState;

#[derive(Clone, Default)]
pub struct PendingWrites {
    count: Arc<watch::Sender<usize>>,
}

/// One task that writes; it counts until this is dropped.
struct Writing(Arc<watch::Sender<usize>>);

impl Drop for Writing {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count -= 1);
    }
}

impl PendingWrites {
    fn begin(&self) -> Writing {
        self.count.send_modify(|count| *count += 1);
        Writing(Arc::clone(&self.count))
    }

    /// `work`, counted from now until it has ended or been dropped.
    fn counted<F: Future>(&self, work: F) -> impl Future<Output = F::Output> + use<F> {
        let writing = self.begin();
        async move {
            let _writing = writing;
            work.await
        }
    }

    /// Starts `work` on the background executor. Dropping the task cancels it.
    pub fn spawn<T: Send + 'static>(
        &self,
        executor: &BackgroundExecutor,
        work: impl Future<Output = T> + Send + 'static,
    ) -> Task<T> {
        executor.spawn(self.counted(work))
    }

    /// Starts `work` on the services' runtime.
    pub fn spawn_on<T: Send + 'static>(
        &self,
        services: &Services,
        work: impl Future<Output = T> + Send + 'static,
    ) -> JoinHandle<T> {
        services.spawn(self.counted(work))
    }

    /// Runs `work` on a blocking thread of `runtime`.
    pub fn spawn_blocking<T: Send + 'static>(
        &self,
        runtime: &tokio::runtime::Handle,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> JoinHandle<T> {
        let writing = self.begin();
        runtime.spawn_blocking(move || {
            let _writing = writing;
            work()
        })
    }

    /// Returns once no task is counted.
    pub async fn drained(&self) {
        // The sender is held here, so the wait cannot fail.
        let _ = self.count.subscribe().wait_for(|count| *count == 0).await;
    }
}

/// The count the app's quit waits for; one of its own where there is no app
/// state.
pub fn pending_writes(cx: &App) -> PendingWrites {
    cx.try_global::<AppState>().map(|state| state.backend().writes().clone()).unwrap_or_default()
}
