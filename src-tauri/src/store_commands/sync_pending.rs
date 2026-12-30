// SPDX-License-Identifier: GPL-2.0-or-later
//! The pending sync units (crates/pipette-sync-pending) of the app: the
//! `syncHasPendingChanges` command of the shim
//! (src/tauri-shim/api/sync-pending.ts) and the write once the quit sequence
//! has ended. The services restore them at startup and send the
//! `sync:pending-status` event (`pipette_services::pending`).
//!
//! The pending units are only recorded here; uploading them is the sync's
//! job (`pipette_services::sync::passes`).

#[cfg(test)]
use std::path::Path;
#[cfg(test)]
use std::sync::Arc;
use std::time::Duration;

use pipette_sync_pending::PendingStore;
use tauri::State;

#[tauri::command]
pub fn sync_has_pending_changes(store: State<'_, PendingStore>) -> bool {
    store.has_pending_changes()
}

/// Writes the pending state once the quit sequence has ended, however it
/// ended, after its phases and after its deadline alike: a deadline that cut the
/// sequence short cuts the flushPending phase off, and the units the phases
/// before it recorded would otherwise wait for a delayed write the exit
/// never runs. A file system that stalls the write is given up on after
/// `timeout`, so the exit is held up by at most that.
pub async fn persist_after_quit(store: PendingStore, timeout: Duration) {
    let write = tokio::task::spawn_blocking(move || store.persist_now());
    match tokio::time::timeout(timeout, write).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => log::error!("[sync-pending] the pending write did not finish: {err}"),
        Err(_) => log::error!("[sync-pending] gave up on the pending write after {}ms", timeout.as_millis()),
    }
}

/// Drops every task: the delayed writes never run, so nothing is written
/// after a test's userData directory is gone.
#[cfg(test)]
struct NoWrites;

#[cfg(test)]
impl pipette_sync_pending::Scheduler for NoWrites {
    fn schedule(&self, _: Duration, _: Box<dyn FnOnce() + Send>) {}
}

/// A store of `user_data` whose delayed writes never run, for the tests.
#[cfg(test)]
pub(crate) fn store_without_delayed_writes(user_data: &Path) -> PendingStore {
    PendingStore::restore(user_data, Arc::new(NoWrites), Box::new(|_| {}))
}

/// Manages a store of `user_data` whose changes are told to `app`'s pages
/// and whose delayed writes never run, for the tests.
#[cfg(test)]
pub(crate) fn manage_without_delayed_writes<R: tauri::Runtime>(app: &tauri::AppHandle<R>, user_data: &Path) {
    use tauri::Manager;

    let events = crate::events::sink(app);
    app.manage(pipette_services::pending::restore_with(user_data, Arc::new(NoWrites), events));
}

#[cfg(test)]
mod tests {
    use super::*;
    use pipette_services::events::SYNC_PENDING_STATUS;
    use std::sync::Mutex;
    use tauri::{Listener, Manager};
    use tempfile::TempDir;

    #[test]
    fn a_change_tells_every_page_that_something_is_pending() {
        let user_data = TempDir::new().unwrap();
        let app = tauri::test::mock_app();
        manage_without_delayed_writes(app.handle(), user_data.path());
        let store = app.state::<PendingStore>().inner().clone();
        let received = Arc::new(Mutex::new(Vec::<String>::new()));
        let record = Arc::clone(&received);
        app.handle().listen_any(SYNC_PENDING_STATUS, move |event| {
            record.lock().unwrap().push(event.payload().to_owned());
        });

        store.notify_change("favorites/macro");

        assert_eq!(*received.lock().unwrap(), ["true"]);
    }
}
