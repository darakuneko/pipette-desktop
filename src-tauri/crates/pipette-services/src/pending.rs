// SPDX-License-Identifier: GPL-2.0-or-later
//! The pending sync units (crates/pipette-sync-pending): restored at
//! startup, each change telling the user interface whether anything is
//! pending. The units are only recorded here; uploading them is the sync's
//! job (sync/passes.rs).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pipette_sync_pending::{PendingStore, Scheduler};
use tokio::runtime::Handle;

use crate::events::{Event, EventSink};

/// Runs the delayed writes on the runtime, the write itself on a
/// blocking-task thread (it syncs the file to disk).
struct RuntimeScheduler(Handle);

impl Scheduler for RuntimeScheduler {
    fn schedule(&self, delay: Duration, task: Box<dyn FnOnce() + Send>) {
        let runtime = self.0.clone();
        self.0.spawn(async move {
            tokio::time::sleep(delay).await;
            if let Err(err) = runtime.spawn_blocking(task).await {
                log::error!("[sync-pending] the pending write did not finish: {err}");
            }
        });
    }
}

/// Restores the pending state of `user_data`, its delayed writes on
/// `runtime`. To be done before anything can change it.
pub fn restore(user_data: &Path, runtime: Handle, events: Arc<dyn EventSink>) -> PendingStore {
    restore_with(user_data, Arc::new(RuntimeScheduler(runtime)), events)
}

/// [`restore`] with the delayed writes run by `scheduler`.
pub fn restore_with(
    user_data: &Path,
    scheduler: Arc<dyn Scheduler>,
    events: Arc<dyn EventSink>,
) -> PendingStore {
    PendingStore::restore(
        user_data,
        scheduler,
        Box::new(move |pending| events.emit(Event::SyncPendingStatus(pending))),
    )
}
