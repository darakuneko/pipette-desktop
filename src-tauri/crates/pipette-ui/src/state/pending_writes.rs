// SPDX-License-Identifier: GPL-2.0-or-later
//! The background tasks that write the user's files (saves of layouts,
//! favorites, packs and saved conditions, imports and exports): the quit waits
//! for them, so that one still running as the last window closes is not lost.
//! What the keyboard session writes is waited for with the session.
//!
//! A task is counted from the call that makes it, so also while it waits to be
//! run. A file dialog that is open is not counted.

use std::future::Future;
use std::sync::Arc;

use gpui_kit::App;
use tokio::sync::watch;

use super::AppState;

#[derive(Clone, Default)]
pub struct PendingWrites {
    count: Arc<watch::Sender<usize>>,
}

/// One task that writes; it counts until this is dropped.
pub struct Writing(Arc<watch::Sender<usize>>);

impl Drop for Writing {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count -= 1);
    }
}

impl PendingWrites {
    pub fn begin(&self) -> Writing {
        self.count.send_modify(|count| *count += 1);
        Writing(Arc::clone(&self.count))
    }

    /// `work`, counted from now until it has ended or been dropped.
    pub fn track<F: Future>(&self, work: F) -> impl Future<Output = F::Output> + use<F> {
        let writing = self.begin();
        async move {
            let _writing = writing;
            work.await
        }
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
